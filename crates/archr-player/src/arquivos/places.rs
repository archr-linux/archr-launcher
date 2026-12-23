//! S40b, Locais (`docs/arquivos/maquetes/Arquivos-atalhos.dc.html`): the
//! header "Arquivos / Locais", three columns (ATALHOS; FAVORITOS above
//! RECENTES; ARMAZENAMENTO, a card per storage with its free/total bar) and
//! the footer A Abrir · Y Favoritar · ‹ › Coluna · B Voltar.
//!
//! ‹ › go from group to group (atalhos, favoritos, recentes, armazenamento,
//! the empty ones skipped), ↑↓ within one (from the last favorite on to the
//! first recent, which sit in the same column). A opens the place in the
//! focused pane and goes back to the panes; Y adds or removes a favorite (on
//! a favorite or a recent). B leaves Arquivos: the state is saved first,
//! then the player goes back to the screen that opened Arquivos (standalone:
//! the app ends). ATALHOS ends with "Lixeira" when a trash holds something.
//!
//! Nothing here touches the disk: the storages' free/total, the trash and
//! which places are there come from [`look`], on Arquivos' worker
//! ([`Arquivos::look_places`]); the rows are made when what they show
//! changes, not every frame.
use super::panes::{fit, take_shared};
use super::{size_text, Arquivos, Event, MountSource, Probe, Shared};
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style};
use crate::files::mounts::{Fs, Mount};
use crate::files::places::{shortcuts, storages_with, Shortcut, State, Storage, MAX_FAVORITES};
use crate::files::{self, trash};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::ui::{self, Icon};
use crate::screens::{icons, Open};
use archr_ui::kit::{Align, Face, Glyph, Rgba};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How often Locais looks again while it is shown (a pendrive put in or
/// pulled out, free space).
pub const LOOK_EVERY: Duration = Duration::from_secs(2);
/// The longest B waits for the state to be saved before leaving anyway.
const LEAVE_WAIT: Duration = Duration::from_secs(2);
/// How often the screen looks for a worker's answer while one works.
const POLL_EVERY: Duration = Duration::from_millis(60);

/// The mock-up's footer.
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_open"),
    (Hint::Y, "arquivos.hint_favorite"),
    (Hint::LR, "arquivos.hint_column"),
    (Hint::B, "arquivos.hint_back"),
];

// ------------------------------------------------------------ the look

/// What Locais' look is asked (made on the render thread, cheap).
pub(crate) struct Ask {
    /// `Cx::root`: console paths live under it.
    pub prefix: Option<PathBuf>,
    /// The favorites and recents (console paths) to look at.
    pub paths: Vec<PathBuf>,
    pub source: MountSource,
    pub probe: Probe,
    /// Look in the trash folders too (when Locais opens, or the mounts
    /// changed): the 2 s looks leave them alone.
    pub trash: bool,
}

/// What it found.
#[derive(PartialEq)]
pub(crate) struct Found {
    /// The mount table, read again.
    pub mounts: Vec<Mount>,
    /// Each storage and its device's label.
    pub storages: Vec<(Storage, Option<String>)>,
    /// A trash holds something (None: not looked at this time).
    pub trash: Option<bool>,
    /// The places looked at (console paths): a folder (true), a file
    /// (false); a place not there is missing from the map.
    pub there: HashMap<PathBuf, bool>,
    /// The places looked at.
    pub asked: Vec<PathBuf>,
}

/// The favorites and recents to look at.
pub(crate) fn asked(state: &State) -> Vec<PathBuf> {
    state
        .favorites
        .iter()
        .chain(&state.recents)
        .cloned()
        .collect()
}

/// The worker: the mounts, the storages, the trash, and which places are
/// there (one stat each).
pub(crate) fn look(ask: Ask) -> Found {
    let real = |p: &Path| match &ask.prefix {
        Some(root) => root.join(p.strip_prefix("/").unwrap_or(p)),
        None => p.to_path_buf(),
    };
    let mounts = (ask.source)();
    let storages = storages_with(&mounts, |root| (ask.probe.space)(&real(root)))
        .into_iter()
        .map(|s| {
            let label = (ask.probe.label)(&s.device);
            (s, label)
        })
        .collect();
    let trash = ask.trash.then(|| {
        let real_mounts: Vec<Mount> = mounts
            .iter()
            .map(|m| Mount {
                root: real(&m.root),
                ..m.clone()
            })
            .collect();
        // Whether it holds something: the first name found is enough, nothing
        // sized (the trash screen lists them all).
        !trash::is_empty(&real_mounts)
    });
    let mut asked = ask.paths;
    asked.extend(shortcuts(&mounts).into_iter().map(|(_, p)| p));
    let there = asked
        .iter()
        .filter_map(|p| {
            std::fs::metadata(real(p))
                .ok()
                .map(|m| (p.clone(), m.is_dir()))
        })
        .collect();
    Found {
        mounts,
        storages,
        trash,
        there,
        asked,
    }
}

/// The label of `device` (`/dev/mmcblk0p2`) in `/dev/disk/by-label`, if it
/// has one. On a worker only.
pub fn disk_label(device: &str) -> Option<String> {
    let dev = std::fs::canonicalize(device).ok()?;
    std::fs::read_dir("/dev/disk/by-label")
        .ok()?
        .filter_map(Result::ok)
        .find(|e| std::fs::canonicalize(e.path()).ok().as_ref() == Some(&dev))
        .map(|e| unescape_label(&e.file_name().to_string_lossy()))
}

/// udev's `\x20` escapes taken back.
fn unescape_label(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && b.get(i + 1) == Some(&b'x') && i + 3 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 2..i + 4], 16) {
                out.push(v);
                i += 4;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A storage's free or total: "58,2 GB", "29,8 GB", "119 GB" (one decimal
/// under 100 GB, as the mock-up's cards); below a gigabyte as a file's size.
fn space_text(cx: &Cx, bytes: u64) -> String {
    if bytes < 1 << 30 {
        return size_text(cx, bytes);
    }
    let v = bytes as f64 / (1u64 << 30) as f64;
    let tenths = (v * 10.).round() / 10.;
    let number = if tenths < 100. {
        format!("{tenths:.1}").replace('.', &cx.t("details.decimal"))
    } else {
        format!("{v:.0}")
    };
    cx.i18n.format("updates.gb", &[("value", &number)])
}

/// The file system's name as a card says it.
fn fs_name(fs: &Fs) -> &str {
    match fs {
        Fs::Ext4 => "ext4",
        Fs::Vfat => "FAT32",
        Fs::Exfat => "exFAT",
        Fs::Ntfs => "NTFS",
        Fs::Squashfs => "squashfs",
        Fs::Tmpfs => "tmpfs",
        Fs::Other(name) => name,
    }
}

// ------------------------------------------------------------ the rows

/// A group the focus moves in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Column {
    Shortcuts,
    Favorites,
    Recents,
    Storage,
}

const COLUMNS: [Column; 4] = [
    Column::Shortcuts,
    Column::Favorites,
    Column::Recents,
    Column::Storage,
];

impl Column {
    fn index(self) -> usize {
        COLUMNS.iter().position(|c| *c == self).unwrap_or(0)
    }
}

/// Where a row goes (console paths).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Dir(PathBuf),
    /// A favorite file: its folder opens with the focus on it.
    File(PathBuf),
    Trash,
}

struct Row {
    icon: Icon,
    name: String,
    /// The path line of a favorite or a recent ("roms/snes").
    sub: Option<String>,
    /// The place cannot be written into (Sistema).
    lock: bool,
    /// A favorite that is not there now (shown dimmed).
    missing: bool,
    target: Target,
}

struct Card {
    icon: Icon,
    name: String,
    /// "mmcblk0 · ROMS".
    device: String,
    /// "58,2 GB livres" in three parts: before the size, the size (bold),
    /// after it.
    free: [String; 3],
    /// "de 119 GB".
    of: String,
    /// What is used, 0 to 1 (the bar).
    used: f32,
    root: PathBuf,
}

/// What the columns' widths were made for: the rows' key, the width.
type WidthKey = (Option<(u64, u64, String)>, u32);

/// The screen's fixed texts, for the language they were made in.
#[derive(Default)]
struct Texts {
    lang: String,
    crumb: String,
    title: String,
    heads: [String; 4],
    no_favorites: String,
    no_recents: String,
}

pub struct PlacesScreen {
    a: Rc<RefCell<Arquivos>>,
    col: Column,
    /// The focused line of each group.
    focus: [usize; 4],
    /// Atalhos, favoritos, recentes.
    rows: [Vec<Row>; 3],
    cards: Vec<Card>,
    /// What the rows were made from: (found_gen, state_gen, language).
    built: Option<(u64, u64, String)>,
    texts: Texts,
    /// Each visual column's scroll, in pixels (a small screen).
    offsets: [i32; 3],
    /// The columns' widths, for (what the rows were made from, the width).
    widths: Option<(WidthKey, [i32; 3])>,
    /// The state_gen the last look asked about.
    looked_gen: Option<u64>,
    next_look: Instant,
    /// The first look also looks in the trash.
    fresh: bool,
    /// B was pressed: leaving once the save is done (or this late).
    leaving: Option<Instant>,
    dirty: bool,
}

impl PlacesScreen {
    /// Locais on an Arquivos another screen holds too.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        PlacesScreen {
            a,
            col: Column::Shortcuts,
            focus: [0; 4],
            rows: Default::default(),
            cards: Vec::new(),
            built: None,
            texts: Texts::default(),
            offsets: [0; 3],
            widths: None,
            looked_gen: None,
            next_look: Instant::now(),
            fresh: true,
            leaving: None,
            dirty: true,
        }
    }

    /// S40b as `screens::build` makes it: the Arquivos handed over by the
    /// panes (or the mock-up's capture), or the player's own.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    pub fn shared(&self) -> Rc<RefCell<Arquivos>> {
        Rc::clone(&self.a)
    }

    /// The group the focus is in.
    pub fn column(&self) -> Column {
        self.col
    }

    /// The names a group shows (the storages' for [`Column::Storage`]).
    pub fn names(&self, col: Column) -> Vec<String> {
        match col {
            Column::Storage => self.cards.iter().map(|c| c.name.clone()).collect(),
            col => self.rows[col.index()]
                .iter()
                .map(|r| r.name.clone())
                .collect(),
        }
    }

    /// Each storage card's texts: name, device, free, of total.
    pub fn storage_lines(&self) -> Vec<[String; 4]> {
        self.cards
            .iter()
            .map(|c| {
                [
                    c.name.clone(),
                    c.device.clone(),
                    c.free.concat(),
                    c.of.clone(),
                ]
            })
            .collect()
    }

    /// What each storage's bar fills (used, 0 to 1).
    pub fn storage_used(&self) -> Vec<f32> {
        self.cards.iter().map(|c| c.used).collect()
    }

    fn len(&self, col: Column) -> usize {
        match col {
            Column::Storage => self.cards.len(),
            col => self.rows[col.index()].len(),
        }
    }

    fn out(&self) -> Nav {
        if self.a.borrow().standalone {
            Nav::Exit
        } else {
            Nav::Pop
        }
    }

    /// The rows made again from what Arquivos holds now.
    fn rebuild(&mut self, cx: &Cx) {
        let a = self.a.borrow();
        let lang = cx.i18n.language();
        let key = (a.found_gen, a.state_gen, lang.to_owned());
        if self.built.as_ref() == Some(&key) {
            return;
        }
        if self.texts.lang != lang {
            self.texts = Texts {
                lang: lang.to_owned(),
                crumb: cx.t("arquivos.title"),
                title: cx.t("arquivos.places_title"),
                heads: [
                    cx.t("arquivos.head_shortcuts"),
                    cx.t("arquivos.head_favorites"),
                    cx.t("arquivos.head_recents"),
                    cx.t("arquivos.head_storage"),
                ],
                no_favorites: cx.t("arquivos.no_favorites"),
                no_recents: cx.t("arquivos.no_recents"),
            };
        }
        self.built = Some(key);
        let Some(found) = &a.found else {
            self.rows = Default::default();
            self.cards.clear();
            return;
        };
        let places = shortcuts(&a.mounts);
        // Known: looked at and there; not looked at yet (a recent just
        // made): taken as a folder until the next look.
        let kind = |p: &Path| -> Option<bool> {
            match found.there.get(p) {
                Some(dir) => Some(*dir),
                None if found.asked.iter().any(|q| q == p) => None,
                None => Some(true),
            }
        };
        let name = |p: &Path| -> String {
            match places.iter().find(|(_, q)| q == p) {
                Some((s, _)) => cx.t(s.label_key()),
                None => p
                    .file_name()
                    .map_or_else(|| "/".to_owned(), |n| n.to_string_lossy().into_owned()),
            }
        };
        let sub = |p: &Path| a.shown_path(&a.real(p)).join("/");
        let mut atalhos: Vec<Row> = places
            .iter()
            .filter(|(_, p)| kind(p) == Some(true))
            .map(|(s, p)| Row {
                icon: shortcut_icon(*s),
                name: cx.t(s.label_key()),
                sub: None,
                lock: !files::writable(&p.join("x")),
                missing: false,
                target: Target::Dir(p.clone()),
            })
            .collect();
        if found.trash == Some(true) {
            atalhos.push(Row {
                icon: Icon::Glyph(Glyph::Trash),
                name: cx.t("arquivos.place_trash"),
                sub: None,
                lock: false,
                missing: false,
                target: Target::Trash,
            });
        }
        let favorites = a
            .state
            .favorites
            .iter()
            .map(|p| {
                let k = kind(p);
                let target = if k == Some(false) {
                    Target::File(p.clone())
                } else {
                    Target::Dir(p.clone())
                };
                let at = if k == Some(false) {
                    p.parent().unwrap_or(Path::new("/"))
                } else {
                    p
                };
                Row {
                    icon: Icon::Glyph(Glyph::Star),
                    name: name(p),
                    sub: Some(sub(at)),
                    lock: false,
                    missing: k.is_none(),
                    target,
                }
            })
            .collect();
        let recents = a
            .state
            .recents
            .iter()
            .filter(|p| kind(p) == Some(true))
            .map(|p| Row {
                icon: Icon::Glyph(Glyph::Clock),
                name: name(p),
                sub: Some(sub(p)),
                lock: false,
                missing: false,
                target: Target::Dir(p.clone()),
            })
            .collect();
        self.rows = [atalhos, favorites, recents];
        let tpl = cx.t("arquivos.storage_free");
        let (pre, post) = tpl.split_once("{size}").unwrap_or(("", ""));
        self.cards = found
            .storages
            .iter()
            .map(|(s, label)| {
                let device = s.device.rsplit('/').next().unwrap_or(&s.device);
                let second = label.as_deref().unwrap_or_else(|| fs_name(&s.fs));
                let used = if s.total == 0 {
                    0.
                } else {
                    (1. - s.free as f64 / s.total as f64).clamp(0., 1.) as f32
                };
                Card {
                    icon: if s.label_key == "arquivos.storage_usb" {
                        Icon::Glyph(Glyph::Usb)
                    } else {
                        Icon::Svg(icons::SD_CARD)
                    },
                    name: cx.t(s.label_key),
                    device: format!("{device} · {second}"),
                    free: [pre.to_owned(), space_text(cx, s.free), post.to_owned()],
                    of: cx
                        .i18n
                        .format("arquivos.storage_of", &[("size", &space_text(cx, s.total))]),
                    used,
                    root: s.root.clone(),
                }
            })
            .collect();
        drop(a);
        for col in COLUMNS {
            let n = self.len(col);
            let f = &mut self.focus[col.index()];
            *f = (*f).min(n.saturating_sub(1));
        }
        if self.len(self.col) == 0 {
            self.col = COLUMNS
                .into_iter()
                .find(|c| self.len(*c) > 0)
                .unwrap_or(Column::Shortcuts);
        }
    }

    /// ‹ ›: the next group with something in it that way.
    fn side(&mut self, step: isize) {
        let mut i = self.col.index() as isize;
        loop {
            i += step;
            let Some(c) = usize::try_from(i).ok().and_then(|i| COLUMNS.get(i)) else {
                return;
            };
            if self.len(*c) > 0 {
                self.col = *c;
                return;
            }
        }
    }

    /// ↑↓ in the group (the favorites and the recents run on into each
    /// other: they are one column).
    fn step(&mut self, down: bool) {
        let col = self.col;
        let n = self.len(col);
        let f = &mut self.focus[col.index()];
        if down {
            if *f + 1 < n {
                *f += 1;
            } else if col == Column::Favorites && self.len(Column::Recents) > 0 {
                self.col = Column::Recents;
                self.focus[Column::Recents.index()] = 0;
            }
        } else if *f > 0 {
            *f -= 1;
        } else if col == Column::Recents && self.len(Column::Favorites) > 0 {
            self.col = Column::Favorites;
            self.focus[Column::Favorites.index()] = self.len(Column::Favorites) - 1;
        }
    }

    fn focused_row(&self) -> Option<&Row> {
        match self.col {
            Column::Storage => None,
            col => self.rows[col.index()].get(self.focus[col.index()]),
        }
    }

    /// A: the place in the focused pane, back to the panes.
    fn open(&mut self, cx: &mut Cx) -> Nav {
        let target = match self.col {
            Column::Storage => match self.cards.get(self.focus[Column::Storage.index()]) {
                Some(c) => Target::Dir(c.root.clone()),
                None => return Nav::Stay,
            },
            _ => match self.focused_row() {
                Some(r) if r.missing => {
                    cx.say(cx.t("arquivos.folder_gone"));
                    return Nav::Stay;
                }
                Some(r) => r.target.clone(),
                None => return Nav::Stay,
            },
        };
        let mut a = self.a.borrow_mut();
        let pane = a.focus;
        match target {
            Target::Trash => {
                drop(a);
                cx.pending = Some(Open::Arquivos(Shared(Rc::clone(&self.a))));
                return Nav::Push(ScreenId::S40j);
            }
            Target::Dir(dir) => {
                let real = a.real(&dir);
                a.go(pane, real, None);
            }
            Target::File(file) => {
                let parent = file.parent().unwrap_or(Path::new("/"));
                let (dir, file) = (a.real(parent), a.real(&file));
                a.go(pane, dir, Some(file));
            }
        }
        Nav::Pop
    }

    /// Y on a favorite or a recent: in or out of the favorites (saved).
    fn favorite(&mut self, cx: &mut Cx) {
        if !matches!(self.col, Column::Favorites | Column::Recents) {
            return;
        }
        let path = match self.focused_row().map(|r| &r.target) {
            Some(Target::Dir(p) | Target::File(p)) => p.clone(),
            _ => return,
        };
        let now = self.a.borrow_mut().toggle_favorite(&path);
        let said = match now {
            Some(true) => cx.t("arquivos.favorite_added"),
            Some(false) => cx.t("arquivos.favorite_removed"),
            None => cx.i18n.format(
                "arquivos.favorites_full",
                &[("count", &MAX_FAVORITES.to_string())],
            ),
        };
        cx.say(said);
    }
}

/// A shortcut's icon (the mock-up's Lucide icons).
fn shortcut_icon(s: Shortcut) -> Icon {
    match s {
        Shortcut::Games => Icon::Glyph(Glyph::Games),
        Shortcut::Bios => Icon::Glyph(Glyph::Cpu),
        Shortcut::Ports => Icon::Svg(icons::PACKAGE),
        Shortcut::Music => Icon::Glyph(Glyph::Music),
        Shortcut::Videos => Icon::Svg(icons::FILM),
        Shortcut::Config => Icon::Svg(icons::SLIDERS_HORIZONTAL),
        Shortcut::Card2 => Icon::Svg(icons::SD_CARD),
        Shortcut::Usb => Icon::Glyph(Glyph::Usb),
        Shortcut::System => Icon::Glyph(Glyph::Storage),
    }
}

impl Screen for PlacesScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40b
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.leaving.is_some() {
            return Nav::Stay;
        }
        match b {
            Button::Up => self.step(false),
            Button::Down => self.step(true),
            Button::Left => self.side(-1),
            Button::Right => self.side(1),
            Button::A => return self.open(cx),
            Button::Y => self.favorite(cx),
            // Leaving would drop the running operation (a delete, an
            // emptied trash, a restore, permissions) half done: refused.
            Button::B if self.a.borrow().busy() => cx.say(cx.t("arquivos.why_busy")),
            Button::B => {
                if self.a.borrow_mut().leave() {
                    self.leaving = Some(Instant::now() + LEAVE_WAIT);
                    return Nav::Stay;
                }
                return self.out();
            }
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.rebuild(cx);
        let m = &cx.m;
        chrome::top_bar(f, cx, Some(&self.texts.crumb), &self.texts.title)?;
        let side = m.px(16.);
        let gap = m.px(12.);
        let top = m.top_h + m.px(4.);
        let bottom = m.h as i32 - m.foot_h - m.px(8.);
        let room = (bottom - top).max(1);
        let total = m.w as i32 - 2 * side - 2 * gap;
        let lay = CardLayout::new(cx);
        let rows = RowLayout::new(cx);
        // The mock-up's three equal columns, as near as what each needs
        // allows (its 12 px text is 14 here): made when the rows or the
        // width change.
        let key = (self.built.clone(), m.w);
        let ws = match &self.widths {
            Some((k, ws)) if *k == key => *ws,
            _ => {
                let wants = [
                    self.want(f, cx, 0),
                    self.want(f, cx, 1),
                    self.cards.iter().map(|c| lay.want(f, c)).max().unwrap_or(0),
                ];
                let ws = share(total, wants);
                self.widths = Some((key, ws));
                ws
            }
        };
        let xs = [side, side + ws[0] + gap, side + ws[0] + ws[1] + 2 * gap];
        let active = self.col;
        // Atalhos.
        {
            let mut items = vec![Item::Head(0)];
            items.extend((0..self.rows[0].len()).map(|i| Item::Row(0, i)));
            let focus = (active == Column::Shortcuts).then(|| 1 + self.focus[0]);
            self.draw_column(
                f,
                cx,
                &rows,
                &lay,
                &items,
                focus,
                (xs[0], ws[0]),
                (top, room),
                0,
            )?;
        }
        // Favoritos and recentes.
        {
            let mut items = vec![Item::Head(1)];
            if self.rows[1].is_empty() {
                items.push(Item::Empty(1));
            }
            items.extend((0..self.rows[1].len()).map(|i| Item::Row(1, i)));
            let rec_head = items.len();
            items.push(Item::Head(2));
            if self.rows[2].is_empty() {
                items.push(Item::Empty(2));
            }
            items.extend((0..self.rows[2].len()).map(|i| Item::Row(2, i)));
            let focus = match active {
                Column::Favorites => Some(1 + self.focus[1]),
                Column::Recents => Some(rec_head + 1 + self.focus[2]),
                _ => None,
            };
            self.draw_column(
                f,
                cx,
                &rows,
                &lay,
                &items,
                focus,
                (xs[1], ws[1]),
                (top, room),
                1,
            )?;
        }
        // Armazenamento.
        {
            let mut items = vec![Item::Head(3)];
            items.extend((0..self.cards.len()).map(Item::Card));
            let focus = (active == Column::Storage).then(|| 1 + self.focus[3]);
            self.draw_column(
                f,
                cx,
                &rows,
                &lay,
                &items,
                focus,
                (xs[2], ws[2]),
                (top, room),
                2,
            )?;
        }
        chrome::footer_with(f, cx, HINTS, false)?;
        ui::toast(f, cx)?;
        self.dirty = self.loading();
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
        let a = self.a.borrow();
        self.leaving.is_some()
            || a.opening()
            || a.found.is_none()
            || a.placing()
            || a.saving()
            || self.looked_gen != Some(a.state_gen)
    }

    fn wake_at(&self) -> Option<Instant> {
        // An operation runs: its question is asked from here.
        if self.loading() || self.a.borrow().busy() {
            return Some(Instant::now() + POLL_EVERY);
        }
        Some(self.next_look)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let vanished = {
            let mut a = self.a.borrow_mut();
            if let Some(until) = self.leaving {
                a.tick();
                if !a.saving() || Instant::now() >= until {
                    drop(a);
                    return self.out();
                }
                return Nav::Stay;
            }
            if a.leaving() {
                return Nav::Pop;
            }
            a.tick();
            let now = Instant::now();
            if !a.opening()
                && !a.placing()
                && (self.fresh || now >= self.next_look || self.looked_gen != Some(a.state_gen))
            {
                a.look_places(std::mem::take(&mut self.fresh));
                if a.placing() {
                    self.looked_gen = Some(a.state_gen);
                    self.next_look = now + LOOK_EVERY;
                }
            }
            a.take_vanished()
        };
        // A pane's folder went away while Locais is shown: said here (this
        // is where the panes would send the user).
        for e in vanished {
            if let Event::Vanished { removed, .. } = e {
                cx.say(cx.t(if removed {
                    "arquivos.err_removed"
                } else {
                    "arquivos.folder_gone"
                }));
            }
        }
        // S40j (pushed from here) left while its restore runs: its question
        // is asked from Locais (B here is refused while it runs).
        if let Some(nav) = super::transfer::ask_pending(&self.a, cx) {
            self.dirty = true;
            return nav;
        }
        let before = self.built.clone();
        self.rebuild(cx);
        if self.built != before {
            self.dirty = true;
        }
        Nav::Stay
    }
}

// ------------------------------------------------------------ drawing

/// What a column shows, top to bottom.
#[derive(Clone, Copy)]
enum Item {
    /// A group's heading (by its index in `Texts::heads`).
    Head(usize),
    /// A group with nothing in it (1 favorites, 2 recents).
    Empty(usize),
    /// A row of a group.
    Row(usize, usize),
    Card(usize),
}

/// The rows' sizes at this scale.
struct RowLayout {
    head_h: i32,
    row_h: i32,
    row2_h: i32,
    pitch_gap: i32,
    lh: i32,
}

impl RowLayout {
    fn new(cx: &Cx) -> Self {
        let m = &cx.m;
        let lh = line_h(m.small_px) as i32;
        RowLayout {
            head_h: m.px(6.) + lh + m.px(3.),
            row_h: m.px(29.).max(lh + m.px(4.)),
            row2_h: m.px(38.).max(2 * lh),
            pitch_gap: m.px(1.).max(1),
            lh,
        }
    }
}

/// A storage card's sizes at this scale.
struct CardLayout {
    /// The card's inset in its column (the mock-up's 2 px).
    inset: i32,
    pad_x: i32,
    pad_y: i32,
    icon: i32,
    gap: i32,
    bar: i32,
    size: u16,
    lh: i32,
}

impl CardLayout {
    fn new(cx: &Cx) -> Self {
        let m = &cx.m;
        CardLayout {
            inset: m.px(2.),
            pad_x: m.px(12.),
            pad_y: m.px(11.),
            icon: m.px(18.),
            gap: m.px(8.),
            bar: m.px(6.),
            size: m.small_px,
            lh: line_h(m.small_px) as i32,
        }
    }

    /// The column width the card's bottom line (and its title) wants.
    fn want(&self, f: &mut Frame, c: &Card) -> i32 {
        let [free, of, name, dev] = card_widths(f, c, self.size);
        let bottom = free + self.gap + of;
        let head = self.icon + self.gap + name.max(dev);
        bottom.max(head) + 2 * (self.pad_x + self.inset) + 2
    }

    /// The card in a column `w` wide puts "de …" on a line of its own.
    fn stacked(&self, f: &mut Frame, c: &Card, w: i32) -> bool {
        let [free, of, ..] = card_widths(f, c, self.size);
        free + self.gap + of > w - 2 * (self.inset + self.pad_x)
    }

    /// The card's height: `stack` puts "de 119 GB" on a line of its own.
    fn height(&self, stack: bool) -> i32 {
        let lines = if stack { 4 } else { 3 };
        2 * self.pad_y + lines * self.lh + 2 * self.gap + self.bar
    }
}

/// The card's texts' widths at `size`: free line, "de …", name, device
/// (a colour does not change a width).
fn card_widths(f: &mut Frame, c: &Card, size: u16) -> [i32; 4] {
    let ink = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    let reg = style(Face::Regular, size, ink);
    let bold = style(Face::Semibold, size, ink);
    let mono = style(Face::Mono, size, ink);
    let free =
        f.measure(&c.free[0], reg) + f.measure(&c.free[1], bold) + f.measure(&c.free[2], reg);
    [
        free as i32,
        f.measure(&c.of, mono) as i32,
        f.measure(&c.name, bold) as i32,
        f.measure(&c.device, mono) as i32,
    ]
}

/// `total` shared by three columns: each at least what it `wants` when they
/// all fit (the rest levelled toward equal widths), else in proportion.
fn share(total: i32, wants: [i32; 3]) -> [i32; 3] {
    let sum: i32 = wants.iter().sum();
    if sum >= total {
        let mut ws =
            wants.map(|w| (i64::from(w) * i64::from(total) / i64::from(sum.max(1))) as i32);
        ws[2] = total - ws[0] - ws[1];
        return ws;
    }
    // Water-filling: the columns wanting more than the level keep their
    // want; the others share what is left equally.
    let mut fixed = [false; 3];
    loop {
        let free = fixed.iter().filter(|f| !**f).count() as i32;
        let rest = total - (0..3).filter(|i| fixed[*i]).map(|i| wants[i]).sum::<i32>();
        let level = rest / free.max(1);
        let mut changed = false;
        for i in 0..3 {
            if !fixed[i] && wants[i] > level {
                fixed[i] = true;
                changed = true;
            }
        }
        if !changed || free == 0 {
            let mut ws = [0; 3];
            for i in 0..3 {
                ws[i] = if fixed[i] { wants[i] } else { level };
            }
            ws[2] += total - ws.iter().sum::<i32>();
            return ws;
        }
    }
}

impl PlacesScreen {
    /// The width column `n` (0 atalhos, 1 favoritos and recentes) wants for
    /// its rows whole: pads, icon, the widest name (semibold, as when
    /// focused) or path line, the lock.
    fn want(&self, f: &mut Frame, cx: &Cx, n: usize) -> i32 {
        let m = &cx.m;
        let ink = cx.theme.text;
        let name = style(Face::Semibold, m.small_px, ink);
        let mono = style(Face::Mono, m.small_px, ink);
        let rows: Vec<&Row> = if n == 0 {
            self.rows[0].iter().collect()
        } else {
            self.rows[1].iter().chain(&self.rows[2]).collect()
        };
        let widest = rows
            .iter()
            .map(|r| {
                let sub = r.sub.as_ref().map_or(0, |s| f.measure(s, mono) as i32);
                let lock = if r.lock { m.px(13.) + m.px(6.) } else { 0 };
                (f.measure(&r.name, name) as i32).max(sub) + lock
            })
            .max()
            .unwrap_or(0);
        2 * m.px(10.) + m.px(16.) + m.px(10.) + widest + 2
    }

    /// One visual column: its items laid top to bottom, scrolled so the
    /// focused one is in view; an item that does not fit whole is not
    /// drawn.
    #[allow(clippy::too_many_arguments)]
    fn draw_column(
        &mut self,
        f: &mut Frame,
        cx: &Cx,
        rows: &RowLayout,
        lay: &CardLayout,
        items: &[Item],
        focus: Option<usize>,
        (x, w): (i32, i32),
        (top, room): (i32, i32),
        n: usize,
    ) -> Result<(), String> {
        let m = &cx.m;
        let card_gap = m.px(8.);
        // Each item's top and height in the column.
        let mut at = Vec::with_capacity(items.len());
        let mut y = 0;
        for item in items {
            let h = match item {
                Item::Head(_) => rows.head_h,
                Item::Empty(_) => rows.row_h,
                Item::Row(0, _) => rows.row_h,
                Item::Row(..) => rows.row2_h,
                Item::Card(c) => lay.height(lay.stacked(f, &self.cards[*c], w)),
            };
            at.push((y, h));
            y += h;
            y += match item {
                Item::Card(_) => card_gap,
                Item::Head(_) => 0,
                _ => rows.pitch_gap,
            };
        }
        let content = y;
        // Scrolled to the focused item (with its heading when it is the
        // first of its group).
        let off = &mut self.offsets[n];
        // Before the places are known every column is only its heading: the
        // focus (heading + 1) has no row yet.
        if let Some(fi) = focus.filter(|fi| *fi < items.len()) {
            let (fy, fh) = at[fi];
            let fy = if fi > 0 && matches!(items[fi - 1], Item::Head(_)) {
                at[fi - 1].0
            } else {
                fy
            };
            if fy + fh - *off > room {
                *off = fy + fh - room;
            }
            if fy < *off {
                *off = fy;
            }
        }
        *off = (*off).clamp(0, (content - room).max(0));
        let off = *off;
        for (i, item) in items.iter().enumerate() {
            let (iy, ih) = at[i];
            let y = top + iy - off;
            if iy - off < 0 || iy - off + ih > room {
                continue;
            }
            let lit = focus == Some(i);
            match *item {
                Item::Head(h) => {
                    let st = style(Face::Regular, m.small_px, cx.theme.muted);
                    let text = &self.texts.heads[h];
                    let shown = fit(f, text, st, w - m.px(10.));
                    let tw = f.measure(&shown, st);
                    f.text(
                        &shown,
                        st,
                        Rect::new(x + m.px(10.), y + m.px(6.), tw + 1, rows.lh as u32),
                        Align::Left,
                    )?;
                }
                Item::Empty(g) => {
                    let st = style(Face::Regular, m.small_px, cx.theme.muted);
                    let text = if g == 1 {
                        &self.texts.no_favorites
                    } else {
                        &self.texts.no_recents
                    };
                    let shown = fit(f, text, st, w - m.px(20.));
                    let tw = f.measure(&shown, st);
                    f.text(
                        &shown,
                        st,
                        Rect::new(
                            x + m.px(10.),
                            y + (ih - rows.lh) / 2,
                            tw + 1,
                            rows.lh as u32,
                        ),
                        Align::Left,
                    )?;
                }
                Item::Row(g, r) => {
                    let row = &self.rows[g][r];
                    draw_row(f, cx, rows, row, Rect::new(x, y, w as u32, ih as u32), lit)?;
                }
                Item::Card(c) => {
                    let card = &self.cards[c];
                    let stack = lay.stacked(f, card, w);
                    let r = Rect::new(x + lay.inset, y, (w - 2 * lay.inset) as u32, ih as u32);
                    draw_card(f, cx, lay, card, r, lit, stack)?;
                }
            }
        }
        Ok(())
    }
}

/// A shortcut, favorite or recent row.
fn draw_row(
    f: &mut Frame,
    cx: &Cx,
    rows: &RowLayout,
    row: &Row,
    r: Rect,
    lit: bool,
) -> Result<(), String> {
    let m = &cx.m;
    let t = &cx.theme;
    if lit {
        f.fill(r, 8. * m.scale, t.highlight_bg)?;
    }
    let fade = |c: Rgba| {
        if row.missing {
            Rgba {
                a: (u16::from(c.a) * 6 / 10) as u8,
                ..c
            }
        } else {
            c
        }
    };
    let (name_ink, icon_ink, sub_ink) = if lit {
        (
            t.highlight_text,
            t.highlight_text,
            Rgba {
                a: 0xD0,
                ..t.highlight_text
            },
        )
    } else {
        (fade(t.text), fade(t.text_secondary), fade(t.muted))
    };
    let pad = m.px(10.);
    let icon = m.px(16.);
    let mid = r.y() + r.height() as i32 / 2;
    let x = r.x() + pad;
    ui::icon(f, row.icon, ui::square(x + icon / 2, mid, icon), icon_ink)?;
    let tx = x + icon + m.px(10.);
    let mut right = r.right() - pad;
    if row.lock {
        let l = m.px(13.);
        let ink = if lit { t.highlight_text } else { t.muted };
        f.icon(Glyph::Lock, ui::square(right - l / 2, mid, l), ink)?;
        right -= l + m.px(6.);
    }
    let room = right - tx;
    let face = if lit { Face::Semibold } else { Face::Regular };
    let nst = style(face, m.small_px, name_ink);
    let lh = rows.lh;
    let (name_y, sub_y) = match &row.sub {
        Some(_) => {
            let top = mid - lh;
            (top, Some(top + lh))
        }
        None => (mid - lh / 2, None),
    };
    let name = fit(f, &row.name, nst, room);
    if !name.is_empty() {
        let nw = f.measure(&name, nst);
        f.text(
            &name,
            nst,
            Rect::new(tx, name_y, nw + 1, lh as u32),
            Align::Left,
        )?;
    }
    if let (Some(sub), Some(y)) = (&row.sub, sub_y) {
        let sst = style(Face::Mono, m.small_px, sub_ink);
        let shown = fit(f, sub, sst, room);
        if !shown.is_empty() {
            let sw = f.measure(&shown, sst);
            f.text(
                &shown,
                sst,
                Rect::new(tx, y, sw + 1, lh as u32),
                Align::Left,
            )?;
        }
    }
    Ok(())
}

/// A storage card: icon, name and device; the bar; free and total.
fn draw_card(
    f: &mut Frame,
    cx: &Cx,
    lay: &CardLayout,
    c: &Card,
    r: Rect,
    lit: bool,
    stack: bool,
) -> Result<(), String> {
    let m = &cx.m;
    let t = &cx.theme;
    let (fill, border, light) = glass(cx);
    let border = if lit { t.highlight_bg } else { border };
    f.panel(r, m.r_item, (fill, border, light))?;
    let x = r.x() + lay.pad_x;
    let w = r.width() as i32 - 2 * lay.pad_x;
    let lh = lay.lh;
    let mut y = r.y() + lay.pad_y;
    // Icon, name, device.
    let head_mid = y + lh;
    ui::icon(
        f,
        c.icon,
        ui::square(x + lay.icon / 2, head_mid, lay.icon),
        t.text_secondary,
    )?;
    let tx = x + lay.icon + lay.gap;
    let room = x + w - tx;
    let nst = style(Face::Semibold, m.small_px, t.text);
    let name = fit(f, &c.name, nst, room);
    let nw = f.measure(&name, nst);
    f.text(&name, nst, Rect::new(tx, y, nw + 1, lh as u32), Align::Left)?;
    let dst = style(Face::Mono, m.small_px, t.muted);
    let dev = fit(f, &c.device, dst, room);
    let dw = f.measure(&dev, dst);
    f.text(
        &dev,
        dst,
        Rect::new(tx, y + lh, dw + 1, lh as u32),
        Align::Left,
    )?;
    y += 2 * lh + lay.gap;
    // The bar: what is used.
    let radius = lay.bar as f32 / 2.;
    f.fill(Rect::new(x, y, w as u32, lay.bar as u32), radius, t.border)?;
    let used = ((w as f32 * c.used).round() as i32).clamp(0, w);
    if used > 0 {
        f.fill(
            Rect::new(x, y, used.max(lay.bar) as u32, lay.bar as u32),
            radius,
            t.highlight_bg,
        )?;
    }
    y += lay.bar + lay.gap;
    // "58,2 GB livres" and "de 119 GB" (on a line of its own when they do
    // not fit side by side).
    let reg = style(Face::Regular, m.small_px, t.text_secondary);
    let bold = style(Face::Semibold, m.small_px, t.text);
    let mut fx = x;
    for (part, st) in [(&c.free[0], reg), (&c.free[1], bold), (&c.free[2], reg)] {
        if part.is_empty() {
            continue;
        }
        let pw = f.measure(part, st);
        let room = x + w - fx;
        if pw as i32 > room {
            break;
        }
        f.text(part, st, Rect::new(fx, y, pw + 1, lh as u32), Align::Left)?;
        fx += pw as i32;
    }
    let ost = style(Face::Mono, m.small_px, t.muted);
    let of = fit(f, &c.of, ost, w);
    let ow = f.measure(&of, ost) as i32;
    let oy = if stack { y + lh } else { y };
    f.text(
        &of,
        ost,
        Rect::new(x + w - ow, oy, ow as u32 + 1, lh as u32),
        Align::Left,
    )?;
    Ok(())
}
