//! The Pastas tab: Locais (S07g), the five places with Arch R's paths
//! (paridade.md S07, KPlayer's `show_locations`), and a folder (S07f),
//! listed from the disk: folders first, then playlists, songs and videos,
//! each by name (KPlayer's `sort_items`). A plays a file with the folder's
//! files of its type (`build_queue`), loads a `.m3u` (F044) or opens a
//! folder; B goes up, and back to Locais from the place's own folder.
use crate::app::{Cx, Frame};
use crate::chrome::style;
use crate::library::{kind_of, MediaKind, MAX_ITEMS};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::library::common;
use crate::screens::ui::{self, Icon, Lead, Row, Scroll, Trail};
use crate::screens::{self, icons, Open};
use archr_player_proto::{Item, Kind};
use archr_ui::kit::{Align, Face, Glyph, Rgba};
use sdl2::rect::Rect;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba { r, g, b, a: 0xFF }
}

/// The tiles' colours (`media.js`: folder #FF9F0A, list #BF5AF2, song
/// #FF375F, video #0A84FF, card #30B0C7, device #8E8E93).
const PINK: Rgba = rgb(0xFF, 0x37, 0x5F);
const PURPLE: Rgba = rgb(0xBF, 0x5A, 0xF2);
const TEAL: Rgba = rgb(0x30, 0xB0, 0xC7);

/// One place of Locais: icon, tile colour (None: the theme's), label key,
/// Arch R path.
struct Place {
    icon: Icon,
    color: fn(&Cx) -> Rgba,
    label: &'static str,
    path: &'static str,
}

const PLACES: [Place; 5] = [
    Place {
        icon: Icon::Svg(icons::MUSIC),
        color: |_| PINK,
        label: "player.place.music",
        path: "/storage/roms/music",
    },
    Place {
        icon: Icon::Svg(icons::DISC_3),
        color: |_| PURPLE,
        label: "player.place.bgmusic",
        path: "/storage/roms/bgmusic",
    },
    Place {
        icon: Icon::Svg(icons::FILM),
        color: |cx| cx.theme.highlight_bg,
        label: "player.place.videos",
        path: "/storage/roms/videos",
    },
    Place {
        icon: Icon::Glyph(Glyph::Storage),
        color: |_| TEAL,
        label: "player.place.sd2",
        path: "/roms2",
    },
    Place {
        icon: Icon::Glyph(Glyph::FolderOpen),
        color: |cx| cx.theme.muted,
        label: "player.place.device",
        path: "/",
    },
];

/// `controls.js`, `libraryOpen` without X (S07g's footer: A, Y, B).
const HINTS_PLACES: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `folder`.
const HINTS_FOLDER: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::B, "player.hint.up"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::X, "player.hint.player"),
];

/// S07g, Locais.
pub struct Places {
    scroll: Scroll,
    dirty: bool,
}

impl Places {
    pub fn new(_cx: &mut Cx) -> Self {
        Places {
            scroll: Scroll::default(),
            dirty: true,
        }
    }
}

impl Screen for Places {
    fn id(&self) -> ScreenId {
        ScreenId::S07g
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if let Some(nav) = common(b, cx) {
            return nav;
        }
        match b {
            Button::L => screens::tab_step(cx, ScreenId::S07g, -1),
            Button::R => screens::tab_step(cx, ScreenId::S07g, 1),
            Button::Up => {
                self.scroll.step(PLACES.len(), -1);
                Nav::Stay
            }
            Button::Down => {
                self.scroll.step(PLACES.len(), 1);
                Nav::Stay
            }
            Button::A => {
                cx.pending = Some(Open::Folder(cx.at(PLACES[self.scroll.focus].path)));
                Nav::Replace(ScreenId::S07f)
            }
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let (top, bottom) = ui::tab_chrome(f, cx, screens::tab_of(ScreenId::S07g), HINTS_PLACES)?;
        let pitch = m.row2_h + m.row_gap;
        let width = (m.w as i32 - 2 * m.pad) as u32;
        let lines = (((bottom + m.px(8.) - top + m.row_gap) / pitch).max(1)) as usize;
        let first = self.scroll.view(PLACES.len(), 1, lines);
        let mut y = top;
        for (n, place) in PLACES.iter().enumerate().skip(first).take(lines) {
            let label = cx.t(place.label);
            let mut row = Row::new(&label);
            row.sub = Some(place.path);
            row.lead = Lead::Tile((place.color)(cx), place.icon);
            row.trail = Trail::Chevron;
            row.focus = n == self.scroll.focus;
            ui::row(f, cx, Rect::new(m.pad, y, width, m.row2_h as u32), &row)?;
            y += pitch;
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS_PLACES
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum What {
    Dir,
    Playlist,
    Audio,
    Video,
}

/// A line's tile: its icon and colour (`media.js`).
pub(crate) fn tile(cx: &Cx, what: What) -> (Icon, Rgba) {
    match what {
        What::Dir => (Icon::Glyph(Glyph::Folder), cx.theme.warning),
        What::Playlist => (Icon::Svg(icons::LIST_MUSIC), PURPLE),
        What::Audio => (Icon::Svg(icons::FILE_MUSIC), PINK),
        What::Video => (Icon::Svg(icons::FILE_VIDEO), cx.theme.highlight_bg),
    }
}

/// One line of a folder.
pub(crate) struct Line {
    pub name: String,
    pub path: PathBuf,
    pub what: What,
    pub sub: String,
    /// Tags from the library, when the file is in it.
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

impl Line {
    /// The line as a queue item.
    pub fn item(&self) -> Item {
        Item {
            path: self.path.to_string_lossy().into_owned(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            headers: Vec::new(),
            variants: Vec::new(),
        }
    }
}

/// What a folder lists: everything (S07f), or the music player's Pasta
/// (S08d): no videos, a song's length without its size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Listing {
    All,
    Music,
}

/// Folders counted for their subtitle; past this a folder shows none.
const COUNTED_DIRS: usize = 256;
/// Files counted in one folder for its subtitle.
const MAX_COUNT: usize = 999;

/// S07f, a folder.
pub struct Folder {
    /// Where B goes back to Locais.
    root: PathBuf,
    dir: PathBuf,
    lines: Vec<Line>,
    scroll: Scroll,
    dirty: bool,
}

impl Folder {
    pub fn new(cx: &mut Cx) -> Self {
        let root = match cx.pending.take() {
            Some(Open::Folder(p)) => p,
            _ => cx.at(PLACES[0].path),
        };
        let mut folder = Folder {
            dir: root.clone(),
            root,
            lines: Vec::new(),
            scroll: Scroll::default(),
            dirty: true,
        };
        folder.list(cx);
        folder
    }

    /// The folder shown now.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Lists `dir` again (entering it, going up, Y).
    fn list(&mut self, cx: &Cx) {
        self.lines = list_dir(cx, &self.dir, Listing::All);
        self.scroll.clamp(self.lines.len());
        self.dirty = true;
    }

    fn open(&mut self, cx: &mut Cx) -> Nav {
        let Some(line) = self.lines.get(self.scroll.focus) else {
            return Nav::Stay;
        };
        match line.what {
            What::Dir => {
                self.dir = line.path.clone();
                self.scroll = Scroll::default();
                self.list(cx);
                Nav::Stay
            }
            What::Playlist => {
                let path = line.path.clone();
                if screens::play_playlist(cx, &path) {
                    screens::open(ScreenId::S08a)
                } else {
                    Nav::Stay
                }
            }
            What::Audio | What::Video => {
                let what = line.what;
                let same: Vec<&Line> = self.lines.iter().filter(|l| l.what == what).collect();
                let start = same.iter().position(|l| l.path == line.path).unwrap_or(0);
                let items: Vec<Item> = same.iter().map(|l| l.item()).collect();
                let (kind, next) = if what == What::Video {
                    (Kind::Video, ScreenId::S09a)
                } else {
                    (Kind::Music, ScreenId::S08a)
                };
                if screens::load(cx, kind, items, start) {
                    screens::open(next)
                } else {
                    Nav::Stay
                }
            }
        }
    }

    fn up(&mut self, cx: &mut Cx) -> Nav {
        if self.dir == self.root {
            return Nav::Replace(ScreenId::S07g);
        }
        let child = self.dir.clone();
        match child.parent() {
            Some(parent) => self.dir = parent.to_path_buf(),
            None => return Nav::Replace(ScreenId::S07g),
        }
        self.list(cx);
        self.scroll.focus = self.lines.iter().position(|l| l.path == child).unwrap_or(0);
        Nav::Stay
    }
}

/// The media and folders in `dir`, sorted, at most [`MAX_ITEMS`].
pub(crate) fn list_dir(cx: &Cx, dir: &Path, listing: Listing) -> Vec<Line> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let index = cx.library.index();
    let known: HashMap<&Path, usize> = index
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.path.parent() == Some(dir))
        .map(|(i, e)| (e.path.as_path(), i))
        .collect();
    let mut lines: Vec<(String, Line)> = Vec::new();
    for d in read.filter_map(Result::ok) {
        let name = d.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = d.path();
        let what = match kind_of(&path) {
            Some(MediaKind::Audio) => What::Audio,
            Some(MediaKind::Video) if listing == Listing::Music => continue,
            Some(MediaKind::Video) => What::Video,
            Some(MediaKind::Playlist) => What::Playlist,
            None if std::fs::metadata(&path).is_ok_and(|m| m.is_dir()) => What::Dir,
            None => continue,
        };
        let entry = known.get(path.as_path()).map(|&i| &index.entries[i]);
        lines.push((
            ui::fold(&name),
            Line {
                name,
                path,
                what,
                sub: String::new(),
                title: entry.map(|e| e.title.clone()),
                artist: entry.and_then(|e| e.artist.clone()),
                album: entry.and_then(|e| e.album.clone()),
            },
        ));
        if lines.len() >= MAX_ITEMS {
            break;
        }
    }
    lines.sort_by(|a, b| a.1.what.cmp(&b.1.what).then_with(|| a.0.cmp(&b.0)));
    let mut counted = 0;
    let mut out: Vec<Line> = lines.into_iter().map(|(_, l)| l).collect();
    for line in &mut out {
        line.sub = match line.what {
            What::Dir => {
                if counted >= COUNTED_DIRS {
                    continue;
                }
                counted += 1;
                dir_count(cx, &line.path)
            }
            What::Playlist => {
                let n = list_len(&line.path);
                cx.i18n
                    .plural("player.count.list", n as f64, &[("count", &n.to_string())])
            }
            What::Audio | What::Video => {
                let size = std::fs::metadata(&line.path).map(|m| m.len()).unwrap_or(0);
                let duration = known
                    .get(line.path.as_path())
                    .and_then(|&i| index.entries[i].duration);
                match (duration, listing) {
                    (Some(d), Listing::Music) => ui::duration(d),
                    (Some(d), Listing::All) => {
                        format!("{} · {}", ui::duration(d), cx.i18n.size(size))
                    }
                    (None, _) => cx.i18n.size(size),
                }
            }
        };
    }
    out
}

/// "21 faixas" (or "3 vídeos"): the media files right inside `dir`.
fn dir_count(cx: &Cx, dir: &Path) -> String {
    let Ok(read) = std::fs::read_dir(dir) else {
        return String::new();
    };
    let (mut audio, mut video) = (0usize, 0usize);
    for d in read.filter_map(Result::ok).take(MAX_ITEMS) {
        match kind_of(&d.path()) {
            Some(MediaKind::Audio) => audio += 1,
            Some(MediaKind::Video) => video += 1,
            _ => {}
        }
        if audio + video >= MAX_COUNT {
            break;
        }
    }
    let (key, n) = if audio > 0 || video == 0 {
        ("player.count.tracks", audio)
    } else {
        ("player.count.videos", video)
    };
    if n == 0 {
        return String::new();
    }
    cx.i18n.plural(key, n as f64, &[("count", &n.to_string())])
}

/// Entries of a playlist file: its lines that are not comments.
fn list_len(path: &Path) -> usize {
    use std::io::Read;
    let mut bytes = Vec::new();
    if std::fs::File::open(path)
        .and_then(|f| f.take(256 * 1024).read_to_end(&mut bytes))
        .is_err()
    {
        return 0;
    }
    String::from_utf8_lossy(&bytes)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .count()
}

impl Screen for Folder {
    fn id(&self) -> ScreenId {
        ScreenId::S07f
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::B => return self.up(cx),
            Button::Y => {
                cx.library.refresh();
                self.list(cx);
                return Nav::Stay;
            }
            _ => {}
        }
        if let Some(nav) = common(b, cx) {
            return nav;
        }
        match b {
            Button::L => screens::tab_step(cx, ScreenId::S07f, -1),
            Button::R => screens::tab_step(cx, ScreenId::S07f, 1),
            Button::Up => {
                self.scroll.step(self.lines.len(), -1);
                Nav::Stay
            }
            Button::Down => {
                self.scroll.step(self.lines.len(), 1);
                Nav::Stay
            }
            Button::A => self.open(cx),
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let (top, bottom) = ui::tab_chrome(f, cx, screens::tab_of(ScreenId::S07f), HINTS_FOLDER)?;
        // The path (`.path`): the folder's parent dimmed, its name bold.
        let shown = cx.shown(&self.dir);
        let (parent, name) = match shown.rsplit_once('/') {
            Some((p, n)) if !n.is_empty() => (format!("{p}/"), n.to_owned()),
            _ => (String::new(), shown.clone()),
        };
        let dim = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let bold = style(Face::Semibold, m.hint_px, cx.theme.text);
        // `.path`: the body's line box (1.25), 8 below it.
        let lh = (f32::from(dim.size) * 1.25).ceil() as i32;
        let icon = m.hint_px as i32;
        let mut x = m.pad + m.px(4.);
        let mid = top + lh / 2;
        f.icon(
            Glyph::Storage,
            ui::square(x + icon / 2, mid, icon),
            cx.theme.text_secondary,
        )?;
        x += icon + m.px(6.);
        let room = m.w as i32 - m.pad - m.px(4.) - x;
        let name_w = (f.measure(&name, bold) as i32).min(room);
        let parent_w = (f.measure(&parent, dim) as i32).min(room - name_w - m.px(6.));
        if parent_w > 0 {
            f.text(
                &parent,
                dim,
                Rect::new(x, top, parent_w as u32 + 1, lh as u32),
                Align::Left,
            )?;
            x += parent_w + m.px(6.);
        }
        f.text(
            &name,
            bold,
            Rect::new(x, top, name_w.max(0) as u32 + 1, lh as u32),
            Align::Left,
        )?;
        let list_top = top + lh + m.px(8.);
        if self.lines.is_empty() {
            let title = cx.t("player.empty.folder");
            ui::empty(f, cx, (list_top, bottom), &title, None)?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        let pitch = m.row2_h + m.row_gap;
        let lines = (((bottom + m.px(8.) - list_top + m.row_gap) / pitch).max(1)) as usize;
        let first = self.scroll.view(self.lines.len(), 1, lines);
        let width = (m.w as i32 - 2 * m.pad) as u32;
        let mut y = list_top;
        for (n, line) in self.lines.iter().enumerate().skip(first).take(lines) {
            let (mark, color) = tile(cx, line.what);
            let mut row = Row::new(&line.name);
            row.sub = (!line.sub.is_empty()).then_some(line.sub.as_str());
            row.lead = Lead::Tile(color, mark);
            row.trail = if line.what == What::Dir {
                Trail::Chevron
            } else {
                Trail::None
            };
            row.focus = n == self.scroll.focus;
            ui::row(f, cx, Rect::new(m.pad, y, width, m.row2_h as u32), &row)?;
            y += pitch;
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS_FOLDER
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}
