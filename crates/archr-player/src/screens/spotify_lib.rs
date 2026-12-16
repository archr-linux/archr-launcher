//! The Spotify account's library (plan 4, Task 8; `spotify.js`,
//! s33a-s33d): the Spotify tab once the account is linked (S33a: the
//! liked songs, then the playlists, a side card), a list opened (S33b: A
//! plays from a track with the ones after it, Y the list shuffled), the
//! search (S33c: songs, albums and artists) and linking the account
//! (S33d: the Client ID from the phone through the console's page, the
//! login on the phone, arch-r.io's relay, PKCE). Everything plays on this
//! console's Soloist through `spotify_play`; the phone is needed only to
//! sign in once.
//!
//! Spotify's rules (the mock-ups' header): covers whole (Spotify's
//! pictures are square), 8 px corners, the plain background, Spotify's
//! logo beside its metadata.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::screens::icons;
use crate::screens::spotify::{
    btn_w, button, group, group_h, h1, logo, logo_w, qr, root, spinner, sub, text_at, Btn, GREEN,
};
use crate::screens::spotify_play;
use crate::screens::ui::{self, Icon, Lead, Row, Scroll, Trail};
use crate::screens::{self, Open};
use crate::spotify::library::Load;
use crate::spotify::pair::Received;
use crate::spotify::webapi::{
    self, Album, AlbumKind, AlbumPage, ApiError, Artist, ArtistPage, Hit, HitKind, Played,
    Playlist, Track,
};
use crate::spotify::Pairing;
use archr_player_proto::{Command, MAX_SPOTIFY_THEN};
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Align, Face, Keyboard};
use sdl2::rect::Rect;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Instant;

/// `spotify_play` of `uris[at]` with the ones after it queued (at most
/// [`MAX_SPOTIFY_THEN`]): S33b's A, and Y on a shuffled list.
pub fn play_command(uris: &[String], at: usize) -> Command {
    Command::SpotifyPlay {
        uri: uris.get(at).cloned().unwrap_or_default(),
        then: uris
            .iter()
            .skip(at + 1)
            .take(MAX_SPOTIFY_THEN)
            .cloned()
            .collect(),
    }
}

/// `list` in a random order (Fisher-Yates, seeded from getrandom).
fn shuffled(list: &[String]) -> Vec<String> {
    let mut out = list.to_vec();
    let seed = crate::prefs::new_salt().unwrap_or([7; 16]);
    let mut x = u64::from_le_bytes(seed[..8].try_into().unwrap_or([7; 8])) | 1;
    for i in (1..out.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.swap(i, (x % (i as u64 + 1)) as usize);
    }
    out
}

/// What an error means to the user: a toast, and S33d when the login is
/// gone.
fn report(cx: &mut Cx, e: ApiError) -> Nav {
    let text = match e {
        ApiError::Relink => {
            cx.spotify.web.reload();
            cx.say(cx.t("player.spotify.relink"));
            return Nav::Replace(ScreenId::S33d);
        }
        ApiError::RateLimited { retry_after } => cx.i18n.format(
            "player.spotify.rate_limited",
            &[("secs", &retry_after.to_string())],
        ),
        ApiError::Network => cx.t("player.spotify.lib_offline"),
        ApiError::Other(_) => cx.t("player.spotify.lib_failed"),
    };
    cx.say(text);
    Nav::Stay
}

/// The track Spotify plays on this console now (the playing row's bars).
fn playing_uri(cx: &Cx) -> Option<&str> {
    let s = cx.now_playing.as_ref()?;
    (s.kind == Some(archr_player_proto::Kind::Spotify))
        .then(|| s.item.as_ref().map(|i| i.path.as_str()))
        .flatten()
}

/// `.h2`: 18 semibold.
fn h2(cx: &Cx) -> archr_ui::kit::Style {
    style(Face::Semibold, cx.m.px(18.) as u16, cx.theme.text)
}

/// S33a's and S33b's rows fit between `top` and `bottom`.
fn fitting(cx: &Cx, top: i32, bottom: i32, pitch: i32) -> usize {
    (((bottom + cx.m.px(8.) - top + cx.m.row_gap) / pitch.max(1)).max(1)) as usize
}

fn songs(cx: &Cx, n: u32) -> String {
    cx.i18n
        .format("player.spotify.songs", &[("n", &n.to_string())])
}

// ------------------------------------------------------------ S33a

/// `controls.js`, `spLib` (s33g's footer: A, L2/R2, Y, B).
const LIB_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::L2R2, "player.hint.section"),
    (Hint::Y, "player.hint.search"),
    (Hint::B, "player.hint.back"),
];

/// `controls.js`, `spRecent` (s33j's footer).
const RECENT_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::L2R2, "player.hint.section"),
    (Hint::Y, "player.hint.search"),
    (Hint::B, "player.hint.back"),
];

/// The Spotify tab's sections (s33g-s33j), moved with L2/R2; L1/R1 stay
/// the library's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Playlists,
    Albums,
    Artists,
    Recent,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Playlists,
        Section::Albums,
        Section::Artists,
        Section::Recent,
    ];

    /// The screen id it shows as (S33a: the tab's own).
    pub fn id(self) -> ScreenId {
        match self {
            Section::Playlists => ScreenId::S33a,
            Section::Albums => ScreenId::S33h,
            Section::Artists => ScreenId::S33i,
            Section::Recent => ScreenId::S33j,
        }
    }

    pub fn of(id: ScreenId) -> Self {
        match id {
            ScreenId::S33h => Section::Albums,
            ScreenId::S33i => Section::Artists,
            ScreenId::S33j => Section::Recent,
            _ => Section::Playlists,
        }
    }

    /// Its chip's label.
    fn label(self) -> &'static str {
        match self {
            Section::Playlists => "player.title.playlists",
            Section::Albums => "player.tab.albums",
            Section::Artists => "player.tab.artists",
            Section::Recent => "player.spotify.recent",
        }
    }

    fn at(self) -> usize {
        Section::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// What a section's rows come from.
enum Got {
    Playlists(Load<Vec<Playlist>>, Option<u32>),
    Albums(Load<Vec<Album>>),
    Artists(Load<Vec<Artist>>),
    Recent(Load<Vec<Played>>),
}

impl Got {
    fn len(&self) -> usize {
        match self {
            // The liked songs, then every playlist.
            Got::Playlists(l, _) => 1 + l.ready().map_or(0, |l| l.len()),
            Got::Albums(l) => l.ready().map_or(0, |l| l.len()),
            Got::Artists(l) => l.ready().map_or(0, |l| l.len()),
            Got::Recent(l) => l.ready().map_or(0, |l| l.len()),
        }
    }

    /// The list's error, if it failed.
    fn failed(&self) -> Option<ApiError> {
        match self {
            Got::Playlists(l, _) => l.failed(),
            Got::Albums(l) => l.failed(),
            Got::Artists(l) => l.failed(),
            Got::Recent(l) => l.failed(),
        }
    }

    fn ready(&self) -> bool {
        match self {
            Got::Playlists(l, _) => l.ready().is_some(),
            Got::Albums(l) => l.ready().is_some(),
            Got::Artists(l) => l.ready().is_some(),
            Got::Recent(l) => l.ready().is_some(),
        }
    }
}

/// A login made before the account player asked for follows and recents
/// (403: the scope is missing): the section asks to link again.
fn needs_relink(e: Option<ApiError>) -> bool {
    e == Some(ApiError::Other(403))
}

/// A picture of a row or the side.
#[derive(Clone, Copy)]
enum Pic<'a> {
    Liked,
    Square(&'a str),
    Round(&'a str),
}

/// "há 4 min", "ontem" ... of a play at `at`.
fn ago(cx: &Cx, at: u64) -> String {
    cx.i18n.relative_time(at, webapi::now())
}

/// "Álbum", "Single", "Coletânea".
fn kind(cx: &Cx, k: AlbumKind) -> String {
    cx.t(match k {
        AlbumKind::Album => "player.spotify.kind_album",
        AlbumKind::Single => "player.spotify.kind_single",
        AlbumKind::Compilation => "player.spotify.kind_compilation",
    })
}

/// "Artista · 9 lançamentos" (or "Artista" until counted).
fn artist_line(cx: &Cx, n: Option<u32>) -> String {
    match n {
        Some(n) => cx.i18n.plural(
            "player.spotify.artist_releases",
            f64::from(n),
            &[("count", &n.to_string())],
        ),
        None => cx.t("player.spotify.hit_artist"),
    }
}

/// The playlist or album a recent play came from, when known.
fn context_name(cx: &Cx, p: &Played) -> Option<String> {
    let uri = p.context.as_deref()?;
    if uri.starts_with("spotify:album:") {
        return Some(p.track.album.clone()).filter(|a| !a.is_empty());
    }
    let lists = cx.spotify.web.playlists(&root(cx));
    let lists = lists.ready()?;
    lists.iter().find(|l| l.uri == uri).map(|l| l.name.clone())
}

/// S33a and its sections (s33g-s33j): the chips, the rows, the focused
/// one at the side.
pub struct SpotifyLists {
    web: crate::spotify::library::Web,
    section: Section,
    scrolls: [Scroll; 4],
    generation: u64,
    /// The error last told (once per failure).
    told: Option<ApiError>,
    dirty: bool,
}

impl SpotifyLists {
    pub fn new(cx: &mut Cx, id: ScreenId) -> Self {
        cx.spotify.web.retry();
        let mut s = SpotifyLists {
            web: cx.spotify.web.clone(),
            section: Section::of(id),
            scrolls: Default::default(),
            generation: u64::MAX,
            told: None,
            dirty: true,
        };
        s.enter(cx);
        s
    }

    /// A section shown: what it reads is asked (recents anew).
    fn enter(&mut self, cx: &Cx) {
        if self.section == Section::Recent {
            cx.spotify.web.renew_recent();
            // Their playlists' names (the side's "de ...").
            let _ = cx.spotify.web.playlists(&root(cx));
        }
        self.told = None;
        self.dirty = true;
        let _ = self.got(cx);
        self.count(cx);
    }

    fn got(&self, cx: &Cx) -> Got {
        let r = root(cx);
        let w = &cx.spotify.web;
        match self.section {
            Section::Playlists => Got::Playlists(w.playlists(&r), w.liked_count(&r)),
            Section::Albums => Got::Albums(w.albums(&r)),
            Section::Artists => Got::Artists(w.artists(&r)),
            Section::Recent => Got::Recent(w.recent(&r)),
        }
    }

    fn scroll(&mut self) -> &mut Scroll {
        &mut self.scrolls[self.section.at()]
    }

    /// The release counts of the artists that show (one entry each).
    fn count(&self, cx: &Cx) {
        if self.section != Section::Artists {
            return;
        }
        if let Got::Artists(Load::Ready(list)) = self.got(cx) {
            let top = self.scrolls[self.section.at()].top;
            let r = root(cx);
            for a in list.iter().skip(top).take(10) {
                let _ = cx.spotify.web.release_count(&r, &a.id);
            }
        }
    }

    fn turn(&mut self, cx: &Cx, step: isize) -> Nav {
        let n = Section::ALL.len() as isize;
        let at = (self.section.at() as isize + step).rem_euclid(n) as usize;
        self.section = Section::ALL[at];
        self.enter(cx);
        Nav::Stay
    }
}

impl Screen for SpotifyLists {
    fn id(&self) -> ScreenId {
        self.section.id()
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let got = self.got(cx);
        let len = got.len();
        let focus = self.scrolls[self.section.at()].focus;
        match b {
            Button::Up => {
                self.scroll().step(len, -1);
                self.count(cx);
            }
            Button::Down => {
                self.scroll().step(len, 1);
                self.count(cx);
            }
            Button::A if needs_relink(got.failed()) => return Nav::Push(ScreenId::S33d),
            Button::A => match &got {
                Got::Playlists(lists, _) => {
                    cx.pending = Some(match focus {
                        0 => Open::SpotifyLiked,
                        n => match lists.ready().and_then(|l| l.get(n - 1)) {
                            Some(p) => Open::SpotifyPlaylist(p.clone()),
                            None => return Nav::Stay,
                        },
                    });
                    return Nav::Push(ScreenId::S33b);
                }
                Got::Albums(l) => {
                    if let Some(a) = l.ready().and_then(|l| l.get(focus)) {
                        cx.pending = Some(Open::SpotifyAlbum(a.clone()));
                        return Nav::Push(ScreenId::S33f);
                    }
                }
                Got::Artists(l) => {
                    if let Some(a) = l.ready().and_then(|l| l.get(focus)) {
                        cx.pending = Some(Open::SpotifyArtist(a.clone()));
                        return Nav::Push(ScreenId::S33e);
                    }
                }
                Got::Recent(l) => {
                    if let Some(p) = l.ready().and_then(|l| l.get(focus)) {
                        screens::command(
                            cx,
                            Command::SpotifyPlay {
                                uri: p.track.uri.clone(),
                                then: Vec::new(),
                            },
                        );
                    }
                }
            },
            Button::Y => {
                cx.pending = Some(Open::SpotifySearch(String::new()));
                return Nav::Push(ScreenId::S33c);
            }
            Button::X => return Nav::Push(spotify_play::screen_of(cx)),
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return Nav::Push(ScreenId::S10k),
            Button::L => return screens::tab_step(cx, self.id(), -1),
            Button::R => return screens::tab_step(cx, self.id(), 1),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn trigger(&mut self, t: Trigger, cx: &mut Cx) -> Nav {
        self.turn(cx, if t == Trigger::L2 { -1 } else { 1 })
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let g = cx.spotify.web.generation();
        if g != self.generation {
            self.generation = g;
            self.dirty = true;
            let got = self.got(cx);
            if got.ready() {
                self.count(cx);
            }
            match got.failed() {
                // An old login's missing scope: the section says so.
                e if needs_relink(e) => {}
                Some(e) if self.told != Some(e) => {
                    self.told = Some(e);
                    return report(cx, e);
                }
                None => self.told = None,
                _ => {}
            }
        }
        Nav::Stay
    }

    fn loading(&self) -> bool {
        self.web.busy()
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.section == Section::Recent {
            RECENT_HINTS
        } else {
            LIB_HINTS
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let (top, bottom) = ui::tab_chrome(f, cx, screens::tab_of(ScreenId::S33a), self.hints())?;
        let got = self.got(cx);
        let square = m.class == Class::Square;
        let side = if square { m.px(120.) } else { m.px(196.) };
        let gap = m.px(16.);
        let (left, right) = (m.pad, m.w as i32 - m.pad);
        let (list, art) = if square {
            let art = Rect::new(left, top, (right - left) as u32, side as u32);
            let lt = top + side + gap;
            (
                Rect::new(left, lt, (right - left) as u32, (bottom - lt).max(1) as u32),
                art,
            )
        } else {
            let lw = right - left - gap - side;
            (
                Rect::new(left, top, lw.max(1) as u32, (bottom - top).max(1) as u32),
                Rect::new(
                    left + lw + gap,
                    top,
                    side as u32,
                    (bottom - top).max(1) as u32,
                ),
            )
        };
        // `.chw`: L2, the chips, R2; 8 under them.
        let chips_bottom = chips(f, cx, self.section, list, square)?;
        let list = Rect::new(
            list.x(),
            chips_bottom + m.px(8.),
            list.width(),
            (list.bottom() - chips_bottom - m.px(8.)).max(1) as u32,
        );
        if !got.ready() || got.len() == 0 {
            let e = got.failed();
            let title = if needs_relink(e) {
                cx.t("player.spotify.section_relink")
            } else if e.is_some() {
                cx.t("player.spotify.lib_failed")
            } else if got.ready() {
                cx.t(match self.section {
                    Section::Albums => "player.spotify.no_albums",
                    Section::Artists => "player.spotify.no_artists",
                    _ => "player.spotify.no_recent",
                })
            } else {
                cx.t("player.spotify.lib_loading")
            };
            let full = Rect::new(
                m.pad,
                list.y(),
                (m.w as i32 - 2 * m.pad) as u32,
                list.height(),
            );
            ui::empty(f, cx, (full.y(), full.bottom()), &title, None)?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        let len = got.len();
        let pitch = m.row2_h + m.row_gap;
        let lines = fitting(cx, list.y(), list.bottom(), pitch);
        let section = self.section;
        let scroll = &mut self.scrolls[section.at()];
        let first = scroll.view(len, 1, lines);
        let focus = scroll.focus;
        let now = playing_uri(cx).map(str::to_owned);
        let cover_side = m.px(40.) as u32;
        let liked_title = cx.t("player.spotify.liked");
        let mut y = list.y();
        for n in first..len.min(first + lines) {
            let rect = Rect::new(list.x(), y, list.width(), m.row2_h as u32);
            let (title, sub_line, value, pic, chevron, playing) = row_of(cx, &got, n, &now);
            let title = if n == 0 && section == Section::Playlists {
                liked_title.clone()
            } else {
                title
            };
            let mut row = Row::new(&title);
            row.sub = Some(&sub_line);
            row.value = value.as_deref();
            row.lead = match pic {
                Pic::Liked => Lead::Liked(40.),
                Pic::Square(url) => Lead::Thumb(url, 40., 40.),
                Pic::Round(url) => Lead::Round(url, 40.),
            };
            row.cover_side = cover_side;
            row.trail = if chevron { Trail::Chevron } else { Trail::None };
            row.focus = n == focus;
            row.playing = playing;
            ui::row(f, cx, rect, &row)?;
            y += pitch;
        }
        // The side: the focused one's picture, name, lines and the logo.
        let (title, lines_side, pic) = side_of(cx, &got, focus);
        let title = if focus == 0 && section == Section::Playlists {
            liked_title
        } else {
            title
        };
        let pic_rect = Rect::new(art.x(), art.y(), side as u32, side as u32);
        let r8 = 8. * m.scale;
        match pic {
            Pic::Liked => ui::liked_tile(f, pic_rect, r8, side * 36 / 100)?,
            Pic::Square(url) => ui::picture(
                f,
                cx,
                url,
                side as u32,
                pic_rect,
                r8,
                Icon::Svg(icons::MUSIC),
            )?,
            Pic::Round(url) => ui::picture(
                f,
                cx,
                url,
                side as u32,
                pic_rect,
                side as f32 / 2.,
                Icon::Svg(icons::MIC_VOCAL),
            )?,
        }
        let st_sub = sub(cx);
        let st_small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let (gap3, h2s) = (m.px(3.), h2(cx));
        let lh2 = line_h(h2s.size) as i32;
        let lsub = line_h(st_sub.size) as i32;
        let lsmall = (f32::from(m.small_px) * 1.3).round() as i32;
        let logo_h = m.px(20.);
        let texts: Vec<(String, archr_ui::kit::Style, i32)> = lines_side
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                if i == 0 {
                    (t, st_sub, lsub)
                } else {
                    (t, st_small, lsmall)
                }
            })
            .collect();
        let texts_h: i32 = texts.iter().map(|t| t.2 + gap3).sum();
        if square {
            let x = art.x() + side + m.px(14.);
            let w = art.right() - x;
            let total = lh2 + gap3 + texts_h + m.px(2.) + logo_h;
            let mut ty = art.y() + (side - total) / 2;
            ty += ui::line(f, &title, h2s, x, ty, w)? + gap3;
            for (t, st, h) in &texts {
                ui::line(f, t, *st, x, ty, w)?;
                ty += h + gap3;
            }
            ty += m.px(2.);
            logo(f, cx, x, ty + logo_h / 2, 20., GREEN)?;
        } else {
            // `.side`'s gap and the heading's margin.
            let mut ty = pic_rect.bottom() + m.px(12.);
            ty += ui::line(f, &title, h2s, art.x(), ty, side)? + gap3;
            for (t, st, h) in &texts {
                ui::line(f, t, *st, art.x(), ty, side)?;
                ty += h + gap3;
            }
            ty += m.px(4.);
            logo(f, cx, art.x(), ty + logo_h / 2, 20., GREEN)?;
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
}

/// s33g's `.chw`: L2, the four sections (the shown one lit), R2, at the
/// top of `area` (centred when square); the chips' bottom.
fn chips(f: &mut Frame, cx: &Cx, on: Section, area: Rect, square: bool) -> Result<i32, String> {
    let m = &cx.m;
    let h = m.px(28.);
    let mid = area.y() + h / 2;
    let size = m.px(15.) as u16;
    let off = style(Face::Semibold, size, cx.theme.text_secondary);
    let lit = style(
        Face::Semibold,
        size,
        archr_ui::theme::Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        },
    );
    let labels: Vec<String> = Section::ALL.iter().map(|s| cx.t(s.label())).collect();
    let pad = m.px(9.);
    let widths: Vec<i32> = labels
        .iter()
        .map(|l| f.measure(l, off).max(f.measure(l, lit)) as i32 + 2 * pad)
        .collect();
    let (gap, key_gap, key_h) = (m.px(6.), m.px(8.), m.px(22.));
    let key_w = m.key_w;
    let total = key_w * 2 + key_gap * 2 + widths.iter().sum::<i32>() + gap * 3;
    let mut x = if square {
        area.x() + (area.width() as i32 - total) / 2
    } else {
        area.x()
    };
    x += chrome::key_cap(f, cx, "L2", x, mid, key_h)? + key_gap;
    for (i, (label, w)) in labels.iter().zip(&widths).enumerate() {
        let on = Section::ALL[i] == on;
        let rect = Rect::new(x, mid - h / 2, *w as u32, h as u32);
        f.fill(
            rect,
            h as f32 / 2.,
            if on { cx.theme.text } else { white(0x12) },
        )?;
        let st = if on { lit } else { off };
        let tw = f.measure(label, st) as i32;
        text_at(f, label, st, x + (w - tw) / 2, mid, tw + 1, Align::Left)?;
        x += w + gap;
    }
    chrome::key_cap(f, cx, "R2", x - gap + key_gap, mid, key_h)?;
    Ok(area.y() + h)
}

/// Row `n` of a section: title, sub line, value, picture, chevron,
/// playing.
fn row_of<'a>(
    cx: &Cx,
    got: &'a Got,
    n: usize,
    now: &Option<String>,
) -> (String, String, Option<String>, Pic<'a>, bool, bool) {
    let url = |u: &'a Option<String>| u.as_deref().unwrap_or("");
    match got {
        Got::Playlists(lists, count) => match n {
            0 => (
                String::new(),
                count.map(|n| songs(cx, n)).unwrap_or_default(),
                None,
                Pic::Liked,
                true,
                false,
            ),
            n => match lists.ready().and_then(|l| l.get(n - 1)) {
                Some(p) => (
                    p.name.clone(),
                    songs(cx, p.total),
                    None,
                    Pic::Square(url(&p.image)),
                    true,
                    false,
                ),
                None => Default::default(),
            },
        },
        Got::Albums(l) => match l.ready().and_then(|l| l.get(n)) {
            Some(a) => {
                let sub = if a.year.is_empty() {
                    a.artists.clone()
                } else {
                    format!("{} · {}", a.artists, a.year)
                };
                (
                    a.name.clone(),
                    sub,
                    None,
                    Pic::Square(url(&a.image)),
                    true,
                    false,
                )
            }
            None => Default::default(),
        },
        Got::Artists(l) => match l.ready().and_then(|l| l.get(n)) {
            Some(a) => {
                let count = cx.spotify.web.release_count(&root(cx), &a.id);
                (
                    a.name.clone(),
                    artist_line(cx, count),
                    None,
                    Pic::Round(url(&a.image)),
                    true,
                    false,
                )
            }
            None => Default::default(),
        },
        Got::Recent(l) => match l.ready().and_then(|l| l.get(n)) {
            Some(p) => {
                let t = &p.track;
                let playing = now.as_deref() == Some(t.uri.as_str());
                (
                    t.name.clone(),
                    format!("{} · {}", t.artists, ago(cx, p.at)),
                    Some(ui::duration((t.ms / 1000) as u32)),
                    Pic::Square(url(&t.image)),
                    false,
                    playing,
                )
            }
            None => Default::default(),
        },
    }
}

impl Default for Pic<'_> {
    fn default() -> Self {
        Pic::Square("")
    }
}

/// The side card of row `n`: title, lines (the first in `.sub`, the rest
/// `.small`), picture.
fn side_of<'a>(cx: &Cx, got: &'a Got, n: usize) -> (String, Vec<String>, Pic<'a>) {
    let url = |u: &'a Option<String>| u.as_deref().unwrap_or("");
    match got {
        Got::Playlists(lists, count) => match n {
            0 => (
                String::new(),
                vec![count.map(|n| songs(cx, n)).unwrap_or_default()],
                Pic::Liked,
            ),
            n => match lists.ready().and_then(|l| l.get(n - 1)) {
                Some(p) => (
                    p.name.clone(),
                    vec![cx.i18n.format(
                        "player.spotify.playlist_songs",
                        &[("n", &p.total.to_string())],
                    )],
                    Pic::Square(url(&p.image)),
                ),
                None => (String::new(), Vec::new(), Pic::default()),
            },
        },
        Got::Albums(l) => match l.ready().and_then(|l| l.get(n)) {
            Some(a) => {
                let mut small = songs(cx, a.total);
                if !a.year.is_empty() {
                    small = format!("{} · {small}", a.year);
                }
                (
                    a.name.clone(),
                    vec![format!("{} · {}", kind(cx, a.kind), a.artists), small],
                    Pic::Square(url(&a.image)),
                )
            }
            None => (String::new(), Vec::new(), Pic::default()),
        },
        Got::Artists(l) => match l.ready().and_then(|l| l.get(n)) {
            Some(a) => {
                let count = cx.spotify.web.release_count(&root(cx), &a.id);
                (
                    a.name.clone(),
                    vec![artist_line(cx, count)],
                    Pic::Round(url(&a.image)),
                )
            }
            None => (String::new(), Vec::new(), Pic::default()),
        },
        Got::Recent(l) => match l.ready().and_then(|l| l.get(n)) {
            Some(p) => {
                let mut lines = vec![
                    p.track.artists.clone(),
                    cx.i18n
                        .format("player.spotify.played_when", &[("when", &ago(cx, p.at))]),
                ];
                if let Some(c) = context_name(cx, p) {
                    lines.push(
                        cx.i18n
                            .format("player.spotify.played_from", &[("name", &c)]),
                    );
                }
                (
                    p.track.name.clone(),
                    lines,
                    Pic::Square(url(&p.track.image)),
                )
            }
            None => (String::new(), Vec::new(), Pic::default()),
        },
    }
}

// ------------------------------------------------------------ the hero

/// The hero of a list or an artist opened (`.ab .hero`): the picture,
/// the title, its lines, Spotify's logo, Tocar and the round shuffle.
struct Hero<'a> {
    pic: Pic<'a>,
    title: &'a str,
    /// Lines under the title: the text, its style and how many lines it
    /// may wrap to.
    lines: Vec<(String, archr_ui::kit::Style, usize)>,
    /// Tocar has the focus (S33k).
    play_focus: bool,
}

/// Draws `h` between `top` and `bottom`; the area left for the list.
fn hero(f: &mut Frame, cx: &Cx, h: &Hero, top: i32, bottom: i32) -> Result<Rect, String> {
    let m = cx.m;
    let square = m.class == Class::Square;
    let side = if square { m.px(130.) } else { m.px(200.) };
    let gap = m.px(18.);
    let full = m.w as i32 - 2 * m.pad;
    let r8 = 8. * m.scale;
    let lh1 = m.px(25.);
    let logo_h = m.px(20.);
    let btn_h = m.px(40.);
    // `.ab .hero`: 6 apart (`.sq`: the grid's row gap, 4).
    let gap6 = if square { m.px(4.) } else { m.px(6.) };
    let texts_w = if square {
        full - side - m.px(16.)
    } else {
        side
    };
    let wrapped: Vec<(Vec<String>, archr_ui::kit::Style, i32)> = h
        .lines
        .iter()
        .map(|(t, st, max)| {
            let pitch = if *max > 1 {
                (f32::from(st.size) * 1.3).round() as i32
            } else {
                line_h(st.size) as i32
            };
            (ui::wrap(f, t, *st, texts_w, *max), *st, pitch)
        })
        .collect();
    let lines_h: i32 = wrapped
        .iter()
        .map(|(l, _, p)| p * l.len() as i32 + gap6)
        .sum();
    let block = lh1 + gap6 + lines_h + logo_h + gap6 + m.px(4.) + btn_h;
    let (pic, list, x, mut ty) = if square {
        let hero_h = side.max(block);
        let pic = Rect::new(m.pad, top + (hero_h - side) / 2, side as u32, side as u32);
        let lt = top + hero_h + gap;
        (
            pic,
            Rect::new(m.pad, lt, full as u32, (bottom - lt).max(1) as u32),
            m.pad + side + m.px(16.),
            top + (hero_h - block) / 2,
        )
    } else {
        let pic = Rect::new(m.pad, top, side as u32, side as u32);
        let lx = m.pad + side + gap;
        (
            pic,
            Rect::new(
                lx,
                top,
                (full - side - gap) as u32,
                (bottom - top).max(1) as u32,
            ),
            m.pad,
            pic.bottom() + gap6,
        )
    };
    match h.pic {
        Pic::Liked => ui::liked_tile(f, pic, r8, pic.width() as i32 * 36 / 100)?,
        Pic::Square(url) => ui::picture(f, cx, url, pic.width(), pic, r8, Icon::Svg(icons::MUSIC))?,
        Pic::Round(url) => ui::picture(
            f,
            cx,
            url,
            pic.width(),
            pic,
            pic.width() as f32 / 2.,
            Icon::Svg(icons::MIC_VOCAL),
        )?,
    }
    text_at(f, h.title, h1(cx), x, ty + lh1 / 2, texts_w, Align::Left)?;
    ty += lh1 + gap6;
    for (lines, st, pitch) in &wrapped {
        for l in lines {
            text_at(f, l, *st, x, ty + pitch / 2, texts_w, Align::Left)?;
            ty += pitch;
        }
        ty += gap6;
    }
    logo(f, cx, x, ty + logo_h / 2, 20., GREEN)?;
    ty += logo_h + gap6 + m.px(4.);
    // `.acts`: Tocar fills what the round shuffle leaves.
    let label = cx.t("player.spotify.play");
    let play = Btn {
        label: &label,
        before: Some(Icon::Svg(icons::PLAY)),
        after: None,
        primary: true,
        focus: false,
    };
    let round = btn_h;
    let pw = (texts_w - m.px(8.) - round).max(btn_w(f, cx, &play));
    let prect = Rect::new(x, ty, pw.max(1) as u32, btn_h as u32);
    f.fill(prect, btn_h as f32 / 2. - 0.5, cx.theme.text)?;
    if h.play_focus {
        ui::ring(f, cx, prect, btn_h as f32 / 2., 2.)?;
    }
    let inner = btn_w(f, cx, &play);
    button(f, cx, &play, x + (pw - inner) / 2, ty + btn_h / 2)?;
    let rrect = Rect::new(x + pw + m.px(8.), ty, round as u32, round as u32);
    f.fill(rrect, round as f32 / 2., white(0x1F))?;
    let i = m.px(17.);
    f.svg(
        icons::SHUFFLE,
        ui::square(rrect.center().x(), rrect.center().y(), i),
        cx.theme.text,
    )?;
    Ok(list)
}

/// `.small` (the hero's third line, the side's last ones).
fn small(cx: &Cx) -> archr_ui::kit::Style {
    style(Face::Regular, cx.m.small_px, cx.theme.text_secondary)
}

/// Tracks from `at` with the next ones played, or the whole list shuffled.
fn play_tracks(cx: &mut Cx, tracks: &[Track], at: usize, shuffle: bool) {
    if tracks.is_empty() {
        return;
    }
    let uris: Vec<String> = tracks.iter().map(|t| t.uri.clone()).collect();
    let cmd = if shuffle {
        play_command(&shuffled(&uris), 0)
    } else {
        play_command(&uris, at.min(uris.len() - 1))
    };
    screens::command(cx, cmd);
}

// ------------------------------------------------------------ S33b

/// `controls.js`, `spList`.
const LIST_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::Y, "player.hint.shuffle"),
    (Hint::X, "player.hint.player"),
    (Hint::B, "player.hint.back"),
];

/// Which list S33b shows.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    Liked,
    Playlist(Playlist),
    Album(Album),
}

/// What a list opened holds: its tracks (an album's with the album).
#[derive(Clone)]
enum Tracks {
    List(Arc<Vec<Track>>),
    Album(Arc<AlbumPage>),
}

impl Tracks {
    fn get(&self) -> &[Track] {
        match self {
            Tracks::List(l) => l,
            Tracks::Album(p) => &p.tracks,
        }
    }
}

/// S33b (the liked songs), S33l (a playlist of the user's), S33k (one
/// they follow: it plays whole), S33f (an album): A plays from the
/// focused track.
pub struct SpotifyList {
    web: crate::spotify::library::Web,
    source: Source,
    scroll: Scroll,
    generation: u64,
    told: Option<ApiError>,
    dirty: bool,
}

impl SpotifyList {
    pub fn new(cx: &mut Cx) -> Self {
        let source = match cx.pending.take() {
            Some(Open::SpotifyPlaylist(p)) => Source::Playlist(p),
            Some(Open::SpotifyAlbum(a)) => Source::Album(a),
            _ => Source::Liked,
        };
        let s = SpotifyList {
            web: cx.spotify.web.clone(),
            source,
            scroll: Scroll::default(),
            generation: u64::MAX,
            told: None,
            dirty: true,
        };
        s.tracks(cx);
        s
    }

    /// The tracks (an album's page) and the load's state.
    fn tracks(&self, cx: &Cx) -> (Option<Tracks>, Option<ApiError>) {
        let r = root(cx);
        let of = |l: Load<Vec<Track>>| (l.ready().cloned().map(Tracks::List), l.failed());
        match &self.source {
            Source::Liked => of(cx.spotify.web.liked(&r).0),
            Source::Playlist(p) => of(cx.spotify.web.tracks(&r, &p.id)),
            Source::Album(a) => {
                let l = cx.spotify.web.album(&r, &a.id);
                (l.ready().cloned().map(Tracks::Album), l.failed())
            }
        }
    }

    /// A playlist whose tracks Spotify does not list (one the user only
    /// follows: February 2026) plays whole.
    fn whole(&self, got: &(Option<Tracks>, Option<ApiError>)) -> Option<&Playlist> {
        let Source::Playlist(p) = &self.source else {
            return None;
        };
        match got {
            (Some(t), _) if t.get().is_empty() => Some(p),
            (_, Some(ApiError::Other(403 | 404))) => Some(p),
            _ => None,
        }
    }

    fn total(&self, cx: &Cx, got: &Option<Tracks>) -> u32 {
        let loaded = got.as_ref().map_or(0, |t| t.get().len() as u32);
        match &self.source {
            Source::Liked => cx.spotify.web.liked(&root(cx)).1.unwrap_or(loaded),
            Source::Playlist(p) => p.total,
            Source::Album(a) => match got {
                Some(Tracks::Album(p)) => p.album.total,
                _ => a.total,
            },
        }
    }
}

impl Screen for SpotifyList {
    fn id(&self) -> ScreenId {
        match &self.source {
            Source::Liked => ScreenId::S33b,
            Source::Album(_) => ScreenId::S33f,
            Source::Playlist(_) => {
                if self.whole(&self.tracks_now()).is_some() {
                    ScreenId::S33k
                } else {
                    ScreenId::S33l
                }
            }
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let got = self.tracks(cx);
        let tracks = got.0.clone();
        let list = tracks.as_ref().map_or(&[][..], |t| t.get());
        match b {
            Button::Up => {
                self.scroll.step(list.len(), -1);
            }
            Button::Down => {
                self.scroll.step(list.len(), 1);
            }
            Button::A | Button::Y => {
                if let Some(p) = self.whole(&got) {
                    screens::command(
                        cx,
                        Command::SpotifyPlay {
                            uri: p.uri.clone(),
                            then: Vec::new(),
                        },
                    );
                    if b == Button::Y {
                        screens::command(cx, Command::SetShuffle { on: true });
                    }
                } else {
                    play_tracks(cx, list, self.scroll.focus, b == Button::Y);
                }
            }
            Button::X => return Nav::Push(spotify_play::screen_of(cx)),
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return Nav::Push(ScreenId::S10k),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let g = cx.spotify.web.generation();
        if g != self.generation {
            self.generation = g;
            self.dirty = true;
            let got = self.tracks(cx);
            if self.whole(&got).is_none() {
                match got.1 {
                    Some(e) if self.told != Some(e) => {
                        self.told = Some(e);
                        return report(cx, e);
                    }
                    None => self.told = None,
                    _ => {}
                }
            }
        }
        Nav::Stay
    }

    fn loading(&self) -> bool {
        self.web.busy()
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        LIST_HINTS
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(f, cx, Some(&cx.t("player.tab.spotify")), "")?;
        chrome::footer(f, cx, LIST_HINTS)?;
        let (top, bottom) = (m.top_h, m.h as i32 - m.foot_h);
        let got = self.tracks(cx);
        let total = self.total(cx, &got.0);
        let whole = self.whole(&got).cloned();
        // The picture's address (None: the liked songs' tile).
        let (title, url, lines): (String, Option<String>, _) = match &self.source {
            Source::Liked => (
                cx.t("player.spotify.liked"),
                None,
                vec![(songs(cx, total), sub(cx), 1)],
            ),
            Source::Playlist(p) if whole.is_some() => {
                let mut l = vec![(
                    cx.i18n
                        .format("player.spotify.playlist_of", &[("owner", &p.owner)]),
                    sub(cx),
                    1,
                )];
                if !p.description.is_empty() {
                    l.push((p.description.clone(), small(cx), 2));
                }
                (p.name.clone(), Some(p.image.clone().unwrap_or_default()), l)
            }
            Source::Playlist(p) => (
                p.name.clone(),
                Some(p.image.clone().unwrap_or_default()),
                vec![(
                    cx.i18n
                        .format("player.spotify.own_playlist", &[("n", &total.to_string())]),
                    sub(cx),
                    1,
                )],
            ),
            Source::Album(a) => {
                let album = match &got.0 {
                    Some(Tracks::Album(p)) => p.album.clone(),
                    _ => a.clone(),
                };
                let mut facts = kind(cx, album.kind);
                if !album.year.is_empty() {
                    facts = format!("{facts} · {}", album.year);
                }
                let n = songs(cx, total);
                let secs: u64 = got
                    .0
                    .as_ref()
                    .map_or(0, |t| t.get().iter().map(|t| t.ms).sum::<u64>() / 1000);
                facts = if secs > 0
                    && got
                        .0
                        .as_ref()
                        .is_some_and(|t| t.get().len() as u32 >= total)
                {
                    let min = ((secs + 30) / 60).to_string();
                    format!(
                        "{facts} · {}",
                        cx.i18n.format(
                            "player.spotify.album_length",
                            &[("songs", &n), ("min", &min)]
                        )
                    )
                } else {
                    format!("{facts} · {n}")
                };
                let url = a.image.clone().or(album.image.clone()).unwrap_or_default();
                (
                    album.name.clone(),
                    Some(url),
                    vec![(album.artists.clone(), sub(cx), 1), (facts, small(cx), 2)],
                )
            }
        };
        let list = hero(
            f,
            cx,
            &Hero {
                pic: url.as_deref().map_or(Pic::Liked, Pic::Square),
                title: &title,
                lines,
                play_focus: whole.is_some(),
            },
            top,
            bottom,
        )?;
        let tracks = got.0.clone();
        match (&tracks, &whole) {
            (_, Some(_)) => whole_panel(f, cx, list)?,
            (None, None) => {
                let key = if got.1.is_some() {
                    "player.spotify.lib_failed"
                } else {
                    "player.spotify.list_loading"
                };
                ui::empty(f, cx, (list.y(), list.bottom()), &cx.t(key), None)?;
            }
            (Some(tracks), None) => {
                // An album's rows: number, title, length on one line.
                let numbered = matches!(self.source, Source::Album(_));
                let tracks = tracks.get();
                let row_h = if numbered { m.row_h } else { m.row2_h };
                let pitch = row_h + m.row_gap;
                let lines = fitting(cx, list.y(), list.bottom(), pitch);
                let first = self.scroll.view(tracks.len(), 1, lines);
                let now = playing_uri(cx).map(str::to_owned);
                let side = m.px(40.) as u32;
                let mut y = list.y();
                for (n, t) in tracks.iter().enumerate().skip(first).take(lines) {
                    let dur = ui::duration((t.ms / 1000) as u32);
                    let playing = now.as_deref() == Some(t.uri.as_str());
                    let mut row = Row::new(&t.name);
                    if numbered {
                        row.num = Some(n + 1);
                    } else {
                        row.sub = Some(&t.artists);
                        row.lead = Lead::Thumb(t.image.as_deref().unwrap_or(""), 40., 40.);
                    }
                    row.value = Some(&dur);
                    row.cover_side = side;
                    row.focus = n == self.scroll.focus;
                    row.playing = playing;
                    row.trail = if playing { Trail::Bars } else { Trail::None };
                    ui::row(
                        f,
                        cx,
                        Rect::new(list.x(), y, list.width(), row_h as u32),
                        &row,
                    )?;
                    y += pitch;
                }
            }
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
}

impl SpotifyList {
    /// The tracks as the web holds them now (`id()` has no `Cx`).
    fn tracks_now(&self) -> (Option<Tracks>, Option<ApiError>) {
        let Source::Playlist(p) = &self.source else {
            return (None, None);
        };
        let l = self.web.cached_tracks(&p.id);
        (l.ready().cloned().map(Tracks::List), l.failed())
    }
}

/// s33k's `.whole`: the dashed panel saying the playlist plays whole.
fn whole_panel(f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
    let m = cx.m;
    let r16 = 16. * m.scale;
    f.fill(area, r16, white(0x0A))?;
    dashed(f, area, r16, (m.scale.round() as i32).max(1), white(0x26))?;
    let width = m.px(330.).min(area.width() as i32 - 2 * m.px(16.));
    let gap = m.px(8.);
    let sub_st = sub(cx);
    let pitch = (f32::from(sub_st.size) * 1.35).round() as i32;
    let text = ui::wrap(f, &cx.t("player.spotify.whole_text"), sub_st, width, 4);
    let (ic, lh2) = (m.px(52.), line_h(h2(cx).size) as i32);
    let total = ic + gap + lh2 + gap + pitch * text.len() as i32;
    let mid_x = area.x() + area.width() as i32 / 2;
    let mut y = area.y() + (area.height() as i32 - total) / 2;
    f.fill(
        ui::square(mid_x, y + ic / 2, ic),
        ic as f32 / 2.,
        white(0x1F),
    )?;
    f.svg(
        icons::LIST_MUSIC,
        ui::square(mid_x, y + ic / 2, m.px(26.)),
        cx.theme.text_secondary,
    )?;
    y += ic + gap;
    text_at(
        f,
        &cx.t("player.spotify.whole_title"),
        h2(cx),
        area.x(),
        y + lh2 / 2,
        area.width() as i32,
        Align::Center,
    )?;
    y += lh2 + gap;
    for l in &text {
        text_at(
            f,
            l,
            sub_st,
            mid_x - width / 2,
            y + pitch / 2,
            width,
            Align::Center,
        )?;
        y += pitch;
    }
    Ok(())
}

// ------------------------------------------------------------ S33e

/// `controls.js`, `spArtist` (s33e's footer: A, Y, X, B).
const ARTIST_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::Y, "player.hint.shuffle"),
    (Hint::X, "player.hint.player"),
    (Hint::B, "player.hint.back"),
];

/// Where the focus is on an artist's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    Songs,
    Shelf,
}

/// S33e: an artist's page; its songs (a search for the artist: Spotify
/// gives no top tracks since February 2026) and the shelf of its albums
/// and singles. A plays from a song (the next ones queued) or opens an
/// album; Y shuffles the songs.
pub struct SpotifyArtist {
    web: crate::spotify::library::Web,
    artist: Artist,
    zone: Zone,
    songs: Scroll,
    shelf: Scroll,
    generation: u64,
    told: Option<ApiError>,
    dirty: bool,
}

impl SpotifyArtist {
    pub fn new(cx: &mut Cx) -> Self {
        let artist = match cx.pending.take() {
            Some(Open::SpotifyArtist(a)) => a,
            _ => Artist::default(),
        };
        let s = SpotifyArtist {
            web: cx.spotify.web.clone(),
            artist,
            zone: Zone::Songs,
            songs: Scroll::default(),
            shelf: Scroll::default(),
            generation: u64::MAX,
            told: None,
            dirty: true,
        };
        s.page(cx);
        s
    }

    fn page(&self, cx: &Cx) -> Load<ArtistPage> {
        cx.spotify.web.artist(&root(cx), &self.artist.id)
    }
}

impl Screen for SpotifyArtist {
    fn id(&self) -> ScreenId {
        ScreenId::S33e
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let page = self.page(cx).ready().cloned();
        let (songs, shelf) = page
            .as_ref()
            .map_or((0, 0), |p| (p.songs.len(), p.releases.len()));
        match (self.zone, b) {
            (Zone::Songs, Button::Down) if self.songs.focus + 1 >= songs && shelf > 0 => {
                self.zone = Zone::Shelf;
            }
            (Zone::Songs, Button::Down) => {
                self.songs.step(songs, 1);
            }
            (Zone::Songs, Button::Up) => {
                self.songs.step(songs, -1);
            }
            (Zone::Shelf, Button::Up) if songs > 0 => self.zone = Zone::Songs,
            (Zone::Shelf, Button::Left) => {
                self.shelf.step(shelf, -1);
            }
            (Zone::Shelf, Button::Right) => {
                self.shelf.step(shelf, 1);
            }
            (Zone::Songs, Button::A) => {
                if let Some(p) = &page {
                    play_tracks(cx, &p.songs, self.songs.focus, false);
                }
            }
            (Zone::Shelf, Button::A) => {
                if let Some(a) = page.as_ref().and_then(|p| p.releases.get(self.shelf.focus)) {
                    cx.pending = Some(Open::SpotifyAlbum(a.clone()));
                    return Nav::Push(ScreenId::S33f);
                }
            }
            (_, Button::Y) => {
                if let Some(p) = &page {
                    play_tracks(cx, &p.songs, 0, true);
                }
            }
            (_, Button::X) => return Nav::Push(spotify_play::screen_of(cx)),
            (_, Button::Start) => screens::command(cx, Command::Toggle),
            (_, Button::Select) => return Nav::Push(ScreenId::S10k),
            (_, Button::B) => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let g = cx.spotify.web.generation();
        if g != self.generation {
            self.generation = g;
            self.dirty = true;
            match self.page(cx).failed() {
                Some(e) if self.told != Some(e) => {
                    self.told = Some(e);
                    return report(cx, e);
                }
                None => self.told = None,
                _ => {}
            }
        }
        Nav::Stay
    }

    fn loading(&self) -> bool {
        self.web.busy()
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        ARTIST_HINTS
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(f, cx, Some(&cx.t("player.tab.spotify")), "")?;
        chrome::footer(f, cx, ARTIST_HINTS)?;
        let (top, bottom) = (m.top_h, m.h as i32 - m.foot_h);
        let load = self.page(cx);
        let page = load.ready().cloned();
        let artist = page.as_ref().map_or(&self.artist, |p| &p.artist);
        let url = artist
            .image
            .as_deref()
            .or(self.artist.image.as_deref())
            .unwrap_or("");
        let line = artist_line(cx, page.as_ref().map(|p| p.total));
        let name = if artist.name.is_empty() {
            self.artist.name.clone()
        } else {
            artist.name.clone()
        };
        let area = hero(
            f,
            cx,
            &Hero {
                pic: Pic::Round(url),
                title: &name,
                lines: vec![(line, sub(cx), 1)],
                play_focus: false,
            },
            top,
            bottom,
        )?;
        let Some(page) = page else {
            let key = if load.failed().is_some() {
                "player.spotify.lib_failed"
            } else {
                "player.spotify.list_loading"
            };
            ui::empty(f, cx, (area.y(), area.bottom()), &cx.t(key), None)?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        };
        // `.art2`: "Músicas", the songs, "Álbuns e singles", the shelf.
        let caps_st = crate::screens::spotify::caps(cx);
        let caps_h = line_h(caps_st.size) as i32;
        let gap6 = m.px(6.);
        let (card_w, cover, card_gap) = (m.px(88.), m.px(76.), m.px(12.));
        let ct = style(Face::Semibold, m.px(14.) as u16, cx.theme.text);
        let cs = small(cx);
        let card_h = m.px(3.) * 2
            + cover
            + m.px(2.)
            + line_h(ct.size) as i32
            + m.px(2.)
            + line_h(cs.size) as i32;
        let shelf_h = if page.releases.is_empty() {
            0
        } else {
            caps_h + gap6 + card_h
        };
        let x = area.x() + m.px(4.);
        let mut y = area.y();
        text_at(
            f,
            &cx.t("player.spotify.songs_caps").to_uppercase(),
            caps_st,
            x,
            y + caps_h / 2,
            area.width() as i32,
            Align::Left,
        )?;
        y += caps_h + gap6;
        let songs_bottom = area.bottom() - if shelf_h > 0 { shelf_h + gap6 } else { 0 };
        if page.songs.is_empty() {
            let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            ui::line(
                f,
                &cx.t("player.spotify.no_songs"),
                st,
                x,
                y,
                area.width() as i32,
            )?;
        } else {
            let pitch = m.row2_h + m.row_gap;
            let lines = fitting(cx, y, songs_bottom, pitch);
            let first = self.songs.view(page.songs.len(), 1, lines);
            let now = playing_uri(cx).map(str::to_owned);
            let mut ry = y;
            for (n, t) in page.songs.iter().enumerate().skip(first).take(lines) {
                let dur = ui::duration((t.ms / 1000) as u32);
                let playing = now.as_deref() == Some(t.uri.as_str());
                let mut row = Row::new(&t.name);
                row.sub = Some(&t.album);
                row.value = Some(&dur);
                row.lead = Lead::Thumb(t.image.as_deref().unwrap_or(""), 40., 40.);
                row.cover_side = m.px(40.) as u32;
                row.focus = self.zone == Zone::Songs && n == self.songs.focus;
                row.playing = playing;
                row.trail = if playing { Trail::Bars } else { Trail::None };
                ui::row(
                    f,
                    cx,
                    Rect::new(area.x(), ry, area.width(), m.row2_h as u32),
                    &row,
                )?;
                ry += pitch;
            }
        }
        if shelf_h > 0 {
            let mut y = area.bottom() - shelf_h;
            text_at(
                f,
                &cx.t("player.spotify.releases_caps").to_uppercase(),
                caps_st,
                x,
                y + caps_h / 2,
                area.width() as i32,
                Align::Left,
            )?;
            y += caps_h + gap6;
            let fit = ((area.width() as i32 + card_gap) / (card_w + card_gap)).max(1) as usize;
            let first = self.shelf.view(page.releases.len(), fit, 1) * fit;
            let mut cxx = area.x();
            for (n, a) in page.releases.iter().enumerate().skip(first).take(fit) {
                let card = Rect::new(cxx, y, card_w as u32, card_h as u32);
                if self.zone == Zone::Shelf && n == self.shelf.focus {
                    f.fill(card, 10. * m.scale, white(0x29))?;
                    ui::ring(f, cx, card, 10. * m.scale, 2.)?;
                }
                let p = m.px(3.);
                let pic = Rect::new(cxx + p, y + p, cover as u32, cover as u32);
                ui::picture(
                    f,
                    cx,
                    a.image.as_deref().unwrap_or(""),
                    cover as u32,
                    pic,
                    8. * m.scale,
                    Icon::Svg(icons::DISC_3),
                )?;
                let mut ty = pic.bottom() + m.px(2.);
                ty += ui::line(f, &a.name, ct, cxx + p, ty, card_w - 2 * p)? + m.px(2.);
                let when = if a.kind == AlbumKind::Single {
                    kind(cx, a.kind)
                } else {
                    a.year.clone()
                };
                ui::line(f, &when, cs, cxx + p, ty, card_w - 2 * p)?;
                cxx += card_w + card_gap;
            }
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
}

/// A dashed hairline `w` px wide around `rect` (`border: 1px dashed`);
/// the corners' arcs are left out (4 on, 3 off).
fn dashed(
    f: &mut Frame,
    rect: Rect,
    radius: f32,
    w: i32,
    ink: archr_ui::theme::Rgba,
) -> Result<(), String> {
    let s = f32::max(1., w as f32);
    let (on, off) = ((4. * s) as i32, (3. * s) as i32);
    let r = radius as i32;
    let (x0, y0, x1, y1) = (rect.x(), rect.y(), rect.right(), rect.bottom());
    let mut x = x0 + r;
    while x < x1 - r {
        let len = on.min(x1 - r - x) as u32;
        f.fill(Rect::new(x, y0, len, w as u32), 0., ink)?;
        f.fill(Rect::new(x, y1 - w, len, w as u32), 0., ink)?;
        x += on + off;
    }
    let mut y = y0 + r;
    while y < y1 - r {
        let len = on.min(y1 - r - y) as u32;
        f.fill(Rect::new(x0, y, w as u32, len), 0., ink)?;
        f.fill(Rect::new(x1 - w, y, w as u32, len), 0., ink)?;
        y += on + off;
    }
    Ok(())
}

// ------------------------------------------------------------ S33c

/// `controls.js`, `spSearch`.
const SEARCH_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::Start, "player.hint.search"),
    (Hint::X, "player.hint.erase"),
    (Hint::B, "player.hint.back"),
];

/// S33c: Spotify's search, run on START (or Buscar); the results above
/// the keyboard, two columns (one when square).
pub struct SpotifySearch {
    web: crate::spotify::library::Web,
    kb: Keyboard,
    /// The words searched last (the results shown are theirs).
    asked: String,
    in_results: bool,
    scroll: Scroll,
    cols: usize,
    generation: u64,
    told: Option<ApiError>,
    dirty: bool,
}

impl SpotifySearch {
    pub fn new(cx: &mut Cx) -> Self {
        let query = match cx.pending.take() {
            Some(Open::SpotifySearch(q)) => q,
            _ => String::new(),
        };
        let mut s = SpotifySearch {
            web: cx.spotify.web.clone(),
            kb: Keyboard::new(Mode::Search, query.clone()),
            asked: String::new(),
            in_results: false,
            scroll: Scroll::default(),
            cols: if cx.m.class == Class::Square { 1 } else { 2 },
            generation: u64::MAX,
            told: None,
            dirty: true,
        };
        if !query.trim().is_empty() {
            s.run(cx, query);
        }
        s
    }

    fn run(&mut self, cx: &Cx, q: String) {
        let q = q.trim().to_owned();
        if q.is_empty() {
            return;
        }
        cx.spotify.web.search(&root(cx), &q);
        self.asked = q;
        self.scroll = Scroll::default();
        self.in_results = false;
        self.told = None;
    }

    fn results(&self, cx: &Cx) -> Load<Vec<Hit>> {
        match cx.spotify.web.found() {
            Some((q, l)) if q == self.asked => l,
            _ => Load::Idle,
        }
    }

    /// A song plays; an album or an artist opens its page.
    fn open(cx: &mut Cx, hit: &Hit) -> Nav {
        let id = hit.uri.rsplit(':').next().unwrap_or_default().to_owned();
        match hit.kind {
            HitKind::Track => {
                screens::command(
                    cx,
                    Command::SpotifyPlay {
                        uri: hit.uri.clone(),
                        then: Vec::new(),
                    },
                );
                Nav::Stay
            }
            HitKind::Album => {
                cx.pending = Some(Open::SpotifyAlbum(Album {
                    id,
                    uri: hit.uri.clone(),
                    name: hit.name.clone(),
                    artists: hit.sub.clone(),
                    image: hit.image.clone(),
                    ..Album::default()
                }));
                Nav::Push(ScreenId::S33f)
            }
            HitKind::Artist => {
                cx.pending = Some(Open::SpotifyArtist(Artist {
                    id,
                    uri: hit.uri.clone(),
                    name: hit.name.clone(),
                    image: hit.image.clone(),
                }));
                Nav::Push(ScreenId::S33e)
            }
        }
    }
}

impl Screen for SpotifySearch {
    fn id(&self) -> ScreenId {
        ScreenId::S33c
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let hits = self.results(cx).ready().cloned().unwrap_or_default();
        match b {
            Button::R => {
                self.kb = Keyboard::new(Mode::Search, String::new());
                return Nav::Stay;
            }
            Button::X => {
                self.kb.handle(Button::Y);
                return Nav::Stay;
            }
            Button::Start => {
                let q = self.kb.text().to_owned();
                self.run(cx, q);
                return Nav::Stay;
            }
            Button::B if self.in_results => {
                self.in_results = false;
                return Nav::Stay;
            }
            Button::B => return Nav::Pop,
            Button::Select | Button::L | Button::Y => return Nav::Stay,
            _ => {}
        }
        if self.in_results {
            let (len, cols) = (hits.len(), self.cols.max(1));
            match b {
                Button::Up if self.scroll.focus >= cols => self.scroll.focus -= cols,
                Button::Down => {
                    if self.scroll.focus + cols < len {
                        self.scroll.focus += cols;
                    } else {
                        self.in_results = false;
                    }
                }
                Button::Left if !self.scroll.focus.is_multiple_of(cols) => self.scroll.focus -= 1,
                Button::Right
                    if self.scroll.focus % cols + 1 < cols && self.scroll.focus + 1 < len =>
                {
                    self.scroll.focus += 1
                }
                Button::A => {
                    if let Some(h) = hits.get(self.scroll.focus) {
                        return Self::open(cx, h);
                    }
                }
                _ => {}
            }
            return Nav::Stay;
        }
        if b == Button::Up && self.kb.selected().0 == 0 && !hits.is_empty() {
            self.in_results = true;
            self.scroll.clamp(hits.len());
            return Nav::Stay;
        }
        if let Some(q) = self.kb.handle(b) {
            self.run(cx, q);
        }
        Nav::Stay
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let g = cx.spotify.web.generation();
        if g != self.generation {
            self.generation = g;
            self.dirty = true;
            if let Some(e) = self.results(cx).failed() {
                if self.told != Some(e) {
                    self.told = Some(e);
                    return report(cx, e);
                }
            }
        }
        Nav::Stay
    }

    fn loading(&self) -> bool {
        self.web.busy()
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        SEARCH_HINTS
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        self.cols = if m.class == Class::Square { 1 } else { 2 };
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.tab.spotify")),
            &cx.t("player.title.search"),
        )?;
        chrome::footer(f, cx, SEARCH_HINTS)?;
        let top = m.top_h;
        let bottom = m.h as i32 - m.foot_h;
        let width = m.w as i32 - 2 * m.pad;
        // `.se .hd`: the field and Spotify's logo, 10 apart.
        let lw = logo_w(cx, 20.);
        let field_w = width - lw - m.px(10.);
        let field_bottom =
            crate::screens::search::field_narrow(f, cx, self.kb.text(), top, field_w)?;
        logo(
            f,
            cx,
            m.pad + field_w + m.px(10.),
            top + (field_bottom - top) / 2,
            20.,
            GREEN,
        )?;
        let kb_top = crate::screens::search::keyboard(
            f,
            cx,
            &self.kb,
            bottom,
            &cx.t("player.title.search"),
        )?;
        let res_top = field_bottom + m.px(8.);
        let res_bottom = kb_top - m.px(8.);
        let load = self.results(cx);
        let hits = load.ready().cloned().unwrap_or_default();
        if hits.is_empty() {
            let key = match (&load, self.asked.is_empty()) {
                (_, true) | (Load::Idle, _) => "player.spotify.search_hint",
                (Load::Loading, _) => "player.spotify.searching",
                (Load::Failed(_), _) => "player.spotify.lib_failed",
                (Load::Ready(_), _) => "player.spotify.search_none",
            };
            let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            let h = line_h(st.size) as i32;
            ui::line_centered(
                f,
                &cx.t(key),
                st,
                m.pad,
                (res_top + res_bottom - h) / 2,
                width,
            )?;
        } else {
            let cols = self.cols;
            let (gap_y, gap_x) = (m.px(6.), m.px(10.));
            let cell_w = (width - gap_x * (cols as i32 - 1)) / cols as i32;
            let pitch = m.row2_h + gap_y;
            let lines = (((res_bottom - res_top + gap_y) / pitch).max(1)) as usize;
            let first = self.scroll.view(hits.len(), cols, lines) * cols;
            let last = hits.len().min(first + lines * cols);
            let side = m.px(36.) as u32;
            for (n, h) in hits[first..last].iter().enumerate() {
                let col = (n % cols) as i32;
                let line = (n / cols) as i32;
                let sub = match h.kind {
                    HitKind::Track => cx
                        .i18n
                        .format("player.spotify.hit_song", &[("artist", &h.sub)]),
                    HitKind::Album => cx
                        .i18n
                        .format("player.spotify.hit_album", &[("artist", &h.sub)]),
                    HitKind::Artist => cx.t("player.spotify.hit_artist"),
                };
                let url = h.image.as_deref().unwrap_or("");
                let mut row = Row::new(&h.name);
                row.sub = Some(&sub);
                row.lead = if h.kind == HitKind::Artist {
                    Lead::Round(url, 36.)
                } else {
                    Lead::Thumb(url, 36., 36.)
                };
                row.cover_side = side;
                row.fill = Some(white(0x0D));
                row.focus = self.in_results && first + n == self.scroll.focus;
                let rect = Rect::new(
                    m.pad + col * (cell_w + gap_x),
                    res_top + line * pitch,
                    cell_w as u32,
                    m.row2_h as u32,
                );
                ui::row(f, cx, rect, &row)?;
            }
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
}

// ------------------------------------------------------------ S33d

/// `controls.js`, `spLink`.
const LINK_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.new_pin"),
    (Hint::B, "player.hint.not_now"),
];
/// s33m's footer: the login on the phone, nothing to press but B.
const WAIT_HINTS: &[(Hint, &str)] = &[(Hint::B, "player.hint.not_now")];
/// `controls.js`, `spOffline` (s33n).
const NO_LAN_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.retry"),
    (Hint::B, "player.hint.back"),
];

/// How the login on the phone ended.
enum Linked {
    Done,
    Denied,
    TimedOut,
    Failed,
}

/// The login after the Client ID: the relay asked every 3 s, the code
/// exchanged, the tokens saved, off the render thread.
struct Login {
    rx: Receiver<Linked>,
    stop: Arc<AtomicBool>,
}

impl Drop for Login {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// S33d: the page for the Client ID (QR, address, PIN); once the phone
/// sent it, the phone goes to Spotify's login and the console waits for
/// the relay.
pub struct SpotifyLink {
    page: Option<Box<dyn Pairing>>,
    pkce: Option<webapi::Pkce>,
    url: String,
    address: String,
    pin: String,
    login: Option<Login>,
    /// No page could start (no network for the phone): S33n.
    no_lan: bool,
    spin_from: Instant,
    frame: u32,
    dirty: bool,
}

impl SpotifyLink {
    pub fn new(cx: &mut Cx) -> Self {
        let mut s = SpotifyLink {
            page: None,
            pkce: None,
            url: String::new(),
            address: String::new(),
            pin: String::new(),
            login: None,
            no_lan: false,
            spin_from: Instant::now(),
            frame: 0,
            dirty: true,
        };
        s.start(cx);
        s
    }

    /// A new login: a new PKCE pair and state, a new page.
    fn start(&mut self, cx: &mut Cx) {
        self.page = None;
        self.login = None;
        self.dirty = true;
        let pkce = match webapi::Pkce::new() {
            Ok(p) => p,
            Err(e) => {
                log::warn!("spotify link: no randomness: {}", e.kind());
                return;
            }
        };
        let (state, challenge) = (pkce.state.clone(), pkce.challenge.clone());
        let next: crate::spotify::pair::Next =
            Box::new(move |id: &str| webapi::authorize_url(id, &state, &challenge));
        match (cx.spotify.link_page)(cx.i18n.language(), next) {
            Ok(p) => {
                self.url = p.url();
                self.address = p.address();
                self.pin = p.pin();
                self.page = Some(p);
                self.no_lan = false;
            }
            Err(e) => {
                log::info!("spotify link: no page: {}", e.kind());
                self.url.clear();
                self.address = "—".into();
                self.pin = "—".into();
                self.no_lan = true;
            }
        }
        self.pkce = Some(pkce);
    }

    /// The Client ID came: wait for the login on the phone.
    fn wait_login(&mut self, cx: &Cx, client_id: String) {
        let Some(pkce) = self.pkce.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let halt = Arc::clone(&stop);
        let (api, ep) = (cx.spotify.web.api(), cx.spotify.web.endpoints().clone());
        let root = root(cx);
        let spawned = std::thread::Builder::new()
            .name("spotify-login".into())
            .spawn(move || {
                let until = Instant::now() + webapi::RELAY_FOR;
                let out = loop {
                    if halt.load(Ordering::SeqCst) {
                        return;
                    }
                    if Instant::now() >= until {
                        break Linked::TimedOut;
                    }
                    match webapi::relay(&*api, &ep, &pkce.state) {
                        Ok(webapi::Relay::Code(code)) => {
                            break match webapi::exchange(
                                &*api,
                                &ep,
                                &client_id,
                                &code,
                                &pkce.verifier,
                                webapi::now(),
                            ) {
                                Ok(tokens) => {
                                    let link = webapi::Link { client_id, tokens };
                                    match webapi::save(&root, &link) {
                                        Ok(()) => Linked::Done,
                                        Err(e) => {
                                            log::warn!("spotify link: cannot save: {}", e.kind());
                                            Linked::Failed
                                        }
                                    }
                                }
                                Err(_) => Linked::Failed,
                            };
                        }
                        Ok(webapi::Relay::Denied) => break Linked::Denied,
                        // Not yet, or the network blinked: ask again.
                        Ok(webapi::Relay::Waiting) | Err(_) => {}
                    }
                    let wake = Instant::now() + webapi::RELAY_EVERY;
                    while Instant::now() < wake && !halt.load(Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                };
                let _ = tx.send(out);
            });
        match spawned {
            Ok(_) => self.login = Some(Login { rx, stop }),
            Err(e) => log::warn!("spotify link: cannot start the login: {e}"),
        }
    }
}

impl Screen for SpotifyLink {
    fn id(&self) -> ScreenId {
        if self.login.is_some() {
            ScreenId::S33m
        } else if self.no_lan {
            ScreenId::S33n
        } else {
            ScreenId::S33d
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::A => {
                if let Some(p) = self.page.as_mut() {
                    self.pin = p.change_pin();
                } else if self.login.is_none() {
                    self.start(cx);
                }
                Nav::Stay
            }
            Button::B => Nav::Replace(ScreenId::S32a),
            Button::L => screens::tab_step(cx, ScreenId::S33d, -1),
            Button::R => screens::tab_step(cx, ScreenId::S33d, 1),
            _ => Nav::Stay,
        }
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        if let Some(p) = self.page.as_mut() {
            match p.poll() {
                Some(Received::ClientId(id)) => {
                    self.page = None;
                    self.dirty = true;
                    self.wait_login(cx, id);
                }
                Some(Received::NewPin(pin)) => {
                    self.pin = pin;
                    self.dirty = true;
                }
                Some(_) => {}
                None if !p.running() => {
                    // The page's ten minutes ran out: a new one.
                    self.start(cx);
                }
                None => {}
            }
        }
        let done = self.login.as_ref().and_then(|l| l.rx.try_recv().ok());
        if let Some(done) = done {
            self.login = None;
            match done {
                Linked::Done => {
                    cx.spotify.web.reload();
                    cx.say(cx.t("player.spotify.linked"));
                    return Nav::Replace(ScreenId::S33a);
                }
                Linked::Denied => cx.say(cx.t("player.spotify.login_denied")),
                Linked::TimedOut => cx.say(cx.t("player.spotify.login_timeout")),
                Linked::Failed => cx.say(cx.t("player.spotify.login_failed")),
            }
            self.start(cx);
        }
        if self.login.is_some() {
            let frame = (self.spin_from.elapsed().as_millis()
                / crate::screens::radio::SPIN_EVERY.as_millis()) as u32
                % crate::screens::radio::SPIN_FRAMES;
            if frame != self.frame {
                self.frame = frame;
                self.dirty = true;
            }
        }
        Nav::Stay
    }

    fn wake_at(&self) -> Option<Instant> {
        self.login
            .as_ref()
            .map(|_| Instant::now() + crate::screens::radio::SPIN_EVERY)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn playback(&mut self, _cx: &Cx) {}

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match self.id() {
            ScreenId::S33m => WAIT_HINTS,
            ScreenId::S33n => NO_LAN_HINTS,
            _ => LINK_HINTS,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let (top, bottom) = ui::tab_chrome(f, cx, screens::tab_of(ScreenId::S33d), self.hints())?;
        if self.no_lan && self.login.is_none() {
            spotify_play::draw_offline_with(
                f,
                cx,
                (top, bottom),
                "player.spotify.no_lan_title",
                "player.spotify.no_lan_text",
            )?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        let waiting = self.login.is_some();
        let square = m.class == Class::Square;
        let side = m.px(160.);
        let gap = m.px(22.);
        let full = m.w as i32 - 2 * m.pad;
        let in_w = if square { full } else { full - side - gap };
        let h1s = h1(cx);
        let subs = sub(cx);
        let sub_pitch = (15. * 1.35 * m.scale).round() as i32;
        let (title_key, text_key) = if waiting {
            (
                "player.spotify.link_title_wait",
                "player.spotify.link_text_wait",
            )
        } else {
            ("player.spotify.link_title", "player.spotify.link_text")
        };
        let text = ui::wrap(f, &cx.t(text_key), subs, in_w, 3);
        let row_h = m.px(40.);
        let g_h = group_h(cx, 2, row_h);
        let note_st = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let note_h = line_h(note_st.size) as i32;
        let d = m.px(22.);
        let gap8 = m.px(8.);
        let lh1 = m.px(25.);
        // s33m: the waiting line, then the code's 10 minutes.
        let wait_h = if waiting { d + gap8 } else { 0 };
        let in_h =
            lh1 + gap8 + sub_pitch * text.len() as i32 + gap8 + g_h + gap8 + wait_h + note_h.max(d);
        let (qr_rect, in_x, mut y) = if square {
            let total = side + gap + in_h;
            let y0 = top + ((bottom - top) - total).max(0) / 2;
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
        if self.url.is_empty() {
            f.fill(qr_rect, 16. * m.scale, white(0xFF))?;
        } else {
            qr(f, cx, &self.url, qr_rect)?;
        }
        text_at(
            f,
            &cx.t(title_key),
            h1s,
            in_x,
            y + lh1 / 2,
            in_w,
            Align::Left,
        )?;
        y += lh1 + gap8;
        for l in &text {
            text_at(f, l, subs, in_x, y + sub_pitch / 2, in_w, Align::Left)?;
            y += sub_pitch;
        }
        y += gap8;
        let rects = group(f, cx, Rect::new(in_x, y, in_w as u32, g_h as u32), 2, row_h)?;
        let rows = if waiting {
            [
                (
                    cx.t("player.spotify.client_id"),
                    cx.t("player.spotify.received"),
                    icons::CIRCLE_CHECK,
                ),
                (
                    cx.t("player.spotify.login_row"),
                    cx.t("player.spotify.on_the_phone"),
                    icons::SMARTPHONE,
                ),
            ]
        } else {
            [
                (
                    cx.t("player.spotify.address"),
                    self.address.clone(),
                    icons::LINK,
                ),
                (
                    cx.t("player.spotify.pin"),
                    self.pin.clone(),
                    icons::KEY_ROUND,
                ),
            ]
        };
        for (n, (r, (title, value, glyph))) in rects.iter().zip(&rows).enumerate() {
            let value = value.as_str();
            let mut row = Row::new(title);
            row.lead = Lead::Glyph(Icon::Svg(glyph));
            row.focus = n == 1 && !waiting;
            ui::row(f, cx, *r, &row)?;
            // The value in the mono face (s33m: plain; "recebido" green).
            let st = match (waiting, n) {
                (false, _) => style(Face::Mono, m.hint_px, cx.theme.text_secondary),
                (true, 0) => style(Face::Regular, m.hint_px, GREEN),
                (true, _) => style(Face::Regular, m.hint_px, cx.theme.text_secondary),
            };
            let mid = r.y() + r.height() as i32 / 2;
            let w = f.measure(value, st) as i32;
            text_at(
                f,
                value,
                st,
                r.right() - m.px(12.) - w,
                mid,
                w + 1,
                Align::Left,
            )?;
        }
        y += g_h + gap8;
        if waiting {
            // `.lk .wait`: the spinner and 15 px text, 10 apart.
            let mid = y + d / 2;
            spinner(f, cx, in_x, mid, self.frame)?;
            let ws = style(Face::Regular, m.px(15.) as u16, cx.theme.text);
            text_at(
                f,
                &cx.t("player.spotify.link_waiting"),
                ws,
                in_x + d + m.px(10.),
                mid,
                in_w - d - m.px(10.),
                Align::Left,
            )?;
            y += d + gap8;
        }
        let mid = y + note_h.max(d) / 2;
        let i = m.px(16.);
        f.svg(
            icons::CLOCK,
            ui::square(in_x + i / 2, mid, i),
            cx.theme.text_secondary,
        )?;
        text_at(
            f,
            &cx.t(if waiting {
                "player.spotify.code_10min"
            } else {
                "player.spotify.link_note"
            }),
            note_st,
            in_x + i + gap8,
            mid,
            in_w - i - gap8,
            Align::Left,
        )?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
}

/// The library's screen for `id`.
pub fn build(id: ScreenId, cx: &mut Cx) -> Box<dyn Screen> {
    use ScreenId::*;
    match id {
        S33b | S33f | S33k | S33l => Box::new(SpotifyList::new(cx)),
        S33c => Box::new(SpotifySearch::new(cx)),
        S33d | S33m | S33n => Box::new(SpotifyLink::new(cx)),
        S33e => Box::new(SpotifyArtist::new(cx)),
        _ => Box::new(SpotifyLists::new(cx, id)),
    }
}
