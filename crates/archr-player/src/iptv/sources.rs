//! The channel lists that are not the user's (F091): the built-in list of
//! broadcasters' own free streams (`oficiais.m3u`, shipped in the
//! package, reviewed each release) and the public iptv-org lists of the
//! system language's country and language, through [`Net`]'s cache: 1 h
//! fresh, the older copy when the network fails (F100), read back on
//! start. KPlayer's Saimo and Ramys sources are left out (spec).
use super::{header_epg_urls, merge, parse_m3u, Channel, Source, LIST_LIMIT};
use crate::net::Net;
use archr_scraper::NetError;
use std::fs::File;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Where the package installs the built-in list.
pub const BUILTIN_PATH: &str = "/usr/share/arch-player/iptv/oficiais.m3u";
/// The iptv-org lists (https://github.com/iptv-org/iptv, public).
pub const IPTV_ORG_BASE: &str = "https://iptv-org.github.io/iptv";
/// A list younger than this is used without the network (F100).
pub const LIST_TTL: Duration = Duration::from_secs(60 * 60);

/// Channels of several lists, merged, with the guides they name.
#[derive(Debug, Default)]
pub struct Lists {
    pub channels: Vec<Channel>,
    /// The lists' own guides (`url-tvg`), for Task 10.
    pub epg_urls: Vec<String>,
    /// Some list came from an older copy (the screen says "usando cache").
    pub stale: bool,
}

/// The built-in list's channels; none when the file is missing or over
/// [`LIST_LIMIT`].
pub fn builtin(path: &Path) -> Vec<Channel> {
    File::open(path)
        .and_then(|f| archr_io::read_bounded(&f, LIST_LIMIT))
        .map(|text| parse_m3u(&text, Source::Official))
        .unwrap_or_default()
}

/// The ISO 639-3 code iptv-org names its language lists with, for the
/// system language (KPlayer's six, plus zh_CN); any other gets English.
pub fn lang3(lang: &str) -> &'static str {
    match lang.split(['_', '-', '.']).next().unwrap_or("") {
        "pt" => "por",
        "es" => "spa",
        "ru" => "rus",
        "fr" => "fra",
        "de" => "deu",
        "zh" => "zho",
        _ => "eng",
    }
}

/// The two iptv-org lists: the country `cc` (the radio's region code,
/// `radio::region_code`) and the language `lang3`. Only letters reach
/// the paths; anything else gives the US and English lists.
pub fn iptv_org_urls(cc: &str, lang3: &str) -> [String; 2] {
    let letters = |s: &str, n: usize, or: &str| {
        let s: String = s.chars().filter(char::is_ascii_alphabetic).collect();
        if s.len() == n {
            s.to_ascii_lowercase()
        } else {
            or.to_owned()
        }
    };
    [
        format!("{IPTV_ORG_BASE}/countries/{}.m3u", letters(cc, 2, "us")),
        format!("{IPTV_ORG_BASE}/languages/{}.m3u", letters(lang3, 3, "eng")),
    ]
}

/// An answer that can be a list: its first non-blank line is `#EXTM3U`,
/// `#EXTINF` or a URL (a captive portal's HTML is not).
pub fn looks_like_m3u(body: &[u8]) -> bool {
    let start = body
        .iter()
        .take(4096)
        .position(|b| !b.is_ascii_whitespace() && !matches!(b, 0xef | 0xbb | 0xbf));
    let Some(start) = start else {
        return false;
    };
    let head = &body[start..body.len().min(start + 16)];
    let head = String::from_utf8_lossy(head).to_ascii_lowercase();
    ["#extm3u", "#extinf", "http://", "https://"]
        .iter()
        .any(|p| head.starts_with(p))
}

/// Both iptv-org lists, merged. Blocking: call it on
/// [`crate::net::Jobs`]. A copy younger than [`LIST_TTL`] is used
/// without the network unless `refresh` (Y); a list that fails comes from
/// its older copy (`stale`). Err when cancelled or when neither list
/// answered nor was kept.
pub fn fetch_public(
    net: &Net,
    cc: &str,
    lang3: &str,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Lists, String> {
    let mut bodies = Vec::new();
    let mut stale = false;
    for url in iptv_org_urls(cc, lang3) {
        match net.get_valid(&url, LIST_TTL, LIST_LIMIT, refresh, cancel, &looks_like_m3u) {
            Ok(got) => {
                stale |= got.stale;
                bodies.push(got.body);
            }
            Err(NetError::Cancelled) => return Err("cancelled".into()),
            Err(_) => log::info!("Archer Player: iptv-org list unreachable"),
        }
    }
    if bodies.is_empty() {
        return Err("iptv-org unreachable".into());
    }
    Ok(Lists {
        stale,
        ..lists(&bodies)
    })
}

/// The iptv-org lists as last fetched, whatever their age, without the
/// network: what the screen shows at once on start (F090/F100).
pub fn cached_public(net: &Net, cc: &str, lang3: &str) -> Option<Lists> {
    let bodies: Vec<Vec<u8>> = iptv_org_urls(cc, lang3)
        .iter()
        .filter_map(|url| net.cached(url, LIST_LIMIT))
        .map(|c| c.body)
        .filter(|b| looks_like_m3u(b))
        .collect();
    (!bodies.is_empty()).then(|| lists(&bodies))
}

fn lists(bodies: &[Vec<u8>]) -> Lists {
    let mut epg_urls: Vec<String> = Vec::new();
    for body in bodies {
        for url in header_epg_urls(body) {
            if !epg_urls.contains(&url) {
                epg_urls.push(url);
            }
        }
    }
    Lists {
        channels: merge(
            bodies
                .iter()
                .map(|b| parse_m3u(b, Source::IptvOrg))
                .collect(),
        ),
        epg_urls,
        stale: false,
    }
}
