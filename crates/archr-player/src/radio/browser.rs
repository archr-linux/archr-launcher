//! The Radio Browser directory (https://www.radio-browser.info, public):
//! the regional, Top, Pop, Rock and News tabs (F081, F082, F159), the
//! click count (F083) and the host failover (F084), as KPlayer's
//! `radio.h` (`radio_http_get`, `radio_path_for_filter`,
//! `radio_parse_stations`), over HTTPS and through [`Net`]'s cache, which
//! also gives the lists back on start (F090: KPlayer wrote
//! `radio-cache.tsv` and never read it).
use super::{clean_text, stream_url, RadioTab, Station, MAX_STATIONS};
use crate::net::Net;
use archr_scraper::NetError;
use serde::Deserialize;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The directory's servers, tried in this order (F084).
pub const HOSTS: [&str; 4] = [
    "all.api.radio-browser.info",
    "de1.api.radio-browser.info",
    "de2.api.radio-browser.info",
    "at1.api.radio-browser.info",
];
/// The largest list answer (F084).
pub const LIST_LIMIT: u64 = 512 * 1024;
/// A list younger than this is used without the network.
pub const LIST_TTL: Duration = Duration::from_secs(60 * 60);
/// How long a host that failed is skipped.
pub const HOST_SKIP: Duration = Duration::from_secs(10 * 60);
/// The largest click answer (a station's JSON).
const CLICK_LIMIT: u64 = 16 * 1024;

/// The regional tab's country for the system language (F081, F159):
/// KPlayer's pairs, plus zh_CN; any other language gets the US list.
pub fn region_code(lang: &str) -> &'static str {
    let base = lang.split(['_', '-', '.']).next().unwrap_or("");
    match base {
        "pt" => "BR",
        "es" => "ES",
        "ru" => "RU",
        "fr" => "FR",
        "de" => "DE",
        "zh" => "CN",
        _ => "US",
    }
}

/// The directory path of a tab; None for the user's and the favourites
/// tabs, which are not in the directory. `cc` is the regional country.
pub fn tab_path(tab: RadioTab, cc: &str) -> Option<String> {
    const RANKED: &str = "hidebroken=true&order=clickcount&reverse=true&limit=40";
    let by_tag = |tag: &str| format!("/json/stations/bytagexact/{tag}?{RANKED}");
    match tab {
        RadioTab::Regional => {
            // Only a country code goes into the path.
            let cc: String = cc
                .chars()
                .filter(char::is_ascii_alphabetic)
                .take(2)
                .collect();
            let cc = if cc.len() == 2 {
                cc.to_ascii_uppercase()
            } else {
                "US".into()
            };
            Some(format!("/json/stations/bycountrycodeexact/{cc}?{RANKED}"))
        }
        RadioTab::Top => Some("/json/stations/topclick/40?hidebroken=true".into()),
        RadioTab::Pop => Some(by_tag("pop")),
        RadioTab::Rock => Some(by_tag("rock")),
        RadioTab::News => Some(by_tag("news")),
        RadioTab::Mine | RadioTab::Favorites => None,
    }
}

/// One station as the directory sends it; anything may be missing.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Raw {
    stationuuid: Option<String>,
    name: Option<String>,
    url: Option<String>,
    url_resolved: Option<String>,
    tags: Option<String>,
    country: Option<String>,
    codec: Option<String>,
    favicon: Option<String>,
    bitrate: serde_json::Value,
}

/// The stations of a directory answer, at most [`MAX_STATIONS`]: the
/// resolved URL, else the plain one; only http(s) streams; a station
/// without a name or a playable URL is dropped alone. Anything that is not
/// a JSON array gives an empty list.
pub fn parse_stations(json: &[u8]) -> Vec<Station> {
    let Ok(items) = serde_json::from_slice::<Vec<serde_json::Value>>(json) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Raw>(v).ok())
        .filter_map(station)
        .take(MAX_STATIONS)
        .collect()
}

fn station(raw: Raw) -> Option<Station> {
    let name = clean_text(raw.name.as_deref().unwrap_or(""));
    let url = raw
        .url_resolved
        .as_deref()
        .and_then(stream_url)
        .or_else(|| raw.url.as_deref().and_then(stream_url))?;
    if name.is_empty() {
        return None;
    }
    let bitrate = match &raw.bitrate {
        serde_json::Value::Number(n) => n.as_u64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    Some(Station {
        uuid: raw.stationuuid.filter(|u| valid_uuid(u)),
        name,
        url,
        tags: clean_text(raw.tags.as_deref().unwrap_or("")),
        country: clean_text(raw.country.as_deref().unwrap_or("")),
        codec: clean_text(raw.codec.as_deref().unwrap_or("")),
        bitrate: bitrate.and_then(|b| u32::try_from(b).ok()).unwrap_or(0),
        favicon: raw.favicon.as_deref().and_then(stream_url),
    })
}

/// A directory station id: what may go into `/json/url/<uuid>`.
fn valid_uuid(uuid: &str) -> bool {
    (1..=47).contains(&uuid.len()) && uuid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// A JSON array, as the directory answers (a captive portal's HTML is not).
fn is_list(body: &[u8]) -> bool {
    body.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'[')
        && serde_json::from_slice::<serde::de::IgnoredAny>(body).is_ok()
}

fn url(host: &str, path: &str) -> String {
    format!("https://{host}{path}")
}

/// The hosts to try, in order: those not skipped, or all of them when
/// every one failed lately (a Wi-Fi blip must not silence the radio for
/// [`HOST_SKIP`]).
fn hosts(net: &Net) -> Vec<&'static str> {
    let up: Vec<&'static str> = HOSTS
        .iter()
        .copied()
        .filter(|h| !net.host_down(h))
        .collect();
    if up.is_empty() {
        HOSTS.to_vec()
    } else {
        up
    }
}

/// A directory tab's list and whether it is an older copy (the network
/// failed: the screen says "usando cache"). Blocking: call it on
/// [`crate::net::Jobs`]. A copy younger than [`LIST_TTL`] from any host
/// is used without the network unless `refresh` (Y); else the hosts are
/// tried in order, a failed one skipped for [`HOST_SKIP`]; with every
/// host failing, the youngest cached copy comes back stale. Err when
/// cancelled, for the tabs that are not in the directory, and when there
/// is neither an answer nor a copy.
pub fn fetch_tab(
    net: &Net,
    tab: RadioTab,
    cc: &str,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<(Vec<Station>, bool), String> {
    let path = tab_path(tab, cc).ok_or("not a directory tab")?;
    if !refresh {
        if let Some((body, age)) = youngest_copy(net, &path) {
            if age < LIST_TTL {
                return Ok((parse_stations(&body), false));
            }
        }
    }
    for host in hosts(net) {
        match net.get_valid(
            &url(host, &path),
            LIST_TTL,
            LIST_LIMIT,
            true,
            cancel,
            &is_list,
        ) {
            Ok(fresh) if !fresh.stale => return Ok((parse_stations(&fresh.body), false)),
            Err(NetError::Cancelled) => return Err("cancelled".into()),
            // A failure, or this host's older copy: the next host.
            Ok(_) | Err(_) => {
                log::info!("Archer Player: radio directory {host} failed");
                net.host_failed(host, HOST_SKIP);
            }
        }
    }
    match youngest_copy(net, &path) {
        Some((body, _)) => Ok((parse_stations(&body), true)),
        None => Err("radio directory unreachable".into()),
    }
}

/// A directory tab's list as last fetched, whatever its age, without the
/// network: what the screen shows at once on start (F090).
pub fn cached_tab(net: &Net, tab: RadioTab, cc: &str) -> Option<Vec<Station>> {
    let path = tab_path(tab, cc)?;
    youngest_copy(net, &path).map(|(body, _)| parse_stations(&body))
}

/// The youngest valid copy of `path` any host gave.
fn youngest_copy(net: &Net, path: &str) -> Option<(Vec<u8>, Duration)> {
    HOSTS
        .iter()
        .filter_map(|h| net.cached(&url(h, path), LIST_LIMIT))
        .filter(|c| is_list(&c.body))
        .min_by_key(|c| c.age)
        .map(|c| (c.body, c.age))
}

/// Counts a play of the station `uuid` in the directory
/// (`/json/url/<uuid>`, F083), on the first host that answers; the answer
/// is not used nor kept. Blocking: call it on [`crate::net::Jobs`].
pub fn click(net: &Net, uuid: &str) {
    if !valid_uuid(uuid) {
        return;
    }
    let cancel = AtomicBool::new(false);
    for host in hosts(net) {
        match net.get_fresh(
            &url(host, &format!("/json/url/{uuid}")),
            CLICK_LIMIT,
            &cancel,
        ) {
            Ok(_) => return,
            Err(_) => net.host_failed(host, HOST_SKIP),
        }
    }
}
