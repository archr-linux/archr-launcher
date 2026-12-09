//! `archr_ui::kit`, the drawing kit Arch Player builds on: text, shapes
//! and the theme's colors, drawn off-screen with SDL's dummy driver.
use archr_ui::kit::{font_paths, Align, Face, Geometry, PreparedText, Style, TextCache, Theme};
use sdl2::rect::Rect;

#[test]
fn kit_draws_text_and_rect_offscreen() {
    std::env::set_var("SDL_VIDEODRIVER", "dummy");
    let sdl = sdl2::init().unwrap();
    let video = sdl.video().unwrap();
    let window = video.window("kit", 640, 480).hidden().build().unwrap();
    let mut canvas = window.into_canvas().software().build().unwrap();
    let creator = canvas.texture_creator();
    let ttf = sdl2::ttf::init().unwrap();
    let theme = Theme::builtin();
    let themes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default");
    let prepared = PreparedText::new(&ttf, font_paths(&theme, None, &themes), Default::default());
    let mut text = TextCache::from_prepared(&creator, prepared).unwrap();

    let width = text
        .measure("Arch Player", Face::Regular, (24, 24.), 0)
        .unwrap();
    assert!(width > 60 && width < 400, "measured {width} px");

    let accent = theme.highlight_bg;
    let mut shapes = Geometry::new();
    let card = Rect::new(100, 100, 200, 120);
    shapes
        .rounded(&mut canvas, card, 16., accent, None)
        .unwrap();
    let style = Style {
        face: Face::Regular,
        size: 24,
        color: theme.text,
        tracking: 0,
    };
    text.draw(
        &mut canvas,
        "Arch Player",
        style,
        Rect::new(20, 20, 600, 40),
        Align::Left,
    )
    .unwrap();

    let pixels = canvas
        .read_pixels(
            Rect::new(200, 160, 1, 1),
            sdl2::pixels::PixelFormatEnum::ABGR8888,
        )
        .unwrap();
    assert_eq!(&pixels[..3], &[accent.r, accent.g, accent.b]);
}
