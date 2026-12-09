//! The music player's Fila (S08c) and Pasta (S08d) panes (`media.js`,
//! `pane`): the queue the daemon announced, reordered with L2/R2 and
//! trimmed with Y (F039), and the folder of what plays, listed from the
//! disk like S07f without its videos. Rows are laid out only when shown
//! and covers asked only for those.
use crate::app::{Cx, Frame};
use crate::chrome::style;
use crate::nav::Nav;
use crate::screens;
use crate::screens::folders::{list_dir, tile, Line, Listing, What};
use crate::screens::ui::{self, Lead, Row, Scroll, Trail};
use archr_player_proto::{Command, Kind};
use archr_ui::kit::{Align, Face};
use sdl2::rect::Rect;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// How many rows of `pitch` fit in `area` (the last may use the list's
/// 8 px of focus room, `.fit`).
/// Counted in fractional pixels as the browser lays rows out: whole
/// pixels per row would fit one more on 1024x768.
fn fitting(cx: &Cx, area: Rect, _pitch: i32) -> usize {
    let s = cx.m.scale;
    let room = area.height() as f32 + 8. * s + 2. * s;
    ((room / (56. * s)).floor() as usize).max(1)
}

/// A line of text centered in `area` (an empty pane's message).
fn message(f: &mut Frame, cx: &Cx, area: Rect, text: &str) -> Result<(), String> {
    let st = style(Face::Regular, cx.m.hint_px, cx.theme.text_secondary);
    let h = crate::chrome::line_h(st.size);
    let y = area.y() + (area.height() as i32 - h as i32) / 2;
    f.text(
        text,
        st,
        Rect::new(area.x(), y, area.width(), h),
        Align::Center,
    )
}

/// The title a queue item shows: its tag, else its file name.
pub(crate) fn item_title(item: &archr_player_proto::Item) -> String {
    item.title.clone().unwrap_or_else(|| {
        Path::new(&item.path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

/// S08c: the queue.
#[derive(Default)]
pub struct QueuePane {
    /// `DaemonLink::queue_rev` of the list below; None before the first.
    rev: Option<u64>,
    pub scroll: Scroll,
    /// Each item's length from the library ("3:32"), empty when unknown.
    lengths: Vec<String>,
    /// Each item's title.
    titles: Vec<String>,
}

impl QueuePane {
    /// Takes the queue the daemon announced last: the lengths come from
    /// the library, the focus on what plays the first time.
    pub fn sync(&mut self, cx: &Cx) -> bool {
        let rev = cx.daemon.queue_rev();
        if self.rev == Some(rev) {
            return false;
        }
        let first = self.rev.is_none();
        self.rev = Some(rev);
        let queue = cx.daemon.queue();
        let index = cx.library.index();
        let lengths: HashMap<&Path, u32> = index
            .entries
            .iter()
            .filter_map(|e| Some((e.path.as_path(), e.duration?)))
            .collect();
        self.lengths = queue
            .iter()
            .map(|i| {
                lengths
                    .get(Path::new(&i.path))
                    .map(|&d| ui::duration(d))
                    .unwrap_or_default()
            })
            .collect();
        self.titles = queue.iter().map(item_title).collect();
        if first {
            self.focus_playing(cx);
        }
        self.scroll.clamp(queue.len());
        true
    }

    /// The focus on what plays.
    pub fn focus_playing(&mut self, cx: &Cx) {
        let at = cx.now_playing.as_ref().map_or(0, |s| s.index);
        self.scroll.focus = at.min(cx.daemon.queue().len().saturating_sub(1));
    }

    pub fn up_down(&mut self, cx: &Cx, delta: isize) {
        self.scroll.step(cx.daemon.queue().len(), delta);
    }

    /// A plays the focused item.
    pub fn play(&mut self, cx: &mut Cx) {
        if self.scroll.focus < cx.daemon.queue().len() {
            screens::command(
                cx,
                Command::Jump {
                    index: self.scroll.focus,
                },
            );
        }
    }

    /// Y takes the focused item out, never the last one (F039).
    pub fn remove(&mut self, cx: &mut Cx) {
        let len = cx.daemon.queue().len();
        if len > 1 && self.scroll.focus < len {
            screens::command(
                cx,
                Command::QueueRemove {
                    index: self.scroll.focus,
                },
            );
        }
    }

    /// L2 (-1) and R2 (+1) move the focused item; the focus goes with it.
    pub fn shift(&mut self, cx: &mut Cx, delta: isize) {
        let len = cx.daemon.queue().len() as isize;
        let from = self.scroll.focus as isize;
        let to = from + delta;
        if from >= len || to < 0 || to >= len {
            return;
        }
        screens::command(
            cx,
            Command::QueueMove {
                from: from as usize,
                to: to as usize,
            },
        );
        self.scroll.focus = to as usize;
    }

    /// The items on screen when `area` shows the list: their paths, for
    /// the covers asked.
    pub fn shown(&mut self, cx: &Cx, area: Rect, out: &mut Vec<PathBuf>) {
        let queue = cx.daemon.queue();
        let pitch = cx.m.row2_h + cx.m.row_gap;
        let lines = fitting(cx, area, pitch);
        let first = self.scroll.view(queue.len(), 1, lines);
        for item in queue.iter().skip(first).take(lines) {
            let path = Path::new(&item.path);
            if !out.iter().any(|p| p == path) {
                out.push(path.to_path_buf());
            }
        }
    }

    pub fn draw(&mut self, f: &mut Frame, cx: &Cx, area: Rect, side: u32) -> Result<(), String> {
        let m = cx.m;
        let queue = cx.daemon.queue();
        if queue.is_empty() {
            return message(f, cx, area, &cx.t("player.music.queue_empty"));
        }
        let playing = cx.now_playing.as_ref().map(|s| s.index);
        let pitch = m.row2_h + m.row_gap;
        let lines = fitting(cx, area, pitch);
        let first = self.scroll.view(queue.len(), 1, lines);
        let mut y = area.y();
        for (n, item) in queue.iter().enumerate().skip(first).take(lines) {
            let now = playing == Some(n);
            let title = self.titles.get(n).map_or("", String::as_str);
            let mut row = Row::new(title);
            row.sub = item.artist.as_deref().or(item.album.as_deref());
            row.value = self
                .lengths
                .get(n)
                .filter(|l| !l.is_empty())
                .map(String::as_str);
            row.lead = Lead::Cover(Some(Path::new(&item.path)), 40.);
            row.trail = if now { Trail::Bars } else { Trail::None };
            row.focus = n == self.scroll.focus;
            row.playing = now;
            row.cover_side = side;
            ui::row(
                f,
                cx,
                Rect::new(area.x(), y, area.width(), m.row2_h as u32),
                &row,
            )?;
            y += pitch;
        }
        Ok(())
    }
}

/// S08d: the folder of what plays.
#[derive(Default)]
pub struct FolderPane {
    dir: Option<PathBuf>,
    lines: Vec<Line>,
    pub scroll: Scroll,
}

impl FolderPane {
    /// The folder shown; None until the pane is first opened.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Opens on the folder of `track` (Músicas when nothing plays), the
    /// focus on it.
    pub fn open(&mut self, cx: &Cx, track: Option<&Path>) {
        let dir = track
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cx.at("/storage/roms/music"));
        self.enter(cx, dir, track);
    }

    fn enter(&mut self, cx: &Cx, dir: PathBuf, focus: Option<&Path>) {
        self.lines = list_dir(cx, &dir, Listing::Music);
        self.dir = Some(dir);
        self.scroll = Scroll::default();
        if let Some(at) = focus.and_then(|p| self.lines.iter().position(|l| l.path == p)) {
            self.scroll.focus = at;
        }
    }

    pub fn up_down(&mut self, delta: isize) {
        self.scroll.step(self.lines.len(), delta);
    }

    /// A: enters a folder, loads a list, or plays a song with the folder's
    /// songs around it (KPlayer's `build_queue`).
    pub fn open_focused(&mut self, cx: &mut Cx) -> Nav {
        let Some(line) = self.lines.get(self.scroll.focus) else {
            return Nav::Stay;
        };
        match line.what {
            What::Dir => {
                let dir = line.path.clone();
                self.enter(cx, dir, None);
            }
            What::Playlist => {
                let path = line.path.clone();
                screens::play_playlist(cx, &path);
            }
            What::Audio | What::Video => {
                let what = line.what;
                let same: Vec<&Line> = self.lines.iter().filter(|l| l.what == what).collect();
                let start = same.iter().position(|l| l.path == line.path).unwrap_or(0);
                let items = same.iter().map(|l| l.item()).collect();
                screens::load(cx, Kind::Music, items, start);
            }
        }
        Nav::Stay
    }

    /// B: the folder above, the focus on the one left; back out of the
    /// player from the device's root.
    pub fn up(&mut self, cx: &Cx) -> Nav {
        let Some(dir) = self.dir.clone() else {
            return Nav::Pop;
        };
        let top = cx.at("/");
        match dir.parent() {
            Some(parent) if dir != top => {
                let parent = parent.to_path_buf();
                self.enter(cx, parent, Some(&dir));
                Nav::Stay
            }
            _ => Nav::Pop,
        }
    }

    pub fn draw(&mut self, f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
        let m = cx.m;
        if self.lines.is_empty() {
            return message(f, cx, area, &cx.t("player.empty.folder"));
        }
        let track = cx
            .now_playing
            .as_ref()
            .and_then(|s| s.item.as_ref())
            .map(|i| Path::new(&i.path));
        let pitch = m.row2_h + m.row_gap;
        let lines = fitting(cx, area, pitch);
        let first = self.scroll.view(self.lines.len(), 1, lines);
        let mut y = area.y();
        for (n, line) in self.lines.iter().enumerate().skip(first).take(lines) {
            let (mark, color) = tile(cx, line.what);
            let mut row = Row::new(&line.name);
            row.sub = (!line.sub.is_empty()).then_some(line.sub.as_str());
            row.lead = Lead::Tile(color, mark);
            row.focus = n == self.scroll.focus;
            row.playing = Some(line.path.as_path()) == track;
            ui::row(
                f,
                cx,
                Rect::new(area.x(), y, area.width(), m.row2_h as u32),
                &row,
            )?;
            y += pitch;
        }
        Ok(())
    }
}
