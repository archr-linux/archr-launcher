//! Modules as the screens see them: what each one declared, already in the
//! launcher's language, and the live values it sent. Pure data: the host
//! (archr-launcher `modules`) loads, runs and talks to them (docs/modulos.md).
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// The Modules row of the library: the modules that are on and have a
/// Settings page, listed as the games of a system (docs/modulos.md).
pub const SYSTEM: &str = "@modules";

/// Start tiles in all, and per module.
pub const TILES: (usize, usize) = (4, 2);
/// Start shortcuts in all, and per module.
pub const SHORTCUTS: (usize, usize) = (2, 1);
/// Items of one quick menu in all, and per module.
pub const QUICK: (usize, usize) = (3, 1);
/// Start widgets in all, and per module.
pub const WIDGETS: (usize, usize) = (2, 1);
/// Items of one `list` row.
pub const ITEMS: usize = 20;
/// Cards of a `stats` row.
pub const STATS: usize = 3;
/// Choices a `value` row may get from `ui.update`.
pub const CHOICES: usize = 32;
/// Blocks of a page's side panel.
pub const ASIDE: usize = 3;

/// What choosing a tile or shortcut does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Opens the module's settings page with this index.
    Page(u8),
    Action(String),
}

/// A Start tile or shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub label: String,
    /// The module's own Lucide SVG, checked by the host.
    pub icon: Option<Arc<str>>,
    pub target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Game,
    System,
}

/// A quick menu (Y) item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quick {
    pub id: String,
    pub label: String,
    pub context: Context,
    /// Only on these systems; empty means all.
    pub systems: Vec<String>,
    pub action: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKind {
    Toggle {
        key: String,
    },
    /// Sliders arrive here too, as their steps. `choices` may be empty
    /// until the module sends them (`ui.update`, `RowState`). API 3: A
    /// sends `action` and X `alt`, each an action and its hint text, with
    /// the row's key and value.
    Value {
        key: String,
        choices: Vec<String>,
        labels: Vec<String>,
        action: Option<(String, String)>,
        alt: Option<(String, String)>,
    },
    Check {
        key: String,
    },
    /// `confirm` asks this question before sending. On a detail page it is
    /// a button, with the module's own Lucide `icon` (API 3).
    Action {
        action: String,
        confirm: Option<String>,
        icon: Option<Arc<str>>,
    },
    /// Read only; the value comes from `ui.update`.
    Text {
        id: String,
    },
    Keyboard {
        key: String,
        max: u8,
        secret: bool,
    },
    /// A bar, 0–100, and a text on the right; both from `ui.update`.
    Progress {
        id: String,
    },
    /// Rows the module sends with `ui.update` (`items`), up to `ITEMS`.
    /// API 3: A on an item also opens the page `open` (a detail page about
    /// that item), and X sends `alt`, an action and its hint text.
    List {
        id: String,
        open: Option<u8>,
        alt: Option<(String, String)>,
    },
    /// API 3, never selected, all from `ui.update` items. Cards above the
    /// page's rows (`title`, `value`, `subtitle`; up to `STATS`).
    Stats {
        id: String,
    },
    /// A detail page's heading: the first item's `title`, `subtitle`,
    /// `badge` and the game's picture (`system`, `game_key`).
    Header {
        id: String,
    },
    /// Bars: `title` on the left, `progress` and `value` on the right.
    Bars {
        id: String,
    },
    /// Name and value lines in a detail page's side column.
    Facts {
        id: String,
    },
    /// API 3: A opens the module's page with this index.
    Page {
        page: u8,
    },
}
impl RowKind {
    /// The setting this row edits.
    pub fn key(&self) -> Option<&str> {
        match self {
            Self::Toggle { key }
            | Self::Value { key, .. }
            | Self::Check { key }
            | Self::Keyboard { key, .. } => Some(key),
            _ => None,
        }
    }
}

/// One declarative row of a module page; the layout is the launcher's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub subtitle: Option<String>,
    pub section: Option<String>,
    pub kind: RowKind,
    pub default: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub rows: Vec<Row>,
    /// API 3: the detail layout (Modulo-ajuste-jogo), opened from a list
    /// item: header, bars and text on the left; facts and action buttons
    /// on the right.
    pub detail: bool,
    /// API 3: the footer note.
    pub hint: Option<String>,
    /// API 3: a panel beside the rows, up to `ASIDE` headed paragraphs
    /// (title, text), and a small line at its foot.
    pub aside: Vec<(String, String)>,
    pub aside_note: Option<String>,
}
impl Page {
    pub fn has_aside(&self) -> bool {
        !self.aside.is_empty() || self.aside_note.is_some()
    }
}

/// What `ui.update` sent for a `value` row (`row:<key>`): its choices and
/// their labels when the module gives them at run time, a tag before the
/// value and a subtitle in place of the declared one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowState {
    pub choices: Option<(Vec<String>, Vec<String>)>,
    pub badge: String,
    pub tone: Tone,
    pub subtitle: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Ready,
    /// Switched off after failing three times in ten minutes.
    Failed,
    /// Needs another API or a newer launcher.
    Incompatible,
    /// The folder is not a valid module.
    Invalid,
}

/// One line of the permission list: a locale key with its argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permission {
    pub key: &'static str,
    pub detail: String,
    /// Shown in amber: the user should think twice.
    pub sensitive: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Module {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub license: String,
    pub icon: Option<Arc<str>>,
    /// The user's switch.
    pub enabled: bool,
    /// The user saw and accepted what it asks for.
    pub granted: bool,
    pub status: Status,
    /// `owner/repo` for store modules; empty for a local folder.
    pub source: String,
    pub reviewed: bool,
    /// A newer version the store offers.
    pub update: Option<String>,
    pub permissions: Vec<Permission>,
    /// Why it cannot run (Invalid or Incompatible).
    pub problem: String,
    pub tiles: Vec<Entry>,
    pub shortcuts: Vec<Entry>,
    pub quick: Vec<Quick>,
    pub pages: Vec<Page>,
    /// Start widgets (2×1), drawn from `ui.update` to `widget:<id>`.
    pub widgets: Vec<Entry>,
    /// Saved values of its settings rows.
    pub settings: BTreeMap<String, String>,
    /// SHA-256 of the installed package (`sha256:<hex>`); empty if local.
    pub digest: String,
    /// When it last ran, and when the store last updated it on its own
    /// (seconds since 1970).
    pub used: u64,
    pub auto_updated: u64,
    /// Failures in the last ten minutes.
    pub failures: usize,
    /// API 4: its carousel row (the summary comes from `app:summary`).
    pub app: Option<crate::apps::Row>,
}
impl Module {
    /// Running, or allowed to run.
    pub fn active(&self) -> bool {
        self.enabled && self.granted && self.status == Status::Ready
    }
}

/// Everything installed, and what the running modules last said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub modules: Vec<Module>,
    /// `ui.update` values by module id and target (`tile:<id>`, `row:<id>`...).
    pub values: BTreeMap<(String, String), String>,
    pub hidden: BTreeSet<(String, String)>,
    /// Actions sent and not answered yet: module id and action.
    pub busy: BTreeSet<(String, String)>,
    /// `ui.update` extras by module id and target: a secondary line
    /// (`detail`), a bar (`progress`, 0–100) and list rows (`items`).
    pub details: BTreeMap<(String, String), String>,
    pub progress: BTreeMap<(String, String), u8>,
    pub items: BTreeMap<(String, String), Vec<Item>>,
    /// `value` rows by module id and key, as `ui.update` left them.
    pub rows: BTreeMap<(String, String), RowState>,
    /// The carousel rows of the system apps that are on (API 5), installed
    /// from the Loja or not.
    pub system_apps: Vec<crate::apps::Row>,
}

/// One row of a `list` row, as the module sent it, or one entry of the
/// API 3 rows (`stats`, `header`, `bars`, `facts`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    /// The module's own name for the row, sent back as `context.item`: the
    /// list may change between the draw and the press, an id does not.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub value: String,
    /// What A sends; only rows with an id have one.
    pub action: Option<String>,
    /// API 3: a second line under the value, a tag in place of the value,
    /// the colour of both, a bar (0–100) and the game it is about.
    pub detail: String,
    pub badge: String,
    pub tone: Tone,
    pub progress: Option<u8>,
    pub game: Option<(String, String)>,
    /// `"open": false`: A sends the action and the page stays (a list's
    /// next and previous pages), even on a row that opens a detail page.
    pub stay: bool,
}

/// The colour a module gives an item (API 3): a theme colour, never a value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Info,
    Bad,
    Muted,
}
impl Tone {
    pub fn parse(text: &str) -> Self {
        match text {
            "good" => Self::Good,
            "info" => Self::Info,
            "bad" => Self::Bad,
            "muted" => Self::Muted,
            _ => Self::Plain,
        }
    }
}

impl View {
    pub fn value(&self, module: &str, target: &str) -> Option<&str> {
        self.values
            .get(&(module.to_owned(), target.to_owned()))
            .map(String::as_str)
    }
    fn shown(&self, module: &str, target: String) -> bool {
        !self.hidden.contains(&(module.to_owned(), target))
    }
    /// Active modules' entries under the per-module and total caps.
    fn entries<'a, T>(
        &'a self,
        (total, each): (usize, usize),
        list: impl Fn(&'a Module) -> &'a [T],
        target: impl Fn(&T) -> String,
    ) -> Vec<(usize, &'a T)> {
        self.modules
            .iter()
            .enumerate()
            .filter(|(_, m)| m.active())
            .flat_map(|(n, m)| {
                list(m)
                    .iter()
                    .filter(|e| self.shown(&m.id, target(e)))
                    .take(each)
                    .map(move |e| (n, e))
            })
            .take(total)
            .collect()
    }
    /// Module tiles of the Start menu, after the built-in ones.
    pub fn tiles(&self) -> Vec<(usize, &Entry)> {
        self.entries(TILES, |m| &m.tiles, |e| format!("tile:{}", e.id))
    }
    /// Start widgets, under the per-module and total caps.
    pub fn widgets(&self) -> Vec<(usize, &Entry)> {
        self.entries(WIDGETS, |m| &m.widgets, |e| format!("widget:{}", e.id))
    }
    fn extra<'a, T>(
        map: &'a BTreeMap<(String, String), T>,
        module: &str,
        target: &str,
    ) -> Option<&'a T> {
        map.get(&(module.to_owned(), target.to_owned()))
    }
    pub fn detail(&self, module: &str, target: &str) -> Option<&str> {
        Self::extra(&self.details, module, target).map(String::as_str)
    }
    pub fn progress(&self, module: &str, target: &str) -> Option<u8> {
        Self::extra(&self.progress, module, target).copied()
    }
    pub fn items(&self, module: &str, target: &str) -> &[Item] {
        Self::extra(&self.items, module, target).map_or(&[], Vec::as_slice)
    }
    /// A `value` row's state from `ui.update`, by its key.
    pub fn row(&self, module: &str, key: &str) -> Option<&RowState> {
        Self::extra(&self.rows, module, key)
    }
    /// The carousel rows of the active apps, with their `app:summary`.
    pub fn apps(&self) -> Vec<crate::apps::Row> {
        self.modules
            .iter()
            .filter(|m| m.active())
            .filter_map(|m| {
                let mut row = m.app.clone()?;
                row.summary = self.value(&m.id, "app:summary").unwrap_or("").to_owned();
                Some(row)
            })
            .chain(self.system_apps.iter().cloned())
            .collect()
    }
    /// The modules the Modules row lists: on, with a Settings page, and
    /// not an app (an app has a row of its own).
    pub fn listed(&self) -> impl Iterator<Item = &Module> {
        self.modules
            .iter()
            .filter(|m| m.active() && !m.pages.is_empty() && m.app.is_none())
    }
    /// The Modules row's list as games: each path is the module's id.
    pub fn listed_games(&self) -> Vec<archr_index::Game> {
        self.listed()
            .map(|m| archr_index::Game {
                path: m.id.clone().into(),
                name: m.name.clone(),
                image: None,
                video: None,
                favorite: false,
                last_played: None,
                year: None,
                players: None,
                details: Default::default(),
            })
            .collect()
    }
    /// The module a row of the Modules list stands for.
    pub fn listed_module(&self, game: &archr_index::Game) -> Option<&Module> {
        let id = game.path.to_str()?;
        self.listed().find(|m| m.id == id)
    }
    /// Installed modules the store has a newer version of.
    pub fn outdated(&self) -> usize {
        self.updates().len()
    }
    /// Those modules: name and the newer version.
    pub fn updates(&self) -> Vec<(String, String)> {
        self.modules
            .iter()
            .filter_map(|m| Some((m.name.clone(), m.update.clone()?)))
            .collect()
    }
    pub fn shortcuts(&self) -> Vec<(usize, &Entry)> {
        self.entries(
            SHORTCUTS,
            |m| &m.shortcuts,
            |e| format!("shortcut:{}", e.id),
        )
    }
    /// Quick menu items for a game (with its system) or for a system.
    pub fn quick(&self, context: Context, system: &str) -> Vec<(usize, &Quick)> {
        self.modules
            .iter()
            .enumerate()
            .filter(|(_, m)| m.active())
            .flat_map(|(n, m)| {
                m.quick
                    .iter()
                    .filter(|q| q.context == context)
                    .filter(|q| q.systems.is_empty() || q.systems.iter().any(|s| s == system))
                    .filter(|q| self.shown(&m.id, format!("quick:{}", q.id)))
                    .take(QUICK.1)
                    .map(move |q| (n, q))
            })
            .take(QUICK.0)
            .collect()
    }
}

/// The Modules row among the systems, last, while it lists a module
/// (`count`); none at all when it lists nothing.
pub fn collection(systems: &mut Vec<archr_index::cache::SystemEntry>, count: usize) {
    systems.retain(|s| s.name != SYSTEM);
    if count > 0 {
        systems.push(archr_index::cache::SystemEntry {
            name: SYSTEM.into(),
            fullname: "Modules".into(),
            game_count: count as u32,
            dir_mtime: 0,
            source_fingerprint: 0,
        });
    }
}

/// A row that starts with `@` but stands among the systems, drawn like
/// one: Moonlight and the Modules row (the others are collections and apps).
pub fn system_row(name: &str) -> bool {
    name == SYSTEM || name == crate::moonlight::SYSTEM
}
/// A row of the shelves' Systems and of the games strip: a real system, or
/// the Modules row after them.
pub fn among_systems(name: &str) -> bool {
    !name.starts_with('@') || name == SYSTEM
}

/// Where an action was chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Call {
    pub system: String,
    pub game_key: String,
    pub rom: String,
    /// The id of the chosen row of a `list` row, or of an app's item.
    pub item: Option<String>,
    /// API 4: the app screen it was chosen on, and the button.
    pub screen: Option<String>,
    pub button: Option<String>,
    /// API 3: A or X on a `value` row: its key and value.
    pub setting: Option<(String, String)>,
}

/// The store tabs (Loja-modulos).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Reviewed,
    All,
    Installed,
}
impl Tab {
    pub const ALL: [Self; 3] = [Self::Reviewed, Self::All, Self::Installed];
    pub fn key(self) -> &'static str {
        match self {
            Self::Reviewed => "modules.reviewed_tab",
            Self::All => "modules.all_tab",
            Self::Installed => "modules.installed_tab",
        }
    }
}

/// A repository in the module store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub owner: String,
    pub repo: String,
    /// The module id and texts, once its module.toml is known.
    pub id: String,
    pub name: String,
    pub description: String,
    /// The Lucide name the module chose.
    pub icon: String,
    /// The latest release's version.
    pub version: String,
    pub stars: u64,
    pub reviewed: bool,
    /// Package digests (`sha256:<hex>`) the project reviewed for this
    /// repository: an installed module is reviewed only if its own matches.
    pub digests: Vec<String>,
    /// A file or folder of the games card, `repo` being its name.
    pub on_card: bool,
}
impl Card {
    pub fn source(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            &self.repo
        } else {
            &self.name
        }
    }
}

/// The permission page of a store module (Loja-modulo).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub card: Card,
    pub version: String,
    pub author: String,
    pub license: String,
    /// Bytes of the package.
    pub size: u64,
    /// The package's SHA-256 (`sha256:<hex>`) when the page was shown: the
    /// install takes only that very package.
    pub digest: String,
    pub permissions: Vec<Permission>,
    /// For an update: only the permissions it adds, empty when none.
    pub added: Vec<Permission>,
    /// For an update that adds some: what the user already allowed.
    pub kept: Vec<Permission>,
    pub preview: Option<std::path::PathBuf>,
    /// The installed version, when there is one.
    pub installed: Option<String>,
    /// The release matches the reviewed list (badge).
    pub reviewed: bool,
    /// Locale key when it cannot be installed here.
    pub blocked: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreAction {
    /// Show a tab; `true` asks GitHub again.
    List(Tab, bool),
    /// Update this store module on its own if its new version is reviewed
    /// and asks for nothing new; one module per action.
    Auto(String),
    /// What the store offers for the installed store modules, as `Card`
    /// answers: from GitHub when `true` and a day passed since the last
    /// look, else as last saved (the START menu's badge).
    Check(bool),
    Open(Box<Card>),
    Install(Box<Offer>),
}

/// The host's store answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreReply {
    Listed {
        tab: Tab,
        cards: Vec<Card>,
        problem: Option<&'static str>,
    },
    Card(Card),
    Offer(String, Result<Box<Offer>, &'static str>),
    /// Where a running install is (step, bytes).
    Progress(crate::progress::Progress),
    /// An install ended; the key names the outcome.
    Done(Result<&'static str, &'static str>),
    /// A module was updated on its own: its id and new version.
    Updated(String, String),
    /// A module was looked at for an automatic update and left as it was.
    Checked(String),
}

/// What the screens ask the host to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Invoke {
        module: String,
        action: String,
        call: Option<Call>,
    },
    /// Open a module page in Settings (handled by the launcher itself).
    Open {
        module: String,
        page: u8,
    },
    /// Open a module's details in Settings, where it is switched off or
    /// removed (handled by the launcher itself).
    Details(String),
    Set {
        module: String,
        key: String,
        value: String,
    },
    /// Switch a module on or off; `grant` records the consent first.
    Enable {
        module: String,
        on: bool,
        grant: bool,
    },
    /// Remove the code, and the data and settings too when `data`.
    Remove {
        module: String,
        data: bool,
    },
    Store(StoreAction),
    /// API 4: start the module's app process, which shows its first screen.
    OpenApp(String),
    /// Stop it (B on its first screen).
    CloseApp(String),
    /// The pictures (paths in the module's folder) the open app's screen
    /// shows now; the host copies them and answers with `Pictures`.
    AppPictures {
        module: String,
        wanted: Vec<std::path::PathBuf>,
    },
    /// An event to the open app (`screen.select`, `screen.answer`...).
    AppEvent {
        module: String,
        name: &'static str,
        data: serde_json::Value,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(id: &str, tiles: usize) -> Module {
        Module {
            id: id.into(),
            enabled: true,
            granted: true,
            tiles: (0..tiles)
                .map(|n| Entry {
                    id: format!("t{n}"),
                    label: format!("{id} {n}"),
                    icon: None,
                    target: Target::Action("a".into()),
                })
                .collect(),
            quick: vec![Quick {
                id: "q".into(),
                label: id.into(),
                context: Context::Game,
                systems: vec!["snes".into()],
                action: "a".into(),
            }],
            ..Module::default()
        }
    }

    #[test]
    fn entries_respect_the_caps_the_switch_and_hidden_targets() {
        let mut view = View {
            modules: vec![module("a", 3), module("b", 1), module("c", 2)],
            ..View::default()
        };
        let ids = |view: &View| -> Vec<String> {
            view.tiles()
                .iter()
                .map(|(n, e)| format!("{}{}", view.modules[*n].id, e.id))
                .collect()
        };
        assert_eq!(ids(&view), ["at0", "at1", "bt0", "ct0"]);
        view.modules[0].enabled = false;
        view.hidden.insert(("b".into(), "tile:t0".into()));
        assert_eq!(ids(&view), ["ct0", "ct1"]);
        view.modules[2].status = Status::Failed;
        assert!(view.tiles().is_empty());
        assert_eq!(view.quick(Context::Game, "snes").len(), 1);
        assert!(view.quick(Context::Game, "nes").is_empty());
        assert!(view.quick(Context::System, "snes").is_empty());
    }
}
