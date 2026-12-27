//! Xtream Codes panels: the `get.php?username=…&password=…` (or
//! `player_api.php?…`) links IPTV providers hand out, read through the
//! panel's JSON API instead of its whole M3U. A provider's M3U holds every
//! channel, movie and episode in one file (one panel: 85 MB, 346 581
//! entries), far past what a 1 GB console reads; the API gives the live
//! channels with their categories in one answer (2 116 channels: 723 KB)
//! and the movies and series one category at a time, read only when that
//! category is opened.
//!
//! Every address here is the user's own (`playlists.txt`, a list file):
//! it goes through [`Net::get_user_valid`] with the lists' TTL, cache and
//! cancel, each answer bounded; arrays are read up to a count and the rest
//! skipped without being kept. URLs carry the account: they are never
//! logged (the cache names its files by their hash).
use super::user::USER_TTL;
use super::vod::{self, Episode, Title, MAX_EPISODES};
use super::{is_adult_group, Channel, Source, MAX_CHANNELS};
use crate::net::Net;
use crate::radio::{clean_text, stream_url};
use archr_scraper::NetError;
use serde::de::{DeserializeOwned, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::marker::PhantomData;
use std::sync::atomic::AtomicBool;

/// The account answer (`user_info`, `server_info`).
pub const INFO_LIMIT: u64 = 64 * 1024;
/// A list of categories.
pub const CATEGORIES_LIMIT: u64 = 1024 * 1024;
/// The live channels, or one category's movies or series.
pub const STREAMS_LIMIT: u64 = 8 * 1024 * 1024;
/// One series' seasons and episodes.
pub const SERIES_INFO_LIMIT: u64 = 4 * 1024 * 1024;
/// The most categories kept of one kind.
pub const MAX_CATEGORIES: usize = 500;
/// The most movies or series kept of one category.
pub const MAX_CATEGORY_TITLES: usize = 2_000;
/// The longest user name or password taken from a link.
const MAX_CREDENTIAL: usize = 256;
/// The longest name kept (a channel's, a category's).
const MAX_NAME: usize = 200;

/// A panel and the account on it, from the user's link.
#[derive(Clone, PartialEq, Eq)]
pub struct Account {
    /// `http(s)://host[:port][/prefix]`, the link's own.
    base: String,
    user: String,
    pass: String,
}

impl std::fmt::Debug for Account {
    /// Never the account: debug output may reach a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Account(..)")
    }
}

impl Account {
    /// The account of an Xtream link: `get.php` or `player_api.php` (any
    /// host, port or path before it; http or https) with a non-empty
    /// `username` and `password`. None for any other address.
    pub fn from_url(url: &str) -> Option<Account> {
        let url = stream_url(url)?;
        let (scheme, rest) = url.split_once("://")?;
        let rest = rest.split('#').next().unwrap_or("");
        let (path, query) = rest.split_once('?')?;
        let (authority, path) = path.split_once('/').unwrap_or((path, ""));
        if authority.is_empty() || authority.contains('@') {
            return None;
        }
        let (prefix, last) = path.rsplit_once('/').unwrap_or(("", path));
        let last = last.to_ascii_lowercase();
        if last != "get.php" && last != "player_api.php" {
            return None;
        }
        let (mut user, mut pass) = (None, None);
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            match key.to_ascii_lowercase().as_str() {
                "username" => user = Some(decode(value)?),
                "password" => pass = Some(decode(value)?),
                _ => {}
            }
        }
        let ok = |s: &String| {
            !s.is_empty() && s.len() <= MAX_CREDENTIAL && !s.chars().any(char::is_control)
        };
        let (user, pass) = (user.filter(ok)?, pass.filter(ok)?);
        let prefix = prefix.trim_matches('/');
        let base = if prefix.is_empty() {
            format!("{scheme}://{authority}")
        } else {
            format!("{scheme}://{authority}/{prefix}")
        };
        Some(Account { base, user, pass })
    }

    /// `player_api.php` with the account, `action` and its arguments.
    pub fn api(&self, action: Option<&str>, args: &[(&str, &str)]) -> String {
        let mut url = format!(
            "{}/player_api.php?username={}&password={}",
            self.base,
            encode(&self.user),
            encode(&self.pass)
        );
        if let Some(action) = action {
            url.push_str("&action=");
            url.push_str(&encode(action));
        }
        for (k, v) in args {
            url.push('&');
            url.push_str(k);
            url.push('=');
            url.push_str(&encode(v));
        }
        url
    }

    /// A stream of `kind` (`live`, `movie`, `series`): the panel's
    /// `/<kind>/<user>/<password>/<id>.<ext>`.
    fn stream(&self, kind: &str, id: &str, ext: &str) -> String {
        format!(
            "{}/{kind}/{}/{}/{}.{ext}",
            self.base,
            encode(&self.user),
            encode(&self.pass),
            encode(id)
        )
    }

    pub fn live_url(&self, id: &str, ext: &str) -> String {
        self.stream("live", id, ext)
    }

    pub fn movie_url(&self, id: &str, ext: &str) -> String {
        self.stream("movie", id, ext)
    }

    pub fn episode_url(&self, id: &str, ext: &str) -> String {
        self.stream("series", id, ext)
    }

    /// One series' seasons and episodes.
    pub fn series_info_url(&self, series_id: &str) -> String {
        self.api(Some("get_series_info"), &[("series_id", series_id)])
    }

    /// The panel's host (S12f's origin).
    pub fn host(&self) -> &str {
        super::host(&self.base)
    }
}

/// `%XX` escapes and `+` decoded; None when the result is not UTF-8.
fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let hex = s
                    .get(i + 1..i + 3)
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// Everything but the unreserved characters escaped (a query value or a
/// path segment).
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

/// A loose scalar as text: panels write ids and flags as numbers or
/// strings, sometimes null.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => u8::from(*b).to_string(),
        _ => String::new(),
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.),
        Value::String(s) => matches!(s.trim(), "1" | "true"),
        _ => false,
    }
}

/// An id that can go into a path: digits, letters, `-` and `_`.
fn id_of(v: &Value) -> Option<String> {
    let id = text(v);
    let id = id.trim();
    (!id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then(|| id.to_owned())
}

/// A file extension a panel names (`mp4`, `mkv`), else `fallback`.
fn ext_of(v: &Value, fallback: &str) -> String {
    let e = text(v).trim().trim_start_matches('.').to_ascii_lowercase();
    if (1..=5).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()) {
        e
    } else {
        fallback.to_owned()
    }
}

fn name_of(v: &Value) -> String {
    clean_text(&text(v)).chars().take(MAX_NAME).collect()
}

/// An image's http(s) address, if any.
fn image_of(v: &Value) -> Option<String> {
    let s = text(v);
    stream_url(&s).filter(|u| u.len() <= 2048)
}

/// The first `max` elements of a JSON array (or of an object's values,
/// as some panels answer), the rest read past without being kept.
fn capped<T: DeserializeOwned>(body: &[u8], max: usize) -> Result<Vec<T>, String> {
    struct Capped<T> {
        max: usize,
        kind: PhantomData<T>,
    }
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Capped<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a list")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut out = Vec::new();
            while out.len() < self.max {
                match seq.next_element::<Option<T>>()? {
                    Some(Some(x)) => out.push(x),
                    Some(None) => {}
                    None => return Ok(out),
                }
            }
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(out)
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Vec<T>, A::Error> {
            let mut out = Vec::new();
            while let Some(IgnoredAny) = map.next_key()? {
                if out.len() < self.max {
                    if let Some(x) = map.next_value::<Option<T>>()? {
                        out.push(x);
                    }
                } else {
                    map.next_value::<IgnoredAny>()?;
                }
            }
            Ok(out)
        }
    }
    let mut de = serde_json::Deserializer::from_slice(body);
    de.deserialize_any(Capped {
        max,
        kind: PhantomData,
    })
    .map_err(|e| format!("xtream json: {e}"))
}

// ---------- the answers' shapes (only what is used) ----------

#[derive(Deserialize)]
struct Info {
    #[serde(default)]
    user_info: Option<UserInfo>,
}

#[derive(Deserialize)]
struct UserInfo {
    #[serde(default)]
    auth: Value,
    #[serde(default)]
    allowed_output_formats: Value,
}

#[derive(Deserialize)]
struct RawCategory {
    #[serde(default)]
    category_id: Value,
    #[serde(default)]
    category_name: Value,
}

#[derive(Deserialize)]
struct RawLive {
    #[serde(default)]
    name: Value,
    #[serde(default)]
    stream_id: Value,
    #[serde(default)]
    stream_icon: Value,
    #[serde(default)]
    epg_channel_id: Value,
    #[serde(default)]
    category_id: Value,
    #[serde(default)]
    is_adult: Value,
}

#[derive(Deserialize)]
struct RawMovie {
    #[serde(default)]
    name: Value,
    #[serde(default)]
    title: Value,
    #[serde(default)]
    year: Value,
    #[serde(default)]
    stream_id: Value,
    #[serde(default)]
    stream_icon: Value,
    #[serde(default)]
    container_extension: Value,
    #[serde(default)]
    is_adult: Value,
}

#[derive(Deserialize)]
struct RawSeries {
    #[serde(default)]
    name: Value,
    #[serde(default)]
    title: Value,
    #[serde(default)]
    year: Value,
    #[serde(default)]
    series_id: Value,
    #[serde(default)]
    cover: Value,
    #[serde(default)]
    is_adult: Value,
}

#[derive(Deserialize)]
struct RawSeriesInfo {
    #[serde(default)]
    info: Option<RawSeriesHead>,
    #[serde(default)]
    episodes: Value,
}

#[derive(Deserialize)]
struct RawSeriesHead {
    #[serde(default)]
    name: Value,
}

// ---------- what the player keeps ----------

/// A category of movies or series on a panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub id: String,
    pub name: String,
    /// The Movies/Series chip it belongs under (`anime`, `dorama`,
    /// `kids`, `novela`), from its name.
    pub chip: Option<&'static str>,
}

/// A panel as read: the account and its movie and series categories
/// (their titles are read when a category is opened).
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub account: Account,
    pub movies: Vec<Category>,
    pub series: Vec<Category>,
}

/// Why a panel gave nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum Fail {
    Cancelled,
    /// The panel answered and refused the account (wrong, expired).
    Refused,
    /// No answer that is the API (down, a captive portal, not a panel).
    Failed,
}

/// A JSON object or array.
pub fn looks_like_api(body: &[u8]) -> bool {
    body.iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|b| *b == b'{' || *b == b'[')
}

fn get(
    net: &Net,
    url: &str,
    limit: u64,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, Fail> {
    match net.get_user_valid(url, USER_TTL, limit, refresh, cancel, &looks_like_api) {
        Ok(got) => Ok(got.body),
        Err(NetError::Cancelled) => Err(Fail::Cancelled),
        Err(_) => Err(Fail::Failed),
    }
}

/// The panel's categories, adult ones out, at most [`MAX_CATEGORIES`].
pub fn parse_categories(body: &[u8]) -> Vec<Category> {
    capped::<RawCategory>(body, MAX_CATEGORIES)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|c| {
            let id = id_of(&c.category_id)?;
            let name = name_of(&c.category_name);
            if name.is_empty() || is_adult_group(&name) || vod::adult(&[&name]) {
                return None;
            }
            Some(Category {
                chip: vod::category_of(&name),
                id,
                name,
            })
        })
        .collect()
}

/// The account answer: Ok with the live streams' extension (`ts`, or
/// `m3u8` when the account does not allow `ts`), Refused when the panel
/// says the account is not valid.
pub fn parse_info(body: &[u8]) -> Result<&'static str, Fail> {
    let info: Info = serde_json::from_slice(body).map_err(|_| Fail::Failed)?;
    let user = info.user_info.ok_or(Fail::Failed)?;
    if !truthy(&user.auth) {
        return Err(Fail::Refused);
    }
    let formats: Vec<String> = match &user.allowed_output_formats {
        Value::Array(a) => a.iter().map(|v| text(v).to_ascii_lowercase()).collect(),
        _ => Vec::new(),
    };
    let ts = formats.is_empty() || formats.iter().any(|f| f == "ts");
    Ok(if !ts && formats.iter().any(|f| f == "m3u8") {
        "m3u8"
    } else {
        "ts"
    })
}

/// The live channels of a panel answer, at most `room`: the category's
/// name as the group (the list's `label` when it has none), adult when
/// the panel flags it or its category is an adult one.
pub fn parse_live(
    body: &[u8],
    account: &Account,
    ext: &str,
    groups: &[(String, String)],
    label: &str,
    room: usize,
) -> Vec<Channel> {
    let room = room.min(MAX_CHANNELS);
    capped::<RawLive>(body, room)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| {
            let id = id_of(&s.stream_id)?;
            let cat = text(&s.category_id);
            let group = groups
                .iter()
                .find(|(k, _)| *k == cat)
                .map_or_else(|| label.to_owned(), |(_, n)| n.clone());
            let name = name_of(&s.name);
            let tvg = name_of(&s.epg_channel_id);
            Some(Channel {
                name: if name.is_empty() {
                    format!("Canal {id}")
                } else {
                    name
                },
                url: account.live_url(&id, ext),
                logo: image_of(&s.stream_icon),
                adult: truthy(&s.is_adult) || is_adult_group(&group),
                group,
                tvg_id: (!tvg.is_empty()).then_some(tvg),
                source: Source::User(label.to_owned()),
            })
        })
        .collect()
}

/// A panel's live channels and its movie and series categories (blocking:
/// on [`crate::net::Jobs`]). The account answer must say the account is
/// valid; the categories and channels that do not answer leave theirs
/// empty. At most `room` channels.
pub fn read(
    net: &Net,
    account: &Account,
    label: &str,
    room: usize,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<(Panel, Vec<Channel>), Fail> {
    let info = get(net, &account.api(None, &[]), INFO_LIMIT, refresh, cancel)?;
    let ext = parse_info(&info)?;
    let soft = |action: &str, limit: u64| match get(
        net,
        &account.api(Some(action), &[]),
        limit,
        refresh,
        cancel,
    ) {
        Ok(body) => Ok(Some(body)),
        Err(Fail::Cancelled) => Err(Fail::Cancelled),
        Err(_) => Ok(None),
    };
    // Live categories keep their adult ones: they mark the channels.
    let groups: Vec<(String, String)> = soft("get_live_categories", CATEGORIES_LIMIT)?
        .map(|b| capped::<RawCategory>(&b, MAX_CATEGORIES).unwrap_or_default())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|c| Some((id_of(&c.category_id)?, name_of(&c.category_name))))
        .collect();
    let channels = soft("get_live_streams", STREAMS_LIMIT)?
        .map(|b| parse_live(&b, account, ext, &groups, label, room))
        .unwrap_or_default();
    let movies = soft("get_vod_categories", CATEGORIES_LIMIT)?
        .map(|b| parse_categories(&b))
        .unwrap_or_default();
    let series = soft("get_series_categories", CATEGORIES_LIMIT)?
        .map(|b| parse_categories(&b))
        .unwrap_or_default();
    Ok((
        Panel {
            account: account.clone(),
            movies,
            series,
        },
        channels,
    ))
}

/// A year from `2026` or `"2026"`.
fn year_of(v: &Value) -> Option<u16> {
    text(v)
        .trim()
        .get(..4)
        .and_then(|y| y.parse().ok())
        .filter(|y| (1880..=2100).contains(y))
}

/// The movies (`VodKind::Movies`) or series of one category's answer, at
/// most [`MAX_CATEGORY_TITLES`], adult ones out: each title is in the
/// genre `key` (the row it was opened from) and in the category's chip.
/// A movie plays its own address; a series' episodes come from
/// [`fetch_episodes`] with its `series_info` address.
pub fn parse_titles(
    body: &[u8],
    account: &Account,
    kind: vod::VodKind,
    key: &str,
    chip: Option<&str>,
    label: &str,
) -> Vec<Title> {
    let base = |name: String, title: &Value, year: &Value, poster: &Value| Title {
        title: {
            let t = name_of(title);
            vod::clip(if t.is_empty() { &name } else { &t })
        },
        year: year_of(year),
        genres: vec![key.to_owned()],
        poster: image_of(poster).unwrap_or_default(),
        collection: label.to_owned(),
        categories: chip.map(|c| vec![c.to_owned()]).unwrap_or_default(),
        ..Title::default()
    };
    match kind {
        vod::VodKind::Movies => capped::<RawMovie>(body, MAX_CATEGORY_TITLES)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|m| {
                let id = id_of(&m.stream_id)?;
                let name = name_of(&m.name);
                if truthy(&m.is_adult) || vod::adult(&[&name]) {
                    return None;
                }
                let url = account.movie_url(&id, &ext_of(&m.container_extension, "mp4"));
                Some(Title {
                    id: url.clone(),
                    url: Some(url),
                    ..base(name, &m.title, &m.year, &m.stream_icon)
                })
            })
            .collect(),
        vod::VodKind::Series => capped::<RawSeries>(body, MAX_CATEGORY_TITLES)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|s| {
                let id = id_of(&s.series_id)?;
                let name = name_of(&s.name);
                if truthy(&s.is_adult) || vod::adult(&[&name]) {
                    return None;
                }
                let info = account.series_info_url(&id);
                Some(Title {
                    id: info.clone(),
                    series_info: Some(info),
                    ..base(name, &s.title, &s.year, &s.cover)
                })
            })
            .collect(),
    }
}

/// One category's titles (blocking: on [`crate::net::Jobs`]); `refresh`
/// (Y) skips the copy kept.
#[allow(clippy::too_many_arguments)]
pub fn fetch_titles(
    net: &Net,
    account: &Account,
    kind: vod::VodKind,
    category: &str,
    key: &str,
    chip: Option<&str>,
    label: &str,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Vec<Title>, Fail> {
    let action = match kind {
        vod::VodKind::Movies => "get_vod_streams",
        vod::VodKind::Series => "get_series",
    };
    let url = account.api(Some(action), &[("category_id", category)]);
    let body = get(net, &url, STREAMS_LIMIT, refresh, cancel)?;
    Ok(parse_titles(&body, account, kind, key, chip, label))
}

/// A series' episodes from its `get_series_info` answer, season by season
/// in the panel's order, at most [`MAX_EPISODES`]: the episode's name
/// without the series' ("S01E01 - Episódio 1").
pub fn parse_episodes(body: &[u8], account: &Account) -> Vec<Episode> {
    let Ok(info) = serde_json::from_slice::<RawSeriesInfo>(body) else {
        return Vec::new();
    };
    let series = info.info.map(|h| name_of(&h.name)).unwrap_or_default();
    // `{"1": [...], "2": [...]}` or `[[...], [...]]`.
    let mut seasons: Vec<(u32, &Vec<Value>)> = match &info.episodes {
        Value::Object(map) => map
            .iter()
            .filter_map(|(k, v)| Some((k.trim().parse().unwrap_or(u32::MAX), v.as_array()?)))
            .collect(),
        Value::Array(list) => list
            .iter()
            .filter_map(Value::as_array)
            .enumerate()
            .map(|(i, v)| (i as u32 + 1, v))
            .collect(),
        _ => Vec::new(),
    };
    seasons.sort_by_key(|(n, _)| *n);
    let mut out = Vec::new();
    for (_, eps) in seasons {
        for e in eps {
            if out.len() >= MAX_EPISODES {
                return out;
            }
            let Some(id) = e.get("id").and_then(id_of) else {
                continue;
            };
            let ext = ext_of(e.get("container_extension").unwrap_or(&Value::Null), "mp4");
            let mut title = e.get("title").map(name_of).unwrap_or_default();
            for sep in [" - ", " – ", ": "] {
                if let Some(rest) = title
                    .strip_prefix(series.as_str())
                    .and_then(|r| r.strip_prefix(sep))
                {
                    title = rest.to_owned();
                    break;
                }
            }
            let runtime = e
                .get("info")
                .and_then(|i| i.get("duration_secs"))
                .map(text)
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|s| *s > 0);
            out.push(Episode {
                title: vod::clip(&title),
                n: (out.len() + 1) as u16,
                url: account.episode_url(&id, &ext),
                runtime,
                variants: Vec::new(),
            });
        }
    }
    out
}

/// A series' episodes from its `series_info` address (blocking).
pub fn fetch_episodes(
    net: &Net,
    url: &str,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Vec<Episode>, Fail> {
    let account = Account::from_url(url).ok_or(Fail::Failed)?;
    let body = get(net, url, SERIES_INFO_LIMIT, refresh, cancel)?;
    Ok(parse_episodes(&body, &account))
}
