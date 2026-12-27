//! Providers' Xtream Codes panels (`get.php?username=…&password=…`): the
//! link recognised, the API's addresses, its answers read within their
//! bounds, a panel in the user's lists (live channels, movie and series
//! categories read when opened, episodes) and S12f's edit, rename and
//! delete of `playlists.txt`. A fake panel (tests/fixtures/iptv/xtream,
//! made-up host and account) stands for the network: nothing here goes
//! online.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::iptv::user::{
    add_url, edit_url, remove_url, user_lists, ListState, PLAYLISTS, USER_DIR,
};
use archr_player::iptv::vod::{Chip, VodKind, MAX_EPISODES};
use archr_player::iptv::xtream::{
    parse_categories, parse_episodes, parse_info, parse_live, parse_titles, Account, Fail,
    MAX_CATEGORY_TITLES,
};
use archr_player::iptv::{Source, LIST_LIMIT};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::net::Net;
use archr_player::screens::iptv::{IptvScreen, IptvTab, View};
use archr_player::screens::notices::NOTICE_VERSION;
use archr_player_proto::{Command, Kind};
use archr_scraper::{Http, NetError, Response};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LINK: &str =
    "http://tv.example.com:8080/get.php?username=ana&password=p4ss&type=m3u_plus&output=ts";
const API: &str = "http://tv.example.com:8080/player_api.php?username=ana&password=p4ss";

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/iptv/xtream")
            .join(name),
    )
    .unwrap()
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

fn account() -> Account {
    Account::from_url(LINK).unwrap()
}

/// The fake panel: the API's answers by address; anything else fails.
/// Every address asked is kept.
struct Panel {
    bodies: Mutex<HashMap<String, Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

impl Panel {
    fn new() -> Arc<Self> {
        let mut bodies = HashMap::new();
        for (action, file) in [
            ("", "info.json"),
            ("&action=get_live_categories", "live_categories.json"),
            ("&action=get_live_streams", "live_streams.json"),
            ("&action=get_vod_categories", "vod_categories.json"),
            ("&action=get_series_categories", "series_categories.json"),
            (
                "&action=get_vod_streams&category_id=10",
                "vod_streams_10.json",
            ),
            ("&action=get_series&category_id=20", "series_20.json"),
            ("&action=get_series_info&series_id=7", "series_info_7.json"),
        ] {
            bodies.insert(format!("{API}{action}"), fixture(file));
        }
        Arc::new(Panel {
            bodies: Mutex::new(bodies),
            asked: Mutex::new(Vec::new()),
        })
    }
    fn set(&self, url: &str, body: &[u8]) {
        self.bodies
            .lock()
            .unwrap()
            .insert(url.to_owned(), body.to_vec());
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Http for Panel {
    fn get(&self, url: &str, limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push(url.to_owned());
        match self.bodies.lock().unwrap().get(url) {
            Some(body) if body.len() as u64 <= limit => Ok(Response {
                status: 200,
                body: body.clone(),
            }),
            _ => Err(NetError::Failed),
        }
    }
}

fn net_with(panel: &Arc<Panel>, cache: &Path) -> Net {
    let http: Arc<dyn Http> = panel.clone();
    Net::new(http, cache.to_path_buf(), 1 << 22)
}

fn user_dir() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("iptv");
    std::fs::create_dir_all(&dir).unwrap();
    (tmp, dir)
}

#[test]
fn xtream_links_are_recognised_and_others_not() {
    for url in [
        LINK,
        "http://tv.example.com:8080/get.php?username=ana&password=p4ss",
        "https://tv.example.com/player_api.php?password=p4ss&username=ana",
        "http://TV.example.com/GET.PHP?USERNAME=ana&PASSWORD=p4ss&type=m3u",
        "http://tv.example.com/painel/get.php?username=ana&password=p4ss",
        "http://192.168.1.9:25461/get.php?username=ana&password=p4ss",
    ] {
        assert!(Account::from_url(url).is_some(), "{url}");
    }
    for url in [
        "http://tv.example.com/get.php?username=ana",
        "http://tv.example.com/get.php?username=&password=p4ss",
        "http://tv.example.com/lista.m3u?username=ana&password=p4ss",
        "http://tv.example.com/get.php",
        "http://user:pw@tv.example.com/get.php?username=ana&password=p4ss",
        "rtmp://tv.example.com/get.php?username=ana&password=p4ss",
        "ftp://tv.example.com/get.php?username=ana&password=p4ss",
        "http://tv.example.com/get.phpx?username=ana&password=p4ss",
    ] {
        assert!(Account::from_url(url).is_none(), "{url}");
    }
    // The account never shows in debug output (logs).
    assert_eq!(format!("{:?}", account()), "Account(..)");
}

#[test]
fn api_and_stream_addresses_are_built_from_the_link() {
    let a = account();
    assert_eq!(a.host(), "tv.example.com");
    assert_eq!(a.api(None, &[]), API);
    assert_eq!(
        a.api(Some("get_vod_streams"), &[("category_id", "10")]),
        format!("{API}&action=get_vod_streams&category_id=10")
    );
    assert_eq!(
        a.live_url("101", "ts"),
        "http://tv.example.com:8080/live/ana/p4ss/101.ts"
    );
    assert_eq!(
        a.movie_url("2001", "mkv"),
        "http://tv.example.com:8080/movie/ana/p4ss/2001.mkv"
    );
    assert_eq!(
        a.episode_url("7101", "mp4"),
        "http://tv.example.com:8080/series/ana/p4ss/7101.mp4"
    );
    // A path before get.php stays; escapes are decoded and written back.
    let b = Account::from_url(
        "https://tv.example.com/painel/get.php?username=ana+maria&password=s3cr%26t%2F",
    )
    .unwrap();
    assert_eq!(
        b.api(None, &[]),
        "https://tv.example.com/painel/player_api.php?username=ana%20maria&password=s3cr%26t%2F"
    );
    assert_eq!(
        b.live_url("5", "m3u8"),
        "https://tv.example.com/painel/live/ana%20maria/s3cr%26t%2F/5.m3u8"
    );
}

#[test]
fn account_answer_says_valid_refused_or_not_a_panel() {
    assert_eq!(parse_info(&fixture("info.json")), Ok("ts"));
    assert_eq!(
        parse_info(&fixture("info_refused.json")),
        Err(Fail::Refused)
    );
    assert_eq!(parse_info(b"<html>portal</html>"), Err(Fail::Failed));
    assert_eq!(parse_info(b"{\"other\":1}"), Err(Fail::Failed));
    // An account that may not use ts gets HLS.
    assert_eq!(
        parse_info(br#"{"user_info":{"auth":"1","allowed_output_formats":["m3u8"]}}"#),
        Ok("m3u8")
    );
}

#[test]
fn live_channels_take_their_category_and_adult_marks() {
    let groups = vec![
        ("1".to_owned(), "NOTÍCIAS".to_owned()),
        ("2".to_owned(), "ESPORTES".to_owned()),
        ("9".to_owned(), "ADULTOS | 24H".to_owned()),
    ];
    let chs = parse_live(
        &fixture("live_streams.json"),
        &account(),
        "ts",
        &groups,
        "Meu painel",
        100,
    );
    let rows: Vec<(&str, &str, bool)> = chs
        .iter()
        .map(|c| (c.name.as_str(), c.group.as_str(), c.adult))
        .collect();
    // The id with a path in it and the null entry are dropped; a channel
    // of an unknown category takes the list's name.
    assert_eq!(
        rows,
        [
            ("Jornal Um", "NOTÍCIAS", false),
            ("Esporte Dois", "ESPORTES", false),
            ("Canal Solto", "Meu painel", false),
            ("Noite Adulta", "ADULTOS | 24H", true),
            ("Marcado", "ESPORTES", true),
        ]
    );
    assert_eq!(
        chs[0].url,
        "http://tv.example.com:8080/live/ana/p4ss/101.ts"
    );
    assert_eq!(
        chs[0].logo.as_deref(),
        Some("https://img.example.com/um.png")
    );
    assert_eq!(chs[0].tvg_id.as_deref(), Some("JornalUm.br"));
    assert_eq!(chs[1].logo, None);
    assert_eq!(chs[1].tvg_id, None);
    assert_eq!(chs[0].source, Source::User("Meu painel".into()));
    // At most the room left.
    let two = parse_live(
        &fixture("live_streams.json"),
        &account(),
        "ts",
        &groups,
        "x",
        2,
    );
    assert_eq!(two.len(), 2);
}

#[test]
fn categories_drop_adult_ones_and_find_their_chip() {
    let movies = parse_categories(&fixture("vod_categories.json"));
    let rows: Vec<(&str, &str, Option<&str>)> = movies
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str(), c.chip))
        .collect();
    assert_eq!(
        rows,
        [
            ("10", "LANÇAMENTOS", None),
            ("11", "ANIMES | FILMES", Some("anime"))
        ]
    );
    // An object of categories (some panels) reads the same.
    let series = parse_categories(&fixture("series_categories.json"));
    assert_eq!(series.len(), 2);
    assert_eq!(series[1].chip, Some("dorama"));
    assert!(parse_categories(b"not json").is_empty());
}

#[test]
fn titles_and_episodes_of_a_category() {
    let a = account();
    let movies = parse_titles(
        &fixture("vod_streams_10.json"),
        &a,
        VodKind::Movies,
        "x:0:10",
        None,
        "Meu painel",
    );
    let shown: Vec<(&str, Option<u16>, &str)> = movies
        .iter()
        .map(|t| (t.title.as_str(), t.year, t.url.as_deref().unwrap_or("")))
        .collect();
    // The adult-worded one is out; a strange extension falls back to mp4.
    assert_eq!(
        shown,
        [
            (
                "Filme Novo",
                Some(2026),
                "http://tv.example.com:8080/movie/ana/p4ss/2001.mkv"
            ),
            (
                "Outro Filme",
                None,
                "http://tv.example.com:8080/movie/ana/p4ss/2002.mp4"
            ),
        ]
    );
    assert_eq!(movies[0].genres, ["x:0:10"]);
    assert_eq!(movies[0].collection, "Meu painel");
    assert_eq!(movies[0].poster, "https://img.example.com/f1.jpg");
    let series = parse_titles(
        &fixture("series_20.json"),
        &a,
        VodKind::Series,
        "x:0:20",
        Some("dorama"),
        "Meu painel",
    );
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].url, None);
    assert_eq!(
        series[0].series_info.as_deref(),
        Some(format!("{API}&action=get_series_info&series_id=7").as_str())
    );
    assert_eq!(series[0].categories, ["dorama"]);
    // Seasons in order, the series' name taken off the episode's.
    let eps = parse_episodes(&fixture("series_info_7.json"), &a);
    let rows: Vec<(u16, &str, Option<u32>, &str)> = eps
        .iter()
        .map(|e| (e.n, e.title.as_str(), e.runtime, e.url.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (
                1,
                "S01E01 - Começo",
                Some(2400),
                "http://tv.example.com:8080/series/ana/p4ss/7101.mkv"
            ),
            (
                2,
                "S01E02 - Meio",
                None,
                "http://tv.example.com:8080/series/ana/p4ss/7102.mp4"
            ),
            (
                3,
                "S02E01 - Volta",
                Some(1800),
                "http://tv.example.com:8080/series/ana/p4ss/7201.mp4"
            ),
        ]
    );
    // Seasons as an array of arrays read the same.
    let arr = br#"{"info":{"name":"X"},"episodes":[[{"id":"1","title":"X - a"}],[{"id":"2","title":"b"}]]}"#;
    let eps = parse_episodes(arr, &a);
    assert_eq!(eps.len(), 2);
    assert_eq!(eps[0].title, "a");
}

#[test]
fn big_answers_keep_their_bounds() {
    let a = account();
    // A category of 5 000 movies keeps MAX_CATEGORY_TITLES.
    let mut big = String::from("[");
    for i in 0..5_000 {
        if i > 0 {
            big.push(',');
        }
        big.push_str(&format!(
            r#"{{"name":"Filme {i}","stream_id":{i},"container_extension":"mp4","plot":"{}"}}"#,
            "p".repeat(64)
        ));
    }
    big.push(']');
    let titles = parse_titles(big.as_bytes(), &a, VodKind::Movies, "x:0:1", None, "l");
    assert_eq!(titles.len(), MAX_CATEGORY_TITLES);
    // A series of 1 000 episodes keeps MAX_EPISODES.
    let mut eps = String::from(r#"{"episodes":{"1":["#);
    for i in 0..1_000 {
        if i > 0 {
            eps.push(',');
        }
        eps.push_str(&format!(r#"{{"id":"{i}","title":"e{i}"}}"#));
    }
    eps.push_str("]}}");
    assert_eq!(parse_episodes(eps.as_bytes(), &a).len(), MAX_EPISODES);
    // Broken answers give nothing, not a panic.
    for bad in [&b"["[..], b"{", b"[1,2,3]", b"\"x\"", b""] {
        assert!(parse_titles(bad, &a, VodKind::Series, "k", None, "l").is_empty());
        assert!(parse_episodes(bad, &a).is_empty());
    }
}

#[test]
fn a_panel_in_playlists_txt_reads_its_api_not_its_m3u() {
    let (_tmp, dir) = user_dir();
    std::fs::write(dir.join(PLAYLISTS), format!("Meu painel\t{LINK}\n")).unwrap();
    let panel = Panel::new();
    let cache = tempfile::tempdir().unwrap();
    let net = net_with(&panel, cache.path());
    let lists = user_lists(&dir, &net, false, &no());
    assert_eq!(lists.len(), 1);
    let (l, chs) = &lists[0];
    assert_eq!(l.label, "Meu painel");
    assert_eq!(l.origin, "tv.example.com");
    assert_eq!(l.state, ListState::Ok);
    assert_eq!(l.url.as_deref(), Some(LINK));
    // Adult channels are kept (the +18 tab) but not counted.
    assert_eq!(chs.len(), 5);
    assert_eq!(l.count, 3);
    let p = l.panel.as_ref().expect("a panel");
    assert_eq!(p.movies.len(), 2);
    assert_eq!(p.series.len(), 2);
    // The m3u (get.php) is never asked; only the five API answers.
    let asked = panel.asked();
    assert!(asked.iter().all(|u| !u.contains("get.php")), "{asked:?}");
    assert_eq!(asked.len(), 5, "{asked:?}");
    // Read again within the TTL: from the cache, nothing asked.
    let again = user_lists(&dir, &net, false, &no());
    assert_eq!(again[0].1.len(), 5);
    assert_eq!(panel.asked().len(), 5);
}

#[test]
fn a_refused_account_or_a_dead_panel_says_so() {
    let (_tmp, dir) = user_dir();
    std::fs::write(dir.join(PLAYLISTS), format!("{LINK}\n")).unwrap();
    let panel = Panel::new();
    panel.set(API, &fixture("info_refused.json"));
    let cache = tempfile::tempdir().unwrap();
    let net = net_with(&panel, cache.path());
    let lists = user_lists(&dir, &net, false, &no());
    assert_eq!(lists[0].0.state, ListState::Refused);
    assert_eq!(lists[0].0.count, 0);
    // Refused: its m3u is not tried either.
    assert!(panel.asked().iter().all(|u| !u.contains("get.php")));
    // No API and no m3u: Failed, the row says it did not open.
    let (_tmp2, dir2) = user_dir();
    std::fs::write(
        dir2.join(PLAYLISTS),
        "Fora\thttp://down.example.com/get.php?username=a&password=b\nGrande\thttps://big.example.com/lista.m3u\n",
    )
    .unwrap();
    let lists = user_lists(&dir2, &net, false, &no());
    let states: Vec<ListState> = lists.iter().map(|(l, _)| l.state).collect();
    assert_eq!(states, [ListState::Failed, ListState::Failed]);
}

#[test]
fn a_list_file_past_the_limit_gives_its_first_part() {
    let (_tmp, dir) = user_dir();
    let entry = "#EXTINF:-1 group-title=\"G\",Canal\nhttp://tv.example.com/c.ts\n";
    let mut text = String::from("#EXTM3U\n");
    while (text.len() as u64) < LIST_LIMIT + 4096 {
        text.push_str(entry);
    }
    std::fs::write(dir.join("enorme.m3u"), &text).unwrap();
    let panel = Panel::new();
    let cache = tempfile::tempdir().unwrap();
    let net = net_with(&panel, cache.path());
    let lists = user_lists(&dir, &net, false, &no());
    assert_eq!(lists.len(), 1, "the big file is listed, not skipped");
    assert_eq!(lists[0].0.state, ListState::Partial);
    assert!(lists[0].0.count > 1000);
}

#[test]
fn playlists_txt_edit_rename_and_delete_in_place() {
    let (_tmp, dir) = user_dir();
    let file = dir.join(PLAYLISTS);
    std::fs::write(
        &file,
        "# minhas listas\nUm\thttps://a.example.com/1.m3u\nhttps://b.example.com/2.m3u\n\nTrês\thttps://c.example.com/3.m3u\n",
    )
    .unwrap();
    // A new address and label in the same line's place.
    edit_url(
        &dir,
        "https://b.example.com/2.m3u",
        "Dois",
        " https://b.example.com/novo.m3u ",
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "# minhas listas\nUm\thttps://a.example.com/1.m3u\nDois\thttps://b.example.com/novo.m3u\n\nTrês\thttps://c.example.com/3.m3u\n"
    );
    // Renaming keeps the address; an empty name is the host.
    edit_url(
        &dir,
        "https://a.example.com/1.m3u",
        "",
        "https://a.example.com/1.m3u",
    )
    .unwrap();
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("a.example.com\thttps://a.example.com/1.m3u\n"));
    // Refused: a bad address, another list's address, a missing one.
    assert_eq!(
        edit_url(&dir, "https://c.example.com/3.m3u", "x", "rtmp://x/y"),
        Err("invalid address".into())
    );
    assert_eq!(
        edit_url(
            &dir,
            "https://c.example.com/3.m3u",
            "x",
            "https://a.example.com/1.m3u"
        ),
        Err("already listed".into())
    );
    assert_eq!(
        edit_url(
            &dir,
            "https://none.example.com/",
            "x",
            "https://n.example.com/"
        ),
        Err("not found".into())
    );
    // Delete: the line goes, the comment and the others stay.
    remove_url(&dir, "https://b.example.com/novo.m3u").unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "# minhas listas\na.example.com\thttps://a.example.com/1.m3u\n\nTrês\thttps://c.example.com/3.m3u\n"
    );
    assert_eq!(
        remove_url(&dir, "https://b.example.com/novo.m3u"),
        Err("not found".into())
    );
    // Adding after an edit still works.
    add_url(&dir, "Quatro", "https://d.example.com/4.m3u").unwrap();
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .ends_with("Quatro\thttps://d.example.com/4.m3u\n"));
}

// ---------- the screens ----------

fn cx_in(dir: &Path, panel: &Arc<Panel>, tab: IptvTab) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.daemon = DaemonLink::recording();
    cx.prefs.notice_iptv = NOTICE_VERSION;
    cx.iptv_tab = tab;
    cx.net = Arc::new(net_with(panel, &dir.join("cache")));
    let user = cx.at(USER_DIR);
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(user.join(PLAYLISTS), format!("Meu painel\t{LINK}\n")).unwrap();
    cx
}

fn settle(s: &mut IptvScreen, cx: &mut Cx) -> Option<ScreenId> {
    let until = Instant::now() + Duration::from_secs(5);
    let mut to = None;
    loop {
        if let Nav::Push(id) = s.poll(cx) {
            to = Some(id);
        }
        if !s.loading() || Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    if let Nav::Push(id) = s.poll(cx) {
        to = Some(id);
    }
    to
}

#[test]
fn a_panels_channels_show_in_groups() {
    let dir = tempfile::tempdir().unwrap();
    let panel = Panel::new();
    let mut cx = cx_in(dir.path(), &panel, IptvTab::Channels);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    let groups: Vec<&str> = s.groups().iter().map(|g| g.label.as_str()).collect();
    for g in ["NOTÍCIAS", "ESPORTES", "Meu painel"] {
        assert!(groups.contains(&g), "{groups:?}");
    }
    // The adult category never reaches a group.
    assert!(!groups.iter().any(|g| g.contains("ADULTOS")), "{groups:?}");
}

#[test]
fn a_panels_movie_category_opens_when_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let panel = Panel::new();
    let mut cx = cx_in(dir.path(), &panel, IptvTab::Movies);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    // Gêneros lists the panel's categories (adult ones out).
    s.input(Button::Up, &mut cx);
    for _ in 0..5 {
        s.input(Button::Right, &mut cx);
    }
    assert_eq!(s.vod().unwrap().chip(), Chip::Genres);
    let rows: Vec<String> = s
        .vod()
        .unwrap()
        .rows()
        .iter()
        .map(|r| r.0.clone())
        .collect();
    assert_eq!(rows, ["x:0:10", "x:0:11"]);
    // Nothing of a category is read before it is opened.
    assert!(!panel.asked().iter().any(|u| u.contains("get_vod_streams")));
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    settle(&mut s, &mut cx);
    let shown: Vec<&str> = s
        .vod()
        .unwrap()
        .shelf_titles()
        .iter()
        .map(|t| t.title.as_str())
        .collect();
    assert_eq!(shown, ["Filme Novo", "Outro Filme"]);
    // A plays the movie's own address.
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S09a)
    ));
    let load = cx
        .daemon
        .sent()
        .iter()
        .rev()
        .find_map(|c| match c {
            Command::Load { kind, items, .. } => Some((*kind, items[0].path.clone())),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        load,
        (
            Kind::Video,
            "http://tv.example.com:8080/movie/ana/p4ss/2001.mkv".to_owned()
        )
    );
}

#[test]
fn a_panels_series_opens_its_episodes() {
    let dir = tempfile::tempdir().unwrap();
    let panel = Panel::new();
    let mut cx = cx_in(dir.path(), &panel, IptvTab::Series);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    // Doramas: the panel's dorama category shows under its chip.
    s.input(Button::Up, &mut cx);
    for _ in 0..2 {
        s.input(Button::Right, &mut cx);
    }
    assert_eq!(s.vod().unwrap().chip(), Chip::Dorama);
    let rows: Vec<String> = s
        .vod()
        .unwrap()
        .rows()
        .iter()
        .map(|r| r.0.clone())
        .collect();
    assert_eq!(rows, ["x:0:21"]);
    // Gêneros: the release category, then a series and its episodes.
    for _ in 0..3 {
        s.input(Button::Right, &mut cx);
    }
    assert_eq!(s.vod().unwrap().chip(), Chip::Genres);
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.vod().unwrap().shelf_titles().len(), 1);
    s.input(Button::A, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.view(), View::Episodes);
    let eps: Vec<&str> = s
        .vod()
        .unwrap()
        .episodes()
        .iter()
        .map(|e| e.title.as_str())
        .collect();
    assert_eq!(eps, ["S01E01 - Começo", "S01E02 - Meio", "S02E01 - Volta"]);
}

#[test]
fn s12f_x_edits_renames_and_deletes_an_address() {
    let dir = tempfile::tempdir().unwrap();
    let panel = Panel::new();
    let mut cx = cx_in(dir.path(), &panel, IptvTab::Mine);
    let file = cx.at(USER_DIR).join(PLAYLISTS);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12f);
    // X on "Adicionar endereço" does nothing.
    s.input(Button::X, &mut cx);
    assert_eq!(
        s.hints().iter().map(|h| h.1).collect::<Vec<_>>(),
        [
            "player.hint.open",
            "player.hint.refresh",
            "player.hint.back"
        ]
    );
    s.input(Button::Down, &mut cx);
    assert!(s.hints().iter().any(|h| h.1 == "player.hint.edit"));
    // X, A on Editar endereço: the keyboard with the address in it.
    s.input(Button::X, &mut cx);
    assert_eq!(s.hints()[0].1, "player.hint.select");
    s.input(Button::A, &mut cx);
    assert_eq!(s.view(), View::Url);
    assert_eq!(s.url_text(), LINK);
    // Erase "&output=ts" (10) and save: the line changes in its place.
    for _ in 0..10 {
        s.input(Button::X, &mut cx);
    }
    s.input(Button::Start, &mut cx);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Lista alterada");
    assert_eq!(s.view(), View::Lists);
    let short = &LINK[..LINK.len() - 10];
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("Meu painel\t{short}\n")
    );
    settle(&mut s, &mut cx);
    // X, Down, A: Renomear, the name sheet with the label; B leaves it.
    s.input(Button::X, &mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.hints()[2].1, "player.hint.ok");
    for _ in 0..5 {
        s.input(Button::X, &mut cx);
    }
    s.input(Button::Start, &mut cx);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("Meu p\t{short}\n")
    );
    settle(&mut s, &mut cx);
    assert_eq!(s.list_rows(&cx)[1].0, "Meu p");
    // X, Down twice, A: Apagar asks with Cancelar focused; A there
    // keeps the list, Right then A deletes it.
    s.input(Button::X, &mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    s.input(Button::A, &mut cx);
    assert!(std::fs::read_to_string(&file).unwrap().contains(short));
    s.input(Button::X, &mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    s.input(Button::Right, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Lista apagada");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
    settle(&mut s, &mut cx);
    assert_eq!(s.list_rows(&cx).len(), 1);
}
