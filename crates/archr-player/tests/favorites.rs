//! Favorites (F042): hashes of paths, at most 2048, kept on disk.
use archr_player::library::favorites::{Favorites, MAX_FAVORITES};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

#[test]
fn toggle_twice_removes() {
    let t = tempfile::tempdir().unwrap();
    let mut f = Favorites::load(&t.path().join("none.cfg"));
    let song = Path::new("/storage/roms/music/a.mp3");
    assert!(!f.contains(song));
    assert!(f.toggle(song));
    assert!(f.contains(song));
    assert!(!f.contains(Path::new("/storage/roms/music/b.mp3")));
    assert!(!f.toggle(song));
    assert!(!f.contains(song));
    assert_eq!(f.len(), 0);
}

#[test]
fn cap_2048_refuses_new() {
    let t = tempfile::tempdir().unwrap();
    let mut f = Favorites::load(&t.path().join("none.cfg"));
    for i in 0..MAX_FAVORITES {
        assert!(f.toggle(&PathBuf::from(format!("/m/{i}.mp3"))));
    }
    assert_eq!(f.len(), MAX_FAVORITES);
    let extra = Path::new("/m/extra.mp3");
    assert!(!f.toggle(extra), "a full list refuses a new one");
    assert!(!f.contains(extra));
    assert_eq!(f.len(), MAX_FAVORITES);
    // Removing still works, and frees a place.
    assert!(!f.toggle(Path::new("/m/0.mp3")));
    assert!(f.toggle(extra));
    assert_eq!(f.len(), MAX_FAVORITES);
}

#[test]
fn survives_reload() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("cfg/favorites.cfg");
    let mut f = Favorites::load(&file);
    let odd = Path::new(OsStr::from_bytes(b"/m/\xff\xfe odd.mp3"));
    for p in [Path::new("/m/a.mp3"), Path::new("/m/b.flac"), odd] {
        f.toggle(p);
    }
    f.save(&file).unwrap();
    let g = Favorites::load(&file);
    assert_eq!(g.len(), 3);
    assert!(g.contains(Path::new("/m/a.mp3")));
    assert!(g.contains(odd));
    assert!(!g.contains(Path::new("/m/c.mp3")));

    // A damaged file: the good lines are kept, junk and repeats dropped,
    // never more than the cap.
    let mut text = String::from("garbage\n\n");
    for i in 0..(MAX_FAVORITES + 10) {
        text.push_str(&format!("{:016x}\n", i + 1));
    }
    text.push_str(&format!("{:016x}\n", 1));
    std::fs::write(&file, text).unwrap();
    assert_eq!(Favorites::load(&file).len(), MAX_FAVORITES);
}
