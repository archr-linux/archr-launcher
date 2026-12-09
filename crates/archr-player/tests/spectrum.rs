//! The visualizer's analysis (viz::spectrum): a 1024-point FFT over the
//! last samples, 32 log-spaced bands, peaks that fall slowly and a kick
//! detector, fed with generated signals at the capture's rate.
use archr_player::viz::{Spectrum, BANDS};
use std::f32::consts::TAU;

const RATE: u32 = 22_050;
/// What the capture reads at a time: 1/30 s.
const CHUNK: usize = 735;

fn sine(freq: f32, amp: f32, from: usize, n: usize) -> Vec<f32> {
    (from..from + n)
        .map(|i| amp * (TAU * freq * i as f32 / RATE as f32).sin())
        .collect()
}

fn band_with(s: &Spectrum, hz: f32) -> usize {
    (0..BANDS)
        .find(|&i| {
            let (lo, hi) = s.band_hz(i);
            hz >= lo && hz < hi
        })
        .expect("a band holds the frequency")
}

fn loudest(bands: &[f32; BANDS]) -> usize {
    (0..BANDS)
        .max_by(|&a, &b| bands[a].total_cmp(&bands[b]))
        .unwrap()
}

#[test]
fn sine_1khz_peaks_in_its_band() {
    let mut s = Spectrum::new(RATE);
    let mut at = 0;
    for _ in 0..4 {
        s.push(&sine(1000., 0.5, at, CHUNK));
        at += CHUNK;
    }
    let k = band_with(&s, 1000.);
    let bands = *s.bands();
    assert_eq!(loudest(&bands), k, "1 kHz lands in its band: {bands:?}");
    assert!(bands[k] > 0.7, "a -6 dB sine is loud: {}", bands[k]);
    for (i, v) in bands.iter().enumerate() {
        if i.abs_diff(k) >= 4 {
            assert!(*v < 0.2 * bands[k], "band {i} far from 1 kHz is quiet: {v}");
        }
    }
    // The bands cover the audible range up to the capture's Nyquist.
    assert!(s.band_hz(0).0 <= 60.);
    assert!(s.band_hz(BANDS - 1).1 >= 10_000.);
}

#[test]
fn silence_gives_zero_bands() {
    let mut s = Spectrum::new(RATE);
    assert_eq!(s.bands(), &[0.; BANDS], "nothing pushed yet");
    for _ in 0..3 {
        s.push(&[0.; CHUNK]);
    }
    assert_eq!(s.bands(), &[0.; BANDS]);
    assert_eq!(s.peaks(), &[0.; BANDS]);
    assert!(!s.beat());
    // After sound, silence brings every band back to zero.
    s.push(&sine(440., 0.8, 0, 2048));
    assert!(s.bands().iter().any(|v| *v > 0.5));
    for _ in 0..60 {
        s.push(&[0.; CHUNK]);
    }
    assert_eq!(s.bands(), &[0.; BANDS], "two seconds of silence");
}

#[test]
fn peaks_decay_over_time() {
    let mut s = Spectrum::new(RATE);
    let mut at = 0;
    // Half a second of 2 kHz.
    for _ in 0..15 {
        s.push(&sine(2000., 0.7, at, CHUNK));
        at += CHUNK;
    }
    let k = band_with(&s, 2000.);
    let top = s.peaks()[k];
    assert!(top > 0.7, "the peak follows the band up: {top}");
    assert!(
        (s.peaks()[k] - s.bands()[k]).abs() < 1e-6,
        "while it sounds, the peak sits on the band"
    );
    // Then silence: the band drops at once, the peak falls slowly.
    let mut last = top;
    for chunk in 1..=90 {
        s.push(&[0.; CHUNK]);
        let (band, peak) = (s.bands()[k], s.peaks()[k]);
        assert!(peak <= last + 1e-6, "a peak never rises in silence");
        assert!(peak >= band, "a peak is never under its band");
        if chunk == 6 {
            // 0.2 s later.
            assert!(band < 0.05, "the band fell: {band}");
            assert!(peak > top - 0.15, "the peak only began to fall: {peak}");
            assert!(peak < top, "but it fell: {peak}");
        }
        last = peak;
    }
    assert_eq!(s.peaks()[k], 0., "three seconds later it is down");
}

/// A kick drum: 60 Hz falling over 90 ms, every `period` samples.
fn kicks(seconds: f32, period: usize) -> Vec<f32> {
    let n = (seconds * RATE as f32) as usize;
    (0..n)
        .map(|i| {
            let t = (i % period) as f32 / RATE as f32;
            0.9 * (-t / 0.09).exp() * (TAU * 60. * t).sin()
        })
        .collect()
}

#[test]
fn beat_on_kick_pattern() {
    // 120 BPM: a kick every half second, for 4 s.
    let period = RATE as usize / 2;
    let signal = kicks(4., period);
    let mut s = Spectrum::new(RATE);
    let mut beats = Vec::new();
    for (n, chunk) in signal.chunks(CHUNK).enumerate() {
        s.push(chunk);
        if s.beat() {
            beats.push(n * CHUNK);
        }
    }
    assert_eq!(beats.len(), 8, "one beat per kick: at samples {beats:?}");
    for (i, at) in beats.iter().enumerate() {
        let onset = i * period;
        assert!(
            *at >= onset && *at < onset + 3 * CHUNK,
            "beat {i} at sample {at}, the kick at {onset}"
        );
    }
    // A steady tone is no beat after its start.
    let mut s = Spectrum::new(RATE);
    let mut count = 0;
    let mut at = 0;
    for _ in 0..60 {
        s.push(&sine(60., 0.8, at, CHUNK));
        at += CHUNK;
        count += usize::from(s.beat());
    }
    assert!(count <= 1, "a held bass note beats {count} times");
}
