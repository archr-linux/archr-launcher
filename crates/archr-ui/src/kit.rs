//! The drawing kit: what the launcher draws with, for another app on the
//! same look (Arch Player). Only re-exports, no behaviour of its own: text
//! (measure, draw, ellipsis, wrap), the rounded, shaded and ring shapes,
//! cover thumbnails, the status bar's clock and battery, the theme's
//! colors and fonts, the on-screen keyboard, button input and sounds.

pub use crate::covers::CoverCache;
pub use crate::icons::Glyph;
pub use crate::input::{map_event, Repeat};
pub use crate::keyboard::Keyboard;
pub use crate::pad::Remap;
pub use crate::primitives::Geometry;
pub use crate::render::apps::{draw_qr, qr_layout, QrLayout};
pub use crate::startup::StartupTrace;
pub use crate::text::{Align, Face, FacePaths, Hinting, PreparedText, Style, TextCache};
pub use crate::theme::{Rgba, Theme};
pub use crate::{sounds, status};

use std::path::Path;

/// The font files of `theme`'s faces, the default theme's (`default`, its
/// folder) where the theme names none; `root` prefixes the paths in tests.
pub fn font_paths(theme: &Theme, root: Option<&Path>, default: &Path) -> FacePaths {
    crate::render::font_paths(theme, root, default)
}
