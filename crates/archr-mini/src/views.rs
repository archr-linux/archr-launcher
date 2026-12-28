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
}

pub fn list_screen(g: &mut Grid, screen: &ListScreen<'_>) {
    ui::status(g, screen.title, screen.status);
    ui::with_panel(
        g,
        &screen.rows,
        screen.selected,
        screen.panel,
        &screen.words,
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
