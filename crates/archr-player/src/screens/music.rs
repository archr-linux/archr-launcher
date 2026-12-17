//! The music player (`media.js`, S08): Tocando agora (S08a), and the
//! split view with Letras (S08b), Fila (S08c) and Pasta (S08d) in a pane
//! beside a compact column of what plays. One screen, four tabs: X and Y
//! move between them as `controls.js` (`music`, `lyrics`, `musicQueue`,
//! `musicFolder`) says, START and A pause, L1/R1 change track,
//! Left/Right seek 10 s, L2/R2 reorder the queue (F039).
//!
//! The screen draws only when what it shows changed: the daemon's state
//! is compared field by field (nothing cloned when it is the same), and the
//! progress (the clock's second, the bar's pixel) is drawn at most four
//! times a second. The format, rate, bitrate and channels come from
//! `Snapshot.audio` (F038), the bitrate estimated from the file's size and
//! length while mpv has not said it. Behind it all, a wash in the cover's
//! colours (`lib.js` `wash`), built once per song.
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style, white};
use crate::layout::{Class, Metrics};
use crate::library::covers::Palette;
use crate::library::lrc::{current_line, find_lyrics, Lyrics};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::screens::queue::{item_title, FolderPane, QueuePane};
use crate::screens::ui::{self, Icon};
use crate::screens::{self, icons};
use archr_player_proto::{AudioInfo, Command, Item, Repeat, Snapshot};
use archr_ui::kit::{Align, Face, Glyph, Rgba, Style};
use sdl2::pixels::Color;
use sdl2::rect::{FPoint, Rect};
use sdl2::render::Vertex;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The progress is drawn at most this often (4 times a second).
pub const PROGRESS_EVERY: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MusicTab {
    /// S08a.
    NowPlaying,
    /// S08b.
    Lyrics,
    /// S08c.
    Queue,
    /// S08d.
    Folder,
}

impl MusicTab {
    pub fn id(self) -> ScreenId {
        match self {
            MusicTab::NowPlaying => ScreenId::S08a,
            MusicTab::Lyrics => ScreenId::S08b,
            MusicTab::Queue => ScreenId::S08c,
            MusicTab::Folder => ScreenId::S08d,
        }
    }

    pub fn of(id: ScreenId) -> Self {
        match id {
            ScreenId::S08b => MusicTab::Lyrics,
            ScreenId::S08c => MusicTab::Queue,
            ScreenId::S08d => MusicTab::Folder,
            _ => MusicTab::NowPlaying,
        }
    }
}

/// `controls.js`, `music`: the mock-up's five and R2 to the visualizer.
const HINTS_NOW: &[(Hint, &str)] = &[
    (Hint::Start, "player.hint.pause"),
    (Hint::L1R1, "player.hint.track"),
    (Hint::X, "player.hint.queue_folder"),
    (Hint::Y, "player.hint.lyrics"),
    // The way to S08e: R2 is free outside the queue (owner's walk on the
    // .10, step 12: the visualizer was built but nothing led to it).
    (Hint::R2, "player.hint.visuals"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `lyrics`.
const HINTS_LYRICS: &[(Hint, &str)] = &[
    (Hint::Start, "player.hint.pause"),
    (Hint::L1R1, "player.hint.track"),
    (Hint::X, "player.hint.queue"),
    (Hint::UD, "player.hint.scroll"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `musicQueue`.
const HINTS_QUEUE: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::Y, "player.hint.remove"),
    (Hint::L2R2, "player.hint.move"),
    (Hint::X, "player.hint.folder"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `musicFolder`.
const HINTS_FOLDER: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::X, "player.hint.queue"),
    (Hint::Y, "player.hint.lyrics"),
    (Hint::B, "player.hint.up"),
];

/// What the screen shows of the daemon's state, besides the progress:
/// compared with each new state, cloned only when it differs.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown {
    item: Option<Item>,
    playing: bool,
    index: usize,
    queue_len: usize,
    volume: u8,
    shuffle: bool,
    repeat: Option<Repeat>,
    audio: Option<AudioInfo>,
    /// Whole seconds (the bitrate estimate uses it).
    dur: Option<u32>,
}

impl Shown {
    fn of(s: Option<&Snapshot>) -> Self {
        match s {
            Some(s) => Shown {
                item: s.item.clone(),
                playing: s.playing,
                index: s.index,
                queue_len: s.queue_len,
                volume: s.volume,
                shuffle: s.shuffle,
                repeat: Some(s.repeat),
                audio: s.audio.clone(),
                dur: s.dur.map(|d| d.max(0.).round() as u32),
            },
            None => Shown::default(),
        }
    }

    fn same(&self, s: Option<&Snapshot>) -> bool {
        match s {
            Some(s) => {
                self.item == s.item
                    && self.playing == s.playing
                    && self.index == s.index
                    && self.queue_len == s.queue_len
                    && self.volume == s.volume
                    && self.shuffle == s.shuffle
                    && self.repeat == Some(s.repeat)
                    && self.audio == s.audio
                    && self.dur == s.dur.map(|d| d.max(0.).round() as u32)
            }
            None => self.item.is_none() && self.repeat.is_none(),
        }
    }
}

/// The progress as drawn: elapsed and remaining whole seconds and the
/// bar's filled pixels.
type Progress = (u32, Option<u32>, i32);

/// The texts of what plays, made when it changes.
#[derive(Default)]
struct Texts {
    title: String,
    artist: String,
    /// The album in capitals (`.caps`).
    caps: String,
    /// FLAC · 44,1 kHz · 1411 kbps · Estéreo (F038).
    pills: Vec<String>,
    elapsed: String,
    left: String,
}

/// The wash's mesh, kept until the song or the screen size changes.
#[derive(Default)]
pub(crate) struct Wash {
    key: Option<(Palette, u32, u32)>,
    vertices: Vec<Vertex>,
    indices: Vec<i32>,
}

/// Where things go: S08a (`.pl`) or the split view (`.sp2`).
struct Layout {
    square: bool,
    /// S08a's cover and info column (its x and width; its top in
    /// `info_y`).
    art: Rect,
    info: Rect,
    info_y: f32,
    /// The split view's cover, its text column (top in `mini_y`) and the
    /// pane.
    mini_art: Rect,
    mini: Rect,
    mini_y: f32,
    pane: Rect,
}

/// `reference` px of text at this scale, rounded up (never below the
/// mock-ups' size, build.js).
fn tpx(m: &Metrics, reference: f32) -> u16 {
    ((reference * m.scale - 0.01).ceil() as u16).max(1)
}

/// `letter-spacing` of `em` at `size`, in the text cache's 1/64 px.
pub(crate) fn tracking(em: f32, size: u16) -> i16 {
    (em * f32::from(size) * 64.).round() as i16
}

/// A flex column as the browser lays it: boxes in fractional pixels,
/// each one's edges rounded (no rounding piles up down the column).
pub(crate) struct Col {
    pub y: f32,
    pub scale: f32,
}

impl Col {
    /// A box `h` reference px high: its top and height in pixels.
    pub fn take(&mut self, h: f32) -> (i32, i32) {
        let top = self.y.round();
        self.y += h * self.scale;
        (top as i32, (self.y.round() - top) as i32)
    }

    /// Empty room of `h` reference px (a gap, a margin).
    pub fn skip(&mut self, h: f32) {
        self.y += h * self.scale;
    }
}

/// `.caps`, `.lt`, `.sub` 17, `.times`: their line boxes in reference px
/// (`.ell` 1.32, the body's 1.25).
pub(crate) const CAPS_H: f32 = 14. * 1.25;
pub(crate) const TITLE_H: f32 = 28. * 1.32;
pub(crate) const ARTIST_H: f32 = 17. * 1.32;
pub(crate) const TIMES_H: f32 = 14. * 1.25;
/// `.mini .h2` and `.mini .sub`.
const MINI_TITLE_H: f32 = 18. * 1.32;
const MINI_ARTIST_H: f32 = 15. * 1.32;

/// The height of S08a's info column (`.pl .info`, gap 6), reference px.
fn info_height(caps: bool) -> f32 {
    let caps = if caps { CAPS_H + 6. } else { 0. };
    caps + TITLE_H
        + 6.
        + ARTIST_H
        + 6.
        + 22.
        + 6.
        + (8. + 6. + 6. + TIMES_H)
        + 6.
        + (6. + 56.)
        + 6.
        + (4. + 16.)
}

/// The height of the split view's text column (`.mini .mcol`, gap 5),
/// reference px.
fn mini_height() -> f32 {
    MINI_TITLE_H + 5. + MINI_ARTIST_H + 5. + 6. + 5. + TIMES_H + 5. + (2. + 44.)
}

fn layout(m: &Metrics, caps: bool) -> Layout {
    let square = m.class == Class::Square;
    let s = m.scale;
    let w = m.w as i32;
    let top = 52. * s;
    let bottom = m.h as f32 - 48. * s;
    let main_h = bottom - top;
    let info_h = info_height(caps) * s;
    let px = |v: f32| v.round() as i32;
    let (art, info, info_y) = if square {
        let side = m.px(250.);
        let y0 = top + (main_h - (250. + 18.) * s - info_h) / 2.;
        (
            Rect::new((w - side) / 2, px(y0), side as u32, side as u32),
            Rect::new(
                m.pad,
                px(y0 + 268. * s),
                (w - 2 * m.pad) as u32,
                px(info_h) as u32,
            ),
            y0 + 268. * s,
        )
    } else {
        let side = m.px(236.);
        let x = m.pad + side + m.px(20.);
        let y = top + (main_h - info_h) / 2.;
        (
            Rect::new(
                m.pad,
                px(top + (main_h - 236. * s) / 2.),
                side as u32,
                side as u32,
            ),
            Rect::new(x, px(y), (w - m.pad - x).max(1) as u32, px(info_h) as u32),
            y,
        )
    };
    let col_h = mini_height() * s;
    let (mini_art, mini, mini_y, pane) = if square {
        let side = m.px(132.);
        let x = m.pad + side + m.px(14.);
        let row = (132. * s).max(col_h);
        let pane_y = px(top + row + 16. * s);
        let col_y = top + (row - col_h) / 2.;
        (
            Rect::new(
                m.pad,
                px(top + (row - 132. * s) / 2.),
                side as u32,
                side as u32,
            ),
            Rect::new(
                x,
                px(col_y),
                (w - m.pad - x).max(1) as u32,
                px(col_h) as u32,
            ),
            col_y,
            Rect::new(
                m.pad,
                pane_y,
                (w - 2 * m.pad) as u32,
                (px(bottom) - pane_y).max(1) as u32,
            ),
        )
    } else {
        let side = m.px(200.);
        let y0 = top + (main_h - (205. * s + col_h)) / 2.;
        let pane_x = m.pad + side + m.px(16.);
        let col_y = y0 + 205. * s;
        (
            Rect::new(m.pad, px(y0), side as u32, side as u32),
            Rect::new(m.pad, px(col_y), side as u32, px(col_h) as u32),
            col_y,
            Rect::new(
                pane_x,
                px(top),
                (w - m.pad - pane_x).max(1) as u32,
                (px(bottom) - px(top)).max(1) as u32,
            ),
        )
    };
    Layout {
        square,
        art,
        info,
        info_y,
        mini_art,
        mini,
        mini_y,
        pane,
    }
}

/// The width of the progress bar on `tab`.
fn bar_width(m: &Metrics, tab: MusicTab) -> i32 {
    let l = layout(m, true);
    match tab {
        MusicTab::NowPlaying => l.info.width() as i32,
        _ => l.mini.width() as i32,
    }
}

/// The cover side asked for on every tab (S08a's, the largest): one
/// texture serves the four.
fn cover_side(m: &Metrics) -> u32 {
    m.px(if m.class == Class::Square { 250. } else { 236. }) as u32
}

pub struct MusicScreen {
    tab: MusicTab,
    track: Option<PathBuf>,
    /// The song's size on disk, for the bitrate estimate.
    size: Option<u64>,
    /// Bits per sample the song's file stores (S08a's "24 bit").
    depth: Option<u8>,
    lyrics: Option<Lyrics>,
    /// Whether the lyrics of `track` were looked for (they are, the first
    /// time the Letras tab shows).
    looked: bool,
    lyric_line: Option<usize>,
    lyric_top: usize,
    /// Each lyric line cut in at most two lines at `wrap_w`.
    wrapped: Vec<Option<Vec<String>>>,
    wrap_w: i32,
    shown: Shown,
    progress: Progress,
    texts: Texts,
    queue: QueuePane,
    folder: FolderPane,
    dirty: bool,
    last_draw: Option<Instant>,
    /// A progress redraw put off until then.
    wake: Option<Instant>,
    asked: Vec<PathBuf>,
    wash: Wash,
    /// The transport button with the focus on S08a (0 shuffle .. 4
    /// repeat); none while the progress bar has it (Left/Right seek).
    buttons: Option<usize>,
}

impl MusicScreen {
    /// The player on `tab` (S07's X, the mini-player's "open app").
    pub fn open(cx: &mut Cx, tab: MusicTab) -> Box<dyn Screen> {
        Box::new(Self::new(cx, tab))
    }

    pub fn new(cx: &mut Cx, tab: MusicTab) -> Self {
        let mut s = MusicScreen {
            tab: MusicTab::NowPlaying,
            track: None,
            size: None,
            depth: None,
            lyrics: None,
            looked: false,
            lyric_line: None,
            lyric_top: 0,
            wrapped: Vec::new(),
            wrap_w: 0,
            shown: Shown {
                volume: u8::MAX,
                ..Shown::default()
            },
            progress: (u32::MAX, None, -1),
            texts: Texts::default(),
            queue: QueuePane::default(),
            folder: FolderPane::default(),
            dirty: true,
            last_draw: None,
            wake: None,
            asked: Vec::new(),
            wash: Wash::default(),
            buttons: None,
        };
        s.observe(cx, Instant::now());
        s.set_tab(cx, tab);
        s
    }

    pub fn tab(&self) -> MusicTab {
        self.tab
    }

    /// The song shown (its cover, its lyrics).
    /// The line above the title: the album in capitals.
    pub fn caps(&self) -> &str {
        &self.texts.caps
    }

    /// The format badges under the artist (F038).
    pub fn pills(&self) -> &[String] {
        &self.texts.pills
    }

    pub fn track(&self) -> Option<&Path> {
        self.track.as_deref()
    }

    pub fn lyrics(&self) -> Option<&Lyrics> {
        self.lyrics.as_ref()
    }

    /// The lyric line playing now (timed lyrics only).
    pub fn highlighted(&self) -> Option<usize> {
        self.lyric_line
    }

    /// The first line of plain lyrics shown.
    pub fn lyric_top(&self) -> usize {
        self.lyric_top
    }

    /// The transport button with the focus (S08a), none on the bar.
    pub fn buttons_focus(&self) -> Option<usize> {
        self.buttons
    }

    /// What A does on transport button `i`.
    fn press_button(&self, cx: &mut Cx, i: usize) {
        let command = match i {
            0 => Command::SetShuffle {
                on: !self.shown.shuffle,
            },
            1 => Command::Prev,
            3 => Command::Next,
            // KPlayer's order: off, repeat the track, repeat the queue.
            4 => Command::SetRepeat {
                mode: match self.shown.repeat {
                    Some(Repeat::One) => Repeat::All,
                    Some(Repeat::All) => Repeat::Off,
                    _ => Repeat::One,
                },
            },
            _ => Command::Toggle,
        };
        screens::command(cx, command);
    }

    pub fn queue_focus(&self) -> usize {
        self.queue.scroll.focus
    }

    pub fn folder_focus(&self) -> usize {
        self.folder.scroll.focus
    }

    pub fn folder_dir(&self) -> Option<&Path> {
        self.folder.dir()
    }

    fn set_tab(&mut self, cx: &Cx, tab: MusicTab) {
        self.tab = tab;
        self.dirty = true;
        match tab {
            MusicTab::Lyrics => self.look_for_lyrics(cx),
            MusicTab::Queue => {
                self.queue.sync(cx);
                self.queue.focus_playing(cx);
            }
            MusicTab::Folder => {
                if self.folder.dir().is_none() {
                    self.folder.open(cx, self.track.as_deref());
                }
            }
            MusicTab::NowPlaying => {}
        }
        self.observe(cx, Instant::now());
    }

    fn look_for_lyrics(&mut self, cx: &Cx) {
        if self.looked {
            return;
        }
        self.looked = true;
        self.lyrics = self.track.as_deref().and_then(find_lyrics);
        self.wrapped = vec![None; self.lyrics.as_ref().map_or(0, |l| l.lines.len())];
        self.lyric_line = None;
        self.follow_lyrics(cx);
    }

    /// The current lyric line at the daemon's position.
    fn follow_lyrics(&mut self, cx: &Cx) {
        let Some(lyrics) = &self.lyrics else {
            return;
        };
        let pos = cx.now_playing.as_ref().map_or(0., |s| s.pos);
        let line = current_line(lyrics, (pos.max(0.) * 1000.) as u32);
        if line != self.lyric_line {
            self.lyric_line = line;
            if self.tab == MusicTab::Lyrics {
                self.dirty = true;
            }
        }
    }

    /// Takes the daemon's state as of `now` and decides whether it changes
    /// what is drawn: a new song or state at once, the progress at most
    /// every [`PROGRESS_EVERY`].
    pub fn observe(&mut self, cx: &Cx, now: Instant) {
        let snap = cx.now_playing.as_ref();
        let path = snap
            .and_then(|s| s.item.as_ref())
            .map(|i| Path::new(&i.path));
        if path != self.track.as_deref() {
            self.track = path.map(Path::to_path_buf);
            self.size = path
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| m.len());
            // Once a song: its headers, a few KB (FLAC's STREAMINFO).
            self.depth = path.and_then(crate::library::tags::bit_depth);
            self.lyrics = None;
            self.looked = false;
            self.lyric_line = None;
            self.lyric_top = 0;
            self.wrapped.clear();
            self.wash.key = None;
            self.dirty = true;
            if self.tab == MusicTab::Lyrics {
                self.look_for_lyrics(cx);
            }
        }
        if !self.shown.same(snap) {
            self.shown = Shown::of(snap);
            self.texts_of(cx);
            self.dirty = true;
        }
        self.follow_lyrics(cx);
        if self.queue.sync(cx) && self.tab == MusicTab::Queue {
            self.dirty = true;
        }
        let progress = progress_of(snap, bar_width(&cx.m, self.tab));
        if progress != self.progress {
            self.progress = progress;
            self.texts.elapsed = ui::duration(progress.0);
            self.texts.left = progress
                .1
                .map(|l| format!("-{}", ui::duration(l)))
                .unwrap_or_default();
            let due = self.last_draw.map_or(now, |t| t + PROGRESS_EVERY);
            if self.dirty || now >= due {
                self.dirty = true;
                self.wake = None;
            } else {
                self.wake = Some(due);
            }
        }
    }

    /// The frame was drawn at `now`.
    pub fn drawn(&mut self, now: Instant) {
        self.dirty = false;
        self.wake = None;
        self.last_draw = Some(now);
    }

    fn texts_of(&mut self, cx: &Cx) {
        let item = self.shown.item.as_ref();
        self.texts.title = item.map(item_title).unwrap_or_default();
        self.texts.artist = item
            .and_then(|i| i.artist.clone())
            .unwrap_or_else(|| cx.t("player.artist.unknown"));
        // The year is the library's (the daemon's item carries no year).
        let year = item.and_then(|i| {
            let path = Path::new(&i.path);
            let index = cx.library.index();
            index
                .entries
                .iter()
                .find(|e| e.path == path)
                .and_then(|e| e.year)
        });
        self.texts.caps = item
            .and_then(|i| i.album.as_deref())
            .filter(|a| !a.trim().is_empty())
            .map(|a| match year {
                Some(y) => format!("{} · {y}", a.to_uppercase()),
                None => a.to_uppercase(),
            })
            .unwrap_or_default();
        self.texts.pills = pills(
            cx,
            self.track.as_deref(),
            self.shown.audio.as_ref(),
            self.depth,
            self.size,
            self.shown.dur,
        );
    }
}

/// The progress of `snap` on a bar `bar_w` px wide.
fn progress_of(snap: Option<&Snapshot>, bar_w: i32) -> Progress {
    let Some(s) = snap.filter(|s| s.item.is_some()) else {
        return (0, None, 0);
    };
    let pos = s.pos.max(0.);
    let elapsed = pos.floor() as u32;
    match s.dur.filter(|d| *d > 0.) {
        Some(dur) => {
            let left = (dur - pos).max(0.).ceil() as u32;
            let filled = ((pos / dur).clamp(0., 1.) * f64::from(bar_w.max(0))).round() as i32;
            (elapsed, Some(left), filled)
        }
        None => (elapsed, None, 0),
    }
}

/// F038: the format in capitals, the rate, the file's bit depth (else
/// the bitrate, estimated from the size and length while mpv has not said
/// it) and the channels.
fn pills(
    cx: &Cx,
    path: Option<&Path>,
    audio: Option<&AudioInfo>,
    depth: Option<u8>,
    size: Option<u64>,
    dur: Option<u32>,
) -> Vec<String> {
    let mut out = Vec::with_capacity(4);
    let format = path
        .and_then(Path::extension)
        .map(|e| e.to_string_lossy().to_uppercase())
        .or_else(|| audio.map(|a| a.codec.to_uppercase()))
        .filter(|f| !f.is_empty());
    out.extend(format);
    let decimal = cx.t("details.decimal");
    if let Some(rate) = audio.map(|a| a.rate).filter(|r| *r > 0) {
        let khz = if rate % 1000 == 0 {
            (rate / 1000).to_string()
        } else {
            format!("{:.1}", f64::from(rate) / 1000.).replace('.', &decimal)
        };
        out.push(cx.i18n.format("player.audio.khz", &[("value", &khz)]));
    }
    // The depth the file stores (S08a's "16 bit"), never the decoder's
    // (`AudioInfo::bits`: FFmpeg gives s32 for a 24-bit FLAC, float for
    // lossy formats). Lossy files have none: they show the bitrate.
    if let Some(depth) = depth {
        out.push(
            cx.i18n
                .format("player.audio.bits", &[("value", &depth.to_string())]),
        );
        push_channels(cx, audio, &mut out);
        return out;
    }
    let bits = audio
        .and_then(|a| a.bitrate)
        .filter(|b| *b > 0)
        .or_else(|| {
            let (size, dur) = (size?, dur.filter(|d| *d > 0)?);
            u32::try_from(size.saturating_mul(8) / u64::from(dur)).ok()
        });
    if let Some(bits) = bits {
        let kbps = ((f64::from(bits) / 1000.).round() as u32).to_string();
        out.push(cx.i18n.format("player.audio.kbps", &[("value", &kbps)]));
    }
    push_channels(cx, audio, &mut out);
    out
}

/// The last pill: Mono, Estéreo or "6 canais".
fn push_channels(cx: &Cx, audio: Option<&AudioInfo>, out: &mut Vec<String>) {
    match audio.map(|a| a.channels) {
        Some(1) => out.push(cx.t("player.audio.mono")),
        Some(2) => out.push(cx.t("player.audio.stereo")),
        Some(n) if n > 2 => out.push(cx.i18n.plural(
            "player.audio.channels",
            f64::from(n),
            &[("count", &n.to_string())],
        )),
        _ => {}
    }
}

impl Screen for MusicScreen {
    fn id(&self) -> ScreenId {
        self.tab.id()
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::Start => {
                screens::command(cx, Command::Toggle);
                return Nav::Stay;
            }
            Button::L => {
                screens::command(cx, Command::Prev);
                return Nav::Stay;
            }
            Button::R => {
                screens::command(cx, Command::Next);
                return Nav::Stay;
            }
            // On S08a, with the focus on the buttons, Left/Right pick one.
            Button::Left | Button::Right
                if self.tab == MusicTab::NowPlaying && self.buttons.is_some() =>
            {
                let i = self.buttons.unwrap_or(2);
                self.buttons = Some(if b == Button::Left {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(4)
                });
                return Nav::Stay;
            }
            Button::Left | Button::Right => {
                let secs = if b == Button::Left { -10. } else { 10. };
                screens::command(
                    cx,
                    Command::Seek {
                        secs,
                        relative: true,
                    },
                );
                return Nav::Stay;
            }
            Button::Select => return screens::open(ScreenId::S10c),
            _ => {}
        }
        match (self.tab, b) {
            (MusicTab::NowPlaying, Button::Down) => {
                self.buttons.get_or_insert(2);
                Nav::Stay
            }
            (MusicTab::NowPlaying, Button::Up) => {
                self.buttons = None;
                Nav::Stay
            }
            (MusicTab::NowPlaying, Button::A) if self.buttons.is_some() => {
                self.press_button(cx, self.buttons.unwrap_or(2));
                Nav::Stay
            }
            (MusicTab::NowPlaying | MusicTab::Lyrics, Button::A) => {
                screens::command(cx, Command::Toggle);
                Nav::Stay
            }
            (MusicTab::NowPlaying, Button::Y) | (MusicTab::Folder, Button::Y) => {
                self.set_tab(cx, MusicTab::Lyrics);
                Nav::Stay
            }
            (MusicTab::NowPlaying | MusicTab::Lyrics | MusicTab::Folder, Button::X) => {
                self.set_tab(cx, MusicTab::Queue);
                Nav::Stay
            }
            (MusicTab::Queue, Button::X) => {
                self.set_tab(cx, MusicTab::Folder);
                Nav::Stay
            }
            (MusicTab::Lyrics, Button::Up | Button::Down) => {
                let plain = self.lyrics.as_ref().filter(|l| !l.timed());
                if let Some(l) = plain {
                    let last = l.lines.len().saturating_sub(1);
                    self.lyric_top = if b == Button::Up {
                        self.lyric_top.saturating_sub(1)
                    } else {
                        (self.lyric_top + 1).min(last)
                    };
                }
                Nav::Stay
            }
            (MusicTab::Queue, Button::Up) => {
                self.queue.up_down(cx, -1);
                Nav::Stay
            }
            (MusicTab::Queue, Button::Down) => {
                self.queue.up_down(cx, 1);
                Nav::Stay
            }
            (MusicTab::Queue, Button::A) => {
                self.queue.play(cx);
                Nav::Stay
            }
            (MusicTab::Queue, Button::Y) => {
                self.queue.remove(cx);
                Nav::Stay
            }
            (MusicTab::Folder, Button::Up) => {
                self.folder.up_down(-1);
                Nav::Stay
            }
            (MusicTab::Folder, Button::Down) => {
                self.folder.up_down(1);
                Nav::Stay
            }
            (MusicTab::Folder, Button::A) => self.folder.open_focused(cx),
            (MusicTab::Folder, Button::B) => self.folder.up(cx),
            (_, Button::B) => Nav::Pop,
            _ => Nav::Stay,
        }
    }

    fn trigger(&mut self, t: Trigger, cx: &mut Cx) -> Nav {
        if self.tab == MusicTab::Queue {
            self.dirty = true;
            self.queue.shift(cx, if t == Trigger::L2 { -1 } else { 1 });
        } else if t == Trigger::R2 {
            return screens::open(ScreenId::S08e);
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let now = Instant::now();
        self.observe(cx, now);
        let m = cx.m;
        let l = layout(&m, !self.texts.caps.is_empty());
        // Covers: what plays first, then the queue's rows on screen.
        let side = cover_side(&m);
        self.asked.clear();
        if let Some(t) = &self.track {
            self.asked.push(t.clone());
        }
        let content = pane_content(&m, l.pane);
        if self.tab == MusicTab::Queue {
            self.queue.shown(cx, content, &mut self.asked);
        }
        f.covers.request(&self.asked, side);

        self.draw_wash(f, cx)?;
        chrome::top_bar(f, cx, Some(&cx.t("player.title.library")), "")?;
        if self.track.is_none() {
            let top = m.top_h;
            let bottom = m.h as i32 - m.foot_h;
            ui::empty(f, cx, (top, bottom), &cx.t("player.music.nothing"), None)?;
        } else if self.tab == MusicTab::NowPlaying {
            self.draw_now(f, cx, &l, side)?;
        } else {
            self.draw_split(f, cx, &l, side)?;
        }
        chrome::footer_with(f, cx, self.hints(), false)?;
        ui::toast(f, cx)?;
        self.drawn(now);
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match self.tab {
            MusicTab::NowPlaying => HINTS_NOW,
            MusicTab::Lyrics => HINTS_LYRICS,
            MusicTab::Queue => HINTS_QUEUE,
            MusicTab::Folder => HINTS_FOLDER,
        }
    }

    fn dirty(&self) -> bool {
        self.dirty || self.wake.is_some_and(|w| Instant::now() >= w)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn playback(&mut self, cx: &Cx) {
        self.observe(cx, Instant::now());
    }

    fn wake_at(&self) -> Option<Instant> {
        self.wake
    }
}

/// The pane's list area: inside its border and padding, under its tabs.
fn pane_content(m: &Metrics, pane: Rect) -> Rect {
    let inset = 1 + m.px(8.);
    let top = pane.y() + inset + m.px(32.) + m.px(6.);
    let bottom = pane.bottom() - inset;
    Rect::new(
        pane.x() + inset,
        top,
        (pane.width() as i32 - 2 * inset).max(1) as u32,
        (bottom - top).max(1) as u32,
    )
}

/// `.lyr p` colours: before, now, after (#EBEBF533, --text, #EBEBF54D).
fn lyric_ink(cx: &Cx, i: usize, current: Option<usize>) -> Rgba {
    let t = cx.theme.text_secondary;
    let dim = |a: u8| Rgba { a, ..t };
    match current {
        Some(c) if i == c => cx.theme.text,
        Some(c) if i < c => dim(0x33),
        _ => dim(0x4D),
    }
}

impl MusicScreen {
    /// `lib.js` `wash` and `.veil`: the cover's colours, blurred, behind a
    /// darkening veil. The mesh is made once per song and size.
    fn draw_wash(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        draw_wash(&mut self.wash, f, cx, self.track.as_deref())
    }

    fn draw_now(&mut self, f: &mut Frame, cx: &Cx, l: &Layout, side: u32) -> Result<(), String> {
        let m = cx.m;
        let track = self.track.clone();
        ui::cover(
            f,
            cx,
            track.as_deref(),
            side,
            l.art,
            16. * m.scale,
            Icon::Svg(icons::MUSIC),
        )?;
        let info = l.info;
        let align = if l.square { Align::Center } else { Align::Left };
        let mut col = Col {
            y: l.info_y,
            scale: m.scale,
        };
        let (x, w) = (info.x(), info.width());
        if !self.texts.caps.is_empty() {
            let size = tpx(&m, 14.);
            let st = Style {
                tracking: tracking(0.12, size),
                ..style(Face::Semibold, size, cx.theme.text_secondary)
            };
            let (y, h) = col.take(CAPS_H);
            f.text(&self.texts.caps, st, Rect::new(x, y, w, h as u32), align)?;
            col.skip(6.);
        }
        let size = tpx(&m, 28.);
        let st = Style {
            tracking: tracking(-0.022, size),
            ..style(Face::Bold, size, cx.theme.text)
        };
        let (y, h) = col.take(TITLE_H);
        f.text(&self.texts.title, st, Rect::new(x, y, w, h as u32), align)?;
        col.skip(6.);
        let size = tpx(&m, 17.);
        let st = style(Face::Regular, size, cx.theme.text_secondary);
        let (y, h) = col.take(ARTIST_H);
        f.text(&self.texts.artist, st, Rect::new(x, y, w, h as u32), align)?;
        col.skip(6.);
        let (y, h) = col.take(22.);
        self.draw_pills(f, cx, (x, y, w as i32, h), l.square)?;
        col.skip(6. + 8.);
        let bar_focus = self.tab == MusicTab::NowPlaying && self.buttons.is_none();
        self.draw_progress(f, cx, &mut col, x, w as i32, 6., bar_focus)?;
        col.skip(6. + 6.);
        let (y, h) = col.take(56.);
        let mid = y + h / 2;
        let sizes = [40., 40., 56., 40., 40.].map(|s| m.px(s));
        let centers = if l.square {
            // `.sq .pl .info` centers its children: the buttons side by side.
            let total: i32 = sizes.iter().sum();
            let mut cx0 = (m.w as i32 - total) / 2;
            sizes.map(|s| {
                let c = cx0 + s / 2;
                cx0 += s;
                c
            })
        } else {
            spread(x, w as i32, sizes)
        };
        self.draw_transport(f, cx, mid, centers, (m.px(20.), m.px(26.)), self.buttons)?;
        col.skip(6. + 4.);
        // `.vol`: the icon and the bar; centered on square screens, where
        // the bar has no width (`.sq .pl .info` shrinks it to nothing).
        let icon = m.px(16.);
        let (y, h) = col.take(16.);
        let vmid = y + h / 2;
        let ix = if l.square { (m.w as i32 - icon) / 2 } else { x };
        f.icon(
            Glyph::Sound,
            ui::square(ix + icon / 2, vmid, icon),
            cx.theme.text_secondary,
        )?;
        if !l.square {
            let bx = x + icon + m.px(10.);
            let bw = x + w as i32 - bx;
            let volume = i32::from(self.shown.volume.min(100));
            bar(
                f,
                cx,
                Rect::new(bx, vmid - m.px(3.), bw.max(1) as u32, m.px(6.) as u32),
                bw * volume / 100,
            )?;
        }
        Ok(())
    }

    /// The pills (`.meta`) from `x`, or centered in `w` on square screens.
    fn draw_pills(
        &self,
        f: &mut Frame,
        cx: &Cx,
        (x, y, w, h): (i32, i32, i32, i32),
        center: bool,
    ) -> Result<(), String> {
        let m = cx.m;
        let st = style(Face::Semibold, tpx(&m, 14.), cx.theme.text);
        let (pad, gap) = (m.px(8.), m.px(6.));
        let widths: Vec<i32> = self
            .texts
            .pills
            .iter()
            .map(|p| f.measure(p, st) as i32 + 2 * pad)
            .collect();
        // As many as fit on the line.
        let mut n = 0;
        let mut total = 0;
        for pw in &widths {
            let next = total + if n > 0 { gap } else { 0 } + pw;
            if next > w {
                break;
            }
            total = next;
            n += 1;
        }
        let mut px = if center { x + (w - total) / 2 } else { x };
        let lh = line_h(st.size);
        for (p, pw) in self.texts.pills.iter().zip(&widths).take(n) {
            let rect = Rect::new(px, y, *pw as u32, h as u32);
            f.fill(rect, h as f32 / 2., white(0x1F))?;
            f.text(
                p,
                st,
                Rect::new(px, y + (h - lh as i32) / 2, *pw as u32, lh),
                Align::Center,
            )?;
            px += pw + gap;
        }
        Ok(())
    }

    /// The bar and the times under it (`.col-f`, `gap` reference px
    /// between them).
    fn draw_progress(
        &self,
        f: &mut Frame,
        cx: &Cx,
        col: &mut Col,
        x: i32,
        w: i32,
        gap: f32,
        focused: bool,
    ) -> Result<(), String> {
        let m = cx.m;
        let (y, bh) = col.take(6.);
        // With the focus (Left/Right seek) the bar carries a knob at the
        // position, as the video's does.
        let (by, bh2) = if focused {
            (y - m.px(1.), bh + m.px(2.))
        } else {
            (y, bh)
        };
        bar(
            f,
            cx,
            Rect::new(x, by, w.max(1) as u32, bh2.max(1) as u32),
            self.progress.2,
        )?;
        if focused {
            let knob = m.px(14.);
            let at = (x + self.progress.2.clamp(0, w)).clamp(x + knob / 2, x + w - knob / 2);
            f.fill(
                ui::square(at, y + bh / 2, knob),
                knob as f32 / 2.,
                cx.theme.text,
            )?;
        }
        col.skip(gap);
        let size = tpx(&m, 14.);
        let st = style(Face::Regular, size, cx.theme.text_secondary);
        let (ty, th) = col.take(TIMES_H);
        let lb = line_h(size);
        let by = ty + (th - lb as i32) / 2;
        let half = (w / 2).max(1) as u32;
        f.text(
            &self.texts.elapsed,
            st,
            Rect::new(x, by, half, lb),
            Align::Left,
        )?;
        f.text(
            &self.texts.left,
            st,
            Rect::new(x + w - half as i32, by, half, lb),
            Align::Right,
        )
    }

    /// Shuffle, previous, play/pause, next, repeat (`.trans`) on the line
    /// `mid`, at `centers`; `(icon, big icon)` sizes.
    fn draw_transport(
        &self,
        f: &mut Frame,
        cx: &Cx,
        mid: i32,
        centers: [i32; 5],
        sizes: (i32, i32),
        focus: Option<usize>,
    ) -> Result<(), String> {
        let state = Transport {
            playing: self.shown.playing,
            shuffle: self.shown.shuffle,
            repeat: self.shown.repeat,
        };
        transport(f, cx, mid, centers, sizes, focus, state)
    }

    fn draw_split(&mut self, f: &mut Frame, cx: &Cx, l: &Layout, side: u32) -> Result<(), String> {
        let m = cx.m;
        let track = self.track.clone();
        ui::cover(
            f,
            cx,
            track.as_deref(),
            side,
            l.mini_art,
            14. * m.scale,
            Icon::Svg(icons::MUSIC),
        )?;
        let (x, w) = (l.mini.x(), l.mini.width() as i32);
        let mut col = Col {
            y: l.mini_y,
            scale: m.scale,
        };
        let size = tpx(&m, 18.);
        let st = Style {
            tracking: tracking(-0.01, size),
            ..style(Face::Semibold, size, cx.theme.text)
        };
        let (y, h) = col.take(MINI_TITLE_H);
        f.text(
            &self.texts.title,
            st,
            Rect::new(x, y, w as u32, h as u32),
            Align::Left,
        )?;
        col.skip(5.);
        let size = tpx(&m, 15.);
        let st = style(Face::Regular, size, cx.theme.text_secondary);
        let (y, h) = col.take(MINI_ARTIST_H);
        f.text(
            &self.texts.artist,
            st,
            Rect::new(x, y, w as u32, h as u32),
            Align::Left,
        )?;
        col.skip(5.);
        // `.mini` spaces the bar and the times by its own gap (5).
        self.draw_progress(f, cx, &mut col, x, w, 5., false)?;
        col.skip(5. + 2.);
        let (y, h) = col.take(44.);
        let sizes = [34., 34., 44., 34., 34.].map(|s| m.px(s));
        let centers = spread(x, w, sizes);
        self.draw_transport(
            f,
            cx,
            y + h / 2,
            centers,
            (m.px(18.), m.px(21.)),
            (self.tab == MusicTab::Lyrics).then_some(2),
        )?;

        // The pane.
        f.panel(l.pane, 20. * m.scale, glass(cx))?;
        pane_tabs(f, cx, l.pane, self.tab)?;
        let content = pane_content(&m, l.pane);
        match self.tab {
            MusicTab::Lyrics => self.draw_lyrics(f, cx, content),
            MusicTab::Queue => self.queue.draw(f, cx, content, side),
            MusicTab::Folder => self.folder.draw(f, cx, content),
            MusicTab::NowPlaying => Ok(()),
        }
    }

    /// `.lyr`: timed lyrics with the line playing in the middle, the ones
    /// before dimmer than the ones to come; plain lyrics from `lyric_top`.
    fn draw_lyrics(&mut self, f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
        let m = cx.m;
        let Some(lyrics) = self.lyrics.as_ref() else {
            let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            let h = line_h(st.size);
            let y = area.y() + (area.height() as i32 - h as i32) / 2;
            return f.text(
                &cx.t("player.music.no_lyrics"),
                st,
                Rect::new(area.x(), y, area.width(), h),
                Align::Center,
            );
        };
        let size = tpx(&m, if m.class == Class::Square { 24. } else { 22. });
        let st = Style {
            tracking: tracking(-0.015, size),
            ..style(Face::Bold, size, cx.theme.text)
        };
        let line = (f32::from(size) * 1.2).round() as i32;
        let gap = m.px(12.);
        let x = area.x() + m.px(12.);
        let w = area.width() as i32 - 2 * m.px(12.);
        let top = area.y() + m.px(6.);
        let bottom = area.bottom() - m.px(6.);
        if w != self.wrap_w {
            self.wrap_w = w;
            self.wrapped.iter_mut().for_each(|l| *l = None);
        }
        let n = lyrics.lines.len();
        self.wrapped.resize(n, None);
        let mut wrap = |f: &mut Frame, i: usize| -> usize {
            if self.wrapped[i].is_none() {
                self.wrapped[i] = Some(ui::wrap2(f, &lyrics.lines[i].1, st, w));
            }
            self.wrapped[i].as_ref().map_or(1, |v| v.len().max(1))
        };
        // Which lines go where: (line, top).
        let mut placed: Vec<(usize, i32)> = Vec::with_capacity(16);
        if lyrics.timed() {
            let c = self.lyric_line.unwrap_or(0).min(n.saturating_sub(1));
            let ch = wrap(f, c) as i32 * line;
            let cy = (top + bottom) / 2 - ch / 2;
            placed.push((c, cy));
            let mut up = cy;
            for i in (0..c).rev() {
                let h = wrap(f, i) as i32 * line;
                if up - gap - h < top {
                    break;
                }
                up -= gap + h;
                placed.push((i, up));
            }
            let mut down = cy + ch;
            for i in c + 1..n {
                let h = wrap(f, i) as i32 * line;
                if down + gap + h > bottom {
                    break;
                }
                placed.push((i, down + gap));
                down += gap + h;
            }
        } else {
            let mut y = top;
            for i in self.lyric_top.min(n.saturating_sub(1))..n {
                let h = wrap(f, i) as i32 * line;
                if y + h > bottom {
                    break;
                }
                placed.push((i, y));
                y += h + gap;
            }
        }
        let lb = line_h(size);
        let timed = lyrics.timed();
        for (i, y) in placed {
            let ink = if timed {
                lyric_ink(cx, i, self.lyric_line)
            } else {
                cx.theme.text_secondary
            };
            let st = Style { color: ink, ..st };
            let mut ly = y;
            if let Some(parts) = &self.wrapped[i] {
                for part in parts {
                    // The 1.2 line box holds a 1.32 text box centered on it.
                    let by = ly + (line - lb as i32) / 2;
                    let by = by.max(area.y());
                    f.text(part, st, Rect::new(x, by, w.max(1) as u32, lb), Align::Left)?;
                    ly += line;
                }
            }
        }
        Ok(())
    }
}

/// `justify-content: space-between` of `sizes` over `w` from `x`: their
/// centers.
pub(crate) fn spread(x: i32, w: i32, sizes: [i32; 5]) -> [i32; 5] {
    let total: i32 = sizes.iter().sum();
    let space = (w - total).max(0) as f32 / 4.;
    let mut at = x as f32;
    sizes.map(|s| {
        let c = at + s as f32 / 2.;
        at += s as f32 + space;
        c.round() as i32
    })
}

/// `.bar`: the track (#FFFFFF2E) and `filled` px of the text colour.
pub(crate) fn bar(f: &mut Frame, cx: &Cx, rect: Rect, filled: i32) -> Result<(), String> {
    let radius = rect.height() as f32 / 2.;
    f.fill(rect, radius, white(0x2E))?;
    let filled = filled.clamp(0, rect.width() as i32);
    if filled > 0 {
        let fill = Rect::new(rect.x(), rect.y(), filled as u32, rect.height());
        f.fill(fill, radius, cx.theme.text)?;
    }
    Ok(())
}

/// The pane's tabs (`pane`, `tabs(.., false)`): Letras, Fila, Pasta with
/// their icons, no L1/R1, 32 high.
fn pane_tabs(f: &mut Frame, cx: &Cx, pane: Rect, tab: MusicTab) -> Result<(), String> {
    let m = cx.m;
    let st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
    let on = style(Face::Semibold, m.hint_px, cx.theme.text);
    let tabs: [(Icon, &str, MusicTab); 3] = [
        (
            Icon::Svg(icons::MIC_VOCAL),
            "player.music.lyrics",
            MusicTab::Lyrics,
        ),
        (
            Icon::Svg(icons::LIST_MUSIC),
            "player.music.queue",
            MusicTab::Queue,
        ),
        (
            Icon::Glyph(Glyph::Folder),
            "player.music.folder",
            MusicTab::Folder,
        ),
    ];
    let icon = m.hint_px as i32;
    let (pad_in, gap_in, tab_pad, icon_gap) = (m.px(3.), m.px(2.), m.px(12.), m.px(6.));
    let labels = tabs.map(|(_, key, _)| cx.t(key));
    let widths: Vec<i32> = labels
        .iter()
        .map(|s| {
            tab_pad + icon + icon_gap + f.measure(s, st).max(f.measure(s, on)) as i32 + tab_pad
        })
        .collect();
    let inner: i32 = widths.iter().sum::<i32>() + gap_in * (tabs.len() as i32 - 1);
    let cap_w = inner + 2 * pad_in;
    let h = m.px(32.);
    let top = pane.y() + 1 + m.px(8.);
    let x0 = pane.x() + (pane.width() as i32 - cap_w) / 2;
    f.panel(
        Rect::new(x0, top, cap_w as u32, h as u32),
        h as f32 / 2.,
        glass(cx),
    )?;
    let mid = top + h / 2;
    let tab_h = m.px(24.);
    let mut tx = x0 + pad_in;
    for (((mark, _, which), label), w) in tabs.iter().zip(&labels).zip(&widths) {
        let lit = *which == tab;
        if lit {
            f.fill(
                Rect::new(tx, mid - tab_h / 2, *w as u32, tab_h as u32),
                tab_h as f32 / 2.,
                white(0x29),
            )?;
        }
        let (st, ink) = if lit {
            (on, cx.theme.text)
        } else {
            (st, cx.theme.text_secondary)
        };
        let ix = tx + tab_pad;
        ui::icon(f, *mark, ui::square(ix + icon / 2, mid, icon), ink)?;
        chrome::label(f, label, st, ix + icon + icon_gap, mid)?;
        tx += w + gap_in;
    }
    Ok(())
}

fn color(c: [u8; 3], a: f32) -> Color {
    Color::RGBA(c[0], c[1], c[2], (a.clamp(0., 1.) * 255.).round() as u8)
}

/// The wash of `track`'s cover (the veil alone until its colours are
/// known), its mesh rebuilt only when they or the screen size change.
/// Soft ellipses of their own ([`glow`]): the splash's wash and the
/// glow under the Archer Player mark (onboarding.rs).
impl Wash {
    pub(crate) fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
    }

    pub(crate) fn draw(&self, f: &mut Frame) -> Result<(), String> {
        f.canvas
            .render_geometry(&self.vertices, None, self.indices.as_slice())
            .map_err(|e| e.to_string())
    }
}

pub(crate) fn draw_wash(
    wash: &mut Wash,
    f: &mut Frame,
    cx: &Cx,
    track: Option<&Path>,
) -> Result<(), String> {
    let (w, h) = (cx.m.w, cx.m.h);
    let palette = track.and_then(|t| f.covers.palette(t));
    let key = palette.map(|p| (p, w, h));
    if key != wash.key || wash.vertices.is_empty() {
        wash.key = key;
        build_wash(wash, palette, w as f32, h as f32);
    }
    f.canvas
        .render_geometry(&wash.vertices, None, wash.indices.as_slice())
}

/// One soft ellipse: `stops` of (fraction of the radius, alpha).
pub(crate) fn glow(
    wash: &mut Wash,
    (cx, cy): (f32, f32),
    (rx, ry): (f32, f32),
    c: [u8; 3],
    stops: &[(f32, f32)],
) {
    const SEGMENTS: usize = 40;
    let base = wash.vertices.len() as i32;
    let vertex = |x: f32, y: f32, a: f32| Vertex {
        position: FPoint::new(x, y),
        color: color(c, a),
        tex_coord: FPoint::new(0., 0.),
    };
    wash.vertices.push(vertex(cx, cy, stops[0].1));
    for &(t, a) in &stops[1..] {
        for k in 0..SEGMENTS {
            let angle = k as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            wash.vertices.push(vertex(
                cx + rx * t * angle.cos(),
                cy + ry * t * angle.sin(),
                a,
            ));
        }
    }
    let seg = SEGMENTS as i32;
    for k in 0..seg {
        let next = (k + 1) % seg;
        wash.indices.extend([base, base + 1 + k, base + 1 + next]);
    }
    for ring in 0..stops.len() as i32 - 2 {
        let inner = base + 1 + ring * seg;
        let outer = inner + seg;
        for k in 0..seg {
            let next = (k + 1) % seg;
            wash.indices.extend([
                inner + k,
                outer + k,
                outer + next,
                inner + k,
                outer + next,
                inner + next,
            ]);
        }
    }
}

/// The wash (`.bg .wash`: three radial gradients over a box 20 % bigger
/// than the screen, blurred, at 55 %) and the veil over it, for `palette`
/// (none: the veil alone).
fn build_wash(wash: &mut Wash, palette: Option<Palette>, w: f32, h: f32) {
    wash.vertices.clear();
    wash.indices.clear();
    const OPACITY: f32 = 0.55;
    if let Some([b, fig, third]) = palette {
        let (bx, by, bw, bh) = (-0.2 * w, -0.2 * h, 1.4 * w, 1.4 * h);
        let at = |x: f32, y: f32| (bx + x * bw, by + y * bh);
        // Back to front as CSS paints them: base, third, figure. The
        // blur softens the 70 % edge of the figure and the third.
        let soft = [
            (0., OPACITY),
            (0.35, OPACITY * 0.6),
            (0.7, OPACITY * 0.15),
            (1., 0.),
        ];
        let base = [(0., OPACITY), (0.5, OPACITY * 0.5), (1., 0.)];
        glow(wash, at(0.5, 0.5), (0.6 * bw, 0.6 * bh), b, &base);
        glow(wash, at(0.8, 0.7), (0.45 * bw, 0.5 * bh), third, &soft);
        glow(wash, at(0.2, 0.25), (0.4 * bw, 0.5 * bh), fig, &soft);
    }
    // `.veil`: #07070A from 0x55 at the top to 0xCC at 70 % and opaque at
    // the bottom.
    let veil = [0x07, 0x07, 0x0A];
    let base = wash.vertices.len() as i32;
    for (y, a) in [(0., 0x55), (0.7 * h, 0xCC), (h, 0xFF)] {
        for x in [0., w] {
            wash.vertices.push(Vertex {
                position: FPoint::new(x, y),
                color: Color::RGBA(veil[0], veil[1], veil[2], a),
                tex_coord: FPoint::new(0., 0.),
            });
        }
    }
    for band in 0..2 {
        let i = base + band * 2;
        wash.indices.extend([i, i + 1, i + 3, i, i + 3, i + 2]);
    }
}

/// What the transport row shows.
#[derive(Clone, Copy)]
pub(crate) struct Transport {
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: Option<Repeat>,
}

/// Shuffle, previous, play/pause, next, repeat (`.trans`) on the line
/// `mid`, at `centers`; `(icon, big icon)` sizes; `focus` rings a button.
pub(crate) fn transport(
    f: &mut Frame,
    cx: &Cx,
    mid: i32,
    centers: [i32; 5],
    (icon, big_icon): (i32, i32),
    focus: Option<usize>,
    state: Transport,
) -> Result<(), String> {
    let m = cx.m;
    let accent = cx.theme.highlight_bg;
    // The other buttons: a ring as big as the play circle's small
    // neighbours (`.trans` 40/34 px), round.
    if let Some(i) = focus.filter(|i| *i != 2 && *i < 5) {
        let side = icon * 2;
        let r = ui::square(centers[i], mid, side);
        f.fill(r, side as f32 / 2., white(0x26))?;
        ui::ring(f, cx, r, side as f32 / 2., 2.)?;
    }
    let shuffle = if state.shuffle {
        accent
    } else {
        cx.theme.text_secondary
    };
    f.svg(icons::SHUFFLE, ui::square(centers[0], mid, icon), shuffle)?;
    f.svg(
        icons::SKIP_BACK,
        ui::square(centers[1], mid, icon),
        cx.theme.text,
    )?;
    let big = if icon > m.px(19.) {
        m.px(56.)
    } else {
        m.px(44.)
    };
    let circle = ui::square(centers[2], mid, big);
    f.fill(circle, big as f32 / 2., cx.theme.text)?;
    if focus == Some(2) {
        ui::ring(f, cx, circle, big as f32 / 2., 2.)?;
    }
    let glyph = if state.playing {
        icons::PAUSE_FILLED
    } else {
        icons::PLAY_FILLED
    };
    let black = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    f.svg(glyph, ui::square(centers[2], mid, big_icon), black)?;
    f.svg(
        icons::SKIP_FORWARD,
        ui::square(centers[3], mid, icon),
        cx.theme.text,
    )?;
    let (repeat, ink) = match state.repeat {
        Some(Repeat::One) => (icons::REPEAT_1, accent),
        Some(Repeat::All) => (icons::REPEAT, accent),
        _ => (icons::REPEAT, cx.theme.text_secondary),
    };
    f.svg(repeat, ui::square(centers[4], mid, icon), ink)
}
