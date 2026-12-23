//! S40e, a paste's progress (`docs/arquivos/maquetes/Arquivos-colar.dc.html`),
//! and S40f, its conflict (`Arquivos-conflito.dc.html`).
//!
//! S40e replaces the actions when Colar aqui starts the paste. It shows
//! only once the job has outlived [`MODAL_AFTER`] (a short paste never
//! flashes it): "Copiando N itens" or "Movendo N itens", where from and
//! where to, the file being written with its bar and "1,9 / 3,0 MB", "2 de
//! 5 · 46%" over the whole bar with "6,6 / 14,0 MB", the speed and the
//! time left ([`ops::eta`]); B cancels. When the job ends it pops: the
//! panes say how it went ([`paste_text`], or the engine's reason).
//!
//! S40f is pushed over it when the job asks ([`Job::question`]): "Já existe
//! no destino", the name and its folder, O QUE CHEGA and O QUE ESTÁ LÁ
//! (size and date), then Substituir (Mesclar for two folders), Manter os
//! dois (with the name the copy gets) and Pular. X turns "Aplicar a todos
//! (N restantes)" on and off; A answers ([`Job::answer`]); B cancels the
//! whole paste.
//!
//! Nothing here touches the disk or slows the copy: the job publishes its
//! figures every [`ops::PROGRESS_EVERY`]; a poll takes one snapshot of
//! them and the texts are made again only when the figures moved. Both
//! screens draw the panes beneath without holding a borrow of the shared
//! state.
use super::panes::{fit, take_shared, PanesScreen};
use super::{size_text, Arquivos, Shared};
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style, white};
use crate::files::ops::{self, Choice, Job, Outcome, Progress, Question};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::files::MODAL_AFTER;
use crate::screens::ui::{self, Icon};
use crate::screens::{icons, Open};
use archr_ui::kit::{Align, Face, Glyph, Rgba, Style};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// S40e's footer.
const PROGRESS_HINTS: &[(Hint, &str)] = &[(Hint::B, "arquivos.hint_cancel")];
/// S40f's footer; without conflicts after this one, no X.
const CONFLICT_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_choose"),
    (Hint::X, "arquivos.hint_apply_all"),
    (Hint::B, "arquivos.hint_cancel"),
];
const CONFLICT_HINTS_LAST: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_choose"),
    (Hint::B, "arquivos.hint_cancel"),
];

/// How often the screens look at the job (its figures move this often).
const POLL_EVERY: Duration = ops::PROGRESS_EVERY;

// ---------------------------------------------------------------- shared

/// A paste's last figures: the items put in place, of how many, and the
/// ones skipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub done: u32,
    pub total: u32,
    pub skipped: u32,
}

impl Counts {
    pub fn of(p: &Progress) -> Self {
        Counts {
            done: p.items,
            total: p.total_items,
            skipped: p.skipped,
        }
    }
}

/// The mock-ups' poses (the captures only): S40e's figures and S40f's
/// question, with no job running.
#[derive(Clone, Debug, Default)]
pub struct Pose {
    pub progress: Option<Progress>,
    pub question: Option<Question>,
}

impl Arquivos {
    /// A paste (or move) is running (S40e shows its progress).
    /// Cheap: no lock, no disk.
    pub fn transfer_running(&self) -> bool {
        matches!(
            self.running_job(),
            Some((_, super::actions::Work::Paste { .. }))
        )
    }

    /// The running paste's job, or a restore's (S40j): S40f answers the
    /// questions of both.
    pub(super) fn paste_job(&self) -> Option<&Job> {
        match self.running_job() {
            Some((job, super::actions::Work::Paste { .. } | super::actions::Work::Restore)) => {
                Some(job)
            }
            _ => None,
        }
    }

    /// The question the paste waits on (the pose's in a capture).
    fn paste_question(&self) -> Option<Question> {
        match &self.pose.question {
            Some(q) => Some(q.clone()),
            None => self.paste_job().and_then(Job::question),
        }
    }

    /// Stops the running paste (a question open is dropped).
    fn cancel_paste(&self) {
        if let Some(job) = self.paste_job() {
            job.cancel();
        }
    }
}

/// From the `poll` of an Arquivos screen with nothing of its own to ask
/// (the panes, Locais): a paste's or a restore's question that no screen
/// has opened S40f for (S40e or S40j left while the job ran) opens it from
/// here, or the job would wait forever. `None`: nothing to ask.
pub(super) fn ask_pending(a: &Rc<RefCell<Arquivos>>, cx: &mut Cx) -> Option<Nav> {
    let mut s = a.borrow_mut();
    if s.pose.question.is_some() || !s.question_once(is_asking) {
        return None;
    }
    drop(s);
    cx.pending = Some(Open::Arquivos(Shared(Rc::clone(a))));
    Some(Nav::Push(ScreenId::S40f))
}

/// The work whose questions S40f answers: a paste or a restore.
pub(super) fn is_asking(w: super::actions::Work) -> bool {
    matches!(
        w,
        super::actions::Work::Paste { .. } | super::actions::Work::Restore
    )
}

/// "Copiando 5 itens", "Movendo 1 item".
pub fn paste_title(cx: &Cx, cut: bool, n: u32) -> String {
    let key = if cut {
        "arquivos.prog_move"
    } else {
        "arquivos.prog_copy"
    };
    cx.i18n
        .plural(key, f64::from(n), &[("count", &n.to_string())])
}

/// "falta menos de 1 min", "faltam 7 min", "faltam 1 h 05 min".
pub fn eta_text(cx: &Cx, eta: Duration) -> String {
    let secs = eta.as_secs();
    if secs < 60 {
        return cx.t("arquivos.eta_less_min");
    }
    let mins = (secs + 30) / 60;
    if mins < 60 {
        return cx.i18n.plural(
            "arquivos.eta_min",
            mins as f64,
            &[("count", &mins.to_string())],
        );
    }
    cx.i18n.format(
        "arquivos.eta_hours",
        &[
            ("hours", &(mins / 60).to_string()),
            ("minutes", &format!("{:02}", mins % 60)),
        ],
    )
}

/// How a paste that ran to its end or was cancelled went: "5 itens
/// copiados", "3 de 5 copiados (cancelado)", "· 2 pulados" after them.
pub fn paste_text(cx: &Cx, cut: bool, outcome: &Outcome, c: Counts) -> String {
    let n = |v: u32| v.to_string();
    let main = match outcome {
        // Cancelled before anything was counted: nothing was written.
        Outcome::Cancelled if c.total == 0 => cx.t("player.files.cancelled"),
        Outcome::Cancelled => cx.i18n.plural(
            if cut {
                "arquivos.paste_cancel_move"
            } else {
                "arquivos.paste_cancel_copy"
            },
            f64::from(c.total),
            &[("done", &n(c.done)), ("count", &n(c.total))],
        ),
        _ if c.done == 0 && c.skipped > 0 => cx.t(if cut {
            "arquivos.paste_none_move"
        } else {
            "arquivos.paste_none_copy"
        }),
        _ => {
            let done = match outcome {
                Outcome::Done { items } => *items,
                _ => c.done,
            };
            cx.i18n.plural(
                if cut {
                    "arquivos.paste_done_move"
                } else {
                    "arquivos.paste_done_copy"
                },
                f64::from(done),
                &[("count", &n(done))],
            )
        }
    };
    if c.skipped == 0 {
        return main;
    }
    let skipped = cx.i18n.plural(
        "arquivos.paste_skipped",
        f64::from(c.skipped),
        &[("count", &n(c.skipped))],
    );
    format!("{main} · {skipped}")
}

/// The unit [`size_text`] says `bytes` in (None: bytes).
fn unit_of(bytes: u64) -> Option<(f64, &'static str)> {
    if bytes < 1024 {
        None
    } else if bytes < 1 << 20 {
        Some((1024., "updates.kb"))
    } else if bytes < 1 << 30 {
        Some((1_048_576., "updates.mb"))
    } else {
        Some((1_073_741_824., "updates.gb"))
    }
}

/// `bytes` in `unit`, one decimal: "12,6".
fn number_in(cx: &Cx, bytes: u64, unit: f64) -> String {
    format!("{:.1}", bytes as f64 / unit).replace('.', &cx.t("details.decimal"))
}

/// "14,0 MB", "12,6 MB": a figure that moves, always one decimal (it does
/// not jump between "9,9" and "10").
fn figure_text(cx: &Cx, bytes: u64) -> String {
    match unit_of(bytes) {
        Some((unit, key)) => cx
            .i18n
            .format(key, &[("value", &number_in(cx, bytes, unit))]),
        None => size_text(cx, bytes),
    }
}

/// "1,9 / 3,0 MB": `done` in the unit of `whole`, the unit once.
pub fn pair_text(cx: &Cx, done: u64, whole: u64) -> String {
    let w = figure_text(cx, whole);
    match unit_of(whole) {
        Some((unit, _)) => format!("{} / {w}", number_in(cx, done.min(whole), unit)),
        None => format!("{} / {w}", done.min(whole)),
    }
}

/// "21/12 19:40": a modification time, local.
fn when_text(cx: &Cx, t: Option<SystemTime>) -> String {
    let Some(secs) = t.and_then(|t| t.duration_since(UNIX_EPOCH).ok()) else {
        return String::new();
    };
    let Some(tm) = archr_ui::status::local_time(secs.as_secs()) else {
        return String::new();
    };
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

/// A text size of the mock-ups (css px), rounded up as the layout's are.
pub(super) fn tpx(cx: &Cx, reference: f32) -> u16 {
    ((reference * cx.m.scale - 0.01).ceil() as u16).max(1)
}

/// One line of text at (x, y) in a box `lh` high, as wide as it is.
pub(super) fn text_at(
    f: &mut Frame,
    s: &str,
    st: Style,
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

/// `s` with its right edge at `right`; its width.
pub(super) fn text_right(
    f: &mut Frame,
    s: &str,
    st: Style,
    right: i32,
    y: i32,
    lh: i32,
) -> Result<i32, String> {
    if s.is_empty() {
        return Ok(0);
    }
    let w = f.measure(s, st) as i32;
    f.text(
        s,
        st,
        Rect::new(right - w - 1, y, w as u32 + 1, lh as u32),
        Align::Left,
    )?;
    Ok(w + 1)
}

/// A bar `frac` full.
fn bar(f: &mut Frame, cx: &Cx, r: Rect, frac: f64) -> Result<(), String> {
    let radius = r.height() as f32 / 2.;
    f.fill(r, radius, cx.theme.border)?;
    let filled = (f64::from(r.width()) * frac.clamp(0., 1.)).round() as u32;
    if filled > 0 {
        let w = filled.max(r.height().min(r.width()));
        f.fill(
            Rect::new(r.x(), r.y(), w, r.height()),
            radius,
            cx.theme.highlight_bg,
        )?;
    }
    Ok(())
}

/// The dialog's card: opaque under the theme's glass (nothing of the
/// panes shows through), as the actions' cards are.
pub(super) fn card(f: &mut Frame, cx: &Cx, r: Rect) -> Result<(), String> {
    let radius = 16. * cx.m.scale;
    f.fill(r, radius, cx.theme.background)?;
    f.panel(r, radius, glass(cx))
}

/// A box inside the card (the current file, O QUE CHEGA).
pub(super) fn inset(f: &mut Frame, cx: &Cx, r: Rect, radius: f32) -> Result<(), String> {
    let bg = cx.theme.background;
    f.panel(r, radius, (Rgba { a: 0xB0, ..bg }, cx.theme.border, None))
}

/// Where the dialog goes: centred between the header and the footer,
/// higher when it is too tall for that.
pub(super) fn place(cx: &Cx, w: i32, h: i32) -> Rect {
    let m = &cx.m;
    let x = (m.w as i32 - w) / 2;
    let (top, bottom) = (m.top_h, m.h as i32 - m.foot_h);
    let y = if h <= bottom - top {
        top + (bottom - top - h) / 2
    } else {
        (bottom - h).max(m.px(4.))
    };
    Rect::new(x, y, w as u32, h as u32)
}

/// The head of both dialogs: an icon, the title and the line under it
/// (`sub_dim`, then `sub_lit` in the text's ink); its height.
#[allow(clippy::too_many_arguments)]
pub(super) fn head(
    f: &mut Frame,
    cx: &Cx,
    icon: Icon,
    tint: Rgba,
    title: &str,
    sub_dim: &str,
    sub_lit: &str,
    (x, y, w): (i32, i32, i32),
) -> Result<i32, String> {
    let m = &cx.m;
    let t = &cx.theme;
    let ic = m.px(24.);
    let tst = style(Face::Semibold, tpx(cx, 17.), t.text);
    let sst = style(Face::Regular, m.small_px, t.text_secondary);
    let (tlh, slh) = (line_h(tst.size) as i32, line_h(sst.size) as i32);
    let h = (tlh + m.px(2.) + slh).max(ic);
    ui::icon(f, icon, ui::square(x + ic / 2, y + h / 2, ic), tint)?;
    let tx = x + ic + m.px(12.);
    let room = w - ic - m.px(12.);
    let ty = y + (h - tlh - m.px(2.) - slh) / 2;
    let title = fit(f, title, tst, room);
    text_at(f, &title, tst, tx, ty, tlh)?;
    let sy = ty + tlh + m.px(2.);
    let lit = style(Face::Regular, m.small_px, t.text);
    let dim = fit(f, sub_dim, sst, room);
    text_at(f, &dim, sst, tx, sy, slh)?;
    if !sub_lit.is_empty() {
        let used = f.measure(&dim, sst) as i32;
        let rest = fit(f, sub_lit, lit, room - used);
        text_at(f, &rest, lit, tx + used, sy, slh)?;
    }
    Ok(h)
}

// ---------------------------------------------------------------- S40e

/// What S40e shows, made when the figures move.
#[derive(Default)]
struct Texts {
    title: String,
    current: String,
    file_pair: String,
    file_frac: f64,
    count: String,
    pct: String,
    pair: String,
    frac: f64,
    speed: String,
    eta: String,
}

pub struct TransferScreen {
    a: Rc<RefCell<Arquivos>>,
    under: PanesScreen,
    /// When the paste started (S40e opens with it).
    started: Instant,
    cut: bool,
    /// The clipboard's size: the title's N before the job counted.
    items: u32,
    /// "roms/snes → " and "roms/gba".
    from: String,
    to: String,
    /// The figures the texts were made for, and the language.
    seen: Option<(Progress, String)>,
    texts: Texts,
    cancelling: bool,
    dirty: bool,
}

impl TransferScreen {
    /// The progress of the paste running in `a` (just started by Colar
    /// aqui), into the focused pane's folder.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        let (cut, items, from, to) = {
            let a = a.borrow();
            let to = a.shown_path(&a.panes[a.focus].dir).join("/");
            match &a.clip {
                Some(c) => (
                    c.cut,
                    c.paths.len() as u32,
                    a.shown_path(&c.from).join("/"),
                    to,
                ),
                None => (false, 0, String::new(), to),
            }
        };
        TransferScreen {
            under: PanesScreen::on(Rc::clone(&a)),
            a,
            started: Instant::now(),
            cut,
            items,
            from: format!("{from} → "),
            to,
            seen: None,
            texts: Texts::default(),
            cancelling: false,
            dirty: true,
        }
    }

    /// S40e as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    /// The dialog shows: the paste has outlived [`MODAL_AFTER`] (or the
    /// mock-up's pose).
    pub fn shown(&self) -> bool {
        let a = self.a.borrow();
        a.pose.progress.is_some() || (a.transfer_running() && self.started.elapsed() >= MODAL_AFTER)
    }

    /// The job's figures now (one lock, a copy of a small struct).
    fn snapshot(&self) -> Progress {
        let a = self.a.borrow();
        match (&a.pose.progress, a.paste_job()) {
            (Some(p), _) => p.clone(),
            (None, Some(job)) => job.progress(),
            (None, None) => Progress::default(),
        }
    }

    fn make_texts(&self, cx: &Cx, p: &Progress) -> Texts {
        let total_items = if p.total_items > 0 {
            p.total_items
        } else {
            self.items
        };
        let current = if p.current.is_empty() {
            cx.t("arquivos.prog_preparing")
        } else {
            p.current.clone()
        };
        let (file_pair, file_frac) = if p.file_total > 0 {
            (
                pair_text(cx, p.file_bytes, p.file_total),
                p.file_bytes as f64 / p.file_total as f64,
            )
        } else {
            (String::new(), 0.)
        };
        // Bytes when the paste counts them (a move by rename does not).
        let frac = if p.total > 0 {
            p.bytes as f64 / p.total as f64
        } else {
            f64::from(p.items) / f64::from(total_items.max(1))
        }
        .clamp(0., 1.);
        let at = (p.items + 1).min(total_items.max(1));
        Texts {
            title: paste_title(cx, self.cut, total_items),
            current,
            file_pair,
            file_frac,
            count: cx.i18n.format(
                "arquivos.prog_of",
                &[("n", &at.to_string()), ("total", &total_items.to_string())],
            ),
            pct: format!(" · {}%", (frac * 100.).floor() as u32),
            pair: if p.total > 0 {
                pair_text(cx, p.bytes, p.total)
            } else {
                String::new()
            },
            frac,
            speed: if p.speed > 0 {
                cx.i18n.format(
                    "player.files.speed_only",
                    &[("speed", &figure_text(cx, p.speed))],
                )
            } else {
                String::new()
            },
            eta: p.eta.map(|e| eta_text(cx, e)).unwrap_or_default(),
        }
    }

    fn draw_dialog(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        let p = self.snapshot();
        let lang = cx.i18n.language();
        let stale = match &self.seen {
            Some((seen, l)) => *seen != p || l != lang,
            None => true,
        };
        if stale {
            self.texts = self.make_texts(cx, &p);
            self.seen = Some((p, lang.to_owned()));
        }
        let tx = &self.texts;
        let small = m.small_px;
        let lh = line_h(small) as i32;
        let (pad_x, pad_y, gap) = (m.px(20.), m.px(18.), m.px(12.));
        let w = m.px(440.).min(m.w as i32 - 2 * m.px(12.));
        let inner = w - 2 * pad_x;
        let head_h = (line_h(tpx(cx, 17.)) as i32 + m.px(2.) + lh).max(m.px(24.));
        let file_h = 2 * m.px(12.) + lh + m.px(9.) + m.px(6.);
        let figures_h = m.px(10.) + 2 * (m.px(9.) + lh);
        let button_h = m.px(36.);
        let h = 2 * pad_y + head_h + file_h + figures_h + button_h + 3 * gap + m.px(2.);
        let r = place(cx, w, h);
        card(f, cx, r)?;
        let (x, mut y) = (r.x() + pad_x, r.y() + pad_y);
        let svg = if self.cut {
            icons::SCISSORS
        } else {
            icons::COPY
        };
        head(
            f,
            cx,
            Icon::Svg(svg),
            t.highlight_bg,
            &tx.title,
            &self.from,
            &self.to,
            (x, y, inner),
        )?;
        y += head_h + gap;
        // The file being written.
        let fr = Rect::new(x, y, inner as u32, file_h as u32);
        inset(f, cx, fr, 12. * m.scale)?;
        let (fx, fw) = (x + m.px(14.), inner - 2 * m.px(14.));
        let fy = y + m.px(12.);
        let mono = style(Face::Mono, small, t.text_secondary);
        let pw = text_right(f, &tx.file_pair, mono, fx + fw, fy, lh)?;
        let name_st = style(Face::Semibold, small, t.text);
        let name = fit(f, &tx.current, name_st, fw - pw - m.px(12.));
        text_at(f, &name, name_st, fx, fy, lh)?;
        let by = fy + lh + m.px(9.);
        bar(
            f,
            cx,
            Rect::new(fx, by, fw as u32, m.px(6.) as u32),
            tx.file_frac,
        )?;
        y += file_h + gap;
        // The whole paste.
        let (gx, gw) = (x + m.px(2.), inner - 2 * m.px(2.));
        bar(
            f,
            cx,
            Rect::new(gx, y, gw as u32, m.px(10.) as u32),
            tx.frac,
        )?;
        y += m.px(10.) + m.px(9.);
        let lit = style(Face::Semibold, small, t.text);
        let dim = style(Face::Regular, small, t.text_secondary);
        let pw = text_right(f, &tx.pair, mono, gx + gw, y, lh)?;
        let count = fit(f, &tx.count, lit, gw - pw - m.px(12.));
        text_at(f, &count, lit, gx, y, lh)?;
        let cw = f.measure(&count, lit) as i32;
        let pct = fit(f, &tx.pct, dim, gw - pw - m.px(12.) - cw);
        text_at(f, &pct, dim, gx + cw, y, lh)?;
        y += lh + m.px(9.);
        let ew = text_right(f, &tx.eta, dim, gx + gw, y, lh)?;
        let speed = fit(f, &tx.speed, mono, gw - ew - m.px(12.));
        text_at(f, &speed, mono, gx, y, lh)?;
        y += lh + gap + m.px(2.);
        // Cancelar (B).
        let label = cx.t(if self.cancelling {
            "arquivos.prog_cancelling"
        } else {
            "arquivos.hint_cancel"
        });
        let bst = style(Face::Semibold, small, t.text);
        let gwid = chrome::glyph_w(f, cx, Hint::B);
        let lw = f.measure(&label, bst) as i32;
        let bw = (m.px(14.) * 2 + gwid + m.px(8.) + lw).min(inner);
        let br = Rect::new(x + inner - bw, y, bw as u32, button_h as u32);
        f.fill(br, 10. * m.scale, white(0x14))?;
        let mid = y + button_h / 2;
        chrome::glyph_keyed(f, cx, Hint::B, br.x() + m.px(14.), mid, false, m.key_h)?;
        let lx = br.x() + m.px(14.) + gwid + m.px(8.);
        let label = fit(f, &label, bst, br.right() - m.px(14.) - lx);
        text_at(f, &label, bst, lx, mid - lh / 2, lh)?;
        Ok(())
    }
}

impl Screen for TransferScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40e
    }

    fn input(&mut self, b: Button, _cx: &mut Cx) -> Nav {
        if b == Button::B && !self.cancelling {
            self.dirty = true;
            self.cancelling = true;
            self.a.borrow().cancel_paste();
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        if !self.shown() {
            // The first 150 ms: the panes as they were.
            self.under.draw(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        self.under.draw_under(f, cx)?;
        let m = &cx.m;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., cx.theme.scrim)?;
        self.draw_dialog(f, cx)?;
        chrome::footer_with(f, cx, PROGRESS_HINTS, false)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        PROGRESS_HINTS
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
        if !a.busy() && !a.loading() {
            return None;
        }
        let show = self.started + MODAL_AFTER;
        let next = Instant::now() + POLL_EVERY;
        Some(if Instant::now() < show {
            show.min(next)
        } else {
            next
        })
    }

    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        let mut a = self.a.borrow_mut();
        if a.leaving() {
            return Nav::Pop;
        }
        a.tick();
        if a.pose.progress.is_some() {
            return Nav::Stay;
        }
        if !a.transfer_running() {
            // Ended: the panes beneath say how.
            return Nav::Pop;
        }
        // A question still up after S40f answered or cancelled it is not
        // asked twice (`question_once`).
        if !self.cancelling && a.question_once(is_asking) {
            drop(a);
            self.dirty = true;
            _cx.pending = Some(Open::Arquivos(Shared(Rc::clone(&self.a))));
            return Nav::Push(ScreenId::S40f);
        }
        if self.started.elapsed() >= MODAL_AFTER {
            self.dirty = true;
        }
        Nav::Stay
    }
}

// ---------------------------------------------------------------- S40f

/// S40f's three answers, in the mock-up's order.
const CHOICES: [Choice; 3] = [Choice::Replace, Choice::KeepBoth, Choice::Skip];

/// What S40f shows, made once: the question does not change.
struct Asked {
    q: Option<Question>,
    title: String,
    sub: String,
    incoming: [String; 3],
    existing: [String; 3],
    buttons: [String; 3],
    keep: String,
    /// "Aplicar a todos" and "(3 restantes)".
    all_label: String,
    all: String,
    remaining: u32,
}

pub struct ConflictScreen {
    a: Rc<RefCell<Arquivos>>,
    under: PanesScreen,
    asked: Asked,
    focus: usize,
    all: bool,
    dirty: bool,
}

impl ConflictScreen {
    /// The question the paste running in `a` waits on (none: the screen
    /// pops at its first poll).
    pub fn open(cx: &Cx, a: Rc<RefCell<Arquivos>>) -> Self {
        let q = a.borrow().paste_question();
        let asked = Self::texts(cx, &a.borrow(), q);
        ConflictScreen {
            under: PanesScreen::on(Rc::clone(&a)),
            a,
            asked,
            focus: 1,
            all: false,
            dirty: true,
        }
    }

    /// S40f as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        let a = take_shared(cx, false);
        Self::open(cx, a)
    }

    fn texts(cx: &Cx, a: &Arquivos, q: Option<Question>) -> Asked {
        let name = q
            .as_ref()
            .map(|q| q.name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = q
            .as_ref()
            .and_then(|q| q.dest.parent())
            .map(|d| a.shown_path(d).join("/"))
            .unwrap_or_default();
        let facts = |caption: &str, f: Option<&ops::Facts>| {
            [
                cx.t(caption),
                f.map(|f| size_text(cx, f.size)).unwrap_or_default(),
                f.map(|f| when_text(cx, f.modified)).unwrap_or_default(),
            ]
        };
        let dirs = q.as_ref().is_some_and(|q| q.incoming.dir && q.existing.dir);
        let remaining = q.as_ref().map_or(0, |q| q.remaining);
        let keep = q
            .as_ref()
            .and_then(|q| q.keep.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Asked {
            title: cx.t("arquivos.conflict_title"),
            sub: format!("{name} · {folder}"),
            incoming: facts(
                "arquivos.conflict_incoming",
                q.as_ref().map(|q| &q.incoming),
            ),
            existing: facts(
                "arquivos.conflict_existing",
                q.as_ref().map(|q| &q.existing),
            ),
            buttons: [
                cx.t(if dirs {
                    "arquivos.conflict_merge"
                } else {
                    "arquivos.conflict_replace"
                }),
                cx.t("arquivos.conflict_keep"),
                cx.t("arquivos.conflict_skip"),
            ],
            keep,
            all_label: cx.t("arquivos.conflict_all"),
            all: cx.i18n.plural(
                "arquivos.conflict_left",
                f64::from(remaining),
                &[("count", &remaining.to_string())],
            ),
            remaining,
            q,
        }
    }

    pub fn title(&self) -> &str {
        &self.asked.title
    }

    /// Substituir (or Mesclar), Manter os dois, Pular.
    pub fn buttons(&self) -> &[String] {
        &self.asked.buttons
    }

    /// The name Manter os dois gives the copy.
    pub fn keep_name(&self) -> &str {
        &self.asked.keep
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    /// "Aplicar a todos" is on.
    pub fn apply_all(&self) -> bool {
        self.all
    }

    /// "Aplicar a todos (3 restantes)".
    pub fn all_text(&self) -> String {
        format!("{} {}", self.asked.all_label, self.asked.all)
    }

    fn hints_for(&self) -> &'static [(Hint, &'static str)] {
        if self.asked.remaining > 0 {
            CONFLICT_HINTS
        } else {
            CONFLICT_HINTS_LAST
        }
    }

    fn answer(&mut self) -> Nav {
        let choice = CHOICES[self.focus.min(2)];
        if let Some(job) = self.a.borrow().paste_job() {
            job.answer(choice, self.all);
        }
        Nav::Pop
    }

    fn draw_dialog(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        let small = m.small_px;
        let lh = line_h(small) as i32;
        let (pad_x, pad_y, gap) = (m.px(20.), m.px(18.), m.px(12.));
        let w = m.px(420.).min(m.w as i32 - 2 * m.px(12.));
        let inner = w - 2 * pad_x;
        let head_h = (line_h(tpx(cx, 17.)) as i32 + m.px(2.) + lh).max(m.px(24.));
        let facts_h = 2 * m.px(9.) + 3 * lh + 2 * m.px(3.);
        let one_h = m.px(38.).max(lh + m.px(12.));
        let two_h = m.px(46.).max(2 * lh + m.px(8.));
        let buttons_h = 2 * one_h + two_h + 2 * m.px(5.);
        let more = self.asked.remaining > 0;
        let toggle_h = if more { m.px(22.).max(lh) } else { 0 };
        let gaps = if more { 3 } else { 2 };
        let h = 2 * pad_y + head_h + facts_h + buttons_h + toggle_h + gaps * gap;
        let r = place(cx, w, h);
        card(f, cx, r)?;
        let (x, mut y) = (r.x() + pad_x, r.y() + pad_y);
        head(
            f,
            cx,
            Icon::Glyph(Glyph::Alert),
            t.warning,
            &self.asked.title,
            &self.asked.sub,
            "",
            (x, y, inner),
        )?;
        y += head_h + gap;
        // O QUE CHEGA, O QUE ESTÁ LÁ.
        let bw = (inner - m.px(8.)) / 2;
        for (n, lines) in [&self.asked.incoming, &self.asked.existing]
            .into_iter()
            .enumerate()
        {
            let bx = x + n as i32 * (bw + m.px(8.));
            inset(
                f,
                cx,
                Rect::new(bx, y, bw as u32, facts_h as u32),
                10. * m.scale,
            )?;
            let (lx, room) = (bx + m.px(12.), bw - 2 * m.px(12.));
            let caption = Style {
                tracking: (0.06 * f32::from(small) * 64.).round() as i16,
                ..style(Face::Regular, small, t.muted)
            };
            let sts = [
                caption,
                style(Face::Semibold, small, t.text),
                style(Face::Mono, small, t.text_secondary),
            ];
            let mut ly = y + m.px(9.);
            for (line, st) in lines.iter().zip(sts) {
                let line = fit(f, line, st, room);
                text_at(f, &line, st, lx, ly, lh)?;
                ly += lh + m.px(3.);
            }
        }
        y += facts_h + gap;
        // The answers.
        for (n, label) in self.asked.buttons.iter().enumerate() {
            let keep = n == 1;
            let bh = if keep { two_h } else { one_h };
            let br = Rect::new(x, y, inner as u32, bh as u32);
            let radius = 10. * m.scale;
            let on = n == self.focus;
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
                (t.text, t.text_secondary)
            };
            let (lx, room) = (x + m.px(12.), inner - 2 * m.px(12.));
            let st = style(Face::Semibold, small, ink);
            let label = fit(f, label, st, room);
            if keep && !self.asked.keep.is_empty() {
                let top = y + (bh - 2 * lh) / 2;
                text_at(f, &label, st, lx, top, lh)?;
                let sst = style(Face::Regular, small, sub_ink);
                let sub = fit(f, &self.asked.keep, sst, room);
                text_at(f, &sub, sst, lx, top + lh, lh)?;
            } else {
                text_at(f, &label, st, lx, y + (bh - lh) / 2, lh)?;
            }
            y += bh + m.px(5.);
        }
        if more {
            y += gap - m.px(5.);
            let mid = y + toggle_h / 2;
            let cb = m.px(18.);
            let c = Rect::new(x + m.px(2.), mid - cb / 2, cb as u32, cb as u32);
            if self.all {
                f.fill(c, 5. * m.scale, t.highlight_bg)?;
                f.icon(
                    Glyph::Check,
                    ui::square(c.center().x(), c.center().y(), m.px(12.)),
                    t.highlight_text,
                )?;
            } else {
                f.panel(
                    c,
                    5. * m.scale,
                    (Rgba { a: 0, ..t.border }, t.text_secondary, None),
                )?;
            }
            let gw = chrome::glyph_w(f, cx, Hint::X);
            let end = x + inner - m.px(2.);
            chrome::glyph_keyed(f, cx, Hint::X, end - gw, mid, false, m.key_h)?;
            let lx = c.right() + m.px(10.);
            let room = end - gw - m.px(10.) - lx;
            let st = style(Face::Regular, small, t.text);
            let label = format!("{} ", self.asked.all_label);
            let label_fit = fit(f, &label, st, room);
            text_at(f, &label_fit, st, lx, mid - lh / 2, lh)?;
            let used = f.measure(&label_fit, st) as i32;
            let dim = style(Face::Regular, small, t.muted);
            let left = fit(f, &self.asked.all, dim, room - used);
            text_at(f, &left, dim, lx + used, mid - lh / 2, lh)?;
        }
        Ok(())
    }
}

impl Screen for ConflictScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40f
    }

    fn input(&mut self, b: Button, _cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::Up => self.focus = self.focus.saturating_sub(1),
            Button::Down => self.focus = (self.focus + 1).min(CHOICES.len() - 1),
            Button::X if self.asked.remaining > 0 => self.all = !self.all,
            Button::A => return self.answer(),
            Button::B => {
                self.a.borrow().cancel_paste();
                return Nav::Pop;
            }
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
        chrome::footer_with(f, cx, self.hints_for(), false)?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        self.hints_for()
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
        self.a.borrow().busy().then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        let mut a = self.a.borrow_mut();
        if a.leaving() {
            return Nav::Pop;
        }
        a.tick();
        if a.pose.question.is_some() {
            return Nav::Stay;
        }
        // Nothing asked any more (the job ended or was cancelled).
        if self.asked.q.is_none() || a.paste_job().is_none_or(|j| j.question().is_none()) {
            return Nav::Pop;
        }
        Nav::Stay
    }
}
