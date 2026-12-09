//! The library index: one entry per media file, kept in
//! `/storage/.config/arch-player/library.json` between runs (KPlayer's
//! "vista automática em cache", S07), and the groupings the library
//! screens list (artists, albums, search).
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Where the index lives on the console.
pub const INDEX_PATH: &str = "/storage/.config/arch-player/library.json";
/// The file format; an unknown number is read as an empty index (a
/// rescan). Format 2 added genre and year.
const FORMAT: u32 = 2;
/// Format 1 lacks genre and year: its entries are shown at once and
/// marked with this mtime, which no file has, so the next scan reads
/// their tags again.
const OLD_FORMAT: u32 = 1;
const RETAG: i64 = i64::MIN;
/// An index larger than this is not ours (4096 entries are about 1 MB).
const MAX_FILE: u64 = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Audio,
    Video,
    Playlist,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Kept byte for byte, UTF-8 or not.
    #[serde(with = "path_bytes")]
    pub path: PathBuf,
    pub kind: MediaKind,
    pub size: u64,
    /// Modification time, nanoseconds since the epoch.
    pub mtime: i64,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    /// Whole seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<u32>,
    #[serde(default)]
    pub has_picture: bool,
    #[serde(default)]
    pub has_lyrics: bool,
}

impl Entry {
    /// The file name, lossy when it is not UTF-8.
    pub fn name(&self) -> std::borrow::Cow<'_, str> {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    }
}

/// One album as the Albums list shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlbumRef<'a> {
    /// As first seen; "" when the album's files name no artist.
    pub artist: &'a str,
    pub album: &'a str,
    pub tracks: usize,
    /// Index of the album's first entry (for its cover).
    pub first: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    pub entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct IndexFile {
    format: u32,
    entries: Vec<Entry>,
}

#[derive(Serialize)]
struct IndexFileRef<'a> {
    format: u32,
    entries: &'a [Entry],
}

/// Grouping key: trimmed and lower case, so "The Band", "the band " and
/// "THE BAND" are one artist.
fn key(s: &str) -> String {
    s.trim().to_lowercase()
}

fn named(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

impl Index {
    /// The saved index, or an empty one when it is missing, too large or
    /// unreadable (the next scan rebuilds it).
    pub fn load(path: &Path) -> Self {
        let read = || -> io::Result<IndexFile> {
            let mut text = Vec::new();
            fs::File::open(path)?
                .take(MAX_FILE + 1)
                .read_to_end(&mut text)?;
            if text.len() as u64 > MAX_FILE {
                return Err(io::Error::other("index too large"));
            }
            Ok(serde_json::from_slice(&text)?)
        };
        match read() {
            Ok(file) if file.format == FORMAT => Index {
                entries: file.entries,
            },
            Ok(mut file) if file.format == OLD_FORMAT => {
                for e in &mut file.entries {
                    e.mtime = RETAG;
                }
                Index {
                    entries: file.entries,
                }
            }
            Ok(_) => Index::default(),
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    log::warn!("library index {}: {e}", path.display());
                }
                Index::default()
            }
        }
    }

    /// Writes a temporary file next to `path` and renames it over, so a
    /// power cut leaves the old index or the new one, never half of one.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let write = || -> io::Result<()> {
            let mut out = io::BufWriter::new(fs::File::create(&tmp)?);
            serde_json::to_writer(
                &mut out,
                &IndexFileRef {
                    format: FORMAT,
                    entries: &self.entries,
                },
            )?;
            out.flush()?;
            out.get_ref().sync_all()
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        fs::rename(&tmp, path)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Artists (as first seen) with their number of files, by name.
    pub fn artists(&self) -> Vec<(&str, usize)> {
        let mut at: HashMap<String, usize> = HashMap::new();
        let mut out: Vec<(&str, usize)> = Vec::new();
        for artist in self.entries.iter().filter_map(|e| named(&e.artist)) {
            match at.entry(key(artist)) {
                std::collections::hash_map::Entry::Occupied(o) => out[*o.get()].1 += 1,
                std::collections::hash_map::Entry::Vacant(v) => {
                    v.insert(out.len());
                    out.push((artist, 1));
                }
            }
        }
        out.sort_by_cached_key(|(name, _)| key(name));
        out
    }

    /// Albums (artist and album as first seen), by album then artist.
    pub fn albums(&self) -> Vec<AlbumRef<'_>> {
        let mut at: HashMap<(String, String), usize> = HashMap::new();
        let mut out: Vec<AlbumRef<'_>> = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            let Some(album) = named(&e.album) else {
                continue;
            };
            let artist = named(&e.artist).unwrap_or("");
            match at.entry((key(artist), key(album))) {
                std::collections::hash_map::Entry::Occupied(o) => out[*o.get()].tracks += 1,
                std::collections::hash_map::Entry::Vacant(v) => {
                    v.insert(out.len());
                    out.push(AlbumRef {
                        artist,
                        album,
                        tracks: 1,
                        first: i,
                    });
                }
            }
        }
        out.sort_by_cached_key(|a| (key(a.album), key(a.artist)));
        out
    }

    /// The album's entries by track number (untracked last, by title).
    pub fn album_tracks(&self, artist: &str, album: &str) -> Vec<usize> {
        let (artist, album) = (key(artist), key(album));
        let mut out: Vec<usize> = (0..self.entries.len())
            .filter(|&i| {
                let e = &self.entries[i];
                named(&e.album).is_some_and(|a| key(a) == album)
                    && key(named(&e.artist).unwrap_or("")) == artist
            })
            .collect();
        out.sort_by_cached_key(|&i| {
            let e = &self.entries[i];
            (e.track.unwrap_or(u16::MAX), key(&e.title), i)
        });
        out
    }

    /// Entries whose file name, title, artist or album holds `needle`,
    /// case-insensitive, in index order. An empty needle matches all.
    pub fn search(&self, needle: &str) -> Vec<usize> {
        let needle = needle.trim().to_lowercase();
        if needle.is_empty() {
            return (0..self.entries.len()).collect();
        }
        let hit = |s: &str| s.to_lowercase().contains(&needle);
        (0..self.entries.len())
            .filter(|&i| {
                let e = &self.entries[i];
                hit(&e.name())
                    || hit(&e.title)
                    || e.artist.as_deref().is_some_and(hit)
                    || e.album.as_deref().is_some_and(hit)
            })
            .collect()
    }
}

/// A path as a JSON string when it is UTF-8, as an array of bytes when it
/// is not (serde's own `PathBuf` refuses those).
mod path_bytes {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};

    pub fn serialize<S: Serializer>(path: &Path, s: S) -> Result<S::Ok, S::Error> {
        match path.to_str() {
            Some(text) => s.serialize_str(text),
            None => s.collect_seq(path.as_os_str().as_bytes()),
        }
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Repr {
        Text(String),
        Bytes(Vec<u8>),
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<PathBuf, D::Error> {
        Ok(match Repr::deserialize(d)? {
            Repr::Text(t) => PathBuf::from(t),
            Repr::Bytes(b) => PathBuf::from(OsString::from_vec(b)),
        })
    }
}
