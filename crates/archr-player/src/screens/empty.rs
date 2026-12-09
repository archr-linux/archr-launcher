//! The library's empty state: nothing scanned yet, an empty folder or no
//! favorites. An icon, a title, a hint and, while the daemon is away, a
//! warning, centered between the tabs and the footer.
use crate::app::{Cx, Frame};
use crate::chrome::{line_h, style};
use archr_ui::kit::{Align, Face, Glyph};
use sdl2::rect::Rect;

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
