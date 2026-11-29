//! A made picture as a true SVG: the name's letters as outlines from the
//! theme's font and the row's mark as its own paths. The launcher reads
//! SVG with nanosvg, which draws paths but no embedded pictures.

use std::fmt::Write as _;
use std::path::Path;

/// The name in `font` (and `mark`, an SVG of plain paths) on a `w`×`h`
/// picture: the mark beside the name when the picture is wide and low,
/// above it otherwise; the whole fitted to `fit` (a fraction of each side)
/// and centered across, its middle at `cy` of the height. `ground`: a rounded card's color, or none (clear). None
/// when the font cannot be read.
pub fn card(
    name: &str,
    mark: Option<&str>,
    font: &Path,
    (w, h): (u32, u32),
    (fit_w, fit_h, cy): (f32, f32, f32),
    ink: &str,
    ground: Option<&str>,
) -> Option<String> {
    card_lined(
        name,
        mark,
        font,
        (w, h),
        (fit_w, fit_h, cy),
        ink,
        ground,
        None,
    )
}

/// `card`, its mark drawn as a line `stroke` times the picture's width
/// thick (the theme's drawings are lines), not filled.
#[allow(clippy::too_many_arguments)]
pub fn card_lined(
    name: &str,
    mark: Option<&str>,
    font: &Path,
    (w, h): (u32, u32),
    (fit_w, fit_h, cy): (f32, f32, f32),
    ink: &str,
    ground: Option<&str>,
    stroke: Option<f32>,
) -> Option<String> {
    card_sized(
        name,
        mark,
        font,
        (w, h),
        (fit_w, fit_h, cy),
        ink,
        ground,
        (stroke, 2.6),
    )
}

/// `card_lined` with the mark `mark_lines` lines of the name tall (a
/// drawing with its name under it, small).
#[allow(clippy::too_many_arguments)]
pub fn card_sized(
    name: &str,
    mark: Option<&str>,
    font: &Path,
    (w, h): (u32, u32),
    (fit_w, fit_h, cy): (f32, f32, f32),
    ink: &str,
    ground: Option<&str>,
    (stroke, mark_lines): (Option<f32>, f32),
) -> Option<String> {
    let data = std::fs::read(font).ok()?;
    let face = ttf_parser::Face::parse(&data, 0).ok()?;
    // The name's outlines, in font units, its baseline at y = 0 (y down).
    let mut text = Outline::default();
    let mut pen = 0f32;
    let mut prev: Option<ttf_parser::GlyphId> = None;
    for c in name.chars() {
        let Some(g) = face.glyph_index(c) else {
            pen += f32::from(face.units_per_em()) * 0.3;
            continue;
        };
        if let (Some(p), Some(kern)) = (prev, face.tables().kern) {
            if let Some(k) = kern
                .subtables
                .into_iter()
                .filter(|s| s.horizontal)
                .find_map(|s| s.glyphs_kerning(p, g))
            {
                pen += f32::from(k);
            }
        }
        text.dx = pen;
        let _ = face.outline_glyph(g, &mut text);
        pen += f32::from(face.glyph_hor_advance(g).unwrap_or(0));
        prev = Some(g);
    }
    // The mark: its paths and its box (the viewBox).
    let mark = mark.and_then(parse_mark);
    // No name (a picture of the device beside the theme's own name): the
    // mark alone, as tall as a line would let it be.
    let bare = name.is_empty();
    let (tx0, ty0, tx1, ty1) = match text.bounds() {
        Some(b) => b,
        None if bare && mark.is_some() => (0., 0., 0., 400.),
        None => return None,
    };
    // Laid out as large as the longest extra's name ("Music Player"):
    // every made card's mark and letters at the same size.
    let (tw, th) = (tx1 - tx0, ty1 - ty0);
    let (rw, rh) = name_box(&face, "Music Player").unwrap_or((tw, th));
    let (lw, lh) = if bare {
        (tw, th)
    } else {
        (tw.max(rw), th.max(rh))
    };
    let wide = w > 3 * h;
    let gap = if bare { 0. } else { lh * 0.4 };
    // The piece's size and where the mark and the name go in it.
    let (pw, ph, mark_at, text_at) = match &mark {
        Some(m) => {
            let side = match (bare, wide) {
                (true, _) => th,
                (false, true) => lh * 1.25,
                (false, false) => lh * mark_lines,
            };
            let k = side / m.w.max(m.h);
            let (mw, mh) = (m.w * k, m.h * k);
            if bare {
                (mw, mh, (0., 0., k), (0., 0.))
            } else if wide {
                let ph = mh.max(lh);
                (
                    mw + gap + lw,
                    ph,
                    (0., (ph - mh) / 2., k),
                    (mw + gap, (ph - th) / 2.),
                )
            } else {
                let pw = mw.max(lw);
                (
                    pw,
                    mh + gap + lh,
                    ((pw - mw) / 2., 0., k),
                    ((pw - tw) / 2., mh + gap + (lh - th) / 2.),
                )
            }
        }
        None => (lw, lh, (0., 0., 1.), ((lw - tw) / 2., (lh - th) / 2.)),
    };
    let (w, h) = (w as f32, h as f32);
    let scale = (w * fit_w / pw).min(h * fit_h / ph);
    let (ox, oy) = ((w - pw * scale) / 2., h * cy - ph * scale / 2.);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">"
    );
    if let Some(color) = ground {
        let r = w.min(h) * 0.06;
        let _ = write!(
            svg,
            "<rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" rx=\"{r:.1}\" ry=\"{r:.1}\" fill=\"{color}\"/>"
        );
    }
    if let Some(m) = &mark {
        let (mx, my, k) = mark_at;
        let s = k * scale;
        let paint = match stroke {
            // The line's width in the mark's units, its corners round.
            Some(line) => format!(
                "fill=\"none\" stroke=\"{ink}\" stroke-width=\"{:.4}\" stroke-linejoin=\"round\"",
                line * w / s.max(1e-6)
            ),
            None => format!("fill=\"{ink}\""),
        };
        let _ = write!(
            svg,
            "<g transform=\"translate({:.2} {:.2}) scale({s:.5}) translate({:.3} {:.3})\" {paint}>{}</g>",
            ox + mx * scale,
            oy + my * scale,
            -m.x,
            -m.y,
            m.body
        );
    }
    let (tx, ty) = text_at;
    if bare {
        svg.push_str("</svg>");
        return Some(svg);
    }
    let _ = write!(
        svg,
        "<g transform=\"translate({:.2} {:.2}) scale({scale:.6}) translate({:.1} {:.1})\"><path fill=\"{ink}\" d=\"{}\"/></g></svg>",
        ox + tx * scale,
        oy + ty * scale,
        -tx0,
        -ty0,
        text.d
    );
    Some(svg)
}

/// A mark's paths with their colors made the ink's (`fill` taken off),
/// and its viewBox.
struct Mark {
    body: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn parse_mark(svg: &str) -> Option<Mark> {
    let open = svg.find("<svg")?;
    let head_end = open + svg[open..].find('>')?;
    let head = &svg[open..head_end];
    let close = svg.rfind("</svg>")?;
    let attr = |name: &str| -> Option<&str> {
        let at = head.find(&format!(" {name}=\""))? + name.len() + 3;
        let end = at + head[at..].find('"')?;
        Some(&head[at..end])
    };
    let nums: Vec<f32> = attr("viewBox")?
        .split([' ', ','])
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    let [x, y, w, h] = nums[..] else {
        return None;
    };
    let mut body = svg[head_end + 1..close].to_owned();
    // The title and comments are not drawn; the paths take the ink.
    for (from, to) in [("<title>", "</title>"), ("<!--", "-->")] {
        while let Some(a) = body.find(from) {
            let Some(b) = body[a..].find(to) else { break };
            body.replace_range(a..a + b + to.len(), "");
        }
    }
    for fill in [
        "fill=\"#000000\"",
        "fill=\"#000\"",
        "fill=\"#FFFFFF\"",
        "fill=\"#ffffff\"",
        "fill=\"#fff\"",
    ] {
        body = body.replace(fill, "");
    }
    Some(Mark { body, x, y, w, h })
}

/// Glyph outlines into one path's data, y flipped (SVG's y goes down).
#[derive(Default)]
struct Outline {
    d: String,
    dx: f32,
    min: Option<(f32, f32, f32, f32)>,
}
impl Outline {
    fn point(&mut self, x: f32, y: f32) -> (f32, f32) {
        let (x, y) = (x + self.dx, -y);
        let b = self.min.get_or_insert((x, y, x, y));
        *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        (x, y)
    }
    fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        self.min.filter(|b| b.2 > b.0 && b.3 > b.1)
    }
}
impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        let _ = write!(self.d, "M{x:.0} {y:.0}");
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        let _ = write!(self.d, "L{x:.0} {y:.0}");
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x1, y1) = self.point(x1, y1);
        let (x, y) = self.point(x, y);
        let _ = write!(self.d, "Q{x1:.0} {y1:.0} {x:.0} {y:.0}");
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x1, y1) = self.point(x1, y1);
        let (x2, y2) = self.point(x2, y2);
        let (x, y) = self.point(x, y);
        let _ = write!(self.d, "C{x1:.0} {y1:.0} {x2:.0} {y2:.0} {x:.0} {y:.0}");
    }
    fn close(&mut self) {
        self.d.push('Z');
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_mark_keeps_its_paths_and_box() {
        let m = super::parse_mark(
            "<?xml version=\"1.0\"?><!-- x --><svg width=\"8\" viewBox=\"0 0 16 16\" xmlns=\"http://www.w3.org/2000/svg\"><title>t</title><path d=\"M0 0L1 1Z\" fill=\"#000000\"/></svg>",
        )
        .unwrap();
        assert_eq!((m.x, m.y, m.w, m.h), (0., 0., 16., 16.));
        assert_eq!(m.body, "<path d=\"M0 0L1 1Z\" />");
    }
}

/// The width and height of `name`'s outlines in `face` (font units).
fn name_box(face: &ttf_parser::Face<'_>, name: &str) -> Option<(f32, f32)> {
    let mut text = Outline::default();
    let mut pen = 0f32;
    for c in name.chars() {
        let Some(g) = face.glyph_index(c) else {
            pen += f32::from(face.units_per_em()) * 0.3;
            continue;
        };
        text.dx = pen;
        let _ = face.outline_glyph(g, &mut text);
        pen += f32::from(face.glyph_hor_advance(g).unwrap_or(0));
    }
    let (x0, y0, x1, y1) = text.bounds()?;
    Some((x1 - x0, y1 - y0))
}
