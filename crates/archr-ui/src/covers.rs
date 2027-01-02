//! Decode and resize off-thread; SDL textures never leave the render thread.
use archr_io::atomic_publish;
use std::{
    collections::{HashSet, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver},
        Arc, Condvar, Mutex,
    },
    time::UNIX_EPOCH,
};

use sdl2::{
    pixels::PixelFormatEnum,
    render::{Texture, TextureCreator},
    video::WindowContext,
};

/// Theme pictures larger than this on either side are refused (a 640×480
/// screen needs nothing near it), and the cache holds at most this many bytes
/// of them, dropping the oldest first.
pub const THEME_SIDE: u32 = 2048;
pub const THEME_BUDGET: u64 = 32 << 20;
/// SVG covers are drawn at most this many pixels on their longer side.
const SVG_SIDE: u32 = 1024;

/// How many of the oldest entries (`bytes` each, oldest first) to drop so at
/// most `capacity` stay within `budget` bytes; the newest always stays, and
/// so do the newest `shown` (what the screen asks for now): a screen whose
/// pictures alone pass the budget would otherwise push its own out and ask
/// for them again, frame after frame (they blink).
fn overflow(bytes: &[u64], capacity: usize, budget: u64, shown: usize) -> usize {
    let mut total: u64 = bytes.iter().sum();
    let mut drop = bytes.len().saturating_sub(capacity);
    total -= bytes[..drop].iter().sum::<u64>();
    let keep = shown.max(1).min(bytes.len());
    while total > budget && drop + keep < bytes.len() {
        total -= bytes[drop];
        drop += 1;
    }
    drop
}

pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Stable FNV-1a over the complete path, plus source mtime and target bounds.
/// Metadata and all cache I/O belong on the loader thread.
pub fn thumbnail_path(cache: &Path, source: &Path, width: u32, height: u32) -> io::Result<PathBuf> {
    let mut hash = 0xcbf29ce484222325u64;
    // Pictures that may be clear in parts are shrunk with their alpha
    // applied since 0.6.2: their older thumbnails (darker edges) are made
    // again, under another name.
    let clear = source
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "svg" | "webp" | "gif"
            )
        });
    let version: &[u8] = if clear { b"a1:" } else { b"" };
    for byte in version.iter().chain(source.as_os_str().as_encoded_bytes()) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let mtime = fs::metadata(source)?
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    Ok(cache.join(format!(
        "{hash:016x}-{mtime}-{}x{}.png",
        width.max(1),
        height.max(1)
    )))
}

pub fn load_thumbnail(
    cache: &Path,
    source: &Path,
    width: u32,
    height: u32,
) -> io::Result<Thumbnail> {
    thumbnail(cache, source, (width.max(1), height.max(1)), (false, true))
}

/// Pixel art keeps hard edges: it grows by whole multiples and shrinks
/// without smoothing. Without `enlarge`, a picture smaller than the box
/// stays as it is (the screen scales it), and is not cached.
fn thumbnail(
    cache: &Path,
    source: &Path,
    (width, height): (u32, u32),
    (pixel, enlarge): (bool, bool),
) -> io::Result<Thumbnail> {
    if (width, height) == (0, 0) {
        // Theme images: drawn at their own size, never resized nor cached.
        // A drawing (SVG) has no pixels of its own: at its own size, at
        // least 256 and at most 1024 across (drawn at 1024, a 64 px help
        // icon took 200 ms on the RK3326 and 4 MiB).
        let side = if source
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
        {
            let svg = fs::read(source)?;
            svg_width(&svg).map_or(512, |w| w.round().clamp(256., 1024.) as u32)
        } else {
            THEME_SIDE
        };
        let image = decode(source, side, side)?.to_rgba8();
        return Ok(Thumbnail {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        });
    }
    let path = thumbnail_path(cache, source, width, height)?;
    let cached = decode(&path, width, height).ok();
    let image = match cached {
        Some(image) => image,
        None => {
            let image = decode(source, 16384, 16384)?;
            if !enlarge && image.width() <= width && image.height() <= height {
                let image = image.to_rgba8();
                return Ok(Thumbnail {
                    width: image.width(),
                    height: image.height(),
                    rgba: image.into_raw(),
                });
            }
            let image = if pixel {
                let (w, h) = (image.width().max(1), image.height().max(1));
                let k = (width / w).min(height / h);
                let (w, h) = if k >= 1 {
                    (w * k, h * k)
                } else {
                    (width, height)
                };
                image.resize(w, h, image::imageops::FilterType::Nearest)
            } else if image.color().has_alpha() {
                // Averaged with the alpha applied: the clear pixels' color
                // (black, in a drawing) must not darken what shows (a line
                // finer than a pixel lost half its ink).
                shrink_clear(image.to_rgba8(), width, height)
            } else {
                image.thumbnail(width, height)
            };
            // Cache failure is nonfatal; the thumbnail is still usable.
            if let Err(error) = atomic_publish(&path, false, |file| {
                image
                    .write_to(file, image::ImageFormat::Png)
                    .map_err(io::Error::other)
            }) {
                log::warn!("Cannot cache cover: {error}");
            }
            image
        }
    }
    .to_rgba8();
    Ok(Thumbnail {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

/// `image` within `width`x`height`, its shape kept, averaged with its alpha
/// applied.
fn shrink_clear(mut image: image::RgbaImage, width: u32, height: u32) -> image::DynamicImage {
    let k = (width as f32 / image.width().max(1) as f32)
        .min(height as f32 / image.height().max(1) as f32);
    let (w, h) = (
        ((image.width() as f32 * k).round() as u32).max(1),
        ((image.height() as f32 * k).round() as u32).max(1),
    );
    for p in image.pixels_mut() {
        let a = u16::from(p[3]);
        for c in 0..3 {
            p[c] = ((u16::from(p[c]) * a + 127) / 255) as u8;
        }
    }
    let mut small = image::imageops::thumbnail(&image, w, h);
    for p in small.pixels_mut() {
        let a = u16::from(p[3]);
        if a > 0 {
            for c in 0..3 {
                p[c] = ((u16::from(p[c]) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    image::DynamicImage::ImageRgba8(small)
}

/// An SVG's own width: its `width` (plain or pixels), else its viewBox's.
fn svg_width(svg: &[u8]) -> Option<f32> {
    let text = std::str::from_utf8(&svg[..svg.len().min(4096)]).ok()?;
    let open = text.find("<svg")?;
    let head = &text[open..open + text[open..].find('>')?];
    let attr = |name: &str| {
        let at = head.find(&format!("{name}=\""))? + name.len() + 2;
        Some(&head[at..at + head[at..].find('"')?])
    };
    attr(" width")
        .and_then(|w| w.trim().trim_end_matches("px").parse::<f32>().ok())
        .or_else(|| {
            let n: Vec<f32> = attr("viewBox")?
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter_map(|p| p.parse().ok())
                .collect();
            n.get(2).copied()
        })
        .filter(|w| *w > 0.)
}

fn decode(path: &Path, width: u32, height: u32) -> io::Result<image::DynamicImage> {
    // Modules ship SVG covers; the image crate reads only raster formats.
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
    {
        let svg = fs::read(path)?;
        let side = width.max(height).min(SVG_SIDE);
        return crate::icons::rasterize_picture(&svg, side)
            .map(image::DynamicImage::ImageRgba8)
            .map_err(io::Error::other);
    }
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(width);
    limits.max_image_height = Some(height);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(io::Error::other)
}

fn current_thumbnail(name: &str) -> bool {
    let Some((source, size)) = name.strip_suffix(".png").and_then(|s| s.rsplit_once('-')) else {
        return false;
    };
    let Some((hash, mtime)) = source.split_once('-') else {
        return false;
    };
    hash.len() == 16
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && !mtime.is_empty()
        && mtime.bytes().all(|b| b.is_ascii_digit())
        && size.split_once('x').is_some_and(|(w, h)| {
            [w, h].iter().all(|s| {
                s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u32>().is_ok_and(|n| n > 0)
            })
        })
}

// One streaming pass on the cover worker: no recursion or directory-sized allocation.
fn cleanup_thumbnails(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_file())
            && !entry.file_name().to_str().is_some_and(current_thumbnail)
        {
            if let Err(error) = fs::remove_file(entry.path()) {
                log::warn!("Cannot remove obsolete thumbnail: {error}");
            }
        }
    }
}

type Loaded = (PathBuf, io::Result<Option<Thumbnail>>);

/// Asks the screen made, the newest last; each one's pictures in order.
#[derive(Default)]
struct Jobs {
    batches: Vec<Vec<Vec<PathBuf>>>,
    closed: bool,
}
/// Asks older than the newest few are dropped: the screen moved on, and
/// decoding them first kept what it shows now waiting (seconds on the
/// RK3326 when the systems scrolled by).
const KEPT_ASKS: usize = 4;
/// Pictures turned into textures per poll: each is an upload on the render
/// thread (a 1536x1152 one takes tens of ms on the RK3326), and many at
/// once made one frame long enough to stutter and to fake a held button.
const UPLOADS_PER_POLL: usize = 2;

pub struct CoverCache<'a> {
    creator: &'a TextureCreator<WindowContext>,
    jobs: Arc<(Mutex<Jobs>, Condvar)>,
    ready: Receiver<Loaded>,
    pending: HashSet<PathBuf>,
    /// Requests issued before `clear`; their results may predate the new art.
    stale: HashSet<PathBuf>,
    textures: VecDeque<(PathBuf, Option<Texture<'a>>)>,
    pixel: bool,
    capacity: usize,
    budget: u64,
    /// How many pictures the last ask held (what the screen shows now).
    shown: usize,
    /// The neighbours last asked for, and whether each one arrived.
    near: Vec<(PathBuf, bool)>,
}

impl Drop for CoverCache<'_> {
    /// The loader ends with its cache.
    fn drop(&mut self) {
        let (lock, signal) = &*self.jobs;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        signal.notify_all();
    }
}

impl<'a> CoverCache<'a> {
    pub fn new(
        creator: &'a TextureCreator<WindowContext>,
        dir: PathBuf,
        width: u32,
        height: u32,
    ) -> Self {
        Self::scaled(creator, dir, (width.max(1), height.max(1)), false)
    }
    /// With `pixel`, pictures are scaled without smoothing (pixel art); the
    /// caller gives such a cache its own `dir`. A (0, 0) size keeps every
    /// picture as it is (theme images), and the cache holds 64 of them; any
    /// cache grows to hold the most asked for at once.
    pub fn scaled(
        creator: &'a TextureCreator<WindowContext>,
        dir: PathBuf,
        size: (u32, u32),
        pixel: bool,
    ) -> Self {
        Self::spawn(creator, dir, size, (pixel, true))
    }
    /// Pictures fitted inside the box, never enlarged: a smaller one keeps
    /// its size and the screen scales it as it draws.
    pub fn within(
        creator: &'a TextureCreator<WindowContext>,
        dir: PathBuf,
        size: (u32, u32),
        pixel: bool,
    ) -> Self {
        Self::spawn(creator, dir, size, (pixel, false))
    }
    fn spawn(
        creator: &'a TextureCreator<WindowContext>,
        dir: PathBuf,
        (width, height): (u32, u32),
        (pixel, enlarge): (bool, bool),
    ) -> Self {
        let jobs = Arc::new((Mutex::new(Jobs::default()), Condvar::new()));
        let (done, ready) = mpsc::sync_channel(16);
        let shared = Arc::clone(&jobs);
        let stats = std::env::var_os("ARCHR_FRAME_STATS").is_some();
        std::thread::spawn(move || {
            cleanup_thumbnails(&dir);
            let (lock, signal) = &*shared;
            loop {
                // The newest ask first, one picture at a time: a newer ask
                // that comes meanwhile goes before the rest of this one.
                let candidates = {
                    let mut jobs = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if jobs.closed {
                            return;
                        }
                        match jobs.batches.last_mut() {
                            Some(batch) if batch.is_empty() => {
                                jobs.batches.pop();
                            }
                            Some(batch) => break batch.remove(0),
                            None => jobs = signal.wait(jobs).unwrap_or_else(|e| e.into_inner()),
                        }
                    }
                };
                let Some(key) = candidates.first() else {
                    continue;
                };
                let began = std::time::Instant::now();
                let result = candidates
                    .iter()
                    .find(|path| path.is_file())
                    .map(|path| thumbnail(&dir, path, (width, height), (pixel, enlarge)))
                    .transpose();
                if stats {
                    log::warn!(
                        "picture decoded in {} ms ({width}x{height}): {}",
                        began.elapsed().as_millis(),
                        key.display()
                    );
                }
                if done.send((key.clone(), result)).is_err() {
                    return;
                }
            }
        });
        Self {
            creator,
            jobs,
            ready,
            pending: HashSet::new(),
            stale: HashSet::new(),
            textures: VecDeque::new(),
            pixel,
            capacity: if (width, height) == (0, 0) { 64 } else { 16 },
            budget: if (width, height) == (0, 0) {
                THEME_BUDGET
            } else {
                u64::MAX
            },
            shown: 0,
            near: Vec::new(),
        }
    }

    /// At most `bytes` of decoded pictures kept (the newest always stays).
    pub fn with_budget(mut self, bytes: u64) -> Self {
        self.budget = bytes;
        self
    }
    /// Request only the visible selection neighbourhood, never an entire system.
    pub fn request(&mut self, paths: &[PathBuf]) {
        self.queue(paths.iter().map(std::slice::from_ref));
    }

    /// Resolve each ordered candidate group on the worker; the first path is its cache key.
    pub fn request_candidates(&mut self, paths: &[Vec<PathBuf>]) {
        self.queue(paths.iter().map(Vec::as_slice));
    }

    /// Ask for what the screen shows and, with the room left, for what a
    /// move would show next. Both together fit the cache, and a neighbour
    /// that arrived is not asked for again when the budget pushes it out:
    /// two of them would take each other's place for as long as the screen
    /// stands still, each time read, decoded and sent to the GPU.
    pub fn request_around(&mut self, shown: &[Vec<PathBuf>], near: &[Vec<PathBuf>]) {
        let keys = || near.iter().filter_map(|paths| paths.first());
        if !self.near.iter().map(|(key, _)| key).eq(keys()) {
            self.near = keys().map(|key| (key.clone(), false)).collect();
        }
        let mut asked = Vec::new();
        for at in 0..self.near.len() {
            let (key, arrived) = &self.near[at];
            let kept = self.has(key);
            if kept || !arrived {
                asked.push(at);
            }
            self.near[at].1 |= kept;
        }
        self.capacity = self.capacity.max(shown.len() + near.len());
        let near: Vec<&Vec<PathBuf>> = near.iter().filter(|paths| !paths.is_empty()).collect();
        self.queue(asked.iter().map(|&at| near[at].as_slice()));
        // What is on screen stays the newest, the last to make room.
        self.request_candidates(shown);
    }

    /// What is asked for now is the newest and always fits: the oldest
    /// entries make room, never one still on screen.
    fn queue<'p>(&mut self, paths: impl Iterator<Item = &'p [PathBuf]>) {
        let mut asked = 0;
        let mut missing = Vec::new();
        for paths in paths {
            let Some(key) = paths.first() else {
                continue;
            };
            asked += 1;
            if let Some(index) = self.textures.iter().position(|(cached, _)| cached == key) {
                let entry = self.textures.remove(index).expect("located cover");
                self.textures.push_back(entry);
            } else if missing.len() < 5 {
                missing.push(paths.to_vec());
            }
        }
        self.capacity = self.capacity.max(asked);
        self.shown = asked;
        if missing.is_empty() {
            return;
        }
        let (lock, signal) = &*self.jobs;
        let mut jobs = lock.lock().unwrap_or_else(|e| e.into_inner());
        // A picture still waiting in an older ask joins this one; one being
        // decoded now is left to arrive.
        let mut batch = Vec::new();
        for paths in missing {
            let key = &paths[0];
            let waiting = jobs.batches.iter_mut().any(|older| {
                older
                    .iter()
                    .position(|p| p.first() == Some(key))
                    .map(|at| older.remove(at))
                    .is_some()
            });
            if waiting || !self.pending.contains(key) {
                self.pending.insert(key.clone());
                batch.push(paths);
            }
        }
        if batch.is_empty() {
            return;
        }
        jobs.batches.retain(|older| !older.is_empty());
        jobs.batches.push(batch);
        while jobs.batches.len() > KEPT_ASKS {
            for paths in jobs.batches.remove(0) {
                if let Some(key) = paths.first() {
                    self.pending.remove(key);
                }
            }
        }
        drop(jobs);
        signal.notify_one();
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        for _ in 0..UPLOADS_PER_POLL {
            let Ok((path, result)) = self.ready.try_recv() else {
                break;
            };
            self.pending.remove(&path);
            if self.stale.remove(&path) {
                continue;
            }
            let texture = result.map_err(|error| error.to_string()).and_then(|thumb| {
                thumb
                    .map(|thumb| {
                        let mut texture = self
                            .creator
                            .create_texture_static(
                                PixelFormatEnum::RGBA32,
                                thumb.width,
                                thumb.height,
                            )
                            .map_err(|error| error.to_string())?;
                        crate::blackbox::made(thumb.width, thumb.height);
                        texture
                            .update(None, &thumb.rgba, thumb.width as usize * 4)
                            .map_err(|error| error.to_string())?;
                        texture.set_blend_mode(sdl2::render::BlendMode::Blend);
                        texture.set_scale_mode(if self.pixel {
                            sdl2::render::ScaleMode::Nearest
                        } else {
                            sdl2::render::ScaleMode::Linear
                        });
                        Ok(texture)
                    })
                    .transpose()
            });
            let texture = match texture {
                Ok(texture) => texture,
                Err(error) => {
                    log::warn!("Cover {}: {error}", path.display());
                    None
                }
            };
            self.textures.push_back((path, texture));
            let bytes: Vec<u64> = self
                .textures
                .iter()
                .map(|(_, t)| {
                    t.as_ref().map_or(0, |t| {
                        let q = t.query();
                        u64::from(q.width) * u64::from(q.height) * 4
                    })
                })
                .collect();
            self.textures
                .drain(..overflow(&bytes, self.capacity, self.budget, self.shown));
            changed = true;
        }
        changed
    }

    /// Forget decoded covers, including "no cover" results, after art changed
    /// on disk. Thumbnails on disk are keyed by source mtime and stay valid.
    /// Pictures kept, their decoded KiB and those still loading, as
    /// "12/3400K/p2" (the black box's).
    pub fn stats(&self) -> String {
        let bytes: u64 = self
            .textures
            .iter()
            .filter_map(|(_, t)| t.as_ref())
            .map(|t| {
                let q = t.query();
                u64::from(q.width) * u64::from(q.height) * 4
            })
            .sum();
        format!(
            "{}/{}K/p{}",
            self.textures.len(),
            bytes >> 10,
            self.pending.len()
        )
    }
    /// Nothing asked for is still loading.
    pub fn idle(&self) -> bool {
        self.pending.is_empty()
    }
    pub fn clear(&mut self) {
        self.textures.clear();
        self.near.clear();
        // What is still waiting never starts; only what is being decoded
        // now comes back, to be ignored.
        let (lock, _) = &*self.jobs;
        let mut jobs = lock.lock().unwrap_or_else(|e| e.into_inner());
        let waiting: HashSet<PathBuf> = jobs
            .batches
            .drain(..)
            .flatten()
            .filter_map(|paths| paths.into_iter().next())
            .collect();
        drop(jobs);
        let decoding = self.pending.drain().filter(|key| !waiting.contains(key));
        self.stale.extend(decoding);
    }
    /// A decoded texture without touching the recency order, so several can
    /// be borrowed for one frame.
    pub fn peek(&self, path: &Path) -> Option<&Texture<'a>> {
        self.textures
            .iter()
            .find(|(cached, _)| cached == path)
            .and_then(|(_, texture)| texture.as_ref())
    }
    /// Whether `path` was loaded (or found missing) and is still kept.
    pub fn has(&self, path: &Path) -> bool {
        self.textures.iter().any(|(cached, _)| cached == path)
    }
    /// The decoded bytes `path` holds: 0 when it was found missing, None
    /// while it is not loaded.
    pub fn bytes(&self, path: &Path) -> Option<u64> {
        let (_, texture) = self.textures.iter().find(|(cached, _)| cached == path)?;
        Some(texture.as_ref().map_or(0, |t| {
            let q = t.query();
            u64::from(q.width) * u64::from(q.height) * 4
        }))
    }
    pub fn get(&mut self, path: &PathBuf) -> Option<&Texture<'a>> {
        self.get_mut(path).map(|texture| &*texture)
    }
    pub fn get_mut(&mut self, path: &PathBuf) -> Option<&mut Texture<'a>> {
        let index = self
            .textures
            .iter()
            .position(|(cached, _)| cached == path)?;
        let entry = self.textures.remove(index)?;
        self.textures.push_back(entry);
        self.textures.back_mut()?.1.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_removes_legacy_files_but_preserves_sized_thumbnails_and_directories() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("thumbs");
        cleanup_thumbnails(&cache);
        fs::create_dir(&cache).unwrap();
        let keep = [
            "0123456789abcdef-0-1x1.png",
            "abcdef0123456789-1700000000000000000-210x280.png",
            "abcdef0123456789-1700000000000000000-40x32.png",
        ];
        let remove = [
            "0123456789abcdef-1700000000000000000.png",
            "0123456789abcdef-1700000000000000000.size",
            "0123456789abcdef-1700000000000000000.png.size",
            "0123456789abcdef-0-0x280.png",
            "0123456789abcdef-0-40x0.png",
            "0123456789abcdef-0-40x32.png.size",
            "0123456789abcdef-0-+40x32.png",
            "0123456789abcdeg-0-40x32.png",
            "0123456789abcdef--40x32.png",
            "not-a-thumbnail.png",
        ];
        for name in keep.iter().chain(&remove) {
            fs::write(cache.join(name), b"cache").unwrap();
        }
        let nested = cache.join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("legacy.size"), b"untouched").unwrap();
        cleanup_thumbnails(&cache);
        for name in keep {
            assert!(cache.join(name).is_file(), "removed {name}");
        }
        for name in remove {
            assert!(!cache.join(name).exists(), "retained {name}");
        }
        assert!(nested.join("legacy.size").is_file());
        cleanup_thumbnails(&cache);
        assert_eq!(fs::read_dir(cache).unwrap().count(), 4);
    }
    #[test]
    fn svg_covers_are_drawn_in_their_own_colours() {
        let dir = tempfile::tempdir().unwrap();
        let svg = dir.path().join("module.svg");
        fs::write(
            &svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#ff0000"/></svg>"##,
        )
        .unwrap();
        let thumb = load_thumbnail(&dir.path().join("cache"), &svg, 200, 200).unwrap();
        assert_eq!((thumb.width, thumb.height), (200, 100));
        assert_eq!(&thumb.rgba[..4], &[255, 0, 0, 255]);
    }

    /// A tall, thin drawing (Canvas's gradient strip is 10 by 2000) is
    /// drawn `SVG_SIDE` on its longer side: drawn that wide instead, the
    /// strip took 1024 by 204800 pixels, 800 MiB on a 1 GB console.
    #[test]
    fn a_tall_drawing_stays_within_the_drawing_side() {
        let dir = tempfile::tempdir().unwrap();
        let svg = dir.path().join("strip").with_extension("svg");
        fs::write(
            &svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 100" width="10mm" height="100mm"><rect width="10" height="100" fill="#000000"/></svg>"##,
        )
        .unwrap();
        let drawn = decode(&svg, 16384, 16384).unwrap();
        assert_eq!(
            drawn.height(),
            SVG_SIDE,
            "{}x{}",
            drawn.width(),
            drawn.height()
        );
        assert!(drawn.width() <= SVG_SIDE / 10 + 1, "{}", drawn.width());
        let thumb = load_thumbnail(&dir.path().join("cache"), &svg, 200, 200).unwrap();
        assert!(thumb.width.max(thumb.height) <= 200);
    }

    #[test]
    fn pixel_art_grows_by_whole_multiples_without_smoothing() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("sprite").with_extension("png");
        let mut art = image::RgbaImage::from_pixel(4, 3, image::Rgba([0, 0, 0, 255]));
        art.put_pixel(0, 0, image::Rgba([255, 255, 255, 255]));
        art.save(&source).unwrap();
        let thumb = thumbnail(&dir.path().join("cache"), &source, (30, 30), (true, true)).unwrap();
        assert_eq!(
            (thumb.width, thumb.height),
            (28, 21),
            "seven times, the most that fits"
        );
        let pixel = |x: usize, y: usize| thumb.rgba[(y * 28 + x) * 4];
        assert_eq!(
            (pixel(6, 6), pixel(7, 6), pixel(6, 7)),
            (255, 0, 0),
            "hard edges"
        );
    }

    #[test]
    fn a_picture_within_its_box_is_never_enlarged() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("small").with_extension("png");
        image::RgbaImage::new(20, 10).save(&source).unwrap();
        let cache = dir.path().join("cache");
        let kept = thumbnail(&cache, &source, (100, 100), (false, false)).unwrap();
        assert_eq!((kept.width, kept.height), (20, 10));
        let grown = thumbnail(&cache, &source, (100, 100), (false, true)).unwrap();
        assert_eq!((grown.width, grown.height), (100, 50));
        let shrunk = thumbnail(&cache, &source, (10, 10), (false, false)).unwrap();
        assert_eq!((shrunk.width, shrunk.height), (10, 5));
    }
    /// A grid asks for the selection and twelve covers on each side; the
    /// Tools of a console with many emulators list more than the cache
    /// used to hold, and every move reloaded the covers on screen.
    #[test]
    fn a_window_wider_than_the_cache_loads_once_and_moves_load_only_the_new() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let ui = crate::render::Ui::new(640, 480, true).unwrap();
        let creator = ui.canvas.texture_creator();
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<PathBuf> = (0..40)
            .map(|n| {
                let path = dir.path().join(format!("{n}.png"));
                image::RgbaImage::new(4, 4).save(&path).unwrap();
                path
            })
            .collect();
        let mut covers = CoverCache::new(&creator, dir.path().join("thumbs"), 8, 8);
        // The selection first, then its neighbours, as the launcher asks.
        let window = |cursor: usize| -> Vec<PathBuf> {
            std::iter::once(cursor)
                .chain(cursor.saturating_sub(12)..=cursor + 12)
                .map(|n| paths[n].clone())
                .collect()
        };
        let loads = |covers: &mut CoverCache, cursor: usize| {
            let wanted = window(cursor);
            let mut loads = 0;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            for _ in 0..200 {
                covers.request(&wanted);
                loads += usize::from(covers.poll());
                assert!(std::time::Instant::now() < deadline, "never settled");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(
                wanted.iter().all(|path| covers.has(path)),
                "every cover asked for is kept"
            );
            loads
        };
        assert!(loads(&mut covers, 12) > 0, "the first window loads");
        assert_eq!(loads(&mut covers, 12), 0, "a still window loads nothing");
        for cursor in 13..20 {
            assert_eq!(
                loads(&mut covers, cursor),
                1,
                "only the new one at {cursor}"
            );
            assert_eq!(loads(&mut covers, cursor), 0, "settled at {cursor}");
        }
    }
    /// A theme's screen asks for its own pictures and for those of the
    /// systems on either side. Together they passed what the cache holds,
    /// and one was read again from the card, decoded and sent to the GPU
    /// several times a second while nothing moved.
    #[test]
    fn a_screen_and_its_neighbours_load_once() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let ui = crate::render::Ui::new(640, 480, true).unwrap();
        let creator = ui.canvas.texture_creator();
        let dir = tempfile::tempdir().unwrap();
        let group = |name: &str, count: usize| -> Vec<Vec<PathBuf>> {
            (0..count)
                .map(|n| {
                    let path = dir.path().join(format!("{name}{n}.png"));
                    image::RgbaImage::new(4, 4).save(&path).unwrap();
                    vec![path]
                })
                .collect()
        };
        let (shown, near) = (group("shown", 7), group("near", 14));
        // 64 bytes each: everything fits, then only eight do.
        for budget in [u64::MAX, 8 * 64] {
            let mut covers = CoverCache::within(&creator, dir.path().join("thumbs"), (8, 8), false)
                .with_budget(budget);
            let mut still = 0;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while still < 100 {
                covers.request_around(&shown, &near);
                still = if covers.poll() { 0 } else { still + 1 };
                assert!(
                    std::time::Instant::now() < deadline,
                    "a still screen keeps loading (budget {budget})"
                );
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(
                shown.iter().all(|paths| covers.has(&paths[0])),
                "what is on screen stays (budget {budget})"
            );
            let kept = near.iter().filter(|paths| covers.has(&paths[0])).count();
            assert_eq!(kept, if budget == u64::MAX { 14 } else { 1 });
        }
    }
    #[test]
    fn theme_pictures_stay_small_and_within_the_budget() {
        let dir = tempfile::tempdir().unwrap();
        let huge = dir.path().join("huge").with_extension("png");
        image::RgbaImage::new(THEME_SIDE + 1, 2)
            .save(&huge)
            .unwrap();
        assert!(
            thumbnail(dir.path(), &huge, (0, 0), (true, true)).is_err(),
            "refused"
        );
        let fine = dir.path().join("fine").with_extension("png");
        image::RgbaImage::new(64, 32).save(&fine).unwrap();
        let kept = thumbnail(dir.path(), &fine, (0, 0), (true, true)).unwrap();
        assert_eq!((kept.width, kept.height), (64, 32), "drawn as it is");
        assert_eq!(overflow(&[10, 10, 10], 64, 100, 1), 0);
        assert_eq!(overflow(&[10, 10, 10], 2, 100, 1), 1, "capacity");
        assert_eq!(overflow(&[40, 30, 30], 64, 50, 1), 2, "the oldest go first");
        assert_eq!(overflow(&[500], 64, 64, 1), 0, "the newest always stays");
        // A screen whose pictures pass the budget keeps them all; only
        // what it no longer shows goes.
        assert_eq!(
            overflow(&[40, 30, 30, 30], 64, 50, 3),
            1,
            "what is shown stays"
        );
    }
}
