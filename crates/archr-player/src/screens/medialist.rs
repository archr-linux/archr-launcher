//! A media list inside Arquivos (plan 5, Task 11; F132): the items of a
//! `.m3u`, `.m3u8`, `.pls`, `.tsv` or `.xspf` file (S16d,
//! `maquetes/screens/tools.js`) and A to play one.
//!
//! An item is an http(s) stream or a song or video on the disk; any other
//! address (`file:`, `rtmp:`, `ftp:`, a Windows drive) is dropped, as the
//! radio's lists drop them ([`crate::radio`]'s `stream_url`). A stream plays
//! as a radio with the list's other streams around it, or as a video stream
//! when its address ends like a video; a song or a video plays with the ones
//! of its kind in the list (the library's rule). The screen reads the list
//! on a worker. The player opens over this screen, which stays under it.
use crate::app::{Cx, Frame};
use crate::chrome;
use crate::files::kind_of_name;
use crate::files::Kind as FileKind;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::Jobs;
use crate::playlists;
use crate::radio::user;
use crate::radio::{clean_text, stream_url};
use crate::screens::files::{name_of, path_bar, tile};
use crate::screens::radio::{monogram, tint};
use crate::screens::ui::{self, Icon, Lead, Logo, Row, Scroll};
use crate::screens::{self, icons, Open};
use archr_player_proto::{Item, Kind, MAX_QUEUE};
use quick_xml::events::Event;
use sdl2::rect::Rect;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const POLL_EVERY: Duration = Duration::from_millis(90);

/// `controls.js`, `medialist`.
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::UD, "player.hint.choose"),
    (Hint::B, "player.hint.back"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// An http(s) stream.
    Url(String),
    /// A song or a video on the disk.
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaItem {
    pub title: String,
    pub target: Target,
    /// A file that is not there (kept in the list, never played).
    pub missing: bool,
}

/// The items of the list at `path`, in order, at most [`MAX_QUEUE`]; at most
/// 1 MiB of it is read. Nothing for a file that cannot be read.
pub fn parse(path: &Path) -> Vec<MediaItem> {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|f| f.take(playlists::MAX_BYTES).read_to_end(&mut bytes));
    if read.is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let ext = extension(path);
    let raw = match ext.as_str() {
        "pls" => user::pls(text),
        "tsv" => tsv(text),
        "xspf" => xspf(text),
        _ => user::m3u(text),
    };
    let dir = path.parent().unwrap_or(Path::new("/"));
    let mut out = Vec::new();
    for (title, reference) in raw {
        if out.len() >= MAX_QUEUE {
            break;
        }
        let Some(target) = classify(&reference, dir) else {
            continue;
        };
        let title = title
            .map(|t| clean_text(&t))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| default_title(&target));
        let missing = matches!(&target, Target::File(p) if !p.is_file());
        out.push(MediaItem {
            title,
            target,
            missing,
        });
    }
    out
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// `name<TAB>address` lines (the radio favourites' file).
fn tsv(text: &str) -> Vec<(Option<String>, String)> {
    text.lines()
        .filter_map(|l| {
            let (name, url) = l.split_once('\t')?;
            Some((
                (!name.trim().is_empty()).then(|| name.to_owned()),
                url.to_owned(),
            ))
        })
        .collect()
}

/// Each `<track>`'s `<location>` with its `<title>`.
fn xspf(text: &str) -> Vec<(Option<String>, String)> {
    let mut reader = quick_xml::Reader::from_str(text);
    let mut out = Vec::new();
    let (mut in_track, mut in_title, mut in_location) = (false, false, false);
    let (mut title, mut location): (Option<String>, Option<String>) = (None, None);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref().to_ascii_lowercase().as_slice() {
                b"track" => {
                    in_track = true;
                    title = None;
                    location = None;
                }
                b"title" if in_track => in_title = true,
                b"location" if in_track => in_location = true,
                _ => {}
            },
            Ok(Event::Text(t)) => {
                if let Ok(t) = t.unescape() {
                    if in_title {
                        title.get_or_insert_with(String::new).push_str(&t);
                    } else if in_location {
                        location.get_or_insert_with(String::new).push_str(&t);
                    }
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref().to_ascii_lowercase().as_slice() {
                b"title" => in_title = false,
                b"location" => in_location = false,
                b"track" => {
                    in_track = false;
                    if let Some(l) = location.take() {
                        out.push((title.take(), l));
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// What `reference` is: an http(s) stream, a song or video on the disk
/// (relative to the list's folder), or nothing the player plays.
fn classify(reference: &str, dir: &Path) -> Option<Target> {
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    if let Some(url) = stream_url(reference) {
        return Some(Target::Url(url));
    }
    // Any other scheme, and a Windows drive, is no path of this console.
    if let Some(i) = reference.find(':') {
        if !reference[..i].contains(['/', '\\']) {
            return None;
        }
    }
    let p = Path::new(reference);
    let full = playlists::normalize(&if p.is_absolute() {
        p.to_path_buf()
    } else {
        dir.join(p)
    });
    matches!(
        kind_of_name(&name_of(&full)),
        FileKind::Audio | FileKind::Video
    )
    .then_some(Target::File(full))
}

fn default_title(target: &Target) -> String {
    match target {
        Target::Url(u) => host(u),
        Target::File(p) => p
            .file_stem()
            .map_or_else(|| name_of(p), |s| s.to_string_lossy().into_owned()),
    }
}

fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

/// A stream address that is a video (it ends like one).
fn video_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    [
        ".mp4", ".mkv", ".webm", ".avi", ".mov", ".m4v", ".flv", ".ts", ".mpg", ".mpeg", ".3gp",
    ]
    .iter()
    .any(|e| path.ends_with(e))
}

fn queue_item(i: &MediaItem) -> Item {
    Item {
        path: match &i.target {
            Target::Url(u) => u.clone(),
            Target::File(p) => p.to_string_lossy().into_owned(),
        },
        title: Some(i.title.clone()),
        artist: None,
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    }
}

/// What a line plays as.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Radio,
    Stream,
    Music,
    Video,
}

impl Way {
    fn of(i: &MediaItem) -> Way {
        match &i.target {
            Target::Url(u) if video_url(u) => Way::Stream,
            Target::Url(_) => Way::Radio,
            Target::File(p) if kind_of_name(&name_of(p)) == FileKind::Video => Way::Video,
            Target::File(_) => Way::Music,
        }
    }

    fn kind(self) -> Kind {
        match self {
            Way::Radio => Kind::Radio,
            Way::Stream => Kind::Stream,
            Way::Music => Kind::Music,
            Way::Video => Kind::Video,
        }
    }

    fn screen(self) -> ScreenId {
        match self {
            Way::Radio | Way::Music => ScreenId::S08a,
            Way::Video => ScreenId::S09a,
            Way::Stream => ScreenId::S09f,
        }
    }
}

pub struct MediaListScreen {
    path: PathBuf,
    name: String,
    items: Vec<MediaItem>,
    scroll: Scroll,
    jobs: Option<Jobs<Vec<MediaItem>>>,
    pending: Option<u64>,
    dirty: bool,
}

impl MediaListScreen {
    /// S16d for the list `cx.pending` carries ([`Open::File`]).
    pub fn open(cx: &mut Cx) -> Self {
        match cx.pending.take() {
            Some(Open::File(path)) => Self::at(path),
            other => {
                cx.pending = other;
                Self::at(PathBuf::new())
            }
        }
    }

    /// S16d on `path`, reading it on a worker.
    pub fn at(path: PathBuf) -> Self {
        let mut s = MediaListScreen {
            name: name_of(&path),
            path,
            items: Vec::new(),
            scroll: Scroll::default(),
            jobs: None,
            pending: None,
            dirty: true,
        };
        let jobs = s.jobs.get_or_insert_with(Jobs::new);
        let p = s.path.clone();
        s.pending = jobs.spawn(1, move || parse(&p)).then_some(1);
        s
    }

    /// The lines' titles.
    pub fn names(&self) -> Vec<&str> {
        self.items.iter().map(|i| i.title.as_str()).collect()
    }

    pub fn focus(&self) -> usize {
        self.scroll.focus
    }

    pub fn items(&self) -> &[MediaItem] {
        &self.items
    }

    /// The path bar's two parts: "6 itens ·" and "M3U".
    pub fn meta(&self, cx: &Cx) -> (String, String) {
        let n = self.items.len();
        let count = cx
            .i18n
            .plural("player.files.items", n as f64, &[("count", &n.to_string())]);
        (format!("{count} ·"), extension(&self.path).to_uppercase())
    }

    fn sub(&self, cx: &Cx, i: &MediaItem) -> String {
        if i.missing {
            return cx.t("player.files.err_not_found");
        }
        match &i.target {
            Target::Url(u) => {
                let kind = if video_url(u) {
                    cx.t("player.files.list_video")
                } else {
                    cx.t("player.files.list_radio")
                };
                format!("{kind} · {}", host(u))
            }
            Target::File(p) if kind_of_name(&name_of(p)) == FileKind::Video => {
                cx.t("player.files.list_video")
            }
            Target::File(_) => cx.t("player.files.list_music"),
        }
    }

    /// A on the line in focus.
    fn play(&mut self, cx: &mut Cx) -> Nav {
        let Some(item) = self.items.get(self.scroll.focus) else {
            return Nav::Stay;
        };
        if item.missing {
            cx.say(cx.t("player.files.err_not_found"));
            return Nav::Stay;
        }
        let way = Way::of(item);
        let same: Vec<&MediaItem> = self
            .items
            .iter()
            .filter(|i| !i.missing && Way::of(i) == way)
            .collect();
        let at = same.iter().position(|i| *i == item).unwrap_or(0);
        let items: Vec<Item> = same.iter().map(|i| queue_item(i)).collect();
        if screens::load(cx, way.kind(), items, at) {
            screens::open(way.screen())
        } else {
            Nav::Stay
        }
    }
}

impl Screen for MediaListScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S16d
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let len = self.items.len();
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
            }
            Button::Down => {
                self.scroll.step(len, 1);
            }
            Button::A => return self.play(cx),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        chrome::top_bar(f, cx, Some(&cx.t("player.home.files")), &self.name)?;
        let (pre, last) = self.meta(cx);
        let path_h = path_bar(
            f,
            cx,
            m.top_h,
            Icon::Svg(icons::LIST_MUSIC),
            &pre,
            &last,
            None,
        )?;
        let top = m.top_h + path_h + m.px(6.);
        let bottom = m.h as i32 - m.foot_h;
        if self.items.is_empty() {
            if self.pending.is_none() {
                ui::empty(f, cx, (top, bottom), &cx.t("player.files.list_empty"), None)?;
            }
        } else {
            let pitch = m.row2_h + m.row_gap;
            let width = (m.w as i32 - 2 * m.pad) as u32;
            let lines = (((bottom + m.px(8.) - top + m.row_gap) / pitch).max(1)) as usize;
            let first = self.scroll.view(self.items.len(), 1, lines);
            let mut y = top;
            for n in (first..self.items.len()).take(lines) {
                let item = &self.items[n];
                let sub = self.sub(cx, item);
                let mark = monogram(&item.title);
                let mut row = Row::new(&item.title);
                row.sub = Some(&sub);
                row.lead = match &item.target {
                    Target::Url(_) => Lead::Logo(
                        Logo {
                            mark: &mark,
                            color: tint(&item.title),
                            url: None,
                        },
                        40.,
                    ),
                    Target::File(p) => {
                        let (icon, color) = tile(cx, kind_of_name(&name_of(p)));
                        Lead::Tile(color, icon)
                    }
                };
                row.dim = item.missing;
                row.focus = n == self.scroll.focus;
                ui::row(f, cx, Rect::new(m.pad, y, width, m.row2_h as u32), &row)?;
                y += pitch;
            }
        }
        chrome::footer(f, cx, HINTS)?;
        ui::toast(f, cx)?;
        self.dirty = self.pending.is_some();
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.pending.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        self.pending.map(|_| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        let done = self.jobs.as_ref().map(Jobs::poll).unwrap_or_default();
        for (key, items) in done {
            if self.pending == Some(key) {
                self.pending = None;
                self.items = items;
                self.scroll = Scroll::default();
                self.dirty = true;
            }
        }
        Nav::Stay
    }
}
