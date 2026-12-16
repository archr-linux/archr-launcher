//! Weather: where the console is (F114) and what the sky does there now
//! (F113, the part the home S06, the screensaver S17 and Options › Clima
//! S10f show) and the weather app's data (S15).
//!
//! The place comes from the user's choice only: an IP lookup they ask
//! for (ipwho.is, then ip-api.com, as KPlayer's `weather_fetch.py`) or a
//! city they pick. Nothing is sent but the requests themselves; the
//! forecast request carries only the coordinates, rounded to 4 places as
//! KPlayer's (2 places for the weather app's full forecast). No service
//! needs a key. The weather app (S15: six hours, five days, the city
//! search) is at the end of this file.
//!
//! Every call goes through [`Net`] and runs on a worker thread, never on
//! the render thread.
use crate::net::Net;
use crate::radio::clean_text;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

/// The saved place and the status bar switch (KPlayer's `weather.cfg`).
pub const WEATHER_PATH: &str = "/storage/.config/arch-player/weather.json";
/// The IP lookups, tried in order (KPlayer's `detect_ip_location`):
/// ipwho.is over HTTPS, then ip-api.com, whose free service is HTTP only.
pub const IP_SERVICES: [&str; 2] = [
    "https://ipwho.is/",
    "http://ip-api.com/json/?fields=status,city,lat,lon,timezone",
];
/// The largest IP lookup answer read.
pub const IP_LIMIT: u64 = 16 * 1024;
/// The largest forecast answer read (two days of hours: about 3 KB).
pub const FORECAST_LIMIT: u64 = 256 * 1024;
/// A forecast younger than this is used without the network.
pub const FORECAST_TTL: Duration = Duration::from_secs(30 * 60);
/// The largest `weather.json` read back.
pub const STORE_LIMIT: u64 = 16 * 1024;
/// The longest city or time zone name kept.
pub const NAME_MAX: usize = 64;

/// How the place was chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocSource {
    Ip,
    Manual,
}

/// A place for the forecast.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Location {
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    /// IANA time zone (`America/Sao_Paulo`); empty when unknown.
    #[serde(default)]
    pub tz: String,
    pub source: LocSource,
}

impl Location {
    /// Coordinates on Earth and a name to show.
    fn valid(&self) -> bool {
        !self.city.is_empty()
            && self.lat.is_finite()
            && self.lon.is_finite()
            && (-90.0..=90.0).contains(&self.lat)
            && (-180.0..=180.0).contains(&self.lon)
    }

    /// The names cleaned and cut; None when not [`Location::valid`].
    fn checked(mut self) -> Option<Self> {
        self.city = short(&clean_text(&self.city));
        self.tz = short(&clean_text(&self.tz));
        self.valid().then_some(self)
    }
}

fn short(text: &str) -> String {
    text.chars().take(NAME_MAX).collect()
}

/// One hour of the forecast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hour {
    /// 0-23, local time at the place.
    pub hour: u8,
    /// WMO weather code (255: unknown).
    pub code: u8,
    pub temp_c: i16,
}

/// The conditions now, today's extremes and the next four hours.
#[derive(Clone, PartialEq, Debug)]
pub struct Now {
    pub temp_c: i16,
    pub code: u8,
    pub hi: i16,
    pub lo: i16,
    /// From the current hour on (KPlayer's `HR` lines).
    pub hours: [Hour; 4],
    /// When the forecast was fetched.
    pub at: SystemTime,
}

/// The conditions of a place, as the home fetched them (`Cx::forecast`):
/// shown only while that place is still the saved one.
#[derive(Clone, PartialEq, Debug)]
pub struct Forecast {
    pub place: Location,
    pub now: Now,
}

/// `weather.json` (F114, F116).
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct WeatherStore {
    #[serde(default)]
    pub location: Option<Location>,
    /// The city before the clock in the top bar (F116; off as KPlayer's).
    #[serde(default)]
    pub in_status_bar: bool,
}

impl WeatherStore {
    /// The file, or nothing saved when it is missing, too big or broken;
    /// a place off the Earth is dropped.
    pub fn load(p: &Path) -> Self {
        let read = fs::File::open(p).and_then(|f| {
            let mut text = Vec::new();
            io::Read::read_to_end(&mut io::Read::take(f, STORE_LIMIT + 1), &mut text)?;
            Ok(text)
        });
        let Ok(text) = read else {
            return Self::default();
        };
        if text.len() as u64 > STORE_LIMIT {
            log::warn!("Archer Player: {} too big, ignored", p.display());
            return Self::default();
        }
        match serde_json::from_slice::<WeatherStore>(&text) {
            Ok(mut store) => {
                store.location = store.location.and_then(Location::checked);
                store
            }
            Err(e) => {
                log::warn!("Archer Player: {}: {e}", p.display());
                Self::default()
            }
        }
    }

    /// Writes the file (a temp file renamed over the old one).
    pub fn save(&self, p: &Path) -> io::Result<()> {
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let write = || -> io::Result<()> {
            let mut out = fs::File::create(&tmp)?;
            let text = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
            out.write_all(&text)?;
            out.write_all(b"\n")?;
            out.sync_all()
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        fs::rename(&tmp, p)
    }

    /// "Limpar localização salva": the place goes, the switch stays.
    pub fn clear(&mut self) {
        self.location = None;
    }

    /// The city the top bar shows: only with the switch on and a place.
    pub fn status_city(&self) -> Option<&str> {
        self.location
            .as_ref()
            .filter(|_| self.in_status_bar)
            .map(|l| l.city.as_str())
    }
}

/// ipwho.is's answer.
#[derive(Deserialize)]
struct Ipwho {
    #[serde(default)]
    success: Option<bool>,
    #[serde(default)]
    city: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    timezone: Option<IpwhoZone>,
}

#[derive(Deserialize)]
struct IpwhoZone {
    #[serde(default)]
    id: String,
}

/// ip-api.com's answer.
#[derive(Deserialize)]
struct IpApi {
    status: String,
    #[serde(default)]
    city: String,
    lat: f64,
    lon: f64,
    #[serde(default)]
    timezone: String,
}

fn parse_ipwho(body: &[u8]) -> Option<Location> {
    let a: Ipwho = serde_json::from_slice(body).ok()?;
    if a.success == Some(false) {
        return None;
    }
    Location {
        city: a.city,
        lat: a.latitude,
        lon: a.longitude,
        tz: a.timezone.map(|z| z.id).unwrap_or_default(),
        source: LocSource::Ip,
    }
    .checked()
}

fn parse_ip_api(body: &[u8]) -> Option<Location> {
    let a: IpApi = serde_json::from_slice(body).ok()?;
    if a.status != "success" {
        return None;
    }
    Location {
        city: a.city,
        lat: a.lat,
        lon: a.lon,
        tz: a.timezone,
        source: LocSource::Ip,
    }
    .checked()
}

/// An IP lookup answer read as a place.
type Parse = fn(&[u8]) -> Option<Location>;

/// F114: where the console's IP is, from ipwho.is or, when it fails or
/// answers nothing usable, ip-api.com. Never cached: the user asks for it.
pub fn locate_by_ip(net: &Net, cancel: &AtomicBool) -> Result<Location, String> {
    let parsers: [Parse; 2] = [parse_ipwho, parse_ip_api];
    for (url, parse) in IP_SERVICES.iter().zip(parsers) {
        match net.get_fresh(url, IP_LIMIT, cancel) {
            Ok(body) => match parse(&body) {
                Some(loc) => return Ok(loc),
                None => log::info!("Archer Player: IP location: no usable answer"),
            },
            Err(archr_scraper::NetError::Cancelled) => return Err("cancelled".into()),
            Err(e) => log::info!("Archer Player: IP location: {e:?}"),
        }
    }
    Err("no IP location service answered".into())
}

/// The forecast request for `at`: only what is shown (F113 subset).
pub fn forecast_url(at: &Location) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,weather_code\
         &hourly=temperature_2m,weather_code\
         &daily=temperature_2m_max,temperature_2m_min\
         &timezone=auto&forecast_days=2",
        at.lat, at.lon
    )
}

#[derive(Deserialize)]
struct OpenMeteo {
    current: Current,
    hourly: Hourly,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    time: String,
    temperature_2m: f64,
    weather_code: f64,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    weather_code: Vec<Option<f64>>,
}

#[derive(Deserialize)]
struct Daily {
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
}

fn degrees(v: f64) -> Option<i16> {
    (v.is_finite() && v.abs() < 200.).then(|| v.round() as i16)
}

fn wmo(v: f64) -> u8 {
    if v.is_finite() && (0.0..255.0).contains(&v) {
        v as u8
    } else {
        255
    }
}

/// Open-Meteo's answer as [`Now`] (`at` = now); None when anything shown
/// is missing.
pub fn parse_now(body: &[u8]) -> Option<Now> {
    let f: OpenMeteo = serde_json::from_slice(body).ok()?;
    let temp_c = degrees(f.current.temperature_2m)?;
    let code = wmo(f.current.weather_code);
    let hi = degrees((*f.daily.temperature_2m_max.first()?)?)?;
    let lo = degrees((*f.daily.temperature_2m_min.first()?)?)?;
    // The first slot of the current hour or later ("2026-12-10T14").
    let current = f.current.time.get(..13)?;
    let start = f
        .hourly
        .time
        .iter()
        .position(|t| t.get(..13).is_some_and(|h| h >= current))?;
    let mut hours = [Hour {
        hour: 0,
        code: 255,
        temp_c: 0,
    }; 4];
    for (n, slot) in hours.iter_mut().enumerate() {
        let i = start + n;
        let time = f.hourly.time.get(i)?;
        slot.hour = time.get(11..13)?.parse().ok().filter(|h| *h < 24)?;
        slot.temp_c = degrees(f.hourly.temperature_2m.get(i).copied().flatten()?)?;
        slot.code = f
            .hourly
            .weather_code
            .get(i)
            .copied()
            .flatten()
            .map_or(255, wmo);
    }
    Some(Now {
        temp_c,
        code,
        hi,
        lo,
        hours,
        at: SystemTime::now(),
    })
}

/// F113: the conditions at `at`, from the cache when younger than
/// [`FORECAST_TTL`], an older copy when the network fails.
pub fn now(net: &Net, at: &Location, cancel: &AtomicBool) -> Result<Now, String> {
    let fetched = net
        .get_valid(
            &forecast_url(at),
            FORECAST_TTL,
            FORECAST_LIMIT,
            false,
            cancel,
            &|body| parse_now(body).is_some(),
        )
        .map_err(|e| format!("forecast: {e:?}"))?;
    let mut n = parse_now(&fetched.body).ok_or("forecast: unreadable")?;
    n.at = SystemTime::now()
        .checked_sub(fetched.age)
        .unwrap_or(SystemTime::UNIX_EPOCH);
    Ok(n)
}

/// F113: a WMO weather code's group, as a catalog key
/// (`player.weather.wmo_<group>`).
pub fn condition_key(code: u8) -> &'static str {
    match code {
        0 => "player.weather.wmo_clear",
        1 | 2 => "player.weather.wmo_partly",
        3 => "player.weather.wmo_cloudy",
        45 | 48 => "player.weather.wmo_fog",
        51..=57 => "player.weather.wmo_drizzle",
        61..=67 | 80..=82 => "player.weather.wmo_rain",
        71..=77 | 85 | 86 => "player.weather.wmo_snow",
        95..=99 => "player.weather.wmo_storm",
        _ => "player.weather.wmo_unknown",
    }
}

// ---------- the weather app (S15; F113, F114) ----------

/// The weather app's forecast is used without the network for this long
/// (KPlayer's 10 minutes).
pub const FULL_TTL: Duration = Duration::from_secs(10 * 60);
/// The most cities one search shows.
pub const SEARCH_RESULTS: usize = 8;
/// The largest full forecast read (seven days of hours: about 12 KB).
pub const FULL_LIMIT: u64 = 512 * 1024;
/// The largest city search answer read.
pub const SEARCH_LIMIT: u64 = 128 * 1024;
/// The longest search the geocoder is asked.
pub const QUERY_MAX: usize = 64;

/// One day of the forecast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Day {
    /// 0 = Sunday.
    pub weekday: u8,
    pub code: u8,
    pub lo: i16,
    pub hi: i16,
}

/// Everything S15c shows.
#[derive(Clone, PartialEq, Debug)]
pub struct Full {
    pub now: Now,
    pub feels_c: i16,
    pub humidity: u8,
    pub wind_kmh: u16,
    pub pressure_hpa: u16,
    pub uv: f32,
    /// Local time at the place: (hour, minute).
    pub sunrise: (u8, u8),
    pub sunset: (u8, u8),
    /// From the current hour on.
    pub hours: [Hour; 6],
    /// Today and the next four.
    pub days: [Day; 5],
}

/// A city the search found.
#[derive(Clone, PartialEq, Debug)]
pub struct Place {
    pub name: String,
    /// The state or region; empty when the geocoder gave none.
    pub admin: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
    pub tz: String,
}

impl Place {
    /// "Minas Gerais, Brasil" (the parts there are).
    pub fn line(&self) -> String {
        match (self.admin.is_empty(), self.country.is_empty()) {
            (false, false) => format!("{}, {}", self.admin, self.country),
            (false, true) => self.admin.clone(),
            (true, _) => self.country.clone(),
        }
    }

    /// The place as the saved one (F114, chosen by hand).
    pub fn location(&self) -> Option<Location> {
        Location {
            city: self.name.clone(),
            lat: self.lat,
            lon: self.lon,
            tz: self.tz.clone(),
            source: LocSource::Manual,
        }
        .checked()
    }
}

/// The full forecast request for `at`: the home's fields and what S15c
/// adds, seven days, the coordinates to 2 places (about a kilometre).
pub fn full_url(at: &Location) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,\
         surface_pressure,weather_code,uv_index\
         &hourly=temperature_2m,weather_code\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset\
         &timezone=auto&forecast_days=7",
        at.lat, at.lon
    )
}

#[derive(Deserialize)]
struct FullAnswer {
    current: FullCurrent,
    hourly: Hourly,
    daily: FullDaily,
}

#[derive(Deserialize)]
struct FullCurrent {
    time: String,
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: f64,
    wind_speed_10m: f64,
    surface_pressure: f64,
    weather_code: f64,
    uv_index: f64,
}

#[derive(Deserialize)]
struct FullDaily {
    time: Vec<String>,
    weather_code: Vec<Option<f64>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    sunrise: Vec<String>,
    sunset: Vec<String>,
}

/// "2026-12-10T05:17" as (5, 17).
fn clock(stamp: &str) -> Option<(u8, u8)> {
    let h: u8 = stamp.get(11..13)?.parse().ok()?;
    let m: u8 = stamp.get(14..16)?.parse().ok()?;
    (h < 24 && m < 60).then_some((h, m))
}

/// The weekday (0 = Sunday) of "2026-12-10..." (Sakamoto's method).
fn weekday(stamp: &str) -> Option<u8> {
    let y: i32 = stamp.get(0..4)?.parse().ok()?;
    let m: usize = stamp.get(5..7)?.parse().ok()?;
    let d: i32 = stamp.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(1900..=2200).contains(&y) {
        return None;
    }
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    Some(((y + y / 4 - y / 100 + y / 400 + T[m - 1] + d).rem_euclid(7)) as u8)
}

fn whole(v: f64, max: f64) -> Option<f64> {
    (v.is_finite() && (0.0..=max).contains(&v)).then(|| v.round())
}

/// Open-Meteo's full answer; None when anything shown is missing.
pub fn parse_full(body: &[u8]) -> Option<Full> {
    let f: FullAnswer = serde_json::from_slice(body).ok()?;
    let c = &f.current;
    let temp_c = degrees(c.temperature_2m)?;
    let feels_c = degrees(c.apparent_temperature)?;
    let humidity = whole(c.relative_humidity_2m, 100.)? as u8;
    let wind_kmh = whole(c.wind_speed_10m, 999.)? as u16;
    let pressure_hpa = whole(c.surface_pressure, 1200.)? as u16;
    if !(c.uv_index.is_finite() && (0.0..=30.0).contains(&c.uv_index)) {
        return None;
    }
    let uv = c.uv_index as f32;
    let code = wmo(c.weather_code);
    let slot = |i: usize| -> Option<Hour> {
        let time = f.hourly.time.get(i)?;
        Some(Hour {
            hour: time.get(11..13)?.parse().ok().filter(|h| *h < 24)?,
            temp_c: degrees(f.hourly.temperature_2m.get(i).copied().flatten()?)?,
            code: f
                .hourly
                .weather_code
                .get(i)
                .copied()
                .flatten()
                .map_or(255, wmo),
        })
    };
    let current = c.time.get(..13)?;
    let start = f
        .hourly
        .time
        .iter()
        .position(|t| t.get(..13).is_some_and(|h| h >= current))?;
    let mut hours = [Hour {
        hour: 0,
        code: 255,
        temp_c: 0,
    }; 6];
    for (n, h) in hours.iter_mut().enumerate() {
        *h = slot(start + n)?;
    }
    let d = &f.daily;
    let mut days = [Day {
        weekday: 0,
        code: 255,
        lo: 0,
        hi: 0,
    }; 5];
    for (n, day) in days.iter_mut().enumerate() {
        *day = Day {
            weekday: weekday(d.time.get(n)?)?,
            code: d.weather_code.get(n).copied().flatten().map_or(255, wmo),
            lo: degrees(d.temperature_2m_min.get(n).copied().flatten()?)?,
            hi: degrees(d.temperature_2m_max.get(n).copied().flatten()?)?,
        };
    }
    let now = Now {
        temp_c,
        code,
        hi: days[0].hi,
        lo: days[0].lo,
        hours: [hours[0], hours[1], hours[2], hours[3]],
        at: SystemTime::now(),
    };
    Some(Full {
        now,
        feels_c,
        humidity,
        wind_kmh,
        pressure_hpa,
        uv,
        sunrise: clock(d.sunrise.first()?)?,
        sunset: clock(d.sunset.first()?)?,
        hours,
        days,
    })
}

/// F113: the whole forecast at `at`, from the cache when younger than
/// [`FULL_TTL`] (`refresh` asks the network anyway), an older copy when
/// the network fails.
pub fn full(net: &Net, at: &Location, refresh: bool, cancel: &AtomicBool) -> Result<Full, String> {
    full_kept(net, at, refresh, cancel).map(|(f, _)| f)
}

/// [`full`], and whether the network failed so the forecast is an older
/// copy (the screen says so).
pub fn full_kept(
    net: &Net,
    at: &Location,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<(Full, bool), String> {
    let fetched = net
        .get_valid(
            &full_url(at),
            FULL_TTL,
            FULL_LIMIT,
            refresh,
            cancel,
            &|body| parse_full(body).is_some(),
        )
        .map_err(|e| format!("forecast: {e:?}"))?;
    let mut f = parse_full(&fetched.body).ok_or("forecast: unreadable")?;
    f.now.at = SystemTime::now()
        .checked_sub(fetched.age)
        .unwrap_or(SystemTime::UNIX_EPOCH);
    Ok((f, fetched.stale))
}

/// F114: the WHO's UV bands as a catalog key.
pub fn uv_key(uv: f32) -> &'static str {
    match uv {
        v if v < 3.0 => "player.weather.uv_low",
        v if v < 6.0 => "player.weather.uv_moderate",
        v if v < 8.0 => "player.weather.uv_high",
        v if v < 11.0 => "player.weather.uv_very_high",
        _ => "player.weather.uv_extreme",
    }
}

/// `s` for a URL's query: unreserved characters stay, the rest is `%XX`.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The geocoder's language for a catalog language (`pt_BR` → `pt`).
fn geo_language(lang: &str) -> &str {
    lang.split(['_', '-']).next().unwrap_or("en")
}

/// The city search request.
pub fn search_url(query: &str, lang: &str) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count={SEARCH_RESULTS}\
         &language={}&format=json",
        encode(query),
        encode(geo_language(lang)),
    )
}

#[derive(Deserialize)]
struct Geocode {
    #[serde(default)]
    results: Vec<GeoPlace>,
}

#[derive(Deserialize)]
struct GeoPlace {
    #[serde(default)]
    name: String,
    #[serde(default)]
    admin1: String,
    #[serde(default)]
    country: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    timezone: String,
}

/// The geocoder's answer as places (at most [`SEARCH_RESULTS`]; one that
/// is not a place on Earth is left out).
pub fn parse_search(body: &[u8]) -> Option<Vec<Place>> {
    let g: Geocode = serde_json::from_slice(body).ok()?;
    Some(
        g.results
            .into_iter()
            .filter_map(|r| {
                let place = Place {
                    name: short(&clean_text(&r.name)),
                    admin: short(&clean_text(&r.admin1)),
                    country: short(&clean_text(&r.country)),
                    lat: r.latitude,
                    lon: r.longitude,
                    tz: short(&clean_text(&r.timezone)),
                };
                place.location().map(|_| place)
            })
            .take(SEARCH_RESULTS)
            .collect(),
    )
}

/// F114: the cities named like `query`, in the system's language. An
/// empty query asks nothing. Never cached: the user is typing.
pub fn search(
    net: &Net,
    query: &str,
    lang: &str,
    cancel: &AtomicBool,
) -> Result<Vec<Place>, String> {
    let query: String = query.trim().chars().take(QUERY_MAX).collect();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let body = net
        .get_fresh(&search_url(&query, lang), SEARCH_LIMIT, cancel)
        .map_err(|e| format!("search: {e:?}"))?;
    parse_search(&body).ok_or_else(|| "search: unreadable".to_owned())
}
