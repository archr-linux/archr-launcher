//! The video player (S09a-S09g) driven with buttons against a daemon link
//! that records what it would send, its controls layer against a sink that
//! counts what it is handed, and the screens over a video.
use archr_player::app::{follow_daemon, Cx, Frame};
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Hint, Nav, Screen, ScreenId, Stack, Trigger};
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::video::{scrims, Action, Pick, VideoScreen, DOCK, HIDE_AFTER};
use archr_player::video::{ControlsFrame, ControlsSink, Layer};
use archr_player_proto::{
    Aspect, Command, Event, Item, Kind, Snapshot, Track, TrackInfo, VideoInfo,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn video_item(path: &str) -> Item {
    Item {
        path: path.into(),
        title: Some("Trilha Serra do Cipó".into()),
        artist: None,
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    }
}

fn snapshot(kind: Kind, pos: f64, dur: Option<f64>, playing: bool) -> Snapshot {
    Snapshot {
        kind: Some(kind),
        playing,
        queue_len: 3,
        item: Some(video_item("/storage/roms/videos/Trilha.mkv")),
        pos,
        dur,
        video: Some(VideoInfo {
            codec: "h264".into(),
            w: 1280,
            h: 720,
        }),
        tracks: vec![
            track(Track::Audio, 1, Some("por"), None, Some(2), true),
            track(Track::Audio, 2, Some("por"), None, Some(6), false),
            track(Track::Audio, 3, None, Some("Comentário"), Some(2), false),
            track(Track::Sub, 1, Some("por"), None, None, true),
            track(Track::Sub, 2, Some("eng"), None, None, false),
        ],
        ..Snapshot::default()
    }
}

fn track(
    t: Track,
    id: i64,
    lang: Option<&str>,
    title: Option<&str>,
    channels: Option<u8>,
    selected: bool,
) -> TrackInfo {
    TrackInfo {
        track: t,
        id,
        title: title.map(Into::into),
        lang: lang.map(Into::into),
        channels,
        selected,
    }
}

/// A context playing a 35 min video at 12:08, paused or not.
fn cx_video(playing: bool) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    cx.now_playing = Some(snapshot(Kind::Video, 728., Some(2139.), playing));
    cx
}

fn video(cx: &mut Cx) -> VideoScreen {
    VideoScreen::new(cx, ScreenId::S09a)
}

fn last(cx: &Cx) -> Option<Command> {
    cx.daemon.sent().last().cloned()
}

/// Moves the dock's focus to `action` (Down to the dock, then Right).
fn to_dock(s: &mut VideoScreen, cx: &mut Cx, action: Action) {
    s.input(Button::Down, cx);
    for _ in 0..DOCK.len() {
        if DOCK[s.dock_focus()] == action {
            return;
        }
        s.input(Button::Right, cx);
    }
    panic!("{action:?} is not in the dock");
}

/// A screen under the video (the library the video was opened from).
struct Origin;
impl Screen for Origin {
    fn id(&self) -> ScreenId {
        ScreenId::S07b
    }
    fn input(&mut self, _b: Button, _cx: &mut Cx) -> Nav {
        Nav::Stay
    }
    fn draw(&mut self, _f: &mut Frame, _cx: &Cx) -> Result<(), String> {
        Ok(())
    }
    fn hints(&self) -> &'static [(Hint, &'static str)] {
        &[]
    }
    fn dirty(&self) -> bool {
        false
    }
}

fn build(id: ScreenId, cx: &mut Cx) -> Box<dyn Screen> {
    archr_player::screens::build(id, cx)
}

/// The library with the video opened over it.
fn stack_with_video(cx: &mut Cx) -> Stack {
    let mut stack = Stack::new(Box::new(Origin));
    assert!(stack.apply(Nav::Push(ScreenId::S09a), cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S09a);
    stack
}

#[test]
fn b_stops_and_returns_to_origin() {
    let mut cx = cx_video(true);
    let mut stack = stack_with_video(&mut cx);
    assert!(stack.over_video());
    assert!(stack.input(Button::B, &mut cx, &mut build));
    assert_eq!(last(&cx), Some(Command::Stop));
    assert_eq!(stack.top_id(), ScreenId::S07b);
    assert!(!stack.over_video());
    // B closes an open picker first; the video plays on.
    let mut stack = stack_with_video(&mut cx);
    let sent = cx.daemon.sent().len();
    assert!(stack.input(Button::Down, &mut cx, &mut build));
    assert!(stack.input(Button::Right, &mut cx, &mut build));
    assert!(stack.input(Button::A, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S09c);
    assert!(stack.input(Button::B, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S09a);
    assert_eq!(
        cx.daemon.sent().len(),
        sent,
        "closing the picker sends nothing"
    );
}

#[test]
fn left_right_10_s_l2_r2_30_s() {
    let mut cx = cx_video(true);
    let mut s = video(&mut cx);
    let seek = |secs: f64| {
        Some(Command::Seek {
            secs,
            relative: true,
        })
    };
    s.input(Button::Left, &mut cx);
    assert_eq!(last(&cx), seek(-10.));
    s.input(Button::Right, &mut cx);
    assert_eq!(last(&cx), seek(10.));
    s.trigger(Trigger::L2, &mut cx);
    assert_eq!(last(&cx), seek(-30.));
    s.trigger(Trigger::R2, &mut cx);
    assert_eq!(last(&cx), seek(30.));
    // F075: with a toast.
    let toast = cx
        .toast
        .as_ref()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    assert!(toast.contains("30"), "{toast:?}");
    // L1/R1: the previous and next media (F078).
    s.input(Button::L, &mut cx);
    assert_eq!(last(&cx), Some(Command::Prev));
    s.input(Button::R, &mut cx);
    assert_eq!(last(&cx), Some(Command::Next));
    // START pauses.
    s.input(Button::Start, &mut cx);
    assert_eq!(last(&cx), Some(Command::Toggle));
}

#[test]
fn dock_has_nine_actions_in_order() {
    // `media.js` videoScreen: pause, gauge, ratio, languages, captions,
    // hd (Qualidade, 2026-12-11), sun-dim, repeat-2, lock (KPlayer's
    // dock, F014).
    assert_eq!(
        DOCK,
        [
            Action::Play,
            Action::Speed,
            Action::Aspect,
            Action::Audio,
            Action::Subtitles,
            Action::Quality,
            Action::Brightness,
            Action::AbLoop,
            Action::Lock,
        ]
    );
    let mut cx = cx_video(true);
    let mut s = video(&mut cx);
    assert_eq!(s.dock_focus(), 0);
    // On the progress line Left/Right seek; Down goes to the dock, where
    // they move along it (wrapping).
    s.input(Button::Down, &mut cx);
    let sent = cx.daemon.sent().len();
    // A local file has one size: Qualidade is greyed and passed over.
    let usable: Vec<usize> = (0..DOCK.len())
        .filter(|i| DOCK[*i] != Action::Quality)
        .collect();
    for n in 1..=usable.len() {
        s.input(Button::Right, &mut cx);
        assert_eq!(s.dock_focus(), usable[n % usable.len()]);
    }
    s.input(Button::Left, &mut cx);
    assert_eq!(s.dock_focus(), DOCK.len() - 1);
    assert_eq!(cx.daemon.sent().len(), sent, "moving sends nothing");
    // A runs the first action: pause.
    s.input(Button::Right, &mut cx);
    s.input(Button::A, &mut cx);
    assert_eq!(last(&cx), Some(Command::Toggle));
    // A-B loop: three presses, three commands, the dock lit while on.
    to_dock(&mut s, &mut cx, Action::AbLoop);
    s.input(Button::A, &mut cx);
    assert_eq!(last(&cx), Some(Command::AbLoop));
    s.input(Button::A, &mut cx);
    assert!(s.ab_loop_on());
    s.input(Button::A, &mut cx);
    assert!(!s.ab_loop_on());
    assert_eq!(
        cx.daemon
            .sent()
            .iter()
            .filter(|c| **c == Command::AbLoop)
            .count(),
        3
    );
    // Brightness: +20 %, wrapping from 100 to 20 (F074).
    to_dock(&mut s, &mut cx, Action::Brightness);
    s.input(Button::A, &mut cx);
    let ran = cx.tools.ran().to_vec();
    assert!(
        ran.iter()
            .any(|c| c.len() == 3 && c[0] == "archr-levels" && c[1] == "brightness"),
        "{ran:?}"
    );
}

#[test]
fn speed_picker_quarter_steps() {
    let mut cx = cx_video(true);
    let dir = tempfile::tempdir().unwrap();
    cx.root = Some(dir.path().to_path_buf());
    let mut s = video(&mut cx);
    to_dock(&mut s, &mut cx, Action::Speed);
    s.input(Button::A, &mut cx);
    assert_eq!(s.id(), ScreenId::S09c);
    assert_eq!(s.pick(), Some(Pick::Speed));
    assert_eq!(
        s.pop_items(),
        ["0,50×", "0,75×", "1,00×", "1,25×", "1,50×", "1,75×", "2,00×"]
    );
    // Opens on what is set (1,00×), the check on it.
    assert_eq!(s.pop_selected(), 2);
    assert_eq!(s.pop_focus(), 2);
    s.input(Button::Down, &mut cx);
    assert!(
        !cx.daemon
            .sent()
            .iter()
            .any(|c| matches!(c, Command::SetSpeed { .. })),
        "moving applies nothing"
    );
    s.input(Button::A, &mut cx);
    assert_eq!(last(&cx), Some(Command::SetSpeed { speed: 1.25 }));
    assert_eq!(cx.settings.speed, 1.25, "kept (F047)");
    assert_eq!(s.id(), ScreenId::S09a, "A applies and closes");
}

#[test]
fn aspect_cycles_three() {
    let mut cx = cx_video(true);
    let dir = tempfile::tempdir().unwrap();
    cx.root = Some(dir.path().to_path_buf());
    let mut s = video(&mut cx);
    let mut seen = Vec::new();
    for _ in 0..3 {
        to_dock(&mut s, &mut cx, Action::Aspect);
        s.input(Button::A, &mut cx);
        assert_eq!(s.id(), ScreenId::S09b);
        assert_eq!(s.pop_items(), ["Original", "Preencher", "Esticar"]);
        s.input(Button::Down, &mut cx);
        s.input(Button::A, &mut cx);
        match last(&cx) {
            Some(Command::SetAspect { aspect }) => seen.push(aspect),
            other => panic!("{other:?}"),
        }
    }
    // F068: original, fill (crop), stretch, and back.
    assert_eq!(seen, [Aspect::Fill, Aspect::Stretch, Aspect::Original]);
    assert_eq!(cx.settings.aspect, Aspect::Original);
}

#[test]
fn lock_ignores_all_but_x_and_select() {
    let mut cx = cx_video(true);
    let mut s = video(&mut cx);
    for unlock in [Button::X, Button::Select] {
        to_dock(&mut s, &mut cx, Action::Lock);
        s.input(Button::A, &mut cx);
        assert_eq!(s.id(), ScreenId::S09g);
        assert!(cx.settings.locked);
        let sent = cx.daemon.sent().len();
        for b in [
            Button::A,
            Button::B,
            Button::Y,
            Button::Up,
            Button::Down,
            Button::Left,
            Button::Right,
            Button::L,
            Button::R,
            Button::Start,
        ] {
            assert!(matches!(s.input(b, &mut cx), Nav::Stay), "{b:?}");
            assert_eq!(s.id(), ScreenId::S09g, "{b:?} unlocked");
        }
        assert!(matches!(s.trigger(Trigger::R2, &mut cx), Nav::Stay));
        assert_eq!(
            cx.daemon.sent().len(),
            sent,
            "a locked player sends nothing"
        );
        assert!(matches!(s.input(unlock, &mut cx), Nav::Stay));
        assert_eq!(s.id(), ScreenId::S09a, "{unlock:?} unlocks");
        assert!(!cx.settings.locked);
    }
}

#[test]
fn controls_hide_after_3_s_unless_paused() {
    assert_eq!(HIDE_AFTER, Duration::from_secs(3));
    let mut cx = cx_video(true);
    let mut s = video(&mut cx);
    // After the screen is made: its own clock started then (a busy test
    // run took over 100 ms to make it).
    let now = Instant::now();
    assert_eq!(s.layer(&cx, now), Some(true), "shown when it opens");
    assert!(s.wake_at().is_some(), "the loop wakes to hide them");
    let later = now + HIDE_AFTER + Duration::from_millis(100);
    assert_eq!(s.layer(&cx, later), Some(false));
    // X shows them again, X hides them.
    s.input(Button::X, &mut cx);
    assert_eq!(s.layer(&cx, Instant::now()), Some(true));
    s.input(Button::X, &mut cx);
    assert_eq!(s.layer(&cx, Instant::now()), Some(false));
    // Paused: pinned.
    let mut cx = cx_video(false);
    let mut s = video(&mut cx);
    s.playback(&cx);
    assert_eq!(
        s.layer(&cx, Instant::now() + Duration::from_secs(60)),
        Some(true)
    );
    // A picker keeps them up too.
    let mut cx = cx_video(true);
    let mut s = video(&mut cx);
    to_dock(&mut s, &mut cx, Action::Speed);
    s.input(Button::A, &mut cx);
    assert_eq!(
        s.layer(&cx, Instant::now() + Duration::from_secs(60)),
        Some(true)
    );
    // Any other screen is not a video screen.
    let mut o = Options::new(Section::Video);
    assert_eq!(o.layer(&cx, Instant::now()), None);
}

/// Counts what the layer is handed.
#[derive(Clone, Default)]
struct Counting {
    shows: Rc<Cell<usize>>,
    hides: Rc<Cell<usize>>,
}
impl ControlsSink for Counting {
    fn show(&mut self, f: &ControlsFrame) -> Result<(), String> {
        assert_eq!(f.bgra.len(), (f.stride * f.h) as usize);
        self.shows.set(self.shows.get() + 1);
        Ok(())
    }
    fn hide(&mut self) {
        self.hides.set(self.hides.get() + 1);
    }
}

/// One turn of the app's loop for the video screen: its timers, then the
/// layer (drawing marks it drawn).
fn turn(layer: &mut Layer, s: &mut VideoScreen, cx: &Cx, now: Instant) {
    let visible = s.layer(cx, now).unwrap();
    let dirty = s.dirty();
    layer
        .update(visible, dirty, |px| {
            s.drawn(now);
            px.clear();
            px.resize(8 * 4 * 2, 0);
            Ok((8, 2))
        })
        .unwrap();
}

#[test]
fn controls_not_resent_when_unchanged() {
    let counting = Counting::default();
    let mut layer = Layer::new(Box::new(counting.clone()));
    let now = Instant::now();
    let mut cx = cx_video(true);
    let mut s = video(&mut cx);
    turn(&mut layer, &mut s, &cx, now);
    assert_eq!(counting.shows.get(), 1);
    // The same state again, and the position inside the same second.
    for ms in [100, 300, 600] {
        let mut snap = cx.now_playing.clone().unwrap();
        snap.pos = 728. + ms as f64 / 1000.;
        cx.now_playing = Some(snap);
        s.playback(&cx);
        turn(&mut layer, &mut s, &cx, now + Duration::from_millis(ms));
    }
    assert_eq!(counting.shows.get(), 1, "nothing changed on screen");
    // The next second is drawn once.
    let mut snap = cx.now_playing.clone().unwrap();
    snap.pos = 729.2;
    cx.now_playing = Some(snap);
    s.playback(&cx);
    turn(&mut layer, &mut s, &cx, now + Duration::from_millis(1200));
    turn(&mut layer, &mut s, &cx, now + Duration::from_millis(1300));
    assert_eq!(counting.shows.get(), 2);
    // Hidden after 3 s: handed nothing, however the position moves.
    let hidden = now + Duration::from_millis(4300);
    turn(&mut layer, &mut s, &cx, hidden);
    assert_eq!(counting.hides.get(), 1);
    assert!(!layer.shown());
    for n in 1..5 {
        let mut snap = cx.now_playing.clone().unwrap();
        snap.pos = 733. + n as f64;
        cx.now_playing = Some(snap);
        s.playback(&cx);
        turn(&mut layer, &mut s, &cx, hidden + Duration::from_secs(n));
    }
    assert_eq!(counting.shows.get(), 2);
    assert_eq!(counting.hides.get(), 1, "hidden once");
    assert!(s.wake_at().is_none(), "nothing to wake for while hidden");
}

#[test]
fn resume_offered_from_history() {
    // F077: a video watched before starts where it stopped, and says so.
    let dir = tempfile::tempdir().unwrap();
    let videos = dir.path().join("storage/roms/videos");
    std::fs::create_dir_all(&videos).unwrap();
    let file = videos.join("Trilha.mkv");
    std::fs::write(&file, b"x").unwrap();
    let resume = dir.path().join("storage/.config/arch-player/resume.json");
    std::fs::create_dir_all(resume.parent().unwrap()).unwrap();
    let json = serde_json::json!({ "videos": [{ "path": file, "pos": 728.0 }] });
    std::fs::write(&resume, json.to_string()).unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    cx.root = Some(dir.path().to_path_buf());
    let item = video_item(&file.to_string_lossy());
    assert!(archr_player::screens::load(
        &mut cx,
        Kind::Video,
        vec![item.clone()],
        0
    ));
    match last(&cx) {
        Some(Command::Load { kind, at, .. }) => {
            assert_eq!(kind, Kind::Video);
            assert_eq!(at, Some(728.0));
        }
        other => panic!("{other:?}"),
    }
    let toast = cx
        .toast
        .as_ref()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    assert!(toast.contains("12:08"), "{toast:?}");
    // A video never watched starts at 0, quietly; music never asks.
    let mut cx2 = Cx::fixture(640, 480);
    cx2.daemon = DaemonLink::recording();
    cx2.root = Some(dir.path().to_path_buf());
    let other = video_item(&videos.join("Outro.mkv").to_string_lossy());
    assert!(archr_player::screens::load(
        &mut cx2,
        Kind::Video,
        vec![other],
        0
    ));
    assert!(matches!(last(&cx2), Some(Command::Load { at: None, .. })));
    assert!(cx2.toast.is_none());
}

#[test]
fn live_shows_no_duration() {
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    let mut snap = snapshot(Kind::Stream, 42., None, true);
    snap.tracks.clear();
    cx.now_playing = Some(snap);
    let mut s = VideoScreen::new(&mut cx, ScreenId::S09a);
    assert!(s.live());
    assert_eq!(s.id(), ScreenId::S09f);
    let (elapsed, left) = s.times();
    assert!(
        elapsed.is_empty() && left.is_empty(),
        "{elapsed:?} {left:?}"
    );
    assert!(s.hints().iter().any(|(h, _)| *h == Hint::L1R1));
    // Nothing to seek in; L1/R1 change the item.
    s.input(Button::Right, &mut cx);
    s.trigger(Trigger::R2, &mut cx);
    assert!(cx.daemon.sent().is_empty(), "{:?}", cx.daemon.sent());
    s.input(Button::R, &mut cx);
    assert_eq!(last(&cx), Some(Command::Next));
    // A file whose length mpv has not said yet is not live.
    let mut cx = cx_video(true);
    let mut snap = cx.now_playing.clone().unwrap();
    snap.dur = None;
    cx.now_playing = Some(snap);
    let s = VideoScreen::new(&mut cx, ScreenId::S09a);
    assert!(!s.live());
    assert_eq!(s.id(), ScreenId::S09a);
}

#[test]
fn playback_error_toasts_and_returns() {
    // F080: the file would not play and nothing else is queued: a toast,
    // and the screen the video was opened from.
    let mut cx = cx_video(true);
    let mut stack = stack_with_video(&mut cx);
    cx.daemon.feed(Event::Error {
        message: "/storage/roms/videos/Trilha.mkv: no such file".into(),
    });
    cx.daemon.feed(Event::Ended);
    follow_daemon(&mut stack, &mut cx);
    assert_eq!(stack.top_id(), ScreenId::S07b);
    let toast = cx
        .toast
        .as_ref()
        .map(|t| t.text.clone())
        .unwrap_or_default();
    assert_eq!(toast, cx.t("player.video.failed"));
    // One bad file in a queue that goes on: the toast, the video stays.
    let mut cx = cx_video(true);
    let mut stack = stack_with_video(&mut cx);
    cx.daemon.feed(Event::Error {
        message: "/storage/roms/videos/Bad.mkv: invalid data".into(),
    });
    follow_daemon(&mut stack, &mut cx);
    assert_eq!(stack.top_id(), ScreenId::S09a);
    assert!(cx.toast.is_some());
    // The queue over with Options on top: back past the video too.
    let mut cx = cx_video(true);
    let mut stack = stack_with_video(&mut cx);
    assert!(stack.input(Button::Y, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S10b);
    assert!(stack.over_video());
    cx.daemon.feed(Event::Ended);
    follow_daemon(&mut stack, &mut cx);
    assert_eq!(stack.top_id(), ScreenId::S07b);
}

#[test]
fn blank_screen_mode_any_key_wakes() {
    // Over a video every screen is drawn on the layer above mpv's window:
    // Options (Y) cover the video instead of hiding under it.
    let mut cx = cx_video(true);
    let mut stack = stack_with_video(&mut cx);
    assert!(stack.input(Button::Y, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S10b);
    assert!(stack.over_video(), "Options over the video go to the layer");
    assert_eq!(stack.top().layer(&cx, Instant::now()), None);
    // F079: "Apagar tela" is a Music option (KPlayer's id 87 is not in the
    // Video section); any key brings the screen back and does nothing else.
    let mut o = Options::new(Section::Music);
    for _ in 0..o.rows().len() {
        if o.focused() == Opt::Pocket {
            break;
        }
        o.input(Button::Down, &mut cx);
    }
    let before = cx.daemon.sent().len();
    o.input(Button::A, &mut cx);
    assert!(o.pocket());
    // The daemon is armed: if the app dies now, it sets the level back.
    assert!(
        matches!(
            cx.daemon.sent()[before..],
            [Command::Pocket { level: Some(_) }]
        ),
        "{:?}",
        &cx.daemon.sent()[before..]
    );
    let before = cx.daemon.sent().len();
    assert!(matches!(o.input(Button::Start, &mut cx), Nav::Stay));
    assert!(!o.pocket(), "any key wakes");
    assert_eq!(
        cx.daemon.sent()[before..],
        [Command::Pocket { level: None }],
        "and does nothing else (the daemon disarmed)"
    );
    // The video's options name the tracks now (S10b; S09d, S09e).
    let v = Options::new(Section::Video);
    assert_eq!(v.value_of(&cx, Opt::AudioTrack), "Português · Estéreo");
    assert_eq!(v.value_of(&cx, Opt::Subtitles), "Português");
}

/// On a console with the session up: a layer surface shown over whatever
/// is on screen and taken away (`overlay = layer`, spike-video.md).
#[test]
#[ignore]
fn layer_sink_shows_and_hides() {
    use archr_player::video::LayerSink;
    let mut sink = LayerSink::connect().expect("wlr-layer-shell");
    let (w, h) = (640u32, 480u32);
    // A half-transparent band at the bottom, premultiplied BGRA.
    let mut px = vec![0u8; (w * h * 4) as usize];
    for row in (h - 100)..h {
        for x in 0..w {
            let i = ((row * w + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[0, 0, 0x80, 0x80]);
        }
    }
    let frame = ControlsFrame {
        w,
        h,
        stride: w * 4,
        bgra: &px,
        y: 0,
    };
    for _ in 0..3 {
        sink.show(&frame).unwrap();
        std::thread::sleep(Duration::from_millis(500));
    }
    sink.hide();
    std::thread::sleep(Duration::from_millis(300));
    sink.show(&frame).unwrap();
    sink.hide();
}

/// The alpha of a band of (y, alpha) stops at `y`, linear between stops.
fn alpha_at(stops: &[(f32, u8)], y: f32) -> f32 {
    for w in stops.windows(2) {
        let ((y0, a0), (y1, a1)) = (w[0], w[1]);
        if (y0..=y1).contains(&y) && y1 > y0 {
            return a0 as f32 + (a1 as f32 - a0 as f32) * (y - y0) / (y1 - y0);
        }
    }
    0.
}

#[test]
fn scrims_hold_their_strength_behind_the_controls() {
    // 640x480, as on .10 where the bands were faint over a bright picture
    // (a 16:9 video lands between black bars, under the bands' weak half).
    let [top, bottom] = scrims(480., 120., 200.);
    // `.vtop`/`.vbot`'s extents and end alphas.
    assert_eq!((top[0], top[top.len() - 1]), ((0., 0xCC), (120., 0)));
    assert_eq!(
        (bottom[0], bottom[bottom.len() - 1]),
        ((280., 0), (480., 0xE6))
    );
    // Full strength over the title (top 60 px) and behind the dock and the
    // footer (bottom 100 px), not a straight ramp through them.
    for y in [0., 30., 60.] {
        assert_eq!(alpha_at(&top, y), 0xCC as f32, "top y={y}");
    }
    for y in [380., 420., 480.] {
        assert_eq!(alpha_at(&bottom, y), 0xE6 as f32, "bottom y={y}");
    }
    // The times row (y 350) gets more than half the bottom's strength.
    assert!(alpha_at(&bottom, 350.) > 0xE6 as f32 * 0.6);
}

#[test]
fn load_sends_the_app_language_for_subtitles() {
    // F070/q: the daemon picks a subtitle in the user's language (else the
    // file's default or forced one); the app tells it which language.
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    let item = video_item("/storage/roms/videos/a.mkv");
    assert!(archr_player::screens::load(
        &mut cx,
        Kind::Video,
        vec![item],
        0
    ));
    match cx.daemon.sent().last() {
        Some(Command::Load { lang, .. }) => assert_eq!(lang.as_deref(), Some("pt_BR")),
        c => panic!("{c:?}"),
    }
}

/// B stops the video and leaves it (KPlayer's "parar e voltar"): its hint
/// says so, on the file and the live footers (owner, 2026-12-10: "Parar"
/// read as staying on the paused picture).
#[test]
fn b_hint_says_it_leaves_the_video() {
    for live in [false, true] {
        let mut cx = cx_video(true);
        if live {
            let mut snap = snapshot(Kind::Stream, 42., None, true);
            snap.tracks.clear();
            cx.now_playing = Some(snap);
        }
        let s = VideoScreen::new(&mut cx, ScreenId::S09a);
        assert_eq!(s.live(), live);
        let b = s
            .hints()
            .iter()
            .find(|(h, _)| *h == Hint::B)
            .map(|(_, k)| *k);
        assert_eq!(b, Some("player.hint.exit"), "live={live}");
    }
}

/// Up/Down move the focus between the progress bar (Left/Right seek) and
/// the dock (Left/Right pick an action); only the focused line is lit, so
/// the person sees which one the arrows drive (owner, 2026-12-10).
#[test]
fn only_the_focused_line_is_lit() {
    let mut cx = cx_video(true);
    let mut s = VideoScreen::new(&mut cx, ScreenId::S09a);
    assert!(s.progress_focused());
    assert_eq!(
        s.dock_lit(),
        None,
        "no dock action lit while the bar has the focus"
    );
    s.input(Button::Down, &mut cx);
    assert!(!s.progress_focused());
    assert_eq!(s.dock_lit(), Some(0));
    s.input(Button::Right, &mut cx);
    assert_eq!(s.dock_lit(), Some(1));
    s.input(Button::Up, &mut cx);
    assert!(s.progress_focused());
    assert_eq!(s.dock_lit(), None);
}

/// F074/F146: the dock's brightness is the system's, the same level
/// Opções sets (archr-levels keeps it in system.cfg: owner's decision on
/// the second walk, item 6). Its first step starts from the backlight as
/// it is (129 of 255, level 73: 73 -> 80), not from the copy in
/// settings.json (80 -> 100), before archr-levels answers.
#[test]
fn dock_brightness_steps_from_the_systems_level() {
    let mut cx = cx_video(true);
    let dir = tempfile::tempdir().unwrap();
    cx.root = Some(dir.path().to_path_buf());
    let bl = dir.path().join("sys/class/backlight/backlight");
    std::fs::create_dir_all(&bl).unwrap();
    std::fs::write(bl.join("max_brightness"), "255\n").unwrap();
    std::fs::write(bl.join("brightness"), "129\n").unwrap();
    cx.settings.brightness = 80;
    let mut s = video(&mut cx);
    to_dock(&mut s, &mut cx, Action::Brightness);
    s.input(Button::A, &mut cx);
    let ran = cx.tools.ran().to_vec();
    assert!(
        ran.iter()
            .any(|c| c == &["archr-levels", "brightness", "80"]),
        "{ran:?}"
    );
}

/// Spec (video controls): with the controls up the subtitles go above all
/// of them, the progress line with its knob included (walk on the .10,
/// step 15, u3: the line sat on the bar). The lifted edge is above the
/// knob drawn over the times, at the three sizes.
#[test]
fn subtitles_lift_above_the_whole_progress_line() {
    use archr_player::app::{capture_all, Fixture, Job};
    use archr_player::screens::video::controls_lift;
    for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
        let out = std::env::temp_dir().join(format!("archr-lift-{}-{w}.png", std::process::id()));
        let job = Job {
            id: ScreenId::S09a,
            w,
            h,
            out: out.clone(),
            fixture: Fixture::Mockups,
        };
        let boxes = capture_all(&[job]).unwrap().remove(0);
        let _ = std::fs::remove_file(&out);
        let cx = Cx::fixture(w, h);
        let m = &cx.m;
        // The times under the bar: "12:08" and "-23:31" and the like.
        let is_time = |t: &str| {
            let t = t.trim_start_matches('-');
            t.contains(':') && t.chars().all(|c| c.is_ascii_digit() || c == ':')
        };
        let times_top = boxes
            .iter()
            .filter(|b| is_time(&b.text) && b.rect.y() > h as i32 / 2)
            .map(|b| b.rect.y())
            .min()
            .expect("the times");
        // The bar is 9 px above them, its focused knob 16 px across.
        let knob_top = times_top - m.px(9.) - m.px(8.);
        let edge = h as i32 - i32::from(controls_lift(&cx)) * h as i32 / 1000;
        assert!(
            edge <= knob_top,
            "{w}x{h}: subtitles from y {edge}, knob from {knob_top}"
        );
    }
}
