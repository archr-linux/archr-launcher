//! NewsData.io (F108): the optional source, with the user's own key.
//! `GET https://newsdata.io/api/1/latest?language=<xx>[&country=br]&category=<c>`,
//! KPlayer's call; the key goes in the `X-ACCESS-KEY` header through the
//! keyed client (never in the URL, argv or a log). Any failure is the
//! caller's cue to read the feeds instead.
use super::{parse_date, plain, Article, Filter, BODY_CHARS, FEED_LIMIT, TITLE_CHARS};
use crate::net::public_url;
use archr_scraper::keyed::{KeyedHttp, Method, Req, Secret};
use serde::Deserialize;
use std::sync::atomic::AtomicBool;

/// The only host the keyed client may reach for news.
pub const NEWSDATA_HOSTS: &[&str] = &["newsdata.io"];
/// The name on the source row (and in `NewsPrefs::off`).
pub const NEWSDATA_NAME: &str = "NewsData";
/// KPlayer's category list for "Todas".
const ALL_CATEGORIES: &str = "world,breaking,crime,entertainment,sports";

/// `(language, country)` NewsData takes for a system language.
fn language(lang: &str) -> (&'static str, Option<&'static str>) {
    match lang {
        "pt_BR" | "pt" => ("pt", Some("br")),
        "es" => ("es", None),
        "ru" => ("ru", None),
        "de" => ("de", None),
        "zh_CN" | "zh" => ("zh", None),
        _ => ("en", None),
    }
}

fn url_for(lang: &str, f: Filter) -> String {
    let (language, country) = language(lang);
    let category = if f == Filter::All {
        ALL_CATEGORIES
    } else {
        f.key()
    };
    match country {
        Some(c) => {
            format!("https://newsdata.io/api/1/latest?language={language}&country={c}&category={category}")
        }
        None => format!("https://newsdata.io/api/1/latest?language={language}&category={category}"),
    }
}

/// One call. Err for a transport failure, a status other than 200 or an
/// answer that is not NewsData's success.
pub(super) fn fetch(
    keyed: &dyn KeyedHttp,
    key: &Secret,
    lang: &str,
    f: Filter,
    cancel: &AtomicBool,
) -> Result<Vec<Article>, String> {
    let url = url_for(lang, f);
    let req = Req {
        method: Method::Get,
        url: &url,
        headers: &[("X-ACCESS-KEY", key)],
        plain_headers: &[("Accept", "application/json")],
        body: None,
        limit: FEED_LIMIT,
    };
    let resp = keyed
        .send(&req, cancel)
        .map_err(|_| "request failed".to_owned())?;
    if resp.status != 200 {
        return Err(format!("status {}", resp.status));
    }
    let mut articles = parse_newsdata(&resp.body)?;
    if f != Filter::All {
        // It was asked for this category only.
        for a in &mut articles {
            if a.filter == Filter::All {
                a.filter = f;
            }
        }
    }
    Ok(articles)
}

#[derive(Deserialize)]
struct Answer {
    status: String,
    #[serde(default)]
    results: Vec<Item>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Item {
    title: Option<String>,
    link: Option<String>,
    description: Option<String>,
    content: Option<String>,
    #[serde(rename = "pubDate")]
    pub_date: Option<String>,
    image_url: Option<String>,
    video_url: Option<String>,
    source_name: Option<String>,
    source_id: Option<String>,
    category: Option<Vec<String>>,
    breaking: Option<bool>,
}

/// Articles of a NewsData `latest` answer. A category list maps to the
/// first of KPlayer's filters it names (none: `All`); `breaking: true` or
/// the category "breaking" gives the red tag. Err when it is not a
/// success answer (the text of an error answer is never kept: it can echo
/// the request).
pub fn parse_newsdata(body: &[u8]) -> Result<Vec<Article>, String> {
    let answer: Answer =
        serde_json::from_slice(body).map_err(|_| "not a NewsData answer".to_owned())?;
    if answer.status != "success" {
        return Err("NewsData did not answer success".into());
    }
    let mut out = Vec::new();
    for item in answer.results.into_iter().take(super::MAX_ARTICLES) {
        let title = plain(item.title.as_deref().unwrap_or(""), TITLE_CHARS);
        if title.is_empty() {
            continue;
        }
        let summary = plain(item.description.as_deref().unwrap_or(""), BODY_CHARS);
        let content = plain(item.content.as_deref().unwrap_or(""), BODY_CHARS);
        // Free plans answer "ONLY AVAILABLE IN PAID PLANS" for the text.
        let paid = content.to_ascii_uppercase().contains("ONLY AVAILABLE IN");
        let body = [if paid { "" } else { &content }, &summary, &title]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("")
            .to_owned();
        let categories = item.category.unwrap_or_default();
        let filter = categories
            .iter()
            .filter_map(|c| Filter::from_key(c))
            .find(|f| *f != Filter::All)
            .unwrap_or(Filter::All);
        let breaking = item.breaking.unwrap_or(false)
            || categories
                .iter()
                .any(|c| c.eq_ignore_ascii_case("breaking"));
        let public = |u: Option<String>| u.map(|u| plain(&u, 2048)).filter(|u| public_url(u));
        let source = plain(
            item.source_name
                .as_deref()
                .or(item.source_id.as_deref())
                .unwrap_or("NewsData"),
            60,
        );
        out.push(Article {
            title,
            source,
            published: item.pub_date.as_deref().and_then(parse_date),
            body,
            link: public(item.link).unwrap_or_default(),
            image: public(item.image_url),
            video: public(item.video_url),
            filter,
            breaking,
        });
    }
    Ok(out)
}
