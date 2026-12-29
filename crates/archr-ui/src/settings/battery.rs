//! Battery and power › Reset battery gauge (issue #132): the fuel gauge
//! learns the battery again from scratch. archr-battery-reset says whether
//! this console can (`--available`), whether a charger is plugged
//! (`--charging`) and does it (`--run`): it unbinds the charger driver,
//! clears the gauge's learned data and powers the console off. A charger
//! plugged in makes `--run` refuse with exit 2.
use super::{Effect, Id, Page, Settings};
use crate::{state::Button, HintButton};

/// The system's tool, in /usr/bin.
pub const TOOL: &str = "archr-battery-reset";

/// What the host runs: `archr-battery-reset <arg>`, and answers with its
/// exit code (`Settings::battery_done`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Available,
    Charging,
    Run,
}
impl Action {
    pub fn arg(self) -> &'static str {
        match self {
            Self::Available => "--available",
            Self::Charging => "--charging",
            Self::Run => "--run",
        }
    }
}

/// The notice or question over the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// A charger is plugged in: unplug it first (OK only).
    Unplug,
    /// What happens, Cancel in focus; `on_reset` once moved to Reset.
    Confirm { on_reset: bool },
    /// `--run` is under way: the console is about to turn off.
    PoweringOff,
}

#[derive(Clone, Debug, Default)]
pub struct BatteryReset {
    /// `--available` said yes (Some(true)): the row shows. Asked once per
    /// opening of the page.
    pub available: Option<bool>,
    pub looking: bool,
    /// `--charging` is being asked.
    pub checking: bool,
    pub dialog: Option<Dialog>,
}

const OK_HINTS: &[(HintButton, &str)] = &[(HintButton::Key('A'), "power.reset_ok")];
/// The confirmation's footer: ‹ › choose, A answers the focused one, B
/// cancels; the A label says which is in focus.
const CANCEL_FOCUSED: &[(HintButton, &str)] = &[
    (HintButton::Pair('‹', '›'), "hint.choose"),
    (HintButton::Key('A'), "hint.cancel"),
    (HintButton::Key('B'), "hint.back"),
];
const RESET_FOCUSED: &[(HintButton, &str)] = &[
    (HintButton::Pair('‹', '›'), "hint.choose"),
    (HintButton::Key('A'), "power.reset_yes"),
    (HintButton::Key('B'), "hint.cancel"),
];

impl Settings {
    /// The page is open and nothing is known yet: the host asks.
    pub fn battery_wants_look(&self) -> bool {
        self.page() == Page::Power && self.battery.available.is_none() && !self.battery.looking
    }
    /// The host's answer: the tool's exit code, or why it did not run.
    pub fn battery_done(&mut self, action: Action, result: Result<i32, String>) {
        match action {
            Action::Available => {
                self.battery.looking = false;
                self.battery.available = Some(matches!(result, Ok(0)));
            }
            Action::Charging => {
                self.battery.checking = false;
                match result {
                    Ok(0) => self.battery.dialog = Some(Dialog::Unplug),
                    Ok(_) => self.battery.dialog = Some(Dialog::Confirm { on_reset: false }),
                    Err(error) => {
                        log::warn!("{TOOL} --charging: {error}");
                        self.fail(Some(Id::BatteryReset), "settings.failed".into());
                    }
                }
            }
            Action::Run => match result {
                // The console turns off: "Powering off…" stays until then.
                Ok(0) => {}
                Ok(2) => self.battery.dialog = Some(Dialog::Unplug),
                Ok(code) => {
                    self.battery.dialog = None;
                    self.fail(None, format!("power.reset_failed|code={code}"));
                }
                Err(error) => {
                    log::warn!("{TOOL} --run: {error}");
                    self.battery.dialog = None;
                    self.fail(None, "power.reset_failed|code=?".into());
                }
            },
        }
    }
    pub(super) fn battery_visible(&self) -> bool {
        self.battery.available == Some(true)
    }
    /// A on the row: first whether a charger is plugged in.
    pub(super) fn battery_activate(&mut self) -> Effect {
        if self.battery.checking || self.battery.dialog.is_some() {
            return Effect::None;
        }
        self.battery.checking = true;
        Effect::Battery(Action::Charging)
    }
    /// Answers to the open notice or question; None without one.
    pub(super) fn battery_input(&mut self, button: Button) -> Option<Effect> {
        let dialog = self.battery.dialog?;
        Some(match (dialog, button) {
            (Dialog::PoweringOff, _) => Effect::None,
            (Dialog::Unplug, Button::A | Button::B) => {
                self.battery.dialog = None;
                Effect::None
            }
            (Dialog::Confirm { on_reset }, Button::L | Button::R | Button::Up | Button::Down) => {
                self.battery.dialog = Some(Dialog::Confirm {
                    on_reset: !on_reset,
                });
                Effect::None
            }
            (Dialog::Confirm { on_reset: true }, Button::A) => {
                self.battery.dialog = Some(Dialog::PoweringOff);
                Effect::Battery(Action::Run)
            }
            (Dialog::Confirm { .. }, Button::A | Button::B) => {
                self.battery.dialog = None;
                Effect::None
            }
            _ => Effect::None,
        })
    }
    /// The open dialog: title, text and the footer's answers (None while
    /// the console turns off).
    pub(super) fn battery_question(
        &self,
    ) -> Option<(
        &'static str,
        Option<&'static str>,
        Option<super::dialog::Hints>,
    )> {
        if self.page() != Page::Power {
            return None;
        }
        Some(match self.battery.dialog? {
            Dialog::Unplug => (
                "power.reset_unplug",
                Some("power.reset_unplug_detail"),
                Some(OK_HINTS),
            ),
            Dialog::Confirm { on_reset } => (
                "power.reset_question",
                Some("power.reset_detail"),
                Some(if on_reset {
                    RESET_FOCUSED
                } else {
                    CANCEL_FOCUSED
                }),
            ),
            Dialog::PoweringOff => ("power.reset_off", None, None),
        })
    }
    /// The dialog's buttons as the Clássico draws them (m09b): their
    /// catalog keys and the one in focus.
    pub fn dialog_buttons(&self) -> Option<(&'static [&'static str], Option<usize>)> {
        if let Some(buttons) = self.eject_buttons() {
            return Some(buttons);
        }
        if self.page() != Page::Power {
            return None;
        }
        Some(match self.battery.dialog? {
            Dialog::Unplug => (&["power.reset_ok"][..], Some(0)),
            Dialog::Confirm { on_reset } => (
                &["hint.cancel", "power.reset_yes"][..],
                Some(usize::from(on_reset)),
            ),
            Dialog::PoweringOff => (&[][..], None),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Settings {
        let mut state = Settings::default();
        state.loading = false;
        state.open(Page::Power);
        state
    }
    fn on_row(state: &mut Settings) {
        let at = state
            .visible_rows()
            .iter()
            .position(|r| r.id == Id::BatteryReset)
            .expect("the row");
        state.cursor = at;
    }

    #[test]
    fn the_row_shows_only_when_the_tool_says_available() {
        let mut state = page();
        assert!(state.battery_wants_look());
        assert!(!state
            .visible_rows()
            .iter()
            .any(|r| r.id == Id::BatteryReset));
        state.battery.looking = true;
        state.battery_done(Action::Available, Ok(1));
        assert!(!state.battery_wants_look(), "asked once per opening");
        assert!(!state
            .visible_rows()
            .iter()
            .any(|r| r.id == Id::BatteryReset));
        state.battery_done(Action::Available, Err("missing".into()));
        assert!(!state
            .visible_rows()
            .iter()
            .any(|r| r.id == Id::BatteryReset));
        state.battery_done(Action::Available, Ok(0));
        assert!(state
            .visible_rows()
            .iter()
            .any(|r| r.id == Id::BatteryReset));
        // Opened again: asked again.
        state.open(Page::Root);
        state.open(Page::Power);
        assert!(state.battery_wants_look());
    }

    #[test]
    fn a_charger_plugged_in_says_unplug_and_never_runs() {
        let mut state = page();
        state.battery_done(Action::Available, Ok(0));
        on_row(&mut state);
        assert_eq!(state.handle(Button::A), Effect::Battery(Action::Charging));
        assert_eq!(state.handle(Button::A), Effect::None, "one check at a time");
        state.battery_done(Action::Charging, Ok(0));
        assert_eq!(state.battery.dialog, Some(Dialog::Unplug));
        for button in [Button::L, Button::R, Button::Y] {
            assert_eq!(state.handle(button), Effect::None);
        }
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.battery.dialog, None);
    }

    #[test]
    fn the_question_starts_on_cancel_and_runs_once_from_reset() {
        let mut state = page();
        state.battery_done(Action::Available, Ok(0));
        on_row(&mut state);
        assert_eq!(state.handle(Button::A), Effect::Battery(Action::Charging));
        state.battery_done(Action::Charging, Ok(1));
        assert_eq!(
            state.battery.dialog,
            Some(Dialog::Confirm { on_reset: false })
        );
        assert_eq!(state.dialog_buttons().unwrap().1, Some(0));
        // A on Cancel: nothing runs.
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.battery.dialog, None);
        assert_eq!(state.handle(Button::A), Effect::Battery(Action::Charging));
        state.battery_done(Action::Charging, Ok(1));
        // B cancels too.
        assert_eq!(state.handle(Button::B), Effect::None);
        assert_eq!(state.battery.dialog, None);
        assert_eq!(state.handle(Button::A), Effect::Battery(Action::Charging));
        state.battery_done(Action::Charging, Ok(1));
        assert_eq!(state.handle(Button::Right), Effect::None);
        assert_eq!(state.dialog_buttons().unwrap().1, Some(1));
        assert_eq!(state.handle(Button::A), Effect::Battery(Action::Run));
        assert_eq!(state.battery.dialog, Some(Dialog::PoweringOff));
        for button in [Button::A, Button::B, Button::Start] {
            assert_eq!(state.handle(button), Effect::None, "runs once");
        }
        // A charger plugged in meanwhile: --run refused with 2.
        state.battery_done(Action::Run, Ok(2));
        assert_eq!(state.battery.dialog, Some(Dialog::Unplug));
    }

    #[test]
    fn a_failure_says_its_code() {
        let mut state = page();
        state.battery.dialog = Some(Dialog::PoweringOff);
        state.battery_done(Action::Run, Ok(5));
        assert_eq!(state.battery.dialog, None);
        assert_eq!(
            state.error.as_ref().map(|e| e.1.as_str()),
            Some("power.reset_failed|code=5")
        );
    }
}
