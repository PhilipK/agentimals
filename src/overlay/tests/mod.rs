mod cast;
mod lineup;
mod looks;
mod messages;
mod morph;
mod panel;
mod pill;
mod pointer;
mod speech;
mod strip;
mod walkie;

use super::lineup::*;
use super::morph::*;
use super::panel::*;
use super::pointer::*;
use super::strip::*;
use super::style::*;
use super::usage::*;
use super::*;
use crate::art::{self, Figure, Look, Scene, burrow, dots};
use crate::cast::{Accessory, Animal, Critter};
use crate::clock::now_ms;
use crate::config::{Art, Corner, Large, Layout};
use crate::limits::{Hit, Window};
use crate::render::{Painter, Palette, Rgba};
use crate::session::{Agent, Exit, Speech, Status, Task, TaskState};
use crate::store::state_path;
use tiny_skia::Pixmap;

fn session(i: usize) -> Session {
    let now = now_ms();
    let started = now - 100_000 + i as u64;
    Session {
        status: Status::Working,
        activity: String::new(),
        started,
        ..Session::new(format!("s{i}"), format!("/src/p{i}"), now)
    }
}

fn bar_core(n: usize) -> Core {
    let mut st = State::default();
    for i in 0..n {
        let s = session(i);
        st.sessions.insert(s.id.clone(), s);
    }
    let mut core = Core::demo(Config { critters: false, ..Config::default() }, st);
    core.set_bar(true);
    core
}

/// Where a session is in the panel.
struct Placed {
    id: String,
    middle: f32,
    bubble: (f32, f32),
    small: bool,
    ask: Vec<String>,
}

fn placed(core: &Core) -> Vec<Placed> {
    let view = core.lineup();
    let panel = core.panel(&view.sessions);
    let place = |r: &Row| Placed {
        id: r.s.id.clone(),
        middle: r.top + r.h / 2.0,
        bubble: r.bubble(&panel.st),
        small: r.small,
        ask: r.ask.clone().unwrap_or_default(),
    };
    panel.rows.iter().map(place).collect()
}

/// Id of the session under (`x`, `y`), if any.
fn hit_id(core: &Core, x: f64, y: f64) -> Option<String> {
    match core.hit(x, y) {
        Some(Target::Session(id)) => Some(id),
        _ => None,
    }
}

fn pill_core(n: usize) -> Core {
    let mut core = bar_core(n);
    core.set_bar(false);
    core
}

#[test]
fn made_up_sessions_stay_out_of_the_state_file() {
    // Tests share the path, so any demo core that saves fails this, not only the one here.
    let mut core = pill_core(2);
    core.changed();
    assert!(core.needs_draw());
    assert!(!state_path().exists());
}

/// A burrow of these animals at work, `used` percent of the plan gone and `left` millis to go.
fn burrow_core(animals: &[Animal], used: f32, left: u64) -> Core {
    let mut core = pill_core(animals.len());
    core.cfg.critters = true;
    for (i, &animal) in animals.iter().enumerate() {
        let s = core.state.sessions.get_mut(&format!("s{i}")).unwrap();
        s.critter = Some(Critter { repo: String::new(), animal, accessory: Accessory::Plain, alone: true });
        (s.started, s.since, s.activity) = (s.started - 60_000, s.since - 60_000, "Edit · a.rs".into());
    }
    core.state.limits.five_hour = Some(Window { used, resets_at: now_ms() + left });
    core.demo_pose(false, None, None, 0.4);
    core
}

/// `burrow_core` of three foxes, those with these numbers editing the same checkout.
fn editing(who: &[usize]) -> Core {
    let mut core = burrow_core(&[Animal::Fox; 3], 20.0, 0);
    for i in who {
        core.state.sessions.get_mut(&format!("s{i}")).unwrap().wrote = vec!["/src/app/.git".into()];
    }
    core
}
