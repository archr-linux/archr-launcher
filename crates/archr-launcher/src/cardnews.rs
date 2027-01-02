//! "3 itens novos no cartão": themes, modules and boot screens the person
//! copied to a games card are told once, wherever the launcher is open.
//! Only names, sizes and dates are read here, never a file's contents.
use crate::{modules, paths::Paths, screenstore, themestore};
use archr_ui::{
    i18n::I18n,
    toast::{Category, Kind, Toast},
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver},
    time::Duration,
};

/// After the first frame and the lists; then a few directory reads at a time.
const FIRST: Duration = Duration::from_secs(8);
const EVERY: Duration = Duration::from_secs(10);
/// Files told that are remembered.
const KEPT: usize = 600;

/// How many new themes, modules and boot screens.
pub type Counts = [usize; 3];

/// The files told already, and those still being watched.
pub struct News {
    file: PathBuf,
    told: Vec<String>,
    last: BTreeSet<String>,
    /// The files there at the last look, and how many looks found just them.
    files: Vec<String>,
    looks: u8,
}
impl News {
    pub fn new(paths: &Paths) -> Self {
        let file = paths.store.join("card-seen");
        let told = fs::read_to_string(&file).unwrap_or_default();
        Self {
            file,
            told: told.lines().map(str::to_owned).collect(),
            last: BTreeSet::new(),
            files: Vec::new(),
            looks: 0,
        }
    }
    /// The folders hold something else, or did at the look before: only then
    /// is it worth reading what each file is.
    pub fn changed(&mut self, files: Vec<String>) -> bool {
        if files != self.files {
            (self.files, self.looks) = (files, 0);
        }
        self.looks = self.looks.saturating_add(1);
        self.looks <= 2
    }
    /// What is on the cards now, by kind. Something new counts once two
    /// looks found it alike: until then it may still be arriving.
    pub fn look(&mut self, found: [Vec<String>; 3]) -> Option<Counts> {
        let mut counts = [0; 3];
        let mut new = BTreeSet::new();
        for (kind, stamps) in found.into_iter().enumerate() {
            for stamp in stamps {
                let line = format!("{kind} {stamp}");
                if !self.told.contains(&line) && new.insert(line) {
                    counts[kind] += 1;
                }
            }
        }
        let steady = !new.is_empty() && new == self.last;
        self.last.clone_from(&new);
        if !steady {
            return None;
        }
        self.told.extend(new);
        let extra = self.told.len().saturating_sub(KEPT);
        self.told.drain(..extra);
        self.keep(&self.file);
        Some(counts)
    }
    fn keep(&self, file: &Path) {
        let text = self.told.join("\n");
        let kept = archr_io::atomic_publish(file, false, |out| {
            std::io::Write::write_all(out, text.as_bytes())
        });
        if let Err(error) = kept {
            log::warn!("{}: {error}", file.display());
        }
    }
}

/// Watches the cards in a thread of its own.
pub fn watch(paths: &Paths) -> Option<Receiver<Counts>> {
    let (out, news) = channel();
    let paths = paths.clone();
    let started = std::thread::Builder::new()
        .name("launcher-card-news".into())
        .spawn(move || {
            let themes = themestore::Shop::production(
                paths.cache.join("store"),
                paths.at(crate::appearance::USER_THEMES),
            )
            .with_card(&paths);
            let dirs = modules::registry::Dirs::new(&paths.store)
                .with_shipped(paths.at(modules::store::SHIPPED));
            let cache = paths.cache.join("store/modules");
            let modules = modules::store::Shop::production(cache, dirs).with_card(&paths);
            let screens = screenstore::Shop::production(&paths);
            let game = paths.at("/run/archr/current-game");
            let mut news = News::new(&paths);
            std::thread::sleep(FIRST);
            loop {
                let files = || [themes.files(), modules.files(), screens.waiting()].concat();
                if !game.exists() && news.changed(files()) {
                    let found = [themes.waiting(), modules.waiting(), screens.waiting()];
                    if let Some(counts) = news.look(found) {
                        if out.send(counts).is_err() {
                            return;
                        }
                    }
                }
                std::thread::sleep(EVERY);
            }
        });
    match started {
        Ok(_) => Some(news),
        Err(error) => {
            log::warn!("Cannot watch the games card: {error}");
            None
        }
    }
}

pub fn toast(catalog: &I18n, counts: Counts) -> Toast {
    let said = |key: &str, count: usize| {
        catalog.plural(key, count as f64, &[("count", &count.to_string())])
    };
    let kinds = [
        "toast.card_themes",
        "toast.card_modules",
        "toast.card_screens",
    ];
    let mut parts: Vec<String> = kinds
        .iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|(key, count)| said(key, count))
        .collect();
    let last = parts.pop().unwrap_or_default();
    let what = if parts.is_empty() {
        last
    } else {
        let and = [("a", parts.join(", ")), ("b", last)];
        catalog.format("toast.card_and", &[("a", &and[0].1), ("b", &and[1].1)])
    };
    let title = said("toast.card_items", counts.iter().sum());
    // Beside the stores' own news: the storage notices start switched off.
    Toast::new(Kind::Card, Category::Updates, title)
        .detail(catalog.format("toast.card_install", &[("what", &what)]))
}
