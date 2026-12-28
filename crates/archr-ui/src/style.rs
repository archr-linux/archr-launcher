//! Text placement words shared by the painters and the theme: no drawing.

/// How glyphs fit the pixel grid (a theme's `font_hinting`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hinting {
    /// Stems snapped both ways: approved on the device (see force_autohint).
    #[default]
    Mono,
    /// Heights snapped only: the font's own widths and spacing.
    Light,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}
