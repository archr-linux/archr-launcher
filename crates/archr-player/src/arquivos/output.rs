//! Running a script or a program from Arquivos: the question A on one asks
//! (S16k's, on Arquivos' card) and S40n, its output inside the app.
//!
//! The question: Ver a saída aqui (S40n), Em tela cheia (the app leaves
//! with exit 43 and the start script runs the request, with the
//! Mini-Player, as S16 does), Editar (S40h, scripts only) and Cancelar.
//!
//! S40n has no mock-up: S40h's text area in mono, the lines following the
//! output as it comes (auto-scroll), the title "Executando start.sh…",
//! "Terminou (código 0)" or "Parado". B stops the run (the whole group,
//! [`Captured::stop`]), a second B closes; ↑↓ scroll and turn auto-scroll
//! off, START turns it back on. Leaving S40n while the run goes on stops
//! it (the run is dropped with the screen).
//!
//! The render thread never touches the disk: the run starts on a thread of
//! its own, and a frame only copies the lines that came since the last one
//! out of [`Captured`]'s ring ([`run::OUTPUT_MAX`]); the screen keeps the
//! same lines the ring does, so it holds no more than the ring.
use super::actions::{draw_card, CardHead, CardRow, Place};
use super::panes::{fit, take_shared};
use super::transfer::{text_at, tpx};
use super::{size_text, Arquivos, Shared};
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style, title_style};
use crate::files::run::{self, Captured, RunRequest, RunStatus};
use crate::files::{Entry, Kind};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::screens::ui::{self, Icon, Scroll};
use crate::screens::{icons, Open};
use archr_ui::kit::{Face, Glyph};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// How often S40n looks for new lines while the run goes on.
const POLL_EVERY: Duration = Duration::from_millis(100);
/// How long it keeps looking after the run ended (the last lines still in
/// the pipe).
const DRAIN_FOR: Duration = Duration::from_secs(2);
/// Columns a tab takes.
const TAB: &str = "    ";

/// The question's footer.
pub(crate) const ASK_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_choose"),
    (Hint::B, "arquivos.hint_cancel"),
];
/// S40n's footer while the run goes on.
const RUN_HINTS: &[(Hint, &str)] = &[
    (Hint::UD, "arquivos.hint_scroll"),
    (Hint::Start, "arquivos.out_follow"),
    (Hint::B, "arquivos.out_stop"),
];
/// Once it ended.
const DONE_HINTS: &[(Hint, &str)] = &[
    (Hint::UD, "arquivos.hint_scroll"),
    (Hint::Start, "arquivos.out_follow"),
    (Hint::B, "arquivos.hint_close"),
];

/// Arquivos' part: what S40n runs, and its pose (captures only).
#[derive(Default)]
pub struct Out {
    path: Option<PathBuf>,
    pose: Option<(Vec<String>, RunStatus)>,
}

impl Arquivos {
    /// S40n runs `path` (a real, absolute path) when it opens.
    pub fn run_here(&mut self, path: PathBuf) {
        self.out.path = Some(path);
        self.out.pose = None;
    }

    /// S40n shows `lines` and `status` for `path` and runs nothing
    /// (captures only).
    pub fn pose_output(&mut self, path: PathBuf, lines: Vec<String>, status: RunStatus) {
        self.out.path = Some(path);
        self.out.pose = Some((lines, status));
    }
}

// ---------------------------------------------------------------- the question

/// The question's lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    Here,
    Full,
    Edit,
    Cancel,
}

const SCRIPT_CHOICES: &[Choice] = &[Choice::Here, Choice::Full, Choice::Edit, Choice::Cancel];
const EXEC_CHOICES: &[Choice] = &[Choice::Here, Choice::Full, Choice::Cancel];

impl Choice {
    fn icon(self) -> Icon {
        match self {
            Choice::Here => Icon::Svg(icons::TERMINAL),
            Choice::Full => Icon::Glyph(Glyph::Play),
            Choice::Edit => Icon::Svg(icons::PENCIL),
            Choice::Cancel => Icon::Glyph(Glyph::Close),
        }
    }

    fn label_key(self) -> &'static str {
        match self {
            Choice::Here => "arquivos.run_here",
            Choice::Full => "arquivos.run_full",
            Choice::Edit => "arquivos.run_edit",
            Choice::Cancel => "arquivos.hint_cancel",
        }
    }
}

/// The question over the panes, on the script or program A was pressed on.
pub(crate) struct RunAsk {
    path: PathBuf,
    name: String,
    kind: Kind,
    size: u64,
    scroll: Scroll,
}

impl RunAsk {
    pub(crate) fn new(e: &Entry) -> Self {
        RunAsk {
            path: e.path.clone(),
            name: e.name.clone(),
            kind: e.kind,
            size: e.size,
            scroll: Scroll::default(),
        }
    }

    fn choices(&self) -> &'static [Choice] {
        if self.kind == Kind::Script {
            SCRIPT_CHOICES
        } else {
            EXEC_CHOICES
        }
    }

    /// The lines, as they read.
    pub(crate) fn labels(&self, cx: &Cx) -> Vec<String> {
        self.choices().iter().map(|c| cx.t(c.label_key())).collect()
    }

    /// A key while the question shows: None keeps it, Some closes it and
    /// says where to go.
    pub(crate) fn input(
        &mut self,
        b: Button,
        cx: &mut Cx,
        a: &Rc<RefCell<Arquivos>>,
    ) -> Option<Nav> {
        let len = self.choices().len();
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
                None
            }
            Button::Down => {
                self.scroll.step(len, 1);
                None
            }
            Button::B => Some(Nav::Stay),
            Button::A => Some(self.choose(cx, a)),
            _ => None,
        }
    }

    fn choose(&self, cx: &mut Cx, a: &Rc<RefCell<Arquivos>>) -> Nav {
        let push = |cx: &mut Cx, id| {
            cx.pending = Some(Open::Arquivos(Shared(Rc::clone(a))));
            Nav::Push(id)
        };
        match self.choices()[self.scroll.focus] {
            Choice::Here => {
                a.borrow_mut().run_here(self.path.clone());
                push(cx, ScreenId::S40n)
            }
            // S16's handoff: the request, then exit 43 (the player's start
            // script, or `start_archfiles.sh` standalone, runs it).
            Choice::Full => {
                let req = RunRequest {
                    path: self.path.clone(),
                    mini: true,
                };
                match run::request(&req, &cx.runtime_dir()) {
                    Ok(()) => {
                        cx.exit_code = run::EXIT_RUN;
                        Nav::Exit
                    }
                    Err(e) => {
                        log::warn!("Arquivos: run {}: {e}", req.path.display());
                        cx.say(cx.t("player.files.run_error"));
                        Nav::Stay
                    }
                }
            }
            Choice::Edit => {
                let id = a.borrow_mut().edit(self.path.clone());
                push(cx, id)
            }
            Choice::Cancel => Nav::Stay,
        }
    }

    /// The card (the panes are drawn beneath it already).
    pub(crate) fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., cx.theme.scrim)?;
        let kind = cx.t(if self.kind == Kind::Exec {
            "player.files.run_kind_exec"
        } else {
            "player.files.run_kind_script"
        });
        let sub = format!("{kind} · {}", size_text(cx, self.size));
        let rows: Vec<CardRow> = self
            .choices()
            .iter()
            .map(|&c| CardRow::new(Some(c.icon()), cx.t(c.label_key())))
            .collect();
        let place = Place {
            right: m.w as i32 - m.px(16.),
            top: m.top_h + m.px(4.),
            bottom: m.h as i32 - m.foot_h - m.px(8.),
            align_bottom: false,
            width: 272.,
        };
        draw_card(
            f,
            cx,
            &place,
            &CardHead::Item(&self.name, &sub),
            &rows,
            &mut self.scroll,
            true,
        )?;
        chrome::footer_with(f, cx, ASK_HINTS, false)
    }
}

// ---------------------------------------------------------------- S40n

pub struct OutputScreen {
    a: Rc<RefCell<Arquivos>>,
    name: String,
    folder: String,
    /// The run starting, on its thread.
    starting: Option<Receiver<io::Result<Captured>>>,
    run: Option<Captured>,
    status: Option<RunStatus>,
    /// B asked the run to stop.
    stopping: bool,
    /// When the run was seen to end (the last lines are still looked for
    /// a while).
    ended: Option<Instant>,
    /// The lines kept (the ring's), `first` the index of the first among
    /// every line the run wrote, `next` the next one to ask for.
    lines: VecDeque<String>,
    first: usize,
    next: usize,
    /// The first line in view; `follow` keeps the last one in view.
    top: usize,
    follow: bool,
    /// The lines the panel showed last frame.
    rows: usize,
    dirty: bool,
}

impl OutputScreen {
    /// S40n on what [`Arquivos::run_here`] named: the run starts on a
    /// thread at once.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        let (path, pose, console) = {
            let mut s = a.borrow_mut();
            let path = s.out.path.take().unwrap_or_default();
            let console = s.console(&path);
            (path, s.out.pose.take(), console)
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = console
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut s = OutputScreen {
            a,
            name,
            folder,
            starting: None,
            run: None,
            status: None,
            stopping: false,
            ended: None,
            lines: VecDeque::new(),
            first: 0,
            next: 0,
            top: 0,
            follow: true,
            rows: 1,
            dirty: true,
        };
        if let Some((lines, status)) = pose {
            s.next = lines.len();
            s.lines = lines.into_iter().map(|l| l.replace('\t', TAB)).collect();
            s.status = Some(status);
        } else if path.is_absolute() {
            let (tx, rx) = mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("captured-start".into())
                .spawn(move || {
                    // Gone before it started: the run is dropped (stopped).
                    let _ = tx.send(Captured::start(&path));
                });
            if spawned.is_ok() {
                s.starting = Some(rx);
            }
        }
        s
    }

    /// S40n as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    // ---- what tests and captures look at

    /// The lines kept, oldest first.
    pub fn lines(&self) -> Vec<String> {
        self.lines.iter().cloned().collect()
    }

    /// None until the run started (or when it could not).
    pub fn status(&self) -> Option<RunStatus> {
        self.status
    }

    /// The last line stays in view as lines come.
    pub fn follow(&self) -> bool {
        self.follow
    }

    /// The header's title.
    pub fn title(&self, cx: &Cx) -> String {
        match self.status {
            Some(RunStatus::Running) if self.stopping => cx.t("arquivos.out_stopping"),
            None if self.starting.is_none() => cx.t("arquivos.out_stopped"),
            None | Some(RunStatus::Running) => cx
                .i18n
                .format("arquivos.out_running", &[("name", self.name.as_str())]),
            Some(RunStatus::Exited(c)) => cx
                .i18n
                .format("arquivos.out_exited", &[("code", &c.to_string())]),
            Some(RunStatus::Signalled(s)) => cx
                .i18n
                .format("arquivos.out_signalled", &[("signal", &s.to_string())]),
            Some(RunStatus::Stopped) => cx.t("arquivos.out_stopped"),
        }
    }

    fn running(&self) -> bool {
        self.starting.is_some() || self.status == Some(RunStatus::Running)
    }

    /// The lines that came since the last look, the run's status.
    fn take_lines(&mut self) {
        let Some(run) = &self.run else { return };
        let status = run.status();
        let (first, new) = run.lines(self.next);
        let from = self.next.max(first);
        // What the ring let go, the screen lets go too.
        if first > self.first {
            let gone = (first - self.first).min(self.lines.len());
            self.lines.drain(..gone);
            self.top = self.top.saturating_sub(gone);
            self.first = first;
        }
        if self.lines.is_empty() {
            self.first = from;
        }
        if !new.is_empty() {
            self.next = from + new.len();
            self.lines
                .extend(new.into_iter().map(|l| l.replace('\t', TAB)));
            self.dirty = true;
        }
        if self.status != Some(status) {
            self.status = Some(status);
            self.dirty = true;
            if status != RunStatus::Running {
                self.ended = Some(Instant::now());
            }
        }
    }

    fn scroll_by(&mut self, by: isize) {
        self.follow = false;
        let last = self.lines.len().saturating_sub(self.rows);
        self.top = self.top.saturating_add_signed(by).min(last);
        self.dirty = true;
    }

    fn draw_header(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let crumb_st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
        let title_st = title_style(cx, m.title_px);
        let right = chrome::status_left(f, cx) - m.px(12.);
        // The pill's own room (chevron, paddings) and the gap to the title.
        let pill = m.px(8.) + m.px(16.) + m.px(4.) + m.px(12.) + m.gap;
        let title = self.title(cx);
        let title_w = f.measure(&title, title_st) as i32;
        let crumb = format!("{} / {}", cx.t("arquivos.title"), self.folder);
        let crumb_room =
            (right - m.pad - pill - title_w.min((right - m.pad) / 2) - m.px(8.)).max(m.px(40.));
        let crumb = fit(f, &crumb, crumb_st, crumb_room).into_owned();
        let crumb_w = f.measure(&crumb, crumb_st) as i32;
        let title_x = m.pad + pill + crumb_w;
        let title = fit(f, &title, title_st, (right - title_x).max(m.px(20.))).into_owned();
        chrome::top_bar(f, cx, Some(&crumb), &title)
    }

    /// The text panel: the lines in view, in mono, cut at its edge.
    fn draw_text(&mut self, f: &mut Frame, cx: &Cx, r: Rect) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        f.panel(r, m.r_card, glass(cx))?;
        let size = tpx(cx, 13.);
        let st = style(Face::Mono, size, t.text);
        let pitch = (f32::from(size) * 1.46).round() as i32;
        let lh = (line_h(size) as i32).min(pitch);
        let cw = (f.measure("0123456789", st) as f32 / 10.).max(1.);
        let (pad_x, pad_y) = (m.px(12.), m.px(8.));
        let rows = (((r.height() as i32 - 2 * pad_y) / pitch).max(1)) as usize;
        let room = r.width() as i32 - 2 * pad_x;
        let cols = ((room as f32 / cw).floor().max(1.)) as usize;
        self.rows = rows;
        let len = self.lines.len();
        let last = len.saturating_sub(rows);
        self.top = if self.follow {
            last
        } else {
            self.top.min(last)
        };
        if len == 0 {
            if self.running() {
                return Ok(());
            }
            let st = style(Face::Regular, m.small_px, t.text_secondary);
            let said = cx.t("arquivos.out_empty");
            let s = fit(f, &said, st, room);
            let w = f.measure(&s, st) as i32;
            let slh = line_h(st.size) as i32;
            return text_at(
                f,
                &s,
                st,
                r.x() + (r.width() as i32 - w) / 2,
                r.y() + (r.height() as i32 - slh) / 2,
                slh,
            );
        }
        let x = r.x() + pad_x;
        for (n, line) in self.lines.iter().skip(self.top).take(rows).enumerate() {
            if line.is_empty() {
                continue;
            }
            let y = r.y() + pad_y + n as i32 * pitch + (pitch - lh) / 2;
            // At most what the columns hold, then cut to the pixel (a
            // glyph the mono font lacks may be wider).
            let cut: String = line.chars().take(cols).collect();
            let shown = fit(f, &cut, st, room);
            if !shown.is_empty() {
                text_at(f, &shown, st, x, y, lh)?;
            }
        }
        Ok(())
    }
}

impl Screen for OutputScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40n
    }

    fn input(&mut self, b: Button, _cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::B => {
                if let Some(run) = self
                    .run
                    .as_ref()
                    .filter(|_| self.status == Some(RunStatus::Running) && !self.stopping)
                {
                    run.stop();
                    self.stopping = true;
                    return Nav::Stay;
                }
                // Ended, stopping, or not started yet: closes (a run still
                // there is dropped, and so stopped, with the screen).
                return Nav::Pop;
            }
            Button::Up => self.scroll_by(-1),
            Button::Down => self.scroll_by(1),
            Button::Start => self.follow = true,
            _ => {}
        }
        Nav::Stay
    }

    fn trigger(&mut self, t: Trigger, _cx: &mut Cx) -> Nav {
        let page = self.rows.max(1) as isize;
        self.scroll_by(match t {
            Trigger::L2 => -page,
            Trigger::R2 => page,
        });
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., cx.theme.background)?;
        self.draw_header(f, cx)?;
        let side = m.px(12.);
        let top = m.top_h + m.px(4.);
        let bottom = m.h as i32 - m.foot_h - m.px(6.);
        let panel = Rect::new(
            side,
            top,
            (m.w as i32 - 2 * side) as u32,
            (bottom - top).max(1) as u32,
        );
        self.draw_text(f, cx, panel)?;
        chrome::footer_with(f, cx, self.hints(), false)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.running() {
            RUN_HINTS
        } else {
            DONE_HINTS
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.starting.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        let draining = self.ended.is_some_and(|t| t.elapsed() < DRAIN_FOR);
        let a = self.a.borrow();
        if self.running() || draining || a.loading() || a.busy() {
            return Some(Instant::now() + POLL_EVERY);
        }
        Some(a.next_look())
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        {
            let mut a = self.a.borrow_mut();
            if a.leaving() {
                return Nav::Pop;
            }
            a.tick();
        }
        if let Some(rx) = &self.starting {
            match rx.try_recv() {
                Ok(Ok(run)) => {
                    self.starting = None;
                    self.run = Some(run);
                    self.status = Some(RunStatus::Running);
                    self.dirty = true;
                }
                Ok(Err(e)) => {
                    log::warn!("Arquivos: run {}: {e}", self.name);
                    self.starting = None;
                    cx.say(cx.t("player.files.run_error"));
                    return Nav::Pop;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.starting = None;
                    cx.say(cx.t("player.files.run_error"));
                    return Nav::Pop;
                }
            }
        }
        self.take_lines();
        Nav::Stay
    }
}

/// Whether A may offer to run `path` (the start script would run it): a
/// program with no execute bit is refused with a toast, as S16 does.
pub(crate) fn offer(cx: &mut Cx, e: &Entry) -> Option<RunAsk> {
    if run::runnable(&e.path) {
        Some(RunAsk::new(e))
    } else {
        cx.say(cx.t("player.files.run_noexec"));
        None
    }
}
