//! Screen transitions and controller input, independent of rendering and SDL.

use crate::layout::{Axis, Layout, View};
use crate::modules::{Call, Context};
use crate::saves::{Action, Confirm, Kind, Progress, Save};
use archr_index::{cache::SystemEntry, Game};
use std::path::PathBuf;
mod home;
mod hub;
pub use hub::HubLine;
mod list;
mod order;
pub use home::{Item, Shelf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    A,
    B,
    X,
    Y,
    L,
    R,
    Up,
    Down,
    /// ← and →, apart from the shoulders since 3.1. Screens that do not
    /// tell them apart read them through `Button::shoulder`.
    Left,
    Right,
    Start,
    Select,
}
impl Button {
    /// ← as L and → as R, as the launcher read them before 3.1: every
    /// screen that pages with either applies this first.
    pub fn shoulder(self) -> Self {
        match self {
            Self::Left => Self::L,
            Self::Right => Self::R,
            other => other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Systems,
    /// The shelves, when the view has them (`View::home`): the tab, the
    /// focused shelf and the item on it.
    Home {
        tab: crate::layout::Tab,
        shelf: usize,
        item: usize,
    },
    StartHub {
        row: usize,
        tile: usize,
        shortcut: usize,
    },
    Games {
        system: String,
        /// The folder shown when the system lists by folder, "" at its root.
        folder: String,
    },
    /// The system's list searched by name (`App::search`).
    Search {
        system: String,
    },
    /// Game context is always resolved to its real system and index.
    QuickMenu {
        game: Option<(String, usize)>,
    },
    /// Scraped text and art of one game, by real system and index.
    Details {
        system: String,
        game: usize,
    },
    /// The game's RetroAchievements (`App::sheet`), by real system and index.
    Achievements {
        system: String,
        game: usize,
    },
    /// The game's save states (`App::progress`); the cursor is the state.
    Saves {
        system: String,
        game: usize,
    },
    /// The game's screenshots in a grid; the cursor is the picture.
    Shots {
        system: String,
        game: usize,
    },
    /// One screenshot over the whole screen.
    Shot {
        system: String,
        game: usize,
    },
    /// The recent games with where they were left (`App::switcher`).
    Switcher,
    /// Back to the last game at power on (`App::boot`).
    Resume,
}

impl Screen {
    /// The screen's name without its place in it (the black box's).
    pub fn kind(&self) -> &'static str {
        match self {
            Screen::Systems => "Systems",
            Screen::Home { .. } => "Home",
            Screen::StartHub { .. } => "StartHub",
            Screen::Games { .. } => "Games",
            Screen::Search { .. } => "Search",
            Screen::QuickMenu { .. } => "QuickMenu",
            Screen::Details { .. } => "Details",
            Screen::Achievements { .. } => "Achievements",
            Screen::Saves { .. } => "Saves",
            Screen::Shots { .. } => "Shots",
            Screen::Shot { .. } => "Shot",
            Screen::Switcher => "Switcher",
            Screen::Resume => "Resume",
        }
    }
    /// A system's or a collection's whole list.
    pub fn games(system: impl Into<String>) -> Self {
        Self::Games {
            system: system.into(),
            folder: String::new(),
        }
    }
}

/// The search screen's keyboard, and whether its results have the focus.
#[derive(Clone, Debug)]
pub struct Search {
    pub keyboard: crate::keyboard::Keyboard,
    pub results: bool,
}

/// Buttons of the details screen, left to right.
pub const DETAILS_ACTIONS: [&str; 3] = ["hint.play", "hint.favorite", "details.rescrape"];

/// The GPU drivers a port may need (Ports-panfrost, Ports-libmali).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuDriver {
    Panfrost,
    Libmali,
}

impl GpuDriver {
    /// Its value in system.cfg (`gpu.driver`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Panfrost => "panfrost",
            Self::Libmali => "libmali",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionAction {
    Shutdown,
    Reboot,
    Suspend,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    /// Convert the saves the user agreed to take along.
    Convert(Box<crate::convert::Offer>),
    /// The error reports notice was answered: keep them on (true) or not.
    ReportsNotice(bool),
    /// The first boot's question (m21) was answered: the Clássico (true)
    /// or the full launcher.
    LauncherChoice(bool),
    /// Ports-panfrost or Ports-libmali was accepted: set this GPU driver,
    /// then reboot.
    SwitchGpu(GpuDriver),
    Settings,
    /// Opens Settings, System, Updates.
    Updates,
    /// Opens a settings page from the START menu (`Settings::open_page`).
    Open(crate::settings::Page),
    /// Settings › Launcher: the host reads the library or acts on it.
    Launcher(crate::settings::launcher::Action),
    /// Opens the Netplay lobby.
    OpenNetplay,
    /// Power › Idle screen's Y: the idle screen now, over Settings.
    IdlePreview,
    /// Starts a lobby room as a netplay client.
    Netplay(Box<crate::netplay::Join>),
    ToggleWifi,
    ToggleBluetooth,
    /// The START menu's Eject: sync and unmount this card or pendrive.
    Eject(crate::settings::storage::Removable),
    Moonlight,
    ArcherPlayer,
    /// A system app (module API 5): the start script the system ships,
    /// run in place of a game (`/usr/bin/start_archfiles.sh`).
    SystemApp(PathBuf),
    MoonlightStream(crate::moonlight::Stream),
    Launch {
        system: String,
        game: usize,
    },
    /// Ports-compat was answered with A: remember the port as seen, then
    /// launch it.
    LaunchCompat {
        system: String,
        game: usize,
    },
    ToggleFavorite {
        system: String,
        game: usize,
    },
    /// Scrape this one game again, replacing what an earlier scrape wrote.
    Rescrape {
        system: String,
        game: usize,
    },
    /// Fetch this game's achievements into `App::sheet`.
    Achievements {
        system: String,
        game: usize,
    },
    /// Launch the game from this save state.
    PlayFrom {
        system: String,
        game: usize,
        state: PathBuf,
    },
    /// Delete these files (a state and its picture, or a screenshot), then
    /// look at the game's progress again.
    Delete {
        system: String,
        game: usize,
        paths: Vec<PathBuf>,
    },
    /// Make this screenshot the one the details screen shows.
    UseShot {
        system: String,
        game: usize,
        path: PathBuf,
    },
    SetCore {
        system: String,
        game: usize,
        emulator: String,
        core: String,
    },
    /// This game's MangoHud: "1", "0", or "" to follow the system.
    SetMangohud {
        system: String,
        game: usize,
        value: String,
    },
    /// This game's NPU upscaling: one of `NPU_GAME`, "" to follow the system.
    SetNpu {
        system: String,
        game: usize,
        value: String,
    },
    /// This game's output scale: one of `OUTPUT_GAME`, "" to follow the system.
    /// This game's refresh rate ("" as the system).
    SetRefreshRate {
        system: String,
        game: usize,
        value: String,
    },
    SetOutputScale {
        system: String,
        game: usize,
        value: String,
    },
    /// One of the game's core options (`core_options`): written to its
    /// RetroArch per-game file; "" takes the line away.
    SetCoreOption {
        system: String,
        game: usize,
        key: String,
        value: String,
    },
    /// A port's compatibility: "debian", "native", or "" (auto).
    SetCompat {
        system: String,
        game: usize,
        value: String,
    },
    Action(SessionAction),
    /// Replaces the saved system order; empty restores the default order.
    SetOrder(Vec<String>),
    /// Something for the module host, or a module page to open.
    Module(crate::modules::Request),
    /// Launch the game, from its saved state when `entry` (runemu.sh's
    /// argument) is given.
    Continue {
        system: String,
        game: usize,
        entry: Option<String>,
    },
    /// Take the game off the recent games.
    ForgetRecent {
        system: String,
        game: usize,
    },
    /// The resume at power on was refused: it is not offered again.
    SkipResume,
    /// Take this row (a system or a collection) off the systems screen.
    HideSystem(String),
    /// Bring every hidden row back.
    ShowSystems,
    /// The game menu's Delete: the host finds what goes and asks
    /// (`App::removal`).
    AskRemove {
        system: String,
        game: usize,
    },
    /// The question was answered Delete: the files go and the game leaves
    /// the list.
    Remove(Box<Removal>),
    /// The game menu's "Restore this game's settings": the host finds the
    /// game's own settings and asks (`App::restore`), or says there are none.
    AskRestore {
        system: String,
        game: usize,
    },
    /// The question was answered Restore: the game's own settings go, the
    /// system's apply again.
    Restore(Box<Restore>),
    /// List this system by folder, or not.
    ShowFolders {
        system: String,
        on: bool,
    },
    /// Favorites on top of every system's list, or not.
    FavoritesFirst(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickItem {
    /// Play and Favorite: the quick actions of a game's menu in a theme
    /// whose `[menu]` has `style = "context"`, with Details beside them.
    Play,
    Favorite,
    Details,
    /// The game's save states, when it has any.
    Saves,
    /// The game's screenshots, when it has any.
    Shots,
    Achievements,
    Settings,
    Netplay,
    Core,
    /// The game's core option (`core_options`: the ZX Spectrum's model).
    CoreOption,
    /// This game's MangoHud, over the system's choice.
    Mangohud,
    /// This game's AI upscaling on the NPU, over the system's choice.
    Npu,
    /// This game's output scale (full or half), over the system's choice.
    OutputScale,
    RefreshRate,
    /// A port's compatibility, where archr-compat-debian is.
    Compat,
    /// Take this game's own settings away (its core options, overrides,
    /// remaps and launch choices); its saves stay.
    Restore,
    Move,
    RestoreOrder,
    /// Take the system the menu was opened on off the systems screen.
    Hide,
    /// Bring the hidden systems back, when there are any.
    ShowHidden,
    /// Off the recent games, in the menu of a Recently played game.
    ForgetRecent,
    /// The list's search, in the menus opened on a system's list.
    Search,
    /// The list by folder, a switch beside the search.
    Folders,
    /// Favorites on top of every system's list, a switch below Folders.
    FavoritesFirst,
    Suspend,
    Reboot,
    Shutdown,
    /// A module's item: an index into `View::quick` for this menu.
    Module(u8),
    /// Delete the game (false) or the port (true), after a question.
    Delete(bool),
}

impl QuickItem {
    /// The catalog key of the item's name (a module's has its own).
    pub fn key(&self) -> &'static str {
        match self {
            QuickItem::Play => "hint.play",
            QuickItem::Favorite => "hint.favorite",
            QuickItem::Details => "menu.details",
            QuickItem::Saves => "menu.saves",
            QuickItem::Shots => "menu.shots",
            QuickItem::Achievements => "menu.achievements",
            QuickItem::Settings => "settings.title",
            QuickItem::Netplay => "netplay.menu",
            QuickItem::Core => "menu.core",
            QuickItem::CoreOption => "menu.zx_model",
            QuickItem::Mangohud => "menu.mangohud",
            QuickItem::Npu => "menu.npu",
            QuickItem::OutputScale => "menu.output_scale",
            QuickItem::RefreshRate => "settings.refresh_rate",
            QuickItem::Compat => "menu.compat",
            QuickItem::Restore => "menu.restore",
            QuickItem::Move => "menu.move",
            QuickItem::RestoreOrder => "menu.restore_order",
            QuickItem::Hide => "menu.hide",
            QuickItem::ShowHidden => "menu.show_hidden",
            QuickItem::ForgetRecent => "menu.forget_recent",
            QuickItem::Search => "menu.search",
            QuickItem::Folders => "menu.folders",
            QuickItem::FavoritesFirst => "menu.favorites_first",
            QuickItem::Suspend => "menu.suspend",
            QuickItem::Reboot => "menu.reboot",
            QuickItem::Shutdown => "menu.shutdown",
            QuickItem::Module(_) => "",
            QuickItem::Delete(false) => "menu.delete_game",
            QuickItem::Delete(true) => "menu.delete_port",
        }
    }
    /// The section the item opens in the menu, by its title.
    pub fn section(&self) -> Option<&'static str> {
        match self {
            Self::Suspend | Self::Reboot | Self::Shutdown => Some("menu.section_console"),
            Self::Search | Self::Folders | Self::FavoritesFirst => Some("menu.section_list"),
            _ => None,
        }
    }
}

/// What deleting a game or a port takes, as the host found it, and the
/// question's focus (Cancel first).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removal {
    pub system: String,
    /// The game's file: the list may move before the answer.
    pub rom: PathBuf,
    pub name: String,
    pub port: bool,
    /// What goes, relative to the card's roms folder; a folder ends in "/".
    pub shown: Vec<String>,
    /// Scraped pictures, videos and manuals of the game that go too.
    pub media: usize,
    /// Every file and folder to delete, the game's own first.
    pub paths: Vec<PathBuf>,
    pub on_action: bool,
}

/// What restoring a game's settings takes, as the host found it, and the
/// question's focus (Cancel first). The host looks again before it removes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restore {
    pub system: String,
    /// The game's file: the list may move before the answer.
    pub rom: PathBuf,
    pub name: String,
    /// The emulator files that go, as `<core>/<file>`.
    pub shown: Vec<String>,
    /// RetroArch's content-directory files of the game's folder, as
    /// `<core>/<folder>.<ext>`: they go too, and they were every game's
    /// of that folder (a core option saved for the folder).
    pub folder: Vec<String>,
    /// How many of the game's own launcher settings go.
    pub keys: usize,
    pub on_action: bool,
}
impl Restore {
    /// Nothing of the game's own: there is nothing to restore.
    pub fn is_empty(&self) -> bool {
        self.shown.is_empty() && self.folder.is_empty() && self.keys == 0
    }
}

/// A port's compatibility choices in the game menu: automatic, Debian, Arch R.
pub const COMPAT: [&str; 3] = ["", "debian", "native"];

pub trait DataSource {
    fn systems(&self) -> &[SystemEntry];
    /// Accepts real system names and the @favorites / @recent collections.
    fn games(&self, system: &str) -> &[Game];
    /// Collection presence/count need not load or resolve any game metadata.
    fn collection_len(&self, collection: &str) -> usize {
        self.games(collection).len()
    }
    /// Resolves a displayed row to its real system and game index, including
    /// identity mappings for real systems. None makes game actions no-ops.
    fn origin(&self, system: &str, game: usize) -> Option<(String, usize)>;
    /// Manufacturer and release year from the systems catalog; either may be empty.
    fn manufacturer(&self, _system: &str) -> Option<(&str, &str)> {
        None
    }
    /// The system's games marked favorite (the launcher's or the gamelist's).
    fn favorite_count(&self, system: &str) -> usize {
        self.games(system).iter().filter(|g| g.favorite).count()
    }
    /// A system launched by its catalog command, without emulators: its
    /// entries are tools, not games.
    fn is_tools(&self, _system: &str) -> bool {
        false
    }
    /// Saved system ids in user order; empty while the default order applies.
    fn system_order(&self) -> &[String] {
        &[]
    }
    /// Rows the user took off the systems screen.
    fn hidden_systems(&self) -> &[String] {
        &[]
    }
    /// Settings › Launcher › Show empty systems: systems without games list too.
    fn show_empty(&self) -> bool {
        false
    }
    /// The theme lists the collections last (`collections = "last"`).
    fn collections_last(&self) -> bool {
        false
    }
    fn cores(&self, system: &str) -> Vec<(String, String)>;
    fn current_core(&self, system: &str, game: usize) -> Option<(String, String)>;
    /// This game's own MangoHud value ("" when it follows the system), and
    /// the system's, as a launch would resolve it without the game's.
    fn mangohud(&self, _system: &str, _game: usize) -> (String, String) {
        (String::new(), String::new())
    }
    /// This game's NPU upscaling ("" when it follows the system), and the
    /// system's.
    fn npu(&self, _system: &str, _game: usize) -> (String, String) {
        (
            String::new(),
            crate::settings::Id::NpuUpscale.default_value().into(),
        )
    }
    /// The core option this game's menu has (its core's, `core_options`)
    /// and the game's value ("" as the core has it).
    fn core_option(
        &self,
        _system: &str,
        _game: usize,
    ) -> Option<(&'static crate::core_options::CoreOption, String)> {
        None
    }
    /// This game's output scale ("" when it follows the system), and the
    /// system's.
    fn output_scale(&self, _system: &str, _game: usize) -> (String, String) {
        (
            String::new(),
            crate::settings::Id::OutputScale.default_value().into(),
        )
    }
    /// This game's refresh rate ("" when it follows the system), and its
    /// system's ("" as the screen is).
    fn refresh_rate(&self, _system: &str, _game: usize) -> (String, String) {
        Default::default()
    }
    /// A port's own compatibility value ("" when automatic), and what an
    /// earlier run left: "wanted" (a failure asked for Debian), "no"
    /// (Debian did not help either) or "".
    fn compat(&self, _system: &str, _game: usize) -> (String, String) {
        (String::new(), String::new())
    }
    /// `system/relative/path.rom`, the key favorites and modules use.
    fn game_key(&self, _system: &str, _game: usize) -> Option<String> {
        None
    }
    /// The carousel rows of the open-able apps (API 4), after the collections.
    fn apps(&self) -> &[crate::apps::Row] {
        &[]
    }
    /// An app item's tag and second line, drawn by the games list and cover.
    fn badge(&self, _system: &str, _game: usize) -> Option<(&str, crate::modules::Tone)> {
        None
    }
    fn subtitle(&self, _system: &str, _game: usize) -> Option<&str> {
        None
    }
    /// Each game's folder below the system's, in list order: "" at its
    /// root, "/" between names. Empty when the paths are not known.
    fn folders(&self, _system: &str) -> Vec<&str> {
        Vec::new()
    }
    /// The user lists this system by folder.
    fn shows_folders(&self, _system: &str) -> bool {
        false
    }
    /// A system's list puts its favorites on top.
    fn favorites_first(&self) -> bool {
        false
    }
}

/// How a screen's list answers the shoulders and the d-pad, which send the
/// same L/R: a vertical list jumps a page; a horizontal one (the carousel)
/// steps one entry, so ← and → reach the neighbours. ↑/↓ step one entry in
/// both.
///
/// A free screen's list, carousel or grid follows one rule instead
/// (`free`, docs/temas.md, Telas livres, Navegação): along a column ↑/↓
/// step one item, ←/→ and L1/R1 a page; along a row ←/→ and ↑/↓ step one,
/// L1/R1 a page; in a grid ←/→ step one, ↑/↓ a row, L1/R1 a page. With
/// `wrap`, one step past an end comes round to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nav {
    pub axis: Axis,
    /// Entries the list shows at once.
    pub page: usize,
    /// A grid's columns; 1 for a list or a carousel.
    pub columns: usize,
    pub wrap: bool,
    pub free: bool,
}
impl Nav {
    /// A free screen's carousel or grid.
    fn of_collection(c: &crate::layout::Collection) -> Self {
        let (axis, page, columns) = match c.shape {
            crate::layout::Shape::Carousel { axis, visible, .. } => (axis, visible, 1),
            crate::layout::Shape::Grid { columns, rows, .. } => {
                (Axis::Vertical, columns * rows, columns)
            }
        };
        Self {
            axis,
            page,
            columns,
            wrap: c.wrap,
            free: true,
        }
    }
    pub fn vertical(page: usize) -> Self {
        Self {
            axis: Axis::Vertical,
            page,
            columns: 1,
            wrap: false,
            free: false,
        }
    }
    /// Where `cursor` goes on `raw` in a free screen's `len` items; None
    /// leaves the press to the screen (A, B, X, Y...).
    pub fn free_step(self, raw: Button, cursor: usize, len: usize) -> Option<usize> {
        let last = len.saturating_sub(1);
        let cursor = cursor.min(last);
        let one = |forward: bool| match (forward, cursor) {
            (true, c) if c < last => c + 1,
            (false, c) if c > 0 => c - 1,
            _ if self.wrap && len > 1 => {
                if forward {
                    0
                } else {
                    last
                }
            }
            (_, c) => c,
        };
        let page = |forward: bool| {
            if forward {
                cursor.saturating_add(self.page.max(1)).min(last)
            } else {
                cursor.saturating_sub(self.page.max(1))
            }
        };
        let column = self.columns <= 1 && self.axis == Axis::Vertical;
        Some(match raw {
            Button::L => page(false),
            Button::R => page(true),
            Button::Up | Button::Down if self.columns > 1 => {
                grid_step(cursor, self.columns, None, last, raw == Button::Down)
            }
            Button::Up => one(false),
            Button::Down => one(true),
            Button::Left if column => page(false),
            Button::Right if column => page(true),
            Button::Left => one(false),
            Button::Right => one(true),
            _ => return None,
        })
    }
    /// From the screen's layout in a view laid out for a `screen` (pixels):
    /// the rows its list draws at once, spaced in whole pixels as drawn. A
    /// list that scrolls at its edge counts the rows shown whole with the
    /// taller selected one among them; a centered one, the rows it spans.
    pub fn of(layout: &Layout, (width, height): (u32, u32)) -> Self {
        let list = &layout.list;
        let scale = crate::metrics::scale(width, height);
        let area = crate::metrics::pixel_height(list.rect.h, height) as f32;
        let pixels = |fraction: f32| (fraction * 480. * scale).round();
        let pitch = (pixels(list.row) + pixels(list.gap)).max(1.);
        let taller = match list.scroll {
            crate::layout::Scroll::Edge => pixels(list.selected) - pixels(list.row),
            crate::layout::Scroll::Center => 0.,
        };
        let page = ((area - taller) / pitch).floor().max(1.) as usize;
        let scene = layout.scene.as_ref();
        if let Some(c) = scene.and_then(crate::layout::Scene::collection) {
            return Self::of_collection(c);
        }
        Self {
            axis: list.axis,
            page,
            columns: 1,
            wrap: scene.is_some_and(|s| s.wrap),
            free: scene.is_some_and(|s| s.wrap),
        }
    }
    /// How far L or R moves the cursor.
    fn step(self) -> usize {
        match self.axis {
            Axis::Vertical => self.page,
            Axis::Horizontal => 1,
        }
    }
}

pub struct App {
    pub screen: Screen,
    pub cursor: usize,
    /// The Clássico draws this state: the START menu is one list of lines
    /// (`hub_lines`, m11) and a screenshot never opens full screen.
    pub classic: bool,
    /// List navigation of the systems and the games screens.
    pub systems_nav: Nav,
    pub games_nav: Nav,
    /// A system whose games screen has its own carousel or grid (a theme's
    /// per-system cover sizes): its own steps.
    pub games_navs: std::collections::BTreeMap<String, Nav>,
    /// An app's list (API 4), laid out by the theme's `[app]`.
    pub app_nav: Nav,
    /// `global.netplay` is on: the quick menu offers the lobby.
    pub netplay: bool,
    /// Details screen: focused button and description scroll, in lines.
    pub details_focus: usize,
    pub details_scroll: usize,
    /// Lines the description can scroll, reported by the renderer.
    pub details_overflow: usize,
    /// The host can scrape a single game now (credential present, no run going).
    pub can_rescrape: bool,
    /// A single-game scrape is running.
    pub rescraping: bool,
    /// RetroAchievements is on and signed in: the game menu offers it.
    pub cheevos: bool,
    /// The device runs MangoHud: the game menu offers it per game.
    pub mangohud: bool,
    /// Systems with AI upscaling on the NPU: the game menu offers it per game.
    pub npu_systems: Vec<String>,
    /// `archr-output-scale systems`: None where the screen has no output
    /// scale (the game menu then leaves it out); else the systems at half.
    pub output_scale: Option<Vec<String>>,
    /// The screen's refresh rates: the game menu offers them where there is
    /// more than one.
    pub refresh: crate::settings::refresh::Rates,
    /// archr-compat-debian is installed: a port's menu offers its mode.
    pub compat: bool,
    /// The achievements screen's list, filled by the host.
    pub sheet: crate::cheevos::Sheet,
    /// Achievements per page, reported by the renderer (theme layout).
    pub sheet_page: usize,
    /// Packages a system update would bring, when the START menu tells.
    pub updates: usize,
    /// Store themes and store modules with an update, when the START menu tells.
    pub theme_updates: usize,
    pub module_updates: usize,
    /// The START menu's shortcut row as the user arranged it.
    pub shortcuts: crate::shortcuts::Saved,
    /// The radios the console has now: the row offers only their switches.
    pub radios: crate::status::Radios,
    /// What can be ejected now (pendrives, then the second card), from the
    /// host while the START menu is open: Eject shows only with something.
    pub removables: Vec<crate::settings::storage::Removable>,
    /// The START menu's "Eject which?" (m24g) is open, on this line.
    pub eject_pick: Option<usize>,
    /// The mount an eject asked from the START menu is working on.
    pub ejecting: Option<String>,
    /// Installed modules and their live values, from the host.
    pub modules: std::sync::Arc<crate::modules::View>,
    /// The focused module widget of the Start menu (its row is 2).
    pub hub_widget: usize,
    /// The game menu's game's states and screenshots, filled by the host.
    pub progress: Progress,
    /// A game whose progress the host should look at now (it takes it).
    pub scan: Option<(String, usize)>,
    /// The open question on the Saves or Screenshots screens.
    pub confirm: Option<Confirm>,
    /// Take the saves along to the emulator just chosen (Converter-save).
    pub convert: Option<crate::convert::Offer>,
    /// Error reports are on: said once, over the Start screen (Relatorios-aviso).
    pub reports_notice: Option<crate::settings::reports::Notice>,
    /// The first boot's question (m21): which launcher, the Clássico
    /// focused (true) or the full one. Asked after the reports notice.
    pub launcher_choice: Option<bool>,
    /// A port that runs only on another GPU driver, by its title and that
    /// driver, asked instead of launched (Ports-panfrost, Ports-libmali).
    pub gpu_offer: Option<(String, GpuDriver)>,
    /// A port that opens in compatibility mode, by its system and game,
    /// asked before its launch (Ports-compat).
    pub compat_offer: Option<(String, usize)>,
    /// The question before a game or a port is deleted.
    pub removal: Option<Removal>,
    /// The question before a game's own settings are taken away.
    pub restore: Option<Restore>,
    /// States per page and the screenshot grid, reported by the renderer.
    pub saves_page: usize,
    pub shots_columns: usize,
    pub shots_page: usize,
    /// The grid's second section starts here, on a row of its own.
    pub shots_split: Option<usize>,
    /// The switcher's games, filled by the host, and the one just left.
    pub switcher: Vec<crate::resume::Recent>,
    pub switcher_left: Option<crate::resume::Recent>,
    /// The games list the Start Menu was opened from, and its cursor: B or
    /// Start closes the menu back to it (from the systems screen: None).
    pub hub_from: Option<(Screen, usize)>,
    /// The resume screen's game, filled by the host.
    pub boot: Option<crate::resume::Boot>,
    /// The open search, kept while its game menu is up.
    pub search: Option<Search>,
    /// The shelves of the active view, when it has them.
    pub home: Option<crate::layout::Home>,
    /// The recent games for the Continue shelf, filled by the host.
    pub recent: Vec<crate::resume::Recent>,
    /// The open game menu came from a recent game on the shelves.
    recent_menu: bool,
    /// The showcase's button in focus on the shelves (↑ from the first
    /// shelf), by its place among `hero_actions`; None: a shelf has it.
    pub home_hero: Option<usize>,
    /// Columns of the games screen when it is a grid.
    games_grid: Option<usize>,
    /// The collection L1/R1 left on the grid's strip: it keeps its place
    /// before the systems until a list is opened again.
    strip_lead: Option<String>,
    /// The games screen is a free screen (docs/temas.md, Telas livres): its
    /// pictures are its own, only its list's covers come from outside.
    games_free: bool,
    /// The details screen is a free screen: the same, and it asks for its
    /// own clip.
    details_free: bool,
    /// A game's menu opens with Play, Favorite and Details side by side
    /// (the theme's `[menu]` `style = "context"`).
    menu_quick: bool,
    history: Vec<(Screen, usize)>,
    moving: Option<order::Moving>,
    /// The systems row to find again once the host changed the rows.
    keep_row: Option<String>,
    /// A game (system, index) whose row may move in its list: the cursor of
    /// that list follows it once the host changed the data (`follow_row`).
    keep_game: Option<(String, usize)>,
    selected_core: Option<(String, String)>,
    /// The open game menu's system has RetroArch cores and standalone
    /// emulators: the core's name then says which one it is.
    cores_mixed: bool,
    /// The open game menu's MangoHud: the game's value, the system's.
    selected_mangohud: (String, String),
    /// The open game menu's NPU upscaling: the game's value, the system's.
    selected_npu: (String, String),
    /// The game's core option in the menu and its value (`core_options`).
    selected_option: Option<(&'static crate::core_options::CoreOption, String)>,
    /// The open game menu's output scale: the game's value, the system's.
    selected_output: (String, String),
    selected_refresh: (String, String),
    selected_compat: (String, String),
}

/// A game's NPU upscaling: as the system (""), then the system's choices.
pub const NPU_GAME: [&str; 5] = ["", "off", "auto", "x2", "x3"];
/// A game's output scale: as the system (""), then the system's choices.
pub const OUTPUT_GAME: [&str; 3] = ["", "full", "half"];

/// The choice after (R) or before (L) `current`, wrapping around.
fn stepped(choices: &[&str], current: &str, b: Button) -> String {
    let at = choices.iter().position(|v| *v == current).unwrap_or(0);
    let step = if b == Button::L { choices.len() - 1 } else { 1 };
    choices[(at + step) % choices.len()].to_owned()
}

/// The picture above or below `at` in a grid of `columns` whose last
/// picture is `last` and whose second section starts at `split` on a row
/// of its own: the same column a row away, else the nearest one there.
pub fn grid_step(
    at: usize,
    columns: usize,
    split: Option<usize>,
    last: usize,
    down: bool,
) -> usize {
    let columns = columns.max(1);
    let split = split.filter(|s| (1..=last).contains(s));
    // The section `at` is in, as first and last index.
    let section = |n: usize| match split {
        Some(s) if n >= s => (s, last),
        Some(s) => (0, s - 1),
        None => (0, last),
    };
    let (start, end) = section(at);
    let (row, col) = ((at - start) / columns, (at - start) % columns);
    if down {
        if at + columns <= end {
            at + columns
        } else if row < (end - start) / columns {
            end
        } else if end < last {
            (end + 1 + col).min(last)
        } else {
            at
        }
    } else if row > 0 {
        at - columns
    } else if start > 0 {
        let (before, end) = section(start - 1);
        (before + (end - before) / columns * columns + col).min(end)
    } else {
        at
    }
}

impl App {
    pub fn new(page_size: usize) -> Self {
        Self {
            screen: Screen::Systems,
            cursor: 0,
            classic: false,
            systems_nav: Nav::vertical(page_size),
            games_nav: Nav::vertical(page_size),
            games_navs: std::collections::BTreeMap::new(),
            app_nav: Nav::vertical(page_size),
            netplay: false,
            details_focus: 0,
            details_scroll: 0,
            details_overflow: 0,
            can_rescrape: false,
            rescraping: false,
            cheevos: false,
            mangohud: false,
            npu_systems: Vec::new(),
            output_scale: None,
            refresh: Default::default(),
            compat: false,
            sheet: crate::cheevos::Sheet::default(),
            sheet_page: 1,
            updates: 0,
            theme_updates: 0,
            module_updates: 0,
            shortcuts: Default::default(),
            radios: Default::default(),
            removables: Vec::new(),
            eject_pick: None,
            ejecting: None,
            history: Vec::new(),
            moving: None,
            keep_row: None,
            keep_game: None,
            selected_core: None,
            cores_mixed: false,
            selected_mangohud: Default::default(),
            selected_npu: Default::default(),
            selected_option: None,
            selected_output: Default::default(),
            selected_refresh: Default::default(),
            selected_compat: Default::default(),
            modules: std::sync::Arc::default(),
            hub_widget: 0,
            progress: Progress::default(),
            scan: None,
            confirm: None,
            convert: None,
            reports_notice: None,
            launcher_choice: None,
            gpu_offer: None,
            compat_offer: None,
            removal: None,
            restore: None,
            saves_page: 1,
            shots_columns: 1,
            shots_page: 1,
            shots_split: None,
            switcher: Vec::new(),
            switcher_left: None,
            hub_from: None,
            boot: None,
            search: None,
            home: None,
            recent: Vec::new(),
            recent_menu: false,
            home_hero: None,
            games_grid: None,
            strip_lead: None,
            games_free: false,
            details_free: false,
            menu_quick: false,
        }
    }

    /// The games screen's steps in `system`: its own carousel or grid's,
    /// the one of the name it shares, or the view's.
    /// Whether left and right page the current screen's list (a column of
    /// rows) rather than step to the item beside (a grid, a row).
    pub fn pages_sideways(&self) -> bool {
        let nav = match &self.screen {
            Screen::Systems => self.systems_nav,
            Screen::Games { system, .. } => self.games_nav_of(system),
            _ => return true,
        };
        !nav.free || (nav.columns <= 1 && nav.axis == Axis::Vertical)
    }
    pub fn games_nav_of(&self, system: &str) -> Nav {
        let id = system.trim_start_matches('@');
        self.games_navs
            .get(id)
            .or_else(|| crate::metrics::shared_system(id).and_then(|o| self.games_navs.get(o)))
            .copied()
            .unwrap_or(self.games_nav)
    }

    /// Follows the active view; called again whenever the theme or the view changes.
    pub fn set_view(&mut self, view: &View) {
        self.systems_nav = Nav::of(&view.systems, view.screen);
        self.games_nav = Nav::of(&view.games, view.screen);
        self.games_navs.clear();
        let own = view.games.scene.as_ref().and_then(|s| {
            s.elements
                .iter()
                .find(|e| matches!(e.kind, crate::layout::Kind::Collection(_)))
        });
        for (system, e) in own.iter().flat_map(|e| &e.variants) {
            if let crate::layout::Kind::Collection(c) = &e.kind {
                self.games_navs
                    .insert(system.clone(), Nav::of_collection(c));
            }
        }
        self.app_nav = Nav::of(&view.app, view.screen);
        // A free screen's own grid or carousel takes the d-pad instead.
        let collection = view
            .games
            .scene
            .as_ref()
            .and_then(crate::layout::Scene::collection);
        self.games_grid = (view.games.list.mark == crate::layout::Mark::Grid
            && collection.is_none())
        .then_some(view.games.list.columns.max(1));
        self.games_free = view.games.scene.is_some();
        self.details_free = view.details.is_some();
        self.menu_quick = view.menu_quick;
        let had = self.home.is_some();
        self.home.clone_from(&view.home);
        // The resting screen follows the view, here and on the way back.
        if had != self.home.is_some() {
            let root = self.root();
            for screen in std::iter::once(&mut self.screen)
                .chain(self.history.iter_mut().map(|(s, _)| s))
                .chain(self.hub_from.iter_mut().map(|(s, _)| s))
            {
                if matches!(screen, Screen::Systems | Screen::Home { .. }) {
                    *screen = root.clone();
                }
            }
        }
    }

    /// The first boot's question, after the reports notice, never over the
    /// resume screen or the switcher.
    pub fn choice_shown(&self) -> bool {
        self.launcher_choice.is_some()
            && self.reports_notice.is_none()
            && !matches!(self.screen, Screen::Resume | Screen::Switcher)
    }
    /// The reports notice waits while the resume screen or the switcher is up.
    pub fn notice_shown(&self) -> bool {
        self.reports_notice.is_some() && !matches!(self.screen, Screen::Resume | Screen::Switcher)
    }

    /// The undimmed screen beneath a modal, including collection identity.
    pub fn backdrop(&self) -> (&Screen, usize) {
        if matches!(self.screen, Screen::QuickMenu { .. }) {
            if let Some((screen, cursor)) = self.history.last() {
                return (screen, *cursor);
            }
        }
        (&self.screen, self.cursor)
    }

    /// The game menu only holds what concerns the game; power actions live
    /// in the system menu.
    fn game_menu_items(
        &self,
        data: &dyn DataSource,
        (system, game): (&str, usize),
        from_details: bool,
    ) -> Vec<QuickItem> {
        use QuickItem::*;
        let mut items = Vec::new();
        if self.menu_quick {
            items.extend([Play, Favorite]);
            if !from_details {
                items.push(Details);
            }
        }
        if data.cores(system).len() > 1 {
            items.push(Core);
        }
        if self.core_option().is_some() {
            items.push(CoreOption);
        }
        if !from_details && !self.menu_quick {
            items.push(Details);
        }
        // Only what the host found for this game, once it looked.
        if self.progress.game.as_ref().map(|(s, g)| (s.as_str(), *g)) == Some((system, game)) {
            if !self.progress.saves.is_empty() {
                items.push(Saves);
            }
            if !self.progress.shots.is_empty() {
                items.push(Shots);
            }
        }
        if self.cheevos {
            items.push(Achievements);
        }
        if self.mangohud {
            items.push(Mangohud);
        }
        if self.npu_systems.iter().any(|name| name == system) {
            items.push(Npu);
        }
        if self.output_scale.is_some() {
            items.push(OutputScale);
        }
        if !self.refresh.all.is_empty() {
            items.push(RefreshRate);
        }
        if self.compat && system == "ports" {
            items.push(Compat);
        }
        if self.on_recent_list() {
            items.push(ForgetRecent);
        }
        if !from_details && self.list_system().is_some() {
            items.extend([Search, Folders, FavoritesFirst]);
        }
        items.extend(self.module_items(Context::Game, system));
        if !system.starts_with('@') && !data.is_tools(system) {
            items.push(Restore);
        }
        if !from_details && Self::deletable(data, system, game) {
            items.push(Delete(system == "ports"));
        }
        items
    }

    /// A game or a port on the cards; never a tool, a row of the launcher's
    /// own (modules, Moonlight) nor PortMaster itself.
    fn deletable(data: &dyn DataSource, system: &str, game: usize) -> bool {
        let Some(found) = data.games(system).get(game) else {
            return false;
        };
        let stem = found
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        !system.starts_with('@')
            && !data.is_tools(system)
            && !(system == "ports" && stem.eq_ignore_ascii_case("portmaster"))
    }

    /// How many quick actions open the game menu, side by side (none
    /// unless the theme's `[menu]` asks).
    pub fn quick_row(&self, data: &dyn DataSource) -> usize {
        if !self.menu_quick || !matches!(self.screen, Screen::QuickMenu { game: Some(_) }) {
            return 0;
        }
        self.quick_menu_items(data)
            .iter()
            .take_while(|i| {
                matches!(
                    i,
                    QuickItem::Play | QuickItem::Favorite | QuickItem::Details
                )
            })
            .count()
    }
    pub fn quick_menu_items(&self, data: &dyn DataSource) -> Vec<QuickItem> {
        use QuickItem::*;
        let from_details = matches!(self.history.last(), Some((Screen::Details { .. }, _)));
        match &self.screen {
            Screen::QuickMenu {
                game: Some((system, game)),
            } => self.game_menu_items(data, (system, *game), from_details),
            // Opened on a folder of a list.
            Screen::QuickMenu { game: None } if self.list_system().is_some() => {
                vec![Search, Folders, FavoritesFirst]
            }
            Screen::QuickMenu { game: None } => {
                let system = self.quick_system(data);
                let mut items = vec![Settings];
                if self.netplay {
                    items.push(Netplay);
                }
                items.push(Move);
                if !data.system_order().is_empty() {
                    items.push(RestoreOrder);
                }
                if system.is_some() {
                    items.push(Hide);
                }
                if !data.hidden_systems().is_empty() {
                    items.push(ShowHidden);
                }
                items.extend([Suspend, Reboot, Shutdown]);
                let system = system.unwrap_or_default();
                let at = items.len() - 3;
                items.splice(at..at, self.module_items(Context::System, &system));
                items
            }
            _ => Vec::new(),
        }
    }
    fn module_items(&self, context: Context, system: &str) -> Vec<QuickItem> {
        (0..self.modules.quick(context, system).len())
            .map(|n| QuickItem::Module(n as u8))
            .collect()
    }
    /// The game menu was opened on the Recently played list.
    fn on_recent_list(&self) -> bool {
        match self.history.last() {
            Some((Screen::Games { system, .. }, _)) => system == "@recent",
            Some((Screen::Home { .. }, _)) => self.recent_menu,
            _ => false,
        }
    }
    /// The system a systems-screen quick menu was opened on.
    fn quick_system(&self, data: &dyn DataSource) -> Option<String> {
        let (_, cursor) = self.history.last()?;
        Self::system_rows(data).get(*cursor).cloned()
    }
    /// A module item of the open quick menu: its module id and declaration.
    pub fn quick_module(
        &self,
        n: u8,
        data: &dyn DataSource,
    ) -> Option<(String, &crate::modules::Quick)> {
        let (context, system) = match &self.screen {
            Screen::QuickMenu {
                game: Some((system, _)),
            } => (Context::Game, system.clone()),
            Screen::QuickMenu { game: None } => (Context::System, self.quick_system(data)?),
            _ => return None,
        };
        let items = self.modules.quick(context, &system);
        let (module, quick) = items.get(usize::from(n))?;
        Some((self.modules.modules[*module].id.clone(), *quick))
    }
    /// The game menu's MangoHud row: the game's value and the system's.
    pub fn selected_mangohud(&self) -> (&str, &str) {
        (&self.selected_mangohud.0, &self.selected_mangohud.1)
    }
    /// The game menu's NPU upscaling row: the game's value and the system's.
    /// The game's core option shown in the menu, and its value.
    pub fn core_option(&self) -> Option<(&'static crate::core_options::CoreOption, &str)> {
        self.selected_option.as_ref().map(|(o, v)| (*o, v.as_str()))
    }
    pub fn selected_npu(&self) -> (&str, &str) {
        (&self.selected_npu.0, &self.selected_npu.1)
    }
    /// The game menu's output scale row: the game's value and the system's.
    /// The game's refresh rate, and the one it follows without one.
    pub fn selected_refresh(&self) -> (&str, &str) {
        let (own, shared) = &self.selected_refresh;
        let shared = Some(shared).filter(|s| !s.is_empty());
        (own, shared.unwrap_or(&self.refresh.now))
    }
    pub fn selected_output(&self) -> (&str, &str) {
        (&self.selected_output.0, &self.selected_output.1)
    }
    /// The game menu's compatibility row: the port's value and its mark.
    pub fn selected_compat(&self) -> (&str, &str) {
        (&self.selected_compat.0, &self.selected_compat.1)
    }
    /// The game menu's core as the player reads it: "Default", the core's
    /// name, and in a system with both kinds "ppsspp (RetroArch)" or
    /// "ppsspp (standalone)", since a standalone emulator and a RetroArch
    /// core often share a name.
    pub fn core_label(&self, catalog: &crate::i18n::I18n) -> String {
        match self.selected_core() {
            (_, "") => catalog.text("menu.default"),
            (_, core) if !self.cores_mixed => core.to_owned(),
            ("retroarch", core) => catalog.format("menu.core_retroarch", &[("core", core)]),
            (_, core) => catalog.format("menu.core_standalone", &[("core", core)]),
        }
    }
    pub fn selected_core(&self) -> (&str, &str) {
        self.selected_core
            .as_ref()
            .map_or(("", ""), |(emulator, core)| (emulator, core))
    }

    /// Returns effects for the caller to apply. Core selection is tracked locally
    /// while the quick menu is open, independently of persistence timing.
    pub fn handle(&mut self, b: Button, data: &dyn DataSource) -> Outcome {
        // The shelves and a games grid tell the arrows from the shoulders.
        let raw = b;
        let b = b.shoulder();
        if let Some(offer) = &mut self.convert {
            return match offer.handle(b) {
                Some(crate::convert::Answer::Convert) => {
                    Outcome::Convert(Box::new(self.convert.take().expect("offer")))
                }
                Some(crate::convert::Answer::Later) => {
                    self.convert = None;
                    Outcome::None
                }
                None => Outcome::None,
            };
        }
        if let Some(notice) = self
            .reports_notice
            .as_mut()
            .filter(|_| !matches!(self.screen, Screen::Resume | Screen::Switcher))
        {
            return match notice.handle(b) {
                Some(on) => {
                    self.reports_notice = None;
                    Outcome::ReportsNotice(on)
                }
                None => Outcome::None,
            };
        }
        if self.choice_shown() {
            let classic = self.launcher_choice.as_mut().expect("shown");
            return match b {
                Button::Up
                | Button::Down
                | Button::L
                | Button::R
                | Button::Left
                | Button::Right => {
                    *classic = !*classic;
                    Outcome::None
                }
                Button::A => {
                    let classic = *classic;
                    self.launcher_choice = None;
                    Outcome::LauncherChoice(classic)
                }
                _ => Outcome::None,
            };
        }
        if let Some(removal) = &mut self.removal {
            match b {
                Button::L | Button::R | Button::Up | Button::Down => {
                    removal.on_action = !removal.on_action
                }
                Button::B => self.removal = None,
                Button::A => {
                    let removal = self.removal.take().expect("open question");
                    if removal.on_action {
                        return Outcome::Remove(Box::new(removal));
                    }
                }
                _ => {}
            }
            return Outcome::None;
        }
        if let Some(restore) = &mut self.restore {
            match b {
                Button::L | Button::R | Button::Up | Button::Down => {
                    restore.on_action = !restore.on_action
                }
                Button::B => self.restore = None,
                Button::A => {
                    let restore = self.restore.take().expect("open question");
                    if restore.on_action {
                        return Outcome::Restore(Box::new(restore));
                    }
                }
                _ => {}
            }
            return Outcome::None;
        }
        if let Some((_, driver)) = self.gpu_offer {
            return match b {
                Button::A => {
                    self.gpu_offer = None;
                    Outcome::SwitchGpu(driver)
                }
                Button::B => {
                    self.gpu_offer = None;
                    Outcome::None
                }
                _ => Outcome::None,
            };
        }
        if self.compat_offer.is_some() {
            return match b {
                Button::A => {
                    let (system, game) = self.compat_offer.take().expect("open notice");
                    Outcome::LaunchCompat { system, game }
                }
                Button::B => {
                    self.compat_offer = None;
                    Outcome::None
                }
                _ => Outcome::None,
            };
        }
        if self.moving.is_some() {
            return self.handle_move(b);
        }
        // Start opens the Start Menu from the systems screen and from a
        // system's list (a search being typed keeps its Start).
        if b == Button::Start
            && (matches!(self.screen, Screen::Systems | Screen::Home { .. })
                || matches!(self.screen, Screen::Games { .. }) && self.search.is_none())
        {
            self.hub_from = matches!(self.screen, Screen::Games { .. } | Screen::Home { .. })
                .then(|| (self.screen.clone(), self.cursor));
            self.screen = Screen::StartHub {
                row: 0,
                tile: usize::from(!self.hub_tile_enabled(data, 0)),
                shortcut: 0,
            };
            return Outcome::None;
        }
        if matches!(self.screen, Screen::StartHub { .. }) {
            return self.handle_hub(b, data);
        }
        if matches!(self.screen, Screen::Home { .. }) {
            return self.handle_home(raw, data);
        }
        if let (Screen::Games { system, .. }, Some(columns)) = (&self.screen, self.games_grid) {
            if let Some(outcome) = self.handle_grid(raw, system.clone(), columns, data) {
                return outcome;
            }
        }
        match self.screen {
            Screen::Switcher => return self.handle_switcher(b),
            Screen::Resume => return self.handle_resume(b),
            _ => {}
        }
        if let Screen::Details { system, game } = self.screen.clone() {
            return self.handle_details(b, system, game, data);
        }
        if let Screen::Search { system } = self.screen.clone() {
            return self.handle_search(b, system, data);
        }
        if matches!(self.screen, Screen::Achievements { .. }) {
            self.handle_achievements(b);
            return Outcome::None;
        }
        if let Screen::Saves { system, game }
        | Screen::Shots { system, game }
        | Screen::Shot { system, game } = self.screen.clone()
        {
            return self.handle_progress(b, system, game);
        }
        let len = match &self.screen {
            Screen::Home { .. }
            | Screen::StartHub { .. }
            | Screen::Details { .. }
            | Screen::Achievements { .. }
            | Screen::Saves { .. }
            | Screen::Shots { .. }
            | Screen::Shot { .. }
            | Screen::Switcher
            | Screen::Search { .. }
            | Screen::Resume => {
                unreachable!()
            }
            Screen::Systems => Self::system_rows(data).len(),
            Screen::Games { system, folder } => Self::list_len(data, system, folder),
            Screen::QuickMenu { .. } => self.quick_menu_items(data).len(),
        };
        let last = len.saturating_sub(1);
        self.cursor = self.cursor.min(last);
        let nav = match self.screen {
            Screen::Systems => Some(self.systems_nav),
            Screen::Games { ref system, .. } => Some(self.games_nav_of(system)),
            _ => None,
        };
        if let Some(next) = nav
            .filter(|n| n.free)
            .and_then(|n| n.free_step(raw, self.cursor, len))
        {
            self.cursor = next;
            return Outcome::None;
        }

        // The quick actions side by side: across with the arrows; down to
        // the first row under them and back.
        let quick = self.quick_row(data);
        match b {
            Button::Up if self.cursor < quick => {}
            Button::Up if self.cursor == quick && quick > 0 => self.cursor = 0,
            Button::Down if self.cursor < quick => self.cursor = quick.min(last),
            Button::L | Button::R if self.cursor < quick => {
                self.cursor = if b == Button::L {
                    self.cursor.saturating_sub(1)
                } else {
                    (self.cursor + 1).min(quick - 1)
                };
            }
            Button::Up => self.cursor = self.cursor.saturating_sub(1),
            Button::Down => self.cursor = self.cursor.saturating_add(1).min(last),
            Button::L | Button::R if !matches!(self.screen, Screen::QuickMenu { .. }) => {
                let step = match &self.screen {
                    Screen::Games { system, .. } => self.games_nav_of(system),
                    _ => self.systems_nav,
                }
                .step();
                self.cursor = if b == Button::L {
                    self.cursor.saturating_sub(step)
                } else {
                    self.cursor.saturating_add(step).min(last)
                };
            }
            _ => return self.handle_screen(b, data),
        }
        Outcome::None
    }

    fn handle_screen(&mut self, b: Button, data: &dyn DataSource) -> Outcome {
        match self.screen.clone() {
            Screen::Systems => match b {
                Button::A => {
                    if let Some(system) = Self::system_rows(data).get(self.cursor) {
                        if system == crate::moonlight::SYSTEM {
                            return Outcome::Moonlight;
                        }
                        if let Some(module) = crate::apps::module_of(system) {
                            return crate::apps::open(module);
                        }
                        self.enter(Screen::games(system.clone()));
                    }
                }
                Button::Y => self.enter(Screen::QuickMenu { game: None }),
                _ => {}
            },
            Screen::Home { .. }
            | Screen::StartHub { .. }
            | Screen::Details { .. }
            | Screen::Achievements { .. }
            | Screen::Saves { .. }
            | Screen::Shots { .. }
            | Screen::Shot { .. }
            | Screen::Switcher
            | Screen::Search { .. }
            | Screen::Resume => {
                unreachable!()
            }
            Screen::Games { system, .. } if system == crate::modules::SYSTEM => {
                return self.module_row(b, data);
            }
            Screen::Games { system, folder } => match b {
                Button::B => self.back(),
                Button::A | Button::X | Button::Y => {
                    let level = Self::level(data, &system, &folder);
                    if let Some(name) = level.as_ref().and_then(|l| l.folder(self.cursor)) {
                        match b {
                            Button::A => self.enter(Screen::Games {
                                folder: crate::folders::join(&folder, name),
                                system,
                            }),
                            Button::Y => self.enter(Screen::QuickMenu { game: None }),
                            _ => {}
                        }
                        return Outcome::None;
                    }
                    let Some(row) = Self::list_game(data, &system, &folder, self.cursor) else {
                        return Outcome::None;
                    };
                    let Some((system, game)) = data.origin(&system, row) else {
                        return Outcome::None;
                    };
                    match b {
                        Button::A => return Outcome::Launch { system, game },
                        Button::X => {
                            // Favorites first: the game moves, the cursor with it.
                            self.keep_game = Some((system.clone(), game));
                            return Outcome::ToggleFavorite { system, game };
                        }
                        Button::Y => self.open_game_menu(system, game, false, data),
                        _ => unreachable!(),
                    }
                }
                _ => {}
            },
            Screen::QuickMenu { game } => {
                let items = self.quick_menu_items(data);
                match (b, items.get(self.cursor)) {
                    (Button::B, _) => self.back(),
                    (Button::A, Some(QuickItem::Play)) => {
                        self.back();
                        if let Some((system, game)) = game {
                            return Outcome::Launch { system, game };
                        }
                    }
                    (Button::A, Some(QuickItem::Favorite)) => {
                        if let Some((system, game)) = game {
                            return Outcome::ToggleFavorite { system, game };
                        }
                    }
                    (Button::A, Some(QuickItem::Details)) => {
                        self.back();
                        if let Some((system, game)) = game {
                            self.enter(Screen::Details { system, game });
                            self.details_focus = 0;
                            self.details_scroll = 0;
                        }
                    }
                    (Button::A, Some(item @ (QuickItem::Saves | QuickItem::Shots))) => {
                        let item = *item;
                        self.back();
                        if let Some((system, game)) = game {
                            self.enter(if item == QuickItem::Saves {
                                Screen::Saves { system, game }
                            } else {
                                Screen::Shots { system, game }
                            });
                        }
                    }
                    (Button::A, Some(QuickItem::Achievements)) => {
                        self.back();
                        if let Some((system, game)) = game {
                            self.enter(Screen::Achievements {
                                system: system.clone(),
                                game,
                            });
                            self.sheet = crate::cheevos::Sheet::default();
                            return Outcome::Achievements { system, game };
                        }
                    }
                    (Button::A, Some(QuickItem::Settings)) => {
                        self.back();
                        return Outcome::Settings;
                    }
                    (Button::A, Some(QuickItem::Netplay)) => {
                        self.back();
                        return Outcome::OpenNetplay;
                    }
                    (Button::A, Some(QuickItem::Move)) => {
                        self.back();
                        self.begin_move(data);
                    }
                    (Button::A, Some(QuickItem::RestoreOrder)) => {
                        self.back();
                        return self.restore_order(data);
                    }
                    (Button::A, Some(QuickItem::Hide)) => {
                        let row = self.quick_system(data);
                        self.back();
                        if let Some(row) = row {
                            return Outcome::HideSystem(row);
                        }
                    }
                    (Button::A, Some(QuickItem::ShowHidden)) => {
                        self.back();
                        return self.show_hidden(data);
                    }
                    (Button::A, Some(QuickItem::Search)) => {
                        let system = self.list_system().map(str::to_owned);
                        self.back();
                        if let Some(system) = system {
                            self.open_search(system);
                        }
                    }
                    (Button::A | Button::L | Button::R, Some(QuickItem::Folders)) => {
                        return self.toggle_folders(data);
                    }
                    (Button::A | Button::L | Button::R, Some(QuickItem::FavoritesFirst)) => {
                        return self.toggle_favorites_first(data);
                    }
                    (Button::A, Some(QuickItem::ForgetRecent)) => {
                        self.back();
                        if let Some((system, game)) = game {
                            return Outcome::ForgetRecent { system, game };
                        }
                    }
                    (Button::A, Some(QuickItem::Restore)) => {
                        self.back();
                        if let Some((system, game)) = game {
                            return Outcome::AskRestore { system, game };
                        }
                    }
                    (Button::A, Some(QuickItem::Delete(_))) => {
                        self.back();
                        if let Some((system, game)) = game {
                            return Outcome::AskRemove { system, game };
                        }
                    }
                    (Button::A, Some(QuickItem::Suspend)) => {
                        return Outcome::Action(SessionAction::Suspend);
                    }
                    (Button::A, Some(QuickItem::Reboot)) => {
                        return Outcome::Action(SessionAction::Reboot);
                    }
                    (Button::A, Some(QuickItem::Shutdown)) => {
                        return Outcome::Action(SessionAction::Shutdown);
                    }
                    (Button::A, Some(QuickItem::Module(n))) => {
                        let Some((module, quick)) = self.quick_module(*n, data) else {
                            return Outcome::None;
                        };
                        let action = quick.action.clone();
                        let call = match &game {
                            Some((system, index)) => Call {
                                system: system.clone(),
                                game_key: data.game_key(system, *index).unwrap_or_default(),
                                rom: data
                                    .games(system)
                                    .get(*index)
                                    .map(|g| g.path.display().to_string())
                                    .unwrap_or_default(),
                                ..Call::default()
                            },
                            None => Call {
                                system: self.quick_system(data).unwrap_or_default(),
                                ..Call::default()
                            },
                        };
                        self.back();
                        return Outcome::Module(crate::modules::Request::Invoke {
                            module,
                            action,
                            call: Some(call),
                        });
                    }
                    (Button::L | Button::R, Some(QuickItem::Core)) => {
                        if let Some((system, game)) = game {
                            return self.cycle_core(b, system, game, data);
                        }
                    }
                    (Button::L | Button::R, Some(QuickItem::Mangohud)) => {
                        if let Some((system, game)) = game {
                            return self.cycle_mangohud(b, system, game);
                        }
                    }
                    (Button::L | Button::R, Some(QuickItem::Npu)) => {
                        if let Some((system, game)) = game {
                            let value = stepped(&NPU_GAME, &self.selected_npu.0, b);
                            self.selected_npu.0.clone_from(&value);
                            return Outcome::SetNpu {
                                system,
                                game,
                                value,
                            };
                        }
                    }
                    (Button::L | Button::R, Some(QuickItem::CoreOption)) => {
                        if let (Some((system, game)), Some((option, value))) =
                            (game, self.selected_option.as_mut())
                        {
                            let next = stepped(option.choices, value, b);
                            value.clone_from(&next);
                            return Outcome::SetCoreOption {
                                system,
                                game,
                                key: option.key.into(),
                                value: next,
                            };
                        }
                    }
                    (Button::L | Button::R, Some(QuickItem::OutputScale)) => {
                        if let Some((system, game)) = game {
                            let value = stepped(&OUTPUT_GAME, &self.selected_output.0, b);
                            self.selected_output.0.clone_from(&value);
                            return Outcome::SetOutputScale {
                                system,
                                game,
                                value,
                            };
                        }
                    }
                    (Button::L | Button::R, Some(QuickItem::RefreshRate)) => {
                        if let Some((system, game)) = game {
                            let mut rates = vec![""];
                            rates.extend(self.refresh.all.iter().map(String::as_str));
                            let value = stepped(&rates, &self.selected_refresh.0, b);
                            self.selected_refresh.0.clone_from(&value);
                            return Outcome::SetRefreshRate {
                                system,
                                game,
                                value,
                            };
                        }
                    }
                    (Button::L | Button::R, Some(QuickItem::Compat)) => {
                        if let Some((system, game)) = game {
                            let value = stepped(&COMPAT, &self.selected_compat.0, b);
                            self.selected_compat.0.clone_from(&value);
                            return Outcome::SetCompat {
                                system,
                                game,
                                value,
                            };
                        }
                    }
                    _ => {}
                }
            }
        }
        Outcome::None
    }

    /// A game left the list under the cursor: the cursor stays, now on the
    /// next one (on the one before when it was the last). The list's last
    /// game takes the list with it: back where it was opened, as B does.
    pub fn removed(&mut self, data: &dyn DataSource) {
        if let Screen::Games { system, folder } = &self.screen {
            match Self::list_len(data, system, folder) {
                0 => {
                    self.back();
                    if self.screen == Screen::Systems {
                        let rows = Self::system_rows(data).len();
                        self.cursor = self.cursor.min(rows.saturating_sub(1));
                    }
                }
                len => self.cursor = self.cursor.min(len - 1),
            }
        }
        self.progress = Progress::default();
    }

    /// The details game moved (its system was re-read and re-sorted): follow
    /// it, and the list cursor below it when that list is the same system.
    pub fn retarget_details(&mut self, index: usize, data: &dyn DataSource) {
        let mut system = None;
        for screen in
            std::iter::once(&mut self.screen).chain(self.history.iter_mut().map(|(s, _)| s))
        {
            if let Screen::Details { system: name, game } = screen {
                *game = index;
                system = Some(name.clone());
            }
        }
        for (screen, cursor) in &mut self.history {
            if let Screen::Games {
                system: name,
                folder,
            } = screen
            {
                if Some(&*name) == system.as_ref() {
                    let row =
                        Self::level(data, name, folder).map_or(Some(index), |l| l.game_row(index));
                    *cursor = row.unwrap_or(*cursor);
                }
            }
        }
    }

    fn handle_details(
        &mut self,
        b: Button,
        system: String,
        game: usize,
        data: &dyn DataSource,
    ) -> Outcome {
        let last = DETAILS_ACTIONS.len() - 1;
        match b {
            Button::B => self.back(),
            Button::Up => self.details_scroll = self.details_scroll.saturating_sub(1),
            Button::Down => {
                self.details_scroll = (self.details_scroll + 1).min(self.details_overflow)
            }
            Button::L => self.details_focus = self.details_focus.saturating_sub(1),
            Button::R => self.details_focus = (self.details_focus + 1).min(last),
            Button::Y => self.open_game_menu(system, game, true, data),
            Button::A => {
                return match self.details_focus {
                    0 => Outcome::Launch { system, game },
                    1 => {
                        self.keep_game = Some((system.clone(), game));
                        Outcome::ToggleFavorite { system, game }
                    }
                    _ if self.can_rescrape && !self.rescraping => {
                        Outcome::Rescrape { system, game }
                    }
                    _ => Outcome::None,
                }
            }
            _ => {}
        }
        Outcome::None
    }

    /// The game menu, after the host is asked to look at the game's states
    /// and screenshots again; its rows follow when the answer comes.
    fn open_game_menu(
        &mut self,
        system: String,
        game: usize,
        from_details: bool,
        data: &dyn DataSource,
    ) {
        self.recent_menu = false;
        if self.progress.game != Some((system.clone(), game)) {
            self.progress = Progress::default();
        }
        self.scan = Some((system.clone(), game));
        if self
            .game_menu_items(data, (&system, game), from_details)
            .is_empty()
        {
            return;
        }
        self.selected_core = data.current_core(&system, game);
        let cores = data.cores(&system);
        self.cores_mixed = cores.iter().any(|(e, _)| e == "retroarch")
            && cores.iter().any(|(e, _)| e != "retroarch");
        self.selected_mangohud = data.mangohud(&system, game);
        self.selected_npu = data.npu(&system, game);
        self.selected_option = data.core_option(&system, game);
        self.selected_output = data.output_scale(&system, game);
        self.selected_refresh = data.refresh_rate(&system, game);
        self.selected_compat = data.compat(&system, game);
        self.enter(Screen::QuickMenu {
            game: Some((system, game)),
        });
    }

    /// The host's answer: the open menu keeps its selected row, a list its
    /// place, and a screen left with nothing to show closes.
    pub fn set_progress(&mut self, progress: Progress, data: &dyn DataSource) {
        // Only the game on screen: a slow answer for another one is dropped.
        let shown = match &self.screen {
            Screen::QuickMenu { game: Some(game) } => Some(game.clone()),
            Screen::Saves { system, game }
            | Screen::Shots { system, game }
            | Screen::Shot { system, game } => Some((system.clone(), *game)),
            _ => None,
        };
        if shown.is_none() || shown != progress.game {
            return;
        }
        let selected = self.quick_menu_items(data).get(self.cursor).copied();
        self.progress = progress;
        match &self.screen {
            Screen::QuickMenu { .. } => {
                let items = self.quick_menu_items(data);
                if let Some(at) = selected.and_then(|s| items.iter().position(|i| *i == s)) {
                    self.cursor = at;
                }
                self.cursor = self.cursor.min(items.len().saturating_sub(1));
            }
            Screen::Saves { .. } | Screen::Shots { .. } | Screen::Shot { .. } => {
                let len = if matches!(self.screen, Screen::Saves { .. }) {
                    self.progress.saves.len()
                } else {
                    self.progress.shots.len()
                };
                if len == 0 {
                    self.confirm = None;
                    self.back();
                    if matches!(self.screen, Screen::Shots { .. }) {
                        self.back();
                    }
                } else {
                    self.cursor = self.cursor.min(len - 1);
                }
            }
            _ => {}
        }
    }

    /// Saves and Screenshots: the pictures on the page, and the large one
    /// (the selected state's, or the screenshot shown and its neighbours).
    pub fn progress_paths(&self) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let (saves, shots, at) = (&self.progress.saves, &self.progress.shots, self.cursor);
        let page = |size: usize, len: usize| {
            let size = size.max(1);
            let first = (at / size * size).min(len);
            first..(first + size).min(len)
        };
        let picture = |save: &Save| save.picture.clone();
        // The switcher's selected game and its neighbours; the resume's game.
        let recents = |games: &[crate::resume::Recent]| {
            (at.saturating_sub(1)..(at + 2).min(games.len()))
                .filter_map(|n| games[n].picture.clone())
                .collect()
        };
        match self.backdrop().0 {
            Screen::Switcher => (Vec::new(), recents(&self.switcher)),
            Screen::Resume => (
                Vec::new(),
                self.boot
                    .iter()
                    .filter_map(|b| b.game.picture.clone())
                    .collect(),
            ),
            Screen::Saves { .. } => (
                saves[page(self.saves_page, saves.len())]
                    .iter()
                    .filter_map(picture)
                    .collect(),
                saves.get(at).and_then(picture).into_iter().collect(),
            ),
            Screen::Shots { .. } => (
                shots[page(self.shots_page, shots.len())]
                    .iter()
                    .map(|s| s.path.clone())
                    .collect(),
                Vec::new(),
            ),
            Screen::Shot { .. } => (
                shots.get(at).map(|s| s.path.clone()).into_iter().collect(),
                [Some(at), at.checked_add(1), at.checked_sub(1)]
                    .into_iter()
                    .flatten()
                    .filter_map(|n| shots.get(n).map(|s| s.path.clone()))
                    .collect(),
            ),
            _ => Default::default(),
        }
    }

    /// A RetroArch state cannot start the game in hardcore mode or netplay.
    pub fn can_play(&self, save: &Save) -> bool {
        save.playable && (save.kind != Kind::RetroArch || self.progress.blocked.is_none())
    }

    /// Saves, Screenshots and one screenshot; an open question first.
    fn handle_progress(&mut self, b: Button, system: String, game: usize) -> Outcome {
        if let Some(confirm) = &mut self.confirm {
            match b {
                Button::L | Button::R | Button::Up | Button::Down => {
                    confirm.on_action = !confirm.on_action
                }
                Button::B => self.confirm = None,
                Button::A => {
                    let confirm = self.confirm.take().expect("open question");
                    if confirm.on_action {
                        return self.answer(confirm, system, game);
                    }
                }
                _ => {}
            }
            return Outcome::None;
        }
        let saves = matches!(self.screen, Screen::Saves { .. });
        let len = if saves {
            self.progress.saves.len()
        } else {
            self.progress.shots.len()
        };
        let last = len.saturating_sub(1);
        // The question names its file: a list that changes meanwhile never
        // turns it into a question about another one.
        let at = self.cursor;
        let save = self.progress.saves.get(at).map(|s| s.path.clone());
        let shot = self.progress.shots.get(at).map(|s| s.path.clone());
        let ask = |action, path: Option<PathBuf>, on_action| {
            path.map(|path| Confirm {
                action,
                path,
                on_action,
            })
        };
        match (&self.screen, b) {
            (_, Button::B) if matches!(self.screen, Screen::Shot { .. }) => {
                // Back in the grid on the picture last shown.
                let at = self.cursor;
                self.back();
                self.cursor = at;
            }
            (_, Button::B) => self.back(),
            (Screen::Saves { .. }, Button::Up) => self.cursor = self.cursor.saturating_sub(1),
            (Screen::Saves { .. }, Button::Down) => self.cursor = (self.cursor + 1).min(last),
            (Screen::Saves { .. }, Button::L) => {
                self.cursor = self.cursor.saturating_sub(self.saves_page.max(1))
            }
            (Screen::Saves { .. }, Button::R) => {
                self.cursor = (self.cursor + self.saves_page.max(1)).min(last)
            }
            (Screen::Saves { .. }, Button::A) => {
                if self
                    .progress
                    .saves
                    .get(self.cursor)
                    .is_some_and(|save| self.can_play(save))
                {
                    self.confirm = ask(Action::Play, save, true);
                }
            }
            (Screen::Saves { .. }, Button::X) if len > 0 => {
                self.confirm = ask(Action::DeleteSave, save, false)
            }
            (Screen::Shots { .. }, Button::Up | Button::Down) => {
                let columns = self.shots_columns.max(1);
                let down = b == Button::Down;
                self.cursor = grid_step(self.cursor, columns, self.shots_split, last, down);
            }
            (Screen::Shots { .. } | Screen::Shot { .. }, Button::L) => {
                self.cursor = self.cursor.saturating_sub(1)
            }
            (Screen::Shots { .. } | Screen::Shot { .. }, Button::R) => {
                self.cursor = (self.cursor + 1).min(last)
            }
            // The Clássico shows no picture (spec §10.1: full screen "sai").
            (Screen::Shots { .. }, Button::A) if len > 0 && !self.classic => {
                let at = self.cursor;
                self.enter(Screen::Shot { system, game });
                self.cursor = at;
            }
            (Screen::Shots { .. } | Screen::Shot { .. }, Button::X) if len > 0 => {
                self.confirm = ask(Action::DeleteShot, shot, false)
            }
            (Screen::Shot { .. }, Button::Y) => {
                if let Some(shot) = self.progress.shots.get(self.cursor).filter(|s| !s.details) {
                    return Outcome::UseShot {
                        system,
                        game,
                        path: shot.path.clone(),
                    };
                }
            }
            _ => {}
        }
        Outcome::None
    }

    fn answer(&mut self, confirm: Confirm, system: String, game: usize) -> Outcome {
        match confirm.action {
            Action::Play => match self.progress.saves.iter().find(|s| s.path == confirm.path) {
                Some(save) => Outcome::PlayFrom {
                    system,
                    game,
                    state: save.path.clone(),
                },
                None => Outcome::None,
            },
            Action::DeleteSave => match self.progress.saves.iter().find(|s| s.path == confirm.path)
            {
                Some(save) => Outcome::Delete {
                    system,
                    game,
                    paths: std::iter::once(save.path.clone())
                        .chain(save.picture.clone())
                        .collect(),
                },
                None => Outcome::None,
            },
            Action::DeleteShot => match self.progress.shots.iter().find(|s| s.path == confirm.path)
            {
                Some(shot) => Outcome::Delete {
                    system,
                    game,
                    paths: vec![shot.path.clone()],
                },
                None => Outcome::None,
            },
        }
    }

    /// The list moves by one with ↑ ↓ and by a page with L R; B goes back.
    fn handle_achievements(&mut self, b: Button) {
        let last = self.sheet.items.len().saturating_sub(1);
        let page = self.sheet_page.max(1);
        self.cursor = match b {
            Button::B => return self.back(),
            Button::Up => self.cursor.saturating_sub(1),
            Button::Down => self.cursor + 1,
            Button::L => self.cursor.saturating_sub(page),
            Button::R => self.cursor + page,
            _ => self.cursor,
        }
        .min(last);
    }

    fn cycle_core(
        &mut self,
        b: Button,
        system: String,
        game: usize,
        data: &dyn DataSource,
    ) -> Outcome {
        let cores = data.cores(&system);
        if cores.is_empty() {
            return Outcome::None;
        }
        let index = cores
            .iter()
            .position(|pair| Some(pair) == self.selected_core.as_ref());
        let next = match (b, index) {
            (Button::R, Some(index)) => (index + 1) % cores.len(),
            (Button::L, Some(0)) | (Button::L, None) => cores.len() - 1,
            (Button::L, Some(index)) => index - 1,
            _ => 0,
        };
        self.selected_core = Some(cores[next].clone());
        let (emulator, core) = cores[next].clone();
        // Another core has its own options (or none): what this menu shows
        // follows it; its value is read again when the menu opens next.
        self.selected_option =
            crate::core_options::for_core(&emulator, &core).map(|option| (option, String::new()));
        Outcome::SetCore {
            system,
            game,
            emulator,
            core,
        }
    }

    /// "" (as the system), on, off: the system's own choices.
    fn cycle_mangohud(&mut self, b: Button, system: String, game: usize) -> Outcome {
        let choices = crate::settings::Id::MangohudGame.choices();
        let value = stepped(choices, &self.selected_mangohud.0, b);
        self.selected_mangohud.0.clone_from(&value);
        Outcome::SetMangohud {
            system,
            game,
            value,
        }
    }

    /// Where a game launched now was chosen: the systems row, and the
    /// game's index in its list when it came from one (`Screen::Games`,
    /// or that list's search).
    pub fn place(&self, data: &dyn DataSource) -> Option<(String, Option<usize>)> {
        let screens = std::iter::once((&self.screen, self.cursor)).chain(
            self.history
                .iter()
                .rev()
                .map(|(screen, cursor)| (screen, *cursor)),
        );
        for (screen, cursor) in screens {
            match screen {
                Screen::Games { system, folder } => {
                    return Some((
                        system.clone(),
                        Self::list_game(data, system, folder, cursor),
                    ))
                }
                Screen::Search { system } => {
                    let game = self.search_results(data, system).get(cursor).copied();
                    return Some((system.clone(), game));
                }
                Screen::Systems => {
                    return Self::system_rows(data)
                        .get(cursor)
                        .map(|row| (row.clone(), None))
                }
                _ => {}
            }
        }
        None
    }

    /// Back to where the last game was chosen: its row, then its list, in
    /// the game's folder when the list shows them.
    pub fn return_to(&mut self, row: usize, game: Option<usize>, data: &dyn DataSource) {
        let Some(system) = Self::system_rows(data).get(row).cloned() else {
            return;
        };
        self.screen = self.root();
        self.cursor = if self.home.is_some() { 0 } else { row };
        if let Some(game) = game {
            self.enter(Screen::games(system.clone()));
            let by_folder = data.shows_folders(&system);
            self.select(data, &system, game, by_folder);
        }
    }

    /// Settings › Launcher › Open on › Last system, at power on: the row of
    /// the systems screen, or on a home (shelves) root, that system's list.
    pub fn open_row(&mut self, row: usize, data: &dyn DataSource) {
        let Some(system) = Self::system_rows(data).get(row).cloned() else {
            return;
        };
        self.return_to(row, None, data);
        if self.home.is_some() {
            self.enter(Screen::games(system));
        }
    }

    /// The Modules list: A opens the module's first page in Settings (B
    /// there comes back here), Y its details, B goes back.
    fn module_row(&mut self, b: Button, data: &dyn DataSource) -> Outcome {
        if b == Button::B {
            self.back();
            return Outcome::None;
        }
        let Some(game) = data.games(crate::modules::SYSTEM).get(self.cursor) else {
            return Outcome::None;
        };
        let module = game.path.to_string_lossy().into_owned();
        Outcome::Module(match b {
            Button::A => crate::modules::Request::Open { module, page: 0 },
            Button::Y => crate::modules::Request::Details(module),
            _ => return Outcome::None,
        })
    }

    /// The names on a games grid's strip on `current`'s list: the systems,
    /// and before them a collection (Recent, Favorites) opened by itself.
    pub fn strip(&self, data: &dyn DataSource, current: &str) -> Vec<String> {
        let mut rows: Vec<String> = Self::system_rows(data)
            .into_iter()
            .filter(|row| crate::modules::among_systems(row))
            .collect();
        let lead = if rows.iter().any(|row| row == current) {
            self.strip_lead.as_deref()
        } else {
            Some(current)
        };
        if let Some(lead) = lead.filter(|lead| rows.iter().all(|row| row != lead)) {
            rows.insert(0, lead.to_owned());
        }
        rows
    }

    /// A games grid: ←/→ step a game, ↑/↓ a row, L1/R1 change system along
    /// the strip; None leaves the press to the list (A, X, Y, B).
    fn handle_grid(
        &mut self,
        raw: Button,
        system: String,
        columns: usize,
        data: &dyn DataSource,
    ) -> Option<Outcome> {
        let Screen::Games { folder, .. } = &self.screen else {
            return None;
        };
        let last = Self::list_len(data, &system, folder).saturating_sub(1);
        self.cursor = self.cursor.min(last);
        match raw {
            Button::Left => self.cursor = self.cursor.saturating_sub(1),
            Button::Right => self.cursor = (self.cursor + 1).min(last),
            Button::Up => self.cursor = self.cursor.checked_sub(columns).unwrap_or(self.cursor),
            Button::Down => {
                if self.cursor + columns <= last {
                    self.cursor += columns;
                }
            }
            Button::L | Button::R => {
                let systems = self.strip(data, &system);
                let at = systems.iter().position(|s| *s == system)?;
                let next = if raw == Button::L {
                    at.checked_sub(1)
                } else {
                    Some(at + 1)
                };
                if let Some(next) = next.and_then(|n| systems.get(n)) {
                    if !crate::modules::among_systems(&system) {
                        self.strip_lead = Some(system);
                    }
                    self.screen = Screen::games(next.clone());
                    self.cursor = 0;
                }
            }
            _ => return None,
        }
        Some(Outcome::None)
    }

    fn enter(&mut self, screen: Screen) {
        if matches!(&screen, Screen::Games { folder, .. } if folder.is_empty()) {
            self.strip_lead = None;
        }
        let previous = std::mem::replace(&mut self.screen, screen);
        self.history.push((previous, self.cursor));
        self.cursor = 0;
    }

    fn back(&mut self) {
        let (screen, cursor) = self.history.pop().unwrap_or_else(|| (self.root(), 0));
        self.screen = screen;
        self.cursor = cursor;
    }

    /// The host changed the Modules row's list (a module switched off,
    /// removed or given its first page): its screen keeps the cursor on a
    /// module, and goes back once the list is empty.
    pub fn modules_changed(&mut self, data: &dyn DataSource) {
        if !matches!(&self.screen, Screen::Games { system, .. } if system == crate::modules::SYSTEM)
        {
            return;
        }
        match data.games(crate::modules::SYSTEM).len() {
            0 => {
                self.back();
                if self.screen == Screen::Systems {
                    let rows = Self::system_rows(data).len();
                    self.cursor = self.cursor.min(rows.saturating_sub(1));
                }
            }
            len => self.cursor = self.cursor.min(len - 1),
        }
    }
}

#[cfg(test)]
mod grid_tests {
    use super::grid_step;

    #[test]
    fn a_grid_steps_by_rows_and_its_sections_start_rows_of_their_own() {
        // 4 columns, 7 pictures, one section: as the grid always moved.
        assert_eq!(grid_step(1, 4, None, 6, true), 5);
        assert_eq!(grid_step(2, 4, None, 6, true), 6, "the short last row");
        assert_eq!(grid_step(5, 4, None, 6, true), 5);
        assert_eq!(grid_step(5, 4, None, 6, false), 1);
        // This week 0..=2, earlier 3..=6 on a row of their own.
        assert_eq!(grid_step(1, 4, Some(3), 6, true), 4, "same column below");
        assert_eq!(grid_step(2, 4, Some(3), 6, true), 5);
        assert_eq!(grid_step(4, 4, Some(3), 6, false), 1);
        assert_eq!(grid_step(6, 4, Some(3), 6, false), 2, "the nearest one");
        assert_eq!(grid_step(0, 4, Some(3), 6, false), 0);
        assert_eq!(grid_step(5, 4, Some(3), 6, true), 5);
    }
}
