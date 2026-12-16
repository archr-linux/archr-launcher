//! The +18 section's content (F018, F101, F104-F106): the two providers
//! KPlayer's "Seção +18" offered, read the way its `iptv_fetch.py` read
//! them (kaiaum01, GPL-2.0): PornHub's public webmasters API (categories,
//! orders, search) and the resolution of a video from its embed or watch
//! page; XVideos' own pages (tags, best, new, search) and the stream a
//! video page names; and, from the owner's request of 2026-12-16, two
//! more read from their public pages: xHamster (the lists the page
//! carries as JSON, the HLS master its video page preloads) and SxyPrn
//! (the cards of its list pages, the file path of a post page). Only the
//! providers' own hosts ([`ALLOWED_HOSTS`]), only https, never an IP
//! address or a private network.
//!
//! Nothing here runs unless the gate is open: every call that reaches the
//! network takes an [`AdultPass`], which only
//! [`crate::screens::adult::pass`] makes, while the section is open. What
//! is fetched goes through [`adult_net`]: the app's remote client (no
//! internal addresses) behind the allow-list, with no disk cache, so
//! nothing of it lands where the rest of the player keeps its copies. A
//! [`Session`] holds the lists in memory, bounded, and is emptied when the
//! section is locked.
use crate::net::Net;
use crate::screens::adult::AdultPass;
use archr_player_proto::{Header, Variant};
use archr_scraper::{Http, NetError, Response};
use serde_json::Value;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

/// KPlayer's two providers (F018) and the two the owner added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provider {
    PornHub,
    XVideos,
    XHamster,
    SxyPrn,
}

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::PornHub,
        Provider::XVideos,
        Provider::XHamster,
        Provider::SxyPrn,
    ];

    /// Its own name, as the provider writes it.
    pub fn name(self) -> &'static str {
        match self {
            Provider::PornHub => "PornHub",
            Provider::XVideos => "XVideos",
            Provider::XHamster => "xHamster",
            Provider::SxyPrn => "SxyPrn",
        }
    }

    /// The two letters of its grey tile (s12i).
    pub fn mark(self) -> &'static str {
        match self {
            Provider::PornHub => "PH",
            Provider::XVideos => "XV",
            Provider::XHamster => "XH",
            Provider::SxyPrn => "SX",
        }
    }

    /// Its home page: the Referer its video hosts expect (F101).
    pub fn referer(self) -> &'static str {
        match self {
            Provider::PornHub => "https://www.pornhub.com/",
            Provider::XVideos => "https://www.xvideos.com/",
            Provider::XHamster => "https://xhamster.com/",
            Provider::SxyPrn => "https://sxyprn.com/",
        }
    }
}

/// The hosts the section may reach, and their subdomains (F106,
/// KPlayer's `ADULT_ALLOWED_HOST_SUFFIXES`, then xHamster's pages and its
/// `xhcdn.com` pictures and HLS, SxyPrn's pages and the
/// `trafficdeposit.com` pictures and files its posts redirect to).
pub const ALLOWED_HOSTS: [&str; 9] = [
    "pornhub.com",
    "phncdn.com",
    "xvideos.com",
    "xvideos-cdn.com",
    "xnxx-cdn.com",
    "xhamster.com",
    "xhcdn.com",
    "sxyprn.com",
    "trafficdeposit.com",
];

/// The User-Agent sent with the streams (KPlayer's, F101); the pages are
/// read with the app's own.
pub const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 \
(KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// The longest search sent (KPlayer's 80 characters).
pub const MAX_SEARCH: usize = 80;
/// Videos kept from one list (KPlayer asks page 1 only: 30 to 48).
pub const MAX_ITEMS: usize = 60;
/// Categories or tags kept (XVideos: the 160 biggest tags, as KPlayer).
pub const MAX_CATEGORIES: usize = 300;
pub const XV_TOP_TAGS: usize = 160;
/// The longest answer of the API (a list measured 160 KiB).
pub const API_LIMIT: u64 = 1024 * 1024;
/// The longest page (a watch page measured 1.6 MiB).
pub const PAGE_LIMIT: u64 = 4 * 1024 * 1024;
/// The longest HLS master playlist.
pub const MASTER_LIMIT: u64 = 64 * 1024;
/// Variants read from one master playlist.
const MAX_VARIANTS: usize = 32;
/// The longest title kept.
const MAX_TITLE: usize = 160;
/// Lists a [`Session`] keeps in memory.
pub const LIST_CACHE: usize = 8;

const PH_API: &str = "https://www.pornhub.com/webmasters";
const PH_WATCH: &str = "https://www.pornhub.com/view_video.php?viewkey=";
const PH_EMBED: &str = "https://www.pornhub.com/embed/";
const XV: &str = "https://www.xvideos.com";
const XH: &str = "https://xhamster.com";
const SX: &str = "https://sxyprn.com";

/// An https URL on one of [`ALLOWED_HOSTS`] or a subdomain: a plain
/// lowercase host name (so no IP literal, no port, no user), no fragment,
/// quote, backslash, space or control character.
pub fn allowed(url: &str) -> bool {
    archr_scraper::trusted_on(url, &ALLOWED_HOSTS)
}

/// The network of the section: `http` (the app's remote client, which
/// refuses internal addresses) behind [`allowed`], and no disk cache.
pub fn adult_net(http: Arc<dyn Http>) -> Net {
    Net::new(
        Arc::new(OnlyAllowed(http)),
        PathBuf::from("/nonexistent/arch-player-adult"),
        0,
    )
}

/// Refuses every URL [`allowed`] refuses, before any request.
struct OnlyAllowed(Arc<dyn Http>);

impl Http for OnlyAllowed {
    fn get(&self, url: &str, limit: u64, cancel: &AtomicBool) -> Result<Response, NetError> {
        if !allowed(url) {
            return Err(NetError::Failed);
        }
        self.0.get(url, limit, cancel)
    }
}

/// One video of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdultItem {
    pub provider: Provider,
    pub title: String,
    /// Its page on the provider (what [`resolve`] reads).
    pub page: String,
    pub thumb: Option<String>,
    /// Seconds.
    pub runtime: Option<u32>,
}

/// PornHub's orders (KPlayer's `ord:` rows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhOrder {
    MostViewed,
    Newest,
    Rating,
}

/// What a PornHub list asks the API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhQuery {
    Top(PhOrder),
    Category(String),
    Search(String),
}

/// An XVideos list page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XvPath {
    Home,
    Best,
    New,
    Tag(String),
    Search(String),
}

/// An xHamster list page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XhPath {
    Home,
    Best,
    New,
    Category(String),
    Search(String),
}

/// A SxyPrn list page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SxPath {
    Viewed,
    New,
    Best,
    Tag(String),
    Search(String),
}

/// A list of any provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    Ph(PhQuery),
    Xv(XvPath),
    Xh(XhPath),
    Sx(SxPath),
}

/// The search as sent: controls out, trimmed, at most [`MAX_SEARCH`]
/// characters.
pub fn search_text(q: &str) -> String {
    clean(q).chars().take(MAX_SEARCH).collect::<String>()
}

/// `s` with only `[A-Za-z0-9_-]`, at most 60 (KPlayer's slugs).
fn slug(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(60)
        .collect()
}

/// The API's address for `q`: page 1, medium thumbnails, as KPlayer.
pub fn ph_search_url(q: &PhQuery) -> String {
    let mut url = format!("{PH_API}/search?thumbsize=medium&page=1");
    match q {
        PhQuery::Top(order) => {
            let o = match order {
                PhOrder::MostViewed => "mostviewed",
                PhOrder::Newest => "newest",
                PhOrder::Rating => "rating",
            };
            url += &format!("&ordering={o}&period=weekly");
        }
        PhQuery::Category(c) => {
            url += &format!(
                "&category={}&ordering=mostviewed&period=weekly",
                slug(c).to_ascii_lowercase()
            );
        }
        PhQuery::Search(s) => {
            url += &format!(
                "&search={}&ordering=mostviewed",
                archr_scraper::encode(&search_text(s))
            );
        }
    }
    url
}

/// XVideos' page for `p`.
pub fn xv_url(p: &XvPath) -> String {
    match p {
        XvPath::Home => format!("{XV}/"),
        XvPath::Best => format!("{XV}/best/"),
        XvPath::New => format!("{XV}/new/1"),
        XvPath::Tag(t) => {
            let t = slug(t).to_ascii_lowercase();
            if t.is_empty() {
                format!("{XV}/")
            } else {
                format!("{XV}/tags/{t}")
            }
        }
        XvPath::Search(s) => format!("{XV}/?k={}", archr_scraper::encode(&search_text(s))),
    }
}

/// xHamster's page for `p`.
pub fn xh_url(p: &XhPath) -> String {
    match p {
        XhPath::Home => format!("{XH}/"),
        XhPath::Best => format!("{XH}/best"),
        XhPath::New => format!("{XH}/newest"),
        XhPath::Category(c) => {
            let c = slug(c).to_ascii_lowercase();
            if c.is_empty() {
                format!("{XH}/")
            } else {
                format!("{XH}/categories/{c}")
            }
        }
        XhPath::Search(s) => format!("{XH}/search/{}", archr_scraper::encode(&search_text(s))),
    }
}

/// SxyPrn's page for `p`. The site reads a search as ASCII words joined by
/// "-" (`/big-tits.html`; anything else it drops), so that is what is
/// asked; a text with no such word asks the newest.
pub fn sx_url(p: &SxPath) -> String {
    match p {
        SxPath::Viewed => format!("{SX}/popular/top-viewed.html"),
        SxPath::New => format!("{SX}/new.html"),
        SxPath::Best => format!("{SX}/popular/top-pop.html"),
        SxPath::Tag(t) => {
            let t = slug(t).to_ascii_lowercase();
            if t.is_empty() {
                format!("{SX}/new.html")
            } else {
                format!("{SX}/{t}.html")
            }
        }
        SxPath::Search(s) => {
            let words: Vec<String> = search_text(s)
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(str::to_ascii_lowercase)
                .collect();
            let q: String = words.join("-").chars().take(60).collect();
            let q = q.trim_end_matches('-');
            if q.is_empty() {
                format!("{SX}/new.html")
            } else {
                format!("{SX}/{q}.html")
            }
        }
    }
}

/// The tallest picture the console plays well here (KPlayer's choice for
/// the R36S): 720 on the RK3562, 480 on the RK3326 (`compatible` is
/// /proc/device-tree/compatible).
pub fn max_height_for(compatible: &str) -> u32 {
    if compatible
        .split('\0')
        .any(|c| c.trim() == "rockchip,rk3562")
    {
        720
    } else {
        480
    }
}

/// The headers a provider's video hosts are sent (F101): its Referer and
/// KPlayer's browser User-Agent, nothing else.
pub fn headers(p: Provider) -> Vec<Header> {
    vec![
        Header {
            name: "Referer".into(),
            value: p.referer().into(),
        },
        Header {
            name: "User-Agent".into(),
            value: BROWSER_UA.into(),
        },
    ]
}

// ---------- text ----------

/// Named entities the pages use (Latin letters and punctuation).
const ENTITIES: &[(&str, &str)] = &[
    ("amp", "&"),
    ("quot", "\""),
    ("apos", "'"),
    ("lt", "<"),
    ("gt", ">"),
    ("nbsp", " "),
    ("aacute", "á"),
    ("eacute", "é"),
    ("iacute", "í"),
    ("oacute", "ó"),
    ("uacute", "ú"),
    ("Aacute", "Á"),
    ("Eacute", "É"),
    ("Iacute", "Í"),
    ("Oacute", "Ó"),
    ("Uacute", "Ú"),
    ("agrave", "à"),
    ("acirc", "â"),
    ("ecirc", "ê"),
    ("ocirc", "ô"),
    ("atilde", "ã"),
    ("otilde", "õ"),
    ("ccedil", "ç"),
    ("Ccedil", "Ç"),
    ("ntilde", "ñ"),
    ("auml", "ä"),
    ("euml", "ë"),
    ("iuml", "ï"),
    ("ouml", "ö"),
    ("uuml", "ü"),
];

/// `s` with its HTML entities decoded (unknown ones kept as they are).
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest[1..].find(';').map(|e| e + 1).filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let name = &rest[1..e];
            let ch = if let Some(num) = name.strip_prefix('#') {
                let n = match num.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => num.parse().ok(),
                };
                n.and_then(char::from_u32).map(String::from)
            } else {
                ENTITIES
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| (*v).to_owned())
            };
            ch.map(|c| (c, e + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push_str(&c);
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

/// Controls out (as spaces), spaces folded, trimmed, at most
/// [`MAX_TITLE`] characters.
pub fn clean(s: &str) -> String {
    let spaced: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    spaced
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_TITLE)
        .collect()
}

/// Python's `str.title()`: a capital after every non-letter.
fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if c.is_alphabetic() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}

/// A video's id as KPlayer accepts it: `[A-Za-z0-9_-]{4,40}`.
fn valid_id(id: &str) -> bool {
    (4..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// "12:40", "1:02:03" (PornHub), "12 min", "1 h 5 min", "45 sec"
/// (XVideos) in seconds.
pub fn runtime(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.contains(':') {
        let mut total: u32 = 0;
        for part in s.split(':') {
            let n: u32 = part.trim().parse().ok()?;
            total = total.checked_mul(60)?.checked_add(n)?;
        }
        return Some(total);
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let mut total: u32 = 0;
    let mut i = 0;
    while i < words.len() {
        let n: u32 = words[i].parse().ok()?;
        let unit = words.get(i + 1).copied().unwrap_or("");
        let mul = match unit {
            u if u.starts_with('h') => 3600,
            u if u.starts_with("min") => 60,
            u if u.starts_with('s') => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(mul)?)?;
        i += 2;
    }
    Some(total)
}

// ---------- PornHub ----------

/// The API's categories: (slug, label), one per slug, in name order.
pub fn parse_ph_categories(body: &[u8]) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for c in v
        .get("categories")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(raw) = c.get("category").and_then(Value::as_str) else {
            continue;
        };
        let raw = clean(raw).to_lowercase();
        let mapped: String = raw
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let s = mapped.trim_matches('-').to_owned();
        if s.is_empty() || s.len() > 60 || out.iter().any(|(k, _)| *k == s) {
            continue;
        }
        let label = title_case(&s.replace(['-', '_'], " "));
        let label = clean(&label);
        out.push((s, label));
        if out.len() >= MAX_CATEGORIES {
            break;
        }
    }
    out.sort_by_key(|(_, l)| l.to_lowercase());
    out
}

/// The API's videos, at most [`MAX_ITEMS`], one per id.
pub fn parse_ph_videos(body: &[u8]) -> Vec<AdultItem> {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let mut out: Vec<AdultItem> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for v in v
        .get("videos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if out.len() >= MAX_ITEMS {
            break;
        }
        let Some(id) = v.get("video_id").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if !valid_id(id) || ids.iter().any(|i| i == id) {
            continue;
        }
        let title = clean(&unescape(
            v.get("title").and_then(Value::as_str).unwrap_or_default(),
        ));
        let thumb = ["default_thumb", "thumb"]
            .iter()
            .filter_map(|k| v.get(*k).and_then(Value::as_str))
            .map(str::trim)
            .find(|t| !t.is_empty())
            .filter(|t| allowed(t))
            .map(str::to_owned);
        let runtime = v.get("duration").and_then(Value::as_str).and_then(runtime);
        ids.push(id.to_owned());
        out.push(AdultItem {
            provider: Provider::PornHub,
            title: if title.is_empty() {
                id.to_owned()
            } else {
                title
            },
            page: format!("{PH_WATCH}{id}"),
            thumb,
            runtime,
        });
    }
    out
}

/// The JSON array right after `marker` in `text` (strings and escapes
/// followed, so a `]` inside one does not end it).
fn array_after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let at = text.find(marker)? + marker.len();
    let start = at + text[at..].find('[')?;
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    for (i, b) in text.as_bytes()[start..].iter().enumerate() {
        if in_str {
            match b {
                _ if esc => esc = false,
                b'\\' => esc = true,
                b'"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start..=start + i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// A PornHub page's streams (`mediaDefinitions`): (height, URL), on the
/// allowed hosts, without the `get_media` lookups (they need the session
/// cookies the fetch layer does not keep).
pub fn ph_streams(html: &str) -> Vec<(u32, String)> {
    let Some(arr) = array_after(html, "\"mediaDefinitions\"") else {
        return Vec::new();
    };
    let Ok(Value::Array(defs)) = serde_json::from_str::<Value>(arr) else {
        return Vec::new();
    };
    let mut out: Vec<(u32, String)> = Vec::new();
    for d in defs.iter().take(MAX_VARIANTS) {
        let Some(url) = d.get("videoUrl").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if url.contains("/video/get_media") || !allowed(url) || out.iter().any(|(_, u)| u == url) {
            continue;
        }
        let height = match d.get("quality") {
            Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
            Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
            _ => 0,
        };
        out.push((height, url.to_owned()));
    }
    out
}

/// The tallest of `streams` no taller than `max`; else the lowest. Those
/// of unknown height only when nothing else is there.
pub fn pick(streams: &[(u32, String)], max: u32) -> Option<String> {
    let known: Vec<&(u32, String)> = streams.iter().filter(|(h, _)| *h > 0).collect();
    if known.is_empty() {
        return streams.first().map(|(_, u)| u.clone());
    }
    known
        .iter()
        .filter(|(h, _)| *h <= max)
        .max_by_key(|(h, _)| *h)
        .or_else(|| known.iter().min_by_key(|(h, _)| *h))
        .map(|(_, u)| u.clone())
}

/// `streams` as an item's sizes (Qualidade): one per known height,
/// `chosen` for its own, tallest first; fewer than two give none.
pub fn sizes(streams: &[(u32, String)], chosen: &str) -> Vec<Variant> {
    let mut out: Vec<Variant> = Vec::new();
    for (h, url) in streams.iter().filter(|(h, u)| *h > 0 && allowed(u)) {
        match out.iter_mut().find(|v| v.height == *h) {
            Some(v) if url == chosen => v.path = Some(url.clone()),
            Some(_) => {}
            None => out.push(Variant {
                height: *h,
                bitrate: None,
                path: Some(url.clone()),
            }),
        }
    }
    if out.len() < 2 {
        return Vec::new();
    }
    out.sort_by_key(|v| std::cmp::Reverse(v.height));
    out.truncate(archr_player_proto::MAX_VARIANTS);
    out
}

// ---------- XVideos ----------

/// The tags page's tags: (slug, label), the [`XV_TOP_TAGS`] with most
/// videos, in name order.
pub fn parse_xv_tags(html: &str) -> Vec<(String, String)> {
    let mut found: Vec<(u64, String, String)> = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("<a href=\"/tags/") {
        rest = &rest[at + "<a href=\"/tags/".len()..];
        let Some(end) = rest.find('"') else {
            break;
        };
        let raw = &rest[..end];
        rest = &rest[end..];
        let s = raw.to_ascii_lowercase();
        if s.is_empty()
            || s.len() > 60
            || !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            || found.iter().any(|(_, k, _)| *k == s)
        {
            continue;
        }
        let close = rest.find("</a>").unwrap_or(rest.len());
        let inner = &rest[..close];
        let name = between(inner, "<b>", "</b>").unwrap_or_default();
        let count = between(inner, "<span", "</span>")
            .and_then(|s| s.split_once('>').map(|(_, n)| n))
            .map(|n| n.chars().filter(char::is_ascii_digit).collect::<String>())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        let label = clean(&title_case(&unescape(name).replace('-', " ")));
        if label.is_empty() {
            continue;
        }
        found.push((count, s, label));
        if found.len() >= MAX_CATEGORIES * 8 {
            break;
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.truncate(XV_TOP_TAGS);
    let mut out: Vec<(String, String)> = found.into_iter().map(|(_, s, l)| (s, l)).collect();
    out.sort_by_key(|(_, l)| l.to_lowercase());
    out
}

/// The text between the first `open` and the `close` after it.
fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let a = s.find(open)? + open.len();
    let b = a + s[a..].find(close)?;
    Some(&s[a..b])
}

/// The value of attribute `name` (`name="..."`) in `s`.
fn attr<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    between(s, &format!("{name}=\""), "\"")
}

/// The value of attribute `name` written with single quotes (`name='...'`).
fn attr_sq<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    between(s, &format!("{name}='"), "'")
}

/// A list page's videos (`<div id="video_...">` cards), at most
/// [`MAX_ITEMS`], one per id.
pub fn parse_xv_cards(html: &str) -> Vec<AdultItem> {
    let mut out: Vec<AdultItem> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for block in html.split("<div id=\"video_").skip(1) {
        if out.len() >= MAX_ITEMS {
            break;
        }
        let Some((id, card)) = block.split_once('"') else {
            continue;
        };
        if !valid_id(id) || ids.iter().any(|i| i == id) {
            continue;
        }
        let card = match card.char_indices().nth(4000) {
            Some((at, _)) => &card[..at],
            None => card,
        };
        let title = card
            .find("<p class=\"title\">")
            .and_then(|at| attr(&card[at..], "title"))
            .or_else(|| attr(card, "alt"))
            .map(|t| clean(&unescape(t)))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| id.to_owned());
        let thumb = attr(card, "data-src")
            .map(|t| unescape(t).trim().to_owned())
            .filter(|t| allowed(t));
        let runtime = between(card, "<span class=\"duration\">", "</span>").and_then(runtime);
        ids.push(id.to_owned());
        out.push(AdultItem {
            provider: Provider::XVideos,
            title,
            page: format!("{XV}/video.{id}/v"),
            thumb,
            runtime,
        });
    }
    out
}

/// What an XVideos video page names: its HLS master, its high and low MP4.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XvMedia {
    pub hls: Option<String>,
    pub high: Option<String>,
    pub low: Option<String>,
}

/// The page's `html5player.setVideo...('...')` calls, the allowed ones.
pub fn xv_media(html: &str) -> XvMedia {
    let get = |call: &str| {
        between(html, &format!("html5player.{call}('"), "'")
            .map(|u| u.trim().to_owned())
            .filter(|u| allowed(u))
    };
    XvMedia {
        hls: get("setVideoHLS"),
        high: get("setVideoUrlHigh"),
        low: get("setVideoUrlLow"),
    }
}

/// A master playlist's variants: (height, URL), relative ones resolved
/// against `base`, only the allowed ones.
pub fn hls_variants(master: &str, base: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut height: Option<u32> = None;
    for line in master.lines().map(str::trim) {
        if out.len() >= MAX_VARIANTS {
            break;
        }
        if let Some(info) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            height = info
                .split(',')
                .find_map(|kv| kv.trim().strip_prefix("RESOLUTION="))
                .and_then(|r| r.split_once('x'))
                .and_then(|(_, h)| h.trim().parse().ok())
                .or(Some(0));
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(h) = height.take() else {
            continue;
        };
        let url = join(base, line);
        if allowed(&url) {
            out.push((h, url));
        }
    }
    out
}

/// `uri` against the playlist at `base`.
fn join(base: &str, uri: &str) -> String {
    if uri.starts_with("https://") || uri.starts_with("http://") {
        return uri.to_owned();
    }
    let path_end = base.find('?').unwrap_or(base.len());
    let base = &base[..path_end];
    if let Some(rooted) = uri.strip_prefix('/') {
        let origin_end = base
            .strip_prefix("https://")
            .and_then(|r| r.find('/'))
            .map_or(base.len(), |i| i + "https://".len());
        return format!("{}/{rooted}", &base[..origin_end]);
    }
    match base.rfind('/') {
        Some(i) => format!("{}/{uri}", &base[..i]),
        None => uri.to_owned(),
    }
}

// ---------- xHamster ----------

/// A page's `"videoThumbProps":[...]` (the list the page draws, in the
/// JSON it carries as `window.initials`): at most [`MAX_ITEMS`] videos, one
/// per page, https pages of xHamster's `/videos/` only.
pub fn parse_xh_videos(html: &str) -> Vec<AdultItem> {
    const MARK: &str = "\"videoThumbProps\"";
    let mut rest = html;
    while let Some(at) = rest.find(MARK) {
        rest = &rest[at..];
        if let Some(Ok(Value::Array(list))) = array_after(rest, MARK).map(serde_json::from_str) {
            let items = xh_items(&list);
            if !items.is_empty() {
                return items;
            }
        }
        rest = &rest[MARK.len()..];
    }
    Vec::new()
}

fn xh_items(list: &[Value]) -> Vec<AdultItem> {
    let mut out: Vec<AdultItem> = Vec::new();
    for v in list {
        if out.len() >= MAX_ITEMS {
            break;
        }
        let page = v
            .get("pageURL")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if v.get("videoType").and_then(Value::as_str) != Some("video")
            || !page.starts_with("https://xhamster.com/videos/")
            || !allowed(page)
            || out.iter().any(|i| i.page == page)
        {
            continue;
        }
        let title = clean(&unescape(
            v.get("title").and_then(Value::as_str).unwrap_or_default(),
        ));
        let thumb = v
            .get("thumbURL")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| allowed(t))
            .map(str::to_owned);
        let runtime = v
            .get("duration")
            .and_then(Value::as_u64)
            .filter(|d| *d > 0)
            .and_then(|d| u32::try_from(d).ok());
        out.push(AdultItem {
            provider: Provider::XHamster,
            title: if title.is_empty() {
                "xHamster".into()
            } else {
                title
            },
            page: page.to_owned(),
            thumb,
            runtime,
        });
    }
    out
}

/// The categories page's: (slug, label), one per slug, in name order. The
/// page lists each as a small `channelModel` object; language groups and
/// anything that is not `/categories/<slug>` are left out.
pub fn parse_xh_categories(html: &str) -> Vec<(String, String)> {
    const OPEN: &str = "{\"modelName\":\"channelModel\"";
    let mut out: Vec<(String, String)> = Vec::new();
    for chunk in html.split(OPEN).skip(1) {
        let Some(end) = chunk.find('}') else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&format!("{OPEN}{}", &chunk[..=end])) else {
            continue;
        };
        if v.get("isLanguageGroup").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(slug) = v
            .get("url")
            .and_then(Value::as_str)
            .and_then(|u| u.strip_prefix("https://xhamster.com/categories/"))
        else {
            continue;
        };
        let label = clean(&unescape(
            v.get("name").and_then(Value::as_str).unwrap_or_default(),
        ));
        if label.is_empty()
            || slug.is_empty()
            || slug.len() > 60
            || !slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
            || out.iter().any(|(k, _)| k == slug)
        {
            continue;
        }
        out.push((slug.to_owned(), label));
        if out.len() >= MAX_CATEGORIES {
            break;
        }
    }
    out.sort_by_key(|(_, l)| l.to_lowercase());
    out
}

/// The HLS master of an xHamster video page, H.264 files: the page
/// preloads its playlist template (`.../_TPL_.av1.mp4.m3u8`, or `.h264.`
/// for newer videos); the `_TPL_.h264.mp4.m3u8` of the same directory is
/// the master that lists the sizes (the AV1 files are not what this
/// console decodes well).
pub fn xh_master(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(at) = rest.find("_TPL_.") {
        let start = rest[..at].rfind('"').map_or(0, |q| q + 1);
        let tail = &rest[at..];
        let end = tail.find('"').unwrap_or(tail.len());
        let url = format!("{}{}", &rest[start..at], &tail[..end]);
        for codec in ["av1", "h264"] {
            if let Some(dir) = url
                .strip_suffix(&format!("_TPL_.{codec}.mp4.m3u8"))
                .filter(|d| d.starts_with("https://"))
            {
                let master = format!("{dir}_TPL_.h264.mp4.m3u8");
                if allowed(&master) {
                    return Some(master);
                }
            }
        }
        rest = &tail["_TPL_.".len()..];
    }
    None
}

// ---------- SxyPrn ----------

/// Post links read from one page (a card holds two).
const MAX_LINKS: usize = 1024;

/// A post's id in `href='/post/<id>.html...`.
fn post_id(rest: &str) -> Option<&str> {
    let id = rest.split_once(".html")?.0;
    valid_id(id).then_some(id)
}

/// The text of a post link as the site writes it ("{New} Name
/// https://... (2026) #Tag"): without its badges `{..}`, links and
/// hashtags.
fn sx_title(raw: &str) -> String {
    let text = unescape(raw);
    let mut out: Vec<&str> = Vec::new();
    let mut badge = false;
    for w in text.split_whitespace() {
        if badge {
            badge = !w.ends_with('}');
            continue;
        }
        if w.starts_with('{') {
            badge = !w.ends_with('}');
            continue;
        }
        if w.starts_with('#') || w.contains("://") || w.starts_with("www.") {
            continue;
        }
        out.push(w);
    }
    clean(&out.join(" "))
}

/// A list page's posts (`<a href='/post/<id>.html...'>` cards, in the
/// layout served to the app's own User-Agent and in the desktop one), at
/// most [`MAX_ITEMS`], one per id. A search the site answers with "0
/// videos" is empty: it pads the page with others.
pub fn parse_sx_cards(html: &str) -> Vec<AdultItem> {
    if between(html, "<title>", "</title>").is_some_and(|t| t.contains(" - 0 videos on")) {
        return Vec::new();
    }
    const HREF: &str = "href='/post/";
    // (id, title from a link that has one, picture, length)
    let mut found: Vec<(String, Option<String>, Option<String>, Option<u32>)> = Vec::new();
    let starts: Vec<usize> = html
        .match_indices(HREF)
        .map(|(i, _)| i)
        .take(MAX_LINKS)
        .collect();
    for (n, at) in starts.iter().enumerate() {
        let Some(id) = post_id(&html[at + HREF.len()..]) else {
            continue;
        };
        if found.len() >= MAX_ITEMS && !found.iter().any(|f| f.0 == id) {
            break;
        }
        let mut end = starts.get(n + 1).copied().unwrap_or(html.len());
        end = end.min(at + 6000);
        while !html.is_char_boundary(end) {
            end -= 1;
        }
        // The link's own tag: from its `<a` to its `>`.
        let tag_start = html[..*at].rfind("<a").unwrap_or(*at);
        let tag_end = html[*at..].find('>').map_or(html.len(), |e| at + e);
        let tag = &html[tag_start..tag_end];
        let title = attr_sq(tag, "title")
            .map(sx_title)
            .filter(|t| !t.is_empty());
        let body = &html[*at..end];
        let thumb = attr_sq(body, "data-src")
            .map(|t| unescape(t).trim().to_owned())
            .map(|t| match t.strip_prefix("//") {
                Some(r) => format!("https://{r}"),
                None => t,
            })
            .filter(|t| allowed(t));
        let runtime = body.find("duration_small").and_then(|d| {
            let tail = &body[d..];
            let text = tail.split_once("'>")?.1.split_once("</span>")?.0;
            runtime(text)
        });
        match found.iter_mut().find(|f| f.0 == id) {
            Some(f) => {
                f.1 = f.1.take().or(title);
                f.2 = f.2.take().or(thumb);
                f.3 = f.3.or(runtime);
            }
            None => found.push((id.to_owned(), title, thumb, runtime)),
        }
    }
    found
        .into_iter()
        .take(MAX_ITEMS)
        .map(|(id, title, thumb, runtime)| AdultItem {
            provider: Provider::SxyPrn,
            title: title.unwrap_or_else(|| id.clone()),
            page: format!("{SX}/post/{id}.html"),
            thumb,
            runtime,
        })
        .collect()
}

/// The home page's "Popular HashTags": (slug, label), in name order, one
/// per slug.
pub fn parse_sx_tags(html: &str) -> Vec<(String, String)> {
    let mut found: Vec<(u64, String, String)> = Vec::new();
    let mut parts = html.split("<div class='htag_el'>");
    let mut before = parts.next().unwrap_or_default();
    for block in parts {
        let slug = before
            .rfind("href='/")
            .map(|i| &before[i + "href='/".len()..])
            .and_then(|r| r.split_once(".html"))
            .map(|(s, _)| s.to_ascii_lowercase());
        before = block;
        let Some(slug) = slug.filter(|s| {
            !s.is_empty()
                && s.len() <= 60
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        }) else {
            continue;
        };
        let label = between(block, "htag_el_tag'>#", "</span>")
            .map(|l| clean(&unescape(l)))
            .unwrap_or_default();
        let count: u64 = between(block, "htag_el_count'>", " videos")
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or(0);
        if label.is_empty() || found.iter().any(|(_, k, _)| *k == slug) {
            continue;
        }
        found.push((count, slug, label));
        if found.len() >= MAX_CATEGORIES {
            break;
        }
    }
    let mut out: Vec<(String, String)> = found.into_iter().map(|(_, s, l)| (s, l)).collect();
    out.sort_by_key(|(_, l)| l.to_lowercase());
    out
}

/// The sum of the digits of `s` (the page's `ssut51`).
fn digit_sum(s: &str) -> u64 {
    s.bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| u64::from(b - b'0'))
        .sum()
}

/// Base64 as the page's `boo` writes it: `+` as `-`, `/` as `_`, `=` as `.`.
fn base64_dot(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('.');
            }
        }
    }
    out
}

/// The file of a post page: its `data-vnfo` names `/cdn/<c>/<a>/<b>/<stamp>/
/// <x>/<y>.vid`, and the page's own script turns that into the address the
/// player asks (`/cdn8/<base64 of "<digits of x>-sxyprn.com-<digits of
/// y>">/<c>/<a>/<b>/<stamp less both sums>/<x>/<y>.vid`, which redirects to
/// the video's host). `id` is the post; the only path the page lists is
/// taken when it names another id.
pub fn sx_stream(html: &str, id: &str) -> Option<String> {
    let raw = between(html, "data-vnfo='", "'")?;
    let Value::Object(map) = serde_json::from_str::<Value>(&unescape(raw)).ok()? else {
        return None;
    };
    let path = map.get(id).and_then(Value::as_str)?;
    let parts: Vec<&str> = path.split('/').collect();
    let ok = parts.len() == 8
        && parts[0].is_empty()
        && parts[1] == "cdn"
        && parts[2..].iter().all(|p| {
            p.len() <= 200
                && p.bytes().any(|b| b.is_ascii_alphanumeric())
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        })
        && parts[7].ends_with(".vid")
        && parts[5].bytes().all(|b| b.is_ascii_digit());
    if !ok {
        return None;
    }
    let (a, b) = (digit_sum(parts[6]), digit_sum(parts[7]));
    let stamp = parts[5].parse::<u64>().ok()?.checked_sub(a + b)?;
    let key = base64_dot(format!("{a}-sxyprn.com-{b}").as_bytes());
    let url = format!(
        "{SX}/cdn8/{key}/{}/{}/{}/{stamp}/{}/{}",
        parts[2], parts[3], parts[4], parts[6], parts[7]
    );
    allowed(&url).then_some(url)
}

// ---------- the network (only with the gate's pass) ----------

/// Copies are never kept: every read asks the provider.
fn fetch(net: &Net, url: &str, limit: u64, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    if !allowed(url) {
        return Err("address outside the allowed hosts".into());
    }
    net.get(url, Duration::ZERO, limit, true, cancel)
        .map(|f| f.body)
        .map_err(|e| format!("network: {e:?}"))
}

/// PornHub's categories (F104).
pub fn ph_categories(
    net: &Net,
    _open: &AdultPass,
    cancel: &AtomicBool,
) -> Result<Vec<(String, String)>, String> {
    let body = fetch(net, &format!("{PH_API}/categories"), API_LIMIT, cancel)?;
    Ok(parse_ph_categories(&body))
}

/// A PornHub list: an order, a category or a search (F104).
pub fn ph_search(
    net: &Net,
    _open: &AdultPass,
    q: &PhQuery,
    cancel: &AtomicBool,
) -> Result<Vec<AdultItem>, String> {
    let body = fetch(net, &ph_search_url(q), API_LIMIT, cancel)?;
    Ok(parse_ph_videos(&body))
}

/// XVideos' tags (F105).
pub fn xv_tags(
    net: &Net,
    _open: &AdultPass,
    cancel: &AtomicBool,
) -> Result<Vec<(String, String)>, String> {
    let body = fetch(net, &format!("{XV}/tags"), PAGE_LIMIT, cancel)?;
    Ok(parse_xv_tags(&String::from_utf8_lossy(&body)))
}

/// An XVideos list: home, best, new, a tag or a search (F105).
pub fn xv_list(
    net: &Net,
    _open: &AdultPass,
    p: &XvPath,
    cancel: &AtomicBool,
) -> Result<Vec<AdultItem>, String> {
    let body = fetch(net, &xv_url(p), PAGE_LIMIT, cancel)?;
    Ok(parse_xv_cards(&String::from_utf8_lossy(&body)))
}

/// xHamster's categories (the page's own list).
pub fn xh_categories(
    net: &Net,
    _open: &AdultPass,
    cancel: &AtomicBool,
) -> Result<Vec<(String, String)>, String> {
    let body = fetch(net, &format!("{XH}/categories"), PAGE_LIMIT, cancel)?;
    Ok(parse_xh_categories(&String::from_utf8_lossy(&body)))
}

/// An xHamster list: home, best, new, a category or a search.
pub fn xh_list(
    net: &Net,
    _open: &AdultPass,
    p: &XhPath,
    cancel: &AtomicBool,
) -> Result<Vec<AdultItem>, String> {
    let body = fetch(net, &xh_url(p), PAGE_LIMIT, cancel)?;
    Ok(parse_xh_videos(&String::from_utf8_lossy(&body)))
}

/// SxyPrn's tags (its home page's popular hashtags).
pub fn sx_tags(
    net: &Net,
    _open: &AdultPass,
    cancel: &AtomicBool,
) -> Result<Vec<(String, String)>, String> {
    let body = fetch(net, &format!("{SX}/"), PAGE_LIMIT, cancel)?;
    Ok(parse_sx_tags(&String::from_utf8_lossy(&body)))
}

/// A SxyPrn list: most viewed, new, best, a tag or a search.
pub fn sx_list(
    net: &Net,
    _open: &AdultPass,
    p: &SxPath,
    cancel: &AtomicBool,
) -> Result<Vec<AdultItem>, String> {
    let body = fetch(net, &sx_url(p), PAGE_LIMIT, cancel)?;
    Ok(parse_sx_cards(&String::from_utf8_lossy(&body)))
}

/// A list of any provider.
pub fn list(
    net: &Net,
    open: &AdultPass,
    q: &Query,
    cancel: &AtomicBool,
) -> Result<Vec<AdultItem>, String> {
    match q {
        Query::Ph(q) => ph_search(net, open, q, cancel),
        Query::Xv(p) => xv_list(net, open, p, cancel),
        Query::Xh(p) => xh_list(net, open, p, cancel),
        Query::Sx(p) => sx_list(net, open, p, cancel),
    }
}

/// A provider's categories (PornHub, xHamster) or tags (XVideos, SxyPrn).
pub fn categories(
    net: &Net,
    open: &AdultPass,
    p: Provider,
    cancel: &AtomicBool,
) -> Result<Vec<(String, String)>, String> {
    match p {
        Provider::PornHub => ph_categories(net, open, cancel),
        Provider::XVideos => xv_tags(net, open, cancel),
        Provider::XHamster => xh_categories(net, open, cancel),
        Provider::SxyPrn => sx_tags(net, open, cancel),
    }
}

/// The stream of `item` for a console that plays up to `max` lines, with
/// the headers its host expects (F101, F104, F105). PornHub: the embed
/// page first (light, 480 lines), the watch page when the console takes
/// more; XVideos: the variant of its HLS master within `max`, else its
/// MP4s; xHamster: the variant of the H.264 HLS master its page points at
/// within `max`; SxyPrn: the one file its post holds (no sizes to choose:
/// the site offers one). With the other sizes found (Qualidade:
/// [`sizes`]).
pub fn resolve(
    net: &Net,
    _open: &AdultPass,
    item: &AdultItem,
    max: u32,
    cancel: &AtomicBool,
) -> Result<(String, Vec<Header>, Vec<Variant>), String> {
    if !allowed(&item.page) {
        return Err("address outside the allowed hosts".into());
    }
    let mut found: Vec<(u32, String)> = Vec::new();
    let url = match item.provider {
        Provider::PornHub => {
            let id = item
                .page
                .split_once("viewkey=")
                .map(|(_, id)| id)
                .filter(|id| valid_id(id))
                .ok_or("not a video page")?;
            let mut streams = match fetch(net, &format!("{PH_EMBED}{id}"), PAGE_LIMIT, cancel) {
                Ok(body) => ph_streams(&String::from_utf8_lossy(&body)),
                Err(e) => {
                    log::info!("Archer Player: +18 embed page: {e}");
                    Vec::new()
                }
            };
            let best = streams
                .iter()
                .filter(|(h, _)| *h > 0 && *h <= max)
                .map(|(h, _)| *h)
                .max();
            if best.is_none_or(|h| h < max) {
                if let Ok(body) = fetch(net, &item.page, PAGE_LIMIT, cancel) {
                    for s in ph_streams(&String::from_utf8_lossy(&body)) {
                        if !streams.iter().any(|(_, u)| *u == s.1) {
                            streams.push(s);
                        }
                    }
                }
            }
            let url = pick(&streams, max);
            found = streams;
            url
        }
        Provider::XVideos => {
            let body = fetch(net, &item.page, PAGE_LIMIT, cancel)?;
            let media = xv_media(&String::from_utf8_lossy(&body));
            let from_hls = media.hls.as_ref().and_then(|master| {
                let body = fetch(net, master, MASTER_LIMIT, cancel).ok()?;
                let variants = hls_variants(&String::from_utf8_lossy(&body), master);
                let url = pick(&variants, max).or_else(|| Some(master.clone()));
                found = variants;
                url
            });
            let mp4 = if max >= 720 {
                media.high.or(media.low)
            } else {
                media.low.or(media.high)
            };
            from_hls.or(mp4)
        }
        Provider::XHamster => {
            let body = fetch(net, &item.page, PAGE_LIMIT, cancel)?;
            let master = xh_master(&String::from_utf8_lossy(&body)).ok_or("no stream")?;
            let body = fetch(net, &master, MASTER_LIMIT, cancel)?;
            let variants = hls_variants(&String::from_utf8_lossy(&body), &master);
            let url = pick(&variants, max).or(Some(master));
            found = variants;
            url
        }
        Provider::SxyPrn => {
            let id = item
                .page
                .strip_prefix(&format!("{SX}/post/"))
                .and_then(|r| r.strip_suffix(".html"))
                .filter(|id| valid_id(id))
                .ok_or("not a video page")?;
            let body = fetch(net, &item.page, PAGE_LIMIT, cancel)?;
            sx_stream(&String::from_utf8_lossy(&body), id)
        }
    };
    let url = url.filter(|u| allowed(u)).ok_or("no stream")?;
    let sizes = sizes(&found, &url);
    Ok((url, headers(item.provider), sizes))
}

// ---------- the session ----------

/// What the section fetched in this app session, in memory only: lists
/// ([`LIST_CACHE`]), categories, and the stream playing. Emptied when the
/// section is locked.
#[derive(Default)]
pub struct Session {
    lists: VecDeque<(Query, Vec<AdultItem>)>,
    cats: Vec<(Provider, Vec<(String, String)>)>,
    playing: Option<String>,
}

impl Session {
    pub fn list(&self, q: &Query) -> Option<&[AdultItem]> {
        self.lists
            .iter()
            .find(|(k, _)| k == q)
            .map(|(_, v)| v.as_slice())
    }

    /// Keeps `items` for `q`, the oldest list out past [`LIST_CACHE`].
    pub fn keep_list(&mut self, q: Query, items: Vec<AdultItem>) {
        self.lists.retain(|(k, _)| *k != q);
        self.lists.push_back((q, items));
        while self.lists.len() > LIST_CACHE {
            self.lists.pop_front();
        }
    }

    pub fn categories(&self, p: Provider) -> Option<&[(String, String)]> {
        self.cats
            .iter()
            .find(|(k, _)| *k == p)
            .map(|(_, v)| v.as_slice())
    }

    pub fn keep_categories(&mut self, p: Provider, cats: Vec<(String, String)>) {
        self.cats.retain(|(k, _)| *k != p);
        self.cats.push((p, cats));
    }

    /// The stream sent to the daemon last.
    pub fn playing(&self) -> Option<&str> {
        self.playing.as_deref()
    }

    pub fn set_playing(&mut self, url: Option<String>) {
        self.playing = url;
    }

    pub fn clear(&mut self) {
        *self = Session::default();
    }

    pub fn is_empty(&self) -> bool {
        self.lists.is_empty() && self.cats.is_empty() && self.playing.is_none()
    }
}
