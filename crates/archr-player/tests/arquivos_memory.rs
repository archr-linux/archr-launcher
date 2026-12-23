//! Arquivos' memory over a long session: the console's 20-minute run (a
//! folder entered, a file opened, back, back, and again, every 33 s)
//! repeated here thousands of times on a temp tree and drawn as the app
//! draws it, the live heap counted by this test binary's own allocator.
//! What a visit leaves behind has to stay under a fixed ceiling.
use archr_player::app::{drive, Cx};
use archr_player::arquivos::{Arquivos, Probe, Shared};
use archr_player::files::mounts::{self, Fs, Mount};
use archr_player::files::places::{State, STATE};
use archr_player::nav::{Button, Screen, ScreenId, Stack};
use archr_player::screens::{self, Open};
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The system's allocator, counting the bytes alive.
struct Counting;

static LIVE: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        if !p.is_null() {
            LIVE.fetch_add(l.size() as isize, Relaxed);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(l);
        if !p.is_null() {
            LIVE.fetch_add(l.size() as isize, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l);
        LIVE.fetch_sub(l.size() as isize, Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = System.realloc(p, l, new);
        if !q.is_null() {
            LIVE.fetch_add(new as isize - l.size() as isize, Relaxed);
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// The heap is the whole binary's: one test at a time.
static ONE: Mutex<()> = Mutex::new(());

fn one() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bytes alive on the Rust heap.
fn live() -> isize {
    LIVE.load(Relaxed)
}

/// Bytes in use on the C heap (SDL's surfaces and textures, the Rust heap
/// too).
fn c_heap() -> isize {
    unsafe { libc::mallinfo2() }.uordblks as isize
}

fn threads() -> usize {
    fs::read_dir("/proc/self/task").unwrap().count()
}

/// An empty zip (its end record only).
const EMPTY_ZIP: [u8; 22] = [
    0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// `storage/roms` with `systems` system folders, each with 3 subfolders, a
/// game (`a.sfc`, the 4th line) and a zip (`b.zip`, the 5th); with
/// `empty_first`, an empty folder before them (as a fresh card's first
/// system). Both panes saved on `roms`.
fn world(systems: usize, empty_first: bool) -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let roms = dir.path().join("storage/roms");
    if empty_first {
        fs::create_dir_all(roms.join("00empty")).unwrap();
    }
    for n in 0..systems {
        let sys = roms.join(format!("sys{n:03}"));
        for d in ["d1", "d2", "d3"] {
            fs::create_dir_all(sys.join(d)).unwrap();
            fs::write(sys.join(d).join("x.sfc"), b"x").unwrap();
        }
        fs::write(sys.join("a.sfc"), vec![0u8; 4096]).unwrap();
        fs::write(sys.join("b.zip"), EMPTY_ZIP).unwrap();
    }
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    let state = State {
        left: PathBuf::from("/storage/roms"),
        right: PathBuf::from("/storage/roms"),
        ..State::default()
    };
    state.save(&cx.at(STATE)).unwrap();
    (dir, cx)
}

/// Arquivos as `--arquivos` opens it (B at Locais leaves the app), on the
/// card's mount table; `system`: this machine's mount table, statvfs and
/// disk labels instead.
fn stack_on(cx: &mut Cx, system: bool) -> (Stack, Shared) {
    let a = Arquivos::open(cx, true).shared();
    let card = vec![Mount {
        root: PathBuf::from("/storage"),
        dev: 0,
        source: "/dev/mmcblk0p2".into(),
        fs: Fs::Exfat,
        read_only: false,
    }];
    a.borrow_mut().mount_source = Arc::new(move || card.clone());
    if system {
        a.borrow_mut().mount_source = Arc::new(mounts::mounts);
        a.borrow_mut().probe = Probe::system();
    }
    let shared = Shared(a);
    cx.pending = Some(Open::Arquivos(shared.clone()));
    let mut stack = Stack::new(screens::build(ScreenId::S40a, cx));
    settle(&mut stack, cx);
    (stack, shared)
}

fn build(id: ScreenId, cx: &mut Cx) -> Box<dyn Screen> {
    screens::build(id, cx)
}

/// Polls the stack until its top has nothing loading (at most 5 s), then
/// once more for what came meanwhile (a look, a save).
fn settle(stack: &mut Stack, cx: &mut Cx) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(stack.poll(cx, &mut build), "Arquivos left");
        if !stack.top().loading() || Instant::now() >= end {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(stack.poll(cx, &mut build), "Arquivos left");
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) {
    assert!(stack.input(b, cx, &mut build), "Arquivos left on {b:?}");
    settle(stack, cx);
}

/// The console's run (rss.sh): →, A, ↓×3 A, B, B, ←, A, ↓×4 A, B×2.
const RUN: [Button; 17] = {
    use Button::*;
    [
        Right, A, Down, Down, Down, A, B, B, Left, A, Down, Down, Down, Down, A, B, B,
    ]
};

/// What the heaps hold after each block of `per` runs.
#[derive(Clone, Copy, Debug)]
struct Sample {
    live: isize,
    c_heap: isize,
    threads: usize,
}

fn sample() -> Sample {
    Sample {
        live: live(),
        c_heap: c_heap(),
        threads: threads(),
    }
}

/// `blocks` blocks of `per` runs, every step drawn on one canvas whose
/// caches live for the whole session, as the app draws: a sample before
/// the first and after each block. The samples' room is taken first, so
/// they keep nothing on the heap while it is measured.
fn session(stack: &mut Stack, cx: &mut Cx, blocks: usize, per: usize) -> Vec<Sample> {
    let steps = RUN.len() * per * blocks;
    let mut out = Vec::with_capacity(blocks + 1);
    let mut at = 0;
    let frames = drive(stack, cx, |stack, cx| {
        if at % (RUN.len() * per) == 0 && out.len() <= at / (RUN.len() * per) {
            out.push(sample());
        }
        if at == steps {
            return false;
        }
        press(stack, cx, RUN[at % RUN.len()]);
        at += 1;
        // The toast of a run is gone by the next one (33 s later).
        if at % RUN.len() == 0 {
            cx.toast = None;
        }
        true
    })
    .expect("an off-screen canvas");
    assert!(
        frames >= steps as u64 / 2,
        "{frames} frames for {steps} steps"
    );
    out
}

/// The ceiling on what `runs` runs may leave on the Rust heap once warm:
/// 64 bytes a run, ~1/1500 of what the console's RSS grew by (90-150 kB
/// a run). Bounded caches still filling (the text cache's widths) fit
/// under it; anything kept per visit does not.
fn ceiling(runs: usize) -> isize {
    64 * runs as isize
}

/// Checks the samples after the warm-up one: the Rust heap under the
/// ceiling, no thread more.
fn flat(what: &str, samples: &[Sample], per: usize) {
    let warm = samples[1];
    let last = *samples.last().unwrap();
    let runs = per * (samples.len() - 2);
    let kept = last.live - warm.live;
    eprintln!(
        "{what}: {runs} runs, Rust heap {} → {} ({:.1} B a run), C heap {} → {} ({:.1} B a run), threads {} → {}",
        warm.live,
        last.live,
        kept as f64 / runs as f64,
        warm.c_heap,
        last.c_heap,
        (last.c_heap - warm.c_heap) as f64 / runs as f64,
        warm.threads,
        last.threads,
    );
    assert!(
        kept < ceiling(runs),
        "{what}: {kept} bytes kept over {runs} runs (ceiling {}): {samples:?}",
        ceiling(runs)
    );
    assert_eq!(warm.threads, last.threads, "{what}: threads: {samples:?}");
}

#[test]
fn the_run_lands_where_the_console_does() {
    let _one = one();
    // A first system with files: its game's properties (S40i), its zip
    // (S16b), back to roms each time.
    let (_dir, mut cx) = world(4, false);
    let (mut stack, _a) = stack_on(&mut cx, false);
    let mut tops = Vec::new();
    for b in RUN {
        press(&mut stack, &mut cx, b);
        tops.push(stack.top_id());
    }
    assert_eq!(tops[5], ScreenId::S40i);
    assert_eq!(tops[14], ScreenId::S16b);
    assert_eq!(tops[16], ScreenId::S40a);
    // An empty first system (a fresh card): B, B goes to Locais and back
    // to the panes through Jogos, twice a run.
    let (dir, mut cx) = world(4, true);
    let (mut stack, a) = stack_on(&mut cx, false);
    let mut tops = Vec::new();
    for b in RUN {
        press(&mut stack, &mut cx, b);
        tops.push(stack.top_id());
    }
    assert_eq!(tops[7], ScreenId::S40b);
    assert_eq!(tops[9], ScreenId::S40a);
    assert_eq!(tops[16], ScreenId::S40b);
    assert_eq!(a.0.borrow().panes[0].dir, dir.path().join("storage/roms"));
}

/// 1000 runs through Locais (an empty first system, the card's 136
/// systems, this machine's mounts and labels), drawn: the Rust heap stays
/// under the ceiling and no thread is left behind.
#[test]
fn a_thousand_runs_through_locais_keep_the_heap_flat() {
    let _one = one();
    let (_dir, mut cx) = world(136, true);
    let (mut stack, _a) = stack_on(&mut cx, true);
    // The first block warms every cache; the next 20 are measured.
    let samples = session(&mut stack, &mut cx, 21, 50);
    flat("through Locais", &samples, 50);
}

/// 500 runs into a system's files (S40i, S16b), drawn: the same ceiling.
#[test]
fn five_hundred_runs_into_files_keep_the_heap_flat() {
    let _one = one();
    let (_dir, mut cx) = world(40, false);
    let (mut stack, _a) = stack_on(&mut cx, false);
    let samples = session(&mut stack, &mut cx, 11, 50);
    flat("into files", &samples, 50);
}

/// Idle on the panes, then on Locais, polled and drawn at 60 Hz for
/// `ARQ_IDLE_SECS` each (default 30), as the console sits between runs:
/// the heaps every 5 s. A probe, not a check: `--ignored --nocapture`.
#[test]
#[ignore]
fn idle_in_real_time() {
    let _one = one();
    let secs: u64 = std::env::var("ARQ_IDLE_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let (_dir, mut cx) = world(136, false);
    let (mut stack, _a) = stack_on(&mut cx, true);
    for phase in 0..2 {
        if phase == 1 {
            // roms is a root: B opens Locais.
            press(&mut stack, &mut cx, Button::B);
            assert_eq!(stack.top_id(), ScreenId::S40b);
        }
        let begin = Instant::now();
        let mut next = begin;
        let mut out = Vec::with_capacity(secs as usize / 5 + 2);
        drive(&mut stack, &mut cx, |stack, cx| {
            if Instant::now() >= next {
                out.push((begin.elapsed().as_secs(), sample()));
                next += Duration::from_secs(5);
            }
            if begin.elapsed() >= Duration::from_secs(secs) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(16));
            stack.poll(cx, &mut build)
        })
        .expect("an off-screen canvas");
        for (t, s) in out {
            eprintln!("{:?} {t:>4} s: {s:?}", stack.top_id());
        }
    }
}
