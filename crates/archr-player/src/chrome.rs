//! What every screen shares, from the mock-ups' `lib.js` and `tokens.css`:
//! the background, the top bar (crumb, title, status capsule), the tab
//! capsule with its L1/R1 keys and the footer (now-playing chip, hints).
//! Colors come from the theme; sizes from `Metrics` (reference px x scale).
use crate::app::{Cx, Frame};
use crate::nav::Hint;
use archr_ui::kit::{Align, Face, Glyph, Rgba, Style};
use sdl2::rect::Rect;

/// White at `alpha` (the mock-ups' #FFFFFFxx fills).
pub fn white(alpha: u8) -> Rgba {
    Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: alpha,
    }
}

/// The theme's glass (fill, border, highlight), or its surface where it
/// has none.
pub fn glass(cx: &Cx) -> (Rgba, Rgba, Option<Rgba>) {
    match &cx.theme.glass {
        Some(g) => (g.fill, g.border, Some(g.highlight)),
        None => (cx.theme.surface, cx.theme.border, None),
    }
}

pub fn style(face: Face, size: u16, color: Rgba) -> Style {
    Style {
        face,
        size,
        color,
        tracking: 0,
    }
}

/// A title's style: the theme's tight tracking (`title_tracking`, em).
pub fn title_style(cx: &Cx, size: u16) -> Style {
    Style {
        face: Face::Bold,
        size,
        color: cx.theme.text,
        tracking: (cx.theme.title_tracking * f32::from(size) * 64.).round() as i16,
    }
}

/// The line box of a text of `size` px (`.ell`'s line-height 1.32).
pub fn line_h(size: u16) -> u32 {
    (f32::from(size) * 1.32).ceil() as u32
}

/// `s` with its left edge at `x`, centered on the line `mid`; its width.
pub fn label(f: &mut Frame, s: &str, st: Style, x: i32, mid: i32) -> Result<i32, String> {
    let w = f.measure(s, st);
    let h = line_h(st.size);
    f.text(
        s,
        st,
        Rect::new(x, mid - h as i32 / 2, w + 1, h),
        Align::Left,
    )?;
    Ok(w as i32)
}

/// The theme's background over the area drawn on (a fill, not a clear: a
/// clear would paint the bars Adaptação de tela leaves black).
pub fn background(f: &mut Frame, cx: &Cx) -> Result<(), String> {
    let t = &cx.theme;
    let (w, h) = f.size();
    f.canvas.set_draw_color(sdl2::pixels::Color::RGBA(
        t.background.r,
        t.background.g,
        t.background.b,
        255,
    ));
    f.canvas.fill_rect(Rect::new(0, 0, w, h))?;
    if let Some(g) = &t.gradient {
        f.shapes
            .shaded(f.canvas, Rect::new(0, 0, w, h), 0., g, None)?;
    }
    Ok(())
}

/// The top bar: the crumb back to `crumb`, the `title` and the status.
pub fn top_bar(f: &mut Frame, cx: &Cx, crumb: Option<&str>, title: &str) -> Result<(), String> {
    let m = &cx.m;
    let mid = m.top_h / 2;
    let pane = glass(cx);
    let mut x = m.pad;
    if let Some(crumb) = crumb {
        let st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
        let icon = m.px(16.);
        let tw = f.measure(crumb, st) as i32;
        let w = m.px(8.) + icon + m.px(4.) + tw + m.px(12.);
        let h = m.crumb_h;
        f.panel(
            Rect::new(x, mid - h / 2, w as u32, h as u32),
            h as f32 / 2.,
            pane,
        )?;
        let ix = x + m.px(8.);
        f.icon(
            Glyph::ChevronLeft,
            Rect::new(ix, mid - icon / 2, icon as u32, icon as u32),
            cx.theme.text_secondary,
        )?;
        label(f, crumb, st, ix + icon + m.px(4.), mid)?;
        x += w + m.gap;
    }
    if !title.is_empty() {
        label(f, title, title_style(cx, m.title_px), x, mid)?;
    }
    status(f, cx)
}

/// The status capsule at the right of the top bar: Wi-Fi, the saved
/// city when "Cidade na barra de status" is on (F116), clock, battery.
fn status(f: &mut Frame, cx: &Cx) -> Result<(), String> {
    let m = &cx.m;
    let pane = glass(cx);
    let st = style(Face::Semibold, m.hint_px, cx.theme.text);
    let icon = m.px(16.);
    let gap = m.px(9.);
    let clock = f.status.clock.clone();
    let battery = f.status.battery;
    let wifi = f.status.wifi;
    let percent = battery.map(|b| format!("{}%", b.percent));
    let clock_w = f.measure(&clock, st) as i32;
    let (batt_w, batt_h) = (m.px(22.), m.px(11.));
    let w = status_width(f, cx);
    let h = m.status_h;
    let mid = m.top_h / 2;
    let right = m.w as i32 - m.pad;
    let mut x = right - w;
    f.panel(
        Rect::new(x, mid - h / 2, w as u32, h as u32),
        h as f32 / 2.,
        pane,
    )?;
    x += m.px(12.);
    if wifi != archr_ui::status::Radio::Off {
        let ink = if wifi == archr_ui::status::Radio::Connected {
            cx.theme.text
        } else {
            cx.theme.muted
        };
        f.icon(
            Glyph::Wifi,
            Rect::new(x, mid - icon / 2, icon as u32, icon as u32),
            ink,
        )?;
        x += icon + gap;
    }
    if let Some(city) = cx.weather.status_city() {
        let city_st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
        label(f, city, city_st, x, mid)?;
        x += f.measure(city, city_st) as i32 + gap;
    }
    label(f, &clock, st, x, mid)?;
    x += clock_w;
    if let (Some(b), Some(p)) = (battery, percent) {
        x += gap;
        let body = Rect::new(x, mid - batt_h / 2, batt_w as u32, batt_h as u32);
        let line = (1.5 * m.scale).max(1.);
        f.shapes
            .ring(f.canvas, body, 3. * m.scale, line, cx.theme.text)?;
        let inset = m.px(3.);
        let inner = (batt_w - 2 * inset).max(1);
        let level = (inner * i32::from(b.percent.min(100)) / 100).max(1);
        f.fill(
            Rect::new(
                x + inset,
                body.y() + inset,
                level as u32,
                (batt_h - 2 * inset).max(1) as u32,
            ),
            1. * m.scale,
            cx.theme.text,
        )?;
        let nub = Rect::new(
            x + batt_w + m.px(1.),
            mid - m.px(2.),
            m.px(2.) as u32,
            m.px(4.) as u32,
        );
        f.fill(nub, 1. * m.scale, cx.theme.text)?;
        x += batt_w + m.px(4.) + m.px(8.);
        label(f, &p, st, x, mid)?;
    }
    Ok(())
}

/// The status capsule's width (Wi-Fi, clock, battery).
fn status_width(f: &mut Frame, cx: &Cx) -> i32 {
    let m = &cx.m;
    let st = style(Face::Semibold, m.hint_px, cx.theme.text);
    let (icon, gap) = (m.px(16.), m.px(9.));
    let clock = f.status.clock.clone();
    let battery = f.status.battery;
    let clock_w = f.measure(&clock, st) as i32;
    let pct_w = battery.map_or(0, |b| f.measure(&format!("{}%", b.percent), st) as i32);
    let mut w = m.px(12.) * 2 + clock_w;
    if f.status.wifi != archr_ui::status::Radio::Off {
        w += icon + gap;
    }
    if let Some(city) = cx.weather.status_city() {
        let city_st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
        w += f.measure(city, city_st) as i32 + gap;
    }
    if battery.is_some() {
        w += gap + m.px(22.) + m.px(4.) + m.px(8.) + pct_w;
    }
    w
}

/// The left edge of the status capsule (what the top bar's texts must
/// stop before).
pub fn status_left(f: &mut Frame, cx: &Cx) -> i32 {
    cx.m.w as i32 - cx.m.pad - status_width(f, cx)
}

/// One tab: a label, or an icon alone (search).
pub enum Tab {
    Text(String),
    Icon(Glyph),
    /// An icon (an SVG) before a word (`+18` with its lock).
    Marked(&'static str, String),
}

/// The tab capsule under the top bar, L1 and R1 at its sides; the y where
/// the content starts.
pub fn tabs(f: &mut Frame, cx: &Cx, tabs: &[Tab], active: usize) -> Result<i32, String> {
    tabs_padded(f, cx, tabs, active, 12.)
}

/// [`tabs`] with `pad` reference px each side of a tab's label (`.tb`,
/// 12; the library's eight tabs with Spotify, 8: `spotify.js`, SP_CSS).
pub fn tabs_padded(
    f: &mut Frame,
    cx: &Cx,
    tabs: &[Tab],
    active: usize,
    pad: f32,
) -> Result<i32, String> {
    tabs_keyed(f, cx, tabs, active, pad, Ok(cx.m.top_h))
}

/// The tab capsule of a screen's own views (`L.tabs(.., false)`: no L1 and
/// R1 beside it, the keys do other things there), its top at `top`; the y
/// where the content under it starts.
pub fn tabs_plain(
    f: &mut Frame,
    cx: &Cx,
    tabs: &[Tab],
    active: usize,
    top: i32,
) -> Result<i32, String> {
    tabs_keyed(f, cx, tabs, active, 12., Err(top))
}

fn tabs_keyed(
    f: &mut Frame,
    cx: &Cx,
    tabs: &[Tab],
    active: usize,
    pad: f32,
    place: Result<i32, i32>,
) -> Result<i32, String> {
    let m = &cx.m;
    // Ok(top): with L1 and R1; Err(top): the capsule alone.
    let (keys, top) = match place {
        Ok(top) => (true, top),
        Err(top) => (false, top),
    };
    let pane = glass(cx);
    let st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
    let on = style(Face::Semibold, m.hint_px, cx.theme.text);
    let icon = m.hint_px as i32;
    let (pad_in, gap_in, tab_pad) = (m.px(3.), m.px(2.), m.px(pad));
    let widths: Vec<i32> = tabs
        .iter()
        .map(|t| match t {
            Tab::Text(s) => f.measure(s, st).max(f.measure(s, on)) as i32 + 2 * tab_pad,
            Tab::Icon(_) => icon + 2 * tab_pad,
            Tab::Marked(_, s) => {
                icon + m.px(6.) + f.measure(s, st).max(f.measure(s, on)) as i32 + 2 * tab_pad
            }
        })
        .collect();
    let inner: i32 = widths.iter().sum::<i32>() + gap_in * (tabs.len() as i32 - 1).max(0);
    let cap_w = inner + 2 * pad_in;
    let (key_gap, key_w) = if keys { (m.px(8.), m.key_w) } else { (0, 0) };
    let total = key_w + key_gap + cap_w + key_gap + key_w;
    let h = m.tabs_h;
    let mid = top + h / 2;
    let mut x = (m.w as i32 - total) / 2;
    if keys {
        key(f, cx, "L1", x, mid, false)?;
    }
    x += key_w + key_gap;
    f.panel(
        Rect::new(x, top, cap_w as u32, h as u32),
        h as f32 / 2.,
        pane,
    )?;
    let tab_h = m.px(28.);
    let mut tx = x + pad_in;
    for (i, (tab, w)) in tabs.iter().zip(&widths).enumerate() {
        let lit = i == active;
        if lit {
            f.fill(
                Rect::new(tx, mid - tab_h / 2, *w as u32, tab_h as u32),
                tab_h as f32 / 2.,
                white(0x29),
            )?;
        }
        match tab {
            Tab::Text(s) => {
                let st = if lit { on } else { st };
                let tw = f.measure(s, st) as i32;
                label(f, s, st, tx + (w - tw) / 2, mid)?;
            }
            Tab::Icon(g) => {
                let ink = if lit {
                    cx.theme.text
                } else {
                    cx.theme.text_secondary
                };
                f.icon(
                    *g,
                    Rect::new(tx + tab_pad, mid - icon / 2, icon as u32, icon as u32),
                    ink,
                )?;
            }
            Tab::Marked(svg, s) => {
                let st = if lit { on } else { st };
                let ink = st.color;
                let tw = f.measure(s, st) as i32;
                let left = tx + (w - (icon + m.px(6.) + tw)) / 2;
                f.svg(
                    svg,
                    Rect::new(left, mid - icon / 2, icon as u32, icon as u32),
                    ink,
                )?;
                label(f, s, st, left + icon + m.px(6.), mid)?;
            }
        }
        tx += w + gap_in;
    }
    if keys {
        key(f, cx, "R1", x + cap_w + key_gap, mid, false)?;
    }
    Ok(top + h + m.px(10.))
}

/// A key cap (`.key`: L1, R1, START ...) with its left edge at `x`; its width.
fn key(f: &mut Frame, cx: &Cx, name: &str, x: i32, mid: i32, lit: bool) -> Result<i32, String> {
    key_h(f, cx, name, x, mid, lit, cx.m.key_h)
}

/// A key cap `h` px high beside content (s33g's L2/R2 around the
/// sections); its width.
pub fn key_cap(
    f: &mut Frame,
    cx: &Cx,
    name: &str,
    x: i32,
    mid: i32,
    h: i32,
) -> Result<i32, String> {
    key_h(f, cx, name, x, mid, false, h)
}

/// [`key`] `h` px high (S04's are 22).
fn key_h(
    f: &mut Frame,
    cx: &Cx,
    name: &str,
    x: i32,
    mid: i32,
    lit: bool,
    h: i32,
) -> Result<i32, String> {
    let m = &cx.m;
    let st = style(
        Face::Bold,
        m.small_px,
        if lit {
            Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            }
        } else {
            cx.theme.text
        },
    );
    let tw = f.measure(name, st) as i32;
    let w = m.key_w.max(tw + 2 * m.px(5.));
    let fill = if lit { cx.theme.text } else { white(0x33) };
    f.fill(
        Rect::new(x, mid - h / 2, w as u32, h as u32),
        6. * m.scale,
        fill,
    )?;
    label(f, name, st, x + (w - tw) / 2, mid)?;
    Ok(w)
}

/// The key caps of a hint (none for the round glyphs).
fn caps(hint: Hint) -> &'static [&'static str] {
    match hint {
        Hint::L1R1 => &["L1", "R1"],
        Hint::L2R2 => &["L2", "R2"],
        Hint::L3R3 => &["L3", "R3"],
        Hint::L1 => &["L1"],
        Hint::R1 => &["R1"],
        Hint::L2 => &["L2"],
        Hint::R2 => &["R2"],
        Hint::Start => &["START"],
        Hint::Select => &["SELECT"],
        _ => &[],
    }
}

/// Width of a hint's glyph (`lib.js`, `glyph`).
pub fn glyph_w(f: &mut Frame, cx: &Cx, hint: Hint) -> i32 {
    let m = &cx.m;
    let st = style(Face::Bold, m.small_px, cx.theme.text);
    let keys = caps(hint);
    if keys.is_empty() {
        return m.glyph;
    }
    let mut w = 0;
    for (i, k) in keys.iter().enumerate() {
        if i > 0 {
            w += m.px(6.);
        }
        w += m.key_w.max(f.measure(k, st) as i32 + 2 * m.px(5.));
    }
    w
}

fn glyph(f: &mut Frame, cx: &Cx, hint: Hint, x: i32, mid: i32, lit: bool) -> Result<(), String> {
    glyph_keyed(f, cx, hint, x, mid, lit, cx.m.key_h)
}

/// A hint's glyph with its left edge at `x`, its key caps `caps_h` high
/// (the footer's 20, S04's 22).
pub fn glyph_keyed(
    f: &mut Frame,
    cx: &Cx,
    hint: Hint,
    x: i32,
    mid: i32,
    lit: bool,
    caps_h: i32,
) -> Result<(), String> {
    let m = &cx.m;
    let keys = caps(hint);
    if !keys.is_empty() {
        let mut kx = x;
        for k in keys {
            kx += key_h(f, cx, k, kx, mid, false, caps_h)? + m.px(6.);
        }
        return Ok(());
    }
    let d = m.glyph;
    let circle = Rect::new(x, mid - d / 2, d as u32, d as u32);
    let letter = |f: &mut Frame, s: &str, lit: bool| -> Result<(), String> {
        let black = Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        f.fill(
            circle,
            d as f32 / 2.,
            if lit { cx.theme.text } else { white(0x38) },
        )?;
        let st = style(
            Face::Bold,
            m.small_px,
            if lit { black } else { cx.theme.text },
        );
        let tw = f.measure(s, st) as i32;
        label(f, s, st, x + (d - tw) / 2, mid).map(|_| ())
    };
    let arrow = |f: &mut Frame, g: Glyph| -> Result<(), String> {
        f.fill(circle, d as f32 / 2., white(0x38))?;
        let i = m.hint_px as i32;
        f.icon(
            g,
            Rect::new(x + (d - i) / 2, mid - i / 2, i as u32, i as u32),
            cx.theme.text,
        )
    };
    match hint {
        Hint::A => letter(f, "A", lit),
        Hint::B => letter(f, "B", lit),
        Hint::X => letter(f, "X", lit),
        Hint::Y => letter(f, "Y", lit),
        Hint::LR => arrow(f, Glyph::ArrowLeftRight),
        Hint::UD => arrow(f, Glyph::ArrowUpDown),
        // `I('move')`: the four arrows.
        Hint::DPad => {
            f.fill(circle, d as f32 / 2., white(0x38))?;
            let i = m.hint_px as i32;
            f.svg(
                crate::screens::icons::MOVE,
                Rect::new(x + (d - i) / 2, mid - i / 2, i as u32, i as u32),
                cx.theme.text,
            )
        }
        Hint::Right => arrow(f, Glyph::ArrowRight),
        // Key caps, drawn above.
        _ => Ok(()),
    }
}

/// The footer: the now-playing chip at the left (while something plays)
/// and the hints capsule at the right, labels from the catalog.
pub fn footer(f: &mut Frame, cx: &Cx, hints: &[(Hint, &'static str)]) -> Result<(), String> {
    footer_with(f, cx, hints, true)
}

/// The footer, the now-playing chip only with `chip` (the player's own
/// screens show what plays above it).
pub fn footer_with(
    f: &mut Frame,
    cx: &Cx,
    hints: &[(Hint, &'static str)],
    chip: bool,
) -> Result<(), String> {
    footer_dimmed(f, cx, hints, chip, &[])
}

/// [`footer_with`], the hints of `dim` greyed (an action that does nothing
/// here).
pub fn footer_dimmed(
    f: &mut Frame,
    cx: &Cx,
    hints: &[(Hint, &'static str)],
    chip: bool,
    dim: &[Hint],
) -> Result<(), String> {
    let m = &cx.m;
    let pane = glass(cx);
    let top = m.h as i32 - m.foot_h;
    let mid = top + m.foot_h / 2;
    let h = m.hints_h;
    let first = style(Face::Regular, m.hint_px, cx.theme.text);
    let rest = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
    let labels: Vec<String> = hints.iter().map(|(_, key)| cx.t(key)).collect();
    let mut parts = Vec::with_capacity(hints.len());
    let mut fixed = m.px(6.) + m.px(12.);
    for (i, ((hint, _), text)) in hints.iter().zip(&labels).enumerate() {
        let gw = glyph_w(f, cx, *hint);
        let tw = f.measure(text, if i == 0 { first } else { rest }) as i32;
        parts.push((gw, tw));
        fixed += gw + tw;
    }
    let right = m.w as i32 - m.px(12.);
    let (gap, inner) = hint_gaps(m, hints.len(), fixed, right - m.px(12.));
    let w = fixed + hints.len() as i32 * inner + hints.len().saturating_sub(1) as i32 * gap;
    let left = right - w;
    if let Some(item) = chip_item(cx).filter(|_| chip) {
        now_playing(f, cx, item, mid, left - m.px(8.))?;
    }
    if hints.is_empty() {
        return Ok(());
    }
    f.panel(
        Rect::new(left, mid - h / 2, w as u32, h as u32),
        h as f32 / 2.,
        pane,
    )?;
    let mut x = left + m.px(6.);
    for (i, (((hint, _), text), (gw, tw))) in hints.iter().zip(&labels).zip(&parts).enumerate() {
        if i > 0 {
            x += gap;
        }
        let lit = i == 0 && matches!(hint, Hint::A | Hint::B | Hint::X | Hint::Y);
        let off = dim.contains(hint);
        glyph(f, cx, *hint, x, mid, lit && !off)?;
        if off {
            // The glyph under a veil of the capsule's own glass.
            let d = m.glyph;
            f.fill(
                Rect::new(x, mid - d / 2, (*gw).max(d) as u32, d as u32),
                d as f32 / 2.,
                Rgba {
                    a: 0xA0,
                    ..cx.theme.background
                },
            )?;
        }
        x += gw + inner;
        let st = match (off, i == 0) {
            (true, _) => style(Face::Regular, m.hint_px, cx.theme.muted),
            (false, true) => first,
            (false, false) => rest,
        };
        label(f, text, st, x, mid)?;
        x += tw;
    }
    Ok(())
}

/// The left edge of the footer's hints capsule [`footer_with`] draws for
/// `hints` (what a status line at the footer's left must stop before).
pub fn hints_left(f: &mut Frame, cx: &Cx, hints: &[(Hint, &'static str)]) -> i32 {
    let m = &cx.m;
    let right = m.w as i32 - m.px(12.);
    if hints.is_empty() {
        return right;
    }
    let first = style(Face::Regular, m.hint_px, cx.theme.text);
    let rest = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
    let mut fixed = m.px(6.) + m.px(12.);
    for (i, (hint, key)) in hints.iter().enumerate() {
        let text = cx.t(key);
        fixed += glyph_w(f, cx, *hint) + f.measure(&text, if i == 0 { first } else { rest }) as i32;
    }
    let (gap, inner) = hint_gaps(m, hints.len(), fixed, right - m.px(12.));
    right - (fixed + hints.len() as i32 * inner + hints.len().saturating_sub(1) as i32 * gap)
}

/// The space between two hints and between a key and its label: the
/// mock-ups' 12 and 6 px, closed up to 4 and 3 when the labels of a
/// longer language would leave `room` ("Pause" went off the left edge in
/// German at 640x480).
fn hint_gaps(m: &crate::layout::Metrics, n: usize, fixed: i32, room: i32) -> (i32, i32) {
    let (gap, inner) = (m.px(12.), m.px(6.));
    let (n, between) = (n as i32, n.saturating_sub(1) as i32);
    if fixed + n * inner + between * gap <= room {
        return (gap, inner);
    }
    let (min_gap, min_inner) = (m.px(4.), m.px(3.));
    let spare = room - fixed - n * min_inner - between * min_gap;
    let extra = (gap - min_gap + inner - min_inner).max(1);
    // What is left is shared out in the mock-ups' proportion.
    let k = (spare.max(0) as f32 / (between + n).max(1) as f32).min(extra as f32);
    let share = |lo: i32, hi: i32| (lo + (k * (hi - lo) as f32 / extra as f32) as i32).min(hi);
    (share(min_gap, gap), share(min_inner, inner))
}

/// What the footer's chip shows: the open item, playing or paused; none
/// once the daemon stopped (the mock-ups' footer has no chip then).
pub fn chip_item(cx: &Cx) -> Option<&archr_player_proto::Item> {
    cx.now_playing
        .as_ref()
        .filter(|s| !s.stopped)
        .and_then(|s| s.item.as_ref())
}

/// The chip of what plays (`.foot .np`): art, bars, title; never past `limit`.
fn now_playing(
    f: &mut Frame,
    cx: &Cx,
    item: &archr_player_proto::Item,
    mid: i32,
    limit: i32,
) -> Result<i32, String> {
    let m = &cx.m;
    let pane = glass(cx);
    let title = item.title.clone().unwrap_or_else(|| {
        std::path::Path::new(&item.path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    let st = style(Face::Semibold, m.small_px, cx.theme.text);
    let x = m.px(12.);
    let art = m.px(26.);
    let bars = m.px(3.) * 3 + m.px(2.) * 2;
    let fixed = m.px(4.) + art + m.px(8.) + bars + m.px(8.) + m.px(12.);
    let max_w = m.px(240.).min(limit - x);
    if max_w <= fixed {
        return Ok(x);
    }
    let tw = (f.measure(&title, st) as i32).min(max_w - fixed);
    let w = fixed + tw;
    let h = m.hints_h;
    f.panel(
        Rect::new(x, mid - h / 2, w as u32, h as u32),
        h as f32 / 2.,
        pane,
    )?;
    let ax = x + m.px(4.);
    let art_rect = Rect::new(ax, mid - art / 2, art as u32, art as u32);
    let radius = f.radius(art_rect, 7. * m.scale);
    // Spotify's track: its cover from Spotify's server (RemoteArt).
    let spotify_cover = cx
        .now_playing
        .as_ref()
        .filter(|s| s.kind == Some(archr_player_proto::Kind::Spotify))
        .and_then(|s| s.spotify.as_ref()?.cover.clone());
    let texture = match &spotify_cover {
        Some(url) => f.art.get(url, art as u32),
        None => f.covers.any(std::path::Path::new(&item.path)),
    };
    match texture {
        Some(texture) => {
            let q = texture.query();
            let crop = crate::screens::ui::fill_crop(
                q.width,
                q.height,
                art_rect.width(),
                art_rect.height(),
            );
            f.shapes
                .cover(f.canvas, texture, art_rect, radius, 255, crop)?;
        }
        None => f.fill(art_rect, 7. * m.scale, cx.theme.highlight_bg)?,
    }
    let mut bx = ax + art + m.px(8.);
    let full = m.px(14.);
    for part in [60, 100, 40] {
        let bh = (full * part / 100).max(1);
        f.fill(
            Rect::new(bx, mid + full / 2 - bh, m.px(3.) as u32, bh as u32),
            1. * m.scale,
            cx.theme.highlight_bg,
        )?;
        bx += m.px(3.) + m.px(2.);
    }
    let tx = bx - m.px(2.) + m.px(8.);
    let lh = line_h(st.size);
    f.text(
        &title,
        st,
        Rect::new(tx, mid - lh as i32 / 2, tw as u32 + 1, lh),
        Align::Left,
    )?;
    Ok(x + w)
}
