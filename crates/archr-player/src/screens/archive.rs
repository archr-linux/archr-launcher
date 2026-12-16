//! A compressed file inside Arquivos (plan 5, Task 11; F127): the tree of
//! what is in it (S16b, `maquetes/screens/tools.js`) and its extraction.
//!
//! The listing is 7-Zip's, taken on a worker through the Task 9 engine
//! ([`archive::list_archive_with`]); the tree is built there too, so a
//! 20 000-entry archive costs the render thread nothing. Folders open inside
//! the tree, B goes up and then back to the folder of Arquivos. X offers
//! "Descompactar aqui" and "Descompactar em subpasta": engine jobs
//! ([`Op::Extract`], whose zip-slip and size guards stay in force) whose
//! progress is S16i's dialog; B stops one and the engine removes what it
//! half wrote. An encrypted archive asks its password with the secret
//! keyboard once the engine says it needs one; the password goes from the
//! keyboard into the job and is not kept by the screen. A wrong one toasts
//! and asks again. Leaving the screen (or the app) with a job running stops
//! it and waits for the clean-up ([`Job`]'s drop).
use crate::app::{Cx, Frame};
use crate::chrome;
use crate::files::archive::{self, ArchiveEntry};
use crate::files::ops::{Env, Job, Op, OpError, Outcome, Progress};
use crate::files::{self, Kind};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::net::Jobs;
use crate::screens::files::{
    draw_menu, draw_progress_dialog, draw_sheet, error_text, kind_label, name_of, path_bar,
    size_text, tile, MenuLine, PathPill, Running, Work, MENU_HINTS, MODAL_AFTER, NAME_HINTS,
    PROGRESS_HINTS,
};
use crate::screens::ui::{self, Icon, Lead, Row, Scroll, Trail};
use crate::screens::{icons, Open};
use archr_scraper::keyed::Secret;
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Glyph, Keyboard};
use sdl2::rect::Rect;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the screen looks for a worker's answer.
const POLL_EVERY: Duration = Duration::from_millis(90);

/// `controls.js`, `archive` (no Y: the engine extracts the whole file).
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::X, "player.hint.actions"),
    (Hint::B, "player.hint.back"),
];

/// One line of the tree: a folder (with how many lines it holds) or a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub count: u32,
}

/// The tree of an archive: the lines of each folder by its path
/// (`""` is the root, `"a/b"` a folder inside), built from the flat
/// listing. A folder no entry names (7-Zip lists only files for some
/// formats) exists as soon as a path goes through it.
#[derive(Debug, Default)]
pub struct Tree {
    dirs: HashMap<String, Vec<Node>>,
}

impl Tree {
    pub fn build(entries: &[ArchiveEntry]) -> Self {
        let mut dirs: HashMap<String, Vec<Node>> = HashMap::new();
        let mut seen: HashSet<String> = HashSet::new();
        for e in entries {
            let path = e.path.replace('\\', "/");
            let parts: Vec<&str> = path
                .split('/')
                .filter(|c| !c.is_empty() && *c != ".")
                .collect();
            let mut parent = String::new();
            for (i, part) in parts.iter().enumerate() {
                let full = if parent.is_empty() {
                    (*part).to_owned()
                } else {
                    format!("{parent}/{part}")
                };
                let dir = i + 1 < parts.len() || e.dir;
                if seen.insert(full.clone()) {
                    dirs.entry(parent.clone()).or_default().push(Node {
                        name: (*part).to_owned(),
                        dir,
                        size: if dir { 0 } else { e.size },
                        count: 0,
                    });
                }
                parent = full;
            }
        }
        let counts: HashMap<String, u32> = dirs
            .iter()
            .map(|(k, v)| (k.clone(), v.len() as u32))
            .collect();
        for (parent, lines) in &mut dirs {
            for n in lines.iter_mut().filter(|n| n.dir) {
                let key = if parent.is_empty() {
                    n.name.clone()
                } else {
                    format!("{parent}/{}", n.name)
                };
                n.count = counts.get(&key).copied().unwrap_or(0);
            }
            lines.sort_by(|a, b| {
                b.dir.cmp(&a.dir).then_with(|| {
                    files::natural_cmp(&a.name.to_lowercase(), &b.name.to_lowercase())
                })
            });
        }
        Tree { dirs }
    }

    /// The lines of the folder at `path`.
    pub fn lines(&self, path: &str) -> &[Node] {
        self.dirs.get(path).map_or(&[], Vec::as_slice)
    }
}

/// What the listing worker brings back.
struct Listed {
    result: Result<Tree, OpError>,
    size: u64,
}

enum State {
    Loading,
    Ready,
    Failed(OpError),
}

/// What a password is asked for.
enum Then {
    /// The names themselves are encrypted: list again with it.
    List,
    /// Extract into this folder with it.
    Extract(PathBuf),
}

enum Modal {
    None,
    Actions(Scroll),
    Password { kb: Box<Keyboard>, then: Then },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Here,
    Subfolder,
    Cancel,
}

impl Action {
    const ALL: [Action; 3] = [Action::Here, Action::Subfolder, Action::Cancel];

    fn label_key(self) -> &'static str {
        match self {
            Action::Here => "player.files.act_extract_here",
            Action::Subfolder => "player.files.act_extract_sub",
            Action::Cancel => "player.hint.cancel",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Action::Here => Icon::Svg(icons::ARCHIVE),
            Action::Subfolder => Icon::Svg(icons::FOLDER_PLUS),
            Action::Cancel => Icon::Glyph(Glyph::Close),
        }
    }
}

pub struct ArchiveScreen {
    path: PathBuf,
    name: String,
    env: Env,
    state: State,
    tree: Tree,
    /// The folder inside the archive (empty at the root).
    cwd: Vec<String>,
    /// `cwd` joined with "/", kept when the folder changes: the draw reads
    /// it for every row of every frame and must not build the string again.
    cwd_key: String,
    scroll: Scroll,
    /// The size of the archive on disk (the path bar's pill).
    size: u64,
    modal: Modal,
    running: Option<Running>,
    /// Where the running extraction writes (asked again with a password).
    to: Option<PathBuf>,
    /// The listing under way was given a password.
    with_password: bool,
    jobs: Option<Jobs<Listed>>,
    pending: Option<u64>,
    seq: u64,
    menu_top: Cell<usize>,
    dirty: bool,
}

impl ArchiveScreen {
    /// S16b for what `cx.pending` carries: the file ([`Open::File`]) or a
    /// listing given (the capture's pose).
    pub fn open(cx: &mut Cx) -> Self {
        match cx.pending.take() {
            Some(Open::File(path)) => Self::at_with(cx, path, Env::default()),
            Some(Open::ArchiveListed {
                path,
                size,
                entries,
            }) => {
                let mut s = Self::new(path, Env::default());
                s.tree = Tree::build(&entries);
                s.size = size;
                s.state = State::Ready;
                s
            }
            other => {
                cx.pending = other;
                Self::at_with(cx, PathBuf::new(), Env::default())
            }
        }
    }

    /// S16b on `path`, listing it on a worker with `env`'s 7-Zip.
    pub fn at_with(_cx: &mut Cx, path: PathBuf, env: Env) -> Self {
        let mut s = Self::new(path, env);
        s.list(None);
        s
    }

    fn new(path: PathBuf, env: Env) -> Self {
        ArchiveScreen {
            name: name_of(&path),
            path,
            env,
            state: State::Loading,
            tree: Tree::default(),
            cwd: Vec::new(),
            cwd_key: String::new(),
            scroll: Scroll::default(),
            size: 0,
            modal: Modal::None,
            running: None,
            to: None,
            with_password: false,
            jobs: None,
            pending: None,
            seq: 0,
            menu_top: Cell::new(0),
            dirty: true,
        }
    }

    // ---- what a test can look at ----

    /// The lines of the folder shown.
    pub fn names(&self) -> Vec<&str> {
        self.lines().iter().map(|n| n.name.as_str()).collect()
    }

    pub fn focus(&self) -> usize {
        self.scroll.focus
    }

    /// The folder inside the archive, "" at the root.
    pub fn cwd(&self) -> String {
        self.cwd_key.clone()
    }

    /// Why the archive could not be listed.
    pub fn failed(&self) -> Option<&OpError> {
        match &self.state {
            State::Failed(e) => Some(e),
            _ => None,
        }
    }

    /// The password keyboard, while it is asked.
    pub fn keyboard(&self) -> Option<&Keyboard> {
        match &self.modal {
            Modal::Password { kb, .. } => Some(kb),
            _ => None,
        }
    }

    /// The running job's progress.
    pub fn progress(&self) -> Option<Progress> {
        self.running.as_ref().map(|r| r.job.progress())
    }

    /// "ZIP · 312 MB": the kind and the size of the file.
    pub fn pill(&self, cx: &Cx) -> String {
        let lower = self.name.to_lowercase();
        let kind = match lower.rfind(".tar.") {
            Some(i) => self.name[i + 1..].to_uppercase(),
            None => kind_label(&self.name),
        };
        let size = size_text(cx, self.size);
        if kind.is_empty() {
            size
        } else {
            format!("{kind} · {size}")
        }
    }

    /// The actions with whether each can be chosen now.
    pub fn menu(&self, cx: &Cx) -> Vec<(String, bool)> {
        Action::ALL
            .iter()
            .map(|&a| (cx.t(a.label_key()), self.enabled(a)))
            .collect()
    }

    /// The second line of line `n`.
    pub fn sub(&self, cx: &Cx, n: usize) -> String {
        let Some(node) = self.lines().get(n) else {
            return String::new();
        };
        if node.dir {
            cx.i18n.plural(
                "player.files.items",
                f64::from(node.count),
                &[("count", &node.count.to_string())],
            )
        } else {
            size_text(cx, node.size)
        }
    }

    // ---- listing ----

    fn lines(&self) -> &[Node] {
        self.tree.lines(&self.cwd_key)
    }

    fn jobs(&mut self) -> &Jobs<Listed> {
        self.jobs.get_or_insert_with(Jobs::new)
    }

    /// Lists the archive on a worker (with `password` when it is asked).
    fn list(&mut self, password: Option<Secret>) {
        let (path, seven) = (self.path.clone(), self.env.seven_zip.clone());
        self.with_password = password.is_some();
        self.seq += 1;
        let key = self.seq;
        let queued = self.jobs().spawn(key, move || {
            let size = std::fs::metadata(&path).map_or(0, |m| m.len());
            let result = archive::list_archive_with(&seven, &path, password.as_ref())
                .map(|entries| Tree::build(&entries));
            Listed { result, size }
        });
        self.pending = queued.then_some(key);
        self.state = State::Loading;
        self.dirty = true;
    }

    fn arrived(&mut self, listed: Listed, cx: &mut Cx) {
        self.size = listed.size;
        match listed.result {
            Ok(tree) => {
                self.tree = tree;
                self.cwd.clear();
                self.cwd_key.clear();
                self.scroll = Scroll::default();
                self.state = State::Ready;
            }
            Err(OpError::WrongPassword) => {
                // The first listing says nothing; a password that did not
                // fit is told.
                if self.with_password {
                    cx.say(cx.t("player.files.err_password"));
                }
                self.state = State::Failed(OpError::WrongPassword);
                self.ask(Then::List);
            }
            Err(e) => {
                log::info!("Archer Player: archive: {}: {e:?}", self.path.display());
                self.state = State::Failed(e);
            }
        }
    }

    /// The password's keyboard.
    fn ask(&mut self, then: Then) {
        self.modal = Modal::Password {
            kb: Box::new(Keyboard::new(Mode::Secret, String::new())),
            then,
        };
    }

    // ---- actions ----

    fn can_write(&self, dir: &Path) -> bool {
        files::writable(dir) || self.env.trusted_roots.iter().any(|r| dir.starts_with(r))
    }

    fn enabled(&self, action: Action) -> bool {
        match action {
            Action::Here | Action::Subfolder => self.can_write(&archive::here_target(&self.path)),
            Action::Cancel => true,
        }
    }

    fn input_list(&mut self, b: Button) -> Nav {
        let len = self.lines().len();
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
            }
            Button::Down => {
                self.scroll.step(len, 1);
            }
            Button::A => {
                let Some(node) = self.lines().get(self.scroll.focus).cloned() else {
                    return Nav::Stay;
                };
                if node.dir {
                    self.cwd.push(node.name);
                    self.cwd_key = self.cwd.join("/");
                    self.scroll = Scroll::default();
                } else {
                    // A file inside is not opened alone: what can be done
                    // is in the actions.
                    self.open_actions();
                }
            }
            Button::B => return self.up(),
            Button::X => self.open_actions(),
            _ => {}
        }
        Nav::Stay
    }

    fn up(&mut self) -> Nav {
        let Some(came) = self.cwd.pop() else {
            return Nav::Pop;
        };
        self.cwd_key = self.cwd.join("/");
        self.scroll = Scroll::default();
        if let Some(at) = self.lines().iter().position(|n| n.name == came) {
            self.scroll.focus = at;
        }
        Nav::Stay
    }

    fn open_actions(&mut self) {
        if !matches!(self.state, State::Ready) {
            return;
        }
        self.menu_top.set(0);
        self.modal = Modal::Actions(Scroll::default());
    }

    fn input_actions(&mut self, b: Button, cx: &mut Cx) {
        let Modal::Actions(scroll) = &mut self.modal else {
            return;
        };
        match b {
            Button::Up => {
                scroll.step(Action::ALL.len(), -1);
            }
            Button::Down => {
                scroll.step(Action::ALL.len(), 1);
            }
            Button::B => self.modal = Modal::None,
            Button::A => {
                let action = Action::ALL[scroll.focus];
                self.modal = Modal::None;
                self.choose(action, cx);
            }
            _ => {}
        }
    }

    fn choose(&mut self, action: Action, cx: &mut Cx) {
        if !self.enabled(action) {
            cx.say(cx.t("player.files.no_write"));
            self.open_actions();
            return;
        }
        let to = match action {
            Action::Here => archive::here_target(&self.path),
            Action::Subfolder => archive::subfolder_target(&self.path),
            Action::Cancel => return,
        };
        self.extract(to, None);
    }

    fn extract(&mut self, to: PathBuf, password: Option<Secret>) {
        self.to = Some(to.clone());
        self.running = Some(Running {
            job: Job::start_with(
                Op::Extract {
                    archive: self.path.clone(),
                    to,
                    password,
                },
                self.env.clone(),
            ),
            work: Work::Extract,
            started: Instant::now(),
            cancelling: false,
            focus: None,
        });
        self.dirty = true;
    }

    fn input_password(&mut self, b: Button) -> Nav {
        let Modal::Password { kb, then } = &mut self.modal else {
            return Nav::Stay;
        };
        let typed = match b {
            Button::B => {
                let list = matches!(then, Then::List);
                self.modal = Modal::None;
                // Without the password there is nothing to show.
                return if list { Nav::Pop } else { Nav::Stay };
            }
            Button::X => {
                kb.handle(Button::Y);
                return Nav::Stay;
            }
            Button::Select => return Nav::Stay,
            b => kb.handle(b),
        };
        let Some(text) = typed.filter(|t| !t.is_empty()) else {
            return Nav::Stay;
        };
        let password = Secret::new(text);
        match std::mem::replace(&mut self.modal, Modal::None) {
            Modal::Password {
                then: Then::List, ..
            } => self.list(Some(password)),
            Modal::Password {
                then: Then::Extract(to),
                ..
            } => self.extract(to, Some(password)),
            _ => {}
        }
        Nav::Stay
    }

    // ---- jobs ----

    /// The dialog shows once the job has outlived [`MODAL_AFTER`].
    fn dialog_shown(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.started.elapsed() >= MODAL_AFTER)
    }

    fn finish(&mut self, cx: &mut Cx, outcome: Outcome) {
        let Some(run) = self.running.take() else {
            return;
        };
        let to = self.to.take();
        match outcome {
            Outcome::Done { .. } => {
                cx.say(cx.t(run.work.done_key()));
                // The folder under this screen lists itself again.
                cx.files_changed = true;
            }
            Outcome::Cancelled => cx.say(cx.t("player.files.cancelled")),
            Outcome::NeedsPassword => {
                if let Some(to) = to {
                    self.ask(Then::Extract(to));
                }
            }
            Outcome::Failed(OpError::WrongPassword) => {
                cx.say(cx.t("player.files.err_password"));
                if let Some(to) = to {
                    self.ask(Then::Extract(to));
                }
            }
            Outcome::Failed(e) => cx.say(error_text(cx, &e)),
        }
    }
}

// ------------------------------------------------------------- drawing

impl ArchiveScreen {
    /// "Fotos 2025.zip /" and the folder shown ("raiz" at the root).
    fn shown_path(&self, cx: &Cx) -> (String, String) {
        match self.cwd.split_last() {
            None => (
                format!("{} /", self.name),
                cx.t("player.files.archive_root"),
            ),
            Some((last, up)) => {
                let mut pre = self.name.clone();
                for c in up {
                    pre.push_str(" / ");
                    pre.push_str(c);
                }
                pre.push_str(" /");
                (pre, last.clone())
            }
        }
    }

    fn draw_body(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        chrome::top_bar(f, cx, Some(&cx.t("player.home.files")), &self.name)?;
        let (pre, last) = self.shown_path(cx);
        let pill = PathPill {
            text: self.pill(cx),
            blue: false,
            svg: None,
        };
        let path_h = path_bar(
            f,
            cx,
            m.top_h,
            Icon::Svg(icons::FILE_ARCHIVE),
            &pre,
            &last,
            Some(&pill),
        )?;
        let top = m.top_h + path_h + m.px(6.);
        let bottom = m.h as i32 - m.foot_h;
        let len = self.lines().len();
        if len == 0 {
            let text = match &self.state {
                State::Loading => return Ok(()),
                State::Failed(OpError::WrongPassword) => return Ok(()),
                State::Failed(e) => error_text(cx, e),
                State::Ready => cx.t("player.files.empty"),
            };
            return ui::empty(f, cx, (top, bottom), &text, None);
        }
        let pitch = m.row2_h + m.row_gap;
        let width = (m.w as i32 - 2 * m.pad) as u32;
        let rows = (((bottom + m.px(8.) - top + m.row_gap) / pitch).max(1)) as usize;
        let first = self.scroll.view(len, 1, rows);
        let mut y = top;
        for n in (first..len).take(rows) {
            let node = &self.tree.lines(&self.cwd_key)[n];
            let kind = if node.dir {
                Kind::Dir
            } else {
                files::kind_of_name(&node.name)
            };
            let (icon, color) = tile(cx, kind);
            let sub = self.sub(cx, n);
            let mut row = Row::new(&node.name);
            row.sub = Some(&sub);
            row.lead = Lead::Tile(color, icon);
            row.trail = if node.dir {
                Trail::Chevron
            } else {
                Trail::None
            };
            row.focus = n == self.scroll.focus;
            ui::row(f, cx, Rect::new(m.pad, y, width, m.row2_h as u32), &row)?;
            y += pitch;
        }
        Ok(())
    }

    fn draw_actions(&self, f: &mut Frame, cx: &Cx, focus: usize) -> Result<(), String> {
        let lines: Vec<MenuLine> = Action::ALL
            .iter()
            .map(|&a| MenuLine {
                label: cx.t(a.label_key()),
                icon: a.icon(),
                danger: false,
                dim: !self.enabled(a),
            })
            .collect();
        draw_menu(
            f,
            cx,
            (&self.name, &self.pill(cx)),
            &lines,
            focus,
            &self.menu_top,
        )
    }
}

impl Screen for ArchiveScreen {
    fn id(&self) -> ScreenId {
        if self.dialog_shown() {
            ScreenId::S16i
        } else {
            ScreenId::S16b
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if let Some(run) = self.running.as_mut() {
            // A job in flight takes only B: stop it (the dialog says so).
            if b == Button::B && !run.cancelling {
                run.cancelling = true;
                run.job.cancel();
            }
            return Nav::Stay;
        }
        match self.modal {
            Modal::None => return self.input_list(b),
            Modal::Actions(_) => self.input_actions(b, cx),
            Modal::Password { .. } => return self.input_password(b),
        }
        Nav::Stay
    }

    fn trigger(&mut self, t: Trigger, _cx: &mut Cx) -> Nav {
        if !matches!(self.modal, Modal::None) || self.running.is_some() {
            return Nav::Stay;
        }
        let last = self.lines().len().saturating_sub(1);
        self.scroll.focus = match t {
            Trigger::L2 => self.scroll.focus.saturating_sub(files::JUMP),
            Trigger::R2 => (self.scroll.focus + files::JUMP).min(last),
        };
        self.dirty = true;
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let shown = self.dialog_shown();
        self.draw_body(f, cx)?;
        let plain = matches!(self.modal, Modal::None) && !shown;
        if plain {
            chrome::footer(f, cx, HINTS)?;
        }
        if shown {
            if let Some(r) = &self.running {
                draw_progress_dialog(f, cx, &r.job.progress(), r.work, r.cancelling)?;
            }
        } else {
            match &self.modal {
                Modal::None => {}
                Modal::Actions(scroll) => self.draw_actions(f, cx, scroll.focus)?,
                Modal::Password { kb, .. } => {
                    draw_sheet(f, cx, kb, &cx.t("player.files.password"), None)?;
                }
            }
        }
        ui::toast(f, cx)?;
        self.dirty = self.running.is_some() || self.pending.is_some();
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.dialog_shown() {
            return PROGRESS_HINTS;
        }
        match self.modal {
            Modal::None => HINTS,
            Modal::Actions(_) => MENU_HINTS,
            Modal::Password { .. } => NAME_HINTS,
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.pending.is_some() || self.running.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        self.loading().then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let done = self.jobs.as_ref().map(Jobs::poll).unwrap_or_default();
        for (key, listed) in done {
            if self.pending != Some(key) {
                continue;
            }
            self.pending = None;
            self.dirty = true;
            self.arrived(listed, cx);
        }
        if let Some(run) = &self.running {
            if run.started.elapsed() >= MODAL_AFTER {
                self.dirty = true;
            }
            if let Some(outcome) = run.job.outcome() {
                self.dirty = true;
                self.finish(cx, outcome);
            }
        }
        Nav::Stay
    }
}
