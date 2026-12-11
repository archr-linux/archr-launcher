//! IPTV favourites (F098): `iptv-favorites.cfg`, one URL per line, at
//! most [`MAX_FAVORITES`], as KPlayer's `iptv_fav_load` / `iptv_fav_save`
//! / `iptv_fav_toggle_url` (the same format, so a KPlayer file is read as
//! it is). Pinned at the top of a group's list by
//! [`super::channels_of`]. An adult channel favourited while the +18
//! section was open stays in the file but is shown nowhere else.
pub use crate::radio::favorites::Toggle;
use crate::radio::stream_url;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

/// The most favourites kept (F098).
pub const MAX_FAVORITES: usize = 128;
/// The file's name in the player's data folder.
pub const FILE: &str = "iptv-favorites.cfg";
/// Where it lives on the console.
pub const PATH: &str = "/storage/.config/arch-player/iptv-favorites.cfg";
/// The longest URL kept.
const MAX_URL: usize = 2048;
/// The largest file read (128 long URLs fit).
const FILE_LIMIT: u64 = 512 * 1024;

/// The favourites' URLs, in the order they were added.
#[derive(Debug, Default)]
pub struct IptvFavorites {
    urls: Vec<String>,
}

fn playable(url: &str) -> Option<String> {
    stream_url(url).filter(|u| u.len() <= MAX_URL)
}

impl IptvFavorites {
    /// The favourites in `p`; a missing or unreadable file gives none,
    /// and a bad line (empty, not an http(s) URL, a repeat) is dropped
    /// alone.
    pub fn load(p: &Path) -> Self {
        let bytes = File::open(p)
            .and_then(|f| archr_io::read_bounded(&f, FILE_LIMIT))
            .unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let mut urls: Vec<String> = Vec::new();
        for line in text.lines() {
            if urls.len() >= MAX_FAVORITES {
                break;
            }
            if let Some(url) = playable(line) {
                if !urls.contains(&url) {
                    urls.push(url);
                }
            }
        }
        IptvFavorites { urls }
    }

    /// Removes `url` when it is a favourite, else adds it unless the list
    /// is full or it is not a playable http(s) URL (then `Full`: nothing
    /// added). Not saved: call [`IptvFavorites::save`].
    pub fn toggle(&mut self, url: &str) -> Toggle {
        if let Some(i) = self.urls.iter().position(|u| u == url) {
            self.urls.remove(i);
            return Toggle::Removed;
        }
        match playable(url) {
            Some(url) if self.urls.len() < MAX_FAVORITES => {
                self.urls.push(url);
                Toggle::Added
            }
            _ => Toggle::Full,
        }
    }

    pub fn contains(&self, url: &str) -> bool {
        self.urls.iter().any(|u| u == url)
    }

    pub fn len(&self) -> usize {
        self.urls.len()
    }

    pub fn is_empty(&self) -> bool {
        self.urls.is_empty()
    }

    /// Writes `p` through a temporary file renamed over it, making the
    /// data folder when missing (a first run).
    pub fn save(&self, p: &Path) -> io::Result<()> {
        let mut text = String::new();
        for url in &self.urls {
            text.push_str(url);
            text.push('\n');
        }
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = p.with_extension("cfg.tmp");
        let written = File::create(&tmp)
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
            .and_then(|()| fs::rename(&tmp, p));
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written
    }
}
