//! Wi-Fi Transfer (plan 5, Task 13; S19, F026, F143): while S19 is open the
//! app serves a small page on the console's LAN address; the phone or the
//! PC picks files and uploads them into one of six folders under the roms
//! folder. The app runs as root on a console, so the server is as small
//! and as strict as it can be:
//!
//! - it listens on the one address it is given (the default route's, never
//!   `0.0.0.0`), only while its [`TransferServer`] lives (dropping it
//!   closes the port before `drop` returns), and answers only peers on a
//!   private, link-local or loopback address;
//! - every API request carries the PIN in an `X-Pin` header (the QR holds
//!   it after the `#`, so it is never in a request line or a log); a wrong
//!   PIN costs a second and five draw a new PIN; the compare is constant
//!   time;
//! - upload only: no listing, no download, no delete; one request at a
//!   time; the head is at most 4 KiB and must arrive in 5 s, the body must
//!   keep arriving (no byte for [`SLOW_READ`] drops it);
//! - the body goes to `.<name>.part` in the destination and is renamed to
//!   a free name (`renameat2` with `RENAME_NOREPLACE` where the file system
//!   has it): nothing is ever overwritten, a dropped upload leaves no file;
//! - the name is cleaned to a base name ([`clean_name`]), its extension
//!   must be one of [`EXTENSIONS`], the size is checked against
//!   [`MAX_FILE`] and the free space before one body byte is read.
use crate::files::{free_name, writable};
pub use crate::lan::lan_ip;
use crate::lan::{addressed_to, draw_pin, form_value, listen, same, spaced};
pub use crate::spotify::pair::Bind;
use archr_ui::i18n::I18n;
use std::ffi::CString;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The largest file taken (F143).
pub const MAX_FILE: u64 = 512 * 1024 * 1024;
/// Free space left on the card after a file.
pub const SPACE_RESERVE: u64 = 64 * 1024 * 1024;
/// With no upload for this long the server stops (S19 says so, A starts it
/// again).
pub const IDLE_STOP: Duration = Duration::from_secs(30 * 60);
/// No byte of a body for this long: the upload is dropped.
pub const SLOW_READ: Duration = Duration::from_secs(30);
/// How many received files S19 lists.
pub const RECEIVED_SHOWN: usize = 5;
/// The first free port is used (s19 shows 8080).
pub const PORTS: std::ops::RangeInclusive<u16> = 8080..=8089;
/// Wrong PINs before a new PIN is drawn.
pub const MAX_WRONG_PINS: u8 = 5;
/// The longest wait a wrong PIN costs.
pub const MAX_PIN_DELAY: Duration = Duration::from_secs(30);
/// The request line and headers, at most.
const MAX_HEAD: usize = 4096;
/// How often the thread looks at the stop flag while it waits.
const TICK: Duration = Duration::from_millis(50);

/// What may be uploaded, by extension (lower case).
pub const EXTENSIONS: [&str; 26] = [
    "mp3", "flac", "ogg", "wav", "m4a", "aac", "opus", "wma", "mp4", "mkv", "avi", "mov", "webm",
    "ts", "m4v", "3gp", "pdf", "m3u", "m3u8", "pls", "lrc", "srt", "vtt", "jpg", "jpeg", "png",
];

/// The six destination folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Music,
    Videos,
    Documents,
    Playlists,
    Iptv,
    Radios,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::Music,
        Category::Videos,
        Category::Documents,
        Category::Playlists,
        Category::Iptv,
        Category::Radios,
    ];

    /// The word the page sends (`category=music`).
    pub fn key(self) -> &'static str {
        match self {
            Category::Music => "music",
            Category::Videos => "videos",
            Category::Documents => "documents",
            Category::Playlists => "playlists",
            Category::Iptv => "iptv",
            Category::Radios => "radios",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == k)
    }
}

/// Where `c` lands under the roms folder.
pub fn category_dir(c: Category, roms: &Path) -> PathBuf {
    match c {
        Category::Music => roms.join("music"),
        Category::Videos => roms.join("videos"),
        Category::Documents => roms.join("documents"),
        Category::Playlists => roms.join("music").join("playlists"),
        Category::Iptv => roms.join("iptv"),
        Category::Radios => roms.join("radios"),
    }
}

/// Why a file was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferError {
    Extension,
    TooBig,
    NoSpace,
    Name,
    Io,
}

impl TransferError {
    /// The word the page's answer carries.
    fn key(self) -> &'static str {
        match self {
            TransferError::Extension => "extension",
            TransferError::TooBig => "too_big",
            TransferError::NoSpace => "no_space",
            TransferError::Name => "name",
            TransferError::Io => "io",
        }
    }
}

/// What `poll` hands the screen.
#[derive(Clone, PartialEq, Eq)]
pub enum TransferEvent {
    /// A file is in place (`name` is the name it got, which may carry a
    /// "(1)" suffix).
    Received {
        name: String,
        bytes: u64,
        category: Category,
    },
    /// A wrong PIN was sent.
    WrongPin,
    /// `MAX_WRONG_PINS` wrong PINs: this one replaces the PIN ("482 917").
    NewPin(String),
    /// A file was refused.
    Refused { name: String, why: TransferError },
    /// The server stopped by itself (idle).
    Stopped,
    /// `MAX_TOTAL_WRONG` wrong PINs in all: PINs are no longer checked
    /// until the screen is opened again.
    Locked,
}

impl fmt::Debug for TransferEvent {
    /// The PIN stays out of any `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransferEvent::NewPin(_) => f.write_str("NewPin(<pin>)"),
            TransferEvent::Received {
                name,
                bytes,
                category,
            } => write!(f, "Received({name:?}, {bytes}, {category:?})"),
            TransferEvent::WrongPin => f.write_str("WrongPin"),
            TransferEvent::Refused { name, why } => write!(f, "Refused({name:?}, {why:?})"),
            TransferEvent::Stopped => f.write_str("Stopped"),
            TransferEvent::Locked => f.write_str("Locked"),
        }
    }
}

/// The part of a name the user sees in the list: the base name with the
/// control characters dropped, at most 80 characters.
fn shown(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    base.chars().filter(|c| !c.is_control()).take(80).collect()
}

/// Characters that read the other way round or hide (bidirectional
/// controls, zero-width marks, the BOM).
fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// The name an upload is stored under: the base name only (everything up
/// to the last `/` or `\` is dropped), controls and invisible marks
/// removed, characters exFAT refuses made `_`, trailing dots and blanks
/// cut, at most 180 bytes keeping the extension. None for an empty or
/// hidden (leading dot) name or an extension not in [`EXTENSIONS`].
pub fn clean_name(raw: &str) -> Option<String> {
    clean(raw).ok()
}

fn clean(raw: &str) -> Result<String, TransferError> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = base
        .chars()
        .filter(|c| !c.is_control() && !invisible(*c))
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let end = name.trim_end_matches(['.', ' ']).len();
    name.truncate(end);
    let start = name.len() - name.trim_start().len();
    name.drain(..start);
    if name.is_empty() || name.starts_with('.') {
        return Err(TransferError::Name);
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return Err(TransferError::Extension);
    };
    let ext = ext.to_ascii_lowercase();
    if stem.is_empty() {
        return Err(TransferError::Name);
    }
    if !EXTENSIONS.contains(&ext.as_str()) {
        return Err(TransferError::Extension);
    }
    let mut stem = stem.to_owned();
    while stem.len() + 1 + ext.len() > 180 {
        stem.pop();
    }
    let stem = stem.trim_end().to_owned();
    if stem.is_empty() {
        return Err(TransferError::Name);
    }
    // The extension keeps the user's case ("Foto.JPG"); only the check is
    // case-blind.
    let real_ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    Ok(format!("{stem}.{real_ext}"))
}

/// Whether a peer may talk to the server: the LAN, never a public address.
pub fn lan_peer(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            let s = v6.segments();
            v6.is_loopback() || (s[0] & 0xFE00) == 0xFC00 || (s[0] & 0xFFC0) == 0xFE80
        }
    }
}

/// The knobs a test turns (the console uses [`Limits::default`]).
#[derive(Clone, Copy)]
pub struct Limits {
    pub max_file: u64,
    pub reserve: u64,
    pub slow_read: Duration,
    /// The free bytes of the file system holding a folder.
    pub free: fn(&Path) -> Option<u64>,
}

fn system_free(p: &Path) -> Option<u64> {
    archr_ui::sysinfo::filesystem_free(p).map(|(free, _)| free)
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_file: MAX_FILE,
            reserve: SPACE_RESERVE,
            slow_read: SLOW_READ,
            free: system_free,
        }
    }
}

/// The window after `rotations` earlier wrong tries: `base`, doubled for
/// each, at most 30 s.
pub fn pin_delay(base: Duration, rotations: u32) -> Duration {
    let factor = 1u32.checked_shl(rotations).unwrap_or(u32::MAX);
    base.saturating_mul(factor).min(MAX_PIN_DELAY)
}

/// How many peers the wrong-PIN windows remember.
/// Wrong PINs in all, from anyone, before PINs stop being checked.
pub const MAX_TOTAL_WRONG: u32 = 20;
pub const THROTTLE_PEERS: usize = 16;

/// The wrong-PIN cost per remote address: the time before which a peer's
/// next PIN is not even looked at. Nobody sleeps; a peer inside its window
/// is answered 429 at once and other peers are never touched.
pub struct Throttle {
    base: Duration,
    peers: Vec<Peer>,
}

struct Peer {
    ip: IpAddr,
    /// Wrong tries since its last right PIN.
    wrong: u32,
    /// Its next PIN is not looked at before this.
    until: Instant,
    touched: Instant,
}

/// What a peer is known by: an IPv4 address whole, an IPv6 address by its
/// /64 (a device owns a whole /64 and can use any address in it).
fn peer_key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => {
            let mut o = v6.octets();
            o[8..].fill(0);
            IpAddr::V6(o.into())
        }
        v4 => v4,
    }
}

impl Throttle {
    pub fn new(base: Duration) -> Self {
        Throttle {
            base,
            peers: Vec::new(),
        }
    }

    /// How long `ip` still has to wait, if it is inside its window. A peer
    /// not yet known meets a full table of open windows as a wait for the
    /// first of them to close: a flood of addresses never gets a free try.
    pub fn check(&self, ip: IpAddr, now: Instant) -> Option<Duration> {
        let key = peer_key(ip);
        let left = |p: &Peer| p.until.checked_duration_since(now).filter(|d| !d.is_zero());
        match self.peers.iter().find(|p| p.ip == key) {
            Some(p) => left(p),
            None if self.peers.len() >= THROTTLE_PEERS => {
                self.peers.iter().map(left).min().flatten().or_else(|| {
                    // Some window is closed: it makes room.
                    None
                })
            }
            None => None,
        }
    }

    /// `ip` sent a wrong PIN at `now`: its window opens, twice the last
    /// (`base`, 2 x base, ... at most 30 s). A new peer takes the place of
    /// a peer whose window is closed (the one touched longest ago); a peer
    /// whose window is open is never evicted, and with none to evict the
    /// new peer is not remembered (`check` refused it before).
    pub fn wrong(&mut self, ip: IpAddr, now: Instant) {
        let key = peer_key(ip);
        let at = match self.peers.iter().position(|p| p.ip == key) {
            Some(i) => i,
            None => {
                if self.peers.len() >= THROTTLE_PEERS {
                    let closed = (0..self.peers.len())
                        .filter(|&i| self.peers[i].until <= now)
                        .min_by_key(|&i| self.peers[i].touched);
                    match closed {
                        Some(old) => {
                            self.peers.swap_remove(old);
                        }
                        None => return,
                    }
                }
                self.peers.push(Peer {
                    ip: key,
                    wrong: 0,
                    until: now,
                    touched: now,
                });
                self.peers.len() - 1
            }
        };
        let p = &mut self.peers[at];
        p.until = now + pin_delay(self.base, p.wrong);
        p.wrong = p.wrong.saturating_add(1);
        p.touched = now;
    }

    /// `ip` sent the right PIN: its window is forgotten.
    pub fn right(&mut self, ip: IpAddr) {
        let key = peer_key(ip);
        self.peers.retain(|p| p.ip != key);
    }

    /// How many peers are remembered.
    pub fn len(&self) -> usize {
        self.peers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.peers.is_empty()
    }
}

struct Shared {
    /// The six digits.
    pin: String,
    wrong: u8,
    /// Wrong PINs from anyone since the server started.
    total: u32,
}

pub struct TransferServer {
    pub addr: SocketAddr,
    /// As the console shows it: "482 917".
    pub pin: String,
    shared: Arc<Mutex<Shared>>,
    rx: Receiver<TransferEvent>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for TransferServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TransferServer")
            .field("addr", &self.addr)
            .field("running", &self.running())
            .finish_non_exhaustive()
    }
}

impl TransferServer {
    pub fn default_bind(ip: IpAddr) -> Bind {
        Bind {
            ip,
            ports: PORTS,
            lifetime: IDLE_STOP,
            wrong_pin_delay: Duration::from_secs(1),
            read_timeout: Duration::from_secs(5),
        }
    }

    /// On the LAN address of the default route, the first free port of
    /// [`PORTS`]; uploads go under `roms`.
    pub fn start(lang: &str, roms: &Path) -> io::Result<Self> {
        Self::start_with(lang, roms, Self::default_bind(lan_ip()?))
    }

    /// `bind.lifetime` is the idle time; `bind.read_timeout` the time the
    /// head of a request has to arrive.
    pub fn start_with(lang: &str, roms: &Path, bind: Bind) -> io::Result<Self> {
        Self::start_with_limits(lang, roms, bind, Limits::default())
    }

    pub fn start_with_limits(
        lang: &str,
        roms: &Path,
        bind: Bind,
        limits: Limits,
    ) -> io::Result<Self> {
        // Never every interface, never a name: one address.
        if bind.ip.is_unspecified() || bind.ip.is_multicast() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "the page listens on one address",
            ));
        }
        let listener = listen(bind.ip, bind.ports.clone())?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let pin = draw_pin()?;
        let shared = Arc::new(Mutex::new(Shared {
            pin: pin.clone(),
            wrong: 0,
            total: 0,
        }));
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let bind_delay = bind.wrong_pin_delay;
        let server = Server {
            listener,
            page: page(lang),
            roms: roms.to_path_buf(),
            bind,
            limits,
            shared: shared.clone(),
            tx,
            stop: stop.clone(),
            count: AtomicU32::new(0),
            throttle: Mutex::new(Throttle::new(bind_delay)),
        };
        let thread = std::thread::Builder::new()
            .name("wifi-transfer".into())
            .spawn(move || server.run())?;
        log::info!("wifi transfer: page open on port {}", addr.port());
        Ok(Self {
            addr,
            pin: spaced(&pin),
            shared,
            rx,
            stop,
            thread: Some(thread),
        })
    }

    /// The QR's text: `http://<ip>:<port>/#p=<six digits>`. The PIN is in
    /// the fragment: a browser never sends it in a request line.
    pub fn url(&self) -> String {
        format!("http://{}/#p={}", self.addr, self.pin.replace(' ', ""))
    }

    /// S19's A: the old PIN stops working; returns the new one.
    pub fn new_pin(&mut self) -> String {
        if let Ok(p) = draw_pin() {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            s.pin = p.clone();
            s.wrong = 0;
            self.pin = spaced(&p);
        }
        self.pin.clone()
    }

    /// Non-blocking: what happened since the last call.
    pub fn poll(&mut self) -> Vec<TransferEvent> {
        let mut out = Vec::new();
        while let Ok(e) = self.rx.try_recv() {
            if let TransferEvent::NewPin(p) = &e {
                self.pin = p.clone();
            }
            out.push(e);
        }
        out
    }

    /// Whether the port is still open (not idle-stopped).
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for TransferServer {
    /// The screen closed or the app is leaving: the port closes (an upload
    /// in flight is dropped and its part file removed) before this returns.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The catalog keys of the page's words, in the order the template's
/// script reads them.
const PAGE_KEYS: [&str; 22] = [
    "pin",
    "category",
    "files",
    "send",
    "sending",
    "done",
    "stopped",
    "err_pin",
    "err_new_pin",
    "err_extension",
    "err_too_big",
    "err_no_space",
    "err_name",
    "err_io",
    "err_network",
    "err_locked",
    "cat_music",
    "cat_videos",
    "cat_documents",
    "cat_playlists",
    "cat_iptv",
    "cat_radios",
];

/// The page in the system's language: the template with the catalog's
/// words (HTML-escaped; the script's copy is JSON with `<` escaped).
fn page(lang: &str) -> String {
    // Only the embedded catalogs: no folder is read.
    let i = I18n::load(Path::new("/nonexistent"), Some(lang), None);
    let t = |k: &str| i.text(&format!("player.transfer.page.{k}"));
    let mut words = serde_json::Map::new();
    for k in PAGE_KEYS {
        words.insert(k.to_owned(), serde_json::Value::String(t(k)));
    }
    let json = serde_json::Value::Object(words)
        .to_string()
        .replace('<', "\\u003c");
    let html = |s: String| crate::lan::escape(&s);
    let accept = EXTENSIONS.map(|e| format!(".{e}")).join(",");
    include_str!("../assets/transfer.html")
        .replace("{{lang}}", &i.language().replace('_', "-"))
        .replace("{{title}}", &html(t("title")))
        .replace("{{hint}}", &html(t("hint")))
        .replace("{{pin}}", &html(t("pin")))
        .replace("{{category}}", &html(t("category")))
        .replace("{{files}}", &html(t("files")))
        .replace("{{send}}", &html(t("send")))
        .replace("{{accept}}", &accept)
        .replace("{{words}}", &json)
}

struct Server {
    listener: TcpListener,
    page: String,
    roms: PathBuf,
    bind: Bind,
    limits: Limits,
    shared: Arc<Mutex<Shared>>,
    tx: Sender<TransferEvent>,
    stop: Arc<AtomicBool>,
    /// Files taken since the server started (`/status`).
    count: AtomicU32,
    /// The wrong-PIN windows of the peers.
    throttle: Mutex<Throttle>,
}

/// One answer.
struct Answer {
    /// Seconds for `Retry-After` (429).
    retry: Option<u64>,
    code: u16,
    kind: &'static str,
    body: String,
}

/// The request's head, parsed.
struct Head {
    method: String,
    path: String,
    query: String,
    pin: Option<String>,
    length: Result<Option<u64>, ()>,
    chunked: bool,
    expect_continue: bool,
}

/// How a body ended (or why it did not).
enum Body {
    Done,
    /// The client left, stalled or the page is closing: nothing to answer.
    Dropped,
    Failed(TransferError),
}

impl Server {
    fn run(self) {
        let mut until = Instant::now() + self.bind.lifetime;
        loop {
            if self.stop.load(Ordering::SeqCst) {
                break;
            }
            if Instant::now() >= until {
                log::info!("wifi transfer: page closed after its idle time");
                let _ = self.tx.send(TransferEvent::Stopped);
                break;
            }
            match self.listener.accept() {
                Ok((stream, peer)) => {
                    if !lan_peer(peer.ip()) {
                        log::info!("wifi transfer: a peer outside the LAN was dropped");
                        continue;
                    }
                    if self.serve(stream, peer.ip()) {
                        until = Instant::now() + self.bind.lifetime;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(TICK),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    log::warn!("wifi transfer: accept failed: {e}");
                    std::thread::sleep(TICK);
                }
            }
        }
        // The listener drops here: the port is closed.
    }

    /// One connection; true when an upload took place (idle restarts).
    fn serve(&self, mut stream: TcpStream, peer: IpAddr) -> bool {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(TICK));
        let _ = stream.set_write_timeout(Some(self.bind.read_timeout));
        let mut busy = false;
        let answer = self.answer(&mut stream, &mut busy, peer);
        let Some(a) = answer else {
            return busy;
        };
        let reason = match a.code {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            411 => "Length Required",
            413 => "Content Too Large",
            429 => "Too Many Requests",
            421 => "Misdirected Request",
            431 => "Request Header Fields Too Large",
            507 => "Insufficient Storage",
            _ => "Error",
        };
        let head = format!(
            "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{}Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
            a.code,
            a.kind,
            a.body.len(),
            a.retry
                .map(|s| format!("Retry-After: {s}\r\n"))
                .unwrap_or_default()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(a.body.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        // What the client sent and was not read (a refused body) is read
        // away briefly: closing over unread bytes would reset the
        // connection and lose the answer.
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
        busy
    }

    fn json(code: u16, body: serde_json::Value) -> Answer {
        Answer {
            retry: None,
            code,
            kind: "application/json; charset=utf-8",
            body: body.to_string(),
        }
    }

    fn refuse(code: u16, why: &str) -> Answer {
        Self::json(code, serde_json::json!({"ok": false, "error": why}))
    }

    /// Reads at most `want` more bytes into `buf` before `until`.
    fn fill(
        &self,
        s: &mut TcpStream,
        buf: &mut Vec<u8>,
        until: Instant,
        want: usize,
    ) -> Result<(), ()> {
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
                    return Ok(());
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

    /// The head of the request, at most `MAX_HEAD` bytes within the read
    /// timeout; what follows it in `buf` is the start of the body.
    fn read_head(&self, s: &mut TcpStream, buf: &mut Vec<u8>) -> Result<Head, Option<Answer>> {
        let until = Instant::now() + self.bind.read_timeout;
        let head_end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i;
            }
            if buf.len() >= MAX_HEAD {
                return Err(Some(Self::refuse(431, "head")));
            }
            if self.fill(s, buf, until, MAX_HEAD - buf.len()).is_err() {
                return Err(None);
            }
        };
        if head_end + 4 > MAX_HEAD {
            return Err(Some(Self::refuse(431, "head")));
        }
        let text = String::from_utf8_lossy(&buf[..head_end]).into_owned();
        buf.drain(..head_end + 4);
        // Only to this page's own address (DNS rebinding), before anything.
        if !self
            .listener
            .local_addr()
            .is_ok_and(|a| addressed_to(&text, a))
        {
            return Err(Some(Self::refuse(421, "host")));
        }
        let mut lines = text.split("\r\n");
        let mut first = lines.next().unwrap_or("").split(' ');
        let method = first.next().unwrap_or("").to_owned();
        let target = first.next().unwrap_or("");
        let version = first.next().unwrap_or("");
        if !version.starts_with("HTTP/1.") || first.next().is_some() {
            return Err(Some(Self::refuse(400, "request")));
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let mut head = Head {
            method,
            path: path.to_owned(),
            query: query.to_owned(),
            pin: None,
            length: Ok(None),
            chunked: false,
            expect_continue: false,
        };
        for line in lines {
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            if k.eq_ignore_ascii_case("x-pin") {
                head.pin = Some(v.to_owned());
            } else if k.eq_ignore_ascii_case("content-length") {
                // Two lengths, or one that is not plain digits: refused.
                let parsed = (!v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| v.parse::<u64>().ok())
                    .flatten();
                head.length = match (head.length, parsed) {
                    (Ok(None), Some(n)) => Ok(Some(n)),
                    _ => Err(()),
                };
            } else if k.eq_ignore_ascii_case("transfer-encoding") {
                head.chunked = true;
            } else if k.eq_ignore_ascii_case("expect") && v.eq_ignore_ascii_case("100-continue") {
                head.expect_continue = true;
            }
        }
        Ok(head)
    }

    /// The answer to one request; `busy` is set once a body was accepted.
    fn answer(&self, s: &mut TcpStream, busy: &mut bool, peer: IpAddr) -> Option<Answer> {
        let mut buf = Vec::with_capacity(1024);
        let head = match self.read_head(s, &mut buf) {
            Ok(h) => h,
            Err(a) => return a,
        };
        match (head.method.as_str(), head.path.as_str()) {
            ("GET", "/") => Some(Answer {
                retry: None,
                code: 200,
                kind: "text/html; charset=utf-8",
                body: self.page.clone(),
            }),
            ("GET", "/status") => {
                if let Some(a) = self.check_pin(&head, peer) {
                    return Some(a);
                }
                Some(Self::json(
                    200,
                    serde_json::json!({"ok": true, "count": self.count.load(Ordering::SeqCst)}),
                ))
            }
            ("POST", "/upload") => {
                if let Some(a) = self.check_pin(&head, peer) {
                    return Some(a);
                }
                self.upload(s, head, buf, busy)
            }
            _ => Some(Self::refuse(404, "not_found")),
        }
    }

    /// None when the PIN is right; the answer to give otherwise.
    fn check_pin(&self, head: &Head, peer: IpAddr) -> Option<Answer> {
        let Some(sent) = head.pin.as_deref().filter(|p| !p.is_empty()) else {
            return Some(Self::refuse(401, "pin"));
        };
        // Too many wrong PINs in all: nothing is compared until the screen
        // is opened again (a new server).
        if self.shared.lock().unwrap_or_else(|e| e.into_inner()).total >= MAX_TOTAL_WRONG {
            return Some(Self::refuse(403, "locked"));
        }
        // A peer inside its window is answered at once, its PIN not even
        // compared and nothing counted: nobody waits for someone else.
        let now = Instant::now();
        let left = self
            .throttle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check(peer, now);
        if let Some(left) = left {
            let mut a = Self::refuse(429, "slow_down");
            a.retry = Some(left.as_secs() + u64::from(left.subsec_nanos() > 0));
            return Some(a);
        }
        let digits: String = sent.chars().filter(char::is_ascii_digit).collect();
        let right = {
            let mut sh = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if same(digits.as_bytes(), sh.pin.as_bytes()) {
                sh.wrong = 0;
                true
            } else {
                sh.wrong = sh.wrong.saturating_add(1);
                sh.total = sh.total.saturating_add(1);
                false
            }
        };
        let mut throttle = self.throttle.lock().unwrap_or_else(|e| e.into_inner());
        if right {
            throttle.right(peer);
            return None;
        }
        // This peer's next try waits its window (twice the last, 30 s at
        // most); the answer itself does not wait.
        throttle.wrong(peer, now);
        drop(throttle);
        let mut sh = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if sh.total >= MAX_TOTAL_WRONG {
            log::info!("wifi transfer: too many wrong PINs in all, PINs no longer checked");
            let _ = self.tx.send(TransferEvent::Locked);
            return Some(Self::refuse(403, "locked"));
        }
        if sh.wrong >= MAX_WRONG_PINS {
            if let Ok(p) = draw_pin() {
                sh.pin = p.clone();
                sh.wrong = 0;
                log::info!("wifi transfer: too many wrong PINs, new PIN drawn");
                let _ = self.tx.send(TransferEvent::NewPin(spaced(&p)));
                return Some(Self::refuse(403, "new_pin"));
            }
        }
        log::info!("wifi transfer: wrong PIN");
        let _ = self.tx.send(TransferEvent::WrongPin);
        Some(Self::refuse(403, "wrong_pin"))
    }

    fn refused(&self, name: &str, why: TransferError, code: u16) -> Option<Answer> {
        log::info!("wifi transfer: file refused ({})", why.key());
        let _ = self.tx.send(TransferEvent::Refused {
            name: shown(name),
            why,
        });
        Some(Self::refuse(code, why.key()))
    }

    /// `POST /upload?category=<c>&name=<n>`: everything that can refuse
    /// does so before the first byte of the body is read.
    fn upload(
        &self,
        s: &mut TcpStream,
        head: Head,
        prefix: Vec<u8>,
        busy: &mut bool,
    ) -> Option<Answer> {
        let Some(category) = form_value(&head.query, "category")
            .as_deref()
            .and_then(Category::from_key)
        else {
            return Some(Self::refuse(400, "category"));
        };
        let raw = form_value(&head.query, "name").unwrap_or_default();
        let name = match clean(&raw) {
            Ok(n) => n,
            Err(why) => return self.refused(&raw, why, 400),
        };
        if head.chunked {
            return Some(Self::refuse(411, "length"));
        }
        let len = match head.length {
            Ok(Some(n)) if n > 0 => n,
            Ok(None) => return Some(Self::refuse(411, "length")),
            _ => return Some(Self::refuse(400, "length")),
        };
        if len > self.limits.max_file {
            return self.refused(&name, TransferError::TooBig, 413);
        }
        let dir = match self.destination(category) {
            Ok(d) => d,
            Err(e) => {
                log::warn!("wifi transfer: destination: {}", e.kind());
                return self.refused(&name, TransferError::Io, 500);
            }
        };
        let enough = (self.limits.free)(&dir)
            .is_some_and(|free| len.saturating_add(self.limits.reserve) <= free);
        if !enough {
            return self.refused(&name, TransferError::NoSpace, 507);
        }
        if head.expect_continue {
            let _ = s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        }
        *busy = true;
        let part = dir.join(format!(".{name}.part"));
        let result = self.receive(s, &prefix, len, &part);
        let placed = match result {
            Body::Done => place(&part, &dir, &name),
            Body::Dropped => {
                let _ = fs::remove_file(&part);
                log::info!("wifi transfer: upload dropped");
                let _ = self.tx.send(TransferEvent::Refused {
                    name: shown(&name),
                    why: TransferError::Io,
                });
                return None;
            }
            Body::Failed(why) => {
                let _ = fs::remove_file(&part);
                return self.refused(&name, why, 507);
            }
        };
        match placed {
            Ok(target) => {
                let final_name = target
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or(name);
                self.count.fetch_add(1, Ordering::SeqCst);
                log::info!(
                    "wifi transfer: {len} bytes received into {}",
                    category.key()
                );
                let _ = self.tx.send(TransferEvent::Received {
                    name: final_name.clone(),
                    bytes: len,
                    category,
                });
                Some(Self::json(
                    200,
                    serde_json::json!({"ok": true, "name": final_name, "bytes": len}),
                ))
            }
            Err(e) => {
                let _ = fs::remove_file(&part);
                log::warn!("wifi transfer: rename: {}", e.kind());
                self.refused(&name, TransferError::Io, 500)
            }
        }
    }

    /// The folder of `c`, made when it is missing (it, and the music
    /// folder above the playlists: never anything outside the roms
    /// folder, which must exist), and checked to be a folder the app may
    /// write in once links are followed.
    fn destination(&self, c: Category) -> io::Result<PathBuf> {
        if !self.roms.is_dir() {
            return Err(io::Error::new(ErrorKind::NotFound, "no roms folder"));
        }
        let dir = category_dir(c, &self.roms);
        fs::create_dir_all(&dir)?;
        let real = dir.canonicalize()?;
        if !real.is_dir() || !writable(&real) {
            return Err(io::Error::new(ErrorKind::PermissionDenied, "not writable"));
        }
        Ok(real)
    }

    /// Streams `len` bytes (`prefix` came with the head) into `part`.
    fn receive(&self, s: &mut TcpStream, prefix: &[u8], len: u64, part: &Path) -> Body {
        // A leftover of an earlier run (a power cut) goes first; a link in
        // its place is removed, never followed (`create_new` is O_EXCL).
        let _ = fs::remove_file(part);
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(part)
        {
            Ok(f) => f,
            Err(e) => {
                log::warn!("wifi transfer: part file: {}", e.kind());
                return Body::Failed(TransferError::Io);
            }
        };
        let disk = |e: io::Error| {
            Body::Failed(match e.raw_os_error() {
                Some(libc::ENOSPC) | Some(libc::EDQUOT) => TransferError::NoSpace,
                _ => TransferError::Io,
            })
        };
        let mut written: u64 = 0;
        let first = prefix.len().min(len as usize);
        if first > 0 {
            if let Err(e) = file.write_all(&prefix[..first]) {
                return disk(e);
            }
            written += first as u64;
        }
        let mut chunk = vec![0u8; 64 * 1024];
        let mut last = Instant::now();
        while written < len {
            if self.stop.load(Ordering::SeqCst) {
                return Body::Dropped;
            }
            let want = chunk.len().min((len - written) as usize);
            match s.read(&mut chunk[..want]) {
                Ok(0) => return Body::Dropped,
                Ok(n) => {
                    if let Err(e) = file.write_all(&chunk[..n]) {
                        return disk(e);
                    }
                    written += n as u64;
                    last = Instant::now();
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) =>
                {
                    if last.elapsed() >= self.limits.slow_read {
                        return Body::Dropped;
                    }
                }
                Err(_) => return Body::Dropped,
            }
        }
        match file.sync_all() {
            Ok(()) => Body::Done,
            Err(e) => disk(e),
        }
    }
}

/// `part` renamed to a free name in `dir`, never over a file: where the
/// file system has `RENAME_NOREPLACE` the kernel refuses an existing
/// name; elsewhere (exFAT) the free name just chosen is renamed to.
fn place(part: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    for _ in 0..1000 {
        let target = free_name(dir, name);
        match rename_noreplace(part, &target) {
            Ok(()) => return Ok(target),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e)
                if matches!(
                    e.raw_os_error(),
                    Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP)
                ) =>
            {
                if fs::symlink_metadata(&target).is_ok() {
                    continue;
                }
                fs::rename(part, &target)?;
                return Ok(target);
            }
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    const RENAME_NOREPLACE: libc::c_uint = 1;
    let from = CString::new(from.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    let to = CString::new(to.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    // SAFETY: both are valid NUL-terminated paths for the call's duration.
    let r = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// What a screen holds: the console's server or a fake.
pub trait Transfer: Send {
    fn poll(&mut self) -> Vec<TransferEvent>;
    /// What the QR holds.
    fn url(&self) -> String;
    /// "192.168.3.14:8080".
    fn address(&self) -> String;
    /// "482 917".
    fn pin(&self) -> String;
    /// S19's A: a new PIN; the PIN shown.
    fn new_pin(&mut self) -> String;
    fn running(&self) -> bool;
}

impl Transfer for TransferServer {
    fn poll(&mut self) -> Vec<TransferEvent> {
        TransferServer::poll(self)
    }
    fn url(&self) -> String {
        TransferServer::url(self)
    }
    fn address(&self) -> String {
        self.addr.to_string()
    }
    fn pin(&self) -> String {
        self.pin.clone()
    }
    fn new_pin(&mut self) -> String {
        TransferServer::new_pin(self)
    }
    fn running(&self) -> bool {
        TransferServer::running(self)
    }
}

/// Starts the server in a language, uploads going under a roms folder.
pub type StartTransfer = Arc<dyn Fn(&str, &Path) -> io::Result<Box<dyn Transfer>> + Send + Sync>;

/// The console's: the LAN address of the default route.
pub fn system() -> StartTransfer {
    Arc::new(|lang, roms| {
        TransferServer::start(lang, roms).map(|s| Box::new(s) as Box<dyn Transfer>)
    })
}

/// Nothing reachable (tests' default): no network.
pub fn offline() -> StartTransfer {
    Arc::new(|_, _| Err(ErrorKind::NetworkUnreachable.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peers_outside_the_lan_are_refused() {
        for ip in [
            "10.0.0.2",
            "172.16.5.1",
            "192.168.3.40",
            "169.254.1.1",
            "127.0.0.1",
            "::1",
            "fd12::1",
            "fe80::1",
        ] {
            assert!(lan_peer(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "100.64.0.1", "172.32.0.1", "2001:db8::1"] {
            assert!(!lan_peer(ip.parse().unwrap()), "{ip}");
        }
    }
}
