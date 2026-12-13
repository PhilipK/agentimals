//! Platform neutral overlay: session view, hover/click behaviour and drawing. A backend
//! (Wayland, Win32, AppKit) owns the window, feeds pointer and IPC events in, asks for the
//! desired logical size, and presents what `render` paints.

mod casting;
mod children;
mod frame;
mod icons;
mod lineup;
mod messages;
mod morph;
mod panel;
mod pill;
mod pointer;
mod speech;
mod strip;
mod style;
#[cfg(test)]
mod tests;
mod usage;
mod walkie;

pub use frame::to_bgra;
pub use pointer::Button;
pub use style::PANEL_W;

use crate::agents::{self, HookMsg};
use crate::art;
use crate::autohide;
use crate::clock::Clock;
use crate::config::{Config, config_mtime};
use crate::ipc::{self, Conn, Request};
use crate::render::Fonts;
use crate::session::{Alert, Session, State};
use crate::speech::Speaker;
use crate::store::{autohide_path, load_state, mute_path, save_state};
use children::Children;
use messages::Mailbox;
use morph::Morph;
use pointer::{Aim, Press};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use walkie::Walkie;

/// How long the pointer rests on the pill before the panel opens: long enough to click an animal
/// in the pill before its row takes its place.
const OPEN_AFTER: Duration = Duration::from_millis(600);

pub struct Core {
    pub cfg: Config,
    state: State,
    fonts: Fonts,
    clock: Clock,
    start: Instant,

    hover: Option<(f64, f64)>,
    hover_since: Option<Instant>,
    left_at: Option<Instant>,
    /// An animal in the pill was clicked: the panel stays shut until the pointer leaves.
    held_shut: bool,
    expanded: bool,
    /// Expanded by `agentimals toggle`; stays open until toggled or hovered and left.
    pinned: bool,
    /// Sessions the user dismissed, hidden until their status changes.
    dismissed: HashMap<String, u64>,
    /// Copies of sessions whose critters are saying goodbye, `left` set.
    leaving: Vec<Session>,
    /// Auto hide mode: stay hidden until a session needs the user.
    auto_hide: bool,
    /// `agentimals mute`: silence every sound regardless of the config.
    muted: bool,
    /// Brief text pill confirming an `agentimals autohide` or `agentimals mute` toggle.
    /// Fixed words for 1.5 seconds; words of the user's (a spoken reply) for longer.
    flash: Option<(Instant, std::borrow::Cow<'static, str>)>,
    /// Seconds left on the drawn limit countdown, to redraw as it ticks.
    countdown_key: Option<u64>,
    /// Drawn 5 hour usage, to redraw when the window resets.
    ring_key: Option<u32>,
    last_reap: Instant,
    dirty: bool,
    /// The pointer moved since the last frame: the critters' eyes and the highlight follow it.
    moved: bool,
    aim: Option<Aim>,
    /// The session last jumped to.
    jumped: Option<String>,
    /// Height of the screen, when the backend knows it.
    screen_h: Option<f32>,
    /// When the last frame was drawn.
    drawn: Option<Instant>,
    children: Children,
    mail: Mailbox,
    /// macOS menu bar mode: the collapsed dots live in a status item strip (`render_strip`),
    /// the backend window only carries the panel.
    bar: bool,
    /// The pointer is over the strip rather than the backend window.
    hover_strip: bool,
    /// The running overlay, rather than a demo core (tests, screenshots) which touches no files and
    /// starts no windows.
    live: bool,
    /// config.json's modified time as last loaded.
    config_mtime: Option<std::time::SystemTime>,
    /// Left button held on the pill or panel.
    press: Option<Press>,
    /// The pill growing into the panel or the panel shrinking back, while it is on its way.
    morph: Option<Morph>,
    /// Answers read aloud, see `read_aloud` in the config.
    speaker: Speaker,
    /// What sessions asked to have read in place of their answer, this turn (`agentimals say`).
    spoken: HashMap<String, String>,
    /// Finished turns waiting for a spoken reply, and the reply being made.
    walkie: Walkie,
}

impl Core {
    pub fn new(cfg: Config) -> Core {
        let auto_hide = autohide::load(&autohide_path()).unwrap_or(cfg.auto_hide);
        let mut core = Core {
            auto_hide,
            muted: crate::sound::load_muted(&mute_path()),
            live: true,
            config_mtime: config_mtime(),
            ..Core::over(cfg, load_state(), Clock::Running)
        };
        core.speaker.sweep();
        core.adopt(true);
        core
    }

    /// A core over a made up state that touches no files.
    #[cfg(test)]
    fn demo(cfg: Config, state: State) -> Core {
        Core::over(cfg, state, Clock::Running)
    }

    /// A core over a made up state that touches no files and whose clock stands still at `now`
    /// unix millis, for `examples/screenshots.rs`.
    #[doc(hidden)]
    pub fn demo_at(cfg: Config, state: State, now: u64) -> Core {
        Core::over(cfg, state, Clock::stopped(now))
    }

    fn over(cfg: Config, state: State, clock: Clock) -> Core {
        Core {
            auto_hide: false,
            muted: false,
            flash: None,
            countdown_key: None,
            ring_key: None,
            cfg,
            state,
            fonts: Fonts::load(),
            start: clock.now(),
            hover: None,
            hover_since: None,
            left_at: None,
            held_shut: false,
            expanded: false,
            pinned: false,
            dismissed: HashMap::new(),
            leaving: Vec::new(),
            last_reap: clock.now(),
            dirty: true,
            moved: false,
            aim: None,
            jumped: None,
            screen_h: None,
            drawn: None,
            children: Children::default(),
            mail: Mailbox::default(),
            bar: false,
            hover_strip: false,
            live: false,
            config_mtime: None,
            press: None,
            morph: None,
            speaker: Speaker::new(crate::store::speech_dir()),
            spoken: HashMap::new(),
            walkie: Walkie::default(),
            clock,
        }
    }

    /// Pose a demo core: panel open or not, pointer position, flash text, and the animation
    /// clock at `t` seconds.
    #[doc(hidden)]
    pub fn demo_pose(&mut self, expanded: bool, hover: Option<(f64, f64)>, flash: Option<&'static str>, t: f32) {
        self.expanded = expanded;
        self.hover = hover;
        self.flash = flash.map(|f| (self.clock.now(), f.into()));
        let now = self.clock.now();
        self.start = now.checked_sub(Duration::from_secs_f32(t)).unwrap_or(now);
        self.morph = None;
    }

    /// Pose a demo core part way between the pill and the panel: `open` is 0 for the pill and 1
    /// for the panel, on the way there when `expanded` and back otherwise.
    #[doc(hidden)]
    pub fn demo_morph(&mut self, expanded: bool, open: f32) {
        self.expanded = expanded;
        self.morph = Some(Morph { at: self.clock.now(), from: open.clamp(0.0, 1.0) });
    }

    /// Switch menu bar mode on or off (see `render_strip`).
    pub fn set_bar(&mut self, on: bool) {
        if self.bar != on {
            self.bar = on;
            self.dirty = true;
        }
    }

    pub fn bar(&self) -> bool {
        self.bar
    }

    /// Take a hook event in. A Stop hook that asks gets the session's messages in the same step:
    /// asking separately could be answered before the event, and a turn that goes on would look
    /// done.
    fn hook(&mut self, msg: HookMsg) -> Option<Vec<String>> {
        let id = agents::session_id(&msg.payload).map(str::to_string);
        let answer = agents::last_answer(&msg.payload).map(str::to_string);
        let ends = ipc::ends_turn(&msg.payload);
        if let Some(id) = id.as_deref().filter(|_| agents::starts_turn(&msg.payload)) {
            // The user went on in its terminal.
            self.forget_said(id);
            self.let_go(id);
        }
        let at = msg.ts;
        let takes = msg.takes_messages && ipc::ends_turn(&msg.payload);
        let mut alert = self.parting(|core| core.state.apply(agents::parse(&msg)?));
        self.remember_place(id.as_deref(), &msg.origin);
        let msgs = takes.then(|| id.as_deref().map(|id| self.mail.take(id)).unwrap_or_default());
        if let (Some(id), Some(_)) = (&id, msgs.as_ref().filter(|m| !m.is_empty())) {
            self.carry_on(id);
            alert = alert.filter(|a| *a != Alert::Done);
        }
        self.drop_unsent();
        // Critters first: the alert is in the session's voice.
        self.adopt(false);
        if let Some(alert) = alert {
            self.on_alert(alert, id.as_deref().map(|id| self.state.shown_as(id)));
        }
        self.keep_speech();
        if let Some(id) = id.as_deref().filter(|_| ends) {
            self.read_aloud(id, answer.as_deref(), at);
        }
        self.sync_speech();
        self.changed();
        msgs
    }

    pub fn handle(&mut self, req: Request, conn: Conn) {
        match req {
            Request::Hook(hook) => {
                if let Some(msgs) = self.hook(*hook) {
                    ipc::reply(conn, serde_json::to_vec(&msgs).unwrap_or_default());
                }
            }
            Request::Toggle => {
                self.pinned = !self.pinned;
                self.set_expanded(self.pinned);
                self.left_at = None;
                self.changed();
            }
            Request::Jump => self.jump(),
            Request::Listen => self.listen(),
            Request::Say { session, text } => self.say(&session, text),
            Request::Wait { session } => {
                let answer = move |said: Option<&str>| ipc::answer(conn, serde_json::to_vec(&said).unwrap_or_default());
                self.wait_for_reply(&session, Box::new(answer));
            }
            Request::Talk => self.talk(),
            Request::Pad { button, down } => self.pad(button, down),
            Request::Headset { tap } => self.headset(tap),
            Request::AutoHide => {
                self.auto_hide = !self.auto_hide;
                autohide::save(&autohide_path(), self.auto_hide);
                self.flash(if self.auto_hide { "auto hide on" } else { "auto hide off" });
                self.changed();
            }
            Request::Mute => {
                self.muted = !self.muted;
                crate::sound::save_muted(&mute_path(), self.muted);
                self.flash(if self.muted { "sound off" } else { "sound on" });
                if !self.muted {
                    crate::sound::play(Alert::Done, self.cfg.sample_voice(), self.cfg.volume);
                }
                self.changed();
            }
            Request::Limits { session, update } => {
                if self.state.limits.report(&session, update, self.clock.now_ms()) {
                    self.changed();
                }
            }
            Request::Context { session, used } => {
                if self.state.set_context(&session, used) {
                    self.changed();
                }
            }
            Request::Reload => self.reload(),
            Request::Send { session, text, key } => {
                let (sent, note) = self.send(&session, text, &key);
                ipc::reply(conn, serde_json::to_vec(&ipc::SendReply { sent, note: note.into() }).unwrap_or_default());
            }
            Request::Status => ipc::reply(conn, serde_json::to_vec(&self.state.ordered()).unwrap_or_default()),
            Request::Quit => std::process::exit(0),
        }
    }

    /// Take config.json and the runtime switches again. A config that does not parse (say, saved
    /// halfway through an edit) keeps the last good one rather than falling back to defaults.
    fn reload(&mut self) {
        self.config_mtime = config_mtime();
        match crate::config::try_load() {
            Ok(cfg) => self.cfg = cfg,
            Err(e) => eprintln!("agentimals: bad config, keeping the last good one: {e}"),
        }
        if !self.cfg.messages && !self.cfg.walkie {
            self.mail.clear();
        }
        if !self.cfg.walkie {
            self.let_all_go();
        }
        self.auto_hide = autohide::load(&autohide_path()).unwrap_or(self.cfg.auto_hide);
        self.muted = crate::sound::load_muted(&mute_path());
        if !self.cfg.read_aloud {
            self.stop_reading();
        }
        self.adopt(true);
        self.changed();
    }

    /// Show `text` in place of the pill for a moment: a runtime switch flipped, or what happened to
    /// something the user did.
    pub(super) fn flash(&mut self, text: &'static str) {
        self.flash = Some((self.clock.now(), text.into()));
        self.dirty = true;
    }

    /// Flash why nothing can be done, with the error sound, as the pill may be out of sight.
    pub(super) fn say_so(&mut self, text: &'static str) {
        self.flash(text);
        self.error_sound();
    }

    pub(super) fn error_sound(&self) {
        if !self.muted && self.live {
            crate::sound::play(Alert::Failed, self.cfg.sample_voice(), self.cfg.volume);
        }
    }

    /// Look up which branch each session is on, for the panel.
    fn find_branches(&mut self) {
        let show = self.cfg.show_branch;
        for s in self.state.sessions.values_mut() {
            s.branch = if show { s.find_branch() } else { None };
        }
    }

    fn changed(&mut self) {
        self.dirty = true;
        // Demo cores (tests, screenshots) keep their made up sessions out of the real state.
        if !self.live {
            return;
        }
        if self.expanded {
            self.find_branches();
        }
        save_state(&self.state);
        // Write critters down for when their sessions are resumed.
        if self.cfg.critters {
            let now = self.clock.now_ms();
            let State { sessions, book, .. } = &mut self.state;
            if sessions.values().fold(false, |acc, s| book.keep(&s.id, s.pet, now) | acc) {
                book.save();
            }
        }
    }

    /// Tell the core how tall the screen it is on is, for the panel to fit.
    pub fn set_screen_height(&mut self, h: Option<f32>) {
        if self.screen_h != h {
            self.screen_h = h;
            self.dirty = true;
        }
    }

    /// Timers: hover intent, reaping dead sessions, interrupt detection.
    pub fn tick(&mut self) {
        let now = self.clock.now();
        // Hover intent: expand after a short dwell, collapse after a short grace.
        if let Some(since) = self.hover_since
            && !self.expanded
            && !self.held_shut
            && self.opens_on_hover()
            && self.press.is_none()
            && now.duration_since(since) > OPEN_AFTER
            && self.hover.is_some_and(|(x, y)| self.on_shape(x, y))
        {
            let aim = self.aim();
            self.set_expanded(true);
            self.aim = aim;
            self.changed();
        }
        if let Some(left) = self.left_at
            && now.duration_since(left) > Duration::from_millis(350)
        {
            self.left_at = None;
            if self.expanded {
                self.set_expanded(false);
                self.pinned = false;
                self.changed();
            }
        }
        // There: the window fits what it shows again.
        if self.morph.is_some() && self.openness().is_none() {
            self.morph = None;
            self.dirty = true;
        }
        if let Some((at, text)) = &self.flash
            && now.duration_since(*at)
                > Duration::from_millis(if matches!(text, std::borrow::Cow::Owned(_)) { 4000 } else { 1500 })
        {
            self.flash = None;
            self.changed();
        }
        self.tick_limits();
        self.tick_walkie();
        if self.speaker.poll(self.cfg.speech_volume) {
            self.speech_changed();
        }
        if self.live {
            crate::headset::set_uses(self.headset_uses());
        }
        let ms = self.clock.now_ms();
        if self.leaving.iter().any(|s| art::gone(s, ms)) {
            self.leaving.retain(|s| !art::gone(s, ms));
            self.dirty = true;
        }
        if now.duration_since(self.last_reap) > Duration::from_secs(2) {
            self.last_reap = now;
            let reaped = self.parting(|core| core.state.reap());
            // Turns cut short (interrupted) or sessions gone take their answers along.
            self.keep_speech();
            self.sync_speech();
            if self.live && config_mtime() != self.config_mtime {
                self.reload();
            }
            let ms = self.clock.now_ms();
            let quiet_after = self.cfg.stuck_after_mins.saturating_mul(60_000);
            let failed = self.state.check_failures(ms);
            for id in &failed {
                self.on_alert(Alert::Failed, Some(id));
            }
            let news = !failed.is_empty()
                | self.state.check_interrupts(ms)
                | self.state.check_limits(ms)
                | self.state.check_quiet(ms, quiet_after)
                | self.state.check_titles();
            self.children.reap();
            let live: std::collections::HashSet<_> = self.state.sessions.keys().cloned().collect();
            self.dismissed.retain(|k, _| live.contains(k));
            self.drop_unsent();
            if reaped || news {
                self.changed();
            }
            // Elapsed times in the panel tick over, and branches get switched without an event.
            if self.expanded {
                if self.live {
                    self.find_branches();
                }
                self.dirty = true;
            }
        }
    }

    /// Tick the limit countdown, announce when the limit lifts, follow the window reset.
    fn tick_limits(&mut self) {
        let now = self.clock.now_ms();
        match self.state.limits.blocked(now) {
            Some(hit) => {
                let key = (hit.until - now).div_ceil(1000);
                if self.countdown_key != Some(key) {
                    self.countdown_key = Some(key);
                    self.dirty = true;
                }
            }
            None => {
                if self.state.limits.hit.take().is_some() {
                    if self.countdown_key.is_some() {
                        self.flash("limit reset");
                        self.on_alert(Alert::Done, None);
                    }
                    self.changed();
                }
                self.countdown_key = None;
            }
        }
        let ring = self.state.limits.session_used(now).map(|p| (p * 10.0).round() as u32);
        if ring != self.ring_key {
            self.ring_key = ring;
            self.dirty = true;
        }
    }
}
