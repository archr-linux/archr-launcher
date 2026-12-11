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
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::icons;
use crate::screens::spotify::{
    btn_w, button, group, group_h, h1, logo, logo_w, qr, root, spinner, sub, text_at, Btn, GREEN,
};
use crate::screens::spotify_play;
use crate::screens::ui::{self, Icon, Lead, Row, Scroll, Trail};
use crate::screens::{self, Open};
use crate::spotify::library::Load;
use crate::spotify::pair::Received;
use crate::spotify::webapi::{self, ApiError, Hit, HitKind, Playlist, Track};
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

/// `controls.js`, `spLib`.
const LIB_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::Y, "player.hint.search"),
    (Hint::X, "player.hint.player"),
    (Hint::B, "player.hint.back"),
];

/// S33a: the liked songs first, then the playlists; the focused one at
/// the side.
pub struct SpotifyLists {
    web: crate::spotify::library::Web,
    scroll: Scroll,
    generation: u64,
    /// The error last told (once per failure).
    told: Option<ApiError>,
    dirty: bool,
}

impl SpotifyLists {
    pub fn new(cx: &mut Cx) -> Self {
        cx.spotify.web.retry();
        let mut s = SpotifyLists {
            web: cx.spotify.web.clone(),
            scroll: Scroll::default(),
            generation: u64::MAX,
            told: None,
            dirty: true,
        };
        s.ask(cx);
        s
    }

    fn ask(&mut self, cx: &Cx) -> (Load<Vec<Playlist>>, Option<u32>) {
        let r = root(cx);
        let lists = cx.spotify.web.playlists(&r);
        let count = cx.spotify.web.liked_count(&r);
        (lists, count)
    }

    /// Rows: the liked songs, then every playlist.
    fn len(&self, lists: &Load<Vec<Playlist>>) -> usize {
        1 + lists.ready().map_or(0, |l| l.len())
    }
}

impl Screen for SpotifyLists {
    fn id(&self) -> ScreenId {
        ScreenId::S33a
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let (lists, _) = self.ask(cx);
        let len = self.len(&lists);
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
            }
            Button::Down => {
                self.scroll.step(len, 1);
            }
            Button::A => {
                cx.pending = Some(match self.scroll.focus {
                    0 => Open::SpotifyLiked,
                    n => match lists.ready().and_then(|l| l.get(n - 1)) {
                        Some(p) => Open::SpotifyPlaylist(p.clone()),
                        None => return Nav::Stay,
                    },
                });
                return Nav::Push(ScreenId::S33b);
            }
            Button::Y => {
                cx.pending = Some(Open::SpotifySearch(String::new()));
                return Nav::Push(ScreenId::S33c);
            }
            Button::X => return Nav::Push(spotify_play::screen_of(cx)),
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return Nav::Push(ScreenId::S10k),
            Button::L => return screens::tab_step(cx, ScreenId::S33a, -1),
            Button::R => return screens::tab_step(cx, ScreenId::S33a, 1),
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
            let (lists, _) = self.ask(cx);
            match lists.failed() {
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
        LIB_HINTS
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let (top, bottom) = ui::tab_chrome(f, cx, screens::tab_of(ScreenId::S33a), LIB_HINTS)?;
        let (lists, count) = self.ask(cx);
        let ready = lists.ready().cloned();
        if ready.is_none() {
            let title = match lists {
                Load::Failed(_) => cx.t("player.spotify.lib_failed"),
                _ => cx.t("player.spotify.lib_loading"),
            };
            ui::empty(f, cx, (top, bottom), &title, None)?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        let lists = ready.unwrap_or_default();
        let len = 1 + lists.len();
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
        let pitch = m.row2_h + m.row_gap;
        let lines = fitting(cx, list.y(), list.bottom(), pitch);
        let first = self.scroll.view(len, 1, lines);
        let liked_title = cx.t("player.spotify.liked");
        let liked_sub = count.map(|n| songs(cx, n)).unwrap_or_default();
        let cover_side = m.px(40.) as u32;
        let mut y = list.y();
        for n in first..len.min(first + lines) {
            let focus = n == self.scroll.focus;
            let rect = Rect::new(list.x(), y, list.width(), m.row2_h as u32);
            if n == 0 {
                let mut row = Row::new(&liked_title);
                row.sub = Some(&liked_sub);
                row.lead = Lead::Liked(40.);
                row.trail = Trail::Chevron;
                row.focus = focus;
                ui::row(f, cx, rect, &row)?;
            } else {
                let p = &lists[n - 1];
                let s = songs(cx, p.total);
                let mut row = Row::new(&p.name);
                row.sub = Some(&s);
                row.lead = Lead::Thumb(p.image.as_deref().unwrap_or(""), 40., 40.);
                row.cover_side = cover_side;
                row.trail = Trail::Chevron;
                row.focus = focus;
                ui::row(f, cx, rect, &row)?;
            }
            y += pitch;
        }
        // The side: the focused one's picture, name, kind and Spotify's logo.
        let (title, line) = match self.scroll.focus {
            0 => (liked_title.clone(), liked_sub.clone()),
            n => match lists.get(n - 1) {
                Some(p) => (
                    p.name.clone(),
                    cx.i18n.format(
                        "player.spotify.playlist_songs",
                        &[("n", &p.total.to_string())],
                    ),
                ),
                None => (String::new(), String::new()),
            },
        };
        let pic = Rect::new(art.x(), art.y(), side as u32, side as u32);
        let r8 = 8. * m.scale;
        match self.scroll.focus {
            0 => ui::liked_tile(f, pic, r8, side * 36 / 100)?,
            n => {
                let url = lists
                    .get(n - 1)
                    .and_then(|p| p.image.clone())
                    .unwrap_or_default();
                ui::picture(f, cx, &url, side as u32, pic, r8, Icon::Svg(icons::MUSIC))?;
            }
        }
        let st_sub = sub(cx);
        let (gap3, h2s) = (m.px(3.), h2(cx));
        let lh2 = line_h(h2s.size) as i32;
        let lsub = line_h(st_sub.size) as i32;
        let logo_h = m.px(20.);
        if square {
            let x = art.x() + side + m.px(14.);
            let w = art.right() - x;
            let total = lh2 + gap3 + lsub + m.px(2.) + gap3 + logo_h;
            let mut ty = art.y() + (side - total) / 2;
            ty += ui::line(f, &title, h2s, x, ty, w)? + gap3;
            ty += ui::line(f, &line, st_sub, x, ty, w)? + gap3 + m.px(2.);
            logo(f, cx, x, ty + logo_h / 2, 20., GREEN)?;
        } else {
            // `.side`'s gap and the heading's margin.
            let mut ty = pic.bottom() + m.px(12.);
            ty += ui::line(f, &title, h2s, art.x(), ty, side)? + gap3;
            ty += ui::line(f, &line, st_sub, art.x(), ty, side)? + gap3 + m.px(4.);
            logo(f, cx, art.x(), ty + logo_h / 2, 20., GREEN)?;
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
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
}

/// S33b: a list opened, its tracks; A plays from the focused one.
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

    fn tracks(&self, cx: &Cx) -> Load<Vec<Track>> {
        let r = root(cx);
        match &self.source {
            Source::Liked => cx.spotify.web.liked(&r).0,
            Source::Playlist(p) => cx.spotify.web.tracks(&r, &p.id),
        }
    }

    /// A playlist whose tracks Spotify does not list (one the user only
    /// follows: February 2026) plays whole.
    fn whole(&self, load: &Load<Vec<Track>>) -> Option<&Playlist> {
        let Source::Playlist(p) = &self.source else {
            return None;
        };
        match load {
            Load::Ready(l) if l.is_empty() => Some(p),
            Load::Failed(ApiError::Other(403 | 404)) => Some(p),
            _ => None,
        }
    }

    fn total(&self, cx: &Cx, load: &Load<Vec<Track>>) -> u32 {
        match &self.source {
            Source::Liked => cx
                .spotify
                .web
                .liked(&root(cx))
                .1
                .unwrap_or_else(|| load.ready().map_or(0, |l| l.len() as u32)),
            Source::Playlist(p) => p.total,
        }
    }
}

impl Screen for SpotifyList {
    fn id(&self) -> ScreenId {
        ScreenId::S33b
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let load = self.tracks(cx);
        let uris: Vec<String> = load
            .ready()
            .map(|l| l.iter().map(|t| t.uri.clone()).collect())
            .unwrap_or_default();
        match b {
            Button::Up => {
                self.scroll.step(uris.len(), -1);
            }
            Button::Down => {
                self.scroll.step(uris.len(), 1);
            }
            Button::A | Button::Y => {
                if let Some(p) = self.whole(&load) {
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
                } else if !uris.is_empty() {
                    let cmd = if b == Button::A {
                        play_command(&uris, self.scroll.focus.min(uris.len() - 1))
                    } else {
                        play_command(&shuffled(&uris), 0)
                    };
                    screens::command(cx, cmd);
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
            let load = self.tracks(cx);
            if self.whole(&load).is_none() {
                match load.failed() {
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
        let load = self.tracks(cx);
        let total = self.total(cx, &load);
        let (title, image) = match &self.source {
            Source::Liked => (cx.t("player.spotify.liked"), None),
            Source::Playlist(p) => (p.name.clone(), p.image.clone()),
        };
        let square = m.class == Class::Square;
        let hero_w = if square { m.px(130.) } else { m.px(200.) };
        let gap = m.px(18.);
        let full = m.w as i32 - 2 * m.pad;
        // The hero: picture, title, count, logo, Tocar and the shuffle.
        let r8 = 8. * m.scale;
        let lh1 = m.px(25.);
        let lsub = line_h(sub(cx).size) as i32;
        let logo_h = m.px(20.);
        let btn_h = m.px(40.);
        let (list, texts_x, texts_y, texts_w, pic) = if square {
            let hero_h = hero_w;
            let pic = Rect::new(m.pad, top, hero_w as u32, hero_w as u32);
            let x = m.pad + hero_w + m.px(16.);
            let lt = top + hero_h + gap;
            (
                Rect::new(m.pad, lt, full as u32, (bottom - lt).max(1) as u32),
                x,
                top,
                full - hero_w - m.px(16.),
                pic,
            )
        } else {
            let pic = Rect::new(m.pad, top, hero_w as u32, hero_w as u32);
            let lx = m.pad + hero_w + gap;
            (
                Rect::new(
                    lx,
                    top,
                    (full - hero_w - gap) as u32,
                    (bottom - top).max(1) as u32,
                ),
                m.pad,
                pic.bottom() + m.px(6.),
                hero_w,
                pic,
            )
        };
        match &image {
            None => ui::liked_tile(f, pic, r8, pic.width() as i32 * 36 / 100)?,
            Some(url) => ui::picture(f, cx, url, pic.width(), pic, r8, Icon::Svg(icons::MUSIC))?,
        }
        // `.ab .hero`: 6 apart (`.sq`: the grid's row gap, 4).
        let gap6 = if square { m.px(4.) } else { m.px(6.) };
        let block = lh1 + gap6 + lsub + gap6 + logo_h + gap6 + m.px(4.) + btn_h;
        let mut ty = if square {
            texts_y + (hero_w - block).max(0) / 2
        } else {
            texts_y
        };
        let h1s = h1(cx);
        text_at(f, &title, h1s, texts_x, ty + lh1 / 2, texts_w, Align::Left)?;
        ty += lh1 + gap6;
        text_at(
            f,
            &songs(cx, total),
            sub(cx),
            texts_x,
            ty + lsub / 2,
            texts_w,
            Align::Left,
        )?;
        ty += lsub + gap6;
        logo(f, cx, texts_x, ty + logo_h / 2, 20., GREEN)?;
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
        let prect = Rect::new(texts_x, ty, pw.max(1) as u32, btn_h as u32);
        f.fill(prect, btn_h as f32 / 2. - 0.5, cx.theme.text)?;
        let inner = btn_w(f, cx, &play);
        button(f, cx, &play, texts_x + (pw - inner) / 2, ty + btn_h / 2)?;
        let rrect = Rect::new(texts_x + pw + m.px(8.), ty, round as u32, round as u32);
        f.fill(rrect, round as f32 / 2., white(0x1F))?;
        let i = m.px(17.);
        f.svg(
            icons::SHUFFLE,
            ui::square(rrect.center().x(), rrect.center().y(), i),
            cx.theme.text,
        )?;
        // The tracks.
        let tracks = load.ready().cloned();
        match (&tracks, self.whole(&load)) {
            (_, Some(_)) => {
                ui::empty(
                    f,
                    cx,
                    (list.y(), list.bottom()),
                    &cx.t("player.spotify.list_whole"),
                    None,
                )?;
            }
            (None, None) => {
                let key = if load.failed().is_some() {
                    "player.spotify.lib_failed"
                } else {
                    "player.spotify.list_loading"
                };
                ui::empty(f, cx, (list.y(), list.bottom()), &cx.t(key), None)?;
            }
            (Some(tracks), None) => {
                let pitch = m.row2_h + m.row_gap;
                let lines = fitting(cx, list.y(), list.bottom(), pitch);
                let first = self.scroll.view(tracks.len(), 1, lines);
                let now = playing_uri(cx).map(str::to_owned);
                let side = m.px(40.) as u32;
                let mut y = list.y();
                for (n, t) in tracks.iter().enumerate().skip(first).take(lines) {
                    let dur = ui::duration((t.ms / 1000) as u32);
                    let playing = now.as_deref() == Some(t.uri.as_str());
                    let mut row = Row::new(&t.name);
                    row.sub = Some(&t.artists);
                    row.value = Some(&dur);
                    row.lead = Lead::Thumb(t.image.as_deref().unwrap_or(""), 40., 40.);
                    row.cover_side = side;
                    row.focus = n == self.scroll.focus;
                    row.playing = playing;
                    row.trail = if playing { Trail::Bars } else { Trail::None };
                    ui::row(
                        f,
                        cx,
                        Rect::new(list.x(), y, list.width(), m.row2_h as u32),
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

    fn play(cx: &mut Cx, hit: &Hit) {
        match hit.kind {
            HitKind::Track | HitKind::Album => screens::command(
                cx,
                Command::SpotifyPlay {
                    uri: hit.uri.clone(),
                    then: Vec::new(),
                },
            ),
            HitKind::Artist => cx.say(cx.t("player.spotify.artist_soon")),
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
                        Self::play(cx, h);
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
            }
            Err(e) => {
                log::info!("spotify link: no page: {}", e.kind());
                self.url.clear();
                self.address = "—".into();
                self.pin = "—".into();
                cx.say(cx.t("player.spotify.no_lan"));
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
        ScreenId::S33d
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
        LINK_HINTS
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let (top, bottom) = ui::tab_chrome(f, cx, screens::tab_of(ScreenId::S33d), LINK_HINTS)?;
        let square = m.class == Class::Square;
        let side = m.px(160.);
        let gap = m.px(22.);
        let full = m.w as i32 - 2 * m.pad;
        let in_w = if square { full } else { full - side - gap };
        let h1s = h1(cx);
        let subs = sub(cx);
        let sub_pitch = (15. * 1.35 * m.scale).round() as i32;
        let text = ui::wrap(f, &cx.t("player.spotify.link_text"), subs, in_w, 3);
        let row_h = m.px(40.);
        let g_h = group_h(cx, 2, row_h);
        let note_st = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let note_h = line_h(note_st.size) as i32;
        let d = m.px(22.);
        let gap8 = m.px(8.);
        let lh1 = m.px(25.);
        let in_h = lh1 + gap8 + sub_pitch * text.len() as i32 + gap8 + g_h + gap8 + note_h.max(d);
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
            &cx.t("player.spotify.link_title"),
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
        let address = cx.t("player.spotify.address");
        let pin = cx.t("player.spotify.pin");
        for (n, (r, (title, value, glyph))) in rects
            .iter()
            .zip([
                (&address, &self.address, icons::LINK),
                (&pin, &self.pin, icons::KEY_ROUND),
            ])
            .enumerate()
        {
            let mut row = Row::new(title);
            row.lead = Lead::Glyph(Icon::Svg(glyph));
            row.focus = n == 1 && self.login.is_none();
            ui::row(f, cx, *r, &row)?;
            // The value in the mono face.
            let st = style(Face::Mono, m.hint_px, cx.theme.text_secondary);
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
        let mid = y + note_h.max(d) / 2;
        if self.login.is_some() {
            spinner(f, cx, in_x, mid, self.frame)?;
            text_at(
                f,
                &cx.t("player.spotify.link_waiting"),
                subs,
                in_x + d + m.gap,
                mid,
                in_w - d - m.gap,
                Align::Left,
            )?;
        } else {
            let i = m.px(16.);
            f.svg(
                icons::CLOCK,
                ui::square(in_x + i / 2, mid, i),
                cx.theme.text_secondary,
            )?;
            text_at(
                f,
                &cx.t("player.spotify.link_note"),
                note_st,
                in_x + i + gap8,
                mid,
                in_w - i - gap8,
                Align::Left,
            )?;
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }
}

/// The library's screen for `id`.
pub fn build(id: ScreenId, cx: &mut Cx) -> Box<dyn Screen> {
    match id {
        ScreenId::S33b => Box::new(SpotifyList::new(cx)),
        ScreenId::S33c => Box::new(SpotifySearch::new(cx)),
        ScreenId::S33d => Box::new(SpotifyLink::new(cx)),
        _ => Box::new(SpotifyLists::new(cx)),
    }
}
