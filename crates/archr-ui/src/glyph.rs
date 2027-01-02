//! The Lucide icons the launcher ships, by name: no drawing (the SVGs are
//! rasterized by `icons`).

macro_rules! glyphs {
    ($($variant:ident => $file:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
        pub enum Glyph { $($variant),+ }
        impl Glyph {
            pub(crate) fn file(self) -> &'static str {
                match self { $(Self::$variant => $file),+ }
            }
            pub(crate) fn embedded(self) -> &'static str {
                match self {
                    $(Self::$variant => include_str!(concat!("../../../themes/default/icons/", $file, ".svg"))),+
                }
            }
            /// The glyph of a Lucide name the launcher ships.
            pub(crate) fn named(name: &str) -> Option<Self> {
                match name { $($file => Some(Self::$variant),)+ _ => None }
            }
            #[cfg(test)]
            pub(crate) const ALL: &'static [Self] = &[$(Self::$variant),+];
        }
    };
}
glyphs! {
    Cpu => "cpu", Gpu => "monitor", Memory => "memory-stick",
    Recent => "history", Games => "gamepad-2", Tools => "wrench",
    Gear => "settings", Download => "download", Wifi => "wifi",
    WifiOff => "wifi-off", Lock => "lock", Check => "check", Close => "x",
    Loader => "loader-circle", Moon => "moon", Restart => "rotate-cw",
    Power => "power", Clock => "clock", Star => "star",
    Battery => "battery", BatteryLow => "battery-low",
    BatteryMedium => "battery-medium", BatteryFull => "battery-full",
    BatteryCharging => "battery-charging",
    Controls => "gamepad", Play => "play", Sound => "volume-2",
    Globe => "globe", Palette => "palette", Trophy => "trophy", Storage => "hard-drive",
    Grid => "layout-grid",
    StorageIn => "hard-drive-download", StorageOut => "hard-drive-upload",
    ChevronLeft => "chevron-left", ChevronRight => "chevron-right",
    ArrowUpDown => "arrow-up-down", ChevronsUpDown => "chevrons-up-down",
    Shift => "arrow-big-up", Backspace => "delete", Eye => "eye", EyeOff => "eye-off",
    Signal => "signal", SignalLow => "signal-low", SignalMedium => "signal-medium",
    SignalHigh => "signal-high", Puzzle => "puzzle", ShieldCheck => "shield-check",
    Trash => "trash-2", Image => "image", Alert => "triangle-alert",
    Usb => "usb", ArrowLeftRight => "arrow-left-right", ArrowRight => "arrow-right",
    CircleCheck => "circle-check",
    RefreshCw => "refresh-cw",
    CircleX => "circle-x", CircleDashed => "circle-dashed", CircleAlert => "circle-alert",
    Info => "info",
    FolderOpen => "folder-open", Folder => "folder", Search => "search", Store => "store", Bluetooth => "bluetooth",
    List => "list", Music => "music", CloudSun => "cloud-sun",
    SdCard => "sd-card",
}
