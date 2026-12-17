//! Ports-compat: before a port opens in compatibility mode (the Debian
//! runtime of archr-compat-debian) the user is told it runs slower. Shown
//! the first time each port opens there and again after the port changed;
//! the other times it opens directly.
//!
//! Whether a port runs there is the tool's answer (`would-use SCRIPT`, the
//! same runemu.sh asks at the launch), never decided here. A port "changed"
//! when its script's size or modification time did: PortMaster rewrites the
//! script on every install and update, and a script copied from a PC gets a
//! new time too. Read at the launch only, never during the library scan.
use crate::paths::Paths;
use std::{
    fs, io,
    path::Path,
    process::Command,
    sync::atomic::AtomicBool,
    time::{Duration, UNIX_EPOCH},
};

/// The tool that owns the compatibility mode.
pub const TOOL: &str = "/usr/bin/archr-compat-debian";
/// One line per port seen: `<fingerprint>\t<script path>`.
pub const SEEN: &str = "compat-notice";
/// Bash, the profile and a grep; a stalled card must not hold the launch.
const ASK_TIME: Duration = Duration::from_secs(3);

/// Show the notice: the port runs in compatibility mode and was not seen
/// as it is now. Without a script to read there is nothing to show.
pub fn should_show(runs_in_compat: bool, seen: Option<&str>, now: Option<&str>) -> bool {
    runs_in_compat && now.is_some() && seen != now
}

/// The script's size and modification time, `<size>:<secs>.<nanos>`.
pub fn fingerprint(script: &Path) -> Option<String> {
    let meta = fs::metadata(script).ok()?;
    let time = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!(
        "{}:{}.{:09}",
        meta.len(),
        time.as_secs(),
        time.subsec_nanos()
    ))
}

/// The fingerprint `script` had when its notice was last answered with A.
pub fn seen(file: &Path, script: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let script = script.to_string_lossy();
    text.lines().find_map(|line| {
        let (print, path) = line.split_once('\t')?;
        (path == script).then(|| print.to_owned())
    })
}

/// Keeps `print` for `script`. Ports deleted since leave the file, so it
/// holds at most one line per installed port.
pub fn remember(file: &Path, script: &Path, print: &str) -> io::Result<()> {
    let name = script.to_string_lossy();
    let old = fs::read_to_string(file).unwrap_or_default();
    let mut text: String = old
        .lines()
        .filter_map(|line| line.split_once('\t').map(|(_, path)| (line, path)))
        .filter(|(_, path)| *path != name && Path::new(path).is_file())
        .map(|(line, _)| format!("{line}\n"))
        .collect();
    text.push_str(&format!("{print}\t{name}\n"));
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = file.with_extension("part");
    fs::write(&part, text)?;
    fs::rename(&part, file)
}

/// `archr-compat-debian would-use SCRIPT`: 0 when the port runs in
/// compatibility mode. No tool, an older one without would-use (usage, 2),
/// a failure or a timeout all read as no: the port then opens as before.
pub fn runs_in_compat(paths: &Paths, script: &Path) -> bool {
    let tool = paths.at(TOOL);
    if !tool.is_file() {
        return false;
    }
    let mut command = Command::new(tool);
    command.arg("would-use").arg(script);
    if let Some(root) = &paths.root {
        command.env("ARCHR_LAUNCHER_ROOT", root);
    }
    match crate::process::capture(&mut command, ASK_TIME, &AtomicBool::new(false), 16 * 1024) {
        Ok(output) => output.status.code() == Some(0),
        Err(error) => {
            log::warn!("archr-compat-debian would-use: {error}");
            false
        }
    }
}
