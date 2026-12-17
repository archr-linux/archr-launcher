//! archr-playerd: the Archer Player playback daemon.

pub mod ending;
pub mod engine;
pub mod eq;
pub mod gpu;
pub mod mem;
#[cfg(feature = "mpv")]
pub mod mpv;
pub mod queue;
pub mod reconnect;
pub mod resume;
pub mod server;
pub mod sleep;
pub mod spotify;
pub mod state;
pub mod tracks;
pub mod tuya;
pub mod upgrade;
