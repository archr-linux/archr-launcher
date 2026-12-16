//! The daemon's Tuya worker: one thread owns the only [`Client`], so the
//! socket loop never waits for the network and two renewals never race.
//! Nothing runs until a client asks (`tuya_list`, `tuya_link_start`): no
//! polling with everything closed.

use super::api::{Client, Device, Set};
use super::login::{self, Session};
use super::*;
use archr_player_proto::{TuyaCategory, TuyaFail, TuyaInfo, TuyaRow, TuyaSet, TuyaState};
use archr_scraper::keyed::KeyedHttp;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

enum Job {
    /// The user code, the link's generation and its own cancel flag.
    Link(String, u64, Arc<AtomicBool>),
    List(bool),
    Set(String, TuyaSet),
    Forget,
    Stop,
}

struct Shared {
    info: Mutex<Option<TuyaInfo>>,
    version: AtomicU64,
    /// Written (a byte) at every change: wakes the socket loop's poll(2).
    wake_tx: UnixStream,
}

impl Shared {
    fn publish(&self, info: TuyaInfo) {
        *self.info.lock().unwrap_or_else(|e| e.into_inner()) = Some(info);
        self.version.fetch_add(1, Ordering::SeqCst);
        // A full pipe already says "something changed".
        let _ = (&self.wake_tx).write(&[1]);
    }

    fn state(&self) -> Option<TuyaState> {
        self.info
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|i| i.state.clone())
    }
}

pub struct Service {
    tx: Sender<Job>,
    shared: Arc<Shared>,
    wake_rx: UnixStream,
    /// The running (or last) link: its generation and its own cancel flag.
    /// A new link, a forget, cancels it and moves `generation` on; the
    /// old one leaves without touching the state.
    link: Mutex<(u64, Arc<AtomicBool>)>,
    generation: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    clock: Arc<Mutex<Arc<dyn Clock>>>,
    thread: Option<JoinHandle<()>>,
}

impl Service {
    /// Starts the worker. It reads `tuya_path` (a file, no network) and
    /// then waits for jobs.
    pub fn spawn(http: Arc<dyn KeyedHttp>, tuya_path: PathBuf, panel_path: PathBuf) -> Service {
        let (wake_tx, wake_rx) = UnixStream::pair().expect("socketpair");
        let _ = wake_tx.set_nonblocking(true);
        let _ = wake_rx.set_nonblocking(true);
        let shared = Arc::new(Shared {
            info: Mutex::new(None),
            version: AtomicU64::new(0),
            wake_tx,
        });
        let (tx, rx) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let clock: Arc<Mutex<Arc<dyn Clock>>> = Arc::new(Mutex::new(Arc::new(SystemClock)));
        let worker = Worker {
            http,
            tuya_path,
            panel_path,
            shared: shared.clone(),
            generation: generation.clone(),
            stop: stop.clone(),
            clock: clock.clone(),
            client: None,
            fetched: None,
        };
        let thread = std::thread::Builder::new()
            .name("tuya".into())
            .spawn(move || worker.run(rx))
            .ok();
        Service {
            tx,
            shared,
            wake_rx,
            link: Mutex::new((0, Arc::new(AtomicBool::new(false)))),
            generation,
            stop,
            clock,
            thread,
        }
    }

    /// Tests': the QR loop's time.
    pub fn with_clock(self, clock: Arc<dyn Clock>) -> Service {
        *self.clock.lock().unwrap_or_else(|e| e.into_inner()) = clock;
        self
    }

    /// What the snapshot carries; None until a client asked.
    pub fn info(&self) -> Option<TuyaInfo> {
        self.shared
            .info
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Changes at every publication.
    pub fn version(&self) -> u64 {
        self.shared.version.load(Ordering::SeqCst)
    }

    /// The fd the socket loop polls for readability.
    pub fn wake_fd(&self) -> RawFd {
        self.wake_rx.as_raw_fd()
    }

    /// Empties the wake pipe.
    pub fn drain_wake(&self) {
        let mut buf = [0u8; 64];
        while matches!((&self.wake_rx).read(&mut buf), Ok(n) if n > 0) {}
    }

    fn send(&self, job: Job) -> Result<(), String> {
        self.tx.send(job).map_err(|_| "tuya worker is gone".into())
    }

    fn linking(&self) -> bool {
        matches!(self.shared.state(), Some(TuyaState::Linking { .. }))
    }

    /// Ends the running link (if any) and returns the generation and the
    /// fresh cancel flag of the next one.
    fn supersede(&self) -> (u64, Arc<AtomicBool>) {
        let mut link = self.link.lock().unwrap_or_else(|e| e.into_inner());
        link.1.store(true, Ordering::SeqCst);
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        *link = (gen, Arc::new(AtomicBool::new(false)));
        (gen, link.1.clone())
    }

    pub fn link_start(&self, user_code: &str) -> Result<(), String> {
        if !valid_user_code(user_code) {
            return Err("user code: 4 to 32 of letters, digits, _ and -".into());
        }
        let (gen, cancel) = self.supersede();
        self.send(Job::Link(user_code.to_owned(), gen, cancel))
    }

    /// The user's cancel: the running link ends and shows the state it
    /// came from.
    pub fn link_cancel(&self) -> Result<(), String> {
        self.link
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .store(true, Ordering::SeqCst);
        Ok(())
    }

    pub fn list(&self, refresh: bool) -> Result<(), String> {
        if self.linking() {
            return Ok(());
        }
        self.send(Job::List(refresh))
    }

    pub fn set(&self, device: &str, set: TuyaSet) -> Result<(), String> {
        if !valid_device_id(device) {
            return Err("device id: 6 to 64 of letters, digits, _ and -".into());
        }
        if self.linking() {
            return Ok(());
        }
        self.send(Job::Set(device.to_owned(), set))
    }

    pub fn forget(&self) -> Result<(), String> {
        self.supersede();
        self.send(Job::Forget)
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.supersede();
        let _ = self.tx.send(Job::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn set_of(s: TuyaSet) -> Set {
    match s {
        TuyaSet::Power { on } => Set::Power(on),
        TuyaSet::Bright { value } => Set::Bright(value),
        TuyaSet::ColorTemp { value } => Set::ColorTemp(value),
        TuyaSet::AcTemp { value } => Set::AcTemp(value),
        TuyaSet::Timer { secs } => Set::Timer(secs),
    }
}

fn fail_of(e: &TuyaError) -> TuyaFail {
    match e {
        TuyaError::BadUserCode => TuyaFail::BadUserCode,
        TuyaError::QrExpired => TuyaFail::QrExpired,
        TuyaError::Region => TuyaFail::Region,
        TuyaError::Network | TuyaError::Cancelled => TuyaFail::Network,
        TuyaError::Format => TuyaFail::Format,
        TuyaError::Api(_) | TuyaError::NotLinked | TuyaError::Revoked => TuyaFail::Api,
    }
}

/// The hidden ids of the panel file (`{"hidden":[...]}`); what is not an id
/// is dropped.
fn hidden_ids(p: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(p) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    v["hidden"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str())
                .filter(|s| valid_device_id(s))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn row_of(d: &Device, hidden: &[String]) -> TuyaRow {
    use super::api::Category;
    let category = match d.category {
        Category::Light => TuyaCategory::Light,
        Category::Plug => TuyaCategory::Plug,
        Category::Climate => TuyaCategory::Climate,
        Category::Sensor => TuyaCategory::Sensor,
        Category::Other => TuyaCategory::Other,
    };
    let state = match d.category {
        Category::Light => d
            .bright
            .filter(|_| d.on == Some(true))
            .map(|b| format!("{}%", b / 10)),
        Category::Climate => d
            .ac_now
            .map(|t| format!("{t} °C"))
            .or_else(|| d.ac_set.map(|t| format!("{t} °C"))),
        Category::Sensor => d.sensor.clone(),
        _ => None,
    };
    TuyaRow {
        id: d.id.clone(),
        name: d.name.clone(),
        room: d.room.clone(),
        category,
        online: d.online,
        on: d.on,
        bright: d.bright,
        color_temp: d.color_temp,
        ac_set: d.ac_set,
        countdown: d.countdown,
        hidden: hidden.contains(&d.id),
        state: state.unwrap_or_default(),
    }
}

struct Worker {
    http: Arc<dyn KeyedHttp>,
    tuya_path: PathBuf,
    panel_path: PathBuf,
    shared: Arc<Shared>,
    generation: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    clock: Arc<Mutex<Arc<dyn Clock>>>,
    client: Option<Client>,
    /// When the list was last asked of Tuya.
    fetched: Option<Instant>,
}

impl Worker {
    fn run(mut self, rx: Receiver<Job>) {
        self.client = Client::load(self.tuya_path.clone(), self.http.clone());
        while let Ok(job) = rx.recv() {
            if self.stop.load(Ordering::SeqCst) {
                break;
            }
            match job {
                Job::Stop => break,
                Job::Link(code, gen, cancel) => self.link(&code, gen, &cancel),
                Job::List(refresh) => self.list(refresh),
                Job::Set(id, s) => self.set(&id, s),
                Job::Forget => self.forget(),
            }
        }
    }

    fn user_code(&self) -> String {
        self.client
            .as_ref()
            .map(|c| c.user_code().to_owned())
            .or_else(|| login::load_user_code(&self.tuya_path))
            .unwrap_or_default()
    }

    fn rows(&self) -> Vec<TuyaRow> {
        let hidden = hidden_ids(&self.panel_path);
        self.client
            .as_ref()
            .map(|c| c.cached().iter().map(|d| row_of(d, &hidden)).collect())
            .unwrap_or_default()
    }

    fn publish(&self, state: TuyaState) {
        self.shared.publish(TuyaInfo {
            state,
            user_code: self.user_code(),
            rows: self.rows(),
        });
    }

    fn publish_with_code(&self, state: TuyaState, code: &str) {
        self.shared.publish(TuyaInfo {
            state,
            user_code: code.to_owned(),
            rows: self.rows(),
        });
    }

    /// The session is gone (a refused renewal): the user code stays.
    fn revoked(&mut self) {
        let code = self.user_code();
        self.client = None;
        self.fetched = None;
        self.publish_with_code(TuyaState::NotLinked, &code);
    }

    fn after(&mut self, e: TuyaError) {
        match e {
            TuyaError::Revoked => self.revoked(),
            TuyaError::Cancelled => {}
            e => self.publish(TuyaState::Failed { error: fail_of(&e) }),
        }
    }

    fn fetch(&mut self) {
        if self.client.is_none() {
            self.publish(TuyaState::NotLinked);
            return;
        }
        self.publish(TuyaState::Loading);
        let result = self.client.as_mut().map(|c| c.devices(&self.stop));
        match result {
            Some(Ok(_)) => {
                self.fetched = Some(Instant::now());
                self.publish(TuyaState::Ready);
            }
            Some(Err(e)) => self.after(e),
            None => {}
        }
    }

    fn list(&mut self, refresh: bool) {
        if self.client.is_none() {
            self.publish(TuyaState::NotLinked);
            return;
        }
        let fresh = self.fetched.is_some_and(|t| t.elapsed() < LIST_TTL);
        let have = self.client.as_ref().is_some_and(|c| !c.cached().is_empty());
        if !refresh && fresh && have {
            self.publish(TuyaState::Ready);
            return;
        }
        self.fetch();
    }

    fn set(&mut self, id: &str, s: TuyaSet) {
        let Some(client) = self.client.as_mut() else {
            self.publish(TuyaState::NotLinked);
            return;
        };
        match client.set(id, set_of(s), &self.stop) {
            Ok(()) => self.publish(TuyaState::Ready),
            Err(e) => self.after(e),
        }
    }

    fn forget(&mut self) {
        if let Some(c) = self.client.take() {
            c.logout(&self.stop);
        }
        let _ = std::fs::remove_file(&self.tuya_path);
        self.fetched = None;
        self.shared.publish(TuyaInfo {
            state: TuyaState::NotLinked,
            user_code: String::new(),
            rows: Vec::new(),
        });
    }

    fn link(&mut self, code: &str, gen: u64, cancel: &AtomicBool) {
        let current = |w: &Worker| w.generation.load(Ordering::SeqCst) == gen;
        if !current(self) {
            // Superseded while it waited its turn.
            return;
        }
        // The previous session, if any, stays on disk and in memory until
        // a new one replaces it; only the code changes.
        if let Err(e) = login::remember_user_code(&self.tuya_path, code) {
            log::warn!("tuya: user code not saved: {e}");
        }
        self.publish_with_code(TuyaState::Loading, code);
        let clock = self.clock.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let shared = self.shared.clone();
        let generation = self.generation.clone();
        let rows = self.rows();
        let code_owned = code.to_owned();
        let result = login::link(&*self.http, code, cancel, &*clock, &mut |qr: &login::Qr| {
            if generation.load(Ordering::SeqCst) != gen {
                return;
            }
            shared.publish(TuyaInfo {
                state: TuyaState::Linking {
                    qr: qr.content.clone(),
                },
                user_code: code_owned.clone(),
                rows: rows.clone(),
            });
        });
        if !current(self) {
            // A newer link or a forget took over: this one says nothing.
            return;
        }
        match result {
            Ok(session) => self.linked(session),
            Err(TuyaError::Cancelled) => {
                let state = if self.client.is_some() {
                    TuyaState::Ready
                } else {
                    TuyaState::NotLinked
                };
                self.publish_with_code(state, code);
            }
            Err(e) => self.publish_with_code(TuyaState::Failed { error: fail_of(&e) }, code),
        }
    }

    fn linked(&mut self, session: Session) {
        if let Err(e) = session.save(&self.tuya_path) {
            log::warn!("tuya: session not saved: {e}");
        }
        self.client = Some(Client::new(
            session,
            self.http.clone(),
            self.tuya_path.clone(),
        ));
        self.fetch();
    }
}
