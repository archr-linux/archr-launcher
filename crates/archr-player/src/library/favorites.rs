//! Favorites (F042): the songs marked with X, as 64-bit hashes of their
//! paths (FNV-1a over the path's bytes, so names that are not UTF-8 work
//! too), at most [`MAX_FAVORITES`]. Saved as one hex hash per line.
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub const MAX_FAVORITES: usize = 2048;
pub const FAVORITES_PATH: &str = "/storage/.config/arch-player/favorites.cfg";
/// A line is 16 hex digits and a newline; a file past this is cut.
const MAX_FILE_BYTES: u64 = (MAX_FAVORITES as u64 + 64) * 17;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Favorites {
    /// Sorted, no repeats.
    hashes: Vec<u64>,
}

/// The hash a path is kept as.
pub fn path_hash(path: &Path) -> u64 {
    path.as_os_str()
        .as_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

impl Favorites {
    /// The saved favorites; none when the file is missing or unreadable.
    /// Lines that are not hashes are skipped; at most [`MAX_FAVORITES`].
    pub fn load(p: &Path) -> Self {
        let mut text = String::new();
        let read = fs::File::open(p).and_then(|f| f.take(MAX_FILE_BYTES).read_to_string(&mut text));
        if let Err(e) = read {
            if e.kind() != io::ErrorKind::NotFound {
                log::warn!("favorites {}: {e}", p.display());
            }
            return Favorites::default();
        }
        let mut hashes: Vec<u64> = Vec::new();
        for line in text.lines() {
            if let Ok(h) = u64::from_str_radix(line.trim(), 16) {
                if let Err(at) = hashes.binary_search(&h) {
                    if hashes.len() >= MAX_FAVORITES {
                        break;
                    }
                    hashes.insert(at, h);
                }
            }
        }
        Favorites { hashes }
    }

    /// Marks or unmarks `path`; returns whether it is a favorite now. A
    /// full list refuses a new one (false).
    pub fn toggle(&mut self, path: &Path) -> bool {
        let h = path_hash(path);
        match self.hashes.binary_search(&h) {
            Ok(at) => {
                self.hashes.remove(at);
                false
            }
            Err(_) if self.hashes.len() >= MAX_FAVORITES => false,
            Err(at) => {
                self.hashes.insert(at, h);
                true
            }
        }
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.hashes.binary_search(&path_hash(path)).is_ok()
    }

    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }

    pub fn is_full(&self) -> bool {
        self.hashes.len() >= MAX_FAVORITES
    }

    /// Writes the list (a temp file renamed over the old one).
    pub fn save(&self, p: &Path) -> io::Result<()> {
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let write = || -> io::Result<()> {
            let mut out = io::BufWriter::new(fs::File::create(&tmp)?);
            for h in &self.hashes {
                writeln!(out, "{h:016x}")?;
            }
            out.flush()?;
            out.get_ref().sync_all()
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        fs::rename(&tmp, p)
    }
}
