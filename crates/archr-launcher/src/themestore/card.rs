//! Themes the person put in `roms/themes` of a games card: as downloaded
//! from the site or from GitHub, unpacked, or copied from another console.
use super::{
    now_day, Manifest, Shop, EXTRACTED_LIMIT, MANIFEST, MAX_ENTRIES, RULES, SCREENSHOTS, TOML_LIMIT,
};
use crate::{
    card::{folders, items, Item},
    github::{name_ok, owner_ok, Repo, IMAGE_LIMIT},
    screenstore::prune,
};
use archr_io::{read_bytes, read_utf8, Symlinks};
use archr_ui::{
    layout::Names,
    progress::Progress,
    settings::store::{newer, Card, Detail, Origin, Reply},
    Theme,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
};

const TOML: &str = "theme.toml";
const LOOK: &str = "look.json";
/// Items whose pictures and texts are kept.
const KEPT: usize = 80;
/// What the plain downloads of a branch end in.
const BRANCHES: [&str; 2] = ["-main", "-master"];

/// What was found in an item, kept until its file changes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Seen {
    /// Locale key of why it cannot be installed.
    problem: String,
    root: String,
    top: String,
    commit: String,
    files: Vec<(String, u64)>,
    /// Owner, repository, branch and content id, in a folder copied from
    /// a console.
    origin: Option<(String, String, String, String)>,
}
impl Seen {
    fn problem(&self) -> Option<&'static str> {
        match self.problem.as_str() {
            "" => None,
            "store.damaged" => Some("store.damaged"),
            "store.too_big" => Some("store.too_big"),
            _ => Some("store.invalid"),
        }
    }
}

fn same_place(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |p: &Path| fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
    id(a).is_some_and(|a| Some(a) == id(b))
}
fn version(source: &str) -> String {
    toml::from_str::<toml::Table>(source)
        .ok()
        .and_then(|t| Some(t.get("version")?.as_str()?.to_owned()))
        .unwrap_or_default()
}
/// The repository in "owner-repo": one the catalogue knows, else where the
/// usual names of a theme begin, else after the first dash. A wrong guess
/// is put right by `Shop::correct`; the folder is the same either way.
fn split(prefix: &str, known: &[Repo]) -> Option<Repo> {
    if let Some(repo) = known
        .iter()
        .find(|r| format!("{}-{}", r.owner, r.repo) == prefix)
    {
        return Some(repo.clone());
    }
    let at = prefix.find("-archr-").or_else(|| prefix.find('-'))?;
    let (owner, repo) = (&prefix[..at], &prefix[at + 1..]);
    (owner_ok(owner) && name_ok(repo)).then(|| Repo {
        owner: owner.into(),
        repo: repo.into(),
        branch: "HEAD".into(),
        ..Repo::default()
    })
}
/// A folder name from what the person called it.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || "._".contains(c) {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut out = out.trim_matches(['-', '.']);
    for end in BRANCHES {
        out = out.strip_suffix(end).unwrap_or(out);
    }
    let out: String = out.chars().take(60).collect();
    if name_ok(&out) {
        out
    } else {
        "theme".into()
    }
}

impl Shop {
    fn items(&self) -> Vec<Item> {
        let Some(paths) = &self.paths else {
            return Vec::new();
        };
        // automount shows the launcher's own folder there: a theme in it is
        // on the console already.
        items(&folders(paths, "themes"), TOML)
            .into_iter()
            .filter(|i| !(i.is_folder() && same_place(&i.path, &self.themes.join(&i.name))))
            .collect()
    }
    fn place_of(&self, item: &Item) -> PathBuf {
        self.github.cache.join("card").join(item.stamp())
    }
    fn seen(&self, item: &Item) -> Option<Seen> {
        let path = self.place_of(item).join(LOOK);
        let body = read_bytes(&path, 4 << 20, Symlinks::Reject).ok()?;
        serde_json::from_slice(&body).ok()
    }
    /// Reads an item and keeps what the pages show of it.
    fn look(&self, item: &Item) -> Result<Seen, &'static str> {
        if let Some(seen) = self.seen(item) {
            return Ok(seen);
        }
        let pictures: Vec<String> = ["preview.png".to_owned()]
            .into_iter()
            .chain((1..=SCREENSHOTS).map(|n| format!("screenshots/{n}.png")))
            .collect();
        let mut wanted = vec![(TOML, TOML_LIMIT)];
        wanted.extend(pictures.iter().map(|p| (p.as_str(), IMAGE_LIMIT)));
        let dir = self.place_of(item);
        let seen = match item.look(TOML, &wanted) {
            // A card pulled out meanwhile says nothing of the file.
            Err("screens.card_gone") => return Err("screens.card_gone"),
            Err(problem) => Seen {
                problem: problem.into(),
                ..Seen::default()
            },
            Ok(look) => {
                let source = look.bodies.get(TOML).map(Vec::as_slice).unwrap_or_default();
                self.github.keep(&dir.join(TOML), source);
                for name in &pictures {
                    if let Some(body) = look.bodies.get(name) {
                        let path = dir.join(name.replace('/', "-"));
                        self.github.keep_picture(&path, body);
                    }
                }
                let text = std::str::from_utf8(source).unwrap_or("");
                let whole = Detail::describe(Card::default(), text, &look.files, "0").is_ok();
                let big = look.files.iter().map(|(_, n)| n).sum::<u64>() > EXTRACTED_LIMIT * 2
                    || look.files.len() > MAX_ENTRIES;
                Seen {
                    problem: match (whole, big) {
                        (false, _) => "store.invalid".into(),
                        (_, true) => "store.too_big".into(),
                        _ => String::new(),
                    },
                    origin: item
                        .is_folder()
                        .then(|| item.path.join(&look.root).join(MANIFEST))
                        .and_then(|at| read_utf8(&at, 4096, Symlinks::Reject).ok())
                        .and_then(|text| toml::from_str::<Manifest>(&text).ok())
                        .filter(|m| owner_ok(&m.owner) && name_ok(&m.repo) && name_ok(&m.tree))
                        .map(|m| (m.owner, m.repo, m.branch, m.tree)),
                    root: look.root,
                    top: look.top,
                    commit: look.commit,
                    files: look.files,
                }
            }
        };
        if let Ok(body) = serde_json::to_vec(&seen) {
            self.github.keep(&dir.join(LOOK), &body);
        }
        prune(&self.github.cache.join("card"), KEPT);
        Ok(seen)
    }
    /// The theme an item is: GitHub's when its names say so, else its own.
    fn identity(&self, item: &Item, seen: &Seen, known: &[Repo]) -> Manifest {
        let made = |r: Repo, tree: String| Manifest {
            reference: r.branch.clone(),
            owner: r.owner,
            repo: r.repo,
            branch: r.branch,
            stars: r.stars,
            tree,
            ..Manifest::default()
        };
        if let Some((owner, repo, branch, tree)) = seen.origin.clone() {
            let repo = Repo {
                owner,
                repo,
                branch,
                ..Repo::default()
            };
            return made(repo, tree);
        }
        let tree = if seen.commit.is_empty() {
            format!("card-{}", item.stamp())
        } else {
            seen.commit.clone()
        };
        // "owner-repo-8667cb5", as GitHub's own archives are named.
        let packed = seen.top.rsplit_once('-').filter(|(_, sha)| {
            (7..=40).contains(&sha.len())
                && sha.bytes().all(|b| b.is_ascii_hexdigit())
                && (seen.commit.starts_with(sha) || item.is_folder())
        });
        if let Some(repo) = packed.and_then(|(prefix, _)| split(prefix, known)) {
            return made(repo, tree);
        }
        // "repo-main", as a repository's page names them.
        let plain = known
            .iter()
            .filter(|r| {
                seen.top
                    .strip_prefix(r.repo.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
            })
            .max_by_key(|r| r.repo.len());
        if let Some(repo) = plain {
            return made(repo.clone(), tree);
        }
        let stem = if item.is_folder() {
            item.name.as_str()
        } else {
            item.name.split('.').next().unwrap_or_default()
        };
        let mut name = slug(if seen.top.is_empty() { stem } else { &seen.top });
        // Never over one of the system's own.
        let system = self.paths.as_ref().is_some_and(|paths| {
            let themes = paths.at(crate::appearance::SYSTEM_THEMES);
            themes.join(&name).exists()
        });
        if system {
            name.push_str("-card");
        }
        Manifest {
            repo: name,
            tree,
            ..Manifest::default()
        }
    }
    /// The card's themes to install, without those the console has as new;
    /// the flag tells it was looked into.
    pub(super) fn on_card(&self) -> Vec<(Card, bool)> {
        let items = self.items();
        if items.is_empty() {
            return Vec::new();
        }
        let known = self.github.known();
        items
            .iter()
            .filter_map(|item| self.shown(item, &known))
            .collect()
    }
    /// What tells each file there, whatever it is.
    pub fn files(&self) -> Vec<String> {
        self.items().iter().map(Item::stamp).collect()
    }
    /// What tells each of them, for the notice of new ones; not those that
    /// cannot be installed.
    pub fn waiting(&self) -> Vec<String> {
        let items = self.items();
        if items.is_empty() {
            return Vec::new();
        }
        let known = self.github.known();
        let good = |item: &&Item| self.seen(item).is_none_or(|s| s.problem().is_none());
        items
            .iter()
            .filter(good)
            .filter(|item| self.shown(item, &known).is_some())
            .map(Item::stamp)
            .collect()
    }
    fn shown(&self, item: &Item, known: &[Repo]) -> Option<(Card, bool)> {
        let plain = Card {
            repo: item.name.clone(),
            name: Names::plain(&item.title()),
            origin: Origin::Card,
            ..Card::default()
        };
        let Some(seen) = self.seen(item) else {
            return Some((plain, false));
        };
        if seen.problem().is_some() {
            return Some((plain, true));
        }
        let dir = self.place_of(item);
        let source = read_utf8(&dir.join(TOML), TOML_LIMIT, Symlinks::Reject).ok()?;
        let identity = self.identity(item, &seen, known);
        if self.has(&identity, &source).is_some() {
            return None;
        }
        let name = toml::from_str(&source).ok().map(|t| Theme::parse(&t).name);
        let preview = dir.join("preview.png");
        let card = Card {
            name: name.unwrap_or(plain.name),
            preview: preview.is_file().then_some(preview),
            theme: identity.folder(),
            ..plain
        };
        Some((card, true))
    }
    /// The console's copy when this one brings nothing newer.
    fn has(&self, identity: &Manifest, source: &str) -> Option<Manifest> {
        let dir = self.themes.join(identity.folder());
        let here = Manifest::read(&dir)?;
        let ours = read_utf8(&dir.join(TOML), TOML_LIMIT, Symlinks::Reject).ok()?;
        (here.tree == identity.tree || !newer(&version(source), &version(&ours))).then_some(here)
    }
    /// Themes in the launcher's folder that the store did not put there.
    pub(super) fn by_hand(&self) -> Vec<Card> {
        if self.paths.is_none() {
            return Vec::new();
        }
        fs::read_dir(&self.themes)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
            .filter(|(name, dir)| !name.starts_with('.') && Manifest::read(dir).is_none())
            .filter_map(|(name, dir)| {
                let source = read_utf8(&dir.join(TOML), TOML_LIMIT, Symlinks::Reject).ok()?;
                let preview = dir.join("preview.png");
                Some(Card {
                    name: Theme::parse(&toml::from_str(&source).ok()?).name,
                    preview: preview.is_file().then_some(preview),
                    origin: Origin::Console,
                    theme: name.clone(),
                    repo: name,
                    ..Card::default()
                })
            })
            .collect()
    }
    /// Puts the items not looked into yet before the other covers.
    pub(super) fn to_look(&self, queue: &mut VecDeque<Card>) {
        queue.retain(|card| card.origin != Origin::Card);
        for (card, seen) in self.on_card().into_iter().rev() {
            if !seen {
                queue.push_front(card);
            }
        }
    }
    /// What a queued card still lacks: the cover from GitHub, or what is in
    /// a file of the games card, which may turn out to be installed.
    pub fn fill(&self, card: &Card) -> Option<Reply> {
        if card.origin != Origin::Card {
            return self.decorate(card).map(Reply::Card);
        }
        self.github.cancelled();
        let item = self.items().into_iter().find(|i| i.name == card.repo);
        if let Some(Err(problem)) = item.map(|item| self.look(&item)) {
            log::warn!("{} on the games card: {problem}", card.repo);
        }
        Some(self.installed())
    }
    fn find(&self, card: &Card) -> Result<(Item, Seen), &'static str> {
        let item = self
            .items()
            .into_iter()
            .find(|i| i.name == card.repo)
            .ok_or("screens.card_gone")?;
        let seen = self.look(&item)?;
        match seen.problem() {
            Some(problem) => Err(problem),
            None => Ok((item, seen)),
        }
    }
    pub(super) fn card_detail(&self, card: &Card) -> Result<Detail, &'static str> {
        let (item, seen) = self.find(card)?;
        let dir = self.place_of(&item);
        let source = read_utf8(&dir.join(TOML), TOML_LIMIT, Symlinks::Reject)
            .map_err(|_| "store.invalid")?;
        let identity = self.identity(&item, &seen, &self.github.known());
        let card = Card {
            theme: identity.folder(),
            ..card.clone()
        };
        let mut detail = Detail::describe(card, &source, &seen.files, env!("CARGO_PKG_VERSION"))
            .map_err(|_| "store.invalid")?;
        detail.images = ["preview.png".to_owned()]
            .into_iter()
            .chain((1..=SCREENSHOTS).map(|n| format!("screenshots-{n}.png")))
            .map(|name| dir.join(name))
            .filter(|path| path.is_file())
            .collect();
        detail.card.preview = detail.images.first().cloned();
        detail.tree = match self.has(&identity, &source) {
            Some(here) => here.tree,
            None => identity.tree,
        };
        Ok(detail)
    }
    pub(super) fn install_from_card(
        &self,
        detail: &Detail,
        report: &mut dyn FnMut(Progress),
    ) -> Result<(), &'static str> {
        // The writer's own failure is the console's storage here, not GitHub.
        let here = |problem| match problem {
            "store.failed" => "store.copy_failed",
            problem => problem,
        };
        if self.github.cancelled() {
            return Err("store.cancelled");
        }
        report(Progress::default());
        let (item, seen) = self.find(&detail.card)?;
        let identity = self.identity(&item, &seen, &self.github.known());
        let target = self.themes.join(identity.folder());
        if target.exists() && Manifest::read(&target).is_none() {
            return Err("store.name_taken");
        }
        let staging = self.staging().map_err(here)?;
        item.unpack(&seen.root, staging.path(), &RULES)
            .map_err(here)?;
        report(Progress {
            step: 1,
            transfer: None,
        });
        let manifest = Manifest {
            date: now_day(),
            ..identity
        };
        self.place(staging, manifest, report).map_err(here)
    }
    /// A theme installed from the card whose owner was guessed wrong takes
    /// the catalogue's word for it; the folder's name is the same.
    pub(super) fn correct(&self, repos: &[Repo]) {
        for repo in repos {
            let dir = self.themes.join(format!("{}-{}", repo.owner, repo.repo));
            let Some(manifest) = Manifest::read(&dir) else {
                continue;
            };
            if manifest.owner == repo.owner && manifest.branch != "HEAD" {
                continue;
            }
            let right = Manifest {
                owner: repo.owner.clone(),
                repo: repo.repo.clone(),
                branch: repo.branch.clone(),
                reference: repo.branch.clone(),
                stars: repo.stars,
                ..manifest
            };
            if let Ok(text) = toml::to_string(&right) {
                self.github.keep(&dir.join(MANIFEST), text.as_bytes());
            }
        }
    }
}
