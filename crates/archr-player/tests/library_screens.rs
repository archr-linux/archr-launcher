//! The library screens (S07a-S07i) driven with buttons against a fixture
//! index and a daemon link that records what it would send.
use archr_player::app::{capture_all, Cx, Fixture, Job};
use archr_player::daemon::DaemonLink;
use archr_player::library::{Entry, Index, LibraryHandle, MediaKind};
use archr_player::nav::{Button, ScreenId, Stack};
use archr_player::screens::{self, Search, Songs};
use archr_player_proto::{Command, Kind};
use std::path::{Path, PathBuf};

fn entry(path: &str, title: &str, artist: &str, album: &str, track: Option<u16>) -> Entry {
    let kind = archr_player::library::kind_of(Path::new(path)).expect("media path");
    Entry {
        path: PathBuf::from(path),
        kind,
        size: 100_000,
        mtime: 0,
        title: title.into(),
        artist: (!artist.is_empty()).then(|| artist.into()),
        album: (!album.is_empty()).then(|| album.into()),
        track,
        genre: None,
        year: None,
        duration: Some(200),
        has_picture: false,
        has_lyrics: false,
    }
}

fn cx_with(entries: Vec<Entry>) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.library = LibraryHandle::with_index(Index { entries });
    cx.daemon = DaemonLink::recording();
    cx
}

fn stack(cx: &mut Cx, id: ScreenId) -> Stack {
    Stack::new(screens::build(id, cx))
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx: &mut Cx| screens::build(id, cx))
}

/// The Loads sent so far: kind, item paths, start.
fn loads(cx: &Cx) -> Vec<(Kind, Vec<String>, usize)> {
    cx.daemon
        .sent()
        .iter()
        .filter_map(|c| match c {
            Command::Load {
                kind, items, start, ..
            } => Some((
                *kind,
                items.iter().map(|i| i.path.clone()).collect(),
                *start,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_on_track_loads_folder_queue_starting_there() {
    let mut cx = cx_with(vec![
        entry("/m/A/1.mp3", "One", "X", "", None),
        entry("/m/A/2.mp3", "Two", "X", "", None),
        entry("/m/A/clip.mp4", "Clip", "", "", None),
        entry("/m/A/3.flac", "Three", "X", "", None),
        entry("/m/B/4.mp3", "Four", "Y", "", None),
    ]);
    let mut s = stack(&mut cx, ScreenId::S07a);
    assert!(press(&mut s, &mut cx, Button::Down));
    assert!(press(&mut s, &mut cx, Button::A));
    assert_eq!(
        loads(&cx),
        vec![(
            Kind::Music,
            vec![
                "/m/A/1.mp3".to_string(),
                "/m/A/2.mp3".to_string(),
                "/m/A/3.flac".to_string()
            ],
            1
        )],
        "the folder's audio files, in order, starting at the one pressed"
    );
}

#[test]
fn l1_r1_cycle_tabs_in_mockup_order() {
    use ScreenId::*;
    // media.js LIB_TABS: Músicas, Vídeos, Artistas, Álbuns, Pastas (its
    // first view is Locais), Favoritas, Spotify (spotify.js, tabsSp: not
    // set up, S30a), Busca.
    let order = [S07a, S07b, S07c, S07d, S07g, S07h, S30a, S07i];
    let mut cx = cx_with(vec![entry("/m/A/1.mp3", "One", "X", "Al", Some(1))]);
    let mut s = stack(&mut cx, S07a);
    for want in &order[1..] {
        assert!(press(&mut s, &mut cx, Button::R));
        assert_eq!(s.top_id(), *want);
        assert_eq!(s.depth(), 1, "a tab replaces the one before");
    }
    for want in order[..order.len() - 1].iter().rev() {
        assert!(press(&mut s, &mut cx, Button::L));
        assert_eq!(s.top_id(), *want);
        assert_eq!(s.depth(), 1);
    }
    // Wraps both ways.
    assert!(press(&mut s, &mut cx, Button::L));
    assert_eq!(s.top_id(), S07i);
    assert!(press(&mut s, &mut cx, Button::L));
    assert_eq!(s.top_id(), S30a);
    // Left/Right move the tabs on the song lists too (controls.js, LR).
    let mut s = stack(&mut cx, S07a);
    assert!(press(&mut s, &mut cx, Button::Right));
    assert_eq!(s.top_id(), S07b);
}

#[test]
fn album_opens_tracks_in_track_order() {
    let mut cx = cx_with(vec![
        entry("/m/clube/c.flac", "Third", "Milton", "Clube", Some(3)),
        entry("/m/clube/a.flac", "First", "Milton", "Clube", Some(1)),
        entry("/m/zeta/z.flac", "Zed", "Other", "Zeta", Some(1)),
        entry("/m/clube/b.flac", "Second", "Milton", "Clube", Some(2)),
    ]);
    let mut s = stack(&mut cx, ScreenId::S07d);
    assert!(press(&mut s, &mut cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S07e);
    assert_eq!(s.depth(), 2);
    assert!(press(&mut s, &mut cx, Button::A));
    assert_eq!(
        loads(&cx),
        vec![(
            Kind::Music,
            vec![
                "/m/clube/a.flac".to_string(),
                "/m/clube/b.flac".to_string(),
                "/m/clube/c.flac".to_string()
            ],
            0
        )]
    );
    // Playing opens the player (S08a); B goes back to the album, then the
    // albums.
    assert_eq!(s.top_id(), ScreenId::S08a);
    assert!(press(&mut s, &mut cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S07e);
    assert!(press(&mut s, &mut cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S07d);
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

#[test]
fn folder_b_goes_up_then_back() {
    let t = tempfile::tempdir().unwrap();
    touch(&t.path().join("storage/roms/music/sub/x.mp3"));
    let mut cx = cx_with(Vec::new());
    cx.root = Some(t.path().to_path_buf());
    let mut s = stack(&mut cx, ScreenId::S07g);
    // Locais: the first place is the music folder.
    assert!(press(&mut s, &mut cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S07f);
    // Into "sub", up again, then back to Locais.
    assert!(press(&mut s, &mut cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S07f);
    assert!(press(&mut s, &mut cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S07f, "B first goes up a folder");
    assert!(press(&mut s, &mut cx, Button::B));
    assert_eq!(
        s.top_id(),
        ScreenId::S07g,
        "at the place's root B goes back"
    );
    assert_eq!(s.depth(), 1);
}

#[test]
fn m3u_in_folder_loads_playlist() {
    let t = tempfile::tempdir().unwrap();
    let music = t.path().join("storage/roms/music");
    touch(&music.join("a.mp3"));
    touch(&music.join("sub/b.flac"));
    touch(&music.join("c.mp4"));
    let elsewhere = t.path().join("elsewhere/d.ogg");
    touch(&elsewhere);
    std::fs::write(
        music.join("list.m3u"),
        format!(
            "#EXTM3U\n#EXTINF:1,A\na.mp3\r\nsub/b.flac\nhttp://example.invalid/stream.mp3\nc.mp4\nmissing.mp3\n{}\n",
            elsewhere.display()
        ),
    )
    .unwrap();
    let mut cx = cx_with(Vec::new());
    cx.root = Some(t.path().to_path_buf());
    let mut s = stack(&mut cx, ScreenId::S07g);
    assert!(press(&mut s, &mut cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S07f);
    // Folders first ("sub"), then the playlist.
    assert!(press(&mut s, &mut cx, Button::Down));
    assert!(press(&mut s, &mut cx, Button::A));
    let p = |p: &Path| p.to_string_lossy().into_owned();
    assert_eq!(
        loads(&cx),
        vec![(
            Kind::Music,
            vec![
                p(&music.join("a.mp3")),
                p(&music.join("sub/b.flac")),
                p(&elsewhere)
            ],
            0
        )],
        "only local audio files that exist"
    );
}

/// Types `ch` on the search keyboard by walking to its key.
fn type_char(search: &mut Search, cx: &mut Cx, ch: &'static str) {
    use archr_player::nav::Screen;
    use archr_ui::keyboard::Key;
    let rows = search.keyboard().rows();
    let (row, col) = rows
        .iter()
        .enumerate()
        .find_map(|(r, keys)| {
            keys.iter()
                .position(|k| *k == Key::Char(ch))
                .map(|c| (r, c))
        })
        .expect("key on the letters layer");
    for _ in 0..rows.len() {
        if search.keyboard().selected().0 == row {
            break;
        }
        search.input(Button::Down, cx);
    }
    for _ in 0..rows[row].len() {
        if search.keyboard().selected().1 == col {
            break;
        }
        search.input(Button::Right, cx);
    }
    assert_eq!(search.keyboard().selected(), (row, col));
    search.input(Button::A, cx);
}

#[test]
fn search_filters_as_typed() {
    use archr_player::nav::Screen;
    let mut cx = cx_with(vec![
        entry("/m/a/1.mp3", "Elis 1", "", "", None),
        entry("/m/a/2.mp3", "Eleanor", "", "", None),
        entry("/m/a/3.mp3", "Bem", "", "", None),
        entry("/m/a/4.mp3", "Zap", "", "", None),
    ]);
    let mut search = Search::new(&mut cx);
    assert_eq!(search.results().len(), 0, "nothing listed before typing");
    type_char(&mut search, &mut cx, "e");
    assert_eq!(search.query(), "e");
    assert_eq!(search.results().len(), 3);
    type_char(&mut search, &mut cx, "l");
    assert_eq!(search.query(), "el");
    assert_eq!(search.results(), &[0, 1]);
    // X erases one letter, R1 clears.
    search.input(Button::X, &mut cx);
    assert_eq!(search.query(), "e");
    assert_eq!(search.results().len(), 3);
    search.input(Button::R, &mut cx);
    assert_eq!(search.query(), "");
    assert_eq!(search.results().len(), 0);
}

/// S07i's keyboard is the mock-up's (`KB_ALPHA` plus espaço, Limpar,
/// Buscar): five rows of 34 px keys 6 px apart, each filling the width
/// between the margins, the last ending on the footer; Limpar empties.
#[test]
fn search_keyboard_follows_the_mockup() {
    use archr_player::nav::Screen;
    use archr_ui::keyboard::{Key, Mode};
    for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
        let mut cx = cx_with(vec![entry("/m/a/1.mp3", "Çava 7", "", "", None)]);
        cx.m = archr_player::layout::metrics(w, h);
        let mut search = Search::new(&mut cx);
        assert_eq!(search.keyboard().mode, Mode::Search);
        let m = cx.m;
        let bottom = h as i32 - m.foot_h;
        let rects = screens::search_key_rects(&m, search.keyboard(), bottom);
        assert_eq!(rects.len(), 5, "{w}x{h}");
        for (r, row) in rects.iter().enumerate() {
            let first = row.first().unwrap();
            let last = row.last().unwrap();
            assert_eq!(first.x(), m.pad, "{w}x{h} row {r} starts at the margin");
            assert!(
                (last.right() - (w as i32 - m.pad)).abs() <= 1,
                "{w}x{h} row {r} ends at the margin: {}",
                last.right()
            );
            assert_eq!(first.height() as i32, m.px(34.));
            for pair in row.windows(2) {
                assert!((pair[1].x() - pair[0].right() - m.px(6.)).abs() <= 1);
            }
        }
        assert_eq!(rects[4].last().unwrap().bottom(), bottom);
        // espaço 4, Limpar 2, Buscar 2.4.
        let bw: Vec<f32> = rects[4].iter().map(|r| r.width() as f32).collect();
        assert!((bw[0] / bw[1] - 2.).abs() < 0.05, "{bw:?}");
        assert!((bw[2] / bw[1] - 1.2).abs() < 0.05, "{bw:?}");
        type_char(&mut search, &mut cx, "ç");
        type_char(&mut search, &mut cx, "7");
        assert_eq!(search.query(), "ç7");
        // Limpar, then Buscar's neighbour: walk down to the last row.
        for _ in 0..5 {
            if search.keyboard().selected().0 == 4 {
                break;
            }
            search.input(Button::Down, &mut cx);
        }
        while search.keyboard().rows()[4][search.keyboard().selected().1] != Key::Clear {
            search.input(Button::Right, &mut cx);
        }
        search.input(Button::A, &mut cx);
        assert_eq!(search.query(), "", "Limpar empties the field");
        assert!(search.results().is_empty());
    }
}

#[test]
fn favorites_tab_lists_only_favorites() {
    let mut cx = cx_with(vec![
        entry("/m/a/1.mp3", "One", "", "", None),
        entry("/m/a/2.mp3", "Two", "", "", None),
        entry("/m/b/3.mp3", "Three", "", "", None),
    ]);
    cx.favorites.toggle(Path::new("/m/a/2.mp3"));
    cx.favorites.toggle(Path::new("/m/b/3.mp3"));
    let songs = Songs::new(&mut cx, ScreenId::S07h);
    assert_eq!(songs.items(), &[1, 2]);
    let mut s = Stack::new(Box::new(songs));
    assert!(press(&mut s, &mut cx, Button::A));
    let sent = loads(&cx);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1[sent[0].2], "/m/a/2.mp3");
}

#[test]
fn empty_library_shows_empty_state_not_panic() {
    use ScreenId::*;
    let mut cx = cx_with(Vec::new());
    let t = tempfile::tempdir().unwrap();
    cx.root = Some(t.path().to_path_buf());
    let buttons = [
        Button::Up,
        Button::Down,
        Button::Left,
        Button::Right,
        Button::A,
        Button::X,
        Button::Y,
        Button::Start,
        Button::Select,
        Button::Up,
        Button::A,
    ];
    for id in [S07a, S07b, S07c, S07d, S07e, S07f, S07g, S07h, S07i] {
        let mut s = stack(&mut cx, id);
        for b in buttons {
            press(&mut s, &mut cx, b);
        }
    }
    assert!(loads(&cx).is_empty(), "nothing to play");

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/arch-player-captures");
    let jobs: Vec<Job> = [S07a, S07b, S07h]
        .into_iter()
        .map(|id| Job {
            id,
            w: 640,
            h: 480,
            out: dir.join(format!("empty-{}.png", id.code())),
            fixture: Fixture::Empty,
        })
        .collect();
    let drawn = capture_all(&jobs).unwrap();
    let says = |boxes: &[archr_player::app::TextBox], key: &str| {
        let text = cx.t(key);
        boxes.iter().any(|b| b.text == text)
    };
    assert!(says(&drawn[0], "player.empty.music"));
    assert!(says(&drawn[1], "player.empty.videos"));
    assert!(says(&drawn[2], "player.empty.favorites"));
}

#[test]
fn daemon_away_shows_toast_on_play() {
    let mut cx = cx_with(vec![entry("/m/a/1.mp3", "One", "", "", None)]);
    cx.daemon = DaemonLink::offline();
    let mut s = stack(&mut cx, ScreenId::S07a);
    assert!(press(&mut s, &mut cx, Button::A));
    let toast = cx.toast.as_ref().expect("a toast");
    assert_eq!(toast.text, cx.t("player.daemon.away"));
    assert_eq!(s.top_id(), ScreenId::S07a, "stays on the list");
    let _ = MediaKind::Audio;
}

#[test]
fn side_and_album_lines_show_genre_and_year() {
    use archr_player::nav::Screen;
    use archr_player::screens::{Album, Open};
    let tagged = |path, title, album, track, genre: Option<&str>, year| {
        let mut e = entry(path, title, "Milton", album, track);
        e.genre = genre.map(Into::into);
        e.year = year;
        e
    };
    let mut cx = cx_with(vec![
        tagged(
            "/m/elis/aguas.flac",
            "Águas",
            "Elis & Tom",
            Some(1),
            Some("MPB"),
            Some(1974),
        ),
        tagged(
            "/m/clube/cais.flac",
            "Cais",
            "Clube da Esquina",
            Some(2),
            None,
            Some(1972),
        ),
        tagged(
            "/m/clube/trem.flac",
            "Trem",
            "Clube da Esquina",
            Some(3),
            Some("MPB"),
            None,
        ),
        tagged("/m/x/bare.mp3", "Bare", "", None, None, None),
    ]);
    // S07a: "MPB · 1974 · FLAC"; nothing known: the format alone.
    let mut songs = Songs::new(&mut cx, ScreenId::S07a);
    assert_eq!(songs.side_texts(&cx).unwrap()[2], "MPB · 1974 · FLAC");
    songs.input(Button::Down, &mut cx);
    assert_eq!(songs.side_texts(&cx).unwrap()[2], "1972 · FLAC");
    songs.input(Button::Down, &mut cx);
    songs.input(Button::Down, &mut cx);
    assert_eq!(songs.side_texts(&cx).unwrap()[2], "MP3");

    // S07h: "Clube da Esquina · 1972".
    cx.favorites.toggle(Path::new("/m/clube/cais.flac"));
    let favs = Songs::new(&mut cx, ScreenId::S07h);
    assert_eq!(favs.side_texts(&cx).unwrap()[2], "Clube da Esquina · 1972");

    // S07e: "MPB · 1972 · 2 faixas", each from the first track that has it.
    cx.pending = Some(Open::Album {
        artist: "Milton".into(),
        album: "Clube da Esquina".into(),
    });
    let album = Album::new(&mut cx);
    assert_eq!(album.detail(&cx), "MPB · 1972 · 2 faixas");
}

#[test]
fn footer_chip_only_while_something_is_open() {
    use archr_player::chrome::chip_item;
    use archr_player_proto::{Item, Snapshot};
    let mut cx = cx_with(Vec::new());
    assert!(chip_item(&cx).is_none(), "nothing loaded");
    let item = Item {
        path: "/storage/roms/music/a.flac".into(),
        title: Some("A".into()),
        artist: None,
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    };
    cx.now_playing = Some(Snapshot {
        kind: Some(Kind::Music),
        playing: true,
        item: Some(item.clone()),
        ..Snapshot::default()
    });
    assert_eq!(chip_item(&cx), Some(&item), "playing");
    cx.now_playing.as_mut().unwrap().playing = false;
    assert_eq!(chip_item(&cx), Some(&item), "paused");
    // Stopped (S07a on .10 showed a bench video the daemon had stopped):
    // the mock-up's footer has no chip when nothing plays.
    cx.now_playing.as_mut().unwrap().stopped = true;
    assert_eq!(chip_item(&cx), None, "stopped");
}
