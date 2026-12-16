//! Notícias (plan 5, Task 4; F019, F107-F110): the list (S13a) and the
//! reader (S13b) driven with buttons against fake feeds, a fake NewsData
//! and a daemon link that records what it would send. Nothing here goes
//! online.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::keys::Secret;
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::net::Net;
use archr_player::news::{self, Filter, FILTERS};
use archr_player::screens::home::{card_target, Card, Focus, Home};
use archr_player::screens::news::NewsScreen;
use archr_player::screens::options::{Options, Section};
use archr_player::screens::REGISTERED;
use archr_player_proto::{Command, Kind};
use archr_scraper::keyed::{KeyedHttp, Req, Resp};
use archr_scraper::{Http, NetError, Response};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// The feeds: every g1, ge and Agência Brasil address answers three items
/// whose titles carry the feed's last path word; "Bravo" has a video.
/// A gate holds the answers back until the test opens it.
struct Web {
    up: AtomicBool,
    asked: Mutex<Vec<String>>,
    threads: Mutex<Vec<ThreadId>>,
    gate: (Mutex<bool>, Condvar),
}

impl Web {
    fn new(up: bool) -> Arc<Self> {
        Arc::new(Web {
            up: AtomicBool::new(up),
            asked: Mutex::new(Vec::new()),
            threads: Mutex::new(Vec::new()),
            gate: (Mutex::new(true), Condvar::new()),
        })
    }
    fn closed() -> Arc<Self> {
        let web = Web::new(true);
        *web.gate.0.lock().unwrap() = false;
        web
    }
    fn open(&self) {
        *self.gate.0.lock().unwrap() = true;
        self.gate.1.notify_all();
    }
}

fn body(url: &str) -> Vec<u8> {
    let tag = url
        .trim_end_matches('/')
        .rsplit('/')
        .find(|s| !s.is_empty() && *s != "feed.xml")
        .unwrap_or("x")
        .to_owned();
    let item = |name: &str, hour: u32, extra: &str| {
        format!(
            "<item><title>{tag} {name}</title><link>https://n.test/{tag}-{name}</link>\
             <pubDate>Wed, 16 Dec 2026 {hour:02}:00:00 GMT</pubDate>\
             <description>Texto de {name}.</description>{extra}</item>"
        )
    };
    format!(
        "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>t</title>{}{}{}</channel></rss>",
        item("Alpha", 12, ""),
        item(
            "Bravo",
            11,
            "<enclosure url=\"https://video.example-news.test/b.mp4\" type=\"video/mp4\"/>"
        ),
        item("Charlie", 10, "")
    )
    .into_bytes()
}

impl Http for Web {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.threads
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        {
            let (open, cv) = &self.gate;
            let mut open = open.lock().unwrap();
            let until = Instant::now() + Duration::from_secs(10);
            while !*open && Instant::now() < until {
                open = cv.wait_timeout(open, Duration::from_millis(50)).unwrap().0;
            }
        }
        self.asked.lock().unwrap().push(url.to_owned());
        let known = ["g1.globo.com", "ge.globo.com", "agenciabrasil.ebc.com.br"]
            .iter()
            .any(|h| url.contains(h));
        if !self.up.load(Ordering::SeqCst) || !known {
            return Err(NetError::Failed);
        }
        Ok(Response {
            status: 200,
            body: body(url),
        })
    }
}

/// NewsData: its recorded-shape answer, and how often it was asked.
struct Data {
    calls: Mutex<usize>,
}

impl KeyedHttp for Data {
    fn send(&self, _req: &Req, _cancel: &AtomicBool) -> Result<Resp, NetError> {
        *self.calls.lock().unwrap() += 1;
        Ok(Resp {
            status: 200,
            headers: Vec::new(),
            body: std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/news/newsdata.json"),
            )
            .unwrap(),
        })
    }
}

fn cx_in(dir: &Path, web: &Arc<Web>) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.daemon = DaemonLink::recording();
    let http: Arc<dyn Http> = web.clone();
    cx.net = Arc::new(Net::new(http, dir.join("cache"), 8 << 20));
    cx
}

fn settle(s: &mut NewsScreen, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let _ = s.poll(cx);
        if !s.loading() || Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = s.poll(cx);
}

fn open(cx: &mut Cx) -> NewsScreen {
    let mut s = NewsScreen::open(cx, ScreenId::S13a);
    settle(&mut s, cx);
    s
}

fn press(s: &mut NewsScreen, cx: &mut Cx, b: Button) -> Nav {
    let nav = s.input(b, cx);
    settle(s, cx);
    nav
}

fn titles(s: &NewsScreen) -> Vec<String> {
    s.articles().iter().map(|a| a.title.clone()).collect()
}

#[test]
fn home_news_card_opens_s13a() {
    assert_eq!(card_target(Card::NewsScores), Some(ScreenId::S13a));
    assert!(REGISTERED.contains(&ScreenId::S13a));
    assert!(REGISTERED.contains(&ScreenId::S13b));
    let mut cx = Cx::fixture(640, 480);
    let mut home = Home::new(&mut cx);
    // The card is the fifth: the second row, the second column.
    home.input(Button::Down, &mut cx);
    home.input(Button::Right, &mut cx);
    assert_eq!(home.focus(), Focus::Card(Card::NewsScores));
    assert!(matches!(
        home.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S13a)
    ));
}

#[test]
fn filters_cycle_with_x_and_left_right() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    assert_eq!(s.id(), ScreenId::S13a);
    assert_eq!(s.filter(), Filter::All);
    assert!(!s.articles().is_empty());
    let all = titles(&s);
    press(&mut s, &mut cx, Button::X);
    assert_eq!(s.filter(), Filter::Breaking);
    assert_ne!(titles(&s), all, "another filter, another list");
    press(&mut s, &mut cx, Button::Right);
    assert_eq!(s.filter(), Filter::World);
    assert!(titles(&s).iter().any(|t| t.starts_with("mundo")));
    assert!(!titles(&s).iter().any(|t| t.starts_with("pop-arte")));
    press(&mut s, &mut cx, Button::Left);
    assert_eq!(s.filter(), Filter::Breaking);
    press(&mut s, &mut cx, Button::Left);
    press(&mut s, &mut cx, Button::Left);
    assert_eq!(
        s.filter(),
        *FILTERS.last().unwrap(),
        "Left wraps to the last"
    );
    press(&mut s, &mut cx, Button::X);
    assert_eq!(s.filter(), Filter::All, "X wraps to the first");
    assert_eq!(titles(&s), all);
}

#[test]
fn a_opens_reader_b_returns() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    press(&mut s, &mut cx, Button::Down);
    assert_eq!(s.focus(), 1);
    assert!(matches!(press(&mut s, &mut cx, Button::A), Nav::Stay));
    assert_eq!(s.id(), ScreenId::S13b);
    assert_eq!(s.reading(), Some(1));
    // B goes back to the list, on the same row; B again leaves.
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Stay));
    assert_eq!(s.id(), ScreenId::S13a);
    assert_eq!(s.focus(), 1);
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn reader_l1r1_moves_between_articles() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    let n = s.articles().len();
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.reading(), Some(0));
    press(&mut s, &mut cx, Button::R);
    assert_eq!(s.reading(), Some(1));
    press(&mut s, &mut cx, Button::Right);
    assert_eq!(s.reading(), Some(2));
    press(&mut s, &mut cx, Button::L);
    assert_eq!(s.reading(), Some(1));
    press(&mut s, &mut cx, Button::Left);
    press(&mut s, &mut cx, Button::L);
    assert_eq!(s.reading(), Some(0), "the first article has no previous");
    for _ in 0..n + 3 {
        press(&mut s, &mut cx, Button::R);
    }
    assert_eq!(s.reading(), Some(n - 1), "the last has no next");
    // Back on the list the row is the article read.
    press(&mut s, &mut cx, Button::B);
    assert_eq!(s.focus(), n - 1);
}

#[test]
fn start_plays_video_as_owned_stream() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    let at = s
        .articles()
        .iter()
        .position(|a| a.video.is_some())
        .expect("a video");
    for _ in 0..at {
        press(&mut s, &mut cx, Button::Down);
    }
    let nav = press(&mut s, &mut cx, Button::Start);
    assert!(
        matches!(nav, Nav::Push(ScreenId::S09a)),
        "S09a over the list"
    );
    let sent = cx.daemon.sent();
    let Some(Command::Load { kind, items, .. }) = sent.last() else {
        panic!("a Load: {sent:?}");
    };
    assert_eq!(*kind, Kind::Stream, "owned: it stops when the app leaves");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].path, "https://video.example-news.test/b.mp4");
    assert!(items[0].title.as_deref().unwrap().ends_with("Bravo"));
    // The reader's X does the same.
    cx.daemon = DaemonLink::recording();
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.id(), ScreenId::S13b);
    assert!(matches!(
        press(&mut s, &mut cx, Button::X),
        Nav::Push(ScreenId::S09a)
    ));
    assert_eq!(cx.daemon.sent().len(), 1);
}

#[test]
fn start_without_video_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    assert!(s.articles()[0].video.is_none());
    assert!(matches!(press(&mut s, &mut cx, Button::Start), Nav::Stay));
    assert!(cx.daemon.sent().is_empty());
    assert!(cx.toast.is_none());
    press(&mut s, &mut cx, Button::A);
    assert!(matches!(press(&mut s, &mut cx, Button::X), Nav::Stay));
    assert!(cx.daemon.sent().is_empty());
}

#[test]
fn l1r1_switches_to_scores() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    for b in [Button::L, Button::R] {
        let nav = press(&mut s, &mut cx, b);
        if REGISTERED.contains(&ScreenId::S14a) {
            assert!(matches!(nav, Nav::Replace(ScreenId::S14a)));
        } else {
            // Placar is Task 5's: "Em breve", never another screen.
            assert!(matches!(nav, Nav::Stay));
            assert_eq!(cx.toast.as_ref().unwrap().text, "Em breve");
        }
    }
}

#[test]
fn offline_with_cache_toasts_stale() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    let before = titles(&s);
    assert!(cx.toast.is_none());
    web.up.store(false, Ordering::SeqCst);
    // Y asks again; the network is down; the disk copy is shown.
    press(&mut s, &mut cx, Button::Y);
    assert_eq!(titles(&s), before);
    assert!(!s.failed());
    assert_eq!(cx.toast.as_ref().unwrap().text, cx.t("player.nws.stale"));
}

#[test]
fn offline_without_cache_shows_empty_state() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(false);
    let mut cx = cx_in(dir.path(), &web);
    let s = open(&mut cx);
    assert!(s.failed());
    assert!(s.articles().is_empty());
    // The empty state draws, whole, at the three sizes.
    use archr_player::app::{capture_all, Fixture, Job};
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/arch-player-captures");
    let jobs: Vec<Job> = [(640, 480), (720, 720), (1024, 768)]
        .into_iter()
        .map(|(w, h)| Job {
            id: ScreenId::S13a,
            w,
            h,
            out: out.join(format!("s13a-offline-{w}x{h}.png")),
            fixture: Fixture::Empty,
        })
        .collect();
    let shots = capture_all(&jobs).unwrap();
    for (job, boxes) in jobs.iter().zip(&shots) {
        let texts: Vec<&str> = boxes.iter().map(|b| b.text.as_str()).collect();
        assert!(
            texts.contains(&"Não foi possível carregar as notícias"),
            "{}: {texts:?}",
            job.out.display()
        );
        for b in boxes {
            assert!(b.width <= b.rect.width(), "cut: {:?}", b.text);
            assert!(b.rect.right() <= job.w as i32 && b.rect.bottom() <= job.h as i32);
        }
    }
}

#[test]
fn fetch_never_runs_on_the_render_thread() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::closed();
    let mut cx = cx_in(dir.path(), &web);
    // The feeds are held back: opening the screen must still return.
    let started = Instant::now();
    let mut s = NewsScreen::open(&mut cx, ScreenId::S13a);
    assert!(started.elapsed() < Duration::from_secs(2), "open blocked");
    assert!(s.loading());
    assert!(s.articles().is_empty());
    s.input(Button::Y, &mut cx);
    s.input(Button::X, &mut cx);
    web.open();
    settle(&mut s, &mut cx);
    let me = std::thread::current().id();
    let threads = web.threads.lock().unwrap();
    assert!(!threads.is_empty());
    assert!(
        threads.iter().all(|t| *t != me),
        "a request ran on the UI thread"
    );
}

#[test]
fn a_visit_does_not_spend_newsdata_credits() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let data = Arc::new(Data {
        calls: Mutex::new(0),
    });
    cx.news_http = data.clone();
    cx.keys.newsdata = Some(Secret::new("pub_0123456789abcdef".into()));
    let calls = || *data.calls.lock().unwrap();
    let s = open(&mut cx);
    assert_eq!(calls(), 1);
    assert!(!s.articles().is_empty());
    drop(s);
    // Leave and come back: kept for the TTL, no new call.
    let mut s = open(&mut cx);
    assert_eq!(calls(), 1, "the second visit used the kept answer");
    assert!(!s.articles().is_empty());
    // Another filter is another entry.
    press(&mut s, &mut cx, Button::X);
    assert_eq!(calls(), 2);
    press(&mut s, &mut cx, Button::Left);
    assert_eq!(calls(), 2, "back to a kept filter");
    // Y always asks.
    press(&mut s, &mut cx, Button::Y);
    assert_eq!(calls(), 3);
    // Turning the source off changes the answer: not the kept one.
    drop(s);
    cx.prefs.news.set(news::NEWSDATA_NAME, false);
    let _s = open(&mut cx);
    assert_eq!(calls(), 3, "NewsData is off: its client is not asked");
}

#[test]
fn newsdata_client_reaches_newsdata_only() {
    let dir = tempfile::tempdir().unwrap();
    let client = news::keyed_client(dir.path().to_path_buf());
    assert!(client.allowed("https://newsdata.io/api/1/latest?language=pt"));
    assert!(!client.allowed("http://newsdata.io/api/1/latest"));
    for other in [
        "https://g1.globo.com/rss/g1/",
        "https://accounts.spotify.com/api/token",
        "https://api.spotify.com/v1/me",
        "https://newsdata.io.evil.test/",
        "https://127.0.0.1/",
    ] {
        assert!(!client.allowed(other), "{other}");
    }
}

#[test]
fn options_news_rows_toggle_sources() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    // The news list is open under Options.
    let mut s = open(&mut cx);
    assert!(titles(&s).iter().any(|t| t.starts_with("g1 ")));
    let before = titles(&s);
    let mut o = Options::for_news(&cx);
    assert_eq!(o.id(), ScreenId::S10n);
    let names: Vec<_> = o
        .rows()
        .iter()
        .map(|r| Options::title_of(&cx, *r))
        .collect();
    assert_eq!(names, ["g1", "ge", "Agência Brasil", "NewsData"]);
    // NewsData has no key: greyed, with where to put one.
    let last = *o.rows().last().unwrap();
    assert_eq!(
        Options::sub_of(&cx, last).as_deref(),
        Some("Configure a chave em Contas e chaves")
    );
    // A on the first row turns g1 off, again turns it on.
    assert!(cx.prefs.news.off.is_empty());
    o.input(Button::A, &mut cx);
    assert_eq!(cx.prefs.news.off, ["g1"]);
    o.input(Button::A, &mut cx);
    assert!(cx.prefs.news.off.is_empty());
    o.input(Button::A, &mut cx);
    // The saved choice is on disk.
    let saved = std::fs::read_to_string(cx.at(archr_player::prefs::PREFS_PATH)).unwrap_or_default();
    assert!(saved.contains("g1"), "{saved}");
    // Back on the list: it asks again, and g1 is gone from it.
    let _ = o.input(Button::B, &mut cx);
    settle(&mut s, &mut cx);
    // (The other feeds are still in the disk cache: no new request, but
    // the list was made again.)
    assert_ne!(titles(&s), before, "the list was made again");
    assert!(s.articles().iter().all(|a| a.source != "g1"));
    assert!(!s.articles().is_empty());
    // NewsData without a key takes you to Contas e chaves.
    let mut o = Options::for_news(&cx);
    for _ in 0..3 {
        o.input(Button::Down, &mut cx);
    }
    assert!(matches!(
        o.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S10l)
    ));
    assert!(!cx.prefs.news.is_off(news::NEWSDATA_NAME));
}

#[test]
fn other_languages_list_dw_and_newsdata() {
    let mut cx = Cx::fixture(640, 480);
    cx.i18n = archr_ui::i18n::I18n::load(Path::new("/nonexistent"), Some("en"), None);
    let o = Options::for_news(&cx);
    let names: Vec<_> = o
        .rows()
        .iter()
        .map(|r| Options::title_of(&cx, *r))
        .collect();
    assert_eq!(names, ["DW", "NewsData"]);
    assert_eq!(o.id(), ScreenId::S10n);
    let _ = Section::News;
}

#[test]
fn a_failed_refetch_after_a_toggle_fires_once() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new(true);
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    assert!(!s.articles().is_empty());
    // The network goes away with no disk copy, then a source is turned off.
    web.up.store(false, Ordering::SeqCst);
    let http: Arc<dyn Http> = web.clone();
    cx.net = Arc::new(Net::new(http, dir.path().join("empty-cache"), 8 << 20));
    cx.prefs.news.set("g1", false);
    settle(&mut s, &mut cx);
    let asked = web.asked.lock().unwrap().len();
    assert!(asked > 0, "the change asked once");
    for _ in 0..50 {
        let _ = s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(2));
    }
    settle(&mut s, &mut cx);
    assert_eq!(web.asked.lock().unwrap().len(), asked, "no refetch loop");
    assert!(!s.articles().is_empty(), "the shown list stays");
    // Y still asks.
    press(&mut s, &mut cx, Button::Y);
    assert!(web.asked.lock().unwrap().len() > asked);
}
