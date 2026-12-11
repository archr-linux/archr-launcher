//! What the library screens (S33a-S33c) read: the user's playlists, liked
//! songs, a playlist's tracks and the last search, fetched from the Web
//! API by one worker thread ([`webapi::Session`], so token refreshes never
//! race and a 429's wait holds for every call) and kept in memory for the
//! app's session, bounded: [`MAX_LISTS`] playlists' tracks, one search.
//! The screens ask (`playlists()` ...), draw what is there and poll
//! [`Web::generation`] for news; nothing here blocks the render thread.
use super::webapi::{self, Api, ApiError, Endpoints, Hit, Playlist, Session, Track};
use archr_scraper::NetError;
use std::collections::VecDeque;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Playlists whose tracks stay in memory (the oldest asked goes first).
pub const MAX_LISTS: usize = 8;

/// One list's state.
#[derive(Clone, Debug, PartialEq)]
pub enum Load<T> {
    Idle,
    Loading,
    Ready(Arc<T>),
    Failed(ApiError),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&Arc<T>> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }
    pub fn failed(&self) -> Option<ApiError> {
        match self {
            Load::Failed(e) => Some(*e),
            _ => None,
        }
    }
}

#[derive(Default)]
struct State {
    playlists: Option<Load<Vec<Playlist>>>,
    liked: Option<Load<Vec<Track>>>,
    liked_total: Option<u32>,
    /// The count was asked (S33a).
    counted: bool,
    /// A playlist's id and its tracks, newest asked last.
    lists: VecDeque<(String, Load<Vec<Track>>)>,
    search: Option<(String, Load<Vec<Hit>>)>,
    /// Bumped on every change the screens draw.
    generation: u64,
    /// Bumped by [`Web::reload`]: the worker opens the link again.
    epoch: u64,
    /// Jobs sent and not done.
    busy: usize,
}

enum Job {
    Playlists,
    LikedCount,
    Liked,
    Tracks(String),
    Search(String),
}

struct Shared {
    state: Mutex<State>,
    idle: Condvar,
}

/// The library's state and its worker (cloned into every screen's `Cx`).
#[derive(Clone)]
pub struct Web {
    api: Arc<dyn Api>,
    ep: Endpoints,
    shared: Arc<Shared>,
    jobs: Arc<Mutex<Option<(PathBuf, Sender<(Job, u64)>)>>>,
}

impl fmt::Debug for Web {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("spotify::Web")
    }
}

/// Answers every request with a network failure (tests' default).
struct Offline;

impl Api for Offline {
    fn send(&self, _: &webapi::Req) -> Result<webapi::Resp, NetError> {
        Err(NetError::Failed)
    }
}

impl Web {
    pub fn new(api: Arc<dyn Api>, ep: Endpoints) -> Self {
        Web {
            api,
            ep,
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                idle: Condvar::new(),
            }),
            jobs: Arc::new(Mutex::new(None)),
        }
    }

    /// The console's: the system curl to Spotify and arch-r.io.
    pub fn system(tmp: PathBuf) -> Self {
        Self::new(
            Arc::new(webapi::CurlApi::spotify(tmp)),
            Endpoints::spotify(),
        )
    }

    /// Nothing reachable.
    pub fn offline() -> Self {
        Self::new(Arc::new(Offline), Endpoints::spotify())
    }

    pub fn api(&self) -> Arc<dyn Api> {
        Arc::clone(&self.api)
    }

    pub fn endpoints(&self) -> &Endpoints {
        &self.ep
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.shared.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes whenever something the screens show changed.
    pub fn generation(&self) -> u64 {
        self.state().generation
    }

    /// Jobs are running or waiting.
    pub fn busy(&self) -> bool {
        self.state().busy > 0
    }

    /// Waits until no job is left (captures, tests), at most `limit`.
    pub fn settle(&self, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        let mut s = self.state();
        while s.busy > 0 {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            s = self
                .shared
                .idle
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }

    /// Everything fetched is dropped (linked again, unlinked, Spotify
    /// forgotten): the next asks fetch anew with the new login.
    pub fn reload(&self) {
        let mut s = self.state();
        let epoch = s.epoch + 1;
        let busy = s.busy;
        *s = State {
            epoch,
            busy,
            generation: s.generation + 1,
            ..State::default()
        };
    }

    /// Failed lists are asked again at the next look (S33a opened anew,
    /// "Tentar de novo").
    pub fn retry(&self) {
        let mut s = self.state();
        if matches!(s.playlists, Some(Load::Failed(_))) {
            s.playlists = None;
        }
        if matches!(s.liked, Some(Load::Failed(_))) {
            s.liked = None;
        }
        s.lists.retain(|(_, l)| !matches!(l, Load::Failed(_)));
        if matches!(s.search, Some((_, Load::Failed(_)))) {
            s.search = None;
        }
        s.generation += 1;
    }

    fn send(&self, root: &Path, job: Job, s: &mut State) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.as_ref().is_none_or(|(r, _)| r != root) {
            *jobs = self.spawn(root.to_path_buf());
        }
        match jobs.as_ref().map(|(_, tx)| tx.send((job, s.epoch))) {
            Some(Ok(())) => s.busy += 1,
            _ => {
                *jobs = None;
                log::warn!("spotify library: the worker is gone");
            }
        }
    }

    fn spawn(&self, root: PathBuf) -> Option<(PathBuf, Sender<(Job, u64)>)> {
        let (tx, rx) = mpsc::channel::<(Job, u64)>();
        let shared = Arc::clone(&self.shared);
        let (api, ep) = (Arc::clone(&self.api), self.ep.clone());
        let at = root.clone();
        let spawned = std::thread::Builder::new()
            .name("spotify-web".into())
            .spawn(move || {
                let mut session: Option<(u64, Session)> = None;
                while let Ok((job, epoch)) = rx.recv() {
                    if session.as_ref().is_none_or(|(e, _)| *e != epoch) {
                        session =
                            Session::open(&at, Arc::clone(&api), ep.clone()).map(|s| (epoch, s));
                    }
                    let out = match session.as_mut() {
                        Some((_, s)) => run(s, &job),
                        None => Done::Failed(ApiError::Relink),
                    };
                    if matches!(out, Done::Failed(ApiError::Relink)) {
                        session = None;
                    }
                    let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    st.busy = st.busy.saturating_sub(1);
                    if st.epoch == epoch {
                        store(&mut st, job, out);
                        st.generation += 1;
                    }
                    drop(st);
                    shared.idle.notify_all();
                }
            });
        match spawned {
            Ok(_) => Some((root, tx)),
            Err(e) => {
                log::warn!("spotify library: cannot start the worker: {e}");
                None
            }
        }
    }

    /// The playlists, asked when never asked (or asked again after
    /// [`Web::retry`]).
    pub fn playlists(&self, root: &Path) -> Load<Vec<Playlist>> {
        let mut s = self.state();
        if s.playlists.is_none() {
            s.playlists = Some(Load::Loading);
            self.send(root, Job::Playlists, &mut s);
        }
        s.playlists.clone().unwrap_or(Load::Idle)
    }

    /// How many liked songs (S33a's first row), asked once.
    pub fn liked_count(&self, root: &Path) -> Option<u32> {
        let mut s = self.state();
        if !s.counted && s.liked.is_none() {
            s.counted = true;
            self.send(root, Job::LikedCount, &mut s);
        }
        s.liked_total
    }

    /// The liked songs and how many Spotify counts.
    pub fn liked(&self, root: &Path) -> (Load<Vec<Track>>, Option<u32>) {
        let mut s = self.state();
        if s.liked.is_none() {
            s.liked = Some(Load::Loading);
            self.send(root, Job::Liked, &mut s);
        }
        (s.liked.clone().unwrap_or(Load::Idle), s.liked_total)
    }

    /// A playlist's tracks.
    pub fn tracks(&self, root: &Path, id: &str) -> Load<Vec<Track>> {
        let mut s = self.state();
        if let Some(at) = s.lists.iter().position(|(i, _)| i == id) {
            let entry = s.lists.remove(at).expect("found");
            let load = entry.1.clone();
            s.lists.push_back(entry);
            return load;
        }
        while s.lists.len() >= MAX_LISTS {
            s.lists.pop_front();
        }
        s.lists.push_back((id.to_owned(), Load::Loading));
        self.send(root, Job::Tracks(id.to_owned()), &mut s);
        Load::Loading
    }

    /// Searches `q` (START on S33c); the last search's results.
    pub fn search(&self, root: &Path, q: &str) {
        let mut s = self.state();
        s.search = Some((q.to_owned(), Load::Loading));
        s.generation += 1;
        self.send(root, Job::Search(q.to_owned()), &mut s);
    }

    /// The last search: its words and results.
    pub fn found(&self) -> Option<(String, Load<Vec<Hit>>)> {
        self.state().search.clone()
    }
}

enum Done {
    Playlists(Vec<Playlist>),
    Tracks(Vec<Track>, Option<u32>),
    Hits(Vec<Hit>),
    Count(u32),
    Failed(ApiError),
}

fn run(s: &mut Session, job: &Job) -> Done {
    let r = match job {
        Job::Playlists => s.playlists().map(Done::Playlists),
        Job::LikedCount => s.liked_count().map(|n| Done::Count(n)),
        Job::Liked => s.liked().map(|l| Done::Tracks(l, s.liked_total())),
        Job::Tracks(id) => s.playlist_tracks(id).map(|l| Done::Tracks(l, None)),
        Job::Search(q) => s.search(q).map(Done::Hits),
    };
    r.unwrap_or_else(Done::Failed)
}

fn store(s: &mut State, job: Job, out: Done) {
    match (job, out) {
        (Job::Playlists, Done::Playlists(l)) => s.playlists = Some(Load::Ready(Arc::new(l))),
        (Job::Playlists, Done::Failed(e)) => s.playlists = Some(Load::Failed(e)),
        (Job::Liked, Done::Tracks(l, total)) => {
            s.liked_total = total;
            s.liked = Some(Load::Ready(Arc::new(l)));
        }
        (Job::Liked, Done::Failed(e)) => s.liked = Some(Load::Failed(e)),
        (Job::LikedCount, Done::Count(n)) => s.liked_total = Some(n),
        (Job::Tracks(id), out) => {
            let load = match out {
                Done::Tracks(l, _) => Load::Ready(Arc::new(l)),
                Done::Failed(e) => Load::Failed(e),
                _ => return,
            };
            if let Some(e) = s.lists.iter_mut().find(|(i, _)| *i == id) {
                e.1 = load;
            }
        }
        (Job::Search(q), out) => {
            let load = match out {
                Done::Hits(h) => Load::Ready(Arc::new(h)),
                Done::Failed(e) => Load::Failed(e),
                _ => return,
            };
            // Only the search still shown.
            if let Some((now, l)) = s.search.as_mut() {
                if *now == q {
                    *l = load;
                }
            }
        }
        _ => {}
    }
}
