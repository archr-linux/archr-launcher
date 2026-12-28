//! The four palettes (Sistema › Clássico › Paleta): the only visual choice.

/// Four tones, background first, as RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette(pub [[u8; 3]; 4]);

pub const VERDE: Palette = Palette([
    [0xc8, 0xd8, 0x9a],
    [0x8b, 0xa8, 0x32],
    [0x3d, 0x6b, 0x35],
    [0x13, 0x30, 0x1a],
]);
pub const CINZA: Palette = Palette([
    [0xdc, 0xdc, 0xd2],
    [0xa3, 0xa3, 0x9a],
    [0x5c, 0x5c, 0x55],
    [0x1e, 0x1e, 0x1c],
]);
pub const AMBAR: Palette = Palette([
    [0xf7, 0xdc, 0xa4],
    [0xc9, 0x8e, 0x3a],
    [0x6e, 0x43, 0x18],
    [0x24, 0x13, 0x0a],
]);
pub const CONTRASTE: Palette = Palette([
    [0xff, 0xff, 0xff],
    [0xb4, 0xb4, 0xb4],
    [0x50, 0x50, 0x50],
    [0x00, 0x00, 0x00],
]);

/// The saved key and its values.
pub const KEY: &str = "launcher.mini.palette";

impl Palette {
    /// The palette `launcher.mini.palette` names; Verde by default.
    pub fn named(name: &str) -> Self {
        match name {
            "cinza" => CINZA,
            "ambar" => AMBAR,
            "contraste" => CONTRASTE,
            _ => VERDE,
        }
    }
    /// The tones as XRGB8888 pixels.
    pub fn xrgb(&self) -> [u32; 4] {
        self.0
            .map(|[r, g, b]| u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
    }
}
