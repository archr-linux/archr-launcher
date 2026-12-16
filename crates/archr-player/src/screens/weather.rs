//! Clima (plan 5, Task 7; F021, F113, F114): where to look (S15a), the
//! city search (S15b) and the forecast (S15c), one screen whose id follows
//! its view (`maquetes/screens/online.js`, s15a, s15b and s15c).
//!
//! Every request goes through [`crate::weather`] on a [`Jobs`] worker, never
//! on the render thread; Open-Meteo is the only service, and the IP lookup
//! only when the user asks for it (S15a's first row). The views hand over
//! with `Nav::Replace` so B from the forecast goes back to where the
//! weather was opened (the home, Options), not through the search. A
//! forecast fetched here also refreshes the home's card ([`Cx::forecast`]).
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::Jobs;
use crate::screens::home::sky_icon;
use crate::screens::iptv::tpx;
use crate::screens::search;
use crate::screens::ui::{self, Icon, Lead, Row, Scroll};
use crate::screens::{icons, Open};
use crate::weather::{self, Forecast, Full, Hour, Location, Place};
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Face, Keyboard, Rgba, Style};
use archr_ui::theme::Gradient;
use sdl2::rect::Rect;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often the screen looks for a worker's answer.
const POLL_EVERY: Duration = Duration::from_millis(100);

/// `controls.js`, `weatherSetup`.
const SETUP_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.confirm"),
    (Hint::UD, "player.hint.choose"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `weatherSearch` (START searches: it is in the commands
/// page, as the keyboard's other keys).
const SEARCH_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::B, "player.hint.back"),
];
/// The results have the focus: A picks.
const PICK_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.choose"),
    (Hint::X, "player.hint.erase"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `weather`.
const FORECAST_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.refresh"),
    (Hint::Y, "player.hint.place"),
    (Hint::B, "player.hint.back"),
];

/// What a worker brings back.
enum Job {
    Located(Result<Location, String>),
    /// `grab`: a search the user asked for (the focus goes to its results).
    Found {
        grab: bool,
        result: Result<Vec<Place>, String>,
    },
    Forecast(Result<(Full, bool), String>),
}

pub struct WeatherScreen {
    id: ScreenId,
    /// S15a: 0 the IP row, 1 the search row.
    focus: usize,
    /// S15b.
    kb: Keyboard,
    places: Vec<Place>,
    in_results: bool,
    scroll: Scroll,
    cols: usize,
    /// A search answered (empty or not): "nenhuma cidade" is true.
    searched: bool,
    search_failed: bool,
    /// S15c.
    full: Option<Full>,
    failed: bool,
    place: Option<Location>,
    jobs: Option<Jobs<Job>>,
    pending: Option<u64>,
    seq: u64,
    dirty: bool,
}

impl WeatherScreen {
    /// The view of `id`. S15c with no place saved is S15a; S15b with words
    /// already typed (`Open::Search`) searches them at once.
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let id = match id {
            ScreenId::S15c if cx.weather.location.is_none() => ScreenId::S15a,
            ScreenId::S15b | ScreenId::S15c => id,
            _ => ScreenId::S15a,
        };
        let query = match cx.pending.take() {
            Some(Open::Search { query, .. }) if id == ScreenId::S15b => query,
            other => {
                cx.pending = other;
                String::new()
            }
        };
        let typed = !query.trim().is_empty();
        let mut s = WeatherScreen {
            id,
            focus: 0,
            kb: Keyboard::new(Mode::Search, query),
            places: Vec::new(),
            in_results: false,
            scroll: Scroll::default(),
            cols: if cx.m.class == Class::Square { 1 } else { 2 },
            searched: false,
            search_failed: false,
            full: None,
            failed: false,
            place: cx.weather.location.clone(),
            jobs: None,
            pending: None,
            seq: 0,
            dirty: true,
        };
        match id {
            ScreenId::S15b if typed => s.search(cx, false),
            ScreenId::S15c => s.forecast_ask(cx, false),
            _ => {}
        }
        s
    }

    /// The focused row of S15a.
    pub fn focus(&self) -> usize {
        self.focus
    }

    /// S15b's results.
    pub fn places(&self) -> &[Place] {
        &self.places
    }

    /// S15b: the results have the focus (not the keyboard).
    pub fn in_results(&self) -> bool {
        self.in_results
    }

    /// S15c's forecast, once it came.
    pub fn forecast(&self) -> Option<&Full> {
        self.full.as_ref()
    }

    /// S15c has nothing to show and the last ask failed.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// The second line of S15a's first row: the saved city, or what the
    /// row does.
    pub fn ip_subtitle(&self, cx: &Cx) -> String {
        if self.pending.is_some() {
            return cx.t("player.weather.locating");
        }
        match &cx.weather.location {
            Some(l) => l.city.clone(),
            None => cx.t("player.weather.ip_sub"),
        }
    }

    fn jobs(&mut self) -> &Jobs<Job> {
        self.jobs.get_or_insert_with(Jobs::new)
    }

    /// Drops what is in flight and queues `work`; its key is the one
    /// [`WeatherScreen::poll`] waits for.
    fn run(&mut self, work: impl FnOnce(&AtomicBool) -> Job + Send + 'static) {
        self.jobs().cancel_all();
        self.seq += 1;
        let key = self.seq;
        let token = self.jobs().token();
        let queued = self.jobs().spawn(key, move || work(&token));
        self.pending = queued.then_some(key);
        self.dirty = true;
    }

    fn locate(&mut self, cx: &mut Cx) {
        if self.pending.is_some() {
            return;
        }
        let net = Arc::clone(&cx.net);
        self.run(move |cancel| Job::Located(weather::locate_by_ip(&net, cancel)));
        if self.pending.is_some() {
            cx.say(cx.t("player.weather.locating"));
        }
    }

    fn search(&mut self, cx: &Cx, grab: bool) {
        let query = self.kb.text().trim().to_owned();
        if query.is_empty() {
            return;
        }
        let net = Arc::clone(&cx.net);
        let lang = cx.i18n.language().to_owned();
        self.run(move |cancel| Job::Found {
            grab,
            result: weather::search(&net, &query, &lang, cancel),
        });
    }

    fn forecast_ask(&mut self, cx: &Cx, refresh: bool) {
        let Some(place) = self.place.clone() else {
            return;
        };
        let net = Arc::clone(&cx.net);
        self.run(move |cancel| Job::Forecast(weather::full_kept(&net, &place, refresh, cancel)));
    }

    // ---- input ----

    fn input_setup(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::Up => self.focus = 0,
            Button::Down => self.focus = 1,
            Button::A if self.focus == 0 => self.locate(cx),
            Button::A => return Nav::Replace(ScreenId::S15b),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn input_search(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::B if self.in_results => {
                self.in_results = false;
                return Nav::Stay;
            }
            Button::B => return Nav::Replace(ScreenId::S15a),
            Button::R => {
                self.kb = Keyboard::new(Mode::Search, String::new());
                return Nav::Stay;
            }
            Button::X => {
                self.kb.handle(Button::Y);
                return Nav::Stay;
            }
            _ => {}
        }
        if self.in_results {
            let (len, cols) = (self.places.len(), self.cols.max(1));
            match b {
                Button::Up if self.scroll.focus >= cols => self.scroll.focus -= cols,
                Button::Down => {
                    if self.scroll.focus + cols < len {
                        self.scroll.focus += cols;
                    } else if (self.scroll.focus / cols + 1) * cols < len {
                        self.scroll.focus = len - 1;
                    } else {
                        self.in_results = false;
                    }
                }
                Button::Left if !self.scroll.focus.is_multiple_of(cols) => self.scroll.focus -= 1,
                Button::Right
                    if self.scroll.focus % cols + 1 < cols && self.scroll.focus + 1 < len =>
                {
                    self.scroll.focus += 1
                }
                Button::A => return self.pick(cx),
                Button::Start => self.search(cx, true),
                _ => {}
            }
            return Nav::Stay;
        }
        if b == Button::Up && self.kb.selected().0 == 0 && !self.places.is_empty() {
            self.in_results = true;
            self.scroll.clamp(self.places.len());
            return Nav::Stay;
        }
        // The submit key (or START) with words typed searches them.
        if self.kb.handle(b).is_some() {
            self.search(cx, true);
        }
        Nav::Stay
    }

    /// A on a result: the place is the saved one, chosen by hand.
    fn pick(&mut self, cx: &mut Cx) -> Nav {
        let Some(place) = self.places.get(self.scroll.focus) else {
            return Nav::Stay;
        };
        let Some(loc) = place.location() else {
            return Nav::Stay;
        };
        let text = cx
            .i18n
            .format("player.weather.located", &[("city", &loc.city)]);
        cx.weather.location = Some(loc);
        cx.save_weather();
        cx.say(text);
        Nav::Replace(ScreenId::S15c)
    }

    fn input_forecast(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::A | Button::X => self.forecast_ask(cx, true),
            Button::Y => return Nav::Replace(ScreenId::S15a),
            Button::Select => return crate::screens::open(ScreenId::S10f),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    // ---- drawing ----

    fn draw_setup(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.crumb.home")),
            &cx.t("player.options.weather"),
        )?;
        chrome::footer_with(f, cx, SETUP_HINTS, false)?;
        let h1 = Style {
            face: Face::Bold,
            size: tpx(cx, 22.),
            color: cx.theme.text,
            tracking: (-0.02 * f32::from(tpx(cx, 22.)) * 64.).round() as i16,
        };
        let h2 = Style {
            face: Face::Semibold,
            size: tpx(cx, 18.),
            color: cx.theme.text,
            tracking: (-0.01 * f32::from(tpx(cx, 18.)) * 64.).round() as i16,
        };
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let (tile, gap, pad) = (m.px(44.), m.px(12.), m.px(14.));
        let text_h = lh(h2.size) + m.px(2.) + lh(sub.size);
        let card_h = tile.max(text_h) + 2 * pad;
        let title_h = (f32::from(h1.size) * 1.15).round() as i32;
        let block = title_h + 2 * card_h + 2 * gap;
        let (top, bottom) = (m.top_h, m.h as i32 - m.foot_h);
        let width = (m.w as i32 - 2 * m.pad).min(m.px(480.));
        let left = (m.w as i32 - width) / 2;
        let mut y = top + ((bottom - top) - block).max(0) / 2;
        ui::line_centered(
            f,
            &cx.t("player.weather.ask_where"),
            h1,
            left,
            y + (title_h - line_h(h1.size) as i32) / 2,
            width,
        )?;
        y += title_h + gap;
        let cards = [
            (
                icons::LOCATE_FIXED,
                Rgba {
                    r: 0x0A,
                    g: 0x84,
                    b: 0xFF,
                    a: 0xFF,
                },
                cx.t("player.weather.ip_row"),
                self.ip_subtitle(cx),
            ),
            (
                icons::SEARCH,
                Rgba {
                    r: 0x5E,
                    g: 0x5C,
                    b: 0xE6,
                    a: 0xFF,
                },
                cx.t("player.opt.weather_search"),
                cx.t("player.weather.search_sub"),
            ),
        ];
        for (n, (svg, color, title, line)) in cards.iter().enumerate() {
            let rect = Rect::new(left, y, width as u32, card_h as u32);
            let radius = m.px(20.) as f32;
            f.panel(rect, radius, chrome::glass(cx))?;
            if self.focus == n {
                ui::ring(f, cx, rect, radius, 2.)?;
            }
            let box_ = Rect::new(
                rect.x() + m.px(16.),
                rect.y() + (card_h - tile) / 2,
                tile as u32,
                tile as u32,
            );
            f.fill(box_, m.px(12.) as f32, *color)?;
            let c = box_.center();
            ui::icon(
                f,
                Icon::Svg(svg),
                ui::square(c.x(), c.y(), m.px(22.)),
                white(0xFF),
            )?;
            let tx = box_.right() + m.px(14.);
            let w = rect.right() - m.px(16.) - tx;
            let ty = rect.y() + (card_h - text_h) / 2;
            put(f, title, h2, (tx, ty, w))?;
            put(f, line, sub, (tx, ty + lh(h2.size) + m.px(2.), w))?;
            y += card_h + gap;
        }
        ui::toast(f, cx)
    }

    fn draw_search(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        self.cols = if m.class == Class::Square { 1 } else { 2 };
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.options.weather")),
            &cx.t("player.opt.weather_search"),
        )?;
        chrome::footer_with(
            f,
            cx,
            if self.in_results {
                PICK_HINTS
            } else {
                SEARCH_HINTS
            },
            false,
        )?;
        let bottom = m.h as i32 - m.foot_h;
        let width = m.w as i32 - 2 * m.pad;
        let field_bottom = search::field(f, cx, self.kb.text(), m.top_h)?;
        let kb_top = search::keyboard(f, cx, &self.kb, bottom, &cx.t("player.hint.search"))?;
        let (res_top, res_bottom) = (field_bottom + m.px(8.), kb_top - m.px(8.));
        if self.places.is_empty() {
            let key = if self.pending.is_some() {
                "player.weather.searching"
            } else if self.search_failed {
                "player.weather.search_failed"
            } else if self.searched {
                "player.weather.search_none"
            } else {
                "player.weather.search_hint"
            };
            let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            let h = line_h(st.size) as i32;
            ui::line_centered(
                f,
                &cx.t(key),
                st,
                m.pad,
                (res_top + res_bottom - h) / 2,
                width,
            )?;
            return ui::toast(f, cx);
        }
        let cols = self.cols;
        let (gap_y, gap_x) = (m.px(6.), m.px(10.));
        let cell_w = (width - gap_x * (cols as i32 - 1)) / cols as i32;
        let pitch = m.row2_h + gap_y;
        let lines = (((res_bottom - res_top + gap_y) / pitch).max(1)) as usize;
        let first = self.scroll.view(self.places.len(), cols, lines) * cols;
        let last = self.places.len().min(first + lines * cols);
        for (n, place) in self.places[first..last].iter().enumerate() {
            let col = (n % cols) as i32;
            let line = (n / cols) as i32;
            let sub = place.line();
            let mut row = Row::new(&place.name);
            row.sub = (!sub.is_empty()).then_some(sub.as_str());
            row.lead = Lead::Glyph(Icon::Svg(icons::MAP_PIN));
            row.fill = Some(white(0x0D));
            row.focus = self.in_results && first + n == self.scroll.focus;
            let rect = Rect::new(
                m.pad + col * (cell_w + gap_x),
                res_top + line * pitch,
                cell_w as u32,
                m.row2_h as u32,
            );
            ui::row(f, cx, rect, &row)?;
        }
        ui::toast(f, cx)
    }

    fn draw_forecast(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let city = self.place.as_ref().map_or("", |p| p.city.as_str());
        chrome::top_bar(f, cx, Some(&cx.t("player.crumb.home")), city)?;
        chrome::footer_with(f, cx, FORECAST_HINTS, false)?;
        let (top, bottom) = (m.top_h, m.h as i32 - m.foot_h);
        let Some(full) = &self.full else {
            let (title, hint) = if self.failed {
                (
                    "player.home.weather_failed",
                    Some("player.weather.failed_hint"),
                )
            } else {
                ("player.home.weather_loading", None)
            };
            let hint = hint.map(|k| cx.t(k));
            ui::empty(f, cx, (top, bottom), &cx.t(title), hint.as_deref())?;
            return ui::toast(f, cx);
        };
        let square = m.class == Class::Square;
        let width = m.w as i32 - 2 * m.pad;
        let gap = m.px(14.);
        let (hero_w, rest_x) = if square {
            (width, m.pad)
        } else {
            let w = m.px(248.);
            (w, m.pad + w + gap)
        };
        let hero_bottom = self.draw_hero(f, cx, full, (m.pad, top, hero_w))?;
        let (rx, ry, rw) = if square {
            (rest_x, hero_bottom + gap, width)
        } else {
            (rest_x, top, m.w as i32 - m.pad - rest_x)
        };
        let hours_bottom = self.draw_hours(f, cx, &full.hours, (rx, ry, rw))?;
        self.draw_days(
            f,
            cx,
            full,
            Rect::new(
                rx,
                hours_bottom + m.px(10.),
                rw as u32,
                (bottom - hours_bottom - m.px(10.)).max(1) as u32,
            ),
        )?;
        ui::toast(f, cx)
    }

    /// The big temperature, the sky, the feels-like line and the six
    /// metrics; the bottom.
    fn draw_hero(
        &self,
        f: &mut Frame,
        cx: &Cx,
        full: &Full,
        (x, top, width): (i32, i32, i32),
    ) -> Result<i32, String> {
        let m = cx.m;
        let (svg, ink) = sky_icon(full.now.code);
        let big_h = (f32::from(tpx(cx, 60.)) * 1.2).round() as i32;
        let icon = m.px(52.);
        ui::icon(
            f,
            Icon::Svg(svg),
            Rect::new(x, top + (big_h - icon) / 2, icon as u32, icon as u32),
            ink,
        )?;
        let tp = Style {
            face: Face::Bold,
            size: tpx(cx, 60.),
            color: cx.theme.text,
            tracking: (-0.04 * f32::from(tpx(cx, 60.)) * 64.).round() as i16,
        };
        let temp = format!("{}°", full.now.temp_c);
        let tx = x + icon + m.px(12.);
        ui::line(
            f,
            &temp,
            tp,
            tx,
            top + (big_h - line_h(tp.size) as i32) / 2,
            x + width - tx,
        )?;
        let h2 = Style {
            face: Face::Semibold,
            size: tpx(cx, 18.),
            color: cx.theme.text,
            tracking: (-0.01 * f32::from(tpx(cx, 18.)) * 64.).round() as i16,
        };
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let mut y = top + big_h + m.px(2.);
        put(
            f,
            &cx.t(weather::condition_key(full.now.code)),
            h2,
            (x, y, width),
        )?;
        y += lh(h2.size);
        y += m.px(2.);
        let feels = cx.i18n.format(
            "player.weather.feels_line",
            &[
                ("feels", &full.feels_c.to_string()),
                ("hi", &full.now.hi.to_string()),
                ("lo", &full.now.lo.to_string()),
            ],
        );
        put(f, &feels, sub, (x, y, width))?;
        y += lh(sub.size);
        y += m.px(8.);
        let band = cx.t(weather::uv_key(full.uv));
        let tiles = [
            (
                icons::DROPLETS,
                "player.weather.humidity",
                format!("{}%", full.humidity),
            ),
            (
                icons::WIND,
                "player.weather.wind",
                cx.i18n.format(
                    "player.weather.wind_value",
                    &[("n", &full.wind_kmh.to_string())],
                ),
            ),
            (
                icons::GAUGE,
                "player.weather.pressure",
                cx.i18n.format(
                    "player.weather.pressure_value",
                    &[("n", &full.pressure_hpa.to_string())],
                ),
            ),
            (
                icons::SUN,
                "player.weather.uv",
                cx.i18n.format(
                    "player.weather.uv_value",
                    &[
                        ("uv", &(full.uv.round() as u32).to_string()),
                        ("band", &band),
                    ],
                ),
            ),
            (
                icons::SUNRISE,
                "player.weather.sunrise",
                format!("{}:{:02}", full.sunrise.0, full.sunrise.1),
            ),
            (
                icons::SUNSET,
                "player.weather.sunset",
                format!("{}:{:02}", full.sunset.0, full.sunset.1),
            ),
        ];
        let cols: i32 = if m.class == Class::Square { 3 } else { 2 };
        let gap = m.px(8.);
        let cell_w = (width - gap * (cols - 1)) / cols;
        let key = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let val = style(Face::Semibold, tpx(cx, 17.), cx.theme.text);
        let pad_x = m.px(10.);
        // The tile in reference px: 7 over the key line (17.5), 1 apart
        // from the value (21.25), 7 under it: 53.75, scaled as a whole.
        let cell_h = (53.75 * m.scale + 0.75).round() as i32;
        let (key_y, val_y) = (sc(m.scale, 7.), sc(m.scale, 25.5));
        for (n, (svg, label, value)) in tiles.iter().enumerate() {
            let (col, row) = (n as i32 % cols, n as i32 / cols);
            let rect = Rect::new(
                x + col * (cell_w + gap),
                y + row * (cell_h + gap),
                cell_w as u32,
                cell_h as u32,
            );
            f.panel(rect, m.px(14.) as f32, chrome::glass(cx))?;
            let ix = rect.x() + pad_x;
            let ic = m.px(14.);
            ui::icon(
                f,
                Icon::Svg(svg),
                Rect::new(
                    ix,
                    rect.y() + key_y + (lh(key.size) - ic) / 2,
                    ic as u32,
                    ic as u32,
                ),
                cx.theme.text_secondary,
            )?;
            let kx = ix + ic + m.px(5.);
            let room = rect.right() - pad_x - kx;
            put(f, &cx.t(label), key, (kx, rect.y() + key_y, room))?;
            put(
                f,
                value,
                val,
                (ix, rect.y() + val_y, rect.right() - pad_x - ix),
            )?;
        }
        let rows = (tiles.len() as i32 + cols - 1) / cols;
        Ok(y + rows * cell_h + (rows - 1) * gap)
    }

    /// The six hours (`.hrs`) in a glass panel; its bottom.
    fn draw_hours(
        &self,
        f: &mut Frame,
        cx: &Cx,
        hours: &[Hour; 6],
        (x, top, width): (i32, i32, i32),
    ) -> Result<i32, String> {
        let m = cx.m;
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let temp = style(Face::Semibold, m.hint_px, cx.theme.text);
        let pad_x = m.px(12.);
        let ic = m.px(20.);
        // In reference px: 10, the label (17.5), 4, the icon (20), 4, the
        // temperature (18.75), 10: 84.25, scaled as a whole.
        let height = sc(m.scale, 84.25);
        let (label_y, icon_y, temp_y) = (sc(m.scale, 10.), sc(m.scale, 31.5), sc(m.scale, 55.5));
        let rect = Rect::new(x, top, width as u32, height as u32);
        f.panel(rect, m.r_card, chrome::glass(cx))?;
        let cells: Vec<(String, String, i32)> = hours
            .iter()
            .enumerate()
            .map(|(n, h)| {
                let label = if n == 0 {
                    cx.t("player.weather.now")
                } else {
                    cx.i18n
                        .format("player.home.hour", &[("hour", &h.hour.to_string())])
                };
                let t = format!("{}°", h.temp_c);
                let w = (f.measure(&label, small).max(f.measure(&t, temp)) as i32).max(ic) + 1;
                (label, t, w)
            })
            .collect();
        let inner = width - 2 * pad_x;
        let used: i32 = cells.iter().map(|c| c.2).sum();
        let space = (inner - used).max(0) as f32 / (cells.len() - 1) as f32;
        let mut acc = 0.0f32;
        for (n, (label, t, w)) in cells.iter().enumerate() {
            let left = x + pad_x + (acc + space * n as f32).round() as i32;
            acc += *w as f32;
            let mid = left + w / 2;
            put_centered(f, label, small, (left, top + label_y, *w))?;
            let (svg, ink) = sky_icon(hours[n].code);
            ui::icon(
                f,
                Icon::Svg(svg),
                Rect::new(mid - ic / 2, top + icon_y, ic as u32, ic as u32),
                ink,
            )?;
            put_centered(f, t, temp, (left, top + temp_y, *w))?;
        }
        Ok(rect.bottom())
    }

    /// The five days (`.days`): the name, the sky, the low, the range bar
    /// on the week's scale and the high. The first row has the ring, as
    /// the mock-up shows (A refreshes: there is nothing to pick).
    fn draw_days(&self, f: &mut Frame, cx: &Cx, full: &Full, rect: Rect) -> Result<(), String> {
        let m = cx.m;
        f.panel(rect, m.r_card, chrome::glass(cx))?;
        let pad = m.px(6.);
        let row_h = m.px(36.);
        let lo = full.days.iter().map(|d| d.lo).min().unwrap_or(0) - 1;
        let hi = full.days.iter().map(|d| d.hi).max().unwrap_or(0) + 1;
        let span = f32::from((hi - lo).max(1));
        let title = style(Face::Regular, m.body_px, cx.theme.text);
        let bold = style(Face::Semibold, m.body_px, cx.theme.text);
        let low_st = style(Face::Regular, m.body_px, cx.theme.text_secondary);
        let high_st = style(Face::Regular, m.body_px, cx.theme.text);
        let (bar_w, bar_h) = (m.px(90.), m.px(5.));
        let gap = m.px(10.);
        let lows: Vec<String> = full.days.iter().map(|d| format!("{}°", d.lo)).collect();
        let highs: Vec<String> = full.days.iter().map(|d| format!("{}°", d.hi)).collect();
        let lw = lows
            .iter()
            .map(|s| f.measure(s, low_st) as i32)
            .max()
            .unwrap_or(0)
            + 1;
        let hw = highs
            .iter()
            .map(|s| f.measure(s, high_st) as i32)
            .max()
            .unwrap_or(0)
            + 1;
        let mut y = rect.y() + pad;
        for (n, day) in full.days.iter().enumerate() {
            if y + row_h > rect.bottom() - pad {
                break;
            }
            let row = Rect::new(
                rect.x() + pad,
                y,
                (rect.width() as i32 - 2 * pad) as u32,
                row_h as u32,
            );
            let focus = n == 0;
            if focus {
                f.fill(row, m.r_item, white(ui::FOCUS_FILL))?;
                ui::ring(f, cx, row, m.r_item, 2.)?;
            }
            let mid = row.y() + row_h / 2;
            let mut x = row.x() + m.px(12.);
            let ic = m.px(18.);
            let (svg, ink) = sky_icon(day.code);
            ui::icon(
                f,
                Icon::Svg(svg),
                Rect::new(x, mid - ic / 2, ic as u32, ic as u32),
                ink,
            )?;
            x += ic + gap;
            let name = if n == 0 {
                cx.t("player.weather.today")
            } else {
                cx.t(&format!("player.weather.wd_{}", day.weekday % 7))
            };
            let st = if focus { bold } else { title };
            ui::line(
                f,
                &name,
                st,
                x,
                mid - line_h(st.size) as i32 / 2,
                row.right() - x,
            )?;
            // From the right: the high, the bar, the low.
            let mut right = row.right() - m.px(12.);
            right -= hw;
            ui::line(
                f,
                &highs[n],
                high_st,
                right,
                mid - line_h(high_st.size) as i32 / 2,
                hw,
            )?;
            right -= gap + bar_w;
            let track = Rect::new(right, mid - bar_h / 2, bar_w as u32, bar_h as u32);
            f.fill(track, bar_h as f32 / 2., white(0x24))?;
            let a = ((f32::from(day.lo - lo) / span) * bar_w as f32).round() as i32;
            let b = ((f32::from(day.hi - lo) / span) * bar_w as f32).round() as i32;
            range_bar(
                f,
                Rect::new(
                    right + a,
                    track.y(),
                    (b - a).max(bar_h) as u32,
                    bar_h as u32,
                ),
            )?;
            right -= gap + lw;
            ui::line(
                f,
                &lows[n],
                low_st,
                right,
                mid - line_h(low_st.size) as i32 / 2,
                lw,
            )?;
            y += row_h + m.row_gap;
        }
        Ok(())
    }
}

/// `reference` px of the 640x480 mock-ups at `scale`.
fn sc(scale: f32, reference: f32) -> i32 {
    (reference * scale).round() as i32
}

/// A text line of `size` px with the mock-ups' default line-height (1.25;
/// `.ell` adds its own 1.32, `chrome::line_h`).
fn lh(size: u16) -> i32 {
    (f32::from(size) * 1.25).round() as i32
}

/// `s` in a line box of [`lh`] at `(x, y, width)`: the glyphs sit where
/// the mock-up's browser puts them (`ui::line` centres in the taller
/// ellipsis line).
fn put(f: &mut Frame, s: &str, st: Style, (x, y, width): (i32, i32, i32)) -> Result<(), String> {
    let off = (lh(st.size) - line_h(st.size) as i32) / 2;
    ui::line(f, s, st, x, y + off, width).map(|_| ())
}

/// [`put`], centred in `width`.
fn put_centered(
    f: &mut Frame,
    s: &str,
    st: Style,
    (x, y, width): (i32, i32, i32),
) -> Result<(), String> {
    let off = (lh(st.size) - line_h(st.size) as i32) / 2;
    ui::line_centered(f, s, st, x, y + off, width).map(|_| ())
}

/// The week's range (`.rng i`): #64D2FF to #FFD60A to #FF9F0A along the
/// bar, rounded ends. `shaded` has two stops and one corner radius: two
/// straight gradient halves between two round caps.
fn range_bar(f: &mut Frame, bar: Rect) -> Result<(), String> {
    let rgb = |r: u8, g: u8, b: u8| Rgba { r, g, b, a: 255 };
    let (cyan, yellow, orange) = (
        rgb(0x64, 0xD2, 0xFF),
        rgb(0xFF, 0xD6, 0x0A),
        rgb(0xFF, 0x9F, 0x0A),
    );
    let mix = |a: Rgba, b: Rgba, t: f32| {
        let c = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
        rgb(c(a.r, b.r), c(a.g, b.g), c(a.b, b.b))
    };
    let at = |t: f32| {
        if t < 0.5 {
            mix(cyan, yellow, t * 2.)
        } else {
            mix(yellow, orange, (t - 0.5) * 2.)
        }
    };
    let (w, h) = (bar.width() as i32, bar.height() as i32);
    let r = h / 2;
    if w < 4 * r {
        return f.fill(bar, h as f32 / 2., at(0.5));
    }
    let t = r as f32 / w as f32;
    let (x0, x1, xm) = (bar.x(), bar.right(), bar.x() + w / 2);
    let cap = |f: &mut Frame, x: i32, color: Rgba| {
        f.fill(
            Rect::new(x, bar.y(), (2 * r) as u32, h as u32),
            h as f32 / 2.,
            color,
        )
    };
    cap(f, x0, at(t))?;
    cap(f, x1 - 2 * r, at(1. - t))?;
    let half = |f: &mut Frame, (from, to): (i32, i32), (a, b): (Rgba, Rgba)| {
        f.shapes.shaded(
            f.canvas,
            Rect::new(from, bar.y(), (to - from) as u32, h as u32),
            0.,
            &Gradient {
                from: a,
                to: b,
                angle: 0.,
            },
            None,
        )
    };
    half(f, (x0 + r, xm), (at(t), yellow))?;
    half(f, (xm, x1 - r), (yellow, at(1. - t)))
}

impl Screen for WeatherScreen {
    fn id(&self) -> ScreenId {
        self.id
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match self.id {
            ScreenId::S15a => self.input_setup(b, cx),
            ScreenId::S15b => self.input_search(b, cx),
            _ => self.input_forecast(b, cx),
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let done = match self.id {
            ScreenId::S15a => self.draw_setup(f, cx),
            ScreenId::S15b => self.draw_search(f, cx),
            _ => self.draw_forecast(f, cx),
        };
        self.dirty = false;
        done
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match self.id {
            ScreenId::S15a => SETUP_HINTS,
            ScreenId::S15b if self.in_results => PICK_HINTS,
            ScreenId::S15b => SEARCH_HINTS,
            _ => FORECAST_HINTS,
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.pending.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        self.pending.map(|_| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let done = self.jobs.as_ref().map(Jobs::poll).unwrap_or_default();
        for (key, job) in done {
            if self.pending != Some(key) {
                continue;
            }
            self.pending = None;
            self.dirty = true;
            match job {
                Job::Located(Ok(place)) => {
                    let text = cx
                        .i18n
                        .format("player.weather.located", &[("city", &place.city)]);
                    cx.weather.location = Some(place);
                    cx.save_weather();
                    cx.say(text);
                    return Nav::Replace(ScreenId::S15c);
                }
                Job::Located(Err(e)) => {
                    log::info!("Archer Player: IP location: {e}");
                    cx.say(cx.t("player.weather.locate_failed"));
                }
                Job::Found { grab, result } => {
                    self.scroll = Scroll::default();
                    match result {
                        Ok(list) => {
                            self.searched = true;
                            self.search_failed = false;
                            self.in_results = grab && !list.is_empty();
                            self.places = list;
                        }
                        Err(e) => {
                            log::info!("Archer Player: city search: {e}");
                            self.search_failed = true;
                            self.in_results = false;
                            self.places.clear();
                        }
                    }
                }
                Job::Forecast(Ok((full, stale))) => {
                    self.failed = false;
                    if let Some(place) = cx
                        .weather
                        .location
                        .clone()
                        .filter(|p| self.place.as_ref() == Some(p))
                    {
                        cx.forecast = Some(Forecast {
                            place,
                            now: full.now.clone(),
                        });
                    }
                    self.full = Some(full);
                    if stale {
                        cx.say(cx.t("player.weather.offline"));
                    }
                }
                Job::Forecast(Err(e)) => {
                    log::info!("Archer Player: forecast: {e}");
                    if self.full.is_some() {
                        cx.say(cx.t("player.home.weather_failed"));
                    } else {
                        self.failed = true;
                    }
                }
            }
        }
        Nav::Stay
    }
}
