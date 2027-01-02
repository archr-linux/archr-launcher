//! Resolution-independent launcher presentation types.
//!
//! Without the `sdl` feature this is the launchers' core (state machines,
//! settings, i18n, status readers) with no painter: helpers only the SDL
//! painter calls are then unused, and not warned about.
#![cfg_attr(not(feature = "sdl"), allow(dead_code, unused_imports))]

/// The workspace's version (the launcher's and the player's, SemVer).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(all(test, feature = "sdl"))]
static SDL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub mod appearance;
pub mod blackbox;
pub mod bootscreen;
pub mod cheevos;
pub mod chord;
pub mod i18n;
pub mod idle;
pub mod layout;
pub mod screens;
pub mod sounds;
pub mod theme;

pub mod glyph;
pub mod metrics;
pub mod style;
mod system_names;
pub mod usb;

pub use theme::{
    resolve_theme, theme_dir, Aspect, Frame9, Outline, Rect01, Rgba, ShadowStyle, Shape,
    SystemScreen, Theme, DEFAULT_THEME_DIR,
};

pub mod convert;
pub mod core_options;
#[cfg(feature = "sdl")]
pub mod covers;
pub mod folders;

#[cfg(feature = "sdl")]
pub mod input;
pub mod pad;
pub mod progress;
pub mod state;

#[cfg(feature = "sdl")]
pub mod controllers;
pub mod netplay;

#[cfg(feature = "sdl")]
pub mod render;
pub mod resume;
pub mod saves;

#[cfg(feature = "sdl")]
mod badges;
#[cfg(feature = "sdl")]
mod icons;
#[cfg(feature = "sdl")]
pub use icons::DEFAULT_ICONS_DIR;
#[cfg(feature = "sdl")]
pub use text::Hinting;
pub mod motion;
#[cfg(feature = "sdl")]
mod primitives;
pub mod startup;
pub mod status;
pub mod support;
pub mod sysinfo;
#[cfg(feature = "sdl")]
mod text;

pub mod apps;
pub mod keyboard;
#[cfg(feature = "sdl")]
pub mod kit;
pub mod modules;
pub mod moonlight;
pub mod settings;
pub mod shell;
pub mod shortcuts;
pub mod toast;

/// A footer action may be bound to one button or a grouped pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintButton {
    Key(char),
    Pair(char, char),
    Start,
    Select,
    /// Start and Select together, in one badge.
    StartSelect,
}
impl From<char> for HintButton {
    fn from(key: char) -> Self {
        Self::Key(key)
    }
}
