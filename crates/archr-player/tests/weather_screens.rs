//! The weather app (plan 5, Task 7; F021, F113, F114): where to look (S15a),
//! the city search (S15b) and the forecast (S15c), driven with buttons
//! against a fake network (the recorded answers of `tests/fixtures/weather`)
//! that records the threads it was asked from. Nothing here goes online.
use archr_player::app::Cx;
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::net::Net;
use archr_player::screens::home::Home;
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::weather::WeatherScreen;
use archr_player::screens::{Open, REGISTERED};
use archr_player::weather::{LocSource, Location, WeatherStore, IP_SERVICES, WEATHER_PATH};
use archr_scraper::{Http, NetError, Response};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/weather")
            .join(name),
    )
    .unwrap()
}

/// The network: the first prefix that starts the URL answers; the rest
/// fail. `down` makes everything fail (the console went offline).
#[derive(Default)]
struct Web {
    asked: Mutex<Vec<(String, ThreadId)>>,
    down: Mutex<bool>,
}

impl Web {
    fn asked(&self, host: &str) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|(u, _)| u.starts_with(host))
            .count()
    }
}

const METEO: &str = "https://api.open-meteo.com/";
const GEO: &str = "https://geocoding-api.open-meteo.com/";

impl Http for Web {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked
            .lock()
            .unwrap()
            .push((url.to_owned(), std::thread::current().id()));
        if *self.down.lock().unwrap() {
            return Err(NetError::Failed);
        }
        let body = if url.starts_with(IP_SERVICES[0]) {
            fixture("ipwho.json")
        } else if url.starts_with(METEO) {
            fixture("full.json")
        } else if url.starts_with(GEO) {
            fixture("geocode.json")
        } else {
            return Err(NetError::Failed);
        };
        Ok(Response { status: 200, body })
    }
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

fn cx_with(dir: &Path, web: &Arc<Web>) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.net = Arc::new(Net::new(web.clone(), dir.join("cache"), 1 << 22));
    cx
}

fn settle(s: &mut dyn Screen, cx: &mut Cx) -> Nav {
    let until = Instant::now() + Duration::from_secs(10);
    let mut nav;
    loop {
        nav = s.poll(cx);
        if !s.loading() || Instant::now() >= until || !matches!(nav, Nav::Stay) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    nav
}

fn press(s: &mut dyn Screen, cx: &mut Cx, b: Button) -> Nav {
    let nav = s.input(b, cx);
    if !matches!(nav, Nav::Stay) {
        return nav;
    }
    settle(s, cx)
}

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

fn open(cx: &mut Cx, id: ScreenId) -> WeatherScreen {
    let mut s = WeatherScreen::open(cx, id);
    settle(&mut s, cx);
    s
}

#[test]
fn registered_and_ids() {
    for (id, slug) in [
        (ScreenId::S15a, "s15a-clima-local"),
        (ScreenId::S15b, "s15b-clima-busca"),
        (ScreenId::S15c, "s15c-clima-previsao"),
    ] {
        assert!(REGISTERED.contains(&id), "{id:?}");
        assert_eq!(id.slug(), slug);
        assert_eq!(ScreenId::parse(&slug[..4]), Some(id));
    }
}

#[test]
fn home_x_opens_s15c_or_s15a() {
    let dir = tempfile::tempdir().unwrap();
    let web = Arc::new(Web::default());
    let mut cx = cx_with(dir.path(), &web);
    // Nothing saved: where to look first.
    let mut home = Home::new(&mut cx);
    assert!(matches!(
        home.input(Button::X, &mut cx),
        Nav::Push(ScreenId::S15a)
    ));
    // A place saved: its forecast, from X or from A on the weather card.
    cx.weather.location = Some(bh());
    let mut home = Home::new(&mut cx);
    assert!(matches!(
        home.input(Button::X, &mut cx),
        Nav::Push(ScreenId::S15c)
    ));
    home.input(Button::Down, &mut cx);
    home.input(Button::Down, &mut cx);
    assert!(matches!(
        home.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S15c)
    ));
    // S15c with nothing saved is S15a (a direct open).
    cx.weather.location = None;
    let s = screens_build(&mut cx, ScreenId::S15c);
    assert_eq!(s.id(), ScreenId::S15a);
}

fn screens_build(cx: &mut Cx, id: ScreenId) -> Box<dyn Screen> {
    archr_player::screens::build(id, cx)
}

#[test]
fn s15a_ip_locates_and_opens_s15c() {
    let dir = tempfile::tempdir().unwrap();
    let web = Arc::new(Web::default());
    let mut cx = cx_with(dir.path(), &web);
    let mut s = open(&mut cx, ScreenId::S15a);
    assert_eq!(s.id(), ScreenId::S15a);
    assert_eq!(s.focus(), 0);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert!(s.loading(), "the lookup runs on a worker");
    let nav = settle(&mut s, &mut cx);
    assert!(
        matches!(nav, Nav::Replace(ScreenId::S15c)),
        "{}",
        toast(&cx).unwrap_or_default()
    );
    let loc = cx.weather.location.clone().expect("saved");
    assert_eq!(loc.city, "Belo Horizonte");
    assert_eq!(loc.source, LocSource::Ip);
    assert_eq!(WeatherStore::load(&cx.at(WEATHER_PATH)).location, Some(loc));
    // Never on the render thread.
    let me = std::thread::current().id();
    assert!(web.asked.lock().unwrap().iter().all(|(_, t)| *t != me));
    // The lookup failing says so and stays.
    *web.down.lock().unwrap() = true;
    let mut cx = cx_with(dir.path(), &web);
    cx.net = Arc::new(Net::new(web.clone(), dir.path().join("cache2"), 1 << 22));
    let mut s = open(&mut cx, ScreenId::S15a);
    s.input(Button::A, &mut cx);
    assert!(matches!(settle(&mut s, &mut cx), Nav::Stay));
    assert_eq!(
        toast(&cx).as_deref(),
        Some("Não foi possível achar sua localização")
    );
    assert!(cx.weather.location.is_none());
}

#[test]
fn s15a_search_row_goes_to_s15b_and_b_back() {
    let dir = tempfile::tempdir().unwrap();
    let web = Arc::new(Web::default());
    let mut cx = cx_with(dir.path(), &web);
    let mut s = open(&mut cx, ScreenId::S15a);
    assert!(matches!(s.input(Button::Down, &mut cx), Nav::Stay));
    assert_eq!(s.focus(), 1);
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Replace(ScreenId::S15b)
    ));
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
    // The IP row's subtitle is the saved city.
    cx.weather.location = Some(bh());
    let s = open(&mut cx, ScreenId::S15a);
    assert_eq!(s.ip_subtitle(&cx), "Belo Horizonte");
}

#[test]
fn s15b_result_saved_manual() {
    let dir = tempfile::tempdir().unwrap();
    let web = Arc::new(Web::default());
    let mut cx = cx_with(dir.path(), &web);
    cx.pending = Some(Open::Search {
        from: ScreenId::S15a,
        query: "belo".into(),
    });
    let mut s = open(&mut cx, ScreenId::S15b);
    assert_eq!(s.id(), ScreenId::S15b);
    // The typed words were searched; eight of the ten stay.
    assert_eq!(s.places().len(), 8);
    assert_eq!(s.places()[1].name, "Belo Jardim");
    assert_eq!(web.asked(GEO), 1);
    // START searches what is in the field.
    press(&mut s, &mut cx, Button::Start);
    assert_eq!(web.asked(GEO), 2);
    // Up from the keyboard's top row reaches the results; A saves.
    assert!(
        s.in_results(),
        "a search asked for puts the focus on the results"
    );
    press(&mut s, &mut cx, Button::Right);
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Replace(ScreenId::S15c)));
    let loc = cx.weather.location.clone().expect("saved");
    assert_eq!(loc.city, "Belo Jardim");
    assert_eq!(loc.source, LocSource::Manual);
    assert_eq!(loc.tz, "America/Recife");
    assert!((loc.lat + 8.33).abs() < 1e-6);
    assert_eq!(WeatherStore::load(&cx.at(WEATHER_PATH)).location, Some(loc));
    // B from the results goes back to the keyboard, then to S15a.
    let mut s = open(&mut cx, ScreenId::S15b);
    assert!(matches!(
        s.input(Button::B, &mut cx),
        Nav::Replace(ScreenId::S15a)
    ));
}

#[test]
fn s15b_empty_query_asks_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let web = Arc::new(Web::default());
    let mut cx = cx_with(dir.path(), &web);
    let mut s = open(&mut cx, ScreenId::S15b);
    press(&mut s, &mut cx, Button::Start);
    assert_eq!(web.asked(GEO), 0);
    assert!(s.places().is_empty());
}

#[test]
fn s15c_y_returns_to_s15a() {
    let dir = tempfile::tempdir().unwrap();
    let web = Arc::new(Web::default());
    let mut cx = cx_with(dir.path(), &web);
    cx.weather.location = Some(bh());
    let mut s = open(&mut cx, ScreenId::S15c);
    assert_eq!(s.id(), ScreenId::S15c);
    let f = s.forecast().expect("fetched");
    assert_eq!(f.humidity, 62);
    assert_eq!(web.asked(METEO), 1);
    // The home's card is as fresh as this forecast.
    assert_eq!(cx.forecast.as_ref().map(|f| f.now.temp_c), Some(27));
    assert!(matches!(
        s.input(Button::Y, &mut cx),
        Nav::Replace(ScreenId::S15a)
    ));
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
    // A and X ask again, past the copy.
    for b in [Button::A, Button::X] {
        let before = web.asked(METEO);
        assert!(matches!(press(&mut s, &mut cx, b), Nav::Stay));
        assert_eq!(web.asked(METEO), before + 1, "{b:?}");
    }
    // A second visit within 10 minutes uses the copy.
    let before = web.asked(METEO);
    let _ = open(&mut cx, ScreenId::S15c);
    assert_eq!(web.asked(METEO), before);
    let me = std::thread::current().id();
    assert!(web.asked.lock().unwrap().iter().all(|(_, t)| *t != me));
}

#[test]
fn offline_shows_cached_forecast_with_toast() {
    let dir = tempfile::tempdir().unwrap();
    let web = Arc::new(Web::default());
    let mut cx = cx_with(dir.path(), &web);
    cx.weather.location = Some(bh());
    let mut s = open(&mut cx, ScreenId::S15c);
    assert!(toast(&cx).is_none());
    *web.down.lock().unwrap() = true;
    press(&mut s, &mut cx, Button::A);
    assert!(s.forecast().is_some(), "the kept forecast stays");
    assert!(!s.failed());
    assert_eq!(
        toast(&cx).as_deref(),
        Some("Sem conexão: mostrando a previsão guardada")
    );
    // A new visit offline shows the copy too; with none, "indisponível".
    let mut s = open(&mut cx, ScreenId::S15c);
    assert!(s.forecast().is_some());
    let other = tempfile::tempdir().unwrap();
    let mut cx = cx_with(other.path(), &web);
    cx.weather.location = Some(bh());
    let s = open(&mut cx, ScreenId::S15c);
    assert!(s.forecast().is_none());
    assert!(s.failed());
}

#[test]
fn s10f_rows_no_longer_soon() {
    let dir = tempfile::tempdir().unwrap();
    let web = Arc::new(Web::default());
    let mut cx = cx_with(dir.path(), &web);
    cx.weather.location = Some(bh());
    let mut s = Options::new(Section::Weather);
    for (opt, to) in [
        (Opt::WeatherOpen, ScreenId::S15c),
        (Opt::WeatherSearch, ScreenId::S15b),
    ] {
        cx.toast = None;
        while s.focused() != opt {
            s.input(Button::Down, &mut cx);
        }
        let nav = s.input(Button::A, &mut cx);
        assert!(matches!(nav, Nav::Push(id) if id == to), "{opt:?}");
        assert!(toast(&cx).is_none(), "{opt:?}");
    }
}
