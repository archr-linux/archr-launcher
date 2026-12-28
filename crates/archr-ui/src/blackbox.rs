//! The black box: while the launcher's own anonymous memory is high, one
//! line every ten seconds to the journal with what it holds and what was
//! done, so an OOM report shows what grew. Below the mark it costs one read
//! of /proc/self/status every ten seconds and nothing per frame.

use crate::state::Button;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// How often the memory is read.
pub const EVERY: Duration = Duration::from_secs(10);
/// Logging starts at this much RssAnon, in MiB, and stops under `OFF_MB`.
pub const ON_MB: u64 = 200;
pub const OFF_MB: u64 = 150;
/// Input and screen changes kept for the next line.
const KEPT: usize = 5;

/// Textures made since the start, and their bytes (4 a pixel): GPU-side
/// growth the caches' own counts would not show.
pub static TEXTURES: AtomicU64 = AtomicU64::new(0);
pub static TEXTURE_BYTES: AtomicU64 = AtomicU64::new(0);

/// Counts a texture made at `w`x`h`.
pub fn made(w: u32, h: u32) {
    TEXTURES.fetch_add(1, Relaxed);
    TEXTURE_BYTES.fetch_add(u64::from(w) * u64::from(h) * 4, Relaxed);
}

/// Counts `texture`, just made.
#[cfg(feature = "sdl")]
pub fn count(texture: &sdl2::render::Texture<'_>) {
    let query = texture.query();
    made(query.width, query.height);
}

/// The process's memory, from /proc/self/status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mem {
    pub anon_kib: u64,
    pub swap_kib: u64,
    pub threads: u32,
}

pub fn parse_status(text: &str) -> Mem {
    let mut mem = Mem::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let number = || value.trim().trim_end_matches("kB").trim().parse().ok();
        match key {
            "RssAnon" => mem.anon_kib = number().unwrap_or(0),
            "VmSwap" => mem.swap_kib = number().unwrap_or(0),
            "Threads" => mem.threads = number().map_or(0, |n: u64| n as u32),
            _ => {}
        }
    }
    mem
}

/// What a reading asks of the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Under the mark, or still between the two marks after it fell.
    Quiet,
    /// It just went over: the header, then a line.
    Crossed,
    /// Still over: a line.
    Line,
    /// It fell under `off`: one last line says so.
    Ended,
}

/// The two marks, with a gap between them so a value near one of them does
/// not turn the log on and off every reading.
#[derive(Debug)]
pub struct Gate {
    on_kib: u64,
    off_kib: u64,
    logging: bool,
}
impl Gate {
    pub fn new(on_mb: u64, off_mb: u64) -> Self {
        Self {
            on_kib: on_mb * 1024,
            off_kib: off_mb.min(on_mb) * 1024,
            logging: false,
        }
    }
    pub fn judge(&mut self, anon_kib: u64) -> Verdict {
        match (self.logging, anon_kib) {
            (false, kib) if kib >= self.on_kib => {
                self.logging = true;
                Verdict::Crossed
            }
            (true, kib) if kib < self.off_kib => {
                self.logging = false;
                Verdict::Ended
            }
            (true, _) => Verdict::Line,
            (false, _) => Verdict::Quiet,
        }
    }
}

/// Something the user did, for the next line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    Press(Button),
    /// The screen or overlay in front changed to this one.
    Place(&'static str),
}

/// The last `KEPT` notes and how many came since the last line, in a fixed
/// array: noting is a store, never an allocation.
#[derive(Debug, Default)]
pub struct Recent {
    notes: [Option<(Instant, Note)>; KEPT],
    next: usize,
    count: u32,
}
impl Recent {
    pub fn push(&mut self, at: Instant, note: Note) {
        self.notes[self.next] = Some((at, note));
        self.next = (self.next + 1) % KEPT;
        self.count = self.count.saturating_add(1);
    }
    /// "7: A 9.8s, Down 9.1s, Games 8.0s" (oldest first, ages before `now`),
    /// and the count starts again.
    pub fn take(&mut self, now: Instant) -> String {
        use std::fmt::Write;
        let mut out = self.count.to_string();
        let kept = (self.count as usize).min(KEPT);
        for i in 0..kept {
            let slot = (self.next + KEPT - kept + i) % KEPT;
            let Some((at, note)) = self.notes[slot] else {
                continue;
            };
            let age = now.saturating_duration_since(at).as_secs_f32();
            let sep = if i == 0 { ": " } else { ", " };
            let _ = match note {
                Note::Press(button) => write!(out, "{sep}{button:?} {age:.1}s"),
                Note::Place(place) => write!(out, "{sep}{place} {age:.1}s"),
            };
        }
        self.count = 0;
        out
    }
}

/// A line's numbers: memory, the allocator's heap and the textures made.
pub fn head(mem: Mem, heap_kib: Option<u64>, textures: (u64, u64)) -> String {
    let heap = heap_kib.map_or_else(|| "?".to_owned(), |kib| format!("{} MB", kib >> 10));
    format!(
        "anon {} MB swap {} MB threads {} heap {heap} tex {} ({} MB)",
        mem.anon_kib >> 10,
        mem.swap_kib >> 10,
        mem.threads,
        textures.0,
        textures.1 >> 20
    )
}

/// The black box the main loop keeps.
pub struct BlackBox {
    gate: Gate,
    next: Instant,
    buf: String,
    pub recent: Recent,
    place: &'static str,
}
impl BlackBox {
    /// The marks from `ARCHR_BLACKBOX_MB` (tests: its value on, three
    /// quarters of it off), or 200/150 MiB.
    pub fn new(now: Instant) -> Self {
        let on = std::env::var("ARCHR_BLACKBOX_MB")
            .ok()
            .and_then(|mb| mb.parse::<u64>().ok())
            .filter(|&mb| mb > 0);
        let gate = on.map_or_else(|| Gate::new(ON_MB, OFF_MB), |mb| Gate::new(mb, mb * 3 / 4));
        Self::with_gate(gate, now)
    }
    pub fn with_gate(gate: Gate, now: Instant) -> Self {
        Self {
            gate,
            next: now,
            buf: String::with_capacity(2048),
            recent: Recent::default(),
            place: "",
        }
    }
    /// Milliseconds until the next reading, for the loop's wait.
    pub fn wait_ms(&self, now: Instant) -> u32 {
        self.next.saturating_duration_since(now).as_millis() as u32
    }
    /// Notes the place in front when it changed (one comparison a pass).
    pub fn place(&mut self, now: Instant, place: &'static str) {
        if self.place != place {
            self.place = place;
            self.recent.push(now, Note::Place(place));
        }
    }
    /// Reads the memory when due; the verdict and the reading when there
    /// is something to log.
    pub fn due(&mut self, now: Instant) -> Option<(Verdict, Mem)> {
        self.judge_text(now, |buf| {
            use std::io::Read;
            if let Ok(mut file) = std::fs::File::open("/proc/self/status") {
                let _ = file.read_to_string(buf);
            }
        })
    }
    /// `due` from a status text instead of the file (tests).
    fn judge_text(
        &mut self,
        now: Instant,
        read: impl FnOnce(&mut String),
    ) -> Option<(Verdict, Mem)> {
        if now < self.next {
            return None;
        }
        self.next = now + EVERY;
        self.buf.clear();
        read(&mut self.buf);
        let mem = parse_status(&self.buf);
        match self.gate.judge(mem.anon_kib) {
            Verdict::Quiet => None,
            verdict => Some((verdict, mem)),
        }
    }
}

/// glibc's heap in use (mmapped blocks too), in KiB.
pub fn heap_kib() -> Option<u64> {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: mallinfo2 only reads the allocator's own counters.
        let info = unsafe { libc::mallinfo2() };
        Some(((info.uordblks + info.hblkhd) >> 10) as u64)
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "Name:\tarchr-launcher\nVmRSS:\t  312000 kB\nRssAnon:\t  250880 kB\nRssFile:\t   40000 kB\nVmSwap:\t   10240 kB\nThreads:\t23\n";

    #[test]
    fn status_gives_anon_swap_and_threads() {
        let mem = parse_status(STATUS);
        assert_eq!(
            mem,
            Mem {
                anon_kib: 250880,
                swap_kib: 10240,
                threads: 23
            }
        );
        assert_eq!(parse_status("garbage\nRssAnon: x kB"), Mem::default());
    }

    #[test]
    fn gate_has_a_gap_between_on_and_off() {
        let mut gate = Gate::new(200, 150);
        let mb = |n: u64| n * 1024;
        assert_eq!(gate.judge(mb(199)), Verdict::Quiet);
        assert_eq!(gate.judge(mb(200)), Verdict::Crossed);
        assert_eq!(gate.judge(mb(220)), Verdict::Line);
        // Between the marks it keeps logging.
        assert_eq!(gate.judge(mb(160)), Verdict::Line);
        assert_eq!(gate.judge(mb(150)), Verdict::Line);
        assert_eq!(gate.judge(mb(149)), Verdict::Ended);
        // Back between the marks from below: still quiet.
        assert_eq!(gate.judge(mb(180)), Verdict::Quiet);
        assert_eq!(gate.judge(mb(201)), Verdict::Crossed);
    }

    #[test]
    fn reads_only_every_ten_seconds() {
        let t0 = Instant::now();
        let mut bb = BlackBox::with_gate(Gate::new(200, 150), t0);
        let reads = std::cell::Cell::new(0);
        let feed = |bb: &mut BlackBox, at: Instant| {
            bb.judge_text(at, |buf| {
                reads.set(reads.get() + 1);
                buf.push_str(STATUS);
            })
        };
        assert_eq!(feed(&mut bb, t0).map(|(v, _)| v), Some(Verdict::Crossed));
        assert_eq!(feed(&mut bb, t0 + Duration::from_secs(9)), None);
        assert_eq!(bb.wait_ms(t0 + Duration::from_secs(9)), 1000);
        assert_eq!(
            feed(&mut bb, t0 + Duration::from_secs(10)).map(|(v, _)| v),
            Some(Verdict::Line)
        );
        assert_eq!(reads.get(), 2);
    }

    #[test]
    fn quiet_readings_log_nothing() {
        let t0 = Instant::now();
        let mut bb = BlackBox::with_gate(Gate::new(300, 250), t0);
        assert_eq!(bb.judge_text(t0, |buf| buf.push_str(STATUS)), None);
    }

    #[test]
    fn recent_keeps_the_last_five_and_counts_all() {
        let t0 = Instant::now();
        let mut recent = Recent::default();
        let s = Duration::from_millis(500);
        let presses = [
            Button::A,
            Button::B,
            Button::Down,
            Button::Up,
            Button::L,
            Button::R,
        ];
        for (i, b) in presses.into_iter().enumerate() {
            recent.push(t0 + s * i as u32, Note::Press(b));
        }
        recent.push(t0 + s * 6, Note::Place("Games"));
        let now = t0 + Duration::from_secs(10);
        assert_eq!(
            recent.take(now),
            "7: Down 9.0s, Up 8.5s, L 8.0s, R 7.5s, Games 7.0s"
        );
        assert_eq!(recent.take(now), "0");
    }

    #[test]
    fn place_is_noted_only_when_it_changes() {
        let t0 = Instant::now();
        let mut bb = BlackBox::with_gate(Gate::new(200, 150), t0);
        bb.place(t0, "Systems");
        bb.place(t0, "Systems");
        bb.place(t0, "Settings");
        assert_eq!(bb.recent.take(t0), "2: Systems 0.0s, Settings 0.0s");
    }

    #[test]
    fn head_line_format() {
        let mem = Mem {
            anon_kib: 250880,
            swap_kib: 10240,
            threads: 23,
        };
        assert_eq!(
            head(mem, Some(204800), (812, 95 << 20)),
            "anon 245 MB swap 10 MB threads 23 heap 200 MB tex 812 (95 MB)"
        );
        assert_eq!(
            head(mem, None, (0, 0)),
            "anon 245 MB swap 10 MB threads 23 heap ? tex 0 (0 MB)"
        );
    }

    #[test]
    fn textures_are_counted() {
        let (n, b) = (TEXTURES.load(Relaxed), TEXTURE_BYTES.load(Relaxed));
        made(10, 20);
        assert!(TEXTURES.load(Relaxed) > n);
        assert!(TEXTURE_BYTES.load(Relaxed) >= b + 800);
    }
}
