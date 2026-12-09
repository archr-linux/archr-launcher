//! The player's settings file: kept across runs, and a broken file never
//! stops the app (defaults instead).
use archr_player::settings::{Settings, EQ_PRESETS};
use archr_player_proto::{Aspect, Repeat, SleepAction};

#[test]
fn settings_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arch-player/settings.json");
    let s = Settings {
        eq: "rock".into(),
        speed: 1.25,
        shuffle: true,
        repeat: Repeat::All,
        brightness: 60,
        sleep_action: SleepAction::PowerOff,
        aspect: Aspect::Stretch,
        ..Settings::default()
    };
    s.save(&path).unwrap();
    assert!(!dir.path().join("arch-player/settings.json.tmp").exists());
    assert_eq!(Settings::load(&path), s);
    // The session-only values are not kept.
    let mut session = s.clone();
    session.sleep_minutes = 30;
    session.locked = true;
    session.save(&path).unwrap();
    assert_eq!(Settings::load(&path), s);
}

#[test]
fn corrupt_settings_load_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    assert_eq!(Settings::load(&path), Settings::default(), "missing file");
    std::fs::write(&path, b"{\"eq\": \"rock\", \"speed\": ").unwrap();
    assert_eq!(Settings::load(&path), Settings::default(), "cut file");
    std::fs::write(&path, [0xff, 0xfe, 0x00, 0x13]).unwrap();
    assert_eq!(Settings::load(&path), Settings::default(), "binary junk");
    // Values out of range fall back one by one; the good ones stay.
    std::fs::write(
        &path,
        br#"{"eq":"loud","speed":9.0,"shuffle":true,"brightness":3,"repeat":"one"}"#,
    )
    .unwrap();
    let s = Settings::load(&path);
    let d = Settings::default();
    assert_eq!(
        (s.eq.as_str(), s.speed, s.brightness),
        (d.eq.as_str(), d.speed, d.brightness)
    );
    assert!(s.shuffle);
    assert_eq!(s.repeat, Repeat::One);
    // A speed between the quarter steps is not one of the choices.
    std::fs::write(&path, br#"{"speed":1.1}"#).unwrap();
    assert_eq!(Settings::load(&path).speed, 1.0);
    assert_eq!(Settings::default().eq, "off");
    assert!(EQ_PRESETS.contains(&"rock"));
}
