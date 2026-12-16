//! Plan 4, Task 8: the library screens (S33a-S33d) with a fake daemon
//! (`DaemonLink::recording`), a fake S33d page and an in-memory Web API
//! answering with the recorded-shape fixtures (`tests/fixtures/webapi`):
//! no network, no Soloist.
use archr_player::app::{capture_all, Cx, Fixture, Job};
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Nav, ScreenId, Stack};
use archr_player::screens::options::{Options, Section, SPOTIFY_ROWS};
use archr_player::screens::spotify::spotify_tab;
use archr_player::screens::{self, Open};
use archr_player::spotify::library::Web;
use archr_player::spotify::pair::{Next, Received};
use archr_player::spotify::webapi::{
    self, Api, Endpoints, Link, Method, Req, Resp, Tokens, REDIRECT,
};
use archr_player::spotify::{self, Env, Pairing};
use archr_player_proto::{Command, Snapshot, SpotifyInfo, SpotifyState};
use archr_scraper::NetError;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn fixture(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/webapi")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

const ACCOUNTS: &str = "https://accounts.test";
const API: &str = "https://api.test/v1";
const RELAY: &str = "https://relay.test/api/spotify-login/";

fn endpoints() -> Endpoints {
    Endpoints {
        accounts: ACCOUNTS.into(),
        api: API.into(),
        relay: RELAY.into(),
    }
}

/// How the fake Web API behaves.
#[derive(Default)]
struct ApiState {
    /// The login is refused (token endpoint `invalid_grant`, calls 401).
    revoked: bool,
    /// Every call answers 429 with this `Retry-After`.
    limited: Option<u32>,
    /// What the relay answers ("code=…", "error=…"), else 404.
    relay: Option<String>,
    /// Paths asked, in order.
    asked: Vec<String>,
    /// The forms posted to the token endpoint.
    forms: Vec<String>,
}

struct FakeApi(Arc<Mutex<ApiState>>);

fn resp(status: u16, body: String) -> Result<Resp, NetError> {
    Ok(Resp {
        status,
        retry_after: None,
        body: body.into_bytes(),
    })
}

impl Api for FakeApi {
    fn send(&self, req: &Req) -> Result<Resp, NetError> {
        let mut s = self.0.lock().unwrap();
        s.asked.push(req.url.to_owned());
        if let Some(form) = req.form {
            s.forms.push(form.to_owned());
        }
        if let Some(rest) = req.url.strip_prefix(RELAY) {
            assert_eq!(req.method, Method::Get);
            assert!(!rest.is_empty());
            return match &s.relay {
                Some(a) => resp(200, a.clone()),
                None => resp(404, String::new()),
            };
        }
        if req.url == format!("{ACCOUNTS}/api/token") {
            let form = req.form.unwrap_or("");
            if s.revoked && form.contains("grant_type=refresh_token") {
                return resp(400, fixture("invalid_grant.json"));
            }
            return resp(
                200,
                if form.contains("grant_type=authorization_code") {
                    fixture("token.json")
                } else {
                    fixture("token-refreshed.json")
                },
            );
        }
        if let Some(n) = s.limited {
            return Ok(Resp {
                status: 429,
                retry_after: Some(n),
                body: fixture("429.json").into_bytes(),
            });
        }
        if s.revoked {
            return resp(401, fixture("401.json"));
        }
        let path = req.url.strip_prefix(API).expect("the API's address");
        assert!(req.bearer.is_some(), "{path} without a token");
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        match path {
            "/me/playlists" if query.contains("offset=0") => resp(200, fixture("playlists-1.json")),
            "/me/playlists" => resp(200, fixture("playlists-2.json")),
            "/me/tracks" => resp(200, fixture("liked.json")),
            "/playlists/P000000000000000000001/items" => resp(200, fixture("playlist-items.json")),
            "/search" => resp(200, fixture("search.json")),
            _ => resp(404, "{}".into()),
        }
    }
}

/// What the fake S33d page saw and will hand over.
#[derive(Default)]
struct PageState {
    started: usize,
    next: Option<Next>,
    give: Vec<Received>,
    new_pins: usize,
}

struct FakePage(Arc<Mutex<PageState>>);

impl Pairing for FakePage {
    fn poll(&mut self) -> Option<Received> {
        self.0.lock().unwrap().give.pop()
    }
    fn url(&self) -> String {
        "http://192.168.3.14:8080/?p=305664".into()
    }
    fn address(&self) -> String {
        "192.168.3.14:8080".into()
    }
    fn pin(&self) -> String {
        "305 664".into()
    }
    fn change_pin(&mut self) -> String {
        self.0.lock().unwrap().new_pins += 1;
        "111 222".into()
    }
    fn running(&self) -> bool {
        true
    }
}

struct World {
    cx: Cx,
    api: Arc<Mutex<ApiState>>,
    page: Arc<Mutex<PageState>>,
    _dir: tempfile::TempDir,
}

const CLIENT: &str = "0123456789abcdef0123456789abcdef";

/// Spotify set up (a build and a key), the daemon a recorder, the Web API
/// and S33d's page fakes; `linked`: a login saved.
fn world(linked: bool) -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    cx.daemon = DaemonLink::recording();
    let r = root(&cx);
    std::fs::create_dir_all(r.join("current")).unwrap();
    std::fs::write(r.join("current/soloist"), b"#!/bin/sh\n").unwrap();
    std::fs::create_dir_all(r.join("data")).unwrap();
    std::fs::write(r.join("data/soloist.api_key"), b"x").unwrap();
    if linked {
        link(&r);
    }
    let api = Arc::new(Mutex::new(ApiState::default()));
    let page = Arc::new(Mutex::new(PageState::default()));
    let p = Arc::clone(&page);
    cx.spotify = Env {
        link_page: Arc::new(move |_lang, next| {
            let mut s = p.lock().unwrap();
            s.started += 1;
            s.next = Some(next);
            Ok(Box::new(FakePage(Arc::clone(&p))) as Box<dyn Pairing>)
        }),
        web: Web::new(Arc::new(FakeApi(Arc::clone(&api))), endpoints()),
        ..Env::offline()
    };
    cx.now_playing = Some(Snapshot {
        spotify: Some(info(SpotifyState::Waiting)),
        stopped: true,
        ..Snapshot::default()
    });
    World {
        cx,
        api,
        page,
        _dir: dir,
    }
}

fn link(root: &Path) {
    webapi::save(
        root,
        &Link {
            client_id: CLIENT.into(),
            tokens: Tokens {
                access: "ACCESS-PLACEHOLDER-1".into(),
                refresh: "REFRESH-PLACEHOLDER-1".into(),
                expires_at: webapi::now() + 3000,
                first_login: webapi::now(),
            },
        },
    )
    .unwrap();
}

fn info(state: SpotifyState) -> SpotifyInfo {
    SpotifyInfo {
        state,
        device: "ArcherOS (R36S)".into(),
        controller: None,
        cover: None,
        album: None,
        year: None,
        valid_until: None,
        repeat_context: false,
        queue: Vec::new(),
        keep_in_games: false,
    }
}

fn root(cx: &Cx) -> PathBuf {
    cx.at(spotify::ROOT_PATH)
}

fn build(id: ScreenId, cx: &mut Cx) -> Box<dyn archr_player::nav::Screen> {
    screens::build(id, cx)
}

fn stack(cx: &mut Cx, id: ScreenId) -> Stack {
    let mut s = Stack::new(build(ScreenId::S06a, cx));
    s.apply(Nav::Push(id), cx, &mut |id, cx: &mut Cx| build(id, cx));
    s
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) {
    stack.input(b, cx, &mut |id, cx: &mut Cx| build(id, cx));
}

/// Polls until the screen's background work is done (and once more).
fn settle(stack: &mut Stack, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        cx.spotify.web.settle(Duration::from_secs(5));
        stack.poll(cx, &mut |id, cx: &mut Cx| build(id, cx));
        if !stack.top().loading() && !cx.spotify.web.busy() {
            break;
        }
        assert!(Instant::now() < until, "still loading");
        std::thread::sleep(Duration::from_millis(5));
    }
    stack.poll(cx, &mut |id, cx: &mut Cx| build(id, cx));
}

fn sent(cx: &Cx) -> Vec<Command> {
    cx.daemon.sent().to_vec()
}

fn track(n: u32) -> String {
    format!("spotify:track:T{n:021}")
}

#[test]
fn tab_shows_s33a_when_linked() {
    let w = world(true);
    assert_eq!(spotify_tab(&w.cx), ScreenId::S33a);
    // Not linked: the library is the way in, the phone only after "Agora não".
    let w = world(false);
    assert_eq!(spotify_tab(&w.cx), ScreenId::S33d);
    // Linked, but offline or renewing: those screens first.
    let mut w = world(true);
    w.cx.now_playing.as_mut().unwrap().spotify = Some(info(SpotifyState::Offline));
    assert_eq!(spotify_tab(&w.cx), ScreenId::S34d);
    w.cx.now_playing.as_mut().unwrap().spotify = Some(info(SpotifyState::Renewing { pct: 10 }));
    assert_eq!(spotify_tab(&w.cx), ScreenId::S34c);
    // Not set up: S30a, linked or not.
    let mut plain = Cx::fixture(640, 480);
    let dir = tempfile::tempdir().unwrap();
    plain.root = Some(dir.path().to_path_buf());
    link(&root(&plain));
    assert_eq!(spotify_tab(&plain), ScreenId::S30a);
    // The tab bar knows the library's screens.
    for id in [ScreenId::S33a, ScreenId::S33d] {
        assert_eq!(screens::tab_of(id), screens::tab_of(ScreenId::S30a));
    }
}

#[test]
fn s33a_liked_first_then_playlists() {
    let mut w = world(true);
    let mut s = stack(&mut w.cx, ScreenId::S33a);
    settle(&mut s, &mut w.cx);
    // The first row: the liked songs.
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33b);
    settle(&mut s, &mut w.cx);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(
        sent(&w.cx),
        vec![Command::SpotifyPlay {
            uri: track(1),
            then: vec![track(2), track(3)],
        }]
    );
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S33a);
    // The second: the first playlist, its tracks from the API.
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33b);
    settle(&mut s, &mut w.cx);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(
        sent(&w.cx).last(),
        Some(&Command::SpotifyPlay {
            uri: track(11),
            then: vec![track(12), track(13)],
        })
    );
    let asked = w.api.lock().unwrap().asked.clone();
    assert!(asked.iter().any(|u| u.contains("/me/playlists")));
    assert!(asked
        .iter()
        .any(|u| u.contains("/playlists/P000000000000000000001/items")));
}

#[test]
fn s33a_controls() {
    let mut w = world(true);
    let mut s = stack(&mut w.cx, ScreenId::S33a);
    settle(&mut s, &mut w.cx);
    // Y: the search.
    press(&mut s, &mut w.cx, Button::Y);
    assert_eq!(s.top_id(), ScreenId::S33c);
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S33a);
    // START: pause; SELECT: Opções › Spotify; L1/R1: the tabs.
    press(&mut s, &mut w.cx, Button::Start);
    assert_eq!(sent(&w.cx), vec![Command::Toggle]);
    press(&mut s, &mut w.cx, Button::Select);
    assert_eq!(s.top_id(), ScreenId::S10k);
    press(&mut s, &mut w.cx, Button::B);
    // X: the player (Spotify's screen of the state).
    press(&mut s, &mut w.cx, Button::X);
    assert_eq!(s.top_id(), ScreenId::S32a);
    press(&mut s, &mut w.cx, Button::B);
    press(&mut s, &mut w.cx, Button::R);
    assert_eq!(s.top_id(), ScreenId::S07i);
}

#[test]
fn s33b_a_plays_from_track() {
    let mut w = world(true);
    w.cx.pending = Some(Open::SpotifyLiked);
    let mut s = stack(&mut w.cx, ScreenId::S33b);
    settle(&mut s, &mut w.cx);
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(
        sent(&w.cx),
        vec![Command::SpotifyPlay {
            uri: track(2),
            then: vec![track(3)],
        }]
    );
    // Y: the whole list shuffled, every track once.
    press(&mut s, &mut w.cx, Button::Y);
    match sent(&w.cx).last() {
        Some(Command::SpotifyPlay { uri, then }) => {
            let mut all: Vec<String> = std::iter::once(uri.clone()).chain(then.clone()).collect();
            all.sort();
            assert_eq!(all, [track(1), track(2), track(3)]);
        }
        other => panic!("{other:?}"),
    }
    // A followed playlist lists no tracks (February 2026): Y plays it
    // with shuffle on.
    press(&mut s, &mut w.cx, Button::B);
}

#[test]
fn s33b_queue_is_capped() {
    use archr_player::screens::spotify_lib::play_command;
    let list: Vec<String> = (1..=120).map(track).collect();
    match play_command(&list, 10) {
        Command::SpotifyPlay { uri, then } => {
            assert_eq!(uri, track(11));
            assert_eq!(then.len(), archr_player_proto::MAX_SPOTIFY_THEN);
            assert_eq!(then[0], track(12));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn s33c_search_shows_tracks_albums_artists() {
    let mut w = world(true);
    w.cx.pending = Some(Open::SpotifySearch("céu".into()));
    let mut s = stack(&mut w.cx, ScreenId::S33c);
    settle(&mut s, &mut w.cx);
    assert!(
        w.api
            .lock()
            .unwrap()
            .asked
            .iter()
            .any(|u| u.contains("/search?q=c%C3%A9u")),
        "a search opened with words runs it"
    );
    // Up from the keyboard: the results; A plays a track or an album.
    for _ in 0..6 {
        press(&mut s, &mut w.cx, Button::Up);
    }
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(
        sent(&w.cx).last(),
        Some(&Command::SpotifyPlay {
            uri: track(21),
            then: Vec::new(),
        })
    );
    press(&mut s, &mut w.cx, Button::Right);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(
        sent(&w.cx).last(),
        Some(&Command::SpotifyPlay {
            uri: "spotify:album:A000000000000000000041".into(),
            then: Vec::new(),
        })
    );
    // An artist: no screen of its own yet (a toast), nothing sent.
    let n = sent(&w.cx).len();
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::Left);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(sent(&w.cx).len(), n);
    assert!(w.cx.toast.is_some());
    // B leaves the results, then the screen.
    press(&mut s, &mut w.cx, Button::B);
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S06a);
}

#[test]
fn s33d_b_goes_to_s32a() {
    let mut w = world(false);
    let mut s = stack(&mut w.cx, ScreenId::S33d);
    assert_eq!(w.page.lock().unwrap().started, 1);
    // A: a new PIN.
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(w.page.lock().unwrap().new_pins, 1);
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S32a);
}

#[test]
fn s33d_links_through_the_relay() {
    let mut w = world(false);
    let mut s = stack(&mut w.cx, ScreenId::S33d);
    // The page's answer sends the phone to Spotify's login with PKCE.
    let next = w.page.lock().unwrap().next.take().expect("a login link");
    let url = next(CLIENT);
    assert!(
        url.starts_with("https://accounts.spotify.com/authorize?client_id="),
        "{url}"
    );
    assert!(url.contains("code_challenge_method=S256"), "{url}");
    let state = url
        .split("&state=")
        .nth(1)
        .and_then(|r| r.split('&').next())
        .unwrap()
        .to_owned();
    w.api.lock().unwrap().relay = Some("code=CODE-7".into());
    w.page
        .lock()
        .unwrap()
        .give
        .push(Received::ClientId(CLIENT.into()));
    let until = Instant::now() + Duration::from_secs(10);
    while s.top_id() == ScreenId::S33d {
        s.poll(&mut w.cx, &mut |id, cx: &mut Cx| build(id, cx));
        assert!(Instant::now() < until, "never linked");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.top_id(), ScreenId::S33a);
    let a = w.api.lock().unwrap();
    assert!(a.asked.iter().any(|u| *u == format!("{RELAY}{state}")));
    let form = a
        .forms
        .iter()
        .find(|f| f.contains("authorization_code"))
        .expect("the code exchanged");
    assert!(form.contains("code=CODE-7"));
    assert!(form.contains(&format!("client_id={CLIENT}")));
    assert!(form.contains("code_verifier="));
    assert!(form.contains(&archr_scraper::encode(REDIRECT)));
    drop(a);
    let saved = webapi::load(&root(&w.cx)).expect("linked");
    assert_eq!(saved.client_id, CLIENT);
    assert_eq!(saved.tokens.access, "ACCESS-PLACEHOLDER-1");
}

#[test]
fn s33d_login_refused_starts_again() {
    let mut w = world(false);
    let mut s = stack(&mut w.cx, ScreenId::S33d);
    w.api.lock().unwrap().relay = Some("error=access_denied".into());
    w.page
        .lock()
        .unwrap()
        .give
        .push(Received::ClientId(CLIENT.into()));
    let until = Instant::now() + Duration::from_secs(10);
    while w.page.lock().unwrap().started < 2 {
        s.poll(&mut w.cx, &mut |id, cx: &mut Cx| build(id, cx));
        assert!(Instant::now() < until, "no new page");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.top_id(), ScreenId::S33d);
    assert!(w.cx.toast.is_some());
    assert!(!webapi::linked(&root(&w.cx)));
}

#[test]
fn relink_goes_back_to_s33d() {
    let mut w = world(true);
    w.api.lock().unwrap().revoked = true;
    let mut s = stack(&mut w.cx, ScreenId::S33a);
    settle(&mut s, &mut w.cx);
    assert_eq!(s.top_id(), ScreenId::S33d);
    assert!(w.cx.toast.is_some());
    assert!(!webapi::linked(&root(&w.cx)), "the refused login is gone");
}

#[test]
fn rate_limited_says_so() {
    let mut w = world(true);
    w.api.lock().unwrap().limited = Some(30);
    let mut s = stack(&mut w.cx, ScreenId::S33a);
    settle(&mut s, &mut w.cx);
    assert_eq!(s.top_id(), ScreenId::S33a);
    let toast =
        w.cx.toast
            .as_ref()
            .map(|t| t.text.clone())
            .unwrap_or_default();
    assert!(toast.contains("30"), "{toast}");
}

#[test]
fn library_buttons_lead_to_the_library() {
    // S32a's Y: the library (S33d while not linked).
    let mut w = world(false);
    let mut s = stack(&mut w.cx, ScreenId::S32a);
    press(&mut s, &mut w.cx, Button::Y);
    assert_eq!(s.top_id(), ScreenId::S33d);
    // Linked: S33a.
    let mut w = world(true);
    let mut s = stack(&mut w.cx, ScreenId::S32a);
    press(&mut s, &mut w.cx, Button::Y);
    assert_eq!(s.top_id(), ScreenId::S33a);
    // S31e's A ("Conectar a conta"): the setup closes and the tab under
    // it turns into linking the account (S33d), not the phone.
    let mut w = world(false);
    let mut s = stack(&mut w.cx, ScreenId::S30a);
    w.cx.pending = Some(Open::Spotify(
        archr_player::screens::spotify::SetupView::Done,
    ));
    s.apply(
        Nav::Push(ScreenId::S31e),
        &mut w.cx,
        &mut |id, cx: &mut Cx| build(id, cx),
    );
    assert_eq!(s.top_id(), ScreenId::S31e);
    press(&mut s, &mut w.cx, Button::A);
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S33d);
}

#[test]
fn s10k_library_row() {
    let mut w = world(true);
    let o = Options::new(Section::Spotify);
    assert_eq!(o.value_of(&w.cx, SPOTIFY_ROWS[2]), "Conectada");
    // A asks, then unlinks.
    let mut s = stack(&mut w.cx, ScreenId::S10k);
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::A);
    assert!(webapi::linked(&root(&w.cx)), "asked first");
    press(&mut s, &mut w.cx, Button::A);
    assert!(!webapi::linked(&root(&w.cx)));
    assert_eq!(o.value_of(&w.cx, SPOTIFY_ROWS[2]), "Não conectada");
    // Not linked: A opens S33d.
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33d);
}

/// The capture of `id` at 640x480 (the mock-ups' fixture): its texts.
fn capture(id: ScreenId) -> Vec<String> {
    static SDL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = SDL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ap-sp-lib-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let boxes = capture_all(&[Job {
        id,
        w: 640,
        h: 480,
        out: dir.join(format!("{}.png", id.code())),
        fixture: Fixture::Mockups,
    }])
    .unwrap();
    boxes[0].iter().map(|b| b.text.clone()).collect()
}

#[test]
fn captures_draw_the_mockups_texts() {
    let pos = |t: &[String], s: &str| t.iter().position(|x| x.contains(s));
    let a = capture(ScreenId::S33a);
    let liked = pos(&a, "Músicas curtidas").expect("liked");
    let first = pos(&a, "Viagem de carro").expect("a playlist");
    assert!(liked < first, "{a:?}");
    assert!(pos(&a, "64 músicas").is_some(), "{a:?}");
    let b = capture(ScreenId::S33b);
    assert!(pos(&b, "248 músicas").is_some(), "{b:?}");
    assert!(pos(&b, "Caju").is_some(), "{b:?}");
    let c = capture(ScreenId::S33c);
    for t in ["Malemolência", "Vagarosa", "Artista", "Varanda Suspensa"] {
        assert!(pos(&c, t).is_some(), "{t}: {c:?}");
    }
    let d = capture(ScreenId::S33d);
    for t in [
        "Ver playlists e buscar aqui",
        "192.168.3.14:8080",
        "305 664",
    ] {
        assert!(pos(&d, t).is_some(), "{t}: {d:?}");
    }
}
