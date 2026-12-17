use archr_player_proto::{Command, Event, Header, Item, Kind, Reply, SleepAction};
use archr_playerd::engine::fake::FakeEngine;
use archr_playerd::engine::EngineEvent;
use archr_playerd::resume::ResumeStore;
use archr_playerd::state::{ClientId, Player, Power};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
struct CountPower(Arc<AtomicUsize>);
impl Power for CountPower {
    fn power_off(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn store(name: &str) -> (PathBuf, ResumeStore) {
    let d = std::env::temp_dir().join(format!("archr-state-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let p = d.join("resume.json");
    let s = ResumeStore::load(&p);
    (p, s)
}

fn item(path: &str) -> Item {
    Item {
        path: path.into(),
        title: None,
        artist: None,
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    }
}

fn load(kind: Kind, paths: &[&str]) -> Command {
    Command::Load {
        kind,
        items: paths.iter().map(|p| item(p)).collect(),
        start: 0,
        at: None,
        lang: None,
        max_height: None,
        live: false,
    }
}

const C1: ClientId = ClientId(1);
const C2: ClientId = ClientId(2);

fn player(
    name: &str,
) -> (
    FakeEngine,
    CountPower,
    Player<FakeEngine, CountPower>,
    Instant,
) {
    let e = FakeEngine::default();
    let p = CountPower::default();
    let now = Instant::now();
    let pl = Player::new(e.clone(), p.clone(), store(name).1, now);
    (e, p, pl, now)
}

fn ok(r: Reply) {
    assert!(matches!(r, Reply::Ok { .. }), "{r:?}");
}

fn last_pos(path: &Path) -> Option<f64> {
    ResumeStore::load(path).last().map(|(_, _, pos)| pos)
}

#[test]
fn load_music_opens_first_item() {
    let (e, _, mut pl, now) = player("load");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), now));
    assert!(
        e.calls().contains(&"open /m/a.flac music 0".to_string()),
        "{:?}",
        e.calls()
    );
    let s = pl.snapshot();
    assert!(s.playing);
    assert_eq!((s.kind, s.index, s.queue_len), (Some(Kind::Music), 0, 2));
}

#[test]
fn end_of_file_advances() {
    let (e, _, mut pl, now) = player("eof");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), now));
    e.push(EngineEvent::EndOfFile { error: None });
    pl.tick(now + Duration::from_millis(100));
    assert!(e.calls().contains(&"open /m/b.flac music 0".to_string()));
    assert_eq!(pl.snapshot().index, 1);
    // The last one ends the queue.
    e.push(EngineEvent::EndOfFile { error: None });
    let ev = pl.tick(now + Duration::from_millis(200));
    assert!(ev.contains(&Event::Ended), "{ev:?}");
    assert!(!pl.snapshot().playing);
}

#[test]
fn open_error_skips_to_next_and_emits_error() {
    let (e, _, mut pl, now) = player("openerr");
    e.fail("/m/gone.flac");
    ok(pl.handle(C1, load(Kind::Music, &["/m/gone.flac", "/m/b.flac"]), now));
    assert!(e.calls().contains(&"open /m/b.flac music 0".to_string()));
    let ev = pl.tick(now);
    assert!(
        ev.iter()
            .any(|e| matches!(e, Event::Error { message } if message.contains("/m/gone.flac"))),
        "{ev:?}"
    );
    assert_eq!(pl.snapshot().index, 1);
    // Every item missing: no loop, nothing playing.
    let (e, _, mut pl, now) = player("allgone");
    e.fail("/m/x.flac");
    e.fail("/m/y.flac");
    pl.handle(C1, load(Kind::Music, &["/m/x.flac", "/m/y.flac"]), now);
    assert!(!pl.snapshot().playing);
}

#[test]
fn video_owner_disconnect_stops_video() {
    let (e, _, mut pl, now) = player("owner");
    ok(pl.handle(C1, load(Kind::Video, &["/v/a.mp4"]), now));
    pl.client_gone(C2);
    assert!(!e.calls().contains(&"stop".to_string()));
    pl.client_gone(C1);
    assert!(e.calls().contains(&"stop".to_string()));
    assert!(!pl.snapshot().playing);
}

#[test]
fn music_survives_owner_disconnect() {
    let (e, _, mut pl, now) = player("music-owner");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), now));
    pl.client_gone(C1);
    assert!(!e.calls().contains(&"stop".to_string()));
    assert!(pl.snapshot().playing);
}

#[test]
fn sleep_timer_pauses_after_minutes() {
    let (e, _, mut pl, now) = player("sleep-pause");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), now));
    ok(pl.handle(
        C1,
        Command::SetSleep {
            minutes: 15,
            action: SleepAction::Pause,
        },
        now,
    ));
    pl.tick(now + Duration::from_secs(14 * 60));
    assert!(pl.snapshot().playing);
    assert_eq!(pl.snapshot().sleep_left, Some(1));
    pl.tick(now + Duration::from_secs(15 * 60 + 1));
    assert!(e.calls().contains(&"pause true".to_string()));
    assert!(!pl.snapshot().playing);
    assert_eq!(pl.snapshot().sleep_left, None);
}

#[test]
fn sleep_timer_power_off_calls_power_once() {
    let (_, power, mut pl, now) = player("sleep-off");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), now));
    ok(pl.handle(
        C1,
        Command::SetSleep {
            minutes: 15,
            action: SleepAction::PowerOff,
        },
        now,
    ));
    pl.tick(now + Duration::from_secs(15 * 60 + 1));
    pl.tick(now + Duration::from_secs(16 * 60));
    assert_eq!(power.0.load(Ordering::SeqCst), 1);
}

#[test]
fn sleep_values_are_kplayer_seven() {
    let (_, _, mut pl, now) = player("sleep-values");
    for m in 0..=200 {
        let r = pl.handle(
            C1,
            Command::SetSleep {
                minutes: m,
                action: SleepAction::Pause,
            },
            now,
        );
        let want = [0, 15, 30, 45, 60, 90, 120].contains(&m);
        assert_eq!(matches!(r, Reply::Ok { .. }), want, "{m}: {r:?}");
    }
}

#[test]
fn sleep_end_saves_resume_then_acts() {
    struct CheckPower {
        engine: FakeEngine,
        path: PathBuf,
        seen: Arc<AtomicUsize>,
    }
    impl Power for CheckPower {
        fn power_off(&mut self) {
            let saved = last_pos(&self.path) == Some(42.0);
            let stopped = self.engine.calls().contains(&"stop".to_string());
            if saved && stopped {
                self.seen.fetch_add(1, Ordering::SeqCst);
            }
        }
    }
    let (path, st) = store("sleep-order");
    let e = FakeEngine::default();
    let seen = Arc::new(AtomicUsize::new(0));
    let power = CheckPower {
        engine: e.clone(),
        path: path.clone(),
        seen: seen.clone(),
    };
    let now = Instant::now();
    let mut pl = Player::new(e.clone(), power, st, now);
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), now));
    e.push(EngineEvent::Position {
        pos: 42.0,
        dur: Some(200.0),
    });
    pl.tick(now + Duration::from_secs(1));
    ok(pl.handle(
        C1,
        Command::SetSleep {
            minutes: 15,
            action: SleepAction::PowerOff,
        },
        now,
    ));
    pl.tick(now + Duration::from_secs(15 * 60 + 1));
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

#[test]
fn speed_out_of_range_is_err() {
    let (e, _, mut pl, now) = player("speed");
    for bad in [0.4, 2.1] {
        let r = pl.handle(C1, Command::SetSpeed { speed: bad }, now);
        assert!(matches!(r, Reply::Err { .. }), "{bad}: {r:?}");
    }
    ok(pl.handle(C1, Command::SetSpeed { speed: 1.5 }, now));
    assert!(e.calls().contains(&"speed 1.5".to_string()));
    assert_eq!(pl.snapshot().speed, 1.5);
}

/// A speed chosen for one video does not follow the next item: radio,
/// TV and films played at 0.5x after a video was slowed (owner, 2026-12-11).
#[test]
fn a_new_load_plays_at_normal_speed() {
    let (e, _, mut pl, now) = player("speed-reset");
    ok(pl.handle(C1, load(Kind::Video, &["/v/a.mkv"]), now));
    ok(pl.handle(C1, Command::SetSpeed { speed: 0.5 }, now));
    assert_eq!(pl.snapshot().speed, 0.5);
    ok(pl.handle(C1, load(Kind::Radio, &["https://radio.example/live"]), now));
    assert_eq!(pl.snapshot().speed, 1.0);
    assert_eq!(
        e.calls().iter().filter(|c| *c == "speed 1").count(),
        1,
        "{:?}",
        e.calls()
    );
}

/// Live playback (radio, a stream with no end) runs at 1x only.
#[test]
fn live_playback_refuses_another_speed() {
    let (_, _, mut pl, now) = player("speed-live");
    ok(pl.handle(C1, load(Kind::Radio, &["https://radio.example/live"]), now));
    let r = pl.handle(C1, Command::SetSpeed { speed: 0.5 }, now);
    assert!(matches!(r, Reply::Err { .. }), "{r:?}");
    assert_eq!(pl.snapshot().speed, 1.0);
}

/// A radio reports a duration that grows with its buffer (mpv: 2.5 s,
/// 5.5 s, 11.5 s...): it is still live and still runs at 1x.
#[test]
fn a_radio_with_a_growing_duration_still_refuses_another_speed() {
    let (e, _, mut pl, now) = player("speed-radio-dur");
    ok(pl.handle(C1, load(Kind::Radio, &["https://radio.example/live"]), now));
    e.push(EngineEvent::Position {
        pos: 3.0,
        dur: Some(11.5),
    });
    pl.tick(now + Duration::from_secs(1));
    let r = pl.handle(C1, Command::SetSpeed { speed: 0.5 }, now);
    assert!(matches!(r, Reply::Err { .. }), "{r:?}");
    assert_eq!(pl.snapshot().speed, 1.0);
}

#[test]
fn volume_clamps_to_100() {
    let (e, _, mut pl, now) = player("volume");
    ok(pl.handle(C1, Command::SetVolume { percent: 200 }, now));
    assert_eq!(pl.snapshot().volume, 100);
    assert!(e.calls().contains(&"volume 100".to_string()));
}

#[test]
fn resume_saved_every_10_s_and_on_stop() {
    let (path, st) = store("resume-10s");
    let e = FakeEngine::default();
    let now = Instant::now();
    let mut pl = Player::new(e.clone(), CountPower::default(), st, now);
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), now));
    let pos = |p: f64| EngineEvent::Position {
        pos: p,
        dur: Some(200.0),
    };
    e.push(pos(5.0));
    pl.tick(now + Duration::from_secs(5));
    assert_eq!(last_pos(&path), None, "saved before 10 s");
    e.push(pos(11.0));
    pl.tick(now + Duration::from_secs(11));
    assert_eq!(last_pos(&path), Some(11.0));
    e.push(pos(13.0));
    pl.tick(now + Duration::from_secs(13));
    assert_eq!(last_pos(&path), Some(11.0));
    ok(pl.handle(C1, Command::Stop, now + Duration::from_secs(14)));
    assert_eq!(last_pos(&path), Some(13.0));
}

#[test]
fn idle_releases_engine_after_120_s() {
    let (e, _, mut pl, now) = player("idle");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), now));
    ok(pl.handle(C1, Command::Stop, now));
    pl.tick(now + Duration::from_secs(119));
    assert_eq!(e.shutdowns(), 0);
    pl.tick(now + Duration::from_secs(121));
    pl.tick(now + Duration::from_secs(300));
    assert_eq!(e.shutdowns(), 1);
    // Playing again brings it back, and a later idle releases it again.
    ok(pl.handle(C1, Command::Play, now + Duration::from_secs(301)));
    assert!(pl.snapshot().playing);
}

#[test]
fn end_of_file_error_reports_path_and_skips() {
    let (e, _, mut pl, now) = player("eof-error");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), now));
    e.push(EngineEvent::EndOfFile {
        error: Some("unrecognized file format".into()),
    });
    let ev = pl.tick(now);
    assert!(
        ev.iter().any(|e| matches!(e, Event::Error { message }
            if message == "/m/a.flac: unrecognized file format")),
        "{ev:?}"
    );
    assert_eq!(pl.snapshot().index, 1);
    // With repeat all, the broken one is not tried again.
    ok(pl.handle(
        C1,
        Command::SetRepeat {
            mode: archr_player_proto::Repeat::All,
        },
        now,
    ));
    e.push(EngineEvent::EndOfFile { error: None });
    pl.tick(now);
    assert_eq!(pl.snapshot().index, 1);
    assert_eq!(
        e.calls()
            .iter()
            .filter(|c| c.starts_with("open /m/a.flac"))
            .count(),
        1
    );
}

#[test]
fn load_saves_resume_of_the_video_it_replaces() {
    let (path, st) = store("load-replaces");
    let e = FakeEngine::default();
    let now = Instant::now();
    let mut pl = Player::new(e.clone(), CountPower::default(), st, now);
    ok(pl.handle(C1, load(Kind::Video, &["/v/a.mp4"]), now));
    e.push(EngineEvent::Position {
        pos: 120.0,
        dur: Some(600.0),
    });
    pl.tick(now + Duration::from_secs(1));
    ok(pl.handle(
        C1,
        load(Kind::Video, &["/v/b.mp4"]),
        now + Duration::from_secs(2),
    ));
    assert_eq!(ResumeStore::load(&path).video_at("/v/a.mp4"), Some(120.0));
}

#[test]
fn set_eq_applies_preset_filter() {
    let (e, _, mut pl, now) = player("eq");
    ok(pl.handle(
        C1,
        Command::SetEq {
            preset: "rock".into(),
        },
        now,
    ));
    assert!(
        e.calls()
            .iter()
            .any(|c| c.starts_with("af eq lavfi=[equalizer=f=31:")),
        "{:?}",
        e.calls()
    );
    assert_eq!(pl.snapshot().eq, "rock");
    ok(pl.handle(
        C1,
        Command::SetEq {
            preset: "flat".into(),
        },
        now,
    ));
    assert!(e.calls().contains(&"af eq none".to_string()));
    let r = pl.handle(
        C1,
        Command::SetEq {
            preset: "nope".into(),
        },
        now,
    );
    assert!(matches!(r, Reply::Err { .. }), "{r:?}");
    assert_eq!(pl.snapshot().eq, "flat");
}

fn tracks_event() -> EngineEvent {
    use archr_player_proto::{Track, TrackInfo, VideoInfo};
    EngineEvent::Tracks {
        video: Some(VideoInfo {
            codec: "h264".into(),
            w: 1280,
            h: 720,
        }),
        tracks: vec![TrackInfo {
            track: Track::Sub,
            id: 1,
            title: None,
            lang: Some("por".into()),
            channels: None,
            selected: true,
        }],
        variants: Vec::new(),
    }
}

#[test]
fn tracks_reach_the_snapshot_and_clear_on_the_next_file() {
    let (e, _, mut pl, now) = player("tracks");
    ok(pl.handle(C1, load(Kind::Video, &["/v/a.mkv", "/v/b.mkv"]), now));
    pl.tick(now);
    e.push(tracks_event());
    let ev = pl.tick(now + Duration::from_millis(10));
    let s = pl.snapshot();
    assert_eq!(s.video.as_ref().map(|v| (v.w, v.h)), Some((1280, 720)));
    assert_eq!(s.tracks.len(), 1);
    assert!(
        ev.iter()
            .any(|e| matches!(e, Event::State(s) if s.tracks.len() == 1)),
        "{ev:?}"
    );
    ok(pl.handle(C1, Command::Next, now + Duration::from_millis(20)));
    let s = pl.snapshot();
    assert_eq!(s.video, None);
    assert!(s.tracks.is_empty());
}

#[test]
fn set_track_reaches_the_engine() {
    use archr_player_proto::Track;
    let (e, _, mut pl, now) = player("settrack");
    ok(pl.handle(C1, load(Kind::Video, &["/v/a.mkv"]), now));
    ok(pl.handle(
        C1,
        Command::SetTrack {
            track: Track::Audio,
            track_id: Some(2),
        },
        now,
    ));
    ok(pl.handle(
        C1,
        Command::SetTrack {
            track: Track::Sub,
            track_id: None,
        },
        now,
    ));
    let calls = e.calls();
    assert!(calls.contains(&"track Audio 2".to_string()), "{calls:?}");
    assert!(calls.contains(&"track Sub no".to_string()), "{calls:?}");
}

#[test]
fn a_queue_with_nothing_playable_ends() {
    // F080: the app leaves the video when nothing is left to play.
    let (e, _, mut pl, now) = player("nothingplays");
    e.fail("/v/gone.mkv");
    ok(pl.handle(C1, load(Kind::Video, &["/v/gone.mkv"]), now));
    let ev = pl.tick(now);
    assert!(
        ev.iter().any(|e| matches!(e, Event::Error { .. })),
        "{ev:?}"
    );
    assert!(ev.contains(&Event::Ended), "{ev:?}");
    assert!(!pl.snapshot().playing);
}

/// Records the backlight levels the daemon sets back.
#[derive(Clone, Default)]
struct LightPower(Arc<std::sync::Mutex<Vec<u8>>>);
impl Power for LightPower {
    fn power_off(&mut self) {}
    fn backlight(&mut self, level: u8) {
        self.0.lock().unwrap().push(level);
    }
}

#[test]
fn pocket_restored_when_its_client_goes() {
    let light = LightPower::default();
    let now = Instant::now();
    let mut pl = Player::new(FakeEngine::default(), light.clone(), store("pocket").1, now);
    // The app (C1) turned the backlight down; another client going
    // (archr-osd's card) changes nothing.
    ok(pl.handle(C1, Command::Pocket { level: Some(60) }, now));
    pl.client_gone(C2);
    assert!(light.0.lock().unwrap().is_empty());
    // The app dies (its socket closes, however it died): level set back.
    pl.client_gone(C1);
    assert_eq!(*light.0.lock().unwrap(), [60]);
    // Once only.
    pl.client_gone(C1);
    assert_eq!(*light.0.lock().unwrap(), [60]);
    // The app woke the screen itself (Pocket None): nothing to set back.
    ok(pl.handle(C1, Command::Pocket { level: Some(40) }, now));
    ok(pl.handle(C1, Command::Pocket { level: None }, now));
    pl.client_gone(C1);
    assert_eq!(*light.0.lock().unwrap(), [60]);
    // Levels under the legible minimum are raised to it.
    ok(pl.handle(C2, Command::Pocket { level: Some(0) }, now));
    pl.client_gone(C2);
    assert_eq!(*light.0.lock().unwrap(), [60, 10]);
}

#[test]
fn snapshot_tells_stopped_from_paused() {
    let (e, _, mut pl, now) = player("stopped");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), now));
    assert!(!pl.snapshot().stopped);
    // Paused: the file is still open, the mini chip still shows it.
    ok(pl.handle(C1, Command::Pause, now));
    assert!(!pl.snapshot().stopped);
    ok(pl.handle(C1, Command::Stop, now));
    assert!(pl.snapshot().stopped);
    ok(pl.handle(C1, Command::Play, now));
    assert!(!pl.snapshot().stopped);
    // The queue ran out.
    e.push(EngineEvent::EndOfFile { error: None });
    pl.tick(now + Duration::from_millis(100));
    assert!(pl.snapshot().stopped);
    // A video whose app went away.
    ok(pl.handle(C1, load(Kind::Video, &["/v/a.mp4"]), now));
    assert!(!pl.snapshot().stopped);
    pl.client_gone(C1);
    assert!(pl.snapshot().stopped);
}

#[test]
fn load_sets_the_subtitle_languages_before_opening() {
    let (e, _, mut pl, now) = player("langs");
    let load = |lang: Option<&str>| Command::Load {
        kind: Kind::Video,
        items: vec![item("/v/a.mkv")],
        start: 0,
        at: Some(0.0),
        lang: lang.map(Into::into),
        max_height: None,
        live: false,
    };
    ok(pl.handle(C1, load(Some("pt_BR")), now));
    let calls = e.calls();
    let langs = calls.iter().position(|c| c == "sub_langs pt-BR,pt,por");
    let open = calls.iter().position(|c| c.starts_with("open /v/a.mkv"));
    assert!(langs.is_some() && langs < open, "{calls:?}");
    // An older app sends none: the engine keeps what it had.
    ok(pl.handle(C1, load(None), now));
    let n = e
        .calls()
        .iter()
        .filter(|c| c.starts_with("sub_langs"))
        .count();
    assert_eq!(n, 1, "{:?}", e.calls());
}

fn releases(e: &FakeEngine) -> usize {
    e.calls().iter().filter(|c| *c == "release_memory").count()
}

/// Follow-up (n): what a closed file leaves in the heap goes back once the
/// next one plays steadily (5 s: a video starts in ~2.5 s on the RK3326,
/// and a release during that start cost it ~100 ms), after a stop, and
/// right after the idle release; never again while nothing changes.
#[test]
fn memory_goes_back_after_each_file_and_the_idle_release() {
    let (e, _, mut pl, now) = player("release");
    let at = |s: u64| now + Duration::from_millis(s);
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), now));
    pl.tick(at(4_900));
    assert_eq!(releases(&e), 0, "not while the file may still be starting");
    pl.tick(at(5_100));
    assert_eq!(releases(&e), 1);
    for s in 6..30 {
        pl.tick(at(s * 1_000));
    }
    assert_eq!(releases(&e), 1, "nothing changed");
    ok(pl.handle(C1, Command::Next, at(30_000)));
    pl.tick(at(35_100));
    assert_eq!(releases(&e), 2, "track change");
    ok(pl.handle(C1, Command::Stop, at(40_000)));
    pl.tick(at(45_100));
    assert_eq!(releases(&e), 3, "stop");
    // Idle release: the engine first, then its memory.
    pl.tick(at(40_000 + 121_000));
    let calls = e.calls();
    let n = calls.len();
    assert_eq!(&calls[n - 2..], ["shutdown", "release_memory"], "{calls:?}");
}

const RADIO: &str = "https://radio.example/live.mp3";

fn opens(e: &FakeEngine, path: &str) -> usize {
    let prefix = format!("open {path} ");
    e.calls().iter().filter(|c| c.starts_with(&prefix)).count()
}

fn drop_stream(e: &FakeEngine) {
    e.push(EngineEvent::EndOfFile {
        error: Some("network timeout".into()),
    });
}

fn reconnect(pl: &Player<FakeEngine, CountPower>) -> Option<(u8, u8)> {
    pl.snapshot().reconnect.as_ref().map(|r| (r.attempt, r.of))
}

/// F089: a radio has no owner; it plays over games and after the app goes.
#[test]
fn radio_survives_its_client_going() {
    let (e, _, mut pl, now) = player("radio-owner");
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), now));
    assert_eq!(opens(&e, RADIO), 1, "{:?}", e.calls());
    pl.client_gone(C1);
    assert!(!e.calls().contains(&"stop".to_string()));
    assert!(pl.snapshot().playing);
    assert_eq!(pl.snapshot().kind, Some(Kind::Radio));
}

#[test]
fn stream_still_stops_when_its_owner_goes() {
    let (e, _, mut pl, now) = player("stream-owner");
    ok(pl.handle(
        C1,
        load(Kind::Stream, &["https://tv.example/live.m3u8"]),
        now,
    ));
    pl.client_gone(C2);
    assert!(pl.snapshot().playing);
    pl.client_gone(C1);
    assert!(e.calls().contains(&"stop".to_string()));
    assert!(!pl.snapshot().playing);
}

/// F089: a dropped stream is tried again after 3, 6 and 12 s; for an IPTV
/// stream the fourth drop is an error and the end (the video leaves). A
/// radio keeps trying (`radio_comes_back_when_the_network_does`).
#[test]
fn reconnect_waits_3_6_12_then_a_stream_errors() {
    let (e, _, mut pl, t0) = player("reconnect");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load(Kind::Stream, &[RADIO]), t0));
    pl.tick(t0);
    drop_stream(&e);
    let ev = pl.tick(t0);
    assert!(
        !ev.iter().any(|e| matches!(e, Event::Error { .. })),
        "{ev:?}"
    );
    assert_eq!(reconnect(&pl), Some((1, 3)));
    pl.tick(at(2_900));
    assert_eq!(opens(&e, RADIO), 1, "not before 3 s");
    pl.tick(at(3_000));
    assert_eq!(opens(&e, RADIO), 2, "first try at 3 s");
    assert_eq!(reconnect(&pl), Some((1, 3)));
    drop_stream(&e);
    pl.tick(at(3_000));
    assert_eq!(reconnect(&pl), Some((2, 3)));
    pl.tick(at(8_900));
    assert_eq!(opens(&e, RADIO), 2, "6 s after the second drop");
    pl.tick(at(9_000));
    assert_eq!(opens(&e, RADIO), 3);
    drop_stream(&e);
    pl.tick(at(9_000));
    assert_eq!(reconnect(&pl), Some((3, 3)));
    pl.tick(at(20_900));
    assert_eq!(opens(&e, RADIO), 3, "12 s after the third drop");
    pl.tick(at(21_000));
    assert_eq!(opens(&e, RADIO), 4);
    drop_stream(&e);
    let ev = pl.tick(at(21_000));
    assert!(
        ev.iter().any(|e| matches!(e, Event::Error { .. })),
        "{ev:?}"
    );
    assert!(ev.iter().any(|e| matches!(e, Event::Ended)), "{ev:?}");
    assert_eq!(reconnect(&pl), None);
    assert!(!pl.snapshot().playing);
    pl.tick(at(60_000));
    assert_eq!(opens(&e, RADIO), 4, "given up");
}

#[test]
fn reconnect_count_resets_after_30_s_stable() {
    let (e, _, mut pl, t0) = player("reconnect-reset");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let playing = |e: &FakeEngine, pos: f64| e.push(EngineEvent::Position { pos, dur: None });
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), t0));
    playing(&e, 0.5);
    pl.tick(t0);
    drop_stream(&e);
    pl.tick(at(1_000));
    pl.tick(at(4_000));
    assert_eq!(opens(&e, RADIO), 2);
    playing(&e, 0.5);
    pl.tick(at(5_000));
    assert_eq!(reconnect(&pl), None, "playing again");
    for s in 6..=36 {
        playing(&e, s as f64);
        pl.tick(at(s * 1_000));
    }
    drop_stream(&e);
    pl.tick(at(36_000));
    assert_eq!(reconnect(&pl), Some((1, 3)), "the count starts over");
    pl.tick(at(38_900));
    assert_eq!(opens(&e, RADIO), 2);
    pl.tick(at(39_000));
    assert_eq!(opens(&e, RADIO), 3, "3 s again, not 6");
}

/// Paused while waiting to reconnect: no more tries; Play opens the
/// station again from the live edge.
#[test]
fn pause_while_reconnecting_stops_the_tries() {
    let (e, _, mut pl, t0) = player("reconnect-pause");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), t0));
    e.push(EngineEvent::Position {
        pos: 120.0,
        dur: None,
    });
    pl.tick(t0);
    drop_stream(&e);
    pl.tick(at(1_000));
    ok(pl.handle(C1, Command::Toggle, at(2_000)));
    assert!(!pl.snapshot().playing);
    assert_eq!(reconnect(&pl), None);
    pl.tick(at(10_000));
    assert_eq!(opens(&e, RADIO), 1, "no try while paused");
    ok(pl.handle(C1, Command::Play, at(11_000)));
    assert_eq!(opens(&e, RADIO), 2);
    let calls = e.calls();
    let last_open = calls.iter().rev().find(|c| c.starts_with("open"));
    assert_eq!(
        last_open,
        Some(&format!("open {RADIO} radio 0")),
        "{calls:?}"
    );
    assert!(pl.snapshot().playing);
}

/// A paused radio whose connection drops is not reopened behind the
/// user's back: it stays paused until Play.
#[test]
fn paused_radio_that_drops_stays_paused() {
    let (e, _, mut pl, t0) = player("reconnect-paused");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), t0));
    ok(pl.handle(C1, Command::Pause, at(500)));
    drop_stream(&e);
    pl.tick(at(1_000));
    pl.tick(at(30_000));
    assert_eq!(opens(&e, RADIO), 1);
    assert_eq!(reconnect(&pl), None);
    assert!(!pl.snapshot().playing);
    ok(pl.handle(C1, Command::Play, at(31_000)));
    assert_eq!(opens(&e, RADIO), 2);
}

/// The mpv engine's choice: the ICY title, else mpv's media-title unless
/// that is only the URL or its last part (what mpv shows for a stream
/// with no tags).
#[test]
fn stream_title_prefers_icy_then_a_real_media_title() {
    use archr_playerd::state::title_from;
    let url = "https://radio.example/live/stream.mp3?type=http";
    assert_eq!(
        title_from(Some("Djavan - Flor de Lis"), Some("Rádio X"), url).as_deref(),
        Some("Djavan - Flor de Lis")
    );
    assert_eq!(
        title_from(Some(""), Some("Rádio X"), url).as_deref(),
        Some("Rádio X")
    );
    assert_eq!(title_from(None, Some(url), url), None);
    assert_eq!(title_from(None, Some("stream.mp3?type=http"), url), None);
    assert_eq!(title_from(None, Some("stream.mp3"), url), None);
    assert_eq!(title_from(None, None, url), None);
}

/// A stream with a length (a public-domain film) that reaches its end is
/// over, not dropped; a live one ending cleanly is a drop.
#[test]
fn stream_with_a_length_ends_without_reconnect() {
    let (e, _, mut pl, t0) = player("vod-end");
    ok(pl.handle(
        C1,
        load(Kind::Stream, &["https://archive.example/film.mp4"]),
        t0,
    ));
    e.push(EngineEvent::Position {
        pos: 5000.0,
        dur: Some(5000.0),
    });
    e.push(EngineEvent::EndOfFile { error: None });
    let ev = pl.tick(t0);
    assert!(ev.iter().any(|e| matches!(e, Event::Ended)), "{ev:?}");
    assert_eq!(reconnect(&pl), None);
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), t0));
    e.push(EngineEvent::EndOfFile { error: None });
    let ev = pl.tick(t0);
    assert!(!ev.iter().any(|e| matches!(e, Event::Ended)), "{ev:?}");
    assert_eq!(reconnect(&pl), Some((1, 3)));
}

/// F088: what the station says is playing, without control characters and
/// at most 256 characters.
#[test]
fn stream_title_reaches_snapshot_cleaned() {
    let (e, _, mut pl, now) = player("icy");
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), now));
    pl.tick(now);
    e.set_stream_title(Some("Djavan\u{7} - Flor de Lis"));
    let ev = pl.tick(now);
    assert_eq!(
        pl.snapshot().stream_title.as_deref(),
        Some("Djavan - Flor de Lis")
    );
    assert!(ev.iter().any(|e| matches!(e, Event::State(_))), "{ev:?}");
    e.set_stream_title(Some(&"ã".repeat(300)));
    pl.tick(now);
    let t = pl.snapshot().stream_title.clone().unwrap();
    assert_eq!(t.chars().count(), 256);
    // Nothing but control characters is no title.
    e.set_stream_title(Some("\u{1}\u{2}\n"));
    pl.tick(now);
    assert_eq!(pl.snapshot().stream_title, None);
    // Not carried over to the next item.
    e.set_stream_title(Some("Old"));
    pl.tick(now);
    e.set_stream_title(None);
    ok(pl.handle(C1, load(Kind::Radio, &["https://other.example/s"]), now));
    pl.tick(now);
    assert_eq!(pl.snapshot().stream_title, None);
}

#[test]
fn only_referer_and_user_agent_headers_pass() {
    let (e, _, mut pl, now) = player("headers");
    let h = |name: &str, value: &str| Header {
        name: name.into(),
        value: value.into(),
    };
    let mut it = item(RADIO);
    it.headers = vec![
        h("referer", "https://radio.example/"),
        h("Cookie", "session=1"),
        h("User-Agent", "ArchPlayer/1.0 (KHTML, like Gecko)"),
        h("X-Forwarded-For", "1.2.3.4"),
        h("Referer", "https://second.example/"),
        h("User-Agent", "bad\r\nInjected: yes"),
    ];
    ok(pl.handle(
        C1,
        Command::Load {
            kind: Kind::Radio,
            items: vec![it],
            start: 0,
            at: None,
            lang: None,
            max_height: None,
            live: false,
        },
        now,
    ));
    assert!(
        e.calls().contains(&format!(
            "open {RADIO} radio 0 [Referer: https://radio.example/|User-Agent: ArchPlayer/1.0 (KHTML, like Gecko)]"
        )),
        "{:?}",
        e.calls()
    );
}

#[test]
fn resume_keeps_last_radio_station() {
    let (path, st) = store("radio-resume");
    let e = FakeEngine::default();
    let now = Instant::now();
    let mut pl = Player::new(e.clone(), CountPower::default(), st, now);
    let mut station = item(RADIO);
    station.title = Some("Rádio Câmara".into());
    ok(pl.handle(
        C1,
        Command::Load {
            kind: Kind::Radio,
            items: vec![station.clone()],
            start: 0,
            at: None,
            lang: None,
            max_height: None,
            live: false,
        },
        now,
    ));
    ok(pl.handle(C1, Command::Stop, now));
    let saved = ResumeStore::load(&path);
    let (it, kind, _) = saved.last().expect("a last item");
    assert_eq!(kind, Kind::Radio);
    assert_eq!(it, &station);
}

/// Review focus: radio, then IPTV, then radio in one session; each load
/// replaces the last one, the ownership follows the kind and a pending
/// reconnect of the old one never fires.
#[test]
fn radio_then_stream_then_radio_replaces_cleanly() {
    let (e, _, mut pl, t0) = player("kinds");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    const TV: &str = "https://tv.example/live.m3u8";
    const RADIO2: &str = "https://radio2.example/live.aac";
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), t0));
    drop_stream(&e);
    pl.tick(t0);
    assert_eq!(reconnect(&pl), Some((1, 3)));
    ok(pl.handle(C1, load(Kind::Stream, &[TV]), at(1_000)));
    assert_eq!(reconnect(&pl), None);
    assert_eq!(pl.snapshot().kind, Some(Kind::Stream));
    pl.tick(at(5_000));
    assert_eq!(opens(&e, RADIO), 1, "the old radio's retry never fires");
    assert_eq!(opens(&e, TV), 1);
    ok(pl.handle(C2, load(Kind::Radio, &[RADIO2]), at(6_000)));
    assert_eq!(pl.snapshot().kind, Some(Kind::Radio));
    let stops = e.calls().iter().filter(|c| *c == "stop").count();
    // The IPTV's owner goes: the radio that replaced it is nobody's.
    pl.client_gone(C1);
    pl.client_gone(C2);
    assert_eq!(e.calls().iter().filter(|c| *c == "stop").count(), stops);
    assert!(pl.snapshot().playing);
    assert_eq!(
        pl.snapshot().item.as_ref().map(|i| i.path.as_str()),
        Some(RADIO2)
    );
}

/// Plan 4: Spotify plays in Soloist. A `load` of kind spotify never reaches
/// mpv, and until the supervisor exists the Spotify commands are refused.
#[test]
fn spotify_is_never_loaded_into_mpv() {
    let (e, _, mut pl, now) = player("spotify");
    let r = pl.handle(
        C1,
        load(Kind::Spotify, &["spotify:track:2JRo0gjbX4GrCqBYdRohoo"]),
        now,
    );
    assert!(matches!(r, Reply::Err { .. }), "{r:?}");
    assert!(
        e.calls().iter().all(|c| !c.contains("spotify")),
        "{:?}",
        e.calls()
    );
    assert_eq!(pl.snapshot().kind, None);
    for cmd in [
        Command::SpotifyEnable { on: true },
        Command::SpotifyHere,
        Command::SpotifyRenew,
    ] {
        let r = pl.handle(C1, cmd, now);
        assert!(matches!(r, Reply::Err { .. }), "{r:?}");
    }
}

// ---------- Qualidade (S09h, S09i) ----------

const DW_URL: &str = "https://dw.example/master.m3u8";

/// DW's five sizes as `tracks::hls_variants` gives them (1080 playing,
/// as mpv opens a master at hls-bitrate=max).
fn dw_variants() -> Vec<archr_playerd::tracks::HlsVariant> {
    archr_playerd::tracks::hls_variants(DW_LIST)
}

const DW_LIST: &str = r#"[
 {"id":1,"type":"video","demux-h":270,"hls-bitrate":1061313},{"id":1,"type":"audio","hls-bitrate":1061313},
 {"id":3,"type":"video","demux-h":360,"hls-bitrate":1661313},{"id":3,"type":"audio","hls-bitrate":1661313},
 {"id":5,"type":"video","demux-h":540,"hls-bitrate":2141313},{"id":5,"type":"audio","hls-bitrate":2141313},
 {"id":7,"type":"video","demux-h":720,"hls-bitrate":4061313},{"id":7,"type":"audio","hls-bitrate":4061313},
 {"id":9,"type":"video","selected":true,"demux-h":1080,"hls-bitrate":6221313},{"id":9,"type":"audio","selected":true,"hls-bitrate":6221313}
]"#;

fn load_capped(kind: Kind, items: Vec<Item>, max_height: Option<u32>) -> Command {
    Command::Load {
        kind,
        items,
        start: 0,
        at: None,
        lang: None,
        max_height,
        live: false,
    }
}

/// mpv opened the master: its sizes, then the hook before decoding.
fn preload(e: &FakeEngine) {
    e.push(EngineEvent::Tracks {
        video: None,
        tracks: Vec::new(),
        variants: dw_variants(),
    });
    e.push(EngineEvent::Preloaded);
}

fn heights(pl: &Player<FakeEngine, CountPower>) -> Vec<u32> {
    pl.snapshot().variants.iter().map(|v| v.height).collect()
}

#[test]
fn hls_cap_picks_the_variant_before_decoding() {
    let (e, _, mut pl, now) = player("q-cap");
    ok(pl.handle(
        C1,
        load_capped(Kind::Stream, vec![item(DW_URL)], Some(480)),
        now,
    ));
    preload(&e);
    pl.tick(now);
    let calls = e.calls();
    // 360p (ids 3), the tallest within 480, chosen before mpv goes on.
    let pick = calls.iter().position(|c| c == "variant 3 3");
    let go = calls.iter().position(|c| c == "preloaded");
    assert!(pick.is_some() && go > pick, "{calls:?}");
    assert_eq!(heights(&pl), [1080, 720, 540, 360, 270]);
    let s = pl.snapshot();
    assert_eq!(s.variant, None, "Automática");
    assert_eq!(s.variant_now, Some(3));
    assert!(s.variants.iter().all(|v| v.path.is_none()));
}

#[test]
fn hls_without_a_cap_keeps_mpv_choice_and_always_goes_on() {
    let (e, _, mut pl, now) = player("q-nocap");
    ok(pl.handle(C1, load_capped(Kind::Stream, vec![item(DW_URL)], None), now));
    preload(&e);
    pl.tick(now);
    assert!(!e.calls().iter().any(|c| c.starts_with("variant ")));
    assert!(e.calls().contains(&"preloaded".to_string()));
    assert_eq!(pl.snapshot().variant_now, Some(0), "1080 plays");
    // A file with one size: the hook still lets mpv go on.
    let (e, _, mut pl, now) = player("q-file");
    ok(pl.handle(
        C1,
        load_capped(Kind::Video, vec![item("/v/a.mkv")], Some(480)),
        now,
    ));
    e.push(EngineEvent::Preloaded);
    pl.tick(now);
    assert!(e.calls().contains(&"preloaded".to_string()));
    assert!(pl.snapshot().variants.is_empty());
}

#[test]
fn set_variant_switches_and_automatic_comes_back() {
    let (e, _, mut pl, now) = player("q-set");
    ok(pl.handle(
        C1,
        load_capped(Kind::Stream, vec![item(DW_URL)], Some(480)),
        now,
    ));
    preload(&e);
    pl.tick(now);
    ok(pl.handle(C1, Command::SetVariant { variant: Some(1) }, now));
    assert_eq!(e.calls().last().map(String::as_str), Some("variant 7 7"));
    assert_eq!(pl.snapshot().variant, Some(1));
    assert_eq!(pl.snapshot().variant_now, Some(1));
    ok(pl.handle(C1, Command::SetVariant { variant: None }, now));
    assert_eq!(e.calls().last().map(String::as_str), Some("variant 3 3"));
    assert_eq!(pl.snapshot().variant, None);
    assert_eq!(pl.snapshot().variant_now, Some(3));
    assert!(matches!(
        pl.handle(C1, Command::SetVariant { variant: Some(5) }, now),
        Reply::Err { .. }
    ));
    // mpv's own word on what plays wins (its track-list after the switch).
    let mut v = dw_variants();
    for x in &mut v {
        x.selected = x.size.height == 540;
    }
    e.push(EngineEvent::Tracks {
        video: None,
        tracks: Vec::new(),
        variants: v,
    });
    pl.tick(now);
    assert_eq!(pl.snapshot().variant_now, Some(2));
    // Nothing to choose from: refused.
    let (_, _, mut pl, now) = player("q-none");
    ok(pl.handle(C1, load(Kind::Video, &["/v/a.mkv"]), now));
    assert!(matches!(
        pl.handle(C1, Command::SetVariant { variant: Some(0) }, now),
        Reply::Err { .. }
    ));
}

fn film(path: &str) -> Item {
    let mut it = item(path);
    it.variants = [(1080, "_1080.mp4"), (720, "_720.mp4"), (480, "_480.mp4")]
        .iter()
        .map(|(h, end)| archr_player_proto::Variant {
            height: *h,
            bitrate: None,
            path: Some(format!("{}{end}", path.trim_end_matches(".mp4"))),
        })
        .collect();
    it
}

#[test]
fn item_variants_open_the_chosen_file_and_switch_where_it_was() {
    let (e, _, mut pl, now) = player("q-files");
    let url = "https://archive.example/metropolis.mp4";
    ok(pl.handle(
        C1,
        load_capped(Kind::Video, vec![film(url)], Some(480)),
        now,
    ));
    assert!(
        e.calls()
            .contains(&"open https://archive.example/metropolis_480.mp4 video 0".to_string()),
        "{:?}",
        e.calls()
    );
    let s = pl.snapshot();
    // The item stays the app's (its resume key); the sizes lose their
    // addresses on the wire.
    assert_eq!(s.item.as_ref().map(|i| i.path.as_str()), Some(url));
    assert_eq!(heights(&pl), [1080, 720, 480]);
    assert!(s.variants.iter().all(|v| v.path.is_none()));
    assert_eq!(s.variant_now, Some(2));
    e.push(EngineEvent::Position {
        pos: 1060.0,
        dur: Some(8880.0),
    });
    pl.tick(now);
    ok(pl.handle(C1, Command::SetVariant { variant: Some(0) }, now));
    assert_eq!(
        e.calls().last().map(String::as_str),
        Some("open https://archive.example/metropolis_1080.mp4 video 1060")
    );
    assert_eq!(pl.snapshot().variant, Some(0));
    assert_eq!(pl.snapshot().variant_now, Some(0));
    // A file's own tracks (one size each) do not replace its sizes.
    e.push(EngineEvent::Tracks {
        video: None,
        tracks: Vec::new(),
        variants: Vec::new(),
    });
    pl.tick(now);
    assert_eq!(heights(&pl), [1080, 720, 480]);
}

#[test]
fn the_next_item_starts_on_automatic() {
    let (e, _, mut pl, now) = player("q-next");
    let items = vec![
        film("https://archive.example/ep1.mp4"),
        film("https://archive.example/ep2.mp4"),
    ];
    ok(pl.handle(C1, load_capped(Kind::Video, items, Some(720)), now));
    ok(pl.handle(C1, Command::SetVariant { variant: Some(0) }, now));
    ok(pl.handle(C1, Command::Next, now));
    assert_eq!(
        e.calls().last().map(String::as_str),
        Some("open https://archive.example/ep2_720.mp4 video 0")
    );
    assert_eq!(pl.snapshot().variant, None);
    assert_eq!(pl.snapshot().variant_now, Some(1));
    // A new Load forgets the cap it does not carry.
    ok(pl.handle(C1, load_capped(Kind::Stream, vec![item(DW_URL)], None), now));
    preload(&e);
    pl.tick(now);
    assert!(!e.calls().iter().any(|c| c.starts_with("variant ")));
}

#[test]
fn a_dropped_stream_comes_back_at_the_size_chosen() {
    let (e, _, mut pl, t0) = player("q-retry");
    let mut it = film("https://adult.example/v.mp4");
    it.path = "https://adult.example/v_480.mp4".into();
    ok(pl.handle(C1, load_capped(Kind::Stream, vec![it], Some(480)), t0));
    ok(pl.handle(C1, Command::SetVariant { variant: Some(1) }, t0));
    drop_stream(&e);
    pl.tick(t0);
    pl.tick(t0 + Duration::from_secs(4));
    // Once by the pick, once by the try.
    assert_eq!(
        opens(&e, "https://adult.example/v_720.mp4"),
        2,
        "{:?}",
        e.calls()
    );
    assert_eq!(opens(&e, "https://adult.example/v_480.mp4"), 1);
}

/// The video controls cover the bottom band where mpv draws subtitles:
/// while they show, the app asks the daemon to lift them by the part of
/// the screen the controls take (per mille); 0 puts them back.
#[test]
fn subtitles_are_lifted_while_the_controls_show() {
    let (e, _, mut pl, now) = player("sublift");
    ok(pl.handle(C1, Command::SubLift { permille: 250 }, now));
    assert!(e.calls().contains(&"sub_margin 250".to_string()));
    ok(pl.handle(C1, Command::SubLift { permille: 0 }, now));
    assert!(e.calls().contains(&"sub_margin 0".to_string()));
    let r = pl.handle(C1, Command::SubLift { permille: 1001 }, now);
    assert!(matches!(r, Reply::Err { .. }), "{r:?}");
}

/// A track whose length lies (a FLAC said 60 s and played 78.25, on the .10)
/// and whose end mpv never reported: once its position stands still while
/// it plays, the queue goes on. The length is never compared.
fn stall(e: &FakeEngine, pl: &mut Player<FakeEngine, CountPower>, t0: Instant) -> Instant {
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    e.push(EngineEvent::Position {
        pos: 70.0,
        dur: Some(60.0),
    });
    pl.tick(at(100));
    e.push(EngineEvent::Position {
        pos: 78.25,
        dur: Some(60.0),
    });
    pl.tick(at(200));
    // The daemon ticks while it plays (TICK_PLAYING_MS); nothing moves.
    let mut ms = 200;
    while ms < 10_000 {
        ms += 100;
        pl.tick(at(ms));
    }
    at(ms)
}

#[test]
fn a_track_past_its_stated_length_moves_on_when_it_stands_still() {
    let (e, _, mut pl, t0) = player("stall");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), t0));
    stall(&e, &mut pl, t0);
    assert_eq!(opens(&e, "/m/b.flac"), 1, "{:?}", e.calls());
    assert_eq!(pl.snapshot().index, 1);
    assert!(pl.snapshot().playing);
}

#[test]
fn a_stalled_track_follows_shuffle_and_repeat() {
    // Shuffle: the other track of two.
    let (e, _, mut pl, t0) = player("stall-shuffle");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), t0));
    ok(pl.handle(C1, Command::SetShuffle { on: true }, t0));
    stall(&e, &mut pl, t0);
    assert_eq!(opens(&e, "/m/b.flac"), 1, "{:?}", e.calls());
    // Repeat one: the same track again.
    let (e, _, mut pl, t0) = player("stall-repeat-one");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), t0));
    ok(pl.handle(
        C1,
        Command::SetRepeat {
            mode: archr_player_proto::Repeat::One,
        },
        t0,
    ));
    stall(&e, &mut pl, t0);
    assert_eq!(opens(&e, "/m/a.flac"), 2, "{:?}", e.calls());
    assert_eq!(opens(&e, "/m/b.flac"), 0);
    // Repeat all on the last track: back to the first.
    let (e, _, mut pl, t0) = player("stall-repeat-all");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), t0));
    ok(pl.handle(
        C1,
        Command::SetRepeat {
            mode: archr_player_proto::Repeat::All,
        },
        t0,
    ));
    stall(&e, &mut pl, t0);
    assert_eq!(opens(&e, "/m/a.flac"), 2, "{:?}", e.calls());
    // Repeat off on the last track: the queue is over.
    let (e, _, mut pl, t0) = player("stall-last");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), t0));
    stall(&e, &mut pl, t0);
    assert_eq!(opens(&e, "/m/a.flac"), 1);
    assert!(!pl.snapshot().playing);
}

#[test]
fn a_normal_track_ends_on_mpv_end_not_on_its_length() {
    let (e, _, mut pl, t0) = player("normal-end");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), t0));
    // At its stated length and still going: not over yet.
    e.push(EngineEvent::Position {
        pos: 60.0,
        dur: Some(60.0),
    });
    pl.tick(at(100));
    pl.tick(at(1_000));
    assert_eq!(opens(&e, "/m/b.flac"), 0);
    // mpv's end of file: the next one.
    e.push(EngineEvent::EndOfFile { error: None });
    pl.tick(at(1_100));
    assert_eq!(opens(&e, "/m/b.flac"), 1);
}

#[test]
fn a_paused_or_unstarted_track_is_never_taken_for_stalled() {
    let (e, _, mut pl, t0) = player("stall-paused");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), t0));
    // Nothing decoded yet (a slow card): no position, no skip.
    for ms in (100..=20_000).step_by(100) {
        pl.tick(at(ms));
    }
    assert_eq!(opens(&e, "/m/b.flac"), 0);
    e.push(EngineEvent::Position {
        pos: 10.0,
        dur: Some(60.0),
    });
    pl.tick(at(20_100));
    ok(pl.handle(C1, Command::Pause, at(20_200)));
    for ms in (20_300..=60_000).step_by(100) {
        pl.tick(at(ms));
    }
    ok(pl.handle(C1, Command::Play, at(60_100)));
    pl.tick(at(60_200));
    pl.tick(at(61_000));
    assert_eq!(opens(&e, "/m/b.flac"), 0, "{:?}", e.calls());
    // A gap in the ticks (the console slept): no skip either.
    pl.tick(at(200_000));
    assert_eq!(opens(&e, "/m/b.flac"), 0, "{:?}", e.calls());
}

/// The three quick tries of a radio for nothing (the Wi-Fi is off): one
/// error, then t0 + 21 s.
fn give_up_quick_tries(e: &FakeEngine, pl: &mut Player<FakeEngine, CountPower>, t0: Instant) {
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), t0));
    e.push(EngineEvent::Position {
        pos: 5.0,
        dur: None,
    });
    pl.tick(t0);
    for ms in [0, 3_000, 9_000] {
        drop_stream(e);
        pl.tick(at(ms));
        pl.tick(at(ms + 3_000 * (1 << (ms / 3_000).min(2))));
    }
    assert_eq!(opens(e, RADIO), 4, "{:?}", e.calls());
}

/// F089, "reconecta sozinha": after its three quick tries a radio the user
/// keeps chosen is tried again at growing waits, with no new error each
/// time, and plays when the network comes back.
#[test]
fn radio_comes_back_when_the_network_does() {
    let (e, _, mut pl, t0) = player("radio-back");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    give_up_quick_tries(&e, &mut pl, t0);
    drop_stream(&e);
    let ev = pl.tick(at(21_000));
    let errors = ev
        .iter()
        .filter(|e| matches!(e, Event::Error { .. }))
        .count();
    assert_eq!(errors, 1, "said once: {ev:?}");
    assert!(
        !ev.contains(&Event::Ended),
        "the station stays chosen: {ev:?}"
    );
    let s = pl.snapshot();
    assert!(!s.stopped && !s.playing, "{s:?}");
    assert_eq!(reconnect(&pl), None, "no spinner while it waits");
    assert_eq!(s.kind, Some(Kind::Radio));
    // Still no network: tried again later and later, silently.
    let mut tries = Vec::new();
    for ms in (21_100..=200_000).step_by(100) {
        let before = opens(&e, RADIO);
        let ev = pl.tick(at(ms));
        assert!(
            !ev.iter()
                .any(|e| matches!(e, Event::Error { .. } | Event::Ended)),
            "{ev:?}"
        );
        if opens(&e, RADIO) > before {
            tries.push(ms);
            drop_stream(&e);
            pl.tick(at(ms));
        }
    }
    assert!(tries.len() >= 3, "{tries:?}");
    let waits: Vec<u64> = tries.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(waits.windows(2).all(|w| w[1] >= w[0]), "growing: {waits:?}");
    assert!(waits.iter().all(|&w| w <= 30_000), "{waits:?}");
    // The network is back: the next try plays.
    let n = opens(&e, RADIO);
    let mut ms = 200_000;
    while opens(&e, RADIO) == n {
        ms += 100;
        pl.tick(at(ms));
        assert!(ms < 240_000, "no try within 30 s");
    }
    e.push(EngineEvent::Position {
        pos: 0.5,
        dur: None,
    });
    pl.tick(at(ms + 500));
    let s = pl.snapshot();
    assert!(s.playing && !s.stopped, "{s:?}");
    // A later drop starts with the quick tries again.
    drop_stream(&e);
    pl.tick(at(ms + 1_000));
    assert_eq!(reconnect(&pl), Some((1, 3)));
}

/// Paused (or stopped) while it waits for the network: no more tries.
#[test]
fn pause_while_waiting_for_the_network_stops_the_tries() {
    let (e, _, mut pl, t0) = player("radio-wait-pause");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    give_up_quick_tries(&e, &mut pl, t0);
    drop_stream(&e);
    pl.tick(at(21_000));
    ok(pl.handle(C1, Command::Pause, at(22_000)));
    let n = opens(&e, RADIO);
    for ms in (22_100..=200_000).step_by(1_000) {
        pl.tick(at(ms));
    }
    assert_eq!(opens(&e, RADIO), n);
    // Play opens it at once.
    ok(pl.handle(C1, Command::Play, at(200_000)));
    assert_eq!(opens(&e, RADIO), n + 1);
}

/// A video that will not open after one that played: what the snapshot
/// shows is the one that failed (its name, no size, no tracks), never the
/// one before ("quebrado · MKV · 640×360" over a file of junk, on the .10).
#[test]
fn a_video_that_fails_to_open_does_not_show_the_one_before() {
    let (e, _, mut pl, t0) = player("video-fails");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load(Kind::Video, &["/v/quebrado.mkv"]), t0));
    e.push(tracks_event());
    e.push(EngineEvent::Position {
        pos: 4.0,
        dur: Some(181.0),
    });
    pl.tick(at(10));
    e.push(EngineEvent::EndOfFile { error: None });
    pl.tick(at(20));
    e.fail("/v/lixo.mkv");
    let _ = pl.handle(C1, load(Kind::Video, &["/v/lixo.mkv"]), at(30));
    let ev = pl.tick(at(40));
    let s = pl.snapshot();
    assert_eq!(
        s.item.as_ref().map(|i| i.path.as_str()),
        Some("/v/lixo.mkv"),
        "{s:?}"
    );
    assert_eq!(s.video, None);
    assert!(s.tracks.is_empty());
    assert_eq!(s.dur, None);
    assert_eq!(s.pos, 0.0);
    assert!(ev.contains(&Event::Ended), "{ev:?}");
    // It failed later, from mpv: the same.
    let (e, _, mut pl, t0) = player("video-fails-late");
    ok(pl.handle(C1, load(Kind::Video, &["/v/quebrado.mkv"]), t0));
    e.push(tracks_event());
    pl.tick(at(10));
    ok(pl.handle(C1, load(Kind::Video, &["/v/lixo.mkv"]), at(30)));
    e.push(EngineEvent::EndOfFile {
        error: Some("unrecognized file format".into()),
    });
    pl.tick(at(40));
    let s = pl.snapshot();
    assert_eq!(
        s.item.as_ref().map(|i| i.path.as_str()),
        Some("/v/lixo.mkv")
    );
    assert_eq!(s.video, None);
}

/// mpv closes a live radio's stream with no error when the network goes,
/// and gives it a "length" (its cache, 13 to 40 s on the .10). That is a
/// drop, never the end of a track: the same station is tried again.
fn clean_end_with_a_length(e: &FakeEngine, pos: f64) {
    e.push(EngineEvent::Position {
        pos,
        dur: Some(pos + 0.5),
    });
    e.push(EngineEvent::EndOfFile { error: None });
}

/// A try with no network yet ends clean too, before any data.
fn clean_end(e: &FakeEngine) {
    e.push(EngineEvent::EndOfFile { error: None });
}

/// The only station in the queue: its clean end keeps it chosen, tries it
/// again after the quick waits, then at 10, 20 and 30 s, and it plays
/// when the network is back.
#[test]
fn a_radio_whose_stream_ends_clean_is_tried_again_not_ended() {
    let (e, _, mut pl, t0) = player("radio-clean-end");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO]), t0));
    clean_end_with_a_length(&e, 30.0);
    let ev = pl.tick(at(100));
    assert!(!ev.contains(&Event::Ended), "{ev:?}");
    let s = pl.snapshot();
    assert!(!s.stopped, "the station stays chosen: {s:?}");
    assert_eq!(reconnect(&pl), Some((1, 3)));
    // Every try ends clean too (no network): quick tries, then the later
    // waits, never Ended, never another station.
    let mut tries = Vec::new();
    for ms in (200..=150_000).step_by(100) {
        let before = opens(&e, RADIO);
        let ev = pl.tick(at(ms));
        assert!(!ev.contains(&Event::Ended), "at {ms}: {ev:?}");
        if opens(&e, RADIO) > before {
            tries.push(ms);
            clean_end(&e);
            pl.tick(at(ms));
        }
    }
    assert!(tries.len() >= 6, "{tries:?}");
    // The quick tries (3 s, then 6 and 12), then 10, 20 and every 30 s.
    assert_eq!(tries[0], 3_100, "{tries:?}");
    let waits: Vec<u64> = tries.windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(
        waits[..5],
        [6_000, 12_000, 10_000, 20_000, 30_000],
        "{waits:?}"
    );
    assert!(waits[5..].iter().all(|&w| w == 30_000), "{waits:?}");
    assert!(!pl.snapshot().stopped);
    // The network is back: the next try plays the same station.
    let n = opens(&e, RADIO);
    let mut ms = 150_000;
    while opens(&e, RADIO) == n {
        ms += 100;
        pl.tick(at(ms));
        assert!(ms < 190_000, "no try within 30 s");
    }
    e.push(EngineEvent::Position {
        pos: 0.5,
        dur: None,
    });
    pl.tick(at(ms + 500));
    let s = pl.snapshot();
    assert!(s.playing && !s.stopped, "{s:?}");
    assert_eq!(s.item.as_ref().map(|i| i.path.as_str()), Some(RADIO));
}

/// Many stations with shuffle on (the .10's 40 stations jumped to
/// another one): a clean end tries the same station again.
#[test]
fn a_radio_among_many_with_shuffle_ends_clean_into_the_same_station() {
    let (e, _, mut pl, t0) = player("radio-clean-shuffle");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let others = ["https://b.example/s.mp3", "https://c.example/s.mp3"];
    ok(pl.handle(C1, Command::SetShuffle { on: true }, t0));
    ok(pl.handle(C1, load(Kind::Radio, &[RADIO, others[0], others[1]]), t0));
    let first = pl.snapshot().item.clone().unwrap().path;
    clean_end_with_a_length(&e, 25.0);
    pl.tick(at(100));
    for ms in (200..=40_000).step_by(100) {
        let before = opens(&e, &first);
        pl.tick(at(ms));
        if opens(&e, &first) > before {
            clean_end(&e);
            pl.tick(at(ms));
        }
    }
    assert!(opens(&e, &first) >= 3, "{:?}", e.calls());
    for p in [RADIO, others[0], others[1]] {
        if p != first {
            assert_eq!(opens(&e, p), 0, "jumped to {p}: {:?}", e.calls());
        }
    }
    assert_eq!(
        pl.snapshot().item.as_ref().map(|i| i.path.clone()),
        Some(first),
        "still the chosen station"
    );
}

/// A local file with a length still moves on at its clean end.
#[test]
fn a_local_track_with_a_length_still_moves_on_at_its_end() {
    let (e, _, mut pl, t0) = player("local-clean-end");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac", "/m/b.flac"]), t0));
    clean_end_with_a_length(&e, 59.5);
    pl.tick(t0 + Duration::from_millis(100));
    assert_eq!(opens(&e, "/m/b.flac"), 1, "{:?}", e.calls());
    assert_eq!(pl.snapshot().index, 1);
}

fn load_live(kind: Kind, paths: &[&str], live: bool) -> Command {
    Command::Load {
        kind,
        items: paths.iter().map(|p| item(p)).collect(),
        start: 0,
        at: None,
        lang: None,
        max_height: None,
        live,
    }
}

/// A live IPTV channel (the app says so in its Load) that ends clean is
/// tried again, at the radio's growing waits; a film streamed online
/// (not live) still ends at its end.
#[test]
fn a_live_channel_that_ends_clean_is_tried_again_a_film_ends() {
    const TV: &str = "https://tv.example/live.ts";
    const TV2: &str = "https://tv.example/other.ts";
    let (e, _, mut pl, t0) = player("iptv-clean-end");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    ok(pl.handle(C1, load_live(Kind::Stream, &[TV, TV2], true), t0));
    clean_end_with_a_length(&e, 40.0);
    let ev = pl.tick(at(100));
    assert!(!ev.contains(&Event::Ended), "{ev:?}");
    assert_eq!(reconnect(&pl), Some((1, 3)));
    let mut tries = Vec::new();
    for ms in (200..=120_000).step_by(100) {
        let before = opens(&e, TV);
        let ev = pl.tick(at(ms));
        assert!(!ev.contains(&Event::Ended), "at {ms}: {ev:?}");
        if opens(&e, TV) > before {
            tries.push(ms);
            clean_end(&e);
            pl.tick(at(ms));
        }
    }
    assert_eq!(opens(&e, TV2), 0, "never the next channel: {:?}", e.calls());
    let waits: Vec<u64> = tries.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(
        waits.iter().any(|&w| w >= 20_000),
        "the later waits: {waits:?}"
    );
    assert!(!pl.snapshot().stopped);
    // A film from the same kind of source, not live: its end moves on.
    let (e, _, mut pl, t0) = player("vod-clean-end");
    ok(pl.handle(C1, load_live(Kind::Stream, &[TV, TV2], false), t0));
    clean_end_with_a_length(&e, 5_400.0);
    pl.tick(t0 + Duration::from_millis(100));
    assert_eq!(opens(&e, TV2), 1, "{:?}", e.calls());
}

/// An update replaces the daemon's file; systemd keeps the old one
/// running. The snapshot says which version runs, so the app can tell.
#[test]
fn the_snapshot_says_which_daemon_runs() {
    let (_, _, pl, _) = player("daemon-version");
    assert_eq!(
        pl.snapshot().daemon.as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
}

/// Its file replaced by an update, the daemon restarts itself (the
/// server exits with `upgrade::EXIT_UPGRADED`, systemd starts the new
/// one) only once it is idle: nothing plays, no radio waits for the
/// network, the app is closed.
#[test]
fn a_replaced_daemon_restarts_only_when_idle_and_the_app_is_closed() {
    let (e, _, mut pl, t0) = player("daemon-replaced");
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    assert!(!pl.restart_due(false), "not replaced: never");
    pl.set_app_connected(true);
    assert!(!pl.restart_due(true), "the app is open");
    pl.set_app_connected(false);
    assert!(pl.restart_due(true), "idle and closed");
    ok(pl.handle(C1, load(Kind::Music, &["/m/a.flac"]), at(0)));
    assert!(!pl.restart_due(true), "music plays");
    ok(pl.handle(C1, Command::Pause, at(100)));
    assert!(pl.restart_due(true), "paused with the app closed: idle");
    // A radio waiting for the network is still chosen.
    give_up_quick_tries(&e, &mut pl, at(1_000));
    drop_stream(&e);
    pl.tick(at(22_000));
    assert!(!pl.snapshot().playing);
    assert!(!pl.restart_due(true), "a radio waits for the network");
    ok(pl.handle(C1, Command::Stop, at(23_000)));
    assert!(pl.restart_due(true));
}
