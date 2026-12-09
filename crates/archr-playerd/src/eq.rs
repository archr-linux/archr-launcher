//! The equalizer: VLC 3's 18 presets (KPlayer used libVLC's), applied as
//! one labelled libavfilter chain on ISO bands.
//!
//! Preset values copied verbatim from VLC 3.0.21
//! modules/audio_filter/equalizer_presets.h:
//!   Copyright (C) 2004 VLC authors and VideoLAN. Authors: Laurent Aimar.
//!   GNU Lesser General Public License 2.1 or later.
//! (-1.11022e-15 in the original is written 0.0 here.)

pub struct Preset {
    pub id: &'static str,
    /// dB, as VLC defines it (12 = unity there; see `filter`).
    pub preamp: f32,
    /// dB per band, 31 Hz to 16 kHz.
    pub gains: [f32; 10],
}

/// ISO 10-band centres, Hz.
pub const BANDS: [u32; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/// VLC mixes the dry signal at x0.25 (EQZ_IN_FACTOR) before its preamp:
/// its effective gain is preamp - 12.04 dB.
const VLC_IN_FACTOR_DB: f32 = 12.0;

const fn p(id: &'static str, preamp: f32, gains: [f32; 10]) -> Preset {
    Preset { id, preamp, gains }
}

pub const PRESETS: [Preset; 18] = [
    p("flat", 12.0, [0.0; 10]),
    p(
        "classical",
        12.0,
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -7.2, -7.2, -7.2, -9.6],
    ),
    p(
        "club",
        6.0,
        [0.0, 0.0, 8.0, 5.6, 5.6, 5.6, 3.2, 0.0, 0.0, 0.0],
    ),
    p(
        "dance",
        5.0,
        [9.6, 7.2, 2.4, 0.0, 0.0, -5.6, -7.2, -7.2, 0.0, 0.0],
    ),
    p(
        "fullbass",
        5.0,
        [-8.0, 9.6, 9.6, 5.6, 1.6, -4.0, -8.0, -10.4, -11.2, -11.2],
    ),
    p(
        "fullbasstreble",
        4.0,
        [7.2, 5.6, 0.0, -7.2, -4.8, 1.6, 8.0, 11.2, 12.0, 12.0],
    ),
    p(
        "fulltreble",
        3.0,
        [-9.6, -9.6, -9.6, -4.0, 2.4, 11.2, 16.0, 16.0, 16.0, 16.8],
    ),
    p(
        "headphones",
        4.0,
        [4.8, 11.2, 5.6, -3.2, -2.4, 1.6, 4.8, 9.6, 12.8, 14.4],
    ),
    p(
        "largehall",
        5.0,
        [10.4, 10.4, 5.6, 5.6, 0.0, -4.8, -4.8, -4.8, 0.0, 0.0],
    ),
    p(
        "live",
        7.0,
        [-4.8, 0.0, 4.0, 5.6, 5.6, 5.6, 4.0, 2.4, 2.4, 2.4],
    ),
    p(
        "party",
        6.0,
        [7.2, 7.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 7.2, 7.2],
    ),
    p(
        "pop",
        6.0,
        [-1.6, 4.8, 7.2, 8.0, 5.6, 0.0, -2.4, -2.4, -1.6, -1.6],
    ),
    p(
        "reggae",
        8.0,
        [0.0, 0.0, 0.0, -5.6, 0.0, 6.4, 6.4, 0.0, 0.0, 0.0],
    ),
    p(
        "rock",
        5.0,
        [8.0, 4.8, -5.6, -8.0, -3.2, 4.0, 8.8, 11.2, 11.2, 11.2],
    ),
    p(
        "ska",
        6.0,
        [-2.4, -4.8, -4.0, 0.0, 4.0, 5.6, 8.8, 9.6, 11.2, 9.6],
    ),
    p(
        "soft",
        5.0,
        [4.8, 1.6, 0.0, -2.4, 0.0, 4.0, 8.0, 9.6, 11.2, 12.0],
    ),
    p(
        "softrock",
        7.0,
        [4.0, 4.0, 2.4, 0.0, -4.0, -5.6, -3.2, 0.0, 2.4, 8.8],
    ),
    p(
        "techno",
        5.0,
        [8.0, 5.6, 0.0, -5.6, -4.8, 0.0, 8.0, 9.6, 9.6, 8.8],
    ),
];

/// The mpv audio filter for a preset: None = unknown id, Some(None) = flat
/// (no filter at all).
pub fn filter(id: &str) -> Option<Option<String>> {
    let preset = PRESETS.iter().find(|p| p.id == id)?;
    if preset.id == "flat" {
        return Some(None);
    }
    let mut f = String::from("lavfi=[");
    for (band, gain) in BANDS.iter().zip(preset.gains) {
        f.push_str(&format!("equalizer=f={band}:t=o:w=1:g={gain:.1},"));
    }
    f.push_str(&format!(
        "volume={:.1}dB]",
        preset.preamp - VLC_IN_FACTOR_DB
    ));
    Some(Some(f))
}
