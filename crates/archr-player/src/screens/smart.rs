//! Casa Smart (plan 5, Task 16; F025, F118, F119, F122): the Smart Life
//! account's devices over the daemon's Tuya backend.
//!
//! * S18a (`s18a-casa`, controls `smart`): the devices in a grid, three a
//!   row (two on a square screen), under the tabs Todos, Luzes, Tomadas,
//!   Clima and Sensores (L1/R1). A toggles the device's power, X opens
//!   its settings (S18b; with no devices the code, S18c), Y asks the list
//!   again, L2 opens the code (S18c) and R2 asks "Sair da conta?".
//! * S18b (`s18b-dispositivo`, `device`): Ligada, Brilho (A/C:
//!   Temperatura), Cor da luz, Desligar em and Mostrar no Mini-Player;
//!   what the device lacks is not shown. ← → adjust.
//! * S18c (`s18c-codigo`, `smartCode`): the Smart Life user code typed on
//!   the console; START makes the QR.
//! * S18d (`s18d-qr`, `smartQr`): the QR to scan in the Smart Life app.
//!
//! Everything goes through the daemon (`archr-playerd`): the screens send
//! commands and read `Snapshot.tuya`, never a token and never the network.
//! A command shows its result at once and goes back when the daemon says
//! it failed. Every failure names the step in plain words and points to
//! "Enviar relatório" (the daemon logs each step, without secrets).
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::screens::icons;
use crate::screens::radio::{SPIN_EVERY, SPIN_FRAMES};
use crate::screens::spotify::{
    draw_lines, h1, key_keyboard_with, lines, qr, rgb, spinner, sub, text_at, tpx, KeyLook,
};
use crate::screens::ui::{self, Ask, Row, Scroll};
use crate::screens::Open;
use archr_player_proto::{Command, TuyaCategory, TuyaFail, TuyaInfo, TuyaRow, TuyaSet, TuyaState};
use archr_playerd::tuya::{valid_user_code, PANEL_PATH};
use archr_ui::keyboard::{Keyboard, Mode};
use archr_ui::kit::{Align, Face, Glyph, Rgba};
use sdl2::rect::Rect;
use std::time::{Duration, Instant};

/// The grid's tabs: the catalog key and the category each shows (Todos
/// shows every one, `Other` included).
const FILTERS: [(&str, Option<TuyaCategory>); 5] = [
    ("player.smart.tab_all", None),
    ("player.smart.tab_lights", Some(TuyaCategory::Light)),
    ("player.smart.tab_plugs", Some(TuyaCategory::Plug)),
    ("player.smart.tab_climate", Some(TuyaCategory::Climate)),
    ("player.smart.tab_sensors", Some(TuyaCategory::Sensor)),
];

/// "Desligar em": off, then 15, 30, 60 and 120 minutes.
const TIMERS: [u32; 5] = [0, 900, 1800, 3600, 7200];
/// Brightness moves 10 % a step, from 10 % (a lamp does not go dark by
/// dimming: that is "Ligada") to 100 %.
const BRIGHT_STEP: i32 = 100;
const BRIGHT_MIN: i32 = 100;
const BRIGHT_MAX: i32 = 1000;
/// The colour temperature moves 10 % of its range a step.
const COLOR_STEP: i32 = 100;
const COLOR_MAX: i32 = 1000;
/// The A/C's target, in degrees.
const AC_MIN: i32 = 16;
const AC_MAX: i32 = 30;
/// How long a command shown before the daemon answers may wait: past it
/// the row goes back and the step is said (curl's own limits are shorter).
const COMMAND_WAIT: Duration = Duration::from_secs(7);

const GRID_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.turn_on"),
    (Hint::X, "player.hint.settings"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::L1R1, "player.hint.filter"),
    (Hint::B, "player.hint.back"),
];
const DEVICE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.toggle"),
    (Hint::LR, "player.hint.adjust"),
    (Hint::B, "player.hint.back"),
];
/// A does nothing on the sliders and the temperature: not named there.
const DEVICE_ADJUST_HINTS: &[(Hint, &str)] = &[
    (Hint::LR, "player.hint.adjust"),
    (Hint::B, "player.hint.back"),
];
const CODE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::Start, "player.hint.make_qr"),
    (Hint::B, "player.hint.back"),
];
const QR_HINTS: &[(Hint, &str)] = &[(Hint::B, "player.hint.back")];
const RETRY_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.retry"),
    (Hint::B, "player.hint.back"),
];

/// The smart-home part of the daemon's last state.
fn info(cx: &Cx) -> Option<&TuyaInfo> {
    cx.now_playing.as_ref().and_then(|s| s.tuya.as_ref())
}

/// What the home's card opens: the code (S18c) once the daemon has said
/// there is no account, else the devices (S18a, which asks the daemon
/// itself and moves to S18c if there is none).
pub fn entry(cx: &Cx) -> ScreenId {
    match info(cx) {
        Some(i) if i.state == TuyaState::NotLinked => ScreenId::S18c,
        _ => ScreenId::S18a,
    }
}

/// The home card's second line: how many devices the daemon listed, "link
/// the account" when it has none, else what the section is for.
pub fn home_sub(cx: &Cx) -> String {
    match info(cx) {
        Some(i) if i.state == TuyaState::NotLinked => cx.t("player.smart.link_title"),
        Some(i) if !i.rows.is_empty() => cx.i18n.plural(
            "player.count.devices",
            i.rows.len() as f64,
            &[("count", &i.rows.len().to_string())],
        ),
        _ => cx.t("player.home.smart_sub"),
    }
}

/// The tint of Casa Smart's tiles (the home card's purple).
const PURPLE: Rgba = rgb(0xBF, 0x5A, 0xF2);
/// A lit tile (`.dv.on`): its fill, its icon's disc and its inks.
const LIT_FILL: Rgba = Rgba {
    r: 0xF5,
    g: 0xF5,
    b: 0xF7,
    a: 0xEB,
};
const LIT_DISC: Rgba = rgb(0xFF, 0xD6, 0x0A);
const LIT_INK: Rgba = rgb(0x11, 0x11, 0x11);
const LIT_SUB: Rgba = Rgba {
    r: 0x3C,
    g: 0x3C,
    b: 0x43,
    a: 0xB3,
};
/// The dark gap between a lit tile and its ring (`box-shadow 0 0 0 3 #07070A`).
const GAP_INK: Rgba = rgb(0x07, 0x07, 0x0A);

fn icon_of(c: TuyaCategory) -> &'static str {
    match c {
        TuyaCategory::Light => icons::LIGHTBULB,
        TuyaCategory::Plug => icons::PLUG,
        TuyaCategory::Climate => icons::AIR_VENT,
        TuyaCategory::Sensor => icons::THERMOMETER,
        TuyaCategory::Other => icons::DOOR_OPEN,
    }
}

/// A tile's second line: "Sala · 80%", "Quarto · desligado".
fn tile_sub(cx: &Cx, r: &TuyaRow) -> String {
    let status = if !r.online {
        cx.t("player.smart.offline")
    } else if !r.state.is_empty() {
        r.state.clone()
    } else {
        match r.on {
            Some(true) => cx.t("player.smart.on"),
            Some(false) => cx.t("player.smart.off"),
            None => String::new(),
        }
    };
    match (r.room.is_empty(), status.is_empty()) {
        (false, false) => format!("{} · {}", r.room, status),
        (false, true) => r.room.clone(),
        (true, _) => status,
    }
}

/// The step a failure happened in, in plain words (the catalog's).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// Asking Tuya for the QR.
    Qr,
    /// The QR was shown and the phone's confirmation failed.
    Confirm,
    /// Listing the devices.
    List,
    /// A command to a device.
    Command,
}

impl Step {
    fn key(self) -> &'static str {
        match self {
            Step::Qr => "player.smart.step_qr",
            Step::Confirm => "player.smart.step_confirm",
            Step::List => "player.smart.step_list",
            Step::Command => "player.smart.step_cmd",
        }
    }
}

fn cause_key(e: TuyaFail) -> &'static str {
    match e {
        TuyaFail::Network => "player.smart.cause_network",
        TuyaFail::Format => "player.smart.cause_format",
        TuyaFail::Region => "player.smart.cause_region",
        TuyaFail::BadUserCode => "player.smart.cause_code",
        _ => "player.smart.cause_api",
    }
}

/// The toast of a failure: the step and where to send the diagnosis.
fn fail_toast(cx: &Cx, step: Step) -> String {
    cx.i18n
        .format("player.smart.fail_toast", &[("step", &cx.t(step.key()))])
}

/// How to send a report (the daemon's log is part of it).
fn guide(cx: &Cx) -> String {
    cx.t("player.smart.report_guide")
}

/// The words a screen keeps for a failure: step, cause, how to report.
fn fail_screen(cx: &Cx, step: Step, e: TuyaFail) -> String {
    cx.i18n.format(
        "player.smart.fail_screen",
        &[
            ("step", &cx.t(step.key())),
            ("cause", &cx.t(cause_key(e))),
            ("guide", &guide(cx)),
        ],
    )
}

/// A ring of `width` reference px of `color` outside `rect`.
fn ring_of(
    f: &mut Frame,
    cx: &Cx,
    rect: Rect,
    radius: f32,
    width: f32,
    color: Rgba,
) -> Result<(), String> {
    let w = (width * cx.m.scale).round().max(1.);
    let grow = w as i32;
    let outer = Rect::new(
        rect.x() - grow,
        rect.y() - grow,
        rect.width() + 2 * grow as u32,
        rect.height() + 2 * grow as u32,
    );
    let radius = f.radius(outer, radius + w);
    f.shapes.ring(f.canvas, outer, radius, w, color)
}

fn ring_color(cx: &Cx) -> Rgba {
    cx.theme
        .focus_ring
        .as_ref()
        .map(|r| r.color)
        .unwrap_or(cx.theme.text)
}

/// A device row of S18b.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DevRow {
    Power,
    Bright,
    Temp,
    Color,
    Timer,
    Panel,
}

impl DevRow {
    fn key(self) -> &'static str {
        match self {
            DevRow::Power => "player.smart.row_power",
            DevRow::Bright => "player.smart.row_bright",
            DevRow::Temp => "player.smart.row_temp",
            DevRow::Color => "player.smart.row_color",
            DevRow::Timer => "player.smart.row_timer",
            DevRow::Panel => "player.smart.row_panel",
        }
    }
}

/// The rows a device has: what it lacks is not shown.
fn dev_rows(r: &TuyaRow) -> Vec<DevRow> {
    let mut rows = Vec::new();
    if r.on.is_some() {
        rows.push(DevRow::Power);
    }
    if r.bright.is_some() {
        rows.push(DevRow::Bright);
    }
    if r.ac_set.is_some() {
        rows.push(DevRow::Temp);
    }
    if r.color_temp.is_some() {
        rows.push(DevRow::Color);
    }
    if r.countdown.is_some() {
        rows.push(DevRow::Timer);
    }
    rows.push(DevRow::Panel);
    rows
}

/// The brightness `dir` steps (±1) from `v`, on the 10 % steps.
fn bright_step(v: u16, dir: i32) -> u16 {
    let base = ((i32::from(v) + 50) / BRIGHT_STEP * BRIGHT_STEP).clamp(BRIGHT_MIN, BRIGHT_MAX);
    (base + dir * BRIGHT_STEP).clamp(BRIGHT_MIN, BRIGHT_MAX) as u16
}

/// The timer's step `dir` (±1) from `secs` left: the first step at or
/// above what is left is where it stands (a countdown of 1 h 59 min sits
/// on 120 min), and the steps go round.
fn timer_step(secs: u32, dir: i32) -> u32 {
    let at = TIMERS
        .iter()
        .position(|&t| t >= secs)
        .unwrap_or(TIMERS.len() - 1) as i32;
    TIMERS[(at + dir).rem_euclid(TIMERS.len() as i32) as usize]
}

/// What a command changes in the row it is for, to show it before the
/// daemon answers.
fn apply(r: &mut TuyaRow, set: TuyaSet) {
    match set {
        TuyaSet::Power { on } => r.on = Some(on),
        TuyaSet::Bright { value } => {
            r.bright = Some(value);
            // A lit lamp's line is its brightness.
            if r.state.ends_with('%') {
                r.state = format!("{}%", value / 10);
            }
        }
        TuyaSet::ColorTemp { value } => r.color_temp = Some(value),
        TuyaSet::AcTemp { value } => r.ac_set = Some(value),
        TuyaSet::Timer { secs } => r.countdown = Some(secs),
    }
}

/// The panel file's hidden ids, as the daemon reads them (`{"hidden":[..]}`).
fn read_hidden(path: &std::path::Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    v["hidden"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Writes the panel file (a temp file renamed over the old one).
fn write_hidden(path: &std::path::Path, hidden: &[String]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let text = serde_json::to_vec(&serde_json::json!({ "hidden": hidden }))
        .map_err(std::io::Error::other)?;
    let write = || -> std::io::Result<()> {
        let mut out = std::fs::File::create(&tmp)?;
        out.write_all(&text)?;
        out.write_all(b"\n")?;
        out.sync_all()
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, path)
}

// --------------------------------------------------------------- S18a, S18b

/// S18a (the devices) and S18b (one device's settings).
pub struct SmartScreen {
    id: ScreenId,
    /// S18b's device (its id).
    device: Option<String>,
    /// The rows as shown: the daemon's, with a command's result on top
    /// until the daemon answers.
    rows: Vec<TuyaRow>,
    /// What the daemon said last, as this screen took it.
    seen: Option<TuyaInfo>,
    /// What the daemon had said when the screen opened: until it says
    /// something else, a failure in it is old news.
    stale: Option<TuyaInfo>,
    state: Option<TuyaState>,
    filter: usize,
    scroll: Scroll,
    dev_focus: usize,
    /// The words of the last failure, kept on screen (the toast points
    /// here) until the list is asked again.
    fail: Option<String>,
    /// "Sair da conta?" is open, its action focused.
    asking: Option<bool>,
    /// A command is on its way: the daemon's answer is about it.
    after_set: bool,
    /// When the oldest unanswered command was sent, and how long to wait.
    sent_at: Option<Instant>,
    wait: Duration,
    dirty: bool,
}

impl SmartScreen {
    /// S18a, or S18b for the device `Open::SmartDevice` names (the first
    /// one without it).
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let device = if id == ScreenId::S18b {
            match cx.pending.take() {
                Some(Open::SmartDevice(d)) => Some(d),
                other => {
                    cx.pending = other;
                    info(cx).and_then(|i| i.rows.first().map(|r| r.id.clone()))
                }
            }
        } else {
            None
        };
        let mut s = SmartScreen {
            id,
            device,
            // What the daemon has said so far; `poll` acts on it.
            rows: info(cx).map(|i| i.rows.clone()).unwrap_or_default(),
            seen: None,
            stale: info(cx).cloned(),
            state: info(cx).map(|i| i.state.clone()),
            filter: 0,
            scroll: Scroll::default(),
            dev_focus: 0,
            fail: None,
            asking: None,
            after_set: false,
            sent_at: None,
            wait: COMMAND_WAIT,
            dirty: true,
        };
        if id == ScreenId::S18a {
            // Cheap while the daemon's list is fresh (under 30 s).
            s.ask_list(cx, false);
        } else if let Some(r) = s.row() {
            // The page opens on what is adjusted most: the brightness, or
            // the A/C's temperature (the mock-up's focus), else the first.
            s.dev_focus = dev_rows(r)
                .iter()
                .position(|d| matches!(d, DevRow::Bright | DevRow::Temp))
                .unwrap_or(0);
        }
        s
    }

    fn ask_list(&mut self, cx: &mut Cx, refresh: bool) {
        if let Err(e) = cx.daemon.send(Command::TuyaList { refresh }) {
            log::warn!("Archer Player: Casa Smart: {e}");
            cx.say(cx.t("player.daemon.away"));
        }
    }

    /// How long an unanswered command waits (tests shorten it).
    pub fn set_command_timeout(&mut self, d: Duration) {
        self.wait = d;
    }

    pub fn rows(&self) -> &[TuyaRow] {
        &self.rows
    }

    pub fn filter(&self) -> usize {
        self.filter
    }

    /// The indexes of the rows the tab shows.
    fn shown(&self) -> Vec<usize> {
        let want = FILTERS[self.filter].1;
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| want.is_none_or(|c| r.category == c))
            .map(|(i, _)| i)
            .collect()
    }

    /// The names of the devices the tab shows.
    pub fn visible(&self) -> Vec<&str> {
        self.shown()
            .into_iter()
            .map(|i| self.rows[i].name.as_str())
            .collect()
    }

    /// The device under the focus (S18a), or S18b's.
    pub fn focused(&self) -> Option<&TuyaRow> {
        if self.id == ScreenId::S18b {
            return self.row();
        }
        self.shown()
            .get(self.scroll.focus)
            .and_then(|&i| self.rows.get(i))
    }

    /// S18b's device.
    pub fn row(&self) -> Option<&TuyaRow> {
        let id = self.device.as_deref()?;
        self.rows.iter().find(|r| r.id == id)
    }

    /// The failure's words, with how to send a report.
    pub fn fail_message(&self, _cx: &Cx) -> Option<&str> {
        self.fail.as_deref()
    }

    pub fn asking(&self) -> bool {
        self.asking.is_some()
    }

    pub fn device_focus(&self) -> usize {
        self.dev_focus
    }

    /// S18b's title: the device's name.
    pub fn title(&self) -> String {
        self.row().map(|r| r.name.clone()).unwrap_or_default()
    }

    /// The titles of S18b's rows.
    pub fn device_rows(&self, cx: &Cx) -> Vec<String> {
        self.row()
            .map(|r| dev_rows(r).iter().map(|d| cx.t(d.key())).collect())
            .unwrap_or_default()
    }

    /// What S18b's row called `title` holds: "on", "off" for a switch,
    /// else its value as drawn.
    pub fn value_of(&self, cx: &Cx, title: &str) -> String {
        let Some(r) = self.row() else {
            return String::new();
        };
        let Some(row) = dev_rows(r).into_iter().find(|d| cx.t(d.key()) == title) else {
            return String::new();
        };
        self.dev_value(cx, r, row)
    }

    fn dev_value(&self, cx: &Cx, r: &TuyaRow, row: DevRow) -> String {
        let hidden = r.hidden;
        match row {
            DevRow::Power => if r.on == Some(true) { "on" } else { "off" }.to_owned(),
            DevRow::Panel => if hidden { "off" } else { "on" }.to_owned(),
            DevRow::Bright => format!("{}%", r.bright.unwrap_or(0) / 10),
            DevRow::Temp => format!("{} °C", r.ac_set.unwrap_or(0)),
            DevRow::Color => format!("{}%", r.color_temp.unwrap_or(0) / 10),
            DevRow::Timer => match r.countdown.unwrap_or(0) {
                0 => cx.t("player.smart.timer_off"),
                secs => cx.i18n.format(
                    "player.smart.minutes",
                    &[("n", &secs.div_ceil(60).to_string())],
                ),
            },
        }
    }

    /// Takes what the daemon said; the way out when it says there is no
    /// account.
    fn sync(&mut self, cx: &mut Cx) -> Nav {
        let Some(now) = info(cx).cloned() else {
            return Nav::Stay;
        };
        if self.seen.as_ref() == Some(&now) {
            return Nav::Stay;
        }
        let old = self.stale.as_ref() == Some(&now);
        if !old {
            self.stale = None;
        }
        self.seen = Some(now.clone());
        self.sent_at = None;
        // What the daemon holds is the truth: a command shown before it
        // answered goes back here if it was refused.
        self.rows = now.rows.clone();
        self.state = Some(now.state.clone());
        self.dirty = true;
        match now.state {
            TuyaState::NotLinked => return Nav::Replace(ScreenId::S18c),
            TuyaState::Failed { .. } if old => {}
            TuyaState::Failed { .. } => {
                let step = if self.after_set {
                    Step::Command
                } else {
                    Step::List
                };
                if let TuyaState::Failed { error } = &now.state {
                    self.fail = Some(fail_screen(cx, step, *error));
                }
                cx.say(fail_toast(cx, step));
                if self.after_set {
                    // The daemon says Failed until it publishes again; ask
                    // it to, so a second failure is a change we will see.
                    self.ask_list(cx, false);
                }
                self.after_set = false;
            }
            TuyaState::Ready => self.after_set = false,
            TuyaState::Loading => self.fail = None,
            TuyaState::Linking { .. } => {}
        }
        self.keep_in_range();
        Nav::Stay
    }

    fn keep_in_range(&mut self) {
        let n = self.shown().len();
        self.scroll.clamp(n);
        let rows = self
            .row()
            .map(|r| dev_rows(r).len())
            .unwrap_or(1)
            .saturating_sub(1);
        self.dev_focus = self.dev_focus.min(rows);
    }

    /// A command: its result shown now, the daemon told, and put back if
    /// the daemon cannot be reached.
    fn command(&mut self, cx: &mut Cx, id: &str, set: TuyaSet) {
        let before = self.rows.clone();
        if let Some(r) = self.rows.iter_mut().find(|r| r.id == id) {
            apply(r, set);
        }
        self.dirty = true;
        match cx.daemon.send(Command::TuyaSet {
            device: id.to_owned(),
            set,
        }) {
            Ok(()) => {
                self.after_set = true;
                self.sent_at.get_or_insert_with(Instant::now);
            }
            Err(e) => {
                log::warn!("Archer Player: Casa Smart: {e}");
                self.rows = before;
                cx.say(cx.t("player.daemon.away"));
            }
        }
    }

    fn power(&mut self, cx: &mut Cx, id: &str) {
        let Some(r) = self.rows.iter().find(|r| r.id == id) else {
            return;
        };
        let Some(on) = r.on else {
            return;
        };
        if !r.online {
            let name = r.name.clone();
            cx.say(
                cx.i18n
                    .format("player.smart.is_offline", &[("name", &name)]),
            );
            return;
        }
        self.command(cx, id, TuyaSet::Power { on: !on });
    }

    /// ← → (or A) on S18b's focused row.
    fn adjust(&mut self, cx: &mut Cx, dir: i32, by_a: bool) {
        let Some(r) = self.row().cloned() else {
            return;
        };
        let Some(&row) = dev_rows(&r).get(self.dev_focus) else {
            return;
        };
        let id = r.id.clone();
        match row {
            DevRow::Power => self.power(cx, &id),
            DevRow::Panel => self.toggle_panel(cx, &id, !r.hidden),
            // A moves forward only on the choices that cycle.
            DevRow::Bright | DevRow::Color | DevRow::Temp if by_a => {}
            DevRow::Bright => {
                let value = bright_step(r.bright.unwrap_or(BRIGHT_MIN as u16), dir);
                if Some(value) != r.bright {
                    self.command(cx, &id, TuyaSet::Bright { value });
                }
            }
            DevRow::Color => {
                let at = i32::from(r.color_temp.unwrap_or(0));
                let value = (at + dir * COLOR_STEP).clamp(0, COLOR_MAX) as u16;
                if Some(value) != r.color_temp {
                    self.command(cx, &id, TuyaSet::ColorTemp { value });
                }
            }
            DevRow::Temp => {
                let at = i32::from(r.ac_set.unwrap_or(AC_MIN as u8));
                let value = (at + dir).clamp(AC_MIN, AC_MAX) as u8;
                if Some(value) != r.ac_set {
                    self.command(cx, &id, TuyaSet::AcTemp { value });
                }
            }
            DevRow::Timer => {
                let secs = timer_step(r.countdown.unwrap_or(0), dir);
                self.command(cx, &id, TuyaSet::Timer { secs });
            }
        }
    }

    /// Mostrar no Mini-Player: the choice is the panel file's (the daemon
    /// reads it when it publishes the rows), asked to publish again.
    fn toggle_panel(&mut self, cx: &mut Cx, id: &str, hide: bool) {
        let path = cx.at(PANEL_PATH);
        let mut hidden = read_hidden(&path);
        hidden.retain(|h| h != id);
        if hide {
            hidden.push(id.to_owned());
        }
        if let Err(e) = write_hidden(&path, &hidden) {
            log::warn!(
                "Archer Player: Casa Smart: {}: {}",
                path.display(),
                e.kind()
            );
            cx.say(cx.t("player.smart.panel_failed"));
            return;
        }
        if let Some(r) = self.rows.iter_mut().find(|r| r.id == id) {
            r.hidden = hide;
        }
        self.dirty = true;
        self.ask_list(cx, false);
    }

    fn grid_cols(cx: &Cx) -> usize {
        if cx.m.class == Class::Square {
            2
        } else {
            3
        }
    }

    fn grid_input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let n = self.shown().len();
        let cols = Self::grid_cols(cx) as isize;
        match b {
            Button::Left => {
                self.scroll.step(n, -1);
            }
            Button::Right => {
                self.scroll.step(n, 1);
            }
            Button::Up => {
                self.scroll.step(n, -cols);
            }
            Button::Down => {
                self.scroll.step(n, cols);
            }
            Button::L | Button::R => {
                let len = FILTERS.len();
                self.filter = (self.filter + if b == Button::R { 1 } else { len - 1 }) % len;
                self.scroll = Scroll::default();
            }
            Button::A => {
                if let Some(id) = self.focused().map(|r| r.id.clone()) {
                    self.power(cx, &id);
                }
            }
            Button::X => {
                return match self.focused().map(|r| r.id.clone()) {
                    Some(id) => {
                        cx.pending = Some(Open::SmartDevice(id));
                        Nav::Push(ScreenId::S18b)
                    }
                    None if self.rows.is_empty() => Nav::Replace(ScreenId::S18c),
                    None => Nav::Stay,
                };
            }
            Button::Y => {
                self.fail = None;
                self.ask_list(cx, true);
            }
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn device_input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let n = self.row().map(|r| dev_rows(r).len()).unwrap_or(1).max(1);
        match b {
            Button::Up => self.dev_focus = (self.dev_focus + n - 1) % n,
            Button::Down => self.dev_focus = (self.dev_focus + 1) % n,
            Button::Left => self.adjust(cx, -1, false),
            Button::Right => self.adjust(cx, 1, false),
            Button::A => self.adjust(cx, 1, true),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn ask_input(&mut self, b: Button, cx: &mut Cx, ok: bool) -> Nav {
        match b {
            Button::Left | Button::Right | Button::L | Button::R => self.asking = Some(!ok),
            Button::A if ok => {
                self.asking = None;
                if let Err(e) = cx.daemon.send(Command::TuyaForget) {
                    log::warn!("Archer Player: Casa Smart: {e}");
                    cx.say(cx.t("player.daemon.away"));
                }
            }
            Button::A | Button::B => self.asking = None,
            _ => {}
        }
        Nav::Stay
    }
}

impl Screen for SmartScreen {
    fn id(&self) -> ScreenId {
        self.id
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if let Some(ok) = self.asking {
            return self.ask_input(b, cx, ok);
        }
        if self.id == ScreenId::S18b {
            self.device_input(b, cx)
        } else {
            self.grid_input(b, cx)
        }
    }

    fn trigger(&mut self, t: Trigger, _cx: &mut Cx) -> Nav {
        if self.id != ScreenId::S18a || self.asking.is_some() {
            return Nav::Stay;
        }
        self.dirty = true;
        match t {
            Trigger::L2 => Nav::Replace(ScreenId::S18c),
            Trigger::R2 => {
                // Cancelar first: signing out is never one press.
                self.asking = Some(false);
                Nav::Stay
            }
        }
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let nav = self.sync(cx);
        if self.sent_at.is_some_and(|t| t.elapsed() >= self.wait) {
            // The daemon never answered: what it last said is the truth.
            self.sent_at = None;
            self.after_set = false;
            if let Some(seen) = &self.seen {
                self.rows = seen.rows.clone();
            }
            self.dirty = true;
            // No answer at all: the cause is the connection.
            self.fail = Some(fail_screen(cx, Step::Command, TuyaFail::Network));
            cx.say(fail_toast(cx, Step::Command));
        }
        nav
    }

    fn wake_at(&self) -> Option<Instant> {
        self.sent_at.map(|t| t + self.wait)
    }

    fn playback(&mut self, _cx: &Cx) {
        self.dirty = true;
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.asking.is_some() {
            ui::ASK_HINTS
        } else if self.id == ScreenId::S18b {
            match self
                .row()
                .and_then(|r| dev_rows(r).get(self.dev_focus).copied())
            {
                Some(DevRow::Bright | DevRow::Color | DevRow::Temp) => DEVICE_ADJUST_HINTS,
                _ => DEVICE_HINTS,
            }
        } else {
            GRID_HINTS
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = &cx.m;
        if self.id == ScreenId::S18b {
            let title = self.title();
            chrome::top_bar(f, cx, Some(&cx.t("player.home.smart")), &title)?;
            chrome::footer(f, cx, self.hints())?;
            self.draw_device(f, cx, (m.top_h, m.h as i32 - m.foot_h))?;
        } else {
            chrome::top_bar(
                f,
                cx,
                Some(&cx.t("player.crumb.home")),
                &cx.t("player.home.smart"),
            )?;
            let tabs: Vec<chrome::Tab> = FILTERS
                .iter()
                .map(|(k, _)| chrome::Tab::Text(cx.t(k)))
                .collect();
            let top = chrome::tabs(f, cx, &tabs, self.filter)?;
            chrome::footer(f, cx, self.hints())?;
            self.draw_grid(f, cx, (top, m.h as i32 - m.foot_h))?;
            if let Some(ok) = self.asking {
                ui::ask(
                    f,
                    cx,
                    &Ask {
                        glyph: Glyph::Power,
                        title: &cx.t("player.smart.logout_title"),
                        text: &cx.t("player.smart.logout_text"),
                        action: &cx.t("player.smart.logout_action"),
                    },
                    ok,
                )?;
            }
        }
        ui::toast(f, cx)
    }
}

impl SmartScreen {
    /// A centred message: the house, a title and a line (loading, no
    /// devices, a failure).
    fn draw_message(
        f: &mut Frame,
        cx: &Cx,
        (top, bottom): (i32, i32),
        title: &str,
        text: &str,
    ) -> Result<(), String> {
        let m = &cx.m;
        let icon = m.px(40.);
        let h2 = style(Face::Semibold, m.px(18.) as u16, cx.theme.text);
        let st = sub(cx);
        let width = (m.w as i32 - 2 * m.pad).min(m.px(440.));
        let body = lines(f, text, st, width, 4);
        let pitch = line_h(st.size) as i32;
        let gap = m.px(8.);
        let total = icon + gap + line_h(h2.size) as i32 + gap + pitch * body.len() as i32;
        let mut y = top + ((bottom - top) - total).max(0) / 2;
        let cxm = m.w as i32 / 2;
        f.svg(
            icons::HOUSE,
            ui::square(cxm, y + icon / 2, icon),
            cx.theme.muted,
        )?;
        y += icon + gap;
        text_at(
            f,
            title,
            h2,
            m.pad,
            y + line_h(h2.size) as i32 / 2,
            m.w as i32 - 2 * m.pad,
            Align::Center,
        )?;
        y += line_h(h2.size) as i32 + gap;
        draw_lines(
            f,
            &body,
            st,
            (cxm - width / 2, y),
            width,
            pitch,
            Align::Center,
        )?;
        Ok(())
    }

    /// S18a's body: the devices, or why there are none.
    fn draw_grid(
        &mut self,
        f: &mut Frame,
        cx: &Cx,
        (top, bottom): (i32, i32),
    ) -> Result<(), String> {
        let m = &cx.m;
        let shown = self.shown();
        if shown.is_empty() {
            return match &self.state {
                Some(TuyaState::Failed { error }) => Self::draw_message(
                    f,
                    cx,
                    (top, bottom),
                    &cx.t("player.smart.fail_title"),
                    &self
                        .fail
                        .clone()
                        .unwrap_or_else(|| fail_screen(cx, Step::List, *error)),
                ),
                Some(TuyaState::Ready) if self.rows.is_empty() => Self::draw_message(
                    f,
                    cx,
                    (top, bottom),
                    &cx.t("player.smart.empty"),
                    &cx.t("player.smart.empty_hint"),
                ),
                Some(TuyaState::Ready) => {
                    Self::draw_message(f, cx, (top, bottom), &cx.t("player.smart.empty_filter"), "")
                }
                _ => Self::draw_message(f, cx, (top, bottom), &cx.t("player.smart.loading"), ""),
            };
        }
        // A failure with the devices still there: its words (and how to
        // send a report) under the grid.
        let mut bottom = bottom;
        if let Some(text) = self.fail.clone() {
            let st = style(Face::Regular, m.small_px, cx.theme.warning);
            let body = lines(f, &text, st, m.w as i32 - 2 * m.pad, 3);
            let pitch = line_h(st.size) as i32;
            bottom -= pitch * body.len() as i32 + m.px(6.);
            draw_lines(
                f,
                &body,
                st,
                (m.pad, bottom + m.px(4.)),
                m.w as i32 - 2 * m.pad,
                pitch,
                Align::Left,
            )?;
        }
        let cols = Self::grid_cols(cx);
        let square = m.class == Class::Square;
        let row_h = m.px(if square { 104. } else { 96. });
        let gap = m.px(12.);
        let width = m.w as i32 - 2 * m.pad;
        let lines = (((bottom - top + gap) / (row_h + gap)).max(1)) as usize;
        let first = self.scroll.view(shown.len(), cols, lines);
        let cell = |c: usize| {
            let span = width - gap * (cols as i32 - 1);
            let x0 = span * c as i32 / cols as i32 + c as i32 * gap;
            let x1 = span * (c as i32 + 1) / cols as i32 + c as i32 * gap;
            (m.pad + x0, x1 - x0)
        };
        let mut focused = None;
        for (n, &i) in shown
            .iter()
            .enumerate()
            .skip(first * cols)
            .take(lines * cols)
        {
            let (line, col) = ((n / cols - first) as i32, n % cols);
            let (x, w) = cell(col);
            let rect = Rect::new(x, top + line * (row_h + gap), w as u32, row_h as u32);
            if n == self.scroll.focus {
                focused = Some((i, rect));
            } else {
                Self::draw_tile(f, cx, &self.rows[i], rect, false)?;
            }
        }
        // The lifted tile last: it grows over its neighbours.
        if let Some((i, rect)) = focused {
            Self::draw_tile(f, cx, &self.rows[i], rect, true)?;
        }
        Ok(())
    }

    /// One device (`.dv`): its icon in a disc, its name and its state; lit
    /// when on, the focused one lifted 5 % with its ring.
    fn draw_tile(
        f: &mut Frame,
        cx: &Cx,
        r: &TuyaRow,
        rect: Rect,
        focus: bool,
    ) -> Result<(), String> {
        let m = &cx.m;
        let lit = r.on == Some(true) && r.online;
        let k = if focus { 1.05 } else { 1. };
        let s = m.scale * k;
        let px = |v: f32| ((v * s).round() as i32).max(1);
        let rect = if focus {
            let (w, h) = (
                (rect.width() as f32 * k).round() as i32,
                (rect.height() as f32 * k).round() as i32,
            );
            let c = rect.center();
            Rect::new(c.x() - w / 2, c.y() - h / 2, w as u32, h as u32)
        } else {
            rect
        };
        let radius = 20. * s;
        if focus {
            if lit {
                ring_of(f, cx, rect, radius / m.scale, 5., ring_color(cx))?;
                ring_of(f, cx, rect, radius / m.scale, 3., GAP_INK)?;
            } else {
                ui::ring(f, cx, rect, radius / m.scale, 2.)?;
            }
        }
        if lit {
            f.fill(rect, radius, LIT_FILL)?;
        } else {
            f.panel(rect, radius, chrome::glass(cx))?;
        }
        let disc = px(34.);
        let d = Rect::new(
            rect.x() + px(14.),
            rect.y() + px(12.),
            disc as u32,
            disc as u32,
        );
        f.fill(
            d,
            disc as f32 / 2.,
            if lit { LIT_DISC } else { white(0x1F) },
        )?;
        let ink = if lit {
            LIT_INK
        } else {
            cx.theme.text_secondary
        };
        let c = d.center();
        f.svg(icon_of(r.category), ui::square(c.x(), c.y(), px(18.)), ink)?;
        let size = |v: f32| ((v * s - 0.01).ceil() as u16).max(1);
        let ct = style(
            Face::Semibold,
            size(15.),
            if lit { LIT_INK } else { cx.theme.text },
        );
        let cs = style(
            Face::Regular,
            size(14.),
            if lit {
                LIT_SUB
            } else {
                cx.theme.text_secondary
            },
        );
        let (ct_h, cs_h) = (line_h(ct.size) as i32, line_h(cs.size) as i32);
        let tx = rect.x() + px(14.);
        let tw = rect.right() - px(14.) - tx;
        let ty = rect.bottom() - px(12.) - cs_h - px(1.) - ct_h;
        ui::line(f, &r.name, ct, tx, ty, tw)?;
        ui::line(f, &tile_sub(cx, r), cs, tx, ty + ct_h + px(1.), tw)?;
        Ok(())
    }

    /// S18b's body: the device's card and its rows.
    fn draw_device(
        &mut self,
        f: &mut Frame,
        cx: &Cx,
        (top, bottom): (i32, i32),
    ) -> Result<(), String> {
        let m = &cx.m;
        let Some(r) = self.row().cloned() else {
            return Self::draw_message(f, cx, (top, bottom), &cx.t("player.smart.empty"), "");
        };
        let square = m.class == Class::Square;
        let gap = m.px(16.);
        let full = m.w as i32 - 2 * m.pad;
        let (card, gx, gy, gw) = if square {
            let h = m.px(180.);
            (
                Rect::new(m.pad, top, full as u32, h as u32),
                m.pad,
                top + h + gap,
                full,
            )
        } else {
            let w = m.px(180.);
            (
                Rect::new(m.pad, top, w as u32, (bottom - top).max(1) as u32),
                m.pad + w + gap,
                top,
                full - w - gap,
            )
        };
        self.draw_card(f, cx, card, &r)?;
        // The group (`.group`): 6 of padding, rows of 44.
        let rows = dev_rows(&r);
        let (pad, row_h) = (m.px(6.), m.px(44.));
        let h = 2 * pad + rows.len() as i32 * row_h;
        let area = Rect::new(gx, gy, gw as u32, h as u32);
        f.panel(area, m.r_card, (white(0x0D), white(0x14), None))?;
        let (x, w) = (area.x() + pad, gw - 2 * pad);
        let mut y = area.y() + pad;
        for (n, &row) in rows.iter().enumerate() {
            let focus = n == self.dev_focus;
            if n > 0 && !focus && n - 1 != self.dev_focus {
                f.fill(
                    Rect::new(x + m.px(12.), y - 1, (w - 2 * m.px(12.)).max(1) as u32, 1),
                    0.,
                    white(0x14),
                )?;
            }
            let rect = Rect::new(x, y, w as u32, row_h as u32);
            let title = cx.t(row.key());
            let mut line = Row::new(&title);
            line.focus = focus;
            ui::row(f, cx, rect, &line)?;
            self.draw_trail(f, cx, &r, row, rect)?;
            y += row_h;
        }
        Ok(())
    }

    /// The card at S18b's side (`.pv`): the device lit or not, its state
    /// and its room.
    fn draw_card(&self, f: &mut Frame, cx: &Cx, card: Rect, r: &TuyaRow) -> Result<(), String> {
        let m = &cx.m;
        f.panel(card, 22. * m.scale, chrome::glass(cx))?;
        let lit = r.on == Some(true) && r.online;
        let disc = m.px(88.);
        let h2 = style(Face::Semibold, tpx(m, 18.), cx.theme.text);
        let st = sub(cx);
        let (h2_h, st_h) = (line_h(h2.size) as i32, line_h(st.size) as i32);
        let gap = m.px(8.);
        let has_room = !r.room.is_empty();
        let total = disc + gap + h2_h + if has_room { gap + st_h } else { 0 };
        let mut y = card.y() + (card.height() as i32 - total) / 2;
        let cxm = card.center().x();
        let rect = ui::square(cxm, y + disc / 2, disc);
        if lit {
            // The glow (`box-shadow 0 0 50 #FFD60A88`), then the lamp's
            // gradient, centre to rim.
            for i in (1..=16).rev() {
                let grow = (m.px(26.) * i + 8) / 16;
                let rr = ui::square(cxm, rect.center().y(), disc + 2 * grow);
                f.fill(
                    rr,
                    (disc / 2 + grow) as f32,
                    Rgba {
                        r: 0xFF,
                        g: 0xD6,
                        b: 0x0A,
                        a: 6,
                    },
                )?;
            }
            const STEPS: i32 = 14;
            for s in (0..STEPS).rev() {
                // `radial-gradient(circle, ..)` ends at the corner of the box: the
                // rim of the disc is at 71 % of it.
                let t = (s as f32 + 0.5) / STEPS as f32 * 0.7071;
                let (c0, c1, u) = if t < 0.6 {
                    ((0xFF, 0xE8, 0xA3), (0xFF, 0xD6, 0x0A), t / 0.6)
                } else {
                    ((0xFF, 0xD6, 0x0A), (0xFF, 0x9F, 0x0A), (t - 0.6) / 0.4)
                };
                let mix =
                    |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * u).round() as u8;
                let d = disc * (s + 1) / STEPS;
                f.fill(
                    ui::square(cxm, rect.center().y(), d),
                    d as f32 / 2.,
                    rgb(mix(c0.0, c1.0), mix(c0.1, c1.1), mix(c0.2, c1.2)),
                )?;
            }
        } else {
            f.fill(rect, disc as f32 / 2., white(0x1F))?;
        }
        let ink = if lit {
            rgb(0x1C, 0x1C, 0x1E)
        } else {
            cx.theme.text_secondary
        };
        f.svg(
            icon_of(r.category),
            ui::square(cxm, rect.center().y(), m.px(40.)),
            ink,
        )?;
        y += disc + gap;
        let state = match r.on {
            Some(true) => cx.t("player.smart.preview_on"),
            Some(false) => cx.t("player.smart.preview_off"),
            None if !r.state.is_empty() => r.state.clone(),
            None => String::new(),
        };
        let state = if r.online {
            state
        } else {
            cx.t("player.smart.offline")
        };
        let w = card.width() as i32 - 2 * m.px(8.);
        text_at(
            f,
            &state,
            h2,
            card.x() + m.px(8.),
            y + h2_h / 2,
            w,
            Align::Center,
        )?;
        y += h2_h + gap;
        if has_room {
            text_at(
                f,
                &r.room,
                st,
                card.x() + m.px(8.),
                y + st_h / 2,
                w,
                Align::Center,
            )?;
        }
        Ok(())
    }

    /// What sits at the right of an S18b row.
    fn draw_trail(
        &self,
        f: &mut Frame,
        cx: &Cx,
        r: &TuyaRow,
        row: DevRow,
        rect: Rect,
    ) -> Result<(), String> {
        let m = &cx.m;
        let mid = rect.center().y();
        let end = rect.right() - m.px(12.);
        let vst = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let value = |f: &mut Frame, text: &str| -> Result<(), String> {
            let w = f.measure(text, vst) as i32;
            text_at(f, text, vst, end - w, mid, w + 1, Align::Left)
        };
        match row {
            DevRow::Power => ui::switch(f, cx, end, mid, r.on == Some(true)),
            DevRow::Panel => ui::switch(f, cx, end, mid, !r.hidden),
            DevRow::Temp | DevRow::Timer => value(f, &self.dev_value(cx, r, row)),
            DevRow::Bright => {
                // `.sld`: a bar and its number in 150.
                let text = self.dev_value(cx, r, row);
                let (total, gap, bar_h) = (m.px(150.), m.px(10.), m.px(8.));
                let vw = f.measure(&text, vst) as i32;
                text_at(f, &text, vst, end - vw, mid, vw + 1, Align::Left)?;
                let bar_w = (total - gap - vw).max(m.px(20.));
                let bar = Rect::new(end - total, mid - bar_h / 2, bar_w as u32, bar_h as u32);
                f.fill(bar, bar_h as f32 / 2., white(0x2E))?;
                let frac = f32::from(r.bright.unwrap_or(0)) / 1000.;
                let fill = ((bar_w as f32 * frac).round() as i32).max(bar_h);
                f.fill(
                    Rect::new(bar.x(), bar.y(), fill as u32, bar_h as u32),
                    bar_h as f32 / 2.,
                    cx.theme.text,
                )
            }
            DevRow::Color => {
                // `.ctemp`: warm to cool, the knob where the value is.
                let (total, bar_h, knob) = (m.px(150.), m.px(8.), m.px(18.));
                let x = end - total;
                let cap = bar_h;
                let top = mid - bar_h / 2;
                // Round ends, the gradient between them in short strips.
                f.fill(
                    Rect::new(x, top, cap as u32, bar_h as u32),
                    bar_h as f32 / 2.,
                    warm_to_cool(0.),
                )?;
                f.fill(
                    Rect::new(x + total - cap, top, cap as u32, bar_h as u32),
                    bar_h as f32 / 2.,
                    warm_to_cool(1.),
                )?;
                let seg = (total / 60).max(1);
                let (from, to) = (x + cap / 2, x + total - cap / 2);
                let mut at = from;
                while at < to {
                    let w = seg.min(to - at);
                    let u = (at + w / 2 - x) as f32 / total as f32;
                    f.fill(
                        Rect::new(at, top, w as u32, bar_h as u32),
                        0.,
                        warm_to_cool(u),
                    )?;
                    at += w;
                }
                let frac = f32::from(r.color_temp.unwrap_or(0)) / 1000.;
                let kx = x + ((total - knob) as f32 * frac).round() as i32;
                f.fill(
                    Rect::new(kx - 1, mid - knob / 2 + 1, (knob + 2) as u32, knob as u32),
                    (knob / 2) as f32,
                    Rgba {
                        r: 0,
                        g: 0,
                        b: 0,
                        a: 0x40,
                    },
                )?;
                f.fill(
                    Rect::new(kx, mid - knob / 2, knob as u32, knob as u32),
                    (knob / 2) as f32,
                    white(0xFF),
                )
            }
        }
    }
}

/// `.ctemp`'s gradient (#FFB340, #FFF4E0, #9CC9FF) at `u` in 0..=1.
fn warm_to_cool(u: f32) -> Rgba {
    let (a, b, t) = if u < 0.5 {
        ((0xFF, 0xB3, 0x40), (0xFF, 0xF4, 0xE0), u * 2.)
    } else {
        ((0xFF, 0xF4, 0xE0), (0x9C, 0xC9, 0xFF), (u - 0.5) * 2.)
    };
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

// --------------------------------------------------------------- S18c, S18d

/// What S18d shows under the QR.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wait {
    /// The QR is being asked for.
    Getting,
    /// The QR is up; the phone has not confirmed.
    Waiting,
    /// Tuya's gateway is outside the ones the daemon talks to.
    Region,
    /// A step failed.
    Failed(Step, TuyaFail),
}

/// S18c (the user code) and S18d (the QR).
pub struct SmartLink {
    id: ScreenId,
    kb: Keyboard,
    /// The code being linked (S18d).
    code: String,
    qr: Option<String>,
    seen: Option<TuyaInfo>,
    stale: Option<TuyaInfo>,
    wait: Wait,
    spin_from: Instant,
    frame: u32,
    dirty: bool,
}

impl SmartLink {
    /// S18c with the code the daemon kept (or `Open::SmartCode`'s) typed;
    /// S18d for the code `Open::SmartCode` names.
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let code = match cx.pending.take() {
            Some(Open::SmartCode(c)) => c,
            other => {
                cx.pending = other;
                info(cx).map(|i| i.user_code.clone()).unwrap_or_default()
            }
        };
        SmartLink {
            id,
            kb: Keyboard::new(
                Mode::UserCode,
                if id == ScreenId::S18c {
                    code.clone()
                } else {
                    String::new()
                },
            ),
            code,
            qr: None,
            seen: None,
            stale: info(cx).cloned(),
            wait: Wait::Getting,
            spin_from: Instant::now(),
            frame: 0,
            dirty: true,
        }
    }

    /// The code: what is typed (S18c), or what is being linked (S18d).
    pub fn code(&self) -> &str {
        if self.id == ScreenId::S18c {
            self.kb.text()
        } else {
            &self.code
        }
    }

    pub fn keyboard(&self) -> &Keyboard {
        &self.kb
    }

    /// The QR's content, once the daemon made it (S18d).
    pub fn qr(&self) -> Option<&str> {
        self.qr.as_deref()
    }

    /// What S18d says in words instead of waiting: the region, or the
    /// failed step and where to send the diagnosis.
    pub fn message(&self, cx: &Cx) -> Option<String> {
        match self.wait {
            Wait::Region => Some(
                cx.i18n
                    .format("player.smart.region_screen", &[("guide", &guide(cx))]),
            ),
            Wait::Failed(step, e) => Some(fail_screen(cx, step, e)),
            _ => None,
        }
    }

    fn linked(cx: &Cx) -> bool {
        info(cx).is_some_and(|i| {
            i.state != TuyaState::NotLinked && (i.state == TuyaState::Ready || !i.rows.is_empty())
        })
    }

    /// START: a valid code goes to the daemon and the QR screen opens; an
    /// invalid one is said and sends nothing.
    fn submit(&mut self, cx: &mut Cx, value: &str) -> Nav {
        if !valid_user_code(value) {
            cx.say(cx.t("player.smart.bad_code"));
            return Nav::Stay;
        }
        match cx.daemon.send(Command::TuyaLinkStart {
            user_code: value.to_owned(),
        }) {
            Ok(()) => {
                cx.pending = Some(Open::SmartCode(value.to_owned()));
                Nav::Replace(ScreenId::S18d)
            }
            Err(e) => {
                log::warn!("Archer Player: Casa Smart: {e}");
                cx.say(cx.t("player.daemon.away"));
                Nav::Stay
            }
        }
    }

    fn code_input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::B => {
                return if Self::linked(cx) {
                    Nav::Replace(ScreenId::S18a)
                } else {
                    Nav::Pop
                };
            }
            Button::Start => {
                let value = self.kb.text().to_owned();
                return self.submit(cx, &value);
            }
            Button::X => {
                self.kb.handle(Button::Y);
            }
            Button::Y | Button::Select => {}
            b => {
                if let Some(value) = self.kb.handle(b) {
                    return self.submit(cx, &value);
                }
            }
        }
        Nav::Stay
    }

    fn qr_input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::B => {
                if let Err(e) = cx.daemon.send(Command::TuyaLinkCancel) {
                    log::warn!("Archer Player: Casa Smart: {e}");
                }
                cx.pending = Some(Open::SmartCode(self.code.clone()));
                Nav::Replace(ScreenId::S18c)
            }
            Button::A if matches!(self.wait, Wait::Failed(..)) => {
                // Again: the same code, a new QR.
                match cx.daemon.send(Command::TuyaLinkStart {
                    user_code: self.code.clone(),
                }) {
                    Ok(()) => {
                        self.stale = info(cx).cloned();
                        self.seen = None;
                        self.qr = None;
                        self.wait = Wait::Getting;
                    }
                    Err(e) => {
                        log::warn!("Archer Player: Casa Smart: {e}");
                        cx.say(cx.t("player.daemon.away"));
                    }
                }
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn qr_poll(&mut self, cx: &mut Cx) -> Nav {
        let Some(now) = info(cx).cloned() else {
            return Nav::Stay;
        };
        if self.seen.as_ref() == Some(&now) {
            return Nav::Stay;
        }
        self.seen = Some(now.clone());
        // Until the daemon says something new, what it says is from
        // before this link: a Ready or a failure of an earlier try.
        // (A link still running is not old: a QR already up is shown.)
        let terminal = matches!(
            now.state,
            TuyaState::Ready | TuyaState::NotLinked | TuyaState::Failed { .. }
        );
        if terminal && self.stale.as_ref() == Some(&now) {
            return Nav::Stay;
        }
        self.stale = None;
        self.dirty = true;
        if !now.user_code.is_empty() {
            self.code = now.user_code.clone();
        }
        match now.state {
            TuyaState::Loading => {
                if self.qr.is_none() {
                    self.wait = Wait::Getting;
                }
            }
            TuyaState::Linking { qr } => {
                self.qr = Some(qr);
                self.wait = Wait::Waiting;
            }
            TuyaState::Ready => {
                cx.say(cx.t("player.smart.linked"));
                return Nav::Replace(ScreenId::S18a);
            }
            // Cancelled, or the session is gone: the code again.
            TuyaState::NotLinked => {
                cx.pending = Some(Open::SmartCode(self.code.clone()));
                return Nav::Replace(ScreenId::S18c);
            }
            TuyaState::Failed { error } => match error {
                TuyaFail::QrExpired => {
                    cx.say(cx.t("player.smart.qr_expired"));
                    cx.pending = Some(Open::SmartCode(self.code.clone()));
                    return Nav::Replace(ScreenId::S18c);
                }
                TuyaFail::BadUserCode => {
                    cx.say(cx.t("player.smart.code_refused"));
                    cx.pending = Some(Open::SmartCode(self.code.clone()));
                    return Nav::Replace(ScreenId::S18c);
                }
                TuyaFail::Region => self.wait = Wait::Region,
                e => {
                    let step = if self.qr.is_some() {
                        Step::Confirm
                    } else {
                        Step::Qr
                    };
                    self.wait = Wait::Failed(step, e);
                    cx.say(fail_toast(cx, step));
                }
            },
        }
        Nav::Stay
    }

    fn spinning(&self) -> bool {
        self.id == ScreenId::S18d && matches!(self.wait, Wait::Getting | Wait::Waiting)
    }
}

impl Screen for SmartLink {
    fn id(&self) -> ScreenId {
        self.id
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.id == ScreenId::S18c {
            self.code_input(b, cx)
        } else {
            self.qr_input(b, cx)
        }
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        if self.id == ScreenId::S18d {
            let nav = self.qr_poll(cx);
            let frame = (self.spin_from.elapsed().as_millis() / SPIN_EVERY.as_millis()) as u32
                % SPIN_FRAMES;
            if self.spinning() && frame != self.frame {
                self.frame = frame;
                self.dirty = true;
            }
            return nav;
        }
        Nav::Stay
    }

    fn wake_at(&self) -> Option<Instant> {
        self.spinning().then(|| Instant::now() + SPIN_EVERY)
    }

    fn playback(&mut self, _cx: &Cx) {
        self.dirty = true;
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match (self.id, self.wait) {
            (ScreenId::S18c, _) => CODE_HINTS,
            (_, Wait::Failed(..)) => RETRY_HINTS,
            _ => QR_HINTS,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = &cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.home.smart")),
            &cx.t("player.smart.link_title"),
        )?;
        chrome::footer(f, cx, self.hints())?;
        if self.id == ScreenId::S18c {
            key_keyboard_with(
                f,
                cx,
                &self.kb,
                &cx.t("player.smart.code_title"),
                &cx.t("player.smart.code_hint"),
                &KeyLook {
                    tile: PURPLE,
                    counter: false,
                    submit: cx.t("player.hint.make_qr"),
                },
            )?;
        } else {
            self.draw_qr(f, cx, (m.top_h, m.h as i32 - m.foot_h))?;
        }
        ui::toast(f, cx)
    }
}

impl SmartLink {
    /// s18d: the QR and, beside it (below on a square screen), the
    /// request, the code and the spinner with what it waits for; or the
    /// failure in words.
    fn draw_qr(&self, f: &mut Frame, cx: &Cx, (top, bottom): (i32, i32)) -> Result<(), String> {
        let m = &cx.m;
        let square = m.class == Class::Square;
        let side = m.px(210.);
        let gap = m.px(28.);
        let full = m.w as i32 - 2 * m.pad;
        let (h1_st, sub_st) = (h1(cx), sub(cx));
        let (h1_h, sub_h, spin) = (m.px(28.), line_h(sub_st.size) as i32, m.px(22.));
        let message = self.message(cx);
        let title = match &message {
            Some(_) => cx.t("player.smart.fail_title"),
            None => cx.t("player.smart.scan"),
        };
        let code_line = cx
            .i18n
            .format("player.smart.code_of", &[("code", &self.code)]);
        let max_w = m.px(300.).min(full);
        // The text block: title, then the code and the spinner, or the
        // failure's words.
        let body: Vec<String> = match &message {
            Some(text) => lines(f, text, sub_st, max_w, 5),
            None => Vec::new(),
        };
        let pitch = sub_h + m.px(2.);
        let block_h = h1_h
            + m.px(10.)
            + if message.is_some() {
                pitch * body.len() as i32
            } else {
                sub_h + m.px(10.) + spin
            };
        let title_w = (f.measure(&title, h1_st) as i32).min(max_w);
        let wait_text = match self.wait {
            Wait::Getting => cx.t("player.smart.getting_qr"),
            _ => cx.t("player.smart.waiting"),
        };
        let wait_w = spin + m.gap + f.measure(&wait_text, sub_st) as i32;
        let text_w = if message.is_some() {
            max_w
        } else {
            title_w
                .max(f.measure(&code_line, sub_st) as i32)
                .max(wait_w)
                .min(max_w)
        };
        let show_qr = message.is_none();
        let (qr_rect, tx, mut y) = if !show_qr {
            // Failed: the words alone, centred.
            let x = (m.w as i32 - text_w) / 2;
            (None, x, top + ((bottom - top) - block_h).max(0) / 2)
        } else if square {
            let total = side + gap + block_h;
            let y0 = top + ((bottom - top) - total).max(0) / 2;
            (
                Some(Rect::new(
                    (m.w as i32 - side) / 2,
                    y0,
                    side as u32,
                    side as u32,
                )),
                (m.w as i32 - text_w) / 2,
                y0 + side + gap,
            )
        } else {
            let total = side + gap + text_w;
            let x0 = (m.w as i32 - total) / 2;
            let mid = (top + bottom) / 2;
            (
                Some(Rect::new(x0, mid - side / 2, side as u32, side as u32)),
                x0 + side + gap,
                mid - block_h / 2,
            )
        };
        if let Some(rect) = qr_rect {
            match &self.qr {
                Some(text) => qr(f, cx, text, rect)?,
                None => f.fill(rect, 16. * m.scale, white(0xFF))?,
            }
        }
        let align = if square || !show_qr {
            Align::Center
        } else {
            Align::Left
        };
        let (bx, bw) = if square || !show_qr {
            (m.pad, full)
        } else {
            (tx, text_w)
        };
        text_at(f, &title, h1_st, bx, y + h1_h / 2, bw, align)?;
        y += h1_h + m.px(10.);
        if message.is_some() {
            let st = sub_st;
            draw_lines(
                f,
                &body,
                st,
                (bx + (bw - max_w) / 2, y),
                max_w,
                pitch,
                Align::Center,
            )?;
            return Ok(());
        }
        text_at(f, &code_line, sub_st, bx, y + sub_h / 2, bw, align)?;
        y += sub_h + m.px(10.);
        // The spinner and its words, as a row (centred on a square screen).
        let x = if square {
            (m.w as i32 - wait_w) / 2
        } else {
            tx
        };
        spinner(f, cx, x, y + spin / 2, self.frame)?;
        text_at(
            f,
            &wait_text,
            sub_st,
            x + spin + m.gap,
            y + spin / 2,
            wait_w - spin - m.gap + 1,
            Align::Left,
        )
    }
}
