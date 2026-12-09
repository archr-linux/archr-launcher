//! The media library: the background scan (F032, F033), tags (F034, F035)
//! and the index the library screens list. The index is loaded from disk
//! at start, so the cached library shows at once, and a scan at low
//! priority (`nice 10`) refreshes it: at app start and on Y (refresh).
pub mod covers;
pub mod favorites;
pub mod index;
pub mod lrc;
pub mod scan;
pub mod tags;

pub use index::{AlbumRef, Entry, Index, MediaKind, INDEX_PATH};
pub use scan::{
    kind_of, scan, scan_with, AUDIO, MAX_DEPTH, MAX_ITEMS, MIN_BYTES, PLAYLIST, ROOTS, VIDEO,
};
pub use tags::{read_tags, Tags};

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard};
use std::thread::JoinHandle;

/// Called from the scan thread when a new index is in place.
pub type Waker = Box<dyn Fn() + Send>;

/// What a scan thread needs, shared with the handle.
struct Shared {
    index: RwLock<Index>,
    /// Bumped on every scan that changed the index, so screens know to
    /// lay out again.
    generation: AtomicU64,
    stop: AtomicBool,
    roots: Vec<PathBuf>,
    file: PathBuf,
    waker: Mutex<Option<Waker>>,
}

/// The library as the screens see it, shared with the scan thread.
pub struct LibraryHandle {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    /// False for [`LibraryHandle::empty`]: nothing to scan or save.
    live: bool,
}

impl LibraryHandle {
    /// No roots, no file: the library screens show their empty state.
    pub fn empty() -> Self {
        LibraryHandle {
            shared: Arc::new(Shared {
                index: RwLock::new(Index::default()),
                generation: AtomicU64::new(0),
                stop: AtomicBool::new(false),
                roots: Vec::new(),
                file: PathBuf::new(),
                waker: Mutex::new(None),
            }),
            worker: None,
            live: false,
        }
    }

    /// A fixed `index`, nothing to scan or save (tests, captures).
    pub fn with_index(index: Index) -> Self {
        let handle = Self::empty();
        handle
            .shared
            .generation
            .store(u64::from(!index.is_empty()), Ordering::Release);
        *handle
            .shared
            .index
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = index;
        handle
    }

    /// Loads the saved index from `file` and starts a scan of `roots`;
    /// `waker` is called when the scan changed the index.
    pub fn start(file: PathBuf, roots: Vec<PathBuf>, waker: Option<Waker>) -> Self {
        let index = Index::load(&file);
        let mut handle = LibraryHandle {
            shared: Arc::new(Shared {
                generation: AtomicU64::new(u64::from(!index.is_empty())),
                index: RwLock::new(index),
                stop: AtomicBool::new(false),
                roots,
                file,
                waker: Mutex::new(waker),
            }),
            worker: None,
            live: true,
        };
        handle.refresh();
        handle
    }

    /// Starts a rescan (Y in the library) unless one is already running.
    pub fn refresh(&mut self) {
        if !self.live || self.scanning() {
            return;
        }
        if let Some(done) = self.worker.take() {
            let _ = done.join();
        }
        let shared = Arc::clone(&self.shared);
        self.worker = std::thread::Builder::new()
            .name("library-scan".into())
            .spawn(move || run_scan(&shared))
            .map_err(|e| log::warn!("library scan thread: {e}"))
            .ok();
    }

    pub fn scanning(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| !w.is_finished())
    }

    /// The current index; held briefly (the scan thread waits on it only
    /// to swap in a finished index).
    pub fn index(&self) -> RwLockReadGuard<'_, Index> {
        self.shared
            .index
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn is_empty(&self) -> bool {
        self.index().is_empty()
    }

    pub fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Acquire)
    }
}

impl Drop for LibraryHandle {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// The scan thread: low priority, swap and save only when something
/// changed, then wake the UI.
fn run_scan(shared: &Shared) {
    // SAFETY: setpriority on this thread's own id; no memory involved.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, libc::gettid() as libc::id_t, 10);
    }
    let started = std::time::Instant::now();
    let fresh = {
        let current = shared
            .index
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fresh = scan(&shared.roots, &current, &shared.stop);
        if shared.stop.load(Ordering::Relaxed) || fresh == *current {
            None
        } else {
            Some(fresh)
        }
    };
    log::info!(
        "library scan: {} ms, changed: {}",
        started.elapsed().as_millis(),
        fresh.is_some()
    );
    let Some(fresh) = fresh else {
        return;
    };
    if let Err(e) = fresh.save(&shared.file) {
        log::warn!("library index {}: {e}", shared.file.display());
    }
    *shared
        .index
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = fresh;
    shared.generation.fetch_add(1, Ordering::AcqRel);
    if let Ok(waker) = shared.waker.lock() {
        if let Some(wake) = waker.as_ref() {
            wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait(handle: &LibraryHandle) {
        let until = Instant::now() + Duration::from_secs(10);
        while handle.scanning() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!handle.scanning());
    }

    #[test]
    fn handle_scans_saves_and_wakes_once_per_change() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("music");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::File::create(root.join("a.mp3"))
            .unwrap()
            .set_len(MIN_BYTES)
            .unwrap();
        let file = t.path().join("cfg/library.json");
        let wakes = Arc::new(AtomicU64::new(0));
        let w = Arc::clone(&wakes);
        let waker: Waker = Box::new(move || {
            w.fetch_add(1, Ordering::Relaxed);
        });
        let mut handle = LibraryHandle::start(file.clone(), vec![root.clone()], Some(waker));
        wait(&handle);
        assert_eq!(handle.index().entries.len(), 1);
        assert_eq!(handle.generation(), 1);
        assert_eq!(wakes.load(Ordering::Relaxed), 1);
        assert_eq!(Index::load(&file), *handle.index());

        // Nothing changed: no swap, no save, no wake.
        handle.refresh();
        wait(&handle);
        assert_eq!(handle.generation(), 1);
        assert_eq!(wakes.load(Ordering::Relaxed), 1);
        drop(handle);

        // The next start shows the saved index before its scan ends.
        let handle = LibraryHandle::start(file, vec![root], None);
        assert_eq!(handle.index().entries.len(), 1);
        assert!(handle.generation() >= 1);
    }

    #[test]
    fn empty_handle_never_scans() {
        let mut handle = LibraryHandle::empty();
        handle.refresh();
        assert!(!handle.scanning());
        assert!(handle.is_empty());
        assert_eq!(handle.generation(), 0);
    }
}
