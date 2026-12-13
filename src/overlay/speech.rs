//! Read aloud in the overlay: which answer of a session is read, what there is to hear of it, and
//! playing it when asked. See `crate::speech` for making and playing the clips.

use super::Core;
use super::walkie::ROLL_CALL;
use crate::session::{Session, Speech, Status};

impl Core {
    /// Have the answer that ended session `id`'s turn at `at` read, to play when it is clicked.
    pub(super) fn read_aloud(&mut self, id: &str, answer: Option<&str>, at: u64) {
        let animal = self.state.sessions.get(id).and_then(|s| s.critter.as_ref()).map(|c| c.animal);
        let Some(voice) = self.cfg.reader(animal).filter(|_| self.live) else { return };
        if let Some(said) = self.take_said(id, answer, at) {
            self.speaker.make(id, at, &said, &voice);
        }
    }

    /// `agentimals say`: read `text` when the turn of `session` ends, in place of its answer.
    /// It is made into audio now, to be ready by then.
    pub(super) fn say(&mut self, session: &str, text: String) {
        if self.cfg.read_aloud {
            let id = self.state.shown_as(session).to_string();
            let animal = self.state.sessions.get(&id).and_then(|s| s.critter.as_ref()).map(|c| c.animal);
            if let Some(voice) = self.cfg.reader(animal).filter(|_| self.live) {
                self.speaker.make_early(&id, &text, &voice);
            }
            self.spoken.insert(id, text);
        }
    }

    /// A new turn of session `id` started: what was to be said is of a turn that is over.
    pub(super) fn forget_said(&mut self, id: &str) {
        self.spoken.remove(id);
        self.speaker.drop_early(id);
    }

    /// Reading aloud was turned off: let every clip go.
    pub(super) fn stop_reading(&mut self) {
        self.speaker.clear();
        self.spoken.clear();
        self.sync_speech();
    }

    /// What to read of a turn of session `id` that ended at `at`: what it asked to have said, else
    /// its answer. Nothing for a turn that is not over after all, as it carries on with a message.
    pub(super) fn take_said(&mut self, id: &str, answer: Option<&str>, at: u64) -> Option<String> {
        let ended = self.state.sessions.get(id).is_some_and(|s| s.status == Status::Done && s.since == at);
        if !ended {
            return None;
        }
        self.spoken.remove(id).or_else(|| answer.map(str::to_string))
    }

    /// Let go of answers whose turn is over: the session went on, or is gone.
    pub(super) fn keep_speech(&mut self) {
        let sessions = &self.state.sessions;
        self.speaker.keep(|id| {
            // Said once, and kept until the next.
            if id == ROLL_CALL {
                return Some(Some(0));
            }
            sessions.get(id).map(|s| (s.status == Status::Done).then_some(s.since))
        });
    }

    /// Mark sessions with what there is to hear of their answers, for drawing and clicks.
    pub(super) fn sync_speech(&mut self) {
        for s in self.state.sessions.values_mut() {
            s.speech = self.speaker.state(&s.id);
        }
    }

    /// Something started or stopped playing.
    pub(super) fn speech_changed(&mut self) {
        self.sync_speech();
        self.dirty = true;
    }

    /// `agentimals listen`, or the controller's listen button tapped: stop the answer playing, else
    /// play the first one not heard yet, else the one heard last again.
    pub(super) fn listen(&mut self) {
        if !self.cfg.read_aloud {
            return self.say_so("read aloud is off");
        }
        if !self.speaker.stop() && !self.play_first_unheard() && !self.play_again() {
            self.say_so("nothing to hear");
        }
        self.speech_changed();
    }

    /// The answer not heard yet that came first.
    pub(super) fn first_unheard(&self) -> Option<&Session> {
        self.view().sessions.into_iter().filter(|s| s.speech == Some(Speech::Unheard)).min_by_key(|s| s.since)
    }

    /// Play the answer not heard yet that came first. Returns whether there was one.
    pub(super) fn play_first_unheard(&mut self) -> bool {
        let Some(id) = self.first_unheard().map(|s| s.id.clone()) else { return false };
        self.speaker.play_unheard(&id, self.cfg.speech_volume);
        true
    }

    /// Play the answer heard last again, while it is still there. Returns whether it is.
    fn play_again(&mut self) -> bool {
        let Some(id) = self.speaker.last_played().map(str::to_string) else { return false };
        self.speaker.toggle(&id, self.cfg.speech_volume)
    }
}
