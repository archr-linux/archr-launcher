//! The visualizer (S08e) driven with buttons (`controls.js` `viz`): the
//! ten styles, the lyrics and clock overlays, the synthetic spectrum when
//! there is no capture, and the capture stopping with the screen.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, Nav, Screen, ScreenId, Stack};
use archr_player::screens::{self, visualizer::Source, Visualizer};
use archr_player::viz::{Capture, Style, BANDS};
use archr_player_proto::{Command, Item, Kind, Snapshot};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn cx_playing(playing: bool) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.daemon = DaemonLink::recording();
    cx.now_playing = Some(Snapshot {
        kind: Some(Kind::Music),
        playing,
        queue_len: 1,
        item: Some(Item {
            path: "/m/a/song.mp3".into(),
            title: Some("Song".into()),
            artist: Some("Artist".into()),
            album: None,
        }),
        pos: 10.,
        dur: Some(200.),
        ..Snapshot::default()
    });
    cx
}

#[test]
fn l1_r1_cycle_ten_styles() {
    let mut cx = cx_playing(true);
    let mut v = Visualizer::with_source(&mut cx, None);
    assert_eq!(v.id(), ScreenId::S08e);
    assert_eq!(v.style(), Style::Bars, "opens on the first style");
    let mut seen = vec![v.style()];
    for _ in 0..9 {
        assert!(matches!(v.input(Button::R, &mut cx), Nav::Stay));
        seen.push(v.style());
    }
    assert_eq!(seen, Style::ALL.to_vec(), "R1 walks the ten in order");
    v.input(Button::R, &mut cx);
    assert_eq!(v.style(), Style::Bars, "and wraps");
    v.input(Button::L, &mut cx);
    assert_eq!(v.style(), Style::SpiralGalaxy, "L1 goes back");
    assert_eq!(Style::SpiralGalaxy.number(), 10);
    assert!(
        cx.daemon.sent().is_empty(),
        "L1/R1 change the style, not the track: {:?}",
        cx.daemon.sent()
    );
}

#[test]
fn x_toggles_lyrics_y_clock() {
    let mut cx = cx_playing(true);
    let mut v = Visualizer::with_source(&mut cx, None);
    assert!(
        !v.lyrics_shown() && !v.clock_shown(),
        "as the mock-up: neither"
    );
    v.input(Button::X, &mut cx);
    assert!(v.lyrics_shown() && !v.clock_shown());
    v.input(Button::Y, &mut cx);
    assert!(v.lyrics_shown() && v.clock_shown());
    v.input(Button::X, &mut cx);
    v.input(Button::Y, &mut cx);
    assert!(!v.lyrics_shown() && !v.clock_shown());
    assert!(cx.daemon.sent().is_empty());
    v.input(Button::Start, &mut cx);
    assert_eq!(
        cx.daemon.sent().last(),
        Some(&Command::Toggle),
        "START pauses"
    );
    assert!(matches!(v.input(Button::B, &mut cx), Nav::Pop), "B leaves");
}

fn energy(b: &[f32; BANDS]) -> f32 {
    b.iter().sum()
}

#[test]
fn capture_absent_uses_synthetic_fallback() {
    let mut cx = cx_playing(true);
    let mut v = Visualizer::with_source(&mut cx, None);
    assert_eq!(v.source(), Source::Synthetic);
    let mut playing = 0f32;
    for n in 1..=30 {
        v.advance(&cx, n as f32 / 30.);
        playing = playing.max(energy(v.bands()));
    }
    assert!(
        playing > 0.2 * BANDS as f32,
        "the generator moves: {playing}"
    );
    assert!(
        v.peaks().iter().zip(v.bands()).all(|(p, b)| p >= b),
        "peaks over bands"
    );
    // Paused: KPlayer's 14 % of the energy.
    cx.now_playing.as_mut().unwrap().playing = false;
    let mut paused = 0f32;
    for n in 31..=60 {
        v.advance(&cx, n as f32 / 30.);
        paused = energy(v.bands());
    }
    assert!(paused < 0.3 * playing, "paused {paused}, playing {playing}");
    assert!(paused > 0., "never flat");
    // It draws at a bounded rate while open.
    let next = v.wake_at().expect("an animation asks for its next frame");
    assert!(next <= Instant::now() + Duration::from_millis(40));
}

#[test]
fn leaving_screen_stops_capture() {
    let reads = Arc::new(AtomicUsize::new(0));
    let counter = reads.clone();
    // A capture whose source is a test tone, read at its real pace.
    let capture = Capture::with_reader(22_050, move |buf: &mut [f32]| {
        counter.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(5));
        for (i, s) in buf.iter_mut().enumerate() {
            *s = (i as f32 * 0.3).sin() * 0.5;
        }
        true
    });
    let watch = capture.watch();
    let mut cx = cx_playing(true);
    let mut capture = Some(capture);
    let mut build = |id: ScreenId, cx: &mut Cx| -> Box<dyn Screen> {
        if id == ScreenId::S08e {
            Box::new(Visualizer::with_source(cx, capture.take()))
        } else {
            screens::build(id, cx)
        }
    };
    let mut stack = Stack::new(build(ScreenId::S07a, &mut cx));
    assert!(stack.apply(Nav::Push(ScreenId::S08e), &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S08e);
    let until = Instant::now() + Duration::from_secs(1);
    while reads.load(Ordering::SeqCst) < 3 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(watch.running(), "capturing while S08e is on screen");
    assert!(reads.load(Ordering::SeqCst) >= 3, "the thread reads");
    // B: the screen goes, and its capture with it.
    assert!(stack.input(Button::B, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S07a);
    let until = Instant::now() + Duration::from_secs(1);
    while watch.running() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!watch.running(), "the capture thread ended");
    let after = reads.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        reads.load(Ordering::SeqCst),
        after,
        "nothing reads any more"
    );
}
