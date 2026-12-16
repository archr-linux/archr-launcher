//! Backup and restore of the player's own choices (S20, F145): a `.zip` of
//! the settings files and the music playlists the user made, under
//! [`BACKUP_DIR`].
//!
//! No secret goes in: not the service keys, the Tuya tokens, Spotify's
//! credentials and data, the caches, and not the 18+ PIN and unlock state
//! out of `preferences.json` ([`NEVER`] names what is refused by name, the
//! `adult` block is cut from the preferences by content). A restore writes
//! only names this module knows, each through a temporary file renamed
//! over the old one, takes nothing from the archive's paths, reads a
//! bounded number of bounded entries, refuses the whole archive when one
//! entry is not ours, and keeps the console's own `adult` block: what the
//! backup does not hold is never overwritten.
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const BACKUP_DIR: &str = "/storage/roms/backups/archer-player";
/// The files of the player's folder (`/storage/.config/arch-player`).
pub const BACKUP_FILES: [&str; 8] = [
    "preferences.json",
    "settings.json",
    "favorites.cfg",
    "radio-favorites.tsv",
    "radio-panel.json",
    "resume.json",
    "weather.json",
    "tuya-panel.json",
];
/// Folders under `/storage/roms`: list files only, one level. The IPTV and
/// radio source lists (`iptv`, `radios`) and the IPTV favourites are not
/// here: their URLs often carry the user's login, and the lists live with
/// the user's own files, copied with them.
pub const BACKUP_DIRS: [&str; 1] = ["music/playlists"];
pub const LIST_EXT: [&str; 7] = ["m3u", "m3u8", "pls", "xspf", "asx", "tsv", "txt"];
/// Never in an archive, by name (none is in [`BACKUP_FILES`]; the check is
/// the belt over the braces).
pub const NEVER: [&str; 4] = ["keys.json", "tuya.json", "spotify", "cache"];
pub const MAX_RESTORE_ENTRIES: usize = 512;
pub const MAX_RESTORE_BYTES: u64 = 20 * 1024 * 1024;
/// One entry: a settings file is a few KiB, a list a few hundred.
const MAX_ENTRY_BYTES: u64 = 8 * 1024 * 1024;
const PREFIX: &str = "archer-player-";
const SUFFIX: &str = ".zip";
const PREFS: &str = "preferences.json";
const RADIO_FAVORITES: &str = "radio-favorites.tsv";
/// The block of `preferences.json` that holds the PIN and the unlock.
const ADULT: &str = "adult";

#[derive(Debug)]
pub enum RestoreError {
    /// The archive holds nothing of ours.
    None,
    TooMany,
    TooBig,
    /// An entry that is not one of the player's files (the archive is
    /// refused whole): its name.
    Outside(String),
    /// Not a zip, an entry that does not read, a settings file that is not
    /// JSON, a repeated name.
    Corrupt,
    Io(String),
}

impl std::fmt::Display for RestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RestoreError::None => f.write_str("nothing to restore"),
            RestoreError::TooMany => f.write_str("too many files"),
            RestoreError::TooBig => f.write_str("too big"),
            RestoreError::Outside(n) => write!(f, "not a backup of the player: {n}"),
            RestoreError::Corrupt => f.write_str("damaged file"),
            RestoreError::Io(e) => f.write_str(e),
        }
    }
}

/// Where an archive entry goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// The player's folder.
    Config,
    /// Under the roms folder.
    Roms,
}

/// A list file's own name: one component, not hidden, a list extension, no
/// character exFAT or a path would take as more than a name.
fn list_name_ok(name: &str) -> bool {
    let bad = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    !name.is_empty()
        && name.len() <= 180
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.chars().any(bad)
        && name.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.is_empty() && LIST_EXT.iter().any(|e| ext.eq_ignore_ascii_case(e))
        })
}

/// Whether `entry` is one of the names a backup holds, and where it goes.
fn place(entry: &str) -> Option<Place> {
    if entry.split('/').any(|part| NEVER.contains(&part)) {
        return None;
    }
    if BACKUP_FILES.contains(&entry) {
        return Some(Place::Config);
    }
    BACKUP_DIRS
        .iter()
        .find_map(|dir| entry.strip_prefix(dir)?.strip_prefix('/'))
        .filter(|name| list_name_ok(name))
        .map(|_| Place::Roms)
}

fn destination(entry: &str, cfg: &Path, roms: &Path) -> Option<PathBuf> {
    Some(match place(entry)? {
        Place::Config => cfg.join(entry),
        Place::Roms => roms.join(entry),
    })
}

/// A regular file (not a link) read whole, or None when it is missing, a
/// link, or over `limit`.
fn read_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// Whether `text` holds a URL that carries a login: user info
/// (`user:pass@host`) or a query string (`?token=`, `?username=`). A login
/// kept in the path (`/user/pass/id`) cannot be told from a path; that is
/// why the lists that hold such URLs are not part of a backup at all.
pub fn has_login_url(text: &str) -> bool {
    text.match_indices("://").any(|(at, _)| {
        let url: String = text[at + 3..]
            .chars()
            .take_while(|c| !c.is_whitespace() && !"\"'<>\\".contains(*c))
            .collect();
        let authority = url.split(['/', '?', '#']).next().unwrap_or("");
        authority.contains('@') || url.contains('?')
    })
}

/// `radio-favorites.tsv` without the lines whose URL carries a login.
fn clean_radio_favorites(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    for line in text.split_inclusive('\n').filter(|l| !has_login_url(l)) {
        out.push_str(line);
    }
    out.into_bytes()
}

/// `preferences.json` without the 18+ block (PIN, unlock, attempts), as
/// JSON; None when it does not read as an object.
fn prefs_without_adult(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    v.as_object_mut()?.remove(ADULT);
    let mut out = serde_json::to_vec_pretty(&v).ok()?;
    out.push(b'\n');
    Some(out)
}

/// `archer-player-AAAAMMDD-HHMMSS.zip` in local time.
fn file_name(now: SystemTime) -> String {
    let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match archr_ui::status::local_time(secs) {
        Some(t) => format!(
            "{PREFIX}{:04}{:02}{:02}-{:02}{:02}{:02}{SUFFIX}",
            t.tm_year + 1900,
            t.tm_mon + 1,
            t.tm_mday,
            t.tm_hour,
            t.tm_min,
            t.tm_sec
        ),
        None => format!("{PREFIX}{secs}{SUFFIX}"),
    }
}

/// Writes the archive into `out` (made if missing) as a part file renamed
/// at the end; the path of the finished file. `cfg` is the player's folder,
/// `roms` the roms folder. A file that is not there is left out.
pub fn create(cfg: &Path, roms: &Path, out: &Path, now: SystemTime) -> io::Result<PathBuf> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total = 0u64;
    let mut add = |name: String, bytes: Vec<u8>| {
        // What is made must be restorable: the restore's own bounds.
        if entries.len() < MAX_RESTORE_ENTRIES && total + bytes.len() as u64 <= MAX_RESTORE_BYTES {
            total += bytes.len() as u64;
            entries.push((name, bytes));
        }
    };
    for name in BACKUP_FILES {
        let Some(bytes) = read_file(&cfg.join(name), MAX_ENTRY_BYTES) else {
            continue;
        };
        let bytes = match name {
            PREFS => match prefs_without_adult(&bytes) {
                Some(b) => b,
                None => continue,
            },
            RADIO_FAVORITES => clean_radio_favorites(&bytes),
            _ => bytes,
        };
        // A file that holds a login URL stays out whole.
        if name != RADIO_FAVORITES && has_login_url(&String::from_utf8_lossy(&bytes)) {
            continue;
        }
        add(name.to_owned(), bytes);
    }
    for dir in BACKUP_DIRS {
        let Ok(read) = fs::read_dir(roms.join(dir)) else {
            continue;
        };
        let mut names: Vec<String> = read
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| place(&format!("{dir}/{n}")).is_some())
            .collect();
        names.sort();
        for name in names {
            if let Some(bytes) = read_file(&roms.join(dir).join(&name), MAX_ENTRY_BYTES)
                .filter(|b| !has_login_url(&String::from_utf8_lossy(b)))
            {
                add(format!("{dir}/{name}"), bytes);
            }
        }
    }
    fs::create_dir_all(out)?;
    let dest = out.join(file_name(now));
    let mut part = dest.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let _ = fs::remove_file(&part);
    let written = (|| -> io::Result<()> {
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in &entries {
            zip.start_file(name.as_str(), options)
                .map_err(io::Error::other)?;
            zip.write_all(bytes)?;
        }
        let file = zip.finish().map_err(io::Error::other)?;
        file.sync_all()
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    if let Err(e) = fs::rename(&part, &dest) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    Ok(dest)
}

/// Whether `name` is a backup file's name (`archer-player-AAAAMMDD-HHMMSS.zip`).
fn is_backup_name(name: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix(PREFIX)
        .and_then(|n| n.strip_suffix(SUFFIX))
    else {
        return false;
    };
    stamp.len() == 15
        && stamp.bytes().enumerate().all(|(i, b)| {
            if i == 8 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// The newest backup in `out` (the names sort by time).
pub fn latest(out: &Path) -> Option<PathBuf> {
    fs::read_dir(out)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_backup_name(n))
        .max()
        .map(|n| out.join(n))
}

/// The date and time a backup's name says: `(year, month, day, hour,
/// minute)`.
pub fn stamp_of(path: &Path) -> Option<(u32, u32, u32, u32, u32)> {
    let name = path.file_name()?.to_str()?;
    if !is_backup_name(name) {
        return None;
    }
    let s = &name[PREFIX.len()..];
    let n = |a: usize, b: usize| s[a..b].parse::<u32>().ok();
    Some((n(0, 4)?, n(4, 6)?, n(6, 8)?, n(9, 11)?, n(11, 13)?))
}

fn io_err(e: &io::Error) -> RestoreError {
    RestoreError::Io(e.kind().to_string())
}

/// One entry after every check.
struct Entry {
    name: String,
    bytes: Vec<u8>,
}

/// Reads and judges the whole archive; nothing is written here.
fn read_entries(zip: &Path) -> Result<Vec<Entry>, RestoreError> {
    let file = File::open(zip).map_err(|e| io_err(&e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| match e {
        zip::result::ZipError::Io(e) => io_err(&e),
        _ => RestoreError::Corrupt,
    })?;
    if archive.len() > MAX_RESTORE_ENTRIES {
        return Err(RestoreError::TooMany);
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|_| RestoreError::Corrupt)?;
        let name = entry.name().to_owned();
        let link = entry
            .unix_mode()
            .is_some_and(|m| m & 0o170_000 == 0o120_000);
        if link {
            return Err(RestoreError::Outside(name));
        }
        if entry.is_dir() {
            // The folders of a zip made by hand: nothing to write.
            if BACKUP_DIRS.contains(&name.trim_end_matches('/')) {
                continue;
            }
            return Err(RestoreError::Outside(name));
        }
        if place(&name).is_none() {
            return Err(RestoreError::Outside(name));
        }
        if entries.iter().any(|e| e.name == name) {
            return Err(RestoreError::Corrupt);
        }
        // What the header says is not believed: the bytes are counted.
        if entry.size() > MAX_ENTRY_BYTES || total + entry.size() > MAX_RESTORE_BYTES {
            return Err(RestoreError::TooBig);
        }
        let mut bytes = Vec::new();
        let room = (MAX_RESTORE_BYTES - total).min(MAX_ENTRY_BYTES);
        (&mut entry)
            .take(room + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| RestoreError::Corrupt)?;
        if bytes.len() as u64 > room {
            return Err(RestoreError::TooBig);
        }
        total += bytes.len() as u64;
        if name.ends_with(".json") && serde_json::from_slice::<serde_json::Value>(&bytes).is_err() {
            return Err(RestoreError::Corrupt);
        }
        entries.push(Entry { name, bytes });
    }
    if entries.is_empty() {
        return Err(RestoreError::None);
    }
    Ok(entries)
}

/// `preferences.json` as it will be written: the archive's choices over the
/// console's own 18+ block (PIN, unlock, attempts) that the archive never
/// holds and whatever it carries of its own is dropped. The result must
/// read as the app's preferences.
fn merged_prefs(archive: &[u8], current: &Path) -> Result<Vec<u8>, RestoreError> {
    let mut v: serde_json::Value =
        serde_json::from_slice(archive).map_err(|_| RestoreError::Corrupt)?;
    let object = v.as_object_mut().ok_or(RestoreError::Corrupt)?;
    object.remove(ADULT);
    // The archive's part must read as preferences on its own; the console's
    // 18+ block is kept as it is, read or not.
    serde_json::from_value::<crate::prefs::Prefs>(v.clone()).map_err(|_| RestoreError::Corrupt)?;
    let object = v.as_object_mut().ok_or(RestoreError::Corrupt)?;
    let mine = read_file(current, MAX_ENTRY_BYTES)
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|mut v| v.as_object_mut()?.remove(ADULT));
    if let Some(adult) = mine {
        object.insert(ADULT.to_owned(), adult);
    }
    let mut out = serde_json::to_vec_pretty(&v).map_err(|_| RestoreError::Corrupt)?;
    out.push(b'\n');
    Ok(out)
}

/// A temporary file beside `dest`, synced, renamed over it.
fn write_atomic(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = dest
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    fs::create_dir_all(dir)?;
    let name = dest
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(".restore");
    let tmp = dir.join(tmp_name);
    // A leftover (or a link someone put there) goes; create_new then never
    // follows one.
    let _ = fs::remove_file(&tmp);
    let write = || -> io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()
    };
    if let Err(e) = write().and_then(|()| fs::rename(&tmp, dest)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Puts the archive's files back: how many were written. The whole archive
/// is judged before the first byte is written.
pub fn restore(zip: &Path, cfg: &Path, roms: &Path) -> Result<u32, RestoreError> {
    let entries = read_entries(zip)?;
    // Every destination and the merged preferences first, so nothing is
    // written when one of them cannot be had.
    let mut jobs: Vec<(PathBuf, Vec<u8>)> = Vec::with_capacity(entries.len());
    for e in entries {
        let dest = destination(&e.name, cfg, roms).ok_or(RestoreError::Corrupt)?;
        let bytes = if e.name == PREFS {
            merged_prefs(&e.bytes, &dest)?
        } else {
            e.bytes
        };
        jobs.push((dest, bytes));
    }
    let mut done = 0;
    for (dest, bytes) in &jobs {
        write_atomic(dest, bytes).map_err(|e| io_err(&e))?;
        done += 1;
    }
    Ok(done)
}
