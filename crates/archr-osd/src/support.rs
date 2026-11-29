//! Remote support's pill over a game (Suporte-pilula-jogo): "Remote support
//! · 54 min" with an amber dot while the team has not joined, "· team
//! connected" with a green one after. archr-remote-support sends it while
//! a game is open and takes it away (`support off`); a supervisor that died
//! stops sending, and the pill goes by itself after `TIMEOUT`.
use crate::card::{self, Assets};
use crate::proto::Support;
use resvg::tiny_skia as sk;
use std::time::Duration;

/// archr-remote-support sends the pill again every 15 s.
pub const TIMEOUT: Duration = Duration::from_secs(40);

/// The pill's text and dot colour.
pub fn content(support: Support, assets: &Assets) -> Option<(String, [u8; 3])> {
    let palette = assets.palette;
    match support {
        Support::Off => None,
        Support::Wait(minutes) => Some((
            assets.tr(
                "osd.support_wait",
                "Remote support · {count} min",
                &[("count", minutes.to_string())],
            ),
            palette.warning,
        )),
        Support::Connected => Some((
            assets.tr("osd.support_in", "Remote support · team connected", &[]),
            palette.success,
        )),
    }
}

/// The surface: the pill, its shadow below, top-centered 12 px from the top
/// of a 640x480 screen, scaled with the output. (width, height) in pixels.
pub fn size(output: (i32, i32), text: &str, assets: &Assets) -> (u32, u32) {
    let s = scale(output);
    let Some((_, semibold)) = assets.fonts() else {
        return (1, 1);
    };
    let w = pill_width(text, semibold, s);
    (
        (w + 8.0 * s).ceil() as u32,
        ((12.0 + 28.0 + 6.0) * s).ceil() as u32,
    )
}

fn scale((w, h): (i32, i32)) -> f32 {
    (w as f32 / 640.0).min(h as f32 / 480.0).max(0.5)
}

fn pill_width(text: &str, semibold: &ab_glyph::FontArc, s: f32) -> f32 {
    let size = (13.0 * s).max(card::MIN_TEXT);
    (14.0 + 9.0 + 8.0 + 16.0) * s + card::width(semibold, size, text)
}

/// One frame of the pill on a surface `size` gave.
pub fn render(text: &str, dot: [u8; 3], assets: &Assets, output: (i32, i32)) -> sk::Pixmap {
    let (w, h) = size(output, text, assets);
    let mut out = sk::Pixmap::new(w.max(1), h.max(1)).expect("support pill size");
    let Some((_, semibold)) = assets.fonts() else {
        return out;
    };
    let s = scale(output);
    let pill_w = pill_width(text, semibold, s);
    let (x, y, ph) = (4.0 * s, 12.0 * s, 28.0 * s);
    let radius = ph / 2.0;
    // A soft shadow a little below, then the dark glass and its rim.
    card::rounded(
        &mut out,
        (x, y + 2.0 * s, pill_w, ph),
        radius,
        &card::paint([0, 0, 0], 70),
    );
    card::rounded(
        &mut out,
        (x, y, pill_w, ph),
        radius,
        &card::paint([22, 25, 31], 214),
    );
    let rim = crate::pill::rounded_rect((x + 0.5, y + 0.5, pill_w - 1.0, ph - 1.0), radius - 0.5);
    out.stroke_path(
        &rim,
        &card::paint([255, 255, 255], 56),
        &sk::Stroke {
            width: 1.0,
            ..Default::default()
        },
        sk::Transform::identity(),
        None,
    );
    let d = 9.0 * s;
    if let Some(circle) =
        sk::PathBuilder::from_circle(x + 14.0 * s + d / 2.0, y + ph / 2.0, d / 2.0)
    {
        out.fill_path(
            &circle,
            &card::paint(dot, 255),
            sk::FillRule::Winding,
            sk::Transform::identity(),
            None,
        );
    }
    let size = (13.0 * s).max(card::MIN_TEXT);
    card::text(
        &mut out,
        semibold,
        size,
        (x + 31.0 * s, y + 19.0 * s),
        [241, 243, 247],
        text,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> Assets {
        let share = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        Assets::load(&share, std::path::Path::new("/nonexistent"))
    }

    #[test]
    fn the_pill_says_the_minutes_or_that_the_team_is_in() {
        let assets = assets();
        let (text, dot) = content(Support::Wait(54), &assets).unwrap();
        assert_eq!(text, "Remote support · 54 min");
        assert_eq!(dot, assets.palette.warning);
        let (text, dot) = content(Support::Connected, &assets).unwrap();
        assert_eq!(text, "Remote support · team connected");
        assert_eq!(dot, assets.palette.success);
        assert_eq!(content(Support::Off, &assets), None);
    }

    #[test]
    fn the_pill_is_drawn_with_room_for_its_text_and_scales() {
        let assets = assets();
        let (text, dot) = content(Support::Connected, &assets).unwrap();
        let small = render(&text, dot, &assets, (640, 480));
        let large = render(&text, dot, &assets, (1024, 768));
        assert!(
            small.width() > 200 && small.width() < 330,
            "{}",
            small.width()
        );
        assert_eq!(small.height(), 46);
        assert!(large.width() > small.width() && large.height() > small.height());
        // The glass is drawn, and the dot is green at its place.
        let pixel = |p: &sk::Pixmap, x: u32, y: u32| p.pixel(x, y).unwrap().demultiply();
        let glass = pixel(&small, 100, 14);
        assert!(glass.alpha() > 150);
        let green = pixel(&small, 22, 26);
        assert_eq!(
            (green.red(), green.green(), green.blue()),
            (dot[0], dot[1], dot[2])
        );
    }
}
