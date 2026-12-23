//! The fetch layer: every request the player makes goes through [`Net`],
//! always off the render thread (on [`Jobs`]' workers).
//!
//! [`Net::get`] keeps each answer in a disk cache bounded by bytes
//! ([`CACHE_BUDGET`], oldest out) and entries ([`CACHE_ENTRIES`]); a copy
//! younger than the asked TTL is used without the network, and when the
//! network fails a copy of any age comes back marked `stale` (F100). Cache
//! files are named by the SHA-256 of their URL: no URL is ever written to
//! disk or to the log (lists may carry tokens).
use archr_scraper::{Http, NetError, Response};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// The whole disk cache, in bytes; the oldest files go first.
pub const CACHE_BUDGET: u64 = 32 * 1024 * 1024;
/// The most files the disk cache keeps.
pub const CACHE_ENTRIES: usize = 512;
/// The longest one request may take before it counts as failed.
pub const TIMEOUT: Duration = Duration::from_secs(7);
/// Worker threads of one [`Jobs`].
pub const JOB_WORKERS: usize = 2;
/// Jobs that may wait for a worker; one more is refused.
pub const JOB_QUEUE: usize = 16;
/// Hosts remembered as failed (see [`Net::host_failed`]); the oldest
/// mark goes first.
pub const DOWN_HOSTS: usize = 32;
/// The cache's place under the player's data.
pub const CACHE_PATH: &str = "/storage/.config/arch-player/cache";

/// What every request says it is: `ArcherPlayer/<version> (ArcherOS)`.
pub fn user_agent() -> String {
    format!("ArcherPlayer/{} (ArcherOS)", archr_ui::VERSION)
}

/// Whether `url` is one a remote answer may point us at (article links,
/// thumbnails, videos, crests): http or https only, no credentials in it,
/// no spaces or control characters, and a host that is not `localhost`,
/// `*.local` or `*.internal` nor an address literal that is private,
/// loopback, link-local, CGNAT, unique-local or otherwise internal. Numeric
/// hosts that are not a plain dotted quad (`2130706433`, `0x7f.1`) are
/// refused: some resolvers read them as an address. The app's `Http`
/// vets what a name resolves to; this refuses what is wrong on its face.
pub fn public_url(url: &str) -> bool {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    if url.len() > 2048 || !url.bytes().all(|b| b.is_ascii_graphic()) {
        return false;
    }
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| {
            // The scheme is case-insensitive.
            let (scheme, rest) = url.split_once("://")?;
            (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
                .then_some(rest)
        })
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let Some((v6, after)) = inner.split_once(']') else {
            return false;
        };
        (
            v6,
            after.strip_prefix(':').or(after.is_empty().then_some("")),
        )
    } else {
        match authority.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, Some("")),
        }
    };
    let Some(port) = port else {
        return false;
    };
    if !port.bytes().all(|b| b.is_ascii_digit())
        || (!port.is_empty() && port.parse::<u16>().is_err())
    {
        return false;
    }
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    if authority.starts_with('[') {
        return match host.parse::<Ipv6Addr>() {
            Ok(ip) => !archr_scraper::internal_ip(IpAddr::V6(ip)),
            Err(_) => false,
        };
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".localdomain")
    {
        return false;
    }
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return false;
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return !archr_scraper::internal_ip(IpAddr::V4(ip));
    }
    // Numeric-looking and not a dotted quad: ambiguous, refused.
    let last = host.rsplit('.').next().unwrap_or("");
    if last.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
        return false;
    }
    true
}

/// An answer, fresh or from the cache.
#[derive(Debug)]
pub struct Fetched {
    pub body: Vec<u8>,
    /// The network failed and this is an older copy.
    pub stale: bool,
    /// How old the copy is (zero when just fetched).
    pub age: Duration,
}

/// The network with a disk cache in front of it.
pub struct Net {
    /// For URLs from remote data (directories, remote lists, logos,
    /// posters): the app's refuses internal addresses (`ANY_HOST`).
    http: Arc<dyn Http>,
    /// For URLs the user typed or put in their own files: may reach the
    /// LAN (`ANY_HOST_LAN`). The remote client unless one is given.
    user: Arc<dyn Http>,
    dir: PathBuf,
    budget: u64,
    timeout: Duration,
    /// One writer trims the cache at a time.
    trim: Mutex<()>,
    /// Hosts that failed lately, until when they are skipped.
    down: Mutex<HashMap<String, Instant>>,
}

/// No network at all: captures and tests that do not ask for one.
pub struct Offline;

impl Http for Offline {
    fn get(&self, _url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        Err(NetError::Failed)
    }
}

impl Net {
    pub fn new(http: Arc<dyn Http>, dir: PathBuf, budget: u64) -> Self {
        // Half-written files a power cut left behind.
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().ends_with(".part") {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        Net {
            user: Arc::clone(&http),
            http,
            dir,
            budget,
            timeout: TIMEOUT,
            trim: Mutex::new(()),
            down: Mutex::new(HashMap::new()),
        }
    }

    /// No network, no disk: for captures and screens' tests.
    pub fn offline() -> Self {
        Net::new(
            Arc::new(Offline),
            PathBuf::from("/nonexistent/arch-player-cache"),
            0,
        )
    }

    /// The client for the user's own URLs ([`Net::get_user`]), which may
    /// reach LAN servers. Never used for URLs that came from remote data.
    pub fn user_http(mut self, http: Arc<dyn Http>) -> Self {
        self.user = http;
        self
    }

    /// Another request time limit (tests).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// A cache hit younger than `ttl` → no network; else GET (`refresh`
    /// skips the cache); on failure a cached copy of any age comes back
    /// with `stale = true` (F100). Bodies over `limit` are refused.
    pub fn get(
        &self,
        url: &str,
        ttl: Duration,
        limit: u64,
        refresh: bool,
        cancel: &AtomicBool,
    ) -> Result<Fetched, NetError> {
        self.get_valid(url, ttl, limit, refresh, cancel, &|_| true)
    }

    /// As [`Net::get`], and an answer `valid` refuses (a captive portal's
    /// page where JSON was expected) counts as a failure: never cached,
    /// the older copy served instead.
    pub fn get_valid(
        &self,
        url: &str,
        ttl: Duration,
        limit: u64,
        refresh: bool,
        cancel: &AtomicBool,
        valid: &dyn Fn(&[u8]) -> bool,
    ) -> Result<Fetched, NetError> {
        self.through(&*self.http, url, ttl, limit, refresh, cancel, valid)
    }

    /// As [`Net::get`] for a URL the user typed or wrote in their own
    /// files (`/storage/roms/radios`, `/storage/roms/iptv`): LAN servers
    /// are allowed. Never for a URL read from remote data, even one found
    /// inside a user's list that was itself fetched.
    pub fn get_user(
        &self,
        url: &str,
        ttl: Duration,
        limit: u64,
        refresh: bool,
        cancel: &AtomicBool,
    ) -> Result<Fetched, NetError> {
        self.get_user_valid(url, ttl, limit, refresh, cancel, &|_| true)
    }

    /// As [`Net::get_user`], and an answer `valid` refuses (a captive
    /// portal's page where a list was expected) counts as a failure, as in
    /// [`Net::get_valid`].
    pub fn get_user_valid(
        &self,
        url: &str,
        ttl: Duration,
        limit: u64,
        refresh: bool,
        cancel: &AtomicBool,
        valid: &dyn Fn(&[u8]) -> bool,
    ) -> Result<Fetched, NetError> {
        self.through(&*self.user, url, ttl, limit, refresh, cancel, valid)
    }

    #[allow(clippy::too_many_arguments)]
    fn through(
        &self,
        http: &dyn Http,
        url: &str,
        ttl: Duration,
        limit: u64,
        refresh: bool,
        cancel: &AtomicBool,
        valid: &dyn Fn(&[u8]) -> bool,
    ) -> Result<Fetched, NetError> {
        let name = file_name(url);
        if !refresh {
            if let Some(hit) = self.read(&name, limit) {
                if hit.age < ttl && valid(&hit.body) {
                    return Ok(hit);
                }
            }
        }
        let error = match self.fetch(http, url, limit, cancel) {
            Ok(body) if valid(&body) => {
                self.store(&name, &body);
                return Ok(Fetched {
                    body,
                    stale: false,
                    age: Duration::ZERO,
                });
            }
            Ok(_) => NetError::Failed,
            Err(NetError::Cancelled) => return Err(NetError::Cancelled),
            Err(e) => e,
        };
        match self.read(&name, limit) {
            Some(copy) if valid(&copy.body) => Ok(Fetched {
                stale: true,
                ..copy
            }),
            _ => Err(error),
        }
    }

    /// One GET past the cache, nothing kept (a directory's click count).
    pub fn get_fresh(
        &self,
        url: &str,
        limit: u64,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, NetError> {
        self.fetch(&*self.http, url, limit, cancel)
    }

    /// Remembers that `host` failed: [`Net::host_down`] says so for `for_`.
    /// At most [`DOWN_HOSTS`] are kept.
    pub fn host_failed(&self, host: &str, for_: Duration) {
        let mut down = self.down.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        down.retain(|_, until| *until > now);
        while down.len() >= DOWN_HOSTS {
            let Some(first) = down.iter().min_by_key(|(_, u)| **u).map(|(h, _)| h.clone()) else {
                break;
            };
            down.remove(&first);
        }
        down.insert(host.to_owned(), now + for_);
    }

    /// `host` failed less than its skip time ago.
    pub fn host_down(&self, host: &str) -> bool {
        let down = self.down.lock().unwrap_or_else(|e| e.into_inner());
        down.get(host).is_some_and(|until| *until > Instant::now())
    }

    /// The cached copy of `url`, whatever its age, without the network (a
    /// screen shows it while the fresh one comes).
    pub fn cached(&self, url: &str, limit: u64) -> Option<Fetched> {
        self.read(&file_name(url), limit)
    }

    /// One GET, held to the time limit and to `limit` bytes.
    fn fetch(
        &self,
        http: &dyn Http,
        url: &str,
        limit: u64,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, NetError> {
        let stop = AtomicBool::new(false);
        let done = AtomicBool::new(false);
        let timed_out = AtomicBool::new(false);
        let answer = std::thread::scope(|s| {
            // Raises `stop` when the caller cancels or time is up.
            let watch = s.spawn(|| {
                let until = Instant::now() + self.timeout;
                while !done.load(SeqCst) {
                    if cancel.load(SeqCst) {
                        stop.store(true, SeqCst);
                        return;
                    }
                    if Instant::now() >= until {
                        timed_out.store(true, SeqCst);
                        stop.store(true, SeqCst);
                        return;
                    }
                    std::thread::park_timeout(Duration::from_millis(20));
                }
            });
            let answer = http.get(url, limit, &stop);
            done.store(true, SeqCst);
            watch.thread().unpark();
            answer
        });
        if cancel.load(SeqCst) {
            return Err(NetError::Cancelled);
        }
        if timed_out.load(SeqCst) {
            return Err(NetError::Timeout);
        }
        let response = answer?;
        if !(200..300).contains(&response.status) || response.body.len() as u64 > limit {
            return Err(NetError::Failed);
        }
        Ok(response.body)
    }

    pub(crate) fn read(&self, name: &str, limit: u64) -> Option<Fetched> {
        read_entry(&self.dir, name, limit)
    }

    /// Writes through a temporary file renamed over the entry, then trims
    /// the cache to its bounds. A failure only costs the copy.
    pub(crate) fn store(&self, name: &str, body: &[u8]) {
        if body.len() as u64 > self.budget {
            return;
        }
        let _one = self.trim.lock().unwrap_or_else(|e| e.into_inner());
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let part = self.dir.join(format!("{name}.part"));
        let written = File::create(&part)
            .and_then(|mut f| f.write_all(body))
            .and_then(|()| fs::rename(&part, self.dir.join(name)));
        if let Err(e) = written {
            let _ = fs::remove_file(&part);
            log::warn!("Archer Player: cache write: {e}");
            return;
        }
        self.trim_to_bounds();
    }

    fn trim_to_bounds(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter(|e| is_entry(&e.file_name().to_string_lossy()))
            .filter_map(|e| {
                let m = e.metadata().ok().filter(|m| m.is_file())?;
                Some((m.modified().ok()?, m.len(), e.path()))
            })
            .collect();
        files.sort_by_key(|f| f.0);
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        let mut count = files.len();
        for (_, len, path) in files {
            if total <= self.budget && count <= CACHE_ENTRIES {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total -= len;
                count -= 1;
            }
        }
    }
}

/// The copy of `url` the cache in `dir` holds, whatever its age, read
/// without a [`Net`] (which tidies the folder when made): for a process
/// that only looks, as `archr-player --now`.
pub fn cached_in(dir: &Path, url: &str, limit: u64) -> Option<Fetched> {
    read_entry(dir, &file_name(url), limit)
}

fn read_entry(dir: &Path, name: &str, limit: u64) -> Option<Fetched> {
    let file = File::open(dir.join(name)).ok()?;
    let modified = file.metadata().ok()?.modified().ok()?;
    let body = archr_io::read_bounded(&file, limit).ok()?;
    Some(Fetched {
        body,
        stale: false,
        age: SystemTime::now()
            .duration_since(modified)
            .unwrap_or_default(),
    })
}

pub(crate) fn file_name(url: &str) -> String {
    let digest = Sha256::digest(url.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Only the cache's own files count (64 hex digits).
fn is_entry(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

type Work<T> = Box<dyn FnOnce() -> T + Send>;

struct Queue<T> {
    jobs: VecDeque<(u64, u64, Work<T>)>,
    running: usize,
    closed: bool,
}

struct Shared<T> {
    queue: Mutex<Queue<T>>,
    signal: Condvar,
}

/// Background work for a screen: [`JOB_WORKERS`] threads, at most
/// [`JOB_QUEUE`] jobs waiting. Results are taken with [`Jobs::poll`], once
/// a frame, on the render thread.
pub struct Jobs<T> {
    shared: Arc<Shared<T>>,
    results: Receiver<(u64, u64, T)>,
    generation: Arc<AtomicU64>,
    token: Mutex<Arc<AtomicBool>>,
}

impl<T: Send + 'static> Default for Jobs<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Send + 'static> Jobs<T> {
    pub fn new() -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                jobs: VecDeque::new(),
                running: 0,
                closed: false,
            }),
            signal: Condvar::new(),
        });
        // Room for every job that can be in flight: a worker never blocks
        // on a full channel unless results go unread.
        let (done, results) = mpsc::sync_channel(JOB_QUEUE + JOB_WORKERS);
        for i in 0..JOB_WORKERS {
            let shared = Arc::clone(&shared);
            let done = done.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("net-{i}"))
                .spawn(move || worker(&shared, &done));
            if let Err(e) = spawned {
                log::warn!("Archer Player: net thread: {e}");
            }
        }
        Jobs {
            shared,
            results,
            generation: Arc::new(AtomicU64::new(0)),
            token: Mutex::new(Arc::new(AtomicBool::new(false))),
        }
    }

    /// Queues `f` under `key`. False, and `f` dropped, when
    /// [`JOB_QUEUE`] jobs already wait.
    pub fn spawn(&self, key: u64, f: impl FnOnce() -> T + Send + 'static) -> bool {
        let mut q = self.lock();
        if q.jobs.len() >= JOB_QUEUE {
            drop(q);
            log::warn!("Archer Player: net queue full, job {key:x} dropped");
            return false;
        }
        q.jobs
            .push_back((key, self.generation.load(SeqCst), Box::new(f)));
        drop(q);
        self.shared.signal.notify_one();
        true
    }

    /// Finished jobs since the last call, with their keys.
    pub fn poll(&self) -> Vec<(u64, T)> {
        let generation = self.generation.load(SeqCst);
        self.results
            .try_iter()
            .filter(|(_, g, _)| *g == generation)
            .map(|(k, _, v)| (k, v))
            .collect()
    }

    /// Drops every waiting job, raises the cancel token running jobs were
    /// given (see [`Jobs::token`]) and ignores their results.
    pub fn cancel_all(&self) {
        self.generation.fetch_add(1, SeqCst);
        self.lock().jobs.clear();
        let mut token = self.token.lock().unwrap_or_else(|e| e.into_inner());
        token.store(true, SeqCst);
        *token = Arc::new(AtomicBool::new(false));
    }

    /// The cancel flag for jobs queued now (pass it to [`Net::get`]).
    pub fn token(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.token.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// [`Jobs::spawn`] would take a job now (fewer than [`JOB_QUEUE`]
    /// wait). Exact for a caller that is the only one spawning here: the
    /// workers only ever shorten the queue.
    pub fn has_room(&self) -> bool {
        self.lock().jobs.len() < JOB_QUEUE
    }

    /// Nothing waits or runs (results may still be unread).
    pub fn idle(&self) -> bool {
        let q = self.lock();
        q.jobs.is_empty() && q.running == 0
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Queue<T>> {
        self.shared.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<T> Drop for Jobs<T> {
    /// The workers end after their current job.
    fn drop(&mut self) {
        let mut q = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.closed = true;
        q.jobs.clear();
        drop(q);
        self.shared.signal.notify_all();
        self.token
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .store(true, SeqCst);
    }
}

fn worker<T>(shared: &Shared<T>, done: &SyncSender<(u64, u64, T)>) {
    loop {
        let (key, generation, work) = {
            let mut q = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if q.closed {
                    return;
                }
                if let Some(job) = q.jobs.pop_front() {
                    q.running += 1;
                    break job;
                }
                q = shared.signal.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let value = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        let sent = match value {
            Ok(value) => done.send((key, generation, value)).is_ok(),
            Err(_) => {
                log::warn!("Archer Player: net job {key:x} panicked");
                true
            }
        };
        shared
            .queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .running -= 1;
        if !sent {
            return;
        }
    }
}
