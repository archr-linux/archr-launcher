//! Carrossel (m23, m23b): one system or game at a time, ◀ ▶ move and stop
//! at either end, its place "N de M"; the Clássico driven by a script and
//! drawn in process.
use std::{fs, path::Path, process::Command};

/// Three systems; nes with three games.
fn root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("storage/.config/archr");
    fs::create_dir_all(&config).unwrap();
    let mut xml = String::from("<systemList>");
    for (system, games) in [("3do", 1), ("amiga", 1), ("nes", 3)] {
        let dir = root.path().join(format!("storage/roms/{system}"));
        fs::create_dir_all(&dir).unwrap();
        for n in 1..=games {
            fs::write(dir.join(format!("Game{n}.rom")), []).unwrap();
        }
        xml.push_str(&format!("<system><name>{system}</name><fullname>{system} full</fullname><path>/storage/roms/{system}</path><extension>.rom</extension><emulators><emulator name=\"retroarch\"><cores><core default=\"true\">test</core></cores></emulator></emulators></system>"));
    }
    xml.push_str("</systemList>");
    fs::write(config.join("systems.cfg"), xml).unwrap();
    fs::create_dir_all(root.path().join("run/archr-launcher")).unwrap();
    root
}

/// The game a script ends up handing off, from both carousels.
fn launched(script: &str) -> String {
    let root = root();
    let out = Command::new(env!("CARGO_BIN_EXE_archr-launcher-mini"))
        .env("ARCHR_LAUNCHER_ROOT", root.path())
        .env("ARCHR_MINI_SYSTEMS_VIEW", "carousel")
        .env("ARCHR_MINI_GAMES_VIEW", "carousel")
        .args(["--headless", "640x480", "--windowed", "--script", script])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::read_to_string(root.path().join("run/archr-launcher/next")).unwrap_or_default()
}

#[test]
fn right_and_left_move_and_stop_at_the_ends() {
    // Systems: 3do, amiga, nes. ▶ ▶ is nes; more ▶ stays there.
    let next = launched("WAIT,RIGHT,RIGHT,A,WAIT,A");
    assert!(next.contains("-Pnes"), "{next}");
    let next = launched("WAIT,RIGHT,RIGHT,RIGHT,RIGHT,RIGHT,A,WAIT,A");
    assert!(next.contains("-Pnes"), "{next}");
    let next = launched("WAIT,RIGHT,RIGHT,LEFT,A,WAIT,A");
    assert!(next.contains("-Pamiga"), "{next}");
    // nes's games: ▶ steps one, and stops at the third.
    let next = launched("WAIT,RIGHT,RIGHT,A,WAIT,RIGHT,A");
    assert!(next.contains("Game2.rom"), "{next}");
    let next = launched("WAIT,RIGHT,RIGHT,A,WAIT,RIGHT,RIGHT,RIGHT,RIGHT,A");
    assert!(next.contains("Game3.rom"), "{next}");
}

#[path = "../../archr-ui/tests/common/mod.rs"]
mod common;

#[test]
fn the_carousel_says_where_it_is_and_who_is_beside() {
    use archr_index::{cache::SystemEntry, Game};
    use archr_launcher::state::{App, Screen};
    use archr_mini::{
        grid::Grid,
        model::{self, Focus, Look},
        palette::VERDE,
    };
    use archr_ui::{i18n::I18n, shell::Shell};
    let mut data = common::FakeData::default();
    for (name, full, count) in [
        ("gb", "Game Boy", 2),
        ("gbc", "Game Boy Color", 3),
        ("gba", "Game Boy Advance", 1),
    ] {
        data.systems.push(SystemEntry {
            name: name.into(),
            fullname: full.into(),
            game_count: count,
            dir_mtime: 0,
            source_fingerprint: 0,
        });
        data.games.insert(
            name.into(),
            (0..count)
                .map(|i| Game {
                    path: format!("g{i}.gb").into(),
                    name: format!("Jogo {i}"),
                    image: None,
                    video: None,
                    favorite: i == 1,
                    year: None,
                    players: None,
                    last_played: None,
                    details: Default::default(),
                })
                .collect(),
        );
    }
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
    let shell = Shell {
        catalog: I18n::load(&locales, Some("pt_BR"), None),
        ..Shell::default()
    };
    let look = Look {
        palette: VERDE,
        shelf: false,
        games_carousel: true,
        systems_carousel: true,
    };
    let said = |app: &App| {
        let mut g = Grid::new(640, 480, false);
        g.said = Some(Vec::new());
        model::draw(&mut g, &look, app, &data, &shell, None, Focus::default(), 0);
        g.said.take().unwrap()
    };
    let mut app = App::new(10);
    let names: Vec<String> = app.rows(&data);
    let at = names.iter().position(|n| n == "gbc").unwrap();
    app.cursor = at;
    let text = said(&app);
    let total = names.len().to_string();
    let place = format!("{} de {total}", at + 1);
    for want in ["Game Boy Color", "Game Boy", &place, "Mudar"] {
        assert!(text.iter().any(|s| s == want), "{want}: {text:?}");
    }
    // The neighbour beside may be cut to its room.
    assert!(
        text.iter().any(|s| s.starts_with("Game Boy Adv")),
        "{text:?}"
    );
    // A game list: the second of three, a favorite, its neighbours.
    app.screen = Screen::games("gbc");
    app.cursor = 1;
    let text = said(&app);
    for want in ["Jogo 1 ★", "Jogo 0", "Jogo 2", "2 de 3"] {
        assert!(text.iter().any(|s| s == want), "{want}: {text:?}");
    }
    // The last one has nothing after it.
    app.cursor = 2;
    let text = said(&app);
    assert!(!text.iter().any(|s| s == "▶"), "{text:?}");
}
