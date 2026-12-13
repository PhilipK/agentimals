//! One frame: how large it is, when it is due, and painting it.

use super::Core;
use super::lineup::View;
use super::panel::{Panel, draw_panel};
use super::pill::{COG, cog_end, cog_spot, draw_flash, draw_pill};
use super::pointer::Target;
use super::style::{CLOCK, GAP, LABEL_SIZE, LARGE, PAD, Style};
use super::usage::stable_width;
use crate::art;
use crate::render::Painter;
use crate::session::{Session, Status};
use std::time::Duration;
use tiny_skia::Pixmap;

/// Premultiplied RGBA (tiny-skia) to premultiplied BGRA, the byte order of Wayland ARGB8888,
/// Win32 DIBs and CoreGraphics 32 bit little endian.
pub fn to_bgra(src: &[u8], dst: &mut [u8]) {
    for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = s[3];
    }
}

impl Core {
    pub(super) fn style(&self) -> Style {
        Style { now: self.clock.now_ms(), ..Style::new(&self.cfg, self.bar) }
    }

    /// The panel with `sessions` in it.
    pub(super) fn panel<'a>(&self, sessions: &[&'a Session]) -> Panel<'a> {
        // The far end keeps the same distance from the edge as a pill in the corner.
        let gap = if self.bar { 0 } else { self.cfg.gaps().1 };
        let room = self.screen_h.map(|h| h - (gap + self.cfg.margin) as f32);
        Panel::new(self.style(), sessions, &self.fonts, room)
    }

    /// How much larger than its nominal size the window's content is drawn right now.
    pub(super) fn zoom(&self) -> f32 {
        self.zoom_for(self.expanded)
    }

    /// How much larger than nominal the panel when `open`, or the pill, is drawn.
    pub(super) fn zoom_for(&self, open: bool) -> f32 {
        if self.cfg.large.pill() && !open && !self.bar { LARGE } else { 1.0 }
    }

    /// Animals in the panel when `open`, or the pill, are large enough for more to them.
    pub(super) fn detailed(&self, open: bool) -> bool {
        match open {
            true => self.cfg.large.panel(),
            false => self.cfg.large.pill() && !self.bar,
        }
    }

    /// Window size in logical px. While the pill grows into the panel or shrinks back, the window
    /// has room for both.
    pub fn desired_size(&self) -> (u32, u32) {
        let view = self.lineup();
        if self.openness().is_some() {
            let (a, b) = (self.panel_size(&view), self.pill_size(&view));
            return (a.0.max(b.0), a.1.max(b.1));
        }
        if self.expanded {
            return self.panel_size(&view);
        }
        self.pill_size(&view)
    }

    /// Size of the panel in logical px.
    pub(super) fn panel_size(&self, view: &View) -> (u32, u32) {
        self.panel(&view.sessions).size()
    }

    /// Size of the pill, or of what stands in for it, in logical px.
    pub(super) fn pill_size(&self, view: &View) -> (u32, u32) {
        let n = view.sessions.len();
        let lv = self.limit_view(self.clock.now_ms());
        if self.bar {
            return (1, 1);
        }
        if self.flash.is_none() && !self.dragging() && self.pill_hidden(view) {
            return (1, 1);
        }
        let st = self.style();
        let zoom = self.zoom_for(false);
        let sized = |(w, h): (f32, f32)| ((w * zoom).ceil() as u32, (h * zoom).ceil() as u32);
        if let Some((_, text)) = &self.flash {
            return sized((PAD * 2.0 + 4.0 + self.fonts.measure(text, LABEL_SIZE, true), st.pill_h));
        }
        let countdown = lv.countdown().map(|c| CLOCK + 4.0 + stable_width(&self.fonts, &c, LABEL_SIZE));
        // The cog has room of its own at the end, or stands in the middle of an empty pill.
        let cog = if self.pill_cog() { GAP + COG } else { 0.0 };
        if n == 0 {
            return sized(st.pill(countdown.map_or(st.pill_h, |len| PAD * 2.0 + len + cog)));
        }
        let mut len = st.start + st.dots_len(view.sessions.iter().copied()) + st.end;
        if let Some(label) = self.urgent_label(view) {
            len += GAP + st.sign + self.fonts.measure(&label, LABEL_SIZE, true).min(120.0);
        }
        if let Some(c) = countdown {
            len += GAP + st.sign + c;
        }
        sized(st.pill(len + cog))
    }

    /// The pill does not open into the panel on hover, so it has the settings cog instead.
    pub(super) fn pill_cog(&self) -> bool {
        !self.opens_on_hover()
    }

    /// Center of the pill's settings cog, unzoomed, when the pill has one and shows.
    pub(super) fn pill_cog_spot(&self) -> Option<(f32, f32)> {
        if !self.pill_cog() || self.bar || self.flash.is_some() {
            return None;
        }
        let view = self.lineup();
        if self.pill_hidden(&view) {
            return None;
        }
        let st = self.style();
        let zoom = self.zoom_for(false);
        let (w, h) = self.pill_size(&view);
        let (w, h) = (w as f32 / zoom, h as f32 / zoom);
        let (len, mid) = if st.vertical { (h, w / 2.0) } else { (w, h / 2.0) };
        let countdown = self.limit_view(self.clock.now_ms()).countdown().is_some();
        let end = cog_end(&st, view.sessions.is_empty(), countdown);
        Some(cog_spot(len, mid, st.vertical, end))
    }

    pub(super) fn animating(&self) -> bool {
        if self.morph.is_some() {
            return true;
        }
        // Critters always breathe, blink or look around.
        if self.cfg.critters && !self.hidden() && !(self.state.sessions.is_empty() && self.leaving.is_empty()) {
            return true;
        }
        self.busy()
    }

    /// Some dot's status calls for motion.
    pub(super) fn busy(&self) -> bool {
        if self.hidden() {
            return false;
        }
        self.state.sessions.values().any(|s| match s.status {
            Status::Working => true,
            Status::NeedsInput => true,
            Status::Error => !s.seen,
            _ => false,
        })
    }

    /// True when it is time for the next `render`, as something changed or is to move on. Motion
    /// keeps to the pace of `interval`, however often the backend asks: the mouse and the hooks
    /// wake it far more often.
    pub fn needs_draw(&self) -> bool {
        if self.dirty {
            return true;
        }
        // Timers are not exact: one that is a little early must not cost a frame.
        let due = || self.drawn.is_none_or(|at| self.clock.since(at) >= self.interval() * 3 / 4);
        (self.moved || self.animating()) && due()
    }

    /// How long the backend may sleep before the next `tick`.
    pub fn interval(&self) -> Duration {
        // A recording is listened to as it goes, to call and to send in time.
        let longest = if self.walkie.recording() { Duration::from_millis(100) } else { Duration::MAX };
        let pace = self.pace().min(longest);
        if self.moved { pace.min(Duration::from_millis(33)) } else { pace }
    }

    pub(super) fn pace(&self) -> Duration {
        // macOS polls the pointer while the button is held.
        if self.press.is_some() || self.morph.is_some() {
            return Duration::from_millis(16);
        }
        if self.cfg.critters && !self.hidden() {
            let now = self.clock.now_ms();
            if !self.leaving.is_empty() || self.state.sessions.values().any(|s| art::lively(s, now)) {
                return Duration::from_millis(33);
            }
        }
        if self.busy() || self.hover_since.is_some() || self.left_at.is_some() {
            Duration::from_millis(50)
        } else if self.animating() {
            // Nothing but breathing and blinking: go easy on the CPU while only the pill shows.
            Duration::from_millis(if self.expanded { 66 } else { 200 })
        } else {
            Duration::from_millis(500)
        }
    }

    pub(super) fn start_frame(&mut self) {
        self.dirty = false;
        self.moved = false;
        self.drawn = Some(self.clock.now());
    }

    /// Paint a frame of logical size `w` x `h` at `scale` device px per logical px.
    pub fn render(&mut self, w: u32, h: u32, scale: f32) -> Option<Pixmap> {
        self.start_frame();
        if let Some(b) = self.between(&self.lineup()) {
            return self.render_between(w, h, scale, &b);
        }
        self.paint(self.expanded, w, h, scale, false)
    }

    /// Paint the panel when `open`, or the pill, `w` x `h` logical px. With `ghost` the critters
    /// are left out.
    pub(super) fn paint(&mut self, open: bool, w: u32, h: u32, scale: f32, ghost: bool) -> Option<Pixmap> {
        let bw = (w as f32 * scale).round().max(1.0) as u32;
        let bh = (h as f32 * scale).round().max(1.0) as u32;
        let mut pix = Pixmap::new(bw, bh)?;
        let t = self.clock.since(self.start).as_secs_f32();

        // Take what we need out of self so the painter can borrow fonts mutably.
        let opacity = self.cfg.opacity;
        let now_ms = self.clock.now_ms();
        let hit = self.hover.and_then(|(x, y)| self.hit(x, y));
        let sessions = self.cast();
        let label = self.urgent_label(&View { sessions: sessions.iter().collect() });
        let hidden = self.hidden();
        let flash = self.flash.as_ref().map(|(_, text)| text.to_string());
        let lv = self.limit_view(now_ms);
        // The pill's cog shows while the pointer is on the pill.
        let cog = (self.pill_cog() && !ghost && self.hover.is_some() && !self.hover_strip)
            .then_some(hit == Some(Target::Settings));
        let mut st = Style { ghost, ..self.style() };
        st.scene.detail = self.detailed(open);
        let zoom = self.zoom_for(open);
        if !self.hover_strip {
            st.scene.pointer = self.hover.map(|(x, y)| (x as f32 / zoom, y as f32 / zoom));
        }
        let panel = open.then(|| {
            let panel = self.panel(&sessions.iter().collect::<Vec<_>>());
            Panel { st: st.clone(), ..panel }
        });
        // What is drawn below knows nothing of the zoom.
        let (w, h) = (w as f32 / zoom, h as f32 / zoom);
        let mut p = Painter { pix: &mut pix, scale: scale * zoom, fonts: &mut self.fonts, pal: self.cfg.colors };
        p.clear();
        if let Some(panel) = panel {
            draw_panel(&mut p, (w, h), panel, hit.as_ref(), t, &lv);
        } else if self.bar {
            // The strip carries the collapsed view.
        } else if let Some(text) = flash {
            draw_flash(&mut p, w, st.pill_h, &text, opacity);
        } else if !hidden {
            let garden = if self.cfg.garden { self.state.book.garden.flowers(now_ms) } else { &[] };
            draw_pill(&mut p, (w, h), &sessions, label.as_deref(), t, opacity, &lv, garden, cog, st);
        }
        Some(pix)
    }
}
