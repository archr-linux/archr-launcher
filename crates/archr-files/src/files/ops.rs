//! The file operations (F124-F128): copy, move, delete, zip, extract, mkdir,
//! rename. All of it runs on a job thread (`Job`), never the render thread.
//!
//! Rules this module keeps:
//! - a protected path is refused before anything is touched (`files::protected`);
//! - a symlink is never followed: copied as a link, moved or deleted as a link;
//! - what is written goes to a temp name and is renamed at the end, so a
//!   cancel or an error leaves no half-written destination;
//! - every error is returned as an `OpError`, none is swallowed.

use super::archive::{self, Ran};
use super::mounts::{self, Caps, Fs, Mount};
use super::props::Template;
use super::trash::{self, TrashItem};
use super::{free_name, protected, valid_name_for, valid_name_in, writable};
use archr_scraper::keyed::Secret;
use std::collections::VecDeque;
use std::ffi::{CString, OsStr, OsString};
use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

pub const BLOCK: usize = 256 * 1024;
pub const PROGRESS_EVERY: Duration = Duration::from_millis(90);
/// Room that must stay free after a copy, on top of its size.
pub const SPACE_MARGIN: u64 = 16 * 1024 * 1024;
const SPEED_WINDOW: Duration = Duration::from_secs(2);
/// A paste flushes what it wrote (and drops it from the page cache) after
/// this many bytes, so a removed card loses little and RAM stays free.
pub const SYNC_EVERY: u64 = 32 * 1024 * 1024;
/// How often a job waiting for an answer looks at the cancel flag (a cancel
/// through `Control::cancel` wakes it at once; this covers the bare flag).
const ASK_POLL: Duration = Duration::from_millis(50);

/// What to do with an item whose name exists at the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Over the existing file (atomically, by rename); for two folders, the
    /// folders are merged (the UI calls it "Mesclar").
    Replace,
    /// Next to it, under a numbered name.
    KeepBoth,
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// Ask through `Control::question` / `Control::answer`.
    Ask,
    Always(Choice),
}

/// One side of a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// Bytes; a folder's is the sum of what it holds.
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub name: OsString,
    /// The existing path.
    pub dest: PathBuf,
    pub incoming: Facts,
    pub existing: Facts,
    /// Conflicts already known to follow this one in the same folder (the
    /// pasted items, or a merged folder's entries); 0 for the last one.
    pub remaining: u32,
    /// Where `Choice::KeepBoth` would put it now (`dir/stem (1).ext`),
    /// found on the job's thread: the question's screen never looks at the
    /// disk.
    pub keep: PathBuf,
}

#[derive(Debug, Clone)]
pub enum Op {
    Copy {
        from: Vec<PathBuf>,
        to: PathBuf,
    },
    Move {
        from: Vec<PathBuf>,
        to: PathBuf,
    },
    Delete(Vec<PathBuf>),
    /// `to` is the zip file; an existing name is never overwritten.
    Zip {
        from: Vec<PathBuf>,
        to: PathBuf,
    },
    /// `to` is the folder the contents go to: an existing one (the files are
    /// added, names that exist get a number) or a new one (created whole).
    Extract {
        archive: PathBuf,
        to: PathBuf,
        password: Option<Secret>,
    },
    Mkdir(PathBuf),
    Rename {
        from: PathBuf,
        name: String,
    },
    /// Arquivos' paste: `cut` moves. A name that exists is resolved by
    /// `policy` (a question per conflict when `Ask`); every file is written
    /// to a temp name, flushed and renamed into place.
    Paste {
        from: Vec<PathBuf>,
        to: PathBuf,
        cut: bool,
        policy: Policy,
    },
    /// Moves each item into the trash of its file system (by rename).
    Trash(Vec<PathBuf>),
    /// Puts trashed items back where they came from (the parent folder is
    /// recreated); a name that exists is resolved by `policy`, as in a paste.
    Restore {
        items: Vec<TrashItem>,
        policy: Policy,
    },
    /// Removes trashed items for good.
    EmptyTrash(Vec<TrashItem>),
    /// Sets the permission bits (`mode & 0o7777`); a file system that keeps
    /// none gives `Unsupported`.
    Chmod {
        path: PathBuf,
        mode: u32,
    },
    /// Sets the owner and group; `Unsupported` where the file system has none.
    Chown {
        path: PathBuf,
        uid: u32,
        gid: u32,
    },
    /// Arquivos' Aplicar (S40i) over every item, one after the other: the
    /// owner id that changed (`uid` or `gid`; the other kept as the item
    /// has it), then the item's own permission bits with `set` turned on
    /// and `clear` turned off. Each item's mode is read here, before the
    /// chown (which drops setuid/setgid), and written after it. An item
    /// that fails stops the rest: `Progress::items` says how many were done
    /// of `total_items`.
    Perms {
        paths: Vec<PathBuf>,
        set: u32,
        clear: u32,
        uid: Option<u32>,
        gid: Option<u32>,
    },
    /// Creates `dir/name` from a template; never overwrites (`O_EXCL`).
    NewFile {
        dir: PathBuf,
        name: OsString,
        template: Template,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub bytes: u64,
    pub total: u64,
    pub items: u32,
    pub total_items: u32,
    pub current: String,
    /// Bytes per second, a moving average over 2 s.
    pub speed: u64,
    pub eta: Option<Duration>,
    /// The file being written: bytes done and its size (paste only).
    pub file_bytes: u64,
    pub file_total: u64,
    /// Conflicts answered with `Skip` (paste only).
    pub skipped: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpError {
    Protected(PathBuf),
    IntoItself,
    NoSpace,
    NotFound,
    NameInvalid,
    /// Paste: `name` cannot be created on the destination's file system
    /// (FAT characters, a non-UTF-8 name on FAT, ...).
    NameInvalidFor {
        name: OsString,
    },
    /// Paste: `name` is larger than the destination's file system allows.
    TooBigForFs {
        name: OsString,
    },
    /// Paste: the card or USB drive went away (ENODEV/ENXIO/EIO, or the
    /// pasted item vanished while it was being copied).
    Removed,
    /// Chmod/Chown: the file system does not keep permissions or owners.
    Unsupported,
    /// Trash: this item's file system has none (read-only, tmpfs, protected
    /// path, or the item is already in a trash).
    NoTrash(PathBuf),
    BadArchive,
    WrongPassword,
    Io(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done {
        items: u32,
    },
    Cancelled,
    Failed(OpError),
    /// The archive is encrypted and no password was given.
    NeedsPassword,
}

/// What the operations depend on, so the tests can stand in for the world.
#[derive(Clone)]
pub struct Env {
    /// Free bytes on the file system holding the path.
    pub free: Arc<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>,
    pub seven_zip: PathBuf,
    /// The device a folder is on (a mount point is a folder whose device
    /// differs from its parent's). Tests stand in for a real mount here.
    pub dev: Arc<dyn Fn(&Path, &fs::Metadata) -> u64 + Send + Sync>,
    /// Folders treated as writable and unprotected. Empty in the app; the
    /// tests put their second file system here.
    pub trusted_roots: Vec<PathBuf>,
    /// Called after each block copied or compressed (tests cancel from it).
    pub on_block: Option<Arc<dyn Fn() + Send + Sync>>,
    /// What the file system holding a folder can store. Read once per paste,
    /// for its destination.
    pub caps_of: Arc<dyn Fn(&Path) -> Caps + Send + Sync>,
    /// The mount table the trash reads (tests give their own).
    pub mounts: Arc<dyn Fn() -> Vec<Mount> + Send + Sync>,
    /// Flushes the whole file system holding a folder (`syncfs(2)`): a paste
    /// calls it before it deletes a cut source and once at its end, the
    /// trash once per batch. Tests watch or fail it here.
    pub syncfs: SyncFs,
}

/// [`Env::syncfs`]: flushes the file system holding a folder.
pub type SyncFs = Arc<dyn Fn(&Path) -> io::Result<()> + Send + Sync>;

impl Default for Env {
    fn default() -> Self {
        Env {
            free: Arc::new(statvfs_free),
            seven_zip: PathBuf::from(archive::SEVEN_ZIP),
            dev: Arc::new(|_, m| m.dev()),
            trusted_roots: Vec::new(),
            on_block: None,
            caps_of: Arc::new(caps_from_mounts),
            mounts: Arc::new(mounts::mounts),
            syncfs: Arc::new(syncfs_at),
        }
    }
}

/// `syncfs(2)` on the file system holding `dir` (a folder, opened to get
/// a descriptor on it).
pub fn syncfs_at(dir: &Path) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let d = fs::File::open(dir)?;
    // SAFETY: a valid open descriptor for the call's duration.
    if unsafe { libc::syncfs(d.as_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The capabilities of the mount holding `p`; ext4's when none matches.
fn caps_from_mounts(p: &Path) -> Caps {
    let all = mounts::mounts();
    mounts::mount_of(p, &all)
        .map(|m| m.fs.caps())
        .unwrap_or_else(|| Fs::Ext4.caps())
}

fn statvfs_free(p: &Path) -> io::Result<u64> {
    let c = CString::new(p.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"))?;
    // SAFETY: `c` is a valid C string and `s` a zeroed statvfs the call fills.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
}

/// The handles a running operation shares with its owner.
#[derive(Clone)]
pub struct Control {
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    ask: Arc<(Mutex<Asking>, Condvar)>,
}

/// A paste's open question and the answer given to it.
#[derive(Default)]
struct Asking {
    question: Option<Question>,
    answer: Option<(Choice, bool)>,
}

impl Default for Control {
    fn default() -> Self {
        Self::new()
    }
}

impl Control {
    pub fn new() -> Self {
        Control {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Arc::default(),
            ask: Arc::default(),
        }
    }
    /// Stops the operation; a job waiting for an answer wakes at once.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        let (lock, cv) = &*self.ask;
        drop(lock.lock().unwrap_or_else(|e| e.into_inner()));
        cv.notify_all();
    }
    /// The conflict a paste is waiting on, if any.
    pub fn question(&self) -> Option<Question> {
        self.ask
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .question
            .clone()
    }
    /// Answers the open question; `all` applies `choice` to every conflict
    /// that follows in this paste. Ignored when nothing is asked.
    pub fn answer(&self, choice: Choice, all: bool) {
        let (lock, cv) = &*self.ask;
        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
        if g.question.take().is_some() {
            g.answer = Some((choice, all));
            cv.notify_all();
        }
    }
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }
    pub fn progress(&self) -> Progress {
        self.progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Bytes per second over the last `SPEED_WINDOW`.
pub struct Meter {
    samples: VecDeque<(Instant, u64)>,
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter {
    pub fn new() -> Self {
        Meter {
            samples: VecDeque::new(),
        }
    }

    /// Notes `bytes` (a running total) at `now`; returns the speed.
    pub fn record(&mut self, now: Instant, bytes: u64) -> u64 {
        self.samples.push_back((now, bytes));
        while self.samples.len() > 2 && now.duration_since(self.samples[1].0) >= SPEED_WINDOW {
            self.samples.pop_front();
        }
        let (t0, b0) = self.samples[0];
        let dt = now.duration_since(t0).as_secs_f64();
        if dt <= 0.0 {
            0
        } else {
            (bytes.saturating_sub(b0) as f64 / dt) as u64
        }
    }
}

/// Time left at `speed` (None while the speed is unknown).
pub fn eta(total: u64, bytes: u64, speed: u64) -> Option<Duration> {
    (speed > 0).then(|| Duration::from_secs_f64(total.saturating_sub(bytes) as f64 / speed as f64))
}

enum Stop {
    Cancel,
    Err(OpError),
}

impl From<OpError> for Stop {
    fn from(e: OpError) -> Self {
        Stop::Err(e)
    }
}

type R<T> = Result<T, Stop>;

fn io_err(e: &io::Error, at: Option<&Path>) -> OpError {
    match e.raw_os_error() {
        Some(libc::ENOSPC) | Some(libc::EDQUOT) => OpError::NoSpace,
        Some(libc::ENOENT) => OpError::NotFound,
        _ => match at.and_then(|p| p.file_name()) {
            Some(n) => OpError::Io(format!("{}: {e}", n.to_string_lossy())),
            None => OpError::Io(e.to_string()),
        },
    }
}

fn ok<T>(r: io::Result<T>, at: &Path) -> R<T> {
    r.map_err(|e| Stop::Err(io_err(&e, Some(at))))
}

struct Rep<'a> {
    ctl: &'a Control,
    p: Progress,
    meter: Meter,
    last: Instant,
}

impl<'a> Rep<'a> {
    fn new(ctl: &'a Control) -> Self {
        Rep {
            ctl,
            p: Progress::default(),
            meter: Meter::new(),
            last: Instant::now(),
        }
    }
    fn totals(&mut self, bytes: u64, items: u32) {
        self.p.total = bytes;
        self.p.total_items = items;
        self.tick(true);
    }
    fn current(&mut self, name: &str) {
        self.p.current = name.to_string();
    }
    fn add(&mut self, n: u64) {
        self.p.bytes += n;
        self.tick(false);
    }
    fn item(&mut self) {
        self.p.items += 1;
        self.tick(false);
    }
    /// A new file starts (paste).
    fn file(&mut self, name: &OsStr, size: u64) {
        self.p.current = name.to_string_lossy().into_owned();
        self.p.file_bytes = 0;
        self.p.file_total = size;
        // A file that takes a while is told at once: the next tick may be
        // far off (a slow card, a job held back).
        if size >= SYNC_EVERY {
            self.tick(true);
        }
    }
    fn add_file(&mut self, n: u64) {
        self.p.file_bytes += n;
        self.add(n);
    }
    fn tick(&mut self, force: bool) {
        let now = Instant::now();
        if force || now.duration_since(self.last) >= PROGRESS_EVERY {
            self.p.speed = self.meter.record(now, self.p.bytes);
            self.p.eta = eta(self.p.total, self.p.bytes, self.p.speed);
            *self.ctl.progress.lock().unwrap_or_else(|e| e.into_inner()) = self.p.clone();
            self.last = now;
        }
    }
}

struct Cx<'a> {
    env: &'a Env,
    ctl: &'a Control,
    rep: Rep<'a>,
    buf: Vec<u8>,
}

impl Cx<'_> {
    fn check(&self) -> R<()> {
        if self.ctl.cancel.load(Ordering::Relaxed) {
            Err(Stop::Cancel)
        } else {
            Ok(())
        }
    }
    fn block(&self) -> R<()> {
        if let Some(h) = &self.env.on_block {
            h();
        }
        self.check()
    }
    fn trusted(&self, p: &Path) -> bool {
        self.env.trusted_roots.iter().any(|r| p.starts_with(r))
    }
}

/// Runs an operation to its end on the calling thread.
pub fn run(op: &Op, env: &Env, ctl: &Control) -> Outcome {
    let mut cx = Cx {
        env,
        ctl,
        rep: Rep::new(ctl),
        buf: Vec::new(),
    };
    let r = match op {
        Op::Copy { from, to } => copy_or_move(&mut cx, from, to, false),
        Op::Move { from, to } => copy_or_move(&mut cx, from, to, true),
        Op::Delete(paths) => delete(&mut cx, paths),
        Op::Zip { from, to } => zip(&mut cx, from, to),
        Op::Extract {
            archive,
            to,
            password,
        } => extract(&mut cx, archive, to, password.as_ref()),
        Op::Mkdir(p) => mkdir(&mut cx, p),
        Op::Rename { from, name } => rename(&mut cx, from, name),
        Op::Paste {
            from,
            to,
            cut,
            policy,
        } => paste(&mut cx, from, to, *cut, *policy),
        Op::Trash(paths) => trash_op(&mut cx, paths),
        Op::Restore { items, policy } => restore(&mut cx, items, *policy),
        Op::EmptyTrash(items) => empty_trash(&mut cx, items),
        Op::Chmod { path, mode } => chmod(&mut cx, path, *mode),
        Op::Chown { path, uid, gid } => chown(&mut cx, path, *uid, *gid),
        Op::Perms {
            paths,
            set,
            clear,
            uid,
            gid,
        } => perms(&mut cx, paths, (*set, *clear), (*uid, *gid)),
        Op::NewFile {
            dir,
            name,
            template,
        } => new_file(&mut cx, dir, name, *template),
    };
    cx.rep.tick(true);
    match r {
        Ok(()) => Outcome::Done {
            items: cx.rep.p.items,
        },
        Err(Stop::Cancel) => Outcome::Cancelled,
        Err(Stop::Err(OpError::WrongPassword))
            if matches!(op, Op::Extract { password: None, .. }) =>
        {
            Outcome::NeedsPassword
        }
        Err(Stop::Err(e)) => Outcome::Failed(e),
    }
}

/// An operation on its own thread.
pub struct Job {
    ctl: Control,
    outcome: Arc<Mutex<Option<Outcome>>>,
    _thread: Option<JoinHandle<()>>,
}

impl Job {
    pub fn start(op: Op) -> Job {
        Self::start_with(op, Env::default())
    }

    pub fn start_with(op: Op, env: Env) -> Job {
        let ctl = Control::new();
        let outcome: Arc<Mutex<Option<Outcome>>> = Arc::default();
        let (c, o) = (ctl.clone(), outcome.clone());
        let spawned = std::thread::Builder::new()
            .name("files-op".into())
            .spawn(move || {
                let r =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&op, &env, &c)));
                let r = r.unwrap_or_else(|_| Outcome::Failed(OpError::Io("internal error".into())));
                *o.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
            });
        let thread = match spawned {
            Ok(t) => Some(t),
            Err(e) => {
                *outcome.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(Outcome::Failed(OpError::Io(format!("thread: {e}"))));
                None
            }
        };
        Job {
            ctl,
            outcome,
            _thread: thread,
        }
    }

    pub fn progress(&self) -> Progress {
        self.ctl.progress()
    }

    pub fn cancel(&self) {
        self.ctl.cancel();
    }

    pub fn question(&self) -> Option<Question> {
        self.ctl.question()
    }

    pub fn answer(&self, choice: Choice, all: bool) {
        self.ctl.answer(choice, all);
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for Job {
    /// A job dropped while running is cancelled and waited for: its thread
    /// has removed what it half wrote when this returns (the screen leaving
    /// or the app exiting never leaves a half-written destination behind).
    fn drop(&mut self) {
        if self.outcome().is_none() {
            self.ctl.cancel();
        }
        if let Some(t) = self._thread.take() {
            let _ = t.join();
        }
    }
}

// ---------------------------------------------------------------- paths

fn plain_absolute(p: &Path) -> Result<(), OpError> {
    if !p.is_absolute() || p.components().any(|c| c == Component::ParentDir) {
        return Err(OpError::NameInvalid);
    }
    Ok(())
}

/// The path an operation acts on: the folder holding it resolved on disk
/// (so a symlinked folder cannot lead into a protected one), the last
/// component kept as is (a symlink there is the item, never followed).
/// `change` = the operation modifies it: it must be writable and not protected.
fn resolve(cx: &Cx, p: &Path, change: bool) -> Result<PathBuf, OpError> {
    plain_absolute(p)?;
    let trusted = cx.trusted(p);
    if change && !trusted && protected(p) {
        return Err(OpError::Protected(p.to_path_buf()));
    }
    let (Some(parent), Some(name)) = (p.parent(), p.file_name()) else {
        return Err(OpError::Protected(p.to_path_buf()));
    };
    let parent = fs::canonicalize(parent).map_err(|e| io_err(&e, None))?;
    let res = parent.join(name);
    if change && !cx.trusted(&res) && (protected(&res) || !writable(&res)) {
        return Err(OpError::Protected(res));
    }
    Ok(res)
}

/// A folder to write into: it exists, resolved, and is writable.
fn target_dir(cx: &Cx, p: &Path) -> Result<PathBuf, OpError> {
    plain_absolute(p)?;
    let real = fs::canonicalize(p).map_err(|e| io_err(&e, None))?;
    if !real.is_dir() {
        return Err(OpError::NotFound);
    }
    if !cx.trusted(&real) && !writable(&real) {
        return Err(OpError::Protected(real));
    }
    Ok(real)
}

fn name_of(p: &Path) -> Result<String, OpError> {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or(OpError::NameInvalid)
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// (bytes, nodes) of a tree, links counted as nodes and not followed.
fn scan(path: &Path, cancel: &AtomicBool, stack: &mut Vec<(u64, u64)>) -> R<(u64, u32)> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancel);
    }
    let m = ok(fs::symlink_metadata(path), path)?;
    if !m.is_dir() {
        return Ok((if m.is_file() { m.len() } else { 0 }, 1));
    }
    let id = (m.dev(), m.ino());
    if stack.contains(&id) {
        return Err(Stop::Err(OpError::Io(format!(
            "directory loop at {}",
            path.display()
        ))));
    }
    stack.push(id);
    let (mut bytes, mut nodes) = (0u64, 1u32);
    for e in ok(fs::read_dir(path), path)? {
        let e = ok(e, path)?;
        let (b, n) = scan(&e.path(), cancel, stack)?;
        bytes += b;
        nodes = nodes.saturating_add(n);
    }
    stack.pop();
    Ok((bytes, nodes))
}

fn need_space(cx: &Cx, dir: &Path, bytes: u64) -> R<()> {
    let free = ok((cx.env.free)(dir), dir)?;
    if free < bytes.saturating_add(SPACE_MARGIN) {
        return Err(Stop::Err(OpError::NoSpace));
    }
    Ok(())
}

fn tmp_name() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    format!(
        ".ap_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

// ----------------------------------------------------------- delete tree

/// Removes `path` and what is inside it. Links are removed, not entered; a
/// folder on another file system (a mount point) is not entered either.
fn rm(mut cx: Option<&mut Cx>, path: &Path, root_dev: u64) -> R<()> {
    if let Some(c) = cx.as_deref_mut() {
        c.check()?;
        c.rep.current(
            &path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
    }
    let m = ok(fs::symlink_metadata(path), path)?;
    if m.is_dir() {
        if m.dev() != root_dev {
            return Err(Stop::Err(OpError::Io(format!(
                "{}: another file system is mounted here",
                path.display()
            ))));
        }
        if m.mode() & 0o700 != 0o700 {
            // Own folder with the owner's rights cut: needed to empty it.
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(m.mode() | 0o700));
        }
        for e in ok(fs::read_dir(path), path)? {
            let e = ok(e, path)?;
            rm(cx.as_deref_mut(), &e.path(), root_dev)?;
        }
        ok(fs::remove_dir(path), path)?;
    } else {
        ok(fs::remove_file(path), path)?;
    }
    if let Some(c) = cx {
        c.rep.item();
    }
    Ok(())
}

/// Best-effort removal of what an interrupted operation made.
fn cleanup(path: &Path) {
    if let Ok(m) = fs::symlink_metadata(path) {
        if let Err(Stop::Err(e)) = rm(None, path, m.dev()) {
            log::warn!("cleanup of {} failed: {e:?}", path.display());
        }
    }
}

/// A folder whose device differs from its parent's is a mount point.
fn is_mount(cx: &Cx, p: &Path) -> bool {
    let (Ok(m), Some(parent)) = (fs::symlink_metadata(p), p.parent()) else {
        return false;
    };
    let Ok(pm) = fs::symlink_metadata(parent) else {
        return false;
    };
    m.is_dir() && (cx.env.dev)(p, &m) != (cx.env.dev)(parent, &pm)
}

/// Refuses a tree that holds a mount point below its top (nothing may be
/// removed or moved across file systems), before anything is touched.
fn no_mounts_inside(cx: &Cx, root: &Path, top: bool) -> R<()> {
    if cx.ctl.cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancel);
    }
    let m = ok(fs::symlink_metadata(root), root)?;
    if !m.is_dir() {
        return Ok(());
    }
    if !top
        && (cx.env.dev)(root, &m)
            != (cx.env.dev)(
                root.parent().unwrap_or(root),
                &ok(fs::symlink_metadata(root.parent().unwrap_or(root)), root)?,
            )
    {
        return Err(OpError::Io(format!(
            "{}: another file system is mounted here",
            root.display()
        ))
        .into());
    }
    for e in ok(fs::read_dir(root), root)? {
        let e = ok(e, root)?;
        no_mounts_inside(cx, &e.path(), false)?;
    }
    Ok(())
}

fn refuse_mounts(cx: &Cx, p: &Path) -> R<()> {
    if is_mount(cx, p) {
        return Err(OpError::Protected(p.to_path_buf()).into());
    }
    no_mounts_inside(cx, p, true)
}

fn delete(cx: &mut Cx, paths: &[PathBuf]) -> R<()> {
    // Everything is checked before the first thing is removed.
    let mut real = Vec::new();
    for p in paths {
        let r = resolve(cx, p, true)?;
        if !exists(&r) {
            return Err(OpError::NotFound.into());
        }
        refuse_mounts(cx, &r)?;
        real.push(r);
    }
    let mut nodes = 0u32;
    for r in &real {
        nodes = nodes.saturating_add(scan(r, &cx.ctl.cancel, &mut Vec::new())?.1);
    }
    cx.rep.totals(0, nodes);
    for r in &real {
        let dev = ok(fs::symlink_metadata(r), r)?.dev();
        rm(Some(cx), r, dev)?;
    }
    Ok(())
}

// ------------------------------------------------------- copy and move

fn mtime_of(m: &fs::Metadata) -> io::Result<SystemTime> {
    m.modified()
}

fn set_mtime(path: &Path, t: SystemTime) -> R<()> {
    let f = ok(fs::File::open(path), path)?;
    ok(f.set_modified(t), path)
}

fn copy_node(
    cx: &mut Cx,
    src: &Path,
    dst: &Path,
    stack: &mut Vec<(u64, u64)>,
    sync: bool,
) -> R<()> {
    cx.check()?;
    let m = ok(fs::symlink_metadata(src), src)?;
    let ft = m.file_type();
    if ft.is_symlink() {
        let target = ok(fs::read_link(src), src)?;
        ok(symlink(&target, dst), dst)?;
    } else if ft.is_dir() {
        let id = (m.dev(), m.ino());
        if stack.contains(&id) {
            return Err(OpError::Io(format!("directory loop at {}", src.display())).into());
        }
        stack.push(id);
        ok(fs::create_dir(dst), dst)?;
        for e in ok(fs::read_dir(src), src)? {
            let e = ok(e, src)?;
            copy_node(cx, &e.path(), &dst.join(e.file_name()), stack, sync)?;
        }
        stack.pop();
        let _ = fs::set_permissions(dst, fs::Permissions::from_mode(m.mode() & 0o7777));
        set_mtime(dst, ok(mtime_of(&m), src)?)?;
    } else if ft.is_file() {
        copy_file(cx, src, dst, &m, sync)?;
    } else {
        return Err(OpError::Io(format!(
            "{}: not a regular file",
            src.file_name().unwrap_or_default().to_string_lossy()
        ))
        .into());
    }
    cx.rep.item();
    Ok(())
}

fn copy_file(cx: &mut Cx, src: &Path, dst: &Path, m: &fs::Metadata, sync: bool) -> R<()> {
    let mut input = ok(fs::File::open(src), src)?;
    let mut output = ok(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode_600()
            .open(dst),
        dst,
    )?;
    let mut buf = std::mem::take(&mut cx.buf);
    buf.resize(BLOCK, 0);
    let r = (|| -> R<()> {
        loop {
            let n = ok(input.read(&mut buf), src)?;
            if n == 0 {
                break;
            }
            ok(output.write_all(&buf[..n]), dst)?;
            cx.rep.add(n as u64);
            cx.block()?;
        }
        if sync {
            ok(output.sync_all(), dst)?;
        }
        // FAT keeps no permissions: only the time must stick.
        let _ = output.set_permissions(fs::Permissions::from_mode(m.mode() & 0o7777));
        ok(output.set_modified(ok(mtime_of(m), src)?), dst)
    })();
    cx.buf = buf;
    r
}

trait Mode600 {
    fn mode_600(&mut self) -> &mut Self;
}

impl Mode600 for fs::OpenOptions {
    fn mode_600(&mut self) -> &mut Self {
        std::os::unix::fs::OpenOptionsExt::mode(self, 0o600)
    }
}

/// Copies `src` into `dest_dir` under a free name, through a temp name.
fn copy_item(cx: &mut Cx, src: &Path, dest_dir: &Path, sync: bool) -> R<PathBuf> {
    let name = name_of(src)?;
    cx.rep.current(&name);
    let tmp = dest_dir.join(tmp_name());
    match copy_node(cx, src, &tmp, &mut Vec::new(), sync) {
        Ok(()) => {
            let fin = free_name(dest_dir, &name);
            if let Err(e) = fs::rename(&tmp, &fin) {
                cleanup(&tmp);
                return Err(Stop::Err(io_err(&e, Some(&fin))));
            }
            Ok(fin)
        }
        Err(e) => {
            cleanup(&tmp);
            Err(e)
        }
    }
}

fn copy_or_move(cx: &mut Cx, from: &[PathBuf], to: &Path, mv: bool) -> R<()> {
    if from.is_empty() {
        return Ok(());
    }
    let mut srcs = Vec::new();
    for p in from {
        let r = resolve(cx, p, mv)?;
        if !exists(&r) {
            return Err(OpError::NotFound.into());
        }
        if mv {
            refuse_mounts(cx, &r)?;
        }
        srcs.push(r);
    }
    let dest = target_dir(cx, to)?;
    for s in &srcs {
        let name = name_of(s)?;
        if !valid_name_in(&dest, &name) {
            return Err(OpError::NameInvalid.into());
        }
        // A folder cannot go into itself or below itself (links are items).
        if fs::symlink_metadata(s).is_ok_and(|m| m.is_dir()) && (dest == *s || dest.starts_with(s))
        {
            return Err(OpError::IntoItself.into());
        }
    }
    let dest_dev = ok(fs::metadata(&dest), &dest)?.dev();
    let cancel = cx.ctl.cancel.clone();
    let mut bytes = 0u64;
    let mut nodes = 0u32;
    let mut renames = Vec::new();
    let mut copies = Vec::new();
    let mut skipped = 0u32;
    for s in &srcs {
        if mv && s.parent() == Some(dest.as_path()) {
            skipped += 1; // already there
            continue;
        }
        let same_fs = ok(fs::symlink_metadata(s), s)?.dev() == dest_dev;
        if mv && same_fs {
            renames.push(s.clone());
        } else {
            let (b, n) = scan(s, &cancel, &mut Vec::new())?;
            bytes += b;
            nodes = nodes.saturating_add(n);
            copies.push(s.clone());
        }
    }
    cx.rep.totals(
        bytes,
        nodes
            .saturating_add(renames.len() as u32)
            .saturating_add(skipped),
    );
    cx.rep.p.items = skipped;
    if !copies.is_empty() {
        need_space(cx, &dest, bytes)?;
    }
    cx.check()?;

    // Copies first (a cancel or an error here has changed nothing for a move).
    let mut made: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut result = Ok(());
    for s in &copies {
        match copy_item(cx, s, &dest, mv) {
            Ok(fin) => made.push((s.clone(), fin)),
            Err(e) => {
                result = Err(e);
                break;
            }
        }
    }
    if mv && result.is_ok() {
        for s in &renames {
            let fin = free_name(&dest, &name_of(s)?);
            match fs::rename(s, &fin) {
                Ok(()) => cx.rep.item(),
                Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                    let r = scan(s, &cancel, &mut Vec::new())
                        .and_then(|(b, _)| need_space(cx, &dest, b))
                        .and_then(|()| copy_item(cx, s, &dest, true));
                    match r {
                        Ok(f) => made.push((s.clone(), f)),
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                }
                Err(e) => {
                    result = Err(Stop::Err(io_err(&e, Some(s))));
                    break;
                }
            }
        }
    }
    if result.is_ok() && mv {
        // Point of no return: the copies are checked against the sources
        // before any source is deleted.
        result = cx.check().and_then(|()| verify(&made, &cancel));
    }
    if let Err(e) = result {
        if mv {
            for (_, fin) in &made {
                cleanup(fin);
            }
        }
        return Err(e);
    }
    if mv {
        for (s, _) in &made {
            let dev = ok(fs::symlink_metadata(s), s)?.dev();
            rm(None, s, dev)?;
        }
    }
    Ok(())
}

fn verify(made: &[(PathBuf, PathBuf)], cancel: &AtomicBool) -> R<()> {
    for (s, d) in made {
        if scan(s, cancel, &mut Vec::new())? != scan(d, cancel, &mut Vec::new())? {
            return Err(OpError::Io(format!(
                "{}: the copy does not match the original",
                s.file_name().unwrap_or_default().to_string_lossy()
            ))
            .into());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- paste

/// The state one paste carries from item to item.
struct Paste {
    cut: bool,
    policy: Policy,
    /// The destination's file system, read once.
    caps: Caps,
    /// The destination folder (for the /storage/roms name rule).
    dest: PathBuf,
}

/// How an item went.
#[derive(PartialEq, Eq)]
enum Put {
    Done,
    /// A merged folder in which something was skipped.
    Partial,
    Skipped,
}

static ARQ_N: AtomicU32 = AtomicU32::new(0);

/// `.arq_<pid>_<n>`: where a paste writes a copy before the rename into
/// place. The original is still where it was while it exists, so one left
/// by a crash can go ([`sweep_stale_temp`]).
fn arq_tmp() -> OsString {
    format!(
        ".arq_{}_{}",
        std::process::id(),
        ARQ_N.fetch_add(1, Ordering::Relaxed)
    )
    .into()
}

/// `.arq_m<pid>_<n>`: where a moved item is parked for a moment (a rename
/// over another kind, a change of case). After a crash it may be the only
/// copy: never swept.
fn arq_park() -> OsString {
    format!(
        ".arq_m{}_{}",
        std::process::id(),
        ARQ_N.fetch_add(1, Ordering::Relaxed)
    )
    .into()
}

/// How old a paste's temp must be before a listing sweeps it.
pub const STALE_TEMP_AGE: Duration = Duration::from_secs(10 * 60);

/// `path` is a paste's copy temp (`.arq_<pid>_<n>`) whose process is gone
/// and which was last changed more than [`STALE_TEMP_AGE`] ago (a crash, a
/// card pulled mid-paste): it is removed (a folder as `rm` does, never
/// entering another file system). True when it went. On a worker only.
pub fn sweep_stale_temp(path: &Path) -> bool {
    let Some(rest) = path
        .file_name()
        .and_then(|n| n.as_bytes().strip_prefix(b".arq_"))
    else {
        return false;
    };
    let mut parts = rest.split(|&c| c == b'_');
    let (Some(pid), Some(n), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let digits = |b: &[u8]| !b.is_empty() && b.iter().all(u8::is_ascii_digit);
    if !digits(pid) || !digits(n) {
        return false;
    }
    let Some(pid) = std::str::from_utf8(pid)
        .ok()
        .and_then(|p| p.parse::<libc::pid_t>().ok())
        .filter(|&p| p > 0)
    else {
        return false;
    };
    if pid as u32 == std::process::id() {
        return false;
    }
    // SAFETY: signal 0 only asks whether the process exists.
    let gone = unsafe { libc::kill(pid, 0) } == -1
        && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
    if !gone {
        return false;
    }
    let Ok(m) = fs::symlink_metadata(path) else {
        return false;
    };
    let old = m
        .modified()
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age > STALE_TEMP_AGE);
    if !old {
        return false;
    }
    match rm(None, path, m.dev()) {
        Ok(()) => {
            log::info!("Arquivos: removed a stale paste temp {}", path.display());
            true
        }
        Err(e) => {
            if let Stop::Err(e) = e {
                log::warn!("Arquivos: stale temp {}: {e:?}", path.display());
            }
            false
        }
    }
}

/// Where one pasted item comes from and goes to, to tell a removed card or
/// drive from an ordinary error.
struct Site<'a> {
    /// The pasted item (top level).
    top: &'a Path,
    /// The destination folder and its device when the paste started.
    dest: &'a Path,
    dest_dev: u64,
    dev: &'a (dyn Fn(&Path, &fs::Metadata) -> u64 + Send + Sync),
}

impl Site<'_> {
    fn src_gone(&self) -> bool {
        !exists(self.top)
    }
    /// The destination folder is missing, or another file system (or the
    /// root fs under an emptied mount point) is there now.
    fn dest_gone(&self) -> bool {
        match fs::metadata(self.dest) {
            Ok(m) => (self.dev)(self.dest, &m) != self.dest_dev,
            Err(_) => true,
        }
    }
    fn gone(&self) -> bool {
        self.src_gone() || self.dest_gone()
    }
}

/// An error met while pasting: ENODEV/ENXIO read as `Removed`; EIO and
/// ENOENT only when the source or the destination is really gone (see
/// `Site`), otherwise they stay what they are.
fn paste_err(e: &io::Error, at: &Path, site: &Site) -> OpError {
    match e.raw_os_error() {
        Some(libc::ENODEV) | Some(libc::ENXIO) => OpError::Removed,
        Some(libc::EIO) | Some(libc::ENOENT) if site.gone() => OpError::Removed,
        _ => io_err(e, Some(at)),
    }
}

fn pok<T>(r: io::Result<T>, at: &Path, top: &Site) -> R<T> {
    r.map_err(|e| Stop::Err(paste_err(&e, at, top)))
}

/// `free_name` on raw bytes: a name that is not UTF-8 keeps its bytes and
/// gets the number before its extension too.
pub(super) fn free_name_os(dir: &Path, name: &OsStr) -> PathBuf {
    if let Some(s) = name.to_str() {
        return free_name(dir, s);
    }
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let b = name.as_bytes();
    let lower = b.to_ascii_lowercase();
    let cut = lower
        .windows(5)
        .rposition(|w| w == b".tar.")
        .filter(|&i| i > 0)
        .or_else(|| {
            b.iter()
                .rposition(|&c| c == b'.')
                .filter(|&i| i > 0 && i + 1 < b.len())
        })
        .unwrap_or(b.len());
    let (stem, ext) = b.split_at(cut);
    (1u32..)
        .map(|n| {
            let mut v = stem.to_vec();
            v.extend_from_slice(format!(" ({n})").as_bytes());
            v.extend_from_slice(ext);
            dir.join(OsStr::from_bytes(&v))
        })
        .find(|p| !exists(p))
        .unwrap_or(first)
}

fn facts(p: &Path, m: &fs::Metadata, cancel: &AtomicBool) -> Facts {
    let dir = m.is_dir();
    let size = if dir {
        scan(p, cancel, &mut Vec::new()).map_or(0, |(b, _)| b)
    } else {
        m.len()
    };
    Facts {
        size,
        modified: m.modified().ok(),
        dir,
    }
}

/// Drops `[at, at + len)` (0 = to the end) of `f` from the page cache.
fn fadvise_dontneed(f: &fs::File, at: u64, len: u64) {
    use std::os::fd::AsRawFd;
    // SAFETY: a valid open descriptor; the call only drops cached pages.
    unsafe {
        libc::posix_fadvise(
            f.as_raw_fd(),
            at as libc::off_t,
            len as libc::off_t,
            libc::POSIX_FADV_DONTNEED,
        )
    };
}

/// `sync_file_range(2)` over `[at, at + len)` of `f`.
fn sync_range(f: &fs::File, at: u64, len: u64, flags: libc::c_uint) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: a valid open descriptor and a plain range.
    let r = unsafe { libc::sync_file_range(f.as_raw_fd(), at as i64, len as i64, flags) };
    if r == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The whole file system holding `dir` flushed (`Env::syncfs`): every
/// file, folder and folder entry written to it so far is on the disk (vfat
/// keeps nested folders' entries in memory until then).
fn flush_fs(cx: &Cx, dir: &Path, top: &Site) -> R<()> {
    pok((cx.env.syncfs)(dir), dir, top)
}

/// Before anything is written: every name valid for the destination, every
/// file within its size cap, no link where links cannot be stored. Returns
/// the bytes to copy.
fn survey(st: &Paste, cx: &Cx, path: &Path, stack: &mut Vec<(u64, u64)>) -> R<u64> {
    let m = ok(fs::symlink_metadata(path), path)?;
    let root_dev = (cx.env.dev)(path, &m);
    survey_in(st, cx, path, &m, root_dev, stack)
}

/// What `copy_tree` leaves out of a pasted folder: a trash folder, and a
/// folder on another device than the pasted item (a mount inside it).
fn skipped_inside(cx: &Cx, name: &OsStr, p: &Path, m: &fs::Metadata, root_dev: u64) -> bool {
    name == trash::DIR || (m.is_dir() && (cx.env.dev)(p, m) != root_dev)
}

fn survey_in(
    st: &Paste,
    cx: &Cx,
    path: &Path,
    m: &fs::Metadata,
    root_dev: u64,
    stack: &mut Vec<(u64, u64)>,
) -> R<u64> {
    if cx.ctl.cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancel);
    }
    let name = path.file_name().ok_or(OpError::NameInvalid)?;
    if !valid_name_for(name, &st.caps) || !valid_name_in(&st.dest, &name.to_string_lossy()) {
        return Err(OpError::NameInvalidFor {
            name: name.to_os_string(),
        }
        .into());
    }
    let ft = m.file_type();
    if ft.is_symlink() {
        if !st.caps.symlinks {
            return Err(OpError::Io(format!(
                "{}: links cannot be stored here",
                name.to_string_lossy()
            ))
            .into());
        }
        return Ok(0);
    }
    if ft.is_file() {
        if st.caps.max_file.is_some_and(|max| m.len() > max) {
            return Err(OpError::TooBigForFs {
                name: name.to_os_string(),
            }
            .into());
        }
        return Ok(m.len());
    }
    if !ft.is_dir() {
        return Err(OpError::Io(format!("{}: not a regular file", name.to_string_lossy())).into());
    }
    let id = (m.dev(), m.ino());
    if stack.contains(&id) {
        return Err(OpError::Io(format!("directory loop at {}", path.display())).into());
    }
    stack.push(id);
    let mut bytes = 0u64;
    for e in ok(fs::read_dir(path), path)? {
        let e = ok(e, path)?;
        let p = e.path();
        let cm = ok(fs::symlink_metadata(&p), &p)?;
        if skipped_inside(cx, &e.file_name(), &p, &cm, root_dev) {
            continue;
        }
        bytes = bytes.saturating_add(survey_in(st, cx, &p, &cm, root_dev, stack)?);
    }
    stack.pop();
    Ok(bytes)
}

fn paste(cx: &mut Cx, from: &[PathBuf], to: &Path, cut: bool, policy: Policy) -> R<()> {
    if from.is_empty() {
        return Ok(());
    }
    let mut srcs = Vec::new();
    for p in from {
        let r = resolve(cx, p, cut)?;
        if !exists(&r) {
            return Err(OpError::NotFound.into());
        }
        if cut {
            refuse_mounts(cx, &r)?;
        }
        srcs.push(r);
    }
    let dest = target_dir(cx, to)?;
    for s in &srcs {
        if fs::symlink_metadata(s).is_ok_and(|m| m.is_dir()) && (dest == *s || dest.starts_with(s))
        {
            return Err(OpError::IntoItself.into());
        }
    }
    let st = Paste {
        cut,
        policy,
        caps: (cx.env.caps_of)(&dest),
        dest: dest.clone(),
    };
    let dm = ok(fs::metadata(&dest), &dest)?;
    let dest_dev = (cx.env.dev)(&dest, &dm);
    // Preflight: nothing is written until every item passed.
    let mut plan = Vec::new();
    let mut bytes = 0u64;
    for s in &srcs {
        let m = ok(fs::symlink_metadata(s), s)?;
        let rename = cut && (cx.env.dev)(s, &m) == dest_dev;
        if rename {
            // Same file system: only the name is new there.
            let name = s.file_name().ok_or(OpError::NameInvalid)?;
            if !valid_name_for(name, &st.caps) || !valid_name_in(&dest, &name.to_string_lossy()) {
                return Err(OpError::NameInvalidFor {
                    name: name.to_os_string(),
                }
                .into());
            }
        } else {
            bytes = bytes.saturating_add(survey(&st, cx, s, &mut Vec::new())?);
        }
        plan.push((s, rename));
    }
    if plan.iter().any(|(_, rename)| !rename) {
        need_space(cx, &dest, bytes)?;
    }
    cx.rep.totals(bytes, plan.len() as u32);
    cx.check()?;
    let mut st = st;
    let conflicts: Vec<bool> = plan
        .iter()
        .map(|(s, _)| s.file_name().is_some_and(|n| exists(&dest.join(n))))
        .collect();
    for (i, (s, rename)) in plan.iter().enumerate() {
        let name = s.file_name().ok_or(OpError::NameInvalid)?;
        cx.rep.current(&name.to_string_lossy());
        let remaining = conflicts[i + 1..].iter().filter(|c| **c).count() as u32;
        let site = Site {
            top: s,
            dest: &dest,
            dest_dev,
            dev: &*cx.env.dev,
        };
        // A card pulled between items: nothing more is written.
        if site.dest_gone() {
            return Err(OpError::Removed.into());
        }
        if put(cx, &mut st, s, &dest, name, *rename, remaining, &site)? != Put::Skipped {
            cx.rep.item();
        }
    }
    // "Done" means safe to unplug: what was written (and, for a cut, what
    // was deleted on another file system) is on the disk.
    let site = Site {
        top: &dest,
        dest: &dest,
        dest_dev,
        dev: &*cx.env.dev,
    };
    flush_fs(cx, &dest, &site)?;
    if cut {
        let mut flushed = vec![dest_dev];
        for (s, rename) in &plan {
            let Some(dir) = s.parent().filter(|_| !rename) else {
                continue;
            };
            let Ok(m) = fs::metadata(dir) else { continue };
            let dev = (cx.env.dev)(dir, &m);
            if !flushed.contains(&dev) {
                flushed.push(dev);
                flush_fs(cx, dir, &site)?;
            }
        }
    }
    Ok(())
}

/// The policy's choice, or the user's: the job waits on the condvar until
/// `Control::answer` or a cancel.
fn decide(cx: &mut Cx, st: &mut Paste, q: Question) -> R<Choice> {
    if let Policy::Always(c) = st.policy {
        return Ok(c);
    }
    cx.rep.tick(true);
    let (lock, cv) = &*cx.ctl.ask;
    let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
    g.answer = None;
    g.question = Some(q);
    cv.notify_all();
    loop {
        if cx.ctl.cancel.load(Ordering::SeqCst) {
            g.question = None;
            return Err(Stop::Cancel);
        }
        if let Some((c, all)) = g.answer.take() {
            g.question = None;
            if all {
                st.policy = Policy::Always(c);
            }
            return Ok(c);
        }
        g = cv
            .wait_timeout(g, ASK_POLL)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}

/// Puts `src` into `dir` as `name`: renamed (`rename`, same file system and
/// cut) or copied; a cut copy deletes its source once the copy is flushed.
#[allow(clippy::too_many_arguments)]
fn put(
    cx: &mut Cx,
    st: &mut Paste,
    src: &Path,
    dir: &Path,
    name: &OsStr,
    rename: bool,
    remaining: u32,
    top: &Site,
) -> R<Put> {
    cx.check()?;
    let sm = pok(fs::symlink_metadata(src), src, top)?;
    let target = dir.join(name);
    let mut fin = target.clone();
    let mut replaces: Option<fs::Metadata> = None;
    if let Ok(tm) = fs::symlink_metadata(&target) {
        if tm.dev() == sm.dev() && tm.ino() == sm.ino() {
            // The item itself: a cut leaves it, a copy goes beside it.
            if st.cut {
                return Ok(Put::Done);
            }
            fin = free_name_os(dir, name);
        } else {
            let incoming = facts(src, &sm, &cx.ctl.cancel);
            let q = Question {
                name: name.to_os_string(),
                dest: target.clone(),
                incoming: incoming.clone(),
                existing: facts(&target, &tm, &cx.ctl.cancel),
                remaining,
                keep: match st.policy {
                    Policy::Ask => free_name_os(dir, name),
                    Policy::Always(_) => PathBuf::new(),
                },
            };
            match decide(cx, st, q)? {
                Choice::Skip => {
                    cx.rep.p.skipped += 1;
                    if !rename {
                        cx.rep.p.total = cx.rep.p.total.saturating_sub(incoming.size);
                    }
                    cx.rep.tick(false);
                    return Ok(Put::Skipped);
                }
                Choice::KeepBoth => fin = free_name_os(dir, name),
                Choice::Replace if sm.is_dir() && tm.is_dir() => {
                    return merge(cx, st, src, &target, rename, top);
                }
                Choice::Replace => replaces = Some(tm),
            }
        }
    }
    if rename {
        if rename_into(st, src, dir, &fin, replaces.as_ref(), top)? {
            return Ok(Put::Done);
        }
        // EXDEV (a bind mount: one device number, two file systems): copy.
        let b = survey(st, cx, src, &mut Vec::new())?;
        need_space(cx, dir, b)?;
        cx.rep.p.total = cx.rep.p.total.saturating_add(b);
    }
    copy_into(cx, st, src, &sm, dir, &fin, replaces.as_ref(), top)?;
    if st.cut {
        // Flushed and in place: only now is the source deleted.
        flush_fs(cx, dir, top)?;
        // The copy is in place now: whatever goes wrong from here leaves
        // both, and says so (no cancel: the source is all that is left).
        let both = |why: String| -> Stop {
            log::error!(
                "paste: {} kept beside its copy {}: {why}",
                src.display(),
                fin.display()
            );
            Stop::Err(OpError::Io(format!(
                "{}: copied to {}, original kept ({why})",
                name.to_string_lossy(),
                fin.display()
            )))
        };
        let src_dev = (cx.env.dev)(src, &sm);
        let copied = scan_kept(cx, src, src_dev, &mut Vec::new());
        let fm = fs::symlink_metadata(&fin).map_err(|e| both(e.to_string()))?;
        let placed = scan_kept(cx, &fin, (cx.env.dev)(&fin, &fm), &mut Vec::new());
        match (copied, placed) {
            (Ok(c), Ok(p)) if c == p => {}
            (Ok(_), Ok(_)) => return Err(both("the copy does not match the original".into())),
            (Err(e), _) | (_, Err(e)) => return Err(both(format!("{e:?}"))),
        }
        if let Err(e) = rm(None, src, sm.dev()) {
            let why = match e {
                Stop::Err(e) => format!("{e:?}"),
                Stop::Cancel => "cancelled".into(),
            };
            return Err(both(format!("the original could not be removed: {why}")));
        }
    }
    Ok(Put::Done)
}

/// `scan` of what a paste copies of a tree (what `copy_tree` leaves out is
/// left out here too): (bytes, nodes), links as nodes. Compares a cut's
/// copy with its source; S16's `scan` stays as it is.
fn scan_kept(
    cx: &Cx,
    path: &Path,
    root_dev: u64,
    stack: &mut Vec<(u64, u64)>,
) -> io::Result<(u64, u32)> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() {
        return Ok((if m.is_file() { m.len() } else { 0 }, 1));
    }
    let id = (m.dev(), m.ino());
    if stack.contains(&id) {
        return Err(io::Error::other(format!(
            "directory loop at {}",
            path.display()
        )));
    }
    stack.push(id);
    let (mut bytes, mut nodes) = (0u64, 1u32);
    for e in fs::read_dir(path)? {
        let e = e?;
        let p = e.path();
        let cm = fs::symlink_metadata(&p)?;
        if skipped_inside(cx, &e.file_name(), &p, &cm, root_dev) {
            continue;
        }
        let (b, n) = scan_kept(cx, &p, root_dev, stack)?;
        bytes = bytes.saturating_add(b);
        nodes = nodes.saturating_add(n);
    }
    stack.pop();
    Ok((bytes, nodes))
}

/// Two folders with one name: what `src` holds goes into `target`, each
/// entry through the same question.
fn merge(
    cx: &mut Cx,
    st: &mut Paste,
    src: &Path,
    target: &Path,
    rename: bool,
    top: &Site,
) -> R<Put> {
    let mut names = Vec::new();
    let mut whole = true;
    let src_dev = if rename {
        None
    } else {
        let m = pok(fs::symlink_metadata(src), src, top)?;
        Some((cx.env.dev)(src, &m))
    };
    for e in pok(fs::read_dir(src), src, top)? {
        let e = pok(e, src, top)?;
        // A copy leaves out what `copy_tree` would (a trash, a mount).
        if let Some(dev) = src_dev {
            let p = e.path();
            let cm = pok(fs::symlink_metadata(&p), &p, top)?;
            if skipped_inside(cx, &e.file_name(), &p, &cm, dev) {
                whole = false;
                continue;
            }
        }
        names.push(e.file_name());
    }
    let conflicts: Vec<bool> = names.iter().map(|n| exists(&target.join(n))).collect();
    for (i, n) in names.iter().enumerate() {
        let remaining = conflicts[i + 1..].iter().filter(|c| **c).count() as u32;
        if put(cx, st, &src.join(n), target, n, rename, remaining, top)? != Put::Done {
            whole = false;
        }
    }
    if top.gone() {
        return Err(OpError::Removed.into());
    }
    if st.cut && whole {
        // Emptied by the move; something skipped keeps it.
        match fs::remove_dir(src) {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(libc::ENOTEMPTY) => whole = false,
            Err(e) => return Err(Stop::Err(paste_err(&e, src, top))),
        }
    }
    Ok(if whole { Put::Done } else { Put::Partial })
}

/// `rename(2)` into place. Over an item of the same kind it is one atomic
/// rename; over another kind the item goes to a temp name, the old one is
/// removed, then the rename. A name that only changes case on a
/// case-insensitive file system goes through a temp name. `Ok(false)`: EXDEV,
/// nothing moved, the caller copies instead.
fn rename_into(
    st: &Paste,
    src: &Path,
    dir: &Path,
    fin: &Path,
    replaces: Option<&fs::Metadata>,
    top: &Site,
) -> R<bool> {
    // Ok(false) when the file systems differ.
    let first = |r: io::Result<()>, at: &Path| -> R<bool> {
        match r {
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => Ok(false),
            r => pok(r, at, top).map(|()| true),
        }
    };
    let incoming_dir = fs::symlink_metadata(src).is_ok_and(|m| m.is_dir());
    let case_only = st.caps.case_insensitive
        && src != fin
        && src.to_string_lossy().to_lowercase() == fin.to_string_lossy().to_lowercase();
    match replaces {
        Some(old) if old.is_dir() || incoming_dir => {
            let tmp = dir.join(arq_park());
            if !first(fs::rename(src, &tmp), &tmp)? {
                return Ok(false);
            }
            if let Err(e) = rm(None, fin, old.dev()) {
                return Err(put_back(&tmp, src, e));
            }
            match fs::rename(&tmp, fin) {
                Ok(()) => Ok(true),
                Err(e) => Err(put_back(&tmp, src, Stop::Err(paste_err(&e, fin, top)))),
            }
        }
        _ if case_only => {
            let tmp = dir.join(arq_park());
            if !first(fs::rename(src, &tmp), &tmp)? {
                return Ok(false);
            }
            match fs::rename(&tmp, fin) {
                Ok(()) => Ok(true),
                Err(e) => Err(put_back(&tmp, src, Stop::Err(paste_err(&e, fin, top)))),
            }
        }
        _ => first(fs::rename(src, fin), fin),
    }
}

/// A moved item parked at `tmp` goes back to `src` after `failed`. When even
/// that fails, the error names where the item is now (it is never dropped).
fn put_back(tmp: &Path, src: &Path, failed: Stop) -> Stop {
    match fs::rename(tmp, src) {
        Ok(()) => failed,
        Err(e) => {
            log::error!(
                "paste: moved item parked at {} (recover it from there): could not go back to {}: {e}",
                tmp.display(),
                src.display()
            );
            Stop::Err(OpError::Io(format!(
                "{}: left at {} ({e})",
                src.file_name().unwrap_or_default().to_string_lossy(),
                tmp.display()
            )))
        }
    }
}

/// Copies `src` to a temp name in `dir`, then renames it to `fin` (over a
/// file it replaces; another kind is removed first, after the copy is whole).
/// On any error or cancel the temp is removed.
#[allow(clippy::too_many_arguments)]
fn copy_into(
    cx: &mut Cx,
    st: &Paste,
    src: &Path,
    sm: &fs::Metadata,
    dir: &Path,
    fin: &Path,
    replaces: Option<&fs::Metadata>,
    top: &Site,
) -> R<()> {
    let tmp = dir.join(arq_tmp());
    // A file put over an existing one is flushed before the rename (the old
    // one is gone after it); a new one waits for the paste's `syncfs`.
    let tree = Tree {
        sync: replaces.is_some(),
        root_dev: (cx.env.dev)(src, sm),
    };
    let r = copy_tree(cx, st, &tree, src, sm, &tmp, top, &mut Vec::new()).and_then(|()| {
        if top.gone() {
            return Err(OpError::Removed.into());
        }
        if let Some(old) = replaces {
            if old.is_dir() || sm.is_dir() {
                rm(None, fin, old.dev())?;
            }
        }
        pok(fs::rename(&tmp, fin), fin, top)
    });
    if r.is_err() {
        cleanup(&tmp);
    }
    r
}

/// How `copy_tree` copies one pasted item.
struct Tree {
    /// Each file `fdatasync`ed before it is closed.
    sync: bool,
    /// The item's device: a folder on another one (a mount inside) is not
    /// entered.
    root_dev: u64,
}

#[allow(clippy::too_many_arguments)]
fn copy_tree(
    cx: &mut Cx,
    st: &Paste,
    tree: &Tree,
    src: &Path,
    m: &fs::Metadata,
    dst: &Path,
    top: &Site,
    stack: &mut Vec<(u64, u64)>,
) -> R<()> {
    cx.check()?;
    let ft = m.file_type();
    if ft.is_symlink() {
        let target = pok(fs::read_link(src), src, top)?;
        pok(symlink(&target, dst), dst, top)?;
    } else if ft.is_dir() {
        let id = (m.dev(), m.ino());
        if stack.contains(&id) {
            return Err(OpError::Io(format!("directory loop at {}", src.display())).into());
        }
        stack.push(id);
        pok(fs::create_dir(dst), dst, top)?;
        for e in pok(fs::read_dir(src), src, top)? {
            let e = pok(e, src, top)?;
            let p = e.path();
            let cm = pok(fs::symlink_metadata(&p), &p, top)?;
            if skipped_inside(cx, &e.file_name(), &p, &cm, tree.root_dev) {
                continue;
            }
            copy_tree(cx, st, tree, &p, &cm, &dst.join(e.file_name()), top, stack)?;
        }
        stack.pop();
        if st.caps.perms {
            let _ = fs::set_permissions(dst, fs::Permissions::from_mode(m.mode() & 0o7777));
        }
        if let Ok(t) = m.modified() {
            let _ = fs::File::open(dst).and_then(|f| f.set_modified(t));
        }
    } else if ft.is_file() {
        durable_copy(cx, st, tree.sync, src, m, dst, top)?;
    } else {
        return Err(OpError::Io(format!(
            "{}: not a regular file",
            src.file_name().unwrap_or_default().to_string_lossy()
        ))
        .into());
    }
    Ok(())
}

/// One file: written whole, flushed every `SYNC_EVERY` and, with `sync`,
/// once at the end (`fdatasync`), then mode (when the file system keeps it)
/// and time. Without `sync` a file that had windows only starts the
/// write-back of its tail; the paste's `syncfs` makes it durable.
///
/// The periodic flush is pipelined so the copy is not slower than S16's
/// (which never waits for the disk): at each `SYNC_EVERY` mark the window
/// just written starts its write-back, and the job waits only for the window
/// before it (written back meanwhile), whose pages are then dropped from the
/// cache on both sides. At most two windows (64 MiB) per file are ever
/// unflushed.
#[allow(clippy::too_many_arguments)]
fn durable_copy(
    cx: &mut Cx,
    st: &Paste,
    sync: bool,
    src: &Path,
    m: &fs::Metadata,
    dst: &Path,
    top: &Site,
) -> R<()> {
    use std::os::fd::AsRawFd;
    let mut input = pok(fs::File::open(src), src, top)?;
    let mut output = pok(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode_600()
            .open(dst),
        dst,
        top,
    )?;
    // SAFETY: a valid open descriptor; a hint only.
    unsafe { libc::posix_fadvise(input.as_raw_fd(), 0, 0, libc::POSIX_FADV_SEQUENTIAL) };
    cx.rep.file(src.file_name().unwrap_or_default(), m.len());
    let mut buf = std::mem::take(&mut cx.buf);
    buf.resize(BLOCK, 0);
    let r = (|| -> R<()> {
        let (mut done, mut mark, mut prev) = (0u64, 0u64, None::<u64>);
        loop {
            let n = pok(input.read(&mut buf), src, top)?;
            if n == 0 {
                break;
            }
            pok(output.write_all(&buf[..n]), dst, top)?;
            cx.rep.add_file(n as u64);
            done += n as u64;
            if done - mark >= SYNC_EVERY {
                pok(
                    sync_range(&output, mark, done - mark, libc::SYNC_FILE_RANGE_WRITE),
                    dst,
                    top,
                )?;
                if let Some(p) = prev {
                    let all = libc::SYNC_FILE_RANGE_WAIT_BEFORE
                        | libc::SYNC_FILE_RANGE_WRITE
                        | libc::SYNC_FILE_RANGE_WAIT_AFTER;
                    pok(sync_range(&output, p, mark - p, all), dst, top)?;
                    fadvise_dontneed(&output, p, mark - p);
                    fadvise_dontneed(&input, p, mark - p);
                }
                (prev, mark) = (Some(mark), done);
            }
            cx.block()?;
        }
        if sync {
            pok(output.sync_data(), dst, top)?;
            fadvise_dontneed(&output, 0, 0);
        } else if done >= SYNC_EVERY {
            pok(
                sync_range(&output, mark, 0, libc::SYNC_FILE_RANGE_WRITE),
                dst,
                top,
            )?;
        }
        fadvise_dontneed(&input, 0, 0);
        if st.caps.perms {
            pok(
                output.set_permissions(fs::Permissions::from_mode(m.mode() & 0o7777)),
                dst,
                top,
            )?;
        }
        pok(output.set_modified(pok(mtime_of(m), src, top)?), dst, top)
    })();
    cx.buf = buf;
    r
}

// ------------------------------------------------------------ mkdir etc.

fn mkdir(cx: &mut Cx, p: &Path) -> R<()> {
    plain_absolute(p)?;
    let name = name_of(p)?;
    let parent = p.parent().ok_or(OpError::NameInvalid)?;
    if !valid_name_in(parent, &name) {
        return Err(OpError::NameInvalid.into());
    }
    let real = resolve(cx, p, true)?;
    cx.check()?;
    ok(fs::create_dir(&real), &real)?;
    cx.rep.item();
    Ok(())
}

/// The item to change the metadata of: guarded like any change, a symlink
/// refused (its target is not the item), the holding folder's caps returned.
fn meta_target(cx: &Cx, path: &Path) -> R<(PathBuf, Caps)> {
    let real = resolve(cx, path, true)?;
    let m = ok(fs::symlink_metadata(&real), &real)?;
    if m.file_type().is_symlink() {
        return Err(OpError::Io(format!("{}: is a link", name_of(&real)?)).into());
    }
    let dir = real.parent().ok_or(OpError::NameInvalid)?;
    let caps = (cx.env.caps_of)(dir);
    Ok((real, caps))
}

fn chmod(cx: &mut Cx, path: &Path, mode: u32) -> R<()> {
    let (real, caps) = meta_target(cx, path)?;
    if !caps.perms {
        return Err(OpError::Unsupported.into());
    }
    cx.check()?;
    ok(
        fs::set_permissions(&real, fs::Permissions::from_mode(mode & 0o7777)),
        &real,
    )?;
    cx.rep.item();
    Ok(())
}

fn chown(cx: &mut Cx, path: &Path, uid: u32, gid: u32) -> R<()> {
    let (real, caps) = meta_target(cx, path)?;
    if !caps.owner {
        return Err(OpError::Unsupported.into());
    }
    cx.check()?;
    let c = CString::new(real.as_os_str().as_bytes()).map_err(|_| OpError::NameInvalid)?;
    // SAFETY: `c` is a valid NUL-terminated path.
    if unsafe { libc::lchown(c.as_ptr(), uid, gid) } != 0 {
        return ok(Err(io::Error::last_os_error()), &real);
    }
    cx.rep.item();
    Ok(())
}

fn perms(
    cx: &mut Cx,
    paths: &[PathBuf],
    (set, clear): (u32, u32),
    (uid, gid): (Option<u32>, Option<u32>),
) -> R<()> {
    cx.rep.p.total_items = u32::try_from(paths.len()).unwrap_or(u32::MAX);
    cx.rep.tick(true);
    let bits = (set | clear) & 0o7777 != 0;
    for path in paths {
        cx.check()?;
        let (real, caps) = meta_target(cx, path)?;
        let m = ok(fs::symlink_metadata(&real), &real)?;
        let owner = uid.is_some() || gid.is_some();
        if (owner && !caps.owner) || (bits && !caps.perms) {
            return Err(OpError::Unsupported.into());
        }
        if owner {
            let c = CString::new(real.as_os_str().as_bytes()).map_err(|_| OpError::NameInvalid)?;
            let (u, g) = (uid.unwrap_or(m.uid()), gid.unwrap_or(m.gid()));
            // SAFETY: `c` is a valid NUL-terminated path.
            if unsafe { libc::lchown(c.as_ptr(), u, g) } != 0 {
                return ok(Err(io::Error::last_os_error()), &real);
            }
        }
        if bits || owner {
            // After the chown: it may have dropped setuid/setgid.
            let mode = (m.mode() & 0o7777 & !clear) | (set & 0o7777);
            ok(
                fs::set_permissions(&real, fs::Permissions::from_mode(mode)),
                &real,
            )?;
        }
        cx.rep.item();
    }
    Ok(())
}

fn new_file(cx: &mut Cx, dir: &Path, name: &OsStr, template: Template) -> R<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let real_dir = target_dir(cx, dir)?;
    let caps = (cx.env.caps_of)(&real_dir);
    if !valid_name_for(name, &caps) || !valid_name_in(&real_dir, &name.to_string_lossy()) {
        return Err(OpError::NameInvalid.into());
    }
    let to = real_dir.join(name);
    cx.check()?;
    let mode = if template == Template::Sh && !caps.exec_bit {
        0o644
    } else {
        template.mode()
    };
    let mut f = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&to)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(OpError::NameInvalid.into())
        }
        Err(e) => return ok(Err(e), &to),
    };
    let w = f.write_all(template.content());
    // The umask may have trimmed the mode a script needs.
    let p = if caps.perms {
        f.set_permissions(fs::Permissions::from_mode(mode))
    } else {
        Ok(())
    };
    drop(f);
    if let Err(e) = w.and(p) {
        let _ = fs::remove_file(&to);
        return ok(Err(e), &to);
    }
    cx.rep.item();
    Ok(())
}

/// "mario" and "Mario", both there and the same file.
pub fn only_case_changes(from: &Path, to: &Path) -> bool {
    let id = |p: &Path| fs::symlink_metadata(p).map(|m| (m.dev(), m.ino())).ok();
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    from != to && lower(from) == lower(to) && id(from).is_some_and(|i| id(to) == Some(i))
}

fn rename(cx: &mut Cx, from: &Path, name: &str) -> R<()> {
    let real = resolve(cx, from, true)?;
    let parent = real.parent().ok_or(OpError::NameInvalid)?;
    if !valid_name_in(parent, name) {
        return Err(OpError::NameInvalid.into());
    }
    let to = parent.join(name);
    if only_case_changes(&real, &to) {
        // One file on a FAT or exFAT card: rename(2) between its two
        // spellings succeeds and changes nothing.
        let tmp = parent.join(arq_park());
        ok(fs::rename(&real, &tmp), &tmp)?;
        let moved = if exists(&to) {
            // Two names after all, of one linked file.
            Err(OpError::NameInvalid.into())
        } else {
            ok(fs::rename(&tmp, &to), &to)
        };
        moved.map_err(|e| put_back(&tmp, &real, e))?;
        cx.rep.item();
        return Ok(());
    }
    if exists(&to) {
        return Err(OpError::NameInvalid.into());
    }
    if !exists(&real) {
        return Err(OpError::NotFound.into());
    }
    ok(fs::rename(&real, &to), &to)?;
    cx.rep.item();
    Ok(())
}

// ------------------------------------------------------------------ zip

fn dos_time(t: SystemTime) -> Option<zip::DateTime> {
    let secs = t.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    zip::DateTime::from_date_and_time(
        u16::try_from(y).ok()?,
        m as u8,
        d as u8,
        (rem / 3600) as u8,
        (rem % 3600 / 60) as u8,
        (rem % 60) as u8,
    )
    .ok()
}

fn zip_err(e: zip::result::ZipError) -> Stop {
    match e {
        zip::result::ZipError::Io(e) => Stop::Err(io_err(&e, None)),
        e => Stop::Err(OpError::Io(format!("zip: {e}"))),
    }
}

fn zip(cx: &mut Cx, from: &[PathBuf], to: &Path) -> R<()> {
    let real_to = resolve(cx, to, true)?;
    let parent = real_to.parent().ok_or(OpError::NameInvalid)?.to_path_buf();
    let name = name_of(&real_to)?;
    if !valid_name_in(&parent, &name) || !valid_name_in(&parent, &format!("{name}.part")) {
        return Err(OpError::NameInvalid.into());
    }
    let mut srcs = Vec::new();
    for p in from {
        let r = resolve(cx, p, false)?;
        if !exists(&r) {
            return Err(OpError::NotFound.into());
        }
        srcs.push(r);
    }
    if srcs.is_empty() {
        return Ok(());
    }
    let (mut bytes, mut nodes) = (0u64, 0u32);
    for s in &srcs {
        let (b, n) = scan(s, &cx.ctl.cancel, &mut Vec::new())?;
        bytes += b;
        nodes = nodes.saturating_add(n);
    }
    cx.rep.totals(bytes, nodes);
    need_space(cx, &parent, bytes)?;
    cx.check()?;
    let fin = free_name(&parent, &name);
    let part = parent.join(format!("{}.part", name_of(&fin)?));
    let file = ok(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part),
        &part,
    )?;
    let mut w = zip::ZipWriter::new(BufWriter::with_capacity(BLOCK, file));
    let mut r = Ok(());
    for s in &srcs {
        r = name_of(s)
            .map_err(Stop::from)
            .and_then(|top| zip_tree(cx, &mut w, s, &top, &[&part, &fin]));
        if r.is_err() {
            break;
        }
    }
    let r = r.and_then(|()| {
        let mut out = w.finish().map_err(zip_err)?;
        ok(out.flush(), &part)?;
        let file = out
            .into_inner()
            .map_err(|e| Stop::Err(io_err(e.error(), Some(&part))))?;
        ok(file.sync_all(), &part)?;
        ok(fs::rename(&part, &fin), &fin)
    });
    if r.is_err() {
        cleanup(&part);
    }
    r
}

fn zip_tree(
    cx: &mut Cx,
    w: &mut zip::ZipWriter<BufWriter<fs::File>>,
    path: &Path,
    arc: &str,
    skip: &[&Path],
) -> R<()> {
    use zip::write::SimpleFileOptions;
    cx.check()?;
    if skip.contains(&path) {
        return Ok(());
    }
    let m = ok(fs::symlink_metadata(path), path)?;
    let base = SimpleFileOptions::default()
        .unix_permissions(m.mode() & 0o7777)
        .last_modified_time(m.modified().ok().and_then(dos_time).unwrap_or_default());
    cx.rep.current(arc.rsplit('/').next().unwrap_or(arc));
    if m.file_type().is_symlink() {
        let t = ok(fs::read_link(path), path)?;
        w.add_symlink(arc, t.to_string_lossy(), base)
            .map_err(zip_err)?;
    } else if m.is_dir() {
        w.add_directory(format!("{arc}/"), base).map_err(zip_err)?;
        for e in ok(fs::read_dir(path), path)? {
            let e = ok(e, path)?;
            let child = format!("{arc}/{}", e.file_name().to_string_lossy());
            zip_tree(cx, w, &e.path(), &child, skip)?;
        }
    } else if m.is_file() {
        let opts = base
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(6))
            .large_file(m.len() >= 0xFFFF_FFFF);
        w.start_file(arc, opts).map_err(zip_err)?;
        let mut f = ok(fs::File::open(path), path)?;
        let mut buf = std::mem::take(&mut cx.buf);
        buf.resize(BLOCK, 0);
        let r = (|| -> R<()> {
            loop {
                let n = ok(f.read(&mut buf), path)?;
                if n == 0 {
                    return Ok(());
                }
                ok(w.write_all(&buf[..n]), path)?;
                cx.rep.add(n as u64);
                cx.block()?;
            }
        })();
        cx.buf = buf;
        r?;
    } else {
        return Err(OpError::Io(format!("{arc}: not a regular file")).into());
    }
    cx.rep.item();
    Ok(())
}

// -------------------------------------------------------------- extract

fn extract(cx: &mut Cx, archive: &Path, to: &Path, password: Option<&Secret>) -> R<()> {
    plain_absolute(archive)?;
    let archive = ok(fs::canonicalize(archive), archive)?;
    if !ok(fs::metadata(&archive), &archive)?.is_file() {
        return Err(OpError::NotFound.into());
    }
    plain_absolute(to)?;
    let into_existing = fs::metadata(to).is_ok_and(|m| m.is_dir());
    let (holder, final_dir) = if into_existing {
        let d = target_dir(cx, to)?;
        (d.clone(), d)
    } else {
        let real = resolve(cx, to, true)?;
        let parent = real.parent().ok_or(OpError::NameInvalid)?.to_path_buf();
        if !valid_name_in(&parent, &name_of(&real)?) {
            return Err(OpError::NameInvalid.into());
        }
        (parent, real)
    };
    cx.rep.totals(0, 1);
    cx.rep.current(&name_of(&archive)?);
    cx.check()?;
    static N: AtomicU32 = AtomicU32::new(0);
    let staging = holder.join(format!(
        ".ap7z_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    ok(fs::create_dir(&staging), &staging)?;
    // Zip-slip: the entries are read first and the archive is refused whole
    // when one would leave the folder or is a link (7z's own guard is not
    // relied on). A listing that needs a password maps like the extraction.
    let listed = archive::list_full(&cx.env.seven_zip, &archive, password)
        .map_err(Stop::Err)
        .and_then(|(entries, cut)| {
            if cut {
                Err(Stop::Err(OpError::Io(
                    "too many entries to check: the archive is not extracted".into(),
                )))
            } else if entries.iter().any(archive::unsafe_entry) {
                Err(OpError::BadArchive.into())
            } else {
                // The listed unpacked size must fit where it is extracted.
                let total = entries.iter().fold(0u64, |a, e| a.saturating_add(e.size));
                need_space(cx, &holder, total)?;
                cx.check()
            }
        });
    if let Err(e) = listed {
        cleanup(&staging);
        return Err(e);
    }
    let mut out_arg = OsString::from("-o");
    out_arg.push(&staging);
    let args: Vec<OsString> = vec![
        "x".into(),
        out_arg,
        "-y".into(),
        "-bd".into(),
        // No progress or file list on stdout: it is not read for anything.
        "-bso0".into(),
        "-bsp0".into(),
        "--".into(),
        archive.clone().into(),
    ];
    let r = match archive::run_7z(
        &cx.env.seven_zip,
        &args,
        password,
        Some(&cx.ctl.cancel),
        64 * 1024,
        false,
    ) {
        Ok(None) => Err(Stop::Cancel),
        Ok(Some(Ran { code: 0, .. })) => {
            check_staging(&staging).and_then(|()| place(&staging, &final_dir, into_existing))
        }
        Ok(Some(ran)) => Err(Stop::Err(archive::fail(&ran))),
        Err(e) => Err(Stop::Err(e)),
    };
    if r.is_err() || into_existing {
        cleanup(&staging);
    }
    if r.is_ok() {
        cx.rep.item();
    }
    r
}

/// What 7z wrote must hold no link and nothing that resolves outside the
/// staging folder.
fn check_staging(staging: &Path) -> R<()> {
    let root = ok(fs::canonicalize(staging), staging)?;
    fn walk(dir: &Path, root: &Path) -> R<()> {
        for e in ok(fs::read_dir(dir), dir)? {
            let e = ok(e, dir)?;
            let path = e.path();
            let ft = ok(e.file_type(), &path)?;
            if ft.is_symlink() {
                return Err(OpError::BadArchive.into());
            }
            let real = ok(fs::canonicalize(&path), &path)?;
            if !real.starts_with(root) {
                return Err(OpError::BadArchive.into());
            }
            if ft.is_dir() {
                walk(&path, root)?;
            }
        }
        Ok(())
    }
    walk(&root, &root)
}

/// Moves what 7z wrote into its place, never over an existing name.
fn place(staging: &Path, dir: &Path, into_existing: bool) -> R<()> {
    if !into_existing {
        let fin = if exists(dir) {
            free_name(dir.parent().unwrap_or(dir), &name_of(dir)?)
        } else {
            dir.to_path_buf()
        };
        return ok(fs::rename(staging, &fin), &fin);
    }
    let mut placed: Vec<PathBuf> = Vec::new();
    for e in ok(fs::read_dir(staging), staging)? {
        let e = ok(e, staging)?;
        let fin = free_name(dir, &e.file_name().to_string_lossy());
        if let Err(err) = fs::rename(e.path(), &fin) {
            for p in &placed {
                cleanup(p);
            }
            return Err(Stop::Err(io_err(&err, Some(&fin))));
        }
        placed.push(fin);
    }
    Ok(())
}

// --------------------------------------------------------------- trash

/// Removes a tree (links are removed, not followed; no other file system is
/// entered). For the trash's purge, which runs outside a job.
pub(super) fn remove_tree(path: &Path) -> io::Result<()> {
    let dev = fs::symlink_metadata(path)?.dev();
    match rm(None, path, dev) {
        Ok(()) => Ok(()),
        Err(Stop::Cancel) => Err(io::Error::other("cancelled")),
        Err(Stop::Err(e)) => Err(io::Error::other(format!("{e:?}"))),
    }
}

fn trash_op(cx: &mut Cx, paths: &[PathBuf]) -> R<()> {
    let ms = (cx.env.mounts)();
    // Everything is checked before the first thing moves.
    let mut plan = Vec::new();
    for p in paths {
        let r = resolve(cx, p, true)?;
        if !exists(&r) {
            return Err(OpError::NotFound.into());
        }
        refuse_mounts(cx, &r)?;
        let t = trash::trash_for(&r, &ms).ok_or_else(|| OpError::NoTrash(r.clone()))?;
        let root = mounts::mount_of(&r, &ms)
            .map(|m| m.root.clone())
            .ok_or_else(|| OpError::NoTrash(r.clone()))?;
        plan.push((r, t, root));
    }
    cx.rep.totals(0, plan.len() as u32);
    for (r, t, root) in &plan {
        cx.check()?;
        cx.rep.current(&name_of(r)?);
        ok(trash::put_in(t, root, r, SystemTime::now()), r)?;
        cx.rep.item();
    }
    // One flush of each trash's file system for the whole batch (the infos'
    // contents and the renames). Every item is in its trash by now: a flush
    // that fails is logged, the batch is not undone or called failed.
    let mut synced: Vec<&PathBuf> = Vec::new();
    for (_, t, _) in &plan {
        if !synced.contains(&t) {
            synced.push(t);
            if let Err(e) = (cx.env.syncfs)(t) {
                log::warn!("trash: flushing {}: {e}", t.display());
            }
        }
    }
    Ok(())
}

/// An item as the caller gave it, checked against the mount table: its
/// trash must be one of the mounts' (never an arbitrary folder) and its
/// stored name a single path component.
fn trash_item_ok(ms: &[Mount], it: &TrashItem) -> R<()> {
    let valid_name = trash::valid_stored(&it.stored);
    let known = ms.iter().any(|m| m.root.join(trash::DIR) == it.trash);
    if !valid_name || !known || !writable(&it.trash) || !trash::trash_sound(&it.trash) {
        return Err(OpError::Protected(it.trash.join(&it.stored)).into());
    }
    Ok(())
}

fn restore(cx: &mut Cx, items: &[TrashItem], policy: Policy) -> R<()> {
    if items.is_empty() {
        return Ok(());
    }
    let ms = (cx.env.mounts)();
    let mut plan = Vec::new();
    for it in items {
        trash_item_ok(&ms, it)?;
        let src = trash::files_dir(&it.trash).join(&it.stored);
        if !exists(&src) {
            return Err(OpError::NotFound.into());
        }
        let (Some(dir), Some(name)) = (it.original.parent(), it.original.file_name()) else {
            return Err(OpError::NameInvalid.into());
        };
        let root = it.trash.parent().unwrap_or(&it.trash);
        plain_absolute(&it.original)?;
        if !it.restorable || !it.original.starts_with(root) || it.original.starts_with(&it.trash) {
            return Err(OpError::Protected(it.original.clone()).into());
        }
        // No link on the way down from the mount's top to the folder.
        if let Ok(rel) = dir.strip_prefix(root) {
            let mut at = root.to_path_buf();
            for c in rel.components() {
                at.push(c);
                if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
                    return Err(OpError::Protected(at).into());
                }
            }
        }
        if !cx.trusted(&it.original) && !writable(&it.original) {
            return Err(OpError::Protected(it.original.clone()).into());
        }
        plan.push((it, src, dir.to_path_buf(), name.to_os_string()));
    }
    cx.rep.totals(0, plan.len() as u32);
    let mut st = Paste {
        cut: true,
        policy,
        caps: Fs::Ext4.caps(),
        dest: PathBuf::new(),
    };
    for (i, (it, src, dir, name)) in plan.iter().enumerate() {
        cx.check()?;
        cx.rep.current(&name.to_string_lossy());
        ok(fs::create_dir_all(dir), dir)?;
        let dest = target_dir(cx, dir)?;
        let real_root = ok(
            fs::canonicalize(it.trash.parent().unwrap_or(&it.trash)),
            dir,
        )?;
        if !dest.starts_with(&real_root) {
            return Err(OpError::Protected(dest).into());
        }
        st.caps = (cx.env.caps_of)(&dest);
        st.dest = dest.clone();
        if !valid_name_for(name, &st.caps) {
            return Err(OpError::NameInvalidFor { name: name.clone() }.into());
        }
        let dm = ok(fs::metadata(&dest), &dest)?;
        let dest_dev = (cx.env.dev)(&dest, &dm);
        let sm = ok(fs::symlink_metadata(src), src)?;
        let rename = (cx.env.dev)(src, &sm) == dest_dev;
        let remaining = plan[i + 1..]
            .iter()
            .filter(|(o, ..)| exists(&o.original))
            .count() as u32;
        let site = Site {
            top: src,
            dest: &dest,
            dest_dev,
            dev: &*cx.env.dev,
        };
        match put(cx, &mut st, src, &dest, name, rename, remaining, &site)? {
            Put::Done => {
                cx.rep.item();
                // The item is back: its record goes (it may be an orphan).
                match fs::remove_file(trash::info_dir(&it.trash).join(trash::info_name(&it.stored)))
                {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => {
                        return Err(io_err(&e, None).into())
                    }
                    _ => {}
                }
            }
            Put::Partial | Put::Skipped => {}
        }
    }
    Ok(())
}

fn empty_trash(cx: &mut Cx, items: &[TrashItem]) -> R<()> {
    let ms = (cx.env.mounts)();
    for it in items {
        trash_item_ok(&ms, it)?;
    }
    cx.rep.totals(0, items.len() as u32);
    for it in items {
        cx.check()?;
        cx.rep.current(&it.stored.to_string_lossy());
        ok(trash::remove_item(it), &it.trash)?;
        cx.rep.item();
    }
    Ok(())
}
