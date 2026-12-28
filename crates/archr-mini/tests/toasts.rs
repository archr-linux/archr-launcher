//! A notice (toast) leaves on its own when its time is up, with no button
//! pressed, and the Clássico draws a frame only when what it shows changes.
use std::{fs, process::Command};

#[test]
fn a_toast_goes_away_without_input_and_frames_stay_few() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    let config = r.join("storage/.config/archr");
    fs::create_dir_all(&config).unwrap();
    let dir = r.join("storage/roms/nes");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("Game.rom"), []).unwrap();
    fs::write(
        config.join("systems.cfg"),
        "<systemList><system><name>nes</name><fullname>NES</fullname><path>/storage/roms/nes</path><extension>.rom</extension><emulators><emulator name=\"retroarch\"><cores><core default=\"true\">t</core></cores></emulator></emulators></system></systemList>",
    )
    .unwrap();
    let cfg = r.join("storage/.config/system/configs");
    fs::create_dir_all(&cfg).unwrap();
    // The shortest time a card stays: 3 s.
    fs::write(cfg.join("system.cfg"), "launcher.toasts.duration=3\n").unwrap();
    fs::create_dir_all(r.join("run/archr-launcher")).unwrap();
    let spool = r.join("run/archr/notify");
    fs::create_dir_all(&spool).unwrap();
    fs::write(spool.join("t.toast"), "info\nupdates\nUm aviso\n").unwrap();
    // About 6 s of WAIT (150 ms a step), no button at all.
    let script = vec!["WAIT"; 40].join(",") + ",QUIT";
    let out = Command::new(env!("CARGO_BIN_EXE_archr-launcher-mini"))
        .env("ARCHR_LAUNCHER_ROOT", r)
        .env("ARCHR_FRAME_STATS", "1")
        .args(["--headless", "640x480", "--windowed", "--script", &script])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{log}");
    let frames: Vec<&str> = log
        .lines()
        .filter_map(|l| l.strip_prefix("archr-launcher-mini: frame toasts="))
        .collect();
    assert!(frames.contains(&"1"), "the toast showed: {frames:?}\n{log}");
    assert_eq!(frames.last(), Some(&"0"), "it went away: {frames:?}");
    assert!(!spool.join("t.toast").exists(), "the spool file was taken");
    // Six seconds idle with a card: a handful of frames, not ten a second.
    assert!(frames.len() <= 12, "{} frames: {frames:?}", frames.len());
}

/// The idle screen opens when nothing is pressed for its wait, shows the
/// clock in text, and the first press closes it back to the same screen.
#[test]
fn the_idle_screen_opens_by_itself_and_a_press_closes_it() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    let config = r.join("storage/.config/archr");
    fs::create_dir_all(&config).unwrap();
    for system in ["nes", "snes"] {
        let dir = r.join(format!("storage/roms/{system}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Game.rom"), []).unwrap();
    }
    fs::write(
        config.join("systems.cfg"),
        "<systemList><system><name>nes</name><fullname>NES</fullname><path>/storage/roms/nes</path><extension>.rom</extension><emulators><emulator name=\"retroarch\"><cores><core default=\"true\">t</core></cores></emulator></emulators></system><system><name>snes</name><fullname>SNES</fullname><path>/storage/roms/snes</path><extension>.rom</extension><emulators><emulator name=\"retroarch\"><cores><core default=\"true\">t</core></cores></emulator></emulators></system></systemList>",
    )
    .unwrap();
    fs::create_dir_all(r.join("run/archr-launcher")).unwrap();
    // DOWN to the second system; then ~3 s of nothing (the wait is 1.5 s);
    // B wakes it (and is spent on that); A then opens snes's game.
    let script = format!(
        "WAIT,DOWN,{},SNAPSHOT,B,WAIT,SNAPSHOT,A,WAIT,A",
        vec!["WAIT"; 20].join(",")
    );
    let out = Command::new(env!("CARGO_BIN_EXE_archr-launcher-mini"))
        .env("ARCHR_LAUNCHER_ROOT", r)
        .env("ARCHR_MINI_IDLE_AFTER_MS", "1500")
        .env("ARCHR_FRAME_STATS", "1")
        .env("ARCHR_LAUNCHER_SCREENSHOT", r.join("shot-%n.png"))
        .args(["--headless", "640x480", "--windowed", "--script", &script])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{log}");
    let pixels = |n: usize| {
        image::open(r.join(format!("shot-{n}.png")))
            .unwrap()
            .to_rgb8()
    };
    let (idle, back) = (pixels(1), pixels(2));
    // The idle screen: the status band at the top is gone (nothing but the
    // middle lines); back on the list it is there again.
    let band = |img: &image::RgbImage| {
        (0..640)
            .filter(|x| img.get_pixel(*x, 31) != img.get_pixel(0, 300))
            .count()
    };
    assert!(band(&idle) < 10, "idle has no status band");
    assert!(band(&back) > 600, "the list's status band is back");
    let next = fs::read_to_string(r.join("run/archr-launcher/next")).unwrap_or_default();
    assert!(
        next.contains("-Psnes"),
        "the press only woke it; the place stayed: {next}"
    );
    // A frame per change (presses, snapshots, the screen opening), not
    // ten a second over the 3 s of waiting.
    let frames = log.matches("frame toasts=").count();
    assert!(frames <= 15, "{frames} frames\n{log}");
}
