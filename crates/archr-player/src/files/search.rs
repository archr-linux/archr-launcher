//! Recursive search by name (S40 search screen): a walk on its own thread
//! that fills a bounded hit list the screen polls.

use super::{kind_of, Entry};
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The search stops here and says `truncated()`.
pub const MAX_HITS: usize = 2000;

const SKIP_ABS: [&str; 4] = ["/proc", "/sys", "/dev", "/run"];
const SKIP_NAME: &str = ".Trash-0";

struct Shared {
    hits: Mutex<Vec<Entry>>,
    done: AtomicBool,
    cancel: AtomicBool,
    truncated: AtomicBool,
}

pub struct SearchJob {
    shared: Arc<Shared>,
}

impl SearchJob {
    /// A copy of the hits found so far (at most `MAX_HITS`).
    pub fn hits(&self) -> Vec<Entry> {
        self.hits_since(0)
    }

    /// The hits from index `from` on, so a screen polling every frame copies
    /// only what is new.
    pub fn hits_since(&self, from: usize) -> Vec<Entry> {
        let h = self.shared.hits.lock().unwrap_or_else(|e| e.into_inner());
        h.get(from..).map(<[Entry]>::to_vec).unwrap_or_default()
    }

    pub fn count(&self) -> usize {
        self.shared
            .hits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    pub fn done(&self) -> bool {
        self.shared.done.load(Ordering::Acquire)
    }

    /// The walk reached `MAX_HITS` and stopped with more possibly left.
    pub fn truncated(&self) -> bool {
        self.shared.truncated.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Release);
    }

    /// The job was told to stop (by `cancel` or by being dropped).
    pub fn cancelled(&self) -> bool {
        self.shared.cancel.load(Ordering::Acquire)
    }
}

impl Drop for SearchJob {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Lowercase plus a fixed accent table (no Unicode normalization tables).
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

pub fn search_job(root: PathBuf, needle: String, hidden: bool) -> SearchJob {
    spawn(root, needle, hidden, false)
}

/// A job cancelled before it starts (lets tests check the cancel path
/// without racing the thread).
#[doc(hidden)]
pub fn search_job_cancelled(root: PathBuf, needle: String, hidden: bool) -> SearchJob {
    spawn(root, needle, hidden, true)
}

fn spawn(root: PathBuf, needle: String, hidden: bool, cancelled: bool) -> SearchJob {
    let shared = Arc::new(Shared {
        hits: Mutex::new(Vec::new()),
        done: AtomicBool::new(false),
        cancel: AtomicBool::new(cancelled),
        truncated: AtomicBool::new(false),
    });
    let s = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("files-search".into())
        .spawn(move || {
            walk(&s, root, &fold(&needle), hidden);
            s.done.store(true, Ordering::Release);
        });
    if spawned.is_err() {
        shared.done.store(true, Ordering::Release);
    }
    SearchJob { shared }
}

fn name_matches(name: &OsStr, needle: &str) -> bool {
    fold(&name.to_string_lossy()).contains(needle)
}

fn walk(s: &Shared, root: PathBuf, needle: &str, hidden: bool) {
    if needle.is_empty() {
        return;
    }
    let Ok(root_meta) = fs::metadata(&root) else {
        return;
    };
    let root_dev = root_meta.dev();
    let mut queue = VecDeque::from([root]);
    while let Some(dir) = queue.pop_front() {
        if s.cancel.load(Ordering::Acquire) {
            return;
        }
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if s.cancel.load(Ordering::Acquire) {
                return;
            }
            let file_name = e.file_name();
            let lossy = file_name.to_string_lossy();
            let is_hidden = lossy.starts_with('.');
            if (is_hidden && !hidden) || lossy == SKIP_NAME {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            let path = e.path();
            if name_matches(&file_name, needle) {
                // A link lists like `list` does: what it points at, or an
                // empty Other when broken.
                let meta = if ft.is_symlink() {
                    fs::metadata(&path).or_else(|_| e.metadata())
                } else {
                    e.metadata()
                };
                if let Ok(meta) = meta {
                    let entry = Entry {
                        kind: kind_of(&path, &meta),
                        size: if meta.is_dir() { 0 } else { meta.len() },
                        modified: meta.modified().ok(),
                        hidden: is_hidden,
                        name: lossy.clone().into_owned(),
                        path: path.clone(),
                    };
                    let mut h = s.hits.lock().unwrap_or_else(|e| e.into_inner());
                    if h.len() >= MAX_HITS {
                        s.truncated.store(true, Ordering::Release);
                        return;
                    }
                    h.push(entry);
                }
            }
            if ft.is_dir()
                && !SKIP_ABS.iter().any(|p| path == std::path::Path::new(p))
                && fs::metadata(&path)
                    .map(|m| m.dev() == root_dev)
                    .unwrap_or(false)
            {
                queue.push_back(path);
            }
        }
    }
}
