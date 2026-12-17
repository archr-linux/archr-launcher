//! The app's link to archr-playerd: one command connection (the one that
//! starts what plays, so the daemon stops video when the app goes) and an
//! events thread that subscribes, hands events over a channel and, while
//! the daemon is away, tries again every 2 s. Nothing here panics when the
//! daemon is missing; `connected()` is false and the screens say so.
use archr_player_proto::{Client, Command, Event, Item, Kind, Reply, Snapshot};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

/// This app's version; a daemon of another one (`Snapshot::daemon`, None
/// from daemons before 0.17.24) is the old one an update left running.
pub const OWN_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The daemon in `snap` is another version than `own` and nothing of it
/// is in use (nothing plays; nothing is open, not even paused or a radio
/// waiting for the network): it may be restarted now without cutting
/// anything.
pub fn needs_restart(own: &str, snap: &Snapshot) -> bool {
    let in_use = snap.playing
        || snap.reconnect.is_some()
        || (snap.item.is_some() && !snap.stopped && snap.kind != Some(Kind::Spotify));
    snap.daemon.as_deref() != Some(own) && !in_use
}

/// Asks systemd to restart the daemon (the app runs as root on the
/// console); the events thread reconnects by itself within `RETRY`.
pub fn restart_daemon() {
    match std::process::Command::new("systemctl")
        .args(["restart", "--no-block", "archr-playerd"])
        .status()
    {
        Ok(s) if s.success() => log::info!("Archer Player: restarting the older archr-playerd"),
        Ok(s) => log::warn!("Archer Player: systemctl restart archr-playerd: {s}"),
        Err(e) => log::warn!("Archer Player: systemctl: {e}"),
    }
}

/// Between two attempts to reach the daemon.
pub const RETRY: Duration = Duration::from_secs(2);

/// Called from the events thread when something arrived (wakes the loop).
pub type Waker = Box<dyn Fn() + Send>;

enum Msg {
    Event(Box<Event>),
    Down,
}

pub struct DaemonLink {
    cmd: Option<Client>,
    rx: Option<Receiver<Msg>>,
    connected: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    state: Option<Snapshot>,
    /// The queue as the daemon last announced it (`Event::Queue`).
    queue: Vec<Item>,
    /// Bumped on every queue announced.
    queue_rev: u64,
    error: Option<String>,
    /// `Event::Ended` arrived and was not taken yet.
    ended: bool,
    /// Commands kept instead of sent ([`DaemonLink::recording`]).
    log: Option<Vec<Command>>,
    /// The restart of an older daemon was asked (once per app run).
    restart_asked: bool,
}

impl DaemonLink {
    pub fn start() -> Self {
        Self::start_with(None)
    }

    /// `start`, calling `waker` whenever an event or a change of link arrives.
    pub fn start_with(waker: Option<Waker>) -> Self {
        let (tx, rx) = mpsc::channel();
        let connected = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (up, halt) = (connected.clone(), stop.clone());
        let spawned = std::thread::Builder::new()
            .name("playerd-events".into())
            .spawn(move || events(tx, up, halt, waker));
        if let Err(e) = spawned {
            log::warn!("Archer Player: cannot start the daemon link: {e}");
        }
        DaemonLink {
            cmd: None,
            rx: Some(rx),
            connected,
            stop,
            state: None,
            queue: Vec::new(),
            queue_rev: 0,
            error: None,
            ended: false,
            log: None,
            restart_asked: false,
        }
    }

    /// A link that never connects (captures, tests).
    pub fn offline() -> Self {
        DaemonLink {
            cmd: None,
            rx: None,
            connected: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(true)),
            state: None,
            queue: Vec::new(),
            queue_rev: 0,
            error: None,
            ended: false,
            log: None,
            restart_asked: false,
        }
    }

    /// A link that reads as connected and keeps every command instead of
    /// sending it ([`DaemonLink::sent`]). For tests.
    pub fn recording() -> Self {
        let mut link = Self::offline();
        link.connected.store(true, Ordering::Release);
        link.log = Some(Vec::new());
        link
    }

    /// What a recording link was asked to send, in order.
    pub fn sent(&self) -> &[Command] {
        self.log.as_deref().unwrap_or(&[])
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    /// Sends one command and waits for its reply (at most the client's
    /// 500 ms timeout). The daemon away or refusing it is an Err.
    pub fn send(&mut self, cmd: Command) -> Result<(), String> {
        if let Some(log) = self.log.as_mut() {
            log.push(cmd);
            return Ok(());
        }
        if self.cmd.is_none() {
            if !self.connected() {
                return Err("archr-playerd is not running".into());
            }
            self.cmd = Some(Client::connect().map_err(|e| e.to_string())?);
        }
        let client = self.cmd.as_mut().expect("connected above");
        match client.call(cmd) {
            Ok(Reply::Ok { .. } | Reply::State { .. }) => Ok(()),
            Ok(Reply::Err { error, .. }) => Err(error),
            Err(error) => {
                self.cmd = None;
                Err(error)
            }
        }
    }

    /// Takes what the events thread received; the new state when it changed.
    pub fn drain(&mut self) -> Option<Snapshot> {
        let rx = self.rx.take()?;
        let mut changed = false;
        let mut alive = true;
        loop {
            match rx.try_recv() {
                Ok(Msg::Event(event)) => changed |= self.apply(*event),
                Ok(Msg::Down) => {
                    self.state = None;
                    self.queue.clear();
                    self.queue_rev += 1;
                    self.cmd = None;
                    self.ended = false;
                    changed = false;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    alive = false;
                    break;
                }
            }
        }
        if alive {
            self.rx = Some(rx);
        }
        if changed {
            self.state.clone()
        } else {
            None
        }
    }

    /// The daemon's state as last heard (None while away).
    pub fn state(&self) -> Option<&Snapshot> {
        self.state.as_ref()
    }

    /// The queue as last announced (empty while away or before the first
    /// announcement).
    pub fn queue(&self) -> &[Item] {
        &self.queue
    }

    /// Changes on every queue announced: a screen compares it to know its
    /// list is stale.
    pub fn queue_rev(&self) -> u64 {
        self.queue_rev
    }

    /// Takes `event` as if the daemon had sent it; true when the state
    /// changed. The events thread's path, open to tests and captures.
    pub fn feed(&mut self, event: Event) -> bool {
        self.apply(event)
    }

    /// The daemon said nothing is left to play (`Event::Ended`), once.
    pub fn take_ended(&mut self) -> bool {
        std::mem::take(&mut self.ended)
    }

    /// True once, when the daemon heard is another version than this app
    /// and idle ([`needs_restart`]): the caller restarts it
    /// ([`restart_daemon`]). Never again in this run, whatever comes back.
    pub fn take_restart(&mut self) -> bool {
        if self.restart_asked {
            return false;
        }
        let due = self
            .state
            .as_ref()
            .is_some_and(|s| needs_restart(OWN_VERSION, s));
        self.restart_asked = due;
        due
    }

    /// The last error event (a file that would not play), once.
    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    fn apply(&mut self, event: Event) -> bool {
        match event {
            Event::State(snapshot) => {
                let changed = self.state.as_ref() != Some(&snapshot);
                self.state = Some(snapshot);
                changed
            }
            Event::Position { pos, dur } => match self.state.as_mut() {
                Some(s) if s.pos != pos || s.dur != dur => {
                    s.pos = pos;
                    s.dur = dur;
                    true
                }
                _ => false,
            },
            Event::Queue { items, index } => {
                let changed = match self.state.as_mut() {
                    Some(s) => {
                        s.queue_len = items.len();
                        s.index = index;
                        s.item = items.get(index).cloned();
                        true
                    }
                    None => false,
                };
                self.queue = items;
                self.queue_rev += 1;
                changed
            }
            Event::Ended => {
                self.ended = true;
                false
            }
            Event::Error { message } => {
                self.error = Some(message);
                false
            }
        }
    }
}

impl Drop for DaemonLink {
    fn drop(&mut self) {
        // The thread may sit in a blocking read; it ends with the process.
        self.stop.store(true, Ordering::Release);
    }
}

fn events(
    tx: mpsc::Sender<Msg>,
    connected: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    waker: Option<Waker>,
) {
    let wake = || {
        if let Some(w) = &waker {
            w();
        }
    };
    while !stop.load(Ordering::Acquire) {
        if let Some(stream) = Client::connect().ok().and_then(|c| c.subscribe().ok()) {
            connected.store(true, Ordering::Release);
            // Subscribing brings changes only: ask for the state once.
            if let Ok(Reply::State { state, .. }) = Client::connect()
                .map_err(|e| e.to_string())
                .and_then(|mut c| c.call(Command::GetState))
            {
                let loaded = state.item.is_some();
                if tx.send(Msg::Event(Box::new(Event::State(state)))).is_err() {
                    return;
                }
                // Nor does it bring the queue: an empty QueueAdd changes
                // nothing and makes the daemon announce it.
                if loaded {
                    let _ = Client::connect()
                        .map_err(|e| e.to_string())
                        .and_then(|mut c| c.call(Command::QueueAdd { items: Vec::new() }));
                }
            }
            wake();
            for event in stream {
                if tx.send(Msg::Event(Box::new(event))).is_err() {
                    return;
                }
                wake();
            }
            connected.store(false, Ordering::Release);
            if tx.send(Msg::Down).is_err() {
                return;
            }
            wake();
        }
        // Wait RETRY, looking at `stop` now and then.
        for _ in 0..20 {
            if stop.load(Ordering::Acquire) {
                return;
            }
            std::thread::sleep(RETRY / 20);
        }
    }
}
