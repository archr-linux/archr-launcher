//! News (plan 5, Task 3; F107-F109): the data behind Notícias (S13a, S13b).
//!
//! Sources, all public feeds, no key needed: pt_BR reads KPlayer's own
//! g1/ge feeds and Agência Brasil's, a filter merging both of its feeds;
//! the other five languages read DW. NewsData.io is an option, with the
//! user's key (sent in a header, never in the URL); when it fails the feeds
//! fill the screen (F108). The user may turn sources off ([`NewsPrefs`],
//! kept in `preferences.json`); with every source off all of them are used,
//! so a setting never leaves the news screen empty.
//!
//! Every request goes through [`Net`] (disk cache, [`NEWS_TTL`], stale copy
//! when the network fails) and runs on a job thread, never the render
//! thread. Text is plain (tags stripped, entities decoded, control
//! characters dropped) and every URL in an answer must pass
//! [`crate::net::public_url`]. Thumbnails are not fetched here: the screen
//! asks `RemoteArt` for the rows on screen.
mod feeds;
mod newsdata;

pub use feeds::{parse_feed, parse_feed_at, sources, FeedSource};
pub use newsdata::{parse_newsdata, NEWSDATA_HOSTS, NEWSDATA_NAME};

use crate::keys::Keys;
use crate::net::Net;
use archr_scraper::keyed::KeyedHttp;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The most articles one screen holds (F109).
pub const MAX_ARTICLES: usize = 60;
/// The largest feed (or NewsData answer) taken.
pub const FEED_LIMIT: u64 = 2 * 1024 * 1024;
/// A feed younger than this is not asked again (unless refreshed).
pub const NEWS_TTL: Duration = Duration::from_secs(10 * 60);
/// The reader's text, in characters (KPlayer).
pub const BODY_CHARS: usize = 1300;
/// The longest title kept, in characters (KPlayer).
pub const TITLE_CHARS: usize = 210;
/// A Breaking feed's item younger than this is "Urgente".
pub const BREAKING_AGE: Duration = Duration::from_secs(2 * 3600);
/// Feeds asked at once.
const PARALLEL: usize = 4;

/// S13a's chips, in their order (F110).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    All,
    Breaking,
    World,
    Crime,
    Entertainment,
    Sports,
}

pub const FILTERS: [Filter; 6] = [
    Filter::All,
    Filter::Breaking,
    Filter::World,
    Filter::Crime,
    Filter::Entertainment,
    Filter::Sports,
];

impl Filter {
    /// KPlayer's category name (also NewsData's `category`).
    pub fn key(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Breaking => "breaking",
            Filter::World => "world",
            Filter::Crime => "crime",
            Filter::Entertainment => "entertainment",
            Filter::Sports => "sports",
        }
    }

    /// The filter named `key`, if one is.
    pub fn from_key(key: &str) -> Option<Filter> {
        let key = key.trim().to_ascii_lowercase();
        FILTERS.into_iter().find(|f| f.key() == key)
    }

    /// Words of a link's path that name this section, for a language
    /// whose feeds have none for it.
    fn path_words(self) -> &'static [&'static str] {
        match self {
            Filter::All => &[],
            Filter::Breaking => &["/breaking", "/top-stories/", "/ultimas-noticias/"],
            Filter::World => &[
                "/world/",
                "/mundo/",
                "/internacional/",
                "/welt/",
                "/politics/",
                "/politik/",
            ],
            Filter::Crime => &["/crime/", "/justice/", "/justica/", "/kriminalitaet/"],
            Filter::Entertainment => &["/culture/", "/cultura/", "/kultur/", "/entertainment/"],
            Filter::Sports => &["/sports/", "/sport/", "/deportes/", "/esportes/"],
        }
    }
}

/// The section a link's path names (`/sports/` and its kin), if any.
pub fn section_of(link: &str) -> Option<Filter> {
    let rest = link.split_once("://").map_or(link, |(_, r)| r);
    let path = rest.find('/').map_or("", |i| &rest[i..]);
    let path = path
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    FILTERS
        .into_iter()
        .skip(1)
        .find(|f| f.path_words().iter().any(|w| path.contains(w)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Article {
    pub title: String,
    /// Who it is credited to ("g1", "ge", "Agência Brasil", "DW", the
    /// NewsData outlet).
    pub source: String,
    pub published: Option<SystemTime>,
    /// The reader's text, at most [`BODY_CHARS`] characters.
    pub body: String,
    /// Empty when the answer's link was not a public URL.
    pub link: String,
    pub image: Option<String>,
    pub video: Option<String>,
    pub filter: Filter,
    /// S13a's red "Urgente" tag.
    pub breaking: bool,
}

#[derive(Clone, Debug)]
pub struct News {
    pub articles: Vec<Article>,
    /// Some of it comes from a copy kept while the network failed.
    pub stale: bool,
}

/// Which sources the user turned off (`preferences.json`, key `news`).
/// Empty is all on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsPrefs {
    /// Source names ([`FeedSource::name`], [`NEWSDATA_NAME`]).
    pub off: Vec<String>,
}

/// The most names kept off, and the longest one.
const MAX_OFF: usize = 16;
const MAX_NAME: usize = 40;

impl NewsPrefs {
    pub fn is_off(&self, name: &str) -> bool {
        self.off.iter().any(|n| n == name)
    }

    /// Turns `name` on or off.
    pub fn set(&mut self, name: &str, on: bool) {
        if on {
            self.off.retain(|n| n != name);
        } else if !self.is_off(name) && self.off.len() < MAX_OFF && name.chars().count() <= MAX_NAME
        {
            self.off.push(name.to_owned());
        }
    }
}

/// What decides which sources an answer came from: the names turned off
/// (sorted) and whether NewsData has a key. An answer kept for another
/// signature is not used.
pub type Signature = (Vec<String>, bool);

pub fn signature(prefs: &NewsPrefs, keys: &Keys) -> Signature {
    let mut off = prefs.off.clone();
    off.sort();
    (off, keys.newsdata.is_some())
}

/// Entries kept: one per (language, filter) at most, and a language or
/// two in a session.
pub const CACHE_ENTRIES: usize = 12;

struct Kept {
    lang: String,
    filter: Filter,
    sig: Signature,
    at: Instant,
    news: News,
}

/// The last answer per (language, filter), in memory for [`NEWS_TTL`]: a
/// visit to Notícias does not spend NewsData's daily credits again (its
/// keyed client has no cache). Refresh (Y) bypasses it. Bounded by
/// [`CACHE_ENTRIES`], the oldest out.
#[derive(Default)]
pub struct NewsCache {
    kept: Vec<Kept>,
}

impl NewsCache {
    /// The answer for `lang` and `f` if it is younger than [`NEWS_TTL`],
    /// made for `sig`, and not a stale copy.
    pub fn get(&self, lang: &str, f: Filter, sig: &Signature, now: Instant) -> Option<News> {
        self.kept
            .iter()
            .find(|k| k.lang == lang && k.filter == f && k.sig == *sig)
            .filter(|k| !k.news.stale && now.saturating_duration_since(k.at) < NEWS_TTL)
            .map(|k| k.news.clone())
    }

    pub fn put(&mut self, lang: &str, f: Filter, sig: Signature, news: News, now: Instant) {
        self.kept.retain(|k| !(k.lang == lang && k.filter == f));
        if self.kept.len() >= CACHE_ENTRIES {
            self.kept.remove(0);
        }
        self.kept.push(Kept {
            lang: lang.to_owned(),
            filter: f,
            sig,
            at: now,
            news,
        });
    }

    pub fn forget(&mut self, lang: &str, f: Filter) {
        self.kept.retain(|k| !(k.lang == lang && k.filter == f));
    }

    pub fn len(&self) -> usize {
        self.kept.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}

/// The console's keyed client for NewsData: https to [`NEWSDATA_HOSTS`]
/// and nothing else (the Spotify client has its own list), temporary
/// files in `tmp`.
pub fn keyed_client(tmp: std::path::PathBuf) -> archr_scraper::keyed::CurlKeyed {
    archr_scraper::keyed::CurlKeyed::new(NEWSDATA_HOSTS, tmp, Duration::from_secs(20))
        .with_user_agent(crate::net::user_agent())
}

/// The keyed client of captures and tests that have no network: every
/// request fails.
pub struct NoKeyed;

impl KeyedHttp for NoKeyed {
    fn send(
        &self,
        _req: &archr_scraper::keyed::Req,
        _cancel: &AtomicBool,
    ) -> Result<archr_scraper::keyed::Resp, archr_scraper::NetError> {
        Err(archr_scraper::NetError::Failed)
    }
}

/// The feeds of `lang` the user left on.
pub fn sources_for(lang: &str, prefs: &NewsPrefs) -> Vec<&'static FeedSource> {
    sources(lang)
        .iter()
        .filter(|s| !prefs.is_off(s.name))
        .collect()
}

/// The names the source chooser lists for `lang`, in order, NewsData last.
pub fn source_names(lang: &str) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    for s in sources(lang) {
        if !names.contains(&s.name) {
            names.push(s.name);
        }
    }
    names.push(NEWSDATA_NAME);
    names
}

/// The articles for `f` in `lang`. NewsData first when there is a key and
/// its row is on; any failure of it, and every feed otherwise. One feed
/// failing never empties a filter another feed fills. Err only when
/// nothing answered and nothing is cached. Blocks: run it on a job.
#[allow(clippy::too_many_arguments)]
pub fn fetch(
    net: &Net,
    keyed: &dyn KeyedHttp,
    keys: &Keys,
    prefs: &NewsPrefs,
    lang: &str,
    f: Filter,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<News, String> {
    let mut feeds = sources_for(lang, prefs);
    let mut data = keys
        .newsdata
        .as_ref()
        .filter(|_| !prefs.is_off(NEWSDATA_NAME));
    if feeds.is_empty() && data.is_none() {
        // Everything off: a setting never empties the screen.
        feeds = sources(lang).iter().collect();
        data = keys.newsdata.as_ref();
    }
    if let Some(key) = data {
        match newsdata::fetch(keyed, key, lang, f, cancel) {
            Ok(mut articles) if !articles.is_empty() => {
                finish(&mut articles);
                return Ok(News {
                    articles,
                    stale: false,
                });
            }
            Ok(_) => log::info!("news: NewsData had nothing, using the feeds"),
            Err(e) => log::info!("news: NewsData: {e}, using the feeds"),
        }
        if feeds.is_empty() {
            feeds = sources(lang).iter().collect();
        }
    }
    from_feeds(net, &feeds, f, refresh, cancel)
}

/// What one feed gave.
struct Got {
    articles: Vec<Article>,
    stale: bool,
    /// The language's all-sections feed (its items are sorted by path).
    all: bool,
}

fn from_feeds(
    net: &Net,
    feeds: &[&'static FeedSource],
    f: Filter,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<News, String> {
    let mut chosen: Vec<&FeedSource> = if f == Filter::All {
        feeds.to_vec()
    } else {
        feeds.iter().copied().filter(|s| s.filter == f).collect()
    };
    if chosen.is_empty() && f != Filter::All {
        // No feed for this section here: the All feed's items whose link
        // path names it, or the empty state.
        chosen = feeds
            .iter()
            .copied()
            .filter(|s| s.filter == Filter::All)
            .collect();
    }
    if chosen.is_empty() {
        return Ok(News {
            articles: Vec::new(),
            stale: false,
        });
    }
    let mut results: Vec<Option<Got>> = Vec::with_capacity(chosen.len());
    for group in chosen.chunks(PARALLEL) {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = group
                .iter()
                .map(|s| scope.spawn(move || one_feed(net, s, refresh, cancel)))
                .collect();
            for j in jobs {
                results.push(j.join().ok().flatten());
            }
        });
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
    }
    if results.iter().all(Option::is_none) {
        return Err("no feed answered".into());
    }
    let mut articles = Vec::new();
    let mut stale = false;
    for got in results.into_iter().flatten() {
        stale |= got.stale;
        for mut a in got.articles {
            if got.all {
                match (f, section_of(&a.link)) {
                    (Filter::All, s) => a.filter = s.unwrap_or(Filter::All),
                    (_, Some(s)) if s == f => a.filter = f,
                    _ => continue,
                }
            }
            articles.push(a);
        }
    }
    finish(&mut articles);
    Ok(News { articles, stale })
}

fn one_feed(net: &Net, s: &FeedSource, refresh: bool, cancel: &AtomicBool) -> Option<Got> {
    let got = net
        .get_valid(
            s.url,
            NEWS_TTL,
            FEED_LIMIT,
            refresh,
            cancel,
            &feeds::looks_like_feed,
        )
        .ok()?;
    match parse_feed(&got.body, s.filter, s.name) {
        Ok(articles) => Some(Got {
            articles,
            stale: got.stale,
            all: s.filter == Filter::All,
        }),
        Err(e) => {
            log::info!("news: {}: {e}", s.name);
            None
        }
    }
}

/// Dedup by link (by title when there is none), newest first (undated
/// last), at most [`MAX_ARTICLES`].
fn finish(articles: &mut Vec<Article>) {
    let mut seen = std::collections::HashSet::new();
    articles.retain(|a| seen.insert(dedup_key(a)));
    articles.sort_by_key(|a| std::cmp::Reverse(a.published));
    articles.truncate(MAX_ARTICLES);
}

fn dedup_key(a: &Article) -> String {
    if a.link.is_empty() {
        format!("t:{}", a.title.to_lowercase())
    } else {
        format!("l:{}", a.link.split(['?', '#']).next().unwrap_or(""))
    }
}

// ---- text ----

/// Plain text of markup from an answer: tags stripped (`script` and
/// `style` with their content), entities decoded, markup that was escaped
/// stripped too, control and invisible characters dropped, white space
/// folded, at most `max` characters.
pub fn plain(s: &str, max: usize) -> String {
    let once = decode_entities(&strip_tags(s));
    let text = if once.contains('<') {
        strip_tags(&once)
    } else {
        once
    };
    let mut out = String::with_capacity(text.len().min(max * 2));
    let mut count = 0;
    let mut space = true;
    for c in text.chars() {
        if count >= max {
            break;
        }
        if c.is_whitespace() {
            if !space {
                out.push(' ');
                count += 1;
                space = true;
            }
        } else if !c.is_control() && !invisible(c) {
            out.push(c);
            count += 1;
            space = false;
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Zero-width and direction-control characters: they draw nothing and can
/// reorder what follows.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

const BLOCK: [&str; 21] = [
    "p",
    "br",
    "div",
    "li",
    "ul",
    "ol",
    "tr",
    "td",
    "th",
    "table",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "section",
    "article",
    "hr",
    "figcaption",
];

fn strip_tags(s: &str) -> String {
    if !s.contains('<') {
        return s.to_owned();
    }
    let lower = s.to_ascii_lowercase();
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        let next = s[i..].find('<').map_or(b.len(), |p| i + p);
        out.push_str(&s[i..next]);
        i = next;
        if i >= b.len() {
            break;
        }
        let tag_like = b
            .get(i + 1)
            .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?'));
        if !tag_like {
            out.push('<');
            i += 1;
            continue;
        }
        if lower[i..].starts_with("<!--") {
            match lower[i + 4..].find("-->") {
                Some(e) => i += 4 + e + 3,
                None => break,
            }
            continue;
        }
        let closing = b[i + 1] == b'/';
        let name_at = i + 1 + usize::from(closing);
        let name: String = lower[name_at..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        let Some(end) = lower[i..].find('>').map(|e| i + e + 1) else {
            // Never closed: markup cut short, nothing to show.
            break;
        };
        if !closing && (name == "script" || name == "style") {
            let close = format!("</{name}");
            match lower[end..].find(&close) {
                Some(c) => {
                    let from = end + c;
                    i = lower[from..].find('>').map_or(b.len(), |e| from + e + 1);
                }
                None => break,
            }
            continue;
        }
        if BLOCK.contains(&name.as_str()) {
            out.push(' ');
        }
        i = end;
    }
    out
}

/// A few of HTML's named entities (the markup in feeds is XML, whose own
/// five are already decoded) and every numeric one.
fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest[1..]
            .find(';')
            .filter(|&n| n <= 10)
            .and_then(|n| entity(&rest[1..1 + n]).map(|c| (c, n + 2)));
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Latin-1 letters 0xC0-0xDF and 0xE0-0xFF, by HTML name.
const UPPER: [&str; 32] = [
    "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig", "Ccedil", "Egrave", "Eacute",
    "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml", "ETH", "Ntilde", "Ograve", "Oacute",
    "Ocirc", "Otilde", "Ouml", "times", "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute",
    "THORN", "szlig",
];
const LOWER: [&str; 32] = [
    "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil", "egrave", "eacute",
    "ecirc", "euml", "igrave", "iacute", "icirc", "iuml", "eth", "ntilde", "ograve", "oacute",
    "ocirc", "otilde", "ouml", "divide", "oslash", "ugrave", "uacute", "ucirc", "uuml", "yacute",
    "thorn", "yuml",
];

fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return char::from_u32(code).filter(|&c| c != '\0');
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '\u{2013}',
        "mdash" => '\u{2014}',
        "hellip" => '\u{2026}',
        "lsquo" => '\u{2018}',
        "rsquo" => '\u{2019}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        "laquo" => '\u{ab}',
        "raquo" => '\u{bb}',
        "bull" => '\u{2022}',
        "middot" => '\u{b7}',
        "copy" => '\u{a9}',
        "reg" => '\u{ae}',
        "deg" => '\u{b0}',
        "euro" => '\u{20ac}',
        "trade" => '\u{2122}',
        _ => {
            return match UPPER.iter().position(|n| *n == name) {
                Some(i) => char::from_u32(0xC0 + i as u32),
                None => LOWER
                    .iter()
                    .position(|n| *n == name)
                    .and_then(|i| char::from_u32(0xE0 + i as u32)),
            }
        }
    })
}

// ---- dates ----

/// A feed date: RFC 2822 (`Wed, 16 Dec 2026 13:09:55 -0300`, `GMT`) or
/// ISO 8601 (`2026-12-16T13:09:55Z`, `+00:00`, a fraction, or `2026-12-16
/// 13:09:55` as NewsData has it; no zone is UTC).
pub fn parse_date(s: &str) -> Option<SystemTime> {
    let s = s.trim();
    let secs = if s.as_bytes().get(4) == Some(&b'-') {
        iso(s)?
    } else {
        rfc2822(s)?
    };
    u64::try_from(secs)
        .ok()
        .map(|s| UNIX_EPOCH + Duration::from_secs(s))
}

fn civil(y: i64, mo: i64, d: i64, h: i64, mi: i64, se: i64) -> Option<i64> {
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = match mo {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    let ok = (1970..=9999).contains(&y)
        && (1..=dim).contains(&d)
        && (0..24).contains(&h)
        && (0..60).contains(&mi)
        && (0..=60).contains(&se);
    ok.then(|| crate::iptv::epg::days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se)
}

/// `hh:mm[:ss[.fff]]` at the start of `t`, and what follows.
fn clock(t: &str) -> Option<(i64, i64, i64, &str)> {
    let two = |s: &str| {
        (s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<i64>().ok())
            .flatten()
    };
    let h = two(t.get(..2)?)?;
    let rest = t.get(2..)?.strip_prefix(':')?;
    let m = two(rest.get(..2)?)?;
    let mut rest = rest.get(2..)?;
    let mut se = 0;
    if let Some(r) = rest.strip_prefix(':') {
        se = two(r.get(..2)?)?;
        rest = r.get(2..)?;
        if let Some(frac) = rest.strip_prefix('.') {
            let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
            rest = &frac[digits..];
        }
    }
    Some((h, m, se, rest))
}

/// `Z`, `±hh:mm`, `±hhmm`, `±hh`, a US zone name or nothing, in seconds.
fn zone(z: &str) -> Option<i64> {
    let z = z.trim();
    let hours = match z.to_ascii_uppercase().as_str() {
        "" | "Z" | "GMT" | "UT" | "UTC" => Some(0),
        "EDT" => Some(-4),
        "EST" | "CDT" => Some(-5),
        "CST" | "MDT" => Some(-6),
        "MST" | "PDT" => Some(-7),
        "PST" => Some(-8),
        _ => None,
    };
    if let Some(h) = hours {
        return Some(h * 3600);
    }
    let sign = match z.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits: String = z[1..].chars().filter(|c| *c != ':').collect();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m) = match digits.len() {
        2 => (digits.parse::<i64>().ok()?, 0),
        4 => (
            digits[..2].parse::<i64>().ok()?,
            digits[2..].parse::<i64>().ok()?,
        ),
        _ => return None,
    };
    Some(sign * (h * 3600 + m * 60))
}

fn iso(s: &str) -> Option<i64> {
    let num = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    if s.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let rest = s.get(10..)?.strip_prefix(['T', 't', ' '])?;
    let (h, mi, se, z) = clock(rest)?;
    Some(civil(y, mo, d, h, mi, se)? - zone(z)?)
}

fn rfc2822(s: &str) -> Option<i64> {
    let s = s.split_once(',').map_or(s, |(_, r)| r);
    let mut it = s.split_whitespace();
    let d: i64 = it.next()?.parse().ok()?;
    let mon = it.next()?.get(..3)?.to_ascii_lowercase();
    let mo = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|m| *m == mon)? as i64
        + 1;
    let y: i64 = it.next()?.parse().ok()?;
    let (h, mi, se, _) = clock(it.next()?)?;
    let off = zone(it.next().unwrap_or(""))?;
    Some(civil(y, mo, d, h, mi, se)? - off)
}
