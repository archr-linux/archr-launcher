//! What each screen shows, read from the loop's state (`archr_launcher::host`)
//! and the screen state (`Shell`): no state of its own.
use crate::{
    grid::Grid,
    ui::{Row, Rows, StatusLine, Words},
    views::{self, ListScreen},
};
use archr_launcher::state::{App, DataSource, Screen};
use archr_ui::{i18n::I18n, shell::Shell, status::Radio};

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

/// The systems screen's rows with their section headings, and where the
/// cursor's row lands among them.
pub fn systems_rows(app: &App, data: &dyn DataSource, catalog: &I18n) -> (Vec<Row>, usize) {
    let names = app.rows(data);
    let mut rows = Vec::with_capacity(names.len() + 3);
    let mut last = None;
    let mut selected = 0;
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
    (rows, selected)
}

/// Draws what the loop's state shows now, with the notice over it.
pub fn draw(g: &mut Grid, app: &App, data: &dyn DataSource, shell: &Shell, settings_open: bool) {
    draw_screen(g, app, data, shell, settings_open);
    if let Some(banner) = shell
        .banner
        .as_deref()
        .filter(|_| shell.transition.is_none())
    {
        let mut lines = banner.lines();
        let title = lines.next().unwrap_or_default();
        crate::ui::toast(g, title, lines.next());
    }
}

fn draw_screen(g: &mut Grid, app: &App, data: &dyn DataSource, shell: &Shell, settings_open: bool) {
    g.clear();
    let catalog = &shell.catalog;
    let status = status_line(shell);
    let (on, off) = (catalog.text("settings.on"), catalog.text("settings.off"));
    let words = Words { on: &on, off: &off };
    if let Some(text) = &shell.transition {
        views::pending(g, "ArcherOS", &status, text, ("", ""));
        return;
    }
    let back = catalog.text("hint.back");
    if settings_open {
        let title = catalog.text("settings.title");
        views::pending(
            g,
            &title,
            &status,
            &catalog.text("mini.pending"),
            ("B", &back),
        );
        return;
    }
    match &app.screen {
        Screen::Systems => {
            let (rows, selected) = systems_rows(app, data, catalog);
            let name = app.rows(data).get(app.cursor).cloned().unwrap_or_default();
            let mut panel = vec![system_title(&name, data, catalog).to_uppercase()];
            if let Some((maker, year)) = data.manufacturer(&name) {
                let line = [maker, year]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>();
                if !line.is_empty() {
                    panel.push(line.join(" · "));
                }
            }
            let n = system_count(&name, data);
            panel.push(catalog.plural("games.count", n as f64, &[("count", &n.to_string())]));
            let row = |i: usize| rows[i].clone();
            let (open, menu, options) = (
                catalog.text("hint.open"),
                catalog.text("hint.menu"),
                catalog.text("mini.options"),
            );
            views::list_screen(
                g,
                &ListScreen {
                    title: "ArcherOS",
                    status: &status,
                    rows: Rows::of(rows.len(), &row),
                    selected,
                    panel: &panel,
                    hints: &[("A", &open), ("Y", &menu), ("START", &options)],
                    words,
                },
            );
        }
        Screen::Games { system, folder } => {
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
            let mut panel = Vec::new();
            if let Some(game) =
                App::list_game(data, system, folder, app.cursor).and_then(|n| games.get(n))
            {
                panel.push(game.name.clone());
                let facts: Vec<String> = game
                    .year
                    .map(|y| y.to_string())
                    .into_iter()
                    .chain(game.players.clone())
                    .collect();
                if !facts.is_empty() {
                    panel.push(facts.join(" · "));
                }
            }
            if len > 0 {
                panel.push(format!("{} / {len}", app.cursor + 1));
            }
            if shell.loading && len == 0 {
                panel.push(catalog.text("mini.loading"));
            }
            let (play, fav, menu) = (
                catalog.text("hint.play"),
                catalog.text("hint.favorite"),
                catalog.text("hint.menu"),
            );
            views::list_screen(
                g,
                &ListScreen {
                    title: &title,
                    status: &status,
                    rows: Rows::of(len, &row),
                    selected: app.cursor,
                    panel: &panel,
                    hints: &[("A", &play), ("B", &back), ("X", &fav), ("Y", &menu)],
                    words,
                },
            );
        }
        _ => {
            views::pending(
                g,
                "ArcherOS",
                &status,
                &catalog.text("mini.pending"),
                ("B", &back),
            );
        }
    }
}
