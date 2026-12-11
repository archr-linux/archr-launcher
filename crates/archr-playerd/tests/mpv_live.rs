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
        variants: Vec::new(),
    }
}

fn engine() -> (Mpv, &'static str) {
    let compat = std::fs::read_to_string("/proc/device-tree/compatible").unwrap_or_default();
    let hwdec = hwdec_for(detect(Path::new("/sys"), &compat));
    (Mpv::new(hwdec), hwdec)
}

/// The engine's events, each opened file let go on past its
/// `on_preloaded` hook (the daemon's state does that in production).
fn pump(m: &mut Mpv, timeout: Duration) -> Vec<archr_playerd::engine::EngineEvent> {
    let events = m.poll(timeout);
    if events.contains(&archr_playerd::engine::EngineEvent::Preloaded) {
        m.preloaded();
    }
    events
}

/// Polls for `secs`, failing on an error end of file.
fn run(m: &mut Mpv, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for e in pump(m, Duration::from_millis(100)) {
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
        for e in pump(&mut m, Duration::from_millis(100)) {
            if let EngineEvent::Tracks { video, tracks, .. } = e {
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
        for e in pump(&mut m, Duration::from_millis(100)) {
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
                variants: Vec::new(),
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
        variants: Vec::new(),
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
        variants: Vec::new(),
    };
    m.open(&item, Kind::Stream, 0.0).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while !got.is_finished() && Instant::now() < end {
        let _ = pump(&mut m, Duration::from_millis(100));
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

/// DW English's master playlist: five sizes, 270p to 1080p50 (the
/// broadcaster's own multi-bitrate stream, crates/archr-player/data/iptv).
const DW_MASTER: &str =
    "https://dwamdstream102.akamaized.net/hls/live/2015525/dwstream102/master.m3u8";

/// Qualidade: "Até 480p" (max_height 480) plays the tallest variant no
/// taller than 480 from the first frame, and a pick switches it. Needs the
/// session (a video window) and the network; $ARCHR_HLS_URL for another
/// master playlist.
#[test]
#[ignore]
fn hls_cap_plays_480p_or_less() {
    struct NoPower;
    impl Power for NoPower {
        fn power_off(&mut self) {}
    }
    let dir = std::env::temp_dir().join(format!("archr-hls-live-{}", std::process::id()));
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
    let url = radio_url("ARCHR_HLS_URL", DW_MASTER);
    // The app's connection owns the stream: kept open to the end.
    let mut app = conn(&sock);
    let load = format!(
        r#"{{"id":2,"cmd":"load","kind":"stream","items":[{{"path":"{url}","title":"DW"}}],"start":0,"max_height":480}}"#
    );
    let reply = ask(&mut app, &load);
    assert!(reply.contains("\"ok\""), "{reply}");
    // DW opens in 18-25 s on the RK3326 (FFmpeg probes every variant).
    let end = Instant::now() + Duration::from_secs(60);
    let playing = |s: &Snapshot| s.pos > 2.0 && s.video.as_ref().is_some_and(|v| v.h > 0);
    let mut s = state(&sock);
    while !playing(&s) {
        assert!(Instant::now() < end, "no picture in 60 s: {s:?}");
        std::thread::sleep(Duration::from_millis(250));
        s = state(&sock);
    }
    let heights: Vec<u32> = s.variants.iter().map(|v| v.height).collect();
    eprintln!(
        "{url}: sizes {heights:?}, now {:?}, video {:?}",
        s.variant_now, s.video
    );
    assert!(heights.len() >= 2, "no variants: {s:?}");
    let now = s.variant_now.expect("variant_now");
    // A size mpv had not named at on_preloaded (height 0) went by its
    // bitrate; what decodes is the proof.
    assert!(heights[now] <= 480, "{heights:?} {now}");
    assert_eq!(Some(now), proto_choose(&s, 480));
    assert!(
        s.video.as_ref().is_some_and(|v| v.h <= 480),
        "{:?}",
        s.video
    );
    // The tallest by hand: mpv switches its tracks while it plays.
    let reply = ask(&mut app, r#"{"id":3,"cmd":"set_variant","variant":0}"#);
    assert!(reply.contains("\"ok\""), "{reply}");
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let s = state(&sock);
        if s.video.as_ref().is_some_and(|v| v.h > 480) && s.playing {
            eprintln!("switched: {:?} at pos {}", s.video, s.pos);
            assert_eq!(s.variant, Some(0));
            break;
        }
        assert!(
            Instant::now() < end,
            "no switch to {} in 30 s: {s:?}",
            heights[0]
        );
        std::thread::sleep(Duration::from_millis(250));
    }
    ask(&mut app, r#"{"id":4,"cmd":"stop"}"#);
    let _ = std::fs::remove_dir_all(&dir);
}

fn proto_choose(s: &Snapshot, cap: u32) -> Option<usize> {
    archr_player_proto::choose(&s.variants, Some(cap))
}

/// utime + stime of this process, in clock ticks.
fn cpu_ticks() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let after = &stat[stat.rfind(')').unwrap() + 2..];
    let f: Vec<&str> = after.split(' ').collect();
    f[11].parse::<u64>().unwrap() + f[12].parse::<u64>().unwrap()
}

fn rss_now_mb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0)
        / 1024
}

fn num(m: &mut Mpv, prop: &str) -> f64 {
    m.get_string(prop)
        .and_then(|s| s.parse().ok())
        .unwrap_or(f64::NAN)
}

/// One poll of `m`: the on_preloaded hook picks the variant within `cap`
/// as `state.rs` does (hls_variants + choose) and lets mpv go on.
fn pump_capped(m: &mut Mpv, cap: Option<u32>, chosen: &mut Option<u32>, url: &str) {
    use archr_playerd::engine::EngineEvent;
    for e in m.poll(Duration::from_millis(100)) {
        match e {
            EngineEvent::Preloaded => {
                let list = m
                    .get_string("track-list")
                    .map(|j| archr_playerd::tracks::hls_variants(&j))
                    .unwrap_or_default();
                let sizes: Vec<archr_player_proto::Variant> =
                    list.iter().map(|v| v.size.clone()).collect();
                if let Some(i) = cap.and_then(|c| archr_player_proto::choose(&sizes, Some(c))) {
                    m.select_variant(list[i].video, list[i].audio);
                    *chosen = Some(list[i].size.height);
                }
                m.preloaded();
            }
            EngineEvent::EndOfFile { error: Some(e) } => panic!("{url}: {e}"),
            _ => {}
        }
    }
}

/// Qualidade's measure (docs/arch-player/medidas-plano3.md): an HLS master
/// ($ARCHR_HLS_URL, DW by default) played as the daemon plays it with the
/// cap $ARCHR_HLS_CAP (`none`, `720`, `480`): the variant chosen in the
/// on_preloaded hook as `state.rs` does (hls_variants + choose), the
/// first frame and 10 s to settle, then $ARCHR_HLS_SECS (30) measured: mpv's frame rates and
/// drops, this process's CPU (libmpv runs in it, as in the daemon) and
/// RSS. One line on stderr. Needs the session and the network.
#[test]
#[ignore]
fn hls_cap_frame_rate() {
    let url = radio_url("ARCHR_HLS_URL", DW_MASTER);
    let cap: Option<u32> = std::env::var("ARCHR_HLS_CAP")
        .ok()
        .and_then(|c| c.parse().ok());
    let secs: u64 = std::env::var("ARCHR_HLS_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let (mut m, hwdec) = engine();
    let item = Item {
        path: url.clone(),
        title: None,
        artist: None,
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    };
    let t0 = Instant::now();
    m.open(&item, Kind::Stream, 0.0).unwrap();
    let mut chosen = None;
    // The master opens slowly on the RK3326 (FFmpeg probes every
    // variant, ~18 s for DW): up to 60 s for the first frame, then 10 s
    // to settle.
    let deadline = t0 + Duration::from_secs(60);
    let mut first_frame = None;
    while first_frame.is_none() {
        assert!(Instant::now() < deadline, "{url}: no picture in 60 s");
        pump_capped(&mut m, cap, &mut chosen, &url);
        if m.get_string("video-params/h").is_some() {
            first_frame = Some(t0.elapsed().as_millis());
        }
    }
    let settle = Instant::now() + Duration::from_secs(10);
    while Instant::now() < settle {
        pump_capped(&mut m, cap, &mut chosen, &url);
    }
    let (drops0, dec0, ticks0) = (
        num(&mut m, "frame-drop-count"),
        num(&mut m, "decoder-frame-drop-count"),
        cpu_ticks(),
    );
    let start = Instant::now();
    let mut fps_sum = 0.;
    let mut fps_n = 0.;
    let mut next = start + Duration::from_secs(1);
    while start.elapsed() < Duration::from_secs(secs) {
        pump_capped(&mut m, cap, &mut chosen, &url);
        if Instant::now() >= next {
            next += Duration::from_secs(1);
            let f = num(&mut m, "estimated-vf-fps");
            if f.is_finite() {
                fps_sum += f;
                fps_n += 1.;
            }
        }
    }
    let el = start.elapsed().as_secs_f64();
    let drops = num(&mut m, "frame-drop-count") - drops0;
    let dec = num(&mut m, "decoder-frame-drop-count") - dec0;
    // SAFETY: plain sysconf query.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    let cpu = (cpu_ticks() - ticks0) as f64 / hz / el * 100.;
    let container = num(&mut m, "container-fps");
    let vf = if fps_n > 0. {
        fps_sum / fps_n
    } else {
        f64::NAN
    };
    let shown = container - (drops + dec) / el;
    eprintln!(
        "hls cap={} hwdec={hwdec} chosen={chosen:?} h={} container_fps={container:.1} vf_fps={vf:.1} drops={drops} dec_drops={dec} shown_fps={shown:.1} cpu_pct={cpu:.0} rss_mb={} first_frame_ms={first_frame:?} secs={el:.0}",
        cap.map_or("none".into(), |c| c.to_string()),
        m.get_string("video-params/h").unwrap_or_default(),
        rss_now_mb(),
    );
    m.stop();
}
