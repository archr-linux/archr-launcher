//! HTTP seam: the engine only sees `Http`, so tests never touch the network.
use archr_io::read_bounded;
use std::{
    io::{Seek, Write},
    net::IpAddr,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread,
    time::Duration,
};

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NetError {
    Cancelled,
    Timeout,
    Failed,
}

pub trait Http: Send + Sync {
    /// GET `url`; the body is capped at `limit` bytes (larger is `Failed`).
    /// Must return promptly with `Cancelled` once `cancel` is raised.
    /// Implementations must never log or return the URL: it carries credentials.
    fn get(&self, url: &str, limit: u64, cancel: &AtomicBool) -> Result<Response, NetError>;
    /// GET as `get`, telling `seen` now and then how many bytes have arrived
    /// (a progress bar's). One that cannot tell only answers.
    fn get_watched(
        &self,
        url: &str,
        limit: u64,
        cancel: &AtomicBool,
        seen: &mut dyn FnMut(u64),
    ) -> Result<Response, NetError> {
        let _ = seen;
        self.get(url, limit, cancel)
    }
    /// POST `form` (already URL-encoded) to `url`; no redirects. The form may
    /// carry passwords: the same never-log rule applies.
    fn post(
        &self,
        _url: &str,
        _form: &str,
        _limit: u64,
        _cancel: &AtomicBool,
    ) -> Result<Response, NetError> {
        Err(NetError::Failed)
    }
}

/// ScreenScraper and its media servers.
pub const SCREENSCRAPER: &[&str] = &["screenscraper.fr"];

/// An https URL on screenscraper.fr or a subdomain. Every URL we fetch
/// there carries our login, so this gates all hops.
pub fn trusted(url: &str) -> bool {
    trusted_on(url, SCREENSCRAPER)
}

/// An https URL on one of `hosts` or a subdomain, nothing else: plain
/// lowercase hostname (no userinfo, port, fragment, backslash or control
/// characters).
pub fn trusted_on(url: &str, hosts: &[&str]) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let clean = url
        .bytes()
        .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b'#'));
    let host = rest.split(['/', '?']).next().unwrap_or("");
    let plain = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
    clean
        && plain
        && hosts
            .iter()
            .any(|h| host == *h || host.strip_suffix(h).is_some_and(|s| s.ends_with('.')))
}

/// `Curl::hosts` for clients whose URLs carry no credentials and come from
/// remote data (Arch Player's directories, remote lists, logos, posters):
/// any `well_formed_url`, http or https, whose host resolves only to
/// public addresses (`resolve_vetted`), pinned for curl so a second lookup
/// cannot swap it. Never a host for `trusted_on`.
pub const ANY_HOST: &[&str] = &["*"];

/// As [`ANY_HOST`], for URLs the user typed or put in their own files
/// (LAN radio and IPTV servers are legitimate there): any
/// `well_formed_url`, no address check. Never for URLs from remote data.
pub const ANY_HOST_LAN: &[&str] = &["*lan"];

/// The host and port of a `well_formed_url` (the scheme's port when none).
fn host_port(url: &str) -> Option<(&str, u16)> {
    let (rest, default) = match url.strip_prefix("https://") {
        Some(rest) => (rest, 443),
        None => (url.strip_prefix("http://")?, 80),
    };
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    match authority.split_once(':') {
        Some((host, port)) => Some((host, port.parse().ok()?)),
        None => Some((authority, default)),
    }
}

/// An http or https URL with a plain host (letters, digits, dots, dashes),
/// an optional numeric port and no userinfo, fragment, backslash, quote,
/// space or control character. Only the shape: where the host points is
/// `resolve_vetted`'s question.
pub fn well_formed_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let clean = url
        .bytes()
        .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b'#'));
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    let (host, port) = authority.split_once(':').unwrap_or((authority, ""));
    let plain = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    let port_ok = !authority.contains(':')
        || (port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0));
    clean && plain && port_ok
}

/// An address remote data must never make the console reach: loopback,
/// unspecified (0/8, ::), private (10/8, 172.16/12, 192.168/16, fc00::/7),
/// link-local (169.254/16, fe80::/10), CGNAT (100.64/10), broadcast;
/// IPv4-mapped IPv6 as its IPv4.
pub fn internal_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return internal_ip(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Looks `host` up (lowercased, without a trailing dot) through `lookup`
/// and returns the address to connect to. Unless `allow_lan` (URLs from
/// the user's own lists), any internal answer (`internal_ip`) refuses the
/// host: one bad address among good ones is enough.
pub fn resolve_vetted(
    host: &str,
    port: u16,
    allow_lan: bool,
    lookup: &dyn Fn(&str, u16) -> std::io::Result<Vec<IpAddr>>,
) -> Result<IpAddr, NetError> {
    let name = host.trim_end_matches('.').to_ascii_lowercase();
    if name.is_empty() {
        return Err(NetError::Failed);
    }
    let addrs = lookup(&name, port).map_err(fail)?;
    if !allow_lan && addrs.iter().any(|ip| internal_ip(*ip)) {
        return Err(NetError::Failed);
    }
    addrs.first().copied().ok_or(NetError::Failed)
}

/// The system resolver on its own thread, given up when `cancel` rises
/// (getaddrinfo has no timeout of its own).
fn system_lookup(host: &str, port: u16, cancel: &AtomicBool) -> std::io::Result<Vec<IpAddr>> {
    use std::net::ToSocketAddrs;
    let (tx, rx) = std::sync::mpsc::channel();
    let name = host.to_owned();
    thread::Builder::new()
        .name("resolve".into())
        .spawn(move || {
            let addrs = (name.as_str(), port)
                .to_socket_addrs()
                .map(|a| a.map(|a| a.ip()).collect::<Vec<_>>());
            let _ = tx.send(addrs);
        })?;
    loop {
        if cancel.load(Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(addrs) => return addrs,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(e) => return Err(std::io::Error::other(e)),
        }
    }
}

/// Percent-encoding for query strings and form bodies.
pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn fail<E>(_: E) -> NetError {
    NetError::Failed
}

/// curl config value; control characters would end the line, so they are refused.
fn quoted(text: &str) -> Result<String, NetError> {
    if text.chars().any(char::is_control) {
        return Err(NetError::Failed);
    }
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// Kills and reaps the child on every path out of a request.
struct Reaped(Child);
impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The system `curl` (already in the image for ES; it brings TLS and CA
/// certificates). The URL travels on stdin, never in argv; no user curlrc, no
/// globbing, no inherited environment (the developer login may be in it), and
/// redirects are followed here, one validated hop at a time.
pub struct Curl {
    pub tmp: PathBuf,
    pub user_agent: String,
    /// Hosts every hop must stay on (`trusted_on`), or [`ANY_HOST`] /
    /// [`ANY_HOST_LAN`]: every hop a `well_formed_url`, http allowed (and,
    /// for `ANY_HOST`, a vetted public address).
    pub hosts: &'static [&'static str],
}

impl Curl {
    fn open(&self) -> bool {
        self.hosts == ANY_HOST || self.hosts == ANY_HOST_LAN
    }

    fn allowed(&self, url: &str) -> bool {
        if self.open() {
            well_formed_url(url)
        } else {
            trusted_on(url, self.hosts)
        }
    }

    /// For [`ANY_HOST`], checked on every hop: curl `resolve` lines pinning
    /// the URL's host to its vetted address (with and without a trailing
    /// dot, either of which curl may match), so DNS cannot answer curl
    /// differently. Nothing for the other modes.
    fn pin(&self, url: &str, cancel: &AtomicBool) -> Result<String, NetError> {
        if self.hosts != ANY_HOST {
            return Ok(String::new());
        }
        let (host, port) = host_port(url).ok_or(NetError::Failed)?;
        let ip = resolve_vetted(host, port, false, &|h, p| system_lookup(h, p, cancel)).map_err(
            |e| {
                if cancel.load(Relaxed) {
                    NetError::Cancelled
                } else {
                    e
                }
            },
        )?;
        let addr = match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        };
        let bare = host.trim_end_matches('.');
        let mut lines = String::new();
        for name in [bare, host] {
            lines += &format!("resolve = {}\n", quoted(&format!("{name}:{port}:{addr}"))?);
            if name == host {
                break;
            }
        }
        Ok(lines)
    }

    fn once(
        &self,
        url: &str,
        form: Option<&str>,
        limit: u64,
        cancel: &AtomicBool,
        seen: &mut dyn FnMut(u64),
    ) -> Result<(u16, String, Vec<u8>), NetError> {
        if !self.allowed(url) {
            return Err(NetError::Failed);
        }
        let pin = self.pin(url, cancel)?;
        std::fs::create_dir_all(&self.tmp).map_err(fail)?;
        let out = tempfile::NamedTempFile::new_in(&self.tmp).map_err(fail)?;
        let mut config = format!(
            "user-agent = {}\nurl = {}\noutput = {}\nwrite-out = \"%{{http_code}} %{{redirect_url}}\"\n",
            quoted(&self.user_agent)?,
            quoted(url)?,
            quoted(&out.path().to_string_lossy())?,
        );
        if let Some(form) = form {
            config += &format!("data = {}\n", quoted(form)?);
        }
        config += &pin;
        // Redirect metadata goes to a file, not a pipe: a server-chosen Location
        // can be arbitrarily long and must never be able to stall curl.
        let mut meta = tempfile::tempfile_in(&self.tmp).map_err(fail)?;
        // Videos and manuals get longer than a page of art; a store theme
        // (up to 128 MB) longer still: 70 MB took 4 min on a console's Wi-Fi.
        let timeout = if limit > 32 << 20 {
            900
        } else if limit > 8 << 20 {
            240
        } else {
            30
        };
        let mut command = Command::new("curl");
        command
            .args([
                "-q",
                "-s",
                "--globoff",
                "--max-redirs",
                "0",
                "--proto",
                if self.open() { "=http,https" } else { "=https" },
            ])
            .args([
                "--connect-timeout",
                "10",
                "--max-time",
                &timeout.to_string(),
            ])
            .args(["--max-filesize", &limit.to_string(), "-K", "-"])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::from(meta.try_clone().map_err(fail)?))
            .stderr(Stdio::null());
        for key in ["PATH", "SSL_CERT_FILE", "SSL_CERT_DIR"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let mut child = Reaped(command.spawn().map_err(fail)?);
        let mut stdin = child.0.stdin.take().ok_or(NetError::Failed)?;
        stdin.write_all(config.as_bytes()).map_err(fail)?;
        drop(stdin);
        // What curl wrote so far, for a progress bar: read a few times a
        // second, told only when it grew.
        let mut told = (0u64, std::time::Instant::now());
        let code = loop {
            if cancel.load(Relaxed) {
                return Err(NetError::Cancelled);
            }
            match child.0.try_wait().map_err(fail)? {
                Some(status) => break status.code(),
                None => {
                    if told.1.elapsed() >= Duration::from_millis(250) {
                        let now = out.as_file().metadata().map_or(0, |m| m.len());
                        if now > told.0 {
                            seen(now);
                        }
                        told = (now.max(told.0), std::time::Instant::now());
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        };
        match code {
            Some(0) => {}
            Some(28) => return Err(NetError::Timeout),
            _ => return Err(NetError::Failed),
        }
        meta.rewind().map_err(fail)?;
        let line = String::from_utf8(read_bounded(&meta, 2048).map_err(fail)?).map_err(fail)?;
        let (status, location) = line.split_once(' ').unwrap_or((&line, ""));
        let body = read_bounded(out.as_file(), limit).map_err(fail)?;
        Ok((
            status.parse().map_err(fail)?,
            location.trim().to_owned(),
            body,
        ))
    }
}

impl Http for Curl {
    fn get(&self, url: &str, limit: u64, cancel: &AtomicBool) -> Result<Response, NetError> {
        self.get_watched(url, limit, cancel, &mut |_| {})
    }
    fn get_watched(
        &self,
        url: &str,
        limit: u64,
        cancel: &AtomicBool,
        seen: &mut dyn FnMut(u64),
    ) -> Result<Response, NetError> {
        let mut url = url.to_owned();
        for _ in 0..4 {
            let (status, location, body) = self.once(&url, None, limit, cancel, seen)?;
            if !matches!(status, 301 | 302 | 303 | 307 | 308) {
                return Ok(Response { status, body });
            }
            url = location;
        }
        Err(NetError::Failed)
    }
    fn post(
        &self,
        url: &str,
        form: &str,
        limit: u64,
        cancel: &AtomicBool,
    ) -> Result<Response, NetError> {
        let (status, _, body) = self.once(url, Some(form), limit, cancel, &mut |_| {})?;
        Ok(Response { status, body })
    }
}
