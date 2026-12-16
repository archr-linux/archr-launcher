//! News data (plan 5, Task 3, F107-F109): KPlayer's g1/ge feeds, Agência
//! Brasil, DW and NewsData.io, parsed from recorded feeds (fixtures trimmed
//! to five items, recorded 2026-12-16) and fetched through fakes: nothing
//! here goes online.
use archr_player::keys::{Keys, Secret};
use archr_player::net::{public_url, Net};
use archr_player::news::{
    self, fetch, parse_feed, parse_feed_at, parse_newsdata, Filter, NewsPrefs, BODY_CHARS, FILTERS,
    MAX_ARTICLES,
};
use archr_scraper::keyed::{KeyedHttp, Method, Req, Resp};
use archr_scraper::{Http, NetError, Response};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/news")
            .join(name),
    )
    .unwrap()
}

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

const G1: &str = "https://g1.globo.com/rss/g1/";
const GE: &str = "https://ge.globo.com/rss/ge/";
const AB_SPORTS: &str = "https://agenciabrasil.ebc.com.br/rss/esportes/feed.xml";
static NEVER: AtomicBool = AtomicBool::new(false);

/// The network: url -> body; a URL not listed fails.
#[derive(Default)]
struct Web {
    pages: Mutex<HashMap<String, Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

impl Web {
    fn new(pages: &[(&str, Vec<u8>)]) -> Arc<Self> {
        let web = Web::default();
        for (u, b) in pages {
            web.put(u, b.clone());
        }
        Arc::new(web)
    }
    fn put(&self, url: &str, body: Vec<u8>) {
        self.pages.lock().unwrap().insert(url.into(), body);
    }
    fn down(&self) {
        self.pages.lock().unwrap().clear();
    }
    fn asked(&self) -> Vec<String> {
        let mut a = self.asked.lock().unwrap().clone();
        a.sort();
        a
    }
}

impl Http for Web {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push(url.into());
        match self.pages.lock().unwrap().get(url) {
            Some(body) => Ok(Response {
                status: 200,
                body: body.clone(),
            }),
            None => Err(NetError::Failed),
        }
    }
}

/// A request as the keyed client saw it: URL and secret headers.
type Call = (String, Vec<(String, String)>);

/// NewsData's side: what was asked, and a reply.
struct Data {
    reply: Mutex<Result<(u16, Vec<u8>), NetError>>,
    seen: Mutex<Vec<Call>>,
}

impl Data {
    fn answering(status: u16, body: &[u8]) -> Arc<Self> {
        Arc::new(Data {
            reply: Mutex::new(Ok((status, body.to_vec()))),
            seen: Mutex::new(Vec::new()),
        })
    }
    fn failing() -> Arc<Self> {
        Arc::new(Data {
            reply: Mutex::new(Err(NetError::Failed)),
            seen: Mutex::new(Vec::new()),
        })
    }
    fn calls(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
}

impl KeyedHttp for Data {
    fn send(&self, req: &Req, _cancel: &AtomicBool) -> Result<Resp, NetError> {
        assert_eq!(req.method, Method::Get);
        let headers = req
            .headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.expose().to_string()))
            .collect();
        self.seen
            .lock()
            .unwrap()
            .push((req.url.to_string(), headers));
        match &*self.reply.lock().unwrap() {
            Ok((status, body)) => Ok(Resp {
                status: *status,
                headers: Vec::new(),
                body: body.clone(),
            }),
            Err(_) => Err(NetError::Failed),
        }
    }
}

fn key(v: &str) -> Keys {
    Keys {
        newsdata: Some(Secret::new(v.to_owned())),
        ..Keys::default()
    }
}

fn run(
    web: &Arc<Web>,
    keys: &Keys,
    data: &Arc<Data>,
    prefs: &NewsPrefs,
    lang: &str,
    f: Filter,
    refresh: bool,
) -> Result<news::News, String> {
    let dir = tempfile::tempdir().unwrap();
    let net = Net::new(web.clone(), dir.path().to_path_buf(), 8 << 20);
    fetch(&net, &**data, keys, prefs, lang, f, refresh, &NEVER)
}

fn plain_run(web: &Arc<Web>, lang: &str, f: Filter) -> Result<news::News, String> {
    run(
        web,
        &Keys::default(),
        &Data::failing(),
        &NewsPrefs::default(),
        lang,
        f,
        false,
    )
}

fn rss(items: &[String]) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\"?><rss version=\"2.0\" xmlns:media=\"http://search.yahoo.com/mrss/\"><channel><title>t</title>{}</channel></rss>",
        items.concat()
    )
    .into_bytes()
}

fn item(title: &str, extra: &str) -> String {
    format!("<item><title>{title}</title><link>https://n.test/{title}</link>{extra}</item>")
}

#[test]
fn g1_and_ge_items_parse() {
    let g1 = parse_feed(&fixture("g1.xml"), Filter::Breaking, "g1").unwrap();
    assert_eq!(g1.len(), 5);
    let a = &g1[0];
    assert!(a
        .title
        .starts_with("Proprietários de veículos de outros estados"));
    assert_eq!(a.source, "g1");
    assert_eq!(a.published, Some(at(1_797_426_595)));
    assert!(a.link.starts_with("https://g1.globo.com/pa/para/noticia/"));
    assert!(a
        .image
        .as_deref()
        .unwrap()
        .starts_with("https://s2-g1.glbimg.com/4yQWfZ4Y"));
    assert!(a
        .body
        .starts_with("Os proprietários de veículos com placas"));
    assert!(!a.body.contains('<') && !a.body.contains("CDATA"));
    assert_eq!(a.filter, Filter::Breaking);
    let ge = parse_feed(&fixture("ge.xml"), Filter::Sports, "ge").unwrap();
    assert_eq!(ge.len(), 5);
    assert_eq!(ge[0].source, "ge");
    assert!(ge[0].image.as_deref().unwrap().ends_with("img-5901.jpg"));
    assert!(ge
        .iter()
        .all(|a| a.filter == Filter::Sports && a.published.is_some()));
}

#[test]
fn image_from_the_description_img() {
    let feed = rss(&[item(
        "A",
        "<description><![CDATA[<p><img src=\"https://i.test/a.jpg?x=1&amp;y=2\"/> Texto</p>]]></description>",
    )]);
    let got = parse_feed(&feed, Filter::All, "x").unwrap();
    assert_eq!(
        got[0].image.as_deref(),
        Some("https://i.test/a.jpg?x=1&y=2")
    );
    assert_eq!(got[0].body, "Texto");
}

#[test]
fn pt_br_sources_table() {
    let s = news::sources("pt_BR");
    let got: Vec<(Filter, &str, &str)> = s.iter().map(|f| (f.filter, f.url, f.name)).collect();
    let g = "https://g1.globo.com/rss/g1/";
    let ab = |x: &str| format!("https://agenciabrasil.ebc.com.br/rss/{x}/feed.xml");
    let want: Vec<(Filter, String, &str)> = vec![
        (Filter::Breaking, g.into(), "g1"),
        (Filter::World, format!("{g}mundo/"), "g1"),
        (Filter::Crime, format!("{g}brasil/"), "g1"),
        (Filter::Entertainment, format!("{g}pop-arte/"), "g1"),
        (Filter::Sports, "https://ge.globo.com/rss/ge/".into(), "ge"),
        (Filter::Breaking, ab("ultimasnoticias"), "Agência Brasil"),
        (Filter::World, ab("internacional"), "Agência Brasil"),
        (Filter::Crime, ab("justica"), "Agência Brasil"),
        (Filter::Entertainment, ab("cultura"), "Agência Brasil"),
        (Filter::Sports, ab("esportes"), "Agência Brasil"),
    ];
    let want: Vec<(Filter, &str, &str)> =
        want.iter().map(|(f, u, n)| (*f, u.as_str(), *n)).collect();
    assert_eq!(got, want);
}

#[test]
fn dw_sources_answer_in_every_other_language() {
    for (lang, code) in [
        ("en", "en"),
        ("es", "sp"),
        ("ru", "ru"),
        ("de", "de"),
        ("zh_CN", "chi"),
    ] {
        let s = news::sources(lang);
        assert_eq!(s[0].filter, Filter::All);
        assert_eq!(s[0].url, format!("https://rss.dw.com/rdf/rss-{code}-all"));
        assert!(s
            .iter()
            .all(|f| f.name == "DW" && f.url.starts_with("https://rss.dw.com/rdf/rss-")));
    }
}

#[test]
fn agencia_brasil_items_parse() {
    let got = parse_feed(
        &fixture("agenciabrasil.xml"),
        Filter::Sports,
        "Agência Brasil",
    )
    .unwrap();
    assert_eq!(got.len(), 5);
    let a = &got[0];
    assert_eq!(
        a.title,
        "Inter contrata técnico Jair Ventura para campanha na Série B de 2027"
    );
    assert_eq!(a.source, "Agência Brasil");
    assert_eq!(a.published, Some(at(1_797_372_720)));
    assert!(a
        .image
        .as_deref()
        .unwrap()
        .ends_with("jair_ventura_tecnico_inter_anuncio_15_12_2026_1.jpg?itok=E3oZo7Ht"));
    assert!(a
        .body
        .starts_with("O Internacional anunciou nesta terça-feira (15)"));
    assert!(!a.body.contains("Logo") && !a.body.contains('<') && !a.body.contains("&lt;"));
    assert!(a
        .link
        .starts_with("https://agenciabrasil.ebc.com.br/esportes/noticia/"));
}

#[test]
fn dw_rdf_parses() {
    let got = parse_feed(&fixture("dw-rdf.xml"), Filter::All, "DW").unwrap();
    assert_eq!(got.len(), 5);
    let a = &got[0];
    assert_eq!(
        a.title,
        "Ukraine: US hails record prisoner swap as Russia's strikes continue"
    );
    assert_eq!(a.source, "DW");
    assert_eq!(a.published, Some(at(1_797_420_360)));
    assert_eq!(
        a.link,
        "https://www.dw.com/en/ukraine-us-hails-record-prisoner-swap-as-russia-s-strikes-continue/live-80238867"
    );
    assert!(a.body.starts_with("US envoys visiting Belarus"));
}

#[test]
fn atom_parses() {
    let got = parse_feed(&fixture("atom.xml"), Filter::All, "Blog").unwrap();
    assert_eq!(got.len(), 5);
    let a = &got[0];
    assert_eq!(a.title, "Announcing Rust 1.100.1");
    assert_eq!(
        a.link,
        "https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/"
    );
    assert_eq!(a.published, Some(at(1_795_737_600)));
    assert!(a
        .body
        .starts_with("The Rust team has published a new point release"));
    assert!(!a.body.contains('<') && !a.body.contains("&lt;"));
}

#[test]
fn newsdata_parses_and_maps_categories() {
    let got = parse_newsdata(&fixture("newsdata.json")).unwrap();
    let f: Vec<Filter> = got.iter().map(|a| a.filter).collect();
    assert_eq!(
        f,
        [
            Filter::Sports,
            Filter::World,
            Filter::Crime,
            Filter::Entertainment,
            Filter::Breaking
        ]
    );
    assert_eq!(got[0].title, "Seleção vence e avança");
    assert_eq!(got[0].source, "Fonte Diaria");
    assert_eq!(got[0].published, Some(at(1_797_420_600)));
    assert_eq!(got[0].link, "https://example-news.test/n/1");
    // The paid-plan placeholder is not the text: the description is.
    assert_eq!(got[0].body, "Resumo da noticia 1.");
    // Real content is plain text.
    assert_eq!(
        got[3].body,
        "Texto completo do festival com negrito e & entidades."
    );
    assert_eq!(
        got[3].video.as_deref(),
        Some("https://video.example-news.test/f.mp4")
    );
    // The private image is dropped.
    assert_eq!(got[4].image, None);
    assert!(got[4].breaking);
    assert!(!got[0].breaking);
    // A failed answer is an error.
    assert!(parse_newsdata(b"{\"status\":\"error\",\"results\":{\"message\":\"x\"}}").is_err());
    assert!(parse_newsdata(b"<html>").is_err());
}

#[test]
fn html_portal_is_an_error_not_items() {
    assert!(parse_feed(&fixture("portal.html"), Filter::All, "x").is_err());
    assert!(parse_feed(b"", Filter::All, "x").is_err());
    assert!(parse_feed(b"<rss><channel><item><title>x", Filter::All, "x").is_err());
    // Through the fetch: every feed answers with the portal's page.
    let page = fixture("portal.html");
    let pages: Vec<(&str, Vec<u8>)> = news::sources("pt_BR")
        .iter()
        .map(|s| (s.url, page.clone()))
        .collect();
    let web = Web::new(&pages);
    assert!(plain_run(&web, "pt_BR", Filter::All).is_err());
}

#[test]
fn pt_br_filter_merges_globo_and_agencia_brasil() {
    let ge = fixture("ge.xml");
    // One story both agencies carry: the same link.
    let first_link = |text: &str| {
        let item = text.find("<item>").unwrap();
        let i = item + text[item..].find("<link>").unwrap() + 6;
        (i, i + text[i..].find("</link>").unwrap())
    };
    let ge_text = String::from_utf8(ge.clone()).unwrap();
    let (a, b) = first_link(&ge_text);
    let ge_link = ge_text[a..b].to_string();
    let ab_text = String::from_utf8(fixture("agenciabrasil.xml")).unwrap();
    let (i, j) = first_link(&ab_text);
    let ab = format!("{}{}{}", &ab_text[..i], ge_link, &ab_text[j..]);
    let web = Web::new(&[(GE, ge), (AB_SPORTS, ab.into_bytes())]);
    let got = plain_run(&web, "pt_BR", Filter::Sports).unwrap();
    assert!(!got.stale);
    assert_eq!(got.articles.len(), 9, "5 + 5 - 1 shared link");
    let mut links: Vec<&str> = got.articles.iter().map(|a| a.link.as_str()).collect();
    links.sort();
    links.dedup();
    assert_eq!(links.len(), 9);
    let times: Vec<_> = got.articles.iter().map(|a| a.published).collect();
    assert!(times.windows(2).all(|w| w[0] >= w[1]), "newest first");
    let sources: Vec<&str> = got.articles.iter().map(|a| a.source.as_str()).collect();
    assert!(sources.contains(&"ge") && sources.contains(&"Agência Brasil"));
    assert!(got.articles.iter().all(|a| a.filter == Filter::Sports));
    // Only the Sports feeds were asked for.
    assert_eq!(web.asked(), [AB_SPORTS, GE]);
}

#[test]
fn one_feed_down_keeps_the_others() {
    let web = Web::new(&[(AB_SPORTS, fixture("agenciabrasil.xml"))]);
    let got = plain_run(&web, "pt_BR", Filter::Sports).unwrap();
    assert_eq!(got.articles.len(), 5);
    assert!(got.articles.iter().all(|a| a.source == "Agência Brasil"));
    // The union with most feeds down still shows what answered.
    let web = Web::new(&[(G1, fixture("g1.xml"))]);
    assert_eq!(
        plain_run(&web, "pt_BR", Filter::All)
            .unwrap()
            .articles
            .len(),
        5
    );
    // All down and nothing cached: an error.
    let web = Web::new(&[]);
    assert!(plain_run(&web, "pt_BR", Filter::All).is_err());
}

#[test]
fn all_is_union_dedup_newest_first() {
    // Every g1 section answers with the same feed: its links repeat.
    let mut pages: Vec<(&str, Vec<u8>)> = Vec::new();
    for s in news::sources("pt_BR") {
        let body = match s.name {
            "g1" => fixture("g1.xml"),
            "ge" => fixture("ge.xml"),
            _ => fixture("agenciabrasil.xml"),
        };
        pages.push((s.url, body));
    }
    let web = Web::new(&pages);
    let got = plain_run(&web, "pt_BR", Filter::All).unwrap();
    assert_eq!(got.articles.len(), 15);
    let times: Vec<_> = got.articles.iter().map(|a| a.published).collect();
    assert!(times.windows(2).all(|w| w[0] >= w[1]));
    assert_eq!(web.asked().len(), 10);
}

#[test]
fn at_most_60() {
    let items: Vec<String> = (0..80)
        .map(|i| {
            item(
                &format!("N{i}"),
                &format!(
                    "<pubDate>Wed, 16 Dec 2026 13:{:02}:00 -0000</pubDate>",
                    i % 60
                ),
            )
        })
        .collect();
    let web = Web::new(&[(G1, rss(&items))]);
    let got = plain_run(&web, "pt_BR", Filter::Breaking).unwrap();
    assert_eq!(got.articles.len(), MAX_ARTICLES);
    assert_eq!(MAX_ARTICLES, 60);
}

#[test]
fn body_cut_at_1300_chars_on_a_char_boundary() {
    // Six characters a unit: the cut lands inside a word, after "abcd".
    let text: String = "abcdé ".repeat(600);
    let feed = rss(&[item("A", &format!("<description>{text}</description>"))]);
    let a = &parse_feed(&feed, Filter::All, "x").unwrap()[0];
    assert_eq!(BODY_CHARS, 1300);
    assert_eq!(a.body.chars().count(), 1300);
    assert!(a.body.starts_with("abcdé abcdé"));
    assert!(a.body.ends_with("abcd"));
    // A short one is whole.
    let feed = rss(&[item("B", "<description>curto</description>")]);
    assert_eq!(
        parse_feed(&feed, Filter::All, "x").unwrap()[0].body,
        "curto"
    );
}

#[test]
fn script_and_tags_stripped() {
    let desc = "&lt;p&gt;Ol&amp;aacute; &lt;b&gt;mundo&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt;&lt;style&gt;p{color:red}&lt;/style&gt; &amp;amp; fim&amp;#33;&amp;#7;&amp;#8203;&lt;/p&gt;";
    let feed = rss(&[item(
        "T &lt;i&gt;ok&lt;/i&gt; &amp;amp; &amp;quot;x&amp;quot;",
        &format!("<description>{desc}</description>"),
    )]);
    let a = &parse_feed(&feed, Filter::All, "x").unwrap()[0];
    assert_eq!(a.title, "T ok & \"x\"");
    assert_eq!(a.body, "Olá mundo & fim!");
    // Tags in CDATA too, and a literal less-than sign stays.
    let feed = rss(&[item(
        "U",
        "<description><![CDATA[<div>1 < 2</div><script>x()</script><!-- c -->fim]]></description>",
    )]);
    assert_eq!(
        parse_feed(&feed, Filter::All, "x").unwrap()[0].body,
        "1 < 2 fim"
    );
}

#[test]
fn private_and_file_urls_dropped() {
    for bad in [
        "http://192.168.0.1/x.jpg",
        "file:///etc/passwd",
        "http://[fd00::1]/",
        "http://127.0.0.1/",
        "http://localhost/a",
        "http://printer.local/a",
        "http://10.1.2.3:8080/a",
        "http://169.254.1.1/a",
        "http://100.64.0.1/a",
        "http://[::1]/",
        "http://[fe80::1]/",
        "http://[::ffff:10.0.0.1]/",
        "http://2130706433/",
        "http://0x7f.1/",
        "ftp://example.com/a",
        "https://user:pw@example.com/a",
        "https://example.com/a b",
        "",
    ] {
        assert!(!public_url(bad), "{bad}");
    }
    for good in [
        "https://g1.globo.com/rss/g1/",
        "http://example.com:8080/a?b=c",
        "https://8.8.8.8/x",
        "https://[2001:4860:4860::8888]/x",
        "https://s2-g1.glbimg.com/a=/i.s3.glbimg.com/v1/x.webp",
    ] {
        assert!(public_url(good), "{good}");
    }
    let feed = rss(&["<item><title>P</title><link>file:///etc/passwd</link>\
         <media:content url=\"http://192.168.0.1/x.jpg\" medium=\"image\"/>\
         <enclosure url=\"http://[fd00::1]/v.mp4\" type=\"video/mp4\"/></item>"
        .to_string()]);
    let a = &parse_feed(&feed, Filter::All, "x").unwrap()[0];
    assert_eq!(
        (a.link.as_str(), a.image.clone(), a.video.clone()),
        ("", None, None)
    );
}

#[test]
fn video_detected_by_type_and_extension() {
    let video = |extra: &str| {
        parse_feed(&rss(&[item("V", extra)]), Filter::All, "x").unwrap()[0]
            .video
            .clone()
    };
    assert_eq!(
        video("<enclosure url=\"https://v.test/a\" type=\"video/mp4\"/>").as_deref(),
        Some("https://v.test/a")
    );
    assert_eq!(
        video("<media:content url=\"https://v.test/a.m3u8?t=1\"/>").as_deref(),
        Some("https://v.test/a.m3u8?t=1")
    );
    for ext in ["mp4", "webm", "mov", "ts"] {
        let u = format!("https://v.test/clip.{ext}");
        assert_eq!(
            video(&format!(
                "<enclosure url=\"{u}\" type=\"application/octet-stream\"/>"
            ))
            .as_deref(),
            Some(u.as_str())
        );
    }
    // A picture is not a video, and not the other way round.
    let got = parse_feed(
        &rss(&[item(
            "W",
            "<enclosure url=\"https://v.test/a.jpg\" type=\"image/jpeg\"/>",
        )]),
        Filter::All,
        "x",
    )
    .unwrap();
    assert_eq!(got[0].video, None);
    assert_eq!(got[0].image.as_deref(), Some("https://v.test/a.jpg"));
}

#[test]
fn breaking_flag_rules() {
    let now = at(1_797_426_595 + 3600); // an hour after the first g1 item
    let g1 = parse_feed_at(&fixture("g1.xml"), Filter::Breaking, "g1", now).unwrap();
    assert!(g1[0].breaking, "1 h old, Breaking feed");
    let late = at(1_797_426_595 + 3 * 3600);
    let g1 = parse_feed_at(&fixture("g1.xml"), Filter::Breaking, "g1", late).unwrap();
    assert!(g1.iter().all(|a| !a.breaking), "older than 2 h");
    // The same fresh item from another section is not breaking.
    let w = parse_feed_at(&fixture("g1.xml"), Filter::World, "g1", now).unwrap();
    assert!(w.iter().all(|a| !a.breaking));
    // No date: not breaking.
    let feed = rss(&[item("N", "")]);
    assert!(!parse_feed_at(&feed, Filter::Breaking, "x", now).unwrap()[0].breaking);
}

#[test]
fn dates_in_every_format() {
    let one = |d: &str| {
        parse_feed(
            &rss(&[item("D", &format!("<pubDate>{d}</pubDate>"))]),
            Filter::All,
            "x",
        )
        .unwrap()[0]
            .published
    };
    let want = Some(at(1_797_426_595));
    assert_eq!(one("Wed, 16 Dec 2026 13:09:55 -0000"), want);
    assert_eq!(one("Wed, 16 Dec 2026 13:09:55 GMT"), want);
    assert_eq!(one("16 Dec 2026 10:09:55 -0300"), want);
    assert_eq!(one("2026-12-16T13:09:55Z"), want);
    assert_eq!(one("2026-12-16T13:09:55.250+00:00"), want);
    assert_eq!(one("2026-12-16T10:09:55-03:00"), want);
    assert_eq!(one("2026-12-16 13:09:55"), want);
    assert_eq!(one("not a date"), None);
    assert_eq!(one("Wed, 31 Feb 2026 13:09:55 GMT"), None);
}

#[test]
fn stale_copy_when_network_fails() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(&[
        (GE, fixture("ge.xml")),
        (AB_SPORTS, fixture("agenciabrasil.xml")),
    ]);
    let net = Net::new(web.clone(), dir.path().to_path_buf(), 8 << 20);
    let (keys, data, prefs) = (Keys::default(), Data::failing(), NewsPrefs::default());
    let first = fetch(
        &net,
        &*data,
        &keys,
        &prefs,
        "pt_BR",
        Filter::Sports,
        false,
        &NEVER,
    )
    .unwrap();
    assert!(!first.stale);
    web.down();
    let again = fetch(
        &net,
        &*data,
        &keys,
        &prefs,
        "pt_BR",
        Filter::Sports,
        true,
        &NEVER,
    )
    .unwrap();
    assert!(again.stale);
    assert_eq!(again.articles.len(), first.articles.len());
    assert_eq!(again.articles[0].title, first.articles[0].title);
}

#[test]
fn fresh_copy_is_not_asked_again_within_the_ttl() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(&[
        (GE, fixture("ge.xml")),
        (AB_SPORTS, fixture("agenciabrasil.xml")),
    ]);
    let net = Net::new(web.clone(), dir.path().to_path_buf(), 8 << 20);
    let (keys, data, prefs) = (Keys::default(), Data::failing(), NewsPrefs::default());
    for refresh in [false, false, true] {
        fetch(
            &net,
            &*data,
            &keys,
            &prefs,
            "pt_BR",
            Filter::Sports,
            refresh,
            &NEVER,
        )
        .unwrap();
    }
    assert_eq!(
        web.asked().len(),
        4,
        "two feeds, asked again only on refresh"
    );
    assert_eq!(news::NEWS_TTL, Duration::from_secs(600));
}

#[test]
fn newsdata_error_falls_back_to_feeds() {
    let web = Web::new(&[
        (GE, fixture("ge.xml")),
        (AB_SPORTS, fixture("agenciabrasil.xml")),
    ]);
    for data in [
        Data::answering(401, b"{\"status\":\"error\"}"),
        Data::answering(200, b"<html>login</html>"),
        Data::answering(200, b"{\"status\":\"error\",\"results\":{}}"),
        Data::failing(),
    ] {
        let got = run(
            &web,
            &key("pub_abc12345"),
            &data,
            &NewsPrefs::default(),
            "pt_BR",
            Filter::Sports,
            false,
        )
        .unwrap();
        assert_eq!(data.calls(), 1);
        assert_eq!(got.articles.len(), 10, "the feeds filled it");
    }
    // An answer with articles is used, and the feeds are not asked.
    let web = Web::new(&[]);
    let data = Data::answering(200, &fixture("newsdata.json"));
    let got = run(
        &web,
        &key("pub_abc12345"),
        &data,
        &NewsPrefs::default(),
        "pt_BR",
        Filter::All,
        false,
    )
    .unwrap();
    assert_eq!(got.articles.len(), 5);
    assert!(web.asked().is_empty());
    let (url, _) = data.seen.lock().unwrap()[0].clone();
    assert_eq!(
        url,
        "https://newsdata.io/api/1/latest?language=pt&country=br&category=world,breaking,crime,entertainment,sports"
    );
    // A filter asks for its own category.
    let data = Data::answering(200, &fixture("newsdata.json"));
    run(
        &web,
        &key("pub_abc12345"),
        &data,
        &NewsPrefs::default(),
        "en",
        Filter::Sports,
        false,
    )
    .unwrap();
    assert_eq!(
        data.seen.lock().unwrap()[0].0,
        "https://newsdata.io/api/1/latest?language=en&category=sports"
    );
}

#[test]
fn key_only_in_header() {
    let secret = "pub_SECRETSECRET1234567890";
    let web = Web::new(&[]);
    let data = Data::answering(200, &fixture("newsdata.json"));
    run(
        &web,
        &key(secret),
        &data,
        &NewsPrefs::default(),
        "pt_BR",
        Filter::World,
        false,
    )
    .unwrap();
    let seen = data.seen.lock().unwrap();
    let (url, headers) = &seen[0];
    assert!(!url.contains("SECRETSECRET") && !url.contains("apikey") && !url.contains("pub_"));
    assert_eq!(headers, &[("X-ACCESS-KEY".to_string(), secret.to_string())]);
    // And no key, no call.
    let data = Data::answering(200, &fixture("newsdata.json"));
    let web = Web::new(&[(GE, fixture("ge.xml"))]);
    let _ = run(
        &web,
        &Keys::default(),
        &data,
        &NewsPrefs::default(),
        "pt_BR",
        Filter::Sports,
        false,
    );
    assert_eq!(data.calls(), 0);
}

#[test]
fn turned_off_source_is_not_fetched() {
    let web = Web::new(&[
        (G1, fixture("g1.xml")),
        (GE, fixture("ge.xml")),
        (AB_SPORTS, fixture("agenciabrasil.xml")),
    ]);
    let prefs = NewsPrefs {
        off: vec!["g1".into()],
    };
    let got = run(
        &web,
        &Keys::default(),
        &Data::failing(),
        &prefs,
        "pt_BR",
        Filter::All,
        false,
    )
    .unwrap();
    assert!(web
        .asked()
        .iter()
        .all(|u| !u.starts_with("https://g1.globo.com")));
    assert!(got.articles.iter().all(|a| a.source != "g1"));
    assert!(got.articles.iter().any(|a| a.source == "ge"));
    assert_eq!(
        news::sources_for("pt_BR", &prefs).len(),
        6,
        "four g1 feeds out of ten"
    );
    // NewsData has its own row: off, it is not called even with a key.
    let data = Data::answering(200, &fixture("newsdata.json"));
    let prefs = NewsPrefs {
        off: vec!["NewsData".into()],
    };
    run(
        &web,
        &key("pub_abc12345"),
        &data,
        &prefs,
        "pt_BR",
        Filter::All,
        false,
    )
    .unwrap();
    assert_eq!(data.calls(), 0);
}

#[test]
fn all_off_means_all_on() {
    let web = Web::new(&[
        (GE, fixture("ge.xml")),
        (AB_SPORTS, fixture("agenciabrasil.xml")),
    ]);
    let off = NewsPrefs {
        off: vec!["g1".into(), "ge".into(), "Agência Brasil".into()],
    };
    assert!(news::sources_for("pt_BR", &off).is_empty());
    let got = run(
        &web,
        &Keys::default(),
        &Data::failing(),
        &off,
        "pt_BR",
        Filter::Sports,
        false,
    )
    .unwrap();
    assert_eq!(
        got.articles.len(),
        10,
        "never an empty news screen by a setting"
    );
    assert_eq!(web.asked(), [AB_SPORTS, GE]);
    // With a key and its row on, the feeds' being off is respected.
    let web = Web::new(&[]);
    let data = Data::answering(200, &fixture("newsdata.json"));
    let got = run(
        &web,
        &key("pub_abc12345"),
        &data,
        &off,
        "pt_BR",
        Filter::All,
        false,
    )
    .unwrap();
    assert_eq!((got.articles.len(), web.asked().len()), (5, 0));
}

#[test]
fn prefs_roundtrip() {
    use archr_player::prefs::Prefs;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arch-player/preferences.json");
    let mut p = Prefs::default();
    assert!(p.news.off.is_empty());
    p.news.set("g1", false);
    p.news.set("DW", false);
    p.news.set("DW", false);
    assert_eq!(p.news.off, ["g1", "DW"]);
    p.save(&path).unwrap();
    let back = Prefs::load(&path);
    assert_eq!(back, p);
    assert!(back.news.is_off("g1") && !back.news.is_off("ge"));
    let mut n = back.news;
    n.set("g1", true);
    assert_eq!(n.off, ["DW"]);
    // An older file has no `news`: everything on.
    std::fs::write(&path, "{\"home_inverted\":true}").unwrap();
    assert!(Prefs::load(&path).news.off.is_empty());
}

#[test]
fn dw_filter_without_feed_keeps_the_all_items_by_link_path() {
    let all = |links: &[&str]| {
        let items: Vec<String> = links
            .iter()
            .enumerate()
            .map(|(i, l)| {
                format!(
                    "<item><title>I{i}</title><link>{l}</link><pubDate>Wed, 16 Dec 2026 1{i}:00:00 GMT</pubDate></item>"
                )
            })
            .collect();
        rss(&items)
    };
    let web = Web::new(&[(
        "https://rss.dw.com/rdf/rss-de-all",
        all(&[
            "https://www.dw.com/de/sport/a-1",
            "https://www.dw.com/de/politik/a-2",
            "https://www.dw.com/de/kultur/a-3",
        ]),
    )]);
    // German has no Crime feed and nothing names it: the empty state.
    let got = plain_run(&web, "de", Filter::Crime).unwrap();
    assert!(got.articles.is_empty());
    // A filter with no feed keeps the All items whose link path names it.
    let web = Web::new(&[(
        "https://rss.dw.com/rdf/rss-en-all",
        all(&[
            "https://www.dw.com/en/x/a-1",
            "https://www.dw.com/en/crime/a-2",
        ]),
    )]);
    let got = plain_run(&web, "en", Filter::Crime).unwrap();
    assert_eq!(got.articles.len(), 1);
    assert_eq!(got.articles[0].filter, Filter::Crime);
}

#[test]
fn filters_are_in_chip_order() {
    assert_eq!(
        FILTERS,
        [
            Filter::All,
            Filter::Breaking,
            Filter::World,
            Filter::Crime,
            Filter::Entertainment,
            Filter::Sports
        ]
    );
}
