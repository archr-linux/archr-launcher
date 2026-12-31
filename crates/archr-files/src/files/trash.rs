//! The trash (Arquivos, Task 5): the FreeDesktop layout as uid 0, one per
//! file system, at the mount's top: `<mount root>/.Trash-0/{files,info}`.
//! An item moves in by `rename(2)` on the same file system (never a copy), its
//! `.trashinfo` records where it came from (`Path=` percent-encoded, relative
//! to the mount root) and when (`DeletionDate=` in local time). There is no
//! trash on read-only mounts, tmpfs, squashfs or protected paths.
//!
//! This module holds what needs no job (layout, listing, the 30-day purge and
//! its once-a-day stamp); `ops` runs `Op::Trash`, `Op::Restore` and
//! `Op::EmptyTrash` on top of it.

use super::mounts::{mount_of, Fs, Mount};
use super::ops::{free_name_os, remove_tree};
use super::{protected, writable};
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The trash folder at a mount's top.
pub const DIR: &str = ".Trash-0";
/// Items older than this many days are removed automatically.
pub const AUTO_EMPTY_DAYS: u64 = 30;
/// `list` returns at most this many items (newest first).
pub const MAX_ITEMS: usize = 1000;
/// `list` reads at most this many entries per trash folder before sorting.
const RAW_CAP: usize = 20_000;
const INFO_EXT: &str = ".trashinfo";
/// A `.trashinfo` is a few lines; this much is read at most.
const INFO_MAX: u64 = 8 * 1024;
const HEADER: &str = "[Trash Info]";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashItem {
    /// The `.Trash-0` folder holding it.
    pub trash: PathBuf,
    /// Its name inside `files/` (unique there).
    pub stored: OsString,
    /// Where it came from. An item without a `.trashinfo` restores to the
    /// mount's top.
    pub original: PathBuf,
    pub deleted: SystemTime,
    /// Bytes, a folder's by scan; 0 for an orphan `.trashinfo`.
    pub size: u64,
    pub dir: bool,
    /// False when the `.trashinfo` names a `Path` that leaves the mount (a
    /// `..`, or the trash itself): such an item can be emptied, never restored.
    pub restorable: bool,
}

pub fn files_dir(trash: &Path) -> PathBuf {
    trash.join("files")
}

pub fn info_dir(trash: &Path) -> PathBuf {
    trash.join("info")
}

pub fn info_name(stored: &OsStr) -> OsString {
    let mut n = stored.to_os_string();
    n.push(INFO_EXT);
    n
}

/// A folder that is really one: not a symlink (checked without following).
fn real_dir(p: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(p).ok().filter(fs::Metadata::is_dir)
}

/// What a stored name may be: one plain path component.
pub fn valid_stored(name: &OsStr) -> bool {
    let b = name.as_bytes();
    !b.is_empty() && b != b"." && b != b".." && !b.contains(&b'/') && !b.contains(&0)
}

/// Whether the trash at `trash` can be trusted: `.Trash-0`, `files` and
/// `info` that exist are real folders (never symlinks) on the same device as
/// the folder holding the trash (the mount's top). Missing ones pass: they
/// are created, then checked again.
pub fn trash_sound(trash: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(root) = trash.parent() else {
        return false;
    };
    let rm = match fs::metadata(root) {
        Ok(m) => m,
        // A mount top that is not there has nothing to check (and nothing to
        // write into: `put_in` fails on it).
        Err(e) if e.kind() == io::ErrorKind::NotFound => return true,
        Err(_) => return false,
    };
    for p in [trash.to_path_buf(), files_dir(trash), info_dir(trash)] {
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() && m.dev() == rm.dev() => {}
            Ok(_) => return false,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return false,
        }
    }
    true
}

/// The trash folder that would hold `path`: the top of its mount. `None` on a
/// read-only, tmpfs or squashfs mount, on a protected path, where the manager may not write the trash (a system tree),
/// for a mount's own top, and for what is already inside a trash.
pub fn trash_for(path: &Path, mounts: &[Mount]) -> Option<PathBuf> {
    let m = mount_of(path, mounts)?;
    if m.read_only || matches!(m.fs, Fs::Tmpfs | Fs::Squashfs) {
        return None;
    }
    if path == m.root || protected(path) || !writable(&m.root.join(DIR)) {
        return None;
    }
    let rel = path.strip_prefix(&m.root).ok()?;
    if rel.components().any(|c| c.as_os_str() == DIR) {
        return None;
    }
    let t = m.root.join(DIR);
    trash_sound(&t).then_some(t)
}

// ------------------------------------------------------------------ dates

/// `YYYY-MM-DDThh:mm:ss` in local time.
pub fn format_date(t: SystemTime) -> String {
    let secs = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as libc::time_t,
        Err(e) => -(e.duration().as_secs() as libc::time_t),
    };
    // SAFETY: `tm` is a zeroed out buffer; localtime_r fills it and keeps no
    // pointer to it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&secs, &mut tm).is_null() };
    if !ok {
        return "1970-01-01T00:00:00".into();
    }
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

/// The inverse of [`format_date`] (local time).
pub fn parse_date(s: &str) -> Option<SystemTime> {
    let b = s.trim().as_bytes();
    if b.len() != 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i32> {
        let t = &b[r];
        if t.iter().all(u8::is_ascii_digit) {
            std::str::from_utf8(t).ok()?.parse().ok()
        } else {
            None
        }
    };
    // SAFETY: a zeroed `tm` that mktime only reads and normalizes.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = num(0..4)? - 1900;
    tm.tm_mon = num(5..7)? - 1;
    tm.tm_mday = num(8..10)?;
    tm.tm_hour = num(11..13)?;
    tm.tm_min = num(14..16)?;
    tm.tm_sec = num(17..19)?;
    tm.tm_isdst = -1;
    let t = unsafe { libc::mktime(&mut tm) };
    if t == -1 {
        return None;
    }
    Some(if t >= 0 {
        UNIX_EPOCH + Duration::from_secs(t as u64)
    } else {
        UNIX_EPOCH - Duration::from_secs(t.unsigned_abs())
    })
}

// ------------------------------------------------------- path encoding

/// Percent-encodes raw bytes; `/` and the unreserved characters stay.
pub fn encode_path(p: &Path) -> String {
    let mut out = String::new();
    for &c in p.as_os_str().as_bytes() {
        if c.is_ascii_alphanumeric() || b"-_.~/".contains(&c) {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

pub fn decode_path(s: &str) -> PathBuf {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|x| u8::from_str_radix(x, 16).ok());
            if let Some(v) = h {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    PathBuf::from(OsString::from_vec(out))
}

fn info_text(rel: &Path, when: SystemTime) -> String {
    format!(
        "{HEADER}\nPath={}\nDeletionDate={}\n",
        encode_path(rel),
        format_date(when)
    )
}

/// (`Path` as written, `DeletionDate`) of a `.trashinfo`.
fn parse_info(text: &str) -> (Option<PathBuf>, Option<SystemTime>) {
    let (mut path, mut date) = (None, None);
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("Path=") {
            path.get_or_insert_with(|| decode_path(v));
        } else if let Some(v) = line.strip_prefix("DeletionDate=") {
            date = date.or_else(|| parse_date(v));
        }
    }
    (path, date)
}

/// Where an item came from: `Path` read against the mount's top, `None` when
/// it is empty, climbs (`..`) or points into a trash.
fn original_of(root: &Path, rel: &Path) -> Option<PathBuf> {
    let rel = rel.strip_prefix(root).unwrap_or(rel);
    let rel = rel.strip_prefix("/").unwrap_or(rel);
    if rel.as_os_str().is_empty()
        || rel.components().any(|c| !matches!(c, Component::Normal(_)))
        || rel
            .components()
            .next()
            .is_some_and(|c| c.as_os_str() == DIR)
    {
        return None;
    }
    Some(root.join(rel))
}

/// The file name of a path made by `free_name_os`.
fn leaf(p: PathBuf, fallback: &OsStr) -> OsString {
    p.file_name().unwrap_or(fallback).to_os_string()
}

// ------------------------------------------------------------ moving in

/// Moves `src` into `trash` (`<root>/.Trash-0`): the `.trashinfo` is created
/// first with `O_EXCL`, then the item is renamed into `files/`; when the
/// rename fails the info is removed again. `root` is the mount's top.
pub(super) fn put_in(trash: &Path, root: &Path, src: &Path, now: SystemTime) -> io::Result<()> {
    let (files, infos) = (files_dir(trash), info_dir(trash));
    // mkdir never follows a link at the last component; whatever is there
    // afterwards must be a real folder (see `trash_sound`).
    for d in [trash, files.as_path(), infos.as_path()] {
        match fs::create_dir(d) {
            Ok(()) => {
                if d == trash {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(trash, fs::Permissions::from_mode(0o700));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    if real_dir(trash).is_none() || !trash_sound(trash) {
        return Err(io::Error::other("the trash folder is not a real folder"));
    }
    for d in [&files, &infos] {
        if real_dir(d).is_none() {
            return Err(io::Error::other("the trash folder is not a real folder"));
        }
    }
    let rel = src
        .strip_prefix(root)
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    // `<stored>.trashinfo` must fit a name: a very long one is cut.
    let base = match name.to_str() {
        Some(s) if s.len() > 200 => {
            let mut at = 200;
            while !s.is_char_boundary(at) {
                at -= 1;
            }
            OsString::from(&s[..at])
        }
        Some(_) => name.to_os_string(),
        None => OsString::from_vec(name.as_bytes()[..name.len().min(200)].to_vec()),
    };
    let text = info_text(rel, now);
    for _ in 0..1000 {
        let mut stored = leaf(free_name_os(&files, &base), &base);
        // A name taken only by an orphan `.trashinfo` still counts as used.
        let mut n = 0u32;
        while infos.join(info_name(&stored)).symlink_metadata().is_ok() {
            n += 1;
            let mut numbered = base.as_bytes().to_vec();
            numbered.extend_from_slice(format!(" ({n})").as_bytes());
            let numbered = OsString::from_vec(numbered);
            stored = leaf(free_name_os(&files, &numbered), &numbered);
        }
        let info = infos.join(info_name(&stored));
        let mut f = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&info)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        // Made durable once per batch (`Op::Trash` flushes the file system).
        if let Err(e) = f.write_all(text.as_bytes()) {
            let _ = fs::remove_file(&info);
            return Err(e);
        }
        drop(f);
        return match rename_noreplace(src, &files.join(&stored)) {
            Ok(()) => Ok(()),
            // Something took the name since it was picked: pick again.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&info);
                continue;
            }
            Err(e) => {
                let _ = fs::remove_file(&info);
                Err(e)
            }
        };
    }
    Err(io::Error::other("no free name in the trash"))
}

/// `rename` that never replaces: `renameat2(RENAME_NOREPLACE)`; where the
/// kernel or file system lacks it (EINVAL/ENOSYS), a check then a plain rename.
fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::CString;
    let (Ok(a), Ok(b)) = (
        CString::new(from.as_os_str().as_bytes()),
        CString::new(to.as_os_str().as_bytes()),
    ) else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    // SAFETY: both are valid NUL-terminated paths that outlive the call.
    let r = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if r == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::EINVAL) | Some(libc::ENOSYS) => {
            if fs::symlink_metadata(to).is_ok() {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            fs::rename(from, to)
        }
        _ => Err(e),
    }
}

// ---------------------------------------------------------------- listing

fn size_of(p: &Path, cancel: &AtomicBool) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![p.to_path_buf()];
    while let Some(q) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(m) = fs::symlink_metadata(&q) else {
            continue;
        };
        if m.is_dir() {
            if let Ok(rd) = fs::read_dir(&q) {
                stack.extend(rd.flatten().map(|e| e.path()));
            }
        } else if m.is_file() {
            total = total.saturating_add(m.len());
        }
    }
    total
}

/// The trash folders that exist, one per mount top.
fn trash_dirs(mounts: &[Mount]) -> Vec<(PathBuf, &Mount)> {
    let mut out: Vec<(PathBuf, &Mount)> = Vec::new();
    for m in mounts {
        if matches!(m.fs, Fs::Tmpfs | Fs::Squashfs) || !writable(&m.root.join(DIR)) {
            continue;
        }
        let t = m.root.join(DIR);
        if real_dir(&t).is_some() && trash_sound(&t) && !out.iter().any(|(p, _)| *p == t) {
            out.push((t, m));
        }
    }
    out
}

struct Slot {
    is_dir: bool,
    file_time: Option<SystemTime>,
    has_file: bool,
    has_info: bool,
}

/// Every item of one trash folder, sizes left 0.
/// An item found, and whether its `DeletionDate` was read (an item without
/// one is never purged automatically).
struct Found {
    item: TrashItem,
    dated: bool,
}

fn collect(trash: &Path, root: &Path, cancel: &AtomicBool, cap: Option<usize>) -> Vec<Found> {
    let mut slots: HashMap<OsString, Slot> = HashMap::new();
    let empty = || Slot {
        is_dir: false,
        file_time: None,
        has_file: false,
        has_info: false,
    };
    if let Ok(rd) = fs::read_dir(files_dir(trash)) {
        for e in rd.flatten() {
            if cap.is_some_and(|c| slots.len() >= c) || cancel.load(Ordering::Relaxed) {
                break;
            }
            if !valid_stored(&e.file_name()) {
                continue;
            }
            if let Ok(m) = fs::symlink_metadata(e.path()) {
                let s = slots.entry(e.file_name()).or_insert_with(empty);
                s.has_file = true;
                s.is_dir = m.is_dir();
                s.file_time = m.modified().ok();
            }
        }
    }
    if let Ok(rd) = fs::read_dir(info_dir(trash)) {
        for e in rd.flatten() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let n = e.file_name();
            if let Some(stem) = n.as_bytes().strip_suffix(INFO_EXT.as_bytes()) {
                let name = OsString::from_vec(stem.to_vec());
                // The cap counts new names only: the info of a file already
                // read is always read.
                if valid_stored(&name)
                    && (slots.contains_key(&name) || !cap.is_some_and(|c| slots.len() >= c))
                {
                    slots.entry(name).or_insert_with(empty).has_info = true;
                }
            }
        }
    }
    let mut out = Vec::with_capacity(slots.len());
    for (stored, s) in slots {
        if cancel.load(Ordering::Relaxed) {
            return out;
        }
        let (mut path, mut date, mut info_time) = (None, None, None);
        if s.has_info {
            // O_NOFOLLOW: an info that is a link is not read.
            let opened = {
                use std::os::unix::fs::OpenOptionsExt;
                fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(info_dir(trash).join(info_name(&stored)))
            };
            if let Ok(f) = opened {
                info_time = f.metadata().and_then(|m| m.modified()).ok();
                let mut text = Vec::new();
                if f.take(INFO_MAX).read_to_end(&mut text).is_ok() {
                    (path, date) = parse_info(&String::from_utf8_lossy(&text));
                }
            }
        }
        let parsed = path.map(|p| original_of(root, &p));
        let restorable = !matches!(parsed, Some(None));
        let original = parsed.flatten().unwrap_or_else(|| root.join(&stored));
        out.push(Found {
            dated: date.is_some(),
            item: TrashItem {
                trash: trash.to_path_buf(),
                original,
                deleted: date.or(info_time).or(s.file_time).unwrap_or(UNIX_EPOCH),
                size: 0,
                dir: s.has_file && s.is_dir,
                restorable,
                stored,
            },
        });
    }
    out
}

/// Everything in every trash, newest first, at most `MAX_ITEMS`; sizes are
/// scanned for the items returned only.
pub fn list(mounts: &[Mount], cancel: &AtomicBool) -> Vec<TrashItem> {
    list_with_cap(mounts, cancel, RAW_CAP)
}

/// [`list`] reading at most `raw_cap` names per trash folder (the cap counts
/// names found in `files/` first, then orphan infos).
pub fn list_with_cap(mounts: &[Mount], cancel: &AtomicBool, raw_cap: usize) -> Vec<TrashItem> {
    let mut all = Vec::new();
    for (t, m) in trash_dirs(mounts) {
        all.extend(
            collect(&t, &m.root, cancel, Some(raw_cap))
                .into_iter()
                .map(|f| f.item),
        );
    }
    all.sort_by(|a, b| {
        b.deleted
            .cmp(&a.deleted)
            .then_with(|| a.stored.cmp(&b.stored))
    });
    all.truncate(MAX_ITEMS);
    for it in &mut all {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        it.size = size_of(&files_dir(&it.trash).join(&it.stored), cancel);
    }
    all
}

/// Whether every trash of `mounts` is empty: stops at the first item found
/// (a stored file or an orphan `.trashinfo` with a valid name, in a sound
/// trash), sizing nothing. For Locais' "Lixeira" row.
pub fn is_empty(mounts: &[Mount]) -> bool {
    let named = |dir: PathBuf, stem: fn(&OsStr) -> Option<OsString>| {
        fs::read_dir(dir).is_ok_and(|rd| {
            rd.flatten()
                .any(|e| stem(&e.file_name()).is_some_and(|n| valid_stored(&n)))
        })
    };
    trash_dirs(mounts).into_iter().all(|(t, _)| {
        !named(files_dir(&t), |n| Some(n.to_os_string()))
            && !named(info_dir(&t), |n| {
                n.as_bytes()
                    .strip_suffix(INFO_EXT.as_bytes())
                    .map(|s| OsString::from_vec(s.to_vec()))
            })
    })
}

// ----------------------------------------------------------- removing

/// Removes one item (its file or folder, then its `.trashinfo`). What is
/// already gone is fine.
pub(super) fn remove_item(it: &TrashItem) -> io::Result<()> {
    if !valid_stored(&it.stored) || !trash_sound(&it.trash) {
        return Err(io::Error::other("the trash folder is not a real folder"));
    }
    let file = files_dir(&it.trash).join(&it.stored);
    if file.symlink_metadata().is_ok() {
        remove_tree(&file)?;
    }
    match fs::remove_file(info_dir(&it.trash).join(info_name(&it.stored))) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The earliest date a real `DeletionDate` can have (2026-01-01, local).
pub fn clock_floor() -> Option<SystemTime> {
    parse_date("2026-01-01T00:00:00")
}

/// Removes the items deleted more than `max_age` before `now` (files and
/// infos; an orphan counts by its info's or file's date). Read-only mounts are
/// left alone. Returns how many were removed; stops at `cancel`.
pub fn purge_older_than(
    mounts: &[Mount],
    max_age: Duration,
    now: SystemTime,
    cancel: &AtomicBool,
) -> usize {
    let mut removed = 0;
    // A clock that has not been set yet (1970, the build date) would make
    // every date look old or new: nothing is purged then.
    let floor = clock_floor();
    if floor.is_none_or(|f| now < f) {
        return 0;
    }
    for (t, m) in trash_dirs(mounts) {
        if m.read_only {
            continue;
        }
        for Found { item: it, dated } in collect(&t, &m.root, cancel, None) {
            if cancel.load(Ordering::Relaxed) {
                return removed;
            }
            // Only a date that was read, is sane and is not in the future.
            let old = dated
                && floor.is_some_and(|f| it.deleted >= f)
                && now
                    .duration_since(it.deleted)
                    .is_ok_and(|age| age > max_age);
            if old && remove_item(&it).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// Whether the automatic purge has not run on `today` (`YYYY-MM-DD`, local)
/// yet, by the day written in `stamp`. A missing or unreadable stamp is due.
pub fn purge_due(stamp: &Path, today: &str) -> bool {
    fs::read_to_string(stamp).map_or(true, |s| s.trim() != today)
}

/// Writes `today` to `stamp` atomically (temp file in the same folder, then
/// rename).
pub fn mark_purged(stamp: &Path, today: &str) -> io::Result<()> {
    let dir = stamp.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp_name = stamp
        .file_name()
        .map(OsStr::to_os_string)
        .unwrap_or_default();
    tmp_name.push(format!(".tmp{}", std::process::id()));
    let tmp = dir.join(tmp_name);
    let r = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(today.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_all()?;
        fs::rename(&tmp, stamp)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}
