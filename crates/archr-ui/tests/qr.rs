//! The shared QR drawer (`kit::draw_qr`, `kit::qr_layout`): the launcher's
//! `screen.qr` and Arch Player's key page (plan 4, Task 5) draw the same
//! code: whole pixels per module, four modules of quiet zone each side,
//! the version chosen from the text's length.
use archr_ui::kit::{draw_qr, qr_layout, Rgba};
use qrcodegen::{QrCode, QrCodeEcc};
use sdl2::pixels::PixelFormatEnum;
use sdl2::rect::Rect;

const INK: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 255,
};
const PAPER: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};
const BG: (u8, u8, u8) = (20, 40, 60);

/// SDL is initialised by one test at a time.
static SDL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn canvas() -> sdl2::render::WindowCanvas {
    std::env::set_var("SDL_VIDEODRIVER", "dummy");
    let sdl = sdl2::init().unwrap();
    let video = sdl.video().unwrap();
    let window = video.window("qr", 640, 480).hidden().build().unwrap();
    let mut c = window.into_canvas().software().build().unwrap();
    c.set_draw_color(sdl2::pixels::Color::RGB(BG.0, BG.1, BG.2));
    c.clear();
    c
}

fn pixel(c: &sdl2::render::WindowCanvas, x: i32, y: i32) -> (u8, u8, u8) {
    let p = c
        .read_pixels(Rect::new(x, y, 1, 1), PixelFormatEnum::ABGR8888)
        .unwrap();
    (p[0], p[1], p[2])
}

#[test]
fn qr_layout_follows_the_text_length() {
    let short = qr_layout("http://192.168.3.14:8080/?p=482917", 176).unwrap();
    let code =
        QrCode::encode_text("http://192.168.3.14:8080/?p=482917", QrCodeEcc::Medium).unwrap();
    assert_eq!(short.modules, code.size());
    assert_eq!(short.module, 176 / (code.size() + 8));
    assert_eq!(short.drawn, short.module * (code.size() + 8));
    let long = qr_layout(
        &format!("http://192.168.3.14:8080/?p={}", "9".repeat(120)),
        176,
    )
    .unwrap();
    assert!(
        long.modules > short.modules,
        "{} vs {}",
        long.modules,
        short.modules
    );
    // One module per pixel at the least, even in a box too small.
    assert_eq!(qr_layout("x", 3).unwrap().module, 1);
    // The dark modules, in the matrix's own order, offset by the quiet zone.
    let dark = short.dark_rects(100, 50);
    let expected = (0..code.size())
        .flat_map(|y| (0..code.size()).map(move |x| (x, y)))
        .filter(|&(x, y)| code.get_module(x, y))
        .count();
    assert_eq!(dark.len(), expected);
    assert_eq!(dark[0].x(), 100 + 4 * short.module);
    assert_eq!(dark[0].y(), 50 + 4 * short.module);
}

#[test]
fn qr_draws_modules_for_text() {
    let _sdl = SDL.lock().unwrap_or_else(|e| e.into_inner());
    let text = "http://192.168.3.14:8080/?p=482917";
    let mut c = canvas();
    let rect = Rect::new(40, 30, 200, 180);
    draw_qr(&mut c, text, rect, INK, PAPER).unwrap();
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).unwrap();
    let n = code.size();
    let l = qr_layout(text, 180).unwrap();
    assert_eq!(l.modules, n);
    let m = l.module;
    assert!(m >= 4, "module of {m} px");
    // Centred in the box.
    let x0 = 40 + (200 - l.drawn) / 2;
    let y0 = 30 + (180 - l.drawn) / 2;
    let ink = (INK.r, INK.g, INK.b);
    let paper = (PAPER.r, PAPER.g, PAPER.b);
    // Every module, sampled at its centre, quiet zone included.
    for my in -4..n + 4 {
        for mx in -4..n + 4 {
            let dark = (0..n).contains(&mx) && (0..n).contains(&my) && code.get_module(mx, my);
            let at = pixel(&c, x0 + (mx + 4) * m + m / 2, y0 + (my + 4) * m + m / 2);
            assert_eq!(at, if dark { ink } else { paper }, "module ({mx}, {my})");
        }
    }
    // Nothing outside the paper.
    assert_eq!(pixel(&c, x0 - 1, y0 + l.drawn / 2), BG);
    assert_eq!(pixel(&c, x0 + l.drawn, y0 + l.drawn / 2), BG);
    assert_eq!(pixel(&c, 39, 29), BG);
}

#[test]
fn qr_takes_its_colours() {
    let _sdl = SDL.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = canvas();
    let ink = Rgba {
        r: 10,
        g: 20,
        b: 200,
        a: 255,
    };
    let paper = Rgba {
        r: 250,
        g: 240,
        b: 230,
        a: 255,
    };
    draw_qr(&mut c, "abc", Rect::new(0, 0, 100, 100), ink, paper).unwrap();
    let l = qr_layout("abc", 100).unwrap();
    let x0 = (100 - l.drawn) / 2;
    // The top-left finder's corner is dark; the quiet zone is paper.
    assert_eq!(
        pixel(&c, x0 + 4 * l.module, x0 + 4 * l.module),
        (10, 20, 200)
    );
    assert_eq!(pixel(&c, x0 + 1, x0 + 1), (250, 240, 230));
}
