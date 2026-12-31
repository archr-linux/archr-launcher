//! Game folders changed by another program: an empty file named after the
//! folder in [`DIR`]. The panel writes them, the launcher takes them.
use std::fs;
use std::path::Path;
use std::time::Duration;

pub const DIR: &str = "/run/archr/lists";
/// Quiet for this long: two hundred files sent one after the other are one
/// reading of the list, not two hundred.
const SETTLED: Duration = Duration::from_secs(2);

/// The folders with news that have settled, each told once.
pub fn take(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut folders: Vec<String> = entries
        .flatten()
        .filter(|e| {
            let age = e.metadata().and_then(|m| m.modified()).map(|t| t.elapsed());
            // A clock set back makes the file one of tomorrow: take it.
            !matches!(age, Ok(Ok(age)) if age < SETTLED)
        })
        // Removed first: what changes from here on is news again.
        .filter(|e| fs::remove_file(e.path()).is_ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    folders.sort();
    folders
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn a_folder_is_told_once_and_only_when_it_settles() {
        let dir = tempfile::tempdir().unwrap();
        assert!(take(&dir.path().join("none")).is_empty());
        let put = |name: &str, at: SystemTime| {
            let f = fs::File::create(dir.path().join(name)).unwrap();
            f.set_modified(at).unwrap();
        };
        let now = SystemTime::now();
        put("snes", now - Duration::from_secs(3));
        put("gba", now - Duration::from_secs(9));
        put("psp", now);
        put("nds", now + Duration::from_secs(3600));
        assert_eq!(take(dir.path()), ["gba", "nds", "snes"]);
        assert!(take(dir.path()).is_empty());
        assert!(dir.path().join("psp").exists());
    }
}
