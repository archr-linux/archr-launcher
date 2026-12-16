//! Backup and restore of the player's own settings (plan 5, Task 14; S20,
//! F145). Never a secret in the archive; a restore writes only known names
//! and never what the archive does not hold.
use archr_player::backup::{self, RestoreError, BACKUP_DIRS, BACKUP_FILES, NEVER};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn names(zip: &Path) -> Vec<String> {
    let mut a = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
    (0..a.len())
        .map(|i| a.by_index(i).unwrap().name().to_owned())
        .collect()
}

fn read(zip: &Path, name: &str) -> String {
    let mut a = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
    let mut s = String::new();
    a.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

/// A player profile with every file, the three folders and every secret.
fn profile() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let (cfg, roms) = (d.path().join("cfg"), d.path().join("roms"));
    for f in BACKUP_FILES {
        put(&cfg, f, &format!("{{\"file\": \"{f}\"}}"));
    }
    put(
        &cfg,
        "preferences.json",
        r#"{"mini_player": false, "key_sounds": true, "adult": {"unlocked": true, "declared_18": true,
           "pin": {"salt": [1,2,3], "sha256": [9,9,9]}, "pin_failures": 2}}"#,
    );
    put(&cfg, "keys.json", r#"{"newsdata": "SECRET-NEWS-KEY"}"#);
    put(&cfg, "tuya.json", r#"{"token": "SECRET-TUYA-TOKEN"}"#);
    put(&cfg, "spotify/credentials.json", "SECRET-SPOTIFY");
    put(&cfg, "spotify/cache/blob", "SECRET-SPOTIFY-DATA");
    put(&cfg, "cache/x.bin", "SECRET-CACHE");
    put(&roms, "music/playlists/Domingo.m3u", "a.mp3\n");
    put(&roms, "music/playlists/capa.jpg", "not a list");
    put(&roms, "music/other/Nope.m3u", "x\n");
    put(&roms, "radios/Radios.TXT", "r\n");
    put(&roms, "radios/sub/deeper.m3u", "r\n");
    put(&roms, "iptv/Canais.m3u8", "http://h/user/pass/1\n");
    put(&roms, "iptv/.hidden.m3u", "c\n");
    put(&roms, "keys.json", "SECRET-ROMS");
    (d, cfg, roms)
}

#[test]
fn create_has_only_listed_files() {
    let (d, cfg, roms) = profile();
    let out = d.path().join("out");
    let zip = backup::create(&cfg, &roms, &out, at(1_800_000_000)).unwrap();
    assert_eq!(zip.parent().unwrap(), out);
    let n = names(&zip);
    for f in BACKUP_FILES {
        assert!(n.iter().any(|x| x == f), "{f} missing from {n:?}");
    }
    for name in &n {
        let listed = BACKUP_FILES.contains(&name.as_str())
            || BACKUP_DIRS.iter().any(|dir| {
                name.strip_prefix(&format!("{dir}/"))
                    .is_some_and(|r| !r.contains('/') && !r.starts_with('.'))
            });
        assert!(listed, "{name} is not a listed file");
    }
    // List files only, one level, no hidden ones.
    assert!(n.contains(&"music/playlists/Domingo.m3u".to_owned()));
    // The IPTV and radio source lists live with the user's own files.
    assert!(!n
        .iter()
        .any(|x| x.starts_with("radios/") || x.starts_with("iptv/")));
    assert!(!n.contains(&"iptv-favorites.cfg".to_owned()));
    assert!(!n.iter().any(|x| x.contains("capa.jpg")
        || x.contains("Nope")
        || x.contains("deeper")
        || x.contains("hidden")));
    // A missing file is skipped, not an error.
    fs::remove_file(cfg.join("weather.json")).unwrap();
    let again = backup::create(&cfg, &roms, &out, at(1_800_000_001)).unwrap();
    assert!(!names(&again).contains(&"weather.json".to_owned()));
}

#[test]
fn name_is_the_local_stamp() {
    let (d, cfg, roms) = profile();
    let out = d.path().join("out");
    let zip = backup::create(&cfg, &roms, &out, at(1_800_000_000)).unwrap();
    let name = zip.file_name().unwrap().to_str().unwrap();
    let stamp = name
        .strip_prefix("archer-player-")
        .and_then(|n| n.strip_suffix(".zip"))
        .unwrap();
    let (day, time) = stamp.split_once('-').unwrap();
    assert!(day.len() == 8 && time.len() == 6);
    assert!(stamp.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
    assert!(day.starts_with("2027"));
}

#[test]
fn never_contains_secrets() {
    let (d, cfg, roms) = profile();
    let zip = backup::create(&cfg, &roms, &d.path().join("out"), at(1_800_000_000)).unwrap();
    // Names: no secret file anywhere.
    for n in names(&zip) {
        for never in NEVER {
            assert!(!n.contains(never), "{n} holds {never}");
        }
    }
    // Contents: no secret text, and no PIN in the preferences.
    let mut a = zip::ZipArchive::new(fs::File::open(&zip).unwrap()).unwrap();
    for i in 0..a.len() {
        let mut body = String::new();
        a.by_index(i).unwrap().read_to_string(&mut body).unwrap();
        assert!(!body.contains("SECRET"), "{body}");
    }
    let prefs = read(&zip, "preferences.json");
    for word in ["adult", "pin", "sha256", "salt", "unlocked"] {
        assert!(!prefs.contains(word), "{word} in {prefs}");
    }
    // The other choices are kept.
    assert!(prefs.contains("\"mini_player\"") && prefs.contains("key_sounds"));
    // The raw bytes of the archive hold none either (stored or deflated).
    let raw = fs::read(&zip).unwrap();
    assert!(!raw.windows(6).any(|w| w == b"SECRET"));
}

fn forge(path: &Path, entries: &[(&str, &[u8])]) {
    let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (n, body) in entries {
        w.start_file(*n, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(body).unwrap();
    }
    w.finish().unwrap();
}

/// A target to restore into, with the secrets that must survive.
fn target() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let (cfg, roms) = (d.path().join("cfg"), d.path().join("roms"));
    put(&cfg, "keys.json", r#"{"newsdata": "MINE"}"#);
    put(&cfg, "tuya.json", "MY-TUYA");
    put(&cfg, "spotify/credentials.json", "MY-SPOTIFY");
    (d, cfg, roms)
}

fn untouched(cfg: &Path) {
    assert_eq!(
        fs::read_to_string(cfg.join("keys.json")).unwrap(),
        r#"{"newsdata": "MINE"}"#
    );
    assert_eq!(
        fs::read_to_string(cfg.join("tuya.json")).unwrap(),
        "MY-TUYA"
    );
    assert_eq!(
        fs::read_to_string(cfg.join("spotify/credentials.json")).unwrap(),
        "MY-SPOTIFY"
    );
}

fn files_in(root: &Path) -> Vec<String> {
    let mut v = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                v.push(
                    e.path()
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    v.sort();
    v
}

#[test]
fn restore_refuses_traversal_and_unlisted() {
    let bad: [&str; 17] = [
        "iptv/Canais.m3u8",
        "radios/Radios.txt",
        "iptv-favorites.cfg",
        "../evil.json",
        "../../etc/passwd",
        "/etc/passwd",
        "music/playlists/../../../x.m3u",
        "music/playlists/../x.m3u",
        "keys.json",
        "tuya.json",
        "spotify/credentials.json",
        "cache/x.bin",
        "radios/sub/deeper.m3u",
        "radios/cover.jpg",
        "radios/.hidden.m3u",
        "other/x.m3u",
        "C:\\x.json",
    ];
    for name in bad {
        let (d, cfg, roms) = target();
        let z = d.path().join("b.zip");
        // One good entry beside the bad one: the whole archive is refused.
        forge(&z, &[("favorites.cfg", b"x"), (name, b"{}")]);
        let before = files_in(d.path());
        match backup::restore(&z, &cfg, &roms) {
            Err(RestoreError::Outside(n)) => assert_eq!(n, name),
            other => panic!("{name}: {other:?}"),
        }
        assert_eq!(files_in(d.path()), before, "{name} wrote something");
        untouched(&cfg);
    }
    // A file that is not JSON, and what is not a zip, are corrupt.
    let (d, cfg, roms) = target();
    let z = d.path().join("b.zip");
    // (The zip crate itself keeps one entry per name, so a repeated name
    // cannot reach the restore.) A file that is not JSON is corrupt.
    forge(&z, &[("settings.json", b"not json")]);
    assert!(matches!(
        backup::restore(&z, &cfg, &roms),
        Err(RestoreError::Corrupt)
    ));
    // Not a zip at all; an empty one; one with nothing of ours.
    fs::write(&z, b"hello").unwrap();
    assert!(matches!(
        backup::restore(&z, &cfg, &roms),
        Err(RestoreError::Corrupt)
    ));
    forge(&z, &[]);
    assert!(matches!(
        backup::restore(&z, &cfg, &roms),
        Err(RestoreError::None)
    ));
    assert!(matches!(
        backup::restore(&d.path().join("missing.zip"), &cfg, &roms),
        Err(RestoreError::Io(_))
    ));
}

#[test]
fn restore_refuses_a_link_entry() {
    let (d, cfg, roms) = target();
    let z = d.path().join("l.zip");
    let mut w = zip::ZipWriter::new(fs::File::create(&z).unwrap());
    w.add_symlink(
        "favorites.cfg",
        "/etc/passwd",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    w.finish().unwrap();
    assert!(matches!(
        backup::restore(&z, &cfg, &roms),
        Err(RestoreError::Outside(_))
    ));
    assert!(!cfg.join("favorites.cfg").exists());
}

#[test]
fn restore_caps_entries_and_size() {
    let (d, cfg, roms) = target();
    let z = d.path().join("many.zip");
    // 513 list files: one over.
    let names: Vec<String> = (0..backup::MAX_RESTORE_ENTRIES + 1)
        .map(|i| format!("music/playlists/l{i}.m3u"))
        .collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    forge(&z, &entries);
    assert!(matches!(
        backup::restore(&z, &cfg, &roms),
        Err(RestoreError::TooMany)
    ));
    assert!(!roms.join("music").exists());
    // Exactly the cap is fine.
    forge(&z, &entries[..backup::MAX_RESTORE_ENTRIES]);
    assert_eq!(
        backup::restore(&z, &cfg, &roms).unwrap() as usize,
        backup::MAX_RESTORE_ENTRIES
    );
    // Uncompressed bytes over 20 MiB (zeros deflate to almost nothing).
    let (d, cfg, roms) = target();
    let z = d.path().join("big.zip");
    let zeros = vec![b' '; 1 << 20];
    let mut w = zip::ZipWriter::new(fs::File::create(&z).unwrap());
    let o = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for i in 0..21 {
        w.start_file(format!("music/playlists/z{i}.m3u"), o)
            .unwrap();
        w.write_all(&zeros).unwrap();
    }
    w.finish().unwrap();
    assert!(fs::metadata(&z).unwrap().len() < 200_000);
    assert!(matches!(
        backup::restore(&z, &cfg, &roms),
        Err(RestoreError::TooBig)
    ));
    assert!(!roms.join("music").exists());
    untouched(&cfg);
}

#[test]
fn restore_round_trip() {
    let (d, cfg, roms) = profile();
    let zip = backup::create(&cfg, &roms, &d.path().join("out"), at(1_800_000_000)).unwrap();
    // A fresh console with its own PIN and keys.
    let (e, cfg2, roms2) = target();
    put(
        &cfg2,
        "preferences.json",
        r#"{"key_sounds": false, "adult": {"unlocked": true, "declared_18": true,
           "pin": {"salt": [7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7],
           "sha256": [8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8]}}}"#,
    );
    let n = backup::restore(&zip, &cfg2, &roms2).unwrap();
    assert_eq!(n as usize, BACKUP_FILES.len() + 1);
    for f in BACKUP_FILES {
        if f != "preferences.json" {
            assert_eq!(
                fs::read_to_string(cfg2.join(f)).unwrap(),
                format!("{{\"file\": \"{f}\"}}")
            );
        }
    }
    assert_eq!(
        fs::read_to_string(roms2.join("music/playlists/Domingo.m3u")).unwrap(),
        "a.mp3\n"
    );
    assert!(!roms2.join("radios").exists() && !roms2.join("iptv").exists());
    // The choices came back; the console's own PIN and 18+ state stayed.
    let prefs: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(cfg2.join("preferences.json")).unwrap()).unwrap();
    assert_eq!(prefs["mini_player"], false);
    assert_eq!(prefs["key_sounds"], true);
    assert_eq!(prefs["adult"]["pin"]["salt"][0], 7);
    assert_eq!(prefs["adult"]["unlocked"], true);
    untouched(&cfg2);
    // No temp file left behind.
    assert!(!files_in(e.path())
        .iter()
        .any(|f| f.ends_with(".tmp") || f.contains("restore")));
    // With no preferences of its own, the restore brings none of the PIN
    // either (a hand-made backup that holds one).
    let (f, cfg3, roms3) = target();
    let z = f.path().join("h.zip");
    forge(
        &z,
        &[(
            "preferences.json",
            br#"{"key_sounds": false, "adult": {"unlocked": true, "pin": {"salt": [1], "sha256": [2]}}}"#,
        )],
    );
    backup::restore(&z, &cfg3, &roms3).unwrap();
    let p = fs::read_to_string(cfg3.join("preferences.json")).unwrap();
    assert!(p.contains("key_sounds") && !p.contains("sha256") && !p.contains("unlocked"));
}

#[test]
fn restore_replaces_an_existing_file_atomically() {
    let (d, cfg, roms) = target();
    put(&cfg, "settings.json", r#"{"old": true}"#);
    let z = d.path().join("s.zip");
    forge(&z, &[("settings.json", br#"{"new": true}"#)]);
    // A stale temp file from a crash and a link in its place are removed.
    std::os::unix::fs::symlink("/etc/passwd", cfg.join(".settings.json.restore")).unwrap();
    backup::restore(&z, &cfg, &roms).unwrap();
    assert_eq!(
        fs::read_to_string(cfg.join("settings.json")).unwrap(),
        r#"{"new": true}"#
    );
    assert!(!cfg.join(".settings.json.restore").exists());
}

#[test]
fn latest_by_name() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(backup::latest(&d.path().join("none")), None);
    assert_eq!(backup::latest(d.path()), None);
    for n in [
        "archer-player-20261201-120000.zip",
        "archer-player-20261216-093000.zip",
        "archer-player-20261216-093000.zip.part",
        "archer-player-20260101-235959.zip",
        "notes.zip",
        "zzz-20300101-000000.zip",
    ] {
        fs::write(d.path().join(n), b"x").unwrap();
    }
    fs::create_dir(d.path().join("archer-player-29991231-000000.zip")).unwrap();
    assert_eq!(
        backup::latest(d.path()).unwrap().file_name().unwrap(),
        "archer-player-20261216-093000.zip"
    );
}

const LOGINS: [&str; 6] = [
    "http://xtream.example/user1/pass1/77",
    "http://u2:p2@radio.example/live",
    "https://radio.example/stream?token=TOK3",
    "http://x.example/get.php?username=U4&password=P5",
    "http://p6@h.example/a",
    "https://cdn.example/a.mp3?sig=ZZ7",
];

#[test]
fn never_contains_credential_urls() {
    let (d, cfg, roms) = profile();
    // Favourites and lists full of logins; one clean radio line stays.
    put(&cfg, "iptv-favorites.cfg", &LOGINS.join("\n"));
    let mut radios = String::from("Boa\thttps://radio.example/ok\n");
    // (A login kept in the path cannot be told from a path: index 0 is
    // only in the lists that are left out whole.)
    for (i, u) in LOGINS.iter().enumerate().skip(1) {
        radios.push_str(&format!("Ruim {i}\t{u}\n"));
    }
    put(&cfg, "radio-favorites.tsv", &radios);
    put(
        &cfg,
        "radio-panel.json",
        &format!("{{\"stations\": [\"{}\"]}}", LOGINS[2]),
    );
    put(
        &roms,
        "music/playlists/Web.m3u",
        &format!("{}\n", LOGINS[1]),
    );
    put(
        &roms,
        "music/playlists/Limpa.m3u",
        "http://ok.example/a.mp3\nlocal.mp3\n",
    );
    for l in LOGINS {
        put(&roms, "iptv/Login.m3u", l);
        put(&roms, "radios/Login.m3u", l);
    }
    let zip = backup::create(&cfg, &roms, &d.path().join("out"), at(1_800_000_000)).unwrap();
    let mut a = zip::ZipArchive::new(fs::File::open(&zip).unwrap()).unwrap();
    let mut all = String::new();
    for i in 0..a.len() {
        let mut body = String::new();
        a.by_index(i).unwrap().read_to_string(&mut body).unwrap();
        all.push_str(&body);
        all.push('\n');
    }
    for secret in [
        "user1", "pass1", "u2:p2", "TOK3", "U4", "P5", "p6@", "ZZ7", "xtream", "sig=",
    ] {
        assert!(!all.contains(secret), "{secret} in the archive");
    }
    let n = names(&zip);
    assert!(!n.contains(&"iptv-favorites.cfg".to_owned()));
    assert!(
        !n.contains(&"radio-panel.json".to_owned()),
        "holds a login URL"
    );
    assert!(!n.contains(&"music/playlists/Web.m3u".to_owned()));
    // What has no login is kept.
    assert!(n.contains(&"music/playlists/Limpa.m3u".to_owned()));
    let radio = read(&zip, "radio-favorites.tsv");
    assert_eq!(radio, "Boa\thttps://radio.example/ok\n");
}
