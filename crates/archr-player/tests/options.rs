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

// ---- S10f, Options › Clima (Task 5; F114, F116) ----

use archr_player::net::Net;
use archr_player::weather::{LocSource, Location, WeatherStore, IP_SERVICES, WEATHER_PATH};
use archr_scraper::{Http, NetError, Response};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn bh() -> Location {
    Location {
        city: "Belo Horizonte".into(),
        lat: -19.92,
        lon: -43.94,
        tz: "America/Sao_Paulo".into(),
        source: LocSource::Manual,
    }
}

#[test]
fn s10f_rows_follow_the_mockup() {
    let (mut cx, _dir) = cx();
    cx.weather.location = Some(bh());
    let s = Options::new(Section::Weather);
    assert_eq!(s.id(), ScreenId::S10f);
    assert_eq!(ScreenId::parse("s10f"), Some(ScreenId::S10f));
    assert_eq!(ScreenId::S10f.slug(), "s10f-opcoes-clima");
    assert!(archr_player::screens::REGISTERED.contains(&ScreenId::S10f));
    let labels: Vec<String> = s.rows().iter().map(|o| cx.t(Options::label(*o))).collect();
    // docs/arch-player/maquetes/screens/media.js, s10f-opcoes-clima.
    assert_eq!(
        labels,
        [
            "Abrir o Clima",
            "Usar localização do meu IP",
            "Pesquisar cidade",
            "Cidade na barra de status",
            "Limpar localização salva",
        ]
    );
    assert_eq!(s.focused(), Opt::WeatherOpen, "the first row has the focus");
    assert_eq!(s.value_of(&cx, Opt::WeatherSearch), "Belo Horizonte");
    cx.weather.location = None;
    assert_eq!(s.value_of(&cx, Opt::WeatherSearch), "");
}

#[test]
fn s10f_footer_has_only_a_and_b() {
    use archr_player::nav::Hint;
    // media.js: s10f's hints are ['A', 'B']; S10b and S10c keep ← →.
    let hints: Vec<Hint> = Options::new(Section::Weather)
        .hints()
        .iter()
        .map(|h| h.0)
        .collect();
    assert_eq!(hints, [Hint::A, Hint::B]);
    let hints: Vec<Hint> = Options::new(Section::Music)
        .hints()
        .iter()
        .map(|h| h.0)
        .collect();
    assert_eq!(hints, [Hint::A, Hint::LR, Hint::B]);
}

#[test]
fn options_sidebar_has_no_update_section() {
    // Owner's decision 6: no update page in the player.
    let keys: Vec<&str> = archr_player::screens::options::SECTIONS
        .iter()
        .map(|s| s.0)
        .collect();
    assert_eq!(
        keys,
        [
            "player.options.general",
            "player.options.video",
            "player.options.music",
            "player.options.iptv",
            "player.options.radio",
            "player.options.weather",
            "player.options.screensaver",
            "player.options.about",
        ]
    );
}

#[test]
fn status_bar_city_toggle_saved() {
    let (mut cx, _dir) = cx();
    cx.weather.location = Some(bh());
    let mut s = Options::new(Section::Weather);
    focus(&mut s, &mut cx, Opt::WeatherStatusBar);
    assert!(!cx.weather.in_status_bar, "off by default (KPlayer's)");
    assert_eq!(cx.weather.status_city(), None);
    s.input(Button::A, &mut cx);
    assert!(cx.weather.in_status_bar);
    assert_eq!(cx.weather.status_city(), Some("Belo Horizonte"));
    assert!(WeatherStore::load(&cx.at(WEATHER_PATH)).in_status_bar);
    s.input(Button::Left, &mut cx);
    assert!(!cx.weather.in_status_bar);
    assert!(!WeatherStore::load(&cx.at(WEATHER_PATH)).in_status_bar);
}

#[test]
fn open_and_search_rows_say_soon() {
    let (mut cx, _dir) = cx();
    let mut s = Options::new(Section::Weather);
    for opt in [Opt::WeatherOpen, Opt::WeatherSearch] {
        cx.toast = None;
        focus(&mut s, &mut cx, opt);
        assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
        assert_eq!(cx.toast.as_ref().map(|t| t.text.as_str()), Some("Em breve"));
    }
}

#[test]
fn clear_row_forgets_the_saved_place() {
    let (mut cx, _dir) = cx();
    cx.weather.location = Some(bh());
    cx.weather.in_status_bar = true;
    cx.save_weather();
    let mut s = Options::new(Section::Weather);
    focus(&mut s, &mut cx, Opt::WeatherClear);
    s.input(Button::A, &mut cx);
    assert!(cx.weather.location.is_none());
    assert!(WeatherStore::load(&cx.at(WEATHER_PATH)).location.is_none());
    assert_eq!(
        cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Localização apagada")
    );
}

/// ipwho.is answers with Belo Horizonte; everything else fails.
struct Ipwho;

impl Http for Ipwho {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        if !url.starts_with(IP_SERVICES[0]) {
            return Err(NetError::Failed);
        }
        Ok(Response {
            status: 200,
            body: br#"{"success":true,"city":"Belo Horizonte","latitude":-19.9,"longitude":-43.9,"timezone":{"id":"America/Sao_Paulo"}}"#.to_vec(),
        })
    }
}

/// Polls `s` until `done` or 5 s.
fn settle(s: &mut Options, cx: &mut Cx, done: impl Fn(&Options, &Cx) -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !done(s, cx) && std::time::Instant::now() < until {
        s.poll(cx);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn ip_row_locates_off_the_render_thread_and_saves() {
    let (mut cx, dir) = cx();
    cx.net = Arc::new(Net::new(Arc::new(Ipwho), dir.path().join("cache"), 1 << 20));
    let mut s = Options::new(Section::Weather);
    focus(&mut s, &mut cx, Opt::WeatherIp);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    // The answer comes on a worker; the screen asks to be looked at again
    // while it waits.
    assert!(s.wake_at().is_some());
    settle(&mut s, &mut cx, |s, _| s.wake_at().is_none());
    let loc = cx.weather.location.clone().expect("located");
    assert_eq!(loc.city, "Belo Horizonte");
    assert_eq!(loc.source, LocSource::Ip);
    assert_eq!(WeatherStore::load(&cx.at(WEATHER_PATH)).location, Some(loc));
    assert_eq!(
        cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Localização: Belo Horizonte")
    );
}

#[test]
fn ip_row_failure_says_so_and_keeps_the_old_place() {
    let (mut cx, _dir) = cx();
    cx.weather.location = Some(bh());
    // Cx::fixture's network is offline.
    let mut s = Options::new(Section::Weather);
    focus(&mut s, &mut cx, Opt::WeatherIp);
    s.input(Button::A, &mut cx);
    settle(&mut s, &mut cx, |s, _| s.wake_at().is_none());
    assert!(s.wake_at().is_none());
    assert_eq!(cx.weather.location, Some(bh()));
    assert_eq!(
        cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Não foi possível achar sua localização")
    );
}
