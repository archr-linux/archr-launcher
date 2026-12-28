//! Core options a game's menu sets for one game (Core Options, as the
//! EmulationStation menus had them): the few whose wrong default users
//! meet, by the libretro core that has them. Each is written by the host to
//! RetroArch's per-game options file (`config/<corename>/<rom>.opt`), so
//! "Restore this game's settings" takes it away like any other.

/// One option of one core, and the values the menu steps through.
#[derive(Debug, PartialEq, Eq)]
pub struct CoreOption {
    /// The libretro core's name, as `<system>.core` holds it.
    pub core: &'static str,
    /// The option's key in the `.opt` file.
    pub key: &'static str,
    /// The catalog key of the menu row.
    pub label: &'static str,
    /// The values the core takes, in the core's own spelling; "" (first)
    /// is "as the core has it" (no line for this game).
    pub choices: &'static [&'static str],
}

/// ZX Spectrum (Fuse): the machine. The core's default is the 48K.
pub const FUSE_MACHINE: CoreOption = CoreOption {
    core: "fuse",
    key: "fuse_machine",
    label: "menu.zx_model",
    choices: &[
        "",
        "Spectrum 48K",
        "Spectrum 128K",
        "Spectrum +2",
        "Spectrum +2A",
        "Spectrum +3",
    ],
};

pub const OPTIONS: &[&CoreOption] = &[&FUSE_MACHINE];

/// The option a game running on `emulator`/`core` has in its menu.
pub fn for_core(emulator: &str, core: &str) -> Option<&'static CoreOption> {
    (emulator == "retroarch")
        .then(|| OPTIONS.iter().copied().find(|o| o.core == core))
        .flatten()
}

/// The value as the menu shows it: the core's own words without the
/// machine's family ("128K" for "Spectrum 128K"); None for "".
pub fn short(value: &str) -> Option<&str> {
    (!value.is_empty()).then(|| value.strip_prefix("Spectrum ").unwrap_or(value))
}

/// The value of `key` in an `.opt` file's text (`key = "value"`).
pub fn read(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
    })
}

/// `text` with `key` set to `value`, or its line taken away for "".
pub fn write(text: &str, key: &str, value: &str) -> String {
    let mut out: Vec<String> = text
        .lines()
        .filter(|line| line.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(str::to_owned)
        .collect();
    if !value.is_empty() {
        out.push(format!("{key} = \"{value}\""));
    }
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_fuses_and_reads_and_writes_its_line() {
        assert_eq!(for_core("retroarch", "fuse"), Some(&FUSE_MACHINE));
        assert_eq!(for_core("retroarch", "gambatte"), None);
        assert_eq!(for_core("standalone", "fuse"), None);
        assert_eq!(short("Spectrum 128K"), Some("128K"));
        assert_eq!(short(""), None);
        let file = "fuse_hide_border = \"disabled\"\nfuse_machine = \"Spectrum 48K\"\n";
        assert_eq!(read(file, "fuse_machine").as_deref(), Some("Spectrum 48K"));
        let set = write(file, "fuse_machine", "Spectrum +2A");
        assert_eq!(
            set,
            "fuse_hide_border = \"disabled\"\nfuse_machine = \"Spectrum +2A\"\n"
        );
        assert_eq!(
            write(&set, "fuse_machine", ""),
            "fuse_hide_border = \"disabled\"\n"
        );
        assert_eq!(write("", "fuse_machine", ""), "");
    }
}
