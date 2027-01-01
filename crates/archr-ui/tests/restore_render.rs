//! The game menu's "Restore this game's settings", its question and its
//! toasts, in Grafite and Ellegance at 640x480, in every language: every
//! frame draws and the question changes the screen under it. With
//! ARCHR_RESTORE_CAPTURE_DIR set the frames are saved there as PNGs.
mod common;
use archr_index::{cache::SystemEntry, Game};
use archr_ui::{
    i18n::I18n,
    layout::LISTA,
    render::Ui,
    state::{App, Button, QuickItem, Restore, Screen},
    toast::{Category, Kind, Toast},
    Theme,
};
use common::FakeData;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOCALES: [&str; 6] = ["pt_BR", "en", "es", "de", "ru", "zh_CN"];

fn library() -> FakeData {
    let mut data = FakeData::default();
    let games = [
        "Metal Slug",
        "The King of Fighters '98",
        "Samurai Shodown II",
    ];
    data.systems.push(SystemEntry {
        name: "neogeo".into(),
        fullname: "Neo Geo".into(),
        game_count: games.len() as u32,
        dir_mtime: 0,
        source_fingerprint: 0,
    });
    let games = games
        .iter()
        .map(|name| Game {
            path: format!("/roms/neogeo/{name}.zip").into(),
            name: (*name).into(),
            image: None,
            video: None,
            favorite: false,
            last_played: None,
            year: Some(1998),
            players: None,
            details: Default::default(),
        })
        .collect();
    data.games.insert("neogeo".into(), games);
    data
}

fn theme(dir: &str) -> Theme {
    let themes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let default = Theme::load(&themes.join("default"));
    let mut theme = Theme::load_over(&themes.join(dir), &default);
    theme.active_view = LISTA.into();
    theme
}

#[test]
fn the_restore_row_its_question_and_toasts_draw_in_every_language() {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let out = std::env::var_os("ARCHR_RESTORE_CAPTURE_DIR").map(PathBuf::from);
    if let Some(out) = &out {
        std::fs::create_dir_all(out).unwrap();
    }
    let data = library();
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
    let (w, h) = (640, 480);
    for (label, dir) in [("grafite", "default"), ("ellegance", "ellegance")] {
        let theme = theme(dir).fitted(w, h);
        let view = theme.view(&theme.active_view);
        let (ttf, creator);
        let mut ui = Ui::new(w, h, true).unwrap();
        ttf = sdl2::ttf::init().unwrap();
        creator = ui.canvas.texture_creator();
        ui.default_theme_dir =
            Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default"));
        ui.set_motion(archr_ui::motion::Motion::Off);
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        ui.set_status(archr_ui::status::Status::frozen("14:32"));
        for language in LOCALES {
            ui.shell.catalog = I18n::load(&locales, Some(language), None);
            let mut shot = |ui: &mut Ui, name: &str, app: &App| -> Vec<u8> {
                for _ in 0..3 {
                    ui.tick();
                    ui.snap_animations();
                    ui.draw_with_settings(app, &data, &theme, Default::default(), None)
                        .unwrap();
                }
                let pixels = ui
                    .canvas
                    .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                    .unwrap();
                let first = &pixels[..4];
                assert!(
                    pixels.chunks_exact(4).filter(|p| p != &first).count() > 1000,
                    "{label} {name} {language} empty"
                );
                if let Some(out) = out.as_ref().filter(|_| !name.starts_with('_')) {
                    let file = out.join(format!("{label}-{name}-{language}-{w}x{h}.png"));
                    image::save_buffer(file, &pixels, w, h, image::ColorType::Rgba8).unwrap();
                }
                pixels
            };
            let mut app = App::new(10);
            app.set_view(&view);
            app.screen = Screen::games("neogeo");
            app.cursor = 1;
            // The game's refresh rate, as the approved mockup has it.
            app.refresh = archr_ui::settings::refresh::Rates::parse(
                "58.5 preferred current\n60.099\n59.728\n",
            );
            app.handle(Button::Y, &data);
            let items = app.quick_menu_items(&data);
            app.cursor = items
                .iter()
                .position(|i| *i == QuickItem::RefreshRate)
                .expect("the refresh rate's row");
            shot(&mut ui, "refresh-system", &app);
            app.handle(Button::L, &data);
            shot(&mut ui, "refresh-game", &app);
            app.cursor = items
                .iter()
                .position(|i| *i == QuickItem::Restore)
                .expect("the row is in the game menu");
            shot(&mut ui, "menu", &app);
            assert_eq!(
                app.handle(Button::A, &data),
                archr_ui::state::Outcome::AskRestore {
                    system: "neogeo".into(),
                    game: 1
                }
            );
            let under = shot(&mut ui, "_lista", &app);
            let game = &data.games["neogeo"][1];
            app.restore = Some(Restore {
                system: "neogeo".into(),
                rom: game.path.clone(),
                name: game.name.clone(),
                shown: vec![
                    "FinalBurn Neo/The King of Fighters '98.opt".into(),
                    "FinalBurn Neo/The King of Fighters '98.rmp".into(),
                ],
                // The folder's core options (the Neo Geo BIOS), named.
                folder: vec!["FinalBurn Neo/neogeo.opt".into()],
                keys: 2,
                on_action: true,
            });
            let asked = shot(&mut ui, "pergunta", &app);
            assert_ne!(under, asked, "{label} {language}: the question shows");
            app.restore = None;
            let name = [("name", game.name.as_str())];
            for (file, toast) in [
                (
                    "aviso-feito",
                    Toast::new(
                        Kind::Done,
                        Category::Storage,
                        ui.shell.catalog.format("toast.restored", &name),
                    ),
                ),
                (
                    "aviso-nada",
                    Toast::new(
                        Kind::Info,
                        Category::Storage,
                        ui.shell.catalog.text("toast.restore_none"),
                    )
                    .detail(ui.shell.catalog.format("toast.restore_none_detail", &name)),
                ),
            ] {
                ui.shell.toasts = Default::default();
                ui.shell.toasts.prefs.show = [true; 4];
                ui.shell
                    .toasts
                    .push(toast, Instant::now() - Duration::from_millis(900));
                shot(&mut ui, file, &app);
            }
            ui.shell.toasts = Default::default();
        }
    }
}
