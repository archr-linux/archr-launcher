//! System definitions and game indexing for the launcher.

pub mod cache;
pub mod features;
mod gamelist;
mod gamelist_edit;
pub mod games;
pub mod library_news;
pub mod playlog;
pub mod systems;

pub use gamelist::{listed, Listed};
pub use gamelist_edit::{media_key, remove_games, update_gamelist, GameUpdate, MediaOwners};
pub use games::{clean_name, scan_system, scan_system_with_mapper, Details, Game};

pub use features::{load_features, Features};
pub use systems::{load_systems, Core, Emulator, SystemDef};

/// Errors while reading launcher index inputs.
#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("index I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid systems XML: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("invalid system list: {0}")]
    InvalidSystems(&'static str),
    #[error("invalid game list: {0}")]
    InvalidGamelist(&'static str),
}
