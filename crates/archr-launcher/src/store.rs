use std::{
    collections::{BTreeSet, HashMap, HashSet},
    io::{self, Write},
    path::Path,
};

use archr_index::{Game, SystemDef};
use serde::{Deserialize, Serialize};

use archr_io::{atomic_publish, read_utf8, Symlinks::Follow};

const MAX_STORE_BYTES: u64 = 256 * 1024;
const MAX_RECENT: usize = 30;

/// Launcher-owned favorites and recents, keyed by `system/relative-rom-path`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Store {
    #[serde(skip)]
    pub(crate) load_error: Option<String>,
    favorites: Vec<String>,
    #[serde(skip)]
    members: HashSet<String>,
    recent: Vec<String>,
    /// System ids in user order; empty means the default order.
    order: Vec<String>,
    imported_systems: BTreeSet<String>,
    imported_times: HashMap<String, u64>,
    /// Rows (systems and collections) taken off the systems screen.
    hidden: Vec<String>,
    /// Systems whose list shows their folders.
    folders: Vec<String>,
    /// The user turned "Favorites first" off: lists keep plain name order.
    /// Stored inverted so a store without it (or a new one) lists favorites first.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    favorites_mixed: bool,
    /// Where the last game was launched from, to come back to it.
    place: Option<Place>,
    /// The START menu's shortcut row as the user arranged it.
    shortcuts: archr_ui::shortcuts::Saved,
}

/// A row of the systems screen and, when the game was chosen from its list,
/// that game's key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Place {
    pub row: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
}

impl Store {
    pub fn favorites_len(&self) -> usize {
        self.favorites.len()
    }
    pub fn recent_len(&self) -> usize {
        self.recent.len()
    }
    /// Invalid data is nonfatal to browsing, but disables saving this snapshot.
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("store.toml");
        let result = read_utf8(&path, MAX_STORE_BYTES, Follow).and_then(|source| {
            toml::from_str::<Self>(&source)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
        });
        match result {
            Ok(mut store) => {
                store.migrate(&[]);
                store
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                log::warn!(
                    "Cannot load store {}: {error}; saving disabled",
                    path.display()
                );
                Self {
                    load_error: Some(error.to_string()),
                    ..Self::default()
                }
            }
        }
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        if let Some(error) = &self.load_error {
            return Err(archr_io::invalid_data(error));
        }
        let source = toml::to_string(self)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if source.len() as u64 > MAX_STORE_BYTES {
            return Err(archr_io::invalid_data("store exceeds 256 KiB"));
        }
        atomic_publish(&dir.join("store.toml"), true, |file| {
            file.write_all(source.as_bytes())
        })
    }

    pub fn toggle_favorite(&mut self, key: &str) {
        if self.members.remove(key) {
            self.favorites.retain(|favorite| favorite != key);
        } else {
            self.members.insert(key.to_owned());
            self.favorites.push(key.to_owned());
        }
    }

    pub fn push_recent(&mut self, key: &str) {
        self.imported_times.remove(key);
        self.recent.retain(|recent| recent != key);
        self.recent.insert(0, key.to_owned());
        self.recent.truncate(MAX_RECENT);
    }

    /// Off the recent games (the switcher's "remove"), until played again.
    pub fn forget_recent(&mut self, key: &str) {
        self.imported_times.remove(key);
        self.recent.retain(|recent| recent != key);
    }

    /// Convert only absolute paths below their configured system directory.
    /// Unknown systems/paths stay intact; no filesystem or symlink resolution.
    pub fn migrate(&mut self, systems: &[SystemDef]) -> bool {
        let mut changed = false;
        let mut normalize = |key: &mut String| {
            let relative = key.split_once('/').and_then(|(name, path)| {
                systems
                    .iter()
                    .find(|sys| sys.name == name)
                    .filter(|_| Path::new(path).is_absolute())
                    .and_then(|sys| game_key(sys, Path::new(path)))
            });
            if let Some(relative) = relative {
                changed |= *key != relative;
                *key = relative;
            }
        };
        for keys in [&mut self.favorites, &mut self.recent] {
            let mut seen = HashSet::new();
            keys.retain_mut(|key| {
                normalize(key);
                seen.insert(key.clone())
            });
        }
        let mut times = HashMap::<String, u64>::new();
        for (mut key, time) in self.imported_times.drain() {
            normalize(&mut key);
            let entry = times.entry(key).or_default();
            *entry = (*entry).max(time);
        }
        self.imported_times = times;
        // Tools (a catalog command, no emulators) never belong in Recentes.
        let before = self.recent.len();
        self.recent.retain(|key| {
            !key.split_once('/')
                .is_some_and(|(name, _)| systems.iter().any(|s| s.name == name && is_tools(s)))
        });
        changed |= self.recent.len() != before;
        self.recent.truncate(MAX_RECENT);
        self.members = self.favorites.iter().cloned().collect();
        changed
    }

    /// Import ES metadata once per system, only after its games are loaded.
    /// Launcher history stays ahead of imported entries; ES entries retain UTC order.
    pub fn import_games(&mut self, system: &SystemDef, games: &[Game]) -> bool {
        if !self.imported_systems.insert(system.name.clone()) {
            return false;
        }
        if is_tools(system) {
            return true;
        }
        for game in games {
            let Some(key) = game_key(system, &game.path) else {
                continue;
            };
            if game.favorite && self.members.insert(key.clone()) {
                self.favorites.push(key.clone());
            }
            if let Some(time) = game.last_played {
                if !self.recent.contains(&key) {
                    self.recent.push(key.clone());
                    self.imported_times.insert(key, time);
                }
            }
        }
        self.recent.sort_by_key(|key| {
            std::cmp::Reverse(self.imported_times.get(key).copied().unwrap_or(u64::MAX))
        });
        self.recent.truncate(MAX_RECENT);
        self.imported_times
            .retain(|key, _| self.recent.contains(key));
        true
    }

    pub fn order(&self) -> &[String] {
        &self.order
    }

    /// Saves `visible` as the order. Saved ids that are hidden right now (an
    /// empty system) but still `exist` keep their place relative to their
    /// neighbours; ids that no longer exist are dropped.
    pub fn set_order(&mut self, mut visible: Vec<String>, exist: impl Fn(&str) -> bool) {
        let saved = std::mem::take(&mut self.order);
        for (i, id) in saved.iter().enumerate() {
            if visible.contains(id) || !exist(id) {
                continue;
            }
            let after = saved[..i]
                .iter()
                .rev()
                .find_map(|earlier| visible.iter().position(|row| row == earlier));
            visible.insert(after.map_or(0, |at| at + 1), id.clone());
        }
        self.order = visible;
    }

    pub fn clear_order(&mut self) {
        self.order.clear();
    }

    pub fn hidden(&self) -> &[String] {
        &self.hidden
    }

    pub fn hide(&mut self, row: &str) {
        if !self.hidden.iter().any(|hidden| hidden == row) {
            self.hidden.push(row.to_owned());
        }
    }

    pub fn show_all(&mut self) {
        self.hidden.clear();
    }

    pub fn shows_folders(&self, system: &str) -> bool {
        self.folders.iter().any(|s| s == system)
    }

    pub fn set_folders(&mut self, system: &str, on: bool) {
        self.folders.retain(|s| s != system);
        if on {
            self.folders.push(system.to_owned());
        }
    }

    /// A system's list puts its favorites on top (the default).
    pub fn favorites_first(&self) -> bool {
        !self.favorites_mixed
    }

    pub fn set_favorites_first(&mut self, on: bool) {
        self.favorites_mixed = !on;
    }

    pub fn shortcuts(&self) -> &archr_ui::shortcuts::Saved {
        &self.shortcuts
    }

    pub fn set_shortcuts(&mut self, shortcuts: archr_ui::shortcuts::Saved) {
        self.shortcuts = shortcuts;
    }

    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }

    pub fn set_place(&mut self, place: Option<Place>) {
        self.place = place;
    }

    pub fn is_favorite(&self, key: &str) -> bool {
        self.members.contains(key)
    }

    pub fn favorites(&self) -> &[String] {
        &self.favorites
    }

    /// Most recent first, without duplicate keys.
    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    /// Favorites and recents whose file is on neither of its system's
    /// folders. A key of an unknown system, or of a system whose folder is
    /// not there at all, is never counted: its card may just be out.
    pub fn missing(&self, systems: &[SystemDef], exists: impl Fn(&Path) -> bool) -> Vec<String> {
        let mut seen = HashSet::new();
        self.favorites
            .iter()
            .chain(&self.recent)
            .filter(|key| seen.insert(key.as_str()))
            .filter(|key| {
                let Some((name, relative)) = key.split_once('/') else {
                    return false;
                };
                let Some(system) = systems.iter().find(|s| s.name == name) else {
                    return false;
                };
                if relative.is_empty() || !exists(&system.path) {
                    return false;
                }
                !std::iter::once(&system.path)
                    .chain(&system.external)
                    .any(|root| exists(&root.join(relative)))
            })
            .cloned()
            .collect()
    }

    /// Off favorites and recents.
    pub fn forget(&mut self, keys: &[String]) {
        self.favorites.retain(|key| !keys.contains(key));
        self.recent.retain(|key| !keys.contains(key));
        self.imported_times.retain(|key, _| !keys.contains(key));
        self.members = self.favorites.iter().cloned().collect();
    }

    pub fn clear_recent(&mut self) {
        self.recent.clear();
        self.imported_times.clear();
    }

    /// Settings › Launcher › Restore: the systems screen and the Start row
    /// as they come; favorites, recents and the last place stay.
    pub fn restore_defaults(&mut self) {
        self.order.clear();
        self.hidden.clear();
        self.folders.clear();
        self.favorites_mixed = false;
        self.shortcuts = archr_ui::shortcuts::Saved::default();
    }
}

/// A catalog command that launches a program, not an emulator wrapper.
pub(crate) fn is_tools(system: &SystemDef) -> bool {
    !system.command.is_empty()
        && system.emulators.is_empty()
        && !system.command.contains("runemu.sh")
        && !system.command.contains("%EMULATOR%")
}
/// `system/relative-path`, relative to the card the ROM is on: a ROM on both
/// cards is one game (the first card's), as the index lists it.
pub fn game_key(system: &SystemDef, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(system.root_of(path)).ok()?.to_str()?;
    Some(format!("{}/{relative}", system.name))
}
