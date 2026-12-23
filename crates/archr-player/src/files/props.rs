//! Arquivos properties (Task 6): what a file is, its SHA-256 on a job,
//! permission text, the owners table and the new-file templates. The
//! `Chmod`, `Chown` and `NewFile` operations live in `ops` (they share its
//! path guards) and use [`Template`] from here.

use super::mounts::{mount_of, Caps, Fs, Mount};
use super::ops::OpError;
use super::{kind_of, Kind};
use sha2::{Digest, Sha256};
use std::ffi::CString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// Block the hash reads at a time.
pub const HASH_BLOCK: usize = 256 * 1024;

#[derive(Clone, Debug)]
pub struct Props {
    pub kind: Kind,
    /// A file's size. A folder's is left 0: summing it walks the tree, so the
    /// screen computes it with `ops::scan` on a job, never here.
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// Birth time (statx); None where the file system or kernel lacks it.
    pub created: Option<SystemTime>,
    /// Permission bits plus the file type bits, as `st_mode`.
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    /// The folder holding the item.
    pub location: PathBuf,
    pub caps: Caps,
    pub read_only: bool,
}

/// Properties of `path` (a symlink is described by its target, as the
/// listing does; a dangling one by itself). Reads one inode: cheap, but
/// still disk, so call it from a job.
pub fn props(path: &Path, mounts: &[Mount]) -> io::Result<Props> {
    let meta = fs::metadata(path).or_else(|_| fs::symlink_metadata(path))?;
    let m = mount_of(path, mounts);
    Ok(Props {
        kind: kind_of(path, &meta),
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified: meta.modified().ok(),
        created: birth_time(path),
        mode: meta.mode(),
        uid: meta.uid(),
        gid: meta.gid(),
        location: path.parent().map(Path::to_path_buf).unwrap_or_default(),
        caps: m.map_or_else(|| Fs::Ext4.caps(), |m| m.fs.caps()),
        read_only: m.is_some_and(|m| m.read_only),
    })
}

/// Birth time through statx, following links like `metadata` does.
fn birth_time(path: &Path) -> Option<SystemTime> {
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: zeroed statx is a valid out buffer; `c` is NUL-terminated.
    let mut sx: libc::statx = unsafe { std::mem::zeroed() };
    let r = unsafe { libc::statx(libc::AT_FDCWD, c.as_ptr(), 0, libc::STATX_BTIME, &mut sx) };
    if r != 0 || sx.stx_mask & libc::STATX_BTIME == 0 {
        return None;
    }
    let secs = u64::try_from(sx.stx_btime.tv_sec).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::new(secs, sx.stx_btime.tv_nsec))
}

/// `ls -l` style: `-rwxr-xr-x`, `drwxr-xr-x`, `lrwxrwxrwx`; setuid/setgid/
/// sticky show as `s`/`s`/`t` (capital when the execute bit is off).
pub fn mode_text(mode: u32) -> String {
    let t = match mode & libc::S_IFMT {
        libc::S_IFDIR => 'd',
        libc::S_IFLNK => 'l',
        libc::S_IFCHR => 'c',
        libc::S_IFBLK => 'b',
        libc::S_IFIFO => 'p',
        libc::S_IFSOCK => 's',
        _ => '-',
    };
    let mut s = String::with_capacity(10);
    s.push(t);
    let triplet = |shift: u32, special: u32, on: char| {
        let b = mode >> shift;
        let x = b & 1 != 0;
        [
            if b & 4 != 0 { 'r' } else { '-' },
            if b & 2 != 0 { 'w' } else { '-' },
            match (mode & special != 0, x) {
                (true, true) => on,
                (true, false) => on.to_ascii_uppercase(),
                (false, true) => 'x',
                (false, false) => '-',
            },
        ]
    };
    s.extend(triplet(6, libc::S_ISUID, 's'));
    s.extend(triplet(3, libc::S_ISGID, 's'));
    s.extend(triplet(0, libc::S_ISVTX, 't'));
    s
}

/// A running SHA-256 on its own thread.
pub struct HashJob {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Result<String, OpError>>>>,
}

impl HashJob {
    /// `(bytes read, file size)`.
    pub fn progress(&self) -> (u64, u64) {
        (
            self.done.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
        )
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    /// The thread has ended (hash ready, failed or cancelled).
    pub fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
    /// Lower-case hex once done; None while running and after a cancel.
    pub fn result(&self) -> Option<Result<String, OpError>> {
        self.result
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Hashes `path` on its own thread, 256 KiB at a time.
pub fn sha256_job(path: PathBuf) -> HashJob {
    sha256_job_with(path, None)
}

/// As [`sha256_job`], calling `on_block` after each block (tests cancel from it).
pub fn sha256_job_with(path: PathBuf, on_block: Option<Arc<dyn Fn() + Send + Sync>>) -> HashJob {
    let job = HashJob {
        done: Arc::default(),
        total: Arc::default(),
        cancel: Arc::default(),
        finished: Arc::default(),
        result: Arc::default(),
    };
    let (done, total, cancel, fin, res) = (
        job.done.clone(),
        job.total.clone(),
        job.cancel.clone(),
        job.finished.clone(),
        job.result.clone(),
    );
    let spawned = std::thread::Builder::new()
        .name("files-hash".into())
        .spawn({
            let (fin, res) = (fin.clone(), res.clone());
            move || {
                let r = hash_file(&path, &done, &total, &cancel, on_block.as_deref());
                if let Some(r) = r {
                    *res.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                }
                fin.store(true, Ordering::Release);
            }
        });
    if let Err(e) = spawned {
        *res.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Err(OpError::Io(format!("thread: {e}"))));
        fin.store(true, Ordering::Release);
    }
    job
}

/// None = cancelled.
fn hash_file(
    path: &Path,
    done: &AtomicU64,
    total: &AtomicU64,
    cancel: &AtomicBool,
    on_block: Option<&(dyn Fn() + Send + Sync)>,
) -> Option<Result<String, OpError>> {
    use std::os::unix::fs::OpenOptionsExt;
    let io = |e: io::Error| OpError::Io(format!("{}: {e}", path.display()));
    let kind = |m: &std::fs::Metadata| -> Result<(), OpError> {
        if m.is_dir() {
            Err(OpError::Io(format!("{}: is a folder", path.display())))
        } else if !m.is_file() {
            // A FIFO would block the hash thread forever; a device has no end.
            Err(OpError::Io(format!(
                "{}: not a regular file",
                path.display()
            )))
        } else {
            Ok(())
        }
    };
    let gone = |e: io::Error| {
        if e.raw_os_error() == Some(libc::ENOENT) {
            OpError::NotFound
        } else {
            io(e)
        }
    };
    if let Err(e) = std::fs::metadata(path).map_err(gone).and_then(|m| kind(&m)) {
        return Some(Err(e));
    }
    // O_NONBLOCK: what took the name since is opened without waiting, then
    // refused by its own metadata.
    let opened = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path);
    let mut f = match opened {
        Ok(f) => f,
        Err(e) => return Some(Err(gone(e))),
    };
    match f.metadata() {
        Ok(m) => match kind(&m) {
            Ok(()) => total.store(m.len(), Ordering::Relaxed),
            Err(e) => return Some(Err(e)),
        },
        Err(e) => return Some(Err(io(e))),
    }
    let mut h = Sha256::new();
    let mut buf = vec![0u8; HASH_BLOCK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let n = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Some(Err(io(e))),
        };
        h.update(&buf[..n]);
        done.fetch_add(n as u64, Ordering::Relaxed);
        if let Some(cb) = on_block {
            cb();
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    Some(Ok(h
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()))
}

/// `(users, groups)`, each `(id, name)`.
pub type Owners = (Vec<(u32, String)>, Vec<(u32, String)>);

/// `(users, groups)` as `(id, name)`, sorted by id, from the host's
/// `/etc/passwd` and `/etc/group` (empty when unreadable).
pub fn owners() -> Owners {
    let rd = |p| {
        fs::read(p)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    parse_owners(&rd("/etc/passwd"), &rd("/etc/group"))
}

/// The text form of [`owners`]: `name:x:id:...` per line; comments and
/// malformed lines are skipped, a repeated id keeps its first name.
pub fn parse_owners(passwd: &str, group: &str) -> Owners {
    fn table(text: &str) -> Vec<(u32, String)> {
        let mut v: Vec<(u32, String)> = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut f = l.split(':');
                let name = f.next().filter(|n| !n.is_empty())?;
                let id = f.nth(1)?.parse().ok()?;
                Some((id, name.to_string()))
            })
            .collect();
        v.sort_by_key(|(id, _)| *id);
        v.dedup_by_key(|(id, _)| *id);
        v
    }
    (table(passwd), table(group))
}

/// What a new file starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Txt,
    Sh,
    Cfg,
    Ini,
    M3u,
}

impl Template {
    pub fn content(self) -> &'static [u8] {
        match self {
            Template::Sh => b"#!/bin/bash\n\n",
            _ => b"",
        }
    }
    /// 0755 for a script, 0644 for the rest.
    pub fn mode(self) -> u32 {
        if self == Template::Sh {
            0o755
        } else {
            0o644
        }
    }
}
