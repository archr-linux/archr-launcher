//! Games › Resume and switch (Config-retomar) and System › Power
//! (Config-energia): the rows and how their values read.
use super::{described, hotkeys::key_name, row, Id, Kind, Row};
use crate::i18n::I18n;

/// The switcher's shortcut, a tap on one button: FN. It is not in the SDL
/// pad mapping; mupen64plus only uses it as a modifier with another button
/// and DraStic opens its menu. Every Select combination is a RetroArch,
/// mupen64plus or DuckStation hotkey; L3 and R3 are PPSSPP's pause,
/// melonDS's screens and the DS touch.
pub const SHORTCUTS: [&str; 1] = ["BTN_MODE"];

pub const RESUME: &[Row] = &[
    described(Id::ResumeBoot, "resume.boot", "resume.boot_detail").under("resume.on_boot"),
    described(Id::ResumeWait, "resume.wait", "resume.wait_detail"),
    described(Id::OpenAt, "resume.open_at", "resume.open_at_detail"),
    described(Id::SwitcherOn, "resume.switcher", "resume.switcher_detail")
        .kind(Kind::Toggle)
        .under("resume.switcher_section"),
    described(Id::SwitcherKey, "resume.shortcut", "resume.shortcut_detail"),
    row(Id::SwitcherCount, "resume.count", Kind::Value),
    described(
        Id::ResumeStandalone,
        "resume.standalone",
        "resume.standalone_detail",
    )
    .under("resume.no_state_section"),
];

pub const POWER: &[Row] = &[
    described(
        Id::BatteryCritical,
        "power.critical",
        "power.critical_detail",
    )
    .under("power.battery"),
    described(Id::BatteryLow, "power.low", "power.low_detail"),
    described(Id::BatteryLed, "power.led_blink", "power.led_blink_detail").kind(Kind::Toggle),
    described(
        Id::BatteryReset,
        "power.reset_gauge",
        "power.reset_gauge_detail",
    )
    .kind(Kind::Action),
    described(Id::Idle, "power.idle", "power.idle_detail").under("power.unused"),
    described(Id::IdleGame, "power.idle_game", "power.idle_game_detail"),
    described(Id::IdleScreenLink, "idle.title", "idle.link_detail").kind(Kind::Action),
    described(Id::ShutdownDelay, "power.shutdown", "power.shutdown_detail"),
    described(Id::SuspendKernel, "power.kernel", "power.kernel_detail")
        .kind(Kind::Toggle)
        .under("power.suspend"),
    described(Id::Suspend, "power.mode", "power.mode_detail"),
    described(Id::PowerLed, "power.led_power", "power.led_power_detail")
        .kind(Kind::Toggle)
        .under("power.led"),
    described(
        Id::PowerLedColor,
        "power.led_color",
        "power.led_color_detail",
    )
    .under("power.led"),
];

/// The R36S's one bicolor LED: it is never dark, only green or red.
pub const LED_COLORS: [&str; 2] = ["green", "red"];

/// What `archr-leds caps` said this console can do with its LEDs; each row
/// shows only where it works.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LedCaps {
    /// The power LED goes off.
    pub power: bool,
    /// One bicolor LED that cannot go dark: a colour instead of off.
    pub color: bool,
    /// The low battery blink.
    pub blink: bool,
}

impl LedCaps {
    /// `archr-leds caps`: one word a line; anything else is ignored.
    pub fn parse(text: &str) -> Self {
        let has = |word| text.lines().any(|line| line.trim() == word);
        Self {
            power: has("power"),
            color: has("color"),
            blink: has("blink"),
        }
    }
}

/// The shown value of a Resume or Power row.
pub(super) fn value(catalog: &I18n, id: Id, value: &str) -> String {
    let count = |key: &str| catalog.format(key, &[("count", value)]);
    match (id, value) {
        (Id::ResumeBoot, "off") => catalog.text("settings.off"),
        (Id::ResumeBoot, _) => catalog.text("resume.last_game"),
        (Id::ResumeWait, _) => count("resume.seconds"),
        (Id::SwitcherKey, key) => key_name(key).to_owned(),
        (Id::ResumeStandalone, "skip") => catalog.text("resume.skip"),
        (Id::ResumeStandalone, _) => catalog.text("resume.start"),
        (Id::BatteryCritical | Id::BatteryLow, "0") => catalog.text("settings.off"),
        (Id::BatteryCritical | Id::BatteryLow, _) => count("power.percent"),
        (Id::PowerLedColor, "red") => catalog.text("power.led_red"),
        (Id::PowerLedColor, _) => catalog.text("power.led_green"),
        (Id::ShutdownDelay, seconds) => {
            let minutes = seconds.parse::<u32>().unwrap_or(900) / 60;
            catalog.format("settings.minutes", &[("count", &minutes.to_string())])
        }
        _ => value.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Page, Settings};

    #[test]
    fn pages_hold_their_rows_and_parents() {
        assert_eq!(Page::Resume.rows().len(), 7);
        assert_eq!(Page::Power.rows().len(), 12);
        assert_eq!(Page::Resume.parent(), &["settings.games"]);
        // Battery and power is a page of the root since 0.8.0.
        assert!(Page::Power.parent().is_empty());
        // What opens at power on sits together: the game, else the menu.
        assert!(Page::Resume.rows().iter().any(|r| r.id == Id::OpenAt));
        // Inactivity and suspension moved here from Sound and System.
        for id in [Id::Idle, Id::IdleGame, Id::Suspend] {
            assert!(Page::Power.rows().iter().any(|r| r.id == id));
            assert!(!Page::Sound.rows().iter().any(|r| r.id == id));
            assert!(!Page::System.rows().iter().any(|r| r.id == id));
        }
    }

    #[test]
    fn defaults_are_valid_choices() {
        for row in RESUME.iter().chain(POWER) {
            let choices = row.id.choices();
            if !choices.is_empty()
                && !matches!(row.id, Id::Idle | Id::IdleGame | Id::Suspend | Id::OpenAt)
            {
                assert!(choices.contains(&row.id.default_value()), "{:?}", row.id);
            }
        }
    }

    #[test]
    fn values_read_as_in_the_mockups() {
        let catalog = I18n::load(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales")),
            Some("pt_BR"),
            None,
        );
        let settings = Settings::default();
        let shown = |id, v: &str| {
            let mut s = settings.clone();
            s.values.insert(id, v.into());
            s.display_value(id, &catalog)
        };
        assert_eq!(shown(Id::ResumeBoot, "last"), "Último jogo");
        assert_eq!(shown(Id::ResumeWait, "3"), "3 s");
        assert_eq!(shown(Id::SwitcherKey, "BTN_MODE"), "FN");
        assert_eq!(shown(Id::SwitcherCount, "8"), "8");
        assert_eq!(shown(Id::ResumeStandalone, "start"), "Abrir do início");
        assert_eq!(shown(Id::BatteryCritical, "3"), "3%");
        assert_eq!(shown(Id::BatteryLow, "10"), "10%");
        assert_eq!(shown(Id::ShutdownDelay, "900"), "15 min");
        assert_eq!(shown(Id::BatteryCritical, "0"), "Desligado");
    }

    fn power(caps: LedCaps) -> Settings {
        let mut state = Settings {
            loading: false,
            power_leds: caps,
            ..Default::default()
        };
        state.open(Page::Power);
        state
    }
    fn led_rows(state: &Settings) -> Vec<Id> {
        state
            .visible_rows()
            .iter()
            .map(|r| r.id)
            .filter(|id| matches!(id, Id::PowerLed | Id::PowerLedColor | Id::BatteryLed))
            .collect()
    }

    #[test]
    fn led_caps_read_one_word_a_line() {
        assert_eq!(LedCaps::parse(""), LedCaps::default());
        assert_eq!(
            LedCaps::parse("power\nblink\n"),
            LedCaps {
                power: true,
                color: false,
                blink: true
            }
        );
        assert_eq!(
            LedCaps::parse("color\nblink\nsomething new\n"),
            LedCaps {
                power: false,
                color: true,
                blink: true
            }
        );
    }

    #[test]
    fn led_rows_show_only_where_the_console_has_them() {
        // A console without LEDs (G80CA v1.3, the PC): the page as before.
        let none = power(LedCaps::default());
        assert!(led_rows(&none).is_empty());
        assert_eq!(none.visible_rows().len(), 8);
        // The eeclone base: off and blink; the R36S: colour and blink; the
        // Soysauce: off only; the RG43V PRO: blink only.
        let clone = LedCaps::parse("power\nblink");
        assert_eq!(led_rows(&power(clone)), [Id::BatteryLed, Id::PowerLed]);
        let r36s = LedCaps::parse("color\nblink");
        assert_eq!(led_rows(&power(r36s)), [Id::BatteryLed, Id::PowerLedColor]);
        assert_eq!(led_rows(&power(LedCaps::parse("power"))), [Id::PowerLed]);
        assert_eq!(led_rows(&power(LedCaps::parse("blink"))), [Id::BatteryLed]);
        // The blink sits right under the warning it follows.
        let rows: Vec<Id> = power(clone).visible_rows().iter().map(|r| r.id).collect();
        let low = rows.iter().position(|id| *id == Id::BatteryLow).unwrap();
        assert_eq!(rows[low + 1], Id::BatteryLed);
    }

    #[test]
    fn led_rows_switch_and_step() {
        use crate::{settings::Effect, state::Button};
        let mut state = power(LedCaps::parse("power\ncolor\nblink"));
        assert_eq!(state.value(Id::PowerLed), "1", "lit by default");
        assert_eq!(state.value(Id::BatteryLed), "0", "no blink by default");
        assert_eq!(state.value(Id::PowerLedColor), "green");
        state.cursor = state.row_of(Id::PowerLed);
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::PowerLed, "0".into())
        );
        state.complete(Id::PowerLed, Ok("0".into()));
        state.cursor = state.row_of(Id::BatteryLed);
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::BatteryLed, "1".into())
        );
        state.complete(Id::BatteryLed, Ok("1".into()));
        state.cursor = state.row_of(Id::PowerLedColor);
        assert_eq!(
            state.handle(Button::R),
            Effect::Set(Id::PowerLedColor, "red".into())
        );
        // Without the low battery warning there is nothing to blink for.
        state.values.insert(Id::BatteryLow, "0".into());
        assert!(state.disabled(Id::BatteryLed));
        state.values.insert(Id::BatteryLow, "10".into());
        assert!(!state.disabled(Id::BatteryLed));
    }

    #[test]
    fn led_values_read_in_every_language() {
        for lang in ["pt_BR", "en_US", "es_ES", "ru_RU", "de_DE", "zh_CN"] {
            let catalog = I18n::load(
                std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales")),
                Some(lang),
                None,
            );
            let mut state = Settings::default();
            for colour in LED_COLORS {
                state.values.insert(Id::PowerLedColor, colour.into());
                let shown = state.display_value(Id::PowerLedColor, &catalog);
                assert!(
                    !shown.is_empty() && !shown.starts_with("power."),
                    "{lang} {colour}: {shown}"
                );
            }
            for key in [
                "power.led",
                "power.led_power",
                "power.led_color",
                "power.led_blink",
            ] {
                assert_ne!(catalog.text(key), key, "{lang}: {key}");
            }
        }
        let catalog = I18n::load(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales")),
            Some("pt_BR"),
            None,
        );
        let mut state = Settings::default();
        state.values.insert(Id::PowerLedColor, "red".into());
        assert_eq!(state.display_value(Id::PowerLedColor, &catalog), "Vermelho");
    }

    #[test]
    fn real_sleep_asks_before_it_goes_on_and_never_before_off() {
        use crate::{settings::Effect, state::Button};
        let mut state = crate::settings::Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Power);
        state.cursor = state.row_of(Id::SuspendKernel);
        assert_eq!(state.value(Id::SuspendKernel), "0", "off by default");
        assert_eq!(state.handle(Button::A), Effect::None);
        assert!(state.storage.confirm.is_some(), "the warning first");
        // B keeps it off.
        assert_eq!(state.handle(Button::B), Effect::None);
        assert!(state.storage.confirm.is_none());
        state.handle(Button::R);
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::SuspendKernel, "1".into())
        );
        state.complete(Id::SuspendKernel, Ok("1".into()));
        assert_eq!(
            state.handle(Button::L),
            Effect::Set(Id::SuspendKernel, "0".into())
        );
        assert!(state.storage.confirm.is_none(), "off without a question");
    }
}
