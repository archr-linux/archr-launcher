//! Covers (F034, F036): a picture beside the file (`<name>.jpg/.png`, then
//! `cover`, `folder`, `front`) beats the embedded one (ID3v2 APIC/PIC,
//! FLAC PICTURE, MP4 `covr`, Ogg/Opus METADATA_BLOCK_PICTURE). Pictures
//! over [`MAX_PICTURE_BYTES`] are passed over without being read, and
//! every picture is decoded at the size it is shown.
//!
//! [`CoverCache`] decodes on a worker thread (a queue of
//! [`COVER_QUEUE`] asks; asks the focus left behind are dropped) and keeps
//! a fixed number of textures, freed as they are evicted. SDL textures are
//! made on the render thread only, a few per frame.
use super::tags::{self, PicFormat, PicSpan};
use crate::layout::{Class, Metrics};
use sdl2::pixels::PixelFormatEnum;
use sdl2::render::{BlendMode, ScaleMode, Texture, TextureCreator};
use sdl2::video::WindowContext;
use std::collections::{HashSet, VecDeque};
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};

/// Pictures (side-car files and embedded ones) larger than this are
/// ignored, unread.
pub const MAX_PICTURE_BYTES: usize = 8 * 1024 * 1024;
/// Most bytes one decode may allocate (a 4000x4000 RGBA picture): a
/// bigger picture shows no cover rather than taking the memory.
const MAX_DECODE_ALLOC: u64 = 64 * 1024 * 1024;

/// Where a file's cover comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoverSource {
    Sidecar(PathBuf),
    Embedded,
}

/// The folder names, in KPlayer's order.
const FOLDER_NAMES: [&str; 3] = ["cover", "folder", "front"];
/// Each name is tried as written by hand, by cameras and by stores.
const EXTS: [&str; 6] = ["jpg", "png", "jpeg", "JPG", "PNG", "JPEG"];

/// The cover of `audio`: its own `<name>.jpg/.png`, then
/// `cover`/`folder`/`front` in its folder, then the embedded picture.
/// Only file names are looked up (no folder listing); embedded pictures
/// are found by their headers.
pub fn find_cover(audio: &Path) -> Option<CoverSource> {
    sidecar(audio)
        .map(CoverSource::Sidecar)
        .or_else(|| has_embedded(audio).then_some(CoverSource::Embedded))
}

fn sidecar(audio: &Path) -> Option<PathBuf> {
    let dir = audio.parent()?;
    let usable = |p: &Path| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= MAX_PICTURE_BYTES as u64)
    };
    let mut name = OsString::new();
    let mut try_name = |stem: &std::ffi::OsStr, ext: &str| {
        name.clear();
        name.push(stem);
        name.push(".");
        name.push(ext);
        let p = dir.join(&name);
        usable(&p).then_some(p)
    };
    if let Some(stem) = audio.file_stem() {
        if let Some(p) = EXTS.iter().find_map(|e| try_name(stem, e)) {
            return Some(p);
        }
    }
    for base in FOLDER_NAMES {
        let mut capital = base.to_string();
        capital[..1].make_ascii_uppercase();
        for stem in [base.to_string(), capital, base.to_ascii_uppercase()] {
            if let Some(p) = EXTS.iter().find_map(|e| try_name(stem.as_ref(), e)) {
                return Some(p);
            }
        }
    }
    None
}

/// Decodes the cover from `src` fitted inside `max_side` x `max_side`
/// (its shape kept, never enlarged). None when there is no picture, it is
/// over the cap, or it does not decode.
pub fn load_cover(src: &CoverSource, audio: &Path, max_side: u32) -> Option<image::RgbaImage> {
    let max_side = max_side.max(1);
    match src {
        CoverSource::Sidecar(path) => {
            let file = File::open(path).ok()?;
            if file.metadata().ok()?.len() > MAX_PICTURE_BYTES as u64 {
                return None;
            }
            decode(BufReader::new(file), max_side, path)
        }
        CoverSource::Embedded => {
            let bytes = embedded_bytes(audio)?;
            decode(Cursor::new(bytes), max_side, audio)
        }
    }
}

/// The cover of `audio`, at most `side` px a side (never enlarged), written
/// as a PNG at `out` through a temporary file renamed over it: the
/// mini-player card's thumbnail (`archr-player --thumb`, read by
/// archr-osd). False, and nothing written, when the song has no usable
/// cover.
pub fn write_thumbnail(audio: &Path, side: u32, out: &Path) -> io::Result<bool> {
    match cover_image(audio, side.clamp(1, 512)) {
        Some(img) => save_thumbnail(&img, out).map(|()| true),
        None => Ok(false),
    }
}

/// A picture held in memory (a remote cover), decoded through the capped
/// decoder at most `side` px a side and written as [`write_thumbnail`]
/// does. False, and nothing written, when it is not a usable picture.
pub fn write_thumbnail_from_bytes(bytes: &[u8], side: u32, out: &Path) -> io::Result<bool> {
    match decode_bytes(bytes, side.clamp(1, 512)) {
        Some(img) => save_thumbnail(&img, out).map(|()| true),
        None => Ok(false),
    }
}

/// The largest cover `--thumb-url` downloads (Spotify's "large" covers
/// are about 100 KB).
pub const MAX_THUMB_URL_BYTES: u64 = 2 * 1024 * 1024;

/// How long `--thumb-url` waits for Spotify's server (archr-osd kills the
/// helper at 5 s).
pub const THUMB_URL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(4);

/// Where Spotify's covers live (Soloist reports `i.scdn.co`; playlists'
/// mosaics and some artwork come from the others): the only hosts
/// `--thumb-url` fetches from, over https.
pub const SPOTIFY_COVER_HOSTS: &[&str] = &[
    "i.scdn.co",
    "mosaic.scdn.co",
    "image-cdn-ak.spotifycdn.com",
    "image-cdn-fa.spotifycdn.com",
];

/// Whether `--thumb-url` may fetch `url`: https on a Spotify cover host,
/// a plain host (no userinfo, port or odd characters).
pub fn thumb_url_ok(url: &str) -> bool {
    archr_scraper::trusted_on(url, SPOTIFY_COVER_HOSTS)
}

/// The mini-player card's Spotify cover (s35, `archr-player --thumb-url`):
/// fetched from Spotify's server (at most [`MAX_THUMB_URL_BYTES`]) and
/// written as [`write_thumbnail_from_bytes`] does. A URL off
/// [`thumb_url_ok`] is refused (`InvalidInput`) before any request; a
/// failed download or a body that is not a picture is false, nothing
/// written.
pub fn write_thumbnail_from_url(
    http: &dyn archr_scraper::Http,
    url: &str,
    side: u32,
    out: &Path,
) -> io::Result<bool> {
    if !thumb_url_ok(url) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a Spotify cover URL",
        ));
    }
    // Given up before archr-osd kills the helper (5 s), so curl is
    // stopped and its scratch file removed rather than left behind.
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let late = std::sync::Arc::clone(&cancel);
    std::thread::spawn(move || {
        std::thread::sleep(THUMB_URL_TIMEOUT);
        late.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let Ok(answer) = http.get(url, MAX_THUMB_URL_BYTES, &cancel) else {
        return Ok(false);
    };
    if answer.status != 200 || answer.body.len() as u64 > MAX_THUMB_URL_BYTES {
        return Ok(false);
    }
    write_thumbnail_from_bytes(&answer.body, side, out)
}

/// Writes `img` as a PNG at `out` through a temporary file renamed over it.
fn save_thumbnail(img: &image::RgbaImage, out: &Path) -> io::Result<()> {
    let mut tmp = out.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let written = img
        .save_with_format(&tmp, image::ImageFormat::Png)
        .map_err(io::Error::other)
        .and_then(|()| std::fs::rename(&tmp, out));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// The cover thread's job: the cover of `audio` fitted in `max_side` and
/// its palette, then the heap's free pages back to the kernel
/// (`malloc_trim`): a decode allocates the whole picture (up to
/// [`MAX_DECODE_ALLOC`]) and frees it at once.
pub fn decode_job(audio: &Path, max_side: u32) -> (Option<image::RgbaImage>, Option<Palette>) {
    let image = cover_image(audio, max_side);
    let palette = image.as_ref().and_then(palette);
    archr_playerd::mem::trim();
    (image, palette)
}

/// A picture held in memory (remote art: logos, posters) fitted in
/// `max_side`, through the same capped decoder as covers, then the heap's
/// free pages back to the kernel.
pub fn decode_bytes(bytes: &[u8], max_side: u32) -> Option<image::RgbaImage> {
    let image = decode(Cursor::new(bytes), max_side.max(1), Path::new("remote art"));
    archr_playerd::mem::trim();
    image
}

/// Finds and decodes in one pass (the worker's job): an embedded picture
/// is read once.
fn cover_image(audio: &Path, max_side: u32) -> Option<image::RgbaImage> {
    match sidecar(audio) {
        Some(path) => load_cover(&CoverSource::Sidecar(path), audio, max_side),
        None => load_cover(&CoverSource::Embedded, audio, max_side),
    }
}

fn decode<R: io::BufRead + Seek>(
    reader: R,
    max_side: u32,
    what: &Path,
) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::new(reader).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    let picture = reader
        .decode()
        .map_err(|e| log::debug!("cover of {}: {e}", what.display()))
        .ok()?;
    let picture = if picture.width() > max_side || picture.height() > max_side {
        picture.thumbnail(max_side, max_side)
    } else {
        picture
    };
    Some(picture.into_rgba8())
}

fn lower_ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

const MP4: [&str; 5] = ["m4a", "m4b", "mp4", "m4v", "mov"];
const OGG: [&str; 3] = ["ogg", "oga", "opus"];

/// Whether `audio` carries a picture within the cap: by the headers for
/// ID3v2, FLAC and MP4; Ogg comments hold their picture inline, so there
/// it is read.
fn has_embedded(audio: &Path) -> bool {
    let ext = lower_ext(audio);
    if MP4.contains(&ext.as_str()) {
        return mp4_cover(audio).ok().flatten().is_some();
    }
    if OGG.contains(&ext.as_str()) {
        return tags::lofty_picture(audio, MAX_PICTURE_BYTES).is_some();
    }
    match tags::picture_spans(audio) {
        Ok(spans) => spans.iter().any(|s| s.len <= MAX_PICTURE_BYTES as u64),
        Err(_) => false,
    }
}

/// The embedded picture's bytes (the front cover when there are several),
/// reading the picture alone.
fn embedded_bytes(audio: &Path) -> Option<Vec<u8>> {
    let ext = lower_ext(audio);
    if MP4.contains(&ext.as_str()) {
        let (start, len) = mp4_cover(audio).ok()??;
        let mut f = File::open(audio).ok()?;
        f.seek(SeekFrom::Start(start)).ok()?;
        return read_n(&mut f, len).ok();
    }
    if OGG.contains(&ext.as_str()) {
        return tags::lofty_picture(audio, MAX_PICTURE_BYTES);
    }
    let spans = tags::picture_spans(audio).ok()?;
    let spans: Vec<PicSpan> = spans
        .into_iter()
        .filter(|s| s.len <= MAX_PICTURE_BYTES as u64)
        .collect();
    if spans.is_empty() {
        return None;
    }
    // Frames kept unsynchronised, compressed or encrypted are left to
    // lofty, which undoes that (rare; their size was checked above).
    if spans.iter().any(|s| !s.plain) {
        return tags::lofty_picture(audio, MAX_PICTURE_BYTES);
    }
    let mut f = File::open(audio).ok()?;
    let chosen = if spans.len() == 1 {
        spans[0]
    } else {
        // The picture type sits in the first bytes of each body.
        *spans
            .iter()
            .find(|s| {
                let mut head = [0u8; 160];
                let n = s.len.min(head.len() as u64) as usize;
                f.seek(SeekFrom::Start(s.start)).is_ok()
                    && f.read_exact(&mut head[..n]).is_ok()
                    && picture_type(s.format, &head[..n]) == Some(3)
            })
            .unwrap_or(&spans[0])
    };
    f.seek(SeekFrom::Start(chosen.start)).ok()?;
    let body = read_n(&mut f, chosen.len).ok()?;
    let at = data_offset(chosen.format, &body)?;
    let mut body = body;
    body.drain(..at);
    (!body.is_empty()).then_some(body)
}

fn read_n(f: &mut File, len: u64) -> io::Result<Vec<u8>> {
    if len > MAX_PICTURE_BYTES as u64 {
        return Err(io::Error::other("picture over the cap"));
    }
    let mut out = vec![0u8; len as usize];
    f.read_exact(&mut out)?;
    Ok(out)
}

/// The picture type of an APIC/PIC/FLAC body (3 is the front cover).
fn picture_type(format: PicFormat, b: &[u8]) -> Option<u8> {
    match format {
        PicFormat::Flac => b
            .get(..4)
            .map(|t| u32::from_be_bytes([t[0], t[1], t[2], t[3]]) as u8),
        PicFormat::Pic => b.get(4).copied(),
        PicFormat::Apic => {
            let mime_end = 1 + b.get(1..)?.iter().position(|&c| c == 0)?;
            b.get(mime_end + 1).copied()
        }
    }
}

/// Where the image data starts in an APIC/PIC/FLAC body.
fn data_offset(format: PicFormat, b: &[u8]) -> Option<usize> {
    let be32 = |at: usize| {
        b.get(at..at + 4)
            .map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]) as usize)
    };
    match format {
        PicFormat::Flac => {
            let mime = be32(4)?;
            let desc_at = 8usize.checked_add(mime)?;
            let desc = be32(desc_at)?;
            let len_at = desc_at.checked_add(4 + desc + 16)?;
            let len = be32(len_at)?;
            let at = len_at + 4;
            (at.checked_add(len)? <= b.len()).then_some(at)
        }
        PicFormat::Apic | PicFormat::Pic => {
            let encoding = *b.first()?;
            let type_at = if format == PicFormat::Pic {
                4
            } else {
                1 + b.get(1..)?.iter().position(|&c| c == 0)? + 1
            };
            let desc_at = type_at + 1;
            let desc = b.get(desc_at..)?;
            let end = if encoding == 1 || encoding == 2 {
                // UTF-16: a 16-bit zero on a character boundary.
                (0..desc.len().saturating_sub(1))
                    .step_by(2)
                    .find(|&i| desc[i] == 0 && desc[i + 1] == 0)?
                    + 2
            } else {
                desc.iter().position(|&c| c == 0)? + 1
            };
            Some(desc_at + end)
        }
    }
}

/// The first `covr` picture of an MP4 file (moov/udta/meta/ilst/covr/data),
/// found by walking atom headers: a few hundred bytes read.
fn mp4_cover(path: &Path) -> io::Result<Option<(u64, u64)>> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut range = (0, len);
    for (depth, name) in [b"moov", b"udta", b"meta", b"ilst", b"covr", b"data"]
        .iter()
        .enumerate()
    {
        let Some((mut start, end)) = mp4_child(&mut f, range, name)? else {
            return Ok(None);
        };
        if depth == 2 {
            // `meta` is a full box (version and flags first), except in
            // QuickTime files, where `hdlr` follows at once.
            let mut peek = [0u8; 8];
            f.seek(SeekFrom::Start(start))?;
            f.read_exact(&mut peek)?;
            if &peek[4..8] != b"hdlr" {
                start += 4;
            }
        }
        range = (start, end);
    }
    // `data`: a type and a locale, then the picture.
    let (start, end) = (range.0 + 8, range.1);
    if end <= start || end - start > MAX_PICTURE_BYTES as u64 {
        return Ok(None);
    }
    Ok(Some((start, end - start)))
}

/// The body of the first child atom `name` within `range`.
fn mp4_child(f: &mut File, range: (u64, u64), name: &[u8; 4]) -> io::Result<Option<(u64, u64)>> {
    let (mut pos, end) = range;
    for _ in 0..256 {
        if pos + 8 > end {
            break;
        }
        let mut h = [0u8; 8];
        f.seek(SeekFrom::Start(pos))?;
        f.read_exact(&mut h)?;
        let mut size = u64::from(u32::from_be_bytes([h[0], h[1], h[2], h[3]]));
        let mut header = 8;
        if size == 1 {
            let mut big = [0u8; 8];
            f.read_exact(&mut big)?;
            size = u64::from_be_bytes(big);
            header = 16;
        } else if size == 0 {
            size = end - pos;
        }
        if size < header || pos + size > end {
            break;
        }
        if &h[4..8] == name {
            return Ok(Some((pos + header, pos + size)));
        }
        pos += size;
    }
    Ok(None)
}

/// Asks waiting for the worker; a new ask drops the ones it no longer
/// holds, and no more than this many wait.
pub const COVER_QUEUE: usize = 8;
/// Textures made per poll: each is an upload on the render thread.
const UPLOADS_PER_POLL: usize = 2;
/// The biggest music cover of the mock-ups (Now Playing, `cover(.., 236)`)
/// in reference pixels; the cache's side cap at each screen's scale.
const LARGEST_COVER: f32 = 236.;
/// Whatever the scale, no cover texture is bigger than this.
pub const MAX_SIDE: u32 = 512;

/// One cover at one size: the audio file and the side asked for.
type Key = (PathBuf, u32);

struct Queue {
    jobs: VecDeque<(Key, u64)>,
    closed: bool,
}

struct Done {
    key: Key,
    generation: u64,
    image: Option<image::RgbaImage>,
    palette: Option<Palette>,
}

/// Three colours of a cover for the wash behind the player (`lib.js`
/// `wash`: base, figure, third): its average, its most vivid part and
/// the part most unlike that one.
pub type Palette = [[u8; 3]; 3];

/// The [`Palette`] of a decoded cover, from an 8x8 grid of its averages
/// (fine enough for a figure's own colour to fill some cells).
pub fn palette(img: &image::RgbaImage) -> Option<Palette> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    const GRID: u32 = 8;
    let mut cells = [[0f32; 3]; (GRID * GRID) as usize];
    let mut all = [0f32; 3];
    for gy in 0..GRID {
        for gx in 0..GRID {
            let (x0, x1) = (
                gx * w / GRID,
                ((gx + 1) * w / GRID).max(gx * w / GRID + 1).min(w),
            );
            let (y0, y1) = (
                gy * h / GRID,
                ((gy + 1) * h / GRID).max(gy * h / GRID + 1).min(h),
            );
            let mut sum = [0f32; 3];
            let mut n = 0f32;
            // Every other pixel: enough for an average.
            for y in (y0..y1).step_by(2) {
                for x in (x0..x1).step_by(2) {
                    let p = img.get_pixel(x, y).0;
                    for c in 0..3 {
                        sum[c] += f32::from(p[c]);
                    }
                    n += 1.;
                }
            }
            let cell = &mut cells[(gy * GRID + gx) as usize];
            for c in 0..3 {
                cell[c] = sum[c] / n.max(1.);
                all[c] += cell[c] / (GRID * GRID) as f32;
            }
        }
    }
    // Vivid: saturated and bright (HSV's s times v).
    let vivid = |c: &[f32; 3]| {
        let max = c[0].max(c[1]).max(c[2]);
        let min = c[0].min(c[1]).min(c[2]);
        (max - min) / 255. * (max / 255.)
    };
    let distance = |a: &[f32; 3], b: &[f32; 3]| {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    let figure = cells
        .iter()
        .max_by(|a, b| vivid(a).total_cmp(&vivid(b)))
        .copied()
        .unwrap_or(all);
    let third = cells
        .iter()
        .max_by(|a, b| {
            let score = |c: &[f32; 3]| distance(c, &figure) * (0.25 + vivid(c));
            score(a).total_cmp(&score(b))
        })
        .copied()
        .unwrap_or(all);
    let byte = |c: [f32; 3]| c.map(|v| v.round().clamp(0., 255.) as u8);
    Some([byte(all), byte(figure), byte(third)])
}

struct Slot<'a> {
    key: Key,
    /// None: the file has no cover (kept, so it is not looked up again).
    texture: Option<Texture<'a>>,
    palette: Option<Palette>,
    bytes: u64,
}

/// Decoded covers as textures, least recently asked first out: at most
/// 48 (Small and Square screens) or 64 (Large), and at most `budget`
/// bytes. An evicted texture is destroyed at once.
pub struct CoverCache<'a, T = WindowContext> {
    creator: &'a TextureCreator<T>,
    shared: Arc<(Mutex<Queue>, Condvar)>,
    ready: Receiver<Done>,
    /// Queued or being decoded.
    pending: HashSet<Key>,
    slots: VecDeque<Slot<'a>>,
    /// The last ask, in its order (the focus first).
    asked: Vec<Key>,
    generation: u64,
    capacity: usize,
    budget: u64,
    max_side: u32,
    bytes: u64,
}

impl<T> Drop for CoverCache<'_, T> {
    /// The worker ends with its cache.
    fn drop(&mut self) {
        let (lock, signal) = &*self.shared;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        signal.notify_all();
    }
}

impl<'a, T> CoverCache<'a, T> {
    /// A cache for a screen of metrics `m`: its bound and side cap follow
    /// the size class.
    pub fn new(creator: &'a TextureCreator<T>, m: &Metrics) -> Self {
        let (capacity, budget) = match m.class {
            Class::Small | Class::Square => (48, 12 << 20),
            Class::Large => (64, 24 << 20),
        };
        let shared = Arc::new((
            Mutex::new(Queue {
                jobs: VecDeque::new(),
                closed: false,
            }),
            Condvar::new(),
        ));
        let (done, ready) = mpsc::sync_channel(COVER_QUEUE);
        let worker = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name("covers".into())
            .spawn(move || {
                let (lock, signal) = &*worker;
                loop {
                    let (key, generation) = {
                        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if q.closed {
                                return;
                            }
                            if let Some(job) = q.jobs.pop_front() {
                                break job;
                            }
                            q = signal.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    let (image, palette) = decode_job(&key.0, key.1);
                    let sent = done.send(Done {
                        key,
                        generation,
                        image,
                        palette,
                    });
                    if sent.is_err() {
                        return;
                    }
                }
            });
        if let Err(e) = spawned {
            log::warn!("cover thread: {e}");
        }
        CoverCache {
            creator,
            shared,
            ready,
            pending: HashSet::new(),
            slots: VecDeque::new(),
            asked: Vec::new(),
            generation: 0,
            capacity,
            budget,
            max_side: (m.px(LARGEST_COVER) as u32).clamp(1, MAX_SIDE),
            bytes: 0,
        }
    }

    /// Asks for the covers of `audios` at `side` (clamped to
    /// [`CoverCache::max_side`]), the focused one first. Call it every
    /// frame: an unchanged ask costs a comparison. Asks still waiting that
    /// this one does not hold are dropped.
    pub fn request(&mut self, audios: &[PathBuf], side: u32) {
        let side = side.clamp(1, self.max_side);
        let same = self.asked.len() == audios.len()
            && self
                .asked
                .iter()
                .zip(audios)
                .all(|(k, a)| k.1 == side && k.0 == *a);
        if same {
            return;
        }
        self.asked.clear();
        self.asked.extend(audios.iter().map(|a| (a.clone(), side)));
        // What is asked again is the most recent.
        for key in &self.asked {
            if let Some(at) = self.slots.iter().position(|s| s.key == *key) {
                if let Some(slot) = self.slots.remove(at) {
                    self.slots.push_back(slot);
                }
            }
        }
        {
            let (lock, _) = &*self.shared;
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            let asked = &self.asked;
            let pending = &mut self.pending;
            q.jobs.retain(|(key, _)| {
                let keep = asked.contains(key);
                if !keep {
                    pending.remove(key);
                }
                keep
            });
        }
        self.top_up();
    }

    /// Queues what the last ask lacks, while there is room.
    fn top_up(&mut self) {
        let (lock, signal) = &*self.shared;
        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut added = false;
        for key in &self.asked {
            if q.jobs.len() >= COVER_QUEUE {
                break;
            }
            if self.pending.contains(key) || self.slots.iter().any(|s| s.key == *key) {
                continue;
            }
            self.pending.insert(key.clone());
            q.jobs.push_back((key.clone(), self.generation));
            added = true;
        }
        drop(q);
        if added {
            signal.notify_one();
        }
    }

    /// Turns decoded covers into textures (a few per call); true when
    /// something new can be drawn.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        let mut received = false;
        for _ in 0..UPLOADS_PER_POLL {
            let Ok(done) = self.ready.try_recv() else {
                break;
            };
            received = true;
            if done.generation != self.generation {
                continue;
            }
            self.pending.remove(&done.key);
            let texture = done.image.and_then(|img| self.upload(&img));
            let bytes = texture.as_ref().map_or(0, |t| {
                let q = t.query();
                u64::from(q.width) * u64::from(q.height) * 4
            });
            if let Some(at) = self.slots.iter().position(|s| s.key == done.key) {
                if let Some(old) = self.slots.remove(at) {
                    self.bytes -= old.bytes;
                }
            }
            self.slots.push_back(Slot {
                key: done.key,
                texture,
                palette: done.palette,
                bytes,
            });
            self.bytes += bytes;
            while self.slots.len() > self.capacity
                || (self.bytes > self.budget && self.slots.len() > 1)
            {
                if let Some(old) = self.slots.pop_front() {
                    self.bytes -= old.bytes;
                }
            }
            changed = true;
        }
        if received {
            self.top_up();
        }
        changed
    }

    fn upload(&self, img: &image::RgbaImage) -> Option<Texture<'a>> {
        let mut texture = self
            .creator
            .create_texture_static(PixelFormatEnum::RGBA32, img.width(), img.height())
            .map_err(|e| log::warn!("cover texture: {e}"))
            .ok()?;
        texture
            .update(None, img.as_raw(), img.width() as usize * 4)
            .map_err(|e| log::warn!("cover upload: {e}"))
            .ok()?;
        texture.set_blend_mode(BlendMode::Blend);
        texture.set_scale_mode(ScaleMode::Linear);
        Some(texture)
    }

    /// The cover of `audio` at `side`, when decoded; never touches the
    /// order, so several can be borrowed in one frame.
    pub fn get(&self, audio: &Path, side: u32) -> Option<&Texture<'a>> {
        let side = side.clamp(1, self.max_side);
        self.slots
            .iter()
            .find(|s| s.key.1 == side && s.key.0 == audio)
            .and_then(|s| s.texture.as_ref())
    }

    /// The cover of `audio` at whatever side it was decoded (the footer's
    /// small art reuses the screen's), the largest first.
    pub fn any(&self, audio: &Path) -> Option<&Texture<'a>> {
        self.slots
            .iter()
            .filter(|s| s.key.0 == audio)
            .max_by_key(|s| s.key.1)
            .and_then(|s| s.texture.as_ref())
    }

    /// The colours of the cover of `audio`, decoded at any side.
    pub fn palette(&self, audio: &Path) -> Option<Palette> {
        self.slots
            .iter()
            .filter(|s| s.key.0 == audio)
            .find_map(|s| s.palette)
    }

    /// Whether `audio` at `side` was decoded or found to have no cover.
    pub fn has(&self, audio: &Path, side: u32) -> bool {
        let side = side.clamp(1, self.max_side);
        self.slots
            .iter()
            .any(|s| s.key.1 == side && s.key.0 == audio)
    }

    /// Forgets every cover (the library changed on disk); what is being
    /// decoded now is ignored when it arrives.
    pub fn clear(&mut self) {
        self.slots.clear();
        self.bytes = 0;
        self.asked.clear();
        self.pending.clear();
        self.generation += 1;
        let (lock, _) = &*self.shared;
        lock.lock().unwrap_or_else(|e| e.into_inner()).jobs.clear();
    }

    /// Nothing asked for is still waiting or decoding.
    pub fn idle(&self) -> bool {
        self.pending.is_empty()
    }
    /// Asks waiting for the worker (at most [`COVER_QUEUE`]).
    pub fn queued(&self) -> usize {
        let (lock, _) = &*self.shared;
        lock.lock().unwrap_or_else(|e| e.into_inner()).jobs.len()
    }
    /// Covers kept, "no cover" results included.
    pub fn len(&self) -> usize {
        self.slots.len()
    }
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
    /// Decoded bytes the textures hold.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn capacity(&self) -> usize {
        self.capacity
    }
    pub fn budget(&self) -> u64 {
        self.budget
    }
    /// The biggest side a cover is decoded at on this screen.
    pub fn max_side(&self) -> u32 {
        self.max_side
    }
}
