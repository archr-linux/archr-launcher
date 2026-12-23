//! S40k, the search (no mock-up: S40a's pane at the full width). SELECT on
//! the panes opens the keyboard (`Mode::Search`) over them; a word submitted
//! starts [`files::search::search_job`] under the focused pane's folder, and
//! the hits stream in as rows: the name, the folder relative to the folder
//! searched, the size. The footer says "Buscando…", then how many were
//! found (and that the walk stopped at the limit). A opens the hit's folder
//! in the focused pane with the hit focused; B stops the walk and goes back.
//!
//! The walk is on its own thread ([`files::search`]); a poll takes only the
//! hits that came since the last one (`hits_since`), so a frame never
//! copies the list. Dropping the screen drops the job, which stops it.
use super::panes::{crumb_text, fit, line_icon, lines_in, take_shared};
use super::{size_text, Arquivos, PanesScreen};
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style};
use crate::files::search::{search_job, SearchJob, MAX_HITS};
use crate::files::Entry;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::screens::files::NAME_HINTS;
use crate::screens::ui::{self, Scroll};
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Align, Face, Glyph, Keyboard, Rgba};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How often the screen looks for new hits while the walk runs.
const POLL_EVERY: Duration = Duration::from_millis(90);

/// The results' footer.
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_open_folder"),
    (Hint::Select, "arquivos.hint_search"),
    (Hint::B, "arquivos.hint_back"),
];

/// The mock-up-less posing of the captures: a word and the hits it found
/// (nothing is searched).
#[derive(Default)]
pub struct Pose {
    posed: Option<(String, Vec<Entry>)>,
}

impl Arquivos {
    /// The hits S40k shows in place of a walk (captures only).
    pub fn pose_search(&mut self, needle: &str, hits: Vec<Entry>) {
        self.search_pose.posed = Some((needle.to_owned(), hits));
    }
}

/// A hit as its row shows it.
struct Hit {
    entry: Entry,
    /// The folder relative to the root searched ("" at the root).
    folder: String,
    /// "4,0 MB" (a folder has none).
    size: Option<String>,
}

pub struct SearchScreen {
    a: Rc<RefCell<Arquivos>>,
    under: PanesScreen,
    kb: Keyboard,
    /// The keyboard is up (else the results).
    typing: bool,
    /// The folder searched, and how the title names it ("roms/snes").
    root: PathBuf,
    place: String,
    /// The word searched, as typed.
    needle: String,
    /// The folder is under the ROM folders (games get the game pad).
    roms: bool,
    job: Option<SearchJob>,
    hits: Vec<Hit>,
    /// The walk is over and every hit is in.
    finished: bool,
    scroll: Scroll,
    /// The footer's text and what it was made for (lang, hits, state).
    footer: Option<((String, usize, bool, bool), String)>,
    dirty: bool,
}

impl SearchScreen {
    /// The keyboard over the panes of `a`, searching under the focused
    /// pane's folder.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        let (root, place, roms) = {
            let a = a.borrow();
            let p = &a.panes[a.focus];
            (p.dir.clone(), place_of(&p.parts), p.roms)
        };
        let mut s = SearchScreen {
            under: PanesScreen::on(Rc::clone(&a)),
            a,
            kb: Keyboard::new(Mode::Search, String::new()),
            typing: true,
            root,
            place,
            needle: String::new(),
            roms,
            job: None,
            hits: Vec::new(),
            finished: false,
            scroll: Scroll::default(),
            footer: None,
            dirty: true,
        };
        s.take_pose();
        s
    }

    /// S40k as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    /// The captures' posed hits, in place of a walk.
    fn take_pose(&mut self) {
        let posed = self.a.borrow_mut().search_pose.posed.take();
        let Some((needle, entries)) = posed else {
            return;
        };
        self.kb = Keyboard::new(Mode::Search, needle.clone());
        self.needle = needle;
        self.typing = false;
        self.finished = true;
        self.hits = entries.into_iter().map(|e| self.hit(None, e)).collect();
    }

    /// A hit's row (`cx`: its size's text; none: posed, the size is left
    /// for the first draw's language).
    fn hit(&self, cx: Option<&Cx>, entry: Entry) -> Hit {
        let folder = entry
            .path
            .parent()
            .and_then(|d| d.strip_prefix(&self.root).ok())
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        let size = cx
            .filter(|_| entry.kind != crate::files::Kind::Dir)
            .map(|cx| size_text(cx, entry.size));
        Hit {
            entry,
            folder,
            size,
        }
    }

    /// The keyboard is up.
    pub fn typing(&self) -> bool {
        self.typing
    }

    /// What is typed.
    pub fn text(&self) -> &str {
        self.kb.text()
    }

    pub fn keyboard(&self) -> &Keyboard {
        &self.kb
    }

    /// A walk is under way.
    pub fn searching(&self) -> bool {
        self.job.is_some() && !self.finished
    }

    /// A walk exists (running, or over and its hits kept).
    pub fn job_live(&self) -> bool {
        self.job.is_some()
    }

    /// The walk was told to stop.
    pub fn job_cancelled(&self) -> bool {
        self.job.as_ref().is_some_and(SearchJob::cancelled)
    }

    /// The hits' names, in the order they came.
    pub fn names(&self) -> Vec<String> {
        self.hits.iter().map(|h| h.entry.name.clone()).collect()
    }

    /// The hits' folders, relative to the one searched.
    pub fn folders(&self) -> Vec<String> {
        self.hits.iter().map(|h| h.folder.clone()).collect()
    }

    /// The title: `Buscar "x" em roms/snes` (the keyboard's has no word).
    pub fn title(&self, cx: &Cx) -> String {
        if self.typing || self.needle.is_empty() {
            cx.i18n
                .format("arquivos.search_title_kb", &[("folder", &self.place)])
        } else {
            cx.i18n.format(
                "arquivos.search_title",
                &[("needle", &self.needle), ("folder", &self.place)],
            )
        }
    }

    /// The footer's status: "Buscando…", "N encontrados", the same with the
    /// limit when the walk stopped at it, or "Nada encontrado".
    pub fn footer(&self, cx: &Cx) -> String {
        let n = self.hits.len();
        if !self.finished {
            return cx.t("arquivos.search_running");
        }
        if n == 0 {
            return cx.t("arquivos.search_none");
        }
        let count = n.to_string();
        if self.job.as_ref().is_some_and(SearchJob::truncated) {
            cx.i18n.plural(
                "arquivos.search_capped",
                n as f64,
                &[("count", &count), ("max", &MAX_HITS.to_string())],
            )
        } else {
            cx.i18n
                .plural("arquivos.search_found", n as f64, &[("count", &count)])
        }
    }

    /// Starts the walk for `text` (trimmed) under the focused pane's folder;
    /// an empty word keeps the keyboard.
    pub fn submit(&mut self, _cx: &mut Cx, text: &str) -> Nav {
        let needle = text.trim();
        if needle.is_empty() {
            return Nav::Stay;
        }
        let (root, place, roms, hidden) = {
            let a = self.a.borrow();
            let p = &a.panes[a.focus];
            (p.dir.clone(), place_of(&p.parts), p.roms, a.state.hidden)
        };
        if let Some(old) = self.job.take() {
            old.cancel();
        }
        if self.kb.text() != needle {
            self.kb = Keyboard::new(Mode::Search, needle.to_owned());
        }
        self.job = Some(search_job(root.clone(), needle.to_owned(), hidden));
        self.root = root;
        self.place = place;
        self.roms = roms;
        self.needle = needle.to_owned();
        self.hits.clear();
        self.finished = false;
        self.scroll = Scroll::default();
        self.typing = false;
        self.footer = None;
        self.dirty = true;
        Nav::Stay
    }

    /// The keyboard again, the word kept; the walk is stopped.
    fn retype(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel();
            // Kept, cancelled, until the next walk replaces it.
            self.job = Some(job);
        }
        self.finished = true;
        self.typing = true;
    }

    /// A: the hit's folder in the focused pane, the hit focused.
    fn open_hit(&mut self) -> Nav {
        let Some(hit) = self.hits.get(self.scroll.focus) else {
            return Nav::Stay;
        };
        let Some(dir) = hit.entry.path.parent().map(PathBuf::from) else {
            return Nav::Stay;
        };
        let path = hit.entry.path.clone();
        if let Some(job) = &self.job {
            job.cancel();
        }
        let mut a = self.a.borrow_mut();
        let pane = a.focus;
        a.go(pane, dir, Some(path));
        Nav::Pop
    }

    /// Takes the hits that came since the last poll.
    fn pull(&mut self, cx: &Cx) {
        let Some(job) = &self.job else { return };
        if self.finished {
            return;
        }
        // `done` first: the walk sets it after its last hit, so what
        // `hits_since` returns next is all there is.
        let done = job.done();
        let fresh = job.hits_since(self.hits.len());
        let changed = !fresh.is_empty() || done;
        let rows: Vec<Hit> = fresh.into_iter().map(|e| self.hit(Some(cx), e)).collect();
        self.hits.extend(rows);
        self.finished = done;
        if changed {
            self.dirty = true;
        }
    }
}

/// "roms/snes" for the title; "/" at the root.
fn place_of(parts: &[String]) -> String {
    if parts.is_empty() {
        "/".to_owned()
    } else {
        parts.join("/")
    }
}

impl Screen for SearchScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40k
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.typing {
            return match b {
                Button::B => Nav::Pop,
                Button::Select => Nav::Stay,
                Button::X | Button::Y => {
                    self.kb.handle(Button::Y);
                    Nav::Stay
                }
                b => match self.kb.handle(b) {
                    Some(text) => self.submit(cx, &text),
                    None => Nav::Stay,
                },
            };
        }
        match b {
            Button::Up | Button::Down => {
                let len = self.hits.len();
                self.scroll.step(len, if b == Button::Up { -1 } else { 1 });
            }
            Button::A => return self.open_hit(),
            Button::Select => self.retype(),
            Button::B => {
                if let Some(job) = &self.job {
                    job.cancel();
                }
                self.finished = true;
                return Nav::Pop;
            }
            _ => {}
        }
        Nav::Stay
    }

    fn trigger(&mut self, t: Trigger, _cx: &mut Cx) -> Nav {
        if !self.typing {
            let last = self.hits.len().saturating_sub(1);
            self.scroll.focus = match t {
                Trigger::L2 => self.scroll.focus.saturating_sub(crate::files::JUMP),
                Trigger::R2 => (self.scroll.focus + crate::files::JUMP).min(last),
            };
            self.dirty = true;
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        if self.typing {
            self.under.draw_under(f, cx)?;
            let title = self.title(cx);
            crate::screens::files::draw_sheet_sel(f, cx, &self.kb, &title, None, false)?;
            ui::toast(f, cx)?;
            self.dirty = false;
            return Ok(());
        }
        // A posed hit has no size's text yet.
        for h in &mut self.hits {
            if h.size.is_none() && h.entry.kind != crate::files::Kind::Dir {
                h.size = Some(size_text(cx, h.entry.size));
            }
        }
        let m = &cx.m;
        let t = &cx.theme;
        let standalone = self.a.borrow().standalone;
        chrome::top_bar(
            f,
            cx,
            Some(&crumb_text(cx, standalone)),
            &cx.t("arquivos.title"),
        )?;
        let key = (
            cx.i18n.language().to_owned(),
            self.hits.len(),
            self.finished,
            self.job.as_ref().is_some_and(SearchJob::truncated),
        );
        if self.footer.as_ref().map(|(k, _)| k) != Some(&key) {
            let text = self.footer(cx);
            self.footer = Some((key, text));
        }
        let status = self.footer.as_ref().map_or("", |(_, s)| s.as_str());
        let hints_left = chrome::hints_left(f, cx, HINTS);
        let st = style(Face::Regular, m.hint_px, t.text_secondary);
        let lh = line_h(st.size) as i32;
        let foot = m.h as i32 - m.foot_h;
        let w = f.measure(status, st) as i32;
        // At the footer's left, or on a line above it when the hints leave
        // no room (as the panes' status does).
        let (sx, sy) = if m.pad + w + m.px(8.) <= hints_left {
            (m.pad, foot + m.foot_h / 2 - lh / 2)
        } else {
            (m.px(12.), foot - lh - m.px(4.))
        };
        let top = m.top_h + m.px(6.);
        let mut bottom = foot - m.px(10.);
        if sy < foot {
            bottom = sy - m.px(4.);
        }
        let side = m.px(6.);
        let rect = Rect::new(
            side,
            top,
            (m.w as i32 - 2 * side).max(1) as u32,
            (bottom - top).max(1) as u32,
        );
        let first = self.scroll.view(self.hits.len(), 1, lines_in(cx, rect));
        self.draw_panel(f, cx, rect, first)?;
        chrome::footer_with(f, cx, HINTS, false)?;
        f.text(
            status,
            st,
            Rect::new(sx, sy, w as u32 + 1, lh as u32),
            Align::Left,
        )?;
        ui::toast(f, cx)?;
        self.dirty = self.searching();
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.typing {
            NAME_HINTS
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
        self.searching() || self.a.borrow().loading()
    }

    fn wake_at(&self) -> Option<Instant> {
        (self.searching() || self.a.borrow().loading()).then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        {
            let mut a = self.a.borrow_mut();
            if a.leaving() {
                return Nav::Pop;
            }
            a.tick();
        }
        self.pull(cx);
        Nav::Stay
    }
}

impl SearchScreen {
    /// The pane at the full width: its header (the title), then the rows.
    fn draw_panel(&self, f: &mut Frame, cx: &Cx, rect: Rect, first: usize) -> Result<(), String> {
        let m = &cx.m;
        let t = &cx.theme;
        let (fill, _, light) = glass(cx);
        f.panel(rect, m.r_item, (fill, t.highlight_bg, light))?;
        // The header: the glass and the title.
        let head_h = m.px(34.);
        let mid = rect.y() + head_h / 2;
        let pad = m.px(12.);
        let icon = m.px(15.);
        let mut x = rect.x() + pad;
        f.icon(Glyph::Search, ui::square(x + icon / 2, mid, icon), t.text)?;
        x += icon + m.px(8.);
        let lh = line_h(m.small_px) as i32;
        let head_st = style(Face::Semibold, m.small_px, t.text);
        let title = self.title(cx);
        let shown = fit(f, &title, head_st, rect.right() - pad - x);
        if !shown.is_empty() {
            let w = f.measure(&shown, head_st) as i32;
            f.text(
                &shown,
                head_st,
                Rect::new(x, mid - lh / 2, w as u32 + 1, lh as u32),
                Align::Left,
            )?;
        }
        let line = (m.scale.round() as u32).max(1);
        f.fill(
            Rect::new(rect.x() + 1, rect.y() + head_h, rect.width() - 2, line),
            0.,
            t.border,
        )?;
        // The rows.
        let inset = m.px(3.);
        let top = rect.y() + head_h + inset;
        let row_h = m.px(30.);
        let pitch = row_h + m.px(2.);
        let x0 = rect.x() + inset;
        let w = rect.width() as i32 - 2 * inset;
        let n = self.hits.len();
        if n == 0 {
            // The footer says "Buscando…" or that nothing was found.
            return Ok(());
        }
        let rows = first..n.min(first + lines_in(cx, rect));
        let lead = m.px(16.);
        let (in_pad, end_pad, gap) = (m.px(6.), m.px(4.), m.px(6.));
        let mut y = top;
        for i in rows {
            let h = &self.hits[i];
            let r = Rect::new(x0, y, w as u32, row_h as u32);
            let lit = i == self.scroll.focus;
            if lit {
                f.fill(r, 8. * m.scale, t.highlight_bg)?;
            }
            let (text_ink, size_ink, icon_ink) = if lit {
                (
                    t.highlight_text,
                    Rgba {
                        a: 0xD0,
                        ..t.highlight_text
                    },
                    t.highlight_text,
                )
            } else {
                (t.text, t.text_secondary, t.text_secondary)
            };
            let rmid = y + row_h / 2;
            let mut x = x0 + in_pad;
            ui::icon(
                f,
                line_icon(cx, h.entry.kind, self.roms),
                ui::square(x + lead / 2, rmid, lead),
                icon_ink,
            )?;
            x += lead + gap;
            let mut end = x0 + w - end_pad;
            if let Some(s) = &h.size {
                let sst = style(Face::Regular, m.small_px, size_ink);
                let sw = f.measure(s, sst) as i32;
                f.text(
                    s,
                    sst,
                    Rect::new(end - sw, rmid - lh / 2, sw as u32 + 1, lh as u32),
                    Align::Left,
                )?;
                end -= sw + gap;
            }
            let face = if lit { Face::Semibold } else { Face::Regular };
            let nst = style(face, m.small_px, text_ink);
            let room = end - x;
            // The name keeps its room first (up to 60 %); the folder takes
            // what is left.
            let fst = style(Face::Regular, m.small_px, size_ink);
            let name_w = f.measure(&h.entry.name, nst) as i32;
            let mut folder_room = 0;
            if !h.folder.is_empty() {
                let want = f.measure(&h.folder, fst) as i32;
                folder_room = want.min(room - name_w.min(room * 6 / 10) - gap).max(0);
            }
            let name_room = if folder_room > 0 {
                room - folder_room - gap
            } else {
                room
            };
            let name = fit(f, &h.entry.name, nst, name_room);
            if !name.is_empty() {
                let nw = f.measure(&name, nst) as i32;
                f.text(
                    &name,
                    nst,
                    Rect::new(x, rmid - lh / 2, nw as u32 + 1, lh as u32),
                    Align::Left,
                )?;
            }
            if folder_room > 0 {
                let folder = fit(f, &h.folder, fst, folder_room);
                if !folder.is_empty() {
                    let fw = f.measure(&folder, fst) as i32;
                    f.text(
                        &folder,
                        fst,
                        Rect::new(end - fw, rmid - lh / 2, fw as u32 + 1, lh as u32),
                        Align::Left,
                    )?;
                }
            }
            y += pitch;
        }
        Ok(())
    }
}
