//! Saved playlists (F028, F043): the `.m3u` files in the playlists folder
//! and S21, driven with buttons against a daemon link that records what it
//! would send.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Nav, Screen, ScreenId, Stack};
use archr_player::playlists::{self, DIR};
use archr_player::screens::{self, options};
use archr_player_proto::{Command, Event, Item, Kind};
use std::path::{Path, PathBuf};

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn item(path: &Path, title: &str, artist: Option<&str>) -> Item {
    Item {
        path: path.to_string_lossy().into_owned(),
        title: Some(title.into()),
        artist: artist.map(Into::into),
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    }
}

/// A temporary `/storage/roms/music` and its playlists folder.
fn music() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let music = t.path().join("storage/roms/music");
    let dir = music.join("playlists");
    std::fs::create_dir_all(&dir).unwrap();
    (t, music, dir)
}

/// Sets the file's time to `secs` seconds ago (lists show newest first).
fn aged(path: &Path, secs: u64) {
    let when = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

fn paths(items: &[Item]) -> Vec<String> {
    items.iter().map(|i| i.path.clone()).collect()
}

fn p(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Every file in `dir`, by name.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn save_then_load_round_trip() {
    let (t, music, dir) = music();
    let a = music.join("MPB/Águas de Março.flac");
    let b = music.join("Rock/b.mp3");
    let c = t.path().join("media/usb/c.ogg");
    for f in [&a, &b, &c] {
        touch(f);
    }
    let items = vec![
        item(&a, "Águas de Março", Some("Elis Regina")),
        item(&b, "B", None),
        item(&c, "C", Some("X")),
    ];
    let file = playlists::save_in(&dir, "Domingo no parque", &items).unwrap();
    assert_eq!(file, dir.join("Domingo no parque.m3u"));
    assert_eq!(
        names(&dir),
        vec!["Domingo no parque.m3u"],
        "no temp file left"
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("#EXTM3U\n"), "{text}");
    assert!(
        text.contains("#EXTINF:-1,Elis Regina - Águas de Março\n../MPB/Águas de Março.flac\n"),
        "songs under the music folder are written relative to the list: {text}"
    );
    assert!(text.contains(&format!("\n{}\n", c.display())), "{text}");
    let loaded = playlists::load(&file).unwrap();
    assert_eq!(paths(&loaded), paths(&items));
    let tags: Vec<(Option<&str>, Option<&str>)> = loaded
        .iter()
        .map(|i| (i.title.as_deref(), i.artist.as_deref()))
        .collect();
    assert_eq!(
        tags,
        vec![
            (Some("Águas de Março"), Some("Elis Regina")),
            (Some("B"), None),
            (Some("C"), Some("X")),
        ]
    );
    // Saving again with the same name replaces the list.
    playlists::save_in(&dir, "Domingo no parque", &items[..1]).unwrap();
    assert_eq!(playlists::load(&file).unwrap().len(), 1);
    assert_eq!(names(&dir).len(), 1);
}

#[test]
fn relative_paths_resolved_from_playlist_folder() {
    let (_t, music, dir) = music();
    std::fs::write(
        dir.join("mix.m3u"),
        "#EXTM3U\r\n../MPB/a.flac\r\nsub/b.mp3\n./c.ogg\n/abs/d.opus\n../../../../../../../e.mp3\n",
    )
    .unwrap();
    let loaded = playlists::load(&dir.join("mix.m3u")).unwrap();
    assert_eq!(
        paths(&loaded),
        vec![
            p(&music.join("MPB/a.flac")),
            p(&dir.join("sub/b.mp3")),
            p(&dir.join("c.ogg")),
            "/abs/d.opus".to_string(),
            "/e.mp3".to_string(),
        ]
    );
}

#[test]
fn urls_and_video_paths_skipped() {
    let (_t, _music, dir) = music();
    std::fs::write(
        dir.join("mixed.m3u8"),
        "#EXTM3U\n#EXTINF:-1,Radio\nhttp://example.invalid/live.mp3\nrtsp://example.invalid/a.ogg\nfile:///x/y.mp3\nclip.mp4\nfilm.mkv\nnotes.txt\n\n  song.mp3  \n",
    )
    .unwrap();
    let loaded = playlists::load(&dir.join("mixed.m3u8")).unwrap();
    assert_eq!(paths(&loaded), vec![p(&dir.join("song.mp3"))]);
    assert_eq!(
        loaded[0].title, None,
        "the radio's #EXTINF does not name the next song"
    );
}

#[test]
fn name_with_slash_is_sanitized() {
    let (t, music, dir) = music();
    let a = music.join("a.mp3");
    touch(&a);
    let items = [item(&a, "A", None)];
    let file = playlists::save_in(&dir, "../Rock/Pop\n\u{7}", &items).unwrap();
    assert_eq!(file, dir.join("Rock-Pop.m3u"));
    assert!(!music.join("Rock").exists() && !t.path().join("storage/roms/Rock").exists());
    let file = playlists::save_in(&dir, "a\\b:c*?\"<>|", &items).unwrap();
    assert_eq!(file.parent(), Some(dir.as_path()));
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']),
        "{name}"
    );
    for bad in ["", "   ", "///", "..", "\u{1}\u{2}"] {
        assert!(
            playlists::save_in(&dir, bad, &items).is_err(),
            "{bad:?} names nothing"
        );
    }
    // Long names are cut; nothing but .m3u files in the folder.
    let file = playlists::save_in(&dir, &"x".repeat(500), &items).unwrap();
    assert!(file.file_name().unwrap().len() <= 100);
    assert!(names(&dir).iter().all(|n| n.ends_with(".m3u")));
}

#[test]
fn missing_entries_kept_marked_missing_on_load() {
    let (_t, music, dir) = music();
    touch(&music.join("here.mp3"));
    std::fs::write(dir.join("old.m3u"), "../here.mp3\n../gone.mp3\n").unwrap();
    let loaded = playlists::load(&dir.join("old.m3u")).unwrap();
    assert_eq!(
        paths(&loaded),
        vec![p(&music.join("here.mp3")), p(&music.join("gone.mp3"))],
        "the queue skips what is missing (the daemon, Task 3)"
    );
    assert!(!playlists::missing(&loaded[0]));
    assert!(playlists::missing(&loaded[1]));
}

#[test]
fn list_skips_others_and_delete_stays_in_folder() {
    let (t, music, dir) = music();
    touch(&music.join("a.mp3"));
    for n in ["b.m3u", "A.m3u8", ".hidden.m3u", "notes.txt"] {
        std::fs::write(dir.join(n), "../a.mp3\n").unwrap();
    }
    let outside = t.path().join("outside.m3u");
    std::fs::write(&outside, "x\n").unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("link.m3u")).unwrap();
    std::fs::create_dir(dir.join("folder.m3u")).unwrap();
    aged(&dir.join("b.m3u"), 60);
    assert_eq!(
        playlists::list_in(&dir),
        vec![dir.join("A.m3u8"), dir.join("b.m3u")]
    );
    assert!(playlists::delete_in(&dir, &outside).is_err());
    assert!(playlists::delete_in(&dir, &dir.join("../../outside.m3u")).is_err());
    assert!(playlists::delete_in(&dir, &dir.join("link.m3u")).is_err());
    assert!(playlists::delete_in(&dir, &dir.join("notes.txt")).is_err());
    assert!(outside.exists() && dir.join("notes.txt").exists());
    playlists::delete_in(&dir, &dir.join("b.m3u")).unwrap();
    assert_eq!(playlists::list_in(&dir), vec![dir.join("A.m3u8")]);
}

fn cx_at(root: &Path) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    cx.root = Some(root.to_path_buf());
    cx
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx: &mut Cx| screens::build(id, cx))
}

fn loads(cx: &Cx) -> Vec<(Kind, Vec<String>, usize)> {
    cx.daemon
        .sent()
        .iter()
        .filter_map(|c| match c {
            Command::Load {
                kind, items, start, ..
            } => Some((*kind, paths(items), *start)),
            _ => None,
        })
        .collect()
}

#[test]
fn s21_a_loads_and_plays_y_deletes_after_confirm() {
    let (t, music, _) = music();
    let mut cx = cx_at(t.path());
    let dir = cx.at(DIR);
    let (a, b, c) = (
        music.join("a.mp3"),
        music.join("b.flac"),
        music.join("c.ogg"),
    );
    for f in [&a, &b, &c] {
        touch(f);
    }
    std::fs::write(dir.join("Alpha.m3u"), "#EXTM3U\n../a.mp3\n../b.flac\n").unwrap();
    std::fs::write(dir.join("Beta.m3u"), "#EXTM3U\n../c.ogg\n").unwrap();
    // Newest first: Alpha, then Beta.
    aged(&dir.join("Beta.m3u"), 60);
    let mut s = Stack::new(screens::build(ScreenId::S21, &mut cx));
    assert_eq!(s.top_id(), ScreenId::S21);
    // A plays the focused list from its first song.
    assert!(press(&mut s, &mut cx, Button::A));
    assert_eq!(loads(&cx), vec![(Kind::Music, vec![p(&a), p(&b)], 0)]);
    assert_eq!(s.top_id(), ScreenId::S08a);
    assert!(press(&mut s, &mut cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S21);
    // Y asks first; B keeps the list.
    assert!(press(&mut s, &mut cx, Button::Down));
    assert!(press(&mut s, &mut cx, Button::Y));
    assert!(dir.join("Beta.m3u").exists(), "Y alone deletes nothing");
    assert!(press(&mut s, &mut cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S21, "B closes the question");
    assert!(dir.join("Beta.m3u").exists());
    // Y, then A on the question: gone, and the list follows.
    assert!(press(&mut s, &mut cx, Button::Y));
    assert!(press(&mut s, &mut cx, Button::A));
    assert!(!dir.join("Beta.m3u").exists());
    assert!(dir.join("Alpha.m3u").exists());
    assert_eq!(s.top_id(), ScreenId::S21);
    cx.daemon = DaemonLink::recording();
    assert!(press(&mut s, &mut cx, Button::A));
    assert_eq!(loads(&cx), vec![(Kind::Music, vec![p(&a), p(&b)], 0)]);
}

#[test]
fn options_save_queue_and_load_playlist_reach_s21() {
    let (t, music, _) = music();
    let mut cx = cx_at(t.path());
    let a = music.join("a.mp3");
    touch(&a);
    cx.daemon.feed(Event::Queue {
        items: vec![item(&a, "A", Some("X"))],
        index: 0,
    });
    let mut s = options::Options::new(options::Section::Music);
    let rows = s.rows();
    let at = |o| rows.iter().position(|r| *r == o).unwrap();
    for _ in 0..at(options::Opt::SaveQueue) {
        s.input(Button::Down, &mut cx);
    }
    s.input(Button::A, &mut cx);
    assert!(s.naming().is_some());
    // The first key, then START (the keyboard's submit).
    s.input(Button::A, &mut cx);
    assert!(!s.naming().unwrap().text().is_empty());
    s.input(Button::Start, &mut cx);
    assert!(s.naming().is_none(), "the name was confirmed");
    let name = s.named().unwrap().to_owned();
    let file = cx.at(DIR).join(format!("{name}.m3u"));
    assert!(file.exists(), "{} saved", file.display());
    assert_eq!(paths(&playlists::load(&file).unwrap()), vec![p(&a)]);
    // "Carregar playlist salva" opens S21.
    for _ in 0..(at(options::Opt::LoadPlaylist) - at(options::Opt::SaveQueue)) {
        s.input(Button::Down, &mut cx);
    }
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S21)
    ));
}

#[test]
fn saving_under_existing_name_asks_before_replacing() {
    let (t, music, _) = music();
    let mut cx = cx_at(t.path());
    let a = music.join("a.mp3");
    touch(&a);
    cx.daemon.feed(Event::Queue {
        items: vec![item(&a, "A", Some("X"))],
        index: 0,
    });
    let mut s = options::Options::new(options::Section::Music);
    let rows = s.rows();
    let at = rows
        .iter()
        .position(|r| *r == options::Opt::SaveQueue)
        .unwrap();
    for _ in 0..at {
        s.input(Button::Down, &mut cx);
    }
    s.input(Button::A, &mut cx);
    s.input(Button::A, &mut cx);
    let name = s.naming().unwrap().text().to_owned();
    // A list of that name is already there.
    let dir = cx.at(DIR);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.m3u"));
    let old = "#EXTM3U\n../old.mp3\n";
    std::fs::write(&file, old).unwrap();

    // START asks; the list is untouched while the question is open.
    s.input(Button::Start, &mut cx);
    assert!(s.replacing(), "an existing name asks first");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
    assert_eq!(s.naming().map(|k| k.text()), Some(name.as_str()));
    // B: back on the keyboard, the text kept.
    s.input(Button::B, &mut cx);
    assert!(!s.replacing());
    assert_eq!(s.naming().map(|k| k.text()), Some(name.as_str()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
    // A on "Cancelar" does the same.
    s.input(Button::Start, &mut cx);
    assert!(s.replacing());
    s.input(Button::Left, &mut cx);
    s.input(Button::A, &mut cx);
    assert!(!s.replacing());
    assert_eq!(s.naming().map(|k| k.text()), Some(name.as_str()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
    // A on "Substituir" (the focus the question opens with) replaces.
    s.input(Button::Start, &mut cx);
    assert!(s.replacing());
    s.input(Button::A, &mut cx);
    assert!(!s.replacing());
    assert!(s.naming().is_none());
    assert_eq!(s.named(), Some(name.as_str()));
    assert_eq!(paths(&playlists::load(&file).unwrap()), vec![p(&a)]);
}

#[test]
fn open_plays_a_list_from_the_launcher_music_folder() {
    // The launcher opens playlists/blue.m3u with start_archplayer.sh: it
    // was refused as "not a song or a video". Its songs on the card play,
    // a missing one is left out, a song is still itself.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("music");
    std::fs::create_dir_all(dir.join("playlists")).unwrap();
    std::fs::write(dir.join("a.mp3"), vec![0u8; 4096]).unwrap();
    std::fs::write(dir.join("b.flac"), vec![0u8; 4096]).unwrap();
    let list = dir.join("playlists/blue.m3u");
    std::fs::write(
        &list,
        "#EXTM3U\n#EXTINF:-1,Um - A\n../a.mp3\n../gone.mp3\n../b.flac\n",
    )
    .unwrap();
    let items = archr_player::app::open_items(&list);
    assert_eq!(
        items
            .iter()
            .map(|i| Path::new(&i.path).file_name().unwrap().to_owned())
            .collect::<Vec<_>>(),
        vec!["a.mp3", "b.flac"]
    );
    let one = archr_player::app::open_items(&dir.join("a.mp3"));
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].path, dir.join("a.mp3").to_string_lossy());
}
