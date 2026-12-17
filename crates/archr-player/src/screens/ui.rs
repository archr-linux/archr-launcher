//! What the library screens draw with, from the mock-ups' `tokens.css`
//! (`.r` rows, `.cover`, `.tile-ic`, `.focus`, `.toast`) and `lib.js`:
//! sizes in reference pixels through `Metrics::px`, colours from the theme.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use archr_ui::kit::{Align, Face, Glyph, Rgba, Style};
use sdl2::rect::Rect;
use std::path::Path;

/// `--focus-fill` (#FFFFFF2E) and the row a list shows the focus with.
pub const FOCUS_FILL: u8 = 0x2E;

/// A list's or grid's focus and first shown line. Lists move only the
/// focus; `top` follows it so the focus is always shown, with one line of
/// what comes next when there is more (the launcher's lists).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    pub focus: usize,
    pub top: usize,
}

impl Scroll {
    /// Keeps the focus inside `len` items.
    pub fn clamp(&mut self, len: usize) {
        self.focus = self.focus.min(len.saturating_sub(1));
        self.top = self.top.min(self.focus);
    }

    /// Moves the focus by `delta` items (`cols` per line), wrapping at the
    /// ends like the launcher; true when it moved.
    pub fn step(&mut self, len: usize, delta: isize) -> bool {
        if len == 0 {
            return false;
        }
        let last = len as isize - 1;
        let at = self.focus as isize + delta;
        let to = if at < 0 {
            if self.focus == 0 {
                last
            } else {
                0
            }
        } else if at > last {
            if self.focus as isize == last {
                0
            } else {
                last
            }
        } else {
            at
        };
        let moved = to as usize != self.focus;
        self.focus = to as usize;
        moved
    }

    /// The first line to draw when `lines` fit, `cols` items per line.
    pub fn view(&mut self, len: usize, cols: usize, lines: usize) -> usize {
        let cols = cols.max(1);
        let lines = lines.max(1);
        let total = len.div_ceil(cols);
        let line = self.focus / cols;
        let mut top = self.top / cols;
        // One line of context below the focus when there is more.
        let ahead = usize::from(lines > 2 && line + 1 < total);
        if line < top {
            top = line;
        } else if line + ahead >= top + lines {
            top = line + ahead + 1 - lines;
        }
        top = top.min(total.saturating_sub(lines));
        self.top = top * cols;
        top
    }
}

/// `m:ss`, or `h:mm:ss` from an hour.
pub fn duration(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Sort key of a name: lower case, Latin accents folded ("Águas" by "a").
pub fn fold(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Adds what plays now to a screen's cover ask, last: the footer's chip
/// shows its art.
pub fn ask_playing(cx: &Cx, asked: &mut Vec<std::path::PathBuf>) {
    if let Some(item) = cx.now_playing.as_ref().and_then(|s| s.item.as_ref()) {
        let path = Path::new(&item.path);
        if !asked.iter().any(|p| p == path) {
            asked.push(path.to_path_buf());
        }
    }
}

/// An icon: the launcher's or one of the player's (`icons`).
#[derive(Clone, Copy)]
pub enum Icon {
    Glyph(Glyph),
    Svg(&'static str),
}

pub fn icon(f: &mut Frame, icon: Icon, rect: Rect, ink: Rgba) -> Result<(), String> {
    match icon {
        Icon::Glyph(g) => f.icon(g, rect, ink),
        Icon::Svg(svg) => f.svg(svg, rect, ink),
    }
}

/// A `size` px square around (`cx`, `cy`).
pub fn square(cx: i32, cy: i32, size: i32) -> Rect {
    Rect::new(
        cx - size / 2,
        cy - size / 2,
        size.max(1) as u32,
        size.max(1) as u32,
    )
}

/// The part of a `tw`x`th` picture that fills a `rw`x`rh` box (centered,
/// cut on the long side): the [u, v, w, h] crop of `Geometry::cover`.
pub fn fill_crop(tw: u32, th: u32, rw: u32, rh: u32) -> [f32; 4] {
    let (tw, th, rw, rh) = (
        tw.max(1) as f32,
        th.max(1) as f32,
        rw.max(1) as f32,
        rh.max(1) as f32,
    );
    let (pic, boxed) = (tw / th, rw / rh);
    if pic > boxed {
        let w = boxed / pic;
        [(1. - w) / 2., 0., w, 1.]
    } else {
        let h = pic / boxed;
        [0., (1. - h) / 2., 1., h]
    }
}

/// The cover of `path` (asked for at `side` px) filling `rect`, or the
/// placeholder: a tinted tile with `mark` in the middle.
pub fn cover(
    f: &mut Frame,
    cx: &Cx,
    path: Option<&Path>,
    side: u32,
    rect: Rect,
    radius: f32,
    mark: Icon,
) -> Result<(), String> {
    if let Some(texture) = path.and_then(|p| f.covers.get(p, side)) {
        let q = texture.query();
        let crop = fill_crop(q.width, q.height, rect.width(), rect.height());
        let radius = f.radius(rect, radius);
        return f.shapes.cover(f.canvas, texture, rect, radius, 255, crop);
    }
    f.fill(rect, radius, cx.theme.surface_elevated)?;
    let mark_px = (rect.width().min(rect.height()) as f32 * 0.38) as i32;
    let c = rect.center();
    icon(f, mark, square(c.x(), c.y(), mark_px), cx.theme.muted)
}

/// The focus ring (`.focus`, 2 px of `--ring` outside `rect`).
pub fn ring(f: &mut Frame, cx: &Cx, rect: Rect, radius: f32, width: f32) -> Result<(), String> {
    let w = (width * cx.m.scale).round().max(1.);
    let grow = w as i32;
    let outer = Rect::new(
        rect.x() - grow,
        rect.y() - grow,
        rect.width() + 2 * grow as u32,
        rect.height() + 2 * grow as u32,
    );
    let color = cx
        .theme
        .focus_ring
        .as_ref()
        .map(|r| r.color)
        .unwrap_or(cx.theme.text);
    let radius = f.radius(outer, radius + w);
    f.shapes.ring(f.canvas, outer, radius, w, color)
}

/// What sits at the left of a row.
pub enum Lead<'p> {
    None,
    /// A cover of `size` reference px (rounded 8).
    Cover(Option<&'p Path>, f32),
    /// A coloured tile (`.tile-ic`, 30) with a white icon.
    Tile(Rgba, Icon),
    /// A station's logo of `size` reference px (`L.logo`).
    Logo(Logo<'p>, f32),
    /// A channel's logo `size` reference px high and 1.4 times as wide
    /// (`chLogo` of `online.js`).
    Wide(Logo<'p>, f32),
    /// A picture from a URL `w` x `h` reference px, rounded 8, filling
    /// its box (a series' poster beside its chapters, s12e).
    Thumb(&'p str, f32, f32),
    /// A plain icon (`.r .ic`: 19, the secondary text colour).
    Glyph(Icon),
    /// Spotify's liked songs (`spotify.js`, likedRow): a tile of `size`
    /// reference px, the violet-to-pink gradient, a white heart.
    Liked(f32),
    /// A picture from a URL in a circle of `size` reference px (an
    /// artist, s33c).
    Round(&'p str, f32),
}

/// The liked songs' gradient (`linear-gradient(140deg, #5E5CE6, #BF5AF2
/// 60%, #FF375F)`, its two ends: `shaded` takes two colours).
pub const LIKED: archr_ui::theme::Gradient = archr_ui::theme::Gradient {
    from: Rgba {
        r: 0x5E,
        g: 0x5C,
        b: 0xE6,
        a: 0xFF,
    },
    to: Rgba {
        r: 0xFF,
        g: 0x37,
        b: 0x5F,
        a: 0xFF,
    },
    // CSS's 140deg (0 is left to right here, CSS's 90).
    angle: 50.,
};

/// The liked songs' tile at `rect`, rounded `radius`, its heart `icon` px.
pub fn liked_tile(f: &mut Frame, rect: Rect, radius: f32, icon: i32) -> Result<(), String> {
    f.shapes.shaded(f.canvas, rect, radius, &LIKED, None)?;
    let c = rect.center();
    f.svg(
        crate::screens::icons::HEART_FILLED,
        square(c.x(), c.y(), icon),
        white(0xFF),
    )
}

/// The picture at `url` filling `rect` (cut to its shape), rounded
/// `radius`; until it comes (or without one) a tile of the raised surface
/// with `mark` in the middle.
pub fn picture(
    f: &mut Frame,
    cx: &Cx,
    url: &str,
    side: u32,
    rect: Rect,
    radius: f32,
    mark: Icon,
) -> Result<(), String> {
    let r = f.radius(rect, radius);
    let got = if url.is_empty() {
        None
    } else {
        f.art.get(url, side)
    };
    if let Some(texture) = got {
        let q = texture.query();
        let crop = fill_crop(q.width, q.height, rect.width(), rect.height());
        return f.shapes.cover(f.canvas, texture, rect, r, 255, crop);
    }
    f.fill(rect, radius, cx.theme.surface_elevated)?;
    let mark_px = (rect.width().min(rect.height()) as f32 * 0.38) as i32;
    let c = rect.center();
    icon(f, mark, square(c.x(), c.y(), mark_px), cx.theme.muted)
}

/// A station's or channel's logo (`L.logo` of the mock-ups): its picture
/// once fetched ([`crate::art::RemoteArt`]), else a tile of `color` with
/// `mark` in bold white, a hairline inside its edge.
#[derive(Clone, Copy)]
pub struct Logo<'a> {
    pub mark: &'a str,
    pub color: Rgba,
    pub url: Option<&'a str>,
}

/// Draws `logo` in `rect` (rounded a quarter of its side), its mark at
/// `font` px.
pub fn logo(f: &mut Frame, cx: &Cx, rect: Rect, logo: &Logo, font: u16) -> Result<(), String> {
    let radius = rect.width().min(rect.height()) as f32 / 4.;
    let side = rect.width().max(rect.height());
    let r = f.radius(rect, radius);
    if let Some(texture) = logo.url.and_then(|u| f.art.get_logo(u, side)) {
        let q = texture.query();
        let crop = fill_crop(q.width, q.height, rect.width(), rect.height());
        f.shapes.cover(f.canvas, texture, rect, r, 255, crop)?;
    } else {
        f.fill(rect, radius, logo.color)?;
        let st = style(Face::Bold, font, white(0xFF));
        let lh = line_h(st.size);
        f.text(
            logo.mark,
            st,
            Rect::new(
                rect.x(),
                rect.center().y() - lh as i32 / 2,
                rect.width(),
                lh,
            ),
            Align::Center,
        )?;
    }
    let hair = cx.m.scale.round().max(1.);
    f.shapes.ring(f.canvas, rect, r, hair, white(0x1F))
}

/// Lucide `check` with the thick stroke of `.fm .r .mk svg` (3).
const MARK_CHECK: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M20 6 9 17l-5-5\"/></svg>";

/// What sits at the right of a row, after the value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Trail {
    None,
    /// The playing row's bars (`eqBars(3)`).
    Bars,
    /// A favorite (`heart`, #FF375F).
    Heart,
    /// A folder or a place (`chev`).
    Chevron,
    /// The chosen value of a picker: a check of 18 in the text colour, as
    /// S08f and S08g draw it (their pages have no `.chk` rule; the video
    /// pickers' accent check is `VIDEO_CSS`'s).
    Check,
    /// The video pickers' check (`VIDEO_CSS`, `.chk`: the accent).
    CheckAccent,
    /// A favourite channel (`star`, #FF9F0A).
    Star,
    /// A chapter watched to the end (`circle-check`, 18, the text colour).
    CircleCheck,
}

/// One list row (`.r`): its texts and parts.
pub struct Row<'a> {
    pub title: &'a str,
    pub sub: Option<&'a str>,
    pub value: Option<&'a str>,
    pub num: Option<usize>,
    pub lead: Lead<'a>,
    pub trail: Trail,
    pub focus: bool,
    pub playing: bool,
    /// A fill of its own (search results, #FFFFFF0D).
    pub fill: Option<Rgba>,
    /// The side covers are asked for at on this screen.
    pub cover_side: u32,
    /// `.bad`: the title in the danger colour (Options' Sair).
    pub danger: bool,
    /// The row's own `fill` stays under the focus ring (S05's `.nv .r`
    /// outranks `.r.focus`'s fill).
    pub keep_fill: bool,
    /// The value's colour (S31d's green "ok"); the secondary text's when
    /// None.
    pub value_ink: Option<Rgba>,
    /// Greyed: the title and the second line in the muted colour (an
    /// option that needs something first).
    pub dim: bool,
    /// A mark circle before the lead (`.mk`, the file manager): Some(on).
    pub mark: Option<bool>,
}

impl<'a> Row<'a> {
    pub fn new(title: &'a str) -> Self {
        Row {
            title,
            sub: None,
            value: None,
            num: None,
            lead: Lead::None,
            trail: Trail::None,
            focus: false,
            playing: false,
            fill: None,
            cover_side: 0,
            danger: false,
            keep_fill: false,
            value_ink: None,
            dim: false,
            mark: None,
        }
    }
}

/// A favourite channel's orange (`star` in s12b).
pub const STAR: Rgba = Rgba {
    r: 0xFF,
    g: 0x9F,
    b: 0x0A,
    a: 0xFF,
};

/// The favorite's red (`heart` in the mock-ups).
pub const HEART: Rgba = Rgba {
    r: 0xFF,
    g: 0x37,
    b: 0x5F,
    a: 0xFF,
};

/// Draws `row` in `rect` (its height: 44, or 54 with a second line).
pub fn row(f: &mut Frame, cx: &Cx, rect: Rect, row: &Row) -> Result<(), String> {
    let m = &cx.m;
    let radius = cx.m.r_item;
    if row.focus {
        let fill = match row.fill {
            Some(fill) if row.keep_fill => fill,
            _ => white(FOCUS_FILL),
        };
        f.fill(rect, radius, fill)?;
        ring(f, cx, rect, radius, 2.)?;
    } else if let Some(fill) = row.fill {
        f.fill(rect, radius, fill)?;
    }
    let mid = rect.y() + rect.height() as i32 / 2;
    let gap = m.px(12.);
    let mut x = rect.x() + m.px(12.);
    let mut right = rect.right() - m.px(12.);
    if let Some(n) = row.num {
        let st = style(Face::Regular, m.hint_px, cx.theme.muted);
        let w = m.px(22.);
        let s = n.to_string();
        let lh = line_h(st.size);
        f.text(
            &s,
            st,
            Rect::new(x, mid - lh as i32 / 2, w as u32, lh),
            Align::Right,
        )?;
        x += w + gap;
    }
    if let Some(on) = row.mark {
        // `.fm .r .mk`: 22 round, a 2 px #FFFFFF40 ring; marked, the accent
        // with a white check (stroke 3).
        let d = m.px(22.);
        let c = Rect::new(x, mid - d / 2, d as u32, d as u32);
        let r = d as f32 / 2.;
        if on {
            f.fill(c, r, cx.theme.highlight_bg)?;
            let i = m.px(14.);
            icon(
                f,
                Icon::Svg(MARK_CHECK),
                square(c.center().x(), c.center().y(), i),
                white(0xFF),
            )?;
        } else {
            let r = f.radius(c, r);
            f.shapes
                .ring(f.canvas, c, r, m.px(2.) as f32, white(0x40))?;
        }
        x += d + gap;
    }
    match &row.lead {
        Lead::None => {}
        Lead::Cover(path, size) => {
            let s = m.px(*size);
            let mark = Icon::Svg(crate::screens::icons::MUSIC);
            cover(
                f,
                cx,
                *path,
                row.cover_side,
                Rect::new(x, mid - s / 2, s as u32, s as u32),
                8. * m.scale,
                mark,
            )?;
            x += s + gap;
        }
        Lead::Logo(l, size) => {
            let s = m.px(*size);
            let font = m.px(if l.mark.chars().count() > 2 { 14. } else { 15. }) as u16;
            logo(
                f,
                cx,
                Rect::new(x, mid - s / 2, s as u32, s as u32),
                l,
                font,
            )?;
            x += s + gap;
        }
        Lead::Wide(l, size) => {
            let h = m.px(*size);
            let w = m.px(*size * 1.4);
            let font = m.px(if l.mark.chars().count() > 3 { 14. } else { 15. }) as u16;
            logo(
                f,
                cx,
                Rect::new(x, mid - h / 2, w as u32, h as u32),
                l,
                font,
            )?;
            x += w + gap;
        }
        Lead::Thumb(url, w, h) => {
            let (w, h) = (m.px(*w), m.px(*h));
            picture(
                f,
                cx,
                url,
                row.cover_side.max(w as u32),
                Rect::new(x, mid - h / 2, w as u32, h as u32),
                8. * m.scale,
                Icon::Svg(crate::screens::icons::FILM),
            )?;
            x += w + gap;
        }
        Lead::Glyph(mark) => {
            let i = m.px(19.);
            let ink = if row.danger {
                cx.theme.danger
            } else {
                cx.theme.text_secondary
            };
            icon(f, *mark, square(x + i / 2, mid, i), ink)?;
            x += i + gap;
        }
        Lead::Liked(size) => {
            let s = m.px(*size);
            let tile = Rect::new(x, mid - s / 2, s as u32, s as u32);
            // `.tile-ic`'s white heart (the outline), 17 px.
            f.shapes
                .shaded(f.canvas, tile, 6. * m.scale, &LIKED, None)?;
            let c = tile.center();
            f.svg(
                crate::screens::icons::HEART,
                square(c.x(), c.y(), m.px(17.)),
                white(0xFF),
            )?;
            x += s + gap;
        }
        Lead::Round(url, size) => {
            let s = m.px(*size);
            picture(
                f,
                cx,
                url,
                row.cover_side.max(s as u32),
                Rect::new(x, mid - s / 2, s as u32, s as u32),
                s as f32 / 2.,
                Icon::Svg(crate::screens::icons::MUSIC),
            )?;
            x += s + gap;
        }
        Lead::Tile(color, mark) => {
            let s = m.px(30.);
            let tile = Rect::new(x, mid - s / 2, s as u32, s as u32);
            f.fill(tile, 8. * m.scale, *color)?;
            let i = m.px(17.);
            icon(f, *mark, square(x + s / 2, mid, i), white(0xFF))?;
            x += s + gap;
        }
    }
    // Right side, from the edge in: chevron, trail, value.
    match row.trail {
        Trail::Chevron => {
            let i = m.px(16.);
            f.icon(
                Glyph::ChevronRight,
                Rect::new(right - i, mid - i / 2, i as u32, i as u32),
                cx.theme.muted,
            )?;
            right -= i + gap;
        }
        Trail::Heart => {
            let i = m.px(18.);
            f.svg(
                crate::screens::icons::HEART,
                Rect::new(right - i, mid - i / 2, i as u32, i as u32),
                HEART,
            )?;
            right -= i + gap;
        }
        Trail::Star => {
            let i = m.px(18.);
            f.svg(
                crate::screens::icons::STAR,
                Rect::new(right - i, mid - i / 2, i as u32, i as u32),
                STAR,
            )?;
            right -= i + gap;
        }
        Trail::CircleCheck => {
            let i = m.px(18.);
            f.svg(
                crate::screens::icons::CIRCLE_CHECK,
                Rect::new(right - i, mid - i / 2, i as u32, i as u32),
                cx.theme.text,
            )?;
            right -= i + gap;
        }
        Trail::Bars => {
            let w = bars(f, cx, right, mid, 3)?;
            right -= w + gap;
        }
        Trail::Check | Trail::CheckAccent => {
            let i = m.px(18.);
            let ink = if row.trail == Trail::Check {
                cx.theme.text
            } else {
                cx.theme.highlight_bg
            };
            f.icon(
                Glyph::Check,
                Rect::new(right - i, mid - i / 2, i as u32, i as u32),
                ink,
            )?;
            right -= i + gap;
        }
        Trail::None => {}
    }
    if let Some(v) = row.value {
        let st = style(
            Face::Regular,
            m.hint_px,
            row.value_ink.unwrap_or(cx.theme.text_secondary),
        );
        let w = f.measure(v, st) as i32;
        let lh = line_h(st.size);
        f.text(
            v,
            st,
            Rect::new(right - w, mid - lh as i32 / 2, w as u32 + 1, lh),
            Align::Left,
        )?;
        right -= w + gap;
    }
    let width = (right - x).max(1) as u32;
    let title_st = Style {
        face: if row.focus {
            Face::Semibold
        } else {
            Face::Regular
        },
        size: m.body_px,
        color: if row.danger {
            cx.theme.danger
        } else if row.dim {
            cx.theme.muted
        } else if row.playing {
            cx.theme.highlight_bg
        } else {
            cx.theme.text
        },
        tracking: 0,
    };
    let th = line_h(title_st.size);
    match row.sub {
        Some(sub) => {
            let sub_ink = if row.dim {
                cx.theme.muted
            } else {
                cx.theme.text_secondary
            };
            let sub_st = style(Face::Regular, m.small_px, sub_ink);
            let sh = line_h(sub_st.size);
            let total = th as i32 + m.px(2.) + sh as i32;
            let y = mid - total / 2;
            f.text(row.title, title_st, Rect::new(x, y, width, th), Align::Left)?;
            f.text(
                sub,
                sub_st,
                Rect::new(x, y + th as i32 + m.px(2.), width, sh),
                Align::Left,
            )?;
        }
        None => {
            f.text(
                row.title,
                title_st,
                Rect::new(x, mid - th as i32 / 2, width, th),
                Align::Left,
            )?;
        }
    }
    Ok(())
}

/// The bars of what plays (`.eq`, `n` bars of 3 px, 14 high) ending at
/// `right`; their width.
pub fn bars(f: &mut Frame, cx: &Cx, right: i32, mid: i32, n: usize) -> Result<i32, String> {
    const HEIGHTS: [i32; 6] = [60, 100, 45, 80, 30, 90];
    let m = &cx.m;
    let (bw, gap, full) = (m.px(3.), m.px(2.), m.px(14.));
    let w = bw * n as i32 + gap * (n as i32 - 1);
    let mut x = right - w;
    for part in HEIGHTS.iter().take(n) {
        let h = (full * part / 100).max(1);
        f.fill(
            Rect::new(x, mid + full / 2 - h, bw as u32, h as u32),
            m.scale,
            cx.theme.highlight_bg,
        )?;
        x += bw + gap;
    }
    Ok(w)
}

/// One line of `text` with its top at `y`, ellipsis past `width`; the
/// line's height.
pub fn line(f: &mut Frame, s: &str, st: Style, x: i32, y: i32, width: i32) -> Result<i32, String> {
    let h = line_h(st.size);
    f.text(s, st, Rect::new(x, y, width.max(1) as u32, h), Align::Left)?;
    Ok(h as i32)
}

/// `s` centered in `width` from `x`, top at `y`; the line's height.
pub fn line_centered(
    f: &mut Frame,
    s: &str,
    st: Style,
    x: i32,
    y: i32,
    width: i32,
) -> Result<i32, String> {
    let h = line_h(st.size);
    f.text(
        s,
        st,
        Rect::new(x, y, width.max(1) as u32, h),
        Align::Center,
    )?;
    Ok(h as i32)
}

/// Up to two lines of `s` in `width` (words kept whole, the second cut
/// with an ellipsis): the lines.
pub fn wrap2(f: &mut Frame, s: &str, st: Style, width: i32) -> Vec<String> {
    if f.measure(s, st) as i32 <= width {
        return vec![s.to_owned()];
    }
    let words: Vec<&str> = s.split(' ').collect();
    let mut first = String::new();
    let mut used = 0;
    for (i, w) in words.iter().enumerate() {
        let next = if first.is_empty() {
            (*w).to_owned()
        } else {
            format!("{first} {w}")
        };
        if f.measure(&next, st) as i32 > width && !first.is_empty() {
            break;
        }
        first = next;
        used = i + 1;
    }
    let rest = words[used..].join(" ");
    if rest.is_empty() {
        vec![first]
    } else {
        vec![first, rest]
    }
}

/// [`wrap_with`] measuring with the frame's fonts.
pub fn wrap(f: &mut Frame, s: &str, st: Style, width: i32, max: usize) -> Vec<String> {
    wrap_with(s, width, max, |t| f.measure(t, st) as i32)
}

/// `s` in lines no wider than `width` (by `measure`), at most `max`, the
/// last holding the rest (cut when drawn). Lines break at spaces and
/// between CJK characters (Chinese has no spaces), never before a closing
/// mark (`。`, `，` ...); a word wider than `width` stays whole.
pub fn wrap_with(
    s: &str,
    width: i32,
    max: usize,
    mut measure: impl FnMut(&str) -> i32,
) -> Vec<String> {
    // The pieces a line may break between, each with whether a space
    // goes before it.
    let mut pieces: Vec<(String, bool)> = Vec::new();
    for (n, word) in s.split(' ').filter(|w| !w.is_empty()).enumerate() {
        let mut space = n > 0;
        let mut run = String::new();
        for c in word.chars() {
            if closing_mark(c) {
                // Stays with what it closes; a line may break after it.
                match pieces.last_mut() {
                    Some(last) if run.is_empty() && !space => last.0.push(c),
                    _ => {
                        run.push(c);
                        pieces.push((std::mem::take(&mut run), space));
                        space = false;
                    }
                }
            } else if cjk(c) {
                if !run.is_empty() {
                    pieces.push((std::mem::take(&mut run), space));
                    space = false;
                }
                pieces.push((c.to_string(), space));
                space = false;
            } else {
                run.push(c);
            }
        }
        if !run.is_empty() {
            pieces.push((run, space));
        }
    }
    let max = max.max(1);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for (piece, space) in pieces {
        let next = if line.is_empty() {
            piece.clone()
        } else if space {
            format!("{line} {piece}")
        } else {
            format!("{line}{piece}")
        };
        if !line.is_empty() && lines.len() + 1 < max && measure(&next) > width {
            lines.push(std::mem::replace(&mut line, piece));
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A character lines may break around (Han, kana, Hangul, full-width).
fn cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// Marks that never start a line.
fn closing_mark(c: char) -> bool {
    matches!(
        c,
        '。' | '，' | '、' | '！' | '？' | '；' | '：' | '）' | '」' | '』' | '》' | '〉' | '】'
    )
}

/// The empty state between `top` and `bottom`: an icon, a title, a hint
/// and, while the daemon is away, a warning.
pub fn empty(
    f: &mut Frame,
    cx: &Cx,
    (top, bottom): (i32, i32),
    title: &str,
    hint: Option<&str>,
) -> Result<(), String> {
    crate::screens::empty::draw(f, cx, (top, bottom), title, hint)
}

/// The toast (`.toast`): a glass capsule under the top bar.
pub fn toast(f: &mut Frame, cx: &Cx) -> Result<(), String> {
    let Some(t) = &cx.toast else {
        return Ok(());
    };
    let m = &cx.m;
    let st = style(Face::Semibold, m.body_px, cx.theme.text);
    let tw = (f.measure(&t.text, st) as i32).min(m.w as i32 - 2 * m.pad - m.px(36.));
    let h = m.px(44.);
    let w = m.px(18.) * 2 + tw;
    let x = (m.w as i32 - w) / 2;
    let y = m.px(64.);
    let pane = (
        Rgba {
            r: 0x26,
            g: 0x26,
            b: 0x2E,
            a: 0xDE,
        },
        white(0x26),
        Some(white(0x33)),
    );
    f.panel(Rect::new(x, y, w as u32, h as u32), h as f32 / 2., pane)?;
    let lh = line_h(st.size);
    f.text(
        &t.text,
        st,
        Rect::new(
            x + m.px(18.),
            y + (h - lh as i32) / 2,
            tw.max(1) as u32 + 1,
            lh,
        ),
        Align::Left,
    )
}

/// The top bar, the tabs with `active` lit, the footer; the content's
/// top and bottom.
pub fn tab_chrome(
    f: &mut Frame,
    cx: &Cx,
    active: usize,
    hints: &[(crate::nav::Hint, &'static str)],
) -> Result<(i32, i32), String> {
    chrome::top_bar(
        f,
        cx,
        Some(&cx.t("player.crumb.home")),
        &cx.t("player.title.library"),
    )?;
    let mut tabs: Vec<chrome::Tab> = TAB_LABELS
        .iter()
        .map(|k| chrome::Tab::Text(cx.t(k)))
        .collect();
    tabs.push(chrome::Tab::Icon(Glyph::Search));
    // Eight tabs: each loses 4 px a side so the capsule and its L1/R1
    // keys still fit 640 px (`spotify.js`, SP_CSS).
    let top = chrome::tabs_padded(f, cx, &tabs, active, 8.)?;
    chrome::footer(f, cx, hints)?;
    Ok((top, cx.m.h as i32 - cx.m.foot_h))
}

/// The mock-ups' tabs (`media.js`, LIB_TABS, and `spotify.js`'s Spotify
/// before the search), search as an icon.
pub const TAB_LABELS: [&str; 7] = [
    "player.tab.music",
    "player.tab.videos",
    "player.tab.artists",
    "player.tab.albums",
    "player.tab.folders",
    "player.tab.favorites",
    "player.tab.spotify",
];

/// `controls.js`, `confirm`: the hints under a question.
pub const ASK_HINTS: &[(crate::nav::Hint, &str)] = &[
    (crate::nav::Hint::A, "player.hint.confirm"),
    (crate::nav::Hint::LR, "player.hint.choose"),
    (crate::nav::Hint::B, "player.hint.cancel"),
];
/// `.scrim` (#000000C2) and `.dialog` (#2A2A33D9).
pub const SCRIM: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0xC2,
};
const DIALOG_FILL: Rgba = Rgba {
    r: 0x2A,
    g: 0x2A,
    b: 0x33,
    a: 0xD9,
};

/// A yes/no question about something that cannot be undone (S21's
/// "Apagar a playlist?", S10c's "Substituir a playlist?").
pub struct Ask<'a> {
    /// Drawn on the danger tint at the top.
    pub glyph: Glyph,
    pub title: &'a str,
    pub text: &'a str,
    /// The red button's label.
    pub action: &'a str,
}

/// The mock-ups' `.dialog` (s03f) over a scrim: the icon on the danger
/// tint, the title, the text, Cancelar and the red action; `ok` is the
/// action's focus. Draws the question's footer too.
pub fn ask(f: &mut Frame, cx: &Cx, q: &Ask, ok: bool) -> Result<(), String> {
    let cancel = cx.t("player.hint.cancel");
    let danger = cx.theme.danger;
    dialog(
        f,
        cx,
        &Dialog {
            icon: Icon::Glyph(q.glyph),
            tint: danger,
            title: q.title,
            text: q.text,
            cancel: &cancel,
            action: q.action,
            action_fill: danger,
            action_text: white(0xFF),
            hints: ASK_HINTS,
            toggles: &[],
        },
        if ok {
            DialogFocus::Action
        } else {
            DialogFocus::Cancel
        },
    )
}

/// A `.dialog`'s card at `rect` (over a scrim already drawn).
pub fn dialog_base(f: &mut Frame, cx: &Cx, rect: Rect) -> Result<(), String> {
    card(f, cx, rect, 26. * cx.m.scale, DIALOG_FILL)
}

/// A translucent card over the scrim (`.dialog`, `.menu`, `.sheet`: `fill`
/// with the border and the light along the top).
pub fn card(f: &mut Frame, cx: &Cx, rect: Rect, radius: f32, fill: Rgba) -> Result<(), String> {
    // `backdrop-filter: blur(30)`: what is behind the card melts into
    // the scrimmed background; no text or border of the screen under it
    // shows through the translucent fill.
    let bg = cx.theme.background;
    let under = |c: u8| (u16::from(c) * u16::from(0xFF - SCRIM.a) / 0xFF) as u8;
    f.fill(
        rect,
        radius,
        Rgba {
            r: under(bg.r),
            g: under(bg.g),
            b: under(bg.b),
            a: 0xFF,
        },
    )?;
    f.panel(rect, radius, (fill, white(0x26), Some(white(0x33))))
}

/// What has the focus in a [`dialog`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DialogFocus {
    Cancel,
    Action,
    /// One of its toggle rows.
    Toggle(usize),
}

/// `.tog` (40 by 24, `.on`: the success colour) ending at `end`, centred
/// on `mid`.
pub fn switch(f: &mut Frame, cx: &Cx, end: i32, mid: i32, on: bool) -> Result<(), String> {
    let m = cx.m;
    let (tw, th) = (m.px(40.), m.px(24.));
    let t = Rect::new(end - tw, mid - th / 2, tw as u32, th as u32);
    let fill = if on { cx.theme.success } else { white(0x29) };
    f.fill(t, 12. * m.scale, fill)?;
    let k = m.px(20.);
    let kx = t.x() + if on { m.px(18.) } else { m.px(2.) };
    f.fill(
        Rect::new(kx, mid - k / 2, k as u32, k as u32),
        k as f32 / 2.,
        white(0xFF),
    )
}

/// `lib.js`'s `notice` and `ask`: a `.dialog` with its icon on a tint of
/// `tint`, the title, the text, the cancel button and the action.
pub struct Dialog<'a> {
    pub icon: Icon,
    /// The icon's colour (its circle is this at 0x29).
    pub tint: Rgba,
    pub title: &'a str,
    pub text: &'a str,
    /// The left button (Cancelar, Voltar).
    pub cancel: &'a str,
    /// The right button (the action).
    pub action: &'a str,
    /// `.btn.red` (the danger colour, white text) or `.btn.pri` (the text
    /// colour, black text).
    pub action_fill: Rgba,
    pub action_text: Rgba,
    /// The footer under the dialog.
    pub hints: &'static [(crate::nav::Hint, &'static str)],
    /// Rows with a switch between the text and the buttons (`.group` of
    /// `.r` with `.tog`, s03d): their title and whether they are on.
    pub toggles: &'a [(&'a str, bool)],
}

/// The most lines a dialog's text takes (the last holds the rest).
pub const DIALOG_LINES: usize = 5;

/// The dialog over a scrim on whatever was drawn, `focus` on a button or
/// a toggle row. Draws its footer too.
pub fn dialog(f: &mut Frame, cx: &Cx, d: &Dialog, focus: DialogFocus) -> Result<(), String> {
    let m = cx.m;
    let s = m.scale;
    f.fill(Rect::new(0, 0, m.w, m.h), 0., SCRIM)?;
    // `.dialog`: 400 wide, padding 22 22 20, gap 12.
    let (pad, gap) = (m.px(22.), m.px(12.));
    let w = m.px(400.).min(m.w as i32 - 2 * m.pad);
    let inner = w - 2 * pad;
    let dt = Style {
        face: Face::Bold,
        size: ((19. * s - 0.01).ceil() as u16).max(1),
        color: cx.theme.text,
        tracking: (-0.01 * 19. * s * 64.).round() as i16,
    };
    let dd = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
    let lines = wrap(f, d.text, dd, inner, DIALOG_LINES);
    let (icon, btn) = (m.px(44.), m.px(40.));
    let dt_h = (19. * 1.2 * s).round() as i32;
    let dd_line = (15. * 1.35 * s).round() as i32;
    let dd_h = dd_line * lines.len() as i32;
    // `.group` (padding 2, border 1) of 44-high rows.
    let (row_h, group_pad) = (m.px(44.), m.px(2.));
    let group_h = if d.toggles.is_empty() {
        0
    } else {
        2 * group_pad + d.toggles.len() as i32 * row_h + gap
    };
    let h = pad + icon + gap + dt_h + gap + dd_h + gap + group_h + m.px(4.) + btn + m.px(20.);
    let x = (m.w as i32 - w) / 2;
    let y = (m.h as i32 - h) / 2;
    let rect = Rect::new(x, y, w as u32, h as u32);
    dialog_base(f, cx, rect)?;
    let mut ty = y + pad;
    let c = Rect::new(x + (w - icon) / 2, ty, icon as u32, icon as u32);
    f.fill(c, icon as f32 / 2. - 0.5, Rgba { a: 0x29, ..d.tint })?;
    self::icon(
        f,
        d.icon,
        square(c.center().x(), c.center().y(), m.px(22.)),
        d.tint,
    )?;
    ty += icon + gap;
    let lh = line_h(dt.size) as i32;
    line_centered(f, d.title, dt, x + pad, ty + dt_h / 2 - lh / 2, inner)?;
    ty += dt_h + gap;
    let lh = line_h(dd.size) as i32;
    for l in &lines {
        line_centered(f, l, dd, x + pad, ty + dd_line / 2 - lh / 2, inner)?;
        ty += dd_line;
    }
    ty += gap;
    if !d.toggles.is_empty() {
        let g = Rect::new(x + pad, ty, inner as u32, (group_h - gap) as u32);
        f.panel(g, m.r_card, (white(0x0D), white(0x14), None))?;
        let title = style(Face::Regular, m.body_px, cx.theme.text);
        for (n, (text, on)) in d.toggles.iter().enumerate() {
            let r = Rect::new(
                g.x() + group_pad,
                g.y() + group_pad + n as i32 * row_h,
                (inner - 2 * group_pad) as u32,
                row_h as u32,
            );
            let focused = focus == DialogFocus::Toggle(n);
            if focused {
                f.fill(r, m.r_item, white(FOCUS_FILL))?;
                ring(f, cx, r, m.r_item, 2.)?;
            } else if n > 0 && focus != DialogFocus::Toggle(n - 1) {
                // `.group .r + .r::before`: the hairline between rows.
                f.fill(
                    Rect::new(
                        r.x() + m.px(12.),
                        r.y() - 1,
                        (r.width() as i32 - 2 * m.px(12.)).max(1) as u32,
                        1,
                    ),
                    0.,
                    white(0x14),
                )?;
            }
            let st = Style {
                face: if focused {
                    Face::Semibold
                } else {
                    Face::Regular
                },
                ..title
            };
            let mid = r.center().y();
            let sw = m.px(40.);
            let tw = r.width() as i32 - 3 * m.px(12.) - sw;
            line(
                f,
                text,
                st,
                r.x() + m.px(12.),
                mid - line_h(st.size) as i32 / 2,
                tw,
            )?;
            switch(f, cx, r.right() - m.px(12.), mid, *on)?;
        }
        ty += group_h;
    }
    ty += m.px(4.);
    // `.btns`: the cancel button, then the action, gap 10.
    let bg = m.px(10.);
    let bw = (inner - bg) / 2;
    let label = style(Face::Semibold, m.body_px, cx.theme.text);
    let (no, ok) = (focus == DialogFocus::Cancel, focus == DialogFocus::Action);
    for (n, (text, on)) in [(d.cancel, no), (d.action, ok)].iter().enumerate() {
        let r = Rect::new(x + pad + n as i32 * (bw + bg), ty, bw as u32, btn as u32);
        let fill = if n == 1 { d.action_fill } else { white(0x1F) };
        f.fill(r, btn as f32 / 2. - 0.5, fill)?;
        if *on {
            ring(f, cx, r, btn as f32 / 2., 2.)?;
        }
        let lh = line_h(label.size) as i32;
        let st = if n == 1 {
            Style {
                color: d.action_text,
                ..label
            }
        } else {
            label
        };
        f.text(
            text,
            st,
            Rect::new(r.x(), r.center().y() - lh / 2, r.width(), lh as u32),
            Align::Center,
        )?;
    }
    chrome::footer_with(f, cx, d.hints, false)
}
