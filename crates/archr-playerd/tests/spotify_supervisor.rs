//! Soloist's supervisor (plan 4, Task 3), driven against a fake Soloist
//! (`tests/bin/fake_soloist.rs`) that serves the recorded fixtures over a
//! local WebSocket. No network, no real Soloist.
//!
//! Time: the supervisor takes `now` from its caller, so the tests run a
//! clock that is the real one plus what they skip: backoffs and the idle
//! stop are tried in seconds of synthetic time while the fake answers in
//! real milliseconds.

use archr_player_proto::{Command, Item, Kind, Reply, SpotifyState};
use archr_playerd::engine::fake::FakeEngine;
use archr_playerd::resume::ResumeStore;
use archr_playerd::spotify::supervisor::{
    default_route_iface, log_line_ok, Renewer, Supervisor, IDLE_STOP, RENEW_AGAIN, RESTART_BACKOFF,
};
use archr_playerd::spotify::ws::Change;
use archr_playerd::state::{ClientId, Player, Power};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NAME: &str = "ArcherOS (Test)";

/// A Soloist root as Task 4 leaves it: `current/soloist` (here the fake)
/// and the script the fake follows.
fn rig(name: &str, script: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("archr-sup-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("current")).unwrap();
    std::os::unix::fs::symlink(
        env!("CARGO_BIN_EXE_fake_soloist"),
        root.join("current/soloist"),
    )
    .unwrap();
    set_script(&root, script);
    root
}

fn set_script(root: &Path, script: &str) {
    std::fs::write(root.join("fake-script"), script).unwrap();
}

fn lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// Every start of the fake: `{"pid":..,"argv":[..]}`.
fn runs(root: &Path) -> Vec<Value> {
    lines(&root.join("fake-runs.jsonl"))
}

/// Every command the fake received.
fn received(root: &Path) -> Vec<String> {
    lines(&root.join("fake-recv.jsonl"))
        .iter()
        .map(|v| v["command"].as_str().unwrap_or("").to_owned())
        .collect()
}

fn pid_of(run: &Value) -> i32 {
    run["pid"].as_i64().unwrap() as i32
}

/// The process is gone (or a zombie nobody waited for yet).
fn gone(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat
            .rsplit_once(')')
            .is_some_and(|(_, rest)| rest.trim_start().starts_with('Z')),
    }
}

/// Real time plus what the test skipped.
struct Clock {
    skipped: Duration,
}

impl Clock {
    fn new() -> Self {
        Clock {
            skipped: Duration::ZERO,
        }
    }
    fn now(&self) -> Instant {
        Instant::now() + self.skipped
    }
    fn skip(&mut self, d: Duration) {
        self.skipped += d;
    }
}

/// Network signature the test sets (None: no route).
#[derive(Clone)]
struct Net(Arc<Mutex<Option<u64>>>);

impl Net {
    fn new() -> Self {
        Net(Arc::new(Mutex::new(Some(1))))
    }
    fn set(&self, s: Option<u64>) {
        *self.0.lock().unwrap() = s;
    }
}

fn supervisor(root: &Path, net: &Net) -> Supervisor {
    let n = net.clone();
    Supervisor::new(root.to_path_buf(), NAME.into()).with_net(move || *n.0.lock().unwrap())
}

/// Ticks in real time (no skip) until `cond` or 5 s; the changes seen.
fn pump(
    sup: &mut Supervisor,
    clock: &Clock,
    app: bool,
    cond: impl Fn(&Supervisor) -> bool,
) -> Vec<Change> {
    let end = Instant::now() + Duration::from_secs(5);
    let mut changes = Vec::new();
    loop {
        changes.extend(sup.tick(clock.now(), app));
        if cond(sup) {
            return changes;
        }
        assert!(Instant::now() < end, "condition not reached in 5 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Skips `total` in steps of `step`, letting the fake answer (30 ms of
/// real ticks) after each one.
fn advance(sup: &mut Supervisor, clock: &mut Clock, app: bool, total: Duration, step: Duration) {
    let mut done = Duration::ZERO;
    while done < total {
        clock.skip(step);
        done += step;
        let end = Instant::now() + Duration::from_millis(30);
        while Instant::now() < end {
            sup.tick(clock.now(), app);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn state(sup: &Supervisor, clock: &Clock) -> SpotifyState {
    sup.info(clock.now()).expect("set up").state
}

fn one_line(fixture: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/soloist")
        .join(fixture);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    v.to_string()
}

/// The recorded playback_state, playing on this console.
fn playing_here() -> String {
    let mut v: Value = serde_json::from_str(&one_line("rec-playback_state.json")).unwrap();
    v["status"] = "playing".into();
    v["is_active"] = true.into();
    v.to_string()
}

const LOGGED_OUT: &str = "listen\naccept\nsend rec-auth_state-logged-out.json\n";

fn paired_and_playing() -> String {
    format!(
        "listen\naccept\nsend rec-auth_state.json\nraw {}\n",
        playing_here()
    )
}

fn connected_waiting(sup: &Supervisor) -> bool {
    sup.connected() && sup.info(Instant::now()).unwrap().state == SpotifyState::Waiting
}

#[test]
fn starts_with_exact_arguments() {
    let root = rig("args", LOGGED_OUT);
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::write(root.join("data/soloist.api_key"), "KEYKEYKEY123\n").unwrap();
    let (net, clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    let r = runs(&root);
    assert_eq!(r.len(), 1);
    let argv: Vec<&str> = r[0]["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    let data = root.join("data");
    let cache = root.join("cache");
    assert_eq!(
        argv,
        [
            "-n",
            NAME,
            "-D",
            data.to_str().unwrap(),
            "-C",
            cache.to_str().unwrap(),
            "-z",
            "100",
            "--ws",
            "127.0.0.1:0",
            "-i",
            "100"
        ]
    );
    assert!(!argv.iter().any(|a| a.contains("KEYKEYKEY123")));
}

/// Soloist at 100 is unity gain, like mpv at 100: the console's volume
/// keys (the system sink) are the only ones that set how loud the console
/// is. A lower volume the phone set is never carried into the next start
/// (owner's report, 0.16.13: Spotify at its maximum quieter than the rest).
#[test]
fn restart_starts_at_full_volume_after_the_phone_lowered_it() {
    let script = format!(
        "listen\naccept\nsend rec-auth_state.json\nraw {}\nsend rec-volume_changed.json\n",
        playing_here()
    );
    let root = rig("volkeep", &script);
    let (net, clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, |s| {
        s.snapshot(Instant::now()).volume == 35
    });
    sup.rename("Sala", clock.now()).unwrap();
    pump(&mut sup, &clock, true, |_| runs(&root).len() == 2);
    let argv = &runs(&root)[1]["argv"];
    let i = argv
        .as_array()
        .unwrap()
        .iter()
        .position(|a| a == "-i")
        .expect("-i given");
    assert_eq!(argv[i + 1], "100");
}

#[test]
fn restarts_once_per_network_change() {
    let root = rig("netchange", LOGGED_OUT);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(20),
        Duration::from_secs(1),
    );
    assert_eq!(runs(&root).len(), 1, "same network: no restart");
    net.set(Some(2));
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(30),
        Duration::from_secs(1),
    );
    let r = runs(&root);
    assert_eq!(r.len(), 2, "one restart for one change");
    assert!(gone(pid_of(&r[0])));
    pump(&mut sup, &clock, true, connected_waiting);
}

#[test]
fn no_restart_loop_while_offline() {
    let root = rig("offline", LOGGED_OUT);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    net.set(None);
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(60),
        Duration::from_secs(2),
    );
    assert_eq!(runs(&root).len(), 1, "no restart while there is no route");
    assert_eq!(state(&sup, &clock), SpotifyState::Offline);
    // The route comes back (the Wi-Fi reconnected): one restart.
    net.set(Some(1));
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(30),
        Duration::from_secs(1),
    );
    assert_eq!(runs(&root).len(), 2);
    pump(&mut sup, &clock, true, connected_waiting);
}

#[test]
fn crash_restarts_with_backoff() {
    let root = rig("crash", "exit 1\n");
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    for (i, wait) in RESTART_BACKOFF[..2].iter().enumerate() {
        let expected = i + 1;
        pump(&mut sup, &clock, true, |s| !s.running());
        assert_eq!(runs(&root).len(), expected);
        advance(
            &mut sup,
            &mut clock,
            true,
            *wait - Duration::from_millis(300),
            *wait - Duration::from_millis(300),
        );
        assert_eq!(runs(&root).len(), expected, "too early after {wait:?}");
        advance(
            &mut sup,
            &mut clock,
            true,
            Duration::from_millis(600),
            Duration::from_millis(600),
        );
        pump(&mut sup, &clock, true, |_| {
            runs(&root).len() == expected + 1
        });
    }
    assert_eq!(RESTART_BACKOFF[0], Duration::from_secs(2));
    assert_eq!(RESTART_BACKOFF[1], Duration::from_secs(5));
}

#[test]
fn crashing_on_and_on_shows_failed() {
    let root = rig("crashed", "exit 1\n");
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    for _ in 0..4 {
        pump(&mut sup, &clock, true, |s| !s.running());
        advance(
            &mut sup,
            &mut clock,
            true,
            Duration::from_secs(61),
            Duration::from_secs(61),
        );
    }
    pump(&mut sup, &clock, true, |s| !s.running());
    assert!(runs(&root).len() >= 4);
    assert!(matches!(
        state(&sup, &clock),
        SpotifyState::Failed {
            error: archr_player_proto::SpotifyError::Crashed
        }
    ));
}

#[test]
fn hung_ws_detected_and_restarted() {
    let root = rig("hung", "listen\naccept\nhang\n");
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, |s| s.connected());
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(10),
        Duration::from_secs(10),
    );
    assert_eq!(runs(&root).len(), 1, "a ping went out, not answered yet");
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(6),
        Duration::from_secs(6),
    );
    let first = pid_of(&runs(&root)[0]);
    assert!(gone(first), "no answer in 5 s: killed");
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(3),
        Duration::from_secs(3),
    );
    assert_eq!(runs(&root).len(), 2);
}

#[test]
fn answering_soloist_is_not_hung() {
    let root = rig("alive", LOGGED_OUT);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(60),
        Duration::from_secs(1),
    );
    assert_eq!(runs(&root).len(), 1);
    assert!(received(&root).iter().any(|c| c == "get_state"));
}

#[test]
fn ws_reconnects_without_restart() {
    let root = rig(
        "reconnect",
        "listen\naccept\nsend rec-auth_state-logged-out.json\nclose\n",
    );
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    let accepts = |root: &Path| {
        std::fs::read_to_string(root.join("fake-accepts.log"))
            .unwrap_or_default()
            .lines()
            .count()
    };
    pump(&mut sup, &clock, true, |s| {
        s.connected() && accepts(&root) == 2
    });
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(3),
        Duration::from_secs(1),
    );
    assert!(sup.connected());
    assert_eq!(runs(&root).len(), 1, "the same Soloist, a new socket");
}

#[test]
fn idle_stop_after_120_s_without_app() {
    let root = rig("idle", LOGGED_OUT);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    let pid = pid_of(&runs(&root)[0]);
    advance(
        &mut sup,
        &mut clock,
        false,
        IDLE_STOP - Duration::from_secs(2),
        Duration::from_secs(2),
    );
    assert!(sup.running(), "still within IDLE_STOP");
    advance(
        &mut sup,
        &mut clock,
        false,
        Duration::from_secs(4),
        Duration::from_secs(2),
    );
    assert!(!sup.running());
    assert!(gone(pid));
    assert_eq!(runs(&root).len(), 1);
    // Without the app it is not started again.
    advance(
        &mut sup,
        &mut clock,
        false,
        Duration::from_secs(30),
        Duration::from_secs(2),
    );
    assert_eq!(runs(&root).len(), 1);
    // The app opens: it starts.
    pump(&mut sup, &clock, true, connected_waiting);
    assert_eq!(runs(&root).len(), 2);
}

#[test]
fn not_started_without_the_app() {
    let root = rig("noapp", LOGGED_OUT);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    advance(
        &mut sup,
        &mut clock,
        false,
        Duration::from_secs(10),
        Duration::from_secs(1),
    );
    assert!(runs(&root).is_empty());
}

#[test]
fn keeps_running_while_playing_without_app() {
    let root = rig("playing", &paired_and_playing());
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, |s| s.playing());
    advance(
        &mut sup,
        &mut clock,
        false,
        IDLE_STOP * 2,
        Duration::from_secs(2),
    );
    assert!(sup.running());
    assert_eq!(runs(&root).len(), 1);
}

#[test]
fn fragmented_frame_reassembled() {
    let script = format!(
        "listen\naccept\nsend rec-auth_state.json\nfrag {}\n",
        playing_here()
    );
    let root = rig("frag", &script);
    let (net, clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, |s| s.playing());
    let snap = sup.snapshot(clock.now());
    assert_eq!(snap.kind, Some(Kind::Spotify));
    assert!(snap.item.is_some());
}

#[test]
fn exit_10_triggers_renewal_then_start() {
    let root = rig("expired", "exit 10\n");
    let (net, clock) = (Net::new(), Clock::new());
    let calls = Arc::new(Mutex::new(0));
    let c = calls.clone();
    let renewer: Renewer = Arc::new(move |root: &Path, progress: &mut dyn FnMut(u8)| {
        *c.lock().unwrap() += 1;
        progress(50);
        set_script(root, LOGGED_OUT);
        Ok(())
    });
    let mut sup = supervisor(&root, &net).with_renewer(renewer);
    pump(&mut sup, &clock, true, |_| *calls.lock().unwrap() == 1);
    pump(&mut sup, &clock, true, connected_waiting);
    assert_eq!(
        runs(&root).len(),
        2,
        "started again right after the renewal"
    );
    assert_eq!(*calls.lock().unwrap(), 1);
}

#[test]
fn renewal_failure_shows_download_error() {
    let root = rig("renewfail", "exit 10\n");
    let (net, clock) = (Net::new(), Clock::new());
    let renewer: Renewer = Arc::new(|_: &Path, _: &mut dyn FnMut(u8)| Err("cdn 404".into()));
    let mut sup = supervisor(&root, &net).with_renewer(renewer);
    pump(&mut sup, &clock, true, |s| {
        matches!(
            s.info(Instant::now()).unwrap().state,
            SpotifyState::Failed {
                error: archr_player_proto::SpotifyError::Download
            }
        )
    });
    assert_eq!(runs(&root).len(), 1);
}

#[test]
fn rss_ceiling_restarts_when_idle() {
    let script = format!("alloc 210\n{LOGGED_OUT}");
    let root = rig("rss", &script);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(40),
        Duration::from_secs(2),
    );
    assert_eq!(runs(&root).len(), 1, "not yet 60 s above the ceiling");
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(30),
        Duration::from_secs(2),
    );
    assert_eq!(runs(&root).len(), 2);
}

#[test]
fn rss_ceiling_only_logged_while_playing() {
    let script = format!("alloc 210\n{}", paired_and_playing());
    let root = rig("rssplay", &script);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, |s| s.playing());
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(90),
        Duration::from_secs(2),
    );
    assert_eq!(runs(&root).len(), 1);
}

#[test]
fn dies_with_the_daemon() {
    let root = rig("pdeath", LOGGED_OUT);
    // Killed however the test ends (a host left running would keep the
    // test run's output open).
    struct Host(std::process::Child);
    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut host = Host(
        std::process::Command::new(env!("CARGO_BIN_EXE_supervisor_host"))
            .arg(&root)
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + Duration::from_secs(5);
    while runs(&root).is_empty() {
        assert!(Instant::now() < end, "the host never started the fake");
        std::thread::sleep(Duration::from_millis(10));
    }
    let pid = pid_of(&runs(&root)[0]);
    host.0.kill().unwrap();
    host.0.wait().unwrap();
    let end = Instant::now() + Duration::from_secs(1);
    while !gone(pid) {
        assert!(Instant::now() < end, "the fake Soloist outlived its parent");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn elsewhere_debounced_at_pairing() {
    // Recorded at pairing: active, inactive 0.3 s later, active again.
    let script = "listen\naccept\nsend rec-auth_state.json\nsend rec-device_changed.json\n\
                  sleep 400\nsend rec-device_changed-active.json\n";
    let root = rig("flicker", script);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    let mut changes = pump(&mut sup, &clock, true, |s| s.logged_in() && !s.here());
    assert_eq!(state(&sup, &clock), SpotifyState::Active, "within 2 s");
    changes.extend(pump(&mut sup, &clock, true, |s| s.here()));
    clock.skip(Duration::from_secs(3));
    changes.extend(sup.tick(clock.now(), true));
    assert!(!changes
        .iter()
        .any(|c| matches!(c, Change::ControllerElsewhere(_))));
    assert_eq!(state(&sup, &clock), SpotifyState::Active);
}

#[test]
fn elsewhere_after_2_s_is_reported() {
    let script = "listen\naccept\nsend rec-auth_state.json\nsend rec-device_changed.json\n";
    let root = rig("takeover", script);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, |s| s.logged_in() && !s.here());
    clock.skip(Duration::from_millis(2100));
    let changes = sup.tick(clock.now(), true);
    assert!(changes
        .iter()
        .any(|c| matches!(c, Change::ControllerElsewhere(_))));
    assert_eq!(state(&sup, &clock), SpotifyState::Elsewhere);
}

#[test]
fn rename_restarts_with_the_new_name() {
    let root = rig("rename", LOGGED_OUT);
    let (net, clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    sup.rename("Sala", clock.now()).unwrap();
    pump(&mut sup, &clock, true, |_| runs(&root).len() == 2);
    assert_eq!(runs(&root)[1]["argv"][1], "Sala");
    assert_eq!(
        std::fs::read_to_string(root.join("name")).unwrap().trim(),
        "Sala"
    );
    assert_eq!(sup.info(clock.now()).unwrap().device, "Sala");
}

#[test]
fn disabled_stops_and_stays_off() {
    let root = rig("disable", LOGGED_OUT);
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    let pid = pid_of(&runs(&root)[0]);
    sup.set_enabled(false).unwrap();
    pump(&mut sup, &clock, true, |s| !s.running());
    assert!(gone(pid));
    assert_eq!(state(&sup, &clock), SpotifyState::Off);
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(10),
        Duration::from_secs(1),
    );
    assert_eq!(runs(&root).len(), 1);
    // A new daemon reads the choice back.
    let again = supervisor(&root, &net);
    assert_eq!(state(&again, &clock), SpotifyState::Off);
}

#[test]
fn not_installed_without_a_build() {
    let root = rig("nobuild", LOGGED_OUT);
    std::fs::remove_file(root.join("current/soloist")).unwrap();
    let (net, mut clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(5),
        Duration::from_secs(1),
    );
    assert_eq!(state(&sup, &clock), SpotifyState::NotInstalled);
    assert!(runs(&root).is_empty());
}

#[test]
fn never_set_up_has_no_info() {
    let root = std::env::temp_dir().join(format!("archr-sup-{}-none", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let sup = Supervisor::new(root, NAME.into());
    assert!(sup.info(Instant::now()).is_none());
}

#[test]
fn soloist_log_lines_filtered() {
    let key = Some("KEYKEYKEY123");
    assert!(log_line_ok(
        "api: websocket server listening on 127.0.0.1:37059",
        key
    ));
    assert!(!log_line_ok("using key KEYKEYKEY123 now", key));
    assert!(!log_line_ok("GET / Authorization: Bearer abc", key));
    assert!(!log_line_ok(
        "2026-12-11 10:54:14.549: logged in as someone",
        key
    ));
    assert!(log_line_ok("playing spotify:track:x", None));
}

#[test]
fn default_route_read_from_proc_net_route() {
    let route =
        "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                 wlan0\t00000000\t0103A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                 wlan0\t0003A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n";
    assert_eq!(default_route_iface(route).as_deref(), Some("wlan0"));
    let no_default =
        "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                      wlan0\t0003A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n";
    assert_eq!(default_route_iface(no_default), None);
    let down =
        "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                wlan0\t00000000\t0103A8C0\t0002\t0\t0\t600\t00000000\t0\t0\t0\n";
    assert_eq!(default_route_iface(down), None, "route not up");
}

// Arbitration: one source plays at a time.

#[derive(Clone, Default)]
struct NoPower;
impl Power for NoPower {
    fn power_off(&mut self) {}
}

fn music() -> Command {
    Command::Load {
        kind: Kind::Music,
        items: vec![Item {
            path: "/m/a.flac".into(),
            title: None,
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        }],
        start: 0,
        at: None,
        lang: None,
        max_height: None,
        live: false,
    }
}

fn player_with(root: &Path, net: &Net) -> (FakeEngine, Player<FakeEngine, NoPower>) {
    let e = FakeEngine::default();
    let store = ResumeStore::load(&root.join("resume.json"));
    let mut pl =
        Player::new(e.clone(), NoPower, store, Instant::now()).with_spotify(supervisor(root, net));
    pl.set_app_connected(true);
    (e, pl)
}

fn tick_until<E: archr_playerd::engine::Engine, P: Power>(
    pl: &mut Player<E, P>,
    cond: impl Fn(&Player<E, P>) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(5);
    while !cond(pl) {
        assert!(Instant::now() < end, "condition not reached in 5 s");
        pl.tick(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn spotify_playing_pauses_mpv() {
    let script = format!(
        "listen\naccept\nsleep 200\nsend rec-auth_state.json\nraw {}\n",
        playing_here()
    );
    let root = rig("arb-mpv", &script);
    let net = Net::new();
    let (e, mut pl) = player_with(&root, &net);
    assert!(matches!(
        pl.handle(ClientId(1), music(), Instant::now()),
        Reply::Ok { .. }
    ));
    assert!(pl.snapshot().playing);
    tick_until(&mut pl, |p| p.snapshot().kind == Some(Kind::Spotify));
    assert!(
        e.calls().contains(&"pause true".to_string()),
        "{:?}",
        e.calls()
    );
    assert!(pl.snapshot().playing, "Spotify plays");
    assert!(pl.snapshot().spotify.is_some());
}

#[test]
fn mpv_load_pauses_spotify() {
    let root = rig("arb-sp", &paired_and_playing());
    let net = Net::new();
    let (e, mut pl) = player_with(&root, &net);
    tick_until(&mut pl, |p| p.snapshot().kind == Some(Kind::Spotify));
    assert!(matches!(
        pl.handle(ClientId(1), music(), Instant::now()),
        Reply::Ok { .. }
    ));
    let end = Instant::now() + Duration::from_secs(5);
    while !received(&root).iter().any(|c| c == "pause") {
        assert!(Instant::now() < end, "Soloist never got pause");
        pl.tick(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(pl.snapshot().kind, Some(Kind::Music));
    assert!(e.calls().contains(&"open /m/a.flac music 0".to_string()));
}

#[test]
fn spotify_source_routes_transport_to_soloist() {
    let root = rig("route", &paired_and_playing());
    let net = Net::new();
    let (e, mut pl) = player_with(&root, &net);
    tick_until(&mut pl, |p| p.snapshot().kind == Some(Kind::Spotify));
    for cmd in [Command::Next, Command::Pause] {
        assert!(matches!(
            pl.handle(ClientId(1), cmd, Instant::now()),
            Reply::Ok { .. }
        ));
    }
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let r = received(&root);
        if r.iter().any(|c| c == "skip_next") && r.iter().any(|c| c == "pause") {
            break;
        }
        assert!(Instant::now() < end, "Soloist got {r:?}");
        pl.tick(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!e.calls().iter().any(|c| c.starts_with("open")));
}

#[test]
fn spotify_commands_without_spotify_set_up_are_refused() {
    let e = FakeEngine::default();
    let dir = std::env::temp_dir().join(format!("archr-sup-{}-plain", std::process::id()));
    let store = ResumeStore::load(&dir.join("resume.json"));
    let mut pl = Player::new(e, NoPower, store, Instant::now());
    let r = pl.handle(ClientId(1), Command::SpotifyHere, Instant::now());
    assert!(matches!(r, Reply::Err { .. }), "{r:?}");
}

// ------------------------------------------------- Task 4: builds and renewal

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// `build.json` of the rig's build, downloaded `days` ago.
fn dated(root: &Path, days: u64) -> u64 {
    let fetched = unix_now() - days * 86_400;
    std::fs::write(
        root.join("current/build.json"),
        format!(r#"{{"version":"soloist test","fetched":{fetched},"size":1}}"#),
    )
    .unwrap();
    fetched
}

/// A renewer that counts its calls, waits for `gate` to open, writes a
/// fresh build.json and answers `Ok` (or `Err` while `fail` is above 0,
/// counting it down).
struct FakeRenew {
    calls: Arc<Mutex<u32>>,
    gate: Arc<Mutex<bool>>,
    fail: Arc<Mutex<u32>>,
}

impl FakeRenew {
    fn new(fail: u32) -> Self {
        FakeRenew {
            calls: Arc::new(Mutex::new(0)),
            gate: Arc::new(Mutex::new(true)),
            fail: Arc::new(Mutex::new(fail)),
        }
    }
    fn renewer(&self) -> Renewer {
        let (calls, gate, fail) = (self.calls.clone(), self.gate.clone(), self.fail.clone());
        Arc::new(move |root: &Path, _: &mut dyn FnMut(u8)| {
            *calls.lock().unwrap() += 1;
            while !*gate.lock().unwrap() {
                std::thread::sleep(Duration::from_millis(5));
            }
            let mut f = fail.lock().unwrap();
            if *f > 0 {
                *f -= 1;
                return Err("cdn 404".into());
            }
            dated(root, 0);
            Ok(())
        })
    }
    fn calls(&self) -> u32 {
        *self.calls.lock().unwrap()
    }
}

#[test]
fn valid_until_from_the_build() {
    let root = rig("valid", LOGGED_OUT);
    let fetched = dated(&root, 10);
    let (net, clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    let info = sup.info(clock.now()).unwrap();
    assert_eq!(info.valid_until, Some(fetched + 90 * 86_400));
}

#[test]
fn soloist_expiry_line_kept_with_the_build() {
    let root = rig(
        "expiryline",
        "say 2026-12-11 10:57:33.938: client expires in 3 days\nlisten\naccept\nsend rec-auth_state-logged-out.json\n",
    );
    dated(&root, 0);
    let (net, clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, |s| {
        s.info(Instant::now())
            .unwrap()
            .valid_until
            .is_some_and(|v| v <= unix_now() + 3 * 86_400 && v > unix_now() + 2 * 86_400)
    });
}

#[test]
fn background_renewal_when_due_keeps_soloist_running() {
    let root = rig("bgrenew", LOGGED_OUT);
    dated(&root, 81);
    let (net, clock) = (Net::new(), Clock::new());
    let fake = FakeRenew::new(0);
    *fake.gate.lock().unwrap() = false;
    let mut sup = supervisor(&root, &net).with_renewer(fake.renewer());
    pump(&mut sup, &clock, true, |_| fake.calls() == 1);
    pump(&mut sup, &clock, true, connected_waiting);
    // While it downloads, Soloist keeps running and the state is not
    // "renewing": nothing for the user to wait for.
    let end = Instant::now() + Duration::from_millis(300);
    while Instant::now() < end {
        sup.tick(clock.now(), true);
        assert!(sup.connected());
        assert_eq!(state(&sup, &clock), SpotifyState::Waiting);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(runs(&root).len(), 1);
    *fake.gate.lock().unwrap() = true;
    // Done, nothing playing: restarted once on the new build.
    pump(&mut sup, &clock, true, |s| {
        runs(&root).len() == 2 && connected_waiting(s)
    });
    assert_eq!(fake.calls(), 1, "not due any more");
}

#[test]
fn background_renewal_waits_while_playing() {
    // The build falls due while Spotify plays (Soloist says 1 day left).
    let script = format!(
        "{}sleep 100\nsay x: client expires in 1 day\n",
        paired_and_playing()
    );
    let root = rig("bgplaying", &script);
    dated(&root, 0);
    let (net, mut clock) = (Net::new(), Clock::new());
    let fake = FakeRenew::new(0);
    let mut sup = supervisor(&root, &net).with_renewer(fake.renewer());
    pump(&mut sup, &clock, true, |s| {
        s.playing()
            && s.info(Instant::now())
                .unwrap()
                .valid_until
                .is_some_and(|v| v <= unix_now() + 86_400)
    });
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(30),
        Duration::from_secs(5),
    );
    assert_eq!(fake.calls(), 0);
}

#[test]
fn background_renewal_failure_is_quiet_and_retried_later() {
    let root = rig("bgfail", LOGGED_OUT);
    dated(&root, 81);
    let (net, mut clock) = (Net::new(), Clock::new());
    let fake = FakeRenew::new(1);
    let mut sup = supervisor(&root, &net).with_renewer(fake.renewer());
    pump(&mut sup, &clock, true, |_| fake.calls() == 1);
    pump(&mut sup, &clock, true, connected_waiting);
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(600),
        Duration::from_secs(60),
    );
    assert_eq!(fake.calls(), 1, "not again before RENEW_AGAIN");
    assert_eq!(
        state(&sup, &clock),
        SpotifyState::Waiting,
        "the old build still works"
    );
    advance(
        &mut sup,
        &mut clock,
        true,
        RENEW_AGAIN,
        Duration::from_secs(300),
    );
    pump(&mut sup, &clock, true, |_| fake.calls() == 2);
}

#[test]
fn failed_renewal_after_expiry_is_retried_alone() {
    let root = rig("fgretry", "exit 10\n");
    let (net, mut clock) = (Net::new(), Clock::new());
    let fake = FakeRenew::new(1);
    let mut sup = supervisor(&root, &net).with_renewer(fake.renewer());
    pump(&mut sup, &clock, true, |s| {
        matches!(
            s.info(Instant::now()).unwrap().state,
            SpotifyState::Failed { .. }
        )
    });
    set_script(&root, LOGGED_OUT);
    advance(
        &mut sup,
        &mut clock,
        true,
        Duration::from_secs(600),
        Duration::from_secs(60),
    );
    assert_eq!(fake.calls(), 1);
    advance(
        &mut sup,
        &mut clock,
        true,
        RENEW_AGAIN,
        Duration::from_secs(300),
    );
    pump(&mut sup, &clock, true, connected_waiting);
    assert_eq!(fake.calls(), 2);
}

#[test]
fn old_builds_pruned_once_the_new_one_answers() {
    let root = std::env::temp_dir().join(format!("archr-sup-{}-prune", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for b in ["builds/100", "builds/200"] {
        std::fs::create_dir_all(root.join(b)).unwrap();
    }
    std::os::unix::fs::symlink(
        env!("CARGO_BIN_EXE_fake_soloist"),
        root.join("builds/200/soloist"),
    )
    .unwrap();
    std::os::unix::fs::symlink("builds/200", root.join("current")).unwrap();
    set_script(&root, LOGGED_OUT);
    let (net, clock) = (Net::new(), Clock::new());
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, connected_waiting);
    assert!(!root.join("builds/100").exists(), "old build removed");
    assert!(root.join("builds/200/soloist").exists());
}

// Plan 4, Task 7: "Continuar tocando nos jogos" (owner's decision, off by
// default) and the game-start signal; Soloist's queue asked for.

#[test]
fn game_start_pauses_spotify_unless_kept() {
    let root = rig("game", &paired_and_playing());
    let net = Net::new();
    let (_e, mut pl) = player_with(&root, &net);
    tick_until(&mut pl, |p| p.snapshot().kind == Some(Kind::Spotify));
    assert_eq!(
        pl.snapshot().spotify.as_ref().map(|s| s.keep_in_games),
        Some(false),
        "off by default"
    );
    assert!(matches!(
        pl.handle(ClientId(1), Command::GameStarted, Instant::now()),
        Reply::Ok { .. }
    ));
    let end = Instant::now() + Duration::from_secs(5);
    while !received(&root).iter().any(|c| c == "pause") {
        assert!(Instant::now() < end, "Soloist never got pause");
        pl.tick(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
    // Kept: a game changes nothing.
    let root = rig("game-kept", &paired_and_playing());
    let (_e, mut pl) = player_with(&root, &net);
    tick_until(&mut pl, |p| p.snapshot().kind == Some(Kind::Spotify));
    assert!(matches!(
        pl.handle(
            ClientId(1),
            Command::SpotifyKeepInGames { on: true },
            Instant::now()
        ),
        Reply::Ok { .. }
    ));
    assert!(root.join("keep_in_games").exists());
    tick_until(&mut pl, |p| {
        p.snapshot()
            .spotify
            .as_ref()
            .is_some_and(|s| s.keep_in_games)
    });
    assert!(matches!(
        pl.handle(ClientId(1), Command::GameStarted, Instant::now()),
        Reply::Ok { .. }
    ));
    let end = Instant::now() + Duration::from_millis(300);
    while Instant::now() < end {
        pl.tick(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!received(&root).iter().any(|c| c == "pause"));
    assert!(pl.snapshot().playing, "Spotify plays on over the game");
}

#[test]
fn keep_in_games_is_remembered_and_turned_off() {
    let root = rig("keep", LOGGED_OUT);
    let net = Net::new();
    let mut sup = supervisor(&root, &net);
    sup.set_keep_in_games(true).unwrap();
    let sup = supervisor(&root, &net);
    assert!(sup.info(Instant::now()).unwrap().keep_in_games);
    let mut sup = sup;
    sup.set_keep_in_games(false).unwrap();
    assert!(!root.join("keep_in_games").exists());
    assert!(
        !supervisor(&root, &net)
            .info(Instant::now())
            .unwrap()
            .keep_in_games
    );
}

#[test]
fn game_start_without_spotify_is_fine() {
    let e = FakeEngine::default();
    let dir = std::env::temp_dir().join(format!("archr-sup-{}-game-plain", std::process::id()));
    let store = ResumeStore::load(&dir.join("resume.json"));
    let mut pl = Player::new(e.clone(), NoPower, store, Instant::now());
    assert!(matches!(
        pl.handle(ClientId(1), music(), Instant::now()),
        Reply::Ok { .. }
    ));
    let r = pl.handle(ClientId(1), Command::GameStarted, Instant::now());
    assert!(matches!(r, Reply::Ok { .. }), "{r:?}");
    assert!(pl.snapshot().playing, "music goes on over games");
}

#[test]
fn track_change_asks_soloist_for_the_queue() {
    let root = rig("queue", &paired_and_playing());
    let net = Net::new();
    let clock = Clock::new();
    let mut sup = supervisor(&root, &net);
    pump(&mut sup, &clock, true, |s| s.playing());
    let end = Instant::now() + Duration::from_secs(5);
    while !received(&root).iter().any(|c| c == "get_queue") {
        assert!(Instant::now() < end, "never asked: {:?}", received(&root));
        sup.tick(clock.now(), true);
        std::thread::sleep(Duration::from_millis(5));
    }
}
