//! Remote art (Task 3, F088): logos and posters from URLs, through the
//! fetch layer, JPEG and PNG only, at most 2 MB and 2048 px a side, kept
//! as a bounded set of textures, uploaded a few per frame. A fake `Http`
//! serves the pictures: nothing here goes online.
use archr_player::art::{RemoteArt, ART_BYTES, ART_ENTRIES, ART_MAX_DOWNLOAD, UPLOADS_PER_POLL};
use archr_player::net::Net;
use archr_scraper::{Http, NetError, Response};
use sdl2::pixels::PixelFormatEnum;
use sdl2::surface::Surface;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Server {
    files: Mutex<HashMap<String, Vec<u8>>>,
    calls: Mutex<HashMap<String, usize>>,
}

impl Server {
    fn put(&self, url: &str, body: Vec<u8>) {
        self.files.lock().unwrap().insert(url.into(), body);
    }
    fn calls(&self, url: &str) -> usize {
        self.calls.lock().unwrap().get(url).copied().unwrap_or(0)
    }
}

impl Http for Server {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        *self.calls.lock().unwrap().entry(url.into()).or_default() += 1;
        match self.files.lock().unwrap().get(url) {
            Some(body) => Ok(Response {
                status: 200,
                body: body.clone(),
            }),
            None => Err(NetError::Failed),
        }
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    encode(w, h, image::ImageFormat::Png)
}

fn encode(w: u32, h: u32, format: image::ImageFormat) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn setup(dir: &Path) -> (Arc<Server>, Arc<Net>) {
    let server = Arc::new(Server::default());
    let net = Arc::new(Net::new(server.clone(), dir.to_path_buf(), 32 << 20));
    (server, net)
}

fn wait_decoded(art: &RemoteArt<'_>) {
    let until = Instant::now() + Duration::from_secs(10);
    while art.decoding() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!art.decoding(), "still fetching");
}

#[test]
fn art_refuses_over_2_mb_and_non_images() {
    let t = tempfile::tempdir().unwrap();
    let (server, net) = setup(t.path());
    let canvas = Surface::new(8, 8, PixelFormatEnum::RGBA32)
        .unwrap()
        .into_canvas()
        .unwrap();
    let creator = canvas.texture_creator();
    let mut art = RemoteArt::new(net);
    let mut big = png(16, 16);
    big.resize(ART_MAX_DOWNLOAD as usize + 1, 0);
    server.put("https://a.test/big.png", big);
    server.put(
        "https://a.test/logo.gif",
        b"GIF89a\x01\x00\x01\x00".to_vec(),
    );
    server.put("https://a.test/page.png", b"<html>portal</html>".to_vec());
    server.put("https://a.test/wide.png", png(3000, 4));
    server.put("https://a.test/good.png", png(300, 150));
    server.put(
        "https://a.test/good.jpg",
        encode(40, 40, image::ImageFormat::Jpeg),
    );
    let urls = [
        "https://a.test/big.png",
        "https://a.test/logo.gif",
        "https://a.test/page.png",
        "https://a.test/wide.png",
        "file:///etc/passwd",
        "rtmp://a.test/x.png",
        "https://a.test/good.png",
        "https://a.test/good.jpg",
    ];
    for _ in 0..3 {
        for url in urls {
            let _ = art.get(url, 64);
        }
        wait_decoded(&art);
        for _ in 0..8 {
            art.poll(&creator);
        }
    }
    for url in &urls[..4] {
        assert!(art.get(url, 64).is_none(), "{url}");
        assert_eq!(server.calls(url), 1, "{url} asked once");
    }
    for url in &urls[4..6] {
        assert!(art.get(url, 64).is_none(), "{url}");
        assert_eq!(server.calls(url), 0, "{url} never fetched");
    }
    let q = art.get("https://a.test/good.png", 64).expect("png").query();
    assert_eq!(
        (q.width, q.height),
        (64, 32),
        "fitted in the side, shape kept"
    );
    let q = art
        .get("https://a.test/good.jpg", 64)
        .expect("jpeg")
        .query();
    assert_eq!((q.width, q.height), (40, 40), "never enlarged");
}

#[test]
fn art_evicts_oldest_past_64_entries() {
    let t = tempfile::tempdir().unwrap();
    let (server, net) = setup(t.path());
    let canvas = Surface::new(8, 8, PixelFormatEnum::RGBA32)
        .unwrap()
        .into_canvas()
        .unwrap();
    let creator = canvas.texture_creator();
    let mut art = RemoteArt::new(net);
    let body = png(32, 32);
    let urls: Vec<String> = (0..ART_ENTRIES + 1)
        .map(|i| format!("https://a.test/{i}.png"))
        .collect();
    for url in &urls {
        server.put(url, body.clone());
    }
    for url in &urls {
        let _ = art.get(url, 32);
        wait_decoded(&art);
        while art.poll(&creator) {}
        assert!(art.len() <= ART_ENTRIES);
        assert!(art.bytes() <= ART_BYTES);
    }
    assert_eq!(art.len(), ART_ENTRIES);
    assert!(!art.contains(&urls[0], 32), "the oldest went first");
    assert!(art.contains(&urls[ART_ENTRIES], 32));
    assert!(art.contains(&urls[1], 32));
}

#[test]
fn art_bytes_stay_in_budget() {
    let t = tempfile::tempdir().unwrap();
    let (server, net) = setup(t.path());
    let canvas = Surface::new(8, 8, PixelFormatEnum::RGBA32)
        .unwrap()
        .into_canvas()
        .unwrap();
    let creator = canvas.texture_creator();
    let mut art = RemoteArt::new(net);
    // 512 px a side: 1 MiB each, so the bytes bind before the count.
    let body = png(512, 512);
    for i in 0..24 {
        let url = format!("https://a.test/p{i}.png");
        server.put(&url, body.clone());
        let _ = art.get(&url, 512);
        wait_decoded(&art);
        while art.poll(&creator) {}
        assert!(art.bytes() <= ART_BYTES, "{i}: {}", art.bytes());
    }
    assert!(art.len() < 24);
}

#[test]
fn art_uploads_two_per_poll() {
    let t = tempfile::tempdir().unwrap();
    let (server, net) = setup(t.path());
    let canvas = Surface::new(8, 8, PixelFormatEnum::RGBA32)
        .unwrap()
        .into_canvas()
        .unwrap();
    let creator = canvas.texture_creator();
    let mut art = RemoteArt::new(net);
    for i in 0..5 {
        let url = format!("https://a.test/u{i}.png");
        server.put(&url, png(20, 20));
        assert!(art.get(&url, 20).is_none(), "None until ready");
    }
    wait_decoded(&art);
    assert_eq!(UPLOADS_PER_POLL, 2);
    assert!(art.poll(&creator));
    assert_eq!(art.len(), 2);
    assert!(art.poll(&creator));
    assert_eq!(art.len(), 4);
    assert!(art.poll(&creator));
    assert_eq!(art.len(), 5);
    assert!(!art.poll(&creator), "nothing left");
    assert!(art.idle());
}

/// News feeds (g1, ge) serve WebP thumbnails: they draw like JPEG and PNG
/// (owner's promise, 2026-12-16); a file that only names itself WebP does not.
#[test]
fn art_draws_webp_thumbnails() {
    let t = tempfile::tempdir().unwrap();
    let (server, net) = setup(t.path());
    let canvas = Surface::new(8, 8, PixelFormatEnum::RGBA32)
        .unwrap()
        .into_canvas()
        .unwrap();
    let creator = canvas.texture_creator();
    let mut art = RemoteArt::new(net);
    server.put(
        "https://a.test/thumb.webp",
        encode(120, 60, image::ImageFormat::WebP),
    );
    server.put(
        "https://a.test/fake.webp",
        b"RIFF\x00\x00\x00\x00WEBPjunk".to_vec(),
    );
    for _ in 0..3 {
        let _ = art.get("https://a.test/thumb.webp", 64);
        let _ = art.get("https://a.test/fake.webp", 64);
        wait_decoded(&art);
        for _ in 0..8 {
            art.poll(&creator);
        }
    }
    let q = art
        .get("https://a.test/thumb.webp", 64)
        .expect("webp")
        .query();
    assert_eq!((q.width, q.height), (64, 32));
    assert!(art.get("https://a.test/fake.webp", 64).is_none());
}

#[test]
fn radio_logo_is_cached_as_a_bounded_png_for_the_overlay() {
    use archr_player::radio::{favorites::RadioFavorites, write_panel, Station, PANEL_FILE};
    let t = tempfile::tempdir().unwrap();
    let cache = t.path().join("cache");
    let (server, net) = setup(&cache);
    let url = "https://a.test/jp.jpg";
    server.put(url, encode(300, 150, image::ImageFormat::Jpeg));
    let mut art = RemoteArt::new(net);
    let _ = art.get_logo(url, 32);
    wait_decoded(&art);
    let jp = Station {
        name: "Rádio Jovem Pan 100.9 FM".into(),
        url: "https://a.test/live".into(),
        favicon: Some(url.into()),
        country: String::new(),
        codec: String::new(),
        tags: String::new(),
        uuid: None,
        bitrate: 0,
    };
    write_panel(t.path(), &[jp], &RadioFavorites::default(), &[], &[]).unwrap();
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(t.path().join(PANEL_FILE)).unwrap()).unwrap();
    let key = json["stations"][0]["icon"].as_str().unwrap();
    let bytes = std::fs::read(cache.join(key)).unwrap();
    assert_eq!(
        image::guess_format(&bytes).unwrap(),
        image::ImageFormat::Png
    );
    let image = image::load_from_memory(&bytes).unwrap();
    assert_eq!((image.width(), image.height()), (96, 48));
    assert_eq!(server.calls(url), 1);
}
