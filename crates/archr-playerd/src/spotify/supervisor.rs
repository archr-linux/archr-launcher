//! Spotify Soloist as the daemon's child (plan 4, Task 3): started while
//! Spotify is enabled and the app is connected or Spotify plays, stopped
//! `IDLE_STOP` after both end; restarted with backoff when it crashes or
//! hangs, once per network change (a running Soloist stops answering
//! discovery after the Wi-Fi reconnects), at once after a renewal (exit
//! `10`: the build expired), and when it grows past `RSS_CEILING` while
//! idle. Its local WebSocket (`--ws 127.0.0.1:0`, no authentication:
//! loopback only) is read without blocking; `Bridge` turns its messages
//! into the snapshot.
//!
//! Layout of the root (`/storage/.config/arch-player/spotify`):
//! `current/soloist` (the build Task 4 installs), `data/` (Soloist's
//! `-D`: the key, the pairing, `ws.port`), `cache/` (`-C`), `name` (the
//! console's name in the Spotify apps, when the user changed it), `off`
//! (Spotify switched off).
//!
//! The daemon never sends `deactivate`: Soloist answers it exactly like a
//! takeover by another device, and `elsewhere` must mean another device.

use super::install::{self, Build};
use super::ws::{get_queue, to_soloist, Bridge, Change, Out};
use archr_player_proto::{Command, Snapshot, SpotifyError, SpotifyInfo, SpotifyState};
use std::io::{self, BufRead, BufReader, ErrorKind};
use std::net::TcpStream;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

/// No app connected and not playing for this long: Soloist stops (as
/// libmpv's idle release).
pub const IDLE_STOP: Duration = Duration::from_secs(120);
/// Waits before each start after a crash (the last one repeats).
pub const RESTART_BACKOFF: [Duration; 4] = [
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(60),
];
/// Idle above it for `RSS_HIGH_FOR`: restart; playing above it: logged
/// once.
pub const RSS_CEILING: u64 = 200 * 1024 * 1024;
pub const RSS_HIGH_FOR: Duration = Duration::from_secs(60);
/// `get_state` this often; nothing back within `PING_TIMEOUT`: hung.
pub const STATE_PING: Duration = Duration::from_secs(10);
pub const PING_TIMEOUT: Duration = Duration::from_secs(5);
/// From the start to an open WebSocket at most this long, else hung.
pub const START_TIMEOUT: Duration = Duration::from_secs(10);
/// How often the network signature and the RSS are read.
pub const NET_EVERY: Duration = Duration::from_secs(5);
pub const RSS_EVERY: Duration = Duration::from_secs(5);
/// Running this long resets the backoff.
pub const STABLE_AFTER: Duration = Duration::from_secs(60);
/// An inactive console is shown as `elsewhere` only after this long:
/// at pairing Soloist goes active, inactive and active again within ~1.3 s
/// (recorded 2026-12-11).
pub const ELSEWHERE_DEBOUNCE: Duration = Duration::from_secs(2);
/// Crashes in a row before the state says so (`failed: crashed`); the
/// supervisor keeps trying every `RESTART_BACKOFF[3]`.
pub const CRASHES_SHOWN: usize = 4;
/// Soloist's exit code when its build expired.
pub const EXIT_EXPIRED: i32 = 10;
/// The volume Soloist starts with, every start: 100 is unity gain, like
/// mpv's 100, so at the console's maximum Spotify is as loud as the rest
/// (the volume keys set the system sink). Soloist's own default is 40;
/// a lower volume the phone set is not carried into the next start.
pub const START_VOLUME: u8 = 100;
/// Soloist's cache cap in MB (`-z`; its minimum).
pub const CACHE_MB: u32 = 100;
/// A failed renewal is tried again after this long (on its own: renewal
/// never needs the user).
pub const RENEW_AGAIN: Duration = Duration::from_secs(3600);
/// Largest message taken from Soloist (a full `queue_changed` is ~40 KB).
const MAX_MESSAGE: usize = 1 << 20;

/// Downloads and installs a new build into the root (Task 4's
/// `install::renew`), reporting progress 0-100. Runs on its own thread.
pub type Renewer = Arc<dyn Fn(&Path, &mut dyn FnMut(u8)) -> Result<(), String> + Send + Sync>;

type NetFn = Box<dyn FnMut() -> Option<u64> + Send>;

enum RenewMsg {
    Progress(u8),
    Done(Result<(), String>),
}

struct Running {
    child: Child,
    started: Instant,
    ws: Option<WebSocket<TcpStream>>,
    /// When the WebSocket was last lost (or the start): a new one is due
    /// by `START_TIMEOUT` after it.
    ws_lost: Instant,
    last_ping: Instant,
    /// A `get_state` went out at that time and nothing came back since.
    ping_out: Option<Instant>,
    rss_high_since: Option<Instant>,
    rss_logged: bool,
}

pub struct Supervisor {
    root: PathBuf,
    device: String,
    enabled: bool,
    run: Option<Running>,
    bridge: Bridge,
    /// When the next start may happen (backoff).
    next_start: Option<Instant>,
    crashes: usize,
    /// A restart was asked for (network change, rename) at the next tick.
    restart_now: bool,
    net: NetFn,
    /// The last signature read (None: no route); None before the first.
    net_sig: Option<Option<u64>>,
    net_read: Option<Instant>,
    rss_read: Option<Instant>,
    idle_since: Option<Instant>,
    /// The console went inactive at that time; reported as `elsewhere`
    /// once it has stayed so for ELSEWHERE_DEBOUNCE.
    inactive_since: Option<Instant>,
    elsewhere_told: bool,
    renewer: Renewer,
    renewing: Option<(Receiver<RenewMsg>, u8)>,
    /// The renewal under way is the quiet one at `RENEW_AT` (Soloist keeps
    /// running, the state does not show it).
    renew_bg: bool,
    renew_failed: bool,
    /// When a failed renewal (either kind) is tried again.
    renew_again_at: Option<Instant>,
    /// The build in use (`install::current`), read again after a start,
    /// a renewal and Soloist's expiry line.
    build: Option<Build>,
    /// Soloist logged its expiry: `build` is read again.
    expiry_noted: Arc<AtomicBool>,
    /// The build the running Soloist was started from.
    run_build: Option<PathBuf>,
    /// "Continuar tocando nos jogos" (`<root>/keep_in_games`).
    keep_in_games: bool,
}

/// The build Task 4 installs.
fn binary(root: &Path) -> PathBuf {
    root.join("current/soloist")
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Whether a line of Soloist's output may reach the daemon's log: never
/// one holding the key, an `Authorization` header or the account's user
/// name ("logged in as <user>").
pub fn log_line_ok(line: &str, key: Option<&str>) -> bool {
    if key.is_some_and(|k| !k.is_empty() && line.contains(k)) {
        return false;
    }
    let lower = line.to_ascii_lowercase();
    !(lower.contains("authorization") || lower.contains("logged in as"))
}

/// The interface of the default IPv4 route that is up, from
/// `/proc/net/route`.
pub fn default_route_iface(route: &str) -> Option<String> {
    route.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let flags = u32::from_str_radix(f.get(3)?, 16).ok()?;
        (f.get(1) == Some(&"00000000") && flags & 1 != 0).then(|| f[0].to_owned())
    })
}

/// The interface of the default IPv6 route, from `/proc/net/ipv6_route`.
fn default_route6_iface(route: &str) -> Option<String> {
    route.lines().find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let iface = *f.get(9)?;
        let zero = "00000000000000000000000000000000";
        (f[0] == zero && f[1] == "00" && iface != "lo").then(|| iface.to_owned())
    })
}

/// The addresses of `iface` (getifaddrs), as text.
fn addresses(iface: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `head` with a list freed below.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return out;
    }
    let mut p = head;
    while !p.is_null() {
        // SAFETY: p walks the list getifaddrs returned.
        let ifa = unsafe { &*p };
        p = ifa.ifa_next;
        if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
            continue;
        }
        // SAFETY: ifa_name is a NUL-terminated string.
        let name = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) };
        if name.to_bytes() != iface.as_bytes() {
            continue;
        }
        // SAFETY: ifa_addr points at a sockaddr of its family.
        let family = unsafe { (*ifa.ifa_addr).sa_family } as i32;
        if family == libc::AF_INET {
            let a = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
            out.push(std::net::Ipv4Addr::from(u32::from_be(a.sin_addr.s_addr)).to_string());
        } else if family == libc::AF_INET6 {
            let a = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in6) };
            out.push(std::net::Ipv6Addr::from(a.sin6_addr.s6_addr).to_string());
        }
    }
    // SAFETY: head came from getifaddrs.
    unsafe { libc::freeifaddrs(head) };
    out.sort();
    out
}

/// A hash of the default route's interface, its addresses, its link
/// state and how often its carrier changed (a Wi-Fi drop and reconnect
/// between two reads still changes it); None without a default route.
pub fn net_signature() -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    let iface = default_route_iface(&read("/proc/net/route"))
        .or_else(|| default_route6_iface(&read("/proc/net/ipv6_route")))?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    iface.hash(&mut h);
    addresses(&iface).hash(&mut h);
    let sys = format!("/sys/class/net/{iface}");
    read(&format!("{sys}/operstate")).trim().hash(&mut h);
    read(&format!("{sys}/carrier_changes")).trim().hash(&mut h);
    Some(h.finish())
}

/// VmRSS of `pid` and its children (Soloist runs a crash handler), bytes.
fn rss(pid: u32) -> u64 {
    let one = |pid: &str| -> u64 {
        std::fs::read_to_string(format!("/proc/{pid}/status"))
            .ok()
            .and_then(|s| {
                s.lines()
                    .find_map(|l| l.strip_prefix("VmRSS:"))
                    .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
            })
            .unwrap_or(0)
            * 1024
    };
    let pid = pid.to_string();
    let children =
        std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap_or_default();
    one(&pid) + children.split_whitespace().map(one).sum::<u64>()
}

/// The device name Soloist gets: the user's (`<root>/name`), else
/// "ArcherOS (<model>)" from the device tree.
pub fn device_name(root: &Path) -> String {
    device_name_for(root, &model())
}

/// [`device_name`] for a given device-tree model.
pub fn device_name_for(root: &Path, model: &str) -> String {
    saved_name(root, model).unwrap_or_else(|| default_name_for(model))
}

/// The name in `<root>/name`, if the user chose one. The default of before
/// the rename to ArcherOS ("Arch R (<model>)", written by Padrão) is no
/// choice: it reads as none, so the console takes the new default.
fn saved_name(root: &Path, model: &str) -> Option<String> {
    let n = std::fs::read_to_string(root.join("name")).ok()?;
    let n = n.trim();
    (!n.is_empty() && n != old_default_name(model)).then(|| n.to_owned())
}

/// The default name up to 0.16: "Arch R (<model>)", cut alike.
fn old_default_name(model: &str) -> String {
    if model.is_empty() {
        "Arch R".into()
    } else {
        format!("Arch R ({model})")
            .chars()
            .take(archr_player_proto::MAX_SPOTIFY_NAME)
            .collect()
    }
}

/// The device tree's model ("Game Console R36S"), empty off a console.
fn model() -> String {
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    model
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .to_owned()
}

/// "ArcherOS (<device-tree model>)" (S32c's Padrão), capped at
/// [`archr_player_proto::MAX_SPOTIFY_NAME`] characters; "ArcherOS" without
/// a model.
pub fn default_name() -> String {
    default_name_for(&model())
}

/// [`default_name`] for a given device-tree model.
pub fn default_name_for(model: &str) -> String {
    if model.is_empty() {
        "ArcherOS".into()
    } else {
        let name = format!("ArcherOS ({model})");
        name.chars()
            .take(archr_player_proto::MAX_SPOTIFY_NAME)
            .collect()
    }
}

/// Soloist's output into the daemon's log, line by line, through
/// `log_line_ok`; its "client expires in N days" is kept with the build.
fn forward_log(
    pipe: impl io::Read + Send + 'static,
    key: Option<String>,
    root: PathBuf,
    noted: Arc<AtomicBool>,
) {
    let spawn = std::thread::Builder::new()
        .name("soloist-log".into())
        .spawn(move || {
            for line in BufReader::new(pipe).lines() {
                let Ok(line) = line else { return };
                if line.contains("client expires in") && install::note_expiry(&root, &line) {
                    noted.store(true, Relaxed);
                }
                if log_line_ok(&line, key.as_deref()) {
                    log::info!("soloist: {line}");
                }
            }
        });
    if let Err(e) = spawn {
        log::warn!("soloist log thread: {e}");
    }
}

/// SIGTERM to Soloist's process group, SIGKILL after 1 s; reaped.
fn kill(child: &mut Child) {
    let pgid = child.id() as i32;
    // SAFETY: signals to the group the child leads (process_group(0)).
    unsafe { libc::kill(-pgid, libc::SIGTERM) };
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        if let Ok(Some(_)) = child.try_wait() {
            // The crash handler may outlive it by a moment.
            // SAFETY: as above.
            unsafe { libc::kill(-pgid, libc::SIGKILL) };
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // SAFETY: as above.
    unsafe { libc::kill(-pgid, libc::SIGKILL) };
    let _ = child.wait();
}

/// Opens Soloist's WebSocket from `<data>/ws.port`; None while the file
/// or the server is not there yet.
fn connect(data: &Path) -> Option<WebSocket<TcpStream>> {
    let port: u16 = std::fs::read_to_string(data.join("ws.port"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let stream =
        TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500))
            .ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .ok()?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let url = format!("ws://127.0.0.1:{port}/");
    match tungstenite::client::client_with_config(url, stream, Some(config)) {
        Ok((ws, _)) => {
            ws.get_ref().set_nonblocking(true).ok()?;
            Some(ws)
        }
        Err(e) => {
            log::warn!("soloist websocket: {e}");
            None
        }
    }
}

impl Supervisor {
    /// `dir`: the Spotify root; `device`: the name used until the user
    /// renames the console (`<root>/name` wins).
    pub fn new(dir: PathBuf, device: String) -> Self {
        let device = saved_name(&dir, &model()).unwrap_or(device);
        let dir_for_build = dir.clone();
        Supervisor {
            enabled: !dir.join("off").exists(),
            keep_in_games: dir.join("keep_in_games").exists(),
            root: dir,
            device,
            run: None,
            bridge: Bridge::new(),
            next_start: None,
            crashes: 0,
            restart_now: false,
            net: Box::new(net_signature),
            net_sig: None,
            net_read: None,
            rss_read: None,
            idle_since: None,
            inactive_since: None,
            elsewhere_told: false,
            renewer: Arc::new(|_: &Path, _: &mut dyn FnMut(u8)| {
                Err("renewal not available in this build".into())
            }),
            renewing: None,
            renew_bg: false,
            renew_failed: false,
            renew_again_at: None,
            build: install::current(&dir_for_build),
            expiry_noted: Arc::new(AtomicBool::new(false)),
            run_build: None,
        }
    }

    /// The network signature source (`net_signature` by default).
    pub fn with_net(mut self, f: impl FnMut() -> Option<u64> + Send + 'static) -> Self {
        self.net = Box::new(f);
        self
    }

    /// What renews the build on exit `10` and `spotify_renew`.
    pub fn with_renewer(mut self, f: Renewer) -> Self {
        self.renewer = f;
        self
    }

    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    pub fn pid(&self) -> Option<u32> {
        self.run.as_ref().map(|r| r.child.id())
    }

    /// The WebSocket is open.
    pub fn connected(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.ws.is_some())
    }

    pub fn logged_in(&self) -> bool {
        self.running() && self.bridge.logged_in()
    }

    /// This console holds the account's playback.
    pub fn here(&self) -> bool {
        self.logged_in() && self.bridge.active()
    }

    /// Spotify plays on this console.
    pub fn playing(&self) -> bool {
        self.running() && self.bridge.playing()
    }

    /// For the daemon's poll(2): Soloist's socket.
    pub fn fd(&self) -> Option<RawFd> {
        self.run
            .as_ref()
            .and_then(|r| r.ws.as_ref())
            .map(|ws| ws.get_ref().as_raw_fd())
    }

    fn offline(&self) -> bool {
        self.net_sig == Some(None)
    }

    /// Where Spotify stands; None when it was never set up (no root).
    pub fn info(&self, now: Instant) -> Option<SpotifyInfo> {
        if !self.root.exists() {
            return None;
        }
        let mut info = self
            .bridge
            .snapshot(unix_ms())
            .spotify
            .unwrap_or(SpotifyInfo {
                state: SpotifyState::Waiting,
                device: String::new(),
                controller: None,
                cover: None,
                album: None,
                year: None,
                valid_until: None,
                repeat_context: false,
                queue: Vec::new(),
                keep_in_games: false,
            });
        info.device = self.device.clone();
        info.keep_in_games = self.keep_in_games;
        info.valid_until = self
            .build
            .as_ref()
            .and_then(|b| b.valid_until().duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        info.state = if !self.enabled {
            SpotifyState::Off
        } else if let Some((_, pct)) = self.renewing.as_ref().filter(|_| !self.renew_bg) {
            SpotifyState::Renewing { pct: *pct }
        } else if self.renew_failed {
            SpotifyState::Failed {
                error: SpotifyError::Download,
            }
        } else if !binary(&self.root).exists() {
            SpotifyState::NotInstalled
        } else if self.offline() {
            SpotifyState::Offline
        } else if self.crashes >= CRASHES_SHOWN {
            SpotifyState::Failed {
                error: SpotifyError::Crashed,
            }
        } else if !self.connected() {
            SpotifyState::Starting
        } else {
            match info.state {
                SpotifyState::Elsewhere
                    if self
                        .inactive_since
                        .is_some_and(|t| now.duration_since(t) < ELSEWHERE_DEBOUNCE) =>
                {
                    SpotifyState::Active
                }
                s => s,
            }
        };
        Some(info)
    }

    /// The snapshot while Spotify is the active source.
    pub fn snapshot(&self, now: Instant) -> Snapshot {
        let mut snap = self.bridge.snapshot(unix_ms());
        snap.spotify = self.info(now);
        if !self.running() {
            snap.playing = false;
        }
        snap
    }

    /// Spotify on or off (`spotify_enable`); remembered in `<root>/off`.
    pub fn set_enabled(&mut self, on: bool) -> io::Result<()> {
        let off = self.root.join("off");
        if on {
            match std::fs::remove_file(&off) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            }
            self.crashes = 0;
            self.next_start = None;
            self.renew_failed = false;
        } else {
            std::fs::create_dir_all(&self.root)?;
            std::fs::write(&off, "")?;
            self.stop();
        }
        self.enabled = on;
        Ok(())
    }

    /// The console's name in the Spotify apps; Soloist restarts with it.
    pub fn rename(&mut self, name: &str, _now: Instant) -> io::Result<()> {
        let name = name.trim();
        std::fs::create_dir_all(&self.root)?;
        std::fs::write(self.root.join("name"), format!("{name}\n"))?;
        self.device = name.to_owned();
        if self.running() {
            self.restart_now = true;
        }
        Ok(())
    }

    /// "Renovar agora": a new build in the background; Soloist is stopped
    /// and started again when it is in.
    pub fn renew(&mut self) {
        if self.renewing.is_none() {
            self.stop();
            self.start_renewal(false);
        } else if self.renew_bg {
            // The quiet one becomes the user's: shown, Soloist waits.
            self.renew_bg = false;
            self.stop();
        }
    }

    /// One message to Soloist, if its WebSocket is open; a failure is
    /// logged (the next ping finds a dead socket).
    fn send_out(&mut self, out: Out) {
        let Some(ws) = self.run.as_mut().and_then(|r| r.ws.as_mut()) else {
            return;
        };
        let Out::Cmd(v) = out;
        match ws.send(Message::text(v.to_string())) {
            Ok(()) => {}
            Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
            Err(e) => log::warn!("soloist: {e}"),
        }
    }

    /// "Continuar tocando nos jogos" (S10k): remembered in
    /// `<root>/keep_in_games`.
    pub fn set_keep_in_games(&mut self, on: bool) -> io::Result<()> {
        let file = self.root.join("keep_in_games");
        if on {
            std::fs::create_dir_all(&self.root)?;
            std::fs::write(&file, "")?;
        } else {
            match std::fs::remove_file(&file) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        self.keep_in_games = on;
        Ok(())
    }

    /// Spotify goes on over a game.
    pub fn keep_in_games(&self) -> bool {
        self.keep_in_games
    }

    /// Sends what `cmd` means to Soloist (nothing for commands that are
    /// not Soloist's). Never `deactivate`.
    pub fn send(&mut self, cmd: &Command) -> Result<(), String> {
        let snap = self.bridge.snapshot(unix_ms());
        let out = to_soloist(cmd, &snap);
        let ws = self
            .run
            .as_mut()
            .and_then(|r| r.ws.as_mut())
            .ok_or("spotify is not running")?;
        for Out::Cmd(v) in out {
            debug_assert_ne!(v["command"], "deactivate");
            match ws.send(Message::text(v.to_string())) {
                Ok(()) => {}
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(format!("soloist: {e}")),
            }
        }
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(mut r) = self.run.take() {
            if let Some(mut ws) = r.ws.take() {
                let _ = ws.close(None);
                let _ = ws.flush();
            }
            kill(&mut r.child);
        }
        self.bridge = Bridge::new();
        self.inactive_since = None;
        self.elsewhere_told = false;
    }

    fn start(&mut self, now: Instant) {
        let data = self.data();
        let cache = self.root.join("cache");
        for d in [&data, &cache] {
            if let Err(e) = std::fs::create_dir_all(d) {
                log::warn!("soloist: {}: {e}", d.display());
            }
        }
        let _ = std::fs::remove_file(data.join("ws.port"));
        let volume = START_VOLUME;
        let key = install::read_key(&self.root);
        let mut cmd = std::process::Command::new(binary(&self.root));
        cmd.arg("-n")
            .arg(&self.device)
            .arg("-D")
            .arg(&data)
            .arg("-C")
            .arg(&cache)
            .args(["-z", &CACHE_MB.to_string()])
            .args(["--ws", "127.0.0.1:0"])
            .args(["-i", &volume.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let parent = std::process::id() as libc::pid_t;
        // SAFETY: only async-signal-safe calls between fork and exec.
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                    return Err(io::Error::last_os_error());
                }
                // The daemon died before prctl: nothing would signal us.
                if libc::getppid() != parent {
                    libc::_exit(1);
                }
                Ok(())
            });
        }
        match cmd.spawn() {
            Ok(mut child) => {
                for pipe in [
                    child
                        .stdout
                        .take()
                        .map(|p| Box::new(p) as Box<dyn io::Read + Send>),
                    child
                        .stderr
                        .take()
                        .map(|p| Box::new(p) as Box<dyn io::Read + Send>),
                ]
                .into_iter()
                .flatten()
                {
                    forward_log(
                        pipe,
                        key.clone(),
                        self.root.clone(),
                        self.expiry_noted.clone(),
                    );
                }
                self.run_build = std::fs::canonicalize(self.root.join("current")).ok();
                self.build = install::current(&self.root);
                log::info!("soloist started (pid {})", child.id());
                self.run = Some(Running {
                    child,
                    started: now,
                    ws: None,
                    ws_lost: now,
                    last_ping: now,
                    ping_out: None,
                    rss_high_since: None,
                    rss_logged: false,
                });
                self.idle_since = None;
            }
            Err(e) => {
                log::warn!("soloist: {e}");
                self.crashed(now);
            }
        }
    }

    /// One more crash in a row: the next start after the backoff.
    fn crashed(&mut self, now: Instant) {
        let wait = RESTART_BACKOFF[self.crashes.min(RESTART_BACKOFF.len() - 1)];
        self.crashes += 1;
        self.next_start = Some(now + wait);
    }

    fn start_renewal(&mut self, background: bool) {
        let (tx, rx) = mpsc::channel();
        let renewer = self.renewer.clone();
        let root = self.root.clone();
        let spawn = std::thread::Builder::new()
            .name("soloist-renew".into())
            .spawn(move || {
                let progress_tx = tx.clone();
                let mut progress = |p: u8| {
                    let _ = progress_tx.send(RenewMsg::Progress(p.min(100)));
                };
                let r = renewer(&root, &mut progress);
                let _ = tx.send(RenewMsg::Done(r));
            });
        match spawn {
            Ok(_) => {
                self.renewing = Some((rx, 0));
                self.renew_bg = background;
                self.renew_failed = false;
                self.renew_again_at = None;
            }
            Err(e) => {
                log::warn!("soloist renewal: {e}");
                self.renew_ended(Err(e.to_string()), background, Instant::now());
            }
        }
    }

    /// The renewal's progress; true when it ended now.
    fn poll_renewal(&mut self, now: Instant) -> bool {
        let Some((rx, pct)) = self.renewing.as_mut() else {
            return false;
        };
        loop {
            match rx.try_recv() {
                Ok(RenewMsg::Progress(p)) => *pct = p,
                Ok(RenewMsg::Done(r)) => {
                    self.renewing = None;
                    self.renew_ended(r, self.renew_bg, now);
                    return true;
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    self.renewing = None;
                    self.renew_ended(Err("renewal thread gone".into()), self.renew_bg, now);
                    return true;
                }
            }
        }
    }

    /// A renewal ended. The quiet one: on success Soloist restarts on the
    /// new build when nothing plays; a failure stays quiet (the old build
    /// still runs) and is tried again after `RENEW_AGAIN`. The user's or
    /// the expired build's: started at once on success; a failure shows
    /// (`failed: download`) and is tried again after `RENEW_AGAIN`.
    fn renew_ended(&mut self, r: Result<(), String>, background: bool, now: Instant) {
        self.renew_bg = false;
        self.build = install::current(&self.root);
        match r {
            Ok(()) => {
                log::info!("soloist renewed");
                self.renew_again_at = None;
                if background {
                    if self.running() && !self.playing() {
                        self.restart_now = true;
                    }
                } else {
                    self.crashes = 0;
                    self.next_start = Some(now);
                }
            }
            Err(e) => {
                log::warn!("soloist renewal: {e}");
                self.renew_again_at = Some(now + RENEW_AGAIN);
                if !background {
                    self.renew_failed = true;
                }
            }
        }
    }

    /// Renewals nobody asked for: the quiet one once the build is due
    /// (`install::renew_due`) and nothing plays, and a failed one again
    /// after `RENEW_AGAIN`. Never while offline.
    fn renew_on_its_own(&mut self, now: Instant, changes: &mut Vec<Change>) {
        if self.renewing.is_some() || !self.enabled || self.offline() || self.net_sig.is_none() {
            return;
        }
        if self.renew_again_at.is_some_and(|t| now < t) {
            return;
        }
        if self.renew_failed {
            log::info!("soloist: renewing again");
            self.start_renewal(false);
            changes.push(Change::State);
        } else if !self.playing()
            && self
                .build
                .as_ref()
                .is_some_and(|b| install::renew_due(b, SystemTime::now()))
        {
            log::info!("soloist: build due for renewal");
            self.start_renewal(true);
        }
    }

    /// The network signature, read every NET_EVERY; a change after a
    /// route was there (or after an outage) asks for one restart.
    fn watch_net(&mut self, now: Instant, changes: &mut Vec<Change>) {
        if self
            .net_read
            .is_some_and(|t| now.duration_since(t) < NET_EVERY)
        {
            return;
        }
        self.net_read = Some(now);
        let sig = (self.net)();
        let before = self.net_sig.replace(sig);
        match (before, sig) {
            (Some(prev), Some(_)) if prev != sig => {
                log::info!("network changed: soloist restarts");
                if self.running() {
                    self.restart_now = true;
                }
                changes.push(Change::State);
            }
            (Some(Some(_)), None) => changes.push(Change::State),
            _ => {}
        }
    }

    /// Reads what Soloist sent; false when the socket is gone.
    fn read_ws(&mut self, now: Instant, changes: &mut Vec<Change>) -> bool {
        let Some(run) = self.run.as_mut() else {
            return true;
        };
        let Some(ws) = run.ws.as_mut() else {
            return true;
        };
        loop {
            match ws.read() {
                Ok(Message::Text(t)) => {
                    run.ping_out = None;
                    for c in self.bridge.on_message(t.as_str()) {
                        match c {
                            Change::ControllerElsewhere(_) => {
                                self.inactive_since.get_or_insert(now);
                            }
                            c => changes.push(c),
                        }
                    }
                }
                Ok(_) => run.ping_out = None,
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => {
                    let _ = ws.flush();
                    return true;
                }
                Err(e) => {
                    log::info!("soloist websocket closed: {e}");
                    run.ws = None;
                    run.ws_lost = now;
                    run.ping_out = None;
                    return false;
                }
            }
        }
    }

    /// The debounced `elsewhere`: reported once the console stayed
    /// inactive for ELSEWHERE_DEBOUNCE.
    fn debounce_elsewhere(&mut self, now: Instant, changes: &mut Vec<Change>) {
        if self.here() {
            if self.inactive_since.take().is_some() {
                changes.push(Change::State);
            }
            self.elsewhere_told = false;
            return;
        }
        if let Some(t) = self.inactive_since {
            if !self.elsewhere_told && now.duration_since(t) >= ELSEWHERE_DEBOUNCE {
                self.elsewhere_told = true;
                changes.push(Change::ControllerElsewhere(String::new()));
                changes.push(Change::State);
            }
        }
    }

    /// Supervision: starts, stops, restarts, reads Soloist. `app_connected`:
    /// a client is subscribed (the app is open).
    pub fn tick(&mut self, now: Instant, app_connected: bool) -> Vec<Change> {
        let mut changes = Vec::new();
        if self.poll_renewal(now) {
            changes.push(Change::State);
        }
        self.watch_net(now, &mut changes);

        // Did it exit?
        if let Some(run) = self.run.as_mut() {
            if let Ok(Some(status)) = run.child.try_wait() {
                let lived = now.saturating_duration_since(run.started);
                self.run = None;
                self.bridge = Bridge::new();
                self.inactive_since = None;
                changes.push(Change::State);
                if status.code() == Some(EXIT_EXPIRED) {
                    log::info!("soloist: build expired, renewing");
                    if self.renewing.is_some() {
                        // The quiet one under way becomes the one to wait for.
                        self.renew_bg = false;
                    } else {
                        self.start_renewal(false);
                    }
                } else {
                    log::warn!("soloist exited: {status}");
                    if lived >= STABLE_AFTER {
                        self.crashes = 0;
                    }
                    self.crashed(now);
                }
            }
        }

        if self.running() && !self.read_ws(now, &mut changes) {
            changes.push(Change::State);
        }

        if self.expiry_noted.swap(false, Relaxed) {
            self.build = install::current(&self.root);
            changes.push(Change::State);
        }
        self.renew_on_its_own(now, &mut changes);

        let playing = self.playing();
        let wanted = self.enabled
            && binary(&self.root).exists()
            && (self.renewing.is_none() || self.renew_bg)
            && !self.renew_failed
            && (app_connected || playing);

        if self.running() {
            if app_connected || playing {
                self.idle_since = None;
            } else if self.idle_since.is_none() {
                self.idle_since = Some(now);
            }
            let idle_over = self
                .idle_since
                .is_some_and(|t| now.duration_since(t) >= IDLE_STOP);
            if !self.enabled || idle_over {
                log::info!("soloist stopped (idle or switched off)");
                self.stop();
                self.next_start = None;
                changes.push(Change::State);
            } else if self.restart_now && !self.offline() {
                self.restart_now = false;
                self.stop();
                self.start(now);
                changes.push(Change::State);
            } else {
                self.supervise(now, playing, &mut changes);
            }
        } else if self.restart_now {
            self.restart_now = false;
        }

        if !self.running()
            && wanted
            && !self.offline()
            && self.net_sig.is_some()
            && self.next_start.is_none_or(|t| now >= t)
        {
            self.next_start = None;
            self.start(now);
            changes.push(Change::State);
        }

        if let Some(run) = self.run.as_mut() {
            if run.crash_free_for(now) && self.crashes > 0 {
                self.crashes = 0;
            }
        }
        self.debounce_elsewhere(now, &mut changes);
        // Another track: what comes after it (S32b's X).
        if changes.contains(&Change::Track) {
            self.send_out(get_queue());
        }
        changes
    }

    /// A running Soloist: its socket, the hang check, the RSS ceiling.
    fn supervise(&mut self, now: Instant, playing: bool, changes: &mut Vec<Change>) {
        let data = self.data();
        let Some(run) = self.run.as_mut() else {
            return;
        };
        if run.ws.is_none() {
            if now.duration_since(run.ws_lost) >= START_TIMEOUT {
                log::warn!("soloist: no websocket in {START_TIMEOUT:?}, restarting");
                return self.hung(now, changes);
            }
            if let Some(ws) = connect(&data) {
                run.ws = Some(ws);
                run.last_ping = now;
                run.ping_out = None;
                changes.push(Change::State);
                self.started_once();
                // Soloist sends auth_state on connect; read it now.
                self.read_ws(now, changes);
            }
            return;
        }
        if let Some(sent) = run.ping_out {
            if now.duration_since(sent) >= PING_TIMEOUT {
                log::warn!("soloist: no answer to get_state, restarting");
                return self.hung(now, changes);
            }
        } else if now.duration_since(run.last_ping) >= STATE_PING {
            run.last_ping = now;
            if let Some(ws) = run.ws.as_mut() {
                let ping = r#"{"type":"command","command":"get_state"}"#;
                match ws.send(Message::text(ping)) {
                    Ok(()) => run.ping_out = Some(now),
                    Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => {
                        run.ping_out = Some(now)
                    }
                    Err(_) => {
                        run.ws = None;
                        run.ws_lost = now;
                    }
                }
            }
        }
        if self
            .rss_read
            .is_some_and(|t| now.duration_since(t) < RSS_EVERY)
        {
            return;
        }
        self.rss_read = Some(now);
        let Some(run) = self.run.as_mut() else {
            return;
        };
        let bytes = rss(run.child.id());
        if bytes <= RSS_CEILING {
            run.rss_high_since = None;
            return;
        }
        if playing {
            run.rss_high_since = None;
            if !run.rss_logged {
                run.rss_logged = true;
                log::warn!("soloist: {} MB while playing", bytes >> 20);
            }
            return;
        }
        let since = *run.rss_high_since.get_or_insert(now);
        if now.duration_since(since) >= RSS_HIGH_FOR {
            log::warn!("soloist: {} MB idle, restarting", bytes >> 20);
            self.stop();
            self.start(now);
            changes.push(Change::State);
        }
    }

    /// The Soloist started from the build in use answers: older builds
    /// can go (a new build replaces the old one only once it ran).
    fn started_once(&mut self) {
        let in_use = std::fs::canonicalize(self.root.join("current")).ok();
        if in_use.is_some() && self.run_build == in_use {
            if let Err(e) = install::prune(&self.root) {
                log::warn!("soloist: old builds: {e}");
            }
        }
    }

    /// Hung (no socket, no answer): killed, started again after the
    /// backoff.
    fn hung(&mut self, now: Instant, changes: &mut Vec<Change>) {
        self.stop();
        self.crashed(now);
        changes.push(Change::State);
    }
}

impl Running {
    fn crash_free_for(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) >= STABLE_AFTER
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop();
    }
}
