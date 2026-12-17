//! Remote art (F088): station logos, channel logos and posters from URLs.
//! Fetched through [`Net`] (disk cache, stale copies offline) on [`Jobs`]'
//! workers, JPEG and PNG only, at most [`ART_MAX_DOWNLOAD`] bytes and
//! [`ART_MAX_SIDE`] px a side, decoded by the covers' capped decoder at the
//! size drawn. The textures are a bounded set ([`ART_ENTRIES`],
//! [`ART_BYTES`]), least recently drawn out; at most [`UPLOADS_PER_POLL`]
//! are made per frame, on the render thread. A URL must pass
//! `net::public_url` (no LAN, loopback or file addresses from remote data).
use crate::library::covers;
use crate::net::{public_url, Jobs, Net};
use sdl2::pixels::PixelFormatEnum;
use sdl2::render::{BlendMode, ScaleMode, Texture, TextureCreator};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

/// Textures kept.
pub const ART_ENTRIES: usize = 64;
/// Decoded bytes the textures may hold.
pub const ART_BYTES: usize = 16 * 1024 * 1024;
/// A picture bigger than this is not downloaded (F088).
pub const ART_MAX_DOWNLOAD: u64 = 2 * 1024 * 1024;
/// A picture wider or taller than this is not decoded.
pub const ART_MAX_SIDE: u32 = 2048;
/// The biggest side art is drawn at (a 1024x768 poster box fits).
pub const ART_DRAW_SIDE: u32 = 512;
/// Logos change seldom: a week in the disk cache before asking again.
pub const ART_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
/// Textures made per [`RemoteArt::poll`].
pub const UPLOADS_PER_POLL: usize = 2;

type Key = (String, u32);

struct Slot<'a> {
    key: Key,
    /// None: refused or failed (kept, so it is asked once).
    texture: Option<Texture<'a>>,
    bytes: usize,
}

/// Pictures from URLs as textures, asked for while drawing.
pub struct RemoteArt<'a> {
    net: Arc<Net>,
    jobs: Jobs<Option<image::RgbaImage>>,
    /// Being fetched or decoded, by job key.
    asked: HashMap<u64, Key>,
    /// Decoded, waiting for an upload.
    ready: VecDeque<(Key, Option<image::RgbaImage>)>,
    slots: VecDeque<Slot<'a>>,
    bytes: usize,
}

impl<'a> RemoteArt<'a> {
    pub fn new(net: Arc<Net>) -> Self {
        RemoteArt {
            net,
            jobs: Jobs::new(),
            asked: HashMap::new(),
            ready: VecDeque::new(),
            slots: VecDeque::new(),
            bytes: 0,
        }
    }

    /// The picture at `url` fitted in `side` x `side` (clamped to
    /// [`ART_DRAW_SIDE`]). The first call asks for it; None until it is
    /// ready, and for good when it was refused. Call it every frame.
    pub fn get(&mut self, url: &str, side: u32) -> Option<&Texture<'a>> {
        self.request(url, side, false)
    }

    /// Also leave a small PNG in the bounded disk cache for the game overlay.
    pub fn get_logo(&mut self, url: &str, side: u32) -> Option<&Texture<'a>> {
        self.request(url, side, true)
    }

    fn request(&mut self, url: &str, side: u32, logo: bool) -> Option<&Texture<'a>> {
        let side = side.clamp(1, ART_DRAW_SIDE);
        if let Some(at) = self
            .slots
            .iter()
            .position(|s| s.key.1 == side && s.key.0 == url)
        {
            // Drawn again: the most recent.
            let slot = self.slots.remove(at)?;
            self.slots.push_back(slot);
            return self.slots.back().and_then(|s| s.texture.as_ref());
        }
        let job = job_key(url, side);
        if self.asked.contains_key(&job)
            || self.ready.iter().any(|(k, _)| k.1 == side && k.0 == url)
        {
            return None;
        }
        let key = (url.to_owned(), side);
        if !archr_scraper::well_formed_url(url) || !public_url(url) {
            self.keep(key, None);
            return None;
        }
        let net = Arc::clone(&self.net);
        let cancel = self.jobs.token();
        let owned = url.to_owned();
        // A full queue: asked again next frame.
        if self
            .jobs
            .spawn(job, move || load(&net, &owned, side, logo, &cancel))
        {
            self.asked.insert(job, key);
        }
        None
    }

    /// Takes what the workers finished and makes up to
    /// [`UPLOADS_PER_POLL`] textures; true when something new can be drawn.
    pub fn poll<T>(&mut self, creator: &'a TextureCreator<T>) -> bool {
        for (job, image) in self.jobs.poll() {
            if let Some(key) = self.asked.remove(&job) {
                self.ready.push_back((key, image));
            }
        }
        let mut changed = false;
        for _ in 0..UPLOADS_PER_POLL {
            let Some((key, image)) = self.ready.pop_front() else {
                break;
            };
            let texture = image.and_then(|img| upload(creator, &img));
            self.keep(key, texture);
            changed = true;
        }
        changed
    }

    fn keep(&mut self, key: Key, texture: Option<Texture<'a>>) {
        let bytes = texture.as_ref().map_or(0, |t| {
            let q = t.query();
            q.width as usize * q.height as usize * 4
        });
        self.slots.push_back(Slot {
            key,
            texture,
            bytes,
        });
        self.bytes += bytes;
        while self.slots.len() > ART_ENTRIES || (self.bytes > ART_BYTES && self.slots.len() > 1) {
            if let Some(old) = self.slots.pop_front() {
                self.bytes -= old.bytes;
            }
        }
    }

    /// Forgets every picture; what is in flight is ignored when it lands.
    pub fn clear(&mut self) {
        self.jobs.cancel_all();
        self.asked.clear();
        self.ready.clear();
        self.slots.clear();
        self.bytes = 0;
    }

    /// Whether `url` at `side` is kept (drawn or refused), without asking.
    pub fn contains(&self, url: &str, side: u32) -> bool {
        let side = side.clamp(1, ART_DRAW_SIDE);
        self.slots.iter().any(|s| s.key.1 == side && s.key.0 == url)
    }
    /// Nothing asked is still on its way.
    pub fn idle(&self) -> bool {
        self.asked.is_empty() && self.ready.is_empty()
    }
    /// The workers are still fetching or decoding.
    pub fn decoding(&self) -> bool {
        !self.jobs.idle()
    }
    pub fn len(&self) -> usize {
        self.slots.len()
    }
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
    /// Decoded bytes the textures hold.
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

fn job_key(url: &str, side: u32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    side.hash(&mut h);
    h.finish()
}

/// JPEG, PNG or WebP (news feeds send WebP thumbnails).
fn is_picture(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

/// Separate from the original download. The OSD never receives a URL
/// or opens an arbitrary path from a station list.
pub(crate) fn logo_key(url: &str) -> String {
    crate::net::file_name(&format!("panel-logo:{url}"))
}

/// A worker's job: fetch (cache first), check, decode at `side`.
fn load(
    net: &Net,
    url: &str,
    side: u32,
    logo: bool,
    cancel: &AtomicBool,
) -> Option<image::RgbaImage> {
    let got = net
        .get_valid(url, ART_TTL, ART_MAX_DOWNLOAD, false, cancel, &is_picture)
        .ok()?;
    let (w, h) = image::ImageReader::new(Cursor::new(&got.body))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if w > ART_MAX_SIDE || h > ART_MAX_SIDE {
        return None;
    }
    let img = covers::decode_bytes(&got.body, side)?;
    if logo {
        let key = logo_key(url);
        // A station often appears in both a list and a larger side card.
        // Keep one thumbnail at the same size whichever was drawn first.
        if net.read(&key, 65536).is_none_or(|old| old.age > got.age) {
            let Some(thumb) = covers::decode_bytes(&got.body, 96) else {
                return Some(img);
            };
            let mut png = Cursor::new(Vec::new());
            if thumb.write_to(&mut png, image::ImageFormat::Png).is_ok() {
                net.store(&key, png.get_ref());
            }
        }
    }
    Some(img)
}

fn upload<'a, T>(creator: &'a TextureCreator<T>, img: &image::RgbaImage) -> Option<Texture<'a>> {
    let mut texture = creator
        .create_texture_static(PixelFormatEnum::RGBA32, img.width(), img.height())
        .map_err(|e| log::warn!("art texture: {e}"))
        .ok()?;
    texture
        .update(None, img.as_raw(), img.width() as usize * 4)
        .map_err(|e| log::warn!("art upload: {e}"))
        .ok()?;
    texture.set_blend_mode(BlendMode::Blend);
    texture.set_scale_mode(ScaleMode::Linear);
    Some(texture)
}
