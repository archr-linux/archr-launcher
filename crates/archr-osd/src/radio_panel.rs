//! The mini-player's Radio panel (s24b, F137; KPlayer's
//! `bg_miniplayer.h` radio menu): the stations Archer Player wrote to
//! `radio-panel.json`, four filter chips, A plays the filtered list from
//! the focused station, L2/R2 step through it, B goes back to Player.
//! No network and no decoder here: the logos are lettered tiles.
use crate::mini::{MiniAction, Panel};
use crate::pads::PadKey;
use archr_player_proto::{Command, Item, Kind};
use std::path::Path;

/// Written by Archer Player (`radio::write_panel`) in its data folder.
pub const PANEL_FILE: &str = "/storage/.config/arch-player/radio-panel.json";
/// KPlayer's 64 stations (`BG_MP_MAX_RADIOS`).
pub const PANEL_MAX: usize = 64;

/// s24b's chips, in the mock-up's order (KPlayer's TODAS, FAVORITAS,
/// USUÁRIO, BRASIL; the last is the system language's country).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadioFilter {
    All,
    Favorites,
    Mine,
    Brasil,
}

impl RadioFilter {
    pub const ORDER: [RadioFilter; 4] = [
        RadioFilter::All,
        RadioFilter::Favorites,
        RadioFilter::Mine,
        RadioFilter::Brasil,
    ];

    /// The next chip (Right) or the one before (Left), round.
    fn step(self, up: bool) -> Self {
        let at = Self::ORDER.iter().position(|&f| f == self).unwrap_or(0);
        Self::ORDER[(at + if up { 1 } else { 3 }) % 4]
    }

    fn admits(self, s: &PanelStation) -> bool {
        match self {
            RadioFilter::All => true,
            RadioFilter::Favorites => s.fav,
            RadioFilter::Mine => s.mine,
            RadioFilter::Brasil => s.region,
        }
    }
}

/// The largest file read (64 stations take a few KiB).
const PANEL_LIMIT: u64 = 256 * 1024;
/// A tile with no colour in the file (the mock-up's grey).
pub const NO_TINT: [u8; 3] = [0x48, 0x48, 0x4A];
/// The longest text kept from a field (the card ellipsizes anyway).
const FIELD_MAX: usize = 256;

/// One station as the file has it.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelStation {
    pub name: String,
    pub url: String,
    /// The second line ("Brazil · Pop").
    pub sub: String,
    /// The tile's letters and colour (the app's `monogram` and `tint`).
    pub mono: String,
    pub tint: [u8; 3],
    pub fav: bool,
    pub mine: bool,
    pub region: bool,
}

/// A field's text without control characters, trimmed and bounded.
fn text(v: &serde_json::Value, key: &str) -> String {
    let s = v.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
    s.chars()
        .filter(|c| !c.is_control())
        .take(FIELD_MAX)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Only an http(s) stream with a host and no space, quote or angle
/// bracket (the app's `stream_url`): never `file:`, `rtmp:` or a script.
fn playable(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return false;
    };
    rest.split(['/', '?', '#'])
        .next()
        .is_some_and(|h| !h.is_empty())
        && !url
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '\\'))
}

/// The letters of a station the file does not list (Archer Player's
/// `screens::radio::monogram`): a word in capitals of two to four letters
/// ("USP"; not FM or AM), else the initials of its first two words
/// ("Antena 1" A1, "BandNews FM" BN), else the first three letters of its
/// only word.
pub fn monogram(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c == '-' || c == '/')
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    let acronym = words.iter().find(|w| {
        let n = w.chars().count();
        (2..=4).contains(&n)
            && w.chars().all(|c| c.is_uppercase() || c.is_ascii_digit())
            && w.chars().any(char::is_alphabetic)
            && !matches!(**w, "FM" | "AM")
    });
    if let Some(a) = acronym {
        return (*a).to_owned();
    }
    let mut parts: Vec<String> = Vec::new();
    for w in &words {
        let mut part = String::new();
        let mut lower = false;
        for c in w.chars().filter(|c| c.is_alphanumeric()) {
            if c.is_uppercase() && lower {
                parts.push(std::mem::take(&mut part));
            }
            lower = c.is_lowercase();
            part.push(c);
        }
        if !part.is_empty() {
            parts.push(part);
        }
    }
    let first = |s: &String| s.chars().next().into_iter().flat_map(char::to_uppercase);
    match parts.len() {
        0 => String::new(),
        1 => parts[0]
            .chars()
            .take(3)
            .flat_map(char::to_uppercase)
            .collect(),
        _ => parts.iter().take(2).flat_map(first).collect(),
    }
}

/// "#RRGGBB", else the grey tile.
fn tint(hex: &str) -> [u8; 3] {
    let hex = hex.strip_prefix('#').unwrap_or("");
    match u32::from_str_radix(hex, 16) {
        Ok(v) if hex.len() == 6 => [(v >> 16) as u8, (v >> 8) as u8, v as u8],
        _ => NO_TINT,
    }
}

fn station(v: &serde_json::Value) -> Option<PanelStation> {
    let flag = |key: &str| v.get(key).and_then(serde_json::Value::as_bool) == Some(true);
    let (name, url) = (text(v, "name"), text(v, "url"));
    (!name.is_empty() && playable(&url)).then(|| PanelStation {
        sub: text(v, "sub"),
        mono: text(v, "mono").chars().take(4).collect(),
        tint: tint(&text(v, "tint")),
        fav: flag("fav"),
        mine: flag("mine"),
        region: flag("region"),
        name,
        url,
    })
}

pub struct RadioPanel {
    pub filter: RadioFilter,
    /// Index into [`RadioPanel::shown`].
    pub row: usize,
    stations: Vec<PanelStation>,
}

impl RadioPanel {
    /// The panel of the file at `path`; None (no Rádio row, no tab) when
    /// it is missing, garbled, too big or holds no playable station. A
    /// bad entry drops alone; past [`PANEL_MAX`] the rest is left out.
    pub fn load(path: &Path) -> Option<Self> {
        use std::io::Read;
        let file = std::fs::File::open(path).ok()?;
        if !file
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= PANEL_LIMIT)
        {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(PANEL_LIMIT + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > PANEL_LIMIT {
            return None;
        }
        let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let stations: Vec<PanelStation> = json
            .get("stations")?
            .as_array()?
            .iter()
            .filter_map(station)
            .take(PANEL_MAX)
            .collect();
        (!stations.is_empty()).then_some(RadioPanel {
            filter: RadioFilter::All,
            row: 0,
            stations,
        })
    }

    /// The station of `url`, whatever chip is lit.
    pub fn station(&self, url: &str) -> Option<&PanelStation> {
        self.stations.iter().find(|s| s.url == url)
    }

    /// The stations the chip lets through, in the file's order.
    pub fn shown(&self) -> Vec<&PanelStation> {
        self.stations
            .iter()
            .filter(|s| self.filter.admits(s))
            .collect()
    }

    /// Focuses `url` (what plays) when the chip shows it.
    pub fn focus_url(&mut self, url: &str) {
        if let Some(at) = self.shown().iter().position(|s| s.url == url) {
            self.row = at;
        }
    }

    pub fn input(&mut self, k: PadKey) -> MiniAction {
        let count = self.shown().len();
        self.row = self.row.min(count.saturating_sub(1));
        match k {
            PadKey::L3R3 => MiniAction::Close,
            PadKey::B => MiniAction::Panel(Panel::Player),
            PadKey::Up => {
                self.row = self.row.saturating_sub(1);
                MiniAction::None
            }
            PadKey::Down => {
                self.row = (self.row + 1).min(count.saturating_sub(1));
                MiniAction::None
            }
            PadKey::Left | PadKey::Right => {
                self.filter = self.filter.step(k == PadKey::Right);
                self.row = 0;
                MiniAction::None
            }
            PadKey::L2 => MiniAction::Send(Command::Prev),
            PadKey::R2 => MiniAction::Send(Command::Next),
            PadKey::A | PadKey::Start if count > 0 => MiniAction::Send(Command::Load {
                kind: Kind::Radio,
                items: self
                    .shown()
                    .into_iter()
                    .map(|s| Item {
                        path: s.url.clone(),
                        title: Some(s.name.clone()),
                        artist: None,
                        album: None,
                        headers: Vec::new(),
                        variants: Vec::new(),
                    })
                    .collect(),
                start: self.row,
                at: None,
                lang: None,
                max_height: None,
                live: false,
            }),
            PadKey::A | PadKey::Start | PadKey::Y => MiniAction::None,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mini::tests::{open, playing, rig};
    use crate::mini::{Mini, MiniRow, Panel};
    use archr_player_proto::{Command, Kind};
    use std::time::Instant;

    /// s24b's six stations; Antena 1 and Rádio Câmara favourites, Rádio
    /// USP the user's, the rest the region's.
    pub(crate) const S24B: &str = r##"{"version":1,"stations":[
 {"name":"Antena 1","url":"https://a1.example.com/live","sub":"São Paulo","mono":"A1","tint":"#1F6FEB","fav":true,"mine":false,"region":true},
 {"name":"Rádio Inconfidência","url":"https://inc.example.com/live","sub":"Belo Horizonte","mono":"INC","tint":"#B22222","fav":false,"mine":false,"region":true},
 {"name":"Rádio Câmara","url":"https://camara.example.com/live","sub":"Brasília","mono":"RC","tint":"#0F7B3F","fav":true,"mine":false,"region":true},
 {"name":"Rádio USP","url":"https://usp.example.com/live","sub":"São Paulo","mono":"USP","tint":"#1D3557","fav":false,"mine":true,"region":false},
 {"name":"Cultura Brasil","url":"https://cultura.example.com/live","sub":"São Paulo","mono":"CB","tint":"#6A1B9A","fav":false,"mine":false,"region":true},
 {"name":"Rádio Nacional","url":"https://nacional.example.com/live","sub":"Rio de Janeiro","mono":"NAC","tint":"#004B87","fav":false,"mine":false,"region":true}
]}"##;

    pub(crate) fn file(body: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("radio-panel.json");
        std::fs::write(&path, body).unwrap();
        (dir, path)
    }

    fn panel() -> RadioPanel {
        let (_dir, path) = file(S24B);
        RadioPanel::load(&path).expect("s24b's file loads")
    }

    fn names(p: &RadioPanel) -> Vec<&str> {
        p.shown().iter().map(|s| s.name.as_str()).collect()
    }

    #[test]
    fn radio_row_hidden_without_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = rig();
        r.ctl.set_radio_file(dir.path().join("radio-panel.json"));
        open(&mut r, Instant::now());
        let m = r.ctl.mini.as_ref().unwrap();
        assert!(!m.rows().contains(&MiniRow::RadioMenu));
        assert_eq!(m.panels(), [Panel::Player]);
        // Archer Player wrote it: the next L3+R3 shows the row and the tab.
        std::fs::write(dir.path().join("radio-panel.json"), S24B).unwrap();
        r.ctl.handle(&[crate::pads::PadKey::L3R3], Instant::now());
        open(&mut r, Instant::now());
        let m = r.ctl.mini.as_ref().unwrap();
        assert!(m.rows().contains(&MiniRow::RadioMenu));
        assert_eq!(m.panels(), [Panel::Player, Panel::Radio]);
    }

    #[test]
    fn filters_cycle_in_mockup_order() {
        let mut p = panel();
        assert_eq!(p.filter, RadioFilter::All);
        assert_eq!(names(&p).len(), 6);
        p.row = 3;
        let mut seen = Vec::new();
        for _ in 0..4 {
            assert_eq!(p.input(PadKey::Right), MiniAction::None);
            seen.push(p.filter);
            assert_eq!(p.row, 0, "a new chip starts at its first station");
        }
        use RadioFilter::*;
        assert_eq!(seen, [Favorites, Mine, Brasil, All]);
        p.input(PadKey::Left);
        assert_eq!(p.filter, Brasil);
        assert_eq!(
            names(&p),
            [
                "Antena 1",
                "Rádio Inconfidência",
                "Rádio Câmara",
                "Cultura Brasil",
                "Rádio Nacional"
            ]
        );
        p.input(PadKey::Left);
        assert_eq!(names(&p), ["Rádio USP"]);
        p.input(PadKey::Left);
        assert_eq!(names(&p), ["Antena 1", "Rádio Câmara"]);
        // Up/Down stay inside the chip's stations.
        p.input(PadKey::Down);
        p.input(PadKey::Down);
        assert_eq!(p.row, 1);
        p.input(PadKey::Up);
        p.input(PadKey::Up);
        assert_eq!(p.row, 0);
    }

    #[test]
    fn a_loads_filtered_list_from_station() {
        let mut p = panel();
        p.input(PadKey::Right);
        p.input(PadKey::Down);
        let MiniAction::Send(Command::Load {
            kind,
            items,
            start,
            at,
            ..
        }) = p.input(PadKey::A)
        else {
            panic!("A plays");
        };
        assert_eq!((kind, start, at), (Kind::Radio, 1, None));
        let urls: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://a1.example.com/live",
                "https://camara.example.com/live"
            ]
        );
        assert_eq!(items[1].title.as_deref(), Some("Rádio Câmara"));
        // START plays too; a chip with no station plays nothing.
        assert!(matches!(p.input(PadKey::Start), MiniAction::Send(_)));
        let (_dir, path) = file(
            r#"{"stations":[{"name":"Só","url":"https://so.example.com/","fav":false,"mine":false,"region":false}]}"#,
        );
        let mut p = RadioPanel::load(&path).unwrap();
        p.input(PadKey::Right);
        assert!(p.shown().is_empty());
        assert_eq!(p.input(PadKey::A), MiniAction::None);
    }

    #[test]
    fn l2r2_change_station() {
        let mut p = panel();
        assert_eq!(p.input(PadKey::L2), MiniAction::Send(Command::Prev));
        assert_eq!(p.input(PadKey::R2), MiniAction::Send(Command::Next));
        // Through the controller: the daemon gets them.
        let (_dir, path) = file(S24B);
        let mut r = rig();
        r.ctl.set_radio_file(path);
        open(&mut r, Instant::now());
        r.ctl.mini.as_mut().unwrap().panel = Panel::Radio;
        r.ctl.handle(&[PadKey::R2, PadKey::L2], Instant::now());
        let sent = r.link.sent.borrow();
        assert!(sent.contains(&Command::Next) && sent.contains(&Command::Prev));
    }

    #[test]
    fn b_returns_to_player_panel() {
        let mut m = Mini::new(Some(playing()));
        m.radio = Some(panel());
        let at = m
            .rows()
            .iter()
            .position(|&r| r == MiniRow::RadioMenu)
            .unwrap();
        m.row = at;
        assert_eq!(m.input(PadKey::A), MiniAction::Panel(Panel::Radio));
        assert_eq!(m.panel, Panel::Radio);
        m.input(PadKey::Right);
        assert_eq!(m.radio.as_ref().unwrap().filter, RadioFilter::Favorites);
        assert_eq!(m.input(PadKey::B), MiniAction::Panel(Panel::Player));
        assert_eq!(m.panel, Panel::Player);
        assert_eq!(m.row, at, "back on the Rádio row");
        // L3+R3 closes from the Radio panel as from Player.
        m.input(PadKey::A);
        assert_eq!(m.input(PadKey::L3R3), MiniAction::Close);
    }

    #[test]
    fn garbled_file_hides_panel() {
        for body in [
            "",
            "{",
            "not json",
            "[]",
            "{\"stations\": 3}",
            "{\"stations\": []}",
            // No playable station: file:, rtmp:, no URL, no name.
            r#"{"stations":[{"name":"A","url":"file:///etc/passwd"},{"name":"B","url":"rtmp://x/y"},{"name":"C"},{"url":"https://x.example.com/"}]}"#,
        ] {
            let (_dir, path) = file(body);
            assert!(RadioPanel::load(&path).is_none(), "{body:?}");
        }
        let (_dir, missing) = file("");
        assert!(RadioPanel::load(&missing.with_file_name("none.json")).is_none());
        // Too big for Archer Player's file: not read.
        let (_dir, path) = file(&format!(
            "{{\"pad\":\"{}\",\"stations\":[{{\"name\":\"A\",\"url\":\"https://a.example.com/\"}}]}}",
            "x".repeat(300 * 1024)
        ));
        assert!(RadioPanel::load(&path).is_none());
        // Bad entries drop alone; more than 64 are cut; a bad tint is grey.
        let many: Vec<String> = (0..80)
            .map(|i| {
                format!(r#"{{"name":"R{i}","url":"https://r.example.com/{i}","tint":"blue"}}"#)
            })
            .collect();
        let (_dir, path) = file(&format!(
            r#"{{"stations":[{{"name":"Ruim","url":"javascript:alert(1)"}},{}]}}"#,
            many.join(",")
        ));
        let p = RadioPanel::load(&path).unwrap();
        assert_eq!(p.shown().len(), PANEL_MAX);
        assert_eq!(p.shown()[0].name, "R0");
        assert_eq!(p.shown()[0].tint, [0x48, 0x48, 0x4A]);
        // A controller that finds a garbled file shows no Rádio row.
        let (_dir, path) = file("{");
        let mut r = rig();
        r.ctl.set_radio_file(path);
        open(&mut r, Instant::now());
        assert!(!r
            .ctl
            .mini
            .as_ref()
            .unwrap()
            .rows()
            .contains(&MiniRow::RadioMenu));
    }
}

#[cfg(test)]
mod view_tests {
    use super::tests::{file, S24B};
    use super::*;
    use crate::mini::tests::{assets, playing, status};
    use crate::mini::{view, Glyph, Mini, Panel};

    /// s24b's card: Rádio Inconfidência focused, Antena 1 playing.
    pub(crate) fn s24b() -> Mini {
        let (_dir, path) = file(S24B);
        let mut snapshot = playing();
        snapshot.kind = Some(Kind::Radio);
        let item = snapshot.item.as_mut().unwrap();
        item.path = "https://a1.example.com/live".into();
        item.title = Some("Antena 1".into());
        let mut m = Mini::new(Some(snapshot));
        m.radio = RadioPanel::load(&path);
        m.panel = Panel::Radio;
        m.radio.as_mut().unwrap().row = 1;
        m
    }

    #[test]
    fn the_radio_view_follows_the_file_and_the_language() {
        let a = assets("pt_BR");
        let v = view(&s24b(), &status(), &a);
        let tabs: Vec<&str> = v.tabs.iter().map(|t| t.1.as_str()).collect();
        assert_eq!((tabs, v.active), (vec!["Player", "Rádio"], 1));
        let r = v.radio.as_ref().expect("the Radio panel's body");
        assert_eq!(r.chips, ["Todas", "Favoritas", "Minhas", "Brasil"]);
        assert_eq!((r.filter, r.focus), (0, 1));
        assert_eq!(r.rows.len(), 6);
        assert_eq!(
            (r.rows[0].name.as_str(), r.rows[0].sub.as_str()),
            ("Antena 1", "São Paulo")
        );
        assert_eq!(
            (r.rows[1].mono.as_str(), r.rows[1].tint),
            ("INC", [0xB2, 0x22, 0x22])
        );
        let lit: Vec<bool> = r.rows.iter().map(|row| row.playing).collect();
        assert_eq!(lit, [true, false, false, false, false, false]);
        assert_eq!(r.empty, None);
        let hints: Vec<&str> = v.hints.iter().map(|h| h.1.as_str()).collect();
        assert_eq!(hints, ["Tocar", "Filtro", "Estação", "Voltar"]);
        assert_eq!(v.hints[0].0, Glyph::Button('A', true));
        // A chip with nothing in it says so.
        let mut m = s24b();
        let (_dir, path) = file(
            r#"{"stations":[{"name":"Só","url":"https://so.example.com/","fav":false,"mine":false,"region":false}]}"#,
        );
        m.radio = RadioPanel::load(&path);
        m.radio.as_mut().unwrap().filter = RadioFilter::Favorites;
        let r = view(&m, &status(), &a).radio.unwrap();
        assert!(r.rows.is_empty());
        assert!(r.empty.as_deref().is_some_and(|t| !t.is_empty()));
        // The Player panel draws no radio body.
        let mut m = s24b();
        m.panel = Panel::Player;
        assert!(view(&m, &status(), &a).radio.is_none());
    }

    /// s24b at every size: the chip lit in the text colour, each station's
    /// lettered tile in its colour where the mock-up puts it, the focused
    /// row's fill; written out for the comparison when asked.
    #[test]
    fn the_radio_card_draws_chips_and_tiles() {
        let mut a = assets("pt_BR");
        // The launcher's default theme (Ellegance) as it hands it over.
        a.restyle(&crate::look::Look::parse(
            "[colors]\nsurface = \"#16161C\"\ntext = \"#F5F5F7\"\ntext_secondary = \"#EBEBF59E\"\n\
             muted = \"#8E8E93\"\naccent = \"#0A84FF\"\nsuccess = \"#30D158\"\n",
        ));
        let v = view(&s24b(), &status(), &a);
        for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
            let s = (w as f32 / 640.0).min(h as f32 / 480.0);
            let square = (w as f32) / (h as f32) < 1.2;
            let (cw, ch) = (576.0 * s, if square { 460.0 } else { 372.0 } * s);
            let (x0, y0) = (
                ((w as f32 - cw) / 2.0).round(),
                ((h as f32 - ch) / 2.0).round(),
            );
            let (ix, by) = (x0 + 12.0 * s, y0 + 56.0 * s);
            let frame = crate::mini::render(&v, &a, (w, h));
            let px = |x: f32, y: f32| frame.pixel(x as u32, y as u32).unwrap().demultiply();
            // "Todas": the lit chip, near the text colour.
            let chip = px(ix + 4.0 * s, by + 13.0 * s);
            assert!(
                chip.red() > 220 && chip.blue() > 220,
                "{w}x{h}: chip {chip:?}"
            );
            // The tiles of rows 0-3, by the left edge of the tile.
            let tiles = [[0x1F, 0x6F, 0xEB], [0xB2, 0x22, 0x22], [0x0F, 0x7B, 0x3F]];
            for (n, rgb) in tiles.iter().enumerate() {
                let y = by + (32.0 + 56.0 * n as f32 + 27.0) * s;
                let p = px(ix + 15.0 * s, y);
                let near = |a: u8, b: u8| a.abs_diff(b) < 12;
                assert!(
                    near(p.red(), rgb[0]) && near(p.green(), rgb[1]) && near(p.blue(), rgb[2]),
                    "{w}x{h}: tile {n} {p:?}"
                );
            }
            if let Some(dir) = std::env::var_os("ARCHR_OSD_CAPTURE_DIR") {
                frame
                    .save_png(
                        std::path::Path::new(&dir).join(format!("s24b-mini-radio-{w}x{h}.png")),
                    )
                    .unwrap();
            }
        }
    }

    #[test]
    fn radio_strings_have_glyphs_in_every_language() {
        let mut missing = Vec::new();
        for language in ["en", "es", "de", "ru", "zh_CN", "pt_BR"] {
            let a = assets(language);
            let (regular, semibold) = a.fonts().unwrap();
            let mut m = s24b();
            let v = view(&m, &status(), &a);
            let r = v.radio.as_ref().unwrap();
            let mut texts: Vec<String> = r.chips.clone();
            texts.extend(v.hints.iter().map(|h| h.1.clone()));
            let (_dir, path) =
                file(r#"{"stations":[{"name":"S","url":"https://s.example.com/"}]}"#);
            m.radio = RadioPanel::load(&path);
            m.radio.as_mut().unwrap().filter = RadioFilter::Favorites;
            texts.extend(view(&m, &status(), &a).radio.unwrap().empty);
            for text in texts {
                assert!(!text.is_empty(), "{language}: empty text");
                for font in [regular, semibold] {
                    for ch in text.chars().filter(|c| !c.is_whitespace()) {
                        if !crate::card::has_glyph(font, ch) {
                            missing.push(format!("{language}: {ch} in {text}"));
                        }
                    }
                }
            }
        }
        missing.dedup();
        assert!(missing.is_empty(), "no glyph: {missing:?}");
    }
}
