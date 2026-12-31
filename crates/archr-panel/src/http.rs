//! A small HTTP/1.1 server over `std::net`: one thread per connection, at
//! most [`Limits::connections`], kept open between requests. It runs as root
//! on a console, so what does not look right is refused before a handler
//! sees it:
//!
//! - only peers of the LAN ([`lan_peer`]) are answered at all;
//! - the `Host` must be the address the connection came to; the console's
//!   name only gets a redirect to that address (a name can be made to point
//!   here by another page, and `archr.local` stops answering in a game);
//! - a request that changes something must carry the page's own `Origin`;
//! - the head is bounded in size and time, the body has a declared length
//!   and must keep arriving.
use archr_files::upload::lan_peer;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often a waiting thread looks at the stop flag.
const TICK: Duration = Duration::from_millis(50);
/// The request line and headers, at most.
const MAX_HEAD: usize = 8192;
/// A refused body up to this size is read away, so the connection goes on.
const DRAIN: u64 = 64 * 1024;
/// Each connection's stack.
const STACK: usize = 256 * 1024;

const SECURITY: &str = "Content-Security-Policy: default-src 'self'; img-src 'self' blob: data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n";

/// The knobs a test turns (the console uses [`Limits::default`]).
#[derive(Clone)]
pub struct Limits {
    pub connections: usize,
    /// For the whole head to arrive.
    pub head: Duration,
    /// With no byte of a body for this long, it was cut.
    pub body: Duration,
    /// An open connection with no request.
    pub idle: Duration,
    pub peer: fn(IpAddr) -> bool,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            connections: 16,
            head: Duration::from_secs(5),
            body: Duration::from_secs(30),
            idle: Duration::from_secs(30),
            peer: lan_peer,
        }
    }
}

pub struct Site {
    /// The console's names, without `.local`.
    pub names: Vec<String>,
    pub limits: Limits,
}

pub struct Request<'a> {
    pub method: String,
    /// As sent, without the query.
    pub path: String,
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub peer: IpAddr,
    pub body: Body<'a>,
}

impl Request<'_> {
    /// The one header called `name`; None when absent or repeated.
    pub fn header(&self, name: &str) -> Option<&str> {
        one(&self.headers, name)
    }
    /// A value of the query, decoded.
    pub fn arg(&self, name: &str) -> Option<String> {
        archr_files::lan::form_value(&self.query, name)
    }
    /// Every value of `name` in the query, in order.
    pub fn args(&self, name: &str) -> Vec<String> {
        let pairs = self.query.split('&');
        pairs
            .filter_map(|p| archr_files::lan::form_value(p, name))
            .collect()
    }
}

fn one<'h>(headers: &'h [(String, String)], name: &str) -> Option<&'h str> {
    let mut all = headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name));
    match (all.next(), all.next()) {
        (Some((_, v)), None) => Some(v),
        _ => None,
    }
}

/// The request's body: exactly its declared length, or an error.
pub struct Body<'a> {
    wire: &'a mut Wire,
    left: u64,
    len: u64,
    stall: Duration,
    /// The whole body must be in by then, when set.
    until: Option<Instant>,
    /// The client waits for a "100 Continue" before it sends.
    expects: bool,
}

impl Body<'_> {
    pub fn declared(&self) -> u64 {
        self.len
    }
    /// All that is left must come in `time`: for what is small. An upload
    /// only has to keep coming.
    pub fn within(&mut self, time: Duration) {
        self.until = Some(Instant::now() + time);
    }
}

impl Read for Body<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 || out.is_empty() {
            return Ok(0);
        }
        if std::mem::take(&mut self.expects) {
            self.wire
                .stream
                .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        let want = usize::try_from(self.left)
            .unwrap_or(usize::MAX)
            .min(out.len());
        let stalled = Instant::now() + self.stall;
        let until = self.until.map_or(stalled, |u| u.min(stalled));
        let n = self.wire.read(&mut out[..want], until)?;
        if n == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        self.left -= n as u64;
        Ok(n)
    }
}

pub type Writer = dyn FnOnce(&mut dyn Write) -> io::Result<()>;

/// What a response carries.
pub enum Content {
    Bytes(Vec<u8>),
    Fixed(&'static [u8]),
    /// `Some(length)`, or None: sent until its end, then the connection
    /// closes.
    Stream(Box<dyn Read>, Option<u64>),
    /// Written as it is made, then the connection closes.
    Write(Box<Writer>),
}

pub struct Response {
    pub code: u16,
    pub kind: String,
    pub headers: Vec<(&'static str, String)>,
    pub content: Content,
}

impl Response {
    pub fn new(code: u16, kind: &str, content: Content) -> Self {
        Response {
            code,
            kind: kind.to_owned(),
            headers: Vec::new(),
            content,
        }
    }
    pub fn bytes(code: u16, kind: &str, bytes: Vec<u8>) -> Self {
        Self::new(code, kind, Content::Bytes(bytes))
    }
    pub fn json(value: &serde_json::Value) -> Self {
        Self::bytes(
            200,
            "application/json; charset=utf-8",
            value.to_string().into_bytes(),
        )
    }
    /// `{"error": why}`: the page turns `why` into a sentence.
    pub fn error(code: u16, why: &str) -> Self {
        let mut r = Self::json(&serde_json::json!({ "error": why }));
        r.code = code;
        r
    }
    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

pub type Handler = dyn Fn(&mut Request) -> Response + Send + Sync;

/// Shared by every connection's thread.
struct State {
    site: Site,
    handler: Arc<Handler>,
    stop: Arc<AtomicBool>,
    open: AtomicUsize,
    /// A connection waits for a place: idle ones close.
    full: AtomicBool,
}

struct Slot(Arc<State>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Serves until `stop`; every connection is over when it returns.
pub fn serve(listener: TcpListener, site: Site, handler: Arc<Handler>, stop: Arc<AtomicBool>) {
    if let Err(e) = listener.set_nonblocking(true) {
        log::error!("panel: {e}");
        return;
    }
    let state = Arc::new(State {
        site,
        handler,
        stop,
        open: AtomicUsize::new(0),
        full: AtomicBool::new(false),
    });
    while !state.stop.load(Ordering::SeqCst) {
        // Full, and one more waits in the kernel's queue: the connections
        // idle between requests close.
        if state.open.load(Ordering::SeqCst) >= state.site.limits.connections {
            state
                .full
                .store(readable(&listener, TICK), Ordering::SeqCst);
            std::thread::sleep(TICK);
            continue;
        }
        state.full.store(false, Ordering::SeqCst);
        match listener.accept() {
            Ok((stream, peer)) => {
                if !(state.site.limits.peer)(peer.ip()) {
                    continue;
                }
                state.open.fetch_add(1, Ordering::SeqCst);
                let slot = Slot(state.clone());
                let run = move || {
                    let state = slot.0.clone();
                    let _slot = slot;
                    let _ = connection(&state, stream, peer.ip());
                };
                if let Err(e) = std::thread::Builder::new()
                    .name("panel".into())
                    .stack_size(STACK)
                    .spawn(run)
                {
                    log::warn!("panel: {e}");
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                // With no page open the panel costs two wake-ups a second.
                readable(&listener, Duration::from_millis(500));
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => {
                log::warn!("panel: accept: {e}");
                std::thread::sleep(TICK);
            }
        }
    }
    while state.open.load(Ordering::SeqCst) > 0 {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether a connection waits, or comes within `wait`.
fn readable(listener: &TcpListener, wait: Duration) -> bool {
    use std::os::fd::AsRawFd;
    let mut p = libc::pollfd {
        fd: listener.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one valid pollfd for the call's duration.
    unsafe { libc::poll(&mut p, 1, wait.as_millis() as libc::c_int) > 0 }
}

/// The socket and the bytes read past the last request.
struct Wire {
    stream: TcpStream,
    ahead: Vec<u8>,
    stop: Arc<AtomicBool>,
}

impl Wire {
    fn read(&mut self, out: &mut [u8], until: Instant) -> io::Result<usize> {
        if !self.ahead.is_empty() {
            let n = self.ahead.len().min(out.len());
            out[..n].copy_from_slice(&self.ahead[..n]);
            self.ahead.drain(..n);
            return Ok(n);
        }
        loop {
            if self.stop.load(Ordering::SeqCst) {
                return Err(ErrorKind::ConnectionAborted.into());
            }
            if Instant::now() >= until {
                return Err(ErrorKind::TimedOut.into());
            }
            match self.stream.read(out) {
                Err(e) if soft(&e) => {}
                other => return other,
            }
        }
    }
}

fn soft(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    )
}

struct Head {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
}

/// Why no head came: nothing to say, or a code to answer before closing.
enum NoHead {
    Gone,
    Bad(u16),
}

fn connection(state: &State, stream: TcpStream, peer: IpAddr) -> io::Result<()> {
    let limits = &state.site.limits;
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(TICK))?;
    stream.set_write_timeout(Some(limits.body))?;
    stream.set_nodelay(true)?;
    let me = stream.local_addr()?;
    let mut wire = Wire {
        stream,
        ahead: Vec::new(),
        stop: state.stop.clone(),
    };
    let mut fresh = true;
    loop {
        let head = match read_head(state, &mut wire, std::mem::take(&mut fresh)) {
            Ok(h) => h,
            Err(NoHead::Gone) => return Ok(()),
            Err(NoHead::Bad(code)) => {
                write_response(
                    &mut wire.stream,
                    Response::error(code, "request"),
                    true,
                    false,
                )?;
                linger(&mut wire);
                return Ok(());
            }
        };
        let last =
            one(&head.headers, "connection").is_some_and(|v| v.eq_ignore_ascii_case("close"));
        let bodiless = head.method == "HEAD";
        let (response, drained) = answer(state, &mut wire, head, me, peer);
        let endless = matches!(
            response.content,
            Content::Stream(_, None) | Content::Write(_)
        );
        let close = last || endless || !drained || state.stop.load(Ordering::SeqCst);
        write_response(&mut wire.stream, response, close, bodiless)?;
        if close {
            linger(&mut wire);
            return Ok(());
        }
    }
}

/// The answer, and whether the connection is clean for another request.
fn answer(
    state: &State,
    wire: &mut Wire,
    head: Head,
    me: SocketAddr,
    peer: IpAddr,
) -> (Response, bool) {
    let host = one(&head.headers, "host").unwrap_or("").to_owned();
    // The body's length first: without it nothing after can be trusted.
    let reads = matches!(head.method.as_str(), "GET" | "HEAD");
    let lengths = head
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"));
    let len = match lengths
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .as_slice()
    {
        _ if one(&head.headers, "transfer-encoding").is_some() => {
            return (Response::error(411, "length"), false)
        }
        [] if reads => 0,
        [] => return (Response::error(411, "length"), false),
        [v] if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => match v.parse() {
            Ok(n) => n,
            Err(_) => return (Response::error(400, "length"), false),
        },
        _ => return (Response::error(400, "length"), false),
    };
    let own = authority(me);
    if host != own {
        let by_name = reads && !head.path.starts_with("/api/") && named(&state.site.names, &host);
        let r = if by_name {
            Response::error(302, "address").with("Location", format!("http://{own}/"))
        } else {
            Response::error(421, "host")
        };
        return (r, len == 0);
    }
    let origins = head
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("origin"));
    let origin = match origins
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => reads,
        [o] => *o == format!("http://{own}"),
        _ => false,
    };
    if !origin {
        return (Response::error(403, "origin"), len == 0);
    }
    let expects =
        one(&head.headers, "expect").is_some_and(|v| v.eq_ignore_ascii_case("100-continue"));
    let mut request = Request {
        method: if reads { "GET".into() } else { head.method },
        path: head.path,
        query: head.query,
        headers: head.headers,
        peer,
        body: Body {
            wire,
            left: len,
            len,
            stall: state.site.limits.body,
            until: None,
            expects,
        },
    };
    let response = (state.handler)(&mut request);
    // What the handler left of the body is read away when it is small and
    // surely coming; otherwise the connection ends with this answer.
    let mut body = request.body;
    if body.left > 0 && !body.expects && body.left <= DRAIN {
        body.within(Duration::from_secs(1));
        let _ = io::copy(&mut body, &mut io::sink());
    }
    (response, body.left == 0)
}

/// The address as a browser writes it: no `:80`.
fn authority(me: SocketAddr) -> String {
    match me.port() {
        80 if me.is_ipv4() => me.ip().to_string(),
        _ => me.to_string(),
    }
}

/// Whether `host` (perhaps with a port) is one of the console's names.
fn named(names: &[String], host: &str) -> bool {
    let bare = host.split(':').next().unwrap_or("").to_ascii_lowercase();
    let bare = bare.strip_suffix(".local").unwrap_or(&bare);
    names
        .iter()
        .any(|n| !n.is_empty() && n.eq_ignore_ascii_case(bare))
}

/// `fresh`: the connection's first request, which never gives way.
fn read_head(state: &State, wire: &mut Wire, fresh: bool) -> Result<Head, NoHead> {
    let limits = &state.site.limits;
    let idle = Instant::now() + limits.idle;
    let mut until: Option<Instant> = None;
    let mut chunk = [0u8; 2048];
    let mut buf = std::mem::take(&mut wire.ahead);
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEAD {
            return Err(NoHead::Bad(431));
        }
        // The clock of the head starts at its first byte.
        if !buf.is_empty() && until.is_none() {
            until = Some(Instant::now() + limits.head);
        }
        let now = Instant::now();
        let over = until.map_or(
            now >= idle || (!fresh && state.full.load(Ordering::SeqCst)),
            |u| now >= u,
        );
        if over || state.stop.load(Ordering::SeqCst) {
            return Err(NoHead::Gone);
        }
        match wire.stream.read(&mut chunk) {
            Ok(0) => return Err(NoHead::Gone),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if soft(&e) => {}
            Err(_) => return Err(NoHead::Gone),
        }
    };
    if end > MAX_HEAD {
        return Err(NoHead::Bad(431));
    }
    wire.ahead = buf.split_off(end + 4);
    let text = std::str::from_utf8(&buf[..end]).map_err(|_| NoHead::Bad(400))?;
    let mut lines = text.split("\r\n");
    let first: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
    let [method, target, version] = first[..] else {
        return Err(NoHead::Bad(400));
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Err(NoHead::Bad(400));
    }
    let mut headers = Vec::new();
    for line in lines {
        // A name with blanks before its colon, or a folded line, is read
        // differently by different servers: refused.
        let (k, v) = line.split_once(':').ok_or(NoHead::Bad(400))?;
        if k.is_empty() || k.contains([' ', '\t']) {
            return Err(NoHead::Bad(400));
        }
        headers.push((k.to_owned(), v.trim().to_owned()));
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Ok(Head {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers,
    })
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        206 => "Partial Content",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        421 => "Misdirected Request",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        507 => "Insufficient Storage",
        _ => "Error",
    }
}

fn write_response(s: &mut TcpStream, r: Response, close: bool, bodiless: bool) -> io::Result<()> {
    let length = match &r.content {
        Content::Bytes(b) => Some(b.len() as u64),
        Content::Fixed(b) => Some(b.len() as u64),
        Content::Stream(_, n) => *n,
        Content::Write(_) => None,
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\n{SECURITY}",
        r.code,
        reason(r.code),
        r.kind
    );
    if let Some(n) = length {
        head += &format!("Content-Length: {n}\r\n");
    }
    if !r.headers.iter().any(|(k, _)| *k == "Cache-Control") {
        head += "Cache-Control: no-store\r\n";
    }
    for (k, v) in &r.headers {
        // A file's name may be in here: no line of its own.
        let v: String = v.chars().filter(|c| !c.is_control()).collect();
        head += &format!("{k}: {v}\r\n");
    }
    head += if close {
        "Connection: close\r\n\r\n"
    } else {
        "\r\n"
    };
    s.write_all(head.as_bytes())?;
    if bodiless {
        return s.flush();
    }
    match r.content {
        Content::Bytes(b) => s.write_all(&b)?,
        Content::Fixed(b) => s.write_all(b)?,
        Content::Write(write) => write(s)?,
        Content::Stream(mut from, None) => {
            io::copy(&mut from, s)?;
        }
        Content::Stream(from, Some(n)) => {
            // Short of its length (the file shrank): the connection must
            // not go on.
            if io::copy(&mut from.take(n), s)? != n {
                return Err(ErrorKind::UnexpectedEof.into());
            }
        }
    }
    s.flush()
}

/// Closing over unread bytes would reset the connection and lose the
/// answer: they are read away for a moment.
fn linger(wire: &mut Wire) {
    let _ = wire.stream.shutdown(std::net::Shutdown::Write);
    let until = Instant::now() + Duration::from_millis(200);
    let mut sink = [0u8; 4096];
    let mut left = DRAIN as usize;
    while left > 0 {
        match wire.read(&mut sink, until) {
            Ok(n) if n > 0 => left = left.saturating_sub(n),
            _ => return,
        }
    }
}
