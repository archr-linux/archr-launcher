//! The music player (S08a-S08d) driven with buttons against a daemon link
//! that records what it would send, and lyrics and folders on a temporary
//! disk.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use archr_player::screens::music::{MusicScreen, MusicTab};
use archr_player_proto::{Command, Event, Item, Kind, Snapshot};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TABS: [MusicTab; 4] = [
    MusicTab::NowPlaying,
    MusicTab::Lyrics,
    MusicTab::Queue,
    MusicTab::Folder,
];

fn item(path: &Path) -> Item {
    Item {
        path: path.to_string_lossy().into_owned(),
        title: path.file_stem().map(|s| s.to_string_lossy().into_owned()),
        artist: Some("Artist".into()),
        album: Some("Album".into()),
        headers: Vec::new(),
        variants: Vec::new(),
    }
}

fn snapshot(path: &Path, pos: f64, queue_len: usize) -> Snapshot {
    Snapshot {
        kind: Some(Kind::Music),
        playing: true,
        index: 0,
        queue_len,
        item: Some(item(path)),
        pos,
        dur: Some(200.),
        ..Snapshot::default()
    }
}

/// A context playing `path` at `pos`, with a queue of `queue` items
/// (`path` first) the daemon announced.
fn cx_playing(path: &Path, pos: f64, queue: usize) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    let items: Vec<Item> = (0..queue)
        .map(|n| {
            if n == 0 {
                item(path)
            } else {
                item(&PathBuf::from(format!("/m/q/{n}.mp3")))
            }
        })
        .collect();
    cx.daemon.feed(Event::Queue { items, index: 0 });
    cx.now_playing = Some(snapshot(path, pos, queue));
    cx
}

fn last(cx: &Cx) -> Option<Command> {
    cx.daemon.sent().last().cloned()
}

#[test]
fn start_sends_toggle() {
    for tab in TABS {
        let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
        let mut s = MusicScreen::new(&mut cx, tab);
        s.input(Button::Start, &mut cx);
        assert_eq!(last(&cx), Some(Command::Toggle), "START on {tab:?}");
    }
    // A pauses where it does not play a row (controls.js music, lyrics).
    for tab in [MusicTab::NowPlaying, MusicTab::Lyrics] {
        let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
        let mut s = MusicScreen::new(&mut cx, tab);
        s.input(Button::A, &mut cx);
        assert_eq!(last(&cx), Some(Command::Toggle), "A on {tab:?}");
    }
}

#[test]
fn l1_sends_prev_r1_sends_next() {
    for tab in TABS {
        let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
        let mut s = MusicScreen::new(&mut cx, tab);
        s.input(Button::L, &mut cx);
        assert_eq!(last(&cx), Some(Command::Prev), "L1 on {tab:?}");
        s.input(Button::R, &mut cx);
        assert_eq!(last(&cx), Some(Command::Next), "R1 on {tab:?}");
    }
}

#[test]
fn left_right_seek_10_s() {
    for tab in TABS {
        let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 50., 3);
        let mut s = MusicScreen::new(&mut cx, tab);
        s.input(Button::Left, &mut cx);
        assert_eq!(
            last(&cx),
            Some(Command::Seek {
                secs: -10.,
                relative: true
            }),
            "Left on {tab:?}"
        );
        s.input(Button::Right, &mut cx);
        assert_eq!(
            last(&cx),
            Some(Command::Seek {
                secs: 10.,
                relative: true
            }),
            "Right on {tab:?}"
        );
    }
}

#[test]
fn queue_y_removes_selected_when_more_than_one() {
    let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
    let mut s = MusicScreen::new(&mut cx, MusicTab::Queue);
    assert_eq!(s.queue_focus(), 0, "the queue opens on what plays");
    s.input(Button::Down, &mut cx);
    s.input(Button::Y, &mut cx);
    assert_eq!(last(&cx), Some(Command::QueueRemove { index: 1 }));

    let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 1);
    let mut s = MusicScreen::new(&mut cx, MusicTab::Queue);
    s.input(Button::Y, &mut cx);
    assert!(
        cx.daemon.sent().is_empty(),
        "the last item stays: {:?}",
        cx.daemon.sent()
    );
}

#[test]
fn queue_l2_r2_move_selected() {
    let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
    let mut s = MusicScreen::new(&mut cx, MusicTab::Queue);
    s.input(Button::Down, &mut cx);
    s.trigger(Trigger::R2, &mut cx);
    assert_eq!(last(&cx), Some(Command::QueueMove { from: 1, to: 2 }));
    assert_eq!(s.queue_focus(), 2, "the focus goes with the item");
    s.trigger(Trigger::R2, &mut cx);
    assert_eq!(cx.daemon.sent().len(), 1, "nothing past the end");
    s.trigger(Trigger::L2, &mut cx);
    assert_eq!(last(&cx), Some(Command::QueueMove { from: 2, to: 1 }));
    assert_eq!(s.queue_focus(), 1);
    // Not on the other tabs.
    let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
    let mut s = MusicScreen::new(&mut cx, MusicTab::NowPlaying);
    s.trigger(Trigger::R2, &mut cx);
    assert!(cx.daemon.sent().is_empty());
}

#[test]
fn folder_a_plays_b_goes_up() {
    let tmp = tempfile::tempdir().unwrap();
    let album = tmp.path().join("music/Album");
    std::fs::create_dir_all(album.join("Disc 2")).unwrap();
    for name in ["01 One.mp3", "02 Two.mp3", "notes.txt", "clip.mp4"] {
        std::fs::write(album.join(name), b"x").unwrap();
    }
    let playing = album.join("02 Two.mp3");
    let mut cx = cx_playing(&playing, 10., 2);
    let mut s = MusicScreen::new(&mut cx, MusicTab::Folder);
    assert_eq!(
        s.folder_dir(),
        Some(album.as_path()),
        "opens where it plays"
    );
    // Disc 2, 01 One, 02 Two: the focus on what plays.
    assert_eq!(s.folder_focus(), 2);
    s.input(Button::Up, &mut cx);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    match last(&cx) {
        Some(Command::Load {
            kind, items, start, ..
        }) => {
            assert_eq!(kind, Kind::Music);
            let paths: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
            assert_eq!(
                paths,
                vec![
                    album.join("01 One.mp3").to_str().unwrap(),
                    playing.to_str().unwrap()
                ],
                "the folder's songs, no video"
            );
            assert_eq!(start, 0);
        }
        other => panic!("A on a song loads its folder: {other:?}"),
    }
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Stay));
    assert_eq!(s.folder_dir(), Some(tmp.path().join("music").as_path()));
    assert_eq!(s.folder_focus(), 0, "the folder it came from");
}

fn lyrics_song(dir: &Path, name: &str, lrc: Option<&str>) -> PathBuf {
    let song = dir.join(format!("{name}.mp3"));
    std::fs::write(&song, b"x").unwrap();
    if let Some(text) = lrc {
        std::fs::write(dir.join(format!("{name}.lrc")), text).unwrap();
    }
    song
}

#[test]
fn lyrics_highlight_follows_position() {
    let tmp = tempfile::tempdir().unwrap();
    let song = lyrics_song(
        tmp.path(),
        "song",
        Some("[ar:Someone]\n[00:10.00]one\n[00:20.00]two\n[00:30.00]three\n"),
    );
    let mut cx = cx_playing(&song, 5., 1);
    let mut s = MusicScreen::new(&mut cx, MusicTab::Lyrics);
    let now = Instant::now();
    s.observe(&cx, now);
    assert_eq!(s.lyrics().map(|l| l.lines.len()), Some(3));
    assert_eq!(s.highlighted(), None, "before the first line");
    for (pos, want) in [
        (10., Some(0)),
        (25., Some(1)),
        (31., Some(2)),
        (12., Some(0)),
    ] {
        cx.now_playing.as_mut().unwrap().pos = pos;
        s.observe(&cx, now);
        assert_eq!(s.highlighted(), want, "at {pos} s");
    }
}

#[test]
fn plain_lyrics_scroll_with_up_down() {
    let tmp = tempfile::tempdir().unwrap();
    let song = lyrics_song(tmp.path(), "song", Some("one\ntwo\nthree\nfour\n"));
    let mut cx = cx_playing(&song, 5., 1);
    let mut s = MusicScreen::new(&mut cx, MusicTab::Lyrics);
    assert_eq!(s.lyric_top(), 0);
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    assert_eq!(s.lyric_top(), 2);
    s.input(Button::Up, &mut cx);
    assert_eq!(s.lyric_top(), 1);
    for _ in 0..3 {
        s.input(Button::Up, &mut cx);
    }
    assert_eq!(s.lyric_top(), 0, "not above the first line");
    for _ in 0..10 {
        s.input(Button::Down, &mut cx);
    }
    assert_eq!(s.lyric_top(), 3, "not past the last line");
    assert_eq!(s.highlighted(), None, "plain lyrics have no current line");
}

#[test]
fn track_change_resets_lyrics_and_cover() {
    let tmp = tempfile::tempdir().unwrap();
    let first = lyrics_song(tmp.path(), "first", Some("one\ntwo\nthree\n"));
    let second = lyrics_song(tmp.path(), "second", None);
    let mut cx = cx_playing(&first, 5., 2);
    let mut s = MusicScreen::new(&mut cx, MusicTab::Lyrics);
    s.input(Button::Down, &mut cx);
    assert_eq!(s.lyric_top(), 1);
    assert_eq!(s.track(), Some(first.as_path()));
    let now = Instant::now();
    s.drawn(now);
    cx.now_playing = Some(snapshot(&second, 0., 2));
    s.observe(&cx, now);
    assert!(s.dirty(), "a new song is drawn at once");
    assert_eq!(
        s.track(),
        Some(second.as_path()),
        "the cover asked is the new song's"
    );
    assert_eq!(s.lyrics(), None, "no lyrics of the song before");
    assert_eq!(s.lyric_top(), 0);
    assert_eq!(s.highlighted(), None);
}

#[test]
fn no_redraw_when_position_unchanged() {
    let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
    let mut s = MusicScreen::new(&mut cx, MusicTab::NowPlaying);
    let t0 = Instant::now();
    s.observe(&cx, t0);
    s.drawn(t0);
    assert!(!s.dirty());
    // The same state again: nothing to draw.
    s.playback(&cx);
    s.observe(&cx, t0);
    assert!(!s.dirty(), "same position");
    // A tenth of a second later: the same second, the same bar.
    cx.now_playing.as_mut().unwrap().pos = 10.1;
    s.observe(&cx, t0 + Duration::from_millis(100));
    assert!(!s.dirty(), "same second and bar");
    // A new second 150 ms after the last frame: put off to 250 ms after it.
    cx.now_playing.as_mut().unwrap().pos = 11.;
    s.observe(&cx, t0 + Duration::from_millis(150));
    assert!(!s.dirty(), "at most 4 redraws a second");
    assert_eq!(s.wake_at(), Some(t0 + Duration::from_millis(250)));
    // Past the 250 ms: drawn.
    cx.now_playing.as_mut().unwrap().pos = 12.;
    s.observe(&cx, t0 + Duration::from_millis(300));
    assert!(s.dirty());
}

#[test]
fn caps_line_has_album_and_year_from_library() {
    use archr_player::library::{Entry, Index, LibraryHandle, MediaKind};
    let path = PathBuf::from("/m/elis/Águas de Março.flac");
    let mut cx = cx_playing(&path, 81., 1);
    cx.library = LibraryHandle::with_index(Index {
        entries: vec![Entry {
            path: path.clone(),
            kind: MediaKind::Audio,
            size: 100_000,
            mtime: 0,
            title: "Águas de Março".into(),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            track: None,
            genre: Some("MPB".into()),
            year: Some(1974),
            duration: Some(212),
            has_picture: false,
            has_lyrics: false,
        }],
    });
    let m = MusicScreen::new(&mut cx, MusicTab::NowPlaying);
    assert_eq!(m.caps(), "ALBUM · 1974");
    // A song the library does not know: the album alone.
    let other = PathBuf::from("/m/x/other.flac");
    cx.now_playing = Some(snapshot(&other, 0., 1));
    let mut m = m;
    m.observe(&cx, Instant::now());
    assert_eq!(m.caps(), "ALBUM");
}

#[test]
fn third_pill_is_bit_depth_else_kbps() {
    use archr_player::fixture::flac_header;
    use archr_player_proto::AudioInfo;
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, bits: u8| {
        let path = dir.path().join(name);
        let mut bytes = flac_header(44_100, 2, bits, 44_100 * 212);
        bytes.resize(bytes.len() + 4096, 0);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let (flac16, flac24) = (write("cd.flac", 16), write("hi-res.flac", 24));
    let audio = |bits: Option<u8>, float: bool| AudioInfo {
        codec: "flac".into(),
        rate: 44_100,
        channels: 2,
        bitrate: Some(921_000),
        bits,
        float,
    };
    let pills_with = |path: &Path, a: AudioInfo| {
        let mut cx = cx_playing(path, 81., 1);
        cx.now_playing.as_mut().unwrap().audio = Some(a);
        MusicScreen::new(&mut cx, MusicTab::NowPlaying)
            .pills()
            .to_vec()
    };
    assert_eq!(
        pills_with(&flac16, audio(Some(16), false)),
        ["FLAC", "44,1 kHz", "16 bit", "Estéreo"]
    );
    // FFmpeg decodes a 24-bit FLAC as s32: the pill is the file's depth.
    assert_eq!(pills_with(&flac24, audio(Some(32), false))[2], "24 bit");
    assert_eq!(pills_with(&flac24, audio(None, false))[2], "24 bit");
    // A file with no depth of its own (lossy, or not readable): the
    // bitrate, whatever the decoder's samples are.
    let mp3 = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/id3v23.mp3");
    assert_eq!(pills_with(&mp3, audio(Some(16), false))[2], "921 kbps");
    assert_eq!(pills_with(&mp3, audio(Some(32), true))[2], "921 kbps");
    let gone = dir.path().join("gone.flac");
    assert_eq!(pills_with(&gone, audio(Some(16), false))[2], "921 kbps");
}

/// Down takes the focus from the progress bar (Left/Right seek) to the
/// buttons (shuffle, previous, play, next, repeat), where Left/Right pick
/// and A acts; Up gives it back. Shuffle and repeat are reachable on the
/// player itself (owner, 2026-12-10), not only in Options.
#[test]
fn down_reaches_shuffle_and_repeat() {
    let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
    let mut s = MusicScreen::new(&mut cx, MusicTab::NowPlaying);
    assert_eq!(s.buttons_focus(), None, "the bar has the focus first");
    s.input(Button::Left, &mut cx);
    assert!(matches!(last(&cx), Some(Command::Seek { secs, relative: true }) if secs == -10.));
    s.input(Button::Down, &mut cx);
    assert_eq!(s.buttons_focus(), Some(2), "on play/pause");
    s.input(Button::Left, &mut cx);
    s.input(Button::Left, &mut cx);
    s.input(Button::Left, &mut cx);
    assert_eq!(s.buttons_focus(), Some(0), "shuffle, no wrap");
    let sent = cx.daemon.sent().len();
    s.input(Button::Left, &mut cx);
    assert_eq!(
        cx.daemon.sent().len(),
        sent,
        "Left on the buttons does not seek"
    );
    s.input(Button::A, &mut cx);
    assert_eq!(last(&cx), Some(Command::SetShuffle { on: true }));
    for _ in 0..4 {
        s.input(Button::Right, &mut cx);
    }
    assert_eq!(s.buttons_focus(), Some(4));
    s.input(Button::A, &mut cx);
    assert_eq!(
        last(&cx),
        Some(Command::SetRepeat {
            mode: archr_player_proto::Repeat::One
        }),
        "repeat cycles off, track, queue as KPlayer"
    );
    s.input(Button::Left, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(last(&cx), Some(Command::Next));
    s.input(Button::Up, &mut cx);
    assert_eq!(s.buttons_focus(), None);
    s.input(Button::A, &mut cx);
    assert_eq!(
        last(&cx),
        Some(Command::Toggle),
        "A on the bar still pauses"
    );
}

/// The visualizer (S08e) is reached from the player: R2, free outside the
/// queue (where L2/R2 move the item), opens it; S08a's footer says so.
/// It was built but nothing led to it (walk on the .10, step 12).
#[test]
fn r2_opens_the_visualizer_and_the_footer_says_so() {
    for tab in [MusicTab::NowPlaying, MusicTab::Lyrics, MusicTab::Folder] {
        let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
        let mut s = MusicScreen::new(&mut cx, tab);
        assert!(
            matches!(s.trigger(Trigger::R2, &mut cx), Nav::Push(ScreenId::S08e)),
            "R2 on {tab:?}"
        );
        assert!(cx.daemon.sent().is_empty(), "nothing sent on {tab:?}");
    }
    let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
    let s = MusicScreen::new(&mut cx, MusicTab::NowPlaying);
    assert!(
        s.hints()
            .iter()
            .any(|h| *h == (Hint::R2, "player.hint.visuals")),
        "{:?}",
        s.hints()
    );
    // In the queue R2 still moves the item.
    let mut cx = cx_playing(Path::new("/m/a/1.mp3"), 10., 3);
    let mut s = MusicScreen::new(&mut cx, MusicTab::Queue);
    s.input(Button::Down, &mut cx);
    assert!(matches!(s.trigger(Trigger::R2, &mut cx), Nav::Stay));
}
