//! Weather: where the console is (F114) and what the sky does there now
//! (F113, the part the home S06, the screensaver S17 and Options › Clima
//! S10f show). The weather app S15 (six hours, five days, city search) is
//! phase 6 and builds on this module.
//!
//! The place comes from the user's choice only: an IP lookup they ask
//! for (ipwho.is, then ip-api.com, as KPlayer's `weather_fetch.py`) or a
//! city they pick. Nothing is sent but the requests themselves; the
//! forecast request carries only the coordinates, rounded to 4 places as
//! KPlayer's. No service needs a key.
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
