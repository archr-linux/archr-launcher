//! S40c, the actions (`docs/arquivos/maquetes/Arquivos-acoes.dc.html`): a
//! menu over the panes with the item's name, size and folder on top, then
//! Copiar, Recortar, Colar aqui, Renomear, Apagar…, Novo arquivo, Nova
//! pasta, Permissões, Propriedades and Adicionar/Remover dos favoritos. A
//! line that would be refused is greyed, its reason at the footer's left
//! and said when A is pressed on it. With items marked, the actions apply
//! to all of them (Renomear only to one).
//!
//! S40d is the same menu with its NOVO ARQUIVO submenu open (Texto .txt,
//! Script .sh, Configuração .cfg and .ini, Lista de discos .m3u); S40o, the
//! name keyboard (S16h's), asks the name of a rename, a new folder or a new
//! file (`novo.<ext>`, the stem selected: the first key typed replaces it),
//! checked for the pane's file system; the editor (S40h) opens on a new
//! file. S40l (Exibir, START on the panes) is a sheet in S40c's style: the
//! sort (A again turns its direction, ↑ or ↓), hidden files, Selecionar
//! tudo, Inverter seleção, Locais and Lixeira; its choices go to the state
//! and are saved.
//!
//! Nothing here touches the disk: the paste, rename, new folder and new
//! file run as engine jobs ([`Job`], their own thread), started here and
//! ended by [`Arquivos::tick`] (both panes listed again, an
//! [`Event::Finished`] for whatever screen is on top); the state is saved
//! on Arquivos' worker. A modal draws the panes beneath it without holding
//! a borrow of the shared state.
use super::panes::{fit, take_shared, PanesScreen};
use super::{size_text, Arquivos, Clip, Event, Shared};
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style, white};
use crate::files::mounts::{self, Caps, Fs, Mount};
use crate::files::ops::{Env, Job, Op, OpError, Outcome, Policy};
use crate::files::places::{Sort, MAX_FAVORITES};
use crate::files::props::Template;
use crate::files::{self, Kind};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::files::error_text;
use crate::screens::ui::{self, Icon, Scroll};
use crate::screens::{icons, Open, REGISTERED};
use archr_ui::keyboard::{Key, Mode};
use archr_ui::kit::{Align, Face, Glyph, Keyboard, Rgba};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The mock-up's footer (S40c, S40d, S40l).
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_choose"),
    (Hint::B, "arquivos.hint_close"),
];

/// How often a screen looks for a job's end while one runs.
const POLL_EVERY: Duration = Duration::from_millis(60);

/// At most this many ended operations wait to be said.
const MAX_FINISHED: usize = 4;

// ---------------------------------------------------------------- state

/// What an operation of the actions does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    Paste {
        cut: bool,
    },
    Rename,
    Mkdir,
    NewFile,
    /// Mover para a lixeira (S40g).
    Trash,
    /// Apagar definitivamente (S40g).
    Delete,
    /// Restaurar (S40j); its conflicts are asked in S40f.
    Restore,
    /// Esvaziar a lixeira (S40j).
    EmptyTrash,
    /// Aplicar (S40i): the owner or group, then the permission bits, of
    /// every item.
    Perms,
}

/// A name the keyboard (S40o) asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Naming {
    /// The stem of `path`'s name; `ext` (its bytes, as on disk) stays.
    Rename {
        path: PathBuf,
        ext: OsString,
    },
    Mkdir,
    NewFile {
        template: Template,
        ext: &'static str,
    },
}

/// An operation running.
struct Running {
    job: Job,
    work: Work,
    /// The pane and path to put the focus on once listed again.
    focus: Option<(usize, PathBuf)>,
    /// The last question S40f was opened for (by S40e, S40j or the panes,
    /// whichever is on top): one question is asked once.
    asked: Option<crate::files::ops::Question>,
}

/// An operation that ended, waiting to be said.
pub struct Finished {
    pub work: Work,
    pub outcome: Outcome,
    /// What it made (the renamed item, the new folder or file).
    pub path: Option<PathBuf>,
    /// A paste's last figures: the items put in place, of how many, and
    /// the ones skipped (its toast counts them, cancelled too).
    pub counts: super::transfer::Counts,
}

/// The actions' part of the shared state.
#[derive(Default)]
pub struct Act {
    running: Option<Running>,
    finished: Vec<Finished>,
    /// The name S40o asks for.
    naming: Option<Naming>,
    /// The file the editor (S40h) opens.
    pub(super) editing: Option<PathBuf>,
    /// What Apagar… (S40g) and Permissões/Propriedades (S40i) work on.
    pub(super) subject: Vec<PathBuf>,
    /// S40i opens on the permissions (else the properties).
    pub(super) perms: bool,
}

impl Arquivos {
    /// An operation of the actions is running.
    pub fn busy(&self) -> bool {
        self.act.running.is_some()
    }

    /// The running operation's job and what it does (S40e and S40f look at
    /// its progress and its questions).
    pub(super) fn running_job(&self) -> Option<(&Job, Work)> {
        self.act.running.as_ref().map(|r| (&r.job, r.work))
    }

    /// The file the editor opens (a new file).
    pub fn editing(&self) -> Option<&Path> {
        self.act.editing.as_deref()
    }

    /// What Apagar…, Permissões and Propriedades work on (real paths).
    pub fn subject(&self) -> &[PathBuf] {
        &self.act.subject
    }

    /// Permissões (true) or Propriedades was chosen.
    pub fn subject_perms(&self) -> bool {
        self.act.perms
    }

    /// The name S40o asks for next.
    pub fn naming(&self) -> Option<&Naming> {
        self.act.naming.as_ref()
    }

    /// S40o asks for a new file's name from `template` (the mock-ups'
    /// capture).
    pub fn ask_new_file(&mut self, template: Template) {
        self.act.naming = Some(Naming::NewFile {
            template,
            ext: template_ext(template),
        });
    }

    /// What the file system of `pane`'s folder can store (ext4's when no
    /// mount is known).
    pub fn caps(&self, pane: usize) -> Caps {
        let console = self.console(&self.panes[pane].dir);
        caps_in(&console, &self.mounts)
    }

    /// The listing's indexes the actions work on in `pane`: the marked
    /// entries (in the listing's order), else the focused one.
    pub fn targets(&self, pane: usize) -> Vec<usize> {
        let p = &self.panes[pane];
        if p.marked.is_empty() {
            return p.focused().map(|_| p.scroll.focus).into_iter().collect();
        }
        (0..p.listing.entries.len())
            .filter(|&n| p.marked.contains(&p.listing.entries[n].path))
            .collect()
    }

    /// Marks what is not marked in `pane` and takes the marks off the rest.
    pub fn invert_marks(&mut self, pane: usize) {
        let p = &mut self.panes[pane];
        p.marked = p
            .listing
            .entries
            .iter()
            .filter(|e| !p.marked.contains(&e.path))
            .map(|e| e.path.clone())
            .collect();
        p.recount();
    }

    /// Sorts by `sort` (the same again turns its direction), lists both
    /// panes again and saves.
    pub fn sort_by(&mut self, sort: Sort) {
        if self.state.sort == sort {
            self.state.descending = !self.state.descending;
        } else {
            self.state.sort = sort;
            self.state.descending = false;
        }
        self.relist();
    }

    /// Shows the hidden files or hides them, lists both panes again and
    /// saves.
    pub fn toggle_hidden(&mut self) {
        self.state.hidden = !self.state.hidden;
        self.relist();
    }

    fn relist(&mut self) {
        for pane in 0..2 {
            self.refresh(pane);
        }
        self.save_state();
    }

    /// The engine's world: the file systems' capabilities from the mounts
    /// Arquivos knows (a test's or the console's), and the mount table the
    /// trash's operations read, in real paths.
    fn env(&self) -> Env {
        let mounts = self.mounts.clone();
        let prefix = self.prefix.clone();
        let source = Arc::clone(&self.mount_source);
        let at = self.prefix.clone();
        Env {
            mounts: Arc::new(move || super::delete::real_mounts(&at, source())),
            caps_of: Arc::new(move |real: &Path| {
                let console = match prefix.as_deref().map(|root| real.strip_prefix(root)) {
                    Some(Ok(rel)) => Path::new("/").join(rel),
                    _ => real.to_path_buf(),
                };
                caps_in(&console, &mounts)
            }),
            ..Env::default()
        }
    }

    /// Starts `op` on its own thread; false (nothing started) while
    /// another runs.
    pub(crate) fn start_op(&mut self, op: Op, work: Work, focus: Option<(usize, PathBuf)>) -> bool {
        if self.act.running.is_some() {
            return false;
        }
        let job = Job::start_with(op, self.env());
        self.act.running = Some(Running {
            job,
            work,
            focus,
            asked: None,
        });
        true
    }

    /// The running operation, when `works(its work)`, waits on a question
    /// no screen has opened S40f for yet: true once per question (the
    /// caller pushes S40f).
    pub(super) fn question_once(&mut self, works: impl Fn(Work) -> bool) -> bool {
        let Some(run) = self.act.running.as_mut().filter(|r| works(r.work)) else {
            return false;
        };
        match run.job.question() {
            Some(q) if run.asked.as_ref() != Some(&q) => {
                run.asked = Some(q);
                true
            }
            _ => false,
        }
    }

    /// From [`Arquivos::tick`]: an operation that ended lists both panes
    /// again (the focus on what it made) and is kept to be said.
    pub(super) fn poll_op(&mut self) {
        let Some(outcome) = self.act.running.as_ref().and_then(|r| r.job.outcome()) else {
            return;
        };
        let Some(run) = self.act.running.take() else {
            return;
        };
        let done = matches!(outcome, Outcome::Done { .. });
        // Published with the outcome: the job's last figures.
        let counts = super::transfer::Counts::of(&run.job.progress());
        if done && run.work == (Work::Paste { cut: true }) {
            // Moved: nothing is left to paste.
            self.clip = None;
        }
        if matches!(run.work, Work::Trash | Work::Restore | Work::EmptyTrash) {
            // Locais' next look looks whether the trash holds something.
            self.trash_due = true;
        }
        for pane in 0..2 {
            self.refresh(pane);
        }
        if let Some((pane, path)) = run.focus.as_ref().filter(|_| done) {
            self.panes[*pane].want = Some(path.clone());
        }
        if self.act.finished.len() >= MAX_FINISHED {
            self.act.finished.remove(0);
        }
        self.act.finished.push(Finished {
            work: run.work,
            outcome,
            path: run.focus.map(|(_, p)| p),
            counts,
        });
        self.event(Event::Finished);
    }

    /// The first ended operation not said yet.
    pub fn take_finished(&mut self) -> Option<Finished> {
        self.take_finished_if(|_| true)
    }

    pub(super) fn take_finished_if(
        &mut self,
        want: impl Fn(&Finished) -> bool,
    ) -> Option<Finished> {
        let at = self.act.finished.iter().position(want)?;
        let done = self.act.finished.remove(at);
        if self.act.finished.is_empty() {
            self.events.retain(|e| *e != Event::Finished);
        }
        Some(done)
    }
}

/// `name` split as [`files::split_name`] does, on its bytes: a name that is
/// not UTF-8 keeps them (the stem and the extension as on disk).
fn split_os(name: &std::ffi::OsStr) -> (&std::ffi::OsStr, &std::ffi::OsStr) {
    use std::os::unix::ffi::OsStrExt;
    let b = name.as_bytes();
    let lower = b.to_ascii_lowercase();
    let at = lower
        .windows(5)
        .rposition(|w| w == b".tar.")
        .filter(|&i| i > 0)
        .or_else(|| {
            b.iter()
                .rposition(|&c| c == b'.')
                .filter(|&i| i > 0 && i + 1 < b.len())
        });
    match at {
        Some(i) => (
            std::ffi::OsStr::from_bytes(&b[..i]),
            std::ffi::OsStr::from_bytes(&b[i..]),
        ),
        None => (name, std::ffi::OsStr::new("")),
    }
}

/// The capabilities of the file system holding `console`.
fn caps_in(console: &Path, all: &[Mount]) -> Caps {
    mounts::mount_of(console, all).map_or_else(|| Fs::Ext4.caps(), |m| m.fs.caps())
}

fn template_ext(t: Template) -> &'static str {
    match t {
        Template::Txt => ".txt",
        Template::Sh => ".sh",
        Template::Cfg => ".cfg",
        Template::Ini => ".ini",
        Template::M3u => ".m3u",
    }
}

/// What an ended operation did, or why it did not, in words.
pub fn finished_text(cx: &Cx, done: &Finished) -> String {
    if let Work::Paste { cut } = done.work {
        if !matches!(done.outcome, Outcome::Failed(_)) {
            return super::transfer::paste_text(cx, cut, &done.outcome, done.counts);
        }
    }
    if let (Outcome::Done { items }, Some(key)) =
        (&done.outcome, super::delete::done_key(done.work))
    {
        return super::delete::done_text(cx, key, done.work, *items, done.counts);
    }
    if let (Work::Perms, Outcome::Failed(e)) = (done.work, &done.outcome) {
        if done.counts.total > 1 {
            return cx.i18n.format(
                "arquivos.perms_partial",
                &[
                    ("done", &done.counts.done.to_string()),
                    ("total", &done.counts.total.to_string()),
                    ("reason", &op_error(cx, done.work, e)),
                ],
            );
        }
    }
    match &done.outcome {
        Outcome::Done { .. } => cx.t(match done.work {
            Work::Paste { cut: false } => "player.files.done_copy",
            Work::Paste { cut: true } => "player.files.done_move",
            Work::Rename => "player.files.done_rename",
            Work::Mkdir => "player.files.done_mkdir",
            Work::NewFile => "arquivos.done_new_file",
            Work::Perms => "arquivos.done_perms",
            // Said by `delete::done_text`.
            Work::Trash | Work::Delete | Work::Restore | Work::EmptyTrash => {
                "player.files.done_delete"
            }
        }),
        Outcome::Cancelled => cx.t("player.files.cancelled"),
        Outcome::NeedsPassword => cx.t("player.files.err_password"),
        Outcome::Failed(e) => op_error(cx, done.work, e),
    }
}

/// The engine's reason, in Arquivos' words.
fn op_error(cx: &Cx, work: Work, e: &OpError) -> String {
    match e {
        OpError::NoTrash(_) => cx.t("arquivos.err_no_trash"),
        // The name was checked before: what is left is a name that exists.
        OpError::NameInvalid if !matches!(work, Work::Paste { .. }) => cx.t("arquivos.err_exists"),
        e => error_text(cx, e),
    }
}

// ---------------------------------------------------------------- cards

/// A line of a card (S40c, S40d, S40l; the editor's X menu).
pub(super) struct CardRow {
    icon: Option<Icon>,
    label: String,
    /// A second line (S40d's extensions).
    sub: Option<String>,
    pub(super) dim: bool,
    /// A submenu opens from it (›).
    more: bool,
    /// On (S40l's toggles): a check at its end.
    on: bool,
}

impl CardRow {
    pub(super) fn new(icon: Option<Icon>, label: String) -> Self {
        CardRow {
            icon,
            label,
            sub: None,
            dim: false,
            more: false,
            on: false,
        }
    }
}

/// A card's head: an item's name and its line (S40c, S40l), or a caption
/// (S40d's NOVO ARQUIVO).
pub(super) enum CardHead<'a> {
    Item(&'a str, &'a str),
    Caption(&'a str),
}

/// Where a card goes: its right edge, the top it may start at and the
/// bottom it may reach; `align_bottom` puts its bottom there (S40d's).
pub(super) struct Place {
    pub(super) right: i32,
    pub(super) top: i32,
    pub(super) bottom: i32,
    pub(super) align_bottom: bool,
    /// The mock-up's width (css px): wider when its lines need it.
    pub(super) width: f32,
}

/// The sizes of a card at this screen.
struct CardLook {
    pad: i32,
    row_pad: i32,
    icon: i32,
    gap: i32,
    row_h: i32,
    pitch: i32,
    lh: i32,
    /// The head's lines sit closer (the mock-up's 13 and 11 px there).
    tight: i32,
}

impl CardLook {
    fn new(cx: &Cx, two_lines: bool) -> Self {
        let m = &cx.m;
        let lh = line_h(m.small_px) as i32;
        let row_h = if two_lines {
            m.px(40.).max(2 * lh + m.px(4.))
        } else {
            m.px(29.).max(lh + m.px(8.))
        };
        CardLook {
            pad: m.px(8.),
            row_pad: m.px(10.),
            icon: m.px(15.),
            gap: m.px(10.),
            row_h,
            pitch: row_h + m.px(1.),
            lh,
            tight: (f32::from(m.small_px) * 1.2).ceil() as i32,
        }
    }

    fn head_h(&self, cx: &Cx, head: &CardHead) -> i32 {
        let m = &cx.m;
        let inner = match head {
            CardHead::Item(..) => 2 * self.tight + m.px(2.),
            CardHead::Caption(_) => self.tight,
        };
        // padding 4 / 8, the line, margin 4.
        m.px(4.) + inner + m.px(8.) + 1 + m.px(4.)
    }
}

/// Draws a card of `rows` with `focus` lit (`lit`: the keys act on it; else
/// the line a submenu opened from) and the first line `scroll` keeps in
/// view; its rect.
pub(super) fn draw_card(
    f: &mut Frame,
    cx: &Cx,
    place: &Place,
    head: &CardHead,
    rows: &[CardRow],
    scroll: &mut Scroll,
    lit: bool,
) -> Result<Rect, String> {
    let m = &cx.m;
    let t = &cx.theme;
    let two = rows.iter().any(|r| r.sub.is_some());
    let look = CardLook::new(cx, two);
    let label_st = |face, ink| style(face, m.small_px, ink);
    // The width: the mock-up's, or what the longest line needs.
    let chevron = m.px(14.);
    let want = rows
        .iter()
        .map(|r| {
            let mut w = f.measure(&r.label, label_st(Face::Semibold, t.text)) as i32;
            if let Some(sub) = &r.sub {
                w = w.max(f.measure(sub, style(Face::Mono, m.small_px, t.text)) as i32);
            }
            let end = if r.more || r.on {
                chevron + look.gap
            } else {
                0
            };
            w + look.icon + look.gap + end
        })
        .max()
        .unwrap_or(0)
        + 2 * (look.pad + look.row_pad);
    let most = m.w as i32 - 2 * m.px(12.);
    let w = m.px(place.width).max(want).min(most);
    let head_h = look.head_h(cx, head);
    let room = place.bottom - place.top;
    let fixed = 2 * look.pad + head_h;
    let gap = look.pitch - look.row_h;
    let shown = (((room - fixed + gap) / look.pitch).max(1) as usize).min(rows.len().max(1));
    let h = fixed + shown as i32 * look.pitch - gap;
    let x = (place.right - w).max(m.px(12.));
    let y = if place.align_bottom {
        (place.bottom - h).max(place.top)
    } else {
        place.top
    };
    let rect = Rect::new(x, y, w as u32, h as u32);
    // Opaque under the theme's glass: nothing of the panes shows through.
    f.fill(rect, m.r_card, t.background)?;
    f.panel(rect, m.r_card, glass(cx))?;
    // The head.
    let ix = x + look.pad + look.row_pad;
    let iw = w - 2 * (look.pad + look.row_pad);
    let mut hy = y + look.pad + m.px(4.);
    match head {
        CardHead::Item(name, sub) => {
            let nst = label_st(Face::Semibold, t.text);
            let name = fit(f, name, nst, iw);
            text(f, &name, nst, ix, hy, look.lh)?;
            hy += look.tight + m.px(2.);
            let sst = label_st(Face::Regular, t.muted);
            let sub = fit(f, sub, sst, iw);
            text(f, &sub, sst, ix, hy, look.lh)?;
            hy += look.tight;
        }
        CardHead::Caption(caption) => {
            let st = label_st(Face::Regular, t.muted);
            let caption = fit(f, caption, st, iw);
            text(f, &caption, st, ix, hy, look.lh)?;
            hy += look.tight;
        }
    }
    hy += m.px(8.);
    f.fill(
        Rect::new(x + look.pad, hy, (w - 2 * look.pad) as u32, 1),
        0.,
        t.border,
    )?;
    let mut ry = hy + 1 + m.px(4.);
    // The lines.
    let first = scroll.view(rows.len(), 1, shown);
    for (n, row) in rows.iter().enumerate().skip(first).take(shown) {
        let r = Rect::new(
            x + look.pad,
            ry,
            (w - 2 * look.pad) as u32,
            look.row_h as u32,
        );
        let focused = n == scroll.focus;
        let on_it = focused && lit;
        if on_it {
            f.fill(r, 8. * m.scale, t.highlight_bg)?;
        } else if focused {
            f.fill(r, 8. * m.scale, white(0x14))?;
        }
        let (ink, icon_ink, sub_ink) = if on_it {
            (
                t.highlight_text,
                t.highlight_text,
                Rgba {
                    a: 0xD0,
                    ..t.highlight_text
                },
            )
        } else if row.dim {
            (t.muted, dim(t.muted), t.muted)
        } else {
            (t.text, t.text_secondary, t.muted)
        };
        let mid = ry + look.row_h / 2;
        let mut lx = r.x() + look.row_pad;
        if let Some(icon) = row.icon {
            ui::icon(
                f,
                icon,
                ui::square(lx + look.icon / 2, mid, look.icon),
                icon_ink,
            )?;
        }
        lx += look.icon + look.gap;
        let mut end = r.right() - look.row_pad;
        if row.more || row.on {
            let c = chevron;
            let at = ui::square(end - c / 2, mid, c);
            if row.more {
                ui::icon(f, Icon::Svg(icons::CHEVRON_RIGHT), at, icon_ink)?;
            } else {
                f.icon(Glyph::Check, at, ink)?;
            }
            end -= c + look.gap;
        }
        let face = if on_it { Face::Semibold } else { Face::Regular };
        let st = label_st(face, ink);
        let room = end - lx;
        match &row.sub {
            Some(sub) => {
                let top = mid - (2 * look.lh) / 2;
                let label = fit(f, &row.label, st, room);
                text(f, &label, st, lx, top, look.lh)?;
                let sst = style(Face::Mono, m.small_px, sub_ink);
                let sub = fit(f, sub, sst, room);
                text(f, &sub, sst, lx, top + look.lh, look.lh)?;
            }
            None => {
                let label = fit(f, &row.label, st, room);
                text(f, &label, st, lx, mid - look.lh / 2, look.lh)?;
            }
        }
        ry += look.pitch;
    }
    Ok(rect)
}

/// The theme's muted ink, dimmer (a greyed line's icon).
fn dim(c: Rgba) -> Rgba {
    Rgba {
        a: (u16::from(c.a) * 7 / 10) as u8,
        ..c
    }
}

/// One line of text at (x, y), as wide as it is.
fn text(
    f: &mut Frame,
    s: &str,
    st: archr_ui::kit::Style,
    x: i32,
    y: i32,
    lh: i32,
) -> Result<(), String> {
    if s.is_empty() {
        return Ok(());
    }
    let w = f.measure(s, st);
    f.text(s, st, Rect::new(x, y, w + 1, lh as u32), Align::Left)
}

/// Where the cards may go: under the header, over the footer.
fn room(cx: &Cx) -> (i32, i32) {
    let m = &cx.m;
    (m.top_h + m.px(4.), m.h as i32 - m.foot_h - m.px(8.))
}

/// Text at the footer's left (a greyed line's reason) when it fits beside
/// the hints.
fn footer_note(f: &mut Frame, cx: &Cx, note: &str, hints_left: i32) -> Result<(), String> {
    let m = &cx.m;
    let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
    let lh = line_h(st.size) as i32;
    let w = f.measure(note, st) as i32;
    if m.pad + w + m.px(8.) > hints_left {
        return Ok(());
    }
    let y = m.h as i32 - m.foot_h / 2 - lh / 2;
    text(f, note, st, m.pad, y, lh)
}

// ---------------------------------------------------------------- S40c/d

/// One thing the menu can do (the mock-up's order).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Copy,
    Cut,
    Paste,
    Rename,
    Delete,
    NewFile,
    Mkdir,
    Perms,
    Props,
    Favorite,
}

const ACTIONS: [Action; 10] = [
    Action::Copy,
    Action::Cut,
    Action::Paste,
    Action::Rename,
    Action::Delete,
    Action::NewFile,
    Action::Mkdir,
    Action::Perms,
    Action::Props,
    Action::Favorite,
];

impl Action {
    fn icon(self) -> Icon {
        Icon::Svg(match self {
            Action::Copy => icons::COPY,
            Action::Cut => icons::SCISSORS,
            Action::Paste => icons::CLIPBOARD_PASTE,
            Action::Rename => icons::PENCIL,
            Action::Delete => icons::TRASH,
            Action::NewFile => icons::FILE_PLUS,
            Action::Mkdir => icons::FOLDER_PLUS,
            Action::Perms => icons::SHIELD,
            Action::Props => icons::INFO,
            Action::Favorite => icons::STAR,
        })
    }
}

/// NOVO ARQUIVO's lines: the template and its label.
const TEMPLATES: [(Template, &str); 5] = [
    (Template::Txt, "arquivos.new_txt"),
    (Template::Sh, "arquivos.new_sh"),
    (Template::Cfg, "arquivos.new_cfg"),
    (Template::Ini, "arquivos.new_ini"),
    (Template::M3u, "arquivos.new_m3u"),
];

/// What the menu shows, made when what it says changes.
struct Menu {
    head: (String, String),
    /// Each action's label and, greyed, its reason.
    lines: Vec<(String, Option<String>)>,
}

/// The menu's texts, NOVO ARQUIVO's lines and what they were made for.
type Cached = (MenuKey, Menu, Vec<(String, String)>);

/// What the menu's texts depend on.
#[derive(Clone, PartialEq, Eq)]
struct MenuKey {
    lang: String,
    pane: usize,
    gen: u64,
    marks: u64,
    focus: usize,
    clip: bool,
    state: u64,
    busy: bool,
    mounts: usize,
}

pub struct ActionsScreen {
    a: Rc<RefCell<Arquivos>>,
    under: PanesScreen,
    scroll: Scroll,
    /// NOVO ARQUIVO is open (S40d), its focus.
    sub: Option<Scroll>,
    /// The menu and NOVO ARQUIVO's lines, for the key they were made for.
    cache: Option<Cached>,
    /// (screen width, where the hints start).
    hints_left: Option<(u32, i32)>,
    dirty: bool,
}

impl ActionsScreen {
    /// The actions over the panes of `a`; `sub`: NOVO ARQUIVO open (S40d).
    pub fn on(a: Rc<RefCell<Arquivos>>, sub: bool) -> Self {
        let mut s = ActionsScreen {
            under: PanesScreen::on(Rc::clone(&a)),
            a,
            scroll: Scroll::default(),
            sub: None,
            cache: None,
            hints_left: None,
            dirty: true,
        };
        if sub {
            s.scroll.focus = ACTIONS
                .iter()
                .position(|x| *x == Action::NewFile)
                .unwrap_or(0);
            s.sub = Some(Scroll::default());
        }
        s
    }

    /// S40c or S40d as `screens::build` makes them.
    pub fn build(cx: &mut Cx, id: ScreenId) -> Self {
        Self::on(take_shared(cx, false), id == ScreenId::S40d)
    }

    /// The head: the item's name (or "3 itens"), its size and its folder.
    pub fn head(&self, cx: &Cx) -> (String, String) {
        menu_of(cx, &self.a.borrow()).head
    }

    /// Each action's label and, when greyed, why.
    pub fn lines(&self, cx: &Cx) -> Vec<(String, Option<String>)> {
        menu_of(cx, &self.a.borrow()).lines
    }

    /// NOVO ARQUIVO's lines: the name and its extension line.
    pub fn sub_lines(&self, cx: &Cx) -> Vec<(String, String)> {
        let a = self.a.borrow();
        sub_lines_of(cx, &a.caps(a.focus))
    }

    fn key(&self, cx: &Cx) -> MenuKey {
        let a = self.a.borrow();
        let p = &a.panes[a.focus];
        MenuKey {
            lang: cx.i18n.language().to_owned(),
            pane: a.focus,
            gen: p.gen,
            marks: p.marks_gen,
            focus: p.scroll.focus,
            clip: a.clip.is_some(),
            state: a.state_gen,
            busy: a.busy(),
            mounts: a.mounts.len(),
        }
    }

    /// Hands this Arquivos to the next screen.
    fn hand(&self, cx: &mut Cx) {
        cx.pending = Some(Open::Arquivos(Shared(Rc::clone(&self.a))));
    }

    /// Goes on to `id` (in place of the menu) with this Arquivos.
    fn replace(&self, cx: &mut Cx, id: ScreenId) -> Nav {
        self.hand(cx);
        Nav::Replace(id)
    }

    /// The targets' real paths.
    fn target_paths(&self) -> Vec<PathBuf> {
        let a = self.a.borrow();
        let p = &a.panes[a.focus];
        a.targets(a.focus)
            .into_iter()
            .map(|n| p.listing.entries[n].path.clone())
            .collect()
    }

    fn choose(&mut self, cx: &mut Cx) -> Nav {
        let at = self.scroll.focus.min(ACTIONS.len() - 1);
        let action = ACTIONS[at];
        if let Some(why) = self.lines(cx).swap_remove(at).1 {
            cx.say(why);
            return Nav::Stay;
        }
        match action {
            Action::Copy | Action::Cut => {
                let paths = self.target_paths();
                let cut = action == Action::Cut;
                let n = paths.len();
                {
                    let mut a = self.a.borrow_mut();
                    let pane = a.focus;
                    let from = a.panes[pane].dir.clone();
                    a.clip = Some(Clip { paths, cut, from });
                    let p = &mut a.panes[pane];
                    p.marked.clear();
                    p.recount();
                }
                let key = if cut {
                    "player.files.clip_cut"
                } else {
                    "player.files.clip_copy"
                };
                cx.say(cx.i18n.plural(key, n as f64, &[("count", &n.to_string())]));
                Nav::Pop
            }
            Action::Paste => {
                let started = {
                    let mut a = self.a.borrow_mut();
                    let Some(clip) = a.clip.clone() else {
                        return Nav::Stay;
                    };
                    let to = a.panes[a.focus].dir.clone();
                    let op = Op::Paste {
                        from: clip.paths,
                        to,
                        cut: clip.cut,
                        policy: Policy::Ask,
                    };
                    a.start_op(op, Work::Paste { cut: clip.cut }, None)
                };
                if !started {
                    cx.say(cx.t("arquivos.why_busy"));
                    return Nav::Stay;
                }
                // The progress (and its questions) once Task 15 builds it.
                if REGISTERED.contains(&ScreenId::S40e) {
                    self.replace(cx, ScreenId::S40e)
                } else {
                    Nav::Pop
                }
            }
            Action::Rename => {
                {
                    let mut a = self.a.borrow_mut();
                    let pane = a.focus;
                    let Some(&n) = a.targets(pane).first() else {
                        return Nav::Stay;
                    };
                    let e = &a.panes[pane].listing.entries[n];
                    let ext = if e.kind == Kind::Dir {
                        OsString::new()
                    } else {
                        e.path
                            .file_name()
                            .map_or_else(OsString::new, |n| split_os(n).1.to_owned())
                    };
                    let path = e.path.clone();
                    a.act.naming = Some(Naming::Rename { path, ext });
                }
                self.replace(cx, ScreenId::S40o)
            }
            Action::Mkdir => {
                self.a.borrow_mut().act.naming = Some(Naming::Mkdir);
                self.replace(cx, ScreenId::S40o)
            }
            Action::NewFile => {
                self.sub = Some(Scroll::default());
                Nav::Stay
            }
            Action::Delete | Action::Perms | Action::Props => {
                let paths = self.target_paths();
                {
                    let mut a = self.a.borrow_mut();
                    a.act.subject = paths;
                    a.act.perms = action == Action::Perms;
                }
                let id = if action == Action::Delete {
                    ScreenId::S40g
                } else {
                    ScreenId::S40i
                };
                self.replace(cx, id)
            }
            Action::Favorite => {
                let said = {
                    let mut a = self.a.borrow_mut();
                    let subjects = favorite_subjects(&a);
                    let all = subjects.iter().all(|s| a.state.favorites.contains(s));
                    let mut full = false;
                    for s in &subjects {
                        let is = a.state.favorites.contains(s);
                        if is == all {
                            full |= a.toggle_favorite(s).is_none();
                        }
                    }
                    if full {
                        cx.i18n.format(
                            "arquivos.favorites_full",
                            &[("count", &MAX_FAVORITES.to_string())],
                        )
                    } else if all {
                        cx.t("arquivos.favorite_removed")
                    } else {
                        cx.t("arquivos.favorite_added")
                    }
                };
                cx.say(said);
                Nav::Pop
            }
        }
    }

    /// A on a NOVO ARQUIVO line: its name is asked for.
    fn new_file(&mut self, cx: &mut Cx, n: usize) -> Nav {
        let (template, _) = TEMPLATES[n.min(TEMPLATES.len() - 1)];
        self.a.borrow_mut().ask_new_file(template);
        self.replace(cx, ScreenId::S40o)
    }
}

/// What Adicionar/Remover dos favoritos works on (console paths): the
/// targets, else the pane's folder.
fn favorite_subjects(a: &Arquivos) -> Vec<PathBuf> {
    let p = &a.panes[a.focus];
    let mut out: Vec<PathBuf> = a
        .targets(a.focus)
        .into_iter()
        .map(|n| a.console(&p.listing.entries[n].path))
        .collect();
    if out.is_empty() {
        out.push(a.console(&p.dir));
    }
    out
}

/// The menu's head and lines for the state now.
fn menu_of(cx: &Cx, a: &Arquivos) -> Menu {
    let pane = a.focus;
    let p = &a.panes[pane];
    let targets = a.targets(pane);
    let folder = p.parts.join("/");
    let head = match targets.as_slice() {
        [] => (
            p.parts.last().cloned().unwrap_or_else(|| "/".to_owned()),
            folder.clone(),
        ),
        [n] => {
            let e = &p.listing.entries[*n];
            let sub = match p.size_of(*n) {
                Some(b) => format!("{} · {folder}", size_text(cx, b)),
                None => folder.clone(),
            };
            (e.name.clone(), sub)
        }
        many => (
            cx.i18n.plural(
                "arquivos.items",
                many.len() as f64,
                &[("count", &many.len().to_string())],
            ),
            format!("{} · {folder}", size_text(cx, p.marked_bytes())),
        ),
    };
    let lock = p.lock || p.failed;
    let nothing = targets.is_empty();
    let caps = a.caps(pane);
    let why = |k: &str| Some(cx.t(k));
    let all_favorites = {
        let s = favorite_subjects(a);
        s.iter().all(|s| a.state.favorites.contains(s))
    };
    let lines = ACTIONS
        .iter()
        .map(|&action| {
            let reason = match action {
                _ if nothing
                    && !matches!(
                        action,
                        Action::Paste | Action::NewFile | Action::Mkdir | Action::Favorite
                    ) =>
                {
                    why("arquivos.why_nothing")
                }
                Action::Copy | Action::Props | Action::Favorite => None,
                Action::Paste if a.clip.is_none() => why("arquivos.why_no_clip"),
                Action::Rename if targets.len() > 1 => why("arquivos.why_one"),
                Action::Perms if !caps.perms => why("arquivos.err_unsupported"),
                // Read anywhere, changed only where the folder can be.
                Action::Perms if lock => why("arquivos.why_locked"),
                Action::Perms => None,
                _ if lock => why("arquivos.why_locked"),
                Action::Paste if a.busy() => why("arquivos.why_busy"),
                _ => None,
            };
            let label = cx.t(match action {
                Action::Copy => "arquivos.act_copy",
                Action::Cut => "arquivos.act_cut",
                Action::Paste => "arquivos.act_paste",
                Action::Rename => "arquivos.act_rename",
                Action::Delete => "arquivos.act_delete",
                Action::NewFile => "arquivos.act_new_file",
                Action::Mkdir => "arquivos.act_mkdir",
                Action::Perms => "arquivos.act_perms",
                Action::Props => "arquivos.act_props",
                Action::Favorite if all_favorites => "arquivos.act_fav_remove",
                Action::Favorite => "arquivos.act_fav_add",
            });
            (label, reason)
        })
        .collect();
    Menu { head, lines }
}

/// NOVO ARQUIVO's lines on a file system with `caps`.
fn sub_lines_of(cx: &Cx, caps: &Caps) -> Vec<(String, String)> {
    TEMPLATES
        .iter()
        .map(|&(template, key)| {
            let ext = template_ext(template);
            let sub = if template == Template::Sh {
                let k = if caps.exec_bit {
                    "arquivos.new_sh_sub"
                } else {
                    "arquivos.new_sh_sub_no_exec"
                };
                format!("{ext} · {}", cx.t(k))
            } else {
                ext.to_owned()
            };
            (cx.t(key), sub)
        })
        .collect()
}

impl Screen for ActionsScreen {
    fn id(&self) -> ScreenId {
        if self.sub.is_some() {
            ScreenId::S40d
        } else {
            ScreenId::S40c
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if let Some(sub) = &mut self.sub {
            match b {
                Button::Up => {
                    sub.step(TEMPLATES.len(), -1);
                }
                Button::Down => {
                    sub.step(TEMPLATES.len(), 1);
                }
                Button::B | Button::Left => self.sub = None,
                Button::A | Button::Right => {
                    let n = sub.focus;
                    return self.new_file(cx, n);
                }
                _ => {}
            }
            return Nav::Stay;
        }
        match b {
            Button::Up => {
                self.scroll.step(ACTIONS.len(), -1);
            }
            Button::Down => {
                self.scroll.step(ACTIONS.len(), 1);
            }
            Button::Right if ACTIONS[self.scroll.focus] == Action::NewFile => {
                return self.choose(cx)
            }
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
        let key = self.key(cx);
        if self.cache.as_ref().map(|(k, ..)| k) != Some(&key) {
            let (menu, subs) = {
                let a = self.a.borrow();
                (menu_of(cx, &a), sub_lines_of(cx, &a.caps(a.focus)))
            };
            self.cache = Some((key, menu, subs));
        }
        let Some((_, menu, subs)) = &self.cache else {
            return Ok(());
        };
        let rows: Vec<CardRow> = ACTIONS
            .iter()
            .zip(&menu.lines)
            .map(|(&action, (label, why))| {
                let mut row = CardRow::new(Some(action.icon()), label.clone());
                row.dim = why.is_some();
                row.more = action == Action::NewFile;
                row
            })
            .collect();
        let (top, bottom) = room(cx);
        let place = Place {
            right: m.w as i32 - m.px(16.),
            top,
            bottom,
            align_bottom: false,
            width: 272.,
        };
        let head = CardHead::Item(&menu.head.0, &menu.head.1);
        let rect = draw_card(
            f,
            cx,
            &place,
            &head,
            &rows,
            &mut self.scroll,
            self.sub.is_none(),
        )?;
        if let Some(sub) = &mut self.sub {
            let rows: Vec<CardRow> = subs
                .iter()
                .map(|(label, line)| {
                    let mut row = CardRow::new(Some(Icon::Svg(icons::FILE_TEXT)), label.clone());
                    row.sub = Some(line.clone());
                    row
                })
                .collect();
            let caption = cx.t("arquivos.new_head");
            let place = Place {
                right: rect.x() - m.px(8.),
                top,
                bottom: rect.bottom(),
                align_bottom: true,
                width: 264.,
            };
            draw_card(
                f,
                cx,
                &place,
                &CardHead::Caption(&caption),
                &rows,
                sub,
                true,
            )?;
        }
        chrome::footer_with(f, cx, HINTS, false)?;
        let hints_left = match self.hints_left {
            Some((w, left)) if w == m.w => left,
            _ => {
                let left = chrome::hints_left(f, cx, HINTS);
                self.hints_left = Some((m.w, left));
                left
            }
        };
        if self.sub.is_none() {
            if let Some((_, Some(why))) = menu.lines.get(self.scroll.focus) {
                footer_note(f, cx, why, hints_left)?;
            }
        }
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS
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
        let a = self.a.borrow();
        (a.loading() || a.busy()).then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        let mut a = self.a.borrow_mut();
        if a.leaving() {
            return Nav::Pop;
        }
        let was = a.loading();
        a.tick();
        if was || !a.events().is_empty() {
            self.dirty = true;
        }
        Nav::Stay
    }
}

// ---------------------------------------------------------------- S40o

pub struct NameScreen {
    a: Rc<RefCell<Arquivos>>,
    under: PanesScreen,
    kb: Keyboard,
    naming: Naming,
    pane: usize,
    title: String,
    /// What the field started with: typed back unchanged, nothing is done
    /// (a name that is not UTF-8 shows lossy and must not be renamed so).
    start: String,
    /// The extension as shown (lossy).
    ext_shown: String,
    /// The new file's stem is selected: the first key typed replaces it.
    fresh: bool,
    /// The operation started: its end is waited for.
    waiting: bool,
    dirty: bool,
}

impl NameScreen {
    /// The keyboard for the name the actions asked for (a new folder when
    /// none was), over the panes of `a`.
    pub fn open(cx: &Cx, a: Rc<RefCell<Arquivos>>) -> Self {
        let (naming, pane) = {
            let a = a.borrow();
            (a.act.naming.clone().unwrap_or(Naming::Mkdir), a.focus)
        };
        let (start, fresh, title) = match &naming {
            Naming::Rename { path, ext } => {
                let name = path.file_name().unwrap_or_default();
                let stem = if ext.is_empty() {
                    name
                } else {
                    split_os(name).0
                };
                (
                    stem.to_string_lossy().into_owned(),
                    false,
                    "arquivos.act_rename",
                )
            }
            Naming::Mkdir => (String::new(), false, "arquivos.act_mkdir"),
            // `novo.<ext>`, the stem selected.
            Naming::NewFile { .. } => (cx.t("arquivos.new_stem"), true, "arquivos.act_new_file"),
        };
        let ext_shown = match &naming {
            Naming::Rename { ext, .. } => ext.to_string_lossy().into_owned(),
            Naming::Mkdir => String::new(),
            Naming::NewFile { ext, .. } => (*ext).to_owned(),
        };
        NameScreen {
            under: PanesScreen::on(Rc::clone(&a)),
            a,
            kb: Keyboard::new(Mode::FileName, start.clone()),
            naming,
            pane,
            title: cx.t(title),
            start,
            ext_shown,
            fresh,
            waiting: false,
            dirty: true,
        }
    }

    /// S40o as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        let a = take_shared(cx, false);
        Self::open(cx, a)
    }

    /// What is typed (a rename's stem, a new file's "novo").
    pub fn text(&self) -> &str {
        self.kb.text()
    }

    pub fn keyboard(&self) -> &Keyboard {
        &self.kb
    }

    /// The new file's stem is selected: the next letter typed replaces it.
    pub fn selected(&self) -> bool {
        self.fresh
    }

    /// The extension kept, as text; None when it is not UTF-8 (a new
    /// name cannot carry it).
    fn ext(&self) -> Option<&str> {
        match &self.naming {
            Naming::Rename { ext, .. } => ext.to_str(),
            Naming::Mkdir => Some(""),
            Naming::NewFile { ext, .. } => Some(ext),
        }
    }

    fn work(&self) -> Work {
        match self.naming {
            Naming::Rename { .. } => Work::Rename,
            Naming::Mkdir => Work::Mkdir,
            Naming::NewFile { .. } => Work::NewFile,
        }
    }

    /// The name typed (`text`, the extension kept added): checked for the
    /// pane's file system, then the operation is started and its end
    /// waited for. A name refused is said and the keyboard stays.
    pub fn submit(&mut self, cx: &mut Cx, text: &str) -> Nav {
        let typed = text.trim();
        if typed.is_empty() || self.waiting {
            return Nav::Stay;
        }
        if matches!(self.naming, Naming::Rename { .. }) && typed == self.start.trim() {
            // Unchanged: nothing to do (the name on disk keeps its bytes).
            self.a.borrow_mut().act.naming = None;
            return Nav::Pop;
        }
        let name = format!("{typed}{}", self.ext_shown);
        let mut a = self.a.borrow_mut();
        let pane = self.pane;
        let dir = a.panes[pane].dir.clone();
        let caps = a.caps(pane);
        // U+FFFD stands for bytes that are not UTF-8: never a name to make.
        if typed.contains('\u{FFFD}')
            || self.ext().is_none()
            || !files::valid_name_for(std::ffi::OsStr::new(&name), &caps)
        {
            drop(a);
            cx.say(cx.i18n.format("arquivos.err_name_here", &[("name", &name)]));
            return Nav::Stay;
        }
        if !files::valid_name_in(&a.console(&dir), &name) {
            drop(a);
            cx.say(cx.t("player.files.err_name"));
            return Nav::Stay;
        }
        let renamed = match &self.naming {
            Naming::Rename { path, .. } => Some(path.clone()),
            _ => None,
        };
        let taken = a.panes[pane].listing.entries.iter().any(|e| {
            Some(&e.path) != renamed.as_ref()
                && (e.name == name
                    || (caps.case_insensitive && e.name.to_lowercase() == name.to_lowercase()))
        });
        if taken {
            drop(a);
            cx.say(cx.t("arquivos.err_exists"));
            return Nav::Stay;
        }
        let target = dir.join(&name);
        let op = match &self.naming {
            Naming::Rename { path, .. } => Op::Rename {
                from: path.clone(),
                name,
            },
            Naming::Mkdir => Op::Mkdir(target.clone()),
            Naming::NewFile { template, .. } => Op::NewFile {
                dir,
                name: OsString::from(name),
                template: *template,
            },
        };
        if !a.start_op(op, self.work(), Some((pane, target))) {
            drop(a);
            cx.say(cx.t("arquivos.why_busy"));
            return Nav::Stay;
        }
        self.waiting = true;
        Nav::Stay
    }

    /// Empties the field (a selected stem typed over or erased).
    fn clear(&mut self) {
        while !self.kb.text().is_empty() {
            self.kb.handle(Button::Y);
        }
    }
}

impl Screen for NameScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40o
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.waiting {
            return Nav::Stay;
        }
        let typed = match b {
            Button::B => {
                self.a.borrow_mut().act.naming = None;
                return Nav::Pop;
            }
            Button::X | Button::Y => {
                if std::mem::take(&mut self.fresh) {
                    self.clear();
                } else {
                    self.kb.handle(Button::Y);
                }
                return Nav::Stay;
            }
            // SELECT does nothing.
            Button::Select => return Nav::Stay,
            Button::A => {
                let (r, c) = self.kb.selected();
                let typing = matches!(
                    self.kb.rows().get(r).and_then(|row| row.get(c)),
                    Some(Key::Char(_) | Key::Space)
                );
                if typing && std::mem::take(&mut self.fresh) {
                    self.clear();
                }
                self.kb.handle(b)
            }
            b => self.kb.handle(b),
        };
        match typed {
            Some(text) => self.submit(cx, &text),
            None => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.under.draw_under(f, cx)?;
        crate::screens::files::draw_sheet_sel(
            f,
            cx,
            &self.kb,
            &self.title,
            Some(&self.ext_shown),
            self.fresh,
        )?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        crate::screens::files::NAME_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.waiting || self.a.borrow().loading()
    }

    fn wake_at(&self) -> Option<Instant> {
        (self.waiting || self.a.borrow().loading()).then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let work = self.work();
        let done = {
            let mut a = self.a.borrow_mut();
            if a.leaving() {
                return Nav::Pop;
            }
            a.tick();
            if self.waiting {
                a.take_finished_if(|f| f.work == work)
            } else {
                None
            }
        };
        let Some(done) = done else {
            return Nav::Stay;
        };
        self.waiting = false;
        self.dirty = true;
        match &done.outcome {
            Outcome::Done { .. } if work == Work::NewFile => {
                {
                    let mut a = self.a.borrow_mut();
                    a.act.naming = None;
                    a.act.editing = done.path.clone();
                }
                cx.pending = Some(Open::Arquivos(Shared(Rc::clone(&self.a))));
                Nav::Replace(ScreenId::S40h)
            }
            // The name is there already: another one is asked for.
            Outcome::Failed(OpError::NameInvalid) => {
                cx.say(cx.t("arquivos.err_exists"));
                Nav::Stay
            }
            _ => {
                self.a.borrow_mut().act.naming = None;
                cx.say(finished_text(cx, &done));
                Nav::Pop
            }
        }
    }
}

// ---------------------------------------------------------------- S40l

/// A line of Exibir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Sort(Sort),
    Hidden,
    SelectAll,
    Invert,
    Places,
    Trash,
}

const VIEWS: [View; 9] = [
    View::Sort(Sort::Name),
    View::Sort(Sort::Size),
    View::Sort(Sort::Date),
    View::Sort(Sort::Kind),
    View::Hidden,
    View::SelectAll,
    View::Invert,
    View::Places,
    View::Trash,
];

pub struct ViewScreen {
    a: Rc<RefCell<Arquivos>>,
    under: PanesScreen,
    scroll: Scroll,
    dirty: bool,
}

impl ViewScreen {
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        ViewScreen {
            under: PanesScreen::on(Rc::clone(&a)),
            a,
            scroll: Scroll::default(),
            dirty: true,
        }
    }

    /// S40l as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    /// The lines' labels ("Nome ↑": the sort and its direction).
    pub fn lines(&self, cx: &Cx) -> Vec<String> {
        let a = self.a.borrow();
        VIEWS
            .iter()
            .map(|&v| {
                let key = match v {
                    View::Sort(Sort::Name) => "arquivos.sort_name",
                    View::Sort(Sort::Size) => "arquivos.sort_size",
                    View::Sort(Sort::Date) => "arquivos.sort_date",
                    View::Sort(Sort::Kind) => "arquivos.sort_kind",
                    View::Hidden => "arquivos.view_hidden",
                    View::SelectAll => "arquivos.view_select_all",
                    View::Invert => "arquivos.view_invert",
                    View::Places => "arquivos.places_title",
                    View::Trash => "arquivos.place_trash",
                };
                let label = cx.t(key);
                match v {
                    View::Sort(s) if s == a.state.sort => {
                        let arrow = if a.state.descending { "↓" } else { "↑" };
                        format!("{label} {arrow}")
                    }
                    _ => label,
                }
            })
            .collect()
    }

    fn hand(&self, cx: &mut Cx) {
        cx.pending = Some(Open::Arquivos(Shared(Rc::clone(&self.a))));
    }

    fn choose(&mut self, cx: &mut Cx) -> Nav {
        let view = VIEWS[self.scroll.focus.min(VIEWS.len() - 1)];
        match view {
            View::Sort(s) => {
                self.a.borrow_mut().sort_by(s);
                Nav::Stay
            }
            View::Hidden => {
                self.a.borrow_mut().toggle_hidden();
                Nav::Stay
            }
            View::SelectAll => {
                let truncated = {
                    let mut a = self.a.borrow_mut();
                    let pane = a.focus;
                    a.select_all(pane)
                };
                if truncated {
                    cx.say(cx.i18n.format(
                        "arquivos.select_all_truncated",
                        &[("count", &files::MAX_ENTRIES.to_string())],
                    ));
                }
                Nav::Pop
            }
            View::Invert => {
                let mut a = self.a.borrow_mut();
                let pane = a.focus;
                a.invert_marks(pane);
                Nav::Pop
            }
            View::Places => {
                self.hand(cx);
                Nav::Replace(ScreenId::S40b)
            }
            View::Trash => {
                self.hand(cx);
                Nav::Replace(ScreenId::S40j)
            }
        }
    }
}

impl Screen for ViewScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40l
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::Up => {
                self.scroll.step(VIEWS.len(), -1);
            }
            Button::Down => {
                self.scroll.step(VIEWS.len(), 1);
            }
            Button::A => return self.choose(cx),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.under.draw_under(f, cx)?;
        let m = &cx.m;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., cx.theme.scrim)?;
        let labels = self.lines(cx);
        let (sort, hidden, folder) = {
            let a = self.a.borrow();
            (
                a.state.sort,
                a.state.hidden,
                a.panes[a.focus].parts.join("/"),
            )
        };
        let rows: Vec<CardRow> = VIEWS
            .iter()
            .zip(labels)
            .map(|(&v, label)| {
                let icon = match v {
                    View::Sort(s) if s == sort => Some(Icon::Glyph(Glyph::Check)),
                    View::Sort(_) => None,
                    View::Hidden if hidden => Some(Icon::Glyph(Glyph::Eye)),
                    View::Hidden => Some(Icon::Glyph(Glyph::EyeOff)),
                    View::SelectAll => Some(Icon::Glyph(Glyph::CircleCheck)),
                    View::Invert => Some(Icon::Glyph(Glyph::ArrowUpDown)),
                    View::Places => Some(Icon::Glyph(Glyph::FolderOpen)),
                    View::Trash => Some(Icon::Svg(icons::TRASH)),
                };
                let mut row = CardRow::new(icon, label);
                row.on = v == View::Hidden && hidden;
                row
            })
            .collect();
        let (top, bottom) = room(cx);
        let title = cx.t("arquivos.view_title");
        let place = Place {
            right: m.w as i32 - m.px(16.),
            top,
            bottom,
            align_bottom: false,
            width: 272.,
        };
        draw_card(
            f,
            cx,
            &place,
            &CardHead::Item(&title, &folder),
            &rows,
            &mut self.scroll,
            true,
        )?;
        chrome::footer_with(f, cx, HINTS, false)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS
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
        self.a
            .borrow()
            .loading()
            .then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        let mut a = self.a.borrow_mut();
        if a.leaving() {
            return Nav::Pop;
        }
        let was = a.loading();
        a.tick();
        if was {
            self.dirty = true;
        }
        Nav::Stay
    }
}
