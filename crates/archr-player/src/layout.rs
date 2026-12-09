//! The mock-ups' three size classes and their metrics.
//!
//! Sizes come from `docs/arch-player/maquetes/tokens.css`, where 1rem is one
//! reference pixel of the 640x480 screen, scaled like the launcher by
//! min(w/640, h/480): 720x720 is 1.125, 1024x768 is 1.6. Square screens
//! (w/h < 1.2, build.js) stack the side art above the list, so their cover
//! is the mock-ups' square one.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    /// 640x480 and the 4:3 / wide screens up to it (480x320, 854x480, 960x544).
    Small,
    /// 720x720 and every screen with w/h < 1.2.
    Square,
    /// 1024x768 and the wide screens from scale 1.3 up (1280x720).
    Large,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Metrics {
    pub class: Class,
    /// min(w/640, h/480).
    pub scale: f32,
    pub w: u32,
    pub h: u32,
    /// Side margin (`--m`, 16).
    pub pad: i32,
    /// Top bar (`.top`, 52) and footer (`.foot`, 48).
    pub top_h: i32,
    pub foot_h: i32,
    /// List row (`.r`, 44) and two-line row (`.r.two`, 54).
    pub row_h: i32,
    pub row2_h: i32,
    /// Gap between list rows (`.list`, 2) and between items (`.row-f`, 10).
    pub row_gap: i32,
    pub gap: i32,
    /// Side cover of the library (`.side .cover`, 196; square 120).
    pub cover: i32,
    /// Cover in a list row (`songRow`, 40).
    pub row_cover: i32,
    /// Capsules: top bar crumb (28), status (30), tabs (36), hints (34).
    pub crumb_h: i32,
    pub status_h: i32,
    pub tabs_h: i32,
    pub hints_h: i32,
    /// Button glyph in the hints (`.btn-g`, 22) and L1/R1 keys (`.key`, 26x20).
    pub glyph: i32,
    pub key_w: i32,
    pub key_h: i32,
    /// Corner radii (`--r-item` 12, `--r-card` 18).
    pub r_item: f32,
    pub r_card: f32,
    /// `.ttl` 20, `.r .t` 16, `.hint`/`.sub` 15, `.small` 14.
    pub title_px: u16,
    pub body_px: u16,
    pub hint_px: u16,
    pub small_px: u16,
    /// build.js: no text below 14 * scale.
    pub min_px: f32,
}

impl Metrics {
    /// `reference` px of the 640x480 mock-ups at this scale (at least 1).
    pub fn px(&self, reference: f32) -> i32 {
        ((reference * self.scale).round() as i32).max(1)
    }
}

/// The class and metrics of a `w`x`h` screen; any size, 0 included.
pub fn metrics(w: u32, h: u32) -> Metrics {
    let (fw, fh) = (w.max(1) as f32, h.max(1) as f32);
    let scale = (fw / 640.).min(fh / 480.).max(0.01);
    let class = if fw / fh < 1.2 {
        Class::Square
    } else if scale >= 1.3 {
        Class::Large
    } else {
        Class::Small
    };
    let px = |reference: f32| ((reference * scale).round() as i32).max(1);
    // Text rounds up: a size never drops below the mock-ups' (build.js
    // checks 14 * scale with 0.05 px of slack).
    let text = |reference: f32| ((reference * scale - 0.01).ceil() as u16).max(1);
    Metrics {
        class,
        scale,
        w,
        h,
        pad: px(16.),
        top_h: px(52.),
        foot_h: px(48.),
        row_h: px(44.),
        row2_h: px(54.),
        row_gap: px(2.),
        gap: px(10.),
        cover: px(if class == Class::Square { 120. } else { 196. }),
        row_cover: px(40.),
        crumb_h: px(28.),
        status_h: px(30.),
        tabs_h: px(36.),
        hints_h: px(34.),
        glyph: px(22.),
        key_w: px(26.),
        key_h: px(20.),
        r_item: 12. * scale,
        r_card: 18. * scale,
        title_px: text(20.),
        body_px: text(16.),
        hint_px: text(15.),
        small_px: text(14.),
        min_px: 14. * scale,
    }
}
