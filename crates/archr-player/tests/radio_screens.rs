//! Rádio Online's screens (S11a, S11b, S11c), Options › Rádio (S10e) and
//! the radio lists of S21 (F016, F080, F085-F089), driven with buttons
//! against a daemon link that records what it would send. A fake `Http`
//! stands for the Radio Browser directory: nothing here goes online.
use archr_player::app::{follow_daemon, Cx};
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Hint, Nav, Screen, ScreenId, Stack, Trigger};
use archr_player::net::Net;
use archr_player::radio::favorites::{self, RadioFavorites, MAX_FAVORITES};
use archr_player::radio::{RadioTab, Station};
use archr_player::screens::home::{Card, CARDS};
use archr_player::screens::notices::NOTICE_VERSION;
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::playlists::Playlists;
use archr_player::screens::radio::{play_station, tab_label, RadioScreen, Tab, TABS};
use archr_player::screens::{self, stack_on, Open};
use archr_player_proto::{Command, Event, Item, Kind, Reconnect, Snapshot, VideoInfo};
use archr_scraper::{Http, NetError, Response};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The directory: `topclick.json` (three playable stations) to every
/// station list asked while up, a failure while down.
struct Directory {
    up: AtomicBool,
    asked: Mutex<Vec<String>>,
}

impl Directory {
    fn new(up: bool) -> Arc<Self> {
        Arc::new(Directory {
            up: AtomicBool::new(up),
            asked: Mutex::new(Vec::new()),
        })
    }
    /// Station lists asked so far (clicks left out).
    fn lists_asked(&self) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|u| u.contains("/json/stations/"))
            .count()
    }
}

impl Http for Directory {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push(url.to_owned());
        if !self.up.load(Ordering::SeqCst) {
            return Err(NetError::Failed);
        }
        let body = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/radio/topclick.json"),
        )
        .unwrap();
        Ok(Response { status: 200, body })
    }
}

/// A fixture context whose files go to a temp dir, the radio notice
/// accepted, the daemon recorded, the network offline.
fn cx_in(dir: &Path) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.daemon = DaemonLink::recording();
    cx.prefs.notice_radio = NOTICE_VERSION;
    cx
}

fn with_directory(cx: &mut Cx, dir: &Path, directory: &Arc<Directory>) {
    let http: Arc<dyn Http> = directory.clone();
    cx.net = Arc::new(Net::new(http, dir.join("cache"), 1 << 20));
}

/// Polls `s` until its lists stop loading (at most 5 s).
fn settle(s: &mut RadioScreen, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let _ = s.poll(cx);
        if !s.loading() || Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = s.poll(cx);
}

fn names(list: &[Station]) -> Vec<&str> {
    list.iter().map(|s| s.name.as_str()).collect()
}

fn station(name: &str, url: &str, tags: &str) -> Station {
    Station {
        uuid: None,
        name: name.into(),
        url: url.into(),
        tags: tags.into(),
        country: String::new(),
        codec: "MP3".into(),
        bitrate: 128,
        favicon: None,
    }
}

/// `/storage/roms/radios/minhas.m3u` under `root` with these stations.
fn my_stations(root: &Path, stations: &[(&str, &str)]) -> PathBuf {
    let dir = root.join("storage/roms/radios");
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = String::from("#EXTM3U\n");
    for (name, url) in stations {
        text.push_str(&format!("#EXTINF:-1,{name}\n{url}\n"));
    }
    let file = dir.join("minhas.m3u");
    std::fs::write(&file, text).unwrap();
    file
}

const MINE: [(&str, &str); 3] = [
    ("Rádio Um", "http://radio.example/um"),
    ("Rádio Dois", "http://radio.example/dois"),
    ("Rádio Três", "https://radio.example/tres"),
];

/// A radio playing `item` (data flowing: not connecting).
fn playing(item: &str, title: &str) -> Snapshot {
    Snapshot {
        kind: Some(Kind::Radio),
        playing: true,
        queue_len: 3,
        item: Some(Item {
            path: item.into(),
            title: Some(title.into()),
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        }),
        pos: 12.,
        ..Snapshot::default()
    }
}

fn sent(cx: &Cx) -> Vec<Command> {
    cx.daemon.sent().to_vec()
}

#[test]
fn tabs_in_mockup_order_with_search_last() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    // online.js, RADIO_TABS: the regional tab is the language's country.
    assert_eq!(
        TABS,
        [
            Tab::List(RadioTab::Regional),
            Tab::List(RadioTab::Top),
            Tab::List(RadioTab::Pop),
            Tab::List(RadioTab::Rock),
            Tab::List(RadioTab::News),
            Tab::List(RadioTab::Mine),
            Tab::List(RadioTab::Favorites),
            Tab::Search,
        ]
    );
    let labels: Vec<String> = TABS.iter().map(|t| tab_label(&cx, *t)).collect();
    assert_eq!(
        labels,
        [
            "Brasil",
            "Top",
            "Pop",
            "Rock",
            "Notícias",
            "Minhas",
            "Favoritas",
            ""
        ]
    );
    let mut s = RadioScreen::new(&mut cx);
    assert_eq!(s.id(), ScreenId::S11a);
    assert_eq!(s.tab(), Tab::List(RadioTab::Regional));
    // R1 and Right step forward, L1 and Left back; the search is last.
    s.input(Button::R, &mut cx);
    assert_eq!(s.tab(), Tab::List(RadioTab::Top));
    s.input(Button::Right, &mut cx);
    assert_eq!(s.tab(), Tab::List(RadioTab::Pop));
    s.input(Button::Left, &mut cx);
    s.input(Button::L, &mut cx);
    assert_eq!(s.tab(), Tab::List(RadioTab::Regional));
    s.input(Button::L, &mut cx);
    assert_eq!(
        s.tab(),
        Tab::Search,
        "L1 on the first tab wraps to the search"
    );
    assert_eq!(s.id(), ScreenId::S11c);
    // On the search, L1 goes to the tab before; B back to where it came from.
    s.input(Button::L, &mut cx);
    assert_eq!(s.tab(), Tab::List(RadioTab::Favorites));
    s.input(Button::R, &mut cx);
    assert_eq!(s.tab(), Tab::Search);
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Stay));
    assert_eq!(s.tab(), Tab::List(RadioTab::Favorites));
    // The tab is what Options › Rádio's Categoria shows.
    assert_eq!(cx.radio_tab, RadioTab::Favorites);
    // English: the regional tab is the United States'.
    cx.i18n = archr_ui::i18n::I18n::load(Path::new("/nonexistent"), Some("en"), None);
    assert_eq!(tab_label(&cx, Tab::List(RadioTab::Regional)), "USA");
}

#[test]
fn a_loads_tab_as_radio_from_focus() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    my_stations(dir.path(), &MINE);
    cx.radio_tab = RadioTab::Mine;
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(names(s.list()), ["Rádio Um", "Rádio Dois", "Rádio Três"]);
    s.input(Button::Down, &mut cx);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    let Some(Command::Load {
        kind, items, start, ..
    }) = sent(&cx).last().cloned()
    else {
        panic!("no load: {:?}", sent(&cx));
    };
    assert_eq!(kind, Kind::Radio);
    assert_eq!(start, 1, "from the focus");
    let urls: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(urls, MINE.map(|m| m.1));
    assert_eq!(items[1].title.as_deref(), Some("Rádio Dois"));
    // play_station builds the same command.
    let cmd = play_station(&mut cx, s.list(), 1);
    assert_eq!(sent(&cx).last(), Some(&cmd));
    // A on the station that plays pauses it.
    cx.now_playing = Some(playing(MINE[1].1, MINE[1].0));
    s.playback(&cx);
    s.input(Button::A, &mut cx);
    assert_eq!(sent(&cx).last(), Some(&Command::Toggle));
}

#[test]
fn x_toggles_favorite_and_toasts() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    my_stations(dir.path(), &MINE);
    cx.radio_tab = RadioTab::Mine;
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    let file = cx.at(favorites::PATH);
    s.input(Button::X, &mut cx);
    assert!(cx.radio_favorites.contains(MINE[0].1));
    assert!(RadioFavorites::load(&file).contains(MINE[0].1), "saved");
    assert_eq!(cx.toast.as_ref().unwrap().text, "Adicionada às favoritas");
    s.input(Button::X, &mut cx);
    assert!(!cx.radio_favorites.contains(MINE[0].1));
    assert!(!RadioFavorites::load(&file).contains(MINE[0].1));
    assert_eq!(cx.toast.as_ref().unwrap().text, "Removida das favoritas");
    // Full: nothing added, said so.
    for i in 0..MAX_FAVORITES {
        cx.radio_favorites.toggle(&station(
            &format!("F{i}"),
            &format!("http://f.example/{i}"),
            "",
        ));
    }
    s.input(Button::X, &mut cx);
    assert!(!cx.radio_favorites.contains(MINE[0].1));
    assert_eq!(
        cx.toast.as_ref().unwrap().text,
        "A lista de favoritas está cheia"
    );
    // On the Favoritas tab the list follows at once.
    cx.radio_favorites = RadioFavorites::default();
    cx.radio_favorites
        .toggle(&station("Antena 1", "http://a1.example/", ""));
    cx.radio_favorites
        .toggle(&station("Rádio Câmara", "http://rc.example/", ""));
    s.input(Button::R, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.tab(), Tab::List(RadioTab::Favorites));
    assert_eq!(names(s.list()), ["Antena 1", "Rádio Câmara"]);
    s.input(Button::X, &mut cx);
    assert_eq!(names(s.list()), ["Rádio Câmara"]);
}

#[test]
fn y_refreshes_with_network() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let directory = Directory::new(true);
    with_directory(&mut cx, dir.path(), &directory);
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(
        names(s.list()),
        ["Estação Um", "Estação Dois", "Estação Três"]
    );
    let first = directory.lists_asked();
    assert!(first >= 1, "nothing cached: the network");
    // Opened again within the hour: the cached copy, no network.
    let mut again = RadioScreen::new(&mut cx);
    settle(&mut again, &mut cx);
    assert_eq!(again.list().len(), 3);
    assert_eq!(directory.lists_asked(), first, "fresh copy used");
    // Y asks the directory whatever the copy's age.
    again.input(Button::Y, &mut cx);
    settle(&mut again, &mut cx);
    assert_eq!(directory.lists_asked(), first + 1);
    assert_eq!(again.list().len(), 3);
}

#[test]
fn l2_r2_send_prev_next() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut s = RadioScreen::new(&mut cx);
    // Nothing of the radio loaded: nothing to step through.
    s.trigger(Trigger::L2, &mut cx);
    s.trigger(Trigger::R2, &mut cx);
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));
    cx.now_playing = Some(playing("http://a1.example/", "Antena 1"));
    s.playback(&cx);
    s.trigger(Trigger::L2, &mut cx);
    s.trigger(Trigger::R2, &mut cx);
    assert_eq!(sent(&cx), [Command::Prev, Command::Next]);
}

#[test]
fn busy_blocks_all_but_start_select() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    my_stations(dir.path(), &MINE);
    cx.radio_tab = RadioTab::Mine;
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    let mut snap = playing(MINE[0].1, MINE[0].0);
    snap.reconnect = Some(Reconnect { attempt: 2, of: 3 });
    cx.now_playing = Some(snap);
    s.playback(&cx);
    assert_eq!(s.id(), ScreenId::S11b);
    let hints: Vec<Hint> = s.hints().iter().map(|h| h.0).collect();
    assert_eq!(hints, [Hint::Start, Hint::Select]);
    for b in [Button::A, Button::B, Button::X, Button::Y, Button::Down] {
        assert!(matches!(s.input(b, &mut cx), Nav::Stay), "{b:?}");
    }
    s.trigger(Trigger::R2, &mut cx);
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));
    assert!(!cx.radio_favorites.contains(MINE[0].1));
    assert_eq!(s.focus(), 0);
    assert!(matches!(s.input(Button::Start, &mut cx), Nav::Stay));
    assert_eq!(sent(&cx), [Command::Toggle]);
    assert!(matches!(
        s.input(Button::Select, &mut cx),
        Nav::Push(ScreenId::S10e)
    ));
    // Loaded but no data yet (the first `playing` has not come): busy too.
    let mut snap = playing(MINE[0].1, MINE[0].0);
    snap.pos = 0.;
    cx.now_playing = Some(snap);
    s.playback(&cx);
    assert_eq!(s.id(), ScreenId::S11b);
    // Playing: S11a again.
    cx.now_playing = Some(playing(MINE[0].1, MINE[0].0));
    s.playback(&cx);
    assert_eq!(s.id(), ScreenId::S11a);
}

#[test]
fn stream_title_shown_on_side_card() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let s = RadioScreen::new(&mut cx);
    let mut snap = playing("http://a1.example/", "Antena 1");
    snap.stream_title = Some("Djavan · Flor de Lis".into());
    cx.now_playing = Some(snap);
    let side = s.side(&cx);
    assert_eq!(side.name, "Antena 1");
    assert_eq!(side.sub, "Djavan · Flor de Lis");
    assert!(side.live, "AO VIVO");
    assert_eq!(side.attempt, None);
    // Reconnecting: "Conectando", the attempt.
    let mut snap = playing("http://a1.example/", "Antena 1");
    snap.reconnect = Some(Reconnect { attempt: 1, of: 3 });
    cx.now_playing = Some(snap);
    let side = s.side(&cx);
    assert_eq!(side.sub, "Conectando");
    assert!(!side.live);
    assert_eq!(side.attempt.as_deref(), Some("Tentativa 1 de 3"));
}

#[test]
fn video_station_moves_to_s09f() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut s = RadioScreen::new(&mut cx);
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    let mut snap = playing("http://tv.example/live", "Rádio com vídeo");
    snap.video = Some(VideoInfo {
        codec: "h264".into(),
        w: 640,
        h: 360,
    });
    cx.now_playing = Some(snap);
    s.playback(&cx);
    assert!(s.wake_at().is_some(), "looked at again at once");
    assert!(matches!(s.poll(&mut cx), Nav::Push(ScreenId::S09f)));
    let Some(Command::Load {
        kind, items, start, ..
    }) = sent(&cx).last().cloned()
    else {
        panic!("no load: {:?}", sent(&cx));
    };
    assert_eq!(kind, Kind::Stream);
    assert_eq!(items[start].path, "http://tv.example/live");
    // Once.
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
}

#[test]
fn failure_toasts_and_keeps_list() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let directory = Directory::new(true);
    with_directory(&mut cx, dir.path(), &directory);
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.list().len(), 3);
    // The network goes: Y gives the cached copy back, said so.
    directory.up.store(false, Ordering::SeqCst);
    cx.toast = None;
    s.input(Button::Y, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.list().len(), 3, "the list stays");
    assert!(!s.failed());
    assert_eq!(cx.toast.as_ref().unwrap().text, "Usando cache");
    // A station that does not play: a toast, the screen and list stay.
    let mut stack = Stack::new(Box::new(s));
    cx.daemon.feed(Event::Error {
        message: "http://x: 404".into(),
    });
    cx.daemon.feed(Event::Ended);
    follow_daemon(&mut stack, &mut cx);
    assert_eq!(stack.top_id(), ScreenId::S11a);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Não foi possível tocar");
}

#[test]
fn nothing_cached_offline_offers_retry() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let directory = Directory::new(false);
    with_directory(&mut cx, dir.path(), &directory);
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert!(s.list().is_empty());
    assert!(s.failed(), "a clear empty state");
    assert!(s
        .hints()
        .iter()
        .any(|h| *h == (Hint::Y, "player.hint.retry")));
    directory.up.store(true, Ordering::SeqCst);
    s.input(Button::Y, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.list().len(), 3);
    assert!(!s.failed());
}

#[test]
fn search_tab_filters_loaded_lists() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    my_stations(
        dir.path(),
        &[
            ("Rádio MPB Brasil", "http://mpb.example/"),
            ("Rádio Câmara", "http://rc.example/"),
        ],
    );
    cx.radio_favorites
        .toggle(&station("MPB FM", "http://mpbfm.example/", "mpb"));
    cx.radio_favorites
        .toggle(&station("Antena 1", "http://a1.example/", ""));
    assert_eq!(screens::build(ScreenId::S11c, &mut cx).id(), ScreenId::S11c);
    let search = |cx: &mut Cx, query: &str| {
        cx.pending = Some(Open::Search {
            from: ScreenId::S11a,
            query: query.into(),
        });
        RadioScreen::new(cx)
    };
    let mut s = search(&mut cx, "mpb");
    settle(&mut s, &mut cx);
    assert_eq!(s.tab(), Tab::Search);
    assert_eq!(s.query(), "mpb");
    assert_eq!(names(s.list()), ["Rádio MPB Brasil", "MPB FM"]);
    // Accents and case folded.
    let mut s = search(&mut cx, "radio camara");
    settle(&mut s, &mut cx);
    assert_eq!(names(s.list()), ["Rádio Câmara"]);
    // Up from the keyboard's top row reaches the results; A plays them.
    let mut s = search(&mut cx, "mpb");
    settle(&mut s, &mut cx);
    s.input(Button::Up, &mut cx);
    s.input(Button::Right, &mut cx);
    s.input(Button::A, &mut cx);
    let Some(Command::Load {
        kind, items, start, ..
    }) = sent(&cx).last().cloned()
    else {
        panic!("no load: {:?}", sent(&cx));
    };
    assert_eq!(kind, Kind::Radio);
    assert_eq!(items.len(), 2);
    assert_eq!(items[start].path, "http://mpbfm.example/");
    // R1 clears.
    s.input(Button::R, &mut cx);
    assert_eq!(s.query(), "");
    assert!(s.list().is_empty());
}

#[test]
fn s10e_rows_follow_the_mockup() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut s = Options::new(Section::Radio);
    assert_eq!(s.id(), ScreenId::S10e);
    assert_eq!(ScreenId::parse("s10e"), Some(ScreenId::S10e));
    assert_eq!(ScreenId::S10e.slug(), "s10e-opcoes-radio");
    assert!(screens::REGISTERED.contains(&ScreenId::S10e));
    let labels: Vec<String> = s.rows().iter().map(|o| cx.t(Options::label(*o))).collect();
    // docs/arch-player/maquetes/screens/media.js, s10e-opcoes-radio.
    assert_eq!(
        labels,
        [
            "Favoritar estação atual",
            "Categoria",
            "Atualizar estações",
            "Apagar tela (modo bolso)",
            "Brilho da tela",
            "Protetor de tela",
            "Timer de sono",
            "Termos de uso",
            "Configurações gerais",
        ]
    );
    // Categoria steps over the seven tabs.
    assert_eq!(s.value_of(&cx, Opt::RadioCategory), "Brasil");
    s.input(Button::Down, &mut cx);
    assert_eq!(s.focused(), Opt::RadioCategory);
    s.input(Button::Right, &mut cx);
    assert_eq!(cx.radio_tab, RadioTab::Top);
    assert_eq!(s.value_of(&cx, Opt::RadioCategory), "Top");
    s.input(Button::Left, &mut cx);
    s.input(Button::Left, &mut cx);
    assert_eq!(cx.radio_tab, RadioTab::Favorites, "wraps");
    // The radio screen under it follows.
    let mut radio = RadioScreen::new(&mut cx);
    assert_eq!(radio.tab(), Tab::List(RadioTab::Favorites));
    cx.radio_tab = RadioTab::Mine;
    radio.touch();
    let _ = radio.poll(&mut cx);
    assert_eq!(radio.tab(), Tab::List(RadioTab::Mine));
    // Favoritar estação atual: what plays.
    s.input(Button::Up, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Nenhuma estação tocando");
    cx.now_playing = Some(playing("http://a1.example/", "Antena 1"));
    s.input(Button::A, &mut cx);
    assert!(cx.radio_favorites.contains("http://a1.example/"));
    assert_eq!(cx.toast.as_ref().unwrap().text, "Adicionada às favoritas");
    // Atualizar estações: back to the radio, which asks the network again.
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    assert_eq!(s.focused(), Opt::RadioRefresh);
    // Options over the radio (the stack says what is under it).
    cx.under = Some(ScreenId::S11a);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Pop));
    assert!(cx.radio_reload);
}

/// RELATORIO4 bug 2 ("Atualizar estações" has the same design): Options
/// opened from the home has no radio under it; the row opens the radio in
/// Options' place, which asks the directory again, and leaves no request
/// behind for a later radio.
#[test]
fn radio_refresh_from_the_home_opens_the_radio() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs.notice_radio = NOTICE_VERSION;
    let mut build = |id, cx: &mut Cx| screens::build(id, cx);
    let mut stack = stack_on(ScreenId::S06a, &mut cx);
    stack.apply(Nav::Push(ScreenId::S10e), &mut cx, &mut build);
    let mut s = Options::new(Section::Radio);
    while s.focused() != Opt::RadioRefresh {
        s.input(Button::Down, &mut cx);
        stack.input(Button::Down, &mut cx, &mut build);
    }
    assert!(stack.input(Button::A, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S11a);
    assert_eq!(stack.depth(), 2);
    assert!(!cx.radio_reload, "the new radio screen took the request");
}

#[test]
fn s21_radio_list_counts_stations_and_plays_as_radio() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let lists = cx.at(archr_player::playlists::DIR);
    std::fs::create_dir_all(&lists).unwrap();
    std::fs::write(
        lists.join("Rádios do Brasil.m3u"),
        "#EXTM3U\n#EXTINF:-1,Antena 1\nhttp://a1.example/\n\n#EXTINF:-1,Rádio Câmara\nhttps://rc.example/live\n",
    )
    .unwrap();
    // A list with a song in it is not a radio list.
    std::fs::write(lists.join("Misto.m3u"), "http://a1.example/\nsong.mp3\n").unwrap();
    let mut s = Playlists::new(&mut cx);
    let subs = s.subtitles(&cx);
    let at = s
        .lists()
        .iter()
        .position(|p| p.ends_with("Rádios do Brasil.m3u"))
        .unwrap();
    assert_eq!(subs[at], "2 estações");
    assert_ne!(subs[1 - at], "1 estação");
    let mut stack = Stack::new(Box::new(s));
    if at == 1 {
        stack.input(Button::Down, &mut cx, &mut |id, cx| screens::build(id, cx));
    }
    stack.input(Button::A, &mut cx, &mut |id, cx| screens::build(id, cx));
    let Some(Command::Load {
        kind, items, start, ..
    }) = sent(&cx)
        .iter()
        .rev()
        .find(|c| matches!(c, Command::Load { .. }))
        .cloned()
    else {
        panic!("no load: {:?}", sent(&cx));
    };
    assert_eq!(kind, Kind::Radio);
    assert_eq!(start, 0);
    let urls: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(urls, ["http://a1.example/", "https://rc.example/live"]);
    assert_eq!(items[1].title.as_deref(), Some("Rádio Câmara"));
    assert_eq!(stack.top_id(), ScreenId::S11a, "the radio screen");
}

#[test]
fn notice_asked_before_first_radio() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs.notice_radio = 0;
    let press = |stack: &mut Stack, cx: &mut Cx, b: Button| {
        stack.input(b, cx, &mut |id, cx| screens::build(id, cx))
    };
    // The home's Rádio Online card: the notice, then the radio.
    let mut stack = stack_on(ScreenId::S06a, &mut cx);
    let at = CARDS.iter().position(|c| *c == Card::Radio).unwrap();
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Right);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03a);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S11a);
    assert_eq!(stack.depth(), 2);
    // A radio list of S21 before the notice was accepted: the notice,
    // nothing played.
    cx.prefs.notice_radio = 0;
    let lists = cx.at(archr_player::playlists::DIR);
    std::fs::create_dir_all(&lists).unwrap();
    std::fs::write(lists.join("Rádios.m3u"), "http://a1.example/\n").unwrap();
    let mut stack = Stack::new(screens::build(ScreenId::S21, &mut cx));
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03a);
    assert!(!sent(&cx).iter().any(|c| matches!(c, Command::Load { .. })));
}

#[test]
fn resume_radio_opens_the_radio_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let resume = dir.path().join("storage/.config/arch-player/resume.json");
    let mut store = archr_playerd::resume::ResumeStore::load(&resume);
    let item = Item {
        path: "http://a1.example/".into(),
        title: Some("Antena 1".into()),
        artist: None,
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    };
    store.record(&item, Kind::Radio, 0., None);
    store.save().unwrap();
    let mut s = Options::new(Section::Music);
    for _ in 0..s.rows().len() {
        if s.focused() == Opt::Resume {
            break;
        }
        s.input(Button::Down, &mut cx);
    }
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S11a)
    ));
    let Some(Command::Load { kind, items, .. }) = sent(&cx).last().cloned() else {
        panic!("no load: {:?}", sent(&cx));
    };
    assert_eq!(kind, Kind::Radio);
    assert_eq!(items[0].path, "http://a1.example/");
}

/// The mini-player's Radio panel (s24b) follows what this screen holds:
/// the lists as they come, and a favourite as X makes it.
#[test]
fn screen_writes_the_mini_player_panel() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    my_stations(dir.path(), &MINE);
    cx.radio_tab = RadioTab::Mine;
    let panel = cx
        .at("/storage/.config/arch-player")
        .join(archr_player::radio::PANEL_FILE);
    assert!(!panel.exists());
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    let read = |p: &Path| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(p).expect("panel written")).unwrap()
    };
    let json = read(&panel);
    let names: Vec<&str> = json["stations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Rádio Um", "Rádio Dois", "Rádio Três"]);
    assert_eq!(json["stations"][0]["mine"], true);
    assert_eq!(json["stations"][0]["fav"], false);
    s.input(Button::X, &mut cx);
    assert_eq!(
        read(&panel)["stations"][0]["fav"],
        true,
        "X marks it at once"
    );
}

/// The focus moves freely while a station plays: state updates (a new
/// stream title every few seconds) no longer pull it back to the station
/// that plays; only a change of station (L2/R2) moves it (owner,
/// 2026-12-11).
#[test]
fn focus_stays_where_the_user_put_it_while_a_station_plays() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    my_stations(dir.path(), &MINE);
    cx.radio_tab = RadioTab::Mine;
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    cx.now_playing = Some(playing(MINE[0].1, MINE[0].0));
    s.playback(&cx);
    assert_eq!(s.focus(), 0);
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    assert_eq!(s.focus(), 2);
    // A new title from the same station: the focus stays.
    let mut snap = playing(MINE[0].1, MINE[0].0);
    snap.stream_title = Some("Artist - Song".into());
    cx.now_playing = Some(snap);
    s.playback(&cx);
    assert_eq!(s.focus(), 2, "a state update pulled the focus back");
    // L2/R2 moved the radio to the next station: the focus follows.
    cx.now_playing = Some(playing(MINE[1].1, MINE[1].0));
    s.playback(&cx);
    assert_eq!(s.focus(), 1);
}

/// A on the station that plays stops it, so the footer says so there;
/// elsewhere (or while it is paused) A still says Tocar (owner, 2026-12-11).
#[test]
fn a_says_stop_on_the_station_that_plays() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    my_stations(dir.path(), &MINE);
    cx.radio_tab = RadioTab::Mine;
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    let a = |s: &RadioScreen| {
        s.hints()
            .iter()
            .find(|(h, _)| *h == Hint::A)
            .map(|(_, k)| *k)
    };
    assert_eq!(a(&s), Some("player.hint.play"));
    cx.now_playing = Some(playing(MINE[0].1, MINE[0].0));
    s.playback(&cx);
    assert_eq!(
        a(&s),
        Some("player.hint.stop"),
        "focus on the station that plays"
    );
    s.input(Button::Down, &mut cx);
    assert_eq!(a(&s), Some("player.hint.play"), "another station");
    s.input(Button::Up, &mut cx);
    let mut paused = playing(MINE[0].1, MINE[0].0);
    paused.playing = false;
    cx.now_playing = Some(paused);
    s.playback(&cx);
    assert_eq!(a(&s), Some("player.hint.play"), "paused: A plays it again");
}

/// A list dropped into `roms/radios` while Minhas is open shows without Y:
/// the folder's mtime is looked at about once a second (walk on the .10,
/// step 28).
#[test]
fn mine_lists_again_when_its_folder_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    my_stations(dir.path(), &MINE);
    cx.radio_tab = RadioTab::Mine;
    let mut s = RadioScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.list().len(), 3);
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(
        dir.path().join("storage/roms/radios/nova.m3u"),
        "#EXTM3U\n#EXTINF:-1,Rádio Nova\nhttp://radio.example/nova\n",
    )
    .unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && s.list().len() < 4 {
        let _ = s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        names(s.list()).contains(&"Rádio Nova"),
        "{:?}",
        names(s.list())
    );
}
