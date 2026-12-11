//! Favourite stations (F086): `radio-favorites.tsv`, one `name\turl` per
//! line, at most [`MAX_FAVORITES`], as KPlayer's `radio_load_favorites` /
//! `radio_toggle_favorite`: the same file format, so a KPlayer file is
//! read as it is.
use super::{stream_url, Station};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

/// The most favourites kept (F086).
pub const MAX_FAVORITES: usize = 40;
/// The file's name in the player's data folder.
pub const FILE: &str = "radio-favorites.tsv";
/// Where it lives on the console (the player's data folder).
pub const PATH: &str = "/storage/.config/arch-player/radio-favorites.tsv";
/// The largest file read (40 lines of a long name and URL fit many times).
const FILE_LIMIT: u64 = 256 * 1024;

/// What [`RadioFavorites::toggle`] did (the screen's toast).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    Added,
    Removed,
    /// Already [`MAX_FAVORITES`]: nothing added.
    Full,
}

/// The favourites, in the order they were added.
#[derive(Debug, Default)]
pub struct RadioFavorites {
    /// (name, url); the url is the key.
    items: Vec<(String, String)>,
}

impl RadioFavorites {
    /// The favourites in `p`; a missing or unreadable file gives none, and
    /// a bad line (no tab, no name, a URL that is not http(s), a third
    /// field) is dropped alone.
    pub fn load(p: &Path) -> Self {
        let bytes = File::open(p)
            .and_then(|f| archr_io::read_bounded(&f, FILE_LIMIT))
            .unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let mut items: Vec<(String, String)> = Vec::new();
        for line in text.lines() {
            if items.len() >= MAX_FAVORITES {
                break;
            }
            let Some((name, url)) = line.split_once('\t') else {
                continue;
            };
            if name.is_empty() || url.contains('\t') {
                continue;
            }
            let Some(url) = stream_url(url) else {
                continue;
            };
            if !items.iter().any(|(_, u)| *u == url) {
                items.push((name.to_owned(), url));
            }
        }
        RadioFavorites { items }
    }

    /// Removes the station when it is a favourite (by URL), else adds it
    /// unless the list is full. Not saved: call [`RadioFavorites::save`].
    pub fn toggle(&mut self, s: &Station) -> Toggle {
        if let Some(i) = self.items.iter().position(|(_, u)| *u == s.url) {
            self.items.remove(i);
            return Toggle::Removed;
        }
        if self.items.len() >= MAX_FAVORITES {
            return Toggle::Full;
        }
        self.items.push((s.name.clone(), s.url.clone()));
        Toggle::Added
    }

    /// The first favourite's name (the home's Rádio Online card).
    pub fn first_name(&self) -> Option<&str> {
        self.items.first().map(|(name, _)| name.as_str())
    }

    pub fn contains(&self, url: &str) -> bool {
        self.items.iter().any(|(_, u)| u == url)
    }

    /// The Favoritas tab (codec "STREAM", as KPlayer's).
    pub fn stations(&self) -> Vec<Station> {
        self.items
            .iter()
            .map(|(name, url)| Station {
                uuid: None,
                name: name.clone(),
                url: url.clone(),
                tags: String::new(),
                country: String::new(),
                codec: "STREAM".into(),
                bitrate: 0,
                favicon: None,
            })
            .collect()
    }

    /// Writes `p` through a temporary file renamed over it. Tabs and line
    /// breaks in names become spaces; a station whose URL is not a
    /// playable http(s) one is left out.
    pub fn save(&self, p: &Path) -> io::Result<()> {
        let mut text = String::new();
        for (name, url) in &self.items {
            let Some(url) = stream_url(url) else {
                continue;
            };
            let name: String = name
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            if name.trim().is_empty() {
                continue;
            }
            text.push_str(&name);
            text.push('\t');
            text.push_str(&url);
            text.push('\n');
        }
        // The player's data folder may not exist yet (a first run).
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = p.with_extension("tsv.tmp");
        let written = File::create(&tmp)
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
            .and_then(|()| fs::rename(&tmp, p));
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written
    }
}
