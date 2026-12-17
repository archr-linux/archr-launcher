//! Rádio Online's data (S11): stations from the Radio Browser directory
//! ([`browser`]), from the user's own files ([`user`]) and the favourites
//! ([`favorites`]), and the local search (F087). Behaviour after KPlayer's
//! `radio.h` (kaiaum01, GPL-2.0); screens are Task 8's.
pub mod browser;
pub mod favorites;
pub mod user;

pub use browser::{
    cached_tab, click, fetch_tab, parse_stations, region_code, tab_path, HOSTS, HOST_SKIP,
    LIST_LIMIT, LIST_TTL,
};

use favorites::RadioFavorites;
use std::fs;
use std::io;
use std::path::Path;

/// The most stations one tab holds (F082).
pub const MAX_STATIONS: usize = 40;

/// One station, from the directory, a user file or the favourites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Station {
    /// The directory's id (the click count, F083); None for the user's.
    pub uuid: Option<String>,
    pub name: String,
    /// Always an http(s) URL.
    pub url: String,
    pub tags: String,
    pub country: String,
    pub codec: String,
    pub bitrate: u32,
    /// The logo's URL (http(s) only), for `RemoteArt` (F088).
    pub favicon: Option<String>,
}

/// S11a's tabs, in the mock-up's order; the search is the eighth (s11c),
/// over whatever lists are loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RadioTab {
    /// The system language's country (F081, F159).
    Regional,
    /// "Mais ouvidas".
    Top,
    Pop,
    Rock,
    /// "Notícias".
    News,
    /// "Rádio do Usuário": `/storage/roms/radios` (F085).
    Mine,
    /// "Favoritas" (F086).
    Favorites,
}

impl RadioTab {
    pub const ALL: [RadioTab; 7] = [
        RadioTab::Regional,
        RadioTab::Top,
        RadioTab::Pop,
        RadioTab::Rock,
        RadioTab::News,
        RadioTab::Mine,
        RadioTab::Favorites,
    ];
}

/// The mini-player's Radio panel (s24b, F137) reads this file in the
/// player's data folder (`archr-osd`'s `radio_panel::PANEL_FILE`).
pub const PANEL_FILE: &str = "radio-panel.json";
/// KPlayer's 64 stations (`BG_MP_MAX_RADIOS`).
pub const PANEL_MAX: usize = 64;

/// A station tagged as the adult section's ("XXX", "Adult", "18+", as
/// [`crate::iptv::is_adult_group`] reads a group): it never reaches the
/// panel over a game. "Adult contemporary" is a genre and stays.
fn adult(s: &Station) -> bool {
    s.tags.split(',').any(crate::iptv::is_adult_group)
}

#[derive(serde::Serialize)]
struct PanelEntry {
    name: String,
    url: String,
    sub: String,
    mono: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    tint: String,
    fav: bool,
    mine: bool,
    region: bool,
}

#[derive(serde::Serialize)]
struct Panel {
    version: u32,
    stations: Vec<PanelEntry>,
}

/// Writes `dir/radio-panel.json` for the mini-player over games: the
/// favourites, then the user's stations, then the region's (s24b's
/// "Brasil" chip: the system language's country), then `all`, each URL
/// once with every flag it earns, at most [`PANEL_MAX`], no adult
/// station. Each carries its tile's letters and colour, so the card
/// draws it without the network. With nothing to show the file is
/// removed (the card then has no Rádio row). Temp file, then rename.
pub fn write_panel(
    dir: &Path,
    all: &[Station],
    favorites: &RadioFavorites,
    mine: &[Station],
    brasil: &[Station],
) -> io::Result<()> {
    use crate::screens::radio::{monogram, quality, subtitle, tint};
    let favs = favorites.stations();
    let mut out: Vec<PanelEntry> = Vec::new();
    let lists: [(&[Station], u8); 4] = [(&favs, 0), (mine, 1), (brasil, 2), (all, 3)];
    for (list, which) in lists {
        for s in list.iter().filter(|s| !adult(s)) {
            let Some(url) = stream_url(&s.url) else {
                continue;
            };
            let sub = {
                let sub = subtitle(s);
                if sub.is_empty() {
                    quality(s).unwrap_or_default()
                } else {
                    sub
                }
            };
            let entry = match out.iter().position(|e| e.url == url) {
                Some(i) => &mut out[i],
                None if out.len() >= PANEL_MAX => continue,
                None => {
                    let c = tint(&s.name);
                    out.push(PanelEntry {
                        name: clean_text(&s.name),
                        url,
                        sub: String::new(),
                        mono: monogram(&s.name),
                        icon: None,
                        tint: format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b),
                        fav: false,
                        mine: false,
                        region: false,
                    });
                    out.last_mut().expect("just pushed")
                }
            };
            // Saved favourites may have no icon. Merge directory metadata
            // even when the favourite already claimed this stream URL.
            if entry.icon.is_none() {
                entry.icon = s
                    .favicon
                    .as_deref()
                    .filter(|u| crate::net::public_url(u))
                    .map(crate::art::logo_key);
            }
            if entry.sub.is_empty() {
                entry.sub = clean_text(&sub);
            }
            match which {
                0 => entry.fav = true,
                1 => entry.mine = true,
                2 => entry.region = true,
                _ => {}
            }
        }
    }
    let path = dir.join(PANEL_FILE);
    out.retain(|e| !e.name.is_empty());
    if out.is_empty() {
        return match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let text = serde_json::to_vec_pretty(&Panel {
        version: 1,
        stations: out,
    })
    .map_err(io::Error::other)?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{PANEL_FILE}.tmp"));
    let written = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, &path));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// `query` is in the station's name, tags or country, ignoring case and
/// accents ("radio camara" finds "Rádio Câmara"); an empty query matches
/// every station (F087).
pub fn matches(s: &Station, query: &str) -> bool {
    let query = fold(query.trim());
    query.is_empty()
        || [&s.name, &s.tags, &s.country]
            .iter()
            .any(|field| fold(field).contains(&query))
}

/// Lower case without accents, for the search.
pub(crate) fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'ć' | 'č' => out.push('c'),
            'ď' => out.push('d'),
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' | 'ī' => out.push('i'),
            'ł' | 'ľ' => out.push('l'),
            'ñ' | 'ń' | 'ň' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => out.push('o'),
            'ř' => out.push('r'),
            'ś' | 'š' | 'ş' => out.push('s'),
            'ß' => out.push_str("ss"),
            'ť' | 'ţ' => out.push('t'),
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ё' => out.push('е'),
            'й' => out.push('и'),
            c => out.push(c),
        }
    }
    out
}

/// `text` without control characters (remote names may carry them), its
/// ends trimmed.
pub(crate) fn clean_text(text: &str) -> String {
    let kept: String = text.chars().filter(|c| !c.is_control()).collect();
    kept.trim().to_owned()
}

/// `url` when it is a stream the player may open: `http://` or
/// `https://` (never `file:`, `rtmp:` or others), with a host, and no
/// space, control character, quote or angle bracket.
pub(crate) fn stream_url(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let host_ok = rest
        .split(['/', '?', '#'])
        .next()
        .is_some_and(|h| !h.is_empty());
    let clean = !url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>' | '\\'));
    (host_ok && clean).then(|| url.to_owned())
}
