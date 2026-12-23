//! The file manager's data layer (F123-F128): listing, kinds, protected
//! folders, names. The screens (Task 10) draw it; `ops` does the work and
//! `archive` talks to 7-Zip.

pub mod archive;
pub mod mounts;
pub mod ops;
pub mod places;
pub mod props;
pub mod run;
pub mod search;
pub mod syntax;
pub mod text;
pub mod trash;

use crate::library::scan;
use std::cmp::Ordering;
use std::fs;
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dir,
    Archive,
    Script,
    Exec,
    Pdf,
    Playlist,
    Station,
    Text,
    Audio,
    Video,
    Image,
    Other,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// More entries exist than `MAX_ENTRIES`; the ones shown are the first
    /// the disk returned, sorted among themselves.
    pub truncated: bool,
}

pub const MAX_ENTRIES: usize = 4096;
/// L2/R2 jump this many rows.
pub const JUMP: usize = 8;
pub const SHORTCUTS: [&str; 8] = [
    "/",
    "/storage/roms",
    "/storage/roms/ports",
    "/storage/roms/music",
    "/storage/roms/videos",
    "/roms2",
    "/home",
    "/storage/.config/arch-player",
];

const TEXT: [&str; 14] = [
    "txt", "xml", "html", "htm", "cfg", "json", "md", "log", "ini", "conf", "csv", "nfo", "yml",
    "yaml",
];
const IMAGE: [&str; 6] = ["png", "jpg", "jpeg", "gif", "bmp", "webp"];
const STATION: [&str; 3] = ["pls", "tsv", "xspf"];

/// What a file is, by KPlayer's table (paridade 2.10): extension first, then
/// the exec bit or an ELF header for the rest.
pub fn kind_of(path: &Path, meta: &fs::Metadata) -> Kind {
    if meta.is_dir() {
        return Kind::Dir;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if let Some(kind) = kind_by_ext(ext) {
        return kind;
    }
    if meta.is_file()
        && (meta.permissions().mode() & 0o111 != 0 || (ext.is_empty() && has_elf(path)))
    {
        return Kind::Exec;
    }
    Kind::Other
}

/// What a file called `name` is by its extension alone (an entry inside a
/// compressed file has no mode bits or header to look at).
pub fn kind_of_name(name: &str) -> Kind {
    let lower = name.to_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    kind_by_ext(ext).unwrap_or(Kind::Other)
}

fn kind_by_ext(ext: &str) -> Option<Kind> {
    let is = |list: &[&str]| list.contains(&ext);
    Some(if is(&archive::ARCHIVE_EXT) {
        Kind::Archive
    } else if ext == "sh" {
        Kind::Script
    } else if ext == "pdf" {
        Kind::Pdf
    } else if is(&scan::PLAYLIST) {
        Kind::Playlist
    } else if is(&STATION) {
        Kind::Station
    } else if is(&TEXT) {
        Kind::Text
    } else if is(&scan::AUDIO) {
        Kind::Audio
    } else if is(&scan::VIDEO) {
        Kind::Video
    } else if is(&IMAGE) {
        Kind::Image
    } else {
        return None;
    })
}

fn has_elf(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map(|_| magic == *b"\x7fELF")
        .unwrap_or(false)
}

/// The folder's entries: folders first, then by name (case-insensitive,
/// numbers by value). A symlink to a folder is a folder.
pub fn list(dir: &Path, show_hidden: bool) -> io::Result<Listing> {
    list_with(dir, show_hidden, false)
}

/// [`list`]; with `sweep`, a paste's temp left by a crash is removed on the
/// way ([`ops::sweep_stale_temp`], Arquivos' listings).
pub fn list_with(dir: &Path, show_hidden: bool, sweep: bool) -> io::Result<Listing> {
    let mut out = Listing::default();
    for e in fs::read_dir(dir)? {
        let e = e?;
        if sweep
            && e.file_name().as_bytes().starts_with(b".arq_")
            && ops::sweep_stale_temp(&e.path())
        {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let hidden = name.starts_with('.');
        if (hidden && !show_hidden) || name == trash::DIR {
            continue;
        }
        if out.entries.len() == MAX_ENTRIES {
            out.truncated = true;
            break;
        }
        let path = e.path();
        // A broken link lists as an Other of size 0.
        let meta = fs::metadata(&path).or_else(|_| e.metadata());
        let Ok(meta) = meta else { continue };
        out.entries.push(Entry {
            kind: kind_of(&path, &meta),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: meta.modified().ok(),
            hidden,
            name,
            path,
        });
    }
    out.entries.sort_by(|a, b| {
        (a.kind != Kind::Dir)
            .cmp(&(b.kind != Kind::Dir))
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    Ok(out)
}

/// Case-insensitive, runs of digits compared by value ("file2" < "file10").
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (la, lb) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (la.chars().peekable(), lb.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s.trim_start_matches('0').to_string()
                };
                let (n, m) = (run(&mut x), run(&mut y));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(&m));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

const PROTECTED_EXACT: [&str; 24] = [
    "/",
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib64",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/sys",
    "/usr",
    "/var",
    "/storage",
    "/storage/roms",
    "/storage/.config",
    "/flash",
    "/roms",
    "/roms2",
    "/home",
    "/media",
    "/var/media",
    "/tmp",
];
const PROTECTED_TREES: [&str; 11] = [
    "/proc", "/sys", "/dev", "/run", "/boot", "/flash", "/usr", "/etc", "/bin", "/sbin", "/lib",
];

/// `p` with "." and ".." resolved by text (no disk access); None when it is
/// not absolute.
pub fn lexical(p: &Path) -> Option<PathBuf> {
    if !p.is_absolute() {
        return None;
    }
    let mut out = PathBuf::from("/");
    for c in p.components() {
        match c {
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => out.push(n),
        }
    }
    Some(out)
}

/// `src` is a folder (not a link to one) and `dest` is it or lies below it:
/// copying or moving `src` into `dest` would put it inside itself. Paths
/// compare resolved (links followed) when they exist, by text otherwise.
pub fn into_itself(src: &Path, dest: &Path) -> bool {
    if !fs::symlink_metadata(src).is_ok_and(|m| m.is_dir()) {
        return false;
    }
    let real = |p: &Path| fs::canonicalize(p).ok().or_else(|| lexical(p));
    match (real(src), real(dest)) {
        (Some(s), Some(d)) => d.starts_with(&s),
        _ => false,
    }
}

/// A folder the manager never deletes, renames or moves, nor anything under
/// the system trees. A path that is not absolute counts as protected.
pub fn protected(p: &Path) -> bool {
    let Some(n) = lexical(p) else { return true };
    PROTECTED_EXACT.iter().any(|e| n == Path::new(e))
        || PROTECTED_TREES.iter().any(|t| n.starts_with(t))
        || n.starts_with("/lib64")
}

/// `/var/media/<x>` is where removable drives mount.
const WRITABLE_ROOTS: [&str; 7] = [
    "/storage",
    "/roms",
    "/roms2",
    "/home",
    "/media",
    "/var/media",
    "/tmp",
];

/// Where the manager may write: under the user's areas, never a protected path.
pub fn writable(p: &Path) -> bool {
    let Some(n) = lexical(p) else { return false };
    WRITABLE_ROOTS.iter().any(|r| n.starts_with(r)) && !protected(&n)
}

/// `dir/name`, or `dir/stem (1).ext`, `(2)`, ... when it exists (a broken
/// symlink counts as existing): a copy never overwrites.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if fs::symlink_metadata(&first).is_err() {
        return first;
    }
    let (stem, ext) = split_name(name);
    (1u32..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| fs::symlink_metadata(p).is_err())
        .unwrap_or(first)
}

/// ("Fotos 2025", ".zip"); ".tar.gz" stays together; a leading dot is no extension.
pub fn split_name(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    if let Some(i) = lower.rfind(".tar.") {
        if i > 0 {
            return name.split_at(i);
        }
    }
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name.split_at(i),
        _ => (name, ""),
    }
}

/// A name the manager accepts anywhere.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 255
        && !name.contains('/')
        && !name.contains('\0')
}

/// Whether `name` can be created on a filesystem with `caps`. It is
/// `valid_name` applied to the raw bytes (so a non-UTF-8 name is fine on ext4),
/// and with `caps.fat_names` also refuses `<>:"\|?*`, control characters, a
/// trailing dot or space, and more than 255 UTF-16 units. FAT stores UTF-16, so
/// a name that is not valid UTF-8 cannot be represented there and is refused.
pub fn valid_name_for(name: &std::ffi::OsStr, caps: &mounts::Caps) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let b = name.as_bytes();
    if b.is_empty()
        || b == b"."
        || b == b".."
        || b.len() > 255
        || b.contains(&b'/')
        || b.contains(&0)
    {
        return false;
    }
    if !caps.fat_names {
        return true;
    }
    let Some(s) = name.to_str() else { return false };
    !s.chars()
        .any(|c| c.is_control() || "<>:\"\\|?*".contains(c))
        && !s.ends_with(['.', ' '])
        && s.encode_utf16().count() <= 255
}

/// `valid_name`, plus the characters exFAT refuses when `dir` is under
/// /storage/roms.
pub fn valid_name_in(dir: &Path, name: &str) -> bool {
    valid_name(name)
        && !(lexical(dir).is_some_and(|d| d.starts_with("/storage/roms"))
            && name.chars().any(|c| "<>:\"\\|?*".contains(c)))
}
