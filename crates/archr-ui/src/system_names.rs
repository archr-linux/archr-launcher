//! System names: which systems share another's pictures. No drawing.

/// Systems that share the picture of another; the rest use their own name.
pub(crate) const IMAGE_ALIASES: &[(&str, &str)] = &[
    ("arcade", "mame"),
    ("atomiswave", "dreamcast"),
    ("c128", "c64"),
    ("c16", "c64"),
    ("coleco", "colecovision"),
    ("cps1", "mame"),
    ("cps2", "mame"),
    ("cps3", "mame"),
    ("famicom", "nes"),
    ("fbn", "mame"),
    ("gbah", "gba"),
    ("gbav", "gba"),
    ("gbch", "gbc"),
    ("gbh", "gb"),
    ("genh", "genesis"),
    ("ggh", "gamegear"),
    ("megadrive", "genesis"),
    ("megadrive-japan", "genesis"),
    ("megadriveh", "genesis"),
    // EmulationStation themes call the music player mplayer.
    ("music", "mplayer"),
    ("naomi", "dreamcast"),
    ("ndsiware", "nds"),
    ("neocd", "neogeo"),
    ("nesh", "nes"),
    ("pcenginecd", "pcengine"),
    ("pspminis", "psp"),
    ("satellaview", "snes"),
    ("segacd", "megacd"),
    ("sfc", "snes"),
    ("sgfx", "supergrafx"),
    ("snesh", "snes"),
    ("snesmsu1", "snes"),
    ("st-v", "saturn"),
    ("sufami", "snes"),
    ("tg16cd", "tg16"),
    ("videopac", "odyssey2"),
];

pub(crate) fn lookup(table: &[(&'static str, &'static str)], name: &str) -> Option<&'static str> {
    table.iter().find(|(key, _)| *key == name).map(|(_, v)| *v)
}

/// The name a system shares its pictures with (`megadrive` → `genesis`).
pub(crate) fn shared(name: &str) -> Option<&'static str> {
    lookup(IMAGE_ALIASES, name)
}
