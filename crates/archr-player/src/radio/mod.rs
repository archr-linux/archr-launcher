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
