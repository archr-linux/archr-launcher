//! The Spotify Connect name of the console: "ArcherOS (<model>)" by default.
//! A name saved while the default was still "Arch R (<model>)" (the user
//! pressed Padrão, or renamed to it) reads as the new default; a name the
//! user chose stays.

use archr_player_proto::MAX_SPOTIFY_NAME;
use archr_playerd::spotify::supervisor::{default_name_for, device_name_for, Supervisor};
use std::path::PathBuf;
use std::time::Instant;

fn root(name: &str, saved: Option<&str>) -> PathBuf {
    let root = std::env::temp_dir().join(format!("archr-name-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    if let Some(saved) = saved {
        std::fs::write(root.join("name"), format!("{saved}\n")).unwrap();
    }
    root
}

#[test]
fn the_default_is_archeros_and_the_model() {
    assert_eq!(default_name_for("R36S"), "ArcherOS (R36S)");
    assert_eq!(default_name_for(""), "ArcherOS");
    let long = "X".repeat(100);
    assert_eq!(default_name_for(&long).chars().count(), MAX_SPOTIFY_NAME);
    assert!(default_name_for(&long).starts_with("ArcherOS (XXX"));
}

#[test]
fn without_a_saved_name_the_console_is_the_new_default() {
    let root = root("none", None);
    assert_eq!(device_name_for(&root, "R36S"), "ArcherOS (R36S)");
    assert_eq!(device_name_for(&root, ""), "ArcherOS");
}

#[test]
fn the_old_default_saved_reads_as_the_new_default() {
    let root = root("old", Some("Arch R (R36S)"));
    assert_eq!(device_name_for(&root, "R36S"), "ArcherOS (R36S)");
    let bare = self::root("old-bare", Some("Arch R"));
    assert_eq!(device_name_for(&bare, ""), "ArcherOS");
    // The old default was cut at the same length as the new one.
    let long = "X".repeat(100);
    let old: String = format!("Arch R ({long})")
        .chars()
        .take(MAX_SPOTIFY_NAME)
        .collect();
    let cut = self::root("old-long", Some(&old));
    assert_eq!(device_name_for(&cut, &long), default_name_for(&long));
}

#[test]
fn a_name_the_user_chose_stays() {
    for (n, saved) in ["Sala", "Arch R da Ana", "ArcherOS (R36S) 2"]
        .into_iter()
        .enumerate()
    {
        let root = root(&format!("custom{n}"), Some(saved));
        assert_eq!(device_name_for(&root, "R36S"), saved);
    }
}

#[test]
fn the_supervisor_reads_the_saved_name_the_same_way() {
    // This host's own model (none on a PC), as the daemon reads it.
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    let model = model.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    let old = if model.is_empty() {
        "Arch R".to_owned()
    } else {
        format!("Arch R ({model})")
            .chars()
            .take(MAX_SPOTIFY_NAME)
            .collect()
    };
    let root = root("supervisor", Some(&old));
    let sup = Supervisor::new(root.clone(), default_name_for(model));
    let info = sup.info(Instant::now()).unwrap();
    assert_eq!(info.device, default_name_for(model));
    let custom = self::root("supervisor-custom", Some("Sala"));
    let sup = Supervisor::new(custom, default_name_for(model));
    assert_eq!(sup.info(Instant::now()).unwrap().device, "Sala");
}
