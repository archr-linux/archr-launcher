use archr_ui::{resolve_theme, Rect01, Rgba, SystemScreen, Theme};
use std::{fs, path::Path};
use tempfile::TempDir;

fn write_theme(dir: &Path, source: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("theme.toml"), source).unwrap();
}

/// Loads `source`; a theme without a name is named after its (random) folder,
/// so the name is compared by `names_come_from_the_theme_or_its_folder`.
fn load(source: &str) -> Theme {
    let dir = TempDir::new().unwrap();
    write_theme(dir.path(), source);
    let mut theme = Theme::load(dir.path());
    theme.name = Theme::builtin().name;
    theme
}

#[test]
fn names_come_from_the_theme_or_its_folder() {
    let root = TempDir::new().unwrap();
    let (plain, named) = (root.path().join("sol"), root.path().join("noite"));
    write_theme(&plain, "margin = 0.2");
    write_theme(&named, "name = { en = 'Night', pt_BR = 'Noite' }");
    assert_eq!(Theme::load(&plain).name.get("pt_BR"), Some("sol"));
    assert_eq!(Theme::load(&named).name.get("pt_BR"), Some("Noite"));
    assert_eq!(Theme::load(&named).name.get("ru"), Some("Night"));
    assert_eq!(Theme::builtin().name.get("ru"), Some("Grafite"));
}

#[test]
fn builtin_parses() {
    let theme = Theme::builtin();
    assert_eq!(theme.system_screen, SystemScreen::List);
    assert_eq!(theme.font, None);
    assert!(theme.background.r < 32 && theme.background.g < 32 && theme.background.b < 32);
    assert!(theme.text.r > 220 && theme.text.g > 220 && theme.text.b > 220);
    assert!((theme.font_size - 17.0 / 480.0).abs() < 0.01);
    assert!((theme.margin - 16.0 / 480.0).abs() < 0.01);
    assert!((theme.list_width - 378.0 / 640.0).abs() < 0.01);
    assert!(theme.cover.x >= theme.list_width);
    assert!(theme.cover.x + theme.cover.w <= 1.0);
    assert!(theme.cover.y + theme.cover.h <= 1.0);
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default");
    let mut installed = Theme::load(&shipped);
    for font in [
        &mut installed.font,
        &mut installed.font_semibold,
        &mut installed.font_mono,
        &mut installed.font_mono_medium,
    ] {
        assert!(font.as_ref().is_some_and(|p| p.is_file()));
        *font = None;
    }
    assert_eq!(installed, theme);
}

#[test]
fn invalid_color_field_falls_back_only_that_field() {
    let mut expected = Theme::builtin();
    expected.text = Rgba {
        r: 0x12,
        g: 0x34,
        b: 0x56,
        a: 0x78,
    };
    expected.margin = 0.1;
    assert_eq!(
        load("background = 'not-a-color'\ntext = '#12345678'\nmargin = 0.1"),
        expected
    );
}

#[test]
fn missing_dir_returns_builtin() {
    let dir = TempDir::new().unwrap();
    assert_eq!(Theme::load(&dir.path().join("missing")), Theme::builtin());
    assert_eq!(Theme::load(dir.path()), Theme::builtin());
}

#[test]
fn user_dir_wins_over_system_dir() {
    let dir = TempDir::new().unwrap();
    let user = dir.path().join("user");
    let system = dir.path().join("system");
    write_theme(&user.join("night"), "margin = 0.2");
    write_theme(&system.join("night"), "margin = 0.3");
    assert_eq!(resolve_theme(&user, &system, "night").margin, 0.2);
}

#[test]
fn system_dir_used_when_user_file_missing() {
    let dir = TempDir::new().unwrap();
    let user = dir.path().join("user");
    let system = dir.path().join("system");
    fs::create_dir_all(user.join("night")).unwrap();
    write_theme(&system.join("night"), "margin = 0.3");
    assert_eq!(resolve_theme(&user, &system, "night").margin, 0.3);
    assert_eq!(resolve_theme(&user, &system, "missing"), Theme::builtin());
}

#[test]
fn invalid_user_theme_does_not_mix_with_system_theme() {
    let dir = TempDir::new().unwrap();
    let user = dir.path().join("user");
    let system = dir.path().join("system");
    write_theme(&user.join("night"), "margin = [");
    write_theme(&system.join("night"), "margin = 0.3");
    assert_eq!(resolve_theme(&user, &system, "night"), Theme::builtin());
}

#[test]
fn unsafe_theme_names_return_builtin() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write_theme(root, "margin = 0.2");
    write_theme(&root.join("night"), "margin = 0.3");
    write_theme(&root.join(".hidden"), "margin = 0.4");
    for name in [
        "",
        ".",
        "..",
        "../night",
        "night/",
        "night/..",
        "night/../night",
        ".hidden",
        "night..old",
    ] {
        assert_eq!(
            resolve_theme(root, root, name),
            Theme::builtin(),
            "{name:?}"
        );
    }
    assert_eq!(
        resolve_theme(root, root, root.to_str().unwrap()),
        Theme::builtin()
    );
}

#[test]
fn colors_support_rgb_rgba_and_reject_malformed_values() {
    let valid = load("background = '#aBcDeF'\ntext = '#01234567'\nhighlight_bg = '#010203'\nhighlight_text = '#040506'\ndim_text = '#070809'");
    assert_eq!(
        valid.background,
        Rgba {
            r: 0xab,
            g: 0xcd,
            b: 0xef,
            a: 255
        }
    );
    assert_eq!(
        valid.text,
        Rgba {
            r: 1,
            g: 0x23,
            b: 0x45,
            a: 0x67
        }
    );
    assert_eq!(
        valid.highlight_bg,
        Rgba {
            r: 1,
            g: 2,
            b: 3,
            a: 255
        }
    );
    assert_eq!(
        valid.highlight_text,
        Rgba {
            r: 4,
            g: 5,
            b: 6,
            a: 255
        }
    );
    assert_eq!(
        valid.dim_text,
        Rgba {
            r: 7,
            g: 8,
            b: 9,
            a: 255
        }
    );
    for value in [
        "''",
        "'#abc'",
        "'abcdef'",
        "'#1234567'",
        "'#gg0000'",
        "'#é1234'",
        "42",
        "[]",
        "{}",
        "true",
    ] {
        let mut expected = Theme::builtin();
        expected.margin = 0.2;
        assert_eq!(
            load(&format!("background = {value}\nmargin = 0.2")),
            expected,
            "{value}"
        );
    }
}

#[test]
fn invalid_types_fall_back_independently() {
    let mut expected = Theme::builtin();
    expected.text = Rgba {
        r: 1,
        g: 2,
        b: 3,
        a: 255,
    };
    assert_eq!(load("background = false\ntext = '#010203'\nhighlight_bg = 1\nhighlight_text = []\ndim_text = {}\nfont = 9\nfont_size = 'large'\nmargin = []\nlist_width = true\ncover = 'right'\nsystem_screen = 7"), expected);
}

#[test]
fn dimensions_reject_nonfinite_zero_negative_and_above_one() {
    for field in ["font_size", "margin", "list_width"] {
        for value in ["0.0", "-0.1", "1.01", "nan", "+inf", "-inf", "1e99"] {
            let mut expected = Theme::builtin();
            expected.system_screen = SystemScreen::Carousel;
            assert_eq!(
                load(&format!("{field} = {value}\nsystem_screen = 'carousel'")),
                expected,
                "{field} = {value}"
            );
        }
    }
    let theme = load("font_size = 1.0\nmargin = 0.001\nlist_width = 0.8");
    assert_eq!(
        (theme.font_size, theme.margin, theme.list_width),
        (1.0, 0.001, 0.8)
    );
}

#[test]
fn cover_is_validated_as_one_field() {
    for cover in [
        "{ x = -0.1, y = 0.0, w = 0.2, h = 0.2 }",
        "{ x = 0.9, y = 0.0, w = 0.2, h = 0.2 }",
        "{ x = 0.0, y = 0.9, w = 0.2, h = 0.2 }",
        "{ x = 0.0, y = 0.0, w = -0.2, h = 0.2 }",
        "{ x = 0.0, y = 0.0, w = 0.2, h = nan }",
        "{ x = inf, y = 0.0, w = 0.2, h = 0.2 }",
        "{ x = 0.0, y = 1.1, w = 0.0, h = 0.0 }",
        "{ x = 0.0, y = 0.0, w = 1.1, h = 0.0 }",
        "{ x = 'bad', y = 0.0, w = 0.2, h = 0.2 }",
        "{ x = 0.0, y = 0.0, w = 0.2 }",
    ] {
        let mut expected = Theme::builtin();
        expected.margin = 0.2;
        assert_eq!(
            load(&format!("cover = {cover}\nmargin = 0.2")),
            expected,
            "{cover}"
        );
    }
    assert_eq!(
        load("cover = { x = 0.5, y = 0.25, w = 0.5, h = 0.75 }").cover,
        Rect01 {
            x: 0.5,
            y: 0.25,
            w: 0.5,
            h: 0.75
        }
    );
    assert_eq!(
        load("cover = { x = 1.0, y = 1.0, w = 0.0, h = 0.0 }").cover,
        Rect01 {
            x: 1.0,
            y: 1.0,
            w: 0.0,
            h: 0.0
        }
    );
}

#[test]
fn system_screen_is_case_insensitive_with_fallback() {
    assert_eq!(
        load("system_screen = 'CaRoUsEl'").system_screen,
        SystemScreen::Carousel
    );
    assert_eq!(
        load("system_screen = 'LIST'").system_screen,
        SystemScreen::List
    );
    let mut expected = Theme::builtin();
    expected.margin = 0.2;
    assert_eq!(load("system_screen = 'grid'\nmargin = 0.2"), expected);
}

#[test]
fn font_resolves_only_existing_relative_files() {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join("fonts")).unwrap();
    fs::write(dir.path().join("fonts/menu.ttf"), b"font fixture").unwrap();
    write_theme(dir.path(), "font = 'fonts/menu.ttf'");
    let font = Theme::load(dir.path()).font.unwrap();
    assert!(font.is_absolute());
    assert_eq!(
        font,
        fs::canonicalize(dir.path().join("fonts/menu.ttf")).unwrap()
    );
    for path in [
        "missing.ttf",
        "fonts",
        "",
        "../outside.ttf",
        "fonts/../fonts/menu.ttf",
    ] {
        write_theme(dir.path(), &format!("font = '{path}'\nmargin = 0.2"));
        let theme = Theme::load(dir.path());
        assert_eq!(theme.font, None, "{path}");
        assert_eq!(theme.margin, 0.2);
    }
    let absolute = dir.path().join("fonts/menu.ttf");
    write_theme(dir.path(), &format!("font = '{}'", absolute.display()));
    assert_eq!(Theme::load(dir.path()).font, None);
}

#[test]
fn font_bold_belongs_to_the_regular_family() {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join("fonts")).unwrap();
    for name in ["Sans.ttf", "SansBold.ttf"] {
        fs::write(dir.path().join("fonts").join(name), b"font fixture").unwrap();
    }
    let file = |name: &str| Some(fs::canonicalize(dir.path().join("fonts").join(name)).unwrap());
    write_theme(dir.path(), "font_bold = 'fonts/SansBold.ttf'");
    let bold = Theme::load(dir.path());
    assert_eq!(bold.font_bold, file("SansBold.ttf"));
    assert_eq!(
        (&bold.font, &bold.font_semibold),
        (&None, &None),
        "the family is the theme's"
    );
    // A theme over it that names only its regular face drops the bold one.
    let child = dir.path().join("child");
    fs::create_dir_all(&child).unwrap();
    fs::write(child.join("Sans.ttf"), b"font fixture").unwrap();
    write_theme(&child, "font = 'Sans.ttf'");
    let regular = Theme::load_over(&child, &bold);
    assert!(regular.font.is_some());
    assert_eq!(regular.font_bold, None);
    assert_eq!(Theme::builtin().font_bold, None);
}

#[test]
fn relative_theme_dir_still_returns_absolute_font_path() {
    let dir = tempfile::Builder::new()
        .prefix("theme-test-")
        .tempdir_in(env!("CARGO_MANIFEST_DIR"))
        .unwrap();
    fs::write(dir.path().join("menu.ttf"), b"font fixture").unwrap();
    write_theme(dir.path(), "font = 'menu.ttf'");
    let cwd = std::env::current_dir().unwrap();
    let relative = dir.path().strip_prefix(&cwd).unwrap();
    assert_eq!(
        Theme::load(relative).font,
        Some(fs::canonicalize(dir.path().join("menu.ttf")).unwrap())
    );
}

#[test]
fn unknown_keys_are_ignored() {
    let mut expected = Theme::builtin();
    expected.margin = 0.2;
    expected.cover = Rect01 {
        x: 0.5,
        y: 0.0,
        w: 0.5,
        h: 1.0,
    };
    assert_eq!(load("future = ['new']\nmargin = 0.2\ncover = { x = 0.5, y = 0.0, w = 0.5, h = 1.0, future = true }\n[extras]\nanything = true"), expected);
}

#[test]
fn oversized_theme_returns_builtin() {
    let mut source = String::from("margin = 0.2\n#");
    source.push_str(&" ".repeat(256 * 1024 - source.len()));
    assert_eq!(load(&source).margin, 0.2);
    source.push(' ');
    assert_eq!(load(&source), Theme::builtin());
}

#[cfg(unix)]
#[test]
fn font_symlinks_cannot_escape_theme_dir() {
    use std::os::unix::fs::symlink;

    let root = TempDir::new().unwrap();
    let theme_dir = root.path().join("night");
    let outside = root.path().join("night-external");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("menu.ttf"), b"external font").unwrap();
    write_theme(&theme_dir, "font = 'linked.ttf'\nmargin = 0.2");
    symlink(outside.join("menu.ttf"), theme_dir.join("linked.ttf")).unwrap();
    symlink(&outside, theme_dir.join("linked-dir")).unwrap();
    for font in ["linked.ttf", "linked-dir/menu.ttf"] {
        write_theme(&theme_dir, &format!("font = '{font}'\nmargin = 0.2"));
        let theme = Theme::load(&theme_dir);
        assert_eq!(theme.font, None, "{font}");
        assert_eq!(theme.margin, 0.2);
    }
}

#[cfg(unix)]
#[test]
fn font_symlinks_within_theme_and_symlinked_theme_dir_are_allowed() {
    use std::os::unix::fs::symlink;

    let root = TempDir::new().unwrap();
    let theme_dir = root.path().join("night");
    write_theme(&theme_dir, "font = 'linked.ttf'");
    fs::write(theme_dir.join("menu.ttf"), b"local font").unwrap();
    symlink("menu.ttf", theme_dir.join("linked.ttf")).unwrap();
    let alias = root.path().join("alias");
    symlink(&theme_dir, &alias).unwrap();
    assert_eq!(
        Theme::load(&alias).font,
        Some(fs::canonicalize(theme_dir.join("menu.ttf")).unwrap())
    );
}

#[test]
fn syntax_errors_and_invalid_utf8_return_builtin() {
    assert_eq!(load("margin = 0.2\ntext = ["), Theme::builtin());
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("theme.toml"), [0xff]).unwrap();
    assert_eq!(Theme::load(dir.path()), Theme::builtin());
}

#[test]
fn warnings_report_invalid_fields_and_one_syntax_error() {
    use std::{cell::RefCell, sync::Once};
    thread_local! { static WARNINGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; }
    struct Capture;
    impl log::Log for Capture {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() <= log::Level::Warn
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                WARNINGS.with(|warnings| warnings.borrow_mut().push(record.args().to_string()));
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: Capture = Capture;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        log::set_logger(&LOGGER).unwrap();
        log::set_max_level(log::LevelFilter::Warn);
    });
    WARNINGS.with(|warnings| warnings.borrow_mut().clear());
    load("margin = 0.2\ntext = [");
    WARNINGS.with(|warnings| assert_eq!(warnings.borrow().len(), 1));
    WARNINGS.with(|warnings| warnings.borrow_mut().clear());
    load(&format!("margin = 0.2\n#{}", " ".repeat(256 * 1024)));
    WARNINGS.with(|warnings| assert_eq!(warnings.borrow().len(), 1));
    WARNINGS.with(|warnings| warnings.borrow_mut().clear());
    load("background = 'bad'\nfont_size = 'bad'\nmargin = nan\nlist_width = 2.0\ncover = {}\nsystem_screen = 'bad'\nfont = '../bad.ttf'");
    WARNINGS.with(|warnings| {
        for field in [
            "background",
            "font_size",
            "margin",
            "list_width",
            "cover",
            "system_screen",
            "font",
        ] {
            assert!(
                warnings
                    .borrow()
                    .iter()
                    .any(|warning| warning.contains(field)),
                "no warning for {field}"
            );
        }
    });
}

#[test]
fn grafite_tokens_inherit_independently_and_legacy_accent_still_works() {
    let theme = load("surface = '#010203'\nsurface_elevated = false\nradius_item = 0.03\nheader_height = nan\naccent = '#112233'\nfont_mono = '../escape.ttf'");
    assert_eq!(
        theme.surface,
        Rgba {
            r: 1,
            g: 2,
            b: 3,
            a: 255
        }
    );
    assert_eq!(theme.surface_elevated, Theme::builtin().surface_elevated);
    assert_eq!(theme.radius_item, 0.03);
    assert_eq!(theme.header_height, Theme::builtin().header_height);
    assert_eq!(
        theme.highlight_bg,
        Rgba {
            r: 0x11,
            g: 0x22,
            b: 0x33,
            a: 255
        }
    );
    assert_eq!(theme.font_mono, None);
    assert_eq!(
        load("highlight_bg = '#123456'").highlight_bg,
        Rgba {
            r: 0x12,
            g: 0x34,
            b: 0x56,
            a: 255
        }
    );
}

#[test]
fn views_inherit_from_the_builtin_and_themes_add_their_own() {
    let builtin = Theme::builtin();
    let ids: Vec<_> = builtin.views().into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, ["lista", "vitrine"]);
    assert_eq!(
        builtin.view("lista"),
        archr_ui::layout::View::lista(&builtin)
    );
    // An unknown view draws the classic layout.
    assert_eq!(builtin.view("gone").id, "lista");
    let theme = load("view = 3\nmargin = 0.05\n");
    assert_eq!(
        theme.views().len(),
        2,
        "a malformed view key keeps the inherited views"
    );
    let theme = load(
        "[view.lado]\nname = 'Lado'\n[view.lado.games.list]\nx = 0.6\nw = 0.38\n\
         [view.vitrine.games]\nheader = 'full'\n[view.ruim]\nsystems = 4",
    );
    let views = theme.views();
    assert_eq!(
        views.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["lista", "vitrine", "lado", "ruim"]
    );
    assert_eq!(views[2].1.get("ru"), Some("Lado"));
    assert_eq!(
        views[1].1.get("pt_BR"),
        Some("Vitrine"),
        "names inherit with the view"
    );
    let lado = theme.view("lado");
    assert_eq!(
        (lado.games.list.rect.x, lado.games.list.rect.w),
        (0.6, 0.38)
    );
    assert_eq!(lado.systems, theme.view("lista").systems);
    let vitrine = theme.view("vitrine");
    assert_eq!(vitrine.games.header, archr_ui::layout::Header::Full);
    assert_eq!(
        vitrine.games.list.mark,
        archr_ui::layout::Mark::Bar,
        "the rest is inherited"
    );
    assert_eq!(theme.view("ruim").systems, theme.view("lista").systems);
}

#[test]
fn every_key_the_default_theme_uses_is_known() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../themes/default/theme.toml"
    ))
    .unwrap();
    let table: toml::Table = source.parse().unwrap();
    for key in table.keys() {
        assert!(
            archr_ui::theme::KNOWN_KEYS.contains(&key.as_str()),
            "themes/default/theme.toml uses {key}, which the loader warns about"
        );
    }
}

#[test]
fn style_keys_inherit_and_reject_bad_values_one_by_one() {
    let builtin = Theme::builtin();
    assert_eq!(
        (builtin.corners, builtin.border_width, builtin.shadow),
        (1.0, 1.0, archr_ui::ShadowStyle::Soft)
    );
    assert!(!builtin.pixel_art && !builtin.pixel_images && !builtin.steps);
    let split = load("art_scaling = 'smooth'\nimage_scaling = 'pixel'");
    assert!(
        !split.pixel_art && split.pixel_images,
        "console art and theme pictures apart"
    );
    let pixel = load(
        "corners = 0\nborder_width = 3\nshadow = 'HARD'\nart_scaling = 'pixel'\neasing = 'steps'",
    );
    assert_eq!(
        (pixel.corners, pixel.border_width, pixel.shadow),
        (0.0, 3.0, archr_ui::ShadowStyle::Hard)
    );
    assert!(pixel.pixel_art && pixel.steps);
    let mut bad = load("corners = 1.5\nborder_width = 0\nshadow = 'blur'\nart_scaling = true\neasing = 'bounce'\nmargin = 0.05");
    assert_eq!(bad.margin, 0.05, "valid neighbours still apply");
    bad.margin = builtin.margin;
    assert_eq!(bad, builtin);
}

#[test]
fn pictures_frames_and_text_keys_parse_inherit_and_drop_bad_entries() {
    let builtin = Theme::builtin();
    assert_eq!(
        (builtin.font_scale, builtin.font_grid, builtin.font_min),
        (1.0, 0.0, 8.0)
    );
    assert_eq!(load("font_min = 12").font_min, 12.0);
    assert_eq!(
        load("font_min = 40").font_min,
        8.0,
        "out of range keeps the default"
    );
    assert!(builtin.font_smoothing && builtin.text_outline.is_none());
    assert!(builtin.frames.is_empty() && builtin.background_image.is_none());
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("frames")).unwrap();
    for file in ["frames/row.png", "sea.png"] {
        fs::write(dir.path().join(file), b"png").unwrap();
    }
    write_theme(
        dir.path(),
        "font_scale = 1.5\nfont_grid = 8\nfont_smoothing = false\n\
         text_outline = { color = '#3F2214', width = 2, ink = '#FFFFFF' }\n\
         background_image = 'sea.png'\n\
         [frames.row]\nimage = 'frames/row.png'\nslice = [4, 3, 4, 5]\nscale = 2\npad = 2\ntile = true\n\
         [frames.selected]\nimage = 'frames/missing.png'\n\
         [frames.panel]\nimage = '../sea.png'\n\
         [frames.window]\nimage = 'sea.png'\n",
    );
    let theme = Theme::load(dir.path());
    assert_eq!((theme.font_scale, theme.font_grid), (1.5, 8.0));
    assert!(!theme.font_smoothing);
    let outline = theme.text_outline.unwrap();
    assert_eq!((outline.width, outline.ink.map(|c| c.r)), (2.0, Some(255)));
    assert!(theme
        .background_image
        .as_ref()
        .unwrap()
        .ends_with("sea.png"));
    assert_eq!(
        theme.frames.len(),
        1,
        "missing, escaping and unknown frames are dropped"
    );
    let row = theme.frame("row").unwrap();
    assert_eq!(
        (row.slice, row.scale, row.pad, row.tile),
        ([4, 3, 4, 5], 2.0, [2.0; 4], true)
    );
    let bad =
        load("font_scale = 3\nfont_grid = -1\nfont_smoothing = 'no'\ntext_outline = { width = 2 }");
    assert_eq!(bad, builtin);
}

#[cfg(unix)]
#[test]
fn decorations_resolve_inside_the_theme_and_links_out_of_it_are_refused() {
    let root = TempDir::new().unwrap();
    let dir = root.path().join("tema");
    fs::create_dir_all(dir.join("decor")).unwrap();
    fs::write(dir.join("decor/crab.png"), b"png").unwrap();
    fs::write(root.path().join("secret.png"), b"png").unwrap();
    std::os::unix::fs::symlink(root.path().join("secret.png"), dir.join("decor/out.png")).unwrap();
    write_theme(
        &dir,
        "[view.lista.systems]\ndecor = [{ image = 'decor/crab.png' }, { image = 'decor/out.png' }, { image = 'decor/none.png' }]",
    );
    let theme = Theme::load(&dir);
    assert!(theme
        .decor_file("decor/crab.png")
        .is_some_and(|p| p.ends_with("decor/crab.png")));
    assert_eq!(
        theme.decor_file("decor/out.png"),
        None,
        "the link leaves the theme"
    );
    assert_eq!(theme.decor_file("decor/none.png"), None);
    assert_eq!(
        theme.view("lista").systems.decor.len(),
        3,
        "drawn only when resolved"
    );
}

#[test]
fn shadow_keys_are_optional_and_checked() {
    let builtin = Theme::builtin();
    assert_eq!(
        (
            builtin.shadow_color,
            builtin.shadow_blur,
            builtin.shadow_offset
        ),
        (None, None, None),
        "the launcher's own shadow"
    );
    let theme = load("shadow_color = '#10204080'\nshadow_blur = 0.05\nshadow_offset = -0.01");
    assert_eq!(
        theme.shadow_color,
        Some(Rgba {
            r: 0x10,
            g: 0x20,
            b: 0x40,
            a: 0x80
        })
    );
    assert_eq!(
        (theme.shadow_blur, theme.shadow_offset),
        (Some(0.05), Some(-0.01))
    );
    // Out of range or of the wrong type: warned and left as the default.
    let wrong = load("shadow_color = 3\nshadow_blur = 0.5\nshadow_offset = 'down'\nmargin = 0.2");
    assert_eq!(
        (wrong.shadow_color, wrong.shadow_blur, wrong.shadow_offset),
        (None, None, None)
    );
    assert_eq!(wrong.margin, 0.2);
}

#[test]
fn style_primitives_are_optional_and_inherit() {
    use archr_ui::theme::{FocusStyle, MotionStyle, FOCUS_SCALE};
    let builtin = Theme::builtin();
    assert_eq!(builtin.glass, None);
    assert_eq!(builtin.gradient, None);
    assert_eq!(builtin.focus_ring, None);
    assert_eq!(
        (builtin.focus, builtin.focus_scale, builtin.motion),
        (FocusStyle::Pill, FOCUS_SCALE, MotionStyle::Tween)
    );
    let theme = load(
        "glass = { fill = '#FFFFFF30', blur = 0.02 }\n\
         focus = 'lift'\nfocus_scale = 1.1\n\
         focus_ring = { color = '#0A84FF', width = 3 }\n\
         motion = 'spring'\n\
         gradient = { from = '#101010', to = '#303030', angle = 90 }",
    );
    let glass = theme.glass.unwrap();
    assert_eq!((glass.fill.a, glass.blur), (0x30, 0.02));
    assert_eq!(
        glass.border,
        builtin.glass_or_default().border,
        "the rest inherited"
    );
    assert_eq!((theme.focus, theme.focus_scale), (FocusStyle::Lift, 1.1));
    let ring = theme.focus_ring.unwrap();
    assert_eq!((ring.color.b, ring.width), (0xFF, 3.));
    assert_eq!(theme.motion, MotionStyle::Spring);
    let gradient = theme.gradient.unwrap();
    assert_eq!(
        (gradient.from.r, gradient.to.r, gradient.angle),
        (0x10, 0x30, 90.)
    );
    // Wrong values: each one warned about and left as the default.
    let wrong = load(
        "glass = 'frosted'\nfocus = 'glow'\nfocus_scale = 2\n\
         focus_ring = { width = 2 }\nmotion = 3\ngradient = { from = '#000000' }\n\
         margin = 0.2",
    );
    assert_eq!(
        (wrong.glass, wrong.focus_ring, wrong.gradient),
        (None, None, None)
    );
    assert_eq!(
        (wrong.focus, wrong.focus_scale, wrong.motion),
        (FocusStyle::Pill, FOCUS_SCALE, MotionStyle::Tween)
    );
    assert_eq!(wrong.margin, 0.2);
}

/// The view a theme opens with: its `default_view`, else the first of its
/// own views by id, else its base's ("lista" for the builtin).
#[test]
fn the_default_view_is_the_themes_own() {
    let views = "[view.zebra]\nname = 'Z'\n[view.bravo]\nname = 'B'\n";
    assert_eq!(load(views).default_view, "bravo");
    assert_eq!(
        load(&format!("default_view = 'zebra'\n{views}")).default_view,
        "zebra"
    );
    // A name that is no view: the rule above, as if there were none.
    assert_eq!(
        load(&format!("default_view = 'nada'\n{views}")).default_view,
        "bravo"
    );
    // An inherited view can be the default too.
    assert_eq!(load("default_view = 'lista'\n").default_view, "lista");
    assert_eq!(load("margin = 0.2").default_view, "lista");
    // The shipped themes open on their "lista" (Ellegance's shelves).
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    for theme in ["default", "ellegance", "praia"] {
        assert_eq!(
            Theme::load(&shipped.join(theme)).default_view,
            "lista",
            "{theme}"
        );
    }
}
