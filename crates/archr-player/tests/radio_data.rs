//! Radio data (Task 4): the Radio Browser directory (F081-F084, F159),
//! the user's station files (F085), favourites (F086), search (F087) and
//! the lists read back from the cache (F090). A fake `Http` stands for
//! the network: nothing here goes online.
use archr_player::net::Net;
use archr_player::radio::favorites::{RadioFavorites, Toggle, MAX_FAVORITES};
use archr_player::radio::user::{load_dir, USER_FILE_MAX};
use archr_player::radio::{
    cached_tab, click, fetch_tab, matches, parse_stations, region_code, tab_path, write_panel,
    RadioTab, Station, HOSTS, MAX_STATIONS, PANEL_FILE, PANEL_MAX,
};
use archr_scraper::{Http, NetError, Response};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/radio")
        .join(name)
}

fn topclick() -> Vec<u8> {
    std::fs::read(fixture("topclick.json")).unwrap()
}

/// Serves `body` to every host not in `down`, remembering each URL asked.
struct Directory {
    body: Mutex<Option<Vec<u8>>>,
    down: Mutex<Vec<&'static str>>,
    asked: Mutex<Vec<String>>,
}

impl Directory {
    fn new(body: &[u8], down: &[&'static str]) -> Arc<Self> {
        Arc::new(Directory {
            body: Mutex::new(Some(body.to_vec())),
            down: Mutex::new(down.to_vec()),
            asked: Mutex::new(Vec::new()),
        })
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
    fn hosts_asked(&self) -> Vec<String> {
        self.asked()
            .iter()
            .map(|u| {
                u.trim_start_matches("https://")
                    .split('/')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }
}

impl Http for Directory {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push(url.to_owned());
        if self
            .down
            .lock()
            .unwrap()
            .iter()
            .any(|h| url.starts_with(&format!("https://{h}/")))
        {
            return Err(NetError::Failed);
        }
        match &*self.body.lock().unwrap() {
            Some(body) => Ok(Response {
                status: 200,
                body: body.clone(),
            }),
            None => Err(NetError::Failed),
        }
    }
}

fn net(http: Arc<Directory>, dir: &Path) -> Net {
    Net::new(http, dir.to_path_buf(), 1 << 20)
}

fn station(name: &str, url: &str) -> Station {
    Station {
        uuid: None,
        name: name.into(),
        url: url.into(),
        tags: String::new(),
        country: String::new(),
        codec: "STREAM".into(),
        bitrate: 0,
        favicon: None,
    }
}

#[test]
fn region_codes_follow_the_system_language() {
    for (lang, cc) in [
        ("pt_BR", "BR"),
        ("en", "US"),
        ("es", "ES"),
        ("ru", "RU"),
        ("de", "DE"),
        ("zh_CN", "CN"),
        ("xx", "US"),
        ("", "US"),
    ] {
        assert_eq!(region_code(lang), cc, "{lang}");
    }
}

#[test]
fn tab_paths_are_exact() {
    let by_country = "/json/stations/bycountrycodeexact/BR?hidebroken=true&order=clickcount&reverse=true&limit=40";
    assert_eq!(
        tab_path(RadioTab::Regional, "BR").as_deref(),
        Some(by_country)
    );
    assert_eq!(
        tab_path(RadioTab::Top, "BR").as_deref(),
        Some("/json/stations/topclick/40?hidebroken=true")
    );
    for (tab, tag) in [
        (RadioTab::Pop, "pop"),
        (RadioTab::Rock, "rock"),
        (RadioTab::News, "news"),
    ] {
        assert_eq!(
            tab_path(tab, "BR"),
            Some(format!(
                "/json/stations/bytagexact/{tag}?hidebroken=true&order=clickcount&reverse=true&limit=40"
            ))
        );
    }
    assert_eq!(tab_path(RadioTab::Mine, "BR"), None);
    assert_eq!(tab_path(RadioTab::Favorites, "BR"), None);
    assert_eq!(
        RadioTab::ALL,
        [
            RadioTab::Regional,
            RadioTab::Top,
            RadioTab::Pop,
            RadioTab::Rock,
            RadioTab::News,
            RadioTab::Mine,
            RadioTab::Favorites
        ]
    );
}

#[test]
fn parse_takes_resolved_url_and_drops_non_http() {
    let list = parse_stations(&topclick());
    assert_eq!(list.len(), 3);
    let first = &list[0];
    assert_eq!(first.name, "Estação Um");
    assert_eq!(
        first.url, "https://stream.example.com/um.mp3",
        "url_resolved first"
    );
    assert_eq!(
        first.uuid.as_deref(),
        Some("96a1b2c3-0000-4000-8000-000000000001")
    );
    assert_eq!(first.tags, "news,talk");
    assert_eq!(first.country, "Brazil");
    assert_eq!(first.codec, "MP3");
    assert_eq!(first.bitrate, 128);
    assert_eq!(first.favicon.as_deref(), Some("https://example.com/um.png"));
    assert_eq!(
        list[1].url, "https://stream.example.org/dois",
        "empty url_resolved: url"
    );
    assert_eq!(list[1].favicon, None);
    assert_eq!(list[2].name, "Estação Três", "control characters dropped");
    assert_eq!(list[2].bitrate, 96);
    assert_eq!(list[2].favicon, None, "only http(s) logos");
}

#[test]
fn parse_caps_at_40() {
    let one = r#"{"stationuuid":"u","name":"N","url_resolved":"https://s.example.com/a"}"#;
    let json = format!("[{}]", vec![one; 55].join(","));
    assert_eq!(parse_stations(json.as_bytes()).len(), MAX_STATIONS);
    assert_eq!(MAX_STATIONS, 40);
}

#[test]
fn malformed_json_gives_empty_not_panic() {
    assert!(parse_stations(&std::fs::read(fixture("bad.json")).unwrap()).is_empty());
    for junk in [
        &b""[..],
        b"<html>portal</html>",
        b"{}",
        b"[1,2,\"x\"]",
        b"\xff\xfe",
    ] {
        assert!(parse_stations(junk).is_empty());
    }
}

#[test]
fn second_host_used_when_first_fails() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(&topclick(), &[HOSTS[0]]);
    let net = net(http.clone(), dir.path());
    let cancel = AtomicBool::new(false);
    let (list, stale) = fetch_tab(&net, RadioTab::Top, "BR", false, &cancel).unwrap();
    assert_eq!((list.len(), stale), (3, false));
    assert_eq!(http.hosts_asked(), [HOSTS[0], HOSTS[1]]);
    assert_eq!(
        http.asked()[1],
        format!(
            "https://{}/json/stations/topclick/40?hidebroken=true",
            HOSTS[1]
        )
    );
    // The failed host is skipped for the next request.
    fetch_tab(&net, RadioTab::Pop, "BR", false, &cancel).unwrap();
    assert_eq!(http.hosts_asked()[2..], [HOSTS[1]]);
}

#[test]
fn fresh_list_comes_from_the_cache_without_the_network() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(&topclick(), &[]);
    let net = net(http.clone(), dir.path());
    let cancel = AtomicBool::new(false);
    fetch_tab(&net, RadioTab::Rock, "BR", false, &cancel).unwrap();
    let (list, stale) = fetch_tab(&net, RadioTab::Rock, "BR", false, &cancel).unwrap();
    assert_eq!((list.len(), stale), (3, false));
    assert_eq!(http.asked().len(), 1, "within the TTL: no network");
    // Y (refresh) goes to the network anyway.
    fetch_tab(&net, RadioTab::Rock, "BR", true, &cancel).unwrap();
    assert_eq!(http.asked().len(), 2);
}

#[test]
fn stale_list_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(&topclick(), &[]);
    let net = net(http.clone(), dir.path());
    let cancel = AtomicBool::new(false);
    fetch_tab(&net, RadioTab::News, "BR", false, &cancel).unwrap();
    *http.body.lock().unwrap() = None;
    let (list, stale) = fetch_tab(&net, RadioTab::News, "BR", true, &cancel).unwrap();
    assert_eq!((list.len(), stale), (3, true));
    assert_eq!(
        http.asked().len(),
        1 + HOSTS.len(),
        "every host tried first"
    );
    // Nothing cached for this tab: an error, not an empty list.
    assert!(fetch_tab(&net, RadioTab::Pop, "BR", false, &cancel).is_err());
}

#[test]
fn captive_portal_page_is_a_failure_not_a_list() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(&topclick(), &[]);
    let net = net(http.clone(), dir.path());
    let cancel = AtomicBool::new(false);
    fetch_tab(&net, RadioTab::Top, "BR", false, &cancel).unwrap();
    *http.body.lock().unwrap() = Some(b"<html>Login to the hotel Wi-Fi</html>".to_vec());
    let (list, stale) = fetch_tab(&net, RadioTab::Top, "BR", true, &cancel).unwrap();
    assert_eq!((list.len(), stale), (3, true));
}

#[test]
fn every_host_down_still_tries_them_all() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(&topclick(), &HOSTS);
    let net = net(http.clone(), dir.path());
    let cancel = AtomicBool::new(false);
    assert!(fetch_tab(&net, RadioTab::Top, "BR", false, &cancel).is_err());
    http.down.lock().unwrap().clear();
    // All four were marked down; with none left they are tried again.
    let (list, _) = fetch_tab(&net, RadioTab::Top, "BR", false, &cancel).unwrap();
    assert_eq!(list.len(), 3);
}

#[test]
fn cancelled_fetch_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(&topclick(), &[]);
    let net = net(http.clone(), dir.path());
    let cancel = AtomicBool::new(true);
    assert!(fetch_tab(&net, RadioTab::Top, "BR", true, &cancel).is_err());
}

#[test]
fn lists_read_back_from_the_cache_on_start() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(&topclick(), &[HOSTS[0]]);
    let cancel = AtomicBool::new(false);
    fetch_tab(
        &net(http.clone(), dir.path()),
        RadioTab::Regional,
        "DE",
        false,
        &cancel,
    )
    .unwrap();
    // A new start, offline: the list is there before any request.
    let offline = Net::new(
        Arc::new(archr_player::net::Offline),
        dir.path().to_path_buf(),
        1 << 20,
    );
    assert_eq!(
        cached_tab(&offline, RadioTab::Regional, "DE").map(|l| l.len()),
        Some(3)
    );
    assert_eq!(cached_tab(&offline, RadioTab::Regional, "BR"), None);
    assert_eq!(cached_tab(&offline, RadioTab::Mine, "DE"), None);
}

#[test]
fn directory_tabs_only_for_fetch() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(&topclick(), &[]);
    let net = net(http.clone(), dir.path());
    let cancel = AtomicBool::new(false);
    assert!(fetch_tab(&net, RadioTab::Mine, "BR", false, &cancel).is_err());
    assert!(fetch_tab(&net, RadioTab::Favorites, "BR", false, &cancel).is_err());
    assert!(http.asked().is_empty());
}

#[test]
fn click_is_registered_and_never_cached() {
    let dir = tempfile::tempdir().unwrap();
    let http = Directory::new(b"{\"ok\":true}", &[HOSTS[0]]);
    let net = net(http.clone(), dir.path());
    click(&net, "96a1b2c3-0000-4000-8000-000000000001");
    assert_eq!(
        http.asked(),
        [
            format!(
                "https://{}/json/url/96a1b2c3-0000-4000-8000-000000000001",
                HOSTS[0]
            ),
            format!(
                "https://{}/json/url/96a1b2c3-0000-4000-8000-000000000001",
                HOSTS[1]
            ),
        ]
    );
    let files = std::fs::read_dir(dir.path())
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(files, 0, "the click's answer is not kept");
    // Not a uuid: nothing asked.
    click(&net, "../../json/stations?x=1");
    click(&net, "");
    assert_eq!(http.asked().len(), 2);
}

fn user_dir() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("radios");
    std::fs::create_dir(&dir).unwrap();
    for f in ["user.pls", "user.asx", "user.m3u8"] {
        std::fs::copy(fixture(f), dir.join(f)).unwrap();
    }
    (root, dir)
}

#[test]
fn user_pls_asx_m3u_parsed() {
    let (_root, dir) = user_dir();
    std::fs::write(
        dir.join("notes.txt"),
        "https://stream.example.com/ignored\n",
    )
    .unwrap();
    let list = load_dir(&dir);
    let got: Vec<(&str, &str)> = list
        .iter()
        .map(|s| (s.name.as_str(), s.url.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("Rádio ASX", "https://stream.example.org/asx?a=1&b=2"),
            ("Alfa FM", "https://stream.example.net/alfa"),
            ("Beta AM", "http://stream.example.net/beta"),
            ("user (3)", "https://stream.example.net/gama"),
            (
                "Primeira Estação",
                "https://stream.example.com/primeira.mp3"
            ),
            ("user (2)", "http://192.168.1.20:8000/casa"),
        ]
    );
    for s in &list {
        assert_eq!(s.codec, "STREAM");
        assert_eq!(s.tags, "radios", "tags from the folder name");
        assert_eq!(
            (s.uuid.as_deref(), s.favicon.as_deref(), s.bitrate),
            (None, None, 0)
        );
    }
}

#[test]
fn user_file_over_64_kb_skipped() {
    let (_root, dir) = user_dir();
    let mut big = String::from("#EXTM3U\nhttps://stream.example.com/big\n");
    while big.len() as u64 <= USER_FILE_MAX {
        big.push_str("# padding padding padding padding padding padding\n");
    }
    std::fs::write(dir.join("big.m3u"), big).unwrap();
    std::fs::write(dir.join("empty.pls"), "").unwrap();
    let list = load_dir(&dir);
    assert_eq!(list.len(), 6);
    assert!(list.iter().all(|s| !s.url.contains("/big")));
    assert!(load_dir(&dir.join("missing")).is_empty());
}

#[test]
fn user_stations_cap_at_40() {
    let root = tempfile::tempdir().unwrap();
    let lines: String = (0..60)
        .map(|i| format!("https://stream.example.com/{i}\n"))
        .collect();
    std::fs::write(root.path().join("many.m3u"), lines).unwrap();
    assert_eq!(load_dir(root.path()).len(), MAX_STATIONS);
}

#[test]
fn favorites_toggle_and_40_cap() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("radio-favorites.tsv");
    let mut favs = RadioFavorites::load(&path);
    assert_eq!(MAX_FAVORITES, 40);
    for i in 0..40 {
        let s = station(&format!("S{i}"), &format!("https://s.example.com/{i}"));
        assert_eq!(favs.toggle(&s), Toggle::Added);
    }
    let extra = station("S40", "https://s.example.com/40");
    assert_eq!(favs.toggle(&extra), Toggle::Full);
    assert!(!favs.contains(&extra.url));
    let s3 = station("S3", "https://s.example.com/3");
    assert!(favs.contains(&s3.url));
    assert_eq!(favs.toggle(&s3), Toggle::Removed);
    assert!(!favs.contains(&s3.url));
    assert_eq!(favs.toggle(&extra), Toggle::Added);
}

#[test]
fn favorites_round_trip_tsv() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("radio-favorites.tsv");
    let mut favs = RadioFavorites::load(&path);
    favs.toggle(&station("Rádio\tCâmara\n", "https://s.example.com/camara"));
    favs.toggle(&station("Dois", "http://s.example.com/dois"));
    favs.save(&path).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "Rádio Câmara \thttps://s.example.com/camara\nDois\thttp://s.example.com/dois\n"
    );
    let back = RadioFavorites::load(&path);
    let names: Vec<String> = back.stations().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["Rádio Câmara ", "Dois"]);
    assert!(back.stations().iter().all(|s| s.codec == "STREAM"));
    // KPlayer's file with bad lines: they are dropped one by one.
    std::fs::write(
        &path,
        "Boa\thttps://s.example.com/boa\nsem tab\n\thttps://s.example.com/sem-nome\nRuim\tfile:///etc/passwd\nTres\thttps://a\tb\n",
    )
    .unwrap();
    let back = RadioFavorites::load(&path);
    assert_eq!(back.stations().len(), 1);
    assert!(RadioFavorites::load(&dir.path().join("missing.tsv"))
        .stations()
        .is_empty());
}

#[test]
fn search_matches_name_tags_country_accent_folded() {
    let mut s = station("Rádio Câmara", "https://s.example.com/c");
    s.tags = "notícias,política".into();
    s.country = "Brasil".into();
    assert!(matches(&s, "radio camara"));
    assert!(matches(&s, "CÂMARA"));
    assert!(matches(&s, "noticias"));
    assert!(matches(&s, "brasil"));
    assert!(matches(&s, ""));
    assert!(!matches(&s, "rock"));
}

/// S24b's file (F137): the mini-player over a game reads it, so it holds
/// at most 64 stations, each with its filter flags and lettered tile, and
/// never an adult one, whichever list it came from.
#[test]
fn panel_file_caps_at_64_and_has_no_adult() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!((PANEL_FILE, PANEL_MAX), ("radio-panel.json", 64));
    let tagged = |name: &str, url: &str, tags: &str| Station {
        tags: tags.into(),
        country: "Brazil".into(),
        ..station(name, url)
    };
    let mut all: Vec<Station> = (0..100)
        .map(|i| {
            tagged(
                &format!("Rádio {i}"),
                &format!("https://all.example.com/{i}"),
                "pop",
            )
        })
        .collect();
    all.insert(
        0,
        tagged("Hot XXX", "https://all.example.com/xxx", "xxx,music"),
    );
    all.insert(1, tagged("Night", "https://all.example.com/night", "Adult"));
    // "Adult contemporary" is a radio genre, not the adult section.
    all.insert(
        2,
        tagged("Soft", "https://all.example.com/soft", "adult contemporary"),
    );
    let brasil = vec![
        tagged("Antena 1", "https://br.example.com/a1", "pop"),
        tagged("Rádio 7", "https://all.example.com/7", "pop"),
        tagged("BR 18", "https://br.example.com/18", "18+"),
    ];
    let mine = vec![
        tagged("Minha", "https://mine.example.com/1", "radios"),
        tagged("Minha +18", "https://mine.example.com/2", "Adultos"),
    ];
    let favs_path = dir.path().join("radio-favorites.tsv");
    let mut favorites = RadioFavorites::load(&favs_path);
    favorites.toggle(&station("Rádio Câmara", "https://fav.example.com/camara"));
    favorites.toggle(&station("Antena 1", "https://br.example.com/a1"));

    write_panel(dir.path(), &all, &favorites, &mine, &brasil).unwrap();
    let text = std::fs::read_to_string(dir.path().join(PANEL_FILE)).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let stations = json["stations"].as_array().unwrap();
    assert_eq!(stations.len(), 64);
    let names: Vec<&str> = stations
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    for adult in ["Hot XXX", "Night", "BR 18", "Minha +18"] {
        assert!(!names.contains(&adult), "{adult} reached the panel");
    }
    assert!(!text.contains("xxx"), "no adult URL either");
    // Favourites, then the user's, then the region's, then the others,
    // each URL once with every flag it earns.
    assert_eq!(names[..4], ["Rádio Câmara", "Antena 1", "Minha", "Rádio 7"]);
    assert_eq!(names[4], "Soft");
    let flags = |i: usize| {
        let s = &stations[i];
        (
            s["fav"].as_bool().unwrap(),
            s["mine"].as_bool().unwrap(),
            s["region"].as_bool().unwrap(),
        )
    };
    assert_eq!(flags(0), (true, false, false));
    assert_eq!(flags(1), (true, false, true));
    assert_eq!(flags(2), (false, true, false));
    assert_eq!(flags(3), (false, false, true));
    assert_eq!(flags(4), (false, false, false));
    assert_eq!(names.iter().filter(|n| **n == "Rádio 7").count(), 1);
    // What the card draws without the network: letters, colour, a line.
    assert_eq!(stations[1]["mono"], "A1");
    assert!(stations[1]["tint"].as_str().unwrap().starts_with('#'));
    assert_eq!(stations[3]["sub"], "Brazil · Pop");
    assert_eq!(stations[1]["url"], "https://br.example.com/a1");
    // Nothing left to show: no file, so the card has no Rádio row.
    write_panel(dir.path(), &[], &RadioFavorites::default(), &[], &[]).unwrap();
    assert!(!dir.path().join(PANEL_FILE).exists());
}

#[test]
fn panel_gets_the_directory_icon_even_for_a_saved_station() {
    let dir = tempfile::tempdir().unwrap();
    let mut favorites = RadioFavorites::load(&dir.path().join("fav.tsv"));
    let mut jp = station("Rádio Jovem Pan 100.9 FM", "https://jp.example.org/live");
    favorites.toggle(&jp);
    jp.favicon = Some("https://jp.example.org/logo.png".into());
    write_panel(dir.path(), &[jp], &favorites, &[], &[]).unwrap();
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join(PANEL_FILE)).unwrap()).unwrap();
    let entry = &json["stations"][0];
    assert_eq!(entry["mono"], "JP");
    let key = entry["icon"].as_str().unwrap();
    assert_eq!(key.len(), 64);
    assert!(key.bytes().all(|c| c.is_ascii_hexdigit()));
}
