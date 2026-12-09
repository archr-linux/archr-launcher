//! The spectrum the visualizer draws: 32 bands from 0 (silence) to 1
//! (full scale), with peaks that fall slowly and a kick detector.
//!
//! [`Spectrum`] analyses real audio: the last [`FFT_N`] samples through a
//! Hann window and a real FFT of our own (radix-2, a 512-point complex
//! transform plus the split that makes it a 1024-point real one), the
//! magnitudes in log-spaced bands as 60 dB of level. Every table is made
//! once in `new`; `push` allocates nothing.
//!
//! [`Synthetic`] is KPlayer's generator (F051, `screensaver.h`
//! `ss_update_spectrum`), kept as the fallback when there is no capture:
//! sines and cosines with a kick and a snare at a tempo taken from the
//! title, at 14 % of the energy while paused.
use std::f32::consts::TAU;

pub const BANDS: usize = 32;
/// Samples per analysis.
pub const FFT_N: usize = 1024;
const HALF: usize = FFT_N / 2;
/// The level scale: this many dB below full scale is 0.
const RANGE_DB: f32 = 60.;
/// Lowest band edge.
const LOW_HZ: f32 = 40.;
/// Highest band edge (or the Nyquist frequency, when lower).
const HIGH_HZ: f32 = 16_000.;
/// A falling band keeps this much of itself per 1/30 s (KPlayer's 0.48).
const FALL_KEEP: f32 = 0.48;
/// A peak falls this much per second (KPlayer: 0.015 a frame at 30 fps).
const PEAK_FALL: f32 = 0.45;
/// Below this a falling band is silence.
const FLOOR: f32 = 0.01;
/// Bands at or under this frequency make the kick detector's level.
const BASS_HZ: f32 = 150.;
/// A kick: the bass level rising by this much from one push to the next,
/// to at least `BEAT_LEVEL`, no sooner than `BEAT_GAP` s after the last.
const BEAT_RISE: f32 = 0.15;
const BEAT_LEVEL: f32 = 0.35;
const BEAT_GAP: f32 = 0.15;

pub struct Spectrum {
    rate: u32,
    /// The last `FFT_N` samples, `at` the oldest.
    ring: Box<[f32; FFT_N]>,
    at: usize,
    window: Box<[f32; FFT_N]>,
    /// e^(-2πik/N) for k in 0..=N/2: the split's twiddles (cos, sin);
    /// every other one is the half-size transform's.
    cos: Box<[f32; HALF + 1]>,
    sin: Box<[f32; HALF + 1]>,
    /// Bit reversal of the 512-point transform.
    reverse: Box<[u16; HALF]>,
    re: Box<[f32; HALF]>,
    im: Box<[f32; HALF]>,
    /// Each band's bins, `[from, to)`.
    bins: [(u16, u16); BANDS],
    /// Bands with their top at or under `BASS_HZ`.
    bass_bands: usize,
    bands: [f32; BANDS],
    peaks: [f32; BANDS],
    bass: f32,
    beat: bool,
    since_beat: f32,
}

impl Spectrum {
    pub fn new(rate: u32) -> Self {
        let rate = rate.max(2);
        let mut window = Box::new([0.; FFT_N]);
        for (i, w) in window.iter_mut().enumerate() {
            *w = 0.5 - 0.5 * (TAU * i as f32 / FFT_N as f32).cos();
        }
        let mut cos = Box::new([0.; HALF + 1]);
        let mut sin = Box::new([0.; HALF + 1]);
        for k in 0..=HALF {
            let a = -TAU * k as f32 / FFT_N as f32;
            cos[k] = a.cos();
            sin[k] = a.sin();
        }
        let bits = HALF.trailing_zeros();
        let mut reverse = Box::new([0u16; HALF]);
        for (i, r) in reverse.iter_mut().enumerate() {
            *r = ((i as u32).reverse_bits() >> (32 - bits)) as u16;
        }
        let bin_hz = rate as f32 / FFT_N as f32;
        let top = HIGH_HZ.min(rate as f32 / 2.);
        let ratio = (top / LOW_HZ).powf(1. / BANDS as f32);
        let mut bins = [(0u16, 0u16); BANDS];
        // Each band takes the bins whose centres fall in its edges, at
        // least one; narrow low bands push the next ones up a bin.
        let mut next = ((LOW_HZ / bin_hz).round() as usize).max(1);
        for (i, b) in bins.iter_mut().enumerate() {
            let hi_hz = LOW_HZ * ratio.powi(i as i32 + 1);
            let mut to = ((hi_hz / bin_hz).round() as usize).max(next + 1);
            if i == BANDS - 1 {
                to = to.max((top / bin_hz).round() as usize);
            }
            let to = to.min(HALF);
            let from = next.min(to.saturating_sub(1));
            *b = (from as u16, to as u16);
            next = to;
        }
        let bass_bands = bins
            .iter()
            .take_while(|(_, to)| (f32::from(*to) - 0.5) * bin_hz <= BASS_HZ)
            .count()
            .max(1);
        Spectrum {
            rate,
            ring: Box::new([0.; FFT_N]),
            at: 0,
            window,
            cos,
            sin,
            reverse,
            re: Box::new([0.; HALF]),
            im: Box::new([0.; HALF]),
            bins,
            bass_bands,
            bands: [0.; BANDS],
            peaks: [0.; BANDS],
            bass: 0.,
            beat: false,
            since_beat: f32::MAX,
        }
    }

    /// The frequencies band `i` covers, in Hz: its bins' edges.
    pub fn band_hz(&self, i: usize) -> (f32, f32) {
        let bin_hz = self.rate as f32 / FFT_N as f32;
        let (from, to) = self.bins[i.min(BANDS - 1)];
        (
            (f32::from(from) - 0.5).max(0.) * bin_hz,
            (f32::from(to) - 0.5) * bin_hz,
        )
    }

    /// New mono samples (-1..1): analyses the last [`FFT_N`] once.
    pub fn push(&mut self, mono: &[f32]) {
        if mono.is_empty() {
            return;
        }
        let tail = &mono[mono.len().saturating_sub(FFT_N)..];
        for &s in tail {
            self.ring[self.at] = s;
            self.at = (self.at + 1) % FFT_N;
        }
        let dt = mono.len() as f32 / self.rate as f32;
        self.analyse(dt);
    }

    pub fn bands(&self) -> &[f32; BANDS] {
        &self.bands
    }

    pub fn peaks(&self) -> &[f32; BANDS] {
        &self.peaks
    }

    /// A kick began in the last push.
    pub fn beat(&self) -> bool {
        self.beat
    }

    fn analyse(&mut self, dt: f32) {
        // Even samples to the real part, odd ones to the imaginary, in
        // bit-reversed order, windowed, oldest first.
        for n in 0..HALF {
            let r = self.reverse[n] as usize;
            let a = (self.at + 2 * n) % FFT_N;
            let b = (a + 1) % FFT_N;
            self.re[r] = self.ring[a] * self.window[2 * n];
            self.im[r] = self.ring[b] * self.window[2 * n + 1];
        }
        self.fft();
        // Full scale through the Hann window peaks at N/4.
        let scale = 4. / FFT_N as f32;
        let keep = FALL_KEEP.powf(dt * 30.);
        let fall = PEAK_FALL * dt;
        let mut bass = 0.;
        for i in 0..BANDS {
            let (from, to) = self.bins[i];
            let mut power = 0f32;
            for k in from as usize..to as usize {
                power = power.max(self.bin_power(k));
            }
            let level = if power > 0. {
                let db = 10. * (power * scale * scale).log10();
                ((db + RANGE_DB) / RANGE_DB).clamp(0., 1.)
            } else {
                0.
            };
            if i < self.bass_bands {
                bass += level;
            }
            let band = &mut self.bands[i];
            *band = if level >= *band {
                level
            } else {
                let v = *band * keep + level * (1. - keep);
                if v < FLOOR {
                    0.
                } else {
                    v
                }
            };
            let peak = &mut self.peaks[i];
            *peak = (*peak - fall).max(*band).max(0.);
        }
        let bass = bass / self.bass_bands as f32;
        self.since_beat += dt;
        self.beat =
            bass - self.bass >= BEAT_RISE && bass >= BEAT_LEVEL && self.since_beat >= BEAT_GAP;
        if self.beat {
            self.since_beat = 0.;
        }
        self.bass = bass;
    }

    /// |X[k]|² of the 1024-point real transform from the 512-point
    /// complex one: X[k] = (Z[k] + Z*[M-k]) / 2 - i e^(-2πik/N) (Z[k] - Z*[M-k]) / 2.
    fn bin_power(&self, k: usize) -> f32 {
        let j = (HALF - k) % HALF;
        let (zr, zi) = (self.re[k % HALF], self.im[k % HALF]);
        let (cr, ci) = (self.re[j], -self.im[j]);
        let (er, ei) = ((zr + cr) * 0.5, (zi + ci) * 0.5);
        let (dr, di) = ((zr - cr) * 0.5, (zi - ci) * 0.5);
        // -i (d) = (di, -dr); times the twiddle (c, s).
        let (c, s) = (self.cos[k], self.sin[k]);
        let (or, oi) = (di * c + dr * s, di * s - dr * c);
        let (xr, xi) = (er + or, ei + oi);
        xr * xr + xi * xi
    }

    /// In-place iterative radix-2 FFT of `re`/`im` (already bit-reversed).
    fn fft(&mut self) {
        let mut len = 2;
        while len <= HALF {
            // The half-size transform's twiddle e^(-2πij/len) is the
            // table's entry j * (N / len).
            let step = FFT_N / len;
            for start in (0..HALF).step_by(len) {
                for j in 0..len / 2 {
                    let (c, s) = (self.cos[j * step], self.sin[j * step]);
                    let (a, b) = (start + j, start + j + len / 2);
                    let (br, bi) = (self.re[b], self.im[b]);
                    let (tr, ti) = (br * c - bi * s, br * s + bi * c);
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                }
            }
            len *= 2;
        }
    }
}

/// KPlayer's synthetic spectrum (F051), one step per drawn frame.
pub struct Synthetic {
    seed: u32,
    bands: [f32; BANDS],
    peaks: [f32; BANDS],
}

impl Synthetic {
    /// The tempo comes from `title` (KPlayer: the title, else "kplayer").
    pub fn new(title: &str) -> Self {
        let mut s = Synthetic {
            seed: 0,
            bands: [0.; BANDS],
            peaks: [0.; BANDS],
        };
        s.retitle(title);
        s
    }

    pub fn retitle(&mut self, title: &str) {
        let src = if title.is_empty() { "kplayer" } else { title };
        self.seed = src
            .bytes()
            .fold(37u32, |s, b| s.wrapping_mul(31).wrapping_add(u32::from(b)));
    }

    /// The spectrum at `t` seconds; `live` false (paused, stopped) keeps
    /// 14 % of the energy.
    pub fn update(&mut self, t: f32, live: bool) {
        let energy = if live { 1. } else { 0.14 };
        let seed = self.seed;
        let bpm_hz = 1.75 + (seed % 55) as f32 * 0.014;
        let phase = (t * bpm_hz).rem_euclid(1.);
        let kick = (1. - phase * 2.8).max(0.).powf(2.2);
        let snare = (1. - (phase - 0.5).abs() * 5.).max(0.).powf(2.);
        let s17 = (seed % 17) as f32;
        for i in 0..BANDS {
            let fi = i as f32 / 31.;
            let w1 = 0.5 + 0.5 * (t * (2.6 + fi * 4.5) + fi * 9. + s17).sin();
            let w2 = 0.5 + 0.5 * (t * (4.1 + (1. - fi) * 3.8) - fi * 6.5).cos();
            let w3 = 0.5 + 0.5 * (t * 7.8 + i as f32 * 1.37).sin();
            let mut raw = 0.16 + 0.42 * w1 * w2 + 0.20 * w3;
            if i < 8 {
                raw += kick * (0.58 - fi * 0.8);
            } else if i < 20 {
                raw += snare * 0.34 + kick * 0.14;
            } else {
                raw += snare * 0.26 + w3 * 0.24;
            }
            let raw = (raw * energy).clamp(0.04, 1.);
            let band = self.bands[i] * 0.48 + raw * 0.52;
            self.bands[i] = band;
            let peak = &mut self.peaks[i];
            *peak = if band > *peak {
                band
            } else {
                (*peak - 0.015).max(band)
            };
        }
    }

    pub fn bands(&self) -> &[f32; BANDS] {
        &self.bands
    }

    pub fn peaks(&self) -> &[f32; BANDS] {
        &self.peaks
    }
}
