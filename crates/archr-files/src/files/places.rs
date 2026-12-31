//! Places (shortcuts and storages), favorites, recents, sort and the saved
//! state of the file manager. Pure data: nothing here touches the disk except
//! `State::load`/`save` and `storages` (through the injected free/total
//! function), so callers run those on a job, never on the render thread.

use super::mounts::{self, Fs, Mount};
use super::{natural_cmp, Entry, Kind};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const STATE: &str = "/storage/.config/arquivos/state.toml";
pub const MAX_RECENTS: usize = 20;
pub const MAX_FAVORITES: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Games,
    Bios,
    Ports,
    Music,
    Videos,
    Config,
    Card2,
    Usb,
    System,
}

impl Shortcut {
    pub const ALL: [Shortcut; 9] = [
        Shortcut::Games,
        Shortcut::Bios,
        Shortcut::Ports,
        Shortcut::Music,
        Shortcut::Videos,
        Shortcut::Config,
        Shortcut::Card2,
        Shortcut::Usb,
        Shortcut::System,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Shortcut::Games => "arquivos.place_games",
            Shortcut::Bios => "arquivos.place_bios",
            Shortcut::Ports => "arquivos.place_ports",
            Shortcut::Music => "arquivos.place_music",
            Shortcut::Videos => "arquivos.place_videos",
            Shortcut::Config => "arquivos.place_config",
            Shortcut::Card2 => "arquivos.place_card2",
            Shortcut::Usb => "arquivos.place_usb",
            Shortcut::System => "arquivos.place_system",
        }
    }

    /// Where the shortcut points, or `None` when it is not available
    /// (`Card2`/`Usb` with nothing mounted there).
    pub fn path(self, mounts: &[Mount]) -> Option<PathBuf> {
        let fixed = |s: &str| Some(PathBuf::from(s));
        match self {
            Shortcut::Games => fixed("/storage/roms"),
            Shortcut::Bios => fixed("/storage/roms/bios"),
            Shortcut::Ports => fixed("/storage/roms/ports"),
            Shortcut::Music => fixed("/storage/roms/music"),
            Shortcut::Videos => fixed("/storage/roms/videos"),
            Shortcut::Config => fixed("/storage/.config"),
            Shortcut::System => fixed("/"),
            Shortcut::Card2 => card2(mounts).map(|m| m.root.clone()),
            Shortcut::Usb => mounts.iter().find(|m| is_usb(m)).map(|m| m.root.clone()),
        }
    }
}

/// Where ArcherOS mounts the second microSD (automount); `/roms2` is only a
/// symlink into it, never a mount point of its own.
pub const CARD2_MOUNT: &str = "/storage/games-external";

/// The second card's mount: `/storage/games-external`, or a `/roms2` mount
/// on systems that mount the card there directly.
fn card2(mounts: &[Mount]) -> Option<&Mount> {
    mounts
        .iter()
        .find(|m| m.root == Path::new(CARD2_MOUNT))
        .or_else(|| mounts.iter().find(|m| m.root == Path::new("/roms2")))
}

fn is_usb(m: &Mount) -> bool {
    m.root.parent() == Some(Path::new("/var/media")) && m.root.file_name().is_some()
}

/// Shortcuts available now, in display order.
pub fn shortcuts(mounts: &[Mount]) -> Vec<(Shortcut, PathBuf)> {
    Shortcut::ALL
        .iter()
        .filter_map(|s| s.path(mounts).map(|p| (*s, p)))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Storage {
    pub label_key: &'static str,
    pub root: PathBuf,
    pub device: String,
    pub fs: Fs,
    pub free: u64,
    pub total: u64,
}

/// Main card (the mount holding /storage), 2nd card (/storage/games-external), then one
/// pendrive per /var/media/* mount. Free/total come from the real statvfs.
pub fn storages(mounts: &[Mount]) -> Vec<Storage> {
    storages_with(mounts, |p| mounts::free_total(p).unwrap_or((0, 0)))
}

/// Same as [`storages`] with the `(free, total)` source injected.
pub fn storages_with(mounts: &[Mount], free_total: impl Fn(&Path) -> (u64, u64)) -> Vec<Storage> {
    let mk = |label_key: &'static str, m: &Mount| {
        let (free, total) = free_total(&m.root);
        Storage {
            label_key,
            root: m.root.clone(),
            device: m.source.clone(),
            fs: m.fs.clone(),
            free,
            total,
        }
    };
    let mut out = Vec::new();
    if let Some(m) = mounts::mount_of(Path::new("/storage"), mounts) {
        out.push(mk("arquivos.storage_main", m));
    }
    if let Some(m) = card2(mounts) {
        out.push(mk("arquivos.storage_card2", m));
    }
    for m in mounts.iter().filter(|m| is_usb(m)) {
        out.push(mk("arquivos.storage_usb", m));
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Name,
    Size,
    Date,
    Kind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub favorites: Vec<PathBuf>,
    pub recents: Vec<PathBuf>,
    pub sort: Sort,
    pub descending: bool,
    pub hidden: bool,
    pub left: PathBuf,
    pub right: PathBuf,
}

impl Default for State {
    fn default() -> Self {
        State {
            favorites: Vec::new(),
            recents: Vec::new(),
            sort: Sort::Name,
            descending: false,
            hidden: false,
            left: PathBuf::from("/storage/roms"),
            right: PathBuf::from("/storage/roms"),
        }
    }
}

/// On-disk shape: paths as strings (TOML cannot hold arbitrary bytes).
/// Missing fields take the default.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Raw {
    favorites: Vec<String>,
    recents: Vec<String>,
    sort: Sort,
    descending: bool,
    hidden: bool,
    left: String,
    right: String,
}

impl Default for Raw {
    fn default() -> Self {
        Raw::from(&State::default())
    }
}

fn strs(v: &[PathBuf]) -> Vec<String> {
    v.iter()
        .filter_map(|p| p.to_str().map(str::to_string))
        .collect()
}

impl From<&State> for Raw {
    /// Paths that are not valid UTF-8 are skipped (favorites/recents) or fall
    /// back to the default pane folder, rather than being corrupted.
    fn from(s: &State) -> Raw {
        let d = State::default();
        let pane = |p: &Path, dflt: &Path| {
            p.to_str()
                .or_else(|| dflt.to_str())
                .unwrap_or("/")
                .to_string()
        };
        Raw {
            favorites: strs(&s.favorites),
            recents: strs(&s.recents),
            sort: s.sort,
            descending: s.descending,
            hidden: s.hidden,
            left: pane(&s.left, &d.left),
            right: pane(&s.right, &d.right),
        }
    }
}

impl State {
    /// Missing, unreadable or corrupt files give the default.
    pub fn load(path: &Path) -> State {
        let Ok(text) = fs::read_to_string(path) else {
            return State::default();
        };
        let Ok(raw) = toml::from_str::<Raw>(&text) else {
            return State::default();
        };
        let mut s = State {
            favorites: raw.favorites.into_iter().map(PathBuf::from).collect(),
            recents: raw.recents.into_iter().map(PathBuf::from).collect(),
            sort: raw.sort,
            descending: raw.descending,
            hidden: raw.hidden,
            left: PathBuf::from(raw.left),
            right: PathBuf::from(raw.right),
        };
        s.favorites.truncate(MAX_FAVORITES);
        s.recents.truncate(MAX_RECENTS);
        s
    }

    /// Atomic: temp file in the same directory, fsync, rename. Creates the
    /// parent directory. Non-UTF-8 favorites/recents are not saved.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(&Raw::from(self))
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir)?;
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".tmp");
        let tmp = dir.join(name);
        let res = (|| {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            fs::rename(&tmp, path)
        })();
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        res
    }

    /// Records a visited folder: first, deduped, at most `MAX_RECENTS`.
    pub fn visit(&mut self, dir: &Path) {
        self.recents.retain(|p| p != dir);
        self.recents.insert(0, dir.to_path_buf());
        self.recents.truncate(MAX_RECENTS);
    }

    /// Adds or removes `p`; true when it is a favorite afterwards. A full list
    /// (`MAX_FAVORITES`) refuses new entries and returns false.
    pub fn toggle_favorite(&mut self, p: &Path) -> bool {
        if let Some(i) = self.favorites.iter().position(|f| f == p) {
            self.favorites.remove(i);
            return false;
        }
        if self.favorites.len() >= MAX_FAVORITES {
            return false;
        }
        self.favorites.push(p.to_path_buf());
        true
    }
}

/// Folders first, then by `sort` (ties by natural name); `descending`
/// reverses the order within files and within folders.
pub fn sort(entries: &mut [Entry], sort: Sort, descending: bool) {
    entries.sort_by(|a, b| {
        let (da, db) = (a.kind == Kind::Dir, b.kind == Kind::Dir);
        if da != db {
            return db.cmp(&da);
        }
        let by = match sort {
            Sort::Name => natural_cmp(&a.name, &b.name),
            Sort::Size => a.size.cmp(&b.size),
            Sort::Date => a.modified.cmp(&b.modified),
            Sort::Kind => (a.kind as u8).cmp(&(b.kind as u8)),
        };
        let by = if descending { by.reverse() } else { by };
        by.then_with(|| natural_cmp(&a.name, &b.name))
    });
}
