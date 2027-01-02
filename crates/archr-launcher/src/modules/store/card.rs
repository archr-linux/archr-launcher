//! Modules the person put in `roms/modules` of a games card: the release's
//! `.tar.gz`, a repository's archive or a folder. A file whose SHA-256 is on
//! the signed reviewed list is that very release, wherever it came from;
//! anything else installs as not reviewed.
use super::{
    plain, registry, same_digest, saved_reviewed, Card, Installed, Manifest, Offer, Package, Shop,
    StoreReply, Tab, CARD, ENTRIES, EXTRACTED_LIMIT, TARBALL_LIMIT, TOML_LIMIT,
};
use crate::{
    card::{folders, items, Item},
    github::{unpack, Rules, IMAGE_LIMIT},
    modules::{manifest, system_app},
    screenstore::prune,
};
use archr_io::{read_bytes, Symlinks};
use archr_ui::{progress::Progress, settings::store::newer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, fs, path::PathBuf};

const LOOK: &str = "look.json";
const PREVIEW: &str = "preview.png";
/// Items whose texts are kept.
const KEPT: usize = 80;

/// What was found in an item, kept until its file changes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Seen {
    /// Locale key of why it cannot be installed.
    problem: String,
    root: String,
    /// `sha256:<hex>` of a file, `card:<stamp>` of a folder.
    digest: String,
    size: u64,
}
impl Seen {
    fn problem(&self) -> Option<&'static str> {
        match self.problem.as_str() {
            "" => None,
            "store.damaged" => Some("store.damaged"),
            "modules.too_big" => Some("modules.too_big"),
            _ => Some("modules.invalid"),
        }
    }
}
/// An item that can be installed.
struct Found {
    item: Item,
    seen: Seen,
    manifest: Manifest,
    /// Its module.toml as in the file.
    source: Vec<u8>,
    preview: Option<PathBuf>,
}

impl Shop {
    fn items(&self) -> Vec<Item> {
        self.paths.as_ref().map_or_else(Vec::new, |paths| {
            items(&folders(paths, "modules"), manifest::FILE)
        })
    }
    fn place_of(&self, item: &Item) -> PathBuf {
        self.github.cache.join("card").join(item.stamp())
    }
    fn seen(&self, item: &Item) -> Option<Seen> {
        let path = self.place_of(item).join(LOOK);
        let body = read_bytes(&path, 4096, Symlinks::Reject).ok()?;
        serde_json::from_slice(&body).ok()
    }
    /// Reads an item and keeps what the pages show of it.
    fn look(&self, item: &Item) -> Result<Seen, &'static str> {
        if let Some(seen) = self.seen(item) {
            return Ok(seen);
        }
        let dir = self.place_of(item);
        let seen = match self.read(item, &dir) {
            // A card pulled out meanwhile says nothing of the file.
            Err("screens.card_gone") => return Err("screens.card_gone"),
            Err(problem) => Seen {
                problem: super::module_key(problem).into(),
                ..Seen::default()
            },
            Ok(seen) => seen,
        };
        if let Ok(body) = serde_json::to_vec(&seen) {
            self.github.keep(&dir.join(LOOK), &body);
        }
        prune(&self.github.cache.join("card"), KEPT);
        Ok(seen)
    }
    fn read(&self, item: &Item, dir: &std::path::Path) -> Result<Seen, &'static str> {
        let mut size = 0;
        if !item.is_folder() {
            size = fs::metadata(&item.path)
                .map_err(|_| "screens.card_gone")?
                .len();
            if size > TARBALL_LIMIT {
                return Err("store.too_big");
            }
        }
        let wanted = [(manifest::FILE, TOML_LIMIT), (PREVIEW, IMAGE_LIMIT)];
        let look = item.look(manifest::FILE, &wanted)?;
        let source = look.bodies.get(manifest::FILE).ok_or("store.invalid")?;
        parse(source).ok_or("store.invalid")?;
        let whole: u64 = look.files.iter().map(|(_, n)| n).sum();
        if look.files.len() > ENTRIES || whole > EXTRACTED_LIMIT {
            return Err("store.too_big");
        }
        self.github.keep(&dir.join(manifest::FILE), source);
        if let Some(picture) = look.bodies.get(PREVIEW) {
            self.github.keep_picture(&dir.join(PREVIEW), picture);
        }
        Ok(Seen {
            problem: String::new(),
            root: look.root,
            digest: match item.is_folder() {
                true => format!("card:{}", item.stamp()),
                false => item.digest()?,
            },
            size: if item.is_folder() { whole } else { size },
        })
    }
    fn known(&self, item: Item, seen: Seen) -> Option<Found> {
        let dir = self.place_of(&item);
        let path = dir.join(manifest::FILE);
        let source = read_bytes(&path, TOML_LIMIT, Symlinks::Reject).ok()?;
        let preview = dir.join(PREVIEW);
        Some(Found {
            manifest: parse(&source)?,
            preview: preview.is_file().then_some(preview),
            item,
            seen,
            source,
        })
    }
    fn find(&self, name: &str) -> Result<Found, &'static str> {
        let item = self
            .items()
            .into_iter()
            .find(|i| i.name == name)
            .ok_or("screens.card_gone")?;
        let seen = self.look(&item)?;
        match seen.problem() {
            Some(problem) => Err(problem),
            None => self.known(item, seen).ok_or("modules.invalid"),
        }
    }
    /// The reviewed repository this package is a release of.
    fn sealed(&self, digest: &str) -> Option<String> {
        saved_reviewed(&self.dirs, &self.review_key)
            .ok()?
            .modules
            .into_iter()
            .find(|(_, d)| same_digest(d, digest))
            .map(|(repo, _)| repo)
    }
    /// The project reviews this repository's releases.
    pub(super) fn trusted(&self, source: &str) -> bool {
        saved_reviewed(&self.dirs, &self.review_key)
            .is_ok_and(|list| list.modules.iter().any(|(repo, _)| repo == source))
    }
    /// The version on this console of the module `manifest` is.
    fn version_here(&self, manifest: &Manifest) -> Option<String> {
        let records = self.records();
        let record = records.modules.get(&manifest.id);
        let dir = self.dirs.module(&manifest.id);
        if dir.exists() {
            let here = registry::Installed::read(&dir, "en").manifest;
            return Some(here.map(|m| m.version).unwrap_or_default());
        }
        // A system app is on without a module of its own.
        (manifest.runtime == manifest::Runtime::System && system_app::enabled(None, record))
            .then(|| manifest.version.clone())
    }
    /// The card's modules to install, without those the console has as new;
    /// the flag tells it was looked into.
    fn on_card(&self) -> Vec<(Card, bool)> {
        let items = self.items();
        items.iter().filter_map(|item| self.shown(item)).collect()
    }
    /// What tells each file there, whatever it is.
    pub fn files(&self) -> Vec<String> {
        self.items().iter().map(Item::stamp).collect()
    }
    /// What tells each of them, for the notice of new ones; not those that
    /// cannot be installed.
    pub fn waiting(&self) -> Vec<String> {
        let items = self.items();
        items
            .iter()
            .filter(|item| self.seen(item).is_none_or(|s| s.problem().is_none()))
            .filter(|item| self.shown(item).is_some())
            .map(Item::stamp)
            .collect()
    }
    fn shown(&self, item: &Item) -> Option<(Card, bool)> {
        let bare = Card {
            repo: item.name.clone(),
            name: item.title(),
            on_card: true,
            ..Card::default()
        };
        let Some(seen) = self.seen(item) else {
            return Some((bare, false));
        };
        if seen.problem().is_some() {
            return Some((bare, true));
        }
        let found = self.known(item.clone(), seen)?;
        let manifest = &found.manifest;
        let here = self.version_here(manifest);
        if here.is_some_and(|version| !newer(&manifest.version, &version)) {
            return None;
        }
        let language = self.lang();
        let name = plain(manifest.name.as_ref(), &language);
        let card = Card {
            id: manifest.id.clone(),
            name: if name.is_empty() {
                manifest.id.clone()
            } else {
                name
            },
            description: plain(manifest.description.as_ref(), &language),
            icon: manifest.icon.clone().unwrap_or_default(),
            version: manifest.version.clone(),
            reviewed: self.sealed(&found.seen.digest).is_some(),
            ..bare
        };
        Some((card, true))
    }
    /// The Installed tab: the store's modules on this console and what the
    /// games card has to install. One with a newer version on the card shows
    /// once, as that update.
    pub(super) fn here(&self) -> Vec<Card> {
        let card: Vec<Card> = self.on_card().into_iter().map(|(card, _)| card).collect();
        let mut cards = Vec::new();
        for installed in self.installed() {
            match card.iter().find(|c| c.id == installed.id) {
                Some(newer) => cards.push(newer.clone()),
                None => cards.push(installed),
            }
        }
        let rest = card.into_iter().filter(|c| !cards.contains(c));
        let rest: Vec<Card> = rest.collect();
        cards.extend(rest);
        cards
    }
    /// Puts the items not looked into yet before the other cards.
    pub(super) fn to_look(&self, queue: &mut VecDeque<Card>) {
        queue.retain(|card| !card.on_card);
        for (card, seen) in self.on_card().into_iter().rev() {
            if !seen {
                queue.push_front(card);
            }
        }
    }
    /// What a queued card still lacks: its texts from GitHub, or what is in
    /// a file of the games card, which may turn out to be installed.
    pub fn fill(&self, card: &Card) -> Option<StoreReply> {
        if !card.on_card {
            return self.decorate(card).map(StoreReply::Card);
        }
        let item = self.items().into_iter().find(|i| i.name == card.repo);
        if let Some(Err(problem)) = item.map(|item| self.look(&item)) {
            log::warn!("{} on the games card: {problem}", card.repo);
        }
        Some(self.list(Tab::Installed, false))
    }
    /// The permission page of an item, or of a module installed from one.
    pub(super) fn card_offer(&self, card: &Card) -> Result<Offer, &'static str> {
        if !card.on_card {
            return self.installed_offer(card);
        }
        let found = self.find(&card.repo)?;
        let repo = self.sealed(&found.seen.digest);
        let from = Package {
            reviewed: repo.is_some(),
            source: repo.unwrap_or_else(|| CARD.into()),
            size: found.seen.size,
            digest: found.seen.digest,
        };
        let mut offer = self.describe(card, &found.manifest, from, found.preview);
        if offer.card.name.is_empty() {
            offer.card.name = offer.card.id.clone();
        }
        Ok(offer)
    }
    /// The page of a module that is here, from its own files: the card's may
    /// be gone, and the store's asks for a network.
    pub(super) fn installed_offer(&self, card: &Card) -> Result<Offer, &'static str> {
        let language = self.lang();
        let module = registry::Installed::read(&self.dirs.module(&card.id), &language);
        let manifest = module.manifest.as_ref().ok_or("modules.invalid")?;
        let records = self.records();
        let record = records
            .modules
            .get(&card.id)
            .filter(|r| card.owner.is_empty() || r.source == card.source())
            .ok_or("modules.invalid")?;
        let from = Package {
            source: record.source.clone(),
            size: size(&self.dirs.module(&card.id)),
            digest: record.digest.clone(),
            reviewed: self
                .sealed(&record.digest)
                .is_some_and(|repo| repo == record.source),
        };
        let mut offer = self.describe(card, manifest, from, None);
        // A module's own catalog is there now.
        offer.card.name = super::text(&module, manifest.name.as_ref(), &language);
        offer.card.description = super::text(&module, manifest.description.as_ref(), &language);
        Ok(offer)
    }
    pub(super) fn install_from_card(
        &self,
        offer: &Offer,
        report: &mut dyn FnMut(Progress),
    ) -> Result<Installed, &'static str> {
        // Here the unpacker's failure is this console's storage, not GitHub.
        let here = |problem| match problem {
            "store.failed" => "store.copy_failed",
            problem => problem,
        };
        let step = |step| Progress {
            step,
            transfer: None,
        };
        report(step(0));
        let found = self.find(&offer.card.repo)?;
        // The package the user saw, not one copied over it since.
        if found.manifest.id != offer.card.id || found.seen.digest != offer.digest {
            return Err("store.file_changed");
        }
        let (item, root) = (&found.item, found.seen.root.as_str());
        if !offer.reviewed {
            report(step(1));
            let from = (CARD.to_owned(), offer.digest.clone());
            return self
                .land(&found.manifest, &found.source, from, &|into, rules| {
                    item.unpack(root, into, rules)
                })
                .map_err(here);
        }
        // The badge is for these very bytes: hashed and unpacked as one.
        let tarball = read_bytes(&item.path, TARBALL_LIMIT, Symlinks::Reject)
            .map_err(|_| "screens.card_gone")?;
        report(step(1));
        let hex: String = Sha256::digest(&tarball)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let digest = format!("sha256:{hex}");
        let repo = self
            .sealed(&digest)
            .filter(|_| same_digest(&digest, &offer.digest))
            .ok_or("store.file_changed")?;
        report(step(2));
        let id = found.manifest.id.as_str();
        self.land(
            &found.manifest,
            &found.source,
            (repo, digest),
            &|into, rules| {
                let rules = Rules {
                    top: Some(id),
                    ..*rules
                };
                unpack(&tarball, into, &rules)
            },
        )
        .map_err(here)
    }
}
fn parse(source: &[u8]) -> Option<Manifest> {
    let text = std::str::from_utf8(source).ok()?;
    manifest::parse(text).ok().map(|(manifest, _)| manifest)
}
/// Bytes of a module's files.
fn size(dir: &std::path::Path) -> u64 {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?, e.path())))
        .map(|(meta, path)| {
            if meta.is_dir() {
                size(&path)
            } else {
                meta.len()
            }
        })
        .sum()
}
