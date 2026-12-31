//! Archer Player, the app: UI only (SDL2 through `archr-ui`'s kit) over the
//! playback daemon `archr-playerd` (docs/superpowers/specs/2026-12-08-arch-player-design.md).
pub mod app;
pub mod arquivos;
pub mod art;
pub mod chrome;
pub mod clicks;
pub mod backup;
pub mod daemon;
pub mod diag;
pub use archr_files::files;
pub mod fixture;
pub mod iptv;
pub mod keys;
pub use archr_files::lan;
pub mod layout;
pub mod library;
pub mod logging;
pub mod nav;
pub mod net;
pub mod news;
pub mod now;
pub mod playlists;
pub mod prefs;
pub mod quality;
pub mod radio;
pub mod scores;
pub mod screens;
pub mod settings;
pub mod spotify;
pub mod transfer;
pub mod video;
pub mod viz;
pub mod weather;

/// Once, at the start of `main`, before any thread: the daemon's glibc
/// settings (follow-up n) for the app too. With glibc's defaults the
/// cover thread's decode buffers stay in its malloc arena after the
/// first big free (0.14.1 on .14: 54 -> 90 MB over a queue's covers, kept);
/// fixed thresholds give them back (57-60 MB).
pub fn tune_memory() {
    archr_playerd::mem::tune();
}
