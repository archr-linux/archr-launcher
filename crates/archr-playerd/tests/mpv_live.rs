//! On a console only: `mpv_live --ignored` with archr-playerd's media in
//! $ARCHR_PLAYER_MEDIA (default /storage/arch-player-test): cover.flac (a
//! FLAC with an embedded picture), big-cover-24.flac (a 24-bit FLAC with a
//! 3000x3000 cover), h264-480p.mp4 and tracks-480p.mkv (two
//! audio tracks, a Portuguese subtitle not flagged default). Speaker muted
//! first.
//! The video cases need the session (WAYLAND_DISPLAY, XDG_RUNTIME_DIR).

use archr_player_proto::{decode_reply, Item, Kind, Reply, Snapshot};
use archr_playerd::engine::Engine;
use archr_playerd::eq;
use archr_playerd::gpu::{detect, hwdec_for};
use archr_playerd::mpv::Mpv;
use archr_playerd::resume::ResumeStore;
use archr_playerd::state::{Player, Power};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

fn media(name: &str) -> Item {
    let dir = std::env::var("ARCHR_PLAYER_MEDIA").unwrap_or("/storage/arch-player-test".into());
    let path = format!("{dir}/{name}");
    assert!(Path::new(&path).exists(), "{path} missing");
    Item {
        path,
        title: None,
        artist: None,
        album: None,
        headers: Vec::new(),
    }
}

fn engine() -> (Mpv, &'static str) {
    let compat = std::fs::read_to_string("/proc/device-tree/compatible").unwrap_or_default();
    let hwdec = hwdec_for(detect(Path::new("/sys"), &compat));
    (Mpv::new(hwdec), hwdec)
}

/// Polls for `secs`, failing on an error end of file.
fn run(m: &mut Mpv, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for e in m.poll(Duration::from_millis(100)) {
            if let archr_playerd::engine::EngineEvent::EndOfFile { error: Some(e) } = e {
                panic!("playback error: {e}");
            }
        }
    }
}

#[test]
#[ignore]
fn music_with_cover_opens_no_window() {
    let (mut m, _) = engine();
    m.open(&media("cover.flac"), Kind::Music, 0.0).unwrap();
    for _ in 0..10 {
        run(&mut m, 0);
        run(&mut m, 1);
        assert_eq!(m.get_string("vo-configured").as_deref(), Some("no"));
    }
    assert!(m.get_string("time-pos").is_some(), "the music did not play");
}

#[test]
#[ignore]
fn video_reports_hwdec_from_table() {
    let (mut m, hwdec) = engine();
    m.open(&media("h264-480p.mp4"), Kind::Video, 0.0).unwrap();
    run(&mut m, 4);
    assert_eq!(m.get_string("hwdec").as_deref(), Some(hwdec));
    assert_eq!(m.get_string("vo-configured").as_deref(), Some("yes"));
    let current = m.get_string("hwdec-current").unwrap_or_else(|| "no".into());
    eprintln!("hwdec={hwdec} hwdec-current={current}");
    if hwdec == "no" {
        assert_eq!(current, "no");
    }
}

#[test]
#[ignore]
fn eq_preset_applies() {
    let (mut m, _) = engine();
    m.open(&media("cover.flac"), Kind::Music, 0.0).unwrap();
    m.set_af("eq", eq::filter("rock").unwrap().as_deref());
    run(&mut m, 2);
    let af = m.get_string("af").unwrap_or_default();
    assert!(af.contains("@eq"), "af = {af}");
    m.set_af("eq", None);
    assert!(!m.get_string("af").unwrap_or_default().contains("@eq"));
}

/// The overlay mpv composites (`overlay-add`, Command::Overlay): a bar in
/// /dev/shm shown over a playing video and taken away, the video playing
/// on throughout. The app draws its controls on a layer instead
/// (spike-video.md, overlay = layer); this keeps the daemon's command
/// honest.
#[test]
#[ignore]
fn video_with_overlay_shows_and_clears() {
    use archr_playerd::engine::OverlaySpec;
    let (mut m, _) = engine();
    m.open(&media("h264-480p.mp4"), Kind::Video, 0.0).unwrap();
    run(&mut m, 2);
    let (w, h) = (640u32, 120u32);
    let path = "/dev/shm/archr-player-osd-test";
    // Opaque white, premultiplied BGRA.
    std::fs::write(path, vec![0xFFu8; (w * h * 4) as usize]).unwrap();
    let spec = OverlaySpec {
        path: path.into(),
        x: 0,
        y: 0,
        w,
        h,
        stride: w * 4,
    };
    let before: f64 = m.get_string("time-pos").unwrap().parse().unwrap();
    m.overlay(Some(&spec));
    run(&mut m, 2);
    m.overlay(None);
    run(&mut m, 2);
    let after: f64 = m.get_string("time-pos").unwrap().parse().unwrap();
    let _ = std::fs::remove_file(path);
    assert!(
        after - before >= 3.0,
        "the video stalled: {before} -> {after}"
    );
    assert_eq!(m.get_string("vo-configured").as_deref(), Some("yes"));
}

/// F072: the first press marks A, the second B, the third clears both.
#[test]
#[ignore]
fn ab_loop_sets_both_points() {
    let (mut m, _) = engine();
    m.open(&media("h264-480p.mp4"), Kind::Video, 0.0).unwrap();
    run(&mut m, 2);
    m.ab_loop();
    run(&mut m, 2);
    m.ab_loop();
    run(&mut m, 0);
    let a = m.get_string("ab-loop-a").unwrap_or_default();
    let b = m.get_string("ab-loop-b").unwrap_or_default();
    assert!(a.parse::<f64>().is_ok(), "ab-loop-a = {a}");
    assert!(b.parse::<f64>().is_ok(), "ab-loop-b = {b}");
    assert!(b.parse::<f64>().unwrap() > a.parse::<f64>().unwrap());
    m.ab_loop();
    run(&mut m, 0);
    assert_eq!(m.get_string("ab-loop-a").as_deref(), Some("no"));
}

/// The tracks reach the engine's events: a video reports its size and
/// at least its audio track.
#[test]
#[ignore]
fn video_reports_tracks() {
    use archr_playerd::engine::EngineEvent;
    let (mut m, _) = engine();
    m.open(&media("h264-480p.mp4"), Kind::Video, 0.0).unwrap();
    let end = Instant::now() + Duration::from_secs(4);
    let mut seen = None;
    while Instant::now() < end && seen.is_none() {
        for e in m.poll(Duration::from_millis(100)) {
            if let EngineEvent::Tracks { video, tracks } = e {
                if video.is_some() {
                    seen = Some((video, tracks));
                }
            }
        }
    }
    let (video, tracks) = seen.expect("no track list");
    let video = video.unwrap();
    assert!(video.w > 0 && video.h > 0, "{video:?}");
    assert!(!tracks.is_empty(), "{tracks:?}");
}

/// Follow-up (c): mpv's `audio-params/format` reaches AudioInfo as a bit
/// depth (FLAC decodes to integer samples, never float).
#[test]
#[ignore]
fn flac_reports_bit_depth() {
    let (mut m, _) = engine();
    m.open(&media("cover.flac"), Kind::Music, 0.0).unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    let mut audio = None;
    while Instant::now() < end && audio.is_none() {
        for e in m.poll(Duration::from_millis(100)) {
            if let archr_playerd::engine::EngineEvent::AudioInfo(a) = e {
                if a.bits.is_some() {
                    audio = Some(a);
                }
            }
        }
    }
    let a = audio.expect("no AudioInfo with a bit depth");
    assert!(matches!(a.bits, Some(16 | 24 | 32)), "{a:?}");
    assert!(!a.float, "{a:?}");
}

/// The subtitle mpv picked by itself once `item` opened (None: off).
fn sid_after_open(m: &mut Mpv, item: &Item) -> Option<String> {
    m.open(item, Kind::Video, 0.0).unwrap();
    let end = Instant::now() + Duration::from_secs(4);
    while Instant::now() < end && m.get_string("time-pos").is_none() {
        run(m, 0);
    }
    run(m, 1);
    m.get_string("current-tracks/sub/id")
}

/// Follow-up (q): tracks-480p.mkv (audio por default + eng, one subtitle
/// por without the default flag, as on .10) shows its subtitle to a
/// Portuguese user and none to an English one.
#[test]
#[ignore]
fn subtitle_in_the_user_language_is_picked() {
    let (mut m, _) = engine();
    m.set_sub_langs("pt-BR,pt,por");
    let sid = sid_after_open(&mut m, &media("tracks-480p.mkv"));
    assert!(sid.is_some(), "no subtitle picked for pt_BR");
    m.stop();
    m.set_sub_langs("en-US,en,eng");
    let sid = sid_after_open(&mut m, &media("tracks-480p.mkv"));
    assert_eq!(sid, None, "a por subtitle with no default flag for en_US");
}

/// Follow-up (n): opens `name`, plays `secs`, then gives back what the
/// file before it left, as the daemon does after each change.
fn play_then_release(m: &mut Mpv, name: &str, kind: Kind, secs: u64) {
    m.open(&media(name), kind, 0.0).unwrap();
    run(m, secs);
    m.release_memory();
}

fn rss_mib() -> (u64, u64, u64) {
    let (rss, anon, file) = archr_playerd::mem::rss_kib().expect("/proc/self/status");
    (rss / 1024, anon / 1024, file / 1024)
}

/// Follow-up (n): track changes do not pile up in the heap (on .10 the
/// daemon grew from 60 to 98 MB in 6 min of music). Every song of the
/// media folder (ARCHR_PLAYER_SONGS, default /storage/ap-mem) 3 s each,
/// three times over: the heap ends near where the first song left it
/// (.14, 14 songs: with glibc's defaults 19 MiB anon after the first song,
/// 46 after one round and there on; tuned, 25 and flat).
#[test]
#[ignore]
fn track_changes_keep_the_heap_flat() {
    archr_playerd::mem::tune();
    let dir = std::env::var("ARCHR_PLAYER_SONGS").unwrap_or("/storage/ap-mem".into());
    let mut songs: Vec<String> = std::fs::read_dir(&dir)
        .expect("songs folder")
        .filter_map(|e| e.ok().map(|e| e.path().to_string_lossy().into_owned()))
        .filter(|p| p.ends_with(".flac") || p.ends_with(".mp3"))
        .collect();
    songs.sort();
    assert!(songs.len() >= 4, "{dir}: {songs:?}");
    let (mut m, _) = engine();
    let mut first = None;
    let mut rounds = Vec::new();
    for _ in 0..3 {
        for path in &songs {
            let item = Item {
                path: path.clone(),
                title: None,
                artist: None,
                album: None,
                headers: Vec::new(),
            };
            m.open(&item, Kind::Music, 0.0).unwrap();
            run(&mut m, 3);
            m.release_memory();
            first.get_or_insert_with(rss_mib);
        }
        rounds.push(rss_mib());
    }
    let first = first.unwrap();
    eprintln!("music: first song {first:?}, rounds {rounds:?} (rss, anon, file MiB)");
    for r in &rounds {
        assert!(r.1 <= first.1 + 8, "anon grew: {first:?} -> {rounds:?}");
    }
}

/// Follow-up (n): after a video, music runs in what it ran in before it
/// (on .10, ~140 MB for as long as music played), and the idle release
/// gives the rest back.
#[test]
#[ignore]
fn memory_comes_back_after_a_video_and_when_idle() {
    archr_playerd::mem::tune();
    let (mut m, _) = engine();
    for _ in 0..3 {
        play_then_release(&mut m, "cover.flac", Kind::Music, 2);
    }
    let music = rss_mib();
    m.open(&media("h264-480p.mp4"), Kind::Video, 0.0).unwrap();
    run(&mut m, 8);
    let video = rss_mib();
    m.stop();
    play_then_release(&mut m, "cover.flac", Kind::Music, 3);
    run(&mut m, 3);
    let after = rss_mib();
    m.stop();
    run(&mut m, 1);
    m.shutdown();
    m.release_memory();
    let idle = rss_mib();
    eprintln!(
        "music {music:?} video {video:?} music after {after:?} idle {idle:?} (rss, anon, file MiB)"
    );
    assert!(
        after.0 <= music.0 + 6,
        "music after a video: {music:?} -> {after:?}"
    );
    assert!(idle.0 < music.0, "idle kept {idle:?} (music {music:?})");
}

/// Official streams (no pirate sources): Radio Swiss Jazz (SRG SSR) sends
/// ICY titles; Rádio Câmara (Câmara dos Deputados) sends an empty one.
/// ARCHR_RADIO_TITLED and ARCHR_RADIO_URL override them.
const RADIO_SWISS_JAZZ: &str = "https://stream.srg-ssr.ch/m/rsj/mp3_128";
const RADIO_CAMARA: &str = "https://stream3.camara.leg.br/radiocamara1t64";

fn radio_url(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| default.into())
}

fn station(url: String) -> Item {
    Item {
        path: url,
        title: None,
        artist: None,
        album: None,
        headers: Vec::new(),
    }
}

/// F088: the station's now-playing reaches the engine within 15 s.
#[test]
#[ignore]
fn radio_stream_reports_icy_title() {
    let (mut m, _) = engine();
    let url = radio_url("ARCHR_RADIO_TITLED", RADIO_SWISS_JAZZ);
    m.open(&station(url.clone()), Kind::Radio, 0.0).unwrap();
    let end = Instant::now() + Duration::from_secs(15);
    let mut title = None;
    while Instant::now() < end && title.is_none() {
        run(&mut m, 1);
        title = m
            .stream_title()
            .as_deref()
            .and_then(archr_playerd::state::clean_title);
    }
    eprintln!("{url}: {title:?}");
    assert!(title.is_some(), "no title from {url} in 15 s");
    assert!(m.get_string("time-pos").is_some(), "the radio did not play");
    assert_eq!(m.get_string("vo-configured").as_deref(), Some("no"));
    m.stop();
}

type Conn = (UnixStream, BufReader<UnixStream>);

fn conn(sock: &Path) -> Conn {
    let w = UnixStream::connect(sock).unwrap();
    w.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    (w.try_clone().unwrap(), BufReader::new(w))
}

/// One JSON line to the daemon, its reply line back (events skipped).
fn ask(c: &mut Conn, line: &str) -> String {
    c.0.write_all(format!("{line}\n").as_bytes()).unwrap();
    loop {
        let mut reply = String::new();
        c.1.read_line(&mut reply).unwrap();
        assert!(!reply.is_empty(), "daemon closed the connection");
        if reply.contains("\"reply\"") {
            return reply;
        }
    }
}

fn state(sock: &Path) -> Snapshot {
    match decode_reply(&ask(&mut conn(sock), r#"{"id":1,"cmd":"get_state"}"#)) {
        Ok(Reply::State { state, .. }) => state,
        r => panic!("{r:?}"),
    }
}

/// F089: a radio loaded by the app keeps playing after the app's
/// connection closes (the real daemon over libmpv).
#[test]
#[ignore]
fn radio_survives_the_app() {
    struct NoPower;
    impl Power for NoPower {
        fn power_off(&mut self) {}
    }
    let dir = std::env::temp_dir().join(format!("archr-radio-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("sock");
    let (s, store) = (sock.clone(), dir.join("resume.json"));
    std::thread::spawn(move || {
        let (m, _) = engine();
        let p = Player::new(m, NoPower, ResumeStore::load(&store), Instant::now());
        archr_playerd::server::serve(&s, p)
    });
    for _ in 0..200 {
        if UnixStream::connect(&sock).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let url = radio_url("ARCHR_RADIO_URL", RADIO_CAMARA);
    {
        let mut app = conn(&sock);
        let load = format!(
            r#"{{"id":2,"cmd":"load","kind":"radio","items":[{{"path":"{url}","title":"Rádio Câmara"}}],"start":0}}"#
        );
        let reply = ask(&mut app, &load);
        assert!(reply.contains("\"ok\""), "{reply}");
        let end = Instant::now() + Duration::from_secs(15);
        while state(&sock).pos <= 0.5 {
            assert!(Instant::now() < end, "the radio did not start in 15 s");
            std::thread::sleep(Duration::from_millis(250));
        }
        // The app goes: its connection closes here.
    }
    std::thread::sleep(Duration::from_secs(3));
    let before = state(&sock);
    std::thread::sleep(Duration::from_secs(3));
    let after = state(&sock);
    eprintln!(
        "{url}: pos {} -> {}, title {:?}",
        before.pos, after.pos, after.stream_title
    );
    assert_eq!(after.kind, Some(Kind::Radio));
    assert!(after.playing && !after.stopped, "{after:?}");
    assert!(after.pos > before.pos + 1.0, "{before:?} -> {after:?}");
    assert_eq!(after.reconnect, None);
    ask(&mut conn(&sock), r#"{"id":3,"cmd":"stop"}"#);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The request head mpv sends for a stream with `headers`: a one-shot
/// listener on 127.0.0.1 answers 404 and hands back what it read up to the
/// blank line.
fn request_head_for(headers: Vec<archr_player_proto::Header>) -> String {
    use std::io::Read;
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let got = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && s.read(&mut b).unwrap_or(0) == 1 {
            head.push(b[0]);
        }
        let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        String::from_utf8_lossy(&head).into_owned()
    });
    let (mut m, _) = engine();
    let item = Item {
        path: format!("http://127.0.0.1:{port}/neutral.m3u8"),
        title: None,
        artist: None,
        album: None,
        headers,
    };
    m.open(&item, Kind::Stream, 0.0).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while !got.is_finished() && Instant::now() < end {
        let _ = m.poll(Duration::from_millis(100));
    }
    m.stop();
    got.join().unwrap()
}

/// A stream's Referer and User-Agent reach the host as fields of the
/// request head (an HLS host that checks the Referer answers 404 to its
/// segments without it); a stream without headers sends no Referer.
#[test]
#[ignore]
fn stream_headers_reach_the_host() {
    let h = |name: &str, value: &str| archr_player_proto::Header {
        name: name.into(),
        value: value.into(),
    };
    let head = request_head_for(vec![
        h("Referer", "https://www.example.com/"),
        h("User-Agent", "Mozilla/5.0 (X11; Linux aarch64) Example/1.0"),
    ]);
    let lines: Vec<&str> = head.split("\r\n").collect();
    let end = lines
        .iter()
        .position(|l| l.is_empty())
        .unwrap_or(lines.len());
    let fields = &lines[..end];
    assert!(
        fields.contains(&"Referer: https://www.example.com/"),
        "no Referer among the request fields: {fields:?}"
    );
    assert!(
        fields.contains(&"User-Agent: Mozilla/5.0 (X11; Linux aarch64) Example/1.0"),
        "no User-Agent among the request fields: {fields:?}"
    );
    let plain = request_head_for(Vec::new());
    assert!(!plain.contains("Referer:"), "a Referer stayed: {plain:?}");
}
