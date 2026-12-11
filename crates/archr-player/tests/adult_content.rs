//! The +18 section's content (S12i, S12j; F018, F101, F104-F106): the two
//! providers' public endpoints read through the remote client with an
//! allow-list of hosts, only while the gate is open, nothing kept on disk
//! and nothing of it anywhere else. A fake `Http` stands for the network
//! and the fixtures hold only neutral words: nothing here goes online.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::iptv::adult::{
    self, allowed, AdultItem, PhOrder, PhQuery, Provider, XvPath, ALLOWED_HOSTS, MAX_SEARCH,
};
use archr_player::nav::{Button, Nav, Screen, ScreenId, Stack};
use archr_player::net::Net;
use archr_player::prefs::{Prefs, PREFS_PATH};
use archr_player::screens::adult::{self as gate, adult_visible};
use archr_player::screens::iptv::{IptvScreen, IptvTab, Tab, View};
use archr_player::screens::notices::NOTICE_VERSION;
use archr_player::screens::{self, stack_on};
use archr_player_proto::{Command, Kind};
use archr_scraper::{Http, NetError, Response};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/adult/");

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{FIX}{name}")).unwrap()
}

/// The providers' endpoints, from the fixtures; every URL asked is kept.
struct Fake {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Http for Fake {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.calls.lock().unwrap().push(url.to_owned());
        let name = if url.contains("/webmasters/categories") {
            "ph-categories.json"
        } else if url.contains("/webmasters/search") {
            "ph-search.json"
        } else if url.contains("pornhub.com/embed/") {
            "ph-embed.html"
        } else if url.contains("pornhub.com/view_video.php") {
            "ph-video.html"
        } else if url.contains("xvideos.com/tags") && !url.contains("/tags/") {
            "xv-tags.html"
        } else if url.contains("xvideos.com/video.") {
            "xv-video.html"
        } else if url.contains("hls-cdn77.xvideos-cdn.com/fixture/hls.m3u8") {
            "xv-master.m3u8"
        } else if url.contains("xvideos.com") {
            "xv-list.html"
        } else {
            return Err(NetError::Failed);
        };
        Ok(Response {
            status: 200,
            body: fixture(name),
        })
    }
}

fn fake() -> (Arc<Mutex<Vec<String>>>, Arc<Net>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let http: Arc<dyn Http> = Arc::new(Fake {
        calls: Arc::clone(&calls),
    });
    (calls, Arc::new(adult::adult_net(http)))
}

/// A fixture context in `dir`, the IPTV notice accepted, the providers
/// behind the fake network.
fn cx_in(dir: &Path) -> (Cx, Arc<Mutex<Vec<String>>>) {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.daemon = DaemonLink::recording();
    cx.prefs = Prefs::load(&cx.at(PREFS_PATH));
    cx.prefs.notice_iptv = NOTICE_VERSION;
    let (calls, net) = fake();
    cx.adult_net = net;
    (cx, calls)
}

fn open(cx: &mut Cx) {
    gate::unlock(cx, None);
    assert!(adult_visible(cx));
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx| screens::build(id, cx))
}

/// Polls the top screen until its work is done (at most 5 s).
fn settle(stack: &mut Stack, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let _ = stack.poll(cx, &mut |id, cx| screens::build(id, cx));
        if !stack.top().loading() || Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = stack.poll(cx, &mut |id, cx| screens::build(id, cx));
}

fn settle_screen(s: &mut IptvScreen, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(5);
    while s.loading() && Instant::now() < until {
        let _ = s.poll(cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = s.poll(cx);
}

fn cancel() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn nothing_runs_while_locked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut cx, calls) = cx_in(dir.path());
    let mut stack = stack_on(ScreenId::S12h, &mut cx);
    settle(&mut stack, &mut cx);
    for b in [Button::Y, Button::Down, Button::Right, Button::Left] {
        press(&mut stack, &mut cx, b);
        settle(&mut stack, &mut cx);
    }
    assert!(!adult_visible(&cx));
    assert!(
        calls.lock().unwrap().is_empty(),
        "nothing asked while locked"
    );
    // Without a pass there is no way to call the providers at all; with
    // the section open, the provider page (S12i) asks nothing either.
    open(&mut cx);
    let mut s = IptvScreen::new(&mut cx);
    s.set_tab(&mut cx, Tab::Source(IptvTab::Adult));
    settle_screen(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12i);
    assert!(calls.lock().unwrap().is_empty(), "S12i asks nothing");
    // A on PornHub: its most viewed (S12j), through the allow-list.
    s.input(Button::A, &mut cx);
    settle_screen(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12j);
    let asked = calls.lock().unwrap().clone();
    assert!(!asked.is_empty());
    assert!(asked.iter().all(|u| allowed(u)), "{asked:?}");
    assert_eq!(s.adult_items().len(), 4);
    // Locked from elsewhere: the tab ends at S12h, its list dropped, and
    // nothing more is asked.
    gate::lock(&mut cx);
    let before = calls.lock().unwrap().len();
    let _ = s.poll(&mut cx);
    s.input(Button::Y, &mut cx);
    settle_screen(&mut s, &mut cx);
    assert_eq!(s.view(), View::Locked);
    assert!(s.adult_items().is_empty());
    assert_eq!(calls.lock().unwrap().len(), before);
}

#[test]
fn allowed_rejects_http_ip_and_foreign_hosts() {
    assert_eq!(ALLOWED_HOSTS.len(), 5);
    for ok in [
        "https://www.pornhub.com/webmasters/search?page=1",
        "https://pornhub.com/",
        "https://ev-h.phncdn.com/x/master.m3u8?t=1",
        "https://www.xvideos.com/tags",
        "https://hls-cdn77.xvideos-cdn.com/x.m3u8",
        "https://cdn.xnxx-cdn.com/x.mp4",
    ] {
        assert!(allowed(ok), "{ok}");
    }
    for bad in [
        "http://www.pornhub.com/",
        "https://evil.example/",
        "https://pornhub.com.evil.example/",
        "https://evilpornhub.com/",
        "https://192.168.0.1/",
        "https://127.0.0.1/x",
        "https://[::1]/x",
        "https://10.0.0.1.pornhub.com.evil/",
        "https://www.pornhub.com:8080/",
        "https://user@www.pornhub.com/",
        "https://www.pornhub.com/a#b",
        "https://WWW.PORNHUB.COM/",
        "file:///etc/passwd",
        "rtmp://www.pornhub.com/x",
        "javascript:alert(1)",
        "",
    ] {
        assert!(!allowed(bad), "{bad}");
    }
    // The network the section uses refuses them before any request.
    let (calls, net) = fake();
    let c = cancel();
    assert!(net
        .get("https://evil.example/x", Duration::ZERO, 1024, true, &c)
        .is_err());
    assert!(net
        .get("http://www.pornhub.com/x", Duration::ZERO, 1024, true, &c)
        .is_err());
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn ph_parse_fixture() {
    let cats = adult::parse_ph_categories(&fixture("ph-categories.json"));
    let labels: Vec<&str> = cats.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(
        labels,
        ["Categoria A", "Categoria B", "Categoria C", "Etc"],
        "deduplicated, cleaned, in name order"
    );
    let slugs: Vec<&str> = cats.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(slugs, ["categoria-a", "categoria-b", "categoria-c", "etc"]);
    let items = adult::parse_ph_videos(&fixture("ph-search.json"));
    assert_eq!(items.len(), 4, "bad id and repeated id out");
    assert_eq!(items[0].title, "Vídeo 1");
    assert_eq!(items[0].provider, Provider::PornHub);
    assert_eq!(
        items[0].page,
        "https://www.pornhub.com/view_video.php?viewkey=ph0000000001"
    );
    assert_eq!(
        items[0].thumb.as_deref(),
        Some("https://pix-cdn77.phncdn.com/fixture/1.jpg")
    );
    assert_eq!(items[0].runtime, Some(12 * 60 + 40));
    assert_eq!(items[1].title, "Vídeo & 2", "entities and controls out");
    assert_eq!(items[1].thumb, None, "a foreign host");
    assert_eq!(items[1].runtime, Some(3723));
    assert_eq!(items[2].thumb, None, "plain http");
    assert_eq!(items[3].title, "ph0000000005", "no title: its id");
    assert_eq!(
        items[3].thumb.as_deref(),
        Some("https://ci.phncdn.com/fixture/5.jpg")
    );
    assert_eq!(items[3].runtime, None);
    assert!(items.iter().all(|i| allowed(&i.page)));
    // Not JSON, an error object, a list too long: nothing or the bound.
    assert!(adult::parse_ph_videos(b"<html>portal</html>").is_empty());
    assert!(adult::parse_ph_videos(br#"{"code":"2001","message":"No Videos found!"}"#).is_empty());
    let many: Vec<String> = (0..500)
        .map(|i| format!(r#"{{"video_id":"ph{i:010}","title":"Vídeo {i}"}}"#))
        .collect();
    let body = format!(r#"{{"videos":[{}]}}"#, many.join(","));
    assert_eq!(
        adult::parse_ph_videos(body.as_bytes()).len(),
        adult::MAX_ITEMS
    );
}

#[test]
fn xv_parse_fixture() {
    let html = String::from_utf8(fixture("xv-tags.html")).unwrap();
    let tags = adult::parse_xv_tags(&html);
    let labels: Vec<&str> = tags.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(labels, ["Tag A", "Tag B", "Tag C & D"]);
    let slugs: Vec<&str> = tags.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(slugs, ["tag-a", "tag-b", "tag-c"]);
    let html = String::from_utf8(fixture("xv-list.html")).unwrap();
    let items = adult::parse_xv_cards(&html);
    let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, ["Vídeo 1", "Vídeo \"2\"", "Vídeo 3", "Vídeo 6"]);
    assert!(items.iter().all(|i| i.provider == Provider::XVideos));
    assert_eq!(items[0].page, "https://www.xvideos.com/video.aaaa0001/v");
    assert_eq!(
        items[0].thumb.as_deref(),
        Some("https://thumb-cdn77.xvideos-cdn.com/fixture/1.jpg")
    );
    assert_eq!(items[0].runtime, Some(12 * 60));
    assert_eq!(items[1].thumb, None, "a foreign host");
    assert_eq!(items[1].runtime, Some(65 * 60));
    assert_eq!(items[2].page, "https://www.xvideos.com/video.aaaa0003/v");
    assert_eq!(items[2].runtime, Some(45));
    assert_eq!(items[3].runtime, Some(7 * 60));
    assert!(items.iter().all(|i| allowed(&i.page)));
    assert!(adult::parse_xv_cards("not html at all").is_empty());
}

#[test]
fn resolve_picks_quality_by_soc() {
    assert_eq!(adult::max_height_for("rockchip,rk3326\0"), 480);
    assert_eq!(adult::max_height_for("x\0rockchip,rk3562\0"), 720);
    let (calls, net) = fake();
    let mut cx = Cx::fixture(640, 480);
    open(&mut cx);
    let pass = gate::pass(&cx).unwrap();
    let c = cancel();
    let ph = AdultItem {
        provider: Provider::PornHub,
        title: "Vídeo 1".into(),
        page: "https://www.pornhub.com/view_video.php?viewkey=ph0000000001".into(),
        thumb: None,
        runtime: None,
    };
    // RK3326: the embed page's 480 is enough, the big page is not read.
    let (url, _, _) = adult::resolve(&net, &pass, &ph, 480, &c).unwrap();
    assert_eq!(
        url,
        "https://ee-h.phncdn.com/fixture/480P_2000K.mp4/master.m3u8?t=x"
    );
    assert!(calls
        .lock()
        .unwrap()
        .iter()
        .all(|u| !u.contains("view_video")));
    // RK3562: 720 from the video's page (the foreign and http ones out).
    let (url, _, _) = adult::resolve(&net, &pass, &ph, 720, &c).unwrap();
    assert_eq!(
        url,
        "https://ev-h.phncdn.com/fixture/720P_4000K.mp4/master.m3u8"
    );
    let xv = AdultItem {
        provider: Provider::XVideos,
        title: "Vídeo 1".into(),
        page: "https://www.xvideos.com/video.aaaa0001/v".into(),
        thumb: None,
        runtime: None,
    };
    let (url, _, _) = adult::resolve(&net, &pass, &xv, 480, &c).unwrap();
    assert_eq!(
        url,
        "https://hls-cdn77.xvideos-cdn.com/fixture/hls-480p-fixture.m3u8?e=1"
    );
    let (url, _, sizes) = adult::resolve(&net, &pass, &xv, 720, &c).unwrap();
    assert_eq!(
        url,
        "https://hls-cdn77.xvideos-cdn.com/fixture/hls-720p-fixture.m3u8?e=1"
    );
    // Qualidade (S09h): every size the master offers, tallest first, the
    // one chosen among them.
    let heights: Vec<u32> = sizes.iter().map(|v| v.height).collect();
    // (360p lives on a host outside the allow-list: left out.)
    assert_eq!(heights, [1080, 720, 480]);
    assert!(sizes
        .iter()
        .any(|v| v.path.as_deref() == Some(url.as_str())));
    assert!(sizes.iter().all(|v| v.path.as_deref().is_some_and(allowed)));
    // PornHub's: what the pages held, one per height.
    let (url, _, sizes) = adult::resolve(&net, &pass, &ph, 720, &c).unwrap();
    let heights: Vec<u32> = sizes.iter().map(|v| v.height).collect();
    assert_eq!(heights, [1080, 720, 480, 240]);
    assert!(sizes
        .iter()
        .any(|v| v.path.as_deref() == Some(url.as_str())));
    // The choice itself: the tallest within the bound, else the lowest.
    let s = vec![
        (1080, "a".to_string()),
        (240, "b".into()),
        (480, "c".into()),
    ];
    assert_eq!(adult::pick(&s, 720).as_deref(), Some("c"));
    assert_eq!(adult::pick(&s, 200).as_deref(), Some("b"));
    assert_eq!(adult::pick(&[], 720), None);
    // A page outside the allow-list is not even asked for.
    let n = calls.lock().unwrap().len();
    let bad = AdultItem {
        page: "https://evil.example/video".into(),
        ..xv.clone()
    };
    assert!(adult::resolve(&net, &pass, &bad, 720, &c).is_err());
    assert_eq!(calls.lock().unwrap().len(), n);
}

#[test]
fn headers_only_referer_and_user_agent() {
    for p in [Provider::PornHub, Provider::XVideos] {
        let h = adult::headers(p);
        let names: Vec<&str> = h.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["Referer", "User-Agent"], "{p:?}");
        assert!(allowed(&h[0].value), "{p:?}: the provider's own page");
        // What the daemon keeps of them: all of it.
        assert_eq!(archr_playerd::state::allowed_headers(h.clone()), h);
    }
    let (_, net) = fake();
    let mut cx = Cx::fixture(640, 480);
    open(&mut cx);
    let pass = gate::pass(&cx).unwrap();
    let xv = AdultItem {
        provider: Provider::XVideos,
        title: "Vídeo 1".into(),
        page: "https://www.xvideos.com/video.aaaa0001/v".into(),
        thumb: None,
        runtime: None,
    };
    let (_, h, _) = adult::resolve(&net, &pass, &xv, 480, &cancel()).unwrap();
    assert_eq!(h, adult::headers(Provider::XVideos));
    assert_eq!(h[0].value, "https://www.xvideos.com/");
}

#[test]
fn search_over_80_chars_cut() {
    assert_eq!(MAX_SEARCH, 80);
    let long = "á".repeat(100);
    let url = adult::ph_search_url(&PhQuery::Search(long.clone()));
    assert!(allowed(&url));
    let q = url
        .split("search=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap();
    assert_eq!(decode(q).chars().count(), 80, "{url}");
    let url = adult::xv_url(&XvPath::Search(long));
    assert!(allowed(&url));
    let q = url.split("k=").nth(1).unwrap().split('&').next().unwrap();
    assert_eq!(decode(q).chars().count(), 80, "{url}");
    // Words the URL must not break on are encoded.
    let url = adult::xv_url(&XvPath::Search("a&b c#d".into()));
    assert!(allowed(&url), "{url}");
    assert!(!url.contains("a&b") && !url.contains('#') && !url.contains(' '));
    // Orders and categories as KPlayer asked them.
    let url = adult::ph_search_url(&PhQuery::Top(PhOrder::Newest));
    assert!(
        url.contains("ordering=newest") && url.contains("page=1"),
        "{url}"
    );
    let url = adult::ph_search_url(&PhQuery::Category("categoria-a".into()));
    assert!(url.contains("category=categoria-a"), "{url}");
    let url = adult::xv_url(&XvPath::Tag("tag a/../B".into()));
    assert_eq!(url, "https://www.xvideos.com/tags/tagab");
}

fn decode(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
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
    String::from_utf8(out).unwrap()
}

#[test]
fn locking_drops_history() {
    let dir = tempfile::tempdir().unwrap();
    let (mut cx, calls) = cx_in(dir.path());
    open(&mut cx);
    let mut stack = stack_on(ScreenId::S12h, &mut cx);
    settle(&mut stack, &mut cx);
    assert_eq!(stack.top_id(), ScreenId::S12i);
    press(&mut stack, &mut cx, Button::A);
    settle(&mut stack, &mut cx);
    assert_eq!(stack.top_id(), ScreenId::S12j);
    assert!(!cx.adult.is_empty(), "the session keeps what it fetched");
    // A on the first video: resolved, played as an owned stream with the
    // provider's name, the live player opened.
    let mut s = IptvScreen::open(&mut cx, ScreenId::S12j);
    settle_screen(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12j);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    let until = Instant::now() + Duration::from_secs(5);
    let nav = loop {
        let nav = s.poll(&mut cx);
        if !matches!(nav, Nav::Stay) || Instant::now() >= until {
            break nav;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(matches!(nav, Nav::Push(ScreenId::S09f)), "the live player");
    drop(stack);
    let load = cx
        .daemon
        .sent()
        .iter()
        .find_map(|c| match c {
            Command::Load { kind, items, .. } => Some((*kind, items.clone())),
            _ => None,
        })
        .expect("a load");
    assert_eq!(load.0, Kind::Stream, "owned, no resume or history");
    assert_eq!(load.1.len(), 1);
    assert_eq!(load.1[0].title.as_deref(), Some("PornHub"));
    assert!(load.1[0].artist.is_none() && load.1[0].album.is_none());
    assert!(allowed(&load.1[0].path));
    assert_eq!(load.1[0].headers, adult::headers(Provider::PornHub));
    assert!(cx.iptv_live.is_empty(), "L1/R1 step through nothing");
    assert!(cx.iptv_favorites.is_empty());
    // An error from the daemon about it: logged without its address.
    let msg = format!("{}: loading failed", load.1[0].path);
    assert!(!archr_player::app::loggable(&cx, &msg).contains("phncdn"));
    assert_eq!(
        archr_player::app::loggable(&cx, "/storage/roms/a.mp4: gone"),
        "/storage/roms/a.mp4: gone"
    );
    // Locked (Options › IPTV › Seção +18): everything of the session goes,
    // the stream too.
    let asked = calls.lock().unwrap().len();
    gate::lock(&mut cx);
    assert!(cx.adult.is_empty(), "lists and the playing item dropped");
    assert!(
        cx.daemon.sent().iter().any(|c| matches!(c, Command::Stop)),
        "the adult stream stops"
    );
    assert!(!dir
        .path()
        .join("storage/.config/arch-player/cache")
        .exists());
    // The daemon's resume file never saw it.
    let resume = archr_playerd::resume::ResumeStore::load(
        &cx.at(archr_player::screens::library::RESUME_PATH),
    );
    assert!(resume.video_at(&load.1[0].path).is_none());
    assert_eq!(calls.lock().unwrap().len(), asked);
}
