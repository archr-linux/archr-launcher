//! S40g, the delete question (`docs/arquivos/maquetes/Arquivos-apagar.dc.html`),
//! S40j, the trash (`Arquivos-lixeira.dc.html`), and the trash's automatic
//! purge.
//!
//! S40g replaces the actions when Apagar… is chosen: "Apagar N itens?", the
//! total size and the folder, up to three names, then Mover para a lixeira
//! ("Dá para restaurar depois"), Apagar definitivamente ("Não dá para
//! desfazer") and Cancelar, which has the focus at first. Mover para a
//! lixeira is greyed with "Sem lixeira neste local" when one of the items has
//! no trash ([`trash::trash_for`], looked at on a worker). The operation runs
//! as an engine job; the panes say how it went.
//!
//! S40j lists every trash (ITEM · ORIGEM | APAGADO) and their total; A
//! restores the focused or marked items (a name that exists is asked in
//! S40f), X marks, Y asks "Esvaziar a lixeira?" in S40g's dialog (Cancelar
//! focused) and B goes back. It opens from Exibir (S40l) and from Locais'
//! "Lixeira" row.
//!
//! The purge (owner's ruling): when Arquivos opens, the items deleted more
//! than [`trash::AUTO_EMPTY_DAYS`] days ago go, at most once a day (the day
//! is kept in [`PURGE_STAMP`]), on a worker, never while a paste or move
//! runs (a paste that starts stops it unstamped: the next open tries again).
//!
//! Nothing here touches the disk: the checks, the listing and the purge run
//! on Arquivos' workers, the operations as engine jobs. The screens draw the
//! panes beneath them (S40g) without holding a borrow of the shared state.
use super::actions::Work;
use super::panes::{fit, take_shared, PanesScreen};
use super::transfer::{card, head, inset, place, text_at, text_right, tpx, Counts};
use super::{size_text, Arquivos, Done, Shared};
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::files::mounts::Mount;
use crate::files::ops::{Op, Policy};
use crate::files::trash::{self, TrashItem};
use crate::files::{self, Kind};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::files::tile;
use crate::screens::ui::{self, Icon, Scroll};
use crate::screens::{icons, Open};
use archr_ui::kit::{Align, Face, Glyph, Rgba, Style};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The day the purge last ran (`YYYY-MM-DD`).
pub const PURGE_STAMP: &str = "/storage/.config/arquivos/trash-purge";
/// The purge runs only where this folder is (the console, a test's tree):
/// never on a PC's own trash folders.
const CONFIG_DIR: &str = "/storage/.config";

/// S40g's footer.
const DELETE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_choose"),
    (Hint::B, "arquivos.hint_cancel"),
];
/// S40j's footer.
const TRASH_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_restore"),
    (Hint::X, "arquivos.hint_select"),
    (Hint::Y, "arquivos.hint_empty"),
    (Hint::B, "arquivos.hint_back"),
];

/// How often the screens look for a worker's or a job's end.
const POLL_EVERY: Duration = Duration::from_millis(60);

/// At most this many names in S40g.
const NAMES: usize = 3;

// ---------------------------------------------------------------- state

/// What a trash worker brings back.
pub(crate) enum Found {
    /// S40g: every item of `subject` has a trash (or not).
    Checked { subject: Vec<PathBuf>, trash: bool },
    /// S40j: every trash's items, newest first.
    Listed(Vec<TrashItem>),
    /// The purge ended (or was not due).
    Purged,
}

/// The trash's part of the shared state.
#[derive(Default)]
pub(crate) struct Del {
    checking: Option<u64>,
    /// The subject looked at, and whether every item has a trash.
    checked: Option<(Vec<PathBuf>, bool)>,
    listing: Option<u64>,
    list_cancel: Arc<AtomicBool>,
    /// S40j's items (none before the first listing).
    items: Option<Vec<TrashItem>>,
    /// Moves when `items` does.
    items_gen: u64,
    /// The mock-up's items (captures only): never listed.
    posed: bool,
    purging: Option<(u64, Arc<AtomicBool>)>,
}

/// `ms` with their roots under `prefix` (a test's or the mock-ups' tree).
pub(crate) fn real_mounts(prefix: &Option<PathBuf>, ms: Vec<Mount>) -> Vec<Mount> {
    match prefix {
        None => ms,
        Some(root) => ms
            .into_iter()
            .map(|m| Mount {
                root: root.join(m.root.strip_prefix("/").unwrap_or(&m.root)),
                ..m
            })
            .collect(),
    }
}

/// `YYYY-MM-DD`, local.
fn day_of(t: SystemTime) -> String {
    let mut d = trash::format_date(t);
    d.truncate(10);
    d
}

impl Arquivos {
    /// S40g opens on `paths` (real paths): the mock-up's capture.
    pub fn ask_delete(&mut self, paths: Vec<PathBuf>) {
        self.act.subject = paths;
    }

    /// Looks, on a worker, whether every item of the subject has a trash.
    pub fn check_trash(&mut self) {
        let subject = self.act.subject.clone();
        let source = Arc::clone(&self.mount_source);
        let prefix = self.prefix.clone();
        self.seq += 1;
        let key = self.seq;
        let queued = self.jobs.spawn(key, move || {
            let ms = real_mounts(&prefix, source());
            let trash =
                !subject.is_empty() && subject.iter().all(|p| trash::trash_for(p, &ms).is_some());
            Done::Trash(Found::Checked { subject, trash })
        });
        self.del.checking = queued.then_some(key);
    }

    /// Every item of the subject has a trash (None: not known yet).
    pub fn trash_ok(&self) -> Option<bool> {
        match &self.del.checked {
            Some((s, ok)) if *s == self.act.subject => Some(*ok),
            _ => None,
        }
    }

    /// Lists every trash on a worker (the one in flight is dropped).
    pub fn list_trash(&mut self) {
        if self.del.posed {
            return;
        }
        self.del.list_cancel.store(true, Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.del.list_cancel = Arc::clone(&cancel);
        let source = Arc::clone(&self.mount_source);
        let prefix = self.prefix.clone();
        self.seq += 1;
        let key = self.seq;
        let queued = self.jobs.spawn(key, move || {
            let ms = real_mounts(&prefix, source());
            Done::Trash(Found::Listed(trash::list(&ms, &cancel)))
        });
        self.del.listing = queued.then_some(key);
    }

    /// The trash is being listed.
    pub fn listing_trash(&self) -> bool {
        self.del.listing.is_some()
    }

    /// S40j's items, newest first (None before the first listing).
    pub fn trash_items(&self) -> Option<&[TrashItem]> {
        self.del.items.as_deref()
    }

    /// The mock-up's items in place of a listing (captures only).
    pub fn pose_trash(&mut self, items: Vec<TrashItem>) {
        self.del.posed = true;
        self.del.items = Some(items);
        self.del.items_gen += 1;
    }

    /// Starts the purge of the items older than [`trash::AUTO_EMPTY_DAYS`]
    /// days when it is due today; false (nothing started) while a paste or
    /// a move runs, or one purge already does.
    pub fn auto_purge(&mut self) -> bool {
        if self.transfer_running() || self.del.purging.is_some() {
            return false;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let source = Arc::clone(&self.mount_source);
        let prefix = self.prefix.clone();
        let stamp = self.real(Path::new(PURGE_STAMP));
        let config = self.real(Path::new(CONFIG_DIR));
        self.seq += 1;
        let key = self.seq;
        let queued = self.jobs.spawn(key, move || {
            let now = SystemTime::now();
            let today = day_of(now);
            if !config.is_dir() || !trash::purge_due(&stamp, &today) {
                return Done::Trash(Found::Purged);
            }
            let ms = real_mounts(&prefix, source());
            let age = Duration::from_secs(trash::AUTO_EMPTY_DAYS * 86_400);
            let removed = trash::purge_older_than(&ms, age, now, &stop);
            // Stopped by a paste: not stamped, the next open tries again.
            if !stop.load(Relaxed) {
                if let Err(e) = trash::mark_purged(&stamp, &today) {
                    log::warn!("Arquivos: {}: {e}", stamp.display());
                }
            }
            if removed > 0 {
                log::info!("Arquivos: {removed} old items left the trash");
            }
            Done::Trash(Found::Purged)
        });
        if queued {
            self.del.purging = Some((key, cancel));
        }
        queued
    }

    /// The purge runs.
    pub fn purging(&self) -> bool {
        self.del.purging.is_some()
    }

    /// From [`Arquivos::tick`]: a paste or move started while the purge
    /// runs stops it.
    pub(super) fn guard_purge(&mut self) {
        if let Some((_, stop)) = &self.del.purging {
            if self.transfer_running() {
                stop.store(true, Relaxed);
            }
        }
    }

    /// Stops the running operation (whatever it is).
    pub fn cancel_running(&self) {
        if let Some((job, _)) = self.running_job() {
            job.cancel();
        }
    }

    /// From [`Arquivos::tick`]: what a trash worker found.
    pub(super) fn trash_done(&mut self, key: u64, found: Found) {
        match found {
            Found::Checked { subject, trash } => {
                if self.del.checking == Some(key) {
                    self.del.checking = None;
                    self.del.checked = Some((subject, trash));
                }
            }
            Found::Listed(items) => {
                if self.del.listing == Some(key) && !self.del.posed {
                    self.del.listing = None;
                    self.del.items = Some(items);
                    self.del.items_gen += 1;
                }
            }
            Found::Purged => {
                if self.del.purging.as_ref().is_some_and(|(k, _)| *k == key) {
                    self.del.purging = None;
                    // Locais' next look sees what is left.
                    self.trash_due = true;
                }
            }
        }
    }
}

/// The plural key that says how a trash operation went (None: not one).
pub(super) fn done_key(work: Work) -> Option<&'static str> {
    match work {
        Work::Trash => Some("arquivos.done_trash"),
        Work::Delete => Some("arquivos.done_delete"),
        Work::Restore => Some("arquivos.done_restore"),
        Work::EmptyTrash => Some("arquivos.done_empty"),
        _ => None,
    }
}

/// "3 itens movidos para a lixeira", "1 item restaurado · 1 pulado",
/// "Lixeira esvaziada".
pub(super) fn done_text(cx: &Cx, key: &str, work: Work, items: u32, c: Counts) -> String {
    if work == Work::EmptyTrash {
        return cx.t(key);
    }
    let main = cx
        .i18n
        .plural(key, f64::from(items), &[("count", &items.to_string())]);
    if c.skipped == 0 {
        return main;
    }
    let skipped = cx.i18n.plural(
        "arquivos.paste_skipped",
        f64::from(c.skipped),
        &[("count", &c.skipped.to_string())],
    );
    format!("{main} · {skipped}")
}

/// A line's icon, as the panes draw it (games under the ROM folders get
/// the game pad).
fn kind_icon(cx: &Cx, kind: Kind, roms: bool) -> Icon {
    match kind {
        Kind::Other if roms => Icon::Svg(icons::GAMEPAD_2),
        Kind::Dir => Icon::Glyph(Glyph::Folder),
        kind => tile(cx, kind).0,
    }
}

/// A button of the dialogs: its label, the line under it, how it looks.
pub(super) struct Choice {
    pub(super) icon: Option<Icon>,
    pub(super) label: String,
    pub(super) sub: String,
    pub(super) danger: bool,
    pub(super) dim: bool,
}

/// The sizes of a dialog's buttons at this screen: one line, two lines.
fn button_hs(cx: &Cx) -> (i32, i32) {
    let m = &cx.m;
    let lh = line_h(m.small_px) as i32;
    (
        m.px(38.).max(lh + m.px(12.)),
        m.px(46.).max(2 * lh + m.px(8.)),
    )
}

pub(super) fn choices_h(cx: &Cx, choices: &[Choice]) -> i32 {
    let (one, two) = button_hs(cx);
    let gap = cx.m.px(6.);
    choices
        .iter()
        .map(|c| if c.sub.is_empty() { one } else { two })
        .sum::<i32>()
        + gap * (choices.len() as i32 - 1).max(0)
}

/// The dialog's buttons from `y`, `focus` lit.
pub(super) fn draw_choices(
    f: &mut Frame,
    cx: &Cx,
    choices: &[Choice],
    focus: usize,
    (x, mut y, w): (i32, i32, i32),
) -> Result<(), String> {
    let m = &cx.m;
    let t = &cx.theme;
    let small = m.small_px;
    let lh = line_h(small) as i32;
    let (one, two) = button_hs(cx);
    let ic = m.px(17.);
    for (n, c) in choices.iter().enumerate() {
        let bh = if c.sub.is_empty() { one } else { two };
        let br = Rect::new(x, y, w as u32, bh as u32);
        let radius = 10. * m.scale;
        let on = n == focus;
        let (ink, sub_ink) = if on {
            f.fill(br, radius, t.highlight_bg)?;
            (
                t.highlight_text,
                Rgba {
                    a: 0xD0,
                    ..t.highlight_text
                },
            )
        } else {
            f.panel(br, radius, (Rgba { a: 0, ..t.border }, t.border, None))?;
            let ink = if c.dim {
                t.muted
            } else if c.danger {
                t.danger
            } else {
                t.text
            };
            (ink, t.text_secondary)
        };
        let mut lx = x + m.px(12.);
        if let Some(icon) = c.icon {
            ui::icon(f, icon, ui::square(lx + ic / 2, y + bh / 2, ic), ink)?;
            lx += ic + m.px(12.);
        }
        let room = x + w - m.px(12.) - lx;
        let st = style(Face::Semibold, small, ink);
        let label = fit(f, &c.label, st, room);
        if c.sub.is_empty() {
            text_at(f, &label, st, lx, y + (bh - lh) / 2, lh)?;
        } else {
            let top = y + (bh - 2 * lh) / 2;
            text_at(f, &label, st, lx, top, lh)?;
            let sst = style(Face::Regular, small, sub_ink);
            let sub = fit(f, &c.sub, sst, room);
            text_at(f, &sub, sst, lx, top + lh, lh)?;
        }
        y += bh + m.px(6.);
    }
    Ok(())
}

/// S40g's dialog (and the trash's "Esvaziar a lixeira?", the editor's
/// questions): the head with `icon` in `tint`, the names box when there are
/// names, the buttons.
pub(super) fn draw_question(
    f: &mut Frame,
    cx: &Cx,
    (icon, tint): (Icon, Rgba),
    (title, sub): (&str, &str),
    names: &[(Icon, String)],
    choices: &[Choice],
    focus: usize,
) -> Result<(), String> {
    let m = &cx.m;
    let t = &cx.theme;
    let small = m.small_px;
    let lh = line_h(small) as i32;
    let (pad_x, pad_y, gap) = (m.px(20.), m.px(18.), m.px(12.));
    let w = m.px(400.).min(m.w as i32 - 2 * m.px(12.));
    let inner = w - 2 * pad_x;
    let head_h = (line_h(tpx(cx, 17.)) as i32 + m.px(2.) + lh).max(m.px(24.));
    let (box_pad_y, row_gap) = (m.px(10.), m.px(6.));
    let names_h = if names.is_empty() {
        0
    } else {
        let n = names.len() as i32;
        2 * box_pad_y + n * lh + (n - 1) * row_gap + gap
    };
    let h = 2 * pad_y + head_h + gap + names_h + choices_h(cx, choices);
    let r = place(cx, w, h);
    card(f, cx, r)?;
    let (x, mut y) = (r.x() + pad_x, r.y() + pad_y);
    head(f, cx, icon, tint, title, sub, "", (x, y, inner))?;
    y += head_h + gap;
    if !names.is_empty() {
        let bh = names_h - gap;
        inset(
            f,
            cx,
            Rect::new(x, y, inner as u32, bh as u32),
            10. * m.scale,
        )?;
        let ic = m.px(14.);
        let (nx, room) = (
            x + m.px(12.) + ic + m.px(8.),
            inner - 2 * m.px(12.) - ic - m.px(8.),
        );
        let st = style(Face::Regular, small, t.text_secondary);
        let mut ny = y + box_pad_y;
        for (icon, name) in names {
            ui::icon(
                f,
                *icon,
                ui::square(x + m.px(12.) + ic / 2, ny + lh / 2, ic),
                t.muted,
            )?;
            let name = fit(f, name, st, room);
            text_at(f, &name, st, nx, ny, lh)?;
            ny += lh + row_gap;
        }
        y += names_h;
    }
    draw_choices(f, cx, choices, focus, (x, y, inner))
}

// ---------------------------------------------------------------- S40g

/// What S40g shows, made once per language.
struct DeleteTexts {
    lang: String,
    title: String,
    sub: String,
    names: Vec<(Icon, String)>,
    buttons: [String; 3],
    no_trash: String,
}

pub struct DeleteScreen {
    a: Rc<RefCell<Arquivos>>,
    under: PanesScreen,
    /// 0 Mover para a lixeira, 1 Apagar definitivamente, 2 Cancelar.
    focus: usize,
    texts: Option<DeleteTexts>,
    dirty: bool,
}

impl DeleteScreen {
    /// The question for what Apagar… set ([`Arquivos::subject`]): the
    /// trash is looked at on a worker.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        a.borrow_mut().check_trash();
        DeleteScreen {
            under: PanesScreen::on(Rc::clone(&a)),
            a,
            focus: 2,
            texts: None,
            dirty: true,
        }
    }

    /// S40g as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    /// "Apagar 3 itens?".
    pub fn title(&self) -> &str {
        self.texts.as_ref().map_or("", |t| &t.title)
    }

    /// "10,1 MB · roms/snes".
    pub fn subtitle(&self) -> &str {
        self.texts.as_ref().map_or("", |t| &t.sub)
    }

    /// The names shown (at most three).
    pub fn names(&self) -> Vec<String> {
        self.texts
            .as_ref()
            .map(|t| t.names.iter().map(|(_, n)| n.clone()).collect())
            .unwrap_or_default()
    }

    /// The buttons' labels: Mover para a lixeira, Apagar definitivamente,
    /// Cancelar.
    pub fn buttons(&self) -> &[String] {
        self.texts.as_ref().map_or(&[], |t| &t.buttons)
    }

    /// Why Mover para a lixeira is greyed (None: it is not).
    pub fn trash_reason(&self) -> Option<String> {
        if self.a.borrow().trash_ok() == Some(false) {
            self.texts.as_ref().map(|t| t.no_trash.clone())
        } else {
            None
        }
    }

    fn make_texts(&mut self, cx: &Cx) {
        let lang = cx.i18n.language();
        if self.texts.as_ref().is_some_and(|t| t.lang == lang) {
            return;
        }
        let a = self.a.borrow();
        let subject = a.subject();
        let p = &a.panes[a.focus];
        let n = subject.len();
        let mut bytes = 0;
        let mut names = Vec::new();
        for path in subject {
            let at = p.listing.entries.iter().position(|e| e.path == *path);
            bytes += at.and_then(|i| p.size_of(i)).unwrap_or(0);
            if names.len() < NAMES {
                let kind = at.map_or_else(
                    || files::kind_of_name(&file_name(path)),
                    |i| p.listing.entries[i].kind,
                );
                names.push((kind_icon(cx, kind, p.roms), file_name(path)));
            }
        }
        let folder = p.parts.join("/");
        self.texts = Some(DeleteTexts {
            lang: lang.to_owned(),
            title: cx.i18n.plural(
                "arquivos.delete_title",
                n as f64,
                &[("count", &n.to_string())],
            ),
            sub: format!("{} · {folder}", size_text(cx, bytes)),
            names,
            buttons: [
                cx.t("arquivos.delete_trash"),
                cx.t("arquivos.delete_forever"),
                cx.t("arquivos.hint_cancel"),
            ],
            no_trash: cx.t("arquivos.err_no_trash"),
        });
    }

    fn choices(&self, cx: &Cx) -> [Choice; 3] {
        let no_trash = self.a.borrow().trash_ok() == Some(false);
        [
            Choice {
                icon: Some(Icon::Svg(icons::ROTATE_CCW)),
                label: cx.t("arquivos.delete_trash"),
                sub: if no_trash {
                    cx.t("arquivos.err_no_trash")
                } else {
                    cx.t("arquivos.delete_trash_sub")
                },
                danger: false,
                dim: no_trash,
            },
            Choice {
                icon: Some(Icon::Glyph(Glyph::Trash)),
                label: cx.t("arquivos.delete_forever"),
                sub: cx.t("arquivos.delete_forever_sub"),
                danger: true,
                dim: false,
            },
            Choice {
                icon: None,
                label: cx.t("arquivos.hint_cancel"),
                sub: String::new(),
                danger: false,
                dim: false,
            },
        ]
    }

    fn choose(&mut self, cx: &mut Cx) -> Nav {
        let (op, work) = {
            let a = self.a.borrow();
            let subject = a.subject().to_vec();
            match self.focus {
                0 => match a.trash_ok() {
                    Some(true) => (Op::Trash(subject), Work::Trash),
                    Some(false) => {
                        cx.say(cx.t("arquivos.err_no_trash"));
                        return Nav::Stay;
                    }
                    // Still looked at (a few stats): A again in a moment.
                    None => return Nav::Stay,
                },
                1 => (Op::Delete(subject), Work::Delete),
                _ => return Nav::Pop,
            }
        };
        let started = {
            let mut a = self.a.borrow_mut();
            let started = a.start_op(op, work, None);
            if started {
                let pane = a.focus;
                let p = &mut a.panes[pane];
                p.marked.clear();
                p.recount();
            }
            started
        };
        if !started {
            cx.say(cx.t("arquivos.why_busy"));
            return Nav::Stay;
        }
        Nav::Pop
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl Screen for DeleteScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40g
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
        self.make_texts(cx);
        // The panes first: they borrow the shared state themselves.
        self.under.draw_under(f, cx)?;
        let m = &cx.m;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., cx.theme.scrim)?;
        let choices = self.choices(cx);
        if let Some(t) = &self.texts {
            let trash = (Icon::Glyph(Glyph::Trash), cx.theme.danger);
            draw_question(
                f,
                cx,
                trash,
                (&t.title, &t.sub),
                &t.names,
                &choices,
                self.focus,
            )?;
        }
        chrome::footer_with(f, cx, DELETE_HINTS, false)?;
        ui::toast(f, cx)?;
        self.dirty = self.a.borrow().trash_ok().is_none();
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        DELETE_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        let a = self.a.borrow();
        a.loading() || a.del.checking.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        self.loading().then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        self.make_texts(cx);
        let mut a = self.a.borrow_mut();
        if a.leaving() {
            return Nav::Pop;
        }
        let was = a.trash_ok();
        a.tick();
        if a.trash_ok() != was {
            self.dirty = true;
        }
        Nav::Stay
    }
}

// ---------------------------------------------------------------- S40j

/// One line of S40j, made when the items change.
struct Row {
    /// The item's trash and stored name (what X marks).
    key: (PathBuf, OsString),
    icon: Icon,
    name: String,
    origin: String,
    size: String,
    when: String,
    restorable: bool,
}

/// "Esvaziar a lixeira?" and its line.
pub struct Asking {
    pub title: String,
    pub sub: String,
    /// 0 Esvaziar, 1 Cancelar.
    pub focus: usize,
}

/// "hoje 09:12", "ontem 22:30", "19/12 18:05".
fn deleted_text(cx: &Cx, t: SystemTime, now: SystemTime) -> String {
    let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let local = archr_ui::status::local_time;
    let (Some(tm), Some(today), Some(yday)) = (
        local(secs(t)),
        local(secs(now)),
        local(secs(now).saturating_sub(86_400)),
    ) else {
        return String::new();
    };
    let same = |a: &libc::tm, b: &libc::tm| a.tm_year == b.tm_year && a.tm_yday == b.tm_yday;
    let time = format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
    if same(&tm, &today) {
        cx.i18n.format("arquivos.trash_today", &[("time", &time)])
    } else if same(&tm, &yday) {
        cx.i18n
            .format("arquivos.trash_yesterday", &[("time", &time)])
    } else {
        cx.i18n.format(
            "arquivos.conflict_when",
            &[
                ("day", &format!("{:02}", tm.tm_mday)),
                ("month", &format!("{:02}", tm.tm_mon + 1)),
                ("hour", &format!("{:02}", tm.tm_hour)),
                ("minute", &format!("{:02}", tm.tm_min)),
            ],
        )
    }
}

/// Where an item came from: its folder under the mount's top
/// (`roms/psx`), the mount's name for one at the top.
fn origin_of(it: &TrashItem) -> String {
    let root = it.trash.parent().unwrap_or(&it.trash);
    let dir = it.original.parent().unwrap_or(&it.original);
    match dir.strip_prefix(root) {
        Ok(rel) if !rel.as_os_str().is_empty() => rel.to_string_lossy().into_owned(),
        _ => root
            .file_name()
            .map_or_else(|| "/".to_owned(), |n| n.to_string_lossy().into_owned()),
    }
}

pub struct TrashScreen {
    a: Rc<RefCell<Arquivos>>,
    scroll: Scroll,
    marked: HashSet<(PathBuf, OsString)>,
    rows: Vec<Row>,
    /// The items' gen and the language the rows were made for.
    made: Option<(u64, String)>,
    total_bytes: u64,
    crumb: String,
    title: String,
    /// "Esvaziar a lixeira?" when it is up.
    ask: Option<Asking>,
    /// The restore's question S40f was opened for.
    asked: Option<PathBuf>,
    /// The footer's hints start here (screen width, x).
    hints_left: Option<(u32, i32)>,
    dirty: bool,
}

impl TrashScreen {
    /// The trash of the Arquivos `a` (listed at the first poll).
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        TrashScreen {
            a,
            scroll: Scroll::default(),
            marked: HashSet::new(),
            rows: Vec::new(),
            made: None,
            total_bytes: 0,
            crumb: String::new(),
            title: String::new(),
            ask: None,
            asked: None,
            hints_left: None,
            dirty: true,
        }
    }

    /// S40j as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    /// The items' names, in order.
    pub fn names(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.name.clone()).collect()
    }

    /// Where each item came from.
    pub fn origins(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.origin.clone()).collect()
    }

    /// How many items are marked.
    pub fn marked(&self) -> usize {
        self.marked.len()
    }

    /// "6 itens · 1,8 GB" (the marked ones when some are).
    pub fn total(&self, cx: &Cx) -> String {
        if !self.marked.is_empty() {
            let (n, bytes) = self.marked_sum();
            return cx.i18n.plural(
                "arquivos.selected",
                n as f64,
                &[("count", &n.to_string()), ("size", &size_text(cx, bytes))],
            );
        }
        let n = self.rows.len();
        let items = cx
            .i18n
            .plural("arquivos.items", n as f64, &[("count", &n.to_string())]);
        format!("{items} · {}", size_text(cx, self.total_bytes))
    }

    fn marked_sum(&self) -> (usize, u64) {
        let a = self.a.borrow();
        let items = a.trash_items().unwrap_or_default();
        let bytes = items
            .iter()
            .filter(|it| self.marked.contains(&(it.trash.clone(), it.stored.clone())))
            .map(|it| it.size)
            .sum();
        (self.marked.len(), bytes)
    }

    /// "Esvaziar a lixeira?" when it is up.
    pub fn asking(&self) -> Option<&Asking> {
        self.ask.as_ref()
    }

    /// Y: "Esvaziar a lixeira?", "2 itens · 3 B · Não dá para desfazer",
    /// Cancelar focused.
    fn ask_empty(&mut self, cx: &Cx) {
        let n = self.rows.len();
        let items = cx
            .i18n
            .plural("arquivos.items", n as f64, &[("count", &n.to_string())]);
        self.ask = Some(Asking {
            title: cx.t("arquivos.empty_title"),
            sub: format!(
                "{items} · {} · {}",
                size_text(cx, self.total_bytes),
                cx.t("arquivos.delete_forever_sub")
            ),
            focus: 1,
        });
    }

    /// The rows again when the items or the language changed.
    fn make_rows(&mut self, cx: &Cx) {
        let a = self.a.borrow();
        let gen = a.del.items_gen;
        let lang = cx.i18n.language();
        if self
            .made
            .as_ref()
            .is_some_and(|(g, l)| *g == gen && l == lang)
        {
            return;
        }
        self.crumb = cx.t("arquivos.title");
        self.title = cx.t("arquivos.place_trash");
        let items = a.trash_items().unwrap_or_default();
        let now = SystemTime::now();
        let roms = a.real(Path::new("/storage/roms"));
        self.rows = items
            .iter()
            .map(|it| {
                let name = shown_name(it);
                let kind = if it.dir {
                    Kind::Dir
                } else {
                    files::kind_of_name(&name)
                };
                Row {
                    key: (it.trash.clone(), it.stored.clone()),
                    icon: kind_icon(cx, kind, it.original.starts_with(&roms)),
                    name,
                    origin: origin_of(it),
                    size: size_text(cx, it.size),
                    when: deleted_text(cx, it.deleted, now),
                    restorable: it.restorable,
                }
            })
            .collect();
        self.total_bytes = items.iter().map(|it| it.size).sum();
        // Marks of items no longer there go.
        let keys: HashSet<&(PathBuf, OsString)> = self.rows.iter().map(|r| &r.key).collect();
        self.marked.retain(|k| keys.contains(k));
        self.scroll.clamp(self.rows.len());
        self.made = Some((gen, lang.to_owned()));
        self.dirty = true;
    }

    /// The items A works on: the marked ones, else the focused one.
    fn targets(&self) -> Vec<TrashItem> {
        let a = self.a.borrow();
        let items = a.trash_items().unwrap_or_default();
        if self.marked.is_empty() {
            return self
                .rows
                .get(self.scroll.focus)
                .and_then(|r| {
                    items
                        .iter()
                        .find(|it| it.trash == r.key.0 && it.stored == r.key.1)
                })
                .cloned()
                .into_iter()
                .collect();
        }
        items
            .iter()
            .filter(|it| self.marked.contains(&(it.trash.clone(), it.stored.clone())))
            .cloned()
            .collect()
    }

    fn start(&mut self, cx: &mut Cx, op: Op, work: Work) {
        let started = self.a.borrow_mut().start_op(op, work, None);
        if started {
            self.asked = None;
            self.marked.clear();
        } else {
            cx.say(cx.t("arquivos.why_busy"));
        }
    }

    fn restore(&mut self, cx: &mut Cx) {
        let items = self.targets();
        if items.is_empty() {
            return;
        }
        if items.iter().any(|it| !it.restorable) {
            cx.say(cx.t("arquivos.trash_not_restorable"));
            return;
        }
        self.start(
            cx,
            Op::Restore {
                items,
                policy: Policy::Ask,
            },
            Work::Restore,
        );
    }

    fn input_ask(&mut self, b: Button, cx: &mut Cx, focus: usize) -> Nav {
        match b {
            Button::Up | Button::Down => {
                if let Some(ask) = &mut self.ask {
                    ask.focus = if b == Button::Up {
                        focus.saturating_sub(1)
                    } else {
                        (focus + 1).min(1)
                    };
                }
            }
            Button::A if focus == 0 => {
                self.ask = None;
                let items = self.a.borrow().trash_items().unwrap_or_default().to_vec();
                self.start(cx, Op::EmptyTrash(items), Work::EmptyTrash);
            }
            Button::A | Button::B => self.ask = None,
            _ => {}
        }
        Nav::Stay
    }

    fn draw_rows(&mut self, f: &mut Frame, cx: &Cx, top: i32, bottom: i32) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        let small = m.small_px;
        let lh = line_h(small) as i32;
        let (left, right) = (m.px(16.), m.w as i32 - m.px(20.));
        let w = right - left;
        // ITEM · ORIGEM | APAGADO.
        let cap = Style {
            tracking: (0.06 * f32::from(small) * 64.).round() as i16,
            ..style(Face::Regular, small, t.muted)
        };
        let cy = top + m.px(4.);
        let (cx0, cx1) = (left + m.px(12.), right - m.px(12.));
        let deleted = cx.t("arquivos.trash_col_deleted");
        let dw = text_right(f, &deleted, cap, cx1, cy, lh)?;
        let item = cx.t("arquivos.trash_col_item");
        let item = fit(f, &item, cap, cx1 - dw - m.px(12.) - cx0);
        text_at(f, &item, cap, cx0, cy, lh)?;
        let list_top = cy + lh + m.px(4.) + m.px(3.);
        if self.rows.is_empty() {
            let listing = self.a.borrow().trash_items().is_none();
            if listing {
                return Ok(());
            }
            let st = style(Face::Regular, small, t.text_secondary);
            let said = cx.t("arquivos.trash_empty");
            let text = fit(f, &said, st, w);
            let tw = f.measure(&text, st) as i32;
            return text_at(
                f,
                &text,
                st,
                left + (w - tw) / 2,
                (list_top + bottom) / 2 - lh / 2,
                lh,
            );
        }
        let row_h = m.px(46.).max(2 * lh + m.px(6.));
        let pitch = row_h + m.px(3.);
        let lines = ((bottom - list_top + m.px(3.)) / pitch).max(1) as usize;
        let first = self.scroll.view(self.rows.len(), 1, lines);
        let ic = m.px(18.);
        let mono = |ink| style(Face::Mono, small, ink);
        let mut y = list_top;
        for i in first..self.rows.len().min(first + lines) {
            let row = &self.rows[i];
            let r = Rect::new(left, y, w as u32, row_h as u32);
            let lit = i == self.scroll.focus && self.ask.is_none();
            let marked = self.marked.contains(&row.key);
            if lit {
                f.fill(r, 10. * m.scale, t.highlight_bg)?;
            } else if marked {
                f.fill(
                    r,
                    10. * m.scale,
                    Rgba {
                        a: 0x33,
                        ..t.highlight_bg
                    },
                )?;
            } else if i == self.scroll.focus {
                f.fill(r, 10. * m.scale, white(0x14))?;
            }
            let (ink, sub_ink, side_ink) = if lit {
                let soft = Rgba {
                    a: 0xD0,
                    ..t.highlight_text
                };
                (t.highlight_text, soft, t.highlight_text)
            } else {
                (t.text, t.muted, t.text_secondary)
            };
            let mid = y + row_h / 2;
            let x = left + m.px(12.);
            let at = ui::square(x + ic / 2, mid, ic);
            if marked && !lit {
                f.fill(at, 5. * m.scale, t.highlight_bg)?;
                f.icon(
                    Glyph::Check,
                    ui::square(x + ic / 2, mid, m.px(12.)),
                    white(0xFF),
                )?;
            } else {
                let icon_ink = if lit {
                    t.highlight_text
                } else {
                    t.text_secondary
                };
                ui::icon(f, row.icon, at, icon_ink)?;
            }
            let tx = x + ic + m.px(12.);
            let ty = y + (row_h - 2 * lh - m.px(2.)) / 2;
            let end = right - m.px(12.);
            let sw = text_right(f, &row.size, mono(side_ink), end, ty, lh)?;
            let ww = text_right(
                f,
                &row.when,
                style(Face::Regular, small, sub_ink),
                end,
                ty + lh + m.px(2.),
                lh,
            )?;
            let room = end - sw.max(ww) - m.px(12.) - tx;
            let face = if lit { Face::Semibold } else { Face::Regular };
            let name_ink = if row.restorable { ink } else { sub_ink };
            let nst = style(face, small, name_ink);
            let name = fit(f, &row.name, nst, room);
            text_at(f, &name, nst, tx, ty, lh)?;
            let ost = mono(sub_ink);
            let origin = fit(f, &row.origin, ost, room);
            text_at(f, &origin, ost, tx, ty + lh + m.px(2.), lh)?;
            y += pitch;
        }
        Ok(())
    }
}

/// The item's name as it was (its stored name may carry a number).
fn shown_name(it: &TrashItem) -> String {
    it.original
        .file_name()
        .unwrap_or(&it.stored)
        .to_string_lossy()
        .into_owned()
}

impl Screen for TrashScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40j
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if let Some(focus) = self.ask.as_ref().map(|a| a.focus) {
            return self.input_ask(b, cx, focus);
        }
        let len = self.rows.len();
        let busy = self.a.borrow().busy();
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
            }
            Button::Down => {
                self.scroll.step(len, 1);
            }
            Button::X => {
                if let Some(r) = self.rows.get(self.scroll.focus) {
                    if !self.marked.remove(&r.key) {
                        self.marked.insert(r.key.clone());
                    }
                    if self.scroll.focus + 1 < len {
                        self.scroll.focus += 1;
                    }
                }
            }
            Button::A | Button::Y if busy => cx.say(cx.t("arquivos.why_busy")),
            Button::A => self.restore(cx),
            Button::Y if len == 0 => cx.say(cx.t("arquivos.trash_empty")),
            Button::Y => self.ask_empty(cx),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.make_rows(cx);
        let m = &cx.m;
        let t = &cx.theme;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., t.background)?;
        chrome::top_bar(f, cx, Some(&self.crumb), &self.title)?;
        let hints_left = match self.hints_left {
            Some((w, left)) if w == m.w => left,
            _ => {
                let left = chrome::hints_left(f, cx, TRASH_HINTS);
                self.hints_left = Some((m.w, left));
                left
            }
        };
        // The total at the footer's left, or on a line of its own above
        // the footer when the hints leave it no room.
        let total = (!self.rows.is_empty()).then(|| self.total(cx));
        let st = style(Face::Regular, m.hint_px, t.text_secondary);
        let lh = line_h(st.size) as i32;
        let foot = m.h as i32 - m.foot_h;
        let total_at = total.as_ref().map(|s| {
            let w = f.measure(s, st) as i32;
            if m.pad + w + m.px(8.) <= hints_left {
                (m.pad, foot + m.foot_h / 2 - lh / 2, w)
            } else {
                (m.px(16.), foot - lh - m.px(4.), w)
            }
        });
        let mut bottom = foot - m.px(8.);
        if let Some((_, y, _)) = total_at.filter(|(_, y, _)| *y < foot) {
            bottom = y - m.px(4.);
        }
        self.draw_rows(f, cx, m.top_h, bottom)?;
        chrome::footer_with(f, cx, TRASH_HINTS, false)?;
        if let (Some(s), Some((x, y, w))) = (total.as_deref(), total_at) {
            let s = fit(f, s, st, m.w as i32 - x - m.px(8.)).into_owned();
            let w = w.min(f.measure(&s, st) as i32);
            f.text(
                &s,
                st,
                Rect::new(x, y, w as u32 + 1, lh as u32),
                Align::Left,
            )?;
        }
        if let Some(ask) = &self.ask {
            f.fill(Rect::new(0, 0, m.w, m.h), 0., t.scrim)?;
            let choices = [
                Choice {
                    icon: Some(Icon::Glyph(Glyph::Trash)),
                    label: cx.t("arquivos.empty_confirm"),
                    sub: String::new(),
                    danger: true,
                    dim: false,
                },
                Choice {
                    icon: None,
                    label: cx.t("arquivos.hint_cancel"),
                    sub: String::new(),
                    danger: false,
                    dim: false,
                },
            ];
            let trash = (Icon::Glyph(Glyph::Trash), t.danger);
            draw_question(
                f,
                cx,
                trash,
                (&ask.title, &ask.sub),
                &[],
                &choices,
                ask.focus,
            )?;
        }
        ui::toast(f, cx)?;
        self.dirty = self.a.borrow().listing_trash();
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        TRASH_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        let a = self.a.borrow();
        a.listing_trash() || (a.trash_items().is_none() && !a.del.posed)
    }

    fn wake_at(&self) -> Option<Instant> {
        let a = self.a.borrow();
        (a.listing_trash() || a.busy() || a.loading()).then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let mut a = self.a.borrow_mut();
        if a.leaving() {
            return Nav::Pop;
        }
        a.tick();
        if a.trash_items().is_none() && !a.listing_trash() {
            a.list_trash();
        }
        // A restore that asks: S40f answers.
        let question = match a.running_job() {
            Some((job, Work::Restore)) => job.question(),
            _ => None,
        };
        if let Some(q) = question.filter(|q| self.asked.as_ref() != Some(&q.dest)) {
            drop(a);
            self.asked = Some(q.dest);
            self.dirty = true;
            cx.pending = Some(Open::Arquivos(Shared(Rc::clone(&self.a))));
            return Nav::Push(ScreenId::S40f);
        }
        let done = a.take_finished_if(|f| matches!(f.work, Work::Restore | Work::EmptyTrash));
        if let Some(done) = done {
            a.list_trash();
            drop(a);
            cx.say(super::actions::finished_text(cx, &done));
            self.dirty = true;
            return Nav::Stay;
        }
        drop(a);
        self.make_rows(cx);
        Nav::Stay
    }
}
