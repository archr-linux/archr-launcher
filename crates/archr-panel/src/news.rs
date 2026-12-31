//! Tells the launcher which game folders changed: an empty file with the
//! folder's name in /run/archr/lists, which it reads, removes and answers
//! by reading that list again. Nobody there (a game is open): the file
//! waits for the launcher to come back.
use crate::app::App;
use archr_index::library_news::DIR;
use std::fs;
use std::path::{Path, PathBuf};

const GAMES: [&str; 2] = ["/storage/roms", "/storage/games-external"];

/// What is touched, told when this is dropped: at the end of the job that
/// has it, however that ends.
pub(crate) struct Changed {
    dir: PathBuf,
    folders: Vec<String>,
}

impl Changed {
    pub(crate) fn new<'a>(app: &App, paths: impl IntoIterator<Item = &'a Path>) -> Self {
        let roots = GAMES.map(|g| app.at(g));
        let mut folders: Vec<String> = paths
            .into_iter()
            .filter_map(|p| {
                let inside = roots.iter().find_map(|r| p.strip_prefix(r).ok())?;
                Some(inside.iter().next()?.to_str()?.to_owned())
            })
            .collect();
        folders.sort();
        folders.dedup();
        Changed {
            dir: app.at(DIR),
            folders,
        }
    }
}

impl Drop for Changed {
    fn drop(&mut self) {
        for f in &self.folders {
            let told = fs::create_dir_all(&self.dir).and_then(|()| fs::write(self.dir.join(f), ""));
            if let Err(e) = told {
                log::warn!("panel: {f} changed and the launcher was not told: {e}");
            }
        }
    }
}
