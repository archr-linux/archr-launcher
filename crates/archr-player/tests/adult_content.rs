//! The +18 section's content (S12i, S12j; F018, F101, F104-F106): the four
//! providers' public endpoints read through the remote client with an
//! allow-list of hosts, only while the gate is open, nothing kept on disk
//! and nothing of it anywhere else. A fake `Http` stands for the network
//! and the fixtures hold only neutral words: nothing here goes online.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::iptv::adult::{
    self, allowed, AdultItem, PhOrder, PhQuery, Provider, Query, SxPath, XhPath, XvPath,
    ALLOWED_HOSTS, MAX_SEARCH,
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
        } else if url.ends_with("xhamster.com/categories") {
            "xh-categories.html"
        } else if url.contains("xhamster.com/videos/") && url.contains("xh0002") {
            "xh-video-h264.html"
        } else if url.contains("xhamster.com/videos/") && url.contains("xh0001") {
            "xh-video.html"
        } else if url.contains("xhcdn.com") && url.contains("_TPL_.h264.mp4.m3u8") {
            "xh-master.m3u8"
        } else if url.contains("xhamster.com") {
            "xh-list.html"
        } else if url.contains("sxyprn.com/post/") {
            "sx-post.html"
        } else if url.contains("sxyprn.com/zzzempty.html") {
            "sx-empty.html"
        } else if url.contains("sxyprn.com") {
            "sx-list.html"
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
    // Locked from elsewhere: the source goes back to Canais (Options ›
    // IPTV › Fonte is never left on the locked section, the tab follows
    // it), its list dropped, and nothing more is asked.
    gate::lock(&mut cx);
    let before = calls.lock().unwrap().len();
    let _ = s.poll(&mut cx);
    s.input(Button::Y, &mut cx);
    settle_screen(&mut s, &mut cx);
    assert_eq!(cx.iptv_tab, IptvTab::Channels);
    assert!(
        !matches!(s.view(), View::AdultOpen | View::Locked),
        "{:?}",
        s.view()
    );
    assert!(s.adult_items().is_empty());
    assert_eq!(calls.lock().unwrap().len(), before);
}

#[test]
fn allowed_rejects_http_ip_and_foreign_hosts() {
    assert_eq!(ALLOWED_HOSTS.len(), 9);
    for ok in [
        "https://www.pornhub.com/webmasters/search?page=1",
        "https://pornhub.com/",
        "https://ev-h.phncdn.com/x/master.m3u8?t=1",
        "https://www.xvideos.com/tags",
        "https://hls-cdn77.xvideos-cdn.com/x.m3u8",
        "https://cdn.xnxx-cdn.com/x.mp4",
        "https://xhamster.com/best",
        "https://video-nss-b.xhcdn.com/t==,1/media=hls4/a/_TPL_.h264.mp4.m3u8",
        "https://ic-vt-nss.xhcdn.com/a/b/s(w:526,h:298),webp/1.jpg",
        "https://sxyprn.com/cdn8/Ni1z./c11/a/b/1/c/d.vid",
        "https://c11.trafficdeposit.com/vidi/a/b/1/c/d.vid",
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
        "https://xhamster.com.evil.example/",
        "https://evilxhamster.com/",
        "https://xhcdn.com.evil.example/x",
        "https://sxyprn.com:8443/",
        "https://sxyprn.com@evil.example/",
        "https://trafficdeposit.com.evil.example/x",
        "https://xhamster.desi/",
        "http://sxyprn.com/new.html",
        "https://xhamster.com/a#b",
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
    for p in Provider::ALL {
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

// ---------- xHamster and SxyPrn (owner's request, 2026-12-16) ----------

fn text(name: &str) -> String {
    String::from_utf8(fixture(name)).unwrap()
}

#[test]
fn four_providers_in_order() {
    assert_eq!(Provider::ALL.len(), 4);
    let names: Vec<&str> = Provider::ALL.iter().map(|p| p.name()).collect();
    assert_eq!(names, ["PornHub", "XVideos", "xHamster", "SxyPrn"]);
    let marks: Vec<&str> = Provider::ALL.iter().map(|p| p.mark()).collect();
    assert_eq!(marks, ["PH", "XV", "XH", "SX"]);
    assert_eq!(Provider::XHamster.referer(), "https://xhamster.com/");
    assert_eq!(Provider::SxyPrn.referer(), "https://sxyprn.com/");
    for p in Provider::ALL {
        assert!(allowed(p.referer()), "{p:?}");
    }
}

#[test]
fn xh_parse_fixture() {
    let items = adult::parse_xh_videos(&text("xh-list.html"));
    let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Vídeo 1", "Vídeo 2", "Vídeo & 4"],
        "plain http, a repeated page, a photo gallery and a non-video out"
    );
    assert!(items.iter().all(|i| i.provider == Provider::XHamster));
    assert_eq!(items[0].page, "https://xhamster.com/videos/video-1-xh0001");
    assert!(items[0]
        .thumb
        .as_deref()
        .is_some_and(|t| t.starts_with("https://ic-vt-nss.xhcdn.com/") && allowed(t)));
    assert_eq!(items[0].runtime, Some(1346));
    assert_eq!(items[1].thumb, None, "a foreign host");
    assert_eq!(items[1].runtime, Some(125));
    assert_eq!(items[2].runtime, Some(3725));
    assert!(items.iter().all(|i| allowed(&i.page)));
    assert!(adult::parse_xh_videos("not html at all").is_empty());
    assert!(adult::parse_xh_videos("<script>window.initials={\"a\":1};</script>").is_empty());
    // The bound.
    let many: Vec<String> = (0..500)
        .map(|i| {
            format!(
                r#"{{"id":{i},"title":"V {i}","videoType":"video","pageURL":"https://xhamster.com/videos/v-{i}-xh{i:04}"}}"#
            )
        })
        .collect();
    let html = format!(
        r#"<script>window.initials={{"layoutPage":{{"videoListProps":{{"videoThumbProps":[{}]}}}}}};</script>"#,
        many.join(",")
    );
    assert_eq!(adult::parse_xh_videos(&html).len(), adult::MAX_ITEMS);
    let cats = adult::parse_xh_categories(&text("xh-categories.html"));
    let slugs: Vec<&str> = cats.iter().map(|(s, _)| s.as_str()).collect();
    let labels: Vec<&str> = cats.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(slugs, ["alfa", "categoria-a", "categoria-b"]);
    assert_eq!(labels, ["Alfa", "Categoria A", "Categoria B"]);
    assert!(adult::parse_xh_categories("nothing").is_empty());
}

#[test]
fn xh_master_from_the_preload() {
    let want = "https://video-nss-b.xhcdn.com/fixtoken==,1797462000/media=hls4/multi=256x144:144p:,426x240:240p:,854x480:480p:,1280x720:720p:,1920x1080:1080p.7700b:/000/000/001/_TPL_.h264.mp4.m3u8";
    // Older videos name their AV1 files; the console takes H.264.
    assert_eq!(
        adult::xh_master(&text("xh-video.html")).as_deref(),
        Some(want)
    );
    assert_eq!(
        adult::xh_master(&text("xh-video-h264.html")).as_deref(),
        Some(want)
    );
    assert_eq!(adult::xh_master("<html>nothing</html>"), None);
    assert_eq!(
        adult::xh_master(
            r#"<link rel="preload" href="https://evil.example/a/_TPL_.av1.mp4.m3u8" as="fetch"/>"#
        ),
        None,
        "a foreign host"
    );
}

#[test]
fn sx_parse_fixture() {
    let items = adult::parse_sx_cards(&text("sx-list.html"));
    let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Vídeo 1 (2026)", "Vídeo & 2", "Vídeo 3"],
        "badges, links and hashtags out; one card per post"
    );
    assert!(items.iter().all(|i| i.provider == Provider::SxyPrn));
    assert_eq!(items[0].page, "https://sxyprn.com/post/6b000000000a1.html");
    assert_eq!(
        items[0].thumb.as_deref(),
        Some("https://b3.trafficdeposit.com/pivi/0/1/vid/fixture/1/a/small.jpg")
    );
    assert_eq!(items[0].runtime, None, "the app's layout has no length");
    assert_eq!(items[1].thumb, None, "a foreign host");
    // The desktop layout too: its length, and the title from the link
    // that carries one.
    assert_eq!(items[2].runtime, Some(21 * 60 + 4));
    assert!(items[2]
        .thumb
        .as_deref()
        .is_some_and(|t| t.starts_with("https://b1.trafficdeposit.com/")));
    assert!(items.iter().all(|i| allowed(&i.page)));
    assert!(adult::parse_sx_cards("not html at all").is_empty());
    assert!(
        adult::parse_sx_cards(&text("sx-empty.html")).is_empty(),
        "a search with 0 videos: the site pads the page with others"
    );
    let tags = adult::parse_sx_tags(&text("sx-list.html"));
    let slugs: Vec<&str> = tags.iter().map(|(s, _)| s.as_str()).collect();
    let labels: Vec<&str> = tags.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(slugs, ["tag1", "tag2", "tag4"], "bad slug and repeat out");
    assert_eq!(labels, ["Tag1", "Tag2", "Tag4"]);
    assert!(adult::parse_sx_tags("nothing").is_empty());
}

#[test]
fn sx_stream_path_as_the_site_builds_it() {
    let html = text("sx-post.html");
    // /cdn/c11/<a>/<b>/<ts>/<c>/<d>.vid: "8" after cdn, a URL-safe base64 of
    // "<digits of c>-sxyprn.com-<digits of d>" (here 6 and 9), and the
    // stamp less both sums.
    assert_eq!(
        adult::sx_stream(&html, "6b000000000a1").as_deref(),
        Some("https://sxyprn.com/cdn8/Ni1zeHlwcm4uY29tLTk./c11/tmfixture/LD4f5h_yA89iUsYDoxBPYQ/1797451397/pa12b3/i4yb5.vid")
    );
    // Another post: the one named, else none.
    assert_eq!(adult::sx_stream(&html, "6b000000000zz"), None);
    assert_eq!(adult::sx_stream("<html></html>", "6b000000000a1"), None);
    // A path that is not what the site builds is never turned into a URL.
    for bad in [
        r#"{"p":"/cdn/c11/a/b/notanumber/c1/d2.vid"}"#,
        r#"{"p":"/cdn/c11/a/b/5/c1"}"#,
        r#"{"p":"/cdn/c11/a/b/5/c1/d2.vid?x=1"}"#,
        r#"{"p":"/cdn/c11/a/../5/c1/d2.vid"}"#,
        r#"{"p":"//evil.example/cdn/c11/a/b/5/c1/d2.vid"}"#,
        r#"{"p":"/cdn/c11/a/b/5/c9999999999/d2.vid"}"#,
    ] {
        let html = format!("<span data-vnfo='{bad}'></span>");
        assert_eq!(adult::sx_stream(&html, "p"), None, "{bad}");
    }
}

#[test]
fn urls_of_the_new_providers() {
    assert_eq!(adult::xh_url(&XhPath::Home), "https://xhamster.com/");
    assert_eq!(adult::xh_url(&XhPath::Best), "https://xhamster.com/best");
    assert_eq!(adult::xh_url(&XhPath::New), "https://xhamster.com/newest");
    assert_eq!(
        adult::xh_url(&XhPath::Category("Categoria-A".into())),
        "https://xhamster.com/categories/categoria-a"
    );
    assert_eq!(
        adult::xh_url(&XhPath::Category("cat a/../B".into())),
        "https://xhamster.com/categories/cataB".to_lowercase()
    );
    assert_eq!(
        adult::xh_url(&XhPath::Search("big x".into())),
        "https://xhamster.com/search/big%20x"
    );
    let url = adult::xh_url(&XhPath::Search("a&b c#d/é".into()));
    assert!(
        allowed(&url) && !url.contains('#') && !url.contains(' '),
        "{url}"
    );
    assert_eq!(url.matches('/').count(), 4, "one path segment: {url}");
    let long = "á".repeat(100);
    let url = adult::xh_url(&XhPath::Search(long));
    let q = url.rsplit('/').next().unwrap();
    assert_eq!(decode(q).chars().count(), 80, "{url}");

    assert_eq!(
        adult::sx_url(&SxPath::Viewed),
        "https://sxyprn.com/popular/top-viewed.html"
    );
    assert_eq!(adult::sx_url(&SxPath::New), "https://sxyprn.com/new.html");
    assert_eq!(
        adult::sx_url(&SxPath::Best),
        "https://sxyprn.com/popular/top-pop.html"
    );
    assert_eq!(
        adult::sx_url(&SxPath::Tag("Tag a/../B".into())),
        "https://sxyprn.com/tagab.html"
    );
    // The site reads only ASCII words joined by "-".
    assert_eq!(
        adult::sx_url(&SxPath::Search("Big  Tits & x".into())),
        "https://sxyprn.com/big-tits-x.html"
    );
    assert_eq!(
        adult::sx_url(&SxPath::Search("é ü".into())),
        "https://sxyprn.com/new.html",
        "nothing the site reads: not a search of another word"
    );
    let url = adult::sx_url(&SxPath::Search("a ".repeat(100)));
    assert!(allowed(&url) && url.len() < 120, "{url}");
}

#[test]
fn resolve_xhamster_and_sxyprn_within_the_cap() {
    let (calls, net) = fake();
    let mut cx = Cx::fixture(640, 480);
    open(&mut cx);
    let pass = gate::pass(&cx).unwrap();
    let c = cancel();
    let base = "https://video-nss-b.xhcdn.com/fixtoken==,1797462000/media=hls4/multi=256x144:144p:,426x240:240p:,854x480:480p:,1280x720:720p:,1920x1080:1080p.7700b:/000/000/001/";
    for page in [
        "https://xhamster.com/videos/video-1-xh0001",
        "https://xhamster.com/videos/video-2-xh0002",
    ] {
        let xh = AdultItem {
            provider: Provider::XHamster,
            title: "Vídeo 1".into(),
            page: page.into(),
            thumb: None,
            runtime: None,
        };
        // RK3326: 480 lines.
        let (url, h, sizes) = adult::resolve(&net, &pass, &xh, 480, &c).unwrap();
        assert_eq!(url, format!("{base}480p.h264.mp4.m3u8"));
        assert_eq!(h, adult::headers(Provider::XHamster));
        let heights: Vec<u32> = sizes.iter().map(|v| v.height).collect();
        assert_eq!(heights, [720, 480, 240, 144], "every size the master named");
        assert!(sizes
            .iter()
            .any(|v| v.path.as_deref() == Some(url.as_str())));
        assert!(sizes.iter().all(|v| v.path.as_deref().is_some_and(allowed)));
        // RK3562: 720.
        let (url, _, _) = adult::resolve(&net, &pass, &xh, 720, &c).unwrap();
        assert_eq!(url, format!("{base}720p.h264.mp4.m3u8"));
        // Under every size: the lowest.
        let (url, _, _) = adult::resolve(&net, &pass, &xh, 100, &c).unwrap();
        assert_eq!(url, format!("{base}144p.h264.mp4.m3u8"));
    }
    // A page that names no stream is an error, not a guess.
    let none = AdultItem {
        provider: Provider::XHamster,
        title: "Vídeo".into(),
        page: "https://xhamster.com/videos/video-9-xh0009".into(),
        thumb: None,
        runtime: None,
    };
    assert!(adult::resolve(&net, &pass, &none, 480, &c).is_err());

    let sx = AdultItem {
        provider: Provider::SxyPrn,
        title: "Vídeo 1".into(),
        page: "https://sxyprn.com/post/6b000000000a1.html".into(),
        thumb: None,
        runtime: None,
    };
    for cap in [480, 720] {
        let (url, h, sizes) = adult::resolve(&net, &pass, &sx, cap, &c).unwrap();
        assert!(url.starts_with("https://sxyprn.com/cdn8/Ni1zeHlwcm4uY29tLTk./c11/"));
        assert!(allowed(&url));
        assert_eq!(h, adult::headers(Provider::SxyPrn));
        assert_eq!(h[0].value, "https://sxyprn.com/");
        assert!(sizes.is_empty(), "one file, no sizes to choose");
    }
    // A post that holds no file of its own (links to other sites only).
    let ext = AdultItem {
        page: "https://sxyprn.com/post/6b000000000zz.html".into(),
        ..sx.clone()
    };
    assert!(adult::resolve(&net, &pass, &ext, 480, &c).is_err());
    assert!(calls.lock().unwrap().iter().all(|u| allowed(u)));
}

#[test]
fn lists_and_categories_of_the_new_providers() {
    let (calls, net) = fake();
    let mut cx = Cx::fixture(640, 480);
    open(&mut cx);
    let pass = gate::pass(&cx).unwrap();
    let c = cancel();
    let xh = adult::list(&net, &pass, &Query::Xh(XhPath::Best), &c).unwrap();
    assert_eq!(xh.len(), 3);
    let sx = adult::list(&net, &pass, &Query::Sx(SxPath::New), &c).unwrap();
    assert_eq!(sx.len(), 3);
    let none = adult::list(
        &net,
        &pass,
        &Query::Sx(SxPath::Search("zzzempty".into())),
        &c,
    );
    assert_eq!(none.unwrap().len(), 0);
    let cats = adult::categories(&net, &pass, Provider::XHamster, &c).unwrap();
    assert_eq!(cats.len(), 3);
    let tags = adult::categories(&net, &pass, Provider::SxyPrn, &c).unwrap();
    assert_eq!(tags.len(), 3);
    let asked = calls.lock().unwrap().clone();
    assert!(asked.contains(&"https://xhamster.com/best".to_owned()));
    assert!(asked.contains(&"https://xhamster.com/categories".to_owned()));
    assert!(asked.contains(&"https://sxyprn.com/new.html".to_owned()));
    assert!(
        asked.contains(&"https://sxyprn.com/".to_owned()),
        "its tags"
    );
    assert!(asked.iter().all(|u| allowed(u)), "{asked:?}");
}

/// S12i's row `i`, A, and the list that opens.
fn open_provider(cx: &mut Cx, i: usize) -> IptvScreen {
    let mut s = IptvScreen::new(cx);
    s.set_tab(cx, Tab::Source(IptvTab::Adult));
    settle_screen(&mut s, cx);
    assert_eq!(s.id(), ScreenId::S12i);
    for _ in 0..i {
        s.input(Button::Down, cx);
    }
    s.input(Button::A, cx);
    settle_screen(&mut s, cx);
    assert_eq!(s.id(), ScreenId::S12j);
    s
}

#[test]
fn each_provider_opens_lists_categories_and_plays_as_a_private_stream() {
    let dir = tempfile::tempdir().unwrap();
    let (mut cx, calls) = cx_in(dir.path());
    open(&mut cx);
    for (i, p) in Provider::ALL.iter().enumerate() {
        let mut s = open_provider(&mut cx, i);
        assert!(!s.adult_items().is_empty(), "{p:?}");
        assert!(s.adult_items().iter().all(|v| v.provider == *p), "{p:?}");
        // Left to the column, down to the 4th row (Categorias/Tags), right:
        // the rows; A on the first opens its videos; B goes back.
        if matches!(p, Provider::XHamster | Provider::SxyPrn) {
            s.input(Button::Left, &mut cx);
            for _ in 0..3 {
                s.input(Button::Down, &mut cx);
                settle_screen(&mut s, &mut cx);
            }
            s.input(Button::Right, &mut cx);
            s.input(Button::A, &mut cx);
            settle_screen(&mut s, &mut cx);
            assert_eq!(s.adult_items().len(), 3, "{p:?}: a category's videos");
            assert!(s.adult_items().iter().all(|v| v.provider == *p));
            let asked = calls.lock().unwrap().clone();
            let want = match p {
                Provider::XHamster => "https://xhamster.com/categories/alfa",
                _ => "https://sxyprn.com/tag1.html",
            };
            assert!(asked.iter().any(|u| u == want), "{want} in {asked:?}");
            // Back to the first section: its videos play.
            s.input(Button::B, &mut cx);
            s.input(Button::Left, &mut cx);
            s.input(Button::Up, &mut cx);
            s.input(Button::Up, &mut cx);
            s.input(Button::Up, &mut cx);
            settle_screen(&mut s, &mut cx);
            s.input(Button::Right, &mut cx);
        }
        let sent_before = cx.daemon.sent().len();
        s.input(Button::A, &mut cx);
        let until = Instant::now() + Duration::from_secs(5);
        let nav = loop {
            let nav = s.poll(&mut cx);
            if !matches!(nav, Nav::Stay) || Instant::now() >= until {
                break nav;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(matches!(nav, Nav::Push(ScreenId::S09f)), "{p:?}");
        let load = cx.daemon.sent()[sent_before..]
            .iter()
            .find_map(|c| match c {
                Command::Load { kind, items, .. } => Some((*kind, items.clone())),
                _ => None,
            })
            .expect("a load");
        assert_eq!(load.0, Kind::Stream, "{p:?}: owned, no resume or history");
        assert_eq!(load.1.len(), 1);
        let item = &load.1[0];
        assert_eq!(item.title.as_deref(), Some(p.name()), "the provider's name");
        assert!(item.artist.is_none() && item.album.is_none());
        assert!(allowed(&item.path), "{p:?}: {}", item.path);
        assert_eq!(item.headers, adult::headers(*p));
        assert!(cx.iptv_live.is_empty() && cx.iptv_favorites.is_empty());
        // The daemon's resume file never sees it, nor does the log.
        let resume = archr_playerd::resume::ResumeStore::load(
            &cx.at(archr_player::screens::library::RESUME_PATH),
        );
        assert!(resume.video_at(&item.path).is_none());
        let msg = format!("{}: loading failed", item.path);
        let logged = archr_player::app::loggable(&cx, &msg);
        assert_eq!(logged, "a private item could not be played", "{p:?}");
        // Another host of the provider, and the redirect's target.
        for host in [
            "https://c11.trafficdeposit.com/vidi/x.vid",
            "https://video-nss-b.xhcdn.com/x.m3u8",
        ] {
            assert_eq!(
                archr_player::app::loggable(&cx, &format!("{host}: failed")),
                "a private item could not be played"
            );
        }
        gate::lock(&mut cx);
        assert!(cx.adult.is_empty());
        open(&mut cx);
    }
}

/// Every file under `dir` with one of `exts`.
fn files(dir: &Path, exts: &[&str], out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, exts, out);
        } else if p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| exts.contains(&x))
        {
            out.push(p);
        }
    }
}

#[test]
fn nothing_of_the_providers_outside_the_section() {
    // The providers' names and hosts live in two files; no other screen,
    // data file, locale or catalogue names them (so no Início, search,
    // favourites, Retomar mídia or mini-player can show one).
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut all = Vec::new();
    for dir in ["crates", "locales", "data"] {
        let d = root.join(dir);
        if d.exists() {
            files(&d, &["rs", "toml", "m3u", "json"], &mut all);
        }
    }
    let words = [
        "pornhub",
        "xvideos",
        "xnxx",
        "xhamster",
        "xhcdn",
        "sxyprn",
        "sexyporn",
        "phncdn",
        "trafficdeposit",
    ];
    let own = [
        "iptv/adult.rs",
        "screens/adult.rs",
        "tests/adult_content.rs",
    ];
    let mut seen = 0;
    for f in all {
        let path = f.to_string_lossy().replace('\\', "/");
        if path.contains("/target/") || path.contains("/tests/fixtures/") {
            continue;
        }
        seen += 1;
        if own.iter().any(|o| path.ends_with(o)) {
            continue;
        }
        // The IPTV screen opens the first provider by its enum name.
        let body = std::fs::read_to_string(&f)
            .unwrap_or_default()
            .to_lowercase()
            .replace("provider::pornhub", "");
        for w in words {
            assert!(!body.contains(w), "{w} in {path}");
        }
    }
    assert!(seen > 100, "the scan saw the tree: {seen}");
}
