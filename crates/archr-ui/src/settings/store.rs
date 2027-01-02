//! Theme store (Loja-temas, Loja-tema) and the boot screens' (Loja-telas): what
//! people publish on GitHub, browsed, installed and removed. Pure state and
//! input; the host fetches and installs.
use super::{Effect, Id, Page, Settings};
use crate::{layout::Names, state::Button, HintButton, Theme};
use std::{collections::BTreeMap, path::PathBuf, time::SystemTime};

/// The GitHub topic that lists a repository in the theme store.
pub const TOPIC: &str = "archr-launcher-theme";
/// And in the boot screens'.
pub const SCREEN_TOPIC: &str = "archr-boot-screen";
/// Folder of the system's own boot screen, which is always there.
pub const SYSTEM_SCREEN: &str = "-.";

/// The two stores that share these pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shelf {
    #[default]
    Themes,
    Screens,
}
impl Shelf {
    pub fn topic(self) -> &'static str {
        match self {
            Self::Themes => TOPIC,
            Self::Screens => SCREEN_TOPIC,
        }
    }
    /// A store text in this shelf's own words; most are the same in both.
    pub fn key(self, key: &'static str) -> &'static str {
        if self == Self::Themes {
            return key;
        }
        match key {
            "store.installed" => "screens.installed",
            "store.installed_badge" => "screens.installed_badge",
            "store.images" => "screens.frames",
            "store.empty" => "screens.empty",
            "store.searching" => "screens.searching",
            "store.remove_question" => "screens.remove_question",
            "store.remove_detail" => "screens.remove_detail",
            "store.offline_detail" => "screens.offline_detail",
            key => key,
        }
    }
    fn pages(self) -> (Page, Page) {
        match self {
            Self::Themes => (Page::Store, Page::StoreTheme),
            Self::Screens => (Page::Screens, Page::Screen),
        }
    }
    fn ask(self, action: Action) -> Effect {
        match self {
            Self::Themes => Effect::Store(action),
            Self::Screens => Effect::Screens(action),
        }
    }
}
/// Cards per grid row.
pub const COLUMNS: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Popular,
    Recent,
    Installed,
}
impl Tab {
    pub const ALL: [Self; 3] = [Self::Popular, Self::Recent, Self::Installed];
    pub fn key(self) -> &'static str {
        match self {
            Self::Popular => "store.popular",
            Self::Recent => "store.recent",
            Self::Installed => "store.installed",
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

/// Where what a card shows comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    /// GitHub, installed or not.
    #[default]
    Store,
    /// A file or folder of the games card, to install from.
    Card,
    /// Already on the console, and GitHub knows nothing of it.
    Console,
}

/// One repository on the grid, or what else `origin` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub owner: String,
    pub repo: String,
    /// The theme's own name once its theme.toml is known.
    pub name: Names,
    pub stars: u64,
    pub branch: String,
    /// Last push, `YYYY-MM-DD`.
    pub pushed: String,
    /// preview.png on disk, once downloaded.
    pub preview: Option<PathBuf>,
    pub origin: Origin,
    /// Without an owner: the themes folder it is, or installs to.
    pub theme: String,
}
impl Card {
    pub fn folder(&self) -> String {
        if self.theme.is_empty() {
            format!("{}-{}", self.owner, self.repo)
        } else {
            self.theme.clone()
        }
    }
    /// Not from GitHub: the system's own, or a file of the games card.
    pub fn local(&self) -> bool {
        self.owner.is_empty()
    }
    pub fn title(&self, language: &str) -> &str {
        self.name.get(language).unwrap_or(&self.repo)
    }
}

/// The details page (Loja-tema).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detail {
    pub card: Card,
    pub description: Names,
    pub author: String,
    pub version: String,
    /// Release or last push, `YYYY-MM-DD`.
    pub date: String,
    pub views: Vec<Names>,
    /// Locale keys of what the theme brings.
    pub includes: Vec<&'static str>,
    /// Bytes an install writes.
    pub size: u64,
    pub license: String,
    /// preview.png, then the screenshots, on disk.
    pub images: Vec<PathBuf>,
    /// What an install downloads (a release tag or the default branch) and
    /// the id of that content, which tells an update apart.
    pub reference: String,
    pub tree: String,
    /// `min_launcher` asks for a newer launcher than this one.
    pub too_new: bool,
    /// A boot screen's animation on disk, for this console's panel: it plays
    /// over the first picture, and full screen with Y.
    pub clip: Option<PathBuf>,
    /// Tenths of a second of its intro and of a round of its loop.
    pub tenths: (u32, u32),
    /// The shapes it was made for ("4:3", "16:9").
    pub shapes: Vec<&'static str>,
}

/// A theme's clip is kept up to this size; a larger one is left out (the
/// theme's still picture shows in its place).
pub const CLIP_LIMIT: u64 = 8 << 20;

/// Files an install keeps, by path and size; everything else in the
/// repository is ignored.
pub fn allowed(path: &str, size: u64) -> bool {
    const EXTENSIONS: [&str; 13] = [
        "toml", "png", "jpg", "jpeg", "webp", "svg", "ttf", "otf", "ogg", "wav", "txt", "md", "mp4",
    ];
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".mp4") && size > CLIP_LIMIT {
        return false;
    }
    // A sound is short (1 MiB); the theme's music (`music/`) up to 8 MiB.
    let audio = lower.ends_with(".ogg") || lower.ends_with(".wav");
    let music = lower.starts_with("music/") && lower.ends_with(".ogg");
    if audio
        && size
            > if music {
                crate::sounds::MAX_MUSIC_BYTES
            } else {
                1 << 20
            }
    {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let upper = name.to_ascii_uppercase();
    !path
        .split('/')
        .any(|part| part.is_empty() || part.starts_with('.'))
        && (matches!(upper.as_str(), "LICENSE" | "LICENCE" | "COPYING")
            || name.rsplit_once('.').is_some_and(|(stem, ext)| {
                !stem.is_empty() && EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
            }))
}

/// Short printable metadata text: at most `limit` characters, a longer
/// one cut to end in "…".
fn short(table: &toml::Table, key: &str, limit: usize) -> String {
    let text: Vec<char> = table
        .get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let text: String = text.iter().collect::<String>().trim().to_owned();
    if text.chars().count() <= limit {
        return text;
    }
    let cut: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// `wanted` (as `1.2` or `1.2.3`) is newer than `ours`.
pub fn newer(wanted: &str, ours: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.split('.')
            .map(|p| p.trim().parse().unwrap_or(0))
            .collect()
    };
    let (mut a, mut b) = (parts(wanted), parts(ours));
    a.resize(3, 0);
    b.resize(3, 0);
    a > b
}

impl Detail {
    /// The details of `card` from its theme.toml and the files an install would
    /// keep (`path`, bytes). Fails when theme.toml is not a theme.
    pub fn describe(
        card: Card,
        source: &str,
        files: &[(String, u64)],
        launcher: &str,
    ) -> Result<Self, String> {
        let table: toml::Table = toml::from_str(source).map_err(|e| e.to_string())?;
        let theme = Theme::parse(&table);
        if theme.name.get("en").is_none() {
            return Err("theme.toml has no name".into());
        }
        let kept: Vec<&(String, u64)> = files.iter().filter(|(p, n)| allowed(p, *n)).collect();
        let has = |test: &dyn Fn(&str) -> bool| kept.iter().any(|(p, _)| test(p));
        let lower = |p: &str| p.to_ascii_lowercase();
        let mut includes = vec!["store.colors"];
        for (key, found) in [
            (
                "store.fonts",
                has(&|p| lower(p).ends_with(".ttf") || lower(p).ends_with(".otf")),
            ),
            ("store.layout", table.contains_key("view")),
            ("store.art", has(&|p| p.starts_with("systems/"))),
            ("store.icons", has(&|p| p.starts_with("icons/"))),
            ("store.sounds", has(&|p| p.starts_with("sounds/"))),
        ] {
            if found {
                includes.push(key);
            }
        }
        let min = short(&table, "min_launcher", 16);
        Ok(Self {
            card: Card {
                name: theme.name.clone(),
                ..card
            },
            description: Names::parse(table.get("description"), "description").truncated(200),
            author: short(&table, "author", 120),
            version: short(&table, "version", 24),
            date: String::new(),
            views: theme.views().into_iter().map(|(_, names)| names).collect(),
            includes,
            size: kept.iter().map(|(_, size)| size).sum(),
            license: short(&table, "license", 80),
            images: Vec::new(),
            reference: String::new(),
            tree: String::new(),
            too_new: !min.is_empty() && newer(&min, launcher),
            ..Self::default()
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Show a tab; `true` asks GitHub again instead of the saved list.
    List(Tab, bool),
    Open(Box<Card>),
    Install(Box<Detail>),
    /// Remove the theme folder.
    Remove(String),
    /// Boot screens: this folder's shows when the console starts.
    Use(String),
    /// Stop the install under way (its download).
    Cancel,
}

/// An install's steps, as its progress window names them: from GitHub, and
/// from a file of the games card.
pub const INSTALL_STEPS: [&str; 3] = [
    "store.step_download",
    "store.step_check",
    "store.step_install",
];
pub const COPY_STEPS: [&str; 3] = ["store.step_copy", "store.step_check", "store.step_install"];

/// Host answers.
#[derive(Clone, Debug)]
pub enum Reply {
    Listed {
        tab: Tab,
        cards: Vec<Card>,
        /// Locale key of a failure; `cards` may still be a saved list.
        problem: Option<&'static str>,
        fetched: Option<SystemTime>,
    },
    /// A card's name and cover arrived.
    Card(Card),
    /// The details of the theme in that folder.
    Detail(String, Result<Box<Detail>, &'static str>),
    /// Themes installed by the store, by folder with their content id.
    Installed(BTreeMap<String, String>, Vec<Card>),
    /// Folder of the boot screen in use and its name.
    Active(String, Names),
    /// Where a running install is (step, bytes).
    Progress(crate::progress::Progress),
    /// An install or removal ended; the key names the outcome.
    Done(Result<&'static str, &'static str>),
    /// The installed store themes (as `Installed`) and the newest content
    /// id the store offers for each (the START menu's badge).
    Latest(BTreeMap<String, String>, BTreeMap<String, String>),
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    pub shelf: Shelf,
    pub tab: Tab,
    pub cards: [Vec<Card>; 3],
    /// Store themes on this device: folder and content id.
    pub installed: BTreeMap<String, String>,
    /// A list or details request is in flight.
    pub loading: bool,
    /// Locale key of the last failure.
    pub problem: Option<&'static str>,
    pub fetched: Option<SystemTime>,
    pub detail: Option<Detail>,
    /// Folder of the theme whose details are open.
    pub opened: String,
    /// The image shown large on the details page.
    pub image: usize,
    /// Locale key while an install or removal runs.
    pub working: Option<&'static str>,
    /// The running install's progress, for its window.
    pub progress: Option<crate::progress::Progress>,
    /// B was pressed: the download stops, the window says so until it ends.
    pub cancelling: bool,
    pub confirm_remove: bool,
    /// Boot screens: the folder in use, its name, and whether the open one
    /// plays over the whole screen (Y).
    pub active: String,
    pub active_name: Names,
    pub trying: bool,
    /// The newest content id the store last showed for installed themes.
    pub latest: BTreeMap<String, String>,
    /// Just opened: without a network it shows the Installed tab, where the
    /// games card's files are.
    pub landing: bool,
    /// The tab it landed from, asked for again when the store next opens.
    pub landed: Option<Tab>,
}
impl Store {
    /// Installed themes the store has something newer for.
    pub fn outdated(&self) -> usize {
        self.updates().len()
    }
    /// Those themes: folder and the newer content id.
    pub fn updates(&self) -> Vec<(String, String)> {
        self.installed
            .iter()
            .filter_map(|(folder, tree)| {
                let latest = self.latest.get(folder).filter(|l| *l != tree)?;
                Some((folder.clone(), latest.clone()))
            })
            .collect()
    }
    pub fn cards(&self) -> &[Card] {
        &self.cards[self.tab.index()]
    }
    /// The details' main action: install, update or use.
    pub fn action(&self) -> Option<&'static str> {
        let detail = self.detail.as_ref()?;
        let folder = detail.card.folder();
        let latest = self.installed.get(&folder) == Some(&detail.tree) || detail.card.local();
        if detail.card.origin == Origin::Console {
            return Some("store.use");
        }
        if self.shelf == Shelf::Screens && latest {
            return Some(if folder == self.active {
                "screens.in_use"
            } else {
                "store.use"
            });
        }
        Some(match self.installed.get(&folder) {
            Some(tree) if *tree == detail.tree => "store.use",
            Some(_) => "store.update",
            None => "store.install",
        })
    }
    pub fn is_installed(&self, card: &Card) -> bool {
        self.installed.contains_key(&card.folder())
    }
    /// The running install's steps.
    pub fn steps(&self) -> &'static [&'static str; 3] {
        match &self.detail {
            Some(d) if d.card.origin == Origin::Card => &COPY_STEPS,
            _ => &INSTALL_STEPS,
        }
    }
}

impl Settings {
    /// The store whose page is open.
    pub fn shop(&self) -> &Store {
        match self.page() {
            Page::Screens | Page::Screen => &self.screens,
            _ => &self.store,
        }
    }
    /// What the grid says of a card that is on this console or on the games
    /// card, and whether there is something to do about it.
    pub fn store_badge(&self, card: &Card) -> Option<(&'static str, bool)> {
        let store = self.shop();
        let folder = card.folder();
        if card.origin == Origin::Card {
            return Some(if store.installed.contains_key(&folder) {
                ("store.update_badge", true)
            } else {
                ("store.on_card", true)
            });
        }
        let active = match store.shelf {
            Shelf::Themes => self.value(Id::Theme) == folder,
            Shelf::Screens => store.active == folder,
        };
        if active {
            return Some(("screens.in_use", false));
        }
        // A boot screen of one's own plays straight from the card.
        if store.shelf == Shelf::Screens && card.local() && folder != SYSTEM_SCREEN {
            return Some(("store.on_card", true));
        }
        (card.local() || store.is_installed(card))
            .then(|| (store.shelf.key("store.installed_badge"), false))
    }
    /// The boot screen playing over everything (Y on its page).
    pub fn trying(&self) -> Option<&std::path::Path> {
        let store = self.shop();
        store
            .detail
            .as_ref()
            .filter(|_| store.trying && self.page() == Page::Screen)
            .and_then(|d| d.clip.as_deref())
    }
    fn shop_mut(&mut self, shelf: Shelf) -> &mut Store {
        match shelf {
            Shelf::Themes => &mut self.store,
            Shelf::Screens => &mut self.screens,
        }
    }
    fn list(&mut self, shelf: Shelf, tab: Tab, refresh: bool) -> Effect {
        let store = self.shop_mut(shelf);
        store.shelf = shelf;
        store.tab = tab;
        store.loading = true;
        store.problem = None;
        shelf.ask(Action::List(tab, refresh))
    }
    pub(super) fn open_store(&mut self) -> Effect {
        self.open(Page::Store);
        self.arrive(Shelf::Themes)
    }
    pub(crate) fn open_screens(&mut self) -> Effect {
        self.open(Page::Screens);
        self.arrive(Shelf::Screens)
    }
    fn arrive(&mut self, shelf: Shelf) -> Effect {
        let store = self.shop_mut(shelf);
        store.landing = true;
        let tab = store.landed.take().unwrap_or(store.tab);
        self.list(shelf, tab, false)
    }
    /// "Use now": the theme chosen, shown and saved at once, then back on
    /// the Appearance page under the store (a store opened from START
    /// walked through it). Saving does not wait for B: Settings may close
    /// another way, and the choice must stay.
    pub(super) fn use_theme(&mut self, folder: String) -> Effect {
        let _ = self.choose_theme(folder.clone());
        if let Some(at) = self
            .stack
            .iter()
            .position(|(page, _)| *page == Page::Appearance)
        {
            self.stack.truncate(at + 1);
            self.cursor = self.stack[at].1;
            if self.entry.is_some_and(|depth| depth > self.stack.len()) {
                self.entry = None;
            }
        }
        // What the page opened with is now this: B saves nothing again.
        self.appearance_saved = self.appearance();
        self.pending = Some(Id::Theme);
        Effect::UseTheme(folder)
    }
    /// The store theme in use: on screen or saved.
    fn active_theme(&self, folder: &str) -> bool {
        self.value(Id::Theme) == folder || self.appearance_saved.theme == folder
    }
    pub(super) fn store_input(&mut self, button: Button) -> Option<Effect> {
        let shelf = self.shop().shelf;
        let store = self.shop_mut(shelf);
        // The screen playing as at start: any button puts the page back.
        if std::mem::take(&mut store.trying) {
            return Some(Effect::None);
        }
        if store.working.is_some() {
            if button == Button::B && store.working == Some("store.installing") && !store.cancelling
            {
                store.cancelling = true;
                return Some(shelf.ask(Action::Cancel));
            }
            return Some(Effect::None);
        }
        if store.confirm_remove {
            store.confirm_remove = false;
            let folder = store.detail.as_ref().map(|d| d.card.folder());
            return Some(match (button, folder) {
                (Button::A, Some(folder)) => {
                    store.working = Some("store.removing");
                    shelf.ask(Action::Remove(folder))
                }
                _ => Effect::None,
            });
        }
        match self.page() {
            Page::Store | Page::Screens => Some(self.grid_input(shelf, button)),
            Page::StoreTheme | Page::Screen => Some(self.detail_input(shelf, button)),
            _ => None,
        }
    }
    fn grid_input(&mut self, shelf: Shelf, button: Button) -> Effect {
        let (shown, count) = (self.shop().tab, self.shop().cards().len());
        let tab = shown.index();
        let column = self.cursor % COLUMNS;
        // The grid has COLUMNS cards a row. The d-pad and the shoulders send
        // the same L/R: they walk the row, and past its edge change the tab.
        match button {
            Button::Up if self.cursor >= COLUMNS => self.cursor -= COLUMNS,
            Button::Down if self.cursor / COLUMNS < count.saturating_sub(1) / COLUMNS => {
                self.cursor = (self.cursor + COLUMNS).min(count - 1);
            }
            Button::L if column > 0 => self.cursor -= 1,
            Button::R if column + 1 < COLUMNS && self.cursor + 1 < count => self.cursor += 1,
            Button::L | Button::R => {
                let step = if button == Button::L { 2 } else { 1 };
                self.cursor = 0;
                let store = self.shop_mut(shelf);
                (store.landing, store.landed) = (false, None);
                return self.list(shelf, Tab::ALL[(tab + step) % 3], false);
            }
            Button::Y => return self.list(shelf, shown, true),
            Button::A => {
                let Some(card) = self.shop().cards().get(self.cursor).cloned() else {
                    return Effect::None;
                };
                let store = self.shop_mut(shelf);
                store.detail = None;
                store.opened = card.folder();
                store.image = 0;
                store.loading = true;
                store.problem = None;
                self.open(shelf.pages().1);
                return shelf.ask(Action::Open(Box::new(card)));
            }
            Button::B => return self.back(),
            _ => {}
        }
        Effect::None
    }
    fn detail_input(&mut self, shelf: Shelf, button: Button) -> Effect {
        let Some(detail) = self.shop().detail.clone() else {
            return if button == Button::B {
                self.back()
            } else {
                Effect::None
            };
        };
        let folder = detail.card.folder();
        match button {
            Button::L | Button::R if !detail.images.is_empty() => {
                let len = detail.images.len();
                let step = if button == Button::L { len - 1 } else { 1 };
                let store = self.shop_mut(shelf);
                store.image = (store.image + step) % len;
            }
            Button::A => match self.shop().action() {
                Some("screens.in_use") => {}
                Some("store.use") if shelf == Shelf::Screens => {
                    self.shop_mut(shelf).working = Some("pad.working");
                    return shelf.ask(Action::Use(folder));
                }
                Some("store.use") => return self.use_theme(folder),
                _ if detail.too_new => self.fail(None, "store.too_new".into()),
                _ => {
                    let store = self.shop_mut(shelf);
                    store.working = Some("store.installing");
                    store.progress = Some(crate::progress::Progress::default());
                    store.cancelling = false;
                    return shelf.ask(Action::Install(Box::new(detail)));
                }
            },
            Button::X if self.shop().installed.contains_key(&folder) => {
                if shelf == Shelf::Screens && self.screens.active == folder {
                    self.fail(None, "screens.active".into());
                } else if shelf == Shelf::Themes && self.active_theme(&folder) {
                    self.fail(None, "store.active_theme".into());
                } else {
                    self.shop_mut(shelf).confirm_remove = true;
                }
            }
            Button::Y if detail.clip.is_some() => self.shop_mut(shelf).trying = true,
            Button::B => return self.back(),
            _ => {}
        }
        Effect::None
    }
    pub(super) fn store_hints(&self) -> &'static [(HintButton, &'static str)] {
        use HintButton::{Key, Pair};
        let store = self.shop();
        if store.working == Some("store.installing") && !store.cancelling {
            return &[(Key('B'), "hint.cancel")];
        }
        if store.working.is_some() {
            return &[];
        }
        if store.confirm_remove {
            return &[(Key('A'), "store.remove"), (Key('B'), "hint.cancel")];
        }
        if matches!(self.page(), Page::Store | Page::Screens) {
            return &[
                (Pair('L', 'R'), "store.tab"),
                (Key('A'), "store.view"),
                (Key('Y'), "store.refresh"),
                (Key('B'), "hint.back"),
            ];
        }
        let removable = store
            .detail
            .as_ref()
            .is_some_and(|d| store.installed.contains_key(&d.card.folder()));
        if store.shelf == Shelf::Screens {
            return match (store.action(), removable) {
                (Some("store.use"), true) => &[
                    (Pair('L', 'R'), "screens.frames"),
                    (Key('A'), "store.use"),
                    (Key('X'), "store.remove"),
                    (Key('Y'), "screens.try"),
                    (Key('B'), "hint.back"),
                ],
                (Some("store.use"), false) => &[
                    (Pair('L', 'R'), "screens.frames"),
                    (Key('A'), "store.use"),
                    (Key('Y'), "screens.try"),
                    (Key('B'), "hint.back"),
                ],
                (Some("screens.in_use"), _) => &[
                    (Pair('L', 'R'), "screens.frames"),
                    (Key('Y'), "screens.try"),
                    (Key('B'), "hint.back"),
                ],
                (Some("store.update"), _) => &[
                    (Pair('L', 'R'), "screens.frames"),
                    (Key('A'), "store.update"),
                    (Key('X'), "store.remove"),
                    (Key('Y'), "screens.try"),
                    (Key('B'), "hint.back"),
                ],
                (Some(_), _) => &[
                    (Pair('L', 'R'), "screens.frames"),
                    (Key('A'), "store.install"),
                    (Key('Y'), "screens.try"),
                    (Key('B'), "hint.back"),
                ],
                (None, _) => &[(Key('B'), "hint.back")],
            };
        }
        match (store.action(), removable) {
            (Some("store.use"), true) => &[
                (Pair('L', 'R'), "store.images"),
                (Key('A'), "store.use"),
                (Key('X'), "store.remove"),
                (Key('B'), "hint.back"),
            ],
            (Some("store.update"), true) => &[
                (Pair('L', 'R'), "store.images"),
                (Key('A'), "store.update"),
                (Key('X'), "store.remove"),
                (Key('B'), "hint.back"),
            ],
            (Some("store.use"), false) => &[
                (Pair('L', 'R'), "store.images"),
                (Key('A'), "store.use"),
                (Key('B'), "hint.back"),
            ],
            (Some(_), _) => &[
                (Pair('L', 'R'), "store.images"),
                (Key('A'), "store.install"),
                (Key('B'), "hint.back"),
            ],
            (None, _) => &[(Key('B'), "hint.back")],
        }
    }
    /// A host answer; stale ones (another tab, another theme) are dropped.
    pub fn store_reply(&mut self, reply: Reply) {
        self.shelf_reply(Shelf::Themes, reply);
    }
    pub fn screens_reply(&mut self, reply: Reply) {
        self.shelf_reply(Shelf::Screens, reply);
    }
    fn shelf_reply(&mut self, shelf: Shelf, reply: Reply) {
        let page = self.page();
        let (grid, details) = shelf.pages();
        let store = match shelf {
            Shelf::Themes => &mut self.store,
            Shelf::Screens => &mut self.screens,
        };
        match reply {
            Reply::Listed {
                tab,
                cards,
                problem,
                fetched,
            } => {
                if tab == store.tab {
                    store.loading = false;
                    store.problem = problem;
                    store.fetched = fetched;
                    if std::mem::take(&mut store.landing) && problem == Some("store.offline") {
                        store.landed = (tab != Tab::Installed).then_some(tab);
                        store.tab = Tab::Installed;
                    }
                }
                store.cards[tab.index()] = cards;
                if page == grid {
                    self.cursor = self.cursor.min(store.cards().len().saturating_sub(1));
                }
            }
            Reply::Card(card) => {
                for found in store.cards.iter_mut().flatten() {
                    if found.owner == card.owner && found.repo == card.repo {
                        found.name = card.name.clone();
                        found.preview = card.preview.clone();
                    }
                }
            }
            Reply::Detail(folder, result) => {
                // A late answer for a theme left behind is dropped.
                if page != details || store.detail.is_some() || folder != store.opened {
                    return;
                }
                store.loading = false;
                match result {
                    Ok(detail) => {
                        // Only GitHub tells what the newest one is.
                        if detail.card.origin == Origin::Store {
                            store.latest.insert(folder, detail.tree.clone());
                        }
                        store.detail = Some(*detail);
                    }
                    Err(key) => store.problem = Some(key),
                }
            }
            Reply::Active(folder, name) => {
                (store.active, store.active_name) = (folder, name);
            }
            Reply::Installed(installed, cards) if shelf == Shelf::Screens => {
                store.installed = installed;
                store.cards[Tab::Installed.index()] = cards;
                if store.tab == Tab::Installed {
                    store.loading = false;
                    store.problem = store.problem.filter(|key| *key == "store.offline");
                }
                if page == grid {
                    self.cursor = self.cursor.min(store.cards().len().saturating_sub(1));
                }
            }
            Reply::Installed(installed, cards) => {
                let themes = self.options.entry(Id::Theme).or_default();
                themes.retain(|t| installed.contains_key(t) || !store.installed.contains_key(t));
                for card in cards.iter().filter(|c| c.origin != Origin::Card) {
                    let folder = card.folder();
                    self.theme_names.insert(folder.clone(), card.name.clone());
                    if !themes.contains(&folder) {
                        themes.push(folder);
                    }
                }
                themes.sort();
                store.installed = installed;
                store.cards[Tab::Installed.index()] = cards;
                if store.tab == Tab::Installed {
                    store.loading = false;
                    store.problem = store.problem.filter(|key| *key == "store.offline");
                }
            }
            Reply::Latest(installed, latest) => {
                store.installed = installed;
                store.latest = latest;
            }
            Reply::Progress(progress) => {
                if store.working.is_some() {
                    store.progress = Some(progress);
                }
            }
            Reply::Done(result) => {
                store.working = None;
                store.progress = None;
                store.cancelling = false;
                match result {
                    Ok(key) => {
                        self.fail(None, key.into());
                        if matches!(key, "store.removed" | "screens.removed") && page == details {
                            self.back();
                        }
                    }
                    Err(key) => self.fail(None, key.into()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(owner: &str, repo: &str) -> Card {
        Card {
            owner: owner.into(),
            repo: repo.into(),
            branch: "main".into(),
            ..Card::default()
        }
    }
    fn store() -> Settings {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.open(Page::Appearance);
        assert_eq!(
            state.open_store(),
            Effect::Store(Action::List(Tab::Popular, false))
        );
        state.store_reply(Reply::Listed {
            tab: Tab::Popular,
            cards: vec![card("kaio", "neon"), card("ana", "papel")],
            problem: None,
            fetched: None,
        });
        state
    }
    fn detail(state: &mut Settings) -> Detail {
        let Effect::Store(Action::Open(card)) = state.handle(Button::A) else {
            panic!("no open");
        };
        let mut detail = Detail::describe(*card, "name = \"Neon\"\n", &[], "0.1.0").unwrap();
        detail.tree = "t1".into();
        detail.images = vec!["/a.png".into(), "/b.png".into()];
        state.store_reply(Reply::Detail(
            "ana-papel".into(),
            Ok(Box::new(Detail::default())),
        ));
        assert!(state.store.detail.is_none(), "another theme's late answer");
        state.store_reply(Reply::Detail(
            "kaio-neon".into(),
            Ok(Box::new(detail.clone())),
        ));
        detail
    }

    #[test]
    fn tabs_cycle_with_l_and_r_and_y_refreshes() {
        let mut state = store();
        // Two cards, one row: → walks to the last, and past it changes tab.
        state.handle(Button::R);
        assert_eq!(state.cursor, 1);
        assert_eq!(
            state.handle(Button::R),
            Effect::Store(Action::List(Tab::Recent, false))
        );
        assert_eq!(state.cursor, 0);
        assert_eq!(
            state.handle(Button::L),
            Effect::Store(Action::List(Tab::Popular, false))
        );
        assert_eq!(
            state.handle(Button::L),
            Effect::Store(Action::List(Tab::Installed, false))
        );
        assert_eq!(
            state.handle(Button::Y),
            Effect::Store(Action::List(Tab::Installed, true))
        );
        // A late answer for another tab never replaces what is shown.
        state.store_reply(Reply::Listed {
            tab: Tab::Popular,
            cards: Vec::new(),
            problem: Some("store.offline"),
            fetched: None,
        });
        assert!(state.store.loading && state.store.problem.is_none());
    }

    fn from_card(file: &str, theme: &str) -> Card {
        Card {
            repo: file.into(),
            name: Names::plain("Pixel"),
            origin: Origin::Card,
            theme: theme.into(),
            ..Card::default()
        }
    }
    fn by_hand(theme: &str) -> Card {
        Card {
            repo: theme.into(),
            origin: Origin::Console,
            theme: theme.into(),
            ..Card::default()
        }
    }
    fn offline(tab: Tab) -> Reply {
        Reply::Listed {
            tab,
            cards: Vec::new(),
            problem: Some("store.offline"),
            fetched: None,
        }
    }

    #[test]
    fn without_a_network_the_store_lands_on_what_is_here() {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.open(Page::Appearance);
        state.open_store();
        let cards = vec![from_card("Pixel.zip", "ana-pixel")];
        state.store_reply(Reply::Installed(BTreeMap::new(), cards.clone()));
        state.store_reply(offline(Tab::Popular));
        assert_eq!(state.store.tab, Tab::Installed);
        assert_eq!(state.store.problem, Some("store.offline"));
        assert!(!state.store.loading);
        assert_eq!(state.store.cards(), cards);
        // What is found in the files meanwhile does not hide the reason.
        state.store_reply(Reply::Installed(BTreeMap::new(), cards));
        assert_eq!(state.store.problem, Some("store.offline"));
        // Opened again it asks again for the tab nobody left.
        state.handle(Button::B);
        assert_eq!(
            state.open_store(),
            Effect::Store(Action::List(Tab::Popular, false))
        );
        state.store_reply(offline(Tab::Popular));
        assert_eq!(state.store.tab, Tab::Installed);
        // Once there the person chooses the tab, and stays in it.
        assert_eq!(
            state.handle(Button::L),
            Effect::Store(Action::List(Tab::Recent, false))
        );
        state.store_reply(offline(Tab::Recent));
        assert_eq!(state.store.tab, Tab::Recent);
        assert_eq!(state.store.problem, Some("store.offline"));
        state.handle(Button::R);
        state.handle(Button::B);
        assert_eq!(
            state.open_store(),
            Effect::Store(Action::List(Tab::Installed, false))
        );
    }

    #[test]
    fn a_theme_on_the_card_is_marked_installed_and_used() {
        let mut state = store();
        state.handle(Button::L);
        let item = from_card("Pixel.zip", "ana-pixel");
        let hand = by_hand("neon");
        let list = vec![hand.clone(), item.clone()];
        state.store_reply(Reply::Installed(BTreeMap::new(), list));
        assert_eq!(state.store_badge(&item), Some(("store.on_card", true)));
        assert_eq!(
            state.store_badge(&hand),
            Some(("store.installed_badge", false))
        );
        let themes = &state.options[&Id::Theme];
        assert!(themes.contains(&"neon".to_owned()));
        assert!(
            !themes.contains(&"ana-pixel".to_owned()),
            "not installed yet"
        );
        state.cursor = 1;
        let Effect::Store(Action::Open(card)) = state.handle(Button::A) else {
            panic!("no open");
        };
        let detail = Detail {
            card: *card,
            tree: "t1".into(),
            ..Detail::default()
        };
        state.store_reply(Reply::Detail(
            "ana-pixel".into(),
            Ok(Box::new(detail.clone())),
        ));
        assert_eq!(state.store.action(), Some("store.install"));
        assert_eq!(state.store.outdated(), 0);
        assert_eq!(
            state.handle(Button::A),
            Effect::Store(Action::Install(Box::new(detail)))
        );
        assert_eq!(state.store.steps()[0], "store.step_copy");
        let here = BTreeMap::from([("ana-pixel".to_owned(), "t1".to_owned())]);
        state.store_reply(Reply::Installed(here, vec![card_of("ana", "pixel")]));
        state.store_reply(Reply::Done(Ok("store.installed_ok")));
        assert_eq!(state.store.action(), Some("store.use"));
        assert!(state.options[&Id::Theme].contains(&"ana-pixel".to_owned()));
        state.handle(Button::A);
        assert_eq!(
            state.store_badge(&card_of("ana", "pixel")),
            Some(("screens.in_use", false))
        );
    }
    fn card_of(owner: &str, repo: &str) -> Card {
        card(owner, repo)
    }

    #[test]
    fn a_newer_file_on_the_card_says_update_and_never_counts_as_the_store_s() {
        let mut state = store();
        let here = BTreeMap::from([("ana-pixel".to_owned(), "old".to_owned())]);
        let item = from_card("Pixel.zip", "ana-pixel");
        let list = vec![card("ana", "pixel"), item.clone()];
        state.handle(Button::L);
        state.store_reply(Reply::Installed(here, list));
        assert_eq!(state.store_badge(&item), Some(("store.update_badge", true)));
        state.cursor = 1;
        state.handle(Button::A);
        state.store_reply(Reply::Detail(
            "ana-pixel".into(),
            Ok(Box::new(Detail {
                card: item,
                tree: "new".into(),
                ..Detail::default()
            })),
        ));
        assert_eq!(state.store.action(), Some("store.update"));
        assert_eq!(state.store.outdated(), 0);
    }

    #[test]
    fn a_theme_put_there_by_hand_is_used_and_not_removed() {
        let mut state = store();
        state.handle(Button::L);
        state.store_reply(Reply::Installed(BTreeMap::new(), vec![by_hand("neon")]));
        state.handle(Button::A);
        state.store_reply(Reply::Detail(
            "neon".into(),
            Ok(Box::new(Detail {
                card: by_hand("neon"),
                ..Detail::default()
            })),
        ));
        assert_eq!(state.store.action(), Some("store.use"));
        assert!(state.hints_have("store.use") && !state.hints_have("store.remove"));
        state.handle(Button::X);
        assert!(!state.store.confirm_remove);
        assert_eq!(state.handle(Button::A), Effect::UseTheme("neon".into()));
    }

    fn screens() -> Settings {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.open(Page::Appearance);
        assert_eq!(
            state.open_screens(),
            Effect::Screens(Action::List(Tab::Popular, false))
        );
        let system = Card {
            repo: ".".into(),
            ..Card::default()
        };
        assert_eq!(system.folder(), SYSTEM_SCREEN);
        state.screens_reply(Reply::Active(
            SYSTEM_SCREEN.into(),
            Names::plain("ArcherOS"),
        ));
        state.screens_reply(Reply::Installed(BTreeMap::new(), vec![system]));
        state.screens_reply(Reply::Listed {
            tab: Tab::Popular,
            cards: vec![card("kaio", "cartucho")],
            problem: None,
            fetched: None,
        });
        state
    }
    /// What the host answers to the open card.
    fn open_screen(state: &mut Settings, tree: &str) -> Detail {
        let Effect::Screens(Action::Open(card)) = state.handle(Button::A) else {
            panic!("no open");
        };
        let detail = Detail {
            card: *card,
            tree: tree.into(),
            images: vec!["/a.png".into(), "/b.png".into()],
            clip: Some("/a.anim".into()),
            ..Detail::default()
        };
        state.screens_reply(Reply::Detail(
            detail.card.folder(),
            Ok(Box::new(detail.clone())),
        ));
        detail
    }

    #[test]
    fn a_boot_screen_is_tried_installed_and_used() {
        let mut state = screens();
        let detail = open_screen(&mut state, "t1");
        assert_eq!(state.page(), Page::Screen);
        assert!(state.store.detail.is_none(), "the themes' page is another");
        assert_eq!(state.shop().action(), Some("store.install"));
        // Y plays it over the whole screen; any button ends that, and does
        // nothing else.
        assert_eq!(state.handle(Button::Y), Effect::None);
        assert!(state.screens.trying);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert!(!state.screens.trying && state.screens.working.is_none());
        assert_eq!(
            state.handle(Button::A),
            Effect::Screens(Action::Install(Box::new(detail.clone())))
        );
        let installed = BTreeMap::from([("kaio-cartucho".to_owned(), "t1".to_owned())]);
        state.screens_reply(Reply::Installed(installed, vec![detail.card.clone()]));
        state.screens_reply(Reply::Done(Ok("screens.installed_ok")));
        assert!(!state
            .options
            .get(&Id::Theme)
            .is_some_and(|t| t.contains(&"kaio-cartucho".to_owned())));
        assert_eq!(
            state.handle(Button::A),
            Effect::Screens(Action::Use("kaio-cartucho".into()))
        );
        // Until the answer comes, nothing asks for it again.
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.handle(Button::B), Effect::None);
        state.screens_reply(Reply::Active(
            "kaio-cartucho".into(),
            Names::plain("Cartucho"),
        ));
        state.screens_reply(Reply::Done(Ok("screens.used")));
        assert_eq!(state.page(), Page::Screen, "the page stays");
        assert_eq!(state.shop().action(), Some("screens.in_use"));
        assert_eq!(state.handle(Button::A), Effect::None);
        // In use it stays; once another is chosen it goes.
        state.handle(Button::X);
        assert!(!state.screens.confirm_remove);
        assert_eq!(state.error.as_ref().unwrap().1, "screens.active");
        state.screens_reply(Reply::Active(
            SYSTEM_SCREEN.into(),
            Names::plain("ArcherOS"),
        ));
        state.handle(Button::X);
        assert!(state.screens.confirm_remove);
        assert_eq!(
            state.handle(Button::A),
            Effect::Screens(Action::Remove("kaio-cartucho".into()))
        );
        state.screens_reply(Reply::Installed(BTreeMap::new(), Vec::new()));
        state.screens_reply(Reply::Done(Ok("screens.removed")));
        assert_eq!(state.page(), Page::Screens);
    }

    #[test]
    fn the_system_s_screen_and_the_card_s_are_used_but_never_removed() {
        let mut state = screens();
        state.screens_reply(Reply::Active(
            "kaio-cartucho".into(),
            Names::plain("Cartucho"),
        ));
        state.handle(Button::L);
        assert_eq!(state.screens.tab, Tab::Installed);
        let system = state.screens.cards()[0].clone();
        assert_eq!(
            state.store_badge(&system),
            Some(("screens.installed_badge", false))
        );
        let own = Card {
            repo: "Minha.anim".into(),
            ..Card::default()
        };
        assert_eq!(state.store_badge(&own), Some(("store.on_card", true)));
        open_screen(&mut state, "");
        assert_eq!(state.shop().action(), Some("store.use"));
        assert_eq!(state.handle(Button::X), Effect::None);
        assert!(!state.screens.confirm_remove);
        assert!(!state.hints_have("store.remove"));
        assert_eq!(
            state.handle(Button::A),
            Effect::Screens(Action::Use(SYSTEM_SCREEN.into()))
        );
        state.screens_reply(Reply::Active(
            SYSTEM_SCREEN.into(),
            Names::plain("ArcherOS"),
        ));
        assert_eq!(state.store_badge(&system), Some(("screens.in_use", false)));
    }
    impl Settings {
        fn hints_have(&self, key: &str) -> bool {
            self.store_hints().iter().any(|(_, k)| *k == key)
        }
    }

    #[test]
    fn install_then_use_now_drafts_the_theme_on_the_appearance_page() {
        let mut state = store();
        let detail = detail(&mut state);
        assert_eq!(state.page(), Page::StoreTheme);
        assert_eq!(state.store.action(), Some("store.install"));
        state.handle(Button::R);
        assert_eq!(state.store.image, 1);
        assert_eq!(
            state.handle(Button::A),
            Effect::Store(Action::Install(Box::new(detail.clone())))
        );
        assert_eq!(
            state.handle(Button::A),
            Effect::None,
            "busy while installing"
        );
        assert_eq!(
            state.store.progress,
            Some(crate::progress::Progress::default())
        );
        let moving = crate::progress::Progress {
            step: 0,
            transfer: Some(crate::progress::Transfer {
                done: 10,
                total: 40,
                per_second: 5,
            }),
        };
        state.store_reply(Reply::Progress(moving));
        assert_eq!(state.store.progress, Some(moving));
        // B stops the download once; the window stays until the host answers.
        assert_eq!(
            state.store_hints(),
            &[(HintButton::Key('B'), "hint.cancel")]
        );
        assert_eq!(state.handle(Button::B), Effect::Store(Action::Cancel));
        assert!(state.store.cancelling);
        assert_eq!(state.handle(Button::B), Effect::None);
        let mut installed = BTreeMap::new();
        installed.insert("kaio-neon".to_owned(), "t1".to_owned());
        state.store_reply(Reply::Installed(installed, vec![detail.card.clone()]));
        state.store_reply(Reply::Done(Ok("store.installed_ok")));
        assert_eq!(state.store.progress, None);
        assert!(!state.store.cancelling);
        assert!(state.options[&Id::Theme].contains(&"kaio-neon".to_owned()));
        assert_eq!(state.store.action(), Some("store.use"));
        // Installed and used: it comes whole, the last theme's accent gone.
        state.values.insert(Id::Accent, "pink".into());
        assert_eq!(
            state.handle(Button::A),
            Effect::UseTheme("kaio-neon".into())
        );
        assert_eq!(state.page(), Page::Appearance);
        assert_eq!(state.value(Id::Theme), "kaio-neon");
        assert_eq!(state.value(Id::Accent), Id::Accent.default_value());
        // Saved already: leaving saves nothing again.
        assert_eq!(state.appearance_saved.theme, "kaio-neon");
        assert_eq!(state.handle(Button::B), Effect::None);
    }

    /// Douglas's report: the store opened from START, a theme installed,
    /// "Use now", and the theme did not stay. It is chosen and saved at
    /// once, whatever closes Settings after.
    #[test]
    fn use_now_from_a_start_shortcut_saves_the_theme() {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.values.insert(Id::Theme, "default".into());
        assert_eq!(
            state.open_page(Page::Store),
            Effect::Store(Action::List(Tab::Popular, false))
        );
        state.store_reply(Reply::Listed {
            tab: Tab::Popular,
            cards: vec![card("kaio", "neon")],
            problem: None,
            fetched: None,
        });
        let Effect::Store(Action::Open(card)) = state.handle(Button::A) else {
            panic!("no open");
        };
        let mut detail = Detail::describe(*card, "name = \"Neon\"\n", &[], "0.1.0").unwrap();
        detail.tree = "t1".into();
        state.store_reply(Reply::Detail(
            "kaio-neon".into(),
            Ok(Box::new(detail.clone())),
        ));
        // Installed (simulated as the host answers an install).
        let mut installed = BTreeMap::new();
        installed.insert("kaio-neon".to_owned(), "t1".to_owned());
        state.store_reply(Reply::Installed(installed, vec![detail.card.clone()]));
        state.store_reply(Reply::Done(Ok("store.installed_ok")));
        assert_eq!(state.store.action(), Some("store.use"));
        assert_eq!(
            state.handle(Button::A),
            Effect::UseTheme("kaio-neon".into())
        );
        // Shown and saved: the theme in use and the one written are the new one.
        assert_eq!(state.value(Id::Theme), "kaio-neon");
        assert_eq!(state.appearance_saved.theme, "kaio-neon");
        assert_eq!(state.page(), Page::Appearance);
        // Leaving now (B to the categories, B to close) saves nothing else
        // and loses nothing.
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.value(Id::Theme), "kaio-neon");
    }

    #[test]
    fn a_newer_content_offers_an_update_and_the_active_theme_stays() {
        let mut state = store();
        let detail = detail(&mut state);
        let mut installed = BTreeMap::new();
        installed.insert("kaio-neon".to_owned(), "t0".to_owned());
        state.store_reply(Reply::Installed(installed, vec![detail.card.clone()]));
        assert_eq!(state.store.action(), Some("store.update"));
        // The details showed the newer content: the START menu counts it,
        // until the update is in.
        assert_eq!(state.store.outdated(), 1);
        let mut updated = BTreeMap::new();
        updated.insert("kaio-neon".to_owned(), detail.tree.clone());
        state.store_reply(Reply::Installed(updated.clone(), vec![detail.card.clone()]));
        assert_eq!(state.store.outdated(), 0);
        let mut newer = BTreeMap::new();
        newer.insert("kaio-neon".to_owned(), "t9".to_owned());
        state.store_reply(Reply::Latest(updated, newer));
        assert_eq!(state.store.outdated(), 1);
        state.values.insert(Id::Theme, "kaio-neon".into());
        assert_eq!(state.handle(Button::X), Effect::None);
        assert!(!state.store.confirm_remove);
        assert_eq!(state.error.as_ref().unwrap().1, "store.active_theme");
        state.values.insert(Id::Theme, "default".into());
        state.handle(Button::X);
        assert!(state.store.confirm_remove);
        assert_eq!(
            state.handle(Button::A),
            Effect::Store(Action::Remove("kaio-neon".into()))
        );
        state.store_reply(Reply::Installed(BTreeMap::new(), Vec::new()));
        state.store_reply(Reply::Done(Ok("store.removed")));
        assert!(!state.options[&Id::Theme].contains(&"kaio-neon".to_owned()));
        assert_eq!(state.page(), Page::Store);
    }

    #[test]
    fn details_come_from_theme_toml_and_the_kept_files() {
        let toml = "name = { en = \"Neon\", pt_BR = \"Néon\" }\n\
                    description = \"Rosa neon\"\nauthor = \"kaio\"\nversion = \"1.2.0\"\n\
                    license = \"CC BY 4.0\"\nmin_launcher = \"0.2\"\n\
                    [view.grade]\nname = \"Grade\"\n";
        let files = [
            ("theme.toml".to_owned(), 100),
            ("fonts/A.ttf".to_owned(), 1000),
            ("sounds/move.ogg".to_owned(), 10),
            ("Install.sh".to_owned(), 5000),
            (".github/x.md".to_owned(), 5000),
        ];
        let detail = Detail::describe(card("kaio", "neon"), toml, &files, "0.1.0").unwrap();
        assert_eq!(detail.card.title("pt_BR"), "Néon");
        assert_eq!(detail.author, "kaio");
        assert_eq!(
            detail.includes,
            [
                "store.colors",
                "store.fonts",
                "store.layout",
                "store.sounds"
            ]
        );
        assert_eq!(detail.size, 1110);
        assert_eq!(detail.views.len(), 3, "lista, vitrine and grade");
        assert!(detail.too_new);
        assert!(Detail::describe(card("a", "b"), "accent = \"#fff\"", &[], "1").is_err());
        assert!(Detail::describe(card("a", "b"), "name = ", &[], "1").is_err());
    }

    #[test]
    fn only_theme_files_are_allowed() {
        for ok in [
            "theme.toml",
            "fonts/A.TTF",
            "LICENSE",
            "screenshots/1.png",
            "X.jpeg",
            "systems/snes.webp",
        ] {
            assert!(allowed(ok, 1), "{ok}");
        }
        for no in [
            "Run.sh",
            ".hidden/a.png",
            "a/.b.png",
            "Lib.so",
            ".png",
            "a//b.png",
            "Makefile",
        ] {
            assert!(!allowed(no, 1), "{no}");
        }
        // Metadata longer than its room ends in "…", never cut mid-word
        // without a mark; an author with roles fits whole.
        let table: toml::Table = toml::from_str(
            "author = \"gerrykeys (original); ArcherOS (conversion)\"\nlicense = \"x\"",
        )
        .unwrap();
        assert_eq!(
            short(&table, "author", 120),
            "gerrykeys (original); ArcherOS (conversion)"
        );
        assert_eq!(short(&table, "author", 10), "gerrykeys…");
        // A theme's clip up to 8 MiB; a larger one is left out.
        assert!(allowed("videos/snes.mp4", CLIP_LIMIT));
        assert!(!allowed("videos/snes.mp4", CLIP_LIMIT + 1));
        assert!(newer("0.2", "0.1.9") && !newer("0.1", "0.1.0") && !newer("", "0.1.0"));
    }
    /// A theme made for the 0.2.0 launcher (Albedo: frame tint, default_view)
    /// is refused by an older one, which would draw it broken, and taken by
    /// this one.
    #[test]
    fn a_theme_for_a_newer_launcher_is_refused_by_an_older_one() {
        let toml = "name = \"Albedo\"\nmin_launcher = \"0.2.0\"\n";
        let card = || Card {
            owner: "archr-linux".into(),
            repo: "archr-theme-albedo".into(),
            branch: "main".into(),
            ..Card::default()
        };
        assert!(
            Detail::describe(card(), toml, &[], "0.1.0")
                .unwrap()
                .too_new
        );
        let ours = env!("CARGO_PKG_VERSION");
        assert!(!Detail::describe(card(), toml, &[], ours).unwrap().too_new);
    }
}
