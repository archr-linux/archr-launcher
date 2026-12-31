//! Bounded text textures, lazily loaded font faces, and measured ellipsis.
// CJK uses a lazy, embedded OFL subset only for glyphs absent from the theme
// face. Covered text keeps its original shaping, hinting and rasterization.
pub use crate::style::{Align, Hinting};
use crate::{
    badges::{self, BadgeKey},
    icons::{self, Glyph},
    startup::StartupTrace,
    startup_phase,
    theme::Rgba,
};
use sdl2::{
    pixels::Color,
    rect::Rect,
    render::{BlendMode, Canvas, ScaleMode, Texture, TextureCreator},
    rwops::RWops,
    surface::Surface,
    ttf::{Font, FontStyle, Sdl2TtfContext},
    video::{Window, WindowContext},
};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
};

/// Text crispness on 1:1 low-DPI panels (R36S, 640x480).
///
/// The bundled Inter and JetBrains Mono carry ttfautohint bytecode that, under
/// FreeType's v40 interpreter, only hints the y axis: vertical stems keep their
/// fractional x and always land as one solid plus one grey column. Every face
/// is therefore loaded with `fpgm`/`prep` renamed and
/// `maxp.maxSizeOfInstructions` zeroed in memory, so FreeType treats it as
/// unhinted and uses its own autohinter. With `TTF_HINTING_MONO` that hinter
/// snaps stems in both axes; SDL_ttf still renders blended, anti-aliased
/// coverage. Files on disk are untouched. Approved on device against Normal,
/// Light, None, the v35 interpreter, gamma boosts and Inter Medium.
fn force_autohint(bytes: &mut [u8]) {
    let be16 = |b: &[u8], at: usize| b.get(at..at + 2).map(|v| u16::from_be_bytes([v[0], v[1]]));
    let be32 = |b: &[u8], at: usize| {
        b.get(at..at + 4)
            .map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]]))
    };
    // Plain TrueType only. CFF (OTTO) has no bytecode and a 6-byte maxp;
    // collections and WOFF have other headers. Leave all of those untouched.
    if !matches!(bytes.get(..4), Some(&[0, 1, 0, 0] | b"true")) {
        return;
    }
    let Some(tables) = be16(bytes, 4) else { return };
    let records = (0..usize::from(tables)).map(|i| 12 + 16 * i);
    let maxp = records.clone().find_map(|record| {
        let (offset, length) = (be32(bytes, record + 8)?, be32(bytes, record + 12)?);
        (bytes.get(record..record + 4)? == b"maxp").then_some((offset as usize, length))
    });
    let Some((maxp, length)) = maxp else { return };
    if length < 32 || be32(bytes, maxp) != Some(0x0001_0000) || bytes.len() < maxp + 28 {
        return;
    }
    bytes[maxp + 26..maxp + 28].fill(0);
    for record in records {
        if let Some(tag) = bytes.get_mut(record..record + 4) {
            if tag == b"fpgm" || tag == b"prep" {
                tag[0] = b'_';
            }
        }
    }
}

/// Test reference face, loaded exactly as `Fonts` loads it: patched + mono.
/// The bytes are leaked; tests only.
#[cfg(test)]
pub(crate) fn production_font<'a>(
    ttf: &'a Sdl2TtfContext,
    path: &Path,
    size: u16,
) -> Font<'a, 'static> {
    let mut bytes = std::fs::read(path).unwrap();
    force_autohint(&mut bytes);
    let bytes: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    let mut font = ttf
        .load_font_from_rwops(RWops::from_bytes(bytes).unwrap(), size)
        .unwrap();
    font.set_hinting(sdl2::ttf::Hinting::Mono);
    font
}

impl Hinting {
    fn sdl(self) -> sdl2::ttf::Hinting {
        match self {
            Self::Mono => sdl2::ttf::Hinting::Mono,
            Self::Light => sdl2::ttf::Hinting::Light,
            Self::None => sdl2::ttf::Hinting::None,
        }
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Face {
    Regular,
    Semibold,
    Mono,
    MonoMedium,
    /// The launcher's own regular font, for text a theme font cannot fit.
    Fallback,
    /// The theme's `font_bold`, else its semibold face made bold.
    Bold,
    /// A font file a free screen names (`Fonts::extra`), else the regular face.
    File(u8),
}
impl Face {
    /// Its list in `FacePaths` (a file falls back to the regular face's).
    fn slot(self) -> usize {
        match self {
            Self::Regular | Self::File(_) => 0,
            Self::Semibold => 1,
            Self::Mono => 2,
            Self::MonoMedium => 3,
            Self::Fallback => 4,
            Self::Bold => 5,
        }
    }
}
/// One list of font files per `Face`, in its order.
pub type FacePaths = [Vec<PathBuf>; 6];
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    pub face: Face,
    pub size: u16,
    pub color: Rgba,
    /// Space added between letters (negative: taken), in 1/64 pixel.
    pub tracking: i16,
}
impl Style {
    /// The tracking in pixels.
    fn track(self) -> f32 {
        f32::from(self.tracking) / 64.
    }
}
struct Entry<'a> {
    source: String,
    width: u32,
    style: Style,
    texture: Texture<'a>,
    /// When it was last drawn (`Entries::clock`): the oldest goes first.
    used: u64,
}
impl Entry<'_> {
    /// What it holds: its texture's pixels and its text.
    fn bytes(&self) -> usize {
        let q = self.texture.query();
        q.width as usize * q.height as usize * 4 + self.source.len()
    }
}
/// The drawn texts kept, found by a hash of what makes one (its text,
/// style and width) with no copy of the text: a frame draws a few dozen,
/// and a linear search with a string compare and a shift of the queue on
/// every hit was a twentieth of the frame.
#[derive(Default)]
struct Entries<'a> {
    kept: Vec<Entry<'a>>,
    at: HashMap<u64, usize>,
    clock: u64,
    /// The kept entries' bytes (`Entry::bytes`), held under `TEXTS_BYTES`.
    bytes: usize,
}
/// Texts kept, and their textures' bytes at most: the oldest go first.
const TEXTS_KEPT: usize = 128;
const TEXTS_BYTES: usize = 12 << 20;
impl<'a> Entries<'a> {
    fn key(source: &str, style: Style, width: u32) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        source.hash(&mut h);
        style.hash(&mut h);
        width.hash(&mut h);
        h.finish()
    }
    fn find(&mut self, source: &str, style: Style, width: u32) -> Option<&mut Entry<'a>> {
        let at = *self.at.get(&Self::key(source, style, width))?;
        self.clock += 1;
        let entry = &mut self.kept[at];
        if entry.source != source || entry.style != style || entry.width != width {
            return None;
        }
        entry.used = self.clock;
        Some(entry)
    }
    fn insert(&mut self, mut entry: Entry<'a>) -> &mut Entry<'a> {
        self.clock += 1;
        entry.used = self.clock;
        let key = Self::key(&entry.source, entry.style, entry.width);
        if let Some(&at) = self.at.get(&key) {
            self.remove(at);
        }
        let size = entry.bytes();
        while !self.kept.is_empty()
            && (self.kept.len() >= TEXTS_KEPT || self.bytes + size > TEXTS_BYTES)
        {
            let oldest = (0..self.kept.len())
                .min_by_key(|&n| self.kept[n].used)
                .expect("not empty");
            self.remove(oldest);
        }
        self.bytes += size;
        self.kept.push(entry);
        let at = self.kept.len() - 1;
        self.at.insert(key, at);
        &mut self.kept[at]
    }
    fn remove(&mut self, n: usize) {
        let gone = &self.kept[n];
        self.at
            .remove(&Self::key(&gone.source, gone.style, gone.width));
        self.bytes = self.bytes.saturating_sub(gone.bytes());
        self.kept.swap_remove(n);
        if let Some(moved) = self.kept.get(n) {
            let key = Self::key(&moved.source, moved.style, moved.width);
            self.at.insert(key, n);
        }
    }
    #[cfg(test)]
    fn len(&self) -> usize {
        self.kept.len()
    }
    fn clear(&mut self) {
        self.kept.clear();
        self.at.clear();
        self.bytes = 0;
    }
    fn retain(&mut self, keep: impl Fn(&Entry<'a>) -> bool) {
        self.kept.retain(|e| keep(e));
        self.bytes = self.kept.iter().map(Entry::bytes).sum();
        self.at.clear();
        for (n, e) in self.kept.iter().enumerate() {
            self.at.insert(Self::key(&e.source, e.style, e.width), n);
        }
    }
}
struct FontFace<'font> {
    path: PathBuf,
    font: Font<'font, 'static>,
    // Declared after font: the RWops/font is destroyed before its backing bytes.
    _bytes: Box<[u8]>,
    size: u16,
    style: FontStyle,
    synthesize_bold: bool,
}

/// Widths kept before the measurements start over (some 100 KiB).
const MEASURED: usize = 4096;

struct Fonts<'font> {
    startup: StartupTrace,
    ttf: &'font Sdl2TtfContext,
    paths: FacePaths,
    /// Font files of a free screen, for `Face::File`.
    extra: Vec<PathBuf>,
    fonts: Vec<FontFace<'font>>,
    resolved: HashMap<Face, usize>,
    /// Widths already measured, per face, size and tracking, then text: a
    /// lookup takes no allocation. Wrapping a long text measures many
    /// prefixes, so it holds up to `MEASURED` of them, then starts over.
    measurements: HashMap<(Face, u32, i16), HashMap<String, u32>>,
    /// The unrounded size a face was last measured at for each pixel size,
    /// so that fitting a laid line to its box measures it the same way.
    exact_of: HashMap<(Face, u16), f32>,
    measured: usize,
    /// The theme's `font_hinting`; mono unless it says (see force_autohint).
    hinting: Hinting,
    cjk: Option<(u16, Font<'font, 'static>)>,
    /// Icons a theme writes in its text (FontAwesome's, as ES-DE draws its
    /// game count), loaded on the first one.
    icons: Option<(u16, Font<'font, 'static>)>,
}
impl<'font> Fonts<'font> {
    fn new(ttf: &'font Sdl2TtfContext, paths: FacePaths) -> Self {
        Self {
            startup: StartupTrace::default(),
            ttf,
            paths,
            extra: Vec::new(),
            fonts: Vec::new(),
            resolved: HashMap::new(),
            measurements: HashMap::new(),
            exact_of: HashMap::new(),
            measured: 0,
            hinting: Hinting::Mono,
            cjk: None,
            icons: None,
        }
    }
    /// Every face, loaded and to load, hinted `hinting`; widths measured
    /// under another one are forgotten.
    fn set_hinting(&mut self, hinting: Hinting) {
        self.hinting = hinting;
        for loaded in &mut self.fonts {
            loaded.font.set_hinting(hinting.sdl());
        }
        if let Some((_, font)) = &mut self.cjk {
            font.set_hinting(hinting.sdl());
        }
        self.measurements.clear();
        self.measured = 0;
    }
    fn measure(
        &mut self,
        text: &str,
        (face, size, exact): (Face, u16, f32),
        tracking: i16,
    ) -> Result<u32, String> {
        let source = bounded_source(text);
        self.exact_of.insert((face, size), exact);
        let key = (face, exact.to_bits(), tracking);
        if let Some(width) = self
            .measurements
            .get(&key)
            .and_then(|known| known.get(source))
        {
            return Ok(*width);
        }
        let text = sanitize(source);
        let width = self.width(&text, (face, size, exact), f32::from(tracking) / 64.)?;
        startup_phase!(
            self.startup,
            "text measurement [face={face:?}; size={size}px]"
        );
        if self.measured >= MEASURED {
            self.measurements.clear();
            self.measured = 0;
        }
        self.measured += 1;
        self.measurements
            .entry(key)
            .or_default()
            .insert(source.to_owned(), width);
        Ok(width)
    }
    /// Kept in the executable so every installed theme has the same fallback;
    /// no open, allocation or FreeType face until an uncovered glyph is seen.
    fn cjk_font(&mut self, face: Face, size: u16) -> Result<&Font<'font, 'static>, String> {
        if self.cjk.is_none() {
            let bytes = include_bytes!("../../../fonts/cjk/ArchR-UI-SC.otf");
            let mut font = self
                .ttf
                .load_font_from_rwops(RWops::from_bytes(bytes)?, size)?;
            font.set_hinting(self.hinting.sdl());
            self.cjk = Some((size, font));
        }
        let (loaded_size, font) = self.cjk.as_mut().expect("loaded CJK face");
        if *loaded_size != size {
            // SAFETY: exclusively owned live font, as with the primary faces.
            if unsafe { sdl2::sys::ttf::TTF_SetFontSize(font.raw(), i32::from(size)) } != 0 {
                return Err(sdl2::get_error());
            }
            *loaded_size = size;
        }
        let style = if matches!(face, Face::Semibold | Face::MonoMedium | Face::Bold) {
            FontStyle::BOLD
        } else {
            FontStyle::NORMAL
        };
        if font.get_style() != style {
            font.set_style(style);
        }
        Ok(font)
    }

    /// Keep adjacent glyphs on the same face together (Latin kerning survives
    /// next to Chinese). Unsupported characters outside the subset keep the
    /// primary font's missing-glyph behavior; this is an interface subset,
    /// not a full font for arbitrary Chinese game titles or user input.
    fn runs<'a>(
        &mut self,
        text: &'a str,
        face: Face,
        size: u16,
    ) -> Result<Vec<(u8, &'a str)>, String> {
        let primary = self.font(face, size)?;
        // 0: the face itself; 1: the CJK fallback; 2: the icons.
        let mut glyphs: Vec<(usize, char, u8)> = text
            .char_indices()
            .map(|(at, ch)| (at, ch, u8::from(primary.find_glyph(ch).is_none())))
            .collect();
        if glyphs
            .iter()
            .any(|(_, ch, missing)| *missing == 1 && is_icon(*ch))
        {
            let icons = self.icon_font(size)?;
            for (_, ch, missing) in &mut glyphs {
                if *missing == 1 && is_icon(*ch) && icons.find_glyph(*ch).is_some() {
                    *missing = 2;
                }
            }
        }
        if glyphs.iter().any(|(_, _, missing)| *missing == 1) {
            let fallback = self.cjk_font(face, size)?;
            for (_, ch, missing) in &mut glyphs {
                if *missing == 1 && fallback.find_glyph(*ch).is_none() {
                    *missing = 0;
                }
            }
        }
        let mut runs = Vec::new();
        let mut start = 0;
        let mut fallback = glyphs.first().map_or(0, |g| g.2);
        for (at, _, next) in glyphs {
            if next != fallback {
                runs.push((fallback, &text[start..at]));
                start = at;
                fallback = next;
            }
        }
        if start < text.len() {
            runs.push((fallback, &text[start..]));
        }
        Ok(runs)
    }

    /// FontAwesome 4.7 (SIL OFL 1.1, fonts/LICENSE-FontAwesome), as ES-DE
    /// ships it: the icons themes write in their text.
    fn icon_font(&mut self, size: u16) -> Result<&Font<'font, 'static>, String> {
        if self.icons.is_none() {
            let bytes = include_bytes!("../../../fonts/fontawesome-webfont.ttf");
            let mut font = self
                .ttf
                .load_font_from_rwops(RWops::from_bytes(bytes)?, size)?;
            font.set_hinting(self.hinting.sdl());
            self.icons = Some((size, font));
        }
        let (loaded, font) = self.icons.as_mut().expect("loaded icon face");
        if *loaded != size {
            // SAFETY: exclusively owned live font, as with the primary faces.
            if unsafe { sdl2::sys::ttf::TTF_SetFontSize(font.raw(), i32::from(size)) } != 0 {
                return Err(sdl2::get_error());
            }
            *loaded = size;
        }
        Ok(font)
    }

    fn run_font(
        &mut self,
        fallback: u8,
        face: Face,
        size: u16,
    ) -> Result<&Font<'font, 'static>, String> {
        match fallback {
            1 => self.cjk_font(face, size),
            2 => self.icon_font(size),
            _ => self.font(face, size),
        }
    }

    /// `exact`: the size before it is rounded to whole pixels, which
    /// ES-DE lays text out at (light hinting).
    fn width(
        &mut self,
        text: &str,
        (face, size, exact): (Face, u16, f32),
        track: f32,
    ) -> Result<u32, String> {
        let mut width = 0;
        // Light hinting is ES-DE's: its widths are each glyph's advance,
        // whole pixels, added up (wrapping and "…" then fall where ES-DE's
        // do); else SDL_ttf's measure of the run.
        let glyphs = self.hinting == Hinting::Light;
        for (fallback, run) in self.runs(text, face, size)? {
            // The font's own advances (unhinted, no kerning) at this size,
            // each rounded to a pixel: what ES-DE's shaping adds up.
            let advances: Option<i32> = if glyphs && fallback == 0 {
                self.font(face, size)?;
                self.resolved
                    .get(&face)
                    .and_then(|i| self.fonts.get(*i))
                    .and_then(|loaded| ttf_parser::Face::parse(&loaded._bytes, 0).ok())
                    .and_then(|parsed| {
                        let em = f32::from(parsed.units_per_em().max(1));
                        run.chars()
                            .map(|c| {
                                let id = parsed.glyph_index(c)?;
                                let units = parsed.glyph_hor_advance(id)?;
                                Some((f32::from(units) * exact / em).round() as i32)
                            })
                            .sum()
                    })
            } else {
                None
            };
            let font = self.run_font(fallback, face, size)?;
            width += match advances {
                Some(a) => a.max(0) as u32,
                None => font.size_of(run).map_err(|e| e.to_string())?.0,
            };
        }
        let gaps = text.chars().count().saturating_sub(1) as f32;
        Ok((width as f32 + gaps * track).round().max(0.) as u32)
    }

    fn fitted(&mut self, text: &str, style: Style, limit: u32) -> Result<String, String> {
        let exact = self
            .exact_of
            .get(&(style.face, style.size))
            .copied()
            .unwrap_or(f32::from(style.size));
        fit_measured(text, limit, |s| {
            self.width(s, (style.face, style.size, exact), style.track())
        })
    }

    fn rasterize(
        &mut self,
        text: &str,
        style: Style,
        smooth: bool,
    ) -> Result<Surface<'static>, String> {
        let runs = self.runs(text, style.face, style.size)?;
        if let [(0, run)] = runs.as_slice() {
            return rasterize(self.font(style.face, style.size)?, run, style, smooth);
        }
        use sdl2::pixels::PixelFormatEnum;
        // Use the theme's line box even for an all-Chinese label. Noto's
        // larger typographic ascender/descent is mostly blank space: centring
        // it would shift every adjacent Latin label to a different baseline.
        let primary = self.font(style.face, style.size)?;
        let baseline = primary.ascent();
        let (mut top, mut bottom) = (0, primary.height());
        let (mut advance, mut letters, mut right) = (0, 0, 0);
        let mut surfaces = Vec::new();
        for (fallback, run) in runs {
            let font = self.run_font(fallback, style.face, style.size)?;
            let x = advance as i32 + (letters as f32 * style.track()).round() as i32;
            let surface = rasterize(font, run, style, smooth)?
                .convert_format(PixelFormatEnum::ARGB8888)
                .map_err(|e| e.to_string())?;
            let y = baseline - font.ascent();
            // Only actual ink may extend the line box, never a fallback's
            // blank padding. This also protects unusual custom theme fonts.
            if let Some((first, last)) = ink_rows(&surface) {
                top = top.min(y + first);
                bottom = bottom.max(y + last);
            }
            right = right.max(x + surface.width() as i32);
            surfaces.push((x, y, surface));
            advance += font.size_of(run).map_err(|e| e.to_string())?.0;
            letters += run.chars().count();
        }
        let width = self
            .width(
                text,
                (style.face, style.size, f32::from(style.size)),
                style.track(),
            )?
            .max(right.max(1) as u32);
        let mut out = Surface::new(
            width,
            (bottom - top).max(1) as u32,
            PixelFormatEnum::ARGB8888,
        )?;
        let ink = color(style.color);
        out.fill_rect(None, Color::RGBA(ink.r, ink.g, ink.b, 0))?;
        // Merge coverage instead of alpha-blitting colour onto transparent
        // black, which would darken the anti-aliased edges a second time.
        let pitch = out.pitch() as usize;
        let height = out.height() as usize;
        out.with_lock_mut(|dst| {
            for (x, y, surface) in &surfaces {
                let gp = surface.pitch() as usize;
                surface.with_lock(|src| {
                    for row in 0..surface.height() as usize {
                        let dy = row as i32 + y - top;
                        if dy < 0 || dy >= height as i32 {
                            continue;
                        }
                        for col in 0..surface.width() as usize {
                            let dx = *x + col as i32;
                            if dx < 0 || dx >= width as i32 {
                                continue;
                            }
                            let at = row * gp + col * 4;
                            let cover =
                                u32::from_ne_bytes(src[at..at + 4].try_into().unwrap()) >> 24;
                            let at = dy as usize * pitch + dx as usize * 4;
                            let under = u32::from_ne_bytes(dst[at..at + 4].try_into().unwrap());
                            let alpha = cover + (under >> 24) * (255 - cover) / 255;
                            dst[at..at + 4].copy_from_slice(
                                &((alpha << 24) | (under & 0x00ff_ffff)).to_ne_bytes(),
                            );
                        }
                    }
                });
            }
        });
        Ok(out)
    }

    fn font(&mut self, face: Face, size: u16) -> Result<&Font<'font, 'static>, String> {
        let key = face;
        if !self.resolved.contains_key(&key) {
            let own = match face {
                Face::File(n) => self.extra.get(usize::from(n)).cloned(),
                _ => None,
            };
            for path in own.iter().chain(&self.paths[face.slot()]) {
                let path = path.canonicalize().unwrap_or_else(|_| path.clone());
                if let Some(index) = self.fonts.iter().position(|loaded| loaded.path == path) {
                    self.resolved.insert(key, index);
                    break;
                }
                let font = std::fs::read(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| {
                        let mut bytes = bytes.into_boxed_slice();
                        force_autohint(&mut bytes);
                        if bytes.len() > i32::MAX as usize {
                            return Err("Font exceeds SDL RWops size limit".into());
                        }
                        // SAFETY: the boxed allocation never moves or changes. FontFace
                        // owns it and drops font (including RWops) first. The static
                        // view stays private to that font, never escaping independently.
                        let view =
                            unsafe { std::slice::from_raw_parts(bytes.as_ptr(), bytes.len()) };
                        self.ttf
                            .load_font_from_rwops(RWops::from_bytes(view)?, size)
                            .map(|font| (font, bytes))
                    });
                startup_phase!(
                    self.startup,
                    "font file open [path={}; face={face:?}; size={size}px; ok={}]",
                    path.display(),
                    font.is_ok()
                );
                let Ok((mut font, bytes)) = font else {
                    continue;
                };
                font.set_hinting(self.hinting.sdl()); // see force_autohint
                                                      // Static Inter SemiBold reports legacy style Regular; inspect
                                                      // the family as well and never synthesize a shipped weight twice.
                let weight = format!(
                    "{} {}",
                    font.face_family_name().unwrap_or_default(),
                    font.face_style_name().unwrap_or_default()
                )
                .to_ascii_lowercase();
                let style = font.get_style();
                let synthesize_bold = !style.contains(FontStyle::BOLD)
                    && !["bold", "demi", "medium"]
                        .iter()
                        .any(|n| weight.contains(n));
                self.resolved.insert(key, self.fonts.len());
                self.fonts.push(FontFace {
                    path,
                    font,
                    _bytes: bytes,
                    size,
                    style,
                    synthesize_bold,
                });
                break;
            }
        }
        let index = *self.resolved.get(&key).ok_or("error.font")?;
        let loaded = &mut self.fonts[index];
        if loaded.size != size {
            // SAFETY: exclusively owned live handle, never accessed concurrently across the startup handover.
            if unsafe { sdl2::sys::ttf::TTF_SetFontSize(loaded.font.raw(), i32::from(size)) } != 0 {
                return Err(sdl2::get_error());
            }
            loaded.size = size;
        }
        let style = if loaded.synthesize_bold
            && matches!(face, Face::Semibold | Face::MonoMedium | Face::Bold)
        {
            loaded.style | FontStyle::BOLD
        } else {
            loaded.style
        };
        if loaded.font.get_style() != style {
            loaded.font.set_style(style);
        }
        Ok(&loaded.font)
    }
}

/// CPU-only startup assets. No renderer, texture, or shared font handle.
/// Constructed on one worker and consumed after joining it; TTF_Init/TTF_Quit
/// stay outside that scope, and no other thread may use SDL_ttf while it runs.
pub struct PreparedText<'font> {
    fonts: Fonts<'font>,
    entries: Vec<(String, u32, Style, Surface<'static>)>,
    icons: Vec<((Glyph, u32), Surface<'static>)>,
    icon_loader: icons::IconLoader,
    pub(crate) shadow: Option<Surface<'static>>,
    first_rasterization: StartupTrace,
}
// SAFETY: only exclusively owned memory-backed fonts/RWops and owned CPU
// surfaces cross threads. Their C APIs have no thread affinity. Nothing is
// borrowed from SDL video, and the context outlives the joined worker/assets.
unsafe impl Send for PreparedText<'_> {}

impl<'font> PreparedText<'font> {
    pub fn new(ttf: &'font Sdl2TtfContext, paths: FacePaths, trace: StartupTrace) -> Self {
        let mut fonts = Fonts::new(ttf, paths);
        fonts.startup = trace;
        Self {
            fonts,
            entries: Vec::new(),
            icons: Vec::new(),
            icon_loader: icons::IconLoader::new(None, Path::new(icons::DEFAULT_ICONS_DIR)),
            shadow: None,
            first_rasterization: trace,
        }
    }
    pub(crate) fn prepare_icons(
        &mut self,
        theme_dir: Option<&Path>,
        system_icons_dir: &Path,
        icons: impl IntoIterator<Item = (Glyph, u32)>,
    ) {
        self.icon_loader = icons::IconLoader::new(theme_dir, system_icons_dir);
        for (glyph, size) in icons {
            if self.icons.iter().any(|(key, _)| *key == (glyph, size)) {
                continue;
            }
            if let Some(surface) = self.icon_loader.render(glyph, size) {
                self.icons.push(((glyph, size), surface));
                startup_phase!(
                    self.fonts.startup,
                    "icon rasterization [glyph={glyph:?}; size={size}px]"
                );
            }
        }
    }
    /// Reads icon SVG sources now; rasterizing them later touches no files.
    pub(crate) fn preload_icons(&mut self, glyphs: &[Glyph]) {
        self.icon_loader.preload(glyphs);
    }
    pub(crate) fn label(&mut self, source: &str, style: Style, width: u32) -> Result<(), String> {
        let source = bounded_source(source);
        if self
            .entries
            .iter()
            .any(|(s, w, st, _)| s == source && *w == width && *st == style)
        {
            return Ok(());
        }
        let text = self.fonts.fitted(&sanitize(source), style, width)?;
        if text.is_empty() {
            return Ok(());
        }
        let surface = self.fonts.rasterize(&text, style, true)?;
        self.first_rasterization
            .phase_once("first text rasterization");
        self.entries
            .push((source.to_owned(), width, style, surface));
        Ok(())
    }
    pub(crate) fn measure(&mut self, text: &str, face: Face, size: u16) -> Result<u32, String> {
        self.fonts.measure(text, (face, size, f32::from(size)), 0)
    }
}

pub struct TextCache<'font, 'texture> {
    startup: StartupTrace,
    first_rasterization: StartupTrace,
    fonts: Fonts<'font>,
    creator: &'texture TextureCreator<WindowContext>,
    entries: Entries<'texture>,
    /// The renderer's widest texture, asked once (SDL builds a list of
    /// formats each time it is asked).
    max_texture: Option<u32>,
    badges: VecDeque<(BadgeKey, Texture<'texture>)>,
    icons: HashMap<(Glyph, u32), Texture<'texture>>,
    /// Modules' own icons, by source hash and size.
    svgs: HashMap<(u64, u32), Texture<'texture>>,
    pub(crate) icon_loader: icons::IconLoader,
    /// Anti-aliased glyphs (true), or hard-edged ones for pixel fonts.
    smooth: bool,
}
impl<'font, 'texture> TextCache<'font, 'texture> {
    pub fn from_prepared(
        creator: &'texture TextureCreator<WindowContext>,
        prepared: PreparedText<'font>,
    ) -> Result<Self, String> {
        let mut cache = Self {
            startup: prepared.fonts.startup,
            first_rasterization: prepared.first_rasterization,
            fonts: prepared.fonts,
            creator,
            entries: Entries::default(),
            max_texture: None,
            badges: VecDeque::with_capacity(16),
            icons: HashMap::new(),
            svgs: HashMap::new(),
            icon_loader: prepared.icon_loader,
            smooth: true,
        };
        for (source, width, style, surface) in prepared.entries {
            let texture = creator
                .create_texture_from_surface(surface)
                .map_err(|e| e.to_string())?;
            crate::blackbox::count(&texture);
            cache.entries.insert(Entry {
                source,
                style,
                width,
                texture,
                used: 0,
            });
        }
        for (key, surface) in prepared.icons {
            let mut texture = creator
                .create_texture_from_surface(surface)
                .map_err(|e| e.to_string())?;
            crate::blackbox::count(&texture);
            texture.set_blend_mode(BlendMode::Blend);
            texture.set_scale_mode(ScaleMode::Linear);
            cache.icons.insert(key, texture);
        }
        startup_phase!(cache.startup, "CPU surfaces upload");
        Ok(cache)
    }
    pub fn trace_startup(&mut self, trace: StartupTrace) {
        self.startup = trace;
        self.fonts.startup = trace;
        self.first_rasterization = trace;
    }
    /// Drawn texts kept.
    pub(crate) fn kept(&self) -> usize {
        self.entries.kept.len()
    }
    /// `text` took the place of what this face and size said before (a
    /// clock's minute, a song's time): the texts it no longer says go now,
    /// not when the cache fills with them.
    pub(crate) fn only(&mut self, text: &str, face: Face, size: u16) {
        let source = bounded_source(text);
        let old = |e: &Entry| e.style.face == face && e.style.size == size && e.source != source;
        if self.entries.kept.iter().any(old) {
            self.entries.retain(|e| !old(e));
        }
    }
    /// Their bytes.
    pub(crate) fn kept_bytes(&self) -> usize {
        self.entries.bytes
    }
    /// The badges', icons' and module icons' textures kept.
    pub(crate) fn pictures(&self) -> (usize, usize, usize) {
        (self.badges.len(), self.icons.len(), self.svgs.len())
    }
    fn font(&mut self, face: Face, size: u16) -> Result<&Font<'font, 'static>, String> {
        self.fonts.font(face, size)
    }
    /// Smooth or hard-edged glyphs from now on; cached text is redrawn.
    pub fn set_smoothing(&mut self, smooth: bool) {
        if self.smooth != smooth {
            self.smooth = smooth;
            self.entries.clear();
        }
    }
    /// The font files a free screen names (`Face::File`): texts drawn in
    /// other ones are made again.
    pub(crate) fn set_files(&mut self, files: &[PathBuf]) {
        if self.fonts.extra != files {
            self.fonts.extra = files.to_vec();
            self.fonts
                .resolved
                .retain(|face, _| !matches!(face, Face::File(_)));
            self.fonts
                .measurements
                .retain(|(face, ..), _| !matches!(face, Face::File(_)));
            self.entries
                .retain(|e| !matches!(e.style.face, Face::File(_)));
        }
    }
    /// How tall a line of `text` stands before its spacing: the font size,
    /// or under light hinting (ES-DE's) its tallest glyph's bitmap when
    /// taller, as ES-DE grows its line height for accents and descenders.
    pub(crate) fn line_px(
        &mut self,
        text: &str,
        face: Face,
        (size, exact): (u16, f32),
    ) -> Result<f32, String> {
        if self.fonts.hinting != Hinting::Light {
            return Ok(f32::from(size));
        }
        self.fonts.font(face, size)?;
        let fonts = &self.fonts;
        let tallest = fonts
            .resolved
            .get(&face)
            .and_then(|i| fonts.fonts.get(*i))
            .and_then(|loaded| ttf_parser::Face::parse(&loaded._bytes, 0).ok())
            .map(|parsed| {
                let k = exact / f32::from(parsed.units_per_em().max(1));
                // ES-DE takes each glyph's bitmap rows. A font with its own
                // hinting snaps the box to the nearest rows; an unhinted one
                // (autohinted) covers it, a row more for the smoothing
                // (measured on Akrobat and Gilroy at 640 and 1024).
                // (`force_autohint` renamed its fpgm to _pgm.)
                // Looked for one by one: the renamed tag breaks the
                // records' order a lookup relies on.
                let hinted = parsed.raw_face().table_records.into_iter().any(|r| {
                    r.tag == ttf_parser::Tag::from_bytes(b"fpgm")
                        || r.tag == ttf_parser::Tag::from_bytes(b"_pgm")
                });
                let rows = |id: ttf_parser::GlyphId| {
                    parsed.glyph_bounding_box(id).map_or(0, |b| {
                        let (top, bottom) = (f32::from(b.y_max) * k, f32::from(b.y_min) * k);
                        if hinted {
                            (top.round() - bottom.round()) as i32
                        } else {
                            (top.ceil() - bottom.floor()) as i32 + 1
                        }
                    })
                };
                // ES-DE counts the missing-glyph box ("\n") too.
                text.chars()
                    .filter_map(|c| parsed.glyph_index(c))
                    .chain(std::iter::once(ttf_parser::GlyphId(0)))
                    .map(rows)
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        Ok(exact.round().max(tallest as f32))
    }
    /// The theme's `font_hinting`: texts drawn under another one are made again.
    pub fn set_hinting(&mut self, hinting: Hinting) {
        if self.fonts.hinting != hinting {
            self.fonts.set_hinting(hinting);
            self.entries.clear();
        }
    }
    fn badge(&mut self, key: BadgeKey) -> Result<&Texture<'texture>, String> {
        if let Some(index) = self.badges.iter().position(|(k, _)| *k == key) {
            let hit = self.badges.remove(index).expect("located badge");
            self.badges.push_back(hit);
        } else {
            let surface = badges::render(self.font(Face::Semibold, key.size)?, key)?;
            self.first_rasterization
                .phase_once("first text rasterization");
            let mut texture = self
                .creator
                .create_texture_from_surface(surface)
                .map_err(|e| e.to_string())?;
            crate::blackbox::count(&texture);
            texture.set_blend_mode(BlendMode::Blend);
            if self.badges.len() == 16 {
                self.badges.pop_front();
            }
            self.badges.push_back((key, texture));
            startup_phase!(self.startup, "badge {} [rasterized]", key.letter);
        }
        Ok(&self.badges.back().expect("cached badge").1)
    }
    pub fn draw_badge(
        &mut self,
        canvas: &mut Canvas<Window>,
        letter: char,
        size: u16,
        background: Rgba,
        foreground: Rgba,
        panel: Rect,
    ) -> Result<(), String> {
        canvas.copy(
            self.badge(BadgeKey {
                letter,
                diameter: panel.width(),
                size,
                background,
                foreground,
            })?,
            None,
            panel,
        )
    }
    /// Icons are cached white per glyph and size, then tinted to `ink` and
    /// turned `angle` degrees clockwise around their center.
    pub fn draw_icon(
        &mut self,
        canvas: &mut Canvas<Window>,
        glyph: Glyph,
        panel: Rect,
        ink: Rgba,
        angle: f64,
    ) -> Result<(), String> {
        let key = (glyph, panel.width());
        if !self.icons.contains_key(&key) {
            let Some(surface) = self.icon_loader.render(glyph, panel.width()) else {
                return Ok(());
            };
            startup_phase!(
                self.startup,
                "icon rasterization [glyph={glyph:?}; size={}px]",
                panel.width()
            );
            let mut texture = self
                .creator
                .create_texture_from_surface(surface)
                .map_err(|e| e.to_string())?;
            crate::blackbox::count(&texture);
            texture.set_blend_mode(BlendMode::Blend);
            texture.set_scale_mode(ScaleMode::Linear);
            self.icons.insert(key, texture);
        }
        let texture = self.icons.get_mut(&key).expect("cached icon");
        texture.set_color_mod(ink.r, ink.g, ink.b);
        texture.set_alpha_mod(ink.a);
        if angle == 0. {
            return canvas.copy(texture, None, panel);
        }
        canvas.copy_ex(texture, None, panel, angle, None, false, false)
    }
    /// A module's Lucide SVG (checked by the host), cached and tinted like
    /// the icons.
    pub fn draw_svg(
        &mut self,
        canvas: &mut Canvas<Window>,
        svg: &str,
        panel: Rect,
        ink: Rgba,
    ) -> Result<(), String> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        svg.hash(&mut hasher);
        let key = (hasher.finish(), panel.width());
        if !self.svgs.contains_key(&key) {
            let Ok(surface) = icons::rasterize(svg, panel.width()) else {
                return Ok(());
            };
            if self.svgs.len() >= 32 {
                self.svgs.clear();
            }
            let mut texture = self
                .creator
                .create_texture_from_surface(surface)
                .map_err(|e| e.to_string())?;
            crate::blackbox::count(&texture);
            texture.set_blend_mode(BlendMode::Blend);
            texture.set_scale_mode(ScaleMode::Linear);
            self.svgs.insert(key, texture);
        }
        let texture = self.svgs.get_mut(&key).expect("cached icon");
        texture.set_color_mod(ink.r, ink.g, ink.b);
        texture.set_alpha_mod(ink.a);
        canvas.copy(texture, None, panel)
    }
    pub fn measure(
        &mut self,
        text: &str,
        face: Face,
        (size, exact): (u16, f32),
        tracking: i16,
    ) -> Result<u32, String> {
        self.fonts.measure(text, (face, size, exact), tracking)
    }
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<Window>,
        text: &str,
        style: Style,
        panel: Rect,
        align: Align,
    ) -> Result<(), String> {
        self.draw_ex(canvas, text, style, panel, (align, 1., 0., 1.))
    }
    /// `draw`, the text then made `scale` times its size about the
    /// middle of where it would be, turned `degrees` about it and drawn
    /// at `opacity` (the same texture whatever the three).
    pub fn draw_ex(
        &mut self,
        canvas: &mut Canvas<Window>,
        text: &str,
        style: Style,
        panel: Rect,
        (align, scale, degrees, opacity): (Align, f32, f64, f32),
    ) -> Result<(), String> {
        // SDL's software renderer reports zero for an unspecified maximum,
        // not a one-pixel texture limit.
        let maximum = *self
            .max_texture
            .get_or_insert_with(|| canvas.info().max_texture_width);
        let limit = if maximum == 0 {
            panel.width()
        } else {
            panel.width().min(maximum)
        };
        // Only the first 512 codepoints can reach layout. Keep a bounded raw
        // prefix as the lookup key: no sanitizing, measuring or fitting on hits.
        let source = bounded_source(text);
        let entry = if let Some(entry) = self.entries.find(source, style, limit) {
            entry
        } else {
            let smooth = self.smooth;
            let text = self.fonts.fitted(&sanitize(source), style, limit)?;
            if text.is_empty() {
                return Ok(());
            }
            let surface = self.fonts.rasterize(&text, style, smooth)?;
            startup_phase!(
                self.startup,
                "text rasterization [face={:?}; size={}px]",
                style.face,
                style.size
            );
            self.first_rasterization
                .phase_once("first text rasterization");
            let texture = self
                .creator
                .create_texture_from_surface(surface)
                .map_err(|e| e.to_string())?;
            crate::blackbox::count(&texture);
            self.entries.insert(Entry {
                source: source.to_owned(),
                width: limit,
                style,
                texture,
                used: 0,
            })
        };
        let query = entry.texture.query();
        let (w, h) = (query.width, query.height);
        let dx = match align {
            Align::Left => 0,
            Align::Right => panel.width().saturating_sub(w) as i32,
            _ => (panel.width() as i32 - w as i32) / 2,
        };
        let dy = (panel.height() as i32 - h as i32) / 2;
        let at = Rect::new(panel.x() + dx, panel.y() + dy, w, h);
        let faded = opacity < 1.;
        if faded {
            entry
                .texture
                .set_alpha_mod((opacity.clamp(0., 1.) * 255.).round() as u8);
        }
        if scale == 1. && degrees == 0. {
            canvas.copy(&entry.texture, None, at)?;
        } else {
            let (sw, sh) = (
                (w as f32 * scale).round().max(1.),
                (h as f32 * scale).round().max(1.),
            );
            let middle = at.center();
            let to = Rect::new(
                middle.x() - (sw / 2.) as i32,
                middle.y() - (sh / 2.) as i32,
                sw as u32,
                sh as u32,
            );
            canvas.copy_ex(&entry.texture, None, to, degrees, None, false, false)?;
        }
        if faded {
            entry.texture.set_alpha_mod(255);
        }
        Ok(())
    }
}
pub(crate) fn color(c: Rgba) -> Color {
    Color::RGBA(c.r, c.g, c.b, c.a)
}
fn bounded_source(text: &str) -> &str {
    let mut end = text.len().min(512 * 4);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
fn sanitize(s: &str) -> String {
    s.chars()
        .take(512)
        .map(|c| if c == '\0' { '\u{fffd}' } else { c })
        .collect()
}
/// Nontransparent row bounds in an ARGB8888 surface (end exclusive).
fn ink_rows(surface: &Surface<'_>) -> Option<(i32, i32)> {
    let pitch = surface.pitch() as usize;
    surface.with_lock(|bytes| {
        let mut bounds = None;
        for row in 0..surface.height() as usize {
            let inked = (0..surface.width() as usize).any(|col| {
                let at = row * pitch + col * 4;
                u32::from_ne_bytes(bytes[at..at + 4].try_into().unwrap()) >> 24 != 0
            });
            if inked {
                let (first, _) = bounds.get_or_insert((row as i32, row as i32 + 1));
                bounds = Some((*first, row as i32 + 1));
            }
        }
        bounds
    })
}

/// `text` in `style`, smooth or hard-edged.
fn rasterize(
    font: &Font<'_, '_>,
    text: &str,
    style: Style,
    smooth: bool,
) -> Result<Surface<'static>, String> {
    if style.tracking != 0 {
        return tracked(font, text, color(style.color), smooth, style.track());
    }
    let render = font.render(text);
    if smooth {
        render.blended(color(style.color))
    } else {
        render.solid(color(style.color))
    }
    .map_err(|e| e.to_string())
}
/// The width of `text` with `track` pixels between its letters.
fn tracked_width(font: &Font<'_, '_>, text: &str, track: f32) -> Result<u32, String> {
    let width = font.size_of(text).map_err(|e| e.to_string())?.0;
    let gaps = text.chars().count().saturating_sub(1) as f32;
    Ok((width as f32 + gaps * track).round().max(0.) as u32)
}
/// `text` with `track` pixels between its letters. SDL_ttf has no
/// tracking: each glyph is drawn alone where the whole line would put it
/// (shaped and kerned as one string), moved by its share of the tracking,
/// and the glyphs' coverage is merged into one surface of `ink`. Drawn
/// once and cached like any other text, so it costs nothing per frame.
fn tracked(
    font: &Font<'_, '_>,
    text: &str,
    ink: Color,
    smooth: bool,
    track: f32,
) -> Result<Surface<'static>, String> {
    use sdl2::pixels::PixelFormatEnum;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut glyphs = Vec::with_capacity(chars.len());
    let (mut right, mut height) = (0i32, font.height().max(1) as u32);
    for (n, &(at, ch)) in chars.iter().enumerate() {
        // The line up to this glyph ends at its pen, plus however far the
        // glyph before reaches past its advance; this glyph's own picture
        // starts at its left bearing when that is negative.
        let x = if n == 0 {
            0
        } else {
            let before = font.size_of(&text[..at]).map_err(|e| e.to_string())?.0 as i32;
            let reach = font
                .find_glyph_metrics(chars[n - 1].1)
                .map_or(0, |m| (m.maxx - m.advance).max(0));
            let lead = font.find_glyph_metrics(ch).map_or(0, |m| m.minx.min(0));
            before - reach + lead + (n as f32 * track).round() as i32
        };
        if ch.is_whitespace() {
            continue;
        }
        let rendering = font.render_char(ch);
        let Ok(glyph) = (if smooth {
            rendering.blended(ink)
        } else {
            rendering.solid(ink)
        }) else {
            continue;
        };
        let glyph = glyph
            .convert_format(PixelFormatEnum::ARGB8888)
            .map_err(|e| e.to_string())?;
        right = right.max(x + glyph.width() as i32);
        height = height.max(glyph.height());
        glyphs.push((x, glyph));
    }
    let width = right.max(tracked_width(font, text, track)? as i32).max(1) as u32;
    let mut out = Surface::new(width, height, PixelFormatEnum::ARGB8888)?;
    out.fill_rect(None, Color::RGBA(ink.r, ink.g, ink.b, 0))?;
    let pitch = out.pitch() as usize;
    out.with_lock_mut(|dst| {
        for (x, glyph) in &glyphs {
            let (gw, gh, gp) = (
                glyph.width() as usize,
                glyph.height() as usize,
                glyph.pitch() as usize,
            );
            glyph.with_lock(|src| {
                for row in 0..gh.min(height as usize) {
                    for col in 0..gw {
                        let dx = *x + col as i32;
                        if dx < 0 || dx >= width as i32 {
                            continue;
                        }
                        // ARGB8888 is one native-endian u32: alpha on top.
                        let s = u32::from_ne_bytes(
                            src[row * gp + col * 4..row * gp + col * 4 + 4]
                                .try_into()
                                .expect("four bytes"),
                        );
                        let cover = s >> 24;
                        if cover == 0 {
                            continue;
                        }
                        let at = row * pitch + dx as usize * 4;
                        let d = u32::from_ne_bytes(dst[at..at + 4].try_into().expect("four bytes"));
                        // Coverage over coverage, the colour unchanged.
                        let under = d >> 24;
                        let alpha = cover + under * (255 - cover) / 255;
                        let merged = (alpha << 24) | (d & 0x00FF_FFFF);
                        dst[at..at + 4].copy_from_slice(&merged.to_ne_bytes());
                    }
                }
            });
        }
    });
    Ok(out)
}
#[cfg(test)]
fn ellipsis(font: &Font<'_, '_>, text: &str, limit: u32, track: f32) -> Result<String, String> {
    fit_measured(text, limit, |s| tracked_width(font, s, track))
}
fn fit_measured(
    text: &str,
    limit: u32,
    mut width: impl FnMut(&str) -> Result<u32, String>,
) -> Result<String, String> {
    if text.is_empty() || width(text)? <= limit {
        return Ok(text.to_owned());
    }
    if width("…")? > limit {
        return Ok(String::new());
    }
    let mut boundaries: Vec<_> = text.char_indices().map(|(i, _)| i).collect();
    boundaries.push(text.len());
    let mut lo = 0;
    let mut hi = boundaries.len() - 1;
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&format!("{}…", &text[..boundaries[mid]]))? <= limit {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    Ok(format!("{}…", &text[..boundaries[lo]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled_font(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../themes/default/fonts")
            .join(format!("{name}.ttf"))
    }

    fn load_font<'a>(ttf: &'a Sdl2TtfContext, name: &str, size: u16) -> Font<'a, 'static> {
        production_font(ttf, &bundled_font(name), size)
    }

    /// Alpha of every pixel of an ARGB8888 surface, row by row.
    fn coverage(surface: &Surface<'_>) -> Vec<Vec<u8>> {
        let surface = surface
            .convert_format(sdl2::pixels::PixelFormatEnum::ARGB8888)
            .unwrap();
        let (w, h, pitch) = (
            surface.width() as usize,
            surface.height() as usize,
            surface.pitch() as usize,
        );
        surface.with_lock(|px| {
            (0..h)
                .map(|y| {
                    (0..w)
                        .map(|x| {
                            let at = y * pitch + x * 4;
                            (u32::from_ne_bytes(px[at..at + 4].try_into().unwrap()) >> 24) as u8
                        })
                        .collect()
                })
                .collect()
        })
    }

    #[test]
    fn chinese_labels_render_distinct_glyphs_instead_of_missing_boxes() {
        let _sdl = crate::SDL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ttf = sdl2::ttf::init().unwrap();
        let mut prepared = PreparedText::new(
            &ttf,
            std::array::from_fn(|_| vec![bundled_font("Inter-Regular")]),
            StartupTrace::default(),
        );
        let style = Style {
            face: Face::Regular,
            size: 17,
            color: Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            tracking: 0,
        };
        for text in ["设置", "语言"] {
            prepared.label(text, style, 200).unwrap();
        }
        assert_ne!(
            coverage(&prepared.entries[0].3),
            coverage(&prepared.entries[1].3)
        );
    }

    #[test]
    fn cjk_subset_covers_every_catalog_glyph_and_uppercase_heading() {
        let _sdl = crate::SDL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ttf = sdl2::ttf::init().unwrap();
        let mut fonts = Fonts::new(
            &ttf,
            std::array::from_fn(|_| vec![bundled_font("Inter-Regular")]),
        );
        // Future image/save-sync translations must survive a subset rebuild
        // even before their catalog keys are merged into this branch.
        let fallback = fonts.cjk_font(Face::Regular, 17).unwrap();
        for ch in include_str!("../../../fonts/cjk/pending-glyphs.txt")
            .chars()
            .filter(|ch| !ch.is_whitespace())
        {
            assert!(fallback.find_glyph(ch).is_some(), "reserved glyph: {ch}");
        }
        let catalog: toml::Table =
            toml::from_str(include_str!("../../../locales/zh_CN.toml")).unwrap();
        for (key, value) in catalog {
            // The page's texts are drawn by the browser, with its own fonts.
            if key.starts_with("webpanel.") {
                continue;
            }
            let strings: Vec<&str> = if let Some(s) = value.as_str() {
                vec![s]
            } else {
                value
                    .as_table()
                    .unwrap()
                    .values()
                    .map(|v| v.as_str().unwrap())
                    .collect()
            };
            for text in strings {
                for ch in text.chars().chain(text.to_uppercase().chars()) {
                    if ch.is_control() {
                        continue;
                    }
                    let covered = fonts
                        .font(Face::Regular, 17)
                        .unwrap()
                        .find_glyph(ch)
                        .is_some()
                        || fonts
                            .cjk_font(Face::Regular, 17)
                            .unwrap()
                            .find_glyph(ch)
                            .is_some();
                    assert!(
                        covered,
                        "{key}: missing {ch} (U+{:04X}); rebuild the CJK subset",
                        ch as u32
                    );
                }
            }
        }
    }

    #[test]
    fn mixed_and_chinese_labels_keep_the_primary_baseline() {
        let _sdl = crate::SDL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ttf = sdl2::ttf::init().unwrap();
        let mut fonts = Fonts::new(
            &ttf,
            std::array::from_fn(|_| vec![bundled_font("Inter-Regular")]),
        );
        for size in [10, 13, 17, 24, 34] {
            let style = Style {
                face: Face::Regular,
                size,
                color: Rgba {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: 255,
                },
                tracking: 0,
            };
            for prefix in ["Settings", "设置"] {
                let alone = fonts.rasterize(prefix, style, true).unwrap();
                let mixed = fonts
                    .rasterize(&format!("{prefix} RetroArch 设置"), style, true)
                    .unwrap();
                let primary_height = fonts.font(Face::Regular, size).unwrap().height() as u32;
                assert_eq!(alone.height(), primary_height, "{prefix} at {size}");
                assert_eq!(mixed.height(), primary_height, "mixed at {size}");
                let a = coverage(&alone);
                let b = coverage(&mixed);
                for (a, b) in a.iter().zip(b) {
                    assert_eq!(a, &b[..a.len()], "same prefix baseline: {prefix} at {size}");
                }
            }
        }
    }

    #[test]
    fn fallback_is_lazy_and_preserves_latin_cyrillic_and_mixed_runs() {
        let _sdl = crate::SDL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ttf = sdl2::ttf::init().unwrap();
        let mut fonts = Fonts::new(
            &ttf,
            std::array::from_fn(|_| vec![bundled_font("Inter-Regular")]),
        );
        let ink = Rgba {
            r: 240,
            g: 230,
            b: 220,
            a: 180,
        };
        for face in [
            Face::Regular,
            Face::Semibold,
            Face::Mono,
            Face::MonoMedium,
            Face::Fallback,
            Face::Bold,
        ] {
            for size in [10, 13, 17, 24, 34] {
                for tracking in [0, -48, 32] {
                    let style = Style {
                        face,
                        size,
                        color: ink,
                        tracking,
                    };
                    let text = "Größe ÄÖÜ · Русский · AV RetroArch";
                    let plain =
                        rasterize(fonts.font(face, size).unwrap(), text, style, true).unwrap();
                    assert_eq!(
                        fonts
                            .measure(text, (face, size, f32::from(size)), tracking)
                            .unwrap(),
                        tracked_width(fonts.font(face, size).unwrap(), text, style.track())
                            .unwrap()
                    );
                    assert_eq!(
                        coverage(&fonts.rasterize(text, style, true).unwrap()),
                        coverage(&plain)
                    );
                }
            }
        }
        assert!(
            fonts.cjk.is_none(),
            "covered text must not load the fallback"
        );
        for face in [
            Face::Regular,
            Face::Semibold,
            Face::Mono,
            Face::MonoMedium,
            Face::Fallback,
            Face::Bold,
        ] {
            for size in [10, 13, 17, 24, 34] {
                for tracking in [0, -48, 32] {
                    let style = Style {
                        face,
                        size,
                        color: ink,
                        tracking,
                    };
                    let text = "设置 RetroArch · 语言";
                    assert_eq!(
                        fonts.runs(text, face, size).unwrap(),
                        [(1, "设置"), (0, " RetroArch · "), (1, "语言")]
                    );
                    let width = fonts
                        .measure(text, (face, size, f32::from(size)), tracking)
                        .unwrap();
                    let fitted = fonts.fitted(text, style, width / 2).unwrap();
                    assert!(fitted.ends_with('…'));
                    assert!(
                        fonts
                            .measure(&fitted, (face, size, f32::from(size)), tracking)
                            .unwrap()
                            <= width / 2
                    );
                    for smooth in [true, false] {
                        let surface = fonts.rasterize(text, style, smooth).unwrap();
                        assert!(
                            surface.width().abs_diff(width) <= 2,
                            "{size} {tracking}: {} vs {width}",
                            surface.width()
                        );
                        assert!(coverage(&surface).iter().flatten().any(|a| *a > 0));
                    }
                }
            }
        }
        assert!(fonts.cjk.is_some());
        // Switching hinting also updates the already loaded fallback.
        fonts.set_hinting(Hinting::None);
        assert_eq!(
            fonts.cjk.as_ref().unwrap().1.get_hinting(),
            sdl2::ttf::Hinting::None
        );
    }

    #[test]
    fn translated_fixed_labels_fit_with_production_fallback_metrics() {
        let _sdl = crate::SDL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ttf = sdl2::ttf::init().unwrap();
        let mut paths = std::array::from_fn(|_| vec![bundled_font("Inter-Regular")]);
        paths[1] = vec![bundled_font("Inter-SemiBold")];
        let mut fonts = Fonts::new(&ttf, paths);
        for code in ["en", "pt_BR", "es", "ru", "de", "zh_CN"] {
            let catalog = crate::i18n::I18n::load(Path::new("/nonexistent"), Some(code), None);
            for keys in [
                &["hint.open", "hint.menu"][..],
                &["hint.play", "hint.back", "hint.favorite", "hint.menu"][..],
                &["hint.choose", "hint.close"][..],
            ] {
                let width = keys
                    .iter()
                    .map(|key| {
                        fonts
                            .measure(&catalog.text(key), (Face::Regular, 13, 13.), 0)
                            .unwrap()
                            + 26
                    })
                    .sum::<u32>()
                    + 16 * (keys.len() as u32 - 1);
                assert!(width <= 592, "{code}: footer {width}px");
            }
            for key in ["menu.title", "menu.suspend", "menu.reboot", "menu.shutdown"] {
                let width = fonts
                    .measure(&catalog.text(key), (Face::Semibold, 15, 15.), 0)
                    .unwrap();
                assert!(width <= 292, "{code}: {key}: {width}px");
            }
            for key in [
                "notice.suspend",
                "notice.shutdown",
                "notice.reboot",
                "error.operation",
            ] {
                for line in catalog.text(key).lines() {
                    let width = fonts.measure(line, (Face::Semibold, 16, 16.), 0).unwrap();
                    assert!(width <= 332, "{code}: {key}: {width}px");
                }
            }
            let default = fonts
                .measure(&catalog.text("menu.default"), (Face::Semibold, 15, 15.), 0)
                .unwrap();
            assert!(default <= 146, "{code}: default core {default}px");
            let core = fonts
                .measure(&catalog.text("menu.core"), (Face::Semibold, 15, 15.), 0)
                .unwrap();
            assert!(core + default + 44 <= 292, "{code}: core row");
        }
    }

    #[test]
    fn tracking_moves_the_glyphs_where_the_line_puts_them() {
        let _sdl = crate::SDL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ttf = sdl2::ttf::init().unwrap();
        let font = load_font(&ttf, "Inter-SemiBold", 34);
        let ink = Color::RGBA(245, 245, 247, 255);
        let text = "Kirby Super Star";
        // Without tracking, glyph by glyph draws the line SDL_ttf draws.
        let whole = coverage(&font.render(text).blended(ink).unwrap());
        let glyphs = coverage(&tracked(&font, text, ink, true, 0.).unwrap());
        assert_eq!(whole.len(), glyphs.len(), "same height");
        assert!(whole[0].len().abs_diff(glyphs[0].len()) <= 1, "same width");
        let off = whole
            .iter()
            .zip(&glyphs)
            .flat_map(|(a, b)| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 24))
            .count();
        let inked = whole.iter().flatten().filter(|a| **a > 24).count();
        assert!(off * 50 < inked, "{off} of {inked} pixels differ");
        // Tightened: narrower by the tracking of each gap, as measured.
        let plain = tracked_width(&font, text, 0.).unwrap();
        let tight = tracked_width(&font, text, -0.75).unwrap();
        assert_eq!(plain, font.size_of(text).unwrap().0);
        assert_eq!(plain - tight, (15. * 0.75f32).round() as u32);
        let drawn = tracked(&font, text, ink, true, -0.75).unwrap();
        assert!(
            drawn.width().abs_diff(tight) <= 2,
            "{} {tight}",
            drawn.width()
        );
        // The glyphs keep their ink: overlaps merge, nothing darkens.
        let total = |c: &Vec<Vec<u8>>| c.iter().flatten().map(|a| u64::from(*a)).sum::<u64>();
        let tightened = coverage(&drawn);
        assert!(total(&tightened) * 100 > total(&whole) * 97);
        // An ellipsis keeps the tracking in its measure.
        let cut = ellipsis(&font, text, tight - 30, -0.75).unwrap();
        assert!(cut.ends_with('…') && tracked_width(&font, &cut, -0.75).unwrap() <= tight - 30);
    }

    #[test]
    fn autohint_patch_only_touches_plain_truetype() {
        let inter = std::fs::read(bundled_font("Inter-Regular")).unwrap();
        let with_magic = |magic: &[u8; 4]| [&magic[..], &inter[4..]].concat();
        // Truncated and garbage input must never panic.
        for len in [0, 3, 4, 6, 12, 40, 200, inter.len() / 2] {
            force_autohint(&mut inter[..len].to_vec());
        }
        let mut garbage: Vec<u8> = (0..4096u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        garbage[..4].copy_from_slice(b"true");
        force_autohint(&mut garbage);
        // A plain TrueType header whose maxp is CFF-sized (6 bytes).
        let mut short_maxp = inter.clone();
        let record = (0..usize::from(u16::from_be_bytes([inter[4], inter[5]])))
            .map(|i| 12 + 16 * i)
            .find(|r| &inter[*r..r + 4] == b"maxp")
            .unwrap();
        short_maxp[record + 12..record + 16].copy_from_slice(&6u32.to_be_bytes());
        for untouched in [
            with_magic(b"OTTO"),
            with_magic(b"ttcf"),
            with_magic(b"wOFF"),
            short_maxp,
        ] {
            let mut patched = untouched.clone();
            force_autohint(&mut patched);
            assert!(patched == untouched, "{:?}", &untouched[..4]);
        }
        let mut truetype = with_magic(b"true");
        force_autohint(&mut truetype);
        assert!(
            truetype != with_magic(b"true"),
            "Apple 'true' fonts are patched"
        );
    }
    #[test]
    fn bold_takes_its_own_face_else_the_semibold_one_made_bold() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        let ttf = sdl2::ttf::init().unwrap();
        let file = |name| vec![bundled_font(name)];
        // No font_bold: the semibold list; Inter SemiBold is not made bolder.
        let mut paths: FacePaths = std::array::from_fn(|_| file("Inter-Regular"));
        paths[1] = file("Inter-SemiBold");
        paths[5] = file("Inter-SemiBold");
        let mut fonts = Fonts::new(&ttf, paths);
        let style = fonts.font(Face::Bold, 17).unwrap().get_style();
        assert!(!style.contains(FontStyle::BOLD));
        assert_eq!(
            fonts.font(Face::Semibold, 17).unwrap().get_style(),
            style,
            "the same face as semibold"
        );
        assert_eq!(fonts.resolved[&Face::Bold], fonts.resolved[&Face::Semibold]);
        // A regular weight standing in for bold is drawn bold, as semibold is.
        let paths: FacePaths = std::array::from_fn(|_| file("Inter-Regular"));
        let mut fonts = Fonts::new(&ttf, paths);
        assert!(fonts
            .font(Face::Bold, 17)
            .unwrap()
            .get_style()
            .contains(FontStyle::BOLD));
        assert!(!fonts
            .font(Face::Regular, 17)
            .unwrap()
            .get_style()
            .contains(FontStyle::BOLD));
    }
    #[test]
    fn every_face_uses_the_autohinter_with_mono_hinting() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        let ttf = sdl2::ttf::init().unwrap();
        let names = [
            "Inter-Regular",
            "Inter-SemiBold",
            "JetBrainsMono-Regular",
            "JetBrainsMono-Medium",
            "Inter-Regular",
            "Inter-SemiBold",
        ];
        let mut fonts = Fonts::new(&ttf, names.map(|name| vec![bundled_font(name)]));
        let coverage = |font: &Font<'_, '_>| {
            let surface = font
                .render("Nintendo 15:23")
                .blended(Color::WHITE)
                .unwrap()
                .convert_format(sdl2::pixels::PixelFormatEnum::RGBA32)
                .unwrap();
            surface.with_lock(|bytes| bytes.iter().skip(3).step_by(4).copied().collect::<Vec<_>>())
        };
        for (face, name) in [Face::Regular, Face::Semibold, Face::Mono, Face::MonoMedium]
            .into_iter()
            .zip(names)
        {
            let font = fonts.font(face, 17).unwrap();
            assert_eq!(font.get_hinting(), sdl2::ttf::Hinting::Mono, "{name}");
            let mut stock = ttf.load_font(bundled_font(name), 17).unwrap();
            stock.set_hinting(sdl2::ttf::Hinting::Mono);
            assert_ne!(
                coverage(font),
                coverage(&stock),
                "{name} still runs its bytecode"
            );
            let bytes = &fonts.fonts[fonts.resolved[&face]]._bytes;
            let tags = (0..usize::from(u16::from_be_bytes([bytes[4], bytes[5]])))
                .map(|i| &bytes[12 + 16 * i..16 + 16 * i])
                .collect::<Vec<_>>();
            assert!(!tags.iter().any(|t| *t == b"fpgm" || *t == b"prep"));
        }
    }

    #[test]
    fn collection_startup_prepares_row_icons_but_not_deferred_panel_icons() {
        struct Collection(&'static str);
        impl crate::state::DataSource for Collection {
            fn systems(&self) -> &[archr_index::cache::SystemEntry] {
                &[]
            }
            fn games(&self, _: &str) -> &[archr_index::Game] {
                &[]
            }
            fn collection_len(&self, name: &str) -> usize {
                usize::from(name == self.0)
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
        }
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        let ttf = sdl2::ttf::init().unwrap();
        for (collection, glyph) in [("@favorites", Glyph::Star), ("@recent", Glyph::Clock)] {
            let prepared = crate::render::prepare_first_frame(
                &ttf,
                &crate::Theme::builtin(),
                (None, None, Path::new(icons::DEFAULT_ICONS_DIR)),
                &crate::i18n::I18n::default(),
                &Collection(collection),
                (640, 480),
                StartupTrace::default(),
            )
            .unwrap();
            assert!(prepared.icons.iter().any(|(key, _)| *key == (glyph, 16)));
            assert!(!prepared.icons.iter().any(|((_, size), _)| *size == 96));
        }
    }

    #[test]
    fn ellipsis_is_font_measured_and_unicode_safe() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        let ttf = sdl2::ttf::init().unwrap();
        let font = load_font(&ttf, "Inter-Regular", 17);
        let fitted = ellipsis(
            &font,
            "The Legend of Zelda: A Link to the Past — edição 日本語",
            180,
            0.,
        )
        .unwrap();
        assert!(fitted.ends_with('…'));
        assert!(font.size_of(&fitted).unwrap().0 <= 180);
        assert_eq!(ellipsis(&font, "Kirby", 180, 0.).unwrap(), "Kirby");
        assert_eq!(ellipsis(&font, "Kirby", 1, 0.).unwrap(), "");
    }
    #[test]
    fn icons_start_empty_and_cache_by_glyph_and_size_not_tint() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "dummy");
        let sdl = sdl2::init().unwrap();
        let video = sdl.video().unwrap();
        let window = video.window("icons", 96, 96).build().unwrap();
        let mut canvas = window.into_canvas().software().build().unwrap();
        let creator = canvas.texture_creator();
        let ttf = sdl2::ttf::init().unwrap();
        let prepared = PreparedText::new(
            &ttf,
            std::array::from_fn(|_| vec![]),
            StartupTrace::default(),
        );
        let mut cache = TextCache::from_prepared(&creator, prepared).unwrap();
        assert!(cache.icons.is_empty());
        let white = Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        };
        for (glyph, size) in [(Glyph::Wifi, 16), (Glyph::Wifi, 24), (Glyph::Games, 48)] {
            let panel = Rect::new(0, 0, size, size);
            cache
                .draw_icon(&mut canvas, glyph, panel, white, 0.)
                .unwrap();
            let original = cache.icons[&(glyph, size)].raw();
            cache
                .draw_icon(
                    &mut canvas,
                    glyph,
                    panel,
                    Rgba {
                        r: 20,
                        a: 128,
                        ..white
                    },
                    0.,
                )
                .unwrap();
            let texture = &cache.icons[&(glyph, size)];
            assert_eq!(original, texture.raw());
            assert_eq!(texture.query().width, size);
            assert_eq!(texture.color_mod(), (20, 255, 255));
            assert_eq!(texture.alpha_mod(), 128);
        }
        assert_eq!(cache.icons.len(), 3);
    }

    #[test]
    fn prepared_measurements_survive_handover_without_font_layout() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "dummy");
        let sdl = sdl2::init().unwrap();
        let video = sdl.video().unwrap();
        let window = video.window("metrics", 160, 80).build().unwrap();
        let canvas = window.into_canvas().software().build().unwrap();
        let creator = canvas.texture_creator();
        let ttf = sdl2::ttf::init().unwrap();
        let paths = std::array::from_fn(|_| vec![bundled_font("Inter-Regular")]);
        let mut prepared = PreparedText::new(&ttf, paths, StartupTrace::default());
        let source = "MO/TO family";
        let width = load_font(&ttf, "Inter-Regular", 17)
            .size_of(source)
            .unwrap()
            .0;
        assert_eq!(prepared.measure(source, Face::Regular, 17).unwrap(), width);
        let mut cache = TextCache::from_prepared(&creator, prepared).unwrap();
        // A hit must not revisit FreeType, even after a different size was used.
        cache.font(Face::Regular, 13).unwrap();
        cache.fonts.fonts.clear();
        cache.fonts.resolved.clear();
        cache.fonts.paths = std::array::from_fn(|_| vec![]);
        assert_eq!(
            cache.measure(source, Face::Regular, (17, 17.), 0).unwrap(),
            width
        );
        assert!(cache.measure(source, Face::Regular, (18, 18.), 0).is_err());
        assert!(cache.measure(source, Face::Semibold, (17, 17.), 0).is_err());
        assert!(cache
            .measure("different", Face::Regular, (17, 17.), 0)
            .is_err());
    }

    #[test]
    fn prepared_text_and_badge_hits_need_no_font_loading_or_layout() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "dummy");
        let sdl = sdl2::init().unwrap();
        let video = sdl.video().unwrap();
        let window = video.window("cache", 160, 80).build().unwrap();
        let mut canvas = window.into_canvas().software().build().unwrap();
        let creator = canvas.texture_creator();
        let ttf = sdl2::ttf::init().unwrap();
        let mut paths: FacePaths = std::array::from_fn(|_| vec![]);
        paths[0].push(bundled_font("Inter-Regular"));
        paths[1].push(bundled_font("Inter-SemiBold"));
        let mut cache = TextCache::from_prepared(
            &creator,
            PreparedText::new(&ttf, paths, StartupTrace::default()),
        )
        .unwrap();
        let style = Style {
            face: Face::Regular,
            size: 13,
            color: Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            tracking: 0,
        };
        let panel = Rect::new(0, 0, 80, 20);
        let source = "Very\0 long source text that must be fitted";
        cache
            .draw(&mut canvas, source, style, panel, Align::Left)
            .unwrap();
        let background = Rgba {
            r: 28,
            g: 37,
            b: 48,
            a: 255,
        };
        for letter in ['A', 'B', 'X', 'Y'] {
            cache
                .badge(BadgeKey {
                    letter,
                    diameter: 20,
                    size: 11,
                    background,
                    foreground: style.color,
                })
                .unwrap();
        }
        assert_eq!(cache.badges.len(), 4);
        assert_eq!(
            cache.font(Face::Semibold, 44).unwrap().get_style(),
            FontStyle::NORMAL,
            "the shipped SemiBold must not be synthetically emboldened"
        );
        for (_, texture) in &cache.badges {
            let q = texture.query();
            assert_eq!((q.width, q.height), (20, 20), "drawn 1:1, never resampled");
        }
        let handle = cache.font(Face::Semibold, 44).unwrap().raw();
        for size in [12, 17, 44, 13, 44] {
            let font = cache.font(Face::Semibold, size).unwrap();
            assert_eq!(font.raw(), handle, "resizing must reuse the physical face");
            let reference = load_font(&ttf, "Inter-SemiBold", size);
            assert_eq!(
                font.size_of("Ação Русский").unwrap(),
                reference.size_of("Ação Русский").unwrap()
            );
        }
        cache.fonts.fonts.clear();
        cache.fonts.resolved.clear();
        cache.fonts.paths = std::array::from_fn(|_| vec![]);
        // With font loading deliberately unavailable, a fitted-texture hit
        // must still render. Any measure/ellipsis call would fail here.
        cache
            .draw(&mut canvas, source, style, panel, Align::Left)
            .unwrap();
        for letter in ['A', 'B', 'X', 'Y'] {
            cache
                .draw_badge(
                    &mut canvas,
                    letter,
                    11,
                    background,
                    style.color,
                    Rect::new(0, 0, 20, 20),
                )
                .unwrap();
        }
        let badge = BadgeKey {
            letter: 'A',
            diameter: 20,
            size: 11,
            background,
            foreground: style.color,
        };
        // Every visual input is part of the key, never a stale texture hit.
        for changed in [
            BadgeKey {
                letter: 'Z',
                ..badge
            },
            BadgeKey {
                diameter: 21,
                ..badge
            },
            BadgeKey { size: 12, ..badge },
            BadgeKey {
                background: Rgba {
                    r: 64,
                    ..background
                },
                ..badge
            },
            BadgeKey {
                foreground: Rgba {
                    r: 64,
                    ..style.color
                },
                ..badge
            },
        ] {
            assert!(cache.badge(changed).is_err());
        }
        assert_eq!(cache.badges.len(), 4);
        assert_eq!(cache.entries.len(), 1);
        assert!(cache.fonts.fonts.is_empty());
        assert!(cache
            .draw(
                &mut canvas,
                source,
                style,
                Rect::new(0, 0, 81, 20),
                Align::Left
            )
            .is_err());
        assert!(cache
            .draw(&mut canvas, "another source", style, panel, Align::Left)
            .is_err());
        for changed in [
            Style { size: 14, ..style },
            Style {
                face: Face::Semibold,
                ..style
            },
            Style {
                color: Rgba {
                    r: 200,
                    ..style.color
                },
                ..style
            },
        ] {
            assert!(cache
                .draw(&mut canvas, source, changed, panel, Align::Left)
                .is_err());
        }
        let root = tempfile::tempdir().unwrap();
        let body = root.path().join("body.ttf");
        std::fs::copy(bundled_font("Inter-Regular"), &body).unwrap();
        cache.fonts.paths[0].push(body.clone());
        cache.fonts.paths[1].push(body);
        let regular_handle = cache.font(Face::Regular, 13).unwrap().raw();
        let semibold_handle = cache.font(Face::Semibold, 44).unwrap().raw();
        assert_eq!(
            regular_handle, semibold_handle,
            "one handle per physical file"
        );
        assert_eq!(
            cache.font(Face::Regular, 13).unwrap().get_style(),
            FontStyle::NORMAL
        );
        let reference = load_font(&ttf, "Inter-Regular", 13);
        assert_eq!(
            cache
                .measure("Alias sizes", Face::Regular, (13, 13.), 0)
                .unwrap(),
            reference.size_of("Alias sizes").unwrap().0
        );
        assert!(
            cache
                .font(Face::Semibold, 44)
                .unwrap()
                .get_style()
                .contains(FontStyle::BOLD),
            "a regular-only fallback needs synthesized bold regardless of filename"
        );
        // Read/open/rasterize on a scoped worker, then remove the source file.
        // Resizing still works after handover because the face owns its bytes.
        let path = cache.fonts.paths[0][0].clone();
        let paths = std::array::from_fn(|_| vec![path.clone()]);
        let prepared = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let mut prepared = PreparedText::new(&ttf, paths, StartupTrace::default());
                    prepared.label(source, style, panel.width()).unwrap();
                    prepared
                })
                .join()
                .unwrap()
        });
        std::fs::remove_file(path).unwrap();
        let mut transferred = TextCache::from_prepared(&creator, prepared).unwrap();
        for size in [13, 44, 17, 13] {
            assert_eq!(
                transferred
                    .font(Face::Regular, size)
                    .unwrap()
                    .size_of("Bytes")
                    .unwrap(),
                load_font(&ttf, "Inter-Regular", size)
                    .size_of("Bytes")
                    .unwrap()
            );
        }
        // Deferred badges still render from the handed-over in-memory face.
        transferred.badge(badge).unwrap();
        // CPU-prepared text and cached badges need no font/layout fallback.
        transferred.fonts.fonts.clear();
        transferred.fonts.resolved.clear();
        transferred.fonts.paths = std::array::from_fn(|_| vec![]);
        transferred
            .draw(&mut canvas, source, style, panel, Align::Left)
            .unwrap();
        transferred
            .draw_badge(
                &mut canvas,
                'A',
                11,
                background,
                style.color,
                Rect::new(0, 0, 20, 20),
            )
            .unwrap();
    }
}

/// FontAwesome's icons live in the private use area.
fn is_icon(ch: char) -> bool {
    ('\u{F000}'..='\u{F2FF}').contains(&ch)
}
