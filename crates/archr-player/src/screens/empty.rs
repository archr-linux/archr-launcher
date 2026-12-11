//! The library's empty state: nothing scanned yet, an empty folder or no
//! favorites. An icon, a title, a hint and, while the daemon is away, a
//! warning, centered between the tabs and the footer.
use crate::app::{Cx, Frame};
use crate::chrome::{line_h, style};
use archr_ui::kit::{Align, Face, Glyph};
use sdl2::rect::Rect;

/// Where the empty state's icon and lines go inside `area` (x, top,
/// width, bottom): the icon centered, each text wrapped to the area's
/// width (at most 3 lines) and centered; the block centered vertically.
#[derive(Debug)]
pub struct Layout {
    pub icon_x: i32,
    pub icon_y: i32,
    /// (text, x, width, y, which text) of each line.
    pub lines: Vec<(String, i32, i32, i32, usize)>,
}

pub fn layout(
    (x, top, width, bottom): (i32, i32, i32, i32),
    icon: i32,
    texts: &[(&str, i32)],
    mut measure: impl FnMut(usize, &str) -> i32,
) -> Layout {
    let gap = icon / 6;
    let wrapped: Vec<(Vec<String>, i32)> = texts
        .iter()
        .enumerate()
        .map(|(n, (t, h))| {
            let lines = crate::screens::ui::wrap_with(t, width, 3, |s| measure(n, s));
            (lines, *h)
        })
        .collect();
    let mut total = icon + gap * 2;
    for (ls, h) in &wrapped {
        total += ls.len() as i32 * h + gap;
    }
    let mut y = top + ((bottom - top) - total).max(0) / 2;
    let icon_y = y;
    y += icon + gap * 2;
    let mut lines = Vec::new();
    for (n, (ls, h)) in wrapped.into_iter().enumerate() {
        for l in ls {
            lines.push((l, x, width, y, n));
            y += h;
        }
        y += gap;
    }
    Layout {
        icon_x: x + (width - icon) / 2,
        icon_y,
        lines,
    }
}

/// The empty state inside `area` (a list column beside a side card).
pub fn draw_in(
    f: &mut Frame,
    cx: &Cx,
    area: Rect,
    title: &str,
    hint: Option<&str>,
) -> Result<(), String> {
    let m = cx.m;
    let icon = m.px(40.);
    let h2 = style(Face::Semibold, m.px(18.) as u16, cx.theme.text);
    let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
    let warn = style(Face::Regular, m.small_px, cx.theme.warning);
    let away = cx.t("player.daemon.away");
    let mut items = vec![(title, h2)];
    if let Some(h) = hint {
        items.push((h, sub));
    }
    if !cx.daemon.connected() {
        items.push((away.as_str(), warn));
    }
    let pad = m.px(8.);
    let inner = (
        area.x() + pad,
        area.y(),
        (area.width() as i32 - 2 * pad).max(1),
        area.bottom(),
    );
    let texts: Vec<(&str, i32)> = items
        .iter()
        .map(|(t, st)| (*t, line_h(st.size) as i32))
        .collect();
    let l = layout(inner, icon, &texts, |n, s| f.measure(s, items[n].1) as i32);
    f.icon(
        Glyph::FolderOpen,
        Rect::new(l.icon_x, l.icon_y, icon as u32, icon as u32),
        cx.theme.muted,
    )?;
    for (text, lx, lw, ly, n) in &l.lines {
        let st = items[*n].1;
        f.text(
            text,
            st,
            Rect::new(*lx, *ly, (*lw).max(1) as u32, line_h(st.size)),
            Align::Center,
        )?;
    }
    Ok(())
}

pub fn draw(
    f: &mut Frame,
    cx: &Cx,
    (top, bottom): (i32, i32),
    title: &str,
    hint: Option<&str>,
) -> Result<(), String> {
    let m = cx.m;
    let width = (m.w as i32 - 2 * m.pad).max(1) as u32;
    let icon = m.px(40.);
    let h2 = style(Face::Semibold, m.px(18.) as u16, cx.theme.text);
    let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
    let warn = style(Face::Regular, m.small_px, cx.theme.warning);
    let away = cx.t("player.daemon.away");
    let lines = [
        (Some(title), h2),
        (hint, sub),
        ((!cx.daemon.connected()).then_some(away.as_str()), warn),
    ];
    let gap = m.px(6.);
    let mut total = icon + m.px(12.);
    for (text, st) in &lines {
        if text.is_some() {
            total += line_h(st.size) as i32 + gap;
        }
    }
    let mut y = top + ((bottom - top) - total).max(0) / 2;
    f.icon(
        Glyph::FolderOpen,
        Rect::new((m.w as i32 - icon) / 2, y, icon as u32, icon as u32),
        cx.theme.muted,
    )?;
    y += icon + m.px(12.);
    for (text, st) in &lines {
        let Some(text) = text else {
            continue;
        };
        let h = line_h(st.size);
        f.text(text, *st, Rect::new(m.pad, y, width, h), Align::Center)?;
        y += h as i32 + gap;
    }
    Ok(())
}
