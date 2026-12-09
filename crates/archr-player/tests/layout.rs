//! The three size classes of the mock-ups and their metrics
//! (docs/arch-player/maquetes/tokens.css, build.js).
use archr_player::layout::{metrics, Class, Metrics};

/// The mock-ups' scale: min(w/640, h/480) (tokens.css, build.js).
fn scale(w: u32, h: u32) -> f32 {
    (w as f32 / 640.).min(h as f32 / 480.)
}

#[test]
fn class_for_three_mockup_sizes() {
    let small = metrics(640, 480);
    assert_eq!(small.class, Class::Small);
    assert_eq!(
        (
            small.pad,
            small.top_h,
            small.foot_h,
            small.row_h,
            small.row2_h
        ),
        (16, 52, 48, 44, 54)
    );
    assert_eq!(
        (small.title_px, small.body_px, small.hint_px, small.small_px),
        (20, 16, 15, 14)
    );
    assert_eq!(small.cover, 196);

    let square = metrics(720, 720);
    assert_eq!(square.class, Class::Square);
    assert_eq!((square.pad, square.top_h, square.foot_h), (18, 59, 54));
    assert_eq!(square.cover, 135, "120 reference px at 1.125");

    let large = metrics(1024, 768);
    assert_eq!(large.class, Class::Large);
    assert_eq!((large.pad, large.top_h, large.row_h), (26, 83, 70));
    assert_eq!((large.title_px, large.body_px), (32, 26));
    assert_eq!(large.cover, 314);
}

#[test]
fn class_for_other_launcher_sizes() {
    for (w, h, class) in [
        (480, 320, Class::Small),
        (854, 480, Class::Small),
        (960, 544, Class::Small),
        (1280, 720, Class::Large),
        (720, 720, Class::Square),
        (480, 640, Class::Square),
    ] {
        assert_eq!(metrics(w, h).class, class, "{w}x{h}");
    }
    // Never panics, whatever SDL reports.
    for (w, h) in [
        (0, 0),
        (1, 1),
        (0, 480),
        (640, 0),
        (u32::MAX, u32::MAX),
        (1, 9000),
    ] {
        let m: Metrics = metrics(w, h);
        assert!(m.pad >= 1 && m.row_h >= 1 && m.body_px >= 1, "{w}x{h}");
    }
}

#[test]
fn text_sizes_never_below_minimum() {
    for (w, h) in [
        (640, 480),
        (720, 720),
        (1024, 768),
        (480, 320),
        (854, 480),
        (960, 544),
        (1280, 720),
    ] {
        let m = metrics(w, h);
        // build.js: minPx = 14 * scale, checked with a 0.05 px tolerance.
        let min = 14. * scale(w, h);
        assert!((m.min_px - min).abs() < 0.01, "{w}x{h}");
        for (name, px) in [
            ("title", m.title_px),
            ("body", m.body_px),
            ("hint", m.hint_px),
            ("small", m.small_px),
        ] {
            assert!(
                f32::from(px) >= min - 0.05,
                "{w}x{h}: {name} {px} px < {min:.2} px"
            );
        }
    }
}
