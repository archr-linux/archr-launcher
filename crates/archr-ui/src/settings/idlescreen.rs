//! Battery and power › Idle screen (Config-inatividade): when the
//! launcher's idle screen shows, how bright, over what, and what it shows.
//! The launcher reads them itself (`crate::idle::Prefs`); nothing else does.
use super::{described, row, Id, Kind, Row};
use crate::i18n::I18n;

pub const ROWS: &[Row] = &[
    described(Id::IdleAfter, "idle.after", "idle.after_detail").under("idle.general"),
    row(Id::IdleBrightness, "idle.brightness", Kind::Value),
    described(
        Id::IdleBackground,
        "idle.background",
        "idle.background_detail",
    ),
    row(Id::IdleClock, "idle.clock", Kind::Toggle).under("idle.on_screen"),
    row(Id::IdleDate, "idle.date", Kind::Toggle),
    row(Id::IdleWeather, "idle.weather", Kind::Toggle),
    row(Id::IdleStatus, "idle.status", Kind::Toggle),
    row(Id::IdleMusic, "idle.music", Kind::Toggle),
    row(Id::IdleLastGame, "idle.last_game", Kind::Toggle),
];

/// "Mostrar após", minutes: "0" never.
pub const AFTER: [&str; 5] = ["0", "1", "2", "5", "10"];
/// The backlight while it shows, as archr-levels counts it (5 is its least).
pub const BRIGHTNESS: [&str; 5] = ["5", "10", "20", "30", "50"];
/// Black, the last game's picture darkened, or the user's own image.
pub const BACKGROUNDS: [&str; 3] = ["black", "cover", "image"];

/// The shown value of a row of this page.
pub(super) fn value(catalog: &I18n, id: Id, value: &str) -> String {
    match (id, value) {
        (Id::IdleAfter, "0") => catalog.text("idle.off"),
        (Id::IdleAfter, v) => catalog.format("settings.minutes", &[("count", v)]),
        (Id::IdleBrightness, v) => catalog.format("power.percent", &[("count", v)]),
        (Id::IdleBackground, "cover") => catalog.text("idle.bg_cover"),
        (Id::IdleBackground, "image") => catalog.text("idle.bg_image"),
        (Id::IdleBackground, _) => catalog.text("idle.bg_black"),
        _ => value.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Effect, Page, Settings};
    use crate::state::Button;

    fn catalog(lang: &str) -> I18n {
        I18n::load(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales")),
            Some(lang),
            None,
        )
    }

    #[test]
    fn defaults_are_the_owners() {
        assert_eq!(Id::IdleAfter.default_value(), "2");
        assert_eq!(Id::IdleBrightness.default_value(), "10");
        assert_eq!(Id::IdleBackground.default_value(), "black");
        for row in ROWS.iter().filter(|r| r.kind == Kind::Toggle) {
            assert_eq!(row.id.default_value(), "1", "{:?}", row.id);
        }
        for row in ROWS {
            assert!(
                row.id.choices().contains(&row.id.default_value()),
                "{:?}",
                row.id
            );
            assert!(row.id.key().starts_with("launcher.idle_screen"));
        }
        assert_eq!(Id::IdleAfter.choices(), AFTER);
        assert_eq!(Id::IdleBrightness.choices(), BRIGHTNESS);
        assert_eq!(Id::IdleBackground.choices(), BACKGROUNDS);
    }

    #[test]
    fn the_page_sits_under_power_as_the_mockup_orders_it() {
        assert_eq!(Page::IdleScreen.rows().len(), 9);
        assert_eq!(Page::IdleScreen.parent(), &["settings.battery_power"]);
        let link = Page::Power
            .rows()
            .iter()
            .position(|r| r.id == Id::IdleScreenLink)
            .expect("the link on Power");
        // Right under the launcher's own "sem uso" rows.
        assert_eq!(Page::Power.rows()[link - 1].id, Id::IdleGame);
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Power);
        state.cursor = state.row_of(Id::IdleScreenLink);
        state.handle(Button::A);
        assert_eq!(state.page(), Page::IdleScreen);
        // No alarm row: ArcherOS has no alarm.
        assert!(ROWS.iter().all(|r| !r.label.contains("alarm")));
    }

    #[test]
    fn values_read_as_in_the_mockup() {
        let pt = catalog("pt_BR");
        let state = Settings::default();
        let shown = |id, v: &str| {
            let mut s = state.clone();
            s.values.insert(id, v.into());
            s.display_value(id, &pt)
        };
        assert_eq!(shown(Id::IdleAfter, "2"), "2 min");
        assert_eq!(shown(Id::IdleAfter, "0"), "Desativado");
        assert_eq!(shown(Id::IdleBrightness, "10"), "10%");
        assert_eq!(shown(Id::IdleBackground, "black"), "Preto");
        assert_eq!(shown(Id::IdleBackground, "cover"), "Capa do último jogo");
        assert_eq!(shown(Id::IdleBackground, "image"), "Imagem");
        assert_eq!(pt.text(Page::IdleScreen.title()), "Tela de inatividade");
        for row in ROWS {
            assert_ne!(pt.text(row.label), row.label);
        }
    }

    #[test]
    fn every_language_has_the_page() {
        for lang in ["pt_BR", "en_US", "es_ES", "ru_RU", "de_DE", "zh_CN"] {
            let catalog = catalog(lang);
            let mut keys: Vec<&str> = ROWS
                .iter()
                .flat_map(|r| [Some(r.label), r.subtitle])
                .flatten()
                .collect();
            keys.extend([
                "idle.title",
                "idle.link_detail",
                "idle.general",
                "idle.on_screen",
                "idle.off",
                "idle.bg_black",
                "idle.bg_cover",
                "idle.bg_image",
                "idle.preview",
                "idle.date_format",
                "idle.weather_line",
                "idle.weather_short",
            ]);
            let days = (0..7).map(|n| format!("idle.weekday_{n}"));
            let months = (1..=12).map(|n| format!("idle.month_{n}"));
            for key in keys.iter().map(|k| k.to_string()).chain(days).chain(months) {
                assert_ne!(catalog.text(&key), key, "{lang}: {key}");
            }
        }
    }

    #[test]
    fn y_shows_it_now_and_the_rows_step() {
        let mut state = Settings {
            loading: false,
            ..Default::default()
        };
        state.open(Page::Power);
        state.open(Page::IdleScreen);
        assert_eq!(state.handle(Button::Y), Effect::IdlePreview);
        assert!(state.hints().iter().any(|(_, key)| *key == "idle.preview"));
        state.cursor = state.row_of(Id::IdleAfter);
        assert_eq!(
            state.handle(Button::R),
            Effect::Set(Id::IdleAfter, "5".into())
        );
        state.complete(Id::IdleAfter, Ok("5".into()));
        state.cursor = state.row_of(Id::IdleMusic);
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::IdleMusic, "0".into())
        );
        // Y elsewhere is not the preview.
        state.open(Page::Power);
        assert_ne!(state.handle(Button::Y), Effect::IdlePreview);
    }
}
