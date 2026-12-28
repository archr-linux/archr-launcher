//! The screens' parts, as the mock-ups' renderer draws them (lib.js `UI`):
//! the status line, the footer, lists with sections, the text panel.
use crate::{
    font::Size,
    grid::{icon, Grid, Text, ROW},
};

/// What the status line shows on the right.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusLine {
    pub clock: String,
    /// Battery percent and charging; None hides it (no battery).
    pub battery: Option<(i32, bool)>,
    /// Wi-Fi bars (0 dim, the radio on and no network); None: radio off.
    pub wifi: Option<i32>,
    pub bluetooth: bool,
}

/// The status line: the title on the left; clock, Wi-Fi, battery right.
pub fn status(g: &mut Grid, title: &str, line: &StatusLine) {
    g.text(4, 1, title, Text::default().upper().max(g.w - 104));
    // Right to left, one gap between the ink of every item; the icons as
    // tall as a digit, standing on the text's baseline.
    let font = Size::Text.font();
    let cap = font.cap();
    let top = 1 + font.ascent - cap;
    let mut right = g.w - 4;
    if let Some((level, charging)) = line.battery {
        let percent = format!("{level}%");
        g.text(right, 1, &percent, Text::default().right());
        let (left, _) = font.ink(&percent);
        right = right - font.measure(&percent) + left - STATUS_GAP;
        right -= icon::BATTERY_W;
        icon::battery(g, right, top, level, charging);
        right -= STATUS_GAP;
    }
    if let Some(bars) = line.wifi {
        right -= icon::WIFI_W;
        icon::wifi_sized(g, right, top, bars, 3, cap);
        right -= STATUS_GAP;
    }
    if line.bluetooth {
        right -= icon::BLUETOOTH_W;
        icon::bluetooth(g, right, top, 3);
        right -= STATUS_GAP;
    }
    let (_, ink) = font.ink(&line.clock);
    g.text(right - ink, 1, &line.clock, Text::default());
    g.hl(0, 15, g.w, 3);
}

/// The gap between the status line's items, in logical pixels.
pub const STATUS_GAP: i32 = 4;

/// `text` cut with "…" to `max` pixels, as `Grid::text` cuts it.
pub fn fit(g: &Grid, text: &str, max: i32) -> String {
    if g.measure(text, Size::Text) <= max {
        return text.to_owned();
    }
    let mut end = text.len();
    let mut indices = text.char_indices().map(|(i, _)| i).rev();
    while end > 0 && g.measure(&format!("{}…", &text[..end]), Size::Text) > max {
        end = indices.next().unwrap_or(0);
    }
    format!("{}…", text[..end].trim_end())
}

/// The footer: each button's letter in a 1 px box, then its label.
/// Returns whether the hints fit.
pub fn footer(g: &mut Grid, hints: &[(&str, &str)], right: Option<&str>) -> bool {
    let y = g.h - 15;
    g.hl(0, y - 1, g.w, 3);
    let mut x = 4;
    for (button, label) in hints {
        let bw = g.measure(button, Size::Text) + 5;
        g.rect(x, y + 2, bw, 11, 3);
        g.text(x + 3, y, button, Text::default());
        x += bw + 3;
        x += g.text(x, y, label, Text::default()) + 9;
    }
    if let Some(right) = right {
        g.text(g.w - 4, y, right, Text::tone(2).right());
    }
    x - 9 <= g.w - 2
}

/// One row of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    /// A section heading (not selectable): `text` in capitals over dots.
    pub section: bool,
    /// The value on the right in tone 2 (a count, "app").
    pub right: Option<String>,
    pub dim: bool,
    pub star: bool,
    pub folder: bool,
    /// A switch, said "Ligado" or "Desligado".
    pub toggle: Option<bool>,
    pub check: Option<bool>,
    /// A value that changes with ◀ ▶ while selected.
    pub value: Option<String>,
    pub lock: bool,
    pub bars: Option<i32>,
}

impl Row {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
    pub fn section(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            section: true,
            ..Self::default()
        }
    }
    pub fn right(mut self, right: impl Into<String>) -> Self {
        self.right = Some(right.into());
        self
    }
}

/// Where a list goes and which row is selected.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub x0: i32,
    pub x1: i32,
    pub top: i32,
    pub bottom: i32,
    pub selected: usize,
}

/// The switches' words.
#[derive(Clone, Copy)]
pub struct Words<'a> {
    pub on: &'a str,
    pub off: &'a str,
}

/// The rows of a list: how many, and each one made only when shown (a list
/// of 2 000 games makes the dozen it draws, not 2 000 strings).
pub struct Rows<'a> {
    pub len: usize,
    pub row: &'a dyn Fn(usize) -> Row,
}
impl<'a> Rows<'a> {
    pub fn of(len: usize, row: &'a dyn Fn(usize) -> Row) -> Self {
        Self { len, row }
    }
}

/// A list of rows, scrolled to keep the selection in view, with a scroll
/// bar when it does not fit. Returns the first row shown and how many fit.
pub fn list(g: &mut Grid, rows: &Rows<'_>, at: Place, words: &Words<'_>) -> (usize, usize) {
    let Place {
        x0,
        x1,
        top,
        bottom,
        selected,
    } = at;
    let n = ((bottom - top) / ROW).max(0) as usize;
    let mut first = 0usize;
    if selected >= n {
        first = (selected as i64 - (n / 2) as i64)
            .min(rows.len as i64 - n as i64)
            .max(0) as usize;
    }
    let scroll = rows.len > n;
    let right = x1 - if scroll { 8 } else { 4 };
    for (i, index) in (first..rows.len.min(first + n)).enumerate() {
        let row = &(rows.row)(index);
        let y = top + i as i32 * ROW;
        let sel = first + i == selected;
        if row.section {
            let tw = g.text(x0 + 6, y + 1, &row.text, Text::tone(2).upper());
            g.dots(x0 + 10 + tw, y + 9, right - (x0 + 10 + tw), 1);
            continue;
        }
        let tone = if sel {
            0
        } else if row.dim {
            2
        } else {
            3
        };
        if sel {
            g.fill(x0 + 2, y, right - x0 - 1, ROW, 3);
            icon::cursor(g, x0 + 5, y + 4, 0);
        }
        let mut lx = x0 + 14;
        if row.folder {
            icon::folder(g, lx, y + 4, tone);
            lx += 13;
        }
        let mut rw = 0;
        // The label keeps its room: a value too long for the row is cut
        // first, down to a third of it; the label after that.
        let star;
        let text = if row.star {
            star = format!("{} ★", row.text);
            star.as_str()
        } else {
            row.text.as_str()
        };
        let extras = if row.lock { 10 } else { 0 } + if row.bars.is_some() { 16 } else { 0 };
        let room = right - 2 - lx - extras;
        let budget = (room - g.measure(text, Size::Text) - 8).max(room / 3);
        let side = |on: bool| {
            if sel {
                0
            } else if on {
                3
            } else {
                2
            }
        };
        if let Some(on) = row.toggle {
            let word = if on { words.on } else { words.off };
            rw = g.text(right - 2, y, word, Text::tone(side(on)).right()) + 8;
        } else if let Some(on) = row.check {
            icon::check(g, right - 9, y + 4, on, tone);
            rw = 13;
        } else if let Some(value) = &row.value {
            let shown = if sel {
                let arrows = g.measure("◀  ▶", Size::Text);
                format!("◀ {} ▶", fit(g, value, budget - arrows))
            } else {
                fit(g, value, budget)
            };
            rw = g.text(right - 2, y, &shown, Text::tone(side(false)).right()) + 8;
        } else if let Some(value) = &row.right {
            let shown = fit(g, value, budget);
            rw = g.text(right - 2, y, &shown, Text::tone(side(false)).right()) + 8;
        }
        if row.lock {
            icon::lock(g, right - rw - 8, y + 5, tone);
            rw += 10;
        }
        if let Some(bars) = row.bars {
            icon::wifi(g, right - rw - 13, y + 3, bars, tone);
            rw += 16;
        }
        g.text(lx, y, text, Text::tone(tone).max(right - rw - lx - 2));
    }
    if scroll && n > 0 {
        let x = x1 - 4;
        let h = n as i32 * ROW;
        g.vl(x + 1, top, h, 1);
        let th = ((h as f32 * n as f32 / rows.len as f32).round() as i32).max(6);
        let span = (rows.len - n).max(1) as f32;
        let ty = top + ((h - th) as f32 * first as f32 / span).round() as i32;
        g.fill(x, ty, 3, th, 3);
    }
    (first, n)
}

/// The common body: the list on the left and, from 320 logical pixels on,
/// a text panel on the right past a line (its first line a title); on a
/// narrower screen one line of information under the list.
pub fn with_panel(
    g: &mut Grid,
    rows: &Rows<'_>,
    selected: usize,
    panel: &[String],
    words: &Words<'_>,
    ratio: f32,
) {
    let (top, bottom) = (18, g.h - 17);
    if g.wide() {
        let split = (g.w as f32 * ratio).round() as i32;
        let at = Place {
            x0: 0,
            x1: split,
            top,
            bottom,
            selected,
        };
        list(g, rows, at, words);
        g.vl(split, 16, bottom - 16, 3);
        let mut y = top + 2;
        for (i, line) in panel.iter().enumerate() {
            let size = if i == 0 { Size::Title } else { Size::Text };
            for part in g.wrap(line, g.w - split - 14, size) {
                if y + 16 > bottom {
                    break;
                }
                let style = Text {
                    size,
                    tone: if i == 0 { 3 } else { 2 },
                    ..Text::default()
                };
                g.text(split + 8, y, &part, style);
                y += if i == 0 { 17 } else { 13 };
            }
            if i == 0 {
                g.hl(split + 8, y, g.w - split - 16, 1);
                y += 4;
            }
        }
    } else {
        let at = Place {
            x0: 0,
            x1: g.w,
            top,
            bottom: bottom - 15,
            selected,
        };
        list(g, rows, at, words);
        g.dots(0, bottom - 15, g.w, 2);
        let info = panel.iter().skip(1).take(2).cloned().collect::<Vec<_>>();
        g.text(
            4,
            bottom - 14,
            &info.join(" · "),
            Text::tone(2).max(g.w - 8),
        );
    }
}

/// A notice in the top corner (the mock-ups' toast): a 1 px box with a bar
/// on its left, the title and one more line.
pub fn toast(g: &mut Grid, title: &str, sub: Option<&str>) {
    let text_w = g
        .measure(title, Size::Text)
        .max(sub.map_or(0, |s| g.measure(s, Size::Text)));
    let w = (g.w - 8).min(text_w + 22);
    let h = if sub.is_some() { 34 } else { 20 };
    let (x, y) = (g.w - w - 4, 19);
    g.fill(x, y, w, h, 0);
    g.rect(x, y, w, h, 3);
    g.fill(x, y, 3, h, 3);
    g.text(x + 9, y + 3, title, Text::default().max(w - 12));
    if let Some(sub) = sub {
        g.text(x + 9, y + 17, sub, Text::tone(2).max(w - 12));
    }
}

/// Facts in two columns: the label in tone 2, the value. Returns the y
/// under them.
pub fn facts(g: &mut Grid, x: i32, y: i32, w: i32, items: &[(String, String)]) -> i32 {
    let lw = items
        .iter()
        .map(|(k, _)| g.measure(k, Size::Text))
        .max()
        .unwrap_or(0)
        + 8;
    for (i, (k, v)) in items.iter().enumerate() {
        let row = y + i as i32 * ROW;
        g.text(x, row, k, Text::tone(2));
        g.text(x + lw, row, v, Text::default().max(w - lw));
    }
    y + items.len() as i32 * ROW
}

/// Action buttons in the content: `[A Jogar]`, the focused one filled.
/// Returns whether they fit.
pub fn buttons(
    g: &mut Grid,
    mut x: i32,
    y: i32,
    items: &[(&str, &str)],
    focus: Option<usize>,
) -> bool {
    for (i, (button, label)) in items.iter().enumerate() {
        let t = format!("{button} {label}");
        let w = g.measure(&t, Size::Text) + 10;
        if Some(i) == focus {
            g.fill(x, y, w, ROW, 3);
            g.text(x + 5, y, &t, Text::tone(0));
        } else {
            g.rect(x, y, w, ROW, 3);
            g.text(x + 5, y, &t, Text::default());
        }
        x += w + 4;
    }
    x - 4 <= g.w - 2
}

/// A question in the middle (the mock-ups' dialog): a double box with the
/// title, the text, and the answers on the right, the focused one filled.
pub fn dialog(
    g: &mut Grid,
    title: Option<&str>,
    body: Option<&str>,
    buttons: &[String],
    focus: Option<usize>,
    width: Option<i32>,
) {
    let w = (g.w - 16).min(width.unwrap_or(260));
    let lines = body.map_or_else(Vec::new, |b| g.wrap(b, w - 20, Size::Text));
    let h = 22 + lines.len() as i32 * 13 + if title.is_some() { 16 } else { 0 } + 22;
    let (x, y) = ((g.w - w) / 2, (g.h - h) / 2);
    g.double_box(x, y, w, h, None);
    let mut ty = y + 8;
    if let Some(title) = title {
        g.text(x + 10, ty, title, Text::default().title().max(w - 20));
        ty += 18;
    }
    for line in &lines {
        g.text(x + 10, ty, line, Text::default());
        ty += 13;
    }
    ty += 4;
    let mut bx = x + w - 10;
    for (i, label) in buttons.iter().enumerate().rev() {
        let bw = g.measure(label, Size::Text) + 14;
        bx -= bw;
        if focus == Some(i) {
            g.fill(bx, ty, bw, ROW, 3);
            g.text(bx + 7, ty, label, Text::tone(0));
        } else {
            g.rect(bx, ty, bw, ROW, 3);
            g.text(bx + 7, ty, label, Text::default());
        }
        bx -= 6;
    }
}
