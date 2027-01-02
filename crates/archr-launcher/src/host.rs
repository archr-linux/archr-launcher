//! The launchers' main loop without its painter: everything a pass of the
//! loop does that is not drawing, sound, pictures or SDL events. The SDL
//! launcher (`main.rs`) and the Clássico both run it, each with its own
//! `Frontend`; the order of the work inside a pass is the one the loop has
//! always had, so both behave alike.
use crate::{
    appearance, audio,
    cheevos::Lookup,
    convert,
    library::Library,
    modules::{self, Modules, Notice},
    moonlight, netplay,
    notice::{self, Severity},
    paths::Paths,
    reports,
    rescrape::Rescrape,
    resume::{self, Records, Start},
    saves::{self, Entry, Task},
    settings,
    state::{App, Button, DataSource, Outcome, Screen, SessionAction},
    store,
    toasts::{self, Spool},
    wifi,
};
use archr_config::SystemCfg;
use archr_index::library_news;
use archr_ui::{
    appearance::Appearance,
    apps::{Effect as AppEffect, Session},
    i18n::I18n,
    idle::Background as IdleBackground,
    netplay::{Effect, Lobby},
    pad::Remap,
    settings::{Id, Page},
    shell::Shell,
    sounds::Event as Sound,
    toast::{Category, Kind, Prefs, Toast},
    Theme,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Wayland app_id matched by the compositor rules (sway focus/seat, OSD).
/// Both launchers use it, so the same rules hold for either.
pub const APP_ID: &str = "archr-launcher";
/// "Check at startup" waits this long, so it never slows the first screens.
pub const UPDATE_CHECK_DELAY: Duration = Duration::from_secs(20);
/// runemu.sh's record of the running game (ROM path, then its PID).
pub const CURRENT_GAME: &str = "/run/archr/current-game";
/// The visible window of an app's screen rests this long before it is told.
pub const VISIBLE: Duration = Duration::from_millis(150);
/// Recent games the Continue shelf shows at most.
pub const HOME_RECENT: usize = 12;
/// An eject's end. Asked from the START menu: a toast says it can come
/// out, or who uses it (m24h), and the row loses its icon. From the
/// Storage page the full launcher's banner said it; the Clássico, with
/// no banner, gets the toast as well (m24d). A busy one asked there
/// has its question on the page.
fn told_ejected(
    ejected: archr_ui::settings::storage::Ejected,
    app: &mut App,
    paths: &Paths,
    fe: &mut impl Frontend,
) {
    use archr_ui::settings::{information_value as value, storage::busy_title};
    if ejected.start {
        app.hub_ejected();
    }
    app.removables = crate::removable::list(paths);
    let shell = fe.shell();
    let catalog = &shell.catalog;
    let toast = match (&ejected.result, ejected.start || app.classic) {
        (Ok(()), true) => {
            let (title, label) = ejected.drive.ejected();
            Toast::new(Kind::Done, Category::Storage, catalog.text(title)).detail(label)
        }
        (Err(holder), true) if ejected.start => Toast::new(
            Kind::Error,
            Category::Storage,
            catalog.text(busy_title(ejected.drive.usb)),
        )
        .detail(value(catalog, holder.advice())),
        _ => return,
    };
    shell.toasts.answer(toast, Instant::now());
}

/// How often an open START menu looks again for cards and pendrives.
const REMOVABLES_EVERY: Duration = Duration::from_secs(2);

/// What the loop asks of the launcher that draws it: its screen state, its
/// painter, its sounds and its controls.
pub trait Frontend {
    /// The screen state both launchers keep alike.
    fn shell(&mut self) -> &mut Shell;
    /// The painter's own timers (art loading, status readers, blinking):
    /// true when the screen must be drawn again.
    fn tick(&mut self) -> bool;
    /// Something on the screen moves: the loop draws again at once.
    fn animating(&self) -> bool;
    /// A press is handled: finish moves under way, never queue them.
    fn snap_animations(&mut self);
    /// The theme folder the painter uses now.
    fn theme_dir(&self) -> Option<&Path>;
    /// A new look from Appearance: `theme` (already applied to the loop's
    /// state) in `theme_dir`; `reload` when its fonts or folder changed.
    fn apply_look(
        &mut self,
        look: &Appearance,
        theme: &Theme,
        theme_dir: Option<PathBuf>,
        reload: bool,
    ) -> Result<(), String>;
    /// Pictures that changed on disk are read again.
    fn forget_art(&mut self, art: Forget);
    /// Settings › Controls › Menu buttons, applied to the controls.
    fn set_remap(&mut self, remap: Remap, face_letters: [char; 4]);
    /// The controllers' configuration a game is handed.
    fn controller_configuration(&self) -> String;
    /// A direction or shoulder is held (its repeat is armed).
    fn holding(&self) -> bool;
    fn is_held(&self, button: Button) -> bool;
    /// Repeats of the button held so far.
    fn repeats(&self) -> u32;
    /// Forgets held buttons (a dialog took them, or the screen changed).
    fn clear_repeat(&mut self);
    fn sound(&mut self, cue: Sound);
    /// Settings › Sound: navigation sounds on, their volume, theme music.
    fn configure_sounds(&mut self, on: bool, volume: u8, music: bool);
    /// The system the cursor rests on (its sound plays after a while).
    fn sound_focus(&mut self, system: Option<&str>, now: Instant);
    /// An app has the screen (and may sound): the music waits.
    fn hold_music(&mut self, held: bool);
    fn poll_sounds(&mut self);
    /// The output is wanted again (a press, back from a hand-off).
    fn wake_sounds(&mut self);
}

/// Which pictures `Frontend::forget_art` drops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forget {
    /// The games' covers (a scrape re-read systems).
    Covers,
    /// Covers, screen shots and logos (one game scraped again).
    Rescraped,
    /// Screen shots (a save task re-read a system).
    Shots,
}

/// The command line both launchers take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub windowed: bool,
    /// A window of another screen's size, to see a layout on a PC.
    pub window_size: (u32, u32),
    pub roms_screen: bool,
    pub script: Option<String>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Run(Options),
    /// `--help` or `--check-module` did their work: nothing to run.
    Done,
}

/// Reads the command line of the launcher called `name`.
pub fn parse_args(mut args: impl Iterator<Item = String>, name: &str) -> Result<Parsed, String> {
    let mut options = Options {
        windowed: false,
        window_size: (640, 480),
        roms_screen: false,
        script: None,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--windowed" => options.windowed = true,
            "--window-size" => {
                let size = args.next().ok_or("--window-size requires WIDTHxHEIGHT")?;
                options.window_size = size
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
                    .filter(|&(w, h)| (240..=4096).contains(&w) && (240..=4096).contains(&h))
                    .ok_or_else(|| format!("--window-size {size}: expected e.g. 1280x720"))?;
                options.windowed = true;
            }
            "--roms-migrate-screen" => options.roms_screen = true,
            "--script" => {
                options.script = Some(args.next().ok_or("--script requires a button sequence")?)
            }
            "--help" => {
                println!(
                    "{name} [--windowed] [--window-size WIDTHxHEIGHT] [--check-module <dir>] [--roms-migrate-screen]"
                );
                return Ok(Parsed::Done);
            }
            "--check-module" => {
                let dir = PathBuf::from(args.next().ok_or("--check-module requires a folder")?);
                return match modules::check_module(&dir) {
                    Ok(warnings) => {
                        warnings.iter().for_each(|w| println!("warning: {w}"));
                        println!("{}: ok", dir.display());
                        Ok(Parsed::Done)
                    }
                    Err(errors) => Err(errors.join("\n")),
                };
            }
            _ => return Err(format!("Unknown argument: {arg}")),
        }
    }
    if options.script.is_some() && !options.windowed {
        return Err("--script requires --windowed".to_owned());
    }
    Ok(Parsed::Run(options))
}

/// What the startup worker read for the loop, beside the first frame.
pub struct Startup {
    pub theme: Theme,
    pub base: Theme,
    pub theme_dir: Option<PathBuf>,
    pub library: Library,
    pub netplay: bool,
    pub cheevos: bool,
    pub mangohud: bool,
    pub start: Start,
}

/// The loop's state that is not the painter's.
pub struct Host {
    pub paths: Paths,
    pub theme: Theme,
    pub size: (u32, u32),
    pub app: App,
    pub library: Library,
    pub settings: settings::Runtime,
    pub modules: Modules,
    pub rooms: netplay::Runtime,
    pub moonlight: moonlight::Runtime,
    pub progress: saves::Worker,
    pub converter: convert::Runner,
    pub spool: Spool,
    /// When to look again for lists changed by the panel's page.
    lists_next: Instant,
    pub idle: crate::idle::Idle,
    pub banner_timer: notice::Timer,
    /// The screen must be drawn again.
    pub dirty: bool,
    /// A terminal outcome waiting for pending writes.
    pub deferred: Option<Outcome>,
    /// Closing: the next pass that has nothing pending ends the loop.
    pub closing: bool,
    /// The idle screen's choices, as read this pass.
    pub idle_prefs: archr_ui::idle::Prefs,
    /// The resume at power on: its game, then the countdown.
    pub resuming: Option<(resume::Record, Option<Instant>)>,
    /// `screen.visible`: since when the window drawn differs from the
    /// one last told to the app (told once it rests `VISIBLE`).
    pub visible_since: Option<Instant>,
    /// The startup configuration, until the loop starts.
    pub startup_config: Option<SystemCfg>,
    /// The recent games are read for `App::recent` without a home view
    /// (the Clássico's Continuar row).
    pub want_recent: bool,
    /// The front draws the cards' time bars: redraw while any shows.
    pub toast_bars: bool,
    /// The idle screen's wait instead of Battery and power's (tests).
    pub idle_after: Option<Duration>,
    npu: Option<JoinHandle<Vec<String>>>,
    output_scale: Option<JoinHandle<Option<Vec<String>>>>,
    refresh: Option<JoinHandle<archr_ui::settings::refresh::Rates>>,
    records: Option<(Records, Option<Vec<resume::Record>>)>,
    home_records: Option<(Records, Option<Vec<resume::Record>>)>,
    recent_due: bool,
    returning: Option<store::Place>,
    open_row: bool,
    module_focus: Option<(String, Option<(String, String)>)>,
    seen_errors: u64,
    switcher_count: usize,
    resume_wait: Duration,
    update_check: Option<Instant>,
    was_browsing: bool,
    /// The START menu was open on the last pass, and when it reads what
    /// can be ejected again.
    was_hub: bool,
    next_removables: Instant,
    /// The mount table the START menu's removables were read from: they
    /// are read again only when it changes (or the menu opens again).
    removable_mounts: crate::removable::MountWatch,
    app_copies: HashMap<PathBuf, PathBuf>,
    app_asked: Vec<PathBuf>,
    visible_told: Option<(String, String, usize, usize)>,
    cheevos: Option<Lookup>,
    rescrape: Option<Rescrape>,
    details_rom: Option<PathBuf>,
    resync_from: Option<u64>,
    core_change: Option<(String, usize, (String, String))>,
    usb_seq: u64,
    update_checked: Option<Instant>,
    update_ended: bool,
    theme_news: toasts::StoreNews,
    card_news: Option<std::sync::mpsc::Receiver<crate::cardnews::Counts>>,
    module_news: toasts::StoreNews,
    settings_news: bool,
    scrape_outcome: Option<&'static str>,
    hotkeys_paused: bool,
    idle_records: Option<(Records, Option<Vec<resume::Record>>)>,
}

/// What `Host::before_handoff` keeps for `Host::after_handoff`.
pub struct HandOff {
    banner: Option<String>,
    game: bool,
}

/// The loop's state before the first frame: the screen it opens on and the
/// notice it shows. Nothing here starts a worker but the two hardware
/// questions; the rest waits for `Host::new`, after the first frame.
pub struct Opening {
    /// The other launcher failed 3 times and the session opened this one:
    /// whether it was the Clássico (m09c), said once.
    pub fallback: Option<bool>,
    pub app: App,
    pub library: Library,
    pub theme: Theme,
    base: Theme,
    theme_dir: Option<PathBuf>,
    banner_timer: notice::Timer,
    npu: Option<JoinHandle<Vec<String>>>,
    output_scale: Option<JoinHandle<Option<Vec<String>>>>,
    refresh: Option<JoinHandle<archr_ui::settings::refresh::Rates>>,
    records: Option<(Records, Option<Vec<resume::Record>>)>,
    resuming: Option<(resume::Record, Option<Instant>)>,
    returning: Option<store::Place>,
    powered_on: bool,
}

/// The first screen, from what the startup worker read.
pub fn open(paths: &Paths, began: Instant, startup: Startup, shell: &mut Shell) -> Opening {
    let Startup {
        theme,
        base,
        theme_dir,
        mut library,
        netplay,
        cheevos,
        mangohud,
        start,
    } = startup;
    let mut app = App::new(1);
    // Error reports are on by default: said once (Relatorios-aviso).
    if reports::notice_due(paths) {
        app.reports_notice = Some(Default::default());
    }
    app.set_view(&theme.view(&theme.active_view));
    app.netplay = netplay;
    app.cheevos = cheevos;
    app.mangohud = mangohud;
    // AI upscaling on the NPU: asked once, beside the first frames.
    let npu = Some({
        let paths = paths.clone();
        std::thread::spawn(move || settings::npu_systems(&paths))
    });
    // The output scale: asked once too.
    let output_scale = Some({
        let paths = paths.clone();
        std::thread::spawn(move || settings::output_scale_systems(&paths))
    });
    let refresh = Some({
        let paths = paths.clone();
        std::thread::spawn(move || settings::refresh_rates(&paths))
    });
    app.compat = settings::compat_supported(paths);
    // The switcher waits for the records; the resume for its game's system.
    let mut records = None;
    let mut resuming = None;
    // Back where the last game was chosen when coming back from a game; a
    // power on (Start::Boot) opens on the first system.
    let powered_on = matches!(start, Start::Boot);
    let returning = matches!(start, Start::Plain)
        .then(|| library.place().cloned())
        .flatten();
    match start {
        Start::Plain | Start::Boot => {}
        Start::Switcher => {
            app.screen = Screen::Switcher;
            records = Some((Records::read(paths), None));
        }
        Start::Resume(record) => {
            app.screen = Screen::Resume;
            resuming = Some((record, None::<Instant>));
        }
    }
    // The first boot's question (m21), until it is answered once.
    let chosen = paths.store.join(LAUNCHER_CHOSEN).exists()
        || SystemCfg::load(&paths.config)
            .ok()
            .and_then(|cfg| cfg.get_setting(Id::LauncherUi.key(), None, None))
            .is_some();
    // The session asks for it on a console where no launcher was ever
    // chosen (`ASK`); a test's or a copied root does not.
    if !chosen && paths.at(ASK).exists() {
        app.launcher_choice = Some(false);
    }
    let fallback = take_fallback(paths);
    let first = library.banner.take();
    let banner_timer =
        notice::Timer::new(Severity::of(first.as_ref().map_or("", |m| m.key)), began);
    shell.banner = first.map(|m| m.render(&shell.catalog));
    // The other launcher failed 3 times in a row: said over the first screen.
    let banner_timer = match fallback {
        Some(classic) => {
            let key = if classic {
                "mini.fallback_classic"
            } else {
                "mini.fallback_full"
            };
            shell.banner = Some(shell.catalog.text(key));
            notice::Timer::new(Severity::Error, began)
        }
        None => banner_timer,
    };
    Opening {
        fallback,
        app,
        library,
        theme,
        base,
        theme_dir,
        banner_timer,
        npu,
        output_scale,
        refresh,
        records,
        resuming,
        returning,
        powered_on,
    }
}

impl Opening {
    /// After the first frame: the library's scans and the modules start, and
    /// the configuration is read for the rest of the startup.
    pub fn start(&mut self, paths: &Paths, language: &str) -> (Modules, Option<SystemCfg>) {
        self.library.start();
        // Modules start after the first frame; daemons two seconds later.
        let modules = Modules::start(modules::Config::production(paths, language));
        (modules, SystemCfg::load(&paths.config).ok())
    }
}

impl Host {
    /// The rest of the loop's state, once the first frame is shown and the
    /// sounds are open: `size` is the screen's.
    pub fn new(
        paths: Paths,
        opening: Opening,
        modules: Modules,
        startup_config: Option<SystemCfg>,
        size: (u32, u32),
    ) -> Self {
        let Opening {
            fallback: _,
            app,
            mut library,
            theme,
            base,
            theme_dir,
            banner_timer,
            npu,
            output_scale,
            refresh,
            records,
            resuming,
            mut returning,
            powered_on,
        } = opening;
        let mut app = app;
        let saved_number = |key: &str, default: u64| {
            startup_config
                .as_ref()
                .and_then(|cfg| cfg.get_setting(key, None, None))
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        let switcher_count = saved_number("launcher.switcher.count", 8) as usize;
        let resume_wait = Duration::from_secs(saved_number("launcher.resume.wait", 3).clamp(1, 60));
        let mut settings = settings::Runtime::new(paths.clone());
        // The first opening of Settings shows the saved values, not the
        // defaults, while its worker reads the rest (issue 74).
        if let Some(cfg) = startup_config.as_ref() {
            settings::seed_values(cfg, &mut settings.state);
        }
        let saved = |id: Id| {
            startup_config
                .as_ref()
                .and_then(|cfg| cfg.get_setting(id.key(), None, None))
                .unwrap_or_else(|| id.default_value().into())
        };
        library.show_empty = saved(Id::ShowEmpty) == "1";
        library.collections_last = theme.collections_last;
        // Settings › Launcher › Open on: a power on may come back where the last
        // game was chosen, or to its system's row.
        // Last system: that system's row, or its list on a home root.
        let mut open_row = false;
        if powered_on {
            returning = match saved(Id::OpenAt).as_str() {
                "game" => library.place().cloned(),
                "system" => {
                    open_row = true;
                    library.place().map(|place| store::Place {
                        row: place.row.clone(),
                        game: None,
                    })
                }
                _ => None,
            };
        }
        // Read before Settings first opens: the details screen needs them now.
        let toasts = Page::Toasts.rows().iter().map(|row| row.id);
        for id in [Id::UpdateNotify, Id::PreviewVideo]
            .into_iter()
            .chain(toasts)
        {
            settings.state.values.insert(id, saved(id));
        }
        let update_check =
            (saved(Id::UpdateBoot) == "1").then(|| Instant::now() + UPDATE_CHECK_DELAY);
        // The theme store's badge looks with the system update, never before.
        let card_news = crate::cardnews::watch(&paths);
        settings.watch_themes(update_check.map(|_| UPDATE_CHECK_DELAY));
        // The START menu's row, and the copy the Start shortcuts page edits.
        app.shortcuts = library.shortcuts().clone();
        settings.state.shortcuts.saved = app.shortcuts.clone();
        // An update still running from before (the launcher restarted): its screen.
        settings.watch_update();
        settings.state.base_theme = base;
        settings.state.base_dir = theme_dir;
        let rooms = netplay::Runtime::new(paths.clone());
        let moonlight = moonlight::Runtime::new(paths.clone(), size);
        let progress = saves::Worker::new(&paths);
        // The one owner of save conversion work, for Settings and the game menu.
        let converter = convert::Runner::new(convert::Env::new(&paths));
        // Toasts (Avisos): the spool, and what was last seen of the news the
        // launcher itself watches.
        let spool = Spool::new(&paths);
        // Settings were reorganized (0.8.0): told once to who knew the old ones.
        let settings_news = toasts::settings_reorganized(&paths);
        // A flag a launcher that died left behind pauses nothing, but goes too.
        pause_hotkeys(&paths, false);
        // The idle screen (Inatividade): its timer, the backlight and the
        // player's answer; the game played last is read when it opens.
        let idle = crate::idle::Idle::new(&paths, Instant::now());
        let idle_prefs = archr_ui::idle::Prefs::read(|id| settings.state.value(id));
        Self {
            paths,
            theme,
            size,
            app,
            library,
            settings,
            modules,
            rooms,
            moonlight,
            progress,
            converter,
            spool,
            lists_next: Instant::now(),
            idle,
            banner_timer,
            dirty: false,
            deferred: None,
            closing: false,
            idle_prefs,
            resuming,
            visible_since: None,
            startup_config,
            want_recent: false,
            toast_bars: true,
            idle_after: None,
            npu,
            output_scale,
            refresh,
            records,
            // The shelves' recent games: the same records, read once and
            // kept, and whether the Continue shelf must be found again.
            home_records: None,
            recent_due: true,
            returning,
            open_row,
            module_focus: None,
            seen_errors: 0,
            switcher_count,
            resume_wait,
            update_check,
            was_browsing: true,
            was_hub: false,
            next_removables: Instant::now(),
            removable_mounts: crate::removable::MountWatch::default(),
            // The host's copies of the pictures the app's screen asked for,
            // by the module's relative path, and what was asked last.
            app_copies: HashMap::new(),
            app_asked: Vec::new(),
            visible_told: None,
            cheevos: None,
            rescrape: None,
            // The ROM on the details screen, followed across re-reads of its system.
            details_rom: None,
            // Settings › Launcher › Resync under way: the overview it waits past.
            resync_from: None,
            // A game menu core change: the game and its pair before, until the menu closes.
            core_change: None,
            usb_seq: 0,
            update_checked: None,
            update_ended: false,
            theme_news: toasts::StoreNews::new(toasts::Shop::Themes),
            card_news,
            module_news: toasts::StoreNews::new(toasts::Shop::Modules),
            settings_news,
            scrape_outcome: None,
            hotkeys_paused: false,
            idle_records: None,
        }
    }

    /// The work of a pass before its frame: settings, modules, workers,
    /// notices, records, the resume and the lists.
    pub fn poll(&mut self, fe: &mut impl Frontend) -> Result<(), String> {
        let paths = &self.paths;
        let (width, height) = self.size;
        let settings = &mut self.settings;
        let app = &mut self.app;
        let library = &mut self.library;
        let previous_setting = settings.state.pending;
        let (settings_dirty, language) = settings.poll();
        let shell = fe.shell();
        // Remote support: the session and the network as the status bar reads them.
        self.dirty |= settings.state.remote_sync(shell.support(), shell.online());
        if settings_dirty
            && previous_setting == Some(Id::Timezone)
            && settings.state.pending.is_none()
            && settings.state.error.is_none()
        {
            shell.invalidate_settings_clock();
        }
        // A radio switch's reply: the status bar and the Start menu read the
        // radios on their own 30 s cycle, so read them now or they lag behind.
        if matches!(previous_setting, Some(Id::WifiSwitch | Id::BtSwitch))
            && settings.state.pending.is_none()
        {
            if let Some(refresh) = shell.wifi_refresh_signal() {
                refresh();
            }
        }
        // The clock format's own reply: a failed scan elsewhere never blocks it.
        if previous_setting == Some(Id::ClockFormat) && settings.state.pending.is_none() {
            shell.set_settings_clock_format(settings.state.value(Id::ClockFormat));
        }
        self.dirty |= settings_dirty;
        if !settings.state.loading {
            fe.set_remap(
                settings.state.remap(),
                archr_ui::pad::face_letters(&settings.state.bindings()),
            );
            fe.configure_sounds(
                settings.state.value(Id::Sounds) == "1",
                settings.state.value(Id::SoundsVolume).parse().unwrap_or(60),
                settings.state.value(Id::ThemeMusic) == "1",
            );
        }
        if settings.state.error_seq != self.seen_errors {
            self.seen_errors = settings.state.error_seq;
            fe.sound(Sound::Error);
            let shell = fe.shell();
            // A reply that came after Settings closed: no page can say it.
            if let Some(text) = settings.state.error_text(&shell.catalog) {
                if !settings.active {
                    let title = shell.catalog.text("toast.failed");
                    let toast = Toast::new(Kind::Error, Category::Errors, title).detail(text);
                    shell.toasts.push(toast, Instant::now());
                }
            }
        }
        if let Some(ejected) = settings.state.storage.ejected.take() {
            told_ejected(ejected, app, paths, fe);
            self.next_removables = Instant::now() + REMOVABLES_EVERY;
            self.dirty = true;
        }
        if settings.take_launch_saved() {
            library.reload_config();
        }
        // Ports-panfrost's switch: reboot once persisted, else say why not.
        match settings.take_gpu_switch() {
            Some(Ok(())) => self.deferred = Some(Outcome::Action(SessionAction::Reboot)),
            Some(Err(error)) => {
                log::warn!("GPU driver switch failed: {error}");
                let shell = fe.shell();
                // As the settings page says a script's failure.
                shell.banner = Some(shell.catalog.text("settings.failed"));
                self.banner_timer.restart(Severity::Error, Instant::now());
                self.dirty = true;
            }
            None => {}
        }
        if let Some(look) = settings.state.applied.take() {
            let base = &settings.state.base_theme;
            let next = look.apply(&base.fitted(width, height));
            // Fonts and system art load with the theme; colors apply at once.
            let reload = next.font != self.theme.font
                || next.font_semibold != self.theme.font_semibold
                || next.font_bold != self.theme.font_bold
                || settings.state.base_dir.as_deref() != fe.theme_dir();
            self.theme = next;
            library.collections_last = self.theme.collections_last;
            appearance::publish_osd_theme(paths, &self.theme);
            app.set_view(&self.theme.view(&self.theme.active_view));
            fe.apply_look(&look, &self.theme, settings.state.base_dir.clone(), reload)?;
            self.dirty = true;
        }
        if let Some(systems) = settings.take_scraped() {
            library.reload(&systems);
            fe.forget_art(Forget::Covers);
            self.dirty = true;
        }
        // Settings › Library and System: their readings on every visit, and
        // the end of a resync, once the counts read from the folders arrive.
        if settings.active && settings.state.launcher_wants_look() {
            let facts = settings::launcher::facts(library, paths);
            settings.state.launcher_facts(facts);
            self.dirty = true;
        }
        if self
            .resync_from
            .is_some_and(|seq| library.overview_seq != seq)
        {
            self.resync_from = None;
            let facts = settings::launcher::facts(library, paths);
            settings.state.launcher_facts(facts);
            settings.state.note("launcher.resynced".into());
            self.dirty = true;
        }
        if let Some(value) = settings.state.values.get(&Id::ShowEmpty) {
            let on = value == "1";
            if library.show_empty != on {
                library.show_empty = on;
                app.follow_row(library);
                self.dirty = true;
            }
        }
        self.dirty |= self.moonlight.poll();
        if self.update_check.is_some_and(|at| Instant::now() >= at) {
            self.update_check = None;
            // Unless the Updates page already looked meanwhile.
            if settings.state.updates.checked.is_none() {
                settings.check_updates();
            }
        }
        if settings.take_reattached() {
            settings.open_updates();
            self.dirty = true;
        }
        let updates = if settings.state.value(Id::UpdateNotify) == "1" {
            settings.state.updates.count()
        } else {
            0
        };
        self.dirty |= app.updates != updates;
        app.updates = updates;
        let now = Instant::now();
        let shell = fe.shell();
        shell.toasts.prefs = Prefs::read(|id| settings.state.value(id));
        for toast in self.spool.poll(now) {
            shell.toasts.push(toast, now);
        }
        if now >= self.lists_next {
            self.lists_next = now + Duration::from_secs(1);
            let folders = library_news::take(&paths.at(library_news::DIR));
            if !folders.is_empty() {
                library.folders_changed(&folders);
                self.dirty = true;
            }
        }
        if self.settings_news && settings.active && !settings.state.loading {
            self.settings_news = false;
            toasts::settings_reorganized_said(paths);
            let title = shell.catalog.text("settings.reorganized_title");
            let detail = shell.catalog.text("settings.reorganized");
            shell.toasts.push(
                Toast::new(Kind::Info, Category::Updates, title).detail(detail),
                now,
            );
            self.dirty = true;
        }
        // The pages that already say this news themselves.
        let page = settings.active.then(|| settings.state.page());
        let on_updates = matches!(page, Some(Page::Updates | Page::UpdatePackages));
        let news = &settings.state.updates;
        if news.checked != self.update_checked {
            self.update_checked = news.checked;
            let found = news.report.as_ref().filter(|r| !r.packages.is_empty());
            if let Some(report) = found.filter(|_| !on_updates) {
                let said = format!("{} {}", report.new_version, report.packages.len());
                if toasts::first_this_boot(paths, "updates", &said) {
                    shell
                        .toasts
                        .push(toasts::found(&shell.catalog, report), now);
                }
            }
        }
        let ended = news
            .run
            .as_ref()
            .and_then(|run| toasts::ended(&shell.catalog, run));
        if let Some(toast) = ended.clone().filter(|_| !self.update_ended && !on_updates) {
            shell.toasts.push(toast, now);
        }
        self.update_ended = ended.is_some();
        let outcome = settings.state.scrape.outcome;
        if outcome != self.scrape_outcome {
            self.scrape_outcome = outcome;
            let failed = outcome.filter(|key| {
                !matches!(*key, "settings.scrape_done" | "settings.scrape_cancelled")
            });
            if let Some(key) = failed.filter(|_| page != Some(Page::Scraper)) {
                let title = shell.catalog.text("toast.scrape_failed");
                let toast = Toast::new(Kind::Error, Category::Errors, title);
                shell
                    .toasts
                    .push(toast.detail(shell.catalog.text(key)), now);
            }
        }
        // Joined on the Wi-Fi page: the page says it.
        if let Some(joined) = shell
            .take_wifi_change()
            .filter(|_| page != Some(Page::Wifi))
        {
            let toast = if joined {
                let ssid = shell
                    .wifi_network()
                    .or_else(|| {
                        SystemCfg::load(&paths.config)
                            .ok()
                            .and_then(|cfg| cfg.get_setting("wifi.ssid", None, None))
                    })
                    .unwrap_or_default();
                Toast::new(
                    Kind::Done,
                    Category::Network,
                    shell.catalog.text("toast.wifi_joined"),
                )
                .detail(ssid)
            } else {
                Toast::new(
                    Kind::Info,
                    Category::Network,
                    shell.catalog.text("toast.wifi_lost"),
                )
            };
            shell.toasts.push(toast, now);
        }
        // The cards change and their time bars move.
        // Not under the idle screen, which shows none. A front without time
        // bars (the Clássico) redraws only when the cards change.
        self.dirty |= self.toast_bars && shell.idle.is_none() && !shell.toasts.shown().is_empty();
        if let Some(shortcuts) = settings.state.take_shortcuts() {
            library.set_shortcuts(shortcuts.clone());
            app.shortcuts = shortcuts;
        }
        for event in self.modules.poll() {
            match event {
                modules::Event::View(view) => {
                    // The pictures of the games module items are about.
                    let images = &mut settings.state.modules.images;
                    for game in view
                        .items
                        .values()
                        .flatten()
                        .filter_map(|i| i.game.as_ref())
                    {
                        if images.contains_key(game) {
                            continue;
                        }
                        let (system, key) = game;
                        let image = library
                            .emulated(system, key)
                            .and_then(|n| library.games(system).get(n)?.image.clone());
                        if let Some(image) = image {
                            images.insert(game.clone(), image);
                        }
                    }
                    // App rows and the Modules row come and go: the cursor
                    // stays on its row.
                    let apps = crate::library::app_rows(paths, view.apps());
                    let listed = view.listed_games();
                    if library.apps != apps || library.modules() != listed.as_slice() {
                        let row = app.rows(library).get(app.cursor).cloned();
                        library.apps = apps;
                        library.set_modules(listed);
                        let rows = app.rows(library);
                        if let Some(at) = row.and_then(|r| rows.iter().position(|n| *n == r)) {
                            if app.screen == Screen::Systems {
                                app.cursor = at;
                            }
                        }
                        app.modules_changed(library);
                    }
                    app.modules = view.clone();
                    settings.state.set_modules(view);
                }
                modules::Event::Screens(module, messages) => {
                    let shell = fe.shell();
                    let mut notice = false;
                    if let Some(session) = shell.app.as_mut().filter(|s| s.module == module) {
                        // Only the batch's last toast shows, with one sound.
                        let mut toast = None;
                        for message in messages {
                            match message {
                                archr_ui::apps::Message::Toast(text, tone) => {
                                    toast = Some((text, tone))
                                }
                                message => session.apply(message),
                            }
                        }
                        if let Some((text, tone)) = toast {
                            let bad = tone == archr_ui::modules::Tone::Bad;
                            let severity = if bad { Severity::Error } else { Severity::Info };
                            shell.banner = Some(text);
                            self.banner_timer.restart(severity, Instant::now());
                            notice = true;
                        }
                    }
                    if notice {
                        fe.sound(Sound::Notice);
                    }
                }
                modules::Event::Pictures(module, copies) => {
                    if fe.shell().app.as_ref().is_some_and(|s| s.module == module) {
                        self.app_copies.extend(copies);
                    }
                }
                modules::Event::AppClosed(module) => {
                    let shell = fe.shell();
                    // Gone without the user leaving it.
                    if let Some(session) = shell.app.take_if(|s| s.module == module) {
                        let text = shell
                            .catalog
                            .format("apps.stopped", &[("name", &session.name)]);
                        shell.banner = Some(text);
                        self.banner_timer.restart(Severity::Error, Instant::now());
                    }
                }
                modules::Event::Installed(system) => library.installed(&system),
                modules::Event::Store(reply) => settings.state.module_store_reply(reply),
                modules::Event::Config => library.reload_config(),
                modules::Event::Refresh(rate) => settings.try_refresh(&rate),
                modules::Event::Launch {
                    system,
                    game_key,
                    owned,
                } => {
                    // Through the same path as the user's own choice: the
                    // hand-off, the module stop and the pending writes.
                    let game = library
                        .emulated(&system, &game_key)
                        .or_else(|| owned.then(|| library.find(&system, &game_key)).flatten());
                    if let (Some(game), None, None, false) = (
                        game,
                        &self.deferred,
                        &fe.shell().lobby,
                        self.moonlight.active,
                    ) {
                        settings.close();
                        self.deferred = Some(Outcome::Launch { system, game });
                    } else {
                        log::warn!("A module's launch of {system}/{game_key} was refused");
                    }
                }
                modules::Event::Notice(notice) => {
                    let severity = match notice {
                        Notice::Updated(..) | Notice::Text(_) | Notice::System(..) => {
                            Severity::Info
                        }
                        _ => Severity::Error,
                    };
                    let shell = fe.shell();
                    let (key, name) = match notice {
                        Notice::Disabled(name) => ("modules.disabled_notice", name),
                        Notice::RolledBack(name) => ("modules.rolled_back", name),
                        Notice::TooMany(name) => ("modules.too_many", name),
                        Notice::System(name, key) => (key, name),
                        Notice::Updated(name, version) => {
                            let text = shell.catalog.format(
                                "modules.auto_updated",
                                &[("name", &name), ("version", &version)],
                            );
                            ("", text)
                        }
                        Notice::Text(text) => ("", text),
                    };
                    shell.banner = Some(if key.is_empty() {
                        name
                    } else {
                        shell.catalog.format(key, &[("name", &name)])
                    });
                    self.banner_timer.restart(severity, Instant::now());
                    fe.sound(Sound::Notice);
                }
            }
            self.dirty = true;
        }
        // Store updates, marked on the store shortcuts like the system's.
        let stores = if settings.state.value(Id::UpdateNotify) == "1" {
            (settings.state.store.outdated(), app.modules.outdated())
        } else {
            (0, 0)
        };
        self.dirty |= (app.theme_updates, app.module_updates) != stores;
        (app.theme_updates, app.module_updates) = stores;
        let shell = fe.shell();
        // And told once, as the system's are, unless that store is open.
        let theme_name = |folder: &str| {
            let names = settings.state.theme_names.get(folder);
            let name = names.and_then(|n| n.get(shell.catalog.language()));
            name.unwrap_or(folder).to_owned()
        };
        let themes = settings.state.store.updates();
        let on_themes = matches!(page, Some(Page::Store | Page::StoreTheme));
        let on_modules = matches!(page, Some(Page::ModuleStore | Page::ModuleOffer));
        let found = [
            self.theme_news
                .check(paths, &shell.catalog, &themes, theme_name, on_themes),
            self.module_news.check(
                paths,
                &shell.catalog,
                &app.modules.updates(),
                str::to_owned,
                on_modules,
            ),
        ];
        for toast in found.into_iter().flatten() {
            shell.toasts.push(toast, now);
        }
        // The idle screen shows no cards: the news wait for it to leave.
        while let Some(counts) = self
            .card_news
            .as_ref()
            .filter(|_| shell.idle.is_none())
            .and_then(|rx| rx.try_recv().ok())
        {
            let toast = crate::cardnews::toast(&shell.catalog, counts);
            shell.toasts.push(toast, now);
            self.dirty = true;
        }
        if let Some(language) = &language {
            self.modules.language(language);
        }
        if let Some(language) = language {
            shell.catalog = I18n::load(
                &paths.at("/usr/share/archr-launcher/locales"),
                Some(&language),
                None,
            );
        }
        if let Some(lobby) = &mut shell.lobby {
            self.dirty |= self.rooms.poll(lobby);
        }
        // No change notification exists: re-read `global.netplay` on returning
        // to the systems screen (e.g. from the settings pages).
        let browsing = app.at_root() && !settings.active && shell.lobby.is_none();
        if browsing && !self.was_browsing {
            self.rooms.recheck();
        }
        self.was_browsing = browsing;
        if let Some(on) = self.rooms.enabled() {
            app.netplay = on;
        }
        self.dirty |= fe.tick() || fe.animating();
        let shell = fe.shell();
        app.radios = shell.radios();
        // What can be ejected, read while the START menu is open (on
        // opening it, then whenever the mount table changes, looked at
        // every 2 s: a pendrive udevil mounts after the menu opened, one
        // pulled, one plugged again under the same label).
        let hub = matches!(app.screen, Screen::StartHub { .. });
        let now = Instant::now();
        if hub && (!self.was_hub || now >= self.next_removables) {
            if !self.was_hub {
                self.removable_mounts.forget();
            }
            self.dirty |= self.removable_mounts.follow(paths, &mut app.removables);
            self.next_removables = now + REMOVABLES_EVERY;
        }
        self.was_hub = hub;
        let selected_system = if app.screen == Screen::Systems {
            app.rows(library).get(app.cursor).cloned()
        } else {
            None
        };
        fe.sound_focus(
            browsing.then_some(selected_system.as_deref()).flatten(),
            Instant::now(),
        );
        // No module screenshot while any Settings page is open (passwords,
        // keys, the network).
        self.modules.private(settings.active);
        let app_open = fe.shell().app.is_some();
        // What the user rests on, for modules (debounced by the host).
        let focus = match &app.screen {
            _ if settings.active || app_open => None,
            Screen::Systems => selected_system.clone().map(|s| (s, None)),
            Screen::Games { system, folder } => App::list_game(library, system, folder, app.cursor)
                .and_then(|row| library.origin(system, row))
                .map(|(real, game)| {
                    let key = library.game_key(&real, game).unwrap_or_default();
                    let name = library.games(&real).get(game).map(|g| g.name.clone());
                    (real, Some((key, name.unwrap_or_default())))
                }),
            _ => None,
        };
        if focus.is_some() && focus != self.module_focus {
            if let Some((system, game)) = &focus {
                self.modules
                    .focus(system, game.as_ref().map(|(k, n)| (k.as_str(), n.as_str())));
            }
            self.module_focus = focus;
        }
        // An app has the screen (and may sound): the music waits.
        fe.hold_music(app_open);
        fe.poll_sounds();
        if library.poll() {
            self.recent_due = true;
            if let Some(name) = selected_system {
                if let Some(index) = app.rows(library).iter().position(|system| *system == name) {
                    app.cursor = index;
                }
            }
            self.dirty = true;
        }
        if !app.at_root() {
            self.returning = None;
        }
        if let Some(place) = self.returning.as_ref() {
            if let Some(game) = library.locate(place) {
                if let Some(row) = App::system_rows(library)
                    .iter()
                    .position(|r| *r == place.row)
                {
                    if self.open_row {
                        app.open_row(row, library);
                    } else {
                        app.return_to(row, game, library);
                    }
                }
                self.open_row = false;
                self.returning = None;
                self.dirty = true;
            }
        }
        // The switcher's games, once the records and the recent games are read.
        if let Some((reader, read)) = self.records.as_mut() {
            if read.is_none() {
                *read = reader.poll();
            }
            if let Some(found) = read.as_ref() {
                if let Some(games) = resume::switcher(library, found, self.switcher_count) {
                    app.switcher_left = games.first().cloned();
                    app.switcher = games;
                    app.cursor = 0;
                    self.records = None;
                    self.dirty = true;
                }
            }
        }
        if app.screen != Screen::Switcher {
            self.records = None;
        }
        // The Continue shelf, without opening the switcher (and the
        // Clássico's Continuar row, `want_recent`).
        if app.home.is_none() && !self.want_recent {
            self.home_records = None;
        } else if self.recent_due {
            let (reader, read) = self
                .home_records
                .get_or_insert_with(|| (Records::read(paths), None));
            if read.is_none() {
                *read = reader.poll();
            }
            if let Some(found) = read.as_ref() {
                if let Some(games) = resume::switcher(library, found, HOME_RECENT) {
                    if app.recent != games {
                        app.recent = games;
                        self.dirty = true;
                    }
                    self.recent_due = false;
                }
            }
        }
        // The resume at power on: its game, then the countdown.
        if app.screen != Screen::Resume {
            self.resuming = None;
        }
        if let Some((record, since)) = self.resuming.as_mut() {
            match since {
                None => match resume::boot(library, record) {
                    Some(Some(boot)) => {
                        app.boot = Some(boot);
                        *since = Some(Instant::now());
                        self.dirty = true;
                    }
                    Some(None) => {
                        app.go_root();
                        self.dirty = true;
                    }
                    None => {}
                },
                Some(at) => {
                    let progress = at.elapsed().as_secs_f32() / self.resume_wait.as_secs_f32();
                    if let Some(boot) = app.boot.as_mut() {
                        boot.progress = progress.min(1.);
                    }
                    self.dirty = true;
                    if progress >= 1. && self.deferred.is_none() {
                        if let Some(boot) = app.boot.take() {
                            let game = boot.game;
                            library.entry = resume::entry(library, &game);
                            self.deferred = Some(Outcome::Launch {
                                system: game.system,
                                game: game.game,
                            });
                        }
                    }
                }
            }
        }
        if let Screen::Details { system, game } = app.backdrop().0.clone() {
            library.ensure(&system);
            let games = library.games(&system);
            match (&self.details_rom, games.get(game)) {
                (Some(rom), Some(shown)) if shown.path != *rom => {
                    if let Some(index) = games.iter().position(|g| g.path == *rom) {
                        app.retarget_details(index, library);
                    }
                }
                (None, Some(shown)) => self.details_rom = Some(shown.path.clone()),
                _ => {}
            }
        } else {
            self.details_rom = None;
        }
        if let Some(key) = self.rescrape.as_mut().and_then(Rescrape::poll) {
            let system = self.rescrape.take().map(|r| r.system).unwrap_or_default();
            library.reload(&[system]);
            fe.forget_art(Forget::Rescraped);
            let shell = fe.shell();
            shell.banner = Some(shell.catalog.text(key));
            let severity = match key {
                "details.updated" => Severity::Info,
                _ => Severity::Error,
            };
            self.banner_timer.restart(severity, Instant::now());
            self.dirty = true;
        }
        if !matches!(app.screen, Screen::Achievements { .. }) {
            self.cheevos = None;
        }
        if let Some(sheet) = self.cheevos.as_mut().and_then(Lookup::poll) {
            app.sheet = sheet;
            self.dirty = true;
        }
        // The game menu offers achievements once settings know the account.
        if !settings.state.loading {
            app.cheevos =
                settings.state.value(Id::Cheevos) == "1" && !settings.state.cheevos.user.is_empty();
            app.mangohud = settings.state.mangohud_supported;
        }
        if self
            .npu
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            if let Some(Ok(systems)) = self.npu.take().map(std::thread::JoinHandle::join) {
                settings.state.npu_systems.clone_from(&systems);
                app.npu_systems = systems;
                self.dirty = true;
            }
        }
        if self
            .output_scale
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            if let Some(Ok(systems)) = self.output_scale.take().map(std::thread::JoinHandle::join) {
                library.output_half = systems.clone().unwrap_or_default();
                settings.state.output_scale.clone_from(&systems);
                app.output_scale = systems;
                self.dirty = true;
            }
        }
        if self
            .refresh
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            if let Some(Ok(rates)) = self.refresh.take().map(std::thread::JoinHandle::join) {
                settings.state.refresh.rates = rates;
                self.dirty = true;
            }
        }
        if app.refresh != settings.state.refresh.rates {
            app.refresh.clone_from(&settings.state.refresh.rates);
        }
        if let Some((system, game)) = app.scan.take() {
            if let Some(game) = library.progress_game(&system, game) {
                self.progress.start(Task::Scan, game);
            }
        }
        if let Some(done) = self.progress.poll() {
            if let Some(system) = done.reload {
                library.reload(&[system]);
                fe.forget_art(Forget::Shots);
            }
            if let Some(key) = done.notice {
                let severity = Severity::of(key);
                let shell = fe.shell();
                shell.banner = Some(shell.catalog.text(key));
                self.banner_timer.restart(severity, Instant::now());
            }
            if let (Some(entry), Some((system, game))) = (done.play, done.progress.game.clone()) {
                library.entry = Some(entry);
                self.deferred = Some(Outcome::Launch { system, game });
            }
            app.set_progress(done.progress, library);
            self.dirty = true;
        }
        app.rescraping = self.rescrape.is_some();
        app.can_rescrape = archr_scraper::available() && !settings.state.scrape.running;
        if let Some(banner) = library.banner.take() {
            let severity = Severity::of(banner.key);
            fe.sound(match severity {
                Severity::Error => Sound::Error,
                Severity::Info => Sound::Notice,
            });
            let shell = fe.shell();
            shell.banner = Some(banner.render(&shell.catalog));
            self.banner_timer.restart(severity, Instant::now());
            self.dirty = true;
        }
        let shell = fe.shell();
        if shell.banner.is_some() && self.banner_timer.expired(Instant::now()) {
            shell.banner = None;
            self.dirty = true;
        }
        if shell
            .dongle
            .as_ref()
            .is_some_and(|c| c.expired(Instant::now()))
        {
            shell.dongle = None;
            self.dirty = true;
        }
        if shell.usb_seq() != self.usb_seq {
            self.usb_seq = shell.usb_seq();
            settings.usb_changed();
        }
        // The game menu closed on another core: offer to take the save along.
        if !matches!(app.screen, Screen::QuickMenu { .. }) {
            if let Some((system, game, before)) = self.core_change.take() {
                let after = library.current_core(&system, game);
                let rom = library.games(&system).get(game).map(|g| g.path.clone());
                if let (Some(to), Some(rom)) = (after.filter(|a| *a != before), rom) {
                    self.converter.send(convert::Request::Plan {
                        system,
                        rom: Some(rom),
                        from: before,
                        to,
                    });
                }
            }
        }
        for request in settings.take_convert() {
            self.converter.send(request);
        }
        while let Some(event) = self.converter.poll() {
            match event {
                convert::Event::Offer(offer) => {
                    let offer = offer.map(|o| *o);
                    if settings.active {
                        settings.state.convert = offer;
                    } else {
                        app.convert = offer;
                    }
                }
                convert::Event::Done(report) => {
                    settings.state.converting = false;
                    let catalog = &shell.catalog;
                    let count =
                        |key, n: usize| catalog.plural(key, n as f64, &[("count", &n.to_string())]);
                    let mut text = count("convert.done", report.done);
                    if report.failed > 0 {
                        text = format!("{text}\n{}", count("convert.failed_some", report.failed));
                    }
                    let severity = if report.failed > 0 {
                        Severity::Error
                    } else {
                        Severity::Info
                    };
                    shell.banner = Some(text);
                    self.banner_timer.restart(severity, Instant::now());
                }
            }
            self.dirty = true;
        }
        for collection in app.wanted_collections() {
            library.ensure(collection);
        }
        if let Screen::Games { system, folder } = &app.screen {
            library.ensure(system);
            shell.loading = library.loading(system);
            app.cursor = app
                .cursor
                .min(App::list_len(library, system, folder).saturating_sub(1));
        } else {
            shell.loading = false;
        }
        Ok(())
    }

    /// The idle screen opens once due, while nothing must stay in view:
    /// Settings at work, a prompt, an app, a countdown, a scripted run.
    /// Returns the pictures it shows.
    pub fn idle_screen(&mut self, fe: &mut impl Frontend, scripted: bool) -> Vec<PathBuf> {
        let settings = &self.settings;
        self.idle_prefs = archr_ui::idle::Prefs::read(|id| settings.state.value(id));
        if let Some(after) = self.idle_after {
            self.idle_prefs.after = Some(after);
        }
        let idle_prefs = self.idle_prefs;
        let now = Instant::now();
        let unix_ms = unix_millis();
        let holding = fe.holding();
        let shell = fe.shell();
        let idle_allowed = shell.transition.is_none()
            && self.resuming.is_none()
            && !scripted
            && shell.app.is_none()
            && shell.lobby.is_none()
            && !self.moonlight.active
            && self.library.ready
            && !holding
            && !settings.mutations_pending()
            && !settings.state.updates.working()
            && !settings.state.capturing()
            && !settings.state.joypad_raw();
        if self.idle.timer.open(now, &idle_prefs, idle_allowed) {
            let level = settings.state.value(Id::Brightness).parse().unwrap_or(50);
            shell.idle = Some(self.idle.open(idle_prefs, level, now, unix_ms / 1000));
            if idle_prefs.last_game || idle_prefs.background == IdleBackground::Cover {
                self.idle_records = Some((Records::read(&self.paths), None));
            }
            self.dirty = true;
        }
        let mut idle_pictures: Vec<PathBuf> = Vec::new();
        if let Some(view) = shell.idle.as_mut() {
            self.dirty |= self.idle.poll(view, now, unix_ms / 1000);
            if let Some((reader, read)) = self.idle_records.as_mut() {
                if read.is_none() {
                    *read = reader.poll();
                }
                if let Some(found) = read.as_ref() {
                    if let Some(games) = resume::switcher(&mut self.library, found, 1) {
                        view.last = games.into_iter().next();
                        if view.prefs.background == IdleBackground::Cover {
                            view.picture = view.last.as_ref().and_then(|g| g.picture.clone());
                        }
                        self.idle_records = None;
                        self.dirty = true;
                    }
                }
            }
            let thumb = view.last.as_ref().and_then(|g| g.picture.as_ref());
            for path in view.picture.iter().chain(thumb) {
                if !idle_pictures.contains(path) {
                    idle_pictures.push(path.clone());
                }
            }
        }
        idle_pictures
    }

    /// The open app's screen: the pictures it shows (asked of its module
    /// when `pictures`, as host copies), and `screen.visible` once the
    /// window drawn rests. Returns the selected item's picture, the ones
    /// near it and the detail's, as copies.
    pub fn app_screen(
        &mut self,
        shell: &Shell,
        pictures: bool,
    ) -> (Option<PathBuf>, Vec<PathBuf>, Option<PathBuf>) {
        let (app_cover, app_near, app_shot) = if pictures {
            app_art(shell.app.as_ref())
        } else {
            (None, Vec::new(), None)
        };
        // Only what the screen shows now is copied, like the covers of a list.
        let wanted: Vec<PathBuf> = app_near.iter().chain(&app_shot).cloned().collect();
        match &shell.app {
            Some(session) if wanted != self.app_asked => {
                self.modules
                    .request(archr_ui::modules::Request::AppPictures {
                        module: session.module.clone(),
                        wanted: wanted.clone(),
                    });
                self.app_asked = wanted;
            }
            None if !self.app_asked.is_empty() || !self.app_copies.is_empty() => {
                self.app_asked.clear();
                self.app_copies.clear();
            }
            _ => {}
        }
        let visible = shell.app.as_ref().and_then(|s| {
            let (screen, from, to) = s.visible(self.app.app_nav.page)?;
            Some((s.module.clone(), screen, from, to))
        });
        if visible == self.visible_told {
            self.visible_since = None;
        } else if let Some((module, screen, from, to)) = visible.clone() {
            let since = *self.visible_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= VISIBLE {
                self.modules.request(archr_ui::modules::Request::AppEvent {
                    module,
                    name: "screen.visible",
                    data: serde_json::json!({"screen": screen, "from": from, "to": to}),
                });
                self.visible_told = visible;
                self.visible_since = None;
            }
        } else {
            self.visible_told = None;
        }
        let copy = |rel: &PathBuf| self.app_copies.get(rel).cloned();
        let app_cover = app_cover.as_ref().and_then(copy);
        let app_shot = app_shot.as_ref().and_then(copy);
        let app_near: Vec<PathBuf> = app_near.iter().filter_map(copy).collect();
        (app_cover, app_near, app_shot)
    }

    /// Continues `recent` where it was left (the switcher's and the
    /// resume's `Outcome::Continue`): the launch, now or once the pending
    /// writes are done.
    pub fn continue_recent(&mut self, recent: &archr_ui::resume::Recent) -> Option<Outcome> {
        self.library.entry = resume::entry(&self.library, recent);
        self.resuming = None;
        self.dirty = true;
        let requested = Outcome::Launch {
            system: recent.system.clone(),
            game: recent.game,
        };
        if self.library.pending_writes > 0
            || self.settings.mutations_pending()
            || self.moonlight.state.busy
        {
            self.deferred = Some(requested);
            None
        } else {
            self.deferred = None;
            Some(requested)
        }
    }

    /// The app pictures copied and asked for, for the black box.
    pub fn app_copies(&self) -> usize {
        self.app_copies.len()
    }
    pub fn app_asked(&self) -> usize {
        self.app_asked.len()
    }

    /// The moves a script may make now: nothing loads, writes or waits.
    pub fn script_ready(&self, shell: &Shell) -> bool {
        self.library.ready
            && !shell.loading
            && self.library.pending_writes == 0
            && !self.settings.busy()
            && (!self.moonlight.active
                || !self.moonlight.state.busy
                || self.moonlight.state.pin.is_some())
    }

    /// Where the user is, for the black box.
    pub fn place(&self, shell: &Shell) -> &'static str {
        if self.settings.active {
            "Settings"
        } else if shell.app.is_some() {
            "App"
        } else if shell.lobby.is_some() {
            "Netplay"
        } else if self.moonlight.active {
            "Moonlight"
        } else {
            self.app.screen.kind()
        }
    }

    /// The longest the loop may sleep for the host's own timers.
    pub fn wait_ms(&self, now: Instant) -> u32 {
        // The resume countdown moves its bar.
        let countdown = if self.resuming.is_some() {
            40
        } else {
            u32::MAX
        };
        // A visible window waiting to be told wakes the loop.
        let told = self.visible_since.map_or(u32::MAX, |at| {
            VISIBLE.saturating_sub(at.elapsed()).as_millis() as u32 + 1
        });
        // An open START menu looks for a pendrive plugged or pulled.
        let removables = if matches!(self.app.screen, Screen::StartHub { .. }) {
            self.next_removables
                .saturating_duration_since(now)
                .as_millis() as u32
                + 1
        } else {
            u32::MAX
        };
        countdown
            .min(told)
            .min(removables)
            .min(self.settings.wait_ms())
            .min(self.idle.wait_ms(now, unix_millis(), &self.idle_prefs))
    }

    /// After the pass's input: the controller tester's shortcuts, the idle
    /// screen and the adapter card take their presses. `pressed` is a fresh
    /// press of any control; `button` the launcher's, which they may take.
    pub fn after_input(
        &mut self,
        pressed: bool,
        button: &mut Option<Button>,
        fe: &mut impl Frontend,
    ) {
        let settings = &mut self.settings;
        // The controller tester takes every button: input_sense runs no
        // shortcut (volume, screenshot, report) while it is open.
        let tester = settings.active && settings.state.joypad_raw();
        if tester != self.hotkeys_paused {
            self.hotkeys_paused = tester;
            pause_hotkeys(&self.paths, tester);
        }
        // Any press ends the idle screen and does nothing else: the screen
        // under it is as it was.
        if pressed || button.is_some() {
            if self.idle.timer.press(Instant::now()) {
                *button = None;
                fe.clear_repeat();
                fe.shell().idle = None;
                self.idle_records = None;
                self.idle
                    .close(settings.state.value(Id::Brightness).parse().unwrap_or(50));
                self.dirty = true;
            }
        } else if fe.holding() {
            self.idle.timer.touch(Instant::now());
        }
        // The adapter card takes Y (its page) and B (close); any other press
        // closes it and still does its own work.
        let shell = fe.shell();
        if let Some(pressed) = button.filter(|_| shell.dongle.is_some()) {
            shell.dongle = None;
            self.dirty = true;
            match pressed {
                Button::Y => {
                    settings.open_usb();
                    *button = None;
                }
                Button::B => *button = None,
                _ => {}
            }
        }
    }

    /// A close asked for (`close_requested`) or under way: Settings and
    /// Moonlight close first, and no press counts meanwhile. Returns whether
    /// the loop may close now.
    pub fn closing(
        &mut self,
        close_requested: bool,
        button: &mut Option<Button>,
        fe: &mut impl Frontend,
    ) -> bool {
        self.closing |= close_requested;
        if self.closing {
            self.settings.close();
            self.moonlight.close();
        }
        let close =
            self.closing && !self.settings.mutations_pending() && !self.moonlight.state.busy;
        if self.closing {
            *button = None;
            fe.clear_repeat();
        }
        self.settings.track_hold(
            [Button::L, Button::R, Button::Left, Button::Right]
                .iter()
                .any(|b| fe.is_held(*b)),
        );
        close
    }

    /// A launcher button: whoever has the screen handles it (the lobby,
    /// Moonlight, Settings, an open app or the browsing screens), its sound
    /// plays, and what it asked for is done here or returned for the
    /// hand-off. `Some(Outcome::None)` is a press that was handled.
    pub fn press(
        &mut self,
        button: Button,
        fe: &mut impl Frontend,
    ) -> Result<Option<Outcome>, String> {
        let mut outcome = None;
        notice::dismiss(&mut fe.shell().banner);
        fe.snap_animations();
        fe.wake_sounds();
        let paths = &self.paths;
        let settings = &mut self.settings;
        let app = &mut self.app;
        let library = &mut self.library;
        let before = (app.screen.clone(), app.cursor);
        // A button before the list is back: the user goes their own way.
        self.returning = None;
        let mark = settings
            .active
            .then(|| audio::Mark::of(&settings.state, true));
        let shell = fe.shell();
        let overlay = shell.lobby.is_some() || self.moonlight.active || shell.app.is_some();
        let requested = if shell.lobby.is_some() {
            lobby_input(&mut shell.lobby, &mut self.rooms, button)
        } else if self.moonlight.active {
            self.moonlight.handle(button)
        } else if settings.active {
            settings.state.held = fe.repeats();
            settings.handle(button)
        } else if shell.app.is_some() {
            app_input(
                &mut shell.app,
                button,
                app.app_nav.page,
                &self.modules,
                settings,
            );
            Outcome::None
        } else {
            match app.handle(button, library) {
                // Ports-panfrost and Ports-libmali: asked instead of a
                // launch that fails on the driver set.
                Outcome::Launch { system, game } => match library.needs_driver(&system, game) {
                    Some(offer) => {
                        app.gpu_offer = Some(offer);
                        Outcome::None
                    }
                    // Ports-compat: told before a port opens slower.
                    None if library.compat_notice(&system, game) => {
                        app.compat_offer = Some((system, game));
                        Outcome::None
                    }
                    None => Outcome::Launch { system, game },
                },
                Outcome::LaunchCompat { system, game } => {
                    library.compat_seen(&system, game);
                    Outcome::Launch { system, game }
                }
                requested => requested,
            }
        };
        let cue = if overlay {
            audio::by_button(button)
        } else if let Some(before) = &mark {
            let after = audio::Mark::of(&settings.state, settings.active);
            audio::settings(button, before, &after)
        } else {
            audio::browse(
                (button, app.pages_sideways()),
                (&before.0, before.1),
                (&app.screen, app.cursor),
                &requested,
            )
        };
        if let Some(cue) = cue {
            fe.sound(cue);
        }
        // Leaving the switcher (a game was just closed) for the systems
        // screen comes back where that game was chosen, as the return
        // from a game does. The resume card shows at power on: skipping
        // it opens on the first system, as a power on does.
        if before.0 == Screen::Switcher && app.at_root() {
            self.returning = library.place().cloned();
        }
        let requested = if requested == Outcome::Settings {
            // The Games page opens on the system being browsed.
            let system = match &app.screen {
                Screen::Games { system, .. } => Some(system.clone()),
                Screen::Systems => app.rows(library).get(app.cursor).cloned(),
                _ => None,
            };
            if let Some(system) = system {
                settings.focus(&system);
            }
            settings.open();
            Outcome::None
        } else if requested == Outcome::Updates {
            settings.open_updates();
            Outcome::None
        } else if let Outcome::Open(page) = requested {
            settings.open_page(page)
        } else if requested == Outcome::IdlePreview {
            self.idle.timer.ask();
            Outcome::None
        } else if requested == Outcome::Moonlight {
            self.moonlight.open();
            Outcome::None
        } else {
            requested
        };
        // A launch from a save state: the entry rides with the launch.
        let requested = match requested {
            Outcome::PlayFrom {
                system,
                game,
                state,
            } => {
                // The worker backs up the cartridge save; the launch
                // follows its answer.
                let save = app.progress.saves.iter().find(|save| save.path == state);
                if let Some(game) = library.progress_game(&system, game) {
                    if let Some(entry) = save.and_then(|save| Entry::of(save, &game)) {
                        self.progress.start(Task::Play(entry), game);
                    }
                }
                Outcome::None
            }
            // The switcher and the resume start the game where it was left.
            Outcome::Continue {
                system,
                game,
                entry,
            } => {
                let recent = archr_ui::resume::Recent {
                    system: system.clone(),
                    game,
                    entry,
                    ..Default::default()
                };
                library.entry = resume::entry(library, &recent);
                self.resuming = None;
                Outcome::Launch { system, game }
            }
            Outcome::SkipResume => {
                resume::skip(paths);
                self.resuming = None;
                Outcome::None
            }
            requested => requested,
        };
        if let Outcome::SetCore { system, game, .. } = &requested {
            if self.core_change.is_none() {
                self.core_change = library
                    .current_core(system, *game)
                    .map(|pair| (system.clone(), *game, pair));
            }
        }
        let shell = fe.shell();
        let requested = match requested {
            Outcome::Convert(offer) => {
                self.converter.send(convert::Request::Run(offer));
                Outcome::None
            }
            // The first boot's question: the Clássico opens at once.
            Outcome::LauncherChoice(classic) => {
                match save_launcher_ui(paths, classic) {
                    Ok(()) if classic => self.closing = true,
                    Ok(()) => {}
                    Err(e) => log::warn!("Cannot save the launcher type: {e}"),
                }
                Outcome::None
            }
            Outcome::ReportsNotice(on) => {
                reports::answer(paths.clone(), on);
                Outcome::None
            }
            Outcome::SwitchGpu(driver) => {
                settings.switch_gpu(driver.key());
                Outcome::None
            }
            Outcome::AskRemove { system, game } => {
                app.removal = library.removal(&system, game);
                Outcome::None
            }
            Outcome::AskRestore { system, game } => {
                match library.restore_plan(&system, game) {
                    Some(plan) if !plan.is_empty() => app.restore = Some(plan),
                    plan => {
                        let name = plan.map(|p| p.name).unwrap_or_default();
                        let toast = Toast::new(
                            Kind::Info,
                            Category::Storage,
                            shell.catalog.text("toast.restore_none"),
                        )
                        .detail(
                            shell
                                .catalog
                                .format("toast.restore_none_detail", &[("name", &name)]),
                        );
                        shell.toasts.push(toast, Instant::now());
                    }
                }
                Outcome::None
            }
            Outcome::Restore(plan) => {
                let name = [("name", plan.name.as_str())];
                let toast = match library.restore(&plan) {
                    Ok(()) => Toast::new(
                        Kind::Done,
                        Category::Storage,
                        shell.catalog.format("toast.restored", &name),
                    ),
                    Err(key) => Toast::new(
                        Kind::Error,
                        Category::Errors,
                        shell.catalog.format("toast.restore_failed", &name),
                    )
                    .detail(shell.catalog.text(key)),
                };
                shell.toasts.push(toast, Instant::now());
                Outcome::None
            }
            Outcome::Remove(removal) => {
                let name = [("name", removal.name.as_str())];
                let toast = match library.remove(&removal) {
                    Ok(()) => Toast::new(
                        Kind::Done,
                        Category::Storage,
                        shell.catalog.format("toast.removed", &name),
                    ),
                    Err(key) => Toast::new(
                        Kind::Error,
                        Category::Errors,
                        shell.catalog.format("toast.remove_failed", &name),
                    )
                    .detail(shell.catalog.text(key)),
                };
                shell.toasts.push(toast, Instant::now());
                app.removed(library);
                self.recent_due = true;
                Outcome::None
            }
            requested => requested,
        };
        let requested = if requested == Outcome::OpenNetplay {
            shell.lobby = Some(Lobby::default());
            self.rooms.refresh();
            Outcome::None
        } else {
            requested
        };
        if matches!(requested, Outcome::ForgetRecent { .. }) {
            self.recent_due = true;
        }
        if let Outcome::Achievements { system, game } = &requested {
            self.cheevos = library
                .games(system)
                .get(*game)
                .map(|rom| Lookup::start(paths.clone(), system.clone(), rom.path.clone()));
            outcome = Some(Outcome::None);
        } else if let Outcome::Delete {
            system,
            game,
            paths,
        } = &requested
        {
            if let Some(game) = library.progress_game(system, *game) {
                self.progress.start(Task::Delete(paths.clone()), game);
            }
            outcome = Some(Outcome::None);
        } else if let Outcome::UseShot { system, game, path } = &requested {
            if let Some(game) = library.progress_game(system, *game) {
                self.progress.start(Task::UseShot(path.clone()), game);
            }
            outcome = Some(Outcome::None);
        } else if let Outcome::Rescrape { system, game } = &requested {
            if let Some(rom) = library
                .games(system)
                .get(*game)
                .filter(|_| self.rescrape.is_none())
            {
                self.rescrape = Some(Rescrape::start(
                    paths.clone(),
                    system.clone(),
                    rom.path.clone(),
                ));
                app.rescraping = true;
            }
            outcome = Some(Outcome::None);
        } else if let Outcome::Launcher(action) = &requested {
            use archr_ui::settings::launcher::Action;
            use settings::launcher as host;
            let note = match action {
                Action::Look => None,
                Action::Resync => {
                    library.resync();
                    self.resync_from = Some(library.overview_seq);
                    None
                }
                Action::Prune => {
                    let count = library.prune_missing();
                    Some(format!("launcher.pruned|count={count}"))
                }
                Action::ClearCovers => {
                    host::clear_covers(paths);
                    Some("launcher.covers_cleared".to_owned())
                }
                Action::ShowHidden => {
                    library.handle(Outcome::ShowSystems, &fe.controller_configuration())?;
                    app.follow_row(library);
                    Some("launcher.shown".to_owned())
                }
                Action::ClearRecent => {
                    library.clear_recent();
                    Some("launcher.recent_cleared".to_owned())
                }
                Action::Restore => {
                    library.restore_defaults();
                    app.shortcuts = library.shortcuts().clone();
                    app.follow_row(library);
                    settings.persist_look();
                    // Back to the full launcher at the next start (spec §6);
                    // the first boot's question stays answered.
                    forget_launcher_ui(paths);
                    settings
                        .state
                        .values
                        .insert(Id::LauncherUi, Id::LauncherUi.default_value().into());
                    Some("launcher.restored".to_owned())
                }
                // A clean exit: the session starts the launcher again.
                Action::Restart => {
                    self.closing = true;
                    None
                }
                // Launcher type (m09b): saved, then a clean exit; the
                // session opens the other one.
                Action::Switch(classic) => match save_launcher_ui(paths, *classic) {
                    Ok(()) => {
                        self.closing = true;
                        None
                    }
                    Err(e) => {
                        log::warn!("Cannot save the launcher type: {e}");
                        Some("settings.failed".to_owned())
                    }
                },
                Action::ReadLog => {
                    let mut lines = host::read_log(paths);
                    if lines.is_empty() {
                        lines.push(fe.shell().catalog.text("launcher.log_empty"));
                    }
                    settings.state.launcher_log(lines);
                    None
                }
            };
            if let Some(note) = note {
                let facts = host::facts(library, paths);
                settings.state.launcher_facts(facts);
                settings.state.note(note);
            }
            outcome = Some(Outcome::None);
        } else if let Outcome::Module(request) = &requested {
            match request {
                archr_ui::modules::Request::Open { module, page } => {
                    settings.open();
                    settings.state.open_module_page(module, *page);
                }
                archr_ui::modules::Request::Details(module) => {
                    settings.open();
                    settings.state.open_module_info(module);
                }
                archr_ui::modules::Request::OpenApp(module) => {
                    let found = app.modules.modules.iter().find(|m| m.id == *module);
                    if let Some(m) = found {
                        let name = m.app.as_ref().map_or(&m.name, |a| &a.name);
                        fe.shell().app = Some(Session::new(module, name, !m.pages.is_empty()));
                        self.modules.request(request.clone());
                    }
                }
                request => self.modules.request(request.clone()),
            }
            outcome = Some(Outcome::None);
        } else if requested == Outcome::ToggleWifi {
            let shell = fe.shell();
            if let Err(error) =
                wifi::toggle(paths, !shell.wifi_enabled(), shell.wifi_refresh_signal())
            {
                log::warn!("Cannot start Wi-Fi worker: {error}");
                shell.banner = Some(shell.catalog.text("error.operation"));
                self.banner_timer.restart(Severity::Error, Instant::now());
            }
            outcome = Some(Outcome::None);
        } else if requested == Outcome::ToggleBluetooth {
            settings.switch_bluetooth(!fe.shell().bluetooth_enabled());
            outcome = Some(Outcome::None);
        } else if let Outcome::Eject(drive) = &requested {
            // The START menu's Eject: the Storage page's own path, on its
            // worker; a toast tells the end (`told_ejected`).
            app.ejecting = Some(drive.mount.clone());
            settings.eject(drive.clone());
            outcome = Some(Outcome::None);
        } else {
            let terminal = is_terminal(&requested);
            if terminal
                && (library.pending_writes > 0
                    || settings.mutations_pending()
                    || self.moonlight.state.busy)
            {
                self.deferred = Some(requested);
            } else {
                if terminal {
                    self.deferred = None;
                }
                outcome = Some(requested);
            }
        }
        self.dirty = true;
        Ok(outcome)
    }

    /// With nothing pending, a deferred outcome is due now (unless a write
    /// failed); a press's own outcome goes first.
    pub fn settle(&mut self, close: bool, outcome: Option<Outcome>) -> Option<Outcome> {
        if !close
            && outcome.is_none()
            && self.library.pending_writes == 0
            && !self.settings.mutations_pending()
            && !self.moonlight.state.busy
        {
            return self.deferred.take().filter(|_| !self.library.write_failed);
        }
        outcome
    }

    /// Before the hand-off of `outcome` (or the close): an open app closes,
    /// modules hear which game takes the screen, and the place to come back
    /// to is kept. `terminal` when the launcher's screen ends here.
    pub fn before_handoff(
        &mut self,
        outcome: Option<&Outcome>,
        terminal: bool,
        shell: &mut Shell,
    ) -> HandOff {
        let banner = shell.banner.clone();
        let library = &mut self.library;
        // No module runs while a game has the screen.
        let game = match outcome {
            Some(Outcome::Launch { system, game }) => Some((system.clone(), *game)),
            Some(
                Outcome::ArcherPlayer
                | Outcome::SystemApp(_)
                | Outcome::Netplay(_)
                | Outcome::MoonlightStream(_),
            ) => Some((String::new(), 0)),
            _ => None,
        };
        // No preview outlives the launcher's screen, nor an app.
        if terminal {
            if let Some(session) = shell.app.take() {
                self.modules
                    .request(archr_ui::modules::Request::CloseApp(session.module));
            }
        }
        if let Some((system, index)) = &game {
            let key = library.game_key(system, *index).unwrap_or_default();
            let name = library.games(system).get(*index).map(|g| g.name.clone());
            let mut about = serde_json::json!({
                "system": system,
                "game_key": key,
                "name": name.unwrap_or_default(),
            });
            if let Some((emulator, core)) = library.current_core(system, *index) {
                let full = library.systems().iter().find(|s| s.name == *system);
                about["system_name"] = full.map(|s| s.fullname.clone()).into();
                about["emulator"] = emulator.into();
                about["core"] = core.into();
            }
            library.tune = self.modules.hand_off(about);
        }
        if let Some(Outcome::Launch { system, game }) = outcome {
            library.remember_place(self.app.place(library), (system, *game));
        }
        HandOff {
            banner,
            game: game.is_some(),
        }
    }

    /// Back from a hand-off that did not end the launcher (it failed, or
    /// it was a suspend).
    pub fn after_handoff(&mut self, handoff: HandOff, fe: &mut impl Frontend) {
        if handoff.game {
            self.modules.resume();
        }
        // Rows that came back (hidden systems) keep the cursor on its row.
        self.app.follow_row(&self.library);
        self.dirty = true;
        // Back from a failed hand-off (or a suspend): the output returns.
        fe.wake_sounds();
        if fe.shell().banner != handoff.banner {
            self.banner_timer.restart(Severity::Error, Instant::now());
            fe.sound(Sound::Error);
        }
    }
}

/// Saves which launcher the session opens (`launcher.ui`), and that the
/// first boot's question was answered.
pub fn save_launcher_ui(paths: &Paths, classic: bool) -> Result<(), String> {
    let value = if classic { "minimal" } else { "full" };
    SystemCfg::set_and_save(&paths.config, &paths.lock, Id::LauncherUi.key(), value)
        .map_err(|e| e.to_string())?;
    mark_launcher_chosen(paths);
    Ok(())
}

/// Restore the launcher's settings: `launcher.ui` goes, so the session
/// opens the full launcher at its next start.
pub fn forget_launcher_ui(paths: &Paths) {
    if let Err(e) = SystemCfg::remove_and_save(&paths.config, &paths.lock, Id::LauncherUi.key()) {
        log::warn!("Cannot drop the launcher type: {e}");
    }
}

/// The first boot's question (m21) was answered: it is not asked again.
pub fn mark_launcher_chosen(paths: &Paths) {
    let marker = paths.store.join(LAUNCHER_CHOSEN);
    if let Err(e) = std::fs::write(&marker, b"") {
        log::warn!("{}: {e}", marker.display());
    }
}

/// Left by the session while no launcher was ever chosen: ask (m21).
pub const ASK: &str = "/run/archr-launcher/ask-launcher";

/// Marker of the first boot's question, in the launcher's store folder.
pub const LAUNCHER_CHOSEN: &str = "launcher-ui.chosen";

/// What the session left when the other launcher failed 3 times in a row
/// and it opened this one instead: `full` or `minimal`, the one that failed.
pub const FALLBACK: &str = "/run/archr-launcher/fallback";

/// The launcher that failed and made the session open this one, once
/// (the note goes as it is read).
pub fn take_fallback(paths: &Paths) -> Option<bool> {
    let path = paths.at(FALLBACK);
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    Some(text.trim() == "minimal")
}

/// Outcomes that end this launcher session or hand the screen to another program.
pub fn is_terminal(outcome: &Outcome) -> bool {
    matches!(
        outcome,
        Outcome::Launch { .. }
            | Outcome::Netplay(_)
            | Outcome::ArcherPlayer
            | Outcome::SystemApp(_)
            | Outcome::MoonlightStream(_)
            | Outcome::Action(_)
    )
}

/// The programs a power request runs: the system's, or a test's.
pub struct PowerEnv {
    pub systemctl: std::ffi::OsString,
    /// The shell functions that read `system.suspendmode`.
    pub functions: std::ffi::OsString,
    /// What a suspend runs when no mode is set (the screen and LED only).
    pub fake_suspend: std::ffi::OsString,
}
impl PowerEnv {
    pub fn system(paths: &Paths) -> Self {
        Self {
            systemctl: paths.at("/usr/bin/systemctl").into_os_string(),
            functions: paths.at("/etc/profile.d/001-functions").into_os_string(),
            fake_suspend: paths.at("/usr/bin/archr-fake-suspend").into_os_string(),
        }
    }
}

/// The durable part of a terminal transition, after its notice is shown:
/// Store flushed, then the hand-off published (a game, a tool) or the power
/// request run. `None` is a window close (Store flush only). Ok(true) ends
/// the launcher; Ok(false) keeps it (a suspend). Blocking work happens only
/// here.
pub fn hand_off(
    library: &mut Library,
    outcome: Option<Outcome>,
    controllers: &str,
    power: &PowerEnv,
) -> Result<bool, String> {
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };
    match outcome {
        Some(Outcome::Action(action)) => library.finish().and_then(|()| {
            let systemctl = power.systemctl.clone();
            let (program, argument) = match action {
                SessionAction::Suspend => {
                    let functions = power.functions.clone();
                    let mode = Command::new("/usr/bin/bash")
                        .args([
                            "-c",
                            ". \"$1\"; get_setting system.suspendmode",
                            "archr-suspend",
                        ])
                        .arg(functions)
                        .output()
                        .map_err(|e| e.to_string())?;
                    if !mode.status.success() {
                        return Err(format!("get_setting: {}", mode.status));
                    }
                    if matches!(
                        String::from_utf8_lossy(&mode.stdout).trim_end_matches('\n'),
                        "" | "off"
                    ) {
                        let fake_suspend = power.fake_suspend.clone();
                        (fake_suspend, "power")
                    } else {
                        (systemctl, "suspend")
                    }
                }
                SessionAction::Shutdown => (systemctl, "poweroff"),
                SessionAction::Reboot => (systemctl, "reboot"),
            };
            let mut command = Command::new(program);
            command.arg(argument);
            if action == SessionAction::Suspend {
                let mut child = command
                    .process_group(0)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| e.to_string())?;
                // Reap without blocking the UI, even while fake-suspend sleeps.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                Ok(false)
            } else {
                let status = command.status().map_err(|e| e.to_string())?;
                if status.success() {
                    Ok(false)
                } else {
                    Err(format!("systemctl {argument}: {status}"))
                }
            }
        }),
        Some(outcome) => library.handle(outcome, controllers),
        None => library.finish().map(|()| true),
    }
}

/// The notice a failed hand-off leaves: its own words when it has them
/// (an `error.` key, or a system app's missing start script, which an
/// update brings), else the generic one.
pub fn failure_text(error: &str, catalog: &I18n) -> String {
    let missing = error == modules::system_app::MISSING;
    catalog.text(if error.starts_with("error.") || missing {
        error
    } else {
        "error.operation"
    })
}

/// The notice over the screen while `outcome` hands it off.
pub fn message(outcome: Option<&Outcome>, data: &dyn DataSource, catalog: &I18n) -> Option<String> {
    Some(match outcome {
        None => catalog.text("notice.closing"),
        Some(Outcome::ArcherPlayer) => {
            catalog.format("notice.opening", &[("game", "Archer Player")])
        }
        Some(Outcome::SystemApp(start)) => {
            let id = archr_ui::apps::system_app_of(start).unwrap_or_default();
            let key = archr_ui::apps::row(id);
            let name = data
                .apps()
                .iter()
                .find(|row| row.key == key)
                .map_or(id, |row| row.name.as_str());
            catalog.format("notice.opening", &[("game", name)])
        }
        Some(Outcome::MoonlightStream(stream)) => {
            catalog.format("notice.opening", &[("game", &stream.app)])
        }
        Some(Outcome::Launch { system, game }) => catalog.format(
            "notice.opening",
            &[(
                "game",
                &data
                    .games(system)
                    .get(*game)
                    .map(|game| game.name.clone())
                    .unwrap_or_else(|| catalog.text("notice.game")),
            )],
        ),
        Some(Outcome::Netplay(join)) => catalog.format("notice.opening", &[("game", &join.game)]),
        Some(Outcome::Action(action)) => catalog.text(match action {
            SessionAction::Shutdown => "notice.shutdown",
            SessionAction::Reboot => "notice.reboot",
            SessionAction::Suspend => "notice.suspend",
        }),
        _ => return None,
    })
}

/// Lobby input: closing and refreshing are local; a chosen room becomes a terminal outcome.
pub fn lobby_input(
    lobby: &mut Option<Lobby>,
    rooms: &mut netplay::Runtime,
    button: Button,
) -> Outcome {
    match lobby.as_mut().map(|lobby| lobby.handle(button)) {
        Some(Effect::Close) => *lobby = None,
        Some(Effect::Refresh) => rooms.refresh(),
        Some(Effect::Join(join)) => return Outcome::Netplay(join),
        _ => {}
    }
    Outcome::None
}
/// A button on the open app: what its module hears, START's pages, or B
/// leaving it.
pub fn app_input(
    open: &mut Option<Session>,
    button: Button,
    page: usize,
    modules: &Modules,
    settings: &mut settings::Runtime,
) {
    let Some(session) = open.as_mut() else { return };
    let module = session.module.clone();
    use archr_ui::modules::Request;
    match session.handle(button, page) {
        Some(AppEffect::Event(name, data)) => {
            modules.request(Request::AppEvent { module, name, data })
        }
        Some(AppEffect::Invoke(action, call)) => modules.request(Request::Invoke {
            module,
            action,
            call: Some(call),
        }),
        Some(AppEffect::Settings) => {
            settings.open();
            settings.state.open_module_page(&module, 0);
        }
        Some(AppEffect::Close) => {
            *open = None;
            modules.request(Request::CloseApp(module));
        }
        None => {}
    }
}
/// The open app's pictures: the selected item's, the ones near it, and the
/// detail's.
pub fn app_art(open: Option<&Session>) -> (Option<PathBuf>, Vec<PathBuf>, Option<PathBuf>) {
    let Some(screen) = open.and_then(Session::top) else {
        return (None, Vec::new(), None);
    };
    let image = |n: usize| screen.items.get(n).and_then(|i| i.image.clone());
    let selected = image(screen.cursor);
    let mut near: Vec<PathBuf> = selected.iter().cloned().collect();
    for n in screen.cursor.saturating_sub(2)..=screen.cursor + 2 {
        if let Some(path) = image(n).filter(|p| !near.contains(p)) {
            near.push(path);
        }
    }
    (selected, near, screen.shown().cloned())
}
/// Screen shot and logo of the game on the details screen, if any.
pub fn details_art(app: &App, data: &dyn DataSource) -> (Option<PathBuf>, Option<PathBuf>) {
    let Screen::Details { system, game } = app.backdrop().0 else {
        return (None, None);
    };
    // A free details screen loads the pictures it shows itself.
    if app.details_free() {
        return (None, None);
    }
    data.games(system).get(*game).map_or((None, None), |game| {
        (game.details.screenshot.clone(), game.details.logo.clone())
    })
}

/// Badges of the achievements on the page the list shows.
pub fn badge_paths(app: &App) -> Vec<PathBuf> {
    if !matches!(app.screen, Screen::Achievements { .. }) {
        return Vec::new();
    }
    let page = app.sheet_page.max(1);
    let first = app.cursor / page * page;
    app.sheet
        .items
        .iter()
        .skip(first)
        .take(page)
        .filter_map(|item| item.badge.clone())
        .collect()
}

/// Pixel sizes of the games screen's cover and of an app's picture (its
/// `[app]` art) in the active view: each is made at the size drawn.
pub fn cover_size(theme: &Theme, (width, height): (u32, u32)) -> [(u32, u32); 2] {
    let view = theme.view(&theme.active_view);
    [&view.games, &view.app].map(|layout| {
        let rect = layout.art.map_or(theme.cover, |art| art.rect);
        (
            (rect.w * width as f32).round().max(1.) as u32,
            (rect.h * height as f32).round().max(1.) as u32,
        )
    })
}

/// The cover the games screen selects and the ones it shows near it.
pub fn cover_paths(app: &App, data: &dyn DataSource) -> (Option<PathBuf>, Vec<PathBuf>) {
    let (screen, cursor) = app.backdrop();
    if let Screen::Details { system, game } = screen {
        if app.details_free() {
            return (None, Vec::new());
        }
        let image = data.games(system).get(*game).and_then(|g| g.image.clone());
        return (image.clone(), image.into_iter().collect());
    }
    let Screen::Games { system, folder } = screen else {
        return (None, Vec::new());
    };
    // A free screen loads the pictures it shows itself; only a grid of
    // covers in it takes them from here.
    if app.games_free() && app.games_grid().is_none() {
        return (None, Vec::new());
    }
    let games = data.games(system);
    let game = |row: usize| {
        let game = App::list_game(data, system, folder, row)?;
        games.get(game)?.image.clone()
    };
    let selected = game(cursor);
    let mut paths = Vec::new();
    if let Some(path) = &selected {
        paths.push(path.clone());
    }
    // A folder shows the covers of its first games.
    if let Some(name) =
        App::level(data, system, folder).and_then(|l| l.folder(cursor).map(str::to_owned))
    {
        paths.extend(App::folder_covers(
            data,
            system,
            &archr_ui::folders::join(folder, &name),
        ));
    }
    // A grid shows rows of covers around the cursor.
    let reach = if app.games_grid().is_some() { 12 } else { 2 };
    for index in cursor.saturating_sub(reach)..=cursor.saturating_add(reach) {
        if let Some(path) = game(index) {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    (selected, paths)
}

/// Warnings and errors to stderr, as "`name`: …".
pub fn init_logging(name: &'static str) {
    struct Stderr(&'static str);
    impl log::Log for Stderr {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() <= log::Level::Warn
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                eprintln!("{}: {}", self.0, record.args());
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: std::sync::OnceLock<Stderr> = std::sync::OnceLock::new();
    if log::set_logger(LOGGER.get_or_init(|| Stderr(name))).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

/// The wall clock in milliseconds, for the idle screen's minutes.
pub fn unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// input_sense skips the controller's shortcuts while this flag holds the
/// PID of a live launcher; power and volume keys stay theirs.
pub fn pause_hotkeys(paths: &Paths, on: bool) {
    let flag = paths.at("/run/archr/hotkeys-paused");
    let result = if on {
        flag.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&flag, format!("{}\n", std::process::id())))
    } else {
        match std::fs::remove_file(&flag) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    };
    if let Err(error) = result {
        log::warn!("{}: {error}", flag.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Parsed, String> {
        parse_args(args.iter().map(|a| (*a).to_owned()), "archr-launcher")
    }

    #[test]
    fn parse_args_reads_the_options_and_their_errors() {
        assert_eq!(
            parse(&[]),
            Ok(Parsed::Run(Options {
                windowed: false,
                window_size: (640, 480),
                roms_screen: false,
                script: None,
            }))
        );
        let Ok(Parsed::Run(options)) = parse(&["--window-size", "720x720", "--script", "A"]) else {
            panic!("a window and a script run");
        };
        assert!(options.windowed);
        assert_eq!(options.window_size, (720, 720));
        assert_eq!(options.script.as_deref(), Some("A"));
        assert_eq!(
            parse(&["--window-size", "100x100"]),
            Err("--window-size 100x100: expected e.g. 1280x720".to_owned())
        );
        assert_eq!(
            parse(&["--window-size"]),
            Err("--window-size requires WIDTHxHEIGHT".to_owned())
        );
        assert_eq!(
            parse(&["--script", "A"]),
            Err("--script requires --windowed".to_owned())
        );
        assert_eq!(
            parse(&["--bogus"]),
            Err("Unknown argument: --bogus".to_owned())
        );
        assert!(matches!(
            parse(&["--roms-migrate-screen"]),
            Ok(Parsed::Run(Options {
                roms_screen: true,
                ..
            }))
        ));
    }

    #[test]
    fn lobby_input_closes_and_keeps_the_room_list() {
        let root = tempfile::tempdir().unwrap();
        let mut rooms = netplay::Runtime::new(Paths::new(Some(root.path().to_owned())));
        let mut lobby = Some(Lobby::default());
        assert_eq!(
            lobby_input(&mut lobby, &mut rooms, Button::B),
            Outcome::None
        );
        assert!(lobby.is_none(), "B closes the lobby");
        assert_eq!(
            lobby_input(&mut lobby, &mut rooms, Button::A),
            Outcome::None
        );
    }

    /// A library whose first scan is done, in an empty root.
    fn ready_library(root: &Path) -> Library {
        let mut library = Library::initial(Paths::new(Some(root.to_owned())));
        library.start();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !library.ready {
            library.poll();
            assert!(Instant::now() < deadline, "the library scans");
            std::thread::sleep(Duration::from_millis(5));
        }
        library
    }

    #[test]
    fn power_requests_run_the_given_programs_only() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let log = root.path().join("commands");
        let script = |name: &str, body: &str| {
            let path = root.path().join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path.into_os_string()
        };
        let power = PowerEnv {
            systemctl: script("systemctl", &format!("echo \"$1\" >> '{}'", log.display())),
            functions: script("functions", "get_setting() { echo mem; }"),
            fake_suspend: script("fake", "exit 0"),
        };
        let mut library = ready_library(root.path());
        let shutdown = Some(Outcome::Action(SessionAction::Shutdown));
        assert_eq!(hand_off(&mut library, shutdown, "", &power), Ok(false));
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "poweroff\n");
        // A refusing power manager is an error, never an exit.
        let refusing = PowerEnv {
            systemctl: script("refuse", "exit 1"),
            ..power
        };
        let reboot = Some(Outcome::Action(SessionAction::Reboot));
        assert!(hand_off(&mut library, reboot, "", &refusing).is_err());
        // A window close only flushes, and ends the launcher.
        assert_eq!(hand_off(&mut library, None, "", &refusing), Ok(true));
    }

    #[test]
    fn a_failed_hand_off_says_why_in_words_the_user_can_act_on() {
        let catalog = I18n::default();
        assert_eq!(
            failure_text("error.core_save", &catalog),
            catalog.text("error.core_save")
        );
        assert_eq!(
            failure_text("No such file", &catalog),
            catalog.text("error.operation")
        );
    }

    #[test]
    fn the_launcher_type_and_the_fallback_note() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(root.path().to_owned()));
        std::fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&paths.store).unwrap();
        std::fs::create_dir_all(paths.lock.parent().unwrap()).unwrap();
        std::fs::write(&paths.config, "").unwrap();
        save_launcher_ui(&paths, true).unwrap();
        let cfg = SystemCfg::load(&paths.config).unwrap();
        assert_eq!(
            cfg.get_setting("launcher.ui", None, None).as_deref(),
            Some("minimal")
        );
        assert!(paths.store.join(LAUNCHER_CHOSEN).exists());
        forget_launcher_ui(&paths);
        let cfg = SystemCfg::load(&paths.config).unwrap();
        assert_eq!(cfg.get_setting("launcher.ui", None, None), None, "restored");
        assert!(paths.store.join(LAUNCHER_CHOSEN).exists(), "still chosen");
        let note = paths.at(FALLBACK);
        std::fs::create_dir_all(note.parent().unwrap()).unwrap();
        std::fs::write(&note, "full\n").unwrap();
        assert_eq!(take_fallback(&paths), Some(false));
        assert_eq!(take_fallback(&paths), None, "said once");
    }

    #[test]
    fn terminal_outcomes_end_the_screen() {
        assert!(is_terminal(&Outcome::ArcherPlayer));
        assert!(is_terminal(&Outcome::Action(SessionAction::Suspend)));
        assert!(!is_terminal(&Outcome::None));
        assert!(!is_terminal(&Outcome::Settings));
    }
}
