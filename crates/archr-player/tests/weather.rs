//! Weather data (Task 5): the location by IP (F114), the current
//! conditions from Open-Meteo (F113, the part the home, S10f and S17
//! need), the WMO groups and `weather.json` (F114, F116). A fake `Http`
//! stands for the network: nothing here goes online.
use archr_player::net::Net;
use archr_player::weather::{
    condition_key, forecast_url, full, full_url, locate_by_ip, now, parse_full, parse_now, search,
    uv_key, LocSource, Location, WeatherStore, FULL_TTL, IP_SERVICES, SEARCH_RESULTS,
};
use archr_scraper::{Http, NetError, Response};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

fn fixture(name: &str) -> Vec<u8> {
    let p: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/weather")
        .join(name);
    std::fs::read(p).unwrap()
}

/// Answers each URL that starts with a known prefix; fails the rest.
struct Fake {
    answers: Vec<(String, Vec<u8>)>,
    asked: Mutex<Vec<String>>,
}

impl Fake {
    fn new(answers: &[(&str, Vec<u8>)]) -> Arc<Self> {
        Arc::new(Fake {
            answers: answers
                .iter()
                .map(|(u, b)| (u.to_string(), b.clone()))
                .collect(),
            asked: Mutex::new(Vec::new()),
        })
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Http for Fake {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push(url.to_owned());
        self.answers
            .iter()
            .find(|(prefix, _)| url.starts_with(prefix.as_str()))
            .map(|(_, body)| Response {
                status: 200,
                body: body.clone(),
            })
            .ok_or(NetError::Failed)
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

#[test]
fn ip_services_are_kplayers_in_order() {
    assert!(IP_SERVICES[0].starts_with("https://ipwho.is/"));
    assert!(IP_SERVICES[1].starts_with("http://ip-api.com/json/"));
}

#[test]
fn ip_uses_the_first_service_when_it_answers() {
    let dir = tempfile::tempdir().unwrap();
    let http = Fake::new(&[(IP_SERVICES[0], fixture("ipwho.json"))]);
    let net = Net::new(http.clone(), dir.path().to_path_buf(), 1 << 20);
    let loc = locate_by_ip(&net, &AtomicBool::new(false)).unwrap();
    assert_eq!(loc.city, "Belo Horizonte");
    assert!((loc.lat + 19.9166813).abs() < 1e-6);
    assert!((loc.lon + 43.9344931).abs() < 1e-6);
    assert_eq!(loc.tz, "America/Sao_Paulo");
    assert_eq!(loc.source, LocSource::Ip);
    assert_eq!(http.asked().len(), 1);
}

#[test]
fn ip_falls_back_to_second_service() {
    let dir = tempfile::tempdir().unwrap();
    let http = Fake::new(&[(IP_SERVICES[1], fixture("ip-api.json"))]);
    let net = Net::new(http.clone(), dir.path().to_path_buf(), 1 << 20);
    let loc = locate_by_ip(&net, &AtomicBool::new(false)).unwrap();
    assert_eq!(loc.city, "Curitiba");
    assert!((loc.lat + 25.4284).abs() < 1e-6);
    assert_eq!(loc.source, LocSource::Ip);
    assert_eq!(http.asked().len(), 2, "ipwho.is first, then ip-api.com");
    // A first service that answers nonsense (a captive portal) counts as
    // failed too.
    let http = Fake::new(&[
        (IP_SERVICES[0], b"<html>login</html>".to_vec()),
        (IP_SERVICES[1], fixture("ip-api.json")),
    ]);
    let net = Net::new(http, dir.path().to_path_buf(), 1 << 20);
    assert_eq!(
        locate_by_ip(&net, &AtomicBool::new(false)).unwrap().city,
        "Curitiba"
    );
    // Both down: an error, no panic.
    let net = Net::new(Fake::new(&[]), dir.path().to_path_buf(), 1 << 20);
    assert!(locate_by_ip(&net, &AtomicBool::new(false)).is_err());
}

#[test]
fn ip_answers_without_a_usable_place_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [
        &br#"{"success":false,"message":"reserved range"}"#[..],
        br#"{"success":true,"city":"X","latitude":95.0,"longitude":10.0}"#,
        br#"{"success":true,"city":"","latitude":1.0,"longitude":10.0}"#,
    ] {
        let http = Fake::new(&[(IP_SERVICES[0], bad.to_vec())]);
        let net = Net::new(http, dir.path().to_path_buf(), 1 << 20);
        assert!(locate_by_ip(&net, &AtomicBool::new(false)).is_err());
    }
    // Control characters never reach the screen.
    let http = Fake::new(&[(
        IP_SERVICES[0],
        br#"{"success":true,"city":"Belo\u0007 Horizonte\n","latitude":1.0,"longitude":2.0}"#
            .to_vec(),
    )]);
    let net = Net::new(http, dir.path().to_path_buf(), 1 << 20);
    assert_eq!(
        locate_by_ip(&net, &AtomicBool::new(false)).unwrap().city,
        "Belo Horizonte"
    );
}

#[test]
fn open_meteo_parse_fixture() {
    let n = parse_now(&fixture("open-meteo.json")).expect("parsed");
    assert_eq!(n.temp_c, 27);
    assert_eq!(n.code, 2);
    assert_eq!(n.hi, 29);
    assert_eq!(n.lo, 18);
    // Four hours from the current one (14:00), as KPlayer picks them.
    let hours: Vec<(u8, u8, i16)> = n.hours.iter().map(|h| (h.hour, h.code, h.temp_c)).collect();
    assert_eq!(
        hours,
        [(14, 2, 27), (15, 3, 29), (16, 61, 29), (17, 95, 27)]
    );
    assert!(parse_now(b"not json").is_none());
    assert!(parse_now(b"{}").is_none());
}

#[test]
fn forecast_asks_only_what_is_shown_and_caches_30_min() {
    let url = forecast_url(&bh());
    assert!(url.starts_with("https://api.open-meteo.com/v1/forecast?"));
    assert!(url.contains("latitude=-19.9200&longitude=-43.9400"));
    assert!(url.contains("current=temperature_2m,weather_code"));
    assert!(url.contains("hourly=temperature_2m,weather_code"));
    assert!(url.contains("daily=temperature_2m_max,temperature_2m_min"));
    assert!(url.contains("timezone=auto"));
    // The city's name never leaves the console.
    assert!(!url.contains("Belo"));
    let dir = tempfile::tempdir().unwrap();
    let http = Fake::new(&[("https://api.open-meteo.com/", fixture("open-meteo.json"))]);
    let net = Net::new(http.clone(), dir.path().to_path_buf(), 1 << 20);
    let cancel = AtomicBool::new(false);
    assert_eq!(now(&net, &bh(), &cancel).unwrap().temp_c, 27);
    assert_eq!(now(&net, &bh(), &cancel).unwrap().temp_c, 27);
    assert_eq!(
        http.asked().len(),
        1,
        "the second within 30 min is the cache's"
    );
    // Offline later: the cached copy, never an error.
    let net = Net::new(Fake::new(&[]), dir.path().to_path_buf(), 1 << 20);
    assert_eq!(now(&net, &bh(), &cancel).unwrap().hi, 29);
}

#[test]
fn wmo_codes_map_to_groups() {
    assert_eq!(condition_key(0), "player.weather.wmo_clear");
    assert_eq!(condition_key(1), "player.weather.wmo_partly");
    assert_eq!(condition_key(2), "player.weather.wmo_partly");
    assert_eq!(condition_key(3), "player.weather.wmo_cloudy");
    assert_eq!(condition_key(45), "player.weather.wmo_fog");
    assert_eq!(condition_key(53), "player.weather.wmo_drizzle");
    assert_eq!(condition_key(61), "player.weather.wmo_rain");
    assert_eq!(condition_key(81), "player.weather.wmo_rain");
    assert_eq!(condition_key(73), "player.weather.wmo_snow");
    assert_eq!(condition_key(95), "player.weather.wmo_storm");
    assert_eq!(condition_key(99), "player.weather.wmo_storm");
    assert_eq!(condition_key(255), "player.weather.wmo_unknown");
    assert_eq!(condition_key(42), "player.weather.wmo_unknown");
    // Every group has its text in every language.
    for lang in ["en", "pt_BR", "es", "ru", "de", "zh_CN"] {
        let i18n = archr_ui::i18n::I18n::load(Path::new("/nonexistent"), Some(lang), None);
        for code in 0..=255u8 {
            let key = condition_key(code);
            assert_ne!(i18n.text(key), key, "{lang}: {key}");
        }
    }
}

#[test]
fn store_round_trip_and_clear() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sub/weather.json");
    assert_eq!(WeatherStore::load(&file), WeatherStore::default());
    let store = WeatherStore {
        location: Some(bh()),
        in_status_bar: true,
    };
    store.save(&file).unwrap();
    assert_eq!(WeatherStore::load(&file), store);
    assert_eq!(store.status_city(), Some("Belo Horizonte"));
    // Clearing forgets the place, keeps the switch; the city leaves the bar.
    let mut cleared = store.clone();
    cleared.clear();
    cleared.save(&file).unwrap();
    let back = WeatherStore::load(&file);
    assert!(back.location.is_none());
    assert!(back.in_status_bar);
    assert_eq!(back.status_city(), None);
    // Switch off: no city in the bar even with a place.
    let off = WeatherStore {
        location: Some(bh()),
        in_status_bar: false,
    };
    assert_eq!(off.status_city(), None);
    // A truncated or hand-broken file reads as empty, never a panic.
    std::fs::write(&file, b"{\"location\":{\"city\":").unwrap();
    assert_eq!(WeatherStore::load(&file), WeatherStore::default());
    std::fs::write(
        &file,
        br#"{"location":{"city":"X","lat":200.0,"lon":0.0,"tz":"","source":"ip"},"in_status_bar":true}"#,
    )
    .unwrap();
    assert!(
        WeatherStore::load(&file).location.is_none(),
        "lat out of range"
    );
}

#[test]
fn full_parse_fixture() {
    let f = parse_full(&fixture("full.json")).expect("parsed");
    assert_eq!(f.now.temp_c, 27);
    assert_eq!(f.now.code, 2);
    assert_eq!(f.feels_c, 29);
    assert_eq!(f.humidity, 62);
    assert_eq!(f.wind_kmh, 12);
    assert_eq!(f.pressure_hpa, 1014);
    assert!((f.uv - 7.2).abs() < 1e-6);
    assert_eq!(uv_key(f.uv), "player.weather.uv_high");
    assert_eq!(f.sunrise, (5, 17));
    assert_eq!(f.sunset, (18, 38));
    // Six hours from the current one (14 h), the first being "Agora".
    let hours: Vec<(u8, u8)> = f.hours.iter().map(|h| (h.hour, h.code)).collect();
    assert_eq!(
        hours,
        [(14, 2), (15, 2), (16, 2), (17, 61), (18, 61), (19, 61)]
    );
    // Five days: 2026-12-10 is a Thursday (0 = Sunday).
    let days: Vec<(u8, u8, i16, i16)> = f
        .days
        .iter()
        .map(|d| (d.weekday, d.code, d.lo, d.hi))
        .collect();
    assert_eq!(
        days,
        [
            (4, 2, 18, 29),
            (5, 61, 17, 25),
            (6, 61, 16, 23),
            (0, 2, 17, 27),
            (1, 0, 18, 30)
        ]
    );
    assert_eq!(f.now.hi, 29);
    assert_eq!(f.now.lo, 18);
    assert!(parse_full(b"not json").is_none());
    assert!(parse_full(b"{}").is_none());
    // A day short of five is not a forecast.
    let mut v: serde_json::Value = serde_json::from_slice(&fixture("full.json")).unwrap();
    for k in [
        "time",
        "weather_code",
        "temperature_2m_max",
        "temperature_2m_min",
        "sunrise",
        "sunset",
    ] {
        v["daily"][k].as_array_mut().unwrap().truncate(4);
    }
    assert!(parse_full(v.to_string().as_bytes()).is_none());
}

#[test]
fn uv_bands_are_the_whos() {
    for (uv, key) in [
        (0.0, "low"),
        (2.9, "low"),
        (3.0, "moderate"),
        (5.4, "moderate"),
        (6.0, "high"),
        (7.9, "high"),
        (8.0, "very_high"),
        (10.9, "very_high"),
        (11.0, "extreme"),
        (15.0, "extreme"),
    ] {
        assert_eq!(uv_key(uv), format!("player.weather.uv_{key}"), "{uv}");
    }
    for lang in ["en", "pt_BR", "es", "ru", "de", "zh_CN"] {
        let i18n = archr_ui::i18n::I18n::load(Path::new("/nonexistent"), Some(lang), None);
        for uv in [0.0, 3.0, 6.0, 8.0, 11.0] {
            assert_ne!(i18n.text(uv_key(uv)), uv_key(uv), "{lang}: {uv}");
        }
    }
}

#[test]
fn full_url_asks_the_brief_fields() {
    let url = full_url(&bh());
    assert!(url.starts_with("https://api.open-meteo.com/v1/forecast?"));
    assert!(url.contains("latitude=-19.92&longitude=-43.94"), "{url}");
    assert!(url.contains(
        "current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,surface_pressure,weather_code,uv_index"
    ));
    assert!(url.contains("hourly=temperature_2m,weather_code"));
    assert!(url.contains("daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset"));
    assert!(url.contains("timezone=auto"));
    assert!(url.contains("forecast_days=7"));
    assert!(!url.contains("Belo"));
    assert_eq!(FULL_TTL.as_secs(), 600);
}

#[test]
fn now_url_unchanged() {
    // The home's request is plan 3's, byte for byte.
    assert_eq!(
        forecast_url(&bh()),
        "https://api.open-meteo.com/v1/forecast?latitude=-19.9200&longitude=-43.9400\
         &current=temperature_2m,weather_code\
         &hourly=temperature_2m,weather_code\
         &daily=temperature_2m_max,temperature_2m_min\
         &timezone=auto&forecast_days=2"
    );
}

#[test]
fn full_caches_10_min_refresh_asks_and_offline_serves_the_old() {
    let dir = tempfile::tempdir().unwrap();
    let http = Fake::new(&[("https://api.open-meteo.com/", fixture("full.json"))]);
    let net = Net::new(http.clone(), dir.path().to_path_buf(), 1 << 20);
    let cancel = AtomicBool::new(false);
    assert_eq!(full(&net, &bh(), false, &cancel).unwrap().humidity, 62);
    assert_eq!(full(&net, &bh(), false, &cancel).unwrap().humidity, 62);
    assert_eq!(http.asked().len(), 1);
    full(&net, &bh(), true, &cancel).unwrap();
    assert_eq!(http.asked().len(), 2, "refresh skips the copy");
    let net = Net::new(Fake::new(&[]), dir.path().to_path_buf(), 1 << 20);
    assert_eq!(full(&net, &bh(), true, &cancel).unwrap().pressure_hpa, 1014);
    // Nothing kept and no network: an error.
    let net = Net::new(
        Fake::new(&[]),
        tempfile::tempdir().unwrap().path().into(),
        1 << 20,
    );
    assert!(full(&net, &bh(), false, &cancel).is_err());
}

#[test]
fn search_parse_and_cap_8() {
    let dir = tempfile::tempdir().unwrap();
    let http = Fake::new(&[(
        "https://geocoding-api.open-meteo.com/",
        fixture("geocode.json"),
    )]);
    let net = Net::new(http.clone(), dir.path().to_path_buf(), 1 << 20);
    let places = search(&net, "belo", "pt_BR", &AtomicBool::new(false)).unwrap();
    assert_eq!(SEARCH_RESULTS, 8);
    assert_eq!(places.len(), 8, "ten came, eight stay");
    assert_eq!(places[0].name, "Belo Horizonte");
    assert_eq!(places[0].admin, "Minas Gerais");
    assert_eq!(places[0].country, "Brasil");
    assert!((places[0].lat + 19.92).abs() < 1e-6);
    assert_eq!(places[0].tz, "America/Sao_Paulo");
    // A place with no state has an empty admin.
    assert_eq!(places[5].admin, "");
    let asked = http.asked();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("name=belo"), "{}", asked[0]);
    assert!(asked[0].contains("count=8"));
    assert!(asked[0].contains("language=pt"), "{}", asked[0]);
    assert!(!asked[0].contains("language=pt_"));
    // The system's language, not the place's.
    search(&net, "belo", "zh_CN", &AtomicBool::new(false)).unwrap();
    assert!(http.asked()[1].contains("language=zh"));
    // A name with spaces and accents is escaped.
    search(&net, "São Paulo", "en", &AtomicBool::new(false)).unwrap();
    let url = &http.asked()[2];
    assert!(
        url.contains("name=S%C3%A3o%20Paulo") || url.contains("name=S%C3%A3o+Paulo"),
        "{url}"
    );
    // No answer, no results: both are empty or an error, never a panic.
    let net = Net::new(
        Fake::new(&[(
            "https://geocoding-api.open-meteo.com/",
            br#"{"generationtime_ms":0.2}"#.to_vec(),
        )]),
        dir.path().to_path_buf(),
        1 << 20,
    );
    assert!(search(&net, "zzzz", "en", &AtomicBool::new(false))
        .unwrap()
        .is_empty());
}

#[test]
fn search_empty_query_no_request() {
    let dir = tempfile::tempdir().unwrap();
    let http = Fake::new(&[(
        "https://geocoding-api.open-meteo.com/",
        fixture("geocode.json"),
    )]);
    let net = Net::new(http.clone(), dir.path().to_path_buf(), 1 << 20);
    for q in ["", "   ", "\t"] {
        assert!(search(&net, q, "en", &AtomicBool::new(false))
            .unwrap()
            .is_empty());
    }
    assert!(http.asked().is_empty());
}
