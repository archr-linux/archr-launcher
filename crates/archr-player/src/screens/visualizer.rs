//! The visualizer (`media.js`, S08e): what plays, drawn by one of the eleven
//! styles from the real spectrum of what the speakers play, over the
//! cover's wash, with the song and the style below. L1/R1 change the
//! style, X shows the lyrics, Y the clock and the date, START pauses, B
//! leaves (`controls.js` `viz`).
//!
//! The capture ([`Capture`]) starts when the screen opens and stops when
//! it goes (it is the screen's own); without a sound server the screen
//! falls back to KPlayer's synthetic spectrum (F051). It draws at most
//! [`FPS`] frames a second, only while it is on screen; the FFT runs on
//! the capture thread, a frame only copies the latest bands.
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style, white};
use crate::layout::Metrics;
use crate::library::lrc::{current_line, find_lyrics, Lyrics};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::music::{draw_wash, Wash};
use crate::screens::queue::item_title;
use crate::screens::ui::{self, Icon};
use crate::screens::{self, icons, Open};
use crate::viz::{self, Capture, Style, Synthetic, BANDS};
use archr_player_proto::Command;
use archr_ui::kit::{Align, Face, Rgba, Style as TextStyle};
use sdl2::rect::Rect;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Frames a second while the visualizer is on screen.
pub const FPS: u32 = 30;
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / FPS as u64);

const HINTS: &[(Hint, &str)] = &[
    (Hint::L1R1, "player.hint.visualizer"),
    (Hint::X, "player.hint.lyrics"),
    (Hint::Y, "player.hint.clock"),
    (Hint::B, "player.hint.exit"),
];

/// Where the bands come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// The default sink's monitor.
    Live,
    /// KPlayer's generator: no sound server, or the capture ended.
    Synthetic,
    /// Fixed bands (the mock-up's, for captures).
    Frozen,
}

/// A card over the visualizer: the glass's border and light over a dark
/// fill, so its text reads over any style (KPlayer's cards are ~75 %
/// opaque too).
fn dark_card(f: &mut Frame, cx: &Cx, rect: Rect, radius: f32) -> Result<(), String> {
    let (_, border, light) = glass(cx);
    let fill = Rgba {
        a: 0xC0,
        ..cx.theme.background
    };
    f.panel(rect, radius, (fill, border, light))
}

/// `reference` px of text at this scale, rounded up (build.js: never
/// below the mock-up's size).
fn tpx(m: &Metrics, reference: f32) -> u16 {
    ((reference * m.scale - 0.01).ceil() as u16).max(1)
}

#[derive(Default)]
struct Texts {
    title: String,
    artist: String,
    /// "1/11 · Barras e Ondas".
    badge: String,
    /// The clock overlay, made once a second.
    second: u64,
    time: String,
    seconds: String,
    date: String,
}

/// The stage (the mock-up's `.spec`) and the song's row (`.vzi`).
struct Layout {
    stage: Rect,
    row: Rect,
}

fn layout(m: &Metrics) -> Layout {
    let row_h = m.px(52.);
    let row_bottom = m.h as i32 - m.foot_h - m.px(6.);
    let row_top = row_bottom - row_h;
    let stage_bottom = row_top - m.px(14.);
    let x = m.pad + m.px(4.);
    Layout {
        stage: Rect::new(
            x,
            m.top_h,
            (m.w as i32 - 2 * x).max(1) as u32,
            (stage_bottom - m.top_h).max(1) as u32,
        ),
        row: Rect::new(
            m.pad,
            row_top,
            (m.w as i32 - 2 * m.pad).max(1) as u32,
            row_h as u32,
        ),
    }
}

/// The spectrum both the visualizer (S08e) and the screensaver (S17)
/// draw from: the default sink's monitor, KPlayer's generator, or the
/// mock-up's bands standing still. Each screen owns its own, so the
/// capture stops when the screen goes.
pub struct Stage {
    source: Source,
    capture: Option<Capture>,
    synthetic: Synthetic,
    bands: [f32; BANDS],
    peaks: [f32; BANDS],
    opened: Instant,
}

impl Stage {
    /// Fed by `capture`; KPlayer's generator without one.
    pub fn new(capture: Option<Capture>) -> Self {
        Stage {
            source: if capture.is_some() {
                Source::Live
            } else {
                Source::Synthetic
            },
            capture,
            synthetic: Synthetic::new(""),
            bands: [0.; BANDS],
            peaks: [0.; BANDS],
            opened: Instant::now(),
        }
    }

    /// The mock-up's `bands`, standing still (captures).
    pub fn frozen(bands: [f32; BANDS]) -> Self {
        Stage {
            source: Source::Frozen,
            bands,
            peaks: bands,
            ..Self::new(None)
        }
    }

    pub fn source(&self) -> Source {
        self.source
    }

    pub fn bands(&self) -> &[f32; BANDS] {
        &self.bands
    }

    pub fn peaks(&self) -> &[f32; BANDS] {
        &self.peaks
    }

    /// When it was made: the styles' clock starts there.
    pub fn opened(&self) -> Instant {
        self.opened
    }

    /// Seconds since it was made at `now` (0 while frozen: the mock-up's
    /// picture).
    pub fn t(&self, now: Instant) -> f32 {
        if self.source == Source::Frozen {
            0.
        } else {
            now.saturating_duration_since(self.opened).as_secs_f32()
        }
    }

    /// The generator's tempo follows the title (F051).
    pub fn retitle(&mut self, title: &str) {
        self.synthetic.retitle(title);
    }

    /// The spectrum at `t` seconds after opening: the capture's latest,
    /// or a step of the generator (at 14 % while nothing plays).
    pub fn advance(&mut self, cx: &Cx, t: f32) {
        match self.source {
            Source::Frozen => {}
            Source::Live => match &self.capture {
                Some(c) if c.watch().running() => {
                    let r = c.reading();
                    self.bands = r.bands;
                    self.peaks = r.peaks;
                }
                _ => {
                    log::warn!("Archer Player: visualizer capture ended, synthetic spectrum");
                    self.capture = None;
                    self.source = Source::Synthetic;
                    self.advance(cx, t);
                }
            },
            Source::Synthetic => {
                let live = cx
                    .now_playing
                    .as_ref()
                    .is_some_and(|s| s.playing && s.item.is_some());
                self.synthetic.update(t, live);
                self.bands = *self.synthetic.bands();
                self.peaks = *self.synthetic.peaks();
            }
        }
    }

    /// Draws `style` on `area` at `t`.
    pub fn draw(&self, style: Style, f: &mut Frame, area: Rect, t: f32) -> Result<(), String> {
        viz::draw(style, f, area, &self.bands, &self.peaks, t)
    }
}

pub struct Visualizer {
    style: Style,
    lyrics_on: bool,
    clock_on: bool,
    stage: Stage,
    next: Instant,
    dirty: bool,
    track: Option<PathBuf>,
    /// The cover asked for: the track (kept, so asking allocates nothing).
    asked: Vec<PathBuf>,
    lyrics: Option<Lyrics>,
    looked: bool,
    texts: Texts,
    wash: Wash,
}

impl Visualizer {
    /// S08e with the default sink's monitor, or the mock-up's bands when
    /// a capture of the mock-ups asks for them.
    pub fn new(cx: &mut Cx) -> Self {
        if let Some(Open::Bands(bands)) = &cx.pending {
            let bands = **bands;
            cx.pending = None;
            let mut v = Self::with_source(cx, None);
            v.stage = Stage::frozen(bands);
            // The mock-up's style: "4/10 · Espectro".
            v.style = Style::Spectrum;
            v.make_badge(cx);
            return v;
        }
        Self::with_source(cx, Capture::start())
    }

    /// S08e fed by `capture`; KPlayer's generator without one.
    pub fn with_source(cx: &mut Cx, capture: Option<Capture>) -> Self {
        let now = Instant::now();
        let mut v = Visualizer {
            style: Style::Bars,
            lyrics_on: false,
            clock_on: false,
            stage: Stage::new(capture),
            next: now,
            dirty: true,
            track: None,
            asked: Vec::with_capacity(1),
            lyrics: None,
            looked: false,
            texts: Texts::default(),
            wash: Wash::default(),
        };
        v.make_badge(cx);
        v.observe(cx);
        v
    }

    /// The style's badge ("4/11 · Espectro").
    pub fn badge(&self) -> &str {
        &self.texts.badge
    }

    pub fn style(&self) -> Style {
        self.style
    }

    pub fn lyrics_shown(&self) -> bool {
        self.lyrics_on
    }

    pub fn clock_shown(&self) -> bool {
        self.clock_on
    }

    pub fn source(&self) -> Source {
        self.stage.source()
    }

    pub fn bands(&self) -> &[f32; BANDS] {
        self.stage.bands()
    }

    pub fn peaks(&self) -> &[f32; BANDS] {
        self.stage.peaks()
    }

    /// The spectrum at `t` seconds after opening ([`Stage::advance`]).
    pub fn advance(&mut self, cx: &Cx, t: f32) {
        self.stage.advance(cx, t);
    }

    fn make_badge(&mut self, cx: &Cx) {
        self.texts.badge = format!(
            "{}/{} · {}",
            self.style.number(),
            Style::ALL.len(),
            cx.t(self.style.key())
        );
    }

    /// A new song: its texts, the generator's tempo, its lyrics.
    fn observe(&mut self, cx: &Cx) {
        let item = cx.now_playing.as_ref().and_then(|s| s.item.as_ref());
        let path = item.map(|i| Path::new(&i.path));
        if path == self.track.as_deref() {
            return;
        }
        self.track = path.map(Path::to_path_buf);
        self.asked.clear();
        self.asked.extend(self.track.clone());
        self.texts.title = item.map(item_title).unwrap_or_default();
        self.texts.artist = item
            .and_then(|i| i.artist.clone())
            .unwrap_or_else(|| cx.t("player.artist.unknown"));
        self.stage.retitle(&self.texts.title);
        self.lyrics = None;
        self.looked = false;
        if self.lyrics_on {
            self.look_for_lyrics();
        }
        self.dirty = true;
    }

    fn look_for_lyrics(&mut self) {
        if !self.looked {
            self.looked = true;
            self.lyrics = self.track.as_deref().and_then(find_lyrics);
        }
    }

    /// The clock's texts, made again when the second changes.
    fn clock_texts(&mut self, cx: &Cx) {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if unix == self.texts.second && !self.texts.time.is_empty() {
            return;
        }
        self.texts.second = unix;
        let Some(tm) = archr_ui::status::local_time(unix) else {
            return;
        };
        self.texts.time = format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
        self.texts.seconds = format!(":{:02}", tm.tm_sec);
        let weekday = cx.t(&format!("player.viz.weekday_{}", tm.tm_wday.clamp(0, 6)));
        let month = cx.t(&format!("datetime.short_{}", tm.tm_mon.clamp(0, 11) + 1));
        self.texts.date = cx.i18n.format(
            "player.viz.date",
            &[
                ("weekday", &weekday),
                ("day", &tm.tm_mday.to_string()),
                ("month", &month),
            ],
        );
    }

    fn draw_row(&mut self, f: &mut Frame, cx: &Cx, row: Rect) -> Result<(), String> {
        let m = cx.m;
        let side = row.height();
        let cover = Rect::new(row.x(), row.y(), side, side);
        ui::cover(
            f,
            cx,
            self.track.as_deref(),
            side,
            cover,
            10. * m.scale,
            Icon::Svg(icons::MUSIC),
        )?;
        let mid = row.y() + row.height() as i32 / 2;
        // The badge (`.pill`) at the right.
        let st = style(Face::Semibold, tpx(&m, 14.), cx.theme.text);
        let (pad, ph) = (m.px(8.), m.px(22.));
        let pw = f.measure(&self.texts.badge, st) as i32 + 2 * pad;
        let px = row.right() - pw;
        f.fill(
            Rect::new(px, mid - ph / 2, pw as u32, ph as u32),
            ph as f32 / 2.,
            white(0x1F),
        )?;
        let lh = line_h(st.size) as i32;
        f.text(
            &self.texts.badge,
            st,
            Rect::new(px, mid - lh / 2, pw as u32, lh as u32),
            Align::Center,
        )?;
        // Title and artist between the cover and the badge.
        let x = cover.right() + m.px(12.);
        let w = (px - m.px(12.) - x).max(1) as u32;
        let size = tpx(&m, 18.);
        let title = TextStyle {
            tracking: (-0.01 * f32::from(size) * 64.).round() as i16,
            ..style(Face::Semibold, size, cx.theme.text)
        };
        let sub = style(Face::Regular, tpx(&m, 15.), cx.theme.text_secondary);
        let (th, sh) = (line_h(title.size) as i32, line_h(sub.size) as i32);
        let gap = m.px(2.);
        let top = mid - (th + gap + sh) / 2;
        f.text(
            &self.texts.title,
            title,
            Rect::new(x, top, w, th as u32),
            Align::Left,
        )?;
        f.text(
            &self.texts.artist,
            sub,
            Rect::new(x, top + th + gap, w, sh as u32),
            Align::Left,
        )
    }

    /// KPlayer's clock card (`ss_draw_clock_and_weather`): the time, its
    /// seconds and the date, drifting a little against burn-in. Its
    /// bottom.
    fn draw_clock(&mut self, f: &mut Frame, cx: &Cx, stage: Rect, t: f32) -> Result<i32, String> {
        self.clock_texts(cx);
        let m = cx.m;
        let (dx, dy) = (
            ((t * 0.17).sin() * 10. * m.scale) as i32,
            ((t * 0.13).cos() * 5. * m.scale) as i32,
        );
        let inset = m.px(8.);
        let card = Rect::new(
            stage.x() + inset + dx,
            stage.y() + inset + dy,
            (stage.width() as i32 - 2 * inset).max(1) as u32,
            m.px(96.) as u32,
        );
        dark_card(f, cx, card, m.px(16.) as f32)?;
        let big = TextStyle {
            tracking: (-0.02 * f32::from(tpx(&m, 44.)) * 64.).round() as i16,
            ..style(Face::Bold, tpx(&m, 44.), cx.theme.text)
        };
        let x = card.x() + m.px(20.);
        let tw = f.measure(&self.texts.time, big) as i32;
        let bh = line_h(big.size) as i32;
        let ty = card.y() + m.px(6.);
        f.text(
            &self.texts.time,
            big,
            Rect::new(x, ty, tw as u32 + 1, bh as u32),
            Align::Left,
        )?;
        let small = style(Face::Semibold, tpx(&m, 18.), cx.theme.highlight_bg);
        let sw = f.measure(&self.texts.seconds, small) as i32;
        let sh = line_h(small.size) as i32;
        f.text(
            &self.texts.seconds,
            small,
            Rect::new(
                x + tw + m.px(4.),
                ty + bh - sh - m.px(6.),
                sw as u32 + 1,
                sh as u32,
            ),
            Align::Left,
        )?;
        let date = style(Face::Regular, tpx(&m, 15.), cx.theme.text_secondary);
        let dh = line_h(date.size) as i32;
        let dw = (card.right() - x - m.px(20.)).max(1) as u32;
        f.text(
            &self.texts.date,
            date,
            Rect::new(x, card.bottom() - m.px(10.) - dh, dw, dh as u32),
            Align::Left,
        )?;
        Ok(card.bottom())
    }

    /// KPlayer's lyrics card (`ss_draw_lyrics_overlay`): the line before,
    /// the one playing (lit) and the next; plain lyrics, their first four.
    fn draw_lyrics(&mut self, f: &mut Frame, cx: &Cx, stage: Rect, top: i32) -> Result<(), String> {
        let Some(lyrics) = &self.lyrics else {
            return Ok(());
        };
        let m = cx.m;
        let inset = m.px(8.);
        let y = top + inset;
        let bottom = stage.bottom() - inset;
        if bottom - y < m.px(100.) || lyrics.lines.is_empty() {
            return Ok(());
        }
        let card = Rect::new(
            stage.x() + inset,
            y,
            (stage.width() as i32 - 2 * inset).max(1) as u32,
            (bottom - y) as u32,
        );
        dark_card(f, cx, card, m.px(18.) as f32)?;
        let text_x = card.x() + m.px(16.);
        let text_w = (card.width() as i32 - 2 * m.px(16.)).max(1) as u32;
        let line = |f: &mut Frame, s: &str, st: TextStyle, mid: i32| {
            let h = line_h(st.size) as i32;
            f.text(
                s,
                st,
                Rect::new(text_x, mid - h / 2, text_w, h as u32),
                Align::Center,
            )
        };
        let dim = Rgba {
            a: 0xD2,
            ..cx.theme.text_secondary
        };
        let near = style(Face::Regular, tpx(&m, 15.), dim);
        let mid = card.y() + card.height() as i32 / 2;
        if lyrics.timed() {
            let pos = cx.now_playing.as_ref().map_or(0., |s| s.pos);
            match current_line(lyrics, (pos.max(0.) * 1000.) as u32) {
                None => {
                    let st = style(Face::Regular, tpx(&m, 18.), cx.theme.text_secondary);
                    line(f, &cx.t("player.viz.lyrics_wait"), st, mid)?;
                }
                Some(cur) => {
                    let gap = m.px(48.);
                    if cur > 0 {
                        line(f, &lyrics.lines[cur - 1].1, near, mid - gap)?;
                    }
                    let lit = Rect::new(
                        card.x() + m.px(12.),
                        mid - m.px(22.),
                        (card.width() as i32 - 2 * m.px(12.)).max(1) as u32,
                        m.px(44.) as u32,
                    );
                    f.fill(
                        lit,
                        m.px(12.) as f32,
                        Rgba {
                            a: 42,
                            ..cx.theme.highlight_bg
                        },
                    )?;
                    let now = style(Face::Semibold, tpx(&m, 21.), cx.theme.text);
                    line(f, &lyrics.lines[cur].1, now, mid)?;
                    if let Some(next) = lyrics.lines.get(cur + 1) {
                        line(f, &next.1, near, mid + gap)?;
                    }
                }
            }
        } else {
            let step = m.px(42.);
            let first = mid - step * 3 / 2;
            for (row, l) in lyrics.lines.iter().take(4).enumerate() {
                let st = if row == 1 {
                    style(Face::Semibold, tpx(&m, 19.), cx.theme.text)
                } else {
                    near
                };
                line(f, &l.1, st, first + step * row as i32)?;
            }
        }
        Ok(())
    }
}

impl Screen for Visualizer {
    fn id(&self) -> ScreenId {
        ScreenId::S08e
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::L | Button::R => {
                self.style = self.style.step(if b == Button::L { -1 } else { 1 });
                self.make_badge(cx);
                Nav::Stay
            }
            Button::X => {
                self.lyrics_on = !self.lyrics_on;
                if self.lyrics_on {
                    self.look_for_lyrics();
                }
                Nav::Stay
            }
            Button::Y => {
                self.clock_on = !self.clock_on;
                Nav::Stay
            }
            Button::Start => {
                screens::command(cx, Command::Toggle);
                Nav::Stay
            }
            Button::B => Nav::Pop,
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let now = Instant::now();
        self.observe(cx);
        let t = self.stage.t(now);
        self.stage.advance(cx, t);
        let l = layout(&cx.m);
        f.covers.request(&self.asked, l.row.height());
        draw_wash(&mut self.wash, f, cx, self.track.as_deref())?;
        self.stage.draw(self.style, f, l.stage, t)?;
        let mut top = l.stage.y();
        if self.clock_on {
            top = self.draw_clock(f, cx, l.stage, t)?;
        }
        if self.lyrics_on {
            self.draw_lyrics(f, cx, l.stage, top)?;
        }
        chrome::top_bar(f, cx, Some(&cx.t("player.crumb.playing")), "")?;
        if self.track.is_some() {
            self.draw_row(f, cx, l.row)?;
        }
        chrome::footer_with(f, cx, HINTS, false)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        self.next = now + FRAME;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty || (self.stage.source() != Source::Frozen && Instant::now() >= self.next)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn playback(&mut self, cx: &Cx) {
        self.observe(cx);
    }

    fn wake_at(&self) -> Option<Instant> {
        (self.stage.source() != Source::Frozen).then_some(self.next)
    }
}
