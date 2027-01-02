//! What the theme and module stores share: GitHub calls with an hour of
//! cache, pictures checked as images, and a tarball unpacker that writes
//! regular files only. Every call blocks; store lanes run them.
//!
//! API answers come first from the project's catalogue (`INDEX`), rebuilt
//! every ten minutes by archr-repo's store-index workflow with its own quota:
//! unauthenticated, GitHub allows a console 60 calls an hour, shared with
//! everyone behind the same address (carrier-grade NAT). An answer the
//! catalogue lacks is asked of GitHub, as before.
use archr_io::{atomic_publish, read_bytes, Symlinks};
use archr_scraper::{image_ext, Curl, Http};
use serde_json::Value;
use std::{
    fs, io,
    os::unix::fs::OpenOptionsExt,
    path::{Component, Path, PathBuf},
    sync::{atomic::AtomicBool, Arc, Mutex},
    time::{Duration, SystemTime},
};

pub const API: &str = "https://api.github.com";
/// The catalogue of API answers, keyed by the URL this file builds; `null`
/// is a 404.
pub const INDEX: &str = "https://raw.githubusercontent.com/archr-linux/archr-repo/store/index.json";
const INDEX_LIMIT: u64 = 16 << 20;
type Answers = Arc<serde_json::Map<String, Value>>;
/// The stores look for updates of what they installed at most this often
/// on their own, recorded in `LOOKED` (the START menu's badges).
pub const LOOK_EVERY: Duration = Duration::from_secs(24 * 3600);
pub const LOOKED: &str = "looked";
/// Unauthenticated GitHub allows 10 searches a minute and 60 other calls an
/// hour: answers are kept this long.
const FRESH: Duration = Duration::from_secs(3600);
/// The catalogue costs one request and none of those: what it answers is
/// kept only for as long as it takes to be rebuilt.
const INDEX_FRESH: Duration = Duration::from_secs(600);
pub const JSON_LIMIT: u64 = 4 << 20;
pub(crate) const IMAGE_LIMIT: u64 = 2 << 20;

/// GitHub user or organisation.
pub fn owner_ok(name: &str) -> bool {
    (1..=39).contains(&name.len())
        && !name.starts_with('-')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
/// Repository, release tag or branch: no slash, no leading dot or dash.
pub fn name_ok(name: &str) -> bool {
    (1..=100).contains(&name.len())
        && !name.starts_with(['.', '-'])
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
/// `YYYY-MM-DD` from a GitHub timestamp.
pub fn day(value: &Value) -> String {
    let text = value.as_str().unwrap_or("");
    let day = text.get(..10).unwrap_or("");
    if day.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        day.to_owned()
    } else {
        String::new()
    }
}

/// One search result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repo {
    pub owner: String,
    pub repo: String,
    pub stars: u64,
    pub branch: String,
    pub pushed: String,
}

pub struct GitHub {
    http: Box<dyn Http>,
    /// Saved answers and pictures.
    pub cache: PathBuf,
    /// Raised to stop the download under way (a store's B); shared, since
    /// the downloading thread is busy until it returns.
    pub cancel: std::sync::Arc<AtomicBool>,
    /// The catalogue as last fetched (empty when it could not be), and when.
    index: Mutex<Option<(SystemTime, Answers)>>,
}
impl GitHub {
    pub fn new(http: Box<dyn Http>, cache: PathBuf) -> Self {
        Self {
            http,
            cache,
            cancel: std::sync::Arc::new(AtomicBool::new(false)),
            index: Mutex::new(None),
        }
    }
    /// Whether B stopped what was going on, asked once: the next one starts
    /// clean.
    pub fn cancelled(&self) -> bool {
        self.cancel
            .swap(false, std::sync::atomic::Ordering::Relaxed)
    }
    /// The catalogue, fetched at most once every `INDEX_FRESH` unless
    /// `refresh`; a failure counts as an empty one meanwhile.
    fn index(&self, refresh: bool) -> Answers {
        let mut slot = self.index.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, answers)) = slot.as_ref() {
            if !refresh && at.elapsed().is_ok_and(|age| age < INDEX_FRESH) {
                return answers.clone();
            }
        }
        let answers: Answers = Arc::new(
            match self
                .http
                .get_watched(INDEX, INDEX_LIMIT, &self.cancel, &mut |_| {})
            {
                Ok(reply) if reply.status == 200 => serde_json::from_slice::<Value>(&reply.body)
                    .ok()
                    .and_then(|json| match json {
                        Value::Object(mut top) if top.get("version") == Some(&Value::from(1)) => {
                            match top.remove("answers") {
                                Some(Value::Object(answers)) => Some(answers),
                                _ => None,
                            }
                        }
                        _ => None,
                    })
                    .unwrap_or_default(),
                _ => serde_json::Map::new(),
            },
        );
        *slot = Some((SystemTime::now(), answers.clone()));
        answers
    }
    /// The catalogue's answer for an API `url`: the body, empty for a 404.
    fn indexed(&self, url: &str, refresh: bool) -> Option<Vec<u8>> {
        if !url.starts_with(API) {
            return None;
        }
        match self.index(refresh).get(url)? {
            Value::Null => Some(Vec::new()),
            answer => serde_json::to_vec(answer).ok(),
        }
    }
    /// The system `curl`, hardened as for the scraper, held to `hosts`.
    pub fn curl(cache: &Path, hosts: &'static [&'static str]) -> Box<dyn Http> {
        Box::new(Curl {
            tmp: cache.join("tmp"),
            user_agent: format!("archr-launcher/{}", env!("CARGO_PKG_VERSION")),
            hosts,
        })
    }
    /// The body, `None` for 404; failures as locale keys.
    pub fn get(&self, url: &str, limit: u64) -> Result<Option<Vec<u8>>, &'static str> {
        self.get_watched(url, limit, &mut |_| {})
    }
    /// As `get`, telling `seen` the bytes received so far; a raised `cancel`
    /// ends it as "store.cancelled".
    pub fn get_watched(
        &self,
        url: &str,
        limit: u64,
        seen: &mut dyn FnMut(u64),
    ) -> Result<Option<Vec<u8>>, &'static str> {
        match self.http.get_watched(url, limit, &self.cancel, seen) {
            Ok(reply) if reply.status == 200 => Ok(Some(reply.body)),
            Ok(reply) if reply.status == 404 => Ok(None),
            Ok(reply) if matches!(reply.status, 403 | 429) && url.starts_with(API) => {
                Err("store.rate_limited")
            }
            Ok(_) => Err("store.failed"),
            Err(archr_scraper::NetError::Cancelled) => Err("store.cancelled"),
            Err(_) => Err("store.offline"),
        }
    }
    /// An API answer kept in `name` for an hour, or until the catalogue has
    /// another (`refresh` asks again); a 404 is kept as an empty body. On
    /// failure the saved answer, however old.
    pub fn saved(
        &self,
        url: &str,
        name: &str,
        refresh: bool,
    ) -> (Option<(Vec<u8>, SystemTime)>, Option<&'static str>) {
        let path = self.cache.join(name);
        let saved = fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| Some((read_bytes(&path, JSON_LIMIT, Symlinks::Reject).ok()?, at)));
        let younger = |than| {
            !refresh
                && saved
                    .as_ref()
                    .is_some_and(|(_, at)| at.elapsed().is_ok_and(|age| age < than))
        };
        if younger(INDEX_FRESH) {
            return (saved, None);
        }
        if let Some(body) = self.indexed(url, refresh) {
            // Another release: what was saved of the last one is old too.
            if let Some(folder) = name.strip_suffix("/release.json") {
                if saved.as_ref().is_none_or(|(old, _)| *old != body) {
                    self.outdate(folder);
                }
            }
            self.keep(&path, &body);
            return (Some((body, SystemTime::now())), None);
        }
        if younger(FRESH) {
            return (saved, None);
        }
        match self.get(url, JSON_LIMIT) {
            Ok(body) => {
                let body = body.unwrap_or_default();
                self.keep(&path, &body);
                (Some((body, SystemTime::now())), None)
            }
            Err(problem) => (saved, Some(problem)),
        }
    }
    /// Looks for another release of `owner/repo` in the catalogue, without
    /// ever spending an API call on it.
    pub fn renew(&self, owner: &str, repo: &str) {
        let url = format!("{API}/repos/{owner}/{repo}/releases/latest");
        if self.indexed(&url, false).is_some() {
            self.saved(&url, &format!("{owner}-{repo}/release.json"), false);
        }
    }
    /// A saved answer however old, without asking GitHub.
    pub fn kept(&self, name: &str) -> Option<Vec<u8>> {
        read_bytes(&self.cache.join(name), JSON_LIMIT, Symlinks::Reject).ok()
    }
    /// `every` has passed since the look recorded in `stamp` (or none was).
    pub fn due(&self, stamp: &str, every: Duration) -> bool {
        fs::metadata(self.cache.join(stamp))
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_none_or(|age| age >= every)
    }
    /// Records a look that reached GitHub in `stamp`.
    pub fn looked(&self, stamp: &str) {
        self.keep(&self.cache.join(stamp), b"");
    }
    /// A saved answer that only fails when there is none.
    pub fn json(&self, url: &str, name: &str) -> Result<Value, &'static str> {
        match self.saved(url, name, false) {
            (Some((body, _)), _) => serde_json::from_slice(&body).map_err(|_| "store.failed"),
            (None, problem) => Err(problem.unwrap_or("store.failed")),
        }
    }
    pub fn keep(&self, path: &Path, body: &[u8]) {
        let _ = fs::create_dir_all(archr_io::parent_dir(path));
        if let Err(error) = atomic_publish(path, false, |file| io::Write::write_all(file, body)) {
            log::warn!("Store cache: {error}");
        }
    }
    /// A picture saved at `path`, downloading it once; only real images stay.
    pub fn picture(&self, url: &str, path: &Path) -> Option<PathBuf> {
        if path.is_file() {
            return Some(path.to_owned());
        }
        let body = self.get(url, IMAGE_LIMIT).ok()??;
        image_ext(&body)?;
        fs::create_dir_all(archr_io::parent_dir(path)).ok()?;
        atomic_publish(path, false, |file| io::Write::write_all(file, &body)).ok()?;
        Some(path.to_owned())
    }
    /// The repositories of the searches saved here, without asking GitHub.
    pub fn known(&self) -> Vec<Repo> {
        ["search-stars.json", "search-updated.json"]
            .iter()
            .filter_map(|name| listed(&self.kept(name)?))
            .flatten()
            .collect()
    }
    /// Keeps `body` at `path` if it is a real image.
    pub fn keep_picture(&self, path: &Path, body: &[u8]) {
        if image_ext(body).is_some() {
            self.keep(path, body);
        }
    }
    /// The saved answers about `folder` (owner-repo) count as old: asked
    /// again when next needed, and still there if that fails.
    fn outdate(&self, folder: &str) {
        for entry in fs::read_dir(self.cache.join(folder)).into_iter().flatten() {
            let Ok(path) = entry.map(|e| e.path()) else {
                continue;
            };
            if path
                .extension()
                .is_some_and(|e| e == "json" || e == "toml" || e == "sig")
            {
                let old = fs::File::options()
                    .write(true)
                    .open(&path)
                    .and_then(|file| file.set_modified(SystemTime::UNIX_EPOCH));
                if let Err(error) = old {
                    log::warn!("Store cache: {error}");
                }
            }
        }
    }
    /// Repositories with `topic`, by `sort` (stars or updated), saved for an
    /// hour; the problem keeps the saved list, if any. `refresh`, answered,
    /// also asks again about each of them: a version out within the hour
    /// shows at once.
    pub fn search(
        &self,
        topic: &str,
        sort: &str,
        refresh: bool,
    ) -> (Option<Vec<Repo>>, Option<&'static str>, Option<SystemTime>) {
        let url = format!(
            "{API}/search/repositories?q=topic:{topic}+archived:false&sort={sort}&order=desc&per_page=30"
        );
        let (saved, problem) = self.saved(&url, &format!("search-{sort}.json"), refresh);
        let (body, fetched) = saved.map_or((Vec::new(), None), |(body, at)| (body, Some(at)));
        let repos = listed(&body);
        let problem = problem.or_else(|| repos.is_none().then_some("store.failed"));
        if refresh && problem.is_none() {
            for r in repos.iter().flatten() {
                self.outdate(&format!("{}-{}", r.owner, r.repo));
            }
        }
        (repos, problem, fetched)
    }
}

/// The repositories of a saved search.
fn listed(body: &[u8]) -> Option<Vec<Repo>> {
    let json = serde_json::from_slice::<Value>(body).ok()?;
    let items = json["items"].as_array().into_iter().flatten();
    Some(
        items
            .map(|item| Repo {
                owner: item["owner"]["login"].as_str().unwrap_or("").into(),
                repo: item["name"].as_str().unwrap_or("").into(),
                stars: item["stargazers_count"].as_u64().unwrap_or(0),
                branch: item["default_branch"].as_str().unwrap_or("").into(),
                pushed: day(&item["pushed_at"]),
            })
            .filter(|r| owner_ok(&r.owner) && name_ok(&r.repo) && name_ok(&r.branch))
            .collect(),
    )
}

/// What a tarball may hold and how it is written.
pub struct Rules<'a> {
    /// The single top folder's name; `None` accepts any (GitHub's).
    pub top: Option<&'a str>,
    /// Kept paths (relative to the top folder) by their size in bytes;
    /// others are skipped.
    pub keep: &'a dyn Fn(&str, u64) -> bool,
    /// Links, devices and the like refuse the whole archive instead of
    /// being skipped.
    pub strict: bool,
    pub entries: usize,
    pub bytes: u64,
    pub depth: usize,
    /// The one file written executable (0755); every other file is 0644.
    pub executable: Option<&'a str>,
}

/// Unpacks `tarball` (one top folder) into `into`: regular files only. A path
/// leaving the archive refuses it all. Nothing is ever executed.
pub fn unpack(tarball: &[u8], into: &Path, rules: &Rules) -> Result<(), &'static str> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(tarball));
    let mut writer = Writer::new(into, rules);
    let entries = archive.entries().map_err(|_| "store.invalid")?;
    for (n, entry) in entries.enumerate() {
        let mut entry = entry.map_err(|_| "store.invalid")?;
        if n >= rules.entries {
            return Err("store.too_big");
        }
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() || kind.is_pax_local_extensions() {
            continue;
        }
        let path = entry.path().map_err(|_| "store.invalid")?.into_owned();
        let mut parts = Vec::new();
        for component in path.components() {
            match component {
                Component::Normal(part) => parts.push(part.to_str().ok_or("store.invalid")?),
                Component::CurDir => {}
                _ => return Err("store.invalid"),
            }
        }
        if rules.top.is_some_and(|top| parts.first() != Some(&top)) {
            return Err("store.invalid");
        }
        let relative = parts.get(1..).unwrap_or_default().join("/");
        let regular = kind.is_file() || (kind.is_dir() && rules.strict);
        if rules.strict && !regular {
            return Err("store.invalid");
        }
        if kind.is_file() {
            let size = entry.header().size().map_err(|_| "store.invalid")?;
            writer.put(&relative, size, &mut entry)?;
        }
    }
    Ok(())
}

/// Writes an archive's files by its rules.
pub(crate) struct Writer<'a> {
    into: &'a Path,
    rules: &'a Rules<'a>,
    total: u64,
}
impl<'a> Writer<'a> {
    pub fn new(into: &'a Path, rules: &'a Rules<'a>) -> Self {
        Self {
            into,
            rules,
            total: 0,
        }
    }
    /// A regular file, its path counted from the archive's top folder; one
    /// the rules do not keep is skipped.
    pub fn put(
        &mut self,
        relative: &str,
        size: u64,
        from: &mut dyn io::Read,
    ) -> Result<(), &'static str> {
        let rules = self.rules;
        if relative.split('/').count() > rules.depth || !(rules.keep)(relative, size) {
            return Ok(());
        }
        self.total = self.total.saturating_add(size);
        if self.total > rules.bytes {
            return Err("store.too_big");
        }
        let target = self.into.join(relative);
        let fail = |_: io::Error| "store.failed";
        fs::create_dir_all(archr_io::parent_dir(&target)).map_err(fail)?;
        let mode = if rules.executable == Some(relative) {
            0o755
        } else {
            0o644
        };
        // create_new: never through a link or over an earlier entry.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&target)
            .map_err(fail)?;
        // One byte more than said: read to its end, a .zip checks its sum.
        let mut left = size + 1;
        let mut buffer = [0u8; 32 << 10];
        while left > 0 {
            let want = left.min(buffer.len() as u64) as usize;
            let got = match from.read(&mut buffer[..want]) {
                Ok(0) => break,
                Ok(got) => got,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err("store.damaged"),
            };
            io::Write::write_all(&mut file, &buffer[..got]).map_err(fail)?;
            left -= got as u64;
        }
        if left == 1 {
            Ok(())
        } else {
            Err("store.damaged")
        }
    }
}
