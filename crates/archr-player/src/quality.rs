//! Qualidade padrão (S10b) and Automática's cap: the tallest picture the
//! daemon plays by itself when a stream or a film comes in several sizes
//! (S09h, S09i). The R36S family (RK3326) decodes H.264 in software and
//! holds 30 fps up to 480p (`docs/arch-player/medidas-plano3.md`), so it
//! starts on "Até 480p"; the RK3562 decodes in hardware and starts on
//! Automática, no taller than its screen.
use crate::app::Cx;
use serde::{Deserialize, Serialize};

/// Where the console says what it is.
pub const COMPATIBLE: &str = "/proc/device-tree/compatible";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// No taller than the screen.
    Auto,
    Max720,
    Max480,
}

impl Quality {
    /// S10b's order, which Left/Right walk.
    pub const ALL: [Quality; 3] = [Quality::Auto, Quality::Max720, Quality::Max480];

    pub fn label_key(self) -> &'static str {
        match self {
            Quality::Auto => "player.quality.auto",
            Quality::Max720 => "player.quality.max720",
            Quality::Max480 => "player.quality.max480",
        }
    }

    /// The next (`up`) or previous choice, wrapping.
    pub fn step(self, up: bool) -> Quality {
        let n = Quality::ALL.len();
        let at = Quality::ALL.iter().position(|q| *q == self).unwrap_or(0);
        Quality::ALL[if up { (at + 1) % n } else { (at + n - 1) % n }]
    }
}

/// The chip's default: "Até 480p" on the RK3326 (whatever its screen: the
/// decoder is the limit), Automática elsewhere. `compatible` is
/// /proc/device-tree/compatible (NUL-separated).
pub fn device_default(compatible: &str) -> Quality {
    if compatible
        .split('\0')
        .any(|c| c.trim() == "rockchip,rk3326")
    {
        Quality::Max480
    } else {
        Quality::Auto
    }
}

/// The Load's `max_height` for `q` on a screen `screen_h` lines tall.
pub fn max_height(q: Quality, screen_h: u32) -> u32 {
    match q {
        Quality::Auto => screen_h,
        Quality::Max720 => 720,
        Quality::Max480 => 480,
    }
}

/// The `max_height` a video's or stream's Load carries.
pub fn cap(cx: &Cx) -> Option<u32> {
    Some(max_height(effective(cx), cx.screen_h))
}

/// What S10b shows and the Load uses: the user's choice, else the chip's.
pub fn effective(cx: &Cx) -> Quality {
    cx.prefs.quality.unwrap_or_else(|| {
        device_default(&std::fs::read_to_string(cx.at(COMPATIBLE)).unwrap_or_default())
    })
}
