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

/// Rows `list_screen` shows at once on this grid.
pub fn rows_shown(g: &Grid) -> usize {
    let bottom = g.h - 17 - if g.wide() { 0 } else { 15 };
    ((bottom - 18) / crate::grid::ROW).max(1) as usize
}

/// A message in the middle of a screen (loading, nothing to list), and how
/// to go back.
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

/// One card of a two-column grid (Sobre o console).
pub struct Card {
    pub title: String,
    pub main: String,
    pub second: Option<String>,
    pub percent: Option<i32>,
}

/// Cards in two columns (m14): title, a large line, a smaller one and the
/// usage bar at the foot when there is one; the selected card filled.
pub fn cards(
    g: &mut Grid,
    title: &str,
    status: &StatusLine,
    items: &[Card],
    selected: usize,
    hints: &[(&str, &str)],
) {
    ui::status(g, title, status);
    let (top, bottom, gap) = (19, g.h - 17, 4);
    let lines = items.len().div_ceil(2) as i32;
    let cw = (g.w - 8 - gap) / 2;
    let ch = (bottom - top - 2 - gap * (lines - 1)) / lines.max(1);
    for (i, c) in items.iter().enumerate() {
        let x = 4 + (i as i32 % 2) * (cw + gap);
        let y = top + (i as i32 / 2) * (ch + gap);
        let on = i == selected;
        let (t, d) = if on { (0, 0) } else { (3, 2) };
        if on {
            g.fill(x, y, cw, ch, 3);
        } else {
            g.rect(x, y, cw, ch, 3);
        }
        g.text(x + 4, y + 2, &c.title, Text::tone(d).upper().max(cw - 8));
        if ch >= 32 {
            g.text(x + 4, y + 15, &c.main, Text::tone(t).title().max(cw - 8));
        }
        if let Some(second) = c.second.as_deref().filter(|_| ch >= 46) {
            g.text(x + 4, y + 31, second, Text::tone(d).max(cw - 8));
        }
        if let Some(p) = c.percent.filter(|_| ch >= 58) {
            g.rect(x + 4, y + ch - 11, cw - 8, 7, t);
            let fill = ((cw - 12) as f32 * p as f32 / 100.).round() as i32;
            g.fill(x + 6, y + ch - 9, fill, 3, t);
        }
    }
    ui::footer(g, hints, None);
}

/// Text tabs under the status line (an app's chips, the store's tabs),
/// the chosen one filled.
pub fn tabs(g: &mut Grid, names: &[String], selected: usize) {
    let mut x = 6;
    for (i, c) in names.iter().enumerate() {
        let w = g.measure(c, Size::Text) + 8;
        if x + w > g.w - 6 {
            break;
        }
        if i == selected {
            g.fill(x, 18, w, 14, 3);
            g.text(x + 4, 18, c, Text::tone(0));
        } else {
            g.text(x + 4, 18, c, Text::tone(2));
        }
        x += w + 2;
    }
    g.hl(0, 33, g.w, 1);
}

/// The list under the tabs with the panel on the right (or the line of
/// information below).
pub fn tabbed(g: &mut Grid, rows: &Rows<'_>, selected: usize, panel: &[String], words: &Words<'_>) {
    let (top, bottom) = (36, g.h - 17);
    if g.wide() {
        let split = (g.w as f32 * 0.6).round() as i32;
        let at = ui::Place {
            x0: 0,
            x1: split,
            top,
            bottom,
            selected,
        };
        ui::list(g, rows, at, words);
        g.vl(split, 34, bottom - 34, 3);
        let mut y = 38;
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
        let at = ui::Place {
            x0: 0,
            x1: g.w,
            top,
            bottom: bottom - 15,
            selected,
        };
        ui::list(g, rows, at, words);
        g.dots(0, bottom - 15, g.w, 2);
        let info: Vec<String> = panel.iter().skip(1).take(2).cloned().collect();
        g.text(
            4,
            bottom - 14,
            &info.join(" · "),
            Text::tone(2).max(g.w - 8),
        );
    }
}

/// A control's box in the tester: held now (filled), pressed since it
/// opened (strong border), never (faint border).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lit {
    Down,
    Seen,
    Never,
}

/// The controls' boxes from `y0`; returns the y under them.
pub fn pads(g: &mut Grid, names: &[(&str, Lit)], y0: i32) -> i32 {
    let per: i32 = if g.wide() { 9 } else { 6 };
    let kw = (g.w - 12) / per;
    let kh = 18;
    for (i, (n, lit)) in names.iter().enumerate() {
        let (i, lit) = (i as i32, *lit);
        let x = 6 + (i % per) * kw;
        let y = y0 + (i / per) * (kh + 2);
        match lit {
            Lit::Down => g.fill(x + 1, y, kw - 2, kh, 3),
            Lit::Seen => g.rect(x + 1, y, kw - 2, kh, 3),
            Lit::Never => g.rect(x + 1, y, kw - 2, kh, 1),
        }
        let tone = match lit {
            Lit::Down => 0,
            Lit::Seen => 3,
            Lit::Never => 2,
        };
        g.cap(x + kw / 2, y + kh / 2, n, Size::Text, tone);
    }
    y0 + (names.len() as i32).div_euclid(per).max(0) * (kh + 2)
        + if names.len() as i32 % per != 0 {
            kh + 2
        } else {
            0
        }
}

/// A stick in lines: its frame, the centre cross and the point where it is.
pub fn stick(g: &mut Grid, x: i32, y: i32, s: i32, (vx, vy): (i32, i32), label: &str) {
    g.rect(x, y, s, s, 3);
    g.dots(x + 2, y + s / 2, s - 4, 1);
    for j in (2..s - 2).step_by(2) {
        g.dot(x + s / 2, y + j, 1);
    }
    let reach = s as f32 / 2. - 3.;
    let px = x + s / 2 + (vx as f32 / 32768. * reach).round() as i32;
    let py = y + s / 2 + (vy as f32 / 32768. * reach).round() as i32;
    g.fill(px - 1, py - 1, 3, 3, 3);
    g.text(x + s / 2, y + s + 2, label, Text::tone(2).center());
}

/// A page about one thing (m14b, m15b): its name, a line under it, and the
/// content from the returned y.
pub fn headed(g: &mut Grid, title: &str, status: &StatusLine, name: &str, line: &str) -> i32 {
    ui::status(g, title, status);
    g.text(6, 19, name, Text::default().title().max(g.w - 12));
    g.text(6, 36, line, Text::tone(2).max(g.w - 12));
    g.hl(6, 51, g.w - 12, 1);
    55
}

/// Two columns of check boxes (m16), the selected one filled.
pub fn checks(g: &mut Grid, items: &[(String, bool)], selected: usize) {
    let cw = (g.w - 8) / 2;
    for (i, (t, on)) in items.iter().enumerate() {
        let x = 4 + (i as i32 % 2) * cw;
        let y = 19 + (i as i32 / 2) * 14;
        let sel = i == selected;
        let c = if sel { 0 } else { 3 };
        if sel {
            g.fill(x, y, cw - 2, 14, 3);
        }
        icon::check(g, x + 4, y + 4, *on, c);
        g.text(x + 15, y, t, Text::tone(c).max(cw - 20));
    }
}

/// `screen.qr` (an app's sign-in): a box with the code in two tones, two
/// logical pixels a module, its text and the short code to compare.
pub fn qr(g: &mut Grid, title: &str, value: &str, text: &str, code: &str) {
    let Ok(qr) = qrcodegen::QrCode::encode_text(value, qrcodegen::QrCodeEcc::Low) else {
        return;
    };
    let n = qr.size();
    let m = (((g.h - 70) / (n + 4)).min(2)).max(1);
    let side = (n + 4) * m;
    let w = (g.w - 16).min(side + 160).max(side + 20);
    let h = (side + 20).max(70);
    let (x, y) = ((g.w - w) / 2, (g.h - h) / 2);
    g.double_box(x, y, w, h, None);
    let (qx, qy) = (x + 8, y + 10);
    g.fill(qx, qy, side, side, 0);
    for j in 0..n {
        for i in 0..n {
            if qr.get_module(i, j) {
                g.fill(qx + (i + 2) * m, qy + (j + 2) * m, m, m, 3);
            }
        }
    }
    let tx = qx + side + 8;
    let room = x + w - 8 - tx;
    if room > 40 {
        let mut ty = qy;
        g.text(tx, ty, title, Text::default().title().max(room));
        ty += 18;
        for line in g.wrap(text, room, Size::Text) {
            g.text(tx, ty, &line, Text::tone(2));
            ty += 13;
        }
        if !code.is_empty() {
            g.text(tx, ty + 4, code, Text::default().title().max(room));
        }
    }
}

/// The first boot's question (m21): the two launchers as cards, the
/// focused one filled with its cursor.
pub fn first_boot(
    g: &mut Grid,
    question: &str,
    options: [(&str, &str); 2],
    classic: bool,
    later: &str,
    keys: &str,
) {
    g.rect(4, 4, g.w - 8, g.h - 8, 3);
    g.rect(6, 6, g.w - 12, g.h - 12, 3);
    let cx = g.w / 2;
    g.text(cx, 14, "ArcherOS", Text::default().title().center());
    g.text(cx, 31, question, Text::tone(2).center().max(g.w - 24));
    g.hl(14, 46, g.w - 28, 1);
    let mut y = 52;
    for (i, (t, d)) in options.iter().enumerate() {
        let sel = (i == 1) == classic;
        let lines = g.wrap(d, g.w - 52, Size::Text);
        let h = 18 + lines.len() as i32 * 13;
        if sel {
            g.fill(14, y, g.w - 28, h, 3);
            for k in 0..4 {
                g.vl(20 + k, y + 5 + k, 7 - 2 * k, 0);
            }
        } else {
            g.rect(14, y, g.w - 28, h, 3);
        }
        g.text(30, y + 2, t, Text::tone(if sel { 0 } else { 3 }).title());
        for (k, l) in lines.iter().enumerate() {
            g.text(
                30,
                y + 18 + k as i32 * 13,
                l,
                Text::tone(if sel { 0 } else { 2 }),
            );
        }
        y += h + 6;
    }
    if y <= g.h - 36 {
        g.text(cx, g.h - 36, later, Text::tone(2).center().max(g.w - 24));
    }
    g.text(cx, g.h - 22, keys, Text::default().center().max(g.w - 24));
}

/// One item of a carousel (m23, m23b): its name in a box in the middle,
/// facts under it, the neighbours' names dim at the sides, its place.
pub struct Carousel<'a> {
    pub title: &'a str,
    pub status: &'a StatusLine,
    /// The group over it ("Sistemas"); none on a games list.
    pub section: Option<&'a str>,
    pub name: &'a str,
    pub lines: &'a [String],
    /// The neighbours; none at either end (the carousel stops there).
    pub prev: Option<&'a str>,
    pub next: Option<&'a str>,
    pub position: &'a str,
    pub hints: &'a [(&'a str, &'a str)],
}

pub fn carousel(g: &mut Grid, c: &Carousel<'_>) {
    ui::status(g, c.title, c.status);
    let (top, bottom, cx) = (18, g.h - 17, g.w / 2);
    let bw = (g.measure(c.name, Size::Title) + 24)
        .max(120)
        .min(g.w - 150);
    let bh = 34;
    let by = top + (bottom - top) / 2 - 52;
    if let Some(section) = c.section {
        g.text(cx, top + 6, section, Text::tone(2).center().upper());
    }
    g.double_box(cx - bw / 2, by, bw, bh, None);
    g.text(
        cx,
        by + 9,
        c.name,
        Text::default().title().center().max(bw - 16),
    );
    let mut y = by + bh + 12;
    for (i, line) in c.lines.iter().enumerate() {
        let tone = if i == 0 { 3 } else { 2 };
        g.text(cx, y, line, Text::tone(tone).center().max(g.w - 24));
        y += 14;
    }
    let side = (g.w - bw) / 2 - 10;
    let my = by + 10;
    if let Some(prev) = c.prev {
        g.text(6, my, "◀", Text::tone(2));
        g.text(16, my, prev, Text::tone(1).max(side - 14));
    }
    if let Some(next) = c.next {
        g.text(g.w - 6, my, "▶", Text::tone(2).right());
        g.text(g.w - 16, my, next, Text::tone(1).right().max(side - 14));
    }
    g.text(cx, bottom - 18, c.position, Text::tone(2).center());
    ui::footer(g, c.hints, None);
}

/// The idle screen (m13): the clock large in the middle, a short line, the
/// date and the status under it; more lines (weather, music, the last
/// game) under those when they are on. Nothing else on the screen.
pub fn idle(g: &mut Grid, clock: Option<&str>, date: Option<&str>, lines: &[String]) {
    let (cx, cy) = (g.w / 2, g.h / 2);
    if let Some(clock) = clock {
        g.text(cx, cy - 24, clock, Text::default().title().center());
        g.hl(cx - 40, cy - 6, 80, 2);
    }
    if let Some(date) = date {
        g.text(cx, cy - 2, date, Text::tone(2).center().max(g.w - 16));
    }
    let mut y = cy + 14;
    for line in lines {
        g.text(cx, y, line, Text::tone(2).center().max(g.w - 16));
        y += 14;
    }
}
