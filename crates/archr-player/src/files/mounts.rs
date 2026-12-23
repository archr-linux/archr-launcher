//! Mount table and filesystem capabilities: what a destination can hold
//! (permissions, exec bit, symlinks, case rules, file size cap, FAT names).
//! Paste, trash, properties and places consult this.

use std::ffi::CString;
use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fs {
    Ext4,
    Vfat,
    Exfat,
    Ntfs,
    Squashfs,
    Tmpfs,
    /// Any other filesystem, holding the raw fstype string.
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub root: PathBuf,
    /// Packed `major:minor` (libc::makedev), comparable with `st_dev`.
    pub dev: u64,
    pub source: String,
    pub fs: Fs,
    pub read_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caps {
    pub perms: bool,
    pub owner: bool,
    pub exec_bit: bool,
    pub symlinks: bool,
    pub case_insensitive: bool,
    pub max_file: Option<u64>,
    pub fat_names: bool,
}

impl Fs {
    pub fn from_name(name: &str) -> Fs {
        match name {
            "ext4" => Fs::Ext4,
            "vfat" | "msdos" | "fat" => Fs::Vfat,
            "exfat" => Fs::Exfat,
            "ntfs" | "ntfs3" | "fuseblk" => Fs::Ntfs,
            "squashfs" => Fs::Squashfs,
            "tmpfs" => Fs::Tmpfs,
            other => Fs::Other(other.to_string()),
        }
    }

    /// What the filesystem can store. Ext4 and tmpfs keep everything; FAT and
    /// exFAT keep none of the Unix metadata, are case-insensitive and restrict
    /// names (FAT also caps files at 4 GiB - 1). NTFS (as mounted on Linux)
    /// has no Unix permissions or symlinks by default, is case-insensitive and
    /// restricts names like FAT, without a size cap. Squashfs is a read-only
    /// Unix filesystem, so everything is kept. Unknown filesystems are assumed
    /// to be Unix-like.
    pub fn caps(&self) -> Caps {
        let unix = Caps {
            perms: true,
            owner: true,
            exec_bit: true,
            symlinks: true,
            case_insensitive: false,
            max_file: None,
            fat_names: false,
        };
        let flat = Caps {
            perms: false,
            owner: false,
            exec_bit: false,
            symlinks: false,
            case_insensitive: true,
            max_file: None,
            fat_names: true,
        };
        match self {
            Fs::Vfat => Caps {
                max_file: Some(4_294_967_295),
                ..flat
            },
            Fs::Exfat | Fs::Ntfs => flat,
            Fs::Ext4 | Fs::Squashfs | Fs::Tmpfs | Fs::Other(_) => unix,
        }
    }
}

fn unescape(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'\\'
            && i + 3 < s.len()
            && s[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c))
        {
            let v = (s[i + 1] - b'0') as u32 * 64
                + (s[i + 2] - b'0') as u32 * 8
                + (s[i + 3] - b'0') as u32;
            out.push(v as u8);
            i += 4;
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    parse_mountinfo_bytes(text.as_bytes())
}

/// Same as [`parse_mountinfo`] on raw bytes: mount points are not always
/// UTF-8, and one odd line must not drop the whole table.
pub fn parse_mountinfo_bytes(data: &[u8]) -> Vec<Mount> {
    data.split(|b| *b == b'\n').filter_map(parse_line).collect()
}

fn parse_line(line: &[u8]) -> Option<Mount> {
    let f: Vec<&[u8]> = line
        .split(|b| b.is_ascii_whitespace())
        .filter(|x| !x.is_empty())
        .collect();
    let dash = f.iter().position(|x| *x == b"-")?;
    if dash < 6 || f.len() < dash + 3 {
        return None;
    }
    let dev_s = std::str::from_utf8(f[2]).ok()?;
    let (maj, min) = dev_s.split_once(':')?;
    let dev = libc::makedev(maj.parse().ok()?, min.parse().ok()?);
    Some(Mount {
        root: PathBuf::from(OsString::from_vec(unescape(f[4]))),
        dev,
        source: String::from_utf8_lossy(&unescape(f[dash + 2])).into_owned(),
        fs: Fs::from_name(&String::from_utf8_lossy(f[dash + 1])),
        read_only: f[5].split(|b| *b == b',').any(|o| o == b"ro"),
    })
}

/// The live mount table (`/proc/self/mountinfo`); empty when unreadable.
pub fn mounts() -> Vec<Mount> {
    std::fs::read("/proc/self/mountinfo")
        .map(|t| parse_mountinfo_bytes(&t))
        .unwrap_or_default()
}

/// The mount holding `path`: the one with the longest root prefix, after
/// symlinks are followed (`/roms -> /storage/roms` lives on the read-only
/// system partition, the folder it names on `/storage`). A path that does not
/// exist yet (a paste target) is resolved through its nearest existing parent.
pub fn mount_of<'a>(path: &Path, all: &'a [Mount]) -> Option<&'a Mount> {
    let real = resolved(path);
    all.iter()
        .filter(|m| real.starts_with(&m.root))
        .max_by_key(|m| m.root.components().count())
}

/// `path` with every symlink in its existing part followed; the missing tail
/// is kept as written. Falls back to `path` when nothing of it resolves.
fn resolved(path: &Path) -> PathBuf {
    let mut head = path;
    let mut tail = Vec::new();
    loop {
        if let Ok(real) = std::fs::canonicalize(head) {
            return tail.iter().rev().fold(real, |acc, c| acc.join(c));
        }
        match (head.parent(), head.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_owned());
                head = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// `(free for unprivileged use, total)` bytes of the filesystem holding `path`.
pub fn free_total(path: &Path) -> io::Result<(u64, u64)> {
    let c = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid NUL-terminated path and `st` a valid out buffer.
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let fr = st.f_frsize as u64;
    Ok((st.f_bavail as u64 * fr, st.f_blocks as u64 * fr))
}
