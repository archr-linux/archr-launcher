//! `preferences.json`: the player's choices that are not playback
//! settings (those are `settings.rs`, KPlayer's `settings.cfg`). Created
//! with the home's layout (F154); the notices, the 18+ gate, the switches
//! and the first run add their fields, each with `serde(default)`, so an
//! older file still loads.
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const PREFS_PATH: &str = "/storage/.config/arch-player/preferences.json";
/// The largest file read; a bigger one is not ours.
pub const PREFS_LIMIT: u64 = 64 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// F154: the weather card on top and the player at the bottom (S06b).
    pub home_inverted: bool,
    /// F004: the version of the Rádio Online notice accepted (S03a); 0 is
    /// never. Asked again when it is not
    /// [`crate::screens::notices::NOTICE_VERSION`].
    pub notice_radio: u32,
    /// F004: the same for the IPTV notice (S03b).
    pub notice_iptv: u32,
}

impl Prefs {
    /// The file, or the defaults when it is missing, too big, truncated or
    /// not ours (nothing accepted, nothing unlocked).
    pub fn load(p: &Path) -> Self {
        let read = fs::File::open(p).and_then(|f| {
            let mut text = Vec::new();
            f.take(PREFS_LIMIT + 1).read_to_end(&mut text)?;
            Ok(text)
        });
        let Ok(text) = read else {
            return Self::default();
        };
        if text.len() as u64 > PREFS_LIMIT {
            log::warn!("Arch Player: {} too big, ignored", p.display());
            return Self::default();
        }
        serde_json::from_slice(&text).unwrap_or_else(|e| {
            log::warn!("Arch Player: {}: {e}", p.display());
            Self::default()
        })
    }

    /// Writes the file: a temp file beside it, renamed over the old one,
    /// so a power cut leaves the old file or the new one, never half.
    pub fn save(&self, p: &Path) -> io::Result<()> {
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let write = || -> io::Result<()> {
            let mut out = fs::File::create(&tmp)?;
            let text = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
            out.write_all(&text)?;
            out.write_all(b"\n")?;
            out.sync_all()
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        fs::rename(&tmp, p)
    }
}
