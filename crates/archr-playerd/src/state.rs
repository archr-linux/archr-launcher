//! The daemon's state machine over an `Engine`: queue, ownership, resume
//! saves, sleep timer and idle release. No I/O of its own besides the
//! resume file; `server` drives it.

use crate::engine::{Engine, EngineEvent, OverlaySpec};
use crate::queue::Queue;
use crate::reconnect::Policy;
use crate::resume::ResumeStore;
use crate::sleep::Sleep;
use crate::spotify::supervisor::Supervisor;
use crate::spotify::ws::Change;
use crate::tracks::HlsVariant;
use crate::tuya::Service;
use archr_player_proto::{
    choose, Command, Event, Header, Item, Kind, Reconnect, Reply, SleepAction, Snapshot, Variant,
    MAX_VARIANTS,
};
use std::time::{Duration, Instant};

/// A connection to the daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClientId(pub u64);

pub trait Power {
    fn power_off(&mut self);
    /// Sets the backlight to `level` % (the app's pocket mode left it
    /// down when it went). Nothing by default.
    fn backlight(&mut self, _level: u8) {}
}

/// `systemctl poweroff`; the backlight through `archr-levels`.
pub struct Systemctl;
impl Power for Systemctl {
    fn power_off(&mut self) {
        if let Err(e) = std::process::Command::new("systemctl")
            .arg("poweroff")
            .status()
        {
            log::error!("poweroff: {e}");
        }
    }

    fn backlight(&mut self, level: u8) {
        let status = std::process::Command::new("archr-levels")
            .args(["brightness", &level.to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .status();
        match status {
            Ok(s) if s.success() => log::info!("pocket: backlight set back to {level} %"),
            Ok(s) => log::error!("archr-levels brightness {level}: {s}"),
            Err(e) => log::error!("archr-levels: {e}"),
        }
    }
}

/// The lowest level set back after the pocket mode: archr-levels'
/// legible minimum (the app's BRIGHTNESS_MIN).
pub const BACKLIGHT_MIN: u8 = 10;
/// This daemon's version, in every snapshot (`Snapshot::daemon`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const SAVE_EVERY: Duration = Duration::from_secs(10);
const IDLE_RELEASE: Duration = Duration::from_secs(120);
/// After a file closes, how long before its memory is given back: mpv
/// frees the old file's buffers on its own threads after the switch, and
/// the next file is playing steadily by then (a video starts in ~2.5 s on
/// the RK3326; a release inside that start cost it ~100 ms on .14).
const RELEASE_AFTER: Duration = Duration::from_secs(5);
/// At most 4 position events per second.
const POS_EVERY: Duration = Duration::from_millis(250);
/// A file that plays with its position standing still this long is over:
/// mpv held it at the end without END_FILE (a FLAC whose stated length
/// lied, on the .10). Never the length: what mpv says is the length can
/// be wrong either way.
const STALL: Duration = Duration::from_secs(6);
/// Ticks further apart than this (the console slept) restart the stall
/// clock instead of counting the gap.
const TICK_GAP: Duration = Duration::from_secs(2);
pub const SPEED_MIN: f32 = 0.5;
pub const SPEED_MAX: f32 = 2.0;
/// The longest stream title kept, in characters (F088).
pub const TITLE_MAX: usize = 256;
/// The longest header value passed to a stream, in bytes.
pub const HEADER_MAX: usize = 1024;

/// A radio or stream: played from the network, tried again when it drops.
fn online(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::Radio | Kind::Stream))
}

/// What a station says is playing, without control characters (an ICY
/// title can carry any byte), trimmed, at most TITLE_MAX characters; None
/// when nothing is left.
pub fn clean_title(raw: &str) -> Option<String> {
    let clean: String = raw.chars().filter(|c| !c.is_control()).collect();
    let clean: String = clean.trim().chars().take(TITLE_MAX).collect();
    let clean = clean.trim_end();
    (!clean.is_empty()).then(|| clean.to_owned())
}

/// The title a backend reports for a stream: the ICY title, else its
/// media title unless that is only the URL or the URL's last part (what
/// mpv shows when the stream has no tags). Not cleaned yet.
pub fn title_from(icy: Option<&str>, media_title: Option<&str>, url: &str) -> Option<String> {
    if let Some(icy) = icy.filter(|t| !t.trim().is_empty()) {
        return Some(icy.to_owned());
    }
    let media = media_title.filter(|t| !t.trim().is_empty())?;
    let last = url.rsplit('/').next().unwrap_or(url);
    let bare = last.split(['?', '#']).next().unwrap_or(last);
    (media != url && media != last && media != bare).then(|| media.to_owned())
}

/// Only `Referer` and `User-Agent` reach a stream, once each, with a short
/// value that holds no control character (no header injection).
pub fn allowed_headers(headers: Vec<Header>) -> Vec<Header> {
    let mut out: Vec<Header> = Vec::new();
    for h in headers {
        let name = if h.name.eq_ignore_ascii_case("referer") {
            "Referer"
        } else if h.name.eq_ignore_ascii_case("user-agent") {
            "User-Agent"
        } else {
            continue;
        };
        let value = h.value.trim();
        if value.is_empty()
            || value.len() > HEADER_MAX
            || value.chars().any(char::is_control)
            || out.iter().any(|o| o.name == name)
        {
            continue;
        }
        out.push(Header {
            name: name.into(),
            value: value.into(),
        });
    }
    out
}

/// What to open for `item`: with its own files (two or more, the first
/// [`MAX_VARIANTS`]), the one `pick` names, else Automática's within
/// `cap`, as an item with that address; with the sizes the snapshot
/// lists (no addresses) and the one opened. Else the item as it is.
fn sized(
    item: &Item,
    pick: Option<usize>,
    cap: Option<u32>,
) -> (Item, Vec<Variant>, Option<usize>) {
    let files: Vec<&Variant> = item
        .variants
        .iter()
        .filter(|v| v.path.as_deref().is_some_and(|p| !p.is_empty()))
        .take(MAX_VARIANTS)
        .collect();
    if files.len() < 2 {
        return (item.clone(), Vec::new(), None);
    }
    let sizes: Vec<Variant> = files
        .iter()
        .map(|v| Variant {
            height: v.height,
            bitrate: v.bitrate,
            path: None,
        })
        .collect();
    let i = pick
        .filter(|i| *i < files.len())
        .or_else(|| choose(&sizes, cap))
        .unwrap_or(0);
    let mut file = item.clone();
    file.path = files[i].path.clone().unwrap_or_default();
    file.variants.clear();
    (file, sizes, Some(i))
}

fn with_allowed_headers(mut items: Vec<Item>) -> Vec<Item> {
    for it in &mut items {
        if !it.headers.is_empty() {
            it.headers = allowed_headers(std::mem::take(&mut it.headers));
        }
    }
    items
}

pub struct Player<E: Engine, P: Power> {
    engine: E,
    power: P,
    resume: ResumeStore,
    sleep: Sleep,
    queue: Option<Queue>,
    snap: Snapshot,
    /// The client that loaded the video or stream; music and radio have
    /// none.
    owner: Option<ClientId>,
    /// "Apagar tela": the client that turned the backlight down and the
    /// level to set back if it goes without waking the screen (killed,
    /// crashed: the kernel closes its socket however it died).
    pocket: Option<(ClientId, u8)>,
    /// A file is open in the engine (playing or paused).
    open: bool,
    /// The engine's backend is alive (released after IDLE_RELEASE stopped).
    live: bool,
    stopped_at: Option<Instant>,
    last_save: Instant,
    /// The position moved since the last resume save.
    dirty: bool,
    last_pos_event: Option<Instant>,
    /// When the open file's position last moved while it played; None
    /// until it gives a first position (STALL).
    moved_at: Option<Instant>,
    last_tick: Option<Instant>,
    /// When to give back what the last closed file left (follow-up n).
    release_at: Option<Instant>,
    /// When a dropped radio or stream gets its next try (F089).
    reconnect: Policy,
    retry_at: Option<Instant>,
    /// A radio past its quick tries waits for the network: the later
    /// tries made so far (`reconnect::later`).
    waiting: Option<u32>,
    /// A State event is due.
    changed: bool,
    pending: Vec<Event>,
    seed: u64,
    /// The last Load's items are live (IPTV channels): see `on_air`.
    live_items: bool,
    /// Automática's cap, from the last Load.
    max_height: Option<u32>,
    /// The open HLS master's sizes as mpv lists them (tracks to select).
    hls: Vec<HlsVariant>,
    /// Spotify through Soloist (plan 4), once the daemon runs it.
    spotify: Option<Supervisor>,
    /// Spotify is the active source: the snapshot is `spot_view`.
    spot_source: bool,
    /// Spotify played at the last tick (its start takes the source).
    spot_was_playing: bool,
    spot_view: Snapshot,
    /// A client is subscribed (the app is open).
    app_connected: bool,
    /// The client that started the Casa Smart link in progress.
    link_owner: Option<ClientId>,
    /// Casa Smart's worker (plan 5, Task 15), once the daemon runs it.
    tuya: Option<Service>,
    /// The last `Service::version` put in the snapshot.
    tuya_seen: u64,
}

impl<E: Engine, P: Power> Player<E, P> {
    pub fn new(engine: E, power: P, resume: ResumeStore, now: Instant) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Player {
            engine,
            power,
            resume,
            sleep: Sleep::default(),
            queue: None,
            snap: Snapshot {
                daemon: Some(VERSION.into()),
                ..Snapshot::default()
            },
            owner: None,
            pocket: None,
            open: false,
            live: false,
            live_items: false,
            stopped_at: Some(now),
            last_save: now,
            dirty: false,
            last_pos_event: None,
            moved_at: None,
            last_tick: None,
            release_at: None,
            reconnect: Policy::default(),
            retry_at: None,
            waiting: None,
            changed: false,
            pending: Vec::new(),
            seed,
            max_height: None,
            hls: Vec::new(),
            spotify: None,
            spot_source: false,
            spot_was_playing: false,
            spot_view: Snapshot {
                daemon: Some(VERSION.into()),
                ..Snapshot::default()
            },
            app_connected: false,
            link_owner: None,
            tuya: None,
            tuya_seen: 0,
        }
    }

    /// Casa Smart through this worker (plan 5, Task 15).
    pub fn with_tuya(mut self, svc: Service) -> Self {
        self.tuya_seen = svc.version();
        self.tuya = Some(svc);
        self
    }

    /// The worker's wake pipe, for the server's poll(2).
    pub fn tuya_fd(&self) -> Option<std::os::fd::RawFd> {
        self.tuya.as_ref().map(Service::wake_fd)
    }

    /// Empties the wake pipe (the server calls it after every poll).
    pub fn drain_tuya_wake(&self) {
        if let Some(t) = self.tuya.as_ref() {
            t.drain_wake();
        }
    }

    /// The worker published since the last look: the snapshot follows.
    fn refresh_tuya(&mut self) {
        let Some(t) = self.tuya.as_ref() else {
            return;
        };
        let v = t.version();
        if v == self.tuya_seen {
            return;
        }
        self.tuya_seen = v;
        let info = t.info();
        if info != self.snap.tuya {
            self.snap.tuya = info.clone();
            self.spot_view.tuya = info;
            self.changed = true;
        }
    }

    /// Casa Smart's commands; None for any other.
    fn tuya_apply(&mut self, cmd: &Command) -> Option<Result<(), String>> {
        let own = matches!(
            cmd,
            Command::TuyaLinkStart { .. }
                | Command::TuyaLinkCancel
                | Command::TuyaList { .. }
                | Command::TuyaSet { .. }
                | Command::TuyaForget
        );
        if !own {
            return None;
        }
        let Some(t) = self.tuya.as_ref() else {
            return Some(Err("tuya is not available".into()));
        };
        Some(match cmd {
            Command::TuyaLinkStart { user_code } => t.link_start(user_code),
            Command::TuyaLinkCancel => t.link_cancel(),
            Command::TuyaList { refresh } => t.list(*refresh),
            Command::TuyaSet { device, set } => t.set(device, *set),
            _ => t.forget(),
        })
    }

    /// Spotify through this supervisor (plan 4).
    pub fn with_spotify(mut self, sup: Supervisor) -> Self {
        self.snap.spotify = sup.info(Instant::now());
        self.spotify = Some(sup);
        self
    }

    /// Whether the app is open (a subscribed client): Soloist runs while
    /// it is or while Spotify plays.
    pub fn set_app_connected(&mut self, on: bool) {
        self.app_connected = on;
    }

    /// Before the daemon leaves for its update: what was open keeps its
    /// resume position.
    pub fn save_before_exit(&mut self, now: Instant) {
        if self.open {
            self.save_resume(now);
        }
    }

    /// With its file replaced by an update (`exe_replaced`), the daemon
    /// may restart into the new one now: nothing plays (Spotify neither),
    /// no radio waits for the network and the app is closed. Until then
    /// it keeps serving; the server asks again later.
    pub fn restart_due(&self, exe_replaced: bool) -> bool {
        exe_replaced
            && !self.app_connected
            && !self.snapshot().playing
            && self.waiting.is_none()
            && self.retry_at.is_none()
            && !self.spotify.as_ref().is_some_and(Supervisor::playing)
    }

    /// Soloist's socket, for the server's poll(2).
    pub fn spotify_fd(&self) -> Option<std::os::fd::RawFd> {
        self.spotify.as_ref().and_then(Supervisor::fd)
    }

    /// Spotify takes the source: mpv pauses.
    fn take_spotify(&mut self, now: Instant) {
        if self.snap.playing {
            self.pause(now);
        }
        self.spot_source = true;
        self.refresh_spotify(now);
    }

    fn refresh_spotify(&mut self, now: Instant) {
        let Some(sup) = self.spotify.as_ref() else {
            return;
        };
        let info = sup.info(now);
        if info != self.snap.spotify {
            self.snap.spotify = info;
            self.changed = true;
        }
        if self.spot_source {
            let mut view = sup.snapshot(now);
            view.sleep_left = self.snap.sleep_left;
            view.eq = self.snap.eq.clone();
            view.tuya = self.snap.tuya.clone();
            view.daemon = self.snap.daemon.clone();
            if view != self.spot_view {
                self.spot_view = view;
            }
        }
    }

    /// Commands Spotify takes: its own, and the transport while it is the
    /// source. None: mpv's.
    fn spotify_apply(&mut self, cmd: &Command, now: Instant) -> Option<Result<(), String>> {
        // A game starts (owner's decision, plan 4): Spotify pauses unless
        // "Continuar tocando nos jogos" is on; mpv's music and radio go on
        // (the audio policy), so nothing else happens.
        if matches!(cmd, Command::GameStarted) {
            if let Some(sup) = self.spotify.as_mut() {
                if sup.playing() && !sup.keep_in_games() {
                    if let Err(e) = sup.send(&Command::Pause) {
                        log::warn!("spotify pause for a game: {e}");
                    }
                }
            }
            self.refresh_spotify(now);
            return Some(Ok(()));
        }
        let own = matches!(
            cmd,
            Command::SpotifyEnable { .. }
                | Command::SpotifyPlay { .. }
                | Command::SpotifyHere
                | Command::SpotifyRename { .. }
                | Command::SpotifyRenew
                | Command::SpotifyKeepInGames { .. }
        );
        let transport = self.spot_source
            && matches!(
                cmd,
                Command::Play
                    | Command::Pause
                    | Command::Toggle
                    | Command::Stop
                    | Command::Next
                    | Command::Prev
                    | Command::Seek { .. }
                    | Command::SetVolume { .. }
                    | Command::SetShuffle { .. }
                    | Command::SetRepeat { .. }
            );
        if !own && !transport {
            return None;
        }
        let Some(sup) = self.spotify.as_mut() else {
            return Some(Err("spotify is not available".into()));
        };
        let r = match cmd {
            Command::SpotifyEnable { on } => {
                let r = sup.set_enabled(*on).map_err(|e| e.to_string());
                if !on {
                    self.spot_source = false;
                }
                r
            }
            Command::SpotifyRename { name } => sup.rename(name, now).map_err(|e| e.to_string()),
            Command::SpotifyRenew => {
                sup.renew();
                Ok(())
            }
            Command::SpotifyKeepInGames { on } => {
                sup.set_keep_in_games(*on).map_err(|e| e.to_string())
            }
            Command::SpotifyPlay { .. } | Command::SpotifyHere => {
                let r = sup.send(cmd);
                if r.is_ok() {
                    self.take_spotify(now);
                }
                r
            }
            Command::Stop => sup.send(&Command::Pause),
            cmd => sup.send(cmd),
        };
        self.refresh_spotify(now);
        Some(r)
    }

    /// Soloist's supervision and the source: Spotify starting to play
    /// takes it (mpv pauses).
    fn tick_spotify(&mut self, now: Instant) {
        let app = self.app_connected;
        let Some(sup) = self.spotify.as_mut() else {
            return;
        };
        let changes = sup.tick(now, app);
        let playing = sup.playing();
        let running = sup.running();
        if !changes.is_empty() {
            self.changed = true;
        }
        if playing && !self.spot_was_playing {
            self.take_spotify(now);
            self.changed = true;
        }
        self.spot_was_playing = playing;
        if !running && self.spot_source {
            self.spot_source = false;
            self.changed = true;
        }
        self.refresh_spotify(now);
        if self.spot_source {
            let moved = changes.contains(&Change::Position);
            let due = self
                .last_pos_event
                .is_none_or(|t| now.duration_since(t) >= POS_EVERY);
            if (moved || self.spot_view.playing) && due {
                self.last_pos_event = Some(now);
                self.pending.push(Event::Position {
                    pos: self.spot_view.pos,
                    dur: self.spot_view.dur,
                });
            }
        }
    }

    /// The item playing carries its own files (not an HLS master).
    fn item_sized(&self) -> bool {
        self.snap
            .item
            .as_ref()
            .is_some_and(|i| i.variants.len() >= 2)
    }

    /// HLS variant `i` of the snapshot's list plays now.
    fn play_variant(&mut self, i: usize) {
        let Some(v) = self.hls.get(i) else {
            return;
        };
        self.engine.select_variant(v.video, v.audio);
        self.snap.variant_now = Some(i);
        self.changed = true;
    }

    /// What clients see: Spotify's snapshot while it is the source.
    pub fn snapshot(&self) -> &Snapshot {
        if self.spot_source {
            &self.spot_view
        } else {
            &self.snap
        }
    }

    /// The reply carries id 0; the server puts the request's id in.
    pub fn handle(&mut self, client: ClientId, cmd: Command, now: Instant) -> Reply {
        match cmd {
            Command::GetState => {
                return Reply::State {
                    id: 0,
                    state: self.snapshot().clone(),
                }
            }
            Command::Subscribe => return Reply::Ok { id: 0 },
            Command::Pocket { level } => {
                self.pocket = level.map(|l| (client, l.clamp(BACKLIGHT_MIN, 100)));
                return Reply::Ok { id: 0 };
            }
            _ => {}
        }
        if let Some(r) = self.tuya_apply(&cmd) {
            match (&cmd, &r) {
                (Command::TuyaLinkStart { .. }, Ok(())) => self.link_owner = Some(client),
                (Command::TuyaLinkCancel | Command::TuyaForget, _) => self.link_owner = None,
                _ => {}
            }
            return match r {
                Ok(()) => Reply::Ok { id: 0 },
                Err(error) => Reply::Err { id: 0, error },
            };
        }
        self.changed = true;
        if let Some(r) = self.spotify_apply(&cmd, now) {
            return match r {
                Ok(()) => Reply::Ok { id: 0 },
                Err(error) => Reply::Err { id: 0, error },
            };
        }
        let load = matches!(cmd, Command::Load { .. });
        let r = self.apply(client, cmd, now);
        // mpv plays (or was loaded): it is the source, Spotify pauses.
        if r.is_ok() && (load || self.snap.playing) {
            if let Some(sup) = self.spotify.as_mut() {
                if sup.playing() {
                    if let Err(e) = sup.send(&Command::Pause) {
                        log::warn!("spotify pause: {e}");
                    }
                }
            }
            self.spot_source = false;
        }
        match r {
            Ok(()) => Reply::Ok { id: 0 },
            Err(error) => Reply::Err { id: 0, error },
        }
    }

    fn apply(&mut self, client: ClientId, cmd: Command, now: Instant) -> Result<(), String> {
        match cmd {
            Command::Load {
                kind,
                items,
                start,
                at,
                lang,
                max_height,
                live,
            } => {
                self.max_height = max_height;
                self.live_items = live;
                if items.is_empty() {
                    return Err("nothing to play".into());
                }
                // Spotify plays in Soloist, never through a load.
                if kind == Kind::Spotify {
                    return Err("spotify is not loaded".into());
                }
                if let Some(langs) = lang.as_deref().and_then(crate::tracks::sub_langs) {
                    self.engine.set_sub_langs(&langs);
                }
                if self.open {
                    self.save_resume(now);
                }
                self.halt(now);
                // A speed chosen for one video does not follow the next
                // item (radio and TV played at 0.5x after one).
                if self.snap.speed != 1.0 {
                    self.engine.set_speed(1.0);
                    self.snap.speed = 1.0;
                }
                self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let q = Queue::new(with_allowed_headers(items), start, self.seed);
                let at = match (at, kind) {
                    (Some(at), _) => at,
                    (None, Kind::Video) => q
                        .current()
                        .and_then(|(_, it)| self.resume.video_at(&it.path))
                        .unwrap_or(0.0),
                    (None, _) => 0.0,
                };
                self.snap.queue_len = q.items().len();
                self.queue = Some(q);
                self.snap.kind = Some(kind);
                self.owner = matches!(kind, Kind::Video | Kind::Stream).then_some(client);
                self.open_current(at, now);
                self.queue_event();
            }
            Command::Play => {
                if self.open {
                    self.engine.set_pause(false);
                    self.snap.playing = true;
                } else if self.queue.is_some() {
                    // A live stream opens at its live edge.
                    let at = if online(self.snap.kind) {
                        0.0
                    } else {
                        self.snap.pos
                    };
                    self.open_current(at, now);
                } else {
                    return Err("nothing loaded".into());
                }
            }
            Command::Pause => self.pause(now),
            Command::Toggle => {
                if self.snap.playing {
                    self.pause(now);
                } else {
                    return self.apply(client, Command::Play, now);
                }
            }
            Command::Stop => {
                self.save_resume(now);
                self.halt(now);
                self.owner = None;
            }
            Command::Seek { secs, relative } => {
                if self.open {
                    self.engine.seek(secs, relative);
                }
            }
            Command::Next => {
                let (repeat, shuffle) = (self.snap.repeat, self.snap.shuffle);
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                q.advance(repeat, shuffle, true).ok_or("end of queue")?;
                self.open_current(0.0, now);
            }
            Command::Prev => {
                let shuffle = self.snap.shuffle;
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                q.back(shuffle).ok_or("start of queue")?;
                self.open_current(0.0, now);
            }
            Command::Jump { index } => {
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                q.jump(index).ok_or("no such item")?;
                self.open_current(0.0, now);
            }
            Command::QueueAdd { items } => {
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                if !items.is_empty() && q.add(with_allowed_headers(items)) == 0 {
                    return Err("queue full".into());
                }
                self.snap.queue_len = q.items().len();
                self.queue_event();
            }
            Command::QueueRemove { index } => {
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                let was_current = q.current().map(|(i, _)| i) == Some(index);
                if !q.remove(index) {
                    return Err("no such item".into());
                }
                self.snap.queue_len = q.items().len();
                if let Some((i, _)) = q.current() {
                    self.snap.index = i;
                }
                if was_current && self.open {
                    self.open_current(0.0, now);
                }
                self.queue_event();
            }
            Command::QueueMove { from, to } => {
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                if !q.move_item(from, to) {
                    return Err("no such item".into());
                }
                if let Some((i, _)) = q.current() {
                    self.snap.index = i;
                }
                self.queue_event();
            }
            Command::SetVolume { percent } => {
                let v = percent.min(100);
                self.engine.set_volume(v);
                self.snap.volume = v;
            }
            Command::SetShuffle { on } => self.snap.shuffle = on,
            Command::SetRepeat { mode } => self.snap.repeat = mode,
            Command::SetSpeed { speed } => {
                if !(SPEED_MIN..=SPEED_MAX).contains(&speed) {
                    return Err(format!("speed must be {SPEED_MIN} to {SPEED_MAX}"));
                }
                // Live playback runs at 1x: a radio always (mpv gives it a
                // duration that grows with its buffer), a stream while it
                // has no end.
                let live = self.snap.kind == Some(Kind::Radio)
                    || (online(self.snap.kind) && self.snap.dur.is_none());
                if speed != 1.0 && live {
                    return Err("live playback runs at normal speed".into());
                }
                self.engine.set_speed(speed);
                self.snap.speed = speed;
            }
            Command::SetEq { preset } => {
                let filter = crate::eq::filter(&preset)
                    .ok_or_else(|| format!("unknown equalizer preset {preset:?}"))?;
                self.engine.set_af("eq", filter.as_deref());
                self.snap.eq = preset;
            }
            Command::SetSleep { minutes, action } => {
                self.sleep.set(minutes, action, now)?;
                self.snap.sleep_left = self.sleep.left(now);
            }
            Command::SetAspect { aspect } => self.engine.set_aspect(aspect),
            Command::CycleTrack { track } => self.engine.cycle(track),
            Command::SetTrack { track, track_id } => self.engine.set_track(track, track_id),
            Command::AbLoop => self.engine.ab_loop(),
            Command::SetVariant { variant } => {
                let n = self.snap.variants.len();
                if n == 0 {
                    return Err("one size only".into());
                }
                if variant.is_some_and(|i| i >= n) {
                    return Err("no such variant".into());
                }
                self.snap.variant = variant;
                let Some(i) = variant.or_else(|| choose(&self.snap.variants, self.max_height))
                else {
                    return Ok(());
                };
                if !self.open {
                    return Ok(());
                }
                if !self.hls.is_empty() {
                    self.play_variant(i);
                } else {
                    // An item's own file: opened where it was (live: at
                    // its edge).
                    let kind = self.snap.kind.unwrap_or(Kind::Video);
                    let at = if self.snap.dur.is_some() {
                        self.snap.pos
                    } else {
                        0.0
                    };
                    let item = self
                        .queue
                        .as_ref()
                        .and_then(|q| q.current())
                        .map(|(_, it)| sized(it, Some(i), None).0)
                        .ok_or("nothing loaded")?;
                    self.engine.open(&item, kind, at)?;
                    self.snap.pos = at;
                    self.snap.variant_now = Some(i);
                    self.release_at = Some(now + RELEASE_AFTER);
                }
            }
            Command::Overlay {
                path,
                x,
                y,
                w,
                h,
                stride,
            } => self.engine.overlay(Some(&OverlaySpec {
                path,
                x,
                y,
                w,
                h,
                stride,
            })),
            Command::OverlayClear => self.engine.overlay(None),
            Command::SubLift { permille } => {
                if permille > 1000 {
                    return Err("lift must be 0 to 1000 per mille".into());
                }
                self.engine.set_sub_margin(permille);
            }
            // Answered in handle(): nothing a client sees changes.
            Command::Pocket { .. } | Command::GetState | Command::Subscribe => {}
            // Taken by spotify_apply (refused there without Spotify).
            Command::SpotifyEnable { .. }
            | Command::SpotifyPlay { .. }
            | Command::SpotifyHere
            | Command::SpotifyRename { .. }
            | Command::SpotifyRenew
            | Command::SpotifyKeepInGames { .. } => return Err("spotify is not available".into()),
            // Taken by spotify_apply.
            Command::GameStarted => {}
            // Taken by tuya_apply.
            Command::TuyaLinkStart { .. }
            | Command::TuyaLinkCancel
            | Command::TuyaList { .. }
            | Command::TuyaSet { .. }
            | Command::TuyaForget => return Err("tuya is not available".into()),
        }
        Ok(())
    }

    /// Engine events, the sleep timer, resume saves and idle release.
    pub fn tick(&mut self, now: Instant) -> Vec<Event> {
        for ev in self.engine.poll(Duration::ZERO) {
            match ev {
                EngineEvent::Position { pos, dur } => {
                    if online(self.snap.kind) && self.open {
                        // The stream gives data: it is playing again.
                        self.reconnect.on_playing(now);
                        if self.snap.reconnect.take().is_some() {
                            self.changed = true;
                        }
                        if self.waiting.take().is_some() {
                            // The network is back: it plays, and a later
                            // drop starts with the quick tries.
                            self.reconnect = Policy::default();
                            self.snap.playing = true;
                            self.changed = true;
                        }
                    }
                    if pos != self.snap.pos || self.moved_at.is_none() {
                        self.moved_at = Some(now);
                    }
                    if pos != self.snap.pos || dur != self.snap.dur {
                        self.snap.pos = pos;
                        self.snap.dur = dur;
                        self.dirty = true;
                        if self
                            .last_pos_event
                            .is_none_or(|t| now.duration_since(t) >= POS_EVERY)
                        {
                            self.last_pos_event = Some(now);
                            self.pending.push(Event::Position { pos, dur });
                        }
                    }
                }
                EngineEvent::AudioInfo(a) => {
                    self.snap.audio = Some(a);
                    self.changed = true;
                }
                EngineEvent::Tracks {
                    video,
                    tracks,
                    variants,
                } => {
                    if self.snap.video != video || self.snap.tracks != tracks {
                        self.snap.video = video;
                        self.snap.tracks = tracks;
                        self.changed = true;
                    }
                    // An item's own files keep their sizes; a master's
                    // come from mpv, whose selection says what plays.
                    if !variants.is_empty() && !self.item_sized() {
                        let now_idx = variants.iter().position(|v| v.selected);
                        let sizes: Vec<Variant> = variants.iter().map(|v| v.size.clone()).collect();
                        if sizes != self.snap.variants || now_idx.is_some() {
                            self.snap.variants = sizes;
                            if now_idx.is_some() {
                                self.snap.variant_now = now_idx;
                            }
                            self.changed = true;
                        }
                        self.hls = variants;
                    }
                }
                EngineEvent::Preloaded => {
                    // Automática with no cap leaves mpv's own pick (the
                    // tallest, hls-bitrate=max); the backend always goes on.
                    if !self.hls.is_empty() {
                        let pick = self.snap.variant.or_else(|| {
                            self.max_height
                                .and_then(|cap| choose(&self.snap.variants, Some(cap)))
                        });
                        if let Some(i) = pick {
                            self.play_variant(i);
                        }
                    }
                    self.engine.preloaded();
                }
                EngineEvent::EndOfFile { error } => self.end_of_file(error, now),
                EngineEvent::Idle => {}
            }
        }
        self.check_stall(now);
        if self.open && online(self.snap.kind) {
            let title = self.engine.stream_title().as_deref().and_then(clean_title);
            if title != self.snap.stream_title {
                self.snap.stream_title = title;
                self.changed = true;
            }
        }
        self.reconnect.tick(now);
        if self.retry_at.is_some_and(|t| now >= t) {
            self.retry_at = None;
            self.retry(now);
        }
        self.tick_spotify(now);
        self.refresh_tuya();
        if let Some(action) = self.sleep.due(now) {
            self.save_resume(now);
            if let Some(sup) = self.spotify.as_mut().filter(|s| s.playing()) {
                if let Err(e) = sup.send(&Command::Pause) {
                    log::warn!("spotify pause: {e}");
                }
            }
            match action {
                SleepAction::Pause => self.pause(now),
                SleepAction::PowerOff => {
                    self.halt(now);
                    self.power.power_off();
                }
            }
            self.changed = true;
        }
        let left = self.sleep.left(now);
        if left != self.snap.sleep_left {
            self.snap.sleep_left = left;
            self.changed = true;
        }
        if self.open && self.dirty && now.duration_since(self.last_save) >= SAVE_EVERY {
            self.save_resume(now);
        }
        if self.live
            && !self.open
            && self
                .stopped_at
                .is_some_and(|t| now.duration_since(t) >= IDLE_RELEASE)
        {
            self.engine.shutdown();
            self.live = false;
            self.release_at = None;
            self.engine.release_memory();
        }
        if self.release_at.is_some_and(|t| now >= t) {
            self.release_at = None;
            self.engine.release_memory();
        }
        if self.changed {
            self.changed = false;
            self.refresh_spotify(now);
            self.pending.push(Event::State(self.snapshot().clone()));
        }
        std::mem::take(&mut self.pending)
    }

    /// The client went away: a video or stream it owned stops.
    pub fn client_gone(&mut self, client: ClientId) -> Vec<Event> {
        if self.link_owner == Some(client) {
            // Nobody is left to scan the QR: stop polling Tuya.
            self.link_owner = None;
            if let Some(t) = self.tuya.as_ref() {
                let _ = t.link_cancel();
            }
        }
        if let Some((_, level)) = self.pocket.filter(|(c, _)| *c == client) {
            self.pocket = None;
            self.power.backlight(level);
        }
        if self.owner == Some(client) {
            self.owner = None;
            self.save_resume(Instant::now());
            self.halt(Instant::now());
            self.changed = true;
            self.pending.push(Event::State(self.snap.clone()));
            self.changed = false;
        }
        std::mem::take(&mut self.pending)
    }

    /// A local file that plays with its position standing still for
    /// STALL is over (mpv's end that never came).
    fn check_stall(&mut self, now: Instant) {
        let gap = self
            .last_tick
            .is_some_and(|t| now.saturating_duration_since(t) > TICK_GAP);
        self.last_tick = Some(now);
        if !self.open || online(self.snap.kind) {
            self.moved_at = None;
            return;
        }
        let Some(moved) = self.moved_at else {
            return;
        };
        if !self.snap.playing || gap {
            // Paused, or the clock jumped: the wait starts again.
            self.moved_at = Some(now);
            return;
        }
        if now.saturating_duration_since(moved) >= STALL {
            log::warn!(
                "position stood still at {:.2} s: taken as the end",
                self.snap.pos
            );
            self.moved_at = None;
            self.end_of_file(None, now);
        }
    }

    fn end_of_file(&mut self, error: Option<String>, now: Instant) {
        // A live radio or channel that ends dropped, even cleanly and with
        // a length (mpv gives a live stream its cache's): only the user
        // ends it. Another online item without a length, or one that
        // fails, dropped too; one with a length (a film) that reaches its
        // end is over.
        if self.on_air() || online(self.snap.kind) && (error.is_some() || self.snap.dur.is_none()) {
            return self.dropped(error, now);
        }
        let (repeat, shuffle) = (self.snap.repeat, self.snap.shuffle);
        self.changed = true;
        let Some(q) = self.queue.as_mut() else {
            return;
        };
        if let Some(error) = error {
            let message = match q.current() {
                Some((i, item)) => {
                    let m = format!("{}: {error}", item.path);
                    q.mark_missing(i);
                    m
                }
                None => error,
            };
            self.pending.push(Event::Error { message });
        } else if let (Some(item), Some(Kind::Video)) = (&self.snap.item, self.snap.kind) {
            // Watched to the end: its saved position is dropped (>= 95 %).
            let end = self.snap.dur.unwrap_or(0.0);
            self.resume.record(item, Kind::Video, end, self.snap.dur);
        }
        if q.advance(repeat, shuffle, false).is_some() {
            self.open_current(0.0, now);
        } else {
            self.halt(now);
            self.pending.push(Event::Ended);
        }
    }

    /// Opens the queue's current item; items that fail are marked missing,
    /// reported, and skipped.
    fn open_current(&mut self, mut at: f64, now: Instant) {
        let (repeat, shuffle) = (self.snap.repeat, self.snap.shuffle);
        let kind = self.snap.kind.unwrap_or(Kind::Music);
        let cap = self.max_height;
        loop {
            let Some(q) = self.queue.as_mut() else {
                return self.halt(now);
            };
            let Some((i, item)) = q.current() else {
                return self.halt(now);
            };
            self.live = true;
            // A new item starts on Automática.
            let (file, sizes, now_idx) = sized(item, None, cap);
            match self.engine.open(&file, kind, at) {
                Ok(()) => {
                    self.snap.variants = sizes;
                    self.snap.variant = None;
                    self.snap.variant_now = now_idx;
                    self.hls.clear();
                    self.open = true;
                    self.stopped_at = None;
                    self.release_at = Some(now + RELEASE_AFTER);
                    self.snap.playing = true;
                    self.snap.stopped = false;
                    self.snap.index = i;
                    self.snap.item = Some(item.clone());
                    self.snap.pos = at;
                    self.snap.dur = None;
                    self.snap.audio = None;
                    self.snap.video = None;
                    self.snap.tracks.clear();
                    self.snap.stream_title = None;
                    self.snap.reconnect = None;
                    self.retry_at = None;
                    self.waiting = None;
                    self.reconnect = Policy::default();
                    self.moved_at = None;
                    self.changed = true;
                    return;
                }
                Err(message) => {
                    // What the snapshot shows is the item that failed,
                    // never what played before it.
                    self.snap.index = i;
                    self.snap.item = Some(item.clone());
                    self.snap.pos = 0.0;
                    self.snap.dur = None;
                    self.snap.audio = None;
                    self.snap.video = None;
                    self.snap.tracks.clear();
                    self.snap.variants.clear();
                    self.snap.variant = None;
                    self.snap.variant_now = None;
                    self.snap.stream_title = None;
                    self.changed = true;
                    self.pending.push(Event::Error { message });
                    q.mark_missing(i);
                    // by_user: repeat-one must not retry the missing item.
                    if q.advance(repeat, shuffle, true).is_none() {
                        // Nothing left to play: the app leaves the video
                        // (F080) as at the end of the queue.
                        self.halt(now);
                        self.pending.push(Event::Ended);
                        return;
                    }
                    at = 0.0;
                }
            }
        }
    }

    /// A radio or stream dropped (or its try failed): wait and try again,
    /// or give up with an error and the end (F089).
    fn dropped(&mut self, error: Option<String>, now: Instant) {
        self.open = false;
        self.changed = true;
        if let Some(n) = self.waiting {
            // Still no network: the next later try, said nothing.
            self.waiting = Some(n + 1);
            self.retry_at = Some(now + crate::reconnect::later(n + 1));
            return;
        }
        if !self.snap.playing {
            // Paused: not reopened behind the user's back; Play opens it.
            self.halt(now);
            self.snap.stopped = false;
            return;
        }
        match self.reconnect.on_drop(now) {
            Some(at) => {
                self.retry_at = Some(at);
                self.snap.reconnect = Some(Reconnect {
                    attempt: self.reconnect.attempt(),
                    of: self.reconnect.of(),
                });
            }
            None => {
                let error = error.unwrap_or_else(|| "the stream ended".into());
                let message = match &self.snap.item {
                    Some(item) => format!("{}: {error}", item.path),
                    None => error,
                };
                self.pending.push(Event::Error { message });
                if self.on_air() {
                    // Said once; the station stays chosen (shown paused,
                    // no spinner) and is tried again until it plays.
                    self.snap.playing = false;
                    self.snap.reconnect = None;
                    self.waiting = Some(0);
                    self.retry_at = Some(now + crate::reconnect::later(0));
                    return;
                }
                self.halt(now);
                self.pending.push(Event::Ended);
            }
        }
    }

    /// What plays is live: a radio, or a channel its app loaded as live.
    /// It never ends by itself; a drop is tried again until it plays.
    fn on_air(&self) -> bool {
        match self.snap.kind {
            Some(Kind::Radio) => true,
            Some(Kind::Stream) => self.live_items,
            _ => false,
        }
    }

    /// The next try of a dropped radio or stream: the same item again.
    fn retry(&mut self, now: Instant) {
        let kind = self.snap.kind.unwrap_or(Kind::Radio);
        let Some((_, item)) = self.queue.as_ref().and_then(|q| q.current()) else {
            return self.halt(now);
        };
        self.live = true;
        // At the size chosen (an HLS pick comes back by the hook).
        let (file, _, _) = sized(item, self.snap.variant, self.max_height);
        match self.engine.open(&file, kind, 0.0) {
            Ok(()) => {
                self.open = true;
                self.release_at = Some(now + RELEASE_AFTER);
                self.snap.pos = 0.0;
                self.changed = true;
            }
            Err(message) => self.dropped(Some(message), now),
        }
    }

    fn pause(&mut self, now: Instant) {
        if self.waiting.is_some() {
            // Paused while it waits for the network: no more tries.
            self.halt(now);
            self.snap.stopped = false;
        } else if self.open {
            self.engine.set_pause(true);
        } else if self.retry_at.is_some() {
            // Paused while waiting to reconnect: no more tries; Play opens
            // the station again.
            self.halt(now);
            self.snap.stopped = false;
        }
        self.snap.playing = false;
    }

    /// Nothing open any more (stopped, queue over, owner gone).
    fn halt(&mut self, now: Instant) {
        if self.open {
            self.engine.stop();
            self.open = false;
            self.release_at = Some(now + RELEASE_AFTER);
        }
        self.retry_at = None;
        self.waiting = None;
        self.reconnect = Policy::default();
        self.snap.reconnect = None;
        if self.stopped_at.is_none() {
            self.stopped_at = Some(now);
        }
        self.snap.playing = false;
        self.snap.stopped = true;
        self.changed = true;
    }

    fn save_resume(&mut self, now: Instant) {
        self.last_save = now;
        self.dirty = false;
        if let (Some(item), Some(kind)) = (&self.snap.item, self.snap.kind) {
            self.resume.record(item, kind, self.snap.pos, self.snap.dur);
            if let Err(e) = self.resume.save() {
                log::warn!("resume save: {e}");
            }
        }
    }

    fn queue_event(&mut self) {
        if let Some(q) = &self.queue {
            self.pending.push(Event::Queue {
                items: q.items().to_vec(),
                index: self.snap.index,
            });
        }
    }
}
