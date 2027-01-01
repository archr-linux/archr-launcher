//! Sound and screen › Refresh rate: the rates the panel lists, tried for 10 s
//! and kept only with an answer. archr-refresh-rate changes the screen and
//! goes back by itself (a panel may list a rate it does not show well, and
//! then nobody can read the question); this page shows the same seconds.
use super::{dialog::Hints, Effect, Id, Settings};
use crate::{i18n::I18n, state::Button, HintButton};
use std::time::{Duration, Instant};

/// How long a rate waits for the answer, as archr-refresh-rate counts it.
pub const BACK: Duration = Duration::from_secs(10);
const HINTS: Hints = &[
    (HintButton::Key('A'), "refresh.keep"),
    (HintButton::Key('B'), "refresh.undo"),
];

/// What the host runs: `archr-refresh-rate try RATE | keep | undo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Try(String),
    Keep,
    Undo,
}
/// The screen's rates in Hz, as archr-refresh-rate writes them ("59.728").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rates {
    /// The panel's own first; empty where there is nothing to choose.
    pub all: Vec<String>,
    /// The panel's own.
    pub own: String,
    /// The one in use.
    pub now: String,
}
impl Rates {
    /// `archr-refresh-rate list`: "<Hz> [preferred] [current]" a line.
    pub fn parse(text: &str) -> Self {
        let mut rates = Self::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(rate) = words.next().filter(|r| r.parse::<f64>().is_ok()) else {
                continue;
            };
            for flag in words {
                match flag {
                    "preferred" => rates.own = rate.into(),
                    "current" => rates.now = rate.into(),
                    _ => {}
                }
            }
            rates.all.push(rate.into());
        }
        if rates.all.len() < 2 {
            rates.all.clear();
        }
        rates
    }
}
#[derive(Clone, Debug)]
struct Trial {
    before: String,
    until: Instant,
    left: u64,
    /// Answered: the host is at it.
    answered: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Refresh {
    pub rates: Rates,
    trial: Option<Trial>,
}

/// "59,73 Hz": two decimals at most, with the language's mark.
pub fn rate_text(catalog: &I18n, rate: &str) -> String {
    let Ok(hz) = rate.parse::<f64>() else {
        return String::new();
    };
    let text = format!("{hz:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{} Hz", text.replace('.', &catalog.text("details.decimal")))
}
/// Whose rate it is: the panel's own, or the console's it matches.
fn note(rate: &str, own: &str) -> Option<&'static str> {
    if rate == own {
        return Some("refresh.own");
    }
    let hz: f64 = rate.parse().ok()?;
    [
        (75.47, "refresh.wonderswan"),
        (60.1, "refresh.nes_snes"),
        (59.94, "refresh.genesis_ps1"),
        (59.73, "refresh.game_boy"),
        (50., "refresh.pal"),
    ]
    .into_iter()
    .find(|(of, _)| (hz - of).abs() < 0.008)
    .map(|(_, key)| key)
}

impl Settings {
    /// "59,73 Hz · Game Boy e GBA".
    pub(super) fn refresh_text(&self, rate: &str, catalog: &I18n) -> String {
        let text = rate_text(catalog, rate);
        match note(rate, &self.refresh.rates.own) {
            Some(key) => format!("{text} · {}", catalog.text(key)),
            None => text,
        }
    }
    /// The question is on screen.
    pub fn refresh_asking(&self) -> bool {
        self.refresh.trial.as_ref().is_some_and(|t| !t.answered)
    }
    pub(super) fn refresh_hints(&self) -> Option<Hints> {
        self.refresh_asking().then_some(HINTS)
    }
    /// "Keep 60 Hz?" and how long until it goes back.
    pub(super) fn refresh_question(&self, catalog: &I18n) -> Option<(String, String)> {
        let trial = self.refresh.trial.as_ref().filter(|t| !t.answered)?;
        let now = rate_text(catalog, &self.refresh.rates.now);
        let before = rate_text(catalog, &trial.before);
        let left = trial.left.to_string();
        Some((
            catalog.format("refresh.question", &[("rate", &now)]),
            catalog.format("refresh.back_in", &[("rate", &before), ("seconds", &left)]),
        ))
    }
    /// A rate chosen in the list or asked by a module; None when the screen
    /// does not have it, has it already or still waits for an answer.
    pub fn refresh_try(&mut self, rate: &str) -> Option<Effect> {
        let rates = &self.refresh.rates;
        if !rates.all.iter().any(|r| r == rate)
            || rates.now == rate
            || self.refresh.trial.is_some()
            || self.pending.is_some()
        {
            return None;
        }
        self.error = None;
        self.pending = Some(Id::RefreshRate);
        Some(Effect::Refresh(Action::Try(rate.to_owned())))
    }
    pub(super) fn refresh_input(&mut self, button: Button) -> Option<Effect> {
        let trial = self.refresh.trial.as_mut().filter(|t| !t.answered)?;
        let action = match button {
            Button::A => Action::Keep,
            Button::B => Action::Undo,
            _ => return Some(Effect::None),
        };
        trial.answered = true;
        Some(Effect::Refresh(action))
    }
    pub fn refresh_done(&mut self, action: Action, result: Result<(), String>, now: Instant) {
        match action {
            Action::Try(rate) => {
                self.pending = None;
                match result {
                    Ok(()) => {
                        let before = std::mem::replace(&mut self.refresh.rates.now, rate);
                        self.refresh.trial = Some(Trial {
                            before,
                            until: now + BACK,
                            left: BACK.as_secs(),
                            answered: false,
                        });
                    }
                    Err(error) => self.fail(Some(Id::RefreshRate), error),
                }
            }
            Action::Keep if result.is_ok() => self.refresh.trial = None,
            // Too late: the screen went back first.
            Action::Keep => {
                self.refresh_back();
                self.fail(Some(Id::RefreshRate), "refresh.went_back".into());
            }
            Action::Undo => self.refresh_back(),
        }
    }
    fn refresh_back(&mut self) {
        if let Some(trial) = self.refresh.trial.take() {
            self.refresh.rates.now = trial.before;
        }
    }
    /// The seconds left; true when the screen has to be drawn again.
    pub fn refresh_tick(&mut self, now: Instant) -> bool {
        let Some(trial) = self.refresh.trial.as_mut().filter(|t| !t.answered) else {
            return false;
        };
        let left = trial.until.saturating_duration_since(now);
        if left.is_zero() {
            self.refresh_back();
            return true;
        }
        let seconds = left.as_millis().div_ceil(1000) as u64;
        std::mem::replace(&mut trial.left, seconds) != seconds
    }
}

#[cfg(test)]
mod tests {
    use super::super::Page;
    use super::*;
    const CLONE: &str =
        "58.5 preferred current\n120\n90\n75.47\n60.099\n60\n59.94\n59.728\n57.5\n50\n";
    fn catalog(language: &str) -> I18n {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
        I18n::load(&dir, Some(language), None)
    }
    fn sound() -> Settings {
        let mut state = Settings {
            loading: false,
            ..Settings::default()
        };
        state.refresh.rates = Rates::parse(CLONE);
        state.open(Page::Sound);
        state.cursor = state.row_of(Id::RefreshRate);
        state
    }
    #[test]
    fn the_row_shows_only_where_there_is_something_to_choose() {
        assert!(sound()
            .visible_rows()
            .iter()
            .any(|r| r.id == Id::RefreshRate));
        for list in ["", "59.851 preferred current\n"] {
            let mut state = sound();
            state.refresh.rates = Rates::parse(list);
            assert!(!state.visible_rows().iter().any(|r| r.id == Id::RefreshRate));
        }
    }
    #[test]
    fn rates_are_written_for_people_with_what_they_match() {
        let (pt, en) = (catalog("pt_BR"), catalog("en"));
        let state = sound();
        assert_eq!(
            state.display_value(Id::RefreshRate, &pt),
            "58,5 Hz · padrão da tela"
        );
        let text = |rate| state.refresh_text(rate, &pt);
        assert_eq!(text("59.728"), "59,73 Hz · Game Boy e GBA");
        assert_eq!(text("60.099"), "60,1 Hz · NES e SNES");
        assert_eq!(text("59.94"), "59,94 Hz · Mega Drive e PS1");
        assert_eq!(text("75.47"), "75,47 Hz · WonderSwan");
        assert_eq!(text("50"), "50 Hz · jogos europeus (PAL)");
        assert_eq!(text("120"), "120 Hz");
        assert_eq!(rate_text(&en, "59.728"), "59.73 Hz");
    }
    #[test]
    fn a_rate_comes_from_the_list_and_asks_before_it_stays() {
        let pt = catalog("pt_BR");
        let mut state = sound();
        let now = Instant::now();
        // L and R never run through the rates on the way.
        assert!(matches!(state.handle(Button::R), Effect::None));
        assert!(matches!(state.handle(Button::A), Effect::None));
        for _ in 0..5 {
            state.handle(Button::Down);
        }
        let Effect::Refresh(action) = state.handle(Button::A) else {
            panic!("the chosen rate is tried");
        };
        assert_eq!(action, Action::Try("60".into()));
        assert!(state.dialog(&pt).is_none(), "the screen changes first");
        state.refresh_done(action, Ok(()), now);
        let (question, detail, hints) = state.dialog(&pt).unwrap();
        assert_eq!(question, "Manter 60 Hz?");
        assert_eq!(detail.unwrap(), "Volta a 58,5 Hz em 10 s.");
        assert_eq!(hints, Some(HINTS));
        assert_eq!(state.hints(), HINTS);
        assert!(state.refresh_tick(now + Duration::from_millis(2100)));
        assert!(!state.refresh_tick(now + Duration::from_millis(2200)));
        assert_eq!(
            state.dialog(&pt).unwrap().1.unwrap(),
            "Volta a 58,5 Hz em 8 s."
        );
        // Only the two answers count.
        assert!(matches!(state.handle(Button::Down), Effect::None));
        assert!(state.refresh_asking());
        let Effect::Refresh(Action::Keep) = state.handle(Button::A) else {
            panic!("A keeps it");
        };
        state.refresh_done(Action::Keep, Ok(()), now);
        assert!(state.dialog(&pt).is_none());
        assert_eq!(state.value(Id::RefreshRate), "60");
        assert!(!state.refresh_tick(now + BACK * 2));
        assert_eq!(state.value(Id::RefreshRate), "60", "kept");
    }
    #[test]
    fn without_an_answer_or_with_b_it_goes_back() {
        let now = Instant::now();
        let tried = || {
            let mut state = sound();
            let Some(Effect::Refresh(action)) = state.refresh_try("120") else {
                panic!("tried");
            };
            state.refresh_done(action, Ok(()), now);
            assert_eq!(state.value(Id::RefreshRate), "120");
            state
        };
        let mut state = tried();
        assert!(state.refresh_tick(now + BACK));
        assert!(!state.refresh_asking());
        assert_eq!(state.value(Id::RefreshRate), "58.5");
        let mut state = tried();
        assert!(matches!(
            state.handle(Button::B),
            Effect::Refresh(Action::Undo)
        ));
        state.refresh_done(Action::Undo, Ok(()), now);
        assert_eq!(state.value(Id::RefreshRate), "58.5");
        // The answer came as the screen was going back: it says so.
        let mut state = tried();
        state.handle(Button::A);
        state.refresh_done(Action::Keep, Err("exit 1".into()), now);
        assert_eq!(state.value(Id::RefreshRate), "58.5");
        assert_eq!(state.error.as_ref().unwrap().1, "refresh.went_back");
    }
    #[test]
    fn a_rate_the_screen_lacks_is_never_tried() {
        let mut state = sound();
        for rate in ["61", "", "60; reboot", "58.5"] {
            assert!(state.refresh_try(rate).is_none(), "{rate}");
        }
        assert!(state.refresh_try("60").is_some());
        assert!(state.refresh_try("90").is_none(), "one at a time");
        state.refresh_done(
            Action::Try("60".into()),
            Err("error.operation".into()),
            Instant::now(),
        );
        assert_eq!(state.value(Id::RefreshRate), "58.5");
        assert!(state.pending.is_none() && state.error.is_some());
    }
}
