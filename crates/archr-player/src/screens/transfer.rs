//! S19 (`s19-wifi-transfer`, plan 5 Task 13, F026, F143): Options ›
//! Transferir via Wi-Fi. While the screen is open the app serves the upload
//! page on the LAN (`transfer::TransferServer`, off the render thread); the
//! screen shows its QR (the address with the PIN after the `#`), the
//! address, the PIN and the last five files that came. A draws a new PIN,
//! B stops the server and goes back. Without a network the screen says
//! "Conecte o Wi-Fi" (S33n's look) and A tries again; with no upload for
//! 30 minutes the server stops, the screen says so and A starts it again.
use crate::app::{Cx, Frame};
use crate::chrome::{self, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::files::size_text;
use crate::screens::icons;
use crate::screens::spotify::{
    btn_w, button, caps, draw_lines, h1, lines, qr, sub, text_at, tpx, Btn,
};
use crate::screens::ui::{self, Icon, Lead, Row};
use crate::transfer::{Transfer, TransferEvent, RECEIVED_SHOWN};
use archr_ui::kit::{Align, Face, Style};
use sdl2::rect::Rect;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Where uploads go.
pub const ROMS: &str = "/storage/roms";
/// How often the screen looks at what the server saw.
const LOOK: Duration = Duration::from_millis(250);

const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.new_pin"),
    (Hint::B, "player.hint.stop"),
];
const PAUSED_HINTS: &[(Hint, &str)] = &[(Hint::B, "player.hint.back")];
const RETRY_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.retry"),
    (Hint::B, "player.hint.back"),
];

/// What the screen shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Running,
    /// No page could start (no network).
    NoNetwork,
    /// The server stopped by itself (idle).
    Stopped,
    /// Too many wrong PINs: the server answers 403 until the screen is
    /// opened again (A does not re-arm it; leaving and coming back does).
    Paused,
}

/// One file that came.
struct Got {
    name: String,
    bytes: u64,
}

pub struct TransferScreen {
    page: Option<Box<dyn Transfer>>,
    state: State,
    url: String,
    address: String,
    pin: String,
    /// Newest first, at most `RECEIVED_SHOWN`.
    got: Vec<Got>,
    dirty: bool,
}

impl TransferScreen {
    pub fn new(cx: &mut Cx) -> Self {
        let mut s = TransferScreen {
            page: None,
            state: State::NoNetwork,
            url: String::new(),
            address: String::new(),
            pin: String::new(),
            got: Vec::new(),
            dirty: true,
        };
        s.start(cx);
        s
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The PIN as shown ("482 917").
    pub fn pin(&self) -> &str {
        &self.pin
    }

    /// The names listed, newest first.
    pub fn received(&self) -> Vec<&str> {
        self.got.iter().map(|g| g.name.as_str()).collect()
    }

    fn start(&mut self, cx: &mut Cx) {
        self.page = None;
        self.dirty = true;
        let roms: PathBuf = cx.at(ROMS);
        match (cx.transfer)(cx.i18n.language(), &roms) {
            Ok(page) => {
                self.url = page.url();
                self.address = format!("http://{}", page.address());
                self.pin = page.pin();
                self.page = Some(page);
                self.state = State::Running;
            }
            Err(e) => {
                log::warn!("Archer Player: Wi-Fi Transfer: {e}");
                self.state = State::NoNetwork;
            }
        }
    }

    fn stopped(&mut self) {
        self.page = None;
        self.state = State::Stopped;
        self.dirty = true;
    }
}

impl Screen for TransferScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S19
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::A if self.state == State::Paused => {}
            Button::A => match self.page.as_mut() {
                Some(page) => self.pin = page.new_pin(),
                None => self.start(cx),
            },
            Button::B => {
                // The port closes before the screen goes.
                self.page = None;
                return Nav::Pop;
            }
            _ => {}
        }
        Nav::Stay
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let Some(page) = self.page.as_mut() else {
            return Nav::Stay;
        };
        let mut stopped = false;
        for e in page.poll() {
            self.dirty = true;
            match e {
                TransferEvent::Received { name, bytes, .. } => {
                    self.got.insert(0, Got { name, bytes });
                    self.got.truncate(RECEIVED_SHOWN);
                }
                TransferEvent::NewPin(p) => {
                    self.pin = p;
                    cx.say(cx.t("player.transfer.wrong_pin"));
                }
                TransferEvent::WrongPin => cx.say(cx.t("player.transfer.wrong_pin")),
                TransferEvent::Refused { name, .. } => cx.say(
                    cx.i18n
                        .format("player.transfer.refused", &[("name", &name)]),
                ),
                TransferEvent::Stopped => stopped = true,
                TransferEvent::Locked => self.state = State::Paused,
            }
        }
        if stopped || (!page.running() && self.state != State::Paused) {
            self.stopped();
        }
        Nav::Stay
    }

    fn wake_at(&self) -> Option<Instant> {
        self.page.is_some().then(|| Instant::now() + LOOK)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match self.state {
            State::Running => HINTS,
            State::Paused => PAUSED_HINTS,
            _ => RETRY_HINTS,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = &cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.title.options")),
            &cx.t("player.opt.wifi_transfer"),
        )?;
        chrome::footer(f, cx, self.hints())?;
        let area = (m.top_h, m.h as i32 - m.foot_h);
        match self.state {
            State::Running => self.draw_page(f, cx, area)?,
            State::NoNetwork => draw_notice(
                f,
                cx,
                area,
                "player.transfer.offline_title",
                "player.transfer.offline_text",
                true,
            )?,
            State::Paused => draw_notice(
                f,
                cx,
                area,
                "player.transfer.paused_title",
                "player.transfer.paused_text",
                false,
            )?,
            State::Stopped => draw_notice(
                f,
                cx,
                area,
                "player.transfer.stopped_title",
                "player.transfer.stopped_text",
                true,
            )?,
        }
        ui::toast(f, cx)
    }
}

/// The icon of a received file by its extension.
fn icon_of(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "aac" | "opus" | "wma" => icons::FILE_MUSIC,
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "ts" | "m4v" | "3gp" => icons::FILE_VIDEO,
        "jpg" | "jpeg" | "png" => icons::FILE_IMAGE,
        _ => icons::FILE_TEXT,
    }
}

impl TransferScreen {
    /// s19: the QR at the left (above on a square screen), the address, the
    /// PIN in its ring and the list of what came, centred in `area`.
    fn draw_page(&self, f: &mut Frame, cx: &Cx, (top, bottom): (i32, i32)) -> Result<(), String> {
        let m = &cx.m;
        let square = m.class == Class::Square;
        let side = m.px(190.);
        let gap = m.px(22.);
        let full = m.w as i32 - 2 * m.pad;
        let in_w = if square { full } else { full - side - gap };
        let in_x = if square { m.pad } else { m.pad + side + gap };
        let col_gap = m.px(8.);
        let line = |size: f32| (size * 1.25 * m.scale).round() as i32;
        let caps_h = line(14.);
        let addr_h = line(18.);
        let pin_size = tpx(m, 34.);
        let pin_h = line(34.);
        let row_h = m.px(40.);
        let pad = m.px(6.);
        // The list's height for `n` rows; as many as fit, at least one.
        let fixed = 3 * caps_h + addr_h + pin_h + 6 * col_gap;
        let avail = bottom - top - if square { side + gap } else { 0 };
        let shown = self.got.len().min(RECEIVED_SHOWN);
        let fit = ((avail - fixed - 2 * pad) / row_h).max(1) as usize;
        let rows = shown.max(1).min(fit);
        let group_h = 2 * pad + rows as i32 * row_h;
        let in_h = fixed + group_h;
        let (qr_rect, mut y) = if square {
            // Two auto rows share what is left over equally, each
            // centring its content (`.sq .wt`).
            let free = (bottom - top - side - gap - in_h).max(0);
            let row1 = side + free / 2;
            let row2 = in_h + free / 2;
            let qr_y = top + (row1 - side) / 2;
            let in_y = top + row1 + gap + (row2 - in_h) / 2;
            (
                Rect::new((m.w as i32 - side) / 2, qr_y, side as u32, side as u32),
                in_y,
            )
        } else {
            let mid = (top + bottom) / 2;
            (
                Rect::new(m.pad, mid - side / 2, side as u32, side as u32),
                mid - in_h / 2,
            )
        };
        qr(f, cx, &self.url, qr_rect)?;
        let cap = caps(cx);
        let mut label = |f: &mut Frame, key: &str, y: &mut i32| -> Result<(), String> {
            let t = cx.t(key).to_uppercase();
            text_at(f, &t, cap, in_x, *y + caps_h / 2, in_w, Align::Left)?;
            *y += caps_h + col_gap;
            Ok(())
        };
        label(f, "player.spotify.address", &mut y)?;
        let addr_st = style(Face::Mono, tpx(m, 18.), cx.theme.text);
        text_at(
            f,
            &self.address,
            addr_st,
            in_x,
            y + addr_h / 2,
            in_w,
            Align::Left,
        )?;
        y += addr_h + col_gap;
        // `.caps` after a gap of 4 more (`margin-top:4rem`).
        y += m.px(4.);
        label(f, "player.spotify.pin", &mut y)?;
        let pin_st = Style {
            face: Face::MonoMedium,
            size: pin_size,
            color: cx.theme.text,
            tracking: (0.08 * f32::from(pin_size) * 64.).round() as i16,
        };
        let pad_x = m.px(10.);
        let pin_w = f.measure(&self.pin, pin_st) as i32 + 2 * pad_x;
        let pin_rect = Rect::new(in_x, y, pin_w as u32, pin_h as u32);
        ui::ring(f, cx, pin_rect, m.px(12.) as f32, 2.)?;
        text_at(
            f,
            &self.pin,
            pin_st,
            in_x + pad_x,
            y + pin_h / 2,
            pin_w,
            Align::Left,
        )?;
        y += pin_h + col_gap;
        y += m.px(4.);
        label(f, "player.transfer.received", &mut y)?;
        let area = Rect::new(in_x, y, in_w as u32, group_h as u32);
        f.panel(area, m.r_card, (white(0x0D), white(0x14), None))?;
        let (x, w) = (area.x() + pad, in_w - 2 * pad);
        let mut ry = area.y() + pad;
        if self.got.is_empty() {
            let text = cx.t("player.transfer.empty");
            let mut row = Row::new(&text);
            row.dim = true;
            ui::row(f, cx, Rect::new(x, ry, w as u32, row_h as u32), &row)?;
            return Ok(());
        }
        for (n, g) in self.got.iter().take(rows).enumerate() {
            if n > 0 {
                f.fill(
                    Rect::new(x + m.px(12.), ry - 1, (w - 2 * m.px(12.)).max(1) as u32, 1),
                    0.,
                    white(0x14),
                )?;
            }
            let size = size_text(cx, g.bytes);
            let mut row = Row::new(&g.name);
            row.lead = Lead::Glyph(Icon::Svg(icon_of(&g.name)));
            row.value = Some(&size);
            ui::row(f, cx, Rect::new(x, ry, w as u32, row_h as u32), &row)?;
            ry += row_h;
        }
        Ok(())
    }
}

/// S33n's look without Spotify's mark: the wifi-off tile, the title, the
/// words and "Tentar de novo".
fn draw_notice(
    f: &mut Frame,
    cx: &Cx,
    (top, bottom): (i32, i32),
    title: &str,
    body: &str,
    retry: bool,
) -> Result<(), String> {
    let m = &cx.m;
    let width = m.px(440.).min(m.w as i32 - 2 * m.pad);
    let gap = m.px(8.);
    let sub_st = sub(cx);
    let pitch = m.px(19.);
    let text = lines(f, &cx.t(body), sub_st, width, 3);
    let (ic, h1_h, btn_h) = (m.px(56.), m.px(25.), m.px(40.));
    let btn_h = if retry { btn_h } else { 0 };
    let total = ic
        + gap
        + h1_h
        + gap
        + pitch * text.len() as i32
        + if retry { gap + m.px(6.) + btn_h } else { 0 };
    let cxm = m.w as i32 / 2;
    let mut y = (top + bottom - total) / 2;
    f.fill(ui::square(cxm, y + ic / 2, ic), ic as f32 / 2., white(0x1F))?;
    f.svg(
        icons::WIFI_OFF,
        ui::square(cxm, y + ic / 2, m.px(28.)),
        cx.theme.text_secondary,
    )?;
    y += ic + gap;
    text_at(
        f,
        &cx.t(title),
        h1(cx),
        m.pad,
        y + h1_h / 2,
        m.w as i32 - 2 * m.pad,
        Align::Center,
    )?;
    y += h1_h + gap;
    y = draw_lines(
        f,
        &text,
        sub_st,
        (cxm - width / 2, y),
        width,
        pitch,
        Align::Center,
    )?;
    if !retry {
        return Ok(());
    }
    y += gap + m.px(6.);
    let label = cx.t("player.hint.retry");
    let b = Btn {
        label: &label,
        before: Some(Icon::Svg(icons::REFRESH_CW)),
        after: None,
        primary: true,
        focus: true,
    };
    let bw = btn_w(f, cx, &b);
    button(f, cx, &b, cxm - bw / 2, y + btn_h / 2)?;
    Ok(())
}
