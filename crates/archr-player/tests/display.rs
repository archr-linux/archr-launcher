//! Adaptação de tela (F153): where the app draws and with which metrics.
use archr_player::layout::{metrics, viewport, Class, Display};
use sdl2::rect::Rect;

#[test]
fn display_classic43_centres_640x480_on_720x720() {
    let (rect, m) = viewport(Display::Classic43, 720, 720);
    assert_eq!(rect, Rect::new(0, 90, 720, 540));
    // The 640x480 layout at 1.125, crisp: the wide class, not the square.
    assert_eq!(m, metrics(720, 540));
    assert_eq!(m.class, Class::Small);
    // A 4:3 screen has no bars; a wide one gets them at the sides.
    assert_eq!(
        viewport(Display::Classic43, 1024, 768).0,
        Rect::new(0, 0, 1024, 768)
    );
    assert_eq!(
        viewport(Display::Classic43, 854, 480).0,
        Rect::new(107, 0, 640, 480)
    );
}

#[test]
fn display_fill_scales_640x480_to_1024x768() {
    let (rect, m) = viewport(Display::Fill, 1024, 768);
    assert_eq!(rect, Rect::new(0, 0, 1024, 768));
    assert_eq!(m, metrics(640, 480), "the 640x480 layout, stretched");
    // On a square screen it fills it whole, stretched taller.
    let (rect, m) = viewport(Display::Fill, 720, 720);
    assert_eq!(rect, Rect::new(0, 0, 720, 720));
    assert_eq!((m.w, m.h, m.class), (640, 480, Class::Small));
}

#[test]
fn display_auto_is_today() {
    for (w, h) in [(640, 480), (720, 720), (1024, 768), (854, 480)] {
        assert_eq!(
            viewport(Display::Auto, w, h),
            (Rect::new(0, 0, w, h), metrics(w, h))
        );
    }
    assert_eq!(Display::default(), Display::Auto);
}
