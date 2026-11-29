//! Theme sounds: which file plays for each event. Pure data, no audio; the
//! launcher decodes and plays. A theme needs no declaration: files named after
//! the events in `sounds/` (and `sounds/systems/<system>`) are found by name,
//! and an optional `[sounds]` table renames or silences them.
use archr_io::{read_utf8, Symlinks::Follow};
use std::{
    collections::HashMap,
    fs,
    path::{Component, Path, PathBuf},
};

const MAX_THEME_BYTES: u64 = 64 * 1024;
/// Longer files are music, not interface feedback.
const MAX_SOUND_BYTES: u64 = 1024 * 1024;
/// A theme's background music: one OGG Vorbis file, streamed.
pub const MAX_MUSIC_BYTES: u64 = 8 * 1024 * 1024;
const EXTENSIONS: [&str; 2] = ["ogg", "wav"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    Boot,
    Move,
    /// A step on the systems screen (ES-DE's `systembrowse`); the move's
    /// file when the theme has none.
    Browse,
    Page,
    Select,
    Back,
    Launch,
    MenuOpen,
    MenuClose,
    Toggle,
    Error,
    Notice,
    Favorite,
}

impl Event {
    pub const ALL: [Event; 13] = [
        Self::Boot,
        Self::Move,
        Self::Browse,
        Self::Page,
        Self::Select,
        Self::Back,
        Self::Launch,
        Self::MenuOpen,
        Self::MenuClose,
        Self::Toggle,
        Self::Error,
        Self::Notice,
        Self::Favorite,
    ];
    /// The theme key and default file stem.
    pub fn name(self) -> &'static str {
        match self {
            Self::Boot => "boot",
            Self::Move => "move",
            Self::Browse => "browse",
            Self::Page => "page",
            Self::Select => "select",
            Self::Back => "back",
            Self::Launch => "launch",
            Self::MenuOpen => "menu_open",
            Self::MenuClose => "menu_close",
            Self::Toggle => "toggle",
            Self::Error => "error",
            Self::Notice => "notice",
            Self::Favorite => "favorite",
        }
    }
}

/// Resolved files of one theme. An event without a file is silent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sounds {
    events: HashMap<Event, PathBuf>,
    systems: HashMap<String, PathBuf>,
}

impl Sounds {
    pub fn load(dir: &Path) -> Self {
        Self::load_over(dir, &Self::default())
    }
    /// The theme in `dir`; what it neither has nor silences plays `base`'s.
    pub fn load_over(dir: &Path, base: &Self) -> Self {
        let table = read_utf8(&dir.join("theme.toml"), MAX_THEME_BYTES, Follow)
            .ok()
            .and_then(|source| toml::from_str::<toml::Table>(&source).ok())
            .and_then(|table| match table.get("sounds") {
                Some(toml::Value::Table(sounds)) => Some(sounds.clone()),
                _ => None,
            })
            .unwrap_or_default();
        Self::from_table(dir, &table, base)
    }
    /// The theme in `dir` with its `[sounds]` already read (its includes,
    /// options and variables applied: `Theme::sounds`).
    pub fn from_table(dir: &Path, table: &toml::Table, base: &Self) -> Self {
        let table = table.clone();
        let declared = |table: &toml::Table, name: &str| match table.get(name) {
            Some(toml::Value::String(path)) => Some(path.clone()),
            _ => None,
        };
        let mut sounds = Self {
            events: HashMap::new(),
            systems: base.systems.clone(),
        };
        for event in Event::ALL {
            let file = match declared(&table, event.name()) {
                Some(path) if path.is_empty() => continue,
                Some(path) => confine(dir, &path),
                None => by_name(&dir.join("sounds"), event.name())
                    .or_else(|| base.events.get(&event).cloned()),
            };
            sounds.events.extend(file.map(|file| (event, file)));
        }
        let systems = dir.join("sounds/systems");
        for entry in fs::read_dir(&systems).into_iter().flatten().flatten() {
            let path = entry.path();
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                sounds.systems.extend(
                    by_name(&systems, stem)
                        .filter(|file| *file == path)
                        .map(|file| (stem.to_owned(), file)),
                );
            }
        }
        if let Some(toml::Value::Table(declared)) = table.get("systems") {
            for (system, path) in declared {
                match path.as_str() {
                    Some("") => sounds.systems.remove(system),
                    Some(path) => sounds
                        .systems
                        .insert(system.clone(), confine(dir, path).unwrap_or_default()),
                    None => None,
                };
            }
        }
        sounds
            .systems
            .retain(|_, file| !file.as_os_str().is_empty());
        sounds
    }
    pub fn event(&self, event: Event) -> Option<&Path> {
        self.events
            .get(&event)
            .or_else(|| match event {
                Event::Browse => self.events.get(&Event::Move),
                _ => None,
            })
            .map(PathBuf::as_path)
    }
    pub fn system(&self, system: &str) -> Option<&Path> {
        self.systems.get(system).map(PathBuf::as_path)
    }
    /// Every distinct file to preload.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut files: Vec<_> = self.events.values().chain(self.systems.values()).collect();
        files.sort();
        files.dedup();
        files.into_iter().cloned().collect()
    }
}

/// `<folder>/<stem>.ogg` or `.wav`, when it exists and is small.
fn by_name(folder: &Path, stem: &str) -> Option<PathBuf> {
    EXTENSIONS
        .iter()
        .map(|extension| folder.join(format!("{stem}.{extension}")))
        .find(|path| usable(path))
}

/// A declared path stays inside the theme directory.
fn confine(dir: &Path, value: &str) -> Option<PathBuf> {
    let path = Path::new(value);
    let relative = path
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    let found = dir.join(path).canonicalize().ok();
    let inside = found
        .as_ref()
        .zip(dir.canonicalize().ok())
        .is_some_and(|(found, dir)| found.starts_with(dir));
    let known = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
    if relative && inside && known && found.as_deref().is_some_and(usable) {
        found
    } else {
        log::warn!("Theme sound {value:?} is not a small .ogg/.wav file inside the theme; silent");
        None
    }
}

fn usable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_SOUND_BYTES)
}

/// The theme's background music: an .ogg inside the theme, 8 MiB at most.
pub fn music_file(dir: &Path, value: &str) -> Option<PathBuf> {
    let path = Path::new(value);
    let relative = path
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    let found = dir.join(path).canonicalize().ok();
    let inside = found
        .as_ref()
        .zip(dir.canonicalize().ok())
        .is_some_and(|(found, dir)| found.starts_with(dir));
    let ogg = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ogg"));
    let small = found
        .as_deref()
        .and_then(|f| fs::metadata(f).ok())
        .is_some_and(|m| m.is_file() && m.len() <= MAX_MUSIC_BYTES);
    if relative && inside && ogg && small {
        found
    } else {
        log::warn!("Theme music {value:?} is not an .ogg of 8 MiB at most inside the theme; none");
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn theme(files: &[&str], toml: &str) -> (TempDir, Sounds) {
        let dir = TempDir::new().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"RIFF").unwrap();
        }
        fs::write(dir.path().join("theme.toml"), toml).unwrap();
        let sounds = Sounds::load(dir.path());
        (dir, sounds)
    }

    #[test]
    fn a_theme_plays_the_base_sounds_it_neither_has_nor_silences() {
        let (_base_dir, base) = theme(&["sounds/move.ogg", "sounds/back.ogg"], "");
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("sounds")).unwrap();
        fs::write(dir.path().join("sounds/back.wav"), b"RIFF").unwrap();
        fs::write(dir.path().join("theme.toml"), "[sounds]\nmove = \"\"\n").unwrap();
        let sounds = Sounds::load_over(dir.path(), &base);
        assert!(sounds.event(Event::Move).is_none(), "silenced");
        assert_eq!(
            sounds.event(Event::Back),
            Some(dir.path().join("sounds/back.wav").as_path())
        );
        fs::write(dir.path().join("theme.toml"), "").unwrap();
        let sounds = Sounds::load_over(dir.path(), &base);
        assert_eq!(sounds.event(Event::Move), base.event(Event::Move));
    }
    #[test]
    fn theme_without_sounds_is_silent() {
        let (_dir, sounds) = theme(&[], "margin = 0.1");
        assert!(Event::ALL.iter().all(|e| sounds.event(*e).is_none()));
        assert!(sounds.files().is_empty());
    }

    #[test]
    fn default_names_need_no_declaration() {
        let (dir, sounds) = theme(&["sounds/move.ogg", "sounds/menu_open.wav"], "");
        assert_eq!(
            sounds.event(Event::Move),
            Some(dir.path().join("sounds/move.ogg").as_path())
        );
        assert!(sounds.event(Event::MenuOpen).is_some());
        assert!(sounds.event(Event::Back).is_none());
    }

    #[test]
    fn table_renames_and_silences() {
        let (dir, sounds) = theme(
            &["sounds/move.ogg", "sounds/tick.wav", "sounds/select.ogg"],
            "[sounds]\nmove = \"sounds/tick.wav\"\nselect = \"\"\nback = \"sounds/missing.ogg\"",
        );
        assert_eq!(
            sounds.event(Event::Move),
            Some(dir.path().join("sounds/tick.wav").as_path())
        );
        assert!(sounds.event(Event::Select).is_none());
        assert!(sounds.event(Event::Back).is_none());
    }

    #[test]
    fn declared_paths_stay_inside_the_theme() {
        let (_dir, sounds) = theme(
            &["sounds/in-theme.ogg"],
            "[sounds]\nmove = \"../outside.ogg\"\npage = \"/etc/passwd\"\nback = \"sounds/inside.mp3\"",
        );
        assert!(sounds.files().iter().all(|f| f.ends_with("in-theme.ogg")));
        assert!(sounds.event(Event::Move).is_none());
        assert!(sounds.event(Event::Page).is_none());
        assert!(sounds.event(Event::Back).is_none());
    }

    #[test]
    fn systems_by_name_or_table() {
        let (dir, sounds) = theme(
            &[
                "sounds/systems/snes.ogg",
                "sounds/systems/nes.wav",
                "sounds/other.ogg",
            ],
            "[sounds.systems]\ngba = \"sounds/other.ogg\"\nnes = \"\"",
        );
        assert_eq!(
            sounds.system("snes"),
            Some(dir.path().join("sounds/systems/snes.ogg").as_path())
        );
        assert!(sounds.system("nes").is_none());
        assert!(sounds.system("gba").is_some());
        assert!(sounds.system("psx").is_none());
        assert_eq!(sounds.files().len(), 2);
    }

    #[test]
    fn oversized_files_are_ignored() {
        let dir = TempDir::new().unwrap();
        fs::create_dir(dir.path().join("sounds")).unwrap();
        fs::write(
            dir.path().join("sounds/move.ogg"),
            vec![0; MAX_SOUND_BYTES as usize + 1],
        )
        .unwrap();
        assert!(Sounds::load(dir.path()).event(Event::Move).is_none());
    }
}
