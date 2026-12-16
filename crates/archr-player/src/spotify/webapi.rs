//! The Spotify library through the Web API (plan 4, Task 8): the user's
//! own app on developer.spotify.com (its Client ID, no secret: PKCE with
//! S256), the login on the phone through arch-r.io's relay page, the
//! tokens in `<spotify root>/webapi.json` (0600), and the few calls the
//! library screens make: playlists, liked songs, a playlist's tracks,
//! search. Every request goes through [`Api`] (the system curl on the
//! console, [`CurlApi`]); the tokens travel in curl's config on its stdin,
//! never in argv, a log line or an error text.
//!
//! The Web API as changed in February 2026: a playlist's `items` (once
//! `tracks`), `GET /playlists/{id}/items`, search at most 10 a type, and a
//! development-mode app works for its Premium owner and at most 5 users.
use archr_scraper::{encode, NetError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Where Spotify sends the phone after the login: arch-r.io's relay page
/// (it leaves the code for the console under the login's state). The user
/// adds it to their app's redirect URIs.
pub const REDIRECT: &str = "https://arch-r.io/spotify/callback/";
/// Read-only: the user's playlists (also collaborative), liked songs and
/// saved albums, the artists they follow and what they played lately.
pub const SCOPES: &str = "playlist-read-private playlist-read-collaborative user-library-read user-follow-read user-read-recently-played";
/// Search answers at most 10 of each type (February 2026).
pub const SEARCH_LIMIT: u32 = 10;
/// Playlists, liked songs and a playlist's tracks are read 50 at a time.
pub const PAGE: u32 = 50;
/// The refresh token lasts six months from the first login; then Spotify
/// asks for the login again (S33d's note).
pub const TOKEN_LIFE: Duration = Duration::from_secs(182 * 86_400);
/// The tokens' file under the Spotify root (`archr-error-report` replaces
/// its `access` and `refresh` by `<secret>`).
pub const FILE: &str = "webapi.json";
/// The most entries one list keeps (a few thousand liked songs fit).
pub const MAX_ITEMS: usize = 2000;
/// The largest answer read.
pub const MAX_BODY: u64 = 4 * 1024 * 1024;
/// How often S33d asks the relay for the login's answer, and for how long.
pub const RELAY_EVERY: Duration = Duration::from_secs(3);
pub const RELAY_FOR: Duration = Duration::from_secs(600);

const AUTHORIZE: &str = "https://accounts.spotify.com/authorize";
/// The hosts the console's client reaches (https only).
pub const HOSTS: &[&str] = &["accounts.spotify.com", "api.spotify.com", "arch-r.io"];
/// The relay's names: 52 of these (260 bits; nginx's location matches
/// `[2-9A-HJ-NP-Z]{52}`, as the Itch.io login's).
const STATE_LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const STATE_LEN: usize = 52;
/// RFC 7636's unreserved characters (64 of them: no modulo bias).
const VERIFIER_LETTERS: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const VERIFIER_LEN: usize = 64;

/// Where the requests go: Spotify's and arch-r.io's, or a test server's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    /// `…/api/token`.
    pub accounts: String,
    /// `…/me/playlists` and the rest (`https://api.spotify.com/v1`).
    pub api: String,
    /// The relay, ending in `/`: `<relay><state>`.
    pub relay: String,
}

impl Endpoints {
    pub fn spotify() -> Self {
        Endpoints {
            accounts: "https://accounts.spotify.com".into(),
            api: "https://api.spotify.com/v1".into(),
            relay: "https://arch-r.io/api/spotify-login/".into(),
        }
    }
}

/// One login's PKCE pair and its state.
#[derive(Clone)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

impl fmt::Debug for Pkce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pkce(<secret>)")
    }
}

impl Pkce {
    pub fn new() -> io::Result<Self> {
        let pick = |letters: &[u8], n: usize| -> io::Result<String> {
            let mask = letters.len() - 1;
            Ok(random(n)?
                .iter()
                .map(|b| letters[usize::from(*b) & mask] as char)
                .collect())
        };
        let verifier = pick(VERIFIER_LETTERS, VERIFIER_LEN)?;
        Ok(Pkce {
            challenge: Self::challenge_of(&verifier),
            state: pick(STATE_LETTERS, STATE_LEN)?,
            verifier,
        })
    }

    /// `BASE64URL(SHA256(verifier))`, no padding (S256).
    pub fn challenge_of(verifier: &str) -> String {
        base64url(&Sha256::digest(verifier.as_bytes()))
    }
}

/// `n` bytes from getrandom.
fn random(n: usize) -> io::Result<Vec<u8>> {
    let mut out = vec![0u8; n];
    let mut got = 0;
    while got < n {
        // SAFETY: the pointer and length are those of `out`'s rest.
        let r = unsafe { libc::getrandom(out[got..].as_mut_ptr().cast(), n - got, 0) };
        if r < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        got += r as usize;
    }
    Ok(out)
}

fn base64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 2);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        let chars = c.len() + 1;
        for i in 0..chars {
            out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// The address the phone opens after the Client ID (Spotify's login).
pub fn authorize_url(client_id: &str, state: &str, challenge: &str) -> String {
    format!(
        "{AUTHORIZE}?client_id={}&response_type=code&redirect_uri={}&code_challenge_method=S256&code_challenge={}&state={}&scope={}",
        encode(client_id),
        encode(REDIRECT),
        encode(challenge),
        encode(state),
        encode(SCOPES)
    )
}

/// What went wrong, in terms the screens act on. No text of it holds a
/// token, a code or an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiError {
    /// The login is no longer good (refused refresh, revoked, six months
    /// passed): S33d again.
    Relink,
    /// Spotify asked to wait this many seconds.
    RateLimited {
        retry_after: u32,
    },
    Network,
    /// Any other answer (0: refused before asking, or unreadable).
    Other(u16),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Relink => f.write_str("the Spotify login must be done again"),
            ApiError::RateLimited { retry_after } => {
                write!(f, "Spotify asked to wait {retry_after} s")
            }
            ApiError::Network => f.write_str("Spotify could not be reached"),
            ApiError::Other(code) => write!(f, "Spotify answered {code}"),
        }
    }
}

impl std::error::Error for ApiError {}

// ------------------------------------------------------------ transport

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One request: a bearer token or a form (URL-encoded) as needed.
pub struct Req<'a> {
    pub method: Method,
    pub url: &'a str,
    pub bearer: Option<&'a str>,
    pub form: Option<&'a str>,
}

pub struct Resp {
    pub status: u16,
    /// `Retry-After`, in seconds, when the answer had one.
    pub retry_after: Option<u32>,
    pub body: Vec<u8>,
}

/// The seam every Web API request goes through. Implementations never
/// log or return the URL, the token or the form.
pub trait Api: Send + Sync {
    fn send(&self, req: &Req) -> Result<Resp, NetError>;
}

/// The system curl (TLS and CA certificates of the image), as
/// `archr_scraper::Curl` runs it: everything (URL, token, form) in the
/// config on stdin, no inherited environment, no redirects, https to
/// [`HOSTS`] only (or the loopback, for tests).
pub struct CurlApi {
    tmp: PathBuf,
    user_agent: String,
    loopback: bool,
}

impl CurlApi {
    /// The console's: Spotify's hosts and arch-r.io, https only;
    /// temporary files in `tmp` (removed with each request).
    pub fn spotify(tmp: PathBuf) -> Self {
        CurlApi {
            tmp,
            user_agent: crate::net::user_agent(),
            loopback: false,
        }
    }

    /// Tests': `http://127.0.0.1:<port>` only.
    pub fn loopback(tmp: PathBuf) -> Self {
        CurlApi {
            loopback: true,
            ..Self::spotify(tmp)
        }
    }

    /// Whether a request to `url` may leave.
    pub fn allowed(&self, url: &str) -> bool {
        let (scheme, rest) = match url.split_once("://") {
            Some(p) => p,
            None => return false,
        };
        let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
        if host_port.contains('@') || url.chars().any(|c| c.is_control() || c == ' ') {
            return false;
        }
        if self.loopback {
            let Some(port) = host_port.strip_prefix("127.0.0.1:") else {
                return false;
            };
            return scheme == "http" && port.parse::<u16>().is_ok();
        }
        scheme == "https" && HOSTS.contains(&host_port)
    }
}

static SEQ: AtomicU64 = AtomicU64::new(0);

/// A file of ours under `dir` (0600, created new), removed when dropped.
struct TempFile(PathBuf);

impl TempFile {
    fn new(dir: &Path, tag: &str) -> io::Result<(Self, fs::File)> {
        fs::create_dir_all(dir)?;
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let salt = random(4)?;
        let path = dir.join(format!(
            "webapi-{}-{n}-{:02x}{:02x}{:02x}{:02x}.{tag}",
            std::process::id(),
            salt[0],
            salt[1],
            salt[2],
            salt[3]
        ));
        let f = fs::OpenOptions::new()
            .write(true)
            .read(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        Ok((TempFile(path), f))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A curl config value; control characters would end the line.
fn quoted(text: &str) -> Result<String, NetError> {
    if text.chars().any(char::is_control) {
        return Err(NetError::Failed);
    }
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// `Retry-After` of the last header block curl dumped (seconds only: the
/// Web API sends no dates).
fn retry_after(head: &str) -> Option<u32> {
    let last = head.rsplit("\r\n\r\n").find(|b| !b.trim().is_empty())?;
    last.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case("retry-after")
            .then(|| v.trim().parse().ok())
            .flatten()
    })
}

impl Api for CurlApi {
    fn send(&self, req: &Req) -> Result<Resp, NetError> {
        if !self.allowed(req.url) {
            return Err(NetError::Failed);
        }
        fn fail<E>(_: E) -> NetError {
            NetError::Failed
        }
        let (body_file, mut body_f) = TempFile::new(&self.tmp, "body").map_err(fail)?;
        let (head_file, mut head_f) = TempFile::new(&self.tmp, "head").map_err(fail)?;
        let mut config = format!(
            "user-agent = {}\nurl = {}\noutput = {}\ndump-header = {}\nwrite-out = \"%{{http_code}}\"\n",
            quoted(&self.user_agent)?,
            quoted(req.url)?,
            quoted(&body_file.0.to_string_lossy())?,
            quoted(&head_file.0.to_string_lossy())?,
        );
        if let Some(token) = req.bearer {
            config += &format!(
                "header = {}\n",
                quoted(&format!("Authorization: Bearer {token}"))?
            );
        }
        match (req.method, req.form) {
            (Method::Post, Some(form)) => config += &format!("data = {}\n", quoted(form)?),
            (Method::Post, None) => config += "data = \"\"\n",
            (Method::Get, _) => {}
        }
        let mut command = Command::new("curl");
        command
            .args([
                "-q",
                "-s",
                "--globoff",
                "--max-redirs",
                "0",
                "--proto",
                if self.loopback { "=http" } else { "=https" },
                "--connect-timeout",
                "10",
                "--max-time",
                "20",
                "--max-filesize",
                &MAX_BODY.to_string(),
                "-K",
                "-",
            ])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for key in ["PATH", "SSL_CERT_FILE", "SSL_CERT_DIR"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let mut child = command.spawn().map_err(fail)?;
        let written = child
            .stdin
            .take()
            .ok_or(NetError::Failed)
            .and_then(|mut s| s.write_all(config.as_bytes()).map_err(fail));
        // The config held the token: gone from memory now.
        // SAFETY: zero bytes are valid UTF-8.
        unsafe { config.as_bytes_mut() }.fill(0);
        let out = child.wait_with_output().map_err(fail)?;
        written?;
        match out.status.code() {
            Some(0) => {}
            Some(28) => return Err(NetError::Timeout),
            _ => return Err(NetError::Failed),
        }
        let status: u16 = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .map_err(fail)?;
        let mut head = String::new();
        let _ = (&mut head_f).take(64 * 1024).read_to_string(&mut head);
        let mut body = Vec::new();
        (&mut body_f)
            .take(MAX_BODY + 1)
            .read_to_end(&mut body)
            .map_err(fail)?;
        if body.len() as u64 > MAX_BODY {
            return Err(NetError::Failed);
        }
        Ok(Resp {
            status,
            retry_after: retry_after(&head),
            body,
        })
    }
}

// ------------------------------------------------------------ tokens

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    /// Unix seconds.
    pub expires_at: u64,
    /// Unix seconds of the login (the six months count from it).
    pub first_login: u64,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tokens")
            .field("expires_at", &self.expires_at)
            .field("first_login", &self.first_login)
            .finish_non_exhaustive()
    }
}

/// What `webapi.json` holds: the app's Client ID and the tokens (flat:
/// `.access` and `.refresh` at the top, as the error reports scrub them).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub client_id: String,
    #[serde(flatten)]
    pub tokens: Tokens,
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("tokens", &self.tokens)
            .finish_non_exhaustive()
    }
}

/// The six months since the first login passed (S10k may say so).
pub fn relink_due(t: &Tokens, now: u64) -> bool {
    now > t.first_login.saturating_add(TOKEN_LIFE.as_secs())
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The link saved under `root`, if any.
pub fn load(root: &Path) -> Option<Link> {
    let f = fs::File::open(root.join(FILE)).ok()?;
    let mut text = Vec::new();
    f.take(64 * 1024).read_to_end(&mut text).ok()?;
    let link = serde_json::from_slice(&text).ok();
    text.fill(0);
    link
}

/// The library is linked (`webapi.json` readable).
pub fn linked(root: &Path) -> bool {
    load(root).is_some()
}

/// Writes `webapi.json` (0600, replaced whole).
pub fn save(root: &Path, link: &Link) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let tmp = root.join(format!("{FILE}.tmp"));
    let _ = fs::remove_file(&tmp);
    let mut text = serde_json::to_vec(link).map_err(io::Error::other)?;
    let written = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(&text)?;
        f.sync_all()?;
        fs::rename(&tmp, root.join(FILE))
    })();
    text.fill(0);
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// Unlinks the library (S10k, or Spotify forgotten).
pub fn forget(root: &Path) -> io::Result<()> {
    match fs::remove_file(root.join(FILE)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn net(_: NetError) -> ApiError {
    ApiError::Network
}

/// A 429's wait: its `Retry-After`, else 5 s; never more than an hour.
fn wait_of(r: &Resp) -> u32 {
    r.retry_after.unwrap_or(5).clamp(1, 3600)
}

/// The token endpoint's answer.
fn token_answer(r: Resp, old: Option<&Tokens>, now: u64) -> Result<Tokens, ApiError> {
    match r.status {
        200 => {}
        429 => {
            return Err(ApiError::RateLimited {
                retry_after: wait_of(&r),
            })
        }
        400 | 401 => {
            let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
            return Err(match v["error"].as_str() {
                Some("invalid_grant" | "invalid_client" | "unauthorized_client") => {
                    ApiError::Relink
                }
                _ => ApiError::Other(r.status),
            });
        }
        s => return Err(ApiError::Other(s)),
    }
    let v: Value = serde_json::from_slice(&r.body).map_err(|_| ApiError::Other(0))?;
    let access = v["access_token"].as_str().ok_or(ApiError::Other(0))?;
    let refresh = match (v["refresh_token"].as_str(), old) {
        (Some(r), _) => r.to_owned(),
        (None, Some(o)) => o.refresh.clone(),
        (None, None) => return Err(ApiError::Other(0)),
    };
    Ok(Tokens {
        access: access.to_owned(),
        refresh,
        expires_at: now + v["expires_in"].as_u64().unwrap_or(3600),
        first_login: old.map_or(now, |o| o.first_login),
    })
}

/// Trades the login's code for tokens (PKCE: the verifier, no secret).
pub fn exchange(
    api: &dyn Api,
    ep: &Endpoints,
    client_id: &str,
    code: &str,
    verifier: &str,
    now: u64,
) -> Result<Tokens, ApiError> {
    let mut form = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
        encode(code),
        encode(REDIRECT),
        encode(client_id),
        encode(verifier)
    );
    let url = format!("{}/api/token", ep.accounts);
    let r = api.send(&Req {
        method: Method::Post,
        url: &url,
        bearer: None,
        form: Some(&form),
    });
    // SAFETY: zero bytes are valid UTF-8.
    unsafe { form.as_bytes_mut() }.fill(0);
    let t = token_answer(r.map_err(net)?, None, now);
    if let Err(e) = &t {
        log::warn!("spotify webapi: login failed: {e}");
    }
    t
}

/// New tokens from the refresh token; `invalid_grant` is [`ApiError::Relink`].
pub fn refresh(
    api: &dyn Api,
    ep: &Endpoints,
    client_id: &str,
    t: &Tokens,
    now: u64,
) -> Result<Tokens, ApiError> {
    let mut form = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        encode(&t.refresh),
        encode(client_id)
    );
    let url = format!("{}/api/token", ep.accounts);
    let r = api.send(&Req {
        method: Method::Post,
        url: &url,
        bearer: None,
        form: Some(&form),
    });
    // SAFETY: zero bytes are valid UTF-8.
    unsafe { form.as_bytes_mut() }.fill(0);
    token_answer(r.map_err(net)?, Some(t), now)
}

/// What the relay holds for a login.
#[derive(Clone, PartialEq, Eq)]
pub enum Relay {
    /// Nothing yet (404).
    Waiting,
    /// The phone came back with a code.
    Code(String),
    /// The user said no (or Spotify refused).
    Denied,
}

impl fmt::Debug for Relay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Relay::Waiting => f.write_str("Waiting"),
            Relay::Code(_) => f.write_str("Code(<secret>)"),
            Relay::Denied => f.write_str("Denied"),
        }
    }
}

fn state_ok(state: &str) -> bool {
    state.len() == STATE_LEN && state.bytes().all(|b| STATE_LETTERS.contains(&b))
}

/// Asks the relay for `state`'s answer (S33d, every [`RELAY_EVERY`]).
pub fn relay(api: &dyn Api, ep: &Endpoints, state: &str) -> Result<Relay, ApiError> {
    if !state_ok(state) {
        return Err(ApiError::Other(0));
    }
    let url = format!("{}{state}", ep.relay);
    let r = api
        .send(&Req {
            method: Method::Get,
            url: &url,
            bearer: None,
            form: None,
        })
        .map_err(net)?;
    match r.status {
        404 => Ok(Relay::Waiting),
        200 => {
            let text = String::from_utf8_lossy(&r.body);
            let text = text.trim();
            if let Some(code) = text.strip_prefix("code=") {
                let good = !code.is_empty()
                    && code.len() <= 2048
                    && code
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b));
                return if good {
                    Ok(Relay::Code(code.to_owned()))
                } else {
                    Err(ApiError::Other(0))
                };
            }
            if text.starts_with("error=") {
                return Ok(Relay::Denied);
            }
            Err(ApiError::Other(0))
        }
        429 => Err(ApiError::RateLimited {
            retry_after: wait_of(&r),
        }),
        s => Err(ApiError::Other(s)),
    }
}

// ------------------------------------------------------------ library

/// One of the user's playlists (S33a).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Playlist {
    pub id: String,
    pub uri: String,
    pub name: String,
    /// Its tracks.
    pub total: u32,
    /// Spotify's picture of it (its own 2x2 mosaic for most).
    pub image: Option<String>,
    /// Its owner's name (S33k's "Playlist de ...").
    pub owner: String,
    /// Its description as plain text (Spotify's may hold links and
    /// entities).
    pub description: String,
}

/// What kind of release an album is (S33f's "Álbum · 2023").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AlbumKind {
    #[default]
    Album,
    Single,
    Compilation,
}

/// An album or a single (S33h's rows, S33e's shelf, S33f).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Album {
    pub id: String,
    pub uri: String,
    pub name: String,
    /// The artists, joined by ", ".
    pub artists: String,
    /// The release's year ("" when Spotify gives none).
    pub year: String,
    pub kind: AlbumKind,
    /// Its tracks.
    pub total: u32,
    pub image: Option<String>,
}

/// An artist (S33i's rows, S33e).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Artist {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub image: Option<String>,
}

/// A track played lately (S33j).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Played {
    pub track: Track,
    /// Unix seconds.
    pub at: u64,
    /// What it played from (a playlist's or an album's URI).
    pub context: Option<String>,
}

/// An album opened (S33f): the album and every track of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumPage {
    pub album: Album,
    pub tracks: Vec<Track>,
}

/// An artist opened (S33e). Since February 2026 the Web API gives no
/// followers and no top tracks: the songs are a search for the artist
/// (its own only), the shelf its albums and singles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtistPage {
    pub artist: Artist,
    pub releases: Vec<Album>,
    /// How many releases Spotify counts (the subtitle).
    pub total: u32,
    pub songs: Vec<Track>,
}

/// A track (S33b's rows).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub uri: String,
    pub name: String,
    /// The artists, joined by ", ".
    pub artists: String,
    pub album: String,
    pub ms: u64,
    pub image: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    Track,
    Album,
    Artist,
}

/// A search result (S33c).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub kind: HitKind,
    pub uri: String,
    pub name: String,
    /// The artists of a track or an album; empty for an artist.
    pub sub: String,
    pub image: Option<String>,
}

/// A Spotify id: letters and digits only (what goes into a path).
pub fn id_ok(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The picture to ask for: the smallest at least 300 px wide, else the
/// first (Spotify lists them widest first).
fn image(v: &Value) -> Option<String> {
    let list = v.as_array()?;
    let url = |i: &Value| i["url"].as_str().map(str::to_owned);
    list.iter()
        .filter(|i| i["width"].as_u64().is_some_and(|w| w >= 300))
        .min_by_key(|i| i["width"].as_u64().unwrap_or(u64::MAX))
        .and_then(url)
        .or_else(|| list.first().and_then(url))
}

fn artists(v: &Value) -> String {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

fn track_of(v: &Value) -> Option<Track> {
    let uri = v["uri"].as_str()?;
    if v["is_local"].as_bool() == Some(true) || !uri.starts_with("spotify:track:") {
        return None;
    }
    Some(Track {
        uri: uri.to_owned(),
        name: v["name"].as_str()?.to_owned(),
        artists: artists(&v["artists"]),
        album: v["album"]["name"].as_str().unwrap_or_default().to_owned(),
        ms: v["duration_ms"].as_u64().unwrap_or(0),
        image: image(&v["album"]["images"]),
    })
}

/// Spotify's description as plain text: tags out, the usual entities in.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    let mut done = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(at) = rest.find('&') {
        done.push_str(&rest[..at]);
        rest = &rest[at..];
        let named = rest.find(';').filter(|e| *e <= 10).and_then(|e| {
            let name = &rest[1..e];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            c.map(|c| (c, e))
        });
        match named {
            Some((c, e)) => {
                done.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                done.push('&');
                rest = &rest[1..];
            }
        }
    }
    done.push_str(rest);
    done.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `2026-12-15T11:56:00.000Z` in Unix seconds (UTC only: the Web API's).
pub fn parse_time(text: &str) -> Option<u64> {
    let b = text.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || !text.ends_with('Z') {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let s = text.get(r)?;
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())
            .flatten()
    };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + sec).ok()
}

fn album_of(v: &Value) -> Option<Album> {
    let uri = v["uri"].as_str()?;
    if !uri.starts_with("spotify:album:") {
        return None;
    }
    let year = v["release_date"]
        .as_str()
        .and_then(|d| d.get(..4))
        .filter(|y| y.bytes().all(|c| c.is_ascii_digit()))
        .unwrap_or_default();
    Some(Album {
        id: v["id"].as_str()?.to_owned(),
        uri: uri.to_owned(),
        name: v["name"].as_str()?.to_owned(),
        artists: artists(&v["artists"]),
        year: year.to_owned(),
        kind: match v["album_type"].as_str() {
            Some("single") => AlbumKind::Single,
            Some("compilation") => AlbumKind::Compilation,
            _ => AlbumKind::Album,
        },
        total: v["total_tracks"]
            .as_u64()
            .unwrap_or(0)
            .min(u64::from(u32::MAX)) as u32,
        image: image(&v["images"]),
    })
}

fn artist_of(v: &Value) -> Option<Artist> {
    let uri = v["uri"].as_str()?;
    if !uri.starts_with("spotify:artist:") {
        return None;
    }
    Some(Artist {
        id: v["id"].as_str()?.to_owned(),
        uri: uri.to_owned(),
        name: v["name"].as_str()?.to_owned(),
        image: image(&v["images"]),
    })
}

fn playlist_of(v: &Value) -> Option<Playlist> {
    let id = v["id"].as_str()?;
    let count = if v["items"].is_object() {
        &v["items"]["total"]
    } else {
        &v["tracks"]["total"]
    };
    Some(Playlist {
        id: id.to_owned(),
        uri: v["uri"].as_str()?.to_owned(),
        name: v["name"].as_str()?.to_owned(),
        total: count.as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32,
        image: image(&v["images"]),
        owner: v["owner"]["display_name"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        description: plain(v["description"].as_str().unwrap_or_default()),
    })
}

fn hit_of(kind: HitKind, v: &Value) -> Option<Hit> {
    let (sub, image) = match kind {
        HitKind::Track => (artists(&v["artists"]), image(&v["album"]["images"])),
        HitKind::Album => (artists(&v["artists"]), image(&v["images"])),
        HitKind::Artist => (String::new(), image(&v["images"])),
    };
    Some(Hit {
        kind,
        uri: v["uri"].as_str()?.to_owned(),
        name: v["name"].as_str()?.to_owned(),
        sub,
        image,
    })
}

/// The linked library: every call refreshes the access token when it is
/// about to expire (and once after a 401), saves new tokens, and keeps a
/// 429's wait (no request before it passes). A refused login forgets the
/// link (the screens go to S33d).
pub struct Session {
    root: PathBuf,
    link: Link,
    api: Arc<dyn Api>,
    ep: Endpoints,
    clock: fn() -> u64,
    wait_until: u64,
    liked_total: Option<u32>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session(<secret>)")
    }
}

impl Session {
    /// The library linked under `root`, or None.
    pub fn open(root: &Path, api: Arc<dyn Api>, ep: Endpoints) -> Option<Self> {
        Some(Session {
            root: root.to_path_buf(),
            link: load(root)?,
            api,
            ep,
            clock: now,
            wait_until: 0,
            liked_total: None,
        })
    }

    /// The time it reads (tests).
    pub fn set_clock(&mut self, clock: fn() -> u64) {
        self.clock = clock;
    }

    /// How many liked songs the last [`Session::liked`] counted.
    pub fn liked_total(&self) -> Option<u32> {
        self.liked_total
    }

    fn renew(&mut self, now: u64) -> Result<(), ApiError> {
        match refresh(
            &*self.api,
            &self.ep,
            &self.link.client_id,
            &self.link.tokens,
            now,
        ) {
            Ok(t) => {
                self.link.tokens = t;
                if let Err(e) = save(&self.root, &self.link) {
                    log::warn!("spotify webapi: cannot save the tokens: {}", e.kind());
                }
                Ok(())
            }
            Err(e) => Err(self.failed(e, now)),
        }
    }

    /// Keeps what an error asks for: a 429's wait, a refused login
    /// forgotten.
    fn failed(&mut self, e: ApiError, now: u64) -> ApiError {
        match e {
            ApiError::RateLimited { retry_after } => {
                self.wait_until = now + u64::from(retry_after);
            }
            ApiError::Relink => {
                log::info!("spotify webapi: the login was refused, unlinked");
                let _ = forget(&self.root);
            }
            _ => {}
        }
        e
    }

    /// `GET <api><path>` as JSON.
    fn get(&mut self, path: &str) -> Result<Value, ApiError> {
        let now = (self.clock)();
        if now < self.wait_until {
            return Err(ApiError::RateLimited {
                retry_after: (self.wait_until - now) as u32,
            });
        }
        if self.link.tokens.expires_at <= now + 60 {
            self.renew(now)?;
        }
        let url = format!("{}{path}", self.ep.api);
        let mut renewed = false;
        loop {
            let r = self
                .api
                .send(&Req {
                    method: Method::Get,
                    url: &url,
                    bearer: Some(&self.link.tokens.access),
                    form: None,
                })
                .map_err(net)?;
            let e = match r.status {
                200..=299 => {
                    return serde_json::from_slice(&r.body).map_err(|_| ApiError::Other(0));
                }
                401 if !renewed => {
                    renewed = true;
                    self.renew(now)?;
                    continue;
                }
                401 => ApiError::Relink,
                429 => ApiError::RateLimited {
                    retry_after: wait_of(&r),
                },
                s => ApiError::Other(s),
            };
            return Err(self.failed(e, now));
        }
    }

    /// Every page of `path` (`limit` 50, `offset` counted here: the
    /// answers' `next` addresses are never followed), at most
    /// [`MAX_ITEMS`]; the list and its `total`.
    fn paged<T>(
        &mut self,
        path: &str,
        parse: impl Fn(&Value) -> Option<T>,
    ) -> Result<(Vec<T>, u32), ApiError> {
        let mut out = Vec::new();
        let mut offset = 0u32;
        let total = loop {
            let sep = if path.contains('?') { '&' } else { '?' };
            let v = self.get(&format!("{path}{sep}limit={PAGE}&offset={offset}"))?;
            let items = v["items"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            let total = v["total"].as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32;
            out.extend(items.iter().filter_map(&parse));
            offset += PAGE;
            if items.is_empty() || offset >= total || out.len() >= MAX_ITEMS {
                break total;
            }
        };
        out.truncate(MAX_ITEMS);
        Ok((out, total))
    }

    /// The user's playlists (theirs and followed), in Spotify's order.
    pub fn playlists(&mut self) -> Result<Vec<Playlist>, ApiError> {
        self.paged("/me/playlists", |v| playlist_of(v))
            .map(|(l, _)| l)
            .inspect_err(|e| log::info!("spotify webapi: playlists: {e}"))
    }

    /// The liked songs, newest first.
    pub fn liked(&mut self) -> Result<Vec<Track>, ApiError> {
        let (list, total) = self
            .paged("/me/tracks", |v| track_of(&v["track"]))
            .inspect_err(|e| log::info!("spotify webapi: liked songs: {e}"))?;
        self.liked_total = Some(total);
        Ok(list)
    }

    /// How many liked songs (one entry asked: S33a's count).
    pub fn liked_count(&mut self) -> Result<u32, ApiError> {
        let v = self.get("/me/tracks?limit=1&offset=0")?;
        let n = v["total"].as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32;
        self.liked_total = Some(n);
        Ok(n)
    }

    /// A playlist's tracks (only the user's own playlists list them).
    pub fn playlist_tracks(&mut self, id: &str) -> Result<Vec<Track>, ApiError> {
        if !id_ok(id) {
            return Err(ApiError::Other(0));
        }
        self.paged(&format!("/playlists/{id}/items"), |v| {
            let item = if v["item"].is_object() {
                &v["item"]
            } else {
                &v["track"]
            };
            track_of(item)
        })
        .map(|(l, _)| l)
        .inspect_err(|e| log::info!("spotify webapi: playlist tracks: {e}"))
    }

    /// Tracks, albums and artists for `q`, [`SEARCH_LIMIT`] of each,
    /// interleaved (a song, an album, an artist, ...).
    pub fn search(&mut self, q: &str) -> Result<Vec<Hit>, ApiError> {
        let q = q.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let v = self
            .get(&format!(
                "/search?q={}&type=track,album,artist&limit={SEARCH_LIMIT}",
                encode(q)
            ))
            .inspect_err(|e| log::info!("spotify webapi: search: {e}"))?;
        let list = |key: &str, kind| -> Vec<Hit> {
            v[key]["items"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| hit_of(kind, x))
                        .take(SEARCH_LIMIT as usize)
                        .collect()
                })
                .unwrap_or_default()
        };
        let groups = [
            list("tracks", HitKind::Track),
            list("albums", HitKind::Album),
            list("artists", HitKind::Artist),
        ];
        let mut out = Vec::new();
        for i in 0..SEARCH_LIMIT as usize {
            for g in &groups {
                if let Some(h) = g.get(i) {
                    out.push(h.clone());
                }
            }
        }
        Ok(out)
    }

    /// The albums the user saved, newest first.
    pub fn saved_albums(&mut self) -> Result<Vec<Album>, ApiError> {
        self.paged("/me/albums", |v| album_of(&v["album"]))
            .map(|(l, _)| l)
            .inspect_err(|e| log::info!("spotify webapi: saved albums: {e}"))
    }

    /// The artists the user follows (cursor-paged: `after` is the last
    /// artist's id, never the answer's `next` address).
    pub fn followed_artists(&mut self) -> Result<Vec<Artist>, ApiError> {
        let mut out = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let mut path = format!("/me/following?type=artist&limit={PAGE}");
            if let Some(a) = &after {
                path += &format!("&after={}", encode(a));
            }
            let v = self
                .get(&path)
                .inspect_err(|e| log::info!("spotify webapi: followed artists: {e}"))?;
            let page = &v["artists"];
            let items = page["items"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            out.extend(items.iter().filter_map(artist_of));
            let next = page["cursors"]["after"]
                .as_str()
                .filter(|a| id_ok(a))
                .map(str::to_owned);
            if items.is_empty() || next.is_none() || next == after || out.len() >= MAX_ITEMS {
                break;
            }
            after = next;
        }
        out.truncate(MAX_ITEMS);
        Ok(out)
    }

    /// The last 50 tracks played on the account (the most the endpoint
    /// gives), newest first.
    pub fn recently_played(&mut self) -> Result<Vec<Played>, ApiError> {
        let v = self
            .get(&format!("/me/player/recently-played?limit={PAGE}"))
            .inspect_err(|e| log::info!("spotify webapi: recently played: {e}"))?;
        Ok(v["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .filter_map(|i| {
                Some(Played {
                    track: track_of(&i["track"])?,
                    at: i["played_at"].as_str().and_then(parse_time).unwrap_or(0),
                    context: i["context"]["uri"]
                        .as_str()
                        .filter(|u| u.starts_with("spotify:"))
                        .map(str::to_owned),
                })
            })
            .collect())
    }

    /// An album and every track of it (the album's first 50, then
    /// `/albums/{id}/tracks` 50 at a time).
    pub fn album(&mut self, id: &str) -> Result<AlbumPage, ApiError> {
        if !id_ok(id) {
            return Err(ApiError::Other(0));
        }
        let v = self
            .get(&format!("/albums/{id}"))
            .inspect_err(|e| log::info!("spotify webapi: album: {e}"))?;
        let mut album = album_of(&v).ok_or(ApiError::Other(0))?;
        let parse = |list: &Value| -> Vec<Track> {
            list.as_array()
                .map(|a| a.iter().filter_map(track_of).collect())
                .unwrap_or_default()
        };
        let total = v["tracks"]["total"]
            .as_u64()
            .unwrap_or(0)
            .min(u64::from(u32::MAX)) as u32;
        let mut tracks = parse(&v["tracks"]["items"]);
        let mut offset = v["tracks"]["items"].as_array().map_or(0, Vec::len) as u32;
        while offset > 0 && offset < total && tracks.len() < MAX_ITEMS {
            let page = self.get(&format!("/albums/{id}/tracks?limit={PAGE}&offset={offset}"))?;
            let items = page["items"].as_array().map_or(0, Vec::len) as u32;
            if items == 0 {
                break;
            }
            tracks.extend(parse(&page["items"]));
            offset += items;
        }
        tracks.truncate(MAX_ITEMS);
        for t in &mut tracks {
            t.album.clone_from(&album.name);
            if t.image.is_none() {
                t.image.clone_from(&album.image);
            }
        }
        album.total = album.total.max(total);
        Ok(AlbumPage { album, tracks })
    }

    /// An artist's page: the artist, its albums and singles, and its
    /// songs from a search for its name (10, its own only).
    pub fn artist(&mut self, id: &str) -> Result<ArtistPage, ApiError> {
        if !id_ok(id) {
            return Err(ApiError::Other(0));
        }
        let v = self
            .get(&format!("/artists/{id}"))
            .inspect_err(|e| log::info!("spotify webapi: artist: {e}"))?;
        let artist = artist_of(&v).ok_or(ApiError::Other(0))?;
        let (releases, total) = self.paged(
            &format!("/artists/{id}/albums?include_groups=album,single"),
            album_of,
        )?;
        let q = format!("artist:\"{}\"", artist.name.replace('"', ""));
        let found = self.get(&format!(
            "/search?q={}&type=track&limit={SEARCH_LIMIT}",
            encode(&q)
        ))?;
        let songs = found["tracks"]["items"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|t| {
                        t["artists"]
                            .as_array()
                            .is_some_and(|l| l.iter().any(|x| x["id"].as_str() == Some(id)))
                    })
                    .filter_map(track_of)
                    .collect()
            })
            .unwrap_or_default();
        Ok(ArtistPage {
            artist,
            releases,
            total,
            songs,
        })
    }

    /// How many albums and singles an artist has (S33i's rows: one entry
    /// asked).
    pub fn release_count(&mut self, id: &str) -> Result<u32, ApiError> {
        if !id_ok(id) {
            return Err(ApiError::Other(0));
        }
        let v = self.get(&format!(
            "/artists/{id}/albums?include_groups=album,single&limit=1&offset=0"
        ))?;
        Ok(v["total"].as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32)
    }
}
