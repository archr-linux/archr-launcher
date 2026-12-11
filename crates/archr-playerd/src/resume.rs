//! Resume positions: the last music played (F048) and the last videos
//! (F077). One small JSON file, written atomically.

use archr_player_proto::{Item, Kind};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

pub const VIDEO_HISTORY: usize = 32;
/// Videos watched to the end (F077's check mark on a series' chapters),
/// newest first; the oldest go past this many.
pub const WATCHED_HISTORY: usize = 256;
/// Below this a video starts from the beginning.
const MIN_SECS: f64 = 5.0;
/// From this fraction on a video counts as watched.
const DONE: f64 = 0.95;

#[derive(Serialize, Deserialize, Default)]
struct Data {
    last: Option<Last>,
    /// Most recent first.
    videos: Vec<VideoPos>,
    /// Paths of the videos watched to [`DONE`], most recent first.
    #[serde(default)]
    watched: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Last {
    item: Item,
    kind: Kind,
    pos: f64,
}

#[derive(Serialize, Deserialize)]
struct VideoPos {
    path: String,
    pos: f64,
}

pub struct ResumeStore {
    path: PathBuf,
    data: Data,
}

impl ResumeStore {
    /// A missing or corrupt file is an empty store.
    pub fn load(path: &Path) -> Self {
        let data = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        ResumeStore {
            path: path.to_path_buf(),
            data,
        }
    }

    pub fn last(&self) -> Option<(&Item, Kind, f64)> {
        self.data.last.as_ref().map(|l| (&l.item, l.kind, l.pos))
    }

    pub fn video_at(&self, path: &str) -> Option<f64> {
        self.data
            .videos
            .iter()
            .find(|v| v.path == path)
            .map(|v| v.pos)
    }

    /// `path` was watched to the end ([`DONE`] of its length).
    pub fn watched(&self, path: &str) -> bool {
        self.data.watched.iter().any(|p| p == path)
    }

    pub fn record(&mut self, item: &Item, kind: Kind, pos: f64, dur: Option<f64>) {
        match kind {
            Kind::Music => match &mut self.data.last {
                Some(l) if l.item.path == item.path => l.pos = pos,
                last => {
                    *last = Some(Last {
                        item: item.clone(),
                        kind,
                        pos,
                    })
                }
            },
            Kind::Video => {
                let v = &mut self.data.videos;
                let old = v.iter().position(|v| v.path == item.path);
                let done = dur.is_some_and(|d| d > 0.0 && pos >= d * DONE);
                if pos < MIN_SECS || done {
                    if let Some(i) = old {
                        v.remove(i);
                    }
                    if done {
                        let w = &mut self.data.watched;
                        w.retain(|p| *p != item.path);
                        w.insert(0, item.path.clone());
                        w.truncate(WATCHED_HISTORY);
                    }
                    return;
                }
                let entry = match old {
                    Some(i) => {
                        let mut e = v.remove(i);
                        e.pos = pos;
                        e
                    }
                    None => VideoPos {
                        path: item.path.clone(),
                        pos,
                    },
                };
                v.insert(0, entry);
                v.truncate(VIDEO_HISTORY);
            }
            // The last station, for "Retomar mídia"; a live stream has no
            // position to come back to.
            Kind::Radio => {
                self.data.last = Some(Last {
                    item: item.clone(),
                    kind,
                    pos: 0.0,
                })
            }
            // Soloist keeps its own place.
            Kind::Stream | Kind::Spotify => {}
        }
    }

    /// Atomic: a temporary file renamed over the old one. The directory is
    /// created 0700.
    pub fn save(&self) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            if !dir.exists() {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(dir)?;
            }
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(&self.data)?)?;
        std::fs::rename(&tmp, &self.path)
    }

    pub fn drop_missing(&mut self, exists: impl Fn(&str) -> bool) {
        self.data.videos.retain(|v| exists(&v.path));
        self.data.watched.retain(|p| exists(p));
        if self
            .data
            .last
            .as_ref()
            .is_some_and(|l| !exists(&l.item.path))
        {
            self.data.last = None;
        }
    }
}
