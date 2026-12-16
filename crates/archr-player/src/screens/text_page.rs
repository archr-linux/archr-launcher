//! A page of text in a glass card, with pages (Left/Right) and, when a
//! page is longer than the card, scrolling (Up/Down): S10j, "Créditos e
//! licenças" (`media.js`, s10j-creditos; `controls.js`, `terms`), and the
//! terms of use (S02, `onboarding.js`, s02-termos; F003): five pages,
//! Left/Right going round, B/Y back to the screen that opened them.
//!
//! The credits' first page is the mock-up's; the second names what the
//! mock-up has no room for (IP location, the guide files, fonts, icons).
//! `data/CREDITS`, installed in `/usr/share/arch-player/`, says it all in
//! full with each licence and address.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, title_style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::options::{LICENCE, VERSION};
use crate::screens::ui;
use archr_ui::kit::{Align, Face, Rgba};
use sdl2::rect::Rect;

/// What a page holds, top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// `.h1`.
    Heading(String),
    /// A credit: its name (`.cn`) and a line or two about it (`.cd`).
    Item { name: String, text: String },
    /// `.caps` (the terms' "PÁGINA 2 DE 5"), in capitals.
    Caps(String),
    /// `.tm p`: a paragraph of the terms.
    Para(String),
}

/// The terms' pages: the title and the paragraphs, keys under
/// `player.terms.` (KPlayer's five `terms_titles`, its texts told for
/// the Archer Player).
const TERMS: [(&str, &[&str]); 5] = [
    (
        "player.terms.about",
        &[
            "player.terms.about_1",
            "player.terms.about_2",
            "player.terms.about_3",
        ],
    ),
    (
        "player.terms.sources",
        &[
            "player.terms.sources_1",
            "player.terms.sources_2",
            "player.terms.sources_3",
        ],
    ),
    (
        "player.terms.files",
        &[
            "player.terms.files_1",
            "player.terms.files_2",
            "player.terms.files_3",
        ],
    ),
    (
        "player.terms.licences",
        &["player.terms.licences_1", "player.terms.licences_2"],
    ),
    (
        "player.terms.adult",
        &[
            "player.terms.adult_1",
            "player.terms.adult_2",
            "player.terms.adult_3",
        ],
    ),
];

/// The terms' page a screen opens them on: Transparência (2) from the
/// Rádio Online and IPTV notices and their Options, Seção +18 (5) from the
/// 18+ gate, the first from the rest (KPlayer: `terms_page`).
pub fn terms_page_for(from: ScreenId) -> usize {
    use ScreenId::*;
    match from {
        S03a | S03b | S10d | S10e => 1,
        S03c | S03d => 4,
        _ => 0,
    }
}

/// The credits, page by page: (name, text) keys under `player.credits.`.
const CREDITS: [&[(&str, &str)]; 2] = [
    &[
        ("player.credits.kplayer", "player.credits.kplayer_text"),
        ("player.credits.mpv", "player.credits.mpv_text"),
        ("player.credits.iptv_org", "player.credits.iptv_org_text"),
        (
            "player.credits.radio_browser",
            "player.credits.radio_browser_text",
        ),
        ("player.credits.archive", "player.credits.archive_text"),
        (
            "player.credits.open_meteo",
            "player.credits.open_meteo_text",
        ),
    ],
    &[
        ("player.credits.ip", "player.credits.ip_text"),
        ("player.credits.epg", "player.credits.epg_text"),
        ("player.credits.fonts", "player.credits.fonts_text"),
        ("player.credits.icons", "player.credits.icons_text"),
    ],
];

const HINTS: &[(Hint, &str)] = &[
    (Hint::LR, "player.hint.page"),
    (Hint::B, "player.hint.back"),
];
const HINTS_ONE_PAGE: &[(Hint, &str)] = &[(Hint::B, "player.hint.back")];
/// A page longer than the card (a longer language) says Up/Down scroll.
const HINTS_SCROLL: &[(Hint, &str)] = &[
    (Hint::LR, "player.hint.page"),
    (Hint::UD, "player.hint.scroll"),
    (Hint::B, "player.hint.back"),
];
const HINTS_ONE_PAGE_SCROLL: &[(Hint, &str)] = &[
    (Hint::UD, "player.hint.scroll"),
    (Hint::B, "player.hint.back"),
];

pub struct TextPage {
    id: ScreenId,
    /// The terms: Left/Right go round, `.tm`'s gaps and the dots inside
    /// the card; the credits stop at both ends.
    terms: bool,
    crumb: String,
    title: String,
    pages: Vec<Vec<Block>>,
    page: usize,
    /// The first block shown.
    scroll: usize,
    /// The furthest `scroll` goes on this page (set by [`TextPage::fit`]).
    max_scroll: usize,
    dirty: bool,
}

impl TextPage {
    pub fn new(id: ScreenId, crumb: String, title: String, pages: Vec<Vec<Block>>) -> Self {
        TextPage {
            id,
            terms: false,
            crumb,
            title,
            pages,
            page: 0,
            scroll: 0,
            max_scroll: 0,
            dirty: true,
        }
    }

    /// S10j in the system's language.
    pub fn credits(cx: &Cx) -> Self {
        let mut pages = Vec::with_capacity(CREDITS.len());
        for (n, items) in CREDITS.iter().enumerate() {
            let heading = if n == 0 {
                format!("Archer Player {VERSION} · {LICENCE}")
            } else {
                cx.t("player.credits.more")
            };
            let mut blocks = vec![Block::Heading(heading)];
            blocks.extend(items.iter().map(|(name, text)| Block::Item {
                name: cx.t(name),
                text: cx.t(text),
            }));
            pages.push(blocks);
        }
        Self::new(
            ScreenId::S10j,
            cx.t("player.options.about"),
            cx.t("player.about.credits"),
            pages,
        )
    }

    /// S02 opened from `from` on `page`: its crumb names `from`.
    pub fn terms(cx: &Cx, page: usize, from: ScreenId) -> Self {
        let n = TERMS.len();
        let pages = TERMS
            .iter()
            .enumerate()
            .map(|(i, (title, paras))| {
                let caps = cx.i18n.format(
                    "player.terms.page",
                    &[("n", &(i + 1).to_string()), ("total", &n.to_string())],
                );
                let mut blocks = vec![
                    Block::Caps(caps.to_uppercase()),
                    Block::Heading(cx.t(title)),
                ];
                blocks.extend(paras.iter().map(|k| Block::Para(cx.t(k))));
                blocks
            })
            .collect();
        use ScreenId::*;
        let crumb = match from {
            S01 => "player.welcome.title",
            S03a => "player.home.radio",
            S03b => "player.home.iptv",
            S03c | S03d => "player.adult.section",
            _ => "player.title.options",
        };
        let mut t = Self::new(S02, cx.t(crumb), cx.t("player.opt.terms"), pages);
        t.terms = true;
        t.page = page.min(n - 1);
        t
    }

    pub fn pages(&self) -> usize {
        self.pages.len()
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    /// The page shown.
    pub fn blocks(&self) -> &[Block] {
        &self.pages[self.page]
    }

    /// The layout of the page shown: each block's height (its gap below
    /// included) and the card's room. Scrolling stops where the last
    /// block's bottom reaches the card's.
    pub fn fit(&mut self, heights: &[i32], room: i32) {
        let mut below = 0;
        let mut first = heights.len();
        while first > 0 && below + heights[first - 1] <= room {
            below += heights[first - 1];
            first -= 1;
        }
        self.max_scroll = first;
        self.scroll = self.scroll.min(first);
    }

    fn turn(&mut self, to: usize) {
        if to != self.page && to < self.pages.len() {
            self.page = to;
            self.scroll = 0;
            self.max_scroll = 0;
        }
    }
}

/// `tpx`: a mock-up size in px at this scale, never larger.
fn px(cx: &Cx, reference: f32) -> u16 {
    ((reference * cx.m.scale - 0.01).ceil() as u16).max(1)
}

impl Screen for TextPage {
    fn id(&self) -> ScreenId {
        self.id
    }

    fn input(&mut self, b: Button, _cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::Left if self.terms => {
                let n = self.pages.len();
                self.turn((self.page + n - 1) % n)
            }
            Button::Right if self.terms => self.turn((self.page + 1) % self.pages.len()),
            Button::Left => self.turn(self.page.saturating_sub(1)),
            Button::Right => self.turn(self.page + 1),
            Button::Up => self.scroll = self.scroll.saturating_sub(1),
            Button::Down => self.scroll = (self.scroll + 1).min(self.max_scroll),
            Button::B | Button::Y => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = cx.m;
        let square = m.class == Class::Square;
        chrome::top_bar(f, cx, Some(&self.crumb), &self.title)?;
        // `.tm.glass`: from the bar to the footer (margin-bottom 4),
        // padding 16 20.
        let top = m.top_h;
        let bottom = m.h as i32 - m.foot_h - m.px(4.);
        let card = Rect::new(
            m.pad,
            top,
            (m.w as i32 - 2 * m.pad).max(1) as u32,
            (bottom - top).max(1) as u32,
        );
        f.panel(card, 22. * m.scale, chrome::glass(cx))?;
        let x = card.x() + 1 + m.px(20.);
        let w = card.width() as i32 - 2 * (1 + m.px(20.));
        let y0 = card.y() + 1 + m.px(16.);
        // The terms' dots sit inside the card's padding box, at its foot
        // (`.pg`, margin-top auto, 7 high): the text stops above them.
        let dots_room = if self.terms && self.pages.len() > 1 {
            m.px(7.) + m.px(10.)
        } else {
            0
        };
        let room = card.bottom() - 1 - m.px(16.) - y0 - dots_room;
        // `.h1` (line-height 1.15), `.cn` and `.cd` (15, 16 on square
        // screens; `.cd` line-height 1.3, #EBEBF5D9), gaps 8 (`.tm`, `.cr`;
        // 14 between items on square screens) and 1 (`.ci`); the terms'
        // `.caps`, `.tm p` (16, 17 on square screens, line-height 1.42)
        // and gap 10.
        let h1 = title_style(cx, px(cx, 22.));
        let h1_h = (f32::from(h1.size) * 1.15).round() as i32;
        let caps = crate::screens::iptv::caps_style(cx);
        let caps_h = (f32::from(caps.size) * 1.2).round() as i32;
        let soft = Rgba {
            a: 0xD9,
            ..cx.theme.text
        };
        let size = px(cx, if square { 16. } else { 15. });
        let name_st = style(Face::Semibold, size, cx.theme.text);
        let text_st = style(Face::Regular, size, soft);
        let text_step = (f32::from(size) * 1.3).round() as i32;
        let p_size = px(cx, if square { 17. } else { 16. });
        let p_st = style(Face::Regular, p_size, soft);
        let p_step = (f32::from(p_size) * 1.42).round() as i32;
        let gap = m.px(if self.terms { 10. } else { 8. });
        let item_gap = if square { m.px(14.) } else { gap };
        // Each block's lines and height without its gap, and the gap below.
        let blocks = self.pages[self.page].clone();
        let laid: Vec<(Vec<String>, i32, i32)> = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let last = i + 1 == blocks.len();
                let below = |g: i32| if last { 0 } else { g };
                match b {
                    Block::Heading(_) => (Vec::new(), h1_h, below(gap)),
                    Block::Caps(_) => (Vec::new(), caps_h, below(gap)),
                    Block::Item { text, .. } => {
                        let lines = ui::wrap(f, text, text_st, w, usize::MAX);
                        let h = (1 + lines.len() as i32) * text_step + m.px(1.);
                        (lines, h, below(item_gap))
                    }
                    Block::Para(text) => {
                        let lines = ui::wrap(f, text, p_st, w, usize::MAX);
                        let h = lines.len() as i32 * p_step;
                        (lines, h, below(gap))
                    }
                }
            })
            .collect();
        let heights: Vec<i32> = laid.iter().map(|l| l.1 + l.2).collect();
        self.fit(&heights, room);
        let mut y = y0;
        for (block, (lines, h, below)) in blocks.iter().zip(&laid).skip(self.scroll) {
            // Only whole blocks: the next ones come with Down.
            if y + h > y0 + room {
                break;
            }
            match block {
                Block::Heading(t) => {
                    let lh = line_h(h1.size) as i32;
                    f.text(
                        t,
                        h1,
                        Rect::new(x, y + h1_h / 2 - lh / 2, w.max(1) as u32, lh as u32),
                        Align::Left,
                    )?;
                }
                Block::Caps(t) => {
                    let lh = line_h(caps.size) as i32;
                    ui::line(f, t, caps, x, y + caps_h / 2 - lh / 2, w)?;
                }
                Block::Item { name, .. } => {
                    // Every line on a 1.3 step, its box centred on it.
                    let lift = (line_h(size) as i32 - text_step) / 2;
                    ui::line(f, name, name_st, x, y - lift, w)?;
                    let mut ty = y + text_step + m.px(1.) - lift;
                    for l in lines {
                        ui::line(f, l, text_st, x, ty, w)?;
                        ty += text_step;
                    }
                }
                Block::Para(_) => {
                    let lift = (line_h(p_size) as i32 - p_step) / 2;
                    let mut ty = y - lift;
                    for l in lines {
                        ui::line(f, l, p_st, x, ty, w)?;
                        ty += p_step;
                    }
                }
            }
            y += h + below;
        }
        if self.pages.len() > 1 {
            // S02's `.pg` dots: at the foot of the terms' padding box, in
            // the credits' bottom padding.
            let (dot, on_w, dgap) = (m.px(7.), m.px(20.), m.px(6.));
            let n = self.pages.len() as i32;
            let total = on_w + (n - 1) * (dot + dgap);
            let mut dx = card.x() + card.width() as i32 / 2 - total / 2;
            let dy = if self.terms {
                card.bottom() - 1 - m.px(16.) - dot
            } else {
                card.bottom() - 1 - m.px(16.) / 2 - dot / 2
            };
            for i in 0..self.pages.len() {
                let dw = if i == self.page { on_w } else { dot };
                let ink = if i == self.page {
                    cx.theme.text
                } else {
                    white(0x40)
                };
                f.fill(Rect::new(dx, dy, dw as u32, dot as u32), 4. * m.scale, ink)?;
                dx += dw + dgap;
            }
        }
        chrome::footer_with(f, cx, self.hints(), false)?;
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match (self.pages.len() > 1, self.max_scroll > 0) {
            (true, false) => HINTS,
            (true, true) => HINTS_SCROLL,
            (false, false) => HINTS_ONE_PAGE,
            (false, true) => HINTS_ONE_PAGE_SCROLL,
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}
