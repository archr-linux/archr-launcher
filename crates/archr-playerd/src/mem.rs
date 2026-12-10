//! The daemon's memory over hours of play (follow-up n): glibc keeps what
//! libmpv frees, and the pages of the GPU driver a video touched stay
//! counted in the daemon's RSS.
//!
//! - `tune` (once, at start): blocks over 128 KiB (a demuxer's cache,
//!   cover art, decoded frames) are mapped and unmapped on their own
//!   instead of glibc's default, which raises that threshold up to 32 MiB
//!   after the first such block is freed and from then on keeps them in
//!   its arenas (one per thread, up to 8 per core: every file mpv opens
//!   starts new threads). Music with a track every 10 s on .14: 82 MB and
//!   rising after 5 min by default, 53-57 flat with this (62-63 with one
//!   arena instead, 62-65 with both).
//! - `trim`: freed heap pages back to the kernel (`malloc_trim`), after a
//!   file is closed and after the idle release.
//! - `drop_code`: with `trim`, the resident pages of the read-only
//!   executable file mappings (`MADV_DONTNEED`): code the last file used
//!   and the next may not (after a video, libmali's and the decoders').
//!   They are clean page cache, faulted back from it as needed (minor
//!   faults, no disk), never written; RELRO and writable mappings are
//!   left alone.

use std::io::BufRead;

/// Blocks from this size on get their own mapping, given back on free;
/// also the free top of the heap kept before trimming. glibc's starting
/// values, fixed (set, they no longer grow).
pub const THRESHOLD: i32 = 128 * 1024;

/// Once, before any thread starts.
pub fn tune() {
    // SAFETY: mallopt only changes glibc's tunables; called before libmpv
    // starts its threads.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, THRESHOLD);
        libc::mallopt(libc::M_TRIM_THRESHOLD, THRESHOLD);
    }
}

/// Gives the heap's free pages back (all arenas).
pub fn trim() {
    // SAFETY: plain libc call, thread-safe (takes each arena's lock).
    unsafe {
        libc::malloc_trim(0);
    }
}

/// One mapping of /proc/self/maps whose pages `drop_code` may drop: file
/// backed, readable and executable, never writable (code; no relocation
/// writes there, unlike RELRO's read-only data).
pub fn droppable(line: &str) -> Option<(usize, usize)> {
    let mut f = line.split_whitespace();
    let range = f.next()?;
    let perms = f.next()?;
    let _offset = f.next()?;
    let _dev = f.next()?;
    let inode = f.next()?;
    let path = f.next()?;
    if !perms.starts_with("r-x") || inode == "0" || !path.starts_with('/') {
        return None;
    }
    let (a, b) = range.split_once('-')?;
    let (a, b) = (
        usize::from_str_radix(a, 16).ok()?,
        usize::from_str_radix(b, 16).ok()?,
    );
    (b > a).then_some((a, b - a))
}

/// Drops the resident pages of every code mapping (see `droppable`);
/// returns how many mappings it went over.
pub fn drop_code() -> usize {
    let Ok(maps) = std::fs::File::open("/proc/self/maps") else {
        return 0;
    };
    let mut n = 0;
    for line in std::io::BufReader::new(maps).lines().map_while(Result::ok) {
        if let Some((addr, len)) = droppable(&line) {
            // SAFETY: a read-only executable file mapping of this process:
            // its pages are clean copies of the file, which MADV_DONTNEED
            // re-reads on the next access; nothing private is lost.
            unsafe { libc::madvise(addr as *mut libc::c_void, len, libc::MADV_DONTNEED) };
            n += 1;
        }
    }
    n
}

/// VmRSS, RssAnon and RssFile of this process in KiB (tests, the log).
pub fn rss_kib() -> Option<(u64, u64, u64)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let field = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
    };
    Some((field("VmRSS:")?, field("RssAnon:")?, field("RssFile:")?))
}
