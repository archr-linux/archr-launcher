//! Measuring a run and telling the week.
mod common;
use archr_index::playlog::{append, read};
use archr_panel::play;
use archr_panel::playtime::week;
use common::Console;
use serde_json::{json, Value};
use std::fs;
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LOG: &str = "/storage/.config/archr";
const LIGHT: &str = "/sys/class/backlight/backlight/bl_power";

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn sleeper(seconds: &str) -> Child {
    Command::new("sleep").arg(seconds).spawn().unwrap()
}

/// Runs the meter over a process of `seconds`, a tick every 100 ms.
fn measured(c: &Console, seconds: &str, during: impl FnOnce()) -> Duration {
    let mut run = sleeper(seconds);
    let (root, pid) = (c.dir.path().to_path_buf(), run.id());
    let meter = std::thread::spawn(move || play::measure(&root, pid, Duration::from_millis(100)));
    during();
    run.wait().unwrap();
    meter.join().unwrap().unwrap()
}

#[test]
fn a_run_lasts_as_long_as_its_process() {
    let c = Console::new();
    c.put(LIGHT, "0\n");
    let t = measured(&c, "1.5", || ());
    assert!((1400..1900).contains(&(t.as_millis() as u64)), "{t:?}");
}

#[test]
fn time_with_the_screen_off_is_not_played() {
    let c = Console::new();
    c.put(LIGHT, "0\n");
    let t = measured(&c, "2", || {
        std::thread::sleep(Duration::from_millis(500));
        c.put(LIGHT, "4\n");
        std::thread::sleep(Duration::from_millis(1000));
        c.put(LIGHT, "0\n");
    });
    assert!((700..1400).contains(&(t.as_millis() as u64)), "{t:?}");
}

#[test]
fn on_a_tv_the_consoles_own_screen_does_not_matter() {
    let c = Console::new();
    c.put(LIGHT, "4\n");
    c.put("/sys/class/drm/card0-HDMI-A-1/status", "connected\n");
    let t = measured(&c, "1", || ());
    assert!(t.as_millis() > 900, "{t:?}");
}

#[test]
fn a_process_already_gone_ends_at_once() {
    let c = Console::new();
    let mut gone = sleeper("0");
    gone.wait().unwrap();
    let start = Instant::now();
    assert!(play::measure(c.dir.path(), gone.id(), Duration::from_secs(60)).is_err());
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// One run of `seconds` under `system`: what the log says of it.
fn recorded(system: &str, seconds: &str) -> Vec<archr_index::playlog::Play> {
    let c = Console::new();
    c.put(LIGHT, "0\n");
    let mut run = sleeper(seconds);
    let (root, pid) = (c.dir.path().to_path_buf(), run.id());
    c.put(
        "/run/archr/current-game",
        format!("/roms/gba/a.gba\n{pid}\n{system}\nretroarch\nmgba\n"),
    );
    // The process is the machine's, its folder in /proc the test's.
    fs::create_dir_all(c.at(&format!("/proc/{pid}"))).unwrap();
    let meter = std::thread::spawn(move || play::run(&root, pid));
    run.wait().unwrap();
    meter.join().unwrap();
    read(&c.at(LOG), 0)
}

#[test]
fn a_run_is_recorded_from_its_mark() {
    let all = recorded("gba", "11");
    assert_eq!(all.len(), 1);
    assert_eq!(
        (all[0].system.as_str(), all[0].rom.as_str()),
        ("gba", "/roms/gba/a.gba")
    );
    assert!((11..=12).contains(&all[0].seconds), "{all:?}");
    assert!(all[0].start.abs_diff(now() - 11) <= 2);
}

#[test]
fn a_tool_is_not_a_game() {
    assert!(recorded("tools", "11").is_empty());
}

#[test]
fn a_game_that_closed_at_once_was_not_played() {
    assert!(recorded("gba", "0.2").is_empty());
}

#[test]
fn a_week_is_seven_days_of_the_consoles_own_clock() {
    // 2026-12-31 02:00 UTC is still the 30th at UTC-3.
    let now = 1_798_682_400;
    let west = |_: u64| -3 * 3600;
    let day = 24 * 3600;
    let runs = [
        (now - 3600, 600),
        (now - day, 60),
        (now - 6 * day, 50),
        (now - 7 * day, 999),
    ];
    let w = week(&runs, now, &west);
    let days: Vec<_> = w.iter().map(|d| d.0.as_str()).collect();
    assert_eq!(days[0], "2026-12-24");
    assert_eq!(days[6], "2026-12-30");
    assert_eq!(
        w.iter().map(|d| d.1).collect::<Vec<_>>(),
        [50, 0, 0, 0, 0, 60, 600]
    );
    // A run over midnight is split between its days.
    let midnight = 1_798_686_000; // 2026-12-31 00:00 at UTC-3
    let w = week(&[(midnight - 100, 300)], midnight + 3600, &west);
    assert_eq!((w[5].1, w[6].1), (100, 200));
}

#[test]
fn the_page_gets_the_week_the_games_and_the_systems() {
    let c = Console::new();
    let empty = c.get("/api/playtime").json();
    assert_eq!(
        (&empty["since"], &empty["top"], &empty["recent"]),
        (&Value::Null, &json!([]), &json!([]))
    );
    assert_eq!(empty["week"].as_array().unwrap().len(), 7);
    let c = Console::new();
    c.put(
        "/usr/share/archr/systems.cfg",
        "<systemList><system><name>gba</name><fullname>Game Boy Advance</fullname><path>/storage/roms/gba</path><extension>.gba</extension></system></systemList>",
    );
    c.put("/storage/roms/gba/a.gba", "x");
    c.put(
        "/storage/roms/gba/gamelist.xml",
        "<gameList><game><path>./a.gba</path><name>Azure</name><playcount>14</playcount></game></gameList>",
    );
    let dir = c.at(LOG);
    let t = now();
    append(&dir, "gba", "/roms/gba/a.gba", 600, t - 7200).unwrap();
    append(&dir, "snes", "/roms/snes/Chrono (USA).sfc", 4000, t - 3600).unwrap();
    // The same game by its other path.
    append(&dir, "gba", "/storage/roms/gba/a.gba", 60, t - 60).unwrap();
    let v = c.get("/api/playtime").json();
    assert_eq!(v["since"], t - 7800);
    assert_eq!(
        v["top"],
        json!([
            { "name": "Chrono (USA)", "system": "snes", "seconds": 4000, "count": 0 },
            { "name": "Azure", "system": "Game Boy Advance", "seconds": 660, "count": 14 },
        ])
    );
    assert_eq!(
        v["by_system"][1],
        json!({ "system": "Game Boy Advance", "seconds": 660 })
    );
    assert_eq!(
        v["recent"][0],
        json!({ "name": "Azure", "system": "Game Boy Advance", "start": t - 120, "seconds": 60 })
    );
    assert_eq!(v["recent"].as_array().unwrap().len(), 2, "one line a game");
    assert_eq!(v["playing"], Value::Null);
    c.put(
        "/run/archr/current-game",
        "/roms/gba/a.gba\n1\ngba\nretroarch\nmgba\n",
    );
    assert_eq!(
        c.get("/api/playtime").json()["playing"],
        json!({ "seconds": 660, "count": 14 })
    );
    let days = v["week"].as_array().unwrap();
    assert_eq!(
        days.iter()
            .map(|d| d["seconds"].as_u64().unwrap())
            .sum::<u64>(),
        4660
    );
}

#[test]
fn the_lists_say_what_was_opened_before_the_log_began() {
    let c = Console::new();
    for (system, name, count, last) in [
        ("gba", "Um", 3, "20261230T100000"),
        ("nes", "Dois", 0, ""),
        ("snes", "Três", 9, "20261229T100000"),
    ] {
        c.put(&format!("/storage/roms/{system}/a.rom"), "x");
        c.put(
            &format!("/storage/roms/{system}/gamelist.xml"),
            format!("<gameList><game><path>./a.rom</path><name>{name}</name><playcount>{count}</playcount><lastplayed>{last}</lastplayed></game></gameList>"),
        );
    }
    let v = c.get("/api/playtime").json();
    let opened = v["opened"].as_array().unwrap();
    let opened: Vec<_> = opened
        .iter()
        .map(|g| (g["name"].as_str().unwrap(), g["count"].as_u64().unwrap()))
        .collect();
    assert_eq!(opened, [("Um", 3), ("Três", 9)]);
}
