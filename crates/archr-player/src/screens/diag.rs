//! S20 (`s20-diagnostico`, plan 5 Task 14, F027, F144, F145): Options ›
//! Diagnóstico do sistema and Backup e restauração. The values come from
//! the system, read on a worker when the screen opens and on "Atualizar";
//! one that cannot be read shows "—". Four actions: Teste de som (a
//! stereo tone through the key sounds' mixer at the system's volume,
//! stopped by pressing it again or leaving), Atualizar, Criar backup and
//! Restaurar (asks first). Creating and restoring run on a worker.
use crate::app::{Cx, Frame};
use crate::backup::{self, RestoreError, BACKUP_DIR};
use crate::chrome::{self, style, white};
use crate::diag::{self, MiniState, Status};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::icons;
use crate::screens::spotify::text_at;
use crate::screens::ui::{self, Icon, Lead, Row};
use archr_ui::kit::{Align, Face, Glyph, Style};
use sdl2::rect::Rect;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The player's folder and the roms folder (under the context's root).
pub const CONFIG_DIR: &str = "/storage/.config/arch-player";
pub const ROMS: &str = "/storage/roms";
/// How often the screen looks at its workers.
const LOOK: Duration = Duration::from_millis(80);
/// The tone's file in the runtime folder.
const TONE_FILE: &str = "archer-player-tone.wav";
/// The mixer's own level: the sound server applies the system volume.
const FULL: u8 = 100;
/// What an unreadable value shows.
pub const DASH: &str = "—";

const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.execute"),
    (Hint::UD, "player.hint.choose"),
    (Hint::B, "player.hint.back"),
];

/// The four actions, in the mock-up's order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Tone,
    Refresh,
    Backup,
    Restore,
}

const ACTS: [Act; 4] = [Act::Tone, Act::Refresh, Act::Backup, Act::Restore];

impl Act {
    fn label(self) -> &'static str {
        match self {
            Act::Tone => "player.diag.test_sound",
            Act::Refresh => "player.diag.refresh",
            Act::Backup => "player.diag.backup",
            Act::Restore => "player.diag.restore",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Act::Tone => Icon::Glyph(Glyph::Sound),
            Act::Refresh => Icon::Svg(icons::REFRESH_CW),
            Act::Backup => Icon::Svg(icons::ARCHIVE),
            Act::Restore => Icon::Svg(icons::ROTATE_CCW),
        }
    }
}

/// What a worker brings back.
enum Done {
    Backup(Result<PathBuf, String>),
    Restore(Result<u32, RestoreError>),
}

pub struct DiagScreen {
    /// None until the first reading arrives.
    status: Option<Status>,
    reading: Option<Receiver<Status>>,
    job: Option<Receiver<Done>>,
    focus: usize,
    /// Restaurar's question: the file and whether the action has the focus.
    confirm: Option<(PathBuf, bool)>,
    /// The tone sounds until then.
    tone_until: Option<Instant>,
    /// Set when the tone is stopped: a worker that has not played yet
    /// does not.
    tone_cancel: Arc<AtomicBool>,
    /// What the tone worker found out (the sink's volume, mute).
    tone_heard: Option<Receiver<Option<crate::diag::Sink>>>,
    /// The system volume the last test was started at.
    level: Option<u8>,
    dirty: bool,
}

impl DiagScreen {
    pub fn new(cx: &mut Cx) -> Self {
        let mut s = DiagScreen {
            status: None,
            reading: None,
            job: None,
            focus: 0,
            confirm: None,
            tone_until: None,
            tone_cancel: Arc::default(),
            tone_heard: None,
            level: None,
            dirty: true,
        };
        if cx.pending == Some(crate::screens::Open::Backup) {
            cx.pending = None;
            s.focus = ACTS.iter().position(|a| *a == Act::Backup).unwrap_or(0);
        }
        s.read(cx);
        s
    }

    /// The system volume the last sound test was started at.
    pub fn tone_level(&self) -> Option<u8> {
        self.level
    }

    /// Reads the system again, off the render thread.
    fn read(&mut self, cx: &Cx) {
        let (tx, rx) = mpsc::channel();
        let source = std::sync::Arc::clone(&cx.diag.source);
        let root = cx.root.clone().unwrap_or_else(|| PathBuf::from("/"));
        let prefs = cx.prefs.clone();
        let spawned = std::thread::Builder::new()
            .name("diag-read".into())
            .spawn(move || {
                let _ = tx.send(source(&root, &prefs));
            });
        match spawned {
            Ok(_) => self.reading = Some(rx),
            Err(e) => log::warn!("Archer Player: diagnostics: {e}"),
        }
        self.dirty = true;
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn act(&self) -> Act {
        ACTS[self.focus]
    }

    /// Restaurar is asking.
    pub fn confirming(&self) -> bool {
        self.confirm.is_some()
    }

    /// The question's title while Restaurar asks.
    pub fn confirm_title(&self, cx: &Cx) -> Option<String> {
        let (file, _) = self.confirm.as_ref()?;
        Some(
            cx.i18n
                .format("player.diag.restore_title", &[("date", &date_of(cx, file))]),
        )
    }

    /// The tone is sounding (or was told to).
    pub fn sounding(&self) -> bool {
        self.tone_until.is_some_and(|t| Instant::now() < t)
    }

    /// A reading or a backup job is under way.
    pub fn busy(&self) -> bool {
        self.reading.is_some() || self.job.is_some()
    }

    /// The seven rows as drawn: label and value, "—" for what the system
    /// did not report (all of them until the first reading).
    pub fn rows(&self, cx: &Cx) -> Vec<(String, String)> {
        let s = self.status.as_ref();
        let dash = || DASH.to_owned();
        let mini = s.map_or_else(dash, |s| {
            cx.t(match s.mini {
                MiniState::Active => "player.diag.mini_active",
                MiniState::SwitchOff => "player.diag.mini_off",
                MiniState::NotRunning => "player.diag.mini_stopped",
            })
        });
        let audio = s.and_then(|s| s.audio.clone()).unwrap_or_else(dash);
        let wifi = s
            .and_then(|s| s.wifi.as_ref())
            .map_or_else(dash, |(name, ip)| format!("{name} · {ip}"));
        let battery = s
            .and_then(|s| s.battery)
            .map_or_else(dash, |(percent, volts)| {
                let p = format!("{percent}%");
                match volts {
                    Some(v) => format!("{p} · {} V", decimal(cx, f64::from(v), 2)),
                    None => p,
                }
            });
        let cpu = s.and_then(|s| s.cpu).map_or_else(dash, |(mhz, temp)| {
            let m = format!("{mhz} MHz");
            match temp {
                Some(t) => format!("{m} · {} °C", t.round() as i32),
                None => m,
            }
        });
        let brightness = s
            .and_then(|s| s.brightness)
            .map_or_else(dash, |b| format!("{b}%"));
        let free = s
            .and_then(|s| s.free)
            .filter(|(_, total)| *total > 0)
            .map_or_else(dash, |(free, total)| free_text(cx, free, total));
        [
            ("player.diag.mini", mini),
            ("player.diag.audio", audio),
            ("player.diag.wifi", wifi),
            ("player.diag.battery", battery),
            ("player.diag.cpu", cpu),
            ("player.diag.brightness", brightness),
            ("player.diag.free", free),
        ]
        .into_iter()
        .map(|(k, v)| (cx.t(k), v))
        .collect()
    }

    /// The sound test: the system's volume and mute are read now (off the
    /// render thread), and the tone goes out through the normal output,
    /// which the sound server scales to that volume; muted or at zero it is
    /// not played and the screen says so. Pressed again while it sounds,
    /// it stops.
    fn tone(&mut self, cx: &mut Cx) {
        if self.sounding() {
            self.quiet(cx);
            return;
        }
        let out = Arc::clone(&cx.diag.out);
        let sink = Arc::clone(&cx.diag.sink);
        let dir = cx.runtime_dir();
        let cancel = Arc::new(AtomicBool::new(false));
        self.tone_cancel = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        self.tone_heard = Some(rx);
        self.tone_until = Some(Instant::now() + Duration::from_secs(diag::TONE_SECS));
        let spawned = std::thread::Builder::new()
            .name("diag-tone".into())
            .spawn(move || {
                let heard = sink();
                let _ = tx.send(heard);
                if heard.is_some_and(|s| s.muted || s.volume == 0) {
                    return;
                }
                let file = dir.join(TONE_FILE);
                if let Err(e) = write_tone(&file) {
                    log::warn!("Archer Player: sound test: {e}");
                    return;
                }
                if let Ok(mut out) = out.lock() {
                    // Stopped (B, the same key) before it got here.
                    if !cancel.load(Ordering::SeqCst) {
                        out.play(&file, FULL);
                    }
                }
            });
        if let Err(e) = spawned {
            log::warn!("Archer Player: sound test: {e}");
        }
    }

    fn quiet(&mut self, cx: &Cx) {
        self.tone_until = None;
        // Under the output's lock, so a worker deciding to play sees it.
        if let Ok(mut out) = cx.diag.out.lock() {
            self.tone_cancel.store(true, Ordering::SeqCst);
            out.quiet();
        }
    }

    fn create_backup(&mut self, cx: &mut Cx) {
        let (cfg, roms, out) = (cx.at(CONFIG_DIR), cx.at(ROMS), cx.at(BACKUP_DIR));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let made = backup::create(&cfg, &roms, &out, std::time::SystemTime::now())
                .map_err(|e| e.to_string());
            let _ = tx.send(Done::Backup(made));
        });
        self.job = Some(rx);
    }

    /// Restaurar: asks about the newest backup, or says there is none.
    fn ask_restore(&mut self, cx: &mut Cx) {
        match backup::latest(&cx.at(BACKUP_DIR)) {
            Some(file) => self.confirm = Some((file, true)),
            None => cx.say(cx.t("player.diag.restore_none")),
        }
    }

    fn restore(&mut self, file: PathBuf, cx: &mut Cx) {
        let (cfg, roms) = (cx.at(CONFIG_DIR), cx.at(ROMS));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(Done::Restore(backup::restore(&file, &cfg, &roms)));
        });
        self.job = Some(rx);
    }

    /// The files are back: what the app holds in memory is read again, in
    /// place. Preferences (the 18+ block stays the console's), the weather
    /// place, the favourites and the settings, which the daemon gets again;
    /// the daemon reads `resume.json` at its next start.
    fn reload(cx: &mut Cx) {
        use crate::library::favorites::{Favorites, FAVORITES_PATH};
        cx.prefs = crate::prefs::Prefs::load(&cx.at(crate::prefs::PREFS_PATH));
        cx.weather = crate::weather::WeatherStore::load(&cx.at(crate::weather::WEATHER_PATH));
        cx.forecast = None;
        cx.favorites = Favorites::load(&cx.at(FAVORITES_PATH));
        cx.radio_favorites =
            crate::radio::favorites::RadioFavorites::load(&cx.at(crate::radio::favorites::PATH));
        cx.iptv_favorites =
            crate::iptv::favorites::IptvFavorites::load(&cx.at(crate::iptv::favorites::PATH));
        cx.settings = crate::settings::Settings::load(&cx.at(crate::settings::SETTINGS_PATH));
        for cmd in cx.settings.commands() {
            if let Err(e) = cx.daemon.send(cmd) {
                log::warn!("Archer Player: settings: {e}");
            }
        }
    }

    fn finished(&mut self, done: Done, cx: &mut Cx) {
        match done {
            Done::Backup(Ok(file)) => {
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                cx.say(
                    cx.i18n
                        .format("player.diag.backup_done", &[("name", &name)]),
                );
            }
            Done::Backup(Err(e)) => {
                log::warn!("Archer Player: backup: {e}");
                cx.say(cx.t("player.diag.backup_failed"));
            }
            Done::Restore(Ok(n)) => {
                Self::reload(cx);
                cx.say(
                    cx.i18n
                        .format("player.diag.restore_done", &[("n", &n.to_string())]),
                );
            }
            Done::Restore(Err(e)) => {
                log::warn!("Archer Player: restore: {e}");
                cx.say(cx.t(match e {
                    RestoreError::None => "player.diag.err_nothing",
                    RestoreError::TooMany => "player.diag.err_many",
                    RestoreError::TooBig => "player.diag.err_big",
                    RestoreError::Outside(_) => "player.diag.err_foreign",
                    RestoreError::Corrupt => "player.diag.err_corrupt",
                    RestoreError::Io(_) => "player.diag.err_io",
                }));
            }
        }
    }

    /// Where the focus goes: ↑↓ walk the four actions in a column; on the
    /// square layout they sit two by two, ↑↓ change the row, ←→ the column.
    fn step(&mut self, b: Button, square: bool) {
        self.focus = if square {
            match b {
                Button::Up | Button::Down => self.focus ^ 2,
                Button::Left | Button::Right => self.focus ^ 1,
                _ => self.focus,
            }
        } else {
            match b {
                Button::Up => (self.focus + ACTS.len() - 1) % ACTS.len(),
                Button::Down => (self.focus + 1) % ACTS.len(),
                _ => self.focus,
            }
        };
    }
}

/// `v` with `digits` decimals and the locale's mark.
fn decimal(cx: &Cx, v: f64, digits: usize) -> String {
    format!("{v:.digits$}").replace('.', &cx.t("details.decimal"))
}

/// "21,4 de 58 GB": both in the total's unit, a whole number from 100 on
/// or when whole, else one decimal.
pub fn free_text(cx: &Cx, free: u64, total: u64) -> String {
    let (unit, key) = if total >= 1 << 30 {
        (1_073_741_824., "updates.gb")
    } else {
        (1_048_576., "updates.mb")
    };
    let number = |bytes: u64| {
        let v = bytes as f64 / unit;
        if v >= 100. || (v - v.round()).abs() < 0.05 {
            format!("{v:.0}")
        } else {
            decimal(cx, v, 1)
        }
    };
    let both = cx.i18n.format(
        "player.diag.free_of",
        &[("free", &number(free)), ("total", &number(total))],
    );
    cx.i18n.format(key, &[("value", &both)])
}

/// The tone as a WAV file the key sounds' mixer plays (the output is
/// opened at 44.1 kHz); written once, again only if its size is wrong.
fn write_tone(file: &std::path::Path) -> std::io::Result<()> {
    let bytes = diag::wav(diag::TONE_RATE, &diag::tone(diag::TONE_RATE));
    if std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64) {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("part");
    let _ = std::fs::remove_file(&tmp);
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, file)
}

/// "16/12/2026" in the language's order, from a backup's name.
fn date_of(cx: &Cx, file: &std::path::Path) -> String {
    match backup::stamp_of(file) {
        Some((y, m, d, _, _)) => cx.i18n.format(
            "player.diag.date",
            &[
                ("d", &format!("{d:02}")),
                ("m", &format!("{m:02}")),
                ("y", &y.to_string()),
            ],
        ),
        None => file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

impl Screen for DiagScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S20
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if let Some((file, ok)) = self.confirm.take() {
            match b {
                Button::Left | Button::Right => self.confirm = Some((file, !ok)),
                Button::A if ok => self.restore(file, cx),
                Button::A | Button::B => {}
                _ => self.confirm = Some((file, ok)),
            }
            return Nav::Stay;
        }
        let square = cx.m.class == Class::Square;
        match b {
            Button::Up | Button::Down | Button::Left | Button::Right => self.step(b, square),
            Button::A => match self.act() {
                Act::Tone => self.tone(cx),
                Act::Refresh => self.read(cx),
                // One job at a time.
                Act::Backup | Act::Restore if self.job.is_some() => {}
                Act::Backup => self.create_backup(cx),
                Act::Restore => self.ask_restore(cx),
            },
            Button::B => {
                // The tone stops with the screen.
                self.quiet(cx);
                return Nav::Pop;
            }
            _ => {}
        }
        Nav::Stay
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        if let Some(rx) = &self.reading {
            match rx.try_recv() {
                Ok(status) => {
                    self.status = Some(status);
                    self.reading = None;
                    self.dirty = true;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.reading = None,
            }
        }
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(done) => {
                    self.job = None;
                    self.finished(done, cx);
                    self.dirty = true;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.job = None,
            }
        }
        if let Some(rx) = &self.tone_heard {
            if let Ok(heard) = rx.try_recv() {
                self.tone_heard = None;
                self.level = heard.map(|s| s.volume);
                if heard.is_some_and(|s| s.muted || s.volume == 0) {
                    self.tone_until = None;
                    cx.say(cx.t("player.diag.sound_muted"));
                }
                self.dirty = true;
            }
        }
        if self.tone_until.is_some_and(|t| Instant::now() >= t) {
            self.tone_until = None;
        }
        Nav::Stay
    }

    fn loading(&self) -> bool {
        self.status.is_none() && self.reading.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        (self.busy() || self.tone_until.is_some() || self.tone_heard.is_some())
            .then(|| Instant::now() + LOOK)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.confirm.is_some() {
            ui::ASK_HINTS
        } else {
            HINTS
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = &cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.title.options")),
            &cx.t("player.diag.title"),
        )?;
        let (top, bottom) = (m.top_h, m.h as i32 - m.foot_h);
        let square = m.class == Class::Square;
        let full = m.w as i32 - 2 * m.pad;
        let gap = m.px(16.);
        let (btn_h, btn_gap) = (m.px(48.), m.px(8.));
        let acts_h = if square {
            2 * btn_h + btn_gap
        } else {
            4 * btn_h + 3 * btn_gap
        };
        // The group fills what the actions leave: beside them, or above.
        let (group, acts_x, acts_y, acts_w) = if square {
            let h = (bottom - top - acts_h - gap).max(1);
            (
                Rect::new(m.pad, top, full as u32, h as u32),
                m.pad,
                top + h + gap,
                full,
            )
        } else {
            let w = m.px(210.);
            (
                Rect::new(m.pad, top, (full - w - gap) as u32, (bottom - top) as u32),
                m.pad + full - w,
                top,
                w,
            )
        };
        self.draw_group(f, cx, group)?;
        let radius = 16. * m.scale;
        let st = style(Face::Semibold, m.body_px, cx.theme.text);
        for (n, act) in ACTS.iter().enumerate() {
            let rect = if square {
                let cell = (acts_w - btn_gap) / 2;
                Rect::new(
                    acts_x + (n as i32 % 2) * (cell + btn_gap),
                    acts_y + (n as i32 / 2) * (btn_h + btn_gap),
                    cell as u32,
                    btn_h as u32,
                )
            } else {
                Rect::new(
                    acts_x,
                    acts_y + n as i32 * (btn_h + btn_gap),
                    acts_w as u32,
                    btn_h as u32,
                )
            };
            action(f, cx, rect, &cx.t(act.label()), act.icon(), st, radius, {
                self.focus == n && self.confirm.is_none()
            })?;
        }
        match &self.confirm {
            Some((_, ok)) => {
                let title = self.confirm_title(cx).unwrap_or_default();
                ui::ask(
                    f,
                    cx,
                    &ui::Ask {
                        glyph: Glyph::Restart,
                        title: &title,
                        text: &cx.t("player.diag.restore_text"),
                        action: &cx.t("player.diag.restore_action"),
                    },
                    *ok,
                )?;
            }
            None => chrome::footer(f, cx, HINTS)?,
        }
        ui::toast(f, cx)
    }
}

/// The seven rows in a `.group`.
impl DiagScreen {
    fn draw_group(&self, f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
        let m = &cx.m;
        f.panel(area, m.r_card, (white(0x0D), white(0x14), None))?;
        let pad = m.px(6.);
        let row_h = m.px(40.);
        let (x, w) = (area.x() + pad, area.width() as i32 - 2 * pad);
        let mut y = area.y() + pad;
        let glyphs = [
            Icon::Glyph(Glyph::Games),
            Icon::Glyph(Glyph::Sound),
            Icon::Glyph(Glyph::Wifi),
            Icon::Glyph(Glyph::BatteryFull),
            Icon::Glyph(Glyph::Cpu),
            Icon::Svg(icons::SUN),
            Icon::Glyph(Glyph::Storage),
        ];
        let active = self
            .status
            .as_ref()
            .is_some_and(|s| s.mini == MiniState::Active);
        for (n, ((label, value), icon)) in self.rows(cx).iter().zip(glyphs).enumerate() {
            if y + row_h > area.bottom() {
                break;
            }
            if n > 0 {
                f.fill(
                    Rect::new(x + m.px(12.), y - 1, (w - 2 * m.px(12.)).max(1) as u32, 1),
                    0.,
                    white(0x14),
                )?;
            }
            let mut row = Row::new(label);
            row.lead = Lead::Glyph(icon);
            row.value = Some(value);
            if n == 0 && active {
                row.value_ink = Some(cx.theme.success);
            }
            ui::row(f, cx, Rect::new(x, y, w as u32, row_h as u32), &row)?;
            y += row_h;
        }
        Ok(())
    }
}

/// A `.btn` of the actions: a rounded box, its icon and label from the
/// left, the focus ring.
#[allow(clippy::too_many_arguments)]
fn action(
    f: &mut Frame,
    cx: &Cx,
    rect: Rect,
    label: &str,
    icon: Icon,
    st: Style,
    radius: f32,
    focus: bool,
) -> Result<(), String> {
    let m = &cx.m;
    f.fill(rect, radius, white(0x1F))?;
    if focus {
        ui::ring(f, cx, rect, radius, 2.)?;
    }
    let (i, gap) = (m.px(17.), m.px(8.));
    let mid = rect.center().y();
    let tx = rect.x() + m.px(18.);
    ui::icon(f, icon, ui::square(tx + i / 2, mid, i), cx.theme.text)?;
    let tx = tx + i + gap;
    text_at(
        f,
        label,
        st,
        tx,
        mid,
        rect.right() - tx - m.px(12.),
        Align::Left,
    )
}
