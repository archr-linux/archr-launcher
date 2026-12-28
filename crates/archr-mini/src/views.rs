//! The Clássico's screens, each a function drawing the grid from a model
//! (mock-ups m00, m01, m01b; the rest arrive phase by phase).
use crate::{
    font::Size,
    grid::{icon, Grid, Text},
    ui::{self, Row, Rows, StatusLine, Words},
};

/// The first frame, while the library is read (m00): no animation.
pub fn first_frame(g: &mut Grid, name: &str, subtitle: &str, loading: &str, percent: i32) {
    let (cx, cy) = (g.w / 2, g.h / 2);
    g.rect(cx - 70, cy - 26, 140, 46, 3);
    g.rect(cx - 68, cy - 24, 136, 42, 3);
    g.text(cx, cy - 18, name, Text::default().title().center());
    g.text(cx, cy - 1, subtitle, Text::tone(2).center());
    g.text(cx, g.h - 18, loading, Text::tone(2).center());
    icon::bar(g, cx - 50, g.h - 30, 100, percent);
}

/// A list screen: the status line, the list with its panel, the footer
/// (m01 systems, m02 games).
pub struct ListScreen<'a> {
    pub title: &'a str,
    pub status: &'a StatusLine,
    pub rows: Rows<'a>,
    pub selected: usize,
    pub panel: &'a [String],
    pub hints: &'a [(&'a str, &'a str)],
    pub words: Words<'a>,
    /// Where the panel starts, as a share of the width (0.6; 0.5 in
    /// Settings).
    pub ratio: f32,
}

pub fn list_screen(g: &mut Grid, screen: &ListScreen<'_>) {
    ui::status(g, screen.title, screen.status);
    ui::with_panel(
        g,
        &screen.rows,
        screen.selected,
        screen.panel,
        &screen.words,
        screen.ratio,
    );
    ui::footer(g, screen.hints, None);
}

/// A screen the Clássico does not draw yet: its name and how to go back.
pub fn pending(g: &mut Grid, title: &str, status: &StatusLine, text: &str, back: (&str, &str)) {
    ui::status(g, title, status);
    let lines = g.wrap(text, g.w - 32, Size::Text);
    let mut y = g.h / 2 - lines.len() as i32 * 13 / 2;
    for line in lines {
        g.text(g.w / 2, y, &line, Text::tone(2).center());
        y += 13;
    }
    ui::footer(g, &[back], None);
}

/// A plain row with a count or tag on the right.
pub fn counted(text: impl Into<String>, right: impl Into<String>) -> Row {
    Row::new(text).right(right)
}

/// The game menu (m03): a double box on the right over the list, titled
/// with the game's name in capitals.
pub fn menu(g: &mut Grid, title: &str, rows: &Rows<'_>, selected: usize, words: &Words<'_>) {
    let w = (g.w - 12).min(230);
    let (x, top) = (g.w - w - 6, 20);
    let h = g.h - 20 - 19;
    let title = title.to_uppercase();
    g.double_box(x, top, w, h, Some(&title));
    let at = ui::Place {
        x0: x + 4,
        x1: x + w - 4,
        top: top + 8,
        bottom: top + h - 6,
        selected,
    };
    ui::list(g, rows, at, words);
}

/// What the details screen shows (m04).
pub struct Details<'a> {
    pub status_title: &'a str,
    pub status: &'a StatusLine,
    pub name: &'a str,
    /// System, when played, time played.
    pub line: &'a str,
    pub facts: &'a [(String, String)],
    pub description: &'a str,
    /// Lines of the description scrolled past.
    pub scroll: usize,
    pub progress: &'a [String],
    pub buttons: &'a [(&'a str, &'a str)],
    pub focus: Option<usize>,
    pub hints: &'a [(&'a str, &'a str)],
}

/// Draws the details; returns the description lines left below (the
/// host's scroll limit, `App::details_overflow`).
pub fn details(g: &mut Grid, d: &Details<'_>) -> usize {
    ui::status(g, d.status_title, d.status);
    let mut y = 19;
    g.text(6, y, d.name, Text::default().title().max(g.w - 12));
    y += 17;
    g.text(6, y, d.line, Text::tone(2).max(g.w - 12));
    y += 15;
    g.hl(6, y, g.w - 12, 1);
    y += 3;
    if d.facts.is_empty() {
        // No facts: the description right under the line.
    } else if g.wide() {
        let half = d.facts.len().div_ceil(2);
        let cw = (g.w - 12) / 2;
        ui::facts(g, 6, y, cw - 6, &d.facts[..half]);
        ui::facts(g, 6 + cw, y, cw - 6, &d.facts[half..]);
        y += half as i32 * crate::grid::ROW;
    } else {
        y = ui::facts(g, 6, y, g.w - 12, &d.facts[..d.facts.len().min(3)]);
    }
    if !d.facts.is_empty() {
        g.hl(6, y + 1, g.w - 12, 1);
        y += 4;
    }
    let bottom = g.h - 17 - 20;
    let lines = g.wrap(d.description, g.w - 20, Size::Text);
    let mut shown = 0;
    for line in lines.iter().skip(d.scroll) {
        if y + 14 > bottom {
            break;
        }
        g.text(6, y, line, Text::default());
        y += 13;
        shown += 1;
    }
    let left = lines.len().saturating_sub(d.scroll + shown);
    if left == 0 && y + 8 + d.progress.len() as i32 * 13 <= bottom {
        g.hl(6, y + 3, g.w - 12, 1);
        y += 7;
        for line in d.progress {
            g.text(6, y, line, Text::tone(2));
            y += 13;
        }
    } else if left > 0 {
        g.text(g.w - 6, bottom - 13, "▼", Text::tone(2).right());
    }
    ui::buttons(g, 6, g.h - 17 - 17, d.buttons, d.focus);
    ui::footer(g, d.hints, None);
    left
}

/// One key of the on-screen keyboard: its label and its width's weight in
/// its row (each row spans the keyboard's ten key widths).
pub struct KeyCap {
    pub label: String,
    pub weight: f32,
}

/// The search screen (m05): the field with its count, the results, a line,
/// then the keyboard of `rows` (ten units wide) with `selected` lit.
#[allow(clippy::too_many_arguments)]
pub fn search(
    g: &mut Grid,
    title: &str,
    status: &StatusLine,
    text: &str,
    count: &str,
    results: &Rows<'_>,
    result: Option<usize>,
    rows: &[Vec<KeyCap>],
    selected: Option<(usize, usize)>,
    hints: &[(&str, &str)],
    words: &Words<'_>,
) {
    ui::status(g, title, status);
    g.rect(6, 20, g.w - 12, 16, 3);
    let tw = g.text(10, 21, text, Text::default().max(g.w - 80));
    g.fill(11 + tw, 23, 2, 11, 3);
    g.text(g.w - 10, 21, count, Text::tone(2).right());
    let at = ui::Place {
        x0: 0,
        x1: g.w,
        top: 40,
        bottom: 54,
        selected: result.unwrap_or(usize::MAX),
    };
    ui::list(g, results, at, words);
    g.hl(0, 56, g.w, 1);
    keys(g, 60, rows, selected);
    ui::footer(g, hints, None);
}

/// The games as a shelf (m02b): text cards in three columns (two below 320
/// logical pixels), the selected one filled; an information line under.
pub fn shelf(
    g: &mut Grid,
    title: &str,
    status: &StatusLine,
    cards: &Rows<'_>,
    selected: usize,
    info: &str,
    hints: &[(&str, &str)],
) {
    ui::status(g, title, status);
    let (top, bottom) = (19, g.h - 17);
    let cols: usize = if g.wide() { 3 } else { 2 };
    let (gap, ch) = (4, 34);
    let cw = (g.w - 8 - gap * (cols as i32 - 1)) / cols as i32;
    let fit = ((bottom - top - 15 + gap) / (ch + gap)).max(1) as usize;
    let lines = cards.len.div_ceil(cols);
    let first = ((selected / cols) as i64 - (fit / 2) as i64)
        .min(lines as i64 - fit as i64)
        .max(0) as usize;
    for i in first * cols..cards.len.min((first + fit) * cols) {
        let (r, c) = ((i / cols - first) as i32, (i % cols) as i32);
        let (x, y) = (4 + c * (cw + gap), top + r * (ch + gap));
        let card = (cards.row)(i);
        let on = i == selected;
        let tone = if on { 0 } else { 3 };
        if on {
            g.fill(x, y, cw, ch, 3);
        } else {
            g.rect(x, y, cw, ch, 3);
        }
        let mut lx = x + 4;
        if card.folder {
            icon::folder(g, lx, y + 7, tone);
            lx += 13;
        }
        let words = g.wrap(&card.text, x + cw - 4 - lx, Size::Text);
        let two = if words.len() > 2 {
            vec![words[0].clone(), words[1..].join(" ")]
        } else {
            words
        };
        for (k, line) in two.iter().enumerate() {
            let room = x + cw - 4 - lx - if k == 1 && card.star { 10 } else { 0 };
            g.text(lx, y + 3 + k as i32 * 13, line, Text::tone(tone).max(room));
        }
        if card.star {
            let star = if on { 0 } else { 2 };
            g.text(x + cw - 4, y + ch - 14, "★", Text::tone(star).right());
        }
    }
    g.dots(0, bottom - 15, g.w, 2);
    g.text(4, bottom - 14, info, Text::tone(2).max(g.w - 8));
    ui::footer(g, hints, None);
}

/// The on-screen keyboard from `y0`: rows spanning ten key widths, the
/// selected key filled.
pub fn keys(g: &mut Grid, y0: i32, rows: &[Vec<KeyCap>], selected: Option<(usize, usize)>) {
    let kw = (g.w - 12) / 10;
    let kh = ((g.h - y0 - 19) / 5).clamp(13, 18);
    let x0 = (g.w - kw * 10) / 2;
    for (r, row) in rows.iter().enumerate() {
        let y = y0 + r as i32 * kh;
        let total: f32 = row.iter().map(|k| k.weight).sum::<f32>().max(1.);
        let mut cum = 0.;
        for (c, key) in row.iter().enumerate() {
            let x = x0 + (cum * 10. * kw as f32 / total).round() as i32;
            cum += key.weight;
            let w = x0 + (cum * 10. * kw as f32 / total).round() as i32 - x;
            let lit = selected == Some((r, c));
            if lit {
                g.fill(x + 1, y + 1, w - 2, kh - 2, 3);
            } else {
                g.rect(x + 1, y + 1, w - 2, kh - 2, 2);
            }
            let cx = (x as f32 + w as f32 / 2.) as i32;
            let cy = (y as f32 + kh as f32 / 2.) as i32;
            g.cap(cx, cy, &key.label, Size::Text, if lit { 0 } else { 3 });
        }
    }
}

/// Typing a value (m07b): its name, the field with the text and the
/// cursor, then the keyboard.
#[allow(clippy::too_many_arguments)]
pub fn entry(
    g: &mut Grid,
    title: &str,
    status: &StatusLine,
    label: &str,
    text: &str,
    rows: &[Vec<KeyCap>],
    selected: Option<(usize, usize)>,
    hints: &[(&str, &str)],
) {
    ui::status(g, title, status);
    g.text(6, 19, label, Text::tone(2).max(g.w - 12));
    g.rect(6, 33, g.w - 12, 16, 3);
    let tw = g.text(10, 34, text, Text::default().max(g.w - 24));
    g.fill(11 + tw, 36, 2, 11, 3);
    keys(g, 54, rows, selected);
    ui::footer(g, hints, None);
}

/// A plain list over the whole width (m07 Wi-Fi), under the status line.
pub fn full_list(
    g: &mut Grid,
    title: &str,
    status: &StatusLine,
    rows: &Rows<'_>,
    selected: usize,
    hints: &[(&str, &str)],
    words: &Words<'_>,
) {
    ui::status(g, title, status);
    let at = ui::Place {
        x0: 0,
        x1: g.w,
        top: 18,
        bottom: g.h - 17,
        selected,
    };
    ui::list(g, rows, at, words);
    ui::footer(g, hints, None);
}
