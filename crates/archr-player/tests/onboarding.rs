//! The first run (F001-F003, F007, F008, F161, F162): the splash (S00),
//! the welcome (S01), the terms (S02), the commands (S04) and what's new
//! (S05) before the home, each once; `--open FILE` skips them all.
//! S04 shows every command of every screen (owner's decision 8): the
//! controls of the mock-ups (`maquetes/controls.js`) and every footer
//! binding of the app's own screens.
use archr_player::app::Cx;
use archr_player::nav::{Button, Hint, Nav, Screen, ScreenId, Stack};
use archr_player::prefs::{Prefs, PREFS_PATH};
use archr_player::screens::commands::{self, PAGES};
use archr_player::screens::onboarding::{
    self, first_screens, news_for, Chip, Splash, Warmup, SPLASH_CAP,
};
use archr_player::screens::options::{Opt, Options, Section, VERSION};
use archr_player::screens::text_page::TextPage;
use archr_player::screens::{self, Open};
use archr_ui::i18n::I18n;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

const LOCALES: [&str; 6] = ["pt_BR", "en", "es", "ru", "de", "zh_CN"];

fn cx_in(dir: &Path) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx| screens::build(id, cx))
}

fn saved(dir: &Path) -> Prefs {
    Prefs::load(&dir.join(PREFS_PATH.trim_start_matches('/')))
}

/// Polls the top screen until it is not `id` (the splash leaves on its
/// own once its warm-ups end, at most [`SPLASH_CAP`]).
fn wait_past(stack: &mut Stack, cx: &mut Cx, id: ScreenId) {
    let until = Instant::now() + SPLASH_CAP + Duration::from_secs(2);
    while stack.top_id() == id && Instant::now() < until {
        assert!(stack.poll(cx, &mut |id, cx| screens::build(id, cx)));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_ne!(stack.top_id(), id, "{id:?} never left");
}

fn done(version: &str) -> Prefs {
    Prefs {
        onboarding_done: true,
        tutorial_done: true,
        seen_version: version.to_owned(),
        ..Prefs::default()
    }
}

#[test]
fn first_run_goes_splash_welcome_tutorial_whatsnew_home() {
    assert_eq!(
        first_screens(&Prefs::default(), VERSION, false),
        [
            ScreenId::S00,
            ScreenId::S01,
            ScreenId::S04(0),
            ScreenId::S05,
            ScreenId::S06a
        ]
    );
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut stack = onboarding::first_stack(&mut cx, VERSION, false);
    assert_eq!(stack.top_id(), ScreenId::S00);
    wait_past(&mut stack, &mut cx, ScreenId::S00);
    assert_eq!(stack.top_id(), ScreenId::S01);
    // Down to Começar, A.
    press(&mut stack, &mut cx, Button::Down);
    press(&mut stack, &mut cx, Button::Down);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S04(0));
    assert!(saved(dir.path()).onboarding_done, "Começar saves it");
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S05);
    assert!(saved(dir.path()).tutorial_done);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S06a);
    assert_eq!(stack.depth(), 1, "the home is the root");
    assert_eq!(saved(dir.path()).seen_version, VERSION);
    // The next run: the splash and the home.
    assert_eq!(
        first_screens(&saved(dir.path()), VERSION, false),
        [ScreenId::S00, ScreenId::S06a]
    );
}

#[test]
fn second_run_goes_splash_home() {
    assert_eq!(
        first_screens(&done(VERSION), VERSION, false),
        [ScreenId::S00, ScreenId::S06a]
    );
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs = done(VERSION);
    let mut stack = onboarding::first_stack(&mut cx, VERSION, false);
    wait_past(&mut stack, &mut cx, ScreenId::S00);
    assert_eq!(stack.top_id(), ScreenId::S06a);
    assert_eq!(stack.depth(), 1);
}

#[test]
fn new_version_shows_whatsnew_once() {
    assert!(
        news_for(VERSION).is_some(),
        "novidades.toml has this version"
    );
    let older = done("0.0.1");
    assert_eq!(
        first_screens(&older, VERSION, false),
        [ScreenId::S00, ScreenId::S05, ScreenId::S06a]
    );
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs = older;
    let mut stack = onboarding::first_stack(&mut cx, VERSION, false);
    wait_past(&mut stack, &mut cx, ScreenId::S00);
    assert_eq!(stack.top_id(), ScreenId::S05);
    // Up/Down scroll, B closes and saves.
    press(&mut stack, &mut cx, Button::Down);
    assert_eq!(stack.top_id(), ScreenId::S05);
    press(&mut stack, &mut cx, Button::B);
    assert_eq!(stack.top_id(), ScreenId::S06a);
    assert_eq!(saved(dir.path()).seen_version, VERSION);
    assert_eq!(
        first_screens(&saved(dir.path()), VERSION, false),
        [ScreenId::S00, ScreenId::S06a],
        "once"
    );
    // A version novidades.toml says nothing about: nothing to show.
    assert!(news_for("99.0.0").is_none());
    assert_eq!(
        first_screens(&done("0.0.1"), "99.0.0", false),
        [ScreenId::S00, ScreenId::S06a]
    );
}

#[test]
fn whatsnew_rows_exist_in_every_locale() {
    let news = news_for(VERSION).unwrap();
    assert_eq!(news.version, VERSION);
    assert!(!news.items.is_empty());
    for code in LOCALES {
        let i18n = I18n::load(Path::new("/nonexistent"), Some(code), None);
        for (icon, key) in &news.items {
            assert!(onboarding::news_icon(icon).is_some(), "icon {icon}");
            assert!(i18n.has(key), "{code}: {key}");
        }
    }
}

#[test]
fn open_file_skips_everything() {
    for p in [Prefs::default(), done("0.0.1"), done(VERSION)] {
        assert!(
            first_screens(&p, VERSION, true).is_empty(),
            "straight to the player"
        );
    }
}

/// A warm-up that ends when `go` is sent (or the test ends).
fn gated(chip: Chip) -> (Warmup, mpsc::Sender<()>) {
    let (go, wait) = mpsc::channel::<()>();
    (
        Warmup::new(chip, move || {
            let _ = wait.recv();
        }),
        go,
    )
}

#[test]
fn splash_never_longer_than_3_s() {
    assert_eq!(SPLASH_CAP, Duration::from_secs(3));
    let ended = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ended);
    let t0 = Instant::now();
    let mut splash = Splash::start(
        vec![Warmup::new(Chip::Library, move || {
            std::thread::sleep(Duration::from_secs(10));
            flag.store(true, Ordering::SeqCst);
        })],
        t0,
    );
    assert!(matches!(
        splash.step(t0 + Duration::from_millis(2900)),
        Nav::Stay
    ));
    assert!(
        matches!(splash.step(t0 + SPLASH_CAP), Nav::Pop),
        "home at 3 s"
    );
    assert!(!ended.load(Ordering::SeqCst), "the warm-up goes on");
}

#[test]
fn splash_chips_light_as_warmups_end() {
    let (lib, lib_go) = gated(Chip::Library);
    let (radio, radio_go) = gated(Chip::Radio);
    let (iptv, iptv_go) = gated(Chip::Iptv);
    let t0 = Instant::now();
    let mut splash = Splash::start(vec![lib, radio, iptv], t0);
    let settle = |s: &mut Splash, want: &[Chip]| {
        let until = Instant::now() + Duration::from_secs(2);
        while s.lit() != want && Instant::now() < until {
            s.step(t0);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(s.lit(), want);
    };
    assert!(splash.lit().is_empty());
    assert!(splash.loading());
    radio_go.send(()).unwrap();
    settle(&mut splash, &[Chip::Radio]);
    assert!(matches!(splash.step(t0), Nav::Stay));
    lib_go.send(()).unwrap();
    settle(&mut splash, &[Chip::Library, Chip::Radio]);
    let half = splash.progress();
    iptv_go.send(()).unwrap();
    // Placar lights with the last (no scores before phase 6).
    settle(
        &mut splash,
        &[Chip::Library, Chip::Radio, Chip::Iptv, Chip::Scores],
    );
    assert!(splash.progress() > half);
    assert!(!splash.loading());
    assert!(matches!(splash.step(t0), Nav::Pop), "no minimum time");
}

#[test]
fn welcome_has_no_language_or_theme_picker() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut stack = screens::stack_on(ScreenId::S01, &mut cx);
    let before = cx.prefs.clone();
    for (downs, b) in [(0, Button::A), (0, Button::Right), (1, Button::A)] {
        for _ in 0..downs {
            press(&mut stack, &mut cx, Button::Down);
        }
        cx.toast = None;
        press(&mut stack, &mut cx, b);
        assert_eq!(stack.top_id(), ScreenId::S01, "no picker");
        assert_eq!(
            cx.toast.as_ref().map(|t| t.text.as_str()),
            Some("Muda nas Configurações do ArcherOS")
        );
    }
    assert_eq!(cx.i18n.language(), "pt_BR");
    assert_eq!(cx.prefs, before, "nothing changed");
    assert!(!dir.path().join(PREFS_PATH.trim_start_matches('/')).exists());
    // The rows show the system's choices.
    let w = onboarding::Welcome::new(&cx);
    assert_eq!(
        w.rows(&cx)[0],
        ("Idioma".to_owned(), "Português (Brasil)".to_owned())
    );
    assert_eq!(w.rows(&cx)[1].0, "Tema");
}

fn terms_titles(page: &TextPage) -> Option<String> {
    page.blocks().iter().find_map(|b| match b {
        archr_player::screens::text_page::Block::Heading(t) => Some(t.clone()),
        _ => None,
    })
}

#[test]
fn terms_five_pages_cyclic() {
    let mut cx = Cx::fixture(640, 480);
    cx.pending = Some(Open::Terms {
        page: 0,
        from: ScreenId::S10a,
    });
    let mut t = screens::build(ScreenId::S02, &mut cx);
    assert_eq!(t.id(), ScreenId::S02);
    let mut page = TextPage::terms(&cx, 0, ScreenId::S10a);
    assert_eq!(page.pages(), 5);
    let mut titles = Vec::new();
    for _ in 0..5 {
        titles.push(terms_titles(&page).unwrap());
        page.input(Button::Right, &mut cx);
    }
    assert_eq!(
        titles,
        [
            "Sobre o aplicativo",
            "Transparência: IPTV e Rádio",
            "Seus arquivos e preferências",
            "Licenças e avisos",
            "Seção +18 (opcional)",
        ]
    );
    assert_eq!(page.page(), 0, "Right on the last goes to the first");
    page.input(Button::Left, &mut cx);
    assert_eq!(page.page(), 4, "Left on the first goes to the last");
    assert!(matches!(t.input(Button::B, &mut cx), Nav::Pop));
}

#[test]
fn terms_returns_to_caller() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    // S01: Y.
    let mut stack = screens::stack_on(ScreenId::S01, &mut cx);
    press(&mut stack, &mut cx, Button::Y);
    assert_eq!(stack.top_id(), ScreenId::S02);
    press(&mut stack, &mut cx, Button::B);
    assert_eq!(stack.top_id(), ScreenId::S01);
    // S01's Termos de uso button.
    press(&mut stack, &mut cx, Button::Down);
    press(&mut stack, &mut cx, Button::Down);
    press(&mut stack, &mut cx, Button::Right);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S02);
    press(&mut stack, &mut cx, Button::Y);
    assert_eq!(stack.top_id(), ScreenId::S01);
    // The notices: page 2 for Rádio and IPTV, page 5 for the +18 section.
    for (notice, page) in [
        (ScreenId::S03a, 1),
        (ScreenId::S03b, 1),
        (ScreenId::S03c, 4),
        (ScreenId::S03d, 4),
    ] {
        let mut stack = screens::stack_on(notice, &mut cx);
        cx.toast = None;
        press(&mut stack, &mut cx, Button::Y);
        assert_eq!(stack.top_id(), ScreenId::S02, "{notice:?}");
        assert!(cx.toast.is_none(), "{notice:?}: no Em breve");
        assert_eq!(
            archr_player::screens::text_page::terms_page_for(notice),
            page,
            "{notice:?} opens its page"
        );
        press(&mut stack, &mut cx, Button::B);
        assert_eq!(stack.top_id(), notice);
    }
    // Options: S10a, S10d, S10e.
    for (section, id) in [
        (Section::General, ScreenId::S10a),
        (Section::Iptv, ScreenId::S10d),
        (Section::Radio, ScreenId::S10e),
    ] {
        let mut stack = screens::stack_on(id, &mut cx);
        let rows = Options::new(section).rows().to_vec();
        let at = rows.iter().position(|o| *o == Opt::Terms).unwrap();
        for _ in 0..at {
            press(&mut stack, &mut cx, Button::Down);
        }
        cx.toast = None;
        press(&mut stack, &mut cx, Button::A);
        assert_eq!(stack.top_id(), ScreenId::S02, "{id:?}");
        assert!(cx.toast.is_none());
        press(&mut stack, &mut cx, Button::B);
        assert_eq!(stack.top_id(), id);
    }
}

#[test]
fn tutorial_from_options_returns_to_options() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs = done(VERSION);
    let mut stack = screens::stack_on(ScreenId::S10a, &mut cx);
    let rows = Options::new(Section::General).rows().to_vec();
    let at = rows.iter().position(|o| *o == Opt::Commands).unwrap();
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Down);
    }
    cx.toast = None;
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S04(0), "Rever comandos");
    assert!(cx.toast.is_none());
    // L/R pages, cyclic.
    press(&mut stack, &mut cx, Button::Left);
    assert_eq!(stack.top_id(), ScreenId::S04(17));
    press(&mut stack, &mut cx, Button::Right);
    press(&mut stack, &mut cx, Button::Right);
    assert_eq!(stack.top_id(), ScreenId::S04(1));
    for b in [Button::A, Button::B, Button::X, Button::Y] {
        let mut stack = screens::stack_on(ScreenId::S10a, &mut cx);
        stack.apply(Nav::Push(ScreenId::S04(0)), &mut cx, &mut |id, cx| {
            screens::build(id, cx)
        });
        press(&mut stack, &mut cx, b);
        assert_eq!(stack.top_id(), ScreenId::S10a, "{b:?} back to Options");
    }
}

#[test]
fn power_cut_during_welcome_asks_again() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut cx = cx_in(dir.path());
        let mut stack = onboarding::first_stack(&mut cx, VERSION, false);
        wait_past(&mut stack, &mut cx, ScreenId::S00);
        assert_eq!(stack.top_id(), ScreenId::S01);
        press(&mut stack, &mut cx, Button::Down);
        press(&mut stack, &mut cx, Button::Y);
        press(&mut stack, &mut cx, Button::B);
        // The power goes here.
    }
    let p = saved(dir.path());
    assert!(!p.onboarding_done, "nothing saved before Começar");
    assert_eq!(
        first_screens(&p, VERSION, false)[..2],
        [ScreenId::S00, ScreenId::S01]
    );
    // A truncated preferences.json: asked again, the 18+ section locked.
    let file = dir.path().join(PREFS_PATH.trim_start_matches('/'));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"{\"onboarding_done\": true, \"tutorial_do").unwrap();
    let p = saved(dir.path());
    assert!(!p.adult.open());
    assert_eq!(
        first_screens(&p, VERSION, false),
        [
            ScreenId::S00,
            ScreenId::S01,
            ScreenId::S04(0),
            ScreenId::S05,
            ScreenId::S06a
        ]
    );
}

// ---------- S04: every command (owner's decision 8) ----------

/// `Hint::Name` as written in the sources.
fn hint_named(name: &str) -> Option<Hint> {
    Some(match name {
        "A" => Hint::A,
        "B" => Hint::B,
        "X" => Hint::X,
        "Y" => Hint::Y,
        "L1" => Hint::L1,
        "R1" => Hint::R1,
        "L1R1" => Hint::L1R1,
        "L2" => Hint::L2,
        "R2" => Hint::R2,
        "L2R2" => Hint::L2R2,
        "L3R3" => Hint::L3R3,
        "LR" => Hint::LR,
        "UD" => Hint::UD,
        "Right" => Hint::Right,
        "DPad" => Hint::DPad,
        "Start" => Hint::Start,
        "Select" => Hint::Select,
        _ => return None,
    })
}

/// Every `(Hint::X, "key")` of the app's sources (the footers' tables and
/// the dialogs' hints: what the app tells the user each button does),
/// S04's own table left out.
fn app_bindings() -> Vec<(String, Hint, String)> {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut found = Vec::new();
    for file in files {
        if file.ends_with("screens/commands.rs") {
            continue;
        }
        let text: String = std::fs::read_to_string(&file)
            .unwrap()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let mut rest = text.as_str();
        while let Some(at) = rest.find("(Hint::") {
            rest = &rest[at + 7..];
            let Some((name, after)) = rest.split_once(",\"") else {
                continue;
            };
            let Some((key, _)) = after.split_once('"') else {
                continue;
            };
            if let Some(h) = hint_named(name).filter(|_| key.starts_with("player.")) {
                found.push((file.display().to_string(), h, key.to_owned()));
            }
        }
    }
    assert!(
        found.len() > 100,
        "the footers were found ({})",
        found.len()
    );
    found
}

#[test]
fn s04_lists_every_binding_of_the_app() {
    let bindings = app_bindings();
    for code in LOCALES {
        let i18n = I18n::load(Path::new("/nonexistent"), Some(code), None);
        let all = commands::entries(&i18n);
        let mut missing = Vec::new();
        for (file, hint, key) in &bindings {
            let label = i18n.text(key);
            let shown = all
                .iter()
                .any(|e| e.hint == *hint && e.label.contains(label.as_str()));
            if !shown {
                missing.push(format!("{hint:?} {label:?} ({key}, {file})"));
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{code}: S04 lacks {missing:#?}");
    }
}

#[test]
fn s04_video_b_says_exit_and_back() {
    let i18n = I18n::load(Path::new("/nonexistent"), Some("pt_BR"), None);
    let all = commands::entries(&i18n);
    let video = |hint: Hint| {
        all.iter()
            .find(|e| e.table == "video" && e.hint == hint)
            .map(|e| e.label.clone())
    };
    assert_eq!(
        video(Hint::B).as_deref(),
        Some("Sair (para o vídeo e volta)")
    );
    let guide = all
        .iter()
        .find(|e| e.table == "iptvChannel" && e.hint == Hint::Right)
        .map(|e| e.label.as_str());
    assert_eq!(
        guide,
        Some("Guia do canal"),
        "Right on a channel opens the guide"
    );
    let mini = all
        .iter()
        .find(|e| e.table == "global" && e.hint == Hint::L3R3)
        .map(|e| e.label.as_str());
    assert_eq!(mini, Some("Abrir o Mini-Player"));
}

/// `maquetes/controls.js`'s tables: (table, button, label).
fn controls_js() -> Vec<(String, String, String)> {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/arch-player/maquetes/controls.js"),
    )
    .unwrap();
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((table, body)) = line.split_once(": {") else {
            continue;
        };
        if table.contains(' ') || table.starts_with("//") {
            continue;
        }
        let body = body.trim_end_matches(',').trim_end_matches('}').trim();
        for pair in body.split("', ") {
            let Some((button, label)) = pair.split_once(": '") else {
                continue;
            };
            out.push((
                table.to_owned(),
                button.trim().to_owned(),
                label.trim_end_matches('\'').to_owned(),
            ));
        }
    }
    out
}

fn js_hint(button: &str) -> Hint {
    match button {
        "DPAD" => Hint::DPad,
        "RIGHT" => Hint::Right,
        "START" => Hint::Start,
        "SELECT" => Hint::Select,
        other => hint_named(other).unwrap_or_else(|| panic!("button {other}")),
    }
}

#[test]
fn s04_follows_controls_js() {
    let js = controls_js();
    assert_eq!(js.len(), 390, "controls.js read whole");
    assert_eq!(PAGES.len(), 18);
    let i18n = I18n::load(Path::new("/nonexistent"), Some("pt_BR"), None);
    let all = commands::entries(&i18n);
    for (table, button, label) in &js {
        let hint = js_hint(button);
        let e = all
            .iter()
            .find(|e| e.table == table && e.hint == hint)
            .unwrap_or_else(|| panic!("S04 lacks {table}.{button}"));
        assert!(
            e.label.starts_with(label.as_str()),
            "{table}.{button}: {:?} does not start with {label:?}",
            e.label
        );
    }
    // In the mock-ups' order: page titles and the first card of each.
    let titles: Vec<String> = PAGES.iter().map(|p| i18n.text(p.title)).collect();
    assert_eq!(titles[0], "Início e menus");
    assert_eq!(titles[15], "Spotify: avisos");
    assert_eq!(titles[16], "Spotify: textos e nome");
    assert_eq!(titles[17], "Spotify: artistas e recentes");
    // The artist page's A said in full (S04_MORE).
    let a = all
        .iter()
        .find(|e| e.table == "spArtist" && e.hint == Hint::A)
        .unwrap();
    assert_eq!(a.label, "Tocar (num álbum: abrir)");
}

#[test]
fn s04_pages_fit_or_scroll_in_every_locale() {
    // Every card's name and labels exist in every locale.
    for code in LOCALES {
        let i18n = I18n::load(Path::new("/nonexistent"), Some(code), None);
        for page in PAGES {
            assert!(i18n.has(page.title), "{code}: {}", page.title);
            for card in page.cards {
                assert!(i18n.has(card.name), "{code}: {}", card.name);
                for (_, key) in card.binds {
                    assert!(i18n.has(key), "{code}: {key}");
                }
            }
        }
    }
}

#[test]
fn s04_weather_search_card_has_only_controls_js_bindings() {
    // S15b's footer and S04's "Buscar cidade" are `weatherSearch` and
    // nothing more: no extra binding is advertised (Task 7, fix round 1).
    let js: Vec<Hint> = controls_js()
        .iter()
        .filter(|(t, ..)| t == "weatherSearch")
        .map(|(_, b, _)| js_hint(b))
        .collect();
    assert_eq!(js.len(), 4);
    let i18n = I18n::load(Path::new("/nonexistent"), Some("pt_BR"), None);
    let card: Vec<Hint> = commands::entries(&i18n)
        .iter()
        .filter(|e| e.table == "weatherSearch")
        .map(|e| e.hint)
        .collect();
    assert_eq!(card.len(), js.len(), "{card:?}");
    for h in &js {
        assert!(card.contains(h), "{h:?}");
    }
}

/// The integrated player announces the workspace version, the mini-player
/// shortcut and the latest fixes. Keep earlier releases in the history.
#[test]
fn whatsnew_is_this_versions() {
    let cargo =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml"))
            .unwrap();
    let workspace = cargo
        .lines()
        .skip_while(|l| l.trim() != "[workspace.package]")
        .find_map(|l| l.trim().strip_prefix("version = "))
        .map(|v| v.trim_matches('"').to_owned())
        .unwrap();
    assert_eq!(
        VERSION, workspace,
        "the player's version is the workspace's"
    );
    assert_eq!(VERSION, "0.27.0");
    assert!(news_for("0.18.9").is_some());
    assert!(news_for("0.21.0").is_some());
    let news = news_for(VERSION).expect("novidades.toml has this version");
    assert_eq!(news.date, "2027-01-02");
    assert!(news_for("0.20.1").is_some());
    assert!(news_for("0.19.0").is_some());
    assert!(news_for("0.20.0").is_some());
    let keys: Vec<&str> = news.items.iter().map(|(_, k)| k.as_str()).collect();
    assert!(keys.contains(&"player.news.card_store"));
    assert!(keys.contains(&"player.news.start_bios"));
    assert!(keys.contains(&"player.news.ram_speed"));
    assert!(keys.contains(&"player.news.usb_eject"));
    assert!(keys.contains(&"player.news.update_card"));
    assert!(keys.contains(&"player.news.shoulders"));
    assert!(keys.contains(&"player.news.card2"));
    assert!(keys.contains(&"player.news.fastforward"));
    assert!(keys.contains(&"player.news.turbo_boost"));
    assert!(keys.contains(&"player.news.xtream"));
    assert!(keys.contains(&"player.news.edit_lists"));
    assert!(keys.contains(&"player.news.restore_game"));
    assert!(keys.contains(&"player.news.usb_list"));
    assert!(news_for("0.18.1").is_some());
    assert!(news_for("0.18.5").is_some());
    assert!(news_for("0.18.6").is_some());
    assert!(news_for("0.18.7").is_some());
    assert!(news_for("0.18.8").is_some());
    assert!(keys.contains(&"player.news.arquivos"));
    assert!(keys.contains(&"player.news.idle_screen"));
    assert!(keys.contains(&"player.news.url_keyboard"));
    assert!(keys.contains(&"player.news.open_list"));
    assert!(keys.contains(&"player.news.iptv_link"));
    assert!(keys.contains(&"player.news.internal_wifi"));
    assert!(keys.contains(&"player.news.modules_start"));
    assert!(keys.contains(&"player.news.offline"));
    assert!(news_for("0.18.4").is_some());
    assert!(news_for("0.18.3").is_some());
    assert!(news_for("0.18.2").is_some());
    assert!(keys.contains(&"player.news.native_app"));
    assert!(keys.contains(&"player.news.live_logo"));
    // The fourth walk's fixes, and 0.18.0's news (not out yet) kept.
    assert!(keys.contains(&"player.news.options_home"));
    assert!(news_for("0.18.1")
        .unwrap()
        .items
        .iter()
        .any(|(_, k)| k == "player.news.mini_radio"));
    let integration = news_for("0.18.0").expect("0.18.0 stays");
    for (_, key) in &integration.items {
        assert!(keys.contains(&key.as_str()), "{key} in {keys:?}");
    }
    assert!(keys.contains(&"player.news.integration"));
    assert!(keys.contains(&"player.news.mini"));
    let previous = news_for("0.17.24").expect("0.17.24 stays");
    for key in [
        "player.news.radio_live",
        "player.news.engine_update",
        "player.news.mini_texts",
        "player.news.adult_source",
        "player.news.adult_gate",
    ] {
        assert!(keys.contains(&key), "{key} in {keys:?}");
        assert!(previous.items.iter().any(|(_, k)| k == key));
    }
    let before = news_for("0.17.23").expect("0.17.23 stays");
    assert!(before
        .items
        .iter()
        .any(|(_, k)| k == "player.news.radio_back"));
    let before = news_for("0.17.22").expect("0.17.22 stays");
    assert_eq!(before.date, "2026-12-16");
    assert!(before.items.iter().any(|(_, k)| k == "player.news.radio"));
}
