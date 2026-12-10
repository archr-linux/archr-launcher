use archr_player_proto::{Command, Event, Item, Kind, Reply, SleepAction};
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
    }
}

fn load(kind: Kind, paths: &[&str]) -> Command {
    Command::Load {
        kind,
        items: paths.iter().map(|p| item(p)).collect(),
        start: 0,
        at: None,
        lang: None,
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
