//! The buttons of a Bluetooth headset, for hearing answers and replying to them.
//!
//! Headsets send few buttons: play or pause (a double tap on many earbuds), previous (a triple tap)
//! and sometimes next. They are the music's, unless an agent has a use for one just then.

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
    fn any_use_counts() {
        assert!(!NONE.any());
        assert!(Uses { send: true, ..NONE }.any() && Uses { stop: true, ..NONE }.any());
        assert!(Uses { play: true, ..NONE }.any() && Uses { reply: true, ..NONE }.any());
    }
}
