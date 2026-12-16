//! Plan 4, Task 8: the library screens (S33a-S33d) with a fake daemon
//! (`DaemonLink::recording`), a fake S33d page and an in-memory Web API
//! answering with the recorded-shape fixtures (`tests/fixtures/webapi`):
//! no network, no Soloist.
use archr_player::app::{capture_all, Cx, Fixture, Job};
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Nav, ScreenId, Stack, Trigger};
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
    /// A login made before the account player's scopes: following and
    /// recently played answer 403.
    old_scopes: bool,
}

/// "Artist <n>" for `R…<n>` (the fixtures' names).
fn name_of(id: &str) -> String {
    format!(
        "Artist {}",
        id.trim_start_matches('R').trim_start_matches('0')
    )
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
        if s.old_scopes && (path == "/me/following" || path.starts_with("/me/player")) {
            return resp(403, fixture("403-scope.json"));
        }
        // An artist's answers name the artist asked.
        let as_artist = |name: &str, id: &str| fixture(name).replace("R000000000000000000701", id);
        let parts: Vec<&str> = path.split('/').collect();
        match (parts.as_slice(), path) {
            (_, "/me/playlists") if query.contains("offset=0") => {
                resp(200, fixture("playlists-1.json"))
            }
            (_, "/me/playlists") => resp(200, fixture("playlists-2.json")),
            (_, "/me/tracks") => resp(200, fixture("liked.json")),
            (_, "/playlists/P000000000000000000001/items") => {
                resp(200, fixture("playlist-items.json"))
            }
            // A playlist the user only follows: Spotify lists no tracks.
            (_, "/playlists/P000000000000000000002/items") => resp(403, "{}".into()),
            (_, "/search") if query.contains("type=track&") => {
                let id = query
                    .split("artist%3A%22Artist%20")
                    .nth(1)
                    .and_then(|r| r.split('%').next())
                    .map(|n| format!("R{:021}", n.parse::<u32>().unwrap_or(0)))
                    .unwrap_or_default();
                resp(200, as_artist("artist-search.json", &id))
            }
            (_, "/search") => resp(200, fixture("search.json")),
            (_, "/me/albums") => resp(200, fixture("saved-albums.json")),
            (_, "/me/following") if query.contains("after=") => {
                resp(200, fixture("following-2.json"))
            }
            (_, "/me/following") => resp(200, fixture("following-1.json")),
            (_, "/me/player/recently-played") => resp(200, fixture("recently-played.json")),
            (["", "albums", _], _) => resp(200, fixture("album.json")),
            (["", "albums", _, "tracks"], _) => resp(200, fixture("album-tracks-2.json")),
            (["", "artists", id], _) => resp(
                200,
                as_artist("artist.json", id).replace("Artist 701", &name_of(id)),
            ),
            (["", "artists", id, "albums"], _) => resp(200, as_artist("artist-albums.json", id)),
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
    // The second: the first playlist (the user's own: S33l), its tracks
    // from the API.
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::A);
    settle(&mut s, &mut w.cx);
    assert_eq!(s.top_id(), ScreenId::S33l);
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
    // An album opens its page (S33f), an artist its own (S33e); nothing
    // plays until A there.
    let n = sent(&w.cx).len();
    press(&mut s, &mut w.cx, Button::Right);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33f);
    assert_eq!(sent(&w.cx).len(), n);
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S33c);
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::Left);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33e);
    assert_eq!(sent(&w.cx).len(), n);
    press(&mut s, &mut w.cx, Button::B);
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
    // S33m while the phone signs in.
    while matches!(s.top_id(), ScreenId::S33d | ScreenId::S33m) {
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

// ------------------------------------------------ the account player
// (s33e-s33n, approved 2026-12-15)

fn trigger(stack: &mut Stack, cx: &mut Cx, t: Trigger) {
    stack.trigger(t, cx, &mut |id, cx: &mut Cx| build(id, cx));
}

fn asked(w: &World, part: &str) -> bool {
    w.api.lock().unwrap().asked.iter().any(|u| u.contains(part))
}

#[test]
fn sections_switch_with_l2_r2() {
    let mut w = world(true);
    let mut s = stack(&mut w.cx, ScreenId::S33a);
    settle(&mut s, &mut w.cx);
    assert!(!asked(&w, "/me/albums"), "a section is read when shown");
    trigger(&mut s, &mut w.cx, Trigger::R2);
    assert_eq!(s.top_id(), ScreenId::S33h);
    settle(&mut s, &mut w.cx);
    assert!(asked(&w, "/me/albums"));
    trigger(&mut s, &mut w.cx, Trigger::R2);
    assert_eq!(s.top_id(), ScreenId::S33i);
    settle(&mut s, &mut w.cx);
    assert!(asked(&w, "/me/following?type=artist"));
    trigger(&mut s, &mut w.cx, Trigger::R2);
    assert_eq!(s.top_id(), ScreenId::S33j);
    settle(&mut s, &mut w.cx);
    assert!(asked(&w, "/me/player/recently-played"));
    // Round: R2 on the last comes back to Playlists, L2 on the first goes
    // to Recentes.
    trigger(&mut s, &mut w.cx, Trigger::R2);
    assert_eq!(s.top_id(), ScreenId::S33a);
    trigger(&mut s, &mut w.cx, Trigger::L2);
    assert_eq!(s.top_id(), ScreenId::S33j);
    // L1/R1 stay the library's tabs; the stack keeps its depth.
    press(&mut s, &mut w.cx, Button::R);
    assert_eq!(s.top_id(), ScreenId::S07i);
    // The tab bar knows the sections.
    for id in [ScreenId::S33h, ScreenId::S33i, ScreenId::S33j] {
        assert_eq!(screens::tab_of(id), screens::tab_of(ScreenId::S30a));
    }
}

#[test]
fn albums_section_opens_the_album() {
    let mut w = world(true);
    let mut s = stack(&mut w.cx, ScreenId::S33h);
    settle(&mut s, &mut w.cx);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33f);
    settle(&mut s, &mut w.cx);
    assert!(asked(&w, "/albums/A000000000000000000301"));
    // A plays from the focused track with the next 50.
    press(&mut s, &mut w.cx, Button::A);
    match sent(&w.cx).last() {
        Some(Command::SpotifyPlay { uri, then }) => {
            assert_eq!(*uri, track(601));
            assert_eq!(then.len(), 50);
            assert_eq!(then[0], track(602));
        }
        other => panic!("{other:?}"),
    }
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::A);
    assert!(matches!(
        sent(&w.cx).last(),
        Some(Command::SpotifyPlay { uri, .. }) if *uri == track(602)
    ));
    // Y: shuffled; X: the player; B: back to the section.
    press(&mut s, &mut w.cx, Button::Y);
    assert_eq!(sent(&w.cx).len(), 3);
    press(&mut s, &mut w.cx, Button::X);
    assert_ne!(s.top_id(), ScreenId::S33f);
    press(&mut s, &mut w.cx, Button::B);
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S33h);
}

#[test]
fn artists_section_opens_the_artist() {
    let mut w = world(true);
    let mut s = stack(&mut w.cx, ScreenId::S33i);
    settle(&mut s, &mut w.cx);
    // The rows' release counts: one entry asked per artist shown.
    assert!(asked(
        &w,
        "/artists/R000000000000000000401/albums?include_groups=album,single&limit=1"
    ));
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33e);
    settle(&mut s, &mut w.cx);
    assert!(asked(&w, "/artists/R000000000000000000401"));
    assert!(!asked(&w, "top-tracks"));
    // A on a song: from it, the artist's next songs queued.
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(
        sent(&w.cx).last(),
        Some(&Command::SpotifyPlay {
            uri: track(721),
            then: vec![track(723)],
        })
    );
    // Y: the songs shuffled.
    press(&mut s, &mut w.cx, Button::Y);
    assert_eq!(sent(&w.cx).len(), 2);
    // Down past the songs: the shelf; Right: the second release; A opens it.
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::Right);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33f);
    assert_eq!(sent(&w.cx).len(), 2, "an album opens, it does not play");
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S33e);
    // Up from the shelf: the songs again.
    press(&mut s, &mut w.cx, Button::Up);
    press(&mut s, &mut w.cx, Button::A);
    assert!(matches!(
        sent(&w.cx).last(),
        Some(Command::SpotifyPlay { uri, .. }) if *uri == track(723)
    ));
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S33i);
}

#[test]
fn recents_play_the_track() {
    let mut w = world(true);
    let mut s = stack(&mut w.cx, ScreenId::S33j);
    settle(&mut s, &mut w.cx);
    press(&mut s, &mut w.cx, Button::Down);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(
        sent(&w.cx),
        vec![Command::SpotifyPlay {
            uri: track(502),
            then: Vec::new(),
        }]
    );
    // Y: the search (controls.js spRecent).
    press(&mut s, &mut w.cx, Button::Y);
    assert_eq!(s.top_id(), ScreenId::S33c);
}

#[test]
fn old_login_asks_to_link_again_for_follows_and_recents() {
    let mut w = world(true);
    w.api.lock().unwrap().old_scopes = true;
    let mut s = stack(&mut w.cx, ScreenId::S33i);
    settle(&mut s, &mut w.cx);
    assert_eq!(s.top_id(), ScreenId::S33i, "no relink by itself");
    assert!(webapi::linked(&root(&w.cx)), "the login kept");
    // A: link again (S33d), the old login replaced only once done.
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(s.top_id(), ScreenId::S33d);
}

fn open_playlist(w: &mut World, n: usize) -> Stack {
    let mut s = stack(&mut w.cx, ScreenId::S33a);
    settle(&mut s, &mut w.cx);
    for _ in 0..n {
        press(&mut s, &mut w.cx, Button::Down);
    }
    press(&mut s, &mut w.cx, Button::A);
    settle(&mut s, &mut w.cx);
    s
}

#[test]
fn own_playlist_is_s33l() {
    let mut w = world(true);
    let s = open_playlist(&mut w, 1);
    assert_eq!(s.top_id(), ScreenId::S33l);
}

#[test]
fn followed_playlist_plays_whole() {
    let mut w = world(true);
    let mut s = open_playlist(&mut w, 2);
    assert_eq!(s.top_id(), ScreenId::S33k);
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(
        sent(&w.cx),
        vec![Command::SpotifyPlay {
            uri: "spotify:playlist:P000000000000000000002".into(),
            then: Vec::new(),
        }]
    );
    press(&mut s, &mut w.cx, Button::Y);
    assert_eq!(
        sent(&w.cx)[1..],
        [
            Command::SpotifyPlay {
                uri: "spotify:playlist:P000000000000000000002".into(),
                then: Vec::new(),
            },
            Command::SetShuffle { on: true },
        ]
    );
}

#[test]
fn s33d_waiting_is_s33m() {
    let mut w = world(false);
    let mut s = stack(&mut w.cx, ScreenId::S33d);
    assert_eq!(s.top_id(), ScreenId::S33d);
    w.page
        .lock()
        .unwrap()
        .give
        .push(Received::ClientId(CLIENT.into()));
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S33m);
    assert_eq!(
        s.top().hints().iter().map(|h| h.0).collect::<Vec<_>>(),
        [archr_player::nav::Hint::B],
        "the mock-up's footer: Agora não"
    );
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S32a);
}

#[test]
fn s33d_without_a_network_is_s33n() {
    let mut w = world(false);
    let tries = Arc::new(Mutex::new(0));
    let t = Arc::clone(&tries);
    w.cx.spotify.link_page = Arc::new(move |_, _| {
        *t.lock().unwrap() += 1;
        Err(std::io::Error::other("no route"))
    });
    let mut s = stack(&mut w.cx, ScreenId::S33d);
    assert_eq!(s.top_id(), ScreenId::S33n);
    assert_eq!(*tries.lock().unwrap(), 1);
    // A: Tentar de novo.
    press(&mut s, &mut w.cx, Button::A);
    assert_eq!(*tries.lock().unwrap(), 2);
    assert_eq!(s.top_id(), ScreenId::S33n);
    press(&mut s, &mut w.cx, Button::B);
    assert_eq!(s.top_id(), ScreenId::S32a);
}

#[test]
fn captures_draw_the_account_player() {
    let pos = |t: &[String], s: &str| t.iter().position(|x| x.contains(s));
    let has = |id: ScreenId, texts: &[&str]| {
        let t = capture(id);
        for x in texts {
            assert!(pos(&t, x).is_some(), "{id:?} {x}: {t:?}");
        }
    };
    has(
        ScreenId::S33e,
        &[
            "Lua Serena",
            "Artista · 9 lançamentos",
            "MÚSICAS",
            "Farol do Morro",
            "Noite Clara",
            "Single",
        ],
    );
    has(
        ScreenId::S33f,
        &[
            "Horizonte Baixo",
            "Quarteto Aurora",
            "Álbum · 2023 · 11 músicas",
            "Barco de Papel",
        ],
    );
    has(
        ScreenId::S33g,
        &["Playlists", "Álbuns", "Recentes", "Viagem de carro"],
    );
    has(ScreenId::S33h, &["Maré de Março", "Banda Maré Alta · 2019"]);
    has(ScreenId::S33i, &["Nina Vento", "Artista · 4 lançamentos"]);
    has(
        ScreenId::S33j,
        &["Quintal de Domingo", "há 4 min", "de Viagem de carro"],
    );
    has(
        ScreenId::S33k,
        &[
            "Sábado de Manhã",
            "Playlist de Rádio Aurora",
            "Esta playlist toca inteira",
        ],
    );
    has(
        ScreenId::S33l,
        &[
            "Viagem de carro",
            "Sua playlist · 64 músicas",
            "Farol do Morro",
        ],
    );
    has(
        ScreenId::S33m,
        &[
            "Conecte sua conta do Spotify",
            "recebido",
            "Entre na sua conta do Spotify no celular",
        ],
    );
    has(
        ScreenId::S33n,
        &["Sem rede para o celular", "Tentar de novo"],
    );
}
