use archr_index::{cache::SystemEntry, Game};
use archr_ui::state::{App, Button, DataSource, Outcome, Screen, SessionAction};
use archr_ui::status::Radios;

/// A console with both radios, built in or plugged in.
const BOTH: Radios = Radios {
    wifi: true,
    bluetooth: true,
};

struct Data {
    systems: Vec<SystemEntry>,
    recent: usize,
}
impl DataSource for Data {
    fn systems(&self) -> &[SystemEntry] {
        &self.systems
    }
    fn games(&self, _: &str) -> &[Game] {
        &[]
    }
    fn collection_len(&self, name: &str) -> usize {
        if name == "@recent" {
            self.recent
        } else {
            0
        }
    }
    fn origin(&self, _: &str, _: usize) -> Option<(String, usize)> {
        None
    }
    fn cores(&self, _: &str) -> Vec<(String, String)> {
        vec![]
    }
    fn current_core(&self, _: &str, _: usize) -> Option<(String, String)> {
        None
    }
}
fn data(tools: bool) -> Data {
    Data {
        recent: 1,
        systems: if tools {
            vec![SystemEntry {
                name: "tools".into(),
                fullname: "Tools".into(),
                game_count: 3,
                dir_mtime: 0,
                source_fingerprint: 0,
            }]
        } else {
            vec![]
        },
    }
}
#[test]
fn start_and_b_close_hub_without_losing_system_cursor() {
    let mut app = App::new(8);
    app.cursor = 3;
    app.handle(Button::Start, &data(false));
    assert!(matches!(app.screen, Screen::StartHub { .. }));
    app.handle(Button::Start, &data(false));
    assert_eq!(app.screen, Screen::Systems);
    assert_eq!(app.cursor, 3);
    app.handle(Button::Start, &data(false));
    app.handle(Button::B, &data(false));
    assert_eq!(app.screen, Screen::Systems);
}
#[test]
fn tiles_open_recent_games_and_tools() {
    let mut app = App::new(8);
    app.handle(Button::Start, &data(false));
    app.handle(Button::A, &data(false));
    assert_eq!(app.screen, Screen::games("@recent"));
    app.handle(Button::B, &data(false));
    assert_eq!(app.screen, Screen::Systems);
    app.handle(Button::Start, &data(false));
    app.handle(Button::R, &data(false));
    app.handle(Button::A, &data(false));
    assert_eq!(app.screen, Screen::Systems);
    app.handle(Button::Start, &data(true));
    app.handle(Button::R, &data(true));
    app.handle(Button::R, &data(true));
    app.handle(Button::A, &data(true));
    assert_eq!(app.screen, Screen::games("tools"));
}
#[test]
fn shortcuts_remember_columns_and_toggle_from_snapshot() {
    let mut app = App::new(8);
    app.radios = BOTH;
    let data = data(false);
    app.handle(Button::Start, &data);
    app.handle(Button::Down, &data);
    // Settings, Update, the two stores, Wi-Fi.
    for _ in 0..4 {
        app.handle(Button::R, &data);
    }
    assert_eq!(app.handle(Button::A, &data), Outcome::ToggleWifi);
    app.handle(Button::Up, &data);
    assert!(matches!(
        app.screen,
        Screen::StartHub {
            row: 0,
            tile: 0,
            shortcut: 4
        }
    ));
    app.handle(Button::Down, &data);
    // Bluetooth follows Wi-Fi and switches like it.
    app.handle(Button::R, &data);
    assert_eq!(app.handle(Button::A, &data), Outcome::ToggleBluetooth);
    app.handle(Button::R, &data);
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Action(SessionAction::Suspend)
    );
    for _ in 0..3 {
        app.handle(Button::L, &data);
    }
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Open(archr_ui::settings::Page::ModuleStore)
    );
    app.handle(Button::L, &data);
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Open(archr_ui::settings::Page::Store)
    );
    for _ in 0..9 {
        app.handle(Button::L, &data);
    }
    assert_eq!(app.handle(Button::A, &data), Outcome::Settings);
    // The row ends at Power off.
    for _ in 0..20 {
        app.handle(Button::R, &data);
    }
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Action(SessionAction::Shutdown)
    );
}
#[test]
fn the_row_follows_the_user_and_an_empty_one_keeps_the_focus_up() {
    use archr_ui::shortcuts::Saved;
    let mut app = App::new(8);
    app.radios = BOTH;
    let data = data(false);
    app.shortcuts = Saved {
        order: vec!["bluetooth".into(), "settings".into()],
        hidden: vec!["settings".into()],
    };
    app.handle(Button::Start, &data);
    app.handle(Button::Down, &data);
    assert_eq!(app.handle(Button::A, &data), Outcome::ToggleBluetooth);
    // Everything hidden: Down has nowhere to go.
    let ids = [
        "settings",
        "update",
        "themes",
        "modules",
        "wifi",
        "bluetooth",
        "suspend",
        "reboot",
        "shutdown",
    ];
    app.shortcuts = Saved {
        order: ids.iter().map(|s| (*s).into()).collect(),
        hidden: ids.iter().map(|s| (*s).into()).collect(),
    };
    app.handle(Button::B, &data);
    app.handle(Button::Start, &data);
    app.handle(Button::Down, &data);
    assert!(matches!(app.screen, Screen::StartHub { row: 0, .. }));
    assert_eq!(app.handle(Button::A, &data), Outcome::None);
}
#[test]
fn focus_never_lands_on_a_disabled_tile() {
    let none = Data {
        recent: 0,
        ..data(false)
    };
    let mut app = App::new(8);
    app.handle(Button::Start, &none);
    let tile = |app: &App| match app.screen {
        Screen::StartHub { tile, .. } => tile,
        _ => unreachable!(),
    };
    assert_eq!(tile(&app), 1, "opens on the first offered tile");
    for button in [Button::R, Button::R, Button::L, Button::L] {
        app.handle(button, &none);
        assert_eq!(tile(&app), 1);
    }
    let all = data(true);
    app.handle(Button::R, &all);
    assert_eq!(tile(&app), 2);
    app.handle(Button::L, &all);
    app.handle(Button::L, &all);
    assert_eq!(tile(&app), 0);
}

#[test]
fn module_tiles_and_shortcuts_join_the_start_menu() {
    use archr_ui::modules::{Entry, Module, Request, Target, View};
    let entry = |id: &str, target| Entry {
        id: id.into(),
        label: id.into(),
        icon: None,
        target,
    };
    let mut app = App::new(8);
    app.modules = std::sync::Arc::new(View {
        modules: vec![Module {
            id: "bateria".into(),
            enabled: true,
            granted: true,
            tiles: vec![entry("t", Target::Page(0))],
            shortcuts: vec![entry("s", Target::Action("refresh".into()))],
            ..Module::default()
        }],
        ..View::default()
    });
    let data = data(true);
    app.handle(Button::Start, &data);
    for _ in 0..5 {
        app.handle(Button::R, &data);
    }
    assert!(
        matches!(app.screen, Screen::StartHub { tile: 3, .. }),
        "{:?}",
        app.screen
    );
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Module(Request::Open {
            module: "bateria".into(),
            page: 0
        })
    );
    // The default row is full: the module's shortcut waits, hidden, until
    // the user makes room (here by hiding Restart).
    app.radios = BOTH;
    assert_eq!(app.hub_shortcuts().len(), 9);
    let mut items = archr_ui::shortcuts::list(&Default::default(), &app.modules);
    items[6].shown = true;
    items[8].shown = false;
    app.shortcuts = archr_ui::shortcuts::save(&items, &app.modules);
    app.handle(Button::Down, &data);
    for _ in 0..6 {
        app.handle(Button::R, &data);
    }
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Module(Request::Invoke {
            module: "bateria".into(),
            action: "refresh".into(),
            call: None
        })
    );
    // Suspend follows it and still suspends.
    app.handle(Button::R, &data);
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Action(SessionAction::Suspend)
    );
}

#[test]
fn module_widgets_sit_between_the_tiles_and_the_shortcuts() {
    use archr_ui::modules::{Entry, Module, Request, Target, View};
    let entry = |id: &str, target| Entry {
        id: id.into(),
        label: id.into(),
        icon: None,
        target,
    };
    let module = |id: &str, widget| Module {
        id: id.into(),
        enabled: true,
        granted: true,
        widgets: vec![widget],
        ..Module::default()
    };
    let mut app = App::new(8);
    app.modules = std::sync::Arc::new(View {
        modules: vec![
            module("bateria", entry("carga", Target::Page(0))),
            module("tempo", entry("hoje", Target::Action("agora".into()))),
            module("terceiro", entry("x", Target::Page(0))),
        ],
        ..View::default()
    });
    assert_eq!(app.modules.widgets().len(), 2, "two in all");
    let data = data(true);
    app.handle(Button::Start, &data);
    app.handle(Button::Down, &data);
    assert!(
        matches!(app.screen, Screen::StartHub { row: 2, .. }),
        "{:?}",
        app.screen
    );
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Module(Request::Open {
            module: "bateria".into(),
            page: 0
        })
    );
    app.handle(Button::R, &data);
    app.handle(Button::R, &data);
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Module(Request::Invoke {
            module: "tempo".into(),
            action: "agora".into(),
            call: None
        })
    );
    app.handle(Button::Down, &data);
    assert!(matches!(app.screen, Screen::StartHub { row: 1, .. }));
    app.handle(Button::Up, &data);
    assert!(matches!(app.screen, Screen::StartHub { row: 2, .. }));
    app.handle(Button::Up, &data);
    assert!(matches!(app.screen, Screen::StartHub { row: 0, .. }));
    // The widgets go away under the focus: the next press starts from the
    // tiles, never from a row that is no longer there.
    app.handle(Button::Down, &data);
    assert!(matches!(app.screen, Screen::StartHub { row: 2, .. }));
    app.hub_widget = 7;
    app.modules = std::sync::Arc::new(View::default());
    app.handle(Button::R, &data);
    assert!(
        matches!(app.screen, Screen::StartHub { row: 0, .. }),
        "{:?}",
        app.screen
    );
    assert_eq!(app.hub_widget, 0);
    // Without widgets Down goes straight to the shortcuts.
    let mut plain = App::new(8);
    plain.handle(Button::Start, &data);
    plain.handle(Button::Down, &data);
    assert!(matches!(plain.screen, Screen::StartHub { row: 1, .. }));
}

#[test]
fn a_module_item_joins_the_quick_menu_before_suspend() {
    use archr_ui::modules::{Context, Module, Quick, Request, View};
    use archr_ui::state::QuickItem;
    let mut app = App::new(8);
    app.modules = std::sync::Arc::new(View {
        modules: vec![Module {
            id: "perfil-cpu".into(),
            enabled: true,
            granted: true,
            quick: vec![Quick {
                id: "q".into(),
                label: "Perfil".into(),
                context: Context::System,
                systems: Vec::new(),
                action: "sugerir".into(),
            }],
            ..Module::default()
        }],
        ..View::default()
    });
    let data = data(true);
    app.handle(Button::Y, &data);
    let items = app.quick_menu_items(&data);
    let at = items
        .iter()
        .position(|i| *i == QuickItem::Module(0))
        .unwrap();
    assert_eq!(items[at + 1], QuickItem::Suspend);
    app.cursor = at;
    let Outcome::Module(Request::Invoke {
        module,
        action,
        call,
    }) = app.handle(Button::A, &data)
    else {
        panic!("no module call");
    };
    assert_eq!(
        (module.as_str(), action.as_str()),
        ("perfil-cpu", "sugerir")
    );
    assert!(call.is_some());
    assert_eq!(app.screen, Screen::Systems);
}

#[test]
fn a_radio_the_console_lacks_has_no_switch_and_the_row_closes_up() {
    let data = data(false);
    let row = |radios| {
        let mut app = App::new(8);
        app.radios = radios;
        let outcomes: Vec<Outcome> = app
            .hub_shortcuts()
            .iter()
            .map(|s| match s {
                archr_ui::shortcuts::Shortcut::Builtin(b) => b.outcome(),
                _ => Outcome::None,
            })
            .collect();
        outcomes
    };
    let radio = |o: &Outcome| matches!(o, Outcome::ToggleWifi | Outcome::ToggleBluetooth);
    let radios = |wifi, bluetooth| Radios { wifi, bluetooth };
    for (have, wifi, bluetooth) in [
        (radios(false, false), false, false),
        (radios(true, false), true, false),
        (radios(false, true), false, true),
        (BOTH, true, true),
    ] {
        let shown = row(have);
        assert_eq!(shown.contains(&Outcome::ToggleWifi), wifi, "{have:?}");
        assert_eq!(
            shown.contains(&Outcome::ToggleBluetooth),
            bluetooth,
            "{have:?}"
        );
        assert_eq!(shown.iter().filter(|o| !radio(o)).count(), 7, "{have:?}");
    }
    // No Wi-Fi: the fourth press right of Settings lands on Bluetooth, and
    // the next on Sleep.
    let mut app = App::new(8);
    app.radios = radios(false, true);
    app.handle(Button::Start, &data);
    app.handle(Button::Down, &data);
    for _ in 0..4 {
        app.handle(Button::R, &data);
    }
    assert_eq!(app.handle(Button::A, &data), Outcome::ToggleBluetooth);
    app.handle(Button::R, &data);
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Action(SessionAction::Suspend)
    );
    // The dongle unplugged with the focus at the row's end: it stays on the
    // last button, now Power off.
    for _ in 0..5 {
        app.handle(Button::R, &data);
    }
    app.radios = radios(false, false);
    app.handle(Button::R, &data);
    assert_eq!(
        app.handle(Button::A, &data),
        Outcome::Action(SessionAction::Shutdown)
    );
}

fn pendrive() -> archr_ui::settings::storage::Removable {
    archr_ui::settings::storage::Removable {
        usb: true,
        mount: "/var/media/KINGSTON".into(),
        label: "KINGSTON".into(),
        fs: "vfat".into(),
        gb: 16,
    }
}
fn second_card() -> archr_ui::settings::storage::Removable {
    archr_ui::settings::storage::Removable {
        usb: false,
        mount: "/storage/games-external".into(),
        label: "ROMS".into(),
        fs: "exfat".into(),
        gb: 128,
    }
}
#[test]
fn eject_shows_before_suspend_only_with_something_removable() {
    use archr_ui::shortcuts::{Builtin, Shortcut};
    let data = data(false);
    let mut app = App::new(8);
    let eject = Shortcut::Builtin(Builtin::Eject);
    assert!(!app.hub_shortcuts().contains(&eject));
    app.removables = vec![pendrive()];
    let row = app.hub_shortcuts();
    let at = row.iter().position(|s| *s == eject).unwrap();
    assert_eq!(row[at + 1], Shortcut::Builtin(Builtin::Suspend));
    assert_eq!(
        app.eject_caption(),
        ("start.eject_usb".into(), "KINGSTON · @16 GB".into())
    );
    // One removable: A ejects it at once, no question.
    app.handle(Button::Start, &data);
    app.handle(Button::Down, &data);
    for _ in 0..at {
        app.handle(Button::R, &data);
    }
    assert_eq!(app.handle(Button::A, &data), Outcome::Eject(pendrive()));
    assert!(app.eject_pick.is_none());
    // While it ejects, another press does nothing.
    app.ejecting = Some(pendrive().mount);
    assert_eq!(app.handle(Button::A, &data), Outcome::None);
    assert_eq!(app.eject_caption().0, "settings.ejecting_usb");
    // Done: the icon leaves with it, the focus goes back to Games (m24h).
    app.hub_ejected();
    assert!(matches!(
        app.screen,
        Screen::StartHub {
            row: 0,
            tile: 1,
            ..
        }
    ));
    app.removables.clear();
    assert!(!app.hub_shortcuts().contains(&eject));
    // Never in the user's list of shortcuts, nor among those to add.
    let items = archr_ui::shortcuts::list(&Default::default(), &app.modules);
    assert!(!items.iter().any(|i| i.id == "eject"));
    assert!(!archr_ui::shortcuts::addable(&items).contains(&Builtin::Eject));
}
#[test]
fn with_two_removables_eject_asks_which() {
    use archr_ui::shortcuts::{Builtin, Shortcut};
    let data = data(false);
    let mut app = App::new(8);
    app.removables = vec![pendrive(), second_card()];
    let at = app
        .hub_shortcuts()
        .iter()
        .position(|s| *s == Shortcut::Builtin(Builtin::Eject))
        .unwrap();
    app.handle(Button::Start, &data);
    app.handle(Button::Down, &data);
    for _ in 0..at {
        app.handle(Button::R, &data);
    }
    assert_eq!(app.handle(Button::A, &data), Outcome::None);
    assert_eq!(app.eject_pick, Some(0));
    // B closes the question, the menu stays.
    app.handle(Button::B, &data);
    assert!(app.eject_pick.is_none() && matches!(app.screen, Screen::StartHub { .. }));
    app.handle(Button::A, &data);
    app.handle(Button::Down, &data);
    app.handle(Button::Down, &data);
    assert_eq!(app.eject_pick, Some(1), "stops at the last line");
    assert_eq!(app.handle(Button::A, &data), Outcome::Eject(second_card()));
    assert!(app.eject_pick.is_none());
}
#[test]
fn the_classic_lists_one_eject_line_each_before_suspend() {
    use archr_ui::shortcuts::{Builtin, Shortcut};
    use archr_ui::state::HubLine;
    let data = data(false);
    let mut app = App::new(8);
    app.classic = true;
    app.removables = vec![pendrive(), second_card()];
    let lines = app.hub_lines(&data);
    let at = lines.iter().position(|l| *l == HubLine::Eject(0)).unwrap();
    assert_eq!(lines[at + 1], HubLine::Eject(1));
    assert_eq!(
        lines[at + 2],
        HubLine::Shortcut(Shortcut::Builtin(Builtin::Suspend))
    );
    app.handle(Button::Start, &data);
    for _ in 0..at + 1 {
        app.handle(Button::Down, &data);
    }
    assert_eq!(app.handle(Button::A, &data), Outcome::Eject(second_card()));
}
