//! Declarative settings pages and pure navigation. Effects belong to the host.
use crate::{
    appearance, appearance::Appearance, glyph::Glyph, keyboard::Keyboard, state::Button,
    HintButton, Theme,
};
use std::collections::BTreeMap;
use std::time::Instant;
pub mod battery;
pub mod bios;
pub mod bluetooth;
pub mod cheevos;
pub mod compat;
mod controls;
pub mod datetime;
pub use controls::Capture;
mod custom;
pub mod diag;
pub mod dialog;
pub(crate) mod games;
pub(crate) mod information;
pub mod launcher;
pub use custom::Custom;
pub mod hardware;
pub mod hotkeys;
pub mod idlescreen;
pub mod joypad;
pub mod mangohud;
pub mod picture;
pub use games::{GameCore, GameSystem, Games};
pub mod network;
pub(crate) mod pages;
pub mod picker;
use bluetooth::{Action, Device};
pub use pages::MEDIA;
pub(crate) mod ingame;
pub mod modules;
pub mod raimport;
pub mod refresh;
pub mod remote;
pub mod reports;
pub(crate) mod resume;
pub mod roms;
pub mod savesync;
pub mod shortcuts;
pub mod storage;
pub mod store;
#[cfg(test)]
mod tree;
pub mod updates;
mod usb;
pub use information::{
    item_key as information_item, value as information_value, InfoCard, InfoDetail, InfoMeter,
    Information,
};
use network::Network;
pub use resume::LedCaps;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Root,
    Sound,
    System,
    Region,
    Info,
    InfoDetail(usize),
    /// Network: the hub (Wi-Fi, Bluetooth, adapters, access from the
    /// computer and the USB cable).
    Network,
    /// Network › Wi-Fi: the switch and the networks.
    Wifi,
    Bluetooth,
    Games,
    Netplay,
    Scraper,
    ScraperMedia,
    Appearance,
    AccentColor,
    Keyboard,
    Storage,
    Mangohud,
    MangohudItems,
    Achievements,
    Controls,
    LauncherControls,
    Hotkeys,
    Store,
    StoreTheme,
    /// Boot screens: the list (Loja-telas) and one of them.
    Screens,
    Screen,
    Updates,
    UpdatePackages,
    /// System › Modules (Modulos).
    Modules,
    /// The open module's details and permissions.
    ModuleInfo,
    /// A module's own page: module and page index.
    Module(u8, u8),
    ModuleStore,
    ModuleOffer,
    /// System › Import from RetroArch, and its list of what applies.
    RaImport,
    RaImportList,
    /// Storage › ROMs on the PC, and its list of names.
    Roms,
    RomsList,
    /// Network › USB adapters.
    UsbAdapters,
    /// System › Diagnostics: debug mode, crashes kept and the report.
    Diagnostics,
    /// Games › BIOS: the check per system and the free BIOS.
    Bios,
    /// Games › Resume and switch (Config-retomar).
    Resume,
    /// System › Power (Config-energia).
    Power,
    /// Power › Idle screen (Config-inatividade).
    IdleScreen,
    /// System › During a game (Config-durante-jogo).
    InGame,
    /// System › Performance (Config-desempenho): the CPU and the memory.
    Performance,
    /// Sound and display › Picture (Tela-imagem): gamma and colour
    /// temperature, held by archr-gamma.
    Image,
    /// Controls › Vibration and Stick LEDs, where the console has them.
    Rumble,
    StickLeds,
    /// System › Save sync (Saves-sync), its destination (Saves-destino)
    /// and a conflict (Saves-conflito).
    SaveSync,
    SaveSyncTarget,
    SaveSyncConflict,
    /// Appearance › Start shortcuts (Hub-atalhos-editar).
    Shortcuts,
    /// Appearance › Notifications (Avisos): the toasts.
    Toasts,
    /// Appearance › Theme options, when the theme has more than fit there.
    ThemeOptions,
    /// System › Error reports (Relatorios-ajustes), and the last report's
    /// text (Relatorios-ver).
    ErrorReports,
    ReportText,
    /// System › Test the controller (Sistema-testar-controle), and the
    /// stick calibration's steps over it (Calibrar-*).
    PadTest,
    PadCalibrate,
    /// Region › Date and time: the clock, one field per row.
    DateTime,
    /// Settings › Library (the launcher's lists), and the log viewer
    /// (System › Maintenance).
    Launcher,
    LauncherLog,
    /// System › Port compatibility (Compat-ports).
    Compat,
    /// System › Remote support (Suporte-*).
    RemoteSupport,
    /// System › Clássico: the Clássico's own choices (only there).
    Classic,
    Soon(&'static str),
}
impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Self::Root => "settings.title",
            Self::Classic => "mini.classic",
            Self::Sound => "settings.sound",
            Self::System => "settings.system",
            Self::Region => "settings.region",
            Self::DateTime => "settings.datetime",
            Self::Info | Self::InfoDetail(_) => "settings.info",
            Self::Wifi => "settings.wifi",
            Self::Bluetooth => "settings.bluetooth",
            Self::Network => "settings.network",
            Self::Games => "settings.games",
            Self::Netplay => "settings.netplay_title",
            Self::Scraper => "settings.scraper",
            Self::ScraperMedia => "settings.media",
            Self::Appearance => "settings.appearance",
            Self::AccentColor => "appearance.custom",
            Self::Keyboard => "settings.keyboard",
            Self::Storage => "settings.storage",
            Self::Mangohud => "settings.mangohud_page",
            Self::MangohudItems => "settings.mangohud_items",
            Self::Achievements => "settings.achievements",
            Self::Controls => "settings.controls",
            Self::LauncherControls => "controls.launcher",
            Self::Hotkeys => "controls.hotkeys",
            Self::Store | Self::StoreTheme => "settings.theme_store",
            Self::Screens | Self::Screen => "settings.boot_screen",
            Self::Updates => "updates.title",
            Self::UpdatePackages => "updates.packages",
            Self::Modules | Self::ModuleInfo | Self::Module(..) => "settings.modules",
            Self::ModuleStore | Self::ModuleOffer => "modules.store",
            Self::RaImport => "raimport.title",
            Self::RaImportList => "raimport.list_title",
            Self::Roms => "roms.title",
            Self::RomsList => "roms.list_title",
            Self::UsbAdapters => "usb.title",
            Self::Diagnostics => "diag.title",
            Self::Bios => "bios.title",
            Self::Resume => "settings.resume",
            Self::Power => "settings.battery_power",
            Self::IdleScreen => "idle.title",
            Self::InGame => "settings.in_game",
            Self::Performance => "settings.performance",
            Self::Image => "settings.image",
            Self::Rumble => "rumble.title",
            Self::StickLeds => "leds.title",
            Self::SaveSync => "savesync.title",
            Self::SaveSyncTarget => "savesync.target",
            Self::SaveSyncConflict => "savesync.conflict",
            Self::Shortcuts => "shortcuts.title",
            Self::Toasts => "settings.toasts",
            Self::ThemeOptions => "settings.theme_options",
            Self::ErrorReports => "reports.title",
            Self::ReportText => "reports.view_title",
            Self::PadTest => "pad.title",
            Self::PadCalibrate => "pad.calibrate",
            Self::Launcher => "settings.library",
            Self::LauncherLog => "launcher.log_title",
            Self::Compat => "compat.title",
            Self::RemoteSupport => "remote.title",
            Self::Soon(key) => key,
        }
    }
    /// Breadcrumb parents between "Settings" and the page itself.
    pub fn parent(self) -> &'static [&'static str] {
        match self {
            Self::Wifi | Self::Bluetooth | Self::UsbAdapters => &["settings.network"],
            Self::Netplay | Self::Resume | Self::Bios | Self::Compat | Self::RaImport => {
                &["settings.games"]
            }
            Self::RaImportList => &["settings.games", "raimport.title"],
            Self::Scraper => &["settings.library"],
            Self::ScraperMedia => &["settings.library", "settings.scraper_short"],
            Self::Mangohud | Self::InGame => &["settings.performance"],
            Self::MangohudItems => &["settings.performance", "settings.mangohud_page"],
            Self::AccentColor
            | Self::Store
            | Self::Screens
            | Self::Shortcuts
            | Self::Toasts
            | Self::ThemeOptions => &["settings.appearance"],
            Self::StoreTheme => &["settings.appearance", "settings.theme_store"],
            Self::Screen => &["settings.appearance", "settings.boot_screen"],
            Self::Modules
            | Self::ModuleStore
            | Self::Diagnostics
            | Self::RemoteSupport
            | Self::ErrorReports
            | Self::Updates
            | Self::LauncherLog
            | Self::Info
            | Self::InfoDetail(_) => &["settings.system"],
            Self::PadTest | Self::Rumble | Self::StickLeds => &["settings.controls"],
            Self::ReportText => &["settings.system", "reports.title"],
            Self::Roms | Self::SaveSync => &["settings.storage"],
            Self::RomsList => &["settings.storage", "roms.title"],
            Self::SaveSyncTarget | Self::SaveSyncConflict => {
                &["settings.storage", "savesync.title"]
            }
            Self::ModuleInfo | Self::Module(..) => &["settings.system", "settings.modules"],
            Self::ModuleOffer => &["settings.system", "modules.store"],
            Self::LauncherControls | Self::Hotkeys => &["settings.controls"],
            Self::DateTime => &["settings.region"],
            Self::IdleScreen => &["settings.battery_power"],
            Self::Image => &["settings.sound"],
            Self::UpdatePackages => &["settings.system", "updates.title"],
            _ => &[],
        }
    }
    pub fn rows(self) -> &'static [Row] {
        match self {
            Self::Sound => SOUND,
            Self::System => SYSTEM,
            Self::Region => REGION,
            Self::DateTime => datetime::ROWS,
            Self::Wifi => pages::WIFI,
            Self::Bluetooth => pages::BLUETOOTH,
            Self::Network => pages::NETWORK,
            Self::Games => pages::GAMES,
            Self::Netplay => pages::NETPLAY,
            Self::Scraper => pages::SCRAPER,
            Self::ScraperMedia => pages::SCRAPER_MEDIA,
            Self::Appearance => pages::APPEARANCE,
            Self::Toasts => pages::TOASTS,
            Self::ThemeOptions => pages::THEME_OPTIONS,
            Self::Storage => storage::STORAGE,
            Self::Mangohud => mangohud::MANGOHUD,
            Self::Achievements => cheevos::CHEEVOS,
            Self::Controls => controls::CONTROLS,
            Self::LauncherControls => controls::LAUNCHER,
            Self::Hotkeys => hotkeys::HOTKEYS_PAGE,
            Self::Updates => updates::UPDATES,
            Self::RaImport => raimport::ROWS,
            Self::Roms => roms::ROWS,
            Self::Diagnostics => diag::ROWS,
            Self::Launcher => launcher::ROWS,
            Self::ErrorReports => reports::ROWS,
            Self::Resume => resume::RESUME,
            Self::Power => resume::POWER,
            Self::IdleScreen => idlescreen::ROWS,
            Self::InGame => ingame::IN_GAME,
            Self::Performance => ingame::PERFORMANCE,
            Self::Image => picture::IMAGE,
            Self::Rumble => hardware::RUMBLE,
            Self::StickLeds => hardware::LEDS,
            Self::SaveSync => savesync::SAVESYNC,
            Self::SaveSyncTarget => savesync::TARGET,
            Self::SaveSyncConflict => &[],
            Self::Compat => compat::ROWS,
            Self::Classic => CLASSIC,
            _ => &[],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Id {
    Volume,
    Brightness,
    Audio,
    Sounds,
    SoundsVolume,
    /// The theme's background music (Appearance).
    ThemeMusic,
    Idle,
    IdleGame,
    Gpu,
    Suspend,
    /// The kernel's own sleep, experimental (`system.suspend.experimental`):
    /// the platform quirk stops forcing the alternative sleep.
    SuspendKernel,
    Governor,
    Turbo,
    Update,
    Language,
    Timezone,
    /// The clock set by hand (`archr-config time`); never stored.
    DateTime,
    /// The speaker's mute (audio.mute), owned by archr-levels.
    Mute,
    /// Date and time page: its fields and Apply (never stored).
    DateDay,
    DateMonth,
    DateYear,
    DateHour,
    DateMinute,
    DateApply,
    ClockFormat,
    KeyboardLayout,
    KeyboardVariant,
    WifiSwitch,
    InternalWifi,
    BtSwitch,
    Hidden,
    Ssh,
    Samba,
    Http,
    Adhoc,
    Player,
    Channel,
    UsbMode,
    /// RNDIS instead of NCM for Windows 10 (`usbgadget compat`).
    UsbCompat,
    /// The address on the USB cable, shown, not edited.
    UsbAddress,
    /// Cable, lease and Wi-Fi hold, shown, not edited.
    UsbState,
    Emulator,
    Core,
    Ratio,
    Filter,
    Autosave,
    StateSlot,
    /// Starts the game through the console's own BIOS.
    StartBios,
    GameSystem,
    NetplayLink,
    NetplayEnabled,
    Nickname,
    NetplayHost,
    NetplayPort,
    Relay,
    CustomServer,
    OnlyRelay,
    MissingGames,
    /// Settings › Launcher's rows.
    Resync,
    PruneMissing,
    ShowEmpty,
    ClearCovers,
    OpenAt,
    HiddenSystems,
    ClearRecent,
    RestartLauncher,
    RestoreLauncher,
    LauncherLog,
    LauncherVersion,
    ScraperLink,
    ScraperSource,
    ScraperAccount,
    ScraperPassword,
    ScraperSystems,
    ScraperMedia,
    /// One check box of the Media page: an index into `MEDIA`.
    MediaKind(u8),
    ScraperMissing,
    ScraperStart,
    Theme,
    /// Appearance link to the theme store.
    ThemeStore,
    /// And to the boot screens: what shows while the console starts.
    BootScreen,
    View,
    /// One of the theme's own options (`[options.<id>]`): an index into
    /// `Theme::options`; saved per theme, not under a key of its own.
    ThemeOption(u8),
    /// Appearance link to the theme's options, when there are many.
    ThemeOptionsLink,
    Accent,
    Background,
    Font,
    TextSize,
    Animations,
    FontWeight,
    BatteryPercent,
    /// Box art on the games screen, its width and corners.
    GameArt,
    ArtWidth,
    ArtRadius,
    /// The selected game's picture behind the switcher, under a curtain.
    SwitcherCurtain,
    /// Custom colours over the theme's: text, text on the selection, and
    /// secondary text (hints, counts, details). Empty keeps the theme's.
    TextColor,
    SelectedTextColor,
    SecondaryColor,
    /// Footer hints as plain letters, without the round buttons.
    TextHints,
    /// The games list over the system's own background picture.
    SystemBackground,
    /// Details screen: the scraped video plays, muted, over the screen shot.
    PreviewVideo,
    Restore,
    UnifiedCard,
    StorageCard,
    SecondCard,
    /// A pendrive udevil mounted, by its place in `Storage::usb`.
    UsbDrive(u8),
    Automount,
    MergedStorage,
    Backup,
    RestoreBackup,
    RootPassword,
    FactoryReset,
    MangohudLink,
    /// Per-system override on the Games page.
    MangohudGame,
    /// Per-system renderer on the Games page: GLES or Vulkan (PanVK).
    GraphicsBackend,
    /// AI upscaling on the NPU, per system on the Games page and per game
    /// in its menu; only for the systems `npu-upscale systems` lists.
    NpuUpscale,
    /// The output scale for a game, per system on the Games page and per
    /// game in its menu: "full", or "half" (the display plane enlarges a
    /// frame drawn at half the size). Only where `archr-output-scale
    /// systems` answers.
    OutputScale,
    Mangohud,
    MangohudShow,
    MangohudLayout,
    MangohudItems,
    MangohudPosition,
    MangohudSize,
    MangohudAlpha,
    MangohudFps,
    Cheevos,
    CheevosAccount,
    /// Keyboard target only: the password typed for a sign-in.
    CheevosPassword,
    /// The user's own web API key (keyboard target too), and its removal.
    CheevosWebKey,
    CheevosWebKeyRemove,
    CheevosHardcore,
    CheevosOffline,
    CheevosRetry,
    CheevosVerbose,
    CheevosEncore,
    CheevosRichPresence,
    CheevosScreenshot,
    CheevosSound,
    CheevosLogout,
    LauncherLink,
    /// `launcher.buttons`: the control of every launcher action.
    Buttons,
    /// One action of the launcher Controls page: an index into `pad::ACTIONS`.
    Bind(u8),
    ButtonsRestore,
    HotkeysLink,
    /// `key.hotkey.a`, held for exit, MangoHud and screenshot.
    HotkeyModifier,
    /// `key.function.a`, held for volume and brightness; shown, not edited.
    FunctionModifier,
    /// One in-game hotkey: an index into `hotkeys::HOTKEYS`.
    Hotkey(u8),
    /// Whether that hotkey works now.
    HotkeyOn(u8),
    UpdateInstall,
    UpdateCheck,
    /// Install the update file copied to roms/update.
    UpdateCard,
    /// `updates.branch`, read by archr-update.
    UpdateChannel,
    UpdateBoot,
    UpdateNotify,
    /// System link to the modules list.
    ModulesLink,
    /// One module's switch on the modules list.
    ModuleEntry(u8),
    ModuleStoreLink,
    /// `launcher.modules.autoupdate`: reviewed modules update on their own.
    ModulesAuto,
    /// One row of the open module page.
    ModuleRow(u8),
    /// Item `.1` of the `list` row `.0` of the open module page.
    ModuleItem(u8, u8),
    /// System link to Import from RetroArch, and that page's rows.
    RaImportLink,
    RaConfig,
    RaOverrides,
    RaShaders,
    RaPreview,
    /// Back up before importing: this page only, never saved.
    RaBackup,
    RaRun,
    /// Hotkeys page: write RetroArch's hotkeys again from the built-in pad.
    RaHotkeys,
    /// Storage link to ROMs on the PC, and that page's rows.
    RomsLink,
    RomsNow,
    RomsCard,
    RomsNames,
    RomsPower,
    RomsMove,
    RomsCancel,
    RomsRetry,
    RomsLeft,
    /// System link to the controller tester.
    PadTestLink,
    /// Controls links to Vibration and Stick LEDs, and their rows: shown
    /// only where archr-rumble and archr-stick-leds say `supported`.
    RumbleLink,
    Rumble,
    RumbleStrength,
    RumbleTest,
    LedsLink,
    LedsMode,
    LedsColor,
    LedsBrightness,
    /// System link to Diagnostics, and that page's rows.
    DiagLink,
    /// archr-debug owns system.loglevel: "1" while it is verbose.
    DebugMode,
    Crashes,
    ReportNow,
    ReportLast,
    /// Send the last report (archr-report send), after a question.
    ReportSend,
    /// Games link to the BIOS page.
    BiosLink,
    /// Games link to Resume and switch, and that page's rows.
    ResumeLink,
    ResumeBoot,
    ResumeWait,
    /// `hotkey.switcher.enabled` and `hotkey.switcher`, read by input_sense.
    SwitcherOn,
    SwitcherKey,
    SwitcherCount,
    ResumeStandalone,
    /// System link to Power, and its own rows (with Idle, IdleGame, Suspend).
    PowerLink,
    /// Power link to the idle screen, and that page's rows: the launcher
    /// reads them itself (`crate::idle::Prefs`).
    IdleScreenLink,
    IdleAfter,
    IdleBrightness,
    IdleBackground,
    IdleClock,
    IdleDate,
    IdleWeather,
    IdleStatus,
    IdleMusic,
    IdleLastGame,
    /// System link to During a game, and that page's rows.
    InGameLink,
    PerformanceLink,
    /// System › About the console: the Information page (also Y on the root).
    InfoLink,
    /// The Network hub's links: Wi-Fi, Bluetooth and the USB adapters.
    WifiLink,
    BluetoothLink,
    UsbAdaptersLink,
    GameWifi,
    GameBluetooth,
    GameSharing,
    GameSsh,
    MemoryZram,
    MemoryRamPlus,
    MemoryGuard,
    /// Sound and display link to Picture, and its rows.
    ImageLink,
    Gamma,
    /// Sound and screen: the panel's refresh rate (settings/refresh.rs).
    RefreshRate,
    ColorTemp,
    /// Picture: the BCSH saturation, 0 to 100 (50 = the panel as it is).
    Saturation,
    /// Picture: back to 1.00 and 6500 K.
    ImageRestore,
    /// System link to Save sync, its rows, the destination's rows and the
    /// configuration key of the destination's choice.
    SaveSyncLink,
    SaveSync,
    SaveSyncTargetLink,
    SaveSyncBoot,
    SaveSyncExit,
    SaveSyncStates,
    SaveSyncNow,
    SaveSyncConflicts,
    SaveSyncTarget,
    SaveSyncPc,
    SaveSyncCloud,
    SaveSyncAddress,
    SaveSyncUser,
    SaveSyncPassword,
    SaveSyncTest,
    BatteryCritical,
    BatteryLow,
    /// The low battery blink (`power.battery.low_led`), the power LED
    /// (`powerled.disabled`, shown the other way round: "1" is lit) and the
    /// R36S's bicolor (`powerled.color`). archr-leds saves and applies them;
    /// `archr-leds caps` says which the console has (`Settings::power_leds`).
    BatteryLed,
    PowerLed,
    PowerLedColor,
    /// `system.shutdown_delay`, and the running game's copy of it.
    ShutdownDelay,
    /// Appearance link to Start shortcuts, and one line of that page.
    ShortcutsLink,
    Shortcut(u8),
    /// Appearance link to Notifications, and that page's rows: the switch,
    /// the corner, the time and one switch per `toast::Category`.
    ToastsLink,
    Toasts,
    ToastsPosition,
    ToastsDuration,
    ToastsUpdates,
    ToastsNetwork,
    ToastsStorage,
    ToastsErrors,
    /// System link to Error reports, and that page's rows.
    ReportsLink,
    /// `system.error_reports`, read by archr-error-report: on when missing.
    ErrorReports,
    ReportsQueue,
    ReportsToday,
    /// This console's id (archr-console-id), to quote in an issue.
    ConsoleId,
    ReportsLatest,
    ReportsView,
    /// System link to the port compatibility page, and its rows: the
    /// global switch (`ports.compat`), text-mode tools in a terminal
    /// (`ports.terminal`), the runtime's readings and actions, and the
    /// ports runemu.sh sends to Debian.
    CompatLink,
    Compat,
    CompatTerminal,
    CompatRuntime,
    CompatDownload,
    CompatLayer,
    CompatReset,
    CompatNone,
    CompatPort(u8),
    /// System link to remote support, and the page's rows: start, the
    /// network, cancel while it opens, end.
    RemoteLink,
    RemoteStart,
    RemoteNetwork,
    RemoteCancel,
    RemoteEnd,
    /// Battery and power › Reset battery gauge (#132), where the console
    /// can (`archr-battery-reset --available`).
    BatteryReset,
    /// System link to the Clássico's page (only in the Clássico), and its
    /// rows: the palette, large text, the beeps, the games lists' view.
    ClassicLink,
    ClassicPalette,
    ClassicLargeText,
    ClassicSounds,
    ClassicGamesView,
    /// The systems screen as a list or a carousel (m23).
    ClassicSystemsView,
    /// System › Launcher type (both launchers): which one the session
    /// opens, `full` or `minimal` (the Clássico).
    LauncherUi,
}
impl Id {
    fn metadata(self) -> (&'static str, &'static str) {
        match self {
            Self::Volume => ("audio.volume", "60"),
            Self::Mute => ("audio.mute", "0"),
            Self::Brightness => ("display.brightness", "50"),
            Self::Audio => ("audio.device", ""),
            Self::Sounds => ("launcher.sounds", "1"),
            Self::SoundsVolume => ("launcher.sounds_volume", "60"),
            Self::ThemeMusic => ("launcher.theme_music", "1"),
            Self::Idle => ("idle.timeout", "0"),
            Self::IdleGame => ("idle.timeout.game", "0"),
            Self::IdleScreenLink => ("", ""),
            Self::IdleAfter => ("launcher.idle_screen", "2"),
            Self::IdleBrightness => ("launcher.idle_screen.brightness", "10"),
            Self::IdleBackground => ("launcher.idle_screen.background", "black"),
            Self::IdleClock => ("launcher.idle_screen.clock", "1"),
            Self::IdleDate => ("launcher.idle_screen.date", "1"),
            Self::IdleWeather => ("launcher.idle_screen.weather", "1"),
            Self::IdleStatus => ("launcher.idle_screen.status", "1"),
            Self::IdleMusic => ("launcher.idle_screen.music", "1"),
            Self::IdleLastGame => ("launcher.idle_screen.last_game", "1"),
            Self::Gpu => ("gpu.driver", "libmali"),
            Self::Suspend => ("system.suspendmode", "off"),
            Self::SuspendKernel => ("system.suspend.experimental", "0"),
            Self::Governor => ("system.cpugovernor", "ondemand"),
            Self::Turbo => ("enable.turbo-mode", "0"),
            Self::Language => ("system.language", "en_US"),
            Self::Timezone => ("system.timezone", "America/Sao_Paulo"),
            Self::ClockFormat => ("launcher.clock.format", "24"),
            // archr-keyboard owns both keyboard keys.
            Self::KeyboardLayout => ("system.kblayout", "us"),
            Self::KeyboardVariant => ("system.kbvariant", ""),
            Self::InternalWifi => ("wifi.internal.enabled", "1"),
            Self::WifiSwitch => ("wifi.enabled", "0"),
            // archr-bluetooth owns this key.
            Self::BtSwitch => ("controllers.bluetooth.enabled", "0"),
            Self::Ssh => ("ssh.enabled", "0"),
            Self::Samba => ("samba.enabled", "0"),
            Self::Http => ("simplehttp.enabled", "0"),
            Self::Adhoc => ("wifi.adhoc.enabled", "0"),
            Self::Player => ("wifi.adhoc.id", "1"),
            Self::Channel => ("wifi.adhoc.channel", "6"),
            Self::UsbMode => ("", "disabled"), // usbgadget owns its state file
            Self::UsbCompat => ("", "0"),
            Self::UsbAddress | Self::UsbState => ("", ""),
            // Per-system suffixes: the Games page writes `<system>.<suffix>`,
            // the keys runemu.sh passes on and setsettings.sh reads.
            Self::Emulator => ("emulator", ""),
            Self::Core => ("core", ""),
            // "" leaves the option to RetroArch: no key, nothing imposed.
            Self::Ratio => ("ratio", ""),
            Self::Filter => ("smooth", ""),
            Self::Autosave => ("autosave", "0"),
            Self::StateSlot => ("incrementalsavestates", ""),
            // The start script's own name for it; 1 is "use the BIOS file".
            Self::StartBios => ("use_hlebios", "0"),
            Self::NetplayEnabled => ("global.netplay", "0"),
            Self::Nickname => ("global.netplay.nickname", ""),
            Self::NetplayHost => ("global.netplay.host", ""),
            Self::NetplayPort => ("global.netplay.port", "55435"),
            Self::Relay => ("global.netplay.relay", "none"),
            Self::CustomServer => ("global.netplay.customserver", ""),
            Self::OnlyRelay => ("netplay.relay_only", "0"),
            Self::MissingGames => ("netplay.show_missing", "1"),
            Self::ScraperSource => ("", "screenscraper"),
            Self::ScraperSystems => ("launcher.scraper.systems", ""),
            // Comma-separated `MEDIA` tokens; "none" when nothing is checked.
            Self::ScraperMedia => ("launcher.scraper.media", "box,screenshot,wheel"),
            Self::ScraperMissing => ("launcher.scraper.only_missing", "1"),
            Self::Theme => ("launcher.theme", "ellegance"),
            Self::View => ("launcher.view", crate::layout::LISTA),
            Self::Accent => ("launcher.accent", ""),
            Self::Background => ("launcher.background", ""),
            Self::Font => ("launcher.font", ""),
            Self::TextSize => ("launcher.text_size", "normal"),
            Self::Animations => ("launcher.animations", "on"),
            Self::FontWeight => ("launcher.font_weight", ""),
            Self::BatteryPercent => ("launcher.battery_percent", "1"),
            Self::GameArt => ("launcher.game_art", "1"),
            Self::ArtWidth => ("launcher.art_width", ""),
            Self::ArtRadius => ("launcher.art_radius", ""),
            Self::SwitcherCurtain => ("launcher.switcher_curtain", ""),
            Self::TextColor => ("launcher.text_color", ""),
            Self::SelectedTextColor => ("launcher.selected_text_color", ""),
            Self::SecondaryColor => ("launcher.secondary_color", ""),
            Self::TextHints => ("launcher.text_hints", "0"),
            Self::SystemBackground => ("launcher.system_background", "1"),
            Self::PreviewVideo => ("launcher.preview_video", "1"),
            // Read by the automount script at boot.
            Self::Automount => ("system.automount", "1"),
            // automount owns it ("automount unify"), applied at once.
            Self::MergedStorage => ("system.merged.storage", "0"),
            // mangohud_set owns enabled and state, and builds MangoHud.conf
            // from the others. The Games page writes `<system>.<suffix>`.
            Self::MangohudGame => ("archr.mangohud.enabled", ""),
            // `<system>.graphics_backend`, read by setsettings.sh and the
            // standalone start scripts; libmali turns vulkan into GL.
            Self::GraphicsBackend => ("graphics_backend", ""),
            // `<system>.npu_upscale`, read by npu-upscale at launch.
            Self::NpuUpscale => ("npu_upscale", "auto"),
            // `<system>.output_scale`, read by archr-output-scale at launch;
            // unsaved, the systems it lists start at half.
            Self::OutputScale => ("output_scale", "full"),
            Self::Mangohud => ("archr.mangohud.enabled", "0"),
            Self::MangohudShow => ("archr.mangohud.state", "0"),
            Self::MangohudLayout => ("archr.mangohud.layout", "compact"),
            Self::MangohudItems => ("archr.mangohud.items", ""),
            Self::MangohudPosition => ("archr.mangohud.position", "top-left"),
            Self::MangohudSize => ("archr.mangohud.font_size", "24"),
            Self::MangohudAlpha => ("archr.mangohud.alpha", "50"),
            Self::MangohudFps => ("archr.mangohud.fps_limit", "0"),
            // setsettings.sh hands these to RetroArch at every launch.
            Self::Cheevos => ("global.retroachievements", "0"),
            Self::CheevosHardcore => ("global.retroachievements.hardcore", "0"),
            Self::CheevosOffline => ("global.retroachievements.offline", "0"),
            Self::CheevosVerbose => ("global.retroachievements.verbose", "0"),
            Self::CheevosEncore => ("global.retroachievements.encore", "0"),
            Self::CheevosRichPresence => ("global.retroachievements.richpresence", "0"),
            Self::CheevosScreenshot => ("global.retroachievements.screenshot", "0"),
            // An unlock sound's name, or "none".
            Self::CheevosSound => ("global.retroachievements.sound", "none"),
            Self::Buttons => ("launcher.buttons", "A,B,X,Y,L1,R1,START"),
            // input_sense reads these at start; the launcher restarts it.
            Self::HotkeyModifier => ("key.hotkey.a", "BTN_TL"),
            Self::FunctionModifier => ("key.function.a", "BTN_SELECT"),
            Self::Hotkey(n) => {
                let hotkey = &hotkeys::HOTKEYS[usize::from(n)];
                (hotkey.key, hotkey.default)
            }
            Self::HotkeyOn(n) => (hotkeys::HOTKEYS[usize::from(n)].enabled, "1"),
            Self::UpdateChannel => ("updates.branch", "stable"),
            // The launcher's own: check in the background after starting, and
            // mark the START menu when something is pending.
            Self::UpdateBoot => ("updates.check_on_boot", "1"),
            Self::UpdateNotify => ("updates.notify_start", "1"),
            Self::ModulesAuto => ("launcher.modules.autoupdate", "0"),
            Self::ShowEmpty => ("launcher.show_empty", "0"),
            Self::OpenAt => ("launcher.open_at", "first"),
            Self::Update
            | Self::Restore
            | Self::ThemeStore
            | Self::BootScreen
            | Self::Hidden
            | Self::GameSystem
            | Self::NetplayLink
            | Self::Resync
            | Self::PruneMissing
            | Self::ClearCovers
            | Self::HiddenSystems
            | Self::ClearRecent
            | Self::RestartLauncher
            | Self::RestoreLauncher
            | Self::LauncherLog
            | Self::LauncherVersion
            | Self::ScraperLink
            | Self::ScraperAccount
            | Self::ScraperPassword
            | Self::ScraperStart
            | Self::MediaKind(_)
            | Self::UnifiedCard
            | Self::StorageCard
            | Self::SecondCard
            | Self::UsbDrive(_)
            | Self::Backup
            | Self::RestoreBackup
            | Self::RootPassword
            | Self::DateTime
            | Self::DateDay
            | Self::DateMonth
            | Self::DateYear
            | Self::DateHour
            | Self::DateMinute
            | Self::DateApply
            | Self::FactoryReset
            | Self::MangohudLink
            | Self::CheevosAccount
            | Self::CheevosPassword
            | Self::CheevosWebKey
            | Self::CheevosWebKeyRemove
            | Self::CheevosRetry
            | Self::CheevosLogout
            | Self::UpdateInstall
            | Self::UpdateCheck
            | Self::UpdateCard
            | Self::ModulesLink
            | Self::ModuleEntry(_)
            | Self::ModuleStoreLink
            | Self::ModuleRow(_)
            | Self::ModuleItem(..) => ("", ""),
            Self::LauncherLink | Self::Bind(_) | Self::ButtonsRestore | Self::HotkeysLink => {
                ("", "")
            }
            Self::RaBackup => ("", "1"),
            // The launcher reads these; archr-game-save-exit records what
            // it resumes. input_sense reads the shortcut at start.
            Self::ResumeBoot => ("launcher.resume", "last"),
            Self::ResumeWait => ("launcher.resume.wait", "3"),
            Self::SwitcherOn => ("hotkey.switcher.enabled", "1"),
            Self::SwitcherKey => ("hotkey.switcher", "BTN_MODE"),
            Self::SwitcherCount => ("launcher.switcher.count", "8"),
            Self::ResumeStandalone => ("launcher.resume.standalone", "start"),
            // archr-battery-guard reads these; archr-fake-suspend the delay.
            Self::BatteryCritical => ("power.battery.critical", "3"),
            Self::BatteryLow => ("power.battery.low", "10"),
            // archr-leds owns these: the launcher seeds the power LED from
            // powerled.disabled itself.
            Self::BatteryLed => ("power.battery.low_led", "0"),
            Self::PowerLed => ("", "1"),
            Self::PowerLedColor => ("powerled.color", "green"),
            Self::ShutdownDelay => ("system.shutdown_delay", "900"),
            // archr-game-services and archr-memory-guard read these at each
            // game; archr-memory-manager the memory ones at boot.
            Self::GameWifi => ("game.wifi", "keep"),
            Self::GameBluetooth => ("game.bluetooth", "keep"),
            Self::GameSharing => ("game.sharing", "pause"),
            Self::GameSsh => ("game.ssh", "keep"),
            Self::MemoryGuard => ("game.memory_guard", "1"),
            Self::MemoryZram => ("memory.zram", "1024"),
            Self::MemoryRamPlus => ("memory.ramplus", "0"),
            // archr-gamma reads them (SIGHUP from the page).
            Self::Gamma => ("display.gamma", "1.00"),
            // archr-refresh-rate saves it; 111-sway-init and runemu.sh read it.
            Self::RefreshRate => ("system.display_mode", ""),
            // archr-savesync reads them.
            Self::SaveSync => ("savesync.enabled", "0"),
            Self::SaveSyncBoot => ("savesync.on_boot", "1"),
            Self::SaveSyncExit => ("savesync.on_exit", "1"),
            Self::SaveSyncStates => ("savesync.states", "0"),
            Self::SaveSyncTarget => ("savesync.target", "smb"),
            Self::SaveSyncAddress => ("savesync.smb.address", ""),
            Self::SaveSyncUser => ("savesync.smb.user", ""),
            Self::ColorTemp => ("display.temperature", "6500"),
            // archr-rumble and archr-stick-leds read them on `apply`.
            Self::Rumble => ("rumble.enabled", "1"),
            Self::RumbleStrength => ("rumble.strength", "100"),
            Self::LedsMode => ("leds.sticks.mode", "rainbow"),
            Self::LedsColor => ("leds.sticks.color", "white"),
            Self::LedsBrightness => ("leds.sticks.brightness", "3"),
            Self::RumbleLink | Self::RumbleTest | Self::LedsLink => ("", ""),
            Self::Saturation => ("display.saturation", "50"),
            Self::ResumeLink
            | Self::PowerLink
            | Self::InGameLink
            | Self::PerformanceLink
            | Self::InfoLink
            | Self::WifiLink
            | Self::BluetoothLink
            | Self::UsbAdaptersLink
            | Self::ImageLink
            | Self::ImageRestore
            | Self::SaveSyncLink
            | Self::SaveSyncTargetLink
            | Self::SaveSyncNow
            | Self::SaveSyncConflicts
            | Self::SaveSyncPc
            | Self::SaveSyncCloud
            | Self::SaveSyncPassword
            | Self::SaveSyncTest
            | Self::ShortcutsLink
            | Self::Shortcut(_)
            | Self::ToastsLink
            | Self::ThemeOption(_)
            | Self::ThemeOptionsLink => ("", ""),
            Self::Toasts => ("launcher.toasts", "1"),
            Self::ToastsPosition => ("launcher.toasts.position", "right"),
            Self::ToastsDuration => ("launcher.toasts.duration", "4"),
            Self::ToastsUpdates => ("launcher.toasts.updates", "1"),
            Self::ToastsNetwork => ("launcher.toasts.network", "1"),
            Self::ToastsStorage => ("launcher.toasts.storage", "0"),
            Self::ToastsErrors => ("launcher.toasts.errors", "1"),
            Self::RaImportLink
            | Self::RaConfig
            | Self::RaOverrides
            | Self::RaShaders
            | Self::RaPreview
            | Self::RaRun
            | Self::RaHotkeys => ("", ""),
            Self::RomsLink
            | Self::RomsNow
            | Self::RomsCard
            | Self::RomsNames
            | Self::RomsPower
            | Self::RomsMove
            | Self::RomsCancel
            | Self::RomsRetry
            | Self::RomsLeft => ("", ""),
            Self::DebugMode => ("", "0"),
            Self::ErrorReports => ("system.error_reports", "1"),
            Self::ReportsLink
            | Self::ReportsQueue
            | Self::ReportsToday
            | Self::ConsoleId
            | Self::ReportsLatest
            | Self::ReportsView => ("", ""),
            // runemu.sh reads `ports.compat` under each port's own value;
            // the host writes "off" or "auto", never "1" (forced Debian).
            Self::Compat => ("ports.compat", "1"),
            Self::CompatTerminal => ("ports.terminal", "1"),
            Self::CompatLink
            | Self::CompatRuntime
            | Self::CompatDownload
            | Self::CompatLayer
            | Self::CompatReset
            | Self::CompatNone
            | Self::CompatPort(_) => ("", ""),
            Self::RemoteLink
            | Self::RemoteStart
            | Self::RemoteNetwork
            | Self::RemoteCancel
            | Self::RemoteEnd
            | Self::BatteryReset
            | Self::ClassicLink => ("", ""),
            Self::ClassicPalette => ("launcher.mini.palette", "verde"),
            Self::ClassicLargeText => ("launcher.mini.large_text", "0"),
            Self::ClassicSounds => ("launcher.mini.sounds", "1"),
            Self::ClassicGamesView => ("launcher.mini.games_view", "list"),
            Self::ClassicSystemsView => ("launcher.mini.systems_view", "list"),
            Self::LauncherUi => ("launcher.ui", "full"),
            Self::PadTestLink
            | Self::DiagLink
            | Self::Crashes
            | Self::ReportNow
            | Self::ReportLast
            | Self::ReportSend
            | Self::BiosLink => ("", ""),
        }
    }
    pub fn key(self) -> &'static str {
        self.metadata().0
    }
    /// A row of the port compatibility page, or the System link to it.
    pub fn compat(self) -> bool {
        matches!(
            self,
            Self::CompatLink
                | Self::Compat
                | Self::CompatTerminal
                | Self::CompatRuntime
                | Self::CompatDownload
                | Self::CompatLayer
                | Self::CompatReset
                | Self::CompatNone
                | Self::CompatPort(_)
        )
    }
    /// Personalization (theme, look, art, theme music and menu sounds): the
    /// Clássico has none of it. Every row is one or the other, on purpose
    /// without a `_` arm: a new setting does not build until it is decided
    /// (docs/superpowers/specs/2026-12-28-launcher-minimal-design.md, 4.2).
    pub fn personalization(self) -> bool {
        match self {
            Self::Sounds
            | Self::SoundsVolume
            | Self::ThemeMusic
            | Self::ScraperMedia
            | Self::Theme
            | Self::ThemeStore
            | Self::BootScreen
            | Self::View
            | Self::ThemeOption(_)
            | Self::ThemeOptionsLink
            | Self::Accent
            | Self::Background
            | Self::Font
            | Self::TextSize
            | Self::Animations
            | Self::FontWeight
            | Self::BatteryPercent
            | Self::GameArt
            | Self::ArtWidth
            | Self::ArtRadius
            | Self::SwitcherCurtain
            | Self::TextColor
            | Self::SelectedTextColor
            | Self::SecondaryColor
            | Self::TextHints
            | Self::SystemBackground
            | Self::PreviewVideo
            | Self::Restore
            | Self::IdleBackground
            | Self::IdleMusic
            | Self::ShortcutsLink
            | Self::Shortcut(_)
            | Self::ToastsPosition => true,
            Self::Volume
            | Self::Brightness
            | Self::Audio
            | Self::Idle
            | Self::IdleGame
            | Self::Gpu
            | Self::Suspend
            | Self::SuspendKernel
            | Self::Governor
            | Self::Turbo
            | Self::Update
            | Self::Language
            | Self::Timezone
            | Self::DateTime
            | Self::Mute
            | Self::DateDay
            | Self::DateMonth
            | Self::DateYear
            | Self::DateHour
            | Self::DateMinute
            | Self::DateApply
            | Self::ClockFormat
            | Self::KeyboardLayout
            | Self::KeyboardVariant
            | Self::WifiSwitch
            | Self::InternalWifi
            | Self::BtSwitch
            | Self::Hidden
            | Self::Ssh
            | Self::Samba
            | Self::Http
            | Self::Adhoc
            | Self::Player
            | Self::Channel
            | Self::UsbMode
            | Self::UsbCompat
            | Self::UsbAddress
            | Self::UsbState
            | Self::Emulator
            | Self::Core
            | Self::Ratio
            | Self::Filter
            | Self::Autosave
            | Self::StateSlot
            | Self::StartBios
            | Self::GameSystem
            | Self::NetplayLink
            | Self::NetplayEnabled
            | Self::Nickname
            | Self::NetplayHost
            | Self::NetplayPort
            | Self::Relay
            | Self::CustomServer
            | Self::OnlyRelay
            | Self::MissingGames
            | Self::Resync
            | Self::PruneMissing
            | Self::ShowEmpty
            | Self::ClearCovers
            | Self::OpenAt
            | Self::HiddenSystems
            | Self::ClearRecent
            | Self::RestartLauncher
            | Self::RestoreLauncher
            | Self::LauncherLog
            | Self::LauncherVersion
            | Self::ScraperLink
            | Self::ScraperSource
            | Self::ScraperAccount
            | Self::ScraperPassword
            | Self::ScraperSystems
            | Self::MediaKind(_)
            | Self::ScraperMissing
            | Self::ScraperStart
            | Self::UnifiedCard
            | Self::StorageCard
            | Self::SecondCard
            | Self::UsbDrive(_)
            | Self::Automount
            | Self::MergedStorage
            | Self::Backup
            | Self::RestoreBackup
            | Self::RootPassword
            | Self::FactoryReset
            | Self::MangohudLink
            | Self::MangohudGame
            | Self::GraphicsBackend
            | Self::NpuUpscale
            | Self::OutputScale
            | Self::Mangohud
            | Self::MangohudShow
            | Self::MangohudLayout
            | Self::MangohudItems
            | Self::MangohudPosition
            | Self::MangohudSize
            | Self::MangohudAlpha
            | Self::MangohudFps
            | Self::Cheevos
            | Self::CheevosAccount
            | Self::CheevosPassword
            | Self::CheevosWebKey
            | Self::CheevosWebKeyRemove
            | Self::CheevosHardcore
            | Self::CheevosOffline
            | Self::CheevosRetry
            | Self::CheevosVerbose
            | Self::CheevosEncore
            | Self::CheevosRichPresence
            | Self::CheevosScreenshot
            | Self::CheevosSound
            | Self::CheevosLogout
            | Self::LauncherLink
            | Self::Buttons
            | Self::Bind(_)
            | Self::ButtonsRestore
            | Self::HotkeysLink
            | Self::HotkeyModifier
            | Self::FunctionModifier
            | Self::Hotkey(_)
            | Self::HotkeyOn(_)
            | Self::UpdateInstall
            | Self::UpdateCheck
            | Self::UpdateCard
            | Self::UpdateChannel
            | Self::UpdateBoot
            | Self::UpdateNotify
            | Self::ModulesLink
            | Self::ModuleEntry(_)
            | Self::ModuleStoreLink
            | Self::ModulesAuto
            | Self::ModuleRow(_)
            | Self::ModuleItem(..)
            | Self::RaImportLink
            | Self::RaConfig
            | Self::RaOverrides
            | Self::RaShaders
            | Self::RaPreview
            | Self::RaBackup
            | Self::RaRun
            | Self::RaHotkeys
            | Self::RomsLink
            | Self::RomsNow
            | Self::RomsCard
            | Self::RomsNames
            | Self::RomsPower
            | Self::RomsMove
            | Self::RomsCancel
            | Self::RomsRetry
            | Self::RomsLeft
            | Self::PadTestLink
            | Self::RumbleLink
            | Self::Rumble
            | Self::RumbleStrength
            | Self::RumbleTest
            | Self::LedsLink
            | Self::LedsMode
            | Self::LedsColor
            | Self::LedsBrightness
            | Self::DiagLink
            | Self::DebugMode
            | Self::Crashes
            | Self::ReportNow
            | Self::ReportLast
            | Self::ReportSend
            | Self::BiosLink
            | Self::ResumeLink
            | Self::ResumeBoot
            | Self::ResumeWait
            | Self::SwitcherOn
            | Self::SwitcherKey
            | Self::SwitcherCount
            | Self::ResumeStandalone
            | Self::PowerLink
            | Self::IdleScreenLink
            | Self::IdleAfter
            | Self::IdleBrightness
            | Self::IdleClock
            | Self::IdleDate
            | Self::IdleWeather
            | Self::IdleStatus
            | Self::IdleLastGame
            | Self::InGameLink
            | Self::PerformanceLink
            | Self::InfoLink
            | Self::WifiLink
            | Self::BluetoothLink
            | Self::UsbAdaptersLink
            | Self::GameWifi
            | Self::GameBluetooth
            | Self::GameSharing
            | Self::GameSsh
            | Self::MemoryZram
            | Self::MemoryRamPlus
            | Self::MemoryGuard
            | Self::ImageLink
            | Self::Gamma
            | Self::RefreshRate
            | Self::ColorTemp
            | Self::Saturation
            | Self::ImageRestore
            | Self::SaveSyncLink
            | Self::SaveSync
            | Self::SaveSyncTargetLink
            | Self::SaveSyncBoot
            | Self::SaveSyncExit
            | Self::SaveSyncStates
            | Self::SaveSyncNow
            | Self::SaveSyncConflicts
            | Self::SaveSyncTarget
            | Self::SaveSyncPc
            | Self::SaveSyncCloud
            | Self::SaveSyncAddress
            | Self::SaveSyncUser
            | Self::SaveSyncPassword
            | Self::SaveSyncTest
            | Self::BatteryCritical
            | Self::BatteryLow
            | Self::BatteryLed
            | Self::PowerLed
            | Self::PowerLedColor
            | Self::ShutdownDelay
            | Self::ToastsLink
            | Self::Toasts
            | Self::ToastsDuration
            | Self::ToastsUpdates
            | Self::ToastsNetwork
            | Self::ToastsStorage
            | Self::ToastsErrors
            | Self::ReportsLink
            | Self::ErrorReports
            | Self::ReportsQueue
            | Self::ReportsToday
            | Self::ConsoleId
            | Self::ReportsLatest
            | Self::ReportsView
            | Self::CompatLink
            | Self::Compat
            | Self::CompatTerminal
            | Self::CompatRuntime
            | Self::CompatDownload
            | Self::CompatLayer
            | Self::CompatReset
            | Self::CompatNone
            | Self::CompatPort(_)
            | Self::RemoteLink
            | Self::RemoteStart
            | Self::RemoteNetwork
            | Self::RemoteCancel
            | Self::RemoteEnd
            | Self::BatteryReset
            | Self::ClassicLink
            | Self::ClassicPalette
            | Self::ClassicLargeText
            | Self::ClassicSounds
            | Self::ClassicGamesView
            | Self::ClassicSystemsView
            | Self::LauncherUi => false,
        }
    }
    /// A row of the remote support page, or the System link to it.
    pub fn remote(self) -> bool {
        matches!(
            self,
            Self::RemoteLink
                | Self::RemoteStart
                | Self::RemoteNetwork
                | Self::RemoteCancel
                | Self::RemoteEnd
        )
    }
    /// A row of ROMs on the PC, or the Storage link to it.
    pub fn roms(self) -> bool {
        self == Self::RomsLink || roms::ROWS.iter().any(|row| row.id == self)
    }
    pub fn default_value(self) -> &'static str {
        self.metadata().1
    }
    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Self::ClassicPalette => &["verde", "cinza", "ambar", "contraste"],
            Self::ClassicGamesView => &["list", "shelf", "carousel"],
            Self::ClassicSystemsView => &["list", "carousel"],
            Self::LauncherUi => &["full", "minimal"],
            Self::Gpu => &["libmali", "panfrost"],
            Self::HotkeyModifier => &hotkeys::MODIFIERS,
            Self::Language => &["en_US", "pt_BR", "es_ES", "ru_RU", "de_DE", "zh_CN"],
            Self::Idle | Self::IdleGame => &["0", "1", "2", "5", "10", "15", "30"],
            Self::IdleAfter => &idlescreen::AFTER,
            Self::IdleBrightness => &idlescreen::BRIGHTNESS,
            Self::IdleBackground => &idlescreen::BACKGROUNDS,
            Self::ResumeBoot => &["off", "last"],
            Self::ResumeWait => &["3", "5", "10"],
            Self::SwitcherKey => &resume::SHORTCUTS,
            Self::SwitcherCount => &["4", "6", "8", "10"],
            Self::ResumeStandalone => &["start", "skip"],
            Self::BatteryCritical => &["0", "2", "3", "5", "8"],
            Self::BatteryLow => &["0", "5", "10", "15", "20"],
            Self::PowerLedColor => &resume::LED_COLORS,
            Self::ShutdownDelay => &["300", "900", "1800", "3600"],
            Self::GameWifi | Self::GameBluetooth | Self::GameSsh => &["keep", "off"],
            Self::GameSharing => &["pause", "keep"],
            Self::MemoryZram => &["512", "1024", "1536", "2048"],
            Self::MemoryRamPlus => &["0", "512", "1024", "2048"],
            Self::Gamma => &[
                "0.70", "0.80", "0.90", "1.00", "1.10", "1.20", "1.30", "1.40", "1.50",
            ],
            Self::ColorTemp => &["6500", "6000", "5500", "5000", "4500", "4000", "3500"],
            Self::Saturation => &[
                "0", "10", "20", "30", "40", "50", "60", "70", "80", "90", "100",
            ],
            Self::Governor => &["ondemand", "performance", "schedutil", "powersave"],
            Self::LedsMode => &hardware::MODES,
            Self::LedsColor => &hardware::COLORS,
            Self::LedsBrightness => &["1", "2", "3", "4", "5"],
            Self::SaveSyncTarget => &["smb", "cloud"],
            Self::Sounds
            | Self::IdleClock
            | Self::IdleDate
            | Self::IdleWeather
            | Self::IdleStatus
            | Self::IdleMusic
            | Self::IdleLastGame
            | Self::SuspendKernel
            | Self::BatteryLed
            | Self::PowerLed
            | Self::ThemeMusic
            | Self::Mute
            | Self::Rumble
            | Self::SaveSync
            | Self::SaveSyncBoot
            | Self::SaveSyncExit
            | Self::SaveSyncStates
            | Self::Turbo
            | Self::InternalWifi
            | Self::WifiSwitch
            | Self::BtSwitch
            | Self::Ssh
            | Self::Samba
            | Self::Http
            | Self::Adhoc
            | Self::UsbCompat
            | Self::NetplayEnabled
            | Self::OnlyRelay
            | Self::MissingGames
            | Self::ShowEmpty
            | Self::ScraperMissing
            | Self::PreviewVideo
            | Self::BatteryPercent
            | Self::GameArt
            | Self::TextHints
            | Self::SystemBackground
            | Self::Autosave
            | Self::StartBios
            | Self::Automount
            | Self::MergedStorage
            | Self::Mangohud
            | Self::MangohudShow
            | Self::Cheevos
            | Self::CheevosOffline
            | Self::CheevosHardcore
            | Self::CheevosVerbose
            | Self::CheevosEncore
            | Self::CheevosRichPresence
            | Self::CheevosScreenshot
            | Self::UpdateBoot
            | Self::UpdateNotify
            | Self::ModulesAuto
            | Self::DebugMode
            | Self::ErrorReports
            | Self::SwitcherOn
            | Self::MemoryGuard
            | Self::Toasts
            | Self::ToastsUpdates
            | Self::ToastsNetwork
            | Self::ToastsStorage
            | Self::ToastsErrors
            | Self::Compat
            | Self::CompatTerminal => &["0", "1"],
            Self::ToastsPosition => &["right", "left"],
            Self::ToastsDuration => &["3", "4", "6", "8"],
            // Only published channels (archr-update reads the rest as stable).
            Self::UpdateChannel => &["stable"],
            Self::MangohudGame => &["", "1", "0"],
            Self::GraphicsBackend => &["", "opengl", "vulkan"],
            Self::NpuUpscale => &NPU_UPSCALE,
            Self::OutputScale => &OUTPUT_SCALE,
            Self::Filter | Self::StateSlot => &["", "0", "1"],
            Self::MangohudLayout => &mangohud::LAYOUTS,
            Self::MangohudPosition => &mangohud::POSITIONS,
            Self::MangohudSize => &["18", "24", "30"],
            Self::MangohudAlpha => &["0", "25", "50", "75", "100"],
            Self::MangohudFps => &["0", "30", "60"],
            // setsettings.sh CORE_RATIOS names; "core" lets the core decide.
            Self::Ratio => &[
                "",
                "core",
                "4/3",
                "3/2",
                "16/9",
                "8/7",
                "squarepixel",
                "full",
            ],
            Self::ClockFormat => &["24", "12"],
            Self::OpenAt => &["first", "system", "game"],
            Self::Player => &["1", "2", "3", "4"],
            Self::Channel => &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11"],
            Self::UsbMode => &["disabled", "network", "internet", "file_transfer"],
            Self::Relay => &["none", "nyc", "madrid", "montreal", "saopaulo", "custom"],
            Self::ScraperSource => &["screenscraper"],
            Self::Accent => &appearance::ACCENTS,
            Self::Background => &appearance::BACKGROUNDS,
            Self::Font => &appearance::FONTS,
            Self::TextSize => &appearance::TEXT_SIZES,
            Self::Animations => &crate::motion::Motion::CODES,
            Self::FontWeight => &appearance::FONT_WEIGHTS,
            Self::ArtWidth => &appearance::ART_WIDTHS,
            Self::ArtRadius => &appearance::ART_RADII,
            Self::SwitcherCurtain => &appearance::CURTAINS,
            _ => &[],
        }
    }
    pub fn normalize(self, value: &str) -> String {
        if self == Self::Animations {
            return crate::motion::Motion::parse(value).code().into();
        }
        if !matches!(
            self,
            Self::Volume | Self::Brightness | Self::SoundsVolume | Self::RumbleStrength
        ) {
            return value.into();
        }
        let min = if self == Self::Brightness { 5 } else { 0 };
        let value = value.trim();
        let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
        let number = if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            if value.starts_with('-') {
                0
            } else {
                digits
                    .bytes()
                    .fold(0u8, |v, b| v.saturating_mul(10).saturating_add(b - b'0'))
            }
        } else {
            self.default_value().parse().expect("numeric default")
        };
        number.clamp(min, 100).to_string()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Toggle,
    Value,
    Slider {
        min: u8,
        max: u8,
        step: u8,
    },
    Action,
    /// A check box toggled with A.
    Check,
}
#[derive(Clone, Copy)]
pub struct Row {
    pub id: Id,
    pub label: &'static str,
    pub subtitle: Option<&'static str>,
    pub kind: Kind,
    /// Non-selectable heading drawn above this row.
    pub section: Option<&'static str>,
}
impl Row {
    const fn under(self, section: &'static str) -> Self {
        Self {
            section: Some(section),
            ..self
        }
    }
    const fn kind(self, kind: Kind) -> Self {
        Self { kind, ..self }
    }
}
/// ↑ ↓ through a settings list of `len` rows. A fresh press past an edge
/// goes round to the other end (↓ on the last row to the first); the
/// repeats of a held button (`held` > 0) stop at the edge instead, so
/// holding ↓ lands on the last row.
pub(super) fn step(cursor: usize, len: usize, button: Button, held: u32) -> usize {
    let last = len.saturating_sub(1);
    let fresh = held == 0;
    match button {
        Button::Down if cursor < last => cursor + 1,
        Button::Down if fresh => 0,
        Button::Up if cursor > 0 => (cursor - 1).min(last),
        Button::Up if fresh => last,
        _ => cursor.min(last),
    }
}
/// The output scale choices, in the order L/R steps them.
pub const OUTPUT_SCALE: [&str; 2] = ["full", "half"];
/// The catalog key naming an output scale value.
pub fn output_scale_label(value: &str) -> &'static str {
    if value == "half" {
        "settings.output_half"
    } else {
        "settings.output_full"
    }
}
/// The NPU upscaling choices, in the order L/R steps them.
pub const NPU_UPSCALE: [&str; 4] = ["off", "auto", "x2", "x3"];
/// The catalog key naming an NPU upscaling value.
pub fn npu_label(value: &str) -> &'static str {
    match value {
        "off" => "settings.off",
        "x2" => "settings.npu_x2",
        "x3" => "settings.npu_x3",
        _ => "settings.npu_auto",
    }
}
const fn row(id: Id, label: &'static str, kind: Kind) -> Row {
    Row {
        id,
        label,
        subtitle: None,
        kind,
        section: None,
    }
}
const fn slider(id: Id, label: &'static str, min: u8) -> Row {
    row(
        id,
        label,
        Kind::Slider {
            min,
            max: 100,
            step: 2,
        },
    )
}
const fn described(id: Id, label: &'static str, subtitle: &'static str) -> Row {
    Row {
        subtitle: Some(subtitle),
        ..row(id, label, Kind::Value)
    }
}
const SOUND: &[Row] = &[
    slider(Id::Volume, "settings.volume", 0).under("settings.section_sound"),
    row(Id::Mute, "settings.mute", Kind::Toggle),
    row(Id::Audio, "settings.audio", Kind::Value),
    Row {
        subtitle: Some("settings.sounds_subtitle"),
        ..row(Id::Sounds, "settings.sounds", Kind::Toggle)
    }
    .under("settings.section_menu_sounds"),
    row(
        Id::SoundsVolume,
        "settings.sounds_volume",
        Kind::Slider {
            min: 0,
            max: 100,
            step: 10,
        },
    ),
    row(Id::ThemeMusic, "settings.theme_music", Kind::Toggle),
    slider(Id::Brightness, "settings.brightness", 5).under("settings.section_screen"),
    described(
        Id::RefreshRate,
        "settings.refresh_rate",
        "settings.refresh_rate_detail",
    ),
    described(Id::ImageLink, "settings.image", "image.link_detail").kind(Kind::Action),
];
/// System: about, updates and modules; help; the launcher's maintenance.
/// Sistema › Clássico (the Clássico's own page).
const CLASSIC: &[Row] = &[
    described(Id::ClassicPalette, "mini.palette", "mini.palette_detail").under("mini.section_look"),
    described(
        Id::ClassicLargeText,
        "mini.large_text",
        "mini.large_text_detail",
    )
    .kind(Kind::Toggle),
    described(Id::ClassicSounds, "mini.sounds", "mini.sounds_detail").kind(Kind::Toggle),
    described(
        Id::ClassicSystemsView,
        "mini.systems_view",
        "mini.systems_view_detail",
    )
    .under("mini.section_screens"),
    described(
        Id::ClassicGamesView,
        "mini.games_view",
        "mini.games_view_detail",
    ),
];

const SYSTEM: &[Row] = &[
    described(Id::InfoLink, "settings.about", "settings.about_detail").kind(Kind::Action),
    described(Id::Update, "settings.update", "settings.update_detail").kind(Kind::Action),
    described(
        Id::ModulesLink,
        "settings.modules",
        "settings.modules_detail",
    )
    .kind(Kind::Action),
    described(Id::DiagLink, "diag.title", "diag.link_detail")
        .kind(Kind::Action)
        .under("settings.section_help"),
    described(Id::ReportsLink, "reports.title", "reports.send_detail").kind(Kind::Action),
    described(Id::RemoteLink, "remote.title", "remote.link_detail").kind(Kind::Action),
    described(
        Id::LauncherUi,
        "mini.launcher_type",
        "mini.launcher_type_detail",
    )
    .under("launcher.maintenance"),
    described(
        Id::RestartLauncher,
        "launcher.restart",
        "launcher.restart_detail",
    )
    .kind(Kind::Action),
    described(Id::LauncherLog, "launcher.log", "launcher.log_detail").kind(Kind::Action),
    described(
        Id::LauncherVersion,
        "launcher.version",
        "launcher.version_detail",
    )
    .kind(Kind::Action),
    described(
        Id::RestoreLauncher,
        "launcher.restore",
        "launcher.restore_detail",
    )
    .kind(Kind::Action),
    described(
        Id::FactoryReset,
        "settings.factory_reset",
        "settings.factory_detail",
    )
    .kind(Kind::Action),
];
const REGION: &[Row] = &[
    row(Id::Language, "settings.language", Kind::Value),
    row(Id::Timezone, "settings.timezone", Kind::Value),
    row(Id::ClockFormat, "settings.clock_format", Kind::Value),
    described(
        Id::DateTime,
        "settings.datetime",
        "settings.datetime_detail",
    )
    .kind(Kind::Action),
    described(
        Id::KeyboardLayout,
        "settings.keyboard_layout",
        "settings.keyboard_detail",
    )
    .under("settings.keyboard_section"),
    row(
        Id::KeyboardVariant,
        "settings.keyboard_variant",
        Kind::Value,
    ),
];
/// Navigation, detail copy and shared icon identity have one source of truth.
pub(crate) const CATEGORIES: &[(Page, &str, Glyph)] = &[
    (Page::Network, "settings.network_detail", Glyph::Wifi),
    (Page::Sound, "settings.sound_detail", Glyph::Sound),
    (Page::Controls, "settings.controls_detail", Glyph::Controls),
    (Page::Games, "settings.games_detail", Glyph::Play),
    (Page::Launcher, "settings.library_detail", Glyph::Grid),
    (
        Page::Appearance,
        "settings.appearance_detail",
        Glyph::Palette,
    ),
    (
        Page::Achievements,
        "settings.achievements_detail",
        Glyph::Trophy,
    ),
    (
        Page::Power,
        "settings.battery_power_detail",
        Glyph::BatteryFull,
    ),
    (Page::Performance, "settings.performance_detail", Glyph::Cpu),
    (Page::Storage, "settings.storage_detail", Glyph::Storage),
    (Page::Region, "settings.region_detail", Glyph::Globe),
    (Page::System, "settings.system_detail", Glyph::Gear),
];
#[derive(Clone, PartialEq, Eq)]
pub enum Effect {
    None,
    Close,
    Set(Id, String),
    /// Volume or brightness held on L/R: archr-levels steps it.
    Level(Id, Level),
    Reboot,
    Scan,
    /// archr-savesync: status, test, sync, password or a conflict's choice.
    SaveSync(savesync::Action),
    /// Picture: gamma and colour temperature together (undo, restore).
    /// Gamma, saturation and colour temperature together (undo, restore).
    Picture(String, String, String),
    /// A refresh rate to try, or the answer to its question.
    Refresh(refresh::Action),
    Connect(String, String),
    /// A network iwd already knows: joined with the passphrase it saved.
    ConnectSaved(String),
    Forget(String),
    Bluetooth(Action, String),
    Login(String, String),
    /// RetroAchievements sign-in: user and password.
    CheevosLogin(String, String),
    CheevosRetry,
    CheevosLogout,
    /// Forget the saved ScreenScraper login.
    ScraperLogout,
    /// Check and save the web API key; empty removes it.
    CheevosKey(String),
    Scrape,
    CancelScrape,
    CheckUpdates,
    /// Download and install the pending updates.
    Update,
    /// Install this update file from the card (archr-update update --from).
    UpdateFromCard(String),
    /// Stop the download (the install cannot stop).
    CancelUpdate,
    /// Preview another theme: load it off the draw thread.
    Theme(String),
    /// The store's "Use now": this theme loaded and saved at once, with the
    /// Appearance choices as they stand (it does not wait for B).
    UseTheme(String),
    /// Leaving Appearance with changes: persist the choices and apply them.
    Appearance,
    Storage(storage::Action),
    Store(store::Action),
    /// As `Store`, for the boot screens.
    Screens(store::Action),
    Module(crate::modules::Request),
    /// Import what roms/retroarch-import/ holds, after a backup if asked.
    /// `seen` is what the list showed: the host refuses when the folder
    /// holds something else by now.
    RaImport {
        backup: bool,
        seen: Box<raimport::Found>,
    },
    /// Read the USB adapters again, after forgetting this one if given.
    Adapters(Option<String>),
    /// Take the saves along to the emulator just chosen.
    Convert(Box<crate::convert::Offer>),
    /// Write a diagnostic report (archr-report).
    Report,
    /// Send this report, by its file name (archr-report send).
    SendReport(String),
    /// Install a free BIOS: "psx" or "msx" (archr-bios-livres).
    BiosInstall(String),
    /// Settings › Launcher: the host reads or acts.
    Launcher(launcher::Action),
    /// System › Port compatibility: the host reads or acts.
    Compat(compat::Action),
    /// System › Remote support: open or end the session.
    Remote(remote::Action),
    /// Power › Idle screen's Y: show it now.
    IdlePreview,
    /// Battery and power › Reset battery gauge: the host runs the tool.
    Battery(battery::Action),
}
/// A level slider held on L/R: a press starts the hold (up?), its repeats
/// renew it, and the host releases it when the button comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Hold(bool),
    Renew,
    Release,
}
/// Passwords never reach a log through `{:?}`.
impl std::fmt::Debug for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => write!(f, "None"),
            Self::Close => write!(f, "Close"),
            Self::Set(id, value) => write!(f, "Set({id:?}, {value:?})"),
            Self::Level(id, level) => write!(f, "Level({id:?}, {level:?})"),
            Self::Reboot => write!(f, "Reboot"),
            Self::Picture(g, s, t) => write!(f, "Picture({g:?}, {s:?}, {t:?})"),
            Self::SaveSync(action) => write!(f, "SaveSync({action:?})"),
            Self::Scan => write!(f, "Scan"),
            Self::Connect(ssid, _) => write!(f, "Connect({ssid:?}, <hidden>)"),
            Self::ConnectSaved(ssid) => write!(f, "ConnectSaved({ssid:?})"),
            Self::Forget(ssid) => write!(f, "Forget({ssid:?})"),
            Self::Bluetooth(action, addr) => write!(f, "Bluetooth({action:?}, {addr:?})"),
            Self::Login(user, _) => write!(f, "Login({user:?}, <hidden>)"),
            Self::CheevosLogin(user, _) => write!(f, "CheevosLogin({user:?}, <hidden>)"),
            Self::CheevosRetry => write!(f, "CheevosRetry"),
            Self::CheevosLogout => write!(f, "CheevosLogout"),
            Self::ScraperLogout => write!(f, "ScraperLogout"),
            Self::CheevosKey(_) => write!(f, "CheevosKey(<hidden>)"),
            Self::Scrape => write!(f, "Scrape"),
            Self::CancelScrape => write!(f, "CancelScrape"),
            Self::CheckUpdates => write!(f, "CheckUpdates"),
            Self::Update => write!(f, "Update"),
            Self::UpdateFromCard(file) => write!(f, "UpdateFromCard({file:?})"),
            Self::CancelUpdate => write!(f, "CancelUpdate"),
            Self::Theme(name) => write!(f, "Theme({name:?})"),
            Self::UseTheme(name) => write!(f, "UseTheme({name:?})"),
            Self::Appearance => write!(f, "Appearance"),
            Self::Storage(action) => write!(f, "Storage({action:?})"),
            Self::Store(action) => write!(f, "Store({action:?})"),
            Self::Screens(action) => write!(f, "Screens({action:?})"),
            // A keyboard row's value may be secret.
            Self::Module(crate::modules::Request::Set { module, key, .. }) => {
                write!(f, "Module(Set({module:?}, {key:?}, <hidden>))")
            }
            Self::Module(request) => write!(f, "Module({request:?})"),
            Self::RaImport { backup, .. } => write!(f, "RaImport {{ backup: {backup} }}"),
            Self::Adapters(id) => write!(f, "Adapters({id:?})"),
            Self::Convert(offer) => write!(f, "Convert({:?} -> {:?})", offer.from, offer.to),
            Self::Report => write!(f, "Report"),
            Self::SendReport(name) => write!(f, "SendReport({name:?})"),
            Self::BiosInstall(free) => write!(f, "BiosInstall({free:?})"),
            Self::Launcher(action) => write!(f, "Launcher({action:?})"),
            Self::Compat(action) => write!(f, "Compat({action:?})"),
            Self::Remote(action) => write!(f, "Remote({action:?})"),
            Self::Refresh(action) => write!(f, "Refresh({action:?})"),
            Self::IdlePreview => write!(f, "IdlePreview"),
            Self::Battery(action) => write!(f, "Battery({action:?})"),
        }
    }
}
/// ScreenScraper state mirrored from the host's engine job.
#[derive(Clone, Debug, Default)]
pub struct Scrape {
    /// This build carries the developer credential.
    pub available: bool,
    pub user: String,
    /// Allowed threads after a verified login, 0 when unknown.
    pub threads: usize,
    pub verifying: bool,
    /// User name typed for a login that is not verified yet.
    pub draft: String,
    /// A start was requested and the host has not answered.
    pub starting: bool,
    pub running: bool,
    pub system: String,
    pub done: usize,
    pub total: usize,
    pub scraped: usize,
    pub missing: usize,
    /// Locale key describing how the last run ended.
    pub outcome: Option<&'static str>,
}
#[derive(Clone)]
pub struct Settings {
    stack: Vec<(Page, usize)>,
    /// Depth of a page opened from outside Settings (a START tile): B on
    /// it closes Settings, back where the user came from.
    entry: Option<usize>,
    pub cursor: usize,
    pub values: BTreeMap<Id, String>,
    pub options: BTreeMap<Id, Vec<String>>,
    /// Display names for option codes (keyboard layouts, systems).
    pub labels: BTreeMap<(Id, String), String>,
    /// A short note the host knows beside an option code in its list
    /// (a time zone's offset), as text or a catalog reference.
    pub notes: BTreeMap<(Id, String), String>,
    /// The list of a long value row, open over its page.
    pub picker: Option<picker::Picker>,
    /// Names the installed themes give themselves, by folder.
    pub theme_names: BTreeMap<String, crate::layout::Names>,
    pub pending: Option<Id>,
    pub loading: bool,
    pub error: Option<(Option<Id>, String)>,
    /// Bumped by every `fail`, so a repeated identical message restarts its timer.
    pub error_seq: u64,
    /// The message is a confirmation (`note`): shown briefly, without the error sound.
    pub brief: bool,
    /// Bumped by every `note`, like `error_seq`.
    pub note_seq: u64,
    /// Locale key of the question asking to reboot now.
    pub reboot_prompt: Option<&'static str>,
    pub info: Information,
    pub networks: Vec<Network>,
    pub bt: Vec<Device>,
    pub bt_scanned: Option<Instant>,
    pub bt_scanning: bool,
    pub scanned: Option<Instant>,
    /// A radio scan is running; the list shown meanwhile is the previous one.
    pub scanning: bool,
    /// SSID being joined; input waits for the host's reply.
    pub connecting: Option<String>,
    /// The join is the saved network's, after the Wi-Fi switch went on:
    /// B cancels it by switching Wi-Fi off again.
    pub rejoining: bool,
    pub confirm_forget: Option<String>,
    pub keyboard: Option<Keyboard>,
    pub keyboard_target: Option<Id>,
    /// Picture's gamma and temperature when the page opened (B restores).
    pub image_entry: Option<(String, String, String)>,
    pub savesync: Box<savesync::SaveSync>,
    pub wifi_ssid: String,
    pub wifi_hidden: bool,
    pub access_ip: String,
    /// The console's network name (`archr-a70d`): the Samba share is `\\\\<host>`.
    pub host: String,
    /// The single USB port hosts a device, so gadget mode is refused.
    pub usb_busy: bool,
    /// That device is a hub soldered to the board with the Wi-Fi adapter on
    /// it (R45H): the port can never leave host mode on this console.
    pub usb_internal: bool,
    pub internal_wifi_available: bool,
    pub usb: network::Usb,
    pub scrape: Scrape,
    pub cheevos: cheevos::Cheevos,
    pub games: Games,
    pub storage: storage::Storage,
    pub store: store::Store,
    pub screens: store::Store,
    pub modules: modules::Modules,
    /// Sliders in flight: last confirmed value and the newest unsent one.
    pub slides: BTreeMap<Id, (String, Option<String>)>,
    /// Repeats of the held button behind the next press (0: a fresh press);
    /// the host also releases a level hold once no L/R is held.
    pub held: u32,
    /// Appearance page: the choices when it opened, the theme being previewed
    /// and the choices the host just saved (taken by the host to apply them).
    pub appearance_saved: Appearance,
    pub base_theme: Theme,
    pub base_dir: Option<std::path::PathBuf>,
    pub applied: Option<Appearance>,
    /// The custom accent colour: remembered while other dots are chosen and
    /// edited on its own page.
    pub custom: Custom,
    /// The GPU driver in use can run the overlay (075-mangohud-supported).
    pub mangohud_supported: bool,
    /// The GPU driver in use has Vulkan: PanVK on panfrost, or libmali-next.
    pub vulkan_supported: bool,
    /// The libmali installed is libmali-next (it has a Vulkan driver): the
    /// GPU driver row names it "LibMali Next", an older one "LibMali".
    pub libmali_next: bool,
    /// `archr-rumble supported` and `archr-stick-leds supported` succeeded.
    pub rumble_supported: bool,
    /// The kernel has a boost OPP (the Turbo row shows).
    pub turbo_supported: bool,
    /// The Clássico's settings: no personalization (`Id::personalization`),
    /// no Appearance, and System › Notifications and System › Clássico.
    pub minimal: bool,
    pub leds_supported: bool,
    /// What `archr-leds caps` said: the Power page's LED rows.
    pub power_leds: resume::LedCaps,
    /// Battery and power › Reset battery gauge (#132).
    pub battery: battery::BatteryReset,
    /// Systems `npu-upscale systems` lists, asked once; empty without the NPU.
    pub npu_systems: Vec<String>,
    /// `archr-output-scale systems`, asked once: None where the screen has
    /// no output scale; else the systems that start at half.
    pub output_scale: Option<Vec<String>>,
    /// archr-compat-debian is installed: the port compatibility page and
    /// the ports' switch in the game menu show.
    pub compat_supported: bool,
    /// archr-remote-support is installed: System › Remote support shows.
    pub remote_supported: bool,
    /// Layout and items when the items page opened, to save or restore.
    pub mangohud_saved: (String, String),
    /// The clock being set on the Date and time page.
    pub clock_draft: Option<datetime::Draft>,
    /// A "press a button" prompt is open.
    pub capture: Option<Capture>,
    /// The remembered custom colour while the editor shows another one.
    custom_kept: Custom,
    /// The row the colour editor sets.
    pub custom_target: Id,
    /// Each colour row's own colour, kept while the row shows the theme's.
    kept_colours: BTreeMap<Id, u32>,
    pub updates: updates::Updates,
    pub raimport: raimport::RaImport,
    pub roms: roms::Roms,
    /// Network › USB adapters, once read; the details of the one selected.
    pub adapters: Option<crate::usb::Adapters>,
    pub usb_details: bool,
    /// Take the saves along (Converter-save), and while converting.
    pub convert: Option<crate::convert::Offer>,
    pub converting: bool,
    pub diag: diag::Diag,
    pub launcher: launcher::LauncherPage,
    pub compat: compat::CompatPage,
    pub remote: remote::Remote,
    pub refresh: refresh::Refresh,
    pub reports: reports::Reports,
    pub bios: bios::Bios,
    pub shortcuts: shortcuts::Shortcuts,
    pub joypad: joypad::Joypad,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            stack: vec![(Page::Root, 0)],
            entry: None,
            cursor: 0,
            values: BTreeMap::new(),
            options: [Id::Gpu, Id::Language, Id::Idle, Id::IdleGame]
                .into_iter()
                .map(|id| (id, id.choices().iter().map(|v| (*v).into()).collect()))
                .collect(),
            labels: BTreeMap::new(),
            notes: BTreeMap::new(),
            picker: None,
            theme_names: BTreeMap::new(),
            pending: None,
            loading: true,
            error: None,
            error_seq: 0,
            brief: false,
            note_seq: 0,
            reboot_prompt: None,
            info: Information::default(),
            networks: Vec::new(),
            bt: Vec::new(),
            bt_scanned: None,
            bt_scanning: false,
            scanned: None,
            scanning: false,
            connecting: None,
            rejoining: false,
            confirm_forget: None,
            keyboard: None,
            keyboard_target: None,
            image_entry: None,
            savesync: Box::default(),
            wifi_ssid: String::new(),
            wifi_hidden: false,
            access_ip: String::new(),
            host: String::new(),
            usb_busy: false,
            usb_internal: false,
            internal_wifi_available: false,
            usb: network::Usb::default(),
            scrape: Scrape::default(),
            cheevos: cheevos::Cheevos::default(),
            games: Games::default(),
            storage: storage::Storage::default(),
            store: store::Store::default(),
            screens: store::Store {
                shelf: store::Shelf::Screens,
                ..store::Store::default()
            },
            modules: modules::Modules::default(),
            slides: BTreeMap::new(),
            appearance_saved: Appearance::default(),
            base_theme: Theme::builtin(),
            base_dir: None,
            applied: None,
            custom: Custom::default(),
            mangohud_supported: false,
            vulkan_supported: false,
            libmali_next: false,
            rumble_supported: false,
            turbo_supported: false,
            minimal: false,
            leds_supported: false,
            power_leds: resume::LedCaps::default(),
            battery: battery::BatteryReset::default(),
            npu_systems: Vec::new(),
            output_scale: None,
            compat_supported: false,
            remote_supported: false,
            mangohud_saved: Default::default(),
            clock_draft: None,
            capture: None,
            custom_kept: Custom::default(),
            custom_target: Id::Accent,
            kept_colours: BTreeMap::new(),
            held: 0,
            updates: updates::Updates::default(),
            raimport: raimport::RaImport::default(),
            roms: roms::Roms::default(),
            adapters: None,
            usb_details: false,
            convert: None,
            converting: false,
            diag: diag::Diag::default(),
            launcher: launcher::LauncherPage::default(),
            compat: compat::CompatPage::default(),
            remote: remote::Remote::default(),
            refresh: refresh::Refresh::default(),
            reports: reports::Reports::default(),
            bios: bios::Bios::default(),
            shortcuts: shortcuts::Shortcuts::default(),
            joypad: joypad::Joypad::default(),
        }
    }
}
impl Settings {
    pub fn display_value(&self, id: Id, catalog: &crate::i18n::I18n) -> String {
        match id {
            Id::DateTime => return self.datetime_now(catalog),
            Id::DateDay | Id::DateMonth | Id::DateYear | Id::DateHour | Id::DateMinute => {
                return self.datetime_field(id, catalog)
            }
            Id::DateApply => return String::new(),
            _ => {}
        }
        if let Some(text) = self.network_link(id, catalog) {
            return if text.is_empty() {
                "›".into()
            } else {
                format!("{text} ›")
            };
        }
        if id.roms() {
            return information::value(catalog, &self.roms_value(id));
        }
        if id == Id::BatteryReset {
            return "›".into();
        }
        if id.remote() {
            return match id {
                Id::RemoteLink | Id::RemoteStart => "›".into(),
                Id::RemoteNetwork => {
                    let value = information::value(catalog, &self.remote_value(id));
                    format!("{value} ›")
                }
                _ => String::new(),
            };
        }
        // The theme by the name it gives itself ("Grafite"), not its folder.
        // The Clássico has none: the version alone (launcher_value).
        if id == Id::LauncherVersion && self.launcher.busy != Some(id) && !self.minimal {
            if let Some(facts) = &self.launcher.facts {
                let theme = self.choice_text(Id::Theme, self.value(Id::Theme), catalog);
                return format!("{} · {theme}", facts.version_text());
            }
        }
        if launcher::IDS.contains(&id) && id != Id::ShowEmpty && id != Id::OpenAt {
            let value = information::value(catalog, &self.launcher_value(id));
            // An action with something to act on reads as one (Config-launcher).
            return if self.launcher_arrow(id) {
                format!("{value} ›")
            } else {
                value
            };
        }
        if id.compat() && !matches!(id, Id::Compat | Id::CompatTerminal) {
            let value = information::value(catalog, &self.compat_value(id));
            return if self.compat_arrow(id) {
                format!("{value} ›")
            } else {
                value
            };
        }
        if matches!(
            id,
            Id::Crashes | Id::ReportNow | Id::ReportLast | Id::ReportSend | Id::DiagLink
        ) {
            let now = std::time::SystemTime::now();
            return information::value(catalog, &self.diag_value(id, now));
        }
        if matches!(
            id,
            Id::ReportsLink
                | Id::ReportsQueue
                | Id::ReportsToday
                | Id::ConsoleId
                | Id::ReportsLatest
                | Id::ReportsView
        ) {
            return information::value(catalog, &self.reports_value(id));
        }
        if savesync::IDS.contains(&id) && !matches!(id, Id::SaveSyncAddress | Id::SaveSyncUser) {
            return information::value(catalog, &self.savesync_value(id));
        }
        self.choice_text(id, self.chosen(id), catalog)
    }
    /// The Network hub's links: what each page holds now, before its "›".
    fn network_link(&self, id: Id, catalog: &crate::i18n::I18n) -> Option<String> {
        Some(match id {
            Id::WifiLink
                if self.value(Id::WifiSwitch) != "1"
                    || (self.internal_wifi_available
                        && self.value(Id::InternalWifi) == "0"
                        && self.access_ip.is_empty()
                        && self.networks.is_empty()) =>
            {
                catalog.text("settings.off")
            }
            Id::WifiLink => match self.networks.iter().find(|n| n.connected) {
                Some(network) => network.ssid.clone(),
                None if !self.access_ip.is_empty() => catalog.text("settings.connected"),
                None => catalog.text("settings.disconnected"),
            },
            Id::BluetoothLink if self.value(Id::BtSwitch) != "1" => catalog.text("settings.off"),
            Id::BluetoothLink => match self.bt.iter().filter(|d| d.connected).count() {
                0 => catalog.text("settings.on"),
                n => catalog.plural(
                    "settings.bt_connected_count",
                    n as f64,
                    &[("count", &n.to_string())],
                ),
            },
            Id::UsbAdaptersLink | Id::InfoLink => String::new(),
            _ => return None,
        })
    }
    /// How `value` reads on `id`'s row, whether it is chosen or not.
    pub fn choice_text(&self, id: Id, value: &str, catalog: &crate::i18n::I18n) -> String {
        if let Some(label) = self.labels.get(&(id, value.to_owned())) {
            return label.clone();
        }
        let key = match (id, value) {
            (Id::Update, version) => {
                let count = self.updates.count();
                return match &self.updates.report {
                    Some(_) if count > 0 => information::value(
                        catalog,
                        &format!("updates.row_pending|version={version}|count={count}"),
                    ),
                    Some(_) => catalog.format("updates.row_current", &[("version", version)]),
                    None => version.into(),
                };
            }
            (Id::UpdateInstall | Id::UpdateCheck, _) => return "›".into(),
            (Id::UpdateCard, _) => {
                return self
                    .updates
                    .card
                    .as_ref()
                    .map(|c| c.id.clone())
                    .unwrap_or_default();
            }
            (Id::UpdateChannel, _) => "updates.stable",
            (Id::RefreshRate, rate) => return self.refresh_text(rate, catalog),
            // Product names, the same in every language.
            (Id::Gpu, "libmali") if self.libmali_next => return "LibMali Next".into(),
            (Id::Gpu, "libmali") => return "LibMali".into(),
            (Id::Gpu, "panfrost") => return "Mesa Panfrost".into(),
            (Id::Language, "en_US") => "settings.lang_en",
            (Id::Language, "pt_BR") => "settings.lang_pt",
            (Id::Language, "es_ES") => "settings.lang_es",
            (Id::Language, "ru_RU") => "settings.lang_ru",
            (Id::Language, "de_DE") => "settings.lang_de",
            (Id::Language, "zh_CN") => "settings.lang_zh",
            (Id::Idle | Id::IdleGame, "0") => "settings.never",
            (Id::Idle | Id::IdleGame, v) => {
                return catalog.format("settings.minutes", &[("count", v)])
            }
            (Id::IdleAfter | Id::IdleBrightness | Id::IdleBackground, v) => {
                return idlescreen::value(catalog, id, v)
            }
            (
                Id::ResumeBoot
                | Id::ResumeWait
                | Id::SwitcherKey
                | Id::SwitcherCount
                | Id::ResumeStandalone
                | Id::BatteryCritical
                | Id::BatteryLow
                | Id::ShutdownDelay
                | Id::PowerLedColor,
                v,
            ) => return resume::value(catalog, id, v),
            (
                Id::GameWifi
                | Id::GameBluetooth
                | Id::GameSharing
                | Id::GameSsh
                | Id::MemoryZram
                | Id::MemoryRamPlus,
                v,
            ) => return ingame::value(catalog, id, v),
            (Id::Suspend, "off") => "settings.off",
            (Id::Suspend, "default") => "menu.default",
            (Id::Suspend, "mem") => "settings.suspend_mem",
            (Id::Suspend, "freeze") => "settings.suspend_freeze",
            (Id::Suspend, "standby") => "settings.suspend_standby",
            (Id::Theme, folder) => {
                let named = self.theme_names.get(folder).cloned().or_else(|| {
                    (folder == Id::Theme.default_value()).then(|| Theme::builtin().name)
                });
                return named
                    .as_ref()
                    .and_then(|n| n.get(catalog.language()))
                    .unwrap_or(folder)
                    .to_owned();
            }
            (Id::ThemeOption(n), choice) => return self.choice_name(n, choice, catalog.language()),
            (Id::View, view) => {
                let views = self.base_theme.views();
                let (id, names) = views.iter().find(|(id, _)| id == view).unwrap_or(&views[0]);
                return names.get(catalog.language()).unwrap_or(id).to_owned();
            }
            (Id::Background, "") => "appearance.bg_theme",
            (Id::Background, "black") => "appearance.bg_black",
            (Id::Background, "slate") => "appearance.bg_slate",
            (Id::Font, "") if self.value(Id::Theme) == "default" => "appearance.font_inter",
            (Id::Font, "") => "appearance.font_theme",
            (Id::Font, "mono") => return "JetBrains Mono".into(),
            (Id::Font, "system") => "appearance.font_system",
            (Id::TextSize, "small") => "appearance.text_small",
            (Id::TextSize, "normal") => "appearance.text_normal",
            (Id::TextSize, "large") => "appearance.text_large",
            (
                Id::FontWeight
                | Id::ArtWidth
                | Id::ArtRadius
                | Id::TextColor
                | Id::SelectedTextColor
                | Id::SecondaryColor,
                "",
            ) => "appearance.from_theme",
            (Id::TextColor | Id::SelectedTextColor | Id::SecondaryColor, v) => return v.into(),
            (Id::Background, v) if v.starts_with('#') => return v.into(),
            (Id::FontWeight, _) => "appearance.weight_bold",
            (Id::ArtWidth, v) => return format!("{v}%"),
            (Id::ArtRadius, v) => return format!("{v} px"),
            (Id::SwitcherCurtain, "") => "appearance.curtain_off",
            (Id::SwitcherCurtain, v) => return format!("{v}%"),
            (Id::Animations, v) => match crate::motion::Motion::parse(v) {
                crate::motion::Motion::On => "appearance.anim_on",
                crate::motion::Motion::Reduced => "appearance.anim_reduced",
                crate::motion::Motion::Off => "appearance.anim_off",
            },
            (Id::Restore | Id::Accent | Id::ButtonsRestore | Id::RaHotkeys | Id::RumbleTest, _) => {
                return String::new()
            }
            (Id::Bind(n), _) => return self.bindings()[usize::from(n)].name().into(),
            (Id::HotkeyModifier, key) => return hotkeys::key_name(key).into(),
            (Id::Hotkey(n), _) if self.value(Id::HotkeyOn(n)) == "0" => "settings.off",
            (Id::Hotkey(n), _) => return self.hotkey_pads(usize::from(n)).join(" + "),
            (Id::OpenAt, "system") => "launcher.open_system",
            (Id::OpenAt, "game") => "launcher.open_game",
            (Id::OpenAt, _) => "launcher.open_first",
            (Id::ScraperAccount, _) if !self.scrape.user.is_empty() => "settings.sign_out",
            (Id::ScraperAccount | Id::CheevosAccount, _) => "settings.sign_in",
            (Id::CheevosSound, "none") => "settings.cheevos_no_sound",
            (Id::CheevosLogout | Id::CheevosWebKey | Id::CheevosWebKeyRemove, _) => {
                return String::new()
            }
            (Id::ScraperStart, _) if self.scrape.running => "settings.cancel_scraping",
            (Id::ScraperStart, _) => return String::new(),
            (Id::GameSystem, name) => {
                let system = self.games.systems.iter().find(|s| s.name == name);
                return system.map_or(name, |s| s.fullname.as_str()).to_owned();
            }
            (Id::RaConfig | Id::RaOverrides | Id::RaShaders, _) => {
                return raimport::joined(catalog, &self.raimport_refs(id))
            }
            (Id::Ratio | Id::Filter | Id::StateSlot, "") => "settings.retroarch_default",
            (Id::Ratio, "core") => "settings.ratio_auto",
            (Id::Ratio, "squarepixel") => "settings.ratio_square",
            (Id::Ratio, "full") => "settings.ratio_full",
            (Id::Ratio, v) => return v.replace('/', ":"),
            (Id::Filter, "0") => "settings.filter_none",
            (Id::Filter, _) => "settings.filter_smooth",
            (Id::StateSlot, "1") => "settings.slot_auto",
            (Id::StateSlot, _) => "settings.slot_fixed",
            (
                Id::NetplayLink
                | Id::ScraperLink
                | Id::Backup
                | Id::RestoreBackup
                | Id::FactoryReset
                | Id::MangohudLink
                | Id::LauncherLink
                | Id::HotkeysLink
                | Id::ThemeStore
                | Id::ThemeOptionsLink
                | Id::ModulesLink
                | Id::ModuleStoreLink
                | Id::RaImportLink
                | Id::RaPreview
                | Id::RaRun
                | Id::BiosLink
                | Id::ResumeLink
                | Id::PowerLink
                | Id::InGameLink
                | Id::PerformanceLink
                | Id::ImageLink
                | Id::ImageRestore
                | Id::PadTestLink
                | Id::RumbleLink
                | Id::LedsLink
                | Id::ShortcutsLink
                | Id::IdleScreenLink
                | Id::ToastsLink
                | Id::ClassicLink,
                _,
            ) => return "›".into(),
            (Id::BootScreen, _) => {
                let name = self.screens.active_name.get(catalog.language());
                return format!("{}  ›", name.unwrap_or("ArcherOS"));
            }
            (Id::ColorTemp, "6500") => "image.neutral",
            (Id::ColorTemp, v) => return format!("{v} K"),
            (Id::Gamma, v) => return v.to_owned(),
            // 50 is the panel as it is: 100%.
            (Id::Saturation, v) => {
                return v
                    .parse::<u32>()
                    .map_or_else(|_| v.to_owned(), |n| format!("{}%", n * 2))
            }
            (Id::LedsMode, "off") => "settings.off",
            (Id::LedsMode | Id::LedsColor, v) => return hardware::label(catalog, v),
            (Id::ToastsPosition, "left") => "settings.toasts_left",
            (Id::ToastsPosition, _) => "settings.toasts_right",
            (Id::ToastsDuration, v) => return catalog.format("resume.seconds", &[("count", v)]),
            (Id::SecondCard | Id::UsbDrive(_), _) => "settings.eject_link",
            (Id::ModuleEntry(_), _) => return String::new(),
            (Id::ModuleRow(_) | Id::ModuleItem(..), _) => {
                return self.module_value(id, catalog).unwrap_or_default()
            }
            (Id::StorageCard | Id::UnifiedCard, _) => return String::new(),
            (Id::RootPassword, _) => "settings.change_link",
            (Id::KeyboardVariant | Id::MangohudGame, "") => "menu.default",
            (Id::MangohudGame, "1") => "settings.on",
            (Id::MangohudGame, _) => "settings.off",
            (Id::GraphicsBackend, "opengl") => return "GLES".into(),
            (Id::GraphicsBackend, "vulkan") => return "Vulkan".into(),
            (Id::GraphicsBackend, _) => "settings.renderer_default",
            (Id::NpuUpscale, v) => npu_label(v),
            (Id::OutputScale, v) => output_scale_label(v),
            (
                Id::MangohudLayout
                | Id::MangohudItems
                | Id::MangohudPosition
                | Id::MangohudSize
                | Id::MangohudAlpha
                | Id::MangohudFps,
                _,
            ) => return self.mangohud_value(id, catalog),
            (Id::ScraperSystems, "") => "settings.all",
            (Id::ClockFormat, "24") => "settings.clock_24",
            (Id::ClockFormat, "12") => "settings.clock_12",
            (Id::UsbMode, "disabled") => "settings.off",
            (Id::UsbMode, "network") if self.value(Id::UsbCompat) == "1" => {
                "settings.usb_network_rndis"
            }
            (Id::UsbMode, "network") => "settings.usb_network",
            (Id::UsbMode, "internet") => "settings.usb_internet",
            (Id::UsbMode, "file_transfer") => "settings.usb_files",
            (Id::UsbAddress, _) if self.usb.address.is_empty() => return "—".into(),
            (Id::UsbAddress, _) => return self.usb.address.clone(),
            (Id::UsbState, _) if self.usb.wifi_held => "settings.usb_wifi_off",
            (Id::UsbState, _) => return String::new(),
            (Id::Relay, "none") => "settings.off",
            (Id::NetplayEnabled | Id::Adhoc, "0") => "settings.off",
            (Id::NetplayEnabled | Id::Adhoc, "1") => "settings.on",
            (Id::Relay, "nyc") => "settings.relay_nyc",
            (Id::Relay, "madrid") => "settings.relay_madrid",
            (Id::Relay, "montreal") => "settings.relay_montreal",
            (Id::Relay, "saopaulo") => "settings.relay_saopaulo",
            (Id::Relay, "custom") => "settings.relay_custom",
            (Id::ScraperSource, _) => return "ScreenScraper".into(),
            (Id::ClassicPalette, "verde") => "mini.palette_verde",
            (Id::ClassicPalette, "cinza") => "mini.palette_cinza",
            (Id::ClassicPalette, "ambar") => "mini.palette_ambar",
            (Id::ClassicPalette, "contraste") => "mini.palette_contraste",
            (Id::ClassicGamesView, "list") => "mini.view_list",
            (Id::LauncherUi, "minimal") => "mini.name",
            (Id::LauncherUi, _) => "mini.ui_full",
            (Id::ClassicGamesView, "shelf") => "mini.view_shelf",
            (Id::ClassicGamesView | Id::ClassicSystemsView, "carousel") => "mini.view_carousel",
            (Id::ClassicSystemsView, _) => "mini.view_list",
            (Id::ScraperMedia, _) => "settings.choose_link",
            (
                Id::Nickname
                | Id::NetplayHost
                | Id::CustomServer
                | Id::SaveSyncAddress
                | Id::SaveSyncUser,
                "",
            ) => "settings.define",
            (_, "") => "settings.unavailable",
            _ => return value.into(),
        };
        catalog.text(key)
    }
    /// Subtitle text, or a `key|name=value` catalog reference.
    pub fn subtitle(&self, row: &Row) -> Option<String> {
        if row.id.roms() {
            return self
                .roms_subtitle(row.id)
                .or_else(|| row.subtitle.map(Into::into))
                .filter(|s| !s.is_empty());
        }
        if savesync::IDS.contains(&row.id) {
            return self.savesync_subtitle(row).filter(|s| !s.is_empty());
        }
        if row.id.compat() {
            return self.compat_subtitle(row).filter(|s| !s.is_empty());
        }
        let ip = &self.access_ip;
        Some(match row.id {
            // The Clássico has no theme to name.
            // with the whole version, which its narrow row may cut.
            Id::LauncherVersion if self.minimal => match &self.launcher.facts {
                Some(facts) => format!("mini.version_detail|version={}", facts.version_text()),
                None => "mini.version_detail|version=".into(),
            },
            Id::Ssh if !ip.is_empty() => format!("settings.ssh_at|ip={ip}"),
            Id::Http if !ip.is_empty() => format!("settings.http_at|ip={ip}"),
            // Each console has its own name: the share is \\<host>, never \\archr.
            Id::Samba if !self.host.is_empty() => format!("settings.samba_at|host={}", self.host),
            Id::UsbMode if self.usb_internal => "settings.usb_internal_wifi".into(),
            Id::UsbMode if self.usb_busy => "settings.usb_in_use".into(),
            // A lease from the PC, or the console's own fixed address.
            Id::UsbAddress
                if self.value(Id::UsbMode) == "internet"
                    && matches!(self.usb.link.as_str(), "online" | "local") =>
            {
                "settings.usb_address_dhcp".into()
            }
            Id::UsbAddress => "settings.usb_address_fixed".into(),
            Id::UsbState => match self.usb.link.as_str() {
                "dhcp" => "settings.usb_link_dhcp",
                "online" => "settings.usb_link_online",
                "local" => "settings.usb_link_local",
                "fallback" => "settings.usb_link_fallback",
                _ => "settings.usb_link_waiting",
            }
            .into(),
            Id::ScraperAccount if self.scrape.verifying => "settings.verifying".into(),
            Id::CheevosAccount | Id::CheevosWebKey if self.cheevos.verifying => {
                "settings.verifying".into()
            }
            Id::CheevosOffline if self.value(Id::CheevosHardcore) == "1" => {
                "settings.ra_casual".into()
            }
            Id::CheevosAccount if self.cheevos.expired => "settings.cheevos_expired".into(),
            Id::CheevosWebKey if !self.cheevos.web_key => "settings.cheevos_web_key_missing".into(),
            Id::CheevosWebKey if self.cheevos.key_refused => {
                "settings.cheevos_web_key_refused".into()
            }
            Id::CheevosWebKey => "settings.cheevos_web_key_saved".into(),
            Id::ScraperAccount if self.scrape.user.is_empty() => "settings.not_signed_in".into(),
            Id::ScraperAccount if self.scrape.threads > 0 => format!(
                "settings.account_threads|user={}|count={}",
                self.scrape.user, self.scrape.threads
            ),
            Id::ScraperAccount => self.scrape.user.clone(),
            Id::UnifiedCard => self.storage.unified.as_ref()?.detail.clone(),
            Id::StorageCard => self.storage.card.as_ref()?.detail.clone(),
            Id::SecondCard => self.storage.second.as_ref()?.detail.clone(),
            Id::UsbDrive(_) => self.usb_drive(row.id)?.card.detail.clone(),
            Id::UpdateInstall => self.updates.install_note()?.into(),
            Id::UpdateCard => self.card_subtitle()?.into(),
            Id::Mangohud if !self.mangohud_supported => "settings.mangohud_unsupported".into(),
            Id::GraphicsBackend if !self.vulkan_supported => "settings.renderer_unsupported".into(),
            Id::RestoreBackup => self
                .storage
                .backup
                .clone()
                .unwrap_or_else(|| "settings.restore_none".into()),
            // Catalog arguments are split on '|', which a password cannot hold.
            Id::RootPassword => format!(
                "settings.root_shown|password={}",
                self.storage.password.replace('|', "")
            ),
            Id::ModuleRow(_) | Id::ModuleItem(..) => self.module_subtitle(row.id)?,
            Id::ReportNow | Id::ReportLast | Id::ReportSend => self
                .diag_subtitle(row.id)
                .or(row.subtitle.map(Into::into))?,
            Id::ReportsLatest => self.reports_last()?.detail(),
            _ => row.subtitle?.into(),
        })
    }
    /// Row title text, or a catalog reference.
    pub fn label(&self, row: &Row) -> String {
        let card = match row.id {
            Id::UnifiedCard => &self.storage.unified,
            Id::StorageCard => &self.storage.card,
            Id::SecondCard => &self.storage.second,
            Id::UsbDrive(_) => {
                return self
                    .usb_drive(row.id)
                    .map_or_else(|| row.label.into(), |d| d.card.name.clone())
            }
            Id::ModuleEntry(_) | Id::ModuleRow(_) | Id::ModuleItem(..) => {
                return self.module_label(row.id).unwrap_or_default()
            }
            id if id.roms() => return self.roms_label(id).unwrap_or(row.label).into(),
            Id::CompatPort(_) => return self.compat_label(row.id).unwrap_or_default(),
            Id::CompatDownload if self.compat_downloading() => {
                return self.compat_download_label().unwrap_or(row.label).into()
            }
            Id::ReportsLatest => {
                return self
                    .reports_last()
                    .map(|last| last.title())
                    .unwrap_or_default()
            }
            Id::ThemeOption(n) => return self.option_name(n).unwrap_or_default(),
            _ => &None,
        };
        card.as_ref()
            .map_or_else(|| row.label.into(), |card| card.name.clone())
    }
    /// The root's categories: Appearance is not the Clássico's.
    pub fn categories(&self) -> Vec<(Page, &'static str, Glyph)> {
        CATEGORIES
            .iter()
            .filter(|(page, ..)| !(self.minimal && *page == Page::Appearance))
            .copied()
            .collect()
    }
    pub fn visible_rows(&self) -> Vec<Row> {
        let rows = self.page_rows();
        if !self.minimal {
            return rows;
        }
        let mut rows: Vec<Row> = rows
            .into_iter()
            .filter(|row| !row.id.personalization())
            .collect();
        if self.page() == Page::System {
            rows.splice(
                0..0,
                [
                    described(Id::ClassicLink, "mini.classic", "mini.classic_detail")
                        .kind(Kind::Action),
                    described(Id::ToastsLink, "settings.toasts", "mini.toasts_detail")
                        .kind(Kind::Action),
                ],
            );
        }
        rows
    }
    fn page_rows(&self) -> Vec<Row> {
        if matches!(self.page(), Page::Modules | Page::Module(..)) {
            return self.module_rows();
        }
        if self.page() == Page::Shortcuts {
            return self.shortcut_rows();
        }
        if self.page() == Page::Compat {
            return self.compat_rows();
        }
        if self.page() == Page::RemoteSupport {
            return self.remote_rows().to_vec();
        }
        self.page()
            .rows()
            .iter()
            .filter(|row| match row.id {
                Id::InternalWifi => self.internal_wifi_available,
                Id::RefreshRate => !self.refresh.rates.all.is_empty(),
                Id::NetplayHost
                | Id::NetplayPort
                | Id::Relay
                | Id::CustomServer
                | Id::OnlyRelay
                | Id::MissingGames
                    if self.value(Id::Adhoc) == "1" =>
                {
                    false
                }
                Id::CustomServer => self.value(Id::Relay) == "custom",
                Id::UsbCompat | Id::UsbAddress | Id::UsbState => self.usb_network(),
                Id::SecondCard => self.storage.second.is_some(),
                Id::UsbDrive(_) => self.usb_drive(row.id).is_some(),
                Id::ArtWidth | Id::ArtRadius => self.value(Id::GameArt) == "1",
                Id::UnifiedCard => self.storage.unified.is_some(),
                Id::UpdateCard => self.updates.card.is_some(),
                Id::RomsLink => self.storage.roms.shown(),
                Id::ReportLast | Id::ReportSend => self.diag_visible(row.id),
                Id::ConsoleId | Id::ReportsLatest | Id::ReportsView => self.reports_visible(row.id),
                id if id.roms() => self.roms_visible(id),
                id if Games::ROWS.contains(&id) => self.games.shows(id, self),
                id @ (Id::CheevosAccount
                | Id::CheevosWebKey
                | Id::CheevosWebKeyRemove
                | Id::CheevosRetry
                | Id::CheevosLogout) => self.cheevos_visible(id),
                id if savesync::IDS.contains(&id) => self.savesync_visible(id),
                Id::ThemeOption(n) => self.option_shown(n),
                Id::ThemeOptionsLink => self.base_theme.options().len() > pages::OPTION_ROWS,
                Id::RumbleLink => self.rumble_supported,
                Id::Turbo => self.turbo_supported,
                Id::LedsLink => self.leds_supported,
                Id::PowerLed => self.power_leds.power,
                Id::PowerLedColor => self.power_leds.color,
                Id::BatteryLed => self.power_leds.blink,
                Id::CompatLink => self.compat_supported,
                Id::RemoteLink => self.remote_supported,
                Id::BatteryReset => self.battery_visible(),
                _ => true,
            })
            .copied()
            .collect()
    }
    /// A network USB function is chosen: its compatibility, address and
    /// state rows show.
    pub fn usb_network(&self) -> bool {
        matches!(self.value(Id::UsbMode), "network" | "internet")
    }
    /// Rows with at most one choice show their value and accept no input
    /// (one audio sink: the jack switches speaker and headphones itself).
    pub fn fixed(&self, id: Id) -> bool {
        match id {
            Id::Audio | Id::Emulator | Id::Core | Id::CheevosSound => self
                .options
                .get(&id)
                .is_none_or(|choices| choices.len() <= 1),
            Id::StorageCard | Id::UnifiedCard | Id::UsbAddress | Id::UsbState => true,
            Id::RomsNow | Id::RomsCard | Id::RomsPower | Id::RomsLeft => true,
            Id::Crashes | Id::ReportLast => true,
            Id::LauncherVersion => true,
            id if id.compat() => self.compat_fixed(id),
            Id::ReportsQueue | Id::ReportsToday | Id::ConsoleId | Id::ReportsLatest => true,
            Id::ModuleRow(_) | Id::ModuleItem(..) => self.module_fixed(id),
            _ => false,
        }
    }
    /// Disabled rows are drawn muted and accept no input.
    pub fn disabled(&self, id: Id) -> bool {
        match id {
            id if launcher::IDS.contains(&id) => self.launcher_disabled(id),
            id if id.compat() => self.compat_disabled(id),
            Id::ReportNow => self.diag.running,
            Id::ReportSend => self.diag_send_disabled(),
            Id::UpdateInstall => self.updates.count() == 0 || self.updates.checking,
            Id::UpdateCheck => self.updates.checking,
            Id::UpdateCard => self.updates.card_disabled(),
            Id::RestoreBackup => self.storage.backup.is_none(),
            Id::RomsMove | Id::RomsNames => self.roms_disabled(id),
            Id::ButtonsRestore => self.default_bindings(),
            Id::RumbleStrength | Id::RumbleTest => self.value(Id::Rumble) != "1",
            Id::LedsColor => !hardware::coloured(self.value(Id::LedsMode)),
            // The blink follows the low battery warning's level.
            Id::BatteryLed => self.value(Id::BatteryLow) == "0",
            // With the toasts off, only their switch still means something.
            Id::ToastsPosition
            | Id::ToastsDuration
            | Id::ToastsUpdates
            | Id::ToastsNetwork
            | Id::ToastsStorage
            | Id::ToastsErrors => self.value(Id::Toasts) != "1",
            Id::MangohudGame
            | Id::Mangohud
            | Id::MangohudShow
            | Id::MangohudLayout
            | Id::MangohudItems
            | Id::MangohudPosition
            | Id::MangohudSize
            | Id::MangohudAlpha
            | Id::MangohudFps => !self.mangohud_supported,
            // Without panfrost every choice runs GLES: nothing to pick.
            Id::GraphicsBackend => !self.vulkan_supported,
            Id::CheevosOffline => self.cheevos.verifying || self.value(Id::CheevosHardcore) == "1",
            Id::CheevosRetry => self.cheevos.verifying || self.cheevos.retrying,
            Id::Cheevos
            | Id::CheevosAccount
            | Id::CheevosHardcore
            | Id::CheevosVerbose
            | Id::CheevosEncore
            | Id::CheevosRichPresence
            | Id::CheevosScreenshot
            | Id::CheevosSound
            | Id::CheevosWebKey
            | Id::CheevosWebKeyRemove
            | Id::CheevosLogout => self.cheevos.verifying,
            // Choices are kept for when the service is reachable; only what
            // talks to ScreenScraper needs the build's developer key.
            Id::ScraperSource
            | Id::ScraperSystems
            | Id::ScraperMedia
            | Id::MediaKind(_)
            | Id::ScraperMissing => {
                self.scrape.verifying || self.scrape.starting || self.scrape.running
            }
            Id::ScraperAccount | Id::ScraperStart => {
                !self.scrape.available
                    || self.scrape.verifying
                    || self.scrape.starting
                    || (self.scrape.running && id != Id::ScraperStart)
            }
            _ => false,
        }
    }
    pub fn hints(&self) -> &'static [(HintButton, &'static str)] {
        use HintButton::{Key, Pair};
        const BACK: &[(HintButton, &str)] = &[(Key('B'), "hint.back")];
        if self.connecting.is_some()
            || self.storage.working.is_some()
            || self.convert.is_some()
            || self.converting
        {
            return &[];
        }
        if let Some(hints) = self.refresh_hints() {
            return hints;
        }
        if let Some(confirm) = &self.storage.confirm {
            return confirm.dialog().2;
        }
        if self.confirm_forget.is_some() {
            return &[(Key('A'), "settings.forget"), (Key('B'), "hint.cancel")];
        }
        if self.diag.confirm_send {
            return diag::SEND_HINTS;
        }
        if self.launcher.confirm.is_some() {
            return launcher::CONFIRM_HINTS;
        }
        if self.compat.confirm {
            return compat::CONFIRM_HINTS;
        }
        if self.page() == Page::RemoteSupport {
            return self.remote_hints();
        }
        if self.page() == Page::Compat
            && self.compat_downloading()
            && !self.compat.cancelling
            && self
                .visible_rows()
                .get(self.cursor)
                .is_some_and(|r| r.id == Id::CompatDownload)
        {
            return compat::DOWNLOAD_HINTS;
        }
        if let Some(hints) = self.modules_hints() {
            return hints;
        }
        if let Some(picker) = &self.picker {
            return picker.hints();
        }
        match self.page() {
            Page::Updates | Page::UpdatePackages => self.updates_hints(),
            Page::RaImport | Page::RaImportList => self.raimport_hints(),
            Page::RomsList => BACK,
            Page::ReportText | Page::LauncherLog => {
                &[(Key('↕'), "details.scroll"), (Key('B'), "hint.back")]
            }
            Page::UsbAdapters => self.usb_hints(),
            Page::Bios => self.bios_hints(),
            Page::Image => &[(Key('A'), "image.save"), (Key('B'), "image.undo")],
            Page::IdleScreen => &[
                (Key('Y'), "idle.preview"),
                (Pair('‹', '›'), "hint.adjust"),
                (Key('B'), "hint.back"),
            ],
            Page::SaveSync => &[(Key('A'), "savesync.change"), (Key('B'), "hint.back")],
            Page::SaveSyncTarget => &[
                (Key('A'), "savesync.edit"),
                (Key('Y'), "savesync.test_short"),
                (Key('B'), "hint.back"),
            ],
            Page::SaveSyncConflict => &[
                (Key('A'), "savesync.keep_this"),
                (Key('X'), "savesync.use_pc"),
                (Key('B'), "savesync.later"),
            ],
            Page::Shortcuts => self.shortcuts_hints(),
            Page::PadTest | Page::PadCalibrate => self.joypad_hints(),
            Page::Root => &[
                (Key('A'), "hint.open"),
                (Key('B'), "hint.back"),
                (Key('Y'), "settings.info_short"),
            ],
            Page::Launcher | Page::System if self.launcher_verb().is_some() => {
                self.launcher_hints()
            }
            Page::Info => &[(Key('A'), "settings.details"), (Key('B'), "hint.back")],
            Page::MangohudItems => &[(Key('A'), "mangohud.mark"), (Key('B'), "hint.back")],
            Page::Store | Page::StoreTheme | Page::Screens | Page::Screen => self.store_hints(),
            Page::Controls | Page::LauncherControls | Page::Hotkeys => self.controls_hints(),
            Page::ScraperMedia if !self.disabled(Id::ScraperMedia) => {
                &[(Key('A'), "settings.mark"), (Key('B'), "hint.back")]
            }
            Page::InfoDetail(_) => &[
                (Pair('L', 'R'), "settings.previous_next"),
                (Key('B'), "hint.back"),
            ],
            Page::AccentColor if self.cursor == custom::ROWS - 1 => {
                &[(Key('A'), "settings.edit"), (Key('B'), "hint.cancel")]
            }
            Page::AccentColor => &[
                (Pair('‹', '›'), "hint.adjust"),
                (Pair('X', 'Y'), "hint.fast"),
                (Key('A'), "hint.use"),
                (Key('B'), "hint.cancel"),
            ],
            Page::Appearance
                if self.visible_rows().get(self.cursor).is_some_and(|r| {
                    (r.id == Id::Accent && self.accent_is_custom())
                        || (Self::is_colour(r.id) && r.id != Id::Accent)
                }) =>
            {
                &[
                    (Pair('L', 'R'), "settings.change"),
                    (Key('A'), "settings.edit"),
                    (Key('B'), "hint.back"),
                ]
            }
            Page::Keyboard
                if self
                    .keyboard
                    .as_ref()
                    .is_some_and(|k| k.mode == crate::keyboard::Mode::Secret) =>
            {
                // Network and account passwords connect; the root password is
                // confirmed; the RetroAchievements password signs in.
                if self.keyboard_target == Some(Id::CheevosPassword) {
                    &[
                        (Key('A'), "settings.type"),
                        (Key('Y'), "settings.delete"),
                        (Key('X'), "settings.show"),
                        (HintButton::Start, "settings.sign_in_short"),
                        (Key('B'), "hint.back"),
                    ]
                } else if matches!(
                    self.keyboard_target,
                    Some(Id::RootPassword | Id::CheevosWebKey)
                ) {
                    &[
                        (Key('A'), "settings.type"),
                        (Key('Y'), "settings.delete"),
                        (Key('X'), "settings.show"),
                        (HintButton::Start, "hint.confirm"),
                        (Key('B'), "hint.back"),
                    ]
                } else {
                    &[
                        (Key('A'), "settings.type"),
                        (Key('Y'), "settings.delete"),
                        (Key('X'), "settings.show"),
                        (HintButton::Start, "settings.connect"),
                        (Key('B'), "hint.back"),
                    ]
                }
            }
            Page::Keyboard => &[
                (Key('A'), "settings.type"),
                (Key('Y'), "settings.delete"),
                (HintButton::Start, "hint.confirm"),
                (Key('B'), "hint.back"),
            ],
            Page::Bluetooth => match self.bt_device() {
                Some(device) => match (device.paired, device.connected) {
                    (true, true) => &[
                        (Key('A'), "settings.disconnect"),
                        (Key('X'), "settings.forget"),
                        (Key('Y'), "settings.refresh"),
                        (Key('B'), "hint.back"),
                    ],
                    (true, false) => &[
                        (Key('A'), "settings.connect"),
                        (Key('X'), "settings.forget"),
                        (Key('Y'), "settings.refresh"),
                        (Key('B'), "hint.back"),
                    ],
                    _ => &[
                        (Key('A'), "settings.bt_pair"),
                        (Key('Y'), "settings.refresh"),
                        (Key('B'), "hint.back"),
                    ],
                },
                None if self.value(Id::BtSwitch) == "1" => &[
                    (Pair('L', 'R'), "settings.change"),
                    (Key('Y'), "settings.refresh"),
                    (Key('B'), "hint.back"),
                ],
                None => &[(Pair('L', 'R'), "settings.change"), (Key('B'), "hint.back")],
            },
            Page::Wifi => match self.wifi_network() {
                Some(network) if network.known || network.connected => &[
                    (Key('A'), "settings.connect"),
                    (Key('X'), "settings.forget"),
                    (Key('Y'), "settings.refresh"),
                    (Key('B'), "hint.back"),
                ],
                Some(_) => &[
                    (Key('A'), "settings.connect"),
                    (Key('Y'), "settings.refresh"),
                    (Key('B'), "hint.back"),
                ],
                None if self.cursor > 0 => &[
                    (Key('A'), "hint.open"),
                    (Key('Y'), "settings.refresh"),
                    (Key('B'), "hint.back"),
                ],
                None => &[
                    (Pair('L', 'R'), "settings.change"),
                    (Key('Y'), "settings.refresh"),
                    (Key('B'), "hint.back"),
                ],
            },
            _ => match self.visible_rows().get(self.cursor) {
                Some(row) if self.disabled(row.id) || self.fixed(row.id) => BACK,
                Some(row) => match row.kind {
                    // System's rows open pages (Suporte-sistema), as the
                    // Network hub's links do.
                    Kind::Action
                        if self.page() == Page::System
                            || matches!(
                                row.id,
                                Id::WifiLink | Id::BluetoothLink | Id::UsbAdaptersLink
                            ) =>
                    {
                        &[(Key('A'), "hint.open"), (Key('B'), "hint.back")]
                    }
                    // A card or pendrive: A ejects it (m24).
                    Kind::Action if matches!(row.id, Id::SecondCard | Id::UsbDrive(_)) => {
                        &[(Key('A'), "settings.eject"), (Key('B'), "hint.back")]
                    }
                    Kind::Action => &[(Key('A'), "hint.choose"), (Key('B'), "hint.back")],
                    Kind::Toggle if self.page() == Page::Achievements => &[
                        (Key('A'), "settings.change"),
                        (Key('↕'), "player.hint.navigate"),
                        (Key('B'), "hint.back"),
                    ],
                    Kind::Toggle => &[
                        (Pair('L', 'R'), "settings.change"),
                        (Key('A'), "hint.choose"),
                        (Key('B'), "hint.back"),
                    ],
                    _ if Self::text_input(row.id) => {
                        &[(Key('A'), "settings.edit"), (Key('B'), "hint.back")]
                    }
                    kind if Self::list_only(row.id) && self.listable(row.id, kind) => {
                        &[(Key('A'), "settings.list"), (Key('B'), "hint.back")]
                    }
                    kind if self.listable(row.id, kind) => &[
                        (Pair('L', 'R'), "settings.change"),
                        (Key('A'), "settings.list"),
                        (Key('B'), "hint.back"),
                    ],
                    _ => &[(Pair('L', 'R'), "settings.change"), (Key('B'), "hint.back")],
                },
                None => BACK,
            },
        }
    }
    pub fn page(&self) -> Page {
        self.stack.last().expect("root page").0
    }
    /// Where `id` stands among the open page's rows (0 when it is not there).
    pub fn row_of(&self, id: Id) -> usize {
        self.visible_rows()
            .iter()
            .position(|r| r.id == id)
            .unwrap_or(0)
    }
    /// The page below the current one, for breadcrumbs.
    pub fn parent_page(&self) -> Page {
        self.stack
            .len()
            .checked_sub(2)
            .map_or(Page::Root, |n| self.stack[n].0)
    }
    /// The page the keyboard was opened from, as it stood: what a sheet
    /// (`[keyboard] sheet = true`) is drawn over. None off the keyboard.
    pub fn under_keyboard(&self) -> Option<Settings> {
        if self.page() != Page::Keyboard || self.stack.len() < 2 {
            return None;
        }
        let mut behind = self.clone();
        behind.stack.pop();
        behind.cursor = behind.stack.last()?.1;
        behind.keyboard = None;
        behind.keyboard_target = None;
        behind.error = None;
        Some(behind)
    }
    pub fn open(&mut self, page: Page) {
        self.stack.last_mut().expect("root page").1 = self.cursor;
        self.stack.push((page, 0));
        self.cursor = 0;
        // Every visit looks again.
        if page == Page::Power {
            self.battery = battery::BatteryReset::default();
        }
        if matches!(page, Page::Launcher | Page::System) {
            self.launcher.facts = None;
            self.launcher.busy = None;
        }
        if page == Page::Appearance {
            self.appearance_saved = self.appearance();
            if let Some(rgb) = appearance::parse_hex(self.value(Id::Accent)) {
                self.custom = Custom::from_rgb(rgb);
            }
        }
        if page == Page::MangohudItems {
            self.mangohud_saved = self.mangohud_draft();
        }
    }
    /// The host's values just replaced the ones shown: an Appearance page
    /// open under them takes them as what it opened with, so leaving it
    /// saves nothing that did not change.
    pub fn values_loaded(&mut self) {
        if self.stack.iter().any(|(page, _)| *page == Page::Appearance) {
            self.appearance_saved = self.appearance();
        }
    }
    /// Back to the categories, for a page opened from outside Settings.
    fn home(&mut self) {
        self.stack.truncate(1);
        self.entry = None;
    }
    fn back(&mut self) -> Effect {
        if self.stack.len() == 1 {
            return Effect::Close;
        }
        if self.entry == Some(self.stack.len()) {
            // The next opening starts on the categories again.
            self.home();
            self.cursor = self.stack[0].1;
            return Effect::Close;
        }
        self.stack.pop();
        self.cursor = self.stack.last().expect("root page").1;
        Effect::None
    }
    pub fn value(&self, id: Id) -> &str {
        if let Id::ThemeOption(n) = id {
            return self.theme_option(n).map_or("", |(_, choice)| choice);
        }
        if id == Id::RefreshRate {
            return &self.refresh.rates.now;
        }
        self.values
            .get(&id)
            .map_or(id.default_value(), String::as_str)
    }
    pub fn fail(&mut self, id: Option<Id>, error: String) {
        self.error = Some((id, error));
        self.brief = false;
        self.error_seq += 1;
    }
    /// The failure the banner shows, in words: a toast says it when the
    /// reply comes after Settings closed.
    pub fn error_text(&self, catalog: &crate::i18n::I18n) -> Option<String> {
        let (_, error) = self.error.as_ref().filter(|_| !self.brief)?;
        Some(information::value(catalog, error))
    }
    /// A short confirmation in the same banner: it leaves sooner than a
    /// failure, on its own or at any button, and plays no error sound.
    pub fn note(&mut self, message: String) {
        self.error = Some((None, message));
        self.brief = true;
        self.note_seq += 1;
    }
    pub fn complete(&mut self, id: Id, result: Result<String, String>) {
        self.pending = None;
        match result {
            Ok(value) => {
                if Games::ROWS.contains(&id) {
                    self.games.record(id, &value);
                }
                self.values.insert(id, value);
                self.sync_games();
                self.error = None;
                if id == Id::RaHotkeys {
                    self.fail(None, "settings.ra_hotkeys_done".into());
                }
                self.reboot_prompt = match id {
                    Id::Gpu => Some("settings.reboot_question"),
                    Id::Automount => Some("settings.storage_reboot_question"),
                    _ => None,
                };
                // Another channel offers other packages.
                if id == Id::UpdateChannel {
                    self.updates.report = None;
                    self.updates.failed = None;
                }
            }
            Err(error) => {
                if id == Id::MangohudItems {
                    self.restore_mangohud();
                }
                self.fail(Some(id), error)
            }
        }
    }
    /// A slider reply: returns the newest value still to apply, if any.
    /// Sliders never show the busy indicator; a failure reverts to the real value.
    pub fn settle(&mut self, id: Id, result: Result<String, String>) -> Option<String> {
        let Some((confirmed, queued)) = self.slides.get_mut(&id) else {
            self.complete(id, result);
            return None;
        };
        match result {
            Ok(value) => {
                *confirmed = value;
                if let Some(next) = queued.take() {
                    return Some(next);
                }
                let (confirmed, _) = self.slides.remove(&id).expect("slide");
                self.values.insert(id, confirmed);
            }
            Err(error) => {
                let (confirmed, _) = self.slides.remove(&id).expect("slide");
                self.values.insert(id, confirmed);
                self.fail(Some(id), error);
            }
        }
        None
    }
    pub fn handle(&mut self, button: Button) -> Effect {
        // → opens the focused page from the root, like A (the sidebar's
        // focus moves to the page); on a page it steps values, like R.
        let right = button == Button::Right;
        let button = button.shoulder();
        if let Some(effect) = self.refresh_input(button) {
            return effect;
        }
        if self.reboot_prompt.is_some() {
            return match button {
                Button::A => Effect::Reboot,
                Button::B => {
                    self.reboot_prompt = None;
                    Effect::None
                }
                _ => Effect::None,
            };
        }
        // Presses go to an open prompt (`captured`) or the tester
        // (`joypad_input`), never here.
        if self.capturing() || self.converting || self.joypad_raw() {
            return Effect::None;
        }
        if let Some(offer) = &mut self.convert {
            return match offer.handle(button) {
                Some(crate::convert::Answer::Convert) => {
                    self.converting = true;
                    Effect::Convert(Box::new(self.convert.take().expect("offer")))
                }
                Some(crate::convert::Answer::Later) => {
                    self.convert = None;
                    Effect::None
                }
                None => Effect::None,
            };
        }
        // Any navigation input dismisses the last message.
        self.error = None;
        if self.picker.is_some() {
            return self.picker_input(button);
        }
        if let Some(effect) = self.information_input(button) {
            return effect;
        }
        if let Some(effect) = self.page_input(button) {
            return effect;
        }
        let page = self.page();
        let rows = self.visible_rows();
        let categories = self.categories();
        let len = if page == Page::Root {
            categories.len()
        } else {
            rows.len()
        };
        match button {
            Button::B if page == Page::Appearance => return self.leave_appearance(),
            Button::B => return self.back(),
            Button::Up | Button::Down => self.cursor = step(self.cursor, len, button, self.held),
            Button::Y if page == Page::Root => self.open(Page::Info),
            // Config-inatividade: "Y Ver agora".
            Button::Y if page == Page::IdleScreen => return Effect::IdlePreview,
            Button::A if page == Page::Root => {
                self.open(categories[self.cursor.min(categories.len() - 1)].0)
            }
            Button::R if page == Page::Root && right => {
                self.open(categories[self.cursor.min(categories.len() - 1)].0)
            }
            Button::A | Button::L | Button::R if self.pending.is_none() && !self.loading => {
                let Some(row) = rows.get(self.cursor) else {
                    return Effect::None;
                };
                if self.disabled(row.id) || self.fixed(row.id) {
                    return Effect::None;
                }
                if let Some(effect) = self.storage_switch(row.id) {
                    return effect;
                }
                if button == Button::A {
                    if let Some(effect) = self.activate(row.id) {
                        return effect;
                    }
                    if self.open_picker(*row) {
                        return Effect::None;
                    }
                }
                // Its value comes from the list only: L/R would run each one.
                if row.kind == Kind::Value && Self::list_only(row.id) {
                    return Effect::None;
                }
                // A colour row leaving its own colour keeps it to come back to.
                if let Some(rgb) = appearance::parse_hex(self.value(row.id))
                    .filter(|_| Self::is_colour(row.id) && row.kind == Kind::Value)
                {
                    self.kept_colours.insert(row.id, rgb);
                }
                let old = self.value(row.id);
                let next = match row.kind {
                    Kind::Toggle => {
                        if old == "1" {
                            "0".into()
                        } else {
                            "1".into()
                        }
                    }
                    // archr-levels owns these: it steps and speeds up a hold.
                    Kind::Slider { .. }
                        if button != Button::A && matches!(row.id, Id::Volume | Id::Brightness) =>
                    {
                        return Effect::Level(
                            row.id,
                            if self.held == 0 {
                                Level::Hold(button == Button::R)
                            } else {
                                Level::Renew
                            },
                        );
                    }
                    Kind::Slider { min, max, step } if button != Button::A => {
                        let old = row
                            .id
                            .normalize(old)
                            .parse::<u8>()
                            .expect("normalized slider");
                        if button == Button::L {
                            old.saturating_sub(step)
                        } else {
                            old.saturating_add(step)
                        }
                        .clamp(min, max)
                        .to_string()
                    }
                    Kind::Value if button != Button::A => {
                        let options = self.cycle_choices(row.id);
                        if options.is_empty() {
                            return Effect::None;
                        }
                        let index = if row.id == Id::Accent {
                            self.accent_index()
                        } else {
                            options.iter().position(|v| v == old).unwrap_or(0)
                        };
                        options[(index
                            + if button == Button::L {
                                options.len() - 1
                            } else {
                                1
                            })
                            % options.len()]
                        .clone()
                    }
                    Kind::Action if button == Button::A => {
                        self.open(Page::Soon("settings.update"));
                        return Effect::None;
                    }
                    _ => return Effect::None,
                };
                return self.write(*row, next);
            }
            _ => {}
        }
        Effect::None
    }
    /// What L/R step through on a value row, in order.
    fn cycle_choices(&self, id: Id) -> Vec<String> {
        match self.options.get(&id).filter(|v| !v.is_empty()) {
            Some(options) => options.clone(),
            None if id == Id::RefreshRate => self.refresh.rates.all.clone(),
            None if id == Id::Accent => self.accent_choices(),
            None if Self::is_colour(id) => self.colour_choices(id),
            None if id == Id::View => self.base_theme.views().into_iter().map(|v| v.0).collect(),
            None if matches!(id, Id::ThemeOption(_)) => self.theme_choices(id),
            None => id.choices().iter().map(|v| (*v).into()).collect(),
        }
    }
    /// The one write path of a row's new value, stepped or picked from a list.
    fn write(&mut self, row: Row, next: String) -> Effect {
        // Only the look waits for leaving Appearance: its other rows (the
        // preview video) are saved at once, like on any page.
        let look = matches!(row.id, Id::Theme | Id::ThemeOption(_))
            || appearance::Appearance::IDS.contains(&row.id);
        if look && matches!(self.page(), Page::Appearance | Page::ThemeOptions) {
            // A draft: shown in the preview now, saved on leaving.
            if row.id == Id::Theme {
                return self.choose_theme(next);
            }
            if let Id::ThemeOption(n) = row.id {
                self.choose_option(n, next);
                return Effect::None;
            }
            self.values.insert(row.id, next);
            return Effect::None;
        }
        if row.id == Id::RefreshRate {
            return self.refresh_try(&next).unwrap_or(Effect::None);
        }
        let old = self.value(row.id).to_owned();
        if next == old {
            return Effect::None;
        }
        self.error = None;
        if matches!(row.kind, Kind::Slider { .. }) {
            // Optimistic: show it now, apply in the background and
            // coalesce presses made while a value is being applied.
            self.values.insert(row.id, next.clone());
            if let Some((_, queued)) = self.slides.get_mut(&row.id) {
                *queued = Some(next);
                return Effect::None;
            }
            self.slides.insert(row.id, (old, None));
            return Effect::Set(row.id, next);
        }
        self.pending = Some(row.id);
        Effect::Set(row.id, next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_theme_names_each_root_page_in_its_order() {
        // [settings.icon_colors] colours the root's squares by position.
        let named: Vec<&str> = CATEGORIES
            .iter()
            .map(|(page, ..)| match page {
                Page::Network => "network",
                Page::Sound => "sound",
                Page::Controls => "controls",
                Page::Games => "games",
                Page::Launcher => "library",
                Page::Appearance => "appearance",
                Page::Achievements => "achievements",
                Page::Power => "power",
                Page::Performance => "performance",
                Page::Storage => "storage",
                Page::Region => "region",
                Page::System => "system",
                _ => "",
            })
            .collect();
        assert_eq!(named, crate::screens::SETTINGS_PAGES);
    }
    #[test]
    fn controls_and_games_use_distinct_shared_glyphs() {
        assert_eq!(CATEGORIES[2].2, Glyph::Controls);
        assert_eq!(CATEGORIES[3].2, Glyph::Play);
    }
    #[test]
    fn netplay_keys_match_the_lobby_and_launch_consumers() {
        assert_eq!(Id::Nickname.key(), "global.netplay.nickname");
        assert_eq!(Id::OnlyRelay.key(), "netplay.relay_only");
        assert_eq!(Id::MissingGames.key(), "netplay.show_missing");
        assert_eq!(Id::MissingGames.default_value(), "1");
    }
    #[test]
    fn empty_netplay_text_fields_prompt_to_define_instead_of_unavailable() {
        let state = Settings::default();
        let catalog = crate::i18n::I18n::default();
        for id in [Id::Nickname, Id::NetplayHost, Id::CustomServer] {
            assert_eq!(
                state.display_value(id, &catalog),
                catalog.text("settings.define")
            );
        }
    }
    #[test]
    fn netplay_hides_server_rows_for_local_play() {
        let mut state = Settings::default();
        state.open(Page::Netplay);
        state.values.insert(Id::Adhoc, "1".into());
        assert!(!state
            .visible_rows()
            .iter()
            .any(|r| matches!(r.id, Id::NetplayHost | Id::NetplayPort)));
    }
    #[test]
    fn notifications_open_from_appearance_and_follow_their_switch() {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.open(Page::Appearance);
        let link = state
            .visible_rows()
            .iter()
            .position(|r| r.id == Id::ToastsLink);
        state.cursor = link.expect("Appearance links to Notifications");
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.page(), Page::Toasts);
        assert_eq!(Page::Toasts.parent(), &["settings.appearance"]);
        state.cursor = 1;
        let corner = Effect::Set(Id::ToastsPosition, "left".into());
        assert_eq!(state.handle(Button::R), corner, "saved at once, no draft");
        state.pending = None;
        state.values.insert(Id::Toasts, "0".into());
        assert!(state.disabled(Id::ToastsPosition) && !state.disabled(Id::Toasts));
    }
    #[test]
    fn disabled_rows_offer_only_back() {
        let mut state = Settings::default();
        state.open(Page::Scraper);
        state.cursor = 1;
        assert_eq!(state.visible_rows()[1].id, Id::ScraperAccount);
        assert_eq!(state.hints().len(), 1, "no developer key: no sign-in");
        state.scrape.available = true;
        assert_eq!(state.hints().len(), 2);
        state.open(Page::Launcher);
        state.cursor = 1;
        assert_eq!(state.visible_rows()[1].id, Id::PruneMissing);
        assert!(state.disabled(Id::PruneMissing), "nothing counted yet");
        assert_eq!(state.hints().len(), 1);
    }
    #[test]
    fn value_rows_fall_back_to_their_static_choices() {
        let mut state = Settings::default();
        state.open(Page::Region);
        state.loading = false;
        state.cursor = 2;
        assert_eq!(
            state.handle(Button::R),
            Effect::Set(Id::ClockFormat, "12".into())
        );
    }
    #[test]
    fn sliders_apply_optimistically_coalesce_and_revert_on_failure() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Sound);
        state.cursor = 4;
        assert_eq!(
            state.handle(Button::R),
            Effect::Set(Id::SoundsVolume, "70".into())
        );
        assert_eq!(state.pending, None);
        assert_eq!(state.value(Id::SoundsVolume), "70");
        assert_eq!(state.handle(Button::R), Effect::None);
        assert_eq!(state.handle(Button::R), Effect::None);
        assert_eq!(state.value(Id::SoundsVolume), "90");
        assert_eq!(
            state.settle(Id::SoundsVolume, Ok("70".into())),
            Some("90".into())
        );
        assert_eq!(state.value(Id::SoundsVolume), "90");
        assert_eq!(state.settle(Id::SoundsVolume, Ok("90".into())), None);
        assert!(state.slides.is_empty());
        state.handle(Button::R);
        assert_eq!(
            state.settle(Id::SoundsVolume, Err("archr-levels".into())),
            None
        );
        assert_eq!(state.value(Id::SoundsVolume), "90");
        assert_eq!(
            state.error,
            Some((Some(Id::SoundsVolume), "archr-levels".into()))
        );
    }
    #[test]
    fn level_sliders_hand_the_hold_to_archr_levels() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Sound);
        state.cursor = state.row_of(Id::Brightness);
        // A press starts a hold in archr-levels (the tap and the speed are
        // its own); repeats of the held button only keep it alive.
        assert_eq!(
            state.handle(Button::R),
            Effect::Level(Id::Brightness, Level::Hold(true))
        );
        state.held = 3;
        assert_eq!(
            state.handle(Button::L),
            Effect::Level(Id::Brightness, Level::Renew)
        );
        state.held = 0;
        state.cursor = state.row_of(Id::Volume);
        assert_eq!(
            state.handle(Button::L),
            Effect::Level(Id::Volume, Level::Hold(false))
        );
        assert!(state.slides.is_empty());
        // The sounds slider keeps its own coarse step.
        state.values.insert(Id::SoundsVolume, "50".into());
        state.cursor = state.row_of(Id::SoundsVolume);
        state.held = 20;
        state.handle(Button::R);
        assert_eq!(state.value(Id::SoundsVolume), "60");
    }
    #[test]
    fn a_press_past_an_edge_goes_round_and_a_hold_stops_there() {
        assert_eq!(step(4, 5, Button::Down, 0), 0);
        assert_eq!(step(0, 5, Button::Up, 0), 4);
        assert_eq!(step(2, 5, Button::Down, 0), 3);
        assert_eq!(step(2, 5, Button::Up, 7), 1);
        // Holding ↓ (or ↑) lands on the edge and stays.
        assert_eq!(step(4, 5, Button::Down, 3), 4);
        assert_eq!(step(0, 5, Button::Up, 3), 0);
        // One row, or none: nowhere to go.
        assert_eq!(step(0, 1, Button::Down, 0), 0);
        assert_eq!(step(0, 0, Button::Up, 0), 0);
        // A cursor past a list that shrank comes back inside it.
        assert_eq!(step(9, 5, Button::Up, 0), 4);
        assert_eq!(step(9, 5, Button::Down, 2), 4);
    }
    #[test]
    fn settings_lists_wrap_from_the_last_row_to_the_first() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        // The root: System (the last) ↓ is Network (the first), and back.
        let last = state.categories().len() - 1;
        state.cursor = last;
        state.handle(Button::Down);
        assert_eq!(state.cursor, 0);
        assert_eq!(state.categories()[0].0, Page::Network);
        state.handle(Button::Up);
        assert_eq!(state.cursor, last);
        // A held ↓ stops on the last row.
        state.held = 4;
        state.handle(Button::Down);
        assert_eq!(state.cursor, last);
        state.held = 0;
        // A page, and its rows' ← → are as they were.
        state.open(Page::Sound);
        let rows = state.visible_rows().len();
        state.handle(Button::Up);
        assert_eq!(state.cursor, rows - 1);
        state.handle(Button::Down);
        assert_eq!(state.cursor, 0);
        assert_eq!(state.page(), Page::Sound);
    }
    #[test]
    fn the_wifi_and_bluetooth_lists_wrap_too() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Wifi);
        let rows = state.wifi_rows();
        state.handle(Button::Up);
        assert_eq!(state.cursor, rows - 1, "up from the switch: hidden network");
        state.handle(Button::Down);
        assert_eq!(state.cursor, 0);
        state.open(Page::Bluetooth);
        let rows = state.bt_rows();
        state.handle(Button::Up);
        assert_eq!(state.cursor, rows - 1);
        state.handle(Button::Down);
        assert_eq!(state.cursor, 0);
    }
}
#[cfg(test)]
mod appearance_tests {
    use super::*;
    fn page() -> Settings {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state
            .options
            .insert(Id::Theme, vec!["default".into(), "night".into()]);
        state.open(Page::Appearance);
        state
    }
    /// Another theme opens with its own view; the same one loaded again
    /// (its look saved) keeps the view chosen.
    #[test]
    fn another_theme_opens_with_its_default_view() {
        let mut state = page();
        state.values.insert(Id::View, "lista".into());
        let mut albedo = crate::Theme::builtin();
        albedo.default_view = "detailed".into();
        state.theme_loaded(albedo.clone(), Some("/themes/albedo".into()));
        assert_eq!(state.value(Id::View), "detailed");
        state.values.insert(Id::View, "grid".into());
        state.theme_loaded(albedo, Some("/themes/albedo".into()));
        assert_eq!(state.value(Id::View), "grid");
        state.theme_loaded(crate::Theme::builtin(), None);
        assert_eq!(state.value(Id::View), "lista");
    }
    /// The Samba row names this console's share (each console has its own
    /// name), and says nothing it cannot know before the name is read.
    #[test]
    fn the_samba_row_names_the_consoles_own_share() {
        let mut state = page();
        let row = described(Id::Samba, "settings.samba", "settings.samba_detail");
        assert_eq!(
            state.subtitle(&row).as_deref(),
            Some("settings.samba_detail")
        );
        state.host = "archr-a70d".into();
        assert_eq!(
            state.subtitle(&row).as_deref(),
            Some("settings.samba_at|host=archr-a70d")
        );
        let catalog = crate::i18n::I18n::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales"),
            Some("pt_BR"),
            None,
        );
        assert_eq!(
            catalog.format("settings.samba_at", &[("host", "archr-a70d")]),
            "\\\\archr-a70d na rede local"
        );
    }
    /// "Theme options" opens its page: a chevron, as the store's row.
    #[test]
    fn the_theme_options_row_shows_it_opens_a_page() {
        let state = page();
        let catalog = crate::i18n::I18n::default();
        assert_eq!(
            state.display_value(Id::ThemeOptionsLink, &catalog),
            state.display_value(Id::ThemeStore, &catalog)
        );
    }
    #[test]
    fn choices_are_a_draft_until_the_page_is_left() {
        let mut state = page();
        state.cursor = state.row_of(Id::Accent);
        assert_eq!(state.handle(Button::R), Effect::None);
        assert_eq!(state.value(Id::Accent), "teal");
        assert_eq!(state.pending, None);
        assert_eq!(state.handle(Button::B), Effect::Appearance);
        assert_eq!(state.appearance().accent, "teal");
        assert_eq!(state.pending, Some(Id::Theme));
    }
    #[test]
    fn leaving_unchanged_or_restored_saves_nothing() {
        let mut state = page();
        state.cursor = 6;
        state.handle(Button::R);
        state.handle(Button::L);
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.pending, None);
    }
    #[test]
    fn choosing_a_theme_drops_the_choices_made_over_the_last_one() {
        let mut state = page();
        // Made over the first theme: an accent, a font size, another view.
        for (id, value) in [
            (Id::Accent, "pink"),
            (Id::TextSize, "large"),
            (Id::View, "vitrine"),
            (Id::Background, "black"),
        ] {
            state.values.insert(id, value.into());
        }
        state.values.insert(Id::Language, "pt_BR".into());
        assert_eq!(state.handle(Button::R), Effect::Theme("night".into()));
        for id in crate::appearance::Appearance::IDS
            .into_iter()
            .filter(|id| *id != Id::Theme)
        {
            assert_eq!(state.value(id), id.default_value(), "{id:?}");
        }
        assert_eq!(
            state.value(Id::View),
            crate::layout::LISTA,
            "the theme's first view"
        );
        assert_eq!(
            state.value(Id::Language),
            "pt_BR",
            "not an Appearance choice"
        );
        // Back to the first one: it comes as its author made it too.
        state.values.insert(Id::Accent, "teal".into());
        assert_eq!(state.handle(Button::L), Effect::Theme("default".into()));
        assert_eq!(state.value(Id::Accent), Id::Accent.default_value());
        assert_eq!(state.appearance().text_size, Id::TextSize.default_value());
    }
    #[test]
    fn theme_changes_ask_the_host_to_load_the_preview() {
        let mut state = page();
        assert_eq!(state.handle(Button::R), Effect::Theme("night".into()));
        // Restoring keeps the theme and returns the rest to it.
        state.values.insert(Id::Accent, "pink".into());
        state.cursor = restore_row(&state);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.value(Id::Theme), "night");
        assert_eq!(state.value(Id::Accent), "");
    }
    fn custom_dot() -> Settings {
        let mut state = page();
        state.cursor = state.row_of(Id::Accent);
        state.handle(Button::L);
        assert!(state.accent_is_custom());
        state
    }
    #[test]
    fn the_custom_dot_follows_the_presets_and_opens_its_page_on_a() {
        let mut state = custom_dot();
        let remembered = state.value(Id::Accent).to_owned();
        assert_eq!(remembered, appearance::hex(Custom::default().rgb()));
        state.handle(Button::R);
        assert_eq!(
            state.value(Id::Accent),
            "",
            "the theme's own accent comes first"
        );
        // A anywhere on the row edits the colour in effect.
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.page(), Page::AccentColor);
        assert_eq!(state.custom, Custom::from_rgb(0x1E88FF));
        state.handle(Button::B);
        state.handle(Button::L);
        assert_eq!(state.value(Id::Accent), remembered);
        state.handle(Button::A);
        assert_eq!(state.page(), Page::AccentColor);
        assert_eq!(
            state.custom.rgb(),
            appearance::parse_hex(&remembered).unwrap()
        );
    }
    #[test]
    fn custom_sliders_step_small_and_large_and_a_keeps_the_draft() {
        let mut state = custom_dot();
        state.handle(Button::A);
        let start = state.custom;
        state.handle(Button::R);
        assert_eq!(state.custom.hue, (start.hue + 3) % 360);
        state.handle(Button::X);
        assert_eq!(state.custom.hue, (start.hue + 3 + 330) % 360);
        state.handle(Button::Down);
        for _ in 0..20 {
            state.handle(Button::Y);
        }
        assert_eq!(state.custom.sat, 100);
        let wanted = appearance::hex(state.custom.rgb());
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.page(), Page::Appearance);
        assert_eq!(state.value(Id::Accent), wanted);
        assert_eq!(state.handle(Button::B), Effect::Appearance);
    }
    #[test]
    fn b_on_the_custom_page_discards_and_hex_input_sets_the_colour() {
        let mut state = custom_dot();
        let before = state.value(Id::Accent).to_owned();
        state.handle(Button::A);
        state.handle(Button::R);
        state.handle(Button::B);
        assert_eq!(state.value(Id::Accent), before);
        state.handle(Button::A);
        state.cursor = 3;
        state.handle(Button::A);
        assert_eq!(state.page(), Page::Keyboard);
        let keyboard = state.keyboard.as_mut().unwrap();
        assert_eq!(keyboard.mode, crate::keyboard::Mode::Hex);
        *keyboard = crate::keyboard::Keyboard::new(crate::keyboard::Mode::Hex, "FFE14D".into());
        assert_eq!(state.handle(Button::Start), Effect::None);
        assert_eq!(state.page(), Page::AccentColor);
        assert_eq!(state.custom.rgb(), 0xFFE14D);
        assert_eq!(state.value(Id::Accent), before);
    }
    #[test]
    fn restore_returns_every_choice_to_its_default() {
        let mut state = page();
        for (id, value) in [
            (Id::Accent, "pink"),
            (Id::TextSize, "large"),
            (Id::Animations, "0"),
        ] {
            state.values.insert(id, value.into());
        }
        state.cursor = restore_row(&state);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(
            state.appearance(),
            Appearance {
                text_size: "normal".into(),
                theme: "ellegance".into(),
                animations: crate::motion::Motion::On,
                view: "lista".into(),
                battery_percent: "1".into(),
                game_art: "1".into(),
                text_hints: "0".into(),
                system_background: "1".into(),
                ..Appearance::default()
            }
        );
    }
    #[test]
    fn a_colour_row_opens_the_editor_for_itself_and_takes_its_colour() {
        let mut state = page();
        state.cursor = state.row_of(Id::TextColor);
        assert_eq!(state.value(Id::TextColor), "");
        // Nothing to go to before the editor made a colour.
        assert_eq!(state.colour_choices(Id::TextColor), [String::new()]);
        let accent_custom = state.custom;
        state.handle(Button::A);
        assert_eq!(
            (state.page(), state.custom_target),
            (Page::AccentColor, Id::TextColor)
        );
        state.custom = super::Custom::from_rgb(0x33CC66);
        state.handle(Button::A);
        assert_eq!(state.value(Id::TextColor), "#33CC66");
        assert_eq!(state.value(Id::Accent), "");
        // The accent keeps its own remembered custom colour.
        assert_eq!(state.custom, accent_custom);
        // L/R go between the theme's colour and this one.
        state.cursor = state.row_of(Id::TextColor);
        state.handle(Button::R);
        assert_eq!(state.value(Id::TextColor), "");
        state.handle(Button::R);
        assert_eq!(state.value(Id::TextColor), "#33CC66");
        // The background keeps its presets before its own colour.
        assert_eq!(
            state.colour_choices(Id::Background)[..3],
            ["".to_owned(), "black".into(), "slate".into()]
        );
    }
    fn restore_row(state: &Settings) -> usize {
        let rows = state.visible_rows();
        rows.iter().position(|r| r.id == Id::Restore).unwrap()
    }
    #[test]
    fn the_gpu_driver_row_names_the_drivers() {
        let mut state = page();
        let catalog = crate::i18n::I18n::default();
        assert_eq!(
            state.choice_text(Id::Gpu, "panfrost", &catalog),
            "Mesa Panfrost"
        );
        assert_eq!(state.choice_text(Id::Gpu, "libmali", &catalog), "LibMali");
        state.libmali_next = true;
        assert_eq!(
            state.choice_text(Id::Gpu, "libmali", &catalog),
            "LibMali Next"
        );
    }
    #[test]
    fn the_view_row_offers_the_previewed_theme_views_by_name() {
        let mut state = page();
        state.cursor = state.row_of(Id::View);
        let catalog = crate::i18n::I18n::load(std::path::Path::new("/none"), Some("pt_BR"), None);
        assert_eq!(state.display_value(Id::View, &catalog), "Lista");
        assert_eq!(state.handle(Button::R), Effect::None);
        assert_eq!(state.value(Id::View), "vitrine");
        assert_eq!(state.display_value(Id::View, &catalog), "Vitrine");
        state.handle(Button::R);
        assert_eq!(state.value(Id::View), "lista");
        state.handle(Button::L);
        assert_eq!(state.handle(Button::B), Effect::Appearance);
        let look = state.appearance();
        assert_eq!(look.view, "vitrine");
        let theme = look.apply(&state.base_theme);
        assert_eq!(theme.active_view, "vitrine");
        assert_eq!(
            theme.view(&theme.active_view).games.list.mark,
            crate::layout::Mark::Bar
        );
        // A theme without that view keeps the value and draws the classic one.
        let mut gone = state.clone();
        gone.values.insert(Id::View, "grade".into());
        assert_eq!(gone.display_value(Id::View, &catalog), "Lista");
        let theme = gone.appearance().apply(&gone.base_theme);
        assert_eq!(theme.view(&theme.active_view).id, "lista");
    }
    #[test]
    fn the_first_dot_is_the_theme_accent_and_presets_like_it_are_hidden() {
        let mut state = page();
        let grafite = state.accent_choices();
        assert_eq!(grafite.first().map(String::as_str), Some(""));
        assert!(
            !grafite.iter().any(|c| c == "blue"),
            "the theme's blue is the first dot"
        );
        assert_eq!(grafite.len(), 1 + 5 + 1);
        // A theme in yellow and blue shows all six presets after its own.
        state.base_theme.highlight_bg = appearance::parse_hex("#FFC93C")
            .map(appearance::rgb)
            .unwrap();
        state.base_theme.highlight_text = appearance::rgb(0x0A2540);
        assert_eq!(state.accent_choices().len(), 1 + 6 + 1);
        // A saved preset equal to the theme's accent rings the theme's dot.
        let mut matching = page();
        matching.values.insert(Id::Accent, "blue".into());
        assert_eq!(matching.accent_index(), 0);
        // The theme's accent keeps the theme's own ink.
        let look = state.appearance().apply(&state.base_theme);
        assert_eq!(look.highlight_text, appearance::rgb(0x0A2540));
        state.values.insert(Id::Accent, "violet".into());
        assert_eq!(
            state.appearance().apply(&state.base_theme).highlight_bg,
            appearance::rgb(0x8B5CF6)
        );
        let catalog = crate::i18n::I18n::load(std::path::Path::new("/none"), Some("pt_BR"), None);
        assert_eq!(state.display_value(Id::Background, &catalog), "Do tema");
        assert_eq!(state.display_value(Id::Theme, &catalog), "Grafite");
        state
            .theme_names
            .insert("night".into(), crate::layout::Names::plain("Noite"));
        state.values.insert(Id::Theme, "night".into());
        assert_eq!(state.display_value(Id::Theme, &catalog), "Noite");
        state.values.insert(Id::Theme, "sol".into());
        assert_eq!(state.display_value(Id::Theme, &catalog), "sol");
    }
}
#[cfg(test)]
mod dismiss_tests {
    use super::*;
    #[test]
    fn any_input_dismisses_the_message() {
        let mut state = Settings {
            loading: false,
            error: Some((None, "settings.failed".into())),
            ..Settings::default()
        };
        state.handle(Button::Down);
        assert!(state.error.is_none());
    }
    #[test]
    fn busy_usb_port_explains_itself_in_the_row_subtitle() {
        let row = pages::NETWORK.iter().find(|r| r.id == Id::UsbMode).unwrap();
        let mut state = Settings::default();
        assert_eq!(state.subtitle(row).as_deref(), Some("settings.usb_detail"));
        state.usb_busy = true;
        assert_eq!(state.subtitle(row).as_deref(), Some("settings.usb_in_use"));
    }
    #[test]
    fn usb_network_rows_follow_the_mode_and_the_status() {
        let mut state = Settings::default();
        state.open(Page::Network);
        let usb_rows = |state: &Settings| {
            state
                .visible_rows()
                .iter()
                .filter(|r| matches!(r.id, Id::UsbCompat | Id::UsbAddress | Id::UsbState))
                .count()
        };
        assert_eq!(usb_rows(&state), 0);
        state.values.insert(Id::UsbMode, "internet".into());
        assert_eq!(usb_rows(&state), 3);
        assert!(state.fixed(Id::UsbAddress) && state.fixed(Id::UsbState));
        let catalog = crate::i18n::I18n::load(std::path::Path::new("/none"), Some("pt_BR"), None);
        assert_eq!(state.display_value(Id::UsbAddress, &catalog), "—");
        assert_eq!(state.display_value(Id::UsbState, &catalog), "");
        state.usb = network::Usb::parse("link=online\naddress=192.168.137.42\nwifi=held\n");
        assert_eq!(
            state.display_value(Id::UsbAddress, &catalog),
            "192.168.137.42"
        );
        assert_eq!(
            state.display_value(Id::UsbState, &catalog),
            "Wi‑Fi desligado"
        );
        let subtitle = |state: &Settings, id| {
            let row = pages::NETWORK.iter().find(|r| r.id == id).unwrap();
            state.subtitle(row).unwrap()
        };
        assert_eq!(subtitle(&state, Id::UsbState), "settings.usb_link_online");
        assert_eq!(
            subtitle(&state, Id::UsbAddress),
            "settings.usb_address_dhcp"
        );
        // No lease: the "network" mode's fixed address, said so.
        state.usb.link = "fallback".into();
        assert_eq!(subtitle(&state, Id::UsbState), "settings.usb_link_fallback");
        assert_eq!(
            subtitle(&state, Id::UsbAddress),
            "settings.usb_address_fixed"
        );
        // The label names the function the gadget really uses.
        state.values.insert(Id::UsbMode, "network".into());
        assert_eq!(state.display_value(Id::UsbMode, &catalog), "Rede (NCM)");
        state.values.insert(Id::UsbCompat, "1".into());
        assert_eq!(state.display_value(Id::UsbMode, &catalog), "Rede (RNDIS)");
        state.values.insert(Id::UsbMode, "file_transfer".into());
        assert_eq!(usb_rows(&state), 0);
    }
}

#[cfg(test)]
mod classic_tests {
    use super::*;

    fn minimal() -> Settings {
        Settings {
            minimal: true,
            loading: false,
            ..Settings::default()
        }
    }

    #[test]
    fn the_classic_has_no_appearance_and_its_own_system_rows() {
        let mut s = minimal();
        assert!(s.categories().iter().all(|(p, ..)| *p != Page::Appearance));
        assert_eq!(s.categories().len(), CATEGORIES.len() - 1);
        s.open(Page::System);
        let ids: Vec<Id> = s.visible_rows().iter().map(|r| r.id).collect();
        assert_eq!(&ids[..2], &[Id::ClassicLink, Id::ToastsLink]);
        assert!(s.handle(Button::A) == Effect::None || s.page() == Page::Classic);
        assert_eq!(s.page(), Page::Classic);
        let ids: Vec<Id> = s.visible_rows().iter().map(|r| r.id).collect();
        assert_eq!(
            ids,
            [
                Id::ClassicPalette,
                Id::ClassicLargeText,
                Id::ClassicSounds,
                Id::ClassicSystemsView,
                Id::ClassicGamesView
            ]
        );
        assert_eq!(Id::ClassicPalette.key(), "launcher.mini.palette");
        assert_eq!(
            Id::ClassicGamesView.choices(),
            ["list", "shelf", "carousel"]
        );
        assert_eq!(Id::ClassicSystemsView.key(), "launcher.mini.systems_view");
        assert_eq!(Id::ClassicSystemsView.choices(), ["list", "carousel"]);
    }

    #[test]
    fn personalization_hides_in_the_classic_only() {
        let mut full = Settings {
            loading: false,
            ..Settings::default()
        };
        full.open(Page::Sound);
        assert!(full.visible_rows().iter().any(|r| r.id == Id::Sounds));
        let mut s = minimal();
        s.open(Page::Sound);
        assert!(s.visible_rows().iter().all(|r| !r.id.personalization()));
        assert!(s.visible_rows().iter().any(|r| r.id == Id::Volume));
        // The full launcher's System page is as it was.
        full.open(Page::System);
        assert!(full.visible_rows().iter().all(|r| r.id != Id::ClassicLink));
        assert!(Id::Theme.personalization() && !Id::WifiSwitch.personalization());
    }

    #[test]
    fn the_classic_settings_wrap_around_as_well() {
        let mut s = minimal();
        let last = s.categories().len() - 1;
        s.handle(Button::Up);
        assert_eq!(s.cursor, last);
        s.handle(Button::Down);
        assert_eq!(s.cursor, 0);
        s.open(Page::Classic);
        let rows = s.visible_rows().len();
        s.cursor = rows - 1;
        s.handle(Button::Down);
        assert_eq!(s.cursor, 0);
    }
}

#[cfg(test)]
mod launcher_type_tests {
    use super::*;

    #[test]
    fn the_launcher_type_is_asked_before_it_changes() {
        let mut s = Settings {
            loading: false,
            ..Settings::default()
        };
        s.open(Page::System);
        s.cursor = s.row_of(Id::LauncherUi);
        assert_eq!(s.visible_rows()[s.cursor].id, Id::LauncherUi);
        // A step asks (m09b) and changes nothing yet.
        assert_eq!(s.handle(Button::R), Effect::None);
        assert_eq!(s.launcher.confirm, Some(Id::LauncherUi));
        assert_eq!(s.value(Id::LauncherUi), "full");
        // B cancels; A switches to the Clássico.
        assert_eq!(s.handle(Button::B), Effect::None);
        assert_eq!(s.launcher.confirm, None);
        s.handle(Button::R);
        assert_eq!(
            s.handle(Button::A),
            Effect::Launcher(launcher::Action::Switch(true))
        );
        s.values.insert(Id::LauncherUi, "minimal".into());
        s.launcher.busy = None;
        s.handle(Button::L);
        assert_eq!(
            s.handle(Button::A),
            Effect::Launcher(launcher::Action::Switch(false))
        );
    }
}
