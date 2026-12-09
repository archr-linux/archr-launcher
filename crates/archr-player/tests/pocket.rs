//! "Apagar tela" (F079, follow-up f): the backlight turned down for the
//! pocket always comes back, however the app ends: woken by a button,
//! closed, a panic, SIGTERM/SIGINT; and, when the app dies without running
//! anything (SIGKILL, abort), the daemon sets it back (tests in
//! archr-playerd's state.rs) because the app armed it.
//!
//! The tools run for real here against a fake `archr-levels` on their own
//! PATH, which prints 60 when asked the level and logs every level set.
use archr_player::app::{reconnected, Cx, Tools};
use archr_player::daemon::DaemonLink;
use archr_player_proto::Command;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FAKE_LEVELS: &str = r#"#!/bin/sh
# archr-levels brightness [N] (builtins only: PATH is its folder)
log="${0%/*}/levels.log"
if [ $# -eq 1 ]; then echo 60; else echo "set $2" >> "$log"; fi
"#;

fn fake_path() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("archr-levels");
    std::fs::write(&bin, FAKE_LEVELS).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

fn levels(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("levels.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn woken_sets_level_back() {
    let dir = fake_path();
    let mut tools = Tools::spawn_with_path(dir.path());
    tools.pocket_on(50);
    assert!(tools.pocket_level().is_some());
    tools.pocket_off();
    assert_eq!(tools.pocket_level(), None);
    drop(tools);
    // The level read before turning it down (60), not the one shown (50).
    assert_eq!(levels(dir.path()), ["set 0", "set 60"]);
}

#[test]
fn closed_in_pocket_sets_level_back() {
    let dir = fake_path();
    let mut tools = Tools::spawn_with_path(dir.path());
    tools.pocket_on(50);
    drop(tools);
    assert_eq!(levels(dir.path()), ["set 0", "set 60"]);
}

#[test]
fn panic_in_pocket_sets_level_back() {
    let dir = fake_path();
    let path = dir.path().to_path_buf();
    let result = std::panic::catch_unwind(move || {
        let mut tools = Tools::spawn_with_path(&path);
        tools.pocket_on(50);
        panic!("a bug while the screen is off");
    });
    assert!(result.is_err());
    assert_eq!(levels(dir.path()), ["set 0", "set 60"]);
}

#[test]
fn reconnect_arms_daemon_again() {
    // A restarted daemon knows nothing of the pocket: the app arms it again
    // on every (re)connect, after the settings.
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    reconnected(&mut cx);
    assert!(!cx
        .daemon
        .sent()
        .iter()
        .any(|c| matches!(c, Command::Pocket { .. })));
    cx.tools.pocket_on(50);
    reconnected(&mut cx);
    assert_eq!(
        cx.daemon.sent().last(),
        Some(&Command::Pocket { level: Some(50) })
    );
}

/// The app's loop in small: SDL's events, the tools in pocket mode, out on
/// SDL's Quit, which SDL raises on SIGTERM and SIGINT (as `app::run`).
/// Runs only when [`signal_in_pocket_sets_level_back`] starts it.
#[test]
fn pocket_child() {
    let Some(dir) = std::env::var_os("ARCH_PLAYER_POCKET_CHILD").map(PathBuf::from) else {
        return;
    };
    let sdl = sdl2::init().unwrap();
    let _events = sdl.event().unwrap();
    let mut pump = sdl.event_pump().unwrap();
    let mut tools = Tools::spawn_with_path(&dir);
    tools.pocket_on(50);
    std::fs::write(dir.join("ready"), b"").unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        if let Some(sdl2::event::Event::Quit { .. }) = pump.wait_event_timeout(100) {
            return;
        }
    }
    panic!("no Quit");
}

#[test]
fn signal_in_pocket_sets_level_back() {
    for signal in [libc::SIGTERM, libc::SIGINT] {
        let dir = fake_path();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "pocket_child", "--test-threads=1"])
            .env("ARCH_PLAYER_POCKET_CHILD", dir.path())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while !dir.path().join("ready").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        // The level was turned down before the signal.
        let until = Instant::now() + Duration::from_secs(5);
        while levels(dir.path()).is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(levels(dir.path()), ["set 0"], "signal {signal}");
        // SAFETY: a plain kill(2) to our own child.
        assert_eq!(unsafe { libc::kill(child.id() as i32, signal) }, 0);
        let status = child.wait().unwrap();
        assert!(status.success(), "signal {signal}: {status:?}");
        assert_eq!(
            levels(dir.path()),
            ["set 0", "set 60"],
            "signal {signal} sets the level back"
        );
    }
}
