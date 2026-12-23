//! Controller-driven on-screen keyboard shared by settings and Moonlight.
//! One key table per layer drives navigation, input and rendering.
use crate::state::Button;
use std::net::Ipv4Addr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Text,
    Secret,
    Ipv4,
    Digits,
    /// Six hexadecimal digits of a colour.
    Hex,
    /// Arch Player's search: numbers, letters and ç, Limpar (S07i).
    Search,
    /// Arch Player's address of a list (S12g): the address pieces on top,
    /// Apagar, Limpar, Voltar and Salvar at the bottom.
    Url,
    /// Arch Player's Soloist key (S31c): digits, letters and "-", aA,
    /// Limpar and Salvar.
    Key,
    /// Arch Player's console name in the Spotify apps (S32c): s21c's
    /// letters, 123, espaço, Padrão and Salvar; 32 bytes.
    Name,
    /// Arch Player's file name (S16h): s21c's letters over a bottom row
    /// ABC, #+=, espaço, OK; the symbols a file name takes on #+=.
    FileName,
    /// Arch Player's Smart Life user code (S18c): the Key layout with
    /// capitals on the keys; aA lasts (lowercase) instead of one letter;
    /// 32 bytes.
    UserCode,
    /// Arquivos' text editor (S40h): letters, digits and the symbols
    /// sh/ini files take; keys go out through [`Keyboard::key`] as
    /// [`TextKey`]s, the editor owns the text.
    Code,
}
/// What the editor receives from the code keyboard or a physical keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextKey {
    Insert(String),
    Backspace,
    Delete,
    Enter,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// Ctrl plus a letter (always lowercase).
    Shortcut(char),
    Escape,
    /// Shift went down (`true`) or up (`false`): the editor keeps the flag
    /// and extends its selection on the moves that follow.
    Select(bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(&'static str),
    Shift,
    Back,
    Space,
    /// Switches to the given layer; the label is the layer's name.
    Layer(usize, &'static str),
    /// Empties the field.
    Clear,
    /// Leaves the keyboard (S12g's Voltar): the screen acts on it, the
    /// keyboard does nothing.
    Cancel,
    /// Puts the default back (S32c's Padrão): the screen acts on it, the
    /// keyboard does nothing.
    Reset,
    Submit,
}
impl Key {
    /// Width in mockup pixels (Wifi-senha: 40 px letters, 56 px modifiers).
    pub fn width(self) -> f32 {
        match self {
            Self::Char(text) if text.len() > 1 => 56.,
            Self::Char(_) => 40.,
            Self::Space => 260.,
            Self::Submit => 120.,
            _ => 56.,
        }
    }
}
type Layer = &'static [&'static [Key]];
macro_rules! chars {
    ($($c:literal)*) => { &[$(Key::Char($c)),*] };
}
const LETTERS: Layer = &[
    chars!("q" "w" "e" "r" "t" "y" "u" "i" "o" "p"),
    chars!("a" "s" "d" "f" "g" "h" "j" "k" "l"),
    &[
        Key::Shift,
        Key::Char("z"),
        Key::Char("x"),
        Key::Char("c"),
        Key::Char("v"),
        Key::Char("b"),
        Key::Char("n"),
        Key::Char("m"),
        Key::Back,
    ],
    &[
        Key::Layer(1, "123"),
        Key::Space,
        Key::Char(".com"),
        Key::Submit,
    ],
];
const SYMBOLS: Layer = &[
    chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"),
    chars!("-" "/" ":" ";" "(" ")" "$" "&" "@" "\""),
    &[
        Key::Layer(2, "#+="),
        Key::Char("."),
        Key::Char(","),
        Key::Char("?"),
        Key::Char("!"),
        Key::Char("'"),
        Key::Back,
    ],
    &[
        Key::Layer(0, "abc"),
        Key::Space,
        Key::Char(".com"),
        Key::Submit,
    ],
];
const MORE: Layer = &[
    chars!("[" "]" "{" "}" "#" "%" "^" "*" "+" "="),
    chars!("_" "\\" "|" "~" "<" ">" "`"),
    &[
        Key::Layer(1, "123"),
        Key::Char("."),
        Key::Char(","),
        Key::Char("?"),
        Key::Char("!"),
        Key::Char("'"),
        Key::Back,
    ],
    &[
        Key::Layer(0, "abc"),
        Key::Space,
        Key::Char(".com"),
        Key::Submit,
    ],
];
/// Arch Player's search (S07i, the mock-ups' `KB_ALPHA`): no symbol
/// layers, numbers on top and ç for Portuguese titles.
const SEARCH: Layer = &[
    chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"),
    chars!("q" "w" "e" "r" "t" "y" "u" "i" "o" "p"),
    chars!("a" "s" "d" "f" "g" "h" "j" "k" "l" "ç"),
    &[
        Key::Shift,
        Key::Char("z"),
        Key::Char("x"),
        Key::Char("c"),
        Key::Char("v"),
        Key::Char("b"),
        Key::Char("n"),
        Key::Char("m"),
        Key::Back,
    ],
    &[Key::Space, Key::Clear, Key::Submit],
];
/// Arch Player's address keyboard (S12g, `s12g-iptv-endereco`). A
/// provider's link carries `?`, `=`, `&`, a 0 and capitals
/// (`get.php?username=…&password=…`): the digits have their own row, a
/// one-shot ⇧ makes the next letter a capital, and `/ : . - _` sit with
/// the actions (mock-up approved 2026-12-22).
const URL: Layer = &[
    chars!("https://" "http://" ".m3u8" ".m3u" ".txt"),
    chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"),
    chars!("q" "w" "e" "r" "t" "y" "u" "i" "o" "p"),
    chars!("a" "s" "d" "f" "g" "h" "j" "k" "l" "?"),
    &[
        Key::Shift,
        Key::Char("z"),
        Key::Char("x"),
        Key::Char("c"),
        Key::Char("v"),
        Key::Char("b"),
        Key::Char("n"),
        Key::Char("m"),
        Key::Char("="),
        Key::Char("&"),
    ],
    &[
        Key::Char("/"),
        Key::Char(":"),
        Key::Char("."),
        Key::Char("-"),
        Key::Char("_"),
        Key::Back,
        Key::Clear,
        Key::Cancel,
        Key::Submit,
    ],
];
/// Arch Player's Soloist key (S31c, `s31c-spotify-chave-teclado`): a
/// key is letters, digits, "-" and "_" (capitals through aA).
const KEY: Layer = &[
    chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"),
    chars!("q" "w" "e" "r" "t" "y" "u" "i" "o" "p"),
    chars!("a" "s" "d" "f" "g" "h" "j" "k" "l" "-"),
    &[
        Key::Shift,
        Key::Char("z"),
        Key::Char("x"),
        Key::Char("c"),
        Key::Char("v"),
        Key::Char("b"),
        Key::Char("n"),
        Key::Char("m"),
        Key::Back,
    ],
    &[Key::Clear, Key::Submit],
];
/// Arch Player's Smart Life user code (S18c, `s18c-codigo`): [`KEY`]'s
/// shape with the capitals the mock-up draws.
const USER_CODE: Layer = &[
    KEY[0],
    chars!("Q" "W" "E" "R" "T" "Y" "U" "I" "O" "P"),
    chars!("A" "S" "D" "F" "G" "H" "J" "K" "L" "-"),
    &[
        Key::Shift,
        Key::Char("Z"),
        Key::Char("X"),
        Key::Char("C"),
        Key::Char("V"),
        Key::Char("B"),
        Key::Char("N"),
        Key::Char("M"),
        Key::Back,
    ],
    KEY[4],
];
/// Arch Player's console name (S32c, `s32c-spotify-renomear`).
const NAME: Layer = &[
    LETTERS[0],
    LETTERS[1],
    LETTERS[2],
    &[Key::Layer(1, "123"), Key::Space, Key::Reset, Key::Submit],
];
const NAME_SYMBOLS: Layer = &[
    SYMBOLS[0],
    SYMBOLS[1],
    &[
        Key::Char("."),
        Key::Char(","),
        Key::Char("?"),
        Key::Char("!"),
        Key::Char("'"),
        Key::Back,
    ],
    &[Key::Layer(0, "abc"), Key::Space, Key::Reset, Key::Submit],
];
/// Arch Player's file name (S16h, `s16h-teclado`).
const FILE_NAME: Layer = &[
    SEARCH[0],
    SEARCH[1],
    SEARCH[2],
    SEARCH[3],
    &[
        Key::Layer(0, "ABC"),
        Key::Layer(1, "#+="),
        Key::Space,
        Key::Submit,
    ],
];
/// S16h's #+= layer: what a file name takes beyond letters (nothing the
/// exFAT card refuses except the characters the name check answers for).
const FILE_NAME_SYMBOLS: Layer = &[
    SEARCH[0],
    chars!("-" "_" "." "(" ")" "[" "]" "&" "+" "="),
    chars!("#" "%" "@" "!" "," "'" "~" "^" "$" ";"),
    &[Key::Char("{"), Key::Char("}"), Key::Char("`"), Key::Back],
    FILE_NAME[4],
];
/// Code keyboard (S40h): the bottom row ABC, #+=, Tab, espaço, ←, →, ⏎, ⌫, OK.
/// Tab, ←, → and ⏎ are `Char` keys the code mode turns into [`TextKey`]s,
/// so no other keyboard drawer needs to know them.
const CODE: Layer = &[
    SEARCH[0],
    SEARCH[1],
    chars!("a" "s" "d" "f" "g" "h" "j" "k" "l" "_"),
    &[
        Key::Shift,
        Key::Char("z"),
        Key::Char("x"),
        Key::Char("c"),
        Key::Char("v"),
        Key::Char("b"),
        Key::Char("n"),
        Key::Char("m"),
        Key::Char("."),
        Key::Char("/"),
    ],
    &[
        Key::Layer(0, "ABC"),
        Key::Layer(1, "#+="),
        Key::Char("Tab"),
        Key::Space,
        Key::Char("←"),
        Key::Char("→"),
        Key::Char("⏎"),
        Key::Back,
        Key::Submit,
    ],
];
/// The #+= layer: what sh and ini files need beyond letters.
const CODE_SYMBOLS: Layer = &[
    SEARCH[0],
    chars!("$" "{" "}" "[" "]" "|" "&" ";" "<" ">"),
    chars!("\"" "'" "`" "~" "\\" "/" "=" "-" "_" "#"),
    chars!("(" ")" ":" "!" "?" "*" "%" "@" "+" ","),
    CODE[4],
];
const IPV4: Layer = &[
    chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"),
    &[Key::Char("."), Key::Back, Key::Submit],
];
const DIGITS: Layer = &[
    chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"),
    &[Key::Back, Key::Submit],
];

const HEX: Layer = &[
    chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"),
    &[
        Key::Char("A"),
        Key::Char("B"),
        Key::Char("C"),
        Key::Char("D"),
        Key::Char("E"),
        Key::Char("F"),
        Key::Back,
        Key::Submit,
    ],
];

/// `YYYY-MM-DD HH:MM`, a real date from 2024 to 2099: what `archr-config
/// time` takes (the Date and time page, checked again by the host).
pub fn datetime_valid(text: &str) -> bool {
    let b = text.as_bytes();
    if b.len() != 16 || b[4] != b'-' || b[7] != b'-' || b[10] != b' ' || b[13] != b':' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| text.get(r).and_then(|s| s.parse::<u32>().ok());
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute)) =
        (num(0..4), num(5..7), num(8..10), num(11..13), num(14..16))
    else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (2024..=2099).contains(&year) && (1..=days).contains(&day) && hour < 24 && minute < 60
}

/// Partial input is never logged: `Debug` hides the value.
#[derive(Clone)]
pub struct Keyboard {
    pub mode: Mode,
    value: String,
    /// Byte limit (an SSID holds 32 bytes, a WPA passphrase 63).
    pub max: usize,
    /// Empty input submits (an open hidden network has no password).
    pub optional: bool,
    pub shifted: bool,
    pub reveal: bool,
    layer: usize,
    row: usize,
    column: usize,
}
impl std::fmt::Debug for Keyboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Keyboard({:?}, {} bytes)", self.mode, self.value.len())
    }
}
impl Keyboard {
    pub fn new(mode: Mode, value: String) -> Self {
        Self {
            mode,
            value,
            max: match mode {
                Mode::Ipv4 => 15,
                Mode::Digits => 5,
                Mode::Hex => 6,
                // A list's address (the player keeps up to 2048).
                Mode::Url => 2048,
                // The mock-up's "13 de 32".
                Mode::Name => 32,
                // A name's limit on the file systems (255 bytes).
                Mode::FileName => 255,
                // Tuya's user codes are 4 to 32 characters.
                Mode::UserCode => 32,
                _ => 128,
            },
            optional: false,
            shifted: false,
            reveal: false,
            layer: 0,
            row: 0,
            column: 0,
        }
    }
    /// A key's width in mockup pixels on this keyboard. The search
    /// keyboard's bottom row follows its mock-up (espaço 4, Limpar 2,
    /// Buscar 2.4 letters), its rows filling the width.
    pub fn width(&self, key: Key) -> f32 {
        match (self.mode, key) {
            (Mode::Search, Key::Space) => 160.,
            (Mode::Search, Key::Clear) => 80.,
            (Mode::Search, Key::Submit) => 96.,
            (Mode::Url, Key::Char(t)) => match t {
                "https://" | "http://" => 80.,
                ".m3u8" => 60.,
                ".m3u" => 52.,
                ".txt" => 48.,
                _ => 40.,
            },
            (Mode::Url, Key::Shift) => 56.,
            (Mode::Url, Key::Submit) => 80.,
            (Mode::Url, _) => 68.,
            (Mode::Key | Mode::UserCode, Key::Clear) => 80.,
            (Mode::Key | Mode::UserCode, Key::Submit) => 96.,
            (Mode::Name, Key::Layer(..)) => 56.,
            (Mode::Name, Key::Space) => 240.,
            (Mode::Name, Key::Reset) => 76.,
            (Mode::Name, Key::Submit) => 120.,
            (Mode::FileName, Key::Layer(..)) => 64.,
            (Mode::FileName, Key::Space) => 160.,
            (Mode::FileName, Key::Submit) => 80.,
            // Nine keys on the bottom row.
            (Mode::Code, Key::Layer(..)) => 56.,
            (Mode::Code, Key::Space) => 104.,
            (Mode::Code, Key::Submit) => 64.,
            (Mode::Code, Key::Back) => 48.,
            (Mode::Code, Key::Char(t)) if t.len() > 1 => 48.,
            _ => key.width(),
        }
    }
    pub fn text(&self) -> &str {
        &self.value
    }
    pub fn rows(&self) -> Layer {
        match (self.mode, self.layer) {
            (Mode::Ipv4, _) => IPV4,
            (Mode::Digits, _) => DIGITS,
            (Mode::Hex, _) => HEX,
            (Mode::Search, _) => SEARCH,
            (Mode::Url, _) => URL,
            (Mode::Key, _) => KEY,
            (Mode::UserCode, _) => USER_CODE,
            (Mode::Name, 1) => NAME_SYMBOLS,
            (Mode::Name, _) => NAME,
            (Mode::FileName, 1) => FILE_NAME_SYMBOLS,
            (Mode::FileName, _) => FILE_NAME,
            (Mode::Code, 1) => CODE_SYMBOLS,
            (Mode::Code, _) => CODE,
            (_, 1) => SYMBOLS,
            (_, 2) => MORE,
            _ => LETTERS,
        }
    }
    pub fn selected(&self) -> (usize, usize) {
        (self.row, self.column)
    }
    pub fn display(&self) -> String {
        if self.mode == Mode::Secret && !self.reveal {
            "•".repeat(self.value.chars().count())
        } else {
            self.value.clone()
        }
    }
    pub fn valid(&self) -> bool {
        if self.value.is_empty() {
            return self.optional;
        }
        match self.mode {
            Mode::Ipv4 => self.value.parse::<Ipv4Addr>().is_ok(),
            Mode::Digits => self.value.parse::<u16>().is_ok_and(|port| port > 0),
            Mode::Hex => crate::appearance::parse_hex(&self.value).is_some(),
            _ => true,
        }
    }
    fn push(&mut self, text: &str) {
        let text = if self.mode == Mode::UserCode {
            // The keys are capitals; aA stays on for lowercase.
            if self.shifted {
                text.to_lowercase()
            } else {
                text.to_owned()
            }
        } else if self.mode == Mode::Url && !text.chars().all(char::is_alphabetic) {
            // An address piece or a symbol: as it is, and ⇧ waits for
            // the letter it was meant for.
            text.to_owned()
        } else if self.shifted {
            self.shifted = false;
            text.to_uppercase()
        } else {
            text.to_owned()
        };
        if self.value.len() + text.len() <= self.max {
            self.value.push_str(&text);
        }
    }
    fn center(&self, row: usize, column: usize) -> f32 {
        let keys = self.rows()[row];
        // The search keyboard's rows fill the width of ten letters.
        let gaps = 6. * (keys.len() as f32 - 1.);
        let fill = match self.mode {
            Mode::Search | Mode::Url | Mode::Key | Mode::FileName | Mode::UserCode | Mode::Code => {
                (454. - gaps) / keys.iter().map(|k| self.width(*k)).sum::<f32>()
            }
            _ => 1.,
        };
        let width = |k: &Key| self.width(*k) * fill;
        keys[..column].iter().map(|k| width(k) + 6.).sum::<f32>() + width(&keys[column]) / 2.
            - (keys.iter().map(|k| width(k) + 6.).sum::<f32>() - 6.) / 2.
    }
    /// Up/Down land on the key nearest the same horizontal position.
    fn vertical(&mut self, row: usize) {
        let x = self.center(self.row, self.column);
        self.column = (0..self.rows()[row].len())
            .min_by(|&a, &b| {
                (self.center(row, a) - x)
                    .abs()
                    .total_cmp(&(self.center(row, b) - x).abs())
            })
            .unwrap_or(0);
        self.row = row;
    }
    /// Code mode: one button of the pad, answered as what the editor does
    /// with it. Moves over the keys, ABC/#+= and ⇧ answer `None`; a letter
    /// or symbol is `Insert` (capital once after ⇧), ⌫ and Y are
    /// `Backspace`, OK is `Escape`. Other modes always answer `None`.
    pub fn key(&mut self, button: Button) -> Option<TextKey> {
        if self.mode != Mode::Code || self.navigate(button) {
            return None;
        }
        match button.shoulder() {
            Button::Y => Some(TextKey::Backspace),
            Button::A => match self.rows()[self.row][self.column] {
                Key::Char("Tab") => Some(TextKey::Tab),
                Key::Char("←") => Some(TextKey::Left),
                Key::Char("→") => Some(TextKey::Right),
                Key::Char("⏎") => Some(TextKey::Enter),
                Key::Char(text) => {
                    let out = if self.shifted {
                        self.shifted = false;
                        text.to_uppercase()
                    } else {
                        text.to_owned()
                    };
                    Some(TextKey::Insert(out))
                }
                Key::Space => Some(TextKey::Insert(" ".into())),
                Key::Shift => {
                    self.shifted = !self.shifted;
                    None
                }
                Key::Back => Some(TextKey::Backspace),
                Key::Layer(layer, _) => {
                    self.layer = layer;
                    self.shifted = false;
                    self.row = self.row.min(self.rows().len() - 1);
                    self.column = self.column.min(self.rows()[self.row].len() - 1);
                    None
                }
                Key::Submit => Some(TextKey::Escape),
                Key::Clear | Key::Cancel | Key::Reset => None,
            },
            _ => None,
        }
    }
    /// Moves the focus for a direction or shoulder; false for any other
    /// button.
    fn navigate(&mut self, button: Button) -> bool {
        let rows = self.rows().len();
        let width = self.rows()[self.row].len();
        match button.shoulder() {
            Button::L => self.column = (self.column + width - 1) % width,
            Button::R => self.column = (self.column + 1) % width,
            Button::Up => self.vertical((self.row + rows - 1) % rows),
            Button::Down => self.vertical((self.row + 1) % rows),
            _ => return false,
        }
        true
    }
    /// Returns the submitted value. Invalid input is never submitted.
    pub fn handle(&mut self, button: Button) -> Option<String> {
        let rows = self.rows().len();
        let width = self.rows()[self.row].len();
        match button.shoulder() {
            Button::L => self.column = (self.column + width - 1) % width,
            Button::R => self.column = (self.column + 1) % width,
            Button::Up => self.vertical((self.row + rows - 1) % rows),
            Button::Down => self.vertical((self.row + 1) % rows),
            Button::Y => {
                self.value.pop();
            }
            Button::X if self.mode == Mode::Secret => self.reveal = !self.reveal,
            Button::Start if self.valid() => return Some(self.value.clone()),
            Button::A => match self.rows()[self.row][self.column] {
                Key::Char(text) => self.push(text),
                Key::Space => self.push(" "),
                Key::Shift => self.shifted = !self.shifted,
                Key::Back => {
                    self.value.pop();
                }
                Key::Layer(layer, _) => {
                    self.layer = layer;
                    self.shifted = false;
                    self.row = self.row.min(self.rows().len() - 1);
                    self.column = self.column.min(self.rows()[self.row].len() - 1);
                }
                Key::Submit if self.valid() => return Some(self.value.clone()),
                Key::Clear => self.value.clear(),
                Key::Submit | Key::Cancel | Key::Reset => {}
            },
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_date_and_time_must_be_real() {
        assert!(datetime_valid("2026-11-15 17:40"));
        assert!(datetime_valid("2028-02-29 00:00"), "leap day");
        assert!(datetime_valid("2099-12-31 23:59"));
        for bad in [
            "2027-02-29 10:00",
            "2026-02-30 10:00",
            "2026-13-01 10:00",
            "2026-04-31 10:00",
            "2026-11-15 24:00",
            "2026-11-15 10:60",
            "2023-12-31 10:00",
            "2026-11-15 9:40",
            "2026/11/15 10:40",
            "2026-11-15T10:40",
            "",
        ] {
            assert!(!datetime_valid(bad), "{bad}");
        }
    }
    fn press(keyboard: &mut Keyboard, target: Key) -> Option<String> {
        let (row, column) = (0..6)
            .flat_map(|r| (0..12).map(move |c| (r, c)))
            .find(|&(r, c)| keyboard.rows().get(r).and_then(|k| k.get(c)) == Some(&target))
            .expect("key on layer");
        keyboard.row = row;
        keyboard.column = column;
        keyboard.handle(Button::A)
    }
    #[test]
    fn german_and_chinese_values_keep_unicode_boundaries_and_case() {
        let mut keyboard = Keyboard::new(Mode::Text, "Größe中文".into());
        keyboard.handle(Button::Y);
        assert_eq!(keyboard.text(), "Größe中");
        keyboard.shifted = true;
        keyboard.push("äöüß");
        assert_eq!(keyboard.text(), "Größe中ÄÖÜSS");
        keyboard.shifted = true;
        keyboard.push("语言");
        assert_eq!(keyboard.text(), "Größe中ÄÖÜSS语言");
        assert_eq!(
            keyboard.handle(Button::Start),
            Some("Größe中ÄÖÜSS语言".into())
        );
        // The common keyboard is Latin/symbol input, not a Chinese IME.
        assert_eq!("简体中文".to_uppercase(), "简体中文");
        assert_eq!("Größe".to_uppercase(), "GRÖSSE");
    }

    #[test]
    fn every_printable_ascii_character_is_reachable() {
        let mut keyboard = Keyboard::new(Mode::Secret, String::new());
        for layer in 0..3 {
            keyboard.layer = layer;
            for row in keyboard.rows() {
                for key in *row {
                    if let Key::Char(text) = key {
                        keyboard.push(text);
                    }
                }
            }
        }
        let mut typed: Vec<char> = keyboard.text().chars().collect();
        typed.extend('A'..='Z');
        typed.push(' ');
        for ch in ' '..='~' {
            assert!(typed.contains(&ch), "missing {ch:?}");
        }
    }
    #[test]
    fn shift_is_one_shot_and_layers_switch() {
        let mut keyboard = Keyboard::new(Mode::Text, String::new());
        press(&mut keyboard, Key::Shift);
        press(&mut keyboard, Key::Char("q"));
        press(&mut keyboard, Key::Char("q"));
        press(&mut keyboard, Key::Layer(1, "123"));
        press(&mut keyboard, Key::Char("@"));
        press(&mut keyboard, Key::Layer(2, "#+="));
        press(&mut keyboard, Key::Char("~"));
        assert_eq!(keyboard.text(), "Qq@~");
    }
    #[test]
    fn vertical_moves_keep_the_column_and_reach_the_bottom_row() {
        let mut keyboard = Keyboard::new(Mode::Secret, String::new());
        keyboard.column = 9;
        keyboard.handle(Button::Down);
        assert_eq!(keyboard.selected(), (1, 8));
        keyboard.handle(Button::Down);
        keyboard.handle(Button::Down);
        assert_eq!(keyboard.rows()[3][keyboard.column], Key::Submit);
        keyboard.handle(Button::Down);
        assert_eq!(keyboard.selected().0, 0);
    }
    #[test]
    fn modes_validate_before_submitting() {
        let mut ip = Keyboard::new(Mode::Ipv4, "192.168.0".into());
        assert_eq!(press(&mut ip, Key::Submit), None);
        press(&mut ip, Key::Char("."));
        press(&mut ip, Key::Char("7"));
        assert_eq!(ip.handle(Button::Start), Some("192.168.0.7".into()));
        let mut port = Keyboard::new(Mode::Digits, "0".into());
        assert_eq!(port.handle(Button::Start), None);
        let mut hex = Keyboard::new(Mode::Hex, "FFE14".into());
        assert_eq!(press(&mut hex, Key::Submit), None);
        press(&mut hex, Key::Char("D"));
        press(&mut hex, Key::Char("4"));
        assert_eq!(hex.text(), "FFE14D");
        assert_eq!(hex.handle(Button::Start), Some("FFE14D".into()));
        let mut hidden = Keyboard::new(Mode::Secret, String::new());
        assert_eq!(hidden.handle(Button::Start), None);
        hidden.optional = true;
        assert_eq!(hidden.handle(Button::Start), Some(String::new()));
    }
    #[test]
    fn secret_is_masked_until_revealed_and_never_debug_printed() {
        let mut keyboard = Keyboard::new(Mode::Secret, "pé".into());
        assert_eq!(keyboard.display(), "••");
        keyboard.handle(Button::X);
        assert_eq!(keyboard.display(), "pé");
        assert!(!format!("{keyboard:?}").contains("pé"));
        keyboard.handle(Button::Y);
        assert_eq!(keyboard.text(), "p");
    }
    /// The player's search keyboard (Arch Player S07i, `KB_ALPHA` of the
    /// mock-ups): numbers on top, ç beside l, and Limpar beside the
    /// submit key, every row filling the width by these weights.
    #[test]
    fn search_layout_follows_the_player_mockup() {
        let mut keyboard = Keyboard::new(Mode::Search, String::new());
        let rows = keyboard.rows();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0], chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"));
        assert_eq!(rows[1], LETTERS[0]);
        assert_eq!(rows[2].len(), 10);
        assert_eq!(rows[2][9], Key::Char("ç"));
        assert_eq!(rows[3], LETTERS[2]);
        assert_eq!(rows[4], &[Key::Space, Key::Clear, Key::Submit]);
        // The mock-up's flex weights, in 40 px letters.
        let weights: Vec<f32> = rows[4].iter().map(|&k| keyboard.width(k) / 40.).collect();
        assert_eq!(weights, vec![4., 2., 2.4]);
        assert_eq!(keyboard.width(Key::Shift), 56.);
        assert_eq!(keyboard.width(Key::Char("q")), 40.);
        press(&mut keyboard, Key::Char("7"));
        keyboard.shifted = true;
        press(&mut keyboard, Key::Char("ç"));
        press(&mut keyboard, Key::Char("ç"));
        assert_eq!(keyboard.text(), "7Çç");
        assert_eq!(press(&mut keyboard, Key::Clear), None);
        assert_eq!(keyboard.text(), "", "Limpar empties the field");
        press(&mut keyboard, Key::Char("a"));
        assert_eq!(press(&mut keyboard, Key::Submit), Some("a".into()));
        // Up from the numbers wraps to the bottom row, Down from Shift's
        // row lands on the space bar under it.
        keyboard.row = 3;
        keyboard.column = 0;
        keyboard.handle(Button::Down);
        assert_eq!(keyboard.selected(), (4, 0));
    }
    /// The player's address keyboard (Arch Player S12g): the address
    /// pieces on top, symbols and digits beside the letters, Apagar,
    /// Limpar, Voltar and Salvar at the bottom, as the mock-up's rows.
    #[test]
    fn url_layout_follows_the_player_mockup() {
        let mut keyboard = Keyboard::new(Mode::Url, String::new());
        let rows = keyboard.rows();
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0], chars!("https://" "http://" ".m3u8" ".m3u" ".txt"));
        assert_eq!(rows[1], chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"));
        assert_eq!(rows[2], LETTERS[0]);
        assert_eq!(rows[3], chars!("a" "s" "d" "f" "g" "h" "j" "k" "l" "?"));
        assert_eq!(rows[4][0], Key::Shift);
        assert_eq!(&rows[4][1..], chars!("z" "x" "c" "v" "b" "n" "m" "=" "&"));
        assert_eq!(&rows[5][..5], chars!("/" ":" "." "-" "_"));
        assert_eq!(
            &rows[5][5..],
            &[Key::Back, Key::Clear, Key::Cancel, Key::Submit]
        );
        // The mock-up's flex weights, in 40 px letters.
        let weights =
            |r: &[Key]| -> Vec<f32> { r.iter().map(|&k| keyboard.width(k) / 40.).collect() };
        assert_eq!(weights(rows[0]), vec![2., 2., 1.5, 1.3, 1.2]);
        assert_eq!(
            weights(rows[5]),
            vec![1., 1., 1., 1., 1., 1.7, 1.7, 1.7, 2.]
        );
        assert_eq!(weights(rows[4])[0], 1.4);
        assert_eq!(weights(rows[2]), vec![1.; 10]);
        // A provider's link: ?, = and &, a 0, and ⇧ for the next letter
        // only (an address piece or a symbol leaves it waiting).
        press(&mut keyboard, Key::Char("http://"));
        press(&mut keyboard, Key::Shift);
        press(&mut keyboard, Key::Char("."));
        press(&mut keyboard, Key::Char("a"));
        press(&mut keyboard, Key::Char("b"));
        for k in ["?", "u", "=", "1", "0", "&", "p", "="] {
            press(&mut keyboard, Key::Char(k));
        }
        assert_eq!(keyboard.text(), "http://.Ab?u=10&p=");
        assert!(!keyboard.shifted);
        press(&mut keyboard, Key::Clear);
        // An address is long; nothing is uppercased by itself.
        assert_eq!(keyboard.max, 2048);
        press(&mut keyboard, Key::Char("https://"));
        press(&mut keyboard, Key::Char("q"));
        press(&mut keyboard, Key::Char(".m3u"));
        assert_eq!(keyboard.text(), "https://q.m3u");
        // Voltar is the screen's to act on: the text stays.
        assert_eq!(press(&mut keyboard, Key::Cancel), None);
        assert_eq!(keyboard.text(), "https://q.m3u");
        assert_eq!(
            press(&mut keyboard, Key::Submit),
            Some("https://q.m3u".into())
        );
        assert_eq!(press(&mut keyboard, Key::Clear), None);
        assert_eq!(keyboard.text(), "");
        assert_eq!(
            press(&mut keyboard, Key::Submit),
            None,
            "empty is not saved"
        );
    }
    /// Arch Player's Soloist key keyboard (S31c, `s31c-spotify-chave-teclado`):
    /// digits on top, the letters with "-" after l, aA (one-shot capitals)
    /// and the erase key around z-m, Limpar and Salvar at the bottom, every
    /// row filling the width by the mock-up's flex weights.
    #[test]
    fn key_layout_follows_the_player_mockup() {
        let mut keyboard = Keyboard::new(Mode::Key, String::new());
        let rows = keyboard.rows();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0], chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"));
        assert_eq!(rows[1], LETTERS[0]);
        assert_eq!(rows[2], chars!("a" "s" "d" "f" "g" "h" "j" "k" "l" "-"));
        assert_eq!(rows[3], LETTERS[2]);
        assert_eq!(rows[4], &[Key::Clear, Key::Submit]);
        let weights =
            |r: &[Key]| -> Vec<f32> { r.iter().map(|&k| keyboard.width(k) / 40.).collect() };
        assert_eq!(weights(rows[3])[0], 1.4);
        assert_eq!(weights(rows[3])[8], 1.4);
        assert_eq!(weights(rows[4]), vec![2., 2.4]);
        // A key is long (Soloist's are 32+ characters); shown as typed.
        assert!(keyboard.max >= 128);
        press(&mut keyboard, Key::Char("7"));
        press(&mut keyboard, Key::Shift);
        press(&mut keyboard, Key::Char("f"));
        press(&mut keyboard, Key::Char("-"));
        assert_eq!(keyboard.text(), "7F-");
        assert_eq!(keyboard.display(), "7F-");
        assert_eq!(press(&mut keyboard, Key::Submit), Some("7F-".into()));
        assert_eq!(keyboard.handle(Button::Start), Some("7F-".into()));
        assert_eq!(press(&mut keyboard, Key::Clear), None);
        assert_eq!(keyboard.text(), "");
        assert_eq!(keyboard.handle(Button::Start), None, "empty is not saved");
        // Down from aA lands on Limpar, from ⌫ on Salvar.
        keyboard.row = 3;
        keyboard.column = 0;
        keyboard.handle(Button::Down);
        assert_eq!(keyboard.selected(), (4, 0));
        keyboard.row = 3;
        keyboard.column = 8;
        keyboard.handle(Button::Down);
        assert_eq!(keyboard.selected(), (4, 1));
    }
    /// Arch Player's Smart Life user code (S18c, `s18c-codigo`): the Key
    /// layout with capital letters on the keys (the mock-up draws them),
    /// aA a lasting switch to lowercase (a code is typed in one case),
    /// Limpar and Gerar QR (the screen names START's key); 32 at most.
    #[test]
    fn user_code_layout_follows_s18c() {
        let mut keyboard = Keyboard::new(Mode::UserCode, String::new());
        let rows = keyboard.rows();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0], chars!("1" "2" "3" "4" "5" "6" "7" "8" "9" "0"));
        assert_eq!(rows[1], chars!("Q" "W" "E" "R" "T" "Y" "U" "I" "O" "P"));
        assert_eq!(rows[2], chars!("A" "S" "D" "F" "G" "H" "J" "K" "L" "-"));
        assert_eq!(rows[3].first(), Some(&Key::Shift));
        assert_eq!(rows[3].last(), Some(&Key::Back));
        assert_eq!(rows[3].len(), 9);
        assert_eq!(rows[4], &[Key::Clear, Key::Submit]);
        let weights =
            |r: &[Key]| -> Vec<f32> { r.iter().map(|&k| keyboard.width(k) / 40.).collect() };
        assert_eq!(weights(rows[3])[0], 1.4);
        assert_eq!(weights(rows[4]), vec![2., 2.4]);
        assert_eq!(keyboard.max, 32);
        press(&mut keyboard, Key::Char("S"));
        press(&mut keyboard, Key::Char("L"));
        press(&mut keyboard, Key::Char("7"));
        assert_eq!(keyboard.text(), "SL7");
        // aA stays on: every letter after it is lowercase until it is
        // pressed again.
        press(&mut keyboard, Key::Shift);
        assert!(keyboard.shifted);
        press(&mut keyboard, Key::Char("Q"));
        press(&mut keyboard, Key::Char("2"));
        press(&mut keyboard, Key::Char("K"));
        assert_eq!(keyboard.text(), "SL7q2k");
        assert!(keyboard.shifted, "the switch is not one-shot");
        press(&mut keyboard, Key::Shift);
        press(&mut keyboard, Key::Char("-"));
        press(&mut keyboard, Key::Char("A"));
        assert_eq!(keyboard.text(), "SL7q2k-A");
        assert_eq!(press(&mut keyboard, Key::Submit), Some("SL7q2k-A".into()));
        assert_eq!(press(&mut keyboard, Key::Clear), None);
        assert_eq!(keyboard.handle(Button::Start), None, "empty is not sent");
        for _ in 0..40 {
            press(&mut keyboard, Key::Char("9"));
        }
        assert_eq!(keyboard.text().len(), 32);
    }
    /// Arch Player's console name (S32c, `s32c-spotify-renomear`): the
    /// letters as s21c's, the bottom row 123, espaço, Padrão and Salvar
    /// (weights 1.4, 6, 1.9, 3); Padrão is the screen's (the keyboard
    /// leaves the text); 32 characters at most.
    #[test]
    fn name_layout_follows_s32c() {
        let mut keyboard = Keyboard::new(Mode::Name, "Arch R".into());
        let rows = keyboard.rows();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0], LETTERS[0]);
        assert_eq!(rows[1], LETTERS[1]);
        assert_eq!(rows[2], LETTERS[2]);
        assert_eq!(
            rows[3],
            &[Key::Layer(1, "123"), Key::Space, Key::Reset, Key::Submit]
        );
        let weights: Vec<f32> = rows[3].iter().map(|&k| keyboard.width(k) / 40.).collect();
        assert_eq!(weights, vec![1.4, 6., 1.9, 3.]);
        assert_eq!(keyboard.max, 32);
        assert_eq!(press(&mut keyboard, Key::Reset), None);
        assert_eq!(keyboard.text(), "Arch R", "Padrão is the screen's");
        // The digits layer keeps Padrão and Salvar, and goes back.
        press(&mut keyboard, Key::Layer(1, "123"));
        let last = keyboard.rows()[keyboard.rows().len() - 1];
        assert_eq!(
            last,
            &[Key::Layer(0, "abc"), Key::Space, Key::Reset, Key::Submit]
        );
        press(&mut keyboard, Key::Char("3"));
        assert_eq!(keyboard.text(), "Arch R3");
        press(&mut keyboard, Key::Layer(0, "abc"));
        assert_eq!(keyboard.rows()[0], LETTERS[0]);
        assert_eq!(press(&mut keyboard, Key::Submit), Some("Arch R3".into()));
    }
    /// Arch Player's file name (S16h, `s16h-teclado`): digits, the letters
    /// with ç, and the bottom row ABC, #+=, espaço, OK (weights 1.6, 1.6,
    /// 4, 2); a second layer of the symbols a file name takes.
    #[test]
    fn file_name_layout_follows_s16h() {
        let mut keyboard = Keyboard::new(Mode::FileName, "Fotos".into());
        let rows = keyboard.rows();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0], SEARCH[0]);
        assert_eq!(rows[2], SEARCH[2]);
        assert_eq!(
            rows[4],
            &[
                Key::Layer(0, "ABC"),
                Key::Layer(1, "#+="),
                Key::Space,
                Key::Submit
            ]
        );
        let weights: Vec<f32> = rows[4].iter().map(|&k| keyboard.width(k) / 40.).collect();
        assert_eq!(weights, vec![1.6, 1.6, 4., 2.]);
        assert_eq!(keyboard.max, 255);
        press(&mut keyboard, Key::Layer(1, "#+="));
        assert_eq!(keyboard.rows().len(), 5, "the keys do not jump");
        press(&mut keyboard, Key::Char("_"));
        assert_eq!(keyboard.text(), "Fotos_");
        press(&mut keyboard, Key::Layer(0, "ABC"));
        assert_eq!(keyboard.rows()[0], SEARCH[0]);
        assert_eq!(press(&mut keyboard, Key::Submit), Some("Fotos_".into()));
        let mut empty = Keyboard::new(Mode::FileName, String::new());
        assert_eq!(press(&mut empty, Key::Submit), None, "no empty name");
    }
    #[test]
    fn byte_limit_is_enforced() {
        let mut keyboard = Keyboard::new(Mode::Text, "x".repeat(31));
        keyboard.max = 32;
        press(&mut keyboard, Key::Char(".com"));
        assert_eq!(keyboard.text().len(), 31);
        press(&mut keyboard, Key::Char("a"));
        assert_eq!(keyboard.text().len(), 32);
    }
}
