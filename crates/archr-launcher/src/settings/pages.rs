//! Settings effects owned by the network, regional and games pages.
use super::*;
use archr_scraper::{Credentials, Engine, Job, Media, Options, Stop};
use archr_ui::settings::network::{parse_scanlist, wpa_valid, Network};
use archr_ui::settings::MEDIA;
use std::os::unix::process::CommandExt;
use std::sync::atomic::Ordering;

/// wifictl's worst case: scan, connect, hidden-network retry and DHCP wait.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(150);

/// Known wifictl failures become locale keys; the raw text goes to the log.
fn wifi_error(error: String) -> String {
    log::warn!("Wi-Fi: {error}");
    if error.contains("no WiFi interface") {
        "settings.wifi_no_adapter".into()
    } else if error.contains("timed out") {
        "settings.wifi_timeout".into()
    } else if error.contains("passphrase") {
        "settings.wpa_length".into()
    } else {
        "settings.wifi_connect_failed".into()
    }
}
/// `iwctl station <dev> show` says State connected, to exactly `ssid`.
fn station_joined(show: &str, ssid: &str) -> bool {
    archr_ui::status::station_network(show).as_deref() == Some(ssid)
}
/// usbgadget exits 3 when the single OTG port hosts a device (Wi-Fi dongle or
/// gamepad) and when the gadget was never prepared; both leave the value as is.
/// "compat" exits 4 when no network gadget could be built: the function is off.
pub(super) fn usb_error(error: &str) -> String {
    if error.contains("exit status: 4") {
        "settings.usb_rebuild_failed".into()
    } else if !error.contains("exit status: 3") {
        error.into()
    } else if error.contains("not configured") {
        "settings.usb_unprepared".into()
    } else {
        "settings.usb_busy".into()
    }
}
/// A scraping job from the saved options. `only` names one system and ROM:
/// a forced "scrape again" of that game. Blocking file reads: worker only.
/// Which launcher the session opens (`full` or `minimal`); missing: full.
pub const LAUNCHER_UI: &str = "launcher.ui";

/// The Clássico draws no pictures: while it is the launcher, a scrape takes
/// the texts only, and the media chosen for the full launcher stay saved.
pub(crate) fn scrape_media(ui: Option<&str>, saved: &str) -> Vec<Media> {
    if ui == Some("minimal") {
        Vec::new()
    } else {
        Media::parse_list(saved)
    }
}

pub(crate) fn start_scrape(
    paths: &crate::paths::Paths,
    only: Option<(&str, std::path::PathBuf)>,
) -> Result<(Job, Vec<String>), String> {
    let cfg = SystemCfg::load(&paths.config).map_err(|e| e.to_string())?;
    let get = |id: Id| {
        cfg.get_setting(id.key(), None, None)
            .unwrap_or_else(|| id.default_value().into())
    };
    let engine = Engine::production(paths.cache.clone(), Credentials::load(&paths.store))
        .ok_or("settings.scraper_unavailable")?;
    let mut options = Options::new(&get(Id::Language));
    options.only_missing = get(Id::ScraperMissing) == "1";
    options.media = scrape_media(
        cfg.get_setting(LAUNCHER_UI, None, None).as_deref(),
        &get(Id::ScraperMedia),
    );
    options.systems = Some(get(Id::ScraperSystems))
        .filter(|s| !s.is_empty())
        .into_iter()
        .collect();
    if let Some((system, rom)) = only {
        options.systems = vec![system.to_owned()];
        options.game = Some(rom);
        options.force = true;
    }
    fs::create_dir_all(&paths.cache).map_err(|e| e.to_string())?;
    let systems = crate::worker::definitions(paths)?;
    let touched = systems
        .iter()
        .filter(|s| options.systems.is_empty() || options.systems.contains(&s.name))
        .filter(|s| archr_scraper::system_id(&s.name).is_some())
        .map(|s| s.name.clone())
        .collect();
    Ok((engine.start(systems, options), touched))
}
pub(crate) fn scrape_outcome(stop: Stop) -> &'static str {
    match stop {
        Stop::Completed => "settings.scrape_done",
        Stop::Cancelled => "settings.scrape_cancelled",
        Stop::Quota => "settings.scrape_quota",
        Stop::Auth => "settings.scrape_auth",
        Stop::Restricted => "settings.scrape_restricted",
        Stop::Outdated => "settings.scrape_outdated",
        Stop::Closed => "settings.scrape_closed",
        Stop::Network => "settings.scrape_network",
    }
}

impl Backend {
    /// Networks and the current address, refreshed together.
    pub(super) fn scan(&self) -> Result<(Vec<Network>, String), String> {
        let networks = self
            .command_with_timeout("wifictl", &["scanlist", "--detail"], super::SCAN_TIMEOUT)
            .map(|output| parse_scanlist(&output))
            .map_err(wifi_error)?;
        Ok((networks, self.address()))
    }
    pub(super) fn address(&self) -> String {
        info::ipv4_interface("wlan0").map_or_else(String::new, |(_, ip)| ip)
    }
    pub(super) fn connect(&self, ssid: &str, password: &str) -> Result<(), String> {
        if ssid.is_empty() || ssid.len() > 32 || ssid.contains(['\n', '\r', '\0']) {
            return Err("settings.wifi_connect_failed".into());
        }
        if !password.is_empty() && !wpa_valid(password) {
            return Err("settings.wpa_length".into());
        }
        // An explicit empty third argument is an open network; wifictl then
        // clears the saved key itself.
        if let Err(error) =
            self.command_with_timeout("wifictl", &["connect", ssid, password], CONNECT_TIMEOUT)
        {
            // iwd can join from the saved profile after wifictl gave up: the
            // answer is the radio's state, not the script's exit status.
            if !self.joined(ssid) {
                return Err(wifi_error(error));
            }
            log::warn!("Wi-Fi: joined {ssid:?} although {error}");
        }
        SystemCfg::set_many_and_save(
            &self.paths.config,
            &self.paths.lock,
            &[("wifi.ssid", ssid), ("wifi.key", password)],
        )
        .map_err(|e| e.to_string())
    }
    /// Joins a network iwd already knows with the passphrase iwd saved for
    /// it, so switching back to it never asks again; none saved is
    /// SAVED_KEY_MISSING, and the page asks for it.
    pub(super) fn connect_saved(&self, ssid: &str) -> Result<(), String> {
        let key = self
            .command("wifictl", &["saved-key", ssid])
            .ok()
            .map(|out| out.trim_end_matches(['\n', '\r']).to_string())
            .filter(|key| wpa_valid(key))
            .ok_or_else(|| SAVED_KEY_MISSING.to_string())?;
        self.connect(ssid, &key)
    }
    /// The station finished joining `ssid`: Station.State is "connected".
    /// Network.Connected (the scan list) is already true while connecting,
    /// before the handshake, so it cannot tell a wrong password apart.
    fn joined(&self, ssid: &str) -> bool {
        // The first wireless interface, as wifictl picks it.
        let Some(device) = fs::read_dir(self.paths.at("/sys/class/net"))
            .ok()
            .and_then(|dir| {
                dir.filter_map(Result::ok)
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .filter(|name| name.starts_with("wl"))
                    .min()
            })
        else {
            return false;
        };
        self.command_with_timeout(
            "iwctl",
            &["station", &device, "show"],
            Duration::from_secs(5),
        )
        .is_ok_and(|show| station_joined(&show, ssid))
    }
    pub(super) fn forget(&self, ssid: &str) -> Result<(), String> {
        if ssid.is_empty() || ssid.contains(['\n', '\r', '\0']) {
            return Err("settings.wifi_connect_failed".into());
        }
        // wifictl owns profile deletion and clears wifi.ssid/key when applicable.
        self.command("wifictl", &["forget", ssid])
            .map(|_| ())
            .map_err(wifi_error)
    }
    /// The saved network the Wi-Fi switch rejoins once on, unless netplay
    /// owns the radio (its network is not the saved one).
    pub(super) fn rejoin_target(&self) -> Option<String> {
        let cfg = self.cfg().ok()?;
        if cfg.get_setting("wifi.adhoc.enabled", None, None).as_deref() == Some("1") {
            return None;
        }
        cfg.get_setting("wifi.ssid", None, None)
            .filter(|ssid| !ssid.is_empty())
    }
    /// Joins the saved network with its saved key: two arguments, so wifictl
    /// reads the key from system.cfg and never asks for it again. `cancel`
    /// kills wifictl's whole process group.
    pub(super) fn rejoin(&self, ssid: &str, cancel: &AtomicBool) -> Result<(), String> {
        let Err(error) =
            self.command_until("wifictl", &["connect", ssid], None, CONNECT_TIMEOUT, cancel)
        else {
            return Ok(());
        };
        if cancel.load(Ordering::Relaxed) {
            return Err("settings.wifi_connect_failed".into());
        }
        if self.joined(ssid) {
            log::warn!("Wi-Fi: rejoined {ssid:?} although {error}");
            return Ok(());
        }
        match wifi_error(error) {
            adapter if adapter == "settings.wifi_no_adapter" => Err(adapter),
            // The profile and the key stay: only this attempt failed.
            _ => Err(archr_ui::settings::network::about(
                "settings.wifi_rejoin_failed",
                ssid,
            )),
        }
    }
    /// Like boot's background reconnect: the reply and the scan never wait for it.
    fn reconnect_detached(&self) {
        let mut command = Command::new(self.paths.at("/usr/bin/wifictl"));
        command
            .arg("connect")
            .process_group(0)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if let Some(root) = &self.paths.root {
            command.env("ARCHR_LAUNCHER_ROOT", root);
        }
        match crate::process::spawn(&mut command) {
            Ok(mut child) => {
                thread::spawn(move || child.wait());
            }
            Err(error) => log::warn!("Wi-Fi reconnect not started: {error}"),
        }
    }
    /// Cable, lease and address of the USB network; usbgadget owns them.
    pub(super) fn usb(&self) -> archr_ui::settings::network::Usb {
        archr_ui::settings::network::Usb::parse(
            &self.command("usbgadget", &["status"]).unwrap_or_default(),
        )
    }
    /// The device on the OTG port is a hub carrying the console's own Wi-Fi
    /// adapter (R45H: the only USB controller wires a hub with the adapter
    /// on it): the port stays in host mode for good, nothing to unplug.
    fn usb_internal_wifi(&self) -> bool {
        let Some(udc) = fs::read_dir(self.paths.at("/sys/class/udc"))
            .ok()
            .and_then(|dir| dir.filter_map(Result::ok).map(|e| e.file_name()).min())
        else {
            return false;
        };
        let hub = format!("/sys/class/udc/{}/device/usb1/1-1", udc.to_string_lossy());
        if self.read(&format!("{hub}/bDeviceClass")).trim() != "09" {
            return false;
        }
        let Ok(hub) = fs::canonicalize(self.paths.at(&hub)) else {
            return false;
        };
        fs::read_dir(self.paths.at("/sys/class/net"))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("wl"))
            .filter_map(|entry| fs::canonicalize(entry.path().join("device")).ok())
            .any(|device| device.starts_with(&hub))
    }
    /// The OTG port already serves a downstream device: the same sysfs state
    /// usbgadget checks before it refuses to leave host mode.
    fn usb_busy(&self) -> bool {
        let Some(udc) = fs::read_dir(self.paths.at("/sys/class/udc"))
            .ok()
            .and_then(|dir| dir.filter_map(Result::ok).map(|e| e.file_name()).min())
        else {
            return false;
        };
        let state = format!(
            "/sys/class/udc/{}/device/usb1/1-0:1.0/usb1-port1/state",
            udc.to_string_lossy()
        );
        self.read(&state).contains("configured")
    }
    /// `archr-keyboard list-*` prints "code Name" lines.
    pub(super) fn keyboard_names(&self, args: &[&str]) -> Vec<(String, String)> {
        self.command("archr-keyboard", args)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.trim().split_once(' '))
            .map(|(code, name)| (code.into(), name.trim().into()))
            .collect()
    }
    pub(super) fn internal_wifi(&self) -> Option<&'static str> {
        match self
            .command_with_timeout("wifictl", &["internal", "status"], Duration::from_secs(2))
            .as_deref()
        {
            Ok("on") => Some("1"),
            Ok("off") => Some("0"),
            _ => None,
        }
    }
    pub(super) fn update_internal_wifi(state: &mut Settings, value: Option<&str>) {
        if state.pending == Some(Id::InternalWifi) {
            return;
        }
        // A hotplug can insert or remove the row above the current selection.
        let focus = (state.page() == Page::Network
            && state.internal_wifi_available != value.is_some())
        .then(|| state.visible_rows().get(state.cursor).map(|row| row.id))
        .flatten();
        state.internal_wifi_available = value.is_some();
        if let Some(value) = value {
            state.values.insert(Id::InternalWifi, value.into());
        }
        if let Some(id) = focus {
            state.cursor = state.row_of(id);
        }
    }
    pub(super) fn load_pages(&self, cfg: &SystemCfg, state: &mut Settings) {
        for page in [
            Page::Wifi,
            Page::Bluetooth,
            Page::Network,
            Page::Netplay,
            Page::Scraper,
            Page::Appearance,
            Page::Achievements,
            Page::Updates,
        ] {
            for row in page.rows() {
                if !row.id.key().is_empty() {
                    if let Some(value) = cfg.get_setting(row.id.key(), None, None) {
                        state.values.insert(row.id, row.id.normalize(&value));
                    }
                }
            }
        }
        // The Games page's one launcher-wide row.
        if let Some(value) = cfg.get_setting(Id::PreviewVideo.key(), None, None) {
            state.values.insert(Id::PreviewVideo, value);
        }
        if let Ok(mode) = self.command("usbgadget", &[]) {
            state.values.insert(Id::UsbMode, mode);
        }
        state.usb = self.usb();
        let compat = if state.usb.compat { "1" } else { "0" };
        state.values.insert(Id::UsbCompat, compat.into());
        Self::update_internal_wifi(state, self.internal_wifi());
        state.usb_busy = self.usb_busy();
        state.usb_internal = state.usb_busy && self.usb_internal_wifi();
        state.access_ip = self.address();
        state.host = fs::read_to_string(self.paths.at("/proc/sys/kernel/hostname"))
            .map(|h| h.trim().to_owned())
            .unwrap_or_default();
        keyboard_choices(
            state,
            Id::KeyboardLayout,
            self.keyboard_names(&["list-layouts"]),
        );
        let layout = state.value(Id::KeyboardLayout).to_owned();
        let variants = self.keyboard_names(&["list-variants", &layout]);
        keyboard_choices(state, Id::KeyboardVariant, variants);
        state.scrape.available = archr_scraper::available();
        state.scrape.user = Credentials::load(&self.paths.store)
            .map(|c| c.user)
            .unwrap_or_default();
        let definitions = crate::worker::definitions(&self.paths).unwrap_or_default();
        state.games.systems = self.load_games(cfg, &definitions);
        state.vulkan_supported = crate::panfrost::vulkan(|p| self.paths.at(p));
        state.libmali_next = self.paths.at(crate::panfrost::MALI_VULKAN).exists();
        state.turbo_supported = turbo_supported(|p| self.paths.at(p));
        let mut systems = vec![String::new()];
        for system in definitions {
            if archr_scraper::system_id(&system.name).is_some() {
                state
                    .labels
                    .insert((Id::ScraperSystems, system.name.clone()), system.fullname);
                systems.push(system.name);
            }
        }
        state.options.insert(Id::ScraperSystems, systems);
        let mut themes = crate::appearance::theme_names(&self.paths);
        themes.push(state.value(Id::Theme).to_owned());
        themes.sort();
        themes.dedup();
        for theme in &themes {
            let (loaded, dir) = crate::appearance::load_theme(&self.paths, theme);
            if dir.is_some() || theme == "default" {
                state.theme_names.insert(theme.clone(), loaded.name);
            }
        }
        state.options.insert(Id::Theme, themes);
    }
    /// One locked, atomic publish for all the page's choices.
    pub(super) fn save_appearance(&self, choices: &[(String, String)]) -> Result<(), String> {
        let entries: Vec<_> = choices
            .iter()
            .map(|(key, v)| (key.as_str(), v.as_str()))
            .collect();
        SystemCfg::set_many_and_save(&self.paths.config, &self.paths.lock, &entries)
            .map_err(|e| e.to_string())
    }
    /// Blocking login check; the login is stored only once the service accepts it.
    pub(super) fn login(&self, user: &str, password: &str) -> Result<(String, usize), String> {
        // The site takes the e-mail address, the API only the user name:
        // say so, instead of the server's "wrong user or password".
        if user.contains('@') {
            return Err("settings.scrape_email".into());
        }
        let creds = Credentials {
            user: user.trim().into(),
            password: password.into(),
        };
        let engine = Engine::production(self.paths.cache.clone(), Some(creds.clone()))
            .ok_or("settings.scraper_unavailable")?;
        self.save_login(&engine, creds)
    }
    /// Forgets the saved ScreenScraper login.
    pub(super) fn scraper_logout(&self) -> Result<(), String> {
        Credentials::clear(&self.paths.store).map_err(|e| e.to_string())
    }
    /// Any refusal or failure leaves the saved login as it was.
    fn save_login(&self, engine: &Engine, creds: Credentials) -> Result<(String, usize), String> {
        let info = engine
            .verify()
            .map_err(|stop| scrape_outcome(stop).to_owned())?;
        fs::create_dir_all(&self.paths.store).map_err(|e| e.to_string())?;
        creds.save(&self.paths.store).map_err(|e| e.to_string())?;
        Ok((creds.user, info.threads))
    }
    /// Starts the engine's own background job from the saved options; also
    /// names the systems whose art may change.
    pub(super) fn scrape(&self) -> Result<(Job, Vec<String>), String> {
        start_scrape(&self.paths, None)
    }
    pub(super) fn apply_page(&self, id: Id, value: &str) -> Option<Result<String, String>> {
        if !matches!(
            id,
            Id::WifiSwitch
                | Id::InternalWifi
                | Id::BtSwitch
                | Id::Ssh
                | Id::Samba
                | Id::Http
                | Id::Adhoc
                | Id::Player
                | Id::Channel
                | Id::UsbMode
                | Id::UsbCompat
                | Id::KeyboardLayout
                | Id::KeyboardVariant
                | Id::ClockFormat
                | Id::NetplayEnabled
                | Id::Nickname
                | Id::NetplayHost
                | Id::NetplayPort
                | Id::Relay
                | Id::CustomServer
                | Id::OnlyRelay
                | Id::MissingGames
                | Id::ScraperSystems
                | Id::ScraperMedia
                | Id::ScraperMissing
                | Id::PreviewVideo
                | Id::Automount
                | Id::MergedStorage
                | Id::UpdateChannel
                | Id::UpdateBoot
                | Id::UpdateNotify
                | Id::ModulesAuto
                | Id::ResumeBoot
                | Id::ResumeWait
                | Id::ClassicPalette
                | Id::ClassicLargeText
                | Id::ClassicSounds
                | Id::ClassicGamesView
                | Id::ClassicSystemsView
                | Id::Toasts
                | Id::ToastsPosition
                | Id::ToastsDuration
                | Id::ToastsUpdates
                | Id::ToastsNetwork
                | Id::ToastsStorage
                | Id::ToastsErrors
                | Id::IdleAfter
                | Id::IdleBrightness
                | Id::IdleBackground
                | Id::IdleClock
                | Id::IdleDate
                | Id::IdleWeather
                | Id::IdleStatus
                | Id::IdleMusic
                | Id::IdleLastGame
                | Id::SwitcherCount
                | Id::ResumeStandalone
                | Id::BatteryCritical
                | Id::BatteryLow
                | Id::ShutdownDelay
                | Id::GameWifi
                | Id::GameBluetooth
                | Id::GameSharing
                | Id::GameSsh
                | Id::MemoryZram
                | Id::MemoryRamPlus
                | Id::MemoryGuard
                | Id::ShowEmpty
                | Id::OpenAt
        ) {
            return None;
        }
        let result = (|| -> Result<String, String> {
            let choices = id.choices();
            match id {
                _ if !choices.is_empty() && !choices.contains(&value) => {
                    Err("Invalid option".into())
                }
                Id::Ssh | Id::Samba | Id::Http => self.service(id, value),
                // archr-bluetooth persists its own key.
                Id::BtSwitch => self.bt_switch(value == "1").map(|()| value.into()),
                // The system helper persists the USB identity and switch together.
                Id::InternalWifi => {
                    self.command(
                        "wifictl",
                        &["internal", if value == "1" { "on" } else { "off" }],
                    )
                    .map_err(wifi_error)?;
                    Ok(value.into())
                }
                Id::WifiSwitch => {
                    self.command(
                        "wifictl",
                        &[if value == "1" { "enable" } else { "disable" }],
                    )
                    .map_err(wifi_error)?;
                    self.save(id, value)?;
                    // The saved network is rejoined on the Wi-Fi lane, where the
                    // page follows it (`rejoin`); a netplay network stays detached.
                    let cfg = self.cfg()?;
                    if value == "1"
                        && cfg.get_setting("wifi.ssid", None, None).is_some()
                        && cfg.get_setting("wifi.adhoc.enabled", None, None).as_deref() == Some("1")
                    {
                        self.reconnect_detached();
                    }
                    Ok(value.into())
                }
                Id::Adhoc | Id::Player | Id::Channel => {
                    // wifictl reads this key directly; reconnect after publishing.
                    self.save(id, value)?;
                    if self
                        .cfg()?
                        .get_setting("wifi.enabled", None, None)
                        .as_deref()
                        == Some("1")
                    {
                        self.command_with_timeout("wifictl", &["reconnect"], CONNECT_TIMEOUT)
                            .map_err(wifi_error)?;
                    }
                    Ok(value.into())
                }
                Id::UsbMode => self
                    .command("usbgadget", &[value])
                    .map(|_| value.into())
                    .map_err(|e| usb_error(&e)),
                // Rebuilding the gadget restarts an active network mode.
                Id::UsbCompat => self
                    .command("usbgadget", &["compat", value])
                    .map(|_| value.into())
                    .map_err(|e| usb_error(&e)),
                Id::KeyboardLayout | Id::KeyboardVariant => {
                    let cfg = self.cfg()?;
                    let layout = if id == Id::KeyboardLayout {
                        value.to_owned()
                    } else {
                        cfg.get_setting(Id::KeyboardLayout.key(), None, None)
                            .unwrap_or_else(|| "us".into())
                    };
                    let variant = if id == Id::KeyboardVariant { value } else { "" };
                    if !valid_xkb(&layout) || !valid_xkb(variant) {
                        return Err("Invalid keyboard layout".into());
                    }
                    // One sway transaction; clear the variant first so the old
                    // one never compiles with the new layout. Sway strips the
                    // quotes of "" and receives an empty variant.
                    let mut sway = format!("input * xkb_variant \"\"; input * xkb_layout {layout}");
                    if !variant.is_empty() {
                        sway += &format!("; input * xkb_variant {variant}");
                    }
                    self.command("swaymsg", &[&sway])?;
                    // archr-keyboard owns system.kblayout and system.kbvariant.
                    self.command("archr-keyboard", &["set", &layout, variant])?;
                    Ok(value.into())
                }
                Id::NetplayPort => {
                    if value.parse::<u16>().is_ok_and(|port| port > 0) {
                        self.save(id, value).map(|_| value.into())
                    } else {
                        Err("Invalid port".into())
                    }
                }
                Id::Nickname => {
                    use crate::handoff::{nick_char, NICK_MAX};
                    if value.len() <= NICK_MAX && value.chars().all(nick_char) {
                        self.save(id, value).map(|_| value.into())
                    } else {
                        Err("settings.invalid_nickname".into())
                    }
                }
                Id::NetplayHost | Id::CustomServer => {
                    if value.len() <= 253
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
                    {
                        self.save(id, value).map(|_| value.into())
                    } else {
                        Err("settings.invalid_address".into())
                    }
                }
                Id::ScraperMedia => {
                    let tokens: Vec<_> = value.split(',').collect();
                    if value == "none"
                        || Media::parse_list(value).len() == tokens.len()
                            && tokens.iter().all(|t| MEDIA.iter().any(|m| m.0 == *t))
                    {
                        self.save(id, value).map(|_| value.into())
                    } else {
                        Err("Invalid option".into())
                    }
                }
                Id::MergedStorage => self.unify(value),
                // One row for both of archr-fake-suspend's delays: with a
                // game the game is saved before the power off.
                Id::ShutdownDelay => SystemCfg::set_many_and_save(
                    &self.paths.config,
                    &self.paths.lock,
                    &[
                        (id.key(), value),
                        ("system.shutdown_delay_running_game", value),
                    ],
                )
                .map(|()| value.into())
                .map_err(|e| e.to_string()),
                Id::ScraperSystems => {
                    if value.is_empty() || archr_scraper::system_id(value).is_some() {
                        self.save(id, value).map(|_| value.into())
                    } else {
                        Err("Invalid option".into())
                    }
                }
                _ => self.save(id, value).map(|_| value.into()),
            }
        })();
        Some(result)
    }
    /// Marker names and unit lists mirror the distribution's `daemons/*` scripts.
    fn service(&self, id: Id, value: &str) -> Result<String, String> {
        let (marker, units): (&str, &[&str]) = match id {
            Id::Ssh => ("sshd.conf", &["sshd.service"]),
            Id::Samba => (
                "smb.conf",
                &["nmbd.service", "smbd.service", "wsdd2.service"],
            ),
            // The marker keeps the name of the server the panel replaced: a
            // console that had it on goes on with the panel.
            Id::Http => ("simplehttp.conf", &["archr-panel.service"]),
            _ => unreachable!(),
        };
        let marker = self.paths.at(&format!("/var/lib/archr/services/{marker}"));
        if value == "1" {
            fs::create_dir_all(marker.parent().expect("marker parent"))
                .map_err(|e| e.to_string())?;
            fs::write(&marker, "").map_err(|e| e.to_string())?;
            for (n, unit) in units.iter().enumerate() {
                if let Err(error) = self.command("systemctl", &["start", unit]) {
                    // Never leave half a service running.
                    for started in units[..n].iter().rev() {
                        let _ = self.command("systemctl", &["stop", started]);
                    }
                    let _ = fs::remove_file(&marker);
                    return Err(error);
                }
            }
        } else {
            for unit in units.iter().rev() {
                self.command("systemctl", &["stop", unit])?;
            }
            if marker.exists() {
                fs::remove_file(&marker).map_err(|e| e.to_string())?;
            }
        }
        self.save(id, value)?;
        Ok(value.into())
    }
}
/// Names label the codes; the current value and "default variant" stay choosable.
pub(super) fn keyboard_choices(state: &mut Settings, id: Id, names: Vec<(String, String)>) {
    let mut codes = vec![state.value(id).to_owned()];
    if id == Id::KeyboardVariant {
        codes.push(String::new());
    }
    for (code, name) in names {
        state.labels.insert((id, code.clone()), name);
        codes.push(code);
    }
    codes.sort();
    codes.dedup();
    state.options.insert(id, codes);
}
fn valid_xkb(value: &str) -> bool {
    value.len() <= 32
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_classic_scrapes_texts_only_and_keeps_the_saved_media() {
        assert!(scrape_media(Some("minimal"), "box,video").is_empty());
        assert_eq!(scrape_media(Some("full"), "box").len(), 1);
        assert_eq!(scrape_media(None, "box,wheel").len(), 2);
    }
    #[test]
    fn the_classic_views_are_saved_and_refused_when_unknown() {
        let (_root, paths) = fixture("");
        let backend = Backend::new(paths.clone());
        for (id, value) in [
            (Id::ClassicSystemsView, "carousel"),
            (Id::ClassicGamesView, "carousel"),
        ] {
            assert_eq!(backend.apply(id, value), Ok(value.to_owned()));
            let cfg = SystemCfg::load(&paths.config).unwrap();
            assert_eq!(
                cfg.get_setting(id.key(), None, None).as_deref(),
                Some(value)
            );
        }
        assert!(backend.apply(Id::ClassicSystemsView, "shelf").is_err());
        let cfg = SystemCfg::load(&paths.config).unwrap();
        assert_eq!(
            cfg.get_setting("launcher.mini.systems_view", None, None)
                .as_deref(),
            Some("carousel")
        );
    }
    use std::os::unix::fs::PermissionsExt;
    fn fixture(config: &str) -> (tempfile::TempDir, Paths) {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(root.path().to_owned()));
        fs::create_dir_all(paths.at("/usr/bin")).unwrap();
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        fs::create_dir_all(paths.lock.parent().unwrap()).unwrap();
        fs::write(&paths.config, config).unwrap();
        (root, paths)
    }
    /// A fixture command that appends its arguments, one call per line.
    fn recorder(root: &tempfile::TempDir, paths: &Paths, name: &str, body: &str) {
        let script = paths.at(&format!("/usr/bin/{name}"));
        fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"{name} $*\" >> {}\n{body}\n",
                root.path().join("calls").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn calls(root: &tempfile::TempDir) -> String {
        fs::read_to_string(root.path().join("calls")).unwrap_or_default()
    }
    #[test]
    fn a_hub_with_the_wifi_adapter_on_the_otg_port_is_the_internal_wifi() {
        let (root, paths) = fixture("");
        let r = root.path();
        // R45H: the only USB controller, a hub on its port, the adapter on it.
        let hub = r.join("sys/devices/platform/ff300000.usb/usb1/1-1");
        fs::create_dir_all(hub.join("1-1.3/net-dev")).unwrap();
        fs::create_dir_all(r.join("sys/devices/platform/ff300000.usb/usb1/1-0:1.0/usb1-port1"))
            .unwrap();
        fs::write(
            r.join("sys/devices/platform/ff300000.usb/usb1/1-0:1.0/usb1-port1/state"),
            "configured\n",
        )
        .unwrap();
        fs::write(hub.join("bDeviceClass"), "09\n").unwrap();
        fs::create_dir_all(r.join("sys/class/udc/ff300000.usb")).unwrap();
        std::os::unix::fs::symlink(
            r.join("sys/devices/platform/ff300000.usb"),
            r.join("sys/class/udc/ff300000.usb/device"),
        )
        .unwrap();
        fs::create_dir_all(r.join("sys/class/net/wlan0")).unwrap();
        std::os::unix::fs::symlink(
            hub.join("1-1.3/net-dev"),
            r.join("sys/class/net/wlan0/device"),
        )
        .unwrap();
        let backend = Backend::new(paths.clone());
        assert!(backend.usb_busy());
        assert!(backend.usb_internal_wifi());
        // A gamepad plugged in (no hub, no adapter on it): just busy.
        fs::write(hub.join("bDeviceClass"), "00\n").unwrap();
        assert!(backend.usb_busy());
        assert!(!backend.usb_internal_wifi());
        // A hub the user plugged, the adapter elsewhere: not the internal one.
        fs::write(hub.join("bDeviceClass"), "09\n").unwrap();
        fs::remove_file(r.join("sys/class/net/wlan0/device")).unwrap();
        fs::create_dir_all(r.join("sys/devices/platform/other/net-dev")).unwrap();
        std::os::unix::fs::symlink(
            r.join("sys/devices/platform/other/net-dev"),
            r.join("sys/class/net/wlan0/device"),
        )
        .unwrap();
        assert!(!backend.usb_internal_wifi());
    }
    #[test]
    fn launcher_page_settings_are_saved_and_read_back() {
        let (_root, paths) = fixture("");
        let backend = Backend::new(paths.clone());
        assert_eq!(backend.apply_page(Id::ShowEmpty, "1"), Some(Ok("1".into())));
        assert_eq!(
            backend.apply_page(Id::OpenAt, "game"),
            Some(Ok("game".into()))
        );
        assert!(backend.apply_page(Id::OpenAt, "nowhere").unwrap().is_err());
        let state = backend.load().unwrap();
        assert_eq!(state.value(Id::ShowEmpty), "1");
        assert_eq!(state.value(Id::OpenAt), "game");
    }
    #[test]
    fn ssh_toggle_prepares_marker_starts_unit_then_persists() {
        let (root, paths) = fixture("ssh.enabled=0\n");
        recorder(&root, &paths, "systemctl", "");
        let backend = Backend::new(paths.clone());
        assert_eq!(backend.apply_page(Id::Ssh, "1"), Some(Ok("1".into())));
        assert_eq!(calls(&root), "systemctl start sshd.service\n");
        assert!(paths.at("/var/lib/archr/services/sshd.conf").exists());
        assert_eq!(
            SystemCfg::load(&paths.config)
                .unwrap()
                .get_setting("ssh.enabled", None, None)
                .as_deref(),
            Some("1")
        );
    }
    #[test]
    fn failed_samba_start_stops_units_already_started() {
        let (root, paths) = fixture("samba.enabled=0\n");
        recorder(
            &root,
            &paths,
            "systemctl",
            "[ \"$2\" = smbd.service ] && exit 1\nexit 0",
        );
        let backend = Backend::new(paths.clone());
        assert!(backend.apply_page(Id::Samba, "1").unwrap().is_err());
        assert_eq!(
            calls(&root),
            "systemctl start nmbd.service\nsystemctl start smbd.service\nsystemctl stop nmbd.service\n"
        );
        assert!(!paths.at("/var/lib/archr/services/smb.conf").exists());
    }
    #[test]
    fn open_network_passes_explicit_empty_password_argument() {
        let (root, paths) = fixture("wifi.ssid=\nwifi.key=\n");
        let command = paths.at("/usr/bin/wifictl");
        fs::write(
            &command,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$#\" \"$1\" \"$2\" \"$3\" > {}\n",
                root.path().join("called").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&command, fs::Permissions::from_mode(0o755)).unwrap();
        let backend = Backend::new(paths);
        backend.connect("Guest", "").unwrap();
        assert_eq!(
            fs::read_to_string(root.path().join("called")).unwrap(),
            "3\nconnect\nGuest\n\n"
        );
    }
    #[test]
    fn a_failed_connect_counts_only_once_the_station_is_connected_to_it() {
        // wifictl gave up (exit 1). iwd's Network.Connected is already true
        // while the station is still connecting (wrong password, pending
        // handshake): the scan list says connected, Station.State does not.
        let (root, paths) = fixture("wifi.ssid=\nwifi.key=\n");
        fs::create_dir_all(paths.at("/sys/class/net/usb0")).unwrap();
        fs::create_dir_all(paths.at("/sys/class/net/wlan0")).unwrap();
        recorder(
            &root,
            &paths,
            "wifictl",
            "[ \"$1\" = connect ] && exit 1\nprintf 'Casa\\tpsk\\t80\\t1\\t1\\n'",
        );
        let station = root.path().join("station");
        recorder(
            &root,
            &paths,
            "iwctl",
            // Only shell builtins: the fixture's PATH has no cat.
            &format!(
                "while IFS= read -r l; do printf '%s\\n' \"$l\"; done < {}",
                station.display()
            ),
        );
        let show = |state: &str, network: &str| {
            // iwctl colors its table; the values are padded columns.
            let text = format!(
                "\x1b[1;90m  Settable  Property   Value\x1b[0m\n\
                 \x20           State                 {state}          \n\
                 \x20           Connected network     {network}        \n\
                 \x20           ConnectedBss          bc:1a:e4:63:12:64\n"
            );
            fs::write(&station, text).unwrap();
        };
        let backend = Backend::new(paths.clone());
        let saved = || {
            SystemCfg::load(&paths.config)
                .unwrap()
                .get("wifi", None, "ssid")
                .unwrap_or_default()
        };
        let failed = Err("settings.wifi_connect_failed".into());
        show("connecting", "Casa");
        assert_eq!(backend.connect("Casa", "12345678"), failed);
        assert_eq!(saved(), "", "an unverified password is never saved");
        assert_eq!(
            calls(&root),
            "wifictl connect Casa 12345678\niwctl station wlan0 show\n"
        );
        show("connected", "Casa 5G");
        assert_eq!(backend.connect("Casa", "12345678"), failed);
        show("connected", "Casa");
        assert_eq!(backend.connect("Casa", "12345678"), Ok(()));
        assert_eq!(saved(), "Casa");
    }
    #[test]
    fn wifictl_failures_become_locale_keys() {
        for (raw, key) in [
            (
                "wifictl: exit status: 1; wifictl: no WiFi interface",
                "settings.wifi_no_adapter",
            ),
            ("wifictl: command timed out", "settings.wifi_timeout"),
            (
                "wifictl: exit status: 2; wifictl: passphrase has 5 bytes",
                "settings.wpa_length",
            ),
            ("wifictl: exit status: 1; ", "settings.wifi_connect_failed"),
        ] {
            assert_eq!(wifi_error(raw.into()), key);
        }
        let (_root, paths) = fixture("");
        assert_eq!(
            Backend::new(paths).connect(&"x".repeat(33), ""),
            Err("settings.wifi_connect_failed".into())
        );
    }
    #[test]
    fn internal_wifi_keeps_the_toggle_after_deauthorization() {
        let (root, paths) = fixture("wifi.enabled=1\nwifi.ssid=Casa\n");
        recorder(&root, &paths, "wifictl", "echo off");
        let backend = Backend::new(paths.clone());
        let mut state = Settings::default();
        Backend::update_internal_wifi(&mut state, backend.internal_wifi());
        assert!(state.internal_wifi_available);
        assert_eq!(state.value(Id::InternalWifi), "0");
        assert_eq!(
            backend.apply_page(Id::InternalWifi, "1"),
            Some(Ok("1".into()))
        );
        assert_eq!(
            calls(&root),
            "wifictl internal status\nwifictl internal on\n"
        );
        assert_eq!(
            fs::read_to_string(&paths.config).unwrap(),
            "wifi.enabled=1\nwifi.ssid=Casa\n"
        );
        recorder(&root, &paths, "wifictl", "exit 1");
        Backend::update_internal_wifi(&mut state, backend.internal_wifi());
        assert!(!state.internal_wifi_available);
        assert!(backend.apply_page(Id::InternalWifi, "0").unwrap().is_err());
    }
    #[test]
    fn enabling_wifi_leaves_the_rejoin_to_the_wifi_lane_but_netplay_stays_detached() {
        let (root, paths) = fixture("wifi.ssid=Casa\n");
        recorder(
            &root,
            &paths,
            "wifictl",
            "[ \"$1\" = connect ] && sleep 3\nexit 0",
        );
        let backend = Backend::new(paths.clone());
        let started = std::time::Instant::now();
        assert_eq!(
            backend.apply_page(Id::WifiSwitch, "1"),
            Some(Ok("1".into()))
        );
        assert!(started.elapsed() < Duration::from_secs(2));
        thread::sleep(Duration::from_millis(300));
        assert_eq!(calls(&root), "wifictl enable\n");
        assert_eq!(backend.rejoin_target().as_deref(), Some("Casa"));
        // Netplay's network is not the saved one: boot's detached reconnect.
        fs::write(&paths.config, "wifi.ssid=Casa\nwifi.adhoc.enabled=1\n").unwrap();
        fs::remove_file(root.path().join("calls")).unwrap();
        assert_eq!(
            backend.apply_page(Id::WifiSwitch, "1"),
            Some(Ok("1".into()))
        );
        assert!(started.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(300));
        assert_eq!(calls(&root), "wifictl enable\nwifictl connect\n");
        assert_eq!(backend.rejoin_target(), None);
        fs::write(&paths.config, "wifi.ssid=\n").unwrap();
        assert_eq!(backend.rejoin_target(), None);
    }
    #[test]
    fn a_rejoin_uses_the_saved_key_and_a_failure_says_it_is_still_saved() {
        let (root, paths) = fixture("wifi.ssid=Casa\nwifi.key=12345678\n");
        recorder(&root, &paths, "wifictl", "exit 1");
        let backend = Backend::new(paths.clone());
        assert_eq!(
            backend.rejoin("Casa", &AtomicBool::new(false)),
            Err("settings.wifi_rejoin_failed|name=Casa".into())
        );
        // Two arguments: wifictl takes the key from system.cfg.
        assert_eq!(calls(&root), "wifictl connect Casa\n");
        let saved = SystemCfg::load(&paths.config).unwrap();
        assert_eq!(
            saved.get_setting("wifi.ssid", None, None).as_deref(),
            Some("Casa")
        );
        assert_eq!(
            saved.get_setting("wifi.key", None, None).as_deref(),
            Some("12345678")
        );
        recorder(
            &root,
            &paths,
            "wifictl",
            "echo 'wifictl: no WiFi interface' >&2\nexit 1",
        );
        assert_eq!(
            backend.rejoin("Casa", &AtomicBool::new(false)),
            Err("settings.wifi_no_adapter".into())
        );
        recorder(&root, &paths, "wifictl", "exit 0");
        assert_eq!(backend.rejoin("Casa", &AtomicBool::new(false)), Ok(()));
    }
    #[test]
    fn keyboard_layout_clears_variant_in_one_sway_command_then_persists_through_script() {
        let (root, paths) = fixture("system.kblayout=br\nsystem.kbvariant=abnt2\n");
        recorder(&root, &paths, "swaymsg", "");
        recorder(&root, &paths, "archr-keyboard", "");
        let backend = Backend::new(paths);
        assert_eq!(
            backend.apply_page(Id::KeyboardLayout, "us"),
            Some(Ok("us".into()))
        );
        assert_eq!(
            calls(&root),
            "swaymsg input * xkb_variant \"\"; input * xkb_layout us\narchr-keyboard set us \n"
        );
    }
    #[test]
    fn an_email_address_is_answered_before_asking_the_server() {
        let (_root, paths) = fixture("");
        let backend = Backend::new(paths.clone());
        assert_eq!(
            backend.login("someone@example.com", "secret"),
            Err("settings.scrape_email".into())
        );
        assert!(!paths.store.join("scraper.toml").exists());
    }
    #[test]
    fn scraper_stays_disabled_without_the_build_credential() {
        let (_root, paths) = fixture("");
        let backend = Backend::new(paths.clone());
        let mut state = Settings::default();
        backend.load_pages(&SystemCfg::load(&paths.config).unwrap(), &mut state);
        assert_eq!(state.scrape.available, archr_scraper::available());
        if !archr_scraper::available() {
            assert_eq!(
                backend.login("user", "secret"),
                Err("settings.scraper_unavailable".into())
            );
            assert!(backend.scrape().is_err());
            assert!(!paths.store.join("scraper.toml").exists());
        }
    }
    #[test]
    fn media_choices_are_scraper_kinds_and_only_known_lists_are_saved() {
        let tokens: Vec<_> = MEDIA.iter().map(|m| m.0).collect();
        assert_eq!(Media::parse_list(&tokens.join(",")), Media::ALL);
        let (_root, paths) = fixture("");
        let backend = Backend::new(paths.clone());
        for bad in ["box,bogus", "box,box", "Box", ""] {
            assert!(
                backend.apply_page(Id::ScraperMedia, bad).unwrap().is_err(),
                "{bad}"
            );
        }
        for good in ["none", "box,video,manual"] {
            assert_eq!(
                backend.apply_page(Id::ScraperMedia, good),
                Some(Ok(good.into()))
            );
        }
        let saved =
            SystemCfg::load(&paths.config)
                .unwrap()
                .get_setting(Id::ScraperMedia.key(), None, None);
        assert_eq!(saved.as_deref(), Some("box,video,manual"));
    }
    #[test]
    fn invalid_port_and_nickname_are_not_published() {
        let (_root, paths) = fixture("global.netplay.port=55435\n");
        let backend = Backend::new(paths.clone());
        assert!(backend
            .apply_page(Id::NetplayPort, "65536")
            .unwrap()
            .is_err());
        assert!(backend
            .apply_page(Id::Nickname, "bad-name")
            .unwrap()
            .is_err());
        assert_eq!(
            SystemCfg::load(&paths.config)
                .unwrap()
                .get_setting("global.netplay.port", None, None)
                .as_deref(),
            Some("55435")
        );
    }
    #[test]
    fn appearance_choices_publish_together_and_load_back_with_their_themes() {
        let (_root, paths) = fixture("launcher.accent=pink\n");
        let backend = Backend::new(paths.clone());
        let night = paths.at("/storage/.config/archr-launcher/themes/night");
        fs::create_dir_all(&night).unwrap();
        fs::write(night.join("theme.toml"), "accent = \"#FF0000\"\n").unwrap();
        backend
            .save_appearance(&[
                (Id::Theme.key().into(), "night".into()),
                (Id::Accent.key().into(), "teal".into()),
                (Id::Animations.key().into(), "0".into()),
            ])
            .unwrap();
        let cfg = SystemCfg::load(&paths.config).unwrap();
        let look = crate::appearance::saved(Some(&cfg));
        assert_eq!(
            (look.theme.as_str(), look.accent.as_str()),
            ("night", "teal")
        );
        // "0", as earlier versions saved it, still reads as off.
        assert_eq!(look.animations, archr_ui::motion::Motion::Off);
        assert_eq!(look.text_size, "normal");
        assert_eq!(crate::appearance::theme_names(&paths), ["default", "night"]);
        let (theme, dir) = crate::appearance::load_theme(&paths, "night");
        assert_eq!(dir, Some(night));
        assert_eq!(theme.highlight_bg.r, 255);
        // A theme that vanished falls back to the builtin one.
        assert_eq!(crate::appearance::load_theme(&paths, "gone").1, None);
    }
    #[test]
    fn each_theme_brings_back_the_choices_made_for_its_options() {
        let (_root, paths) = fixture("");
        let backend = Backend::new(paths.clone());
        let options = "accent = \"$c\"\n[vars]\nc = \"#FF0000\"\n[options.cor]\n\
            choices.vermelho = {}\nchoices.azul = { vars = { c = \"#0000FF\" } }\n";
        for name in ["dia", "noite"] {
            let dir = paths.at(&format!("/storage/.config/archr-launcher/themes/{name}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("theme.toml"), options).unwrap();
        }
        let key = |theme| archr_ui::appearance::option_key(theme, "cor").unwrap();
        backend
            .save_appearance(&[
                (Id::Theme.key().into(), "noite".into()),
                (key("noite"), "vermelho".into()),
                (key("dia"), "azul".into()),
            ])
            .unwrap();
        let (dia, _) = crate::appearance::load_theme(&paths, "dia");
        assert_eq!(dia.choice("cor"), Some("azul"));
        assert_eq!(dia.highlight_bg.b, 0xFF);
        let (noite, _) = crate::appearance::load_theme(&paths, "noite");
        assert_eq!(noite.choice("cor"), Some("vermelho"));
        assert_eq!(noite.highlight_bg.r, 0xFF);
    }
    #[test]
    fn the_scraper_login_survives_a_reboot_and_failed_checks() {
        use archr_scraper::{Http, NetError, Response};
        struct Answer(Option<u16>);
        impl Http for Answer {
            fn get(&self, _: &str, _: u64, _: &AtomicBool) -> Result<Response, NetError> {
                let status = self.0.ok_or(NetError::Timeout)?;
                Ok(Response {
                    status,
                    body: Vec::new(),
                })
            }
        }
        let (root, paths) = fixture("");
        let saved = Credentials {
            user: "ana".into(),
            password: "pw".into(),
        };
        saved.save(&paths.store).unwrap();
        let file = fs::read(paths.store.join("scraper.toml")).unwrap();
        for status in [None, Some(430), Some(403), Some(503)] {
            // A new backend over the same files, as after a reboot.
            let backend = Backend::new(Paths::new(Some(root.path().into())));
            let mut state = Settings::default();
            backend.load_pages(&SystemCfg::load(&paths.config).unwrap(), &mut state);
            assert_eq!(state.scrape.user, "ana");
            let typed = Credentials {
                user: "ana".into(),
                password: "new".into(),
            };
            let mut engine = Engine::new(
                std::sync::Arc::new(Answer(status)),
                "devid=x&devpassword=y",
                paths.cache.clone(),
                Some(typed.clone()),
            );
            engine.timing = archr_scraper::Timing {
                spacing: Duration::ZERO,
                retry: Duration::ZERO,
            };
            assert!(backend.save_login(&engine, typed).is_err());
            assert_eq!(fs::read(paths.store.join("scraper.toml")).unwrap(), file);
        }
    }
}

/// The kernel has a boost OPP to switch: `cpufreq/boost` exists and a policy
/// lists boost frequencies (turbomode refuses, exit 1, without both: RK3562,
/// clones whose DTB has no 1512 MHz OPP).
pub(crate) fn turbo_supported(at: impl Fn(&str) -> std::path::PathBuf) -> bool {
    if !at("/sys/devices/system/cpu/cpufreq/boost").exists() {
        return false;
    }
    let Ok(dir) = std::fs::read_dir(at("/sys/devices/system/cpu/cpufreq")) else {
        return false;
    };
    dir.flatten().any(|e| {
        e.file_name().to_string_lossy().starts_with("policy")
            && std::fs::read_to_string(e.path().join("scaling_boost_frequencies"))
                .is_ok_and(|t| t.bytes().any(|b| b.is_ascii_digit()))
    })
}

#[cfg(test)]
mod turbo_tests {
    use super::turbo_supported;
    use std::fs;

    #[test]
    fn turbo_needs_boost_flag_and_boost_frequencies() {
        let root = std::env::temp_dir().join(format!("archr-turbo-{}", std::process::id()));
        let cpufreq = root.join("sys/devices/system/cpu/cpufreq");
        fs::create_dir_all(cpufreq.join("policy0")).unwrap();
        let at = |p: &str| root.join(p.trim_start_matches('/'));
        assert!(!turbo_supported(at), "no boost file");
        fs::write(cpufreq.join("boost"), "0\n").unwrap();
        assert!(!turbo_supported(at), "no boost frequencies");
        fs::write(cpufreq.join("policy0/scaling_boost_frequencies"), "\n").unwrap();
        assert!(!turbo_supported(at), "empty boost frequencies");
        fs::write(
            cpufreq.join("policy0/scaling_boost_frequencies"),
            "1512000 \n",
        )
        .unwrap();
        assert!(turbo_supported(at));
        let _ = fs::remove_dir_all(&root);
    }
}
