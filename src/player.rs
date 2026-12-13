//! The media players on a Linux desktop, over D-Bus (MPRIS): which one plays, and pressing its
//! buttons. Through systemd's `busctl`, for a call now and then.

use crate::headset::Tap;
use std::process::{Command, Stdio};

/// Every player's name on the bus starts with this.
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// A running player. One that is neither playing nor paused is stopped.
#[derive(Clone, Debug)]
pub struct Player {
    pub name: String,
    pub playing: bool,
    pub paused: bool,
}

/// Every player there is; none when there is no telling.
pub fn players() -> Vec<Player> {
    let bus = "org.freedesktop.DBus";
    let listed = busctl(&["call", bus, "/org/freedesktop/DBus", bus, "ListNames"]);
    names(&listed)
        .into_iter()
        .map(|name| {
            let status = status(&busctl(&["call", &name, PATH, PROPERTIES, "Get", "ss", INTERFACE, "PlaybackStatus"]));
            let is = |s: &str| status.as_deref() == Some(s);
            Player { playing: is("Playing"), paused: is("Paused"), name }
        })
        .collect()
}

/// Who gets a tap: the player that plays, else the one paused `last`, else any that is paused.
pub fn pick<'a>(players: &'a [Player], last: Option<&str>) -> Option<&'a str> {
    let paused = || players.iter().filter(|p| p.paused);
    (players.iter().find(|p| p.playing))
        .or_else(|| paused().find(|p| Some(p.name.as_str()) == last))
        .or_else(|| paused().next())
        .map(|p| p.name.as_str())
}

/// Press the button `tap` stands for on the player called `name`.
pub fn press(name: &str, tap: Tap) {
    let method = match tap {
        Tap::Play => "PlayPause",
        Tap::Previous => "Previous",
        Tap::Next => "Next",
    };
    busctl(&["call", name, PATH, INTERFACE, method]);
}

/// What `busctl` prints for `args`; nothing when it fails. It gives up on a player that does not
/// answer after a second, but only for `call`: its `get-property` waits 25 seconds whatever it is told.
fn busctl(args: &[&str]) -> Vec<u8> {
    let mut cmd = Command::new("busctl");
    cmd.args(["--user", "--timeout=1", "--json=short"]).args(args);
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    cmd.output().map(|out| out.stdout).unwrap_or_default()
}

/// The players in the answer to `ListNames`. Leaves out `playerctld`, which stands in for another.
fn names(json: &[u8]) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_slice(json).unwrap_or_default();
    let all = v["data"][0].as_array().into_iter().flatten().filter_map(|n| n.as_str());
    all.filter(|n| n.strip_prefix(PREFIX).is_some_and(|who| who != "playerctld")).map(str::to_string).collect()
}

/// The text in the answer to a property's `Get`.
fn status(json: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    v["data"][0]["data"].as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(name: &str, playing: bool, paused: bool) -> Player {
        Player { name: name.into(), playing, paused }
    }

    #[test]
    fn only_players_are_listed() {
        let json = br#"{"type":"as","data":[["org.freedesktop.DBus",":1.0","org.mpris.MediaPlayer2.spotify","org.mpris.MediaPlayer2.playerctld"]]}"#;
        assert_eq!(names(json), ["org.mpris.MediaPlayer2.spotify"]);
        assert!(names(b"").is_empty() && names(b"{}").is_empty());
    }

    #[test]
    fn the_status_is_read() {
        assert_eq!(status(br#"{"type":"v","data":[{"type":"s","data":"Playing"}]}"#).as_deref(), Some("Playing"));
        assert_eq!(status(b""), None);
    }

    #[test]
    fn the_player_playing_gets_the_tap() {
        let all = [player("a", false, true), player("b", false, true), player("c", true, false)];
        assert_eq!(pick(&all, Some("b")), Some("c"));
        // None playing: the one paused last, while it still is, else any that is paused.
        assert_eq!(pick(&all[..2], Some("b")), Some("b"));
        assert_eq!(pick(&all[..2], Some("gone")), Some("a"));
        assert_eq!(pick(&[player("a", false, false), player("b", false, true)], Some("a")), Some("b"));
    }

    #[test]
    fn with_no_player_nobody_gets_it() {
        assert_eq!(pick(&[], Some("x")), None);
        assert_eq!(pick(&[player("a", false, false)], Some("a")), None);
    }
}
