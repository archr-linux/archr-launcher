//! Pickers: a list over the dimmed player where Up/Down choose and A
//! applies (`maquetes/controls.js`, `picker`). S08f, the equalizer (VLC's
//! 18 presets behind "Desativado", the focused one's curve beside the list,
//! F046), and S08g, the sleep timer (seven values and what happens at the
//! end, F045). [`Choice`] and [`choice_rows`] are the list itself, which
//! the video pickers (S09b-S09e) reuse.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::music::{draw_wash, Wash};
use crate::screens::ui::{self, Row, Scroll, Trail};
use crate::settings::{EQ_OFF, EQ_PRESETS, SLEEP_MINUTES};
use archr_player_proto::{Command, SleepAction};
use archr_ui::kit::{Align, Face, Rgba, Style};
use sdl2::rect::Rect;
use std::path::PathBuf;

/// `controls.js`, `picker`, as S08f shows it.
const EQ_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.apply"),
    (Hint::UD, "player.hint.choose"),
    (Hint::B, "player.hint.back"),
];
/// As S08g shows it (Left/Right switch the action).
const SLEEP_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.apply"),
    (Hint::LR, "player.hint.adjust"),
    (Hint::B, "player.hint.back"),
];

/// `.scrim` (#000000C2).
const SCRIM: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0xC2,
};
/// `.eqp` (#26262EE0) and `.dialog` (#2A2A33D9).
const EQ_FILL: Rgba = Rgba {
    r: 0x26,
    g: 0x26,
    b: 0x2E,
    a: 0xE0,
};
const DIALOG_FILL: Rgba = Rgba {
    r: 0x2A,
    g: 0x2A,
    b: 0x33,
    a: 0xD9,
};

/// The equalizer's band labels (`media.js`, s08f: VLC's own centres).
const BAND_LABELS: [&str; 10] = [
    "60", "170", "310", "600", "1k", "3k", "6k", "12k", "14k", "16k",
];
/// Slider travel per dB from the middle, in percent of the track: the
/// mock-up's Rock curve (+11.2 dB at 68 %, -8 dB at 38 %).
const PCT_PER_DB: f32 = 1.6;

/// A list's choice: what is set (the check) and the focus.
#[derive(Clone, Copy, Debug, Default)]
pub struct Choice {
    pub selected: usize,
    pub scroll: Scroll,
}

impl Choice {
    /// Focus on `selected`, shown as the third line when the list scrolls
    /// (the mock-ups open with two choices above it).
    pub fn new(selected: usize, len: usize) -> Self {
        let mut scroll = Scroll {
            focus: selected.min(len.saturating_sub(1)),
            top: 0,
        };
        scroll.top = scroll.focus.saturating_sub(2);
        Choice { selected, scroll }
    }

    /// Up and Down (wrapping); true when the focus moved.
    pub fn input(&mut self, b: Button, len: usize) -> bool {
        match b {
            Button::Up => self.scroll.step(len, -1),
            Button::Down => self.scroll.step(len, 1),
            _ => false,
        }
    }
}

/// The list of `items` with `choice`'s focus and check, `rows` lines of
/// `row_h` reference px from `area`'s top: `.list` rows (gap 2).
pub fn choice_rows(
    f: &mut Frame,
    cx: &Cx,
    area: Rect,
    items: &[String],
    choice: &mut Choice,
    rows: usize,
    row_h: f32,
) -> Result<(), String> {
    let m = &cx.m;
    let (h, gap) = (m.px(row_h), m.row_gap);
    let first = choice.scroll.view(items.len(), 1, rows);
    let last = items.len().min(first + rows);
    for (n, i) in (first..last).enumerate() {
        let mut row = Row::new(&items[i]);
        row.focus = i == choice.scroll.focus;
        row.trail = if i == choice.selected {
            Trail::Check
        } else {
            Trail::None
        };
        let y = area.y() + n as i32 * (h + gap);
        ui::row(f, cx, Rect::new(area.x(), y, area.width(), h as u32), &row)?;
    }
    Ok(())
}

/// What the pickers draw under themselves: the wash of what plays, the
/// player's cover with `art` (S08f), the top bar, all behind the scrim.
fn backdrop(
    f: &mut Frame,
    cx: &Cx,
    wash: &mut Wash,
    asked: &mut Vec<PathBuf>,
    art: bool,
) -> Result<(), String> {
    let m = &cx.m;
    let square = m.class == Class::Square;
    let side = m.px(if square { 250. } else { 236. });
    asked.clear();
    let track = cx
        .now_playing
        .as_ref()
        .and_then(|s| s.item.as_ref())
        .map(|i| PathBuf::from(&i.path));
    asked.extend(track.clone());
    f.covers.request(asked, side as u32);
    draw_wash(wash, f, cx, track.as_deref())?;
    if art {
        // S08a's `.pl .art`: left of the info, or centered above it.
        let (top, bottom) = (m.top_h, m.h as i32 - m.foot_h);
        let rect = if square {
            Rect::new(
                (m.w as i32 - side) / 2,
                top + m.px(18.),
                side as u32,
                side as u32,
            )
        } else {
            Rect::new(
                m.pad,
                top + (bottom - top - side) / 2,
                side as u32,
                side as u32,
            )
        };
        let mark = ui::Icon::Svg(crate::screens::icons::MUSIC);
        ui::cover(
            f,
            cx,
            track.as_deref(),
            side as u32,
            rect,
            16. * m.scale,
            mark,
        )?;
    }
    chrome::top_bar(f, cx, Some(&cx.t("player.title.library")), "")?;
    let (w, h) = (m.w, m.h);
    f.fill(Rect::new(0, 0, w, h), 0., SCRIM)
}

/// The name of an equalizer choice (`EQ_OFF` or a preset id).
pub fn eq_name(cx: &Cx, id: &str) -> String {
    cx.t(&format!("player.eq.{id}"))
}

/// S08f: the equalizer.
pub struct Equalizer {
    choice: Choice,
    names: Vec<String>,
    language: String,
    wash: Wash,
    asked: Vec<PathBuf>,
    dirty: bool,
}

impl Equalizer {
    pub fn new(cx: &Cx) -> Self {
        let rows = Self::ids();
        let selected = rows.iter().position(|r| *r == cx.settings.eq).unwrap_or(0);
        Equalizer {
            choice: Choice::new(selected, rows.len()),
            names: Vec::new(),
            language: String::new(),
            wash: Wash::default(),
            asked: Vec::with_capacity(1),
            dirty: true,
        }
    }

    fn ids() -> Vec<&'static str> {
        std::iter::once(EQ_OFF).chain(EQ_PRESETS).collect()
    }

    /// "off" and the 18 preset ids, as listed.
    pub fn rows(&self) -> Vec<&'static str> {
        Self::ids()
    }

    pub fn focus(&self) -> usize {
        self.choice.scroll.focus
    }

    /// The gains of the focused choice (dB, 10 bands; flat when off).
    fn gains(&self) -> [f32; 10] {
        let id = Self::ids()[self.focus()];
        archr_playerd::eq::PRESETS
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.gains)
            .unwrap_or([0.; 10])
    }

    fn draw_curve(&self, f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
        let m = &cx.m;
        let caps = Style {
            face: Face::Semibold,
            size: m.small_px,
            color: cx.theme.text_secondary,
            tracking: (0.12 * f32::from(m.small_px) * 64.).round() as i16,
        };
        let name = self.names[self.focus()].to_uppercase();
        let caps_h = line_h(caps.size) as i32;
        ui::line(f, &name, caps, area.x(), area.y(), area.width() as i32)?;
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let small_h = line_h(small.size) as i32;
        let gap = m.px(8.);
        let hz_y = area.bottom() - small_h;
        ui::line_centered(f, "Hz", small, area.x(), hz_y, area.width() as i32)?;
        // `.bands`: ten columns (gap 6), each a track over its label.
        let top = area.y() + caps_h + gap;
        let bottom = hz_y - gap;
        let n = BAND_LABELS.len() as i32;
        let band_gap = m.px(6.);
        let band_w = (area.width() as i32 - band_gap * (n - 1)) as f32 / n as f32;
        let track_bottom = bottom - small_h - m.px(6.);
        let track_h = (track_bottom - top).max(1);
        let (tw, knob) = (m.px(6.), m.px(16.));
        let lw = (band_w + band_gap as f32).floor() as i32;
        let accent = cx.theme.highlight_bg;
        for (i, (label, gain)) in BAND_LABELS.iter().zip(self.gains()).enumerate() {
            let x = area.x() + (i as f32 * (band_w + band_gap as f32)).round() as i32;
            let mid_x = x + (band_w / 2.).round() as i32;
            let track = Rect::new(mid_x - tw / 2, top, tw as u32, track_h as u32);
            f.fill(track, 3. * m.scale, white(0x24))?;
            let v = (50. + gain * PCT_PER_DB).clamp(0., 100.);
            let y_of = |pct: f32| track_bottom - (pct / 100. * track_h as f32).round() as i32;
            let (y_mid, y_v) = (y_of(50.), y_of(v));
            if y_v != y_mid {
                let (y0, y1) = (y_v.min(y_mid), y_v.max(y_mid));
                f.fill(
                    Rect::new(track.x(), y0, tw as u32, (y1 - y0) as u32),
                    3. * m.scale,
                    accent,
                )?;
            }
            f.fill(ui::square(mid_x, y_v, knob), knob as f32 / 2., white(0xFF))?;
            f.text(
                label,
                small,
                // As wide as the band and its gap: "600" can be wider
                // than a band, and the mock-up lets it spill over.
                Rect::new(
                    mid_x - lw / 2,
                    track_bottom + m.px(6.),
                    lw as u32,
                    small_h as u32,
                ),
                Align::Center,
            )?;
        }
        Ok(())
    }
}

impl Screen for Equalizer {
    fn id(&self) -> ScreenId {
        ScreenId::S08f
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let ids = Self::ids();
        if self.choice.input(b, ids.len()) {
            return Nav::Stay;
        }
        match b {
            Button::A => {
                let id = ids[self.focus()];
                cx.settings.eq = id.to_owned();
                let preset = cx.settings.eq_preset().to_owned();
                crate::screens::command(cx, Command::SetEq { preset });
                cx.save_settings();
                Nav::Pop
            }
            Button::B => Nav::Pop,
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        if self.language != cx.i18n.language() || self.names.is_empty() {
            self.language = cx.i18n.language().to_owned();
            self.names = Self::ids().iter().map(|id| eq_name(cx, id)).collect();
        }
        backdrop(f, cx, &mut self.wash, &mut self.asked, true)?;
        let m = cx.m;
        let s = m.scale;
        let square = m.class == Class::Square;
        // `.eqp`: centered, 2 % above the middle.
        let (w, h) = if square { (600., 420.) } else { (560., 330.) };
        let (pw, ph) = (m.px(w), m.px(h));
        let x = (m.w as i32 - pw) / 2;
        let y = ((m.h as f32 - h * s) / 2. - 0.02 * h * s).round() as i32;
        let panel = Rect::new(x, y, pw as u32, ph as u32);
        f.panel(panel, 26. * s, (EQ_FILL, white(0x26), Some(white(0x33))))?;
        let pad = m.px(16.);
        let inner = Rect::new(
            x + pad,
            y + pad,
            (pw - 2 * pad) as u32,
            (ph - 2 * pad) as u32,
        );
        // The list column (200) and its title (`.h2`).
        let col_w = m.px(200.);
        let h2 = style(
            Face::Semibold,
            ((18. * s - 0.01).ceil() as u16).max(1),
            cx.theme.text,
        );
        let title_h = ui::line(f, &cx.t("player.opt.eq"), h2, inner.x(), inner.y(), col_w)?;
        let list_top = inner.y() + title_h + m.px(6.);
        let pitch = m.px(36.) + m.row_gap;
        let rows = (((inner.bottom() + m.px(8.) - list_top + m.row_gap) / pitch).max(1)) as usize;
        choice_rows(
            f,
            cx,
            Rect::new(inner.x(), list_top, col_w as u32, 1),
            &self.names,
            &mut self.choice,
            rows,
            36.,
        )?;
        let cx0 = inner.x() + col_w + pad;
        let curve = Rect::new(
            cx0,
            inner.y(),
            (inner.right() - cx0).max(1) as u32,
            inner.height(),
        );
        self.draw_curve(f, cx, curve)?;
        chrome::footer_with(f, cx, EQ_HINTS, false)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        EQ_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}

/// S08g: the sleep timer.
pub struct SleepTimer {
    choice: Choice,
    action: SleepAction,
    wash: Wash,
    asked: Vec<PathBuf>,
    dirty: bool,
}

impl SleepTimer {
    pub fn new(cx: &Cx) -> Self {
        let selected = SLEEP_MINUTES
            .iter()
            .position(|v| *v == cx.settings.sleep_minutes)
            .unwrap_or(0);
        SleepTimer {
            choice: Choice::new(selected, SLEEP_MINUTES.len()),
            action: cx.settings.sleep_action,
            wash: Wash::default(),
            asked: Vec::with_capacity(1),
            dirty: true,
        }
    }

    /// KPlayer's seven values, minutes (0 = off).
    pub fn values() -> &'static [u32] {
        &SLEEP_MINUTES
    }

    pub fn action(&self) -> SleepAction {
        self.action
    }

    pub fn focus(&self) -> usize {
        self.choice.scroll.focus
    }
}

/// "Desativado" or "30 minutos".
pub fn sleep_label(cx: &Cx, minutes: u32) -> String {
    if minutes == 0 {
        cx.t("player.sleep.off")
    } else {
        cx.i18n.plural(
            "player.sleep.minutes",
            f64::from(minutes),
            &[("count", &minutes.to_string())],
        )
    }
}

impl Screen for SleepTimer {
    fn id(&self) -> ScreenId {
        ScreenId::S08g
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.choice.input(b, SLEEP_MINUTES.len()) {
            return Nav::Stay;
        }
        match b {
            Button::Left => self.action = SleepAction::Pause,
            Button::Right => self.action = SleepAction::PowerOff,
            Button::A => {
                let minutes = SLEEP_MINUTES[self.focus()];
                cx.settings.sleep_minutes = minutes;
                let changed = cx.settings.sleep_action != self.action;
                cx.settings.sleep_action = self.action;
                crate::screens::command(
                    cx,
                    Command::SetSleep {
                        minutes,
                        action: self.action,
                    },
                );
                if changed {
                    cx.save_settings();
                }
                return Nav::Pop;
            }
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        backdrop(f, cx, &mut self.wash, &mut self.asked, false)?;
        let m = cx.m;
        let s = m.scale;
        // `.dialog` (380 wide): title, four rows (max-height 200), the
        // action's segmented switch.
        const ROWS: usize = 4;
        let pad = m.px(22.);
        let gap = m.px(12.);
        let dt = Style {
            face: Face::Bold,
            size: ((19. * s - 0.01).ceil() as u16).max(1),
            color: cx.theme.text,
            tracking: (-0.01 * 19. * s * 64.).round() as i16,
        };
        // `.dt` has the font's normal line height (about 1.2).
        let dt_h = (19. * 1.2 * s).round() as i32;
        let row_h = m.px(38.);
        let list_h = ROWS as i32 * row_h + (ROWS as i32 - 1) * m.row_gap;
        let seg_h = m.px(36.);
        let w = m.px(380.);
        let h = pad + dt_h + gap + list_h + gap + seg_h + m.px(20.);
        let x = (m.w as i32 - w) / 2;
        let y = (m.h as i32 - h) / 2;
        f.panel(
            Rect::new(x, y, w as u32, h as u32),
            26. * s,
            (DIALOG_FILL, white(0x26), Some(white(0x33))),
        )?;
        let inner_w = w - 2 * pad;
        let lh = line_h(dt.size) as i32;
        ui::line_centered(
            f,
            &cx.t("player.opt.sleep"),
            dt,
            x + pad,
            y + pad + dt_h / 2 - lh / 2,
            inner_w,
        )?;
        let list_top = y + pad + dt_h + gap;
        let labels: Vec<String> = SLEEP_MINUTES.iter().map(|v| sleep_label(cx, *v)).collect();
        choice_rows(
            f,
            cx,
            Rect::new(x + pad, list_top, inner_w as u32, 1),
            &labels,
            &mut self.choice,
            ROWS,
            38.,
        )?;
        // `.seg`: two halves, the chosen one lit.
        let seg = Rect::new(
            x + pad,
            list_top + list_h + gap,
            inner_w as u32,
            seg_h as u32,
        );
        f.fill(
            seg,
            16. * s,
            Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 0x40,
            },
        )?;
        let (sp, sg) = (m.px(3.), m.px(3.));
        let half = (inner_w - 2 * sp - sg) / 2;
        let opts = [
            (SleepAction::Pause, cx.t("player.sleep.pause")),
            (SleepAction::PowerOff, cx.t("player.sleep.power_off")),
        ];
        for (i, (action, label)) in opts.iter().enumerate() {
            let r = Rect::new(
                seg.x() + sp + i as i32 * (half + sg),
                seg.y() + sp,
                half as u32,
                (seg_h - 2 * sp) as u32,
            );
            let on = *action == self.action;
            if on {
                f.fill(r, 13. * s, white(0x2E))?;
            }
            let st = style(
                Face::Semibold,
                m.hint_px,
                if on {
                    cx.theme.text
                } else {
                    cx.theme.text_secondary
                },
            );
            let lh = line_h(st.size) as i32;
            f.text(
                label,
                st,
                Rect::new(r.x(), r.center().y() - lh / 2, r.width(), lh as u32),
                Align::Center,
            )?;
        }
        chrome::footer_with(f, cx, SLEEP_HINTS, false)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        SLEEP_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}
