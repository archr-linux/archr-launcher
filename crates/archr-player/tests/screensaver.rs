//! The screensaver (S17) and its options (S10h): when it starts (F065,
//! F166), what L1/R1, X, Y and the other keys do on it (F062-F064), the
//! Auto style (F062) and the way in from the options (F066).
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::prefs::{Prefs, SaverPrefs, PREFS_PATH};
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::screensaver::{
    auto_style, should_start, Idle, Screensaver, AFTER_CHOICES, AUTO_EVERY,
};
use archr_player::screens::{self, Open};
use archr_player::viz::{Style, BANDS};
use archr_player::weather::{Forecast, Hour, LocSource, Location, Now};
use archr_player_proto::{Command, Item, Kind, Snapshot};
use std::time::{Duration, Instant};

fn snap(kind: Kind, playing: bool) -> Snapshot {
    Snapshot {
        kind: Some(kind),
        playing,
        queue_len: 1,
        item: Some(Item {
            path: "/m/a/song.mp3".into(),
            title: Some("Song".into()),
            artist: Some("Artist".into()),
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        }),
        pos: 10.,
        dur: Some(200.),
        ..Snapshot::default()
    }
}

fn cx() -> (Cx, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    cx.root = Some(dir.path().to_path_buf());
    cx.now_playing = Some(snap(Kind::Music, true));
    (cx, dir)
}

/// The prefs as written on disk.
fn saved(cx: &Cx) -> Prefs {
    Prefs::load(&cx.at(PREFS_PATH))
}

fn saver(cx: &mut Cx) -> Screensaver {
    Screensaver::with_source(cx, None)
}

#[test]
fn starts_after_30_s_idle_with_music() {
    let p = SaverPrefs::default();
    // KPlayer's defaults: 30 s, Auto, clock and lyrics on.
    assert_eq!(p.after, Some(Duration::from_secs(30)));
    assert_eq!(p.style, None);
    assert!(p.clock && p.lyrics);
    assert_eq!(
        AFTER_CHOICES,
        [None, Some(30), Some(60), Some(120), Some(300)]
    );
    let music = snap(Kind::Music, true);
    assert!(!should_start(&p, Duration::from_secs(29), Some(&music)));
    assert!(should_start(&p, Duration::from_secs(30), Some(&music)));
    assert!(should_start(&p, Duration::from_secs(600), Some(&music)));
    let off = SaverPrefs { after: None, ..p };
    assert!(!should_start(&off, Duration::from_secs(600), Some(&music)));
}

#[test]
fn never_starts_when_paused_or_video() {
    let p = SaverPrefs::default();
    let long = Duration::from_secs(3600);
    assert!(
        !should_start(&p, long, Some(&snap(Kind::Music, false))),
        "paused"
    );
    assert!(
        !should_start(&p, long, Some(&snap(Kind::Video, true))),
        "video"
    );
    assert!(
        !should_start(&p, long, Some(&snap(Kind::Stream, true))),
        "IPTV"
    );
    assert!(!should_start(&p, long, None), "no daemon");
    let empty = Snapshot {
        item: None,
        ..snap(Kind::Music, true)
    };
    assert!(!should_start(&p, long, Some(&empty)), "nothing loaded");
}

#[test]
fn starts_with_radio() {
    let p = SaverPrefs::default();
    let radio = snap(Kind::Radio, true);
    assert!(should_start(&p, Duration::from_secs(30), Some(&radio)));
    assert!(!should_start(
        &p,
        Duration::from_secs(30),
        Some(&snap(Kind::Radio, false))
    ));
}

#[test]
fn any_key_resets_idle() {
    let (mut cx, _dir) = cx();
    let mut stack = screens::stack_on(ScreenId::S08a, &mut cx);
    let t0 = Instant::now();
    let mut idle = Idle::new(t0);
    assert!(!idle.due(&cx, &stack, t0 + Duration::from_secs(29)));
    assert!(idle.due(&cx, &stack, t0 + Duration::from_secs(30)));
    // The loop wakes up when it would be due, not before.
    assert_eq!(
        idle.wait(&cx, &stack, t0 + Duration::from_secs(10)),
        Some(Duration::from_secs(20))
    );
    idle.touch(t0 + Duration::from_secs(29));
    assert_eq!(
        idle.idle(t0 + Duration::from_secs(30)),
        Duration::from_secs(1)
    );
    assert!(!idle.due(&cx, &stack, t0 + Duration::from_secs(30)));
    assert!(idle.due(&cx, &stack, t0 + Duration::from_secs(59)));
    // Paused: it never comes, and the loop is not woken for it.
    cx.now_playing = Some(snap(Kind::Music, false));
    assert!(!idle.due(&cx, &stack, t0 + Duration::from_secs(600)));
    assert_eq!(idle.wait(&cx, &stack, t0), None);
    // Not over itself, nor over the video, nor with the screen off.
    cx.now_playing = Some(snap(Kind::Music, true));
    stack.apply(Nav::Push(ScreenId::S17), &mut cx, &mut |id, cx| {
        screens::build(id, cx)
    });
    assert_eq!(stack.top_id(), ScreenId::S17);
    assert!(!idle.due(&cx, &stack, t0 + Duration::from_secs(600)));
    assert_eq!(idle.wait(&cx, &stack, t0), None);
    stack.apply(Nav::Pop, &mut cx, &mut |id, cx| screens::build(id, cx));
    cx.tools.pocket_on(50);
    assert!(
        !idle.due(&cx, &stack, t0 + Duration::from_secs(600)),
        "pocket mode"
    );
}

#[test]
fn auto_changes_style_every_18_s() {
    assert_eq!(AUTO_EVERY, Duration::from_secs(18));
    assert_eq!(auto_style(Duration::ZERO), Style::ALL[0]);
    assert_eq!(auto_style(Duration::from_millis(17_999)), Style::ALL[0]);
    assert_eq!(auto_style(Duration::from_secs(18)), Style::ALL[1]);
    assert_eq!(auto_style(Duration::from_secs(18 * 10)), Style::ALL[10]);
    assert_eq!(
        auto_style(Duration::from_secs(18 * Style::ALL.len() as u64)),
        Style::ALL[0],
        "all of them, round"
    );
    let (mut cx, _dir) = cx();
    let s = saver(&mut cx);
    let opened = s.opened();
    assert_eq!(s.active(&cx, opened), Style::ALL[0]);
    assert_eq!(
        s.active(&cx, opened + Duration::from_secs(18)),
        Style::ALL[1]
    );
    assert_eq!(
        s.badge(&cx, opened + Duration::from_secs(18)),
        format!("2/{} · Alquimia", Style::ALL.len())
    );
    // A style chosen stays.
    cx.prefs.saver.style = Some(4);
    assert_eq!(
        s.active(&cx, opened + Duration::from_secs(40)),
        Style::Plenitude
    );
}

#[test]
fn l1r1_cycles_and_saves() {
    let (mut cx, _dir) = cx();
    let mut s = saver(&mut cx);
    assert!(matches!(s.input(Button::R, &mut cx), Nav::Stay));
    assert_eq!(cx.prefs.saver.style, Some(0), "Auto, then the first style");
    assert_eq!(saved(&cx).saver.style, Some(0), "saved");
    assert_eq!(s.active(&cx, Instant::now()), Style::Bars);
    s.input(Button::L, &mut cx);
    assert_eq!(cx.prefs.saver.style, None, "back to Auto");
    s.input(Button::L, &mut cx);
    assert_eq!(
        cx.prefs.saver.style,
        Some(Style::ALL.len() - 1),
        "and round"
    );
    assert_eq!(saved(&cx).saver.style, Some(Style::ALL.len() - 1));
    // Auto and the eleven: twelve steps come back.
    for _ in 0..=Style::ALL.len() {
        s.input(Button::R, &mut cx);
    }
    assert_eq!(cx.prefs.saver.style, Some(Style::ALL.len() - 1));
    assert!(cx.daemon.sent().is_empty(), "the track is not changed");
}

#[test]
fn x_and_y_toggle_overlays() {
    let (mut cx, _dir) = cx();
    let mut s = saver(&mut cx);
    assert!(
        s.lyrics_shown(&cx) && s.clock_shown(&cx),
        "KPlayer's defaults"
    );
    assert!(matches!(s.input(Button::X, &mut cx), Nav::Stay));
    assert!(!s.lyrics_shown(&cx) && s.clock_shown(&cx));
    assert!(!saved(&cx).saver.lyrics, "saved");
    assert!(matches!(s.input(Button::Y, &mut cx), Nav::Stay));
    assert!(!s.lyrics_shown(&cx) && !s.clock_shown(&cx));
    assert!(!saved(&cx).saver.clock);
    s.input(Button::X, &mut cx);
    s.input(Button::Y, &mut cx);
    assert!(s.lyrics_shown(&cx) && s.clock_shown(&cx));
    assert!(cx.daemon.sent().is_empty());
    // START pauses and stays.
    assert!(matches!(s.input(Button::Start, &mut cx), Nav::Stay));
    assert_eq!(cx.daemon.sent(), &[Command::Toggle]);
}

#[test]
fn other_key_leaves_to_previous_screen() {
    for b in [
        Button::A,
        Button::B,
        Button::Up,
        Button::Down,
        Button::Left,
        Button::Right,
        Button::Select,
    ] {
        let (mut cx, _dir) = cx();
        let mut build = |id, cx: &mut Cx| screens::build(id, cx);
        let mut stack = screens::stack_on(ScreenId::S10c, &mut cx);
        stack.apply(Nav::Push(ScreenId::S17), &mut cx, &mut build);
        assert_eq!(stack.top_id(), ScreenId::S17);
        assert!(stack.input(b, &mut cx, &mut build));
        assert_eq!(stack.top_id(), ScreenId::S10c, "{b:?} leaves");
        assert!(cx.daemon.sent().is_empty(), "{b:?} does nothing else");
    }
}

#[test]
fn s10h_rows_follow_the_mockup() {
    let (mut cx, _dir) = cx();
    let mut s = Options::new(Section::Screensaver);
    assert_eq!(s.id(), ScreenId::S10h);
    assert_eq!(
        s.rows(),
        &[
            Opt::SaverAfter,
            Opt::SaverStyle,
            Opt::SaverClock,
            Opt::SaverLyrics,
            Opt::SaverStart,
        ]
    );
    assert_eq!(s.value_of(&cx, Opt::SaverAfter), "30 s");
    assert_eq!(s.value_of(&cx, Opt::SaverStyle), "Automático");
    assert_eq!(s.toggle_of(&cx, Opt::SaverClock), Some(true));
    assert_eq!(s.toggle_of(&cx, Opt::SaverLyrics), Some(true));
    // Tempo para ativar steps through KPlayer's five, saved.
    s.input(Button::Right, &mut cx);
    assert_eq!(cx.prefs.saver.after, Some(Duration::from_secs(60)));
    assert_eq!(s.value_of(&cx, Opt::SaverAfter), "60 s");
    s.input(Button::Right, &mut cx);
    assert_eq!(s.value_of(&cx, Opt::SaverAfter), "2 min");
    s.input(Button::Right, &mut cx);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.value_of(&cx, Opt::SaverAfter), "Desativado");
    assert_eq!(saved(&cx).saver.after, None);
    s.input(Button::Left, &mut cx);
    assert_eq!(s.value_of(&cx, Opt::SaverAfter), "5 min");
    // Visualizador: Automático and the eleven names.
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.value_of(&cx, Opt::SaverStyle), "Barras e Ondas");
    s.input(Button::Left, &mut cx);
    s.input(Button::Left, &mut cx);
    assert_eq!(s.value_of(&cx, Opt::SaverStyle), "Galáxia Espiral");
    assert_eq!(saved(&cx).saver.style, Some(Style::ALL.len() - 1));
    // The two toggles.
    s.input(Button::Down, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.toggle_of(&cx, Opt::SaverClock), Some(false));
    s.input(Button::Down, &mut cx);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.toggle_of(&cx, Opt::SaverLyrics), Some(false));
    let file = saved(&cx).saver;
    assert!(!file.clock && !file.lyrics);
    // "Protetor de tela" of the music and radio options opens it in their
    // place (as "Configurações gerais" does).
    for section in [Section::Music, Section::Radio] {
        let mut o = Options::new(section);
        while o.focused() != Opt::Screensaver {
            o.input(Button::Down, &mut cx);
        }
        assert!(matches!(
            o.input(Button::A, &mut cx),
            Nav::Replace(ScreenId::S10h)
        ));
    }
}

#[test]
fn iniciar_agora_opens_s17() {
    let (mut cx, _dir) = cx();
    // Nothing needs to play (KPlayer's "Iniciar agora").
    cx.now_playing = None;
    let mut s = Options::new(Section::Screensaver);
    while s.focused() != Opt::SaverStart {
        s.input(Button::Down, &mut cx);
    }
    assert!(matches!(
        s.input(Button::A, &mut cx),
        Nav::Push(ScreenId::S17)
    ));
    assert!(
        matches!(s.input(Button::Right, &mut cx), Nav::Stay),
        "A only"
    );
    let saver = screens::build(ScreenId::S17, &mut cx);
    assert_eq!(saver.id(), ScreenId::S17);
    assert!(screens::REGISTERED.contains(&ScreenId::S17));
    assert!(screens::REGISTERED.contains(&ScreenId::S10h));
    assert_eq!(ScreenId::parse("s17-protetor"), Some(ScreenId::S17));
    assert_eq!(ScreenId::parse("s10h"), Some(ScreenId::S10h));
}

#[test]
fn weather_badge_hidden_without_location() {
    let (mut cx, _dir) = cx();
    let bh = Location {
        city: "Belo Horizonte".into(),
        lat: -19.92,
        lon: -43.94,
        tz: "America/Sao_Paulo".into(),
        source: LocSource::Manual,
    };
    let hour = |hour| Hour {
        hour,
        code: 2,
        temp_c: 27,
    };
    cx.forecast = Some(Forecast {
        place: bh.clone(),
        now: Now {
            temp_c: 27,
            code: 2,
            hi: 29,
            lo: 18,
            hours: [hour(15), hour(16), hour(17), hour(18)],
            at: std::time::SystemTime::now(),
        },
    });
    let s = saver(&mut cx);
    assert_eq!(s.weather(&cx), None, "no place saved: no badge");
    cx.weather.location = Some(bh);
    let w = s.weather(&cx).expect("the badge");
    assert_eq!(
        (w.temp.as_str(), w.city.as_str()),
        ("27°", "Belo Horizonte")
    );
    // The clock off hides it too.
    cx.prefs.saver.clock = false;
    assert_eq!(s.weather(&cx), None);
}

#[test]
fn capture_fixture_opens_on_plenitude() {
    // The mock-up's "7/10 · Aurora" is KPlayer's aurora curtains:
    // Plenitude, fifth of the eleven.
    let (mut cx, _dir) = cx();
    cx.pending = Some(Open::Bands(Box::new([0.5; BANDS])));
    let s = Screensaver::new(&mut cx);
    assert_eq!(
        s.badge(&cx, Instant::now()),
        format!("5/{} · Plenitude", Style::ALL.len())
    );
}
