//! Covers (F034, F036): the side-car picture beats the embedded one, the
//! folder names, embedded pictures of every format, the 8 MB cap, decoding
//! at display size and the cache's fixed bound. Big pictures are made here,
//! in a temp dir, never committed.
use archr_player::layout::metrics;
use archr_player::library::covers::{
    find_cover, load_cover, write_thumbnail, write_thumbnail_from_url, CoverCache, CoverSource,
    MAX_PICTURE_BYTES, MAX_THUMB_URL_BYTES,
};
use archr_scraper::{Http, NetError, Response};
use sdl2::pixels::PixelFormatEnum;
use sdl2::surface::Surface;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::{Duration, Instant};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// A small synthetic picture (a gradient) written as `path`'s format.
fn picture(path: &Path, w: u32, h: u32) {
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, 96])
    });
    img.save(path).unwrap();
}

fn copy_fixture(name: &str, to: &Path) {
    fs::copy(fixtures().join(name), to).unwrap();
}

#[test]
fn sidecar_beats_embedded() {
    let t = tempfile::tempdir().unwrap();
    let song = t.path().join("Song.mp3");
    copy_fixture("id3v23.mp3", &song);
    // Embedded alone: found.
    assert!(matches!(find_cover(&song), Some(CoverSource::Embedded)));
    // A folder picture beats the embedded one.
    picture(&t.path().join("cover.png"), 16, 16);
    assert_eq!(
        find_cover(&song).map(sidecar),
        Some(t.path().join("cover.png"))
    );
    // The file's own name beats the folder's.
    picture(&t.path().join("Song.jpg"), 16, 16);
    assert_eq!(
        find_cover(&song).map(sidecar),
        Some(t.path().join("Song.jpg"))
    );
    let img = load_cover(&find_cover(&song).unwrap(), &song, 64).unwrap();
    assert_eq!((img.width(), img.height()), (16, 16));
}

fn sidecar(src: CoverSource) -> PathBuf {
    match src {
        CoverSource::Sidecar(p) => p,
        CoverSource::Embedded => panic!("embedded, not a side-car"),
    }
}

#[test]
fn folder_jpg_found() {
    let t = tempfile::tempdir().unwrap();
    let song = t.path().join("a.ogg");
    copy_fixture("tagged.ogg", &song);
    assert!(find_cover(&song).is_none());
    picture(&t.path().join("front.png"), 8, 8);
    assert_eq!(
        find_cover(&song).map(sidecar),
        Some(t.path().join("front.png"))
    );
    // cover > folder > front; names as cameras and stores write them.
    picture(&t.path().join("Folder.jpg"), 8, 8);
    assert_eq!(
        find_cover(&song).map(sidecar),
        Some(t.path().join("Folder.jpg"))
    );
    picture(&t.path().join("cover.jpg"), 8, 8);
    assert_eq!(
        find_cover(&song).map(sidecar),
        Some(t.path().join("cover.jpg"))
    );
    // A side-car that is not a picture loads as nothing, no panic.
    fs::write(t.path().join("a.jpg"), b"not a jpeg").unwrap();
    let src = find_cover(&song).unwrap();
    assert!(load_cover(&src, &song, 64).is_none());
}

#[test]
fn embedded_picture_from_flac_and_m4a() {
    for name in ["tagged.flac", "covers/cover.m4a", "id3v23.mp3"] {
        let path = fixtures().join(name);
        let src = find_cover(&path).unwrap_or_else(|| panic!("{name}: no cover"));
        assert!(matches!(src, CoverSource::Embedded), "{name}");
        let img = load_cover(&src, &path, 64).unwrap_or_else(|| panic!("{name}: not decoded"));
        assert_eq!((img.width(), img.height()), (32, 32), "{name}");
    }
    // No picture: nothing.
    for name in ["tagged.m4a", "tagged.ogg", "tagged.opus", "id3v1.mp3"] {
        assert!(find_cover(&fixtures().join(name)).is_none(), "{name}");
    }
}

#[test]
fn embedded_picture_from_ogg_and_opus() {
    use lofty::config::WriteOptions;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::prelude::*;
    let t = tempfile::tempdir().unwrap();
    let png = t.path().join("p.png");
    picture(&png, 24, 24);
    let data = fs::read(&png).unwrap();
    for name in ["tagged.ogg", "tagged.opus"] {
        let path = t.path().join(name);
        copy_fixture(name, &path);
        let mut file = lofty::read_from_path(&path).unwrap();
        let tag = file.primary_tag_mut().unwrap();
        tag.push_picture(Picture::new_unchecked(
            PictureType::CoverFront,
            Some(MimeType::Png),
            None,
            data.clone(),
        ));
        file.save_to_path(&path, WriteOptions::default()).unwrap();
        let src = find_cover(&path).unwrap_or_else(|| panic!("{name}: no cover"));
        assert!(matches!(src, CoverSource::Embedded), "{name}");
        let img = load_cover(&src, &path, 64).unwrap();
        assert_eq!((img.width(), img.height()), (24, 24), "{name}");
    }
}

fn synchsafe(n: usize) -> [u8; 4] {
    [
        (n >> 21) as u8 & 0x7f,
        (n >> 14) as u8 & 0x7f,
        (n >> 7) as u8 & 0x7f,
        n as u8 & 0x7f,
    ]
}

#[test]
fn picture_over_8_mb_is_ignored() {
    let t = tempfile::tempdir().unwrap();
    // A real JPEG padded past the cap: a reader that ignored the cap would
    // decode it (trailing bytes after the end marker do not matter).
    let small = t.path().join("small.jpg");
    picture(&small, 16, 16);
    let mut jpeg = fs::read(&small).unwrap();
    jpeg.resize(MAX_PICTURE_BYTES + 1024, 0);

    // MP3: an ID3v2.4 APIC of 8 MB + 1 KB.
    let mut apic = b"\0image/jpeg\0\x03\0".to_vec();
    apic.extend_from_slice(&jpeg);
    let mut frames = b"APIC".to_vec();
    frames.extend_from_slice(&synchsafe(apic.len()));
    frames.extend_from_slice(&[0, 0]);
    frames.extend_from_slice(&apic);
    let mut mp3 = b"ID3\x04\x00\x00".to_vec();
    mp3.extend_from_slice(&synchsafe(frames.len()));
    mp3.extend_from_slice(&frames);
    mp3.extend_from_slice(&fs::read(fixtures().join("id3v1.mp3")).unwrap());
    let mp3_path = t.path().join("big.mp3");
    fs::write(&mp3_path, mp3).unwrap();

    // FLAC: a PICTURE block of 8 MB + 1 KB right after STREAMINFO.
    let flac = fs::read(fixtures().join("tagged.flac")).unwrap();
    assert_eq!(&flac[..4], b"fLaC");
    let mut body = 3u32.to_be_bytes().to_vec();
    body.extend_from_slice(&10u32.to_be_bytes());
    body.extend_from_slice(b"image/jpeg");
    body.extend_from_slice(&0u32.to_be_bytes());
    for v in [16u32, 16, 24, 0] {
        body.extend_from_slice(&v.to_be_bytes());
    }
    body.extend_from_slice(&(jpeg.len() as u32).to_be_bytes());
    body.extend_from_slice(&jpeg);
    let mut out = flac[..4 + 4 + 34].to_vec();
    out[4] &= 0x7f; // STREAMINFO is no longer the last block
    out.push(6);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
    out.extend_from_slice(&body);
    // The fixture's own blocks (comments, its small picture) are dropped:
    // keep only the frames after the last metadata block.
    let mut pos = 4;
    loop {
        let last = flac[pos] & 0x80 != 0;
        let len = u32::from_be_bytes([0, flac[pos + 1], flac[pos + 2], flac[pos + 3]]) as usize;
        pos += 4 + len;
        if last {
            break;
        }
    }
    // Mark the big picture as the last block, then the audio frames.
    let pic_header = 4 + 4 + 34;
    out[pic_header] |= 0x80;
    out.extend_from_slice(&flac[pos..]);
    let flac_path = t.path().join("big.flac");
    fs::write(&flac_path, out).unwrap();

    for path in [&mp3_path, &flac_path] {
        assert!(find_cover(path).is_none(), "{}", path.display());
        assert!(
            load_cover(&CoverSource::Embedded, path, 64).is_none(),
            "{}",
            path.display()
        );
    }

    // A side-car past the cap is passed over too.
    let song = t.path().join("song.mp3");
    copy_fixture("id3v1.mp3", &song);
    fs::write(t.path().join("song.jpg"), &jpeg).unwrap();
    assert!(find_cover(&song).is_none());
}

#[test]
fn cover_decoded_at_display_size() {
    let t = tempfile::tempdir().unwrap();
    let big = t.path().join("cover.jpg");
    let img = image::GrayImage::from_fn(3000, 3000, |x, y| image::Luma([((x ^ y) & 0xff) as u8]));
    img.save(&big).unwrap();
    let song = t.path().join("a.mp3");
    copy_fixture("id3v1.mp3", &song);
    let src = find_cover(&song).unwrap();
    for side in [120, 236, 378] {
        let img = load_cover(&src, &song, side).unwrap();
        assert!(img.width() <= side && img.height() <= side, "{side}");
        assert_eq!(img.width().max(img.height()), side);
    }
    // A wide picture keeps its shape.
    let wide = t.path().join("b.png");
    picture(&wide, 400, 200);
    let img = load_cover(&CoverSource::Sidecar(wide), &song, 100).unwrap();
    assert_eq!((img.width(), img.height()), (100, 50));
    // Never enlarged.
    let tiny = t.path().join("c.png");
    picture(&tiny, 20, 10);
    let img = load_cover(&CoverSource::Sidecar(tiny), &song, 100).unwrap();
    assert_eq!((img.width(), img.height()), (20, 10));
}

#[test]
fn cache_never_exceeds_bound() {
    let t = tempfile::tempdir().unwrap();
    picture(&t.path().join("cover.png"), 300, 300);
    // 140 songs of one folder (the files need not exist: the side-car is
    // found by the folder) and one with no cover anywhere.
    let songs: Vec<PathBuf> = (0..140)
        .map(|i| t.path().join(format!("{i:03}.mp3")))
        .collect();
    let canvas = Surface::new(8, 8, PixelFormatEnum::RGBA32)
        .unwrap()
        .into_canvas()
        .unwrap();
    let creator = canvas.texture_creator();
    for (w, h, cap) in [(640, 480, 48), (720, 720, 48), (1024, 768, 64)] {
        let m = metrics(w, h);
        let mut cache = CoverCache::new(&creator, &m);
        assert_eq!(cache.capacity(), cap);
        let side = cache.max_side();
        // Asks of 5 at a time, as a list scrolls; sometimes one beyond the
        // biggest side (clamped).
        for chunk in songs.chunks(5) {
            cache.request(
                chunk,
                if chunk[0].ends_with("100.mp3") {
                    4096
                } else {
                    side
                },
            );
            let until = Instant::now() + Duration::from_secs(20);
            while !cache.idle() && Instant::now() < until {
                cache.poll();
                assert!(cache.len() <= cap, "{w}x{h}: {}", cache.len());
                assert!(cache.bytes() <= cache.budget(), "{w}x{h}");
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(cache.idle(), "{w}x{h}: still loading");
            for song in chunk {
                let texture = cache.get(song, side).or_else(|| cache.get(song, 4096));
                let q = texture.expect("the ask is kept").query();
                assert!(q.width <= side && q.height <= side);
            }
        }
        // Full: by count, or by bytes (the newest cover would not fit).
        let one = u64::from(side) * u64::from(side) * 4;
        assert!(
            cache.len() == cap || cache.bytes() + one > cache.budget(),
            "{w}x{h}: {} covers, {} bytes",
            cache.len(),
            cache.bytes()
        );
        assert!(
            cache.bytes() <= cap as u64 * u64::from(side) * u64::from(side) * 4,
            "{w}x{h}"
        );
    }
}

#[test]
fn stale_asks_are_dropped() {
    let t = tempfile::tempdir().unwrap();
    picture(&t.path().join("cover.png"), 64, 64);
    let canvas = Surface::new(8, 8, PixelFormatEnum::RGBA32)
        .unwrap()
        .into_canvas()
        .unwrap();
    let creator = canvas.texture_creator();
    let m = metrics(640, 480);
    let mut cache = CoverCache::new(&creator, &m);
    let side = 64;
    // Thirty asks in a row without a poll (the focus ran down a list):
    // what waits is at most the queue, and the last ask is served.
    let songs: Vec<PathBuf> = (0..30).map(|i| t.path().join(format!("{i}.mp3"))).collect();
    for song in &songs {
        cache.request(std::slice::from_ref(song), side);
        assert!(cache.queued() <= 8);
    }
    let until = Instant::now() + Duration::from_secs(20);
    while !cache.idle() && Instant::now() < until {
        cache.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(cache.get(songs.last().unwrap(), side).is_some());
    // Most of the asks passed by were never decoded.
    assert!(cache.len() < 10, "{}", cache.len());
}

/// The mini-player card's thumbnail (archr-osd, `archr-player --thumb`):
/// the cover decoded once at the card's size and written as a small PNG;
/// nothing is written for a song without one.
#[test]
fn thumbnail_written_at_the_card_size() {
    let t = tempfile::tempdir().unwrap();
    let song = t.path().join("Song.flac");
    fs::write(&song, b"fLaC").unwrap();
    let out = t.path().join("thumb.png");
    assert!(!write_thumbnail(&song, 120, &out).unwrap());
    assert!(!out.exists(), "no cover, no file");
    picture(&t.path().join("cover.jpg"), 600, 400);
    assert!(write_thumbnail(&song, 120, &out).unwrap());
    let img = image::open(&out).unwrap();
    assert_eq!((img.width(), img.height()), (120, 80));
    // Small covers are never enlarged; the temporary file is gone.
    picture(&t.path().join("Song.png"), 40, 40);
    assert!(write_thumbnail(&song, 120, &out).unwrap());
    let img = image::open(&out).unwrap();
    assert_eq!((img.width(), img.height()), (40, 40));
    let left: Vec<_> = fs::read_dir(t.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Spotify's servers for `--thumb-url` (s35): answers `body` (or fails)
/// and logs every URL asked with its byte limit.
struct Server {
    body: Result<Vec<u8>, NetError>,
    asked: Mutex<Vec<(String, u64)>>,
}

impl Server {
    fn new(body: Result<Vec<u8>, NetError>) -> Self {
        Self {
            body,
            asked: Mutex::new(Vec::new()),
        }
    }
}

impl Http for Server {
    fn get(&self, url: &str, limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        self.asked.lock().unwrap().push((url.to_owned(), limit));
        match &self.body {
            Ok(body) => Ok(Response {
                status: 200,
                body: body.clone(),
            }),
            Err(NetError::Timeout) => Err(NetError::Timeout),
            Err(NetError::Cancelled) => Err(NetError::Cancelled),
            Err(NetError::Failed) => Err(NetError::Failed),
        }
    }
}

fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, _| image::Rgb([(x % 256) as u8, 30, 200]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// The mini-player card's Spotify cover (s35): only https on Spotify's
/// cover hosts is fetched; anything else is refused before any request.
#[test]
fn thumb_url_refuses_http_and_foreign_hosts() {
    let t = tempfile::tempdir().unwrap();
    let out = t.path().join("thumb.png");
    let server = Server::new(Ok(png_bytes(300, 300)));
    for url in [
        "http://i.scdn.co/image/ab67616d0000b273",
        "https://evil.example/image/ab67616d0000b273",
        "https://i.scdn.co.evil.example/image/x",
        "https://i.scdn.co@evil.example/image/x",
        "https://i.scdn.co:8443/image/x",
        "https://I.SCDN.CO/image/x",
        "file:///etc/passwd",
        "ftp://i.scdn.co/image/x",
        "",
    ] {
        let e = write_thumbnail_from_url(&server, url, 120, &out).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput, "{url}");
        assert!(!out.exists(), "{url}: nothing written");
    }
    assert!(server.asked.lock().unwrap().is_empty(), "never asked");
    // Spotify's own cover server: fetched, decoded at the card's size.
    assert!(write_thumbnail_from_url(
        &server,
        "https://i.scdn.co/image/ab67616d0000b273",
        120,
        &out
    )
    .unwrap());
    let img = image::open(&out).unwrap();
    assert_eq!((img.width(), img.height()), (120, 120));
    assert_eq!(server.asked.lock().unwrap().len(), 1);
}

/// A cover over 2 MB is never decoded: the request's limit is 2 MB and a
/// bigger answer (or a failed one) writes nothing.
#[test]
fn thumb_url_caps_2_mb() {
    assert_eq!(MAX_THUMB_URL_BYTES, 2 * 1024 * 1024);
    let t = tempfile::tempdir().unwrap();
    let out = t.path().join("thumb.png");
    let url = "https://i.scdn.co/image/big";
    let big = Server::new(Ok(vec![0u8; MAX_THUMB_URL_BYTES as usize + 1]));
    assert!(!write_thumbnail_from_url(&big, url, 120, &out).unwrap());
    assert!(!out.exists());
    assert_eq!(
        *big.asked.lock().unwrap(),
        [(url.to_owned(), MAX_THUMB_URL_BYTES)]
    );
    // curl refuses a body over the limit: no cover either.
    for e in [NetError::Failed, NetError::Timeout] {
        let failed = Server::new(Err(e));
        assert!(!write_thumbnail_from_url(&failed, url, 120, &out).unwrap());
        assert!(!out.exists());
    }
    // Not a picture: nothing written.
    let junk = Server::new(Ok(b"<html>not found</html>".to_vec()));
    assert!(!write_thumbnail_from_url(&junk, url, 120, &out).unwrap());
    assert!(!out.exists());
    // Small covers are never enlarged; no temporary file is left.
    let small = Server::new(Ok(png_bytes(64, 64)));
    assert!(write_thumbnail_from_url(&small, url, 120, &out).unwrap());
    let img = image::open(&out).unwrap();
    assert_eq!((img.width(), img.height()), (64, 64));
    let left: Vec<_> = fs::read_dir(t.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}
