//! The home (S06a, S06b; F009, F115, F154): the six cards in the mock-up's
//! order and where they lead, the greeting that follows the weather, the
//! way back to the active player, the inverted layout from
//! `preferences.json`, and the stack the app starts with (the home at the
//! root, the library and the player over it). A fake `Http` stands for
//! the network: nothing here goes online.
use archr_player::app::Cx;
use archr_player::nav::{Button, Nav, ScreenId, Stack};
use archr_player::net::Net;
use archr_player::prefs::Prefs;
use archr_player::screens::home::{card_target, greeting_key, hello_key, Card, Focus, Home, CARDS};
use archr_player::screens::{self, stack_on};
use archr_player::weather::{Hour, LocSource, Location, Now};
use archr_player_proto::{Item, Kind, Snapshot};
use archr_scraper::{Http, NetError, Response};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

fn build(id: ScreenId, cx: &mut Cx) -> Box<dyn archr_player::nav::Screen> {
    screens::build(id, cx)
}

fn bh() -> Location {
    Location {
        city: "Belo Horizonte".into(),
        lat: -19.92,
        lon: -43.94,
        tz: "America/Sao_Paulo".into(),
        source: LocSource::Manual,
    }
}

fn sky(code: u8, temp_c: i16) -> Now {
    let hour = Hour {
        hour: 15,
        code,
        temp_c,
    };
    Now {
        temp_c,
        code,
        hi: temp_c + 2,
        lo: temp_c - 9,
        hours: [hour; 4],
        at: SystemTime::now(),
    }
}

fn playing(kind: Kind) -> Snapshot {
    Snapshot {
        kind: Some(kind),
        playing: true,
        queue_len: 1,
        item: Some(Item {
            path: "/storage/roms/music/a.flac".into(),
            title: Some("Águas de Março".into()),
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        }),
        ..Snapshot::default()
    }
}

/// Moves the focus from the first card to `card` (3x2 grid, 640x480).
fn focus_on(home: &mut Home, cx: &mut Cx, card: Card) {
    let at = CARDS.iter().position(|c| *c == card).unwrap();
    if at >= 3 {
        home_input(home, cx, Button::Down);
    }
    for _ in 0..at % 3 {
        home_input(home, cx, Button::Right);
    }
    assert_eq!(home.focus(), Focus::Card(card));
}

fn home_input(home: &mut Home, cx: &mut Cx, b: Button) -> Nav {
    archr_player::nav::Screen::input(home, b, cx)
}

#[test]
fn six_cards_in_mockup_order() {
    assert_eq!(
        CARDS,
        [
            Card::Library,
            Card::Files,
            Card::Radio,
            Card::Iptv,
            Card::NewsScores,
            Card::SmartHome
        ]
    );
    let mut cx = Cx::fixture(640, 480);
    let home = Home::new(&mut cx);
    assert_eq!(home.focus(), Focus::Card(Card::Library), "the first card");
    assert_eq!(archr_player::nav::Screen::id(&home), ScreenId::S06a);
}

#[test]
fn a_on_library_opens_the_library() {
    assert_eq!(card_target(Card::Library), Some(ScreenId::S07a));
    let mut cx = Cx::fixture(640, 480);
    let mut home = Home::new(&mut cx);
    assert!(matches!(
        home_input(&mut home, &mut cx, Button::A),
        Nav::Push(ScreenId::S07a)
    ));
}

#[test]
fn a_on_radio_and_iptv_opens_their_screens() {
    assert_eq!(card_target(Card::Radio), Some(ScreenId::S11a));
    assert_eq!(card_target(Card::Iptv), Some(ScreenId::S12a));
    for card in [Card::Radio, Card::Iptv] {
        let mut cx = Cx::fixture(640, 480);
        // Their notices accepted (tests/notices.rs asks them first).
        cx.prefs.notice_radio = archr_player::screens::notices::NOTICE_VERSION;
        cx.prefs.notice_iptv = archr_player::screens::notices::NOTICE_VERSION;
        let mut home = Home::new(&mut cx);
        focus_on(&mut home, &mut cx, card);
        let target = card_target(card).unwrap();
        let nav = home_input(&mut home, &mut cx, Button::A);
        if screens::REGISTERED.contains(&target) {
            assert!(matches!(nav, Nav::Push(id) if id == target), "{card:?}");
        } else {
            // Until Tasks 8 and 11 register them: "Em breve", never the
            // library in their place.
            assert!(matches!(nav, Nav::Stay), "{card:?}");
            assert_eq!(cx.toast.as_ref().unwrap().text, "Em breve", "{card:?}");
        }
    }
}

#[test]
fn phase6_cards_toast_soon() {
    // Notícias e Placar opens S13a since 0.17.3 (tests/news_screens.rs).
    for card in [Card::Files, Card::SmartHome] {
        assert_eq!(card_target(card), None, "{card:?}");
        let mut cx = Cx::fixture(640, 480);
        let mut home = Home::new(&mut cx);
        focus_on(&mut home, &mut cx, card);
        assert!(matches!(
            home_input(&mut home, &mut cx, Button::A),
            Nav::Stay
        ));
        assert_eq!(cx.toast.as_ref().unwrap().text, "Em breve", "{card:?}");
    }
}

#[test]
fn l1r1_returns_to_active_player() {
    for (kind, want) in [
        (Kind::Music, ScreenId::S08a),
        (Kind::Radio, ScreenId::S08a),
        (Kind::Video, ScreenId::S09a),
        (Kind::Stream, ScreenId::S09f),
    ] {
        for b in [Button::L, Button::R] {
            let mut cx = Cx::fixture(640, 480);
            cx.now_playing = Some(playing(kind));
            let mut home = Home::new(&mut cx);
            let nav = home_input(&mut home, &mut cx, b);
            assert!(matches!(nav, Nav::Push(id) if id == want), "{kind:?} {b:?}");
        }
    }
    // Nothing open: they stay.
    let mut cx = Cx::fixture(640, 480);
    let mut home = Home::new(&mut cx);
    assert!(matches!(
        home_input(&mut home, &mut cx, Button::L),
        Nav::Stay
    ));
    cx.now_playing = Some(Snapshot::default());
    assert!(matches!(
        home_input(&mut home, &mut cx, Button::R),
        Nav::Stay
    ));
}

#[test]
fn y_and_select_open_the_options() {
    for b in [Button::Y, Button::Select] {
        let mut cx = Cx::fixture(640, 480);
        let mut home = Home::new(&mut cx);
        assert!(matches!(
            home_input(&mut home, &mut cx, b),
            // Options › Geral (Task 15; S10c until then).
            Nav::Push(ScreenId::S10a)
        ));
    }
}

#[test]
fn b_on_the_home_exits() {
    let mut cx = Cx::fixture(640, 480);
    let mut stack = stack_on(ScreenId::S06a, &mut cx);
    assert_eq!(stack.depth(), 1);
    assert!(!stack.input(Button::B, &mut cx, &mut build));
}

#[test]
fn greeting_follows_weather_groups() {
    // The plan's case: rain at 15 h.
    assert_eq!(
        greeting_key(Some(&sky(61, 22)), 15),
        "player.home.greet_rain_afternoon"
    );
    // KPlayer's nine groups (weather.h, weather_home_hero_copy), in its
    // order of precedence: storm, rain, snow, fog, cold, hot, clear, cloudy;
    // no weather keeps the plain copy.
    let cases: [(Option<Now>, u8, &str); 12] = [
        (Some(sky(95, 25)), 21, "player.home.greet_storm_night"),
        (Some(sky(82, 25)), 9, "player.home.greet_rain_morning"),
        (Some(sky(55, 25)), 9, "player.home.greet_rain_morning"),
        (Some(sky(73, -2)), 15, "player.home.greet_snow_afternoon"),
        (Some(sky(45, 12)), 7, "player.home.greet_fog_morning"),
        (Some(sky(3, 16)), 15, "player.home.greet_cold_afternoon"),
        (Some(sky(2, 30)), 13, "player.home.greet_hot_afternoon"),
        (Some(sky(0, 24)), 10, "player.home.greet_clear_morning"),
        (Some(sky(1, 24)), 23, "player.home.greet_clear_night"),
        (Some(sky(2, 24)), 15, "player.home.greet_cloudy_afternoon"),
        (Some(sky(255, 24)), 3, "player.home.greet_cloudy_night"),
        (None, 15, "player.home.greet_plain"),
    ];
    for (now, hour, want) in &cases {
        assert_eq!(greeting_key(now.as_ref(), *hour), *want, "{now:?} {hour}");
    }
    assert_eq!(hello_key(5), "player.home.hello_morning");
    assert_eq!(hello_key(11), "player.home.hello_morning");
    assert_eq!(hello_key(12), "player.home.hello_afternoon");
    assert_eq!(hello_key(17), "player.home.hello_afternoon");
    assert_eq!(hello_key(18), "player.home.hello_night");
    assert_eq!(hello_key(4), "player.home.hello_night");
}

#[test]
fn every_greeting_is_in_every_catalog() {
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
    let groups = [
        "storm", "rain", "snow", "fog", "cold", "hot", "clear", "cloudy",
    ];
    let mut keys = vec!["player.home.greet_plain".to_owned()];
    for period in ["morning", "afternoon", "night"] {
        keys.push(format!("player.home.hello_{period}"));
        for g in groups {
            keys.push(format!("player.home.greet_{g}_{period}"));
        }
    }
    for lang in ["pt_BR", "en", "es", "ru", "de", "zh_CN"] {
        let text = std::fs::read_to_string(locales.join(format!("{lang}.toml"))).unwrap();
        for key in &keys {
            assert!(text.contains(&format!("\"{key}\" = ")), "{lang}: {key}");
        }
    }
}

#[test]
fn inverted_layout_from_prefs() {
    let mut cx = Cx::fixture(640, 480);
    assert!(!cx.prefs.home_inverted, "off by default");
    assert_eq!(screens::build(ScreenId::S06a, &mut cx).id(), ScreenId::S06a);
    cx.prefs.home_inverted = true;
    assert_eq!(screens::build(ScreenId::S06a, &mut cx).id(), ScreenId::S06b);
    // The weather card is on top there: Up from the top row reaches it.
    let mut home = Home::new(&mut cx);
    home_input(&mut home, &mut cx, Button::Up);
    assert_eq!(home.focus(), Focus::Weather);
    home_input(&mut home, &mut cx, Button::Down);
    assert_eq!(home.focus(), Focus::Card(Card::Library));
}

#[test]
fn prefs_round_trip_and_bad_files_give_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arch-player/preferences.json");
    assert_eq!(Prefs::load(&path), Prefs::default(), "missing file");
    let prefs = Prefs {
        home_inverted: true,
        ..Prefs::default()
    };
    prefs.save(&path).unwrap();
    assert_eq!(Prefs::load(&path), prefs);
    assert!(!dir.path().join("arch-player/preferences.json.tmp").exists());
    std::fs::write(&path, "{\"home_inverted\":").unwrap();
    assert_eq!(Prefs::load(&path), Prefs::default(), "truncated");
    std::fs::write(&path, "{\"home_inverted\":true,\"later\":1}").unwrap();
    assert!(Prefs::load(&path).home_inverted, "unknown keys are ignored");
}

#[test]
fn dpad_moves_over_the_grid_and_the_weather_card() {
    // 3x2 with the weather card under it (s06a).
    let mut cx = Cx::fixture(640, 480);
    let mut home = Home::new(&mut cx);
    home_input(&mut home, &mut cx, Button::Right);
    assert_eq!(home.focus(), Focus::Card(Card::Files));
    home_input(&mut home, &mut cx, Button::Down);
    assert_eq!(home.focus(), Focus::Card(Card::NewsScores));
    home_input(&mut home, &mut cx, Button::Down);
    assert_eq!(home.focus(), Focus::Weather);
    home_input(&mut home, &mut cx, Button::Down);
    assert_eq!(home.focus(), Focus::Weather, "nothing below");
    home_input(&mut home, &mut cx, Button::Up);
    assert_eq!(
        home.focus(),
        Focus::Card(Card::NewsScores),
        "back to its column"
    );
    home_input(&mut home, &mut cx, Button::Up);
    home_input(&mut home, &mut cx, Button::Up);
    assert_eq!(home.focus(), Focus::Card(Card::Files), "nothing above");
    // Left and Right wrap around the six (KPlayer: cyclic).
    home_input(&mut home, &mut cx, Button::Left);
    home_input(&mut home, &mut cx, Button::Left);
    assert_eq!(home.focus(), Focus::Card(Card::SmartHome));
    // 2x3 on a square screen.
    let mut cx = Cx::fixture(720, 720);
    let mut home = Home::new(&mut cx);
    home_input(&mut home, &mut cx, Button::Down);
    assert_eq!(home.focus(), Focus::Card(Card::Radio));
    home_input(&mut home, &mut cx, Button::Right);
    assert_eq!(home.focus(), Focus::Card(Card::Iptv));
}

#[test]
fn weather_card_without_a_place_leads_to_the_weather_options() {
    let mut cx = Cx::fixture(640, 480);
    let mut home = Home::new(&mut cx);
    // X: no place saved yet, so the place is chosen first (S10f).
    assert!(matches!(
        home_input(&mut home, &mut cx, Button::X),
        Nav::Push(ScreenId::S10f)
    ));
    home_input(&mut home, &mut cx, Button::Down);
    home_input(&mut home, &mut cx, Button::Down);
    assert_eq!(home.focus(), Focus::Weather);
    assert!(matches!(
        home_input(&mut home, &mut cx, Button::A),
        Nav::Push(ScreenId::S10f)
    ));
    // With a place: the weather app (S15) is phase 6.
    cx.weather.location = Some(bh());
    let mut home = Home::new(&mut cx);
    assert!(matches!(
        home_input(&mut home, &mut cx, Button::X),
        Nav::Stay
    ));
    assert_eq!(cx.toast.as_ref().unwrap().text, "Em breve");
}

#[test]
fn library_b_at_first_level_returns_home() {
    let mut cx = Cx::fixture(640, 480);
    let mut stack = stack_on(ScreenId::S06a, &mut cx);
    assert!(stack.input(Button::A, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S07a);
    // Another tab replaces this one: still one level over the home.
    assert!(stack.input(Button::R, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S07b);
    assert!(stack.input(Button::B, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S06a);
    assert_eq!(stack.depth(), 1);
}

#[test]
fn a_screen_asked_at_start_opens_over_the_home() {
    // `--open FILE` (the player) and `--screen`: B goes to the home, not
    // out of the app.
    for start in [ScreenId::S08a, ScreenId::S07a, ScreenId::S10f] {
        let mut cx = Cx::fixture(640, 480);
        let mut stack: Stack = stack_on(start, &mut cx);
        assert_eq!(stack.top_id(), start);
        assert_eq!(stack.depth(), 2);
        assert!(stack.input(Button::B, &mut cx, &mut build));
        assert_eq!(stack.top_id(), ScreenId::S06a, "{start:?}");
    }
    let mut cx = Cx::fixture(640, 480);
    assert_eq!(stack_on(ScreenId::S06b, &mut cx).depth(), 1);
}

/// Answers the forecast with the Open-Meteo fixture; fails the rest.
struct Meteo;

impl Http for Meteo {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        if !url.starts_with("https://api.open-meteo.com/") {
            return Err(NetError::Failed);
        }
        let body = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/weather/open-meteo.json"),
        )
        .unwrap();
        Ok(Response { status: 200, body })
    }
}

#[test]
fn home_fetches_the_forecast_of_the_saved_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.net = Arc::new(Net::new(Arc::new(Meteo), dir.path().to_path_buf(), 1 << 20));
    // No place: nothing asked.
    let home = Home::new(&mut cx);
    assert!(home.idle());
    cx.weather.location = Some(bh());
    let mut home = Home::new(&mut cx);
    let until = Instant::now() + Duration::from_secs(5);
    while cx.forecast.is_none() && Instant::now() < until {
        archr_player::nav::Screen::poll(&mut home, &mut cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    let forecast = cx.forecast.as_ref().expect("the forecast arrived");
    assert_eq!(forecast.place, bh());
    assert_eq!(forecast.now.temp_c, 27);
    assert_eq!(forecast.now.code, 2);
    // Fresh: a new home asks nothing.
    let home = Home::new(&mut cx);
    assert!(home.idle());
    // Another place: the old forecast is not shown for it.
    let mut other = bh();
    other.city = "Ouro Preto".into();
    cx.weather.location = Some(other);
    assert!(Home::shown_forecast(&cx).is_none());
}

#[test]
fn home_with_nothing_saved_draws_whole() {
    // No library, nothing playing, no place saved: "Nada tocando" and
    // "Configurar o clima", every text inside its box, at three sizes.
    use archr_player::app::{capture_all, Fixture, Job};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/arch-player-captures");
    let mut jobs = Vec::new();
    for id in [ScreenId::S06a, ScreenId::S06b] {
        for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
            jobs.push(Job {
                id,
                w,
                h,
                out: dir.join(format!("{}-vazio-{w}x{h}.png", id.slug())),
                fixture: Fixture::Empty,
            });
        }
    }
    let captures = capture_all(&jobs).unwrap();
    for (job, boxes) in jobs.iter().zip(&captures) {
        let name = job.out.display();
        let texts: Vec<&str> = boxes.iter().map(|b| b.text.as_str()).collect();
        for want in [
            "Configurar o clima",
            "Pronto para dar o play",
            "Áudio, vídeo e letras",
        ] {
            assert!(texts.contains(&want), "{name}: {want}");
        }
        for b in boxes {
            assert!(b.width <= b.rect.width(), "{name}: cut: {:?}", b.text);
            assert!(b.rect.right() <= job.w as i32 && b.rect.bottom() <= job.h as i32);
        }
    }
}
