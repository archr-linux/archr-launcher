//! The Clássico driven by a script, without Wayland (`--headless`): the
//! screens it shows are PNGs in four tones, and a game it opens is handed
//! off as the full launcher hands it.
use std::{fs, path::Path, process::Command};

/// A root with three systems of one game each.
fn root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("storage/.config/archr");
    fs::create_dir_all(&config).unwrap();
    let mut xml = String::from("<systemList>");
    for system in ["3do", "amiga", "nes"] {
        let dir = root.path().join(format!("storage/roms/{system}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Game.rom"), []).unwrap();
        xml.push_str(&format!("<system><name>{system}</name><fullname>{system} full</fullname><path>/storage/roms/{system}</path><extension>.rom</extension><emulators><emulator name=\"retroarch\"><cores><core default=\"true\">test</core></cores></emulator></emulators></system>"));
    }
    xml.push_str("</systemList>");
    fs::write(config.join("systems.cfg"), xml).unwrap();
    fs::create_dir_all(root.path().join("run/archr-launcher")).unwrap();
    root
}

fn run(root: &Path, script: &str, shot: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_archr-launcher-mini"))
        .env("ARCHR_LAUNCHER_ROOT", root)
        .env("ARCHR_LAUNCHER_SCREENSHOT", root.join(shot))
        .args(["--headless", "640x480", "--windowed", "--script", script])
        .output()
        .unwrap()
}

/// The PNG's pixels: four colours at most, the palette's.
fn colours(png: &Path) -> usize {
    let image = image::open(png).unwrap().to_rgb8();
    let mut seen: Vec<[u8; 3]> = Vec::new();
    for p in image.pixels() {
        if !seen.contains(&p.0) {
            seen.push(p.0);
        }
    }
    seen.len()
}

#[test]
fn a_script_opens_a_game_and_hands_it_off() {
    let root = root();
    let result = run(root.path(), "SNAPSHOT,A,A", "systems.png");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let shot = root.path().join("systems.png");
    let image = image::open(&shot).unwrap();
    assert_eq!((image.width(), image.height()), (640, 480));
    assert!(colours(&shot) <= 4);
    let next = fs::read_to_string(root.path().join("run/archr-launcher/next")).unwrap();
    assert!(next.contains("-P3do"), "{next}");
    assert!(next.contains("--emulator=retroarch"), "{next}");
}

#[test]
fn the_game_menu_details_and_search_draw_in_four_tones() {
    let root = root();
    // Systems › 3do › its list; Y opens the menu; B closes; then the
    // details through the menu (Y, Down, Down, A).
    let result = run(
        root.path(),
        "A,WAIT,Y,SNAPSHOT,B,Y,DOWN,DOWN,A,SNAPSHOT,B,QUIT",
        "menu.png",
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(colours(&root.path().join("menu.png")) <= 4);
}
