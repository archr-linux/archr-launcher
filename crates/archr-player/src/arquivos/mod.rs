//! Arquivos, the two-pane file manager (plan 2026-12-22): its screens
//! S40a-S40q on the player's shell, over the engine in [`crate::files`].
//!
//! Every screen of Arquivos shares one [`Arquivos`] (the two panes, the
//! clipboard, the saved state), handed from screen to screen in
//! [`crate::screens::Open::Arquivos`]: a modal pushed over the panes (the
//! actions, the progress) works on the same panes the user sees.
//!
//! The render thread never touches the disk: the saved state and the mount
//! table are read, a folder is listed and its subfolders sized, and the
//! panes' folders are looked at once every [`LOOK_EVERY`] (one stat each),
//! all on a [`Jobs`] worker; [`Arquivos::tick`] applies what they bring.
//!
//! Rules for every Arquivos screen (Tasks 13-20 build on them):
//! - Only the top screen is polled (`Stack::poll`). Whatever screen is on
//!   top calls [`Arquivos::tick`] from its `poll`: it advances the workers
//!   and *stores* what happened ([`Event`]s: a folder gone, a listing cut);
//!   it never consumes it. The panes (S40a) drain the events with
//!   [`Arquivos::take_events`] when they are back on top and act on them
//!   (toast, Locais). A modal that must react itself may look at
//!   [`Arquivos::events`] without taking them.
//! - Never hold a borrow of the shared state while calling into another
//!   screen's `draw` or `input` (a modal drawing S40a underneath must drop
//!   its own `borrow`/`borrow_mut` first): S40a borrows it itself and a
//!   held `borrow_mut` would panic.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style};
use crate::files::mounts::{self, Mount};
use crate::files::places::{self, State, STATE};
use crate::files::{self, Entry, Kind, Listing};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::Jobs;
use crate::screens::ui::Scroll;
use archr_ui::kit::{Align, Face};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

pub mod panes;

pub use panes::PanesScreen;

/// What the launcher hands off to (`archr-player --arquivos`).
pub const START_SCRIPT: &str = "/usr/bin/start_archfiles.sh";
/// The system apps the launcher has switched on, one id a line; an empty
/// file is "all switched off", no file is "all on".
pub const SYSTEM_APPS: &str = "/storage/.config/archr-launcher/system-apps";
/// How often the panes' folders are looked at (a file written from
/// outside, a pendrive pulled out).
pub const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The subfolders sized for their line (the first ones of the listing).
pub const COUNTED_DIRS: usize = 256;

/// Arquivos is there and switched on: its start script exists and the
/// launcher's marker is absent or lists `arquivos` on a line of its own.
/// One stat and a small read: called when the player's Files card is
/// chosen, never from a frame.
pub fn installed(cx: &Cx) -> bool {
    if !cx.at(START_SCRIPT).is_file() {
        return false;
    }
    match std::fs::read(cx.at(SYSTEM_APPS)) {
        Ok(data) => data
            .split(|b| *b == b'\n')
            .any(|line| line.trim_ascii() == b"arquivos"),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// The copied or cut items waiting for a paste, and the folder they came
/// from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
    pub from: PathBuf,
}

/// One pane: its folder, the listing shown, the focus and the marks.
#[derive(Default)]
pub struct Pane {
    pub dir: PathBuf,
    /// At most [`files::MAX_ENTRIES`] entries (`truncated` says more were
    /// there), in the saved sort.
    pub listing: Listing,
    pub scroll: Scroll,
    pub marked: HashSet<PathBuf>,
    /// The folder cannot be written into: protected, on a read-only mount
    /// or refused by the system (the path bar shows a lock).
    pub lock: bool,
    /// The last listing could not read the folder.
    pub failed: bool,
    /// Moves when the listing or its folders' sizes change: the screens'
    /// text caches are kept by it.
    pub gen: u64,
    /// Moves when the marks (or what they add up to) change.
    pub marks_gen: u64,
    /// The path bar's parts (`roms`, `snes`), set when the folder changes.
    pub parts: Vec<String>,
    /// The folder is under the ROM folders (games get the game pad icon).
    pub roms: bool,
    /// The size of what is right inside each subfolder, once sized (None for
    /// a file or a folder not sized), by the listing's index.
    dir_sizes: Vec<Option<u64>>,
    /// The listing (or sizing) in flight: its key.
    pending: Option<u64>,
    sizing: Option<u64>,
    /// Raised to stop the work in flight for this pane.
    cancel: Arc<AtomicBool>,
    /// The folder's mtime when it was listed.
    mtime: Option<SystemTime>,
    /// The path to put the focus on once the listing arrives, else this line.
    want: Option<PathBuf>,
    keep: Option<usize>,
    /// The bytes of the marked entries (folders: what was sized).
    marked_bytes: u64,
}

impl Pane {
    /// The size line `n` shows: a file's, a sized folder's.
    pub fn size_of(&self, n: usize) -> Option<u64> {
        let e = self.listing.entries.get(n)?;
        if e.kind == Kind::Dir {
            self.dir_sizes.get(n).copied().flatten()
        } else {
            Some(e.size)
        }
    }

    pub fn focused(&self) -> Option<&Entry> {
        self.listing.entries.get(self.scroll.focus)
    }

    /// A listing (or the sizing of its folders) is under way.
    pub fn loading(&self) -> bool {
        self.pending.is_some() || self.sizing.is_some()
    }

    /// What the marks add up to.
    pub fn marked_bytes(&self) -> u64 {
        self.marked_bytes
    }

    fn recount(&mut self) {
        self.marked_bytes = (0..self.listing.entries.len())
            .filter(|&n| self.marked.contains(&self.listing.entries[n].path))
            .filter_map(|n| self.size_of(n))
            .sum();
        self.marks_gen += 1;
    }
}

/// Where the console's mounts come from (`/proc/self/mountinfo`; a test's
/// fake). Called on a worker only.
pub type MountSource = Arc<dyn Fn() -> Vec<Mount> + Send + Sync>;

/// The errors that mean the folder, or the device under it, is gone: not
/// there, a pulled pendrive's I/O errors, a dropped network mount.
fn gone(errno: Option<i32>) -> bool {
    matches!(
        errno,
        Some(libc::ENOENT | libc::EIO | libc::ENOTCONN | libc::ENODEV | libc::ENXIO | libc::ESTALE)
    )
}

/// What a look at a pane's folder found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Look {
    Same,
    Changed,
    Gone,
}

/// What a worker brings back.
enum Done {
    Opened {
        state: State,
        mounts: Vec<Mount>,
        /// `--dir`'s folder (real path) when it is one.
        start: Option<PathBuf>,
    },
    Listed {
        pane: usize,
        /// The folder listed: the one asked for, or the first fallback
        /// there when it was gone.
        dir: PathBuf,
        mtime: Option<SystemTime>,
        /// The error's errno on failure.
        result: Result<Listing, Option<i32>>,
        /// The system lets this process write into the folder.
        can_write: bool,
        /// A cut listing is said (a folder opened, not one listed again).
        announce: bool,
    },
    Sized {
        pane: usize,
        dir: PathBuf,
        sizes: Vec<(usize, u64)>,
    },
    Looked {
        dirs: [PathBuf; 2],
        looks: [Look; 2],
        /// Read again when a folder was gone.
        mounts: Option<Vec<Mount>>,
    },
}

/// Something the panes' screen has to tell or do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// The folder opened holds more than [`files::MAX_ENTRIES`] entries.
    Truncated(usize),
    /// The pane's folder is gone (`removed`: with the device it was on);
    /// the pane went back to a Locais root.
    Vanished { pane: usize, removed: bool },
}

/// The state every Arquivos screen shares.
pub struct Arquivos {
    pub panes: [Pane; 2],
    /// The pane the buttons act on (0 left, 1 right).
    pub focus: usize,
    pub clip: Option<Clip>,
    /// Favorites, recents, sort, hidden files and the panes' folders
    /// (`/storage/.config/arquivos/state.toml`), once read.
    pub state: State,
    /// The console's mounts (empty on a PC fixture: `Cx::root` is set).
    pub mounts: Vec<Mount>,
    /// Opened by the launcher (`--arquivos`), not from the player: the
    /// header says "Módulos" and B at Locais leaves the app.
    pub standalone: bool,
    /// Where the mounts are read from, on a worker.
    pub mount_source: MountSource,
    /// `Cx::root`: console paths live under it.
    prefix: Option<PathBuf>,
    /// The Locais roots (real paths), set when the mounts are.
    roots: Vec<PathBuf>,
    /// What happened and the panes have not acted on yet.
    events: Vec<Event>,
    jobs: Jobs<Done>,
    seq: u64,
    /// The state and mounts being read.
    opening: Option<u64>,
    /// The look in flight.
    looking: Option<u64>,
    next_look: Instant,
}

/// [`Arquivos`] as screens hand it over (`Open` is compared and printed).
#[derive(Clone)]
pub struct Shared(pub Rc<RefCell<Arquivos>>);

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Arquivos")
    }
}

impl Arquivos {
    /// Arquivos on the saved folders (a folder no longer there opens at
    /// Jogos, else `/`). The state file and the mount table are read, and
    /// both panes listed, on workers: nothing here touches the disk.
    pub fn open(cx: &Cx, standalone: bool) -> Self {
        Self::open_at(cx, standalone, None)
    }

    /// [`Self::open`] with the focused pane on `dir` (a console path,
    /// `archr-player --arquivos --dir D`) when it is a folder; the saved
    /// one otherwise. Looked at on the same worker as the state.
    pub fn open_at(cx: &Cx, standalone: bool, dir: Option<PathBuf>) -> Self {
        let mount_source: MountSource = if cx.root.is_none() {
            Arc::new(mounts::mounts)
        } else {
            Arc::new(Vec::new)
        };
        let mut a = Arquivos {
            panes: [Pane::default(), Pane::default()],
            focus: 0,
            clip: None,
            state: State::default(),
            mounts: Vec::new(),
            standalone,
            mount_source,
            prefix: cx.root.clone(),
            roots: Vec::new(),
            events: Vec::new(),
            jobs: Jobs::new(),
            seq: 0,
            opening: None,
            looking: None,
            next_look: Instant::now() + LOOK_EVERY,
        };
        a.roots = a.compute_roots();
        let path = cx.at(STATE);
        let source = Arc::clone(&a.mount_source);
        let start = dir.map(|d| a.real(&d));
        a.seq += 1;
        let key = a.seq;
        let queued = a.jobs.spawn(key, move || Done::Opened {
            state: State::load(&path),
            mounts: source(),
            start: start.filter(|d| d.is_dir()),
        });
        a.opening = queued.then_some(key);
        a
    }

    pub fn shared(self) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(self))
    }

    // ---- paths ----

    /// The path of `console` (`/storage/roms`) on this machine.
    pub fn real(&self, console: &Path) -> PathBuf {
        match &self.prefix {
            Some(root) => root.join(console.strip_prefix("/").unwrap_or(console)),
            None => console.to_path_buf(),
        }
    }

    /// The console's path of `real` (what the engine's rules know).
    pub fn console(&self, real: &Path) -> PathBuf {
        match self.prefix.as_deref().map(|root| real.strip_prefix(root)) {
            Some(Ok(rel)) => Path::new("/").join(rel),
            _ => real.to_path_buf(),
        }
    }

    /// Where a pane goes when its folder is gone, in order: Jogos, `/`.
    fn homes(&self) -> Vec<PathBuf> {
        vec![
            self.real(Path::new("/storage/roms")),
            self.real(Path::new("/")),
        ]
    }

    fn compute_roots(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = places::shortcuts(&self.mounts)
            .into_iter()
            .map(|(_, p)| p)
            .chain(
                places::storages_with(&self.mounts, |_| (0, 0))
                    .into_iter()
                    .map(|s| s.root),
            )
            .map(|p| self.real(&p))
            .collect();
        out.push(self.real(Path::new("/")));
        out.sort();
        out.dedup();
        out
    }

    /// The Locais roots (real paths): the shortcuts, the storages and `/`.
    /// B there opens Locais instead of going up.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn is_root(&self, dir: &Path) -> bool {
        self.roots.iter().any(|r| r == dir)
    }

    /// The path bar's parts: `roms`, `snes` (the Locais root's name, then
    /// the folders under it); `/` at the system's root.
    pub fn shown_path(&self, dir: &Path) -> Vec<String> {
        let top = self.real(Path::new("/"));
        let root = self
            .roots
            .iter()
            .filter(|r| dir.starts_with(r))
            .max_by_key(|r| r.components().count())
            .unwrap_or(&top);
        let mut parts = Vec::new();
        if *root != top {
            if let Some(name) = root.file_name() {
                parts.push(name.to_string_lossy().into_owned());
            }
        }
        if let Ok(rel) = dir.strip_prefix(root) {
            parts.extend(
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned()),
            );
        }
        if parts.is_empty() {
            parts.push("/".to_owned());
        }
        parts
    }

    /// The pane's path bar and ROM flag, for its folder now.
    fn label(&mut self, pane: usize) {
        let parts = self.shown_path(&self.panes[pane].dir);
        let c = self.console(&self.panes[pane].dir);
        let p = &mut self.panes[pane];
        p.roms = c.starts_with("/storage/roms") || c.starts_with("/roms2");
        p.parts = parts;
        p.gen += 1;
    }

    // ---- what a test or a modal can look at ----

    pub fn names(&self, pane: usize) -> Vec<&str> {
        self.panes[pane]
            .listing
            .entries
            .iter()
            .map(|e| e.name.as_str())
            .collect()
    }

    /// A paste into `pane` can be chosen: something waits in the clipboard
    /// and the folder can be written into.
    pub fn can_paste(&self, pane: usize) -> bool {
        let p = &self.panes[pane];
        self.clip.is_some() && !p.lock && !p.failed
    }

    pub fn loading(&self) -> bool {
        self.opening.is_some() || self.panes.iter().any(Pane::loading)
    }

    /// What happened since the panes last acted (a modal may look).
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Takes the stored events: the panes' screen (S40a) only.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn event(&mut self, e: Event) {
        if !self.events.contains(&e) {
            self.events.push(e);
        }
    }

    // ---- listing ----

    /// Goes to `dir` in `pane`: nothing marked, the focus on `focus` when it
    /// is there. The folder becomes the pane's saved one and a recent.
    pub fn go(&mut self, pane: usize, dir: PathBuf, focus: Option<PathBuf>) {
        self.go_or(pane, dir, focus, Vec::new());
    }

    /// [`Self::go`], listing the first of `fallbacks` there when `dir` is gone.
    fn go_or(
        &mut self,
        pane: usize,
        dir: PathBuf,
        focus: Option<PathBuf>,
        fallbacks: Vec<PathBuf>,
    ) {
        self.save_pane(pane, &dir);
        let p = &mut self.panes[pane];
        p.dir = dir;
        p.marked.clear();
        p.marked_bytes = 0;
        p.marks_gen += 1;
        p.scroll = Scroll::default();
        p.listing = Listing::default();
        p.dir_sizes.clear();
        p.want = focus;
        p.keep = None;
        self.label(pane);
        self.list(pane, true, fallbacks);
    }

    fn save_pane(&mut self, pane: usize, dir: &Path) {
        let console = self.console(dir);
        self.state.visit(&console);
        if pane == 0 {
            self.state.left = console;
        } else {
            self.state.right = console;
        }
    }

    /// Lists `pane` again keeping what it shows until the new listing
    /// comes, the focus on the same entry.
    pub fn refresh(&mut self, pane: usize) {
        let p = &mut self.panes[pane];
        p.want = p.focused().map(|e| e.path.clone());
        p.keep = Some(p.scroll.focus);
        self.list(pane, false, Vec::new());
    }

    fn token(&mut self, pane: usize) -> Arc<AtomicBool> {
        let p = &mut self.panes[pane];
        p.cancel.store(true, Relaxed);
        p.cancel = Arc::new(AtomicBool::new(false));
        Arc::clone(&p.cancel)
    }

    fn list(&mut self, pane: usize, announce: bool, fallbacks: Vec<PathBuf>) {
        let token = self.token(pane);
        self.seq += 1;
        let key = self.seq;
        let dir = self.panes[pane].dir.clone();
        let (hidden, sort, descending) =
            (self.state.hidden, self.state.sort, self.state.descending);
        let queued = self.jobs.spawn(key, move || {
            let mut job = list_job(pane, dir, hidden, sort, descending, &token);
            for other in fallbacks {
                match &job {
                    Done::Listed { result: Err(e), .. } if gone(*e) => {
                        job = list_job(pane, other, hidden, sort, descending, &token);
                    }
                    _ => break,
                }
            }
            if let Done::Listed { announce: a, .. } = &mut job {
                *a = announce;
            }
            job
        });
        let p = &mut self.panes[pane];
        p.pending = queued.then_some(key);
        p.sizing = None;
        p.failed = false;
    }

    /// Sizes the first [`COUNTED_DIRS`] subfolders of `pane` on a worker.
    fn size_dirs(&mut self, pane: usize) {
        let dirs: Vec<(usize, PathBuf)> = self.panes[pane]
            .listing
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind == Kind::Dir)
            .take(COUNTED_DIRS)
            .map(|(n, e)| (n, e.path.clone()))
            .collect();
        if dirs.is_empty() {
            return;
        }
        let token = Arc::clone(&self.panes[pane].cancel);
        self.seq += 1;
        let key = self.seq;
        let dir = self.panes[pane].dir.clone();
        let hidden = self.state.hidden;
        let queued = self
            .jobs
            .spawn(key, move || size_job(pane, dir, dirs, hidden, &token));
        self.panes[pane].sizing = queued.then_some(key);
    }

    /// Advances the workers and stores what happened ([`Event`]s): called
    /// by whatever Arquivos screen is on top, from its `poll`. Never
    /// consumes the events (the panes take them).
    pub fn tick(&mut self) {
        for (key, done) in self.jobs.poll() {
            match done {
                Done::Opened {
                    state,
                    mounts,
                    mut start,
                } => {
                    if self.opening != Some(key) {
                        continue;
                    }
                    self.opening = None;
                    self.state = state;
                    self.mounts = mounts;
                    self.roots = self.compute_roots();
                    for pane in 0..2 {
                        let saved = if pane == 0 {
                            self.state.left.clone()
                        } else {
                            self.state.right.clone()
                        };
                        let saved = self.real(&saved);
                        match start.take_if(|_| pane == self.focus) {
                            Some(dir) => {
                                let mut fallbacks = vec![saved];
                                fallbacks.extend(self.homes());
                                self.go_or(pane, dir, None, fallbacks);
                            }
                            None => self.go_or(pane, saved, None, self.homes()),
                        }
                    }
                }
                Done::Listed {
                    pane,
                    dir,
                    mtime,
                    result,
                    can_write,
                    announce,
                } => {
                    if self.panes[pane].pending != Some(key) {
                        continue;
                    }
                    self.panes[pane].pending = None;
                    if dir != self.panes[pane].dir {
                        // A fallback was listed: the saved folder was gone.
                        self.save_pane(pane, &dir);
                        self.panes[pane].dir = dir;
                        self.label(pane);
                    }
                    match result {
                        Err(e) if gone(e) => self.vanished(pane, false),
                        result => {
                            self.arrived(pane, mtime, result, can_write);
                            if announce && self.panes[pane].listing.truncated {
                                self.event(Event::Truncated(pane));
                            }
                        }
                    }
                }
                Done::Sized { pane, dir, sizes } => {
                    let p = &mut self.panes[pane];
                    if p.sizing != Some(key) || p.dir != dir {
                        continue;
                    }
                    p.sizing = None;
                    for (n, bytes) in sizes {
                        if let Some(slot) = p.dir_sizes.get_mut(n) {
                            *slot = Some(bytes);
                        }
                    }
                    p.gen += 1;
                    p.recount();
                }
                Done::Looked {
                    dirs,
                    looks,
                    mounts,
                } => {
                    if self.looking != Some(key) {
                        continue;
                    }
                    self.looking = None;
                    let old = mounts.as_ref().map(|_| self.mounts.clone());
                    if let Some(m) = mounts {
                        self.mounts = m;
                        self.roots = self.compute_roots();
                    }
                    for pane in 0..2 {
                        if self.panes[pane].dir != dirs[pane] || self.panes[pane].pending.is_some()
                        {
                            continue;
                        }
                        match looks[pane] {
                            Look::Same => {}
                            Look::Changed => self.refresh(pane),
                            Look::Gone => {
                                // Removed with its device: the mount it was
                                // on is no longer in the table.
                                let console = self.console(&dirs[pane]);
                                let removed = old.as_deref().is_some_and(|old| {
                                    mounts::mount_of(&console, old).is_some_and(|m| {
                                        m.root != Path::new("/")
                                            && !self
                                                .mounts
                                                .iter()
                                                .any(|n| n.root == m.root && n.dev == m.dev)
                                    })
                                });
                                self.vanished(pane, removed);
                            }
                        }
                    }
                }
            }
        }
        self.look();
    }

    fn arrived(
        &mut self,
        pane: usize,
        mtime: Option<SystemTime>,
        result: Result<Listing, Option<i32>>,
        can_write: bool,
    ) {
        let console = self.console(&self.panes[pane].dir);
        let read_only = mounts::mount_of(&console, &self.mounts).is_some_and(|m| m.read_only);
        let p = &mut self.panes[pane];
        p.mtime = mtime;
        p.lock = !files::writable(&console) || read_only || !can_write;
        match result {
            Ok(listing) => {
                p.failed = false;
                p.listing = listing;
            }
            Err(e) => {
                log::info!("Arquivos: {}: errno {e:?}", p.dir.display());
                p.failed = true;
                p.listing = Listing::default();
            }
        }
        p.dir_sizes = vec![None; p.listing.entries.len()];
        p.gen += 1;
        let want = p.want.take();
        let keep = p.keep.take();
        p.scroll = Scroll::default();
        let entries = &p.listing.entries;
        if let Some(at) = want.and_then(|w| entries.iter().position(|e| e.path == w)) {
            p.scroll.focus = at;
        } else if let Some(at) = keep {
            p.scroll.focus = at.min(entries.len().saturating_sub(1));
        }
        let listed: HashSet<&PathBuf> = entries.iter().map(|e| &e.path).collect();
        p.marked.retain(|m| listed.contains(m));
        p.recount();
        self.size_dirs(pane);
    }

    /// The pane's folder is gone: the pane goes back to Jogos (or `/`), and
    /// the panes are told.
    fn vanished(&mut self, pane: usize, removed: bool) {
        log::info!("Arquivos: {} is gone", self.panes[pane].dir.display());
        let mut homes = self.homes();
        let first = homes.remove(0);
        self.go_or(pane, first, None, homes);
        self.event(Event::Vanished { pane, removed });
    }

    /// Once every [`LOOK_EVERY`], on a worker: each pane's folder is looked
    /// at (its mtime; gone, or no longer on the device it was on).
    fn look(&mut self) {
        let now = Instant::now();
        if now < self.next_look || self.looking.is_some() || self.opening.is_some() {
            return;
        }
        self.next_look = now + LOOK_EVERY;
        let mut what = Vec::with_capacity(2);
        for p in &self.panes {
            let console = self.console(&p.dir);
            // The device the folder must be on (a mount other than `/` whose
            // device is known).
            let dev = mounts::mount_of(&console, &self.mounts)
                .filter(|m| m.root != Path::new("/") && m.dev != 0)
                .map(|m| m.dev);
            what.push((p.dir.clone(), p.mtime, dev, p.pending.is_some()));
        }
        let source = Arc::clone(&self.mount_source);
        self.seq += 1;
        let key = self.seq;
        let queued = self.jobs.spawn(key, move || look_job(what, &source));
        self.looking = queued.then_some(key);
    }

    /// When the next look is due (the screen wakes for it).
    pub fn next_look(&self) -> Instant {
        self.next_look
    }

    // ---- marks ----

    /// X: marks the focused entry (or takes its mark off) and goes on to
    /// the next line.
    pub fn toggle_mark(&mut self, pane: usize) {
        let p = &mut self.panes[pane];
        let Some(path) = p.focused().map(|e| e.path.clone()) else {
            return;
        };
        if !p.marked.remove(&path) {
            p.marked.insert(path);
        }
        if p.scroll.focus + 1 < p.listing.entries.len() {
            p.scroll.focus += 1;
        }
        p.recount();
    }

    /// Marks every listed entry of `pane`; true when the folder holds more
    /// than the listing (only the listed ones were marked).
    pub fn select_all(&mut self, pane: usize) -> bool {
        let p = &mut self.panes[pane];
        p.marked = p.listing.entries.iter().map(|e| e.path.clone()).collect();
        p.recount();
        p.listing.truncated
    }
}

/// The worker: each pane's folder looked at; the mounts read again when one
/// is gone.
fn look_job(
    what: Vec<(PathBuf, Option<SystemTime>, Option<u64>, bool)>,
    source: &MountSource,
) -> Done {
    let mut looks = [Look::Same; 2];
    let mut dirs: [PathBuf; 2] = Default::default();
    for (n, (dir, mtime, dev, busy)) in what.into_iter().enumerate().take(2) {
        looks[n] = if busy {
            Look::Same
        } else {
            match std::fs::metadata(&dir) {
                Err(e) if gone(e.raw_os_error()) => Look::Gone,
                Err(_) => Look::Same,
                // The mount point left behind by a device pulled out.
                Ok(meta) if dev.is_some_and(|d| meta.dev() != d) => Look::Gone,
                Ok(meta) if meta.modified().ok() != mtime => Look::Changed,
                Ok(_) => Look::Same,
            }
        };
        dirs[n] = dir;
    }
    let mounts = looks.contains(&Look::Gone).then(|| source());
    Done::Looked {
        dirs,
        looks,
        mounts,
    }
}

/// The worker: the folder's entries in the saved sort.
fn list_job(
    pane: usize,
    dir: PathBuf,
    hidden: bool,
    sort: places::Sort,
    descending: bool,
    cancel: &AtomicBool,
) -> Done {
    let mtime = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
    let result = if cancel.load(Relaxed) {
        Ok(Listing::default())
    } else {
        files::list(&dir, hidden).map_err(|e| e.raw_os_error())
    };
    let result = result.map(|mut l| {
        places::sort(&mut l.entries, sort, descending);
        l
    });
    Done::Listed {
        pane,
        can_write: access_w(&dir),
        dir,
        mtime,
        result,
        announce: false,
    }
}

/// The system lets this process write into `dir`.
fn access_w(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `c` is a valid NUL-terminated path for the call's duration.
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// The worker: what is right inside each folder adds up to (at most
/// [`files::MAX_ENTRIES`] entries a folder; links are not followed).
fn size_job(
    pane: usize,
    dir: PathBuf,
    dirs: Vec<(usize, PathBuf)>,
    hidden: bool,
    cancel: &AtomicBool,
) -> Done {
    let mut sizes = Vec::with_capacity(dirs.len());
    for (n, path) in dirs {
        if cancel.load(Relaxed) {
            break;
        }
        let Ok(read) = std::fs::read_dir(&path) else {
            continue;
        };
        let bytes = read
            .filter_map(Result::ok)
            .filter(|e| hidden || !e.file_name().as_encoded_bytes().starts_with(b"."))
            .take(files::MAX_ENTRIES)
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum();
        sizes.push((n, bytes));
    }
    Done::Sized { pane, dir, sizes }
}

/// "4,0 MB", "512 KB", "18 KB", "312 B": one decimal under 10, a whole
/// number from 10 on (the mock-ups' sizes).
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
    let tenths = (v * 10.).round() / 10.;
    let number = if tenths < 10. {
        format!("{tenths:.1}").replace('.', &cx.t("details.decimal"))
    } else {
        format!("{v:.0}")
    };
    cx.i18n.format(key, &[("value", &number)])
}

/// A screen of Arquivos whose task has not built it yet (S40b-S40q): the
/// panes push its id, it says so and B leaves it. S40b's B leaves the app
/// in standalone mode (Locais is Arquivos' top level there) and goes back
/// to the panes in the player. Never in `REGISTERED`, never captured.
pub struct Unbuilt {
    id: ScreenId,
    /// The panes' state when they pushed it (none: opened alone, the
    /// player's).
    a: Option<Rc<RefCell<Arquivos>>>,
    dirty: bool,
}

impl Unbuilt {
    /// Cheap: no Arquivos of its own when none was handed over.
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let a = match cx.pending.take() {
            Some(crate::screens::Open::Arquivos(Shared(a))) => Some(a),
            other => {
                cx.pending = other;
                None
            }
        };
        Unbuilt { id, a, dirty: true }
    }

    fn standalone(&self) -> bool {
        self.a.as_ref().is_some_and(|a| a.borrow().standalone)
    }
}

const UNBUILT_HINTS: &[(Hint, &str)] = &[(Hint::B, "arquivos.hint_back")];

impl Screen for Unbuilt {
    fn id(&self) -> ScreenId {
        self.id
    }

    fn input(&mut self, b: Button, _cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::B if self.id == ScreenId::S40b && self.standalone() => Nav::Exit,
            Button::B => Nav::Pop,
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let crumb = panes::crumb_text(cx, self.standalone());
        chrome::top_bar(f, cx, Some(&crumb), &cx.t("arquivos.title"))?;
        let st = style(Face::Regular, cx.m.hint_px, cx.theme.text_secondary);
        let lh = line_h(st.size);
        let code = self.id.code();
        let w = f.measure(code, st);
        f.text(
            code,
            st,
            Rect::new(
                (cx.m.w as i32 - w as i32) / 2,
                (cx.m.h as i32 - lh as i32) / 2,
                w + 1,
                lh,
            ),
            Align::Left,
        )?;
        chrome::footer_with(f, cx, UNBUILT_HINTS, false)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        UNBUILT_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        // On top of the panes: their work goes on, its events wait for them.
        if let Some(a) = &self.a {
            a.borrow_mut().tick();
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::gone;

    #[test]
    fn a_pulled_device_errors_count_as_gone() {
        for e in [
            libc::ENOENT,
            libc::EIO,
            libc::ENOTCONN,
            libc::ENODEV,
            libc::ENXIO,
            libc::ESTALE,
        ] {
            assert!(gone(Some(e)), "{e}");
        }
        assert!(!gone(Some(libc::EACCES)));
        assert!(!gone(None));
    }
}
