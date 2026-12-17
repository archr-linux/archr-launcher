//! S09a-S09g: the video player's controls (`media.js`, videoScreen and
//! VIDEO_CSS). mpv shows the picture in its own window (path B); this
//! screen draws only what goes over it, on a transparent layer
//! (`crate::video`): the top bar (badge, title, what the file is, the
//! status), the progress line (or "AO VIVO"), the dock of nine actions
//! (F014 and Qualidade), the pickers above it (S09b-S09e, S09h, S09i), the
//! toasts and the footer.
//!
//! The controls hide ~3 s after the last button and stay while paused or
//! while a picker is open (F076); hidden, nothing is drawn at all. Up and
//! Down move between the progress line (Left/Right seek ±10 s) and the
//! dock (Left/Right move along it); A runs the lit dock action, which is
//! pause when the line has the focus (KPlayer's dock out of focus). Locked
//! (S09g), only X or SELECT unlock (F073). B stops the video and goes
//! back where it was opened from; the daemon stops it too if the app dies.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::screens::icons;
use crate::screens::options::speed_text;
use crate::screens::pickers::Choice;
use crate::screens::ui::{self, Row, Trail};
use crate::settings::{SPEED_MAX, SPEED_MIN, SPEED_STEP};
use archr_player_proto::{
    Aspect, Command, Item, Kind, Snapshot, Track, TrackInfo, Variant, VideoInfo,
};
use archr_ui::kit::{Align, Face, Rgba, Style};
use sdl2::pixels::Color;
use sdl2::rect::{FPoint, Rect};
use sdl2::render::Vertex;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The controls hide this long after the last button (F076).
pub const HIDE_AFTER: Duration = Duration::from_secs(3);
/// Seeks: Left/Right and L2/R2 (F075).
const SEEK_SHORT: f64 = 10.;
const SEEK_LONG: f64 = 30.;
/// Brightness from the dock: +20 % a press, 20-100 (F074).
const BRIGHTNESS_DOCK_STEP: u8 = 20;
/// Most lines a picker shows (S09c shows five of the seven speeds).
const POP_ROWS: usize = 5;

/// The dock's actions (F014).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Play,
    Speed,
    Aspect,
    Audio,
    Subtitles,
    /// The stream's sizes (S09h, S09i); greyed and skipped by the focus
    /// when it has one only.
    Quality,
    Brightness,
    AbLoop,
    Lock,
}

/// `media.js` videoScreen: pause, gauge, ratio, languages, captions, hd,
/// sun-dim, repeat-2, lock.
pub const DOCK: [Action; 9] = [
    Action::Play,
    Action::Speed,
    Action::Aspect,
    Action::Audio,
    Action::Subtitles,
    Action::Quality,
    Action::Brightness,
    Action::AbLoop,
    Action::Lock,
];

/// The pickers over the video (S09b-S09e, S09h-S09i).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Speed,
    Aspect,
    Subtitles,
    Audio,
    Quality,
}

impl Pick {
    /// `live`: Qualidade over a channel (S09h), else over a film (S09i).
    fn id(self, live: bool) -> ScreenId {
        match self {
            Pick::Aspect => ScreenId::S09b,
            Pick::Speed => ScreenId::S09c,
            Pick::Subtitles => ScreenId::S09d,
            Pick::Audio => ScreenId::S09e,
            Pick::Quality if live => ScreenId::S09h,
            Pick::Quality => ScreenId::S09i,
        }
    }

    fn action(self) -> Action {
        match self {
            Pick::Speed => Action::Speed,
            Pick::Aspect => Action::Aspect,
            Pick::Subtitles => Action::Subtitles,
            Pick::Audio => Action::Audio,
            Pick::Quality => Action::Quality,
        }
    }

    /// The picker's left edge in the mock-ups (`popList`, rem of the
    /// 640-wide reference, the dock of nine centred on 320).
    fn left(self) -> f32 {
        match self {
            Pick::Aspect => 125.,
            Pick::Speed => 75.,
            Pick::Subtitles => 235.,
            Pick::Audio => 175.,
            Pick::Quality => 220.,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Pick::Aspect => "player.video.screen",
            Pick::Speed => "player.opt.speed",
            Pick::Subtitles => "player.opt.subtitles",
            Pick::Audio => "player.video.audio",
            Pick::Quality => "player.video.quality",
        }
    }

    /// `.pop .r` is 36 high; Qualidade's `.pop.pq .r` 34 (five lines and
    /// the note fit over the dock at 640x480).
    fn row_h(self) -> f32 {
        match self {
            Pick::Quality => 34.,
            _ => 36.,
        }
    }
}

/// What a picker's line sets.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Value {
    Speed(f32),
    Aspect(Aspect),
    Track(Track, Option<i64>),
    /// Qualidade: a size of the snapshot's list, None = Automática.
    Variant(Option<usize>),
}

struct Pop {
    pick: Pick,
    items: Vec<String>,
    /// Where each line's lighter part starts (Qualidade's " · 4,2 Mb/s").
    dim_from: Vec<Option<usize>>,
    /// Beside the first line, before its check (Qualidade's "agora 480p").
    note: String,
    values: Vec<Value>,
    choice: Choice,
}

/// Where Up/Down put the focus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Line {
    Progress,
    Dock,
}

const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.execute"),
    (Hint::X, "player.hint.hide"),
    (Hint::Y, "player.hint.options"),
    (Hint::L2R2, "player.hint.seek30"),
    (Hint::B, "player.hint.exit"),
];
const HINTS_LIVE: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.execute"),
    (Hint::L1R1, "player.hint.media"),
    (Hint::X, "player.hint.hide"),
    (Hint::Y, "player.hint.options"),
    (Hint::B, "player.hint.exit"),
];
const HINTS_PICK: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.apply"),
    (Hint::UD, "player.hint.choose"),
    (Hint::B, "player.hint.back"),
];
const HINTS_LOCKED: &[(Hint, &str)] = &[(Hint::X, "player.hint.unlock")];

/// `.pop` (#26262EDE, border #FFFFFF26, light #FFFFFF33).
const POP_FILL: Rgba = Rgba {
    r: 0x26,
    g: 0x26,
    b: 0x2E,
    a: 0xDE,
};
/// `--danger`, the "AO VIVO" pill.
const DANGER: Rgba = Rgba {
    r: 0xFF,
    g: 0x45,
    b: 0x3A,
    a: 0xFF,
};
/// `--warning`, the lock's tile.
const WARNING: Rgba = Rgba {
    r: 0xFF,
    g: 0x9F,
    b: 0x0A,
    a: 0xFF,
};
const BLACK: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0xFF,
};

/// The parts of the daemon's state the controls show, compared with each
/// new state and cloned only when it differs.
#[derive(Clone, Debug, Default, PartialEq)]
struct View {
    item: Option<Item>,
    kind: Option<Kind>,
    playing: bool,
    /// Whole seconds.
    dur: Option<u32>,
    video: Option<VideoInfo>,
    tracks: Vec<TrackInfo>,
    variants: Vec<Variant>,
    variant: Option<usize>,
    variant_now: Option<usize>,
}

fn secs(d: Option<f64>) -> Option<u32> {
    d.filter(|d| *d > 0.).map(|d| d.round() as u32)
}

impl View {
    fn of(s: Option<&Snapshot>) -> Self {
        match s {
            Some(s) => View {
                item: s.item.clone(),
                kind: s.kind,
                playing: s.playing,
                dur: secs(s.dur),
                video: s.video.clone(),
                tracks: s.tracks.clone(),
                variants: s.variants.clone(),
                variant: s.variant,
                variant_now: s.variant_now,
            },
            None => View::default(),
        }
    }

    fn same(&self, s: Option<&Snapshot>) -> bool {
        match s {
            Some(s) => {
                self.item == s.item
                    && self.kind == s.kind
                    && self.playing == s.playing
                    && self.dur == secs(s.dur)
                    && self.video == s.video
                    && self.tracks == s.tracks
                    && self.variants == s.variants
                    && self.variant == s.variant
                    && self.variant_now == s.variant_now
            }
            None => *self == View::default(),
        }
    }

    /// A stream with no end (radio and IPTV are plan 3; a file whose
    /// length mpv has not said yet is not live).
    fn live(&self) -> bool {
        self.kind == Some(Kind::Stream) && self.dur.is_none()
    }
}

#[derive(Default)]
struct Texts {
    title: String,
    sub: String,
    elapsed: String,
    left: String,
}

pub struct VideoScreen {
    line: Line,
    dock: usize,
    pop: Option<Pop>,
    /// The controls are up.
    osd: bool,
    /// When they hide (None: pinned, or hidden).
    hide_at: Option<Instant>,
    /// Locked (S09g), mirrored from `cx.settings.locked` (S10b sets it too).
    locked: bool,
    /// The lock's card shows until then.
    lock_until: Option<Instant>,
    /// A-B loop: 0 off, 1 A marked, 2 looping (F072).
    ab: u8,
    view: View,
    /// Elapsed and remaining whole seconds as drawn.
    progress: (u32, Option<u32>),
    texts: Texts,
    /// The backlight level `archr-levels` printed (0 until known).
    level: Arc<AtomicU8>,
    dirty: bool,
}

impl VideoScreen {
    /// The player as `id` shows it (S09b-S09e with their picker open,
    /// S09g locked); what plays comes from `cx.now_playing`.
    pub fn new(cx: &mut Cx, id: ScreenId) -> Self {
        let now = Instant::now();
        let mut s = VideoScreen {
            line: Line::Progress,
            dock: 0,
            pop: None,
            osd: true,
            hide_at: None,
            locked: cx.settings.locked,
            lock_until: None,
            ab: 0,
            view: View::default(),
            progress: (0, None),
            texts: Texts::default(),
            level: Arc::new(AtomicU8::new(0)),
            dirty: true,
        };
        cx.tools
            .read_then(&["archr-levels", "brightness"], &s.level, &[]);
        s.observe(cx, now);
        s.texts_of(cx);
        s.poke(now);
        let pick = match id {
            ScreenId::S09b => Some(Pick::Aspect),
            ScreenId::S09c => Some(Pick::Speed),
            ScreenId::S09d => Some(Pick::Subtitles),
            ScreenId::S09e => Some(Pick::Audio),
            ScreenId::S09h | ScreenId::S09i => Some(Pick::Quality),
            _ => None,
        };
        if let Some(pick) = pick {
            s.line = Line::Dock;
            s.dock = DOCK.iter().position(|a| *a == pick.action()).unwrap_or(0);
            s.open_pick(cx, pick, now);
        }
        if id == ScreenId::S09g {
            s.lock(cx, now);
        }
        s
    }

    /// The lit dock action.
    pub fn dock_focus(&self) -> usize {
        self.dock
    }

    /// Whether Left/Right seek (the progress bar has the focus).
    pub fn progress_focused(&self) -> bool {
        self.line == Line::Progress
    }

    /// The dock action drawn lit: only while the dock has the focus, so
    /// the arrows' target is always the one that shows it.
    pub fn dock_lit(&self) -> Option<usize> {
        (self.line == Line::Dock).then_some(self.dock)
    }

    /// The picker open, if any.
    pub fn pick(&self) -> Option<Pick> {
        self.pop.as_ref().map(|p| p.pick)
    }

    /// The open picker's lines.
    pub fn pop_items(&self) -> Vec<String> {
        self.pop
            .as_ref()
            .map(|p| p.items.clone())
            .unwrap_or_default()
    }

    /// The open picker's checked line (what is set).
    pub fn pop_selected(&self) -> usize {
        self.pop.as_ref().map_or(0, |p| p.choice.selected)
    }

    /// The open picker's focused line.
    pub fn pop_focus(&self) -> usize {
        self.pop.as_ref().map_or(0, |p| p.choice.scroll.focus)
    }

    /// What the open picker says beside its first line ("agora 480p").
    pub fn pop_note(&self) -> &str {
        self.pop.as_ref().map_or("", |p| p.note.as_str())
    }

    /// What plays comes in two sizes or more: Qualidade is lit.
    pub fn quality_available(&self) -> bool {
        self.view.variants.len() >= 2
    }

    /// Dock action `i` can be focused (Qualidade only with sizes).
    fn dock_usable(&self, i: usize) -> bool {
        DOCK[i] != Action::Quality || self.quality_available()
    }

    /// Both loop points are set.
    pub fn ab_loop_on(&self) -> bool {
        self.ab == 2
    }

    pub fn live(&self) -> bool {
        self.view.live()
    }

    /// The IPTV channel playing live (its logo in the header, L1/R1 over
    /// its list), when it was watched from IPTV.
    pub fn channel<'a>(&self, cx: &'a Cx) -> Option<&'a crate::iptv::Channel> {
        if !self.view.live() {
            return None;
        }
        let item = self.view.item.as_ref()?;
        crate::screens::iptv::live_channel(cx, &item.path)
    }

    /// Elapsed and remaining time as drawn (both empty when live).
    pub fn times(&self) -> (&str, &str) {
        (&self.texts.elapsed, &self.texts.left)
    }

    /// The frame was drawn at `now`.
    pub fn drawn(&mut self, _now: Instant) {
        self.dirty = false;
    }

    /// Takes the daemon's state: a new file, pause or tracks redraw at
    /// once, the progress when its second changes.
    pub fn observe(&mut self, cx: &Cx, now: Instant) {
        let snap = cx.now_playing.as_ref();
        if !self.view.same(snap) {
            let was_playing = self.view.playing;
            let new_item = snap.and_then(|s| s.item.as_ref()) != self.view.item.as_ref();
            self.view = View::of(snap);
            if new_item {
                self.ab = 0;
            }
            if was_playing != self.view.playing {
                if self.view.playing {
                    // Playing again: the controls hide in a while.
                    if self.osd && self.pop.is_none() {
                        self.hide_at = Some(now + HIDE_AFTER);
                    }
                } else {
                    // Paused: the controls come up and stay.
                    self.osd = true;
                    self.hide_at = None;
                }
            }
            self.texts_of(cx);
            if let Some(pick) = self.pop.as_ref().map(|p| p.pick) {
                if matches!(pick, Pick::Audio | Pick::Subtitles | Pick::Quality) {
                    let focus = self.pop_focus();
                    self.open_pick(cx, pick, now);
                    if let Some(p) = self.pop.as_mut() {
                        p.choice.scroll.focus = focus.min(p.items.len().saturating_sub(1));
                    }
                }
            }
            self.dirty = true;
        }
        let progress = progress_of(snap, self.view.live());
        if progress != self.progress {
            self.progress = progress;
            self.times_of();
            self.dirty = true;
        }
    }

    fn texts_of(&mut self, cx: &Cx) {
        let item = self.view.item.as_ref();
        self.texts.title = item
            .map(|i| {
                i.title.clone().unwrap_or_else(|| {
                    Path::new(&i.path)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default()
                })
            })
            .unwrap_or_default();
        self.texts.sub = item.map_or_else(String::new, |i| sub_line(i, &self.view));
        // A live channel: what is on now, from the guide as it is now.
        if let Some(ch) = self.channel(cx) {
            let guide = cx.iptv_guide.as_deref();
            if let (Some(now), Some(hours)) = crate::screens::iptv::live_lines(cx, guide, ch) {
                self.texts.sub = format!("{now} · {hours}");
            }
        }
        self.times_of();
    }

    fn times_of(&mut self) {
        if self.view.live() {
            self.texts.elapsed.clear();
            self.texts.left.clear();
            return;
        }
        self.texts.elapsed = ui::duration(self.progress.0);
        self.texts.left = self
            .progress
            .1
            .map(|l| format!("-{}", ui::duration(l)))
            .unwrap_or_default();
    }

    /// The controls come up (any button) and hide in [`HIDE_AFTER`]
    /// unless something pins them.
    fn poke(&mut self, now: Instant) {
        self.osd = true;
        self.hide_at = if self.pinned() {
            None
        } else {
            Some(now + HIDE_AFTER)
        };
        self.dirty = true;
    }

    /// Paused or a picker open: the controls stay.
    fn pinned(&self) -> bool {
        !self.view.playing || self.pop.is_some()
    }

    /// The timers at `now`: the controls hide, the lock's card goes.
    fn tick(&mut self, now: Instant) {
        if self.osd && !self.pinned() && self.hide_at.is_some_and(|t| now >= t) {
            self.osd = false;
            self.hide_at = None;
            self.dirty = true;
        }
        if self.lock_until.is_some_and(|t| now >= t) {
            self.lock_until = None;
            self.dirty = true;
        }
    }

    fn lock(&mut self, cx: &mut Cx, now: Instant) {
        cx.settings.locked = true;
        self.locked = true;
        self.pop = None;
        self.osd = false;
        self.hide_at = None;
        self.lock_until = Some(now + HIDE_AFTER);
        self.dirty = true;
    }

    fn unlock(&mut self, cx: &mut Cx, now: Instant) {
        cx.settings.locked = false;
        self.locked = false;
        self.lock_until = None;
        cx.say(cx.t("player.video.unlocked"));
        self.poke(now);
    }

    /// `cx.settings.locked` as the options left it.
    fn sync_lock(&mut self, cx: &Cx, now: Instant) {
        if cx.settings.locked != self.locked {
            self.locked = cx.settings.locked;
            if self.locked {
                self.pop = None;
                self.osd = false;
                self.hide_at = None;
                self.lock_until = Some(now + HIDE_AFTER);
            } else {
                self.lock_until = None;
                self.poke(now);
            }
            self.dirty = true;
        }
    }

    fn seek(&mut self, cx: &mut Cx, secs: f64) {
        if self.view.live() {
            return;
        }
        crate::screens::command(
            cx,
            Command::Seek {
                secs,
                relative: true,
            },
        );
        let value = if secs > 0. {
            format!("+{}", secs as i32)
        } else {
            format!("-{}", -secs as i32)
        };
        cx.say(cx.i18n.format("player.video.seek", &[("value", &value)]));
    }

    fn run(&mut self, cx: &mut Cx, action: Action, now: Instant) -> Nav {
        match action {
            Action::Play => crate::screens::command(cx, Command::Toggle),
            Action::Speed => self.open_pick(cx, Pick::Speed, now),
            Action::Aspect => self.open_pick(cx, Pick::Aspect, now),
            Action::Subtitles => self.open_pick(cx, Pick::Subtitles, now),
            Action::Audio => {
                let audio = self
                    .view
                    .tracks
                    .iter()
                    .filter(|t| t.track == Track::Audio)
                    .count();
                if audio == 0 {
                    // A daemon that does not list tracks: KPlayer's cycle.
                    crate::screens::command(
                        cx,
                        Command::CycleTrack {
                            track: Track::Audio,
                        },
                    );
                } else {
                    self.open_pick(cx, Pick::Audio, now);
                }
            }
            Action::Quality => {
                if !self.quality_available() {
                    // Greyed: one size only.
                    return Nav::Stay;
                }
                self.open_pick(cx, Pick::Quality, now);
            }
            Action::Brightness => self.brightness(cx),
            Action::AbLoop => {
                crate::screens::command(cx, Command::AbLoop);
                self.ab = (self.ab + 1) % 3;
                let key = match self.ab {
                    1 => "player.video.ab_a",
                    2 => "player.video.ab_on",
                    _ => "player.video.ab_off",
                };
                cx.say(cx.t(key));
            }
            Action::Lock => {
                self.lock(cx, now);
                return Nav::Stay;
            }
        }
        if self.pop.is_none() {
            self.poke(now);
        }
        Nav::Stay
    }

    /// F074: +20 %, from 100 back to 20. It is the system's brightness,
    /// the one Opções sets (F146): archr-levels keeps it in system.cfg.
    /// Until archr-levels answers, the backlight as it is says where it
    /// stands (settings.json's copy can be stale).
    fn brightness(&mut self, cx: &mut Cx) {
        let now = match self.level.load(Ordering::Acquire) {
            0 => archr_ui::sysinfo::backlight_level(&cx.at("/")).unwrap_or(cx.settings.brightness),
            v => v,
        };
        let step = BRIGHTNESS_DOCK_STEP;
        let next = if now >= 100 {
            step
        } else {
            ((now / step + 1) * step).min(100)
        };
        let text = next.to_string();
        cx.tools.run(&[
            &["archr-levels", "brightness", &text],
            &["archr-osd", "send", "brightness", &text],
        ]);
        self.level.store(next, Ordering::Release);
        if cx.settings.brightness != next {
            cx.settings.brightness = next;
            cx.save_settings();
        }
        cx.say(
            cx.i18n
                .format("player.video.brightness", &[("value", &text)]),
        );
    }

    fn open_pick(&mut self, cx: &Cx, pick: Pick, now: Instant) {
        let mut dim_from = Vec::new();
        let mut note = String::new();
        let (items, values, selected): (Vec<String>, Vec<Value>, usize) = match pick {
            Pick::Speed => {
                let n = ((SPEED_MAX - SPEED_MIN) / SPEED_STEP).round() as usize + 1;
                let speeds: Vec<f32> = (0..n).map(|i| SPEED_MIN + i as f32 * SPEED_STEP).collect();
                let selected = speeds
                    .iter()
                    .position(|v| (v - cx.settings.speed).abs() < 1e-3)
                    .unwrap_or(2);
                (
                    speeds.iter().map(|v| speed_text(cx, *v)).collect(),
                    speeds.into_iter().map(Value::Speed).collect(),
                    selected,
                )
            }
            Pick::Aspect => {
                let all = [Aspect::Original, Aspect::Fill, Aspect::Stretch];
                let selected = all
                    .iter()
                    .position(|a| *a == cx.settings.aspect)
                    .unwrap_or(0);
                (
                    all.iter().map(|a| cx.t(aspect_key(*a))).collect(),
                    all.into_iter().map(Value::Aspect).collect(),
                    selected,
                )
            }
            Pick::Subtitles | Pick::Audio => {
                let track = if pick == Pick::Audio {
                    Track::Audio
                } else {
                    Track::Sub
                };
                let mut items = Vec::new();
                let mut values = Vec::new();
                let mut selected = 0;
                if track == Track::Sub {
                    items.push(cx.t("player.video.subs_off"));
                    values.push(Value::Track(Track::Sub, None));
                }
                for (n, t) in self
                    .view
                    .tracks
                    .iter()
                    .filter(|t| t.track == track)
                    .enumerate()
                {
                    if t.selected {
                        selected = items.len();
                    }
                    items.push(track_name(cx, t, n + 1));
                    values.push(Value::Track(track, Some(t.id)));
                }
                (items, values, selected)
            }
            Pick::Quality => {
                let mut items = vec![cx.t("player.quality.auto")];
                let mut values = vec![Value::Variant(None)];
                dim_from.push(None);
                for (i, v) in self.view.variants.iter().enumerate() {
                    let (text, dim) = variant_name(cx, v);
                    items.push(text);
                    dim_from.push(dim);
                    values.push(Value::Variant(Some(i)));
                }
                // Automática says what it plays; a size picked by hand
                // has the check on it instead.
                if self.view.variant.is_none() {
                    let now_h = self
                        .view
                        .variant_now
                        .and_then(|i| self.view.variants.get(i))
                        .filter(|v| v.height > 0);
                    if let Some(v) = now_h {
                        let size = format!("{}p", v.height);
                        note = cx.i18n.format("player.quality.now", &[("value", &size)]);
                    }
                }
                let selected = self
                    .view
                    .variant
                    .filter(|i| *i < self.view.variants.len())
                    .map_or(0, |i| i + 1);
                (items, values, selected)
            }
        };
        dim_from.resize(items.len(), None);
        let mut choice = Choice::new(selected, items.len());
        // The mock-ups open with the set line second.
        choice.scroll.top = selected.saturating_sub(1);
        self.pop = Some(Pop {
            pick,
            items,
            dim_from,
            note,
            values,
            choice,
        });
        self.poke(now);
    }

    fn apply(&mut self, cx: &mut Cx, value: Value) {
        match value {
            Value::Speed(speed) => {
                cx.settings.speed = speed;
                cx.save_settings();
                crate::screens::command(cx, Command::SetSpeed { speed });
            }
            Value::Aspect(aspect) => {
                cx.settings.aspect = aspect;
                cx.save_settings();
                crate::screens::command(cx, Command::SetAspect { aspect });
            }
            Value::Track(track, track_id) => {
                crate::screens::command(cx, Command::SetTrack { track, track_id });
            }
            Value::Variant(variant) => {
                crate::screens::command(cx, Command::SetVariant { variant });
            }
        }
    }

    fn pop_input(&mut self, b: Button, cx: &mut Cx, now: Instant) -> Nav {
        let Some(pop) = self.pop.as_mut() else {
            return Nav::Stay;
        };
        match b {
            Button::Up | Button::Down => {
                pop.choice.input(b, pop.items.len());
            }
            Button::A => {
                let value = pop.values.get(pop.choice.scroll.focus).copied();
                self.pop = None;
                if let Some(v) = value {
                    self.apply(cx, v);
                }
                self.poke(now);
            }
            Button::B => {
                self.pop = None;
                self.poke(now);
            }
            Button::Start => crate::screens::command(cx, Command::Toggle),
            _ => {}
        }
        Nav::Stay
    }

    fn draw_gradients(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let (w, h) = (m.w as f32, m.h as f32);
        for band in scrims(h, m.px(120.) as f32, m.px(200.) as f32) {
            shade(f, &band, w)?;
        }
        Ok(())
    }

    fn draw_header(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(f, cx, None, "")?;
        let mid = m.top_h / 2;
        let bw = if let Some(ch) = self.channel(cx) {
            // S09f: the channel's logo (`L.logo`, 46).
            let side = m.px(46.);
            let mark = crate::screens::iptv::channel_mark(&ch.name);
            ui::logo(
                f,
                cx,
                Rect::new(m.pad, mid - side / 2, side as u32, side as u32),
                &ui::Logo {
                    mark: &mark,
                    color: crate::screens::radio::tint(&ch.name),
                    url: ch.logo.as_deref(),
                },
                tpx(&m, 14.),
            )?;
            side
        } else {
            // `.pill`: 22 high, 8 at the sides, #FFFFFF1F, 14 semibold.
            let badge = cx.t("player.video.badge");
            let st = style(Face::Semibold, tpx(&m, 14.), cx.theme.text);
            let bw = f.measure(&badge, st) as i32 + 2 * m.px(8.);
            let bh = m.px(22.);
            let pill = Rect::new(m.pad, mid - bh / 2, bw as u32, bh as u32);
            f.fill(pill, bh as f32 / 2., white(0x1F))?;
            chrome::label(f, &badge, st, m.pad + m.px(8.), mid)?;
            bw
        };
        // `.col-f`: the title (`.h2`) over what the file is (`.small`).
        let x = m.pad + bw + m.px(10.);
        let limit = chrome::status_left(f, cx) - m.px(10.);
        let title = Style {
            face: Face::Semibold,
            size: tpx(&m, 18.),
            color: cx.theme.text,
            tracking: (-0.01 * f32::from(tpx(&m, 18.)) * 64.).round() as i16,
        };
        let sub = style(Face::Regular, tpx(&m, 14.), cx.theme.text_secondary);
        let (th, sh) = (line_h(title.size) as i32, line_h(sub.size) as i32);
        let y = mid - (th + sh) / 2;
        let width = |f: &mut Frame, s: &str, st: Style| {
            ((f.measure(s, st) as i32 + 1).min(limit - x)).max(1) as u32
        };
        let tw = width(f, &self.texts.title, title);
        f.text(
            &self.texts.title,
            title,
            Rect::new(x, y, tw, th as u32),
            Align::Left,
        )?;
        if !self.texts.sub.is_empty() {
            let sw = width(f, &self.texts.sub, sub);
            f.text(
                &self.texts.sub,
                sub,
                Rect::new(x, y + th, sw, sh as u32),
                Align::Left,
            )?;
        }
        Ok(())
    }

    /// The bottom of `.main` (above the footer) and the dock's rect.
    pub(crate) fn dock_rect(cx: &Cx) -> Rect {
        let m = &cx.m;
        let (item, gap, pad) = (m.px(44.), m.px(6.), m.px(6.));
        let n = DOCK.len() as i32;
        let w = n * item + (n - 1) * gap + 2 * pad;
        let h = item + 2 * pad;
        let bottom = m.h as i32 - m.foot_h - m.px(4.);
        Rect::new((m.w as i32 - w) / 2, bottom - h, w as u32, h as u32)
    }

    fn draw_progress(&self, f: &mut Frame, cx: &Cx, dock: Rect) -> Result<(), String> {
        let m = cx.m;
        let x = m.pad;
        let w = m.w as i32 - 2 * m.pad;
        let bottom = dock.y() - m.px(10.);
        if self.view.live() {
            // `.row-f`: the red pill and a full blue bar.
            let ph = m.px(22.);
            let mid = bottom - ph / 2;
            let st = style(Face::Semibold, tpx(&m, 14.), white(0xFF));
            let text = cx.t("player.video.live");
            let dot = m.px(8.);
            let pw = m.px(8.) + dot + m.px(5.) + f.measure(&text, st) as i32 + m.px(8.);
            f.fill(
                Rect::new(x, mid - ph / 2, pw as u32, ph as u32),
                ph as f32 / 2.,
                DANGER,
            )?;
            // `.dot`: a round 8 px (a mesh that small draws a square).
            f.svg(
                icons::DOT,
                Rect::new(x + m.px(8.), mid - dot / 2, dot as u32, dot as u32),
                white(0xFF),
            )?;
            chrome::label(f, &text, st, x + m.px(8.) + dot + m.px(5.), mid)?;
            let bx = x + pw + m.px(10.);
            let bh = m.px(6.);
            let bar = Rect::new(bx, mid - bh / 2, (x + w - bx).max(1) as u32, bh as u32);
            return f.fill(bar, bh as f32 / 2., cx.theme.highlight_bg);
        }
        let size = tpx(&m, 15.);
        let st = style(Face::Regular, size, cx.theme.text_secondary);
        let lh = line_h(size) as i32;
        let times_top = bottom - lh;
        // With the focus (Left/Right seek) the bar is thicker and carries a
        // knob at the position; without it, the thin bar of the mock-up.
        let focused = self.progress_focused();
        let bh = if focused { m.px(8.) } else { m.px(6.) };
        let bar_top = times_top - m.px(6.) - m.px(6.) / 2 - bh / 2;
        let bar = Rect::new(x, bar_top, w as u32, bh as u32);
        f.fill(bar, bh as f32 / 2., white(0x2E))?;
        let fraction = cx
            .now_playing
            .as_ref()
            .and_then(|s| Some((s.pos, s.dur.filter(|d| *d > 0.)?)))
            .map_or(0., |(pos, dur)| (pos / dur).clamp(0., 1.));
        let filled = (fraction * f64::from(w)).round() as i32;
        if filled > 0 {
            f.fill(
                Rect::new(x, bar_top, filled as u32, bh as u32),
                bh as f32 / 2.,
                cx.theme.text,
            )?;
        }
        if focused {
            let knob = m.px(16.);
            let cx_ = (x + filled).clamp(x + knob / 2, x + w - knob / 2);
            f.fill(
                ui::square(cx_, bar_top + bh / 2, knob),
                knob as f32 / 2.,
                cx.theme.text,
            )?;
        }
        let half = (w / 2).max(1) as u32;
        f.text(
            &self.texts.elapsed,
            st,
            Rect::new(x, times_top, half, lh as u32),
            Align::Left,
        )?;
        f.text(
            &self.texts.left,
            st,
            Rect::new(x + w - half as i32, times_top, half, lh as u32),
            Align::Right,
        )
    }

    fn draw_dock(&self, f: &mut Frame, cx: &Cx, dock: Rect) -> Result<(), String> {
        let m = cx.m;
        f.panel(dock, 26. * m.scale, chrome::glass(cx))?;
        let (item, gap, pad) = (m.px(44.), m.px(6.), m.px(6.));
        let icon = m.px(20.);
        let mid = dock.y() + dock.height() as i32 / 2;
        for (i, action) in DOCK.iter().enumerate() {
            let x = dock.x() + pad + i as i32 * (item + gap);
            let lit = self.dock_lit() == Some(i);
            let on = *action == Action::AbLoop && self.ab > 0;
            // `.dock .d.off`: opacity .3.
            let off = !self.dock_usable(i);
            if lit {
                f.fill(
                    Rect::new(x, mid - item / 2, item as u32, item as u32),
                    item as f32 / 2.,
                    cx.theme.text,
                )?;
            }
            let ink = if lit {
                BLACK
            } else if on {
                cx.theme.highlight_bg
            } else if off {
                Rgba {
                    a: (f32::from(cx.theme.text.a) * 0.3).round() as u8,
                    ..cx.theme.text
                }
            } else {
                cx.theme.text
            };
            let svg = match action {
                Action::Play if self.view.playing => icons::PAUSE_FILLED,
                Action::Play => icons::PLAY_FILLED,
                Action::Speed => icons::GAUGE,
                Action::Aspect => icons::RATIO,
                Action::Audio => icons::LANGUAGES,
                Action::Subtitles => icons::CAPTIONS,
                Action::Quality => icons::HD,
                Action::Brightness => icons::SUN_DIM,
                Action::AbLoop => icons::REPEAT_2,
                Action::Lock => icons::LOCK,
            };
            f.svg(svg, ui::square(x + item / 2, mid, icon), ink)?;
        }
        Ok(())
    }

    fn draw_pop(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let Some(pop) = self.pop.as_mut() else {
            return Ok(());
        };
        let m = cx.m;
        let (pad, row_h, gap) = (m.px(8.), m.px(pop.pick.row_h()), m.px(2.));
        let rows = pop.items.len().min(POP_ROWS);
        let caps = Style {
            face: Face::Semibold,
            size: tpx(&m, 14.),
            color: cx.theme.text_secondary,
            tracking: (0.12 * f32::from(tpx(&m, 14.)) * 64.).round() as i16,
        };
        let title = cx.t(pop.pick.title()).to_uppercase();
        let caps_h = m.px(4.) + (f32::from(caps.size) * 1.25).round() as i32 + m.px(6.);
        // As wide as its widest line (focused: semibold), at least 200.
        let line = style(Face::Semibold, m.body_px, cx.theme.text);
        // `.r .v` beside the first line (hint size, text2).
        let value = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let note_w = if pop.note.is_empty() {
            0
        } else {
            f.measure(&pop.note, value) as i32 + m.px(12.)
        };
        let widest = pop
            .items
            .iter()
            .enumerate()
            .map(|(i, s)| f.measure(s, line) as i32 + if i == 0 { note_w } else { 0 })
            .max()
            .unwrap_or(0);
        let content = m.px(12.) + widest + m.px(12.) + m.px(18.) + m.px(12.);
        // Qualidade's `.pn`: the note under the lines, on one line (14,
        // text2, 1.3 high, 5 above and 3 below, a hairline over it).
        let foot = (pop.pick == Pick::Quality).then(|| cx.t("player.quality.note"));
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let foot_lh = (f32::from(small.size) * 1.3).round() as i32;
        let (foot_w, foot_h) = match &foot {
            Some(t) => (
                f.measure(t, small) as i32 + 2 * m.px(12.),
                m.px(2.) + 1 + m.px(5.) + foot_lh + m.px(3.),
            ),
            None => (0, 0),
        };
        let w = (content.max(foot_w) + 2 * pad + 2).max(m.px(200.));
        let h = 2 + 2 * pad + caps_h + rows as i32 * (row_h + gap) + foot_h;
        let bottom = m.h as i32 - m.foot_h - m.px(116.);
        // `Metrics::px` keeps a size at 1 px or more: an offset left of
        // the middle is negative.
        let left = m.w as i32 / 2 + ((pop.pick.left() - 320.) * m.scale).round() as i32;
        let x = left.clamp(m.pad, (m.w as i32 - m.pad - w).max(m.pad));
        let rect = Rect::new(x, bottom - h, w as u32, h as u32);
        f.panel(
            rect,
            20. * m.scale,
            (POP_FILL, white(0x26), Some(white(0x33))),
        )?;
        let inner_x = x + 1 + pad;
        let inner_w = (w - 2 - 2 * pad).max(1) as u32;
        let mut y = rect.y() + 1 + pad;
        let lh = line_h(caps.size) as i32;
        let cw = (f.measure(&title, caps) as i32 + 1).min(inner_w as i32 - m.px(24.));
        f.text(
            &title,
            caps,
            Rect::new(
                inner_x + m.px(12.),
                y + m.px(4.) + (caps_h - m.px(10.) - lh) / 2,
                cw.max(1) as u32,
                lh as u32,
            ),
            Align::Left,
        )?;
        y += caps_h + gap;
        let first = pop.choice.scroll.view(pop.items.len(), 1, rows);
        for (n, i) in (first..pop.items.len().min(first + rows)).enumerate() {
            // A size's bitrate (" · 4,2 Mb/s") in text2 after its height.
            let text = &pop.items[i];
            let split = pop.dim_from[i].filter(|at| *at < text.len());
            let (bright, dim) = match split {
                Some(at) => text.split_at(at),
                None => (text.as_str(), ""),
            };
            let mut row = Row::new(bright);
            row.focus = i == pop.choice.scroll.focus;
            row.trail = if i == pop.choice.selected {
                Trail::CheckAccent
            } else {
                Trail::None
            };
            if i == 0 && !pop.note.is_empty() {
                row.value = Some(&pop.note);
            }
            let ry = y + n as i32 * (row_h + gap);
            let rect = Rect::new(inner_x, ry, inner_w, row_h as u32);
            ui::row(f, cx, rect, &row)?;
            if !dim.is_empty() {
                let face = if row.focus {
                    Face::Semibold
                } else {
                    Face::Regular
                };
                let bst = style(face, m.body_px, cx.theme.text);
                let dst = style(face, m.body_px, cx.theme.text_secondary);
                let dx = inner_x + m.px(12.) + f.measure(bright, bst) as i32;
                let lh = line_h(dst.size) as i32;
                let dw = (f.measure(dim, dst) as i32 + 1)
                    .min(rect.right() - dx)
                    .max(1);
                f.text(
                    dim,
                    dst,
                    Rect::new(dx, ry + row_h / 2 - lh / 2, dw as u32, lh as u32),
                    Align::Left,
                )?;
            }
        }
        if let Some(t) = foot {
            let top = y + rows as i32 * (row_h + gap) - gap + m.px(2.);
            f.fill(Rect::new(inner_x, top, inner_w, 1), 0., white(0x1F))?;
            let lh = line_h(small.size) as i32;
            let ty = top + 1 + m.px(5.) + (foot_lh - lh) / 2;
            let tw = (f.measure(&t, small) as i32 + 1).min(inner_w as i32 - 2 * m.px(12.));
            f.text(
                &t,
                small,
                Rect::new(inner_x + m.px(12.), ty, tw.max(1) as u32, lh as u32),
                Align::Left,
            )?;
        }
        Ok(())
    }

    /// S09g's card (`.toast` with the lock's orange tile).
    fn draw_lock(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let text = cx.t("player.video.locked");
        let st = style(Face::Semibold, m.body_px, cx.theme.text);
        let tile = m.px(30.);
        let tw = f.measure(&text, st) as i32;
        let w = m.px(8.) + tile + m.px(10.) + tw + m.px(18.);
        let h = m.px(44.);
        let x = (m.w as i32 - w) / 2;
        let y = m.px(64.);
        f.panel(
            Rect::new(x, y, w as u32, h as u32),
            h as f32 / 2.,
            chrome::glass(cx),
        )?;
        let mid = y + h / 2;
        let tx = x + m.px(8.);
        f.fill(
            Rect::new(tx, mid - tile / 2, tile as u32, tile as u32),
            tile as f32 / 2.,
            WARNING,
        )?;
        f.svg(
            icons::LOCK,
            ui::square(tx + tile / 2, mid, m.px(17.)),
            white(0xFF),
        )?;
        chrome::label(f, &text, st, tx + tile + m.px(10.), mid).map(|_| ())
    }
}

/// `reference` px of text at this scale, rounded up (build.js: never
/// below the mock-ups' size).
fn tpx(m: &crate::layout::Metrics, reference: f32) -> u16 {
    ((reference * m.scale - 0.01).ceil() as u16).max(1)
}

/// How much of each band keeps its full alpha before it fades.
const SCRIM_HOLD: f32 = 0.5;

/// The black bands behind the controls, top then bottom, as (y, alpha)
/// stops for a screen `h` tall: `.vtop` (#000000CC, `top` tall) and
/// `.vbot` (#000000E6, `bottom` tall), each holding its full alpha over
/// the half next to the edge (title; dock and footer) and fading over the
/// other. The mock-up's straight ramps read as faint over a bright
/// picture, the more so with a 16:9 video between black bars, where the
/// picture only meets their weak half (S09a on .10).
pub fn scrims(h: f32, top: f32, bottom: f32) -> [[(f32, u8); 3]; 2] {
    [
        [(0., 0xCC), (top * SCRIM_HOLD, 0xCC), (top, 0)],
        [(h - bottom, 0), (h - bottom * SCRIM_HOLD, 0xE6), (h, 0xE6)],
    ]
}

/// A full-width black band through `stops` (y, alpha), linear between them.
fn shade(f: &mut Frame, stops: &[(f32, u8)], w: f32) -> Result<(), String> {
    let v = |x: f32, (y, a): (f32, u8)| Vertex {
        position: FPoint::new(x, y),
        color: Color::RGBA(0, 0, 0, a),
        tex_coord: FPoint::new(0., 0.),
    };
    for pair in stops.windows(2) {
        let quad = [v(0., pair[0]), v(w, pair[0]), v(0., pair[1]), v(w, pair[1])];
        f.canvas
            .render_geometry(&quad, None, [0i32, 1, 2, 2, 1, 3].as_slice())?;
    }
    Ok(())
}

/// Elapsed and remaining whole seconds of `snap` (none when live).
fn progress_of(snap: Option<&Snapshot>, live: bool) -> (u32, Option<u32>) {
    let Some(s) = snap.filter(|s| s.item.is_some()) else {
        return (0, None);
    };
    if live {
        return (0, None);
    }
    let pos = s.pos.max(0.);
    let left = s
        .dur
        .filter(|d| *d > 0.)
        .map(|d| (d - pos).max(0.).ceil() as u32);
    (pos.floor() as u32, left)
}

fn aspect_key(a: Aspect) -> &'static str {
    match a {
        Aspect::Original => "player.aspect.original",
        Aspect::Fill => "player.aspect.fill",
        Aspect::Stretch => "player.aspect.stretch",
    }
}

/// What the file is, under its title: its source, year and length when
/// the item says where it comes from (`artist`, `album`: S09d's "Internet
/// Archive · 1927 · 2:28:00"), else its container, size and codec
/// ("MKV · 1280×720 · H.264").
fn sub_line(item: &Item, view: &View) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(3);
    if let Some(source) = item.artist.as_ref().filter(|s| !s.is_empty()) {
        parts.push(source.clone());
        parts.extend(item.album.clone().filter(|s| !s.is_empty()));
        if !view.live() {
            parts.extend(view.dur.map(ui::duration));
        }
        return parts.join(" · ");
    }
    parts.extend(
        Path::new(&item.path)
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .filter(|e| !e.is_empty() && !item.path.contains("://")),
    );
    if let Some(v) = &view.video {
        if v.w > 0 && v.h > 0 {
            parts.push(format!("{}×{}", v.w, v.h));
        }
        if !v.codec.is_empty() {
            parts.push(codec_name(&v.codec));
        }
    }
    parts.join(" · ")
}

/// A size as Qualidade lists it: "1080p · 4,2 Mb/s" (bitrate to one
/// decimal, the locale's comma), "360p" without one, "4,1 Mb/s" when mpv
/// has not named its size; with where its lighter part starts.
pub fn variant_name(cx: &Cx, v: &Variant) -> (String, Option<usize>) {
    let rate = v.bitrate.filter(|b| *b > 0).map(|b| {
        let mbps =
            format!("{:.1}", f64::from(b) / 1_000_000.).replace('.', &cx.t("player.decimal"));
        cx.i18n.format("player.quality.rate", &[("value", &mbps)])
    });
    match (v.height, rate) {
        (0, Some(rate)) => (rate, None),
        (h, Some(rate)) => {
            let size = format!("{h}p");
            let at = size.len();
            (format!("{size} · {rate}"), Some(at))
        }
        (h, None) => (format!("{h}p"), None),
    }
}

/// mpv's codec names as people know them.
fn codec_name(codec: &str) -> String {
    match codec {
        "h264" => "H.264".into(),
        "hevc" | "h265" => "H.265".into(),
        "mpeg4" => "MPEG-4".into(),
        "mpeg2video" => "MPEG-2".into(),
        "mpeg1video" => "MPEG-1".into(),
        other => other.to_uppercase(),
    }
}

/// A language as its speakers write it (the mock-ups: Português,
/// English, Español), from ISO 639-1 or -2; other codes in capitals.
fn language(code: &str) -> String {
    let name = match code.to_ascii_lowercase().as_str() {
        "pt" | "por" | "pob" | "pt-br" => "Português",
        "en" | "eng" => "English",
        "es" | "spa" => "Español",
        "ru" | "rus" => "Русский",
        "de" | "deu" | "ger" => "Deutsch",
        "fr" | "fra" | "fre" => "Français",
        "it" | "ita" => "Italiano",
        "zh" | "zho" | "chi" => "中文",
        other => return other.to_uppercase(),
    };
    name.into()
}

/// A track as the pickers and S10b show it: its title, else its language
/// (audio: with its channels, "Português · Estéreo"), else "Faixa n".
pub fn track_name(cx: &Cx, t: &TrackInfo, n: usize) -> String {
    if let Some(title) = &t.title {
        return title.clone();
    }
    let base = t.lang.as_deref().map(language).unwrap_or_else(|| {
        cx.i18n
            .format("player.video.track", &[("n", &n.to_string())])
    });
    match (t.track, t.channels) {
        (Track::Audio, Some(c)) if c > 0 => format!("{base} · {}", channels(cx, c)),
        _ => base,
    }
}

fn channels(cx: &Cx, c: u8) -> String {
    match c {
        1 => cx.t("player.audio.mono"),
        2 => cx.t("player.audio.stereo"),
        3 => "2.1".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => cx.i18n.plural(
            "player.audio.channels",
            f64::from(n),
            &[("count", &n.to_string())],
        ),
    }
}

/// The name of the track of `kind` that plays (S10b's value): None when
/// the daemon lists none.
pub fn selected_track(cx: &Cx, kind: Track) -> Option<String> {
    let tracks = &cx.now_playing.as_ref()?.tracks;
    let mut n = 0;
    let mut any = false;
    for t in tracks.iter().filter(|t| t.track == kind) {
        n += 1;
        any = true;
        if t.selected {
            return Some(track_name(cx, t, n));
        }
    }
    match kind {
        Track::Sub if any => Some(cx.t("player.video.subs_off")),
        _ => None,
    }
}

impl Screen for VideoScreen {
    fn id(&self) -> ScreenId {
        if self.locked {
            ScreenId::S09g
        } else if let Some(p) = &self.pop {
            p.pick.id(self.view.live())
        } else if self.view.live() {
            ScreenId::S09f
        } else {
            ScreenId::S09a
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let now = Instant::now();
        self.sync_lock(cx, now);
        self.dirty = true;
        if self.locked {
            if matches!(b, Button::X | Button::Select) {
                self.unlock(cx, now);
            } else {
                // Only the card says why nothing happens.
                self.lock_until = Some(now + HIDE_AFTER);
            }
            return Nav::Stay;
        }
        if self.pop.is_some() {
            return self.pop_input(b, cx, now);
        }
        let hidden = !self.osd;
        match b {
            Button::B => {
                crate::screens::command(cx, Command::Stop);
                return Nav::Pop;
            }
            Button::Y | Button::Select => return crate::screens::open(ScreenId::S10b),
            Button::X => {
                if hidden {
                    self.poke(now);
                } else {
                    self.osd = false;
                    self.hide_at = None;
                }
                return Nav::Stay;
            }
            // Hidden, these only bring the controls back.
            Button::A | Button::Up | Button::Down if hidden => {}
            Button::A => {
                let action = DOCK[self.dock];
                return self.run(cx, action, now);
            }
            Button::Up => {
                self.line = Line::Progress;
                self.dock = 0;
            }
            Button::Down => self.line = Line::Dock,
            Button::Left | Button::Right => {
                let right = b == Button::Right;
                if self.line == Line::Dock && !hidden {
                    let n = DOCK.len();
                    loop {
                        self.dock = if right {
                            (self.dock + 1) % n
                        } else {
                            (self.dock + n - 1) % n
                        };
                        if self.dock_usable(self.dock) {
                            break;
                        }
                    }
                } else {
                    self.seek(cx, if right { SEEK_SHORT } else { -SEEK_SHORT });
                }
            }
            Button::L | Button::R => {
                let step = if b == Button::R { 1 } else { -1 };
                // A live channel: the next or previous of its list,
                // wrapping (F078); else the queue's.
                let url = self.channel(cx).map(|c| c.url.clone());
                let moved = url.is_some_and(|u| crate::screens::iptv::step_channel(cx, &u, step));
                if !moved {
                    let cmd = if step > 0 {
                        Command::Next
                    } else {
                        Command::Prev
                    };
                    crate::screens::command(cx, cmd);
                }
            }
            Button::Start => crate::screens::command(cx, Command::Toggle),
        }
        self.poke(now);
        Nav::Stay
    }

    fn trigger(&mut self, t: Trigger, cx: &mut Cx) -> Nav {
        let now = Instant::now();
        self.sync_lock(cx, now);
        if self.locked {
            self.lock_until = Some(now + HIDE_AFTER);
            self.dirty = true;
            return Nav::Stay;
        }
        if self.pop.is_some() {
            return Nav::Stay;
        }
        self.seek(
            cx,
            match t {
                Trigger::L2 => -SEEK_LONG,
                Trigger::R2 => SEEK_LONG,
            },
        );
        self.poke(now);
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.drawn(Instant::now());
        if self.locked {
            if self.lock_until.is_some() {
                self.draw_lock(f, cx)?;
                chrome::footer_with(f, cx, HINTS_LOCKED, false)?;
            }
            return Ok(());
        }
        if !self.osd {
            return Ok(());
        }
        self.draw_gradients(f, cx)?;
        self.draw_header(f, cx)?;
        let dock = Self::dock_rect(cx);
        self.draw_progress(f, cx, dock)?;
        self.draw_dock(f, cx, dock)?;
        self.draw_pop(f, cx)?;
        ui::toast(f, cx)?;
        chrome::footer_with(f, cx, self.hints(), false)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.locked {
            HINTS_LOCKED
        } else if self.pop.is_some() {
            HINTS_PICK
        } else if self.view.live() {
            HINTS_LIVE
        } else {
            HINTS
        }
    }

    fn dirty(&self) -> bool {
        let now = Instant::now();
        let due = |t: Option<Instant>| t.is_some_and(|t| now >= t);
        self.dirty || due(self.hide_at) || due(self.lock_until)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn playback(&mut self, cx: &Cx) {
        self.observe(cx, Instant::now());
    }

    fn wake_at(&self) -> Option<Instant> {
        if self.locked {
            self.lock_until
        } else if self.osd {
            self.hide_at
        } else {
            None
        }
    }

    fn layer(&mut self, cx: &Cx, now: Instant) -> Option<bool> {
        self.sync_lock(cx, now);
        self.tick(now);
        let visible = if self.locked {
            self.lock_until.is_some()
        } else {
            self.osd
        };
        if !visible {
            // Nothing to draw: nothing is due.
            self.dirty = false;
        }
        Some(visible)
    }
}

/// The share of the screen's height (per mille) the controls take at the
/// bottom: the dock, the progress line and its times above it. The
/// subtitles go above it while they show.
pub fn controls_lift(cx: &Cx) -> u16 {
    let m = &cx.m;
    // The progress line as draw_progress lays it out: the times under the
    // bar, the focused bar's knob, then a little air.
    let times_top = VideoScreen::dock_rect(cx).y() - m.px(10.) - line_h(tpx(m, 15.)) as i32;
    let knob_top = times_top - m.px(6.) - m.px(6.) / 2 - m.px(16.) / 2;
    let top = knob_top - m.px(6.);
    let h = m.h.max(1) as i32;
    (((h - top).clamp(0, h) * 1000) / h) as u16
}
