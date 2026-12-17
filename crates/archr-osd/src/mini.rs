//! Archer Player's mini-player card (S24a, F136): L3+R3 over anything opens
//! it, the pads are grabbed while it is up, and it drives archr-playerd.
//! `Mini` is the panel's state and keys, `Controller` opens and closes it
//! (and owns the grab), `view` and `render` draw it as the mock-up does.
use crate::card::{self, Assets, MIN_TEXT};
use crate::cover::{Cover, Thumbs};
use crate::pads::{Device, PadKey, Pads};
use crate::player_link::Link;
use crate::radio_panel::{self, RadioPanel};
use crate::tuya_panel::{self, TuyaPanel};
use archr_player_proto::{Command, Repeat, Reply, Snapshot};
use resvg::tiny_skia as sk;
use std::time::{Duration, Instant};

/// The card closes (and the pads are let go) after this long with no key.
pub const IDLE: Duration = Duration::from_secs(30);
/// How often the open card asks the daemon for its state.
pub const REFRESH: Duration = Duration::from_secs(1);
/// How often a running cover helper is looked at.
const COVER_POLL: Duration = Duration::from_millis(50);
/// How long a toast stays in the header.
pub const TOAST: Duration = Duration::from_secs(2);
/// Left/Right on Volume (F136: 10 % steps, 10-100 %).
pub const VOLUME_STEP: u8 = 10;
const VOLUME_MIN: u8 = 10;

/// Archer Player's choices: its "Mini-Player nos jogos" switch (Options ›
/// Geral, F006) is the key `mini_player`.
pub const SWITCH_FILE: &str = "/storage/.config/arch-player/preferences.json";
/// The largest file read (Archer Player's own cap, `prefs::PREFS_LIMIT`).
const SWITCH_LIMIT: u64 = 64 * 1024;

/// The flag Archer Player's start script touches while it runs a program
/// "sem Mini-Player" from Arquivos (F133, S16k): the file is in the runtime
/// folder and the script removes it when the program ends (a trap, so also
/// when it crashes).
pub const MINI_OFF_FILE: &str = "archer-player-mini-off";
/// Where the start script keeps its files when `$XDG_RUNTIME_DIR` is not set.
const RUNTIME_FALLBACK: &str = "/var/run/0-runtime-dir";

/// The runtime folder the flag lives in (`$XDG_RUNTIME_DIR`, as the start
/// script reads it).
pub fn runtime_dir() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_absolute())
        .unwrap_or_else(|| RUNTIME_FALLBACK.into())
}

/// The flag file exists: L3+R3 opens nothing and the chord stays the game's.
/// Read at each chord (one `lstat`), so it needs no restart.
pub fn mini_suppressed(runtime: &std::path::Path) -> bool {
    std::fs::symlink_metadata(runtime.join(MINI_OFF_FILE)).is_ok_and(|m| m.is_file())
}

/// Whether L3+R3 may open the card: read at each chord (a stat and a small
/// read), so the switch needs no restart. On unless the file says
/// `"mini_player": false` (owner's decision 4): a missing, garbled or
/// oversized file is on.
pub fn mini_enabled(path: &std::path::Path) -> bool {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return true;
    };
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= SWITCH_LIMIT)
    {
        return true;
    }
    let mut text = Vec::new();
    if file.take(SWITCH_LIMIT + 1).read_to_end(&mut text).is_err() {
        return true;
    }
    serde_json::from_slice::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v.get("mini_player").and_then(serde_json::Value::as_bool))
        .unwrap_or(true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Player,
    Radio,
    Tuya,
}

/// The Player panel's rows (F136).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiniRow {
    PlayPause,
    Next,
    Prev,
    Volume,
    Shuffle,
    Repeat,
    RadioMenu,
    TuyaMenu,
    Hide,
}

/// The rows in the mock-up's order (s24a).
const ORDER: [MiniRow; 9] = [
    MiniRow::PlayPause,
    MiniRow::Volume,
    MiniRow::Next,
    MiniRow::Prev,
    MiniRow::Shuffle,
    MiniRow::Repeat,
    MiniRow::RadioMenu,
    MiniRow::TuyaMenu,
    MiniRow::Hide,
];

/// What plan 3's Radio and Tuya panels register: the rows they add to the
/// Player panel (`RadioMenu`, `TuyaMenu`). Until one does, those rows and
/// their tabs are not shown.
pub trait PanelProvider {
    fn rows(&self) -> &[MiniRow];
}

#[derive(Clone, Debug, PartialEq)]
pub enum MiniAction {
    Send(Command),
    Close,
    Panel(Panel),
    None,
}

pub struct Mini {
    pub panel: Panel,
    /// Index into `rows()`.
    pub row: usize,
    pub snapshot: Option<Snapshot>,
    pub toast: Option<(String, Instant)>,
    /// The cover of what plays, once the helper wrote it.
    pub cover: Option<Cover>,
    /// The Radio panel (s24b), when Archer Player wrote its stations.
    pub radio: Option<RadioPanel>,
    /// The Casa panel (s24c), from the daemon's `Snapshot.tuya`.
    pub tuya: TuyaPanel,
    providers: Vec<Box<dyn PanelProvider>>,
}

impl Mini {
    pub fn new(snapshot: Option<Snapshot>) -> Self {
        let mut tuya = TuyaPanel::default();
        tuya.sync(snapshot.as_ref(), Instant::now());
        Self {
            panel: Panel::Player,
            row: 0,
            snapshot,
            toast: None,
            cover: None,
            radio: None,
            tuya,
            providers: Vec::new(),
        }
    }

    /// The daemon's state now: the Casa row and tab follow it, and the
    /// panel closes on its own when there is nothing left to show.
    pub fn set_snapshot(&mut self, s: Snapshot, now: Instant) {
        self.snapshot = Some(s);
        // A radio has fewer rows than music: the focus stays on one.
        self.row = self.row.min(self.rows().len().saturating_sub(1));
        self.tuya.sync(self.snapshot.as_ref(), now);
        if self.panel == Panel::Tuya
            && TuyaPanel::info(self.snapshot.as_ref()).is_some()
            && !TuyaPanel::keeps(self.snapshot.as_ref())
        {
            self.panel = Panel::Player;
        }
    }

    #[cfg(test)]
    pub fn tuya_items(&self) -> Vec<crate::tuya_panel::TuyaItem> {
        self.tuya
            .items(self.snapshot.as_ref(), &|_, en| en.to_owned())
    }

    // The hook plan 3's Radio and Tuya panels use.
    #[allow(dead_code)]
    pub fn register(&mut self, provider: Box<dyn PanelProvider>) {
        self.providers.push(provider);
    }

    fn provided(&self, row: MiniRow) -> bool {
        (row == MiniRow::RadioMenu && self.radio.is_some())
            || (row == MiniRow::TuyaMenu
                && (self.tuya.rows().contains(&row) || self.panel == Panel::Tuya))
            || self.providers.iter().any(|p| p.rows().contains(&row))
    }

    /// The radio that plays now, if any (its row is lit in s24b).
    pub fn radio_url(&self) -> Option<&str> {
        let s = self.snapshot.as_ref()?;
        (s.kind == Some(archr_player_proto::Kind::Radio))
            .then_some(())
            .and(s.item.as_ref())
            .map(|i| i.path.as_str())
    }

    fn open_radio(&mut self) -> MiniAction {
        let url = self.radio_url().map(str::to_owned);
        let Some(radio) = &mut self.radio else {
            return MiniAction::None;
        };
        if let Some(url) = url {
            radio.focus_url(&url);
        }
        self.panel = Panel::Radio;
        MiniAction::Panel(Panel::Radio)
    }

    /// A radio or another live stream plays: no queue to repeat or
    /// shuffle, a logo in place of a cover.
    pub fn live(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|s| {
            matches!(
                s.kind,
                Some(archr_player_proto::Kind::Radio | archr_player_proto::Kind::Stream)
            )
        })
    }

    /// The Player panel's rows shown now (live: no Aleatório, Repetir).
    pub fn rows(&self) -> Vec<MiniRow> {
        let live = self.live();
        ORDER
            .into_iter()
            .filter(|&r| !matches!(r, MiniRow::RadioMenu | MiniRow::TuyaMenu) || self.provided(r))
            .filter(|&r| !(live && matches!(r, MiniRow::Shuffle | MiniRow::Repeat)))
            .collect()
    }

    /// What plays live, as s24b's tile: the station's letters and colour
    /// from Archer Player's panel file, else letters made from its name
    /// on the grey tile.
    fn logo(&self) -> Option<(String, [u8; 3])> {
        if !self.live() {
            return None;
        }
        let item = self.snapshot.as_ref()?.item.as_ref()?;
        if let Some(st) = self.radio.as_ref().and_then(|r| r.station(&item.path)) {
            if !st.mono.is_empty() {
                return Some((st.mono.clone(), st.tint));
            }
        }
        let name = item.title.as_deref().unwrap_or(&item.path);
        Some((radio_panel::monogram(name), radio_panel::NO_TINT))
    }

    /// The tabs: Player, then the panels a provider registered.
    pub fn panels(&self) -> Vec<Panel> {
        let mut out = vec![Panel::Player];
        if self.provided(MiniRow::RadioMenu) {
            out.push(Panel::Radio);
        }
        if self.provided(MiniRow::TuyaMenu) {
            out.push(Panel::Tuya);
        }
        out
    }

    pub fn input(&mut self, k: PadKey) -> MiniAction {
        if let (Panel::Radio, Some(radio)) = (self.panel, &mut self.radio) {
            let action = radio.input(k);
            if action == MiniAction::Panel(Panel::Player) {
                self.panel = Panel::Player;
            }
            return action;
        }
        if self.panel == Panel::Tuya {
            let action = self.tuya.input(k, self.snapshot.as_ref(), Instant::now());
            if action == MiniAction::Panel(Panel::Player) {
                self.panel = Panel::Player;
            }
            return action;
        }
        if self.panel != Panel::Player {
            // Plan 3 draws and drives these panels; B comes back.
            return match k {
                PadKey::L3R3 => MiniAction::Close,
                PadKey::B => {
                    self.panel = Panel::Player;
                    MiniAction::Panel(Panel::Player)
                }
                _ => MiniAction::None,
            };
        }
        let rows = self.rows();
        self.row = self.row.min(rows.len() - 1);
        let row = rows[self.row];
        match k {
            PadKey::L3R3 | PadKey::B => MiniAction::Close,
            PadKey::Up => {
                self.row = self.row.saturating_sub(1);
                MiniAction::None
            }
            PadKey::Down => {
                self.row = (self.row + 1).min(rows.len() - 1);
                MiniAction::None
            }
            PadKey::L2 => MiniAction::Send(Command::Prev),
            PadKey::R2 => MiniAction::Send(Command::Next),
            PadKey::Left | PadKey::Right => {
                let up = k == PadKey::Right;
                match row {
                    MiniRow::Volume => self.volume(up),
                    MiniRow::Shuffle => self.shuffle(),
                    MiniRow::Repeat => self.repeat(up),
                    // KPlayer: Left/Right change the track on the other rows.
                    _ => MiniAction::Send(if up { Command::Next } else { Command::Prev }),
                }
            }
            PadKey::Y => MiniAction::None,
            PadKey::A | PadKey::Start => match row {
                MiniRow::PlayPause => {
                    if let Some(s) = &mut self.snapshot {
                        s.playing = !s.playing;
                    }
                    MiniAction::Send(Command::Toggle)
                }
                MiniRow::Next => MiniAction::Send(Command::Next),
                MiniRow::Prev => MiniAction::Send(Command::Prev),
                MiniRow::Volume => MiniAction::None,
                MiniRow::Shuffle => self.shuffle(),
                MiniRow::Repeat => self.repeat(true),
                MiniRow::RadioMenu if self.radio.is_some() => self.open_radio(),
                MiniRow::RadioMenu => {
                    self.panel = Panel::Radio;
                    MiniAction::Panel(Panel::Radio)
                }
                MiniRow::TuyaMenu => {
                    self.panel = Panel::Tuya;
                    self.tuya.row = 0;
                    MiniAction::Panel(Panel::Tuya)
                }
                MiniRow::Hide => MiniAction::Close,
            },
        }
    }

    fn snapshot(&mut self) -> &mut Snapshot {
        self.snapshot.get_or_insert_with(Snapshot::default)
    }

    /// The player's own volume, never the system's.
    fn volume(&mut self, up: bool) -> MiniAction {
        let s = self.snapshot();
        let v = s.volume.min(100);
        let next = if up {
            (v / VOLUME_STEP + 1) * VOLUME_STEP
        } else {
            (v.div_ceil(VOLUME_STEP)).saturating_sub(1) * VOLUME_STEP
        }
        .clamp(VOLUME_MIN, 100);
        if next == s.volume {
            return MiniAction::None;
        }
        s.volume = next;
        MiniAction::Send(Command::SetVolume { percent: next })
    }

    fn shuffle(&mut self) -> MiniAction {
        let s = self.snapshot();
        s.shuffle = !s.shuffle;
        MiniAction::Send(Command::SetShuffle { on: s.shuffle })
    }

    /// Whether Spotify plays (s35's look; its rows still go to the daemon,
    /// which routes them to Soloist).
    pub fn spotify(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|s| s.kind == Some(archr_player_proto::Kind::Spotify))
    }

    /// Off, track, queue (KPlayer's order), both ways; Spotify's is Off,
    /// playlist, track (s35).
    fn repeat(&mut self, up: bool) -> MiniAction {
        let cycle = if self.spotify() {
            [Repeat::Off, Repeat::All, Repeat::One]
        } else {
            [Repeat::Off, Repeat::One, Repeat::All]
        };
        let s = self.snapshot();
        let at = cycle.iter().position(|&r| r == s.repeat).unwrap_or(0);
        s.repeat = cycle[if up { (at + 1) % 3 } else { (at + 2) % 3 }];
        MiniAction::Send(Command::SetRepeat { mode: s.repeat })
    }
}

/// The header's clock, battery and Wi-Fi.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub clock: String,
    pub battery: Option<u8>,
    pub wifi: bool,
}

impl Status {
    pub fn read() -> Self {
        Self {
            clock: clock(),
            battery: battery(),
            wifi: wifi(),
        }
    }
}

fn clock() -> String {
    // SAFETY: time and localtime_r only write the given structs.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return String::new();
        }
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

fn battery() -> Option<u8> {
    let read = |path: std::path::PathBuf| std::fs::read_to_string(path).ok();
    std::fs::read_dir("/sys/class/power_supply")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| read(p.join("type")).is_some_and(|t| t.trim() == "Battery"))
        .and_then(|p| read(p.join("capacity")))
        .and_then(|c| c.trim().parse::<u8>().ok())
        .map(|c| c.min(100))
}

fn wifi() -> bool {
    std::fs::read_dir("/sys/class/net").is_ok_and(|dir| {
        dir.flatten().any(|e| {
            let p = e.path();
            p.join("wireless").is_dir()
                && std::fs::read_to_string(p.join("operstate")).is_ok_and(|s| s.trim() == "up")
        })
    })
}

/// Opens and closes the card and holds the grab: every way out releases
/// it (B, Hide, L3+R3, `IDLE` with no key, the daemon not answering, a pad
/// lost, the controller dropped with the pads).
pub struct Controller<D: Device, L: Link> {
    pub pads: Pads<D>,
    connect: Box<dyn FnMut() -> Result<L, String>>,
    link: Option<L>,
    pub mini: Option<Mini>,
    pub status: Status,
    read_status: fn() -> Status,
    last_input: Instant,
    refreshed: Instant,
    dirty: bool,
    thumbs: Thumbs,
    cover_side: u32,
    /// Archer Player's switch, read at each L3+R3 ([`mini_enabled`]).
    switch: std::path::PathBuf,
    /// Archer Player's stations for the Radio panel, read at each L3+R3.
    radio_file: std::path::PathBuf,
    /// Where the "sem Mini-Player" flag is looked for ([`mini_suppressed`]).
    runtime: std::path::PathBuf,
    /// Whether the RetroArch running opens its menu on L3+R3 too, read at
    /// each chord ([`crate::retroarch::probe`]).
    ra_probe: Box<dyn FnMut() -> Option<crate::retroarch::MenuCombo>>,
    /// Toggles RetroArch's menu through its command port.
    ra_toggle: Box<dyn FnMut(u16)>,
    /// The toggle due after the chord that opened the card: when, where.
    ra_due: Option<(Instant, u16)>,
}

impl<D: Device, L: Link> Controller<D, L> {
    pub fn new(pads: Pads<D>, connect: Box<dyn FnMut() -> Result<L, String>>) -> Self {
        let now = Instant::now();
        Self {
            pads,
            connect,
            link: None,
            mini: None,
            status: Status::default(),
            read_status: Status::read,
            last_input: now,
            refreshed: now,
            dirty: false,
            thumbs: Thumbs::system(),
            cover_side: cover_side((640, 480)),
            switch: SWITCH_FILE.into(),
            radio_file: radio_panel::PANEL_FILE.into(),
            runtime: runtime_dir(),
            ra_probe: Box::new(crate::retroarch::probe),
            ra_toggle: Box::new(crate::retroarch::toggle_menu),
            ra_due: None,
        }
    }

    /// How RetroArch's own L3+R3 is found and its menu toggled.
    #[cfg(test)]
    pub fn set_retroarch(
        &mut self,
        probe: Box<dyn FnMut() -> Option<crate::retroarch::MenuCombo>>,
        toggle: Box<dyn FnMut(u16)>,
    ) {
        self.ra_probe = probe;
        self.ra_toggle = toggle;
    }

    /// The cover's size on the card (the output's, `cover_side`).
    pub fn set_cover_side(&mut self, side: u32) {
        self.cover_side = side;
    }

    /// Where the "Mini-Player nos jogos" switch is read from.
    #[cfg(test)]
    pub fn set_switch(&mut self, path: std::path::PathBuf) {
        self.switch = path;
    }

    /// Where the "sem Mini-Player" flag is looked for.
    #[cfg(test)]
    pub fn set_runtime(&mut self, path: std::path::PathBuf) {
        self.runtime = path;
    }

    /// Where the Radio panel's stations are read from.
    #[cfg(test)]
    pub fn set_radio_file(&mut self, path: std::path::PathBuf) {
        self.radio_file = path;
    }

    #[cfg(test)]
    fn with_thumbs(mut self, thumbs: Thumbs) -> Self {
        self.thumbs = thumbs;
        self
    }

    #[cfg(test)]
    fn with_status(mut self, read: fn() -> Status) -> Self {
        self.read_status = read;
        self
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.mini.is_some()
    }

    /// The card changed since the last call (opened, closed or redrawn).
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// The pads' fds were readable.
    pub fn pads_ready(&mut self, now: Instant) {
        let keys = self.pads.read();
        if self.pads.take_lost() {
            self.close("a pad went away or refused the grab");
        }
        self.handle(&keys, now);
    }

    pub fn handle(&mut self, keys: &[PadKey], now: Instant) {
        for &k in keys {
            let Some(mini) = &mut self.mini else {
                if k == PadKey::L3R3 {
                    self.open(now);
                }
                continue;
            };
            self.last_input = now;
            self.dirty = true;
            match mini.input(k) {
                MiniAction::Close => {
                    self.close("closed by the user");
                    return;
                }
                MiniAction::Send(cmd) => self.send(cmd, now),
                // Entering Casa: the daemon's list when it is under 30 s old,
                // else asked of Tuya (it never blocks this loop).
                MiniAction::Panel(Panel::Tuya) => {
                    self.send(Command::TuyaList { refresh: false }, now)
                }
                MiniAction::Panel(_) | MiniAction::None => {}
            }
        }
    }

    fn open(&mut self, now: Instant) {
        // Off in Archer Player's Options, or a program run "sem Mini-Player"
        // from Arquivos: the chord stays the game's.
        if mini_suppressed(&self.runtime) || !mini_enabled(&self.switch) {
            return;
        }
        let mut link = match (self.connect)() {
            Ok(link) => link,
            Err(e) => {
                eprintln!("archr-osd: mini-player: daemon unreachable: {e}");
                return;
            }
        };
        let snapshot = match link.state() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("archr-osd: mini-player: daemon unreachable: {e}");
                return;
            }
        };
        // Archer Player never asked for the devices since the daemon
        // started: ask once, so Casa's tab can show when there is a
        // session. The daemon answers at once and talks to Tuya in its own
        // thread; an older daemon that refuses it is no reason to close.
        if snapshot.tuya.is_none() {
            if let Err(e) = link.call(Command::TuyaList { refresh: false }) {
                eprintln!("archr-osd: mini-player: daemon unreachable: {e}");
                return;
            }
        }
        let mut mini = Mini::new(Some(snapshot));
        mini.radio = RadioPanel::load(&self.radio_file);
        self.mini = Some(mini);
        self.link = Some(link);
        self.ask_cover();
        self.status = (self.read_status)();
        (self.last_input, self.refreshed, self.dirty) = (now, now, true);
        // RetroArch saw the chord too and opened its own menu: toggled
        // back after it, when RetroArch takes commands.
        self.ra_due = match (self.ra_probe)() {
            Some(crate::retroarch::MenuCombo { port: Some(port) }) => {
                Some((now + crate::retroarch::AFTER, port))
            }
            Some(_) => {
                eprintln!(
                    "archr-osd: mini-player: RetroArch opens its menu on L3+R3 too \
                     (input_menu_toggle_gamepad_combo = \"2\", network commands off)"
                );
                None
            }
            None => None,
        };
        eprintln!("archr-osd: mini-player open, pads grab");
        if let Err(e) = self.pads.grab(true) {
            self.close(&format!("grab failed: {e}"));
        }
    }

    /// Takes the card away and releases the pads; safe to call at any time.
    pub fn close(&mut self, why: &str) {
        self.toggle_retroarch(None);
        self.thumbs.stop();
        let was_open = self.mini.take().is_some();
        self.link = None;
        let had_grab = self.pads.grabbed();
        let released = self.pads.grab(false);
        if was_open || had_grab {
            self.dirty = true;
            match released {
                Ok(()) => eprintln!("archr-osd: mini-player closed ({why}), pads ungrab"),
                Err(e) => eprintln!("archr-osd: mini-player closed ({why}), pads ungrab: {e}"),
            }
        }
    }

    /// Asks for the cover of what plays (once per track) and shows the
    /// one kept when it is that track's.
    fn ask_cover(&mut self) {
        let Some(mini) = &mut self.mini else {
            return;
        };
        let Some(path) = mini
            .snapshot
            .as_ref()
            .and_then(|s| s.item.as_ref())
            .map(|i| i.path.clone())
        else {
            mini.cover = None;
            return;
        };
        // Spotify's track: its cover from Spotify's server, kept by track.
        let spotify_cover = mini
            .snapshot
            .as_ref()
            .filter(|_| mini.spotify())
            .and_then(|s| s.spotify.as_ref()?.cover.clone());
        match spotify_cover {
            Some(url) => self.thumbs.want_url(&path, &url, self.cover_side),
            None => self.thumbs.want(&path, self.cover_side),
        }
        mini.cover = self.thumbs.cover_for(&path);
    }

    fn send(&mut self, cmd: Command, now: Instant) {
        let Some(link) = &mut self.link else {
            return;
        };
        match link.call(cmd) {
            Ok(Reply::Err { error, .. }) => {
                if !matches!(error.as_str(), "end of queue" | "start of queue") {
                    eprintln!("archr-osd: mini-player: daemon refused: {error}");
                }
                if let Some(mini) = &mut self.mini {
                    mini.toast = Some((error, now));
                }
            }
            Ok(_) => self.refresh(now),
            Err(e) => self.close(&format!("daemon unreachable: {e}")),
        }
    }

    fn refresh(&mut self, now: Instant) {
        let Some(link) = &mut self.link else {
            return;
        };
        match link.state() {
            Ok(s) => {
                if let Some(mini) = &mut self.mini {
                    mini.set_snapshot(s, now);
                }
                self.ask_cover();
                self.status = (self.read_status)();
                self.refreshed = now;
                self.dirty = true;
            }
            Err(e) => self.close(&format!("daemon unreachable: {e}")),
        }
    }

    /// Time-driven closing and refreshing; how long the loop may sleep.
    /// The RetroArch menu toggle due after the chord: sent once it is due
    /// (`now`) and the chord's keys are up, or at once (None: the card
    /// closes).
    fn toggle_retroarch(&mut self, now: Option<Instant>) {
        if let Some((at, port)) = self.ra_due {
            // Timed: only once the chord's keys are up (the pads grabbed),
            // or RetroArch would take it for the same press.
            let due = match now {
                Some(now) => now >= at && self.pads.grabbed(),
                None => true,
            };
            if due {
                self.ra_due = None;
                (self.ra_toggle)(port);
            }
        }
    }

    pub fn tick(&mut self, now: Instant) -> Option<Duration> {
        self.mini.as_ref()?;
        self.toggle_retroarch(Some(now));
        if now.saturating_duration_since(self.last_input) >= IDLE {
            self.close("no key for 30 s");
            return None;
        }
        if now.saturating_duration_since(self.refreshed) >= REFRESH {
            self.refresh(now);
        }
        if self.thumbs.poll(now) {
            self.ask_cover();
            self.dirty = true;
        }
        let mini = self.mini.as_mut()?;
        let mut next = (IDLE - now.saturating_duration_since(self.last_input))
            .min(REFRESH.saturating_sub(now.saturating_duration_since(self.refreshed)));
        if self.thumbs.pending() {
            next = next.min(COVER_POLL);
        }
        if let Some((at, _)) = self.ra_due {
            next = next.min(at.saturating_duration_since(now));
        }
        if let Some((_, at)) = mini.toast {
            let age = now.saturating_duration_since(at);
            if age >= TOAST {
                mini.toast = None;
                self.dirty = true;
            } else {
                next = next.min(TOAST - age);
            }
        }
        Some(next.max(Duration::from_millis(1)))
    }
}

// ---------------------------------------------------------------- drawing

/// Lucide (ISC), the icons the mock-up draws (as themes/default/icons).
pub(crate) mod icons {
    macro_rules! lucide {
        ($name:ident, $body:literal) => {
            pub const $name: &str = concat!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">",
                $body,
                "</svg>"
            );
        };
    }
    lucide!(MUSIC, "<path d=\"M9 18V5l12-2v13\"/><circle cx=\"6\" cy=\"18\" r=\"3\"/><circle cx=\"18\" cy=\"16\" r=\"3\"/>");
    lucide!(RADIO, "<path d=\"M16.247 7.761a6 6 0 0 1 0 8.478\"/><path d=\"M19.075 4.933a10 10 0 0 1 0 14.134\"/><path d=\"M4.925 19.067a10 10 0 0 1 0-14.134\"/><path d=\"M7.753 16.239a6 6 0 0 1 0-8.478\"/><circle cx=\"12\" cy=\"12\" r=\"2\"/>");
    lucide!(HOUSE, "<path d=\"M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8\"/><path d=\"M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z\"/>");
    lucide!(PAUSE, "<rect x=\"14\" y=\"3\" width=\"5\" height=\"18\" rx=\"1\"/><rect x=\"5\" y=\"3\" width=\"5\" height=\"18\" rx=\"1\"/>");
    lucide!(PLAY, "<path d=\"M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z\"/>");
    lucide!(SKIP_FORWARD, "<path d=\"M21 4v16\"/><path d=\"M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z\"/>");
    lucide!(SKIP_BACK, "<path d=\"M17.971 4.285A2 2 0 0 1 21 6v12a2 2 0 0 1-3.029 1.715l-9.997-5.998a2 2 0 0 1-.003-3.432z\"/><path d=\"M3 20V4\"/>");
    lucide!(SHUFFLE, "<path d=\"m18 14 4 4-4 4\"/><path d=\"m18 2 4 4-4 4\"/><path d=\"M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22\"/><path d=\"M2 6h1.972a4 4 0 0 1 3.6 2.2\"/><path d=\"M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45\"/>");
    lucide!(REPEAT, "<path d=\"m17 2 4 4-4 4\"/><path d=\"M3 11v-1a4 4 0 0 1 4-4h14\"/><path d=\"m7 22-4-4 4-4\"/><path d=\"M21 13v1a4 4 0 0 1-4 4H3\"/>");
    lucide!(EYE, "<path d=\"M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0\"/><circle cx=\"12\" cy=\"12\" r=\"3\"/>");
    lucide!(REFRESH_CW, "<path d=\"M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8\"/><path d=\"M21 3v5h-5\"/><path d=\"M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16\"/><path d=\"M8 16H3v5\"/>");
    lucide!(LIGHTBULB, "<path d=\"M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5\"/><path d=\"M9 18h6\"/><path d=\"M10 22h4\"/>");
    lucide!(PLUG, "<path d=\"M12 22v-5\"/><path d=\"M15 8V2\"/><path d=\"M17 8a1 1 0 0 1 1 1v4a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1z\"/><path d=\"M9 8V2\"/>");
    lucide!(AIR_VENT, "<path d=\"M18 17.5a2.5 2.5 0 1 1-4 2.03V12\"/><path d=\"M6 12H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2\"/><path d=\"M6 8h12\"/><path d=\"M6.6 15.572A2 2 0 1 0 10 17v-5\"/>");
    lucide!(DOOR_OPEN, "<path d=\"M11 20H2\"/><path d=\"M11 4.562v16.157a1 1 0 0 0 1.242.97L19 20V5.562a2 2 0 0 0-1.515-1.94l-4-1A2 2 0 0 0 11 4.561z\"/><path d=\"M11 4H8a2 2 0 0 0-2 2v14\"/><path d=\"M14 12h.01\"/><path d=\"M22 20h-3\"/>");
    lucide!(
        THERMOMETER,
        "<path d=\"M14 4v10.54a4 4 0 1 1-4 0V4a2 2 0 0 1 4 0Z\"/>"
    );
    pub const VOLUME: &str = include_str!("../../../themes/default/icons/volume-2.svg");
    pub const WIFI: &str = include_str!("../../../themes/default/icons/wifi.svg");
    pub const WIFI_OFF: &str = include_str!("../../../themes/default/icons/wifi-off.svg");
    pub const LEFT: &str = include_str!("../../../themes/default/icons/chevron-left.svg");
    pub const RIGHT: &str = include_str!("../../../themes/default/icons/chevron-right.svg");
    pub const LEFT_RIGHT: &str = include_str!("../../../themes/default/icons/arrow-left-right.svg");
    /// Spotify's official full logo (icon and wordmark, unchanged; the
    /// app's `assets/spotify`), in a square box with the logo across its
    /// middle.
    pub const SPOTIFY_FULL: &str = include_str!("../../archr-player/assets/spotify/full-logo.svg");
    /// The full logo's width over its height.
    pub const SPOTIFY_FULL_RATIO: f32 = 823.46 / 225.25;
}

/// Spotify Green (#1ED760): the logo on the dark card, as Archer Player
/// draws it (variant a, approved 11/12).
const SPOTIFY_GREEN: [u8; 3] = [0x1E, 0xD7, 0x60];

#[derive(Clone, Debug, PartialEq)]
pub enum Trail {
    None,
    Stepper(String),
    Toggle(bool),
    Value(String),
    Chevron,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowView {
    pub icon: &'static str,
    pub label: String,
    pub trail: Trail,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Glyph {
    /// A face button; the first hint's is lit.
    Button(char, bool),
    Icon(&'static str),
    Keys(&'static str, &'static str),
}

/// Everything the card shows, in words: drawn again only when it changes.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub tabs: Vec<(&'static str, String)>,
    pub active: usize,
    pub status: Status,
    pub toast: Option<String>,
    pub title: String,
    pub artist: String,
    /// Elapsed, "-remaining" (empty when live) and how far, 0 to 1.
    pub times: Option<(String, String, f32)>,
    pub rows: Vec<RowView>,
    pub focus: usize,
    pub hints: Vec<(Glyph, String)>,
    /// The cover, when there is one; else the music icon.
    pub cover: Option<Cover>,
    /// A live stream's logo (s24b's tile: its letters and colour), drawn
    /// in the cover box when there is no cover.
    pub logo: Option<(String, [u8; 3])>,
    pub station_icon: Option<std::rc::Rc<sk::Pixmap>>,
    /// The Radio panel's body (s24b) in place of the Player's.
    pub radio: Option<RadioView>,
    /// The Casa panel's body (s24c) in place of the Player's.
    pub tuya: Option<TuyaView>,
    /// Spotify plays (s35): its mark above the title, the square cover box.
    pub spotify: bool,
}

/// One station row of s24b: its lettered tile, two lines, lit when it
/// is the radio playing.
#[derive(Clone, Debug, PartialEq)]
pub struct RadioRow {
    pub name: String,
    pub sub: String,
    pub mono: String,
    pub icon: Option<std::rc::Rc<sk::Pixmap>>,
    pub tint: [u8; 3],
    pub playing: bool,
}

/// s24b's body: the four chips, the stations of the one lit.
#[derive(Clone, Debug, PartialEq)]
pub struct RadioView {
    pub chips: Vec<String>,
    pub filter: usize,
    pub rows: Vec<RadioRow>,
    pub focus: usize,
    /// Said when the chip has no station.
    pub empty: Option<String>,
}

/// s24c's body: the devices, Atualizar and Ocultar painel.
#[derive(Clone, Debug, PartialEq)]
pub struct TuyaView {
    pub items: Vec<tuya_panel::TuyaItem>,
    pub focus: usize,
    /// Where to send the diagnosis of a failure; drawn beside the hints
    /// when there is room for it.
    pub guide: Option<String>,
}

fn time(secs: f64) -> String {
    let t = secs.max(0.0) as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// What the card says for a refusal from archr-playerd (its replies are
/// English, for the log): the known ones in the card's language, any
/// other as a plain "could not".
fn refusal(error: &str, tr: &dyn Fn(&str, &str) -> String) -> String {
    match error {
        "end of queue" => tr("player.mini.end_of_queue", "End of queue"),
        "start of queue" => tr("player.mini.start_of_queue", "Start of queue"),
        "nothing loaded" => tr("player.mini.idle", "Nothing playing"),
        _ => tr("player.mini.failed", "Could not do that"),
    }
}

pub fn view(mini: &Mini, status: &Status, assets: &Assets) -> View {
    let tr = |key: &str, en: &str| assets.tr(key, en, &[]);
    let tabs = mini
        .panels()
        .into_iter()
        .map(|p| match p {
            Panel::Player => (icons::MUSIC, tr("player.mini.player", "Player")),
            Panel::Radio => (icons::RADIO, tr("player.mini.radio", "Radio")),
            Panel::Tuya => (icons::HOUSE, tr("player.mini.home", "Home")),
        })
        .collect();
    let active = mini
        .panels()
        .iter()
        .position(|&p| p == mini.panel)
        .unwrap_or(0);
    let snapshot = mini.snapshot.clone().unwrap_or_default();
    let spotify = mini.spotify();
    let (title, artist) = match &snapshot.item {
        Some(item) => (
            item.title.clone().unwrap_or_else(|| {
                std::path::Path::new(&item.path)
                    .file_stem()
                    .map_or_else(|| item.path.clone(), |s| s.to_string_lossy().into_owned())
            }),
            item.artist.clone().unwrap_or_default(),
        ),
        None => (tr("player.mini.idle", "Nothing playing"), String::new()),
    };
    let times = snapshot
        .item
        .as_ref()
        .filter(|_| !mini.live())
        .map(|_| match snapshot.dur {
            Some(dur) if dur > 0.0 => (
                time(snapshot.pos),
                format!("-{}", time(dur - snapshot.pos)),
                (snapshot.pos / dur).clamp(0.0, 1.0) as f32,
            ),
            _ => (time(snapshot.pos), String::new(), 0.0),
        });
    let rows = mini
        .rows()
        .into_iter()
        .map(|row| match row {
            MiniRow::PlayPause if snapshot.playing => RowView {
                icon: icons::PAUSE,
                label: tr("player.mini.pause", "Pause"),
                trail: Trail::None,
            },
            MiniRow::PlayPause => RowView {
                icon: icons::PLAY,
                label: tr("player.mini.play", "Play"),
                trail: Trail::None,
            },
            MiniRow::Volume => RowView {
                icon: icons::VOLUME,
                label: tr("player.mini.volume", "Volume"),
                trail: Trail::Stepper(format!("{}%", snapshot.volume)),
            },
            MiniRow::Next => RowView {
                icon: icons::SKIP_FORWARD,
                label: tr("player.mini.next", "Next"),
                trail: Trail::None,
            },
            MiniRow::Prev => RowView {
                icon: icons::SKIP_BACK,
                label: tr("player.mini.prev", "Previous"),
                trail: Trail::None,
            },
            MiniRow::Shuffle => RowView {
                icon: icons::SHUFFLE,
                label: tr("player.mini.shuffle", "Shuffle"),
                trail: Trail::Toggle(snapshot.shuffle),
            },
            MiniRow::Repeat => RowView {
                icon: icons::REPEAT,
                label: tr("player.mini.repeat", "Repeat"),
                trail: Trail::Value(match snapshot.repeat {
                    Repeat::Off => tr("player.mini.repeat_off", "Off"),
                    Repeat::One => tr("player.mini.repeat_one", "Track"),
                    Repeat::All if spotify => tr("player.spotify.repeat_playlist", "Playlist"),
                    Repeat::All => tr("player.mini.repeat_all", "Queue"),
                }),
            },
            MiniRow::RadioMenu => RowView {
                icon: icons::RADIO,
                label: tr("player.mini.radio_menu", "Radio"),
                trail: Trail::Chevron,
            },
            MiniRow::TuyaMenu => RowView {
                icon: icons::HOUSE,
                label: tr("player.mini.home_menu", "Smart Home"),
                trail: Trail::Chevron,
            },
            MiniRow::Hide => RowView {
                icon: icons::EYE,
                label: tr("player.mini.hide", "Hide"),
                trail: Trail::None,
            },
        })
        .collect();
    let radio = radio_view(mini, &tr);
    let tuya = tuya_view(mini, &tr);
    View {
        tabs,
        active,
        status: status.clone(),
        toast: mini
            .toast
            .as_ref()
            .map(|t| refusal(&t.0, &tr))
            .or_else(|| tuya.as_ref().and_then(|t| t.2.clone())),
        title,
        artist,
        times,
        rows,
        focus: mini.row,
        cover: mini.cover.clone().filter(|c| {
            snapshot
                .item
                .as_ref()
                .is_some_and(|item| item.path == c.path)
        }),
        logo: mini.logo(),
        station_icon: mini
            .radio_url()
            .and_then(|url| mini.radio.as_ref()?.station(url)?.icon.clone()),
        radio: radio.as_ref().map(|(r, _)| r.clone()),
        tuya: tuya.as_ref().map(|t| t.0.clone()),
        spotify,
        hints: if let Some((_, hints)) = radio {
            hints
        } else if let Some((_, hints, _)) = tuya {
            hints
        } else {
            vec![
                (Glyph::Button('A', true), tr("player.mini.hint_ok", "OK")),
                (
                    Glyph::Icon(icons::LEFT_RIGHT),
                    tr("player.mini.volume", "Volume"),
                ),
                (
                    Glyph::Keys("L2", "R2"),
                    tr("player.mini.hint_track", "Track"),
                ),
                (Glyph::Button('B', false), tr("player.mini.hide", "Hide")),
            ]
        },
    }
}

/// s24b's body and footer (`controls.js`, `miniRadio`), when the Radio
/// panel is up.
fn radio_view(
    mini: &Mini,
    tr: &dyn Fn(&str, &str) -> String,
) -> Option<(RadioView, Vec<(Glyph, String)>)> {
    let radio = mini.radio.as_ref().filter(|_| mini.panel == Panel::Radio)?;
    let playing = mini.radio_url();
    let rows: Vec<RadioRow> = radio
        .shown()
        .into_iter()
        .map(|s| RadioRow {
            name: s.name.clone(),
            sub: s.sub.clone(),
            mono: s.mono.clone(),
            icon: s.icon.clone(),
            tint: s.tint,
            playing: playing == Some(s.url.as_str()),
        })
        .collect();
    let filter = radio_panel::RadioFilter::ORDER
        .iter()
        .position(|&f| f == radio.filter)
        .unwrap_or(0);
    let view = RadioView {
        chips: vec![
            tr("player.mini.filter_all", "All"),
            tr("player.radio.tab_favorites", "Favourites"),
            tr("player.radio.tab_mine", "Mine"),
            // The system language's country, as Rádio Online's tab.
            tr("player.radio.tab_regional", "Regional"),
        ],
        filter,
        focus: radio.row.min(rows.len().saturating_sub(1)),
        empty: rows
            .is_empty()
            .then(|| tr("player.mini.radio_empty", "No station here")),
        rows,
    };
    let hints = vec![
        (Glyph::Button('A', true), tr("player.hint.play", "Play")),
        (
            Glyph::Icon(icons::LEFT_RIGHT),
            tr("player.hint.filter", "Filter"),
        ),
        (
            Glyph::Keys("L2", "R2"),
            tr("player.hint.station", "Station"),
        ),
        (Glyph::Button('B', false), tr("player.hint.back", "Back")),
    ];
    Some((view, hints))
}

/// s24c's body, footer and failure text (`controls.js`, `miniTuya`), when
/// the Casa panel is up.
#[allow(clippy::type_complexity)]
fn tuya_view(
    mini: &Mini,
    tr: &dyn Fn(&str, &str) -> String,
) -> Option<(TuyaView, Vec<(Glyph, String)>, Option<String>)> {
    if mini.panel != Panel::Tuya {
        return None;
    }
    let snap = mini.snapshot.as_ref();
    let items = mini.tuya.items(snap, tr);
    let focus = mini.tuya.row.min(items.len() - 1);
    let device = items[focus].tile.is_some();
    let failure = mini.tuya.failure(snap, tr);
    let view = TuyaView {
        items,
        focus,
        guide: failure.as_ref().map(|f| f.1.clone()),
    };
    let hints = vec![
        (
            Glyph::Button('A', true),
            if device {
                tr("player.mini.home_toggle", "Toggle")
            } else {
                tr("player.mini.hint_ok", "OK")
            },
        ),
        (
            Glyph::Button('Y', false),
            tr("player.mini.home_refresh", "Refresh"),
        ),
        (Glyph::Button('B', false), tr("player.hint.back", "Back")),
    ];
    Some((view, hints, failure.map(|f| f.0)))
}

const WHITE: [u8; 3] = [255, 255, 255];

fn stroke(
    out: &mut sk::Pixmap,
    rect: (f32, f32, f32, f32),
    r: f32,
    color: [u8; 3],
    alpha: u8,
    w: f32,
) {
    let path = crate::pill::rounded_rect(rect, r);
    let stroke = sk::Stroke {
        width: w,
        ..Default::default()
    };
    out.stroke_path(
        &path,
        &card::paint(color, alpha),
        &stroke,
        sk::Transform::identity(),
        None,
    );
}

/// The CSS line box's baseline: `px` text centred in a `line` tall box.
fn baseline(top: f32, line: f32, px: f32) -> f32 {
    top + (line - 1.21 * px) / 2.0 + 0.97 * px
}

fn ellipsize(font: &ab_glyph::FontArc, px: f32, text: &str, max: f32) -> String {
    if card::width(font, px, text) <= max {
        return text.to_owned();
    }
    let mut out: String = text.to_owned();
    while !out.is_empty() {
        out.pop();
        let candidate = format!("{}…", out.trim_end());
        if card::width(font, px, &candidate) <= max {
            return candidate;
        }
    }
    String::new()
}

fn glass(out: &mut sk::Pixmap, rect: (f32, f32, f32, f32), r: f32, s: f32) {
    card::rounded(out, rect, r, &card::paint(WHITE, 0x14));
    let (x, y, w, h) = rect;
    stroke(
        out,
        (x + s / 2.0, y + s / 2.0, w - s, h - s),
        r,
        WHITE,
        0x1F,
        s,
    );
}

fn icon_at(out: &mut sk::Pixmap, svg: &str, color: [u8; 3], size: f32, (x, y): (f32, f32)) {
    card::icon(
        out,
        svg,
        color,
        size.round().max(1.0) as u32,
        (x.round() as i32, y.round() as i32),
    );
}

/// The card's alpha: s24a's #1C1C22CC (80 %) where the battery and report
/// cards use the theme's surface at 94 % (`Palette::card`), so a theme's
/// own translucent surface stays lighter by the same ratio.
fn mini_alpha(card: u8) -> u8 {
    (u16::from(card) * 0xCC / 240).min(255) as u8
}

/// Keep the whole logo visible, including wide station wordmarks.
fn station_icon(
    out: &mut sk::Pixmap,
    icon: &sk::Pixmap,
    (x, y, w, h): (f32, f32, f32, f32),
    radius: f32,
) {
    let (pw, ph) = (icon.width() as f32, icon.height() as f32);
    let k = (w / pw).min(h / ph);
    let (tx, ty) = (x + (w - pw * k) / 2., y + (h - ph * k) / 2.);
    let paint = sk::Paint {
        shader: sk::Pattern::new(
            icon.as_ref(),
            sk::SpreadMode::Pad,
            sk::FilterQuality::Bicubic,
            1.0,
            sk::Transform::from_row(k, 0., 0., k, tx, ty),
        ),
        anti_alias: true,
        ..Default::default()
    };
    card::rounded(
        out,
        (tx, ty, pw * k, ph * k),
        radius.min(pw.min(ph) * k / 4.),
        &paint,
    );
}

/// A live stream's logo in the cover box: s24b's tile grown to the box
/// (the station's colour, a faint inner edge, its letters in white).
fn logo_tile(
    out: &mut sk::Pixmap,
    assets: &Assets,
    mono: &str,
    tint: [u8; 3],
    (x, y, w, h): (f32, f32, f32, f32),
    s: f32,
) {
    card::rounded(out, (x, y, w, h), 16.0 * s, &card::paint(tint, 255));
    stroke(
        out,
        (x + s / 2.0, y + s / 2.0, w - s, h - s),
        15.5 * s,
        WHITE,
        0x1F,
        s,
    );
    let Some((_, semibold)) = assets.fonts() else {
        return;
    };
    let px = 48.0 * s;
    let mono = ellipsize(semibold, px, mono, w - 24.0 * s);
    let mw = card::width(semibold, px, &mono);
    card::text(
        out,
        semibold,
        px,
        (x + (w - mw) / 2.0, baseline(y, h, px)),
        WHITE,
        &mono,
    );
}

/// The side the cover is decoded at on a `width` x `height` output: the
/// card's cover box (180x150, 180x180 on square screens) at its scale.
pub fn cover_side((width, height): (u32, u32)) -> u32 {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let s = (w / 640.0).min(h / 480.0).max(0.5);
    ((180.0 * s).ceil() as u32).clamp(1, crate::cover::MAX_SIDE)
}

/// The card over a `width` x `height` output, as s24a: 576x372 of the
/// 640x480 reference (460 tall on square screens), scaled like the
/// launcher, over a light veil.
pub fn render(view: &View, assets: &Assets, (width, height): (u32, u32)) -> sk::Pixmap {
    let mut out = sk::Pixmap::new(width.max(1), height.max(1)).expect("surface size");
    out.fill(sk::Color::from_rgba8(0, 0, 0, 0x40));
    let Some((regular, semibold)) = assets.fonts() else {
        return out;
    };
    let p = assets.palette;
    let (text_c, text2, muted) = (p.text, p.body, p.muted);
    let (w, h) = (width as f32, height as f32);
    let s = (w / 640.0).min(h / 480.0).max(0.5);
    let square = w / h < 1.2;
    let px = |v: f32| (v * s).max(MIN_TEXT);
    let (cw, ch) = (576.0 * s, if square { 460.0 } else { 372.0 } * s);
    let (x0, y0) = (((w - cw) / 2.0).round(), ((h - ch) / 2.0).round());

    // The card: a soft shadow, the theme's surface, a thin light edge.
    for i in 1..=6 {
        let e = i as f32 * 3.0 * s;
        card::rounded(
            &mut out,
            (x0 - e, y0 - e + 18.0 * s, cw + 2.0 * e, ch + 2.0 * e),
            28.0 * s + e,
            &card::paint([0, 0, 0], 0x12),
        );
    }
    // CSS draws box-shadow outside the box only: the card's area is the
    // veil again before the card goes over it, so the game shows through
    // as much as s24a's 80 % card lets it (no blur: a layer surface does
    // not see what is under it).
    let mut veil = card::paint([0, 0, 0], 0x40);
    veil.blend_mode = sk::BlendMode::Source;
    card::rounded(&mut out, (x0, y0, cw, ch), 28.0 * s, &veil);
    card::rounded(
        &mut out,
        (x0, y0, cw, ch),
        28.0 * s,
        &card::paint([p.card[0], p.card[1], p.card[2]], mini_alpha(p.card[3])),
    );
    stroke(
        &mut out,
        (x0 + s / 2.0, y0 + s / 2.0, cw - s, ch - s),
        28.0 * s,
        WHITE,
        0x2E,
        s,
    );

    let (ix, iy, iw) = (x0 + 12.0 * s, y0 + 12.0 * s, cw - 24.0 * s);

    // Header: the tabs on the left, the clock capsule on the right.
    let tab_px = px(15.0);
    let tab_ws: Vec<f32> = view
        .tabs
        .iter()
        .map(|(_, label)| (12.0 + 15.0 + 6.0 + 12.0) * s + card::width(semibold, tab_px, label))
        .collect();
    let tabs_w = 6.0 * s + tab_ws.iter().sum::<f32>() + 2.0 * s * (tab_ws.len().max(1) - 1) as f32;
    glass(&mut out, (ix, iy, tabs_w, 34.0 * s), 17.0 * s, s);
    let mut tx = ix + 3.0 * s;
    for (n, ((svg, label), tw)) in view.tabs.iter().zip(&tab_ws).enumerate() {
        let on = n == view.active;
        if on {
            card::rounded(
                &mut out,
                (tx, iy + 4.0 * s, *tw, 26.0 * s),
                13.0 * s,
                &card::paint(WHITE, 0x29),
            );
        }
        let color = if on { text_c } else { text2 };
        icon_at(
            &mut out,
            svg,
            color,
            15.0 * s,
            (tx + 12.0 * s, iy + 9.5 * s),
        );
        card::text(
            &mut out,
            semibold,
            tab_px,
            (tx + 33.0 * s, baseline(iy + 4.0 * s, 26.0 * s, tab_px)),
            color,
            label,
        );
        tx += tw + 2.0 * s;
    }
    let st = &view.status;
    let clock_w = card::width(semibold, tab_px, &st.clock);
    let pct = st.battery.map(|b| format!("{b}%"));
    let pct_w = pct
        .as_deref()
        .map_or(0.0, |t| card::width(semibold, tab_px, t));
    let mut status_w = (12.0 + 16.0 + 9.0 + 12.0) * s + clock_w;
    if pct.is_some() {
        status_w += (9.0 + 22.0 + 8.0) * s + pct_w;
    }
    let sx = ix + iw - status_w;
    let sy = iy + 2.0 * s;
    glass(&mut out, (sx, sy, status_w, 30.0 * s), 15.0 * s, s);
    let wifi = if st.wifi {
        icons::WIFI
    } else {
        icons::WIFI_OFF
    };
    icon_at(
        &mut out,
        wifi,
        text_c,
        16.0 * s,
        (sx + 12.0 * s, sy + 7.0 * s),
    );
    let line = baseline(sy, 30.0 * s, tab_px);
    let mut cx = sx + (12.0 + 16.0 + 9.0) * s;
    card::text(&mut out, semibold, tab_px, (cx, line), text_c, &st.clock);
    cx += clock_w + 9.0 * s;
    if let (Some(level), Some(pct)) = (st.battery, &pct) {
        let by = sy + 9.5 * s;
        stroke(
            &mut out,
            (cx + 0.75 * s, by + 0.75 * s, 20.5 * s, 9.5 * s),
            3.0 * s,
            text_c,
            255,
            1.5 * s,
        );
        let fill = 16.0 * s * f32::from(level) / 100.0;
        if fill > 0.5 {
            card::rounded(
                &mut out,
                (cx + 3.0 * s, by + 3.0 * s, fill, 5.0 * s),
                s,
                &card::paint(text_c, 255),
            );
        }
        card::rounded(
            &mut out,
            (cx + 22.0 * s, by + 3.5 * s, 2.0 * s, 4.0 * s),
            s,
            &card::paint(text_c, 255),
        );
        card::text(
            &mut out,
            semibold,
            tab_px,
            (cx + 30.0 * s, line),
            text_c,
            pct,
        );
    }
    if let Some(toast) = &view.toast {
        let left = ix + tabs_w + 10.0 * s;
        let room = sx - 10.0 * s - left;
        let toast_px = px(14.0);
        let toast = ellipsize(regular, toast_px, toast, room);
        let tw = card::width(regular, toast_px, &toast);
        card::text(
            &mut out,
            regular,
            toast_px,
            (left + (room - tw) / 2.0, baseline(iy, 34.0 * s, toast_px)),
            text_c,
            &toast,
        );
    }

    // Body: what plays on the left, the rows on the right.
    let by = iy + 44.0 * s;
    let body_h = ch - (24.0 + 34.0 + 34.0 + 20.0) * s;
    if let Some(radio) = &view.radio {
        radio_body(&mut out, radio, assets, (ix, by, iw, body_h), s);
    } else if let Some(tuya) = &view.tuya {
        tuya_body(
            &mut out,
            tuya,
            assets,
            (ix, by, iw, body_h),
            s,
            (width, height),
        );
    } else {
        let cover_h = if square { 180.0 } else { 150.0 } * s;
        let col = 180.0 * s;
        if view.spotify {
            spotify_cover(&mut out, view.cover.as_ref(), p.accent, (ix, by), s, square);
        } else if let Some(icon) = &view.station_icon {
            station_icon(&mut out, icon, (ix, by, col, cover_h), 16. * s);
        } else if let (None, Some((mono, tint))) = (&view.cover, &view.logo) {
            logo_tile(&mut out, assets, mono, *tint, (ix, by, col, cover_h), s);
        } else if let Some(cover) = &view.cover {
            // The thumbnail filling the box, cut on the long side.
            let (pw, ph) = (cover.pixmap.width() as f32, cover.pixmap.height() as f32);
            let k = (col / pw).max(cover_h / ph);
            let (tx, ty) = (ix + (col - pw * k) / 2.0, by + (cover_h - ph * k) / 2.0);
            let paint = sk::Paint {
                shader: sk::Pattern::new(
                    (*cover.pixmap).as_ref(),
                    sk::SpreadMode::Pad,
                    sk::FilterQuality::Bicubic,
                    1.0,
                    sk::Transform::from_row(k, 0.0, 0.0, k, tx, ty),
                ),
                anti_alias: true,
                ..Default::default()
            };
            card::rounded(&mut out, (ix, by, col, cover_h), 16.0 * s, &paint);
        } else {
            card::rounded(
                &mut out,
                (ix, by, col, cover_h),
                16.0 * s,
                &card::paint(p.accent, 0x30),
            );
            let art = 64.0 * s;
            icon_at(
                &mut out,
                icons::MUSIC,
                p.accent,
                art,
                (ix + (col - art) / 2.0, by + (cover_h - art) / 2.0),
            );
        }
        let mut top = by + cover_h + 5.0 * s;
        if view.spotify {
            // s35: the box is square and smaller; Spotify's logo (20 tall,
            // 73 wide: the brand's 70 px minimum) above the title.
            top = by + spotify_box(square) * s + 5.0 * s;
            let h = 20.0 * s;
            let w = h * icons::SPOTIFY_FULL_RATIO;
            icon_at(
                &mut out,
                icons::SPOTIFY_FULL,
                SPOTIFY_GREEN,
                w,
                (ix, top + h / 2.0 - w / 2.0),
            );
            top += h + 5.0 * s;
        }
        let title_px = px(18.0);
        let title = ellipsize(semibold, title_px, &view.title, col);
        card::text(
            &mut out,
            semibold,
            title_px,
            (ix, baseline(top, 23.76 * s, title_px)),
            text_c,
            &title,
        );
        top += (23.76 + 5.0) * s;
        let sub_px = px(15.0);
        let artist = ellipsize(regular, sub_px, &view.artist, col);
        card::text(
            &mut out,
            regular,
            sub_px,
            (ix, baseline(top, 19.8 * s, sub_px)),
            text2,
            &artist,
        );
        top += (19.8 + 5.0) * s;
        if let Some((elapsed, left, done)) = &view.times {
            card::rounded(
                &mut out,
                (ix, top, col, 6.0 * s),
                3.0 * s,
                &card::paint(WHITE, 0x2E),
            );
            if *done > 0.0 {
                card::rounded(
                    &mut out,
                    (ix, top, (col * done).max(6.0 * s), 6.0 * s),
                    3.0 * s,
                    &card::paint(text_c, 255),
                );
            }
            top += 11.0 * s;
            let time_px = px(14.0);
            let line = baseline(top, 17.5 * s, time_px);
            card::text(&mut out, regular, time_px, (ix, line), text2, elapsed);
            let lw = card::width(regular, time_px, left);
            card::text(
                &mut out,
                regular,
                time_px,
                (ix + col - lw, line),
                text2,
                left,
            );
        }

        let lx = ix + 194.0 * s;
        let lw = iw - 194.0 * s;
        let visible = (((body_h + 2.0 * s) / (40.0 * s)).floor() as usize).max(1);
        let first = view.focus.saturating_sub(visible - 1);
        let row_px = px(16.0);
        let value_px = px(15.0);
        for (n, row) in view.rows.iter().enumerate().skip(first).take(visible) {
            let ry = by + (n - first) as f32 * 40.0 * s;
            let focused = n == view.focus;
            if focused {
                card::rounded(
                    &mut out,
                    (lx, ry, lw, 38.0 * s),
                    12.0 * s,
                    &card::paint(WHITE, 0x2E),
                );
                stroke(
                    &mut out,
                    (lx - s, ry - s, lw + 2.0 * s, 40.0 * s),
                    13.0 * s,
                    text_c,
                    0xEB,
                    2.0 * s,
                );
            }
            icon_at(
                &mut out,
                row.icon,
                text2,
                19.0 * s,
                (lx + 12.0 * s, ry + 9.5 * s),
            );
            let right = lx + lw - 12.0 * s;
            let mid = ry + 19.0 * s;
            let trail_w = match &row.trail {
                Trail::None => 0.0,
                Trail::Stepper(v) => {
                    let vw = card::width(regular, value_px, v);
                    let chev = 14.0 * s;
                    icon_at(
                        &mut out,
                        icons::RIGHT,
                        text2,
                        chev,
                        (right - chev, mid - chev / 2.0),
                    );
                    let vx = right - chev - 6.0 * s - vw;
                    card::text(
                        &mut out,
                        regular,
                        value_px,
                        (vx, baseline(ry, 38.0 * s, value_px)),
                        text_c,
                        v,
                    );
                    icon_at(
                        &mut out,
                        icons::LEFT,
                        text2,
                        chev,
                        (vx - 6.0 * s - chev, mid - chev / 2.0),
                    );
                    vw + 2.0 * chev + 12.0 * s
                }
                Trail::Toggle(on) => {
                    let (tx, ty) = (right - 40.0 * s, mid - 12.0 * s);
                    let (bg, alpha) = if *on { (p.success, 255) } else { (WHITE, 0x29) };
                    card::rounded(
                        &mut out,
                        (tx, ty, 40.0 * s, 24.0 * s),
                        12.0 * s,
                        &card::paint(bg, alpha),
                    );
                    let knob = tx + if *on { 18.0 } else { 2.0 } * s;
                    card::rounded(
                        &mut out,
                        (knob, ty + 2.0 * s, 20.0 * s, 20.0 * s),
                        10.0 * s,
                        &card::paint(WHITE, 255),
                    );
                    40.0 * s
                }
                Trail::Value(v) => {
                    let vw = card::width(regular, value_px, v);
                    card::text(
                        &mut out,
                        regular,
                        value_px,
                        (right - vw, baseline(ry, 38.0 * s, value_px)),
                        text2,
                        v,
                    );
                    vw
                }
                Trail::Chevron => {
                    let chev = 16.0 * s;
                    icon_at(
                        &mut out,
                        icons::RIGHT,
                        muted,
                        chev,
                        (right - chev, mid - chev / 2.0),
                    );
                    chev
                }
            };
            let font = if focused { semibold } else { regular };
            let label_x = lx + 43.0 * s;
            let room = right - trail_w - 12.0 * s - label_x;
            let label = ellipsize(font, row_px, &row.label, room);
            card::text(
                &mut out,
                font,
                row_px,
                (label_x, baseline(ry, 38.0 * s, row_px)),
                text_c,
                &label,
            );
        }
    }

    // Footer: the hints capsule on the right.
    let hint_px = px(15.0);
    let key_px = px(14.0);
    let glyph_w = |g: &Glyph| match g {
        Glyph::Button(..) | Glyph::Icon(_) => 22.0 * s,
        Glyph::Keys(a, b) => {
            let k = |t: &str| (card::width(semibold, key_px, t) + 10.0 * s).max(26.0 * s);
            k(a) + 6.0 * s + k(b)
        }
    };
    let items: Vec<f32> = view
        .hints
        .iter()
        .map(|(g, label)| glyph_w(g) + 6.0 * s + card::width(regular, hint_px, label))
        .collect();
    let hints_w = 18.0 * s + items.iter().sum::<f32>() + 12.0 * s * (items.len().max(1) - 1) as f32;
    let (hx, hy) = (ix + iw - hints_w, y0 + ch - 46.0 * s);
    glass(&mut out, (hx, hy, hints_w, 34.0 * s), 17.0 * s, s);
    let mid = hy + 17.0 * s;
    let mut x = hx + 6.0 * s;
    for (n, ((glyph, label), item)) in view.hints.iter().zip(&items).enumerate() {
        match glyph {
            Glyph::Button(letter, lit) => {
                let (bg, alpha, fg) = if *lit {
                    (text_c, 255, [0, 0, 0])
                } else {
                    (WHITE, 0x38, text_c)
                };
                card::rounded(
                    &mut out,
                    (x, mid - 11.0 * s, 22.0 * s, 22.0 * s),
                    11.0 * s,
                    &card::paint(bg, alpha),
                );
                let letter = letter.to_string();
                let lw = card::width(semibold, key_px, &letter);
                card::text(
                    &mut out,
                    semibold,
                    key_px,
                    (
                        x + 11.0 * s - lw / 2.0,
                        baseline(mid - 11.0 * s, 22.0 * s, key_px),
                    ),
                    fg,
                    &letter,
                );
            }
            Glyph::Icon(svg) => {
                card::rounded(
                    &mut out,
                    (x, mid - 11.0 * s, 22.0 * s, 22.0 * s),
                    11.0 * s,
                    &card::paint(WHITE, 0x38),
                );
                icon_at(
                    &mut out,
                    svg,
                    text_c,
                    15.0 * s,
                    (x + 3.5 * s, mid - 7.5 * s),
                );
            }
            Glyph::Keys(a, b) => {
                let mut kx = x;
                for t in [a, b] {
                    let kw = (card::width(semibold, key_px, t) + 10.0 * s).max(26.0 * s);
                    card::rounded(
                        &mut out,
                        (kx, mid - 10.0 * s, kw, 20.0 * s),
                        6.0 * s,
                        &card::paint(WHITE, 0x33),
                    );
                    let tw = card::width(semibold, key_px, t);
                    card::text(
                        &mut out,
                        semibold,
                        key_px,
                        (
                            kx + (kw - tw) / 2.0,
                            baseline(mid - 10.0 * s, 20.0 * s, key_px),
                        ),
                        text_c,
                        t,
                    );
                    kx += kw + 6.0 * s;
                }
            }
        }
        let gw = glyph_w(glyph);
        let color = if n == 0 { text_c } else { text2 };
        card::text(
            &mut out,
            regular,
            hint_px,
            (x + gw + 6.0 * s, baseline(hy, 34.0 * s, hint_px)),
            color,
            label,
        );
        x += item + 12.0 * s;
    }
    if let Some(guide) = view.tuya.as_ref().and_then(|t| t.guide.as_deref()) {
        // Where to send the diagnosis: only where the whole text fits in
        // the two lines left of the hints.
        let (gpx, room) = (px(12.0), hx - ix - 10.0 * s);
        let lines = card::wrap(regular, gpx, guide, room);
        if room > 0.0 && lines.len() <= 2 {
            let top = hy + 17.0 * s - lines.len() as f32 * 8.0 * s;
            for (n, line) in lines.iter().enumerate() {
                card::text(
                    &mut out,
                    regular,
                    gpx,
                    (ix, baseline(top + n as f32 * 16.0 * s, 16.0 * s, gpx)),
                    muted,
                    line,
                );
            }
        }
    }
    out
}

/// s35's cover box side at 640x480: 120, 176 on square screens.
fn spotify_box(square: bool) -> f32 {
    if square {
        176.0
    } else {
        120.0
    }
}

/// s35's cover: a square box at `(x, y)` with 8 px corners where
/// Spotify's cover is fitted whole (never cut or covered, the brand's
/// rule); the music icon until it arrives.
fn spotify_cover(
    out: &mut sk::Pixmap,
    cover: Option<&Cover>,
    accent: [u8; 3],
    (x, y): (f32, f32),
    s: f32,
    square: bool,
) {
    let side = spotify_box(square) * s;
    let r = 8.0 * s;
    let Some(cover) = cover else {
        card::rounded(out, (x, y, side, side), r, &card::paint(accent, 0x30));
        let art = 48.0 * s;
        icon_at(
            out,
            icons::MUSIC,
            accent,
            art,
            (x + (side - art) / 2.0, y + (side - art) / 2.0),
        );
        return;
    };
    let (pw, ph) = (cover.pixmap.width() as f32, cover.pixmap.height() as f32);
    let k = (side / pw).min(side / ph);
    let (w, h) = (pw * k, ph * k);
    let (tx, ty) = (x + (side - w) / 2.0, y + (side - h) / 2.0);
    let paint = sk::Paint {
        shader: sk::Pattern::new(
            (*cover.pixmap).as_ref(),
            sk::SpreadMode::Pad,
            sk::FilterQuality::Bicubic,
            1.0,
            sk::Transform::from_row(k, 0.0, 0.0, k, tx, ty),
        ),
        anti_alias: true,
        ..Default::default()
    };
    card::rounded(out, (tx, ty, w, h), r, &paint);
}

/// s24c's list: a tile (orange when lit), the name and its room and state
/// over a switch; Atualizar and Ocultar painel as the Player's rows. The
/// rows that fit the card (`tuya_panel::window`) are the ones drawn.
fn tuya_body(
    out: &mut sk::Pixmap,
    view: &TuyaView,
    assets: &Assets,
    (x, y, w, _h): (f32, f32, f32, f32),
    s: f32,
    (width, height): (u32, u32),
) {
    let Some((regular, semibold)) = assets.fonts() else {
        return;
    };
    let p = assets.palette;
    let px = |v: f32| (v * s).max(MIN_TEXT);
    let pitches: Vec<f32> = view.items.iter().map(tuya_panel::TuyaItem::pitch).collect();
    let window = tuya_panel::window(&pitches, view.focus, tuya_panel::list_room(width, height));
    let mut ry = y;
    for n in window {
        let item = &view.items[n];
        let focused = n == view.focus;
        let device = item.tile.is_some();
        let rh = if device { 54.0 } else { 38.0 } * s;
        let right = x + w - 12.0 * s;
        let mid = ry + rh / 2.0;
        if focused {
            card::rounded(out, (x, ry, w, rh), 12.0 * s, &card::paint(WHITE, 0x2E));
            stroke(
                out,
                (x - s, ry - s, w + 2.0 * s, rh + 2.0 * s),
                13.0 * s,
                p.text,
                0xEB,
                2.0 * s,
            );
        }
        // The switch (the Player's Shuffle row).
        let mut room_right = right;
        if let Some(on) = item.toggle {
            let (tx, ty) = (right - 40.0 * s, mid - 12.0 * s);
            let (bg, alpha) = if on { (p.success, 255) } else { (WHITE, 0x29) };
            card::rounded(
                out,
                (tx, ty, 40.0 * s, 24.0 * s),
                12.0 * s,
                &card::paint(bg, alpha),
            );
            let knob = tx + if on { 18.0 } else { 2.0 } * s;
            card::rounded(
                out,
                (knob, ty + 2.0 * s, 20.0 * s, 20.0 * s),
                10.0 * s,
                &card::paint(WHITE, 255),
            );
            room_right = tx - 12.0 * s;
        }
        let font = if focused { semibold } else { regular };
        let name_px = px(16.0);
        let (lx, label_y, label_h) = if let Some(tile) = item.tile {
            // The tile: 30 square, 8 round, a white icon.
            let side = 30.0 * s;
            let (tx, ty) = (x + 12.0 * s, mid - side / 2.0);
            card::rounded(out, (tx, ty, side, side), 8.0 * s, &card::paint(tile, 255));
            let art = 17.0 * s;
            icon_at(
                out,
                item.icon,
                WHITE,
                art,
                (tx + (side - art) / 2.0, ty + (side - art) / 2.0),
            );
            (tx + side + 12.0 * s, ry, rh)
        } else {
            icon_at(
                out,
                item.icon,
                p.body,
                19.0 * s,
                (x + 12.0 * s, ry + 9.5 * s),
            );
            (x + 43.0 * s, ry, rh)
        };
        let room = room_right - lx;
        if item.sub.is_empty() {
            let label = ellipsize(font, name_px, &item.label, room);
            card::text(
                out,
                font,
                name_px,
                (lx, baseline(label_y, label_h, name_px)),
                p.text,
                &label,
            );
        } else {
            // Two lines (19.4 + 2 + 17), centred in the row.
            let sub_px = px(14.0);
            let block = 19.36 + 2.0 + 16.94;
            let t0 = ry + (54.0 - block) / 2.0 * s;
            let label = ellipsize(font, name_px, &item.label, room);
            card::text(
                out,
                font,
                name_px,
                (lx, baseline(t0, 19.36 * s, name_px)),
                p.text,
                &label,
            );
            let sub = ellipsize(regular, sub_px, &item.sub, room);
            card::text(
                out,
                regular,
                sub_px,
                (lx, baseline(t0 + 21.36 * s, 16.94 * s, sub_px)),
                p.body,
                &sub,
            );
        }
        ry += item.pitch() * s;
    }
}

/// s24b's body in `(x, y, w, h)`: the chips (26 tall, 6 apart), then
/// the stations as two-line rows 54 tall, 2 apart, each with its 36 px
/// lettered tile (the mock-up's `L.logo`); the radio playing in the
/// accent with three eq bars; whole rows only, scrolled to the focus.
fn radio_body(
    out: &mut sk::Pixmap,
    radio: &RadioView,
    assets: &Assets,
    (x, y, w, h): (f32, f32, f32, f32),
    s: f32,
) {
    let Some((regular, semibold)) = assets.fonts() else {
        return;
    };
    let p = assets.palette;
    let px = |v: f32| (v * s).max(MIN_TEXT);

    // The chips: the lit one in the text colour with black letters.
    let chip_px = px(14.0);
    let mut cx = x;
    for (n, label) in radio.chips.iter().enumerate() {
        let cw = card::width(semibold, chip_px, label) + 20.0 * s;
        let on = n == radio.filter;
        let (bg, alpha, fg) = if on {
            (p.text, 255, [0, 0, 0])
        } else {
            (WHITE, 0x14, p.body)
        };
        card::rounded(
            out,
            (cx, y, cw, 26.0 * s),
            11.0 * s,
            &card::paint(bg, alpha),
        );
        card::text(
            out,
            semibold,
            chip_px,
            (cx + 10.0 * s, baseline(y, 26.0 * s, chip_px)),
            fg,
            label,
        );
        cx += cw + 6.0 * s;
    }

    let top = y + 32.0 * s;
    let list_h = h - 32.0 * s;
    if let Some(empty) = &radio.empty {
        let t_px = px(15.0);
        let text = ellipsize(regular, t_px, empty, w);
        let tw = card::width(regular, t_px, &text);
        card::text(
            out,
            regular,
            t_px,
            (x + (w - tw) / 2.0, baseline(top, list_h, t_px)),
            p.muted,
            &text,
        );
        return;
    }
    let pitch = 56.0 * s;
    let visible = (((list_h + 2.0 * s) / pitch).floor() as usize).max(1);
    let first = radio.focus.saturating_sub(visible - 1);
    let (name_px, sub_px, mono_px) = (px(16.0), px(14.0), px(14.0));
    for (n, row) in radio.rows.iter().enumerate().skip(first).take(visible) {
        let ry = top + (n - first) as f32 * pitch;
        let rh = 54.0 * s;
        let focused = n == radio.focus;
        if focused {
            card::rounded(out, (x, ry, w, rh), 12.0 * s, &card::paint(WHITE, 0x2E));
            stroke(
                out,
                (x - s, ry - s, w + 2.0 * s, rh + 2.0 * s),
                13.0 * s,
                p.text,
                0xEB,
                2.0 * s,
            );
        }
        // The tile: the station's colour, its letters in white, a faint
        // inner edge (`inset 0 0 0 1px #FFFFFF1F`).
        let (tx, ty, side) = (x + 12.0 * s, ry + 9.0 * s, 36.0 * s);
        if let Some(icon) = &row.icon {
            station_icon(out, icon, (tx, ty, side, side), 9. * s);
        } else {
            card::rounded(
                out,
                (tx, ty, side, side),
                9.0 * s,
                &card::paint(row.tint, 255),
            );
            stroke(
                out,
                (tx + s / 2.0, ty + s / 2.0, side - s, side - s),
                8.5 * s,
                WHITE,
                0x1F,
                s,
            );
            let mono = ellipsize(semibold, mono_px, &row.mono, side - 4.0 * s);
            let mw = card::width(semibold, mono_px, &mono);
            card::text(
                out,
                semibold,
                mono_px,
                (tx + (side - mw) / 2.0, baseline(ty, side, mono_px)),
                WHITE,
                &mono,
            );
        }
        // The eq bars of the radio playing (`L.eqBars(3)`).
        let right = x + w - 12.0 * s;
        let mut room = right - (tx + side + 12.0 * s);
        if row.playing {
            let (bh, base) = (14.0 * s, ry + 27.0 * s + 7.0 * s);
            for (i, k) in [0.6, 1.0, 0.45].into_iter().enumerate() {
                let bx = right - 13.0 * s + i as f32 * 5.0 * s;
                card::rounded(
                    out,
                    (bx, base - bh * k, 3.0 * s, bh * k),
                    s,
                    &card::paint(p.accent, 255),
                );
            }
            room -= 13.0 * s + 12.0 * s;
        }
        let lx = tx + side + 12.0 * s;
        let font = if focused { semibold } else { regular };
        let color = if row.playing { p.accent } else { p.text };
        let name = ellipsize(font, name_px, &row.name, room);
        if row.sub.is_empty() {
            card::text(
                out,
                font,
                name_px,
                (lx, baseline(ry, rh, name_px)),
                color,
                &name,
            );
            continue;
        }
        // Two lines (19.4 + 2 + 17), centred in the row.
        let block = 19.36 + 2.0 + 16.94;
        let t0 = ry + (54.0 - block) / 2.0 * s;
        card::text(
            out,
            font,
            name_px,
            (lx, baseline(t0, 19.36 * s, name_px)),
            color,
            &name,
        );
        let sub = ellipsize(regular, sub_px, &row.sub, room);
        card::text(
            out,
            regular,
            sub_px,
            (lx, baseline(t0 + 21.36 * s, 16.94 * s, sub_px)),
            p.body,
            &sub,
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::pads::fake::{key, pad, Fake, Log};
    use archr_player_proto::Item;
    use std::{cell::RefCell, rc::Rc};

    const BTN_SOUTH: u16 = 0x130;
    const BTN_THUMBL: u16 = 0x13d;
    const BTN_THUMBR: u16 = 0x13e;

    pub(crate) fn playing() -> Snapshot {
        Snapshot {
            kind: Some(archr_player_proto::Kind::Music),
            playing: true,
            queue_len: 12,
            item: Some(Item {
                path: "/storage/roms/music/aguas.flac".into(),
                title: Some("Águas de Março".into()),
                artist: Some("Elis Regina e Tom Jobim".into()),
                album: None,
                headers: Vec::new(),
                variants: Vec::new(),
            }),
            pos: 81.0,
            dur: Some(212.0),
            volume: 70,
            shuffle: true,
            repeat: Repeat::All,
            ..Snapshot::default()
        }
    }

    /// s35's track: Spotify plays through Soloist, its cover on Spotify's
    /// server, Repeat on the playlist.
    pub(crate) fn spotify() -> Snapshot {
        Snapshot {
            kind: Some(archr_player_proto::Kind::Spotify),
            playing: true,
            item: Some(Item {
                path: "spotify:track:4uLU6hMCjMI75M1A2tKUQC".into(),
                title: Some("Sina".into()),
                artist: Some("Djavan".into()),
                album: None,
                headers: Vec::new(),
                variants: Vec::new(),
            }),
            pos: 131.0,
            dur: Some(252.0),
            volume: 70,
            shuffle: true,
            repeat: Repeat::All,
            spotify: Some(archr_player_proto::SpotifyInfo {
                state: archr_player_proto::SpotifyState::Active,
                device: "ArcherOS (R36S)".into(),
                controller: None,
                cover: Some("https://i.scdn.co/image/fixture-luz".into()),
                album: None,
                year: None,
                valid_until: None,
                repeat_context: true,
                queue: Vec::new(),
                keep_in_games: true,
            }),
            ..Snapshot::default()
        }
    }

    /// A daemon double: answers with its snapshot until told it is gone.
    #[derive(Clone)]
    pub(crate) struct FakeLink {
        pub(crate) gone: Rc<RefCell<bool>>,
        pub(crate) sent: Rc<RefCell<Vec<Command>>>,
        /// What `GetState` answers (`playing()` unless a test changes it).
        pub(crate) state: Rc<RefCell<Snapshot>>,
    }
    impl Link for FakeLink {
        fn call(&mut self, cmd: Command) -> Result<Reply, String> {
            if *self.gone.borrow() {
                return Err("connection reset".into());
            }
            self.sent.borrow_mut().push(cmd.clone());
            Ok(match cmd {
                Command::GetState => Reply::State {
                    id: 1,
                    state: self.state.borrow().clone(),
                },
                _ => Reply::Ok { id: 1 },
            })
        }
    }

    pub(crate) fn status() -> Status {
        Status {
            clock: "14:32".into(),
            battery: Some(87),
            wifi: true,
        }
    }

    pub(crate) struct Rig {
        pub(crate) ctl: Controller<Fake, FakeLink>,
        log: Log,
        script:
            Rc<RefCell<std::collections::VecDeque<std::io::Result<Vec<crate::pads::RawEvent>>>>>,
        pub(crate) link: FakeLink,
    }

    pub(crate) fn rig() -> Rig {
        let log = Log::default();
        let (dev, script) = pad("pad0", &log);
        let link = FakeLink {
            gone: Rc::default(),
            sent: Rc::default(),
            state: Rc::new(RefCell::new(playing())),
        };
        let handed = link.clone();
        let ctl = Controller::new(
            Pads::with(vec![(1, dev)]),
            Box::new(move || Ok(handed.clone())),
        )
        .with_status(status);
        Rig {
            ctl,
            log,
            script,
            link,
        }
    }

    /// Presses L3+R3 and lets them go: the card is open and the pad grabbed.
    pub(crate) fn open(r: &mut Rig, now: Instant) {
        r.script.borrow_mut().push_back(Ok(vec![
            key(0, BTN_THUMBL, 1),
            key(30, BTN_THUMBR, 1),
            key(200, BTN_THUMBL, 0),
            key(210, BTN_THUMBR, 0),
        ]));
        r.ctl.pads_ready(now);
        assert!(r.ctl.is_open());
        assert!(r.ctl.pads.grabbed());
    }

    #[test]
    fn b_closes_and_requests_ungrab() {
        let mut m = Mini::new(Some(playing()));
        assert_eq!(m.input(PadKey::B), MiniAction::Close);
        assert_eq!(m.input(PadKey::L3R3), MiniAction::Close);
        let mut r = rig();
        let now = Instant::now();
        open(&mut r, now);
        r.script
            .borrow_mut()
            .push_back(Ok(vec![key(1000, BTN_SOUTH, 1), key(1100, BTN_SOUTH, 0)]));
        r.ctl.pads_ready(now);
        assert!(!r.ctl.is_open());
        assert!(!r.ctl.pads.grabbed());
        assert_eq!(*r.log.borrow(), ["pad0 grab", "pad0 ungrab"]);
    }

    #[test]
    fn hide_row_and_the_chord_again_close_too() {
        let mut m = Mini::new(Some(playing()));
        let hide = m.rows().iter().position(|&r| r == MiniRow::Hide).unwrap();
        for _ in 0..hide {
            m.input(PadKey::Down);
        }
        assert_eq!(m.input(PadKey::A), MiniAction::Close);
        let mut r = rig();
        let now = Instant::now();
        open(&mut r, now);
        r.ctl.handle(&[PadKey::L3R3], now);
        assert!(!r.ctl.is_open() && !r.ctl.pads.grabbed());
        assert_eq!(*r.log.borrow(), ["pad0 grab", "pad0 ungrab"]);
    }

    #[test]
    fn idle_30_s_closes() {
        let mut r = rig();
        let t0 = Instant::now();
        open(&mut r, t0);
        r.ctl.handle(&[PadKey::Down], t0 + Duration::from_secs(10));
        // 30 s after the last key, not after opening.
        assert!(r.ctl.tick(t0 + Duration::from_secs(39)).is_some());
        assert!(r.ctl.is_open());
        assert_eq!(r.ctl.tick(t0 + Duration::from_secs(40)), None);
        assert!(!r.ctl.is_open());
        assert!(!r.ctl.pads.grabbed());
        assert_eq!(*r.log.borrow(), ["pad0 grab", "pad0 ungrab"]);
    }

    #[test]
    fn daemon_gone_closes_and_ungrabs() {
        let mut r = rig();
        let t0 = Instant::now();
        open(&mut r, t0);
        *r.link.gone.borrow_mut() = true;
        r.ctl.tick(t0 + REFRESH);
        assert!(!r.ctl.is_open());
        assert!(!r.ctl.pads.grabbed());
        assert_eq!(*r.log.borrow(), ["pad0 grab", "pad0 ungrab"]);
        // A command that finds it gone does the same.
        *r.link.gone.borrow_mut() = false;
        open(&mut r, t0);
        *r.link.gone.borrow_mut() = true;
        r.ctl.handle(&[PadKey::R2], t0);
        assert!(!r.ctl.is_open() && !r.ctl.pads.grabbed());
        // No daemon at all: the chord opens nothing and grabs nothing.
        let mut r = rig();
        *r.link.gone.borrow_mut() = true;
        r.ctl.handle(&[PadKey::L3R3], t0);
        assert!(!r.ctl.is_open());
        assert!(r.log.borrow().is_empty());
    }

    #[test]
    fn a_pad_lost_while_open_closes_and_ungrabs() {
        let mut r = rig();
        let t0 = Instant::now();
        open(&mut r, t0);
        r.script
            .borrow_mut()
            .push_back(Err(std::io::Error::from_raw_os_error(libc::ENODEV)));
        r.ctl.pads_ready(t0);
        assert!(!r.ctl.is_open() && !r.ctl.pads.grabbed());
        assert_eq!(*r.log.borrow(), ["pad0 grab", "pad0 ungrab"]);
    }

    #[test]
    fn dropping_the_controller_ungrabs() {
        let mut r = rig();
        open(&mut r, Instant::now());
        let log = r.log.clone();
        drop(r);
        assert_eq!(*log.borrow(), ["pad0 grab", "pad0 ungrab"]);
    }

    #[test]
    fn left_right_on_volume_steps_10() {
        let mut m = Mini::new(Some(playing()));
        let volume = m.rows().iter().position(|&r| r == MiniRow::Volume).unwrap();
        m.row = volume;
        let set = |percent| MiniAction::Send(Command::SetVolume { percent });
        assert_eq!(m.input(PadKey::Right), set(80));
        assert_eq!(m.input(PadKey::Left), set(70));
        assert_eq!(m.input(PadKey::Left), set(60));
        m.snapshot.as_mut().unwrap().volume = 75;
        assert_eq!(m.input(PadKey::Right), set(80));
        m.snapshot.as_mut().unwrap().volume = 75;
        assert_eq!(m.input(PadKey::Left), set(70));
        m.snapshot.as_mut().unwrap().volume = 100;
        assert_eq!(m.input(PadKey::Right), MiniAction::None);
        m.snapshot.as_mut().unwrap().volume = 10;
        assert_eq!(m.input(PadKey::Left), MiniAction::None);
        // The other rows: Left/Right change the track, L2/R2 always do.
        m.row = 0;
        assert_eq!(m.input(PadKey::Right), MiniAction::Send(Command::Next));
        assert_eq!(m.input(PadKey::L2), MiniAction::Send(Command::Prev));
    }

    #[test]
    fn rows_without_provider_hidden() {
        struct Radio;
        impl PanelProvider for Radio {
            fn rows(&self) -> &[MiniRow] {
                &[MiniRow::RadioMenu]
            }
        }
        let mut m = Mini::new(None);
        use MiniRow::*;
        assert_eq!(
            m.rows(),
            [PlayPause, Volume, Next, Prev, Shuffle, Repeat, Hide]
        );
        assert_eq!(m.panels(), [Panel::Player]);
        m.register(Box::new(Radio));
        assert_eq!(
            m.rows(),
            [PlayPause, Volume, Next, Prev, Shuffle, Repeat, RadioMenu, Hide]
        );
        assert_eq!(m.panels(), [Panel::Player, Panel::Radio]);
        m.row = 6;
        assert_eq!(m.input(PadKey::A), MiniAction::Panel(Panel::Radio));
        assert_eq!(m.input(PadKey::B), MiniAction::Panel(Panel::Player));
    }

    #[test]
    fn rows_act_on_the_player() {
        let mut m = Mini::new(Some(playing()));
        assert_eq!(m.input(PadKey::A), MiniAction::Send(Command::Toggle));
        assert!(!m.snapshot.as_ref().unwrap().playing);
        m.row = 4;
        assert_eq!(
            m.input(PadKey::A),
            MiniAction::Send(Command::SetShuffle { on: false })
        );
        m.row = 5;
        assert_eq!(
            m.input(PadKey::Right),
            MiniAction::Send(Command::SetRepeat { mode: Repeat::Off })
        );
        assert_eq!(
            m.input(PadKey::Left),
            MiniAction::Send(Command::SetRepeat { mode: Repeat::All })
        );
        m.input(PadKey::Down);
        m.input(PadKey::Down);
        assert_eq!(m.rows()[m.row], MiniRow::Hide);
        m.input(PadKey::Up);
        assert_eq!(m.rows()[m.row], MiniRow::Repeat);
        // A command reaches the daemon and the state is asked again.
        let mut r = rig();
        open(&mut r, Instant::now());
        r.ctl.handle(&[PadKey::R2], Instant::now());
        assert_eq!(
            r.link
                .sent
                .borrow()
                .iter()
                .filter(|c| **c == Command::Next)
                .count(),
            1
        );
        assert!(r.ctl.is_open());
    }

    pub(crate) fn assets(language: &str) -> Assets {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("archr-osd-mini-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("system.cfg");
        std::fs::write(&config, format!("system.language={language}\n")).unwrap();
        Assets::load(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")),
            &config,
        )
    }

    #[test]
    fn the_view_follows_the_snapshot_and_the_language() {
        let a = assets("pt_BR");
        let mut m = Mini::new(Some(playing()));
        m.row = 1;
        let v = view(&m, &status(), &a);
        assert_eq!(v.tabs.len(), 1);
        assert_eq!(v.title, "Águas de Março");
        assert_eq!(v.times, Some(("1:21".into(), "-2:11".into(), 81.0 / 212.0)));
        let labels: Vec<&str> = v.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Pausar",
                "Volume",
                "Próxima",
                "Anterior",
                "Aleatório",
                "Repetir",
                "Ocultar"
            ]
        );
        assert_eq!(v.rows[1].trail, Trail::Stepper("70%".into()));
        assert_eq!(v.rows[4].trail, Trail::Toggle(true));
        assert_eq!(v.rows[5].trail, Trail::Value("Fila".into()));
        let hints: Vec<&str> = v.hints.iter().map(|h| h.1.as_str()).collect();
        assert_eq!(hints, ["OK", "Volume", "Faixa", "Ocultar"]);
        let idle = view(&Mini::new(None), &status(), &a);
        assert_eq!((idle.title.as_str(), idle.times), ("Nada tocando", None));
    }

    /// A station playing (RELATORIO4 bug 5, mp10).
    fn radio_playing(url: &str, name: &str) -> Snapshot {
        Snapshot {
            kind: Some(archr_player_proto::Kind::Radio),
            playing: true,
            item: Some(Item {
                path: url.into(),
                title: Some(name.into()),
                artist: None,
                album: None,
                headers: Vec::new(),
                variants: Vec::new(),
            }),
            pos: 19.0,
            dur: None,
            volume: 100,
            repeat: Repeat::All,
            ..Snapshot::default()
        }
    }

    #[test]
    fn live_radio_has_no_seek_bar_even_with_a_rolling_duration() {
        let a = assets("pt_BR");
        let mut snap = radio_playing("https://radio.example.org/live", "Rádio Jovem Pan 100.9 FM");
        for duration in [Some(61.0), None] {
            snap.pos = 51.0;
            snap.dur = duration;
            let m = Mini::new(Some(snap.clone()));
            let v = view(&m, &status(), &a);
            assert_eq!(v.times, None);
            assert_eq!(v.logo.unwrap().0, "JP");
        }
    }

    #[test]
    fn station_icon_wins_over_old_letters_on_both_panels() {
        let a = assets("pt_BR");
        let url = "https://radio.example.org/live";
        let name = "Rádio Jovem Pan 100.9 FM";
        let key = "a".repeat(64);
        let (dir, path) = crate::radio_panel::tests::file(
            &serde_json::json!({
                "stations":[{"name":name,"url":url,"mono":"RJ","icon":key}]
            })
            .to_string(),
        );
        let mut m = Mini::new(Some(radio_playing(url, name)));
        let cache = dir.path().join("cache");
        std::fs::create_dir(&cache).unwrap();
        let mut icon = sk::Pixmap::new(48, 48).unwrap();
        icon.fill(sk::Color::from_rgba8(230, 22, 33, 255));
        icon.save_png(cache.join(&key)).unwrap();
        let reds = |m: &Mini| {
            render(&view(m, &status(), &a), &a, (640, 480))
                .pixels()
                .iter()
                .filter(|p| (p.red(), p.green(), p.blue()) == (230, 22, 33))
                .count()
        };
        m.radio = RadioPanel::load(&path);
        assert!(reds(&m) > 10000);
        m.panel = Panel::Radio;
        assert!(reds(&m) > 500);
        m.panel = Panel::Player;
        std::fs::write(cache.join(&key), b"broken").unwrap();
        m.radio = RadioPanel::load(&path);
        assert_eq!(view(&m, &status(), &a).logo.unwrap().0, "JP");
    }

    /// RELATORIO4 bug 5 (mp10): with the radio (or a live stream) the
    /// Player panel showed "Repetir: Fila", Aleatório and the music
    /// cover. A live stream has no queue to repeat or shuffle: those rows
    /// go, and the cover box shows the station's logo as s24b draws it
    /// (its letters on its colour).
    #[test]
    fn radio_card_has_no_queue_rows_and_shows_the_station_logo() {
        let a = assets("pt_BR");
        let (_dir, path) = crate::radio_panel::tests::file(crate::radio_panel::tests::S24B);
        let mut m = Mini::new(Some(radio_playing(
            "https://a1.example.com/live",
            "Antena 1",
        )));
        m.radio = RadioPanel::load(&path);
        let v = view(&m, &status(), &a);
        let labels: Vec<&str> = v.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Pausar", "Volume", "Próxima", "Anterior", "Rádio", "Ocultar"]
        );
        assert_eq!(v.logo, Some(("A1".to_owned(), [0x1F, 0x6F, 0xEB])));
        // Drawn: the box in the station's colour, no music icon.
        let blue = render(&v, &a, (640, 480))
            .pixels()
            .iter()
            .filter(|p| (p.red(), p.green(), p.blue()) == (0x1F, 0x6F, 0xEB))
            .count();
        assert!(
            blue > 10_000,
            "the logo tile fills the cover box ({blue} px)"
        );
        if let Some(dir) = std::env::var_os("ARCHR_OSD_CAPTURE_DIR") {
            for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
                render(&v, &a, (w, h))
                    .save_png(
                        std::path::Path::new(&dir).join(format!("s24a-mini-radio-{w}x{h}.png")),
                    )
                    .unwrap();
            }
        }
        // A station the panel file does not list: its letters on grey.
        let m = Mini::new(Some(radio_playing(
            "https://other.example.com/x",
            "Smooth Jazz Lounge",
        )));
        let v = view(&m, &status(), &a);
        assert_eq!(v.logo, Some(("SJ".to_owned(), [0x48, 0x48, 0x4A])));
        assert!(!v.rows.iter().any(|r| r.label == "Repetir"));
        // Music keeps them, and its cover box.
        let v = view(&Mini::new(Some(playing())), &status(), &a);
        assert_eq!(v.logo, None);
        assert!(v.rows.iter().any(|r| r.label == "Repetir"));
    }

    #[test]
    fn mini_strings_have_glyphs_in_every_language() {
        let mut missing = Vec::new();
        for language in ["en", "es", "de", "ru", "zh_CN", "pt_BR"] {
            let a = assets(language);
            let (regular, semibold) = a.fonts().unwrap();
            let m = Mini::new(Some(playing()));
            let v = view(&m, &status(), &a);
            let mut texts: Vec<String> = v.rows.iter().map(|r| r.label.clone()).collect();
            texts.extend(v.hints.iter().map(|h| h.1.clone()));
            texts.extend(v.tabs.iter().map(|t| t.1.clone()));
            texts.push(view(&Mini::new(None), &status(), &a).title);
            for repeat in [
                "player.mini.repeat_off",
                "player.mini.repeat_one",
                "player.mini.repeat_all",
                "player.mini.radio",
                "player.mini.home",
                "player.mini.radio_menu",
                "player.mini.home_menu",
                "player.mini.play",
                "player.spotify.repeat_playlist",
            ] {
                let t = a.tr(repeat, "", &[]);
                assert!(!t.is_empty(), "{language}: {repeat} missing");
                texts.push(t);
            }
            for text in texts {
                for font in [regular, semibold] {
                    for ch in text.chars().filter(|c| !c.is_whitespace()) {
                        if !card::has_glyph(font, ch) {
                            missing.push(format!("{language}: {ch} in {text}"));
                        }
                    }
                }
            }
        }
        missing.dedup();
        assert!(missing.is_empty(), "no glyph: {missing:?}");
    }

    #[test]
    fn cover_side_follows_the_card() {
        assert_eq!(cover_side((640, 480)), 180);
        assert_eq!(cover_side((720, 720)), 203);
        assert_eq!(cover_side((1024, 768)), 288);
        assert!(cover_side((8000, 8000)) <= crate::cover::MAX_SIDE);
    }

    /// The cover fills its box (cut on the long side, rounded 16) where
    /// the music icon sat.
    #[test]
    fn the_cover_fills_its_box() {
        let a = assets("pt_BR");
        let m = Mini::new(Some(playing()));
        let mut v = view(&m, &status(), &a);
        let mut red = sk::Pixmap::new(180, 120).unwrap();
        red.fill(sk::Color::from_rgba8(220, 20, 30, 255));
        v.cover = Some(Cover::test(red));
        for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
            let s = (w as f32 / 640.0).min(h as f32 / 480.0);
            let square = (w as f32) / (h as f32) < 1.2;
            let (cw, ch) = (576.0 * s, if square { 460.0 } else { 372.0 } * s);
            let (x0, y0) = (
                ((w as f32 - cw) / 2.0).round(),
                ((h as f32 - ch) / 2.0).round(),
            );
            let cover_h = if square { 180.0 } else { 150.0 } * s;
            let frame = render(&v, &a, (w, h));
            for (fx, fy) in [(0.5, 0.5), (0.1, 0.5), (0.9, 0.9)] {
                let x = (x0 + 12.0 * s + 180.0 * s * fx) as u32;
                let y = (y0 + 56.0 * s + cover_h * fy) as u32;
                let p = frame.pixel(x, y).unwrap().demultiply();
                assert!(
                    p.red() > 200 && p.green() < 40 && p.alpha() == 255,
                    "{w}x{h} at {fx},{fy}: {p:?}"
                );
            }
        }
    }

    /// The card asks for the cover of what plays when it opens and shows
    /// it once the helper is done; closing stops a running helper.
    #[test]
    fn the_card_shows_the_cover_of_what_plays() {
        let _serial = crate::cover::tests::serial();
        let d = crate::cover::tests::dir("mini-cover");
        crate::cover::tests::png(&d.join("red.png"), 180, 180);
        let thumbs = Thumbs::new(
            crate::cover::tests::helper(&d, Some(&d.join("red.png"))),
            &d,
        );
        let mut r = rig();
        r.ctl = r.ctl.with_thumbs(thumbs);
        r.ctl.set_cover_side(180);
        let now = Instant::now();
        open(&mut r, now);
        let a = assets("pt_BR");
        let shown = |r: &Rig| {
            let m = r.ctl.mini.as_ref().unwrap();
            view(m, &status(), &a).cover
        };
        assert!(shown(&r).is_none(), "the icon until the helper is done");
        let end = Instant::now() + Duration::from_secs(5);
        let mut wait = Some(Duration::ZERO);
        while shown(&r).is_none() && Instant::now() < end {
            assert!(wait.unwrap() <= Duration::from_millis(50), "polled soon");
            std::thread::sleep(Duration::from_millis(10));
            r.ctl.take_dirty();
            wait = r.ctl.tick(Instant::now());
            r.ctl.last_input = Instant::now();
        }
        let cover = shown(&r).expect("the cover arrived");
        assert_eq!(cover.pixmap.width(), 180);
        assert!(r.ctl.take_dirty(), "drawn again");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// s24a's card is #1C1C22CC: the game shows through (no blur on a
    /// layer surface). Over the 25 % veil the card's inside is 80 % theme
    /// surface, and the shadow stays outside it, as CSS draws box-shadow.
    #[test]
    fn the_card_lets_the_game_show_through() {
        let a = assets("pt_BR");
        let v = view(&Mini::new(Some(playing())), &status(), &a);
        for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
            let s = (w as f32 / 640.0).min(h as f32 / 480.0);
            let square = (w as f32) / (h as f32) < 1.2;
            let (cw, ch) = (576.0 * s, if square { 460.0 } else { 372.0 } * s);
            let (x0, y0) = (
                ((w as f32 - cw) / 2.0).round(),
                ((h as f32 - ch) / 2.0).round(),
            );
            let frame = render(&v, &a, (w, h));
            // In the card's padding, beside the cover's column.
            let p = frame
                .pixel((x0 + 6.0 * s) as u32, (y0 + ch * 0.6) as u32)
                .unwrap();
            // 0.8 + 0.25 * 0.2 of the surface's 94 % theme alpha.
            assert!(
                (0xD6..=0xDB).contains(&p.alpha()),
                "{w}x{h}: alpha {:#X}",
                p.alpha()
            );
            // Outside the card: the veil and the shadow only.
            let out = frame.pixel(1, 1).unwrap();
            assert_eq!(out.alpha(), 0x40);
        }
    }

    #[test]
    fn the_card_is_drawn_centered_at_every_size() {
        let a = assets("pt_BR");
        let mut m = Mini::new(Some(playing()));
        m.row = 1;
        let v = view(&m, &status(), &a);
        for (w, h) in [(640, 480), (720, 720), (1024, 768), (480, 320)] {
            let frame = render(&v, &a, (w, h));
            // The veil in a corner, the card's surface in the middle.
            assert_eq!(frame.pixel(1, 1).unwrap().alpha(), 0x40);
            assert!(
                frame.pixel(w / 2, h / 2).unwrap().alpha() >= 0xD0,
                "{w}x{h}"
            );
        }
        if let Some(dir) = std::env::var_os("ARCHR_OSD_CAPTURE_DIR") {
            let mut a = assets("pt_BR");
            // The launcher's default theme (Ellegance) as it hands it over.
            a.restyle(&crate::look::Look::parse(
                "[colors]\nsurface = \"#16161C\"\ntext = \"#F5F5F7\"\ntext_secondary = \"#EBEBF59E\"\n\
                 muted = \"#8E8E93\"\naccent = \"#0A84FF\"\nsuccess = \"#30D158\"\n",
            ));
            // Archer Player wrote its stations: the Rádio row and tab show.
            let (_dir, path) = crate::radio_panel::tests::file(crate::radio_panel::tests::S24B);
            m.radio = RadioPanel::load(&path);
            let mut v = view(&m, &status(), &a);
            // The thumbnail `archr-player --thumb` would write.
            if let Some(cover) = std::env::var_os("ARCHR_OSD_CAPTURE_COVER") {
                v.cover = Some(Cover::test(sk::Pixmap::load_png(cover).unwrap()));
            }
            for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
                render(&v, &a, (w, h))
                    .save_png(
                        std::path::Path::new(&dir).join(format!("s24a-mini-player-{w}x{h}.png")),
                    )
                    .unwrap();
            }
        }
    }

    /// s35: Spotify's card has the official mark above the title and a
    /// square cover box (120, 176 on square screens) where the cover is
    /// fitted whole, never cut, with 8 px corners.
    #[test]
    fn spotify_card_shows_mark_and_cover_box() {
        let a = assets("pt_BR");
        let m = Mini::new(Some(spotify()));
        let mut v = view(&m, &status(), &a);
        assert!(v.spotify, "the Spotify look");
        assert!(!view(&Mini::new(Some(playing())), &status(), &a).spotify);
        assert_eq!((v.title.as_str(), v.artist.as_str()), ("Sina", "Djavan"));
        let mut red = sk::Pixmap::new(180, 180).unwrap();
        red.fill(sk::Color::from_rgba8(220, 20, 30, 255));
        let is_red = |p: sk::ColorU8| p.red() > 200 && p.green() < 40 && p.blue() < 60;
        for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
            let s = (w as f32 / 640.0).min(h as f32 / 480.0);
            let square = (w as f32) / (h as f32) < 1.2;
            let (cw, ch) = (576.0 * s, if square { 460.0 } else { 372.0 } * s);
            let (x0, y0) = (
                ((w as f32 - cw) / 2.0).round(),
                ((h as f32 - ch) / 2.0).round(),
            );
            let (ix, by) = (x0 + 12.0 * s, y0 + 56.0 * s);
            let side = if square { 176.0 } else { 120.0 } * s;
            v.cover = Some(Cover::test(red.clone()));
            let frame = render(&v, &a, (w, h));
            let at = |x: f32, y: f32| frame.pixel(x as u32, y as u32).unwrap().demultiply();
            for (fx, fy) in [(0.5, 0.5), (0.1, 0.5), (0.9, 0.9)] {
                let p = at(ix + side * fx, by + side * fy);
                assert!(is_red(p), "{w}x{h} in the box at {fx},{fy}: {p:?}");
            }
            // The box ends there: the column's right part stays the card.
            let p = at(ix + side + 20.0 * s, by + side / 2.0);
            assert!(!is_red(p), "{w}x{h} right of the box: {p:?}");
            // The mark: Spotify's logo in its green under the cover.
            let (top, logo_h) = (by + side + 5.0 * s, 20.0 * s);
            let mut green = 0;
            for y in top as u32..(top + logo_h) as u32 {
                for x in ix as u32..(ix + 80.0 * s) as u32 {
                    let p = frame.pixel(x, y).unwrap().demultiply();
                    if p.green() > 150 && p.red() < 120 && p.blue() < 160 {
                        green += 1;
                    }
                }
            }
            assert!(green as f32 > 120.0 * s * s, "{w}x{h}: mark {green} px");
            // A wide picture is fitted whole: bands above and below it.
            let mut wide = sk::Pixmap::new(180, 90).unwrap();
            wide.fill(sk::Color::from_rgba8(220, 20, 30, 255));
            v.cover = Some(Cover::test(wide));
            let frame = render(&v, &a, (w, h));
            let p = frame
                .pixel((ix + side / 2.0) as u32, (by + side * 0.1) as u32)
                .unwrap()
                .demultiply();
            assert!(!is_red(p), "{w}x{h}: the cover is never cut: {p:?}");
            let p = frame
                .pixel((ix + side * 0.05) as u32, (by + side / 2.0) as u32)
                .unwrap()
                .demultiply();
            assert!(is_red(p), "{w}x{h}: the whole width shows: {p:?}");
        }
        if let Some(dir) = std::env::var_os("ARCHR_OSD_CAPTURE_DIR") {
            capture_s35(std::path::Path::new(&dir));
        }
    }

    /// s35 as the mock-up draws it, for `ARCHR_OSD_CAPTURE_DIR`: the
    /// launcher's default theme, the Rádio and Casa panels registered, the
    /// Volume row lit and the mock-up's placeholder cover (`luz`).
    fn capture_s35(dir: &std::path::Path) {
        struct Tuya;
        impl PanelProvider for Tuya {
            fn rows(&self) -> &[MiniRow] {
                &[MiniRow::TuyaMenu]
            }
        }
        let mut a = assets("pt_BR");
        a.restyle(&crate::look::Look::parse(
            "[colors]\nsurface = \"#16161C\"\ntext = \"#F5F5F7\"\ntext_secondary = \"#EBEBF59E\"\n\
             muted = \"#8E8E93\"\naccent = \"#0A84FF\"\nsuccess = \"#30D158\"\n",
        ));
        let mut m = Mini::new(Some(spotify()));
        let (_radio_dir, path) = crate::radio_panel::tests::file(crate::radio_panel::tests::S24B);
        m.radio = RadioPanel::load(&path);
        m.register(Box::new(Tuya));
        m.row = 1;
        let mut v = view(&m, &status(), &a);
        v.times = Some(("2:11".into(), "-2:01".into(), 0.52));
        v.cover = Some(Cover::test(luz(240)));
        for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
            render(&v, &a, (w, h))
                .save_png(dir.join(format!("s35-spotify-mini-player-{w}x{h}.png")))
                .unwrap();
        }
    }

    /// The mock-up's `luz` cover: two soft lights on navy.
    fn luz(side: u32) -> sk::Pixmap {
        let mut p = sk::Pixmap::new(side, side).unwrap();
        p.fill(sk::Color::from_rgba8(0x0B, 0x13, 0x2B, 255));
        let f = side as f32;
        for (cx, cy, r, c) in [
            (0.28, 0.30, 0.60, [0x5B, 0xC0, 0xBE]),
            (0.78, 0.76, 0.70, [0xF7, 0xB8, 0x01]),
        ] {
            let shader = sk::RadialGradient::new(
                sk::Point::from_xy(cx * f, cy * f),
                sk::Point::from_xy(cx * f, cy * f),
                r * f * 0.7,
                vec![
                    sk::GradientStop::new(0.0, sk::Color::from_rgba8(c[0], c[1], c[2], 255)),
                    sk::GradientStop::new(1.0, sk::Color::from_rgba8(c[0], c[1], c[2], 0)),
                ],
                sk::SpreadMode::Pad,
                sk::Transform::identity(),
            )
            .unwrap();
            let paint = sk::Paint {
                shader,
                ..Default::default()
            };
            p.fill_rect(
                sk::Rect::from_xywh(0.0, 0.0, f, f).unwrap(),
                &paint,
                sk::Transform::identity(),
                None,
            );
        }
        p
    }

    /// Spotify's Repeat is the playlist (its context): the row reads
    /// "Playlist" and cycles Off, Playlist, Track.
    #[test]
    fn repeat_row_reads_playlist() {
        let a = assets("pt_BR");
        let mut m = Mini::new(Some(spotify()));
        let repeat = m.rows().iter().position(|&r| r == MiniRow::Repeat).unwrap();
        let shown = |m: &Mini| view(m, &status(), &a).rows[repeat].trail.clone();
        assert_eq!(shown(&m), Trail::Value("Playlist".into()));
        m.row = repeat;
        let set = |mode| MiniAction::Send(Command::SetRepeat { mode });
        assert_eq!(m.input(PadKey::Right), set(Repeat::One));
        assert_eq!(shown(&m), Trail::Value("Faixa".into()));
        assert_eq!(m.input(PadKey::Right), set(Repeat::Off));
        assert_eq!(shown(&m), Trail::Value("Desligado".into()));
        assert_eq!(m.input(PadKey::A), set(Repeat::All));
        assert_eq!(m.input(PadKey::Left), set(Repeat::Off));
        assert_eq!(m.input(PadKey::Left), set(Repeat::One));
        // Music keeps its own order and words.
        let mut music = Mini::new(Some(playing()));
        assert_eq!(
            view(&music, &status(), &a).rows[repeat].trail,
            Trail::Value("Fila".into())
        );
        music.row = repeat;
        assert_eq!(music.input(PadKey::Right), set(Repeat::Off));
        for language in ["en", "es", "de", "ru", "zh_CN", "pt_BR"] {
            let t = assets(language).tr("player.spotify.repeat_playlist", "", &[]);
            assert!(!t.is_empty(), "{language}: player.spotify.repeat_playlist");
        }
    }

    /// The rows send Spotify the same commands as music: the daemon routes
    /// them to Soloist.
    #[test]
    fn rows_route_to_daemon_unchanged() {
        let keys = [
            PadKey::A,
            PadKey::R2,
            PadKey::L2,
            PadKey::Down,
            PadKey::Right,
            PadKey::Left,
            PadKey::Left,
            PadKey::Down,
            PadKey::A,
            PadKey::Down,
            PadKey::A,
            PadKey::Right,
            PadKey::Down,
            PadKey::Down,
            PadKey::A,
        ];
        let run = |snapshot: Snapshot| {
            let mut m = Mini::new(Some(snapshot));
            keys.iter().map(|&k| m.input(k)).collect::<Vec<_>>()
        };
        let mut music = playing();
        music.repeat = Repeat::Off;
        let (spotify_actions, music_actions) = (run(spotify()), run(music));
        // Repeat is the one row whose cycle differs; the rest are equal.
        let same = |a: &[MiniAction]| {
            a.iter()
                .filter(|x| !matches!(x, MiniAction::Send(Command::SetRepeat { .. })))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(same(&spotify_actions), same(&music_actions));
        use Command::*;
        let sent: Vec<Command> = spotify_actions
            .into_iter()
            .filter_map(|a| match a {
                MiniAction::Send(c) => Some(c),
                _ => None,
            })
            .collect();
        assert_eq!(
            sent,
            [
                Toggle,
                Next,
                Prev,
                SetVolume { percent: 80 },
                SetVolume { percent: 70 },
                SetVolume { percent: 60 },
                Next,
                Prev,
                // Left/Right on a plain row change the track.
                Next,
                SetRepeat { mode: Repeat::One },
            ]
        );
        // Through the controller: the daemon gets them as they are.
        let mut r = rig();
        *r.link.state.borrow_mut() = spotify();
        let now = Instant::now();
        open(&mut r, now);
        r.ctl.handle(&[PadKey::R2, PadKey::L2, PadKey::A], now);
        let to_daemon: Vec<Command> = r
            .link
            .sent
            .borrow()
            .iter()
            // The one TuyaList is the card's, asked once at open.
            .filter(|c| !matches!(c, GetState | TuyaList { .. }))
            .cloned()
            .collect();
        assert_eq!(to_daemon, [Next, Prev, Toggle]);
    }

    /// Spotify's cover comes from its server: `archr-player --thumb-url`,
    /// keyed by the track, at the card's size.
    #[test]
    fn the_card_asks_spotify_for_the_cover() {
        let _serial = crate::cover::tests::serial();
        let d = crate::cover::tests::dir("mini-spotify-cover");
        crate::cover::tests::png(&d.join("red.png"), 180, 180);
        let thumbs = Thumbs::new(
            crate::cover::tests::helper(&d, Some(&d.join("red.png"))),
            &d,
        );
        let mut r = rig();
        *r.link.state.borrow_mut() = spotify();
        r.ctl = r.ctl.with_thumbs(thumbs);
        r.ctl.set_cover_side(180);
        open(&mut r, Instant::now());
        let a = assets("pt_BR");
        let end = Instant::now() + Duration::from_secs(5);
        let shown = |r: &Rig| view(r.ctl.mini.as_ref().unwrap(), &status(), &a).cover;
        while shown(&r).is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            r.ctl.tick(Instant::now());
            r.ctl.last_input = Instant::now();
        }
        assert!(shown(&r).is_some(), "the cover arrived");
        let calls = std::fs::read_to_string(d.join("calls")).unwrap();
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [format!(
                "--thumb-url https://i.scdn.co/image/fixture-luz --side 180 --out {}",
                d.join(format!("archr-osd-cover-{}.png", std::process::id()))
                    .display()
            )]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Archer Player's `preferences.json` with `body` in a temp dir.
    fn switch_file(body: Option<&str>) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        if let Some(body) = body {
            std::fs::write(&path, body).unwrap();
        }
        (dir, path)
    }

    #[test]
    fn l3r3_does_nothing_when_switch_off() {
        let (_dir, path) = switch_file(Some(
            "{\n  \"home_inverted\": false,\n  \"mini_player\": false\n}\n",
        ));
        assert!(!mini_enabled(&path));
        let mut r = rig();
        r.ctl.set_switch(path.clone());
        let t0 = Instant::now();
        r.ctl.handle(&[PadKey::L3R3], t0);
        assert!(!r.ctl.is_open(), "the switch is off");
        assert!(r.log.borrow().is_empty(), "no grab: the game keeps its pad");
        // Turned on in Options › Geral: the next chord opens it, no restart.
        std::fs::write(&path, "{\"mini_player\": true}").unwrap();
        r.ctl.handle(&[PadKey::L3R3], t0);
        assert!(r.ctl.is_open());
        assert_eq!(*r.log.borrow(), ["pad0 grab"]);
    }

    #[test]
    fn missing_switch_file_means_on() {
        let (_dir, missing) = switch_file(None);
        assert!(mini_enabled(&missing), "no file: on (owner's decision 4)");
        for body in [
            "",
            "{",
            "not json",
            "[]",
            "{\"mini_player\": \"no\"}",
            "{\"other\": 1}",
        ] {
            let (_dir, path) = switch_file(Some(body));
            assert!(mini_enabled(&path), "{body:?} reads as on");
        }
        let (_dir, path) = switch_file(Some(&format!(
            "{{\"mini_player\": false, \"pad\": \"{}\"}}",
            "x".repeat(200 * 1024)
        )));
        assert!(mini_enabled(&path), "a file too big is not Archer Player's");
        assert_eq!(SWITCH_FILE, "/storage/.config/arch-player/preferences.json");
        // The controller opens with no file at all.
        let mut r = rig();
        r.ctl.set_switch(missing);
        r.ctl.handle(&[PadKey::L3R3], Instant::now());
        assert!(r.ctl.is_open());
    }

    #[test]
    fn flag_suppresses_l3r3() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!mini_suppressed(dir.path()));
        // The flag the start script touches for "sem Mini-Player".
        std::fs::write(dir.path().join(MINI_OFF_FILE), "").unwrap();
        assert!(mini_suppressed(dir.path()));
        assert_eq!(MINI_OFF_FILE, "archer-player-mini-off");
        let mut r = rig();
        r.ctl.set_runtime(dir.path().to_path_buf());
        r.ctl.handle(&[PadKey::L3R3], Instant::now());
        assert!(
            !r.ctl.is_open(),
            "the flag is up: the chord stays the game's"
        );
        assert!(r.log.borrow().is_empty(), "no grab");
        // The program ended and the script took the flag away: no restart.
        std::fs::remove_file(dir.path().join(MINI_OFF_FILE)).unwrap();
        r.ctl.handle(&[PadKey::L3R3], Instant::now());
        assert!(r.ctl.is_open());
        // A folder of that name is not the flag.
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir(other.path().join(MINI_OFF_FILE)).unwrap();
        assert!(!mini_suppressed(other.path()));
    }

    /// The daemon's refusals reach the card in its language ("end of
    /// queue" showed in English on Next at the last track, on the .10).
    #[test]
    fn daemon_refusals_show_in_the_card_language() {
        for language in ["pt_BR", "en", "es", "de", "ru", "zh_CN"] {
            let a = assets(language);
            for (error, key) in [
                ("end of queue", "player.mini.end_of_queue"),
                ("start of queue", "player.mini.start_of_queue"),
                ("nothing loaded", "player.mini.idle"),
                ("spotify: not ready", "player.mini.failed"),
            ] {
                let mut m = Mini::new(Some(playing()));
                m.toast = Some((error.into(), Instant::now()));
                let shown = view(&m, &status(), &a).toast.unwrap();
                let want = a.tr(key, "", &[]);
                assert!(!want.is_empty(), "{language}: {key} missing");
                assert_eq!(shown, want, "{language}: {error}");
            }
        }
    }

    /// Over a RetroArch that opens its menu on L3+R3 and takes network
    /// commands, the OSD toggles that menu back once, after the chord (the
    /// game under the card, not RetroArch's menu); over one that does not
    /// open it, nothing is sent.
    #[test]
    fn retroarch_menu_opened_by_the_chord_is_toggled_back() {
        use crate::retroarch::MenuCombo;
        let sent = Rc::new(RefCell::new(Vec::new()));
        let mut r = rig();
        let s = sent.clone();
        r.ctl.set_retroarch(
            Box::new(|| Some(MenuCombo { port: Some(55355) })),
            Box::new(move |p| s.borrow_mut().push(p)),
        );
        let now = Instant::now();
        open(&mut r, now);
        r.ctl.tick(now + Duration::from_millis(50));
        assert!(sent.borrow().is_empty(), "not while RetroArch may see it");
        r.ctl.tick(now + crate::retroarch::AFTER);
        assert_eq!(*sent.borrow(), [55355]);
        r.ctl.tick(now + Duration::from_secs(2));
        r.ctl.close("test");
        assert_eq!(*sent.borrow(), [55355], "once");
        // Closed before the toggle was due: it goes at the close.
        sent.borrow_mut().clear();
        open(&mut r, now);
        r.ctl.close("test");
        assert_eq!(*sent.borrow(), [55355]);
        // No conflict, or commands off: nothing.
        for probe in [None, Some(MenuCombo { port: None })] {
            sent.borrow_mut().clear();
            let mut r = rig();
            let s = sent.clone();
            r.ctl.set_retroarch(
                Box::new(move || probe),
                Box::new(move |p| s.borrow_mut().push(p)),
            );
            open(&mut r, now);
            r.ctl.tick(now + Duration::from_secs(2));
            r.ctl.close("test");
            assert!(sent.borrow().is_empty());
        }
    }
}
