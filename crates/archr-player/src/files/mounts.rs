//! Mount table and filesystem capabilities: what a destination can hold
//! (permissions, exec bit, symlinks, case rules, file size cap, FAT names).
//! Paste, trash, properties and places consult this.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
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

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 3 < b.len()
            && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c))
        {
            let v = (b[i + 1] - b'0') as u32 * 64
                + (b[i + 2] - b'0') as u32 * 8
                + (b[i + 3] - b'0') as u32;
            out.push(v as u8);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<Mount> {
    let f: Vec<&str> = line.split_whitespace().collect();
    let dash = f.iter().position(|x| *x == "-")?;
    if dash < 6 || f.len() < dash + 3 {
        return None;
    }
    let (maj, min) = f[2].split_once(':')?;
    let dev = libc::makedev(maj.parse().ok()?, min.parse().ok()?);
    Some(Mount {
        root: PathBuf::from(unescape(f[4])),
        dev,
        source: unescape(f[dash + 2]),
        fs: Fs::from_name(f[dash + 1]),
        read_only: f[5].split(',').any(|o| o == "ro"),
    })
}

/// The live mount table (`/proc/self/mountinfo`); empty when unreadable.
pub fn mounts() -> Vec<Mount> {
    std::fs::read_to_string("/proc/self/mountinfo")
        .map(|t| parse_mountinfo(&t))
        .unwrap_or_default()
}

/// The mount holding `path`: the one with the longest root prefix.
pub fn mount_of<'a>(path: &Path, all: &'a [Mount]) -> Option<&'a Mount> {
    all.iter()
        .filter(|m| path.starts_with(&m.root))
        .max_by_key(|m| m.root.components().count())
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
