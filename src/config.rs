use crate::cast::Animal;
use crate::render::Palette;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The voice read aloud answers have without `speech_voice`, where no animal has one.
const DEFAULT_VOICE: &str = "af_heart";

/// The Kokoro voice of each animal and how fast it speaks, picked to sound like it: quick and
/// high for the small ones, slow and deep for the large.
const KOKORO_CAST: [(Animal, &str, f32); 13] = [
    (Animal::Fox, "am_puck", 1.2),
    (Animal::Rabbit, "af_jessica", 1.2),
    (Animal::Mouse, "bf_alice", 1.15),
    (Animal::Duck, "bf_lily", 1.1),
    (Animal::Frog, "am_liam", 1.1),
    (Animal::Crab, "bm_daniel", 1.1),
    (Animal::Pig, "am_santa", 1.0),
    (Animal::Hedgehog, "af_nicole", 1.2),
    (Animal::Cat, "bf_emma", 0.95),
    (Animal::Octopus, "af_aoede", 0.95),
    (Animal::Owl, "bm_george", 0.9),
    (Animal::Bear, "am_onyx", 0.9),
    (Animal::Whale, "bm_lewis", 0.8),
];

/// An animal's voice for reading aloud: a voice name, or a voice and how fast it speaks.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum AnimalVoice {
    Name(String),
    Paced { voice: String, speed: Option<f32> },
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
}

impl Corner {
    /// The name `corner` takes in config.json.
    pub fn name(self) -> &'static str {
        match self {
            Corner::TopRight => "top-right",
            Corner::TopLeft => "top-left",
            Corner::BottomRight => "bottom-right",
            Corner::BottomLeft => "bottom-left",
        }
    }
}

/// Which way the collapsed pill runs.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    #[default]
    Horizontal,
    Vertical,
}

impl Layout {
    /// The name `layout` takes in config.json.
    pub fn name(self) -> &'static str {
        match self {
            Layout::Horizontal => "horizontal",
            Layout::Vertical => "vertical",
        }
    }
}

/// What is drawn large. In config.json also `true` for both and `false` for neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Large {
    #[default]
    Off,
    Pill,
    Panel,
    Both,
}

impl Large {
    pub const ALL: [Large; 4] = [Large::Off, Large::Pill, Large::Panel, Large::Both];

    pub fn pill(self) -> bool {
        matches!(self, Large::Pill | Large::Both)
    }

    pub fn panel(self) -> bool {
        matches!(self, Large::Panel | Large::Both)
    }

    /// What `large` takes in config.json. Both and neither stay the booleans earlier versions know.
    pub fn value(self) -> Value {
        match self {
            Large::Off => Value::Bool(false),
            Large::Pill => Value::from("pill"),
            Large::Panel => Value::from("panel"),
            Large::Both => Value::Bool(true),
        }
    }
}

impl<'de> Deserialize<'de> for Large {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Large, D::Error> {
        let value = Value::deserialize(d)?;
        Large::ALL.into_iter().find(|l| l.value() == value).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown large {value}, use one of: true, false, \"pill\", \"panel\""))
        })
    }
}

/// How sessions are drawn, unless `critters` is off.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Art {
    /// Animals in holes, further out the more they need you. Takes over from the classic style of
    /// versions up to 0.9.
    #[default]
    #[serde(alias = "classic")]
    Burrow,
    /// Faces on colored squares.
    Tiles,
}

impl Art {
    /// The name `style` takes in config.json.
    pub fn name(self) -> &'static str {
        match self {
            Art::Burrow => "burrow",
            Art::Tiles => "tiles",
        }
    }
}

impl Corner {
    fn left(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::BottomLeft)
    }
    fn top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }
}

/// Where dragging the pill left it: gaps from the pill to the two screen edges of `corner`,
/// `x` to the left or right edge and `y` to the top or bottom one, in logical pixels.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Offset {
    pub x: i32,
    pub y: i32,
}

/// Top left of a window of `size` kept `gaps` away from `corner` of a `screen`, all logical px.
pub fn origin(corner: Corner, gaps: (i32, i32), size: (f64, f64), screen: (f64, f64)) -> (f64, f64) {
    let (gx, gy) = (gaps.0 as f64, gaps.1 as f64);
    let x = if corner.left() { gx } else { screen.0 - gx - size.0 };
    let y = if corner.top() { gy } else { screen.1 - gy - size.1 };
    (x, y)
}

/// The corner nearest a window of `size` at `origin` on a `screen`, and its gaps to that corner,
/// with the window kept on screen. Anchoring at the nearest corner makes the panel open towards
/// the middle of the screen.
pub fn nearest(origin: (f64, f64), size: (f64, f64), screen: (f64, f64)) -> (Corner, Offset) {
    let x = origin.0.min(screen.0 - size.0).max(0.0);
    let y = origin.1.min(screen.1 - size.1).max(0.0);
    let left = x + size.0 / 2.0 < screen.0 / 2.0;
    let top = y + size.1 / 2.0 < screen.1 / 2.0;
    let corner = match (top, left) {
        (true, true) => Corner::TopLeft,
        (true, false) => Corner::TopRight,
        (false, true) => Corner::BottomLeft,
        (false, false) => Corner::BottomRight,
    };
    let gx = if left { x } else { screen.0 - x - size.0 };
    let gy = if top { y } else { screen.1 - y - size.1 };
    (corner, Offset { x: gx.max(0.0).round() as i32, y: gy.max(0.0).round() as i32 })
}

/// `~/.config/agentimals/config.json`; every field optional.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Config {
    pub corner: Corner,
    /// Gap to the screen edges in logical pixels.
    pub margin: i32,
    /// Set by dragging the pill: its gaps to `corner`'s edges, in place of `margin`.
    pub offset: Option<Offset>,
    /// The display the pill sits on, by name: `\\.\DISPLAY2` on Windows, the output (`DP-1`) on
    /// Linux, `DELL U2720Q` on macOS. Dragging the pill onto another display sets it. Unset, or a
    /// display that is not plugged in, means the primary (on Linux, the compositor's pick).
    pub monitor: Option<String>,
    /// Run the pill as a row or as a column. The macOS menu bar is always a row.
    pub layout: Layout,
    /// Draw the pill at twice its size, larger critters in the panel, or both. The macOS menu bar
    /// keeps its size.
    pub large: Large,
    /// Play a sound when a session needs permission or has a question.
    pub sound_needs_input: bool,
    /// Play a sound when a session finishes its turn.
    pub sound_done: bool,
    /// With critters on: each animal has its own voice; off plays the system's sounds.
    pub critter_sounds: bool,
    /// Sound volume, 0.0 to 1.0. Windows has no volume for its own sounds, only critter voices.
    pub volume: f32,
    /// Overall opacity of the collapsed pill, 0.0 to 1.0.
    pub opacity: f32,
    /// Hide the pill entirely when no sessions run.
    pub hide_when_empty: bool,
    /// Stay hidden until a session finishes, asks something or fails. `agentimals autohide` overrides.
    pub auto_hide: bool,
    /// In auto hide mode, how long an unseen finished turn keeps the pill shown.
    pub auto_hide_linger_secs: u64,
    /// Trace 5 hour usage around the pill and list it in the panel.
    pub show_session_limit: bool,
    /// Color the usage ring and bar by level (green, yellow, orange, red); off keeps them `usage`.
    pub session_limit_levels: bool,
    /// Draw sessions as animals with a mood and a belly; off draws plain dots.
    pub critters: bool,
    /// What sessions look like with `critters` on. The macOS menu bar has tiles for a burrow.
    pub style: Art,
    /// Let critters of a kind wear something to tell them apart.
    pub accessories: bool,
    /// Plant a flower in a large burrow for each finished turn.
    pub garden: bool,
    /// Put the animal's face in front of the status line, as plain text.
    pub status_face: bool,
    /// Animals picked for repositories, by folder name, origin name or full path. The rest get
    /// one on their own.
    pub repo_critters: std::collections::BTreeMap<String, Animal>,
    /// Open the panel when the pointer rests on the pill. Off, the pill gets a cog for the
    /// settings while hovered, and `agentimals toggle` still opens the panel. The macOS menu bar
    /// always opens it.
    pub panel_on_hover: bool,
    /// Name each session's branch in the panel.
    pub show_branch: bool,
    /// Write sessions messages: the speech bubble on a working Claude Code session's panel row.
    /// Off, there is no bubble and hooks never hold a turn open.
    pub messages: bool,
    /// macOS: show the dots in the menu bar instead of a screen corner, falling back to the
    /// corner while the menu bar is hidden (fullscreen apps, auto hidden menu bar).
    pub menu_bar: bool,
    /// Dim a working session and show "quiet 12m" once it has shown no sign of life for this
    /// many minutes; 0 turns it off.
    pub stuck_after_mins: u64,
    /// Have each finished turn's answer read by `speech_url`, to play when its animal is clicked.
    pub read_aloud: bool,
    /// An OpenAI compatible text to speech endpoint (`/v1/audio/speech`), such as a local Kokoro.
    pub speech_url: String,
    pub speech_model: String,
    /// One voice for every animal not in `speech_voices`. Unset, Kokoro gives each animal the
    /// voice of `KOKORO_CAST`, and other servers get `DEFAULT_VOICE`.
    pub speech_voice: Option<String>,
    /// A voice of its own for some animals, in place of `speech_voice`.
    pub speech_voices: std::collections::BTreeMap<Animal, AnimalVoice>,
    /// Volume answers are read at, 0.0 to 1.0. Windows plays them at the system volume.
    pub speech_volume: f32,
    /// Walkie talkie: a finished Claude Code turn waits in the background for a spoken reply
    /// (`agentimals talk`), and the reply wakes the session up.
    pub walkie: bool,
    /// How long a finished turn waits for a spoken reply. At most a day: the hook's timeout.
    pub walkie_wait_mins: u64,
    /// An OpenAI compatible speech to text endpoint (`/v1/audio/transcriptions`), such as a local
    /// Whisper.
    pub transcribe_url: String,
    pub transcribe_model: String,
    /// Linux: the game controller buttons for the walkie talkie, as input event codes (`evtest`
    /// shows them); 0 for none. Tap `pad_listen` to hear the next answer, hold it to hear who needs
    /// you; hold `pad_talk` to talk and let go to send. The defaults are the back buttons of an
    /// 8BitDo Ultimate 2C (`BTN_C`, `BTN_Z`), which games leave alone.
    pub pad_listen: u16,
    pub pad_talk: u16,
    /// Linux: a Bluetooth headset's play button plays the next answer, and its previous button
    /// starts a reply to the one just heard. The buttons stay the music's the rest of the time.
    pub headset: bool,
    /// Walkie talkie: what talking with nobody to answer starts a new agent with, `{dir}` and
    /// `{prompt}` filled in, such as `["wezterm", "start", "--cwd", "{dir}", "claude", "{prompt}"]`.
    /// Empty: `claude` in a new tab of the kitty or iTerm2 the last session ran in, else a new kitty
    /// window, else iTerm2 on macOS.
    pub new_agent_command: Vec<String>,
    /// Folder a new agent starts in; unset, that of the session last heard from.
    pub new_agent_dir: Option<String>,
    /// Colors by role, each `#rrggbb`; unset ones keep the default.
    pub colors: Palette,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            corner: Corner::TopRight,
            margin: 14,
            offset: None,
            monitor: None,
            layout: Layout::Horizontal,
            large: Large::Off,
            sound_needs_input: true,
            sound_done: false,
            critter_sounds: true,
            volume: 0.5,
            opacity: 0.9,
            hide_when_empty: true,
            auto_hide: false,
            auto_hide_linger_secs: 25,
            show_session_limit: true,
            session_limit_levels: true,
            critters: true,
            style: Art::Burrow,
            accessories: true,
            garden: true,
            status_face: false,
            repo_critters: Default::default(),
            panel_on_hover: true,
            show_branch: true,
            messages: false,
            menu_bar: true,
            stuck_after_mins: 10,
            read_aloud: false,
            speech_url: "http://127.0.0.1:8880/v1/audio/speech".into(),
            speech_model: "kokoro".into(),
            speech_voice: None,
            speech_voices: Default::default(),
            speech_volume: 1.0,
            walkie: false,
            walkie_wait_mins: 60,
            transcribe_url: "http://127.0.0.1:8000/v1/audio/transcriptions".into(),
            transcribe_model: "Systran/faster-whisper-small".into(),
            pad_listen: 306,
            pad_talk: 309,
            headset: false,
            new_agent_command: Vec::new(),
            new_agent_dir: None,
            colors: Palette::default(),
        }
    }
}

impl Config {
    /// The animal a sound is played in the voice of; none means the system's sounds.
    pub fn voice(&self, animal: Animal) -> Option<Animal> {
        (self.critters && self.critter_sounds).then_some(animal)
    }

    /// Some animal's voice, for trying out the sounds.
    pub fn sample_voice(&self) -> Option<Animal> {
        self.voice(Animal::Cat)
    }

    /// Where answers are read when `read_aloud` is on, in the voice of `animal` if it has one.
    pub(crate) fn reader(&self, animal: Option<Animal>) -> Option<crate::speech::Voice> {
        let cast = || {
            let kokoro = self.speech_model == "kokoro" && self.speech_voice.is_none();
            let a = animal.filter(|_| kokoro)?;
            KOKORO_CAST.iter().find(|c| c.0 == a).map(|&(_, voice, speed)| (voice.to_string(), Some(speed)))
        };
        let (voice, speed) = match animal.and_then(|a| self.speech_voices.get(&a)) {
            Some(AnimalVoice::Name(voice)) => (voice.clone(), None),
            Some(AnimalVoice::Paced { voice, speed }) => (voice.clone(), *speed),
            None => cast().unwrap_or_else(|| (self.speech_voice.as_deref().unwrap_or(DEFAULT_VOICE).to_string(), None)),
        };
        self.read_aloud.then(|| crate::speech::Voice {
            url: self.speech_url.clone(),
            model: self.speech_model.clone(),
            voice,
            speed: speed.map(|s| s.clamp(0.5, 2.0)),
        })
    }

    /// Gaps from the pill to its corner's side edge and top or bottom edge, logical px.
    pub fn gaps(&self) -> (i32, i32) {
        self.offset.map_or((self.margin, self.margin), |o| (o.x, o.y))
    }
}

/// The user's home directory (`HOME`, or `USERPROFILE` on Windows).
pub fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default()
}

/// `$XDG_CONFIG_HOME/agentimals/config.json` (default `~/.config`), `%APPDATA%\agentimals\config.json` on Windows.
pub fn path() -> PathBuf {
    let base = std::env::var_os(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" });
    path_in(base.map(PathBuf::from), &home())
}

fn path_in(base: Option<PathBuf>, home: &Path) -> PathBuf {
    // Set to nothing means unset, and the working directory is no place for a config.
    base.filter(|b| b.is_absolute()).unwrap_or_else(|| home.join(".config")).join("agentimals").join("config.json")
}

/// When config.json was last written.
pub fn config_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(path()).ok()?.modified().ok()
}

/// The config, or why config.json could not be read. A missing file is all defaults.
pub fn try_load() -> Result<Config, String> {
    match std::fs::read_to_string(path()) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn load() -> Config {
    try_load().unwrap_or_else(|e| {
        eprintln!("agentimals: bad config, using defaults: {e}");
        Config::default()
    })
}

/// Set one top level field of config.json, keeping every other field and their order. `null`
/// removes the field.
pub fn set(key: &str, value: Value) -> Result<(), String> {
    set_in(&path(), key, value)
}

/// Give a repository an animal in `repo_critters`, keeping the others as they are written.
pub fn pin(repo: &str, animal: Animal) -> Result<(), String> {
    pin_in(&path(), repo, animal)
}

fn pin_in(path: &Path, repo: &str, animal: Animal) -> Result<(), String> {
    let root: Value = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("config.json: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Value::Null,
        Err(e) => return Err(e.to_string()),
    };
    let mut pins = root.get("repo_critters").and_then(Value::as_object).cloned().unwrap_or_default();
    pins.insert(repo.to_string(), Value::from(animal.name()));
    set_in(path, "repo_critters", Value::Object(pins))
}

fn set_in(path: &Path, key: &str, value: Value) -> Result<(), String> {
    let mut root = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("config.json: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Value::Object(Default::default()),
        Err(e) => return Err(e.to_string()),
    };
    let obj = root.as_object_mut().ok_or("config.json is not a JSON object")?;
    if value.is_null() {
        obj.remove(key);
    } else {
        obj.insert(key.to_string(), value);
    }
    let path = crate::private::behind_links(path);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())? + "\n";
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repositories_go_by_animal_or_classic_species() {
        let cfg: Config = serde_json::from_str(r#"{"repo_critters": {"a": "Owl", "b": "star", "c": "fox"}}"#).unwrap();
        assert_eq!(["a", "b", "c"].map(|repo| cfg.repo_critters[repo]), [Animal::Owl, Animal::Duck, Animal::Fox]);
        assert!(serde_json::from_str::<Config>(r#"{"repo_critters": {"a": "owll"}}"#).is_err());
    }

    #[test]
    fn styles_go_by_name() {
        let style = |name: &str| serde_json::from_value::<Config>(serde_json::json!({ "style": name })).unwrap().style;
        for art in [Art::Burrow, Art::Tiles] {
            assert_eq!(style(art.name()), art);
        }
        assert_eq!(Config::default().style, Art::Burrow);
        // Gone, but still in somebody's file.
        assert_eq!(style("classic"), Art::Burrow);
    }

    #[test]
    fn pinning_keeps_the_rest_of_the_file() {
        let path = std::env::temp_dir().join(format!("agentimals-pin-{}.json", std::process::id()));
        std::fs::write(&path, r#"{"margin": 3, "repo_critters": {"web": "star"}}"#).unwrap();
        pin_in(&path, "api", Animal::Duck).unwrap();
        pin_in(&path, "api", Animal::Crab).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({"margin": 3, "repo_critters": {"web": "star", "api": "crab"}}));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_config_is_never_below_the_working_directory() {
        let home = std::env::temp_dir();
        for base in [None, Some(""), Some("relative")] {
            let path = path_in(base.map(PathBuf::from), &home);
            assert_eq!(path, home.join(".config/agentimals/config.json"), "{base:?}");
        }
        assert_eq!(path_in(Some(home.join("x")), &home), home.join("x/agentimals/config.json"));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_config_stays_a_link() {
        let dir = std::env::temp_dir().join(format!("agentimals-cfg-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (real, path) = (dir.join("dotfiles.json"), dir.join("config.json"));
        std::fs::write(&real, "{}").unwrap();
        std::os::unix::fs::symlink("dotfiles.json", &path).unwrap();
        set_in(&path, "margin", Value::from(3)).unwrap();
        assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "{\n  \"margin\": 3\n}\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn critters_default_on() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(cfg.critters);
        let cfg: Config = serde_json::from_str(r#"{"critters": false}"#).unwrap();
        assert!(!cfg.critters);
    }

    #[test]
    fn the_headset_is_off_by_default() {
        assert!(!Config::default().headset);
        assert!(serde_json::from_str::<Config>(r#"{"headset": true}"#).unwrap().headset);
    }

    #[test]
    fn walkie_is_opt_in_and_local_by_default() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(!cfg.walkie);
        assert!(cfg.transcribe_url.starts_with("http://127.0.0.1:"));
        let cfg: Config = serde_json::from_str(r#"{"walkie": true, "walkie_wait_mins": 5}"#).unwrap();
        assert!(cfg.walkie);
        assert_eq!(cfg.walkie_wait_mins, 5);
    }

    #[test]
    fn messages_are_opt_in() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(!cfg.messages);
        let cfg: Config = serde_json::from_str(r#"{"messages": true}"#).unwrap();
        assert!(cfg.messages);
    }

    #[test]
    fn reading_aloud_is_opt_in_and_local_by_default() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(cfg.reader(None).is_none());
        let cfg: Config = serde_json::from_str(r#"{"read_aloud": true, "speech_voice": "bm_fable"}"#).unwrap();
        let voice = cfg.reader(None).unwrap();
        assert_eq!(voice.url, "http://127.0.0.1:8880/v1/audio/speech");
        assert_eq!((voice.model.as_str(), voice.voice.as_str()), ("kokoro", "bm_fable"));
    }

    #[test]
    fn animals_can_have_voices_of_their_own() {
        let cfg: Config = serde_json::from_str(
            r#"{"read_aloud": true, "speech_voice": "bm_fable", "speech_voices": {"owl": "bm_george", "star": "am_puck"}}"#,
        )
        .unwrap();
        let voice = |a| cfg.reader(a).unwrap().voice;
        assert_eq!(voice(Some(Animal::Owl)), "bm_george");
        // Old species names work as they do for repositories.
        assert_eq!(voice(Some(Animal::Duck)), "am_puck");
        assert_eq!(voice(Some(Animal::Cat)), "bm_fable");
        assert_eq!(voice(None), "bm_fable");
        assert!(serde_json::from_str::<Config>(r#"{"speech_voices": {"dragon": "x"}}"#).is_err());
    }

    #[test]
    fn kokoro_gives_every_animal_a_voice_unless_one_is_chosen_for_all() {
        let cfg: Config = serde_json::from_str(r#"{"read_aloud": true}"#).unwrap();
        for a in Animal::ALL {
            assert!(KOKORO_CAST.iter().any(|c| c.0 == a), "{a:?} has no voice");
        }
        let fox = cfg.reader(Some(Animal::Fox)).unwrap();
        assert_eq!((fox.voice.as_str(), fox.speed), ("am_puck", Some(1.2)));
        assert_eq!(cfg.reader(None).unwrap().voice, DEFAULT_VOICE);
        // One voice for all.
        let cfg: Config = serde_json::from_str(r#"{"read_aloud": true, "speech_voice": "bm_fable"}"#).unwrap();
        assert_eq!(cfg.reader(Some(Animal::Fox)).unwrap().voice, "bm_fable");
        // Kokoro's names mean nothing to another server.
        let cfg: Config = serde_json::from_str(r#"{"read_aloud": true, "speech_model": "tts-1"}"#).unwrap();
        assert_eq!(cfg.reader(Some(Animal::Fox)).unwrap().voice, DEFAULT_VOICE);
    }

    #[test]
    fn animals_can_have_a_pace_of_their_own() {
        let cfg: Config = serde_json::from_str(
            r#"{"read_aloud": true, "speech_voices": {"fox": {"voice": "am_puck", "speed": 1.2}, "whale": {"voice": "am_onyx", "speed": 9}, "owl": "bm_george"}}"#,
        )
        .unwrap();
        let fox = cfg.reader(Some(Animal::Fox)).unwrap();
        assert_eq!((fox.voice.as_str(), fox.speed), ("am_puck", Some(1.2)));
        // Kept to what still sounds like speech.
        assert_eq!(cfg.reader(Some(Animal::Whale)).unwrap().speed, Some(2.0));
        assert_eq!(cfg.reader(Some(Animal::Owl)).unwrap().speed, None);
    }

    #[test]
    fn large_and_vertical_are_opt_in() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert_eq!((cfg.large, cfg.layout), (Large::Off, Layout::Horizontal));
        for layout in [Layout::Horizontal, Layout::Vertical] {
            let cfg: Config =
                serde_json::from_value(serde_json::json!({ "large": true, "layout": layout.name() })).unwrap();
            assert_eq!((cfg.large, cfg.layout), (Large::Both, layout));
        }
    }

    #[test]
    fn the_pill_and_the_panel_are_large_on_their_own() {
        for large in Large::ALL {
            let cfg: Config = serde_json::from_value(serde_json::json!({ "large": large.value() })).unwrap();
            assert_eq!(cfg.large, large);
        }
        assert_eq!(
            Large::ALL.map(|l| (l.pill(), l.panel())),
            [(false, false), (true, false), (false, true), (true, true)]
        );
        let err = serde_json::from_str::<Config>(r#"{"large": "huge"}"#).unwrap_err().to_string();
        assert!(err.contains("huge") && err.contains("panel"), "{err}");
    }

    #[test]
    fn session_limit_levels_default_on() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert!(cfg.session_limit_levels);
        let cfg: Config = serde_json::from_str(r#"{"session_limit_levels": false}"#).unwrap();
        assert!(!cfg.session_limit_levels);
    }

    #[test]
    fn monitor_defaults_to_the_primary() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(cfg.monitor, None);
        let cfg: Config = serde_json::from_str(r#"{"monitor": "\\\\.\\DISPLAY2"}"#).unwrap();
        assert_eq!(cfg.monitor.as_deref(), Some(r"\\.\DISPLAY2"));
    }

    #[test]
    fn offset_replaces_margin() {
        let cfg: Config = serde_json::from_str(r#"{"margin": 20}"#).unwrap();
        assert_eq!(cfg.gaps(), (20, 20));
        let cfg: Config = serde_json::from_str(r#"{"margin": 20, "offset": {"x": 300, "y": 5}}"#).unwrap();
        assert_eq!(cfg.gaps(), (300, 5));
    }

    #[test]
    fn nearest_corner_round_trips() {
        let screen = (1920.0, 1080.0);
        let size = (60.0, 26.0);
        for (at, corner) in [
            ((100.0, 50.0), Corner::TopLeft),
            ((1500.0, 50.0), Corner::TopRight),
            ((100.0, 900.0), Corner::BottomLeft),
            ((1500.0, 900.0), Corner::BottomRight),
        ] {
            let (c, o) = nearest(at, size, screen);
            assert_eq!(c, corner);
            assert_eq!(origin(c, (o.x, o.y), size, screen), at);
        }
        // Off screen origins are pulled back onto it.
        let (c, o) = nearest((-40.0, 2000.0), size, screen);
        assert_eq!((c, o), (Corner::BottomLeft, Offset { x: 0, y: 0 }));
        let (c, o) = nearest((1900.0, -5.0), size, screen);
        assert_eq!((c, o), (Corner::TopRight, Offset { x: 0, y: 0 }));
    }

    #[test]
    fn set_keeps_other_fields_in_order() {
        let dir = std::env::temp_dir().join(format!("agentimals-cfg-{}", std::process::id()));
        let path = dir.join("config.json");
        let _ = std::fs::remove_dir_all(&dir);
        // Missing file and directory: created with just the one field.
        set_in(&path, "sound_done", Value::Bool(true)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\n  \"sound_done\": true\n}\n");

        std::fs::write(&path, r##"{"volume": 0.3, "colors": {"working": "#89b4fa"}, "margin": 20}"##).unwrap();
        set_in(&path, "corner", Value::from(Corner::BottomLeft.name())).unwrap();
        set_in(&path, "volume", Value::from(0.75)).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["volume", "colors", "margin", "corner"]);
        assert_eq!(v["volume"], 0.75);
        assert_eq!(v["colors"]["working"], "#89b4fa");
        let cfg: Config = serde_json::from_value(v).unwrap();
        assert_eq!(cfg.corner, Corner::BottomLeft);

        // A broken file is left alone rather than overwritten.
        std::fs::write(&path, "{ nope").unwrap();
        assert!(set_in(&path, "volume", Value::from(1.0)).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ nope");

        // null drops the field.
        std::fs::write(&path, r#"{"corner": "top-left", "offset": {"x": 3, "y": 4}}"#).unwrap();
        set_in(&path, "offset", Value::Null).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\n  \"corner\": \"top-left\"\n}\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
