//! Systems screen artwork panel: console image or a generated typographic card.
use super::{pixels, selection, system_count, system_title, Frame, Ui};
use crate::icons::Glyph;
use crate::{
    appearance::mix,
    covers::CoverCache,
    i18n::I18n,
    layout::{Info, Layout, List},
    state::DataSource,
    text::{Align, Face},
    theme::{Rgba, Theme},
};
use sdl2::{rect::Rect, render::TextureCreator, video::WindowContext};
use std::path::{Path, PathBuf};

/// Decoded console pictures are this size, whatever box shows them.
const IMAGE_BOX: (f32, f32) = (210., 160.);
const EXTENSIONS: [&str; 3] = ["png", "jpg", "webp"];

/// Systems that share the picture of another; the rest use their own name.
const IMAGE_ALIASES: &[(&str, &str)] = &[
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

/// Watermark text where the uppercased system name would be long or unclear.
const SHORT_NAMES: &[(&str, &str)] = &[
    // The Moonlight collection is drawn like a system, as its plain name.
    ("@moonlight", "MOONLIGHT"),
    ("amigacd32", "CD32"),
    ("amstradcpc", "CPC"),
    ("atari2600", "2600"),
    ("atari5200", "5200"),
    ("atari7800", "7800"),
    ("atarijaguar", "JAG"),
    ("colecovision", "COLECO"),
    ("dreamcast", "DC"),
    ("gamegear", "GG"),
    ("genesis", "GEN"),
    ("mastersystem", "SMS"),
    ("megacd", "MCD"),
    ("megadrive", "MD"),
    ("megadrive-japan", "MD"),
    ("megadriveh", "MD"),
    ("pcengine", "PCE"),
    ("pcenginecd", "PCE-CD"),
    ("psx", "PS1"),
    ("saturn", "SAT"),
    ("scummvm", "SVM"),
    ("segacd", "SCD"),
    ("supergrafx", "SGX"),
    ("wonderswan", "WS"),
    ("wonderswancolor", "WSC"),
];

fn lookup(table: &[(&'static str, &'static str)], name: &str) -> Option<&'static str> {
    table.iter().find(|(key, _)| *key == name).map(|(_, v)| *v)
}

/// The name a system shares its pictures with (`megadrive` → `genesis`).
pub(crate) fn shared(name: &str) -> Option<&'static str> {
    lookup(IMAGE_ALIASES, name)
}

pub(super) fn short_name(name: &str) -> String {
    lookup(SHORT_NAMES, name).map_or_else(|| name.to_uppercase(), str::to_owned)
}
/// The short name drawn where a system has no picture; the Modules row's
/// is its name, in the user's language.
pub(super) fn short_label(name: &str, catalog: &I18n) -> String {
    if name == crate::modules::SYSTEM {
        catalog.text("settings.modules").to_uppercase()
    } else {
        short_name(name)
    }
}

/// User directory first, then the theme; within each, the system's own file
/// before its alias. An app's picture is `app-<id>` there, else its own.
fn candidates(dirs: &[&Path], row: &str, apps: &[crate::apps::Row]) -> Vec<PathBuf> {
    let app = crate::apps::module_of(row).map(|id| format!("app-{id}"));
    let name = app.as_deref().unwrap_or(row.trim_start_matches('@'));
    let keys = [Some(name), lookup(IMAGE_ALIASES, name)];
    let mut found = Vec::new();
    for dir in dirs {
        for key in keys.iter().flatten() {
            found.extend(
                EXTENSIONS
                    .iter()
                    .map(|ext| dir.join(format!("{key}.{ext}"))),
            );
        }
    }
    let own = apps.iter().find(|app| app.key == row);
    found.extend(own.and_then(|app| app.art.clone()));
    found
}

/// Greedy word wrapping, splitting oversized words without dropping characters.
pub(super) fn wrap(
    text: &str,
    width: u32,
    mut measure: impl FnMut(&str) -> Result<u32, String>,
) -> Result<Vec<String>, String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(line) = lines.last_mut() {
            let joined = format!("{line} {word}");
            if measure(&joined)? <= width {
                *line = joined;
                continue;
            }
        }
        if measure(word)? <= width {
            lines.push(word.to_owned());
            continue;
        }
        let mut line = String::new();
        for c in word.chars() {
            let joined = format!("{line}{c}");
            if !line.is_empty() && measure(&joined)? > width {
                lines.push(std::mem::take(&mut line));
            }
            line.push(c);
        }
        lines.push(line);
    }
    Ok(lines)
}

pub(super) struct SystemArt<'a> {
    covers: CoverCache<'a>,
    dirs: Vec<PathBuf>,
    pixel: bool,
    size: (u32, u32),
    wanted: Vec<Vec<PathBuf>>,
    /// The apps' rows: their own pictures and icons.
    apps: Vec<crate::apps::Row>,
}

impl<'a> SystemArt<'a> {
    pub(super) fn new(
        creator: &'a TextureCreator<WindowContext>,
        cache: PathBuf,
        dirs: Vec<PathBuf>,
        size: (u32, u32),
        pixel: bool,
    ) -> Self {
        // Pixel thumbnails live apart from the smooth ones of the same files.
        let cache = if pixel { cache.join("pixel") } else { cache };
        Self {
            covers: CoverCache::scaled(creator, cache, size, pixel),
            pixel,
            size,
            dirs,
            wanted: Vec::new(),
            apps: Vec::new(),
        }
    }
    /// The rows the library shows now.
    pub(super) fn set_apps(&mut self, rows: &[crate::apps::Row]) {
        if self.apps != rows {
            self.apps = rows.to_vec();
        }
    }
    pub(super) fn icon(&self, name: &str) -> Option<std::sync::Arc<str>> {
        self.apps.iter().find(|a| a.key == name)?.icon.clone()
    }

    /// Selected row first, then its neighbours; collections have no image.
    pub(super) fn want(&mut self, names: &[&str]) {
        let dirs: Vec<_> = self.dirs.iter().map(PathBuf::as_path).collect();
        self.wanted = names
            .iter()
            .filter(|name| has_picture(name))
            .map(|name| candidates(&dirs, name, &self.apps))
            .collect();
    }
    /// The cache key of `name`'s picture, if it can have one.
    pub(super) fn key(&self, name: &str) -> Option<PathBuf> {
        let dirs: Vec<_> = self.dirs.iter().map(PathBuf::as_path).collect();
        has_picture(name)
            .then(|| candidates(&dirs, name, &self.apps).into_iter().next())
            .flatten()
    }

    /// Retries a request the loader was too busy to take, then uploads results.
    pub(super) fn tick(&mut self) -> bool {
        self.covers.request_candidates(&self.wanted);
        self.covers.poll()
    }
    /// Every console picture asked for has loaded (or failed to).
    pub(super) fn covers(&self) -> &CoverCache<'a> {
        &self.covers
    }
    pub(super) fn idle(&self) -> bool {
        self.covers.idle()
    }
}

/// The name a row's pictures go by in a theme: without the `@`, and an
/// app's by its module id (`@app:itchio` is `itchio`: a file name with a
/// colon cannot be unpacked on Windows).
pub(crate) fn art_key(name: &str) -> &str {
    let name = name.trim_start_matches('@');
    name.strip_prefix("app:").unwrap_or(name)
}
fn has_picture(name: &str) -> bool {
    !name.starts_with('@')
        || crate::modules::system_row(name)
        || crate::apps::module_of(name).is_some()
}
/// A collection's glyph; apps draw their own icon instead.
pub(crate) fn collection(name: &str) -> bool {
    name.starts_with('@') && !crate::modules::system_row(name)
}
/// Entries `cursor` and its neighbours, the selection first.
fn nearby(rows: &[String], cursor: usize, reach: usize) -> Vec<&str> {
    let mut near = vec![cursor];
    for step in 1..=reach {
        near.extend(cursor.checked_sub(step));
        near.push(cursor + step);
    }
    near.into_iter()
        .filter_map(|i| rows.get(i))
        .map(String::as_str)
        .collect()
}

impl Ui<'_, '_> {
    /// Where system pictures are looked for: the user's folder, the
    /// theme's, then the default theme's (a theme without pictures shows
    /// those).
    fn art_dirs(&self) -> Vec<PathBuf> {
        let base = self.root.clone().unwrap_or_else(|| PathBuf::from("/"));
        let default = self
            .default_theme_dir
            .clone()
            .unwrap_or_else(|| base.join(crate::theme::DEFAULT_THEME_DIR.trim_start_matches('/')));
        let mut dirs: Vec<PathBuf> = [
            Some(base.join("storage/.config/archr-launcher/systems")),
            self.theme_dir.as_ref().map(|dir| dir.join("systems")),
            Some(default.join("systems")),
        ]
        .into_iter()
        .flatten()
        .collect();
        dirs.dedup();
        dirs
    }
    /// The files `name`'s picture may be, in the order the launcher looks.
    pub(super) fn system_files(&self, name: &str) -> Vec<PathBuf> {
        if !has_picture(name) {
            return Vec::new();
        }
        let dirs = self.art_dirs();
        let dirs: Vec<_> = dirs.iter().map(PathBuf::as_path).collect();
        let apps = self.art.as_ref().map_or(&[][..], |art| &art.apps[..]);
        candidates(&dirs, name, apps)
    }
    /// The files `name`'s logo may be in the theme's `logos/` folder.
    pub(super) fn logo_files(&self, name: &str) -> Vec<PathBuf> {
        let Some(dir) = self.theme_dir.as_ref().map(|d| d.join("logos")) else {
            return Vec::new();
        };
        let name = art_key(name);
        [Some(name), lookup(IMAGE_ALIASES, name)]
            .into_iter()
            .flatten()
            .flat_map(|key| {
                ["svg", "png", "webp", "jpg"]
                    .iter()
                    .map(move |ext| format!("{key}.{ext}"))
            })
            .map(|file| dir.join(file))
            .collect()
    }

    /// `name`'s clip in the theme's `videos/` folder, or the shared name's.
    pub(super) fn clip_files(&self, name: &str) -> Vec<PathBuf> {
        let Some(dir) = self.theme_dir.as_ref().map(|d| d.join("videos")) else {
            return Vec::new();
        };
        let name = name.trim_start_matches('@');
        [Some(name), lookup(IMAGE_ALIASES, name)]
            .into_iter()
            .flatten()
            .map(|key| dir.join(format!("{key}.mp4")))
            .collect()
    }

    pub(super) fn ensure_art(&mut self) {
        let Some(creator) = self.creator else { return };
        let base = self.root.clone().unwrap_or_else(|| PathBuf::from("/"));
        let dirs = self.art_dirs();
        // Decoded at the largest box the active view shows them in, so a
        // picture is only ever reduced on screen, never enlarged and blurred.
        let mut size = (self.px(IMAGE_BOX.0) as u32, self.px(IMAGE_BOX.1) as u32);
        if let Some((_, view)) = &self.view {
            let systems = &view.systems;
            let art = systems.art.map(|a| self.area(a.rect));
            let tile = (systems.list.mark == crate::layout::Mark::Tile)
                .then_some(self.frame.size(systems.list.selected) as u32);
            for (w, h) in art
                .map(|r| (r.width(), r.height()))
                .into_iter()
                .chain(tile.map(|side| (side, side)))
            {
                size = (size.0.max(w), size.1.max(h));
            }
        }
        let pixel = self.pixel_art;
        if self
            .art
            .as_ref()
            .is_some_and(|art| art.dirs == dirs && art.pixel == pixel && art.size == size)
        {
            return;
        }
        self.art = Some(SystemArt::new(
            creator,
            base.join("storage/.cache/archr-launcher/thumbs"),
            dirs,
            size,
            pixel,
        ));
    }

    pub(super) fn system_panel(
        &mut self,
        rows: &[String],
        cursor: usize,
        data: &dyn DataSource,
        theme: &Theme,
        layout: &Layout,
    ) -> Result<(), String> {
        let Some(name) = rows.get(cursor) else {
            return Ok(());
        };
        let panel = layout
            .panel
            .map(|p| (self.area(p.rect), self.frame.size(p.radius)));
        if let Some(own) = &layout.panel {
            let rect = self.layout_panel("panel", own, theme)?;
            self.canvas.set_clip_rect(rect);
        }
        // Tiles draw their own pictures.
        if let Some(art) = layout
            .art
            .filter(|_| layout.list.mark != crate::layout::Mark::Tile)
        {
            let rect = self.area(art.rect);
            let path = self.art.as_mut().and_then(|a| {
                a.want(&nearby(rows, cursor, 1));
                a.key(name)
            });
            let alpha = (art.opacity * 255.).round() as u8;
            if !self.console_image(rect, path.as_ref(), alpha) {
                let card = panel.map_or(rect, |p| p.0);
                self.faded(art.opacity, |ui| ui.generated_card(card, name, theme))?;
            }
            self.old_art()?;
        }
        if let Some((rect, _)) = panel.filter(|_| !self.has_frame("panel")) {
            let pad = self.px(16.);
            self.rounded(
                Rect::new(
                    rect.x() + pad,
                    rect.y() + pad,
                    self.px(28.) as u32,
                    self.px(4.) as u32,
                ),
                self.px(2.) as f32,
                theme.highlight_bg,
                None,
            )?;
        }
        if let Some(info) = layout.info {
            // Text straight over the background takes the theme's outline.
            self.look.outlining = layout.panel.is_none();
            let drawn = self.faded(info.opacity, |ui| ui.panel_text(&info, name, data, theme));
            self.look.outlining = false;
            drawn?;
        }
        self.canvas.set_clip_rect(None);
        if let Some(dots) = layout.dots {
            self.dots(self.area(dots), rows.len(), cursor, theme)?;
        }
        Ok(())
    }

    /// Systems as a row of tiles, the selected one large in the middle.
    pub(super) fn tiles(
        &mut self,
        rows: &[String],
        cursor: usize,
        lifted: bool,
        theme: &Theme,
        list: &List,
    ) -> Result<(), String> {
        let Frame { now, .. } = self.frame;
        let area = self.area(list.rect);
        if self.list.key != "@tiles" {
            self.list.key = "@tiles".into();
            self.list.pill.retarget(cursor as f32, now);
            self.list.pill.snap();
        } else {
            self.list.pill.retarget(cursor as f32, now);
        }
        if rows.is_empty() {
            let text = self.catalog.text(if self.loading {
                "loading"
            } else {
                "empty.systems"
            });
            return self.label_aligned(
                &text,
                (Face::Regular, 16., theme.muted),
                area,
                Align::Center,
            );
        }
        if let Some(art) = &mut self.art {
            art.want(&nearby(rows, cursor, 2));
        }
        let at = self.list.pill.value(now);
        let [small, big, gap] = [list.row, list.selected, list.gap].map(|v| self.frame.size(v));
        let reach = big / 2. + gap + small / 2.;
        let (cx, cy) = (area.center().x() as f32, area.center().y() as f32);
        let span = (area.width() as f32 / (small + gap)).ceil() as usize / 2 + 2;
        let first = (at.floor() as usize).saturating_sub(span);
        let mut tiles: Vec<(usize, f32, f32)> = (first
            ..rows.len().min(at.ceil() as usize + span + 1))
            .map(|i| {
                let d = i as f32 - at;
                let (offset, side) = if d.abs() < 1. {
                    (d * reach, big + (small - big) * d.abs())
                } else {
                    (d.signum() * (reach + (d.abs() - 1.) * (small + gap)), small)
                };
                (i, cx + offset, side)
            })
            .collect();
        // Nearest last, so the selection's shadow lies over its neighbours.
        tiles.sort_by_key(|tile| std::cmp::Reverse(tile.0.abs_diff(cursor)));
        // Kept within the row's width only: the selection's shadow spills
        // above and below it.
        self.canvas
            .set_clip_rect(Rect::new(area.x(), 0, area.width(), self.frame.height));
        for (i, x, side) in tiles {
            let focus = ((side - small) / (big - small).max(1.)).clamp(0., 1.);
            let rect = Rect::new(
                (x - side / 2.).round() as i32,
                (cy - side / 2.).round() as i32,
                side.round().max(1.) as u32,
                side.round().max(1.) as u32,
            );
            let radius = self.frame.size(list.radius) * side / big;
            let fill = mix(theme.surface, theme.surface_elevated, focus);
            if i == cursor && lifted {
                self.rounded(
                    rect,
                    radius,
                    Rgba {
                        a: 40,
                        ..theme.highlight_bg
                    },
                    None,
                )?;
                self.geometry
                    .dashed(&mut self.canvas, rect, radius, theme.highlight_bg)?;
            } else if i == cursor && theme.focus == crate::theme::FocusStyle::Lift {
                // Lifted: grown, raised and ringed instead of the pill.
                let grown = self.lift_focus(rect, radius, focus, theme)?;
                let grown_radius = radius * grown.width() as f32 / rect.width().max(1) as f32;
                if !self.framed("tile_selected", grown)? {
                    self.rounded(grown, grown_radius, theme.surface_elevated, None)?;
                }
                self.tile_face(grown, &rows[i], theme, 255, focus)?;
                self.focus_ring(grown, grown_radius, theme)?;
                continue;
            } else if i == cursor && self.framed("tile_selected", rect)? {
            } else if i == cursor {
                self.panel(rect, radius, theme.highlight_bg, theme.highlight_bg)?;
                let border = self.px(2.);
                let inner = Rect::new(
                    rect.x() + border,
                    rect.y() + border,
                    rect.width().saturating_sub(2 * border as u32).max(1),
                    rect.height().saturating_sub(2 * border as u32).max(1),
                );
                self.rounded(inner, (radius - border as f32).max(0.), fill, None)?;
            } else if !self.framed("tile", rect)? {
                self.rounded(rect, radius, fill, None)?;
            }
            // Neighbours sit back at 70%.
            let alpha = (255. * (0.7 + 0.3 * focus)).round() as u8;
            self.tile_face(rect, &rows[i], theme, alpha, focus)?;
        }
        self.canvas.set_clip_rect(None);
        Ok(())
    }

    /// The picture inside a tile, or the system's short name.
    fn tile_face(
        &mut self,
        rect: Rect,
        name: &str,
        theme: &Theme,
        alpha: u8,
        focus: f32,
    ) -> Result<(), String> {
        let pad = (rect.width() as f32 * 0.14).round() as i32;
        let inner = Rect::new(
            rect.x() + pad,
            rect.y() + pad,
            rect.width().saturating_sub(2 * pad as u32).max(1),
            rect.height().saturating_sub(2 * pad as u32).max(1),
        );
        let path = self.art.as_ref().and_then(|a| a.key(name));
        if self.console_image(inner, path.as_ref(), alpha) {
            return Ok(());
        }
        let ink = Rgba {
            a: alpha,
            ..mix(theme.dim_text, theme.text_secondary, focus)
        };
        if collection(name) {
            let side = (inner.width().min(inner.height()) as f32 * 0.5) as u32;
            let icon = Rect::new(
                inner.center().x() - side as i32 / 2,
                inner.center().y() - side as i32 / 2,
                side,
                side,
            );
            if crate::apps::module_of(name).is_some() {
                let svg = self.art.as_ref().and_then(|a| a.icon(name));
                return self.module_icon((svg.as_deref(), ""), icon, ink);
            }
            let glyph = selection(name == "@favorites", Glyph::Clock, Glyph::Star);
            return self.icon(glyph, icon, ink);
        }
        let text = short_label(name, &self.catalog);
        let mut size = rect.height() as f32 / self.frame.scale * 0.16;
        while size > 10. && self.measure(&text, Face::Semibold, size)? > inner.width() {
            size -= 1.;
        }
        self.label_aligned(&text, (Face::Semibold, size, ink), inner, Align::Center)
    }

    /// Where the selection sits among the systems: a short window of dots.
    fn dots(&mut self, rect: Rect, len: usize, cursor: usize, theme: &Theme) -> Result<(), String> {
        const MOST: usize = 5;
        let shown = len.min(MOST);
        if shown < 2 {
            return Ok(());
        }
        let start = cursor.saturating_sub(MOST / 2).min(len - shown);
        let (dot, wide, gap) = (self.px(6.), self.px(18.), self.px(6.));
        let total = dot * (shown as i32 - 1) + wide + gap * (shown as i32 - 1);
        let mut x = rect.center().x() - total / 2;
        let y = rect.center().y() - dot / 2;
        for n in start..start + shown {
            let w = if n == cursor { wide } else { dot };
            let ink = selection(n == cursor, theme.border, theme.highlight_bg);
            self.rounded(
                Rect::new(x, y, w as u32, dot as u32),
                dot as f32 / 2.,
                ink,
                None,
            )?;
            x += w + gap;
        }
        Ok(())
    }

    /// Draws the loaded image contained in `area`, with a soft shadow; false
    /// while absent or loading.
    pub(super) fn console_image(&mut self, area: Rect, path: Option<&PathBuf>, alpha: u8) -> bool {
        let (Some(art), Some(path)) = (&mut self.art, path) else {
            return false;
        };
        let Some(texture) = art.covers.get_mut(path) else {
            return false;
        };
        let (box_w, box_h) = (area.width() as i32, area.height() as i32);
        let size = texture.query();
        let scale = (box_w as f32 / size.width as f32).min(box_h as f32 / size.height as f32);
        // Pixel art grows by whole multiples only.
        let scale = if self.pixel_art && scale >= 1. {
            scale.floor()
        } else {
            scale
        };
        let w = (size.width as f32 * scale).round().max(1.) as u32;
        let h = (size.height as f32 * scale).round().max(1.) as u32;
        let dst = Rect::new(
            area.x() + (box_w - w as i32) / 2,
            area.y() + (box_h - h as i32) / 2,
            w,
            h,
        );
        // Three stacked ellipses approximate a blurred contact shadow.
        let black = |a: u8| Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: (u16::from(a) * u16::from(alpha) / 255) as u8,
        };
        let soft = self.shadow_style == crate::theme::ShadowStyle::Soft;
        for (span, thick, shade) in [(0.9, 14., 26), (0.72, 10., 30), (0.5, 6., 36)]
            .into_iter()
            .filter(|_| soft)
        {
            let sw = (w as f32 * span) as u32;
            let sh = self.frame.px(thick) as u32;
            let shadow = Rect::new(
                dst.center().x() - sw as i32 / 2,
                dst.bottom() - sh as i32 / 2 - self.frame.px(3.),
                sw,
                sh,
            );
            // Errors only skip the decoration.
            let _ =
                self.geometry
                    .rounded(&mut self.canvas, shadow, sh as f32 / 2., black(shade), None);
        }
        texture.set_alpha_mod(alpha);
        self.canvas.copy(texture, None, dst).is_ok()
    }

    pub(super) fn generated_card(
        &mut self,
        rect: Rect,
        name: &str,
        theme: &Theme,
    ) -> Result<(), String> {
        let ink = theme.surface_elevated;
        if collection(name) {
            let side = self.px(96.);
            let icon = self.frame.square(
                rect.right() - self.px(24.) - side,
                rect.y() + self.px(40.),
                96.,
            );
            if crate::apps::module_of(name).is_some() {
                let svg = self.art.as_ref().and_then(|a| a.icon(name));
                return self.module_icon((svg.as_deref(), ""), icon, ink);
            }
            let glyph = if name == "@favorites" {
                Glyph::Star
            } else {
                Glyph::Clock
            };
            return self.icon(glyph, icon, ink);
        }
        let text = short_label(name, &self.catalog);
        let label = generated_label(self.frame, rect, text, theme, |text, face, size| {
            self.measure(text, face, size)
        })?;
        self.label_aligned(&label.text, label.style, label.rect, Align::Right)
    }

    fn panel_text(
        &mut self,
        info: &Info,
        name: &str,
        data: &dyn DataSource,
        theme: &Theme,
    ) -> Result<(), String> {
        let frame = self.frame;
        let em = self.tracking;
        let text_cache = self
            .text
            .as_mut()
            .ok_or_else(|| self.catalog.text("error.font_init"))?;
        let labels = panel_labels(
            frame,
            info,
            name,
            data,
            &self.catalog,
            theme,
            |text, face, size| {
                let px = frame.font_size(size);
                text_cache.measure(
                    text,
                    face,
                    (px, f32::from(px)),
                    super::tracking_for(em, size, px),
                )
            },
        )?;
        for label in labels {
            self.label_aligned(&label.text, label.style, label.rect, info.align)?;
        }
        Ok(())
    }
}

struct PanelLabel {
    text: String,
    style: (Face, f32, Rgba),
    rect: Rect,
}

fn generated_label(
    frame: Frame,
    rect: Rect,
    text: String,
    theme: &Theme,
    mut measure: impl FnMut(&str, Face, f32) -> Result<u32, String>,
) -> Result<PanelLabel, String> {
    let (face, size) = (Face::Semibold, 128.);
    let width = rect.width().saturating_sub(frame.px(24.) as u32);
    let natural = measure(&text, face, size)?.max(1);
    let mut size = (size * (width as f32 / natural as f32).min(1.))
        .floor()
        .max(12.);
    // Glyph hinting is not linear in size, so confirm the estimate; a label
    // that overflows would be ellipsized by the text cache.
    while size > 12. && measure(&text, face, size)? > width {
        size -= 1.;
    }
    Ok(PanelLabel {
        text,
        style: (face, size, theme.surface_elevated),
        rect: Rect::new(
            rect.x() + frame.px(12.),
            rect.y() + frame.px(22.),
            width,
            frame.px(size * 1.25) as u32,
        ),
    })
}

/// An app's line under its name: what it says it holds, else its subtitle.
fn app_line(app: &crate::apps::Row) -> String {
    if app.summary.is_empty() {
        app.subtitle.clone()
    } else {
        app.summary.clone()
    }
}

/// Manufacturer and year as the definitions give them, without icon glyphs
/// or the "System" placeholder.
fn maker(data: &dyn DataSource, name: &str) -> Vec<String> {
    let Some((maker, year)) = data.manufacturer(name) else {
        return Vec::new();
    };
    let mut parts: Vec<String> = Vec::new();
    for (index, part) in [maker, year].into_iter().enumerate() {
        // ES definitions embed private-use icon glyphs and put the
        // category "System" where real manufacturer/year data is absent.
        let part = part
            .chars()
            .filter(|c| {
                !matches!(*c,
                '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}')
            })
            .collect::<String>()
            .trim()
            .to_owned();
        if !part.is_empty()
            && !part.eq_ignore_ascii_case("system")
            && !(index == 1 && part == "0000")
            && !parts.iter().any(|p| p.eq_ignore_ascii_case(&part))
        {
            parts.push(part);
        }
    }
    parts
}

/// Text, style, line height and the space above it.
type Block = (String, (Face, f32, Rgba), f32, f32);
/// The system's name and details in `info`'s box, wrapped, never cut.
fn panel_labels(
    frame: Frame,
    info: &Info,
    name: &str,
    data: &dyn DataSource,
    catalog: &I18n,
    theme: &Theme,
    mut measure: impl FnMut(&str, Face, f32) -> Result<u32, String>,
) -> Result<Vec<PanelLabel>, String> {
    let rect = pixels(info.rect, frame.width, frame.height);
    let (title, meta) = (info.title * 480., info.meta * 480.);
    let games = system_count(name, data);
    let count = |key, n: usize| catalog.plural(key, n as f64, &[("count", &n.to_string())]);
    // The Modules row is the launcher's own: "ArcherOS · Modules".
    let maker = if name == crate::modules::SYSTEM {
        vec!["ArcherOS".to_owned(), catalog.text("settings.modules")]
    } else {
        maker(data, name)
    };
    let title_text = system_title(name, data, catalog);
    let title_block = (
        title_text,
        (Face::Bold, title, theme.text),
        title * 27. / 22.,
    );
    let muted = |face| (face, meta, theme.muted);
    // Top to bottom: text, style, line height, space above.
    let blocks: Vec<Block> = if info.inline {
        let mut details = vec![if name == crate::moonlight::SYSTEM {
            catalog.text("moonlight.description")
        } else if name == crate::modules::SYSTEM {
            count("modules.listed_panel", games)
        } else if let Some(app) = data.apps().iter().find(|a| a.key == name) {
            app_line(app)
        } else if data.is_tools(name) {
            count("tools.count", games)
        } else {
            count("games.count", games)
        }];
        details.extend(maker);
        vec![
            (title_block.0, title_block.1, title * 1.25, 0.),
            (
                details.join(" · "),
                muted(Face::Regular),
                meta * 1.45,
                meta * 0.4,
            ),
        ]
    } else {
        let stats = if name == crate::moonlight::SYSTEM {
            catalog.text("moonlight.description")
        } else if name == crate::modules::SYSTEM {
            count("modules.listed_panel", games)
        } else if let Some(app) = data.apps().iter().find(|a| a.key == name) {
            app_line(app)
        } else if name.starts_with('@') {
            count("games.count", games)
        } else if data.is_tools(name) {
            count("tools.count", games)
        } else {
            catalog.format(
                "panel.stats",
                &[
                    ("games", &count("games.count", games)),
                    (
                        "favorites",
                        &count("favorites.count", data.favorite_count(name)),
                    ),
                ],
            )
        };
        let maker = maker.join(" · ").to_uppercase();
        let mut blocks = Vec::new();
        if !maker.is_empty() {
            blocks.push((maker, muted(Face::Regular), meta * 1.5, 0.));
        }
        blocks.push((title_block.0, title_block.1, title_block.2, 0.));
        blocks.push((stats, muted(Face::Mono), meta * 16. / 12., meta / 3.));
        blocks
    };
    let width = rect.width();
    let mut laid = Vec::new();
    for (text, style, step, above) in blocks {
        let lines = wrap(&text, width, |s| measure(s, style.0, style.1))?;
        laid.push((lines, style, frame.px(step), frame.px(above)));
    }
    let mut labels = Vec::new();
    let mut place = |lines: Vec<String>, style, step: i32, y: i32| {
        for (n, line) in lines.into_iter().enumerate() {
            labels.push(PanelLabel {
                text: line,
                style,
                rect: Rect::new(rect.x(), y + n as i32 * step, width, step as u32),
            });
        }
    };
    if info.bottom {
        let mut bottom = rect.bottom();
        for (lines, style, step, above) in laid.into_iter().rev() {
            bottom -= step * lines.len() as i32;
            place(lines, style, step, bottom);
            bottom -= above;
        }
    } else {
        let mut top = rect.y();
        for (lines, style, step, above) in laid {
            top += above;
            let height = step * lines.len() as i32;
            place(lines, style, step, top);
            top += height;
        }
    }
    Ok(labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_shows_only_known_manufacturer_and_year_without_icon_placeholders() {
        struct Metadata<'a>(&'a str, &'a str);
        impl DataSource for Metadata<'_> {
            fn systems(&self) -> &[archr_index::cache::SystemEntry] {
                &[]
            }
            fn games(&self, _: &str) -> &[archr_index::Game] {
                &[]
            }
            fn origin(&self, _: &str, _: usize) -> Option<(String, usize)> {
                None
            }
            fn cores(&self, _: &str) -> Vec<(String, String)> {
                vec![]
            }
            fn current_core(&self, _: &str, _: usize) -> Option<(String, String)> {
                None
            }
            fn manufacturer(&self, _: &str) -> Option<(&str, &str)> {
                Some((self.0, self.1))
            }
        }
        let theme = Theme::builtin();
        let frame = Frame::new(640, 480);
        for (maker, year, expected) in [
            ("\u{f013} System", "System", ""),
            ("", "", ""),
            ("  ", "  ", ""),
            ("Nintendo", "", "NINTENDO"),
            ("", "1983", "1983"),
            (" Nintendo ", " 1983 ", "NINTENDO · 1983"),
            ("\u{f013} Nintendo", "1983", "NINTENDO · 1983"),
            ("Nintendo", "0000", "NINTENDO"),
            ("Nintendo", "Nintendo", "NINTENDO"),
            ("System", "1983", "1983"),
        ] {
            let info = crate::layout::View::lista(&theme).systems.info.unwrap();
            let labels = panel_labels(
                frame,
                &info,
                "music",
                &Metadata(maker, year),
                &I18n::default(),
                &theme,
                |text, _, _| Ok(text.chars().count() as u32 * 5),
            )
            .unwrap();
            let meta = labels
                .iter()
                .filter(|label| label.style.0 == Face::Regular)
                .map(|label| label.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            assert_eq!(meta, expected, "maker={maker:?}, year={year:?}");
        }
    }

    #[test]
    fn lookup_prefers_user_then_theme_and_own_name_before_alias() {
        let user = Path::new("/u");
        let theme = Path::new("/t");
        let found = candidates(&[user, theme], "sfc", &[]);
        assert_eq!(found.first().unwrap(), Path::new("/u/sfc.png"));
        assert_eq!(found[3], Path::new("/u/snes.png"));
        assert_eq!(found[6], Path::new("/t/sfc.png"));
        assert_eq!(found.last().unwrap(), Path::new("/t/snes.webp"));
        assert_eq!(candidates(&[user], "nes", &[]).len(), 3);
        // Device ROM folders show their console's picture.
        for (folder, console) in [
            ("coleco", "colecovision"),
            ("sgfx", "supergrafx"),
            ("megadrive", "genesis"),
            ("segacd", "megacd"),
            ("sfc", "snes"),
            ("famicom", "nes"),
            ("pcenginecd", "pcengine"),
            ("tg16cd", "tg16"),
            ("gbah", "gba"),
            ("gbch", "gbc"),
            ("gbh", "gb"),
            ("snesh", "snes"),
            ("nesh", "nes"),
            ("genh", "genesis"),
            ("megadrive-japan", "genesis"),
        ] {
            assert_eq!(lookup(IMAGE_ALIASES, folder), Some(console), "{folder}");
        }
    }

    #[test]
    fn artwork_resolves_candidates_only_after_request_and_caches_misses() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let ui = Ui::new(640, 480, true).unwrap();
        let creator = ui.canvas.texture_creator();
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user");
        let theme = root.path().join("theme");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&theme).unwrap();
        let mut art = SystemArt::new(
            &creator,
            root.path().join("cache"),
            vec![user.clone(), theme.clone()],
            (2, 2),
            false,
        );
        art.want(&["sfc", "@favorites"]);
        // Files appear after want(): only the worker may resolve them.
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]))
            .save(user.join("snes.png"))
            .unwrap();
        image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 255, 0, 255]))
            .save(theme.join("sfc.png"))
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            art.tick();
            if art.covers.get(&user.join("sfc.png")).is_some() {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "artwork never loaded");
            std::thread::yield_now();
        }
        assert_eq!(
            art.covers.get(&user.join("sfc.png")).unwrap().query().width,
            2,
            "user alias takes precedence over theme's own image"
        );
        // A miss is retained, not probed again on every frame.
        art.want(&["missing"]);
        while !art.tick() {
            assert!(std::time::Instant::now() < deadline, "miss never returned");
            std::thread::yield_now();
        }
        image::RgbaImage::new(1, 1)
            .save(user.join("missing.png"))
            .unwrap();
        for _ in 0..100 {
            art.tick();
            assert!(art.covers.get(&user.join("missing.png")).is_none());
            std::thread::yield_now();
        }
    }

    #[test]
    fn artwork_invalidates_when_theme_or_configuration_changes() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let (creator, ttf);
        let mut ui = Ui::new(640, 480, true).unwrap();
        creator = ui.canvas.texture_creator();
        ttf = sdl2::ttf::init().unwrap();
        let root = tempfile::tempdir().unwrap();
        let theme = Theme::builtin();
        ui.configure(&ttf, &creator, &theme, Some(root.path()))
            .unwrap();
        ui.ensure_art();
        ui.art.as_mut().unwrap().want(&["nes"]);
        ui.theme_dir = Some(root.path().join("new-theme"));
        ui.ensure_art();
        let art = ui.art.as_ref().unwrap();
        assert_eq!(art.dirs[1], root.path().join("new-theme/systems"));
        assert!(art.wanted.is_empty(), "old requests must be discarded");
        ui.art.as_mut().unwrap().want(&["nes"]);
        ui.configure(&ttf, &creator, &theme, Some(root.path()))
            .unwrap();
        assert!(
            ui.art.is_none(),
            "reconfiguration must discard textures and misses"
        );
        ui.ensure_art();
        assert!(ui.art.as_ref().unwrap().wanted.is_empty());
    }

    #[test]
    fn short_names_use_table_then_uppercase() {
        assert_eq!(short_name("psx"), "PS1");
        assert_eq!(short_name("megadrive"), "MD");
        assert_eq!(short_name("snes"), "SNES");
    }

    #[test]
    fn alias_tables_have_sorted_unique_keys() {
        for table in [IMAGE_ALIASES, SHORT_NAMES] {
            assert!(table.windows(2).all(|w| w[0].0 < w[1].0));
        }
    }

    #[test]
    fn watermark_shrinks_until_its_measured_width_fits() {
        let theme = Theme::builtin();
        let frame = Frame::new(640, 480);
        let rect = Rect::new(374, 50, 250, 374);
        // Rounded per-glyph advances make width non-linear in size.
        let advance =
            |text: &str, size: f32| text.chars().count() as u32 * (size * 0.703).ceil() as u32;
        for name in ["n64", "gba", "psx", "snes", "megadrive"] {
            let label = generated_label(frame, rect, short_name(name), &theme, |text, _, size| {
                Ok(advance(text, size))
            })
            .unwrap();
            assert!(
                advance(&label.text, label.style.1) <= label.rect.width(),
                "{name}"
            );
        }
    }

    #[test]
    fn wrap_preserves_long_system_names_manufacturers_and_counts() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        let ttf = sdl2::ttf::init().unwrap();
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default/fonts");
        for (text, face, size) in [
            ("Super Nintendo Entertainment System", "Inter-SemiBold", 22),
            (
                "International Business Machines · 1981",
                "Inter-Regular",
                12,
            ),
            (
                "18446744073709551615 jogos · 18446744073709551615 favoritos",
                "JetBrainsMono-Regular",
                12,
            ),
        ] {
            let font = crate::text::production_font(&ttf, &fonts.join(format!("{face}.ttf")), size);
            let lines = wrap(text, 218, |s| Ok(font.size_of(s).unwrap().0)).unwrap();
            assert_eq!(lines.join(" "), text);
            assert!(lines
                .iter()
                .all(|line| font.size_of(line).unwrap().0 <= 218));
        }
        let word = "SistemaSemEspaços日本語";
        let lines = wrap(word, 30, |s| Ok(s.chars().count() as u32 * 10)).unwrap();
        assert_eq!(lines.concat(), word);
        assert!(lines.iter().all(|line| line.chars().count() <= 3));
    }

    #[test]
    fn wrap_breaks_at_words_without_losing_overflow() {
        let width = |s: &str| Ok(s.len() as u32 * 10);
        assert_eq!(
            wrap("Super Nintendo", 200, width).unwrap(),
            ["Super Nintendo"]
        );
        assert_eq!(
            wrap("Sega Mega Drive", 100, width).unwrap(),
            ["Sega Mega", "Drive"]
        );
        assert_eq!(
            wrap("a bb ccc dddd eeeee", 30, width).unwrap(),
            ["a", "bb", "ccc", "ddd", "d", "eee", "ee"]
        );
        assert!(wrap("", 100, width).unwrap().is_empty());
    }
}
