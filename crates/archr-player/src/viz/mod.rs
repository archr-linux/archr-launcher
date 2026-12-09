//! The visualizer: the audio capture, its spectrum and the ten styles.
pub mod capture;
pub mod spectrum;
pub mod styles;

pub use capture::{Capture, Watch};
pub use spectrum::{Spectrum, Synthetic, BANDS};
pub use styles::{draw, Style};
