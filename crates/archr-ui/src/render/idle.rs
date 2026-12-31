//! The idle screen (Inatividade), on a 640-wide composition: battery and
//! Wi-Fi top right, the clock, the date and the weather in the middle, the
//! music and the last game in cards at the bottom. Its own fixed colours,
//! as a lock screen: black, the text grey, nothing that moves.
use super::*;
use crate::idle::{date_text, duration_text, Background, View};

const fn ink(rgb: u32) -> Rgba {
    Rgba {
        r: (rgb >> 16) as u8,
        g: (rgb >> 8) as u8,
        b: rgb as u8,
        a: 255,
    }
}
const BLACK: Rgba = ink(0x000000);
const CLOCK: Rgba = ink(0xE6EDF3);
const SOFT: Rgba = ink(0x9BA7B4);
const DIM: Rgba = ink(0x6B7785);
const TITLE: Rgba = ink(0xC5CFDA);
const CARD: Rgba = ink(0x0B0F14);
const CARD_EDGE: Rgba = ink(0x161C23);
const THUMB: Rgba = ink(0x1C232C);
/// The picture behind, multiplied down: the last game's nearly black, the
/// user's own image less (it was chosen to be seen).
const COVER_SHADE: u8 = 40;
const IMAGE_SHADE: u8 = 110;

impl Ui<'_, '_> {
    pub(super) fn idle_screen(&mut self, view: &View, art: &Art<'_, '_>) -> Result<(), String> {
        let (width, height) = (self.frame.width, self.frame.height);
        self.canvas.set_draw_color(color(BLACK));
        self.canvas.clear();
        let shade = match view.prefs.background {
            Background::Black => None,
            Background::Cover => Some(COVER_SHADE),
            Background::Image => Some(IMAGE_SHADE),
        };
        let picture = view
            .picture
            .as_ref()
            .and_then(|path| art.pictures.and_then(|cache| cache.peek(path)));
        if let (Some(shade), Some(texture)) = (shade, picture) {
            let size = texture.query();
            let screen = Rect::new(0, 0, width, height);
            let part = crop((size.width, size.height), (width, height));
            let tint = Rgba {
                r: shade,
                g: shade,
                b: shade,
                a: 255,
            };
            self.geometry.cover_tinted(
                &mut self.canvas,
                texture,
                (screen, 0.),
                (255, Some(tint)),
                part,
            )?;
        }
        let tall = self.frame.reference().1;
        self.staged((640., tall), |ui| ui.idle_page(view, art))
    }

    fn idle_page(&mut self, view: &View, art: &Art<'_, '_>) -> Result<(), String> {
        let prefs = view.prefs;
        let (w, h) = (self.frame.width as i32, self.frame.height as i32);
        let (left, right, top) = (self.px(28.), w - self.px(28.), self.px(20.));
        if prefs.status {
            self.idle_status(right, top)?;
        }
        // The cards, from the bottom up: the last game, then the music.
        let gap = self.px(8.);
        let span = (right - left).max(1) as u32;
        let mut bottom = h - self.px(24.);
        let last = view.last.as_ref().filter(|_| prefs.last_game);
        let last_card = last.map(|_| {
            let card = Rect::new(left, bottom - self.px(56.), span, self.px(56.) as u32);
            bottom = card.y() - gap;
            card
        });
        let playing = view.now.playing.as_ref().filter(|_| prefs.music);
        let music_card = playing.map(|_| {
            let card = Rect::new(left, bottom - self.px(52.), span, self.px(52.) as u32);
            bottom = card.y() - gap;
            card
        });
        let floor = if last_card.is_some() || music_card.is_some() {
            bottom + gap
        } else {
            bottom
        };
        // The middle, centred between the status row and the cards.
        let ceiling = top + self.px(24.);
        let weather = view.now.weather.as_ref().filter(|_| prefs.weather);
        let (clock_h, date_h, weather_h, between) =
            (self.px(112.), self.px(24.), self.px(22.), self.px(6.));
        let parts = [
            (prefs.clock, clock_h),
            (prefs.date, date_h),
            (weather.is_some(), weather_h + between),
        ];
        let shown = parts.iter().filter(|p| p.0).count() as i32;
        let total: i32 =
            parts.iter().filter(|p| p.0).map(|p| p.1).sum::<i32>() + between * (shown - 1).max(0);
        let mut y = ceiling + (floor - ceiling - total).max(0) / 2;
        let unix = self.frame.unix;
        if prefs.clock {
            let twelve = self.shell.status.as_ref().is_some_and(Status::clock_12);
            let clock = match &view.fixed {
                Some((clock, _)) => clock.clone(),
                None => crate::status::local_clock(unix, twelve),
            };
            let band = Rect::new(0, y, w as u32, clock_h as u32);
            self.label_aligned(&clock, (Face::Regular, 112., CLOCK), band, Align::Center)?;
            self.only(&clock, Face::Regular, 112.);
            y += clock_h + between;
        }
        if prefs.date {
            let date = match &view.fixed {
                Some((_, date)) => date.clone(),
                None => date_text(&self.shell.catalog, unix),
            };
            let band = Rect::new(0, y, w as u32, date_h as u32);
            self.label_aligned(&date, (Face::Regular, 18., SOFT), band, Align::Center)?;
            y += date_h + between;
        }
        if let Some(weather) = weather {
            y += between;
            let temp = weather.temp.to_string();
            let sky = self.shell.catalog.text(&weather.sky);
            let line = if weather.city.is_empty() {
                self.shell
                    .catalog
                    .format("idle.weather_short", &[("temp", &temp), ("sky", &sky)])
            } else {
                self.shell.catalog.format(
                    "idle.weather_line",
                    &[("temp", &temp), ("sky", &sky), ("city", &weather.city)],
                )
            };
            let room = (right - left - self.px(26.)).max(1) as u32;
            let text_w = self.measure(&line, Face::Regular, 16.)?.min(room);
            let icon = self.px(18.);
            let x = (w - (icon + self.px(8.) + text_w as i32)) / 2;
            let glyph = Rect::new(x, y + (weather_h - icon) / 2, icon as u32, icon as u32);
            self.icon(Glyph::CloudSun, glyph, SOFT)?;
            let band = Rect::new(glyph.right() + self.px(8.), y, text_w, weather_h as u32);
            self.label(&line, (Face::Regular, 16., SOFT), band)?;
        }
        if let (Some(card), Some(playing)) = (music_card, playing) {
            self.rounded(card, self.px(12.) as f32, CARD, Some(CARD_EDGE))?;
            let pad = self.px(12.);
            let icon = self.px(18.);
            let glyph = Rect::new(
                card.x() + pad,
                card.y() + (card.height() as i32 - icon) / 2,
                icon as u32,
                icon as u32,
            );
            self.icon(Glyph::Music, glyph, DIM)?;
            let mut end = card.right() - pad;
            if let Some(length) = playing.length {
                let at = playing.position_at(self.frame.now);
                let time = format!("{} / {}", duration_text(at), duration_text(length));
                let tw = self.measure(&time, Face::Mono, 12.)?;
                let band = Rect::new(end - tw as i32, card.y(), tw, card.height());
                self.label(&time, (Face::Mono, 12., DIM), band)?;
                self.only(&time, Face::Mono, 12.);
                end -= tw as i32 + pad;
            }
            let x = glyph.right() + pad;
            let room = (end - x).max(1) as u32;
            let title = Rect::new(x, card.y() + self.px(9.), room, self.px(18.) as u32);
            self.label(&playing.title, (Face::Regular, 14., TITLE), title)?;
            if !playing.artist.is_empty() {
                let artist = Rect::new(x, card.y() + self.px(27.), room, self.px(16.) as u32);
                self.label(&playing.artist, (Face::Regular, 12., DIM), artist)?;
            }
        }
        if let (Some(card), Some(game)) = (last_card, last) {
            self.rounded(card, self.px(12.) as f32, CARD, Some(CARD_EDGE))?;
            let pad = self.px(12.);
            let thumb = Rect::new(
                card.x() + pad,
                card.y() + self.px(10.),
                self.px(36.) as u32,
                self.px(36.) as u32,
            );
            let radius = self.px(6.) as f32;
            let picture = game
                .picture
                .as_ref()
                .and_then(|path| art.pictures.and_then(|cache| cache.peek(path)));
            match picture {
                Some(texture) => {
                    let size = texture.query();
                    let part = crop((size.width, size.height), (thumb.width(), thumb.height()));
                    self.geometry
                        .cover(&mut self.canvas, texture, thumb, radius, 255, part)?;
                }
                None => self.rounded(thumb, radius, THUMB, None)?,
            }
            let x = thumb.right() + pad;
            let room = (card.right() - pad - x).max(1) as u32;
            let label = self.shell.catalog.text("idle.last_game");
            let band = Rect::new(x, card.y() + self.px(11.), room, self.px(16.) as u32);
            self.label(&label, (Face::Regular, 12., DIM), band)?;
            let band = Rect::new(x, card.y() + self.px(27.), room, self.px(18.) as u32);
            self.label(&game.name, (Face::Regular, 14., TITLE), band)?;
        }
        Ok(())
    }

    /// A text that changes on its own was drawn: its older ones are freed
    /// (`TextCache::only`).
    fn only(&mut self, text: &str, face: Face, size: f32) {
        let px = self.frame.font_size(size);
        if let Some(cache) = self.text.as_mut() {
            cache.only(text, face, px);
        }
    }

    /// Wi-Fi, the battery and its percent, right-aligned at `right` in the
    /// 24 px row at `top`; only what the console has.
    fn idle_status(&mut self, right: i32, top: i32) -> Result<(), String> {
        let Some((battery, wifi)) = self.shell.status.as_ref().map(|s| (s.battery, s.wifi)) else {
            return Ok(());
        };
        let row = self.px(24.);
        let mut x = right;
        if let Some(battery) = battery {
            let text = format!("{}%", battery.percent);
            let tw = self.measure(&text, Face::Mono, 13.)?;
            x -= tw as i32;
            self.label(
                &text,
                (Face::Mono, 13., DIM),
                Rect::new(x, top, tw, row as u32),
            )?;
            let side = self.px(16.);
            x -= self.px(5.) + side;
            let icon = Rect::new(x, top + (row - side) / 2, side as u32, side as u32);
            self.icon(battery_glyph(battery), icon, DIM)?;
            x -= self.px(12.);
        }
        if wifi.radio() {
            let side = self.px(15.);
            x -= side;
            let icon = Rect::new(x, top + (row - side) / 2, side as u32, side as u32);
            let ink = if wifi == crate::status::Radio::Connected {
                DIM
            } else {
                Rgba { a: 110, ..DIM }
            };
            self.icon(Glyph::Wifi, icon, ink)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idle::{Now, Playing, Prefs};

    /// Left on for an hour, a song playing: the clock and the song's time
    /// change on their own, and what they no longer say is not kept.
    #[test]
    fn an_hour_of_clock_keeps_no_old_text() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let themes = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let theme = Theme::load(&themes.join("default"));
        let ttf = sdl2::ttf::init().unwrap();
        let creator;
        let mut ui = Ui::new(640, 480, true).unwrap();
        creator = ui.canvas.texture_creator();
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        let start = ui.born;
        let view = View {
            prefs: Prefs::default(),
            now: Now {
                weather: None,
                playing: Some(Playing {
                    title: "Song".into(),
                    artist: "Band".into(),
                    position: 0.,
                    length: Some(7200.),
                    running: true,
                    at: start,
                }),
            },
            ..View::default()
        };
        assert!(view.prefs.clock && view.prefs.date && view.prefs.music);
        let mut kept = Vec::new();
        for minute in 0..60 {
            ui.frame.now = start + std::time::Duration::from_secs(minute * 60);
            // Noon in UTC, so the hour does not cross midnight's date.
            ui.frame.unix = 1_794_916_800 + minute * 60;
            ui.idle_screen(&view, &Art::default()).unwrap();
            let text = ui.text.as_ref().unwrap();
            kept.push((text.kept(), text.kept_bytes()));
        }
        assert!(kept[0].0 >= 5, "{kept:?}");
        // The title and the artist again when the time grows a digit.
        assert!(kept.iter().all(|k| k.0 <= kept[0].0 + 4), "{kept:?}");
        let most = kept.iter().map(|k| k.1).max().unwrap();
        assert!(most < kept[0].1 * 3 / 2, "{kept:?}");
    }
}
