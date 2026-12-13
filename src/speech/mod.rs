//! Answers read aloud, when asked: each finished turn's answer is made into audio by a text to
//! speech server as it lands, and kept until the user clicks for it.

pub mod text;
#[cfg(any(target_os = "linux", test))]
mod wake;

use crate::session::Speech;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Where answers are spoken, from the config.
#[derive(Clone, Debug)]
pub struct Voice {
    /// An OpenAI compatible `/v1/audio/speech` endpoint.
    pub url: String,
    pub model: String,
    pub voice: String,
    /// How fast it speaks, 1 being the voice's own pace; the server's default when not given.
    pub speed: Option<f32>,
}

/// How far a clip got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Made {
    Making,
    Ready,
    Failed,
}

struct Clip {
    /// The session's `since` as the turn ended: the clip is of that turn, and goes when it is over.
    /// None for one made early, from what the agent said it will say, while its turn still goes
    /// on: it is not heard or shown until the turn ends and takes it.
    turn: Option<u64>,
    /// What is read, and in which voice: a turn takes an early clip only if they are the same.
    said: String,
    voice: String,
    path: PathBuf,
    made: Arc<Mutex<Made>>,
    /// As last looked at, to tell when it got further.
    seen: Made,
    heard: bool,
    /// Asked for while it was being made: play it once it is.
    wanted: bool,
}

/// The clips of sessions' last answers, and the one playing.
pub struct Speaker {
    dir: PathBuf,
    clips: HashMap<String, Clip>,
    playing: Option<(String, player::Playing)>,
    /// The session whose answer was played last, to reply to.
    last: Option<String>,
}

impl Speaker {
    /// Clips kept in `dir`.
    pub fn new(dir: PathBuf) -> Speaker {
        Speaker { dir, clips: HashMap::new(), playing: None, last: None }
    }

    /// Have `answer`, the last of session `id`'s turn that ended at `turn`, made into audio. Any
    /// clip it had before goes, unless it was made early of the same: that one is this turn's now.
    pub fn make(&mut self, id: &str, turn: u64, answer: &str, voice: &Voice) {
        let said = text::for_ear(answer, text::MAX_CHARS);
        if let Some(clip) = self.clips.get_mut(id).filter(|c| {
            let failed = *c.made.lock().unwrap_or_else(|p| p.into_inner()) == Made::Failed;
            c.turn.is_none() && c.said == said && c.voice == voice.voice && !failed
        }) {
            clip.turn = Some(turn);
            return;
        }
        self.start(id, Some(turn), said, voice);
    }

    /// Start on what session `id` is going to say when its turn ends, so that it is ready by then.
    pub fn make_early(&mut self, id: &str, answer: &str, voice: &Voice) {
        let said = text::for_ear(answer, text::MAX_CHARS);
        self.start(id, None, said, voice);
    }

    /// Let go of what was made early for session `id`, as its turn ended without taking it.
    pub fn drop_early(&mut self, id: &str) {
        if self.clips.get(id).is_some_and(|c| c.turn.is_none()) {
            self.drop_clip(id);
        }
    }

    fn start(&mut self, id: &str, turn: Option<u64>, said: String, voice: &Voice) {
        self.drop_clip(id);
        if said.is_empty() {
            return;
        }
        if let Err(e) = crate::private::create_dir(&self.dir) {
            eprintln!("agentimals: read aloud: {e}");
            return;
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let path = self.dir.join(format!("{}-{stamp}.wav", file_safe(id)));
        let made = Arc::new(Mutex::new(Made::Making));
        let (out, done, asked, text) = (path.clone(), made.clone(), voice.clone(), said.clone());
        std::thread::spawn(move || {
            let result = fetch(&asked, &text, &out);
            if let Err(e) = &result {
                eprintln!("agentimals: read aloud: {e}");
            }
            *done.lock().unwrap_or_else(|p| p.into_inner()) = if result.is_ok() { Made::Ready } else { Made::Failed };
            // Its clip went while it was being made: nobody will play or remove it.
            if Arc::strong_count(&done) == 1 {
                let _ = std::fs::remove_file(&out);
            }
        });
        let voice = voice.voice.clone();
        let clip = Clip { turn, said, voice, path, made, seen: Made::Making, heard: false, wanted: false };
        self.clips.insert(id.to_string(), clip);
    }

    /// What there is to hear of session `id`'s answer.
    pub fn state(&self, id: &str) -> Option<Speech> {
        if self.playing.as_ref().is_some_and(|(p, _)| p == id) {
            return Some(Speech::Playing);
        }
        let clip = self.clips.get(id).filter(|c| c.turn.is_some())?;
        match clip.seen {
            Made::Making => Some(Speech::Making),
            Made::Ready if clip.heard => Some(Speech::Heard),
            Made::Ready => Some(Speech::Unheard),
            Made::Failed => None,
        }
    }

    /// Play session `id`'s answer if it has not been heard yet, or as soon as it is made. Returns
    /// whether that changed anything.
    pub fn play_unheard(&mut self, id: &str, volume: f32) -> bool {
        match self.state(id) {
            Some(Speech::Unheard) => self.play(id, volume),
            Some(Speech::Making) => self.clips.get_mut(id).is_some_and(|c| !std::mem::replace(&mut c.wanted, true)),
            _ => false,
        }
    }

    /// Stop session `id`'s answer while it plays, or play it (again). Returns whether that changed
    /// anything.
    pub fn toggle(&mut self, id: &str, volume: f32) -> bool {
        match self.state(id) {
            Some(Speech::Playing) => {
                self.stop();
                true
            }
            Some(Speech::Heard | Speech::Unheard) => self.play(id, volume),
            Some(Speech::Making) => self.play_unheard(id, volume),
            None => false,
        }
    }

    /// Whether an answer is playing.
    pub fn playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Whether what plays is a session's answer, to reply to, and not an announcement.
    pub fn playing_answer(&self) -> bool {
        self.playing.as_ref().is_some_and(|(id, _)| is_session(id))
    }

    /// The session whose answer was played last.
    pub fn last_played(&self) -> Option<&str> {
        self.last.as_deref()
    }

    /// Stop whatever plays. Returns whether something did.
    pub fn stop(&mut self) -> bool {
        match self.playing.take() {
            Some((_, mut playing)) => {
                playing.stop();
                true
            }
            None => false,
        }
    }

    fn play(&mut self, id: &str, volume: f32) -> bool {
        self.stop();
        let Some(clip) = self.clips.get_mut(id).filter(|c| c.seen == Made::Ready) else { return false };
        clip.heard = true;
        clip.wanted = false;
        if is_session(id) {
            self.last = Some(id.to_string());
        }
        match player::play(&clip.path, volume) {
            Ok(playing) => self.playing = Some((id.to_string(), playing)),
            Err(e) => eprintln!("agentimals: read aloud: {e}"),
        }
        true
    }

    /// Catch up with clips being made and played. Returns true when what is to be drawn changed.
    pub fn poll(&mut self, volume: f32) -> bool {
        let mut changed = false;
        if self.playing.as_mut().is_some_and(|(_, p)| p.finished()) {
            self.playing = None;
            changed = true;
        }
        let mut wanted = None;
        for (id, clip) in &mut self.clips {
            let made = *clip.made.lock().unwrap_or_else(|p| p.into_inner());
            if made != clip.seen {
                clip.seen = made;
                changed = true;
                if made == Made::Ready && clip.wanted {
                    wanted = Some(id.clone());
                }
            }
        }
        if let Some(id) = wanted {
            self.play(&id, volume);
        }
        changed
    }

    /// Keep the clips of sessions whose turn they are of is still the last, by `current`: none for
    /// a session that is gone, else the turn it finished while it is still done. A clip made early
    /// stays as long as its session. Returns true when one went.
    pub fn keep(&mut self, current: impl Fn(&str) -> Option<Option<u64>>) -> bool {
        let kept = |id: &str, clip: &Clip| match (clip.turn, current(id)) {
            (None, now) => now.is_some(),
            (Some(turn), now) => now == Some(Some(turn)),
        };
        let gone: Vec<String> =
            self.clips.iter().filter(|(id, clip)| !kept(id, clip)).map(|(id, _)| id.clone()).collect();
        for id in &gone {
            self.drop_clip(id);
        }
        !gone.is_empty()
    }

    /// Forget every clip, as reading aloud was turned off.
    pub fn clear(&mut self) {
        let ids: Vec<String> = self.clips.keys().cloned().collect();
        for id in ids {
            self.drop_clip(&id);
        }
    }

    fn drop_clip(&mut self, id: &str) {
        if self.playing.as_ref().is_some_and(|(p, _)| p == id) {
            self.stop();
        }
        if let Some(clip) = self.clips.remove(id) {
            // One still being made is removed by its thread when done.
            let _ = std::fs::remove_file(&clip.path);
        }
    }

    /// Clear out clips an earlier run left behind.
    pub fn sweep(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        for entry in entries.flatten() {
            if entry.path().extension().is_some_and(|e| e == "wav" || e == "part") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(test)]
impl Speaker {
    /// A clip of session `id`'s turn ending at `turn` as if a server had made it, seen as made at
    /// the next `poll`.
    pub(crate) fn made(&mut self, id: &str, turn: u64) {
        self.made_as(id, Some(turn), "", "");
    }

    /// As if session `id`'s answer had just been played.
    pub(crate) fn heard(&mut self, id: &str) {
        self.last = Some(id.to_string());
    }

    /// As if `id`'s clip were playing, for a minute.
    #[cfg(unix)]
    pub(crate) fn plays(&mut self, id: &str) {
        self.playing = Some((id.to_string(), player::stand_in()));
    }

    /// A clip as `made`, of turn `turn` (None: made early), saying `said` in `voice`.
    pub(crate) fn made_as(&mut self, id: &str, turn: Option<u64>, said: &str, voice: &str) {
        let path = self.dir.join(format!("{}.wav", file_safe(id)));
        let made = Arc::new(Mutex::new(Made::Ready));
        let (said, voice) = (said.to_string(), voice.to_string());
        let clip = Clip { turn, said, voice, path, made, seen: Made::Making, heard: false, wanted: false };
        self.clips.insert(id.into(), clip);
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Ids starting with @ are announcements, not a session's answer to reply to.
fn is_session(id: &str) -> bool {
    !id.starts_with('@')
}

/// A session id as part of a file name.
fn file_safe(id: &str) -> String {
    id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect()
}

/// What the speech endpoint is asked for.
fn request(voice: &Voice, said: &str) -> String {
    let mut body = serde_json::json!({
        "model": voice.model,
        "voice": voice.voice,
        "input": said,
        "response_format": "wav",
    });
    if let Some(speed) = voice.speed {
        body["speed"] = speed.into();
    }
    body.to_string()
}

/// A `curl` that gives up after `secs` seconds, for the speech servers: it is there on every
/// platform, and an HTTP client of our own would bring TLS and much more along for a request now
/// and then. Failures come out on stderr.
pub(crate) fn curl(secs: u32) -> std::process::Command {
    let mut cmd = std::process::Command::new("curl");
    cmd.args(["--silent", "--show-error", "--fail", "--max-time", &secs.to_string()]);
    cmd.stderr(std::process::Stdio::piped());
    crate::proc::no_console(&mut cmd);
    cmd
}

/// Have `said` spoken by the endpoint into a WAV file at `out`.
fn fetch(voice: &Voice, said: &str, out: &std::path::Path) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;
    let part = out.with_extension("part");
    let mut cmd = curl(180);
    cmd.args(["--header", "Content-Type: application/json", "--data-binary", "@-", "--output"])
        .arg(&part)
        .arg(&voice.url)
        .stdin(Stdio::piped())
        .stdout(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("could not run curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(request(voice, said).as_bytes()).map_err(|e| e.to_string())?;
    }
    let done = child.wait_with_output().map_err(|e| e.to_string())?;
    if !done.status.success() {
        let _ = std::fs::remove_file(&part);
        let why = String::from_utf8_lossy(&done.stderr);
        return Err(format!("no audio from {} (is the speech server running?): {}", voice.url, why.trim()));
    }
    std::fs::rename(&part, out).map_err(|e| e.to_string())
}

/// Where the sound in a WAV file is.
#[cfg(any(target_os = "linux", windows, test))]
struct Sound {
    /// Where it starts, right after the four bytes that say its size.
    at: usize,
    /// Its size in bytes as the file says it; None when it was written as it streamed, so that the
    /// file does not know.
    size: Option<usize>,
    /// Samples a second, and the bytes of one for every channel.
    rate: u32,
    block: u16,
}

/// Find the sound in a WAV file.
#[cfg(any(target_os = "linux", windows, test))]
fn sound(bytes: &[u8]) -> Option<Sound> {
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = at + 8;
        if id == b"fmt " {
            let rate = u32::from_le_bytes(bytes.get(body + 4..body + 8)?.try_into().ok()?);
            let block = u16::from_le_bytes(bytes.get(body + 12..body + 14)?.try_into().ok()?);
            format = Some((rate, block));
        } else if id == b"data" {
            let (rate, block) = format.filter(|&(rate, block)| rate > 0 && block > 0)?;
            let size = Some(size).filter(|&size| size > 0 && size <= bytes.len() - body);
            return Some(Sound { at: body, size, rate, block });
        }
        at = body + size + (size & 1);
    }
    None
}

/// How many seconds a WAV file plays, from its header; the bytes after it when that does not say.
#[cfg(any(windows, test))]
fn wav_secs(bytes: &[u8]) -> Option<f32> {
    let sound = sound(bytes)?;
    let size = sound.size.unwrap_or(bytes.len() - sound.at);
    Some(size as f32 / (sound.rate * u32::from(sound.block)) as f32)
}

/// A WAV file with `time` of silence ahead of its sound.
#[cfg(any(target_os = "linux", test))]
fn with_silence(bytes: &[u8], time: std::time::Duration) -> Option<Vec<u8>> {
    let sound = sound(bytes)?;
    let silence = (time.as_secs_f32() * sound.rate as f32) as usize * usize::from(sound.block);
    let mut out = bytes[..sound.at].to_vec();
    if let Some(size) = sound.size {
        let grown = |size: usize| u32::try_from(size + silence).ok();
        out[sound.at - 4..].copy_from_slice(&grown(size)?.to_le_bytes());
        let whole = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
        out[4..8].copy_from_slice(&grown(whole)?.to_le_bytes());
    }
    out.resize(sound.at + silence, 0);
    out.extend(&bytes[sound.at..]);
    Some(out)
}

#[cfg(not(windows))]
mod player {
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};

    /// A player process, and the file made for it alone, if any.
    pub struct Playing(Child, Option<PathBuf>);

    impl Drop for Playing {
        fn drop(&mut self) {
            if let Some(made) = &self.1 {
                let _ = std::fs::remove_file(made);
            }
        }
    }

    impl Playing {
        pub fn finished(&mut self) -> bool {
            !matches!(self.0.try_wait(), Ok(None))
        }

        pub fn stop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Something that plays nothing for a minute.
    #[cfg(test)]
    pub fn stand_in() -> Playing {
        Playing(Command::new("sleep").arg("60").spawn().unwrap(), None)
    }

    /// The clip at `path` with silence ahead, for a headset to wake up in, if it goes to one that
    /// sleeps.
    #[cfg(target_os = "linux")]
    fn led(path: &Path) -> Option<PathBuf> {
        /// How long the headset gets. Too short and it misses the first word.
        const WAKING: std::time::Duration = std::time::Duration::from_millis(800);
        if !super::wake::headset_sleeps() {
            return None;
        }
        let led = path.with_extension("led.wav");
        std::fs::write(&led, super::with_silence(&std::fs::read(path).ok()?, WAKING)?).ok()?;
        Some(led)
    }

    #[cfg(not(target_os = "linux"))]
    fn led(_path: &Path) -> Option<PathBuf> {
        None
    }

    pub fn play(path: &Path, volume: f32) -> std::io::Result<Playing> {
        let volume = volume.to_string();
        let mut cmd = if cfg!(target_os = "macos") { Command::new("afplay") } else { Command::new("pw-play") };
        if cfg!(target_os = "macos") {
            cmd.args(["-v", &volume]);
        } else {
            cmd.args(["--volume", &volume]);
        }
        let led = led(path);
        cmd.arg(led.as_deref().unwrap_or(path));
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        cmd.spawn().map(|child| Playing(child, led))
    }
}

#[cfg(windows)]
mod player {
    use std::path::Path;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};

    /// PlaySound plays one sound at a time and does not tell when it is done: it is done when its
    /// length has gone by.
    pub struct Playing(Instant);

    impl Playing {
        pub fn finished(&mut self) -> bool {
            Instant::now() >= self.0
        }

        pub fn stop(&mut self) {
            unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
        }
    }

    /// PlaySound has no volume control; the system volume applies.
    pub fn play(path: &Path, _volume: f32) -> std::io::Result<Playing> {
        let secs = std::fs::read(path).ok().and_then(|b| super::wav_secs(&b)).unwrap_or(0.0);
        let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
        let ok = unsafe { PlaySoundW(wide.as_ptr(), std::ptr::null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
        if ok == 0 {
            return Err(std::io::Error::other("PlaySound failed"));
        }
        Ok(Playing(Instant::now() + Duration::from_secs_f32(secs)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speaker(name: &str) -> Speaker {
        let dir = std::env::temp_dir().join(format!("agentimals-speech-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Speaker::new(dir)
    }

    fn ready(sp: &mut Speaker, id: &str, turn: u64) {
        sp.made(id, turn);
    }

    #[test]
    fn a_clip_tells_when_it_is_made_and_is_unheard_until_played() {
        let mut sp = speaker("made");
        ready(&mut sp, "a", 5);
        assert_eq!(sp.state("a"), Some(Speech::Making));
        assert!(sp.poll(1.0));
        assert_eq!(sp.state("a"), Some(Speech::Unheard));
        assert!(!sp.poll(1.0));
        assert_eq!(sp.state("b"), None);
    }

    #[test]
    fn clips_go_with_their_turn() {
        let mut sp = speaker("turn");
        ready(&mut sp, "a", 5);
        ready(&mut sp, "b", 7);
        assert!(!sp.keep(|id| Some(Some(if id == "a" { 5 } else { 7 }))));
        // `a` started another turn, `b` is gone.
        assert!(sp.keep(|id| if id == "a" { Some(Some(9)) } else { None }));
        assert!(sp.clips.is_empty());
    }

    fn fox() -> Voice {
        Voice { url: "http://127.0.0.1:9/none".into(), model: "kokoro".into(), voice: "am_puck".into(), speed: None }
    }

    #[test]
    fn a_clip_made_early_is_hidden_until_its_turn_takes_it() {
        let mut sp = speaker("early");
        sp.made_as("a", None, "All done.", "am_puck");
        sp.poll(1.0);
        assert_eq!(sp.state("a"), None, "not before the turn ends");
        assert!(!sp.play_unheard("a", 1.0));
        // Kept while the turn goes on, and while the session is there.
        assert!(!sp.keep(|_| Some(None)));
        let early = sp.clips["a"].made.clone();
        sp.make("a", 7, "All done.", &fox());
        assert!(Arc::ptr_eq(&early, &sp.clips["a"].made), "taken, not made again");
        assert_eq!(sp.state("a"), Some(Speech::Unheard));
        assert!(!sp.keep(|_| Some(Some(7))));
    }

    #[test]
    fn a_turn_ending_on_something_else_makes_it_anew() {
        let mut sp = speaker("anew");
        sp.made_as("a", None, "All done.", "am_puck");
        let early = sp.clips["a"].made.clone();
        sp.make("a", 7, "Something else.", &fox());
        assert!(!Arc::ptr_eq(&early, &sp.clips["a"].made));
        assert_eq!(sp.clips["a"].turn, Some(7));
        // Same words in another voice too.
        sp.made_as("b", None, "All done.", "bm_fable");
        let early = sp.clips["b"].made.clone();
        sp.make("b", 7, "All done.", &fox());
        assert!(!Arc::ptr_eq(&early, &sp.clips["b"].made));
    }

    #[test]
    fn what_was_made_early_goes_with_its_session_or_the_next_prompt() {
        let mut sp = speaker("early-gone");
        sp.made_as("a", None, "Hi.", "v");
        sp.made_as("b", None, "Hi.", "v");
        sp.made("c", 3);
        sp.drop_early("a");
        sp.drop_early("c");
        assert!(!sp.clips.contains_key("a"));
        assert!(sp.clips.contains_key("c"), "only early ones");
        assert!(sp.keep(|id| (id == "c").then_some(Some(3))));
        assert!(!sp.clips.contains_key("b"));
    }

    #[test]
    fn asking_while_it_is_made_waits_for_it() {
        let mut sp = speaker("wait");
        ready(&mut sp, "a", 5);
        assert!(sp.play_unheard("a", 1.0));
        assert!(sp.clips["a"].wanted);
        // Asking again changes nothing.
        assert!(!sp.play_unheard("a", 1.0));
    }

    #[test]
    fn an_empty_answer_makes_no_clip() {
        let mut sp = speaker("empty");
        let voice = Voice { url: "http://127.0.0.1:9/none".into(), model: "m".into(), voice: "v".into(), speed: None };
        sp.make("a", 1, "```\n```", &voice);
        // Code alone still says there is code; only nothing at all makes nothing.
        assert!(sp.clips.contains_key("a"));
        sp.make("b", 1, "  \n\n", &voice);
        assert!(!sp.clips.contains_key("b"));
        sp.clear();
        let _ = std::fs::remove_dir_all(&sp.dir);
    }

    #[test]
    fn requests_ask_for_wav() {
        let mut voice = Voice { url: String::new(), model: "kokoro".into(), voice: "bm_fable".into(), speed: None };
        let v: serde_json::Value = serde_json::from_str(&request(&voice, "Hi \"there\"")).unwrap();
        assert_eq!(v["input"], "Hi \"there\"");
        assert_eq!((v["model"].as_str(), v["voice"].as_str()), (Some("kokoro"), Some("bm_fable")));
        assert_eq!(v["response_format"], "wav");
        assert!(v.get("speed").is_none());
        voice.speed = Some(1.25);
        let v: serde_json::Value = serde_json::from_str(&request(&voice, "Hi")).unwrap();
        assert_eq!(v["speed"], 1.25);
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_safe("../a b/c-1"), "abc-1");
    }

    #[test]
    fn wav_length_from_the_header() {
        let mut w = Vec::new();
        w.extend(b"RIFF");
        w.extend(0u32.to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend([1, 0, 1, 0]);
        w.extend(24_000u32.to_le_bytes());
        w.extend(48_000u32.to_le_bytes());
        w.extend([2, 0, 16, 0]);
        w.extend(b"data");
        w.extend(96_000u32.to_le_bytes());
        w.extend(vec![0u8; 96_000]);
        assert_eq!(wav_secs(&w), Some(2.0));
        // Streamed: no size given.
        let at = w.len() - 96_000 - 4;
        w[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(wav_secs(&w), Some(2.0));
        assert_eq!(wav_secs(b"nope"), None);
    }

    /// A WAV file of mono 16 bit `samples`, 1000 a second, its size said to be `size`.
    fn wav(samples: &[i16], size: u32) -> Vec<u8> {
        let mut w = b"RIFF\x00\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00".to_vec();
        w.extend(1_000u32.to_le_bytes());
        w.extend(2_000u32.to_le_bytes());
        w.extend([2, 0, 16, 0]);
        w.extend(b"data");
        w.extend(size.to_le_bytes());
        w.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        w
    }

    #[test]
    fn silence_goes_ahead_of_what_is_said() {
        let half = std::time::Duration::from_millis(500);
        let mut said = vec![0i16; 500];
        said.extend([7; 100]);
        let led = with_silence(&wav(&[7; 100], 200), half).unwrap();
        assert_eq!(led[40..], wav(&said, 1_200)[40..]);
        assert_eq!(wav_secs(&led), Some(0.6));
        // Streamed: the size stays unknown.
        assert_eq!(with_silence(&wav(&[7; 100], u32::MAX), half).unwrap()[40..], wav(&said, u32::MAX)[40..]);
        assert_eq!(with_silence(b"nope", half), None);
    }
}
