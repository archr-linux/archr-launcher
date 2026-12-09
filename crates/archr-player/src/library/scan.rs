//! The background media scan (F032, F033): KPlayer's seven roots, down to
//! depth 8, media files of 50 KB or more, at most 4096 entries. Hidden
//! names are skipped; symlinks are followed, but a directory is entered
//! once (by device and inode), so loops and roots that alias each other
//! (`/roms` -> `/storage/roms`) cost nothing.
use super::index::{Entry, Index, MediaKind};
use super::tags::{read_tags, Tags};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// KPlayer's roots (`storage.h:15-24`, paridade.md S07) on Arch R.
pub const ROOTS: [&str; 7] = [
    "/storage/roms/bgmusic",
    "/storage/roms/music",
    "/storage/roms/videos",
    "/roms/bgmusic",
    "/roms2/bgmusic",
    "/roms/videos",
    "/roms2/videos",
];
/// A root is depth 0; files in a directory at depth 8 are listed, its
/// subdirectories are not entered.
pub const MAX_DEPTH: usize = 8;
/// Smaller media files are skipped (playlists are text, they are not).
pub const MIN_BYTES: u64 = 50 * 1024;
pub const MAX_ITEMS: usize = 4096;
pub const AUDIO: [&str; 7] = ["mp3", "flac", "ogg", "wav", "m4a", "aac", "opus"];
pub const VIDEO: [&str; 11] = [
    "mp4", "mkv", "avi", "mov", "webm", "m4v", "mpg", "mpeg", "ts", "flv", "wmv",
];
pub const PLAYLIST: [&str; 2] = ["m3u", "m3u8"];

/// The kind of a file by its extension, any case.
pub fn kind_of(path: &Path) -> Option<MediaKind> {
    let ext = path.extension()?.as_bytes();
    let is = |list: &[&str]| list.iter().any(|e| ext.eq_ignore_ascii_case(e.as_bytes()));
    if is(&AUDIO) {
        Some(MediaKind::Audio)
    } else if is(&VIDEO) {
        Some(MediaKind::Video)
    } else if is(&PLAYLIST) {
        Some(MediaKind::Playlist)
    } else {
        None
    }
}

/// Scans `roots` with lofty; see [`scan_with`].
pub fn scan(roots: &[PathBuf], previous: &Index, stop: &AtomicBool) -> Index {
    scan_with(roots, previous, stop, &mut read_tags)
}

/// Scans `roots`, reading tags with `read` only for files that are new or
/// changed (path, size and mtime differ from `previous`). When `stop` is
/// set the scan gives up and returns `previous` as it was.
pub fn scan_with(
    roots: &[PathBuf],
    previous: &Index,
    stop: &AtomicBool,
    read: &mut dyn FnMut(&Path) -> Tags,
) -> Index {
    let known: HashMap<&Path, &Entry> = previous
        .entries
        .iter()
        .map(|e| (e.path.as_path(), e))
        .collect();
    let mut seen_dirs: HashSet<(u64, u64)> = HashSet::new();
    let mut seen_files: HashSet<(u64, u64)> = HashSet::new();
    let mut entries: Vec<Entry> = Vec::new();
    // Depth first, in name order, with an explicit stack.
    let mut stack: Vec<(PathBuf, usize)> = roots.iter().rev().map(|r| (r.clone(), 0)).collect();
    'dirs: while let Some((dir, depth)) = stack.pop() {
        if stop.load(Ordering::Relaxed) {
            return previous.clone();
        }
        let Ok(meta) = fs::metadata(&dir) else {
            continue;
        };
        if !meta.is_dir() || !seen_dirs.insert((meta.dev(), meta.ino())) {
            continue;
        }
        let Ok(list) = fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<(OsString, Option<fs::FileType>)> = list
            .filter_map(Result::ok)
            .filter(|d| !d.file_name().as_bytes().starts_with(b"."))
            .map(|d| (d.file_name(), d.file_type().ok()))
            .collect();
        names.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut subdirs = Vec::new();
        for (name, ty) in names {
            let path = dir.join(&name);
            let kind = kind_of(&path);
            let is_dir = match ty {
                Some(t) if t.is_dir() => true,
                Some(t) if t.is_file() => false,
                // A symlink or an unknown type: only stat what could matter.
                _ if kind.is_none() && depth < MAX_DEPTH => {
                    fs::metadata(&path).is_ok_and(|m| m.is_dir())
                }
                _ => false,
            };
            if is_dir {
                if depth < MAX_DEPTH {
                    subdirs.push(path);
                }
                continue;
            }
            let Some(kind) = kind else {
                continue;
            };
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            if !meta.is_file() || (kind != MediaKind::Playlist && meta.len() < MIN_BYTES) {
                continue;
            }
            if !seen_files.insert((meta.dev(), meta.ino())) {
                continue;
            }
            let mtime = meta.mtime().saturating_mul(1_000_000_000) + meta.mtime_nsec();
            let entry = match known.get(path.as_path()) {
                Some(old) if old.size == meta.len() && old.mtime == mtime && old.kind == kind => {
                    (*old).clone()
                }
                _ => {
                    if stop.load(Ordering::Relaxed) {
                        return previous.clone();
                    }
                    let tags = if kind == MediaKind::Playlist {
                        Tags::from_name(&path)
                    } else {
                        read(&path)
                    };
                    Entry {
                        path,
                        kind,
                        size: meta.len(),
                        mtime,
                        title: tags.title,
                        artist: tags.artist,
                        album: tags.album,
                        track: tags.track,
                        genre: tags.genre,
                        year: tags.year,
                        duration: tags.duration,
                        has_picture: tags.has_picture,
                        has_lyrics: tags.has_lyrics,
                    }
                }
            };
            entries.push(entry);
            if entries.len() >= MAX_ITEMS {
                break 'dirs;
            }
        }
        stack.extend(subdirs.into_iter().rev().map(|d| (d, depth + 1)));
    }
    Index { entries }
}
