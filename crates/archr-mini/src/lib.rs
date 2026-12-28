//! The Clássico: the ArcherOS launcher in text and lines, four tones, drawn
//! in software into a `wl_shm` buffer. Same state and services as the full
//! launcher (`archr_launcher::host`); only the painting is its own.
pub mod font;
pub mod front;
pub mod grid;
pub mod model;
pub mod out;
pub mod pad;
pub mod palette;
pub mod sound;
pub mod ui;
pub mod views;
pub mod wl;
