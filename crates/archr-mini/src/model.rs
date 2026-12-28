//! What each screen shows, read from the loop's state (`archr_launcher::host`)
//! and the screen state (`Shell`): no state of its own.
use crate::{
    grid::{icon, Grid, Text},
    palette::Palette,
    ui::{Row, Rows, StatusLine, Words},
    views::{self, KeyCap, ListScreen},
};
use archr_launcher::state::{App, DataSource, QuickItem, Screen};
use archr_ui::{
    i18n::I18n,
    keyboard::{Key, Keyboard},
    settings::{Kind, Page, Settings},
    shell::Shell,
    status::Radio,
    HintButton,
};

/// Sistema › Clássico › Listas de jogos: `list` (default) or `shelf`.
pub const GAMES_VIEW: &str = "launcher.mini.games_view";
/// Columns of the shelf on a screen of 320 logical pixels or more, else.
pub const SHELF_COLUMNS: (usize, usize) = (3, 2);

/// The Clássico's own choices (Sistema › Clássico).
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub palette: Palette,
    /// The games lists as a shelf of text cards.
    pub shelf: bool,
}

/// The Clássico's own place on a screen, beside the loop's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Focus {
    /// The cursor is on the systems screen's Continuar row (above row 0).
    pub on_continue: bool,
    /// The battery went below Power › Low: its percent, until a press.
    pub battery_low: Option<u8>,
    /// The other launcher failed 3 times (true: it was the full one, so
    /// the Clássico opened), until a press (m09c).
    pub fallback: Option<bool>,
}

/// What a drawn frame tells the loop back (as the full launcher's).
#[derive(Clone, Copy, Debug, Default)]
pub struct Readback {
    /// Description lines below the details view.
    pub details_overflow: Option<usize>,
    /// The same for an app's detail screen.
    pub app_overflow: Option<usize>,
}

/// The status line from the status readers.
pub fn status_line(shell: &Shell) -> StatusLine {
    let Some(status) = shell.status.as_ref() else {
        return StatusLine::default();
    };
    StatusLine {
        clock: status.clock.clone(),
        battery: status.battery.map(|b| (i32::from(b.percent), b.charging)),
        wifi: match status.wifi {
            Radio::Off => None,
            Radio::On => Some(0),
            Radio::Connected => Some(3),
        },
        bluetooth: status.bluetooth == Radio::Connected,
    }
}

/// Which part of the systems screen a row belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Collections,
    Systems,
    Apps,
}

fn group(name: &str, data: &dyn DataSource) -> Group {
    if data.apps().iter().any(|a| a.key == name)
        || name == archr_ui::apps::PLAYER
        || archr_ui::modules::system_row(name)
    {
        Group::Apps
    } else if name.starts_with('@') {
        Group::Collections
    } else {
        Group::Systems
    }
}

/// A row's name, as the full launcher names it.
pub fn system_title(name: &str, data: &dyn DataSource, catalog: &I18n) -> String {
    if let Some(app) = data.apps().iter().find(|a| a.key == name) {
        return app.name.clone();
    }
    match name {
        "@favorites" => catalog.text("collections.favorites"),
        "@recent" => catalog.text("collections.recent"),
        archr_ui::modules::SYSTEM => catalog.text("settings.modules"),
        archr_ui::moonlight::SYSTEM => "Moonlight".to_owned(),
        archr_ui::apps::PLAYER => "Archer Player".to_owned(),
        _ => data
            .systems()
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.fullname.clone())
            .unwrap_or_else(|| name.to_owned()),
    }
}

fn system_count(name: &str, data: &dyn DataSource) -> usize {
    if name.starts_with('@') && !archr_ui::modules::system_row(name) {
        data.collection_len(name)
    } else {
        data.systems()
            .iter()
            .find(|s| s.name == name)
            .map_or(0, |s| s.game_count as usize)
    }
}

/// The systems screen's rows: Continuar first (the last game, when there
/// is one), then the rows with their section headings; and where the
/// cursor's row lands among them.
pub fn systems_rows(
    app: &App,
    data: &dyn DataSource,
    catalog: &I18n,
    focus: Focus,
) -> (Vec<Row>, usize) {
    let names = app.rows(data);
    let mut rows = Vec::with_capacity(names.len() + 4);
    let mut selected = 0;
    if let Some(recent) = app.recent.first() {
        let short = data
            .systems()
            .iter()
            .find(|s| s.name == recent.system)
            .map_or(recent.system.to_uppercase(), |s| s.name.to_uppercase());
        let text = catalog.format("mini.continue", &[("name", &recent.name)]);
        rows.push(Row::new(text).right(short));
    }
    let mut last = None;
    for (i, name) in names.iter().enumerate() {
        let g = group(name, data);
        if last != Some(g) {
            rows.push(Row::section(catalog.text(match g {
                Group::Collections => "mini.collections",
                Group::Systems => "mini.systems",
                Group::Apps => "mini.apps",
            })));
            last = Some(g);
        }
        if i == app.cursor {
            selected = rows.len();
        }
        let right = if g == Group::Apps && !archr_ui::modules::system_row(name) {
            "app".to_owned()
        } else {
            system_count(name, data).to_string()
        };
        rows.push(Row::new(system_title(name, data, catalog)).right(right));
    }
    if focus.on_continue && !app.recent.is_empty() {
        selected = 0;
    }
    (rows, selected)
}

/// Draws what the loop's state shows now, with the notice over it.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    g: &mut Grid,
    look: &Look,
    app: &App,
    data: &dyn DataSource,
    shell: &Shell,
    settings: Option<&Settings>,
    focus: Focus,
    unix: u64,
) -> Readback {
    g.clear();
    let mut back = Readback::default();
    let cx = Cx {
        look,
        app,
        data,
        shell,
        catalog: &shell.catalog,
        status: status_line(shell),
        on: shell.catalog.text("settings.on"),
        off: shell.catalog.text("settings.off"),
        focus,
        unix,
    };
    if let Some(text) = &shell.transition {
        views::pending(g, "ArcherOS", &cx.status, text, ("", ""));
    } else if let Some(state) = settings {
        cx.settings(g, state);
        if let Some((question, detail, hints)) = state.dialog(cx.catalog) {
            let buttons: Vec<String> = hints
                .unwrap_or_default()
                .iter()
                .map(|(b, k)| format!("{} {}", hint_text(*b), cx.catalog.text(k)))
                .collect();
            crate::ui::dialog(g, Some(&question), detail.as_deref(), &buttons, None, None);
        }
    } else if let Some(session) = &shell.app {
        back.app_overflow = cx.app(g, session);
    } else if let Some(lobby) = &shell.lobby {
        cx.lobby(g, lobby);
    } else if let Some(state) = &shell.moonlight {
        cx.moonlight(g, state);
    } else {
        back = cx.screen(g, &app.screen, app.cursor);
    }
    if app.choice_shown() {
        let c = cx.catalog;
        g.clear();
        let (full, classic) = (c.text("mini.ui_full"), c.text("mini.name"));
        let (dfull, dclassic) = (c.text("mini.choice_full"), c.text("mini.choice_classic"));
        views::first_boot(
            g,
            &c.text("mini.choice_title"),
            [(&full, &dfull), (&classic, &dclassic)],
            app.launcher_choice == Some(true),
            &c.text("mini.choice_later"),
            &c.text("mini.choice_keys"),
        );
        return back;
    }
    if let Some(full_failed) = cx.focus.fallback {
        let c = cx.catalog;
        let (title, body) = if full_failed {
            ("mini.fallback_full_title", "mini.fallback_full")
        } else {
            ("mini.fallback_classic_title", "mini.fallback_classic")
        };
        crate::ui::dialog(
            g,
            Some(&c.text(title)),
            Some(&c.text(body)),
            &["OK".to_owned()],
            Some(0),
            Some(280),
        );
        return back;
    }
    // The newest notice in the corner (m10b); the low battery question.
    if let Some(toast) = shell.toasts.shown().first() {
        let detail = Some(toast.toast.detail.as_str()).filter(|d| !d.is_empty());
        crate::ui::toast(g, &toast.toast.title, detail);
    }
    if let Some(level) = cx.focus.battery_low {
        let title = cx
            .catalog
            .format("mini.battery_title", &[("percent", &level.to_string())]);
        let body = cx.catalog.text("mini.battery_body");
        crate::ui::dialog(
            g,
            Some(&title),
            Some(&body),
            &["OK".to_owned()],
            Some(0),
            Some(220),
        );
    }
    if let Some(banner) = shell
        .banner
        .as_deref()
        .filter(|_| shell.transition.is_none())
    {
        let mut lines = banner.lines();
        let title = lines.next().unwrap_or_default();
        crate::ui::toast(g, title, lines.next());
    }
    back
}

/// What every screen reads.
struct Cx<'a> {
    look: &'a Look,
    app: &'a App,
    data: &'a dyn DataSource,
    shell: &'a Shell,
    catalog: &'a I18n,
    status: StatusLine,
    on: String,
    off: String,
    focus: Focus,
    unix: u64,
}

impl Cx<'_> {
    fn words(&self) -> Words<'_> {
        Words {
            on: &self.on,
            off: &self.off,
        }
    }
    fn text(&self, key: &str) -> String {
        self.catalog.text(key)
    }

    fn screen(&self, g: &mut Grid, screen: &Screen, cursor: usize) -> Readback {
        match screen {
            Screen::Systems => self.systems(g),
            Screen::Games { system, folder } => self.games(g, system, folder, cursor),
            Screen::QuickMenu { game } => {
                let (under, under_cursor) = self.app.backdrop();
                if !matches!(under, Screen::QuickMenu { .. }) {
                    self.screen(g, under, under_cursor);
                }
                self.menu(g, game.as_ref());
            }
            Screen::Details { system, game } => {
                return Readback {
                    details_overflow: Some(self.details(g, system, *game)),
                    ..Readback::default()
                };
            }
            Screen::Search { system } => self.search(g, system),
            _ => {
                let text = self.text("mini.pending");
                let back = self.text("hint.back");
                views::pending(g, "ArcherOS", &self.status, &text, ("B", &back));
            }
        }
        Readback::default()
    }

    fn systems(&self, g: &mut Grid) {
        let (app, data, catalog) = (self.app, self.data, self.catalog);
        let (rows, selected) = systems_rows(app, data, catalog, self.focus);
        let mut panel = Vec::new();
        match app.recent.first().filter(|_| self.focus.on_continue) {
            Some(recent) => {
                panel.push(recent.name.to_uppercase());
                panel.push(self.text("mini.continue_from"));
                let mut line = system_title(&recent.system, data, catalog);
                if let Some(at) = recent.left {
                    let ago = catalog.relative_time(at, self.unix);
                    line = format!(
                        "{line} · {}",
                        catalog.format("mini.saved", &[("ago", &ago)])
                    );
                }
                panel.push(line);
            }
            None => {
                let name = app.rows(data).get(app.cursor).cloned().unwrap_or_default();
                panel.push(system_title(&name, data, catalog).to_uppercase());
                if let Some((maker, year)) = data.manufacturer(&name) {
                    let line: Vec<&str> = [maker, year]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !line.is_empty() {
                        panel.push(line.join(" · "));
                    }
                }
                let n = system_count(&name, data);
                panel.push(catalog.plural("games.count", n as f64, &[("count", &n.to_string())]));
            }
        }
        let row = |i: usize| rows[i].clone();
        let (open, menu, options) = (
            self.text("hint.open"),
            self.text("hint.menu"),
            self.text("mini.options"),
        );
        views::list_screen(
            g,
            &ListScreen {
                title: "ArcherOS",
                status: &self.status,
                rows: Rows::of(rows.len(), &row),
                selected,
                panel: &panel,
                hints: &[("A", &open), ("Y", &menu), ("START", &options)],
                words: self.words(),
                ratio: 0.6,
            },
        );
    }

    fn games(&self, g: &mut Grid, system: &str, folder: &str, cursor: usize) {
        let (data, catalog) = (self.data, self.catalog);
        let title = system_title(system, data, catalog);
        let games = data.games(system);
        let level = App::level(data, system, folder);
        let len = App::list_len(data, system, folder);
        let row = |i: usize| -> Row {
            if let Some(name) = level.as_ref().and_then(|l| l.folder(i)) {
                let count = level
                    .as_ref()
                    .and_then(|l| l.folders.get(i))
                    .map_or(0, |f| f.1);
                return Row {
                    folder: true,
                    ..Row::new(name).right(count.to_string())
                };
            }
            let game = App::list_game(data, system, folder, i).and_then(|n| games.get(n));
            game.map_or_else(Row::default, |game| Row {
                star: game.favorite,
                ..Row::new(game.name.clone())
            })
        };
        let game = App::list_game(data, system, folder, cursor).and_then(|n| games.get(n));
        let mut panel = Vec::new();
        let mut facts = Vec::new();
        if let Some(game) = game {
            panel.push(game.name.clone());
            if !game.details.genre.is_empty() {
                facts.push(game.details.genre.clone());
            }
            if let Some(players) = &game.players {
                facts.push(catalog.plural(
                    "mini.players",
                    players.parse().unwrap_or(1.),
                    &[("count", players)],
                ));
            }
            let year = game.year.map(|y| y.to_string()).unwrap_or_default();
            let maker = &game.details.developer;
            let line: Vec<&str> = [year.as_str(), maker.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
            if !facts.is_empty() {
                panel.push(facts.join(" · "));
            }
            if !line.is_empty() {
                panel.push(line.join(" · "));
            }
        }
        let position = if len > 0 {
            catalog.format(
                "mini.count",
                &[
                    ("n", &(cursor + 1).to_string()),
                    ("total", &len.to_string()),
                ],
            )
        } else {
            String::new()
        };
        panel.push(position.clone());
        if let Some(game) = game {
            if let Some(at) = game.last_played {
                let ago = catalog.relative_time(at, self.unix);
                panel.push(catalog.format("details.played", &[("ago", &ago)]));
            }
        }
        if self.shell.loading && len == 0 {
            panel.push(self.text("mini.loading"));
        }
        let (play, back, fav, menu) = (
            self.text("hint.play"),
            self.text("hint.back"),
            self.text("hint.favorite"),
            self.text("hint.menu"),
        );
        let hints = [
            ("A", play.as_str()),
            ("B", &back),
            ("X", &fav),
            ("Y", &menu),
        ];
        if self.look.shelf {
            let info = [position.as_str()]
                .into_iter()
                .chain(
                    panel
                        .get(1)
                        .filter(|line| **line != position)
                        .map(String::as_str),
                )
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            views::shelf(
                g,
                &title,
                &self.status,
                &Rows::of(len, &row),
                cursor,
                &info,
                &hints,
            );
        } else {
            views::list_screen(
                g,
                &ListScreen {
                    title: &title,
                    status: &self.status,
                    rows: Rows::of(len, &row),
                    selected: cursor,
                    panel: &panel,
                    hints: &hints,
                    words: self.words(),
                    ratio: 0.6,
                },
            );
        }
    }

    /// The game menu's rows (with its sections) and the cursor's place.
    fn menu_rows(&self, game: Option<&(String, usize)>) -> (Vec<Row>, usize) {
        let (app, data, catalog) = (self.app, self.data, self.catalog);
        let items = app.quick_menu_items(data);
        let found = game.and_then(|(s, n)| data.games(s).get(*n));
        let mut rows = Vec::with_capacity(items.len() + 2);
        let mut selected = 0;
        let mut last = None;
        for (i, item) in items.iter().enumerate() {
            let section = item.section();
            if section.is_some() && section != last {
                rows.push(Row::section(catalog.text(section.unwrap_or_default())));
            }
            last = section;
            if i == app.cursor {
                selected = rows.len();
            }
            let label = match item {
                QuickItem::Module(m) => app
                    .quick_module(*m, data)
                    .map(|(_, q)| q.label.clone())
                    .unwrap_or_default(),
                _ => catalog.text(item.key()),
            };
            let mut row = Row::new(label);
            match item {
                QuickItem::Favorite => row.toggle = Some(found.is_some_and(|g| g.favorite)),
                QuickItem::Folders => {
                    row.toggle = Some(app.list_system().is_some_and(|s| data.shows_folders(s)))
                }
                QuickItem::FavoritesFirst => row.toggle = Some(data.favorites_first()),
                QuickItem::Saves => {
                    let count = app.progress.saves.len().to_string();
                    let value = match app.progress.latest() {
                        Some(at) => catalog.format(
                            "menu.saves_value",
                            &[
                                ("count", &count),
                                ("ago", &catalog.relative_time(at, self.unix)),
                            ],
                        ),
                        None => count,
                    };
                    row.right = Some(value);
                }
                QuickItem::Shots => row.right = Some(app.progress.shots.len().to_string()),
                QuickItem::Core => row.value = Some(app.core_label(catalog)),
                QuickItem::Mangohud => {
                    row.value = Some(catalog.text(match app.selected_mangohud().0 {
                        "" => "menu.as_system",
                        "1" => "settings.on",
                        _ => "settings.off",
                    }))
                }
                QuickItem::Npu => {
                    row.value = Some(catalog.text(match app.selected_npu().0 {
                        "" => "menu.as_system",
                        value => archr_ui::settings::npu_label(value),
                    }))
                }
                QuickItem::OutputScale => {
                    row.value = Some(catalog.text(match app.selected_output().0 {
                        "" => "menu.as_system",
                        value => archr_ui::settings::output_scale_label(value),
                    }))
                }
                QuickItem::Compat => {
                    row.value = Some(catalog.text(match app.selected_compat() {
                        ("debian", _) => "menu.compat_debian",
                        ("native", _) => "menu.compat_native",
                        _ => "menu.compat_auto",
                    }))
                }
                _ => {}
            }
            rows.push(row);
        }
        (rows, selected)
    }

    fn menu(&self, g: &mut Grid, game: Option<&(String, usize)>) {
        let (rows, selected) = self.menu_rows(game);
        let title = game
            .and_then(|(s, n)| self.data.games(s).get(*n))
            .map_or_else(|| self.text("menu.title"), |g| g.name.clone());
        let row = |i: usize| rows[i].clone();
        views::menu(
            g,
            &title,
            &Rows::of(rows.len(), &row),
            selected,
            &self.words(),
        );
    }

    fn details(&self, g: &mut Grid, system: &str, game: usize) -> usize {
        let (app, data, catalog) = (self.app, self.data, self.catalog);
        let Some(found) = data.games(system).get(game) else {
            return 0;
        };
        let d = &found.details;
        let mut line = vec![system_title(system, data, catalog)];
        if let Some(at) = found.last_played {
            let ago = catalog.relative_time(at, self.unix);
            line.push(catalog.format("details.played", &[("ago", &ago)]));
        }
        if d.playtime > 0 {
            let (h, m) = (d.playtime / 3600, d.playtime % 3600 / 60);
            line.push(if h > 0 {
                format!("{h} h {m} min")
            } else {
                format!("{m} min")
            });
        }
        let line = line.join(" · ");
        let mut facts = Vec::new();
        let mut fact = |key: &str, value: String| {
            if !value.is_empty() {
                facts.push((catalog.text(key), value));
            }
        };
        fact("details.genre", d.genre.clone());
        fact("details.players", found.players.clone().unwrap_or_default());
        fact(
            "details.released",
            found
                .year
                .map(|y| y.to_string())
                .unwrap_or_else(|| d.released.chars().take(4).collect()),
        );
        fact("details.developer", d.developer.clone());
        fact(
            "details.rating",
            d.rating
                .map(|r| format!("{}{}{}", r / 10, catalog.text("details.decimal"), r % 10))
                .unwrap_or_default(),
        );
        let description = if d.description.is_empty() {
            self.text("details.no_description")
        } else {
            d.description.clone()
        };
        let mut progress = Vec::new();
        if !app.progress.saves.is_empty() {
            progress.push(format!(
                "{}: {}",
                self.text("menu.saves"),
                app.progress.saves.len()
            ));
        }
        if !app.progress.shots.is_empty() {
            progress.push(format!(
                "{}: {}",
                self.text("menu.shots"),
                app.progress.shots.len()
            ));
        }
        let (play, fav, rescrape) = (
            self.text("hint.play"),
            self.text("hint.favorite"),
            self.text("details.rescrape"),
        );
        let (back, scroll) = (self.text("hint.back"), self.text("details.scroll"));
        let title = self.text("menu.details");
        views::details(
            g,
            &views::Details {
                status_title: &title,
                status: &self.status,
                name: &found.name,
                line: &line,
                facts: &facts,
                description: &description,
                scroll: app.details_scroll,
                progress: &progress,
                buttons: &[("A", &play), ("X", &fav), ("R", &rescrape)],
                focus: Some(app.details_focus),
                hints: &[("B", &back), ("↑↓", &scroll)],
            },
        )
    }

    /// The keyboard's keys with their labels (letters in capitals when
    /// `upper` or shifted) and widths.
    fn keycaps(&self, keyboard: &Keyboard, upper: bool) -> Vec<Vec<KeyCap>> {
        let label = |key: &Key| -> String {
            match key {
                Key::Char(t) if upper || keyboard.shifted => t.to_uppercase(),
                Key::Char(t) => (*t).to_owned(),
                Key::Shift => "⇧".into(),
                Key::Back => self.text("hint.delete"),
                Key::Space => self.text("mini.space"),
                Key::Layer(_, name) => (*name).to_owned(),
                Key::Clear => self.text("mini.clear"),
                Key::Cancel => self.text("hint.back"),
                Key::Reset => self.text("menu.default"),
                Key::Submit => "OK".into(),
            }
        };
        keyboard
            .rows()
            .iter()
            .map(|row| {
                row.iter()
                    .map(|key| KeyCap {
                        label: label(key),
                        weight: keyboard.width(*key),
                    })
                    .collect()
            })
            .collect()
    }

    /// Settings, page by page, in text (m06, m07, m07b, m09).
    fn settings(&self, g: &mut Grid, state: &Settings) {
        let catalog = self.catalog;
        let page = state.page();
        let hints: Vec<(String, String)> = state
            .hints()
            .iter()
            .map(|(button, key)| (hint_text(*button), catalog.text(key)))
            .collect();
        let hints: Vec<(&str, &str)> = hints
            .iter()
            .map(|(b, l)| (b.as_str(), l.as_str()))
            .collect();
        let here = catalog.text(page.title());
        let title = match (page, state.parent_page()) {
            (Page::Root, _) => catalog.text("settings.title"),
            (_, Page::Root) => here,
            (_, parent) => format!("{} / {here}", catalog.text(parent.title())),
        };
        if let Some(keyboard) = state.keyboard.as_ref().filter(|_| page == Page::Keyboard) {
            let label = state
                .keyboard_target
                .and_then(|id| {
                    let under = state.under_keyboard()?;
                    let row = under.visible_rows().into_iter().find(|r| r.id == id)?;
                    Some(under.label(&row))
                })
                .unwrap_or_default();
            let rows = self.keycaps(keyboard, false);
            views::entry(
                g,
                &title,
                &self.status,
                &catalog.text(&label),
                &keyboard.display(),
                &rows,
                Some(keyboard.selected()),
                &hints,
            );
            return;
        }
        if let Some(picker) = state.picker.as_ref() {
            let mut rows = Vec::with_capacity(picker.choices.len() + picker.groups.len());
            let mut selected = 0;
            for (i, choice) in picker.choices.iter().enumerate() {
                if let Some((heading, _)) = picker.groups.iter().find(|(_, first)| *first == i) {
                    rows.push(Row::section(catalog.text(heading)));
                }
                if i == picker.cursor {
                    selected = rows.len();
                }
                rows.push(Row::new(state.choice_text(picker.row.id, choice, catalog)));
            }
            let row = |i: usize| rows[i].clone();
            let title = format!("{title} / {}", catalog.text(&state.label(&picker.row)));
            views::full_list(
                g,
                &title,
                &self.status,
                &Rows::of(rows.len(), &row),
                selected,
                &hints,
                &self.words(),
            );
            return;
        }
        if self.special(g, state, &title, &hints) {
            return;
        }
        match page {
            Page::Root => {
                let categories = state.categories();
                let rows: Vec<Row> = categories
                    .iter()
                    .map(|(p, ..)| Row::new(catalog.text(p.title())))
                    .collect();
                let at = state.cursor.min(categories.len().saturating_sub(1));
                let panel = categories.get(at).map_or_else(Vec::new, |(p, detail, _)| {
                    vec![catalog.text(p.title()).to_uppercase(), catalog.text(detail)]
                });
                let row = |i: usize| rows[i].clone();
                views::list_screen(
                    g,
                    &ListScreen {
                        title: &title,
                        status: &self.status,
                        rows: Rows::of(rows.len(), &row),
                        selected: at,
                        panel: &panel,
                        hints: &hints,
                        words: self.words(),
                        ratio: 0.5,
                    },
                );
            }
            Page::Wifi => self.wifi(g, state, &title, &hints),
            _ => {
                let visible = state.visible_rows();
                if visible.is_empty() {
                    let text = self.text("mini.pending");
                    let back = self.text("hint.back");
                    views::pending(g, &title, &self.status, &text, ("B", &back));
                    return;
                }
                let mut rows = Vec::with_capacity(visible.len() + 4);
                let mut selected = 0;
                for (i, r) in visible.iter().enumerate() {
                    if let Some(section) = r.section {
                        rows.push(Row::section(catalog.text(section)));
                    }
                    if i == state.cursor {
                        selected = rows.len();
                    }
                    let mut row = Row::new(catalog.text(&state.label(r)));
                    row.dim = state.disabled(r.id);
                    let value = state.value(r.id);
                    match r.kind {
                        Kind::Toggle => row.toggle = Some(value == "1"),
                        Kind::Check => row.check = Some(value == "1"),
                        Kind::Value | Kind::Slider { .. } => {
                            row.value = Some(state.display_value(r.id, catalog))
                        }
                        Kind::Action => {
                            let shown = state.display_value(r.id, catalog);
                            let shown = shown.trim_end_matches('›').trim_end();
                            if !shown.is_empty() {
                                row.right = Some(shown.to_owned());
                            }
                        }
                    }
                    rows.push(row);
                }
                let mut panel = Vec::new();
                if let Some(r) = visible.get(state.cursor) {
                    panel.push(catalog.text(&state.label(r)).to_uppercase());
                    if let Some(subtitle) = state.subtitle(r) {
                        panel.push(catalog.text(&subtitle));
                    }
                }
                let row = |i: usize| rows[i].clone();
                views::list_screen(
                    g,
                    &ListScreen {
                        title: &title,
                        status: &self.status,
                        rows: Rows::of(rows.len(), &row),
                        selected,
                        panel: &panel,
                        hints: &hints,
                        words: self.words(),
                        ratio: 0.58,
                    },
                );
            }
        }
    }

    /// Network › Wi-Fi (m07): the switch, the networks with their bars and
    /// locks, by section (joined, nearby), and the hidden network.
    fn wifi(&self, g: &mut Grid, state: &Settings, title: &str, hints: &[(&str, &str)]) {
        let catalog = self.catalog;
        let mut rows = vec![Row {
            toggle: Some(state.value(archr_ui::settings::Id::WifiSwitch) == "1"),
            ..Row::new(catalog.text("settings.wifi"))
        }];
        let mut selected = 0;
        let mut last = None;
        let ip = self
            .shell
            .status
            .as_ref()
            .and_then(|s| s.network.as_ref())
            .map(|n| n.1.clone())
            .unwrap_or_default();
        for (i, network) in state.networks.iter().enumerate() {
            if last != Some(network.connected) {
                let key = if network.connected {
                    "mini.wifi_joined"
                } else {
                    "mini.wifi_nearby"
                };
                rows.push(Row::section(catalog.text(key)));
                last = Some(network.connected);
            }
            if state.cursor == i + 1 {
                selected = rows.len();
            }
            let bars = (i32::from(network.signal) + 24) / 25;
            rows.push(Row {
                bars: Some(bars.clamp(1, 4)),
                lock: !network.security.is_empty() && network.security != "open",
                right: (network.connected && !ip.is_empty()).then(|| ip.clone()),
                ..Row::new(network.ssid.clone())
            });
        }
        if state.cursor == state.networks.len() + 1 {
            selected = rows.len();
        }
        rows.push(Row::new(catalog.text("settings.hidden")));
        let row = |i: usize| rows[i].clone();
        views::full_list(
            g,
            title,
            &self.status,
            &Rows::of(rows.len(), &row),
            selected,
            hints,
            &self.words(),
        );
    }

    /// The settings pages drawn their own way, by page; false when `page`
    /// is a plain page of rows.
    fn special(&self, g: &mut Grid, state: &Settings, title: &str, hints: &[(&str, &str)]) -> bool {
        let catalog = self.catalog;
        match state.page() {
            Page::Info => {
                let items: Vec<views::Card> = state
                    .info
                    .cards
                    .iter()
                    .map(|c| views::Card {
                        title: catalog.text(&c.detail.heading),
                        main: c
                            .lines
                            .first()
                            .map(|l| info_text(catalog, l))
                            .unwrap_or_default(),
                        second: c.lines.get(1).map(|l| info_text(catalog, l)),
                        percent: c.percent.map(i32::from),
                    })
                    .collect();
                views::cards(g, title, &self.status, &items, state.cursor, hints);
            }
            Page::InfoDetail(n) => {
                let Some(card) = state.info.cards.get(n) else {
                    return false;
                };
                let d = &card.detail;
                let heading = catalog.text(&d.heading);
                let sub = info_text(catalog, &d.subtitle);
                let mut y = views::headed(g, title, &self.status, &heading, &sub);
                let facts: Vec<(String, String)> = d
                    .rows
                    .iter()
                    .map(|(k, v)| (catalog.text(k), info_text(catalog, v)))
                    .collect();
                y = crate::ui::facts(g, 6, y, g.w - 12, &facts);
                g.hl(6, y + 1, g.w - 12, 1);
                y += 6;
                for m in &d.meters {
                    if y + 26 > g.h - 17 {
                        break;
                    }
                    let w = g.w;
                    g.text(6, y, &info_text(catalog, &m.label), Text::tone(2));
                    g.text(
                        w - 6,
                        y,
                        &info_text(catalog, &m.value),
                        Text::default().right(),
                    );
                    y += 14;
                    icon::bar(g, 6, y, w - 12, i32::from(m.percent.unwrap_or(0)));
                    y += 12;
                }
                crate::ui::footer(g, hints, None);
            }
            Page::MangohudItems => {
                crate::ui::status(g, title, &self.status);
                let on = state.mangohud_items();
                let items: Vec<(String, bool)> = archr_ui::settings::mangohud::ITEMS
                    .iter()
                    .map(|(id, key)| (catalog.text(key), on.contains(id)))
                    .collect();
                views::checks(g, &items, state.cursor);
                crate::ui::footer(g, hints, None);
            }
            Page::ModuleStore => {
                crate::ui::status(g, title, &self.status);
                let tabs: Vec<String> = archr_ui::modules::Tab::ALL
                    .iter()
                    .map(|t| catalog.text(t.key()))
                    .collect();
                let tab = archr_ui::modules::Tab::ALL
                    .iter()
                    .position(|t| *t == state.modules.tab)
                    .unwrap_or(0);
                views::tabs(g, &tabs, tab);
                let cards = state.modules.cards();
                let installed = |id: &str| state.modules.view.modules.iter().any(|m| m.id == id);
                let row = |i: usize| {
                    cards.get(i).map_or_else(Row::default, |c| {
                        let mut right = c.version.clone();
                        if installed(&c.id) {
                            right = format!(
                                "{right} · {}",
                                catalog.text("modules.installed").to_lowercase()
                            );
                        }
                        Row::new(c.title()).right(right)
                    })
                };
                let mut panel = Vec::new();
                if let Some(c) = cards.get(state.cursor) {
                    panel.push(c.title().to_uppercase());
                    panel.push(format!("{} · ★ {}", c.owner, c.stars));
                    panel.push(c.description.clone());
                    if c.reviewed {
                        panel.push(catalog.text("mini.reviewed"));
                    }
                }
                if state.modules.loading {
                    panel.push(catalog.text("mini.loading"));
                }
                views::tabbed(
                    g,
                    &Rows::of(cards.len(), &row),
                    state.cursor,
                    &panel,
                    &self.words(),
                );
                crate::ui::footer(g, hints, None);
            }
            Page::ModuleOffer | Page::ModuleInfo => {
                let Some(offer) = state.modules.offer.as_ref() else {
                    let text = self.text(if state.modules.loading {
                        "mini.loading"
                    } else {
                        "mini.pending"
                    });
                    views::pending(
                        g,
                        title,
                        &self.status,
                        &text,
                        ("B", &self.text("hint.back")),
                    );
                    return true;
                };
                let size = format!("{:.1} MB", offer.size as f64 / 1e6);
                let line = [offer.version.as_str(), &offer.author, &offer.license, &size]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                let mut y = views::headed(g, title, &self.status, offer.card.title(), &line);
                let w = g.w;
                for l in g.wrap(&offer.card.description, w - 12, crate::font::Size::Text) {
                    g.text(6, y, &l, Text::default());
                    y += 13;
                }
                y += 3;
                g.text(6, y, &self.text("mini.asks").to_uppercase(), Text::tone(2));
                y += 14;
                for p in &offer.permissions {
                    if y + 13 > g.h - 17 - 19 {
                        break;
                    }
                    let mut text = catalog.text(p.key);
                    if !p.detail.is_empty() {
                        text = format!("{text}: {}", p.detail);
                    }
                    g.text(6, y, if p.sensitive { "!" } else { "·" }, Text::default());
                    g.text(
                        16,
                        y,
                        &text,
                        Text::tone(if p.sensitive { 3 } else { 2 }).max(w - 22),
                    );
                    y += 13;
                }
                if let Some(blocked) = offer.blocked {
                    g.text(
                        6,
                        g.h - 17 - 32,
                        &catalog.text(blocked),
                        Text::default().max(w - 12),
                    );
                }
                crate::ui::footer(g, hints, None);
            }
            Page::UpdatePackages => {
                crate::ui::status(g, title, &self.status);
                let Some(report) = state.updates.report.as_ref() else {
                    return false;
                };
                let row = |i: usize| {
                    report.packages.get(i).map_or_else(Row::default, |p| {
                        let right = if p.old.is_empty() {
                            self.text("mini.new_package")
                        } else {
                            format!("{} → {}", p.old, p.new)
                        };
                        Row::new(p.name.clone()).right(right)
                    })
                };
                let (gw, gh) = (g.w, g.h);
                let at = crate::ui::Place {
                    x0: 0,
                    x1: gw,
                    top: 18,
                    bottom: gh - 17 - 15,
                    selected: state.cursor,
                };
                crate::ui::list(g, &Rows::of(report.packages.len(), &row), at, &self.words());
                g.dots(0, gh - 17 - 15, gw, 2);
                let n = report.packages.len();
                let info = format!(
                    "{} · {:.1} MB",
                    catalog.plural("mini.packages", n as f64, &[("count", &n.to_string())]),
                    report.download as f64 / 1e6
                );
                g.text(4, gh - 17 - 14, &info, Text::tone(2).max(gw - 8));
                crate::ui::footer(g, hints, None);
            }
            Page::Bluetooth => {
                let mut rows = vec![Row {
                    toggle: Some(state.value(archr_ui::settings::Id::BtSwitch) == "1"),
                    ..Row::new(catalog.text("settings.bluetooth"))
                }];
                let mut selected = 0;
                let mut last = None;
                for (i, d) in state.bt.iter().enumerate() {
                    if last != Some(d.paired) {
                        rows.push(Row::section(self.text(if d.paired {
                            "mini.bt_paired"
                        } else {
                            "mini.bt_nearby"
                        })));
                        last = Some(d.paired);
                    }
                    if state.cursor == i + 1 {
                        selected = rows.len();
                    }
                    let right = if d.connected {
                        Some(self.text("mini.bt_connected"))
                    } else if d.paired {
                        Some(self.text("mini.bt_paired_one"))
                    } else {
                        None
                    };
                    rows.push(Row {
                        right,
                        ..Row::new(d.name.clone())
                    });
                }
                if state.bt_scanning {
                    rows.push(Row {
                        dim: true,
                        ..Row::new(self.text("mini.bt_searching"))
                    });
                }
                let row = |i: usize| rows[i].clone();
                views::full_list(
                    g,
                    title,
                    &self.status,
                    &Rows::of(rows.len(), &row),
                    selected,
                    hints,
                    &self.words(),
                );
            }
            Page::PadTest => {
                use archr_ui::pad::Pad;
                use views::Lit;
                crate::ui::status(g, title, &self.status);
                let pad = &state.joypad;
                let w = g.w;
                if let Some((name, _)) = &pad.device {
                    g.text(6, 19, name, Text::tone(2).max(w - 12));
                }
                const PADS: [(Pad, &str); 17] = [
                    (Pad::A, "A"),
                    (Pad::B, "B"),
                    (Pad::X, "X"),
                    (Pad::Y, "Y"),
                    (Pad::L1, "L1"),
                    (Pad::R1, "R1"),
                    (Pad::L2, "L2"),
                    (Pad::R2, "R2"),
                    (Pad::Select, "SEL"),
                    (Pad::Start, "STA"),
                    (Pad::L3, "L3"),
                    (Pad::R3, "R3"),
                    (Pad::Fn, "FN"),
                    (Pad::Up, "↑"),
                    (Pad::Down, "↓"),
                    (Pad::Left, "←"),
                    (Pad::Right, "→"),
                ];
                let lits: Vec<(&str, Lit)> = PADS
                    .iter()
                    .map(|(p, n)| {
                        let bit = 1u32 << (*p as u32);
                        let lit = if pad.down & bit != 0 {
                            Lit::Down
                        } else if pad.seen & bit != 0 {
                            Lit::Seen
                        } else {
                            Lit::Never
                        };
                        (*n, lit)
                    })
                    .collect();
                let y = views::pads(g, &lits, 34) + 4;
                let s = 48.min(g.h - 17 - y - 18);
                if s >= 20 {
                    let [lx, ly, rx, ry] = pad.sticks.map(i32::from);
                    views::stick(
                        g,
                        w / 4 - s / 2,
                        y,
                        s,
                        (lx, ly),
                        &format!("x {lx} · y {ly}"),
                    );
                    views::stick(
                        g,
                        w * 3 / 4 - s / 2,
                        y,
                        s,
                        (rx, ry),
                        &format!("x {rx} · y {ry}"),
                    );
                }
                crate::ui::footer(g, hints, None);
            }
            Page::PadCalibrate => {
                use archr_ui::settings::joypad::Step;
                crate::ui::status(g, title, &self.status);
                let Some(cal) = state.joypad.calibration.as_ref() else {
                    return false;
                };
                let (head, body) = match cal.step {
                    Step::Center => ("pad.center_title", "pad.center_text"),
                    Step::Travel => ("pad.travel_title", "pad.travel_text"),
                    Step::Deadzone => ("pad.deadzone", "pad.deadzone_text"),
                    Step::Summary => ("pad.summary_title", "pad.summary_text"),
                };
                let w = g.w;
                let step = catalog.format("pad.step", &[("n", &cal.step.number().to_string())]);
                g.text(
                    6,
                    19,
                    &format!("{step}: {}", catalog.text(head)),
                    Text::default().title().max(w - 12),
                );
                let mut y = 36;
                for l in g.wrap(&catalog.text(body), w - 12, crate::font::Size::Text) {
                    g.text(6, y, &l, Text::tone(2));
                    y += 13;
                }
                y += 4;
                let [lx, ly, rx, ry] = state.joypad.sticks.map(i32::from);
                let facts = vec![
                    (catalog.text("pad.left"), format!("x {lx} · y {ly}")),
                    (catalog.text("pad.right"), format!("x {rx} · y {ry}")),
                    (
                        catalog.text("pad.deadzone"),
                        format!("{}% · {}%", cal.deadzone[0], cal.deadzone[1]),
                    ),
                ];
                crate::ui::facts(g, 6, y, w - 12, &facts);
                crate::ui::footer(g, hints, None);
            }
            _ => return false,
        }
        true
    }

    /// The open app (API 4) in text: its collection or detail, and what it
    /// shows over them.
    fn app(&self, g: &mut Grid, session: &archr_ui::apps::Session) -> Option<usize> {
        use archr_ui::apps::Layout;
        let catalog = self.catalog;
        let Some(screen) = session.top() else {
            let text = session
                .busy
                .clone()
                .unwrap_or_else(|| self.text("mini.loading"));
            views::pending(
                g,
                &session.name,
                &self.status,
                &text,
                ("B", &self.text("hint.back")),
            );
            return None;
        };
        let chosen = screen.chips.iter().position(|c| c.selected);
        let title = match (
            chosen.and_then(|i| screen.chips.get(i)),
            screen.title.is_empty(),
        ) {
            (Some(chip), _) => format!("{} / {}", session.name, chip.label),
            (None, false) => format!("{} / {}", session.name, screen.title),
            (None, true) => session.name.clone(),
        };
        let mut overflow = None;
        let (open, leave) = (self.text("hint.open"), self.text("mini.leave"));
        match screen.layout {
            Layout::Collection => {
                crate::ui::status(g, &title, &self.status);
                let names: Vec<String> = screen.chips.iter().map(|c| c.label.clone()).collect();
                if !names.is_empty() {
                    views::tabs(g, &names, chosen.unwrap_or(0));
                }
                let items = &screen.items;
                let row = |i: usize| {
                    items.get(i).map_or_else(Row::default, |it| {
                        Row::new(it.title.clone()).right(it.badge.clone())
                    })
                };
                let mut panel = Vec::new();
                if let Some(it) = items.get(screen.cursor) {
                    panel.push(it.title.to_uppercase());
                    if !it.subtitle.is_empty() {
                        panel.push(it.subtitle.clone());
                    }
                }
                let mut hints: Vec<(String, String)> =
                    vec![("A".into(), open), ("B".into(), leave)];
                if !names.is_empty() {
                    hints.push(("L/R".into(), self.text("mini.tabs")));
                }
                for (b, a) in [("X", &screen.x), ("Y", &screen.y)] {
                    if let Some(a) = a {
                        hints.push((b.into(), a.label.clone()));
                    }
                }
                let hints: Vec<(&str, &str)> = hints
                    .iter()
                    .map(|(a, b)| (a.as_str(), b.as_str()))
                    .collect();
                if names.is_empty() {
                    views::list_screen(
                        g,
                        &ListScreen {
                            title: &title,
                            status: &self.status,
                            rows: Rows::of(items.len(), &row),
                            selected: screen.cursor,
                            panel: &panel,
                            hints: &hints,
                            words: self.words(),
                            ratio: 0.6,
                        },
                    );
                } else {
                    views::tabbed(
                        g,
                        &Rows::of(items.len(), &row),
                        screen.cursor,
                        &panel,
                        &self.words(),
                    );
                    crate::ui::footer(g, &hints, None);
                }
            }
            Layout::Detail => {
                let facts: Vec<(String, String)> = screen
                    .facts
                    .iter()
                    .map(|f| (f.title.clone(), f.value.clone()))
                    .collect();
                let labels: Vec<String> = screen
                    .buttons
                    .iter()
                    .map(|b| match b.progress {
                        Some(p) => format!("{} {p}%", b.label),
                        None => b.label.clone(),
                    })
                    .collect();
                let buttons: Vec<(&str, &str)> = labels.iter().map(|l| ("", l.as_str())).collect();
                let (back, scroll) = (self.text("hint.back"), self.text("details.scroll"));
                let mut text = screen.text.clone();
                if let Some(t) = &screen.transfer {
                    let step = t.steps.get(t.step).cloned().unwrap_or_default();
                    let mb = |b: u64| {
                        format!("{:.1}", b as f64 / 1e6)
                            .replace('.', &catalog.text("details.decimal"))
                    };
                    let mut line = format!("{} de {} MB", mb(t.now.done), mb(t.now.total));
                    if t.now.per_second > 0 {
                        line = format!("{line} · {} MB/s", mb(t.now.per_second));
                    }
                    text = format!(
                        "{step} ({}%)\n{line}\n\n{text}",
                        t.now.percent().unwrap_or(0)
                    );
                }
                overflow = Some(views::details(
                    g,
                    &views::Details {
                        status_title: &title,
                        status: &self.status,
                        name: &screen.title,
                        line: &screen.subtitle,
                        facts: &facts,
                        description: &text,
                        scroll: screen.scroll,
                        progress: &[],
                        buttons: &buttons,
                        focus: Some(screen.focus),
                        hints: &[("B", &back), ("↑↓", &scroll)],
                    },
                ));
            }
        }
        if let Some(qr) = &session.qr {
            views::qr(g, &qr.title, &qr.value, &qr.text, &qr.code);
        } else if let Some(ask) = &session.ask {
            let focus = if ask.on_yes { 1 } else { 0 };
            crate::ui::dialog(
                g,
                None,
                Some(&ask.text),
                &[ask.no.clone(), ask.yes.clone()],
                Some(focus),
                None,
            );
        } else if let Some(text) = session.busy.as_ref().or(session.offline.as_ref()) {
            crate::ui::dialog(g, None, Some(text), &[], None, None);
        }
        overflow
    }
    /// The netplay lobby in text: the rooms, their host and latency, and
    /// the Join / Watch question.
    fn lobby(&self, g: &mut Grid, lobby: &archr_ui::netplay::Lobby) {
        let catalog = self.catalog;
        let rooms = &lobby.rooms;
        let row = |i: usize| {
            rooms.get(i).map_or_else(Row::default, |r| {
                let right = r
                    .latency_ms
                    .map(|ms| format!("{ms} ms"))
                    .unwrap_or_default();
                Row::new(r.game.clone()).right(right)
            })
        };
        let mut panel = Vec::new();
        if let Some(r) = rooms.get(lobby.cursor) {
            panel.push(r.game.to_uppercase());
            panel.push(format!("{} · {}", r.host, r.place));
            panel.push(r.core.clone());
            if !r.relay.is_empty() {
                panel.push(format!("{}: {}", catalog.text("netplay.relay"), r.relay));
            }
        } else {
            panel.push(self.text("netplay.title").to_uppercase());
            panel.push(self.text(if lobby.loading {
                "mini.loading"
            } else if lobby.failed {
                "netplay.failed"
            } else {
                "netplay.empty"
            }));
        }
        let (join, refresh, back) = (
            self.text("netplay.join"),
            self.text("netplay.refresh"),
            self.text("hint.back"),
        );
        let title = self.text("netplay.title");
        views::list_screen(
            g,
            &ListScreen {
                title: &title,
                status: &self.status,
                rows: Rows::of(rooms.len(), &row),
                selected: lobby.cursor,
                panel: &panel,
                hints: &[("A", &join), ("Y", &refresh), ("B", &back)],
                words: self.words(),
                ratio: 0.6,
            },
        );
        if let Some(focus) = lobby.menu {
            let buttons = [self.text("netplay.join"), self.text("netplay.watch")];
            let name = rooms.get(lobby.cursor).map(|r| r.game.clone());
            crate::ui::dialog(g, name.as_deref(), None, &buttons, Some(focus), None);
        }
    }

    /// Moonlight in text: the computers and their games, pairing with its
    /// PIN, the options.
    fn moonlight(&self, g: &mut Grid, state: &archr_ui::moonlight::State) {
        use archr_ui::moonlight::Row as M;
        let catalog = self.catalog;
        let rows = state.rows();
        let list: Vec<Row> = rows
            .iter()
            .map(|r| match r {
                M::App(i) => Row::new(state.apps.get(*i).cloned().unwrap_or_default()),
                M::Pair => Row::new(catalog.text("moonlight.pair")),
                M::Host(i) => Row::new(state.hosts.get(*i).cloned().unwrap_or_default()).right(
                    if *i == state.host {
                        catalog.text(state.status.key())
                    } else {
                        String::new()
                    },
                ),
                #[allow(unreachable_patterns)]
                _ => Row::default(),
            })
            .collect();
        let row = |i: usize| list[i].clone();
        let mut panel = vec!["MOONLIGHT".to_owned()];
        if let Some(host) = state.hosts.get(state.host) {
            panel.push(host.clone());
            panel.push(catalog.text(state.status.key()));
        }
        if let Some(error) = state.error {
            panel.push(catalog.text(error));
        }
        let (start, back) = (self.text("moonlight.start"), self.text("hint.back"));
        views::list_screen(
            g,
            &ListScreen {
                title: "Moonlight",
                status: &self.status,
                rows: Rows::of(list.len(), &row),
                selected: state.cursor,
                panel: &panel,
                hints: &[("A", &start), ("B", &back)],
                words: self.words(),
                ratio: 0.6,
            },
        );
        if let Some(pin) = &state.pin {
            let body = format!("{}\n{pin}", catalog.text("moonlight.pair_hint"));
            crate::ui::dialog(
                g,
                Some(&catalog.text("moonlight.pin")),
                Some(&body),
                &[],
                None,
                None,
            );
        } else if state.busy {
            crate::ui::dialog(
                g,
                None,
                Some(&catalog.text("moonlight.working")),
                &[],
                None,
                None,
            );
        }
    }
    fn search(&self, g: &mut Grid, system: &str) {
        let (app, data, catalog) = (self.app, self.data, self.catalog);
        let Some(search) = app.search.as_ref() else {
            return;
        };
        let keyboard = &search.keyboard;
        let results = app.search_results(data, system);
        let games = data.games(system);
        let title = format!(
            "{} / {}",
            system_title(system, data, catalog),
            self.text("mini.search")
        );
        let count = catalog.format(
            "mini.count",
            &[
                ("n", &results.len().to_string()),
                ("total", &games.len().to_string()),
            ],
        );
        let row = |i: usize| {
            results
                .get(i)
                .and_then(|n| games.get(*n))
                .map_or_else(Row::default, |g| Row {
                    star: g.favorite,
                    ..Row::new(g.name.clone())
                })
        };
        let rows = self.keycaps(keyboard, true);
        let (kind, erase, list) = (
            self.text("mini.type"),
            self.text("hint.delete"),
            self.text("mini.to_results"),
        );
        views::search(
            g,
            &title,
            &self.status,
            &keyboard.display(),
            &count,
            &Rows::of(results.len(), &row),
            search.results.then_some(app.cursor),
            &rows,
            (!search.results).then(|| keyboard.selected()),
            &[("A", &kind), ("B", &erase), ("START", &list)],
            &self.words(),
        );
    }
}

/// A footer button's name.
fn hint_text(button: HintButton) -> String {
    match button {
        HintButton::Key(c) => c.to_string(),
        HintButton::Pair(a, b) => format!("{a}/{b}"),
        HintButton::Start => "START".into(),
        HintButton::Select => "SELECT".into(),
        HintButton::StartSelect => "START+SELECT".into(),
    }
}

/// An information value: a catalog key, or a key with `|name=value`
/// arguments, or plain text.
fn info_text(catalog: &I18n, text: &str) -> String {
    archr_ui::settings::information_value(catalog, text)
}
