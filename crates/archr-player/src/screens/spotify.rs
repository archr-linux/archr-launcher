//! Spotify in the library (plan 4, Task 6): the Spotify tab while Spotify
//! is not set up (S30a) with its "Saiba mais" (S30b), and the setup
//! (`spotify.js`, s31a-s31f, s34a, s34b): what is needed and Spotify's
//! terms, the key from the phone (the LAN page of `spotify::pair`, QR and
//! PIN) or the keyboard, Soloist downloaded from Spotify's server (only
//! here, on the user's A), the key saved, done. Soloist is stopped while
//! its build and key change (`spotify_enable` off) and started at the end
//! (on). The key lives in memory only between the page and `set_key`.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::{Class, Metrics};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::icons;
use crate::screens::radio::{spin_arc, SPIN_EVERY, SPIN_FRAMES, SPIN_RING};
use crate::screens::ui::{self, Dialog, DialogFocus, Icon, Lead, Row};
use crate::screens::{self, Open};
use crate::spotify::pair::{Form, Received};
use crate::spotify::{self, Pairing, Secret, ROOT_PATH};
use archr_player_proto::{Command, SpotifyError, SpotifyState};
use archr_playerd::spotify::install::{self, InstallError};
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Align, Face, Glyph, Keyboard, Rgba, Style};
use sdl2::rect::Rect;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The four dots of s31a-s31e.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupStep {
    Requirements,
    Key,
    Download,
    Done,
}

/// What the setup screen shows (one screen, its id follows this).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupView {
    /// S31a.
    Requirements,
    /// S31f, over S31a.
    Terms,
    /// S31b.
    Key,
    /// S31c.
    Keyboard,
    /// S31d.
    Download,
    /// S31e.
    Done,
    /// S34a, over S31b.
    NoPremium,
    /// S34b, over S31b.
    BadKey,
}

impl SetupView {
    pub fn id(self) -> ScreenId {
        match self {
            SetupView::Requirements => ScreenId::S31a,
            SetupView::Terms => ScreenId::S31f,
            SetupView::Key => ScreenId::S31b,
            SetupView::Keyboard => ScreenId::S31c,
            SetupView::Download => ScreenId::S31d,
            SetupView::Done => ScreenId::S31e,
            SetupView::NoPremium => ScreenId::S34a,
            SetupView::BadKey => ScreenId::S34b,
        }
    }

    pub fn of(id: ScreenId) -> Option<Self> {
        Some(match id {
            ScreenId::S31a => SetupView::Requirements,
            ScreenId::S31f => SetupView::Terms,
            ScreenId::S31b => SetupView::Key,
            ScreenId::S31c => SetupView::Keyboard,
            ScreenId::S31d => SetupView::Download,
            ScreenId::S31e => SetupView::Done,
            ScreenId::S34a => SetupView::NoPremium,
            ScreenId::S34b => SetupView::BadKey,
            _ => return None,
        })
    }
}

/// The dot a setup screen lights.
pub fn step_of(id: ScreenId) -> Option<SetupStep> {
    Some(match SetupView::of(id)? {
        SetupView::Requirements | SetupView::Terms => SetupStep::Requirements,
        SetupView::Key | SetupView::Keyboard | SetupView::NoPremium | SetupView::BadKey => {
            SetupStep::Key
        }
        SetupView::Download => SetupStep::Download,
        SetupView::Done => SetupStep::Done,
    })
}

/// What the library's Spotify tab opens: S30a while Spotify is not set
/// up (no build or no key); once set up, the Spotify screen of the
/// daemon's state ([`crate::screens::spotify_play::spotify_screen_for`];
/// S32a before the daemon says anything) while it downloads a build
/// (S34c) or is offline (S34d); else the account's library (S33a) once
/// linked, or linking it (S33d). Unlinked and playing (from a phone):
/// S32b or S34e, the player of what plays.
pub fn spotify_tab(cx: &Cx) -> ScreenId {
    let r = root(cx);
    if !spotify::configured(&r) {
        return ScreenId::S30a;
    }
    let id = crate::screens::spotify_play::screen_of(cx);
    if matches!(id, ScreenId::S34c | ScreenId::S34d) {
        return id;
    }
    if spotify::webapi::linked(&r) {
        ScreenId::S33a
    } else if matches!(id, ScreenId::S32b | ScreenId::S34e) {
        id
    } else {
        ScreenId::S33d
    }
}

/// The Spotify account error a snapshot reports that a setup screen
/// shows (S34a, S34b).
pub(crate) fn account_error(cx: &Cx) -> Option<SpotifyError> {
    match cx.now_playing.as_ref()?.spotify.as_ref()?.state {
        SpotifyState::Failed {
            error: e @ (SpotifyError::NoPremium | SpotifyError::BadKey),
        } => Some(e),
        _ => None,
    }
}

pub(crate) fn root(cx: &Cx) -> PathBuf {
    cx.at(ROOT_PATH)
}

/// Spotify's green (`brand/spotify.js`, GREEN): only on the plain dark
/// background.
pub(crate) const GREEN: Rgba = Rgba {
    r: 0x1E,
    g: 0xD7,
    b: 0x60,
    a: 0xFF,
};
pub(crate) const BLACK: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0xFF,
};
/// The terms' QR: Spotify's Terms and Conditions of Use (ledger plan 4,
/// Task 1).
pub const TERMS_URL: &str = "https://www.spotify.com/legal/end-user-agreement/";
const TERMS_SHOWN: &str = "spotify.com/legal/end-user-agreement";

pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba { r, g, b, a: 0xFF }
}

// ------------------------------------------------------------ drawing

/// A text size of the mock-ups (rounded up, as `Metrics` does).
pub(crate) fn tpx(m: &Metrics, reference: f32) -> u16 {
    ((reference * m.scale - 0.01).ceil() as u16).max(1)
}

/// `.h1`: 22, bold, -0.02em.
pub(crate) fn h1(cx: &Cx) -> Style {
    let size = tpx(&cx.m, 22.);
    Style {
        face: Face::Bold,
        size,
        color: cx.theme.text,
        tracking: (-0.02 * f32::from(size) * 64.).round() as i16,
    }
}

/// `.sub`: 15, the secondary text.
pub(crate) fn sub(cx: &Cx) -> Style {
    style(Face::Regular, cx.m.hint_px, cx.theme.text_secondary)
}

/// `.caps`: 14, semibold, .12em, upper case.
pub(crate) fn caps(cx: &Cx) -> Style {
    let size = cx.m.small_px;
    Style {
        face: Face::Semibold,
        size,
        color: cx.theme.text_secondary,
        tracking: (0.12 * f32::from(size) * 64.).round() as i16,
    }
}

/// One line of `s` with the middle of its line box at `mid`.
pub(crate) fn text_at(
    f: &mut Frame,
    s: &str,
    st: Style,
    x: i32,
    mid: i32,
    width: i32,
    align: Align,
) -> Result<(), String> {
    let lh = line_h(st.size);
    f.text(
        s,
        st,
        Rect::new(x, mid - lh as i32 / 2, width.max(1) as u32, lh),
        align,
    )
}

/// Spotify's full logo `h` reference px high with its left edge at `x`,
/// centred on `mid`; its width.
pub(crate) fn logo(
    f: &mut Frame,
    cx: &Cx,
    x: i32,
    mid: i32,
    h: f32,
    ink: Rgba,
) -> Result<i32, String> {
    let w = (cx.m.px(h) as f32 * icons::SPOTIFY_FULL_RATIO).round() as i32;
    // The SVG is a square with the logo across its middle.
    f.svg(
        icons::SPOTIFY_FULL,
        Rect::new(x, mid - w / 2, w as u32, w as u32),
        ink,
    )?;
    Ok(w)
}

pub(crate) fn logo_w(cx: &Cx, h: f32) -> i32 {
    (cx.m.px(h) as f32 * icons::SPOTIFY_FULL_RATIO).round() as i32
}

/// A `.btn` (40 high, 18 each side, 16 semibold): `.pri` the text colour
/// with black ink; icons of 17 before or after the label, 8 apart.
pub(crate) struct Btn<'a> {
    pub label: &'a str,
    pub before: Option<Icon>,
    pub after: Option<Icon>,
    pub primary: bool,
    pub focus: bool,
}

fn btn_style(cx: &Cx) -> Style {
    style(Face::Semibold, cx.m.body_px, cx.theme.text)
}

pub(crate) fn btn_w(f: &mut Frame, cx: &Cx, b: &Btn) -> i32 {
    let m = &cx.m;
    let icons = i32::from(b.before.is_some()) + i32::from(b.after.is_some());
    2 * m.px(18.) + f.measure(b.label, btn_style(cx)) as i32 + icons * (m.px(17.) + m.px(8.))
}

/// Draws `b` with its left edge at `x`, centred on `mid`; its width.
pub(crate) fn button(f: &mut Frame, cx: &Cx, b: &Btn, x: i32, mid: i32) -> Result<i32, String> {
    let m = &cx.m;
    let w = btn_w(f, cx, b);
    let h = m.px(40.);
    let rect = Rect::new(x, mid - h / 2, w as u32, h as u32);
    let (fill, ink) = if b.primary {
        (cx.theme.text, BLACK)
    } else {
        (white(0x1F), cx.theme.text)
    };
    f.fill(rect, h as f32 / 2. - 0.5, fill)?;
    if b.focus {
        ui::ring(f, cx, rect, h as f32 / 2., 2.)?;
    }
    let st = Style {
        color: ink,
        ..btn_style(cx)
    };
    let (i, gap) = (m.px(17.), m.px(8.));
    let mut tx = x + m.px(18.);
    if let Some(icon) = b.before {
        ui::icon(f, icon, ui::square(tx + i / 2, mid, i), ink)?;
        tx += i + gap;
    }
    let tw = f.measure(b.label, st) as i32;
    text_at(f, b.label, st, tx, mid, tw + 1, Align::Left)?;
    if let Some(icon) = b.after {
        ui::icon(f, icon, ui::square(tx + tw + gap + i / 2, mid, i), ink)?;
    }
    Ok(w)
}

/// A `.pill` (22 high, 8 each side, 14 semibold) at `x`; its width.
pub(crate) fn pill(
    f: &mut Frame,
    cx: &Cx,
    text: &str,
    icon: Option<Icon>,
    (fill, ink): (Rgba, Rgba),
    x: i32,
    mid: i32,
) -> Result<i32, String> {
    let w = pill_w(f, cx, text, icon.is_some());
    let m = &cx.m;
    let h = m.px(22.);
    f.fill(
        Rect::new(x, mid - h / 2, w as u32, h as u32),
        h as f32 / 2.,
        fill,
    )?;
    let st = style(Face::Semibold, m.small_px, ink);
    let mut tx = x + m.px(8.);
    if let Some(icon) = icon {
        let i = m.px(14.);
        ui::icon(f, icon, ui::square(tx + i / 2, mid, i), ink)?;
        tx += i + m.px(5.);
    }
    let tw = f.measure(text, st) as i32;
    text_at(f, text, st, tx, mid, tw + 1, Align::Left)?;
    Ok(w)
}

pub(crate) fn pill_w(f: &mut Frame, cx: &Cx, text: &str, icon: bool) -> i32 {
    let m = &cx.m;
    let st = style(Face::Semibold, m.small_px, cx.theme.text);
    2 * m.px(8.) + f.measure(text, st) as i32 + if icon { m.px(14.) + m.px(5.) } else { 0 }
}

/// A `.group` (18 round, padding 4, border 1) around `rows` rows of
/// `row_h`, the hairline between them; the rows' rects.
pub(crate) fn group(
    f: &mut Frame,
    cx: &Cx,
    rect: Rect,
    rows: usize,
    row_h: i32,
) -> Result<Vec<Rect>, String> {
    let m = &cx.m;
    f.panel(rect, m.r_card, (white(0x0D), white(0x14), None))?;
    let inset = m.px(4.) + 1;
    let w = rect.width() as i32 - 2 * inset;
    let mut out = Vec::with_capacity(rows);
    for n in 0..rows {
        let r = Rect::new(
            rect.x() + inset,
            rect.y() + inset + n as i32 * row_h,
            w.max(1) as u32,
            row_h as u32,
        );
        if n > 0 {
            f.fill(
                Rect::new(
                    r.x() + m.px(12.),
                    r.y() - 1,
                    (w - 2 * m.px(12.)).max(1) as u32,
                    1,
                ),
                0.,
                white(0x14),
            )?;
        }
        out.push(r);
    }
    Ok(out)
}

pub(crate) fn group_h(cx: &Cx, rows: usize, row_h: i32) -> i32 {
    2 * (cx.m.px(4.) + 1) + rows as i32 * row_h
}

/// The lines of `s` in `width` and the pitch they are drawn at.
pub(crate) fn lines(f: &mut Frame, s: &str, st: Style, width: i32, max: usize) -> Vec<String> {
    ui::wrap(f, s, st, width, max)
}

/// `lines` drawn from `y`, `pitch` apart, aligned `align` in `width`;
/// the y after them.
pub(crate) fn draw_lines(
    f: &mut Frame,
    ls: &[String],
    st: Style,
    (x, y): (i32, i32),
    width: i32,
    pitch: i32,
    align: Align,
) -> Result<i32, String> {
    let mut y = y;
    for l in ls {
        text_at(f, l, st, x, y + pitch / 2, width, align)?;
        y += pitch;
    }
    Ok(y)
}

/// A spinner (`.spin`, 22) centred at (`x`, `mid`), at `frame`.
pub(crate) fn spinner(f: &mut Frame, cx: &Cx, x: i32, mid: i32, frame: u32) -> Result<(), String> {
    let d = cx.m.px(22.);
    let rect = Rect::new(x, mid - d / 2, d as u32, d as u32);
    f.svg(SPIN_RING, rect, white(0x2E))?;
    f.svg(&spin_arc(frame), rect, cx.theme.highlight_bg)
}

/// The QR (`.qr`: white, 16 round) at `rect`, the code centred in it.
pub(crate) fn qr(f: &mut Frame, cx: &Cx, text: &str, rect: Rect) -> Result<(), String> {
    f.fill(rect, 16. * cx.m.scale, white(0xFF))?;
    let Some(layout) = archr_ui::kit::qr_layout(text, rect.width()) else {
        return Ok(());
    };
    let x0 = rect.x() + (rect.width() as i32 - layout.drawn) / 2;
    let y0 = rect.y() + (rect.height() as i32 - layout.drawn) / 2;
    f.canvas
        .set_draw_color(sdl2::pixels::Color::RGBA(0, 0, 0, 255));
    f.canvas.fill_rects(&layout.dark_rects(x0, y0))
}

/// The top bar of the setup: Biblioteca, "Configurar Spotify".
fn setup_top(f: &mut Frame, cx: &Cx) -> Result<(), String> {
    chrome::top_bar(
        f,
        cx,
        Some(&cx.t("player.title.library")),
        &cx.t("player.spotify.setup_title"),
    )
}

const STEP_KEYS: [&str; 4] = [
    "player.spotify.step_requirements",
    "player.spotify.step_key",
    "player.spotify.step_download",
    "player.spotify.step_done",
];

/// The four steps (`.stp`) under the top bar, `cur` lit and the ones
/// before it done; the y where the content starts.
pub(crate) fn steps(f: &mut Frame, cx: &Cx, cur: usize) -> Result<i32, String> {
    let m = &cx.m;
    let d = m.px(22.);
    let (gap, inner, sl) = (m.px(8.), m.px(6.), m.px(18.));
    let st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
    let names: Vec<String> = STEP_KEYS.iter().map(|k| cx.t(k)).collect();
    let widths: Vec<i32> = names
        .iter()
        .map(|n| d + inner + f.measure(n, st) as i32)
        .collect();
    let total: i32 = widths.iter().sum::<i32>() + 3 * (2 * gap + sl);
    let mid = m.top_h + d / 2;
    let mut x = (m.w as i32 - total) / 2;
    for (i, (name, w)) in names.iter().zip(&widths).enumerate() {
        if i > 0 {
            x += gap;
            f.fill(
                Rect::new(x, mid - m.px(1.), sl as u32, m.px(2.) as u32),
                m.scale,
                white(0x29),
            )?;
            x += sl + gap;
        }
        let circle = Rect::new(x, mid - d / 2, d as u32, d as u32);
        let (fill, ink) = if i < cur {
            (cx.theme.success, white(0xFF))
        } else if i == cur {
            (cx.theme.highlight_bg, white(0xFF))
        } else {
            (white(0x1F), cx.theme.text)
        };
        f.fill(circle, d as f32 / 2., fill)?;
        if i < cur {
            let i = m.px(14.);
            f.svg(icons::CHECK, ui::square(circle.center().x(), mid, i), ink)?;
        } else {
            let num = style(Face::Bold, m.small_px, ink);
            text_at(f, &(i + 1).to_string(), num, x, mid, d, Align::Center)?;
        }
        let label = Style {
            color: if i == cur {
                cx.theme.text
            } else {
                cx.theme.text_secondary
            },
            ..st
        };
        let tw = w - d - inner;
        text_at(f, name, label, x + d + inner, mid, tw + 1, Align::Left)?;
        x += w;
    }
    Ok(m.top_h + d + m.px(12.))
}

/// The content's bottom (above the footer).
fn bottom(cx: &Cx) -> i32 {
    cx.m.h as i32 - cx.m.foot_h
}

/// One row of a group: a tile or an icon, a title, maybe a second line,
/// maybe a value.
pub(crate) struct Line<'a> {
    pub lead: Lead<'a>,
    pub title: String,
    pub sub: Option<String>,
    pub value: Option<String>,
    pub value_ink: Option<Rgba>,
}

pub(crate) fn draw_rows(
    f: &mut Frame,
    cx: &Cx,
    rects: &[Rect],
    rows: &[Line],
) -> Result<(), String> {
    for (r, l) in rects.iter().zip(rows) {
        let mut row = Row::new(&l.title);
        row.sub = l.sub.as_deref();
        row.value = l.value.as_deref();
        row.value_ink = l.value_ink;
        row.lead = match &l.lead {
            Lead::Tile(c, i) => Lead::Tile(*c, *i),
            Lead::Glyph(i) => Lead::Glyph(*i),
            _ => Lead::None,
        };
        ui::row(f, cx, *r, &row)?;
    }
    Ok(())
}

/// The scrim of a dialog over the screen drawn so far.
fn scrim(f: &mut Frame, cx: &Cx) -> Result<(), String> {
    f.fill(Rect::new(0, 0, cx.m.w, cx.m.h), 0., ui::SCRIM)
}

/// The dialog's top: Spotify's logo in white (on the grey dialog) and
/// the title (`.dialog .lgo`, `.dt`); the y after them.
fn dialog_head(f: &mut Frame, cx: &Cx, rect: Rect, title: &str, gap: i32) -> Result<i32, String> {
    let m = &cx.m;
    let pad = m.px(22.);
    let mut y = rect.y() + pad;
    let lh = m.px(20.) + 2 * m.px(2.);
    let lw = logo_w(cx, 20.);
    logo(
        f,
        cx,
        rect.x() + (rect.width() as i32 - lw) / 2,
        y + lh / 2,
        20.,
        white(0xFF),
    )?;
    y += lh + gap;
    let dt = dialog_title(cx);
    let dt_h = (19. * 1.2 * m.scale).round() as i32;
    text_at(
        f,
        title,
        dt,
        rect.x() + pad,
        y + dt_h / 2,
        rect.width() as i32 - 2 * pad,
        Align::Center,
    )?;
    Ok(y + dt_h + gap)
}

fn dialog_title(cx: &Cx) -> Style {
    let s = cx.m.scale;
    Style {
        face: Face::Bold,
        size: ((19. * s - 0.01).ceil() as u16).max(1),
        color: cx.theme.text,
        tracking: (-0.01 * 19. * s * 64.).round() as i16,
    }
}

fn dialog_head_h(cx: &Cx, gap: i32) -> i32 {
    let m = &cx.m;
    m.px(22.) + m.px(20.) + 2 * m.px(2.) + gap + (19. * 1.2 * m.scale).round() as i32 + gap
}

// ------------------------------------------------------------ S30a, S30b

const TAB_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.set_up"),
    (Hint::Y, "player.hint.learn_more"),
    (Hint::B, "player.hint.back"),
];
const INFO_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.set_up"),
    (Hint::B, "player.hint.close"),
];

/// The library's Spotify tab while Spotify is not set up (S30a) and its
/// "Saiba mais" (S30b).
pub struct SpotifyTab {
    info: bool,
    configured: bool,
    dirty: bool,
}

impl SpotifyTab {
    pub fn new(cx: &mut Cx, id: ScreenId) -> Self {
        SpotifyTab {
            info: id == ScreenId::S30b,
            configured: spotify::configured(&root(cx)),
            dirty: true,
        }
    }

    fn setup(&mut self, cx: &mut Cx) -> Nav {
        self.info = false;
        cx.pending = Some(Open::Spotify(SetupView::Requirements));
        Nav::Push(ScreenId::S31a)
    }
}

impl Screen for SpotifyTab {
    fn id(&self) -> ScreenId {
        if self.info {
            ScreenId::S30b
        } else {
            ScreenId::S30a
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.info {
            return match b {
                Button::A => self.setup(cx),
                Button::B => {
                    self.info = false;
                    Nav::Stay
                }
                _ => Nav::Stay,
            };
        }
        match b {
            Button::L => screens::tab_step(cx, ScreenId::S30a, -1),
            Button::R => screens::tab_step(cx, ScreenId::S30a, 1),
            Button::A => self.setup(cx),
            Button::Y => {
                self.info = true;
                Nav::Stay
            }
            Button::B => Nav::Pop,
            // Opções › Spotify exists only once Spotify is set up.
            Button::Select => screens::open(ScreenId::S10a),
            _ => Nav::Stay,
        }
    }

    /// Set up (back from the setup's last step): the tab is the Spotify
    /// screen now, in S30a's place.
    fn poll(&mut self, cx: &mut Cx) -> Nav {
        if spotify::configured(&root(cx)) {
            return Nav::Replace(spotify_tab(cx));
        }
        Nav::Stay
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn playback(&mut self, _cx: &Cx) {}

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        // Back from the setup: set up now?
        self.configured = spotify::configured(&root(cx));
        let hints = if self.info { INFO_HINTS } else { TAB_HINTS };
        let (top, bottom) = ui::tab_chrome(
            f,
            cx,
            screens::tab_of(ScreenId::S30a),
            if self.info { &[] } else { hints },
        )?;
        self.draw_off(f, cx, top, bottom)?;
        if self.info {
            info_dialog(f, cx)?;
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.info {
            INFO_HINTS
        } else {
            TAB_HINTS
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }
}

impl SpotifyTab {
    /// `offBody`: the logo, the title, the text, the pills, Configurar.
    fn draw_off(&self, f: &mut Frame, cx: &Cx, top: i32, bottom: i32) -> Result<(), String> {
        let m = &cx.m;
        let width = m.px(440.).min(m.w as i32 - 2 * m.pad);
        let gap = m.px(8.);
        let title = cx.t("player.spotify.off_title");
        let text = cx.t("player.spotify.off_text");
        let sub_st = sub(cx);
        let pitch = m.px(19.);
        let text_lines = lines(f, &text, sub_st, width, 3);
        let (logo_h, h1_h, pill_h, btn_h) = (m.px(32.), m.px(25.), m.px(22.), m.px(40.));
        let total = logo_h
            + gap
            + h1_h
            + gap
            + pitch * text_lines.len() as i32
            + gap
            + pill_h
            + gap
            + m.px(6.)
            + btn_h;
        let cxm = m.w as i32 / 2;
        let mut y = (top + bottom - total) / 2;
        let lw = logo_w(cx, 32.);
        logo(f, cx, cxm - lw / 2, y + logo_h / 2, 32., GREEN)?;
        y += logo_h + gap;
        text_at(
            f,
            &title,
            h1(cx),
            m.pad,
            y + h1_h / 2,
            m.w as i32 - 2 * m.pad,
            Align::Center,
        )?;
        y += h1_h + gap;
        y = draw_lines(
            f,
            &text_lines,
            sub_st,
            (cxm - width / 2, y),
            width,
            pitch,
            Align::Center,
        )?;
        y += gap;
        let (state, state_ink) = if self.configured {
            (
                cx.t("player.spotify.set_up_done"),
                (rgb(0x30, 0xD1, 0x58).with_alpha(0x29), cx.theme.success),
            )
        } else {
            (
                cx.t("player.spotify.not_set_up"),
                (
                    rgb(0xFF, 0x9F, 0x0A).with_alpha(0x29),
                    rgb(0xFF, 0xB3, 0x40),
                ),
            )
        };
        let premium = cx.t("player.spotify.needs_premium");
        let w1 = pill_w(f, cx, &state, false);
        let w2 = pill_w(f, cx, &premium, true);
        let mut x = cxm - (w1 + m.gap + w2) / 2;
        let mid = y + pill_h / 2;
        x += pill(f, cx, &state, None, state_ink, x, mid)? + m.gap;
        pill(
            f,
            cx,
            &premium,
            Some(Icon::Svg(icons::CROWN)),
            (white(0x1F), cx.theme.text),
            x,
            mid,
        )?;
        y += pill_h + gap + m.px(6.);
        let label = cx.t("player.hint.set_up");
        let b = Btn {
            label: &label,
            before: Some(Icon::Svg(icons::SETTINGS)),
            after: None,
            primary: true,
            focus: !self.info,
        };
        let bw = btn_w(f, cx, &b);
        button(f, cx, &b, cxm - bw / 2, y + btn_h / 2)?;
        Ok(())
    }
}

pub(crate) trait Alpha {
    fn with_alpha(self, a: u8) -> Rgba;
}
impl Alpha for Rgba {
    fn with_alpha(self, a: u8) -> Rgba {
        Rgba { a, ..self }
    }
}

/// s30b: "Como funciona" over S30a.
fn info_dialog(f: &mut Frame, cx: &Cx) -> Result<(), String> {
    let m = &cx.m;
    scrim(f, cx)?;
    let gap = m.px(10.);
    let w = m.px(430.).min(m.w as i32 - 2 * m.pad);
    // Two-line rows: the texts' `.ell` lines (16 and 14 at 1.32, 2 apart)
    // and 6 + 6 padding.
    let row_h = m.px(53.6);
    let rows = [
        (
            rgb(0x0A, 0x84, 0xFF),
            icons::SPEAKER,
            "how_soloist",
            "how_soloist_sub",
        ),
        (
            rgb(0xFF, 0x9F, 0x0A),
            icons::CROWN,
            "needs_premium",
            "for_key",
        ),
        (
            rgb(0x30, 0xD1, 0x58),
            icons::DOWNLOAD,
            "how_source",
            "how_source_sub",
        ),
        (
            rgb(0x8E, 0x8E, 0x93),
            icons::POWER,
            "how_when",
            "how_when_sub",
        ),
    ];
    let gh = group_h(cx, rows.len(), row_h);
    let btn = m.px(40.);
    let h = dialog_head_h(cx, gap) + gh + gap + m.px(4.) + btn + m.px(20.);
    let rect = Rect::new(
        (m.w as i32 - w) / 2,
        (m.h as i32 - h) / 2,
        w as u32,
        h as u32,
    );
    ui::dialog_base(f, cx, rect)?;
    let mut y = dialog_head(f, cx, rect, &cx.t("player.spotify.how_title"), gap)?;
    let pad = m.px(22.);
    let inner = w - 2 * pad;
    let g = Rect::new(rect.x() + pad, y, inner as u32, gh as u32);
    let rects = group(f, cx, g, rows.len(), row_h)?;
    let lines: Vec<Line> = rows
        .iter()
        .map(|(c, svg, t, s)| Line {
            lead: Lead::Tile(*c, Icon::Svg(svg)),
            title: cx.t(&format!("player.spotify.{t}")),
            sub: Some(cx.t(&format!("player.spotify.{s}"))),
            value: None,
            value_ink: None,
        })
        .collect();
    draw_rows(f, cx, &rects, &lines)?;
    y += gh + gap + m.px(4.);
    dialog_buttons(
        f,
        cx,
        (rect.x() + pad, y),
        inner,
        &cx.t("player.hint.close"),
        &cx.t("player.hint.set_up"),
    )?;
    chrome::footer_with(f, cx, INFO_HINTS, false)
}

/// `.btns`: the plain button, then the primary one (focused), gap 10.
fn dialog_buttons(
    f: &mut Frame,
    cx: &Cx,
    (x, y): (i32, i32),
    inner: i32,
    cancel: &str,
    action: &str,
) -> Result<(), String> {
    let m = &cx.m;
    let (btn, bg) = (m.px(40.), m.px(10.));
    let bw = (inner - bg) / 2;
    let label = btn_style(cx);
    for (n, text) in [cancel, action].iter().enumerate() {
        let r = Rect::new(x + n as i32 * (bw + bg), y, bw as u32, btn as u32);
        let (fill, ink) = if n == 1 {
            (cx.theme.text, BLACK)
        } else {
            (white(0x1F), cx.theme.text)
        };
        f.fill(r, btn as f32 / 2. - 0.5, fill)?;
        if n == 1 {
            ui::ring(f, cx, r, btn as f32 / 2., 2.)?;
        }
        text_at(
            f,
            text,
            Style {
                color: ink,
                ..label
            },
            r.x(),
            r.center().y(),
            r.width() as i32,
            Align::Center,
        )?;
    }
    Ok(())
}

// ------------------------------------------------------------ the setup

const REQ_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.continue"),
    (Hint::Y, "player.hint.spotify_terms"),
    (Hint::B, "player.hint.back"),
];
const TERMS_HINTS: &[(Hint, &str)] = &[(Hint::B, "player.hint.back")];
pub(crate) const KEY_HINTS: &[(Hint, &str)] = &[
    (Hint::Y, "player.hint.type_here"),
    (Hint::A, "player.hint.new_pin"),
    (Hint::B, "player.hint.back"),
];
pub(crate) const KB_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::Start, "player.hint.save"),
    (Hint::B, "player.hint.back"),
];
const DL_HINTS: &[(Hint, &str)] = &[(Hint::B, "player.hint.cancel")];
const DONE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.continue"),
    (Hint::B, "player.hint.close"),
];
const PREMIUM_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.other_key"),
    (Hint::B, "player.hint.back"),
];
const BAD_KEY_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.send_again"),
    (Hint::Y, "player.hint.type_here"),
    (Hint::B, "player.hint.back"),
];

/// What the download thread says.
enum Msg {
    Progress(u8),
    Done(Result<(), InstallError>),
}

/// The download and the key, on their own thread.
struct Work {
    cancel: Arc<AtomicBool>,
    rx: Receiver<Msg>,
}

impl Drop for Work {
    /// Leaving the screen stops the download (`install` cleans up).
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

/// The setup (S31a-S31f, S34a, S34b): one screen, its id the view's.
pub struct SpotifySetup {
    view: SetupView,
    page: Option<Box<dyn Pairing>>,
    pin: String,
    address: String,
    url: String,
    kb: Keyboard,
    work: Option<Work>,
    progress: u8,
    /// When the build installed expires (S31e's "vale até").
    valid_until: Option<SystemTime>,
    /// The account error last seen: shown once per change.
    seen: Option<SpotifyError>,
    spin_from: Instant,
    frame: u32,
    dirty: bool,
}

impl SpotifySetup {
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let mut typed = String::new();
        let view = match cx.pending.take() {
            Some(Open::Spotify(v)) => v,
            Some(Open::SpotifyTyped(t)) => {
                typed = t;
                SetupView::Keyboard
            }
            other => {
                cx.pending = other;
                SetupView::of(id).unwrap_or(SetupView::Requirements)
            }
        };
        let mut s = SpotifySetup {
            view: SetupView::Requirements,
            page: None,
            pin: String::new(),
            address: String::new(),
            url: String::new(),
            kb: Keyboard::new(Mode::Key, typed),
            work: None,
            progress: 0,
            valid_until: None,
            seen: account_error(cx),
            spin_from: Instant::now(),
            frame: 0,
            dirty: true,
        };
        match view {
            SetupView::Key => s.show_key(cx),
            SetupView::NoPremium | SetupView::BadKey => {
                s.start_page(cx);
                s.page = None;
                s.view = view;
            }
            SetupView::Download => s.start_work(cx, None),
            SetupView::Done => s.finish(cx),
            v => s.view = v,
        }
        s
    }

    /// The view shown.
    pub fn view(&self) -> SetupView {
        self.view
    }

    /// Starts the key page (its address, PIN and QR shown); without a
    /// network the keyboard instead.
    fn start_page(&mut self, cx: &mut Cx) -> bool {
        self.page = None;
        match (cx.spotify.pair)(Form::SoloistKey, cx.i18n.language()) {
            Ok(page) => {
                self.pin = page.pin();
                self.address = page.address();
                self.url = page.url();
                self.page = Some(page);
                true
            }
            Err(e) => {
                log::warn!("Archer Player: Spotify key page: {e}");
                false
            }
        }
    }

    fn show_key(&mut self, cx: &mut Cx) {
        if self.start_page(cx) {
            self.view = SetupView::Key;
        } else {
            cx.say(cx.t("player.spotify.no_page"));
            self.view = SetupView::Keyboard;
        }
    }

    fn show_keyboard(&mut self) {
        self.page = None;
        self.view = SetupView::Keyboard;
    }

    /// Soloist stopped (`spotify_enable` off), then the download (unless
    /// a build is there) and `set_key` on a thread.
    fn start_work(&mut self, cx: &mut Cx, key: Option<Secret>) {
        self.page = None;
        self.view = SetupView::Download;
        let _ = cx.daemon.send(Command::SpotifyEnable { on: false });
        let root = root(cx);
        self.progress = if spotify::installed(&root) { 100 } else { 0 };
        let installer = Arc::clone(&cx.spotify.installer);
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let stop = Arc::clone(&cancel);
        let spawned = std::thread::Builder::new()
            .name("spotify-setup".into())
            .spawn(move || {
                let progress = tx.clone();
                let r = (|| {
                    if !spotify::installed(&root) {
                        installer.install(
                            &root,
                            &mut |p| {
                                let _ = progress.send(Msg::Progress(p));
                            },
                            &stop,
                        )?;
                    }
                    let _ = progress.send(Msg::Progress(100));
                    if stop.load(Ordering::SeqCst) {
                        return Err(InstallError::Cancelled);
                    }
                    match &key {
                        Some(k) => installer.set_key(&root, k.expose()),
                        None => Ok(()),
                    }
                })();
                drop(key);
                let _ = tx.send(Msg::Done(r));
            });
        match spawned {
            Ok(_) => self.work = Some(Work { cancel, rx }),
            Err(e) => {
                log::warn!("Archer Player: Spotify setup thread: {e}");
                self.view = SetupView::Key;
            }
        }
    }

    /// B on S31d: the download stops (nothing half-installed stays);
    /// Soloist back on when it was set up before.
    fn cancel(&mut self, cx: &mut Cx) {
        self.work = None;
        if spotify::configured(&root(cx)) {
            let _ = cx.daemon.send(Command::SpotifyEnable { on: true });
        }
        self.show_key(cx);
    }

    /// S31e: Soloist on.
    fn finish(&mut self, cx: &mut Cx) {
        self.work = None;
        self.view = SetupView::Done;
        self.progress = 100;
        self.valid_until = install::current(&root(cx)).map(|b| b.valid_until());
        let _ = cx.daemon.send(Command::SpotifyEnable { on: true });
    }

    fn take_work(&mut self, cx: &mut Cx) {
        let Some(work) = &self.work else {
            return;
        };
        let mut done = None;
        while let Ok(msg) = work.rx.try_recv() {
            match msg {
                Msg::Progress(p) => {
                    if p != self.progress {
                        self.progress = p;
                        self.dirty = true;
                    }
                }
                Msg::Done(r) => done = Some(r),
            }
        }
        let Some(r) = done else {
            return;
        };
        self.dirty = true;
        self.work = None;
        match r {
            Ok(()) => self.finish(cx),
            Err(InstallError::Cancelled) => {}
            Err(InstallError::BadKey) => {
                self.view = SetupView::BadKey;
            }
            Err(e) => {
                log::warn!("Archer Player: Spotify setup: {e}");
                let key = match e {
                    InstallError::Network | InstallError::TooBig | InstallError::BadArchive => {
                        "player.spotify.err_download"
                    }
                    InstallError::NoSpace => "player.spotify.err_space",
                    _ => "player.spotify.err_install",
                };
                cx.say(cx.t(key));
                if spotify::configured(&root(cx)) {
                    let _ = cx.daemon.send(Command::SpotifyEnable { on: true });
                }
                self.show_key(cx);
            }
        }
    }

    fn take_page(&mut self, cx: &mut Cx) {
        let mut key = None;
        if let Some(page) = self.page.as_mut() {
            while let Some(r) = page.poll() {
                match r {
                    Received::Key(k) => {
                        key = Some(Secret::new(k));
                        break;
                    }
                    Received::NewPin(p) => {
                        self.pin = p;
                        self.dirty = true;
                    }
                    Received::WrongPin | Received::ClientId(_) | Received::ServiceKey(..) => {}
                }
            }
            // Expired (ten minutes): a new page, a new PIN.
            if key.is_none() && !page.running() && self.view == SetupView::Key {
                self.start_page(cx);
                self.dirty = true;
            }
        }
        if let Some(k) = key {
            self.dirty = true;
            self.start_work(cx, Some(k));
        }
    }

    /// An account error (Soloist's, through the daemon) shows S34a or
    /// S34b over the key, once per change.
    fn check_account(&mut self, cx: &Cx) {
        let now = account_error(cx);
        if now == self.seen {
            return;
        }
        self.seen = now;
        let view = match now {
            Some(SpotifyError::NoPremium) => SetupView::NoPremium,
            Some(SpotifyError::BadKey) => SetupView::BadKey,
            _ => return,
        };
        self.work = None;
        self.page = None;
        self.view = view;
        self.dirty = true;
    }

    /// The typed key: saved when it is shaped like one.
    fn save_typed(&mut self, cx: &mut Cx, value: String) {
        let key = Secret::new(value);
        if install::key_looks_valid(key.expose()) {
            self.start_work(cx, Some(Secret::new(key.expose().trim().to_owned())));
        } else {
            cx.say(cx.t("player.spotify.key_shape"));
        }
    }
}

impl Screen for SpotifySetup {
    fn id(&self) -> ScreenId {
        self.view.id()
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match self.view {
            SetupView::Requirements => match b {
                Button::A => self.show_key(cx),
                Button::Y => self.view = SetupView::Terms,
                Button::B => return Nav::Pop,
                _ => {}
            },
            SetupView::Terms => {
                if b == Button::B {
                    self.view = SetupView::Requirements;
                }
            }
            SetupView::Key => match b {
                Button::A => {
                    if let Some(page) = self.page.as_mut() {
                        self.pin = page.change_pin();
                    }
                }
                Button::Y => self.show_keyboard(),
                Button::B => {
                    self.page = None;
                    self.view = SetupView::Requirements;
                }
                _ => {}
            },
            SetupView::Keyboard => match b {
                Button::B => self.show_key(cx),
                Button::X => {
                    self.kb.handle(Button::Y);
                }
                Button::Y | Button::Select => {}
                b => {
                    if let Some(value) = self.kb.handle(b) {
                        self.save_typed(cx, value);
                    }
                }
            },
            SetupView::Download => {
                if b == Button::B {
                    self.cancel(cx);
                }
            }
            // A "Conectar a conta" and B: the setup closes, the tab under
            // it gives way to the library (S33d, SpotifyTab::poll).
            SetupView::Done => {
                if matches!(b, Button::A | Button::B) {
                    return Nav::Pop;
                }
            }
            SetupView::NoPremium => {
                if matches!(b, Button::A | Button::B) {
                    self.show_key(cx);
                }
            }
            SetupView::BadKey => match b {
                Button::A | Button::B => self.show_key(cx),
                Button::Y => self.show_keyboard(),
                _ => {}
            },
        }
        Nav::Stay
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        self.check_account(cx);
        self.take_page(cx);
        self.take_work(cx);
        let frame =
            (self.spin_from.elapsed().as_millis() / SPIN_EVERY.as_millis()) as u32 % SPIN_FRAMES;
        if self.view == SetupView::Key && frame != self.frame {
            self.frame = frame;
            self.dirty = true;
        }
        Nav::Stay
    }

    fn playback(&mut self, cx: &Cx) {
        self.check_account(cx);
    }

    fn wake_at(&self) -> Option<Instant> {
        (self.page.is_some() || self.work.is_some()).then(|| Instant::now() + SPIN_EVERY)
    }

    fn loading(&self) -> bool {
        self.view == SetupView::Download && self.work.is_some() && self.progress == 0
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match self.view {
            SetupView::Requirements => REQ_HINTS,
            SetupView::Terms => TERMS_HINTS,
            SetupView::Key => KEY_HINTS,
            SetupView::Keyboard => KB_HINTS,
            SetupView::Download => DL_HINTS,
            SetupView::Done => DONE_HINTS,
            SetupView::NoPremium => PREMIUM_HINTS,
            SetupView::BadKey => BAD_KEY_HINTS,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        setup_top(f, cx)?;
        let dialog = matches!(
            self.view,
            SetupView::Terms | SetupView::NoPremium | SetupView::BadKey
        );
        if !dialog {
            chrome::footer(f, cx, self.hints())?;
        }
        match self.view {
            SetupView::Requirements => self.draw_requirements(f, cx, true)?,
            SetupView::Terms => {
                self.draw_requirements(f, cx, false)?;
                terms_dialog(f, cx)?;
            }
            SetupView::Key => self.draw_key(f, cx, true)?,
            SetupView::Keyboard => self.draw_keyboard(f, cx)?,
            SetupView::Download => self.draw_download(f, cx)?,
            SetupView::Done => self.draw_done(f, cx)?,
            SetupView::NoPremium | SetupView::BadKey => {
                self.draw_key(f, cx, false)?;
                let premium = self.view == SetupView::NoPremium;
                let (title, text) = if premium {
                    (
                        cx.t("player.spotify.premium_title"),
                        cx.t("player.spotify.premium_text"),
                    )
                } else {
                    (
                        cx.t("player.spotify.bad_key_title"),
                        cx.t("player.spotify.bad_key_text"),
                    )
                };
                let cancel = cx.t("player.hint.back");
                let action = cx.t(if premium {
                    "player.hint.other_key"
                } else {
                    "player.hint.send_again"
                });
                ui::dialog(
                    f,
                    cx,
                    &Dialog {
                        icon: Icon::Svg(if premium {
                            icons::CROWN
                        } else {
                            icons::KEY_ROUND
                        }),
                        tint: if premium {
                            rgb(0xFF, 0x9F, 0x0A)
                        } else {
                            cx.theme.danger
                        },
                        title: &title,
                        text: &text,
                        cancel: &cancel,
                        action: &action,
                        action_fill: cx.theme.text,
                        action_text: BLACK,
                        hints: self.hints(),
                        toggles: &[],
                    },
                    DialogFocus::Action,
                )?;
            }
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
}

impl SpotifySetup {
    /// s31a: the logo, "Antes de começar" and the four needs, Continuar.
    fn draw_requirements(&self, f: &mut Frame, cx: &Cx, focus: bool) -> Result<(), String> {
        let rows = [
            (
                rgb(0xFF, 0x9F, 0x0A),
                icons::CROWN,
                "req_premium",
                "for_key",
            ),
            (
                rgb(0x0A, 0x84, 0xFF),
                icons::SMARTPHONE,
                "req_device",
                "req_device_sub",
            ),
            (
                rgb(0x30, 0xB0, 0xC7),
                icons::WIFI,
                "req_wifi",
                "req_wifi_sub",
            ),
            (
                rgb(0x30, 0xD1, 0x58),
                icons::DOWNLOAD,
                "req_download",
                "req_download_sub",
            ),
        ];
        let lines: Vec<Line> = rows
            .iter()
            .map(|(c, svg, t, s)| Line {
                lead: Lead::Tile(*c, Icon::Svg(svg)),
                title: cx.t(&format!("player.spotify.{t}")),
                sub: Some(cx.t(&format!("player.spotify.{s}"))),
                value: None,
                value_ink: None,
            })
            .collect();
        let top = steps(f, cx, 0)?;
        let label = cx.t("player.hint.continue");
        let hero = Hero::Logo;
        two_columns(
            f,
            cx,
            (top, bottom(cx)),
            &hero,
            (
                &cx.t("player.spotify.req_title"),
                &cx.t("player.spotify.req_text"),
            ),
            &lines,
            &Btn {
                label: &label,
                before: None,
                after: Some(Icon::Glyph(Glyph::ChevronRight)),
                primary: true,
                focus,
            },
        )
    }

    /// s31e: done, the name, the version's date, renewal, the library.
    fn draw_done(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let top = steps(f, cx, 3)?;
        let info = cx.now_playing.as_ref().and_then(|s| s.spotify.as_ref());
        let device = info
            .map(|i| i.device.clone())
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| archr_playerd::spotify::supervisor::device_name(&root(cx)));
        let until = info
            .and_then(|i| i.valid_until)
            .map(|s| UNIX_EPOCH + std::time::Duration::from_secs(s))
            .or(self.valid_until);
        let lines = vec![
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::SPEAKER)),
                title: cx.t("player.spotify.name"),
                sub: None,
                value: Some(device),
                value_ink: None,
            },
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::BADGE_CHECK)),
                title: cx.t("player.spotify.version"),
                sub: None,
                value: until.map(|t| valid_until(cx, t)),
                value_ink: None,
            },
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::REFRESH_CW)),
                title: cx.t("player.spotify.renewal"),
                sub: None,
                value: Some(cx.t("player.spotify.renewal_auto")),
                value_ink: None,
            },
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::LIST_MUSIC)),
                title: cx.t("player.spotify.library"),
                sub: None,
                value: Some(cx.t("player.spotify.next_step")),
                value_ink: None,
            },
        ];
        let label = cx.t("player.spotify.connect_account");
        two_columns(
            f,
            cx,
            (top, bottom(cx)),
            &Hero::Check,
            (
                &cx.t("player.spotify.done_title"),
                &cx.t("player.spotify.done_text"),
            ),
            &lines,
            &Btn {
                label: &label,
                before: None,
                after: Some(Icon::Glyph(Glyph::ChevronRight)),
                primary: true,
                focus: true,
            },
        )
    }

    /// s31b (and under s34a/s34b, without the spinner): the QR, the three
    /// steps, the address and the PIN.
    fn draw_key(&self, f: &mut Frame, cx: &Cx, waiting: bool) -> Result<(), String> {
        let top = steps(f, cx, 1)?;
        phone_key(
            f,
            cx,
            (top, bottom(cx)),
            &PhoneKey {
                url: &self.url,
                address: &self.address,
                pin: &self.pin,
                title: cx.t("player.spotify.key_title"),
                steps: ["key_step1", "key_step2", "key_step3"]
                    .map(|k| cx.t(&format!("player.spotify.{k}"))),
                or_type: None,
                waiting: waiting.then(|| (cx.t("player.spotify.waiting_key"), self.frame)),
            },
        )
    }

    /// s31c: the key's tile and texts, the field, the keyboard.
    fn draw_keyboard(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        steps(f, cx, 1)?;
        key_keyboard(
            f,
            cx,
            &self.kb,
            &cx.t("player.spotify.kb_title"),
            &cx.t("player.spotify.kb_text"),
        )
    }

    /// s31d: the download's title and percent, its bar, the three steps.
    fn draw_download(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let top = steps(f, cx, 2)?;
        let bottom = bottom(cx);
        let w = m.px(480.).min(m.w as i32 - 2 * m.pad);
        let x = (m.w as i32 - w) / 2;
        let gap = m.px(10.);
        let pct_size = tpx(m, 34.);
        let head_h = (34. * 1.25 * m.scale).round() as i32;
        let times_h = (14. * 1.25 * m.scale).round() as i32;
        let row_h = m.px(42.);
        let gh = group_h(cx, 3, row_h);
        let note_h = times_h;
        let total = head_h + gap + m.px(6.) + gap + times_h + gap + gh + gap + note_h;
        let mut y = (top + bottom - total) / 2;
        let p = self.progress.min(100);
        let pct = format!("{p}%");
        let pct_st = Style {
            face: Face::Bold,
            size: pct_size,
            color: cx.theme.text,
            tracking: (-0.02 * f32::from(pct_size) * 64.).round() as i16,
        };
        let pw = f.measure(&pct, pct_st) as i32;
        text_at(
            f,
            &pct,
            pct_st,
            x + w - pw,
            y + head_h / 2,
            pw + 1,
            Align::Left,
        )?;
        text_at(
            f,
            &cx.t("player.spotify.dl_title"),
            h1(cx),
            x,
            y + head_h / 2,
            w - pw - m.gap,
            Align::Left,
        )?;
        y += head_h + gap;
        let bar_h = m.px(6.);
        let bar = Rect::new(x, y, w as u32, bar_h as u32);
        f.fill(bar, 3. * m.scale, white(0x2E))?;
        let filled = w * i32::from(p) / 100;
        if filled > 0 {
            f.fill(
                Rect::new(x, y, filled as u32, bar_h as u32),
                3. * m.scale,
                cx.theme.highlight_bg,
            )?;
        }
        y += bar_h + gap;
        let tst = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let left = cx.t("player.spotify.dl_name");
        let right = cx.t(if p >= 50 {
            "player.spotify.dl_soon"
        } else {
            "player.spotify.dl_start"
        });
        let rw = f.measure(&right, tst) as i32;
        text_at(
            f,
            &left,
            tst,
            x,
            y + times_h / 2,
            w - rw - m.gap,
            Align::Left,
        )?;
        text_at(
            f,
            &right,
            tst,
            x + w - rw,
            y + times_h / 2,
            rw + 1,
            Align::Left,
        )?;
        y += times_h + gap;
        let g = Rect::new(x, y, w as u32, gh as u32);
        let rects = group(f, cx, g, 3, row_h)?;
        let check_value = if p >= 100 {
            cx.t("player.spotify.dl_now")
        } else {
            cx.t("player.spotify.dl_next")
        };
        let rows = vec![
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::CIRCLE_CHECK)),
                title: cx.t("player.spotify.dl_key"),
                sub: None,
                value: Some(cx.t("player.spotify.ok")),
                value_ink: Some(cx.theme.success),
            },
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::DOWNLOAD)),
                title: cx.t("player.spotify.dl_soloist"),
                sub: None,
                value: Some(pct),
                value_ink: None,
            },
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::SHIELD_CHECK)),
                title: cx.t("player.spotify.dl_check"),
                sub: None,
                value: Some(check_value),
                value_ink: None,
            },
        ];
        draw_rows(f, cx, &rects, &rows)?;
        y += gh + gap;
        let i = m.px(16.);
        f.svg(
            icons::INFO,
            ui::square(x + i / 2, y + note_h / 2, i),
            cx.theme.text_secondary,
        )?;
        text_at(
            f,
            &cx.t("player.spotify.dl_note"),
            tst,
            x + i + m.px(8.),
            y + note_h / 2,
            w - i - m.px(8.),
            Align::Left,
        )?;
        Ok(())
    }
}

/// The left column of s31a and s31e.
enum Hero {
    /// Spotify's logo, 32 high.
    Logo,
    /// The green check (64).
    Check,
}

/// `.su`: the hero (200 wide) and the group with its button; one column
/// on a square screen.
fn two_columns(
    f: &mut Frame,
    cx: &Cx,
    (top, bottom): (i32, i32),
    hero: &Hero,
    (title, text): (&str, &str),
    rows: &[Line],
    btn: &Btn,
) -> Result<(), String> {
    let m = &cx.m;
    let square = m.class == Class::Square;
    let full = m.w as i32 - 2 * m.pad;
    let hero_w = if square { full } else { m.px(200.) };
    let gap = m.px(18.);
    let right_w = if square { full } else { full - hero_w - gap };
    // `.su .group .r` is 50 high; a two-line row grows to its texts'
    // `.ell` lines (16 and 14 at 1.32, 2 apart) and its 6 + 6 padding.
    let row_h = if rows.iter().any(|r| r.sub.is_some()) {
        m.px(53.6)
    } else {
        m.px(50.)
    };
    let gh = group_h(cx, rows.len(), row_h);
    let btn_h = m.px(40.);
    let right_h = gh + m.px(10.) + btn_h;
    let sub_st = sub(cx);
    let pitch = m.px(19.);
    let text_lines = lines(f, text, sub_st, hero_w, 3);
    let mark_h = match hero {
        Hero::Logo => m.px(32.),
        Hero::Check => m.px(64.),
    };
    let h1_h = m.px(25.);
    let hero_h = mark_h + m.px(8.) + h1_h + m.px(8.) + pitch * text_lines.len() as i32;
    let (hero_y, right_x, right_y) = if square {
        let total = hero_h + m.px(14.) + right_h;
        let y0 = (top + bottom - total) / 2;
        (y0, m.pad, y0 + hero_h + m.px(14.))
    } else {
        let mid = (top + bottom) / 2;
        (mid - hero_h / 2, m.pad + hero_w + gap, mid - right_h / 2)
    };
    let mut y = hero_y;
    match hero {
        Hero::Logo => {
            logo(f, cx, m.pad, y + mark_h / 2, 32., GREEN)?;
        }
        Hero::Check => {
            let c = Rect::new(m.pad, y, mark_h as u32, mark_h as u32);
            f.fill(c, mark_h as f32 / 2., cx.theme.success)?;
            let i = m.px(34.);
            f.svg(
                icons::CHECK,
                ui::square(c.center().x(), c.center().y(), i),
                white(0xFF),
            )?;
        }
    }
    y += mark_h + m.px(8.);
    text_at(f, title, h1(cx), m.pad, y + h1_h / 2, hero_w, Align::Left)?;
    y += h1_h + m.px(8.);
    draw_lines(
        f,
        &text_lines,
        sub_st,
        (m.pad, y),
        hero_w,
        pitch,
        Align::Left,
    )?;
    let g = Rect::new(right_x, right_y, right_w as u32, gh as u32);
    let rects = group(f, cx, g, rows.len(), row_h)?;
    draw_rows(f, cx, &rects, rows)?;
    let bw = btn_w(f, cx, btn);
    button(
        f,
        cx,
        btn,
        right_x + right_w - bw,
        right_y + gh + m.px(10.) + btn_h / 2,
    )?;
    Ok(())
}

/// s31f: Spotify's terms over S31a: the logo, the title, the QR to the
/// terms and the sentence Soloist asks to show.
fn terms_dialog(f: &mut Frame, cx: &Cx) -> Result<(), String> {
    let m = &cx.m;
    scrim(f, cx)?;
    let gap = m.px(12.);
    let w = m.px(520.).min(m.w as i32 - 2 * m.pad);
    let pad = m.px(22.);
    let side = m.px(132.);
    let tb_gap = m.px(16.);
    let tx_w = w - 2 * pad - side - tb_gap;
    let lead_size = tpx(m, 17.);
    let lead = style(Face::Semibold, lead_size, cx.theme.text);
    let lead_pitch = (17. * 1.3 * m.scale).round() as i32;
    let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
    let small_pitch = (14. * 1.25 * m.scale).round() as i32;
    let mono = style(Face::Mono, m.small_px, cx.theme.text_secondary);
    let lead_lines = lines(f, &cx.t("player.spotify.terms_text"), lead, tx_w, 4);
    let small_lines = lines(f, &cx.t("player.spotify.terms_read"), small, tx_w, 3);
    let url_lines = lines(f, TERMS_SHOWN, mono, tx_w, 2);
    let tx_h = lead_pitch * lead_lines.len() as i32
        + m.px(8.)
        + small_pitch * small_lines.len() as i32
        + m.px(8.)
        + small_pitch * url_lines.len() as i32;
    let tb_h = side.max(tx_h);
    let h = dialog_head_h(cx, gap) + tb_h + m.px(20.);
    let rect = Rect::new(
        (m.w as i32 - w) / 2,
        (m.h as i32 - h) / 2,
        w as u32,
        h as u32,
    );
    ui::dialog_base(f, cx, rect)?;
    let y = dialog_head(f, cx, rect, &cx.t("player.hint.spotify_terms"), gap)?;
    let qr_rect = Rect::new(
        rect.x() + pad,
        y + (tb_h - side) / 2,
        side as u32,
        side as u32,
    );
    qr(f, cx, TERMS_URL, qr_rect)?;
    let tx = rect.x() + pad + side + tb_gap;
    let mut ty = y + (tb_h - tx_h) / 2;
    ty = draw_lines(
        f,
        &lead_lines,
        lead,
        (tx, ty),
        tx_w,
        lead_pitch,
        Align::Left,
    )?;
    ty += m.px(8.);
    ty = draw_lines(
        f,
        &small_lines,
        small,
        (tx, ty),
        tx_w,
        small_pitch,
        Align::Left,
    )?;
    ty += m.px(8.);
    draw_lines(
        f,
        &url_lines,
        mono,
        (tx, ty),
        tx_w,
        small_pitch,
        Align::Left,
    )?;
    chrome::footer_with(f, cx, TERMS_HINTS, false)
}

/// "9 mar 2027" (UTC day, the month's short name).
pub(crate) fn date(cx: &Cx, t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, mo, d) = civil(secs / 86_400);
    cx.i18n.format(
        "player.spotify.date",
        &[
            ("day", &d.to_string()),
            ("month", &cx.t(&format!("datetime.short_{mo}"))),
            ("year", &y.to_string()),
        ],
    )
}

/// "vale até 9 mar 2027".
pub(crate) fn valid_until(cx: &Cx, t: SystemTime) -> String {
    cx.i18n
        .format("player.spotify.valid_until", &[("date", &date(cx, t))])
}

/// Year, month and day of a day count from 1970-01-01 (Howard Hinnant's
/// `civil_from_days`).
pub(crate) fn civil(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::civil;

    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        // 9 March 2027.
        assert_eq!(civil(20_886), (2027, 3, 9));
        assert_eq!(civil(19_782), (2024, 2, 29));
    }
}

/// What [`phone_key`] draws: S31b's QR, steps, address and PIN, and S10m's
/// "ou digite aqui" line.
pub(crate) struct PhoneKey<'a> {
    pub url: &'a str,
    pub address: &'a str,
    pub pin: &'a str,
    pub title: String,
    pub steps: [String; 3],
    /// S10m: the line with the Y glyph (typing the key on the console).
    pub or_type: Option<String>,
    /// The spinner's words and its frame; None under a dialog.
    pub waiting: Option<(String, u32)>,
}

/// s31b and s10m: the QR at the left (above on a square screen), the
/// title, the three steps, the address and the PIN, centred in `top` to
/// `bottom`.
pub(crate) fn phone_key(
    f: &mut Frame,
    cx: &Cx,
    (top, bottom): (i32, i32),
    k: &PhoneKey,
) -> Result<(), String> {
    let m = &cx.m;
    let square = m.class == Class::Square;
    let side = m.px(176.);
    let gap = m.px(22.);
    let full = m.w as i32 - 2 * m.pad;
    let in_w = if square { full } else { full - side - gap };
    let li_st = style(Face::Regular, m.hint_px, cx.theme.text);
    let li_pitch = (15. * 1.3 * m.scale).round() as i32;
    let d = m.px(22.);
    let li_w = in_w - d - m.px(10.);
    let items: Vec<Vec<String>> = k
        .steps
        .iter()
        .map(|t| lines(f, t, li_st, li_w, 3))
        .collect();
    let li_h: Vec<i32> = items
        .iter()
        .map(|l| (li_pitch * l.len() as i32).max(d))
        .collect();
    let (h1_h, caps_h) = (m.px(25.), (14. * 1.25 * m.scale).round() as i32);
    let addr_h = caps_h + m.px(2.) + (18. * 1.25 * m.scale).round() as i32;
    let pin_h = caps_h + m.px(2.) + (26. * 1.25 * m.scale).round() as i32;
    let info_h = addr_h.max(pin_h);
    let ol_h = li_h.iter().sum::<i32>() + 2 * m.px(7.);
    let mut in_h = h1_h + m.px(8.) + ol_h + m.px(8.) + m.px(2.) + info_h;
    // "ou digite aqui": the Y glyph and its words, 8 below the PIN.
    let or_h = (m.key_h.max(m.glyph)).max((15. * 1.25 * m.scale).round() as i32);
    if k.or_type.is_some() {
        in_h += m.px(8.) + or_h;
    }
    if k.waiting.is_some() {
        in_h += m.px(8.) + d;
    }
    let (qr_rect, in_x, mut y) = if square {
        let total = side + gap + in_h;
        let y0 = (top + bottom - total) / 2;
        (
            Rect::new((m.w as i32 - side) / 2, y0, side as u32, side as u32),
            m.pad,
            y0 + side + gap,
        )
    } else {
        let mid = (top + bottom) / 2;
        (
            Rect::new(m.pad, mid - side / 2, side as u32, side as u32),
            m.pad + side + gap,
            mid - in_h / 2,
        )
    };
    if k.url.is_empty() {
        f.fill(qr_rect, 16. * m.scale, white(0xFF))?;
    } else {
        qr(f, cx, k.url, qr_rect)?;
    }
    text_at(f, &k.title, h1(cx), in_x, y + h1_h / 2, in_w, Align::Left)?;
    y += h1_h + m.px(8.);
    for (n, (ls, h)) in items.iter().zip(&li_h).enumerate() {
        if n > 0 {
            y += m.px(7.);
        }
        let first_mid = y + li_pitch.max(d) / 2;
        let circle = Rect::new(in_x, y + (li_pitch.max(d) - d) / 2, d as u32, d as u32);
        f.fill(circle, d as f32 / 2., white(0x1F))?;
        text_at(
            f,
            &(n + 1).to_string(),
            style(Face::Semibold, m.small_px, cx.theme.text),
            in_x,
            first_mid,
            d,
            Align::Center,
        )?;
        draw_lines(
            f,
            ls,
            li_st,
            (in_x + d + m.px(10.), y + (li_pitch.max(d) - li_pitch) / 2),
            li_w,
            li_pitch,
            Align::Left,
        )?;
        y += h;
    }
    y += m.px(8.) + m.px(2.);
    // The address and the PIN, side by side, centred on each other.
    let cap = caps(cx);
    let addr_label = cx.t("player.spotify.address").to_uppercase();
    let pin_label = cx.t("player.spotify.pin").to_uppercase();
    let addr_st = style(Face::Mono, tpx(m, 18.), cx.theme.text);
    let pin_size = tpx(m, 26.);
    let pin_st = Style {
        face: Face::MonoMedium,
        size: pin_size,
        color: cx.theme.text,
        tracking: (0.08 * f32::from(pin_size) * 64.).round() as i16,
    };
    let addr_w = (f.measure(k.address, addr_st) as i32).max(f.measure(&addr_label, cap) as i32);
    let mut x = in_x;
    for (label, value, st, h, w) in [
        (&addr_label, k.address, addr_st, addr_h, addr_w),
        (&pin_label, k.pin, pin_st, pin_h, in_w - addr_w - m.px(14.)),
    ] {
        let y0 = y + (info_h - h) / 2;
        text_at(f, label, cap, x, y0 + caps_h / 2, w, Align::Left)?;
        let vh = h - caps_h - m.px(2.);
        text_at(
            f,
            value,
            st,
            x,
            y0 + caps_h + m.px(2.) + vh / 2,
            w,
            Align::Left,
        )?;
        x += addr_w + m.px(14.);
    }
    y += info_h;
    if let Some(text) = &k.or_type {
        y += m.px(8.);
        let mid = y + or_h / 2;
        crate::chrome::glyph_keyed(f, cx, Hint::Y, in_x, mid, false, m.key_h)?;
        let tx = in_x + m.glyph + m.px(8.);
        text_at(f, text, sub(cx), tx, mid, in_w - (tx - in_x), Align::Left)?;
        y += or_h;
    }
    if let Some((text, frame)) = &k.waiting {
        y += m.px(8.);
        spinner(f, cx, in_x, y + d / 2, *frame)?;
        let w = in_w - d - m.gap;
        text_at(
            f,
            text,
            sub(cx),
            in_x + d + m.gap,
            y + d / 2,
            w,
            Align::Left,
        )?;
    }
    Ok(())
}

/// s31c and s10m's keyboard: the key's tile with `title` and `text`, the
/// field with its counter, the keyboard (Mode::Key), START saves.
pub(crate) fn key_keyboard(
    f: &mut Frame,
    cx: &Cx,
    kb: &Keyboard,
    title: &str,
    text: &str,
) -> Result<(), String> {
    key_keyboard_with(
        f,
        cx,
        kb,
        title,
        text,
        &KeyLook {
            tile: rgb(0xFF, 0x9F, 0x0A),
            counter: true,
            submit: cx.t("player.hint.save"),
        },
    )
}

/// What differs between the key screens' keyboards: the tile's colour,
/// the field's counter (S18c has none) and the submit key's words.
pub(crate) struct KeyLook {
    pub tile: Rgba,
    pub counter: bool,
    pub submit: String,
}

/// [`key_keyboard`] as `look` says.
pub(crate) fn key_keyboard_with(
    f: &mut Frame,
    cx: &Cx,
    kb: &Keyboard,
    title: &str,
    text: &str,
    look: &KeyLook,
) -> Result<(), String> {
    let m = &cx.m;
    let bottom = bottom(cx) - m.px(4.);
    let kb_top = screens::search::keyboard_sized(f, cx, kb, bottom, &look.submit, m.px(34.))?;
    // The field (`.field`, 40), 10 above the keys.
    let field_h = m.px(40.);
    let fy = kb_top - m.px(10.) - field_h;
    let field = Rect::new(m.pad, fy, (m.w as i32 - 2 * m.pad) as u32, field_h as u32);
    let radius = f.radius(field, field_h as f32 / 2.);
    f.fill(field, radius, BLACK.with_alpha(0x66))?;
    f.shapes.ring(
        f.canvas,
        field,
        radius,
        m.px(2.) as f32,
        cx.theme.highlight_bg,
    )?;
    let mid = fy + field_h / 2;
    let right = field.right() - m.px(14.);
    let mut cw = 0;
    if look.counter {
        let count = kb.text().chars().count();
        let counter = cx.i18n.plural(
            "player.spotify.kb_count",
            count as f64,
            &[("count", &count.to_string())],
        );
        let cst = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        cw = f.measure(&counter, cst) as i32;
        text_at(f, &counter, cst, right - cw, mid, cw + 1, Align::Left)?;
    }
    let st = style(Face::Mono, tpx(m, 17.), cx.theme.text);
    let x = m.pad + m.px(14.);
    let room = right - cw - m.px(10.) - x - m.px(10.);
    // A long key shows its end (what is being typed).
    let mut shown = kb.text();
    while !shown.is_empty() && f.measure(shown, st) as i32 > room.max(0) {
        let mut cut = shown.char_indices().skip(1);
        shown = cut.next().map_or("", |(i, _)| &shown[i..]);
    }
    let tw = f.measure(shown, st) as i32;
    let mut cx_ = x;
    if !shown.is_empty() {
        text_at(f, shown, st, x, mid, tw + 1, Align::Left)?;
        cx_ += tw + m.px(8.);
    }
    f.fill(
        Rect::new(cx_, mid - m.px(10.), m.px(2.) as u32, m.px(20.) as u32),
        0.,
        cx.theme.highlight_bg,
    )?;
    // The head (`.hd`): the key's tile, its title and hint, 10 above.
    let tile = m.px(40.);
    let hy = fy - m.px(10.) - tile;
    let t = Rect::new(m.pad, hy, tile as u32, tile as u32);
    f.fill(t, 11. * m.scale, look.tile)?;
    let i = m.px(17.);
    f.svg(
        icons::KEY_ROUND,
        ui::square(t.center().x(), t.center().y(), i),
        white(0xFF),
    )?;
    let tx = m.pad + tile + m.px(12.);
    let tw = m.w as i32 - m.pad - tx;
    let h2 = style(Face::Semibold, tpx(m, 18.), cx.theme.text);
    let h2_h = (18. * 1.25 * m.scale).round() as i32;
    let sub_h = (15. * 1.25 * m.scale).round() as i32;
    let total = h2_h + m.px(2.) + sub_h;
    let ty = hy + (tile - total) / 2;
    text_at(f, title, h2, tx, ty + h2_h / 2, tw, Align::Left)?;
    text_at(
        f,
        text,
        sub(cx),
        tx,
        ty + h2_h + m.px(2.) + sub_h / 2,
        tw,
        Align::Left,
    )?;
    Ok(())
}
