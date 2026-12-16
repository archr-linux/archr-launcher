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
use super::{free_name, protected, valid_name_in, writable};
use archr_scraper::keyed::Secret;
use std::collections::VecDeque;
use std::ffi::{CString, OsString};
use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

pub const BLOCK: usize = 256 * 1024;
pub const PROGRESS_EVERY: Duration = Duration::from_millis(90);
/// Room that must stay free after a copy, on top of its size.
pub const SPACE_MARGIN: u64 = 16 * 1024 * 1024;
const SPEED_WINDOW: Duration = Duration::from_secs(2);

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpError {
    Protected(PathBuf),
    IntoItself,
    NoSpace,
    NotFound,
    NameInvalid,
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
}

impl Default for Env {
    fn default() -> Self {
        Env {
            free: Arc::new(statvfs_free),
            seven_zip: PathBuf::from(archive::SEVEN_ZIP),
            dev: Arc::new(|_, m| m.dev()),
            trusted_roots: Vec::new(),
            on_block: None,
        }
    }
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
        }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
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

fn rename(cx: &mut Cx, from: &Path, name: &str) -> R<()> {
    let real = resolve(cx, from, true)?;
    let parent = real.parent().ok_or(OpError::NameInvalid)?;
    if !valid_name_in(parent, name) {
        return Err(OpError::NameInvalid.into());
    }
    let to = parent.join(name);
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
