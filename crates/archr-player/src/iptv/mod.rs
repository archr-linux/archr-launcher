//! IPTV's data (S12): channels from the built-in list of broadcasters'
//! own free streams and the public iptv-org lists ([`sources`]), the
//! user's lists ([`user`]), favourites ([`favorites`]), the M3U parser,
//! the merge and the groups. Behaviour after KPlayer's `iptv_fetch.py`
//! and `iptv.h` (kaiaum01, GPL-2.0), without its Saimo and Ramys sources
//! (spec, "Feature mapping"); screens are Task 11's.
//!
//! Adult channels (`adult == true`, a group such as "XXX") never reach a
//! group, a group's list or the search here: only [`adult_channels`]
//! gives them, for the +18 tab, and only with the gate's
//! [`AdultPass`](crate::screens::adult::AdultPass).
pub mod adult;
pub mod epg;
pub mod favorites;
pub mod sources;
pub mod user;
pub mod vod;
pub mod xtream;

use crate::radio::{clean_text, fold, stream_url};
use favorites::IptvFavorites;
use std::collections::{HashMap, HashSet};

/// The most channels one parse or one merge gives.
pub const MAX_CHANNELS: usize = 20_000;
/// The longest line read; a longer one (and its entry) is dropped.
pub const MAX_LINE: usize = 8 * 1024;
/// The largest list read, from the network or a file.
pub const LIST_LIMIT: u64 = 16 * 1024 * 1024;
/// The longest search (F099, KPlayer's 63 characters).
pub const MAX_QUERY: usize = 63;

/// The group keys that are not a list's `group-title`.
pub const GROUP_FAVORITES: &str = "fav";
pub const GROUP_WORLD: &str = "mundial";
pub const GROUP_ALL: &str = "todos";
/// A `group-title`'s key is this prefix and the title.
pub const GROUP_PREFIX: &str = "g:";

/// One channel of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub name: String,
    /// Always an http(s) URL.
    pub url: String,
    /// The logo's URL (http(s) only), for `RemoteArt`.
    pub logo: Option<String>,
    /// The list's `group-title` (or `#EXTGRP`); may be empty.
    pub group: String,
    /// For the guide (Task 10).
    pub tvg_id: Option<String>,
    pub source: Source,
    /// In an adult group ([`is_adult_group`]).
    pub adult: bool,
}

/// Where a channel came from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The built-in list (`oficiais.m3u`).
    Official,
    /// The public iptv-org lists.
    IptvOrg,
    /// One of the user's lists, by its label.
    User(String),
}

/// One row of S12a.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// [`GROUP_FAVORITES`], [`GROUP_WORLD`], [`GROUP_ALL`] or
    /// [`GROUP_PREFIX`] and the title.
    pub key: String,
    /// The title; "Favoritos", "Mundial" and "Todos" for the fixed rows
    /// (the screen shows its own words for those keys).
    pub label: String,
    pub count: usize,
}

/// The channels of an M3U list, at most [`MAX_CHANNELS`]: `#EXTINF`'s
/// `tvg-id`, `tvg-logo`, `group-title` and name (after the first comma
/// outside quotes), `#EXTGRP` when there is no `group-title`, then the
/// URL line. Only http(s) URLs are kept (F093); a line over [`MAX_LINE`]
/// drops its entry; names are read lossily (non-UTF-8) and without
/// control characters. In the built-in and public lists a stream on a
/// bare IP address is dropped (restreams on loose IPs stay out); the
/// user's own lists keep them (their LAN). Input past [`LIST_LIMIT`] is
/// not read.
pub fn parse_m3u(text: &[u8], source: Source) -> Vec<Channel> {
    let text = &text[..text.len().min(LIST_LIMIT as usize)];
    let public = !matches!(source, Source::User(_));
    let mut out = Vec::new();
    // The #EXTINF waiting for its URL; None after a dropped one.
    let mut pending: Option<Option<Info>> = None;
    for raw in text.split(|&b| b == b'\n') {
        if out.len() >= MAX_CHANNELS {
            break;
        }
        if raw.len() > MAX_LINE {
            // An overlong #EXTINF or URL: the whole entry goes.
            pending = Some(None);
            continue;
        }
        let line = String::from_utf8_lossy(raw);
        let line = line.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        if let Some(info) = strip_prefix_ci(line, "#EXTINF:") {
            pending = Some(Some(extinf(info)));
            continue;
        }
        if let Some(group) = strip_prefix_ci(line, "#EXTGRP:") {
            if let Some(Some(info)) = pending.as_mut() {
                if info.group.is_empty() {
                    info.group = clean_text(group);
                }
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let info = match pending.take() {
            Some(Some(info)) => info,
            // The URL of a dropped entry.
            Some(None) => continue,
            // A bare URL (lists of URLs only), as KPlayer.
            None => Info::default(),
        };
        let Some(url) = stream_url(line) else {
            continue;
        };
        if public && ip_literal(host(&url)) {
            continue;
        }
        let name = if info.name.is_empty() {
            format!("Canal {}", out.len() + 1)
        } else {
            info.name
        };
        out.push(Channel {
            name,
            url,
            logo: info.logo,
            adult: is_adult_group(&info.group),
            group: info.group,
            tvg_id: info.tvg_id,
            source: source.clone(),
        });
    }
    out
}

/// What an `#EXTINF` line says.
#[derive(Default)]
struct Info {
    name: String,
    logo: Option<String>,
    group: String,
    tvg_id: Option<String>,
}

fn extinf(info: &str) -> Info {
    let (attrs, name) = split_name(info);
    let attrs = attributes(attrs);
    let get = |k: &str| attrs.iter().find(|(key, _)| key == k).map(|(_, v)| v);
    Info {
        name: clean_text(name).chars().take(200).collect(),
        logo: get("tvg-logo").and_then(|v| stream_url(v)),
        group: get("group-title")
            .map(|v| clean_text(v))
            .unwrap_or_default(),
        tvg_id: get("tvg-id")
            .map(|v| clean_text(v))
            .filter(|v| !v.is_empty()),
    }
}

/// The attributes part and the name: the first comma outside quotes.
fn split_name(info: &str) -> (&str, &str) {
    let mut quoted = false;
    for (i, c) in info.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => return (&info[..i], &info[i + 1..]),
            _ => {}
        }
    }
    (info, "")
}

/// `key="value"` pairs (keys lower-cased), as KPlayer's
/// `([a-zA-Z0-9_-]+)="([^"]*)"`.
fn attributes(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(eq) = rest.find("=\"") {
        let key_start = rest[..eq]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .map_or(0, |i| i + 1);
        let key = &rest[key_start..eq];
        let after = &rest[eq + 2..];
        let Some(end) = after.find('"') else {
            break;
        };
        if !key.is_empty() {
            out.push((key.to_ascii_lowercase(), after[..end].to_owned()));
        }
        rest = &after[end + 1..];
    }
    out
}

fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let head = line.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &line[prefix.len()..])
}

/// The guide URLs a list names in its header (`url-tvg`, `x-tvg-url`;
/// comma-separated), http(s) only, for Task 10.
pub fn header_epg_urls(text: &[u8]) -> Vec<String> {
    let first = text
        .split(|&b| b == b'\n')
        .map(|l| String::from_utf8_lossy(&l[..l.len().min(MAX_LINE)]).into_owned())
        .find(|l| !l.trim().trim_start_matches('\u{feff}').is_empty())
        .unwrap_or_default();
    let line = first.trim().trim_start_matches('\u{feff}');
    let Some(attrs) = strip_prefix_ci(line, "#EXTM3U") else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for (key, value) in attributes(attrs) {
        if key != "url-tvg" && key != "x-tvg-url" {
            continue;
        }
        for url in value.split(',').filter_map(stream_url) {
            if !out.contains(&url) && out.len() < 8 {
                out.push(url);
            }
        }
    }
    out
}

/// The adult groups' names, folded.
const ADULT_GROUPS: [&str; 7] = ["xxx", "adult", "adults", "+18", "18+", "adulto", "adultos"];

/// A group (or one of its `;`-separated categories, as iptv-org writes
/// them, or of its `|`-separated parts, as providers' panels do: "ADULTOS
/// | 24H") is, whole and case-folded, one of the adult names: "XXX",
/// "Adult", "+18", "Adulto"... "Adult Contemporary Hits" is not.
pub fn is_adult_group(group: &str) -> bool {
    group
        .split([';', '|'])
        .any(|part| ADULT_GROUPS.contains(&fold(part.trim()).as_str()))
}

/// The channels of several lists in one, at most [`MAX_CHANNELS`]: a
/// channel with the same name (folded, without "(1080p)"-like notes) on
/// the same host, or the same URL, is kept once; the built-in list's
/// entry wins and comes first, the others keep their order; the kept
/// entry takes a logo the dropped one had.
pub fn merge(lists: Vec<Vec<Channel>>) -> Vec<Channel> {
    let (official, others): (Vec<Channel>, Vec<Channel>) = lists
        .into_iter()
        .flatten()
        .partition(|c| c.source == Source::Official);
    let mut out: Vec<Channel> = Vec::new();
    let mut by_key: HashMap<(String, String), usize> = HashMap::new();
    let mut by_url: HashMap<String, usize> = HashMap::new();
    for ch in official.into_iter().chain(others) {
        let key = (name_key(&ch.name), host(&ch.url).to_owned());
        let seen = by_url
            .get(&ch.url)
            .or_else(|| by_key.get(&key).filter(|_| !key.0.is_empty()))
            .copied();
        if let Some(i) = seen {
            if out[i].logo.is_none() && ch.logo.is_some() {
                out[i].logo = ch.logo;
            }
            continue;
        }
        if out.len() >= MAX_CHANNELS {
            continue;
        }
        by_url.insert(ch.url.clone(), out.len());
        by_key.entry(key).or_insert(out.len());
        out.push(ch);
    }
    out
}

/// A name for matching: folded, notes in brackets out, letters and
/// digits only.
fn name_key(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in fold(name).chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 && c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

/// The host of an http(s) URL, lower case, without port or user.
pub(crate) fn host(url: &str) -> &str {
    let rest = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let rest = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
    if rest.starts_with('[') {
        return rest.split_inclusive(']').next().unwrap_or(rest);
    }
    rest.split(':').next().unwrap_or(rest)
}

/// A host written as an address: IPv6, or IPv4 in any numeric form
/// (`1.2.3.4`, `2130706433`, `0x7f.1`).
fn ip_literal(host: &str) -> bool {
    let numeric = |part: &str| {
        let hex = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X"));
        match hex {
            Some(h) => h.chars().all(|c| c.is_ascii_hexdigit()),
            None => !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()),
        }
    };
    host.starts_with('[')
        || host.parse::<std::net::IpAddr>().is_ok()
        || (!host.is_empty() && host.trim_end_matches('.').split('.').all(numeric))
}

/// S12a's rows (F092): Favoritos (the favourites in the lists, when
/// any), the `group-title`s by size then name, Mundial (the iptv-org
/// channels, when any), Todos. Adult channels count nowhere; nothing
/// loaded gives no rows.
pub fn groups(chs: &[Channel], favorites: &IptvFavorites) -> Vec<Group> {
    let shown: Vec<&Channel> = chs.iter().filter(|c| !c.adult).collect();
    if shown.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let favs: HashSet<&str> = shown
        .iter()
        .filter(|c| favorites.contains(&c.url))
        .map(|c| c.url.as_str())
        .collect();
    if !favs.is_empty() {
        out.push(Group {
            key: GROUP_FAVORITES.into(),
            label: "Favoritos".into(),
            count: favs.len(),
        });
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for c in shown.iter().filter(|c| !c.group.is_empty()) {
        *counts.entry(c.group.as_str()).or_default() += 1;
    }
    let mut titled: Vec<(&str, usize)> = counts.into_iter().collect();
    titled.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| fold(a.0).cmp(&fold(b.0))));
    out.extend(titled.into_iter().map(|(title, count)| Group {
        key: format!("{GROUP_PREFIX}{title}"),
        label: title.to_owned(),
        count,
    }));
    let world = shown.iter().filter(|c| c.source == Source::IptvOrg).count();
    if world > 0 {
        out.push(Group {
            key: GROUP_WORLD.into(),
            label: "Mundial".into(),
            count: world,
        });
    }
    out.push(Group {
        key: GROUP_ALL.into(),
        label: "Todos".into(),
        count: shown.len(),
    });
    out
}

/// A group's channels (S12b), never adult ones, favourites pinned first
/// in their list order (F098, KPlayer's `iptv_pin_favorites_first`).
pub fn channels_of<'a>(
    chs: &'a [Channel],
    key: &str,
    favorites: &IptvFavorites,
) -> Vec<&'a Channel> {
    let title = key.strip_prefix(GROUP_PREFIX);
    let in_group = |c: &&Channel| match (key, title) {
        (_, Some(title)) => c.group == title,
        (GROUP_FAVORITES, _) => favorites.contains(&c.url),
        (GROUP_WORLD, _) => c.source == Source::IptvOrg,
        (GROUP_ALL, _) => true,
        _ => false,
    };
    let list: Vec<&Channel> = chs.iter().filter(|c| !c.adult).filter(in_group).collect();
    let (mut pinned, rest): (Vec<&Channel>, Vec<&Channel>) =
        list.into_iter().partition(|c| favorites.contains(&c.url));
    pinned.extend(rest);
    pinned
}

/// The channels whose name or group holds `query` (case and accents
/// ignored, at most [`MAX_QUERY`] characters; F099), never adult ones.
pub fn search<'a>(chs: &'a [Channel], query: &str) -> Vec<&'a Channel> {
    let query: String = query.trim().chars().take(MAX_QUERY).collect();
    let query = fold(&query);
    chs.iter()
        .filter(|c| !c.adult)
        .filter(|c| {
            query.is_empty() || fold(&c.name).contains(&query) || fold(&c.group).contains(&query)
        })
        .collect()
}

/// The adult channels: only for the +18 tab, and only while its gate is
/// open (the pass is made by [`crate::screens::adult::pass`] alone).
pub fn adult_channels<'a>(
    chs: &'a [Channel],
    _open: &crate::screens::adult::AdultPass,
) -> Vec<&'a Channel> {
    chs.iter().filter(|c| c.adult).collect()
}
