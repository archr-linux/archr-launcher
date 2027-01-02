//! Rows and input for the network, games and keyboard pages.
use super::{
    bluetooth::Action, described, network::wpa_valid, row, Effect, Id, Kind, Page, Row, Settings,
};
use crate::{
    appearance::{parse_hex, Appearance},
    keyboard::{Keyboard, Mode},
    state::Button,
};

pub const WIFI: &[Row] = &[row(Id::WifiSwitch, "settings.wifi", Kind::Toggle)];
pub const BLUETOOTH: &[Row] = &[row(Id::BtSwitch, "settings.bluetooth", Kind::Toggle)];
/// Network: the pages first, then access from the computer and the cable.
pub const NETWORK: &[Row] = &[
    row(Id::WifiLink, "settings.wifi", Kind::Action),
    described(
        Id::InternalWifi,
        "settings.internal_wifi",
        "settings.internal_wifi_detail",
    )
    .kind(Kind::Toggle),
    row(Id::BluetoothLink, "settings.bluetooth", Kind::Action),
    row(Id::UsbAdaptersLink, "usb.title", Kind::Action),
    described(Id::Samba, "settings.samba", "settings.samba_detail")
        .kind(Kind::Toggle)
        .under("settings.section_access"),
    described(Id::Http, "settings.http", "settings.http_detail").kind(Kind::Toggle),
    described(Id::Ssh, "settings.ssh", "settings.ssh_detail").kind(Kind::Toggle),
    described(
        Id::RootPassword,
        "settings.root_password",
        "settings.root_shown",
    )
    .kind(Kind::Action),
    described(Id::UsbMode, "settings.usb_mode", "settings.usb_detail")
        .under("settings.section_usb_cable"),
    described(
        Id::UsbCompat,
        "settings.usb_compat",
        "settings.usb_compat_detail",
    )
    .kind(Kind::Toggle),
    described(
        Id::UsbAddress,
        "settings.usb_address",
        "settings.usb_address_fixed",
    ),
    described(
        Id::UsbState,
        "settings.usb_state",
        "settings.usb_link_waiting",
    ),
];
pub const GAMES: &[Row] = &[
    // The system decides every row below it, so it comes first.
    row(Id::GameSystem, "settings.games_system", Kind::Value),
    row(Id::Emulator, "settings.emulator", Kind::Value).under(super::games::SYSTEM_SECTION),
    row(Id::Core, "settings.core", Kind::Value),
    row(Id::Ratio, "settings.ratio", Kind::Value),
    row(Id::Filter, "settings.filter", Kind::Value),
    described(
        Id::Autosave,
        "settings.autosave",
        "settings.autosave_detail",
    )
    .kind(Kind::Toggle),
    row(Id::StateSlot, "settings.state_slot", Kind::Value),
    described(
        Id::StartBios,
        "settings.start_bios",
        "settings.start_bios_detail",
    )
    .kind(Kind::Toggle),
    row(Id::MangohudGame, "settings.mangohud", Kind::Value),
    row(Id::GraphicsBackend, "settings.renderer", Kind::Value),
    described(
        Id::NpuUpscale,
        "settings.npu_upscale",
        "settings.npu_upscale_detail",
    ),
    described(
        Id::OutputScale,
        "settings.output_scale",
        "settings.output_scale_detail",
    ),
    described(Id::ResumeLink, "settings.resume", "settings.resume_detail")
        .kind(Kind::Action)
        .under("settings.section_all_systems"),
    described(
        Id::NetplayLink,
        "settings.netplay_link",
        "settings.netplay_link_detail",
    )
    .kind(Kind::Action),
    described(Id::BiosLink, "bios.title", "bios.link_detail").kind(Kind::Action),
    described(Id::CompatLink, "compat.title", "compat.link_detail").kind(Kind::Action),
    described(Id::RaImportLink, "raimport.title", "raimport.link_detail").kind(Kind::Action),
];
pub const APPEARANCE: &[Row] = &[
    row(Id::Theme, "settings.theme", Kind::Value).under("settings.section_theme"),
    row(Id::ThemeStore, "settings.theme_store", Kind::Action),
    row(Id::BootScreen, "settings.boot_screen", Kind::Action),
    row(Id::View, "settings.view", Kind::Value),
    // The theme's own options: up to OPTION_ROWS here, else on their page.
    row(Id::ThemeOption(0), "", Kind::Value),
    row(Id::ThemeOption(1), "", Kind::Value),
    row(Id::ThemeOption(2), "", Kind::Value),
    row(Id::ThemeOptionsLink, "settings.theme_options", Kind::Action),
    row(Id::Accent, "settings.accent", Kind::Value).under("settings.section_colors_text"),
    row(Id::Background, "settings.background", Kind::Value),
    row(Id::TextColor, "settings.text_color", Kind::Value),
    row(
        Id::SelectedTextColor,
        "settings.selected_text_color",
        Kind::Value,
    ),
    row(Id::SecondaryColor, "settings.secondary_color", Kind::Value),
    row(Id::Font, "settings.font", Kind::Value),
    row(Id::FontWeight, "settings.font_weight", Kind::Value),
    row(Id::TextSize, "settings.text_size", Kind::Value),
    row(Id::Animations, "settings.animations", Kind::Value),
    row(Id::GameArt, "settings.game_art", Kind::Toggle).under("settings.games_screen"),
    row(Id::ArtWidth, "settings.art_width", Kind::Value),
    row(Id::ArtRadius, "settings.art_radius", Kind::Value),
    row(
        Id::SystemBackground,
        "settings.system_background",
        Kind::Toggle,
    ),
    row(
        Id::SwitcherCurtain,
        "settings.switcher_curtain",
        Kind::Value,
    ),
    // Saved at once like any other setting, not with the look on leaving.
    described(
        Id::PreviewVideo,
        "settings.preview_video",
        "settings.preview_video_short",
    )
    .kind(Kind::Toggle),
    row(Id::ShortcutsLink, "shortcuts.title", Kind::Action).under("settings.section_menu_bar"),
    row(Id::ToastsLink, "settings.toasts", Kind::Action),
    row(Id::BatteryPercent, "settings.battery_percent", Kind::Toggle),
    row(Id::TextHints, "settings.text_hints", Kind::Toggle),
    row(Id::Restore, "settings.restore_appearance", Kind::Action).under("settings.section_default"),
];
/// Theme options shown on the Appearance page itself; more get a page.
pub const OPTION_ROWS: usize = 3;
/// Appearance › Theme options: one row per option of the theme.
pub const THEME_OPTIONS: &[Row] = &{
    let mut rows = [row(Id::ThemeOption(0), "", Kind::Value); crate::theme::MAX_OPTIONS];
    let mut n = 0;
    while n < rows.len() {
        rows[n] = row(Id::ThemeOption(n as u8), "", Kind::Value);
        n += 1;
    }
    rows
};
/// Appearance › Notifications (Avisos).
pub const TOASTS: &[Row] = &[
    row(Id::Toasts, "settings.toasts_on", Kind::Toggle),
    row(Id::ToastsPosition, "settings.toasts_position", Kind::Value),
    described(
        Id::ToastsDuration,
        "settings.toasts_duration",
        "settings.toasts_duration_detail",
    ),
    row(Id::ToastsUpdates, "settings.toasts_updates", Kind::Toggle).under("settings.toasts_show"),
    row(Id::ToastsNetwork, "settings.toasts_network", Kind::Toggle),
    row(Id::ToastsStorage, "settings.toasts_storage", Kind::Toggle),
    row(Id::ToastsErrors, "settings.toasts_errors", Kind::Toggle),
];
pub const NETPLAY: &[Row] = &[
    row(Id::NetplayEnabled, "settings.netplay_enabled", Kind::Toggle),
    row(Id::Nickname, "settings.nickname", Kind::Value),
    row(Id::NetplayHost, "settings.host", Kind::Value).under("settings.connection"),
    row(Id::NetplayPort, "settings.port", Kind::Value),
    row(Id::Relay, "settings.relay", Kind::Value),
    row(Id::CustomServer, "settings.custom_server", Kind::Value),
    row(Id::OnlyRelay, "settings.only_relay", Kind::Toggle).under("settings.rooms"),
    row(Id::MissingGames, "settings.missing_games", Kind::Toggle),
    described(Id::Adhoc, "settings.adhoc", "settings.adhoc_detail")
        .kind(Kind::Toggle)
        .under("settings.local_play"),
    described(Id::Player, "settings.player", "settings.player_detail"),
    described(Id::Channel, "settings.channel", "settings.channel_detail"),
];
pub const SCRAPER: &[Row] = &[
    row(Id::ScraperSource, "settings.source", Kind::Value),
    described(
        Id::ScraperAccount,
        "settings.account",
        "settings.not_signed_in",
    )
    .kind(Kind::Action),
    row(Id::ScraperSystems, "settings.scraper_systems", Kind::Value),
    described(Id::ScraperMedia, "settings.media", "settings.choose_link").kind(Kind::Action),
    row(Id::ScraperMissing, "settings.only_missing", Kind::Toggle),
    row(Id::ScraperStart, "settings.start_scraping", Kind::Action),
];
/// Scraper media choices, in page order: setting token, label, detail and
/// where the launcher shows it. The tokens are archr-scraper's `Media` names.
pub const MEDIA: [(&str, &str, &str, Option<&str>); 8] = [
    (
        "box",
        "media.box",
        "media.box_detail",
        Some("media.used_list"),
    ),
    ("box3d", "media.box3d", "media.box3d_detail", None),
    ("mix", "media.mix", "media.mix_detail", None),
    (
        "screenshot",
        "media.screenshot",
        "media.screenshot_detail",
        Some("media.used_details"),
    ),
    ("title", "media.title", "media.title_detail", None),
    (
        "wheel",
        "media.logo",
        "media.logo_detail",
        Some("media.used_details_logo"),
    ),
    (
        "video",
        "media.video",
        "media.video_detail",
        Some("media.used_details"),
    ),
    ("manual", "media.manual", "media.manual_detail", None),
];
const fn media(n: u8) -> Row {
    let (_, label, detail, _) = MEDIA[n as usize];
    Row {
        subtitle: Some(detail),
        ..row(Id::MediaKind(n), label, Kind::Check)
    }
}
pub const MEDIA_SECTION: &str = "settings.media_section";
pub const SCRAPER_MEDIA: &[Row] = &[
    media(0).under(MEDIA_SECTION),
    media(1),
    media(2),
    media(3),
    media(4),
    media(5),
    media(6),
    media(7),
];

impl Settings {
    /// Checked `MEDIA` tokens, in page order.
    /// The heading over a row's section, as a catalog reference both
    /// launchers format: a module page's own heading, the media count, or
    /// the section's key.
    pub fn section_heading(&self, section: &str, row: Id) -> String {
        if section == super::modules::SECTION || section == super::modules::SECTION_NEXT {
            return self.section_text(row);
        }
        if section == MEDIA_SECTION {
            let count = self.media_tokens().len();
            return format!("{section}|count={count}|total={}", MEDIA.len());
        }
        section.to_owned()
    }
    pub fn media_tokens(&self) -> Vec<&'static str> {
        let value = self.value(Id::ScraperMedia);
        MEDIA
            .iter()
            .map(|m| m.0)
            .filter(|token| value.split(',').any(|t| t.trim() == *token))
            .collect()
    }
    pub(crate) fn text_input(id: Id) -> bool {
        matches!(
            id,
            Id::Nickname
                | Id::NetplayHost
                | Id::NetplayPort
                | Id::CustomServer
                | Id::SaveSyncAddress
                | Id::SaveSyncUser
        )
    }
    /// The saved passphrase of `ssid` was not there after all: ask for it.
    pub fn ask_wifi_password(&mut self, ssid: &str) {
        self.wifi_ssid = ssid.to_string();
        self.wifi_hidden = false;
        self.open_keyboard(Id::WifiSwitch, Mode::Secret, String::new());
    }
    pub(super) fn open_keyboard(&mut self, id: Id, mode: Mode, value: String) {
        let mut keyboard = Keyboard::new(mode, value);
        keyboard.max = match id {
            Id::Hidden => 32, // IEEE 802.11 SSID
            Id::CheevosAccount => 32,
            Id::CheevosWebKey | Id::RootPassword => 64,
            Id::WifiSwitch => 64, // WPA passphrase or hex key
            Id::Nickname => 32,   // RetroArch nickname
            Id::NetplayHost | Id::CustomServer => 253,
            _ => keyboard.max,
        };
        // Clearing a Netplay field restores its default; an open hidden network
        // has no password. Ports, addresses and SSIDs stay mandatory.
        keyboard.optional = matches!(id, Id::Nickname | Id::NetplayHost | Id::CustomServer)
            || (id == Id::WifiSwitch && self.wifi_hidden);
        self.keyboard = Some(keyboard);
        self.keyboard_target = Some(id);
        self.open(Page::Keyboard);
    }
    /// The network under the cursor on the Wi-Fi page.
    pub fn wifi_network(&self) -> Option<&super::Network> {
        (self.page() == Page::Wifi)
            .then(|| self.cursor.checked_sub(1))
            .flatten()
            .and_then(|n| self.networks.get(n))
    }
    /// The switch, the networks and the hidden network after them.
    pub fn wifi_rows(&self) -> usize {
        self.networks.len() + 2
    }
    pub(super) fn page_input(&mut self, button: Button) -> Option<Effect> {
        if self.connecting.is_some() {
            // Only the rejoin after the switch went on can be left: B switches
            // Wi-Fi off again, and the host ignores the join's late reply.
            if self.rejoining && button == Button::B {
                self.connecting = None;
                self.rejoining = false;
                self.pending = Some(Id::WifiSwitch);
                return Some(Effect::Set(Id::WifiSwitch, "0".into()));
            }
            return Some(Effect::None);
        }
        if let Some(effect) = self.storage_input(button) {
            return Some(effect);
        }
        if let Some(ssid) = self.confirm_forget.clone() {
            self.confirm_forget = None;
            return Some(if button != Button::A {
                Effect::None
            } else if self.page() == Page::Bluetooth {
                Effect::Bluetooth(Action::Forget, ssid)
            } else {
                Effect::Forget(ssid)
            });
        }
        match self.page() {
            Page::Keyboard => Some(self.keyboard_input(button)),
            Page::DateTime => self.datetime_input(button),
            Page::AccentColor => Some(self.custom_input(button)),
            Page::Wifi => self.wifi_input(button),
            Page::Bluetooth => self.bt_input(button),
            Page::Games => self.games_input(button),
            Page::MangohudItems => Some(self.mangohud_items_input(button)),
            Page::LauncherControls => self.launcher_controls_input(button),
            Page::Hotkeys => self.hotkeys_input(button),
            Page::Store | Page::StoreTheme | Page::Screens | Page::Screen => {
                self.store_input(button)
            }
            Page::Updates | Page::UpdatePackages => self.updates_input(button),
            Page::RaImport | Page::RaImportList => self.raimport_input(button),
            Page::RomsList => self.roms_list_input(button),
            Page::ReportText => self.report_text_input(button),
            Page::UsbAdapters => self.usb_input(button),
            Page::Bios => self.bios_input(button),
            Page::Image => self.image_input(button),
            Page::SaveSyncTarget => self.savesync_target_input(button),
            Page::SaveSyncConflict => self.savesync_conflict_input(button),
            Page::Diagnostics => self.diag_input(button),
            Page::Launcher | Page::System => self.launcher_input(button),
            Page::Compat => self.compat_input(button),
            Page::RemoteSupport => self.remote_input(button),
            Page::Power => self.battery_input(button),
            Page::LauncherLog => self.launcher_log_input(button),
            Page::Shortcuts => self.shortcuts_input(button),
            Page::Modules
            | Page::ModuleInfo
            | Page::Module(..)
            | Page::ModuleStore
            | Page::ModuleOffer => self.modules_input(button),
            _ => None,
        }
    }
    fn keyboard_input(&mut self, button: Button) -> Effect {
        if button == Button::B {
            self.keyboard = None;
            self.keyboard_target = None;
            self.error = None;
            return self.back();
        }
        let target = self.keyboard_target.expect("keyboard target");
        let Some(value) = self.keyboard.as_mut().and_then(|k| k.handle(button)) else {
            return Effect::None;
        };
        if target == Id::WifiSwitch && !value.is_empty() && !wpa_valid(&value) {
            self.fail(None, "settings.wpa_length".into());
            return Effect::None;
        }
        if target == Id::RootPassword && !super::storage::root_password_valid(&value) {
            self.fail(None, "settings.root_invalid".into());
            return Effect::None;
        }
        self.keyboard = None;
        self.keyboard_target = None;
        self.error = None;
        self.back();
        match target {
            id if Self::is_colour(id) => {
                if let Some(rgb) = parse_hex(&value) {
                    self.custom = super::Custom::from_rgb(rgb);
                }
                Effect::None
            }
            Id::Hidden => {
                self.wifi_ssid = value;
                self.wifi_hidden = true;
                self.open_keyboard(Id::WifiSwitch, Mode::Secret, String::new());
                Effect::None
            }
            Id::WifiSwitch => {
                self.connecting = Some(self.wifi_ssid.clone());
                Effect::Connect(self.wifi_ssid.clone(), value)
            }
            Id::ScraperAccount => {
                // A draft until the service accepts it and the login is saved.
                self.scrape.draft = value;
                self.open_keyboard(Id::ScraperPassword, Mode::Secret, String::new());
                Effect::None
            }
            Id::ScraperPassword => {
                self.scrape.verifying = true;
                Effect::Login(std::mem::take(&mut self.scrape.draft), value)
            }
            Id::RootPassword => {
                self.root_password_typed(value);
                Effect::None
            }
            Id::CheevosAccount | Id::CheevosPassword | Id::CheevosWebKey => {
                self.cheevos_typed(target, value)
            }
            Id::SaveSyncPassword => self.savesync_typed(value),
            Id::ModuleRow(_) => self.module_set(target, value),
            id => {
                self.pending = Some(id);
                Effect::Set(id, value)
            }
        }
    }
    fn wifi_input(&mut self, button: Button) -> Option<Effect> {
        let last = self.wifi_rows() - 1;
        let hidden = last;
        match button {
            Button::Up | Button::Down => {
                self.cursor = super::step(self.cursor, last + 1, button, self.held)
            }
            // X forgets a saved network (Config-wifi); Y refreshes anywhere.
            Button::X => {
                let network = self.wifi_network()?;
                if network.known || network.connected {
                    self.confirm_forget = Some(network.ssid.clone());
                }
            }
            Button::Y if self.value(Id::WifiSwitch) == "1" => return Some(Effect::Scan),
            Button::A if self.cursor == hidden => {
                self.wifi_hidden = true;
                self.open_keyboard(Id::Hidden, Mode::Text, String::new());
            }
            Button::A if self.cursor > 0 => {
                let network = self.wifi_network()?.clone();
                if network.connected {
                    return Some(Effect::None);
                }
                self.wifi_ssid = network.ssid.clone();
                self.wifi_hidden = false;
                match network.security.as_str() {
                    "open" => {
                        self.connecting = Some(network.ssid.clone());
                        return Some(Effect::Connect(network.ssid, String::new()));
                    }
                    // EAP and WEP need credentials this screen cannot collect.
                    "8021x" | "wep" => {
                        self.fail(None, "settings.wifi_unsupported".into());
                    }
                    // A network iwd already knows (switching back to it):
                    // its saved passphrase, not the keyboard again.
                    _ if network.known => {
                        self.connecting = Some(network.ssid.clone());
                        return Some(Effect::ConnectSaved(network.ssid));
                    }
                    _ => self.open_keyboard(Id::WifiSwitch, Mode::Secret, String::new()),
                }
            }
            // The toggle row uses the shared row handling.
            Button::A | Button::L | Button::R if self.cursor == 0 => return None,
            Button::B => return None,
            _ => {}
        }
        Some(Effect::None)
    }
    /// The choices on the Appearance page, drafts included.
    pub fn appearance(&self) -> Appearance {
        let text = |id| self.value(id).to_owned();
        Appearance {
            theme: text(Id::Theme),
            accent: text(Id::Accent),
            background: text(Id::Background),
            font: text(Id::Font),
            text_size: text(Id::TextSize),
            animations: crate::motion::Motion::parse(self.value(Id::Animations)),
            view: text(Id::View),
            font_weight: text(Id::FontWeight),
            battery_percent: text(Id::BatteryPercent),
            game_art: text(Id::GameArt),
            art_width: text(Id::ArtWidth),
            art_radius: text(Id::ArtRadius),
            switcher_curtain: text(Id::SwitcherCurtain),
            text_color: text(Id::TextColor),
            selected_text_color: text(Id::SelectedTextColor),
            secondary_color: text(Id::SecondaryColor),
            text_hints: text(Id::TextHints),
            system_background: text(Id::SystemBackground),
            options: self
                .base_theme
                .options()
                .iter()
                .filter_map(|o| Some((o.id.clone(), self.base_theme.choice(&o.id)?.to_owned())))
                .collect(),
        }
    }
    /// The option behind `Id::ThemeOption(n)`, with the choice in effect.
    pub(super) fn theme_option(&self, n: u8) -> Option<(&crate::theme::ThemeOption, &str)> {
        let option = self.base_theme.options().get(usize::from(n))?;
        Some((option, self.base_theme.choice(&option.id)?))
    }
    pub(super) fn theme_choices(&self, id: Id) -> Vec<String> {
        let Id::ThemeOption(n) = id else {
            return Vec::new();
        };
        self.theme_option(n)
            .map(|(o, _)| o.choices.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default()
    }
    /// The option's row: on Appearance while they are few, else on their page.
    pub(super) fn option_shown(&self, n: u8) -> bool {
        let count = self.base_theme.options().len();
        usize::from(n) < count && (self.page() == Page::ThemeOptions || count <= OPTION_ROWS)
    }
    /// The option's name in the interface language (its row's title).
    pub(super) fn option_name(&self, n: u8) -> Option<String> {
        let (option, _) = self.theme_option(n)?;
        option.name.get(self.value(Id::Language)).map(str::to_owned)
    }
    pub(super) fn choice_name(&self, n: u8, choice: &str, language: &str) -> String {
        self.theme_option(n)
            .and_then(|(o, _)| o.choices.iter().find(|c| c.id == choice))
            .and_then(|c| c.name.get(language))
            .unwrap_or(choice)
            .to_owned()
    }
    /// A draft choice of an option: the preview takes it at once.
    pub(super) fn choose_option(&mut self, n: u8, choice: String) {
        let mut options = self.appearance().options;
        if let Some(slot) = options.get_mut(usize::from(n)) {
            slot.1 = choice;
        }
        self.base_theme = self.base_theme.with_options(&options);
    }
    /// Every Appearance choice but the theme back to what the theme says.
    pub(super) fn restore_look(&mut self) {
        for id in Appearance::IDS.into_iter().filter(|id| *id != Id::Theme) {
            self.values.insert(id, id.default_value().into());
        }
        self.base_theme = self.base_theme.with_options(&[]);
    }
    /// Another theme, as a draft shown at once: it comes whole, as its
    /// author made it, the choices made over the last one dropped (as
    /// Restore does); the view is the theme's first.
    /// The host loaded the theme the page shows. Another theme than before
    /// opens with its own view: its `default_view` becomes the choice.
    pub fn theme_loaded(&mut self, theme: crate::Theme, dir: Option<std::path::PathBuf>) {
        let another = self.base_dir != dir;
        self.base_theme = theme;
        self.base_dir = dir;
        if another {
            let view = self.base_theme.default_view.clone();
            self.values.insert(Id::View, view);
        }
    }
    pub(super) fn choose_theme(&mut self, folder: String) -> Effect {
        if self.value(Id::Theme) != folder {
            self.restore_look();
        }
        self.values.insert(Id::Theme, folder.clone());
        Effect::Theme(folder)
    }
    /// B saves the draft only when something changed.
    pub(super) fn leave_appearance(&mut self) -> Effect {
        let changed = self.appearance() != self.appearance_saved;
        self.back();
        if changed {
            self.pending = Some(Id::Theme);
            Effect::Appearance
        } else {
            Effect::None
        }
    }
    /// A on rows that open something instead of changing a value.
    pub(super) fn activate(&mut self, id: Id) -> Option<Effect> {
        match id {
            id if Self::is_colour(id) => self.open_custom(id),
            Id::ThemeStore => return Some(self.open_store()),
            Id::BootScreen => return Some(self.open_screens()),
            Id::ModulesLink => self.open(Page::Modules),
            Id::InfoLink => self.open(Page::Info),
            Id::WifiLink => self.open(Page::Wifi),
            Id::BluetoothLink => self.open(Page::Bluetooth),
            Id::UsbAdaptersLink => return Some(self.open_usb_page()),
            Id::ShortcutsLink => self.open(Page::Shortcuts),
            Id::ToastsLink => self.open(Page::Toasts),
            Id::ClassicLink => self.open(Page::Classic),
            Id::ThemeOptionsLink => self.open(Page::ThemeOptions),
            // Every visit looks at the folder again.
            Id::RaImportLink => {
                self.raimport.found = None;
                self.open(Page::RaImport);
            }
            Id::NetplayLink => self.open(Page::Netplay),
            Id::ScraperLink => self.open(Page::Scraper),
            Id::MangohudLink => self.open(Page::Mangohud),
            Id::LauncherLink => self.open(Page::LauncherControls),
            Id::HotkeysLink => self.open(Page::Hotkeys),
            Id::ResumeLink => self.open(Page::Resume),
            Id::PowerLink => self.open(Page::Power),
            Id::IdleScreenLink => self.open(Page::IdleScreen),
            Id::InGameLink => self.open(Page::InGame),
            Id::PerformanceLink => self.open(Page::Performance),
            Id::ImageLink => self.open_image(),
            // Every visit reads the status again.
            Id::SaveSyncLink => {
                self.savesync.stale = true;
                self.open(Page::SaveSync);
            }
            id @ (Id::SaveSyncTargetLink
            | Id::SaveSyncNow
            | Id::SaveSyncConflicts
            | Id::SaveSyncPc
            | Id::SaveSyncCloud
            | Id::SaveSyncPassword
            | Id::SaveSyncTest) => return self.savesync_activate(id),
            Id::PadTestLink => self.open_joypad(),
            Id::RumbleLink => self.open(Page::Rumble),
            Id::LedsLink => self.open(Page::StickLeds),
            Id::RumbleTest => {
                self.pending = Some(id);
                return Some(Effect::Set(id, String::new()));
            }
            Id::MangohudItems => self.open(Page::MangohudItems),
            // Every visit looks at the card again.
            Id::Update => {
                self.updates.card_looked = false;
                self.open(Page::Updates);
            }
            Id::UpdateInstall => return Some(self.start_update()),
            Id::UpdateCard => return Some(self.ask_card_update()),
            Id::UpdateCheck => {
                self.updates.checking = true;
                self.updates.card_looked = false;
                return Some(Effect::CheckUpdates);
            }
            Id::ScraperMedia => self.open(Page::ScraperMedia),
            Id::MediaKind(n) => {
                let token = MEDIA[usize::from(n)].0;
                let mut chosen = self.media_tokens();
                if let Some(at) = chosen.iter().position(|t| *t == token) {
                    chosen.remove(at);
                } else {
                    chosen.push(token);
                }
                let next: Vec<_> = MEDIA
                    .iter()
                    .map(|m| m.0)
                    .filter(|t| chosen.contains(t))
                    .collect();
                self.pending = Some(Id::ScraperMedia);
                return Some(Effect::Set(
                    Id::ScraperMedia,
                    if next.is_empty() {
                        "none".into()
                    } else {
                        next.join(",")
                    },
                ));
            }
            // Signed in, the row signs out; another account needs that first.
            Id::ScraperAccount if !self.scrape.user.is_empty() => {
                self.scrape.verifying = true;
                return Some(Effect::ScraperLogout);
            }
            Id::ScraperAccount => {
                let user = self.scrape.draft.clone();
                self.open_keyboard(Id::ScraperAccount, Mode::Text, user);
            }
            // Everything back to what the chosen theme says.
            Id::Restore => self.restore_look(),
            Id::ScraperStart if self.scrape.running => return Some(Effect::CancelScrape),
            // Pending from the first press: a second A never starts a second job.
            Id::ScraperStart if self.scrape.starting => {}
            Id::ScraperStart => {
                self.scrape.outcome = None;
                self.scrape.starting = true;
                return Some(Effect::Scrape);
            }
            id if Self::text_input(id) => {
                let mode = if id == Id::NetplayPort {
                    Mode::Digits
                } else {
                    Mode::Text
                };
                self.open_keyboard(id, mode, self.value(id).to_owned());
            }
            id @ (Id::CheevosAccount
            | Id::CheevosWebKey
            | Id::CheevosWebKeyRemove
            | Id::CheevosRetry
            | Id::CheevosLogout) => return self.cheevos_activate(id),
            Id::RootPassword => self.open_keyboard(Id::RootPassword, Mode::Secret, String::new()),
            Id::DateTime => self.open_datetime(),
            // Every visit looks again.
            Id::BiosLink => {
                self.bios.systems = None;
                self.bios.from = (!self.games.name().is_empty()).then(|| {
                    (
                        self.games.name().to_owned(),
                        self.games.fullname().to_owned(),
                    )
                });
                self.open(Page::Bios);
            }
            id @ (Id::DiagLink | Id::ReportNow | Id::ReportSend) => return self.diag_activate(id),
            id @ (Id::CompatLink | Id::CompatDownload | Id::CompatReset) => {
                return self.compat_activate(id)
            }
            id @ (Id::ReportsLink | Id::ReportsView) => return self.reports_activate(id),
            id if id.remote() => return self.remote_activate(id),
            Id::BatteryReset => return Some(self.battery_activate()),
            id @ (Id::Resync
            | Id::PruneMissing
            | Id::ClearCovers
            | Id::HiddenSystems
            | Id::ClearRecent
            | Id::RestartLauncher
            | Id::RestoreLauncher
            | Id::LauncherLog
            | Id::LauncherVersion) => return self.launcher_activate(id),
            id => return self.storage_activate(id),
        }
        Some(Effect::None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{settings::network::Network, HintButton};
    fn network(ssid: &str, security: &str, known: bool) -> Network {
        Network {
            ssid: ssid.into(),
            security: security.into(),
            signal: 60,
            connected: false,
            known,
        }
    }
    fn wifi() -> Settings {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Wifi);
        state
    }
    #[test]
    fn root_password_is_confirmed_from_services_and_never_debug_printed() {
        use crate::{keyboard::Mode, settings::storage::Action};
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Network);
        state.cursor = state
            .visible_rows()
            .iter()
            .position(|r| r.id == Id::RootPassword)
            .unwrap();
        let ssh = state.row_of(Id::Ssh);
        assert_eq!(state.cursor, ssh + 1, "right below SSH");
        state.handle(Button::A);
        assert_eq!(state.page(), Page::Keyboard);
        assert_eq!(state.keyboard.as_ref().unwrap().mode, Mode::Secret);
        state.handle(Button::A);
        assert_eq!(state.handle(Button::Start), Effect::None);
        assert_eq!(state.page(), Page::Keyboard, "too short stays");
        assert!(state.error.is_some());
        for _ in 0..3 {
            state.handle(Button::A);
        }
        assert_eq!(state.handle(Button::Start), Effect::None);
        assert_eq!(state.page(), Page::Network);
        let effect = state.handle(Button::A);
        assert_eq!(effect, Effect::Storage(Action::RootPassword("qqqq".into())));
        assert!(!format!("{effect:?}").contains("qqqq"));
        assert!(state.storage.confirm.is_none());
    }
    #[test]
    fn password_entry_connects_and_blocks_input_until_the_reply() {
        let mut state = wifi();
        state.networks.push(network("Casa", "psk", false));
        state.cursor = 1;
        state.handle(Button::A);
        assert_eq!(state.page(), Page::Keyboard);
        for _ in 0..7 {
            state.handle(Button::A);
        }
        assert_eq!(state.handle(Button::Start), Effect::None);
        assert!(state.error.is_some());
        state.handle(Button::A);
        assert_eq!(
            state.handle(Button::Start),
            Effect::Connect("Casa".into(), "qqqqqqqq".into())
        );
        assert_eq!(state.page(), Page::Wifi);
        assert_eq!(state.connecting.as_deref(), Some("Casa"));
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::Wifi);
    }
    #[test]
    fn a_known_network_joins_with_its_saved_passphrase() {
        let mut state = wifi();
        state.networks.push(network("Casa", "psk", true));
        state.cursor = 1;
        assert_eq!(state.handle(Button::A), Effect::ConnectSaved("Casa".into()));
        assert_eq!(state.page(), Page::Wifi, "no keyboard for a saved network");
        assert_eq!(state.connecting.as_deref(), Some("Casa"));
        // None saved after all: the keyboard opens for that network.
        state.connecting = None;
        state.ask_wifi_password("Casa");
        assert_eq!(state.page(), Page::Keyboard);
    }
    #[test]
    fn the_switch_on_rejoin_waits_but_b_switches_wifi_off_again() {
        let mut state = wifi();
        state.connecting = Some("Casa".into());
        state.rejoining = true;
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.handle(Button::Down), Effect::None);
        assert_eq!(state.connecting.as_deref(), Some("Casa"), "still waiting");
        assert_eq!(
            state.handle(Button::B),
            Effect::Set(Id::WifiSwitch, "0".into())
        );
        assert!(state.connecting.is_none() && !state.rejoining);
        assert_eq!(state.pending, Some(Id::WifiSwitch));
        assert_eq!(state.page(), Page::Wifi);
    }
    #[test]
    fn a_confirmation_is_brief_silent_and_any_button_clears_it() {
        let mut state = wifi();
        state.fail(None, "settings.wifi_timeout".into());
        let errors = state.error_seq;
        state.note(crate::settings::network::about(
            "settings.wifi_joined",
            "Casa",
        ));
        assert!(state.brief);
        assert_eq!(state.error_seq, errors, "no error sound");
        assert_eq!(state.note_seq, 1);
        assert_eq!(
            state.error.as_ref().map(|e| e.1.as_str()),
            Some("settings.wifi_joined|name=Casa")
        );
        state.handle(Button::Down);
        assert!(state.error.is_none());
        state.fail(None, "settings.wifi_timeout".into());
        assert!(!state.brief, "a failure keeps its full time");
    }
    #[test]
    fn open_hidden_network_confirms_an_empty_password_with_start() {
        let mut state = wifi();
        state.cursor = state.wifi_rows() - 1;
        state.handle(Button::A);
        state.handle(Button::A);
        assert_eq!(state.handle(Button::Start), Effect::None);
        assert_eq!(state.keyboard_target, Some(Id::WifiSwitch));
        assert_eq!(
            state.handle(Button::Start),
            Effect::Connect("q".into(), String::new())
        );
    }
    #[test]
    fn forget_asks_first_and_unsupported_security_explains() {
        let mut state = wifi();
        state.networks.push(network("Old", "wep", true));
        state.cursor = 1;
        assert_eq!(state.handle(Button::X), Effect::None);
        assert_eq!(state.confirm_forget.as_deref(), Some("Old"));
        assert_eq!(state.handle(Button::A), Effect::Forget("Old".into()));
        state.handle(Button::A);
        assert_eq!(state.page(), Page::Wifi);
        assert_eq!(
            state.error.as_ref().map(|e| e.1.as_str()),
            Some("settings.wifi_unsupported")
        );
    }
    #[test]
    fn the_network_hub_opens_wifi_bluetooth_and_adapters_and_back() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Network);
        for (id, page) in [
            (Id::WifiLink, Page::Wifi),
            (Id::BluetoothLink, Page::Bluetooth),
            (Id::UsbAdaptersLink, Page::UsbAdapters),
        ] {
            state.cursor = state.row_of(id);
            state.handle(Button::A);
            assert_eq!(state.page(), page);
            assert_eq!(state.parent_page(), Page::Network);
            state.handle(Button::B);
            assert_eq!(state.page(), Page::Network);
            assert_eq!(state.cursor, state.row_of(id), "back on its link");
        }
        // The Wi-Fi list ends on the hidden network: nothing else below.
        state.cursor = state.row_of(Id::WifiLink);
        state.handle(Button::A);
        assert_eq!(state.wifi_rows(), 2);
    }
    #[test]
    fn internal_wifi_only_appears_when_the_adapter_is_addressable() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Network);
        assert!(!state
            .visible_rows()
            .iter()
            .any(|r| r.id == Id::InternalWifi));
        state.internal_wifi_available = true;
        assert_eq!(state.visible_rows()[1].id, Id::InternalWifi);
        assert_eq!(state.value(Id::InternalWifi), "1");
        state.cursor = 1;
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::InternalWifi, "0".into())
        );
        state.settle(Id::InternalWifi, Ok("0".into()));
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::InternalWifi, "1".into())
        );
    }
    #[test]
    fn the_hub_says_what_each_page_holds() {
        let catalog =
            crate::i18n::I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
        let mut state = Settings::default();
        assert_eq!(state.display_value(Id::WifiLink, &catalog), "Desligado ›");
        state.values.insert(Id::WifiSwitch, "1".into());
        state.networks.push(Network {
            connected: true,
            ..network("Casa", "psk", true)
        });
        assert_eq!(state.display_value(Id::WifiLink, &catalog), "Casa ›");
        state.values.insert(Id::BtSwitch, "1".into());
        assert_eq!(state.display_value(Id::BluetoothLink, &catalog), "Ligado ›");
        state.bt.push(crate::settings::bluetooth::Device {
            addr: "00:11".into(),
            name: "Pad".into(),
            kind: crate::settings::bluetooth::DeviceKind::Controller,
            paired: true,
            connected: true,
        });
        assert_eq!(
            state.display_value(Id::BluetoothLink, &catalog),
            "1 conectado ›"
        );
        assert_eq!(state.display_value(Id::UsbAdaptersLink, &catalog), "›");
    }
    #[test]
    fn netplay_fields_open_the_right_keyboard_mode() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Netplay);
        state.cursor = 1;
        state.handle(Button::A);
        assert_eq!(state.keyboard.as_ref().unwrap().mode, Mode::Text);
        assert_eq!(state.keyboard.as_ref().unwrap().max, 32);
        state.handle(Button::B);
        state.cursor = 3;
        state.handle(Button::A);
        assert_eq!(state.keyboard.as_ref().unwrap().mode, Mode::Digits);
    }
    #[test]
    fn scraper_login_asks_user_then_secret_password() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.scrape.available = true;
        state.open(Page::Scraper);
        state.cursor = 1;
        state.handle(Button::A);
        state.handle(Button::A);
        state.handle(Button::Start);
        assert_eq!(state.keyboard.as_ref().unwrap().mode, Mode::Secret);
        state.handle(Button::A);
        assert_eq!(
            state.handle(Button::Start),
            Effect::Login("q".into(), "q".into())
        );
        assert!(state.scrape.verifying);
        state.cursor = 5;
        assert_eq!(state.handle(Button::A), Effect::None);
    }
    #[test]
    fn unverified_login_never_replaces_the_shown_account() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.scrape.available = true;
        state.scrape.user = "saved".into();
        state.open(Page::Scraper);
        state.cursor = 1;
        let catalog = crate::i18n::I18n::default();
        assert_eq!(
            state.choice_text(Id::ScraperAccount, "", &catalog),
            catalog.text("settings.sign_out")
        );
        // Signed in, A signs out; the account stays shown until that is done.
        assert_eq!(state.handle(Button::A), Effect::ScraperLogout);
        assert!(state.scrape.verifying);
        assert!(state.keyboard.is_none());
        assert_eq!(state.scrape.user, "saved");
    }
    #[test]
    fn media_page_checks_and_unchecks_kinds_in_page_order() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.scrape.available = true;
        state.open(Page::Scraper);
        state.cursor = 3;
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.page(), Page::ScraperMedia);
        assert_eq!(state.visible_rows().len(), MEDIA.len());
        assert_eq!(state.media_tokens(), ["box", "screenshot", "wheel"]);
        assert_eq!(state.hints()[0].1, "settings.mark");
        // Checking the video adds it in page order, not at the end.
        state.cursor = 6;
        let set = |value: &str| Effect::Set(Id::ScraperMedia, value.into());
        assert_eq!(state.handle(Button::A), set("box,screenshot,wheel,video"));
        state.complete(Id::ScraperMedia, Ok("box,screenshot,wheel,video".into()));
        state.cursor = 1;
        assert_eq!(
            state.handle(Button::A),
            set("box,box3d,screenshot,wheel,video")
        );
        state.complete(Id::ScraperMedia, Ok("box,screenshot".into()));
        // L/R never toggle a check box; unchecking everything saves "none".
        assert_eq!(state.handle(Button::R), Effect::None);
        state.cursor = 0;
        assert_eq!(state.handle(Button::A), set("screenshot"));
        state.complete(Id::ScraperMedia, Ok("screenshot".into()));
        state.cursor = 3;
        assert_eq!(state.handle(Button::A), set("none"));
        state.complete(Id::ScraperMedia, Ok("none".into()));
        assert!(state.media_tokens().is_empty());
        // While a run is going the page only goes back.
        state.scrape.running = true;
        assert_eq!(state.hints().len(), 1);
        assert_eq!(state.handle(Button::A), Effect::None);
    }
    #[test]
    fn a_second_start_press_before_the_reply_starts_nothing() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.scrape.available = true;
        state.open(Page::Scraper);
        state.cursor = 5;
        assert_eq!(state.handle(Button::A), Effect::Scrape);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert!(state.scrape.starting);
    }
    #[test]
    fn netplay_text_fields_can_be_cleared_but_the_port_cannot() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.values.insert(Id::NetplayHost, "1".into());
        state.open(Page::Netplay);
        state.cursor = 2;
        state.handle(Button::A);
        state.handle(Button::Y);
        assert_eq!(
            state.handle(Button::Start),
            Effect::Set(Id::NetplayHost, String::new())
        );
        state.pending = None;
        state.cursor = 3;
        state.handle(Button::A);
        for _ in 0..5 {
            state.handle(Button::Y);
        }
        assert_eq!(state.handle(Button::Start), Effect::None);
    }
    #[test]
    fn y_refreshes_everywhere_and_x_forgets_only_saved_networks() {
        let mut state = wifi();
        state.values.insert(Id::WifiSwitch, "1".into());
        state.networks.push(network("Guest", "open", false));
        state.networks.push(network("Home", "psk", true));
        for cursor in 0..state.wifi_rows() {
            state.cursor = cursor;
            assert_eq!(state.handle(Button::Y), Effect::Scan);
            let forget = state
                .hints()
                .contains(&(HintButton::Key('X'), "settings.forget"));
            assert_eq!(forget, cursor == 2);
            assert!(state
                .hints()
                .contains(&(HintButton::Key('Y'), "settings.refresh")));
        }
        state.cursor = 1;
        assert_eq!(state.handle(Button::X), Effect::None);
        assert_eq!(state.confirm_forget, None);
        state.cursor = 2;
        assert_eq!(state.handle(Button::X), Effect::None);
        assert_eq!(state.confirm_forget.as_deref(), Some("Home"));
    }
    #[test]
    fn effect_debug_never_shows_passwords() {
        const SENTINEL: &str = "sentinel-p4ssw0rd";
        for effect in [
            Effect::Connect("Casa".into(), SENTINEL.into()),
            Effect::Login("user".into(), SENTINEL.into()),
        ] {
            let text = format!("{effect:?}");
            assert!(!text.contains(SENTINEL), "{text}");
            assert!(text.contains("<hidden>"));
        }
    }
}
