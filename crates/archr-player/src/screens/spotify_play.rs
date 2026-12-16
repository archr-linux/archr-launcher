//! Spotify once it is set up (plan 4, Task 7; `spotify.js`, s32a-s32c,
//! s34c-s34e): one screen whose id follows the daemon's Spotify state.
//! S32a waits for a phone to pick the console (X renames it, S32c),
//! S32b plays here (START/A pause, L1/R1 track, Left/Right ±10 s, X
//! Soloist's queue in S08c's look), S34c shows a new Soloist build
//! downloading, S34d no internet (A starts Soloist again), S34e the
//! account playing on another device (A "Tocar aqui"). SELECT opens
//! Opções › Spotify (S10k). An account error (S34a, S34b) opens the setup
//! over it; Spotify forgotten (S10k) turns the tab back into S30a.
//!
//! Spotify's rules (the mock-ups' header): the covers whole, never
//! cropped, covered or recoloured, 8 px corners, on the plain background
//! (no wash); Spotify's logo beside its metadata.
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, style, white};
use crate::layout::{Class, Metrics};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::icons;
use crate::screens::music::{
    bar, spread, tracking, transport, Col, Transport, ARTIST_H, CAPS_H, TIMES_H, TITLE_H,
};
use crate::screens::radio::{SPIN_EVERY, SPIN_FRAMES};
use crate::screens::spotify::{
    btn_w, button, date, draw_lines, draw_rows, group, group_h, h1, lines, logo, logo_w, pill,
    pill_w, rgb, root, spinner, sub, text_at, tpx, valid_until, Btn, Line, SetupView, GREEN,
};
use crate::screens::ui::{self, Icon, Lead, Row, Scroll};
use crate::screens::{self, Open};
use crate::spotify;
use archr_player_proto::{Command, Kind, Snapshot, SpotifyError, SpotifyInfo, SpotifyState};
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Align, Face, Keyboard, Rgba, Style};
use sdl2::rect::Rect;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Longest console name S32c takes (the mock-up's "13 de 32").
pub const MAX_NAME: usize = 32;

/// The screen for Spotify's `info`: waiting (S32a), playing here (S32b),
/// on another device (S34e), a build downloading (S34c), offline (S34d).
/// Starting, off and Soloist's failures wait on S32a, saying why;
/// `playing_here`: this console plays Spotify (the 2 s the daemon holds a
/// takeover back).
pub fn spotify_screen_for(info: &SpotifyInfo, playing_here: bool) -> ScreenId {
    match info.state {
        SpotifyState::Active => ScreenId::S32b,
        SpotifyState::Elsewhere if playing_here => ScreenId::S32b,
        SpotifyState::Elsewhere => ScreenId::S34e,
        SpotifyState::Renewing { .. } => ScreenId::S34c,
        SpotifyState::Offline => ScreenId::S34d,
        _ => ScreenId::S32a,
    }
}

/// The Spotify screen of the daemon's state now (S32a before it said
/// anything).
pub fn screen_of(cx: &Cx) -> ScreenId {
    match info_of(cx) {
        Some(i) => spotify_screen_for(i, playing_here(cx.now_playing.as_ref())),
        None => ScreenId::S32a,
    }
}

fn info_of(cx: &Cx) -> Option<&SpotifyInfo> {
    cx.now_playing.as_ref()?.spotify.as_ref()
}

fn playing_here(snap: Option<&Snapshot>) -> bool {
    snap.is_some_and(|s| s.kind == Some(Kind::Spotify) && s.playing)
}

/// S34c's percent, while a build downloads.
pub fn renew_pct(info: &SpotifyInfo) -> Option<u8> {
    match info.state {
        SpotifyState::Renewing { pct } => Some(pct.min(100)),
        _ => None,
    }
}

/// Soloist's queue as S32b's X lists it: title and artist.
pub fn queue_rows(info: &SpotifyInfo) -> Vec<(String, String)> {
    info.queue
        .iter()
        .map(|i| {
            (
                i.title.clone().unwrap_or_default(),
                i.artist.clone().unwrap_or_default(),
            )
        })
        .collect()
}

/// A cover of `pic` pixels fitted whole in `area`, centred, its aspect
/// kept (Spotify's rule: never cropped).
pub fn fit_cover((pw, ph): (u32, u32), area: Rect) -> Rect {
    let (aw, ah) = (area.width().max(1), area.height().max(1));
    let (pw, ph) = (u64::from(pw.max(1)), u64::from(ph.max(1)));
    let (w, h) = if pw * u64::from(ah) >= ph * u64::from(aw) {
        (aw, ((u64::from(aw) * ph + pw / 2) / pw).max(1) as u32)
    } else {
        (((u64::from(ah) * pw + ph / 2) / ph).max(1) as u32, ah)
    };
    let c = area.center();
    Rect::from_center(c, w, h)
}

/// The covers' corners: 8 reference px (`.spc`).
pub fn cover_radius(m: &Metrics) -> f32 {
    8. * m.scale
}

/// What a screen shows the user while Spotify is set up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Wait,
    Now,
    Renew,
    Offline,
    Elsewhere,
}

impl View {
    fn of(id: ScreenId) -> Self {
        match id {
            ScreenId::S32b => View::Now,
            ScreenId::S34c => View::Renew,
            ScreenId::S34d => View::Offline,
            ScreenId::S34e => View::Elsewhere,
            _ => View::Wait,
        }
    }

    fn id(self) -> ScreenId {
        match self {
            View::Wait => ScreenId::S32a,
            View::Now => ScreenId::S32b,
            View::Renew => ScreenId::S34c,
            View::Offline => ScreenId::S34d,
            View::Elsewhere => ScreenId::S34e,
        }
    }
}

/// `controls.js`, `spWait`.
const WAIT_HINTS: &[(Hint, &str)] = &[
    (Hint::Y, "player.hint.library"),
    (Hint::X, "player.hint.rename"),
    (Hint::B, "player.hint.back"),
];
/// `spMusic`.
const NOW_HINTS: &[(Hint, &str)] = &[
    (Hint::Start, "player.hint.pause"),
    (Hint::L1R1, "player.hint.track"),
    (Hint::X, "player.hint.queue"),
    (Hint::Y, "player.hint.library"),
    (Hint::B, "player.hint.back"),
];
/// S32b's X: Soloist's queue (no mock-up of its own: S08c's look).
const QUEUE_HINTS: &[(Hint, &str)] = &[
    (Hint::UD, "player.hint.scroll"),
    (Hint::X, "player.hint.player"),
    (Hint::B, "player.hint.back"),
];
/// `progress`.
const RENEW_HINTS: &[(Hint, &str)] = &[(Hint::B, "player.hint.cancel")];
/// `spOffline`.
const OFFLINE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.retry"),
    (Hint::B, "player.hint.back"),
];
/// `spElsewhere`.
const ELSEWHERE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play_here"),
    (Hint::Y, "player.hint.library"),
    (Hint::B, "player.hint.back"),
];
/// `spName`.
const NAME_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::Start, "player.hint.save"),
    (Hint::B, "player.hint.back"),
];

/// What is drawn, compared with each new state (a redraw only when it
/// differs).
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown {
    info: Option<SpotifyInfo>,
    title: Option<String>,
    artist: Option<String>,
    playing: bool,
    volume: u8,
    shuffle: bool,
    repeat: Option<archr_player_proto::Repeat>,
    /// Whole seconds played and the length.
    at: (u32, Option<u32>),
}

impl Shown {
    fn of(s: Option<&Snapshot>) -> Self {
        let Some(s) = s else {
            return Shown::default();
        };
        let item = s.item.as_ref();
        Shown {
            info: s.spotify.clone(),
            title: item.and_then(|i| i.title.clone()),
            artist: item.and_then(|i| i.artist.clone()),
            playing: s.playing,
            volume: s.volume,
            shuffle: s.shuffle,
            repeat: Some(s.repeat),
            at: (
                s.pos.max(0.).floor() as u32,
                s.dur.map(|d| d.max(0.).round() as u32),
            ),
        }
    }
}

/// Spotify set up: S32a, S32b, S34c, S34d, S34e and S32c.
pub struct SpotifyPlayer {
    view: View,
    /// S32c's keyboard while it is open.
    rename: Option<Keyboard>,
    /// S32c opened on its own (`--screen s32c`, S10k's Nome no Spotify):
    /// B and Salvar close the screen.
    rename_only: bool,
    /// S32b's X: the queue instead of the transport.
    queue: bool,
    queue_scroll: Scroll,
    shown: Shown,
    /// The account error last seen: S34a/S34b once per change.
    seen: Option<SpotifyError>,
    spin_from: Instant,
    frame: u32,
    dirty: bool,
}

impl SpotifyPlayer {
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let mut s = SpotifyPlayer {
            view: View::of(id),
            rename: None,
            rename_only: false,
            queue: false,
            queue_scroll: Scroll::default(),
            shown: Shown::default(),
            seen: account_error(cx),
            spin_from: Instant::now(),
            frame: 0,
            dirty: true,
        };
        s.follow(cx);
        if id == ScreenId::S32c {
            s.open_rename(cx);
            s.rename_only = true;
        }
        s
    }

    /// The view of the daemon's state; true when something drawn changed.
    fn follow(&mut self, cx: &Cx) -> bool {
        let view = match info_of(cx) {
            Some(i) => View::of(spotify_screen_for(i, playing_here(cx.now_playing.as_ref()))),
            None => self.view,
        };
        let shown = Shown::of(cx.now_playing.as_ref());
        let changed = view != self.view || shown != self.shown;
        if view != self.view {
            self.queue = false;
        }
        self.view = view;
        self.shown = shown;
        self.dirty |= changed;
        changed
    }

    fn device(&self, cx: &Cx) -> String {
        self.shown
            .info
            .as_ref()
            .map(|i| i.device.clone())
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| archr_playerd::spotify::supervisor::device_name(&root(cx)))
    }

    fn open_rename(&mut self, cx: &Cx) {
        let mut kb = Keyboard::new(Mode::Name, self.device(cx));
        kb.max = MAX_NAME;
        self.rename = Some(kb);
    }

    /// S32c closes: back to the state's screen, or the screen closes.
    fn close_rename(&mut self) -> Nav {
        self.rename = None;
        if self.rename_only {
            Nav::Pop
        } else {
            Nav::Stay
        }
    }

    fn rename_input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let Some(kb) = self.rename.as_mut() else {
            return Nav::Stay;
        };
        let typed = match b {
            Button::B => return self.close_rename(),
            Button::X => {
                kb.handle(Button::Y);
                return Nav::Stay;
            }
            Button::Y | Button::Select => return Nav::Stay,
            // Blank is said, not ignored (the keyboard submits nothing empty).
            Button::Start => Some(kb.text().to_owned()),
            Button::A => {
                let (r, c) = kb.selected();
                if kb.rows()[r][c] == archr_ui::keyboard::Key::Reset {
                    let name = archr_playerd::spotify::supervisor::default_name();
                    *kb = Keyboard::new(Mode::Name, name);
                    kb.max = MAX_NAME;
                    // The focus stays on Padrão.
                    for _ in 0..r {
                        kb.handle(Button::Down);
                    }
                    for _ in 0..c {
                        kb.handle(Button::Right);
                    }
                    return Nav::Stay;
                }
                kb.handle(b)
            }
            b => kb.handle(b),
        };
        let Some(name) = typed else {
            return Nav::Stay;
        };
        let name = name.trim().to_owned();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            cx.say(cx.t("player.spotify.name_blank"));
            return Nav::Stay;
        }
        screens::command(cx, Command::SpotifyRename { name });
        self.close_rename()
    }

    /// The account's library (S33a), or linking it (S33d).
    fn library(cx: &mut Cx) -> Nav {
        if spotify::webapi::linked(&root(cx)) {
            Nav::Replace(ScreenId::S33a)
        } else {
            Nav::Replace(ScreenId::S33d)
        }
    }
}

/// The account error the snapshot reports (S34a, S34b).
fn account_error(cx: &Cx) -> Option<SpotifyError> {
    match info_of(cx)?.state {
        SpotifyState::Failed {
            error: e @ (SpotifyError::NoPremium | SpotifyError::BadKey),
        } => Some(e),
        _ => None,
    }
}

impl Screen for SpotifyPlayer {
    fn id(&self) -> ScreenId {
        if self.rename.is_some() {
            ScreenId::S32c
        } else {
            self.view.id()
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.rename.is_some() {
            return self.rename_input(b, cx);
        }
        if self.queue {
            let len = info_of(cx).map_or(0, |i| i.queue.len());
            match b {
                Button::Up => {
                    self.queue_scroll.step(len, -1);
                }
                Button::Down => {
                    self.queue_scroll.step(len, 1);
                }
                Button::X | Button::B => self.queue = false,
                Button::Start => screens::command(cx, Command::Toggle),
                Button::L => screens::command(cx, Command::Prev),
                Button::R => screens::command(cx, Command::Next),
                _ => {}
            }
            return Nav::Stay;
        }
        match (self.view, b) {
            (View::Wait, Button::X) => self.open_rename(cx),
            (View::Wait | View::Now, Button::Select) => return Nav::Push(ScreenId::S10k),
            (View::Wait | View::Now | View::Elsewhere, Button::Y) => return Self::library(cx),
            (View::Now, Button::Start | Button::A) => screens::command(cx, Command::Toggle),
            (View::Now, Button::L) => screens::command(cx, Command::Prev),
            (View::Now, Button::R) => screens::command(cx, Command::Next),
            (View::Now, Button::Left | Button::Right) => {
                let secs = if b == Button::Left { -10. } else { 10. };
                screens::command(
                    cx,
                    Command::Seek {
                        secs,
                        relative: true,
                    },
                );
            }
            (View::Now, Button::X) => {
                self.queue = true;
                self.queue_scroll = Scroll::default();
            }
            (View::Offline, Button::A) => screens::command(cx, Command::SpotifyEnable { on: true }),
            (View::Elsewhere, Button::A) => screens::command(cx, Command::SpotifyHere),
            (View::Offline | View::Elsewhere, Button::L) => {
                return screens::tab_step(cx, self.id(), -1)
            }
            (View::Offline | View::Elsewhere, Button::R) => {
                return screens::tab_step(cx, self.id(), 1)
            }
            (_, Button::B) => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        // Forgotten (S10k): the tab is S30a again.
        if self.rename.is_none() && !spotify::configured(&root(cx)) {
            return Nav::Replace(ScreenId::S30a);
        }
        let now = account_error(cx);
        if now != self.seen {
            self.seen = now;
            match now {
                Some(SpotifyError::NoPremium) => {
                    cx.pending = Some(Open::Spotify(SetupView::NoPremium));
                    return Nav::Push(ScreenId::S34a);
                }
                Some(SpotifyError::BadKey) => {
                    cx.pending = Some(Open::Spotify(SetupView::BadKey));
                    return Nav::Push(ScreenId::S34b);
                }
                _ => {}
            }
        }
        if self.view == View::Wait && self.rename.is_none() {
            let frame = (self.spin_from.elapsed().as_millis() / SPIN_EVERY.as_millis()) as u32
                % SPIN_FRAMES;
            if frame != self.frame {
                self.frame = frame;
                self.dirty = true;
            }
        }
        Nav::Stay
    }

    fn playback(&mut self, cx: &Cx) {
        self.follow(cx);
    }

    fn wake_at(&self) -> Option<Instant> {
        (self.view == View::Wait && self.rename.is_none()).then(|| Instant::now() + SPIN_EVERY)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.rename.is_some() {
            return NAME_HINTS;
        }
        match self.view {
            View::Wait => WAIT_HINTS,
            View::Now if self.queue => QUEUE_HINTS,
            View::Now => NOW_HINTS,
            View::Renew => RENEW_HINTS,
            View::Offline => OFFLINE_HINTS,
            View::Elsewhere => ELSEWHERE_HINTS,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.follow(cx);
        if let Some(kb) = &self.rename {
            chrome::top_bar(
                f,
                cx,
                Some(&cx.t("player.tab.spotify")),
                &cx.t("player.hint.rename"),
            )?;
            chrome::footer_with(f, cx, NAME_HINTS, false)?;
            draw_rename(f, cx, kb)?;
        } else if self.view == View::Offline {
            let (top, bottom) =
                ui::tab_chrome(f, cx, screens::tab_of(ScreenId::S30a), OFFLINE_HINTS)?;
            draw_offline(f, cx, (top, bottom))?;
        } else {
            let title = if self.view == View::Now {
                String::new()
            } else {
                cx.t("player.tab.spotify")
            };
            chrome::top_bar(f, cx, Some(&cx.t("player.title.library")), &title)?;
            chrome::footer_with(f, cx, self.hints(), false)?;
            match self.view {
                View::Wait => self.draw_wait(f, cx)?,
                View::Now | View::Elsewhere => self.draw_now(f, cx)?,
                View::Renew => self.draw_renew(f, cx)?,
                View::Offline => {}
            }
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
}

/// `.h2`: 18 semibold.
fn h2(cx: &Cx) -> Style {
    style(Face::Semibold, tpx(&cx.m, 18.), cx.theme.text)
}

/// The content's top and bottom under the top bar, over the footer.
fn content(cx: &Cx) -> (i32, i32) {
    (cx.m.top_h, cx.m.h as i32 - cx.m.foot_h)
}

impl SpotifyPlayer {
    /// What S32a's line under the steps says: waiting, or why not.
    fn status(&self, cx: &Cx) -> String {
        let key = match self.shown.info.as_ref().map(|i| i.state) {
            Some(SpotifyState::Starting | SpotifyState::Off | SpotifyState::NotInstalled) => {
                "player.spotify.starting"
            }
            Some(SpotifyState::Failed {
                error: SpotifyError::Crashed,
            }) => "player.spotify.crashed",
            Some(SpotifyState::Failed {
                error: SpotifyError::Download,
            }) => "player.spotify.renew_failed",
            Some(SpotifyState::Failed {
                error: SpotifyError::AccessDenied,
            }) => "player.spotify.access_denied",
            _ => "player.spotify.waiting",
        };
        cx.t(key)
    }

    /// s32a: the three steps and the waiting line; the console's card
    /// (beside them, above them on a square screen).
    fn draw_wait(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let (top, bottom) = content(cx);
        let square = m.class == Class::Square;
        let full = m.w as i32 - 2 * m.pad;
        let gap = m.px(20.);
        let card_w = if square { full } else { m.px(220.) };
        let in_w = if square { full } else { full - card_w - gap };
        let device = self.device(cx);
        // The steps' column (`.wt .in`, gap 10).
        let h1s = h1(cx);
        let h1_pitch = (22. * 1.15 * m.scale).round() as i32;
        let title = lines(f, &cx.t("player.spotify.wait_title"), h1s, in_w, 2);
        let li_st = style(Face::Regular, m.body_px, cx.theme.text);
        let li_pitch = (16. * 1.25 * m.scale).round() as i32;
        let d = m.px(24.);
        let li_w = in_w - d - m.px(10.);
        let mut items: Vec<Vec<String>> = ["wait_step1", "wait_step2"]
            .iter()
            .map(|k| lines(f, &cx.t(&format!("player.spotify.{k}")), li_st, li_w, 3))
            .collect();
        // Step 3 names the console in bold: one line.
        items.push(vec![String::new()]);
        let li_h: Vec<i32> = items
            .iter()
            .map(|l| (li_pitch * l.len() as i32).max(d))
            .collect();
        let status_h = m.px(22.);
        let in_h = h1_pitch * title.len() as i32
            + m.px(10.)
            + li_h.iter().sum::<i32>()
            + 2 * m.px(8.)
            + m.px(10.)
            + m.px(4.)
            + status_h;
        // The card (`.dev`).
        let (di, pad_v, pad_h) = if square {
            (m.px(56.), m.px(12.), m.px(16.))
        } else {
            (m.px(72.), m.px(18.), m.px(14.))
        };
        let h2_h = (18. * 1.25 * m.scale).round() as i32;
        let sub_h = (15. * 1.25 * m.scale).round() as i32;
        let logo_h = m.px(20.);
        let dc_h = h2_h + m.px(4.) + sub_h + m.px(4.) + logo_h;
        let card_h = if square {
            2 * pad_v + di.max(dc_h)
        } else {
            2 * pad_v + di + m.px(8.) + dc_h
        };
        let (card, in_x, in_y) = if square {
            let total = card_h + gap + in_h;
            let y0 = (top + bottom - total) / 2;
            (
                Rect::new(m.pad, y0, full as u32, card_h as u32),
                m.pad,
                y0 + card_h + gap,
            )
        } else {
            let mid = (top + bottom) / 2;
            (
                Rect::new(
                    m.pad + in_w + gap,
                    mid - card_h / 2,
                    card_w as u32,
                    card_h as u32,
                ),
                m.pad,
                mid - in_h / 2,
            )
        };
        // The card.
        f.panel(card, 22. * m.scale, glass(cx))?;
        let ready = cx.t("player.spotify.ready");
        let lw = logo_w(cx, 20.);
        if square {
            let dx = card.x() + pad_h;
            let dmid = card.center().y();
            f.fill(
                ui::square(dx + di / 2, dmid, di),
                di as f32 / 2.,
                white(0x1F),
            )?;
            f.svg(
                icons::SPEAKER,
                ui::square(dx + di / 2, dmid, m.px(26.)),
                cx.theme.text,
            )?;
            let tx = dx + di + m.px(9.);
            let tw = card.right() - pad_h - tx;
            let mut y = dmid - dc_h / 2;
            text_at(f, &device, h2(cx), tx, y + h2_h / 2, tw, Align::Left)?;
            y += h2_h + m.px(4.);
            text_at(f, &ready, sub(cx), tx, y + sub_h / 2, tw, Align::Left)?;
            y += sub_h + m.px(4.);
            logo(f, cx, tx, y + logo_h / 2, 20., GREEN)?;
        } else {
            let cxm = card.center().x();
            let tw = card.width() as i32 - 2 * pad_h;
            let tx = card.x() + pad_h;
            let mut y = card.y() + pad_v;
            f.fill(ui::square(cxm, y + di / 2, di), di as f32 / 2., white(0x1F))?;
            f.svg(
                icons::SPEAKER,
                ui::square(cxm, y + di / 2, m.px(34.)),
                cx.theme.text,
            )?;
            y += di + m.px(8.);
            text_at(f, &device, h2(cx), tx, y + h2_h / 2, tw, Align::Center)?;
            y += h2_h + m.px(4.);
            text_at(f, &ready, sub(cx), tx, y + sub_h / 2, tw, Align::Center)?;
            y += sub_h + m.px(4.);
            logo(f, cx, cxm - lw / 2, y + logo_h / 2, 20., GREEN)?;
        }
        // The steps.
        let mut y = draw_lines(f, &title, h1s, (in_x, in_y), in_w, h1_pitch, Align::Left)?;
        y += m.px(10.);
        for (n, (ls, h)) in items.iter().zip(&li_h).enumerate() {
            if n > 0 {
                y += m.px(8.);
            }
            let mid = y + h / 2;
            f.fill(ui::square(in_x + d / 2, mid, d), d as f32 / 2., white(0x1F))?;
            text_at(
                f,
                &(n + 1).to_string(),
                style(Face::Semibold, m.small_px, cx.theme.text),
                in_x,
                mid,
                d,
                Align::Center,
            )?;
            let tx = in_x + d + m.px(10.);
            if n == 2 {
                step_with_name(f, cx, &device, tx, mid, li_w)?;
            } else {
                draw_lines(
                    f,
                    ls,
                    li_st,
                    (tx, mid - li_pitch * ls.len() as i32 / 2),
                    li_w,
                    li_pitch,
                    Align::Left,
                )?;
            }
            y += h;
        }
        y += m.px(10.) + m.px(4.);
        let sd = m.px(22.);
        spinner(f, cx, in_x, y + status_h / 2, self.frame)?;
        text_at(
            f,
            &self.status(cx),
            sub(cx),
            in_x + sd + m.gap,
            y + status_h / 2,
            in_w - sd - m.gap,
            Align::Left,
        )?;
        Ok(())
    }

    /// s32b and s34e: the cover whole (8 px corners) and its column: the
    /// mark and where it plays, the album, the title, the artist, the
    /// progress, then the transport and the volume (S32b) or "Tocando em
    /// outro aparelho" and "Tocar aqui" (S34e). X on S32b: the queue in
    /// the column's place.
    fn draw_now(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let s = m.scale;
        let square = m.class == Class::Square;
        let here = self.view == View::Now;
        let snap = cx.now_playing.as_ref();
        let info = self.shown.info.clone();
        let album = snap
            .and_then(|s| s.item.as_ref())
            .and_then(|i| i.album.clone())
            .or_else(|| info.as_ref().and_then(|i| i.album.clone()))
            .filter(|a| !a.trim().is_empty());
        let caps_text = if here {
            album.map(|a| match info.as_ref().and_then(|i| i.year) {
                Some(y) => format!("{} · {y}", a.to_uppercase()),
                None => a.to_uppercase(),
            })
        } else {
            None
        };
        // The column's height (`.pl .info`, gap 6), reference px.
        let src_h = 20. + 2.;
        let mut info_h = src_h + 6. + TITLE_H + 6. + ARTIST_H + 6. + (8. + 6. + 6. + TIMES_H);
        if caps_text.is_some() {
            info_h += CAPS_H + 6.;
        }
        info_h += if here {
            6. + (6. + 56.) + 6. + (4. + 16.)
        } else {
            6. + (8. + 22.) + 6. + (6. + 40.)
        };
        let top = 52. * s;
        let bottom = m.h as f32 - 48. * s;
        let main_h = bottom - top;
        let px = |v: f32| v.round() as i32;
        let (art, info_x, info_w, info_y) = if square {
            let side = m.px(250.);
            let y0 = top + (main_h - (250. + 18.) * s - info_h * s) / 2.;
            (
                Rect::new((m.w as i32 - side) / 2, px(y0), side as u32, side as u32),
                m.pad,
                m.w as i32 - 2 * m.pad,
                y0 + 268. * s,
            )
        } else {
            let side = m.px(236.);
            let x = m.pad + side + m.px(20.);
            (
                Rect::new(
                    m.pad,
                    px(top + (main_h - 236. * s) / 2.),
                    side as u32,
                    side as u32,
                ),
                x,
                m.w as i32 - m.pad - x,
                top + (main_h - info_h * s) / 2.,
            )
        };
        // The cover, whole.
        let url = info.as_ref().and_then(|i| i.cover.clone());
        let radius = cover_radius(&m);
        let size = url
            .as_deref()
            .and_then(|u| f.art.get(u, art.width()))
            .map(|t| {
                let q = t.query();
                (q.width, q.height)
            });
        match size {
            Some(pic) => {
                let rect = fit_cover(pic, art);
                let r = f.radius(rect, radius);
                if let Some(texture) = url.as_deref().and_then(|u| f.art.get(u, art.width())) {
                    f.shapes
                        .cover(f.canvas, texture, rect, r, 255, [0., 0., 1., 1.])?;
                }
            }
            None => {
                f.fill(art, radius, cx.theme.surface_elevated)?;
                let c = art.center();
                f.svg(
                    icons::MUSIC,
                    ui::square(c.x(), c.y(), (art.width() as f32 * 0.38) as i32),
                    cx.theme.muted,
                )?;
            }
        }
        if self.queue && here {
            return self.draw_queue(f, cx, art);
        }
        let align = if square { Align::Center } else { Align::Left };
        let mut col = Col {
            y: info_y,
            scale: s,
        };
        let (x, w) = (info_x, info_w);
        // `.src`: the mark and "· no <device>".
        let (y, h) = col.take(20.);
        col.skip(2. + 6.);
        let mid = y + h / 2;
        let lw = logo_w(cx, 20.);
        let place = if here {
            Some(self.device(cx))
        } else {
            info.as_ref().and_then(|i| i.controller.clone())
        };
        let place = place.map(|p| {
            cx.i18n
                .format("player.spotify.on_device", &[("device", &p)])
        });
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let pw = place
            .as_deref()
            .map_or(0, |p| m.px(8.) + f.measure(p, small) as i32);
        let sx = if square { x + (w - lw - pw) / 2 } else { x };
        logo(f, cx, sx, mid, 20., GREEN)?;
        if let Some(p) = &place {
            let px0 = sx + lw + m.px(8.);
            text_at(f, p, small, px0, mid, (x + w - px0).max(1), Align::Left)?;
        }
        if let Some(c) = &caps_text {
            let size = tpx(&m, 14.);
            let st = Style {
                tracking: tracking(0.12, size),
                ..style(Face::Semibold, size, cx.theme.text_secondary)
            };
            let (y, h) = col.take(CAPS_H);
            f.text(c, st, Rect::new(x, y, w as u32, h as u32), align)?;
            col.skip(6.);
        }
        let size = tpx(&m, 28.);
        let st = Style {
            tracking: tracking(-0.022, size),
            ..style(Face::Bold, size, cx.theme.text)
        };
        let (y, h) = col.take(TITLE_H);
        let title = self.shown.title.clone().unwrap_or_default();
        f.text(&title, st, Rect::new(x, y, w as u32, h as u32), align)?;
        col.skip(6.);
        let st = style(Face::Regular, tpx(&m, 17.), cx.theme.text_secondary);
        let (y, h) = col.take(ARTIST_H);
        let artist = self.shown.artist.clone().unwrap_or_default();
        f.text(&artist, st, Rect::new(x, y, w as u32, h as u32), align)?;
        col.skip(6. + 8.);
        // The progress.
        let (elapsed, len) = self.shown.at;
        let (y, bh) = col.take(6.);
        let filled = match len.filter(|l| *l > 0) {
            Some(l) => (f64::from(elapsed.min(l)) / f64::from(l) * f64::from(w)).round() as i32,
            None => 0,
        };
        bar(
            f,
            cx,
            Rect::new(x, y, w.max(1) as u32, bh.max(1) as u32),
            filled,
        )?;
        col.skip(6.);
        let tst = style(Face::Regular, tpx(&m, 14.), cx.theme.text_secondary);
        let (ty, th) = col.take(TIMES_H);
        let half = (w / 2).max(1);
        text_at(
            f,
            &ui::duration(elapsed),
            tst,
            x,
            ty + th / 2,
            half,
            Align::Left,
        )?;
        let left = len
            .map(|l| format!("-{}", ui::duration(l.saturating_sub(elapsed))))
            .unwrap_or_default();
        text_at(f, &left, tst, x + w - half, ty + th / 2, half, Align::Right)?;
        col.skip(6.);
        if here {
            col.skip(6.);
            let (y, h) = col.take(56.);
            let mid = y + h / 2;
            let sizes = [40., 40., 56., 40., 40.].map(|v| m.px(v));
            let centers = if square {
                let total: i32 = sizes.iter().sum();
                let mut c0 = (m.w as i32 - total) / 2;
                sizes.map(|v| {
                    let c = c0 + v / 2;
                    c0 += v;
                    c
                })
            } else {
                spread(x, w, sizes)
            };
            transport(
                f,
                cx,
                mid,
                centers,
                (m.px(20.), m.px(26.)),
                Some(2),
                Transport {
                    playing: self.shown.playing,
                    shuffle: self.shown.shuffle,
                    repeat: self.shown.repeat,
                },
            )?;
            col.skip(6. + 4.);
            // `.vol`: the icon and the bar (stretched on a square screen).
            let icon = m.px(16.);
            let (y, h) = col.take(16.);
            let vmid = y + h / 2;
            f.icon(
                archr_ui::kit::Glyph::Sound,
                ui::square(x + icon / 2, vmid, icon),
                cx.theme.text_secondary,
            )?;
            let bx = x + icon + m.px(10.);
            let bw = x + w - bx;
            let volume = i32::from(self.shown.volume.min(100));
            bar(
                f,
                cx,
                Rect::new(bx, vmid - m.px(3.), bw.max(1) as u32, m.px(6.) as u32),
                bw * volume / 100,
            )?;
        } else {
            col.skip(8.);
            let (y, h) = col.take(22.);
            let label = cx.t("player.spotify.elsewhere");
            let ink = (white(0x1F), cx.theme.text);
            let pw = pill_w(f, cx, &label, true);
            let px0 = if square { x + (w - pw) / 2 } else { x };
            pill(
                f,
                cx,
                &label,
                Some(Icon::Svg(icons::SMARTPHONE)),
                ink,
                px0,
                y + h / 2,
            )?;
            col.skip(6. + 6.);
            let (y, h) = col.take(40.);
            let label = cx.t("player.hint.play_here");
            let b = Btn {
                label: &label,
                before: Some(Icon::Svg(icons::SPEAKER)),
                after: None,
                primary: true,
                focus: true,
            };
            let bw = btn_w(f, cx, &b);
            let bx = if square { x + (w - bw) / 2 } else { x };
            button(f, cx, &b, bx, y + h / 2)?;
        }
        Ok(())
    }

    /// S32b's X: Soloist's queue in a pane beside the cover (S08c's rows).
    fn draw_queue(&mut self, f: &mut Frame, cx: &Cx, art: Rect) -> Result<(), String> {
        let m = cx.m;
        let square = m.class == Class::Square;
        let (top, bottom) = content(cx);
        let pane = if square {
            let y = art.bottom() + m.px(16.);
            Rect::new(
                m.pad,
                y,
                (m.w as i32 - 2 * m.pad) as u32,
                (bottom - y).max(1) as u32,
            )
        } else {
            let x = art.right() + m.px(20.);
            Rect::new(
                x,
                top,
                (m.w as i32 - m.pad - x).max(1) as u32,
                (bottom - top).max(1) as u32,
            )
        };
        f.panel(pane, 20. * m.scale, glass(cx))?;
        let inset = 1 + m.px(8.);
        let head_h = m.px(32.);
        text_at(
            f,
            &cx.t("player.music.queue"),
            h2(cx),
            pane.x() + inset + m.px(6.),
            pane.y() + inset + head_h / 2,
            pane.width() as i32 - 2 * inset,
            Align::Left,
        )?;
        let rows = self.shown.info.as_ref().map(queue_rows).unwrap_or_default();
        let area_y = pane.y() + inset + head_h + m.px(6.);
        let area_h = pane.bottom() - inset - area_y;
        if rows.is_empty() {
            return text_at(
                f,
                &cx.t("player.spotify.queue_empty"),
                sub(cx),
                pane.x(),
                area_y + area_h / 2,
                pane.width() as i32,
                Align::Center,
            );
        }
        let row_h = m.px(52.);
        let fit = (area_h / row_h).max(1) as usize;
        let first = self.queue_scroll.view(rows.len(), 1, fit);
        for (n, (title, artist)) in rows.iter().enumerate().skip(first).take(fit) {
            let y = area_y + (n - first) as i32 * row_h;
            let rect = Rect::new(
                pane.x() + inset,
                y,
                (pane.width() as i32 - 2 * inset) as u32,
                row_h as u32,
            );
            let mut row = Row::new(title);
            row.sub = (!artist.is_empty()).then_some(artist.as_str());
            row.lead = Lead::Glyph(Icon::Svg(icons::MUSIC));
            row.focus = n == self.queue_scroll.focus;
            ui::row(f, cx, rect, &row)?;
        }
        Ok(())
    }

    /// s34c: the build downloading: the title and percent, the bar, the
    /// note, the old and the new build's dates.
    fn draw_renew(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let (top, bottom) = content(cx);
        let w = m.px(480.).min(m.w as i32 - 2 * m.pad);
        let x = (m.w as i32 - w) / 2;
        let gap = m.px(10.);
        let head_h = (34. * 1.25 * m.scale).round() as i32;
        let times_h = (14. * 1.25 * m.scale).round() as i32;
        let sub_st = sub(cx);
        let pitch = (15. * 1.25 * m.scale).round() as i32;
        let text = lines(f, &cx.t("player.spotify.renew_text"), sub_st, w, 3);
        let row_h = m.px(42.);
        let gh = group_h(cx, 2, row_h);
        let total =
            head_h + gap + m.px(6.) + gap + times_h + gap + pitch * text.len() as i32 + gap + gh;
        let mut y = (top + bottom - total) / 2;
        let info = self.shown.info.as_ref();
        let p = info.and_then(renew_pct).unwrap_or(0);
        let pct = format!("{p}%");
        let pct_size = tpx(m, 34.);
        let pct_st = Style {
            face: Face::Bold,
            size: pct_size,
            color: cx.theme.text,
            tracking: (-0.02 * f32::from(pct_size) * 64.).round() as i16,
        };
        let pw = f.measure(&pct, pct_st) as i32;
        let mid = y + head_h / 2;
        text_at(f, &pct, pct_st, x + w - pw, mid, pw + 1, Align::Left)?;
        let tile = m.px(40.);
        let t = Rect::new(x, mid - tile / 2, tile as u32, tile as u32);
        f.fill(t, 11. * m.scale, rgb(0x0A, 0x84, 0xFF))?;
        f.svg(
            icons::REFRESH_CW,
            ui::square(t.center().x(), mid, m.px(20.)),
            white(0xFF),
        )?;
        let tx = x + tile + m.px(10.);
        text_at(
            f,
            &cx.t("player.spotify.renew_title"),
            h1(cx),
            tx,
            mid,
            x + w - pw - m.gap - tx,
            Align::Left,
        )?;
        y += head_h + gap;
        let bar_h = m.px(6.);
        f.fill(
            Rect::new(x, y, w as u32, bar_h as u32),
            3. * m.scale,
            white(0x2E),
        )?;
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
        let right = cx.t(if p >= 50 {
            "player.spotify.dl_soon"
        } else {
            "player.spotify.dl_start"
        });
        let rw = f.measure(&right, tst) as i32;
        text_at(
            f,
            &cx.t("player.spotify.dl_title"),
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
        y = draw_lines(f, &text, sub_st, (x, y), w, pitch, Align::Left)?;
        y += gap;
        let rects = group(f, cx, Rect::new(x, y, w as u32, gh as u32), 2, row_h)?;
        let now = SystemTime::now();
        let old = info
            .and_then(|i| i.valid_until)
            .map(|s| UNIX_EPOCH + std::time::Duration::from_secs(s));
        let old_value = old.map(|t| expired_text(cx, t, now));
        let new_value = valid_until(cx, now + archr_playerd::spotify::install::VALID_FOR);
        let rows = vec![
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::HOURGLASS)),
                title: cx.t("player.spotify.renew_old"),
                sub: None,
                value: old_value,
                value_ink: None,
            },
            Line {
                lead: Lead::Glyph(Icon::Svg(icons::BADGE_CHECK)),
                title: cx.t("player.spotify.renew_new"),
                sub: None,
                value: Some(new_value),
                value_ink: None,
            },
        ];
        draw_rows(f, cx, &rects, &rows)
    }
}

/// "venceu hoje", "venceu em 9 mar 2027" or, renewed early, "vale até …".
fn expired_text(cx: &Cx, until: SystemTime, now: SystemTime) -> String {
    let day = |t: SystemTime| t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) / 86_400;
    if until > now {
        valid_until(cx, until)
    } else if day(until) == day(now) {
        cx.t("player.spotify.expired_today")
    } else {
        cx.i18n
            .format("player.spotify.expired_on", &[("date", &date(cx, until))])
    }
}

/// S32a's third step: "Escolha <b>name</b>." on one line.
fn step_with_name(
    f: &mut Frame,
    cx: &Cx,
    name: &str,
    x: i32,
    mid: i32,
    width: i32,
) -> Result<(), String> {
    let m = &cx.m;
    let regular = style(Face::Regular, m.body_px, cx.theme.text);
    let bold = style(Face::Bold, m.body_px, cx.theme.text);
    let tpl = cx.t("player.spotify.wait_step3");
    let (pre, post) = tpl.split_once("{name}").unwrap_or((tpl.as_str(), ""));
    let mut at = x;
    for (text, st) in [(pre, regular), (name, bold), (post, regular)] {
        if text.is_empty() {
            continue;
        }
        let tw = f.measure(text, st) as i32;
        let room = x + width - at;
        if room <= 0 {
            break;
        }
        text_at(f, text, st, at, mid, tw.min(room) + 1, Align::Left)?;
        at += tw;
    }
    Ok(())
}

/// s34d: the icon, "Sem internet", the text, the mark, Tentar de novo.
fn draw_offline(f: &mut Frame, cx: &Cx, area: (i32, i32)) -> Result<(), String> {
    draw_offline_with(
        f,
        cx,
        area,
        "player.spotify.offline_title",
        "player.spotify.offline_text",
    )
}

/// S34d's look with other words (S33n: no network for the phone).
pub(crate) fn draw_offline_with(
    f: &mut Frame,
    cx: &Cx,
    (top, bottom): (i32, i32),
    title: &str,
    body: &str,
) -> Result<(), String> {
    let m = &cx.m;
    let width = m.px(440.).min(m.w as i32 - 2 * m.pad);
    let gap = m.px(8.);
    let sub_st = sub(cx);
    let pitch = m.px(19.);
    let text = lines(f, &cx.t(body), sub_st, width, 3);
    let (ic, h1_h, logo_h, btn_h) = (m.px(56.), m.px(25.), m.px(20.), m.px(40.));
    let total =
        ic + gap + h1_h + gap + pitch * text.len() as i32 + gap + logo_h + gap + m.px(6.) + btn_h;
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
    y += gap;
    let lw = logo_w(cx, 20.);
    logo(f, cx, cxm - lw / 2, y + logo_h / 2, 20., GREEN)?;
    y += logo_h + gap + m.px(6.);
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

/// s32c: the name's tile, title and hint, Spotify's logo at the right, the
/// field with its count, the keyboard.
fn draw_rename(f: &mut Frame, cx: &Cx, kb: &Keyboard) -> Result<(), String> {
    let m = &cx.m;
    let bottom = m.h as i32 - m.foot_h - m.px(4.);
    let kb_top =
        screens::search::keyboard_sized(f, cx, kb, bottom, &cx.t("player.hint.save"), m.px(34.))?;
    // The field (`.field`, 40), 10 above the keys.
    let field_h = m.px(40.);
    let fy = kb_top - m.px(10.) - field_h;
    let field = Rect::new(m.pad, fy, (m.w as i32 - 2 * m.pad) as u32, field_h as u32);
    let radius = f.radius(field, field_h as f32 / 2.);
    f.fill(
        field,
        radius,
        Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0x66,
        },
    )?;
    f.shapes.ring(
        f.canvas,
        field,
        radius,
        m.px(2.) as f32,
        cx.theme.highlight_bg,
    )?;
    let mid = fy + field_h / 2;
    let count = kb.text().chars().count();
    let counter = cx.i18n.format(
        "player.spotify.name_count",
        &[
            ("count", &count.to_string()),
            ("max", &MAX_NAME.to_string()),
        ],
    );
    let cst = style(Face::Regular, m.small_px, cx.theme.text_secondary);
    let cw = f.measure(&counter, cst) as i32;
    let right = field.right() - m.px(14.);
    text_at(f, &counter, cst, right - cw, mid, cw + 1, Align::Left)?;
    let st = style(Face::Regular, tpx(m, 17.), cx.theme.text);
    let x = m.pad + m.px(16.);
    let room = right - cw - m.px(10.) - x - m.px(10.);
    let tw = (f.measure(kb.text(), st) as i32).min(room.max(0));
    let mut cur = x;
    if !kb.text().is_empty() {
        text_at(f, kb.text(), st, x, mid, tw + 1, Align::Left)?;
        cur += tw + m.px(8.);
    }
    f.fill(
        Rect::new(cur, mid - m.px(10.), m.px(2.) as u32, m.px(20.) as u32),
        0.,
        cx.theme.highlight_bg,
    )?;
    // The head (`.hd`): the tile, the title and its hint, the logo.
    let tile = m.px(40.);
    let hy = fy - m.px(10.) - tile;
    let hmid = hy + tile / 2;
    let t = Rect::new(m.pad, hy, tile as u32, tile as u32);
    f.fill(t, 11. * m.scale, rgb(0x0A, 0x84, 0xFF))?;
    f.svg(
        icons::SPEAKER,
        ui::square(t.center().x(), hmid, m.px(17.)),
        white(0xFF),
    )?;
    let lw = logo_w(cx, 20.);
    logo(f, cx, m.w as i32 - m.pad - lw, hmid, 20., GREEN)?;
    let tx = m.pad + tile + m.px(12.);
    let tw = m.w as i32 - m.pad - lw - m.px(12.) - tx;
    let h2_h = (18. * 1.25 * m.scale).round() as i32;
    let sub_h = (15. * 1.25 * m.scale).round() as i32;
    let total = h2_h + m.px(2.) + sub_h;
    let ty = hmid - total / 2;
    text_at(
        f,
        &cx.t("player.spotify.name"),
        h2(cx),
        tx,
        ty + h2_h / 2,
        tw,
        Align::Left,
    )?;
    text_at(
        f,
        &cx.t("player.spotify.name_sub"),
        sub(cx),
        tx,
        ty + h2_h + m.px(2.) + sub_h / 2,
        tw,
        Align::Left,
    )
}

#[cfg(test)]
mod tests {
    use super::fit_cover;
    use sdl2::rect::Rect;

    #[test]
    fn odd_boxes_keep_the_aspect() {
        let r = fit_cover((300, 200), Rect::new(0, 0, 177, 177));
        assert_eq!((r.width(), r.height()), (177, 118));
        assert_eq!(
            fit_cover((1, 1), Rect::new(5, 5, 1, 1)),
            Rect::new(5, 5, 1, 1)
        );
    }
}
