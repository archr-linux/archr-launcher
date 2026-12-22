//! Unmodified Lucide SVGs rasterized at their target size, with resilient theme lookup.
use sdl2::{rwops::RWops, surface::Surface, sys};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

pub const DEFAULT_ICONS_DIR: &str = "/usr/share/archr-launcher/themes/default/icons";

macro_rules! glyphs {
    ($($variant:ident => $file:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
        pub enum Glyph { $($variant),+ }
        impl Glyph {
            fn file(self) -> &'static str {
                match self { $(Self::$variant => $file),+ }
            }
            fn embedded(self) -> &'static str {
                match self {
                    $(Self::$variant => include_str!(concat!("../../../themes/default/icons/", $file, ".svg"))),+
                }
            }
            /// The glyph of a Lucide name the launcher ships.
            pub(crate) fn named(name: &str) -> Option<Self> {
                match name { $($file => Some(Self::$variant),)+ _ => None }
            }
            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$variant),+];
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
    StorageIn => "hard-drive-download",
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
}

#[link(name = "SDL2_image")]
unsafe extern "C" {
    fn IMG_LoadSizedSVG_RW(
        src: *mut sys::SDL_RWops,
        width: libc::c_int,
        height: libc::c_int,
    ) -> *mut sys::SDL_Surface;
}

/// One loader per UI cache; bad files and failed sizes are not retried every frame.
pub(crate) struct IconLoader {
    theme_dir: Option<PathBuf>,
    system_icons_dir: PathBuf,
    /// SVG sources read ahead of time (None: no such file), so a later draw
    /// rasterizes from memory instead of reading the filesystem.
    preloaded: HashMap<PathBuf, Option<String>>,
    failed_files: HashSet<PathBuf>,
    failed_sizes: HashSet<(Glyph, u32)>,
    warned: HashSet<Glyph>,
}

impl IconLoader {
    pub(crate) fn new(theme_dir: Option<&Path>, system_icons_dir: &Path) -> Self {
        Self {
            theme_dir: theme_dir.map(Path::to_path_buf),
            system_icons_dir: system_icons_dir.to_path_buf(),
            preloaded: HashMap::new(),
            failed_files: HashSet::new(),
            failed_sizes: HashSet::new(),
            warned: HashSet::new(),
        }
    }

    fn candidates(&self, glyph: Glyph) -> [Option<PathBuf>; 2] {
        let file = format!("{}.svg", glyph.file());
        [
            self.theme_dir
                .as_ref()
                .map(|dir| dir.join("icons").join(&file)),
            Some(self.system_icons_dir.join(&file)),
        ]
    }

    pub(crate) fn preload(&mut self, glyphs: &[Glyph]) {
        for glyph in glyphs {
            for path in self.candidates(*glyph).into_iter().flatten() {
                let source = path
                    .is_file()
                    .then(|| std::fs::read_to_string(&path).ok())
                    .flatten();
                self.preloaded.insert(path, source);
            }
        }
    }

    fn warn_once(&mut self, glyph: Glyph, message: &str) {
        if self.warned.insert(glyph) {
            log::warn!("Lucide icon {glyph:?}: {message}");
        }
    }

    pub(crate) fn render(&mut self, glyph: Glyph, size: u32) -> Option<Surface<'static>> {
        if self.failed_sizes.contains(&(glyph, size)) {
            return None;
        }
        let file = format!("{}.svg", glyph.file());
        let paths = self.candidates(glyph);
        for path in paths.into_iter().flatten() {
            if self.failed_files.contains(&path) {
                continue;
            }
            let source = match self.preloaded.get(&path) {
                Some(Some(source)) => Ok(source.clone()),
                Some(None) => continue,
                None if !path.is_file() => continue,
                None => std::fs::read_to_string(&path).map_err(|e| e.to_string()),
            };
            match source.and_then(|svg| rasterize(&svg, size)) {
                Ok(surface) => return Some(surface),
                Err(error) => {
                    self.failed_files.insert(path.clone());
                    self.warn_once(
                        glyph,
                        &format!("{}: {error}; trying fallback", path.display()),
                    );
                }
            }
        }
        if let Ok(surface) = rasterize(glyph.embedded(), size) {
            let installed = self.system_icons_dir.join(&file);
            if !self
                .preloaded
                .get(&installed)
                .map_or_else(|| installed.is_file(), Option::is_some)
            {
                self.warn_once(glyph, "installed SVG unavailable; using embedded copy");
            }
            return Some(surface);
        }
        self.failed_sizes.insert((glyph, size));
        self.warn_once(glyph, "all SVG sources failed; omitting icon");
        None
    }
}

// Only Lucide's exact two-unit-stroke dot forms; this is not a general SVG parser.
fn normalize_dots(svg: &str) -> String {
    let mut result = svg.to_owned();
    let numeric = |s: &str| s.parse::<f32>().is_ok();
    for (tag, _) in svg.split('<').filter_map(|s| s.split_once("/>")) {
        let fields: Vec<_> = tag.trim_end().split('"').collect();
        let point = match fields.as_slice() {
            ["path d=", d, ""] => d
                .strip_prefix('M')
                .and_then(|d| d.strip_suffix("h.01").or_else(|| d.strip_suffix("v.01")))
                .and_then(|d| d.split_once(' ')),
            ["line x1=", x, " x2=", end, " y1=", y, " y2=", ey, ""] => {
                (*end == format!("{x}.01") && y == ey).then_some((*x, *y))
            }
            _ => None,
        };
        if let Some((x, y)) = point.filter(|(x, y)| numeric(x) && numeric(y)) {
            let circle =
                format!(r#"<circle cx="{x}" cy="{y}" r="1" fill="currentColor" stroke="none" />"#);
            result = result.replace(&format!("<{tag}/>"), &circle);
        }
    }
    result
}

pub(crate) fn rasterize(svg: &str, size: u32) -> Result<Surface<'static>, String> {
    let svg = normalize_dots(svg).replace("currentColor", "#ffffff");
    let rw = RWops::from_bytes(svg.as_bytes())?;
    let dimension = i32::try_from(size).map_err(|e| e.to_string())?;
    // SDL_image borrows the RWops; Surface takes ownership of the result.
    let raw = unsafe { IMG_LoadSizedSVG_RW(rw.raw(), dimension, dimension) };
    if raw.is_null() {
        Err(sdl2::get_error())
    } else {
        Ok(unsafe { Surface::from_ll(raw) })
    }
}

/// A picture in SVG (a module's cover), drawn `side` pixels on its longer
/// side and kept in its own colours, as RGBA bytes for the cover worker.
pub(crate) fn rasterize_picture(svg: &[u8], side: u32) -> Result<image::RgbaImage, String> {
    let rw = RWops::from_bytes(svg)?;
    let dimension = i32::try_from(side).map_err(|e| e.to_string())?;
    // Both sides given, SDL_image keeps the aspect ratio and fits the
    // drawing in the square. Only the width (height 0) let a tall, thin
    // drawing grow without end: a 10 by 2000 strip at 1024 across was
    // 1024 by 204800 pixels, 800 MiB.
    let raw = unsafe { IMG_LoadSizedSVG_RW(rw.raw(), dimension, dimension) };
    if raw.is_null() {
        return Err(sdl2::get_error());
    }
    let surface =
        unsafe { Surface::from_ll(raw) }.convert_format(sdl2::pixels::PixelFormatEnum::ABGR8888)?;
    let (width, height, pitch) = (surface.width(), surface.height(), surface.pitch() as usize);
    let row = width as usize * 4;
    let rgba = surface
        .without_lock()
        .ok_or("SVG surface needs a lock")?
        .chunks(pitch)
        .take(height as usize)
        .flat_map(|line| line[..row].iter().copied())
        .collect();
    image::RgbaImage::from_raw(width, height, rgba).ok_or_else(|| "SVG size mismatch".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dot_transform_handles_exact_forms_and_leaves_complex_paths_alone() {
        for path in ["M12 20h.01", "M15 9h.01", "M12 20v.01"] {
            let svg = format!(r#"<path d="{path}" />"#);
            assert!(normalize_dots(&svg).contains("<circle"));
        }
        for path in ["M12 20h.01m-8-16h8", "M2 2h8M12 20h.01", "M12 20h.012"] {
            let svg = format!(r#"<path d="{path}" />"#);
            assert_eq!(normalize_dots(&svg), svg);
        }
    }

    #[test]
    fn bundled_dot_audit_changes_only_the_known_affected_icons() {
        for &glyph in Glyph::ALL {
            let svg = glyph.embedded();
            let normalized = normalize_dots(svg);
            let added = match glyph {
                Glyph::Wifi
                | Glyph::WifiOff
                | Glyph::Signal
                | Glyph::SignalLow
                | Glyph::SignalMedium
                | Glyph::SignalHigh
                | Glyph::Alert
                | Glyph::CircleAlert
                | Glyph::Info => 1,
                Glyph::Controls | Glyph::Games | Glyph::Storage | Glyph::StorageIn => 2,
                Glyph::List => 3,
                _ => 0,
            };
            assert_eq!(
                normalized.matches("<circle").count(),
                svg.matches("<circle").count() + added,
                "{glyph:?}"
            );
            if added == 0 {
                assert_eq!(normalized, svg, "unrelated geometry in {glyph:?}");
            }
        }
    }

    #[test]
    fn wifi_dot_survives_small_raster_sizes() {
        for size in [16, 24] {
            let surface = rasterize(Glyph::Wifi.embedded(), size)
                .unwrap()
                .convert_format(sdl2::pixels::PixelFormatEnum::RGBA32)
                .unwrap();
            let (x, y) = (size / 2, size * 20 / 24);
            surface.with_lock(|pixels| {
                assert!(
                    (y - 1..=y).any(|y| (x - 1..=x)
                        .any(|x| pixels[(y * surface.pitch() + x * 4 + 3) as usize] > 32)),
                    "Wi-Fi dot disappeared at {size}px"
                );
            });
        }
    }

    #[test]
    fn preloaded_sources_keep_dot_normalization_after_the_file_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 20h.01" /></svg>"#;
        std::fs::write(dir.path().join("wifi.svg"), svg).unwrap();
        let mut loader = IconLoader::new(None, dir.path());
        loader.preload(&[Glyph::Wifi]);
        drop(dir);
        for size in [16, 24] {
            let actual = loader.render(Glyph::Wifi, size).unwrap();
            let expected = rasterize(svg, size).unwrap();
            assert_eq!(
                actual.without_lock().unwrap(),
                expected.without_lock().unwrap()
            );
            assert!(actual.without_lock().unwrap().iter().any(|&b| b != 0));
        }
        assert!(loader.warned.is_empty());
    }

    #[test]
    fn embedded_svgs_render_at_target_sizes() {
        for &glyph in Glyph::ALL {
            for size in [16, 24, 48] {
                let surface = rasterize(glyph.embedded(), size).unwrap();
                assert_eq!((surface.width(), surface.height()), (size, size));
                assert!(surface
                    .without_lock()
                    .unwrap()
                    .iter()
                    .any(|&byte| byte != 0));
            }
        }
    }

    #[test]
    fn theme_overrides_system_and_bad_file_falls_back_without_retry() {
        let dir = tempfile::tempdir().unwrap();
        let theme = dir.path().join("theme");
        let system = dir.path().join("system");
        std::fs::create_dir_all(theme.join("icons")).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        let rect = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\"><rect width=\"24\" height=\"24\" fill=\"currentColor\"/></svg>";
        std::fs::write(system.join("wrench.svg"), rect).unwrap();
        let mut default = IconLoader::new(None, &system);
        let system_pixels = default.render(Glyph::Tools, 24).unwrap();
        std::fs::write(
            theme.join("icons/wrench.svg"),
            rect.replace("rect", "circle"),
        )
        .unwrap();
        let mut loader = IconLoader::new(Some(&theme), &system);
        let theme_pixels = loader.render(Glyph::Tools, 24).unwrap();
        assert_ne!(
            theme_pixels.without_lock().unwrap(),
            system_pixels.without_lock().unwrap()
        );
        std::fs::write(theme.join("icons/wrench.svg"), "not an SVG").unwrap();
        let mut loader = IconLoader::new(Some(&theme), &system);
        let fallback = loader.render(Glyph::Tools, 24).unwrap();
        assert_eq!(
            fallback.without_lock().unwrap(),
            system_pixels.without_lock().unwrap()
        );
        assert_eq!(loader.failed_files.len(), 1);
        std::fs::write(
            theme.join("icons/wrench.svg"),
            rect.replace("rect", "circle"),
        )
        .unwrap();
        let cached_fallback = loader.render(Glyph::Tools, 16).unwrap();
        let system_small = default.render(Glyph::Tools, 16).unwrap();
        assert_eq!(
            cached_fallback.without_lock().unwrap(),
            system_small.without_lock().unwrap()
        );
        assert_eq!(loader.warned.len(), 1);
        std::fs::remove_file(system.join("wrench.svg")).unwrap();
        assert!(
            loader.render(Glyph::Tools, 48).is_some(),
            "embedded copy survives missing install"
        );
    }
}
