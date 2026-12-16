//! HTTP for services that need a key in a header (Arch Player's news and
//! scores keys, the Spotify Web API's bearer token), grown from the Spotify
//! client of plan 4. The system `curl` runs with everything that matters in
//! its config on stdin: the URL, the headers (the secret ones through
//! [`Secret`]) and the body never reach argv, the environment, a log line or
//! an error text. No inherited environment, no redirects (a 3xx is the
//! answer), https to exact hosts only. The answer and its headers go through
//! files of ours (0600, under `tmp`) that are removed when the request ends.
use crate::http::NetError;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// A value that must not leak: shown as `<secret>` by `Debug` and `Display`,
/// its bytes zeroed when it drops.
pub struct Secret(String);

impl Secret {
    pub fn new(s: String) -> Self {
        Secret(s)
    }

    /// The value, for the one place that needs it (a header, a file).
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Clone for Secret {
    fn clone(&self) -> Self {
        Secret(self.0.clone())
    }
}

impl PartialEq for Secret {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (self.0.as_bytes(), other.0.as_bytes());
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
    }
}

impl Eq for Secret {}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<secret>")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<secret>")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        // SAFETY: zero bytes are valid UTF-8.
        unsafe { self.0.as_bytes_mut() }.fill(0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One request.
pub struct Req<'a> {
    pub method: Method,
    pub url: &'a str,
    /// Headers whose value is a secret (`("X-API-Key", &key)`).
    pub headers: &'a [(&'a str, &'a Secret)],
    pub plain_headers: &'a [(&'a str, &'a str)],
    /// Sent as given (`data`), only with `Post`.
    pub body: Option<&'a [u8]>,
    /// The most answer bytes taken (more is `Failed`).
    pub limit: u64,
}

pub struct Resp {
    pub status: u16,
    /// Of the last header block, names as sent.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Resp {
    /// The first header called `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// The seam: implementations never log or return the URL, a header or the
/// body.
pub trait KeyedHttp: Send + Sync {
    fn send(&self, req: &Req, cancel: &AtomicBool) -> Result<Resp, NetError>;
}

/// The system curl, see the module's text.
pub struct CurlKeyed {
    hosts: &'static [&'static str],
    tmp: PathBuf,
    timeout: Duration,
    user_agent: String,
    program: PathBuf,
    loopback: bool,
    /// Decides the host instead of `hosts` (a family of names no static
    /// list holds): called with the bare host of an https URL.
    host_filter: Option<fn(&str) -> bool>,
}

impl CurlKeyed {
    /// https to `hosts` only (exact `host` or `host:port`); temporary files
    /// in `tmp`; `timeout` bounds the whole request.
    pub fn new(hosts: &'static [&'static str], tmp: PathBuf, timeout: Duration) -> Self {
        CurlKeyed {
            hosts,
            tmp,
            timeout,
            user_agent: format!("archr-scraper/{}", env!("CARGO_PKG_VERSION")),
            program: PathBuf::from("curl"),
            loopback: false,
            host_filter: None,
        }
    }

    /// Tests': `http://127.0.0.1:<port>` only.
    pub fn loopback(tmp: PathBuf, timeout: Duration) -> Self {
        CurlKeyed {
            loopback: true,
            ..Self::new(&[], tmp, timeout)
        }
    }

    pub fn with_user_agent(mut self, user_agent: String) -> Self {
        self.user_agent = user_agent;
        self
    }

    /// https to the hosts `filter` accepts, in place of the list given to
    /// `new`; a port, userinfo or anything but a bare host never reaches it.
    pub fn with_host_filter(mut self, filter: fn(&str) -> bool) -> Self {
        self.host_filter = Some(filter);
        self
    }

    /// Runs `program` in place of `curl` (a test's recorder).
    pub fn with_program(mut self, program: PathBuf) -> Self {
        self.program = program;
        self
    }

    /// Whether a request to `url` may leave.
    pub fn allowed(&self, url: &str) -> bool {
        let Some((scheme, rest)) = url.split_once("://") else {
            return false;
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
        if let Some(filter) = self.host_filter {
            return scheme == "https" && !host_port.contains(':') && filter(host_port);
        }
        scheme == "https" && self.hosts.contains(&host_port)
    }
}

static SEQ: AtomicU64 = AtomicU64::new(0);

/// A file of ours under `dir` (0600, created new), removed when dropped.
struct TempFile(PathBuf);

impl TempFile {
    fn new(dir: &Path, tag: &str) -> io::Result<(Self, fs::File)> {
        fs::create_dir_all(dir)?;
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let mut salt = [0u8; 4];
        fs::File::open("/dev/urandom")?.read_exact(&mut salt)?;
        let path = dir.join(format!(
            "keyed-{}-{n}-{:02x}{:02x}{:02x}{:02x}.{tag}",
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

/// Kills and reaps the child on every path out of a request.
struct Reaped(Child);
impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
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

/// A header name: token characters only.
fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The headers of the last block curl dumped.
fn parse_headers(head: &str) -> Vec<(String, String)> {
    let Some(last) = head.rsplit("\r\n\r\n").find(|b| !b.trim().is_empty()) else {
        return Vec::new();
    };
    last.lines()
        .skip(1)
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

fn fail<E>(_: E) -> NetError {
    NetError::Failed
}

impl KeyedHttp for CurlKeyed {
    fn send(&self, req: &Req, cancel: &AtomicBool) -> Result<Resp, NetError> {
        if !self.allowed(req.url) || req.headers.iter().any(|(n, _)| !name_ok(n)) {
            return Err(NetError::Failed);
        }
        if req.plain_headers.iter().any(|(n, _)| !name_ok(n)) {
            return Err(NetError::Failed);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(NetError::Cancelled);
        }
        let (body_file, mut body_f) = TempFile::new(&self.tmp, "body").map_err(fail)?;
        let (head_file, mut head_f) = TempFile::new(&self.tmp, "head").map_err(fail)?;
        let mut config = String::new();
        let built = (|| -> Result<(), NetError> {
            config += &format!(
                "user-agent = {}\nurl = {}\noutput = {}\ndump-header = {}\nwrite-out = \"%{{http_code}}\"\n",
                quoted(&self.user_agent)?,
                quoted(req.url)?,
                quoted(&body_file.0.to_string_lossy())?,
                quoted(&head_file.0.to_string_lossy())?,
            );
            for (name, value) in req.plain_headers {
                // curl drops `Name:` with no value; `Name;` sends it empty.
                let line = if value.is_empty() {
                    format!("{name};")
                } else {
                    format!("{name}: {value}")
                };
                config += &format!("header = {}\n", quoted(&line)?);
            }
            for (name, secret) in req.headers {
                config += &format!(
                    "header = {}\n",
                    quoted(&format!("{name}: {}", secret.expose()))?
                );
            }
            match (req.method, req.body) {
                (Method::Post, Some(body)) => {
                    let text = std::str::from_utf8(body).map_err(fail)?;
                    config += &format!("data = {}\n", quoted(text)?);
                }
                (Method::Post, None) => config += "data = \"\"\n",
                (Method::Get, _) => {}
            }
            Ok(())
        })();
        let wipe = |c: &mut String| {
            // SAFETY: zero bytes are valid UTF-8.
            unsafe { c.as_bytes_mut() }.fill(0);
        };
        if let Err(e) = built {
            wipe(&mut config);
            return Err(e);
        }
        let mut command = Command::new(&self.program);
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
                &self.timeout.as_secs().max(1).to_string(),
                "--max-filesize",
                &req.limit.to_string(),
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
        let spawned = command.spawn();
        let mut child = match spawned {
            Ok(c) => Reaped(c),
            Err(_) => {
                wipe(&mut config);
                return Err(NetError::Failed);
            }
        };
        let written = child
            .0
            .stdin
            .take()
            .ok_or(NetError::Failed)
            .and_then(|mut s| s.write_all(config.as_bytes()).map_err(fail));
        // The config held the secrets: gone from memory now.
        wipe(&mut config);
        written?;
        let started = Instant::now();
        let code = loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(NetError::Cancelled);
            }
            match child.0.try_wait().map_err(fail)? {
                Some(status) => break status.code(),
                None if started.elapsed() > self.timeout + Duration::from_secs(5) => {
                    return Err(NetError::Timeout)
                }
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        };
        match code {
            Some(0) => {}
            Some(28) => return Err(NetError::Timeout),
            _ => return Err(NetError::Failed),
        }
        let mut status_text = String::new();
        if let Some(out) = child.0.stdout.as_mut() {
            let _ = out.take(16).read_to_string(&mut status_text);
        }
        let status: u16 = status_text.trim().parse().map_err(fail)?;
        let mut head = String::new();
        let _ = (&mut head_f).take(64 * 1024).read_to_string(&mut head);
        let mut body = Vec::new();
        (&mut body_f)
            .take(req.limit + 1)
            .read_to_end(&mut body)
            .map_err(fail)?;
        if body.len() as u64 > req.limit {
            return Err(NetError::Failed);
        }
        Ok(Resp {
            status,
            headers: parse_headers(&head),
            body,
        })
    }
}
