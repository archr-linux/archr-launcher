//! The guide's memory (Task 10): a guide file that gunzips past
//! `EPG_INFLATED`, a big valid one and one giant text node must all be
//! read with flat memory (the R36S has about 1 GB for everything). One
//! test in this binary: it counts the heap through its own allocator and
//! reads the process's peak RSS, so nothing else may run beside it.
use archr_player::iptv::epg::{wanted, Guide, EPG_INFLATED, EPG_MAX_PROGRAMMES};
use archr_player::iptv::{Channel, Source};
use flate2::write::GzEncoder;
use flate2::Compression;
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The system allocator, counting the bytes in use and their peak.
struct Counting;

static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        if !p.is_null() {
            let now = NOW.fetch_add(l.size(), SeqCst) + l.size();
            PEAK.fetch_max(now, SeqCst);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l);
        NOW.fetch_sub(l.size(), SeqCst);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let q = System.realloc(p, l, size);
        if !q.is_null() {
            if size >= l.size() {
                let now = NOW.fetch_add(size - l.size(), SeqCst) + size - l.size();
                PEAK.fetch_max(now, SeqCst);
            } else {
                NOW.fetch_sub(l.size() - size, SeqCst);
            }
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

const MIB: usize = 1024 * 1024;

/// Peak RSS of the process (VmHWM), in KiB.
fn hwm_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// Sets VmHWM back to the RSS of now (Linux 4.0+), so the next reading
/// is this run's peak.
fn reset_hwm() {
    std::fs::write("/proc/self/clear_refs", "5").expect("clear_refs");
}

/// Runs `f` and gives its result, the heap's peak above what was in use
/// before it, and the RSS peak above the RSS before it (both in KiB).
fn measured<T>(f: impl FnOnce() -> T) -> (T, usize, u64) {
    reset_hwm();
    let rss = hwm_kib();
    let base = NOW.load(SeqCst);
    PEAK.store(base, SeqCst);
    let out = f();
    let heap = (PEAK.load(SeqCst) - base) / 1024;
    let rss = hwm_kib().saturating_sub(rss);
    (out, heap, rss)
}

/// A gzip file of `members` members, the first `head` and every other
/// `body` (concatenated members are one gzip stream: MultiGzDecoder).
fn gz_file(path: &Path, head: &str, body: &str, members: usize) {
    let member = |text: &str| {
        let mut e = GzEncoder::new(Vec::new(), Compression::best());
        e.write_all(text.as_bytes()).unwrap();
        e.finish().unwrap()
    };
    let (head, body) = (member(head), member(body));
    let mut out = BufWriter::new(File::create(path).unwrap());
    out.write_all(&head).unwrap();
    for _ in 0..members {
        out.write_all(&body).unwrap();
    }
    out.flush().unwrap();
}

/// `n` programmes of `channel`, one second each from 2026-12-08 12:00 UTC.
fn programmes(channel: &str, from: u64, n: u64) -> String {
    let mut s = String::new();
    for i in from..from + n {
        let at = |t: u64| {
            let t = 12 * 3600 + t % 40_000;
            format!(
                "20261208{:02}{:02}{:02} +0000",
                t / 3600,
                t / 60 % 60,
                t % 60
            )
        };
        s.push_str(&format!(
            "<programme channel=\"{channel}\" start=\"{}\" stop=\"{}\"><title lang=\"pt\">Programa número {i} com um título bem comprido</title><desc>Uma descrição que ocupa espaço e não é guardada.</desc></programme>\n",
            at(i),
            at(i + 1)
        ));
    }
    s
}

#[test]
fn hostile_guides_keep_memory_flat() {
    let dir = tempfile::tempdir().unwrap();
    let ch = Channel {
        name: "TV Cultura".into(),
        url: "https://example.com/c.m3u8".into(),
        logo: None,
        group: String::new(),
        tvg_id: Some("TVCultura.br".into()),
        source: Source::IptvOrg,
        adult: false,
    };
    let want = wanted(std::slice::from_ref(&ch));
    let now = UNIX_EPOCH + Duration::from_secs(1_796_688_000 + 12 * 3600);
    let head = "<?xml version=\"1.0\"?>\n<tv>\n<channel id=\"TVCultura.br\"><display-name>TV Cultura</display-name></channel>\n";

    // 1. A bomb: one programme of another channel, over and over,
    // gunzipping to 160 MiB from a file of a few hundred KiB.
    let chunk = programmes("Outro.br", 0, 1).repeat(4_000);
    let members = 160 * MIB / chunk.len() + 1;
    let bomb = dir.path().join("bomb.xml.gz");
    gz_file(&bomb, head, &chunk, members);
    let packed = std::fs::metadata(&bomb).unwrap().len();
    assert!(packed < 4 * MIB as u64, "{packed}");
    let t = Instant::now();
    let (got, heap, rss) =
        measured(|| Guide::parse(BufReader::new(File::open(&bomb).unwrap()), &want, now));
    eprintln!(
        "bomb: {} KiB gzip, {} MiB inflated, stopped at {} MiB: heap peak +{heap} KiB, RSS peak +{rss} KiB, {:?}",
        packed / 1024,
        members * chunk.len() / MIB,
        EPG_INFLATED / MIB as u64,
        t.elapsed()
    );
    let err = got.expect_err("past EPG_INFLATED is an error");
    assert!(err.contains("large"), "{err}");
    assert!(heap < 8 * 1024, "heap +{heap} KiB");
    assert!(rss < 64 * 1024, "RSS +{rss} KiB");

    // 2. A big valid guide of the wanted channel: 100 MiB inflated, the
    // programmes kept stop at EPG_MAX_PROGRAMMES.
    let big = dir.path().join("big.xml.gz");
    let body = programmes("TVCultura.br", 0, 4_000);
    let members = 100 * MIB / body.len();
    gz_file(&big, head, &body, members);
    let t = Instant::now();
    let (got, heap, rss) =
        measured(|| Guide::parse(BufReader::new(File::open(&big).unwrap()), &want, now));
    let guide = got.expect("a big valid guide is read");
    eprintln!(
        "big: {} MiB inflated, {} programmes kept: heap peak +{heap} KiB, RSS peak +{rss} KiB, {:?}",
        members * body.len() / MIB,
        guide.programmes(),
        t.elapsed()
    );
    assert!(guide.programmes() <= EPG_MAX_PROGRAMMES);
    assert!(guide.now_next(&ch, now).0.is_some());
    assert!(heap < 24 * 1024, "heap +{heap} KiB");
    assert!(rss < 64 * 1024, "RSS +{rss} KiB");
    drop(guide);

    // 3. One text node of 100 MiB (no '<' in it): refused long before.
    let giant = dir.path().join("giant.xml.gz");
    let text = "a".repeat(MIB);
    gz_file(&giant, &format!("{head}<programme channel=\"TVCultura.br\" start=\"20261208120000 +0000\" stop=\"20261208130000 +0000\"><title>"), &text, 100);
    let (got, heap, rss) =
        measured(|| Guide::parse(BufReader::new(File::open(&giant).unwrap()), &want, now));
    eprintln!("giant text: heap peak +{heap} KiB, RSS peak +{rss} KiB");
    let err = got.expect_err("a giant node is an error");
    assert!(err.contains("large"), "{err}");
    assert!(heap < 8 * 1024, "heap +{heap} KiB");
    assert!(rss < 64 * 1024, "RSS +{rss} KiB");
}
