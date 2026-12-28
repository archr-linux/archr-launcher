//! The game menu's "Restore this game's settings": the files RetroArch keeps
//! for one game (its core options, its override, its shader preset and its
//! remap, per core) under the names of the cores its system runs. The
//! launcher's own choices for the game live in system.cfg and go through the
//! worker. Saves, states and screenshots are never among them.
use std::fs;
use std::path::{Path, PathBuf};

/// RetroArch's per-game files in `config/<core name>/`: core options,
/// override, shader presets.
const CONFIG: [&str; 5] = ["opt", "cfg", "slangp", "glslp", "cgp"];
/// The remap in `remappings/<core name>/`.
const REMAP: &str = "rmp";
/// A core's `.info` is a few KB; anything bigger is not one.
const INFO_LIMIT: u64 = 64 * 1024;

/// Where RetroArch keeps them (retroarch.cfg: rgui_config_directory,
/// input_remapping_directory, libretro_info_path).
pub struct Places {
    pub config: PathBuf,
    pub remaps: PathBuf,
    pub cores: PathBuf,
}
impl Places {
    pub fn new(paths: &crate::paths::Paths) -> Self {
        Self {
            config: paths.at("/storage/.config/retroarch/config"),
            remaps: paths.at("/storage/remappings"),
            cores: paths.at("/tmp/cores"),
        }
    }
}

/// The `corename` RetroArch names the folders by (`FinalBurn Neo` for
/// fbneo), from the core's `.info`; None when the core is not installed.
pub fn corename(cores: &Path, core: &str) -> Option<String> {
    if core.is_empty() || core.contains(['/', '\0']) || core.starts_with('.') {
        return None;
    }
    let info = cores.join(format!("{core}_libretro.info"));
    let meta = fs::metadata(&info).ok()?;
    if !meta.is_file() || meta.len() > INFO_LIMIT {
        return None;
    }
    fs::read_to_string(&info).ok()?.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "corename")
            .then(|| value.trim().trim_matches('"').to_owned())
            .filter(|name| !name.is_empty() && !name.contains(['/', '\0']) && name != "..")
    })
}

/// This game's own files under the cores named, as (path, `<core>/<file>`),
/// sorted by what is shown. Not the core's own options (`<core>.opt`) nor
/// its folder's (`<folder>.opt`, which a ROM named like its folder shares).
pub fn files(places: &Places, rom: &Path, corenames: &[String]) -> Vec<(PathBuf, String)> {
    let Some(stem) = rom.file_stem().and_then(|s| s.to_str()) else {
        return Vec::new();
    };
    let folder = rom
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str());
    let mut found = Vec::new();
    for core in corenames {
        if stem == core || Some(stem) == folder {
            continue;
        }
        let places = CONFIG
            .iter()
            .map(|ext| (&places.config, *ext))
            .chain([(&places.remaps, REMAP)]);
        for (dir, ext) in places {
            let name = format!("{stem}.{ext}");
            let path = dir.join(core).join(&name);
            // A regular file, never through a link.
            if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                found.push((path, format!("{core}/{name}")));
            }
        }
    }
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found.dedup_by(|a, b| a.0 == b.0);
    found
}

/// Removes them; one already gone is not a failure. Err: the toast's detail.
/// RetroArch's content-directory files under the cores named: the game's
/// folder's (`<core>/<folder>.opt`...), which every game in the folder
/// shares. Not when the folder is named like the core (its own options).
pub fn folder_files(places: &Places, rom: &Path, corenames: &[String]) -> Vec<(PathBuf, String)> {
    let Some(folder) = rom
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
    else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for core in corenames.iter().filter(|core| core.as_str() != folder) {
        let places = CONFIG
            .iter()
            .map(|ext| (&places.config, *ext))
            .chain([(&places.remaps, REMAP)]);
        for (dir, ext) in places {
            let name = format!("{folder}.{ext}");
            let path = dir.join(core).join(&name);
            if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                found.push((path, format!("{core}/{name}")));
            }
        }
    }
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found.dedup_by(|a, b| a.0 == b.0);
    found
}

pub fn remove(files: &[(PathBuf, String)]) -> Result<(), &'static str> {
    for (path, _) in files {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                log::warn!("Cannot remove {}: {error}", path.display());
                return Err(match error.raw_os_error() {
                    Some(libc::EROFS | libc::EACCES | libc::EPERM) => "remove.read_only",
                    _ => "remove.failed",
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corename_comes_from_the_info_and_odd_names_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(format!("{}_libretro.info", "fbneo")),
            "display_name = \"Arcade (FinalBurn Neo)\"\ncorename = \"FinalBurn Neo\"\n",
        )
        .unwrap();
        fs::write(
            dir.path().join(format!("{}_libretro.info", "bad")),
            "corename = \"../x\"\n",
        )
        .unwrap();
        assert_eq!(
            corename(dir.path(), "fbneo").as_deref(),
            Some("FinalBurn Neo")
        );
        assert_eq!(corename(dir.path(), "bad"), None);
        assert_eq!(corename(dir.path(), "missing"), None);
        assert_eq!(corename(dir.path(), "../fbneo"), None);
    }

    #[test]
    fn a_rom_named_like_its_folder_or_its_core_keeps_their_files() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places {
            config: dir.path().join("config"),
            remaps: dir.path().join("remaps"),
            cores: dir.path().join("cores"),
        };
        let core = places.config.join("FinalBurn Neo");
        fs::create_dir_all(&core).unwrap();
        for name in ["NeoGeo.opt", "kof98.opt", "FinalBurn Neo.opt"] {
            fs::write(core.join(name), "").unwrap();
        }
        std::os::unix::fs::symlink(core.join("kof98.opt"), core.join("mslug2.opt")).unwrap();
        let names = ["FinalBurn Neo".to_owned()];
        let at = |rom: &str| files(&places, Path::new(rom), &names);
        assert_eq!(at("/storage/roms/NeoGeo/kof98.zip").len(), 1);
        assert!(at("/storage/roms/NeoGeo/NeoGeo.zip").is_empty());
        assert!(at("/storage/roms/NeoGeo/FinalBurn Neo.zip").is_empty());
        assert!(at("/storage/roms/NeoGeo/mslug2.zip").is_empty(), "a link");
    }
}
