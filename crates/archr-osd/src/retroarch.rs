//! RetroArch's own L3+R3. The distribution's RetroArch opens its menu on
//! L3+R3 (`input_menu_toggle_gamepad_combo = "2"`), the mini-player's chord
//! (F136): both came up together (second walk on the .10, item 8). The OSD
//! only reads the pads until every key is up (pads.rs: nothing is ever
//! written to an input device), so RetroArch always sees the chord. What
//! the OSD does: at the chord it reads the running RetroArch's config, and
//! when that combo is set it toggles RetroArch's menu back once the chord
//! is over, through RetroArch's network commands when they are on
//! (`network_cmd_enable`); when they are off it says so in its log. The
//! real cure is in the distribution: the combo off (SELECT+X still opens
//! RetroArch's menu).

use std::path::{Path, PathBuf};

/// RetroArch's combo value for L3+R3.
const COMBO_L3_R3: &str = "2";
/// The config RetroArch reads when its command line names none.
pub const DEFAULT_CONFIG: &str = "/storage/.config/retroarch/retroarch.cfg";

/// How long after the chord the menu is toggled back: RetroArch polls its
/// pads once a frame, and a toggle in the frame of its own chord would be
/// the same press.
pub const AFTER: std::time::Duration = std::time::Duration::from_millis(300);

/// The running RetroArch opens its menu on L3+R3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuCombo {
    /// Its network command port, when it listens (`network_cmd_enable`).
    pub port: Option<u16>,
}

/// A retroarch.cfg's value for `key` (`key = "value"`), the last one.
fn value<'a>(cfg: &'a str, key: &str) -> Option<&'a str> {
    cfg.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"'))
        })
        .last()
}

/// Whether `cfg` (a retroarch.cfg's text) opens the menu on L3+R3.
pub fn menu_combo(cfg: &str) -> Option<MenuCombo> {
    if value(cfg, "input_menu_toggle_gamepad_combo")? != COMBO_L3_R3 {
        return None;
    }
    let on = value(cfg, "network_cmd_enable") == Some("true");
    let port = value(cfg, "network_cmd_port")
        .and_then(|p| p.parse::<u16>().ok())
        .filter(|p| *p > 0)
        .unwrap_or(55355);
    Some(MenuCombo {
        port: on.then_some(port),
    })
}

/// The config of the RetroArch running now (`--config`/`-c` on its command
/// line, else [`DEFAULT_CONFIG`]); None when none runs. `proc` is /proc.
pub fn running_config(proc: &Path) -> Option<PathBuf> {
    for entry in std::fs::read_dir(proc).ok()?.flatten() {
        let dir = entry.path();
        let numeric = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
        if !numeric {
            continue;
        }
        let comm = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
        if comm.trim_end() != "retroarch" {
            continue;
        }
        let cmdline = std::fs::read(dir.join("cmdline")).unwrap_or_default();
        let args: Vec<String> = cmdline
            .split(|b| *b == 0)
            .map(|a| String::from_utf8_lossy(a).into_owned())
            .collect();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(path) = a.strip_prefix("--config=") {
                return Some(path.into());
            }
            if a == "--config" || a == "-c" {
                return it.next().map(PathBuf::from);
            }
        }
        return Some(DEFAULT_CONFIG.into());
    }
    None
}

/// Whether the RetroArch running now opens its menu on L3+R3.
pub fn probe() -> Option<MenuCombo> {
    let cfg = running_config(Path::new("/proc"))?;
    menu_combo(&std::fs::read_to_string(cfg).ok()?)
}

/// Toggles RetroArch's menu: `MENU_TOGGLE` to its command port.
pub fn toggle_menu(port: u16) {
    let sent = std::net::UdpSocket::bind(("127.0.0.1", 0))
        .and_then(|sock| sock.send_to(b"MENU_TOGGLE", ("127.0.0.1", port)));
    match sent {
        Ok(_) => eprintln!("archr-osd: mini-player: RetroArch's menu toggled back"),
        Err(e) => eprintln!("archr-osd: mini-player: RetroArch command: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_l3_r3_combo_is_found_with_its_command_port() {
        let cfg = "input_menu_toggle_btn = \"2\"\ninput_menu_toggle_gamepad_combo = \"2\"\nnetwork_cmd_enable = \"true\"\nnetwork_cmd_port = \"55400\"\n";
        assert_eq!(menu_combo(cfg), Some(MenuCombo { port: Some(55400) }));
        // The .10's: commands off.
        let cfg = "input_menu_toggle_gamepad_combo = \"2\"\nnetwork_cmd_enable = \"false\"\nnetwork_cmd_port = \"55355\"\n";
        assert_eq!(menu_combo(cfg), Some(MenuCombo { port: None }));
        // Commands on, the default port.
        let cfg = "input_menu_toggle_gamepad_combo = \"2\"\nnetwork_cmd_enable = \"true\"\n";
        assert_eq!(menu_combo(cfg), Some(MenuCombo { port: Some(55355) }));
    }

    #[test]
    fn other_combos_are_no_conflict() {
        for v in ["0", "nul", "9", "5", "4"] {
            let cfg = format!("input_menu_toggle_gamepad_combo = \"{v}\"\n");
            assert_eq!(menu_combo(&cfg), None, "{v}");
        }
        assert_eq!(menu_combo(""), None);
    }

    #[test]
    fn the_running_retroarch_and_its_config() {
        let dir = tempfile::tempdir().unwrap();
        let pid = |n: &str, comm: &str, cmdline: &[&str]| {
            let d = dir.path().join(n);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("comm"), format!("{comm}\n")).unwrap();
            std::fs::write(d.join("cmdline"), cmdline.join("\0") + "\0").unwrap();
        };
        pid("12", "sway", &["sway"]);
        assert_eq!(running_config(dir.path()), None);
        pid(
            "340",
            "retroarch",
            &["retroarch", "-L", "/tmp/core.so", "x.nes"],
        );
        assert_eq!(
            running_config(dir.path()),
            Some(PathBuf::from(DEFAULT_CONFIG))
        );
        pid(
            "340",
            "retroarch",
            &["retroarch", "--config", "/tmp/ra.cfg", "-L", "/tmp/core.so"],
        );
        assert_eq!(
            running_config(dir.path()),
            Some(PathBuf::from("/tmp/ra.cfg"))
        );
        pid("340", "retroarch", &["retroarch", "-c", "/tmp/rb.cfg"]);
        assert_eq!(
            running_config(dir.path()),
            Some(PathBuf::from("/tmp/rb.cfg"))
        );
        pid("340", "retroarch", &["retroarch", "--config=/tmp/rc.cfg"]);
        assert_eq!(
            running_config(dir.path()),
            Some(PathBuf::from("/tmp/rc.cfg"))
        );
    }
}
