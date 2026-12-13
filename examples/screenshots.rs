//! Renders the README images in `docs/` with the real overlay code and made up sessions.
//!
//!     cargo run --release --example screenshots

use agentimals::art::{self, Figure, Scene, badge};
use agentimals::cast::{Accessory, Animal, Bloom, Critter};
use agentimals::config::{Art, Config, Corner, Large, Layout};
use agentimals::limits::{Hit, Window};
use agentimals::overlay::Core;
use agentimals::render::{Fonts, Painter, Palette, Rgba};
use agentimals::session::{
    Agent, Busy, Compaction, Denial, Exit, Session, Speech, State, Status, Subagent, Task, TaskState, Walk,
};
use agentimals::windows::message;
use agentimals::windows::settings::{self, Home, Model};
use std::fs::File;
use std::path::Path;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient,
    SpreadMode, Transform,
};

/// Device px per logical px.
const SCALE: f32 = 2.0;
const MARGIN: f32 = 14.0;

const SUBTLE: Rgba = Rgba::hex(0x9399b2);
const TEXT: Rgba = Rgba::hex(0xcdd6f4);

const MIN: u64 = 60_000;
const HOUR: u64 = 60 * MIN;

/// When all of this happens, so that unchanged code draws unchanged images.
const NOW: u64 = 1_800_000_000_000;

fn session(
    id: &str,
    project: &str,
    title: &str,
    status: Status,
    activity: &str,
    since_ago: u64,
    seen: bool,
) -> Session {
    Session {
        title: Some(title.into()),
        status,
        activity: activity.into(),
        busy: busy_with(activity),
        started: NOW - 2 * HOUR + id.len() as u64,
        since: NOW - since_ago,
        seen,
        critter: Some(critter(animal_of(project), Accessory::Plain)),
        ..Session::new(id, format!("/home/me/src/{project}"), NOW)
    }
}

/// What a session that says so is up to.
fn busy_with(activity: &str) -> Busy {
    match activity.split(" · ").next().unwrap_or_default() {
        "Edit" => Busy::Write,
        "Read" => Busy::Read,
        "Bash" => Busy::Run,
        "2 background agents" => Busy::Wait,
        "Thinking" => Busy::Think,
        _ => Busy::Tool,
    }
}

fn agent(id: &str, kind: &str, task: &str, activity: &str, started_ago: u64, finished_ago: Option<u64>) -> Subagent {
    let now = NOW;
    Subagent {
        id: id.into(),
        agent_type: kind.into(),
        description: Some(task.into()),
        activity: activity.into(),
        started: now - started_ago,
        finished: finished_ago.map(|f| now - f),
        ..Subagent::default()
    }
}

/// A task list with the first `done` finished and the next one in progress.
fn tasks(subjects: &[&str], done: usize) -> Vec<Task> {
    subjects
        .iter()
        .enumerate()
        .map(|(i, subj)| Task {
            id: Some((i + 1).to_string()),
            subject: subj.to_string(),
            active_form: (i == done).then(|| format!("Working on: {}", subj.to_lowercase())),
            state: match i.cmp(&done) {
                std::cmp::Ordering::Less => TaskState::Done,
                std::cmp::Ordering::Equal => TaskState::Active,
                std::cmp::Ordering::Greater => TaskState::Pending,
            },
        })
        .collect()
}

fn denial(what: &str, reason: &str, ago: u64) -> Denial {
    Denial { what: what.into(), reason: Some(reason.into()), at: NOW - ago }
}

fn state(sessions: Vec<Session>, used: Option<f32>) -> State {
    let mut st = State::default();
    let now = NOW;
    for (i, mut s) in sessions.into_iter().enumerate() {
        s.started = now - 3 * HOUR + i as u64 * MIN;
        st.sessions.insert(s.id.clone(), s);
    }
    st.limits.five_hour = used.map(|used| Window { used, resets_at: now + 2 * HOUR + 14 * MIN });
    st.limits.seven_day = used.map(|_| Window { used: 41.0, resets_at: now + 3 * 24 * HOUR });
    st
}

/// Four sessions doing four different things, two subagents on the working one. `stage` 0 has
/// docs and api still working, 1 has docs finished, 2 (the final picture) has api asking.
fn busy_at(stage: u8) -> State {
    let mut web = session(
        "a",
        "webapp",
        "Fix login redirect loop",
        Status::Working,
        "Edit · session.ts",
        3 * MIN + 12_000,
        false,
    );
    web.subagents = vec![
        agent("a1", "Explore", "Find auth middleware", "Grep · redirectTo", 74_000, None),
        agent("a2", "general-purpose", "Write regression tests", "Bash · npm test -- login", 41_000, None),
    ];
    web.pet.context = Some(64);
    web.tasks = tasks(
        &["Reproduce the loop", "Find the redirect source", "Fix session check", "Add tests", "Update changelog"],
        2,
    );
    let api = match stage {
        0 | 1 => session("b", "api", "Add rate limiting", Status::Working, "Bash · cargo test limiter", 50_000, false),
        _ => session(
            "b",
            "api",
            "Add rate limiting",
            Status::NeedsInput,
            "Allow? Bash · Run database migration: npm run migrate -- --env staging",
            18_000,
            false,
        ),
    };
    let docs = match stage {
        0 => session("c", "docs", "Rewrite quickstart", Status::Working, "Read · getting-started.md", 90_000, false),
        _ => session(
            "c",
            "docs",
            "Rewrite quickstart",
            Status::Done,
            "Quickstart rewritten, all examples build.",
            2 * MIN,
            false,
        ),
    };
    let mut infra = session("d", "infra", "Bump terraform providers", Status::Idle, "Ready", 26 * MIN, false);
    infra.denials = vec![denial("Bash · terraform apply", "Production Deploy", 27 * MIN)];
    let (mut api, mut docs) = (api, docs);
    for (s, branch) in
        [(&mut web, "fix/login-redirect"), (&mut api, "rate-limiting"), (&mut docs, "main"), (&mut infra, "main")]
    {
        s.branch = Some(branch.into());
    }
    state(vec![web, api, docs, infra], Some(63.0))
}

fn busy() -> State {
    busy_at(2)
}

fn demo(cfg: Config, state: State) -> Core {
    Core::demo_at(cfg, state, NOW)
}

// --- scene ---------------------------------------------------------------------------------

fn fill_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, shader: tiny_skia::Shader<'static>) {
    let Some(rect) = tiny_skia::Rect::from_xywh(x, y, w, h) else { return };
    let paint = Paint { shader, anti_alias: true, ..Paint::default() };
    pix.fill_rect(rect, &paint, Transform::identity(), None);
}

fn c(hex: u32, a: f32) -> Color {
    let r = Rgba::hex(hex);
    Color::from_rgba8(r.0, r.1, r.2, (a * 255.0) as u8)
}

/// Dark desktop with a soft glow and a terminal window behind the overlay corner.
fn backdrop(w: f32, h: f32, title: &str) -> Pixmap {
    let (pw, ph) = ((w * SCALE) as u32, (h * SCALE) as u32);
    let mut pix = Pixmap::new(pw, ph).unwrap();
    let (fw, fh) = (pw as f32, ph as f32);
    let bg = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(fw, fh),
        vec![GradientStop::new(0.0, c(0x1e1e2e, 1.0)), GradientStop::new(1.0, c(0x0f0f17, 1.0))],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    fill_rect(&mut pix, 0.0, 0.0, fw, fh, bg);
    for (cx, cy, r, hex, a) in [(0.15, 1.0, 0.75, 0xcba6f7, 0.22), (0.95, 0.0, 0.55, 0x89b4fa, 0.16)] {
        let glow = RadialGradient::new(
            Point::from_xy(fw * cx, fh * cy),
            0.0,
            Point::from_xy(fw * cx, fh * cy),
            fw * r,
            vec![GradientStop::new(0.0, c(hex, a)), GradientStop::new(1.0, c(hex, 0.0))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        fill_rect(&mut pix, 0.0, 0.0, fw, fh, glow);
    }

    let mut fonts = Fonts::load();
    let mut p = Painter { pix: &mut pix, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
    // Terminal window, running off the bottom and left edges.
    let (tx, ty) = (22.0, 46.0);
    let (tw, th) = (w - tx - 64.0, h);
    p.rrect(tx, ty, tw, th, 10.0, Some(Rgba::hex(0x181825).a(0.92)), Some((TEXT.a(0.08), 1.0)));
    p.rrect(tx, ty, tw, 24.0, 10.0, Some(Rgba::hex(0x232336)), None);
    p.rrect(tx, ty + 14.0, tw, 10.0, 0.0, Some(Rgba::hex(0x232336)), None);
    for (i, hex) in [0xf38ba8, 0xf9e2af, 0xa6e3a1].into_iter().enumerate() {
        p.circle(tx + 14.0 + i as f32 * 14.0, ty + 12.0, 4.0, Rgba::hex(hex).a(0.8));
    }
    let title_w = p.fonts.measure(title, 10.5, false);
    p.text(title, tx + (tw - title_w) / 2.0, ty + 16.0, 10.5, false, SUBTLE.a(0.8));
    // Abstract code lines.
    let lines: &[(f32, &[(f32, u32)])] = &[
        (0.0, &[(28.0, 0xcba6f7), (60.0, 0x89b4fa), (90.0, 0x6c7086)]),
        (1.0, &[(44.0, 0xf9e2af), (120.0, 0x9399b2)]),
        (1.0, &[(36.0, 0xa6e3a1), (70.0, 0x9399b2), (40.0, 0xfab387)]),
        (0.0, &[]),
        (0.0, &[(14.0, 0xcba6f7), (180.0, 0xcdd6f4)]),
        (1.0, &[(150.0, 0x9399b2)]),
        (1.0, &[(96.0, 0x9399b2), (54.0, 0x89b4fa)]),
        (0.0, &[]),
        (0.0, &[(14.0, 0xa6e3a1), (64.0, 0xcdd6f4), (110.0, 0x6c7086)]),
        (1.0, &[(130.0, 0x9399b2)]),
        (1.0, &[(60.0, 0xf38ba8), (80.0, 0x9399b2)]),
        (0.0, &[]),
        (0.0, &[(14.0, 0xcba6f7), (140.0, 0xcdd6f4)]),
    ];
    let mut y = ty + 42.0;
    for (indent, segs) in lines {
        let mut x = tx + 18.0 + indent * 18.0;
        for &(sw, hex) in segs.iter() {
            p.rrect(x, y, sw, 5.0, 2.5, Some(Rgba::hex(hex).a(0.45)), None);
            x += sw + 7.0;
        }
        y += 15.0;
    }
    pix
}

/// Mouse pointer with its tip at logical (`x`, `y`).
fn cursor(pix: &mut Pixmap, x: f32, y: f32) {
    let pts = [(0.0, 0.0), (0.0, 15.0), (4.0, 11.5), (6.8, 17.5), (9.0, 16.5), (6.3, 10.6), (11.2, 10.6)];
    let mut pb = PathBuilder::new();
    for (i, (px, py)) in pts.iter().enumerate() {
        let (px, py) = ((x + px) * SCALE, (y + py) * SCALE);
        if i == 0 { pb.move_to(px, py) } else { pb.line_to(px, py) }
    }
    pb.close();
    let path = pb.finish().unwrap();
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color(Color::WHITE);
    pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    paint.set_color(Color::BLACK);
    let stroke = tiny_skia::Stroke { width: 1.2 * SCALE / 2.0, ..Default::default() };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

/// Logical size of the overlay window, its top left corner in a `w` wide scene, and its pixels.
fn overlay(core: &mut Core) -> ((f32, f32), Pixmap) {
    let (w, h) = core.desired_size();
    ((w as f32, h as f32), core.render(w, h, SCALE).unwrap())
}

fn place(scene: &mut Pixmap, pix: &Pixmap, x: f32, y: f32) {
    let (x, y) = ((x * SCALE).round() as i32, (y * SCALE).round() as i32);
    scene.draw_pixmap(x, y, pix.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

/// Overlay posed and drawn into the top right corner of the scene. Returns the overlay's
/// logical origin and size.
fn corner_shot(scene: &mut Pixmap, core: &mut Core, scene_w: f32) -> (f32, f32, f32, f32) {
    let ((w, h), pix) = overlay(core);
    let (x, y) = (scene_w - MARGIN - w, MARGIN);
    place(scene, &pix, x, y);
    (x, y, w, h)
}

/// `text` centered on `cx`.
fn centered(p: &mut Painter, text: &str, cx: f32, y: f32, size: f32, color: Rgba) {
    let tw = p.fonts.measure(text, size, false);
    p.text(text, cx - tw / 2.0, y, size, false, color);
}

/// What is going on, on a chip along the bottom of a moving scene.
fn subtitle(scene: &mut Pixmap, fonts: &mut Fonts, text: &str, w: f32, h: f32) {
    let mut p = Painter { pix: scene, scale: SCALE, fonts, pal: Palette::default() };
    let tw = p.fonts.measure(text, 14.0, true);
    let (cw, ch) = (tw + 28.0, 28.0);
    let (x, y) = ((w - cw) / 2.0, h - ch - 6.0);
    p.rrect(x, y, cw, ch, ch / 2.0, Some(Rgba::hex(0x11111b).a(0.95)), Some((TEXT.a(0.2), 1.0)));
    p.text(text, x + 14.0, y + 19.0, 14.0, true, TEXT);
}

fn save_png(pix: &Pixmap, name: &str) {
    let path = Path::new("docs").join(name);
    pix.save_png(&path).unwrap();
    println!("wrote {}", path.display());
}

// --- images --------------------------------------------------------------------------------

/// Sessions work, one finishes, one asks for permission; the pointer glides in, the panel
/// opens, a click on the asking session jumps to its terminal and the pill returns. Subtitles say
/// what is going on.
fn hero() {
    let (w, h) = (500.0, 430.0);
    let bg = backdrop(w, h, "claude · webapp");
    let jumped = backdrop(w, h, "claude · api");
    let mut fonts = Fonts::load();
    let fps = 20.0;
    let (done_at, ask_at, move_at, open_at, close_at, end) = (2.0, 4.0, 5.6, 6.8, 10.6, 12.8);
    let path = Path::new("docs").join("hero.gif");
    let mut enc = gif::Encoder::new(File::create(&path).unwrap(), (w * SCALE) as u16, (h * SCALE) as u16, &[]).unwrap();
    enc.set_repeat(gif::Repeat::Infinite).unwrap();
    let mut prev: Option<Pixmap> = None;
    // Pointer path: from the lower left to the pill, down to the api row (right of its text),
    // then off the bottom.
    let pill_w = demo(Config::default(), busy()).desired_size().0 as f32;
    let pill = (w - MARGIN - pill_w * 0.6, MARGIN + 19.0);
    let row = (w - MARGIN - 34.0, MARGIN + 134.0);
    let away = (w - 150.0, h + 10.0);
    let start = (190.0, 240.0);
    let ease = |a: f32| {
        let a = a.clamp(0.0, 1.0);
        a * a * (3.0 - 2.0 * a)
    };
    let lerp = |a: (f32, f32), b: (f32, f32), k: f32| (a.0 + (b.0 - a.0) * ease(k), a.1 + (b.1 - a.1) * ease(k));
    let frames = (end * fps) as usize;
    for i in 0..frames {
        let t = i as f32 / fps;
        let ptr = if t < move_at {
            None
        } else if t < open_at {
            Some(lerp(start, pill, (t - move_at) / (open_at - move_at - 0.2)))
        } else if t < close_at {
            Some(lerp(pill, row, (t - open_at - 0.4) / 0.9))
        } else {
            Some(lerp(row, away, (t - close_at) / 0.8))
        };
        let stage = if t < done_at {
            0
        } else if t < ask_at {
            1
        } else {
            2
        };
        // Critters move by when things happened, so date each event back from this frame.
        let mut st = busy_at(stage);
        let at = |event: f32| NOW - ((t - event) * 1000.0) as u64;
        for (id, from, event) in [("c", 1, done_at), ("b", 2, ask_at)] {
            if stage >= from {
                st.sessions.get_mut(id).unwrap().since = at(event);
            }
        }
        let core = &mut demo(Config::default(), st);
        let expanded = (open_at..close_at + 0.15).contains(&t);
        core.demo_pose(expanded, None, None, t);
        let size = core.desired_size();
        let origin = (w - MARGIN - size.0 as f32, MARGIN);
        let hover = ptr.filter(|_| expanded).map(|(px, py)| ((px - origin.0) as f64, (py - origin.1) as f64));
        core.demo_pose(expanded, hover, None, t);
        let mut scene = if t < close_at { bg.clone() } else { jumped.clone() };
        corner_shot(&mut scene, core, w);
        let text = if t < done_at {
            "Three sessions at work, one asleep"
        } else if t < ask_at {
            "docs is done: your move"
        } else if t < move_at {
            "api needs your permission"
        } else if t < open_at + 2.0 {
            "Hover for the details"
        } else if t < close_at {
            "Click a row to jump there"
        } else {
            "You are in its terminal"
        };
        subtitle(&mut scene, &mut fonts, text, w, h);
        if let Some((px, py)) = ptr {
            cursor(&mut scene, px, py);
        }
        write_gif_frame(&mut enc, &scene, prev.as_ref(), (100.0 / fps) as u16);
        prev = Some(scene);
    }
    println!("wrote {}", path.display());
}

/// Encode only the part of `cur` that changed since `prev`.
fn write_gif_frame(enc: &mut gif::Encoder<File>, cur: &Pixmap, prev: Option<&Pixmap>, delay: u16) {
    let (w, h) = (cur.width() as usize, cur.height() as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (0, 0, w, h);
    if let Some(prev) = prev {
        let (a, b) = (cur.data(), prev.data());
        let (mut minx, mut miny, mut maxx, mut maxy) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                if a[i..i + 4] != b[i..i + 4] {
                    minx = minx.min(x);
                    maxx = maxx.max(x + 1);
                    miny = miny.min(y);
                    maxy = maxy.max(y + 1);
                }
            }
        }
        if maxx == 0 {
            (minx, miny, maxx, maxy) = (0, 0, 1, 1);
        }
        (x0, y0, x1, y1) = (minx, miny, maxx, maxy);
    }
    let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        for x in x0..x1 {
            let px = cur.pixel(x as u32, y as u32).unwrap().demultiply();
            rgba.extend_from_slice(&[px.red(), px.green(), px.blue(), 255]);
        }
    }
    let mut frame = gif::Frame::from_rgba_speed((x1 - x0) as u16, (y1 - y0) as u16, &mut rgba, 2);
    frame.left = x0 as u16;
    frame.top = y0 as u16;
    frame.delay = delay;
    frame.dispose = gif::DisposalMethod::Keep;
    enc.write_frame(&frame).unwrap();
}

/// The panel open over the busy sessions, pointer on the api row, with a note on each part.
fn panel() {
    let (w, h) = (560.0, 420.0);
    let mut scene = backdrop_plain(w, h);
    let mut core = demo(Config::default(), busy());
    core.demo_pose(true, None, None, 0.4);
    let (w0, _) = core.desired_size();
    let (px, py) = (w0 as f32 - 34.0, 134.0);
    core.demo_pose(true, Some((px as f64, py as f64)), None, 0.4);
    let (x, y, pw, ph) = corner_shot(&mut scene, &mut core, w);
    cursor(&mut scene, x + px, y + py);
    let mut fonts = Fonts::load();
    let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
    // Heights of the panel's lines, measured from its top.
    let notes = [
        ("repository, and time in this state", 20.0),
        ("session title", 36.0),
        ("branch and current tool", 51.0),
        ("task list", 67.0),
        ("subagents", 91.0),
        ("the whole question", 181.0),
        ("click a row: to its terminal", 207.0),
        ("right click: dismiss it", 248.0),
        ("last answer", 265.0),
        ("refused by auto mode", 340.0),
        ("5 hour limit", 362.0),
    ];
    for (text, at) in notes {
        let ty = y + at;
        let tw = p.fonts.measure(text, 11.0, false);
        p.text(text, x - 26.0 - tw, ty + 4.0, 11.0, false, TEXT.a(0.85));
        p.rrect(x - 21.0, ty - 0.5, 17.0, 1.0, 0.5, Some(SUBTLE.a(0.7)), None);
        p.circle(x - 4.0, ty, 2.0, SUBTLE);
    }
    let below = y + ph;
    p.rrect(x + pw - 17.5, below + 2.0, 1.0, 8.0, 0.5, Some(SUBTLE.a(0.7)), None);
    p.text(
        "settings",
        x + pw - 17.0 - p.fonts.measure("settings", 11.0, false),
        below + 21.0,
        11.0,
        false,
        TEXT.a(0.85),
    );
    let week = "weekly limit";
    p.text(week, x + pw - 66.0 - p.fonts.measure(week, 11.0, false), below + 21.0, 11.0, false, TEXT.a(0.85));
    save_png(&scene, "panel.png");
}

/// Writing a working session a message: the bubble on its row, the box, and when it gets there.
fn message_gif() {
    let (w, h) = (500.0, 430.0);
    let bg = backdrop(w, h, "claude · webapp");
    let mut fonts = Fonts::load();
    let fps = 20.0;
    let (open_at, click_at, type_at, sent_at, end) = (1.2, 3.4, 4.0, 7.4, 10.2);
    let line = "Also add a test for logout";
    let path = Path::new("docs").join("message.gif");
    let mut enc = gif::Encoder::new(File::create(&path).unwrap(), (w * SCALE) as u16, (h * SCALE) as u16, &[]).unwrap();
    enc.set_repeat(gif::Repeat::Infinite).unwrap();
    let cfg = || Config { messages: true, ..Config::default() };
    let pill_w = demo(cfg(), busy_at(1)).desired_size().0 as f32;
    let start = (190.0, 240.0);
    let pill = (w - MARGIN - pill_w * 0.6, MARGIN + 19.0);
    let bubble = (w - MARGIN - 19.0, MARGIN + 20.0);
    let glide = |a: (f32, f32), b: (f32, f32), k: f32| {
        let k = k.clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
    };
    let mut prev: Option<Pixmap> = None;
    for i in 0..(end * fps) as usize {
        let t = i as f32 / fps;
        let ptr = if t < open_at {
            glide(start, pill, t / (open_at - 0.2))
        } else {
            glide(pill, bubble, (t - open_at - 0.3) / 0.9)
        };
        let expanded = (open_at..click_at + 0.3).contains(&t);
        let core = &mut demo(cfg(), busy_at(1));
        core.demo_pose(expanded, None, None, t);
        let left = w - MARGIN - core.desired_size().0 as f32;
        let hover = expanded.then_some(((ptr.0 - left) as f64, (ptr.1 - MARGIN) as f64));
        core.demo_pose(expanded, hover, None, t);
        let mut scene = bg.clone();
        corner_shot(&mut scene, core, w);
        if (click_at + 0.3..sent_at).contains(&t) {
            // The box in a plain window frame.
            let (bw, bh, bar) = (message::W, message::H, 24.0);
            let (bx, by) = ((w - bw) / 2.0, 150.0);
            let typed: String = line.chars().take(((t - type_at).max(0.0) * 11.0) as usize).collect();
            let mut win = Pixmap::new((bw * SCALE) as u32, (bh * SCALE) as u32).unwrap();
            let mut p = Painter { pix: &mut win, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
            message::paint(&mut p, Some("webapp"), &typed, None, bw, bh);
            let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
            p.rrect(
                bx - 1.0,
                by - bar - 1.0,
                bw + 2.0,
                bh + bar + 2.0,
                8.0,
                Some(Rgba::hex(0x181825)),
                Some((TEXT.a(0.25), 1.0)),
            );
            centered(&mut p, "Message webapp", w / 2.0, by - 8.0, 11.0, SUBTLE);
            place(&mut scene, &win, bx, by);
        }
        let text = if t < open_at + 0.9 {
            "Hover a session at work"
        } else if t < click_at + 0.3 {
            "Click its speech bubble"
        } else if t < sent_at {
            "Write a line, press Enter"
        } else {
            "Claude gets it when this turn ends"
        };
        subtitle(&mut scene, &mut fonts, text, w, h);
        if t < click_at + 0.3 {
            cursor(&mut scene, ptr.0, ptr.1);
        }
        write_gif_frame(&mut enc, &scene, prev.as_ref(), (100.0 / fps) as u16);
        prev = Some(scene);
    }
    println!("wrote {}", path.display());
}

/// One pill per status, captioned, on a plain backdrop: critters, or the plain dots.
fn states(critters: bool) {
    let base = |status: Status, activity: &str, seen: bool| session("s", "api", "Demo", status, activity, 20_000, seen);
    let mut working = base(Status::Working, "Edit · main.rs", false);
    let mut agents = base(Status::Working, "Edit · main.rs", false);
    agents.subagents = vec![
        agent("x1", "Explore", "a", "", 1000, None),
        agent("x2", "Explore", "b", "", 1000, None),
        agent("x3", "Explore", "c", "", 1000, None),
    ];
    working.id = "w".into();
    let mut compacting = base(Status::Working, "Compacting context", false);
    compacting.compacting = Some(Compaction::default());
    let mut tasked = base(Status::Working, "Edit · main.rs", false);
    tasked.tasks = tasks(&["a", "b", "c", "d", "e"], 2);
    let mut denied = base(Status::Working, "Edit · main.rs", false);
    denied.denials = vec![denial("Bash · rm -rf build", "Irreversible Local Destruction", 5_000)];
    let mut quiet = base(Status::Working, "Bash · npm run build", false);
    quiet.quiet_since = Some(NOW - 12 * MIN);
    let mut limited = base(Status::Error, "Usage limit reached", true);
    limited.limited = true;
    let cases: Vec<(&str, &str, Session, f32)> = vec![
        ("working", if critters { "the sign says on what" } else { "turn running" }, working, 0.30),
        ("subagents", if critters { "its young, up to three" } else { "in orbit, up to three" }, agents, 0.30),
        ("your move", "turn finished", base(Status::Done, "Done", false), 0.0),
        ("question", "waits for your answer", base(Status::NeedsInput, "Allow?", false), 0.22),
        ("failed", "API error", base(Status::Error, "Failed", false), 0.22),
        ("idle", "nothing to do", base(Status::Idle, "Ready", false), 0.0),
        ("compacting", "making room in its context", compacting, 0.35),
        ("task list 2/5", if critters { "the rim fills as it goes" } else { "two of five done" }, tasked, 0.30),
        ("auto mode denied", "a tool call was refused", denied, 0.30),
        ("quiet 12m", "maybe stuck", quiet, 0.30),
        ("limit reached", "counts down to its return", limited, 0.30),
    ];
    // Only dots carry the denial badge.
    let mut cases: Vec<_> = cases
        .into_iter()
        .filter(|c| !critters || c.0 != "auto mode denied")
        .map(|(caption, note, s, t)| (caption, note, vec![s], t))
        .collect();
    if critters {
        let mut pair =
            vec![base(Status::Working, "Edit · main.rs", false), base(Status::Working, "Bash · cargo test", false)];
        for (s, id) in pair.iter_mut().zip(["m", "n"]) {
            (s.id, s.wrote) = (id.into(), vec!["/home/me/src/api/.git".into()]);
        }
        cases.push(("same checkout", "two edit it at once", pair, 0.30));
    }
    let cell_w = 150.0;
    let rows = cases.len().div_ceil(3) as f32;
    let cell_h = if critters { 92.0 } else { 80.0 };
    let (w, h) = (cell_w * 3.0 + 16.0, rows * cell_h + 12.0);
    let mut scene = backdrop_plain(w, h);
    let mut fonts = Fonts::load();
    for (i, (caption, note, ss, t)) in cases.into_iter().enumerate() {
        let (col, rowi) = ((i % 3) as f32, (i / 3) as f32);
        let limited = ss.iter().any(|s| s.limited);
        let mut st = state(ss, None);
        if limited {
            st.limits.hit = Some(Hit { until: NOW + HOUR + 23 * MIN + 45_500, weekly: false, at: NOW - 60_000 });
        }
        let mut core = demo(Config { critters, ..Config::default() }, st);
        core.demo_pose(false, None, None, t);
        let ((pw, ph), pix) = overlay(&mut core);
        let cx = 8.0 + col * cell_w + cell_w / 2.0;
        let top = 14.0 + rowi * cell_h;
        place(&mut scene, &pix, cx - pw / 2.0, top);
        let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
        centered(&mut p, caption, cx, top + ph + 19.0, 12.0, TEXT);
        centered(&mut p, note, cx, top + ph + 34.0, 10.0, SUBTLE);
    }
    save_png(&scene, if critters { "states.png" } else { "dots.png" });
}

/// Usage ring at three levels and the limit countdown.
fn limits() {
    let now = NOW;
    let two = || {
        vec![
            session("a", "webapp", "Demo", Status::Working, "Edit", 20_000, false),
            session("b", "docs", "Demo", Status::Done, "Done", 20_000, true),
        ]
    };
    let mut blocked = state(
        vec![{
            let mut s = session("a", "webapp", "Demo", Status::Error, "Usage limit reached", 20_000, true);
            s.limited = true;
            s
        }],
        Some(100.0),
    );
    blocked.limits.hit = Some(Hit { until: now + HOUR + 23 * MIN + 45_500, weekly: false, at: now - 60_000 });
    let cases: Vec<(&str, &str, State)> = vec![
        ("32% used", "morning", state(two(), Some(32.0))),
        ("63% used", "afternoon", state(two(), Some(63.0))),
        ("88% used", "dusk", state(two(), Some(88.0))),
        ("limit reached", "night, until the limit resets", blocked),
    ];
    let cell_w = 128.0;
    let (w, h) = (cell_w * 4.0 + 16.0, 98.0);
    let mut scene = backdrop_plain(w, h);
    let mut fonts = Fonts::load();
    for (i, (caption, note, st)) in cases.into_iter().enumerate() {
        let mut core = demo(Config::default(), st);
        core.demo_pose(false, None, None, 0.3);
        let ((pw, ph), pix) = overlay(&mut core);
        let cx = 8.0 + i as f32 * cell_w + cell_w / 2.0;
        place(&mut scene, &pix, cx - pw / 2.0, 14.0);
        let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
        centered(&mut p, caption, cx, 14.0 + ph + 19.0, 12.0, TEXT);
        centered(&mut p, note, cx, 14.0 + ph + 34.0, 10.0, SUBTLE);
    }
    save_png(&scene, "limits.png");
}

/// Hearing an answer and replying to it by voice, one step per cell.
fn voice() {
    let done = |speech: Option<Speech>, walkie: Option<Walk>, seen: bool| {
        let mut s = session("s", "api", "Demo", Status::Done, "Done", 20_000, seen);
        (s.speech, s.walkie) = (speech, walkie);
        s
    };
    let cases = [
        ("answer to hear", "click it, or agentimals listen", done(Some(Speech::Unheard), None, false)),
        ("playing", "click again to stop", done(Some(Speech::Playing), None, true)),
        ("can reply", "agentimals talk", done(Some(Speech::Heard), Some(Walk::CanReply), true)),
        ("listening", "talk, then press again", done(None, Some(Walk::Listening), true)),
        ("writing it down", "your words go to Claude", done(None, Some(Walk::Writing), true)),
        ("did not go", "the reason is in the log", done(None, Some(Walk::Failed), true)),
    ];
    let cell_w = 150.0;
    let (w, h) = (cell_w * 3.0 + 16.0, 2.0 * 92.0 + 12.0);
    let mut scene = backdrop_plain(w, h);
    let mut fonts = Fonts::load();
    for (i, (caption, note, s)) in cases.into_iter().enumerate() {
        let (col, row) = ((i % 3) as f32, (i / 3) as f32);
        let mut core = demo(Config::default(), state(vec![s], None));
        core.demo_pose(false, None, None, 0.3);
        let ((pw, ph), pix) = overlay(&mut core);
        let cx = 8.0 + col * cell_w + cell_w / 2.0;
        let top = 14.0 + row * 92.0;
        place(&mut scene, &pix, cx - pw / 2.0, top);
        let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
        centered(&mut p, caption, cx, top + ph + 19.0, 12.0, TEXT);
        centered(&mut p, note, cx, top + ph + 34.0, 10.0, SUBTLE);
    }
    save_png(&scene, "voice.png");
}

/// The badges a working animal wears, one per kind of work.
fn badges() {
    let all = badge::ALL.into_iter().filter(|(b, _)| !matches!(b, Busy::Compact | Busy::Quiet));
    let cell_w = 100.0;
    let (w, h) = (cell_w * 5.0 + 16.0, 130.0);
    let mut scene = backdrop_plain(w, h);
    let mut fonts = Fonts::load();
    let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
    for (i, (b, name)) in all.enumerate() {
        let (row, col) = (i / 5, i % 5);
        // Nine badges: the second row of four is centered.
        let indent = if row == 1 { cell_w / 2.0 } else { 0.0 };
        let (x, y) = (8.0 + indent + (col as f32 + 0.5) * cell_w, 28.0 + row as f32 * 58.0);
        badge::draw(&mut p, x, y, 2.6, 0.4, b, 1.0);
        centered(&mut p, name, x, y + 29.0, 11.0, TEXT);
    }
    save_png(&scene, "badges.png");
}

/// Close ups for checking critters by eye; nothing the README uses.
fn critter_sheets() {
    let cfg = Config::default;
    // A 22 px menu bar with critters, up close.
    let mut core = demo(cfg(), busy());
    core.demo_pose(false, None, None, 0.3);
    core.set_bar(true);
    let (sw, sh) = core.strip_size(22.0);
    core.render_strip(sw, sh, 6.0, false).unwrap().save_png("target/critters-bar.png").unwrap();

    // Every body with every accessory in every state, for checking legibility.
    let rows = [
        (Status::Idle, true),
        (Status::Working, true),
        (Status::Done, false),
        (Status::NeedsInput, true),
        (Status::Error, true),
    ];
    let bodies = ["cat", "mouse", "duck", "owl", "fox", "crab", "hedgehog"];
    for scale in [1.0f32, 4.0] {
        let pills: Vec<Pixmap> = bodies
            .iter()
            .flat_map(|b| rows.iter().map(move |row| (b, row)))
            .map(|(b, &(status, seen))| {
                let sessions = Accessory::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, &a)| {
                        let mut s = session(&format!("{i:02}"), "p", "Demo", status, "x", 20_000, seen);
                        s.critter = Some(critter(b, a));
                        s.pet.context = Some((i * 8) as u8);
                        s
                    })
                    .collect();
                let mut core = demo(cfg(), state(sessions, None));
                core.demo_pose(false, None, None, 0.3);
                let (w, h) = core.desired_size();
                core.render(w, h, scale).unwrap()
            })
            .collect();
        let step = pills[0].height() + 6;
        let mut sheet = Pixmap::new(pills[0].width() + 8, pills.len() as u32 * step + 4).unwrap();
        sheet.fill(c(0x1e1e2e, 1.0));
        for (i, pill) in pills.iter().enumerate() {
            let y = 4 + i as i32 * step as i32;
            sheet.draw_pixmap(4, y, pill.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        sheet.save_png(format!("target/accessories-{scale}x.png")).unwrap();
    }
}

/// Every look of the pill, the panel and the menu bar strip, in `target/frames`: to compare before
/// and after a change that should not show.
fn frames() {
    let dir = Path::new("target/frames");
    std::fs::create_dir_all(dir).unwrap();
    let mut crowd = busy();
    let mut more = vec![
        session(
            "e",
            "webapp",
            "",
            Status::Error,
            "Failed · overloaded error while talking to the server",
            9_000,
            false,
        ),
        session("f", "docs", "Wait for agents", Status::Working, "2 background agents", 70_000, false),
        session("g", "api", "Compact", Status::Working, "Compacting context", 30_000, false),
        session("h", "infra", "Build", Status::Working, "Bash · npm run build", 13 * MIN, false),
        session("i", "api", "", Status::Done, "All done", 4 * MIN, true),
        session("j", "webapp", "Leaving", Status::Done, "Bye", 60_000, true),
        session("k", "docs", "Dismissed", Status::Idle, "Ready", 60_000, true),
    ];
    more[1].subagents = (0..6)
        .map(|i| agent(&format!("f{i}"), "Explore", "Look", "Read · a.rs", 5_000, (i > 3).then_some(2_000)))
        .collect();
    more[2].compacting = Some(Compaction::default());
    more[3].quiet_since = Some(NOW - 12 * MIN);
    more[4].origin.agent = Agent::Copilot;
    more[5].left = Some(Exit { at: NOW - 500, dismissed: false, waves: false });
    more[6].left = Some(Exit { at: NOW - 500, dismissed: true, waves: false });
    more[6].pet.context = Some(80);
    for (i, mut s) in more.into_iter().enumerate() {
        s.started = NOW - 2 * HOUR + i as u64 * MIN;
        crowd.sessions.insert(s.id.clone(), s);
    }
    let few = || state(vec![session("a", "webapp", "One", Status::Working, "Edit · a.rs", 20_000, false)], Some(88.0));
    let mut blocked =
        state(vec![session("a", "webapp", "One", Status::Error, "Usage limit reached", 20_000, true)], Some(100.0));
    blocked.sessions.get_mut("a").unwrap().limited = true;
    blocked.limits.hit = Some(Hit { until: NOW + HOUR, weekly: true, at: NOW - MIN });
    let copy = |st: &State| State { sessions: st.sessions.clone(), limits: st.limits.clone(), ..State::default() };
    let mut shared = busy();
    for (id, status) in [("a", Status::Working), ("b", Status::Working), ("c", Status::NeedsInput)] {
        let s = shared.sessions.get_mut(id).unwrap();
        (s.status, s.seen, s.wrote) = (status, true, vec!["/home/me/src/webapp/.git".into()]);
    }
    let scenes = [
        ("crowd", crowd),
        ("shared", shared),
        ("few", few()),
        ("blocked", blocked),
        ("empty", state(Vec::new(), None)),
    ];
    let looks = [("dots", false, Art::Burrow), ("burrow", true, Art::Burrow), ("tiles", true, Art::Tiles)];
    for (scene, st) in &scenes {
        for (look, critters, style) in looks {
            for (size, layout, large, corner) in [
                ("row", Layout::Horizontal, Large::Off, Corner::TopRight),
                ("column", Layout::Vertical, Large::Off, Corner::BottomLeft),
                ("large", Layout::Horizontal, Large::Both, Corner::BottomRight),
            ] {
                let cfg = Config {
                    critters,
                    style,
                    layout,
                    large,
                    corner,
                    messages: true,
                    hide_when_empty: false,
                    ..Config::default()
                };
                let mut core = demo(cfg, copy(st));
                let save = |core: &mut Core, what: &str| {
                    let (w, h) = core.desired_size();
                    core.render(w, h, 1.5)
                        .unwrap()
                        .save_png(dir.join(format!("{scene}-{look}-{size}-{what}.png")))
                        .unwrap();
                };
                for (what, expanded, hover) in [
                    ("pill", false, None),
                    ("pill-hover", false, Some((20.0, 12.0))),
                    ("panel", true, None),
                    ("panel-bubble", true, Some((281.0, 20.0))),
                    ("panel-row", true, Some((90.0, 150.0))),
                ] {
                    core.demo_pose(expanded, hover, None, 0.7);
                    save(&mut core, what);
                }
                core.demo_pose(true, None, None, 0.7);
                core.set_screen_height(Some(420.0));
                save(&mut core, "panel-short");
                core.set_screen_height(None);
                core.demo_pose(false, None, Some("sound off"), 0.7);
                save(&mut core, "flash");
                core.demo_pose(true, None, None, 0.7);
                core.demo_morph(true, 0.4);
                save(&mut core, "opening");
                if size == "row" {
                    core.demo_pose(false, None, None, 0.7);
                    core.set_bar(true);
                    for light in [false, true] {
                        let (w, h) = core.strip_size(22.0);
                        let pix = core.render_strip(w, h, 2.0, light).unwrap();
                        pix.save_png(dir.join(format!("{scene}-{look}-strip-{light}.png"))).unwrap();
                    }
                }
            }
        }
    }
}

/// The animals the made up projects drew.
fn animal_of(project: &str) -> &'static str {
    match project {
        "webapp" => "fox",
        "docs" => "bear",
        "infra" => "owl",
        _ => "duck",
    }
}

fn critter(name: &str, accessory: Accessory) -> Critter {
    Critter { repo: String::new(), animal: Animal::by_name(name).unwrap(), accessory, alone: false }
}

/// Every animal in every state, and the accessories that tell siblings apart.
fn cast() {
    let states = [
        ("asleep", Status::Idle, true),
        ("working", Status::Working, true),
        ("done", Status::Done, false),
        ("asking", Status::NeedsInput, false),
        ("failed", Status::Error, false),
    ];
    let (cell_w, cell_h, left) = (46.0, 48.0, 62.0);
    let (w, h) = (left + Animal::ALL.len() as f32 * cell_w + 14.0, 40.0 + (states.len() + 1) as f32 * cell_h + 44.0);
    let mut scene = backdrop_plain(w, h);
    let mut fonts = Fonts::load();
    let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
    let mut put = |x: f32, y: f32, crit: Critter, status: Status, seen: bool| {
        let mut s = session("cast", "p", "Demo", status, "x", 20_000, seen);
        s.critter = Some(crit);
        let f = Figure { s: &s, i: 0, x, y, r: 11.0, now: NOW, t: 0.4 };
        art::draw(&mut p, &f, &Scene::default());
    };
    for (i, a) in Animal::ALL.into_iter().enumerate() {
        let x = left + (i as f32 + 0.5) * cell_w;
        for (j, &(_, status, seen)) in states.iter().enumerate() {
            put(x, 56.0 + j as f32 * cell_h, critter(a.name(), Accessory::Plain), status, seen);
        }
        if let Some(&worn) = Accessory::ALL.get(i) {
            put(x, 70.0 + states.len() as f32 * cell_h, critter("cat", worn), Status::Working, true);
        }
    }
    let mut label = |text: &str, x: f32, y: f32| {
        p.text(text, x, y, 11.0, false, SUBTLE);
    };
    for (i, a) in Animal::ALL.into_iter().enumerate() {
        label(a.name(), left + (i as f32 + 0.5) * cell_w - a.name().len() as f32 * 2.9, 22.0);
    }
    for (j, (name, ..)) in states.iter().enumerate() {
        label(name, 14.0, 66.0 + j as f32 * cell_h);
    }
    label("looks", 14.0, 80.0 + states.len() as f32 * cell_h);
    label(
        "one animal per repository; sessions in the same one wear different looks",
        left + 10.0,
        112.0 + states.len() as f32 * cell_h,
    );
    save_png(&scene, "critter-cast.png");
}

/// The same sessions in each style.
fn styles() {
    let cases = [("burrow (default)", Art::Burrow), ("tiles", Art::Tiles)];
    let (w, h) = (500.0, 90.0);
    let mut scene = backdrop_plain(w, h);
    let mut fonts = Fonts::load();
    for (i, (caption, style)) in cases.into_iter().enumerate() {
        let mut core = demo(Config { style, ..Config::default() }, busy());
        core.demo_pose(false, None, None, 0.3);
        let ((pw, ph), pix) = overlay(&mut core);
        let cx = 8.0 + (i as f32 + 0.5) * (w - 16.0) / cases.len() as f32;
        place(&mut scene, &pix, cx - pw / 2.0, 18.0);
        let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
        let tw = p.fonts.measure(caption, 11.0, false);
        p.text(caption, cx - tw / 2.0, 18.0 + ph + 20.0, 11.0, false, SUBTLE);
    }
    save_png(&scene, "styles.png");
}

fn backdrop_plain(w: f32, h: f32) -> Pixmap {
    let (pw, ph) = ((w * SCALE) as u32, (h * SCALE) as u32);
    let mut pix = Pixmap::new(pw, ph).unwrap();
    let bg = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, ph as f32),
        vec![GradientStop::new(0.0, c(0x24243a, 1.0)), GradientStop::new(1.0, c(0x1a1a2a, 1.0))],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    fill_rect(&mut pix, 0.0, 0.0, pw as f32, ph as f32, bg);
    let mut fonts = Fonts::load();
    let mut p = Painter { pix: &mut pix, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
    p.rrect(0.5, 0.5, w - 1.0, h - 1.0, 10.0, None, Some((TEXT.a(0.06), 1.0)));
    pix
}

/// The pill as a row and as a column, each at normal and at large size.
fn layouts() {
    let (w, h) = (500.0, 420.0);
    let mut scene = backdrop_plain(w, h);
    let mut fonts = Fonts::load();
    let cases = [
        ("horizontal", Layout::Horizontal, Large::Off, 22.0, 48.0),
        ("horizontal, large", Layout::Horizontal, Large::Both, 22.0, 150.0),
        ("vertical", Layout::Vertical, Large::Off, 338.0, 48.0),
        ("vertical, large", Layout::Vertical, Large::Both, 410.0, 48.0),
    ];
    for (caption, layout, large, x, y) in cases {
        let mut core = demo(Config { layout, large, ..Config::default() }, busy());
        core.demo_pose(false, None, None, 0.3);
        let ((pw, _), pix) = overlay(&mut core);
        place(&mut scene, &pix, x, y);
        let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
        let cx =
            if layout == Layout::Vertical { x + (pw - p.fonts.measure(caption, 11.0, false)) / 2.0 } else { x + 8.0 };
        p.text(caption, cx, y - 10.0, 11.0, false, SUBTLE);
    }
    save_png(&scene, "layouts.png");
}

/// What there is to see in a large pill only.
fn large() {
    let (w, h) = (500.0, 112.0);
    let mut scene = backdrop_plain(w, h);
    let mut web = session("a", "webapp", "Fix login", Status::Working, "Edit · session.ts", 40_000, false);
    web.subagents = vec![
        agent("a1", "Explore", "Find auth middleware", "Grep · redirectTo", 74_000, None),
        agent("a2", "general-purpose", "Write tests", "Bash · npm test", 41_000, None),
    ];
    let read = session("b", "infra", "Read up", Status::Working, "Read · main.tf", 50_000, false);
    let mut search = session("c", "search", "Find it", Status::Working, "Grep · x", 50_000, false);
    search.busy = Busy::Search;
    search.critter = Some(critter("cat", Accessory::Bow));
    let mut done = session("d", "docs", "Rewrite quickstart", Status::Done, "Done", 2_000, false);
    done.critter = Some(critter("frog", Accessory::Plain));
    let idle = session("e", "docs", "Nothing to do", Status::Idle, "Ready", 26 * MIN, false);
    let mut failed = session("f", "shop", "Failed", Status::Error, "Failed", 60_000, true);
    failed.critter = Some(critter("rabbit", Accessory::Plain));
    let mut st = state(vec![web, read, search, done, idle, failed], Some(40.0));
    for i in 0..12 {
        st.book.garden.plant(if i == 5 { Bloom::Tasks } else { Bloom::Turn }, NOW - HOUR + i * MIN);
    }
    let mut core = demo(Config { large: Large::Pill, ..Config::default() }, st);
    core.demo_pose(false, None, None, 0.8);
    let ((pw, ph), pix) = overlay(&mut core);
    place(&mut scene, &pix, (w - pw) / 2.0, (h - ph) / 2.0);
    save_png(&scene, "large.png");
}

/// The settings window in a plain frame, as `agentimals settings` or the panel's cog opens it.
fn settings_window() {
    let (ww, wh) = (settings::W, settings::height());
    let bar = 30.0;
    let (w, h) = (ww + 40.0, wh + bar + 40.0);
    let mut scene = backdrop_plain(w, h);
    let mut fonts = Fonts::load();
    let pal = Palette::default();
    {
        let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal };
        // Window frame and title bar.
        p.rrect(19.0, 19.0, ww + 2.0, wh + bar + 2.0, 9.0, Some(Rgba::hex(0x181825)), Some((TEXT.a(0.12), 1.0)));
        let title = "agentimals settings";
        let tw = p.fonts.measure(title, 12.0, true);
        p.text(title, 20.0 + (ww - tw) / 2.0, 20.0 + bar / 2.0 + 4.0, 12.0, true, SUBTLE);
        for (i, hex) in [0xf38ba8, 0xf9e2af, 0xa6e3a1].into_iter().enumerate() {
            p.circle(36.0 + i as f32 * 18.0, 20.0 + bar / 2.0, 5.5, Rgba::hex(hex).a(0.8));
        }
    }
    let cfg = Config { sound_done: true, ..Config::default() };
    let home =
        |name: &str| Home { name: name.into(), pin: name.into(), animal: Animal::by_name(animal_of(name)).unwrap() };
    let repos = ["webapp", "api", "docs", "infra"].map(home).to_vec();
    let picked = Animal::by_name("duck");
    let model = Model {
        cfg,
        auto_hide: false,
        muted: false,
        error: None,
        repos,
        picked,
        walkie_hooked: true,
        headset_allowed: true,
    };
    let mut win = Pixmap::new((ww * SCALE) as u32, (wh * SCALE) as u32).unwrap();
    let mut p = Painter { pix: &mut win, scale: SCALE, fonts: &mut fonts, pal };
    settings::draw(&mut p, &model, None, ww, wh);
    place(&mut scene, &win, 20.0, 20.0 + bar);
    save_png(&scene, "settings.png");
}

/// The macOS menu bar strip on a dark and a light menu bar, next to made up status items.
fn menubar() {
    let (w, bar_h, gap) = (440.0, 24.0, 8.0);
    let h = 2.0 * bar_h + gap;
    let mut scene = Pixmap::new((w * SCALE) as u32, (h * SCALE) as u32).unwrap();
    let mut fonts = Fonts::load();
    for (i, light) in [false, true].into_iter().enumerate() {
        let top = i as f32 * (bar_h + gap);
        let (bar, ink) =
            if light { (Rgba::hex(0xe9e9ee), Rgba::hex(0x1d1d1f)) } else { (Rgba::hex(0x26262c), Rgba::hex(0xf2f2f7)) };
        let mut p = Painter { pix: &mut scene, scale: SCALE, fonts: &mut fonts, pal: Palette::default() };
        p.rrect(0.0, top, w, bar_h, 0.0, Some(bar), None);
        let clock = "Sat 28 Nov  14:32";
        let cw = p.fonts.measure(clock, 12.0, false);
        let mut x = w - 12.0 - cw;
        p.text(clock, x, top + bar_h / 2.0 + 4.5, 12.0, false, ink);
        // Stand ins for other status items: a battery and a wifi fan.
        x -= 34.0;
        p.rrect(x, top + 8.0, 20.0, 9.0, 2.5, None, Some((ink.a(0.9), 1.0)));
        p.rrect(x + 2.0, top + 10.0, 12.0, 5.0, 1.2, Some(ink.a(0.9)), None);
        x -= 26.0;
        for k in 0..3 {
            let r = 3.0 + k as f32 * 3.2;
            p.arc(x + 8.0, top + 17.0, r, -2.4, 1.65, 1.6, ink.a(0.9));
        }
        let mut core = demo(Config::default(), busy());
        core.demo_pose(false, None, None, 0.3);
        core.set_bar(true);
        let (sw, sh) = core.strip_size(bar_h);
        let pix = core.render_strip(sw, sh, SCALE, light).unwrap();
        place(&mut scene, &pix, x - 14.0 - sw as f32, top + (bar_h - sh as f32) / 2.0);
    }
    save_png(&scene, "menubar.png");
}

fn main() {
    std::fs::create_dir_all("docs").unwrap();
    settings_window();
    states(true);
    states(false);
    critter_sheets();
    frames();
    cast();
    styles();
    art::icon(256).unwrap().save_png("docs/icon.png").unwrap();
    limits();
    badges();
    voice();
    panel();
    layouts();
    large();
    menubar();
    hero();
    message_gif();
}
