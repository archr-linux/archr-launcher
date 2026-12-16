//! Placar (plan 5, Task 6; F020, F111, F112): the list (S14a) and a
//! match's tabs (S14b, S14c) driven with buttons against a fake ESPN and
//! a fake API-Football (the recorded answers of `tests/fixtures/scores`)
//! and a daemon link that records what it would send. Nothing here goes
//! online.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::keys::{Secret, Service};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::scores::{Detail, Filter, Match, MatchId, Provider, Status, FILTERS, LEAGUES};
use archr_player::screens::scores::{
    status_ink, status_label, venue_line, MatchScreen, ScoresScreen,
};
use archr_player::screens::REGISTERED;
use archr_scraper::keyed::{KeyedHttp, Req, Resp};
use archr_scraper::NetError;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const KEY: &str = "0123456789abcdef0123456789abcdef";
const ESPN: &str = "https://site.api.espn.com/apis/site/v2/sports/soccer";
const APIF: &str = "https://v3.football.api-sports.io";

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/scores")
            .join(name),
    )
    .unwrap()
}

type Route = (String, u16, Vec<(String, String)>, Vec<u8>);

/// The network: the first route whose prefix starts the URL answers; any
/// other URL fails. Every request is recorded with its thread and whether
/// it carried the API-Football key.
#[derive(Default)]
struct Web {
    routes: Mutex<Vec<Route>>,
    calls: Mutex<Vec<(String, bool)>>,
    threads: Mutex<Vec<ThreadId>>,
}

impl Web {
    fn new() -> Arc<Self> {
        Arc::new(Web::default())
    }
    fn put(&self, prefix: &str, body: Vec<u8>) {
        self.put_with(prefix, 200, &[], body);
    }
    fn put_with(&self, prefix: &str, status: u16, headers: &[(&str, &str)], body: Vec<u8>) {
        let headers = headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let mut r = self.routes.lock().unwrap();
        r.retain(|x| x.0 != prefix);
        r.push((prefix.into(), status, headers, body));
    }
    fn count(&self, host: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.0.starts_with(host))
            .count()
    }
    fn keyed(&self) -> usize {
        self.calls.lock().unwrap().iter().filter(|c| c.1).count()
    }
}

impl KeyedHttp for Web {
    fn send(&self, req: &Req, _cancel: &AtomicBool) -> Result<Resp, NetError> {
        self.threads
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        self.calls
            .lock()
            .unwrap()
            .push((req.url.to_owned(), !req.headers.is_empty()));
        let routes = self.routes.lock().unwrap();
        match routes.iter().find(|r| req.url.starts_with(&r.0)) {
            Some((_, status, headers, body)) => Ok(Resp {
                status: *status,
                headers: headers.clone(),
                body: body.clone(),
            }),
            None => Err(NetError::Failed),
        }
    }
}

/// ESPN as recorded: bra.1 and eng.1 have matches, the rest are empty; the
/// two summaries answer for any event.
fn espn_web() -> Arc<Web> {
    let web = Web::new();
    for l in LEAGUES.iter() {
        web.put(
            &format!("{ESPN}/{}/scoreboard", l.espn),
            br#"{"events":[]}"#.to_vec(),
        );
    }
    web.put(
        &format!("{ESPN}/bra.1/scoreboard"),
        fixture("espn/scoreboard-bra1.json"),
    );
    web.put(
        &format!("{ESPN}/eng.1/scoreboard"),
        fixture("espn/scoreboard-eng1.json"),
    );
    web.put(
        &format!("{ESPN}/bra.1/summary"),
        fixture("espn/summary-done.json"),
    );
    web.put(
        &format!("{ESPN}/eng.1/summary"),
        fixture("espn/summary-live.json"),
    );
    web
}

fn cx_in(dir: &Path, web: &Arc<Web>) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.daemon = DaemonLink::recording();
    cx.scores_http = web.clone();
    cx
}

fn with_key(cx: &mut Cx) {
    cx.keys
        .set(Service::ApiFootball, Some(Secret::new(KEY.into())));
}

fn settle(s: &mut dyn Screen, cx: &mut Cx) -> Nav {
    let until = Instant::now() + Duration::from_secs(10);
    let mut nav;
    loop {
        nav = s.poll(cx);
        if !s.loading() || Instant::now() >= until || !matches!(nav, Nav::Stay) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    if matches!(nav, Nav::Stay) {
        nav = s.poll(cx);
    }
    nav
}

fn open(cx: &mut Cx) -> ScoresScreen {
    let mut s = ScoresScreen::open(cx, ScreenId::S14a);
    settle(&mut s, cx);
    s
}

fn press(s: &mut dyn Screen, cx: &mut Cx, b: Button) -> Nav {
    let nav = s.input(b, cx);
    settle(s, cx);
    nav
}

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

#[test]
fn registered_and_ids() {
    for id in [ScreenId::S14a, ScreenId::S14b, ScreenId::S14c] {
        assert!(REGISTERED.contains(&id), "{id:?}");
    }
    assert_eq!(ScreenId::S14b.slug(), "s14b-partida");
    assert_eq!(ScreenId::S14c.slug(), "s14c-partida-escalacoes");
}

#[test]
fn works_without_any_key() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    let mut cx = cx_in(dir.path(), &web);
    let s = open(&mut cx);
    assert_eq!(s.id(), ScreenId::S14a);
    assert!(!s.failed());
    assert!(!s.matches().is_empty());
    assert!(s.matches().iter().all(|m| m.id.provider == Provider::Espn));
    assert_eq!(web.keyed(), 0, "no key header went out");
    assert_eq!(web.count(APIF), 0);
    assert_eq!(web.count(ESPN), 10);
    // Never on the thread that renders.
    let me = std::thread::current().id();
    assert!(web.threads.lock().unwrap().iter().all(|t| *t != me));
}

#[test]
fn offline_with_nothing_kept_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let web = Web::new();
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    assert!(s.failed());
    assert!(s.matches().is_empty());
    // The network comes back: Y asks again.
    for l in LEAGUES.iter() {
        web.put(
            &format!("{ESPN}/{}/scoreboard", l.espn),
            br#"{"events":[]}"#.to_vec(),
        );
    }
    web.put(
        &format!("{ESPN}/bra.1/scoreboard"),
        fixture("espn/scoreboard-bra1.json"),
    );
    press(&mut s, &mut cx, Button::Y);
    assert!(!s.failed());
    assert!(!s.matches().is_empty());
}

#[test]
fn filters_live_brazil_europe() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    assert_eq!(s.filter(), Filter::All);
    let all = s.visible().len();
    assert!(all > 0);
    let is_live = |m: &Match| matches!(m.status, Status::Live { .. } | Status::HalfTime);
    let mut seen = Vec::new();
    for want in [Filter::Live, Filter::Brazil, Filter::Europe, Filter::All] {
        press(&mut s, &mut cx, Button::X);
        assert_eq!(s.filter(), want);
        seen.push(s.visible().len());
        for m in s.visible() {
            match want {
                Filter::Live => assert!(is_live(m)),
                Filter::Brazil => assert!(m.id.league < 5),
                Filter::Europe => assert!(m.id.league >= 5),
                Filter::All => {}
            }
        }
    }
    assert_eq!(seen[3], all);
    assert!(seen[1] > 0 && seen[2] > 0, "both regions have matches");
    assert_eq!(seen[1] + seen[2], all, "Brazil and Europe split the day");
    assert_eq!(FILTERS.len(), 4);
    // Left goes back, Right goes on.
    press(&mut s, &mut cx, Button::Left);
    assert_eq!(s.filter(), Filter::Europe);
    press(&mut s, &mut cx, Button::Right);
    assert_eq!(s.filter(), Filter::All);
    // The filters never asked the network again.
    assert_eq!(web.count(ESPN), 10);
}

#[test]
fn l1r1_back_to_news() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    for b in [Button::L, Button::R] {
        assert!(matches!(
            press(&mut s, &mut cx, b),
            Nav::Replace(ScreenId::S13a)
        ));
    }
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn a_opens_match_tabs_cycle_with_x() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    let first = s.visible()[s.focus()].clone();
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S14b)));
    let mut m = MatchScreen::open(&mut cx, ScreenId::S14b);
    settle(&mut m, &mut cx);
    assert_eq!(m.id(), ScreenId::S14b);
    assert_eq!(m.tab(), 0);
    assert_eq!(m.match_id(), first.id);
    assert!(!m.failed());
    // X: Estatísticas, Eventos, Escalações, round again.
    press(&mut m, &mut cx, Button::X);
    assert_eq!((m.tab(), m.id()), (1, ScreenId::S14b));
    press(&mut m, &mut cx, Button::X);
    assert_eq!((m.tab(), m.id()), (2, ScreenId::S14c));
    press(&mut m, &mut cx, Button::X);
    assert_eq!((m.tab(), m.id()), (0, ScreenId::S14b));
    // Left and Right too.
    press(&mut m, &mut cx, Button::Left);
    assert_eq!(m.tab(), 2);
    press(&mut m, &mut cx, Button::Right);
    assert_eq!(m.tab(), 0);
    assert!(matches!(press(&mut m, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn match_opens_on_s14c_with_the_lineups_tab() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    press(&mut s, &mut cx, Button::A);
    let m = MatchScreen::open(&mut cx, ScreenId::S14c);
    assert_eq!((m.tab(), m.id()), (2, ScreenId::S14c));
}

#[test]
fn detail_is_fetched_off_the_render_thread() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    let mut cx = cx_in(dir.path(), &web);
    let mut s = open(&mut cx);
    press(&mut s, &mut cx, Button::A);
    let mut m = MatchScreen::open(&mut cx, ScreenId::S14b);
    assert!(m.loading(), "asked at once, answered later");
    settle(&mut m, &mut cx);
    assert!(m.detail().is_some());
    let me = std::thread::current().id();
    assert!(web.threads.lock().unwrap().iter().all(|t| *t != me));
}

/// Moves the list's focus to the first match `want` accepts and opens it.
fn open_match(cx: &mut Cx, want: fn(&Status) -> bool) -> MatchScreen {
    let mut s = open(cx);
    let at = s.visible().iter().position(|m| want(&m.status)).unwrap();
    for _ in 0..at {
        press(&mut s, cx, Button::Down);
    }
    press(&mut s, cx, Button::A);
    let mut m = MatchScreen::open(cx, ScreenId::S14b);
    settle(&mut m, cx);
    assert!(m.detail().is_some());
    m
}

fn age_details(cx: &Cx, age: Duration) {
    let dir = cx.at(archr_player::net::CACHE_PATH).join("scores");
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.file_name()
            .to_string_lossy()
            .starts_with("scores-detail-")
        {
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(e.path())
                .unwrap();
            f.set_modified(SystemTime::now() - age).unwrap();
        }
    }
}

#[test]
fn y_on_a_finished_match_keeps_the_day_old_copy() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    let mut cx = cx_in(dir.path(), &web);
    let mut m = open_match(&mut cx, |s| matches!(s, Status::Finished));
    let before = web.count(ESPN);
    // Older than a minute, younger than a day: finished data does not change.
    age_details(&cx, Duration::from_secs(90));
    press(&mut m, &mut cx, Button::Y);
    assert_eq!(web.count(ESPN), before, "no request for a finished match");
    assert!(m.detail().is_some());
    // A day later it is asked again.
    age_details(&cx, Duration::from_secs(25 * 3600));
    press(&mut m, &mut cx, Button::Y);
    assert_eq!(web.count(ESPN), before + 1);
}

#[test]
fn y_on_a_live_match_asks_again_after_its_minute() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    let mut v: serde_json::Value =
        serde_json::from_slice(&fixture("espn/scoreboard-bra1.json")).unwrap();
    for e in v["events"].as_array_mut().unwrap() {
        e["status"]["type"]["state"] = serde_json::json!("in");
        e["status"]["type"]["name"] = serde_json::json!("STATUS_SECOND_HALF");
        e["status"]["displayClock"] = serde_json::json!("10'");
    }
    web.put(
        &format!("{ESPN}/bra.1/scoreboard"),
        serde_json::to_vec(&v).unwrap(),
    );
    let mut cx = cx_in(dir.path(), &web);
    let mut m = open_match(&mut cx, |s| {
        matches!(s, Status::Live { .. } | Status::HalfTime)
    });
    let before = web.count(ESPN);
    press(&mut m, &mut cx, Button::Y);
    assert_eq!(web.count(ESPN), before, "within its minute: the copy");
    age_details(&cx, Duration::from_secs(90));
    press(&mut m, &mut cx, Button::Y);
    assert_eq!(web.count(ESPN), before + 1);
}

#[test]
fn live_status_red_and_minute() {
    let cx = Cx::fixture(640, 480);
    let live = Status::Live {
        minute: "67'".into(),
    };
    assert_eq!(status_label(&cx, &live), "67'");
    assert_eq!(status_ink(&cx, &live), cx.theme.danger);
    assert_eq!(status_label(&cx, &Status::Finished), "Fim");
    assert_ne!(status_ink(&cx, &Status::Finished), cx.theme.danger);
    assert_ne!(status_label(&cx, &Status::HalfTime), "");
    assert_eq!(status_ink(&cx, &Status::HalfTime), cx.theme.danger);
    assert_ne!(status_label(&cx, &Status::Postponed), "");
}

#[test]
fn kickoff_in_local_time() {
    let cx = Cx::fixture(640, 480);
    // 2026-12-08 20:00 UTC: the text is that moment on the console's clock.
    let unix = 1_796_688_000 + 20 * 3600;
    let at = UNIX_EPOCH + Duration::from_secs(unix);
    assert_eq!(
        status_label(&cx, &Status::Scheduled { kickoff: at }),
        archr_ui::status::local_clock(unix, false)
    );
    let other = at + Duration::from_secs(95 * 60);
    assert_ne!(
        status_label(&cx, &Status::Scheduled { kickoff: other }),
        status_label(&cx, &Status::Scheduled { kickoff: at })
    );
    let _ = SystemTime::now();
}

#[test]
fn attendance_shown_only_when_given() {
    let cx = Cx::fixture(640, 480);
    let mut d = Detail {
        venue: "Maracanã".into(),
        attendance: Some(62_418),
        ..Detail::default()
    };
    assert_eq!(venue_line(&cx, &d), "Maracanã · Público 62.418");
    d.attendance = None;
    assert_eq!(venue_line(&cx, &d), "Maracanã");
    d.venue = String::new();
    d.city = "Rio de Janeiro".into();
    assert_eq!(venue_line(&cx, &d), "Rio de Janeiro");
    d.city = String::new();
    assert_eq!(venue_line(&cx, &d), "");
    d.attendance = Some(950);
    assert_eq!(venue_line(&cx, &d), "Público 950");
}

#[test]
fn fell_back_toasts_and_keeps_list() {
    for (status, body, want) in [
        (200, fixture("apifootball/quota.json"), "Limite diário da API-Football atingido; usando a fonte padrão"),
        (401, Vec::new(), "A chave da API-Football foi recusada; usando a fonte padrão"),
        (
            200,
            br#"{"errors":{"plan":"Free plans do not have access to this season, try from 2021 to 2023."},"response":[]}"#.to_vec(),
            "A API-Football não cobre esta temporada no plano gratuito; usando a fonte padrão",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let web = espn_web();
        web.put_with(&format!("{APIF}/fixtures?date="), status, &[], body);
        let mut cx = cx_in(dir.path(), &web);
        with_key(&mut cx);
        let mut s = ScoresScreen::open(&mut cx, ScreenId::S14a);
        settle(&mut s, &mut cx);
        assert_eq!(toast(&cx).as_deref(), Some(want));
        assert!(!s.matches().is_empty(), "the list came from the default source");
        assert!(s.matches().iter().all(|m| m.id.provider == Provider::Espn));
        // Once: polling again says nothing new.
        cx.toast = None;
        let _ = s.poll(&mut cx);
        let _ = s.poll(&mut cx);
        assert_eq!(toast(&cx), None);
    }
}

#[test]
fn y_refreshes_even_below_quota_floor() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    web.put_with(
        &format!("{APIF}/fixtures?date="),
        200,
        &[("x-ratelimit-requests-remaining", "3")],
        fixture("apifootball/day.json"),
    );
    let mut cx = cx_in(dir.path(), &web);
    with_key(&mut cx);
    let mut s = open(&mut cx);
    assert_eq!(web.count(APIF), 1);
    assert_eq!(s.remaining(), Some(3));
    // Opened again: the copy on disk, no request (at the floor only Y asks).
    let mut again = open(&mut cx);
    assert_eq!(web.count(APIF), 1);
    assert!(!again.matches().is_empty());
    press(&mut again, &mut cx, Button::Y);
    assert_eq!(web.count(APIF), 2, "Y asks even with 3 requests left");
    let _ = &mut s;
}

#[test]
fn reload_day_goes_back_and_reloads_from_espn() {
    let dir = tempfile::tempdir().unwrap();
    let web = espn_web();
    web.put_with(
        &format!("{APIF}/fixtures?date="),
        200,
        &[("x-ratelimit-requests-remaining", "90")],
        fixture("apifootball/day.json"),
    );
    web.put_with(
        &format!("{APIF}/fixtures?id="),
        200,
        &[],
        fixture("apifootball/quota.json"),
    );
    let mut cx = cx_in(dir.path(), &web);
    with_key(&mut cx);
    let mut s = open(&mut cx);
    assert!(s
        .matches()
        .iter()
        .all(|m| m.id.provider == Provider::ApiFootball));
    press(&mut s, &mut cx, Button::A);
    let mut m = MatchScreen::open(&mut cx, ScreenId::S14b);
    // The day's quota runs out before the detail.
    web.put_with(&format!("{APIF}/fixtures?date="), 429, &[], Vec::new());
    let nav = settle(&mut m, &mut cx);
    assert!(matches!(nav, Nav::Pop), "back to the list");
    assert!(toast(&cx).is_some());
    // The list reloads the day, which falls back to ESPN.
    settle(&mut s, &mut cx);
    assert!(s.matches().iter().all(|m| m.id.provider == Provider::Espn));
    let _ = MatchId {
        provider: Provider::Espn,
        league: 0,
        id: 0,
    };
}
