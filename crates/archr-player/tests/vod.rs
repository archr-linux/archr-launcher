//! Movies and Series from public-domain catalogues (S12d, S12e, s12l;
//! F095, F096): the Internet Archive search and item files read from
//! fixtures, the catalogue file, the user's lists filling the special
//! categories, and the screens driven with buttons against a daemon link
//! that records what it would send. A fake `Http` stands for
//! archive.org: nothing here goes online.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::iptv::vod::{
    self, best_file, best_file_in, episodes, parse_search, search_url, Catalog, Chip, Shelf,
    VodKind, CATALOG_PATH, CHIPS,
};
use archr_player::iptv::{parse_m3u, Source};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::net::Net;
use archr_player::screens::iptv::{IptvScreen, IptvTab, Tab, View};
use archr_player::screens::notices::NOTICE_VERSION;
use archr_player_proto::{Command, Item, Kind};
use archr_scraper::{Http, NetError, Response};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/vod")
            .join(name),
    )
    .unwrap()
}

#[test]
fn search_url_exact() {
    assert_eq!(
        search_url("collection:feature_films", 2),
        "https://archive.org/advancedsearch.php?q=collection%3Afeature_films\
         &fl%5B%5D=identifier&fl%5B%5D=title&fl%5B%5D=year&fl%5B%5D=runtime\
         &fl%5B%5D=subject&fl%5B%5D=licenseurl\
         &rows=50&page=2&sort%5B%5D=downloads%20desc&output=json"
    );
    // The catalogue's items, by their identifiers.
    assert_eq!(
        vod::ids_query(&["his_girl_friday", "Detour"]),
        "identifier:(his_girl_friday OR Detour)"
    );
}

#[test]
fn parse_search_fixture() {
    let titles = parse_search(&fixture("search.json"));
    let ids: Vec<&str> = titles.iter().map(|t| t.id.as_str()).collect();
    // Six: one under a CC-BY licence, one without a licence (and with a
    // bad identifier) and one whose title says nudity are dropped.
    assert_eq!(
        ids,
        [
            "metropolis-1927_202511",
            "Nosferatu1922_58",
            "TheGeneralBusterKeaton1926",
            "Brzdac1921",
            "his_girl_friday",
            "Detour"
        ]
    );
    let m = &titles[0];
    assert_eq!(m.year, Some(1927));
    assert_eq!(m.runtime, Some(148 * 60));
    assert_eq!(
        m.poster,
        "https://archive.org/services/img/metropolis-1927_202511"
    );
    assert_eq!(m.collection, "Internet Archive");
    // A number for a year, minutes and h:mm:ss runtimes.
    assert_eq!(titles[2].year, Some(1926));
    assert_eq!(titles[1].runtime, Some(94 * 60));
    assert_eq!(titles[5].runtime, Some(67 * 60 + 30));
    // Hostile input: not JSON, a list, nothing.
    assert!(parse_search(b"<html>captive portal</html>").is_empty());
    assert!(parse_search(b"[1,2]").is_empty());
    assert!(parse_search(b"").is_empty());
}

#[test]
fn best_file_picks_720p_h264_not_ogv() {
    let meta = fixture("metadata-movie.json");
    assert_eq!(
        best_file(&meta, 720).as_deref(),
        Some("https://archive.org/download/his_girl_friday/his_girl_friday%20720.mp4")
    );
    assert_eq!(
        best_file(&meta, 1080).as_deref(),
        Some("https://archive.org/download/his_girl_friday/his_girl_friday.ia.mp4")
    );
}

#[test]
fn best_file_respects_max_height() {
    let meta = fixture("metadata-movie.json");
    assert_eq!(
        best_file(&meta, 480).as_deref(),
        Some("https://archive.org/download/his_girl_friday/his_girl_friday_512kb.mp4")
    );
    assert_eq!(best_file(&meta, 200), None, "nothing small enough");
    assert_eq!(best_file(b"{\"files\": 3}", 720), None);
    assert_eq!(best_file(b"not json", 720), None);
}

#[test]
fn best_file_prefers_the_users_language() {
    // KPlayer's DUB-before-LEG: the file in the user's language first.
    let meta = serde_json::json!({
        "metadata": {"identifier": "doc_1950"},
        "files": [
            {"name": "doc_1950_english.mp4", "source": "original", "format": "h.264", "height": "480"},
            {"name": "doc_1950_dublado_portugues.mp4", "source": "original", "format": "h.264", "height": "360"},
        ]
    })
    .to_string();
    assert_eq!(
        best_file_in(meta.as_bytes(), 720, "pt_BR").as_deref(),
        Some("https://archive.org/download/doc_1950/doc_1950_dublado_portugues.mp4")
    );
    assert_eq!(
        best_file_in(meta.as_bytes(), 720, "de").as_deref(),
        Some("https://archive.org/download/doc_1950/doc_1950_english.mp4"),
        "no German file: the best one"
    );
}

#[test]
fn serial_episodes_in_order() {
    let eps = episodes(&fixture("metadata-serial.json"), 720);
    assert_eq!(eps.len(), 13);
    let ns: Vec<u16> = eps.iter().map(|e| e.n).collect();
    assert_eq!(ns, (1..=13).collect::<Vec<u16>>());
    assert_eq!(eps[0].title, "The Planet of Peril");
    assert_eq!(eps[2].title, "Captured by Shark Men");
    assert_eq!(eps[12].title, "Rocketing to Earth");
    assert_eq!(
        eps[0].url,
        "https://archive.org/download/FlashGordon1936Serial/FlashGordon_ch01.mp4"
    );
    assert_eq!(eps[0].runtime, Some(1212));
    // On a 240-line limit the small derivative of each chapter.
    let small = episodes(&fixture("metadata-serial.json"), 240);
    assert_eq!(small.len(), 13);
    assert!(small[0].url.ends_with("FlashGordon_ch01_512kb.mp4"));
    assert!(episodes(b"{}", 720).is_empty());
}

/// The catalogue of these tests.
const CATALOG: &str = r#"
# Test catalogue.
[[movie]]
id = "metropolis-1927_202511"
title = "Metropolis"
genres = ["scifi"]
highlight = true

[[movie]]
id = "his_girl_friday"
genres = ["comedy", "romance"]
highlight = true

[[movie]]
id = "Nosferatu1922_58"
title = "Nosferatu"
year = 1922
genres = ["horror"]
categories = ["kids"]

[[movie]]
id = "not-in-the-search"
genres = ["drama"]
highlight = true

[[series]]
id = "FlashGordon1936Serial"
title = "Flash Gordon"
genres = ["adventure", "scifi"]
highlight = true
"#;

#[test]
fn catalog_file_and_shelves() {
    let cat = Catalog::parse(CATALOG).unwrap();
    assert_eq!(cat.entries(VodKind::Movies).len(), 4);
    assert_eq!(cat.entries(VodKind::Series).len(), 1);
    let titles = vod::merge(&cat, VodKind::Movies, parse_search(&fixture("search.json")));
    // Catalogue order; one entry the search did not confirm is out.
    let ids: Vec<&str> = titles.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "metropolis-1927_202511",
            "his_girl_friday",
            "Nosferatu1922_58"
        ]
    );
    assert_eq!(titles[0].title, "Metropolis", "the catalogue's title");
    assert_eq!(titles[1].title, "His Girl Friday", "the archive's title");
    assert_eq!(titles[2].year, Some(1922));
    let names = |s: Shelf| -> Vec<String> {
        vod::shelf(&titles, &s)
            .iter()
            .map(|t| t.title.clone())
            .collect()
    };
    assert_eq!(names(Shelf::Highlights), ["Metropolis", "His Girl Friday"]);
    assert_eq!(names(Shelf::Category("kids".into())), ["Nosferatu"]);
    assert_eq!(names(Shelf::Genre("comedy".into())), ["His Girl Friday"]);
    assert_eq!(names(Shelf::AZ('N')), ["Nosferatu"]);
    assert_eq!(
        vod::letters(&titles),
        [('H', 1), ('M', 1), ('N', 1)],
        "A-Z: only letters with titles"
    );
    assert_eq!(vod::genres(&titles)[0], ("comedy".to_string(), 1));
    // A broken file is an error, never a panic.
    assert!(Catalog::parse("[[movie]]\nid = 3").is_err());
    // Identifiers that could break a URL are dropped.
    let odd = Catalog::parse("[[movie]]\nid = \"a/../b\"\n[[movie]]\nid = \"ok_1\"").unwrap();
    assert_eq!(odd.entries(VodKind::Movies).len(), 1);
}

#[test]
fn user_vod_lists_fill_categories() {
    let list = b"#EXTM3U\n\
#EXTINF:-1 tvg-logo=\"https://img.example/a.png\" group-title=\"Animes\",Meu Anime 1\n\
https://media.example/anime1.mp4\n\
#EXTINF:-1 group-title=\"Doramas | S\xc3\xa9ries\",Dorama da Fam\xc3\xadlia\n\
https://media.example/dorama.mp4\n\
#EXTINF:-1 group-title=\"Novelas\",Novela Antiga\n\
https://media.example/novela.mp4\n\
#EXTINF:-1 group-title=\"Not\xc3\xadcias\",Canal ao vivo\n\
https://media.example/live.m3u8\n\
#EXTINF:-1 group-title=\"Animes;XXX\",Adulto\n\
https://media.example/adult.mp4\n";
    let chs = parse_m3u(list, Source::User("Família".into()));
    let movies = vod::user_titles(&chs, VodKind::Movies);
    let series = vod::user_titles(&chs, VodKind::Series);
    let shelf = |t: &[vod::Title], c: &str| -> Vec<String> {
        vod::shelf(t, &Shelf::Category(c.into()))
            .iter()
            .map(|x| x.title.clone())
            .collect()
    };
    assert_eq!(shelf(&movies, "anime"), ["Meu Anime 1"]);
    assert_eq!(shelf(&movies, "novela"), ["Novela Antiga"]);
    assert!(shelf(&movies, "dorama").is_empty(), "a series group");
    assert_eq!(shelf(&series, "dorama"), ["Dorama da Família"]);
    let all: Vec<&str> = movies.iter().map(|t| t.title.as_str()).collect();
    assert!(
        !all.contains(&"Canal ao vivo"),
        "a live channel is not a title"
    );
    assert!(
        !all.contains(&"Adulto"),
        "adult items never reach the shelves"
    );
    assert_eq!(
        movies[0].url.as_deref(),
        Some("https://media.example/anime1.mp4")
    );
    assert_eq!(movies[0].poster, "https://img.example/a.png");
    assert_eq!(movies[0].collection, "Família");
}

// ---------- screens ----------

/// archive.org as the tests see it: the search and two items; every URL
/// asked is kept.
struct Archive {
    asked: Mutex<Vec<String>>,
}

impl Http for Archive {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push(url.to_owned());
        let body = if url.contains("advancedsearch.php") && url.contains("FlashGordon") {
            serde_json::json!({"response": {"docs": [{
                "identifier": "FlashGordon1936Serial",
                "title": "Flash Gordon (1936) 13 chapters",
                "year": "1936",
                "licenseurl": "http://creativecommons.org/publicdomain/mark/1.0/"
            }]}})
            .to_string()
            .into_bytes()
        } else if url.contains("advancedsearch.php") {
            fixture("search.json")
        } else if url.ends_with("/metadata/his_girl_friday") {
            fixture("metadata-movie.json")
        } else if url.ends_with("/metadata/FlashGordon1936Serial") {
            fixture("metadata-serial.json")
        } else {
            return Err(NetError::Failed);
        };
        Ok(Response { status: 200, body })
    }
}

const RESUME: &str = "/storage/.config/arch-player/resume.json";

fn cx_in(dir: &Path, tab: IptvTab) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.daemon = DaemonLink::recording();
    cx.prefs.notice_iptv = NOTICE_VERSION;
    cx.iptv_tab = tab;
    let cat = cx.at(CATALOG_PATH);
    std::fs::create_dir_all(cat.parent().unwrap()).unwrap();
    std::fs::write(&cat, CATALOG).unwrap();
    let http: Arc<dyn Http> = Arc::new(Archive {
        asked: Mutex::new(Vec::new()),
    });
    cx.net = Arc::new(Net::new(http, dir.join("cache"), 1 << 22));
    cx
}

fn write_resume(cx: &Cx, json: serde_json::Value) -> PathBuf {
    let path = cx.at(RESUME);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, json.to_string()).unwrap();
    path
}

/// Polls `s` until nothing loads (at most 5 s); the navigation asked.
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

fn last_load(cx: &Cx) -> (Kind, Vec<Item>, usize, Option<f64>) {
    match cx
        .daemon
        .sent()
        .iter()
        .rev()
        .find(|c| matches!(c, Command::Load { .. }))
    {
        Some(Command::Load {
            kind,
            items,
            start,
            at,
            ..
        }) => (*kind, items.clone(), *start, *at),
        other => panic!("no load: {other:?}"),
    }
}

#[test]
fn s12d_shelf_a_plays_as_video_with_resume() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path(), IptvTab::Movies);
    let url = "https://archive.org/download/his_girl_friday/his_girl_friday%20720.mp4";
    write_resume(
        &cx,
        serde_json::json!({"videos": [{"path": url, "pos": 600.0}]}),
    );
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Movies));
    assert_eq!(s.view(), View::Vod);
    assert_eq!(s.id(), ScreenId::S12d);
    let v = s.vod().expect("the movies");
    assert_eq!(v.chip(), Chip::Highlights);
    let shown: Vec<&str> = v.shelf_titles().iter().map(|t| t.title.as_str()).collect();
    assert_eq!(shown, ["Metropolis", "His Girl Friday"]);
    // Right moves along the shelf (not the tabs), A plays.
    s.input(Button::Right, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Movies));
    assert_eq!(s.vod().unwrap().focus(), 1);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert_eq!(settle(&mut s, &mut cx), Some(ScreenId::S09a));
    let (kind, items, start, at) = last_load(&cx);
    assert_eq!(kind, Kind::Video, "a film has a length: the video player");
    assert_eq!(start, 0);
    assert_eq!(items[0].path, url);
    // Its sizes go with it (Qualidade, S09i): the daemon plays the one the
    // cap picks, the path stays the film's name for resume.
    let heights: Vec<u32> = items[0].variants.iter().map(|v| v.height).collect();
    assert_eq!(heights, [1080, 720, 240]);
    assert_eq!(items[0].title.as_deref(), Some("His Girl Friday"));
    assert_eq!(at, Some(600.0), "goes on where it stopped (F077)");
    // L1/R1 still change the tab.
    s.input(Button::R, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Series));
}

#[test]
fn s12e_episode_list_marks_watched() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path(), IptvTab::Series);
    let ep = |n: u16| {
        format!("https://archive.org/download/FlashGordon1936Serial/FlashGordon_ch{n:02}.mp4")
    };
    write_resume(
        &cx,
        serde_json::json!({"videos": [], "watched": [ep(1), ep(2)]}),
    );
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12d);
    s.input(Button::A, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.view(), View::Episodes);
    assert_eq!(s.id(), ScreenId::S12e);
    let v = s.vod().unwrap();
    assert_eq!(v.episodes().len(), 13);
    let watched: Vec<bool> = (0..13).map(|i| v.watched(i)).collect();
    assert_eq!(
        &watched[..3],
        [true, true, false],
        "history >= 95 %: a check"
    );
    // The first chapter not watched is focused (the mock-up's third);
    // A plays it with the others as the queue.
    assert_eq!(v.episode_focus(), 2);
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S09a)
    ));
    let (kind, items, start, _) = last_load(&cx);
    assert_eq!(kind, Kind::Video);
    assert_eq!(items[start].path, ep(3));
    assert_eq!(items.len(), 13);
    // B goes back to the shelf.
    s.input(Button::B, &mut cx);
    assert_eq!(s.view(), View::Vod);
}

#[test]
fn empty_categories_show_their_empty_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path(), IptvTab::Movies);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    // online.js, s12l: the chips under the tabs.
    assert_eq!(
        CHIPS,
        [
            Chip::Highlights,
            Chip::Anime,
            Chip::Dorama,
            Chip::Kids,
            Chip::Novela,
            Chip::Genres,
            Chip::AZ
        ]
    );
    // Up reaches the chips, Right the next one: Animes, with nothing in
    // it, stays and says what can be added (owner's decision 9).
    s.input(Button::Up, &mut cx);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.vod().unwrap().chip(), Chip::Anime);
    assert_eq!(s.id(), ScreenId::S12l);
    assert!(s.vod().unwrap().shelf_titles().is_empty());
    // Left/Right go on through the categories; Doramas is empty too.
    s.input(Button::Down, &mut cx);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.vod().unwrap().chip(), Chip::Dorama);
    assert_eq!(s.id(), ScreenId::S12l);
    // Kids has the catalogue's Nosferatu.
    s.input(Button::Right, &mut cx);
    assert_eq!(s.vod().unwrap().chip(), Chip::Kids);
    assert_eq!(s.id(), ScreenId::S12d);
    // A on the empty state opens Minhas listas.
    s.input(Button::Up, &mut cx);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.vod().unwrap().chip(), Chip::Novela);
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Mine));
}

#[test]
fn users_anime_list_fills_the_animes_chip() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path(), IptvTab::Movies);
    let user = cx.at(archr_player::iptv::user::USER_DIR);
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(
        user.join("Animes.m3u"),
        "#EXTM3U\n#EXTINF:-1 group-title=\"Animes\",Meu Anime\nhttps://media.example/a.mp4\n",
    )
    .unwrap();
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    s.input(Button::Up, &mut cx);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.vod().unwrap().chip(), Chip::Anime);
    assert_eq!(s.id(), ScreenId::S12d);
    let shown: Vec<&str> = s
        .vod()
        .unwrap()
        .shelf_titles()
        .iter()
        .map(|t| t.title.as_str())
        .collect();
    assert_eq!(shown, ["Meu Anime"]);
    // A plays the user's own URL as a video.
    s.input(Button::Down, &mut cx);
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S09a)
    ));
    let (kind, items, _, _) = last_load(&cx);
    assert_eq!(kind, Kind::Video);
    assert_eq!(items[0].path, "https://media.example/a.mp4");
}

#[test]
fn genres_and_az_open_a_list_then_a_shelf() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path(), IptvTab::Movies);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    s.input(Button::Up, &mut cx);
    for _ in 0..5 {
        s.input(Button::Right, &mut cx);
    }
    assert_eq!(s.vod().unwrap().chip(), Chip::Genres);
    s.input(Button::Down, &mut cx);
    let rows: Vec<String> = s
        .vod()
        .unwrap()
        .rows()
        .iter()
        .map(|r| r.0.clone())
        .collect();
    assert_eq!(rows, ["comedy", "horror", "romance", "scifi"]);
    // A opens the genre's shelf, B goes back to the list.
    s.input(Button::A, &mut cx);
    let shown: Vec<&str> = s
        .vod()
        .unwrap()
        .shelf_titles()
        .iter()
        .map(|t| t.title.as_str())
        .collect();
    assert_eq!(shown, ["His Girl Friday"]);
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Stay));
    assert_eq!(s.vod().unwrap().rows().len(), 4);
    // A-Z.
    s.input(Button::Up, &mut cx);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.vod().unwrap().chip(), Chip::AZ);
    let rows: Vec<String> = s
        .vod()
        .unwrap()
        .rows()
        .iter()
        .map(|r| r.0.clone())
        .collect();
    assert_eq!(rows, ["H", "M", "N"]);
}

#[test]
fn y_asks_the_catalogue_again_and_x_keeps_a_favourite() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path(), IptvTab::Movies);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    s.input(Button::Right, &mut cx);
    s.input(Button::X, &mut cx);
    assert!(cx
        .iptv_favorites
        .contains(&vod::details_url("his_girl_friday")));
    // A favourite comes first on its shelf.
    let first = s.vod().unwrap().shelf_titles()[0].id.clone();
    assert_eq!(first, "his_girl_friday");
    s.input(Button::Y, &mut cx);
    assert!(s.loading());
    settle(&mut s, &mut cx);
    assert_eq!(s.vod().unwrap().shelf_titles().len(), 2);
}

#[test]
fn hostile_item_files_hold_their_bounds() {
    // 300 chapters: at most MAX_EPISODES; names that climb out of the
    // item or carry control characters are dropped one by one.
    let mut files: Vec<serde_json::Value> = (1..=300)
        .map(|n| {
            serde_json::json!({"name": format!("ep{n}.mp4"), "source": "original",
                "format": "h.264", "height": "480", "length": "600"})
        })
        .collect();
    files.push(
        serde_json::json!({"name": "../../etc/passwd.mp4", "source": "original", "height": "480"}),
    );
    files.push(serde_json::json!({"name": "bad\u{7}.mp4", "source": "original", "height": "480"}));
    let meta = serde_json::json!({"metadata": {"identifier": "big_1"}, "files": files}).to_string();
    let eps = episodes(meta.as_bytes(), 720);
    assert_eq!(eps.len(), vod::MAX_EPISODES);
    assert!(eps
        .iter()
        .all(|e| !e.url.contains("..") && !e.url.contains('\u{7}')));
    assert_eq!(
        eps[1].url, "https://archive.org/download/big_1/ep2.mp4",
        "natural order"
    );
    // An item whose identifier could break the URL gives nothing.
    let bad = serde_json::json!({"metadata": {"identifier": "../x"}, "files": [
        {"name": "a.mp4", "source": "original", "height": "480"}]})
    .to_string();
    assert_eq!(best_file(bad.as_bytes(), 720), None);
}

#[test]
fn shipped_catalogue_parses_with_known_ids() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("data/vod/dominio-publico.toml"),
    )
    .unwrap();
    let cat = Catalog::parse(&text).unwrap();
    assert_eq!(cat.entries(VodKind::Movies).len(), 42);
    assert_eq!(cat.entries(VodKind::Series).len(), 4);
    for e in cat.movies.iter().chain(cat.series.iter()) {
        assert!(vod::valid_id(&e.id), "{}", e.id);
        assert!(!e.genres.is_empty(), "{} has a genre", e.id);
        // 1955 or before: public domain in Brazil (art. 44).
        assert!(e.year.is_none_or(|y| y <= 1955), "{}", e.id);
    }
    assert!(cat.entries(VodKind::Series).iter().any(|e| e.highlight));
}

#[test]
fn device_picks_the_largest_height() {
    assert_eq!(
        vod::max_height_for("rockchip,rk3562\0rockchip,rk3562-evb\0"),
        1080
    );
    assert_eq!(vod::max_height_for("rockchip,rk3326\0"), 720);
    assert_eq!(vod::max_height_for(""), 720);
}

/// Qualidade (S09i): a film's sizes are its files made from the same
/// original, one per height, tallest first, each its own address.
#[test]
fn a_films_sizes_are_its_derivatives() {
    let meta = fixture("metadata-movie.json");
    let base = "https://archive.org/download/his_girl_friday/";
    let sizes =
        archr_player::iptv::vod::sizes_of(&meta, &format!("{base}his_girl_friday%20720.mp4"));
    let got: Vec<(u32, &str)> = sizes
        .iter()
        .map(|v| (v.height, v.path.as_deref().unwrap_or("")))
        .collect();
    let want_1080 = format!("{base}his_girl_friday.ia.mp4");
    let want_720 = format!("{base}his_girl_friday%20720.mp4");
    let want_240 = format!("{base}his_girl_friday_512kb.mp4");
    assert_eq!(
        got,
        [
            (1080, want_1080.as_str()),
            (720, want_720.as_str()),
            (240, want_240.as_str()),
        ],
        "never the Ogg, never the MPEG-2 original"
    );
    // A file the item does not have, or an item of one size: none.
    assert!(
        archr_player::iptv::vod::sizes_of(&meta, "https://archive.org/download/x/y.mp4").is_empty()
    );
    let one = serde_json::json!({
        "metadata": {"identifier": "doc_1950"},
        "files": [{"name": "doc.mp4", "source": "original", "format": "h.264", "height": "480"}]
    })
    .to_string();
    assert!(archr_player::iptv::vod::sizes_of(
        one.as_bytes(),
        "https://archive.org/download/doc_1950/doc.mp4"
    )
    .is_empty());
    // A serial's chapters carry their own.
    let eps = episodes(&fixture("metadata-serial.json"), 720);
    let heights: Vec<u32> = eps[0].variants.iter().map(|v| v.height).collect();
    assert!(heights.len() >= 2, "{heights:?}");
    assert!(heights.windows(2).all(|w| w[0] > w[1]), "{heights:?}");
    assert!(eps[0]
        .variants
        .iter()
        .any(|v| v.path.as_deref() == Some(eps[0].url.as_str())));
}

/// The shipped series as the archive gives them (recorded 2026-12-11):
/// each opens on its chapters, every chapter an MP4 the console plays.
#[test]
fn shipped_series_open_on_their_chapters() {
    for (id, at_least) in [
        ("MaxFleischerSuperman", 9),
        ("SherlockHolmes1954", 30),
        ("PhantomEmpire1", 12),
        ("3stooges", 4),
    ] {
        for max in [720, 1080] {
            let eps = episodes(&fixture(&format!("metadata-{id}.json")), max);
            assert!(
                eps.len() >= at_least,
                "{id} at {max}: {} chapters",
                eps.len()
            );
            for e in &eps {
                assert!(
                    e.url
                        .starts_with(&format!("https://archive.org/download/{id}/")),
                    "{}",
                    e.url
                );
                assert!(e.url.ends_with(".mp4"), "{}", e.url);
            }
        }
    }
}

/// archive.org as the console saw it on 2026-12-11: the shipped
/// catalogue's series search and each series' file list.
struct ShippedSeries;

impl Http for ShippedSeries {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        let body = if url.contains("advancedsearch.php") {
            fixture("search-series.json")
        } else if let Some(id) = url.strip_prefix("https://archive.org/metadata/") {
            fixture(&format!("metadata-{id}.json"))
        } else {
            return Err(NetError::Failed);
        };
        Ok(Response { status: 200, body })
    }
}

/// Séries with the shipped catalogue: A on each title of the shelf opens
/// its chapters (S12e).
#[test]
fn shipped_series_open_from_the_shelf() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path(), IptvTab::Series);
    std::fs::write(
        cx.at(CATALOG_PATH),
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/vod/dominio-publico.toml"))
            .unwrap(),
    )
    .unwrap();
    cx.net = Arc::new(Net::new(
        Arc::new(ShippedSeries),
        dir.path().join("cache"),
        1 << 22,
    ));
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12d);
    let shown: Vec<String> = s
        .vod()
        .unwrap()
        .shelf_titles()
        .iter()
        .map(|t| t.title.clone())
        .collect();
    assert!(!shown.is_empty(), "the series shelf has titles");
    for (i, title) in shown.iter().enumerate() {
        for _ in 0..i {
            s.input(Button::Right, &mut cx);
        }
        s.input(Button::A, &mut cx);
        settle(&mut s, &mut cx);
        assert_eq!(s.view(), View::Episodes, "{title} opens");
        assert!(
            !s.vod().unwrap().episodes().is_empty(),
            "{title} has chapters"
        );
        s.input(Button::B, &mut cx);
        assert_eq!(s.view(), View::Vod);
        while s.vod().unwrap().focus() > 0 {
            s.input(Button::Left, &mut cx);
        }
    }
}

/// F099: the IPTV search finds movies and series by title too, after the
/// channels; A on a series opens its chapters on Séries.
#[test]
fn the_search_finds_series_by_title_and_opens_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path(), IptvTab::Channels);
    std::fs::write(
        cx.at(CATALOG_PATH),
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/vod/dominio-publico.toml"))
            .unwrap(),
    )
    .unwrap();
    cx.net = Arc::new(Net::new(
        Arc::new(ShippedSeries),
        dir.path().join("cache"),
        1 << 22,
    ));
    cx.pending = Some(archr_player::screens::Open::Search {
        from: ScreenId::S12a,
        query: "superman".into(),
    });
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12k);
    let found: Vec<(VodKind, String)> = s
        .title_results()
        .iter()
        .map(|(k, t)| (*k, t.title.clone()))
        .collect();
    assert_eq!(
        found,
        [(VodKind::Series, "Superman (Fleischer)".to_owned())]
    );
    // Up into the results (no channel matched: the series is first); A.
    s.input(Button::Up, &mut cx);
    s.input(Button::A, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Series));
    assert_eq!(s.view(), View::Episodes);
    assert!(!s.vod().unwrap().episodes().is_empty());
}
