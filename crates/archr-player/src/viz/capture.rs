//! What the speakers play, for the visualizer: a thread reading the
//! default sink's monitor (`@DEFAULT_MONITOR@`) through pipewire-pulse at
//! 22 050 Hz, mono, s16, 1/30 s at a time, analysed there
//! ([`Spectrum`]); the screen takes the latest bands when it draws.
//!
//! A capture lives as long as the screen that started it: dropping it
//! tells the thread to stop, and it ends after its current read (at most
//! 1/30 s later; it is never joined, so a stalled server cannot hold the
//! screen). Nothing records while the visualizer is not on screen.
use super::spectrum::{Spectrum, BANDS};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// The capture's sample rate: the bands reach 11 kHz.
pub const RATE: u32 = 22_050;
/// Samples per read: 1/30 s, one analysis per drawn frame.
pub const CHUNK: usize = RATE as usize / 30;
/// How long `start` waits for the sound server.
const CONNECT_WAIT: Duration = Duration::from_millis(500);

/// The bands, peaks and beat of the last analysis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub bands: [f32; BANDS],
    pub peaks: [f32; BANDS],
    pub beat: bool,
    /// Analyses so far.
    pub seq: u64,
}

impl Default for Reading {
    fn default() -> Self {
        Reading {
            bands: [0.; BANDS],
            peaks: [0.; BANDS],
            beat: false,
            seq: 0,
        }
    }
}

struct Shared {
    stop: AtomicBool,
    running: AtomicBool,
    reading: Mutex<Reading>,
}

/// Whether a capture's thread still runs (also after the capture went).
#[derive(Clone)]
pub struct Watch(Arc<Shared>);

impl Watch {
    pub fn running(&self) -> bool {
        self.0.running.load(Ordering::SeqCst)
    }
}

pub struct Capture {
    shared: Arc<Shared>,
}

/// Clears `running` when the thread ends, whatever the way out.
struct Ended(Arc<Shared>);

impl Drop for Ended {
    fn drop(&mut self) {
        self.0.running.store(false, Ordering::SeqCst);
    }
}

impl Capture {
    /// Starts reading the default sink's monitor; None when the sound
    /// server cannot be reached (the screen falls back to KPlayer's
    /// synthetic spectrum).
    pub fn start() -> Option<Self> {
        let shared = Self::shared();
        let thread = shared.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name("archr-player-viz".into())
            .spawn(move || {
                let _ended = Ended(thread.clone());
                let simple = match monitor() {
                    Ok(simple) => {
                        let _ = tx.send(true);
                        simple
                    }
                    Err(error) => {
                        log::warn!("Archer Player: visualizer capture: {error}");
                        let _ = tx.send(false);
                        return;
                    }
                };
                let mut bytes = [0u8; CHUNK * 2];
                run(&thread, RATE, |buf| {
                    if simple.read(&mut bytes).is_err() {
                        return false;
                    }
                    for (s, b) in buf.iter_mut().zip(bytes.chunks_exact(2)) {
                        *s = f32::from(i16::from_ne_bytes([b[0], b[1]])) / 32768.;
                    }
                    true
                });
            });
        if spawned.is_err() {
            return None;
        }
        match rx.recv_timeout(CONNECT_WAIT) {
            Ok(true) => Some(Capture { shared }),
            _ => {
                shared.stop.store(true, Ordering::SeqCst);
                None
            }
        }
    }

    /// A capture fed by `reader`, which fills a buffer of [`CHUNK`]
    /// samples at `rate` and returns false when there is no more (tests,
    /// other sources).
    pub fn with_reader<R>(rate: u32, mut reader: R) -> Self
    where
        R: FnMut(&mut [f32]) -> bool + Send + 'static,
    {
        let shared = Self::shared();
        let thread = shared.clone();
        std::thread::spawn(move || {
            let _ended = Ended(thread.clone());
            run(&thread, rate, &mut reader);
        });
        Capture { shared }
    }

    fn shared() -> Arc<Shared> {
        Arc::new(Shared {
            stop: AtomicBool::new(false),
            running: AtomicBool::new(true),
            reading: Mutex::new(Reading::default()),
        })
    }

    /// The bands of the last analysis.
    pub fn latest(&self) -> [f32; BANDS] {
        self.reading().bands
    }

    /// The last analysis whole.
    pub fn reading(&self) -> Reading {
        *self
            .shared
            .reading
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub fn watch(&self) -> Watch {
        Watch(self.shared.clone())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }
}

/// Reads and analyses until told to stop or the source ends.
fn run(shared: &Shared, rate: u32, mut read: impl FnMut(&mut [f32]) -> bool) {
    let mut spectrum = Spectrum::new(rate);
    let mut buf = [0f32; CHUNK];
    let mut seq = 0;
    while !shared.stop.load(Ordering::SeqCst) {
        if !read(&mut buf) {
            break;
        }
        spectrum.push(&buf);
        seq += 1;
        let reading = Reading {
            bands: *spectrum.bands(),
            peaks: *spectrum.peaks(),
            beat: spectrum.beat(),
            seq,
        };
        *shared.reading.lock().unwrap_or_else(|e| e.into_inner()) = reading;
    }
}

/// A record stream on the default sink's monitor, 1/30 s per fragment.
fn monitor() -> Result<libpulse_simple_binding::Simple, String> {
    use libpulse_binding::def::BufferAttr;
    use libpulse_binding::sample::{Format, Spec};
    use libpulse_binding::stream::Direction;
    let spec = Spec {
        format: Format::S16NE,
        channels: 1,
        rate: RATE,
    };
    let attr = BufferAttr {
        maxlength: u32::MAX,
        tlength: u32::MAX,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: (CHUNK * 2) as u32,
    };
    libpulse_simple_binding::Simple::new(
        None,
        "Archer Player",
        Direction::Record,
        Some("@DEFAULT_MONITOR@"),
        "Visualizer",
        &spec,
        None,
        Some(&attr),
    )
    .map_err(|e| e.to_string().unwrap_or_else(|| format!("{e:?}")))
}
