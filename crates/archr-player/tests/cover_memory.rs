//! The app's memory over a queue's covers (0.14.2): the cover thread
//! decodes whole pictures and frees them; with glibc's defaults they stay
//! in its arena (0.14.1 on .14: 54 -> 90 MB, kept). One test in this
//! binary: it measures the process's own RSS, so nothing else may run.
use archr_player::library::covers::decode_job;
use std::path::PathBuf;

fn anon_mib() -> u64 {
    archr_playerd::mem::rss_kib().expect("/proc/self/status").1 / 1024
}

/// A song folder with a JPEG `cover.jpg` of `side` px (noise, so it does
/// not compress to nothing) and an empty song beside it.
fn song_with_cover(dir: &std::path::Path, n: usize, side: u32) -> PathBuf {
    let folder = dir.join(format!("album{n}"));
    std::fs::create_dir_all(&folder).unwrap();
    let mut seed = 0x9e37_79b9u32.wrapping_mul(n as u32 + 1);
    let img = image::RgbImage::from_fn(side, side, |x, y| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let v = (seed & 0x3f) as u8;
        image::Rgb([(x % 256) as u8 / 2 + v, (y % 256) as u8 / 2 + v, v * 3])
    });
    img.save(folder.join("cover.jpg")).unwrap();
    let song = folder.join("song.flac");
    std::fs::write(&song, b"").unwrap();
    song
}

#[test]
fn covers_give_their_memory_back() {
    archr_player::tune_memory();
    let t = tempfile::tempdir().unwrap();
    // Covers of 1000-2400 px: 4-23 MB decoded each, under glibc's 32 MiB
    // ceiling for its dynamic mmap threshold.
    let songs: Vec<PathBuf> = (0..12)
        .map(|n| song_with_cover(t.path(), n, 1000 + (n as u32 % 8) * 200))
        .collect();
    let before = anon_mib();
    // A thread of its own, as the cover cache's worker (its own arena);
    // the results are kept, as the cache keeps its textures.
    let after = std::thread::spawn(move || {
        let mut kept = Vec::new();
        for _lap in 0..3 {
            for song in &songs {
                let (img, palette) = decode_job(song, 236);
                assert!(img.is_some() && palette.is_some(), "{}", song.display());
                kept.push(img);
            }
        }
        let after = anon_mib();
        drop(kept);
        after
    })
    .join()
    .unwrap();
    // 36 kept results of <= 236x236 RGBA are ~8 MB; the decode buffers
    // must not stay behind them.
    assert!(
        after <= before + 16,
        "anon {before} MiB before the covers, {after} MiB after three laps"
    );
}
