//! The visualizer styles: KPlayer's ten (F052-F061), with its names and
//! looks (`screensaver.h`, `ss_viz_*`), plus the mock-up's plain spectrum
//! at position 4 (S08e, "4/10 · Espectro"), all driven by the bands and
//! peaks they are given instead of KPlayer's synthetic ones.
//!
//! KPlayer drew on a 640x480 screen; the styles keep its numbers in that
//! space and a [`View`] maps them onto the screen behind the controls.
//! Style 1 is the mock-up's spectrum (S08e: 28 bars, blue to pink, round
//! tops) with KPlayer's floating peak caps, ribbons and sparks; style 4,
//! Espectro, is those bars alone, as the mock-up draws them.
//!
//! Every shape of a frame goes into one vertex buffer (kept between
//! frames, so drawing allocates nothing once it has grown) and reaches
//! the GPU in a single `render_geometry` call.
use super::BANDS;
use crate::app::Frame;
use sdl2::pixels::Color;
use sdl2::rect::{FPoint, Rect};
use sdl2::render::Vertex;
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Bars,
    Alchemy,
    Pulse,
    Spectrum,
    Plenitude,
    Cosmos,
    NeonTunnel,
    MatrixRain,
    Flame,
    Prism3d,
    SpiralGalaxy,
}

impl Style {
    /// KPlayer's order (`ss_viz_labels`, 1 to 10) with the mock-up's
    /// Espectro fourth (S08e).
    pub const ALL: [Style; 11] = [
        Style::Bars,
        Style::Alchemy,
        Style::Pulse,
        Style::Spectrum,
        Style::Plenitude,
        Style::Cosmos,
        Style::NeonTunnel,
        Style::MatrixRain,
        Style::Flame,
        Style::Prism3d,
        Style::SpiralGalaxy,
    ];

    /// 1 to [`Style::ALL`]'s length.
    pub fn number(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0) + 1
    }

    /// The style `step` places away, round them all.
    pub fn step(self, step: i32) -> Style {
        let at = (self.number() as i32 - 1 + step).rem_euclid(Self::ALL.len() as i32);
        Self::ALL[at as usize]
    }

    /// Its name in the catalog.
    pub fn key(self) -> &'static str {
        match self {
            Style::Bars => "player.viz.bars",
            Style::Spectrum => "player.viz.spectrum",
            Style::Alchemy => "player.viz.alchemy",
            Style::Pulse => "player.viz.pulse",
            Style::Plenitude => "player.viz.plenitude",
            Style::Cosmos => "player.viz.cosmos",
            Style::NeonTunnel => "player.viz.tunnel",
            Style::MatrixRain => "player.viz.matrix",
            Style::Flame => "player.viz.flame",
            Style::Prism3d => "player.viz.prism",
            Style::SpiralGalaxy => "player.viz.galaxy",
        }
    }
}

/// Bars of styles 1 and 4: the mock-up's 28.
pub const BARS: usize = 28;

/// Draws `style` for the stage `area` (the mock-up's spectrum box; the
/// other styles fill the screen above its bottom, behind the top bar) at
/// `t` seconds.
pub fn draw(
    style: Style,
    f: &mut Frame,
    area: Rect,
    bands: &[f32; BANDS],
    peaks: &[f32; BANDS],
    t: f32,
) -> Result<(), String> {
    INK.with(|ink| {
        let mut ink = ink.borrow_mut();
        let (w, _) = f.size();
        let clip = fill(&mut ink, style, area, w, bands, peaks, t);
        f.canvas.set_clip_rect(Some(clip));
        let drawn = f
            .canvas
            .render_geometry(&ink.vertices, None, ink.indices.as_slice());
        f.canvas.set_clip_rect(None);
        drawn
    })
}

/// The vertices `style` would draw for this stage on a screen `w` wide
/// (what [`draw`] sends to the GPU; tests).
pub fn shapes(
    style: Style,
    area: Rect,
    w: u32,
    bands: &[f32; BANDS],
    peaks: &[f32; BANDS],
    t: f32,
) -> usize {
    INK.with(|ink| {
        let mut ink = ink.borrow_mut();
        fill(&mut ink, style, area, w, bands, peaks, t);
        ink.vertices.len()
    })
}

/// One frame of `style` into `ink`; the clip it is drawn under.
fn fill(
    ink: &mut Ink,
    style: Style,
    area: Rect,
    w: u32,
    bands: &[f32; BANDS],
    peaks: &[f32; BANDS],
    t: f32,
) -> Rect {
    ink.clear();
    let backdrop = Rect::new(0, 0, w.max(1), area.bottom().max(1) as u32);
    let view = View::new(backdrop);
    let levels = Levels::of(bands);
    let d = Draw {
        ink,
        v: view,
        b: bands,
        p: peaks,
        l: levels,
        t,
    };
    match style {
        Style::Bars => bars_waves(d, area),
        Style::Spectrum => spectrum_bars(d.ink, bands, peaks, area, false),
        Style::Alchemy => alchemy(d),
        Style::Pulse => pulse(d),
        Style::Plenitude => plenitude(d),
        Style::Cosmos => cosmos(d),
        Style::NeonTunnel => tunnel(d),
        Style::MatrixRain => matrix(d),
        Style::Flame => flame(d),
        Style::Prism3d => prism(d),
        Style::SpiralGalaxy => galaxy(d),
    }
    match style {
        Style::Bars | Style::Spectrum => area,
        _ => backdrop,
    }
}

thread_local! {
    static INK: RefCell<Ink> = RefCell::new(Ink::with_capacity(8192));
}

/// One frame's triangles.
struct Ink {
    vertices: Vec<Vertex>,
    indices: Vec<i32>,
}

type P = (f32, f32);

fn vertex((x, y): P, c: Color) -> Vertex {
    Vertex {
        position: FPoint::new(x, y),
        color: c,
        tex_coord: FPoint::new(0., 0.),
    }
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color::RGBA(c.r, c.g, c.b, a.clamp(0., 255.) as u8)
}

impl Ink {
    fn with_capacity(n: usize) -> Self {
        Ink {
            vertices: Vec::with_capacity(n),
            indices: Vec::with_capacity(n * 2),
        }
    }

    fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
    }

    fn base(&self) -> i32 {
        self.vertices.len() as i32
    }

    /// Corners clockwise from the top left.
    fn quad(&mut self, p: [P; 4], c: [Color; 4]) {
        let b = self.base();
        for k in 0..4 {
            self.vertices.push(vertex(p[k], c[k]));
        }
        self.indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    /// A box shaded from `top` to `bottom`.
    fn shade(&mut self, x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
        if w <= 0. || h <= 0. {
            return;
        }
        self.quad(
            [(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
            [top, top, bottom, bottom],
        );
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.shade(x, y, w, h, c, c);
    }

    /// A stroke `width` wide.
    fn line(&mut self, a: P, b: P, width: f32, c: Color) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        if len < 0.01 {
            return;
        }
        let (nx, ny) = (-dy / len * width / 2., dx / len * width / 2.);
        self.quad(
            [
                (a.0 + nx, a.1 + ny),
                (b.0 + nx, b.1 + ny),
                (b.0 - nx, b.1 - ny),
                (a.0 - nx, a.1 - ny),
            ],
            [c; 4],
        );
    }

    fn segments(r: f32) -> usize {
        ((r * 0.9) as usize).clamp(if r < 2.5 { 6 } else { 10 }, 32)
    }

    /// A disc: `inner` at the centre, `outer` at the edge.
    fn disc_shaded(&mut self, c: P, r: f32, inner: Color, outer: Color) {
        if r <= 0. {
            return;
        }
        let n = Self::segments(r);
        let b = self.base();
        self.vertices.push(vertex(c, inner));
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU;
            self.vertices
                .push(vertex((c.0 + r * a.cos(), c.1 + r * a.sin()), outer));
        }
        for k in 0..n as i32 {
            let next = (k + 1) % n as i32;
            self.indices.extend([b, b + 1 + k, b + 1 + next]);
        }
    }

    fn disc(&mut self, c: P, r: f32, color: Color) {
        self.disc_shaded(c, r, color, color);
    }

    /// The band between two circles, `ci` on the inner one, `co` outside.
    fn annulus(&mut self, c: P, inner: f32, outer: f32, ci: Color, co: Color) {
        if outer <= 0. || outer <= inner {
            return;
        }
        let inner = inner.max(0.);
        let n = Self::segments(outer);
        let b = self.base();
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU;
            let (cs, sn) = (a.cos(), a.sin());
            self.vertices
                .push(vertex((c.0 + inner * cs, c.1 + inner * sn), ci));
            self.vertices
                .push(vertex((c.0 + outer * cs, c.1 + outer * sn), co));
        }
        for k in 0..n as i32 {
            let next = (k + 1) % n as i32;
            let (i0, o0, i1, o1) = (b + 2 * k, b + 2 * k + 1, b + 2 * next, b + 2 * next + 1);
            self.indices.extend([i0, o0, o1, i0, o1, i1]);
        }
    }

    /// KPlayer's `glow_circle`: `size` discs of 7 % of `c`'s alpha each,
    /// one pixel apart: solid to `r`, fading out to `r + size`.
    fn glow(&mut self, c: P, r: f32, size: f32, color: Color) {
        let layers = size.max(1.);
        let each = f32::from(color.a) / 255. * 0.07;
        let inner = 255. * (1. - (1. - each).powf(layers));
        let solid = with_alpha(color, inner);
        self.disc(c, r, solid);
        self.annulus(c, r, r + size, solid, with_alpha(color, 0.));
    }
}

/// KPlayer's 640x480 drawing space on the screen: `k` screen px per
/// KPlayer px, the centre at the backdrop's, and the KPlayer coordinates
/// that are on screen (`left`..`right`, `top`..`bottom`).
#[derive(Clone, Copy)]
struct View {
    ox: f32,
    oy: f32,
    k: f32,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl View {
    fn new(r: Rect) -> Self {
        let (w, h) = (r.width().max(1) as f32, r.height().max(1) as f32);
        // Between fitting the width and the height: round shapes stay
        // round and fill most of a wide or a square screen.
        let k = ((w / 640.) * (h / 480.)).sqrt();
        View {
            ox: r.x() as f32 + w / 2.,
            oy: r.y() as f32 + h / 2.,
            k,
            left: 320. - w / 2. / k,
            right: 320. + w / 2. / k,
            top: 240. - h / 2. / k,
            bottom: 240. + h / 2. / k,
        }
    }

    fn p(&self, x: f32, y: f32) -> P {
        (self.ox + (x - 320.) * self.k, self.oy + (y - 240.) * self.k)
    }

    /// A KPlayer length.
    fn s(&self, len: f32) -> f32 {
        len * self.k
    }

    fn width(&self) -> f32 {
        self.right - self.left
    }
}

/// KPlayer's three levels (`ss_update_spectrum`'s out_bass/mid/high).
#[derive(Clone, Copy)]
struct Levels {
    bass: f32,
    mid: f32,
    high: f32,
}

impl Levels {
    fn of(b: &[f32; BANDS]) -> Self {
        let avg = |r: std::ops::Range<usize>| {
            let n = r.len() as f32;
            b[r].iter().sum::<f32>() / n
        };
        Levels {
            bass: avg(0..8),
            mid: avg(8..20),
            high: avg(20..32),
        }
    }
}

/// `ss_hsv_color`.
fn hsv(h: f32, s: f32, v: f32, a: f32) -> Color {
    let h = h.rem_euclid(360.);
    let c = v * s;
    let x = c * (1. - ((h / 60.).rem_euclid(2.) - 1.).abs());
    let (r, g, b) = match (h / 60.) as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = v - c;
    let byte = |u: f32| ((u + m) * 255.).clamp(0., 255.) as u8;
    Color::RGBA(byte(r), byte(g), byte(b), a.clamp(0., 255.) as u8)
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::RGBA(r, g, b, a.clamp(0., 255.) as u8)
}

/// What each style draws with.
struct Draw<'a> {
    ink: &'a mut Ink,
    v: View,
    b: &'a [f32; BANDS],
    p: &'a [f32; BANDS],
    l: Levels,
    t: f32,
}

impl Draw<'_> {
    /// KPlayer's `ss_draw_thick_line` (3 one-pixel lines: about 2 px).
    fn thick(&mut self, a: P, b: P, c: Color) {
        let w = self.v.s(2.).max(1.5);
        self.ink.line(self.v.p(a.0, a.1), self.v.p(b.0, b.1), w, c);
    }

    fn thin(&mut self, a: P, b: P, c: Color) {
        let w = self.v.s(1.).max(1.);
        self.ink.line(self.v.p(a.0, a.1), self.v.p(b.0, b.1), w, c);
    }

    fn fill_circle(&mut self, x: f32, y: f32, r: f32, c: Color) {
        let r = self.v.s(r);
        self.ink.disc(self.v.p(x, y), r, c);
    }

    fn glow_circle(&mut self, x: f32, y: f32, r: f32, c: Color, size: f32) {
        let (r, size) = (self.v.s(r), self.v.s(size));
        self.ink.glow(self.v.p(x, y), r, size, c);
    }

    /// KPlayer's `ring(outer, inner)`.
    fn ring(&mut self, x: f32, y: f32, outer: f32, inner: f32, c: Color) {
        let (o, i) = (self.v.s(outer), self.v.s(inner));
        self.ink.annulus(self.v.p(x, y), i, o, c, c);
    }

    /// A KPlayer box on whole pixels: boxes side by side meet with no
    /// seam (SDL draws a two-triangle box as a filled rectangle, which
    /// truncates fractional edges into gaps).
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        let (x0, y0) = self.v.p(x, y);
        let (x1, y1) = self.v.p(x + w, y + h);
        let (x0, y0, x1, y1) = (x0.round(), y0.round(), x1.round(), y1.round());
        self.ink.rect(x0, y0, x1 - x0, y1 - y0, c);
    }

    /// Band of the position `nx` (0..1) across the screen (KPlayer's
    /// `(int)(nx * 31)`).
    fn band_at(&self, nx: f32) -> f32 {
        self.b[((nx * 31.) as usize).min(BANDS - 1)]
    }
}

/// The mock-up's bar colours (`.spec i`): #0A84FF, #5E5CE6 at 55 %, #FF375F.
const BAR_LOW: Color = Color::RGB(0x0A, 0x84, 0xFF);
const BAR_MID: Color = Color::RGB(0x5E, 0x5C, 0xE6);
const BAR_TOP: Color = Color::RGB(0xFF, 0x37, 0x5F);

fn mix(a: Color, b: Color, t: f32) -> Color {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color::RGBA(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
}

/// The bar gradient at `u` (0 bottom, 1 top).
fn bar_color(u: f32) -> Color {
    if u <= 0.55 {
        mix(BAR_LOW, BAR_MID, u / 0.55)
    } else {
        mix(BAR_MID, BAR_TOP, (u - 0.55) / 0.45)
    }
}

/// The bands of bar `i` of [`BARS`]: 32 bands in 28 groups.
pub fn bar_bands(i: usize) -> std::ops::Range<usize> {
    let from = (i * BANDS + BARS / 2) / BARS;
    let to = ((i + 1) * BANDS + BARS / 2) / BARS;
    from..to.max(from + 1).min(BANDS)
}

/// One bar as `.spec i`: `x`..`x + w`, from `bottom` up `h`, top corners
/// `rt`, bottom ones `rb`, shaded over its own height.
fn bar(ink: &mut Ink, x: f32, w: f32, bottom: f32, h: f32, (rt, rb): (f32, f32)) {
    if h <= 0.5 || w <= 0. {
        return;
    }
    let scale = (h / (rt + rb)).min(1.);
    let (rt, rb) = (rt * scale, rb * scale);
    let top = bottom - h;
    let at = |y: f32| bar_color((bottom - y) / h);
    // The straight middle, split at the 55 % stop.
    let (y0, y1) = (top + rt, bottom - rb);
    let knee = bottom - 0.55 * h;
    if knee > y0 && knee < y1 {
        ink.shade(x, y0, w, knee - y0, at(y0), at(knee));
        ink.shade(x, knee, w, y1 - knee, at(knee), at(y1));
    } else {
        ink.shade(x, y0, w, y1 - y0, at(y0), at(y1));
    }
    // The round ends: fans from the middle of their straight edge.
    for (r, edge, dir) in [(rt, y0, -1f32), (rb, y1, 1f32)] {
        if r <= 0.2 {
            continue;
        }
        const ARC: usize = 4;
        let centre = (x + w / 2., edge);
        let b = ink.base();
        ink.vertices.push(vertex(centre, at(edge)));
        let mut outline = [(0f32, 0f32); 2 * (ARC + 1)];
        for k in 0..=ARC {
            let a = k as f32 / ARC as f32 * PI / 2.;
            // Left corner from the side to the end, then the right one.
            outline[k] = (x + r - r * a.cos(), edge + dir * r * a.sin());
            outline[2 * ARC + 1 - k] = (x + w - r + r * a.cos(), edge + dir * r * a.sin());
        }
        for p in outline {
            ink.vertices.push(vertex(p, at(p.1)));
        }
        for k in 0..outline.len() as i32 - 1 {
            ink.indices.extend([b, b + 1 + k, b + 2 + k]);
        }
    }
}

/// Style 1, Barras e Ondas: the mock-up's bars with KPlayer's ribbons,
/// sparks and floating peak caps.
fn bars_waves(d: Draw, area: Rect) {
    let Draw {
        ink, b, p, l, t, ..
    } = d;
    let (ax, ay) = (area.x() as f32, area.y() as f32);
    let (aw, ah) = (area.width() as f32, area.height() as f32);
    // Mock-up px (600 wide at 640x480).
    let u = aw / 600.;
    let hue0 = (t * 24.).rem_euclid(360.);
    // Behind the bars: KPlayer's ribbons and sparks (its beat aura is
    // left out: over the cover's wash it read as a stain).
    let kh = ah / 308.;
    let steps = 64;
    let mut prev = None;
    for s in 0..=steps {
        let nx = s as f32 / steps as f32;
        let bi = ((nx * 31.) as usize).min(BANDS - 1);
        let env = (nx * PI).sin();
        let amp1 = (24. + l.bass * 76. + b[bi] * 38.) * kh * 0.6;
        let amp2 = (16. + l.mid * 64. + b[31 - bi] * 32.) * kh * 0.6;
        let x = ax + nx * aw;
        let y1 = ay + ah * 0.42 + (nx * 14.5 + t * 4.4).sin() * amp1 * env;
        let y2 = ay + ah * 0.50 + (nx * 19. - t * 5.2).cos() * amp2 * env;
        if let Some((px, py1, py2)) = prev {
            let w = (2. * u).max(1.5);
            ink.line(
                (px, py1),
                (x, y1),
                w,
                hsv(hue0 + 145. + nx * 95., 0.95, 1., 120.),
            );
            ink.line(
                (px, py2),
                (x, y2),
                w,
                hsv(hue0 + 275. + nx * 80., 0.9, 1., 90.),
            );
        }
        prev = Some((x, y1, y2));
    }
    let bottom = ay + ah;
    for i in 0..24 {
        let fi = i as f32;
        let cycle = (t * (0.55 + (i % 5) as f32 * 0.14) + fi * 0.37).rem_euclid(1.);
        let sx = ax + (fi * 83. + (t + fi).sin() * 22.).rem_euclid(600.) * u;
        let sy = bottom - cycle * (170. + l.bass * 130.) * kh;
        let a = (1. - cycle) * (130. + l.mid * 110.);
        ink.disc((sx, sy), 2. * u, hsv(hue0 + fi * 14., 0.9, 1., a));
    }
    spectrum_bars(ink, b, p, area, true);
}

/// The mock-up's bars (`.spec`: 4 px side padding is the caller's; gap 5)
/// in `area`, with KPlayer's floating peak caps when `caps`.
fn spectrum_bars(ink: &mut Ink, b: &[f32; BANDS], p: &[f32; BANDS], area: Rect, caps: bool) {
    let (ax, ay) = (area.x() as f32, area.y() as f32);
    let (aw, ah) = (area.width() as f32, area.height() as f32);
    // Mock-up px (600 wide at 640x480).
    let u = aw / 600.;
    let bottom = ay + ah;
    let gap = 5. * u;
    let bw = (aw - gap * (BARS as f32 - 1.)) / BARS as f32;
    let (rt, rb) = (4. * u, 2. * u);
    let cap = (3. * u).max(2.);
    for i in 0..BARS {
        let range = bar_bands(i);
        let v = b[range.clone()].iter().fold(0f32, |a, x| a.max(*x));
        let x = ax + i as f32 * (bw + gap);
        bar(ink, x, bw, bottom, v.clamp(0., 1.) * ah, (rt, rb));
        // KPlayer's floating cap, while the peak stays above the bar.
        let peak = p[range].iter().fold(0f32, |a, x| a.max(*x));
        if caps && peak > v + 0.02 {
            let y = bottom - peak.min(1.) * ah - cap - 2. * u;
            ink.rect(x, y.max(ay), bw, cap, rgba(255, 255, 255, 225.));
        }
    }
}

/// 2. Alquimia: counter-rotating kaleidoscope and an inner mandala star.
fn alchemy(mut d: Draw) {
    let (cx, cy) = (320., 240.);
    let (t, l) = (d.t, d.l);
    let hue0 = (t * 28.).rem_euclid(360.);
    d.glow_circle(cx, cy, 46. + l.bass * 62., hsv(hue0, 0.9, 1., 118.), 16.);
    for i in 0..12 {
        let a = -t * 1.15 + i as f32 * (TAU / 12.);
        let r_in = 22. + l.bass * 24.;
        let r_out = 72. + d.b[(i * 2) % 32] * 92.;
        let p0 = (cx + a.cos() * r_in, cy + a.sin() * r_in);
        let p1 = (cx + (a + 0.14).cos() * r_out, cy + (a + 0.14).sin() * r_out);
        d.thick(p0, p1, hsv(hue0 + 180. + i as f32 * 24., 0.95, 1., 175.));
    }
    for layer in 0..4 {
        let lf = layer as f32;
        let dir = if layer % 2 == 0 { 1. } else { -1. };
        let petals = (6 + layer * 2) as f32;
        let base_r = 56. + lf * 46. + l.bass * (34. + lf * 11.);
        let rot = t * (0.58 + lf * 0.24) * dir;
        let col = hsv(hue0 + lf * 68., 0.92, 1., 220. - lf * 30.);
        let steps = 48;
        let mut prev = (0., 0.);
        for s in 0..=steps {
            let ang = s as f32 / steps as f32 * TAU;
            let bi = (s * 32 / steps) % 32;
            let wave = (ang * petals + t * 2.8 * dir).sin() * (18. + l.mid * 38. + d.b[bi] * 26.);
            let r = base_r + wave;
            let pt = (
                cx + (ang + rot).cos() * r * 1.18,
                cy + (ang + rot).sin() * r * 0.86,
            );
            if s > 0 {
                d.thick(prev, pt, col);
            }
            prev = pt;
        }
    }
    for i in 0..20 {
        let fi = i as f32;
        let a = t * (1.25 + (i % 3) as f32 * 0.35) + fi * 0.314;
        let rad = 70. + d.b[i] * 145. + (t * 2.2 + fi).sin() * 26.;
        let (ox, oy) = (cx + a.cos() * rad * 1.18, cy + a.sin() * rad * 0.84);
        let oc = hsv(hue0 + fi * 18., 0.95, 1., 145. + l.high * 110.);
        d.glow_circle(ox, oy, 3., oc, 3.);
        d.fill_circle(ox, oy, 3., oc);
    }
}

/// 3. Bateria / Pulso: sunburst, beat shock waves, orbiting comets.
fn pulse(mut d: Draw) {
    let (cx, cy) = (320., 240.);
    let (t, l) = (d.t, d.l);
    let hue0 = (t * 20.).rem_euclid(360.);
    for k in 0..5 {
        let phase = (t * 0.65 + k as f32 * 0.2).rem_euclid(1.);
        let r = 34. + phase * 240. + l.bass * 22.;
        let a = (1. - phase) * (1. - phase) * (135. + l.bass * 115.);
        if a > 4. {
            d.ring(cx, cy, r, r - 3., hsv(hue0 + k as f32 * 48., 0.92, 1., a));
        }
    }
    for i in 0..BANDS {
        let ang = i as f32 / 32. * TAU + t * 0.42;
        let inner = 46. + l.bass * 26.;
        let outer = inner + 22. + d.b[i] * 150.;
        let p0 = (cx + ang.cos() * inner, cy + ang.sin() * inner);
        let p1 = (cx + ang.cos() * outer, cy + ang.sin() * outer);
        d.thick(p0, p1, hsv(hue0 + i as f32 * 11.25, 0.95, 1., 232.));
        d.fill_circle(p1.0, p1.1, 3. + d.b[i] * 3., rgba(255, 255, 255, 215.));
        // The peak a little further out.
        let reach = inner + 22. + d.p[i] * 150.;
        if d.p[i] > d.b[i] + 0.02 {
            let pp = (cx + ang.cos() * reach, cy + ang.sin() * reach);
            d.fill_circle(pp.0, pp.1, 1.5, rgba(255, 255, 255, 150.));
        }
    }
    for c in 0..3 {
        let cf = c as f32;
        let a = -t * (1.6 + cf * 0.4) + cf * 2.094;
        let rad = 118. + cf * 32. + l.mid * 28.;
        for tail in 0..6 {
            let ta = a + tail as f32 * 0.085;
            let (tx, ty) = (cx + ta.cos() * rad * 1.15, cy + ta.sin() * rad * 0.85);
            let r = (5 - tail / 2) as f32;
            d.fill_circle(
                tx,
                ty,
                r,
                hsv(hue0 + cf * 110., 0.9, 1., 210. - tail as f32 * 32.),
            );
        }
    }
    let core = 34. + l.bass * 26.;
    d.glow_circle(cx, cy, core, hsv(hue0 + 180., 0.9, 1., 195.), 14.);
    d.fill_circle(cx, cy, core, rgba(14, 20, 32, 240.));
    d.ring(
        cx,
        cy,
        core,
        core - 4.,
        hsv(hue0 + 140., 0.9, 1., 185. + l.high * 70.),
    );
    d.fill_circle(cx, cy, 10. + l.mid * 12., hsv(hue0 + 40., 0.8, 1., 240.));
}

/// 4. Plenitude: aurora curtains in layers over shimmering stars.
fn plenitude(mut d: Draw) {
    let (t, l, v) = (d.t, d.l, d.v);
    let hue0 = (135. + t * 18.).rem_euclid(360.);
    let (w, h) = (v.width(), v.bottom - v.top);
    for i in 0..36 {
        let sx = v.left + ((i * 97 + 19) % 640) as f32 / 640. * w;
        let sy = v.top + ((i * 53 + 11) % 400) as f32 / 400. * (h - 80.);
        let tw = 0.45 + 0.55 * (t * (2.2 + (i % 4) as f32) + i as f32 * 1.9).sin();
        let r = if i % 5 == 0 { 2. } else { 1. };
        d.fill_circle(sx, sy, r, rgba(220, 240, 255, 60. + tw * 155.));
    }
    let bottom = v.bottom;
    for r in 0..6 {
        let rf = r as f32;
        let base_y = v.top + (112. + rf * 48.) / 480. * h;
        let col = hsv(hue0 + rf * 34., 0.88, 0.96, 140. + rf * 14.);
        let fill = hsv(hue0 + rf * 34., 0.85, 0.8, 30.);
        let steps = 64;
        let dx = w / steps as f32;
        let mut prev = (v.left, base_y);
        for s in 0..=steps {
            let nx = s as f32 / steps as f32;
            let x = v.left + s as f32 * dx;
            let amp = 24. + l.bass * 44. + d.band_at(nx) * 50. + l.mid * 20.;
            let y = base_y
                + (nx * (6. + rf * 1.4) + t * (1.25 + rf * 0.25)).sin() * amp
                + (nx * 11. - t * (1.8 + rf * 0.2)).cos() * (12. + l.mid * 22.);
            let y = y.clamp(v.top + 24., bottom - 24.);
            if s < steps {
                d.rect(x, y, dx, bottom - y, fill);
            }
            if s > 0 {
                d.thick(prev, (x, y), col);
            }
            prev = (x, y);
        }
    }
}

/// 5. Ambience / Cosmos: warp star field, glows and a horizon wave.
fn cosmos(mut d: Draw) {
    let (cx, cy) = (320., 240.);
    let (t, l, v) = (d.t, d.l, d.v);
    let hue0 = (t * 22.).rem_euclid(360.);
    d.glow_circle(cx, cy, 84. + l.bass * 75., hsv(hue0, 0.82, 0.95, 52.), 20.);
    d.glow_circle(
        cx - 120.,
        cy + 50.,
        56. + l.mid * 48.,
        hsv(hue0 + 130., 0.8, 0.9, 40.),
        14.,
    );
    d.glow_circle(
        cx + 135.,
        cy - 45.,
        52. + l.high * 45.,
        hsv(hue0 + 230., 0.8, 0.9, 40.),
        14.,
    );
    for i in 0..64 {
        let fi = i as f32;
        let ang = fi * 2.39996 + t * 0.09;
        let speed = 0.26 + (i % 7) as f32 * 0.06 + l.bass * 0.32;
        let z = (fi * 0.137 + t * speed).rem_euclid(1.);
        let pz = (z - 0.055).max(0.02);
        let (r, pr) = (z * z * 340., pz * pz * 340.);
        let s = (cx + ang.cos() * r * 1.15, cy + ang.sin() * r * 0.86);
        let p = (cx + ang.cos() * pr * 1.15, cy + ang.sin() * pr * 0.86);
        let sc = hsv(hue0 + fi * 9., 0.65, 1., z * (185. + l.high * 70.));
        d.thin(p, s, sc);
        d.fill_circle(s.0, s.1, if z > 0.68 { 3. } else { 2. }, sc);
    }
    let y0 = 240. + (322. - 240.) * (v.bottom - 240.) / 240.;
    let steps = 80;
    let mut prev = (v.left, y0);
    for s in 0..=steps {
        let nx = s as f32 / steps as f32;
        let x = v.left + nx * v.width();
        let y = y0 + (nx * 12. + t * 2.8).sin() * (18. + d.band_at(nx) * 56. + l.mid * 22.);
        if s > 0 {
            d.thick(prev, (x, y), hsv(hue0 + 90. + nx * 120., 0.88, 1., 185.));
        }
        prev = (x, y);
    }
}

/// 6. Túnel Neon: a hyperspace tunnel of octagons and laser rays.
fn tunnel(mut d: Draw) {
    let (t, l) = (d.t, d.l);
    let cx = 320. + (t * 0.9).sin() * 38.;
    let cy = 240. + (t * 0.7).cos() * 24.;
    let hue0 = (t * 32.).rem_euclid(360.);
    for r in 0..16 {
        let ang = r as f32 / 16. * TAU + t * 0.35;
        let end = (cx + ang.cos() * 420., cy + ang.sin() * 320.);
        d.thin(
            (cx, cy),
            end,
            hsv(hue0 + r as f32 * 22., 0.9, 0.9, 42. + l.high * 55.),
        );
    }
    const RINGS: usize = 12;
    const SIDES: usize = 8;
    for k in 0..RINGS {
        let depth = (k as f32 / RINGS as f32 + t * (0.42 + l.bass * 0.35)).rem_euclid(1.);
        let scale = depth * depth * (340. + l.bass * 48.);
        if scale < 8. {
            continue;
        }
        let rot = t * 0.6 + depth * 1.8 * (t * 0.5).sin();
        let rc = hsv(hue0 + depth * 180., 0.95, 1., (depth * 265.).min(255.));
        let ox = cx + (depth * 3.2 + t).sin() * (1. - depth) * 30.;
        let oy = cy + (depth * 2.6 - t).cos() * (1. - depth) * 20.;
        let mut prev = (0., 0.);
        for s in 0..=SIDES {
            let ang = rot + s as f32 / SIDES as f32 * TAU;
            let wobble = 1. + d.b[(k * 2 + s) % 32] * 0.14;
            let pt = (
                ox + ang.cos() * scale * 1.18 * wobble,
                oy + ang.sin() * scale * 0.86 * wobble,
            );
            if s > 0 {
                d.thick(prev, pt, rc);
            }
            prev = pt;
        }
    }
    d.glow_circle(
        cx,
        cy,
        18. + l.mid * 24.,
        hsv(hue0 + 160., 0.85, 1., 165.),
        10.,
    );
}

/// 7. Chuva Matrix: columns of luminous digital rain.
fn matrix(mut d: Draw) {
    let (t, l, v) = (d.t, d.l, d.v);
    let hue0 = (130. + (t * 0.25).sin() * 35.).rem_euclid(360.);
    const COLS: usize = 32;
    let col_w = v.width() / COLS as f32;
    let h = v.bottom - v.top;
    for c in 0..COLS {
        let band = d.b[c];
        let speed = 0.28 + ((c * 37) % 11) as f32 * 0.045 + band * 0.28;
        let head = v.top + (t * speed + ((c * 73) % 100) as f32 * 0.01).rem_euclid(1.35) * h - 60.;
        let tail = 8 + (c % 6) * 2 + (band * 10.) as usize;
        let x = v.left + c as f32 * col_w + 4.;
        for step in 0..tail {
            let gy = head - step as f32 * 14.;
            if gy < v.top - 12. || gy > v.bottom {
                continue;
            }
            let fade = 1. - step as f32 / tail as f32;
            let a = fade * fade * (185. + l.mid * 70.);
            if step == 0 {
                d.glow_circle(x + 5., gy + 5., 5., hsv(hue0, 0.6, 1., 165.), 3.);
                d.rect(x, gy, 11., 10., rgba(235, 255, 240, 245.));
            } else {
                let glyph = (c * 13 + step * 7 + (t * 8.) as usize) & 7;
                let gw = if glyph & 1 != 0 { 10. } else { 7. };
                let gx = x + if glyph & 2 != 0 { 2. } else { 0. };
                d.rect(gx, gy, gw, 9., hsv(hue0 + step as f32 * 3., 0.92, 0.92, a));
                if glyph == 0 && step < 4 {
                    d.rect(gx + 2., gy + 3., gw - 4., 3., rgba(4, 14, 10, a));
                }
            }
        }
    }
    let horizon = 28. + l.bass * 52. + l.high * 18.;
    let c = hsv(hue0, 0.9, 0.8, 34.);
    d.rect(v.left, v.bottom - horizon, v.width(), horizon, c);
}

/// 8. Chama / Fogo: plasma flame curtains and rising embers.
fn flame(mut d: Draw) {
    let (t, l, v) = (d.t, d.l, d.v);
    let h = v.bottom - v.top;
    let steps = 80;
    let dx = v.width() / steps as f32;
    for layer in 0..5 {
        let lf = layer as f32;
        let col = hsv(4. + lf * 11., 0.98, 0.92 + lf * 0.02, 72. + lf * 30.);
        let base_h = 185. - lf * 28.;
        for s in 0..steps {
            let nx = s as f32 / steps as f32;
            let x = v.left + s as f32 * dx;
            let flicker = (nx * (11. + lf * 3.) + t * (4.2 + lf * 1.1)).sin()
                + 0.6 * (nx * 23. - t * (6.5 + lf * 1.4)).cos();
            let fh = base_h * (0.45 + d.band_at(nx) * 0.95 + l.bass * 0.45)
                + flicker * (18. + l.mid * 22.);
            let fh = fh.clamp(14., h - 24.);
            d.rect(x, v.bottom - fh, dx, fh, col);
        }
    }
    for i in 0..36 {
        let fi = i as f32;
        let speed = 0.24 + (i % 6) as f32 * 0.07 + l.bass * 0.2;
        let p = (t * speed + fi * 0.29).rem_euclid(1.);
        let ex =
            v.left + (fi * 67. + (t * 2.5 + fi).sin() * 34.).rem_euclid(640.) / 640. * v.width();
        let ey = v.bottom - p * (h + 20.);
        let ec = hsv(
            28. + (i % 5) as f32 * 8.,
            0.95,
            1.,
            (1. - p) * (180. + l.high * 75.),
        );
        d.glow_circle(ex, ey, 3., ec, 3.);
        d.fill_circle(ex, ey, if i % 3 == 0 { 3. } else { 2. }, ec);
    }
}

/// 9. Prisma 3D: a rotating wireframe cube in holographic rings.
fn prism(mut d: Draw) {
    let (cx, cy) = (320., 240.);
    let (t, l) = (d.t, d.l);
    let hue0 = (t * 26. + 190.).rem_euclid(360.);
    for r in 0..3 {
        let rf = r as f32;
        let tilt = 0.35 + rf * 0.25;
        let rad = 115. + rf * 36. + l.bass * 34.;
        let rot = t * (0.65 + rf * 0.3) * if r % 2 == 0 { 1. } else { -1. };
        let rc = hsv(hue0 + rf * 75., 0.92, 1., 130.);
        let (cr, sr) = (rot.cos(), rot.sin());
        let mut prev = (0., 0.);
        for s in 0..=36 {
            let a = s as f32 / 36. * TAU;
            let (x3, y3) = (a.cos() * rad, a.sin() * rad * tilt);
            let pt = (cx + x3 * cr - y3 * sr, cy + x3 * sr + y3 * cr);
            if s > 0 {
                d.thick(prev, pt, rc);
            }
            prev = pt;
        }
    }
    const VERTS: [[f32; 3]; 8] = [
        [-1., -1., -1.],
        [1., -1., -1.],
        [1., 1., -1.],
        [-1., 1., -1.],
        [-1., -1., 1.],
        [1., -1., 1.],
        [1., 1., 1.],
        [-1., 1., 1.],
    ];
    const EDGES: [[usize; 2]; 12] = [
        [0, 1],
        [1, 2],
        [2, 3],
        [3, 0],
        [4, 5],
        [5, 6],
        [6, 7],
        [7, 4],
        [0, 4],
        [1, 5],
        [2, 6],
        [3, 7],
    ];
    let (ca, sa) = ((t * 0.95).cos(), (t * 0.95).sin());
    let (cb, sb) = ((t * 1.25).cos(), (t * 1.25).sin());
    let (cc, sc) = ((t * 0.55).cos(), (t * 0.55).sin());
    let scale = 78. + l.bass * 44. + l.mid * 18.;
    let mut pts = [(0f32, 0f32); 8];
    for (pt, [x, y, z]) in pts.iter_mut().zip(VERTS) {
        let (y1, z1) = (y * ca - z * sa, y * sa + z * ca);
        let (x2, z2) = (x * cb + z1 * sb, -x * sb + z1 * cb);
        let (x3, y3) = (x2 * cc - y1 * sc, x2 * sc + y1 * cc);
        let persp = 3.6 / (3.6 - z2 * 0.85);
        *pt = (cx + x3 * scale * persp, cy + y3 * scale * persp);
    }
    for (e, [a, b]) in EDGES.iter().enumerate() {
        d.thick(pts[*a], pts[*b], hsv(hue0 + e as f32 * 28., 0.95, 1., 240.));
    }
    for (i, (x, y)) in pts.iter().enumerate() {
        d.glow_circle(*x, *y, 4., hsv(hue0 + i as f32 * 42., 0.7, 1., 255.), 4.);
        d.fill_circle(*x, *y, 4., rgba(255, 255, 255, 245.));
    }
    let ir = 18. + l.high * 28. + l.bass * 22.;
    d.glow_circle(cx, cy, ir, hsv(hue0 + 180., 0.95, 1., 155.), 8.);
}

/// 10. Galáxia Espiral: a four-arm logarithmic spiral of star clusters.
fn galaxy(mut d: Draw) {
    let (cx, cy) = (320., 240.);
    let (t, l) = (d.t, d.l);
    let hue0 = (t * 16. + 220.).rem_euclid(360.);
    d.glow_circle(
        cx,
        cy,
        42. + l.bass * 48.,
        hsv(hue0 + 35., 0.75, 1., 135.),
        18.,
    );
    const ARMS: usize = 4;
    const STARS: usize = 28;
    for arm in 0..ARMS {
        let off = arm as f32 * (TAU / ARMS as f32);
        for s in 1..=STARS {
            let u = s as f32 / STARS as f32;
            let bi = (s + arm * 5) % 32;
            let ang = off + u * 4.4 - t * (0.65 + (1. - u) * 0.55);
            let rad = u * (245. + l.bass * 42.) + d.b[bi] * 24.;
            let scatter = ((s * 17 + arm * 31) as f32).sin() * (10. + u * 22.);
            let x = cx + ang.cos() * (rad + scatter) * 1.18;
            let y = cy + ang.sin() * (rad + scatter) * 0.78;
            let a = ((1.15 - u * 0.65) * (175. + l.high * 80.)).min(255.);
            let c = hsv(hue0 + u * 130. + arm as f32 * 24., 0.85, 1., a);
            let r = if s % 5 == 0 {
                4.
            } else if u < 0.4 {
                3.
            } else {
                2.
            };
            if r >= 3. {
                d.glow_circle(x, y, r, c, 3.);
            }
            d.fill_circle(x, y, r, c);
        }
    }
    let core = 12. + l.mid * 10. + l.bass * 10.;
    d.fill_circle(cx, cy, core, rgba(255, 250, 240, 235.));
}
