//! Messages to sessions, from the box the overlay opens to the Stop hook that hands them over.

use super::Core;
use crate::session::{Agent, Busy, Session, Status};
use std::collections::HashMap;

/// A session can be written a message: a Claude Code session in the middle of a turn, whose
/// Stop hook hands the message over when the turn ends. Nothing is ever typed anywhere.
pub(super) fn can_message(s: &Session) -> bool {
    s.origin.agent == Agent::Claude && matches!(s.status, Status::Working | Status::NeedsInput)
}

/// A key nobody can guess, for one message window.
fn fresh_key() -> String {
    use std::hash::{BuildHasher, Hasher};
    // Each RandomState is seeded from the system's randomness.
    let part = || {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        h.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

/// Messages on their way to sessions.
#[derive(Default)]
pub(super) struct Mailbox {
    /// Messages from the box, handed to each session's next Stop hook.
    queued: HashMap<String, Vec<String>>,
    /// The session and key of the message box opened last; a message must bring both.
    key: Option<(String, String)>,
}

impl Mailbox {
    /// A key for a new box for session `id`. It makes any older key useless.
    pub(super) fn open(&mut self, id: &str) -> String {
        let key = fresh_key();
        self.key = Some((id.to_string(), key.clone()));
        key
    }

    /// Whether `key` is that of the box opened last, for session `id`. It works once.
    fn admit(&mut self, id: &str, key: &str) -> bool {
        let right = self.key.as_ref().is_some_and(|(for_id, k)| for_id == id && !k.is_empty() && k == key);
        if right {
            self.key = None;
        }
        right
    }

    /// Keep `text` for session `id`'s next Stop hook.
    pub(super) fn queue(&mut self, id: &str, text: String) {
        self.queued.entry(id.to_string()).or_default().push(text);
    }

    /// Hand over the messages waiting for a session, forgetting them.
    pub(super) fn take(&mut self, id: &str) -> Vec<String> {
        self.queued.remove(id).unwrap_or_default()
    }

    /// Forget the messages of sessions that cannot take them any more. Returns true when there were.
    fn keep(&mut self, can_take: impl Fn(&str) -> bool) -> bool {
        let before = self.queued.len();
        self.queued.retain(|id, _| can_take(id));
        self.queued.len() < before
    }

    pub(super) fn clear(&mut self) {
        self.queued.clear();
    }

    #[cfg(test)]
    pub(super) fn key(&self) -> &str {
        self.key.as_ref().map_or("", |(_, key)| key)
    }

    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.queued.values().map(Vec::len).sum()
    }
}

impl Core {
    /// Open the message window for a session.
    pub(super) fn open_message(&mut self, id: &str) {
        // Fold the panel away so it does not sit over the box, and keep it shut until the
        // pointer comes back.
        self.expanded = false;
        self.pinned = false;
        self.hover_since = None;
        self.dirty = true;
        // The box proves it is the one we opened with this key, handed over on its stdin.
        let key = self.mail.open(id);
        if self.live {
            self.children.open_message(id, &key);
        }
    }

    /// A message from the box opened with `key` for session `id`: kept for the session's Stop
    /// hook, which hands it over when the turn ends. Nothing is typed anywhere, so it cannot land
    /// in the wrong tab, chat or prompt. Returns whether it was kept, and what to tell the user.
    pub(super) fn send(&mut self, id: &str, text: String, key: &str) -> (bool, &'static str) {
        if !self.cfg.messages {
            return (false, "messages are off");
        }
        // Only the box the daemon opened for this session, once. A program of the user's that wants
        // to badly enough can still take the daemon's place; see the guide.
        if !self.mail.admit(id, key) {
            return (false, "open the message box from the bubble");
        }
        let text = crate::text::message_line(&text);
        if text.is_empty() {
            return (false, "nothing to send");
        }
        let Some(s) = self.state.sessions.get_mut(id) else { return (false, "that session is gone") };
        if !can_message(s) {
            return (false, "it only takes messages while Claude is working");
        }
        s.mark_seen();
        self.mail.queue(id, text);
        self.flash("sent when its turn ends");
        self.changed();
        (true, "Claude reads it when this step ends")
    }

    /// A turn ended with messages waiting: its Stop hook hands them over and the session goes on,
    /// so it is not done yet.
    pub(super) fn carry_on(&mut self, id: &str) {
        if let Some(s) = self.state.sessions.get_mut(id)
            && s.status == Status::Done
        {
            s.status = Status::Working;
            (s.activity, s.busy) = ("Reading your message".into(), Busy::Think);
        }
    }

    /// Forget messages whose turn ended without taking them (interrupted, failed, session closed),
    /// and say so: at the end of some later turn they could make no sense any more.
    pub(super) fn drop_unsent(&mut self) {
        let sessions = &self.state.sessions;
        if self.mail.keep(|id| sessions.get(id).is_some_and(can_message)) {
            self.flash("message not sent");
        }
    }
}
