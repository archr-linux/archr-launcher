//! Plan 4, Task 8: the Spotify library through the Web API (PKCE with the
//! user's own Client ID, the arch-r.io relay, tokens, playlists, liked
//! songs, search). A fake Web API server on 127.0.0.1 answers with
//! recorded-shape fixtures (`tests/fixtures/webapi`, the Web API
//! reference's shapes after the February 2026 changes, neutral names,
//! placeholder ids and tokens); the requests go through the real `curl`
//! client the console uses. Nothing leaves the loopback.
use archr_player::spotify::webapi::{
    self, authorize_url, exchange, refresh, relay, AlbumKind, Api, ApiError, CurlApi, Endpoints,
    HitKind, Link, Pkce, Relay, Session, Tokens, PAGE, REDIRECT, SCOPES, SEARCH_LIMIT, TOKEN_LIFE,
};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

static LOG: Mutex<String> = Mutex::new(String::new());
struct Capture;
impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        LOG.lock().unwrap().push_str(&format!("{}\n", r.args()));
    }
    fn flush(&self) {}
}
fn capture_log() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        log::set_logger(&Capture).unwrap();
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn fixture(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/webapi")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// One request the fake server saw.
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    /// Path and query.
    target: String,
    headers: HashMap<String, String>,
    body: String,
}

impl Seen {
    fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }
    fn query(&self, name: &str) -> Option<String> {
        let q = self.target.split_once('?')?.1;
        form(q, name)
    }
    fn form(&self, name: &str) -> Option<String> {
        form(&self.body, name)
    }
}

fn form(text: &str, name: &str) -> Option<String> {
    text.split('&').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        (k == name).then(|| unescape(v))
    })
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

/// An answer: status, extra headers, body.
type Answer = (u16, Vec<(&'static str, String)>, String);
type Route = Box<dyn FnMut(&Seen) -> Answer + Send>;

/// A tiny HTTP/1.1 server on 127.0.0.1: one request per connection, every
/// request recorded, answered by `route`.
struct Fake {
    addr: SocketAddr,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Fake {
    fn start(route: Route) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let route = Arc::new(Mutex::new(route));
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let Ok(s) = s else { continue };
                let (log, route) = (log.clone(), route.clone());
                serve(s, &log, &route);
            }
        });
        Fake { addr, seen }
    }

    fn endpoints(&self) -> Endpoints {
        let base = format!("http://{}", self.addr);
        Endpoints {
            accounts: base.clone(),
            api: format!("{base}/v1"),
            relay: format!("{base}/api/spotify-login/"),
        }
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

fn serve(mut s: TcpStream, log: &Mutex<Vec<Seen>>, route: &Mutex<Route>) {
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let Ok(n) = s.read(&mut chunk) else { return };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap().split(' ');
    let method = first.next().unwrap().to_owned();
    let target = first.next().unwrap().to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        })
        .collect();
    let len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    while buf.len() < head_end + 4 + len {
        let Ok(n) = s.read(&mut chunk) else { return };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = String::from_utf8_lossy(&buf[head_end + 4..]).into_owned();
    let seen = Seen {
        method,
        target,
        headers,
        body,
    };
    log.lock().unwrap().push(seen.clone());
    let (code, extra, body) = (route.lock().unwrap())(&seen);
    let mut out = format!(
        "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra {
        out += &format!("{k}: {v}\r\n");
    }
    out += "\r\n";
    let _ = s.write_all(out.as_bytes());
    let _ = s.write_all(body.as_bytes());
}

fn ok(body: String) -> Answer {
    (200, Vec::new(), body)
}

/// The console's curl client, allowed to reach the loopback only.
fn curl(dir: &Path) -> Arc<dyn Api> {
    Arc::new(CurlApi::loopback(dir.join("tmp")))
}

const CLIENT: &str = "0123456789abcdef0123456789abcdef";
const NOW: u64 = 1_800_000_000;

fn tokens(expires_at: u64) -> Tokens {
    Tokens {
        access: "ACCESS-PLACEHOLDER-1".into(),
        refresh: "REFRESH-PLACEHOLDER-1".into(),
        expires_at,
        first_login: NOW - 86_400,
    }
}

/// A linked library under a fresh root, its session at `NOW`.
fn session(fake: &Fake, dir: &Path, expires_at: u64) -> Session {
    let link = Link {
        client_id: CLIENT.into(),
        tokens: tokens(expires_at),
    };
    webapi::save(dir, &link).unwrap();
    let mut s = Session::open(dir, curl(dir), fake.endpoints()).expect("linked");
    s.set_clock(|| NOW);
    s
}

fn bearer(s: &Seen) -> Option<String> {
    s.headers.get("authorization").cloned()
}

#[test]
fn authorize_url_exact() {
    assert_eq!(REDIRECT, "https://arch-r.io/spotify/callback/");
    assert_eq!(
        SCOPES,
        "playlist-read-private playlist-read-collaborative user-library-read \
         user-follow-read user-read-recently-played"
    );
    assert_eq!(
        authorize_url("abc", "STATE", "CHALLENGE"),
        "https://accounts.spotify.com/authorize?client_id=abc&response_type=code\
         &redirect_uri=https%3A%2F%2Farch-r.io%2Fspotify%2Fcallback%2F\
         &code_challenge_method=S256&code_challenge=CHALLENGE&state=STATE\
         &scope=playlist-read-private%20playlist-read-collaborative%20user-library-read\
         %20user-follow-read%20user-read-recently-played"
    );
}

#[test]
fn pkce_challenge_matches_verifier() {
    // RFC 7636, appendix B.
    assert_eq!(
        Pkce::challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let a = Pkce::new().unwrap();
    let b = Pkce::new().unwrap();
    assert_eq!(a.verifier.len(), 64);
    assert!(a
        .verifier
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c)));
    assert_eq!(a.challenge, Pkce::challenge_of(&a.verifier));
    // The relay's name for the answer (nginx: 52 of [2-9A-HJ-NP-Z]).
    assert_eq!(a.state.len(), 52);
    assert!(a
        .state
        .bytes()
        .all(|c| matches!(c, b'2'..=b'9' | b'A'..=b'H' | b'J'..=b'N' | b'P'..=b'Z')));
    assert_ne!(a.verifier, b.verifier);
    assert_ne!(a.state, b.state);
    assert!(!format!("{a:?}").contains(&a.verifier));
}

#[test]
fn exchange_and_refresh_fixture() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.form("grant_type").as_deref() {
        Some("authorization_code") => ok(fixture("token.json")),
        Some("refresh_token") => ok(fixture("token-refreshed.json")),
        _ => (400, Vec::new(), fixture("invalid_grant.json")),
    }));
    let api = curl(dir.path());
    let ep = fake.endpoints();
    let t = exchange(&*api, &ep, CLIENT, "CODE-1", "VERIFIER-1", NOW).unwrap();
    assert_eq!(t.access, "ACCESS-PLACEHOLDER-1");
    assert_eq!(t.refresh, "REFRESH-PLACEHOLDER-1");
    assert_eq!(t.expires_at, NOW + 3600);
    assert_eq!(t.first_login, NOW);
    let seen = fake.seen();
    let s = &seen[0];
    assert_eq!((s.method.as_str(), s.path()), ("POST", "/api/token"));
    assert_eq!(s.form("code").as_deref(), Some("CODE-1"));
    assert_eq!(s.form("redirect_uri").as_deref(), Some(REDIRECT));
    assert_eq!(s.form("client_id").as_deref(), Some(CLIENT));
    assert_eq!(s.form("code_verifier").as_deref(), Some("VERIFIER-1"));
    assert!(s.form("client_secret").is_none(), "PKCE: no secret");
    assert!(s
        .headers
        .get("content-type")
        .is_some_and(|c| c.starts_with("application/x-www-form-urlencoded")));

    // Spotify left the refresh token out: the old one stays.
    let r = refresh(&*api, &ep, CLIENT, &t, NOW + 4000).unwrap();
    assert_eq!(r.access, "ACCESS-PLACEHOLDER-2");
    assert_eq!(r.refresh, "REFRESH-PLACEHOLDER-1");
    assert_eq!(r.expires_at, NOW + 4000 + 3600);
    assert_eq!(
        r.first_login, NOW,
        "the six months count from the first login"
    );
    let s = &fake.seen()[1];
    assert_eq!(
        s.form("refresh_token").as_deref(),
        Some("REFRESH-PLACEHOLDER-1")
    );
    assert_eq!(s.form("client_id").as_deref(), Some(CLIENT));
}

#[test]
fn invalid_grant_means_relink() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| {
        if s.path() == "/api/token" {
            (400, Vec::new(), fixture("invalid_grant.json"))
        } else {
            (401, Vec::new(), fixture("401.json"))
        }
    }));
    let api = curl(dir.path());
    assert_eq!(
        refresh(&*api, &fake.endpoints(), CLIENT, &tokens(0), NOW),
        Err(ApiError::Relink)
    );
    // A session whose access expired and whose refresh is refused.
    let mut s = session(&fake, dir.path(), NOW - 10);
    assert_eq!(s.playlists().map(|p| p.len()), Err(ApiError::Relink));
    // A 401 and then a refused refresh: the same.
    let mut s = session(&fake, dir.path(), NOW + 3000);
    assert_eq!(s.liked().map(|p| p.len()), Err(ApiError::Relink));
}

#[test]
fn expired_access_is_refreshed_and_saved() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.path() {
        "/api/token" => ok(fixture("token-refreshed.json")),
        "/v1/me/tracks" => ok(fixture("liked.json")),
        _ => (404, Vec::new(), "{}".into()),
    }));
    let mut s = session(&fake, dir.path(), NOW + 30);
    let liked = s.liked().unwrap();
    assert_eq!(liked.len(), 3);
    let seen = fake.seen();
    assert_eq!(seen[0].path(), "/api/token", "refreshed before the call");
    assert_eq!(
        bearer(&seen[1]).as_deref(),
        Some("Bearer ACCESS-PLACEHOLDER-2")
    );
    let saved = webapi::load(dir.path()).unwrap();
    assert_eq!(saved.tokens.access, "ACCESS-PLACEHOLDER-2");
    assert_eq!(saved.tokens.refresh, "REFRESH-PLACEHOLDER-1");
}

#[test]
fn unauthorized_refreshes_once_and_retries() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match (s.path(), bearer(s).as_deref()) {
        ("/api/token", _) => ok(fixture("token-refreshed.json")),
        ("/v1/me/tracks", Some("Bearer ACCESS-PLACEHOLDER-2")) => ok(fixture("liked.json")),
        _ => (401, Vec::new(), fixture("401.json")),
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    assert_eq!(s.liked().unwrap().len(), 3);
    let paths: Vec<String> = fake.seen().iter().map(|s| s.path().to_owned()).collect();
    assert_eq!(paths, ["/v1/me/tracks", "/api/token", "/v1/me/tracks"]);
}

#[test]
fn rate_limited_waits_retry_after() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|_| {
        (429, vec![("Retry-After", "7".into())], fixture("429.json"))
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    assert_eq!(
        s.playlists().map(|p| p.len()),
        Err(ApiError::RateLimited { retry_after: 7 })
    );
    assert_eq!(fake.seen().len(), 1);
    // Within the wait nothing is asked: the same answer, the time left.
    s.set_clock(|| NOW + 3);
    assert_eq!(
        s.liked().map(|p| p.len()),
        Err(ApiError::RateLimited { retry_after: 4 })
    );
    assert_eq!(
        fake.seen().len(),
        1,
        "no request while Spotify asked to wait"
    );
    // After it, the next call goes out.
    s.set_clock(|| NOW + 8);
    let _ = s.liked();
    assert_eq!(fake.seen().len(), 2);
}

#[test]
fn rate_limited_without_header_waits_a_little() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|_| (429, Vec::new(), fixture("429.json"))));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    match s.liked() {
        Err(ApiError::RateLimited { retry_after }) => assert!((1..=60).contains(&retry_after)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn playlists_paged_by_50() {
    assert_eq!(PAGE, 50);
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| {
        match (s.path(), s.query("offset").as_deref()) {
            ("/v1/me/playlists", Some("0")) => ok(fixture("playlists-1.json")),
            ("/v1/me/playlists", Some("50")) => ok(fixture("playlists-2.json")),
            _ => (404, Vec::new(), "{}".into()),
        }
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let lists = s.playlists().unwrap();
    assert_eq!(lists.len(), 52);
    let p = &lists[0];
    assert_eq!(p.name, "Playlist 1");
    assert_eq!(p.uri, "spotify:playlist:P000000000000000000001");
    assert_eq!(p.id, "P000000000000000000001");
    assert_eq!(p.total, 11, "the playlist's `items.total`");
    assert_eq!(
        p.image.as_deref(),
        Some("https://mosaic.scdn.co/640/playlist-1")
    );
    assert_eq!(lists[51].name, "Playlist 52");
    let seen = fake.seen();
    assert_eq!(seen.len(), 2);
    for s in &seen {
        assert_eq!(s.method, "GET");
        assert_eq!(s.query("limit").as_deref(), Some("50"));
        assert_eq!(bearer(s).as_deref(), Some("Bearer ACCESS-PLACEHOLDER-1"));
    }
}

#[test]
fn liked_and_playlist_tracks_parse() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.path() {
        "/v1/me/tracks" => ok(fixture("liked.json")),
        "/v1/playlists/P000000000000000000001/items" => ok(fixture("playlist-items.json")),
        _ => (404, Vec::new(), "{}".into()),
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let liked = s.liked().unwrap();
    let t = &liked[0];
    assert_eq!(t.name, "Track 1");
    assert_eq!(t.uri, "spotify:track:T000000000000000000001");
    assert_eq!(t.artists, "Artist 1, Artist 101");
    assert_eq!(t.album, "Album 1");
    assert_eq!(t.ms, 181_000);
    assert_eq!(t.image.as_deref(), Some("https://i.scdn.co/image/album-1"));
    assert_eq!(s.liked_total(), Some(3));
    let n = fake.seen().len();
    assert_eq!(s.liked_count(), Ok(3));
    let seen = fake.seen();
    assert_eq!(seen.len(), n + 1);
    assert_eq!(seen[n].query("limit").as_deref(), Some("1"));
    let items = s.playlist_tracks("P000000000000000000001").unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].name, "Track 11");
    // An id that is not one is never put in a path.
    assert_eq!(
        s.playlist_tracks("../me").map(|v| v.len()),
        Err(ApiError::Other(0))
    );
}

#[test]
fn search_caps_at_10() {
    assert_eq!(SEARCH_LIMIT, 10);
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.path() {
        "/v1/search" => ok(fixture("search.json")),
        _ => (404, Vec::new(), "{}".into()),
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let hits = s.search("céu & mar").unwrap();
    let seen = &fake.seen()[0];
    assert_eq!(seen.query("q").as_deref(), Some("céu & mar"));
    assert_eq!(seen.query("type").as_deref(), Some("track,album,artist"));
    assert_eq!(seen.query("limit").as_deref(), Some("10"));
    let count = |k: HitKind| hits.iter().filter(|h| h.kind == k).count();
    assert_eq!(count(HitKind::Track), 10);
    assert_eq!(count(HitKind::Album), 10);
    assert_eq!(count(HitKind::Artist), 10);
    // Interleaved as the mock-up lists them: a song, an album, an artist.
    let kinds: Vec<HitKind> = hits.iter().take(4).map(|h| h.kind).collect();
    assert_eq!(
        kinds,
        [
            HitKind::Track,
            HitKind::Album,
            HitKind::Artist,
            HitKind::Track
        ]
    );
    assert_eq!(hits[0].name, "Track 21");
    assert_eq!(hits[0].sub, "Artist 21, Artist 121");
    assert_eq!(hits[1].uri, "spotify:album:A000000000000000000041");
    assert_eq!(hits[2].uri, "spotify:artist:R000000000000000000061");
    // A blank query asks nothing.
    assert_eq!(s.search("   ").unwrap().len(), 0);
    assert_eq!(fake.seen().len(), 1);
}

#[test]
fn relay_answers() {
    let dir = tempfile::tempdir().unwrap();
    let state = Pkce::new().unwrap().state;
    let answers: Arc<Mutex<Vec<Answer>>> = Arc::new(Mutex::new(vec![
        (200, Vec::new(), "error=access_denied".into()),
        (200, Vec::new(), "code=CODE-9".into()),
        (404, Vec::new(), String::new()),
    ]));
    let a = answers.clone();
    let fake = Fake::start(Box::new(move |_| a.lock().unwrap().pop().unwrap()));
    let api = curl(dir.path());
    let ep = fake.endpoints();
    assert_eq!(relay(&*api, &ep, &state), Ok(Relay::Waiting));
    assert_eq!(relay(&*api, &ep, &state), Ok(Relay::Code("CODE-9".into())));
    assert_eq!(relay(&*api, &ep, &state), Ok(Relay::Denied));
    for s in fake.seen() {
        assert_eq!(s.method, "GET");
        assert_eq!(s.target, format!("/api/spotify-login/{state}"));
    }
    // Not a state of ours: nothing asked.
    assert_eq!(relay(&*api, &ep, "../x"), Err(ApiError::Other(0)));
    assert_eq!(fake.seen().len(), 3);
}

#[test]
fn tokens_file_mode_0600_and_never_logged() {
    use std::os::unix::fs::PermissionsExt;
    capture_log();
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.path() {
        "/api/token" => ok(fixture("token.json")),
        "/v1/me/tracks" => (401, Vec::new(), fixture("401.json")),
        _ => (500, Vec::new(), "{}".into()),
    }));
    let api = curl(dir.path());
    let t = exchange(&*api, &fake.endpoints(), CLIENT, "CODE-1", "V", NOW).unwrap();
    let link = Link {
        client_id: CLIENT.into(),
        tokens: t,
    };
    webapi::save(dir.path(), &link).unwrap();
    let file = dir.path().join(webapi::FILE);
    assert_eq!(file, dir.path().join("webapi.json"));
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert!(webapi::linked(dir.path()));
    // A session that fails every way it can.
    let mut s = Session::open(dir.path(), api.clone(), fake.endpoints()).unwrap();
    s.set_clock(|| NOW);
    let errors = [s.liked().err(), s.playlists().err(), s.search("x").err()];
    let log = LOG.lock().unwrap().clone();
    for secret in ["ACCESS-PLACEHOLDER", "REFRESH-PLACEHOLDER", "CODE-1"] {
        assert!(!log.contains(secret), "{secret} in the log");
        assert!(!format!("{link:?}").contains(secret));
        assert!(!format!("{errors:?}").contains(secret));
        for e in errors.iter().flatten() {
            assert!(!e.to_string().contains(secret));
        }
    }
    // Nothing of curl's is left behind (its config held the token).
    let left: Vec<PathBuf> = std::fs::read_dir(dir.path().join("tmp"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    // Forgotten: the file is gone.
    webapi::forget(dir.path()).unwrap();
    assert!(!webapi::linked(dir.path()));
    assert!(!file.exists());
}

#[test]
fn fixtures_hold_no_tokens() {
    // Every token in the fixtures is a placeholder: no real access token
    // ("BQ…") or refresh token ("AQ…") was recorded.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/webapi");
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        for k in ["access_token", "refresh_token"] {
            if let Some(t) = v[k].as_str() {
                assert!(t.contains("PLACEHOLDER"), "{}: {k}", e.path().display());
            }
        }
        assert!(!text.contains("\"BQ"), "{}", e.path().display());
        assert!(!text.contains("\"AQ"), "{}", e.path().display());
    }
}

#[test]
fn curl_client_keeps_to_spotify() {
    let dir = tempfile::tempdir().unwrap();
    let api = CurlApi::spotify(dir.path().join("tmp"));
    for url in [
        "http://api.spotify.com/v1/me/tracks",
        "https://example.com/v1/me/tracks",
        "https://api.spotify.com.example.com/v1",
        "https://127.0.0.1/v1",
    ] {
        assert!(!api.allowed(url), "{url}");
    }
    for url in [
        "https://api.spotify.com/v1/me/tracks",
        "https://accounts.spotify.com/api/token",
        "https://arch-r.io/api/spotify-login/ABC",
    ] {
        assert!(api.allowed(url), "{url}");
    }
    let lo = CurlApi::loopback(dir.path().join("tmp"));
    assert!(lo.allowed("http://127.0.0.1:8080/v1"));
    assert!(!lo.allowed("http://192.168.0.2:8080/v1"));
}

#[test]
fn token_life_is_six_months() {
    assert_eq!(TOKEN_LIFE, Duration::from_secs(182 * 86_400));
    let t = tokens(NOW);
    assert!(!webapi::relink_due(&t, NOW));
    assert!(webapi::relink_due(
        &t,
        t.first_login + TOKEN_LIFE.as_secs() + 1
    ));
}

// ------------------------------------------------ the account player
// (mock-ups s33e-s33n, approved 2026-12-15): saved albums, followed
// artists, recently played, an album, an artist.

#[test]
fn scopes_read_follows_and_recents() {
    for s in [
        "playlist-read-private",
        "playlist-read-collaborative",
        "user-library-read",
        "user-follow-read",
        "user-read-recently-played",
    ] {
        assert!(SCOPES.split(' ').any(|x| x == s), "{s}");
    }
}

#[test]
fn saved_albums_parse() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.path() {
        "/v1/me/albums" => ok(fixture("saved-albums.json")),
        _ => (404, Vec::new(), "{}".into()),
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let albums = s.saved_albums().unwrap();
    assert_eq!(albums.len(), 3);
    let a = &albums[0];
    assert_eq!(a.id, "A000000000000000000301");
    assert_eq!(a.uri, "spotify:album:A000000000000000000301");
    assert_eq!(a.name, "Album 301");
    assert_eq!(a.artists, "Artist 300");
    assert_eq!(a.year, "2023");
    assert_eq!(a.kind, AlbumKind::Album);
    assert_eq!(a.total, 11);
    assert_eq!(
        a.image.as_deref(),
        Some("https://i.scdn.co/image/album-301-300")
    );
    assert_eq!(albums[1].year, "2021", "a year-only release date");
    let seen = &fake.seen()[0];
    assert_eq!(seen.query("limit").as_deref(), Some("50"));
    assert_eq!(seen.query("offset").as_deref(), Some("0"));
}

#[test]
fn followed_artists_follow_the_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| {
        match (s.path(), s.query("after").as_deref()) {
            ("/v1/me/following", None) => ok(fixture("following-1.json")),
            ("/v1/me/following", Some("R000000000000000000450")) => ok(fixture("following-2.json")),
            _ => (404, Vec::new(), "{}".into()),
        }
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let artists = s.followed_artists().unwrap();
    assert_eq!(artists.len(), 52);
    assert_eq!(artists[0].name, "Artist 401");
    assert_eq!(artists[0].id, "R000000000000000000401");
    assert_eq!(artists[0].uri, "spotify:artist:R000000000000000000401");
    assert_eq!(
        artists[0].image.as_deref(),
        Some("https://i.scdn.co/image/artist-401-300")
    );
    assert_eq!(artists[51].name, "Artist 452");
    let seen = fake.seen();
    assert_eq!(seen.len(), 2, "the cursor, not the answer's `next`");
    for x in &seen {
        assert_eq!(x.query("type").as_deref(), Some("artist"));
        assert_eq!(x.query("limit").as_deref(), Some("50"));
    }
}

#[test]
fn recently_played_parse() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.path() {
        "/v1/me/player/recently-played" => ok(fixture("recently-played.json")),
        _ => (404, Vec::new(), "{}".into()),
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let played = s.recently_played().unwrap();
    assert_eq!(played.len(), 3);
    assert_eq!(played[0].track.name, "Track 501");
    assert_eq!(played[0].track.ms, 228_000);
    // 2026-12-15T11:56:00Z.
    assert_eq!(played[0].at, 1_797_335_760);
    assert_eq!(
        played[0].context.as_deref(),
        Some("spotify:playlist:P000000000000000000001")
    );
    assert_eq!(played[2].context, None);
    assert_eq!(
        fake.seen()[0].query("limit").as_deref(),
        Some("50"),
        "the most the endpoint gives"
    );
    assert_eq!(
        webapi::parse_time("2026-12-13T09:00:00Z"),
        Some(1_797_152_400)
    );
    assert_eq!(webapi::parse_time("garbage"), None);
}

#[test]
fn album_with_every_track() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| {
        match (s.path(), s.query("offset").as_deref()) {
            ("/v1/albums/A000000000000000000601", _) => ok(fixture("album.json")),
            ("/v1/albums/A000000000000000000601/tracks", Some("50")) => {
                ok(fixture("album-tracks-2.json"))
            }
            _ => (404, Vec::new(), "{}".into()),
        }
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let page = s.album("A000000000000000000601").unwrap();
    assert_eq!(page.album.name, "Album 601");
    assert_eq!(page.album.artists, "Artist 601");
    assert_eq!(page.album.total, 52);
    assert_eq!(page.tracks.len(), 52);
    let t = &page.tracks[0];
    assert_eq!(t.name, "Track 601");
    assert_eq!(t.uri, "spotify:track:T000000000000000000601");
    assert_eq!(t.album, "Album 601", "the album's own name");
    assert_eq!(
        t.image.as_deref(),
        Some("https://i.scdn.co/image/album-601-300"),
        "the album's picture"
    );
    assert_eq!(page.tracks[51].name, "Track 652");
    assert_eq!(fake.seen().len(), 2);
    assert_eq!(
        s.album("../x").map(|p| p.tracks.len()),
        Err(ApiError::Other(0))
    );
}

#[test]
fn artist_page_from_albums_and_a_search() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.path() {
        "/v1/artists/R000000000000000000701" => ok(fixture("artist.json")),
        "/v1/artists/R000000000000000000701/albums" => ok(fixture("artist-albums.json")),
        "/v1/search" => ok(fixture("artist-search.json")),
        _ => (404, Vec::new(), "{}".into()),
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let page = s.artist("R000000000000000000701").unwrap();
    assert_eq!(page.artist.name, "Artist 701");
    assert_eq!(page.total, 3, "the releases' total");
    assert_eq!(page.releases.len(), 3);
    assert_eq!(page.releases[2].kind, AlbumKind::Single);
    assert_eq!(page.releases[0].year, "2024");
    // Only the artist's songs: the search's other artist is left out.
    let names: Vec<&str> = page.songs.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Track 721", "Track 723"]);
    let seen = fake.seen();
    let albums = seen.iter().find(|x| x.path().ends_with("/albums")).unwrap();
    assert_eq!(
        albums.query("include_groups").as_deref(),
        Some("album,single")
    );
    let search = seen.iter().find(|x| x.path() == "/v1/search").unwrap();
    assert_eq!(search.query("q").as_deref(), Some("artist:\"Artist 701\""));
    assert_eq!(search.query("type").as_deref(), Some("track"));
    assert_eq!(search.query("limit").as_deref(), Some("10"));
    // No top tracks, no followers (removed from the Web API, Feb 2026).
    assert!(seen.iter().all(|x| !x.path().contains("top-tracks")));
    assert_eq!(s.artist("a/b").map(|p| p.total), Err(ApiError::Other(0)));
}

#[test]
fn release_count_asks_one() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| match s.path() {
        "/v1/artists/R000000000000000000701/albums" => ok(fixture("artist-albums.json")),
        _ => (404, Vec::new(), "{}".into()),
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    assert_eq!(s.release_count("R000000000000000000701"), Ok(3));
    assert_eq!(fake.seen()[0].query("limit").as_deref(), Some("1"));
}

#[test]
fn playlist_owner_and_description() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::start(Box::new(|s| {
        match (s.path(), s.query("offset").as_deref()) {
            ("/v1/me/playlists", Some("0")) => ok(fixture("playlists-1.json")),
            ("/v1/me/playlists", Some("50")) => ok(fixture("playlists-2.json")),
            _ => (404, Vec::new(), "{}".into()),
        }
    }));
    let mut s = session(&fake, dir.path(), NOW + 3000);
    let lists = s.playlists().unwrap();
    assert_eq!(lists[0].owner, "Owner 1");
    assert_eq!(
        webapi::plain("Para <a href=\"spotify:x\">acordar</a> &amp; caf&#x27;e"),
        "Para acordar & caf'e"
    );
}
