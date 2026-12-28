//! What a launcher's screen shows that is not painting: the language, the
//! banner and toasts, the overlays the main loop opens (an app, the netplay
//! lobby, Moonlight, the idle screen) and the status readers. Both launchers
//! keep it the same way; only how it is drawn differs.
use crate::{
    apps::Session, i18n::I18n, idle, moonlight, netplay::Lobby, status::Status, support::Support,
    toast::Toasts, usb,
};
use std::path::PathBuf;

#[derive(Default)]
pub struct Shell {
    pub catalog: I18n,
    pub loading: bool,
    pub banner: Option<String>,
    /// A USB adapter just plugged (Dongle-aviso), over any screen.
    pub dongle: Option<usb::Card>,
    /// Toasts (Avisos) in a top corner, over any screen; never input.
    pub toasts: Toasts,
    pub screenshot: Option<PathBuf>,
    /// Open Netplay lobby; it replaces the browsing screens while present.
    pub lobby: Option<Lobby>,
    pub transition: Option<String>,
    pub moonlight: Option<moonlight::State>,
    /// The idle screen (Inatividade): drawn alone while the host sets it.
    pub idle: Option<idle::View>,
    /// The open app (API 4); the main loop owns and changes it here.
    pub app: Option<Session>,
    /// The status bar's readers (battery, radios, clock, support), once
    /// the painter starts them.
    pub status: Option<Status>,
}

impl Shell {
    pub fn wifi_enabled(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.wifi.radio())
    }
    pub fn bluetooth_enabled(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.bluetooth.radio())
    }
    /// The remote support session, as the status worker read it.
    pub fn support(&self) -> Option<&Support> {
        self.status.as_ref()?.support.as_ref()
    }
    /// A Wi-Fi network is joined.
    pub fn online(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|s| s.wifi == crate::status::Radio::Connected)
    }
    /// The radios the console has now (the Start menu's switches).
    pub fn radios(&self) -> crate::status::Radios {
        self.status.as_ref().map(|s| s.radios).unwrap_or_default()
    }
    /// See `Status::take_joined`.
    pub fn take_wifi_change(&mut self) -> Option<bool> {
        self.status.as_mut()?.take_joined()
    }
    /// The Wi-Fi network the status names (the one iwd joined, #90).
    pub fn wifi_network(&self) -> Option<String> {
        let network = self.status.as_ref()?.network.as_ref()?;
        Some(network.0.clone()).filter(|name| !name.is_empty())
    }
    pub fn wifi_refresh_signal(&self) -> Option<impl FnOnce() + Send + 'static> {
        self.status.as_ref().and_then(|s| s.refresh_signal())
    }
    /// The time zone changed: the clocks read it again.
    pub fn invalidate_settings_clock(&mut self) {
        if let Some(status) = &mut self.status {
            status.invalidate_clock();
        }
    }
    /// Settings › Region › Clock format, for the clocks.
    pub fn set_settings_clock_format(&mut self, format: &str) {
        if let Some(status) = &mut self.status {
            status.set_clock_format(format);
        }
    }
    /// Counts USB adapter changes (see `Status::usb_seq`).
    pub fn usb_seq(&self) -> u64 {
        self.status.as_ref().map_or(0, Status::usb_seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_shell_is_quiet() {
        let shell = Shell::default();
        assert!(shell.banner.is_none() && shell.app.is_none() && shell.idle.is_none());
        assert!(!shell.wifi_enabled() && !shell.online() && shell.support().is_none());
        assert_eq!(shell.usb_seq(), 0);
        assert!(shell.toasts.shown().is_empty());
    }
}
