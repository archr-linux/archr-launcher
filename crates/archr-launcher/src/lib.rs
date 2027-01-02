//! The launchers' library. With the `sdl` feature (the default) it also has
//! the SDL launcher's sounds and video previews; without it, the core both
//! launchers share, whose helpers for those are then unused, unwarned.
#![cfg_attr(not(feature = "sdl"), allow(dead_code, unused_imports))]
pub mod appearance;
pub mod audio;
pub mod card;
pub mod cardnews;
pub mod cheevos;
pub mod compat_notice;
pub mod convert;
pub mod github;
pub mod handoff;
pub mod host;
pub mod idle;
pub mod modules;
pub mod screenstore;
pub mod state;
pub mod store;
pub mod themestore;

pub mod library;
pub mod netplay;
pub mod notice;
mod panfrost;
pub mod paths;
#[cfg(feature = "sdl")]
pub mod preview;
pub mod raimport;
pub mod removable;
pub mod remove;
pub mod reports;
pub mod rescrape;
pub mod restore;
pub mod resume;
pub mod saves;
pub mod script;
pub mod wifi;
mod worker;

mod persistence;

pub mod moonlight;
pub mod settings;
pub mod toasts;

mod process;
