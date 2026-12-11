//! Qualidade (owner, 2026-12-11): the dock's ninth action and its picker
//! (S09h live, S09i a film), Options › Vídeo's "Qualidade padrão" (S10b)
//! and the cap the app sends with each Load, against a daemon link that
//! records what it would send.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Screen, ScreenId};
use archr_player::quality::{self, Quality};
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::video::{Action, Pick, VideoScreen, DOCK};
use archr_player_proto::{Command, Item, Kind, Snapshot, Variant};

const R36S: &str = "gameconsole,soysauce\0gameconsole,r36s\0rockchip,rk3326\0";
const RG43V: &str = "anbernic,rg43v-pro\0rockchip,rk3562\0";

/// A context whose console is `compatible`, its files under a temporary
/// root.
fn cx_on(compatible: &str, w: u32, h: u32) -> (Cx, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let dt = dir.path().join("proc/device-tree");
    std::fs::create_dir_all(&dt).unwrap();
    std::fs::write(dt.join("compatible"), compatible).unwrap();
    let mut cx = Cx::fixture(w, h);
    cx.daemon = DaemonLink::recording();
    cx.root = Some(dir.path().to_path_buf());
    (cx, dir)
}

fn v(height: u32, bitrate: Option<u32>) -> Variant {
    Variant {
        height,
        bitrate,
        path: None,
    }
}

fn item(path: &str, title: &str) -> Item {
    Item {
        path: path.into(),
        title: Some(title.into()),
        artist: None,
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    }
}

/// NASA TV live as S09h shows it: four sizes, Automática playing 480p.
fn live(cx: &mut Cx) {
    cx.now_playing = Some(Snapshot {
        kind: Some(Kind::Stream),
        playing: true,
        item: Some(item("https://tv.example/nasa.m3u8", "NASA TV")),
        pos: 42.,
        dur: None,
        variants: vec![
            v(1080, Some(4_200_000)),
            v(720, Some(2_100_000)),
            v(480, Some(1_000_000)),
            v(360, None),
        ],
        variant: None,
        variant_now: Some(2),
        ..Snapshot::default()
    });
}

/// Moves the dock's focus to `action`.
fn to_dock(s: &mut VideoScreen, cx: &mut Cx, action: Action) {
    s.input(Button::Down, cx);
    for _ in 0..DOCK.len() {
        if DOCK[s.dock_focus()] == action {
            return;
        }
        s.input(Button::Right, cx);
    }
    panic!("{action:?} not reached");
}

#[test]
fn the_default_follows_the_chip() {
    // The R36S family decodes H.264 in software: 480p keeps 30 fps.
    assert_eq!(quality::device_default(R36S), Quality::Max480);
    assert_eq!(quality::device_default(RG43V), Quality::Auto);
    assert_eq!(quality::device_default(""), Quality::Auto);
    // Automática: no taller than the screen; the others their number.
    assert_eq!(quality::max_height(Quality::Auto, 480), 480);
    assert_eq!(quality::max_height(Quality::Auto, 768), 768);
    assert_eq!(quality::max_height(Quality::Max720, 480), 720);
    assert_eq!(quality::max_height(Quality::Max480, 768), 480);
}

#[test]
fn load_carries_the_cap() {
    let (mut cx, _dir) = cx_on(R36S, 640, 480);
    assert!(archr_player::screens::load(
        &mut cx,
        Kind::Stream,
        vec![item("https://tv.example/a.m3u8", "A")],
        0
    ));
    match cx.daemon.sent().last() {
        Some(Command::Load { max_height, .. }) => assert_eq!(*max_height, Some(480)),
        c => panic!("{c:?}"),
    }
    // The RK3562's 1024x768 on Automática: the screen's height.
    let (mut cx, _dir) = cx_on(RG43V, 1024, 768);
    archr_player::screens::load(&mut cx, Kind::Video, vec![item("/v/a.mkv", "A")], 0);
    match cx.daemon.sent().last() {
        Some(Command::Load { max_height, .. }) => assert_eq!(*max_height, Some(768)),
        c => panic!("{c:?}"),
    }
    // The user's choice wins over the chip's.
    cx.prefs.quality = Some(Quality::Max480);
    archr_player::screens::load(&mut cx, Kind::Video, vec![item("/v/a.mkv", "A")], 0);
    match cx.daemon.sent().last() {
        Some(Command::Load { max_height, .. }) => assert_eq!(*max_height, Some(480)),
        c => panic!("{c:?}"),
    }
}

#[test]
fn dock_has_quality_after_subtitles() {
    assert_eq!(DOCK.len(), 9);
    let at = DOCK.iter().position(|a| *a == Action::Quality).unwrap();
    assert_eq!(DOCK[at - 1], Action::Subtitles);
    assert_eq!(DOCK[at + 1], Action::Brightness);
}

#[test]
fn one_size_greys_quality_and_the_focus_skips_it() {
    let (mut cx, _dir) = cx_on(R36S, 640, 480);
    live(&mut cx);
    cx.now_playing.as_mut().unwrap().variants.clear();
    let mut s = VideoScreen::new(&mut cx, ScreenId::S09f);
    assert!(!s.quality_available());
    to_dock(&mut s, &mut cx, Action::Subtitles);
    s.input(Button::Right, &mut cx);
    assert_eq!(DOCK[s.dock_focus()], Action::Brightness, "skipped");
    s.input(Button::Left, &mut cx);
    assert_eq!(DOCK[s.dock_focus()], Action::Subtitles, "skipped back");
    // With sizes it is a stop like the others.
    live(&mut cx);
    s.playback(&cx);
    assert!(s.quality_available());
    s.input(Button::Right, &mut cx);
    assert_eq!(DOCK[s.dock_focus()], Action::Quality);
}

#[test]
fn s09h_lists_automatic_then_the_sizes() {
    let (mut cx, _dir) = cx_on(R36S, 640, 480);
    live(&mut cx);
    let mut s = VideoScreen::new(&mut cx, ScreenId::S09f);
    to_dock(&mut s, &mut cx, Action::Quality);
    s.input(Button::A, &mut cx);
    assert_eq!(s.pick(), Some(Pick::Quality));
    assert_eq!(s.id(), ScreenId::S09h, "live");
    assert_eq!(
        s.pop_items(),
        [
            "Automática",
            "1080p · 4,2 Mb/s",
            "720p · 2,1 Mb/s",
            "480p · 1,0 Mb/s",
            "360p"
        ]
    );
    // The check on what is set, "agora 480p" beside Automática.
    assert_eq!(s.pop_selected(), 0);
    assert_eq!(s.pop_focus(), 0);
    assert_eq!(s.pop_note(), "agora 480p");
    s.input(Button::Down, &mut cx);
    let sent = cx.daemon.sent().len();
    s.input(Button::Down, &mut cx);
    assert_eq!(cx.daemon.sent().len(), sent, "moving applies nothing");
    s.input(Button::A, &mut cx);
    assert_eq!(
        cx.daemon.sent().last(),
        Some(&Command::SetVariant { variant: Some(1) })
    );
    assert_eq!(s.pick(), None, "A applies and closes");
    // The daemon says 1080p plays, picked by hand: the check moves there
    // and Automática says nothing.
    if let Some(snap) = cx.now_playing.as_mut() {
        snap.variant = Some(0);
        snap.variant_now = Some(0);
    }
    s.playback(&cx);
    s.input(Button::A, &mut cx);
    assert_eq!(s.pick(), Some(Pick::Quality));
    assert_eq!((s.pop_selected(), s.pop_focus()), (1, 1));
    assert_eq!(s.pop_note(), "");
    // Automática again.
    s.input(Button::Up, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(
        cx.daemon.sent().last(),
        Some(&Command::SetVariant { variant: None })
    );
}

#[test]
fn s09i_a_film_picked_by_hand() {
    let (mut cx, _dir) = cx_on(R36S, 640, 480);
    cx.now_playing = Some(Snapshot {
        kind: Some(Kind::Video),
        playing: true,
        item: Some(item("https://archive.example/metropolis.mp4", "Metropolis")),
        pos: 1060.,
        dur: Some(8880.),
        variants: vec![
            v(1080, Some(3_800_000)),
            v(720, Some(1_900_000)),
            v(480, Some(900_000)),
        ],
        variant: Some(2),
        variant_now: Some(2),
        ..Snapshot::default()
    });
    let mut s = VideoScreen::new(&mut cx, ScreenId::S09i);
    assert_eq!(s.id(), ScreenId::S09i);
    assert_eq!(s.pop_selected(), 3);
    assert_eq!(s.pop_focus(), 3);
    // A size chosen by hand: Automática says nothing of what plays.
    assert_eq!(s.pop_note(), "");
    assert_eq!(s.pop_items()[3], "480p · 0,9 Mb/s");
    s.input(Button::B, &mut cx);
    assert_eq!(s.pick(), None);
}

#[test]
fn s10b_has_the_default_quality_saved() {
    let (mut cx, _dir) = cx_on(R36S, 640, 480);
    let mut s = Options::new(Section::Video);
    let labels: Vec<String> = s.rows().iter().map(|o| cx.t(Options::label(*o))).collect();
    // media.js, s10b-opcoes-video-qualidade.
    assert_eq!(
        labels,
        [
            "Velocidade",
            "Formato da imagem",
            "Qualidade padrão",
            "Faixa de áudio",
            "Legendas",
            "Brilho da tela",
            "Travar controles",
            "Repetição",
            "Retomar mídia",
            "Timer de sono",
            "Configurações gerais",
        ]
    );
    assert_eq!(s.value_of(&cx, Opt::Quality), "Até 480p", "the R36S's");
    for _ in 0..2 {
        s.input(Button::Down, &mut cx);
    }
    assert_eq!(s.focused(), Opt::Quality);
    s.input(Button::Right, &mut cx);
    assert_eq!(s.value_of(&cx, Opt::Quality), "Automática");
    s.input(Button::Right, &mut cx);
    assert_eq!(s.value_of(&cx, Opt::Quality), "Até 720p");
    s.input(Button::Left, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(cx.prefs.quality, Some(Quality::Max720));
    let saved = archr_player::prefs::Prefs::load(&cx.at(archr_player::prefs::PREFS_PATH));
    assert_eq!(saved.quality, Some(Quality::Max720));
    // The RK3562 starts on Automática.
    let (cx, _dir) = cx_on(RG43V, 1024, 768);
    assert_eq!(
        Options::new(Section::Video).value_of(&cx, Opt::Quality),
        "Automática"
    );
}

#[test]
fn a_size_mpv_could_not_name_shows_its_bitrate() {
    // DW on .14, one opening in four: most sizes unknown at the start.
    let (cx, _dir) = cx_on(R36S, 640, 480);
    let (text, dim) = archr_player::screens::video::variant_name(&cx, &v(0, Some(4_061_313)));
    assert_eq!(text, "4,1 Mb/s");
    assert_eq!(dim, None);
    let (text, dim) = archr_player::screens::video::variant_name(&cx, &v(720, None));
    assert_eq!((text.as_str(), dim), ("720p", None));
}
