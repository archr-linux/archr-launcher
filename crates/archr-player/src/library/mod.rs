//! The media library. Task 8 brings the scan, tags and index; until then
//! the handle holds nothing and every library screen shows its empty state.

/// The library as the screens see it (shared with the scan thread later).
#[derive(Default)]
pub struct LibraryHandle {
    /// Bumped on every finished scan, so screens know to lay out again.
    generation: u64,
}

impl LibraryHandle {
    pub fn empty() -> Self {
        Self::default()
    }
    pub fn is_empty(&self) -> bool {
        true
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
}
