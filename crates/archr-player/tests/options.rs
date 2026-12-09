//! The equalizer (S08f), the sleep timer (S08g) and the Music and Video
//! options (S10b, S10c), driven with buttons against a daemon link that
//! records what it would send.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::pickers::{Equalizer, SleepTimer};
use archr_player::settings::{Settings, EQ_OFF, EQ_PRESETS, SETTINGS_PATH};
use archr_player_proto::{Command, Repeat, SleepAction};

fn cx() -> (Cx, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    cx.root = Some(dir.path().to_path_buf());
    (cx, dir)
}

fn last(cx: &Cx) -> Option<Command> {
    cx.daemon.sent().last().cloned()
}

/// Moves the focus of `s` down to `opt`.
fn focus(s: &mut Options, cx: &mut Cx, opt: Opt) {
    for _ in 0..s.rows().len() {
        if s.focused() == opt {
            return;
        }
        s.input(Button::Down, cx);
    }
    panic!("{opt:?} is not a row of {:?}", s.rows());
}

#[test]
fn eq_picker_lists_18_and_applies() {
    // The daemon's 18 presets, in its order, behind "Desativado".
    let daemon: Vec<&str> = archr_playerd::eq::PRESETS.iter().map(|p| p.id).collect();
    assert_eq!(EQ_PRESETS.len(), 18);
    assert_eq!(EQ_PRESETS.to_vec(), daemon);
    let (mut cx, _dir) = cx();
    let mut s = Equalizer::new(&cx);
    assert_eq!(s.id(), ScreenId::S08f);
    let rows = s.rows();
    assert_eq!(rows.len(), 19);
    assert_eq!(rows[0], EQ_OFF);
    assert_eq!(&rows[1..], &EQ_PRESETS[..]);
    // Opens on what is set (off), moves without applying.
    assert_eq!(s.focus(), 0);
    let rock = rows.iter().position(|r| *r == "rock").unwrap();
    for _ in 0..rock {
        assert!(matches!(s.input(Button::Down, &mut cx), Nav::Stay));
    }
    assert!(cx.daemon.sent().is_empty(), "moving applies nothing");
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Pop));
    assert_eq!(
        last(&cx),
        Some(Command::SetEq {
            preset: "rock".into()
        })
    );
    assert_eq!(cx.settings.eq, "rock");
    assert_eq!(Settings::load(&cx.at(SETTINGS_PATH)).eq, "rock");
    // Off is the daemon's flat (no filter).
    let mut s = Equalizer::new(&cx);
    assert_eq!(s.focus(), rock);
    for _ in 0..rock {
        s.input(Button::Up, &mut cx);
    }
    s.input(Button::A, &mut cx);
    assert_eq!(
        last(&cx),
        Some(Command::SetEq {
            preset: "flat".into()
        })
    );
    assert_eq!(cx.settings.eq, EQ_OFF);
    // B leaves without applying.
    let mut s = Equalizer::new(&cx);
    let before = cx.daemon.sent().len();
    s.input(Button::Down, &mut cx);
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
    assert_eq!(cx.daemon.sent().len(), before);
}

#[test]
fn sleep_picker_has_seven_values_and_action() {
    let (mut cx, _dir) = cx();
    let mut s = SleepTimer::new(&cx);
    assert_eq!(s.id(), ScreenId::S08g);
    assert_eq!(SleepTimer::values(), &[0, 15, 30, 45, 60, 90, 120]);
    assert_eq!(s.action(), SleepAction::Pause);
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.action(), SleepAction::PowerOff);
    assert!(cx.daemon.sent().is_empty());
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Pop));
    assert_eq!(
        last(&cx),
        Some(Command::SetSleep {
            minutes: 30,
            action: SleepAction::PowerOff
        })
    );
    assert_eq!(cx.settings.sleep_minutes, 30);
    assert_eq!(cx.settings.sleep_action, SleepAction::PowerOff);
    assert_eq!(
        Settings::load(&cx.at(SETTINGS_PATH)).sleep_action,
        SleepAction::PowerOff,
        "the action is kept"
    );
    // Opens on the running choice; Left goes back to Pausar; the list wraps.
    let mut s = SleepTimer::new(&cx);
    assert_eq!(s.focus(), 2);
    s.input(Button::Left, &mut cx);
    assert_eq!(s.action(), SleepAction::Pause);
    s.input(Button::Up, &mut cx);
    s.input(Button::Up, &mut cx);
    s.input(Button::Up, &mut cx);
    assert_eq!(s.focus(), 6, "Up from the first goes to the last");
}

#[test]
fn speed_steps_quarter_from_half_to_double() {
    for section in [Section::Music, Section::Video] {
        let (mut cx, _dir) = cx();
        let mut s = Options::new(section);
        focus(&mut s, &mut cx, Opt::Speed);
        let mut seen = Vec::new();
        for _ in 0..7 {
            s.input(Button::Right, &mut cx);
            match last(&cx) {
                Some(Command::SetSpeed { speed }) => seen.push(speed),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(seen, [1.25, 1.5, 1.75, 2.0, 0.5, 0.75, 1.0], "{section:?}");
        s.input(Button::Left, &mut cx);
        assert_eq!(last(&cx), Some(Command::SetSpeed { speed: 0.75 }));
        assert_eq!(cx.settings.speed, 0.75);
        assert_eq!(Settings::load(&cx.at(SETTINGS_PATH)).speed, 0.75);
    }
}

#[test]
fn repeat_cycles_three_states() {
    let (mut cx, _dir) = cx();
    let mut s = Options::new(Section::Music);
    focus(&mut s, &mut cx, Opt::Repeat);
    let mut seen = Vec::new();
    for b in [Button::Right, Button::Right, Button::A] {
        s.input(b, &mut cx);
        match last(&cx) {
            Some(Command::SetRepeat { mode }) => seen.push(mode),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(seen, [Repeat::One, Repeat::All, Repeat::Off]);
    s.input(Button::Left, &mut cx);
    assert_eq!(last(&cx), Some(Command::SetRepeat { mode: Repeat::All }));
    assert_eq!(Settings::load(&cx.at(SETTINGS_PATH)).repeat, Repeat::All);
}

#[test]
fn shuffle_toggle_sends_and_persists() {
    let (mut cx, _dir) = cx();
    let mut s = Options::new(Section::Music);
    assert_eq!(s.id(), ScreenId::S10c);
    assert_eq!(s.focused(), Opt::Shuffle, "the first row, as the mock-up");
    s.input(Button::A, &mut cx);
    assert_eq!(last(&cx), Some(Command::SetShuffle { on: true }));
    assert!(cx.settings.shuffle);
    assert!(Settings::load(&cx.at(SETTINGS_PATH)).shuffle);
    s.input(Button::Right, &mut cx);
    assert_eq!(last(&cx), Some(Command::SetShuffle { on: false }));
    assert!(!Settings::load(&cx.at(SETTINGS_PATH)).shuffle);
    // Moving and drawing write nothing.
    let saved = std::fs::metadata(cx.at(SETTINGS_PATH))
        .unwrap()
        .modified()
        .unwrap();
    s.input(Button::Down, &mut cx);
    s.input(Button::Up, &mut cx);
    let again = std::fs::metadata(cx.at(SETTINGS_PATH))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(saved, again);
}

#[test]
fn save_queue_as_playlist_row_opens_name_keyboard() {
    let (mut cx, _dir) = cx();
    let mut s = Options::new(Section::Music);
    assert!(s.naming().is_none());
    focus(&mut s, &mut cx, Opt::SaveQueue);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    let kb = s.naming().expect("the name keyboard is open");
    assert_eq!(kb.text(), "");
    // Keys type into it; B closes it and stays on the options.
    s.input(Button::A, &mut cx);
    assert!(!s.naming().unwrap().text().is_empty());
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Stay));
    assert!(s.naming().is_none());
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
}
