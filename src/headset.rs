//! The buttons of a Bluetooth headset, for hearing answers and replying to them.
//!
//! Headsets send few buttons: play or pause (a double tap on many earbuds), previous (a triple tap)
//! and sometimes next. They are the music's, unless an agent has a use for one just then: only
//! then is the headset's input device taken from the desktop, and a tap that is for the music after
//! all is handed on to the player. Only devices BlueZ made for a headset's buttons are opened, never
//! keyboards. Linux lets nobody but root read them until a udev rule says so, see the guide. Other
//! platforms read nothing.

use serde::{Deserialize, Serialize};

/// A tap on the headset, by the button it sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tap {
    /// Play, pause or stop: which one a headset sends differs.
    Play,
    Previous,
    Next,
}

/// What the headset's buttons could do for agents now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uses {
    /// A reply is being recorded, to be sent.
    pub send: bool,
    /// An answer plays, to be stopped.
    pub stop: bool,
    /// An answer waits to be heard.
    pub play: bool,
    /// An answer plays or was just heard, to be replied to.
    pub reply: bool,
}

impl Uses {
    pub fn any(self) -> bool {
        self.send || self.stop || self.play || self.reply
    }
}

/// Who a tap is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Agent,
    Music,
}

/// Who `tap` is for, with `music` playing or not.
pub fn route(tap: Tap, uses: Uses, music: bool) -> Route {
    let agent = match tap {
        Tap::Play => uses.send || uses.stop || uses.play && !music,
        Tap::Previous => uses.send || uses.reply && (uses.stop || !music),
        Tap::Next => false,
    };
    if agent { Route::Agent } else { Route::Music }
}

/// The udev rule that lets whoever sits at the machine read headset buttons.
const RULE: &str = "/etc/udev/rules.d/70-agentimals-headset.rules";

/// Start watching headsets in the background, as they come and go.
pub fn start() {
    #[cfg(target_os = "linux")]
    std::thread::spawn(imp::watch);
}

/// Say what the buttons can do now: the headset is taken while that is anything.
pub fn set_uses(uses: Uses) {
    #[cfg(target_os = "linux")]
    imp::set_uses(uses);
    #[cfg(not(target_os = "linux"))]
    let _ = uses;
}

/// Whether headset buttons may be read: the connected headset's, else whether the rule is there.
pub fn allowed() -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    let found = headsets(&std::fs::read_to_string("/proc/bus/input/devices").unwrap_or_default());
    if found.is_empty() {
        return std::path::Path::new(RULE).exists();
    }
    found.iter().any(|event| std::fs::File::open(format!("/dev/input/{event}")).is_ok())
}

/// The event devices of headset buttons in `/proc/bus/input/devices`. BlueZ names them after the
/// headset, with ` (AVRCP)` behind.
fn headsets(devices: &str) -> Vec<String> {
    devices
        .split("\n\n")
        .filter(|block| block.lines().any(|l| l.starts_with("N: Name=") && l.ends_with(" (AVRCP)\"")))
        .filter_map(|block| {
            let handlers = block.lines().find_map(|l| l.strip_prefix("H: Handlers="))?;
            let event = |w: &&str| w.strip_prefix("event").is_some_and(|n| n.parse::<u32>().is_ok());
            handlers.split_whitespace().find(event).map(str::to_string)
        })
        .collect()
}

/// The tap an input event code stands for.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn tap(code: u16) -> Option<Tap> {
    match code {
        // KEY_PLAYPAUSE, KEY_STOPCD, KEY_PLAYCD, KEY_PAUSECD
        164 | 166 | 200 | 201 => Some(Tap::Play),
        // KEY_PREVIOUSSONG
        165 => Some(Tap::Previous),
        // KEY_NEXTSONG
        163 => Some(Tap::Next),
        _ => None,
    }
}

/// Whether a key event is a tap to act on: a press (1), not a release (0) or a repeat (2), and not
/// one the desktop gets as well because the headset was not `taken`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn counts(taken: bool, value: i32) -> bool {
    taken && value == 1
}

/// Whether to take the headset (true) or let it go, as its uses change from `before` to `now`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn retake(before: Uses, now: Uses) -> Option<bool> {
    (before.any() != now.any()).then(|| now.any())
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{Route, Tap, Uses, route};
    use crate::ipc::{self, Request};
    use crate::player;
    use std::collections::HashMap;
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
    use std::time::Duration;

    const EV_KEY: u16 = 1;

    /// `EVIOCGRAB`: be the only one to get a device's events, or no longer. Closing it ends that too.
    const EVIOCGRAB: u32 = 0x4004_4590;

    struct Device {
        file: Arc<File>,
        taken: bool,
    }

    impl Device {
        fn take(&mut self, take: bool) {
            let done = unsafe { libc::ioctl(self.file.as_raw_fd(), EVIOCGRAB as _, libc::c_int::from(take)) } == 0;
            self.taken = take && done;
        }
    }

    #[derive(Default)]
    struct Shared {
        uses: Uses,
        /// Open headsets by event device.
        open: HashMap<String, Device>,
        /// The player a tap last went to, to go on with after a pause.
        last: Option<String>,
    }

    static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Mutex::default);

    fn shared() -> MutexGuard<'static, Shared> {
        SHARED.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn enabled() -> bool {
        crate::config::try_load().is_ok_and(|c| c.headset)
    }

    pub fn set_uses(uses: Uses) {
        let mut shared = shared();
        if let Some(take) = super::retake(shared.uses, uses) {
            shared.open.values_mut().for_each(|d| d.take(take));
        }
        shared.uses = uses;
    }

    /// Look for headsets every few seconds, and read each one found in a thread of its own until it
    /// goes away.
    pub fn watch() {
        let mut told = false;
        loop {
            if enabled() {
                let devices = std::fs::read_to_string("/proc/bus/input/devices").unwrap_or_default();
                for event in super::headsets(&devices) {
                    if shared().open.contains_key(&event) {
                        continue;
                    }
                    match File::open(format!("/dev/input/{event}")) {
                        Ok(file) => open(event, file),
                        Err(e) if !told => {
                            told = true;
                            eprintln!("agentimals: cannot read the headset's buttons, see the guide: {e}");
                        }
                        Err(_) => {}
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    }

    fn open(event: String, file: File) {
        let file = Arc::new(file);
        let mut device = Device { file: file.clone(), taken: false };
        let mut shared = shared();
        if shared.uses.any() {
            device.take(true);
        }
        shared.open.insert(event.clone(), device);
        std::thread::spawn(move || {
            read(&event, &file);
            self::shared().open.remove(&event);
        });
    }

    /// Act on taps until the headset goes away or is turned off.
    fn read(event: &str, mut file: &File) {
        let mut buf = [0u8; std::mem::size_of::<libc::input_event>()];
        while file.read_exact(&mut buf).is_ok() {
            let ev: libc::input_event = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast()) };
            let Some(tap) = super::tap(ev.code).filter(|_| ev.type_ == EV_KEY) else { continue };
            let (taken, uses) = {
                let shared = shared();
                (shared.open.get(event).is_some_and(|d| d.taken), shared.uses)
            };
            if super::counts(taken, ev.value) {
                act(tap, uses);
            } else if !taken && !enabled() {
                return;
            }
        }
    }

    /// Hand `tap` to the daemon, or to the player it is for.
    fn act(tap: Tap, uses: Uses) {
        // Asking the players takes a moment: only when it matters whether one plays.
        if route(tap, uses, true) == Route::Agent {
            let _ = ipc::send(&Request::Headset { tap });
            return;
        }
        let players = player::players();
        if route(tap, uses, players.iter().any(|p| p.playing)) == Route::Agent {
            let _ = ipc::send(&Request::Headset { tap });
            return;
        }
        let last = shared().last.clone();
        if let Some(name) = player::pick(&players, last.as_deref()) {
            player::press(name, tap);
            shared().last = Some(name.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Uses = Uses { send: false, stop: false, play: false, reply: false };

    /// Where `tap` goes without music, and with it.
    fn routes(tap: Tap, uses: Uses) -> [Route; 2] {
        [route(tap, uses, false), route(tap, uses, true)]
    }

    #[test]
    fn a_recording_takes_every_tap_but_next() {
        let uses = Uses { send: true, ..NONE };
        assert_eq!(routes(Tap::Play, uses), [Route::Agent; 2]);
        assert_eq!(routes(Tap::Previous, uses), [Route::Agent; 2]);
        assert_eq!(routes(Tap::Next, uses), [Route::Music; 2]);
    }

    #[test]
    fn an_answer_playing_comes_before_the_music() {
        let uses = Uses { stop: true, reply: true, ..NONE };
        assert_eq!(routes(Tap::Play, uses), [Route::Agent; 2]);
        assert_eq!(routes(Tap::Previous, uses), [Route::Agent; 2]);
        // Nothing that can be answered, such as a roll call.
        assert_eq!(routes(Tap::Previous, Uses { stop: true, ..NONE }), [Route::Music; 2]);
    }

    #[test]
    fn music_playing_comes_before_an_answer_waiting_or_heard() {
        let uses = Uses { play: true, reply: true, ..NONE };
        assert_eq!(routes(Tap::Play, uses), [Route::Agent, Route::Music]);
        assert_eq!(routes(Tap::Previous, uses), [Route::Agent, Route::Music]);
    }

    #[test]
    fn a_tap_without_a_use_is_for_the_music() {
        assert_eq!(routes(Tap::Play, Uses { reply: true, ..NONE }), [Route::Music; 2]);
        assert_eq!(routes(Tap::Previous, Uses { play: true, ..NONE }), [Route::Music; 2]);
        for tap in [Tap::Play, Tap::Previous, Tap::Next] {
            assert_eq!(routes(tap, NONE), [Route::Music; 2]);
        }
    }

    #[test]
    fn only_headset_buttons_are_read() {
        let devices = "I: Bus=0005\nN: Name=\"CMF Buds 2 (AVRCP)\"\nH: Handlers=kbd event21 \n\n\
                       I: Bus=0003\nN: Name=\"Keychron K3 Pro Keyboard\"\nH: Handlers=sysrq kbd leds event17 \n\n\
                       I: Bus=0003\nN: Name=\"AVRCP Keyboard\"\nH: Handlers=kbd event18 \n\n\
                       I: Bus=0005\nN: Name=\"Bose (AVRCP) Keyboard\"\nH: Handlers=kbd event19 \n";
        assert_eq!(headsets(devices), ["event21"]);
        assert!(headsets("").is_empty());
    }

    #[test]
    fn play_pause_and_stop_are_one_gesture() {
        for code in [164, 166, 200, 201] {
            assert_eq!(tap(code), Some(Tap::Play));
        }
        assert_eq!((tap(165), tap(163)), (Some(Tap::Previous), Some(Tap::Next)));
        for code in [0, 114, 115] {
            assert_eq!(tap(code), None);
        }
    }

    #[test]
    fn taps_the_desktop_gets_too_are_left_alone() {
        assert!(counts(true, 1));
        assert!(!counts(false, 1));
        // Let go, and held down.
        assert!(!counts(true, 0) && !counts(true, 2));
    }

    #[test]
    fn the_headset_is_taken_with_the_first_use_and_let_go_with_the_last() {
        let (play, reply) = (Uses { play: true, ..NONE }, Uses { reply: true, ..NONE });
        assert_eq!(retake(NONE, play), Some(true));
        assert_eq!(retake(play, reply), None);
        assert_eq!(retake(reply, NONE), Some(false));
        assert_eq!(retake(NONE, NONE), None);
    }

    #[test]
    fn any_use_counts() {
        assert!(!NONE.any());
        assert!(Uses { send: true, ..NONE }.any() && Uses { stop: true, ..NONE }.any());
        assert!(Uses { play: true, ..NONE }.any() && Uses { reply: true, ..NONE }.any());
    }
}
