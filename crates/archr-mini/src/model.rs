//! What each screen shows, read from the loop's state (`archr_launcher::host`)
//! and the screen state (`Shell`): no state of its own.
use crate::{
    grid::{icon, Grid, Text},
    palette::Palette,
    ui::{Row, Rows, StatusLine, Words},
    views::{self, KeyCap, ListScreen},
};
use archr_launcher::state::{App, DataSource, HubLine, QuickItem, Screen};
use archr_ui::{
    i18n::I18n,
    keyboard::{Key, Keyboard},
    settings::{
        updates::{words, Progress, Run, LOG},
        Id, Kind, Page, Settings,
    },
    shell::Shell,
    status::Radio,
    HintButton,
};

/// Sistema › Clássico › Listas de jogos: `list` (default) or `shelf`.
pub const GAMES_VIEW: &str = "launcher.mini.games_view";
/// Sistema › Clássico › Tela de sistemas: `list` (default) or `carousel`.
pub const SYSTEMS_VIEW: &str = "launcher.mini.systems_view";
/// Columns of the shelf on a screen of 320 logical pixels or more, else.
pub const SHELF_COLUMNS: (usize, usize) = (3, 2);

/// The Clássico's own choices (Sistema › Clássico).
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub palette: Palette,
    /// The games lists as a shelf of text cards.
    pub shelf: bool,
    /// The games lists as a carousel, one game at a time (m23b).
    pub games_carousel: bool,
    /// The systems screen as a carousel, one system at a time (m23).
    pub systems_carousel: bool,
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
    /// Rows a page of the saves list shows (L1/R1 move by it).
    pub saves_page: Option<usize>,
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
        "@favorites" => info_text(catalog, "collections.favorites"),
        "@recent" => info_text(catalog, "collections.recent"),
        archr_ui::modules::SYSTEM => info_text(catalog, "settings.modules"),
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
            rows.push(Row::section(info_text(
                catalog,
                match g {
                    Group::Collections => "mini.collections",
                    Group::Systems => "mini.systems",
                    Group::Apps => "mini.apps",
                },
            )));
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
    // The idle screen covers everything (m13); any press closes it.
    if let Some(view) = &shell.idle {
        cx.idle(g, view);
        return back;
    }
    if let Some(text) = &shell.transition {
        views::pending(g, "ArcherOS", &cx.status, text, ("", ""));
    } else if let Some(state) = settings {
        cx.settings(g, state);
        let dialog = state.dialog(cx.catalog);
        // A run's end over the Updates page; its questions come first.
        if dialog.is_none() && state.page() == Page::Updates {
            cx.update_result(g, state);
        }
        if let Some((question, detail, hints)) = dialog {
            // A question with a focus of its own (m09b): its buttons; else
            // the answers by button.
            let (buttons, focus): (Vec<String>, Option<usize>) = match state.dialog_buttons() {
                Some((keys, focus)) => (
                    keys.iter().map(|k| info_text(cx.catalog, k)).collect(),
                    focus,
                ),
                None => (
                    hints
                        .unwrap_or_default()
                        .iter()
                        .map(|(b, k)| format!("{} {}", hint_text(*b), info_text(cx.catalog, k)))
                        .collect(),
                    None,
                ),
            };
            // The eject questions are a little wider (m24b, m24e).
            let width = state.eject_buttons().map(|_| 280);
            crate::ui::dialog(
                g,
                Some(&question),
                detail.as_deref(),
                &buttons,
                focus,
                width,
            );
        }
    } else if let Some(session) = &shell.app {
        back.app_overflow = cx.app(g, session);
    } else if let Some(lobby) = &shell.lobby {
        cx.lobby(g, lobby);
    } else if let Some(state) = &shell.moonlight {
        cx.moonlight(g, state);
    } else {
        back = cx.screen(g, &app.screen, app.cursor);
        cx.questions(g);
    }
    if app.choice_shown() {
        let c = cx.catalog;
        g.clear();
        let (full, classic) = (info_text(c, "mini.ui_full"), info_text(c, "mini.name"));
        let (dfull, dclassic) = (
            info_text(c, "mini.choice_full"),
            info_text(c, "mini.choice_classic"),
        );
        views::first_boot(
            g,
            &info_text(c, "mini.choice_title"),
            [(&full, &dfull), (&classic, &dclassic)],
            app.launcher_choice == Some(true),
            &info_text(c, "mini.choice_later"),
            &info_text(c, "mini.choice_keys"),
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
            Some(&info_text(c, title)),
            Some(&info_text(c, body)),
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
        let body = info_text(cx.catalog, "mini.battery_body");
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
    /// Every text this launcher draws from the catalog: a key, or a
    /// `key|name=value` reference with nested keys and `@` literals, as the
    /// full launcher formats it (`information::value`).
    fn text(&self, key: &str) -> String {
        info_text(self.catalog, key)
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
            // A theme's shelves: never the Clássico's (its view has none).
            Screen::Home { .. } => self.systems(g),
            Screen::StartHub { row, .. } => self.start_hub(g, *row),
            Screen::Saves { system, game } => {
                return Readback {
                    saves_page: Some(self.saves(g, system, *game, cursor)),
                    ..Readback::default()
                };
            }
            // A screenshot never opens full screen here (`App::classic`).
            Screen::Shots { system, game } | Screen::Shot { system, game } => {
                self.shots(g, system, *game, cursor)
            }
            Screen::Achievements { system, game } => self.achievements(g, system, *game, cursor),
            Screen::Switcher => self.switcher(g, cursor),
            Screen::Resume => self.resume(g),
        }
        Readback::default()
    }

    /// A date in the catalog's `key` pattern ({day} {d} {month}
    /// {month_name} {year} {time}), as the full launcher writes it.
    fn when(&self, unix: u64, key: &str) -> String {
        let Some(tm) = archr_ui::status::local_time(unix) else {
            return String::new();
        };
        let clock_12 = self
            .shell
            .status
            .as_ref()
            .is_some_and(archr_ui::status::Status::clock_12);
        let months = self.text("saves.months");
        let month = usize::try_from(tm.tm_mon).unwrap_or(0);
        self.catalog.format(
            key,
            &[
                ("day", &format!("{:02}", tm.tm_mday)),
                ("d", &tm.tm_mday.to_string()),
                ("month", &format!("{:02}", month + 1)),
                ("month_name", months.split(' ').nth(month).unwrap_or("")),
                ("year", &(tm.tm_year + 1900).to_string()),
                ("time", &archr_ui::status::local_clock(unix, clock_12)),
            ],
        )
    }
    fn game_name(&self, system: &str, game: usize) -> String {
        self.data
            .games(system)
            .get(game)
            .map(|g| g.name.clone())
            .unwrap_or_default()
    }

    /// The idle screen in text (m13): what Battery and power › Idle screen
    /// turns on: clock, date, the status, the weather, the music playing
    /// and the last game, each as a line.
    fn idle(&self, g: &mut Grid, view: &archr_ui::idle::View) {
        let (catalog, prefs) = (self.catalog, view.prefs);
        let status = self.shell.status.as_ref();
        let twelve = status.is_some_and(archr_ui::status::Status::clock_12);
        let clock = prefs.clock.then(|| match &view.fixed {
            Some((clock, _)) => clock.clone(),
            None => archr_ui::status::local_clock(self.unix, twelve),
        });
        let date = prefs.date.then(|| match &view.fixed {
            Some((_, date)) => date.clone(),
            None => archr_ui::idle::date_text(catalog, self.unix),
        });
        let mut lines = Vec::new();
        if prefs.status {
            let mut parts = Vec::new();
            if let Some((level, _)) = self.status.battery {
                parts.push(format!("{} {level}%", self.text("settings.battery")));
            }
            match status
                .and_then(|s| s.network.as_ref())
                .map(|(ssid, _)| ssid)
            {
                Some(ssid) if !ssid.is_empty() => parts.push(format!("Wi-Fi {ssid}")),
                _ => {}
            }
            if !parts.is_empty() {
                lines.push(parts.join(" · "));
            }
        }
        if let Some(weather) = view.now.weather.as_ref().filter(|_| prefs.weather) {
            let temp = weather.temp.to_string();
            let sky = self.text(&weather.sky);
            lines.push(if weather.city.is_empty() {
                catalog.format("idle.weather_short", &[("temp", &temp), ("sky", &sky)])
            } else {
                catalog.format(
                    "idle.weather_line",
                    &[("temp", &temp), ("sky", &sky), ("city", &weather.city)],
                )
            });
        }
        if let Some(playing) = view.now.playing.as_ref().filter(|_| prefs.music) {
            lines.push(if playing.artist.is_empty() {
                format!("♪ {}", playing.title)
            } else {
                format!("♪ {} · {}", playing.title, playing.artist)
            });
        }
        if let Some(last) = view.last.as_ref().filter(|_| prefs.last_game) {
            lines.push(format!("{}: {}", self.text("idle.last_game"), last.name));
        }
        views::idle(g, clock.as_deref(), date.as_deref(), &lines);
    }

    /// The START menu in text (m11): "Go to", the shortcuts in a fixed
    /// order with their live values, the console's.
    fn start_hub(&self, g: &mut Grid, row: usize) {
        use archr_ui::shortcuts::{Builtin, Shortcut};
        let (app, data) = (self.app, self.data);
        let lines = app.hub_lines(data);
        let at = row.min(lines.len().saturating_sub(1));
        let status = self.shell.status.as_ref();
        let (wifi, bluetooth) = status.map_or((Radio::Off, Radio::Off), |s| (s.wifi, s.bluetooth));
        let module_value = |n: usize, place: String| {
            app.modules
                .modules
                .get(n)
                .and_then(|m| app.modules.value(&m.id, &place))
                .map(str::to_owned)
        };
        let mut rows = Vec::with_capacity(lines.len() + 3);
        let mut selected = 0;
        let mut last = "";
        for (i, line) in lines.iter().enumerate() {
            let section = match line {
                HubLine::Tile(_) => "mini.start_go",
                HubLine::Shortcut(Shortcut::Builtin(
                    Builtin::Suspend | Builtin::Reboot | Builtin::Shutdown,
                ))
                | HubLine::Eject(_) => "menu.section_console",
                _ => "mini.start_shortcuts",
            };
            if section != last {
                rows.push(Row::section(self.text(section)));
                last = section;
            }
            if i == at {
                selected = rows.len();
            }
            let count = |name: &str| data.collection_len(name).to_string();
            rows.push(match line {
                HubLine::Tile(0) => {
                    Row::new(self.text("collections.recent")).right(count("@recent"))
                }
                HubLine::Tile(1) => Row::new(self.text("start.games")),
                HubLine::Tile(2) => {
                    let tools = data
                        .systems()
                        .iter()
                        .find(|s| s.name == "tools")
                        .map_or(0, |s| s.game_count);
                    Row::new(self.text("start.tools")).right(tools.to_string())
                }
                HubLine::Tile(t) => match app.modules.tiles().get(t - 3) {
                    Some((n, e)) => Row::new(e.label.clone()).right(
                        module_value(*n, format!("tile:{}", e.id))
                            .unwrap_or_else(|| self.text("mini.module")),
                    ),
                    None => Row::new(String::new()),
                },
                HubLine::Shortcut(Shortcut::Builtin(b)) => {
                    let row = Row::new(self.text(b.label()));
                    let packages = |n: usize| {
                        self.catalog
                            .plural("mini.packages", n as f64, &[("count", &n.to_string())])
                    };
                    match b {
                        Builtin::Update if app.updates > 0 => row.right(packages(app.updates)),
                        Builtin::Modules if app.module_updates > 0 => {
                            row.right(packages(app.module_updates))
                        }
                        Builtin::Wifi => row.right(match wifi {
                            Radio::Connected => status
                                .and_then(|s| s.network.as_ref())
                                .map(|(ssid, _)| ssid.clone())
                                .filter(|ssid| !ssid.is_empty())
                                .unwrap_or_else(|| self.on.clone()),
                            Radio::On => self.on.clone(),
                            Radio::Off => self.off.clone(),
                        }),
                        Builtin::Bluetooth => row.right(match bluetooth {
                            Radio::Connected => self.text("mini.bt_connected"),
                            Radio::On => self.on.clone(),
                            Radio::Off => self.off.clone(),
                        }),
                        _ => row,
                    }
                }
                HubLine::Shortcut(Shortcut::Module(n, e)) => Row::new(e.label.clone()).right(
                    module_value(*n, format!("shortcut:{}", e.id))
                        .unwrap_or_else(|| self.text("mini.module")),
                ),
                HubLine::Widget(w) => match app.modules.widgets().get(*w) {
                    Some((n, e)) => {
                        let row = Row::new(e.label.clone());
                        match module_value(*n, format!("widget:{}", e.id)) {
                            Some(value) => row.right(value),
                            None => row,
                        }
                    }
                    None => Row::new(String::new()),
                },
                // "Ejetar pendrive  KINGSTON" (m24f); while it ejects, says so.
                HubLine::Eject(n) => match app.removables.get(*n) {
                    Some(drive) if app.ejecting.as_deref() == Some(drive.mount.as_str()) => {
                        Row::new(self.text(if drive.usb {
                            "settings.ejecting_usb"
                        } else {
                            "settings.ejecting"
                        }))
                    }
                    Some(drive) => {
                        Row::new(self.text(drive.eject_name())).right(drive.label.clone())
                    }
                    None => Row::new(String::new()),
                },
            });
        }
        let (open, close) = (self.text("hint.open"), self.text("hint.close"));
        let row = |i: usize| rows[i].clone();
        views::full_list(
            g,
            &self.text("start.title"),
            &self.status,
            &Rows::of(rows.len(), &row),
            selected,
            &[("A", &open), ("B", &close)],
            &self.words(),
        );
    }

    /// The questions over the main screens, in the full launcher's order:
    /// a save or a screenshot's, converting saves, deleting a game,
    /// restoring its settings, a port's GPU driver or compatibility, the
    /// error reports notice.
    fn questions(&self, g: &mut Grid) {
        use archr_ui::saves::{Action, Kind};
        let (app, catalog) = (self.app, self.catalog);
        let ask = |g: &mut Grid, title: &str, body: &str, buttons: [&str; 2], on_second: bool| {
            let buttons = buttons.map(|k| self.text(k)).to_vec();
            crate::ui::dialog(
                g,
                Some(title),
                Some(body).filter(|b| !b.is_empty()),
                &buttons,
                Some(usize::from(on_second)),
                Some(300),
            );
        };
        let more = |shown: &[String], listed: usize, lines: &mut Vec<String>| {
            lines.extend(shown.iter().take(listed).cloned());
            let more = shown.len().saturating_sub(listed);
            if more > 0 {
                let count = more.to_string();
                lines.push(catalog.plural("remove.more", more as f64, &[("count", &count)]));
            }
        };
        if let (Some(confirm), true) = (
            &app.confirm,
            matches!(
                app.screen,
                Screen::Saves { .. } | Screen::Shots { .. } | Screen::Shot { .. }
            ),
        ) {
            let progress = &app.progress;
            let save = progress.saves.iter().find(|s| s.path == confirm.path);
            let shot = progress.shots.iter().find(|s| s.path == confirm.path);
            let slot = |key_n: &str, key_auto: &str, n: Option<u16>| match n {
                Some(n) => catalog.format(key_n, &[("n", &n.to_string())]),
                None => self.text(key_auto),
            };
            let (question, detail, action) = match (confirm.action, save, shot) {
                (Action::Play, Some(s), _) => (
                    slot("saves.play_question", "saves.play_auto_question", s.slot),
                    self.text(match (!s.backup.is_empty(), s.kind) {
                        (false, _) => "saves.play_detail",
                        (true, Kind::RetroArch) => "saves.play_detail_srm",
                        (true, Kind::Standalone) => "saves.play_detail_backup",
                    }),
                    "hint.play",
                ),
                (Action::DeleteSave, Some(s), _) => (
                    slot(
                        "saves.delete_question",
                        "saves.delete_auto_question",
                        s.slot,
                    ),
                    self.text("saves.delete_detail"),
                    "hint.delete",
                ),
                (Action::DeleteShot, _, Some(_)) => (
                    self.text("shots.delete_question"),
                    self.text("shots.delete_detail"),
                    "hint.delete",
                ),
                _ => return,
            };
            ask(
                g,
                &question,
                &detail,
                ["hint.cancel", action],
                confirm.on_action,
            );
        } else if let Some(offer) = &app.convert {
            let names = [
                ("from", offer.from_name.as_str()),
                ("to", offer.to_name.as_str()),
            ];
            let key = if offer.rom.is_some() {
                "convert.title_game"
            } else {
                "convert.title"
            };
            let mut body = catalog.format("convert.detail", &[("keep", &offer.keep)]);
            if offer.replace > 0 {
                body.push(' ');
                body.push_str(&catalog.plural(
                    "convert.replace",
                    offer.replace as f64,
                    &[("count", &offer.replace.to_string())],
                ));
            }
            body.push('\n');
            body.push_str(&self.text("convert.states"));
            ask(
                g,
                &catalog.format(key, &names),
                &body,
                ["convert.later", "convert.go"],
                offer.on_convert,
            );
        } else if let Some(removal) = &app.removal {
            let mut lines = Vec::new();
            more(&removal.shown, 4, &mut lines);
            if removal.media > 0 {
                let count = removal.media.to_string();
                lines.push(catalog.plural(
                    "remove.media",
                    removal.media as f64,
                    &[("count", &count)],
                ));
            }
            let folder = removal.shown.iter().any(|s| s.ends_with('/'));
            if removal.port && !folder {
                lines.push(self.text("remove.script_only"));
            }
            lines.push(self.text(if removal.port && folder {
                "remove.port_detail"
            } else {
                "remove.game_detail"
            }));
            let question = catalog.format("remove.question", &[("name", &removal.name)]);
            ask(
                g,
                &question,
                &lines.join("\n"),
                ["hint.cancel", "hint.delete"],
                removal.on_action,
            );
        } else if let Some(restore) = &app.restore {
            let mut lines = Vec::new();
            more(&restore.shown, 3, &mut lines);
            if restore.keys > 0 {
                let count = restore.keys.to_string();
                lines.push(catalog.plural(
                    "restore.keys",
                    restore.keys as f64,
                    &[("count", &count)],
                ));
            }
            if !restore.folder.is_empty() {
                let folder = restore
                    .rom
                    .parent()
                    .and_then(std::path::Path::file_name)
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                lines.push(catalog.format(
                    "restore.folder",
                    &[("files", &restore.folder.join(", ")), ("folder", folder)],
                ));
            }
            lines.push(self.text("restore.detail"));
            let question = catalog.format("restore.question", &[("name", &restore.name)]);
            ask(
                g,
                &question,
                &lines.join("\n"),
                ["hint.cancel", "hint.restore"],
                restore.on_action,
            );
        } else if let Some((name, driver)) = &app.gpu_offer {
            use archr_launcher::state::GpuDriver;
            let (heading, body) = match driver {
                GpuDriver::Panfrost => ("ports.panfrost_title", "ports.panfrost_body"),
                GpuDriver::Libmali => ("ports.libmali_title", "ports.libmali_body"),
            };
            let body = format!("{}\n{}", self.text(body), self.text("ports.panfrost_note"));
            ask(
                g,
                &catalog.format(heading, &[("name", name)]),
                &body,
                ["hint.cancel", "ports.panfrost_switch"],
                true,
            );
        } else if app.compat_offer.is_some() {
            let body = format!(
                "{}\n{}",
                self.text("ports.compat_body"),
                self.text("ports.compat_ask")
            );
            ask(
                g,
                &self.text("ports.compat_title"),
                &body,
                ["hint.cancel", "ports.compat_continue"],
                true,
            );
        } else if let Some(notice) = app.reports_notice.as_ref().filter(|_| app.notice_shown()) {
            let body = [
                "reports.notice_body",
                "reports.notice_detail",
                "reports.notice_where",
            ]
            .map(|k| self.text(k))
            .join("\n");
            ask(
                g,
                &self.text("reports.notice_title"),
                &body,
                ["reports.notice_off", "reports.notice_ok"],
                notice.on_ok,
            );
        }
    }

    /// The game's saves without pictures (m12): slot and date, the
    /// selected one's facts on the right. Returns the rows a page shows.
    fn saves(&self, g: &mut Grid, system: &str, game: usize, cursor: usize) -> usize {
        use archr_ui::saves::{Blocked, Kind};
        let (app, catalog) = (self.app, self.catalog);
        let saves = &app.progress.saves;
        let slot = |s: &archr_ui::saves::Save| match s.slot {
            Some(n) => catalog.format("saves.slot", &[("n", &n.to_string())]),
            None => self.text("saves.auto"),
        };
        let rows: Vec<Row> = saves
            .iter()
            .map(|s| {
                let mut row = Row::new(slot(s)).right(self.when(s.saved, "saves.date_short"));
                row.dim = !app.can_play(s);
                row
            })
            .collect();
        let at = cursor.min(rows.len().saturating_sub(1));
        let mut panel = Vec::new();
        if let Some(s) = saves.get(at) {
            panel.push(slot(s).to_uppercase());
            let ago = catalog.relative_time(s.saved, self.unix);
            panel.push(catalog.format(
                "saves.saved_line",
                &[
                    ("date", &self.when(s.saved, "saves.date_long")),
                    ("ago", &ago),
                ],
            ));
            panel.push(format!("{}: {}", self.text("saves.emulator"), s.emulator));
            panel.push(format!(
                "{}: {}",
                self.text("saves.size"),
                catalog.size(s.bytes)
            ));
            panel.push(match (s.kind, s.slot) {
                _ if !s.playable => self.text("saves.note_other"),
                (Kind::RetroArch, _) if app.progress.blocked == Some(Blocked::Hardcore) => {
                    self.text("saves.note_hardcore")
                }
                (Kind::RetroArch, _) if app.progress.blocked == Some(Blocked::Netplay) => {
                    self.text("saves.note_netplay")
                }
                (Kind::RetroArch, Some(n)) => {
                    catalog.format("saves.note_slot", &[("n", &n.to_string())])
                }
                (Kind::RetroArch, None) => self.text("saves.note_auto"),
                (Kind::Standalone, _) => self.text("saves.note_state"),
            });
        }
        let (play, back, delete) = (
            self.text("hint.play_here"),
            self.text("hint.back"),
            self.text("hint.delete"),
        );
        let mut hints: Vec<(&str, &str)> = Vec::new();
        if saves.get(at).is_some_and(|s| app.can_play(s)) {
            hints.push(("A", &play));
        }
        hints.push(("B", &back));
        if !saves.is_empty() {
            hints.push(("X", &delete));
        }
        let title = format!(
            "{} / {}",
            self.game_name(system, game),
            self.text("menu.saves")
        );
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
        views::rows_shown(g)
    }

    /// The game's screenshots as a list by date and size (spec §10.1: no
    /// pictures, X deletes).
    fn shots(&self, g: &mut Grid, system: &str, game: usize, cursor: usize) {
        let (app, catalog) = (self.app, self.catalog);
        let shots = &app.progress.shots;
        let rows: Vec<Row> = shots
            .iter()
            .map(|s| Row::new(self.when(s.taken, "saves.date_short")).right(catalog.size(s.bytes)))
            .collect();
        let at = cursor.min(rows.len().saturating_sub(1));
        let mut panel = Vec::new();
        if let Some(s) = shots.get(at) {
            panel.push(self.when(s.taken, "saves.date_long").to_uppercase());
            panel.push(catalog.relative_time(s.taken, self.unix));
            if let Some((w, h)) = s.size {
                panel.push(format!("{w} × {h}"));
            }
            panel.push(format!(
                "{}: {}",
                self.text("saves.size"),
                catalog.size(s.bytes)
            ));
            if s.details {
                panel.push(self.text("shots.in_details"));
            }
        }
        let (back, delete) = (self.text("hint.back"), self.text("hint.delete"));
        let mut hints: Vec<(&str, &str)> = vec![("B", &back)];
        if !shots.is_empty() {
            hints.push(("X", &delete));
        }
        let title = format!(
            "{} / {}",
            self.game_name(system, game),
            self.text("menu.shots")
        );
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

    /// The game's RetroAchievements without badges: a check per unlocked
    /// one, its points, the selected one's description.
    fn achievements(&self, g: &mut Grid, system: &str, game: usize, cursor: usize) {
        use archr_ui::cheevos::Fetch;
        let (app, catalog) = (self.app, self.catalog);
        let sheet = &app.sheet;
        let title = format!(
            "{} / {}",
            self.game_name(system, game),
            self.text("menu.achievements")
        );
        let back = self.text("hint.back");
        let empty = match sheet.fetch {
            Fetch::Loading if sheet.items.is_empty() => Some(self.text("mini.loading")),
            Fetch::Failed(key) => Some(self.text(key)),
            _ if sheet.items.is_empty() => Some(self.text("cheevos.empty")),
            _ => None,
        };
        if let Some(text) = empty {
            views::pending(g, &title, &self.status, &text, ("B", &back));
            return;
        }
        let points = |n: u64| catalog.format("cheevos.points", &[("count", &n.to_string())]);
        let rows: Vec<Row> = sheet
            .items
            .iter()
            .map(|item| {
                let mut row = Row::new(item.title.clone()).right(points(item.points));
                row.check = Some(item.unlocked);
                row
            })
            .collect();
        let at = cursor.min(rows.len().saturating_sub(1));
        let (done, got, all) = sheet.progress();
        // The selected one first, then the game's count (cheevos.count).
        let mut panel = Vec::new();
        if let Some(item) = sheet.items.get(at) {
            panel.push(item.title.to_uppercase());
            panel.push(points(item.points));
            panel.push(item.description.clone());
        }
        panel.push(catalog.format(
            "cheevos.count",
            &[
                ("done", &done.to_string()),
                ("total", &sheet.items.len().to_string()),
                ("points", &got.to_string()),
                ("max", &all.to_string()),
            ],
        ));
        if sheet.hardcore {
            panel.push(self.text("cheevos.hardcore"));
        }
        if sheet.fetch == Fetch::Saved {
            panel.push(self.text("cheevos.saved"));
        }
        let row = |i: usize| rows[i].clone();
        views::list_screen(
            g,
            &ListScreen {
                title: &title,
                status: &self.status,
                rows: Rows::of(rows.len(), &row),
                selected: at,
                panel: &panel,
                hints: &[("B", &back)],
                words: self.words(),
                ratio: 0.5,
            },
        );
    }

    /// The recent games after HOME in a game: where each was left, A goes
    /// back to it, B to the game just left.
    fn switcher(&self, g: &mut Grid, cursor: usize) {
        let (app, data, catalog) = (self.app, self.data, self.catalog);
        let title = self.text("switcher.title");
        let back = self.text("switcher.back");
        if app.switcher.is_empty() {
            let text = self.text(if self.shell.loading {
                "mini.loading"
            } else {
                "switcher.empty"
            });
            views::pending(g, &title, &self.status, &text, ("B", &back));
            return;
        }
        let rows: Vec<Row> = app
            .switcher
            .iter()
            .map(|r| {
                let right = match (&r.entry, r.left) {
                    (Some(_), Some(at)) => catalog.format(
                        "switcher.saved",
                        &[("ago", &catalog.relative_time(at, self.unix))],
                    ),
                    _ => self.text("switcher.no_state"),
                };
                Row::new(r.name.clone()).right(right)
            })
            .collect();
        let at = cursor.min(rows.len() - 1);
        let mut panel = Vec::new();
        if let Some(r) = app.switcher.get(at) {
            panel.push(r.name.to_uppercase());
            let system = system_title(&r.system, data, catalog);
            panel.push(match r.left {
                Some(left) => catalog.format(
                    "switcher.played",
                    &[
                        ("system", &system),
                        ("ago", &catalog.relative_time(left, self.unix)),
                    ],
                ),
                None => system,
            });
            if app.switcher_left.as_ref() == Some(r) {
                panel.push(self.text("switcher.now"));
            }
        }
        let (go, remove) = (self.text("switcher.continue"), self.text("switcher.remove"));
        let row = |i: usize| rows[i].clone();
        views::list_screen(
            g,
            &ListScreen {
                title: &title,
                status: &self.status,
                rows: Rows::of(rows.len(), &row),
                selected: at,
                panel: &panel,
                hints: &[("A", &go), ("B", &back), ("X", &remove)],
                words: self.words(),
                ratio: 0.5,
            },
        );
    }

    /// Back to the last game at power on: its name, where it was left and
    /// the countdown as a line bar.
    fn resume(&self, g: &mut Grid) {
        let (app, catalog) = (self.app, self.catalog);
        let title = self.text("resume.returning");
        let Some(boot) = app.boot.as_ref() else {
            views::pending(
                g,
                &title,
                &self.status,
                &self.text("mini.loading"),
                ("", ""),
            );
            return;
        };
        let system = system_title(&boot.game.system, self.data, catalog);
        let when = boot
            .game
            .left
            .map(|at| catalog.relative_time(at, self.unix))
            .unwrap_or_default();
        let key = match (&boot.game.entry, boot.power_off) {
            (None, _) => "resume.no_state",
            (Some(_), true) => "resume.saved_off",
            (Some(_), false) => "resume.saved_switch",
        };
        let line = catalog.format(key, &[("system", &system), ("when", &when)]);
        let y = views::headed(g, &title, &self.status, &boot.game.name, &line);
        if boot.ready {
            let w = g.w - 12;
            icon::bar(
                g,
                6,
                y + 6,
                w,
                (boot.progress.clamp(0., 1.) * 100.).round() as i32,
            );
        }
        let (play, menu) = (self.text("resume.play_now"), self.text("resume.to_menu"));
        let hints: Vec<(&str, &str)> = if boot.ready {
            vec![("A", &play), ("B", &menu)]
        } else {
            vec![("B", &menu)]
        };
        crate::ui::footer(g, &hints, None);
    }

    fn systems(&self, g: &mut Grid) {
        if self.look.systems_carousel {
            return self.systems_carousel(g);
        }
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

    /// The systems one at a time (m23): ◀ ▶ (and ↑ ↓) move, it stops at
    /// either end; Continuar, when there is a game to go back to, is the
    /// one before the first.
    fn systems_carousel(&self, g: &mut Grid) {
        let (app, data, catalog) = (self.app, self.data, self.catalog);
        let names = app.rows(data);
        let at = app.cursor.min(names.len().saturating_sub(1));
        let title = |name: &str| system_title(name, data, catalog);
        let continuar = app
            .recent
            .first()
            .map(|r| catalog.format("mini.continue", &[("name", &r.name)]));
        let (section, name, lines, prev, next, position) = match app
            .recent
            .first()
            .filter(|_| self.focus.on_continue)
        {
            Some(recent) => {
                let mut line = system_title(&recent.system, data, catalog);
                if let Some(at) = recent.left {
                    let ago = catalog.relative_time(at, self.unix);
                    line = format!(
                        "{line} · {}",
                        catalog.format("mini.saved", &[("ago", &ago)])
                    );
                }
                (
                    self.text("mini.continue_from"),
                    recent.name.clone(),
                    vec![line],
                    None,
                    names.first().map(|n| title(n)),
                    String::new(),
                )
            }
            None => {
                let name = names.get(at).cloned().unwrap_or_default();
                let mut lines = Vec::new();
                let n = system_count(&name, data);
                let mut first =
                    catalog.plural("games.count", n as f64, &[("count", &n.to_string())]);
                let games = data.games(&name);
                let favorites = games.iter().filter(|g| g.favorite).count();
                if favorites > 0 {
                    let count = favorites.to_string();
                    first = format!(
                        "{first} · {}",
                        catalog.plural("mini.favorites", favorites as f64, &[("count", &count)])
                    );
                }
                lines.push(first);
                let last = games
                    .iter()
                    .filter_map(|g| g.last_played.map(|at| (at, g)))
                    .max_by_key(|(at, _)| *at);
                if let Some((maker, year)) = data.manufacturer(&name) {
                    let line: Vec<&str> = [maker, year]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !line.is_empty() {
                        lines.push(line.join(" · "));
                    }
                }
                if let Some((at, game)) = last {
                    let ago = catalog.relative_time(at, self.unix);
                    lines.push(
                        catalog.format("mini.last_played", &[("name", &game.name), ("ago", &ago)]),
                    );
                }
                let section = self.text(match group(&name, data) {
                    Group::Collections => "mini.collections",
                    Group::Systems => "mini.systems",
                    Group::Apps => "mini.apps",
                });
                let prev = match at.checked_sub(1) {
                    Some(p) => names.get(p).map(|n| title(n)),
                    None => continuar.clone(),
                };
                let position = catalog.format(
                    "mini.count",
                    &[
                        ("n", &(at + 1).to_string()),
                        ("total", &names.len().to_string()),
                    ],
                );
                (
                    section,
                    title(&name),
                    lines,
                    prev,
                    names.get(at + 1).map(|n| title(n)),
                    position,
                )
            }
        };
        let (change, open, menu, options) = (
            self.text("savesync.change"),
            self.text("hint.open"),
            self.text("hint.menu"),
            self.text("mini.options"),
        );
        views::carousel(
            g,
            &views::Carousel {
                title: "ArcherOS",
                status: &self.status,
                section: Some(&section),
                name: &name,
                lines: &lines,
                prev: prev.as_deref(),
                next: next.as_deref(),
                position: &position,
                hints: &[
                    ("◀▶", &change),
                    ("A", &open),
                    ("Y", &menu),
                    ("START", &options),
                ],
            },
        );
    }

    /// A game's lines in the carousel (m23b), each left out when unknown:
    /// what it is (genre · year · players), when it was played and for how
    /// long (as Details says it), where it was saved (the recent games'
    /// records: the automatic slot, or the emulator's own state).
    fn carousel_lines(&self, game: &archr_index::Game, at: Option<(&str, usize)>) -> Vec<String> {
        let catalog = self.catalog;
        let mut lines = Vec::new();
        let year = game.year.map(|y| y.to_string()).unwrap_or_default();
        let players = game
            .players
            .as_ref()
            .map(|p| catalog.plural("mini.players", players_count(p), &[("count", p)]));
        let what: Vec<String> = [Some(game.details.genre.clone()), Some(year), players]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
        if !what.is_empty() {
            lines.push(what.join(" · "));
        }
        let mut played = Vec::new();
        if let Some(at) = game.last_played {
            let ago = catalog.relative_time(at, self.unix);
            played.push(catalog.format("details.played", &[("ago", &ago)]));
        }
        let time = game.details.playtime;
        if time > 0 {
            let (h, m) = (time / 3600, time % 3600 / 60);
            played.push(if h > 0 {
                format!("{h} h {m} min")
            } else {
                format!("{m} min")
            });
        }
        if !played.is_empty() {
            lines.push(played.join(" · "));
        }
        // A collection's game by its real system and index.
        let real = at.and_then(|(system, n)| self.data.origin(system, n));
        let record = real.and_then(|(system, n)| {
            self.app
                .recent
                .iter()
                .find(|r| r.game == n && r.system == system)
        });
        if let Some((record, left)) = record.and_then(|r| r.left.map(|left| (r, left))) {
            let ago = catalog.relative_time(left, self.unix);
            let key = match record.entry.as_deref() {
                Some("--entryslot=auto") => "mini.saved_auto",
                _ => "switcher.saved",
            };
            lines.push(catalog.format(key, &[("ago", &ago)]));
        }
        lines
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
                    players_count(players),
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
        if self.look.games_carousel {
            let name = |i: usize| {
                let r = row(i);
                if r.star {
                    format!("{} ★", r.text)
                } else {
                    r.text
                }
            };
            let lines = game.map_or_else(Vec::new, |game| {
                let n = App::list_game(data, system, folder, cursor);
                self.carousel_lines(game, n.map(|n| (system, n)))
            });
            let change = self.text("savesync.change");
            let hints = [
                ("◀▶", change.as_str()),
                ("A", &play),
                ("X", &fav),
                ("Y", &menu),
            ];
            views::carousel(
                g,
                &views::Carousel {
                    title: &title,
                    status: &self.status,
                    section: None,
                    name: &if len > 0 { name(cursor) } else { String::new() },
                    lines: &lines,
                    prev: cursor.checked_sub(1).map(name).as_deref(),
                    next: (cursor + 1 < len).then(|| name(cursor + 1)).as_deref(),
                    position: &position,
                    hints: &hints,
                },
            );
        } else if self.look.shelf {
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
                rows.push(Row::section(info_text(
                    catalog,
                    section.unwrap_or_default(),
                )));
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
                _ => info_text(catalog, item.key()),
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
                QuickItem::CoreOption => {
                    row.value = Some(
                        match app
                            .core_option()
                            .and_then(|(_, v)| archr_ui::core_options::short(v))
                        {
                            Some(short) => short.to_owned(),
                            None => info_text(catalog, "menu.as_core"),
                        },
                    )
                }
                QuickItem::Mangohud => {
                    row.value = Some(info_text(
                        catalog,
                        match app.selected_mangohud().0 {
                            "" => "menu.as_system",
                            "1" => "settings.on",
                            _ => "settings.off",
                        },
                    ))
                }
                QuickItem::Npu => {
                    row.value = Some(info_text(
                        catalog,
                        match app.selected_npu().0 {
                            "" => "menu.as_system",
                            value => archr_ui::settings::npu_label(value),
                        },
                    ))
                }
                QuickItem::OutputScale => {
                    row.value = Some(info_text(
                        catalog,
                        match app.selected_output().0 {
                            "" => "menu.as_system",
                            value => archr_ui::settings::output_scale_label(value),
                        },
                    ))
                }
                QuickItem::RefreshRate => {
                    row.value = Some(match app.selected_refresh().0 {
                        "" => info_text(catalog, "menu.as_system"),
                        value => archr_ui::settings::refresh::rate_text(catalog, value),
                    })
                }
                QuickItem::Compat => {
                    row.value = Some(info_text(
                        catalog,
                        match app.selected_compat() {
                            ("debian", _) => "menu.compat_debian",
                            ("native", _) => "menu.compat_native",
                            _ => "menu.compat_auto",
                        },
                    ))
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
                facts.push((info_text(catalog, key), value));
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
                .map(|r| {
                    format!(
                        "{}{}{}",
                        r / 10,
                        info_text(catalog, "details.decimal"),
                        r % 10
                    )
                })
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
            .map(|(button, key)| (hint_text(*button), info_text(catalog, key)))
            .collect();
        let hints: Vec<(&str, &str)> = hints
            .iter()
            .map(|(b, l)| (b.as_str(), l.as_str()))
            .collect();
        let here = info_text(catalog, page.title());
        let title = match (page, state.parent_page()) {
            (Page::Root, _) => info_text(catalog, "settings.title"),
            (_, Page::Root) => here,
            (_, parent) => format!("{} / {here}", info_text(catalog, parent.title())),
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
                &info_text(catalog, &label),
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
                    rows.push(Row::section(info_text(catalog, heading)));
                }
                if i == picker.cursor {
                    selected = rows.len();
                }
                rows.push(Row::new(state.choice_text(picker.row.id, choice, catalog)));
            }
            let row = |i: usize| rows[i].clone();
            let title = format!(
                "{title} / {}",
                info_text(catalog, &state.label(&picker.row))
            );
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
                    .map(|(p, ..)| Row::new(info_text(catalog, p.title())))
                    .collect();
                let at = state.cursor.min(categories.len().saturating_sub(1));
                let panel = categories.get(at).map_or_else(Vec::new, |(p, detail, _)| {
                    vec![
                        info_text(catalog, p.title()).to_uppercase(),
                        info_text(catalog, detail),
                    ]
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
                    let text = self.text("mini.page_empty");
                    let back = self.text("hint.back");
                    views::pending(g, &title, &self.status, &text, ("B", &back));
                    return;
                }
                let mut rows = Vec::with_capacity(visible.len() + 4);
                let mut selected = 0;
                for (i, r) in visible.iter().enumerate() {
                    if let Some(section) = r.section {
                        let heading = state.section_heading(section, r.id);
                        rows.push(Row::section(info_text(catalog, &heading)));
                    }
                    if i == state.cursor {
                        selected = rows.len();
                    }
                    let mut row = Row::new(info_text(catalog, &state.label(r)));
                    row.dim = state.disabled(r.id);
                    let value = state.value(r.id);
                    match r.kind {
                        Kind::Toggle => row.toggle = Some(value == "1"),
                        Kind::Check => row.check = Some(value == "1"),
                        // Chosen from a list: no ◀ ▶, they would not step it.
                        Kind::Value
                            if Settings::list_only(r.id) && state.listable(r.id, r.kind) =>
                        {
                            row.right = Some(state.display_value(r.id, catalog))
                        }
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
                    // Verificar agora says it is checking from the press on.
                    if r.id == Id::UpdateCheck && state.updates.checking {
                        row.right = Some(self.text("mini.update_checking"));
                    }
                    rows.push(row);
                }
                let mut panel = Vec::new();
                if let Some(r) = visible.get(state.cursor) {
                    panel.push(info_text(catalog, &state.label(r)).to_uppercase());
                    // Updates: the check's state first, on every row (the
                    // full launcher's card); a narrow screen's line shows it.
                    if page == Page::Updates {
                        let (headline, detail) =
                            words::state(&state.updates, catalog, std::time::Instant::now());
                        panel.push(headline);
                        panel.push(detail);
                    }
                    if let Some(subtitle) = state.subtitle(r) {
                        panel.push(info_text(catalog, &subtitle));
                    }
                    // A card or pendrive: what A does with it (m24).
                    if let Some(help) = state.eject_help(r.id) {
                        panel.push(info_text(catalog, help));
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
            ..Row::new(info_text(catalog, "settings.wifi"))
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
                rows.push(Row::section(info_text(catalog, key)));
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
        rows.push(Row::new(info_text(catalog, "settings.hidden")));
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
                    .enumerate()
                    .map(|(i, c)| views::Card {
                        title: info_text(catalog, archr_ui::settings::information_item(i)),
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
                // As the full launcher: the item's name when the reading
                // has no heading, "unavailable" for a value not read.
                let item = archr_ui::settings::information_item(n);
                let heading = info_text(
                    catalog,
                    if d.heading.is_empty() {
                        item
                    } else {
                        &d.heading
                    },
                );
                let sub = info_text(catalog, &d.subtitle);
                let title = format!(
                    "{} / {}",
                    info_text(catalog, Page::Info.title()),
                    info_text(catalog, item)
                );
                let mut y = views::headed(g, &title, &self.status, &heading, &sub);
                let facts: Vec<(String, String)> = d
                    .rows
                    .iter()
                    .map(|(k, v)| {
                        let v = if v.is_empty() {
                            "settings.unavailable"
                        } else {
                            v
                        };
                        (info_text(catalog, k), info_text(catalog, v))
                    })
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
                    .map(|(id, key)| (info_text(catalog, key), on.contains(id)))
                    .collect();
                views::checks(g, &items, state.cursor);
                crate::ui::footer(g, hints, None);
            }
            Page::ModuleStore => {
                crate::ui::status(g, title, &self.status);
                let tabs: Vec<String> = archr_ui::modules::Tab::ALL
                    .iter()
                    .map(|t| info_text(catalog, t.key()))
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
                                info_text(catalog, "modules.installed").to_lowercase()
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
                        panel.push(info_text(catalog, "mini.reviewed"));
                    }
                }
                if state.modules.loading {
                    panel.push(info_text(catalog, "mini.loading"));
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
                    let text = self.text(match state.modules.problem {
                        Some(problem) => problem,
                        None if state.modules.loading => "mini.loading",
                        None => "mini.page_empty",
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
                    let mut text = info_text(catalog, p.key);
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
                        &info_text(catalog, blocked),
                        Text::default().max(w - 12),
                    );
                }
                crate::ui::footer(g, hints, None);
            }
            Page::Updates => match &state.updates.run {
                Some(Run::Working(progress)) => self.update_run(g, state, progress, hints),
                // Done and failed: the page, and the result over it.
                _ => return false,
            },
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
                    ..Row::new(info_text(catalog, "settings.bluetooth"))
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
                    &format!("{step}: {}", info_text(catalog, head)),
                    Text::default().title().max(w - 12),
                );
                let mut y = 36;
                for l in g.wrap(&info_text(catalog, body), w - 12, crate::font::Size::Text) {
                    g.text(6, y, &l, Text::tone(2));
                    y += 13;
                }
                y += 4;
                let [lx, ly, rx, ry] = state.joypad.sticks.map(i32::from);
                let facts = vec![
                    (info_text(catalog, "pad.left"), format!("x {lx} · y {ly}")),
                    (info_text(catalog, "pad.right"), format!("x {rx} · y {ry}")),
                    (
                        info_text(catalog, "pad.deadzone"),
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

    /// Updates while archr-update runs (m17b's pattern: a step line, the
    /// bar, the facts): what it does now and its percent, then the steps
    /// with a box ticked when done and the cursor on the running one.
    fn update_run(
        &self,
        g: &mut Grid,
        state: &Settings,
        progress: &Progress,
        hints: &[(&str, &str)],
    ) {
        let catalog = self.catalog;
        let updates = &state.updates;
        let title = format!(
            "{} / {}",
            info_text(catalog, Page::Updates.title()),
            info_text(catalog, "updates.installing")
        );
        crate::ui::status(g, &title, &self.status);
        let w = g.w;
        g.text(
            6,
            19,
            &info_text(catalog, "updates.updating"),
            Text::default().title().max(w - 12),
        );
        let (now, percent, install) = words::progress(updates, progress, catalog);
        let shown = format!("{percent}%");
        let room = g.measure(&shown, crate::font::Size::Text) + 6;
        g.text(6, 36, &now, Text::tone(2).max(w - 12 - room));
        g.text(w - 6, 36, &shown, Text::default().right());
        crate::grid::icon::bar(g, 6, 52, w - 12, i32::from(percent.min(100)));
        let steps = words::steps(updates, progress, install, catalog);
        let labels: Vec<String> = steps
            .iter()
            .map(|(_, key, _)| info_text(catalog, key))
            .collect();
        let lw = labels
            .iter()
            .map(|l| g.measure(l, crate::font::Size::Text))
            .max()
            .unwrap_or(0)
            + 8;
        let mut y = 64;
        for ((stage, _, detail), label) in steps.iter().zip(&labels) {
            use std::cmp::Ordering::{Equal, Greater};
            let order = progress.stage.cmp(stage);
            match order {
                Greater => crate::grid::icon::check(g, 6, y + 3, true, 3),
                Equal => crate::grid::icon::cursor(g, 7, y + 3, 3),
                _ => crate::grid::icon::check(g, 6, y + 3, false, 2),
            }
            let tone = if order == std::cmp::Ordering::Less {
                2
            } else {
                3
            };
            g.text(18, y, label, Text::tone(tone).max(w - 24));
            if !detail.is_empty() && 18 + lw < w - 12 {
                g.text(18 + lw, y, detail, Text::tone(2).max(w - 24 - lw));
            }
            y += crate::grid::ROW;
        }
        // What may stop and what may not, over the footer (m18's line).
        let rule = if updates.from_card.is_some() {
            "updates.card_rule"
        } else {
            "updates.cancel_rule"
        };
        let (gw, gh) = (g.w, g.h);
        if y <= gh - 17 - 15 {
            g.dots(0, gh - 17 - 15, gw, 2);
            g.text(
                4,
                gh - 17 - 14,
                &info_text(catalog, rule),
                Text::tone(2).max(gw - 8),
            );
        }
        crate::ui::footer(g, hints, None);
    }

    /// A finished or failed run over the Updates page (m22b's question):
    /// what happened and the answers by button, the full launcher's words.
    fn update_result(&self, g: &mut Grid, state: &Settings) {
        let catalog = self.catalog;
        let ((title, body, keys), width) = match &state.updates.run {
            Some(Run::Done {
                reboot,
                from,
                to,
                count,
            }) => (words::done(*reboot, (from, to, *count), catalog), 260),
            Some(Run::Failed {
                reason,
                line,
                changed,
            }) => {
                let mut said = words::failed(
                    &state.updates,
                    (reason, *changed),
                    state.update_version(),
                    catalog,
                );
                // pacman's own line, then where the whole log is.
                if !line.is_empty() {
                    said.1 = format!("{}\n{line}", said.1);
                }
                if g.h >= 200 {
                    said.1 = format!(
                        "{}\n{}",
                        said.1,
                        catalog.format("updates.log", &[("path", LOG)])
                    );
                }
                (said, 280)
            }
            _ => return,
        };
        // A answers the first, B the second (the page's hints).
        let buttons: Vec<String> = keys
            .iter()
            .zip(["A", "B"])
            .filter(|(key, _)| !key.is_empty())
            .map(|(key, button)| format!("{button} {}", info_text(catalog, key)))
            .collect();
        // B alone answers a refused card's file.
        let buttons = if keys == ["hint.back", ""] {
            vec![format!("B {}", info_text(catalog, "hint.back"))]
        } else {
            buttons
        };
        crate::ui::dialog(g, Some(&title), Some(&body), &buttons, None, Some(width));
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
                            .replace('.', &info_text(catalog, "details.decimal"))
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
                panel.push(format!(
                    "{}: {}",
                    info_text(catalog, "netplay.relay"),
                    r.relay
                ));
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
                M::Pair => Row::new(info_text(catalog, "moonlight.pair")),
                M::Host(i) => Row::new(state.hosts.get(*i).cloned().unwrap_or_default()).right(
                    if *i == state.host {
                        info_text(catalog, state.status.key())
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
            panel.push(info_text(catalog, state.status.key()));
        }
        if let Some(error) = state.error {
            panel.push(info_text(catalog, error));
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
            let body = format!("{}\n{pin}", info_text(catalog, "moonlight.pair_hint"));
            crate::ui::dialog(
                g,
                Some(&info_text(catalog, "moonlight.pin")),
                Some(&body),
                &[],
                None,
                None,
            );
        } else if state.busy {
            crate::ui::dialog(
                g,
                None,
                Some(&info_text(catalog, "moonlight.working")),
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

/// The count a "players" value is plural by: its last number, so "1-2"
/// reads as 2 players, as the full launcher's `I18n::players` does.
fn players_count(players: &str) -> f64 {
    players
        .rsplit(['-', '\u{2013}'])
        .next()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .unwrap_or(2.)
}

#[cfg(test)]
mod players_count_tests {
    use super::players_count;

    #[test]
    fn a_range_is_plural_by_its_upper_end() {
        assert_eq!(players_count("1"), 1.);
        assert_eq!(players_count("1-2"), 2.);
        assert_eq!(players_count("1\u{2013}4"), 4.);
        assert_eq!(players_count("?"), 2.);
    }
}
