//! `preferences.json` (Tasks 6 and 7): what a bad file gives (defaults:
//! nothing accepted, nothing unlocked), and a write that never leaves half
//! a file or a temp file behind.
use archr_player::prefs::Prefs;
use archr_player::screens::notices::NOTICE_VERSION;

#[test]
fn truncated_prefs_give_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    std::fs::write(&path, "{\"notice_radio\":").unwrap();
    let p = Prefs::load(&path);
    assert_eq!(p, Prefs::default());
    assert_eq!(p.notice_radio, 0, "not accepted");
    assert_eq!(p.notice_iptv, 0, "not accepted");
    // Task 13: the 18+ section stays locked, no PIN.
    assert!(!p.adult.unlocked && !p.adult.declared_18, "locked");
    assert!(p.adult.pin.is_none() && !p.adult.pin_on_open);
    // Not ours: an array, a string, binary garbage, a file too big.
    for bad in [&b"[1,2]"[..], b"\"x\"", b"\xff\xfe\x00", b""] {
        std::fs::write(&path, bad).unwrap();
        assert_eq!(Prefs::load(&path), Prefs::default(), "{bad:?}");
    }
    let mut big = b"{\"notice_radio\":1,\"pad\":\"".to_vec();
    big.resize(70 * 1024, b'a');
    big.extend_from_slice(b"\"}");
    std::fs::write(&path, big).unwrap();
    assert_eq!(Prefs::load(&path), Prefs::default(), "too big");
    // A wrong type in one field: the whole file is not trusted.
    std::fs::write(&path, "{\"notice_radio\":\"yes\"}").unwrap();
    assert_eq!(Prefs::load(&path).notice_radio, 0);
    // An unlocked section in a file that is not whole: locked.
    std::fs::write(&path, "{\"adult\":{\"unlocked\":true,\"declared_18\":true}").unwrap();
    assert!(!Prefs::load(&path).adult.unlocked);
}

#[test]
fn notices_round_trip_and_older_files_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arch-player/preferences.json");
    let p = Prefs {
        notice_radio: NOTICE_VERSION,
        notice_iptv: NOTICE_VERSION,
        ..Prefs::default()
    };
    p.save(&path).unwrap();
    assert_eq!(Prefs::load(&path), p);
    // Task 6's file, before the notices: they are not accepted.
    std::fs::write(&path, "{\"home_inverted\":true}").unwrap();
    let old = Prefs::load(&path);
    assert!(old.home_inverted);
    assert_eq!((old.notice_radio, old.notice_iptv), (0, 0));
}

#[cfg(unix)]
#[test]
fn prefs_saved_atomically() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    let first = Prefs {
        notice_radio: NOTICE_VERSION,
        ..Prefs::default()
    };
    first.save(&path).unwrap();
    let names = || -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    };
    assert_eq!(names(), ["preferences.json"], "no temp file left");
    // The folder turns read-only: the write fails, the old file stays
    // whole and nothing else appears.
    let before = std::fs::read(&path).unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let second = Prefs {
        notice_iptv: NOTICE_VERSION,
        ..first.clone()
    };
    let result = second.save(&path);
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    if result.is_ok() {
        // Running as root: permissions do not stop the write.
        eprintln!("prefs_saved_atomically: running as root, read-only half skipped");
        return;
    }
    assert_eq!(std::fs::read(&path).unwrap(), before, "old file intact");
    assert_eq!(Prefs::load(&path), first);
    assert_eq!(names(), ["preferences.json"], "no temp file left");
}
