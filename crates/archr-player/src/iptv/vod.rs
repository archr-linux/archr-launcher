//! Movies and Series (S12d, S12e; F095, F096) from public-domain
//! catalogues: the Internet Archive items listed in the package's
//! catalogue file ([`CATALOG_PATH`], `dominio-publico.toml`), confirmed
//! and described by the archive's search, played from the item's own
//! files; and the movie or series entries of the user's lists, which fill
//! the special categories (Animes, Doramas, Kids, Novelas) the public
//! domain has nothing for (owner's decision 9).
//!
//! KPlayer's catalogue (`iptv_fetch.py`, `cmd_categories`/`cmd_list` for
//! "filmes" and "series") is Saimo's, unlicensed, and stays out (spec,
//! anti-goals). Its shape stays: highlight shelves, the special
//! categories, genres and A-Z (F095), a series' episodes in order and
//! the user's language first (KPlayer's DUB before LEG, F096).
//!
//! Every item the archive's search returns must carry a public-domain
//! `licenseurl` (Public Domain Mark, CC0 or the old CC public-domain
//! dedication) and no adult word in its title or subjects; anything else
//! is dropped here, whatever the catalogue file says.
use super::Channel;
use crate::net::Net;
use crate::radio::{clean_text, fold};
use archr_player_proto::Variant;
use archr_scraper::NetError;
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The catalogue file, in the package.
pub const CATALOG_PATH: &str = "/usr/share/arch-player/vod/dominio-publico.toml";
/// The largest catalogue file read.
pub const CATALOG_LIMIT: u64 = 256 * 1024;
/// The archive's search answers are used this long without the network.
pub const CATALOG_TTL: Duration = Duration::from_secs(60 * 60);
/// An item's file list, this long.
pub const META_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// The largest search answer read.
pub const SEARCH_LIMIT: u64 = 1024 * 1024;
/// The largest item file list read (a long film's thumbnails make it big).
pub const META_LIMIT: u64 = 4 * 1024 * 1024;
/// Items asked per search (the archive's `rows`).
pub const ROWS: usize = 50;
/// The most titles one kind keeps (catalogue and user's lists each).
pub const MAX_TITLES: usize = 400;
/// The most episodes one series keeps.
pub const MAX_EPISODES: usize = 200;
/// The longest title kept, in characters.
const MAX_TITLE_CHARS: usize = 120;
/// The longest identifier the archive gives (its own limit is 100).
const MAX_ID: usize = 100;

const ARCHIVE: &str = "https://archive.org";

/// The special categories (`online.js`, s12l's chips), by key.
pub const CATEGORIES: [&str; 4] = ["anime", "dorama", "kids", "novela"];
/// The genres a catalogue entry may name (each has its words in the
/// locales, `player.vod.genre.<key>`).
pub const GENRES: [&str; 11] = [
    "adventure",
    "animation",
    "comedy",
    "drama",
    "horror",
    "musical",
    "mystery",
    "noir",
    "romance",
    "scifi",
    "western",
];

/// Words that keep an item out of every shelf (folded, whole words):
/// the adult section is the only place for such things (Task 13).
/// "Burlesque" is not one: the archive tags Chaplin's comedies with it
/// (its old sense); the striptease kind is caught by "stripper".
const ADULT_WORDS: [&str; 21] = [
    "adult",
    "adults",
    "erotic",
    "erotica",
    "exploitation",
    "hentai",
    "nude",
    "nudes",
    "nudist",
    "nudists",
    "nudity",
    "porn",
    "porno",
    "pornographic",
    "sex",
    "sexploitation",
    "sexy",
    "stripper",
    "strippers",
    "striptease",
    "xxx",
];

/// Movies or Series.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VodKind {
    Movies,
    Series,
}

/// One movie or series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    /// The archive's identifier; a user item's URL.
    pub id: String,
    pub title: String,
    pub year: Option<u16>,
    /// [`GENRES`] keys.
    pub genres: Vec<String>,
    /// Seconds.
    pub runtime: Option<u32>,
    /// The poster's URL (may be empty: a lettered tile).
    pub poster: String,
    /// Where it comes from: "Internet Archive", or the user's list.
    pub collection: String,
    /// [`CATEGORIES`] keys.
    pub categories: Vec<String>,
    /// On the Destaques shelf.
    pub highlight: bool,
    /// A user item's own address (played as it is); None for the
    /// archive's, whose file comes from the item's list.
    pub url: Option<String>,
    /// A panel's series ([`super::xtream`]): the address of its seasons
    /// and episodes, read when it is opened.
    pub series_info: Option<String>,
}

/// One episode (chapter) of a series.
#[derive(Clone, Debug, PartialEq)]
pub struct Episode {
    /// Its own name, without the series' ("" when it has none).
    pub title: String,
    /// 1, 2, 3... in the series' order.
    pub n: u16,
    pub url: String,
    /// Seconds.
    pub runtime: Option<u32>,
    /// Its sizes (Qualidade): [`sizes_of`]'s, empty with one.
    pub variants: Vec<Variant>,
}

/// What a shelf shows (F095).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shelf {
    Highlights,
    /// A [`CATEGORIES`] key.
    Category(String),
    /// A [`GENRES`] key.
    Genre(String),
    /// Titles starting with this letter ('#' for a digit).
    AZ(char),
}

/// The chips under the tabs (`online.js`, s12l).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    Highlights,
    Anime,
    Dorama,
    Kids,
    Novela,
    Genres,
    AZ,
}

pub const CHIPS: [Chip; 7] = [
    Chip::Highlights,
    Chip::Anime,
    Chip::Dorama,
    Chip::Kids,
    Chip::Novela,
    Chip::Genres,
    Chip::AZ,
];

impl Chip {
    /// The shelf it shows at once; Genres and A-Z show a list first.
    pub fn shelf(self) -> Option<Shelf> {
        let cat = |k: &str| Some(Shelf::Category(k.to_owned()));
        match self {
            Chip::Highlights => Some(Shelf::Highlights),
            Chip::Anime => cat("anime"),
            Chip::Dorama => cat("dorama"),
            Chip::Kids => cat("kids"),
            Chip::Novela => cat("novela"),
            Chip::Genres | Chip::AZ => None,
        }
    }

    /// Its words' key in the locales.
    pub fn label_key(self) -> &'static str {
        match self {
            Chip::Highlights => "player.vod.cat_highlights",
            Chip::Anime => "player.vod.cat_anime",
            Chip::Dorama => "player.vod.cat_dorama",
            Chip::Kids => "player.vod.cat_kids",
            Chip::Novela => "player.vod.cat_novela",
            Chip::Genres => "player.vod.cat_genres",
            Chip::AZ => "player.vod.cat_az",
        }
    }
}

// ---------- the catalogue file ----------

/// One entry of the catalogue file.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Entry {
    pub id: String,
    /// Shown instead of the archive's title (often noisy).
    #[serde(default)]
    pub title: Option<String>,
    /// When the archive has none.
    #[serde(default)]
    pub year: Option<u16>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub highlight: bool,
}

#[derive(Deserialize)]
struct CatalogFile {
    #[serde(default)]
    movie: Vec<Entry>,
    #[serde(default)]
    series: Vec<Entry>,
}

/// `dominio-publico.toml`: the archive's items for Movies and Series, in
/// the order the shelves show them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub movies: Vec<Entry>,
    pub series: Vec<Entry>,
}

impl Catalog {
    /// Entries with an identifier that could break a URL are dropped, and
    /// genres and categories this player does not know; at most
    /// [`MAX_TITLES`] of each kind.
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: CatalogFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let keep = |list: Vec<Entry>| -> Vec<Entry> {
            list.into_iter()
                .filter(|e| valid_id(&e.id))
                .map(|mut e| {
                    e.genres.retain(|g| GENRES.contains(&g.as_str()));
                    e.categories.retain(|c| CATEGORIES.contains(&c.as_str()));
                    e.title = e
                        .title
                        .map(|t| clip(&clean_text(&t)))
                        .filter(|t| !t.is_empty());
                    e
                })
                .take(MAX_TITLES)
                .collect()
        };
        Ok(Catalog {
            movies: keep(file.movie),
            series: keep(file.series),
        })
    }

    /// The file at `path`; none (logged) when missing or broken.
    pub fn load(path: &Path) -> Self {
        let text = archr_io::read_utf8(path, CATALOG_LIMIT, archr_io::Symlinks::Follow);
        match text
            .map_err(|e| e.to_string())
            .and_then(|t| Self::parse(&t))
        {
            Ok(c) => c,
            Err(e) => {
                log::warn!("Archer Player: {}: {e}", path.display());
                Catalog::default()
            }
        }
    }

    pub fn entries(&self, kind: VodKind) -> &[Entry] {
        match kind {
            VodKind::Movies => &self.movies,
            VodKind::Series => &self.series,
        }
    }
}

/// An archive identifier: letters, digits, `.`, `_` and `-`, not
/// starting with a dot.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && !id.starts_with('.')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

// ---------- the archive's search ----------

/// `s` for a URL's query or path: unreserved characters stay, the rest
/// is `%XX` (UTF-8); `/` stays when `keep_slash`.
fn encode(s: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'.' | b'_' | b'~')
            || (keep_slash && b == b'/')
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The archive's search (`advancedsearch.php`) for `query`, page `page`
/// of [`ROWS`], most downloaded first, with the fields a [`Title`] needs.
pub fn search_url(query: &str, page: u32) -> String {
    let fields: String = [
        "identifier",
        "title",
        "year",
        "runtime",
        "subject",
        "licenseurl",
    ]
    .iter()
    .map(|f| format!("&{}={f}", encode("fl[]", false)))
    .collect();
    format!(
        "{ARCHIVE}/advancedsearch.php?q={}{fields}&rows={ROWS}&page={page}&{}={}&output=json",
        encode(query, false),
        encode("sort[]", false),
        encode("downloads desc", false),
    )
}

/// The search for these items: `identifier:(a OR b)`.
pub fn ids_query(ids: &[&str]) -> String {
    format!("identifier:({})", ids.join(" OR "))
}

/// The item's picture (the archive's poster or first frame).
pub fn poster_url(id: &str) -> String {
    format!("{ARCHIVE}/services/img/{id}")
}

/// The item's page: the key its favourite is kept under.
pub fn details_url(id: &str) -> String {
    format!("{ARCHIVE}/details/{id}")
}

fn download_url(id: &str, name: &str) -> String {
    format!("{ARCHIVE}/download/{id}/{}", encode(name, true))
}

/// One string of a field that may be a string, a number or a list.
fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Array(a) => a.first().and_then(text_of),
        _ => None,
    }
}

/// Every string of a field that may be one string or a list.
fn texts_of(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(text_of).take(32).collect(),
        other => text_of(other).into_iter().collect(),
    }
}

/// "1927", 1927, "1927-01-27": the year.
fn year_of(v: &Value) -> Option<u16> {
    let t = text_of(v)?;
    let digits: String = t.trim().chars().take(4).collect();
    digits
        .parse::<u16>()
        .ok()
        .filter(|y| (1880..=2100).contains(y))
}

/// "2:28:00", "01:07:30", "20:33", "94 min", "71min", "108": seconds.
pub fn runtime_secs(text: &str) -> Option<u32> {
    let t = text.trim().to_ascii_lowercase();
    if t.contains(':') {
        let parts: Vec<f64> = t
            .split(':')
            .map(|p| p.trim().parse::<f64>().ok())
            .collect::<Option<Vec<f64>>>()?;
        let secs = match parts.as_slice() {
            [h, m, s] => h * 3600. + m * 60. + s,
            [m, s] => m * 60. + s,
            _ => return None,
        };
        return (secs > 0. && secs < 100. * 3600.).then_some(secs.round() as u32);
    }
    let num: String = t
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let n: f64 = num.parse().ok()?;
    let rest = t[num.len()..].trim_start();
    // A bare number in a file list is seconds; in a search answer, or
    // followed by "min", minutes.
    let secs = if rest.starts_with("min") || rest.is_empty() {
        n * 60.
    } else if rest.starts_with('s') {
        n
    } else {
        return None;
    };
    (secs > 0. && secs < 100. * 3600.).then_some(secs.round() as u32)
}

/// The words of `text`, folded: letters and digits.
fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// An adult word in any of `texts`.
pub(crate) fn adult(texts: &[&str]) -> bool {
    texts
        .iter()
        .any(|t| words(t).iter().any(|w| ADULT_WORDS.contains(&w.as_str())))
}

/// A public-domain mark or dedication (Public Domain Mark, CC0, CC's old
/// public-domain licence).
fn public_domain(licence: &str) -> bool {
    let l = licence.trim().to_ascii_lowercase();
    let l = l
        .strip_prefix("https://")
        .or_else(|| l.strip_prefix("http://"))
        .unwrap_or(&l);
    l.starts_with("creativecommons.org/publicdomain/")
        || l.starts_with("creativecommons.org/licenses/publicdomain")
}

pub(crate) fn clip(s: &str) -> String {
    s.chars().take(MAX_TITLE_CHARS).collect()
}

/// The titles of a search answer (`response.docs`), at most
/// [`MAX_TITLES`]: an item without a valid identifier, without a
/// public-domain licence or with an adult word is dropped alone; a broken
/// answer gives none.
pub fn parse_search(json: &[u8]) -> Vec<Title> {
    let Ok(v) = serde_json::from_slice::<Value>(json) else {
        return Vec::new();
    };
    let Some(docs) = v.pointer("/response/docs").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for d in docs {
        if out.len() >= MAX_TITLES {
            break;
        }
        let Some(id) = d
            .get("identifier")
            .and_then(text_of)
            .filter(|i| valid_id(i))
        else {
            continue;
        };
        let licence = d.get("licenseurl").and_then(text_of).unwrap_or_default();
        if !public_domain(&licence) {
            continue;
        }
        let title = clip(&clean_text(
            &d.get("title").and_then(text_of).unwrap_or_default(),
        ));
        let subjects = d.get("subject").map(texts_of).unwrap_or_default();
        let mut texts: Vec<&str> = vec![&title];
        texts.extend(subjects.iter().map(String::as_str));
        if title.is_empty() || adult(&texts) {
            continue;
        }
        out.push(Title {
            poster: poster_url(&id),
            year: d.get("year").and_then(year_of),
            runtime: d
                .get("runtime")
                .and_then(text_of)
                .and_then(|r| runtime_secs(&r)),
            collection: "Internet Archive".into(),
            id,
            title,
            ..Title::default()
        });
    }
    out
}

/// The catalogue's entries of `kind` that the search confirmed, in the
/// catalogue's order, with its title, year, genres and categories.
pub fn merge(catalog: &Catalog, kind: VodKind, found: Vec<Title>) -> Vec<Title> {
    let mut out = Vec::new();
    for e in catalog.entries(kind) {
        let Some(t) = found.iter().find(|t| t.id == e.id) else {
            continue;
        };
        let mut t = t.clone();
        if let Some(title) = &e.title {
            t.title = title.clone();
        }
        t.year = e.year.or(t.year);
        t.genres = e.genres.clone();
        t.categories = e.categories.clone();
        t.highlight = e.highlight;
        out.push(t);
    }
    out
}

/// What [`fetch`] brings.
#[derive(Debug, Default)]
pub struct Loaded {
    pub titles: Vec<Title>,
    /// The network failed and an older copy was used.
    pub stale: bool,
}

/// A JSON object (a captive portal's page is not).
pub fn looks_like_json(body: &[u8]) -> bool {
    body.iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|b| *b == b'{')
}

/// The catalogue's `kind`, confirmed by the archive (pages of [`ROWS`]),
/// blocking: call it on [`crate::net::Jobs`]. A copy younger than
/// [`CATALOG_TTL`] is used without the network unless `refresh` (Y); a
/// page that fails comes from its older copy (`stale`). Err when
/// cancelled or when no page answered nor was kept.
pub fn fetch(
    net: &Net,
    catalog: &Catalog,
    kind: VodKind,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Loaded, String> {
    let ids: Vec<&str> = catalog
        .entries(kind)
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    if ids.is_empty() {
        return Ok(Loaded::default());
    }
    let mut found = Vec::new();
    let mut stale = false;
    let mut answered = false;
    for chunk in ids.chunks(ROWS) {
        let url = search_url(&ids_query(chunk), 1);
        match net.get_valid(
            &url,
            CATALOG_TTL,
            SEARCH_LIMIT,
            refresh,
            cancel,
            &looks_like_json,
        ) {
            Ok(got) => {
                answered = true;
                stale |= got.stale;
                found.extend(parse_search(&got.body));
            }
            Err(NetError::Cancelled) => return Err("cancelled".into()),
            Err(_) => log::info!("Archer Player: the archive's search failed"),
        }
    }
    if !answered {
        return Err("archive.org unreachable".into());
    }
    Ok(Loaded {
        titles: merge(catalog, kind, found),
        stale,
    })
}

/// An item's file list (`/metadata/<id>`), blocking, cached
/// [`META_TTL`]; Err when the identifier is not one, or when it neither
/// answered nor was kept.
pub fn fetch_meta(
    net: &Net,
    id: &str,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    if !valid_id(id) {
        return Err("not an archive identifier".into());
    }
    let url = format!("{ARCHIVE}/metadata/{id}");
    net.get_valid(
        &url,
        META_TTL,
        META_LIMIT,
        refresh,
        cancel,
        &looks_like_json,
    )
    .map(|f| f.body)
    .map_err(|e| format!("{e:?}"))
}

// ---------- an item's files ----------

/// A video file the consoles play: an MP4 (H.264, or MPEG-4 in the
/// archive's older derivatives), never Ogg Theora.
#[derive(Clone, Debug)]
struct File {
    name: String,
    /// The original it was made from (itself for an original).
    original: String,
    height: u32,
    h264: bool,
    title: Option<String>,
    length: Option<u32>,
}

/// The item's identifier and its playable files.
fn files(metadata: &[u8]) -> Option<(String, Vec<File>, Vec<Value>)> {
    let v: Value = serde_json::from_slice(metadata).ok()?;
    let id = v
        .pointer("/metadata/identifier")
        .and_then(text_of)
        .filter(|i| valid_id(i))?;
    let all = v.get("files")?.as_array()?.clone();
    let mut out = Vec::new();
    for f in &all {
        let Some(name) = f.get("name").and_then(text_of) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let format = f.get("format").and_then(text_of).unwrap_or_default();
        if !(lower.ends_with(".mp4") || lower.ends_with(".m4v"))
            || format.to_ascii_lowercase().contains("ogg")
            || name.contains("..")
            || name.chars().any(char::is_control)
        {
            continue;
        }
        let source = f.get("source").and_then(text_of).unwrap_or_default();
        let original = match source.as_str() {
            "original" => name.clone(),
            _ => f
                .get("original")
                .and_then(text_of)
                .unwrap_or_else(|| name.clone()),
        };
        out.push(File {
            height: f
                .get("height")
                .and_then(text_of)
                .and_then(|h| h.trim().parse().ok())
                .unwrap_or(0),
            h264: format.to_ascii_lowercase().contains("h.264"),
            title: f
                .get("title")
                .and_then(text_of)
                .map(|t| clip(&clean_text(&t)))
                .filter(|t| !t.is_empty()),
            length: f.get("length").and_then(text_of).and_then(|l| seconds(&l)),
            original,
            name,
        });
    }
    Some((id, out, all))
}

/// A file list's "length": seconds ("1212.5") or "hh:mm:ss".
fn seconds(text: &str) -> Option<u32> {
    if text.contains(':') {
        return runtime_secs(text);
    }
    let s: f64 = text.trim().parse().ok()?;
    (s > 0. && s < 100. * 3600.).then_some(s.round() as u32)
}

/// The words in a file name that say it is in `lang` (dubbed or in the
/// language), KPlayer's DUB before LEG.
fn language_words(lang: &str) -> &'static [&'static str] {
    match lang.get(..2).unwrap_or("") {
        "pt" => &[
            "portugues",
            "portuguese",
            "dublado",
            "dublada",
            "ptbr",
            "brasil",
            "brazil",
        ],
        "es" => &[
            "espanol",
            "spanish",
            "doblada",
            "doblado",
            "castellano",
            "latino",
        ],
        "en" => &["english"],
        "de" => &["deutsch", "german", "synchronisiert"],
        "ru" => &["russian", "русскии", "rus"],
        "zh" => &["chinese", "mandarin", "中文"],
        _ => &[],
    }
}

fn in_language(name: &str, lang: &str) -> bool {
    let want = language_words(lang);
    !want.is_empty() && words(name).iter().any(|w| want.contains(&w.as_str()))
}

/// The best of `files` no taller than `max_height`: the user's language
/// first, then the tallest, then H.264.
fn pick<'a>(
    files: impl Iterator<Item = &'a File>,
    max_height: u32,
    lang: &str,
) -> Option<&'a File> {
    files
        .filter(|f| f.height <= max_height)
        .max_by_key(|f| (in_language(&f.name, lang), f.height, f.h264))
}

/// The URL of a movie's best file: an MP4 no taller than `max_height`
/// (720 on the RK3326, 1080 on the RK3562; [`max_height_for`]), never
/// Ogg.
pub fn best_file(metadata: &[u8], max_height: u32) -> Option<String> {
    best_file_in(metadata, max_height, "")
}

/// As [`best_file`], a file in `lang` (the system's language, "pt_BR")
/// first when the item has several (F096).
pub fn best_file_in(metadata: &[u8], max_height: u32, lang: &str) -> Option<String> {
    let (id, files, _) = files(metadata)?;
    pick(files.iter(), max_height, lang).map(|f| download_url(&id, &f.name))
}

/// The sizes of `url`'s video (Qualidade, S09i): the item's files made
/// from the same original as `url`'s file, one per height (H.264 first),
/// tallest first, each with its address; empty when `url` is not one of
/// the item's files or the video has one size.
pub fn sizes_of(metadata: &[u8], url: &str) -> Vec<Variant> {
    let Some((id, files, _)) = files(metadata) else {
        return Vec::new();
    };
    let Some(file) = files.iter().find(|f| download_url(&id, &f.name) == url) else {
        return Vec::new();
    };
    sizes_in(&id, &files, &file.original)
}

/// One file per height of `original`'s, tallest first (fewer than two:
/// none).
fn sizes_in(id: &str, files: &[File], original: &str) -> Vec<Variant> {
    let mut best: Vec<&File> = Vec::new();
    for f in files
        .iter()
        .filter(|f| f.original == original && f.height > 0)
    {
        match best.iter_mut().find(|b| b.height == f.height) {
            Some(b) if f.h264 && !b.h264 => *b = f,
            Some(_) => {}
            None => best.push(f),
        }
    }
    if best.len() < 2 {
        return Vec::new();
    }
    best.sort_by_key(|f| std::cmp::Reverse(f.height));
    best.truncate(archr_player_proto::MAX_VARIANTS);
    best.iter()
        .map(|f| Variant {
            height: f.height,
            bitrate: None,
            path: Some(download_url(id, &f.name)),
        })
        .collect()
}

/// Numbers inside a name compared as numbers ("ch2" before "ch10").
fn natural_key(name: &str) -> Vec<(u8, u64, String)> {
    let mut out = Vec::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut n = c.to_digit(10).unwrap_or(0) as u64;
            while let Some(d) = chars.peek().and_then(|d| d.to_digit(10)) {
                n = n.saturating_mul(10).saturating_add(d as u64);
                chars.next();
            }
            out.push((0, n, String::new()));
        } else {
            out.push((1, 0, c.to_lowercase().collect()));
        }
    }
    out
}

const MARKS: [&str; 8] = [
    "chapter",
    "chap",
    "ch",
    "episode",
    "ep",
    "part",
    "capitulo",
    "capítulo",
];

fn trim_punct(w: &str) -> &str {
    w.trim_matches(|c: char| matches!(c, ':' | '-' | '.' | ',' | '–' | '#'))
}

fn is_number(w: &str) -> bool {
    !w.is_empty() && w.chars().all(|c| c.is_ascii_digit())
}

fn is_mark(w: &str) -> bool {
    MARKS.contains(&trim_punct(w).to_lowercase().as_str())
}

/// A chapter's own name: the words every chapter shares at the start
/// (the series' name) and a leading "Chapter 3:", "ch03" or "3 -" are
/// taken out; "" when nothing else is left.
fn chapter_names(raw: &[String]) -> Vec<String> {
    let split: Vec<Vec<String>> = raw
        .iter()
        .map(|t| {
            t.replace('_', " ")
                .split_whitespace()
                .map(str::to_owned)
                .collect()
        })
        .collect();
    let mut common = 0;
    if let [first, rest @ ..] = split.as_slice() {
        if !rest.is_empty() {
            common = rest
                .iter()
                .map(|w| {
                    first
                        .iter()
                        .zip(w.iter())
                        .take_while(|(a, b)| a.to_lowercase() == b.to_lowercase())
                        .count()
                })
                .min()
                .unwrap_or(0);
            // The shared "Chapter" stays with the number after it.
            while common > 0 && is_mark(&first[common - 1]) {
                common -= 1;
            }
        }
    }
    split
        .iter()
        .map(|w| {
            let mut rest = &w[common.min(w.len())..];
            if let Some(first) = rest.first() {
                let t = trim_punct(first).to_lowercase();
                let letters: String = t.chars().take_while(|c| c.is_alphabetic()).collect();
                let digits = &t[letters.len()..];
                let mark = MARKS.contains(&letters.as_str());
                if (letters.is_empty() || mark) && is_number(digits) {
                    rest = &rest[1..];
                } else if mark
                    && digits.is_empty()
                    && rest.get(1).is_some_and(|n| is_number(trim_punct(n)))
                {
                    rest = &rest[2..];
                }
            }
            rest.join(" ")
                .trim_matches(|c: char| matches!(c, '-' | ':' | '|' | ' ' | '–' | '.'))
                .to_owned()
        })
        .collect()
}

/// A series' episodes (a serial's chapters) in order (F096): one per
/// original video of the item, its best file no taller than `max_height`
/// (originals with none are left out), at most [`MAX_EPISODES`].
pub fn episodes(metadata: &[u8], max_height: u32) -> Vec<Episode> {
    let Some((id, files, all)) = files(metadata) else {
        return Vec::new();
    };
    let mut originals: Vec<String> = Vec::new();
    for f in &files {
        if !originals.contains(&f.original) {
            originals.push(f.original.clone());
        }
    }
    originals.sort_by_key(|o| natural_key(o));
    // An original's own title, when the archive has one for it.
    let title_of = |orig: &str| -> Option<String> {
        all.iter()
            .find(|f| f.get("name").and_then(text_of).as_deref() == Some(orig))
            .and_then(|f| f.get("title").and_then(text_of))
            .map(|t| clip(&clean_text(&t)))
            .filter(|t| !t.is_empty())
    };
    let mut picked = Vec::new();
    for o in originals.iter().take(MAX_EPISODES) {
        let Some(best) = pick(files.iter().filter(|f| &f.original == o), max_height, "") else {
            continue;
        };
        let raw = title_of(o)
            .or_else(|| best.title.clone())
            .unwrap_or_else(|| {
                let stem = o.rsplit_once('.').map_or(o.as_str(), |(s, _)| s);
                stem.replace(['_', '-'], " ")
            });
        picked.push((raw, best.clone()));
    }
    let raws: Vec<String> = picked.iter().map(|(r, _)| r.clone()).collect();
    let names = chapter_names(&raws);
    picked
        .into_iter()
        .zip(names)
        .enumerate()
        .map(|(i, ((_, f), name))| Episode {
            title: name,
            n: (i + 1) as u16,
            url: download_url(&id, &f.name),
            runtime: f.length,
            variants: sizes_in(&id, &files, &f.original),
        })
        .collect()
}

/// The tallest picture the console plays well: 1080 on the RK3562, 720
/// on the RK3326 (`compatible` is /proc/device-tree/compatible).
pub fn max_height_for(compatible: &str) -> u32 {
    if compatible
        .split('\0')
        .any(|c| c.trim() == "rockchip,rk3562")
    {
        1080
    } else {
        720
    }
}

// ---------- the user's lists ----------

/// The category a group names (folded words).
pub(crate) fn category_of(group: &str) -> Option<&'static str> {
    let w = words(group);
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    let f = fold(group);
    if has(&["anime", "animes"]) {
        Some("anime")
    } else if has(&["dorama", "doramas", "kdrama", "kdramas"])
        || f.contains("drama coreano")
        || f.contains("k-drama")
    {
        Some("dorama")
    } else if has(&["novela", "novelas", "telenovela", "telenovelas"]) {
        Some("novela")
    } else if has(&[
        "kids", "infantil", "infantis", "desenho", "desenhos", "cartoon", "cartoons", "children",
        "ninos", "kinder",
    ]) {
        Some("kids")
    } else {
        None
    }
}

const SERIES_WORDS: [&str; 8] = [
    "serie",
    "series",
    "temporada",
    "temporadas",
    "season",
    "seasons",
    "episodio",
    "episodios",
];
const MOVIE_WORDS: [&str; 8] = [
    "filme",
    "filmes",
    "movie",
    "movies",
    "film",
    "films",
    "pelicula",
    "peliculas",
];

/// The movie (or series) entries of the user's lists: those whose group
/// names a category, a kind ("Filmes", "Séries"...) or VOD, sorted into
/// Movies or Series by the group; adult ones never (at most
/// [`MAX_TITLES`]).
pub fn user_titles(chs: &[Channel], kind: VodKind) -> Vec<Title> {
    let mut out = Vec::new();
    for c in chs {
        if out.len() >= MAX_TITLES {
            break;
        }
        let super::Source::User(label) = &c.source else {
            continue;
        };
        if c.adult || adult(&[&c.name, &c.group]) {
            continue;
        }
        let w = words(&c.group);
        let series = w.iter().any(|x| SERIES_WORDS.contains(&x.as_str()));
        let category = category_of(&c.group);
        let vod = category.is_some()
            || series
            || w.iter()
                .any(|x| MOVIE_WORDS.contains(&x.as_str()) || x == "vod");
        if !vod || (kind == VodKind::Series) != series {
            continue;
        }
        out.push(Title {
            id: c.url.clone(),
            title: clip(&c.name),
            poster: c.logo.clone().unwrap_or_default(),
            collection: label.clone(),
            categories: category.map(|k| vec![k.to_owned()]).unwrap_or_default(),
            url: Some(c.url.clone()),
            ..Title::default()
        });
    }
    out
}

// ---------- shelves ----------

/// The first letter of a title (folded, A-Z), '#' for a digit.
pub fn letter_of(title: &str) -> Option<char> {
    let c = fold(title).chars().find(|c| c.is_alphanumeric())?;
    if c.is_ascii_digit() {
        Some('#')
    } else {
        c.to_uppercase().next()
    }
}

/// The titles of `shelf`, in their order (A-Z: by title).
pub fn shelf<'a>(titles: &'a [Title], shelf: &Shelf) -> Vec<&'a Title> {
    let mut out: Vec<&Title> = titles
        .iter()
        .filter(|t| match shelf {
            Shelf::Highlights => t.highlight,
            Shelf::Category(c) => t.categories.iter().any(|x| x == c),
            Shelf::Genre(g) => t.genres.iter().any(|x| x == g),
            Shelf::AZ(l) => letter_of(&t.title) == Some(*l),
        })
        .collect();
    if matches!(shelf, Shelf::AZ(_)) {
        out.sort_by_key(|t| fold(&t.title));
    }
    out
}

/// The genres with titles and how many, the most first.
pub fn genres(titles: &[Title]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for t in titles {
        for g in &t.genres {
            match out.iter_mut().find(|(k, _)| k == g) {
                Some(e) => e.1 += 1,
                None => out.push((g.clone(), 1)),
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// The letters with titles and how many, A to Z, '#' last.
pub fn letters(titles: &[Title]) -> Vec<(char, usize)> {
    let mut out: Vec<(char, usize)> = Vec::new();
    for t in titles {
        if let Some(l) = letter_of(&t.title) {
            match out.iter_mut().find(|(k, _)| *k == l) {
                Some(e) => e.1 += 1,
                None => out.push((l, 1)),
            }
        }
    }
    out.sort_by_key(|(l, _)| (*l == '#', *l));
    out
}
