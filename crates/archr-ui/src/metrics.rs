//! Screen measures shared by the painters, the layouts and the theme. No
//! drawing.
use std::time::Instant;

/// Screen pixels per reference pixel: the 640×480 design fits whole, so
/// the same text keeps its size on screens of the same density.
pub fn scale(width: u32, height: u32) -> f32 {
    (width as f32 / 640.).min(height as f32 / 480.)
}

/// With `ARCHR_FRAME_STATS` set, a piece of work that took 5 ms or more is
/// logged by name (`theme view`, a frame's parts): what a slow frame spent.
pub fn span(name: &str, began: Instant) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("ARCHR_FRAME_STATS").is_some()) {
        return;
    }
    let ms = began.elapsed().as_secs_f32() * 1000.;
    if ms >= 5. {
        log::warn!("span {name}: {ms:.1} ms");
    }
}

/// The name a system shares its pictures with (`megadrive` → `genesis`).
pub fn shared_system(name: &str) -> Option<&'static str> {
    crate::system_names::shared(name)
}

/// The height in pixels of a box `fraction` of a screen `height` tall, as
/// `render::pixels` rounds it.
pub fn pixel_height(fraction: f32, height: u32) -> u32 {
    (fraction * height as f32).round().max(1.) as u32
}
