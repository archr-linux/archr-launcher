//! Arquivos (plan 5, Task 10; F022, F023, F129): the file manager's folder
//! (S16a) and its modals, one screen whose id follows the modal
//! (`maquetes/screens/tools.js`, s16a, s16f-s16j): the actions (S16f),
//! delete's question (S16g), the name keyboard (S16h), the progress (S16i)
//! the shortcuts (S16j) and the question of running a script (S16k).
//!
//! Nothing here touches the disk on the render thread: a folder is listed
//! (and its subfolders counted) on a [`Jobs`] worker and every change is an
//! engine job ([`crate::files::ops::Job`]) whose progress the screen polls.
//! The engine refuses what must not be touched (protected folders, mount
//! points, the root of /storage/roms for writing); the screen greys what it
//! knows will be refused and shows the engine's reason for the rest.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::files::ops::{Env, Job, Op, OpError, Outcome, Progress};
use crate::files::{self, run, Entry, Kind};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::net::Jobs;
use crate::screens::iptv::tpx;
use crate::screens::search;
use crate::screens::ui::{self, Icon, Lead, Row, Scroll, Trail};
use crate::screens::{self, icons, Open};
use archr_player_proto::{Item as QueueItem, Kind as PlayKind, MAX_QUEUE};
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Align, Face, Glyph, Keyboard, Rgba, Style};
use sdl2::rect::Rect;
use std::cell::Cell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Where the manager opens (`onboarding.js`'s card, KPlayer's start).
pub const ROOT: &str = "/storage/roms";

/// The folders counted for their second line, and the entries counted in
/// one (a bigger folder reads "Pasta" only).
const COUNTED_DIRS: usize = 256;
/// A modal for the progress shows only when the job outlives this: a small
/// copy is done before a dialog could be read.
pub const MODAL_AFTER: Duration = Duration::from_millis(150);
/// How often the screen looks for a worker's answer.
const POLL_EVERY: Duration = Duration::from_millis(90);
/// How often the open folder's mtime is looked at (a file written from
/// outside: the Wi-Fi transfer, SSH, a game). One stat, from the loop's
/// poll, never from a frame.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// `controls.js`, `files`, the mock-up's five (L2/R2, R1 and SELECT are in
/// the commands page, S04).
const FILES_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::X, "player.hint.actions"),
    (Hint::Y, "player.hint.mark"),
    (Hint::L1, "player.hint.shortcuts"),
    (Hint::B, "player.hint.up"),
];
/// `controls.js`, `modal`.
pub(crate) const MENU_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.select"),
    (Hint::UD, "player.hint.choose"),
    (Hint::B, "player.hint.close"),
];
/// `tools.js`, s16g: A and B (the buttons are chosen with the d-pad).
const DELETE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.confirm"),
    (Hint::B, "player.hint.cancel"),
];
/// `controls.js`, `kbfm`.
pub(crate) const NAME_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::Start, "player.hint.ok"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `progress`.
pub(crate) const PROGRESS_HINTS: &[(Hint, &str)] = &[(Hint::B, "player.hint.cancel")];

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba { r, g, b, a: 0xFF }
}

/// The tiles' colours (`FILES` of tools.js: folder #FF9F0A, archive and
/// text #8E8E93, pdf and video #0A84FF, script #30D158, list #BF5AF2, song
/// #FF375F, picture #30B0C7).
const GREY: Rgba = rgb(0x8E, 0x8E, 0x93);
const BLUE: Rgba = rgb(0x0A, 0x84, 0xFF);
const GREEN: Rgba = rgb(0x30, 0xD1, 0x58);
const PURPLE: Rgba = rgb(0xBF, 0x5A, 0xF2);
const PINK: Rgba = rgb(0xFF, 0x37, 0x5F);
const TEAL: Rgba = rgb(0x30, 0xB0, 0xC7);
/// `.pill.blue`'s text (#6CB6FF).
const PILL_INK: Rgba = rgb(0x6C, 0xB6, 0xFF);

/// One thing the actions menu can do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Copy,
    Move,
    Paste,
    Zip,
    Rename,
    Mkdir,
    Shortcuts,
    Hidden,
    Delete,
}

impl Action {
    /// s16f's order. No viewer and no editor action exists here (owner,
    /// 2026-12-16).
    const ALL: [Action; 9] = [
        Action::Copy,
        Action::Move,
        Action::Paste,
        Action::Zip,
        Action::Rename,
        Action::Mkdir,
        Action::Shortcuts,
        Action::Hidden,
        Action::Delete,
    ];

    fn icon(self, hidden: bool) -> Icon {
        match self {
            Action::Copy => Icon::Svg(icons::COPY),
            Action::Move => Icon::Svg(icons::SCISSORS),
            Action::Paste => Icon::Svg(icons::CLIPBOARD_PASTE),
            Action::Zip => Icon::Svg(icons::ARCHIVE),
            Action::Rename => Icon::Svg(icons::PENCIL),
            Action::Mkdir => Icon::Svg(icons::FOLDER_PLUS),
            Action::Shortcuts => Icon::Glyph(Glyph::FolderOpen),
            Action::Hidden if hidden => Icon::Glyph(Glyph::EyeOff),
            Action::Hidden => Icon::Glyph(Glyph::Eye),
            Action::Delete => Icon::Glyph(Glyph::Trash),
        }
    }

    fn label_key(self, hidden: bool) -> &'static str {
        match self {
            Action::Copy => "player.files.act_copy",
            Action::Move => "player.files.act_move",
            Action::Paste => "player.files.act_paste",
            Action::Zip => "player.files.act_zip",
            Action::Rename => "player.files.act_rename",
            Action::Mkdir => "player.files.act_mkdir",
            Action::Shortcuts => "player.files.act_shortcuts",
            Action::Hidden if hidden => "player.files.act_hide_hidden",
            Action::Hidden => "player.files.act_show_hidden",
            Action::Delete => "player.files.act_delete",
        }
    }
}

/// What a job is doing (its dialog's title and icon, its toast).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Work {
    Copy,
    Move,
    Delete,
    Zip,
    Mkdir,
    Rename,
    Extract,
}

impl Work {
    /// Mkdir and rename are instant: no dialog.
    pub(crate) fn dialog(self) -> bool {
        !matches!(self, Work::Mkdir | Work::Rename)
    }

    pub(crate) fn title_key(self) -> &'static str {
        match self {
            Work::Copy => "player.files.prog_copy",
            Work::Move => "player.files.prog_move",
            Work::Delete => "player.files.prog_delete",
            Work::Extract => "player.files.prog_extract",
            Work::Zip | Work::Mkdir | Work::Rename => "player.files.prog_zip",
        }
    }

    pub(crate) fn done_key(self) -> &'static str {
        match self {
            Work::Copy => "player.files.done_copy",
            Work::Move => "player.files.done_move",
            Work::Delete => "player.files.done_delete",
            Work::Zip => "player.files.done_zip",
            Work::Extract => "player.files.done_extract",
            Work::Mkdir => "player.files.done_mkdir",
            Work::Rename => "player.files.done_rename",
        }
    }

    pub(crate) fn icon(self) -> (&'static str, bool) {
        match self {
            Work::Move => (icons::SCISSORS, false),
            Work::Delete => (icons::TRASH, true),
            Work::Zip | Work::Extract => (icons::ARCHIVE, false),
            _ => (icons::COPY, false),
        }
    }
}

/// The copied or cut items waiting for a paste.
struct Clip {
    paths: Vec<PathBuf>,
    cut: bool,
}

/// A line of the folder: the entry and, for a folder, what is inside.
struct Item {
    entry: Entry,
    count: Option<u32>,
}

/// What the listing worker brings back.
struct Listed {
    dir: PathBuf,
    /// The folder's mtime, taken before it was read.
    mtime: Option<SystemTime>,
    result: Result<files::Listing, String>,
    counts: Vec<Option<u32>>,
}

/// What a name keyboard is for.
enum Naming {
    Rename { path: PathBuf, ext: String },
    Mkdir,
}

enum Modal {
    None,
    Actions(Scroll),
    Delete {
        paths: Vec<PathBuf>,
        ok: bool,
    },
    Name {
        kb: Box<Keyboard>,
        what: Naming,
    },
    Shortcuts {
        rows: Vec<(String, PathBuf)>,
        scroll: Scroll,
    },
    /// S16k: the script or program A was pressed on (F133).
    Run {
        path: PathBuf,
        scroll: Scroll,
    },
}

/// S16k's lines: with the Mini-Player (the default), without it, Cancelar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RunChoice {
    WithMini,
    WithoutMini,
    Cancel,
}

impl RunChoice {
    const ALL: [RunChoice; 3] = [
        RunChoice::WithMini,
        RunChoice::WithoutMini,
        RunChoice::Cancel,
    ];

    fn icon(self) -> Icon {
        match self {
            RunChoice::WithMini => Icon::Glyph(Glyph::Play),
            RunChoice::WithoutMini => Icon::Svg(icons::TERMINAL),
            RunChoice::Cancel => Icon::Glyph(Glyph::Close),
        }
    }

    fn label_key(self) -> &'static str {
        match self {
            RunChoice::WithMini => "player.files.run_with_mini",
            RunChoice::WithoutMini => "player.files.run_without_mini",
            RunChoice::Cancel => "player.files.run_cancel",
        }
    }
}

/// A running engine job.
pub(crate) struct Running {
    pub(crate) job: Job,
    pub(crate) work: Work,
    pub(crate) started: Instant,
    /// B asked to stop: the dialog says so until the job ends.
    pub(crate) cancelling: bool,
    /// What to put the focus on once the folder is listed again.
    pub(crate) focus: Option<PathBuf>,
}

pub struct FilesScreen {
    root: PathBuf,
    dir: PathBuf,
    items: Vec<Item>,
    truncated: bool,
    /// The last listing could not read the folder.
    failed: bool,
    scroll: Scroll,
    marks: HashSet<PathBuf>,
    clip: Option<Clip>,
    /// Names of the paste under way left out (a folder into itself).
    refused: Vec<String>,
    hidden: bool,
    modal: Modal,
    running: Option<Running>,
    /// S16i standing at a progress (the mock-up's capture).
    demo: Option<Progress>,
    env: Env,
    jobs: Option<Jobs<Listed>>,
    pending: Option<u64>,
    seq: u64,
    /// The mtime of the folder shown when it was listed.
    mtime: Option<SystemTime>,
    /// When the folder's mtime is looked at next.
    next_look: Instant,
    /// The path to put the focus on once the listing arrives.
    want: Option<PathBuf>,
    /// Else this line (after a delete the focus stays where it was).
    keep: Option<usize>,
    /// The first line a menu shows (the draw keeps it).
    menu_top: Cell<usize>,
    dirty: bool,
}

impl FilesScreen {
    /// The manager at [`ROOT`]; the modal of `id` is reached by buttons (a
    /// capture's pose), the folder is always the base.
    pub fn open(cx: &mut Cx, _id: ScreenId) -> Self {
        let mut s = Self::open_at(cx, cx.at(ROOT));
        match cx.pending.take() {
            Some(Open::FileProgress(p)) => s.demo = Some(p),
            other => cx.pending = other,
        }
        s
    }

    /// The manager at `dir`, listing it on a worker.
    pub fn open_at(cx: &mut Cx, dir: PathBuf) -> Self {
        let mut s = FilesScreen {
            root: cx.at("/"),
            dir,
            items: Vec::new(),
            truncated: false,
            failed: false,
            scroll: Scroll::default(),
            marks: HashSet::new(),
            clip: None,
            refused: Vec::new(),
            hidden: false,
            modal: Modal::None,
            running: None,
            demo: None,
            env: Env::default(),
            jobs: None,
            pending: None,
            seq: 0,
            mtime: None,
            next_look: Instant::now() + LOOK_EVERY,
            want: None,
            keep: None,
            menu_top: Cell::new(0),
            dirty: true,
        };
        s.list();
        s
    }

    /// The engine's world (a test's second file system, its slow blocks).
    pub fn with_env(mut self, env: Env) -> Self {
        self.env = env;
        self
    }

    // ---- what a test can look at ----

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn names(&self) -> Vec<&str> {
        self.items.iter().map(|i| i.entry.name.as_str()).collect()
    }

    pub fn focus(&self) -> usize {
        self.scroll.focus
    }

    pub fn marked(&self) -> usize {
        self.marks.len()
    }

    /// Items waiting to be pasted.
    pub fn clipboard(&self) -> usize {
        self.clip.as_ref().map_or(0, |c| c.paths.len())
    }

    /// The folder holds more than the 4096 entries shown.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The folder could not be read.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// The path bar's pill: "2 marcados", or what waits to be pasted.
    pub fn pill(&self, cx: &Cx) -> Option<String> {
        if !self.marks.is_empty() {
            let n = self.marks.len();
            return Some(cx.i18n.plural(
                "player.files.marked",
                n as f64,
                &[("count", &n.to_string())],
            ));
        }
        self.clip.as_ref().map(|c| {
            let n = c.paths.len();
            let key = if c.cut {
                "player.files.clip_cut"
            } else {
                "player.files.clip_copy"
            };
            cx.i18n.plural(key, n as f64, &[("count", &n.to_string())])
        })
    }

    /// The second line of line `n`.
    pub fn sub(&self, cx: &Cx, n: usize) -> String {
        let Some(item) = self.items.get(n) else {
            return String::new();
        };
        if item.entry.kind == Kind::Dir {
            return match item.count {
                Some(c) => cx.i18n.plural(
                    "player.files.folder_items",
                    f64::from(c),
                    &[("count", &screens::scores::thousands(cx, c))],
                ),
                None => cx.t("player.files.folder"),
            };
        }
        let size = size_text(cx, item.entry.size);
        match item.entry.modified {
            Some(t) => format!("{size} · {}", date_text(cx, t, SystemTime::now())),
            None => size,
        }
    }

    /// The actions with whether each can be chosen now (a greyed one says
    /// why when chosen).
    pub fn menu(&self, cx: &Cx) -> Vec<(String, bool)> {
        Action::ALL
            .iter()
            .map(|&a| (cx.t(a.label_key(self.hidden)), self.enabled(a).is_none()))
            .collect()
    }

    /// S16k's three lines.
    pub fn run_menu(&self, cx: &Cx) -> Vec<String> {
        match &self.modal {
            Modal::Run { .. } => RunChoice::ALL.iter().map(|c| cx.t(c.label_key())).collect(),
            _ => Vec::new(),
        }
    }

    /// Delete's question: its title and the names.
    pub fn delete_text(&self, cx: &Cx) -> Option<(String, String)> {
        match &self.modal {
            Modal::Delete { paths, .. } => Some(delete_text(cx, paths)),
            _ => None,
        }
    }

    /// The name keyboard.
    pub fn keyboard(&self) -> Option<&Keyboard> {
        match &self.modal {
            Modal::Name { kb, .. } => Some(kb),
            _ => None,
        }
    }

    /// The extension a rename keeps (shown at the right of its title).
    pub fn ext_hint(&self) -> Option<&str> {
        match &self.modal {
            Modal::Name {
                what: Naming::Rename { ext, .. },
                ..
            } if !ext.is_empty() => Some(ext),
            _ => None,
        }
    }

    /// S16j's lines.
    pub fn shortcut_labels(&self) -> Vec<String> {
        match &self.modal {
            Modal::Shortcuts { rows, .. } => rows.iter().map(|(l, _)| l.clone()).collect(),
            _ => Vec::new(),
        }
    }

    pub fn shortcut_focus(&self) -> usize {
        match &self.modal {
            Modal::Shortcuts { scroll, .. } => scroll.focus,
            _ => 0,
        }
    }

    /// The running job's progress (what S16i shows).
    pub fn progress(&self) -> Option<Progress> {
        match (&self.running, &self.demo) {
            (Some(r), _) => Some(r.job.progress()),
            (None, Some(p)) => Some(p.clone()),
            _ => None,
        }
    }

    // ---- listing ----

    fn jobs(&mut self) -> &Jobs<Listed> {
        self.jobs.get_or_insert_with(Jobs::new)
    }

    /// Lists `dir` again on a worker; what is in flight is dropped.
    fn list(&mut self) {
        self.items.clear();
        self.relist();
    }

    /// Lists the folder again keeping what is shown until the new listing
    /// comes (no empty frame in between), the focus on the same entry.
    fn refresh(&mut self) {
        self.want = self
            .items
            .get(self.scroll.focus)
            .map(|i| i.entry.path.clone());
        self.keep = Some(self.scroll.focus);
        self.relist();
    }

    fn relist(&mut self) {
        let (dir, hidden) = (self.dir.clone(), self.hidden);
        self.next_look = Instant::now() + LOOK_EVERY;
        self.jobs().cancel_all();
        self.seq += 1;
        let key = self.seq;
        let token = self.jobs().token();
        let queued = self
            .jobs()
            .spawn(key, move || list_dir(&dir, hidden, &token));
        self.pending = queued.then_some(key);
        self.failed = false;
        self.dirty = true;
    }

    /// The folder changed on disk since it was listed (its mtime moved):
    /// looked at once every [`LOOK_EVERY`], when nothing else is under way.
    fn look(&mut self) {
        let now = Instant::now();
        if now < self.next_look
            || self.pending.is_some()
            || self.running.is_some()
            || !matches!(self.modal, Modal::None)
        {
            return;
        }
        self.next_look = now + LOOK_EVERY;
        let mtime = std::fs::metadata(&self.dir).and_then(|m| m.modified()).ok();
        if mtime != self.mtime {
            self.refresh();
        }
    }

    /// Goes to `dir`: nothing marked, the focus on `focus` when it is there.
    fn go(&mut self, dir: PathBuf, focus: Option<PathBuf>) {
        self.dir = dir;
        self.marks.clear();
        self.scroll = Scroll::default();
        self.want = focus;
        self.keep = None;
        self.list();
    }

    fn arrived(&mut self, listed: Listed) {
        if listed.dir != self.dir {
            return;
        }
        self.mtime = listed.mtime;
        match listed.result {
            Ok(l) => {
                self.truncated = l.truncated;
                self.failed = false;
                self.items = l
                    .entries
                    .into_iter()
                    .zip(listed.counts)
                    .map(|(entry, count)| Item { entry, count })
                    .collect();
            }
            Err(e) => {
                log::info!("Archer Player: files: {}: {e}", self.dir.display());
                self.failed = true;
                self.items.clear();
            }
        }
        let want = self.want.take();
        let keep = self.keep.take();
        self.scroll = Scroll::default();
        if let Some(at) = want.and_then(|w| self.items.iter().position(|i| i.entry.path == w)) {
            self.scroll.focus = at;
        } else if let Some(at) = keep {
            self.scroll.focus = at.min(self.items.len().saturating_sub(1));
        }
        self.marks
            .retain(|p| self.items.iter().any(|i| &i.entry.path == p));
    }

    // ---- what the actions apply to ----

    /// The marked entries in list order; the focused one when none is.
    fn targets(&self) -> Vec<&Item> {
        if self.marks.is_empty() {
            return self.items.get(self.scroll.focus).into_iter().collect();
        }
        self.items
            .iter()
            .filter(|i| self.marks.contains(&i.entry.path))
            .collect()
    }

    /// The manager may write into `dir` (the app's `writable`; a test's
    /// trusted roots count).
    fn can_write(&self, dir: &Path) -> bool {
        files::writable(dir) || self.env.trusted_roots.iter().any(|r| dir.starts_with(r))
    }

    /// None when `action` can be chosen, else the toast that says why.
    fn enabled(&self, action: Action) -> Option<&'static str> {
        match action {
            Action::Copy | Action::Move | Action::Delete if self.targets().is_empty() => {
                Some("player.files.empty")
            }
            Action::Paste if self.clip.is_none() => Some("player.files.nothing_to_paste"),
            Action::Paste | Action::Mkdir if !self.can_write(&self.dir) => {
                Some("player.files.no_write")
            }
            Action::Zip if self.targets().is_empty() => Some("player.files.empty"),
            Action::Zip if !self.can_write(&self.dir) => Some("player.files.no_write"),
            Action::Rename if self.targets().len() != 1 => Some("player.files.rename_one"),
            _ => None,
        }
    }

    // ---- input ----

    fn open_entry(&mut self, cx: &mut Cx) -> Nav {
        let Some(item) = self.items.get(self.scroll.focus) else {
            return Nav::Stay;
        };
        match item.entry.kind {
            Kind::Dir => {
                let path = item.entry.path.clone();
                self.go(path, None);
            }
            // The archive's tree, a media list's items, the player: as
            // Arquivos opens them ([`open_file`]).
            Kind::Archive | Kind::Playlist | Kind::Station | Kind::Audio | Kind::Video => {
                let around: Vec<&Entry> = self.items.iter().map(|i| &i.entry).collect();
                return open_file(cx, &item.entry, &around);
            }
            // S16k asks how (F133). Only what the listing of this manager
            // shows, under its root, is ever offered to run.
            Kind::Script | Kind::Exec => {
                let path = item.entry.path.clone();
                if path.starts_with(&self.root) && !run::runnable(&path) {
                    // A program with no execute bit would be skipped by the
                    // start script after the app left: say so here instead.
                    cx.say(cx.t("player.files.run_noexec"));
                } else if path.starts_with(&self.root) {
                    self.menu_top.set(0);
                    self.modal = Modal::Run {
                        path,
                        scroll: Scroll::default(),
                    };
                }
            }
            // No viewer or editor here (owner, 2026-12-16): what it can
            // do is in the actions.
            Kind::Pdf | Kind::Text | Kind::Image | Kind::Other => self.open_actions(),
        }
        Nav::Stay
    }

    fn up(&mut self) -> Nav {
        let at_root = self.dir == self.root;
        let Some(parent) = self
            .dir
            .parent()
            .map(Path::to_path_buf)
            .filter(|_| !at_root)
        else {
            return Nav::Pop;
        };
        let child = self.dir.clone();
        self.go(parent, Some(child));
        Nav::Stay
    }

    fn mark(&mut self) {
        let Some(item) = self.items.get(self.scroll.focus) else {
            return;
        };
        let path = item.entry.path.clone();
        if !self.marks.remove(&path) {
            self.marks.insert(path);
        }
        if self.scroll.focus + 1 < self.items.len() {
            self.scroll.focus += 1;
        }
    }

    fn open_actions(&mut self) {
        // Over a folder still being listed the line in focus is not the
        // one the user saw: the menu would act on another item.
        if self.pending.is_some() {
            return;
        }
        self.menu_top.set(0);
        self.modal = Modal::Actions(Scroll::default());
    }

    fn open_shortcuts(&mut self, cx: &Cx) {
        let mut rows = Vec::new();
        for (i, s) in files::SHORTCUTS.iter().enumerate() {
            let path = cx.at(s);
            // A shortcut to a folder this console does not have is not shown.
            if !path.is_dir() {
                continue;
            }
            let label = if i == files::SHORTCUTS.len() - 1 {
                cx.t("player.files.archer_folder")
            } else {
                (*s).to_owned()
            };
            rows.push((label, path));
        }
        let scroll = Scroll {
            focus: rows.iter().position(|(_, p)| *p == self.dir).unwrap_or(0),
            top: 0,
        };
        self.menu_top.set(0);
        self.modal = Modal::Shortcuts { rows, scroll };
    }

    fn input_list(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let len = self.items.len();
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
            }
            Button::Down => {
                self.scroll.step(len, 1);
            }
            Button::A => return self.open_entry(cx),
            Button::B => return self.up(),
            Button::X => self.open_actions(),
            Button::Y => self.mark(),
            Button::L => self.open_shortcuts(cx),
            Button::R => return self.paste_or_player(cx),
            Button::Select => return screens::open(ScreenId::S10a),
            _ => {}
        }
        Nav::Stay
    }

    fn paste_or_player(&mut self, cx: &mut Cx) -> Nav {
        if self.clip.is_none() {
            return screens::to_player(cx);
        }
        self.run_action(Action::Paste, cx);
        Nav::Stay
    }

    fn input_actions(&mut self, b: Button, cx: &mut Cx) {
        let Modal::Actions(scroll) = &mut self.modal else {
            return;
        };
        match b {
            Button::Up => {
                scroll.step(Action::ALL.len(), -1);
            }
            Button::Down => {
                scroll.step(Action::ALL.len(), 1);
            }
            Button::B => self.modal = Modal::None,
            Button::A => {
                let action = Action::ALL[scroll.focus];
                self.modal = Modal::None;
                self.choose(action, cx);
            }
            _ => {}
        }
    }

    /// A on an action: what it asks, or the toast of why it cannot.
    fn choose(&mut self, action: Action, cx: &mut Cx) {
        if let Some(why) = self.enabled(action) {
            cx.say(cx.t(why));
            // The menu stays so the user can pick another.
            self.open_actions();
            return;
        }
        self.run_action(action, cx);
    }

    fn run_action(&mut self, action: Action, cx: &mut Cx) {
        if let Some(why) = self.enabled(action) {
            cx.say(cx.t(why));
            return;
        }
        match action {
            Action::Copy | Action::Move => {
                let paths: Vec<PathBuf> = self
                    .targets()
                    .iter()
                    .map(|i| i.entry.path.clone())
                    .collect();
                let cut = action == Action::Move;
                let n = paths.len();
                let key = if cut {
                    "player.files.clip_cut"
                } else {
                    "player.files.clip_copy"
                };
                cx.say(cx.i18n.plural(key, n as f64, &[("count", &n.to_string())]));
                self.clip = Some(Clip { paths, cut });
                self.marks.clear();
            }
            Action::Paste => {
                let Some(clip) = self.clip.as_ref() else {
                    return;
                };
                let to = self.dir.clone();
                // A folder of the clipboard that is the open one, or holds
                // it, cannot go there: it is left out and named, the rest
                // is pasted (the engine refuses the whole job otherwise).
                let (from, refused): (Vec<PathBuf>, Vec<PathBuf>) = clip
                    .paths
                    .iter()
                    .cloned()
                    .partition(|p| !files::into_itself(p, &to));
                let cut = clip.cut;
                self.refused = refused.iter().map(|p| name_of(p)).collect();
                if from.is_empty() {
                    cx.say(self.refused_text(cx));
                    self.refused.clear();
                    return;
                }
                let (op, work) = if cut {
                    (Op::Move { from, to }, Work::Move)
                } else {
                    (Op::Copy { from, to }, Work::Copy)
                };
                self.start(op, work, None);
            }
            Action::Zip => {
                let targets = self.targets();
                let stem = if targets.len() == 1 {
                    files::split_name(&targets[0].entry.name).0.to_owned()
                } else {
                    self.dir.file_name().map_or_else(
                        || "archive".to_owned(),
                        |n| n.to_string_lossy().into_owned(),
                    )
                };
                let from: Vec<PathBuf> = targets.iter().map(|i| i.entry.path.clone()).collect();
                let to = files::free_name(&self.dir, &format!("{stem}.zip"));
                let focus = Some(to.clone());
                self.start(Op::Zip { from, to }, Work::Zip, focus);
            }
            Action::Rename => {
                let Some((path, name, kind)) = self
                    .targets()
                    .first()
                    .map(|i| (i.entry.path.clone(), i.entry.name.clone(), i.entry.kind))
                else {
                    return;
                };
                // The name to type is the stem: the extension stays.
                let (stem, ext) = if kind == Kind::Dir {
                    (name.as_str(), "")
                } else {
                    files::split_name(&name)
                };
                let (stem, ext) = (stem.to_owned(), ext.to_owned());
                self.modal = Modal::Name {
                    kb: Box::new(Keyboard::new(Mode::FileName, stem)),
                    what: Naming::Rename { path, ext },
                };
            }
            Action::Mkdir => {
                self.modal = Modal::Name {
                    kb: Box::new(Keyboard::new(Mode::FileName, String::new())),
                    what: Naming::Mkdir,
                };
            }
            Action::Shortcuts => self.open_shortcuts(cx),
            Action::Hidden => {
                self.hidden = !self.hidden;
                let focus = self
                    .items
                    .get(self.scroll.focus)
                    .map(|i| i.entry.path.clone());
                self.want = focus;
                self.list();
            }
            Action::Delete => {
                let paths: Vec<PathBuf> = self
                    .targets()
                    .iter()
                    .map(|i| i.entry.path.clone())
                    .collect();
                self.modal = Modal::Delete { paths, ok: true };
            }
        }
    }

    fn input_delete(&mut self, b: Button) {
        let Modal::Delete { paths, ok } = &mut self.modal else {
            return;
        };
        match b {
            Button::Left => *ok = false,
            Button::Right => *ok = true,
            Button::B => self.modal = Modal::None,
            Button::A if !*ok => self.modal = Modal::None,
            Button::A => {
                let paths = std::mem::take(paths);
                self.modal = Modal::None;
                self.start(Op::Delete(paths), Work::Delete, None);
            }
            _ => {}
        }
    }

    fn input_name(&mut self, b: Button, cx: &mut Cx) {
        let Modal::Name { kb, what } = &mut self.modal else {
            return;
        };
        let typed = match b {
            Button::B => {
                self.modal = Modal::None;
                return;
            }
            Button::X => {
                kb.handle(Button::Y);
                return;
            }
            // Y is the keyboard's own erase too, SELECT nothing.
            Button::Select => return,
            b => kb.handle(b),
        };
        let Some(text) = typed else {
            return;
        };
        let text = text.trim().to_owned();
        let (name, from) = match what {
            Naming::Rename { path, ext } => (format!("{text}{ext}"), Some(path.clone())),
            Naming::Mkdir => (text, None),
        };
        if name_error(&self.dir, &name).is_some()
            || std::fs::symlink_metadata(self.dir.join(&name)).is_ok()
        {
            // Unchanged is not an error: nothing to do.
            if from
                .as_ref()
                .is_some_and(|p| p.file_name().is_some_and(|n| n == name.as_str()))
            {
                self.modal = Modal::None;
                return;
            }
            cx.say(cx.t("player.files.err_name"));
            return;
        }
        let target = self.dir.join(&name);
        self.modal = Modal::None;
        match from {
            Some(path) => self.start(Op::Rename { from: path, name }, Work::Rename, Some(target)),
            None => self.start(Op::Mkdir(target.clone()), Work::Mkdir, Some(target)),
        }
    }

    fn input_run(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let Modal::Run { path, scroll } = &mut self.modal else {
            return Nav::Stay;
        };
        match b {
            Button::Up => {
                scroll.step(RunChoice::ALL.len(), -1);
            }
            Button::Down => {
                scroll.step(RunChoice::ALL.len(), 1);
            }
            Button::B => self.modal = Modal::None,
            Button::A => {
                let choice = RunChoice::ALL[scroll.focus];
                let path = path.clone();
                self.modal = Modal::None;
                if choice == RunChoice::Cancel {
                    return Nav::Stay;
                }
                let req = run::RunRequest {
                    path,
                    mini: choice == RunChoice::WithMini,
                };
                match run::request(&req, &cx.runtime_dir()) {
                    Ok(()) => {
                        // The start script runs it; music and radio keep
                        // playing in the daemon.
                        cx.exit_code = run::EXIT_RUN;
                        return Nav::Exit;
                    }
                    Err(e) => {
                        log::warn!("Arquivos: run {}: {e}", req.path.display());
                        cx.say(cx.t("player.files.run_error"));
                    }
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    fn input_shortcuts(&mut self, b: Button) {
        let Modal::Shortcuts { rows, scroll } = &mut self.modal else {
            return;
        };
        match b {
            Button::Up => {
                scroll.step(rows.len(), -1);
            }
            Button::Down => {
                scroll.step(rows.len(), 1);
            }
            Button::B => self.modal = Modal::None,
            Button::A => {
                let Some((_, path)) = rows.get(scroll.focus) else {
                    return;
                };
                let path = path.clone();
                self.modal = Modal::None;
                self.go(path, None);
            }
            _ => {}
        }
    }

    // ---- jobs ----

    fn start(&mut self, op: Op, work: Work, focus: Option<PathBuf>) {
        self.running = Some(Running {
            job: Job::start_with(op, self.env.clone()),
            work,
            started: Instant::now(),
            cancelling: false,
            focus,
        });
        self.dirty = true;
    }

    /// The dialog shows once the job has outlived [`MODAL_AFTER`].
    fn dialog_shown(&self) -> bool {
        match &self.running {
            Some(r) => r.work.dialog() && r.started.elapsed() >= MODAL_AFTER,
            None => self.demo.is_some(),
        }
    }

    /// "Pasta alpha não pode ir para dentro dela mesma".
    fn refused_text(&self, cx: &Cx) -> String {
        cx.i18n.format(
            "player.files.err_into_itself_named",
            &[("name", &self.refused.join(", "))],
        )
    }

    fn finish(&mut self, cx: &mut Cx, outcome: Outcome) {
        let Some(run) = self.running.take() else {
            return;
        };
        match outcome {
            Outcome::Done { .. } => {
                if self.refused.is_empty() {
                    cx.say(cx.t(run.work.done_key()));
                } else {
                    // The rest is on screen; what was left out is told.
                    cx.say(self.refused_text(cx));
                }
                self.marks.clear();
                if run.work == Work::Move {
                    self.clip = None;
                }
            }
            Outcome::Cancelled => cx.say(cx.t("player.files.cancelled")),
            Outcome::Failed(e) => cx.say(error_text(cx, &e)),
            Outcome::NeedsPassword => cx.say(cx.t("player.files.err_password")),
        }
        self.refused.clear();
        self.want = run.focus;
        self.keep = Some(self.scroll.focus);
        self.list();
    }
}

/// "Apagar 2 itens?" and "a e b" (two names, or the first two and how many
/// more).
fn delete_text(cx: &Cx, paths: &[PathBuf]) -> (String, String) {
    let n = paths.len();
    let title = cx.i18n.plural(
        "player.files.delete_title",
        n as f64,
        &[("count", &n.to_string())],
    );
    let names: Vec<String> = paths.iter().map(|p| name_of(p)).collect();
    let text = match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        2 => cx.i18n.format(
            "player.files.and_two",
            &[("a", &names[0]), ("b", &names[1])],
        ),
        n => cx.i18n.format(
            "player.files.and_more",
            &[
                ("a", &names[0]),
                ("b", &names[1]),
                ("count", &(n - 2).to_string()),
            ],
        ),
    };
    (title, text)
}

/// A on a file both managers open alike (S16a and Arquivos' panes):
/// an archive's tree (S16b); a media list's items (S16d), or IPTV's own
/// lists for one in IPTV's folder; a song or a video played with the ones
/// of its kind among `around` (the folder listed, the library's rule, F011)
/// and the player opened over the manager, which stays under it: B from
/// the player is the folder with the focus where it was (F134). Any other
/// kind stays (each manager opens those its own way).
pub(crate) fn open_file(cx: &mut Cx, entry: &Entry, around: &[&Entry]) -> Nav {
    match entry.kind {
        Kind::Archive => {
            cx.pending = Some(Open::File(entry.path.clone()));
            screens::open(ScreenId::S16b)
        }
        // A list in IPTV's folder is an IPTV list (it was sent there as
        // one): IPTV's own lists, not the media list.
        Kind::Playlist
            if entry.path.parent() == Some(cx.at(crate::iptv::user::USER_DIR).as_path()) =>
        {
            screens::notices::gate(cx, screens::notices::Notice::Iptv, ScreenId::S12f)
        }
        Kind::Playlist | Kind::Station => {
            cx.pending = Some(Open::File(entry.path.clone()));
            screens::open(ScreenId::S16d)
        }
        Kind::Audio | Kind::Video => play_in(cx, entry, around),
        _ => Nav::Stay,
    }
}

/// [`open_file`] on a song or a video.
fn play_in(cx: &mut Cx, entry: &Entry, around: &[&Entry]) -> Nav {
    let kind = entry.kind;
    let same: Vec<&Entry> = around.iter().copied().filter(|e| e.kind == kind).collect();
    let at = same.iter().position(|e| e.path == entry.path).unwrap_or(0);
    let from = at
        .saturating_sub(MAX_QUEUE / 2)
        .min(same.len().saturating_sub(MAX_QUEUE));
    let items: Vec<QueueItem> = same[from..same.len().min(from + MAX_QUEUE)]
        .iter()
        .map(|e| QueueItem {
            path: e.path.to_string_lossy().into_owned(),
            title: None,
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        })
        .collect();
    let (play, show) = if kind == Kind::Video {
        (PlayKind::Video, ScreenId::S09a)
    } else {
        (PlayKind::Music, ScreenId::S08a)
    };
    if screens::load(cx, play, items, at - from) {
        screens::open(show)
    } else {
        Nav::Stay
    }
}

pub(crate) fn name_of(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Why `name` cannot be a name in `dir` (the engine's own check), None when
/// it can.
pub fn name_error(dir: &Path, name: &str) -> Option<&'static str> {
    (!files::valid_name_in(dir, name)).then_some("player.files.err_name")
}

/// The engine's reason, in words.
pub(crate) fn error_text(cx: &Cx, e: &OpError) -> String {
    match e {
        OpError::Protected(p) | OpError::NoTrash(p) => cx
            .i18n
            .format("player.files.err_protected", &[("name", &name_of(p))]),
        OpError::IntoItself => cx.t("player.files.err_into_itself"),
        OpError::NoSpace => cx.t("player.files.err_no_space"),
        OpError::NotFound => cx.t("player.files.err_not_found"),
        OpError::NameInvalid => cx.t("player.files.err_name"),
        OpError::NameInvalidFor { name } => cx.i18n.format(
            "arquivos.err_name_here",
            &[("name", &name.to_string_lossy())],
        ),
        OpError::TooBigForFs { name } => cx
            .i18n
            .format("arquivos.err_too_big", &[("name", &name.to_string_lossy())]),
        OpError::Removed => cx.t("arquivos.err_removed"),
        OpError::Unsupported => cx.t("arquivos.err_unsupported"),
        OpError::BadArchive => cx.t("player.files.err_archive"),
        OpError::WrongPassword => cx.t("player.files.err_password"),
        OpError::Io(reason) => cx.i18n.format("player.files.err_io", &[("reason", reason)]),
    }
}

/// The worker: the folder's entries and how many each folder holds.
fn list_dir(dir: &Path, hidden: bool, cancel: &AtomicBool) -> Listed {
    use std::sync::atomic::Ordering::Relaxed;
    let mtime = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
    let result = files::list(dir, hidden).map_err(|e| e.to_string());
    let mut counts = Vec::new();
    if let Ok(l) = &result {
        let mut counted = 0;
        for e in &l.entries {
            let count = (e.kind == Kind::Dir && counted < COUNTED_DIRS && !cancel.load(Relaxed))
                .then(|| {
                    counted += 1;
                    count_in(&e.path, hidden)
                })
                .flatten();
            counts.push(count);
        }
    }
    Listed {
        dir: dir.to_path_buf(),
        mtime,
        result,
        counts,
    }
}

/// The entries right inside `dir` (at most [`files::MAX_ENTRIES`]).
fn count_in(dir: &Path, hidden: bool) -> Option<u32> {
    let read = std::fs::read_dir(dir).ok()?;
    let n = read
        .filter_map(Result::ok)
        .filter(|e| hidden || !e.file_name().to_string_lossy().starts_with('.'))
        .take(files::MAX_ENTRIES)
        .count();
    Some(n as u32)
}

/// "312 MB", "4,2 MB", "1 KB": a whole number from 100 on or when the value
/// is whole, else one decimal with the locale's mark.
pub fn size_text(cx: &Cx, bytes: u64) -> String {
    if bytes < 1024 {
        return cx
            .i18n
            .format("player.files.bytes", &[("n", &bytes.to_string())]);
    }
    let (unit, key) = if bytes < 1 << 20 {
        (1024., "updates.kb")
    } else if bytes < 1 << 30 {
        (1_048_576., "updates.mb")
    } else {
        (1_073_741_824., "updates.gb")
    };
    let v = bytes as f64 / unit;
    let number = if v >= 100. || (v - v.round()).abs() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}").replace('.', &cx.t("details.decimal"))
    };
    cx.i18n.format(key, &[("value", &number)])
}

/// "hoje", "ontem", "2 dez", "2 dez 2025": the local day of `t` against
/// `now`'s.
pub fn date_text(cx: &Cx, t: SystemTime, now: SystemTime) -> String {
    let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (t, now) = (secs(t), secs(now));
    let (Some(then), Some(today)) = (
        archr_ui::status::local_time(t),
        archr_ui::status::local_time(now),
    ) else {
        return String::new();
    };
    let day = |unix: u64, tm: &libc::tm| (unix as i64 + i64::from(tm.tm_gmtoff)).div_euclid(86_400);
    let ago = day(now, &today) - day(t, &then);
    if ago <= 0 {
        return cx.t("player.files.today");
    }
    if ago == 1 {
        return cx.t("time.yesterday");
    }
    let month = cx.t(&format!("datetime.short_{}", then.tm_mon.clamp(0, 11) + 1));
    if then.tm_year == today.tm_year {
        return cx.i18n.format(
            "player.files.date",
            &[("day", &then.tm_mday.to_string()), ("month", &month)],
        );
    }
    screens::spotify::date(cx, UNIX_EPOCH + Duration::from_secs(t))
}

/// A line's tile: its icon and colour.
pub(crate) fn tile(cx: &Cx, kind: Kind) -> (Icon, Rgba) {
    match kind {
        Kind::Dir => (Icon::Glyph(Glyph::Folder), cx.theme.warning),
        Kind::Archive => (Icon::Svg(icons::FILE_ARCHIVE), GREY),
        Kind::Script | Kind::Exec => (Icon::Svg(icons::FILE_CODE), GREEN),
        Kind::Pdf => (Icon::Svg(icons::FILE_TEXT), BLUE),
        Kind::Playlist | Kind::Station => (Icon::Svg(icons::LIST_MUSIC), PURPLE),
        Kind::Audio => (Icon::Svg(icons::FILE_MUSIC), PINK),
        Kind::Video => (Icon::Svg(icons::FILE_VIDEO), BLUE),
        Kind::Image => (Icon::Svg(icons::FILE_IMAGE), TEAL),
        Kind::Text | Kind::Other => (Icon::Svg(icons::FILE_TEXT), GREY),
    }
}

// ------------------------------------------------------------- drawing

impl FilesScreen {
    fn shown_path(&self) -> String {
        match self.dir.strip_prefix(&self.root) {
            Ok(rel) if rel.as_os_str().is_empty() => "/".to_owned(),
            Ok(rel) => format!("/{}", rel.display()),
            Err(_) => self.dir.display().to_string(),
        }
    }

    /// The path bar (`.fm .path`: the drive, the folder, the pill) on the
    /// line starting at `y`; its height.
    fn draw_path(&self, f: &mut Frame, cx: &Cx, y: i32) -> Result<i32, String> {
        let pill = self.pill(cx).map(|text| {
            let cut = self.marks.is_empty() && self.clip.as_ref().is_some_and(|c| c.cut);
            PathPill {
                text,
                blue: true,
                svg: Some(if cut { icons::SCISSORS } else { icons::COPY }),
            }
        });
        let path = self.shown_path();
        let (pre, last) = match path.rsplit_once('/') {
            Some((a, b)) if !b.is_empty() => (format!("{a}/"), b.to_owned()),
            _ => (String::new(), path.clone()),
        };
        path_bar(
            f,
            cx,
            y,
            Icon::Glyph(Glyph::Storage),
            &pre,
            &last,
            pill.as_ref(),
        )
    }

    /// The body: the path bar and the lines (or why there are none).
    fn draw_body(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.crumb.home")),
            &cx.t("player.home.files"),
        )?;
        let path_h = self.draw_path(f, cx, m.top_h)?;
        let top = m.top_h + path_h + m.px(6.);
        let bottom = m.h as i32 - m.foot_h;
        if self.items.is_empty() {
            if self.pending.is_none() {
                let key = if self.failed {
                    "player.files.unreadable"
                } else {
                    "player.files.empty"
                };
                ui::empty(f, cx, (top, bottom), &cx.t(key), None)?;
            }
            return Ok(());
        }
        let pitch = m.row2_h + m.row_gap;
        let width = (m.w as i32 - 2 * m.pad) as u32;
        let lines = (((bottom + m.px(8.) - top + m.row_gap) / pitch).max(1)) as usize;
        let first = self.scroll.view(self.items.len(), 1, lines);
        let mut y = top;
        for n in (first..self.items.len()).take(lines) {
            let item = &self.items[n];
            let (icon, color) = tile(cx, item.entry.kind);
            let sub = self.sub(cx, n);
            let mut row = Row::new(&item.entry.name);
            row.sub = Some(&sub);
            row.mark = Some(self.marks.contains(&item.entry.path));
            row.lead = Lead::Tile(color, icon);
            row.trail = if item.entry.kind == Kind::Dir {
                Trail::Chevron
            } else {
                Trail::None
            };
            row.focus = n == self.scroll.focus;
            ui::row(f, cx, Rect::new(m.pad, y, width, m.row2_h as u32), &row)?;
            y += pitch;
        }
        Ok(())
    }

    /// The base screen: the body and its footer (the modals draw their own).
    fn draw_base(&mut self, f: &mut Frame, cx: &Cx, footer: bool) -> Result<(), String> {
        self.draw_body(f, cx)?;
        if footer {
            chrome::footer(f, cx, FILES_HINTS)?;
            ui::toast(f, cx)?;
        }
        Ok(())
    }

    fn draw_actions(&self, f: &mut Frame, cx: &Cx, focus: usize) -> Result<(), String> {
        let targets = self.targets();
        let (title, sub) = match targets.as_slice() {
            [one] => {
                let kind = if one.entry.kind == Kind::Dir {
                    cx.t("player.files.folder")
                } else {
                    kind_label(&one.entry.name)
                };
                let sub = if one.entry.kind == Kind::Dir || kind.is_empty() {
                    kind
                } else {
                    format!("{} · {kind}", size_text(cx, one.entry.size))
                };
                (one.entry.name.clone(), sub)
            }
            many if many.len() > 1 => {
                let n = many.len();
                let total: u64 = many.iter().map(|i| i.entry.size).sum();
                (
                    cx.i18n
                        .plural("player.files.items", n as f64, &[("count", &n.to_string())]),
                    size_text(cx, total),
                )
            }
            _ => (name_of(&self.dir), cx.t("player.files.folder")),
        };
        let lines: Vec<MenuLine> = Action::ALL
            .iter()
            .map(|&a| MenuLine {
                label: cx.t(a.label_key(self.hidden)),
                icon: a.icon(self.hidden),
                danger: a == Action::Delete,
                dim: self.enabled(a).is_some(),
            })
            .collect();
        draw_menu(f, cx, (&title, &sub), &lines, focus, &self.menu_top)
    }

    /// s16k: the script's name and "Script · 1 KB", then the three lines.
    fn draw_run(&self, f: &mut Frame, cx: &Cx, path: &Path, focus: usize) -> Result<(), String> {
        let name = name_of(path);
        let (kind, size) = self
            .items
            .iter()
            .find(|i| i.entry.path == path)
            .map_or((Kind::Script, 0), |i| (i.entry.kind, i.entry.size));
        let kind = cx.t(if kind == Kind::Exec {
            "player.files.run_kind_exec"
        } else {
            "player.files.run_kind_script"
        });
        let sub = format!("{kind} · {}", size_text(cx, size));
        let lines: Vec<MenuLine> = RunChoice::ALL
            .iter()
            .map(|&c| MenuLine {
                label: cx.t(c.label_key()),
                icon: c.icon(),
                danger: false,
                dim: false,
            })
            .collect();
        draw_menu_w(f, cx, (&name, &sub), &lines, focus, &self.menu_top, 320.)
    }

    fn draw_shortcuts(
        &self,
        f: &mut Frame,
        cx: &Cx,
        rows: &[(String, PathBuf)],
        focus: usize,
    ) -> Result<(), String> {
        let lines: Vec<MenuLine> = rows
            .iter()
            .map(|(label, path)| MenuLine {
                label: label.clone(),
                icon: Icon::Glyph(if *path == self.root {
                    Glyph::Storage
                } else {
                    Glyph::Folder
                }),
                danger: false,
                dim: false,
            })
            .collect();
        draw_menu(
            f,
            cx,
            (&cx.t("player.files.goto"), ""),
            &lines,
            focus,
            &self.menu_top,
        )
    }

    fn draw_delete(
        &self,
        f: &mut Frame,
        cx: &Cx,
        paths: &[PathBuf],
        ok: bool,
    ) -> Result<(), String> {
        let (title, text) = delete_text(cx, paths);
        let danger = cx.theme.danger;
        ui::dialog(
            f,
            cx,
            &ui::Dialog {
                icon: Icon::Glyph(Glyph::Trash),
                tint: danger,
                title: &title,
                text: &text,
                cancel: &cx.t("player.hint.cancel"),
                action: &cx.t("player.files.act_delete"),
                action_fill: danger,
                action_text: white(0xFF),
                hints: DELETE_HINTS,
                toggles: &[],
            },
            if ok {
                ui::DialogFocus::Action
            } else {
                ui::DialogFocus::Cancel
            },
        )
    }

    fn draw_name(
        &self,
        f: &mut Frame,
        cx: &Cx,
        kb: &Keyboard,
        what: &Naming,
    ) -> Result<(), String> {
        let (title, ext) = match what {
            Naming::Rename { ext, .. } => (cx.t("player.files.act_rename"), Some(ext.as_str())),
            Naming::Mkdir => (cx.t("player.files.act_mkdir"), None),
        };
        draw_sheet(f, cx, kb, &title, ext)
    }

    /// `.dialog` (s16i): the running job's, or the capture's pose.
    fn draw_progress(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        match (&self.running, &self.demo) {
            (Some(r), _) => draw_progress_dialog(f, cx, &r.job.progress(), r.work, r.cancelling),
            (None, Some(p)) => draw_progress_dialog(f, cx, p, Work::Copy, false),
            _ => Ok(()),
        }
    }
}

/// "12,4 MB/s · 19 s": the speed and the time left (the speed alone when
/// the time is not known yet).
fn speed_text(cx: &Cx, p: &Progress) -> String {
    if p.total == 0 || p.speed == 0 {
        return String::new();
    }
    let speed = size_text(cx, p.speed);
    match p.eta {
        Some(eta) => {
            let secs = eta.as_secs().max(1);
            let eta = if secs < 60 {
                cx.i18n
                    .format("player.files.eta_secs", &[("secs", &secs.to_string())])
            } else {
                ui::duration(secs as u32)
            };
            cx.i18n
                .format("player.files.speed", &[("speed", &speed), ("eta", &eta)])
        }
        None => cx
            .i18n
            .format("player.files.speed_only", &[("speed", &speed)]),
    }
}

/// "PDF", "ZIP": the extension, upper case; empty without one.
pub(crate) fn kind_label(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => ext.to_uppercase(),
        _ => String::new(),
    }
}

/// One line of a menu card.
pub(crate) struct MenuLine {
    pub(crate) label: String,
    pub(crate) icon: Icon,
    pub(crate) danger: bool,
    pub(crate) dim: bool,
}

/// `.menu` (s16f, s16j): the card at the top right with its head and
/// the lines, the focus kept in view.
pub(crate) fn draw_menu(
    f: &mut Frame,
    cx: &Cx,
    head: (&str, &str),
    lines: &[MenuLine],
    focus: usize,
    menu_top: &Cell<usize>,
) -> Result<(), String> {
    draw_menu_w(f, cx, head, lines, focus, menu_top, 280.)
}

/// [`draw_menu`] with the card `width` css px wide (s16k's is 320).
pub(crate) fn draw_menu_w(
    f: &mut Frame,
    cx: &Cx,
    head: (&str, &str),
    lines: &[MenuLine],
    focus: usize,
    menu_top: &Cell<usize>,
    width: f32,
) -> Result<(), String> {
    let m = &cx.m;
    let s = m.scale;
    f.fill(Rect::new(0, 0, m.w, m.h), 0., ui::SCRIM)?;
    let w = m.px(width).min(m.w as i32 - 2 * m.pad);
    let top = if m.class == crate::layout::Class::Square {
        m.px(70.)
    } else {
        m.px(60.)
    };
    let max_h = m.h as i32 - m.px(116.);
    let h2 = style(Face::Semibold, tpx(cx, 18.), cx.theme.text);
    let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
    let h2_h = (18. * 1.25 * s).round() as i32;
    let sub_h = (14. * 1.25 * s).round() as i32;
    let head_h = h2_h
        + if head.1.is_empty() {
            0
        } else {
            m.px(2.) + sub_h
        };
    let (pad_top, pad_side, pad_bottom, head_gap) = (m.px(12.), m.px(8.), m.px(8.), m.px(8.));
    let (row_h, gap) = (m.px(40.), m.px(2.));
    // `.list.fit`: only whole lines show and the card closes under them.
    let fixed = pad_top + head_h + head_gap + pad_bottom;
    let fit = (((max_h - fixed + gap) / (row_h + gap)).max(1) as usize).min(lines.len());
    let h = fixed + fit as i32 * (row_h + gap) - gap;
    let rect = Rect::new(m.w as i32 - m.pad - w, top, w as u32, h as u32);
    ui::card(
        f,
        cx,
        rect,
        22. * s,
        Rgba {
            r: 0x26,
            g: 0x26,
            b: 0x2E,
            a: 0xD9,
        },
    )?;
    let mut y = rect.y() + pad_top;
    let tx = rect.x() + pad_side + m.px(10.);
    let tw = w - 2 * pad_side - 2 * m.px(10.);
    ui::line(
        f,
        head.0,
        h2,
        tx,
        y + (h2_h - line_h(h2.size) as i32) / 2,
        tw,
    )?;
    if !head.1.is_empty() {
        ui::line(
            f,
            head.1,
            small,
            tx,
            y + h2_h + m.px(2.) + (sub_h - line_h(small.size) as i32) / 2,
            tw,
        )?;
    }
    y += head_h + head_gap;
    let pitch = row_h + gap;
    let visible = fit;
    let mut scroll = Scroll {
        focus,
        top: menu_top.get(),
    };
    let first = scroll.view(lines.len(), 1, visible);
    menu_top.set(scroll.top);
    for (n, line) in lines.iter().enumerate().skip(first).take(visible) {
        let r = Rect::new(
            rect.x() + pad_side,
            y,
            (w - 2 * pad_side) as u32,
            row_h as u32,
        );
        let mut row = Row::new(&line.label);
        row.lead = Lead::Glyph(line.icon);
        row.danger = line.danger;
        row.dim = line.dim;
        row.focus = n == focus;
        ui::row(f, cx, r, &row)?;
        y += pitch;
    }
    chrome::footer_with(f, cx, MENU_HINTS, false)
}

/// `.sheet` (s16h): the title and the kept extension, the field, the keys
/// (a password shows as dots).
pub(crate) fn draw_sheet(
    f: &mut Frame,
    cx: &Cx,
    kb: &Keyboard,
    title: &str,
    ext: Option<&str>,
) -> Result<(), String> {
    draw_sheet_sel(f, cx, kb, title, ext, false)
}

/// [`draw_sheet`]; `selected`: the field's text is selected (Arquivos'
/// new file, S40o: the next letter typed replaces it), drawn on the
/// theme's highlight.
pub(crate) fn draw_sheet_sel(
    f: &mut Frame,
    cx: &Cx,
    kb: &Keyboard,
    title: &str,
    ext: Option<&str>,
    selected: bool,
) -> Result<(), String> {
    let m = &cx.m;
    let s = m.scale;
    f.fill(Rect::new(0, 0, m.w, m.h), 0., ui::SCRIM)?;
    let (side, inner) = (m.px(12.), m.px(16.));
    let gap = m.px(10.);
    let left = side + inner;
    let width = m.w as i32 - 2 * (side + inner);
    let key_h = m.px(34.);
    // `padding-bottom: 56` keeps the footer clear.
    let keys_bottom = m.h as i32 - m.px(56.);
    let keys_top = search::key_rects_in(m, kb, keys_bottom, key_h, left, width)
        .first()
        .and_then(|r| r.first())
        .map_or(keys_bottom, |r| r.y());
    // The field (`.field`, 40) 10 above the keys.
    let field_h = m.px(40.);
    let fy = keys_top - gap - field_h;
    let h2_h = (18. * 1.25 * s).round() as i32;
    let hy = fy - gap - h2_h;
    let sheet_top = hy - m.px(14.);
    // The sheet reaches below the screen so only its top corners show.
    let sheet = Rect::new(
        side,
        sheet_top,
        (m.w as i32 - 2 * side) as u32,
        (m.h as i32 - sheet_top + m.px(40.)) as u32,
    );
    ui::card(
        f,
        cx,
        sheet,
        26. * s,
        Rgba {
            r: 0x2A,
            g: 0x2A,
            b: 0x33,
            a: 0xE6,
        },
    )?;
    search::keyboard_in(
        f,
        cx,
        kb,
        keys_bottom,
        &cx.t("player.hint.ok"),
        key_h,
        (left, width),
    )?;
    let h2 = style(Face::Semibold, tpx(cx, 18.), cx.theme.text);
    ui::line(
        f,
        title,
        h2,
        left,
        hy + (h2_h - line_h(h2.size) as i32) / 2,
        width,
    )?;
    // The extension a rename keeps, at the right of the title.
    if let Some(ext) = ext {
        if !ext.is_empty() {
            let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
            let ew = f.measure(ext, small) as i32;
            ui::line(
                f,
                ext,
                small,
                left + width - ew,
                hy + (h2_h - line_h(small.size) as i32) / 2,
                ew + 1,
            )?;
        }
    }
    // The field.
    let field = Rect::new(left, fy, width as u32, field_h as u32);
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
    let st = style(Face::Regular, m.px(17.) as u16, cx.theme.text);
    let x = left + m.px(14.);
    let room = width - 2 * m.px(14.) - m.px(10.);
    // A long name shows its end (what is being typed).
    let display = kb.display();
    let mut shown = display.as_str();
    while !shown.is_empty() && f.measure(shown, st) as i32 > room.max(0) {
        let mut cut = shown.char_indices().skip(1);
        shown = cut.next().map_or("", |(i, _)| &shown[i..]);
    }
    let tw = f.measure(shown, st) as i32;
    let mut cursor = x;
    if selected && !shown.is_empty() {
        let lh = line_h(st.size) as i32;
        let pad = m.px(3.);
        f.fill(
            Rect::new(x - pad, mid - lh / 2, (tw + 2 * pad) as u32, lh as u32),
            4. * s,
            Rgba {
                a: 0x80,
                ..cx.theme.highlight_bg
            },
        )?;
    }
    if !shown.is_empty() {
        ui::line(f, shown, st, x, mid - line_h(st.size) as i32 / 2, tw + 1)?;
        cursor += tw + m.px(8.);
    }
    f.fill(
        Rect::new(cursor, mid - m.px(10.), m.px(2.) as u32, m.px(20.) as u32),
        0.,
        cx.theme.highlight_bg,
    )?;
    chrome::footer_with(f, cx, NAME_HINTS, false)
}

/// `.dialog` (s16i): the icon, the title, the percent, the bar, the two
/// figures and the file.
pub(crate) fn draw_progress_dialog(
    f: &mut Frame,
    cx: &Cx,
    p: &Progress,
    work: Work,
    cancelling: bool,
) -> Result<(), String> {
    let m = &cx.m;
    let s = m.scale;
    f.fill(Rect::new(0, 0, m.w, m.h), 0., ui::SCRIM)?;
    let (pad, gap) = (m.px(22.), m.px(12.));
    let w = m.px(400.).min(m.w as i32 - 2 * m.pad);
    let inner = w - 2 * pad;
    let (ic, bar_h) = (m.px(44.), m.px(6.));
    let dt = Style {
        face: Face::Bold,
        size: ((19. * s - 0.01).ceil() as u16).max(1),
        color: cx.theme.text,
        tracking: (-0.01 * 19. * s * 64.).round() as i16,
    };
    let pct_st = Style {
        face: Face::Bold,
        size: ((28. * s - 0.01).ceil() as u16).max(1),
        color: cx.theme.text,
        tracking: (-0.02 * 28. * s * 64.).round() as i16,
    };
    let times = style(Face::Regular, tpx(cx, 14.), cx.theme.text_secondary);
    let dd = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
    let dt_h = (19. * 1.2 * s).round() as i32;
    let pct_h = (28. * 1.2 * s).round() as i32;
    let times_h = (14. * 1.25 * s).round() as i32;
    let dd_h = (15. * 1.35 * s).round() as i32;
    let h =
        pad + ic + gap + dt_h + gap + pct_h + gap + bar_h + gap + times_h + gap + dd_h + m.px(20.);
    let x = (m.w as i32 - w) / 2;
    let y = (m.h as i32 - h) / 2;
    ui::dialog_base(f, cx, Rect::new(x, y, w as u32, h as u32))?;
    let (svg, danger) = work.icon();
    let tint = if danger { cx.theme.danger } else { BLUE };
    let mut ty = y + pad;
    let c = Rect::new(x + (w - ic) / 2, ty, ic as u32, ic as u32);
    f.fill(c, ic as f32 / 2. - 0.5, Rgba { a: 0x29, ..tint })?;
    f.svg(
        svg,
        ui::square(c.center().x(), c.center().y(), m.px(22.)),
        tint,
    )?;
    ty += ic + gap;
    let n = p.total_items.max(1);
    let title = cx
        .i18n
        .plural(work.title_key(), f64::from(n), &[("count", &n.to_string())]);
    ui::line_centered(
        f,
        &title,
        dt,
        x + pad,
        ty + (dt_h - line_h(dt.size) as i32) / 2,
        inner,
    )?;
    ty += dt_h + gap;
    // Bytes when the job counts them, else the items.
    let (done, whole) = if p.total > 0 {
        (p.bytes as f64, p.total as f64)
    } else {
        (f64::from(p.items), f64::from(p.total_items.max(1)))
    };
    let frac = (done / whole.max(1.)).clamp(0., 1.);
    let pct = format!("{}%", (frac * 100.).floor() as u32);
    ui::line_centered(
        f,
        &pct,
        pct_st,
        x + pad,
        ty + (pct_h - line_h(pct_st.size) as i32) / 2,
        inner,
    )?;
    ty += pct_h + gap;
    let bar = Rect::new(x + pad, ty, inner as u32, bar_h as u32);
    f.fill(bar, bar_h as f32 / 2., white(0x2E))?;
    let filled = (f64::from(inner) * frac).round() as u32;
    if filled > 0 {
        f.fill(
            Rect::new(bar.x(), bar.y(), filled, bar.height()),
            bar_h as f32 / 2.,
            cx.theme.highlight_bg,
        )?;
    }
    ty += bar_h + gap;
    let left = if p.total > 0 {
        cx.i18n.format(
            "player.files.of",
            &[
                ("done", &size_text(cx, p.bytes)),
                ("total", &size_text(cx, p.total)),
            ],
        )
    } else {
        cx.i18n.format(
            "player.files.of",
            &[
                ("done", &p.items.to_string()),
                ("total", &p.total_items.to_string()),
            ],
        )
    };
    let right = speed_text(cx, p);
    let lh = line_h(times.size) as i32;
    let rw = f.measure(&right, times) as i32;
    ui::line(
        f,
        &left,
        times,
        x + pad,
        ty + (times_h - lh) / 2,
        inner - rw - gap,
    )?;
    if !right.is_empty() {
        ui::line(
            f,
            &right,
            times,
            x + pad + inner - rw,
            ty + (times_h - lh) / 2,
            rw + 1,
        )?;
    }
    ty += times_h + gap;
    let current = if cancelling {
        cx.t("player.files.cancelling")
    } else {
        p.current.clone()
    };
    ui::line_centered(
        f,
        &current,
        dd,
        x + pad,
        ty + (dd_h - line_h(dd.size) as i32) / 2,
        inner,
    )?;
    chrome::footer_with(f, cx, PROGRESS_HINTS, false)
}

/// The pill at the right of a path bar.
pub(crate) struct PathPill {
    pub(crate) text: String,
    /// `.pill.blue` (a clipboard, marks) or the plain one (`#FFFFFF1F`).
    pub(crate) blue: bool,
    pub(crate) svg: Option<&'static str>,
}

/// `.fm .path` on the line starting at `y`: `lead` icon, `pre` in the
/// secondary colour, `last` in the primary one (a long `pre` loses its
/// start, never `last`), the pill at the right; the bar's height.
pub(crate) fn path_bar(
    f: &mut Frame,
    cx: &Cx,
    y: i32,
    lead: Icon,
    pre: &str,
    last: &str,
    pill: Option<&PathPill>,
) -> Result<i32, String> {
    let m = &cx.m;
    let h = m.px(22.);
    let mid = y + h / 2;
    let mut x = m.pad + m.px(4.);
    let i = m.px(15.);
    let at = ui::square(x + i / 2, mid, i);
    match lead {
        Icon::Glyph(g) => f.icon(g, at, cx.theme.text_secondary)?,
        Icon::Svg(svg) => f.svg(svg, at, cx.theme.text_secondary)?,
    }
    x += i + m.px(6.);
    let mut limit = m.w as i32 - m.pad - m.px(4.);
    if let Some(pill) = pill {
        let ink = if pill.blue {
            PILL_INK
        } else {
            cx.theme.text_secondary
        };
        let st = style(Face::Semibold, m.small_px, ink);
        let tw = f.measure(&pill.text, st) as i32;
        let icon = m.px(14.);
        let lead_w = if pill.svg.is_some() {
            icon + m.px(5.)
        } else {
            0
        };
        let w = m.px(8.) + lead_w + tw + m.px(8.);
        let r = Rect::new(limit - w, y, w as u32, h as u32);
        let fill = if pill.blue {
            Rgba { a: 0x33, ..BLUE }
        } else {
            white(0x1F)
        };
        f.fill(r, h as f32 / 2., fill)?;
        if let Some(svg) = pill.svg {
            f.svg(svg, ui::square(r.x() + m.px(8.) + icon / 2, mid, icon), ink)?;
        }
        let lh = line_h(st.size);
        f.text(
            &pill.text,
            st,
            Rect::new(
                r.x() + m.px(8.) + lead_w,
                mid - lh as i32 / 2,
                tw as u32 + 1,
                lh,
            ),
            Align::Left,
        )?;
        limit = r.x() - m.px(8.);
    }
    let (a, b) = (
        style(Face::Regular, m.hint_px, cx.theme.text_secondary),
        style(Face::Semibold, m.hint_px, cx.theme.text),
    );
    let room = (limit - x).max(0);
    let bw = f.measure(last, b) as i32 + m.px(6.);
    let mut pre = pre.to_owned();
    if !pre.is_empty() && f.measure(&pre, a) as i32 + bw > room {
        let chars: Vec<char> = pre.chars().collect();
        pre = (1..chars.len())
            .map(|from| format!("…{}", chars[from..].iter().collect::<String>()))
            .find(|c| f.measure(c, a) as i32 + bw <= room)
            .unwrap_or_default();
    }
    let lh = line_h(a.size) as i32;
    let mut tx = x;
    if !pre.is_empty() {
        let pw = f.measure(&pre, a) as i32;
        f.text(
            &pre,
            a,
            Rect::new(tx, mid - lh / 2, pw as u32 + 1, lh as u32),
            Align::Left,
        )?;
        // `.path` is a flex row with a gap of 6.
        tx += pw + m.px(6.);
    }
    f.text(
        last,
        b,
        Rect::new(tx, mid - lh / 2, (room - (tx - x)).max(1) as u32, lh as u32),
        Align::Left,
    )?;
    Ok(h)
}

impl Screen for FilesScreen {
    fn id(&self) -> ScreenId {
        if self.dialog_shown() {
            return ScreenId::S16i;
        }
        match self.modal {
            Modal::None => ScreenId::S16a,
            Modal::Actions(_) => ScreenId::S16f,
            Modal::Delete { .. } => ScreenId::S16g,
            Modal::Name { .. } => ScreenId::S16h,
            Modal::Shortcuts { .. } => ScreenId::S16j,
            Modal::Run { .. } => ScreenId::S16k,
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.demo.is_some() {
            // The capture's progress: the lines behind it move, B closes.
            match b {
                Button::B => self.demo = None,
                Button::Down => {
                    self.scroll.step(self.items.len(), 1);
                }
                Button::Up => {
                    self.scroll.step(self.items.len(), -1);
                }
                _ => {}
            }
            return Nav::Stay;
        }
        if let Some(run) = self.running.as_mut() {
            // A job in flight takes only B: stop it (the dialog says so).
            if b == Button::B && !run.cancelling {
                run.cancelling = true;
                run.job.cancel();
            }
            return Nav::Stay;
        }
        match self.modal {
            Modal::None => return self.input_list(b, cx),
            Modal::Actions(_) => self.input_actions(b, cx),
            Modal::Delete { .. } => self.input_delete(b),
            Modal::Name { .. } => self.input_name(b, cx),
            Modal::Shortcuts { .. } => self.input_shortcuts(b),
            Modal::Run { .. } => return self.input_run(b, cx),
        }
        Nav::Stay
    }

    fn trigger(&mut self, t: Trigger, _cx: &mut Cx) -> Nav {
        if !matches!(self.modal, Modal::None) || self.running.is_some() {
            return Nav::Stay;
        }
        let last = self.items.len().saturating_sub(1);
        self.scroll.focus = match t {
            Trigger::L2 => self.scroll.focus.saturating_sub(files::JUMP),
            Trigger::R2 => (self.scroll.focus + files::JUMP).min(last),
        };
        self.dirty = true;
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let shown = self.dialog_shown();
        // The base under every modal, its footer only when none is open.
        self.draw_base(f, cx, matches!(self.modal, Modal::None) && !shown)?;
        let result = if shown {
            self.draw_progress(f, cx)
        } else {
            match &self.modal {
                Modal::None => Ok(()),
                Modal::Actions(scroll) => self.draw_actions(f, cx, scroll.focus),
                Modal::Delete { paths, ok } => self.draw_delete(f, cx, paths, *ok),
                Modal::Name { kb, what } => self.draw_name(f, cx, kb, what),
                Modal::Shortcuts { rows, scroll } => self.draw_shortcuts(f, cx, rows, scroll.focus),
                Modal::Run { path, scroll } => self.draw_run(f, cx, path, scroll.focus),
            }
        };
        result?;
        if shown || !matches!(self.modal, Modal::None) {
            ui::toast(f, cx)?;
        }
        self.dirty = self.running.is_some() || self.pending.is_some();
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.dialog_shown() {
            return PROGRESS_HINTS;
        }
        match self.modal {
            Modal::None => FILES_HINTS,
            Modal::Actions(_) | Modal::Shortcuts { .. } | Modal::Run { .. } => MENU_HINTS,
            Modal::Delete { .. } => DELETE_HINTS,
            Modal::Name { .. } => NAME_HINTS,
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.pending.is_some() || self.running.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        if self.pending.is_some() || self.running.is_some() {
            return Some(Instant::now() + POLL_EVERY);
        }
        // The next look at the folder's mtime (no frame is drawn for it).
        Some(self.next_look)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        // A screen above this one wrote into the folders (an archive
        // extracted): list again, the focus where it is.
        if std::mem::take(&mut cx.files_changed) && self.running.is_none() {
            self.refresh();
        }
        self.look();
        let done = self.jobs.as_ref().map(Jobs::poll).unwrap_or_default();
        for (key, listed) in done {
            if self.pending != Some(key) {
                continue;
            }
            self.pending = None;
            self.dirty = true;
            self.arrived(listed);
            if self.truncated && !self.failed {
                cx.say(cx.i18n.format(
                    "player.files.truncated",
                    &[(
                        "count",
                        &screens::scores::thousands(cx, files::MAX_ENTRIES as u32),
                    )],
                ));
            }
        }
        if let Some(run) = &self.running {
            // The dialog's figures move while it shows.
            if run.work.dialog() && run.started.elapsed() >= MODAL_AFTER {
                self.dirty = true;
            }
            if let Some(outcome) = run.job.outcome() {
                self.dirty = true;
                self.finish(cx, outcome);
            }
        }
        Nav::Stay
    }
}
