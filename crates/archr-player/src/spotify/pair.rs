//! The console's key page (plan 4, Task 5): while S31b (the Soloist key)
//! or S33d (the Web API Client ID) is open, the app serves one small page
//! on the LAN; the phone reads the QR (`url()`), types the PIN shown on
//! the console and pastes the value. One thread, one request at a time,
//! std only. The page exists only while its `PairServer` lives (dropping
//! it closes the port at once), for at most `PAGE_LIFETIME`, and for one
//! value: the first accepted one closes it. A wrong PIN costs a second
//! and counts; at `MAX_WRONG_PINS` a new PIN is drawn (S31b updates).
//! The value is handed over in memory only: never logged, never echoed
//! in an answer, never in an error text; the request buffer is zeroed.
use archr_ui::i18n::I18n;
use std::fmt;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The first free one is used (s31b shows 8080).
pub const PORTS: RangeInclusive<u16> = 8080..=8089;
pub const PAGE_LIFETIME: Duration = Duration::from_secs(600);
/// The largest form body taken (`Content-Length`).
pub const MAX_BODY: usize = 2048;
/// Wrong PINs before a new PIN is drawn.
pub const MAX_WRONG_PINS: u8 = 5;
/// The request line and headers, at most.
const MAX_HEAD: usize = 4096;
/// How often the thread looks at the stop flag while it waits.
const TICK: Duration = Duration::from_millis(50);

/// What the phone is sent to once the Client ID is in (S33d: Spotify's
/// login, [`super::webapi::authorize_url`]), from the Client ID.
pub type Next = Box<dyn Fn(&str) -> String + Send>;

/// Which value the page asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// S31b: the Soloist key (`install::key_looks_valid`).
    SoloistKey,
    /// S33d: the Web API app's Client ID (32 hexadecimal digits).
    ClientId,
}

/// What `poll` hands the screen.
#[derive(Clone, PartialEq, Eq)]
pub enum Received {
    /// The key, trimmed; the page is closed.
    Key(String),
    /// The Client ID, lower case; the page is closed.
    ClientId(String),
    /// A wrong PIN was posted.
    WrongPin,
    /// `MAX_WRONG_PINS` wrong PINs: this one replaces the PIN ("482 917").
    NewPin(String),
}

impl fmt::Debug for Received {
    /// The values stay out of any `{:?}` (a panic message, a log line).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Received::Key(_) => f.write_str("Key(<secret>)"),
            Received::ClientId(_) => f.write_str("ClientId(<secret>)"),
            Received::WrongPin => f.write_str("WrongPin"),
            Received::NewPin(_) => f.write_str("NewPin(<pin>)"),
        }
    }
}

/// Where and how long the page is served (`PairServer::default_bind`).
#[derive(Clone, Debug)]
pub struct Bind {
    pub ip: IpAddr,
    pub ports: RangeInclusive<u16>,
    pub lifetime: Duration,
    /// The wait before a wrong PIN is answered (one request at a time, so
    /// it caps the guesses: 600 in the page's ten minutes).
    pub wrong_pin_delay: Duration,
    /// A request must arrive whole within this.
    pub read_timeout: Duration,
}

pub struct PairServer {
    pub addr: SocketAddr,
    /// As the console shows it: "482 917".
    pub pin: String,
    shared: Arc<Mutex<Shared>>,
    rx: Receiver<Received>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for PairServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairServer")
            .field("addr", &self.addr)
            .field("running", &self.running())
            .finish_non_exhaustive()
    }
}

struct Shared {
    /// The six digits.
    pin: String,
    wrong: u8,
}

impl PairServer {
    pub fn default_bind(ip: IpAddr) -> Bind {
        Bind {
            ip,
            ports: PORTS,
            lifetime: PAGE_LIFETIME,
            wrong_pin_delay: Duration::from_secs(1),
            read_timeout: Duration::from_secs(5),
        }
    }

    /// On the LAN address of the default route (only that address: not
    /// every interface), on the first free port of `PORTS`.
    pub fn start(form: Form, lang: &str) -> io::Result<Self> {
        Self::start_with(form, lang, Self::default_bind(lan_ip()?))
    }

    pub fn start_with(form: Form, lang: &str, bind: Bind) -> io::Result<Self> {
        Self::start_with_next(form, lang, bind, None)
    }

    /// [`PairServer::start_with`] whose answer to an accepted Client ID
    /// links to `next` of it (Spotify's login).
    pub fn start_with_next(
        form: Form,
        lang: &str,
        bind: Bind,
        next: Option<Next>,
    ) -> io::Result<Self> {
        let listener = listen(bind.ip, bind.ports.clone())?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let pin = draw_pin()?;
        let shared = Arc::new(Mutex::new(Shared {
            pin: pin.clone(),
            wrong: 0,
        }));
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let server = Server {
            listener,
            form,
            texts: Texts::new(form, lang),
            bind,
            shared: shared.clone(),
            tx,
            stop: stop.clone(),
            next,
        };
        let thread = std::thread::Builder::new()
            .name("spotify-pair".into())
            .spawn(move || server.run())?;
        log::info!("spotify pair: page open on port {}", addr.port());
        Ok(Self {
            addr,
            pin: spaced(&pin),
            shared,
            rx,
            stop,
            thread: Some(thread),
        })
    }

    /// Non-blocking: what the page received since the last call.
    pub fn poll(&mut self) -> Option<Received> {
        let r = self.rx.try_recv().ok()?;
        if let Received::NewPin(p) = &r {
            self.pin = p.clone();
        }
        Some(r)
    }

    /// The QR's text: `http://<ip>:<port>/?p=<six digits>`.
    pub fn url(&self) -> String {
        format!("http://{}/?p={}", self.addr, self.pin.replace(' ', ""))
    }

    /// Whether the page is still served (not expired, not used).
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// S31b's A "Novo PIN": the old PIN stops working; returns the new one.
    pub fn change_pin(&mut self) -> String {
        if let Ok(p) = draw_pin() {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            s.pin = p.clone();
            s.wrong = 0;
            self.pin = spaced(&p);
        }
        self.pin.clone()
    }
}

impl Drop for PairServer {
    /// The screen closed: the port closes before this returns.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The address the default route leaves from: a UDP socket "connected"
/// to a documentation address (RFC 5737; nothing is sent) reads it from
/// the routing table.
pub fn lan_ip() -> io::Result<IpAddr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
    let ip = s.local_addr()?.ip();
    if ip.is_unspecified() || ip.is_loopback() {
        return Err(ErrorKind::NetworkUnreachable.into());
    }
    Ok(ip)
}

/// The first port of `ports` free on `ip`.
fn listen(ip: IpAddr, ports: RangeInclusive<u16>) -> io::Result<TcpListener> {
    let mut last = io::Error::from(ErrorKind::AddrInUse);
    for port in ports {
        match TcpListener::bind((ip, port)) {
            Ok(l) => return Ok(l),
            Err(e) if e.kind() == ErrorKind::AddrInUse => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Six random digits (getrandom, no modulo bias).
fn draw_pin() -> io::Result<String> {
    loop {
        let salt = crate::prefs::new_salt()?;
        let n = u32::from_le_bytes([salt[0], salt[1], salt[2], salt[3]]);
        // 4_294_000_000 is a multiple of a million.
        if n < 4_294_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

fn spaced(pin: &str) -> String {
    format!("{} {}", &pin[..3], &pin[3..])
}

/// Same length, every byte compared.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// The page's texts in the system language, HTML-escaped once.
struct Texts {
    lang: String,
    title: String,
    hint: String,
    label: String,
    pin: String,
    send: String,
    ok: String,
    wrong_pin: String,
    new_pin: String,
    bad_value: String,
    error: String,
    /// The Client ID's answer: what comes next, and the link's label.
    ok_client_id: String,
    login: String,
}

impl Texts {
    fn new(form: Form, lang: &str) -> Self {
        // Only the embedded catalogs: no folder is read.
        let i = I18n::load(Path::new("/nonexistent"), Some(lang), None);
        let t = |k: &str| escape(&i.text(&format!("player.spotify.page.{k}")));
        let (title, hint, label) = match form {
            Form::SoloistKey => (t("title_key"), t("hint_key"), t("label_key")),
            Form::ClientId => (
                t("title_client_id"),
                escape(&i.format(
                    "player.spotify.page.hint_client_id",
                    &[("redirect", super::webapi::REDIRECT)],
                )),
                t("label_client_id"),
            ),
        };
        Self {
            lang: i.language().replace('_', "-"),
            title,
            hint,
            label,
            pin: t("pin"),
            send: t("send"),
            ok: t("ok"),
            wrong_pin: t("wrong_pin"),
            new_pin: t("new_pin"),
            bad_value: t("bad_value"),
            error: t("error"),
            ok_client_id: t("ok_client_id"),
            login: t("login"),
        }
    }
}

fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

const STYLE: &str = "body{margin:0;font:17px/1.45 system-ui,sans-serif;background:#0b0b0f;color:#f2f2f5}\
main{max-width:30em;margin:0 auto;padding:24px 20px}\
h1{font-size:22px;margin:0 0 8px}p{color:#b8b8c0;margin:0 0 18px}\
label{display:block;font-size:14px;color:#b8b8c0;margin:14px 0 6px}\
input{box-sizing:border-box;width:100%;font:inherit;padding:12px;border-radius:10px;border:1px solid #3a3a44;background:#17171d;color:#f2f2f5}\
input.pin{font-family:ui-monospace,monospace;letter-spacing:.2em}\
button{margin-top:20px;width:100%;font:inherit;font-weight:600;padding:13px;border:0;border-radius:24px;background:#f2f2f5;color:#0b0b0f}\
.btn{display:block;box-sizing:border-box;margin-top:20px;width:100%;text-align:center;text-decoration:none;font-weight:600;padding:13px;border-radius:24px;background:#f2f2f5;color:#0b0b0f}\
.msg{padding:12px;border-radius:10px;background:#26262e;color:#f2f2f5;margin:0 0 16px}";

struct Server {
    listener: TcpListener,
    form: Form,
    texts: Texts,
    bind: Bind,
    shared: Arc<Mutex<Shared>>,
    tx: Sender<Received>,
    stop: Arc<AtomicBool>,
    next: Option<Next>,
}

/// One answer: status, reason, body.
struct Answer {
    code: u16,
    body: String,
    /// The value was taken: close the page after answering.
    done: bool,
}

impl Server {
    fn run(self) {
        let until = Instant::now() + self.bind.lifetime;
        loop {
            if self.stop.load(Ordering::SeqCst) {
                break;
            }
            if Instant::now() >= until {
                log::info!("spotify pair: page closed after its time limit");
                break;
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if self.serve(stream) {
                        log::info!("spotify pair: value received, page closed");
                        break;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(TICK),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    log::warn!("spotify pair: accept failed: {e}");
                    std::thread::sleep(TICK);
                }
            }
        }
        // The listener drops here: the port is closed.
    }

    /// One connection; true when the value was taken.
    fn serve(&self, mut stream: TcpStream) -> bool {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(TICK));
        let _ = stream.set_write_timeout(Some(self.bind.read_timeout));
        let mut buf = Vec::with_capacity(1024);
        let answer = self.answer(&mut stream, &mut buf);
        buf.fill(0);
        let Some(a) = answer else {
            return false;
        };
        let reason = match a.code {
            200 => "OK",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            408 => "Request Timeout",
            411 => "Length Required",
            413 => "Content Too Large",
            415 => "Unsupported Media Type",
            431 => "Request Header Fields Too Large",
            _ => "Error",
        };
        let head = format!(
            "HTTP/1.1 {} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
            a.code,
            a.body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(a.body.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        // What the client sent and was not read (a refused body, headers
        // past the cap) is read away briefly: closing over unread bytes
        // would reset the connection and lose the answer.
        let until = Instant::now() + Duration::from_millis(200);
        let mut sink = [0u8; 4096];
        let mut left: usize = 64 * 1024;
        while left > 0 && Instant::now() < until && !self.stop.load(Ordering::SeqCst) {
            match stream.read(&mut sink) {
                Ok(0) => break,
                Ok(n) => left = left.saturating_sub(n),
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) => {}
                Err(_) => break,
            }
        }
        sink.fill(0);
        a.done
    }

    /// Reads at most `want` more bytes into `buf` before the request's
    /// deadline; Err(()) when the time ran out, the client left or the page
    /// is closing.
    fn fill(
        &self,
        s: &mut TcpStream,
        buf: &mut Vec<u8>,
        until: Instant,
        want: usize,
    ) -> Result<usize, ()> {
        let mut chunk = [0u8; 512];
        loop {
            if self.stop.load(Ordering::SeqCst) || Instant::now() >= until {
                return Err(());
            }
            let n = want.min(chunk.len());
            match s.read(&mut chunk[..n]) {
                Ok(0) => return Err(()),
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    chunk.fill(0);
                    return Ok(n);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) => {}
                Err(_) => return Err(()),
            }
        }
    }

    fn answer(&self, s: &mut TcpStream, buf: &mut Vec<u8>) -> Option<Answer> {
        let until = Instant::now() + self.bind.read_timeout;
        let head_end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i;
            }
            if buf.len() >= MAX_HEAD {
                return Some(self.plain(431));
            }
            if self.fill(s, buf, until, MAX_HEAD - buf.len()).is_err() {
                return None;
            }
        };
        let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
        let mut lines = head.split("\r\n");
        let mut first = lines.next().unwrap_or("").split(' ');
        let method = first.next().unwrap_or("");
        let target = first.next().unwrap_or("");
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let header = |name: &str| {
            head.split("\r\n").skip(1).find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case(name)
                    .then(|| v.trim().to_owned())
            })
        };
        if path != "/" {
            return Some(self.plain(404));
        }
        match method {
            "GET" => {
                let pin = form_value(query, "p")
                    .filter(|p| p.len() == 6 && p.bytes().all(|b| b.is_ascii_digit()));
                Some(self.page(200, None, pin.as_deref()))
            }
            "POST" => {
                let ct = header("content-type").unwrap_or_default();
                let mime = ct.split(';').next().unwrap_or("").trim();
                if !mime.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
                    return Some(self.plain(415));
                }
                let Some(len) = header("content-length") else {
                    return Some(self.plain(411));
                };
                let Ok(len) = len.parse::<usize>() else {
                    return Some(self.plain(400));
                };
                if len > MAX_BODY {
                    return Some(self.plain(413));
                }
                let start = head_end + 4;
                while buf.len() < start + len {
                    let want = start + len - buf.len();
                    if self.fill(s, buf, until, want).is_err() {
                        return None;
                    }
                }
                let body = String::from_utf8_lossy(&buf[start..start + len]).into_owned();
                let a = self.post(&body);
                Some(a)
            }
            _ => Some(self.plain(405)),
        }
    }

    fn post(&self, body: &str) -> Answer {
        let pin: String = form_value(body, "pin")
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        let right = {
            let mut sh = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if same(pin.as_bytes(), sh.pin.as_bytes()) {
                sh.wrong = 0;
                true
            } else {
                sh.wrong += 1;
                false
            }
        };
        if !right {
            self.slow_down();
            let mut sh = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if sh.wrong >= MAX_WRONG_PINS {
                if let Ok(p) = draw_pin() {
                    sh.pin = p.clone();
                    sh.wrong = 0;
                    log::info!("spotify pair: too many wrong PINs, new PIN drawn");
                    let _ = self.tx.send(Received::NewPin(spaced(&p)));
                    return self.page(403, Some(&self.texts.new_pin), None);
                }
            }
            log::info!("spotify pair: wrong PIN");
            let _ = self.tx.send(Received::WrongPin);
            return self.page(403, Some(&self.texts.wrong_pin), None);
        }
        let value = form_value(body, "value").unwrap_or_default();
        let value = value.trim();
        let got = match self.form {
            Form::SoloistKey => archr_playerd::spotify::install::key_looks_valid(value)
                .then(|| Received::Key(value.to_owned())),
            Form::ClientId => (value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| Received::ClientId(value.to_ascii_lowercase())),
        };
        let Some(got) = got else {
            log::info!("spotify pair: value refused (wrong shape)");
            return self.page(400, Some(&self.texts.bad_value), Some(&pin));
        };
        let link = match (&got, &self.next) {
            (Received::ClientId(id), Some(next)) => Some(next(id)),
            _ => None,
        };
        if self.tx.send(got).is_err() {
            return self.page(400, Some(&self.texts.error), None);
        }
        Answer {
            code: 200,
            body: match link {
                Some(link) => self.login_page(&link),
                None => self.done_page(),
            },
            done: true,
        }
    }

    /// The wrong-PIN wait, cut short when the page closes.
    fn slow_down(&self) {
        let until = Instant::now() + self.bind.wrong_pin_delay;
        while Instant::now() < until && !self.stop.load(Ordering::SeqCst) {
            std::thread::sleep(TICK.min(until.saturating_duration_since(Instant::now())));
        }
    }

    fn shell(&self, body: &str) -> String {
        let t = &self.texts;
        format!(
            "<!DOCTYPE html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{STYLE}</style></head><body><main>{body}</main></body></html>",
            t.lang, t.title
        )
    }

    /// The form; `msg` above it; `pin` (six digits, checked) pre-filled.
    fn page(&self, code: u16, msg: Option<&str>, pin: Option<&str>) -> Answer {
        let t = &self.texts;
        let msg = msg
            .map(|m| format!("<p class=\"msg\" role=\"alert\">{m}</p>"))
            .unwrap_or_default();
        let pin = pin.unwrap_or("");
        let body = format!(
            "<h1>{}</h1><p>{}</p>{msg}<form method=\"post\" action=\"/\" autocomplete=\"off\"><label for=\"pin\">{}</label><input class=\"pin\" id=\"pin\" name=\"pin\" inputmode=\"numeric\" maxlength=\"7\" required value=\"{pin}\"><label for=\"value\">{}</label><input id=\"value\" name=\"value\" autocapitalize=\"off\" autocorrect=\"off\" spellcheck=\"false\" maxlength=\"256\" required><button type=\"submit\">{}</button></form>",
            t.title, t.hint, t.pin, t.label, t.send
        );
        Answer {
            code,
            body: self.shell(&body),
            done: false,
        }
    }

    fn done_page(&self) -> String {
        self.shell(&format!("<h1>{}</h1>", self.texts.ok))
    }

    /// The Client ID taken: on to Spotify's login (a link: the CSP lets a
    /// link out, not a form).
    fn login_page(&self, link: &str) -> String {
        self.shell(&format!(
            "<h1>{}</h1><p>{}</p><a class=\"btn\" href=\"{}\" rel=\"noreferrer\">{}</a>",
            self.texts.ok,
            self.texts.ok_client_id,
            escape(link),
            self.texts.login
        ))
    }

    fn plain(&self, code: u16) -> Answer {
        Answer {
            code,
            body: self.shell(&format!("<h1>{code}</h1><p>{}</p>", self.texts.error)),
            done: false,
        }
    }
}

/// `name`'s value in an `application/x-www-form-urlencoded` text.
fn form_value(text: &str, name: &str) -> Option<String> {
    text.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(k)? == name).then(|| decode(v)).flatten()
    })
}

/// `+` is a space, `%XX` a byte; None for broken escapes or bad UTF-8.
fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let h = s.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(h, 16).ok()?);
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}
