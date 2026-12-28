//! The logical screen: a grid of pixels in four tones, drawn at a whole
//! scale. Only lines, boxes and bitmap text, exactly as the mock-ups'
//! renderer (docs/launcher-minimal/maquetes/lib.js), which is the contract.
use crate::font::Size;

/// Tone 0 is the background, 1 faint lines, 2 secondary text, 3 text and
/// lines; the selection bar is tone 3 with its text in tone 0.
pub type Tone = u8;

/// One row of a list (the mock-ups' `ROW`): the 10 px font's line.
pub const ROW: i32 = 14;

/// The whole scale that leaves at least 320×240 logical pixels, never
/// below 2; "large text" takes one more, down to 160 logical pixels wide.
pub fn scale_for(width: u32, height: u32, large: bool) -> u32 {
    let base = (width / 320).min(height / 240).max(2);
    if large && width / (base + 1) >= 160 && height / (base + 1) >= 120 {
        base + 1
    } else {
        base
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// How a text is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub size: Size,
    pub tone: Tone,
    pub align: Align,
    /// Cut to this width with "…".
    pub max: Option<i32>,
    pub upper: bool,
}
impl Default for Text {
    fn default() -> Self {
        Self {
            size: Size::Text,
            tone: 3,
            align: Align::Left,
            max: None,
            upper: false,
        }
    }
}
impl Text {
    pub fn tone(tone: Tone) -> Self {
        Self {
            tone,
            ..Self::default()
        }
    }
    pub fn right(mut self) -> Self {
        self.align = Align::Right;
        self
    }
    pub fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn max(mut self, max: i32) -> Self {
        self.max = Some(max);
        self
    }
    pub fn title(mut self) -> Self {
        self.size = Size::Title;
        self
    }
    pub fn upper(mut self) -> Self {
        self.upper = true;
        self
    }
}

pub struct Grid {
    pub w: i32,
    pub h: i32,
    pub scale: u32,
    /// One tone a pixel, row after row.
    pub px: Vec<u8>,
    /// Every text drawn since `clear`, when kept (tests read what a
    /// screen says); None, the console's case, keeps nothing.
    pub said: Option<Vec<String>>,
}

impl Grid {
    /// A grid for a `width`×`height` screen.
    pub fn new(width: u32, height: u32, large: bool) -> Self {
        let scale = scale_for(width, height, large);
        let (w, h) = ((width / scale) as i32, (height / scale) as i32);
        Self {
            w,
            h,
            scale,
            px: vec![0; (w * h) as usize],
            said: None,
        }
    }
    /// Two columns (list and panel) only from 320 logical pixels on.
    pub fn wide(&self) -> bool {
        self.w >= 320
    }
    pub fn clear(&mut self) {
        self.px.fill(0);
        if let Some(said) = self.said.as_mut() {
            said.clear();
        }
    }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, tone: Tone) {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(self.w), (y + h).min(self.h));
        if x0 >= x1 {
            return;
        }
        for row in y0..y1 {
            let at = (row * self.w) as usize;
            self.px[at + x0 as usize..at + x1 as usize].fill(tone);
        }
    }
    pub fn dot(&mut self, x: i32, y: i32, tone: Tone) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = tone;
        }
    }
    pub fn hl(&mut self, x: i32, y: i32, w: i32, tone: Tone) {
        self.fill(x, y, w, 1, tone);
    }
    pub fn vl(&mut self, x: i32, y: i32, h: i32, tone: Tone) {
        self.fill(x, y, 1, h, tone);
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, tone: Tone) {
        self.hl(x, y, w, tone);
        self.hl(x, y + h - 1, w, tone);
        self.vl(x, y, h, tone);
        self.vl(x + w - 1, y, h, tone);
    }
    /// A menu box: a double 1 px border on a plain background.
    pub fn double_box(&mut self, x: i32, y: i32, w: i32, h: i32, title: Option<&str>) {
        self.fill(x - 2, y - 2, w + 4, h + 4, 0);
        self.rect(x, y, w, h, 3);
        self.rect(x + 2, y + 2, w - 4, h - 4, 3);
        if let Some(title) = title {
            let tw = self.measure(title, Size::Text);
            self.fill(x + 8, y, tw + 6, 5, 0);
            self.text(x + 11, y - 5, title, Text::default());
        }
    }
    /// A dotted line (a faint separator).
    pub fn dots(&mut self, x: i32, y: i32, w: i32, tone: Tone) {
        for i in (0..w.max(0)).step_by(2) {
            self.dot(x + i, y, tone);
        }
    }
    pub fn measure(&self, text: &str, size: Size) -> i32 {
        size.font().measure(text)
    }
    /// Draws `text` with its line's top at `y`; returns its width.
    pub fn text(&mut self, x: i32, y: i32, text: &str, style: Text) -> i32 {
        let font = style.size.font();
        let upper;
        let mut text = if style.upper {
            upper = text.to_uppercase();
            upper.as_str()
        } else {
            text
        };
        let cut;
        let mut w = font.measure(text);
        if let Some(max) = style.max.filter(|max| w > *max) {
            let mut end = text.len();
            let mut indices = text.char_indices().map(|(i, _)| i).rev();
            while end > 0 && font.measure(&text[..end]) + font.measure("…") > max {
                end = indices.next().unwrap_or(0);
            }
            cut = format!("{}…", text[..end].trim_end());
            text = cut.as_str();
            w = font.measure(text);
        }
        let x = match style.align {
            Align::Left => x,
            Align::Right => x - w,
            Align::Center => x - w.div_euclid(2),
        };
        if let Some(said) = self.said.as_mut() {
            said.push(text.to_owned());
        }
        let base = y + font.ascent;
        let mut cx = x;
        for ch in text.chars() {
            let glyph = font.glyph(ch);
            let per_row = ((glyph.w + 7) / 8) as usize;
            for (r, row) in font.rows(glyph).chunks(per_row.max(1)).enumerate() {
                for k in 0..glyph.w {
                    if row[(k / 8) as usize] & (0x80 >> (k % 8)) != 0 {
                        self.dot(
                            cx + glyph.x + k,
                            base - glyph.y - glyph.h + r as i32,
                            style.tone,
                        );
                    }
                }
            }
            cx += glyph.advance;
        }
        w
    }
    /// One character centred on the capitals' height (keys, badges).
    pub fn cap(&mut self, cx: i32, cy: i32, text: &str, size: Size, tone: Tone) -> i32 {
        let font = size.font();
        let cap_h = if size == Size::Title { 9 } else { 7 };
        let y = (cy as f32 - cap_h as f32 / 2.).round() as i32 - (font.ascent - cap_h);
        self.text(
            cx,
            y,
            text,
            Text {
                size,
                tone,
                align: Align::Center,
                ..Text::default()
            },
        )
    }
    /// `text` in lines no wider than `max`, broken at spaces.
    pub fn wrap(&self, text: &str, max: i32, size: Size) -> Vec<String> {
        let mut out = Vec::new();
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let next = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if self.measure(&next, size) <= max {
                    line = next;
                } else {
                    if !line.is_empty() {
                        out.push(std::mem::take(&mut line));
                    }
                    line = word.to_owned();
                }
            }
            out.push(line);
        }
        out
    }
}

/// Line icons, 1 px, as the mock-ups draw them.
pub mod icon {
    use super::{Grid, Tone};

    /// 13×7: a battery with its level in four bars.
    /// The widths of the status line's icons.
    pub const BATTERY_W: i32 = 13;
    pub const WIFI_W: i32 = 11;
    pub const BLUETOOTH_W: i32 = 5;
    pub fn battery(g: &mut Grid, x: i32, y: i32, level: i32, charging: bool) {
        g.rect(x, y, 12, 7, 3);
        g.fill(x + 12, y + 2, 1, 3, 3);
        let bars = ((level as f32 / 25.).ceil() as i32).clamp(0, 4);
        for i in 0..bars {
            g.fill(x + 2 + i * 2, y + 2, 2, 3, if level <= 10 { 2 } else { 3 });
        }
        if charging {
            g.fill(x + 5, y + 1, 1, 5, 0);
            g.dot(x + 4, y + 3, 0);
            g.dot(x + 6, y + 3, 0);
        }
    }
    /// 11×8: Wi-Fi in growing bars.
    pub fn wifi(g: &mut Grid, x: i32, y: i32, bars: i32, tone: Tone) {
        wifi_sized(g, x, y, bars, tone, 8);
    }
    /// Wi-Fi bars `height` tall, the tallest that tall, 2 px less each.
    pub fn wifi_sized(g: &mut Grid, x: i32, y: i32, bars: i32, tone: Tone, height: i32) {
        let off = if tone == 0 { 2 } else { 1 };
        for i in 0..4 {
            let h = (height - (3 - i) * 2).max(1);
            g.fill(
                x + i * 3,
                y + height - h,
                2,
                h,
                if i < bars { tone } else { off },
            );
        }
    }
    /// 5×6: a padlock.
    pub fn lock(g: &mut Grid, x: i32, y: i32, tone: Tone) {
        g.hl(x + 1, y, 3, tone);
        g.dot(x, y + 1, tone);
        g.dot(x + 4, y + 1, tone);
        g.fill(x, y + 2, 5, 4, tone);
    }
    /// 5×7: the Bluetooth rune in lines.
    pub fn bluetooth(g: &mut Grid, x: i32, y: i32, tone: Tone) {
        g.vl(x + 2, y, 7, tone);
        for (dx, dy) in [
            (3, 1),
            (4, 2),
            (3, 3),
            (1, 2),
            (0, 1),
            (1, 4),
            (0, 5),
            (4, 4),
            (3, 5),
        ] {
            g.dot(x + dx, y + dy, tone);
        }
    }
    /// 4×7: the ▶ cursor.
    pub fn cursor(g: &mut Grid, x: i32, y: i32, tone: Tone) {
        for i in 0..4 {
            g.vl(x + i, y + i, 7 - 2 * i, tone);
        }
    }
    /// 7×7: a check box.
    pub fn check(g: &mut Grid, x: i32, y: i32, on: bool, tone: Tone) {
        g.rect(x, y, 7, 7, tone);
        if on {
            g.fill(x + 2, y + 2, 3, 3, tone);
        }
    }
    /// 9×7: a folder.
    pub fn folder(g: &mut Grid, x: i32, y: i32, tone: Tone) {
        g.hl(x, y, 4, tone);
        g.rect(x, y + 1, 9, 6, tone);
    }
    /// A progress bar in lines.
    pub fn bar(g: &mut Grid, x: i32, y: i32, w: i32, percent: i32) {
        g.rect(x, y, w, 7, 3);
        let fill = ((w - 4) as f32 * percent as f32 / 100.).round() as i32;
        g.fill(x + 2, y + 2, fill, 3, 3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_and_grid_of_each_screen() {
        for ((w, h), s, (gw, gh)) in [
            ((640, 480), 2, (320, 240)),
            ((720, 720), 2, (360, 360)),
            ((1024, 768), 3, (341, 256)),
            ((480, 320), 2, (240, 160)),
        ] {
            let g = Grid::new(w, h, false);
            assert_eq!((g.scale, g.w, g.h), (s, gw, gh), "{w}x{h}");
        }
        // Large text: one scale more while 160 logical pixels remain.
        assert_eq!(scale_for(640, 480, true), 3);
        assert_eq!(scale_for(1024, 768, true), 4);
        assert_eq!(scale_for(480, 320, true), 2);
    }

    #[test]
    fn a_long_text_ends_in_an_ellipsis_within_its_width() {
        let mut g = Grid::new(640, 480, false);
        let w = g.text(0, 0, "Gelatinous: Humanity Lost", Text::default().max(60));
        assert!(w <= 60);
        assert!(g.px.contains(&3));
        assert!(g.wrap("um dois três", 30, Size::Text).len() >= 2);
    }
}
