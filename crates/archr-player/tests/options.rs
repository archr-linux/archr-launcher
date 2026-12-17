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
    // L1/R1 walk the sections (owner, 2026-12-16).
    assert_eq!(hints, [Hint::A, Hint::L1R1, Hint::B]);
    let hints: Vec<Hint> = Options::new(Section::Music)
        .hints()
        .iter()
        .map(|h| h.0)
        .collect();
    assert_eq!(hints, [Hint::A, Hint::LR, Hint::L1R1, Hint::B]);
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

// ---------- S10a, Options › Geral (Task 15) ----------

fn press(stack: &mut archr_player::nav::Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx| archr_player::screens::build(id, cx))
}

fn saved_prefs(cx: &Cx) -> archr_player::prefs::Prefs {
    archr_player::prefs::Prefs::load(&cx.at(archr_player::prefs::PREFS_PATH))
}

#[test]
fn s10a_rows_follow_the_mockup() {
    let (cx, _dir) = cx();
    let s = Options::new(Section::General);
    assert_eq!(s.id(), ScreenId::S10a);
    assert_eq!(ScreenId::parse("s10a"), Some(ScreenId::S10a));
    assert_eq!(ScreenId::S10a.slug(), "s10a-opcoes-geral");
    assert!(archr_player::screens::REGISTERED.contains(&ScreenId::S10a));
    let labels: Vec<String> = s.rows().iter().map(|o| cx.t(Options::label(*o))).collect();
    // docs/arch-player/maquetes/screens/media.js, s10a-opcoes-geral.
    assert_eq!(
        labels,
        [
            "Brilho da tela",
            "Timer de sono",
            "Ação do timer de sono",
            "Adaptação de tela",
            "Layout da tela inicial",
            "Mini-Player nos jogos",
            "Sons das teclas",
            "Idioma",
            "Tema",
            "Clima e localização",
            "Contas e chaves",
            "Transferir via Wi-Fi",
            "Diagnóstico do sistema",
            "Backup e restauração",
            "Rever comandos",
            "Termos de uso",
            // Not in s10a: the way to Sobre (S10i, Task 16), where
            // KPlayer's root had "Verificar atualizações".
            "Sobre o Archer Player",
            "Sair",
        ]
    );
    // The mock-up's values (defaults).
    assert_eq!(s.value_of(&cx, Opt::Sleep), "Desativado");
    assert_eq!(s.value_of(&cx, Opt::SleepAction), "Pausar");
    assert_eq!(s.value_of(&cx, Opt::Display), "Automática");
    assert_eq!(s.value_of(&cx, Opt::HomeLayout), "Clima embaixo");
    assert_eq!(
        s.toggle_of(&cx, Opt::MiniPlayer),
        Some(true),
        "on by default"
    );
    assert_eq!(
        s.toggle_of(&cx, Opt::KeySounds),
        Some(true),
        "on by default"
    );
    assert_eq!(s.value_of(&cx, Opt::Language), "Sistema");
    assert_eq!(s.value_of(&cx, Opt::Theme), "Sistema");
    assert_eq!(s.focused(), Opt::Brightness);
}

#[test]
fn general_reached_from_every_section() {
    for section in [
        Section::Video,
        Section::Music,
        Section::Iptv,
        Section::Radio,
    ] {
        let (mut cx, _dir) = cx();
        let mut s = Options::new(section);
        focus(&mut s, &mut cx, Opt::General);
        assert!(
            matches!(s.input(Button::A, &mut cx), Nav::Replace(ScreenId::S10a)),
            "{section:?}"
        );
    }
    // The home's Y and SELECT open it too.
    for b in [Button::Y, Button::Select] {
        let (mut cx, _dir) = cx();
        let mut stack = archr_player::screens::stack_on(ScreenId::S06a, &mut cx);
        press(&mut stack, &mut cx, b);
        assert_eq!(stack.top_id(), ScreenId::S10a, "{b:?}");
    }
}

#[test]
fn general_rows_change_what_they_name() {
    use archr_player::layout::Display;
    let (mut cx, _dir) = cx();
    let mut s = Options::new(Section::General);
    focus(&mut s, &mut cx, Opt::Display);
    s.input(Button::A, &mut cx);
    assert_eq!(cx.prefs.display, Display::Fill);
    s.input(Button::Right, &mut cx);
    assert_eq!(cx.prefs.display, Display::Classic43);
    assert_eq!(s.value_of(&cx, Opt::Display), "Clássico 4:3");
    s.input(Button::Right, &mut cx);
    assert_eq!(cx.prefs.display, Display::Auto);
    s.input(Button::Left, &mut cx);
    assert_eq!(saved_prefs(&cx).display, Display::Classic43);
    focus(&mut s, &mut cx, Opt::HomeLayout);
    s.input(Button::A, &mut cx);
    assert!(cx.prefs.home_inverted);
    assert_eq!(s.value_of(&cx, Opt::HomeLayout), "Clima em cima");
    assert!(saved_prefs(&cx).home_inverted);
    focus(&mut s, &mut cx, Opt::KeySounds);
    s.input(Button::A, &mut cx);
    assert!(!cx.prefs.key_sounds);
    assert!(!saved_prefs(&cx).key_sounds);
    focus(&mut s, &mut cx, Opt::SleepAction);
    s.input(Button::Right, &mut cx);
    assert_eq!(cx.settings.sleep_action, SleepAction::PowerOff);
    assert_eq!(s.value_of(&cx, Opt::SleepAction), "Desligar console");
    assert_eq!(
        Settings::load(&cx.at(SETTINGS_PATH)).sleep_action,
        SleepAction::PowerOff
    );
    // Idioma and Tema belong to Arch R's Settings.
    focus(&mut s, &mut cx, Opt::Language);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert_eq!(
        cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Muda nas Configurações do ArcherOS")
    );
    focus(&mut s, &mut cx, Opt::WeatherSettings);
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S10f)
    ));
}

/// The stack with S10a over the home, "Mini-Player nos jogos" focused.
fn on_mini_row(cx: &mut Cx) -> archr_player::nav::Stack {
    let mut stack = archr_player::screens::stack_on(ScreenId::S10a, cx);
    for _ in 0..5 {
        press(&mut stack, cx, Button::Down);
    }
    stack
}

#[test]
fn mini_switch_asks_s03e_then_saves() {
    let (mut cx, _dir) = cx();
    cx.prefs.mini_player = false;
    let mut stack = on_mini_row(&mut cx);
    let depth = stack.depth();
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03e, "turning it on asks first");
    assert!(!cx.prefs.mini_player, "nothing saved while asking");
    // B: back, still off.
    press(&mut stack, &mut cx, Button::B);
    assert_eq!(stack.top_id(), ScreenId::S10a);
    assert!(!cx.prefs.mini_player);
    press(&mut stack, &mut cx, Button::Right);
    assert_eq!(stack.top_id(), ScreenId::S03e, "Left/Right ask too");
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S10a, "back on the options");
    assert_eq!(stack.depth(), depth);
    assert!(cx.prefs.mini_player);
    assert!(saved_prefs(&cx).mini_player, "on disk: archr-osd reads it");
}

#[test]
fn mini_switch_off_asks_s03f() {
    let (mut cx, _dir) = cx();
    assert!(cx.prefs.mini_player, "on by default (owner's decision 4)");
    let mut stack = on_mini_row(&mut cx);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03f);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S10a);
    assert!(!cx.prefs.mini_player);
    let text = std::fs::read_to_string(cx.at(archr_player::prefs::PREFS_PATH)).unwrap();
    assert!(text.contains("\"mini_player\": false"), "{text}");
    // The notices' footers (controls.js minip, minipOff).
    use archr_player::nav::Hint;
    let mut other = Cx::fixture(640, 480);
    for (id, label) in [(ScreenId::S03e, "Ativar"), (ScreenId::S03f, "Desativar")] {
        let s = archr_player::screens::build(id, &mut other);
        let hints: Vec<(Hint, String)> = s.hints().iter().map(|(h, k)| (*h, other.t(k))).collect();
        assert_eq!(
            hints,
            [
                (Hint::A, label.to_string()),
                (Hint::B, "Voltar".to_string())
            ]
        );
    }
}

#[test]
fn key_sounds_silent_while_media_plays() {
    use archr_player::clicks::{ClickOut, KeySounds};
    use std::path::Path;
    use std::sync::Mutex;
    #[derive(Clone, Default)]
    struct Out(Arc<Mutex<Vec<String>>>);
    impl ClickOut for Out {
        fn play(&mut self, file: &Path, _volume: u8) {
            self.0.lock().unwrap().push(file.display().to_string());
        }
        fn quiet(&mut self) {
            self.0.lock().unwrap().push("quiet".into());
        }
    }
    let theme = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(theme.path().join("sounds")).unwrap();
    for name in ["move", "select", "back", "page"] {
        std::fs::write(theme.path().join(format!("sounds/{name}.wav")), b"RIFF").unwrap();
    }
    let file = |n: &str| {
        theme
            .path()
            .join(format!("sounds/{n}.wav"))
            .display()
            .to_string()
    };
    let out = Out::default();
    let log = || out.0.lock().unwrap().clone();
    let mut clicks = KeySounds::new(
        archr_ui::sounds::Sounds::load(theme.path()),
        true,
        60,
        Box::new(out.clone()),
    );
    let (mut cx, _dir) = cx();
    // Nothing plays: the theme's navigation sounds.
    for b in [Button::Down, Button::A, Button::B, Button::R, Button::Start] {
        clicks.press(b, &cx);
    }
    assert_eq!(
        log(),
        [file("move"), file("select"), file("back"), file("page")]
    );
    out.0.lock().unwrap().clear();
    // Music plays: silent (and the output let go).
    cx.now_playing = Some(archr_player_proto::Snapshot {
        kind: Some(archr_player_proto::Kind::Music),
        playing: true,
        ..Default::default()
    });
    clicks.press(Button::Down, &cx);
    clicks.press(Button::A, &cx);
    assert!(log().iter().all(|f| f == "quiet"), "{:?}", log());
    // Paused: they sound again.
    cx.now_playing.as_mut().unwrap().playing = false;
    clicks.press(Button::Down, &cx);
    assert_eq!(log().last(), Some(&file("move")));
    out.0.lock().unwrap().clear();
    // The switch off (S10a): silent.
    cx.prefs.key_sounds = false;
    clicks.press(Button::Down, &cx);
    assert!(log().is_empty());
    // The system's sounds off: silent too.
    cx.prefs.key_sounds = true;
    let mut off = KeySounds::new(
        archr_ui::sounds::Sounds::load(theme.path()),
        false,
        60,
        Box::new(out.clone()),
    );
    off.press(Button::Down, &cx);
    assert!(log().is_empty());
}

#[test]
fn sair_leaves_music_playing() {
    let (mut cx, _dir) = cx();
    cx.now_playing = Some(archr_player_proto::Snapshot {
        kind: Some(archr_player_proto::Kind::Music),
        playing: true,
        ..Default::default()
    });
    let mut s = Options::new(Section::General);
    focus(&mut s, &mut cx, Opt::Quit);
    assert!(matches!(s.input(Button::Left, &mut cx), Nav::Stay));
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Exit));
    assert!(
        cx.daemon.sent().is_empty(),
        "nothing sent: music and radio go on"
    );
}

// ---------- S10i, Options › Sobre, and S10j, the credits (Task 16) ----------

#[test]
fn s10i_rows_follow_the_mockup() {
    let (mut cx, _dir) = cx();
    let mut s = Options::new(Section::About);
    assert_eq!(s.id(), ScreenId::S10i);
    assert_eq!(ScreenId::parse("s10i"), Some(ScreenId::S10i));
    assert_eq!(ScreenId::S10i.slug(), "s10i-opcoes-sobre");
    assert!(archr_player::screens::REGISTERED.contains(&ScreenId::S10i));
    let labels: Vec<String> = s.rows().iter().map(|o| cx.t(Options::label(*o))).collect();
    // docs/arch-player/maquetes/screens/media.js, s10i-opcoes-sobre.
    assert_eq!(
        labels,
        [
            "Archer Player",
            "Baseado no KPlayer",
            "Licença",
            "Créditos e licenças"
        ]
    );
    assert_eq!(
        s.value_of(&cx, Opt::AboutVersion),
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(s.value_of(&cx, Opt::AboutKplayer), "kaiaum01");
    assert_eq!(s.value_of(&cx, Opt::AboutLicence), "GPL-2.0");
    // Footer A, L1/R1, B (no row has steps; L1/R1 walk the sections).
    let hints: Vec<_> = s.hints().iter().map(|h| h.0).collect();
    assert_eq!(
        hints,
        [
            archr_player::nav::Hint::A,
            archr_player::nav::Hint::L1R1,
            archr_player::nav::Hint::B
        ]
    );
    // The three values do nothing; Créditos opens S10j.
    for _ in 0..3 {
        assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
        assert!(matches!(s.input(Button::Right, &mut cx), Nav::Stay));
        assert!(cx.toast.is_none());
        s.input(Button::Down, &mut cx);
    }
    assert_eq!(s.focused(), Opt::Credits);
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S10j)
    ));
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
}

#[test]
fn about_reached_from_general() {
    let (mut cx, _dir) = cx();
    let mut stack = archr_player::screens::stack_on(ScreenId::S10a, &mut cx);
    let rows = archr_player::screens::options::GENERAL_ROWS;
    let at = rows
        .iter()
        .position(|o| *o == Opt::About)
        .expect("a Sobre row");
    // KPlayer's root had "Verificar atualizações" next to last: Sobre
    // takes its place, before Sair.
    assert_eq!(at, rows.len() - 2);
    assert_eq!(cx.t(Options::label(Opt::About)), "Sobre o Archer Player");
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Down);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S10i);
    for _ in 0..3 {
        press(&mut stack, &mut cx, Button::Down);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S10j);
    press(&mut stack, &mut cx, Button::B);
    assert_eq!(stack.top_id(), ScreenId::S10i);
    press(&mut stack, &mut cx, Button::B);
    assert_eq!(stack.top_id(), ScreenId::S10a);
}

#[test]
fn credits_page_scrolls_and_pages() {
    use archr_player::nav::Hint;
    use archr_player::screens::text_page::{Block, TextPage};
    let (mut cx, _dir) = cx();
    let mut p = TextPage::credits(&cx);
    assert_eq!(p.id(), ScreenId::S10j);
    assert_eq!(ScreenId::parse("s10j"), Some(ScreenId::S10j));
    assert_eq!(ScreenId::S10j.slug(), "s10j-creditos");
    assert!(archr_player::screens::REGISTERED.contains(&ScreenId::S10j));
    // The first page is the mock-up's: the heading, then six entries.
    let names = |p: &TextPage| -> Vec<String> {
        p.blocks()
            .iter()
            .filter_map(|b| match b {
                Block::Item { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        p.blocks()[0],
        Block::Heading(format!(
            "Archer Player {} · GPL-2.0",
            env!("CARGO_PKG_VERSION")
        ))
    );
    assert_eq!(
        names(&p),
        [
            "KPlayer, de kaiaum01 · GPL-2.0",
            "libmpv e FFmpeg · GPL e LGPL",
            "iptv-org",
            "Radio Browser",
            "Internet Archive",
            "Open-Meteo · CC BY 4.0",
        ]
    );
    assert_eq!(p.pages(), 2);
    let hints: Vec<_> = p.hints().iter().map(|h| h.0).collect();
    assert_eq!(hints, [Hint::LR, Hint::B]);
    // Pages: Right and Left, stopping at both ends.
    assert!(matches!(p.input(Button::Left, &mut cx), Nav::Stay));
    assert_eq!(p.page(), 0);
    p.input(Button::Right, &mut cx);
    assert_eq!(p.page(), 1);
    assert!(names(&p).iter().any(|n| n.contains("ipwho.is")));
    p.input(Button::Right, &mut cx);
    assert_eq!(p.page(), 1);
    // Scrolling: what does not fit scrolls a block at a time, no further
    // than the last block's bottom.
    p.fit(&[40; 6], 130);
    assert_eq!(p.scroll(), 0);
    let hints: Vec<_> = p.hints().iter().map(|h| h.0).collect();
    assert_eq!(hints, [Hint::LR, Hint::UD, Hint::B], "a long page says so");
    p.input(Button::Up, &mut cx);
    assert_eq!(p.scroll(), 0);
    for _ in 0..10 {
        p.input(Button::Down, &mut cx);
    }
    assert_eq!(p.scroll(), 3, "the last three blocks fill the room");
    p.input(Button::Up, &mut cx);
    assert_eq!(p.scroll(), 2);
    // A new page starts at its top; one that fits does not scroll.
    p.input(Button::Left, &mut cx);
    assert_eq!((p.page(), p.scroll()), (0, 0));
    p.fit(&[40; 7], 400);
    p.input(Button::Down, &mut cx);
    assert_eq!(p.scroll(), 0);
    // B and Y go back (`controls.js`, terms).
    assert!(matches!(p.input(Button::B, &mut cx), Nav::Pop));
    assert!(matches!(p.input(Button::Y, &mut cx), Nav::Pop));
}

#[test]
fn credits_file_names_every_source_with_its_licence() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/data/CREDITS"))
        .expect("data/CREDITS");
    for needed in [
        "KPlayer",
        "kaiaum01",
        "https://github.com/kaiaum01/KPlayer",
        "GPL-2.0-or-later",
        "mpv",
        "LGPL-3.0-or-later",
        "FFmpeg",
        "iptv-org",
        "Unlicense",
        "Radio Browser",
        "public domain",
        "Internet Archive",
        "Open-Meteo",
        "CC-BY-4.0",
        "Weather data by Open-Meteo.com",
        "https://creativecommons.org/licenses/by/4.0/",
        "ipwho.is",
        "ip-api.com",
        "epgshare01",
        "open-epg",
        "Inter",
        "Noto Sans CJK SC",
        "OFL-1.1",
        "Lucide",
        "ISC",
        // plan 5 (phase 6): news, scores, smart home
        "g1",
        "Agência Brasil",
        "Deutsche Welle",
        "NewsData.io",
        "ESPN",
        "API-Football",
        "Tuya",
        "Smart Life",
    ] {
        assert!(text.contains(needed), "CREDITS lacks {needed:?}");
    }
}

/// The owner on the console (2026-12-16): the sidebar's sections could not
/// be reached. L1/R1 walk them in the sidebar's order (wrapping), from any
/// section, with the focus back on the first row.
#[test]
fn l1_r1_walk_the_sidebar_sections() {
    let (mut cx, _dir) = cx();
    let mut s = Options::new(Section::General);
    assert_eq!(s.id(), ScreenId::S10a);
    let order = [
        ScreenId::S10b,
        ScreenId::S10c,
        ScreenId::S10d,
        ScreenId::S10e,
        ScreenId::S10f,
        ScreenId::S10h,
        ScreenId::S10i,
        ScreenId::S10a,
    ];
    for want in order {
        s.input(Button::Down, &mut cx);
        assert!(matches!(s.input(Button::R, &mut cx), Nav::Stay));
        assert_eq!(s.id(), want);
        assert_eq!(s.scroll_focus(), 0, "first row of {want:?}");
    }
    s.input(Button::L, &mut cx);
    assert_eq!(s.id(), ScreenId::S10i, "L1 wraps back");
}

/// Brilho shows the system's level from the start: the backlight at 129 of
/// 255 is archr-levels' 73 (its 2.2 gamma above 5 %), not the 80 kept in
/// settings.json, before `archr-levels brightness` answers (walk on the
/// .10, step 63: Opções and Diagnóstico disagreed).
#[test]
fn brightness_row_shows_the_systems_level_at_once() {
    let (mut cx, dir) = cx();
    let bl = dir.path().join("sys/class/backlight/backlight");
    std::fs::create_dir_all(&bl).unwrap();
    std::fs::write(bl.join("max_brightness"), "255\n").unwrap();
    std::fs::write(bl.join("brightness"), "129\n").unwrap();
    cx.settings.brightness = 80;
    let s = Options::asking(&mut cx, Section::General);
    assert_eq!(s.value_of(&cx, Opt::Brightness), "73%");
}
