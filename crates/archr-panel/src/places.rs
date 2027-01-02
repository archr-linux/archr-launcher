//! The folders the page shows, and the one gate every path goes through.
use crate::app::App;
use archr_files::files::mounts::{free_total, parse_mountinfo_bytes};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

const CARD2: &str = "/storage/games-external";

/// (the page's word for it, its folder), in the order shown.
const PLACES: [(&str, &str); 9] = [
    ("games", "/storage/roms"),
    ("bios", "/storage/roms/bios"),
    // The save states; a game's own save sits beside the game.
    ("saves", "/storage/roms/savestates"),
    ("screenshots", "/storage/roms/screenshots"),
    // What the launcher installs from the card, without the internet.
    ("themes", "/storage/roms/themes"),
    ("modules", "/storage/roms/modules"),
    ("bootscreens", "/storage/roms/bootscreens"),
    ("music", "/storage/roms/music"),
    ("card2", CARD2),
];
/// Everything of the user's, behind the page's "advanced" switch.
const INTERNAL: (&str, &str) = ("internal", "/storage");

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// No such place on this console, or no such file in it.
    Missing,
    /// It would leave the place.
    Outside,
    /// A place itself, or a folder that holds one.
    Protected,
    Io,
}

pub struct Place {
    pub id: &'static str,
    pub root: PathBuf,
}

/// The places this console has now.
pub fn places(app: &App, advanced: bool) -> Vec<Place> {
    let mounted = |p: &str| {
        let text = fs::read(app.at("/proc/self/mountinfo")).unwrap_or_default();
        parse_mountinfo_bytes(&text)
            .iter()
            .any(|m| m.root == Path::new(p))
    };
    PLACES
        .iter()
        .filter(|(_, p)| *p != CARD2 || mounted(p))
        .chain(advanced.then_some(&INTERNAL))
        .map(|&(id, p)| Place {
            id,
            root: app.at(p),
        })
        .filter(|p| p.root.is_dir())
        .collect()
}

pub fn space(p: &Place) -> (u64, u64) {
    free_total(&p.root).unwrap_or((0, 0))
}

/// The real path of `rel` in `place`: links followed, and still inside this
/// place or another one the page shows (a system's folder may be a link to
/// the second card).
pub fn resolve(app: &App, place: &str, rel: &str, advanced: bool) -> Result<PathBuf, Refused> {
    let all = places(app, advanced);
    let root = &all
        .iter()
        .find(|p| p.id == place)
        .ok_or(Refused::Missing)?
        .root;
    let rel = Path::new(rel);
    let plain = rel
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !plain || rel.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(Refused::Outside);
    }
    let real = fs::canonicalize(root.join(rel)).map_err(|e| match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => Refused::Missing,
        _ => Refused::Io,
    })?;
    let inside = all
        .iter()
        .any(|p| fs::canonicalize(&p.root).is_ok_and(|r| real.starts_with(r)));
    inside.then_some(real).ok_or(Refused::Outside)
}

/// The item `rel` of `place` to rename, move or delete: a link is the link,
/// never what it points to. The places themselves cannot be changed.
pub fn entry(app: &App, place: &str, rel: &str, advanced: bool) -> Result<PathBuf, Refused> {
    let path = Path::new(rel);
    let (Some(name), Some(parent)) = (path.file_name(), path.parent()) else {
        // Nothing, "." or a "..".
        resolve(app, place, rel, advanced)?;
        return Err(Refused::Protected);
    };
    let parent = parent.to_str().ok_or(Refused::Missing)?;
    let real = resolve(app, place, parent, advanced)?.join(name);
    if rel.contains('\0') {
        return Err(Refused::Outside);
    }
    fs::symlink_metadata(&real).map_err(|_| Refused::Missing)?;
    let holds = |p: &Place| {
        p.root.starts_with(&real) || fs::canonicalize(&p.root).is_ok_and(|r| r.starts_with(&real))
    };
    if places(app, true).iter().any(holds) {
        return Err(Refused::Protected);
    }
    Ok(real)
}
