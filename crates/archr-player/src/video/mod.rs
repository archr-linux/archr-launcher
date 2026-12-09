//! Video on path B (docs/arch-player/spike-video.md, `overlay = layer`):
//! mpv shows the picture in its own window and the app draws its controls
//! on a transparent layer above it.
pub mod controls;
pub mod sink;

pub use controls::{ControlsFrame, ControlsSink, Layer};
pub use sink::LayerSink;
