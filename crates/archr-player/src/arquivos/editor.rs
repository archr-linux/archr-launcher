//! S40h, the text editor (`docs/arquivos/maquetes/Arquivos-editor.dc.html`),
//! S40q, its find/replace bar (no mock-up: a bar above the status line),
//! and S40m, the system-config warning (no mock-up: S40g's dialog).
//!
//! S40h: the header "Arquivos / folder / name" with ● while there are
//! changes, the hint strip (Salvar START · Desfazer L1 · Buscar R1 · Ir para
//! linha SELECT), the text with its line numbers and the tokens coloured
//! from the theme's roles, the status line ("Ln 15, Col 35 · 25
//! selecionados" | "UTF-8 · LF · Bash") and the footer. The D-pad moves the
//! caret, with L2 or R2 held it extends the selection; A or Y docks the
//! code keyboard (`Mode::Code`, its keys through [`Keyboard::key`]), B hides
//! it; X opens Copiar e colar; START saves, L1 undoes, R1 opens S40q, SELECT
//! asks the line (`Mode::Digits`, 1-based). A physical keyboard types
//! straight in ([`Screen::text`]: arrows, Shift+arrows, Ctrl+S/Z/Y/F/G/C/X/V/A,
//! Esc as B). B with changes asks Salvar / Descartar / Cancelar.
//!
//! S40m comes before a file under `/storage/.config` enters the editor:
//! Editar mesmo assim (the original goes to `<name>.bak` before the
//! session's first save), Só ler (no keyboard, START greyed) or Cancelar,
//! focused.
//!
//! The render thread never touches the disk: the file is read (at most
//! [`MAX_FILE`]; a bigger or binary one never opens, a toast says why) and
//! saved on the screen's own [`Jobs`] worker. While a save runs the buffer
//! is on the worker and the screen draws the visible lines it kept. Only
//! the visible lines are drawn; their tokens are kept for the visible
//! window only, by line and the buffer's revision.
use super::actions::{draw_card, CardHead, CardRow, Place};
use super::delete::{choices_h, draw_choices, draw_question, Choice};
use super::panes::{fit, take_shared, PanesScreen};
use super::transfer::{card, head, place, text_at, text_right, tpx};
use super::{Arquivos, Shared};
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style, title_style, white};
use crate::files::syntax::{self, Lang, Tok};
use crate::files::text::{Buffer, Dir, Encoding, Eol, LoadError, Pos, SaveError, MAX_FILE};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::net::Jobs;
use crate::screens::files::NAME_HINTS;
use crate::screens::ui::{self, Icon, Scroll};
use crate::screens::{icons, Open};
use archr_ui::keyboard::{Key, Mode, TextKey};
use archr_ui::kit::{Face, Keyboard, Rgba};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Files under it are the system's: S40m warns before they open.
pub const CONFIG_DIR: &str = "/storage/.config";
/// Columns a tab takes up to.
const TAB: usize = 4;
/// How often the screen looks for its worker while one runs.
const POLL_EVERY: Duration = Duration::from_millis(40);
/// Lines "Ir para linha" takes digits for (a 2 MiB file of empty lines).
const GOTO_DIGITS: usize = 7;

/// S40h's footer (the mock-up's).
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_edit"),
    (Hint::Y, "arquivos.hint_keyboard"),
    (Hint::L2R2, "arquivos.hint_select"),
    (Hint::X, "arquivos.hint_copy_paste"),
    (Hint::B, "arquivos.hint_exit"),
];
/// Só ler: no keyboard.
const READ_HINTS: &[(Hint, &str)] = &[
    (Hint::L2R2, "arquivos.hint_select"),
    (Hint::X, "arquivos.hint_copy_paste"),
    (Hint::B, "arquivos.hint_exit"),
];
/// The code keyboard docked.
const TYPING_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_type"),
    (Hint::Y, "arquivos.hint_erase"),
    (Hint::Start, "arquivos.ed_save"),
    (Hint::B, "arquivos.hint_hide_keyboard"),
];
/// S40q.
const FIND_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_choose"),
    (Hint::Y, "arquivos.hint_keyboard"),
    (Hint::R1, "arquivos.ed_next"),
    (Hint::B, "arquivos.hint_close"),
];
/// The X menu.
const MENU_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_choose"),
    (Hint::B, "arquivos.hint_close"),
];
/// The questions (and S40m).
const ASK_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_choose"),
    (Hint::B, "arquivos.hint_cancel"),
];

// ---------------------------------------------------------------- state

/// How the editor may open a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Edit,
    /// S40m's Editar mesmo assim: the original goes to `<name>.bak` before
    /// the session's first save.
    Backup,
    /// S40m's Só ler.
    ReadOnly,
}

/// What the mock-ups' captures show (nothing is typed): the selection, the
/// bar's words, the keyboard.
#[derive(Clone, Default, Debug)]
pub struct Pose {
    pub anchor: Pos,
    pub cursor: Pos,
    /// S40q: Buscar and Substituir.
    pub find: Option<(String, String)>,
    pub keyboard: bool,
}

/// The editor's part of the shared state.
#[derive(Default)]
pub struct Ed {
    /// What S40m allowed, and for which file (real path).
    granted: Option<(PathBuf, Access)>,
    /// Copiar/Recortar's text (at most a selection of a file the editor
    /// opens: [`MAX_FILE`]).
    clip: String,
    pose: Option<Pose>,
}

/// `console` (a console path) is a system file: S40m first.
pub fn is_config(console: &Path) -> bool {
    console.starts_with(CONFIG_DIR)
}

impl Arquivos {
    /// The editor opens on `path` (a real path): the screen to push, S40m
    /// for a file under [`CONFIG_DIR`], else S40h.
    pub fn edit(&mut self, path: PathBuf) -> ScreenId {
        let config = is_config(&self.console(&path));
        self.act.editing = Some(path);
        self.ed.granted = None;
        if config {
            ScreenId::S40m
        } else {
            ScreenId::S40h
        }
    }

    /// The mock-ups' selection, bar and keyboard, set once the file is in
    /// (captures only).
    pub fn pose_editor(&mut self, pose: Pose) {
        self.ed.pose = Some(pose);
    }

    /// S40m's answer for the file being opened.
    fn grant(&mut self, access: Access) {
        self.ed.granted = self.act.editing.clone().map(|p| (p, access));
    }

    /// How the editor opens the file: S40m's answer, plain editing for a
    /// file outside [`CONFIG_DIR`], else None (S40m has not asked yet).
    fn access(&self) -> Option<Access> {
        let path = self.act.editing.as_ref()?;
        match &self.ed.granted {
            Some((p, access)) if p == path => Some(*access),
            _ if is_config(&self.console(path)) => None,
            _ => Some(Access::Edit),
        }
    }
}

/// S40h as `screens::build` makes it: S40m first for a system file not
/// answered yet. S40q is S40h with its bar open.
pub fn build(cx: &mut Cx, id: ScreenId) -> Box<dyn Screen> {
    let a = take_shared(cx, false);
    let unanswered = {
        let a = a.borrow();
        a.editing().is_some() && a.access().is_none()
    };
    if id == ScreenId::S40m || unanswered {
        return Box::new(WarnScreen::on(a));
    }
    let mut e = EditorScreen::on(a);
    if id == ScreenId::S40q {
        e.open_find();
    }
    Box::new(e)
}

// ---------------------------------------------------------------- worker

enum Fail {
    Changed,
    Io(String),
    Backup(String),
}

enum Done {
    Loaded(Result<Buffer, LoadError>),
    Saved {
        buf: Buffer,
        result: Result<(), Fail>,
        /// The `.bak` was written.
        backed: bool,
    },
}

/// `path` with `.bak` after its name (as bytes: any name).
fn bak_of(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".bak");
    PathBuf::from(s)
}

fn save_job(mut buf: Buffer, path: PathBuf, force: bool, backup: bool) -> Done {
    let fail = |e| match e {
        SaveError::ChangedOnDisk => Fail::Changed,
        SaveError::Io(m) => Fail::Io(m),
    };
    let mut backed = false;
    // A save that would be refused (changed on disk, no folder) writes no
    // `.bak`: the older copy stays as it was.
    if let Err(e) = buf.check_save(&path, force) {
        return Done::Saved {
            buf,
            result: Err(fail(e)),
            backed,
        };
    }
    if backup {
        match std::fs::copy(&path, bak_of(&path)) {
            Ok(_) => backed = true,
            // A file that is not there yet has no original.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Done::Saved {
                    buf,
                    result: Err(Fail::Backup(e.to_string())),
                    backed,
                }
            }
        }
    }
    let result = buf.save(&path, force).map_err(fail);
    Done::Saved {
        buf,
        result,
        backed,
    }
}

// ---------------------------------------------------------------- view

/// The visible lines kept while the buffer is on the save worker.
struct Frozen {
    first: usize,
    lines: Vec<String>,
    len: usize,
    cursor: Pos,
    selection: Option<(Pos, Pos)>,
    dirty: bool,
}

/// What a frame draws from: the buffer, or what was kept of it.
enum View<'a> {
    Live(&'a Buffer),
    Frozen(&'a Frozen),
}

impl View<'_> {
    fn line(&self, i: usize) -> &str {
        match self {
            View::Live(b) => b.line(i),
            View::Frozen(f) => i
                .checked_sub(f.first)
                .and_then(|n| f.lines.get(n))
                .map_or("", String::as_str),
        }
    }
    fn len(&self) -> usize {
        match self {
            View::Live(b) => b.len(),
            View::Frozen(f) => f.len,
        }
    }
    fn cursor(&self) -> Pos {
        match self {
            View::Live(b) => b.cursor(),
            View::Frozen(f) => f.cursor,
        }
    }
    fn selection(&self) -> Option<(Pos, Pos)> {
        match self {
            View::Live(b) => b.selection(),
            View::Frozen(f) => f.selection,
        }
    }
}

/// A run of one token's characters of a visible line, tabs expanded:
/// `col` is its first column on screen (0 = the window's left).
struct Seg {
    tok: Tok,
    col: usize,
    n: usize,
    text: String,
}

/// The visible lines' runs, for one revision of the buffer and one window.
#[derive(Default)]
struct Cache {
    rev: u64,
    lang: Option<Lang>,
    left: usize,
    cols: usize,
    lines: Vec<(usize, Vec<Seg>)>,
}

impl Cache {
    /// The runs of line `i` (`text`), made when missing; lines outside
    /// `window` go first.
    fn prune(
        &mut self,
        rev: u64,
        lang: Lang,
        (left, cols): (usize, usize),
        window: (usize, usize),
    ) {
        if self.rev != rev || self.lang != Some(lang) || self.left != left || self.cols != cols {
            self.lines.clear();
            self.rev = rev;
            self.lang = Some(lang);
            self.left = left;
            self.cols = cols;
        }
        self.lines.retain(|(i, _)| *i >= window.0 && *i < window.1);
    }

    fn get(&mut self, i: usize, text: &str) -> &[Seg] {
        let at = match self.lines.iter().position(|(n, _)| *n == i) {
            Some(at) => at,
            None => {
                let segs = segments(self.lang.unwrap_or(Lang::Plain), text, self.left, self.cols);
                self.lines.push((i, segs));
                self.lines.len() - 1
            }
        };
        &self.lines[at].1
    }
}

/// The screen column of char `col` of `line` (tabs to the next stop).
fn dcol(line: &str, col: usize) -> usize {
    let mut d = 0;
    for c in line.chars().take(col) {
        d += if c == '\t' { TAB - d % TAB } else { 1 };
    }
    d
}

/// The runs of `line` between columns `left` and `left + cols`.
fn segments(lang: Lang, line: &str, left: usize, cols: usize) -> Vec<Seg> {
    let toks = syntax::tokens(lang, line);
    let end = left + cols;
    let mut out: Vec<Seg> = Vec::new();
    let mut ti = 0;
    let mut d = 0;
    for (b, c) in line.char_indices() {
        if d >= end {
            break;
        }
        while ti < toks.len() && toks[ti].1.end <= b {
            ti += 1;
        }
        let tok = match toks.get(ti) {
            Some((t, r)) if r.start <= b => *t,
            _ => Tok::Text,
        };
        let (w, ch) = if c == '\t' {
            (TAB - d % TAB, ' ')
        } else if c.is_control() {
            (1, '·')
        } else {
            (1, c)
        };
        for k in 0..w {
            let col = d + k;
            if col < left || col >= end {
                continue;
            }
            let col = col - left;
            match out.last_mut() {
                Some(s) if s.tok == tok && s.col + s.n == col => {
                    s.text.push(ch);
                    s.n += 1;
                }
                _ => out.push(Seg {
                    tok,
                    col,
                    n: 1,
                    text: ch.to_string(),
                }),
            }
        }
        d += w;
    }
    out.retain(|s| !s.text.trim().is_empty());
    out
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Rgba {
        r: l(a.r, b.r),
        g: l(a.g, b.g),
        b: l(a.b, b.b),
        a: l(a.a, b.a),
    }
}

/// A token's ink (the theme's roles).
fn ink_of(cx: &Cx, tok: Tok) -> Rgba {
    let t = &cx.theme;
    match tok {
        Tok::Text => t.text,
        Tok::Comment => t.muted,
        Tok::String => t.success,
        Tok::Keyword => t.highlight_bg,
        Tok::Variable => mix(t.highlight_bg, t.text, 0.45),
        Tok::Key | Tok::Section => t.text_secondary,
        Tok::Number => t.warning,
    }
}

fn lang_key(lang: Lang) -> &'static str {
    match lang {
        Lang::Sh => "arquivos.ed_lang_sh",
        Lang::Ini => "arquivos.ed_lang_ini",
        Lang::M3u => "arquivos.ed_lang_m3u",
        Lang::Plain => "arquivos.ed_lang_plain",
    }
}

fn encoding_name(e: Encoding) -> &'static str {
    match e {
        Encoding::Utf8 => "UTF-8",
        Encoding::Utf8Bom => "UTF-8 BOM",
        Encoding::Cp1252 => "Windows-1252",
    }
}

/// How many characters `(a, b)` holds (a line break counts one).
fn selected_chars(v: &View, (a, b): (Pos, Pos)) -> usize {
    if a.line == b.line {
        return b.col - a.col;
    }
    let mut n = v.line(a.line).chars().count() - a.col.min(v.line(a.line).chars().count()) + 1;
    for i in a.line + 1..b.line {
        n += v.line(i).chars().count() + 1;
    }
    n + b.col
}

// ---------------------------------------------------------------- S40h

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Loading,
    Ready,
    /// The buffer is on the worker; `leave` once saved (B's Salvar).
    Saving {
        leave: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AskKind {
    /// B with changes: Salvar, Descartar, Cancelar.
    Leave,
    /// The file changed on disk: Substituir, Cancelar (`leave` once saved).
    Changed { leave: bool },
}

struct Ask {
    kind: AskKind,
    focus: usize,
    title: String,
    sub: String,
    labels: Vec<String>,
}

/// Where the code keyboard types.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Target {
    Text,
    Find,
    With,
}

/// S40q: the two fields, the toggle and the four buttons (focus 0-1 the
/// fields, 2 Diferenciar maiúsculas, 3 Anterior, 4 Próximo, 5 Substituir, 6
/// Substituir tudo).
#[derive(Default)]
struct FindBar {
    needle: String,
    with: String,
    case: bool,
    focus: usize,
}

const BAR_ITEMS: usize = 7;

/// The X menu's lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Clip {
    Copy,
    Cut,
    Paste,
    Line,
    All,
    Redo,
}
const CLIPS: [Clip; 6] = [
    Clip::Copy,
    Clip::Cut,
    Clip::Paste,
    Clip::Line,
    Clip::All,
    Clip::Redo,
];

/// The status line's two halves and what they were made for.
type StatusKey = (u64, Pos, Option<(Pos, Pos)>, bool);

pub struct EditorScreen {
    a: Rc<RefCell<Arquivos>>,
    path: PathBuf,
    name: String,
    folder: String,
    access: Access,
    lang: Lang,
    buf: Option<Buffer>,
    frozen: Option<Frozen>,
    phase: Phase,
    jobs: Jobs<Done>,
    seq: u64,
    /// `.bak` still to write (Editar mesmo assim, before the first save).
    backup_due: bool,
    /// Moves with every change of the buffer (the token cache's key).
    rev: u64,
    /// The first line and column drawn, how many fit (last frame's).
    top: usize,
    left: usize,
    rows: usize,
    cols: usize,
    /// L2, R2 held; Shift held on a physical keyboard.
    held: [bool; 2],
    shift: bool,
    kb: Keyboard,
    typing: bool,
    target: Target,
    menu: Option<Scroll>,
    ask: Option<Ask>,
    goto: Option<Keyboard>,
    find: Option<FindBar>,
    cache: Cache,
    /// The status line's key, its language, its two halves.
    status: Option<(StatusKey, String, String, String)>,
    pose: Option<Pose>,
    dirty: bool,
}

impl EditorScreen {
    /// The editor on the file the shared state names ([`Arquivos::edit`]),
    /// read on the worker. A system file not answered in S40m opens
    /// read-only.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        let (path, console, access, pose) = {
            let mut s = a.borrow_mut();
            let path = s.editing().map(Path::to_path_buf).unwrap_or_default();
            let console = s.console(&path);
            let access = s.access().unwrap_or(Access::ReadOnly);
            (path, console, access, s.ed.pose.take())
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
        let jobs = Jobs::new();
        let load = path.clone();
        jobs.spawn(1, move || Done::Loaded(Buffer::load(&load)));
        EditorScreen {
            a,
            path,
            name,
            folder,
            access,
            lang: Lang::Plain,
            buf: None,
            frozen: None,
            phase: Phase::Loading,
            jobs,
            seq: 1,
            backup_due: access == Access::Backup,
            rev: 0,
            top: 0,
            left: 0,
            rows: 16,
            cols: 60,
            held: [false; 2],
            shift: false,
            kb: Keyboard::new(Mode::Code, String::new()),
            typing: false,
            target: Target::Text,
            menu: None,
            ask: None,
            goto: None,
            find: None,
            cache: Cache::default(),
            status: None,
            pose,
            dirty: true,
        }
    }

    // ---- what tests and captures look at

    pub fn cursor(&self) -> Pos {
        self.view().map_or(Pos::default(), |v| v.cursor())
    }

    pub fn selection(&self) -> Option<(Pos, Pos)> {
        self.view().and_then(|v| v.selection())
    }

    pub fn line(&self, i: usize) -> &str {
        self.buf.as_ref().map_or("", |b| b.line(i))
    }

    /// The header's ● (changes not saved).
    pub fn dirty_dot(&self) -> bool {
        match (&self.buf, &self.frozen) {
            (Some(b), _) => b.dirty(),
            (None, Some(f)) => f.dirty,
            _ => false,
        }
    }

    /// The code keyboard is docked.
    pub fn typing(&self) -> bool {
        self.typing
    }

    /// "Ir para linha" is up.
    pub fn going(&self) -> bool {
        self.goto.is_some()
    }

    pub fn read_only(&self) -> bool {
        self.access == Access::ReadOnly
    }

    /// S40q's Buscar and Substituir por, while the bar is open.
    pub fn find_words(&self) -> Option<(&str, &str)> {
        self.find
            .as_ref()
            .map(|b| (b.needle.as_str(), b.with.as_str()))
    }

    /// The question up: its buttons and the one focused.
    pub fn asking(&self) -> Option<(Vec<String>, usize)> {
        self.ask.as_ref().map(|a| (a.labels.clone(), a.focus))
    }

    /// The status line: "Ln 15, Col 35 · 25 selecionados | UTF-8 · LF · Bash".
    pub fn status(&self, cx: &Cx) -> String {
        let (l, r) = self.status_texts(cx);
        format!("{l} | {r}")
    }

    fn view(&self) -> Option<View<'_>> {
        match (&self.buf, &self.frozen) {
            (Some(b), _) => Some(View::Live(b)),
            (None, Some(f)) => Some(View::Frozen(f)),
            _ => None,
        }
    }

    fn status_texts(&self, cx: &Cx) -> (String, String) {
        let Some(v) = self.view() else {
            return (String::new(), String::new());
        };
        let c = v.cursor();
        let mut left = cx.i18n.format(
            "arquivos.ed_position",
            &[
                ("line", &(c.line + 1).to_string()),
                ("col", &(c.col + 1).to_string()),
            ],
        );
        if let Some(sel) = v.selection() {
            let n = selected_chars(&v, sel);
            left.push_str(" · ");
            left.push_str(&cx.i18n.plural(
                "arquivos.ed_selected",
                n as f64,
                &[("count", &n.to_string())],
            ));
        }
        let mut parts = Vec::with_capacity(4);
        if self.read_only() {
            parts.push(cx.t("arquivos.ed_read_only"));
        }
        if let Some(b) = &self.buf {
            if b.encoding_changed() {
                parts.push(cx.t("arquivos.ed_to_utf8"));
            } else {
                parts.push(encoding_name(b.encoding()).to_owned());
            }
            parts.push(
                match b.eol() {
                    Eol::Lf => "LF",
                    Eol::CrLf => "CRLF",
                }
                .to_owned(),
            );
        }
        parts.push(cx.t(lang_key(self.lang)));
        (left, parts.join(" · "))
    }

    // ---- editing

    fn ready(&self) -> bool {
        self.phase == Phase::Ready && self.buf.is_some()
    }

    /// A change of the buffer; refused (and said) when read-only.
    fn change(&mut self, cx: &mut Cx, f: impl FnOnce(&mut Buffer)) -> bool {
        if self.read_only() {
            cx.say(cx.t("arquivos.ed_refused"));
            return false;
        }
        let Some(b) = self.buf.as_mut().filter(|_| self.phase == Phase::Ready) else {
            return false;
        };
        f(b);
        self.rev += 1;
        true
    }

    fn step(&mut self, dir: Dir) {
        let select = self.held.iter().any(|h| *h) || self.shift;
        if let Some(b) = self.buf.as_mut().filter(|_| self.phase == Phase::Ready) {
            b.step(dir, select);
        }
    }

    fn copy(&mut self, cx: &mut Cx) {
        let Some(b) = &self.buf else { return };
        let text = b.selected_text();
        if text.is_empty() {
            cx.say(cx.t("arquivos.ed_nothing_selected"));
            return;
        }
        self.a.borrow_mut().ed.clip = text;
        cx.say(cx.t("arquivos.ed_copied"));
    }

    fn cut(&mut self, cx: &mut Cx) {
        if self.buf.as_ref().is_some_and(|b| b.selection().is_none()) {
            cx.say(cx.t("arquivos.ed_nothing_selected"));
            return;
        }
        let mut text = String::new();
        if self.change(cx, |b| text = b.cut()) {
            self.a.borrow_mut().ed.clip = text;
        }
    }

    fn paste(&mut self, cx: &mut Cx) {
        let clip = self.a.borrow().ed.clip.clone();
        if clip.is_empty() {
            cx.say(cx.t("arquivos.ed_clip_empty"));
            return;
        }
        self.change(cx, |b| b.insert(&clip));
    }

    fn undo(&mut self, cx: &mut Cx) {
        let mut done = false;
        if self.change(cx, |b| done = b.undo()) && !done {
            cx.say(cx.t("arquivos.ed_no_undo"));
        }
    }

    fn redo(&mut self, cx: &mut Cx) {
        let mut done = false;
        if self.change(cx, |b| done = b.redo()) && !done {
            cx.say(cx.t("arquivos.ed_no_redo"));
        }
    }

    fn save(&mut self, cx: &mut Cx, force: bool, leave: bool) {
        if self.read_only() {
            cx.say(cx.t("arquivos.ed_refused"));
            return;
        }
        if !self.ready() {
            return;
        }
        if !force && self.buf.as_ref().is_some_and(|b| !b.dirty()) {
            cx.say(cx.t("arquivos.ed_saved"));
            return;
        }
        // The job owns the buffer: a queue that would refuse it (and drop
        // the buffer with it) is found out before it is taken.
        if !self.jobs.has_room() {
            cx.say(cx.t("arquivos.why_busy"));
            return;
        }
        let Some(buf) = self.buf.take() else { return };
        let first = self.top;
        let n = self.rows.max(1) + 1;
        self.frozen = Some(Frozen {
            first,
            lines: (first..(first + n).min(buf.len()))
                .map(|i| buf.line(i).to_owned())
                .collect(),
            len: buf.len(),
            cursor: buf.cursor(),
            selection: buf.selection(),
            dirty: buf.dirty(),
        });
        self.seq += 1;
        let (path, backup) = (self.path.clone(), self.backup_due);
        let queued = self
            .jobs
            .spawn(self.seq, move || save_job(buf, path, force, backup));
        if queued {
            self.phase = Phase::Saving { leave };
        } else {
            // Not reached (the room was looked at, only this screen spawns
            // here): nothing saved, the buffer went with the job.
            log::error!("Arquivos: the save of {} was refused", self.path.display());
            cx.say(cx.t("arquivos.why_busy"));
        }
    }

    fn ask(&mut self, cx: &Cx, kind: AskKind) {
        let (title, sub, labels, focus) = match kind {
            AskKind::Leave => (
                cx.t("arquivos.ed_leave_title"),
                self.name.clone(),
                vec![
                    cx.t("arquivos.ed_save"),
                    cx.t("arquivos.ed_discard"),
                    cx.t("arquivos.hint_cancel"),
                ],
                2,
            ),
            AskKind::Changed { .. } => (
                cx.t("arquivos.ed_changed_title"),
                cx.i18n
                    .format("arquivos.ed_changed_sub", &[("name", &self.name)]),
                vec![cx.t("arquivos.ed_replace"), cx.t("arquivos.hint_cancel")],
                1,
            ),
        };
        self.ask = Some(Ask {
            kind,
            focus,
            title,
            sub,
            labels,
        });
    }

    fn leave(&mut self, cx: &Cx) -> Nav {
        if self.dirty_dot() && !self.read_only() {
            self.ask(cx, AskKind::Leave);
            return Nav::Stay;
        }
        Nav::Pop
    }

    /// B: the keyboard first, then the bar, then the editor.
    fn back(&mut self, cx: &Cx) -> Nav {
        if self.typing {
            self.typing = false;
            return Nav::Stay;
        }
        if self.find.is_some() {
            self.find = None;
            self.target = Target::Text;
            return Nav::Stay;
        }
        self.leave(cx)
    }

    fn show_keyboard(&mut self, cx: &mut Cx, target: Target) {
        if self.read_only() && target == Target::Text {
            cx.say(cx.t("arquivos.ed_refused"));
            return;
        }
        self.target = target;
        self.typing = true;
    }

    fn open_find(&mut self) {
        let bar = self.find.get_or_insert_with(FindBar::default);
        bar.focus = 0;
        self.typing = false;
        self.target = Target::Text;
    }

    fn open_goto(&mut self) {
        let mut kb = Keyboard::new(Mode::Digits, String::new());
        kb.max = GOTO_DIGITS;
        self.goto = Some(kb);
        self.typing = false;
    }

    fn submit_goto(&mut self) {
        let Some(kb) = self.goto.take() else { return };
        if let Ok(n) = kb.text().parse::<usize>() {
            if let Some(b) = self.buf.as_mut() {
                b.goto(n.saturating_sub(1));
            }
        }
    }

    // ---- S40q

    fn field(&mut self) -> Option<&mut String> {
        let bar = self.find.as_mut()?;
        let with = if self.typing {
            self.target == Target::With
        } else {
            bar.focus == 1
        };
        Some(if with { &mut bar.with } else { &mut bar.needle })
    }

    fn find_next(&mut self, cx: &mut Cx, back: bool) {
        let Some(bar) = &self.find else { return };
        if bar.needle.is_empty() {
            return;
        }
        let Some(b) = self.buf.as_mut().filter(|_| self.phase == Phase::Ready) else {
            return;
        };
        let c = b.cursor();
        let from = match b.selection() {
            Some((s, e)) => {
                if back {
                    s
                } else {
                    e
                }
            }
            None => c,
        };
        match b.find(&bar.needle, from, bar.case, back) {
            Some((s, e)) => {
                b.move_to(s, false);
                b.move_to(e, true);
            }
            None => cx.say(cx.t("arquivos.ed_not_found")),
        }
    }

    fn replace_one(&mut self, cx: &mut Cx) {
        let Some(bar) = &self.find else { return };
        let (needle, with, case) = (bar.needle.clone(), bar.with.clone(), bar.case);
        let hit = self.buf.as_ref().is_some_and(|b| {
            b.selection()
                .is_some_and(|sel| b.is_match(sel, &needle, case))
        });
        // An empty Substituir por removes the match (`insert("")` keeps it).
        let put = |b: &mut Buffer| {
            if with.is_empty() {
                b.delete();
            } else {
                b.insert(&with);
            }
        };
        if hit && !self.change(cx, put) {
            return;
        }
        self.find_next(cx, false);
    }

    fn replace_all(&mut self, cx: &mut Cx) {
        let Some(bar) = &self.find else { return };
        let (needle, with, case) = (bar.needle.clone(), bar.with.clone(), bar.case);
        if needle.is_empty() {
            return;
        }
        let mut n = 0;
        if !self.change(cx, |b| n = b.replace_all(&needle, &with, case)) {
            return;
        }
        if n == 0 {
            cx.say(cx.t("arquivos.ed_not_found"));
        } else {
            cx.say(cx.i18n.plural(
                "arquivos.ed_replaced",
                n as f64,
                &[("count", &n.to_string())],
            ));
        }
    }

    fn bar_choose(&mut self, cx: &mut Cx) {
        let Some(focus) = self.find.as_ref().map(|b| b.focus) else {
            return;
        };
        match focus {
            0 => self.show_keyboard(cx, Target::Find),
            1 => self.show_keyboard(cx, Target::With),
            2 => {
                if let Some(bar) = &mut self.find {
                    bar.case = !bar.case;
                }
            }
            3 => self.find_next(cx, true),
            4 => self.find_next(cx, false),
            5 => self.replace_one(cx),
            _ => self.replace_all(cx),
        }
    }

    fn bar_move(&mut self, b: Button) {
        let Some(bar) = &mut self.find else { return };
        let f = bar.focus;
        bar.focus = match b {
            Button::Left if f == 1 => 0,
            Button::Left if f > 2 => f - 1,
            Button::Right if f == 0 => 1,
            Button::Right if (2..BAR_ITEMS - 1).contains(&f) => f + 1,
            Button::Down if f < 2 => 2,
            Button::Up if f == 2 || f == 3 => 0,
            Button::Up if f > 3 => 1,
            _ => f,
        };
    }

    // ---- input

    /// A key the code keyboard or a physical keyboard gives, on the text or
    /// the bar's field.
    fn key(&mut self, k: TextKey, cx: &mut Cx) -> Nav {
        // While S40q is open its fields take the keys, keyboard docked or
        // not (the code keyboard types only into the bar then).
        if self.find.is_some() {
            return self.field_key(k, cx);
        }
        match k {
            TextKey::Insert(s) => {
                self.change(cx, |b| b.insert(&s));
            }
            TextKey::Backspace => {
                self.change(cx, Buffer::backspace);
            }
            TextKey::Delete => {
                self.change(cx, Buffer::delete);
            }
            TextKey::Enter => {
                self.change(cx, Buffer::newline);
            }
            TextKey::Tab => {
                self.change(cx, |b| b.insert("\t"));
            }
            TextKey::Left => self.step(Dir::Left),
            TextKey::Right => self.step(Dir::Right),
            TextKey::Up => self.step(Dir::Up),
            TextKey::Down => self.step(Dir::Down),
            TextKey::Home => self.step(Dir::Home),
            TextKey::End => self.step(Dir::End),
            TextKey::PageUp => self.step(Dir::PageUp),
            TextKey::PageDown => self.step(Dir::PageDown),
            TextKey::Shortcut(c) => return self.shortcut(c, cx),
            TextKey::Escape => return self.back(cx),
            TextKey::Select(on) => self.shift = on,
        }
        Nav::Stay
    }

    /// A key on S40q's focused field (or its buttons).
    fn field_key(&mut self, k: TextKey, cx: &mut Cx) -> Nav {
        let on_button = !self.typing && self.find.as_ref().is_some_and(|b| b.focus >= 2);
        match k {
            TextKey::Insert(s) if on_button => {
                if let Some(bar) = &mut self.find {
                    bar.focus = 0;
                    bar.needle.push_str(&s);
                }
            }
            TextKey::Insert(s) => {
                if let Some(f) = self.field() {
                    f.push_str(&s.replace(['\n', '\r'], ""));
                }
            }
            TextKey::Backspace | TextKey::Delete => {
                if let Some(f) = self.field() {
                    f.pop();
                }
            }
            TextKey::Enter if on_button => self.bar_choose(cx),
            TextKey::Enter => self.find_next(cx, false),
            TextKey::Tab => {
                if let Some(bar) = &mut self.find {
                    bar.focus = (bar.focus + 1) % BAR_ITEMS;
                }
            }
            TextKey::Left => self.bar_move(Button::Left),
            TextKey::Right => self.bar_move(Button::Right),
            TextKey::Up => self.bar_move(Button::Up),
            TextKey::Down => self.bar_move(Button::Down),
            TextKey::Shortcut(c) => return self.shortcut(c, cx),
            TextKey::Escape => return self.back(cx),
            TextKey::Select(on) => self.shift = on,
            TextKey::Home | TextKey::End | TextKey::PageUp | TextKey::PageDown => {}
        }
        Nav::Stay
    }

    fn shortcut(&mut self, c: char, cx: &mut Cx) -> Nav {
        match c {
            's' => self.save(cx, false, false),
            'z' => self.undo(cx),
            'y' => self.redo(cx),
            'f' => self.open_find(),
            'g' => self.open_goto(),
            'c' => self.copy(cx),
            'x' => self.cut(cx),
            'v' => self.paste(cx),
            'a' => {
                if let Some(b) = self.buf.as_mut() {
                    b.select_all();
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    fn input_ask(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let Some(ask) = &mut self.ask else {
            return Nav::Stay;
        };
        let last = ask.labels.len() - 1;
        match b {
            Button::Up => ask.focus = ask.focus.saturating_sub(1),
            Button::Down => ask.focus = (ask.focus + 1).min(last),
            Button::B => self.ask = None,
            Button::A => {
                let (kind, focus) = (ask.kind, ask.focus);
                self.ask = None;
                match (kind, focus) {
                    (AskKind::Leave, 0) => self.save(cx, false, true),
                    (AskKind::Leave, 1) => return Nav::Pop,
                    (AskKind::Changed { leave }, 0) => self.save(cx, true, leave),
                    _ => {}
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    fn input_menu(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let Some(menu) = &mut self.menu else {
            return Nav::Stay;
        };
        match b {
            Button::Up => {
                menu.step(CLIPS.len(), -1);
            }
            Button::Down => {
                menu.step(CLIPS.len(), 1);
            }
            Button::B | Button::X => self.menu = None,
            Button::A => {
                let clip = CLIPS[menu.focus];
                self.menu = None;
                match clip {
                    Clip::Copy => self.copy(cx),
                    Clip::Cut => self.cut(cx),
                    Clip::Paste => self.paste(cx),
                    Clip::Line => {
                        if let Some(b) = self.buf.as_mut() {
                            b.select_line();
                        }
                    }
                    Clip::All => {
                        if let Some(b) = self.buf.as_mut() {
                            b.select_all();
                        }
                    }
                    Clip::Redo => self.redo(cx),
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    fn input_goto(&mut self, b: Button) -> Nav {
        let Some(kb) = &mut self.goto else {
            return Nav::Stay;
        };
        let (r, c) = kb.selected();
        let on_submit = kb.rows()[r].get(c) == Some(&Key::Submit);
        match b {
            Button::B => self.goto = None,
            Button::Start => self.submit_goto(),
            Button::A if on_submit => self.submit_goto(),
            // X erases, as on the name keyboard (S16h).
            Button::X => {
                kb.handle(Button::Y);
            }
            b => {
                kb.handle(b);
            }
        }
        Nav::Stay
    }

    fn input_typing(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::B => {
                self.typing = false;
                Nav::Stay
            }
            Button::Start => {
                self.save(cx, false, false);
                Nav::Stay
            }
            Button::X => {
                self.menu = Some(Scroll::default());
                Nav::Stay
            }
            Button::Select => Nav::Stay,
            b => match self.kb.key(b) {
                // OK hides the keyboard.
                Some(TextKey::Escape) => {
                    self.typing = false;
                    Nav::Stay
                }
                Some(k) => self.key(k, cx),
                None => Nav::Stay,
            },
        }
    }

    fn input_bar(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::Up | Button::Down | Button::Left | Button::Right => self.bar_move(b),
            Button::A => self.bar_choose(cx),
            Button::Y => {
                let focus = self.find.as_ref().map_or(0, |b| b.focus);
                let target = if focus == 1 {
                    Target::With
                } else {
                    Target::Find
                };
                self.show_keyboard(cx, target);
            }
            Button::R => self.find_next(cx, false),
            Button::L => self.undo(cx),
            Button::X => self.menu = Some(Scroll::default()),
            Button::Start => self.save(cx, false, false),
            Button::Select => self.open_goto(),
            Button::B => return self.back(cx),
        }
        Nav::Stay
    }

    fn input_text(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::Up => self.step(Dir::Up),
            Button::Down => self.step(Dir::Down),
            Button::Left => self.step(Dir::Left),
            Button::Right => self.step(Dir::Right),
            Button::A | Button::Y => self.show_keyboard(cx, Target::Text),
            Button::X => self.menu = Some(Scroll::default()),
            Button::Start => self.save(cx, false, false),
            Button::L => self.undo(cx),
            Button::R => self.open_find(),
            Button::Select => self.open_goto(),
            Button::B => return self.back(cx),
        }
        Nav::Stay
    }

    // ---- drawing

    /// The hint strip: Salvar START · Desfazer L1 · Buscar R1 · Ir para
    /// linha SELECT (Salvar and Desfazer greyed when read-only).
    fn draw_strip(&self, f: &mut Frame, cx: &Cx, y: i32, h: i32) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        let ro = self.read_only();
        let items: [(&str, &str, &str, bool); 4] = [
            (icons::SAVE, "arquivos.ed_save", "START", ro),
            (icons::UNDO_2, "arquivos.ed_undo", "L1", ro),
            (icons::SEARCH, "arquivos.ed_find", "R1", false),
            (icons::HASH, "arquivos.ed_goto", "SELECT", false),
        ];
        let lst = style(Face::Regular, m.hint_px, t.text);
        let cst = style(Face::Bold, m.small_px, t.text);
        let cap_w = |f: &mut Frame, k: &str| m.key_w.max(f.measure(k, cst) as i32 + 2 * m.px(5.));
        let labels: Vec<String> = items.iter().map(|i| cx.t(i.1)).collect();
        let room = m.w as i32 - 2 * m.pad;
        // With icons, then without, then closer.
        let (ic, inner) = (m.px(15.), m.px(6.));
        let mut layout = None;
        for (icons_on, between) in [(true, m.px(18.)), (false, m.px(14.)), (false, m.px(8.))] {
            let mut w = 0;
            for (n, it) in items.iter().enumerate() {
                if icons_on {
                    w += ic + inner;
                }
                w += f.measure(&labels[n], lst) as i32 + inner + cap_w(f, it.2);
            }
            w += between * (items.len() as i32 - 1);
            if w <= room {
                layout = Some((icons_on, between));
                break;
            }
        }
        let (icons_on, between) = layout.unwrap_or((false, m.px(6.)));
        let mid = y + h / 2;
        let lh = line_h(lst.size) as i32;
        let mut x = m.pad;
        let cap_h = m.px(18.).max(line_h(m.small_px) as i32);
        for (n, (svg, _, cap, dim)) in items.iter().enumerate() {
            let ink = if *dim { t.muted } else { t.text_secondary };
            if icons_on {
                ui::icon(f, Icon::Svg(svg), ui::square(x + ic / 2, mid, ic), ink)?;
                x += ic + inner;
            }
            let st = style(
                Face::Regular,
                m.hint_px,
                if *dim { t.muted } else { t.text },
            );
            text_at(f, &labels[n], st, x, mid - lh / 2, lh)?;
            x += f.measure(&labels[n], st) as i32 + inner;
            x += chrome::key_cap(f, cx, cap, x, mid, cap_h)? + between;
        }
        Ok(())
    }

    /// The text panel: the gutter, the visible lines, the selection and
    /// the caret.
    fn draw_text(&mut self, f: &mut Frame, cx: &Cx, r: Rect, chip: bool) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        f.panel(r, m.r_card, glass(cx))?;
        let size = tpx(cx, 13.);
        let st = style(Face::Mono, size, t.text);
        let pitch = (f32::from(size) * 1.46).round() as i32;
        let lh = (line_h(size) as i32).min(pitch);
        let cw = (f.measure("0123456789", st) as f32 / 10.).max(1.);
        let pad_y = m.px(8.);
        let rows = (((r.height() as i32 - 2 * pad_y) / pitch).max(1)) as usize;
        let Some(v) = (match (&self.buf, &self.frozen) {
            (Some(b), _) => Some(View::Live(b)),
            (None, Some(fz)) => Some(View::Frozen(fz)),
            _ => None,
        }) else {
            return Ok(());
        };
        let len = v.len();
        let digits = len.to_string().len().max(2);
        let gut_x = r.x() + m.px(10.);
        let gut_w = (digits as f32 * cw).ceil() as i32;
        let text_x = gut_x + gut_w + m.px(14.);
        let cols = (((r.right() - m.px(10.) - text_x) as f32 / cw)
            .floor()
            .max(1.)) as usize;
        // The caret stays in view: the lines and the columns follow it.
        let c = v.cursor();
        // The "Teclado" chip covers the last line: the caret stays above it.
        let clear = if chip && rows > 2 { rows - 1 } else { rows };
        if self.phase == Phase::Ready {
            if c.line < self.top {
                self.top = c.line;
            } else if c.line >= self.top + clear {
                self.top = c.line + 1 - clear;
            }
            self.top = self.top.min(len.saturating_sub(1));
            let cd = dcol(v.line(c.line), c.col);
            if cd < self.left {
                self.left = cd.saturating_sub(4);
            } else if cd >= self.left + cols {
                self.left = cd + 1 - cols + 4.min(cols - 1);
            }
        }
        self.rows = rows;
        self.cols = cols;
        let (top, left) = (self.top, self.left);
        let end = (top + rows).min(len);
        self.cache
            .prune(self.rev, self.lang, (left, cols), (top, end));
        let sel = v.selection();
        let sel_fill = Rgba {
            a: 0x80,
            ..t.highlight_bg
        };
        let x_of = |d: usize| text_x + ((d.saturating_sub(left)) as f32 * cw).round() as i32;
        for i in top..end {
            let y = r.y() + pad_y + (i - top) as i32 * pitch;
            let line = v.line(i);
            if i == c.line {
                f.fill(
                    Rect::new(r.x() + 1, y, r.width() - 2, pitch as u32),
                    0.,
                    white(0x0D),
                )?;
            }
            // The selection on this line.
            if let Some((a, b)) = sel.filter(|(a, b)| a.line <= i && i <= b.line) {
                let from = if a.line == i { dcol(line, a.col) } else { 0 };
                let mut to = if b.line == i {
                    dcol(line, b.col)
                } else {
                    dcol(line, usize::MAX) + 1
                };
                to = to.min(left + cols);
                if to > from.max(left) {
                    let x0 = x_of(from.max(left));
                    let x1 = x_of(to);
                    f.fill(
                        Rect::new(x0, y, (x1 - x0).max(1) as u32, pitch as u32),
                        2. * m.scale,
                        sel_fill,
                    )?;
                }
            }
            // The number.
            let num = (i + 1).to_string();
            let nst = style(Face::Mono, size, if i == c.line { t.text } else { t.muted });
            text_right(f, &num, nst, gut_x + gut_w + 1, y + (pitch - lh) / 2, lh)?;
            for s in self.cache.get(i, line) {
                let sst = style(Face::Mono, size, ink_of(cx, s.tok));
                text_at(
                    f,
                    &s.text,
                    sst,
                    x_of(left + s.col),
                    y + (pitch - lh) / 2,
                    lh,
                )?;
            }
        }
        // The caret.
        if (top..end).contains(&c.line) {
            let cd = dcol(v.line(c.line), c.col);
            if cd >= left && cd <= left + cols {
                let y = r.y() + pad_y + (c.line - top) as i32 * pitch;
                f.fill(
                    Rect::new(
                        x_of(cd),
                        y + m.px(1.),
                        m.px(2.) as u32,
                        (pitch - m.px(2.)).max(1) as u32,
                    ),
                    0.,
                    t.text,
                )?;
            }
        }
        Ok(())
    }

    /// "^ Teclado" at the panel's bottom (the keyboard is hidden).
    fn draw_chip(&self, f: &mut Frame, cx: &Cx, r: Rect) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        let st = style(Face::Regular, m.small_px, t.text_secondary);
        let label = cx.t("arquivos.hint_keyboard");
        let lh = line_h(st.size) as i32;
        let ic = m.px(12.);
        let h = (lh + m.px(6.)).max(m.px(22.));
        let w = m.px(10.) + ic + m.px(5.) + f.measure(&label, st) as i32 + m.px(12.);
        let x = r.x() + (r.width() as i32 - w) / 2;
        let y = r.bottom() - h - m.px(6.);
        let bg = t.background;
        f.fill(
            Rect::new(x, y, w as u32, h as u32),
            h as f32 / 2.,
            Rgba { a: 0xE0, ..bg },
        )?;
        f.panel(
            Rect::new(x, y, w as u32, h as u32),
            h as f32 / 2.,
            (Rgba { a: 0, ..bg }, t.border, None),
        )?;
        let mid = y + h / 2;
        ui::icon(
            f,
            Icon::Svg(icons::CHEVRON_UP),
            ui::square(x + m.px(10.) + ic / 2, mid, ic),
            t.text_secondary,
        )?;
        text_at(
            f,
            &label,
            st,
            x + m.px(10.) + ic + m.px(5.),
            mid - lh / 2,
            lh,
        )
    }

    /// S40q's bar, `h` high from `y`.
    fn draw_bar(&self, f: &mut Frame, cx: &Cx, r: Rect) -> Result<(), String> {
        let Some(bar) = &self.find else {
            return Ok(());
        };
        let m = &cx.m;
        let t = &cx.theme;
        card(f, cx, r)?;
        let pad = m.px(8.);
        let gap = m.px(6.);
        let row_h = (r.height() as i32 - 2 * pad - gap) / 2;
        let st = style(Face::Regular, m.small_px, t.text);
        let lh = line_h(st.size) as i32;
        let lit = |n: usize| bar.focus == n;
        let editing = |n: usize| {
            self.typing
                && match self.target {
                    Target::Find => n == 0,
                    Target::With => n == 1,
                    Target::Text => false,
                }
        };
        // The fields.
        let inner = r.width() as i32 - 2 * pad;
        let fw = (inner - gap) / 2;
        for (n, (value, hint)) in [
            (&bar.needle, cx.t("arquivos.ed_find")),
            (&bar.with, cx.t("arquivos.ed_replace_with")),
        ]
        .into_iter()
        .enumerate()
        {
            let fr = Rect::new(
                r.x() + pad + n as i32 * (fw + gap),
                r.y() + pad,
                fw as u32,
                row_h as u32,
            );
            let radius = 8. * m.scale;
            f.fill(
                fr,
                radius,
                Rgba {
                    a: 0x66,
                    ..t.background
                },
            )?;
            let (ring, ring_w) = if lit(n) {
                (t.highlight_bg, m.px(2.) as f32)
            } else {
                (t.border, 1.)
            };
            let rr = f.radius(fr, radius);
            f.shapes.ring(f.canvas, fr, rr, ring_w, ring)?;
            let x = fr.x() + m.px(10.);
            let room = fw - 2 * m.px(10.) - m.px(4.);
            let y = fr.y() + (row_h - lh) / 2;
            let mut end = x;
            if value.is_empty() {
                let hst = style(Face::Regular, m.small_px, t.muted);
                let shown = fit(f, &hint, hst, room);
                text_at(f, &shown, hst, x, y, lh)?;
            } else {
                // A long word shows its end (what is typed).
                let mut shown = value.as_str();
                while !shown.is_empty() && f.measure(shown, st) as i32 > room {
                    let mut it = shown.char_indices().skip(1);
                    shown = it.next().map_or("", |(i, _)| &shown[i..]);
                }
                text_at(f, shown, st, x, y, lh)?;
                end = x + f.measure(shown, st) as i32 + m.px(2.);
            }
            if editing(n) {
                f.fill(
                    Rect::new(end, y, m.px(2.) as u32, lh as u32),
                    0.,
                    t.highlight_bg,
                )?;
            }
        }
        // The toggle and the buttons.
        let labels = [
            cx.t("arquivos.ed_case"),
            cx.t("arquivos.ed_prev"),
            cx.t("arquivos.ed_next"),
            cx.t("arquivos.ed_replace"),
            cx.t("arquivos.ed_replace_all"),
        ];
        let check = m.px(12.);
        let mut bpad = m.px(10.);
        let widths = |f: &mut Frame, bpad: i32| -> Vec<i32> {
            labels
                .iter()
                .enumerate()
                .map(|(n, l)| {
                    let mut w = f.measure(l, st) as i32 + 2 * bpad;
                    if n == 0 {
                        w += check + m.px(6.);
                    }
                    w
                })
                .collect()
        };
        let mut ws = widths(f, bpad);
        let total = |ws: &[i32]| ws.iter().sum::<i32>() + gap * (ws.len() as i32 - 1);
        if total(&ws) > inner {
            bpad = m.px(5.);
            ws = widths(f, bpad);
        }
        // Still too wide: every button gives up the same share.
        let over = total(&ws) - inner;
        if over > 0 {
            let cut = over / ws.len() as i32 + 1;
            for w in &mut ws {
                *w -= cut;
            }
        }
        let mut x = r.x() + pad;
        let y = r.y() + pad + row_h + gap;
        for (n, label) in labels.iter().enumerate() {
            let item = n + 2;
            let br = Rect::new(x, y, ws[n].max(1) as u32, row_h as u32);
            let radius = 8. * m.scale;
            let ink = if lit(item) {
                f.fill(br, radius, t.highlight_bg)?;
                t.highlight_text
            } else {
                f.panel(br, radius, (white(0x0D), t.border, None))?;
                t.text
            };
            let mut lx = x + bpad;
            if n == 0 {
                let cr = Rect::new(lx, y + (row_h - check) / 2, check as u32, check as u32);
                if bar.case {
                    f.fill(
                        cr,
                        3. * m.scale,
                        if lit(item) {
                            t.highlight_text
                        } else {
                            t.highlight_bg
                        },
                    )?;
                    f.icon(
                        archr_ui::kit::Glyph::Check,
                        cr,
                        if lit(item) {
                            t.highlight_bg
                        } else {
                            t.highlight_text
                        },
                    )?;
                } else {
                    let rr = f.radius(cr, 3. * m.scale);
                    f.shapes.ring(f.canvas, cr, rr, 1., ink)?;
                }
                lx += check + m.px(6.);
            }
            let bst = style(Face::Regular, m.small_px, ink);
            let room = x + ws[n] - bpad - lx;
            let shown = fit(f, label, bst, room.max(1));
            text_at(f, &shown, bst, lx, y + (row_h - lh) / 2, lh)?;
            x += ws[n] + gap;
        }
        Ok(())
    }

    /// The X menu, over the text at the right.
    fn draw_menu(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let ro = self.read_only();
        let sel = self.selection().is_some();
        let clip = !self.a.borrow().ed.clip.is_empty();
        let rows: Vec<CardRow> = CLIPS
            .iter()
            .map(|c| {
                let (icon, key, dim) = match c {
                    Clip::Copy => (Some(icons::COPY), "arquivos.ed_copy", !sel),
                    Clip::Cut => (Some(icons::SCISSORS), "arquivos.ed_cut", ro || !sel),
                    Clip::Paste => (
                        Some(icons::CLIPBOARD_PASTE),
                        "arquivos.ed_paste",
                        ro || !clip,
                    ),
                    Clip::Line => (None, "arquivos.ed_select_line", false),
                    Clip::All => (None, "arquivos.ed_select_all", false),
                    Clip::Redo => (Some(icons::REDO_2), "arquivos.ed_redo", ro),
                };
                let mut row = CardRow::new(icon.map(Icon::Svg), cx.t(key));
                row.dim = dim;
                row
            })
            .collect();
        let place = Place {
            right: m.w as i32 - m.px(12.),
            top: m.top_h + m.px(4.),
            bottom: m.h as i32 - m.foot_h - m.px(8.),
            align_bottom: true,
            width: 210.,
        };
        let caption = cx.t("arquivos.hint_copy_paste");
        if let Some(scroll) = &mut self.menu {
            draw_card(
                f,
                cx,
                &place,
                &CardHead::Caption(&caption),
                &rows,
                scroll,
                true,
            )?;
        }
        Ok(())
    }

    fn draw_ask(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let Some(ask) = &self.ask else {
            return Ok(());
        };
        let t = &cx.theme;
        let m = &cx.m;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., t.scrim)?;
        let (icon, choices): ((Icon, Rgba), Vec<Choice>) = match ask.kind {
            AskKind::Leave => (
                (Icon::Svg(icons::SAVE), t.highlight_bg),
                vec![
                    Choice {
                        icon: Some(Icon::Svg(icons::SAVE)),
                        label: ask.labels[0].clone(),
                        sub: String::new(),
                        danger: false,
                        dim: false,
                    },
                    Choice {
                        icon: Some(Icon::Svg(icons::TRASH)),
                        label: ask.labels[1].clone(),
                        sub: cx.t("arquivos.ed_discard_sub"),
                        danger: true,
                        dim: false,
                    },
                    Choice {
                        icon: None,
                        label: ask.labels[2].clone(),
                        sub: String::new(),
                        danger: false,
                        dim: false,
                    },
                ],
            ),
            AskKind::Changed { .. } => (
                (Icon::Svg(icons::TRIANGLE_ALERT), t.warning),
                vec![
                    Choice {
                        icon: Some(Icon::Svg(icons::SAVE)),
                        label: ask.labels[0].clone(),
                        sub: cx.t("arquivos.ed_replace_sub"),
                        danger: true,
                        dim: false,
                    },
                    Choice {
                        icon: None,
                        label: ask.labels[1].clone(),
                        sub: String::new(),
                        danger: false,
                        dim: false,
                    },
                ],
            ),
        };
        draw_question(
            f,
            cx,
            icon,
            (&ask.title, &ask.sub),
            &[],
            &choices,
            ask.focus,
        )
    }

    /// The docked code keyboard, its top.
    fn draw_keyboard(&self, f: &mut Frame, cx: &Cx, bottom: i32) -> Result<i32, String> {
        let m = &cx.m;
        let key_h = m.px(30.);
        let (left, width) = (m.pad + m.px(6.), m.w as i32 - 2 * (m.pad + m.px(6.)));
        let rows = self.kb.rows().len() as i32;
        let gap = m.px(6.);
        let top = bottom - rows * key_h - (rows - 1) * gap;
        let sheet = Rect::new(
            m.px(6.),
            top - m.px(8.),
            (m.w as i32 - 2 * m.px(6.)) as u32,
            (bottom - top + 2 * m.px(8.)) as u32,
        );
        card(f, cx, sheet)?;
        crate::screens::search::keyboard_in(
            f,
            cx,
            &self.kb,
            bottom,
            &cx.t("player.hint.ok"),
            key_h,
            (left, width),
        )?;
        Ok(sheet.y())
    }

    fn draw_header(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let crumb_st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
        let title_st = title_style(cx, m.title_px);
        let right = chrome::status_left(f, cx) - m.px(12.);
        let dot = m.px(8.);
        // The pill's own room (chevron, paddings) and the gap to the title.
        let pill = m.px(8.) + m.px(16.) + m.px(4.) + m.px(12.) + m.gap;
        let title_w = f.measure(&self.name, title_st) as i32;
        let crumb = format!("{} / {}", cx.t("arquivos.title"), self.folder);
        let crumb_room = (right - m.pad - pill - title_w.min((right - m.pad) / 2) - dot - m.px(8.))
            .max(m.px(40.));
        let crumb = fit(f, &crumb, crumb_st, crumb_room).into_owned();
        let crumb_w = f.measure(&crumb, crumb_st) as i32;
        let title_x = m.pad + pill + crumb_w;
        let title = fit(
            f,
            &self.name,
            title_st,
            (right - title_x - dot - m.px(8.)).max(m.px(20.)),
        )
        .into_owned();
        chrome::top_bar(f, cx, Some(&crumb), &title)?;
        if self.dirty_dot() {
            let x = title_x + f.measure(&title, title_st) as i32 + m.px(8.);
            let mid = m.top_h / 2;
            f.fill(
                Rect::new(x, mid - dot / 2, dot as u32, dot as u32),
                dot as f32 / 2.,
                cx.theme.warning,
            )?;
        }
        Ok(())
    }

    fn apply_pose(&mut self) {
        let Some(pose) = self.pose.take() else { return };
        if let Some(b) = self.buf.as_mut() {
            b.move_to(pose.anchor, false);
            b.move_to(pose.cursor, true);
        }
        if let Some((needle, with)) = pose.find {
            self.find = Some(FindBar {
                needle,
                with,
                case: false,
                focus: 4,
            });
        }
        self.typing = pose.keyboard;
    }

    fn done(&mut self, done: Done, cx: &mut Cx) -> Nav {
        match done {
            Done::Loaded(Ok(buf)) => {
                self.lang = syntax::lang_of(&self.name, buf.line(0));
                self.buf = Some(buf);
                self.phase = Phase::Ready;
                self.rev += 1;
                self.apply_pose();
            }
            Done::Loaded(Err(e)) => {
                cx.say(match e {
                    LoadError::TooBig(size) => cx.i18n.format(
                        "arquivos.ed_too_big",
                        &[
                            ("size", &super::size_text(cx, size)),
                            ("max", &super::size_text(cx, MAX_FILE)),
                        ],
                    ),
                    LoadError::Binary => cx.t("arquivos.ed_binary"),
                    LoadError::Io(m) => {
                        cx.i18n.format("arquivos.ed_open_failed", &[("reason", &m)])
                    }
                });
                return Nav::Pop;
            }
            Done::Saved {
                buf,
                result,
                backed,
            } => {
                let leave = matches!(self.phase, Phase::Saving { leave: true });
                self.buf = Some(buf);
                self.frozen = None;
                self.phase = Phase::Ready;
                self.rev += 1;
                if backed {
                    self.backup_due = false;
                }
                match result {
                    Ok(()) => {
                        cx.say(cx.t("arquivos.ed_saved"));
                        if leave {
                            return Nav::Pop;
                        }
                    }
                    Err(Fail::Changed) => self.ask(cx, AskKind::Changed { leave }),
                    Err(Fail::Io(m)) => {
                        cx.say(cx.i18n.format("arquivos.ed_save_failed", &[("reason", &m)]))
                    }
                    Err(Fail::Backup(m)) => {
                        cx.say(cx.i18n.format("arquivos.ed_bak_failed", &[("reason", &m)]))
                    }
                }
            }
        }
        Nav::Stay
    }
}

impl Screen for EditorScreen {
    fn id(&self) -> ScreenId {
        if self.find.is_some() {
            ScreenId::S40q
        } else {
            ScreenId::S40h
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.ask.is_some() {
            return self.input_ask(b, cx);
        }
        if self.menu.is_some() {
            return self.input_menu(b, cx);
        }
        if self.goto.is_some() {
            return self.input_goto(b);
        }
        if !self.ready() {
            // Opening or saving: only B (leaving waits for the save).
            return match (b, self.phase) {
                (Button::B, Phase::Loading) => Nav::Pop,
                _ => Nav::Stay,
            };
        }
        if self.typing {
            return self.input_typing(b, cx);
        }
        if self.find.is_some() {
            return self.input_bar(b, cx);
        }
        self.input_text(b, cx)
    }

    fn trigger(&mut self, t: Trigger, _cx: &mut Cx) -> Nav {
        self.held[t as usize] = true;
        Nav::Stay
    }

    fn trigger_up(&mut self, t: Trigger, _cx: &mut Cx) {
        self.held[t as usize] = false;
    }

    fn wants_text(&self) -> bool {
        true
    }

    fn text(&mut self, k: TextKey, cx: &mut Cx) -> Nav {
        self.dirty = true;
        // Shift is followed whatever is up, so it never sticks.
        if let TextKey::Select(on) = k {
            self.shift = on;
            return Nav::Stay;
        }
        // The questions and the menu read the keys as the pad's.
        if self.ask.is_some() || self.menu.is_some() {
            let b = match k {
                TextKey::Up => Button::Up,
                TextKey::Down => Button::Down,
                TextKey::Enter => Button::A,
                TextKey::Escape => Button::B,
                _ => return Nav::Stay,
            };
            return self.input(b, cx);
        }
        if let Some(kb) = &mut self.goto {
            match k {
                TextKey::Insert(s) => {
                    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
                    let mut value = kb.text().to_owned();
                    value.push_str(&digits);
                    value.truncate(GOTO_DIGITS);
                    let mut next = Keyboard::new(Mode::Digits, value);
                    next.max = GOTO_DIGITS;
                    *kb = next;
                }
                TextKey::Backspace => {
                    kb.handle(Button::Y);
                }
                TextKey::Enter => self.submit_goto(),
                TextKey::Escape => self.goto = None,
                _ => {}
            }
            return Nav::Stay;
        }
        if !self.ready() {
            return Nav::Stay;
        }
        self.key(k, cx)
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., t.background)?;
        self.draw_header(f, cx)?;
        let foot = m.h as i32 - m.foot_h;
        let side = m.px(12.);
        let mut y = m.top_h;
        if !self.typing {
            let strip_h = m.px(30.);
            self.draw_strip(f, cx, y, strip_h)?;
            y += strip_h;
        } else {
            y += m.px(4.);
        }
        // From the bottom: the keyboard, the status line, the bar.
        let mut bottom = foot - m.px(6.);
        if self.typing && self.ready() {
            bottom = self.draw_keyboard(f, cx, bottom - m.px(8.))? - m.px(4.);
        }
        let sst = style(Face::Mono, tpx(cx, 11.), t.muted);
        let slh = line_h(sst.size) as i32;
        let status_y = bottom - slh;
        bottom = status_y - m.px(6.);
        if self.find.is_some() {
            let bar_h =
                2 * m.px(28.).max(line_h(m.small_px) as i32 + m.px(8.)) + m.px(6.) + 2 * m.px(8.);
            let r = Rect::new(
                side,
                bottom - bar_h,
                (m.w as i32 - 2 * side) as u32,
                bar_h as u32,
            );
            self.draw_bar(f, cx, r)?;
            bottom = r.y() - m.px(6.);
        }
        let panel = Rect::new(
            side,
            y,
            (m.w as i32 - 2 * side) as u32,
            (bottom - y).max(1) as u32,
        );
        match self.phase {
            Phase::Loading => {
                f.panel(panel, m.r_card, glass(cx))?;
                let st = style(Face::Regular, m.small_px, t.text_secondary);
                let s = cx.t("arquivos.ed_loading");
                let w = f.measure(&s, st) as i32;
                let lh = line_h(st.size) as i32;
                text_at(
                    f,
                    &s,
                    st,
                    panel.x() + (panel.width() as i32 - w) / 2,
                    panel.y() + (panel.height() as i32 - lh) / 2,
                    lh,
                )?;
            }
            _ => {
                let chip = !self.typing && self.find.is_none() && !self.read_only() && self.ready();
                self.draw_text(f, cx, panel, chip)?;
                if chip {
                    self.draw_chip(f, cx, panel)?;
                }
            }
        }
        // The status line, made again only when what it says moves.
        if self.phase != Phase::Loading {
            let key: StatusKey = (
                self.rev,
                self.cursor(),
                self.selection(),
                matches!(self.phase, Phase::Saving { .. }),
            );
            let lang = cx.i18n.language();
            let fresh = self
                .status
                .as_ref()
                .is_some_and(|(k, l, ..)| *k == key && l == lang);
            if !fresh {
                let (mut l, r) = self.status_texts(cx);
                if matches!(self.phase, Phase::Saving { .. }) {
                    l = cx.t("arquivos.ed_saving");
                }
                self.status = Some((key, lang.to_owned(), l, r));
            }
            if let Some((_, _, l, r)) = &self.status {
                let room = m.w as i32 - 2 * m.pad;
                let rw = f.measure(r, sst) as i32;
                let r_shown = fit(f, r, sst, room / 2).into_owned();
                let rw = rw.min(f.measure(&r_shown, sst) as i32);
                let l_shown = fit(f, l, sst, room - rw - m.px(12.)).into_owned();
                text_at(f, &l_shown, sst, m.pad, status_y, slh)?;
                text_right(f, &r_shown, sst, m.w as i32 - m.pad, status_y, slh)?;
            }
        }
        chrome::footer_with(f, cx, self.hints(), false)?;
        if self.menu.is_some() {
            self.draw_menu(f, cx)?;
        }
        if let Some(kb) = &self.goto {
            let n = self.view().map_or(1, |v| v.len());
            let title = cx
                .i18n
                .format("arquivos.ed_goto_title", &[("max", &n.to_string())]);
            crate::screens::files::draw_sheet_sel(f, cx, kb, &title, None, false)?;
        }
        self.draw_ask(f, cx)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.ask.is_some() {
            ASK_HINTS
        } else if self.menu.is_some() {
            MENU_HINTS
        } else if self.goto.is_some() {
            NAME_HINTS
        } else if self.typing {
            TYPING_HINTS
        } else if self.find.is_some() {
            FIND_HINTS
        } else if self.read_only() {
            READ_HINTS
        } else {
            HINTS
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.phase != Phase::Ready
    }

    fn wake_at(&self) -> Option<Instant> {
        self.loading().then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        {
            let mut a = self.a.borrow_mut();
            if a.leaving() {
                return Nav::Pop;
            }
            a.tick();
        }
        for (_, done) in self.jobs.poll() {
            self.dirty = true;
            let nav = self.done(done, cx);
            if !matches!(nav, Nav::Stay) {
                return nav;
            }
        }
        Nav::Stay
    }
}

// ---------------------------------------------------------------- S40m

pub struct WarnScreen {
    a: Rc<RefCell<Arquivos>>,
    under: PanesScreen,
    /// 0 Editar mesmo assim, 1 Só ler, 2 Cancelar.
    focus: usize,
    /// The file's name and its folder ("retroarch.cfg",
    /// "/storage/.config/retroarch").
    name: String,
    folder: String,
    dirty: bool,
}

impl WarnScreen {
    /// The warning for the file [`Arquivos::edit`] set, over the panes.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        let console = {
            let a = a.borrow();
            a.editing().map(|p| a.console(p)).unwrap_or_default()
        };
        let lossy = |p: Option<&Path>| {
            p.map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        WarnScreen {
            under: PanesScreen::on(Rc::clone(&a)),
            a,
            focus: 2,
            name: lossy(console.file_name().map(Path::new)),
            folder: lossy(console.parent()),
            dirty: true,
        }
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    /// Editar mesmo assim, Só ler, Cancelar.
    pub fn buttons(&self, cx: &Cx) -> [String; 3] {
        [
            cx.t("arquivos.ed_warn_edit"),
            cx.t("arquivos.ed_warn_read"),
            cx.t("arquivos.hint_cancel"),
        ]
    }

    /// The warning's sentence.
    pub fn message(&self, cx: &Cx) -> String {
        cx.t("arquivos.ed_warn_text")
    }

    fn choices(&self, cx: &Cx) -> [Choice; 3] {
        let [edit, read, cancel] = self.buttons(cx);
        [
            Choice {
                icon: Some(Icon::Svg(icons::PENCIL)),
                label: edit,
                sub: cx.t("arquivos.ed_warn_edit_sub"),
                danger: true,
                dim: false,
            },
            Choice {
                icon: Some(Icon::Svg(icons::FILE_TEXT)),
                label: read,
                sub: cx.t("arquivos.ed_warn_read_sub"),
                danger: false,
                dim: false,
            },
            Choice {
                icon: None,
                label: cancel,
                sub: String::new(),
                danger: false,
                dim: false,
            },
        ]
    }

    fn draw_dialog(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        let small = m.small_px;
        let lh = line_h(small) as i32;
        let (pad_x, pad_y, gap) = (m.px(20.), m.px(18.), m.px(12.));
        let w = m.px(400.).min(m.w as i32 - 2 * m.px(12.));
        let inner = w - 2 * pad_x;
        let head_h = (line_h(tpx(cx, 17.)) as i32 + m.px(2.) + lh).max(m.px(24.));
        let st = style(Face::Regular, small, t.text_secondary);
        let lines = ui::wrap(f, &self.message(cx), st, inner, 4);
        let text_h = lines.len() as i32 * lh;
        let choices = self.choices(cx);
        let h = 2 * pad_y + head_h + gap + text_h + gap + choices_h(cx, &choices);
        let r = place(cx, w, h);
        card(f, cx, r)?;
        let (x, mut y) = (r.x() + pad_x, r.y() + pad_y);
        head(
            f,
            cx,
            Icon::Svg(icons::TRIANGLE_ALERT),
            t.warning,
            &self.name,
            &self.folder,
            "",
            (x, y, inner),
        )?;
        y += head_h + gap;
        for line in &lines {
            let line = fit(f, line, st, inner);
            text_at(f, &line, st, x, y, lh)?;
            y += lh;
        }
        y += gap;
        draw_choices(f, cx, &choices, self.focus, (x, y, inner))
    }

    fn choose(&mut self, cx: &mut Cx) -> Nav {
        let access = match self.focus {
            0 => Access::Backup,
            1 => Access::ReadOnly,
            _ => return Nav::Pop,
        };
        self.a.borrow_mut().grant(access);
        cx.pending = Some(Open::Arquivos(Shared(Rc::clone(&self.a))));
        Nav::Replace(ScreenId::S40h)
    }
}

impl Screen for WarnScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40m
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::Up => self.focus = self.focus.saturating_sub(1),
            Button::Down => self.focus = (self.focus + 1).min(2),
            Button::A => return self.choose(cx),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        // The panes first: they borrow the shared state themselves.
        self.under.draw_under(f, cx)?;
        let m = &cx.m;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., cx.theme.scrim)?;
        self.draw_dialog(f, cx)?;
        chrome::footer_with(f, cx, ASK_HINTS, false)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        ASK_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.a.borrow().loading()
    }

    fn wake_at(&self) -> Option<Instant> {
        self.loading().then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        let mut a = self.a.borrow_mut();
        if a.leaving() {
            return Nav::Pop;
        }
        a.tick();
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_expand_tabs_and_clip_to_the_window() {
        let s = segments(Lang::Sh, "\techo $HOME # hi", 0, 80);
        let texts: Vec<(Tok, usize, &str)> =
            s.iter().map(|s| (s.tok, s.col, s.text.as_str())).collect();
        assert_eq!(
            texts,
            [
                (Tok::Keyword, 4, "echo"),
                (Tok::Variable, 9, "$HOME"),
                (Tok::Comment, 15, "# hi")
            ]
        );
        // From column 6, 5 wide: "ho $H".
        let s = segments(Lang::Sh, "\techo $HOME # hi", 6, 5);
        let texts: Vec<(usize, &str)> = s.iter().map(|s| (s.col, s.text.as_str())).collect();
        assert_eq!(texts, [(0, "ho"), (3, "$H")]);
        assert_eq!(dcol("\tab", 1), 4);
        assert_eq!(dcol("a\tb", 2), 4);
    }

    #[test]
    fn a_selection_counts_line_breaks() {
        let b = Buffer::from_text("abc\ndefgh\nij");
        let v = View::Live(&b);
        assert_eq!(
            selected_chars(&v, (Pos { line: 0, col: 1 }, Pos { line: 0, col: 3 })),
            2
        );
        assert_eq!(
            selected_chars(&v, (Pos { line: 0, col: 1 }, Pos { line: 2, col: 1 })),
            10
        );
    }

    /// A save the worker will not take leaves the buffer (and its edits)
    /// in the editor.
    #[test]
    fn a_refused_save_keeps_the_buffer() {
        use crate::nav::Screen;
        use std::sync::{Arc, Condvar, Mutex};
        let dir = tempfile::tempdir().unwrap();
        let mut cx = crate::app::Cx::fixture(640, 480);
        cx.root = Some(dir.path().to_path_buf());
        let file = cx.at("/storage/roms/notas.txt");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "abc\n").unwrap();
        let a = super::super::Arquivos::open(&cx, false).shared();
        a.borrow_mut().edit(file.clone());
        let mut e = EditorScreen::on(Rc::clone(&a));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !e.ready() && std::time::Instant::now() < end {
            e.poll(&mut cx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(e.ready());
        // Every worker busy and the queue full.
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        for _ in 0..crate::net::JOB_QUEUE + crate::net::JOB_WORKERS {
            let (g, f) = (Arc::clone(&gate), file.clone());
            let queued = e.jobs.spawn(0, move || {
                let (open, cv) = &*g;
                let mut o = open.lock().unwrap();
                while !*o {
                    o = cv.wait(o).unwrap();
                }
                Done::Loaded(Buffer::load(&f))
            });
            assert!(queued);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        e.save(&mut cx, true, false);
        assert!(e.buf.is_some(), "the buffer was dropped with the job");
        assert!(e.frozen.is_none());
        assert!(e.ready());
        let (open, cv) = &*gate;
        *open.lock().unwrap() = true;
        cv.notify_all();
    }

    #[test]
    fn bak_keeps_the_name_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let p = PathBuf::from(std::ffi::OsStr::from_bytes(b"/x/a\xff.cfg"));
        assert_eq!(bak_of(&p).as_os_str().as_bytes(), b"/x/a\xff.cfg.bak");
    }
}
