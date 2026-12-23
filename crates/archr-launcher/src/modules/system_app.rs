//! System apps (module API 5): programs the system ships, such as Arquivos
//! (`/usr/bin/start_archfiles.sh`, from the arch-player package). A codeless
//! module of the same id, from the Loja, only switches one on or off: the
//! launcher never runs a process for it. Its carousel row hands the screen
//! to the start script, the way a game does.
//!
//! On by default: with no record of the module, the app is on. The user's
//! switch (Settings › Modules, or removing the module from the Loja) is
//! kept in modules.toml. The marker file says which are on, one id per
//! line, for the system's side; all off is an empty file, never a missing
//! one (a missing marker means "the default", which is on).
use super::registry::Record;
use archr_ui::modules::Module;
use std::{io, path::Path};

/// The API that brought system apps (`runtime = "system"`).
pub const API_5: i64 = 5;
/// Id (and `run.entry`) of each system app, and its start script.
pub const KNOWN: &[(&str, &str)] = archr_ui::apps::SYSTEM_APPS;
/// In the launcher's store dir (/storage/.config/archr-launcher).
pub const MARKER: &str = "system-apps";
/// The toast when the system is older than the app (no start script).
pub const MISSING: &str = "modules.system_missing";
/// The marker never grows past this.
const MARKER_BYTES: u64 = 4096;
/// The row's icon without the module: Lucide 0.468.0 `folder`.
pub const ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-folder"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>"#;

/// The start script of a known system app.
pub fn start_of(entry: &str) -> Option<&'static str> {
    KNOWN.iter().find(|(id, _)| *id == entry).map(|(_, s)| *s)
}
/// Whether this id belongs to a system app: no other module may take it.
pub fn reserved(id: &str) -> bool {
    start_of(id).is_some()
}
/// The launcher's own label of a system app, for when its module is not
/// installed.
pub fn label_key(id: &str) -> String {
    format!("modules.system_{id}")
}

/// On or off. Installed: its switch and consent, as for any module. Not
/// installed: off only once the user switched it off (a record without
/// the module is what removing it from the Loja leaves); on by default.
pub fn enabled(installed: Option<&Module>, record: Option<&Record>) -> bool {
    match (installed, record) {
        (Some(module), _) => module.active(),
        (None, Some(record)) => record.enabled,
        (None, None) => true,
    }
}

fn marker_text(ids: &[String]) -> String {
    ids.iter().map(|id| format!("{id}\n")).collect()
}
/// The marker with these ids, one per line, atomically. An empty list
/// writes an empty file: "all off", unlike a missing marker.
pub fn write_marker(dir: &Path, ids: &[String]) -> io::Result<()> {
    let text = marker_text(ids);
    archr_io::atomic_publish(&dir.join(MARKER), true, |file| {
        io::Write::write_all(file, text.as_bytes())
    })
}
/// `write_marker` only when the file says something else: no flash write
/// on every start.
pub fn sync_marker(dir: &Path, ids: &[String]) -> io::Result<()> {
    let current = archr_io::read_utf8(&dir.join(MARKER), MARKER_BYTES, archr_io::Symlinks::Reject);
    if current.ok().as_deref() == Some(marker_text(ids).as_str()) {
        return Ok(());
    }
    write_marker(dir, ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_start_script_is_a_system_program() {
        // The host finds them under its `bin` (`/usr/bin` on the device).
        for (id, start) in KNOWN {
            assert!(start.starts_with("/usr/bin/start_"), "{id}");
            assert_eq!(start_of(id), Some(*start));
        }
        assert_eq!(start_of("x"), None);
    }

    #[test]
    fn the_marker_is_rewritten_only_when_it_changes_and_never_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MARKER);
        sync_marker(dir.path(), &["arquivos".into()]).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "arquivos\n");
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        sync_marker(dir.path(), &["arquivos".into()]).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            before
        );
        write_marker(dir.path(), &[]).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
    }

    #[test]
    fn on_by_default_and_the_users_switch_wins() {
        assert!(enabled(None, None));
        let off = Record::default();
        assert!(!enabled(None, Some(&off)));
        let on = Record {
            enabled: true,
            ..Record::default()
        };
        assert!(enabled(None, Some(&on)));
    }
}
