//! The screens, one file per group of mock-ups. Registered screens are the
//! ones built so far: `--screen`, `--capture` and tests/captures.rs use
//! this list.
use crate::app::Cx;
use crate::nav::{Screen, ScreenId};

mod empty;
pub use empty::LibraryEmpty;

/// Every screen that can be opened and captured.
pub const REGISTERED: &[ScreenId] = &[ScreenId::S07a];

/// The screen of `id`. Ids not built yet open the library (S07a).
pub fn build(id: ScreenId, _cx: &mut Cx) -> Box<dyn Screen> {
    if !REGISTERED.contains(&id) {
        log::warn!("Arch Player: screen {} is not built yet", id.code());
    }
    Box::new(LibraryEmpty::new())
}
