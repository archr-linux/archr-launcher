//! S07i, Busca (S23 of KPlayer, F012): the library filtered as letters are
//! typed on the launcher's keyboard (`archr_ui::kit::Keyboard`), by name,
//! title, artist or album, case-insensitive. A types, X erases, R1 clears,
//! L1 goes to the tab before, B back to the tab the search came from.
//! Up from the keyboard's top row (or its search key) reaches the results;
//! A there plays the song with its folder (`build_queue`).
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::ui::{self, Lead, Row, Scroll};
use crate::screens::{self, Open};
use archr_ui::keyboard::{Key, Mode};
use archr_ui::kit::{Align, Face, Glyph, Keyboard, Rgba};
use sdl2::rect::Rect;
use std::path::PathBuf;

/// `controls.js`, `search`.
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::R1, "player.hint.clear"),
    (Hint::B, "player.hint.back"),
];

pub struct Search {
    from: ScreenId,
    kb: Keyboard,
    results: Vec<usize>,
    in_results: bool,
    scroll: Scroll,
    /// The columns the results were last drawn in (2, or 1 when square).
    cols: usize,
    generation: u64,
    dirty: bool,
    asked: Vec<PathBuf>,
}

impl Search {
    pub fn new(cx: &mut Cx) -> Self {
        let (from, query) = match cx.pending.take() {
            Some(Open::Search { from, query }) => (from, query),
            _ => (ScreenId::S07a, String::new()),
        };
        let mut s = Search {
            from,
            kb: Keyboard::new(Mode::Search, query),
            results: Vec::new(),
            in_results: false,
            scroll: Scroll::default(),
            cols: if cx.m.class == Class::Square { 1 } else { 2 },
            generation: u64::MAX,
            dirty: true,
            asked: Vec::new(),
        };
        s.sync(cx);
        s
    }

    pub fn keyboard(&self) -> &Keyboard {
        &self.kb
    }

    pub fn query(&self) -> &str {
        self.kb.text()
    }

    /// The index entries found, in index order.
    pub fn results(&self) -> &[usize] {
        &self.results
    }

    fn sync(&mut self, cx: &Cx) {
        if cx.library.generation() != self.generation {
            self.filter(cx);
        }
    }

    fn filter(&mut self, cx: &Cx) {
        let query = self.kb.text().trim();
        self.results = if query.is_empty() {
            Vec::new()
        } else {
            cx.library.index().search(query)
        };
        self.generation = cx.library.generation();
        self.scroll = Scroll::default();
        if self.results.is_empty() {
            self.in_results = false;
        }
        self.dirty = true;
    }

    /// A button for the keyboard; the results follow the text.
    fn key(&mut self, b: Button, cx: &Cx) {
        let before = self.kb.text().len();
        let typed = self.kb.text().to_owned();
        let submitted = self.kb.handle(b).is_some();
        if self.kb.text().len() != before || self.kb.text() != typed {
            self.filter(cx);
        }
        if submitted && !self.results.is_empty() {
            self.in_results = true;
        }
    }
}

impl Screen for Search {
    fn id(&self) -> ScreenId {
        ScreenId::S07i
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.sync(cx);
        self.dirty = true;
        match b {
            Button::L => return screens::tab_step(cx, ScreenId::S07i, -1),
            Button::R => {
                self.kb = Keyboard::new(Mode::Search, String::new());
                self.filter(cx);
                return Nav::Stay;
            }
            Button::X => {
                self.key(Button::Y, cx);
                return Nav::Stay;
            }
            Button::B if self.in_results => {
                self.in_results = false;
                return Nav::Stay;
            }
            Button::B => return Nav::Replace(self.from),
            Button::Select => return screens::open(ScreenId::S10c),
            _ => {}
        }
        if self.in_results {
            let (len, cols) = (self.results.len(), self.cols.max(1));
            match b {
                Button::Up if self.scroll.focus >= cols => self.scroll.focus -= cols,
                Button::Down => {
                    if self.scroll.focus + cols < len {
                        self.scroll.focus += cols;
                    } else if (self.scroll.focus / cols + 1) * cols < len {
                        self.scroll.focus = len - 1;
                    } else {
                        self.in_results = false;
                    }
                }
                Button::Left if !self.scroll.focus.is_multiple_of(cols) => self.scroll.focus -= 1,
                Button::Right
                    if self.scroll.focus % cols + 1 < cols && self.scroll.focus + 1 < len =>
                {
                    self.scroll.focus += 1
                }
                Button::A => {
                    let Some(&entry) = self.results.get(self.scroll.focus) else {
                        return Nav::Stay;
                    };
                    let (queue, at) = screens::folder_queue(&cx.library.index(), entry);
                    if screens::play_from(cx, &queue, at) {
                        return screens::open(ScreenId::S08a);
                    }
                }
                Button::Start => screens::command(cx, archr_player_proto::Command::Toggle),
                _ => {}
            }
            return Nav::Stay;
        }
        if b == Button::Up && self.kb.selected().0 == 0 && !self.results.is_empty() {
            self.in_results = true;
            self.scroll.clamp(self.results.len());
            return Nav::Stay;
        }
        self.key(b, cx);
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.sync(cx);
        let m = cx.m;
        self.cols = if m.class == Class::Square { 1 } else { 2 };
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.title.library")),
            &cx.t("player.title.search"),
        )?;
        chrome::footer(f, cx, HINTS)?;
        let top = m.top_h;
        let bottom = m.h as i32 - m.foot_h;
        let width = m.w as i32 - 2 * m.pad;

        let field_bottom = field(f, cx, self.kb.text(), top)?;

        // The keyboard at the bottom, the results between.
        let kb_top = keyboard(f, cx, &self.kb, bottom, &cx.t("player.title.search"))?;
        let res_top = field_bottom + m.px(8.);
        let res_bottom = kb_top - m.px(8.);
        if self.results.is_empty() {
            let key = if self.kb.text().trim().is_empty() {
                "player.search.hint"
            } else {
                "player.search.none"
            };
            let hint = cx.t(key);
            let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            let h = line_h(st.size) as i32;
            ui::line_centered(f, &hint, st, m.pad, (res_top + res_bottom - h) / 2, width)?;
        } else {
            let cols = self.cols;
            let (gap_y, gap_x) = (m.px(6.), m.px(10.));
            let cell_w = (width - gap_x * (cols as i32 - 1)) / cols as i32;
            let pitch = m.row2_h + gap_y;
            let lines = (((res_bottom - res_top + gap_y) / pitch).max(1)) as usize;
            let first = self.scroll.view(self.results.len(), cols, lines) * cols;
            let last = self.results.len().min(first + lines * cols);
            let index = cx.library.index();
            let side = m.px(36.) as u32;
            self.asked.clear();
            self.asked.extend(
                self.results[first..last]
                    .iter()
                    .map(|&i| index.entries[i].path.clone()),
            );
            ui::ask_playing(cx, &mut self.asked);
            f.covers.request(&self.asked, side);
            for (n, &i) in self.results[first..last].iter().enumerate() {
                let e = &index.entries[i];
                let col = (n % cols) as i32;
                let line = (n / cols) as i32;
                let mut row = Row::new(&e.title);
                row.sub = e.artist.as_deref().or(e.album.as_deref());
                row.lead = Lead::Cover(Some(&e.path), 36.);
                row.cover_side = side;
                row.fill = Some(white(0x0D));
                row.focus = self.in_results && first + n == self.scroll.focus;
                let rect = Rect::new(
                    m.pad + col * (cell_w + gap_x),
                    res_top + line * pitch,
                    cell_w as u32,
                    m.row2_h as u32,
                );
                ui::row(f, cx, rect, &row)?;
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
}

/// The search field (`.field`) at `top`, the full width: the icon, `text`
/// and the caret; its bottom.
pub(crate) fn field(f: &mut Frame, cx: &Cx, text: &str, top: i32) -> Result<i32, String> {
    let width = cx.m.w as i32 - 2 * cx.m.pad;
    field_with(f, cx, text, top, true, width)
}

/// [`field`] `width` px wide (S33c's, beside Spotify's logo).
pub(crate) fn field_narrow(
    f: &mut Frame,
    cx: &Cx,
    text: &str,
    top: i32,
    width: i32,
) -> Result<i32, String> {
    field_with(f, cx, text, top, true, width)
}

/// S12g's field: an address, no search glyph, 16 px (`.ue .field`); the
/// end of a long address shows.
pub(crate) fn url_field(f: &mut Frame, cx: &Cx, text: &str, top: i32) -> Result<i32, String> {
    let width = cx.m.w as i32 - 2 * cx.m.pad;
    field_with(f, cx, text, top, false, width)
}

fn field_with(
    f: &mut Frame,
    cx: &Cx,
    text: &str,
    top: i32,
    search: bool,
    width: i32,
) -> Result<i32, String> {
    let m = cx.m;
    let field_h = m.px(40.);
    let field = Rect::new(m.pad, top, width as u32, field_h as u32);
    let accent = cx.theme.highlight_bg;
    // The fill, then the 2 px border inside the box (CSS's border-box).
    let radius = f.radius(field, field_h as f32 / 2.);
    f.fill(
        field,
        radius,
        Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0x66,
        },
    )?;
    f.shapes
        .ring(f.canvas, field, radius, m.px(2.) as f32, accent)?;
    let mid = top + field_h / 2;
    let icon = m.px(17.);
    let mut x = m.pad + m.px(14.);
    if search {
        f.icon(
            Glyph::Search,
            ui::square(x + icon / 2, mid, icon),
            cx.theme.text_secondary,
        )?;
        x += icon + m.px(8.);
    }
    let size = if search { 17. } else { 16. };
    let st = style(Face::Regular, m.px(size) as u16, cx.theme.text);
    let room = field.right() - m.px(14.) - m.px(10.) - x;
    // An address longer than the field shows its end (what is typed).
    let mut shown = text;
    while !search && !shown.is_empty() && f.measure(shown, st) as i32 > room.max(0) {
        let mut cut = shown.char_indices().skip(1);
        shown = cut.next().map_or("", |(i, _)| &shown[i..]);
    }
    let tw = (f.measure(shown, st) as i32).min(room.max(0));
    if !shown.is_empty() {
        ui::line(f, shown, st, x, mid - line_h(st.size) as i32 / 2, tw + 1)?;
        x += tw + m.px(8.);
    }
    f.fill(
        Rect::new(x, mid - m.px(10.), m.px(2.) as u32, m.px(20.) as u32),
        0.,
        accent,
    )?;
    Ok(top + field_h)
}

/// Where each key of `kb` is drawn, row by row, the last row ending at
/// `bottom`.
/// Keys keep the keyboard's widths (`Keyboard::width`), a letter being a
/// tenth of the row less the gaps; the search keyboard's rows fill the
/// width as the mock-up's flex rows do, other rows too wide shrink to fit.
pub fn key_rects(m: &crate::layout::Metrics, kb: &Keyboard, bottom: i32) -> Vec<Vec<Rect>> {
    key_rects_sized(m, kb, bottom, m.px(34.))
}

/// [`key_rects`] with keys `key_h` high (S12g's are 32, 40 square).
pub fn key_rects_sized(
    m: &crate::layout::Metrics,
    kb: &Keyboard,
    bottom: i32,
    key_h: i32,
) -> Vec<Vec<Rect>> {
    key_rects_in(m, kb, bottom, key_h, m.pad, m.w as i32 - 2 * m.pad)
}

/// [`key_rects_sized`] in the box starting at `left`, `width` wide (a
/// sheet's inside, S16h).
pub fn key_rects_in(
    m: &crate::layout::Metrics,
    kb: &Keyboard,
    bottom: i32,
    key_h: i32,
    left: i32,
    width: i32,
) -> Vec<Vec<Rect>> {
    let rows = kb.rows();
    let gap = m.px(6.);
    let unit = (width - 9 * gap) as f32 / 10.;
    let n = rows.len() as i32;
    let top = bottom - n * key_h - (n - 1) * gap;
    let fill = matches!(
        kb.mode,
        Mode::Search | Mode::Url | Mode::Key | Mode::FileName | Mode::UserCode | Mode::Code
    );
    rows.iter()
        .enumerate()
        .map(|(r, keys)| {
            let gaps = (keys.len() as i32 - 1) * gap;
            let natural: f32 = keys.iter().map(|&k| unit * kb.width(k) / 40.).sum();
            let room = (width - gaps) as f32;
            let scale = if fill {
                room / natural
            } else {
                (room / natural).min(1.)
            };
            let row_w = (natural * scale).round() as i32 + gaps;
            let left = left + (width - row_w) / 2;
            let y = top + r as i32 * (key_h + gap);
            let mut sum = 0.;
            keys.iter()
                .enumerate()
                .map(|(c, &k)| {
                    let start = (sum * scale).round() as i32;
                    sum += unit * kb.width(k) / 40.;
                    let end = (sum * scale).round() as i32;
                    let x = left + start + c as i32 * gap;
                    Rect::new(x, y, (end - start).max(1) as u32, key_h as u32)
                })
                .collect()
        })
        .collect()
}

/// The keyboard's rows (`.kb`, `key_rects`), the last ending at `bottom`,
/// its submit key reading `submit`; its top.
pub(crate) fn keyboard(
    f: &mut Frame,
    cx: &Cx,
    kb: &Keyboard,
    bottom: i32,
    submit: &str,
) -> Result<i32, String> {
    keyboard_sized(f, cx, kb, bottom, submit, cx.m.px(34.))
}

/// [`keyboard`] with keys `key_h` high.
pub(crate) fn keyboard_sized(
    f: &mut Frame,
    cx: &Cx,
    kb: &Keyboard,
    bottom: i32,
    submit: &str,
    key_h: i32,
) -> Result<i32, String> {
    let (left, width) = (cx.m.pad, cx.m.w as i32 - 2 * cx.m.pad);
    keyboard_in(f, cx, kb, bottom, submit, key_h, (left, width))
}

/// [`keyboard_sized`] in the box starting at `left`, `width` wide.
pub(crate) fn keyboard_in(
    f: &mut Frame,
    cx: &Cx,
    kb: &Keyboard,
    bottom: i32,
    submit: &str,
    key_h: i32,
    (left, width): (i32, i32),
) -> Result<i32, String> {
    let m = &cx.m;
    let rows = kb.rows();
    let rects = key_rects_in(m, kb, bottom, key_h, left, width);
    let top = rects
        .first()
        .and_then(|r| r.first())
        .map_or(bottom, |r| r.y());
    let (sel_row, sel_col) = kb.selected();
    let black = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    for (r, (keys, row)) in rows.iter().zip(&rects).enumerate() {
        for (c, (key, &rect)) in keys.iter().zip(row).enumerate() {
            let focus = r == sel_row && c == sel_col;
            let fnkey = !matches!(key, Key::Char(t) if t.chars().count() == 1);
            let (fill, ink) = if focus {
                (cx.theme.text, black)
            } else if *key == Key::Submit {
                (cx.theme.highlight_bg, white(0xFF))
            } else if *key == Key::Shift && kb.shifted {
                (white(0x3D), cx.theme.text)
            } else if fnkey {
                (white(0x14), cx.theme.text)
            } else {
                (white(0x26), cx.theme.text)
            };
            f.fill(rect, 9. * m.scale, fill)?;
            let face = if focus {
                Face::Bold
            } else if fnkey {
                Face::Semibold
            } else {
                Face::Regular
            };
            let size = if fnkey { m.hint_px } else { m.px(17.) as u16 };
            let st = style(face, size, ink);
            let mid = rect.center();
            let icon = m.px(17.);
            let label = match key {
                // S18c's keys are capitals; aA lowers them.
                Key::Char(t) if kb.shifted && kb.mode == Mode::UserCode => t.to_lowercase(),
                Key::Char(t) if kb.shifted => t.to_uppercase(),
                Key::Char(t) => (*t).to_owned(),
                Key::Space => cx.t("player.kb.space"),
                Key::Layer(_, name) => (*name).to_owned(),
                Key::Submit => submit.to_owned(),
                Key::Clear => cx.t("player.hint.clear"),
                Key::Cancel => cx.t("player.hint.back"),
                // S32c's Padrão.
                Key::Reset => cx.t("player.kb.default"),
                // S12g's Apagar is a word, the search's a glyph.
                Key::Back if kb.mode == Mode::Url => cx.t("player.hint.erase"),
                // S31c's capitals key is a word (`aA`).
                Key::Shift if matches!(kb.mode, Mode::Key | Mode::UserCode) => "aA".to_owned(),
                Key::Shift => {
                    f.icon(Glyph::Shift, ui::square(mid.x(), mid.y(), icon), ink)?;
                    String::new()
                }
                Key::Back => {
                    f.icon(Glyph::Backspace, ui::square(mid.x(), mid.y(), icon), ink)?;
                    String::new()
                }
            };
            if !label.is_empty() {
                let lh = line_h(st.size);
                f.text(
                    &label,
                    st,
                    Rect::new(rect.x(), mid.y() - lh as i32 / 2, rect.width(), lh),
                    Align::Center,
                )?;
            }
        }
    }
    Ok(top)
}
