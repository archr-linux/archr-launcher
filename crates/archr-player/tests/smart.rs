//! Casa Smart's screens (plan 5, Task 16; F025, F118, F119, F122): the
//! devices (S18a), one device's settings (S18b), the user code (S18c)
//! and the QR (S18d), driven with buttons over a recording daemon link;
//! what the daemon says is what the test puts in `cx.now_playing`
//! (`Snapshot.tuya`), as the app does with its events. No network.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Nav, Screen, ScreenId, Trigger};
use archr_player::screens::home::{card_target, Card, Home};
use archr_player::screens::smart::{SmartLink, SmartScreen};
use archr_player::screens::{self, Open, REGISTERED};
use archr_player_proto::{
    Command, Snapshot, TuyaCategory, TuyaFail, TuyaInfo, TuyaRow, TuyaSet, TuyaState,
};
use archr_ui::keyboard::Key;
use std::path::PathBuf;

fn row(id: &str, name: &str, category: TuyaCategory) -> TuyaRow {
    TuyaRow {
        id: id.into(),
        name: name.into(),
        room: "Sala".into(),
        category,
        online: true,
        ..TuyaRow::default()
    }
}

/// The mock-up's devices, with the capabilities each kind has.
fn rows() -> Vec<TuyaRow> {
    vec![
        TuyaRow {
            on: Some(true),
            bright: Some(800),
            color_temp: Some(380),
            countdown: Some(1800),
            state: "80%".into(),
            ..row("luz-sala", "Luz da sala", TuyaCategory::Light)
        },
        TuyaRow {
            on: Some(false),
            bright: Some(500),
            room: "Quarto".into(),
            ..row("abajur", "Abajur", TuyaCategory::Light)
        },
        TuyaRow {
            on: Some(true),
            countdown: Some(0),
            ..row("tomada-tv", "Tomada da TV", TuyaCategory::Plug)
        },
        TuyaRow {
            on: Some(true),
            ac_set: Some(23),
            room: "Quarto".into(),
            state: "23 °C".into(),
            ..row("ar", "Ar-condicionado", TuyaCategory::Climate)
        },
        TuyaRow {
            room: "Sala".into(),
            state: "23,5 °C · 61%".into(),
            ..row("sensor", "Termômetro", TuyaCategory::Sensor)
        },
    ]
}

fn tuya(state: TuyaState, rows: Vec<TuyaRow>) -> TuyaInfo {
    TuyaInfo {
        state,
        user_code: "SL7Q2".into(),
        rows,
    }
}

/// What the daemon last said.
fn say(cx: &mut Cx, info: TuyaInfo) {
    cx.now_playing = Some(Snapshot {
        tuya: Some(info),
        ..Snapshot::default()
    });
}

fn world(state: TuyaState) -> (Cx, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    cx.daemon = DaemonLink::recording();
    let list = if matches!(state, TuyaState::NotLinked) {
        Vec::new()
    } else {
        rows()
    };
    say(&mut cx, tuya(state, list));
    (cx, dir)
}

fn sent(cx: &Cx) -> Vec<Command> {
    cx.daemon.sent().to_vec()
}

fn toast(cx: &Cx) -> String {
    cx.toast
        .as_ref()
        .map(|t| t.text.clone())
        .unwrap_or_default()
}

fn grid(cx: &mut Cx) -> SmartScreen {
    let mut s = SmartScreen::open(cx, ScreenId::S18a);
    s.poll(cx);
    s
}

fn device(cx: &mut Cx, id: &str) -> SmartScreen {
    cx.pending = Some(Open::SmartDevice(id.into()));
    let mut s = SmartScreen::open(cx, ScreenId::S18b);
    s.poll(cx);
    s
}

/// Moves the focus of the device page to the row called `title`.
fn focus_row(s: &mut SmartScreen, cx: &mut Cx, title: &str) {
    for _ in 0..8 {
        if s.device_rows(cx)[s.device_focus()] == title {
            return;
        }
        s.input(Button::Down, cx);
    }
    panic!("no row {title}: {:?}", s.device_rows(cx));
}

fn is_push(nav: &Nav, id: ScreenId) -> bool {
    matches!(nav, Nav::Push(x) if *x == id)
}

fn is_replace(nav: &Nav, id: ScreenId) -> bool {
    matches!(nav, Nav::Replace(x) if *x == id)
}

#[test]
fn registered_with_the_mockups_slugs() {
    for (id, slug) in [
        (ScreenId::S18a, "s18a-casa"),
        (ScreenId::S18b, "s18b-dispositivo"),
        (ScreenId::S18c, "s18c-codigo"),
        (ScreenId::S18d, "s18d-qr"),
    ] {
        assert!(REGISTERED.contains(&id), "{id:?}");
        assert_eq!(id.slug(), slug);
        assert_eq!(ScreenId::parse(&slug[..4]), Some(id));
    }
}

#[test]
fn home_card_opens_s18a_or_s18c() {
    assert_eq!(card_target(Card::SmartHome), Some(ScreenId::S18a));
    // Linked, or not asked yet (the grid asks the daemon itself): S18a.
    for state in [Some(TuyaState::Ready), None] {
        let mut cx = Cx::fixture(640, 480);
        cx.daemon = DaemonLink::recording();
        if let Some(state) = state {
            say(&mut cx, tuya(state, rows()));
        }
        let mut home = Home::new(&mut cx);
        focus_card(&mut home, &mut cx);
        let nav = home.input(Button::A, &mut cx);
        assert!(is_push(&nav, ScreenId::S18a));
        assert!(cx.toast.is_none(), "no \"Em breve\"");
    }
    // The daemon says there is no account: the code first.
    let mut cx = Cx::fixture(640, 480);
    say(&mut cx, tuya(TuyaState::NotLinked, Vec::new()));
    let mut home = Home::new(&mut cx);
    focus_card(&mut home, &mut cx);
    let nav = home.input(Button::A, &mut cx);
    assert!(is_push(&nav, ScreenId::S18c));
}

fn focus_card(home: &mut Home, cx: &mut Cx) {
    for _ in 0..8 {
        if home.focus() == archr_player::screens::home::Focus::Card(Card::SmartHome) {
            return;
        }
        home.input(Button::Right, cx);
    }
    panic!("the card is not reachable");
}

#[test]
fn opening_the_grid_asks_the_daemon_for_the_list() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let _ = grid(&mut cx);
    assert_eq!(sent(&cx), vec![Command::TuyaList { refresh: false }]);
}

#[test]
fn filters_by_category() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    assert_eq!(s.filter(), 0);
    assert_eq!(s.visible().len(), 5);
    // R1 steps Todos, Luzes, Tomadas, Clima, Sensores, and wraps.
    s.input(Button::R, &mut cx);
    assert_eq!(s.visible(), vec!["Luz da sala", "Abajur"]);
    s.input(Button::R, &mut cx);
    assert_eq!(s.visible(), vec!["Tomada da TV"]);
    s.input(Button::R, &mut cx);
    assert_eq!(s.visible(), vec!["Ar-condicionado"]);
    s.input(Button::R, &mut cx);
    assert_eq!(s.visible(), vec!["Termômetro"]);
    s.input(Button::R, &mut cx);
    assert_eq!(s.filter(), 0);
    s.input(Button::L, &mut cx);
    assert_eq!(s.filter(), 4);
    // A filter keeps the focus on a device of its own.
    s.input(Button::L, &mut cx);
    s.input(Button::L, &mut cx);
    s.input(Button::L, &mut cx);
    assert_eq!(s.visible(), vec!["Luz da sala", "Abajur"]);
    assert_eq!(s.focused().map(|r| r.id.as_str()), Some("luz-sala"));
}

#[test]
fn a_toggles_power_via_daemon() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    cx.daemon = DaemonLink::recording();
    // The first device is on: A turns it off and shows it off at once.
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert_eq!(
        sent(&cx),
        vec![Command::TuyaSet {
            device: "luz-sala".into(),
            set: TuyaSet::Power { on: false },
        }]
    );
    assert_eq!(s.rows()[0].on, Some(false));
    // The next one is off: A turns it on.
    s.input(Button::Right, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(
        sent(&cx).last(),
        Some(&Command::TuyaSet {
            device: "abajur".into(),
            set: TuyaSet::Power { on: true },
        })
    );
    // A sensor has no power: nothing is sent.
    let count = sent(&cx).len();
    s.input(Button::L, &mut cx);
    assert_eq!(s.visible(), vec!["Termômetro"]);
    s.input(Button::A, &mut cx);
    assert_eq!(sent(&cx).len(), count);
}

#[test]
fn an_offline_device_is_not_commanded() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut list = rows();
    list[0].online = false;
    say(&mut cx, tuya(TuyaState::Ready, list));
    let mut s = grid(&mut cx);
    cx.daemon = DaemonLink::recording();
    s.input(Button::A, &mut cx);
    assert!(sent(&cx).is_empty());
    assert!(!toast(&cx).is_empty(), "it says why");
}

#[test]
fn optimistic_state_reverts_on_failure() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.rows()[0].on, Some(false));
    // The daemon reports the failure and keeps the rows it had.
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::Network,
            },
            rows(),
        ),
    );
    cx.daemon = DaemonLink::recording();
    s.poll(&mut cx);
    assert_eq!(s.rows()[0].on, Some(true), "back as it was");
    let t = toast(&cx);
    assert!(t.contains("relatório"), "{t}");
    // The daemon's state is brought back to Ready (a second failure is
    // then a change the app sees).
    assert_eq!(sent(&cx), vec![Command::TuyaList { refresh: false }]);
    // A failure with no command of ours (the list) says it once, and
    // does not ask again by itself.
    cx.toast = None;
    cx.daemon = DaemonLink::recording();
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::Api,
            },
            Vec::new(),
        ),
    );
    s.poll(&mut cx);
    assert!(toast(&cx).contains("relatório"));
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_dead_daemon_reverts_at_once() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    // A plain offline link refuses every command.
    cx.daemon = DaemonLink::offline();
    s.input(Button::A, &mut cx);
    assert_eq!(s.rows()[0].on, Some(true));
    assert!(!toast(&cx).is_empty());
}

#[test]
fn device_rows_follow_capabilities() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    // A lamp with everything: the mock-up's five rows.
    let s = device(&mut cx, "luz-sala");
    assert_eq!(s.id(), ScreenId::S18b);
    assert_eq!(
        s.device_rows(&cx),
        vec![
            "Ligada",
            "Brilho",
            "Cor da luz",
            "Desligar em",
            "Mostrar no Mini-Player"
        ]
    );
    // The lamp with no colour, no timer.
    let s = device(&mut cx, "abajur");
    assert_eq!(
        s.device_rows(&cx),
        vec!["Ligada", "Brilho", "Mostrar no Mini-Player"]
    );
    let s = device(&mut cx, "tomada-tv");
    assert_eq!(
        s.device_rows(&cx),
        vec!["Ligada", "Desligar em", "Mostrar no Mini-Player"]
    );
    // The A/C's target is a temperature.
    let s = device(&mut cx, "ar");
    assert_eq!(
        s.device_rows(&cx),
        vec!["Ligada", "Temperatura", "Mostrar no Mini-Player"]
    );
    // A sensor only has the panel.
    let s = device(&mut cx, "sensor");
    assert_eq!(s.device_rows(&cx), vec!["Mostrar no Mini-Player"]);
}

#[test]
fn x_opens_the_device_and_b_goes_back() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    s.input(Button::Right, &mut cx);
    let nav = s.input(Button::X, &mut cx);
    assert!(is_push(&nav, ScreenId::S18b));
    assert_eq!(cx.pending, Some(Open::SmartDevice("abajur".into())));
    // S18b built from it, B pops.
    let mut dev = SmartScreen::open(&mut cx, ScreenId::S18b);
    assert_eq!(dev.title(), "Abajur");
    assert!(matches!(dev.input(Button::B, &mut cx), Nav::Pop));
    // With no devices, the code.
    let (mut cx, _dir) = world(TuyaState::Ready);
    say(&mut cx, tuya(TuyaState::Ready, Vec::new()));
    let mut s = grid(&mut cx);
    let nav = s.input(Button::X, &mut cx);
    assert!(is_replace(&nav, ScreenId::S18c));
}

#[test]
fn brightness_steps_of_10_percent() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = device(&mut cx, "luz-sala");
    cx.daemon = DaemonLink::recording();
    focus_row(&mut s, &mut cx, "Brilho");
    s.input(Button::Right, &mut cx);
    assert_eq!(
        sent(&cx),
        vec![Command::TuyaSet {
            device: "luz-sala".into(),
            set: TuyaSet::Bright { value: 900 },
        }]
    );
    assert_eq!(s.row().unwrap().bright, Some(900));
    assert_eq!(s.value_of(&cx, "Brilho"), "90%");
    s.input(Button::Right, &mut cx);
    assert_eq!(s.row().unwrap().bright, Some(1000));
    // The top is the top: nothing more is sent.
    let count = sent(&cx).len();
    s.input(Button::Right, &mut cx);
    assert_eq!(sent(&cx).len(), count);
    assert_eq!(s.value_of(&cx, "Brilho"), "100%");
    s.input(Button::Left, &mut cx);
    assert_eq!(
        sent(&cx).last(),
        Some(&Command::TuyaSet {
            device: "luz-sala".into(),
            set: TuyaSet::Bright { value: 900 },
        })
    );
    // The bottom is 10 %: never zero (a lamp does not go dark by dimming).
    for _ in 0..12 {
        s.input(Button::Left, &mut cx);
    }
    assert_eq!(s.row().unwrap().bright, Some(100));
    assert_eq!(s.value_of(&cx, "Brilho"), "10%");
}

#[test]
fn colour_and_temperature_rows_adjust() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = device(&mut cx, "luz-sala");
    cx.daemon = DaemonLink::recording();
    focus_row(&mut s, &mut cx, "Cor da luz");
    s.input(Button::Right, &mut cx);
    assert!(matches!(
        sent(&cx).last(),
        Some(Command::TuyaSet {
            set: TuyaSet::ColorTemp { value },
            ..
        }) if (400..=500).contains(value)
    ));
    // The A/C: one degree a step, 16 to 30.
    let mut ac = device(&mut cx, "ar");
    cx.daemon = DaemonLink::recording();
    focus_row(&mut ac, &mut cx, "Temperatura");
    assert_eq!(ac.value_of(&cx, "Temperatura"), "23 °C");
    ac.input(Button::Right, &mut cx);
    assert_eq!(
        sent(&cx),
        vec![Command::TuyaSet {
            device: "ar".into(),
            set: TuyaSet::AcTemp { value: 24 },
        }]
    );
    for _ in 0..10 {
        ac.input(Button::Right, &mut cx);
    }
    assert_eq!(ac.value_of(&cx, "Temperatura"), "30 °C");
    for _ in 0..20 {
        ac.input(Button::Left, &mut cx);
    }
    assert_eq!(ac.value_of(&cx, "Temperatura"), "16 °C");
}

#[test]
fn timer_values_cycle() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = device(&mut cx, "tomada-tv");
    cx.daemon = DaemonLink::recording();
    focus_row(&mut s, &mut cx, "Desligar em");
    assert_eq!(s.value_of(&cx, "Desligar em"), "Desligado");
    let mut seen = Vec::new();
    for _ in 0..5 {
        s.input(Button::Right, &mut cx);
        seen.push(s.value_of(&cx, "Desligar em"));
    }
    assert_eq!(seen, ["15 min", "30 min", "60 min", "120 min", "Desligado"]);
    let secs: Vec<u32> = sent(&cx)
        .iter()
        .filter_map(|c| match c {
            Command::TuyaSet {
                set: TuyaSet::Timer { secs },
                ..
            } => Some(*secs),
            _ => None,
        })
        .collect();
    assert_eq!(secs, [900, 1800, 3600, 7200, 0]);
    // Left goes the other way round.
    s.input(Button::Left, &mut cx);
    assert_eq!(s.value_of(&cx, "Desligar em"), "120 min");
    // A countdown running (1 h 59 min left) is on the 120 step.
    let mut list = rows();
    list[2].countdown = Some(7140);
    say(&mut cx, tuya(TuyaState::Ready, list));
    let s = device(&mut cx, "tomada-tv");
    assert_eq!(s.value_of(&cx, "Desligar em"), "119 min");
}

#[test]
fn power_row_and_a_toggle() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = device(&mut cx, "luz-sala");
    cx.daemon = DaemonLink::recording();
    focus_row(&mut s, &mut cx, "Ligada");
    s.input(Button::A, &mut cx);
    assert_eq!(
        sent(&cx),
        vec![Command::TuyaSet {
            device: "luz-sala".into(),
            set: TuyaSet::Power { on: false },
        }]
    );
    s.input(Button::Right, &mut cx);
    assert_eq!(s.row().unwrap().on, Some(true));
}

fn panel(cx: &Cx) -> PathBuf {
    cx.at(archr_playerd::tuya::PANEL_PATH)
}

fn hidden(cx: &Cx) -> Vec<String> {
    let text = std::fs::read_to_string(panel(cx)).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    v["hidden"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn hide_in_mini_player_saved() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    // Another device already hidden stays so.
    std::fs::create_dir_all(panel(&cx).parent().unwrap()).unwrap();
    std::fs::write(panel(&cx), r#"{"hidden":["abajur"]}"#).unwrap();
    let mut s = device(&mut cx, "luz-sala");
    cx.daemon = DaemonLink::recording();
    focus_row(&mut s, &mut cx, "Mostrar no Mini-Player");
    assert_eq!(s.value_of(&cx, "Mostrar no Mini-Player"), "on");
    s.input(Button::A, &mut cx);
    let mut got = hidden(&cx);
    got.sort();
    assert_eq!(got, ["abajur", "luz-sala"]);
    assert_eq!(s.value_of(&cx, "Mostrar no Mini-Player"), "off");
    // The daemon is asked to publish the rows again (it reads the file).
    assert_eq!(sent(&cx), vec![Command::TuyaList { refresh: false }]);
    // Shown again: only the other one stays hidden.
    s.input(Button::Right, &mut cx);
    assert_eq!(hidden(&cx), ["abajur"]);
    assert_eq!(s.value_of(&cx, "Mostrar no Mini-Player"), "on");
    // The file is the daemon's shape and nothing else (no stray file).
    let dir = panel(&cx).parent().unwrap().to_path_buf();
    let names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["tuya-panel.json"]);
}

#[test]
fn r2_forgets_after_confirm() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    cx.daemon = DaemonLink::recording();
    assert!(!s.asking());
    s.trigger(Trigger::R2, &mut cx);
    assert!(s.asking());
    assert!(sent(&cx).is_empty());
    // The question opens on Cancelar: A closes it, nothing is sent.
    s.input(Button::A, &mut cx);
    assert!(!s.asking());
    assert!(sent(&cx).is_empty());
    // B closes it too.
    s.trigger(Trigger::R2, &mut cx);
    s.input(Button::B, &mut cx);
    assert!(!s.asking());
    assert!(sent(&cx).is_empty());
    // Sair: the account goes.
    s.trigger(Trigger::R2, &mut cx);
    s.input(Button::Right, &mut cx);
    s.input(Button::A, &mut cx);
    assert!(!s.asking());
    assert_eq!(sent(&cx), vec![Command::TuyaForget]);
    // The daemon then says NotLinked, and the code page takes over.
    say(&mut cx, tuya(TuyaState::NotLinked, Vec::new()));
    assert!(is_replace(&s.poll(&mut cx), ScreenId::S18c));
}

#[test]
fn l2_opens_s18c_with_saved_code() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    let nav = s.trigger(Trigger::L2, &mut cx);
    assert!(is_replace(&nav, ScreenId::S18c));
    let link = SmartLink::open(&mut cx, ScreenId::S18c);
    assert_eq!(link.id(), ScreenId::S18c);
    assert_eq!(link.code(), "SL7Q2");
}

#[test]
fn y_refreshes() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    cx.daemon = DaemonLink::recording();
    s.input(Button::Y, &mut cx);
    assert_eq!(sent(&cx), vec![Command::TuyaList { refresh: true }]);
}

fn code_page(cx: &mut Cx) -> SmartLink {
    SmartLink::open(cx, ScreenId::S18c)
}

/// Types `text` with the keyboard's own keys: down to the key's row,
/// across to its column, A.
fn type_code(s: &mut SmartLink, cx: &mut Cx, text: &str) {
    for ch in text.chars() {
        let want = ch.to_string();
        let (row, col) = {
            let rows = s.keyboard().rows();
            rows.iter()
                .enumerate()
                .find_map(|(r, keys)| {
                    keys.iter()
                        .position(|k| matches!(k, Key::Char(t) if *t == want))
                        .map(|c| (r, c))
                })
                .unwrap_or_else(|| panic!("no key {want}"))
        };
        for _ in 0..8 {
            if s.keyboard().selected().0 == row {
                break;
            }
            s.input(Button::Down, cx);
        }
        for _ in 0..12 {
            if s.keyboard().selected().1 == col {
                break;
            }
            s.input(Button::Right, cx);
        }
        assert_eq!(s.keyboard().selected(), (row, col), "{want}");
        s.input(Button::A, cx);
    }
}

#[test]
fn start_with_invalid_code_sends_nothing() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    say(
        &mut cx,
        TuyaInfo {
            state: TuyaState::NotLinked,
            user_code: String::new(),
            rows: Vec::new(),
        },
    );
    let mut s = code_page(&mut cx);
    assert_eq!(s.code(), "");
    // Empty.
    assert!(matches!(s.input(Button::Start, &mut cx), Nav::Stay));
    assert_eq!(toast(&cx), "Código inválido");
    // Too short (4 to 32).
    type_code(&mut s, &mut cx, "AB");
    cx.toast = None;
    assert!(matches!(s.input(Button::Start, &mut cx), Nav::Stay));
    assert_eq!(toast(&cx), "Código inválido");
    assert!(sent(&cx).is_empty());
}

#[test]
fn start_sends_link_start_and_opens_s18d() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = code_page(&mut cx);
    // Prefilled with the one the daemon kept.
    assert_eq!(s.code(), "SL7Q2");
    let nav = s.input(Button::Start, &mut cx);
    assert!(is_replace(&nav, ScreenId::S18d), "S18c leaves for S18d");
    assert_eq!(
        sent(&cx),
        vec![Command::TuyaLinkStart {
            user_code: "SL7Q2".into()
        }]
    );
    assert_eq!(cx.pending, Some(Open::SmartCode("SL7Q2".into())));
    // X deletes, A types; START with the new code.
    let mut s = code_page(&mut cx);
    s.input(Button::X, &mut cx);
    s.input(Button::X, &mut cx);
    assert_eq!(s.code(), "SL7");
    type_code(&mut s, &mut cx, "K");
    cx.daemon = DaemonLink::recording();
    let nav = s.input(Button::Start, &mut cx);
    assert!(is_replace(&nav, ScreenId::S18d));
    assert_eq!(
        sent(&cx),
        vec![Command::TuyaLinkStart {
            user_code: "SL7K".into()
        }]
    );
}

#[test]
fn b_on_the_code_page_goes_back() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = code_page(&mut cx);
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
    // Linked (reached by L2 from the grid): back to the grid.
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = code_page(&mut cx);
    assert!(is_replace(&s.input(Button::B, &mut cx), ScreenId::S18a));
}

fn qr_page(cx: &mut Cx) -> SmartLink {
    cx.pending = Some(Open::SmartCode("SL7Q2".into()));
    SmartLink::open(cx, ScreenId::S18d)
}

#[test]
fn s18d_shows_qr_and_code() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = qr_page(&mut cx);
    assert_eq!(s.id(), ScreenId::S18d);
    assert_eq!(s.code(), "SL7Q2");
    assert_eq!(s.qr(), None, "nothing yet");
    // The QR arrives.
    let mut info = tuya(
        TuyaState::Linking {
            qr: "tuyaSmart--qrLogin?token=ABCDEFGH12345".into(),
        },
        Vec::new(),
    );
    info.user_code = "SL7Q2".into();
    say(&mut cx, info);
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    assert_eq!(s.qr(), Some("tuyaSmart--qrLogin?token=ABCDEFGH12345"));
    assert_eq!(s.code(), "SL7Q2");
}

#[test]
fn a_state_from_before_the_start_is_not_an_answer() {
    // The grid was Ready (a relink): the old state must not take the
    // screen to S18a before the daemon has said anything new.
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = qr_page(&mut cx);
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    say(&mut cx, tuya(TuyaState::Loading, rows()));
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
}

#[test]
fn s18d_ready_opens_s18a() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = qr_page(&mut cx);
    say(
        &mut cx,
        tuya(
            TuyaState::Linking {
                qr: "tuyaSmart--qrLogin?token=ABCDEFGH12345".into(),
            },
            Vec::new(),
        ),
    );
    s.poll(&mut cx);
    say(&mut cx, tuya(TuyaState::Ready, rows()));
    assert!(is_replace(&s.poll(&mut cx), ScreenId::S18a));
}

#[test]
fn s18d_b_cancels_link() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = qr_page(&mut cx);
    let nav = s.input(Button::B, &mut cx);
    assert_eq!(sent(&cx), vec![Command::TuyaLinkCancel]);
    // Back to the code, still with what was typed.
    assert!(is_replace(&nav, ScreenId::S18c));
    assert_eq!(cx.pending, Some(Open::SmartCode("SL7Q2".into())));
}

#[test]
fn qr_expired_returns_to_s18c() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = qr_page(&mut cx);
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::QrExpired,
            },
            Vec::new(),
        ),
    );
    assert!(is_replace(&s.poll(&mut cx), ScreenId::S18c));
    assert_eq!(toast(&cx), "O QR expirou");
}

#[test]
fn a_refused_code_returns_to_s18c_with_its_words() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = qr_page(&mut cx);
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::BadUserCode,
            },
            Vec::new(),
        ),
    );
    assert!(is_replace(&s.poll(&mut cx), ScreenId::S18c));
    assert_eq!(toast(&cx), "Código do usuário não aceito pelo Smart Life");
}

#[test]
fn region_is_said_on_the_screen() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = qr_page(&mut cx);
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::Region,
            },
            Vec::new(),
        ),
    );
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    let m = s.message(&cx).unwrap();
    assert!(m.starts_with("Região não suportada"), "{m}");
    assert!(
        m.contains("FN + L1 + R1") && m.contains("Sistema › Diagnóstico"),
        "{m}"
    );
}

#[test]
fn failures_name_the_step_and_point_to_the_report() {
    // The QR was never shown: the step is asking for it.
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = qr_page(&mut cx);
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::Network,
            },
            Vec::new(),
        ),
    );
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    let on_screen = s.message(&cx).unwrap();
    assert!(on_screen.contains("QR"), "{on_screen}");
    assert!(on_screen.contains("FN + L1 + R1"), "{on_screen}");
    let t = toast(&cx);
    assert!(t.contains("QR") && t.contains("relatório"), "{t}");
    // The QR was shown and the confirmation failed: another step.
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = qr_page(&mut cx);
    say(
        &mut cx,
        tuya(
            TuyaState::Linking {
                qr: "tuyaSmart--qrLogin?token=ABCDEFGH12345".into(),
            },
            Vec::new(),
        ),
    );
    s.poll(&mut cx);
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::Api,
            },
            Vec::new(),
        ),
    );
    s.poll(&mut cx);
    let on_screen = s.message(&cx).unwrap();
    assert!(on_screen.contains("Smart Life"), "{on_screen}");
    assert!(on_screen.contains("FN + L1 + R1"), "{on_screen}");
    // The grid: the list's step.
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut g = grid(&mut cx);
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::Format,
            },
            Vec::new(),
        ),
    );
    g.poll(&mut cx);
    let t = toast(&cx);
    assert!(t.contains("relatório"), "{t}");
    // With no devices the screen itself carries the guidance.
    let m = g.fail_message(&cx).unwrap();
    assert!(
        m.contains("lista de dispositivos") && m.contains("FN + L1 + R1"),
        "{m}"
    );
}

#[test]
fn the_grid_keeps_the_guidance_on_screen_with_devices() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut g = grid(&mut cx);
    assert_eq!(g.fail_message(&cx), None);
    say(
        &mut cx,
        tuya(
            TuyaState::Failed {
                error: TuyaFail::Network,
            },
            rows(),
        ),
    );
    g.poll(&mut cx);
    assert_eq!(g.rows().len(), 5, "the devices stay");
    let m = g.fail_message(&cx).unwrap();
    assert!(
        m.contains("sem conexão") && m.contains("Sistema › Diagnóstico"),
        "{m}"
    );
    // Y asks again: the old failure is not kept.
    g.input(Button::Y, &mut cx);
    assert_eq!(g.fail_message(&cx), None);
}

#[test]
fn region_and_refused_code_have_their_own_cause_on_the_grid() {
    for (error, want) in [
        (TuyaFail::Region, "região"),
        (TuyaFail::BadUserCode, "código do usuário"),
    ] {
        let (mut cx, _dir) = world(TuyaState::Ready);
        let mut g = grid(&mut cx);
        say(&mut cx, tuya(TuyaState::Failed { error }, Vec::new()));
        g.poll(&mut cx);
        let m = g.fail_message(&cx).unwrap();
        assert!(m.contains(want), "{m}");
        assert!(!m.contains("recusou"), "{m}");
        assert!(m.contains("FN + L1 + R1"), "{m}");
    }
}

#[test]
fn device_hints_name_only_what_a_does() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = device(&mut cx, "luz-sala");
    focus_row(&mut s, &mut cx, "Brilho");
    assert!(!s
        .hints()
        .iter()
        .any(|(h, _)| *h == archr_player::nav::Hint::A));
    focus_row(&mut s, &mut cx, "Ligada");
    assert!(s
        .hints()
        .iter()
        .any(|(h, _)| *h == archr_player::nav::Hint::A));
    // L1/R1 are not asked of this page.
    cx.daemon = DaemonLink::recording();
    focus_row(&mut s, &mut cx, "Brilho");
    s.input(Button::R, &mut cx);
    assert!(sent(&cx).is_empty());
}

#[test]
fn revoked_session_lands_on_s18c() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    // Tuya refused the renewal: no session, the code kept.
    say(&mut cx, tuya(TuyaState::NotLinked, Vec::new()));
    assert!(is_replace(&s.poll(&mut cx), ScreenId::S18c));
    let page = code_page(&mut cx);
    assert_eq!(page.code(), "SL7Q2", "the code is still there to try again");
    // A device page lands there too.
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut d = device(&mut cx, "luz-sala");
    say(&mut cx, tuya(TuyaState::NotLinked, Vec::new()));
    assert!(is_replace(&d.poll(&mut cx), ScreenId::S18c));
}

#[test]
fn not_linked_at_the_start_lands_on_s18c() {
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    let mut s = SmartScreen::open(&mut cx, ScreenId::S18a);
    assert!(is_replace(&s.poll(&mut cx), ScreenId::S18c));
}

#[test]
fn the_screens_draw_in_every_state() {
    // `build` makes each id; nothing asks for more than the daemon said.
    let (mut cx, _dir) = world(TuyaState::Ready);
    for id in [ScreenId::S18a, ScreenId::S18c, ScreenId::S18d] {
        let s = screens::build(id, &mut cx);
        assert_eq!(s.id(), id);
    }
    cx.pending = Some(Open::SmartDevice("luz-sala".into()));
    assert_eq!(screens::build(ScreenId::S18b, &mut cx).id(), ScreenId::S18b);
}

#[test]
fn a_qr_already_up_is_shown_at_once() {
    // The link is running when the screen opens (a reopened S18d): the
    // QR is not "old", it is what the screen is for.
    let (mut cx, _dir) = world(TuyaState::NotLinked);
    say(
        &mut cx,
        tuya(
            TuyaState::Linking {
                qr: "tuyaSmart--qrLogin?token=ABCDEFGH12345".into(),
            },
            Vec::new(),
        ),
    );
    let mut s = qr_page(&mut cx);
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    assert_eq!(s.qr(), Some("tuyaSmart--qrLogin?token=ABCDEFGH12345"));
}

#[test]
fn a_command_with_no_answer_reverts_after_the_timeout() {
    let (mut cx, _dir) = world(TuyaState::Ready);
    let mut s = grid(&mut cx);
    s.set_command_timeout(std::time::Duration::from_millis(30));
    s.input(Button::A, &mut cx);
    assert_eq!(s.rows()[0].on, Some(false));
    // Nothing yet: the optimistic value stays.
    s.poll(&mut cx);
    assert_eq!(s.rows()[0].on, Some(false));
    assert!(s.wake_at().is_some(), "the screen wants to look again");
    std::thread::sleep(std::time::Duration::from_millis(60));
    s.poll(&mut cx);
    assert_eq!(s.rows()[0].on, Some(true), "back as the daemon had it");
    let t = toast(&cx);
    assert!(t.contains("relatório") && t.contains("comando"), "{t}");
    assert!(s.fail_message(&cx).unwrap().contains("FN + L1 + R1"));
    assert!(s.wake_at().is_none());
    // An answer in time cancels the wait.
    cx.toast = None;
    s.input(Button::A, &mut cx);
    let mut list = rows();
    list[0].on = Some(false);
    say(&mut cx, tuya(TuyaState::Ready, list));
    s.poll(&mut cx);
    std::thread::sleep(std::time::Duration::from_millis(60));
    s.poll(&mut cx);
    assert_eq!(s.rows()[0].on, Some(false));
    assert!(toast(&cx).is_empty());
}
