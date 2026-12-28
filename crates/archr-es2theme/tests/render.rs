//! Converted themes drawn by the launcher, as the free screens' captures
//! are (crates/archr-ui/tests/scene_render.rs): the systems, games and
//! details screens of every view at 640x480, 720x720 and 1024x768.
//!
//! The themes come from outside the repository (their art is theirs):
//! `ARCHR_ES2THEME_RENDER` lists converted theme folders, separated by
//! `:`, and `ARCHR_ES2THEME_SHOTS` is where the PNGs go. Without them the
//! test draws a small theme converted from the XML written here.
//! `ARCHR_ES2THEME_CHOICES=<opção>=<escolha>,...` draws them with those
//! choices of their options; `ARCHR_ES2THEME_SIZES=640x480,...` limits the
//! sizes; `ARCHR_ES2THEME_VIEW=<id>` (or `default`)
//! draws one view.
use archr_index::{cache::SystemEntry, Game};
use archr_ui::{
    render::Ui,
    state::{App, Button, DataSource, Screen},
    Theme,
};
use std::path::{Path, PathBuf};

const SIZES: [(u32, u32); 3] = [(640, 480), (720, 720), (1024, 768)];

struct Data {
    /// The theme lists the collections last.
    last: bool,
    systems: Vec<SystemEntry>,
    games: Vec<(String, Vec<Game>)>,
    order: Vec<String>,
    apps: Vec<archr_ui::apps::Row>,
}
impl DataSource for Data {
    fn systems(&self) -> &[SystemEntry] {
        &self.systems
    }
    fn apps(&self) -> &[archr_ui::apps::Row] {
        &self.apps
    }
    fn collections_last(&self) -> bool {
        self.last
    }
    fn games(&self, system: &str) -> &[Game] {
        self.games
            .iter()
            .find(|(s, _)| s == system)
            .map_or(&[], |(_, g)| g.as_slice())
    }
    fn origin(&self, system: &str, game: usize) -> Option<(String, usize)> {
        self.games(system).get(game).map(|_| (system.into(), game))
    }
    fn system_order(&self) -> &[String] {
        &self.order
    }
    fn cores(&self, _: &str) -> Vec<(String, String)> {
        Vec::new()
    }
    fn current_core(&self, _: &str, _: usize) -> Option<(String, String)> {
        None
    }
}

/// A game's screenshot at its console's own resolution: a tiled sky,
/// a HUD bar on top, blocks and a floor, a one-pixel frame (a crop or a
/// stretch shows at once).
fn shot(path: &Path, (w, h): (u32, u32), hue: [u8; 3]) {
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let mut c = hue.map(|v| (f32::from(v) * (0.55 + 0.45 * (1. - fy))) as u8);
        if (x / 16 + y / 16) % 2 == 0 && fy < 0.7 {
            c = c.map(|v| v.saturating_add(18));
        }
        if fy < 0.09 {
            c = [20, 20, 30];
            if (x / 6) % 3 == 0 && fy > 0.03 && fy < 0.06 && fx < 0.4 {
                c = [240, 240, 240];
            }
        }
        if fy > 0.82 {
            c = if (x / 8) % 2 == 0 {
                [150, 90, 40]
            } else {
                [120, 70, 30]
            };
        }
        let (dx, dy) = (fx - 0.45, fy - 0.62);
        if dx.abs() < 0.04 && dy.abs() < 0.12 {
            c = [230, 60, 50];
        }
        if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
            c = [255, 255, 255];
        }
        image::Rgba([c[0], c[1], c[2], 255])
    });
    img.save(path).unwrap();
}
/// A box cover in its region's shape: a frame, a title band and a hero.
fn cover(path: &Path, (w, h): (u32, u32), hue: [u8; 3]) {
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let mut c = hue.map(|v| (f32::from(v) * (0.5 + 0.5 * fy)) as u8);
        if fy < 0.16 {
            c = [235, 235, 235];
            if fy > 0.05 && fy < 0.11 && fx > 0.1 && fx < 0.9 && (x / 7) % 4 != 3 {
                c = [30, 30, 40];
            }
        }
        let (dx, dy) = (fx - 0.5, (fy - 0.58) * h as f32 / w as f32);
        if dx * dx + dy * dy < 0.06 {
            c = [250, 200, 80];
        }
        if x < 3 || y < 3 || x + 3 >= w || y + 3 >= h {
            c = [10, 10, 10];
        }
        image::Rgba([c[0], c[1], c[2], 255])
    });
    img.save(path).unwrap();
}
/// A game's wheel logo: letters in a capsule on transparency.
fn logo(path: &Path, (w, h): (u32, u32), hue: [u8; 3]) {
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let inside = (fy - 0.5).abs() < 0.42 && (fx - 0.5).abs() < 0.48;
        if !inside {
            return image::Rgba([0, 0, 0, 0]);
        }
        let letter = (fy - 0.5).abs() < 0.22 && (x / 18) % 3 != 2 && fx > 0.1 && fx < 0.9;
        let c = if letter { [255, 255, 255] } else { hue };
        image::Rgba([c[0], c[1], c[2], 255])
    });
    img.save(path).unwrap();
}

/// The Game Boy Color's games, one picture shape each (cover, screenshot):
/// square, the 315x250 art scraped on the consoles, wide (16:9) and tall
/// (2:3), so that a theme's fit and alignment meet every shape.
fn shapes(system: &str, k: usize) -> Option<((u32, u32), (u32, u32))> {
    (system == "gbc")
        .then(|| match k {
            1 => Some(((315, 250), (320, 240))),
            2 => Some(((480, 270), (480, 270))),
            3 => Some(((280, 420), (270, 480))),
            _ => None,
        })
        .flatten()
}

fn library(pictures: &Path) -> Data {
    // Id, name, cover and screenshot sizes, games (the long titles too).
    type System<'a> = (&'a str, &'a str, (u32, u32), (u32, u32), &'a [&'a str]);
    // The rows of the RG43V (.16) the round of 2026-11-28 looked at: its
    // collections and apps (below), the Mega Drive the screens are taken
    // on, systems the themes have and rows of Arch R's own.
    let lists: [System; 11] = [
        (
            "megadrive",
            "Mega Drive",
            (300, 420),
            (320, 224),
            &[
                "Shinobi III: Return of the Ninja Master",
                "Comix Zone",
                "Aladdin",
                "Altered Beast",
                "Castlevania: Bloodlines",
                "Contra: Hard Corps",
                "Dynamite Headdy",
                "Earthworm Jim",
                "Ecco the Dolphin",
                "Golden Axe",
                "Gunstar Heroes",
                "Kid Chameleon",
                "Landstalker",
                "Mega Turrican",
                "Phantasy Star IV: The End of the Millennium",
                "Ristar",
                "Rocket Knight Adventures",
                "Sonic The Hedgehog",
                "Sonic The Hedgehog 2",
                "Streets of Rage 2",
                "Strider",
                "Thunder Force IV",
                "ToeJam & Earl",
                "Vectorman",
            ],
        ),
        ("gb", "Game Boy", (300, 300), (160, 144), &["Tetris"]),
        // Pictures of every shape (see `shapes`): square, the consoles'
        // scraped art (315x250), wide and tall.
        (
            "gbc",
            "Game Boy Color",
            (300, 300),
            (160, 144),
            &[
                "Wario Land 3",
                "Tales of Monsterland DX",
                "Shantae",
                "Pokemon Pinball",
            ],
        ),
        (
            "psp",
            "PlayStation Portable",
            (300, 420),
            (480, 272),
            // A real PSP title too long for a wheel's two lines.
            &["God of War - Chains of Olympus", "Lumines"],
        ),
        (
            "scummvm",
            "ScummVM",
            (300, 420),
            (320, 200),
            &["Beneath a Steel Sky"],
        ),
        ("ports", "Ports", (300, 300), (320, 240), &["Cave Story"]),
        ("music", "Music Player", (300, 300), (320, 240), &["Song"]),
        ("tools", "Tools", (300, 300), (320, 240), &["Wi-Fi"]),
        (
            "@moonlight",
            "Moonlight",
            (300, 300),
            (320, 240),
            &["Desktop"],
        ),
        (
            "@modules",
            "Modules",
            (300, 300),
            (320, 240),
            &["Desempenho"],
        ),
        (
            "pico-8",
            "PICO-8",
            (300, 300),
            (128, 128),
            &["Celeste Classic"],
        ),
    ];
    let mut data = Data {
        last: false,
        systems: Vec::new(),
        games: Vec::new(),
        order: Vec::new(),
        apps: ["itchio", "desempenho"]
            .iter()
            .map(|id| archr_ui::apps::Row {
                key: archr_ui::apps::row(id),
                name: if *id == "itchio" {
                    "itch.io"
                } else {
                    "Desempenho"
                }
                .into(),
                ..Default::default()
            })
            .collect(),
    };
    for (n, (name, full, box_size, screen, games)) in lists.iter().enumerate() {
        data.systems.push(SystemEntry {
            name: (*name).into(),
            fullname: (*full).into(),
            game_count: games.len() as u32,
            dir_mtime: 0,
            source_fingerprint: 0,
        });
        let list = games
            .iter()
            .enumerate()
            .map(|(k, g)| {
                let shade = |base: usize, step: usize, i: usize| ((base + step * i) % 256) as u8;
                let hue = [shade(60, 47, k), shade(90, 31, n), shade(160, 23, k + n)];
                let (box_size, screen) = shapes(name, k).unwrap_or((*box_size, *screen));
                let screenshot = pictures.join(format!("{name}-{k}.png"));
                shot(&screenshot, screen, hue);
                let boxart = pictures.join(format!("{name}-{k}-capa.png"));
                cover(&boxart, box_size, [hue[2], hue[0], hue[1]]);
                // A console's real art in place of the drawn one, when
                // `ARCHR_ES2THEME_REALART` has a picture named after the game.
                if let Some(real) = std::env::var_os("ARCHR_ES2THEME_REALART")
                    .map(|d| PathBuf::from(d).join(format!("{g}.png")))
                    .filter(|p| p.is_file())
                {
                    std::fs::copy(&real, &boxart).unwrap();
                }
                // Two games in three have a wheel logo; the long PSP title
                // has none, as on the consoles (its wheel shows the name).
                let wheel = (k % 3 != 2 && !g.starts_with("God of War")).then(|| {
                    let p = pictures.join(format!("{name}-{k}-logo.png"));
                    logo(&p, (400, 150), [hue[1], 40, hue[0]]);
                    p
                });
                Game {
                    path: format!("{g}.rom").into(),
                    name: (*g).into(),
                    image: Some(boxart),
                    video: None,
                    favorite: *g == "Castlevania: Bloodlines",
                    last_played: Some(1_794_916_800 - 2 * 86_400),
                    year: Some(1989 + (k % 8) as u16),
                    players: Some(if k % 2 == 0 { "1-2" } else { "1" }.into()),
                    details: archr_index::Details {
                        description: {
                            let mut d = format!(
                                "{g} é um clássico de {full}: fases rápidas, chefes enormes e um segredo em cada canto. A história continua de onde o primeiro parou, com músicas marcantes e um modo para dois jogadores."
                            );
                            // The game the details are taken on: a long
                            // text, longer than any box holds.
                            if k == 0 && n == 0 {
                                d.push_str(" Cada uma das sete fases tem um caminho escondido, e quem acha todos ganha o final verdadeiro. A trilha sonora foi composta por um time pequeno que usou o chip de som até o limite, e até hoje é tocada em concertos. O modo difícil muda os inimigos de lugar e tira as vidas extras, então vale treinar no normal antes. Os controles respondem na hora, o que torna os chefes justos mesmo quando enchem a tela de golpes.");
                            }
                            d
                        },
                        genre: "Plataforma".into(),
                        developer: "Sega Technical Institute".into(),
                        publisher: "Sega".into(),
                        rating: Some(70 + 5 * (k % 5) as u8),
                        screenshot: Some(screenshot),
                        logo: wheel,
                        released: format!("{}0101", 1989 + (k % 8)),
                        // The recently played (the Mega Drive's first
                        // three) were played once.
                        playcount: u32::from(n == 0 && k < 3),
                        playtime: 0,
                    },
                }
            })
            .collect();
        data.games.push(((*name).into(), list));
    }
    // A game with no metadata at all (as a ScummVM game found by a scan on
    // the consoles): no picture, text, rating, date or players.
    if let Some((_, games)) = data.games.iter_mut().find(|(s, _)| s == "scummvm") {
        games.push(Game {
            path: "Flight of the Amazon Queen.rom".into(),
            name: "Flight of the Amazon Queen".into(),
            image: None,
            video: None,
            favorite: false,
            last_played: None,
            year: None,
            players: None,
            details: archr_index::Details::default(),
        });
    }
    if let Some(sys) = data.systems.iter_mut().find(|s| s.name == "scummvm") {
        sys.game_count = data
            .games
            .iter()
            .find(|(s, _)| s == "scummvm")
            .map_or(0, |(_, g)| g.len() as u32);
    }
    // Tools as on the R36S (.14): its real entries and SVG pictures, from
    // `ARCHR_ES2THEME_TOOLS` (a folder with `gamelist.xml` and `images/`).
    if let Some(dir) = std::env::var_os("ARCHR_ES2THEME_TOOLS").map(PathBuf::from) {
        let xml = std::fs::read_to_string(dir.join("gamelist.xml")).unwrap_or_default();
        let tag = |g: &str, t: &str| {
            let open = format!("<{t}>");
            let a = g.find(&open)? + open.len();
            let b = a + g[a..].find(&format!("</{t}>"))?;
            Some(g[a..b].to_owned())
        };
        let tools: Vec<Game> = xml
            .split("<game>")
            .skip(1)
            .filter_map(|g| {
                let path = tag(g, "path")?;
                Some(Game {
                    path: path.trim_start_matches("./").into(),
                    name: tag(g, "name")?,
                    image: tag(g, "image").map(|i| dir.join(i.trim_start_matches("./"))),
                    video: None,
                    favorite: false,
                    last_played: None,
                    year: Some(2022),
                    players: Some("1".into()),
                    details: archr_index::Details {
                        description: tag(g, "desc").unwrap_or_default(),
                        genre: "Tool".into(),
                        developer: tag(g, "developer").unwrap_or_default(),
                        publisher: "ArchR".into(),
                        rating: Some(100),
                        screenshot: None,
                        logo: None,
                        released: "20220101".into(),
                        playcount: 0,
                        playtime: 0,
                    },
                })
            })
            .collect();
        if let Some((_, games)) = data.games.iter_mut().find(|(s, _)| s == "tools") {
            *games = tools;
        }
        let count = data.games("tools").len() as u32;
        if let Some(sys) = data.systems.iter_mut().find(|s| s.name == "tools") {
            sys.game_count = count;
        }
    }
    // The collections: favorites and the recently played.
    let some: Vec<Game> = data.games[0].1.iter().take(3).cloned().collect();
    data.games.push(("@favorites".into(), some.clone()));
    data.games.push(("@recent".into(), some));
    // Games the scraper found nothing for: no cover, screenshot or logo
    // (PICO-8's only game, one of the Mega Drive's).
    for (system, at) in [("megadrive", 1), ("pico-8", 0)] {
        if let Some((_, games)) = data.games.iter_mut().find(|(s, _)| s == system) {
            let bare = &mut games[at];
            bare.image = None;
            bare.details.screenshot = None;
            bare.details.logo = None;
        }
    }
    data
}

/// `ARCHR_ALLOC_TRACE=1`: once a screen has settled, ten more frames are
/// drawn with every allocation's first launcher function counted, and the
/// counts printed (what the frame loop allocates, and where).
mod trace {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        cell::Cell,
        collections::HashMap,
        sync::{
            atomic::{AtomicBool, Ordering::Relaxed},
            Mutex,
        },
    };
    pub static ON: AtomicBool = AtomicBool::new(false);
    pub static SEEN: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
    thread_local! {
        static INSIDE: Cell<bool> = const { Cell::new(false) };
    }
    pub struct Tracing;
    // SAFETY: the system allocator, with a count on the side.
    unsafe impl GlobalAlloc for Tracing {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            note();
            // SAFETY: passed through.
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: passed through.
            unsafe { System.dealloc(ptr, layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            note();
            // SAFETY: passed through.
            unsafe { System.realloc(ptr, layout, size) }
        }
    }
    fn note() {
        if !ON.load(Relaxed) || INSIDE.with(Cell::get) {
            return;
        }
        INSIDE.with(|i| i.set(true));
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        // The first two lines of the launcher's own code (file:line).
        let parts: Vec<String> = trace
            .lines()
            .filter_map(|l| l.trim_start().strip_prefix("at "))
            .filter(|l| l.contains("archr-ui/src") && !l.contains("tests/render"))
            .map(|l| {
                l.rsplit_once("archr-ui/src/")
                    .map_or(l, |(_, f)| f)
                    .to_owned()
            })
            .take(2)
            .collect();
        let key = if parts.is_empty() {
            "(outside archr_ui)".into()
        } else {
            parts.join(" <- ")
        };
        if let Ok(mut seen) = SEEN.lock() {
            *seen
                .get_or_insert_with(HashMap::new)
                .entry(key)
                .or_default() += 1;
        }
        INSIDE.with(|i| i.set(false));
    }
}
#[global_allocator]
static TRACING: trace::Tracing = trace::Tracing;

/// Every view of the theme in `dir`, its three screens at every size,
/// saved in `shots` (when given) as `<prefix>-<view>-<screen>-<w>x<h>.png`.
fn draw(dir: &Path, prefix: &str, shots: Option<&Path>) {
    std::env::set_var("SDL_VIDEODRIVER", "offscreen");
    let tmp = tempfile::tempdir().unwrap();
    let pictures = tmp.path().join("pictures");
    std::fs::create_dir_all(&pictures).unwrap();
    let mut data = library(&pictures);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let default = Theme::load(&manifest.join("../../themes/default"));
    let mut loaded = Theme::load_over(dir, &default);
    // `ARCHR_ES2THEME_CHOICES=opção=escolha,...`: the theme's options chosen.
    if let Ok(choices) = std::env::var("ARCHR_ES2THEME_CHOICES") {
        let chosen: Vec<(String, String)> = choices
            .split(',')
            .filter_map(|c| c.split_once('='))
            .map(|(o, c)| (o.trim().to_owned(), c.trim().to_owned()))
            .collect();
        loaded = loaded.with_options(&chosen);
    }
    data.last = loaded.collections_last;
    let data = data;
    let own: Vec<String> = default.views().into_iter().map(|(id, _)| id).collect();
    // `ARCHR_ES2THEME_VIEW=<id>` draws that view alone; `default`, the one
    // the theme opens with.
    let only = std::env::var("ARCHR_ES2THEME_VIEW").ok().map(|v| {
        if v == "default" {
            loaded.default_view.clone()
        } else {
            v
        }
    });
    for (view_id, _) in loaded.views() {
        if own.contains(&view_id) || only.as_ref().is_some_and(|v| *v != view_id) {
            continue;
        }
        let mut theme = loaded.clone();
        theme.active_view.clone_from(&view_id);
        // `ARCHR_ES2THEME_SIZES=640x480,1024x768` draws those sizes only.
        let sizes: Vec<(u32, u32)> = std::env::var("ARCHR_ES2THEME_SIZES")
            .ok()
            .map(|list| {
                list.split(',')
                    .filter_map(|s| {
                        let (w, h) = s.trim().split_once('x')?;
                        Some((w.parse().ok()?, h.parse().ok()?))
                    })
                    .collect()
            })
            .unwrap_or_else(|| SIZES.to_vec());
        for size in sizes {
            let theme = theme.fitted(size.0, size.1);
            let view = theme.view(&theme.active_view);
            let root = tempfile::tempdir().unwrap();
            let (ttf, creator);
            let mut ui = Ui::new(size.0, size.1, true).unwrap();
            ttf = sdl2::ttf::init().unwrap();
            creator = ui.canvas.texture_creator();
            ui.theme_dir = Some(dir.to_path_buf());
            ui.default_theme_dir = Some(manifest.join("../../themes/default"));
            ui.set_motion(archr_ui::motion::Motion::Off);
            ui.configure(&ttf, &creator, &theme, Some(root.path()))
                .unwrap();
            ui.set_status(archr_ui::status::Status::frozen("14:32"));
            ui.shell.catalog =
                archr_ui::i18n::I18n::load(&manifest.join("../../locales"), Some("pt_BR"), None);
            ui.pin_clock(std::time::Instant::now(), 1_794_916_800);
            let mut covers =
                archr_ui::covers::CoverCache::new(&creator, root.path().join("covers"), 320, 240);
            // The covers of the system drawn (all of them would not fit the
            // cache and never settle).
            let covers_of = |system: &str| -> Vec<PathBuf> {
                data.games(system)
                    .iter()
                    .filter_map(|g| g.image.clone())
                    .take(8)
                    .collect()
            };

            let mut app = App::new(10);
            app.set_view(&view);
            let mut frame = |ui: &mut Ui, app: &mut App, name: &str| {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                let mut round = 0;
                let all = match &app.screen {
                    Screen::Games { system, .. } | Screen::Details { system, .. } => {
                        covers_of(system)
                    }
                    _ => covers_of("megadrive"),
                };
                loop {
                    for chunk in all.chunks(5) {
                        covers.request(chunk);
                    }
                    covers.poll();
                    ui.tick();
                    ui.snap_animations();
                    let art = archr_ui::render::Art {
                        covers: Some(&covers),
                        ..Default::default()
                    };
                    ui.draw_with_settings(app, &data, &theme, art, None)
                        .unwrap();
                    app.details_overflow = ui.details_overflow;
                    if covers.idle() && ui.pictures_idle() && round >= 3 {
                        break;
                    }
                    // A theme whose screen holds more pictures than the
                    // launcher's budget keeps loading them: said, not fatal
                    // for a theme from outside (the small one must settle).
                    if std::time::Instant::now() >= deadline {
                        assert!(prefix != "pequeno", "pictures never loaded");
                        eprintln!("pictures never settled: {prefix} {view_id} {name} {size:?}");
                        break;
                    }
                    round += 1;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                if std::env::var_os("ARCHR_ALLOC_TRACE").is_some() {
                    let art = archr_ui::render::Art {
                        covers: Some(&covers),
                        ..Default::default()
                    };
                    *trace::SEEN.lock().unwrap() = None;
                    trace::ON.store(true, std::sync::atomic::Ordering::Relaxed);
                    for _ in 0..10 {
                        ui.tick();
                        ui.draw_with_settings(app, &data, &theme, art, None)
                            .unwrap();
                    }
                    trace::ON.store(false, std::sync::atomic::Ordering::Relaxed);
                    let seen = trace::SEEN.lock().unwrap().take().unwrap_or_default();
                    let mut seen: Vec<_> = seen.into_iter().collect();
                    seen.sort_by(|a, b| b.1.cmp(&a.1));
                    let total: u64 = seen.iter().map(|s| s.1).sum();
                    eprintln!(
                        "ALLOC {prefix} {view_id} {name} {size:?}: {} per frame",
                        total / 10
                    );
                    for (at, n) in seen.iter().take(25) {
                        eprintln!("ALLOC   {:6} {at}", n / 10);
                    }
                }
                let pixels = ui
                    .canvas
                    .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                    .unwrap();
                // Something is drawn: not one flat color.
                let first = &pixels[..4];
                assert!(
                    pixels.chunks(4).any(|p| p != first),
                    "{prefix} {view_id} {name} is blank"
                );
                if let Some(shots) = shots {
                    let file = shots.join(format!(
                        "{prefix}-{view_id}-{name}-{}x{}.png",
                        size.0, size.1
                    ));
                    image::save_buffer(file, &pixels, size.0, size.1, image::ColorType::Rgba8)
                        .unwrap();
                }
            };
            // The Mega Drive: the second system (set, not stepped to: in a
            // grid of systems ↓ goes to the next row).
            let rows = App::system_rows(&data);
            let at = |name: &str| rows.iter().position(|r| r == name).unwrap();
            // Rows that are not ES systems: a collection, an app, a row of
            // Arch R's own.
            for (name, shot) in [
                ("@recent", "colecao"),
                ("@app:itchio", "app"),
                ("@modules", "modulos"),
            ] {
                app.cursor = at(name);
                // As ES-DE starts on each system: the grid scrolled fresh.
                ui.forget_scroll();
                frame(&mut ui, &mut app, shot);
            }
            app.cursor = at("megadrive");
            frame(&mut ui, &mut app, "sistemas");
            app.handle(Button::A, &data);
            assert!(matches!(app.screen, Screen::Games { .. }));
            // The game without pictures first, then the one with them.
            app.cursor = 1;
            frame(&mut ui, &mut app, "semcapa");
            // Shinobi III: cover, logo, screenshot, a long title and text.
            app.cursor = 0;
            frame(&mut ui, &mut app, "jogos");
            app.screen = Screen::Details {
                system: "megadrive".into(),
                game: 0,
            };
            frame(&mut ui, &mut app, "detalhes");
            // Systems the original theme has no art for: ScummVM, and
            // PICO-8 with one game and no pictures.
            for (system, shot) in [
                ("scummvm", "jogos-scummvm"),
                ("pico-8", "jogos-pico8"),
                ("psp", "jogos-psp"),
            ] {
                app.screen = Screen::Games {
                    system: system.into(),
                    folder: String::new(),
                };
                app.cursor = 0;
                frame(&mut ui, &mut app, shot);
            }
            // The ScummVM game with no metadata.
            app.screen = Screen::Games {
                system: "scummvm".into(),
                folder: String::new(),
            };
            app.cursor = 1;
            frame(&mut ui, &mut app, "semdados");
            app.screen = Screen::Systems;
            for (name, shot) in [
                ("scummvm", "sistemas-scummvm"),
                ("pico-8", "sistemas-pico8"),
                ("gbc", "sistemas-gbc"),
                // Last: the games screen after it is Tools'.
                ("tools", "sistemas-tools"),
            ] {
                app.cursor = at(name);
                ui.forget_scroll();
                frame(&mut ui, &mut app, shot);
            }
            app.handle(Button::A, &data);
            app.cursor = 0;
            frame(&mut ui, &mut app, "jogos-tools");
            // The Game Boy Color's pictures of every shape.
            app.screen = Screen::Games {
                system: "gbc".into(),
                folder: String::new(),
            };
            for k in 0..4 {
                app.cursor = k;
                frame(&mut ui, &mut app, &format!("formato-{k}"));
            }
            drop(frame);
            // `ARCHR_ES2THEME_FRAMES=<n>`: n frames of Tools' games screen in
            // a row, 50 ms apart, as the launcher's loop draws them (no
            // animation snapped): they must all be the same picture.
            let frames: usize = std::env::var("ARCHR_ES2THEME_FRAMES")
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            let mut first: Option<Vec<u8>> = None;
            let mut differ = Vec::new();
            for n in 0..frames {
                covers.poll();
                ui.tick();
                let art = archr_ui::render::Art {
                    covers: Some(&covers),
                    ..Default::default()
                };
                ui.draw_with_settings(&app, &data, &theme, art, None)
                    .unwrap();
                let pixels = ui
                    .canvas
                    .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)
                    .unwrap();
                if let Some(shots) = shots {
                    let file = shots.join(format!(
                        "{prefix}-{view_id}-quadro-tools-{n:02}-{}x{}.png",
                        size.0, size.1
                    ));
                    image::save_buffer(file, &pixels, size.0, size.1, image::ColorType::Rgba8)
                        .unwrap();
                }
                match &first {
                    None => first = Some(pixels),
                    Some(f) if *f != pixels => differ.push(n),
                    _ => {}
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            if frames > 0 {
                eprintln!(
                    "frames of tools: {prefix} {view_id} {size:?}: {} of {frames} differ from the first {differ:?}",
                    differ.len()
                );
            }
            // `ARCHR_SOAK_FRAMES=<n>`: n frames as a session goes, the clock
            // running (16 ms a frame, the minute changing), texts sliding and
            // rolling, a step every 2 s and another screen every 30 s; the
            // RSS and the caches every 3000 frames.
            let soak: u64 = std::env::var("ARCHR_SOAK_FRAMES")
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            if soak > 0 {
                let rss = || {
                    std::fs::read_to_string("/proc/self/statm")
                        .ok()
                        .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
                        .map_or(0, |pages| pages * 4096 / (1 << 20))
                };
                let start = std::time::Instant::now();
                let screens = [
                    ("megadrive", true),
                    ("megadrive", false),
                    ("scummvm", true),
                    ("gbc", true),
                ];
                for n in 0..soak {
                    let now = start + std::time::Duration::from_millis(16 * n);
                    ui.pin_clock(now, 1_794_916_800 + n * 16 / 1000);
                    if n % 1800 == 0 {
                        let (system, games) = screens[(n / 1800) as usize % screens.len()];
                        if games {
                            app.screen = Screen::Games {
                                system: system.into(),
                                folder: String::new(),
                            };
                            app.cursor = 0;
                        } else {
                            app.screen = Screen::Systems;
                            app.cursor = at(system);
                        }
                    }
                    if n % 120 == 60 {
                        let len = match &app.screen {
                            Screen::Games { system, .. } => data.games(system).len(),
                            _ => rows.len(),
                        };
                        app.cursor = (app.cursor + 1) % len.max(1);
                    }
                    covers.poll();
                    ui.tick();
                    let art = archr_ui::render::Art {
                        covers: Some(&covers),
                        ..Default::default()
                    };
                    ui.draw_with_settings(&app, &data, &theme, art, None)
                        .unwrap();
                    if n % 3000 == 0 || n + 1 == soak {
                        eprintln!(
                            "SOAK {prefix} {view_id} {size:?} frame {n} ({} min simulados): rss {} MB | {}",
                            n * 16 / 60_000,
                            rss(),
                            ui.cache_stats()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn converted_themes_draw_at_every_size() {
    let shots = std::env::var_os("ARCHR_ES2THEME_SHOTS").map(PathBuf::from);
    if let Some(shots) = &shots {
        std::fs::create_dir_all(shots).unwrap();
    }
    match std::env::var_os("ARCHR_ES2THEME_RENDER") {
        Some(dirs) => {
            for dir in std::env::split_paths(&dirs) {
                let prefix = dir.file_name().unwrap().to_string_lossy().into_owned();
                draw(&dir, &prefix, shots.as_deref());
            }
        }
        None => {
            let tmp = tempfile::tempdir().unwrap();
            let src = tmp.path().join("pequeno");
            let out = tmp.path().join("convertido");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::write(src.join("theme.xml"), SMALL).unwrap();
            let c = archr_es2theme::convert(&src, &out, &Default::default()).unwrap();
            assert!(c.warnings.is_empty(), "{:#?}", c.warnings);
            draw(&out, "pequeno", shots.as_deref());
        }
    }
}

const SMALL: &str = r#"<theme>
  <formatVersion>7</formatVersion>
  <view name="system">
    <carousel name="systemcarousel"><type>vertical</type><pos>0 0</pos><size>0.4 1</size><maxLogoCount>3</maxLogoCount></carousel>
    <text name="systemInfo"><pos>0.5 0.9</pos><color>FFFFFF</color><fontSize>0.04</fontSize></text>
    <text name="logoText"><color>FFCC00</color><fontSize>0.06</fontSize></text>
  </view>
  <view name="detailed">
    <textlist name="gamelist"><pos>0.55 0.15</pos><size>0.42 0.7</size><selectorColor>3060C0</selectorColor><primaryColor>FFFFFF</primaryColor><fontSize>0.04</fontSize></textlist>
    <image name="md_image"><pos>0.25 0.4</pos><origin>0.5 0.5</origin><maxSize>0.45 0.45</maxSize></image>
    <text name="md_description"><pos>0.03 0.7</pos><size>0.45 0.2</size><color>DDDDDD</color><fontSize>0.03</fontSize></text>
    <rating name="md_rating"><pos>0.03 0.65</pos><size>0 0.04</size><color>FFCC00</color></rating>
    <helpsystem name="help"><pos>0.02 0.94</pos><textColor>FFFFFF</textColor></helpsystem>
  </view>
</theme>"#;

/// The library the captures draw, written as ES-DE reads it, for the
/// reference captures of the original themes in ES-DE itself:
/// `ARCHR_ES2THEME_EXPORT=<dir>` writes `<dir>/roms/<system>/`,
/// `<dir>/ES-DE/gamelists/`, `<dir>/ES-DE/downloaded_media/` and
/// `<dir>/ES-DE/custom_systems/es_systems.xml` (every system with `.rom`
/// files, in the order the launcher shows them). The rows ES-DE has no
/// such thing for (apps, Modules) are left out.
#[test]
fn library_for_esde() {
    let Some(dir) = std::env::var_os("ARCHR_ES2THEME_EXPORT").map(PathBuf::from) else {
        return;
    };
    let pictures = dir.join("pictures");
    std::fs::create_dir_all(&pictures).unwrap();
    let data = library(&pictures);
    let esc = |t: &str| {
        t.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let es_name = |s: &str| s.trim_start_matches('@').replace('-', "");
    let mut systems = String::from("<?xml version=\"1.0\"?>\n<systemList>\n");
    for (order, sys) in data.systems.iter().enumerate() {
        let name = es_name(&sys.name);
        if name == "modules" {
            continue;
        }
        let roms = dir.join("roms").join(&name);
        let lists = dir.join("ES-DE/gamelists").join(&name);
        let media = dir.join("ES-DE/downloaded_media").join(&name);
        std::fs::create_dir_all(&roms).unwrap();
        std::fs::create_dir_all(&lists).unwrap();
        systems.push_str(&format!(
            "  <system>\n    <name>{name}</name>\n    <fullname>{}</fullname>\n    <systemsortname>{order:02}</systemsortname>\n    <path>%ROMPATH%/{name}</path>\n    <extension>.rom .sh</extension>\n    <command>true %ROM%</command>\n    <platform>{name}</platform>\n    <theme>{name}</theme>\n  </system>\n",
            esc(&sys.fullname)
        ));
        let recent: Vec<String> = data
            .games("@recent")
            .iter()
            .map(|g| g.name.clone())
            .collect();
        let mut xml = String::from("<?xml version=\"1.0\"?>\n<gameList>\n");
        for (k, g) in data.games(&sys.name).iter().enumerate() {
            let stem = g.path.file_stem().unwrap().to_string_lossy().into_owned();
            std::fs::write(roms.join(&g.path), b"").unwrap();
            let put = |kinds: &[&str], from: &Option<PathBuf>| {
                if let Some(from) = from {
                    for kind in kinds {
                        let to = media.join(kind);
                        std::fs::create_dir_all(&to).unwrap();
                        // ES-DE reads no SVG media: drawn to PNG, as the
                        // launcher draws it.
                        let svg = from
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                        let out = to.join(format!("{stem}.png"));
                        if svg {
                            let ok = std::process::Command::new("rsvg-convert")
                                .args(["-w", "512", "-o"])
                                .arg(&out)
                                .arg(from)
                                .status()
                                .is_ok_and(|s| s.success());
                            assert!(ok, "rsvg-convert {}", from.display());
                        } else {
                            std::fs::copy(from, &out).unwrap();
                        }
                    }
                }
            };
            put(
                &["covers", "3dboxes", "physicalmedia", "backcovers"],
                &g.image,
            );
            put(
                &["screenshots", "titlescreens", "miximages", "fanart"],
                &g.details.screenshot,
            );
            put(&["marquees"], &g.details.logo);
            xml.push_str(&format!(
                "  <game>\n    <path>./{}</path>\n    <name>{}</name>\n    <sortname>{k:03} {}</sortname>\n    <desc>{}</desc>\n    <rating>{}</rating>\n{}    <developer>{}</developer>\n    <publisher>{}</publisher>\n    <genre>{}</genre>\n{}",
                esc(&g.path.to_string_lossy()),
                esc(&g.name),
                esc(&g.name),
                esc(&g.details.description),
                f32::from(g.details.rating.unwrap_or(0)) / 100.,
                // A field the game lacks is left out (ES-DE then shows the
                // theme's default value, as on the consoles).
                if g.details.released.is_empty() {
                    String::new()
                } else {
                    format!("    <releasedate>{}T000000</releasedate>\n", g.details.released)
                },
                esc(&g.details.developer),
                esc(&g.details.publisher),
                esc(&g.details.genre),
                g.players
                    .as_deref()
                    .map(|p| format!("    <players>{}</players>\n", esc(p)))
                    .unwrap_or_default(),
            ));
            if g.favorite {
                xml.push_str("    <favorite>true</favorite>\n");
            }
            if sys.name == "megadrive" && recent.contains(&g.name) {
                xml.push_str(&format!(
                    "    <lastplayed>2026112{}T120000</lastplayed>\n    <playcount>{}</playcount>\n",
                    7 - k.min(5),
                    g.details.playcount
                ));
            }
            xml.push_str("  </game>\n");
        }
        xml.push_str("</gameList>\n");
        std::fs::write(lists.join("gamelist.xml"), xml).unwrap();
    }
    systems.push_str("</systemList>\n");
    let custom = dir.join("ES-DE/custom_systems");
    std::fs::create_dir_all(&custom).unwrap();
    std::fs::write(custom.join("es_systems.xml"), systems).unwrap();
}
