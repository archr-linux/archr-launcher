//! Saved playlists (F028, F043; KPlayer's `playlists.h`): `.m3u` files in
//! one folder, `/storage/roms/music/playlists`, visible from the PC share.
//! A list is `#EXTM3U` and, per song, `#EXTINF:-1,<artist - title>` and
//! its path: relative to the list for songs under the music folder (the
//! list still works when the card is read on a PC), absolute otherwise.
//!
//! Reading follows KPlayer's `load_local_playlist` (F044): local paths only
//! (no `://`), audio only, at most 1 MiB of text and [`MAX_QUEUE`] songs,
//! relative paths resolved from the list's folder. Songs that are gone stay
//! in the list ([`missing`]); the daemon skips them when it gets there.
//!
//! Writing never leaves the folder: the name loses path separators and
//! control characters, the file is written beside the target under a
//! fresh name and renamed over it (a list is whole or as it was), and
//! nothing is followed through a symbolic link.
use archr_player_proto::{Item, MAX_QUEUE};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

/// Where playlists live.
pub const DIR: &str = "/storage/roms/music/playlists";
/// The most text read from one list (KPlayer: 1 MiB).
pub const MAX_BYTES: u64 = 1024 * 1024;
/// The most lists S21 shows.
pub const MAX_LISTS: usize = 256;
/// The longest file name written, extension included (bytes).
const MAX_NAME: usize = 96;

/// [`DIR`] (the screens use `Cx::at(DIR)`, which honours the fixture root).
pub fn dir() -> PathBuf {
    PathBuf::from(DIR)
}

/// Saves `items` as `<name>.m3u` in [`dir`].
pub fn save(name: &str, items: &[Item]) -> io::Result<PathBuf> {
    save_in(&dir(), name, items)
}

/// `name` as a file name: no path separators, no characters a PC share
/// refuses, no control characters, no dots or dashes at the ends, at
/// most [`MAX_NAME`] bytes with `.m3u`. None when nothing is left.
pub fn file_name(name: &str) -> Option<String> {
    let mapped: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c => c,
        })
        .collect();
    let trimmed = mapped.trim_matches(|c: char| c == '.' || c == '-' || c.is_whitespace());
    let mut out = String::with_capacity(trimmed.len().min(MAX_NAME));
    for c in trimmed.chars() {
        if out.len() + c.len_utf8() > MAX_NAME - ".m3u".len() {
            break;
        }
        out.push(c);
    }
    let out = out.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    (!out.is_empty()).then(|| format!("{out}.m3u"))
}

/// One line of text: control characters (a newline would end the entry)
/// become spaces.
fn one_line(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// `path` lexically, `.` and `..` resolved (no link is followed); `..`
/// above the root stays at the root.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// How `song` is written in a list in `dir`: relative when it lies under
/// the music folder (the list's parent), absolute otherwise.
fn written(dir: &Path, song: &Path) -> String {
    let song = normalize(song);
    if let Some(music) = dir.parent() {
        if let Ok(rest) = song.strip_prefix(music) {
            if !rest.as_os_str().is_empty() {
                return Path::new("..").join(rest).to_string_lossy().into_owned();
            }
        }
    }
    song.to_string_lossy().into_owned()
}

/// `dir` itself must be a folder, never a link to one.
fn check_dir(dir: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the playlists folder is not a plain folder",
        ));
    }
    Ok(())
}

/// Saves `items` (at most [`MAX_QUEUE`]) as `<name>.m3u` in `dir`, creating
/// the folder; a list of that name is replaced. Songs whose path cannot be
/// one line of a list (a newline in it) are left out.
pub fn save_in(dir: &Path, name: &str, items: &[Item]) -> io::Result<PathBuf> {
    let file = file_name(name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty playlist name"))?;
    std::fs::create_dir_all(dir)?;
    check_dir(dir)?;
    let mut text = String::from("#EXTM3U\n");
    for item in items
        .iter()
        .filter(|i| !i.path.is_empty() && !i.path.contains(['\n', '\r']))
        .take(MAX_QUEUE)
    {
        let path = Path::new(&item.path);
        let title = item.title.as_deref().map(one_line).unwrap_or_else(|| {
            path.file_stem()
                .map(|s| one_line(&s.to_string_lossy()))
                .unwrap_or_default()
        });
        let label = match item.artist.as_deref().map(one_line) {
            Some(artist) if !artist.is_empty() => format!("{artist} - {title}"),
            _ => title,
        };
        text.push_str("#EXTINF:-1,");
        text.push_str(&label);
        text.push('\n');
        text.push_str(&written(dir, path));
        text.push('\n');
    }
    let target = dir.join(&file);
    let temp = dir.join(format!(".{file}.{}.tmp", std::process::id()));
    let result = (|| {
        // create_new: an existing name (a link left there) is never opened.
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        // rename replaces a link at the target, never what it points to.
        std::fs::rename(&temp, &target)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok(target)
}

/// The songs of the list at `path` (F044): local audio paths, relative
/// ones from the list's folder, at most [`MAX_QUEUE`]; `#EXTINF` names the
/// song on the next line ("artist - title"). Missing songs are kept.
pub fn load(path: &Path) -> io::Result<Vec<Item>> {
    Ok(load_timed(path)?.into_iter().map(|(i, _)| i).collect())
}

/// [`load`], with each song's length when its `#EXTINF` gives one (S21's
/// total for songs the library does not know).
pub fn load_timed(path: &Path) -> io::Result<Vec<(Item, Option<u32>)>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let dir = path.parent().unwrap_or(Path::new("/"));
    let mut items = Vec::new();
    let mut label: Option<(Option<u32>, String)> = None;
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            label = info.split_once(',').map(|(secs, l)| {
                let secs = secs.trim().parse::<i64>().ok().filter(|s| *s > 0);
                (
                    secs.and_then(|s| u32::try_from(s).ok()),
                    l.trim().to_owned(),
                )
            });
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let this = label.take();
        if line.contains("://") {
            continue;
        }
        let song = Path::new(line);
        let song = normalize(&if song.is_absolute() {
            song.to_path_buf()
        } else {
            dir.join(song)
        });
        if crate::library::kind_of(&song) != Some(crate::library::MediaKind::Audio) {
            continue;
        }
        let (secs, label) = match this {
            Some((secs, l)) => (secs, Some(l).filter(|l| !l.is_empty())),
            None => (None, None),
        };
        let (artist, title) = match label {
            Some(l) => match l.split_once(" - ") {
                Some((a, t)) if !a.trim().is_empty() && !t.trim().is_empty() => {
                    (Some(a.trim().to_owned()), Some(t.trim().to_owned()))
                }
                _ => (None, Some(l)),
            },
            None => (None, None),
        };
        let item = Item {
            path: song.to_string_lossy().into_owned(),
            title,
            artist,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        };
        items.push((item, secs));
        if items.len() >= MAX_QUEUE {
            break;
        }
    }
    Ok(items)
}

/// The stations of a radio list (S21's radio row, plan 2 Task 14's
/// ruling): Some when every entry of the list at `path` is an http(s)
/// stream URL, each with the `#EXTINF` name before it; None for a list
/// with a song, a path or any other line, or with no entry. At most
/// [`MAX_QUEUE`] stations.
pub fn stations(path: &Path) -> Option<Vec<Item>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut items = Vec::new();
    let mut label: Option<String> = None;
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            label = info
                .split_once(',')
                .map(|(_, l)| crate::radio::clean_text(l))
                .filter(|l| !l.is_empty());
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let url = crate::radio::stream_url(line)?;
        if items.len() < MAX_QUEUE {
            items.push(Item {
                path: url,
                title: label.take(),
                artist: None,
                album: None,
                headers: Vec::new(),
                variants: Vec::new(),
            });
        }
    }
    (!items.is_empty()).then_some(items)
}

/// Whether the song of `item` is gone (deleted, card or stick removed).
pub fn missing(item: &Item) -> bool {
    !Path::new(&item.path).is_file()
}

/// The lists in [`dir`].
pub fn list() -> Vec<PathBuf> {
    list_in(&dir())
}

/// Whether `name` is a list's file name (`.m3u`, `.m3u8`, not hidden).
fn is_list_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.starts_with('.') && (lower.ends_with(".m3u") || lower.ends_with(".m3u8"))
}

/// The lists in `dir`, newest first (then by name, accents folded), at
/// most [`MAX_LISTS`]: plain files only (no link, no folder, nothing
/// hidden).
pub fn list_in(dir: &Path) -> Vec<PathBuf> {
    if check_dir(dir).is_err() {
        return Vec::new();
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut lists: Vec<(std::cmp::Reverse<std::time::SystemTime>, String, PathBuf)> = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_list_name(&name) || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        lists.push((
            std::cmp::Reverse(mtime),
            crate::screens::ui::fold(&name),
            entry.path(),
        ));
        // A folder of thousands of lists is read no further.
        if lists.len() >= MAX_LISTS * 4 {
            break;
        }
    }
    lists.sort();
    lists.truncate(MAX_LISTS);
    lists.into_iter().map(|(_, _, p)| p).collect()
}

/// Deletes the list at `path` from [`dir`].
pub fn delete(path: &Path) -> io::Result<()> {
    delete_in(&dir(), path)
}

/// Deletes the list at `path`, which must be a plain list file right in
/// `dir` (no `..`, no link); anything else is refused.
pub fn delete_in(dir: &Path, path: &Path) -> io::Result<()> {
    let refuse = || io::Error::new(io::ErrorKind::PermissionDenied, "not a saved playlist");
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(refuse)?;
    if path.parent() != Some(dir)
        || path.components().any(|c| c == Component::ParentDir)
        || !is_list_name(&name)
    {
        return Err(refuse());
    }
    check_dir(dir)?;
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() {
        return Err(refuse());
    }
    std::fs::remove_file(path)
}
