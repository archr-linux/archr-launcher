//! Theme store engine: GitHub search, details, install and removal. Every
//! call blocks; the settings worker runs them on the store lane. The contract
//! for theme authors is in docs/temas.md ("Publicar na Loja de temas").
use crate::github::{day, name_ok, owner_ok, unpack, GitHub, Rules, API, LOOKED, LOOK_EVERY};
mod card;

use archr_io::{atomic_publish, read_utf8, Symlinks};
use archr_scraper::Http;
use archr_ui::{
    progress::{Meter, Progress},
    settings::store::{allowed, Action, Card, Detail, Origin, Reply, Tab, TOPIC},
    Theme,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Every hop must stay on these.
pub const HOSTS: &[&str] = &[
    "api.github.com",
    "codeload.github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
];
const RAW: &str = "https://raw.githubusercontent.com";
const CODELOAD: &str = "https://codeload.github.com";
const TOML_LIMIT: u64 = 64 << 10;
// A theme with art for every system weighs: Solo is 70 MB packed and 71 MB
// unpacked (25 and 60 MB refused it). The download goes to a file first and
// is read once; the unpacked limit still keeps a bomb off the card.
pub const TARBALL_LIMIT: u64 = 128 << 20;
pub const EXTRACTED_LIMIT: u64 = 192 << 20;
const MAX_ENTRIES: usize = 5000;
const MAX_DEPTH: usize = 8;
const SCREENSHOTS: usize = 3;
/// Inside an installed theme: where it came from. Folders without one were not
/// installed by the store and are never touched by it.
pub(crate) const MANIFEST: &str = ".archr-store.toml";

/// Where a store theme came from; no owner: a file of the games card that
/// GitHub knows nothing of, `repo` being its folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub owner: String,
    pub repo: String,
    pub branch: String,
    pub reference: String,
    pub tree: String,
    pub date: String,
    pub stars: u64,
}
impl Manifest {
    pub fn read(dir: &Path) -> Option<Self> {
        let text = read_utf8(&dir.join(MANIFEST), 4096, Symlinks::Reject).ok()?;
        let manifest: Self = toml::from_str(&text).ok()?;
        (manifest.folder() == dir.file_name()?.to_str()?).then_some(manifest)
    }
    pub fn folder(&self) -> String {
        if self.owner.is_empty() {
            self.repo.clone()
        } else {
            format!("{}-{}", self.owner, self.repo)
        }
    }
}

pub(crate) fn card_ok(card: &Card) -> bool {
    owner_ok(&card.owner) && name_ok(&card.repo) && name_ok(&card.branch)
}
pub(crate) fn now_day() -> String {
    let days = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The START menu's theme badge: what was last seen now, then after
/// `delay` (when the user lets the launcher look on its own) what GitHub
/// says, once a day at most. Runs on its own thread; `None` never looks.
pub fn watch(
    shop: &Shop,
    delay: Option<std::time::Duration>,
    out: &std::sync::mpsc::Sender<Reply>,
) {
    if out.send(shop.latest(false).0).is_err() {
        return;
    }
    let Some(delay) = delay else {
        return;
    };
    std::thread::sleep(delay);
    if shop.github.due(LOOKED, LOOK_EVERY) {
        let (reply, answered) = shop.latest(true);
        if answered {
            shop.github.looked(LOOKED);
        }
        let _ = out.send(reply);
    }
}

/// Unpacks a GitHub tarball (one top folder) into `into`: regular files of the
/// allowed kinds only. Links, devices and the like are skipped; a path leaving
/// the archive refuses the whole theme. Nothing is ever executed.
pub fn extract(tarball: &[u8], into: &Path) -> Result<(), &'static str> {
    unpack(tarball, into, &RULES)
}
const RULES: Rules = Rules {
    top: None,
    keep: &allowed,
    strict: false,
    entries: MAX_ENTRIES,
    bytes: EXTRACTED_LIMIT,
    depth: MAX_DEPTH,
    executable: None,
};

/// Files under `dir` as theme-relative paths and sizes, links not followed.
fn files(dir: &Path) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    let mut pending = vec![(dir.to_path_buf(), String::new(), 0)];
    while let Some((at, prefix, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten().take(MAX_ENTRIES) {
            let (Ok(kind), Some(name)) = (
                entry.file_type(),
                entry.file_name().to_str().map(str::to_owned),
            ) else {
                continue;
            };
            let path = format!("{prefix}{name}");
            if kind.is_dir() && depth < MAX_DEPTH {
                pending.push((entry.path(), format!("{path}/"), depth + 1));
            } else if kind.is_file() {
                found.push((path, entry.metadata().map_or(0, |m| m.len())));
            }
        }
    }
    found
}

pub struct Shop {
    pub github: GitHub,
    /// User themes: /storage/.config/archr-launcher/themes.
    themes: PathBuf,
    /// Where the games cards are, for the themes put there by hand.
    paths: Option<crate::paths::Paths>,
}

impl Shop {
    pub fn new(http: Box<dyn Http>, cache: PathBuf, themes: PathBuf) -> Self {
        Self {
            github: GitHub::new(http, cache),
            themes,
            paths: None,
        }
    }
    /// Also what is in `roms/themes` of the games cards.
    pub fn with_card(mut self, paths: &crate::paths::Paths) -> Self {
        self.paths = Some(paths.clone());
        self
    }
    /// The system `curl`, hardened as for the scraper, held to GitHub.
    pub fn production(cache: PathBuf, themes: PathBuf) -> Self {
        Self::new(GitHub::curl(&cache, HOSTS), cache, themes)
    }
    /// One tab from GitHub's search, saved for an hour.
    pub fn list(&self, tab: Tab, refresh: bool) -> Reply {
        let sort = if tab == Tab::Popular {
            "stars"
        } else {
            "updated"
        };
        let (repos, problem, fetched) = self.github.search(TOPIC, sort, refresh);
        self.correct(repos.as_deref().unwrap_or_default());
        let cards = repos
            .unwrap_or_default()
            .into_iter()
            .map(|r| Card {
                owner: r.owner,
                repo: r.repo,
                stars: r.stars,
                branch: r.branch,
                pushed: r.pushed,
                ..Card::default()
            })
            .collect();
        Reply::Listed {
            tab,
            cards,
            problem,
            fetched,
        }
    }
    /// The card with its theme's name and cover, from the default branch,
    /// fetched again only after a new push.
    pub fn decorate(&self, card: &Card) -> Option<Card> {
        self.github.cancelled();
        let dir = self.github.cache.join("cards").join(card.folder());
        let stamp = dir.join("pushed");
        let current = read_utf8(&stamp, 64, Symlinks::Reject).is_ok_and(|s| s == card.pushed);
        let (toml, preview) = (dir.join("theme.toml"), dir.join("preview.png"));
        let raw = format!("{RAW}/{}/{}/{}", card.owner, card.repo, card.branch);
        if !current {
            // Fetched first: offline, the saved card stays.
            let body = self
                .github
                .get(&format!("{raw}/theme.toml"), TOML_LIMIT)
                .ok()??;
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).ok()?;
            atomic_publish(&toml, false, |file| io::Write::write_all(file, &body)).ok()?;
            self.github.picture(&format!("{raw}/preview.png"), &preview);
            atomic_publish(&stamp, false, |file| {
                io::Write::write_all(file, card.pushed.as_bytes())
            })
            .ok()?;
        }
        let table = toml::from_str(&read_utf8(&toml, TOML_LIMIT, Symlinks::Reject).ok()?).ok()?;
        Some(Card {
            name: Theme::parse(&table).name,
            preview: preview.is_file().then_some(preview),
            ..card.clone()
        })
    }
    /// What the latest release (or the default branch) holds; an installed
    /// theme is described from its folder when GitHub cannot be reached.
    pub fn detail(&self, card: &Card) -> Result<Detail, &'static str> {
        match card.origin {
            Origin::Store => {}
            Origin::Card => return self.card_detail(card),
            Origin::Console => return self.local(card).ok_or("store.invalid"),
        }
        if !card_ok(card) {
            return Err("store.invalid");
        }
        self.remote(card)
            .or_else(|problem| self.local(card).ok_or(problem))
    }
    fn remote(&self, card: &Card) -> Result<Detail, &'static str> {
        let folder = card.folder();
        let repo = format!("{API}/repos/{}/{}", card.owner, card.repo);
        let saved = |url: String, name: String| match self.github.saved(&url, &name, false) {
            (Some((body, _)), _) => Ok(body),
            (None, problem) => Err(problem.unwrap_or("store.failed")),
        };
        let release = saved(
            format!("{repo}/releases/latest"),
            format!("{folder}/release.json"),
        )?;
        let release: Value = serde_json::from_slice(&release).unwrap_or(Value::Null);
        let (reference, date) = match release["tag_name"].as_str() {
            Some(tag) => (tag.to_owned(), day(&release["published_at"])),
            None => (card.branch.clone(), card.pushed.clone()),
        };
        if !name_ok(&reference) {
            return Err("store.invalid");
        }
        let tree = saved(
            format!("{repo}/git/trees/{reference}?recursive=1"),
            format!("{folder}/tree-{reference}.json"),
        )?;
        let tree: Value = serde_json::from_slice(&tree).map_err(|_| "store.failed")?;
        let sha = tree["sha"].as_str().unwrap_or("");
        if !name_ok(sha) {
            return Err("store.failed");
        }
        let files: Vec<(String, u64)> = tree["tree"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| item["type"] == "blob")
            .filter_map(|item| Some((item["path"].as_str()?.to_owned(), item["size"].as_u64()?)))
            .collect();
        let raw = format!("{RAW}/{}/{}/{reference}", card.owner, card.repo);
        let source = self
            .github
            .get(&format!("{raw}/theme.toml"), TOML_LIMIT)?
            .and_then(|body| String::from_utf8(body).ok())
            .ok_or("store.invalid")?;
        let mut detail = Detail::describe(card.clone(), &source, &files, env!("CARGO_PKG_VERSION"))
            .map_err(|_| "store.invalid")?;
        let pictures = self.github.cache.join("pictures").join(&folder).join(sha);
        let names = ["preview.png".to_owned()]
            .into_iter()
            .chain((1..=SCREENSHOTS).map(|n| format!("screenshots/{n}.png")));
        detail.images = names
            .filter(|name| files.iter().any(|(path, _)| path == name))
            .filter_map(|name| {
                let path = pictures.join(name.replace('/', "-"));
                self.github.picture(&format!("{raw}/{name}"), &path)
            })
            .collect();
        detail.date = date;
        detail.reference = reference;
        detail.tree = sha.to_owned();
        Ok(detail)
    }
    fn local(&self, card: &Card) -> Option<Detail> {
        let dir = self.themes.join(card.folder());
        let manifest = match Manifest::read(&dir) {
            None if card.origin == Origin::Console => Manifest::default(),
            manifest => manifest?,
        };
        let source = read_utf8(&dir.join("theme.toml"), TOML_LIMIT, Symlinks::Reject).ok()?;
        let mut detail = Detail::describe(
            card.clone(),
            &source,
            &files(&dir),
            env!("CARGO_PKG_VERSION"),
        )
        .ok()?;
        detail.images = [
            "preview.png",
            "screenshots/1.png",
            "screenshots/2.png",
            "screenshots/3.png",
        ]
        .iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .collect();
        detail.date = manifest.date;
        detail.reference = manifest.reference;
        detail.tree = manifest.tree;
        Some(detail)
    }
    /// The Installed tab: the store's themes (folder with content id, and
    /// their cards), those put in the themes folder by hand, and what the
    /// games card has to install.
    pub fn installed(&self) -> Reply {
        let (map, mut cards) = self.records();
        cards.extend(self.by_hand());
        cards.sort_by_key(|card| card.folder());
        cards.extend(self.on_card().into_iter().map(|(card, _)| card));
        Reply::Installed(map, cards)
    }
    fn records(&self) -> (BTreeMap<String, String>, Vec<Card>) {
        let mut map = BTreeMap::new();
        let mut cards = Vec::new();
        for entry in fs::read_dir(&self.themes).into_iter().flatten().flatten() {
            let dir = entry.path();
            let Some(manifest) = Manifest::read(&dir) else {
                continue;
            };
            let name = read_utf8(&dir.join("theme.toml"), TOML_LIMIT, Symlinks::Reject)
                .ok()
                .and_then(|source| toml::from_str(&source).ok())
                .map(|table| Theme::parse(&table).name)
                .unwrap_or_default();
            let preview = dir.join("preview.png");
            let own = manifest.owner.is_empty();
            let card = Card {
                origin: if own { Origin::Console } else { Origin::Store },
                theme: if own {
                    manifest.repo.clone()
                } else {
                    String::new()
                },
                owner: manifest.owner,
                repo: manifest.repo,
                name,
                stars: manifest.stars,
                branch: manifest.branch,
                pushed: manifest.date,
                preview: preview.is_file().then_some(preview),
            };
            map.insert(card.folder(), manifest.tree);
            cards.push(card);
        }
        cards.sort_by_key(|card| card.folder());
        (map, cards)
    }
    /// The installed store themes and the newest content id of each: its
    /// latest release's (or branch's) tree, as the details read it. From
    /// GitHub when `look` (answers saved within the hour are used as they
    /// are), else only as last saved. The flag tells GitHub answered.
    pub fn latest(&self, look: bool) -> (Reply, bool) {
        let (installed, cards) = self.records();
        let mut answered = false;
        let mut kept = |url: String, name: String| {
            if !look {
                return self.github.kept(&name);
            }
            let (saved, problem) = self.github.saved(&url, &name, false);
            answered |= problem.is_none();
            saved.map(|(body, _)| body)
        };
        let mut latest = BTreeMap::new();
        for card in cards.iter().filter(|c| c.origin == Origin::Store) {
            let (folder, repo) = (
                card.folder(),
                format!("{API}/repos/{}/{}", card.owner, card.repo),
            );
            let release = kept(
                format!("{repo}/releases/latest"),
                format!("{folder}/release.json"),
            );
            let release: Value = release
                .and_then(|body| serde_json::from_slice(&body).ok())
                .unwrap_or(Value::Null);
            let reference = release["tag_name"]
                .as_str()
                .unwrap_or(&card.branch)
                .to_owned();
            if !name_ok(&reference) {
                continue;
            }
            let tree = kept(
                format!("{repo}/git/trees/{reference}?recursive=1"),
                format!("{folder}/tree-{reference}.json"),
            )
            .and_then(|body| serde_json::from_slice::<Value>(&body).ok());
            if let Some(sha) = tree
                .as_ref()
                .and_then(|t| t["sha"].as_str())
                .filter(|s| name_ok(s))
            {
                latest.insert(folder, sha.to_owned());
            }
        }
        (Reply::Latest(installed, latest), answered)
    }
    /// Downloads the release (or branch) the details showed, checks it and
    /// swaps it into the themes folder in one rename.
    pub fn install(&self, detail: &Detail) -> Result<(), &'static str> {
        self.install_watched(detail, &mut |_| {})
    }
    /// As `install`, telling `report` where it is: the download with its
    /// bytes (the details' size as the total, the tarball being close to
    /// it), then checking, then installing.
    pub fn install_watched(
        &self,
        detail: &Detail,
        report: &mut dyn FnMut(Progress),
    ) -> Result<(), &'static str> {
        let card = &detail.card;
        if card.origin == Origin::Card {
            return self.install_from_card(detail, report);
        }
        if !card_ok(card) || !name_ok(&detail.reference) {
            return Err("store.invalid");
        }
        let target = self.themes.join(card.folder());
        let ours = Manifest::read(&target).is_some();
        if target.exists() && !ours {
            return Err("store.name_taken");
        }
        let url = format!(
            "{CODELOAD}/{}/{}/tar.gz/{}",
            card.owner, card.repo, detail.reference
        );
        if self.github.cancelled() {
            return Err("store.cancelled");
        }
        let mut meter = Meter::new(detail.size);
        report(Progress {
            step: 0,
            transfer: Some(meter.read(0)),
        });
        let tarball = match self.github.get_watched(&url, TARBALL_LIMIT, &mut |bytes| {
            report(Progress {
                step: 0,
                transfer: Some(meter.read(bytes)),
            })
        }) {
            Ok(Some(body)) => body,
            Err("store.cancelled") => return Err("store.cancelled"),
            Err("store.offline") => return Err("store.download_failed"),
            _ => return Err("store.failed"),
        };
        report(Progress {
            step: 1,
            transfer: None,
        });
        let staging = self.staging()?;
        extract(&tarball, staging.path())?;
        let manifest = Manifest {
            owner: card.owner.clone(),
            repo: card.repo.clone(),
            branch: card.branch.clone(),
            reference: detail.reference.clone(),
            tree: detail.tree.clone(),
            date: detail.date.clone(),
            stars: card.stars,
        };
        self.place(staging, manifest, report)
    }
    fn staging(&self) -> Result<tempfile::TempDir, &'static str> {
        fs::create_dir_all(&self.themes)
            .and_then(|()| {
                tempfile::Builder::new()
                    .prefix(".store-")
                    .tempdir_in(&self.themes)
            })
            .map_err(|_| "store.failed")
    }
    /// Checks the unpacked theme and swaps it in under its manifest's name.
    fn place(
        &self,
        staging: tempfile::TempDir,
        mut manifest: Manifest,
        report: &mut dyn FnMut(Progress),
    ) -> Result<(), &'static str> {
        let fail = |_: io::Error| "store.failed";
        let target = self.themes.join(manifest.folder());
        let ours = Manifest::read(&target).is_some();
        if target.exists() && !ours {
            return Err("store.name_taken");
        }
        let source = read_utf8(
            &staging.path().join("theme.toml"),
            TOML_LIMIT,
            Symlinks::Reject,
        )
        .map_err(|_| "store.invalid")?;
        let files = files(staging.path());
        Detail::describe(Card::default(), &source, &files, "0").map_err(|_| "store.invalid")?;
        if manifest.date.is_empty() {
            manifest.date = now_day();
        }
        let text = toml::to_string(&manifest).map_err(|_| "store.failed")?;
        report(Progress {
            step: 2,
            transfer: None,
        });
        fs::write(staging.path().join(MANIFEST), text).map_err(fail)?;
        if self.github.cancelled() {
            return Err("store.cancelled");
        }
        // The old version moves aside (onto an empty folder) and goes away
        // only once the new one is in place.
        let old = tempfile::Builder::new()
            .prefix(".store-old-")
            .tempdir_in(&self.themes)
            .map_err(fail)?;
        if ours {
            fs::rename(&target, old.path()).map_err(fail)?;
        }
        if let Err(error) = fs::rename(staging.path(), &target) {
            if ours {
                let _ = fs::rename(old.path(), &target);
            }
            return Err(fail(error));
        }
        Ok(())
    }
    /// Deletes a theme the store installed; any other folder is refused.
    pub fn remove(&self, folder: &str) -> Result<(), &'static str> {
        let target = self.themes.join(folder);
        if folder.contains('/') || Manifest::read(&target).is_none() {
            return Err("store.failed");
        }
        let fail = |_: io::Error| "store.failed";
        let trash = tempfile::Builder::new()
            .prefix(".store-old-")
            .tempdir_in(&self.themes)
            .map_err(fail)?;
        fs::rename(&target, trash.path()).map_err(fail)
    }
    /// One request of the store lane. `active` is the saved theme, which
    /// cannot be removed; `queue` collects cards still to decorate.
    pub fn handle(&self, action: Action, active: &str, queue: &mut VecDeque<Card>) -> Vec<Reply> {
        self.handle_watched(action, active, queue, &mut |_| {})
    }
    /// As `handle`; an install tells `report` its progress while it runs.
    pub fn handle_watched(
        &self,
        action: Action,
        active: &str,
        queue: &mut VecDeque<Card>,
        report: &mut dyn FnMut(Reply),
    ) -> Vec<Reply> {
        // A B that came after the install it was meant for stops nothing else.
        if !matches!(action, Action::Install(_)) {
            self.github.cancelled();
        }
        match action {
            Action::List(Tab::Installed, _) => {
                self.to_look(queue);
                vec![self.installed()]
            }
            Action::List(tab, refresh) => {
                let listed = self.list(tab, refresh);
                if let Reply::Listed { cards, .. } = &listed {
                    *queue = cards.iter().cloned().collect();
                }
                self.to_look(queue);
                vec![self.installed(), listed]
            }
            Action::Open(card) => {
                vec![Reply::Detail(
                    card.folder(),
                    self.detail(&card).map(Box::new),
                )]
            }
            Action::Install(detail) => {
                let done = self
                    .install_watched(&detail, &mut |progress| report(Reply::Progress(progress)))
                    .map(|()| "store.installed_ok");
                if let Some(problem) = done.err().filter(|p| *p != "store.cancelled") {
                    log::warn!(
                        "Theme store install of {} failed: {problem}",
                        detail.card.folder()
                    );
                }
                vec![self.installed(), Reply::Done(done)]
            }
            // `Cancel` is raised by the settings worker on its own, and `Use`
            // is the boot screens': neither is queued here.
            Action::Cancel | Action::Use(_) => Vec::new(),
            Action::Remove(folder) if folder == active => {
                vec![Reply::Done(Err("store.active_theme"))]
            }
            Action::Remove(folder) => {
                let done = self.remove(&folder).map(|()| "store.removed");
                vec![self.installed(), Reply::Done(done)]
            }
        }
    }
}
