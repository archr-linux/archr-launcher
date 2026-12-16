//! Scores data (plan 5, Task 5; F111, F112): ESPN by default, API-Football
//! as an option. ESPN fixtures were recorded with curl on 2026-12-16 and
//! trimmed (the attendance, the referee and the possession of
//! `summary-done.json`, and the clock of `summary-live.json`, were set by
//! hand); API-Football's are hand-written from its v3 documentation.
//! Nothing here goes online.
use archr_player::keys::{Keys, Secret, Service};
use archr_player::scores::{
    self, choose, parse_apifootball_day, parse_apifootball_detail, parse_espn_scoreboard,
    parse_espn_summary, ApiFootball, Espn, EventKind, Filter, MatchId, Provider, Region,
    ScoresError, ScoresSource, Status, DETAILS_KEPT, LEAGUES, MAX_MATCHES, PER_LEAGUE, STAT_KEYS,
};
use archr_scraper::keyed::{KeyedHttp, Req, Resp};
use archr_scraper::NetError;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

static NEVER: AtomicBool = AtomicBool::new(false);
const KEY: &str = "0123456789abcdef0123456789abcdef";
const ESPN: &str = "https://site.api.espn.com/apis/site/v2/sports/soccer";
const APIF: &str = "https://v3.football.api-sports.io";
const TZ: &str = "America/Sao_Paulo";

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/scores")
            .join(name),
    )
    .unwrap()
}

fn json_of(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap()
}

type Route = (String, u16, Vec<(String, String)>, Vec<u8>);
type Call = (String, Vec<(String, String)>);

/// The network: the first route whose prefix starts the URL answers; a URL
/// no route knows fails. Every request is recorded with its secret headers.
#[derive(Default)]
struct Web {
    routes: Mutex<Vec<Route>>,
    calls: Mutex<Vec<Call>>,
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
    fn down(&self) {
        self.routes.lock().unwrap().clear();
    }
    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
    fn urls(&self) -> Vec<String> {
        let mut u: Vec<String> = self.calls().into_iter().map(|c| c.0).collect();
        u.sort();
        u
    }
    fn count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl KeyedHttp for Web {
    fn send(&self, req: &Req, _cancel: &AtomicBool) -> Result<Resp, NetError> {
        let secrets = req
            .headers
            .iter()
            .map(|(n, v)| (n.to_string(), v.expose().to_owned()))
            .collect();
        self.calls
            .lock()
            .unwrap()
            .push((req.url.to_owned(), secrets));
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

/// ESPN as recorded: bra.1 finished, eng.1 scheduled, the rest empty.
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
    web
}

fn espn_of(web: &Arc<Web>) -> Espn {
    Espn::new(web.clone())
}

fn apif_of(web: &Arc<Web>) -> ApiFootball {
    ApiFootball::new(web.clone(), Secret::new(KEY.into()))
}

fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// Pretends the cache file starting with `prefix` was written `age` ago.
fn age_cache(dir: &Path, prefix: &str, age: Duration) {
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.file_name().to_string_lossy().starts_with(prefix) {
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(e.path())
                .unwrap();
            f.set_modified(SystemTime::now() - age).unwrap();
            n += 1;
        }
    }
    assert!(n > 0, "no cache file {prefix}");
}

fn bra_events(n: usize) -> Value {
    let mut v = json_of("espn/scoreboard-bra1.json");
    let first = v["events"][0].clone();
    v["events"] = Value::Array((0..n).map(|_| first.clone()).collect());
    v
}

fn with_state(state: &str, name: &str, clock: &str) -> Value {
    let mut v = json_of("espn/scoreboard-bra1.json");
    for e in v["events"].as_array_mut().unwrap() {
        e["status"]["type"]["state"] = json!(state);
        e["status"]["type"]["name"] = json!(name);
        e["status"]["displayClock"] = json!(clock);
    }
    v
}

fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

// ---- the table and the choice ----

#[test]
fn leagues_table_is_kplayers() {
    let want = [
        ("bra.1", 71, "Brasileirão Série A"),
        ("bra.2", 72, "Brasileirão Série B"),
        ("bra.copa_do_brasil", 73, "Copa do Brasil"),
        ("conmebol.libertadores", 13, "Libertadores"),
        ("conmebol.sudamericana", 11, "Sul-Americana"),
        ("eng.1", 39, "Premier League"),
        ("esp.1", 140, "La Liga"),
        ("ita.1", 135, "Serie A"),
        ("ger.1", 78, "Bundesliga"),
        ("uefa.champions", 2, "Champions League"),
    ];
    for (l, (code, id, name)) in LEAGUES.iter().zip(want) {
        assert_eq!((l.espn, l.apifootball, l.name), (code, id, name));
    }
    assert!(LEAGUES[..5]
        .iter()
        .all(|l| l.region == Region::SouthAmerica));
    assert!(LEAGUES[5..].iter().all(|l| l.region == Region::Europe));
}

#[test]
fn no_key_chooses_espn() {
    let src = choose(&Keys::default(), Web::new());
    assert_eq!(src.provider(), Provider::Espn);
}

#[test]
fn saved_key_chooses_api_football() {
    let mut keys = Keys::default();
    keys.set(Service::ApiFootball, Some(Secret::new(KEY.into())));
    assert_eq!(choose(&keys, Web::new()).provider(), Provider::ApiFootball);
}

// ---- ESPN ----

#[test]
fn espn_day_requests_ten_scoreboards() {
    let web = espn_web();
    let espn = espn_of(&web);
    let (_, remaining) = espn.day(TZ, &NEVER).unwrap();
    assert_eq!(remaining, None);
    let mut want: Vec<String> = LEAGUES
        .iter()
        .map(|l| format!("{ESPN}/{}/scoreboard", l.espn))
        .collect();
    want.sort();
    assert_eq!(web.urls(), want);
    assert!(
        web.calls().iter().all(|c| c.1.is_empty()),
        "no secret header"
    );
}

#[test]
fn espn_at_most_18_per_league_and_150() {
    let web = espn_web();
    for l in LEAGUES.iter() {
        web.put(
            &format!("{ESPN}/{}/scoreboard", l.espn),
            bytes(&bra_events(30)),
        );
    }
    let one = parse_espn_scoreboard(&bytes(&bra_events(30)), 0).unwrap();
    assert_eq!(one.len(), PER_LEAGUE);
    let (all, _) = espn_of(&web).day(TZ, &NEVER).unwrap();
    assert_eq!(all.len(), MAX_MATCHES);
}

#[test]
fn espn_order_live_finished_scheduled() {
    let web = espn_web();
    web.put(
        &format!("{ESPN}/{}/scoreboard", LEAGUES[2].espn),
        bytes(&with_state("in", "STATUS_SECOND_HALF", "67'")),
    );
    let (all, _) = espn_of(&web).day(TZ, &NEVER).unwrap();
    let group = |s: &Status| match s {
        Status::Live { .. } | Status::HalfTime => 0,
        Status::Finished => 1,
        _ => 2,
    };
    let groups: Vec<i32> = all.iter().map(|m| group(&m.status)).collect();
    let mut sorted = groups.clone();
    sorted.sort();
    assert_eq!(groups, sorted);
    assert!(groups.contains(&0) && groups.contains(&1) && groups.contains(&2));
    // Inside a group the leagues keep their order.
    let finished: Vec<usize> = all
        .iter()
        .filter(|m| m.status == Status::Finished)
        .map(|m| m.id.league)
        .collect();
    assert!(finished.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn espn_status_live_minute_halftime_postponed() {
    let live =
        parse_espn_scoreboard(&bytes(&with_state("in", "STATUS_SECOND_HALF", "67'")), 0).unwrap();
    assert_eq!(
        live[0].status,
        Status::Live {
            minute: "67'".into()
        }
    );
    assert!(live[0].goals.is_some());
    let extra = parse_espn_scoreboard(&bytes(&with_state("in", "STATUS_SECOND_HALF", "90'+3'")), 0)
        .unwrap();
    assert_eq!(
        extra[0].status,
        Status::Live {
            minute: "90'+3'".into()
        }
    );
    let ht = parse_espn_scoreboard(&bytes(&with_state("in", "STATUS_HALFTIME", "45'")), 0).unwrap();
    assert_eq!(ht[0].status, Status::HalfTime);
    let pp =
        parse_espn_scoreboard(&bytes(&with_state("post", "STATUS_POSTPONED", "0'")), 0).unwrap();
    assert_eq!(pp[0].status, Status::Postponed);
    assert_eq!(pp[0].goals, None);
    let done = parse_espn_scoreboard(&fixture("espn/scoreboard-bra1.json"), 0).unwrap();
    assert_eq!(done[0].status, Status::Finished);
    assert!(done[0].goals.is_some());
    assert_eq!(done[0].home.name, "Athletico-PR");
    assert!(done[0]
        .home
        .logo
        .as_deref()
        .unwrap()
        .starts_with("https://"));
    assert_eq!(done[0].id.provider, Provider::Espn);
    let pre = parse_espn_scoreboard(&fixture("espn/scoreboard-eng1.json"), 5).unwrap();
    assert!(matches!(pre[0].status, Status::Scheduled { .. }));
    assert_eq!(pre[0].goals, None);
    assert_eq!(pre[0].id.league, 5);
}

#[test]
fn espn_round_from_week_number() {
    let mut v = json_of("espn/scoreboard-bra1.json");
    v["events"][0]["week"] = json!({"number": 38});
    let m = parse_espn_scoreboard(&bytes(&v), 0).unwrap();
    assert_eq!(m[0].round, "38ª rodada");
    assert_eq!(m[1].round, "");
}

#[test]
fn espn_detail_stats_in_kplayer_order() {
    let mut v = json_of("espn/summary-done.json");
    let d = parse_espn_summary(&bytes(&v)).unwrap();
    let keys: Vec<&str> = d.stats.iter().map(|s| s.key).collect();
    assert_eq!(keys, STAT_KEYS);
    assert_eq!(
        (d.stats[0].home.as_str(), d.stats[0].away.as_str()),
        ("58%", "42%")
    );
    assert!((d.stats[0].share.0 - 0.583).abs() < 0.01);
    // A stat missing on both sides is left out.
    for t in v["boxscore"]["teams"].as_array_mut().unwrap() {
        t["statistics"]
            .as_array_mut()
            .unwrap()
            .retain(|s| s["name"] != "accuratePasses");
    }
    let d = parse_espn_summary(&bytes(&v)).unwrap();
    assert_eq!(d.stats.len(), STAT_KEYS.len() - 1);
    assert!(d.stats.iter().all(|s| s.key != "accuratePasses"));
}

#[test]
fn espn_detail_venue_attendance_referee() {
    let d = parse_espn_summary(&fixture("espn/summary-done.json")).unwrap();
    assert_eq!(d.venue, "Estadio do Maracana");
    assert_eq!(d.city, "Rio de Janeiro");
    assert_eq!(d.attendance, Some(62418));
    assert_eq!(d.referee, "Wilton Pereira Sampaio");
    // ESPN's 0 is "not given".
    let live = parse_espn_summary(&fixture("espn/summary-live.json")).unwrap();
    assert_eq!(live.attendance, None);
}

#[test]
fn espn_events_at_most_40_and_kinds() {
    let d = parse_espn_summary(&fixture("espn/summary-live.json")).unwrap();
    assert!(!d.events.is_empty());
    let kinds: Vec<EventKind> = d.events.iter().map(|e| e.kind).collect();
    for k in [
        EventKind::Goal,
        EventKind::OwnGoal,
        EventKind::Yellow,
        EventKind::Sub,
    ] {
        assert!(kinds.contains(&k), "{k:?}");
    }
    let goal = d.events.iter().find(|e| e.kind == EventKind::Goal).unwrap();
    assert_eq!(
        (
            goal.minute.as_str(),
            goal.player.as_str(),
            goal.assist.as_str()
        ),
        ("22'", "Kerwin Vargas", "Leozinho")
    );
    let sub = d.events.iter().find(|e| e.kind == EventKind::Sub).unwrap();
    assert_eq!(
        (sub.player.as_str(), sub.assist.as_str()),
        ("Jorge Rivaldo", "Leozinho")
    );
    // Kickoff, delays and the like are not events.
    assert!(
        d.events.len()
            < json_of("espn/summary-live.json")["keyEvents"]
                .as_array()
                .unwrap()
                .len()
    );
    let mut v = json_of("espn/summary-live.json");
    let all = v["keyEvents"].as_array().unwrap().clone();
    let mut many = Vec::new();
    for _ in 0..4 {
        many.extend(all.clone());
    }
    v["keyEvents"] = Value::Array(many);
    assert!(parse_espn_summary(&bytes(&v)).unwrap().events.len() <= scores::MAX_EVENTS);
}

#[test]
fn espn_lineups_eleven_and_formation() {
    let d = parse_espn_summary(&fixture("espn/summary-done.json")).unwrap();
    let l = d.lineups.unwrap();
    assert_eq!(l[0].start.len(), 11);
    assert_eq!(l[1].start.len(), 11);
    assert_eq!(
        (l[0].formation.as_str(), l[1].formation.as_str()),
        ("4-2-3-1", "5-4-1")
    );
    assert!(!l[0].subs.is_empty());
    assert_eq!(l[0].start[0].0, "1");
}

#[test]
fn espn_form_from_header() {
    let d = parse_espn_summary(&fixture("espn/summary-done.json")).unwrap();
    assert_eq!(d.form, ["DDDWW".to_owned(), "DWLLL".to_owned()]);
}

#[test]
fn espn_ids_validated_before_url() {
    let web = espn_web();
    let espn = espn_of(&web);
    assert_eq!(
        espn.summary("../x", "401841341", &NEVER).unwrap_err(),
        ScoresError::Format
    );
    assert_eq!(
        espn.summary("bra.1", "12ab", &NEVER).unwrap_err(),
        ScoresError::Format
    );
    assert_eq!(
        espn.summary("BRA.1", "401841341", &NEVER).unwrap_err(),
        ScoresError::Format
    );
    assert_eq!(
        espn.summary("bra.1", "123", &NEVER).unwrap_err(),
        ScoresError::Format
    );
    assert_eq!(web.count(), 0);
    web.put(
        &format!("{ESPN}/bra.1/summary?event=401841341"),
        fixture("espn/summary-done.json"),
    );
    espn.summary("bra.1", "401841341", &NEVER).unwrap();
    assert_eq!(
        web.urls(),
        vec![format!("{ESPN}/bra.1/summary?event=401841341")]
    );
}

#[test]
fn espn_html_answer_is_format_error() {
    let web = espn_web();
    web.put(
        &format!("{ESPN}/bra.1/summary"),
        b"<html><body>Login to the wifi</body></html>".to_vec(),
    );
    assert_eq!(
        espn_of(&web)
            .summary("bra.1", "401841341", &NEVER)
            .unwrap_err(),
        ScoresError::Format
    );
    assert_eq!(
        parse_espn_scoreboard(b"<html>", 0).unwrap_err(),
        ScoresError::Format
    );
    let all_html = Web::new();
    for l in LEAGUES.iter() {
        all_html.put(&format!("{ESPN}/{}/scoreboard", l.espn), b"<html>".to_vec());
    }
    assert_eq!(
        espn_of(&all_html).day(TZ, &NEVER).unwrap_err(),
        ScoresError::Format
    );
}

// ---- API-Football ----

#[test]
fn apifootball_day_keeps_only_the_ten_leagues() {
    let m = parse_apifootball_day(&fixture("apifootball/day.json")).unwrap();
    // Six fixtures, one of them Serie C.
    assert_eq!(m.len(), 5);
    assert!(m.iter().all(|m| m.id.provider == Provider::ApiFootball));
    assert_eq!(m[0].id.id, 1001);
    assert_eq!(m[0].status, Status::Finished);
    assert_eq!(m[0].goals, Some((2, 1)));
    assert_eq!(m[0].round, "38ª rodada");
    assert_eq!(
        (m[0].home.name.as_str(), m[0].away.name.as_str()),
        ("Flamengo", "Corinthians")
    );
    assert_eq!(
        m[1].status,
        Status::Live {
            minute: "67'".into()
        }
    );
    assert!(matches!(m[2].status, Status::Scheduled { .. }));
    assert_eq!((m[2].id.league, m[2].goals), (5, None));
    assert_eq!(m[3].status, Status::HalfTime);
    assert_eq!(m[3].id.league, 9);
    assert_eq!(m[4].status, Status::Postponed);
}

#[test]
fn apifootball_detail_and_form_from_prediction() {
    let d = parse_apifootball_detail(
        &fixture("apifootball/fixture-done.json"),
        Some(&fixture("apifootball/prediction.json")),
    )
    .unwrap();
    assert_eq!(d.form, ["LWWDW".to_owned(), "LLDWL".to_owned()]);
    assert_eq!(
        (d.venue.as_str(), d.city.as_str()),
        ("Maracanã", "Rio de Janeiro")
    );
    assert_eq!(d.attendance, None);
    assert_eq!(d.referee, "Wilton Pereira Sampaio");
    let keys: Vec<&str> = d.stats.iter().map(|s| s.key).collect();
    assert_eq!(keys, STAT_KEYS);
    assert_eq!(
        (d.stats[0].home.as_str(), d.stats[0].away.as_str()),
        ("58%", "42%")
    );
    let reds = d.stats.iter().find(|s| s.key == "redCards").unwrap();
    assert_eq!((reds.home.as_str(), reds.away.as_str()), ("1", "0"));
    let kinds: Vec<EventKind> = d.events.iter().map(|e| e.kind).collect();
    use EventKind::*;
    assert_eq!(
        kinds,
        [
            Goal,
            OwnGoal,
            Yellow,
            Red,
            Penalty,
            MissedPenalty,
            Sub,
            Var,
            Yellow
        ]
    );
    assert!(d.events[0].home && !d.events[1].home);
    assert_eq!(
        (d.events[0].player.as_str(), d.events[0].assist.as_str()),
        ("G. Arrascaeta", "Pedro")
    );
    assert_eq!(d.events[8].minute, "90'+3'");
    let sub = &d.events[6];
    assert_eq!(
        (sub.player.as_str(), sub.assist.as_str()),
        ("Cebolinha", "Bruno Henrique")
    );
    let l = d.lineups.unwrap();
    assert_eq!((l[0].start.len(), l[1].start.len()), (11, 11));
    assert_eq!(
        (l[0].formation.as_str(), l[0].coach.as_str()),
        ("4-2-3-1", "Filipe Luís")
    );
    // Without a prediction there is no form.
    let d = parse_apifootball_detail(&fixture("apifootball/fixture-live.json"), None).unwrap();
    assert_eq!(d.form, [String::new(), String::new()]);
}

#[test]
fn apifootball_source_asks_once_per_match_for_the_form() {
    let web = Web::new();
    web.put(
        &format!("{APIF}/fixtures?id=1001"),
        fixture("apifootball/fixture-done.json"),
    );
    web.put(
        &format!("{APIF}/predictions?fixture=1001"),
        fixture("apifootball/prediction.json"),
    );
    let api = apif_of(&web);
    let id = MatchId {
        provider: Provider::ApiFootball,
        league: 0,
        id: 1001,
    };
    let a = api.detail(&id, &NEVER).unwrap();
    let b = api.detail(&id, &NEVER).unwrap();
    assert_eq!(a.form, b.form);
    assert_eq!(a.form[0], "LWWDW");
    let predictions = web
        .urls()
        .iter()
        .filter(|u| u.contains("/predictions"))
        .count();
    assert_eq!(predictions, 1);
}

fn apif_day_web() -> Arc<Web> {
    let web = espn_web();
    web.put_with(
        &format!("{APIF}/fixtures?date="),
        200,
        &[("x-ratelimit-requests-remaining", "97")],
        fixture("apifootball/day.json"),
    );
    web
}

#[test]
fn apifootball_day_reads_remaining_and_asks_once() {
    let web = apif_day_web();
    let (m, left) = apif_of(&web).day(TZ, &NEVER).unwrap();
    assert_eq!(left, Some(97));
    assert_eq!(m.len(), 5);
    let urls = web.urls();
    assert_eq!(urls.len(), 1);
    assert!(urls[0].starts_with(&format!("{APIF}/fixtures?date=20")));
    assert!(urls[0].ends_with(&format!("&timezone={TZ}")));
    // Live matches come first.
    assert!(matches!(
        m[0].status,
        Status::Live { .. } | Status::HalfTime
    ));
    // A zone name that is not one is refused before any request.
    let web = Web::new();
    assert_eq!(
        apif_of(&web).day("../etc", &NEVER).unwrap_err(),
        ScoresError::Format
    );
    assert_eq!(web.count(), 0);
}

#[test]
fn apifootball_quota_falls_back_to_espn() {
    let web = espn_web();
    web.put(
        &format!("{APIF}/fixtures?date="),
        fixture("apifootball/quota.json"),
    );
    let cache = dir();
    let day = scores::day(
        &apif_of(&web),
        &espn_of(&web),
        cache.path(),
        TZ,
        false,
        &NEVER,
    )
    .unwrap();
    assert_eq!(day.provider, Provider::Espn);
    assert_eq!(day.fell_back, Some(ScoresError::Quota));
    assert!(!day.matches.is_empty());
    let urls = web.urls();
    assert_eq!(urls.iter().filter(|u| u.starts_with(APIF)).count(), 1);
    assert_eq!(
        urls.iter().filter(|u| u.starts_with(ESPN)).count(),
        10,
        "one ESPN round, no retry"
    );
}

#[test]
fn apifootball_bad_key_and_season_fall_back() {
    for (status, body, want) in [
        (200, br#"{"errors":{"token":"Error/Missing application key."},"response":[]}"#.to_vec(), ScoresError::BadKey),
        (401, Vec::new(), ScoresError::BadKey),
        (200, br#"{"errors":{"plan":"Free plans do not have access to this season, try from 2021 to 2023."},"response":[]}"#.to_vec(), ScoresError::Season),
        (429, Vec::new(), ScoresError::Quota),
    ] {
        let web = espn_web();
        web.put_with(&format!("{APIF}/fixtures?date="), status, &[], body);
        let cache = dir();
        let day = scores::day(&apif_of(&web), &espn_of(&web), cache.path(), TZ, false, &NEVER).unwrap();
        assert_eq!((day.provider, day.fell_back), (Provider::Espn, Some(want)));
    }
}

#[test]
fn apifootball_network_failure_does_not_fall_back() {
    let web = Web::new();
    let cache = dir();
    let e = scores::day(
        &apif_of(&web),
        &espn_of(&web),
        cache.path(),
        TZ,
        false,
        &NEVER,
    )
    .unwrap_err();
    assert_eq!(e, ScoresError::Network);
    assert_eq!(web.count(), 1);
}

// ---- the cache ----

#[test]
fn ttl_shorter_while_live() {
    let web = espn_web();
    for l in LEAGUES.iter() {
        web.put(
            &format!("{ESPN}/{}/scoreboard", l.espn),
            bytes(&with_state("in", "STATUS_SECOND_HALF", "10'")),
        );
    }
    let espn = espn_of(&web);
    let cache = dir();
    let ask = |refresh| scores::day(&espn, &espn, cache.path(), TZ, refresh, &NEVER).unwrap();
    assert!(!ask(false).stale);
    assert_eq!(web.count(), 10);
    ask(false);
    assert_eq!(web.count(), 10, "within 60 s: no request");
    age_cache(cache.path(), "scores-day-", Duration::from_secs(90));
    ask(false);
    assert_eq!(web.count(), 20, "90 s later: one round");

    // Nothing live: ten minutes.
    let web = espn_web();
    let espn = espn_of(&web);
    let cache = dir();
    let ask = |refresh| scores::day(&espn, &espn, cache.path(), TZ, refresh, &NEVER).unwrap();
    ask(false);
    age_cache(cache.path(), "scores-day-", Duration::from_secs(90));
    ask(false);
    assert_eq!(web.count(), 10);
    age_cache(cache.path(), "scores-day-", Duration::from_secs(11 * 60));
    ask(false);
    assert_eq!(web.count(), 20);
    ask(true);
    assert_eq!(web.count(), 30, "refresh skips the cache");
}

#[test]
fn stale_copy_on_network_error() {
    let web = espn_web();
    let espn = espn_of(&web);
    let cache = dir();
    let first = scores::day(&espn, &espn, cache.path(), TZ, false, &NEVER).unwrap();
    web.down();
    let again = scores::day(&espn, &espn, cache.path(), TZ, true, &NEVER).unwrap();
    assert!(again.stale);
    assert_eq!(again.matches, first.matches);
    let none = dir();
    assert_eq!(
        scores::day(&espn, &espn, none.path(), TZ, false, &NEVER).unwrap_err(),
        ScoresError::Network
    );
}

#[test]
fn quota_floor_blocks_auto_refresh() {
    let web = apif_day_web();
    web.put_with(
        &format!("{APIF}/fixtures?date="),
        200,
        &[("x-ratelimit-requests-remaining", "3")],
        fixture("apifootball/day.json"),
    );
    let api = apif_of(&web);
    let espn = espn_of(&web);
    let cache = dir();
    let first = scores::day(&api, &espn, cache.path(), TZ, false, &NEVER).unwrap();
    assert_eq!(first.remaining, Some(3));
    age_cache(cache.path(), "scores-day-", Duration::from_secs(3600));
    let auto = scores::day(&api, &espn, cache.path(), TZ, false, &NEVER).unwrap();
    assert_eq!(web.count(), 1, "the old copy, no request");
    assert!(auto.stale);
    assert_eq!(auto.remaining, Some(3));
    scores::day(&api, &espn, cache.path(), TZ, true, &NEVER).unwrap();
    assert_eq!(web.count(), 2, "Y still asks");
}

#[test]
fn key_never_in_url_or_cache_name() {
    let web = apif_day_web();
    web.put(
        &format!("{APIF}/fixtures?id=1001"),
        fixture("apifootball/fixture-done.json"),
    );
    web.put(
        &format!("{APIF}/predictions?fixture=1001"),
        fixture("apifootball/prediction.json"),
    );
    web.put(
        &format!("{ESPN}/bra.1/summary?event="),
        fixture("espn/summary-done.json"),
    );
    let api = apif_of(&web);
    let espn = espn_of(&web);
    let cache = dir();
    scores::day(&api, &espn, cache.path(), TZ, false, &NEVER).unwrap();
    let id = MatchId {
        provider: Provider::ApiFootball,
        league: 0,
        id: 1001,
    };
    scores::detail(&api, &espn, cache.path(), &id, false, &NEVER).unwrap();
    let eid = MatchId {
        provider: Provider::Espn,
        league: 0,
        id: 401841341,
    };
    scores::detail(&api, &espn, cache.path(), &eid, false, &NEVER).unwrap();
    assert_eq!(web.count(), 4);
    for (url, headers) in web.calls() {
        assert!(!url.contains(KEY));
        if url.starts_with(APIF) {
            assert_eq!(
                headers,
                vec![("x-apisports-key".to_owned(), KEY.to_owned())]
            );
        } else {
            assert!(headers.is_empty(), "ESPN gets no key");
        }
    }
    let mut files = 0;
    for e in std::fs::read_dir(cache.path()).unwrap().flatten() {
        files += 1;
        assert!(!e.file_name().to_string_lossy().contains(KEY));
        let body = std::fs::read(e.path()).unwrap();
        assert!(!String::from_utf8_lossy(&body).contains(KEY));
    }
    assert_eq!(files, 3);
}

#[test]
fn detail_cache_and_provider_rules() {
    let web = espn_web();
    web.put(
        &format!("{ESPN}/bra.1/summary?event="),
        fixture("espn/summary-done.json"),
    );
    let espn = espn_of(&web);
    let cache = dir();
    let id = MatchId {
        provider: Provider::Espn,
        league: 0,
        id: 401841341,
    };
    scores::detail(&espn, &espn, cache.path(), &id, false, &NEVER).unwrap();
    scores::detail(&espn, &espn, cache.path(), &id, false, &NEVER).unwrap();
    assert_eq!(web.count(), 1, "a done match is kept a day");
    scores::detail(&espn, &espn, cache.path(), &id, true, &NEVER).unwrap();
    assert_eq!(web.count(), 1, "a live one is kept 60 s");
    age_cache(cache.path(), "scores-detail-", Duration::from_secs(90));
    scores::detail(&espn, &espn, cache.path(), &id, true, &NEVER).unwrap();
    assert_eq!(web.count(), 2);
    // The network fails: the older copy.
    web.down();
    age_cache(cache.path(), "scores-detail-", Duration::from_secs(90));
    assert!(scores::detail(&espn, &espn, cache.path(), &id, true, &NEVER).is_ok());
    // An API-Football id with ESPN chosen is not opened.
    let other = MatchId {
        provider: Provider::ApiFootball,
        league: 0,
        id: 1001,
    };
    let before = web.count();
    assert_eq!(
        scores::detail(&espn, &espn, cache.path(), &other, false, &NEVER).unwrap_err(),
        ScoresError::Format
    );
    assert_eq!(web.count(), before);
    // Only DETAILS_KEPT stay on disk.
    let web = espn_web();
    web.put(
        &format!("{ESPN}/bra.1/summary?event="),
        fixture("espn/summary-done.json"),
    );
    let espn = espn_of(&web);
    let cache = dir();
    for n in 0..DETAILS_KEPT + 4 {
        let id = MatchId {
            provider: Provider::Espn,
            league: 0,
            id: 401841000 + n as u64,
        };
        scores::detail(&espn, &espn, cache.path(), &id, false, &NEVER).unwrap();
    }
    let kept = std::fs::read_dir(cache.path())
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("scores-detail-")
        })
        .count();
    assert_eq!(kept, DETAILS_KEPT);
}

#[test]
fn chips_filter_by_status_and_region() {
    let m = parse_apifootball_day(&fixture("apifootball/day.json")).unwrap();
    let count = |f: Filter| m.iter().filter(|m| f.keeps(m)).count();
    assert_eq!(count(Filter::All), 5);
    assert_eq!(count(Filter::Live), 2);
    assert_eq!(count(Filter::Brazil), 3);
    assert_eq!(count(Filter::Europe), 2);
}

// ---- fix round 1 ----

/// Sets `flag` once the first request has been answered.
struct CancelsAfterFirst {
    inner: Arc<Web>,
    flag: Arc<AtomicBool>,
}

impl KeyedHttp for CancelsAfterFirst {
    fn send(&self, req: &Req, cancel: &AtomicBool) -> Result<Resp, NetError> {
        let r = self.inner.send(req, cancel);
        self.flag.store(true, std::sync::atomic::Ordering::Relaxed);
        r
    }
}

#[test]
fn cancelled_day_is_an_error_and_never_cached() {
    let web = espn_web();
    let flag = Arc::new(AtomicBool::new(false));
    let espn = Espn::new(Arc::new(CancelsAfterFirst {
        inner: web.clone(),
        flag: flag.clone(),
    }));
    let cache = dir();
    let cancel = &*flag;
    let r = scores::day(&espn, &espn, cache.path(), TZ, false, cancel);
    assert!(r.is_err(), "a partial day must not be Ok");
    let files = std::fs::read_dir(cache.path())
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(files, 0, "nothing cached");
}

#[test]
fn apifootball_detail_failure_says_reload_the_day() {
    for body in [
        br#"{"errors":{"requests":"limit"},"response":[]}"#.to_vec(),
        br#"{"errors":{"token":"bad"},"response":[]}"#.to_vec(),
        br#"{"errors":{"plan":"season"},"response":[]}"#.to_vec(),
    ] {
        let web = espn_web();
        web.put(&format!("{APIF}/fixtures?id=1001"), body);
        let api = apif_of(&web);
        let espn = espn_of(&web);
        let cache = dir();
        let id = MatchId {
            provider: Provider::ApiFootball,
            league: 0,
            id: 1001,
        };
        let e = scores::detail(&api, &espn, cache.path(), &id, false, &NEVER).unwrap_err();
        assert_eq!(e, ScoresError::ReloadDay);
        assert!(
            web.urls().iter().all(|u| u.starts_with(APIF)),
            "ESPN is not asked"
        );
    }
}

#[test]
fn quota_floor_is_inclusive() {
    for (left, blocked) in [("5", true), ("6", false)] {
        let web = Web::new();
        web.put_with(
            &format!("{APIF}/fixtures?date="),
            200,
            &[("x-ratelimit-requests-remaining", left)],
            fixture("apifootball/day.json"),
        );
        let api = apif_of(&web);
        let espn = espn_of(&web);
        let cache = dir();
        scores::day(&api, &espn, cache.path(), TZ, false, &NEVER).unwrap();
        age_cache(cache.path(), "scores-day-", Duration::from_secs(3600));
        scores::day(&api, &espn, cache.path(), TZ, false, &NEVER).unwrap();
        assert_eq!(web.count(), if blocked { 1 } else { 2 }, "left {left}");
    }
}
