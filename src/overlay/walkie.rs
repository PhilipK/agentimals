//! Walkie talkie in the overlay: the finished turns waiting for a spoken reply, and talking to one.
//! See `crate::walkie` for the whole round trip.

use super::Core;
use super::messages::can_message;
use crate::ear::Ear;
use crate::gamepad::Pad;
use crate::headset::{Tap, Uses};
use crate::session::{Alert, Busy, Speech, Status, Walk};
use crate::walkie::Recording;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Hands a waiting hook its reply (`Some`) or lets it go without one (`None`). Returns whether the
/// hook was still there to take it.
pub(super) type Answer = Box<dyn FnOnce(Option<&str>) -> bool + Send>;

/// Longest a recording runs before it is sent on its own, in case the second press never comes.
const LONGEST_TALK: Duration = Duration::from_secs(90);

/// A controller's talk button let go sooner than this was a slip, not something said.
const SHORTEST_TALK: Duration = Duration::from_millis(400);

/// A controller's listen button held this long asks who needs the user.
const ROLL_CALL_AFTER: Duration = Duration::from_millis(600);

/// The animal calls this long into a recording at the latest. A Bluetooth headset takes a second or
/// two to switch its microphone on, and gives digital silence until then.
const CALL_BY: Duration = Duration::from_secs(2);

/// A hands free reply goes after this long a silence.
const QUIET_SENDS: Duration = Duration::from_millis(2500);

/// A hands free reply is dropped with nothing said this long after the call.
const NOTHING_SAID: Duration = Duration::from_secs(6);

/// How long after an answer the headset can still reply to it.
const ANSWERABLE: Duration = Duration::from_secs(60);

/// How long a reply that did not go shows so.
const FAILED_SHOWS: Duration = Duration::from_millis(2500);

/// The clip the roll call is read into, among the sessions' answers.
pub(super) const ROLL_CALL: &str = "@roll-call";

/// Who talking goes to when there is no session to answer: a new agent, started with what is said.
pub(super) const NEW_AGENT: &str = "@new-agent";

struct Waiter {
    answer: Answer,
    since: Instant,
}

/// What a transcription thread leaves for the overlay.
type Written = Arc<Mutex<Option<Result<String, String>>>>;

#[derive(Default)]
enum Talk {
    #[default]
    Idle,
    Recording {
        to: String,
        rec: Recording,
        since: Instant,
        ear: Box<Ear>,
        /// When the animal called: the user can talk from there on.
        called: Option<Instant>,
        /// No button says when the user is done: it sends itself once they stop talking.
        hands_free: bool,
    },
    Writing {
        to: String,
        done: Written,
    },
}

/// What a recording is ready for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Wait,
    /// Have the animal call: the microphone is live.
    Call,
    Send,
    Drop,
}

/// What a recording that has run for `recorded` is ready for, `called` after the animal's call.
pub(super) fn step(hands_free: bool, recorded: Duration, called: Option<Duration>, ear: &Ear) -> Step {
    match called {
        None if ear.live() || recorded >= CALL_BY => Step::Call,
        Some(_) if hands_free && ear.spoke() && ear.quiet() >= QUIET_SENDS => Step::Send,
        Some(since) if hands_free && !ear.spoke() && since >= NOTHING_SAID => Step::Drop,
        _ => Step::Wait,
    }
}

/// Finished turns waiting for a reply, and the reply being made.
#[derive(Default)]
pub(super) struct Walkie {
    waiting: HashMap<String, Waiter>,
    talk: Talk,
    /// When the controller's listen button went down, while it is held and not used up.
    listen_down: Option<Instant>,
    /// The roll call was asked for by holding the listen button this time.
    roll_called: bool,
    /// The recording is the controller's talk button's, held down.
    talk_held: bool,
    /// When an answer was last heard playing, until a reply went: the headset can reply to it.
    pub(super) heard_at: Option<Instant>,
    /// The session a reply to just failed, and when.
    failed: Option<(String, Instant)>,
    /// Where the session last heard from works, and the kitty or iTerm2 it runs in: a new agent
    /// starts there.
    dir: Option<String>,
    kitty: Option<String>,
    iterm: bool,
}

impl Walkie {
    /// Whether the user is being recorded.
    pub(super) fn recording(&self) -> bool {
        matches!(self.talk, Talk::Recording { .. })
    }

    /// As if the headset had just started recording a reply to session `to`, heard so far by `ear`.
    #[cfg(all(test, unix))]
    pub(super) fn records(&mut self, to: &str, ear: Ear, since: Instant) {
        let rec = Recording::stand_in(std::path::Path::new("/nowhere/talk.wav"));
        let (to, ear) = (to.to_string(), Box::new(ear));
        self.talk = Talk::Recording { to, rec, since, ear, called: None, hands_free: true };
    }

    /// Whether the animal called, and whether the user was heard talking.
    #[cfg(all(test, unix))]
    pub(super) fn called_and_spoke(&self) -> Option<(bool, bool)> {
        match &self.talk {
            Talk::Recording { called, ear, .. } => Some((called.is_some(), ear.spoke())),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn waits(&self, id: &str) -> bool {
        self.waiting.contains_key(id)
    }
}

impl Core {
    /// A finished turn of `session` waits for a spoken reply, through `answer`. One that waited
    /// before for the same session is let go.
    pub(super) fn wait_for_reply(&mut self, session: &str, answer: Answer) {
        if !self.cfg.walkie {
            answer(None);
            return;
        }
        let id = self.state.shown_as(session).to_string();
        let waiter = Waiter { answer, since: self.clock.now() };
        if let Some(old) = self.walkie.waiting.insert(id, waiter) {
            (old.answer)(None);
        }
    }

    /// Note where session `id` works and runs, from one of its hook events.
    pub(super) fn remember_place(&mut self, id: Option<&str>, origin: &crate::session::Origin) {
        if let Some(s) = id.and_then(|id| self.state.sessions.get(id)) {
            self.walkie.dir = Some(s.cwd.clone());
        }
        if let Some(to) = &origin.kitty_listen_on {
            (self.walkie.kitty, self.walkie.iterm) = (Some(to.clone()), false);
        } else if origin.iterm_session_id.is_some() {
            (self.walkie.kitty, self.walkie.iterm) = (None, true);
        }
    }

    /// Let session `id`'s waiting hook go without a reply: the user went on in its terminal.
    pub(super) fn let_go(&mut self, id: &str) {
        if let Some(w) = self.walkie.waiting.remove(id) {
            (w.answer)(None);
        }
    }

    /// Let every waiting hook go, as walkie talkie was turned off.
    pub(super) fn let_all_go(&mut self) {
        for (_, w) in self.walkie.waiting.drain() {
            (w.answer)(None);
        }
        if let Talk::Recording { rec, .. } = std::mem::take(&mut self.walkie.talk) {
            rec.cancel();
        }
    }

    /// `agentimals talk`, one button for all of it: play the answer not heard yet, else start
    /// talking to the session heard last (else the one that finished last), and stop and send what
    /// was said. Pressed while an answer plays, it cuts it short to answer it.
    pub(super) fn talk(&mut self) {
        match std::mem::take(&mut self.walkie.talk) {
            Talk::Recording { to, rec, .. } => self.write_down(to, rec.finish()),
            writing @ Talk::Writing { .. } => {
                self.walkie.talk = writing;
                self.say_so("still writing it down");
            }
            Talk::Idle if self.cfg.walkie && !self.speaker.playing() && self.play_first_unheard() => {
                self.speech_changed();
            }
            Talk::Idle => self.start_talking(false),
        }
    }

    /// A walkie talkie button on a game controller went down or up.
    pub(super) fn pad(&mut self, button: Pad, down: bool) {
        if !self.cfg.walkie {
            return;
        }
        let now = self.clock.now();
        match (button, down) {
            (Pad::Talk, true) => {
                if matches!(self.walkie.talk, Talk::Idle) {
                    self.start_talking(false);
                    self.walkie.talk_held = self.walkie.recording();
                }
            }
            (Pad::Talk, false) => {
                if std::mem::take(&mut self.walkie.talk_held) {
                    let slip = matches!(&self.walkie.talk, Talk::Recording { since, .. } if now.duration_since(*since) < SHORTEST_TALK);
                    if slip {
                        self.cancel_talk("hold to talk");
                    } else {
                        self.talk();
                    }
                }
            }
            (Pad::Listen, true) if self.walkie.talk_held => {
                self.walkie.talk_held = false;
                self.cancel_talk("cancelled");
            }
            (Pad::Listen, true) => {
                self.walkie.listen_down = Some(now);
                self.walkie.roll_called = false;
            }
            (Pad::Listen, false) => {
                if self.walkie.listen_down.take().is_some() && !self.walkie.roll_called {
                    self.listen();
                }
            }
        }
    }

    /// What a headset's buttons can do now.
    pub(super) fn headset_uses(&self) -> Uses {
        if !self.cfg.headset {
            return Uses::default();
        }
        let w = &self.walkie;
        let heard = w.heard_at.is_some_and(|at| self.clock.since(at) < ANSWERABLE);
        Uses {
            send: w.recording() && !w.talk_held,
            stop: self.speaker.playing(),
            play: self.cfg.read_aloud && self.first_unheard().is_some(),
            reply: self.cfg.walkie && matches!(w.talk, Talk::Idle) && (heard || self.speaker.playing_answer()),
        }
    }

    /// A tap on a headset: play stops the answer playing or plays the next one, previous replies to
    /// the one just heard, and either sends what is being said.
    pub(super) fn headset(&mut self, tap: Tap) {
        let uses = self.headset_uses();
        match tap {
            // Before the call nothing can have been said: the user tapped again as nothing seemed to
            // happen.
            Tap::Play | Tap::Previous if uses.send => {
                if matches!(self.walkie.talk, Talk::Recording { called: Some(_), .. }) {
                    self.talk();
                }
            }
            Tap::Play if uses.stop || uses.play => {
                if !self.speaker.stop() {
                    self.play_first_unheard();
                }
                self.speech_changed();
            }
            Tap::Previous if uses.reply => self.start_talking(true),
            _ => {}
        }
    }

    /// Throw away what is being recorded.
    fn cancel_talk(&mut self, why: &str) {
        if let Talk::Recording { to, rec, .. } = std::mem::take(&mut self.walkie.talk) {
            rec.cancel();
            self.failed_on(to, why);
        }
    }

    /// Read out who needs the user: questions and failures first, then finished turns, then the
    /// ones at work.
    fn roll_call(&mut self) {
        let Some(voice) = self.cfg.reader(None).filter(|_| self.live) else {
            return self.say_so("read aloud is off");
        };
        let text = self.roll_call_text();
        self.speaker.stop();
        self.speaker.make(ROLL_CALL, 0, &text, &voice);
        self.speaker.play_unheard(ROLL_CALL, self.cfg.speech_volume);
        self.speech_changed();
    }

    pub(super) fn roll_call_text(&self) -> String {
        let mut lines: Vec<(u8, u64, String)> = Vec::new();
        for s in self.view().sessions {
            let who = s.critter.as_ref().map_or_else(
                || s.cwd.rsplit(['/', '\\']).find(|p| !p.is_empty()).unwrap_or("A session").to_string(),
                |c| capitalized(c.animal.name()),
            );
            let line = match s.status {
                Status::NeedsInput => (0, format!("{who} needs you.")),
                Status::Error => (1, format!("{who} failed.")),
                Status::Done if s.speech == Some(Speech::Unheard) => (2, format!("{who} is done, not heard yet.")),
                Status::Done => (3, format!("{who} is done.")),
                Status::Working => (4, format!("{who} is working.")),
                Status::Idle => continue,
            };
            lines.push((line.0, s.since, line.1));
        }
        lines.sort_by_key(|(rank, since, _)| (*rank, *since));
        if lines.is_empty() {
            return "Nobody is at work.".into();
        }
        lines.into_iter().map(|(_, _, line)| line).collect::<Vec<_>>().join(" ")
    }

    /// Record what the user says. With `hands_free`, it sends itself when they stop talking.
    fn start_talking(&mut self, hands_free: bool) {
        if !self.cfg.walkie {
            return self.say_so("walkie talkie is off");
        }
        let to = self.talk_target().unwrap_or_else(|| NEW_AGENT.to_string());
        // Not the answer into the microphone.
        if self.speaker.stop() {
            self.speech_changed();
        }
        if !self.live {
            return;
        }
        let path = match talk_file() {
            Ok(path) => path,
            Err(e) => {
                eprintln!("agentimals: talk: {e}");
                return self.say_so("could not record");
            }
        };
        match crate::walkie::record(&path) {
            Ok(rec) => {
                if to == NEW_AGENT {
                    self.flash = Some((self.clock.now(), "new agent: say what to do".into()));
                }
                let (since, ear) = (self.clock.now(), Box::new(Ear::new(&path)));
                self.walkie.talk = Talk::Recording { to, rec, since, ear, called: None, hands_free };
                self.dirty = true;
            }
            Err(e) => {
                eprintln!("agentimals: talk: {e}");
                self.say_so("could not record");
            }
        }
    }

    /// Have the recording at `wav` written down by the speech to text server, for session `to`.
    fn write_down(&mut self, to: String, wav: PathBuf) {
        let done: Written = Arc::default();
        let (url, model, out) = (self.cfg.transcribe_url.clone(), self.cfg.transcribe_model.clone(), done.clone());
        std::thread::spawn(move || {
            let text = crate::walkie::transcribe(&url, &model, &wav);
            let _ = std::fs::remove_file(&wav);
            *out.lock().unwrap_or_else(|p| p.into_inner()) = Some(text);
        });
        self.walkie.talk = Talk::Writing { to, done };
        self.dirty = true;
    }

    /// Timers: a recording that runs too long, a reply written down, waits that are over.
    pub(super) fn tick_walkie(&mut self) {
        if self.sync_walkie() {
            self.dirty = true;
        }
        let now = self.clock.now();
        if self.speaker.playing_answer() {
            self.walkie.heard_at = Some(now);
        }
        if let Some(at) = self.walkie.listen_down
            && !self.walkie.roll_called
            && now.duration_since(at) >= ROLL_CALL_AFTER
        {
            self.walkie.roll_called = true;
            self.roll_call();
        }
        self.follow_recording();
        if let Talk::Writing { done, .. } = &self.walkie.talk
            && done.lock().unwrap_or_else(|p| p.into_inner()).is_some()
            && let Talk::Writing { to, done } = std::mem::take(&mut self.walkie.talk)
        {
            match done.lock().unwrap_or_else(|p| p.into_inner()).take() {
                Some(Ok(said)) => {
                    self.reply(&to, &said);
                }
                Some(Err(e)) => {
                    self.failed_on(to, &e);
                }
                None => {}
            }
        }
        let wait = Duration::from_secs(self.cfg.walkie_wait_mins.saturating_mul(60));
        let sessions = &self.state.sessions;
        let over: Vec<String> = self
            .walkie
            .waiting
            .iter()
            .filter(|(id, w)| now.duration_since(w.since) > wait || !sessions.contains_key(*id))
            .map(|(id, _)| id.clone())
            .collect();
        for id in over {
            self.let_go(&id);
        }
    }

    /// Have the animal call once the microphone is live, and end a recording that is over.
    fn follow_recording(&mut self) {
        let now = self.clock.now();
        let Talk::Recording { to, since, ear, called, hands_free, .. } = &mut self.walkie.talk else { return };
        let recorded = now.duration_since(*since);
        if recorded > LONGEST_TALK {
            return self.talk();
        }
        ear.poll();
        match step(*hands_free, recorded, called.map(|at| now.duration_since(at)), ear) {
            Step::Wait => {}
            Step::Call => {
                *called = Some(now);
                // Muted, there is no call to wait for, nor one to mistake for the user.
                if self.muted {
                    return;
                }
                ear.called();
                // In the voice of the one listening.
                let to = to.clone();
                if self.live {
                    crate::sound::play(Alert::NeedsInput, self.voice_of(Some(&to)), self.cfg.volume);
                }
            }
            Step::Send => self.talk(),
            Step::Drop => self.cancel_talk("nothing was said"),
        }
    }

    /// Hand `said` to session `to`: to its waiting hook, which wakes it, or to its Stop hook when it
    /// is at work. Returns whether it went.
    pub(super) fn reply(&mut self, to: &str, said: &str) -> bool {
        let said = crate::text::message_line(said);
        if said.is_empty() {
            self.failed_on(to.to_string(), "nothing was heard");
            return false;
        }
        if to == NEW_AGENT {
            return self.start_agent(&said);
        }
        if let Some(w) = self.walkie.waiting.remove(to)
            && (w.answer)(Some(&said))
        {
            if let Some(s) = self.state.sessions.get_mut(to) {
                s.mark_seen();
                if s.status == Status::Done {
                    s.status = Status::Working;
                    (s.activity, s.busy) = ("Reading your reply".into(), Busy::Think);
                }
            }
            self.show_said(&said);
            self.went(to);
            self.changed();
            return true;
        }
        if self.state.sessions.get(to).is_some_and(can_message) {
            self.show_said(&said);
            self.mail.queue(to, said);
            self.went(to);
            self.changed();
            return true;
        }
        self.failed_on(to.to_string(), "the session cannot take a reply any more");
        false
    }

    /// Start a new agent with `said` as its first prompt.
    fn start_agent(&mut self, said: &str) -> bool {
        let launch = self.new_agent(said);
        if self.live
            && let Err(e) = crate::launch::start(&launch, &self.cfg.new_agent_command)
        {
            eprintln!("agentimals: talk: {e}");
            self.say_so("could not start an agent");
            return false;
        }
        self.show_said(said);
        self.went(NEW_AGENT);
        true
    }

    /// Where and how a new agent told `said` starts: in the folder set for it, else where the
    /// session last heard from works, else home.
    pub(super) fn new_agent(&self, said: &str) -> crate::launch::Launch {
        let last = self.state.sessions.values().max_by_key(|s| s.last_event);
        let dir = (self.cfg.new_agent_dir.clone())
            .or_else(|| self.walkie.dir.clone())
            .or_else(|| last.map(|s| s.cwd.clone()))
            .unwrap_or_else(|| crate::config::home().to_string_lossy().into_owned());
        let kitty = (self.walkie.kitty.clone())
            .or_else(|| last.and_then(|s| s.origin.kitty_listen_on.clone()))
            .or_else(|| std::env::var("KITTY_LISTEN_ON").ok());
        let iterm = self.walkie.iterm
            || self.walkie.kitty.is_none() && last.is_some_and(|s| s.origin.iterm_session_id.is_some());
        crate::launch::Launch { dir, prompt: crate::launch::prompt(said), kitty, iterm }
    }

    /// What was heard, in the pill for a moment: a misheard word can still be caught.
    fn show_said(&mut self, said: &str) {
        let shown = self.fonts.fit(&format!("\u{201c}{said}\u{201d}"), super::style::LABEL_SIZE, true, 220.0);
        self.flash = Some((self.clock.now(), shown.into()));
        self.dirty = true;
    }

    /// Mark each session with where a spoken reply to it stands, for drawing. Returns whether that
    /// changed.
    fn sync_walkie(&mut self) -> bool {
        let now = self.clock.now();
        if self.walkie.failed.as_ref().is_some_and(|(_, at)| now.duration_since(*at) > FAILED_SHOWS) {
            self.walkie.failed = None;
        }
        let w = &self.walkie;
        let mut changed = false;
        for s in self.state.sessions.values_mut() {
            let id = s.id.as_str();
            let walk = match &w.talk {
                Talk::Recording { to, .. } if to == id => Some(Walk::Listening),
                Talk::Writing { to, .. } if to == id => Some(Walk::Writing),
                _ if w.failed.as_ref().is_some_and(|(to, _)| to == id) => Some(Walk::Failed),
                _ if w.waiting.contains_key(id) => Some(Walk::CanReply),
                _ => None,
            };
            changed |= std::mem::replace(&mut s.walkie, walk) != walk;
        }
        changed
    }

    /// Who `agentimals talk` talks to: the session heard last while it can take a reply, else
    /// the waiting one that finished last.
    pub(super) fn talk_target(&self) -> Option<String> {
        let sessions = &self.state.sessions;
        let takes = |id: &str| {
            self.walkie.waiting.contains_key(id) || sessions.get(id).is_some_and(|s| self.cfg.walkie && can_message(s))
        };
        if let Some(id) = self.speaker.last_played().filter(|id| takes(id)) {
            return Some(id.to_string());
        }
        self.walkie.waiting.keys().filter_map(|id| sessions.get(id)).max_by_key(|s| s.since).map(|s| s.id.clone())
    }

    /// It went: the sound of a turn that ends, in the voice of the one it went to.
    fn went(&mut self, to: &str) {
        self.walkie.heard_at = None;
        if !self.muted && self.live {
            crate::sound::play(Alert::Done, self.voice_of(Some(to)), self.cfg.volume);
        }
    }

    /// A reply to session `to` did not go: its animal shows the microphone crossed out, with the
    /// error sound, as the pill may be out of sight.
    fn failed_on(&mut self, to: String, why: &str) {
        eprintln!("agentimals: talk: {why}");
        self.walkie.failed = Some((to, self.clock.now()));
        self.dirty = true;
        self.error_sound();
    }
}

/// `fox` as `Fox`.
fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// A new file to record into, in the runtime folder with the clips read aloud.
fn talk_file() -> std::io::Result<PathBuf> {
    let dir = crate::store::speech_dir();
    crate::private::create_dir(&dir)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    Ok(dir.join(format!("talk-{stamp}.wav")))
}
