//! The user's own service keys (plan 5, Task 2): NewsData.io for Notícias
//! and API-Football for Placar, both optional (without them the news and
//! the scores come from their default sources). They live in
//! `/storage/.config/arch-player/keys.json`, mode 0600 in a 0700 folder,
//! written to a temporary file and renamed. A key is never in argv, a URL,
//! a log line (`logging::hide` replaces a saved value), `{:?}` or a
//! capture: [`Secret`] prints `<secret>`.
use crate::logging;
pub use archr_scraper::keyed::Secret;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

pub const KEYS_PATH: &str = "/storage/.config/arch-player/keys.json";
/// The largest file read (two short keys).
const MAX_FILE: u64 = 4096;
/// The longest key kept.
const MAX_KEY: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    NewsData,
    ApiFootball,
}

impl Service {
    pub const ALL: [Service; 2] = [Service::NewsData, Service::ApiFootball];

    /// The slot of `logging::hide`.
    fn slot(self) -> usize {
        match self {
            Service::NewsData => 0,
            Service::ApiFootball => 1,
        }
    }
}

/// What `keys.json` holds.
#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    newsdata: Option<String>,
    #[serde(default)]
    apifootball: Option<String>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Keys {
    pub newsdata: Option<Secret>,
    pub apifootball: Option<Secret>,
}

impl std::fmt::Debug for Keys {
    /// Whether each key is set, never the key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys")
            .field("newsdata", &self.newsdata.as_ref().map(|_| "<secret>"))
            .field(
                "apifootball",
                &self.apifootball.as_ref().map(|_| "<secret>"),
            )
            .finish()
    }
}

impl Keys {
    /// The keys saved at `p`; a missing, unreadable or broken file is no
    /// keys. What is read is registered with the log scrubber.
    pub fn load(p: &Path) -> Self {
        let mut keys = Keys::default();
        let Ok(f) = fs::File::open(p) else {
            return keys;
        };
        let mut text = Vec::new();
        if f.take(MAX_FILE).read_to_end(&mut text).is_err() {
            return keys;
        }
        let parsed: Option<File> = serde_json::from_slice(&text).ok();
        text.fill(0);
        if let Some(file) = parsed {
            let keep = |v: Option<String>| v.filter(|v| !v.is_empty() && v.len() <= MAX_KEY);
            keys.set(Service::NewsData, keep(file.newsdata).map(Secret::new));
            keys.set(
                Service::ApiFootball,
                keep(file.apifootball).map(Secret::new),
            );
        }
        keys
    }

    /// Writes the file (0600, its folder 0700), replacing it whole; with no
    /// key left the file is removed.
    pub fn save(&self, p: &Path) -> io::Result<()> {
        if self.newsdata.is_none() && self.apifootball.is_none() {
            return match fs::remove_file(p) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let dir = p.parent().unwrap_or(Path::new("."));
        if !dir.exists() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
        }
        let file = File {
            newsdata: self.newsdata.as_ref().map(|s| s.expose().to_owned()),
            apifootball: self.apifootball.as_ref().map(|s| s.expose().to_owned()),
        };
        let mut text = serde_json::to_vec(&file).map_err(io::Error::other)?;
        let mut tmp_name = p.file_name().unwrap_or_default().to_os_string();
        tmp_name.push(".tmp");
        let tmp = dir.join(tmp_name);
        let written = (|| {
            let _ = fs::remove_file(&tmp);
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp)?;
            f.write_all(&text)?;
            f.sync_all()?;
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
            fs::rename(&tmp, p)
        })();
        text.fill(0);
        // The two copies made for the file.
        let File {
            newsdata,
            apifootball,
        } = file;
        for mut v in [newsdata, apifootball].into_iter().flatten() {
            // SAFETY: zero bytes are valid UTF-8.
            unsafe { v.as_bytes_mut() }.fill(0);
        }
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written
    }

    pub fn get(&self, s: Service) -> Option<&Secret> {
        match s {
            Service::NewsData => self.newsdata.as_ref(),
            Service::ApiFootball => self.apifootball.as_ref(),
        }
    }

    /// Sets or clears a key; the log scrubber follows.
    pub fn set(&mut self, s: Service, v: Option<Secret>) {
        logging::hide(s.slot(), v.as_ref().map(Secret::expose));
        match s {
            Service::NewsData => self.newsdata = v,
            Service::ApiFootball => self.apifootball = v,
        }
    }
}

/// Whether `v` is shaped like a key of `s`: NewsData's is `pub_` and 20 to
/// 60 letters or digits; API-Football's is 32 hexadecimal digits.
pub fn looks_valid(s: Service, v: &str) -> bool {
    match s {
        Service::NewsData => v.strip_prefix("pub_").is_some_and(|rest| {
            (20..=60).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric())
        }),
        Service::ApiFootball => v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit()),
    }
}

/// What the console's keyboard typed, as a key of `s`. The keyboard has no
/// "_", so a NewsData key is typed after its "pub" (or whole, with or
/// without the underscore): "pub_" is put in front of the rest.
pub fn from_typed(s: Service, typed: &str) -> String {
    let typed = typed.trim();
    match s {
        Service::NewsData => {
            let rest = typed
                .strip_prefix("pub_")
                .or_else(|| typed.strip_prefix("pub"))
                .unwrap_or(typed);
            format!("pub_{rest}")
        }
        Service::ApiFootball => typed.to_owned(),
    }
}
