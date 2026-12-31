//! The console's picture and the page's buttons, over stubs of the
//! console's own commands.
mod common;
use common::Console;
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

/// A command of the console that notes its arguments in `calls`.
fn stub(c: &Console, name: &str, body: &str) {
    let calls = c.at("/calls");
    let text = format!(
        "#!/bin/sh\necho \"{name} $*\" >> '{}'\n{body}\n",
        calls.display()
    );
    let p = c.put(&format!("/usr/bin/{name}"), text);
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}

fn calls(c: &Console) -> Vec<String> {
    let all = fs::read_to_string(c.at("/calls")).unwrap_or_default();
    let root = c.dir.path().to_string_lossy().into_owned();
    all.lines().map(|l| l.replace(&root, "")).collect()
}

/// systemd-run --wait: runs what comes after its own options.
fn system(c: &Console) {
    let run = "while [ \"${1#--}\" != \"$1\" ]; do shift; done; exec \"$@\"";
    stub(c, "systemd-run", run);
    stub(c, "systemctl", "");
}

fn game(c: &Console) {
    c.put(
        "/run/archr/current-game",
        "/roms/gba/a.gba\n1\ngba\nretroarch\nmgba\n",
    );
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

#[test]
fn five_pages_share_one_picture() {
    let c = Console::new();
    stub(&c, "grim", "sleep 0.2; printf 'JPEG'");
    std::thread::scope(|s| {
        for _ in 0..5 {
            s.spawn(|| {
                let a = c.get("/api/screen");
                assert_eq!((a.code, a.body.as_slice()), (200, b"JPEG".as_slice()));
                assert_eq!(a.header("Content-Type").unwrap(), "image/jpeg");
                assert_eq!(a.header("Cache-Control").unwrap(), "no-store");
            });
        }
    });
    assert_eq!(calls(&c), ["grim -t jpeg -q 60 -"]);
}

#[test]
fn a_new_picture_every_half_second_and_every_two_in_a_game() {
    let c = Console::new();
    stub(&c, "grim", "printf 'JPEG'");
    c.get("/api/screen");
    c.get("/api/screen");
    assert_eq!(calls(&c).len(), 1);
    wait(550);
    c.get("/api/screen");
    assert_eq!(calls(&c).len(), 2);
    game(&c);
    wait(550);
    c.get("/api/screen");
    assert_eq!(calls(&c).len(), 2);
    wait(1500);
    c.get("/api/screen");
    assert_eq!(calls(&c).len(), 3);
}

#[test]
fn a_capture_that_hangs_is_ended() {
    let c = Console::new();
    // The child it leaves holds the pipe too.
    stub(&c, "grim", "sleep 30");
    let start = Instant::now();
    let a = c.get("/api/screen");
    assert_eq!((a.code, a.error().as_str()), (503, "screen"));
    let took = start.elapsed();
    assert!(
        took >= Duration::from_secs(3) && took < Duration::from_secs(4),
        "{took:?}"
    );
    // Those that waited with it get its answer, not three seconds more.
    c.get("/api/screen");
    assert_eq!(calls(&c).len(), 1);
}

#[test]
fn no_picture_is_an_answer() {
    let c = Console::new();
    assert_eq!(c.get("/api/screen").code, 503);
    stub(&c, "grim", "printf 'half'; exit 1");
    wait(550);
    assert_eq!(c.get("/api/screen").code, 503);
}

#[test]
fn a_dark_screen_is_left_alone() {
    let c = Console::new();
    stub(&c, "grim", "printf 'JPEG'");
    c.put("/sys/class/backlight/backlight/bl_power", "4\n");
    let a = c.get("/api/screen");
    assert_eq!((a.code, a.error().as_str()), (503, "screen_off"));
    assert!(calls(&c).is_empty());
}

#[test]
fn the_screenshot_goes_to_the_consoles_folder() {
    let c = Console::new();
    stub(&c, "archr-screenshot", "");
    game(&c);
    assert_eq!(c.post("/api/screenshot", &json!({})).code, 200);
    assert_eq!(calls(&c), ["archr-screenshot "]);
    stub(&c, "archr-screenshot", "exit 1");
    let a = c.post("/api/screenshot", &json!({}));
    assert_eq!((a.code, a.error().as_str()), (503, "screen"));
}

#[test]
fn save_and_close_says_how_it_went() {
    let c = Console::new();
    system(&c);
    game(&c);
    for (exit, code, error) in [
        (0, 200, ""),
        (1, 409, "no_game"),
        (3, 409, "no_state"),
        (4, 503, "io"),
    ] {
        stub(&c, "archr-game-save-exit", &format!("exit {exit}"));
        let a = c.post("/api/save-exit", &json!({}));
        assert_eq!((a.code, a.error().as_str()), (code, error));
    }
    let all = calls(&c);
    assert!(all[0].starts_with("systemd-run --wait"), "{all:?}");
    assert_eq!(all[1], "archr-game-save-exit switch");
}

#[test]
fn the_report_is_a_file_to_download() {
    let c = Console::new();
    system(&c);
    let zip = "/storage/roms/relatorios/archr-relatorio-20261231-1700.zip";
    c.put(zip, "PK");
    stub(
        &c,
        "archr-report",
        &format!("echo REPORT={zip}; echo SIZE=2"),
    );
    let a = c.post("/api/report", &json!({}));
    assert_eq!(a.code, 200);
    let v = a.json();
    assert_eq!(
        v,
        json!({ "place": "games", "path": "relatorios/archr-relatorio-20261231-1700.zip", "size": 2 })
    );
    let got = c.get(&format!(
        "/api/get?place=games&path={}",
        v["path"].as_str().unwrap()
    ));
    assert_eq!((got.code, got.body.as_slice()), (200, b"PK".as_slice()));
    game(&c);
    let a = c.post("/api/report", &json!({}));
    assert_eq!((a.code, a.error().as_str()), (409, "paused"));
    assert_eq!(calls(&c).len(), 2, "nothing runs beside a game");
}

#[test]
fn a_report_that_fails_or_names_another_folder_is_not_offered() {
    let c = Console::new();
    system(&c);
    c.put("/etc/passwd", "x");
    for body in ["exit 1", "echo REPORT=/etc/passwd", "echo nada"] {
        stub(&c, "archr-report", body);
        let a = c.post("/api/report", &json!({}));
        assert_eq!((a.code, a.error().as_str()), (503, "io"), "{body}");
    }
}

#[test]
fn power_needs_a_yes() {
    let c = Console::new();
    system(&c);
    for api in ["reboot", "poweroff"] {
        for body in [
            json!({}),
            json!({ "confirm": false }),
            json!({ "confirm": "true" }),
        ] {
            let a = c.post(&format!("/api/{api}"), &body);
            assert_eq!((a.code, a.error().as_str()), (400, "confirm"));
        }
    }
    assert!(calls(&c).is_empty());
    assert_eq!(c.post("/api/reboot", &json!({ "confirm": true })).code, 200);
    assert_eq!(
        c.post("/api/poweroff", &json!({ "confirm": true })).code,
        200
    );
    assert_eq!(
        calls(&c),
        [
            "systemctl --no-block reboot",
            "systemctl --no-block poweroff"
        ]
    );
}

#[test]
fn an_open_game_is_saved_before_the_power_goes() {
    let c = Console::new();
    system(&c);
    stub(&c, "archr-game-save-exit", "exit 4");
    game(&c);
    // Not saved: the power goes anyway, as from the console's own button.
    assert_eq!(
        c.post("/api/poweroff", &json!({ "confirm": true })).code,
        200
    );
    let all = calls(&c);
    assert_eq!(
        all[1..],
        [
            "archr-game-save-exit suspend",
            "systemctl --no-block poweroff"
        ]
    );
}

#[test]
fn a_command_the_console_does_not_have_is_an_error() {
    let c = Console::new();
    let a = c.post("/api/reboot", &json!({ "confirm": true }));
    assert_eq!((a.code, a.error().as_str()), (503, "io"));
    assert_eq!(c.send("POST", "/api/screenshot", "", b"nada").code, 400);
}
