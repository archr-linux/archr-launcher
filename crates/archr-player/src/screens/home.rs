//! The home (S06a, S06b; `onboarding.js`, KPlayer's `draw_home`): the
//! greeting that follows the weather (F115), what plays now, the six cards
//! (F009) and the weather card, the weather card on top and the player at
//! the bottom when `preferences.json` says so (F154).
//!
//! The cards' subtitles come from real data: the library's counts, the
//! first favourite station, the number of smart devices the daemon last
//! listed. A card whose screen is not registered says "Em breve" (Rádio
//! Online and IPTV open after their transparency notice, S03a/S03b, asked
//! once per its text). The
//! forecast of the saved place is fetched on a worker ([`Jobs`]) and kept
//! in [`Cx::forecast`] for the other screens.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::{Class, Metrics};
use crate::library::MediaKind;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::Jobs;
use crate::screens::notices::{self, Notice};
use crate::screens::ui::{self, Icon};
use crate::screens::{self, icons};
use crate::weather::{self, Forecast, Location, Now, FORECAST_TTL};
use archr_player_proto::Kind;
use archr_ui::kit::{Face, Rgba, Style};
use sdl2::rect::Rect;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// `controls.js`, `home` (the footer shows the mock-up's four).
pub const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::X, "player.hint.weather"),
    (Hint::Y, "player.hint.options"),
    (Hint::L1R1, "player.hint.to_player"),
];

/// A failed forecast is asked again after this long (the home only, while
/// it is on top; the fetch layer serves a stale copy meanwhile).
const RETRY: Duration = Duration::from_secs(60);
/// How often the home looks for the forecast while it is being fetched.
const POLL_EVERY: Duration = Duration::from_millis(100);

/// The cards, in the mock-up's order (F009, KPlayer's six).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Card {
    Library,
    Files,
    Radio,
    Iptv,
    NewsScores,
    SmartHome,
}

/// s06a's order: left to right, top to bottom (2x3 on square screens).
pub const CARDS: [Card; 6] = [
    Card::Library,
    Card::Files,
    Card::Radio,
    Card::Iptv,
    Card::NewsScores,
    Card::SmartHome,
];

impl Card {
    pub(crate) fn title_key(self) -> &'static str {
        match self {
            Card::Library => "player.home.library",
            Card::Files => "player.home.files",
            Card::Radio => "player.home.radio",
            Card::Iptv => "player.home.iptv",
            Card::NewsScores => "player.home.news",
            Card::SmartHome => "player.home.smart",
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Card::Library => icons::MUSIC,
            Card::Files => icons::FOLDER,
            Card::Radio => icons::RADIO,
            Card::Iptv => icons::TV,
            Card::NewsScores => icons::NEWSPAPER,
            Card::SmartHome => icons::HOUSE,
        }
    }

    /// The icon's tile (`CARDS` of `onboarding.js`).
    pub(crate) fn tint(self) -> Rgba {
        let (r, g, b) = match self {
            Card::Library => (0xFF, 0x37, 0x5F),
            Card::Files => (0x30, 0xB0, 0xC7),
            Card::Radio => (0xFF, 0x9F, 0x0A),
            Card::Iptv => (0x0A, 0x84, 0xFF),
            Card::NewsScores => (0x30, 0xD1, 0x58),
            Card::SmartHome => (0xBF, 0x5A, 0xF2),
        };
        Rgba { r, g, b, a: 255 }
    }
}

/// The screen a card opens. Casa Smart's is the devices (S18a); the home
/// goes to the Smart Life user code (S18c) instead when the daemon has
/// said there is no account ([`screens::smart::entry`]). Files' is the
/// player's own (S16a); the home opens Arquivos (S40a) instead when it is
/// installed and on ([`files_target`]).
pub fn card_target(card: Card) -> Option<ScreenId> {
    match card {
        Card::Library => Some(ScreenId::S07a),
        Card::Radio => Some(ScreenId::S11a),
        Card::Iptv => Some(ScreenId::S12a),
        Card::NewsScores => Some(ScreenId::S13a),
        Card::Files => Some(ScreenId::S16a),
        Card::SmartHome => Some(ScreenId::S18a),
    }
}

/// The Files card's screen: Arquivos' panes (S40a) when it is installed
/// and switched on ([`crate::arquivos::installed`], a stat and a small
/// read: asked when the card is chosen, never while drawing), else the
/// player's own files (S16a).
pub fn files_target(cx: &Cx) -> ScreenId {
    if crate::arquivos::installed(cx) {
        ScreenId::S40a
    } else {
        ScreenId::S16a
    }
}

/// What has the focus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    Card(Card),
    Weather,
}

/// The day and hour the greeting speaks of (local time).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moment {
    /// 0 Sunday ... 6 Saturday.
    pub weekday: u8,
    pub day: u8,
    /// 1-12.
    pub month: u8,
    pub hour: u8,
    pub minute: u8,
}

impl Moment {
    /// The mock-ups' Monday, 8 December 2026, 14:32.
    pub const MOCKUPS: Moment = Moment {
        weekday: 1,
        day: 8,
        month: 12,
        hour: 14,
        minute: 32,
    };

    pub fn now() -> Option<Moment> {
        let unix = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?
            .as_secs();
        let tm = archr_ui::status::local_time(unix)?;
        Some(Moment {
            weekday: tm.tm_wday.clamp(0, 6) as u8,
            day: tm.tm_mday.clamp(1, 31) as u8,
            month: (tm.tm_mon.clamp(0, 11) + 1) as u8,
            hour: tm.tm_hour.clamp(0, 23) as u8,
            minute: tm.tm_min.clamp(0, 59) as u8,
        })
    }
}

/// 0 morning (5-11 h), 1 afternoon (12-17 h), 2 night.
fn period(hour: u8) -> usize {
    match hour {
        5..=11 => 0,
        12..=17 => 1,
        _ => 2,
    }
}

/// "Bom dia", "Boa tarde", "Boa noite".
pub fn hello_key(hour: u8) -> &'static str {
    [
        "player.home.hello_morning",
        "player.home.hello_afternoon",
        "player.home.hello_night",
    ][period(hour)]
}

/// The greeting's line under "Boa tarde" (F115): KPlayer's nine groups
/// (`weather_home_hero_copy`), in its order: storm, rain (drizzle and
/// showers too), snow, fog, cold (16 °C or less), hot (30 °C or more),
/// clear (clear by day, KPlayer's starry night by night), cloudy (the
/// rest), each for the morning, the afternoon and the night; and its
/// plain copy when there is no weather.
pub fn greeting_key(now: Option<&Now>, hour: u8) -> &'static str {
    const GREET: [[&str; 3]; 8] = [
        [
            "player.home.greet_storm_morning",
            "player.home.greet_storm_afternoon",
            "player.home.greet_storm_night",
        ],
        [
            "player.home.greet_rain_morning",
            "player.home.greet_rain_afternoon",
            "player.home.greet_rain_night",
        ],
        [
            "player.home.greet_snow_morning",
            "player.home.greet_snow_afternoon",
            "player.home.greet_snow_night",
        ],
        [
            "player.home.greet_fog_morning",
            "player.home.greet_fog_afternoon",
            "player.home.greet_fog_night",
        ],
        [
            "player.home.greet_cold_morning",
            "player.home.greet_cold_afternoon",
            "player.home.greet_cold_night",
        ],
        [
            "player.home.greet_hot_morning",
            "player.home.greet_hot_afternoon",
            "player.home.greet_hot_night",
        ],
        [
            "player.home.greet_clear_morning",
            "player.home.greet_clear_afternoon",
            "player.home.greet_clear_night",
        ],
        [
            "player.home.greet_cloudy_morning",
            "player.home.greet_cloudy_afternoon",
            "player.home.greet_cloudy_night",
        ],
    ];
    let Some(n) = now else {
        return "player.home.greet_plain";
    };
    let group = match n.code {
        95..=99 => 0,
        51..=67 | 80..=82 => 1,
        71..=77 | 85 | 86 => 2,
        45 | 48 => 3,
        _ if n.temp_c <= 16 => 4,
        _ if n.temp_c >= 30 => 5,
        0 | 1 => 6,
        _ => 7,
    };
    GREET[group][period(hour)]
}

/// A WMO code's icon and its colour (the mock-up's cloud-sun is #FFD60A).
pub(crate) fn sky_icon(code: u8) -> (&'static str, Rgba) {
    let rgb = |r, g, b| Rgba { r, g, b, a: 255 };
    match code {
        0 => (icons::SUN, rgb(0xFF, 0xD6, 0x0A)),
        1 | 2 => (icons::CLOUD_SUN, rgb(0xFF, 0xD6, 0x0A)),
        45 | 48 => (icons::CLOUD_FOG, rgb(0xC7, 0xC7, 0xCC)),
        51..=57 => (icons::CLOUD_DRIZZLE, rgb(0x64, 0xD2, 0xFF)),
        61..=67 | 80..=82 => (icons::CLOUD_RAIN, rgb(0x64, 0xD2, 0xFF)),
        71..=77 | 85 | 86 => (icons::CLOUD_SNOW, rgb(0xE5, 0xF4, 0xFF)),
        95..=99 => (icons::CLOUD_LIGHTNING, rgb(0xFF, 0xD6, 0x0A)),
        _ => (icons::CLOUD, rgb(0xC7, 0xC7, 0xCC)),
    }
}

/// A text size: `reference` px of the mock-ups at this scale, never
/// rounded below (build.js checks 14 * scale).
fn tpx(m: &Metrics, reference: f32) -> u16 {
    ((reference * m.scale - 0.01).ceil() as u16).max(1)
}

/// Tracking in 1/64 px from em (the mock-ups' `letter-spacing`).
fn tracking(em: f32, size: u16) -> i16 {
    (em * f32::from(size) * 64.).round() as i16
}

/// The forecast the home shows: only the saved place's.
pub(crate) fn forecast_for(cx: &Cx) -> Option<&Now> {
    let place = cx.weather.location.as_ref()?;
    cx.forecast
        .as_ref()
        .filter(|f| f.place == *place)
        .map(|f| &f.now)
}

type ForecastJob = (Location, Result<Now, String>);

/// Where the parts sit, in px.
struct Layout {
    /// The greeting (s06a only).
    greet: Option<Rect>,
    now: Rect,
    weather: Rect,
    cards: [Rect; 6],
    cols: usize,
}

/// The saved place's forecast, fetched on a worker into [`Cx::forecast`]:
/// the home's, and the screensaver's (S17) while it stays on for long.
#[derive(Default)]
pub struct Forecaster {
    jobs: Option<Jobs<ForecastJob>>,
    fetching: bool,
    /// The last forecast asked: for which place, when, and whether it
    /// failed (the card says so).
    asked: Option<(Location, Instant)>,
    failed: bool,
}

impl Forecaster {
    /// Asks for the forecast of the saved place when none is shown, it is
    /// older than [`FORECAST_TTL`] or the place changed; a failed ask
    /// waits [`RETRY`].
    pub fn ask(&mut self, cx: &Cx) {
        if self.fetching {
            return;
        }
        let Some(place) = cx.weather.location.clone() else {
            return;
        };
        let fresh =
            forecast_for(cx).is_some_and(|n| n.at.elapsed().map_or(true, |age| age < FORECAST_TTL));
        if fresh {
            return;
        }
        if let Some((asked, at)) = &self.asked {
            if *asked == place && at.elapsed() < RETRY {
                return;
            }
        }
        let jobs = self.jobs.get_or_insert_with(Jobs::new);
        let net = Arc::clone(&cx.net);
        let cancel = jobs.token();
        let at = place.clone();
        if jobs.spawn(0, move || {
            let now = weather::now(&net, &at, &cancel);
            (at, now)
        }) {
            self.fetching = true;
            self.failed = false;
            self.asked = Some((place, Instant::now()));
        }
    }

    /// Takes the answer into [`Cx::forecast`]; true when one came.
    pub fn poll(&mut self, cx: &mut Cx) -> bool {
        let mut came = false;
        if let Some(jobs) = &self.jobs {
            for (_, (place, result)) in jobs.poll() {
                self.fetching = false;
                came = true;
                match result {
                    Ok(now) => cx.forecast = Some(Forecast { place, now }),
                    Err(e) => {
                        log::info!("Archer Player: forecast: {e}");
                        self.failed = true;
                    }
                }
            }
        }
        came
    }

    /// While fetching: when to look for the answer.
    pub fn wake_at(&self) -> Option<Instant> {
        self.fetching.then(|| Instant::now() + POLL_EVERY)
    }
}

pub struct Home {
    /// `--screen s06b` and its capture: inverted whatever the file says.
    forced: Option<bool>,
    inverted: bool,
    /// 0-5 the cards, [`WEATHER`] the weather card.
    focus: usize,
    /// The column the focus left the grid from (back to it from the
    /// weather card).
    col: usize,
    dirty: bool,
    forecaster: Forecaster,
    /// The saved place the card was drawn for.
    place: Option<Location>,
    /// The library's counts at a generation (tracks, videos).
    counts: Option<(u64, usize, usize)>,
    /// What the now-playing panel last drew (title, subtitle, progress in
    /// thousandths): a daemon change redraws only when it changes this.
    shown: Option<(String, String, Option<u16>, bool)>,
    covers: Vec<PathBuf>,
    /// Drawn under a dialog: no footer (the dialog has its own).
    under: bool,
}

const WEATHER: usize = 6;

impl Home {
    pub fn new(cx: &mut Cx) -> Self {
        Self::open(cx, None)
    }

    /// S06b whatever `preferences.json` says.
    pub fn inverted(cx: &mut Cx) -> Self {
        Self::open(cx, Some(true))
    }

    /// The home drawn under a dialog (the notices, S03): its layout from
    /// `preferences.json`, its first card focused, nothing fetched.
    pub fn under(cx: &Cx) -> Self {
        Home {
            under: true,
            ..Self::make(cx, None)
        }
    }

    fn open(cx: &mut Cx, forced: Option<bool>) -> Self {
        let mut home = Self::make(cx, forced);
        home.ask_forecast(cx);
        home
    }

    fn make(cx: &Cx, forced: Option<bool>) -> Self {
        Home {
            forced,
            inverted: forced.unwrap_or(cx.prefs.home_inverted),
            focus: 0,
            col: 0,
            dirty: true,
            forecaster: Forecaster::default(),
            place: cx.weather.location.clone(),
            counts: None,
            shown: None,
            covers: Vec::new(),
            under: false,
        }
    }

    pub fn focus(&self) -> Focus {
        match CARDS.get(self.focus) {
            Some(card) => Focus::Card(*card),
            None => Focus::Weather,
        }
    }

    /// No forecast is being fetched.
    pub fn idle(&self) -> bool {
        !self.forecaster.fetching
    }

    /// The forecast the weather card shows (the saved place's only).
    pub fn shown_forecast(cx: &Cx) -> Option<&Now> {
        forecast_for(cx)
    }

    fn sync(&mut self, cx: &Cx) {
        let inverted = self.forced.unwrap_or(cx.prefs.home_inverted);
        if inverted != self.inverted {
            self.inverted = inverted;
            self.dirty = true;
        }
    }

    fn ask_forecast(&mut self, cx: &Cx) {
        self.forecaster.ask(cx);
    }

    fn cols(cx: &Cx) -> usize {
        if cx.m.class == Class::Square {
            2
        } else {
            3
        }
    }

    fn step(&mut self, cx: &Cx, b: Button) {
        let cols = Self::cols(cx);
        let rows = CARDS.len() / cols;
        // The weather card is under the grid (s06a) or over it (s06b).
        let toward_weather = if self.inverted {
            Button::Up
        } else {
            Button::Down
        };
        if self.focus == WEATHER {
            let back = if self.inverted {
                Button::Down
            } else {
                Button::Up
            };
            if b == back {
                let row = if self.inverted { 0 } else { rows - 1 };
                self.focus = row * cols + self.col.min(cols - 1);
            }
            return;
        }
        let (row, col) = (self.focus / cols, self.focus % cols);
        let n = CARDS.len();
        match b {
            Button::Left => self.focus = (self.focus + n - 1) % n,
            Button::Right => self.focus = (self.focus + 1) % n,
            Button::Up | Button::Down => {
                let edge = if b == Button::Up { 0 } else { rows - 1 };
                if row == edge {
                    if b == toward_weather {
                        self.col = col;
                        self.focus = WEATHER;
                    }
                } else if b == Button::Up {
                    self.focus -= cols;
                } else {
                    self.focus += cols;
                }
            }
            _ => {}
        }
    }

    fn soon(cx: &mut Cx) -> Nav {
        cx.say(cx.t("player.soon"));
        Nav::Stay
    }

    /// X, or A on the weather card: the forecast (S15c); with no place
    /// saved yet, where to look for one (S15a).
    fn weather(cx: &mut Cx) -> Nav {
        if cx.weather.location.is_none() {
            return Nav::Push(ScreenId::S15a);
        }
        Nav::Push(ScreenId::S15c)
    }

    fn activate(&mut self, cx: &mut Cx) -> Nav {
        let Focus::Card(card) = self.focus() else {
            return Self::weather(cx);
        };
        match (card, card_target(card)) {
            // F004: the transparency notice first, once per its text.
            (Card::Radio, Some(id)) => notices::gate(cx, Notice::Radio, id),
            (Card::Iptv, Some(id)) => notices::gate(cx, Notice::Iptv, id),
            (Card::SmartHome, _) => Nav::Push(screens::smart::entry(cx)),
            (Card::Files, _) => screens::open(files_target(cx)),
            (_, Some(id)) if screens::REGISTERED.contains(&id) => Nav::Push(id),
            _ => Self::soon(cx),
        }
    }

    fn layout(&self, cx: &Cx) -> Layout {
        let m = &cx.m;
        let left = m.pad;
        let right = m.w as i32 - m.pad;
        let width = (right - left).max(1);
        let main_top = m.top_h;
        let main_bottom = m.h as i32 - m.foot_h;
        let gap = m.px(10.);
        let rect =
            |x: i32, y: i32, w: i32, h: i32| Rect::new(x, y, w.max(1) as u32, h.max(1) as u32);
        let (greet, now, weather, grid_top, grid_bottom);
        if self.inverted {
            // `.hw.big`: 6 + the hours' column (14 + 2 + 16 + 2 + 15 lines) + 6.
            let big = m.px(12.)
                + line_h(tpx(m, 14.)) as i32
                + m.px(2.)
                + m.px(16.)
                + m.px(2.)
                + line_h(tpx(m, 15.)) as i32;
            weather = rect(left, main_top, width, big);
            now = rect(left, main_bottom - m.px(56.), width, m.px(56.));
            greet = None;
            grid_top = weather.bottom() + gap;
            grid_bottom = now.y() - gap;
        } else {
            // `.hnow`: 8 + caps, title, artist, the bar (3 apart) + 8.
            let head = m.px(16.)
                + line_h(tpx(m, 14.)) as i32
                + line_h(tpx(m, 18.)) as i32
                + line_h(tpx(m, 15.)) as i32
                + m.px(9.)
                + m.px(5.)
                + m.px(6.);
            let now_w = m.px(290.);
            now = rect(right - now_w, main_top, now_w, head);
            greet = Some(rect(left, main_top, now.x() - m.px(14.) - left, head));
            weather = rect(left, main_bottom - m.px(56.), width, m.px(56.));
            grid_top = now.bottom() + gap;
            grid_bottom = weather.y() - gap;
        }
        let cols = Self::cols(cx);
        let rows = CARDS.len() / cols;
        let g = m.px(12.);
        let cw = (width - g * (cols as i32 - 1)) / cols as i32;
        let ch = (grid_bottom - grid_top - g * (rows as i32 - 1)) / rows as i32;
        let mut cards = [Rect::new(0, 0, 1, 1); 6];
        for (i, r) in cards.iter_mut().enumerate() {
            let (row, col) = ((i / cols) as i32, (i % cols) as i32);
            *r = rect(left + col * (cw + g), grid_top + row * (ch + g), cw, ch);
        }
        Layout {
            greet,
            now,
            weather,
            cards,
            cols,
        }
    }

    fn counts(&mut self, cx: &Cx) -> (usize, usize) {
        let generation = cx.library.generation();
        if let Some((g, t, v)) = self.counts {
            if g == generation {
                return (t, v);
            }
        }
        let index = cx.library.index();
        let count = |kind| index.entries.iter().filter(|e| e.kind == kind).count();
        let (t, v) = (count(MediaKind::Audio), count(MediaKind::Video));
        drop(index);
        self.counts = Some((generation, t, v));
        (t, v)
    }

    fn subtitle(&mut self, cx: &Cx, card: Card) -> String {
        match card {
            Card::Library => {
                let (tracks, videos) = self.counts(cx);
                if tracks + videos == 0 {
                    return cx.t("player.home.library_sub");
                }
                let n = |key: &str, v: usize| {
                    cx.i18n.plural(key, v as f64, &[("count", &v.to_string())])
                };
                format!(
                    "{} · {}",
                    n("player.count.tracks", tracks),
                    n("player.count.videos", videos)
                )
            }
            Card::Radio => match cx.radio_favorites.first_name() {
                Some(name) => cx
                    .i18n
                    .format("player.home.radio_favorite", &[("name", name)]),
                None => cx.t("player.home.radio_sub"),
            },
            Card::Iptv => cx.t("player.home.iptv_sub"),
            Card::NewsScores => cx.t("player.home.news_sub"),
            // `onboarding.js`: the folder the manager opens on.
            Card::Files => crate::screens::files::ROOT.to_owned(),
            Card::SmartHome => screens::smart::home_sub(cx),
        }
    }

    /// One card in `r`; the focused one `.lift`s (5 % larger) with its ring.
    fn draw_card(
        &mut self,
        f: &mut Frame,
        cx: &Cx,
        card: Card,
        r: Rect,
        focus: bool,
    ) -> Result<(), String> {
        let m = cx.m;
        let k = if focus { 1.05 } else { 1. };
        let s = m.scale * k;
        let px = |v: f32| ((v * s).round() as i32).max(1);
        let r = if focus {
            let (w, h) = (
                (r.width() as f32 * k).round() as i32,
                (r.height() as f32 * k).round() as i32,
            );
            let c = r.center();
            Rect::new(c.x() - w / 2, c.y() - h / 2, w as u32, h as u32)
        } else {
            r
        };
        let radius = 18. * s;
        f.panel(r, radius, chrome::glass(cx))?;
        if focus {
            ui::ring(f, cx, r, radius, 2.)?;
        }
        let size = |v: f32| ((v * s - 0.01).ceil() as u16).max(1);
        let ct = style(Face::Semibold, size(15.), cx.theme.text);
        let cs = style(Face::Regular, size(14.), cx.theme.text_secondary);
        let (ct_h, cs_h) = (line_h(ct.size) as i32, line_h(cs.size) as i32);
        let tile_side = px(32.);
        let square = m.class == Class::Square;
        let tile_y = if square {
            r.y() + (r.height() as i32 - tile_side) / 2
        } else {
            r.y() + px(10.)
        };
        let tile = Rect::new(r.x() + px(14.), tile_y, tile_side as u32, tile_side as u32);
        f.fill(tile, 9. * s, card.tint())?;
        let c = tile.center();
        ui::icon(
            f,
            Icon::Svg(card.icon()),
            ui::square(c.x(), c.y(), px(18.)),
            white(255),
        )?;
        let title = cx.t(card.title_key());
        let sub = self.subtitle(cx, card);
        let (tx, ty) = if square {
            let block = ct_h + px(2.) + cs_h;
            (
                tile.right() + px(12.),
                r.y() + (r.height() as i32 - block) / 2,
            )
        } else {
            (r.x() + px(14.), r.bottom() - px(10.) - cs_h - px(2.) - ct_h)
        };
        let tw = r.right() - px(14.) - tx;
        ui::line(f, &title, ct, tx, ty, tw)?;
        ui::line(f, &sub, cs, tx, ty + ct_h + px(2.), tw)?;
        Ok(())
    }

    /// The greeting (`.greet`): the date in capitals, "Boa tarde" and the
    /// weather's line, centred in the header.
    fn draw_greeting(&self, f: &mut Frame, cx: &Cx, r: Rect) -> Result<(), String> {
        let m = cx.m;
        let moment = cx.clock.or_else(Moment::now);
        let hour = moment.map_or(12, |t| t.hour);
        let caps_px = tpx(&m, 14.);
        let caps = Style {
            face: Face::Semibold,
            size: caps_px,
            color: cx.theme.text_secondary,
            tracking: tracking(0.12, caps_px),
        };
        let lt_px = tpx(&m, 28.);
        let lt = Style {
            face: Face::Bold,
            size: lt_px,
            color: cx.theme.text,
            tracking: tracking(-0.022, lt_px),
        };
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let caps_h = line_h(caps.size) as i32;
        // `.lt`: line-height 1.1, never shorter than the letters.
        let lt_h = ((f32::from(lt.size) * 1.1).ceil() as i32).max(i32::from(lt.size));
        let sub_h = line_h(sub.size) as i32;
        let gap = m.px(3.);
        let mut y = r.y() + (r.height() as i32 - (caps_h + lt_h + sub_h + 2 * gap)) / 2;
        let w = r.width() as i32;
        if let Some(t) = moment {
            let weekday = cx.t(&format!("player.viz.weekday_{}", t.weekday.min(6)));
            let month = cx.t(&format!("player.home.month_{}", t.month.clamp(1, 12)));
            let date = cx.i18n.format(
                "player.home.date",
                &[
                    ("weekday", &weekday),
                    ("day", &t.day.to_string()),
                    ("month", &month),
                ],
            );
            ui::line(f, &date.to_uppercase(), caps, r.x(), y, w)?;
        }
        y += caps_h + gap;
        f.text(
            &cx.t(hello_key(hour)),
            lt,
            Rect::new(r.x(), y, w.max(1) as u32, lt_h as u32),
            archr_ui::kit::Align::Left,
        )?;
        y += lt_h + gap;
        let line = cx.t(greeting_key(forecast_for(cx), hour));
        ui::line(f, &line, sub, r.x(), y, w)?;
        Ok(())
    }

    /// What plays now (`.hnow`), or that nothing does; `slim` is s06b's
    /// bar at the bottom (title and artist on one line, no caps).
    fn draw_now(&mut self, f: &mut Frame, cx: &Cx, r: Rect, slim: bool) -> Result<(), String> {
        let m = cx.m;
        f.panel(r, m.r_card, chrome::glass(cx))?;
        let snap = cx
            .now_playing
            .as_ref()
            .filter(|s| s.item.is_some() && !s.stopped);
        let item = snap.and_then(|s| s.item.as_ref());
        let side = m.px(if slim { 42. } else { 56. });
        let art = Rect::new(
            r.x() + m.px(8.),
            r.y() + (r.height() as i32 - side) / 2,
            side as u32,
            side as u32,
        );
        let radius = if slim { 9. } else { 12. } * m.scale;
        let local = snap.is_some_and(|s| matches!(s.kind, Some(Kind::Music) | Some(Kind::Video)));
        let path = item.filter(|_| local).map(|i| Path::new(&i.path));
        ui::cover(
            f,
            cx,
            path,
            side as u32,
            art,
            radius,
            Icon::Svg(icons::MUSIC),
        )?;
        let x = art.right() + m.px(12.);
        let w = r.right() - m.px(14.) - x;
        let (title, sub, progress, playing) = self.now_texts(cx);
        let h2 = Style {
            face: Face::Semibold,
            size: tpx(&m, 18.),
            color: cx.theme.text,
            tracking: tracking(-0.01, tpx(&m, 18.)),
        };
        let sub_st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let (h2_h, sub_h) = (line_h(h2.size) as i32, line_h(sub_st.size) as i32);
        let bar_h = m.px(6.);
        let bar_y = if slim {
            // Title and artist on one line, the bar under them (6 apart).
            let block = h2_h + m.px(6.) + bar_h;
            let y = r.y() + (r.height() as i32 - block) / 2;
            let title_w = (f.measure(&title, h2) as i32 + 1).min(w);
            ui::line(f, &title, h2, x, y, title_w)?;
            let sx = x + title_w + m.px(12.);
            if r.right() - m.px(14.) - sx > m.px(24.) {
                // The artist sits on the title's baseline.
                let sy = y + (h2_h - sub_h) / 2 + (h2.size as i32 - sub_st.size as i32) / 3;
                ui::line(f, &sub, sub_st, sx, sy, r.right() - m.px(14.) - sx)?;
            }
            y + h2_h + m.px(6.)
        } else {
            let caps_px = tpx(&m, 14.);
            let caps = Style {
                face: Face::Semibold,
                size: caps_px,
                color: cx.theme.text_secondary,
                tracking: tracking(0.12, caps_px),
            };
            let caps_h = line_h(caps.size) as i32;
            let gap = m.px(3.);
            let block = caps_h + h2_h + sub_h + 3 * gap + m.px(5.) + bar_h;
            let mut y = r.y() + (r.height() as i32 - block) / 2;
            let key = match (item.is_some(), playing) {
                (false, _) => "player.home.idle",
                (true, true) => "player.home.now_playing",
                (true, false) => "player.home.paused",
            };
            ui::line(f, &cx.t(key).to_uppercase(), caps, x, y, w)?;
            y += caps_h + gap;
            ui::line(f, &title, h2, x, y, w)?;
            y += h2_h + gap;
            ui::line(f, &sub, sub_st, x, y, w)?;
            y + sub_h + gap + m.px(5.)
        };
        let bar = Rect::new(x, bar_y, w.max(1) as u32, bar_h as u32);
        f.fill(bar, 3. * m.scale, white(0x2E))?;
        if let Some(p) = progress.filter(|p| *p > 0) {
            let fw = ((bar.width() as f32 * f32::from(p) / 1000.).round() as u32).max(1);
            f.fill(
                Rect::new(bar.x(), bar.y(), fw, bar.height()),
                3. * m.scale,
                cx.theme.text,
            )?;
        }
        Ok(())
    }

    /// The panel's title, subtitle, progress (thousandths, None live) and
    /// whether it plays.
    fn now_texts(&self, cx: &Cx) -> (String, String, Option<u16>, bool) {
        let Some(s) = cx
            .now_playing
            .as_ref()
            .filter(|s| s.item.is_some() && !s.stopped)
        else {
            return (
                cx.t("player.home.idle_title"),
                cx.t("player.home.idle_hint"),
                None,
                false,
            );
        };
        let Some(item) = s.item.as_ref() else {
            return (String::new(), String::new(), None, false);
        };
        let title = item.title.clone().unwrap_or_else(|| {
            Path::new(&item.path)
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
        let sub = item
            .artist
            .clone()
            .filter(|a| !a.is_empty())
            .or_else(|| s.stream_title.clone().filter(|t| !t.is_empty()))
            .unwrap_or_else(|| {
                cx.t(match s.kind {
                    Some(Kind::Radio) => "player.home.radio",
                    Some(Kind::Stream) => "player.home.iptv",
                    _ => "player.home.local",
                })
            });
        let progress = s
            .dur
            .filter(|d| *d > 0.)
            .map(|d| ((s.pos.max(0.) / d).clamp(0., 1.) * 1000.).round() as u16);
        (title, sub, progress, s.playing)
    }

    /// The weather card (`.hw`), with the next four hours in s06b; with no
    /// place saved, "Configurar o clima".
    fn draw_weather(&self, f: &mut Frame, cx: &Cx, r: Rect, big: bool) -> Result<(), String> {
        let m = cx.m;
        f.panel(r, m.r_card, chrome::glass(cx))?;
        if self.focus == WEATHER {
            ui::ring(f, cx, r, m.r_card, 2.)?;
        }
        let mid = r.y() + r.height() as i32 / 2;
        let now = forecast_for(cx);
        let icon_px = m.px(30.);
        let (svg, ink) = match now {
            Some(n) => sky_icon(n.code),
            None => (icons::CLOUD_SUN, cx.theme.muted),
        };
        let mut x = r.x() + m.px(16.);
        ui::icon(
            f,
            Icon::Svg(svg),
            Rect::new(x, mid - icon_px / 2, icon_px as u32, icon_px as u32),
            ink,
        )?;
        x += icon_px + m.px(12.);
        if let Some(n) = now {
            let wt_px = tpx(&m, 30.);
            let wt = Style {
                face: Face::Bold,
                size: wt_px,
                color: cx.theme.text,
                tracking: tracking(-0.03, wt_px),
            };
            let temp = format!("{}°", n.temp_c);
            let tw = chrome::label(f, &temp, wt, x, mid)?;
            x += tw + m.px(12.);
        }
        // The hours, at the right (s06b).
        let mut right = r.right() - m.px(16.);
        if let (true, Some(n)) = (big, now) {
            let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
            let ht = style(Face::Semibold, m.hint_px, cx.theme.text);
            let (small_h, ht_h) = (line_h(small.size) as i32, line_h(ht.size) as i32);
            let ic = m.px(16.);
            let block = small_h + m.px(2.) + ic + m.px(2.) + ht_h;
            let top = mid - block / 2;
            for hour in n.hours.iter().rev() {
                let label = cx
                    .i18n
                    .format("player.home.hour", &[("hour", &hour.hour.to_string())]);
                let temp = format!("{}°", hour.temp_c);
                let cw = (f.measure(&label, small).max(f.measure(&temp, ht)) as i32) + 1;
                let cx_mid = right - cw / 2;
                ui::line_centered(f, &label, small, right - cw, top, cw)?;
                ui::icon(
                    f,
                    Icon::Svg(sky_icon(hour.code).0),
                    Rect::new(
                        cx_mid - ic / 2,
                        top + small_h + m.px(2.),
                        ic as u32,
                        ic as u32,
                    ),
                    cx.theme.text,
                )?;
                ui::line_centered(f, &temp, ht, right - cw, top + small_h + m.px(4.) + ic, cw)?;
                right -= cw + m.px(14.);
            }
            right += m.px(14.) - m.px(12.);
        }
        let h2 = Style {
            face: Face::Semibold,
            size: tpx(&m, 18.),
            color: cx.theme.text,
            tracking: tracking(-0.01, tpx(&m, 18.)),
        };
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let (title, line) = match (&cx.weather.location, now) {
            (None, _) => (
                cx.t("player.home.weather_setup"),
                cx.t("player.home.weather_setup_hint"),
            ),
            (Some(place), Some(n)) => (
                place.city.clone(),
                cx.i18n.format(
                    "player.home.weather_line",
                    &[
                        ("sky", &cx.t(weather::condition_key(n.code))),
                        ("hi", &n.hi.to_string()),
                        ("lo", &n.lo.to_string()),
                    ],
                ),
            ),
            (Some(place), None) => (
                place.city.clone(),
                cx.t(if self.forecaster.failed {
                    "player.home.weather_failed"
                } else {
                    "player.home.weather_loading"
                }),
            ),
        };
        let (h2_h, sub_h) = (line_h(h2.size) as i32, line_h(sub.size) as i32);
        let gap = m.px(2.);
        let y = mid - (h2_h + gap + sub_h) / 2;
        let w = right - x;
        ui::line(f, &title, h2, x, y, w)?;
        ui::line(f, &line, sub, x, y + h2_h + gap, w)?;
        Ok(())
    }
}

impl Screen for Home {
    fn id(&self) -> ScreenId {
        if self.inverted {
            ScreenId::S06b
        } else {
            ScreenId::S06a
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.sync(cx);
        self.dirty = true;
        match b {
            Button::Up | Button::Down | Button::Left | Button::Right => {
                self.step(cx, b);
                Nav::Stay
            }
            Button::A => self.activate(cx),
            Button::X => Self::weather(cx),
            // Options › Geral (S10a).
            Button::Y | Button::Select => screens::open(ScreenId::S10a),
            Button::L | Button::R => screens::to_player(cx),
            Button::B => Nav::Pop,
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.sync(cx);
        let m = cx.m;
        // The cover of what plays (the panel's art).
        self.covers.clear();
        let local = cx
            .now_playing
            .as_ref()
            .is_some_and(|s| matches!(s.kind, Some(Kind::Music) | Some(Kind::Video)));
        if local {
            ui::ask_playing(cx, &mut self.covers);
        }
        let side = m.px(if self.inverted { 42. } else { 56. }) as u32;
        f.covers.request(&self.covers, side);
        chrome::top_bar(f, cx, None, &cx.t("player.name"))?;
        let l = self.layout(cx);
        if let Some(greet) = l.greet {
            self.draw_greeting(f, cx, greet)?;
        }
        self.draw_now(f, cx, l.now, self.inverted)?;
        self.draw_weather(f, cx, l.weather, self.inverted)?;
        debug_assert_eq!(l.cols, Self::cols(cx));
        // The focused card last: it is drawn larger, over its neighbours.
        for (i, card) in CARDS.iter().enumerate() {
            if i != self.focus {
                self.draw_card(f, cx, *card, l.cards[i], false)?;
            }
        }
        if let Some(card) = CARDS.get(self.focus) {
            self.draw_card(f, cx, *card, l.cards[self.focus], true)?;
        }
        if !self.under {
            chrome::footer_with(f, cx, HINTS, false)?;
        }
        ui::toast(f, cx)?;
        self.shown = Some(self.now_texts(cx));
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    /// The daemon's state changed: redraw when the panel would change
    /// (another item, play/pause, the bar moving a thousandth).
    fn playback(&mut self, cx: &Cx) {
        if self.shown.as_ref() != Some(&self.now_texts(cx)) {
            self.dirty = true;
        }
    }

    fn wake_at(&self) -> Option<Instant> {
        self.forecaster.wake_at()
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        if self.forecaster.poll(cx) {
            self.dirty = true;
        }
        if cx.weather.location != self.place {
            // The place changed (Options › Clima): the card redraws.
            self.place = cx.weather.location.clone();
            self.dirty = true;
        }
        self.ask_forecast(cx);
        Nav::Stay
    }
}
