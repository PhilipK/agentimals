//! The settings window's content: every option the overlay picks up live, as toggles and
//! choice buttons, all visible at once in two columns of cards. Drawn with the overlay's
//! painter. Platform neutral; `window` puts it in a normal desktop window
//! (`agentimals settings`).

mod window;

pub use window::run;

use crate::art;
use crate::autohide;
use crate::cast::{self, Animal, Book};
use crate::config::{self, Art, Config, Corner, Large, Layout};
use crate::ipc::{self, Request};
use crate::render::{Fonts, Painter, Rgba};
use crate::repo::Repo;
use crate::session::Alert;
use crate::sound;
use serde_json::Value;

/// Window width in logical px.
pub const W: f32 = 760.0;
const PAD: f32 = 18.0;
/// Between the two columns, and between the cards of a column.
const GAP: f32 = 14.0;
const CARD_W: f32 = (W - 2.0 * PAD - GAP) / 2.0;
/// From a card's edge to its rows' content.
const CARD_PAD: f32 = 14.0;
/// Above a card's first and below its last row.
const CARD_PAD_Y: f32 = 4.0;
const TOP: f32 = 6.0;
const HEAD_H: f32 = 28.0;
const ROW_H: f32 = 32.0;
const INDENT: f32 = 14.0;
const FOOT_H: f32 = 44.0;
/// Opacity of rows without effect.
const DIM: f32 = 0.4;
const SWITCH_W: f32 = 30.0;
const SWITCH_H: f32 = 17.0;
const SEG_H: f32 = 22.0;
const CORNER_SEG_W: f32 = 30.0;
/// The field guide: its card's height, the space at its sides, the tiles, and the row below them.
const GUIDE_H: f32 = 122.0;
const GUIDE_PAD: f32 = 6.0;
const TILE_Y: f32 = 32.0;
const TILE_R: f32 = 20.0;
const CHIPS_Y: f32 = 104.0;
const GIVE: &str = "Give it to";
const GUIDE_NOTE: &str = "Click an animal to hear it and give it to a repository.";
/// Repositories looked up for the field guide.
const REPOS_MAX: usize = 10;
const LINK: &str = "Open config.json";
const NOTE: &str = "Point at a setting to see what it does. Colors and margin are set in the file.";

const VOLUMES: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
const OPACITIES: [f32; 4] = [0.6, 0.75, 0.9, 1.0];
const LINGERS: [u64; 4] = [10, 25, 60, 120];
const STYLES: [Art; 2] = [Art::Burrow, Art::Tiles];
const LAYOUTS: [Layout; 2] = [Layout::Horizontal, Layout::Vertical];
const CORNERS: [Corner; 4] = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    SoundNeedsInput,
    SoundDone,
    CritterSounds,
    Volume,
    Mute,
    AutoHide,
    Linger,
    HideWhenEmpty,
    Opacity,
    Corner,
    Layout,
    Large,
    MenuBar,
    Critters,
    Style,
    Accessories,
    Garden,
    PanelOnHover,
    Branch,
    ReadAloud,
    Walkie,
    Headset,
    Messages,
    Limit,
    LimitLevels,
}

/// A setting: what it says and what it changes.
struct Setting {
    label: &'static str,
    description: &'static str,
    control: Control,
    /// Sits under the row above, which switches it on.
    indented: bool,
}

enum Control {
    /// A field of config.json that is on or off.
    Toggle {
        key: &'static str,
        get: fn(&Config) -> bool,
        field: fn(&mut Config) -> &mut bool,
    },
    /// Auto hide and mute, kept in files of their own.
    AutoHide,
    Mute,
    /// A field of config.json with a few values to pick from.
    Choice {
        key: &'static str,
        faces: Faces,
        selected: fn(&Config) -> Option<usize>,
        choose: fn(&mut Config, usize) -> Option<Value>,
    },
}

/// What the values of a choice look like.
#[derive(Clone, Copy)]
enum Faces {
    Labels(&'static [&'static str]),
    Corners,
}

impl Control {
    fn is_toggle(&self) -> bool {
        !matches!(self, Control::Choice { .. })
    }
}

/// A toggle of the config field called that.
macro_rules! toggle {
    ($field:ident) => {
        Control::Toggle { key: stringify!($field), get: |c| c.$field, field: |c| &mut c.$field }
    };
}

/// A choice between `$values` of the config field called that, written down as `$value` has it.
macro_rules! choice {
    ($field:ident, $faces:expr, $values:expr, $same:expr, $value:expr) => {
        Control::Choice {
            key: stringify!($field),
            faces: $faces,
            selected: |c| $values.iter().position(|v| $same(v, &c.$field)),
            choose: |c, i| {
                c.$field = *$values.get(i)?;
                Some($value(c.$field))
            },
        }
    };
}

fn near(a: &f32, b: &f32) -> bool {
    (a - b).abs() < 0.005
}

fn same<T: PartialEq>(a: &T, b: &T) -> bool {
    a == b
}

impl Item {
    /// All there is to say about a setting, but for when it has no effect (`Model::inert`) and
    /// where it goes (`columns`).
    fn setting(self) -> Setting {
        use Faces::{Corners, Labels};
        let row = |label, description, control| Setting { label, description, control, indented: false };
        let under = |label, description, control| Setting { label, description, control, indented: true };
        match self {
            Item::Mute => row("Mute all sounds", "Silence everything, like agentimals mute", Control::Mute),
            Item::SoundNeedsInput => row(
                "When a session needs you",
                "Sound for permission prompts, questions and failed turns",
                toggle!(sound_needs_input),
            ),
            Item::SoundDone => {
                row("When a turn finishes", "Sound when a session hands the turn back to you", toggle!(sound_done))
            }
            Item::CritterSounds => row(
                "Agentimal voices",
                "Each repository has its own voice; off plays system sounds",
                toggle!(critter_sounds),
            ),
            Item::Volume => row(
                "Volume",
                if cfg!(windows) { "Loudness of agentimal voices" } else { "Loudness of all sounds" },
                choice!(volume, Labels(&["25%", "50%", "75%", "100%"]), VOLUMES, near, |v| Value::from(v as f64)),
            ),
            Item::AutoHide => row("Auto hide", "Stay hidden until a session needs you", Control::AutoHide),
            Item::Linger => under(
                "Finished turns show for",
                "How long a finished turn stays in view unless you look",
                choice!(auto_hide_linger_secs, Labels(&["10s", "25s", "1m", "2m"]), LINGERS, same, Value::from),
            ),
            Item::HideWhenEmpty => {
                row("Hide when no sessions run", "No pill at all while idle", toggle!(hide_when_empty))
            }
            Item::Opacity => row(
                "Opacity",
                "How solid the collapsed pill is while nothing is going on",
                choice!(opacity, Labels(&["60%", "75%", "90%", "100%"]), OPACITIES, near, |v| Value::from(v as f64)),
            ),
            Item::Corner => row(
                "Corner",
                "Pick one, or drag the pill anywhere",
                choice!(corner, Corners, CORNERS, same, |v: Corner| Value::from(v.name())),
            ),
            Item::Layout => row(
                "Layout",
                "Run the pill as a row or a column",
                choice!(layout, Labels(&["Horizontal", "Vertical"]), LAYOUTS, same, |v: Layout| Value::from(v.name())),
            ),
            Item::Large => row(
                "Large",
                "Twice the size in the pill, the panel that opens from it, or both",
                choice!(large, Labels(&["Off", "Pill", "Panel", "Both"]), Large::ALL, same, Large::value),
            ),
            Item::MenuBar => row("Menu bar", "Off floats a full size pill, as on Linux", toggle!(menu_bar)),
            Item::Critters => row("Agentimals", "One kind per repository; off draws plain dots", toggle!(critters)),
            Item::Style => under(
                "Style",
                "Animals in their burrows, or their portraits",
                choice!(style, Labels(&["Burrow", "Tiles"]), STYLES, same, |v: Art| Value::from(v.name())),
            ),
            Item::Accessories => {
                under("Accessories", "Hats, scarves and such tell two of a kind apart", toggle!(accessories))
            }
            Item::Garden => under("Garden", "A flower per finished turn, in a large burrow", toggle!(garden)),
            Item::PanelOnHover => row(
                "Open on hover",
                "Off, the pill only jumps to terminals and has a cog for these settings",
                toggle!(panel_on_hover),
            ),
            Item::Branch => {
                row("Git branch", "Name the git branch a session is on, in the panel", toggle!(show_branch))
            }
            Item::Messages => {
                row("Message bubble", "Write to a working Claude session from its panel row", toggle!(messages))
            }
            Item::ReadAloud => row(
                "Read aloud",
                "Click an animal to hear its answer, from a text to speech server",
                toggle!(read_aloud),
            ),
            Item::Headset => {
                row("Headset buttons", "Tap your earbuds to hear an answer, and to reply", toggle!(headset))
            }
            Item::Walkie => row("Walkie talkie", "Answer Claude by voice with agentimals talk", toggle!(walkie)),
            Item::Limit => row(
                "Plan usage",
                "5 hour usage: the time of day in a burrow, else a ring around the pill",
                toggle!(show_session_limit),
            ),
            Item::LimitLevels => under(
                "Color usage by level",
                "The sky darkens, the bar goes from teal to sand, orange and red",
                toggle!(session_limit_levels),
            ),
        }
    }
}

/// Cards by column, top to bottom.
fn columns() -> [Vec<(&'static str, Vec<Item>)>; 2] {
    let sounds = vec![Item::Mute, Item::SoundNeedsInput, Item::SoundDone, Item::CritterSounds, Item::Volume];
    let show = vec![Item::HideWhenEmpty, Item::AutoHide, Item::Linger];
    let mut pill = vec![
        Item::Corner,
        Item::Layout,
        Item::Large,
        Item::Opacity,
        Item::Critters,
        Item::Style,
        Item::Accessories,
        Item::Garden,
    ];
    // Only macOS has the menu bar mode.
    if cfg!(target_os = "macos") {
        pill.insert(0, Item::MenuBar);
    }
    let panel = vec![Item::PanelOnHover, Item::Branch, Item::Limit, Item::LimitLevels];
    let mut talk = vec![Item::ReadAloud, Item::Messages];
    // Only Linux can record a spoken reply and read a headset's buttons, for now.
    if cfg!(target_os = "linux") {
        talk.splice(1..1, [Item::Walkie, Item::Headset]);
    }
    [
        vec![("SOUNDS", sounds), ("WHEN TO SHOW", show), ("ANSWERS AND REPLIES", talk)],
        vec![("PILL", pill), ("PANEL AND USAGE", panel)],
    ]
}

struct Card {
    name: &'static str,
    /// Top left and height of the card itself; its name sits above.
    x: f32,
    y: f32,
    h: f32,
    items: Vec<Item>,
}

impl Card {
    /// The rows with their top edges.
    fn rows(&self) -> impl Iterator<Item = (f32, Item)> + '_ {
        self.items.iter().enumerate().map(|(i, &item)| (self.y + CARD_PAD_Y + i as f32 * ROW_H, item))
    }

    /// Right edge of the rows' controls.
    fn right(&self) -> f32 {
        self.x + CARD_W - CARD_PAD
    }
}

/// Every card in its place. The last card of each column reaches down to the same edge.
fn cards() -> Vec<Card> {
    let mut out = Vec::new();
    let mut lasts = Vec::new();
    for (c, groups) in columns().into_iter().enumerate() {
        let mut y = TOP;
        for (name, items) in groups {
            y += HEAD_H;
            let h = 2.0 * CARD_PAD_Y + items.len() as f32 * ROW_H;
            out.push(Card { name, x: PAD + c as f32 * (CARD_W + GAP), y, h, items });
            y += h + GAP;
        }
        lasts.push(out.len() - 1);
    }
    let bottom = out.iter().map(|c| c.y + c.h).fold(0.0, f32::max);
    for i in lasts {
        out[i].h = bottom - out[i].y;
    }
    out
}

/// Where the field guide's card starts.
fn guide_top() -> f32 {
    cards().iter().map(|c| c.y + c.h).fold(0.0, f32::max) + GAP + HEAD_H
}

/// Window height in logical px.
pub fn height() -> f32 {
    guide_top() + GUIDE_H + GAP + FOOT_H
}

/// Left edge and width of an animal's cell in the field guide.
fn animal_cell(i: usize) -> (f32, f32) {
    let w = (W - 2.0 * PAD - 2.0 * GUIDE_PAD) / Animal::ALL.len() as f32;
    (PAD + GUIDE_PAD + i as f32 * w, w)
}

/// Repositories the picked animal can be given to, as (x, width, shown name).
fn repo_chips(fonts: &Fonts, model: &Model) -> Vec<(f32, f32, String)> {
    let mut x = PAD + CARD_PAD + fonts.measure(GIVE, 11.5, false) + 10.0;
    let mut out = Vec::new();
    for home in model.repos.iter().filter(|_| model.picked.is_some()) {
        let name = fonts.fit(&home.name, 11.0, false, 110.0);
        let w = fonts.measure(&name, 11.0, false) + 16.0;
        if x + w > W - PAD - CARD_PAD {
            break;
        }
        out.push((x, w, name));
        x += w + 6.0;
    }
    out
}

/// What the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Toggle(Item),
    Choice(Item, usize),
    /// A row where a click does nothing, such as the label of a choice.
    Row(Item),
    /// One of the field guide's animals.
    Animal(usize),
    /// One of the repositories to give the picked animal to.
    Repo(usize),
    OpenConfig,
}

impl Hit {
    pub fn clickable(self) -> bool {
        !matches!(self, Hit::Row(_))
    }

    fn item(self) -> Option<Item> {
        match self {
            Hit::Toggle(item) | Hit::Choice(item, _) | Hit::Row(item) => Some(item),
            Hit::Animal(_) | Hit::Repo(_) | Hit::OpenConfig => None,
        }
    }
}

/// What a click changed, to be saved by `persist`.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Config(&'static str, Value),
    AutoHide(bool),
    Mute(bool),
    /// An animal for a repository, by what the config calls it.
    Pin(String, Animal),
}

/// The settings as the window shows them.
pub struct Model {
    pub cfg: Config,
    /// Runtime auto hide (`agentimals autohide`), which overrides the config.
    pub auto_hide: bool,
    pub muted: bool,
    /// Why config.json could not be read; config changes are refused until it is fixed.
    pub error: Option<String>,
    /// Repositories worked in last.
    pub repos: Vec<Home>,
    /// The animal picked in the field guide.
    pub picked: Option<Animal>,
    /// Claude Code runs the hook the walkie talkie answers through.
    pub walkie_hooked: bool,
    /// The udev rule that lets headset buttons be read is there.
    pub headset_allowed: bool,
}

/// A repository and whose home it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    /// Folder name.
    pub name: String,
    /// What the config calls it, or would.
    pub pin: String,
    pub animal: Animal,
}

/// The most recent repositories with the animals the config or the book gives them.
fn homes(cfg: &Config, repos: &[(&str, Animal)]) -> Vec<Home> {
    // Deleted ones and scratch folders of old are not worth a place.
    let there = repos.iter().filter(|(key, _)| std::path::Path::new(key).is_dir());
    let known: Vec<(&str, Animal, Repo)> =
        there.map(|&(key, a)| (key, a, Repo::of(std::path::Path::new(key)))).collect();
    let home = |(key, animal, repo): &(&str, Animal, Repo)| {
        let name = std::path::Path::new(key).file_name().map_or(key.to_string(), |n| n.to_string_lossy().into_owned());
        let pinned = cast::pinned(&cfg.repo_critters, repo);
        // A name that others go by too would give them the animal as well.
        let pin = pinned.map_or(&name, |(called, _)| called);
        let shared = known.iter().any(|(_, _, other)| other.key != repo.key && other.is_called(pin));
        let pin = if shared { key.to_string() } else { pin.clone() };
        Home { name, pin, animal: pinned.map_or(*animal, |(_, a)| a) }
    };
    known.iter().take(REPOS_MAX).map(home).collect()
}

impl Model {
    pub fn load() -> Model {
        let (cfg, error) = match config::try_load() {
            Ok(cfg) => (cfg, None),
            Err(e) => (Config::default(), Some(e)),
        };
        Model {
            auto_hide: autohide::load(&crate::store::autohide_path()).unwrap_or(cfg.auto_hide),
            muted: sound::load_muted(&crate::store::mute_path()),
            repos: homes(&cfg, &Book::load().repos()),
            picked: None,
            walkie_hooked: crate::install::walkie_hooked(),
            headset_allowed: crate::headset::allowed(),
            cfg,
            error,
        }
    }

    fn on(&self, item: Item) -> bool {
        match item.setting().control {
            Control::Toggle { get, .. } => get(&self.cfg),
            Control::AutoHide => self.auto_hide,
            Control::Mute => self.muted,
            Control::Choice { .. } => false,
        }
    }

    /// Why an item has no effect as things are set; it can still be changed.
    fn inert(&self, item: Item) -> Option<&'static str> {
        let c = &self.cfg;
        let voices = c.critters && c.critter_sounds;
        match item {
            Item::SoundNeedsInput | Item::SoundDone | Item::CritterSounds | Item::Volume if self.muted => {
                Some("all sounds are muted")
            }
            Item::CritterSounds | Item::Volume if !c.sound_needs_input && !c.sound_done => Some("both sounds are off"),
            Item::CritterSounds if !c.critters => Some("Agentimals are off"),
            // The system's sounds have no volume there.
            Item::Volume if cfg!(windows) && !voices => Some("agentimal voices are off"),
            Item::Style | Item::Accessories | Item::Garden if !c.critters => Some("Agentimals are off"),
            Item::Garden if c.style != Art::Burrow => Some("the style is not burrow"),
            Item::Garden if !c.large.pill() => Some("the pill is not large"),
            // Plain dots in the panel keep their size.
            Item::Large if c.large == Large::Panel && !c.critters => Some("Agentimals are off"),
            Item::HideWhenEmpty if self.auto_hide => Some("auto hide is on"),
            Item::Linger if !self.auto_hide => Some("auto hide is off"),
            Item::LimitLevels if !c.show_session_limit => Some("plan usage is off"),
            // Hovering the menu bar is the way to the panel there.
            Item::PanelOnHover if cfg!(target_os = "macos") && c.menu_bar => Some("the menu bar is on"),
            Item::Headset if !c.read_aloud => Some("Read aloud is off"),
            Item::Headset if !self.headset_allowed => Some("its rule is missing: see the guide"),
            Item::Walkie if !self.walkie_hooked => Some("its hook is missing: agentimals install"),
            _ => None,
        }
    }

    /// The highlighted choice; none when the config holds a value off the list.
    fn selected(&self, item: Item) -> Option<usize> {
        match item.setting().control {
            Control::Choice { selected, .. } => selected(&self.cfg),
            _ => None,
        }
    }

    /// Apply a click and say what to save. Config changes are refused while config.json is broken.
    pub fn apply(&mut self, hit: Hit) -> Option<Change> {
        match hit {
            Hit::OpenConfig | Hit::Row(_) => None,
            Hit::Animal(i) => {
                let animal = *Animal::ALL.get(i)?;
                self.picked = (self.picked != Some(animal)).then_some(animal);
                None
            }
            Hit::Repo(_) if self.error.is_some() => None,
            Hit::Repo(i) => {
                let (animal, home) = (self.picked?, self.repos.get_mut(i)?);
                home.animal = animal;
                let pin = home.pin.clone();
                self.cfg.repo_critters.insert(pin.clone(), animal);
                Some(Change::Pin(pin, animal))
            }
            Hit::Toggle(item) => match item.setting().control {
                Control::Mute => {
                    self.muted = !self.muted;
                    Some(Change::Mute(self.muted))
                }
                Control::AutoHide => {
                    self.auto_hide = !self.auto_hide;
                    Some(Change::AutoHide(self.auto_hide))
                }
                Control::Toggle { key, field, .. } if self.error.is_none() => {
                    let on = field(&mut self.cfg);
                    *on = !*on;
                    Some(Change::Config(key, Value::Bool(*on)))
                }
                _ => None,
            },
            Hit::Choice(item, i) => match item.setting().control {
                Control::Choice { key, choose, .. } if self.error.is_none() => {
                    let value = choose(&mut self.cfg, i)?;
                    // Picking a corner puts the pill back into it, wherever it was dragged to.
                    if item == Item::Corner {
                        self.cfg.offset = None;
                    }
                    Some(Change::Config(key, value))
                }
                _ => None,
            },
        }
    }
}

/// Save a change and tell a running overlay to pick it up. Plays a sample when a sound turns
/// on or the volume changes.
pub fn persist(change: &Change, model: &Model) -> Result<(), String> {
    match change {
        Change::Config(key, value) => {
            config::set(key, value.clone())?;
            // Picking a corner puts the pill back into it, wherever it was dragged to.
            if *key == "corner" {
                config::set("offset", Value::Null)?;
            }
        }
        Change::Pin(repo, animal) => config::pin(repo, *animal)?,
        Change::AutoHide(on) => autohide::save(&crate::store::autohide_path(), *on),
        Change::Mute(muted) => sound::save_muted(&crate::store::mute_path(), *muted),
    }
    // The overlay may not be running; it reads the files when it starts.
    let _ = ipc::send(&Request::Reload);
    let sample = match change {
        Change::Config("sound_needs_input", Value::Bool(true)) => Some(Alert::NeedsInput),
        Change::Config("sound_done" | "critter_sounds", Value::Bool(true))
        | Change::Config("volume", _)
        | Change::Mute(false) => Some(Alert::Done),
        _ => None,
    };
    if let Some(alert) = sample.filter(|_| !model.muted) {
        sound::play(alert, model.cfg.sample_voice(), model.cfg.volume);
    }
    Ok(())
}

/// Let the animal just picked be heard, whatever sounds are on, unless all are muted.
pub fn introduce(model: &Model) {
    if let Some(animal) = model.picked.filter(|_| !model.muted) {
        sound::play(Alert::Done, Some(animal), model.cfg.volume);
    }
}

/// Open config.json in the default app, creating an empty one first.
pub fn open_config() {
    let path = config::path();
    if !path.exists() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, "{}\n");
    }
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(&path);
        c
    } else {
        let mut c = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
        c.arg(&path);
        c
    };
    let _ = cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

/// Choice segments of a row as (x, width), ending at `right`.
fn segments(fonts: &Fonts, item: Item, right: f32) -> Vec<(f32, f32)> {
    let Control::Choice { faces, .. } = item.setting().control else { return Vec::new() };
    let widths: Vec<f32> = match faces {
        Faces::Labels(labels) => labels.iter().map(|l| (fonts.measure(l, 11.0, false) + 16.0).max(34.0)).collect(),
        Faces::Corners => vec![CORNER_SEG_W; CORNERS.len()],
    };
    let mut x = right - widths.iter().sum::<f32>();
    widths
        .into_iter()
        .map(|w| {
            let seg = (x, w);
            x += w;
            seg
        })
        .collect()
}

fn link_box(fonts: &Fonts, h: f32) -> (f32, f32, f32, f32) {
    let w = fonts.measure(LINK, 11.5, false);
    (W - PAD - w, h - FOOT_H / 2.0 - 9.0, w, 18.0)
}

/// What is under logical point (`x`, `y`) in a window of logical height `h`.
pub fn hit(fonts: &Fonts, model: &Model, x: f32, y: f32, h: f32) -> Option<Hit> {
    let (lx, ly, lw, lh) = link_box(fonts, h);
    if x >= lx - 4.0 && x <= lx + lw + 4.0 && y >= ly && y <= ly + lh {
        return Some(Hit::OpenConfig);
    }
    let gy = y - guide_top();
    if (0.0..GUIDE_H).contains(&gy) {
        if (gy - CHIPS_Y).abs() <= SEG_H / 2.0 + 1.0 {
            return repo_chips(fonts, model).iter().position(|(cx, w, _)| x >= *cx && x < cx + w).map(Hit::Repo);
        }
        let inside = |i: &usize| {
            let (cx, w) = animal_cell(*i);
            x >= cx && x < cx + w
        };
        return (0..Animal::ALL.len()).find(inside).filter(|_| gy < CHIPS_Y - SEG_H / 2.0).map(Hit::Animal);
    }
    let card = cards().into_iter().find(|c| x >= c.x && x < c.x + CARD_W && y >= c.y && y < c.y + c.h)?;
    let (top, item) = card.rows().find(|&(top, _)| y >= top && y < top + ROW_H)?;
    if item.setting().control.is_toggle() {
        return Some(Hit::Toggle(item));
    }
    let on_control = (y - (top + ROW_H / 2.0)).abs() <= SEG_H / 2.0 + 2.0;
    let seg = segments(fonts, item, card.right()).iter().position(|&(sx, sw)| on_control && x >= sx && x < sx + sw);
    Some(seg.map_or(Hit::Row(item), |i| Hit::Choice(item, i)))
}

/// Paint the window, `w` x `h` logical px.
pub fn draw(p: &mut Painter, model: &Model, hover: Option<Hit>, w: f32, h: f32) {
    let pal = p.pal;
    p.rrect(0.0, 0.0, w, h, 0.0, Some(Rgba(pal.background.0, pal.background.1, pal.background.2, 1.0)), None);
    for card in cards() {
        p.text(card.name, card.x + CARD_PAD, card.y - 8.0, 10.0, true, pal.subtle);
        p.rrect(card.x, card.y, CARD_W, card.h, 10.0, Some(pal.text.a(0.04)), Some((pal.text.a(0.06), 1.0)));
        for (top, item) in card.rows() {
            draw_row(p, model, hover, &card, top, item);
        }
    }
    draw_guide(p, model, hover);
    draw_footer(p, model, hover, h);
}

/// Every animal, whose home it has, and where to send the picked one.
fn draw_guide(p: &mut Painter, model: &Model, hover: Option<Hit>) {
    let pal = p.pal;
    let top = guide_top();
    p.text("FIELD GUIDE", PAD + CARD_PAD, top - 8.0, 10.0, true, pal.subtle);
    p.rrect(PAD, top, W - 2.0 * PAD, GUIDE_H, 10.0, Some(pal.text.a(0.04)), Some((pal.text.a(0.06), 1.0)));
    for (i, animal) in Animal::ALL.into_iter().enumerate() {
        let (x, w) = animal_cell(i);
        let cx = x + w / 2.0;
        let picked = model.picked == Some(animal);
        if picked || hover == Some(Hit::Animal(i)) {
            let fill = if picked { pal.working.a(0.22) } else { pal.text.a(0.05) };
            p.rrect(x + 2.0, top + 4.0, w - 4.0, 86.0, 8.0, Some(fill), None);
        }
        let home = model.repos.iter().find(|h| h.animal == animal);
        art::portrait(p, animal, cx, top + TILE_Y, TILE_R, home.is_some() || picked);
        let tw = p.fonts.measure(animal.name(), 11.0, true);
        p.text(animal.name(), cx - tw / 2.0, top + 70.0, 11.0, true, pal.text);
        let (who, c) = home.map_or(("free", pal.faint), |h| (h.name.as_str(), pal.subtle));
        let who = p.fonts.fit(who, 10.0, false, w - 6.0);
        let tw = p.fonts.measure(&who, 10.0, false);
        p.text(&who, cx - tw / 2.0, top + 84.0, 10.0, false, c);
    }
    let base = top + CHIPS_Y + 4.0;
    if model.picked.is_none() || model.repos.is_empty() {
        p.text(GUIDE_NOTE, PAD + CARD_PAD, base, 11.5, false, pal.faint);
        return;
    }
    p.text(GIVE, PAD + CARD_PAD, base, 11.5, false, pal.subtle);
    for (i, (x, w, name)) in repo_chips(p.fonts, model).into_iter().enumerate() {
        let has = model.picked == Some(model.repos[i].animal);
        let fill = match (has, hover == Some(Hit::Repo(i))) {
            (true, _) => pal.working,
            (_, true) => pal.text.a(0.18),
            _ => pal.text.a(0.09),
        };
        p.rrect(x, top + CHIPS_Y - SEG_H / 2.0, w, SEG_H, 6.0, Some(fill), None);
        p.text(&name, x + 8.0, base, 11.0, false, if has { pal.background } else { pal.text });
    }
}

fn draw_row(p: &mut Painter, model: &Model, hover: Option<Hit>, card: &Card, top: f32, item: Item) {
    let pal = p.pal;
    let setting = item.setting();
    let fade = if model.inert(item).is_some() { DIM } else { 1.0 };
    let hovered = hover.and_then(Hit::item) == Some(item);
    if hovered {
        p.rrect(card.x + 4.0, top + 1.0, CARD_W - 8.0, ROW_H - 2.0, 7.0, Some(pal.text.a(0.05)), None);
    }
    let cy = top + ROW_H / 2.0;
    let right = card.right();
    let segs = segments(p.fonts, item, right);
    let left = card.x + CARD_PAD + if setting.indented { INDENT } else { 0.0 };
    let text_right = segs.first().map_or(right - SWITCH_W, |s| s.0) - 8.0;
    let label = p.fonts.fit(setting.label, 12.5, false, text_right - left);
    p.text(&label, left, cy + 4.5, 12.5, false, pal.text.a(fade));
    let Control::Choice { faces, .. } = setting.control else {
        let on = model.on(item);
        let (x, y) = (right - SWITCH_W, cy - SWITCH_H / 2.0);
        let track = if on { pal.working.a(fade) } else { pal.text.a(if hovered { 0.24 } else { 0.16 } * fade) };
        p.rrect(x, y, SWITCH_W, SWITCH_H, SWITCH_H / 2.0, Some(track), None);
        let kx = if on { x + SWITCH_W - SWITCH_H / 2.0 } else { x + SWITCH_H / 2.0 };
        p.circle(kx, cy, SWITCH_H / 2.0 - 2.5, if on { pal.background } else { pal.text.a(0.8 * fade) });
        return;
    };
    let sel = model.selected(item);
    let (x0, total) = (segs[0].0, segs.iter().map(|s| s.1).sum());
    p.rrect(x0, cy - SEG_H / 2.0, total, SEG_H, 6.0, Some(pal.text.a(0.06)), Some((pal.text.a(0.10), 1.0)));
    for (i, &(sx, sw)) in segs.iter().enumerate() {
        let (bx, by, bw, bh) = (sx + 2.0, cy - SEG_H / 2.0 + 2.0, sw - 4.0, SEG_H - 4.0);
        let selected = sel == Some(i);
        if selected {
            p.rrect(bx, by, bw, bh, 4.5, Some(pal.working.a(fade)), None);
        } else if hover == Some(Hit::Choice(item, i)) {
            p.rrect(bx, by, bw, bh, 4.5, Some(pal.text.a(0.09)), None);
        }
        let fg = if selected { pal.background } else { pal.subtle.a(fade) };
        match faces {
            Faces::Labels(labels) => {
                let tw = p.fonts.measure(labels[i], 11.0, selected);
                p.text(labels[i], sx + (sw - tw) / 2.0, cy + 4.0, 11.0, selected, fg);
            }
            Faces::Corners => draw_corner_icon(p, sx + sw / 2.0, cy, CORNERS[i], fg),
        }
    }
}

/// What the setting under the pointer does, and the link to the file.
fn draw_footer(p: &mut Painter, model: &Model, hover: Option<Hit>, h: f32) {
    let pal = p.pal;
    p.rrect(PAD, h - FOOT_H, W - 2.0 * PAD, 1.0, 0.5, Some(pal.text.a(0.08)), None);
    let (lx, ly, lw, _) = link_box(p.fonts, h);
    let base = ly + 13.0;
    let link_c = if hover == Some(Hit::OpenConfig) { pal.text } else { pal.working };
    p.text(LINK, lx, base, 11.5, false, link_c);
    if hover == Some(Hit::OpenConfig) {
        p.rrect(lx, base + 2.0, lw, 1.0, 0.5, Some(link_c), None);
    }
    let (note, c) = footer_note(model, hover.and_then(Hit::item));
    let c = match c {
        Note::Error => pal.error,
        Note::Help => pal.subtle,
        Note::Idle => pal.faint,
    };
    let note = p.fonts.fit(&note, 11.5, false, lx - 12.0 - PAD);
    p.text(&note, PAD, base, 11.5, false, c);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    Error,
    Help,
    Idle,
}

/// The footer's text: a broken config.json first, then the hovered item's description.
fn footer_note(model: &Model, item: Option<Item>) -> (String, Note) {
    if let Some(e) = &model.error {
        return (format!("config.json is broken, changes are not saved: {e}"), Note::Error);
    }
    let Some(item) = item else { return (NOTE.to_string(), Note::Idle) };
    let text = match model.inert(item) {
        Some(why) => format!("{}. No effect while {why}.", item.setting().description),
        None => item.setting().description.to_string(),
    };
    (text, Note::Help)
}

/// A tiny screen outline with the chosen corner marked.
fn draw_corner_icon(p: &mut Painter, cx: f32, cy: f32, corner: Corner, c: Rgba) {
    let (w, h) = (16.0, 11.0);
    let (x, y) = (cx - w / 2.0, cy - h / 2.0);
    p.rrect(x, y, w, h, 2.0, None, Some((c.a(0.7), 1.1)));
    let (dx, dy) = match corner {
        Corner::TopLeft => (x + 2.0, y + 2.0),
        Corner::TopRight => (x + w - 7.0, y + 2.0),
        Corner::BottomLeft => (x + 2.0, y + h - 5.0),
        Corner::BottomRight => (x + w - 7.0, y + h - 5.0),
    };
    p.rrect(dx, dy, 5.0, 3.0, 1.0, Some(c), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        let home = |name: &str, animal| Home { name: name.into(), pin: name.into(), animal };
        let repos = vec![home("web", Animal::Fox), home("api", Animal::Duck)];
        let cfg = Config::default();
        Model {
            cfg,
            auto_hide: false,
            muted: false,
            error: None,
            repos,
            picked: None,
            walkie_hooked: true,
            headset_allowed: true,
        }
    }

    #[test]
    fn toggles_flip_their_config_field() {
        let mut m = model();
        assert_eq!(m.apply(Hit::Toggle(Item::SoundDone)), Some(Change::Config("sound_done", Value::Bool(true))));
        assert!(m.cfg.sound_done);
        assert_eq!(m.apply(Hit::Toggle(Item::Critters)), Some(Change::Config("critters", Value::Bool(false))));
        assert!(!m.cfg.critters);
        assert!(m.on(Item::Accessories) && m.inert(Item::Accessories).is_some());
        assert_eq!(m.apply(Hit::Toggle(Item::Accessories)), Some(Change::Config("accessories", Value::Bool(false))));
        assert!(!m.on(Item::Accessories));
        assert_eq!(
            m.apply(Hit::Toggle(Item::CritterSounds)),
            Some(Change::Config("critter_sounds", Value::Bool(false)))
        );
        assert_eq!(m.apply(Hit::Toggle(Item::Branch)), Some(Change::Config("show_branch", Value::Bool(false))));
        assert_eq!(
            m.apply(Hit::Toggle(Item::PanelOnHover)),
            Some(Change::Config("panel_on_hover", Value::Bool(false)))
        );
        assert!(!m.on(Item::ReadAloud));
        assert_eq!(m.apply(Hit::Toggle(Item::ReadAloud)), Some(Change::Config("read_aloud", Value::Bool(true))));
        assert!(!m.on(Item::Walkie));
        assert_eq!(m.apply(Hit::Toggle(Item::Walkie)), Some(Change::Config("walkie", Value::Bool(true))));
        assert!(!m.on(Item::Headset));
        assert_eq!(m.apply(Hit::Toggle(Item::Headset)), Some(Change::Config("headset", Value::Bool(true))));
        assert!(!m.on(Item::Messages));
        assert_eq!(m.apply(Hit::Toggle(Item::Messages)), Some(Change::Config("messages", Value::Bool(true))));
        assert!(m.on(Item::Messages));
        assert_eq!(m.apply(Hit::Toggle(Item::Mute)), Some(Change::Mute(true)));
        assert!(m.muted);
        assert_eq!(m.apply(Hit::Toggle(Item::AutoHide)), Some(Change::AutoHide(true)));
    }

    #[test]
    fn choices_set_values() {
        let mut m = model();
        assert_eq!(m.selected(Item::Volume), Some(1));
        assert_eq!(m.selected(Item::Corner), Some(1));
        m.apply(Hit::Choice(Item::Volume, 3));
        assert_eq!(m.cfg.volume, 1.0);
        assert_eq!(m.apply(Hit::Choice(Item::Corner, 2)), Some(Change::Config("corner", Value::from("bottom-left"))));
        assert_eq!(m.cfg.corner, Corner::BottomLeft);
        assert_eq!(m.selected(Item::Layout), Some(0));
        assert_eq!(m.apply(Hit::Choice(Item::Layout, 1)), Some(Change::Config("layout", Value::from("vertical"))));
        assert_eq!(m.selected(Item::Layout), Some(1));
        assert_eq!(m.selected(Item::Large), Some(0));
        assert_eq!(m.apply(Hit::Choice(Item::Large, 2)), Some(Change::Config("large", Value::from("panel"))));
        assert_eq!(m.apply(Hit::Choice(Item::Large, 3)), Some(Change::Config("large", Value::Bool(true))));
        assert_eq!(m.selected(Item::Large), Some(3));
        m.apply(Hit::Choice(Item::Linger, 2));
        assert_eq!(m.cfg.auto_hide_linger_secs, 60);
        assert_eq!(m.apply(Hit::Choice(Item::Opacity, 9)), None);
        // An off list value highlights nothing.
        m.cfg.opacity = 0.42;
        assert_eq!(m.selected(Item::Opacity), None);
    }

    #[test]
    fn the_config_reads_back_what_each_setting_saves() {
        for (_, item) in cards().iter().flat_map(Card::rows).collect::<Vec<_>>() {
            let choices = match item.setting().control {
                Control::Choice { faces: Faces::Labels(labels), .. } => labels.len(),
                Control::Choice { faces: Faces::Corners, .. } => CORNERS.len(),
                _ => 1,
            };
            for i in 0..choices {
                let mut m = model();
                let hit = if item.setting().control.is_toggle() { Hit::Toggle(item) } else { Hit::Choice(item, i) };
                let Some(Change::Config(key, value)) = m.apply(hit) else { continue };
                let cfg: Config = serde_json::from_value(serde_json::json!({ key: value })).unwrap();
                let read = Model { cfg, ..model() };
                assert_eq!((read.on(item), read.selected(item)), (m.on(item), m.selected(item)), "{item:?}");
                assert!(item.setting().control.is_toggle() || m.selected(item) == Some(i), "{item:?} {i}");
            }
        }
    }

    #[test]
    fn the_field_guide_gives_animals_away() {
        let (mut m, fonts, h) = (model(), Fonts::load(), height());
        let chip = |m: &Model, i: usize| repo_chips(&fonts, m).get(i).map(|(x, w, _)| x + w / 2.0);
        // Nothing to give yet.
        assert_eq!(chip(&m, 0), None);
        let (x, w) = animal_cell(2);
        let spot = hit(&fonts, &m, x + w / 2.0, guide_top() + TILE_Y, h);
        assert_eq!(spot, Some(Hit::Animal(2)));
        assert_eq!(m.apply(spot.unwrap()), None);
        assert_eq!(m.picked, Some(Animal::Owl));
        let x = chip(&m, 1).unwrap();
        let spot = hit(&fonts, &m, x, guide_top() + CHIPS_Y, h);
        assert_eq!(spot, Some(Hit::Repo(1)));
        assert_eq!(m.apply(spot.unwrap()), Some(Change::Pin("api".into(), Animal::Owl)));
        assert_eq!((m.repos[1].animal, m.cfg.repo_critters["api"]), (Animal::Owl, Animal::Owl));
        // Another click puts it back, and a broken config takes nothing.
        m.error = Some("expected value".into());
        assert_eq!(m.apply(Hit::Repo(0)), None);
        assert_eq!(m.repos[0].animal, Animal::Fox);
        m.apply(Hit::Animal(2));
        assert_eq!(m.picked, None);
        // The card does not run into the footer.
        assert!(guide_top() + GUIDE_H < h - FOOT_H);
    }

    #[test]
    fn giving_an_animal_to_one_repository_leaves_its_namesake() {
        let t = std::env::temp_dir().join(format!("agentimals-twins-{}", std::process::id()));
        let dirs = ["a/web", "b/web", "a/api"].map(|d| t.join(d));
        dirs.iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
        let dirs = dirs.map(|d| std::fs::canonicalize(d).unwrap().to_string_lossy().into_owned());
        let repos: Vec<(&str, Animal)> = dirs.iter().map(|d| (d.as_str(), Animal::Fox)).collect();
        let pins = |cfg: &Config| homes(cfg, &repos).into_iter().map(|h| h.pin).collect::<Vec<_>>();
        let mut cfg = Config::default();
        assert_eq!(pins(&cfg), [dirs[0].as_str(), dirs[1].as_str(), "api"]);
        // Also when the config calls both by one name already.
        cfg.repo_critters.insert("web".into(), Animal::Owl);
        cfg.repo_critters.insert("API".into(), Animal::Pig);
        assert_eq!(pins(&cfg), [dirs[0].as_str(), dirs[1].as_str(), "API"]);
        let _ = std::fs::remove_dir_all(t);
    }

    #[test]
    fn broken_config_refuses_config_changes() {
        let mut m = model();
        m.error = Some("expected value".into());
        assert_eq!(m.apply(Hit::Toggle(Item::SoundDone)), None);
        assert!(!m.cfg.sound_done);
        // Runtime choices live in their own files and still work.
        assert_eq!(m.apply(Hit::Toggle(Item::Mute)), Some(Change::Mute(true)));
    }

    /// The card an item is in and the top of its row.
    fn place(item: Item) -> (Card, f32) {
        cards()
            .into_iter()
            .find_map(|c| {
                let top = c.rows().find(|&(_, i)| i == item)?.0;
                Some((c, top))
            })
            .unwrap()
    }

    #[test]
    fn hit_finds_rows_and_segments() {
        let fonts = Fonts::load();
        let h = height();
        // One toggle per column, at the same kind of spot.
        for item in [Item::SoundDone, Item::Branch] {
            let (card, top) = place(item);
            assert_eq!(hit(&fonts, &model(), card.x + 30.0, top + 10.0, h), Some(Hit::Toggle(item)));
        }
        let (card, top) = place(Item::Corner);
        let (sx, sw) = segments(&fonts, Item::Corner, card.right())[3];
        assert_eq!(hit(&fonts, &model(), sx + sw / 2.0, top + ROW_H / 2.0, h), Some(Hit::Choice(Item::Corner, 3)));
        // The label part of a choice row explains it but does nothing.
        let label = hit(&fonts, &model(), card.x + 30.0, top + ROW_H / 2.0, h);
        assert_eq!(label, Some(Hit::Row(Item::Corner)));
        assert!(!label.unwrap().clickable());
        assert_eq!(model().apply(label.unwrap()), None);
        // Nothing between the columns.
        assert_eq!(hit(&fonts, &model(), W / 2.0, top + ROW_H / 2.0, h), None);
        let (lx, ly, _, _) = link_box(&fonts, h);
        assert_eq!(hit(&fonts, &model(), lx + 5.0, ly + 9.0, h), Some(Hit::OpenConfig));
    }

    #[test]
    fn every_label_fits_beside_its_control_and_every_note_in_the_footer() {
        let fonts = Fonts::load();
        // Between them these leave every dependent item without effect, for the longest notes.
        let mut inert = model();
        inert.cfg.show_session_limit = false;
        inert.walkie_hooked = false;
        (inert.cfg.read_aloud, inert.headset_allowed) = (true, false);
        let mut muted = model();
        (muted.muted, muted.auto_hide) = (true, true);
        let room = link_box(&fonts, height()).0 - 12.0 - PAD;
        for card in cards() {
            for (_, item) in card.rows() {
                let left = card.x + CARD_PAD + if item.setting().indented { INDENT } else { 0.0 };
                let segs = segments(&fonts, item, card.right());
                let end = segs.first().map_or(card.right() - SWITCH_W, |s| s.0) - 8.0;
                assert!(left + fonts.measure(item.setting().label, 12.5, false) <= end, "{item:?}");
                for m in [&inert, &muted] {
                    assert!(fonts.measure(&footer_note(m, Some(item)).0, 11.5, false) <= room, "{item:?}");
                }
            }
        }
        assert!(fonts.measure(NOTE, 11.5, false) <= room);
    }

    #[test]
    fn columns_end_at_the_same_edge() {
        let cards = cards();
        let bottom = cards.iter().map(|c| c.y + c.h).fold(0.0, f32::max);
        for column in [PAD, PAD + CARD_W + GAP] {
            let last = cards.iter().rfind(|c| c.x == column).unwrap();
            assert_eq!(last.y + last.h, bottom);
        }
    }

    #[test]
    fn items_without_effect_say_why() {
        let mut m = model();
        (m.cfg.sound_needs_input, m.cfg.critters, m.cfg.critter_sounds) = (true, true, true);
        for item in [Item::SoundNeedsInput, Item::SoundDone, Item::CritterSounds, Item::Volume] {
            assert_eq!(m.inert(item), None, "{item:?}");
            m.muted = true;
            assert!(m.inert(item).is_some(), "{item:?}");
            m.muted = false;
        }
        m.cfg.critters = false;
        assert!(m.inert(Item::CritterSounds).is_some());
        (m.cfg.critters, m.cfg.sound_needs_input, m.cfg.sound_done) = (true, false, false);
        assert!(m.inert(Item::CritterSounds).is_some() && m.inert(Item::Volume).is_some());

        assert!(m.inert(Item::Linger).is_some() && m.inert(Item::HideWhenEmpty).is_none());
        m.auto_hide = true;
        assert!(m.inert(Item::Linger).is_none() && m.inert(Item::HideWhenEmpty).is_some());

        assert_eq!(m.inert(Item::LimitLevels), None);
        m.cfg.show_session_limit = false;
        assert!(footer_note(&m, Some(Item::LimitLevels)).0.ends_with("No effect while plan usage is off."));
        // They still change.
        assert!(m.apply(Hit::Toggle(Item::LimitLevels)).is_some());

        assert_eq!(m.inert(Item::Walkie), None);
        m.walkie_hooked = false;
        assert!(footer_note(&m, Some(Item::Walkie)).0.ends_with("its hook is missing: agentimals install."));

        m.cfg.read_aloud = false;
        assert!(footer_note(&m, Some(Item::Headset)).0.ends_with("No effect while Read aloud is off."));
        (m.cfg.read_aloud, m.headset_allowed) = (true, false);
        assert!(footer_note(&m, Some(Item::Headset)).0.ends_with("its rule is missing: see the guide."));
        m.headset_allowed = true;
        assert_eq!(m.inert(Item::Headset), None);

        assert_eq!(footer_note(&m, None).1, Note::Idle);
        m.error = Some("expected value".into());
        assert_eq!(footer_note(&m, Some(Item::Limit)).1, Note::Error);
    }
}
