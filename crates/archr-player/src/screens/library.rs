//! The library tabs and the album page (`media.js`): Músicas (S07a) and
//! Favoritas (S07h) as song lists with the focused song's art at the side,
//! Vídeos (S07b), Artistas (S07c) and Álbuns (S07d) as grids, and an
//! album or artist opened (S07e). Lists lay out only the rows on screen
//! and ask covers only for those.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, title_style, white};
use crate::library::{Entry, Index, MediaKind};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::ui::{self, Icon, Lead, Row, Scroll, Trail};
use crate::screens::{self, icons, Open};
use archr_player_proto::Command;
use archr_ui::kit::{Align, Face, Glyph, Rgba};
use sdl2::rect::Rect;
use std::path::{Path, PathBuf};

/// `controls.js`, `library`.
pub const HINTS_PLAY: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::X, "player.hint.player"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `libraryOpen`.
pub const HINTS_OPEN: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::X, "player.hint.player"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];

/// What every library screen does with X, Y, START, SELECT and B.
pub fn common(b: Button, cx: &mut Cx) -> Option<Nav> {
    match b {
        Button::B => Some(Nav::Pop),
        Button::X => Some(screens::to_player(cx)),
        Button::Y => {
            cx.library.refresh();
            Some(Nav::Stay)
        }
        Button::Start => {
            screens::command(cx, Command::Toggle);
            Some(Nav::Stay)
        }
        Button::Select => Some(screens::open(ScreenId::S10c)),
        _ => None,
    }
}

/// Whether `path` is what the daemon plays now.
fn playing(cx: &Cx, path: &Path) -> bool {
    cx.now_playing
        .as_ref()
        .and_then(|s| s.item.as_ref())
        .is_some_and(|item| Path::new(&item.path) == path)
}

/// "FLAC": the file's extension in capitals.
fn format_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .unwrap_or_default()
}

/// The texts beside a song list for `e`: the heading, the artist and the
/// small line (Músicas: album, artist, format; Favoritas: title, artist,
/// album).
fn side_of(e: &Entry, favorites: bool) -> [String; 3] {
    let year = e.year.map(|y| y.to_string());
    if favorites {
        [
            e.title.clone(),
            e.artist.clone().unwrap_or_default(),
            dotted([e.album.clone(), year]),
        ]
    } else {
        let format = Some(format_of(&e.path));
        [
            e.album.clone().unwrap_or_else(|| e.title.clone()),
            e.artist.clone().unwrap_or_default(),
            dotted([e.genre.clone(), year, format]),
        ]
    }
}

/// The parts that are there, joined by " · " ("MPB · 1974 · FLAC").
pub(crate) fn dotted<const N: usize>(parts: [Option<String>; N]) -> String {
    let parts: Vec<String> = parts
        .into_iter()
        .flatten()
        .filter(|p| !p.trim().is_empty())
        .collect();
    parts.join(" · ")
}

/// How many list rows of `pitch` px fit between `top` and `bottom` (the
/// last may reach the list's 8 px of focus room, `.fit`).
fn fitting(cx: &Cx, top: i32, bottom: i32, pitch: i32, gap: i32) -> usize {
    (((bottom + cx.m.px(8.) - top + gap) / pitch.max(1)).max(1)) as usize
}

/// S07a (every song) and S07h (the favorites).
pub struct Songs {
    id: ScreenId,
    items: Vec<usize>,
    scroll: Scroll,
    generation: u64,
    stale: bool,
    dirty: bool,
    asked: Vec<PathBuf>,
}

impl Songs {
    pub fn new(cx: &mut Cx, id: ScreenId) -> Self {
        let mut s = Songs {
            id,
            items: Vec::new(),
            scroll: Scroll::default(),
            generation: u64::MAX,
            stale: true,
            dirty: true,
            asked: Vec::new(),
        };
        s.sync(cx);
        s
    }

    /// The index entries listed, in order.
    pub fn items(&self) -> &[usize] {
        &self.items
    }

    /// The focused song's texts at the side (heading, artist, small line).
    pub fn side_texts(&self, cx: &Cx) -> Option<[String; 3]> {
        let index = cx.library.index();
        let e = index.entries.get(*self.items.get(self.scroll.focus)?)?;
        Some(side_of(e, self.id == ScreenId::S07h))
    }

    fn sync(&mut self, cx: &Cx) {
        let generation = cx.library.generation();
        if !self.stale && generation == self.generation {
            return;
        }
        let index = cx.library.index();
        let favorites = self.id == ScreenId::S07h;
        self.items = index
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.kind == MediaKind::Audio && (!favorites || cx.favorites.contains(&e.path))
            })
            .map(|(i, _)| i)
            .collect();
        self.scroll.clamp(self.items.len());
        self.generation = generation;
        self.stale = false;
        self.dirty = true;
    }

    fn play(&mut self, cx: &mut Cx) -> Nav {
        let Some(&entry) = self.items.get(self.scroll.focus) else {
            return Nav::Stay;
        };
        let started = if self.id == ScreenId::S07h {
            screens::play_from(cx, &self.items.clone(), self.scroll.focus)
        } else {
            let (queue, at) = screens::folder_queue(&cx.library.index(), entry);
            screens::play_from(cx, &queue, at)
        };
        if started {
            screens::open(ScreenId::S08a)
        } else {
            Nav::Stay
        }
    }
}

impl Screen for Songs {
    fn id(&self) -> ScreenId {
        self.id
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.sync(cx);
        self.dirty = true;
        if let Some(nav) = common(b, cx) {
            return nav;
        }
        match b {
            Button::L | Button::Left => screens::tab_step(cx, self.id, -1),
            Button::R | Button::Right => screens::tab_step(cx, self.id, 1),
            Button::Up => {
                self.scroll.step(self.items.len(), -1);
                Nav::Stay
            }
            Button::Down => {
                self.scroll.step(self.items.len(), 1);
                Nav::Stay
            }
            Button::A => self.play(cx),
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.sync(cx);
        let m = cx.m;
        let (top, bottom) = ui::tab_chrome(f, cx, screens::tab_of(self.id), HINTS_PLAY)?;
        if self.items.is_empty() {
            let (title, hint) = if self.id == ScreenId::S07h {
                (
                    cx.t("player.empty.favorites"),
                    cx.t("player.empty.favorites_hint"),
                )
            } else {
                (
                    cx.t("player.empty.music"),
                    cx.i18n.format(
                        "player.empty.music_hint",
                        &[("path", "/storage/roms/music")],
                    ),
                )
            };
            ui::empty(f, cx, (top, bottom), &title, Some(&hint))?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        let square = m.class == crate::layout::Class::Square;
        let side = m.cover;
        let gap = m.px(16.);
        let left = m.pad;
        let right = m.w as i32 - m.pad;
        // Wide: list | side art. Square: side art above the list.
        let (list, art) = if square {
            let art = Rect::new(left, top, (right - left) as u32, side as u32);
            let list_top = top + side + gap;
            (
                Rect::new(
                    left,
                    list_top,
                    (right - left) as u32,
                    (bottom - list_top).max(1) as u32,
                ),
                art,
            )
        } else {
            let list_w = right - left - gap - side;
            (
                Rect::new(
                    left,
                    top,
                    list_w.max(1) as u32,
                    (bottom - top).max(1) as u32,
                ),
                Rect::new(
                    left + list_w + gap,
                    top,
                    side as u32,
                    (bottom - top).max(1) as u32,
                ),
            )
        };
        let pitch = m.row2_h + m.row_gap;
        let lines = fitting(cx, list.y(), list.bottom(), pitch, m.row_gap);
        let first = self.scroll.view(self.items.len(), 1, lines);
        let shown = &self.items[first..self.items.len().min(first + lines)];
        let index = cx.library.index();
        // Covers: the focused one first (side), then the rows on screen.
        let cover_side = side as u32;
        self.asked.clear();
        if let Some(&i) = self.items.get(self.scroll.focus) {
            self.asked.push(index.entries[i].path.clone());
        }
        for &i in shown {
            if Some(&i) != self.items.get(self.scroll.focus) {
                self.asked.push(index.entries[i].path.clone());
            }
        }
        ui::ask_playing(cx, &mut self.asked);
        f.covers.request(&self.asked, cover_side);

        let favorites = self.id == ScreenId::S07h;
        let mut y = list.y();
        for (n, &i) in shown.iter().enumerate() {
            let e = &index.entries[i];
            let focus = first + n == self.scroll.focus;
            let now = playing(cx, &e.path);
            let dur = e.duration.map(ui::duration);
            let mut row = Row::new(&e.title);
            row.sub = e.artist.as_deref().or(e.album.as_deref());
            row.value = dur.as_deref();
            row.lead = Lead::Cover(Some(&e.path), 40.);
            row.trail = if favorites {
                Trail::Heart
            } else if now {
                Trail::Bars
            } else {
                Trail::None
            };
            row.focus = focus;
            row.playing = now;
            row.cover_side = cover_side;
            ui::row(
                f,
                cx,
                Rect::new(list.x(), y, list.width(), m.row2_h as u32),
                &row,
            )?;
            y += pitch;
        }

        // The focused song at the side.
        if let Some(&i) = self.items.get(self.scroll.focus) {
            let e = &index.entries[i];
            let [heading, sub, small] = side_of(e, favorites);
            let cover = Rect::new(art.x(), art.y(), side as u32, side as u32);
            ui::cover(
                f,
                cx,
                Some(&e.path),
                cover_side,
                cover,
                16. * m.scale,
                Icon::Svg(icons::MUSIC),
            )?;
            let h2 = style(Face::Semibold, m.px(18.) as u16, cx.theme.text);
            let st_sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            let st_small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
            let texts = [(heading, h2), (sub, st_sub), (small, st_small)];
            let gap3 = m.px(3.);
            if square {
                let x = art.x() + side + m.px(14.);
                let w = art.right() - x;
                let total: i32 = texts
                    .iter()
                    .filter(|(t, _)| !t.is_empty())
                    .map(|(_, st)| line_h(st.size) as i32 + gap3)
                    .sum::<i32>()
                    - gap3;
                let mut ty = art.y() + (side - total) / 2;
                for (t, st) in &texts {
                    if !t.is_empty() {
                        ty += ui::line(f, t, *st, x, ty, w)? + gap3;
                    }
                }
            } else {
                // `.side`: the heading and the last line cut, the artist
                // wrapping (two lines at most).
                let mut ty = cover.bottom() + m.px(12.);
                for (n, (t, st)) in texts.iter().enumerate() {
                    if t.is_empty() {
                        continue;
                    }
                    let lines = if n == 1 {
                        ui::wrap2(f, t, *st, side)
                    } else {
                        vec![t.clone()]
                    };
                    for l in &lines {
                        ty += ui::line(f, l, *st, art.x(), ty, side)?;
                    }
                    ty += gap3;
                }
            }
        }
        drop(index);
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS_PLAY
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
        self.stale = true;
    }
}

/// One card of a grid.
struct Card {
    title: String,
    sub: String,
    /// The entry whose cover the card shows (and plays, for videos).
    entry: usize,
    /// Videos: the length on the thumbnail.
    badge: Option<String>,
    /// Albums and artists: what A opens.
    open: Option<Open>,
    /// Videos: how much was watched (the daemon's resume positions).
    progress: Option<f32>,
}

/// The daemon's resume file (`archr-playerd`, `$HOME/.config/...`).
pub const RESUME_PATH: &str = "/storage/.config/arch-player/resume.json";

/// The resume positions of videos (seconds), from the daemon's file.
fn video_positions(cx: &Cx) -> std::collections::HashMap<PathBuf, f64> {
    use std::io::Read;
    let mut text = Vec::new();
    let read = std::fs::File::open(cx.at(RESUME_PATH))
        .and_then(|f| f.take(256 * 1024).read_to_end(&mut text));
    let mut out = std::collections::HashMap::new();
    if read.is_err() {
        return out;
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&text) else {
        return out;
    };
    for v in value["videos"].as_array().into_iter().flatten() {
        if let (Some(path), Some(pos)) = (v["path"].as_str(), v["pos"].as_f64()) {
            out.insert(PathBuf::from(path), pos);
        }
    }
    out
}

/// Vídeos (S07b), Artistas (S07c) and Álbuns (S07d): cards in columns.
pub struct Grid {
    id: ScreenId,
    cards: Vec<Card>,
    scroll: Scroll,
    generation: u64,
    dirty: bool,
    asked: Vec<PathBuf>,
}

impl Grid {
    pub fn new(cx: &mut Cx, id: ScreenId) -> Self {
        let mut g = Grid {
            id,
            cards: Vec::new(),
            scroll: Scroll::default(),
            generation: u64::MAX,
            dirty: true,
            asked: Vec::new(),
        };
        g.sync(cx);
        g
    }

    /// Columns of the mock-ups: 3 videos, 4 artists, 5 albums.
    fn cols(&self) -> usize {
        match self.id {
            ScreenId::S07b => 3,
            ScreenId::S07c => 4,
            _ => 5,
        }
    }

    fn sync(&mut self, cx: &Cx) {
        let generation = cx.library.generation();
        if generation == self.generation {
            return;
        }
        let index = cx.library.index();
        self.cards = match self.id {
            ScreenId::S07b => videos(&index, &video_positions(cx)),
            ScreenId::S07c => artists(cx, &index),
            _ => albums(cx, &index),
        };
        self.scroll.clamp(self.cards.len());
        self.generation = generation;
        self.dirty = true;
    }
}

fn videos(index: &Index, at: &std::collections::HashMap<PathBuf, f64>) -> Vec<Card> {
    index
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == MediaKind::Video)
        .map(|(i, e)| Card {
            title: e.title.clone(),
            sub: String::new(),
            entry: i,
            badge: e.duration.map(ui::duration),
            open: None,
            progress: at
                .get(&e.path)
                .zip(e.duration)
                .filter(|(_, d)| *d > 0)
                .map(|(pos, d)| (*pos / f64::from(d)).clamp(0., 1.) as f32),
        })
        .collect()
}

fn artists(cx: &Cx, index: &Index) -> Vec<Card> {
    let mut first: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, e) in index.entries.iter().enumerate() {
        if e.kind != MediaKind::Audio {
            continue;
        }
        if let Some(a) = e.artist.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
            first.entry(a.to_lowercase()).or_insert(i);
        }
    }
    index
        .artists()
        .into_iter()
        .filter_map(|(name, n)| {
            let entry = *first.get(&name.trim().to_lowercase())?;
            Some(Card {
                title: name.to_owned(),
                sub: cx.i18n.plural(
                    "player.count.tracks",
                    n as f64,
                    &[("count", &n.to_string())],
                ),
                entry,
                badge: None,
                open: Some(Open::Artist(name.to_owned())),
                progress: None,
            })
        })
        .collect()
}

fn albums(cx: &Cx, index: &Index) -> Vec<Card> {
    index
        .albums()
        .into_iter()
        .filter(|a| index.entries[a.first].kind == MediaKind::Audio)
        .map(|a| Card {
            title: a.album.to_owned(),
            sub: if a.artist.is_empty() {
                cx.t("player.artist.unknown")
            } else {
                a.artist.to_owned()
            },
            entry: a.first,
            badge: None,
            open: Some(Open::Album {
                artist: a.artist.to_owned(),
                album: a.album.to_owned(),
            }),
            progress: None,
        })
        .collect()
}

impl Screen for Grid {
    fn id(&self) -> ScreenId {
        self.id
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.sync(cx);
        self.dirty = true;
        if let Some(nav) = common(b, cx) {
            return nav;
        }
        let (len, cols) = (self.cards.len(), self.cols() as isize);
        match b {
            Button::L => screens::tab_step(cx, self.id, -1),
            Button::R => screens::tab_step(cx, self.id, 1),
            Button::Up => {
                if self.scroll.focus as isize >= cols {
                    self.scroll.step(len, -cols);
                }
                Nav::Stay
            }
            Button::Down => {
                let line = self.scroll.focus / self.cols();
                if (line + 1) * self.cols() < len {
                    self.scroll.focus = (self.scroll.focus + self.cols()).min(len - 1);
                }
                Nav::Stay
            }
            Button::Left => {
                self.scroll.step(len, -1);
                Nav::Stay
            }
            Button::Right => {
                self.scroll.step(len, 1);
                Nav::Stay
            }
            Button::A => {
                let Some(card) = self.cards.get(self.scroll.focus) else {
                    return Nav::Stay;
                };
                if let Some(open) = card.open.clone() {
                    cx.pending = Some(open);
                    return Nav::Push(ScreenId::S07e);
                }
                let (queue, at) = screens::folder_queue(&cx.library.index(), card.entry);
                if screens::play_from(cx, &queue, at) {
                    screens::open(ScreenId::S09a)
                } else {
                    Nav::Stay
                }
            }
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.sync(cx);
        let m = cx.m;
        let hints = if self.id == ScreenId::S07b {
            HINTS_PLAY
        } else {
            HINTS_OPEN
        };
        let (top, bottom) = ui::tab_chrome(f, cx, screens::tab_of(self.id), hints)?;
        if self.cards.is_empty() {
            let (title, hint) = if self.id == ScreenId::S07b {
                (
                    cx.t("player.empty.videos"),
                    cx.i18n.format(
                        "player.empty.videos_hint",
                        &[("path", "/storage/roms/videos")],
                    ),
                )
            } else {
                (
                    cx.t("player.empty.music"),
                    cx.i18n.format(
                        "player.empty.music_hint",
                        &[("path", "/storage/roms/music")],
                    ),
                )
            };
            ui::empty(f, cx, (top, bottom), &title, Some(&hint))?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        let cols = self.cols();
        let (col_gap, row_gap) = (
            m.px(12.),
            m.px(if self.id == ScreenId::S07d { 12. } else { 14. }),
        );
        let width = m.w as i32 - 2 * m.pad;
        let card_w = (width - col_gap * (cols as i32 - 1)) / cols as i32;
        let ct = style(Face::Semibold, m.hint_px, cx.theme.text);
        let cs = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        // The art's box and the card's height (`.card` gap 6, albums 4).
        let (art_w, art_h, text_gap) = match self.id {
            ScreenId::S07b => (card_w, card_w * 9 / 16, m.px(6.)),
            ScreenId::S07c => (m.px(100.), m.px(100.), m.px(6.)),
            _ => (card_w, card_w, m.px(4.)),
        };
        let mut card_h = art_h + text_gap + line_h(ct.size) as i32;
        if self.id != ScreenId::S07b {
            card_h += text_gap + line_h(cs.size) as i32;
        }
        let pitch = card_h + row_gap;
        let lines = fitting(cx, top, bottom, pitch, row_gap);
        let first_line = self.scroll.view(self.cards.len(), cols, lines);
        let first = first_line * cols;
        let last = self.cards.len().min(first + lines * cols);
        let side = art_w.max(art_h) as u32;
        self.asked.clear();
        {
            let index = cx.library.index();
            let focus = self.scroll.focus;
            for i in std::iter::once(focus).chain((first..last).filter(|&i| i != focus)) {
                if let Some(card) = self.cards.get(i) {
                    self.asked.push(index.entries[card.entry].path.clone());
                }
            }
        }
        ui::ask_playing(cx, &mut self.asked);
        f.covers.request(&self.asked, side);
        let index = cx.library.index();
        for (n, card) in self.cards[first..last].iter().enumerate() {
            let i = first + n;
            let col = (n % cols) as i32;
            let line = (n / cols) as i32;
            let x = m.pad + col * (card_w + col_gap);
            let y = top + line * pitch;
            let focus = i == self.scroll.focus;
            let path = &index.entries[card.entry].path;
            match self.id {
                ScreenId::S07b => {
                    let r = 12. * m.scale;
                    let thumb = Rect::new(x, y, art_w as u32, art_h as u32);
                    ui::cover(f, cx, Some(path), side, thumb, r, Icon::Svg(icons::FILM))?;
                    if let Some(badge) = &card.badge {
                        badge_at(f, cx, badge, thumb)?;
                    }
                    if let Some(p) = card.progress.filter(|p| *p > 0.) {
                        // `.vg .rb`: 8 in from the sides, 4 up, 4 high.
                        let bar = Rect::new(
                            thumb.x() + m.px(8.),
                            thumb.bottom() - m.px(8.),
                            (art_w - 2 * m.px(8.)).max(1) as u32,
                            m.px(4.) as u32,
                        );
                        f.fill(bar, 2. * m.scale, white(0x2E))?;
                        let w = ((bar.width() as f32 * p).round() as u32).max(1);
                        f.fill(
                            Rect::new(bar.x(), bar.y(), w, bar.height()),
                            2. * m.scale,
                            cx.theme.highlight_bg,
                        )?;
                    }
                    if focus {
                        ui::ring(f, cx, thumb, r, 2.)?;
                    }
                    ui::line(f, &card.title, ct, x, y + art_h + text_gap, card_w)?;
                }
                ScreenId::S07c => {
                    let cx_mid = x + card_w / 2;
                    let circle = Rect::new(cx_mid - art_w / 2, y, art_w as u32, art_h as u32);
                    let r = art_w as f32 / 2.;
                    ui::cover(f, cx, Some(path), side, circle, r, Icon::Svg(icons::MUSIC))?;
                    if focus {
                        ui::ring(f, cx, circle, r, 3.)?;
                    }
                    let ty = y + art_h + text_gap;
                    let h = ui::line_centered(f, &card.title, ct, x, ty, card_w)?;
                    ui::line_centered(f, &card.sub, cs, x, ty + h + text_gap, card_w)?;
                }
                _ => {
                    let r = 10. * m.scale;
                    let art = Rect::new(x, y, art_w as u32, art_h as u32);
                    ui::cover(f, cx, Some(path), side, art, r, Icon::Svg(icons::DISC_3))?;
                    if focus {
                        ui::ring(f, cx, art, r, 2.)?;
                    }
                    let ty = y + art_h + text_gap;
                    let h = ui::line(f, &card.title, ct, x, ty, card_w)?;
                    ui::line(f, &card.sub, cs, x, ty + h + text_gap, card_w)?;
                }
            }
        }
        drop(index);
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.id == ScreenId::S07b {
            HINTS_PLAY
        } else {
            HINTS_OPEN
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        // Back from the player: the resume positions moved.
        self.dirty = true;
        self.generation = u64::MAX;
    }
}

/// A video's length on its thumbnail (`.vg .dur`).
fn badge_at(f: &mut Frame, cx: &Cx, text: &str, thumb: Rect) -> Result<(), String> {
    let m = &cx.m;
    let st = style(Face::Semibold, m.small_px, cx.theme.text);
    let tw = f.measure(text, st) as i32;
    let (h, pad) = (m.px(20.), m.px(6.));
    let w = tw + 2 * pad;
    let x = thumb.right() - m.px(6.) - w;
    let y = thumb.bottom() - m.px(6.) - h;
    f.fill(
        Rect::new(x, y, w as u32, h as u32),
        6. * m.scale,
        Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0xB3,
        },
    )?;
    chrome::label(f, text, st, x + pad, y + h / 2).map(|_| ())
}

/// Where the album page's focus is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    List,
    Play,
    Shuffle,
}

/// S07e: an album (from Álbuns) or an artist (from Artistas) opened.
pub struct Album {
    open: Option<Open>,
    heading: String,
    sub: String,
    tracks: Vec<usize>,
    scroll: Scroll,
    zone: Zone,
    generation: u64,
    dirty: bool,
    asked: Vec<PathBuf>,
}

impl Album {
    pub fn new(cx: &mut Cx) -> Self {
        let open = match cx.pending.take() {
            Some(o @ (Open::Album { .. } | Open::Artist(_))) => Some(o),
            _ => None,
        };
        let mut a = Album {
            open,
            heading: String::new(),
            sub: String::new(),
            tracks: Vec::new(),
            scroll: Scroll::default(),
            zone: Zone::List,
            generation: u64::MAX,
            dirty: true,
            asked: Vec::new(),
        };
        a.sync(cx);
        a
    }

    /// The tracks listed, in order.
    pub fn tracks(&self) -> &[usize] {
        &self.tracks
    }

    fn sync(&mut self, cx: &Cx) {
        let generation = cx.library.generation();
        if generation == self.generation {
            return;
        }
        let index = cx.library.index();
        let key = |s: &str| s.trim().to_lowercase();
        match &self.open {
            Some(Open::Album { artist, album }) => {
                self.tracks = index.album_tracks(artist, album);
                self.heading = album.clone();
                self.sub = artist.clone();
            }
            Some(Open::Artist(artist)) => {
                let want = key(artist);
                let mut tracks: Vec<usize> = (0..index.entries.len())
                    .filter(|&i| {
                        let e = &index.entries[i];
                        e.kind == MediaKind::Audio
                            && e.artist.as_deref().is_some_and(|a| key(a) == want)
                    })
                    .collect();
                tracks.sort_by_cached_key(|&i| {
                    let e = &index.entries[i];
                    (
                        key(e.album.as_deref().unwrap_or("")),
                        e.track.unwrap_or(u16::MAX),
                        key(&e.title),
                    )
                });
                self.tracks = tracks;
                self.heading = artist.clone();
                self.sub = String::new();
            }
            _ => self.tracks.clear(),
        }
        self.tracks
            .retain(|&i| index.entries[i].kind == MediaKind::Audio);
        self.scroll.clamp(self.tracks.len());
        self.generation = generation;
        self.dirty = true;
    }

    /// The small line under the artist: "MPB · 1972 · 21 faixas" (an
    /// album's genre and year from the first track that has them; an
    /// artist shows the count alone).
    pub fn detail(&self, cx: &Cx) -> String {
        let count = self.tracks.len();
        let tracks = cx.i18n.plural(
            "player.count.tracks",
            count as f64,
            &[("count", &count.to_string())],
        );
        if !matches!(self.open, Some(Open::Album { .. })) {
            return tracks;
        }
        let index = cx.library.index();
        let entries = || self.tracks.iter().filter_map(|&i| index.entries.get(i));
        let genre = entries().find_map(|e| e.genre.clone());
        let year = entries().find_map(|e| e.year).map(|y| y.to_string());
        dotted([genre, year, Some(tracks)])
    }

    fn crumb(&self) -> &'static str {
        match self.open {
            Some(Open::Artist(_)) => "player.tab.artists",
            _ => "player.tab.albums",
        }
    }
}

impl Screen for Album {
    fn id(&self) -> ScreenId {
        ScreenId::S07e
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.sync(cx);
        self.dirty = true;
        if let Some(nav) = common(b, cx) {
            return nav;
        }
        let len = self.tracks.len();
        match (b, self.zone) {
            (Button::Up, Zone::List) => {
                self.scroll.step(len, -1);
            }
            (Button::Down, Zone::List) => {
                self.scroll.step(len, 1);
            }
            (Button::Left, Zone::List) | (Button::Left, Zone::Shuffle) => self.zone = Zone::Play,
            (Button::Right, Zone::Play) => self.zone = Zone::Shuffle,
            (Button::Right, Zone::Shuffle) => self.zone = Zone::List,
            (Button::A, zone) if len > 0 => {
                let (start, shuffle) = match zone {
                    Zone::List => (self.scroll.focus, false),
                    Zone::Play => (0, false),
                    Zone::Shuffle => (0, true),
                };
                if shuffle {
                    screens::command(cx, Command::SetShuffle { on: true });
                }
                let tracks = self.tracks.clone();
                if screens::play_from(cx, &tracks, start) {
                    return screens::open(ScreenId::S08a);
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.sync(cx);
        let m = cx.m;
        chrome::top_bar(f, cx, Some(&cx.t(self.crumb())), "")?;
        chrome::footer(f, cx, HINTS_PLAY)?;
        let top = m.top_h;
        let bottom = m.h as i32 - m.foot_h;
        if self.tracks.is_empty() {
            let title = cx.t("player.empty.music");
            ui::empty(f, cx, (top, bottom), &title, None)?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        let square = m.class == crate::layout::Class::Square;
        // Before the index is held: detail() reads it too.
        let small = self.detail(cx);
        let index = cx.library.index();
        let first_track = &index.entries[self.tracks[0]];
        let art_path = first_track.path.clone();
        let h1 = title_style(cx, m.px(22.) as u16);
        let st_sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let st_small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let gap6 = m.px(6.);

        // The hero: cover, names, Play and Shuffle.
        let (cover_side, list) = if square {
            let side = m.px(150.);
            let list_top = top + side + m.px(18.);
            (
                side,
                Rect::new(
                    m.pad,
                    list_top,
                    (m.w as i32 - 2 * m.pad) as u32,
                    (bottom - list_top).max(1) as u32,
                ),
            )
        } else {
            let side = m.px(200.);
            let x = m.pad + side + m.px(18.);
            (
                side,
                Rect::new(
                    x,
                    top,
                    (m.w as i32 - m.pad - x).max(1) as u32,
                    (bottom - top).max(1) as u32,
                ),
            )
        };
        let request_side = cover_side as u32;
        self.asked.clear();
        self.asked.push(art_path.clone());
        ui::ask_playing(cx, &mut self.asked);
        f.covers.request(&self.asked, request_side);
        let cover = Rect::new(m.pad, top, cover_side as u32, cover_side as u32);
        ui::cover(
            f,
            cx,
            Some(&art_path),
            request_side,
            cover,
            16. * m.scale,
            Icon::Svg(icons::DISC_3),
        )?;
        let (tx, tw, mut ty) = if square {
            let x = m.pad + cover_side + m.px(16.);
            (x, m.w as i32 - m.pad - x, 0)
        } else {
            (m.pad, cover_side, cover.bottom() + gap6)
        };
        // Texts and buttons, measured first when they sit beside the cover.
        let sub_lines = if self.sub.is_empty() {
            Vec::new()
        } else {
            ui::wrap2(f, &self.sub, st_sub, tw)
        };
        let btn_h = m.px(40.);
        // Line boxes of the mock-up: `.h1` 1.15, the body's 1.25.
        let lh = |size: u16, ratio: f32| (f32::from(size) * ratio).ceil() as i32;
        let (h1_h, sub_h, small_h) = (
            lh(h1.size, 1.15),
            lh(st_sub.size, 1.25),
            lh(st_small.size, 1.25),
        );
        // `.hero` gap 6 (square: row-gap 4), `.acts` margin-top 6.
        let gap = if square { m.px(4.) } else { gap6 };
        let block = h1_h
            + sub_lines.len() as i32 * sub_h
            + small_h
            + gap * (2 + i32::from(!sub_lines.is_empty()))
            + gap6
            + btn_h;
        if square {
            // The mock-up's grid rows: the texts from the top, a little in.
            ty = top + gap.min((cover_side - block).max(0) / 2);
        }
        let put = |f: &mut Frame, s: &str, st, h: i32, ty: &mut i32| -> Result<(), String> {
            f.text(
                s,
                st,
                Rect::new(tx, *ty, tw.max(1) as u32, h as u32),
                Align::Left,
            )?;
            *ty += h;
            Ok(())
        };
        put(f, &self.heading, h1, h1_h, &mut ty)?;
        ty += gap;
        for l in &sub_lines {
            put(f, l, st_sub, sub_h, &mut ty)?;
        }
        if !sub_lines.is_empty() {
            ty += gap;
        }
        put(f, &small, st_small, small_h, &mut ty)?;
        ty += gap + gap6;
        // `.acts`: Play stretches, Shuffle is round.
        let round = btn_h;
        let play_w = tw - m.px(8.) - round;
        let play = Rect::new(tx, ty, play_w.max(1) as u32, btn_h as u32);
        f.fill(play, btn_h as f32 / 2., cx.theme.text)?;
        let black = Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        let label = cx.t("player.hint.play");
        let lst = style(Face::Semibold, m.body_px, black);
        let lw = f.measure(&label, lst) as i32;
        let icon = m.px(17.);
        let content = icon + m.px(8.) + lw;
        let ix = play.x() + (play_w - content) / 2;
        let mid = play.y() + btn_h / 2;
        f.icon(Glyph::Play, ui::square(ix + icon / 2, mid, icon), black)?;
        chrome::label(f, &label, lst, ix + icon + m.px(8.), mid)?;
        let shuffle = Rect::new(play.right() + m.px(8.), ty, round as u32, round as u32);
        f.fill(shuffle, round as f32 / 2., white(0x1F))?;
        let sc = shuffle.center();
        f.svg(
            icons::SHUFFLE,
            ui::square(sc.x(), sc.y(), icon),
            cx.theme.text,
        )?;
        match self.zone {
            Zone::Play => ui::ring(f, cx, play, btn_h as f32 / 2., 2.)?,
            Zone::Shuffle => ui::ring(f, cx, shuffle, round as f32 / 2., 2.)?,
            Zone::List => {}
        }

        // The tracks.
        let pitch = m.row_h + m.row_gap;
        let lines = fitting(cx, list.y(), list.bottom(), pitch, m.row_gap);
        let first = self.scroll.view(self.tracks.len(), 1, lines);
        let mut y = list.y();
        for (n, &i) in self.tracks[first..self.tracks.len().min(first + lines)]
            .iter()
            .enumerate()
        {
            let e = &index.entries[i];
            let dur = e.duration.map(ui::duration);
            let now = playing(cx, &e.path);
            let mut row = Row::new(&e.title);
            row.num = Some(e.track.map_or(first + n + 1, usize::from));
            row.value = dur.as_deref();
            row.focus = self.zone == Zone::List && first + n == self.scroll.focus;
            row.playing = now;
            row.trail = if now { Trail::Bars } else { Trail::None };
            ui::row(
                f,
                cx,
                Rect::new(list.x(), y, list.width(), m.row_h as u32),
                &row,
            )?;
            y += pitch;
        }
        drop(index);
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS_PLAY
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}
