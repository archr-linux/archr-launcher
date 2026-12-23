//! S40a, the two panes (`docs/arquivos/maquetes/Arquivos-paineis.dc.html`):
//! the header (where Arquivos was opened from, the clock and battery), two
//! panes side by side, each with its path bar ("N itens", a lock on a folder
//! that cannot be written into) and its lines (icon, name, size), the
//! unfocused one at 60 % ink, and the footer with the selection's status at
//! its left.
//!
//! Nothing here touches the disk: the panes are listed by [`Arquivos`] on
//! its workers, and a frame draws only the lines that fit. The texts a frame
//! shows (crumb, path bars, counts, sizes, the status) are made when what
//! they say changes ([`Pane::gen`], [`Pane::marks_gen`]), not every frame.
use super::output::{self, RunAsk};
use super::{size_text, Arquivos, Event, Pane, Shared};
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style, white};
use crate::files::{self, Entry, Kind};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::screens::files::{open_file, tile};
use crate::screens::ui::{self, Icon};
use crate::screens::{icons, Open, REGISTERED};
use archr_ui::kit::{Align, Face, Glyph, Rgba, Style};
use sdl2::rect::Rect;
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The mock-up's footer.
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_open"),
    (Hint::X, "arquivos.hint_select"),
    (Hint::Y, "arquivos.hint_actions"),
    (Hint::L1R1, "arquivos.hint_panel"),
    (Hint::B, "arquivos.hint_back"),
];

/// How often the screen looks for a worker's answer while one works.
const POLL_EVERY: Duration = Duration::from_millis(90);

/// The ink of the pane without the focus (60 %).
fn dim(c: Rgba, focused: bool) -> Rgba {
    if focused {
        c
    } else {
        Rgba {
            a: (u16::from(c.a) * 6 / 10) as u8,
            ..c
        }
    }
}

/// The Arquivos handed over in `cx.pending`, or a new one.
pub(crate) fn take_shared(cx: &mut Cx, standalone: bool) -> Rc<RefCell<Arquivos>> {
    match cx.pending.take() {
        Some(Open::Arquivos(Shared(a))) => a,
        other => {
            cx.pending = other;
            Arquivos::open(cx, standalone).shared()
        }
    }
}

/// The header's crumb: "Módulos" from the launcher, "Archer Player" from
/// the player.
pub(crate) fn crumb_text(cx: &Cx, standalone: bool) -> String {
    cx.t(if standalone {
        "arquivos.crumb_modules"
    } else {
        "arquivos.crumb_player"
    })
}

/// "1 selecionado · 4,0 MB" for the focused pane; None when nothing is
/// marked.
fn status_text(cx: &Cx, a: &Arquivos) -> Option<String> {
    let p = &a.panes[a.focus];
    let n = p.marked.len();
    (n > 0).then(|| {
        cx.i18n.plural(
            "arquivos.selected",
            n as f64,
            &[
                ("count", &n.to_string()),
                ("size", &size_text(cx, p.marked_bytes())),
            ],
        )
    })
}

/// A pane's texts, made again when its listing changes.
#[derive(Default)]
struct PaneTexts {
    /// The [`Pane::gen`] they were made for.
    gen: Option<u64>,
    /// "9 itens".
    count: String,
    /// Each line's size ("4,0 MB"), by the listing's index.
    sizes: Vec<Option<String>>,
    /// The path bar's text for (gen, room).
    path: Option<(u64, i32, String)>,
}

/// The screen's fixed texts, for the language they were made in.
#[derive(Default)]
struct Texts {
    lang: String,
    crumb: String,
    title: String,
    /// (screen width, where the footer's hints start).
    hints_left: Option<(u32, i32)>,
    /// (pane, marks_gen, the status).
    status: Option<(usize, u64, Option<String>)>,
}

pub struct PanesScreen {
    pub(crate) a: Rc<RefCell<Arquivos>>,
    dirty: bool,
    texts: Texts,
    panes: [PaneTexts; 2],
    /// Drawn beneath a modal: no footer, status or toast.
    under: bool,
    /// The question A on a script or a program asks.
    ask: Option<RunAsk>,
}

impl PanesScreen {
    /// The panes on the saved folders (`standalone`: opened by the
    /// launcher).
    pub fn open(cx: &mut Cx, standalone: bool) -> Self {
        Self::on(Arquivos::open(cx, standalone).shared())
    }

    /// The panes of an Arquivos another screen holds too.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        PanesScreen {
            a,
            dirty: true,
            texts: Texts::default(),
            panes: Default::default(),
            under: false,
            ask: None,
        }
    }

    /// S40a as `screens::build` makes it: the Arquivos handed over (the
    /// launcher's, the mock-up's capture), or the player's own.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    pub fn shared(&self) -> Rc<RefCell<Arquivos>> {
        Rc::clone(&self.a)
    }

    pub fn crumb(&self, cx: &Cx) -> String {
        crumb_text(cx, self.a.borrow().standalone)
    }

    /// The footer's status: "1 selecionado · 4,0 MB" for the focused pane;
    /// None when nothing is marked.
    pub fn status(&self, cx: &Cx) -> Option<String> {
        let a = self.a.borrow();
        status_text(cx, &a)
    }

    /// Marks every listed entry of the focused pane (the actions' "Selecionar
    /// tudo"); a listing cut at [`files::MAX_ENTRIES`] says only those were.
    pub fn select_all(&mut self, cx: &mut Cx) {
        self.dirty = true;
        let truncated = {
            let mut a = self.a.borrow_mut();
            let focus = a.focus;
            a.select_all(focus)
        };
        if truncated {
            cx.say(cx.i18n.format(
                "arquivos.select_all_truncated",
                &[("count", &files::MAX_ENTRIES.to_string())],
            ));
        }
    }

    /// The panes as a modal over them shows them: no footer, status or
    /// toast (the modal draws its own).
    pub(crate) fn draw_under(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.under = true;
        let r = self.draw(f, cx);
        self.under = false;
        r
    }

    /// Pushes `id` with this Arquivos handed over.
    fn push(&self, cx: &mut Cx, id: ScreenId) -> Nav {
        cx.pending = Some(Open::Arquivos(Shared(Rc::clone(&self.a))));
        Nav::Push(id)
    }

    /// [`Self::push`] once `id`'s task has built it; nothing before.
    fn push_built(&self, cx: &mut Cx, id: ScreenId) -> Nav {
        if REGISTERED.contains(&id) {
            self.push(cx, id)
        } else {
            Nav::Stay
        }
    }

    /// The run question's lines while it shows (A on a script or a
    /// program).
    pub fn run_menu(&self, cx: &Cx) -> Option<Vec<String>> {
        self.ask.as_ref().map(|q| q.labels(cx))
    }

    /// A, by the focused entry's kind: a folder is entered; a text opens
    /// in the editor (S40h, or S40m first for a system file); a script or
    /// a program asks how to run it; an archive, a media list, a song or a
    /// video open as S16 opens them ([`open_file`]); anything else opens
    /// its properties (S40i).
    fn open_entry(&mut self, cx: &mut Cx) -> Nav {
        enum Then {
            Stay,
            Push(ScreenId),
        }
        let then = {
            let mut a = self.a.borrow_mut();
            let focus = a.focus;
            let Some(e) = a.panes[focus].focused() else {
                return Nav::Stay;
            };
            let path = e.path.clone();
            match e.kind {
                Kind::Dir => {
                    a.go(focus, path, None);
                    Then::Stay
                }
                Kind::Text => Then::Push(a.edit(path)),
                Kind::Script | Kind::Exec => {
                    self.ask = output::offer(cx, e);
                    Then::Stay
                }
                Kind::Archive | Kind::Playlist | Kind::Station | Kind::Audio | Kind::Video => {
                    let around: Vec<&Entry> = a.panes[focus].listing.entries.iter().collect();
                    return open_file(cx, e, &around);
                }
                Kind::Pdf | Kind::Image | Kind::Other => {
                    a.ask_props(vec![path]);
                    a.act.perms = false;
                    Then::Push(ScreenId::S40i)
                }
            }
        };
        match then {
            Then::Stay => Nav::Stay,
            Then::Push(id) => self.push(cx, id),
        }
    }

    /// B: the parent folder, the focus on the folder left; Locais at a
    /// Locais root.
    fn up(&mut self, cx: &mut Cx) -> Nav {
        let parent = {
            let mut a = self.a.borrow_mut();
            let focus = a.focus;
            let dir = a.panes[focus].dir.clone();
            match dir.parent().filter(|_| !a.is_root(&dir)) {
                Some(parent) => {
                    a.go(focus, parent.to_path_buf(), Some(dir.clone()));
                    true
                }
                None => false,
            }
        };
        if parent {
            Nav::Stay
        } else {
            self.push(cx, ScreenId::S40b)
        }
    }
}

impl Screen for PanesScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40a
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if let Some(q) = self.ask.as_mut() {
            let nav = q.input(b, cx, &self.a);
            if nav.is_some() {
                self.ask = None;
            }
            return nav.unwrap_or(Nav::Stay);
        }
        match b {
            Button::Up | Button::Down => {
                let mut a = self.a.borrow_mut();
                let focus = a.focus;
                let p = &mut a.panes[focus];
                let len = p.listing.entries.len();
                p.scroll.step(len, if b == Button::Up { -1 } else { 1 });
            }
            Button::L => self.a.borrow_mut().focus = 0,
            Button::R => self.a.borrow_mut().focus = 1,
            Button::A => return self.open_entry(cx),
            Button::X => {
                let mut a = self.a.borrow_mut();
                let focus = a.focus;
                a.toggle_mark(focus);
            }
            Button::Y => return self.push_built(cx, ScreenId::S40c),
            Button::B => return self.up(cx),
            Button::Select => return self.push_built(cx, ScreenId::S40k),
            Button::Start => return self.push_built(cx, ScreenId::S40l),
            _ => {}
        }
        Nav::Stay
    }

    fn trigger(&mut self, t: Trigger, _cx: &mut Cx) -> Nav {
        if self.ask.is_some() {
            return Nav::Stay;
        }
        let mut a = self.a.borrow_mut();
        let focus = a.focus;
        let p = &mut a.panes[focus];
        let last = p.listing.entries.len().saturating_sub(1);
        p.scroll.focus = match t {
            Trigger::L2 => p.scroll.focus.saturating_sub(files::JUMP),
            Trigger::R2 => (p.scroll.focus + files::JUMP).min(last),
        };
        self.dirty = true;
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        if let Some(mut q) = self.ask.take() {
            // The panes beneath, then the question over them.
            let r = self.draw_under(f, cx).and_then(|()| q.draw(f, cx));
            self.ask = Some(q);
            r?;
            return ui::toast(f, cx);
        }
        let m = &cx.m;
        let lang = cx.i18n.language();
        if self.texts.lang != lang {
            self.texts = Texts {
                lang: lang.to_owned(),
                crumb: self.crumb(cx),
                title: cx.t("arquivos.title"),
                ..Texts::default()
            };
            self.panes = Default::default();
        }
        chrome::top_bar(f, cx, Some(&self.texts.crumb), &self.texts.title)?;
        // The status, made again when the marks (or the focused pane) change.
        {
            let a = self.a.borrow();
            let key = (a.focus, a.panes[a.focus].marks_gen);
            if self.texts.status.as_ref().map(|(p, g, _)| (*p, *g)) != Some(key) {
                self.texts.status = Some((key.0, key.1, status_text(cx, &a)));
            }
        }
        let hints_left = match self.texts.hints_left {
            Some((w, left)) if w == m.w => left,
            _ => {
                let left = chrome::hints_left(f, cx, HINTS);
                self.texts.hints_left = Some((m.w, left));
                left
            }
        };
        let status = self
            .texts
            .status
            .as_ref()
            .and_then(|(_, _, s)| s.as_deref())
            .filter(|_| !self.under);
        let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let lh = line_h(st.size) as i32;
        let foot = m.h as i32 - m.foot_h;
        // The status at the footer's left, or on a line of its own above
        // the footer when the hints leave it no room.
        let status_at = status.map(|s| {
            let w = f.measure(s, st) as i32;
            if m.pad + w + m.px(8.) <= hints_left {
                (m.pad, foot + m.foot_h / 2 - lh / 2, w)
            } else {
                (m.px(12.), foot - lh - m.px(4.), w)
            }
        });
        let top = m.top_h + m.px(6.);
        let mut bottom = foot - m.px(10.);
        if let Some((_, y, _)) = status_at.filter(|(_, y, _)| *y < foot) {
            bottom = y - m.px(4.);
        }
        // The mock-up's 12 and 8 closed to 6 and 6 (and the lines' insets
        // below): at the theme's smallest text (14 px, the mock-up's 13,
        // rounded up at every scale) the longest names keep their size
        // beside them.
        let (side, gap) = (m.px(6.), m.px(6.));
        let pane_w = (m.w as i32 - 2 * side - gap) / 2;
        let h = (bottom - top).max(1) as u32;
        let rects = [0, 1].map(|n| Rect::new(side + n * (pane_w + gap), top, pane_w as u32, h));
        // The only mutable borrow: the first line in view, for each pane.
        let firsts = {
            let mut a = self.a.borrow_mut();
            let lines = rects.map(|r| lines_in(cx, r));
            [0, 1].map(|n| {
                let p = &mut a.panes[n];
                let len = p.listing.entries.len();
                p.scroll.view(len, 1, lines[n])
            })
        };
        {
            let a = self.a.borrow();
            for n in 0..2 {
                let texts = &mut self.panes[n];
                draw_pane(f, cx, &a.panes[n], texts, rects[n], firsts[n], n == a.focus)?;
            }
        }
        if !self.under {
            chrome::footer_with(f, cx, HINTS, false)?;
            if let (Some(s), Some((x, y, w))) = (status, status_at) {
                f.text(s, st, Rect::new(x, y, w as u32 + 1, lh as u32), Align::Left)?;
            }
            ui::toast(f, cx)?;
        }
        self.dirty = self.a.borrow().loading();
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.ask.is_some() {
            output::ASK_HINTS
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
        self.a.borrow().loading()
    }

    fn wake_at(&self) -> Option<Instant> {
        let a = self.a.borrow();
        // A listing, or an operation of the actions (its end lists the
        // panes again and is said).
        if a.loading() || a.busy() {
            return Some(Instant::now() + POLL_EVERY);
        }
        // The next look at the folders (no frame is drawn for it).
        Some(a.next_look())
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let (was, events) = {
            let mut a = self.a.borrow_mut();
            // B on Locais left Arquivos: back to the screen that opened it.
            if a.leaving() {
                return Nav::Pop;
            }
            let was = a.loading();
            a.tick();
            (was, a.take_events())
        };
        if was || !events.is_empty() {
            self.dirty = true;
        }
        // A paste's or a restore's question no screen above asks any more
        // (S40j left while its restore ran): S40f is opened from here, or
        // the job would wait forever.
        let posed = self.a.borrow().pose.question.is_some();
        if !posed
            && self
                .a
                .borrow_mut()
                .question_once(super::transfer::is_asking)
        {
            self.dirty = true;
            return self.push(cx, ScreenId::S40f);
        }
        let mut nav = Nav::Stay;
        for e in events {
            match e {
                Event::Truncated(_) => cx.say(cx.i18n.format(
                    "arquivos.truncated",
                    &[("count", &files::MAX_ENTRIES.to_string())],
                )),
                Event::Vanished { removed, .. } => {
                    let key = if removed {
                        "arquivos.err_removed"
                    } else {
                        "arquivos.folder_gone"
                    };
                    cx.say(cx.t(key));
                    if matches!(nav, Nav::Stay) {
                        nav = self.push(cx, ScreenId::S40b);
                    }
                }
                Event::Finished => {
                    let done = self.a.borrow_mut().take_finished();
                    if let Some(done) = done {
                        cx.say(super::actions::finished_text(cx, &done));
                    }
                }
            }
        }
        nav
    }
}

/// `text` cut at its end with "…" to fit `room` (nothing when not even the
/// mark fits).
pub(crate) fn fit<'a>(f: &mut Frame, text: &'a str, st: Style, room: i32) -> Cow<'a, str> {
    if f.measure(text, st) as i32 <= room {
        return Cow::Borrowed(text);
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    // The longest start that fits with the mark.
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().chain(['…'].iter()).collect();
        if f.measure(&s, st) as i32 <= room {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        return Cow::Borrowed("");
    }
    Cow::Owned(chars[..lo].iter().chain(['…'].iter()).collect())
}

/// The path bar's text: "roms / snes", its first folders giving way to
/// "…" when it does not fit `room`.
fn path_text(f: &mut Frame, parts: &[String], st: Style, room: i32) -> String {
    let whole = parts.join(" / ");
    if f.measure(&whole, st) as i32 <= room || parts.len() < 2 {
        return fit(f, &whole, st, room).into_owned();
    }
    for from in 1..parts.len() {
        let s = format!("… / {}", parts[from..].join(" / "));
        if f.measure(&s, st) as i32 <= room {
            return s;
        }
    }
    fit(f, parts.last().map_or("", String::as_str), st, room).into_owned()
}

/// The lines a pane in `rect` shows.
pub(crate) fn lines_in(cx: &Cx, rect: Rect) -> usize {
    let m = &cx.m;
    let inset = m.px(3.);
    let room = rect.height() as i32 - m.px(34.) - 2 * inset;
    let pitch = m.px(30.) + m.px(2.);
    ((room + m.px(2.)) / pitch).max(1) as usize
}

/// A line's icon: the mock-up's game pad for a game under the ROM folders,
/// else the kind's (S16's tiles' icons).
pub(crate) fn line_icon(cx: &Cx, kind: Kind, roms: bool) -> Icon {
    match kind {
        Kind::Other if roms => Icon::Svg(icons::GAMEPAD_2),
        Kind::Dir => Icon::Glyph(Glyph::Folder),
        kind => tile(cx, kind).0,
    }
}

/// One pane in `rect`, its lines from `first`; `t` its texts (made again
/// here when the pane changed).
fn draw_pane(
    f: &mut Frame,
    cx: &Cx,
    p: &Pane,
    texts: &mut PaneTexts,
    rect: Rect,
    first: usize,
    focused: bool,
) -> Result<(), String> {
    let m = &cx.m;
    let t = &cx.theme;
    let n = p.listing.entries.len();
    if texts.gen != Some(p.gen) {
        texts.gen = Some(p.gen);
        texts.count = cx
            .i18n
            .plural("arquivos.items", n as f64, &[("count", &n.to_string())]);
        texts.sizes = (0..n)
            .map(|i| p.size_of(i).map(|b| size_text(cx, b)))
            .collect();
    }
    let (fill, border, light) = glass(cx);
    let border = if focused { t.highlight_bg } else { border };
    f.panel(rect, m.r_item, (fill, border, light))?;
    // The path bar.
    let head_h = m.px(34.);
    let mid = rect.y() + head_h / 2;
    let pad = m.px(12.);
    let icon = m.px(15.);
    let mut x = rect.x() + pad;
    let ink = dim(if focused { t.text } else { t.text_secondary }, focused);
    f.icon(Glyph::Folder, ui::square(x + icon / 2, mid, icon), ink)?;
    x += icon + m.px(8.);
    let count_st = style(Face::Regular, m.small_px, dim(t.muted, focused));
    let count_w = f.measure(&texts.count, count_st) as i32;
    let right = rect.right() - pad;
    let lock_w = if p.lock { icon + m.px(6.) } else { 0 };
    let path_st = style(Face::Semibold, m.small_px, ink);
    let room = right - count_w - m.px(8.) - lock_w - x;
    if texts.path.as_ref().map(|(g, r, _)| (*g, *r)) != Some((p.gen, room)) {
        texts.path = Some((p.gen, room, path_text(f, &p.parts, path_st, room)));
    }
    let shown = texts.path.as_ref().map_or("", |(_, _, s)| s.as_str());
    let lh = line_h(m.small_px) as i32;
    if !shown.is_empty() {
        let w = f.measure(shown, path_st) as i32;
        f.text(
            shown,
            path_st,
            Rect::new(x, mid - lh / 2, w as u32 + 1, lh as u32),
            Align::Left,
        )?;
        x += w + m.px(6.);
    }
    if p.lock {
        f.icon(Glyph::Lock, ui::square(x + icon / 2, mid, icon), ink)?;
    }
    f.text(
        &texts.count,
        count_st,
        Rect::new(right - count_w, mid - lh / 2, count_w as u32 + 1, lh as u32),
        Align::Left,
    )?;
    let line = (m.scale.round() as u32).max(1);
    f.fill(
        Rect::new(rect.x() + 1, rect.y() + head_h, rect.width() - 2, line),
        0.,
        t.border,
    )?;
    // The lines.
    let inset = m.px(3.);
    let top = rect.y() + head_h + inset;
    let bottom = rect.bottom() - inset;
    let row_h = m.px(30.);
    let pitch = row_h + m.px(2.);
    let x0 = rect.x() + inset;
    let w = rect.width() as i32 - 2 * inset;
    if n == 0 {
        if p.loading() {
            return Ok(());
        }
        let key = if p.failed {
            "arquivos.unreadable"
        } else {
            "arquivos.empty"
        };
        let st = style(Face::Regular, m.small_px, dim(t.text_secondary, focused));
        let said = cx.t(key);
        let text = fit(f, &said, st, w);
        let tw = f.measure(&text, st) as i32;
        return f.text(
            &text,
            st,
            Rect::new(
                x0 + (w - tw) / 2,
                (top + bottom) / 2 - lh / 2,
                tw as u32 + 1,
                lh as u32,
            ),
            Align::Left,
        );
    }
    let rows = first..n.min(first + lines_in(cx, rect));
    let size_st = |ink| style(Face::Regular, m.small_px, ink);
    let lead = m.px(16.);
    // The space before the icon, after the size, between them and the name.
    let (in_pad, end_pad, in_gap) = (m.px(6.), m.px(4.), m.px(6.));
    let name_face = |i: usize| {
        if focused && i == p.scroll.focus {
            Face::Semibold
        } else {
            Face::Regular
        }
    };
    // Sizes show when every line in view keeps its whole name beside its
    // size; a narrow pane gives the room to the names.
    let name_room = w - in_pad - end_pad - lead - in_gap;
    let with_sizes = rows.clone().all(|i| {
        let sw = texts.sizes[i]
            .as_ref()
            .map_or(0, |s| f.measure(s, size_st(t.text)) as i32 + in_gap);
        let st = style(name_face(i), m.small_px, t.text);
        f.measure(&p.listing.entries[i].name, st) as i32 <= name_room - sw
    });
    let mut y = top;
    for i in rows {
        let e = &p.listing.entries[i];
        let r = Rect::new(x0, y, w as u32, row_h as u32);
        let cursor = i == p.scroll.focus;
        let marked = p.marked.contains(&e.path);
        let lit = cursor && focused;
        if lit {
            f.fill(r, 8. * m.scale, t.highlight_bg)?;
        } else if marked {
            f.fill(
                r,
                8. * m.scale,
                dim(
                    Rgba {
                        a: 0x33,
                        ..t.highlight_bg
                    },
                    focused,
                ),
            )?;
        } else if cursor {
            f.fill(r, 8. * m.scale, white(0x14))?;
        }
        let (text_ink, size_ink) = if lit {
            (
                t.highlight_text,
                Rgba {
                    a: 0xD0,
                    ..t.highlight_text
                },
            )
        } else {
            (dim(t.text, focused), dim(t.text_secondary, focused))
        };
        let rmid = y + row_h / 2;
        let mut x = x0 + in_pad;
        let at = ui::square(x + lead / 2, rmid, lead);
        if marked && !lit {
            f.fill(at, 5. * m.scale, dim(t.highlight_bg, focused))?;
            let c = m.px(12.);
            f.icon(
                Glyph::Check,
                ui::square(x + lead / 2, rmid, c),
                dim(white(0xFF), focused),
            )?;
        } else {
            let ink = if lit {
                t.highlight_text
            } else {
                dim(t.text_secondary, focused)
            };
            ui::icon(f, line_icon(cx, e.kind, p.roms), at, ink)?;
        }
        x += lead + in_gap;
        let mut room = x0 + w - end_pad - x;
        if let Some(s) = texts.sizes[i].as_deref().filter(|_| with_sizes) {
            let sst = size_st(size_ink);
            let sw = f.measure(s, sst) as i32;
            let sr = x0 + w - end_pad;
            f.text(
                s,
                sst,
                Rect::new(sr - sw, rmid - lh / 2, sw as u32 + 1, lh as u32),
                Align::Left,
            )?;
            room -= sw + in_gap;
        }
        let nst = style(name_face(i), m.small_px, text_ink);
        let name = fit(f, &e.name, nst, room);
        if !name.is_empty() {
            let nw = f.measure(&name, nst) as i32;
            f.text(
                &name,
                nst,
                Rect::new(x, rmid - lh / 2, nw as u32 + 1, lh as u32),
                Align::Left,
            )?;
        }
        y += pitch;
    }
    Ok(())
}
