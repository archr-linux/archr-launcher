//! No screen anyone can reach says "this screen comes in a later version"
//! (mini.pending): every main screen, with every button pressed once and
//! then once more, and every Settings page with every button, is drawn
//! and what it says is read.
#[path = "../../archr-ui/tests/common/mod.rs"]
mod common;
use common::FakeData;

use archr_index::{cache::SystemEntry, Game};
use archr_launcher::state::{App, Button, Screen};
use archr_mini::{
    grid::Grid,
    model::{self, Focus, Look},
    palette::VERDE,
};
use archr_ui::{
    i18n::I18n,
    resume::{Boot, Recent},
    saves::{Kind, Progress, Save, Shot},
    settings::{Page, Settings},
    shell::Shell,
};
use std::path::{Path, PathBuf};

const BUTTONS: [Button; 12] = [
    Button::A,
    Button::B,
    Button::X,
    Button::Y,
    Button::L,
    Button::R,
    Button::Up,
    Button::Down,
    Button::Left,
    Button::Right,
    Button::Start,
    Button::Select,
];

fn games(count: usize) -> Vec<Game> {
    (0..count)
        .map(|i| Game {
            path: format!("game-{i}.zip").into(),
            name: format!("Game {i}"),
            image: None,
            video: None,
            favorite: false,
            year: None,
            players: None,
            last_played: None,
            details: Default::default(),
        })
        .collect()
}

fn data() -> FakeData {
    let mut data = FakeData::default();
    for (name, count) in [("nes", 30), ("tools", 3)] {
        data.systems.push(SystemEntry {
            name: name.into(),
            fullname: name.to_uppercase(),
            game_count: count,
            dir_mtime: 0,
            source_fingerprint: 0,
        });
        data.games.insert(name.into(), games(count as usize));
    }
    data.games.insert("@recent".into(), games(2));
    data.origins
        .insert(("@recent".into(), 0), ("nes".into(), 1));
    data.origins
        .insert(("@recent".into(), 1), ("nes".into(), 2));
    data.cores
        .insert("nes".into(), vec![("retroarch".into(), "fceumm".into())]);
    data
}

fn recent(n: usize) -> Recent {
    Recent {
        system: "nes".into(),
        game: n,
        name: format!("Game {n}"),
        picture: None,
        left: Some(1_766_000_000),
        entry: Some("--entryslot=auto".into()),
    }
}

fn progress() -> Progress {
    let save = |slot| Save {
        path: PathBuf::from(format!("/s/{slot:?}.state")),
        picture: None,
        slot,
        saved: 1_766_000_000,
        bytes: 34_000,
        kind: Kind::RetroArch,
        emulator: "RetroArch".into(),
        playable: true,
        backup: Vec::new(),
    };
    Progress {
        game: Some(("nes".into(), 1)),
        saves: vec![save(None), save(Some(1)), save(Some(2))],
        shots: (0..3)
            .map(|n| Shot {
                path: PathBuf::from(format!("/s/{n}.png")),
                taken: 1_766_000_000 - n * 3600,
                bytes: 120_000,
                size: Some((640, 480)),
                details: n == 0,
            })
            .collect(),
        blocked: None,
    }
}

/// The screens a user reaches, each from a fresh state.
fn seeds() -> Vec<(&'static str, Box<dyn Fn(&mut App, &FakeData)>)> {
    let game = || ("nes".to_owned(), 1usize);
    vec![
        ("systems", Box::new(|_, _| {})),
        ("games", Box::new(|a, _| a.screen = Screen::games("nes"))),
        (
            "menu",
            Box::new(move |a, d| {
                a.screen = Screen::games("nes");
                a.cursor = 1;
                a.handle(Button::Y, d);
            }),
        ),
        (
            "details",
            Box::new(move |a, _| {
                let (system, game) = game();
                a.screen = Screen::Details { system, game }
            }),
        ),
        (
            "search",
            Box::new(|a, d| {
                a.screen = Screen::games("nes");
                a.handle(Button::Y, d);
                a.screen = Screen::Search {
                    system: "nes".into(),
                };
            }),
        ),
        (
            "start",
            Box::new(|a, d| {
                a.handle(Button::Start, d);
            }),
        ),
        (
            "start-from-games",
            Box::new(|a, d| {
                a.screen = Screen::games("nes");
                a.handle(Button::Start, d);
            }),
        ),
        (
            "saves",
            Box::new(move |a, _| {
                let (system, game) = game();
                a.progress = progress();
                a.screen = Screen::Saves { system, game };
            }),
        ),
        (
            "shots",
            Box::new(move |a, _| {
                let (system, game) = game();
                a.progress = progress();
                a.screen = Screen::Shots { system, game };
            }),
        ),
        (
            "shot",
            Box::new(move |a, _| {
                let (system, game) = game();
                a.progress = progress();
                a.screen = Screen::Shot { system, game };
            }),
        ),
        (
            "achievements",
            Box::new(move |a, _| {
                let (system, game) = game();
                a.sheet.fetch = archr_ui::cheevos::Fetch::Fresh;
                a.sheet.items = (0..4)
                    .map(|n| archr_ui::cheevos::Item {
                        title: format!("Feat {n}"),
                        description: "Do it".into(),
                        points: 5,
                        unlocked: n % 2 == 0,
                        badge: None,
                    })
                    .collect();
                a.screen = Screen::Achievements { system, game };
            }),
        ),
        (
            "achievements-loading",
            Box::new(move |a, _| {
                let (system, game) = game();
                a.screen = Screen::Achievements { system, game };
            }),
        ),
        (
            "switcher",
            Box::new(|a, _| {
                a.switcher = vec![recent(1), recent(2)];
                a.switcher_left = Some(recent(1));
                a.screen = Screen::Switcher;
            }),
        ),
        (
            "switcher-empty",
            Box::new(|a, _| a.screen = Screen::Switcher),
        ),
        (
            "resume",
            Box::new(|a, _| {
                a.boot = Some(Boot {
                    game: recent(1),
                    ready: true,
                    power_off: true,
                    progress: 0.4,
                });
                a.screen = Screen::Resume;
            }),
        ),
    ]
}

fn catalog() -> I18n {
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
    I18n::load(&locales, Some("pt_BR"), None)
}

/// Draws and returns what the screen says, joined.
fn said(
    g: &mut Grid,
    app: &App,
    data: &FakeData,
    shell: &Shell,
    settings: Option<&Settings>,
) -> String {
    let look = Look {
        palette: VERDE,
        shelf: false,
        games_carousel: false,
        systems_carousel: false,
    };
    g.said = Some(Vec::new());
    model::draw(
        g,
        &look,
        app,
        data,
        shell,
        settings,
        Focus::default(),
        1_766_100_000,
    );
    g.said.take().unwrap_or_default().join(" ")
}

/// The first words of the pending sentence, as wrapped lines start.
fn pending_marker(catalog: &I18n) -> String {
    let text = catalog.text("mini.pending");
    text.split(' ').take(3).collect::<Vec<_>>().join(" ")
}

#[test]
fn no_main_screen_is_pending_under_any_two_buttons() {
    let data = data();
    let shell = Shell {
        catalog: catalog(),
        ..Shell::default()
    };
    let marker = pending_marker(&shell.catalog);
    let mut g = Grid::new(640, 480, false);
    let mut checked = 0;
    for (name, seed) in seeds() {
        let fresh = || {
            let mut app = App::new(10);
            app.classic = true;
            app.radios.wifi = true;
            app.radios.bluetooth = true;
            seed(&mut app, &data);
            app
        };
        let app = fresh();
        let text = said(&mut g, &app, &data, &shell, None);
        assert!(!text.contains(&marker), "{name}: {text}");
        for first in BUTTONS {
            for second in BUTTONS {
                let mut app = fresh();
                app.handle(first, &data);
                let text = said(&mut g, &app, &data, &shell, None);
                assert!(
                    !text.contains(&marker),
                    "{name} {first:?} ({:?}): {text}",
                    app.screen
                );
                app.handle(second, &data);
                let text = said(&mut g, &app, &data, &shell, None);
                assert!(
                    !text.contains(&marker),
                    "{name} {first:?} {second:?} ({:?}): {text}",
                    app.screen
                );
                assert!(
                    !matches!(app.screen, Screen::Shot { .. }) || name == "shot",
                    "{name} {first:?} {second:?}: a screenshot opened full screen"
                );
                checked += 2;
            }
        }
    }
    assert!(checked > 4000, "{checked}");
}

#[test]
fn the_start_menu_lists_go_to_shortcuts_and_console() {
    let data = data();
    let shell = Shell {
        catalog: catalog(),
        ..Shell::default()
    };
    let mut app = App::new(10);
    app.classic = true;
    app.radios.wifi = true;
    app.handle(Button::Start, &data);
    let mut g = Grid::new(640, 480, false);
    let text = said(&mut g, &app, &data, &shell, None);
    for want in [
        "Ir para",
        "Jogos",
        "Recentes",
        "Ferramentas",
        "Atalhos",
        "Configurações",
        "Wi-Fi",
        "Console",
        "Desligar",
    ] {
        assert!(
            text.to_lowercase().contains(&want.to_lowercase()),
            "{want}: {text}"
        );
    }
    // Down to Tools, A: its list.
    app.handle(Button::Down, &data);
    app.handle(Button::Down, &data);
    app.handle(Button::A, &data);
    assert_eq!(app.screen, Screen::games("tools"));
}

/// Every page but the keyboard (it opens only over a row it types into).
fn pages() -> Vec<Page> {
    use Page::*;
    vec![
        Root,
        Sound,
        System,
        Region,
        Info,
        InfoDetail(0),
        Network,
        Wifi,
        Bluetooth,
        Games,
        Netplay,
        Scraper,
        ScraperMedia,
        Storage,
        Mangohud,
        MangohudItems,
        Achievements,
        Controls,
        LauncherControls,
        Hotkeys,
        Store,
        StoreTheme,
        Updates,
        UpdatePackages,
        Modules,
        ModuleInfo,
        Module(0, 0),
        ModuleStore,
        ModuleOffer,
        RaImport,
        RaImportList,
        Roms,
        RomsList,
        UsbAdapters,
        Diagnostics,
        Bios,
        Resume,
        Power,
        IdleScreen,
        InGame,
        Performance,
        Image,
        Rumble,
        StickLeds,
        SaveSync,
        SaveSyncTarget,
        SaveSyncConflict,
        Shortcuts,
        Toasts,
        ThemeOptions,
        ErrorReports,
        ReportText,
        PadTest,
        PadCalibrate,
        DateTime,
        Launcher,
        LauncherLog,
        Compat,
        RemoteSupport,
        Classic,
    ]
}

#[test]
fn no_settings_page_is_pending_under_any_button() {
    let data = data();
    let shell = Shell {
        catalog: catalog(),
        ..Shell::default()
    };
    let marker = pending_marker(&shell.catalog);
    let app = App::new(10);
    let mut g = Grid::new(640, 480, false);
    for page in pages() {
        for button in std::iter::once(None).chain(BUTTONS.map(Some)) {
            let mut state = Settings::default();
            state.minimal = true;
            state.open(page);
            if let Some(button) = button {
                state.handle(button);
            }
            let text = said(&mut g, &app, &data, &shell, Some(&state));
            assert!(
                !text.contains(&marker),
                "{page:?} {button:?} ({:?}): {text}",
                state.page()
            );
        }
    }
}

/// With ARCHR_MINI_CAPTURES=<folder>: each screen these tests reach, as a
/// PNG at 640×480, for comparing with the mock-ups (report).
#[test]
fn captures_for_the_report() {
    let Some(dir) = std::env::var_os("ARCHR_MINI_CAPTURES").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let data = data();
    let mut shell = Shell {
        catalog: catalog(),
        ..Shell::default()
    };
    shell.status = None;
    let look = Look {
        palette: VERDE,
        shelf: false,
        games_carousel: false,
        systems_carousel: false,
    };
    let shot = |name: &str, app: &App, settings: Option<&Settings>| {
        let mut g = Grid::new(640, 480, false);
        model::draw(
            &mut g,
            &look,
            app,
            &data,
            &shell,
            settings,
            Focus::default(),
            1_766_100_000,
        );
        archr_mini::out::write_png(
            &dir.join(format!("{name}.png")),
            &g,
            &look.palette,
            (640, 480),
        )
        .unwrap();
    };
    for (name, seed) in seeds() {
        let mut app = App::new(10);
        app.classic = true;
        app.radios.wifi = true;
        app.radios.bluetooth = true;
        seed(&mut app, &data);
        if name == "start" {
            for _ in 0..6 {
                app.handle(Button::Down, &data);
            }
        }
        shot(name, &app, None);
        // The questions over them.
        match name {
            "saves" => {
                app.handle(Button::X, &data);
                shot("saves-delete", &app, None);
            }
            "shots" => {
                app.handle(Button::X, &data);
                shot("shots-delete", &app, None);
            }
            "menu" => {
                app.removal = Some(archr_launcher::state::Removal {
                    system: "nes".into(),
                    rom: "game-1.zip".into(),
                    name: "Game 1".into(),
                    port: false,
                    shown: vec!["nes/game-1.zip".into()],
                    media: 2,
                    paths: Vec::new(),
                    on_action: false,
                });
                shot("menu-remove", &app, None);
            }
            _ => {}
        }
    }
    let mut state = Settings::default();
    state.minimal = true;
    state.open(Page::ModuleOffer);
    shot("settings-module-offer-empty", &App::new(10), Some(&state));
    // Battery and power › Reset battery gauge (m22, m22b, m22c).
    use archr_ui::settings::{battery::Dialog, Id};
    for (name, dialog) in [
        (
            "m22-zerar-bateria",
            Some(Dialog::Confirm { on_reset: false }),
        ),
        (
            "m22-zerar-bateria-foco",
            Some(Dialog::Confirm { on_reset: true }),
        ),
        ("m22b-desconectar", Some(Dialog::Unplug)),
        ("m22c-desligando", Some(Dialog::PoweringOff)),
    ] {
        let mut state = Settings::default();
        state.minimal = true;
        state.loading = false;
        state.open(Page::Power);
        state.battery.available = Some(true);
        state.cursor = state.row_of(Id::BatteryReset);
        state.battery.dialog = dialog;
        shot(name, &App::new(10), Some(&state));
    }
}
