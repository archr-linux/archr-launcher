use archr_player::files::mounts::{parse_mountinfo, Fs, Mount};
use archr_player::files::places::{self, Shortcut, Sort, State, Storage};
use archr_player::files::{Entry, Kind};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[test]
fn recents_dedupe_and_cap() {
    let mut s = State::default();
    for i in 0..30 {
        s.visit(Path::new(&format!("/d/{i}")));
    }
    assert_eq!(s.recents.len(), 20);
    assert_eq!(s.recents[0], PathBuf::from("/d/29"));
    s.visit(Path::new("/d/15"));
    assert_eq!(s.recents.len(), 20);
    assert_eq!(s.recents[0], PathBuf::from("/d/15"));
    assert_eq!(
        s.recents
            .iter()
            .filter(|p| **p == Path::new("/d/15"))
            .count(),
        1
    );
}

#[test]
fn favorites_cap_and_toggle() {
    let mut s = State::default();
    assert!(s.toggle_favorite(Path::new("/a")));
    assert!(!s.toggle_favorite(Path::new("/a")));
    assert!(s.favorites.is_empty());
    for i in 0..50 {
        assert!(s.toggle_favorite(Path::new(&format!("/f/{i}"))));
    }
    assert!(!s.toggle_favorite(Path::new("/extra")));
    assert_eq!(s.favorites.len(), 50);
    assert!(!s.toggle_favorite(Path::new("/f/3")));
    assert_eq!(s.favorites.len(), 49);
}

#[test]
fn state_roundtrip_and_corrupt_default() {
    let dir = std::env::temp_dir().join(format!("arq-places-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("sub/state.toml"); // parent is created
    let mut s = State {
        sort: Sort::Size,
        descending: true,
        hidden: true,
        left: "/storage/roms/snes".into(),
        right: "/roms2".into(),
        ..State::default()
    };
    s.toggle_favorite(Path::new("/storage/roms/gba"));
    s.visit(Path::new("/storage/roms/nes"));
    s.save(&path).unwrap();
    assert_eq!(State::load(&path), s);
    assert!(!dir.join("sub/state.toml.tmp").exists());

    std::fs::write(&path, "sort = [[[ not toml").unwrap();
    assert_eq!(State::load(&path), State::default());
    std::fs::write(&path, "sort = \"banana\"").unwrap();
    assert_eq!(State::load(&path), State::default());
    assert_eq!(State::load(&dir.join("missing.toml")), State::default());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn non_utf8_paths_are_skipped_on_save() {
    use std::os::unix::ffi::OsStrExt;
    let dir = std::env::temp_dir().join(format!("arq-places-nu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("state.toml");
    let mut s = State::default();
    s.favorites
        .push(PathBuf::from(std::ffi::OsStr::from_bytes(b"/x/\xff")));
    s.favorites.push("/ok".into());
    s.save(&path).unwrap();
    assert_eq!(State::load(&path).favorites, vec![PathBuf::from("/ok")]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn storages_from_fixture_mountinfo() {
    let text = std::fs::read_to_string("tests/fixtures/arquivos/mountinfo_places.txt").unwrap();
    let mounts = parse_mountinfo(&text);
    let st: Vec<Storage> = places::storages_with(&mounts, |p| (p.as_os_str().len() as u64, 1000));
    let keys: Vec<_> = st.iter().map(|s| s.label_key).collect();
    assert_eq!(
        keys,
        [
            "arquivos.storage_main",
            "arquivos.storage_card2",
            "arquivos.storage_usb",
            "arquivos.storage_usb"
        ]
    );
    assert_eq!(st[0].root, Path::new("/storage"));
    assert_eq!(st[0].device, "/dev/mmcblk0p3");
    assert_eq!(st[0].fs, Fs::Ext4);
    assert_eq!(st[0].free, 8);
    assert_eq!(st[0].total, 1000);
    assert_eq!(st[1].root, Path::new("/roms2"));
    assert_eq!(st[1].fs, Fs::Exfat);
    assert_eq!(st[2].root, Path::new("/var/media/PEN"));
    assert_eq!(st[3].root, Path::new("/var/media/DISCO"));

    let sc = places::shortcuts(&mounts);
    assert!(sc.contains(&(Shortcut::Card2, "/roms2".into())));
    assert!(sc.contains(&(Shortcut::Usb, "/var/media/PEN".into())));
    // Nothing mounted: no Card2/Usb shortcut.
    let none = places::shortcuts(&[]);
    assert!(none
        .iter()
        .all(|(s, _)| !matches!(s, Shortcut::Card2 | Shortcut::Usb)));
    assert_eq!(none.len(), 7);
}

#[test]
fn second_card_at_games_external() {
    // ArcherOS mounts SD2 at /storage/games-external; /roms2 is a symlink.
    let mounts = vec![
        mount_at("/storage", "/dev/mmcblk1p3", Fs::Ext4),
        mount_at("/storage/games-external", "/dev/mmcblk2p1", Fs::Exfat),
    ];
    let st = places::storages_with(&mounts, |_| (1, 2));
    assert_eq!(st[1].label_key, "arquivos.storage_card2");
    assert_eq!(st[1].root, Path::new("/storage/games-external"));
    assert!(
        places::shortcuts(&mounts).contains(&(Shortcut::Card2, "/storage/games-external".into()))
    );
}

fn mount_at(root: &str, source: &str, fs: Fs) -> Mount {
    Mount {
        root: root.into(),
        dev: 0,
        source: source.into(),
        fs,
        read_only: false,
    }
}

fn e(name: &str, kind: Kind, size: u64, secs: u64) -> Entry {
    Entry {
        name: name.into(),
        path: PathBuf::from("/x").join(name),
        kind,
        size,
        modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)),
        hidden: false,
    }
}

#[test]
fn sort_size_desc_dirs_first() {
    let mut v = vec![
        e("small.txt", Kind::Text, 10, 1),
        e("zdir", Kind::Dir, 0, 2),
        e("big.bin", Kind::Other, 900, 3),
        e("adir", Kind::Dir, 0, 4),
        e("mid.txt", Kind::Text, 500, 5),
    ];
    places::sort(&mut v, Sort::Size, true);
    let n: Vec<_> = v.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(n, ["adir", "zdir", "big.bin", "mid.txt", "small.txt"]);

    places::sort(&mut v, Sort::Name, false);
    let n: Vec<_> = v.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(n, ["adir", "zdir", "big.bin", "mid.txt", "small.txt"]);

    places::sort(&mut v, Sort::Date, true);
    let n: Vec<_> = v.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(n, ["adir", "zdir", "mid.txt", "big.bin", "small.txt"]);
}
