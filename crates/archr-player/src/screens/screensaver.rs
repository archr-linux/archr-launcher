//! The screensaver (S17, KPlayer's mode 13, `screensaver.h`): one of the
//! eleven visualizer styles over the whole screen, the clock, the long
//! date and the weather at the top (F063), the line of the lyrics that
//! plays in the middle (F064), and a strip with what plays and the
//! style's badge (F024). It starts by itself after the idle time of S10h
//! while music or radio plays and is not paused (F065: [`Idle`], run by
//! the app's loop; any key starts the count again, F166), or from S10h's
//! "Iniciar agora" (F066).
//!
//! Its keys (`controls.js` `screensaver`, no footer): L1/R1 change the
//! style (Automático and the eleven, saved), X the lyrics, Y the clock,
//! date and weather (both saved, as KPlayer did), START pauses; any other
//! key leaves to the screen under it. A line of hints shows for a few
//! seconds when it opens and after those keys (KPlayer's `ss_hint_until`).
//!
//! It draws at most [`FPS`] frames a second from its own [`Stage`] (the
//! capture stops when it goes), on a plain dark fill: no cover wash.
use crate::app::{Cx, Frame};
use crate::chrome::{glass, line_h, style, white};
use crate::layout::Metrics;
use crate::library::lrc::{current_line, find_lyrics, Lyrics};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Stack, Trigger, MAX_DEPTH};
use crate::prefs::SaverPrefs;
use crate::screens::home::{forecast_for, sky_icon, Forecaster, Moment};
use crate::screens::queue::item_title;
use crate::screens::ui::{self, Icon};
use crate::screens::visualizer::{Source, Stage, FPS};
use crate::screens::{self, icons, Open};
use crate::viz::{Capture, Style};
use archr_player_proto::{Command, Kind, Snapshot};
use archr_ui::kit::{Align, Face, Rgba, Style as TextStyle};
use sdl2::rect::Rect;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// S10h's "Tempo para ativar", in seconds (KPlayer's `ss_timeout_secs`):
/// Desativado, 30 s (the default), 60 s, 2 min, 5 min.
pub const AFTER_CHOICES: [Option<u32>; 5] = [None, Some(30), Some(60), Some(120), Some(300)];
/// Automático shows each style this long, all of them in turn (F062).
pub const AUTO_EVERY: Duration = Duration::from_secs(18);
/// The line of hints: when it opens, and after a key that stays.
const HINT_OPEN: Duration = Duration::from_millis(4500);
const HINT_KEY: Duration = Duration::from_millis(3500);
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / FPS as u64);
/// The mock-up's fill under the styles (`.aur`'s `#030308`).
const DARK: Rgba = Rgba {
    r: 0x03,
    g: 0x03,
    b: 0x08,
    a: 0xFF,
};
/// Over every style, under the texts.
const VEIL: Rgba = Rgba {
    r: 0x03,
    g: 0x03,
    b: 0x08,
    a: 0x73,
};
/// The mock-up's eq bars (`L.eqBars(5)`), in percent, for captures.
const EQ: [f32; 5] = [0.60, 1.00, 0.45, 0.80, 0.30];

/// Whether the screensaver starts after `idle` with no key: an idle time
/// is set, it has passed, and music or radio plays (not paused, not a
/// video, not a live channel).
pub fn should_start(prefs: &SaverPrefs, idle: Duration, snap: Option<&Snapshot>) -> bool {
    let Some(after) = prefs.after else {
        return false;
    };
    idle >= after && snap.is_some_and(plays_audio)
}

fn plays_audio(s: &Snapshot) -> bool {
    s.playing && s.item.is_some() && matches!(s.kind, Some(Kind::Music | Kind::Radio))
}

/// The style Automático shows `elapsed` after the screensaver opened.
pub fn auto_style(elapsed: Duration) -> Style {
    let n = Style::ALL.len() as u64;
    Style::ALL[((elapsed.as_secs() / AUTO_EVERY.as_secs()) % n) as usize]
}

/// The next "Tempo para ativar" (A and Right forward, Left back, round).
pub fn step_after(after: Option<Duration>, up: bool) -> Option<Duration> {
    let secs = after.map(|d| d.as_secs() as u32);
    let n = AFTER_CHOICES.len() as i32;
    // A time that is not a choice (a hand-edited file) steps from 30 s.
    let at = AFTER_CHOICES.iter().position(|c| *c == secs).unwrap_or(1) as i32;
    let next = (at + if up { 1 } else { -1 }).rem_euclid(n) as usize;
    AFTER_CHOICES[next].map(|s| Duration::from_secs(u64::from(s)))
}

/// The next style choice: Automático (None), then the eleven, round.
pub fn step_style(style: Option<usize>, up: bool) -> Option<usize> {
    let n = Style::ALL.len() as i32 + 1;
    let at = style.map_or(0, |i| i.min(Style::ALL.len() - 1) as i32 + 1);
    match (at + if up { 1 } else { -1 }).rem_euclid(n) {
        0 => None,
        i => Some(i as usize - 1),
    }
}

/// "Desativado", "30 s", "60 s", "2 min", "5 min".
pub fn after_label(cx: &Cx, after: Option<Duration>) -> String {
    match after.map(|d| d.as_secs()) {
        None => cx.t("player.sleep.off"),
        Some(s) if s >= 120 && s % 60 == 0 => cx
            .i18n
            .format("player.saver.minutes", &[("count", &(s / 60).to_string())]),
        Some(s) => cx
            .i18n
            .format("player.saver.seconds", &[("count", &s.to_string())]),
    }
}

/// "Automático" or the style's name.
pub fn style_label(cx: &Cx, style: Option<usize>) -> String {
    match style {
        None => cx.t("player.saver.auto"),
        Some(i) => cx.t(Style::ALL[i.min(Style::ALL.len() - 1)].key()),
    }
}

/// The app's idle count (F065, F166): the last key, and whether the
/// screensaver is due on top of the stack.
pub struct Idle {
    last: Instant,
}

impl Idle {
    pub fn new(now: Instant) -> Self {
        Idle { last: now }
    }

    /// A key (any): the count starts again.
    pub fn touch(&mut self, now: Instant) {
        self.last = now;
    }

    pub fn idle(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.last)
    }

    /// Where it may start: not over itself, not over the video, not with
    /// the screen off ("Apagar tela"), and with room on the stack (a push
    /// on a full one would drop the screen to come back to).
    fn may_open(cx: &Cx, stack: &Stack) -> bool {
        stack.top_id() != ScreenId::S17
            && !stack.over_video()
            && stack.depth() < MAX_DEPTH
            && cx.tools.pocket_level().is_none()
    }

    /// The screensaver should be pushed now.
    pub fn due(&self, cx: &Cx, stack: &Stack, now: Instant) -> bool {
        Self::may_open(cx, stack)
            && should_start(&cx.prefs.saver, self.idle(now), cx.now_playing.as_ref())
    }

    /// How long until it would be due (the loop's wake-up); None when it
    /// cannot come without something else happening first.
    pub fn wait(&self, cx: &Cx, stack: &Stack, now: Instant) -> Option<Duration> {
        let after = cx.prefs.saver.after?;
        if !Self::may_open(cx, stack) || !cx.now_playing.as_ref().is_some_and(plays_audio) {
            return None;
        }
        Some(after.saturating_sub(self.idle(now)))
    }
}

/// The weather at the top right: the saved place's (F063).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeatherBadge {
    pub temp: String,
    pub city: String,
    /// The WMO code (its icon); None while no forecast came.
    pub code: Option<u8>,
}

/// `reference` px of text at this scale, rounded up.
fn tpx(m: &Metrics, reference: f32) -> u16 {
    ((reference * m.scale - 0.01).ceil() as u16).max(1)
}

fn tracking(em: f32, size: u16) -> i16 {
    (em * f32::from(size) * 64.).round() as i16
}

/// The texts made once a minute (the clock) or once a track.
#[derive(Default)]
struct Texts {
    /// The Unix second they were made at.
    second: u64,
    time: String,
    date: String,
    title: String,
    sub: String,
}

pub struct Screensaver {
    stage: Stage,
    /// The capture's style (the mock-up's), whatever the prefs say.
    forced: Option<Style>,
    next: Instant,
    dirty: bool,
    /// What plays: its path, and whether it is a station.
    track: Option<PathBuf>,
    radio: bool,
    asked: Vec<PathBuf>,
    lyrics: Option<Lyrics>,
    looked: bool,
    texts: Texts,
    hint_until: Option<Instant>,
    forecaster: Forecaster,
}

impl Screensaver {
    /// S17 with the default sink's monitor, or the mock-up's bands and
    /// style when a capture of the mock-ups asks for them.
    pub fn new(cx: &mut Cx) -> Self {
        if let Some(Open::Bands(bands)) = &cx.pending {
            let bands = **bands;
            cx.pending = None;
            let mut s = Self::with_source(cx, None);
            s.stage = Stage::frozen(bands);
            // The mock-up's "7/10 · Aurora": KPlayer's aurora curtains.
            s.forced = Some(Style::Plenitude);
            s.hint_until = None;
            return s;
        }
        Self::with_source(cx, Capture::start())
    }

    /// S17 fed by `capture`; KPlayer's generator without one.
    pub fn with_source(cx: &mut Cx, capture: Option<Capture>) -> Self {
        let now = Instant::now();
        let mut s = Screensaver {
            stage: Stage::new(capture),
            forced: None,
            next: now,
            dirty: true,
            track: None,
            radio: false,
            asked: Vec::with_capacity(1),
            lyrics: None,
            looked: false,
            texts: Texts::default(),
            hint_until: Some(now + HINT_OPEN),
            forecaster: Forecaster::default(),
        };
        s.observe(cx);
        s.forecaster.ask(cx);
        s
    }

    /// When it opened: Automático counts from there.
    pub fn opened(&self) -> Instant {
        self.stage.opened()
    }

    /// The style drawn at `now`.
    pub fn active(&self, cx: &Cx, now: Instant) -> Style {
        if let Some(s) = self.forced {
            return s;
        }
        match cx.prefs.saver.style {
            Some(i) => Style::ALL[i.min(Style::ALL.len() - 1)],
            None => auto_style(now.saturating_duration_since(self.opened())),
        }
    }

    /// "5/11 · Plenitude": the style drawn at `now`.
    pub fn badge(&self, cx: &Cx, now: Instant) -> String {
        let style = self.active(cx, now);
        format!(
            "{}/{} · {}",
            style.number(),
            Style::ALL.len(),
            cx.t(style.key())
        )
    }

    /// The lyrics over the styles (X, S10h; saved with the prefs).
    pub fn lyrics_shown(&self, cx: &Cx) -> bool {
        cx.prefs.saver.lyrics
    }

    /// The clock, date and weather (Y, S10h; saved with the prefs).
    pub fn clock_shown(&self, cx: &Cx) -> bool {
        cx.prefs.saver.clock
    }

    pub fn source(&self) -> Source {
        self.stage.source()
    }

    /// The weather badge: with the clock on and a place saved only.
    pub fn weather(&self, cx: &Cx) -> Option<WeatherBadge> {
        if !cx.prefs.saver.clock {
            return None;
        }
        let place = cx.weather.location.as_ref()?;
        let now = forecast_for(cx);
        Some(WeatherBadge {
            temp: now.map_or_else(|| "--°".to_owned(), |n| format!("{}°", n.temp_c)),
            city: place.city.clone(),
            code: now.map(|n| n.code),
        })
    }

    /// A new item: its texts and lyrics.
    fn observe(&mut self, cx: &Cx) {
        let snap = cx.now_playing.as_ref();
        let item = snap.and_then(|s| s.item.as_ref());
        let path = item.map(|i| Path::new(&i.path));
        if path == self.track.as_deref() {
            return;
        }
        self.radio = snap.is_some_and(|s| s.kind == Some(Kind::Radio));
        self.track = path.map(Path::to_path_buf);
        self.asked.clear();
        if !self.radio {
            self.asked.extend(self.track.clone());
        }
        self.texts.title = item.map(item_title).unwrap_or_default();
        self.texts.sub = if self.radio {
            cx.t("player.saver.radio")
        } else {
            item.and_then(|i| i.artist.clone())
                .unwrap_or_else(|| cx.t("player.artist.unknown"))
        };
        self.stage.retitle(&self.texts.title);
        self.lyrics = None;
        self.looked = false;
        if cx.prefs.saver.lyrics {
            self.look_for_lyrics();
        }
        self.dirty = true;
    }

    fn look_for_lyrics(&mut self) {
        if !self.looked {
            self.looked = true;
            self.lyrics = match (&self.track, self.radio) {
                (Some(t), false) => find_lyrics(t),
                _ => None,
            };
        }
    }

    /// The clock and the long date, made again when the minute changes.
    fn clock_texts(&mut self, cx: &Cx) {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if unix == self.texts.second && !self.texts.time.is_empty() {
            return;
        }
        self.texts.second = unix;
        let Some(t) = cx.clock.or_else(Moment::now) else {
            return;
        };
        self.texts.time = format!("{:02}:{:02}", t.hour, t.minute);
        let weekday = cx.t(&format!("player.viz.weekday_{}", t.weekday.min(6)));
        let month = cx.t(&format!("player.home.month_{}", t.month.clamp(1, 12)));
        self.texts.date = cx.i18n.format(
            "player.home.date",
            &[
                ("weekday", &weekday),
                ("day", &t.day.to_string()),
                ("month", &month),
            ],
        );
    }

    /// The burn-in drift of the top texts (KPlayer moves its clock card a
    /// few px); none on the mock-up's picture.
    fn drift(&self, m: &Metrics, t: f32) -> (i32, i32) {
        (
            ((t * 0.17).sin() * 10. * m.scale) as i32,
            ((t * 0.13).sin() * 5. * m.scale) as i32,
        )
    }

    /// The clock and the date at the top left (`.clk`, `.sub`).
    fn draw_clock(&mut self, f: &mut Frame, cx: &Cx, (dx, dy): (i32, i32)) -> Result<(), String> {
        self.clock_texts(cx);
        let m = cx.m;
        let size = tpx(&m, 56.);
        let big = TextStyle {
            tracking: tracking(-0.03, size),
            ..style(Face::Bold, size, cx.theme.text)
        };
        // `.clk`: line-height 1.15, the letters centred on that line.
        let line = (f32::from(size) * 1.15).round() as i32;
        let lh = line_h(size) as i32;
        let (x, top) = (m.px(24.) + dx, m.px(22.) + dy);
        let w = (m.w as i32 / 2).max(1) as u32;
        f.text(
            &self.texts.time,
            big,
            Rect::new(x, top + line / 2 - lh / 2, w, lh as u32),
            Align::Left,
        )?;
        let sub = style(Face::Regular, tpx(&m, 15.), cx.theme.text_secondary);
        let sh = line_h(sub.size);
        f.text(
            &self.texts.date,
            sub,
            Rect::new(x, top + line + m.px(4.), w, sh),
            Align::Left,
        )
    }

    /// The weather at the top right: the sky's icon, the temperature and
    /// the city (`.h2`, `.small`).
    fn draw_weather(
        &self,
        f: &mut Frame,
        cx: &Cx,
        w: &WeatherBadge,
        (dx, dy): (i32, i32),
    ) -> Result<(), String> {
        let m = cx.m;
        let h2 = TextStyle {
            tracking: tracking(-0.01, tpx(&m, 18.)),
            ..style(Face::Semibold, tpx(&m, 18.), cx.theme.text)
        };
        let small = style(Face::Regular, tpx(&m, 14.), cx.theme.text_secondary);
        let (h2_h, small_h) = (line_h(h2.size) as i32, line_h(small.size) as i32);
        let tw = f.measure(&w.temp, h2).max(f.measure(&w.city, small)) as i32 + 1;
        let right = m.w as i32 - m.px(24.) + dx;
        let top = m.px(22.) + dy;
        let x = right - tw;
        f.text(
            &w.temp,
            h2,
            Rect::new(x, top, tw as u32, h2_h as u32),
            Align::Left,
        )?;
        f.text(
            &w.city,
            small,
            Rect::new(x, top + h2_h, tw as u32, small_h as u32),
            Align::Left,
        )?;
        let (svg, ink) = match w.code {
            Some(code) => sky_icon(code),
            None => (icons::CLOUD_SUN, cx.theme.muted),
        };
        let icon = m.px(26.);
        let mid = top + (h2_h + small_h) / 2;
        ui::icon(
            f,
            Icon::Svg(svg),
            Rect::new(
                x - m.px(8.) - icon,
                mid - icon / 2,
                icon as u32,
                icon as u32,
            ),
            ink,
        )
    }

    /// The lyrics in the middle (`.ly`): the line that plays; plain lyrics
    /// show their first four lines (KPlayer's `plain_scroll` 0).
    fn draw_lyrics(&self, f: &mut Frame, cx: &Cx, top: i32, bottom: i32) -> Result<(), String> {
        let Some(lyrics) = self.lyrics.as_ref().filter(|l| !l.lines.is_empty()) else {
            return Ok(());
        };
        let m = cx.m;
        let x = m.px(24.);
        let width = m.w as i32 - 2 * x;
        let mid = (top + bottom) / 2;
        let centred = |f: &mut Frame, s: &str, st: TextStyle, y: i32| {
            ui::line_centered(f, s, st, x, y, width)
        };
        if !lyrics.timed() {
            let near = style(Face::Regular, tpx(&m, 15.), cx.theme.text_secondary);
            let lit = style(Face::Semibold, tpx(&m, 19.), cx.theme.text);
            let step = m.px(42.);
            let first = mid - step * 3 / 2;
            for (row, l) in lyrics.lines.iter().take(4).enumerate() {
                let st = if row == 1 { lit } else { near };
                let h = line_h(st.size) as i32;
                centred(f, &l.1, st, first + step * row as i32 - h / 2)?;
            }
            return Ok(());
        }
        let pos = cx.now_playing.as_ref().map_or(0., |s| s.pos);
        let Some(cur) = current_line(lyrics, (pos.max(0.) * 1000.) as u32) else {
            let st = style(Face::Regular, tpx(&m, 18.), cx.theme.text_secondary);
            let h = line_h(st.size) as i32;
            centred(f, &cx.t("player.viz.lyrics_wait"), st, mid - h / 2)?;
            return Ok(());
        };
        let size = tpx(&m, 26.);
        let st = TextStyle {
            tracking: tracking(-0.015, size),
            ..style(Face::Bold, size, cx.theme.text)
        };
        let lines = ui::wrap(f, &lyrics.lines[cur].1, st, width, 2);
        let h = line_h(size) as i32;
        let mut y = mid - h * lines.len() as i32 / 2;
        for l in &lines {
            centred(f, l, st, y)?;
            y += h;
        }
        Ok(())
    }

    /// The strip at the bottom (`.strip`): cover, title and artist (or
    /// "Rádio Online · Ao vivo"), the eq bars and the badge.
    fn draw_strip(&self, f: &mut Frame, cx: &Cx, strip: Rect, now: Instant) -> Result<(), String> {
        let m = cx.m;
        f.panel(strip, m.px(22.) as f32, glass(cx))?;
        let mid = strip.y() + strip.height() as i32 / 2;
        let side = m.px(48.);
        let cover = Rect::new(
            strip.x() + m.px(8.),
            mid - side / 2,
            side as u32,
            side as u32,
        );
        let (path, mark) = if self.radio {
            (None, Icon::Svg(icons::RADIO))
        } else {
            (self.track.as_deref(), Icon::Svg(icons::MUSIC))
        };
        ui::cover(f, cx, path, side as u32, cover, 10. * m.scale, mark)?;
        // The badge (`.pill`) at the right.
        let badge = self.badge(cx, now);
        let st = style(Face::Semibold, tpx(&m, 14.), cx.theme.text);
        let (pad, ph) = (m.px(8.), m.px(22.));
        let pw = f.measure(&badge, st) as i32 + 2 * pad;
        let px = strip.right() - m.px(14.) - pw;
        f.fill(
            Rect::new(px, mid - ph / 2, pw as u32, ph as u32),
            ph as f32 / 2.,
            white(0x1F),
        )?;
        let lh = line_h(st.size) as i32;
        f.text(
            &badge,
            st,
            Rect::new(px, mid - lh / 2, pw as u32, lh as u32),
            Align::Center,
        )?;
        // The eq bars (`.eq`, five of 3 px, 14 high) before it: the
        // spectrum's (KPlayer's `ss_bands[i * 5]`), the mock-up's still.
        let (bw, gap, full) = (m.px(3.), m.px(2.), m.px(14.));
        let ew = bw * 5 + gap * 4;
        let ex = px - m.px(12.) - ew;
        let bands = self.stage.bands();
        for i in 0..5 {
            let part = if self.stage.source() == Source::Frozen {
                EQ[i]
            } else {
                0.2 + 0.8 * bands[(i * 5).min(bands.len() - 1)].clamp(0., 1.)
            };
            let h = ((full as f32 * part).round() as i32).max(1);
            f.fill(
                Rect::new(
                    ex + i as i32 * (bw + gap),
                    mid + full / 2 - h,
                    bw as u32,
                    h as u32,
                ),
                m.scale,
                cx.theme.highlight_bg,
            )?;
        }
        // Title and artist between the cover and the bars.
        let x = cover.right() + m.px(12.);
        let w = (ex - m.px(12.) - x).max(1) as u32;
        let size = tpx(&m, 18.);
        let title = TextStyle {
            tracking: tracking(-0.01, size),
            ..style(Face::Semibold, size, cx.theme.text)
        };
        let sub = style(Face::Regular, tpx(&m, 15.), cx.theme.text_secondary);
        let (th, sh) = (line_h(title.size) as i32, line_h(sub.size) as i32);
        let g = m.px(2.);
        let top = mid - (th + g + sh) / 2;
        f.text(
            &self.texts.title,
            title,
            Rect::new(x, top, w, th as u32),
            Align::Left,
        )?;
        f.text(
            &self.texts.sub,
            sub,
            Rect::new(x, top + th + g, w, sh as u32),
            Align::Left,
        )
    }

    /// The keys, for a few seconds (S17 has no footer).
    fn draw_hint(&self, f: &mut Frame, cx: &Cx, above: i32) -> Result<(), String> {
        let m = cx.m;
        let st = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let text = cx.t("player.saver.hint");
        let max = m.w as i32 - 2 * m.px(24.);
        let pad = m.px(12.);
        let tw = (f.measure(&text, st) as i32).min(max - 2 * pad);
        let h = m.px(28.);
        let w = tw + 2 * pad;
        let rect = Rect::new(
            (m.w as i32 - w) / 2,
            above - m.px(8.) - h,
            w as u32,
            h as u32,
        );
        // A dark card, as S08e's overlays: it reads over the bars too.
        let (_, border, light) = glass(cx);
        let fill = Rgba {
            a: 0xD8,
            ..cx.theme.background
        };
        f.panel(rect, h as f32 / 2., (fill, border, light))?;
        let lh = line_h(st.size) as i32;
        f.text(
            &text,
            st,
            Rect::new(
                rect.x() + pad,
                rect.y() + (h - lh) / 2,
                tw as u32,
                lh as u32,
            ),
            Align::Center,
        )
    }

    fn save(&mut self, cx: &mut Cx) {
        cx.save_prefs();
        self.hint_until = Some(Instant::now() + HINT_KEY);
    }
}

impl Screen for Screensaver {
    fn id(&self) -> ScreenId {
        ScreenId::S17
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::L | Button::R => {
                cx.prefs.saver.style = step_style(cx.prefs.saver.style, b == Button::R);
                self.forced = None;
                self.save(cx);
                Nav::Stay
            }
            Button::X => {
                cx.prefs.saver.lyrics = !cx.prefs.saver.lyrics;
                if cx.prefs.saver.lyrics {
                    self.look_for_lyrics();
                }
                self.save(cx);
                Nav::Stay
            }
            Button::Y => {
                cx.prefs.saver.clock = !cx.prefs.saver.clock;
                self.save(cx);
                Nav::Stay
            }
            Button::Start => {
                screens::command(cx, Command::Toggle);
                Nav::Stay
            }
            _ => Nav::Pop,
        }
    }

    /// L2 and R2 leave too ("qualquer outra tecla").
    fn trigger(&mut self, _t: Trigger, _cx: &mut Cx) -> Nav {
        Nav::Pop
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let now = Instant::now();
        self.observe(cx);
        let m = cx.m;
        let t = self.stage.t(now);
        self.stage.advance(cx, t);
        f.fill(Rect::new(0, 0, m.w, m.h), 0., DARK)?;
        // `.ss`: padding 22 24 18; the strip 64 high at the bottom.
        let strip_h = m.px(64.);
        let strip = Rect::new(
            m.px(24.),
            m.h as i32 - m.px(18.) - strip_h,
            (m.w as i32 - 2 * m.px(24.)).max(1) as u32,
            strip_h as u32,
        );
        let style = self.active(cx, now);
        // The texts: the clock block at the top, the lyric line in the
        // middle of what is left above the strip.
        let mut top = m.px(22.);
        if cx.prefs.saver.clock {
            top += (f32::from(tpx(&m, 56.)) * 1.15).round() as i32
                + m.px(4.)
                + line_h(tpx(&m, 15.)) as i32;
        }
        // The bars stand between the clock and the strip; the other
        // styles fill the screen (KPlayer's 640x480 whole).
        let area = match style {
            Style::Bars | Style::Spectrum => {
                let from = top + m.px(14.);
                let to = strip.y() - m.px(14.);
                Rect::new(
                    m.px(28.),
                    from,
                    (m.w as i32 - 2 * m.px(28.)).max(1) as u32,
                    (to - from).max(1) as u32,
                )
            }
            _ => Rect::new(0, 0, m.w, m.h),
        };
        self.stage.draw(style, f, area, t)?;
        // The mock-up's aurora is a dim glow under the texts: a veil keeps
        // the clock and the lyrics readable over any style.
        f.fill(Rect::new(0, 0, m.w, m.h), 0., VEIL)?;
        let drift = if self.stage.source() == Source::Frozen {
            (0, 0)
        } else {
            self.drift(&m, t)
        };
        if cx.prefs.saver.clock {
            self.draw_clock(f, cx, drift)?;
            if let Some(w) = self.weather(cx) {
                self.draw_weather(f, cx, &w, drift)?;
            }
        }
        if cx.prefs.saver.lyrics {
            self.draw_lyrics(f, cx, top, strip.y())?;
        }
        if self.track.is_some() {
            f.covers.request(&self.asked, m.px(48.) as u32);
            self.draw_strip(f, cx, strip, now)?;
        }
        if self.hint_until.is_some_and(|until| now < until) {
            let above = if self.track.is_some() {
                strip.y()
            } else {
                m.h as i32 - m.px(18.)
            };
            self.draw_hint(f, cx, above)?;
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        self.next = now + FRAME;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        &[]
    }

    fn dirty(&self) -> bool {
        self.dirty || (self.stage.source() != Source::Frozen && Instant::now() >= self.next)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn playback(&mut self, cx: &Cx) {
        self.observe(cx);
    }

    fn wake_at(&self) -> Option<Instant> {
        (self.stage.source() != Source::Frozen).then_some(self.next)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        if self.forecaster.poll(cx) {
            self.dirty = true;
        }
        // A forecast older than its TTL is asked again while it stays on.
        if self.stage.source() != Source::Frozen {
            self.forecaster.ask(cx);
        }
        Nav::Stay
    }
}
