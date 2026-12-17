//! Achievements page (Config-ra): the RetroAchievements account and the
//! options setsettings.sh hands to RetroArch. Only the user name and the
//! token are ever stored; the password goes straight to the sign-in. The
//! optional web API key never comes back to this state, only whether it is set.
use super::{described, row, Effect, Id, Kind, Row, Settings};
use crate::keyboard::Mode;

pub const CHEEVOS: &[Row] = &[
    row(Id::Cheevos, "settings.cheevos", Kind::Toggle),
    described(
        Id::CheevosAccount,
        "settings.cheevos_account",
        "settings.cheevos_account_detail",
    )
    .kind(Kind::Action),
    row(Id::CheevosWebKey, "settings.cheevos_web_key", Kind::Action),
    row(
        Id::CheevosWebKeyRemove,
        "settings.cheevos_web_key_remove",
        Kind::Action,
    ),
    described(
        Id::CheevosHardcore,
        "settings.cheevos_hardcore",
        "settings.cheevos_hardcore_detail",
    )
    .kind(Kind::Toggle),
    described(
        Id::CheevosOffline,
        "settings.ra_offline",
        "settings.ra_prepare",
    )
    .kind(Kind::Toggle),
    row(Id::CheevosRetry, "settings.ra_retry", Kind::Action),
    row(Id::CheevosVerbose, "settings.cheevos_verbose", Kind::Toggle),
    described(
        Id::CheevosEncore,
        "settings.cheevos_encore",
        "settings.cheevos_encore_detail",
    )
    .kind(Kind::Toggle),
    described(
        Id::CheevosRichPresence,
        "settings.cheevos_presence",
        "settings.cheevos_presence_detail",
    )
    .kind(Kind::Toggle),
    row(
        Id::CheevosScreenshot,
        "settings.cheevos_screenshot",
        Kind::Toggle,
    ),
    row(Id::CheevosSound, "settings.cheevos_sound", Kind::Value),
    row(Id::CheevosLogout, "settings.cheevos_logout", Kind::Action),
];

/// Account facts for the profile card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub points: u64,
    pub softcore: u64,
    /// Year the account was created and the last game played; empty
    /// without the user's web API key.
    pub since: String,
    pub last_game: String,
}

/// Public status only. The local service owns credentials and the queue.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Offline {
    pub user: String,
    pub game: String,
    pub ready: bool,
    pub pending: u64,
    pub sync_time: String,
    pub today: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct Cheevos {
    pub offline: Offline,
    pub retrying: bool,
    /// The signed-in user (a token is saved); empty when signed out.
    pub user: String,
    /// User name typed for a sign-in that has not been answered yet.
    pub draft: String,
    /// A sign-in or sign-out is running; the page waits for it.
    pub verifying: bool,
    pub profile: Option<Profile>,
    /// The service refused the saved token: the user name stays, only the
    /// password is asked again. Nothing on disk changes until it is typed.
    pub expired: bool,
    /// A web API key is saved, and whether the service refused it.
    pub web_key: bool,
    pub key_refused: bool,
}

impl Settings {
    pub fn offline_active(&self) -> bool {
        self.value(Id::CheevosOffline) == "1"
            && self.value(Id::CheevosHardcore) != "1"
            && self.value(Id::Cheevos) == "1"
            && !self.cheevos.user.is_empty()
    }
    pub(super) fn cheevos_visible(&self, id: Id) -> bool {
        let signed_in = !self.cheevos.user.is_empty();
        match id {
            Id::CheevosRetry => self.offline_active(),
            Id::CheevosWebKey | Id::CheevosLogout => signed_in,
            Id::CheevosWebKeyRemove => signed_in && self.cheevos.web_key,
            _ => true,
        }
    }
    pub(super) fn cheevos_activate(&mut self, id: Id) -> Option<Effect> {
        if self.cheevos.verifying {
            return Some(Effect::None);
        }
        match id {
            Id::CheevosRetry => {
                self.cheevos.retrying = true;
                Some(Effect::CheevosRetry)
            }
            // Reauthenticate the same account. Switching still requires logout
            // so the previous web key is never used for a different user.
            Id::CheevosAccount if !self.cheevos.user.is_empty() => {
                self.cheevos.draft = self.cheevos.user.clone();
                self.open_keyboard(Id::CheevosPassword, Mode::Secret, String::new());
                Some(Effect::None)
            }
            Id::CheevosAccount => {
                let user = std::mem::take(&mut self.cheevos.draft);
                self.open_keyboard(Id::CheevosAccount, Mode::Text, user);
                Some(Effect::None)
            }
            Id::CheevosLogout => {
                self.cheevos.verifying = true;
                Some(Effect::CheevosLogout)
            }
            // Never prefilled: the saved key is not shown, only replaced.
            Id::CheevosWebKey => {
                self.open_keyboard(Id::CheevosWebKey, Mode::Secret, String::new());
                Some(Effect::None)
            }
            Id::CheevosWebKeyRemove => {
                self.cheevos.verifying = true;
                Some(Effect::CheevosKey(String::new()))
            }
            _ => None,
        }
    }
    /// A typed user name asks for the password; the password signs in; a
    /// typed web API key is checked with the service, then saved.
    pub(super) fn cheevos_typed(&mut self, id: Id, value: String) -> Effect {
        if id == Id::CheevosAccount {
            self.cheevos.draft = value.trim().to_owned();
            self.open_keyboard(Id::CheevosPassword, Mode::Secret, String::new());
            return Effect::None;
        }
        self.cheevos.verifying = true;
        if id == Id::CheevosWebKey {
            return Effect::CheevosKey(value.trim().to_owned());
        }
        Effect::CheevosLogin(self.cheevos.draft.clone(), value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{settings::Page, state::Button};
    fn page() -> Settings {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Achievements);
        state
    }
    fn ids(state: &Settings) -> Vec<Id> {
        state.visible_rows().iter().map(|r| r.id).collect()
    }
    #[test]
    fn signing_in_asks_the_user_then_a_secret_password() {
        let mut state = page();
        assert!(ids(&state).contains(&Id::CheevosAccount));
        assert!(!ids(&state).contains(&Id::CheevosLogout));
        state.cursor = 1;
        state.handle(Button::A);
        assert_eq!(state.page(), Page::Keyboard);
        state.handle(Button::A);
        state.handle(Button::Start);
        assert_eq!(state.keyboard.as_ref().unwrap().mode, Mode::Secret);
        assert_eq!(state.keyboard_target, Some(Id::CheevosPassword));
        state.handle(Button::A);
        let effect = state.handle(Button::Start);
        assert_eq!(effect, Effect::CheevosLogin("q".into(), "q".into()));
        assert!(!format!("{effect:?}").contains("\"q\")"));
        assert!(state.cheevos.verifying);
        assert_eq!(state.page(), Page::Achievements);
        // Nothing else starts while the service answers.
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(
            state.subtitle(&state.visible_rows()[1]).as_deref(),
            Some("settings.verifying")
        );
    }
    #[test]
    fn a_signed_in_page_offers_signing_out_instead() {
        let mut state = page();
        state.cheevos.user = "douglas".into();
        assert!(ids(&state).contains(&Id::CheevosAccount));
        state.cursor = ids(&state).len() - 1;
        assert_eq!(state.handle(Button::A), Effect::CheevosLogout);
        assert!(state.cheevos.verifying);
        state.cursor = 3;
        assert_eq!(state.visible_rows()[3].id, Id::CheevosHardcore);
        assert_eq!(
            state.handle(Button::R),
            Effect::None,
            "busy until the reply"
        );
        state.cheevos.verifying = false;
        assert_eq!(
            state.handle(Button::R),
            Effect::Set(Id::CheevosHardcore, "1".into())
        );
    }
    #[test]
    fn the_web_key_is_typed_in_secret_never_shown_and_removable() {
        let mut state = page();
        state.cheevos.user = "douglas".into();
        assert_eq!(ids(&state)[2], Id::CheevosWebKey);
        assert!(!ids(&state).contains(&Id::CheevosWebKeyRemove));
        let row = state.visible_rows()[2];
        assert_eq!(
            state.subtitle(&row).as_deref(),
            Some("settings.cheevos_web_key_missing")
        );
        state.cursor = 2;
        state.handle(Button::A);
        let keyboard = state.keyboard.as_ref().unwrap();
        assert_eq!((keyboard.mode, keyboard.text()), (Mode::Secret, ""));
        state.handle(Button::A);
        let effect = state.handle(Button::Start);
        assert_eq!(effect, Effect::CheevosKey("q".into()));
        assert_eq!(format!("{effect:?}"), "CheevosKey(<hidden>)");
        assert!(state.cheevos.verifying);
        state.cheevos.verifying = false;
        state.cheevos.web_key = true;
        assert_eq!(
            state.subtitle(&row).as_deref(),
            Some("settings.cheevos_web_key_saved")
        );
        state.cheevos.key_refused = true;
        assert_eq!(
            state.subtitle(&row).as_deref(),
            Some("settings.cheevos_web_key_refused")
        );
        assert_eq!(ids(&state)[3], Id::CheevosWebKeyRemove);
        state.cursor = 3;
        assert_eq!(state.handle(Button::A), Effect::CheevosKey(String::new()));
    }
    #[test]
    fn an_expired_session_keeps_the_user_and_asks_only_the_password() {
        let mut state = page();
        state.cheevos.user = "douglas".into();
        state.cheevos.expired = true;
        assert_eq!(ids(&state)[1], Id::CheevosAccount);
        assert_eq!(
            state.subtitle(&state.visible_rows()[1]).as_deref(),
            Some("settings.cheevos_expired")
        );
        state.cursor = 1;
        state.handle(Button::A);
        assert_eq!(state.keyboard_target, Some(Id::CheevosPassword));
        state.handle(Button::A);
        assert_eq!(
            state.handle(Button::Start),
            Effect::CheevosLogin("douglas".into(), "q".into())
        );
    }
    #[test]
    fn options_use_the_keys_setsettings_reads() {
        assert_eq!(Id::Cheevos.key(), "global.retroachievements");
        assert_eq!(
            Id::CheevosHardcore.key(),
            "global.retroachievements.hardcore"
        );
        assert_eq!(Id::CheevosEncore.key(), "global.retroachievements.encore");
        assert_eq!(Id::CheevosSound.default_value(), "none");
    }

    #[test]
    fn offline_is_opt_in_and_hardcore_suspends_without_forgetting() {
        let mut state = page();
        state.cheevos.user = "Archer".into();
        state.values.insert(Id::Cheevos, "1".into());
        assert_eq!(Id::CheevosOffline.key(), "global.retroachievements.offline");
        assert_eq!(state.value(Id::CheevosOffline), "0");
        assert!(!ids(&state).contains(&Id::CheevosRetry));
        state.cursor = ids(&state)
            .iter()
            .position(|id| *id == Id::CheevosOffline)
            .unwrap();
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::CheevosOffline, "1".into())
        );
        state.settle(Id::CheevosOffline, Ok("1".into()));
        state.cheevos.offline.pending = 2;
        state.values.insert(Id::CheevosHardcore, "1".into());
        assert!(state.disabled(Id::CheevosOffline));
        assert_eq!(
            state
                .subtitle(&state.visible_rows()[state.cursor])
                .as_deref(),
            Some("settings.ra_casual")
        );
        for b in [Button::A, Button::L, Button::R] {
            assert_eq!(state.handle(b), Effect::None);
        }
        assert!(!ids(&state).contains(&Id::CheevosRetry));
        state.values.insert(Id::CheevosHardcore, "0".into());
        assert_eq!(state.value(Id::CheevosOffline), "1");
        assert_eq!(state.cheevos.offline.pending, 2);
        state.cursor += 1;
        assert_eq!(state.handle(Button::A), Effect::CheevosRetry);
    }
}
