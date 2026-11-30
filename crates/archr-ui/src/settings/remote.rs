//! System › Remote support (Suporte-*): the Arch R team gets a terminal on
//! this console through a relay, for up to 60 minutes, once the user allows
//! it. archr-remote-support opens and ends the session; the status worker
//! reads its state file, which the host hands to the page every frame it
//! changes (`remote_sync`). The page has three faces: stopped (start, the
//! network, what it is), opening (cancel) and open (the code, the time left,
//! whether the team is in, end).
use super::{described, Effect, Id, Kind, Page, Row, Settings};
use crate::{
    state::Button,
    support::{Phase, Reason, Support},
    HintButton,
};

pub const IDLE: &[Row] = &[
    described(Id::RemoteStart, "remote.start", "remote.start_detail")
        .kind(Kind::Action)
        .under("remote.section"),
    described(Id::RemoteNetwork, "remote.network", "remote.network_detail").kind(Kind::Action),
];
pub const OPENING: &[Row] = &[
    described(Id::RemoteCancel, "remote.cancel", "remote.cancel_detail")
        .kind(Kind::Action)
        .under("remote.session_section"),
];
pub const OPEN: &[Row] = &[described(Id::RemoteEnd, "remote.end", "remote.end_detail")
    .kind(Kind::Action)
    .under("remote.session_section")];

/// What the host does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// `archr-remote-support start`.
    Start,
    /// `archr-remote-support stop`.
    Stop,
}

/// A footer's answers.
type Hints = &'static [(HintButton, &'static str)];

/// The question or notice over the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Permitir o suporte remoto? (Suporte-confirmacao)
    Allow,
    /// Sem conexão com a internet (Suporte-sem-rede)
    Offline,
    /// Não foi possível abrir a sessão (Suporte-erro-servidor)
    Failed,
    /// Encerrar o suporte remoto? (Suporte-encerrar)
    End,
}
impl Dialog {
    /// Title, text and the answers.
    pub fn texts(self) -> (&'static str, &'static str, Hints) {
        use HintButton::Key;
        match self {
            Self::Allow => (
                "remote.allow_title",
                "remote.allow_body",
                &[(Key('A'), "remote.allow"), (Key('B'), "hint.cancel")],
            ),
            Self::Offline => (
                "remote.offline_title",
                "remote.offline_body",
                &[(Key('A'), "remote.open_wifi"), (Key('B'), "hint.back")],
            ),
            Self::Failed => (
                "remote.failed_title",
                "remote.failed_body",
                &[(Key('A'), "remote.retry"), (Key('B'), "hint.back")],
            ),
            Self::End => (
                "remote.end_title",
                "remote.end_body",
                &[(Key('A'), "remote.end_short"), (Key('B'), "remote.keep")],
            ),
        }
    }
}

/// The page's face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Stopped,
    Opening,
    Open,
}

#[derive(Clone, Debug, Default)]
pub struct Remote {
    /// The session as the state file says (None: there never was one).
    pub session: Option<Support>,
    /// A Wi-Fi network is joined (the status bar's reading).
    pub online: bool,
    pub dialog: Option<Dialog>,
    /// "Permitir" was pressed and the host has not answered yet.
    pub starting: bool,
    /// The user opened a session from this page: its failure is said
    /// here. A failure from before (another launcher) is not.
    pub asked: bool,
}

const STOPPED_HINTS: &[(HintButton, &str)] = &[
    (HintButton::Key('A'), "remote.start_short"),
    (HintButton::Key('B'), "hint.back"),
];
const NETWORK_HINTS: &[(HintButton, &str)] = &[
    (HintButton::Key('A'), "hint.open"),
    (HintButton::Key('B'), "hint.back"),
];
const OPENING_HINTS: &[(HintButton, &str)] = &[
    (HintButton::Key('A'), "hint.cancel"),
    (HintButton::Key('B'), "hint.back"),
];
const OPEN_HINTS: &[(HintButton, &str)] = &[
    (HintButton::Key('A'), "remote.end_short"),
    (HintButton::Key('B'), "hint.back"),
];

impl Settings {
    pub fn remote_face(&self) -> Face {
        match self.remote.session.as_ref().map(|s| s.phase) {
            Some(Phase::Ready) => Face::Open,
            Some(Phase::Connecting) => Face::Opening,
            _ if self.remote.starting => Face::Opening,
            _ => Face::Stopped,
        }
    }
    /// The session and the network as the status bar reads them; true when
    /// the page changes. Called by the host when either changed.
    pub fn remote_sync(&mut self, session: Option<&Support>, online: bool) -> bool {
        if self.remote.session.as_ref() == session && self.remote.online == online {
            return false;
        }
        let before = self.remote_face();
        self.remote.online = online;
        self.remote.session = session.cloned();
        if let Some(s) = session {
            if s.phase != Phase::Connecting {
                self.remote.starting = false;
            }
            // A failure of the session asked for here is said here.
            if self.remote.asked && s.phase == Phase::Error {
                self.remote.asked = false;
                self.remote.dialog = Some(if s.reason == Reason::Offline {
                    Dialog::Offline
                } else {
                    Dialog::Failed
                });
            }
            if s.phase == Phase::Ready {
                self.remote.asked = false;
            }
        }
        // Ended while "Encerrar?" was open: nothing left to end.
        if self.remote.dialog == Some(Dialog::End) && self.remote_face() != Face::Open {
            self.remote.dialog = None;
        }
        if self.page() == Page::RemoteSupport && self.remote_face() != before {
            self.cursor = 0;
        }
        true
    }
    /// The host's answer to a start or a stop.
    pub fn remote_done(&mut self, action: Action, result: Result<(), &'static str>) {
        match (action, result) {
            (Action::Start, Err(reason)) => {
                self.remote.starting = false;
                self.remote.asked = false;
                self.remote.dialog = Some(if reason == "offline" {
                    Dialog::Offline
                } else {
                    Dialog::Failed
                });
            }
            (Action::Stop, Err(_)) => self.fail(None, "remote.stop_failed".into()),
            _ => {}
        }
    }
    pub(super) fn remote_rows(&self) -> &'static [Row] {
        match self.remote_face() {
            Face::Stopped => IDLE,
            Face::Opening => OPENING,
            Face::Open => OPEN,
        }
    }
    /// The network row's reading.
    pub(super) fn remote_value(&self, id: Id) -> String {
        match id {
            Id::RemoteNetwork if self.remote.online => "remote.wifi_on".into(),
            Id::RemoteNetwork => "remote.wifi_off".into(),
            _ => String::new(),
        }
    }
    pub(super) fn remote_activate(&mut self, id: Id) -> Option<Effect> {
        match id {
            Id::RemoteLink => {
                self.remote.dialog = None;
                self.open(Page::RemoteSupport);
            }
            Id::RemoteStart => {
                self.remote.dialog = Some(if self.remote.online {
                    Dialog::Allow
                } else {
                    Dialog::Offline
                });
            }
            Id::RemoteNetwork => self.open(Page::Wifi),
            Id::RemoteCancel => {
                self.remote.starting = false;
                self.remote.asked = false;
                return Some(Effect::Remote(Action::Stop));
            }
            Id::RemoteEnd => self.remote.dialog = Some(Dialog::End),
            _ => return None,
        }
        Some(Effect::None)
    }
    /// Answers to the open dialog; None without one.
    pub(super) fn remote_input(&mut self, button: Button) -> Option<Effect> {
        let dialog = self.remote.dialog?;
        let button = button.shoulder();
        if !matches!(button, Button::A | Button::B) {
            return Some(Effect::None);
        }
        self.remote.dialog = None;
        if button == Button::B {
            return Some(Effect::None);
        }
        Some(match dialog {
            Dialog::Allow | Dialog::Failed => {
                self.remote.starting = true;
                self.remote.asked = true;
                self.cursor = 0;
                Effect::Remote(Action::Start)
            }
            Dialog::Offline => {
                self.open(Page::Wifi);
                Effect::None
            }
            Dialog::End => Effect::Remote(Action::Stop),
        })
    }
    pub(super) fn remote_hints(&self) -> Hints {
        if let Some(dialog) = self.remote.dialog {
            return dialog.texts().2;
        }
        match self.remote_face() {
            Face::Open => OPEN_HINTS,
            Face::Opening => OPENING_HINTS,
            Face::Stopped if self.cursor == 1 => NETWORK_HINTS,
            Face::Stopped => STOPPED_HINTS,
        }
    }
    /// The open dialog: title, text, answers.
    pub fn remote_question(&self) -> Option<(&'static str, &'static str, Hints)> {
        self.remote
            .dialog
            .filter(|_| self.page() == Page::RemoteSupport)
            .map(Dialog::texts)
    }
    /// The footer's left note, as a catalog reference.
    pub fn remote_note(&self) -> Option<String> {
        if self.page() != Page::RemoteSupport {
            return None;
        }
        let guests = self.remote.session.as_ref().map_or(0, |s| s.guests);
        Some(match self.remote_face() {
            Face::Stopped => "remote.none".into(),
            Face::Open if guests > 0 => format!("remote.guests|count={guests}"),
            _ => format!("remote.ends_alone|count={}", crate::support::MINUTES),
        })
    }
    /// The card beside the rows: headed paragraphs and the foot line.
    pub fn remote_aside(&self) -> (&'static [(&'static str, &'static str)], &'static str) {
        let connected = self.remote.session.as_ref().is_some_and(|s| s.guests > 0);
        match self.remote_face() {
            Face::Stopped => (
                &[
                    ("remote.what", "remote.what_detail"),
                    ("remote.you_decide", "remote.you_decide_detail"),
                ],
                "remote.what_foot",
            ),
            Face::Open if connected => (
                &[
                    ("remote.team_in", "remote.team_in_detail"),
                    ("remote.keep_playing", "remote.keep_playing_detail"),
                ],
                "remote.chip_foot",
            ),
            _ => (
                &[
                    ("remote.pass_code", "remote.pass_code_detail"),
                    ("remote.keep_playing", "remote.keep_playing_detail"),
                ],
                "remote.chip_foot",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(text: &str) -> Support {
        Support::parse(text).unwrap()
    }
    fn page(online: bool) -> Settings {
        let mut state = Settings {
            loading: false,
            remote_supported: true,
            ..Settings::default()
        };
        state.open(Page::System);
        state.remote_sync(None, online);
        assert_eq!(state.remote_activate(Id::RemoteLink), Some(Effect::None));
        state
    }
    fn ids(state: &Settings) -> Vec<Id> {
        state.visible_rows().iter().map(|r| r.id).collect()
    }

    #[test]
    fn the_system_row_shows_only_with_the_command() {
        let mut state = Settings::default();
        state.open(Page::System);
        assert!(!ids(&state).contains(&Id::RemoteLink));
        state.remote_supported = true;
        let ids = ids(&state);
        let at = ids.iter().position(|id| *id == Id::RemoteLink).unwrap();
        assert_eq!(ids[at + 1], Id::RestartLauncher, "the last help row");
    }

    #[test]
    fn start_asks_first_and_allowing_opens_it() {
        let mut state = page(true);
        assert_eq!(state.page(), Page::RemoteSupport);
        assert_eq!(ids(&state), [Id::RemoteStart, Id::RemoteNetwork]);
        assert_eq!(state.remote_note().as_deref(), Some("remote.none"));
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.remote.dialog, Some(Dialog::Allow));
        assert!(state.remote_question().is_some());
        // B cancels: nothing starts.
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.remote.dialog, None);
        assert_eq!(state.page(), Page::RemoteSupport);
        state.handle(Button::A);
        assert_eq!(state.handle(Button::A), Effect::Remote(Action::Start));
        assert_eq!(state.remote_face(), Face::Opening);
        assert_eq!(ids(&state), [Id::RemoteCancel]);
        // The session comes up: the code, its end and the row to end it.
        assert!(state.remote_sync(Some(&session("state=connecting")), true));
        assert!(state.remote_sync(
            Some(&session("state=ready\ncode=K7M42Q\nexpires=3600\nguests=0")),
            true
        ));
        assert_eq!(state.remote_face(), Face::Open);
        assert_eq!(ids(&state), [Id::RemoteEnd]);
        assert_eq!(
            state.remote_note().as_deref(),
            Some("remote.ends_alone|count=60")
        );
        assert!(!state.remote_sync(
            Some(&session("state=ready\ncode=K7M42Q\nexpires=3600\nguests=0")),
            true
        ));
        state.remote_sync(
            Some(&session("state=ready\ncode=K7M42Q\nexpires=3600\nguests=1")),
            true,
        );
        assert_eq!(
            state.remote_note().as_deref(),
            Some("remote.guests|count=1")
        );
        assert_eq!(state.remote_aside().0[0].0, "remote.team_in");
    }

    #[test]
    fn ending_asks_and_b_keeps_the_session() {
        let mut state = page(true);
        state.remote_sync(Some(&session("state=ready\ncode=K7M42Q\nexpires=9")), true);
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.remote.dialog, Some(Dialog::End));
        assert_eq!(state.hints()[1].1, "remote.keep");
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.remote_face(), Face::Open);
        state.handle(Button::A);
        assert_eq!(state.handle(Button::A), Effect::Remote(Action::Stop));
        // B on the page leaves it; the session goes on.
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.page(), Page::System);
    }

    #[test]
    fn offline_says_so_and_opens_the_wifi() {
        let mut state = page(false);
        assert_eq!(state.remote_value(Id::RemoteNetwork), "remote.wifi_off");
        state.handle(Button::A);
        assert_eq!(state.remote.dialog, Some(Dialog::Offline));
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.page(), Page::Wifi);
        // The script finds no route after all: the same notice.
        let mut state = page(true);
        state.handle(Button::A);
        state.handle(Button::A);
        state.remote_done(Action::Start, Err("offline"));
        assert_eq!(state.remote.dialog, Some(Dialog::Offline));
        assert_eq!(state.remote_face(), Face::Stopped);
    }

    #[test]
    fn a_relay_failure_offers_to_try_again_once() {
        let mut state = page(true);
        state.handle(Button::A);
        state.handle(Button::A);
        state.remote_sync(Some(&session("state=connecting")), true);
        state.remote_sync(Some(&session("state=error\nreason=relay")), true);
        assert_eq!(state.remote.dialog, Some(Dialog::Failed));
        assert_eq!(state.remote_face(), Face::Stopped);
        assert_eq!(state.handle(Button::A), Effect::Remote(Action::Start));
        // An old failure (before this launcher asked) is not news.
        let mut state = page(true);
        state.remote_sync(Some(&session("state=error\nreason=inbox")), true);
        assert_eq!(state.remote.dialog, None);
    }

    #[test]
    fn cancel_while_opening_stops_it() {
        let mut state = page(true);
        state.handle(Button::A);
        state.handle(Button::A);
        assert_eq!(state.hints()[0].1, "hint.cancel");
        assert_eq!(state.handle(Button::A), Effect::Remote(Action::Stop));
        assert_eq!(state.remote_face(), Face::Stopped);
    }
}
