//! The feeds: the table of what each language reads and the reader of RSS
//! 2.0, RSS 1.0 (RDF) and Atom.
//!
//! The tables were recorded 2026-12-16 with `curl` from the PC. KPlayer's
//! g1/ge feeds and Agência Brasil's answer for every filter. DW answers
//! `rss-<xx>-all` in the five languages and, of its section feeds, only
//! those listed (the others answer `200` with a 28-byte "no feed by that
//! name" text, which is not a feed and never reaches here):
//! en `top world cul sports`, es (`sp`) `top cul`, ru `top cul`,
//! de `top cul sport`, zh_CN (`chi`) `top cul`.
use super::{parse_date, plain, Article, Filter, BODY_CHARS, BREAKING_AGE, TITLE_CHARS};
use crate::net::public_url;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::time::SystemTime;

/// One feed a language reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedSource {
    /// The filter its items belong to (`All`: the language's all-sections
    /// feed, sorted by link path).
    pub filter: Filter,
    pub url: &'static str,
    /// What the items are credited to, and the name on the source row.
    pub name: &'static str,
}

const fn f(filter: Filter, url: &'static str, name: &'static str) -> FeedSource {
    FeedSource { filter, url, name }
}

static PT_BR: [FeedSource; 10] = [
    f(Filter::Breaking, "https://g1.globo.com/rss/g1/", "g1"),
    f(Filter::World, "https://g1.globo.com/rss/g1/mundo/", "g1"),
    f(Filter::Crime, "https://g1.globo.com/rss/g1/brasil/", "g1"),
    f(
        Filter::Entertainment,
        "https://g1.globo.com/rss/g1/pop-arte/",
        "g1",
    ),
    f(Filter::Sports, "https://ge.globo.com/rss/ge/", "ge"),
    f(
        Filter::Breaking,
        "https://agenciabrasil.ebc.com.br/rss/ultimasnoticias/feed.xml",
        "Agência Brasil",
    ),
    f(
        Filter::World,
        "https://agenciabrasil.ebc.com.br/rss/internacional/feed.xml",
        "Agência Brasil",
    ),
    f(
        Filter::Crime,
        "https://agenciabrasil.ebc.com.br/rss/justica/feed.xml",
        "Agência Brasil",
    ),
    f(
        Filter::Entertainment,
        "https://agenciabrasil.ebc.com.br/rss/cultura/feed.xml",
        "Agência Brasil",
    ),
    f(
        Filter::Sports,
        "https://agenciabrasil.ebc.com.br/rss/esportes/feed.xml",
        "Agência Brasil",
    ),
];

static EN: [FeedSource; 5] = [
    f(Filter::All, "https://rss.dw.com/rdf/rss-en-all", "DW"),
    f(Filter::Breaking, "https://rss.dw.com/rdf/rss-en-top", "DW"),
    f(Filter::World, "https://rss.dw.com/rdf/rss-en-world", "DW"),
    f(
        Filter::Entertainment,
        "https://rss.dw.com/rdf/rss-en-cul",
        "DW",
    ),
    f(Filter::Sports, "https://rss.dw.com/rdf/rss-en-sports", "DW"),
];

static ES: [FeedSource; 3] = [
    f(Filter::All, "https://rss.dw.com/rdf/rss-sp-all", "DW"),
    f(Filter::Breaking, "https://rss.dw.com/rdf/rss-sp-top", "DW"),
    f(
        Filter::Entertainment,
        "https://rss.dw.com/rdf/rss-sp-cul",
        "DW",
    ),
];

static RU: [FeedSource; 3] = [
    f(Filter::All, "https://rss.dw.com/rdf/rss-ru-all", "DW"),
    f(Filter::Breaking, "https://rss.dw.com/rdf/rss-ru-top", "DW"),
    f(
        Filter::Entertainment,
        "https://rss.dw.com/rdf/rss-ru-cul",
        "DW",
    ),
];

static DE: [FeedSource; 4] = [
    f(Filter::All, "https://rss.dw.com/rdf/rss-de-all", "DW"),
    f(Filter::Breaking, "https://rss.dw.com/rdf/rss-de-top", "DW"),
    f(
        Filter::Entertainment,
        "https://rss.dw.com/rdf/rss-de-cul",
        "DW",
    ),
    f(Filter::Sports, "https://rss.dw.com/rdf/rss-de-sport", "DW"),
];

static ZH: [FeedSource; 3] = [
    f(Filter::All, "https://rss.dw.com/rdf/rss-chi-all", "DW"),
    f(Filter::Breaking, "https://rss.dw.com/rdf/rss-chi-top", "DW"),
    f(
        Filter::Entertainment,
        "https://rss.dw.com/rdf/rss-chi-cul",
        "DW",
    ),
];

/// Every feed `lang` reads (the system's language codes; anything else
/// reads English).
pub fn sources(lang: &str) -> &'static [FeedSource] {
    match lang {
        "pt_BR" | "pt" => &PT_BR,
        "es" => &ES,
        "ru" => &RU,
        "de" => &DE,
        "zh_CN" | "zh" => &ZH,
        _ => &EN,
    }
}

/// Most items read from one feed (g1 gives about a hundred).
const MAX_ITEMS: usize = 120;
/// Most text kept of one field (an article's whole HTML fits).
const MAX_FIELD: usize = 200 * 1024;

/// A feed's first bytes say it is one: the cheap check the cache uses to
/// refuse a captive portal's page without parsing the whole.
pub fn looks_like_feed(body: &[u8]) -> bool {
    let head = &body[..body.len().min(4096)];
    let head = String::from_utf8_lossy(head).to_ascii_lowercase();
    !head.contains("<!doctype") && !head.contains("<html") && {
        head.contains("<rss") || head.contains("<rdf:rdf") || head.contains("<feed")
    }
}

/// One child element of an item.
struct Field {
    /// Local name, lower case (`media:content` is `content`).
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
}

impl Field {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn local(name: quick_xml::name::LocalName<'_>) -> String {
    String::from_utf8_lossy(name.as_ref()).to_ascii_lowercase()
}

fn field_of(e: &quick_xml::events::BytesStart<'_>) -> Field {
    let attrs = e
        .attributes()
        .flatten()
        .map(|a| {
            let value = a
                .unescape_value()
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned());
            (local(a.key.local_name()), value)
        })
        .collect();
    Field {
        name: local(e.local_name()),
        attrs,
        text: String::new(),
    }
}

/// The items of an RSS, RDF or Atom document, as their child fields.
fn read_items(body: &[u8]) -> Result<Vec<Vec<Field>>, String> {
    let text = String::from_utf8_lossy(body).replace('\0', "");
    let mut reader = Reader::from_str(&text);
    let mut items = Vec::new();
    let mut depth = 0usize;
    let mut root = false;
    let mut item_at: Option<usize> = None;
    let mut cur: Vec<Field> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                let name = local(e.local_name());
                if !root {
                    if !matches!(name.as_str(), "rss" | "rdf" | "feed") {
                        return Err("not a feed".into());
                    }
                    root = true;
                } else if item_at.is_none() {
                    if name == "item" || name == "entry" {
                        item_at = Some(depth);
                        cur = Vec::new();
                        open.clear();
                    }
                } else {
                    cur.push(field_of(&e));
                    open.push(cur.len() - 1);
                }
            }
            Ok(Event::Empty(e)) => {
                if !root {
                    return Err("not a feed".into());
                }
                if item_at.is_some() {
                    cur.push(field_of(&e));
                }
            }
            Ok(Event::End(_)) => {
                if item_at == Some(depth) {
                    items.push(std::mem::take(&mut cur));
                    item_at = None;
                    if items.len() >= MAX_ITEMS {
                        return Ok(items);
                    }
                } else if item_at.is_some() {
                    open.pop();
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Text(t)) => {
                if let Some(&at) = open.last() {
                    let s = t
                        .unescape()
                        .map(|c| c.into_owned())
                        .unwrap_or_else(|_| String::from_utf8_lossy(&t).into_owned());
                    push_text(&mut cur[at], &s);
                }
            }
            Ok(Event::CData(c)) => {
                if let Some(&at) = open.last() {
                    push_text(&mut cur[at], &String::from_utf8_lossy(&c));
                }
            }
            Ok(Event::DocType(_)) => return Err("DTD not accepted".into()),
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("not a feed: {e}")),
        }
    }
    if !root || depth != 0 {
        return Err("not a feed".into());
    }
    Ok(items)
}

fn push_text(field: &mut Field, s: &str) {
    if field.text.len() < MAX_FIELD {
        field.text.push_str(s);
    }
}

fn first<'a>(fields: &'a [Field], names: &[&str]) -> Option<&'a Field> {
    names.iter().find_map(|n| {
        fields
            .iter()
            .find(|f| f.name == *n && !f.text.trim().is_empty())
    })
}

/// The article's page: RSS `link` text, Atom's alternate `href`, or a
/// `guid` that is a URL; the feed's own tracking query (`?maca=`) off.
fn link_of(fields: &[Field]) -> String {
    let from_link = fields.iter().filter(|f| f.name == "link").find_map(|f| {
        let rel = f.attr("rel").unwrap_or("alternate");
        if rel != "alternate" {
            return None;
        }
        let url = f.attr("href").map_or_else(|| f.text.trim(), str::trim);
        (!url.is_empty()).then(|| url.to_owned())
    });
    let url = from_link.or_else(|| {
        fields
            .iter()
            .find(|f| f.name == "guid" && f.text.trim().starts_with("http"))
            .map(|f| f.text.trim().to_owned())
    });
    let Some(mut url) = url else {
        return String::new();
    };
    if let Some(at) = url.find("?maca=").or_else(|| url.find("&maca=")) {
        url.truncate(at);
    }
    if public_url(&url) {
        url
    } else {
        String::new()
    }
}

const VIDEO_EXT: [&str; 5] = [".mp4", ".m3u8", ".webm", ".mov", ".ts"];

fn video_path(url: &str) -> bool {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    VIDEO_EXT.iter().any(|e| path.ends_with(e))
}

/// `(image, video)` from enclosures, `media:content`/`thumbnail`, a
/// destaque tag and the markup of the description, in that order, the
/// first of each that is a public URL.
fn media_of(fields: &[Field], markup: &str) -> (Option<String>, Option<String>) {
    let mut image = None;
    let mut video = None;
    let seen =
        |url: &str, is_video: bool, image: &mut Option<String>, video: &mut Option<String>| {
            let url = super::plain(url, 2048);
            if !public_url(&url) {
                return;
            }
            let slot = if is_video { video } else { image };
            if slot.is_none() {
                *slot = Some(url);
            }
        };
    for fld in fields {
        let is_link_enclosure = fld.name == "link" && fld.attr("rel") == Some("enclosure");
        if !matches!(fld.name.as_str(), "content" | "thumbnail" | "enclosure") && !is_link_enclosure
        {
            continue;
        }
        let Some(url) = fld.attr("url").or_else(|| fld.attr("href")) else {
            continue;
        };
        let medium = fld.attr("medium").unwrap_or("").to_ascii_lowercase();
        let kind = fld.attr("type").unwrap_or("").to_ascii_lowercase();
        let is_video = medium == "video" || kind.starts_with("video/") || video_path(url);
        let is_image = fld.name == "thumbnail"
            || medium == "image"
            || kind.starts_with("image/")
            || (!is_video && fld.name == "content" && !kind.starts_with("text/"));
        if is_video {
            seen(url, true, &mut image, &mut video);
        } else if is_image {
            seen(url, false, &mut image, &mut video);
        }
    }
    if image.is_none() {
        for f in fields.iter().filter(|f| f.name == "imagem-destaque") {
            seen(f.text.trim(), false, &mut image, &mut video);
        }
    }
    if image.is_none() {
        if let Some(url) = markup_src(markup, "img", true) {
            seen(&url, false, &mut image, &mut video);
        }
    }
    if video.is_none() {
        for tag in ["video", "source"] {
            if let Some(url) = markup_src(markup, tag, false) {
                seen(&url, true, &mut image, &mut video);
                break;
            }
        }
    }
    (image, video)
}

/// The first `src` of a `<tag ...>` in `markup`; with `picture`, vector
/// logos and one-pixel trackers do not count.
fn markup_src(markup: &str, tag: &str, picture: bool) -> Option<String> {
    let lower = markup.to_ascii_lowercase();
    let open = format!("<{tag}");
    let mut from = 0;
    while let Some(at) = lower[from..].find(&open).map(|p| from + p) {
        let after = at + open.len();
        from = after;
        if !lower[after..]
            .chars()
            .next()
            .is_some_and(|c| c.is_whitespace() || c == '/' || c == '>')
        {
            continue;
        }
        let end = lower[after..].find('>').map_or(markup.len(), |e| after + e);
        let inner = &markup[after..end];
        let inner_lower = &lower[after..end];
        let Some(s) = inner_lower.find("src=") else {
            continue;
        };
        let value = &inner[s + 4..];
        let url = match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or(""),
            _ => value
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .unwrap_or(""),
        };
        if url.is_empty() {
            continue;
        }
        if picture {
            let path = url
                .split(['?', '#'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if path.ends_with(".svg") || inner_lower.contains("1px") {
                continue;
            }
        }
        return Some(url.to_owned());
    }
    None
}

/// Articles of an RSS 2.0, RSS 1.0 (RDF) or Atom document, credited to
/// `source` and filed under `filter`. Anything else (a captive portal's
/// page, a truncated answer) is an error, never an empty list.
pub fn parse_feed(body: &[u8], filter: Filter, source: &str) -> Result<Vec<Article>, String> {
    parse_feed_at(body, filter, source, SystemTime::now())
}

/// [`parse_feed`] with the clock given (the "Urgente" rule is relative).
pub fn parse_feed_at(
    body: &[u8],
    filter: Filter,
    source: &str,
    now: SystemTime,
) -> Result<Vec<Article>, String> {
    let items = read_items(body)?;
    let mut out = Vec::with_capacity(items.len());
    for fields in &items {
        let title = first(fields, &["title"])
            .map(|f| plain(&f.text, TITLE_CHARS))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let published = first(
            fields,
            &["pubdate", "date", "published", "updated", "issued"],
        )
        .and_then(|f| parse_date(&f.text));
        let markup: String = ["description", "encoded", "content", "summary"]
            .iter()
            .filter_map(|n| first(fields, &[*n]).map(|f| f.text.as_str()))
            .collect::<Vec<_>>()
            .join(" ");
        let text = first(
            fields,
            &["description", "encoded", "content", "summary", "subtitle"],
        )
        .map(|f| plain(&f.text, BODY_CHARS))
        .unwrap_or_default();
        let body = if text.is_empty() { title.clone() } else { text };
        let (image, video) = media_of(fields, &markup);
        let breaking = filter == Filter::Breaking
            && published.is_some_and(|p| {
                now.duration_since(p).unwrap_or_else(|e| e.duration()) < BREAKING_AGE
            });
        out.push(Article {
            title,
            source: source.to_owned(),
            published,
            body,
            link: link_of(fields),
            image,
            video,
            filter,
            breaking,
        });
    }
    Ok(out)
}
