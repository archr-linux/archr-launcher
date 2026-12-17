//! IPTV's screens (S12a groups, S12b channels with now and next, S12c the
//! guide, S12f the user's lists, S12g the address keyboard, S12k the
//! search), live channel changes in S09f and Options › IPTV (S10d),
//! driven with buttons against a daemon link that records what it would
//! send (F017, F078, F092-F099). A fake `Http` stands for iptv-org and the
//! guide: nothing here goes online.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::iptv::epg::EPG_BR_URLS;
use archr_player::iptv::{Channel, Source};
use archr_player::nav::{Button, Nav, Screen, ScreenId, Stack};
use archr_player::net::Net;
use archr_player::screens::home::{Card, CARDS};
use archr_player::screens::iptv::{
    clock, tab_label, watch, IptvRequest, IptvScreen, IptvTab, Spacing, Tab, View, NOW_NEXT_GAP,
    TABS,
};
use archr_player::screens::notices::NOTICE_VERSION;
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::video::VideoScreen;
use archr_player::screens::{self, stack_on, Open};
use archr_player_proto::{Command, Item, Kind, Snapshot};
use archr_scraper::{Http, NetError, Response};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 2026-12-08 at `h:m` in São Paulo (-03:00), as tests/epg.rs.
fn sp(h: u64, m: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_796_688_000 + (h + 3) * 3600 + m * 60)
}

/// The built-in list of these tests: two groups and an adult channel.
const BUILTIN: &str = "#EXTM3U\n\
#EXTINF:-1 group-title=\"Legislativo\",TV Câmara\n\
https://tv.example/camara.m3u8\n\
#EXTINF:-1 tvg-id=\"TVCultura.br\" group-title=\"Notícias\",TV Cultura\n\
https://tv.example/cultura.m3u8\n\
#EXTINF:-1 group-title=\"Notícias\",France 24\n\
https://tv.example/f24.m3u8\n\
#EXTINF:-1 group-title=\"Notícias\",DW English\n\
https://tv.example/dw.m3u8\n\
#EXTINF:-1 group-title=\"XXX\",Adulto Um\n\
https://tv.example/adulto.m3u8\n";

/// iptv-org's lists: one more channel and an adult one.
const ORG: &str = "#EXTM3U\n\
#EXTINF:-1 group-title=\"Internacional\",Org News\n\
https://org.example/news.m3u8\n\
#EXTINF:-1 group-title=\"Movies;XXX\",Org Adult\n\
https://org.example/adult.m3u8\n";

/// iptv-org and KPlayer's first guide (tests/fixtures/iptv/guide.xml),
/// while up; every URL asked is kept.
struct Remote {
    up: AtomicBool,
    asked: Mutex<Vec<String>>,
}

impl Remote {
    fn new() -> Arc<Self> {
        Arc::new(Remote {
            up: AtomicBool::new(true),
            asked: Mutex::new(Vec::new()),
        })
    }
    fn asked(&self, part: &str) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|u| u.contains(part))
            .count()
    }
}

impl Http for Remote {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push(url.to_owned());
        if !self.up.load(Ordering::SeqCst) {
            return Err(NetError::Failed);
        }
        let body = if url.contains("iptv-org.github.io") {
            ORG.as_bytes().to_vec()
        } else if url == EPG_BR_URLS[0] || url.ends_with("guide.xml") {
            std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/iptv/guide.xml"),
            )
            .unwrap()
        } else {
            return Err(NetError::Failed);
        };
        Ok(Response { status: 200, body })
    }
}

/// A fixture context whose files go to a temp dir (the built-in list in
/// it), the IPTV notice accepted, the daemon recorded, 14:32 in São Paulo.
fn cx_in(dir: &Path, remote: &Arc<Remote>) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.daemon = DaemonLink::recording();
    cx.prefs.notice_iptv = NOTICE_VERSION;
    cx.iptv_now = Some(sp(14, 32));
    let builtin = cx.at(archr_player::iptv::sources::BUILTIN_PATH);
    std::fs::create_dir_all(builtin.parent().unwrap()).unwrap();
    std::fs::write(&builtin, BUILTIN).unwrap();
    let http: Arc<dyn Http> = remote.clone();
    cx.net = Arc::new(Net::new(http, dir.join("cache"), 1 << 22));
    cx
}

/// Polls `s` until its lists and guide stop loading (at most 5 s).
fn settle(s: &mut IptvScreen, cx: &mut Cx) {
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

fn names(list: &[Channel]) -> Vec<&str> {
    list.iter().map(|c| c.name.as_str()).collect()
}

fn sent(cx: &Cx) -> Vec<Command> {
    cx.daemon.sent().to_vec()
}

fn last_load(cx: &Cx) -> (Kind, Vec<Item>, usize) {
    match sent(cx)
        .iter()
        .rev()
        .find(|c| matches!(c, Command::Load { .. }))
    {
        Some(Command::Load {
            kind, items, start, ..
        }) => (*kind, items.clone(), *start),
        _ => panic!("no load: {:?}", sent(cx)),
    }
}

/// The screen settled with the group `label` open (S12b).
fn open_group(s: &mut IptvScreen, cx: &mut Cx, label: &str) {
    let at = s
        .groups()
        .iter()
        .position(|g| g.label == label)
        .unwrap_or_else(|| panic!("no group {label}: {:?}", s.groups()));
    for _ in 0..at {
        s.input(Button::Down, cx);
    }
    assert!(matches!(s.input(Button::A, cx), Nav::Stay));
    assert_eq!(s.view(), View::Items);
}

#[test]
fn tabs_in_mockup_order_search_last() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    // online.js, IPTV_TABS.
    assert_eq!(
        TABS,
        [
            Tab::Source(IptvTab::Channels),
            Tab::Source(IptvTab::Movies),
            Tab::Source(IptvTab::Series),
            Tab::Source(IptvTab::Mine),
            Tab::Source(IptvTab::Adult),
            Tab::Search,
        ]
    );
    let labels: Vec<String> = TABS.iter().map(|t| tab_label(&cx, *t)).collect();
    assert_eq!(
        labels,
        ["Canais", "Filmes", "Séries", "Minhas listas", "+18", ""]
    );
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12a);
    assert!(screens::REGISTERED.contains(&ScreenId::S12a));
    // R1 and Right step forward, L1 and Left back (`iptv`: LR Fonte);
    // on Filmes and Séries Left/Right move inside (their categories,
    // their shelf), L1/R1 still change the tab.
    s.input(Button::R, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Movies));
    s.input(Button::Right, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Movies));
    s.input(Button::R, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Series));
    s.input(Button::R, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Mine));
    assert_eq!(s.id(), ScreenId::S12f);
    s.input(Button::Left, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Series));
    s.input(Button::L, &mut cx);
    s.input(Button::L, &mut cx);
    assert_eq!(s.tab(), Tab::Source(IptvTab::Channels));
    s.input(Button::L, &mut cx);
    assert_eq!(s.tab(), Tab::Search, "L1 on the first tab wraps");
    assert_eq!(s.id(), ScreenId::S12k);
    // B on the search goes back to the tab it came from.
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Stay));
    assert_eq!(s.tab(), Tab::Source(IptvTab::Channels));
    // The tab is what Options › IPTV's Fonte shows.
    s.input(Button::R, &mut cx);
    assert_eq!(cx.iptv_tab, IptvTab::Movies);
    // B on a source tab leaves IPTV.
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
}

#[test]
fn group_opens_channels_with_now_next() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    // F092: the group-titles by size, then Todos (no favourite yet;
    // iptv-org's channels make Mundial).
    let labels: Vec<&str> = s.groups().iter().map(|g| g.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Notícias",
            "Internacional",
            "Legislativo",
            "Mundial",
            "Todos"
        ]
    );
    assert_eq!(s.group_name(&cx, &s.groups()[4]), "Todos");
    open_group(&mut s, &mut cx, "Notícias");
    assert_eq!(s.id(), ScreenId::S12b);
    assert_eq!(names(s.items()), ["TV Cultura", "France 24", "DW English"]);
    // TV Cultura's now and next (guide.xml at 14:32).
    let (now, next) = s.now_next(&cx, &s.items()[0]);
    assert_eq!(now.map(|p| p.title.as_str()), Some("Cartão Verde"));
    assert_eq!(next.map(|p| p.title.as_str()), Some("Roda Viva"));
    // The preview card is looked up for the focused channel.
    let preview = s.preview().expect("the preview's now and next");
    assert_eq!(preview.url, "https://tv.example/cultura.m3u8");
    assert_eq!(
        preview.now.as_ref().map(|p| p.title.as_str()),
        Some("Cartão Verde")
    );
    // A channel the guide does not have: nothing now.
    let (now, _) = s.now_next(&cx, &s.items()[2]);
    assert!(now.is_none());
    // B back to the groups.
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Stay));
    assert_eq!(s.view(), View::Groups);
}

#[test]
fn now_next_lookups_spaced_350ms() {
    assert!(NOW_NEXT_GAP >= Duration::from_millis(350));
    let mut gap = Spacing::new(NOW_NEXT_GAP);
    let t0 = Instant::now();
    assert!(gap.ready(t0), "the first lookup at once");
    assert!(!gap.ready(t0 + Duration::from_millis(100)));
    assert!(!gap.ready(t0 + Duration::from_millis(349)));
    assert!(gap.ready(t0 + NOW_NEXT_GAP));
    assert!(!gap.ready(t0 + NOW_NEXT_GAP + Duration::from_millis(1)));
    // The screen: the preview follows the focus only after the gap.
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    open_group(&mut s, &mut cx, "Notícias");
    let _ = s.poll(&mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    let _ = s.poll(&mut cx);
    assert_eq!(
        s.preview().map(|p| p.url.as_str()),
        Some("https://tv.example/cultura.m3u8"),
        "two quick moves: no new lookup yet"
    );
    std::thread::sleep(NOW_NEXT_GAP);
    let _ = s.poll(&mut cx);
    assert_eq!(
        s.preview().map(|p| p.url.as_str()),
        Some("https://tv.example/dw.m3u8")
    );
}

#[test]
fn times_in_console_time_zone() {
    let t = sp(14, 0);
    let unix = t.duration_since(UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(clock(t), archr_ui::status::local_clock(unix, false));
}

#[test]
fn a_watches_as_owned_stream_and_opens_s09f() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    open_group(&mut s, &mut cx, "Notícias");
    s.input(Button::Down, &mut cx);
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S09f)
    ));
    let (kind, items, start) = last_load(&cx);
    assert_eq!(kind, Kind::Stream, "owned: it stops when the app goes");
    assert_eq!(start, 1, "from the focus");
    // Live: a clean end of the channel is tried again, never the next.
    assert!(
        sent(&cx)
            .iter()
            .any(|c| matches!(c, Command::Load { live: true, .. })),
        "{:?}",
        sent(&cx)
    );
    let urls: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://tv.example/cultura.m3u8",
            "https://tv.example/f24.m3u8",
            "https://tv.example/dw.m3u8"
        ]
    );
    assert_eq!(items[0].title.as_deref(), Some("TV Cultura"));
    // What S09f says under the name: now, and its hours.
    assert_eq!(items[0].artist.as_deref(), Some("Agora: Cartão Verde"));
    assert_eq!(
        items[0].album.as_deref(),
        Some(format!("{} – {}", clock(sp(14, 0)), clock(sp(15, 0))).as_str())
    );
    // The channels S09f steps through.
    assert_eq!(
        names(&cx.iptv_live),
        ["TV Cultura", "France 24", "DW English"]
    );
    // watch builds the same command.
    let chs = s.items().to_vec();
    let cmd = watch(&mut cx, &chs, 1);
    assert_eq!(sent(&cx).last(), Some(&cmd));
}

/// A live channel playing `url` (a stream with no length).
fn live(url: &str, name: &str) -> Snapshot {
    Snapshot {
        kind: Some(Kind::Stream),
        playing: true,
        queue_len: 3,
        item: Some(Item {
            path: url.into(),
            title: Some(name.into()),
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        }),
        pos: 30.,
        ..Snapshot::default()
    }
}

#[test]
fn l1r1_in_s09f_moves_channel() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    open_group(&mut s, &mut cx, "Notícias");
    s.input(Button::A, &mut cx);
    cx.now_playing = Some(live("https://tv.example/cultura.m3u8", "TV Cultura"));
    let mut v = VideoScreen::new(&mut cx, ScreenId::S09f);
    assert_eq!(v.id(), ScreenId::S09f);
    // R1: the next channel of the group.
    v.input(Button::R, &mut cx);
    let (kind, items, start) = last_load(&cx);
    assert_eq!((kind, start, items.len()), (Kind::Stream, 1, 3));
    // L1 on the first channel wraps to the last (F078).
    v.input(Button::L, &mut cx);
    let (_, items, start) = last_load(&cx);
    assert_eq!(items[start].path, "https://tv.example/dw.m3u8");
    // The header shows the channel's logo.
    assert_eq!(
        v.channel(&cx).map(|c| c.name.clone()).as_deref(),
        Some("TV Cultura")
    );
}

#[test]
fn x_pins_favorite_at_top() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    open_group(&mut s, &mut cx, "Notícias");
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::X, &mut cx);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Adicionado aos favoritos");
    assert!(cx.iptv_favorites.contains("https://tv.example/dw.m3u8"));
    // F098: pinned at the top, the focus on it.
    assert_eq!(names(s.items()), ["DW English", "TV Cultura", "France 24"]);
    assert_eq!(s.focus(), 0);
    // Saved, KPlayer's file.
    let file = cx.at(archr_player::iptv::favorites::PATH);
    assert!(std::fs::read_to_string(file)
        .unwrap()
        .contains("https://tv.example/dw.m3u8"));
    // The groups now start with Favoritos.
    s.input(Button::B, &mut cx);
    assert_eq!(s.groups()[0].key, archr_player::iptv::GROUP_FAVORITES);
    assert_eq!(s.group_name(&cx, &s.groups()[0]), "Favoritos");
    // X again takes it out.
    open_group(&mut s, &mut cx, "Notícias");
    s.input(Button::X, &mut cx);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Removido dos favoritos");
    assert!(!cx.iptv_favorites.contains("https://tv.example/dw.m3u8"));
}

#[test]
fn y_refreshes_lists_and_guide() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    let (lists, guides) = (remote.asked("iptv-org"), remote.asked(EPG_BR_URLS[0]));
    assert_eq!(lists, 2, "the country and the language lists");
    assert_eq!(guides, 1);
    open_group(&mut s, &mut cx, "Notícias");
    // Within their TTL, a new screen asks nothing.
    let mut again = IptvScreen::new(&mut cx);
    settle(&mut again, &mut cx);
    assert_eq!(remote.asked("iptv-org"), lists);
    assert_eq!(remote.asked(EPG_BR_URLS[0]), guides);
    // Y forces the network for both.
    s.input(Button::Y, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(remote.asked("iptv-org"), lists + 2);
    assert_eq!(remote.asked(EPG_BR_URLS[0]), guides + 1);
    assert_eq!(s.view(), View::Items, "the view stays");
    // Offline: the kept copies stay, a toast says so.
    remote.up.store(false, Ordering::SeqCst);
    s.input(Button::Y, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(names(s.items()), ["TV Cultura", "France 24", "DW English"]);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Usando cache");
}

#[test]
fn guide_moves_by_channel_and_programme() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    open_group(&mut s, &mut cx, "Todos");
    let at = s
        .items()
        .iter()
        .position(|c| c.name == "TV Cultura")
        .unwrap();
    for _ in 0..at {
        s.input(Button::Down, &mut cx);
    }
    // Right on a channel opens the guide at it (decision 8).
    s.input(Button::Right, &mut cx);
    assert_eq!(s.view(), View::Guide);
    assert_eq!(s.id(), ScreenId::S12c);
    assert_eq!(s.guide_focus(), (at, 0));
    assert_eq!(
        s.guide_programme(&cx).map(|p| p.title),
        Some("Cartão Verde".to_owned()),
        "the programme on now"
    );
    // Right: the next programme; Left back.
    s.input(Button::Right, &mut cx);
    assert_eq!(
        s.guide_programme(&cx).map(|p| p.title),
        Some("Roda Viva".to_owned())
    );
    s.input(Button::Left, &mut cx);
    assert_eq!(s.guide_focus(), (at, 0));
    // Up/Down: the channel.
    s.input(Button::Up, &mut cx);
    assert_eq!(s.guide_focus().0, at - 1);
    s.input(Button::Down, &mut cx);
    // A watches the channel of the row.
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S09f)
    ));
    let (kind, items, start) = last_load(&cx);
    assert_eq!(kind, Kind::Stream);
    assert_eq!(items[start].path, "https://tv.example/cultura.m3u8");
    // B back to the channels, the focus kept.
    s.input(Button::B, &mut cx);
    assert_eq!(s.view(), View::Items);
    assert_eq!(s.focus(), at);
}

#[test]
fn user_tab_first_row_adds_url() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let user = cx.at(archr_player::iptv::user::USER_DIR);
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(
        user.join("Lista da família.m3u"),
        "#EXTM3U url-tvg=\"http://192.168.1.5/guide.xml\"\n#EXTINF:-1,Canal da Casa\nhttp://192.168.1.5/casa.m3u8\n",
    )
    .unwrap();
    cx.iptv_tab = IptvTab::Mine;
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12f);
    assert_eq!(s.view(), View::Lists);
    let rows = s.list_rows(&cx);
    assert_eq!(rows[0].0, "Adicionar endereço");
    assert_eq!(rows[1].0, "Lista da família.m3u");
    assert_eq!(rows[1].1, "/storage/roms/iptv · 1 canal");
    // The list's own guide (url-tvg) is read through the user's client.
    assert_eq!(remote.asked("192.168.1.5/guide.xml"), 1);
    // A on a list opens its channels.
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.view(), View::Items);
    assert_eq!(names(s.items()), ["Canal da Casa"]);
    s.input(Button::B, &mut cx);
    assert_eq!(s.view(), View::Lists);
    // A on the first row opens the address keyboard (S12g).
    s.input(Button::Up, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.view(), View::Url);
    assert_eq!(s.id(), ScreenId::S12g);
    // B leaves it.
    s.input(Button::B, &mut cx);
    assert_eq!(s.view(), View::Lists);
}

#[test]
fn url_keyboard_saves_with_start() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    cx.iptv_tab = IptvTab::Mine;
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.view(), View::Url);
    // "https://" on the top row alone is refused.
    s.input(Button::A, &mut cx);
    assert_eq!(s.url_text(), "https://");
    s.input(Button::Start, &mut cx);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Endereço inválido");
    assert_eq!(s.view(), View::Url);
    // w (two rows down keeps the column nearest), then .m3u (row 0).
    for b in [
        Button::Down,
        Button::Down,
        Button::A,
        Button::Up,
        Button::Up,
    ] {
        s.input(b, &mut cx);
    }
    for _ in 0..3 {
        s.input(Button::Right, &mut cx);
    }
    s.input(Button::A, &mut cx);
    assert_eq!(s.url_text(), "https://w.m3u");
    // X erases one character; A on .m3u again puts the ending back.
    s.input(Button::X, &mut cx);
    assert_eq!(s.url_text(), "https://w.m3");
    for _ in 0..3 {
        s.input(Button::X, &mut cx);
    }
    s.input(Button::A, &mut cx);
    assert_eq!(s.url_text(), "https://w.m3u");
    s.input(Button::Start, &mut cx);
    assert_eq!(cx.toast.as_ref().unwrap().text, "Lista adicionada");
    assert_eq!(s.view(), View::Lists);
    let saved = std::fs::read_to_string(
        cx.at(archr_player::iptv::user::USER_DIR)
            .join(archr_player::iptv::user::PLAYLISTS),
    )
    .unwrap();
    assert!(saved.contains("https://w.m3u"), "{saved}");
    settle(&mut s, &mut cx);
    let rows = s.list_rows(&cx);
    assert_eq!(rows.len(), 2, "the new address is listed: {rows:?}");
}

#[test]
fn search_finds_channels_by_folded_name() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    cx.pending = Some(Open::Search {
        from: ScreenId::S12a,
        query: "camara".into(),
    });
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S12k);
    assert_eq!(names(s.results()), ["TV Câmara"], "accents folded");
    // The keyboard: R1 clears, typing filters again.
    s.input(Button::R, &mut cx);
    assert_eq!(s.query(), "");
    assert!(s.results().is_empty());
    // F099: at most 63 characters.
    let mut long = IptvScreen::new(&mut cx);
    long.set_query(&cx, &"a".repeat(80));
    assert_eq!(long.query().chars().count(), 63);
    // Up from the keyboard's top row into the results; A watches.
    s.set_query(&cx, "news");
    assert_eq!(names(s.results()), ["Org News"]);
    s.input(Button::Up, &mut cx);
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S09f)
    ));
    let (kind, items, start) = last_load(&cx);
    assert_eq!(
        (kind, items[start].path.as_str()),
        (Kind::Stream, "https://org.example/news.m3u8")
    );
}

#[test]
fn adult_channels_never_listed_while_locked() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    let adult = |c: &Channel| c.name.starts_with("Adulto") || c.name == "Org Adult";
    assert!(!s
        .groups()
        .iter()
        .any(|g| g.label == "XXX" || g.label.contains("XXX")));
    open_group(&mut s, &mut cx, "Todos");
    assert!(!s.items().iter().any(adult), "{:?}", names(s.items()));
    assert_eq!(s.items().len(), 5);
    s.set_tab(&mut cx, Tab::Search);
    for q in ["adult", "xxx", "um"] {
        s.set_query(&cx, q);
        assert!(!s.results().iter().any(adult), "{q}");
    }
    // The +18 tab is locked (S12h): nothing of it is listed; A starts
    // the gate (the consent, S03c; tests/adult_gate.rs).
    s.set_tab(&mut cx, Tab::Source(IptvTab::Adult));
    assert!(s.items().is_empty());
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S03c)
    ));
    // A favourite of an adult channel shows nowhere.
    cx.iptv_favorites.toggle("https://tv.example/adulto.m3u8");
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert_ne!(s.groups()[0].key, archr_player::iptv::GROUP_FAVORITES);
    assert!(!cx.iptv_live.iter().any(adult));
}

#[test]
fn s10d_rows_follow_the_mockup() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = Options::new(Section::Iptv);
    assert_eq!(s.id(), ScreenId::S10d);
    assert_eq!(ScreenId::parse("s10d"), Some(ScreenId::S10d));
    assert_eq!(ScreenId::S10d.slug(), "s10d-opcoes-iptv");
    assert!(screens::REGISTERED.contains(&ScreenId::S10d));
    let labels: Vec<String> = s.rows().iter().map(|o| cx.t(Options::label(*o))).collect();
    // docs/arch-player/maquetes/screens/media.js, s10d-opcoes-iptv.
    assert_eq!(
        labels,
        [
            "Pesquisar canais",
            "Limpar pesquisa",
            "Fonte",
            "Atualizar listas e guia",
            "Adicionar lista M3U",
            "Seção +18",
            "PIN da seção +18",
            "Termos de uso",
            "Configurações gerais",
        ]
    );
    assert_eq!(s.value_of(&cx, Opt::AdultSection), "Bloqueada");
    // Fonte steps over the five sources.
    assert_eq!(s.value_of(&cx, Opt::IptvSource), "Canais");
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    assert_eq!(s.focused(), Opt::IptvSource);
    s.input(Button::Right, &mut cx);
    assert_eq!(cx.iptv_tab, IptvTab::Movies);
    s.input(Button::Left, &mut cx);
    s.input(Button::Left, &mut cx);
    assert_eq!(cx.iptv_tab, IptvTab::Adult, "wraps");
    // The IPTV screen under it follows.
    cx.iptv_tab = IptvTab::Mine;
    let mut iptv = IptvScreen::new(&mut cx);
    // Options over IPTV (the stack says what is under it).
    cx.under = Some(ScreenId::S12a);
    cx.iptv_tab = IptvTab::Channels;
    let _ = iptv.poll(&mut cx);
    assert_eq!(iptv.tab(), Tab::Source(IptvTab::Channels));
    // Atualizar listas e guia: back to IPTV, which asks again.
    s.input(Button::Down, &mut cx);
    assert_eq!(s.focused(), Opt::IptvRefresh);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Pop));
    assert_eq!(cx.iptv_request, Some(IptvRequest::Refresh));
    // Adicionar lista M3U: back to IPTV, on the address keyboard.
    s.input(Button::Down, &mut cx);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Pop));
    assert_eq!(cx.iptv_request, Some(IptvRequest::AddList));
    let _ = iptv.poll(&mut cx);
    assert_eq!(iptv.view(), View::Url);
    assert_eq!(cx.iptv_request, None);
    // Pesquisar canais: the search tab.
    s.input(Button::Up, &mut cx);
    s.input(Button::Up, &mut cx);
    s.input(Button::Up, &mut cx);
    s.input(Button::Up, &mut cx);
    assert_eq!(s.focused(), Opt::IptvSearch);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Pop));
    let _ = iptv.poll(&mut cx);
    assert_eq!(iptv.tab(), Tab::Search);
    // Seção +18, locked: A starts the gate (tests/adult_gate.rs).
    for _ in 0..5 {
        s.input(Button::Down, &mut cx);
    }
    assert_eq!(s.focused(), Opt::AdultSection);
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S03c)
    ));
    // SELECT on IPTV opens it.
    assert!(matches!(
        iptv.input(Button::Select, &mut cx),
        Nav::Push(ScreenId::S10d)
    ));
}

/// RELATORIO4 bug 2: Options opened from the home (SELECT there, then the
/// IPTV section) has no IPTV screen under it. "Pesquisar canais",
/// "Atualizar listas e guia" and "Adicionar lista M3U" used to pop back to
/// the home and do nothing; they open IPTV in Options' place, at the
/// point asked, and B there goes back to the home.
#[test]
fn iptv_options_from_the_home_open_iptv_where_asked() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut build = |id, cx: &mut Cx| screens::build(id, cx);
    // (row index, the IPTV screen it should end on)
    for (row, want) in [
        (0, ScreenId::S12k),
        (3, ScreenId::S12a),
        (4, ScreenId::S12g),
    ] {
        cx.iptv_tab = IptvTab::Channels;
        let mut stack = stack_on(ScreenId::S06a, &mut cx);
        stack.apply(Nav::Push(ScreenId::S10d), &mut cx, &mut build);
        assert_eq!(stack.top_id(), ScreenId::S10d);
        for _ in 0..row {
            stack.input(Button::Down, &mut cx, &mut build);
        }
        assert!(stack.input(Button::A, &mut cx, &mut build));
        let _ = stack.poll(&mut cx, &mut build);
        assert_eq!(stack.top_id(), want, "row {row}");
        assert_eq!(stack.depth(), 2, "row {row}: IPTV in Options' place");
        assert_eq!(cx.iptv_request, None, "row {row}: the request was done");
        // B goes back to the home.
        while stack.depth() > 1 {
            stack.input(Button::B, &mut cx, &mut build);
        }
        assert_eq!(stack.top_id(), ScreenId::S06a);
    }
    // The IPTV notice not accepted yet: it comes first, then IPTV does
    // what was asked.
    cx.prefs.notice_iptv = 0;
    let mut stack = stack_on(ScreenId::S06a, &mut cx);
    stack.apply(Nav::Push(ScreenId::S10d), &mut cx, &mut build);
    for _ in 0..4 {
        stack.input(Button::Down, &mut cx, &mut build);
    }
    stack.input(Button::A, &mut cx, &mut build);
    assert_eq!(stack.top_id(), ScreenId::S03b);
    stack.input(Button::A, &mut cx, &mut build);
    let _ = stack.poll(&mut cx, &mut build);
    assert_eq!(stack.top_id(), ScreenId::S12g);
    assert_eq!(cx.iptv_request, None);
}

#[test]
fn notice_asked_before_first_iptv() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    cx.prefs.notice_iptv = 0;
    let press = |stack: &mut Stack, cx: &mut Cx, b: Button| {
        stack.input(b, cx, &mut |id, cx| screens::build(id, cx))
    };
    let mut stack = stack_on(ScreenId::S06a, &mut cx);
    let at = CARDS.iter().position(|c| *c == Card::Iptv).unwrap();
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Right);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03b);
    assert!(!sent(&cx).iter().any(|c| matches!(c, Command::Load { .. })));
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S12a);
    assert_eq!(stack.depth(), 2);
    assert_eq!(cx.prefs.notice_iptv, NOTICE_VERSION);
}

#[test]
fn user_channels_are_user_sourced_and_reach_search() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let user = cx.at(archr_player::iptv::user::USER_DIR);
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(
        user.join("casa.m3u"),
        "#EXTINF:-1,Canal da Casa\nhttp://192.168.1.5/casa.m3u8\n",
    )
    .unwrap();
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    s.set_tab(&mut cx, Tab::Search);
    s.set_query(&cx, "casa");
    assert_eq!(names(s.results()), ["Canal da Casa"]);
    assert!(matches!(s.results()[0].source, Source::User(_)));
}

#[test]
fn s12f_names_a_github_pages_list_by_its_owner() {
    use archr_player::screens::iptv::short_host;
    assert_eq!(short_host("iptv-org.github.io"), "iptv-org");
    assert_eq!(short_host("www.example.com"), "example.com");
    assert_eq!(short_host("192.168.1.5"), "192.168.1.5");
}

#[test]
fn old_copies_offline_show_with_a_toast_on_open() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::new();
    let mut cx = cx_in(dir.path(), &remote);
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    // The kept copies grow old (past their 1 h and 3 h), the network goes.
    let old = SystemTime::now() - Duration::from_secs(4 * 3600);
    for e in std::fs::read_dir(dir.path().join("cache"))
        .unwrap()
        .flatten()
    {
        if e.file_type().unwrap().is_file() {
            let f = std::fs::File::options().write(true).open(e.path()).unwrap();
            f.set_modified(old).unwrap();
        }
    }
    remote.up.store(false, Ordering::SeqCst);
    cx.toast = None;
    let mut s = IptvScreen::new(&mut cx);
    settle(&mut s, &mut cx);
    assert!(
        s.groups().iter().any(|g| g.label == "Internacional"),
        "the old list shows"
    );
    assert_eq!(
        cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Usando cache")
    );
}
