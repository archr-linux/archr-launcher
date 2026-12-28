use archr_ui::{
    settings::{Effect, Id, Page, Settings},
    state::Button,
};

#[test]
fn breadcrumbs_restore_focus_and_root_back_closes() {
    let mut s = Settings::default();
    s.loading = false;
    s.cursor = 1;
    assert_eq!(s.handle(Button::A), Effect::None);
    assert_eq!(s.page(), Page::Sound);
    s.handle(Button::Down);
    s.handle(Button::B);
    assert_eq!(s.cursor, 1);
    assert_eq!(s.handle(Button::B), Effect::Close);
}

#[test]
fn right_opens_the_focused_page_from_the_root_but_the_shoulder_does_not() {
    let mut s = Settings::default();
    s.loading = false;
    s.cursor = 3;
    assert_eq!(s.handle(Button::R), Effect::None);
    assert_eq!(s.page(), Page::Root);
    assert_eq!(s.handle(Button::Right), Effect::None);
    assert_eq!(s.page(), Page::Games);
    s.handle(Button::B);
    assert_eq!((s.page(), s.cursor), (Page::Root, 3));
}

#[test]
fn sliders_clamp_and_coalesce_while_a_value_is_applied() {
    let mut s = Settings::default();
    s.loading = false;
    s.open(Page::Sound);
    s.cursor = 4;
    s.values.insert(Id::SoundsVolume, "100".into());
    assert_eq!(s.handle(Button::R), Effect::None);
    assert_eq!(
        s.handle(Button::L),
        Effect::Set(Id::SoundsVolume, "90".into())
    );
    // Shown at once; the next press waits for the reply, then only the latest applies.
    assert_eq!(s.handle(Button::L), Effect::None);
    assert_eq!(s.value(Id::SoundsVolume), "80");
    assert_eq!(
        s.settle(Id::SoundsVolume, Ok("90".into())),
        Some("80".into())
    );
}

#[test]
fn system_info_shortcut_and_gpu_reboot_confirmation() {
    let mut s = Settings::default();
    s.loading = false;
    s.handle(Button::Y);
    assert_eq!(s.page(), Page::Info);
    s.handle(Button::B);
    // The GPU driver heads Performance since 0.8.0.
    s.open(Page::Performance);
    s.cursor = s.row_of(Id::Gpu);
    // Chosen from its list (each change reboots): L/R do nothing.
    assert_eq!(s.handle(Button::R), Effect::None);
    assert_eq!(s.handle(Button::A), Effect::None);
    assert_eq!(s.handle(Button::Down), Effect::None);
    assert_eq!(s.handle(Button::A), Effect::Set(Id::Gpu, "panfrost".into()));
    s.complete(Id::Gpu, Ok("panfrost".into()));
    assert_eq!(s.reboot_prompt, Some("settings.reboot_question"));
    assert_eq!(s.handle(Button::B), Effect::None);
    assert!(s.reboot_prompt.is_none());
}

#[test]
fn malformed_negative_and_extreme_slider_values_are_normalized_before_stepping() {
    for (stored, normalized, right) in [
        ("oops", "60", "70"),
        ("--1", "60", "70"),
        ("+-1", "60", "70"),
        ("-200", "0", "10"),
        ("32767", "100", "100"),
        ("999999999999999999999999999999999999999999", "100", "100"),
    ] {
        assert_eq!(Id::Volume.normalize(stored), normalized);
        assert_eq!(Id::SoundsVolume.normalize(stored), normalized);
        let mut s = Settings::default();
        s.loading = false;
        s.open(Page::Sound);
        s.cursor = s.row_of(Id::SoundsVolume);
        s.values.insert(Id::SoundsVolume, stored.into());
        assert_eq!(
            s.handle(Button::R),
            Effect::Set(Id::SoundsVolume, right.into())
        );
    }
    assert_eq!(Id::Brightness.normalize("-32768"), "5");
}

#[test]
fn localized_values_and_footer_affordances_match_actions() {
    use archr_ui::HintButton::{Key, Pair};
    let ru = archr_ui::i18n::I18n::load(std::path::Path::new("/nonexistent"), Some("ru"), None);
    let mut s = Settings::default();
    s.loading = false;
    s.open(Page::Sound);
    assert_eq!(
        s.hints().iter().map(|h| h.0).collect::<Vec<_>>(),
        [Pair('L', 'R'), Key('B')]
    );
    s.values.insert(Id::Idle, "5".into());
    assert_eq!(s.display_value(Id::Idle, &ru), "5 мин");
    s.open(Page::System);
    for (value, key) in [
        ("off", "settings.off"),
        ("mem", "settings.suspend_mem"),
        ("freeze", "settings.suspend_freeze"),
        ("standby", "settings.suspend_standby"),
        ("default", "menu.default"),
    ] {
        s.values.insert(Id::Suspend, value.into());
        assert_eq!(s.display_value(Id::Suspend, &ru), ru.text(key));
        assert_ne!(s.display_value(Id::Suspend, &ru), value);
    }
    s.cursor = 4;
    assert_eq!(
        s.hints().iter().map(|h| h.0).collect::<Vec<_>>(),
        [Key('A'), Key('B')]
    );
    // A switch: L/R and A (Turbo, in Performance). The row shows only
    // where the kernel has a boost OPP (0.21.3).
    s.open(Page::Performance);
    assert!(s.visible_rows().iter().all(|r| r.id != Id::Turbo));
    s.turbo_supported = true;
    s.cursor = s.row_of(Id::Turbo);
    assert_eq!(s.visible_rows()[s.cursor].id, Id::Turbo);
    assert_eq!(
        s.hints().iter().map(|h| h.0).collect::<Vec<_>>(),
        [Pair('L', 'R'), Key('A'), Key('B')]
    );
    s.open(Page::Info);
    assert_eq!(
        s.hints(),
        &[(Key('A'), "settings.details"), (Key('B'), "hint.back")]
    );
}

#[test]
fn arrows_change_values_as_the_shoulders_do() {
    let mut s = Settings::default();
    s.loading = false;
    s.open(Page::Sound);
    s.cursor = 4;
    s.values.insert(Id::SoundsVolume, "100".into());
    assert_eq!(
        s.handle(Button::Left),
        Effect::Set(Id::SoundsVolume, "90".into())
    );
    s.settle(Id::SoundsVolume, Ok("90".into()));
    assert_eq!(
        s.handle(Button::Right),
        Effect::Set(Id::SoundsVolume, "100".into())
    );
}

#[test]
fn information_grid_moves_in_two_columns_and_details_restore_focus() {
    let mut state = Settings::default();
    state.open(Page::Info);
    state.handle(Button::R);
    state.handle(Button::Up);
    assert_eq!(state.cursor, 1, "up preserves the column at the top edge");
    state.handle(Button::L);
    state.handle(Button::Down);
    assert_eq!(state.cursor, 2);
    state.handle(Button::Down);
    state.handle(Button::Down);
    assert_eq!(
        state.cursor, 4,
        "down preserves the column at the bottom edge"
    );
    state.handle(Button::Up);
    state.handle(Button::L);
    assert_eq!(
        state.cursor, 2,
        "left edge cannot jump into the previous row"
    );
    state.handle(Button::R);
    state.handle(Button::R);
    assert_eq!(state.cursor, 3, "right edge cannot jump into the next row");
    state.handle(Button::A);
    assert_eq!(state.page(), Page::InfoDetail(3));
    state.handle(Button::R);
    assert_eq!(state.page(), Page::InfoDetail(4));
    state.handle(Button::L);
    assert_eq!(state.page(), Page::InfoDetail(3));
    state.handle(Button::B);
    assert_eq!(state.page(), Page::Info);
    assert_eq!(state.cursor, 3);
    state.handle(Button::B);
    assert_eq!(state.page(), Page::Root);
}

/// The theme store draws a three-column grid: the d-pad moves across it
/// like any grid, and only past its left or right edge changes the tab
/// (the shoulders send the same L/R). A review found ← and → changing the
/// tab instead of picking the next theme.
#[test]
fn theme_store_grid_moves_by_column_and_row_and_tabs_at_the_edges() {
    use archr_ui::settings::store::{Card, Reply, Tab};
    let mut s = Settings::default();
    s.loading = false;
    s.open(Page::Appearance);
    s.open(Page::Store);
    s.store.tab = Tab::Popular;
    let cards: Vec<Card> = (0..7)
        .map(|n| Card {
            owner: "o".into(),
            repo: format!("theme-{n}"),
            ..Default::default()
        })
        .collect();
    s.store_reply(Reply::Listed {
        tab: Tab::Popular,
        cards,
        problem: None,
        fetched: None,
    });
    s.cursor = 0;
    s.handle(Button::R);
    s.handle(Button::R);
    assert_eq!(
        (s.store.tab, s.cursor),
        (Tab::Popular, 2),
        "→ walks the row"
    );
    s.handle(Button::Down);
    assert_eq!(s.cursor, 5, "↓ keeps the column");
    s.handle(Button::Down);
    assert_eq!(
        s.cursor, 6,
        "↓ into a short last row lands on its last card"
    );
    s.handle(Button::Up);
    assert_eq!(s.cursor, 3);
    s.handle(Button::L);
    assert_eq!(
        s.store.tab,
        Tab::Installed,
        "← at the left edge changes the tab"
    );
    assert_eq!(s.cursor, 0);
    s.store.tab = Tab::Popular;
    s.cursor = 2;
    s.handle(Button::R);
    assert_eq!(
        s.store.tab,
        Tab::Recent,
        "→ at the right edge changes the tab"
    );
}

#[test]
fn german_and_simplified_chinese_are_selectable_in_region_settings() {
    for (from, to, name) in [
        ("ru_RU", "de_DE", "Deutsch"),
        ("de_DE", "zh_CN", "简体中文"),
    ] {
        let mut state = Settings::default();
        state.loading = false;
        state.open(Page::Region);
        state.cursor = state
            .visible_rows()
            .iter()
            .position(|row| row.id == Id::Language)
            .unwrap();
        state.values.insert(Id::Language, from.into());
        // From the list: the next one down.
        assert_eq!(state.handle(Button::A), Effect::None);
        assert_eq!(state.handle(Button::Down), Effect::None);
        assert_eq!(
            state.handle(Button::A),
            Effect::Set(Id::Language, to.into())
        );
        state.complete(Id::Language, Ok(to.into()));
        let catalog =
            archr_ui::i18n::I18n::load(std::path::Path::new("/nonexistent"), Some(to), None);
        assert_eq!(state.display_value(Id::Language, &catalog), name);
    }
}
