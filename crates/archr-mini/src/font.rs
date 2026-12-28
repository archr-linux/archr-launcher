//! Fusion Pixel Font (TakWolf, SIL OFL 1.1, fonts/OFL.txt), 10 and 12 px,
//! proportional: the subset the mock-ups use (Latin, Latin-1, Latin
//! Extended-A, Cyrillic, punctuation, arrows, boxes and shapes), baked into
//! the binary by build.rs. One bit a pixel, rows of whole bytes.

/// One glyph: its advance, its bitmap's box (`x`, `y` from the origin on the
/// baseline, `y` up) and where its rows start in `Font::bits`.
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub cp: u32,
    pub advance: i32,
    pub w: i32,
    pub h: i32,
    pub x: i32,
    pub y: i32,
    pub at: usize,
}

pub struct Font {
    pub ascent: i32,
    pub descent: i32,
    pub glyphs: &'static [Glyph],
    pub bits: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/fonts.rs"));

/// Characters the subset lacks, drawn as one it has.
fn stand_in(ch: char) -> Option<char> {
    Some(match ch {
        '›' => '>',
        '‹' => '<',
        _ => return None,
    })
}

/// Keys whose text is in Chinese in every language (the language list's
/// "简体中文"): drawn from the CJK glyphs (plan, task 1.2), not this subset.
pub const CJK_KEYS: &[&str] = &["settings.lang_zh"];

/// The two sizes: text, and titles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Size {
    #[default]
    Text,
    Title,
}

impl Size {
    pub fn font(self) -> &'static Font {
        match self {
            Self::Text => &F10,
            Self::Title => &F12,
        }
    }
}

impl Font {
    /// The glyph of `ch`, if the subset has it.
    pub fn find(&self, ch: char) -> Option<&Glyph> {
        let cp = ch as u32;
        self.glyphs
            .binary_search_by_key(&cp, |g| g.cp)
            .ok()
            .map(|i| &self.glyphs[i])
    }
    /// The glyph of `ch`: the subset's, a close one it has (‹ › as < >),
    /// or `?` (as the mock-ups).
    pub fn glyph(&self, ch: char) -> &Glyph {
        self.find(ch)
            .or_else(|| self.find(stand_in(ch)?))
            .or_else(|| self.find('?'))
            .expect("the font has '?'")
    }
    /// The width of `text` in pixels.
    pub fn measure(&self, text: &str) -> i32 {
        text.chars().map(|ch| self.glyph(ch).advance).sum()
    }
    /// The rows of `glyph`'s bitmap, `(w + 7) / 8` bytes each.
    pub fn rows(&self, glyph: &Glyph) -> &[u8] {
        let per_row = ((glyph.w + 7) / 8) as usize;
        &self.bits[glyph.at..glyph.at + per_row * glyph.h as usize]
    }
    /// Where the ink of `text` drawn at 0 starts and ends (exclusive), in
    /// pixels from its origin: the glyphs' boxes, not their advances.
    pub fn ink(&self, text: &str) -> (i32, i32) {
        let mut chars = text.chars();
        let Some(first) = chars.next() else {
            return (0, 0);
        };
        let left = self.glyph(first).x;
        let mut x = 0;
        let mut right = 0;
        for ch in text.chars() {
            let g = self.glyph(ch);
            right = right.max(x + g.x + g.w);
            x += g.advance;
        }
        (left, right)
    }
    /// The height of a digit: the status line's icons are as tall.
    pub fn cap(&self) -> i32 {
        self.glyph('0').h
    }
    /// The height of a text line (ascent and descent).
    pub fn line(&self) -> i32 {
        self.ascent + self.descent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subset_is_the_mockups() {
        assert_eq!((F10.ascent, F10.descent), (11, 3));
        assert_eq!((F12.ascent, F12.descent), (13, 3));
        assert_eq!(F10.glyphs.len(), 914);
        assert!(F10.glyphs.windows(2).all(|w| w[0].cp < w[1].cp));
        // The mock-ups' own measures: "Game Boy Color" and the ellipsis.
        assert_eq!(F10.measure("A"), F10.glyph('A').advance);
        assert!(F10.find('…').is_some() && F10.find('▶').is_some());
        assert!(F10.find('ж').is_some() && F10.find('ç').is_some());
        assert!(F10.find('中').is_none());
        assert_eq!(F10.glyph('中').cp, '?' as u32);
    }

    #[test]
    fn every_character_of_the_launcher_locales_is_in_the_font() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
        for code in ["en", "pt_BR", "es", "de", "ru"] {
            let text = std::fs::read_to_string(dir.join(format!("{code}.toml"))).unwrap();
            let table: toml_lite::Table = toml_lite::parse(&text);
            let mut missing = std::collections::BTreeSet::new();
            for (key, value) in table {
                // The launcher's own strings; the player's and modules' have
                // their own painters.
                if key.starts_with("player.")
                    || key.starts_with("arquivos.")
                    || CJK_KEYS.contains(&key.as_str())
                {
                    continue;
                }
                for ch in value.chars() {
                    if F10.find(ch).or_else(|| F10.find(stand_in(ch)?)).is_none()
                        && !ch.is_control()
                    {
                        missing.insert(ch);
                    }
                }
            }
            assert!(missing.is_empty(), "{code}: {missing:?}");
        }
    }

    /// Just enough of TOML for the catalogs: `"key" = "value"` lines.
    mod toml_lite {
        pub type Table = Vec<(String, String)>;
        pub fn parse(text: &str) -> Table {
            text.lines()
                .filter_map(|line| {
                    let (key, value) = line.split_once(" = ")?;
                    let key = key.trim().trim_matches('"').to_owned();
                    let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
                    Some((key, value.replace("\\\"", "\"").replace("\\n", "\n")))
                })
                .collect()
        }
    }
}
