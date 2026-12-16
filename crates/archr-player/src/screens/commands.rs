//! The commands (S04, F007): every button of every screen, one card per
//! screen on eighteen pages (owner's decision 8; the approved mock-ups
//! `s04b-comandos-01` to `-18`, built from `maquetes/controls.js`). Shown
//! once on the first run and again from Options › Geral › Rever comandos;
//! Left/Right turn the pages (round), A, B, X or Y continue.
//!
//! [`PAGES`] is `controls.js` table by table in the mock-ups' order (the
//! labels its footers use, two said in full as S04's `S04_MORE`), plus
//! what the app's own footers say that `controls.js` does not (the empty
//! lists' "Tentar de novo", the terms' "Rolar"): tests/onboarding.rs
//! checks both.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, COMMAND_PAGES};
use crate::screens::ui;
use archr_ui::i18n::I18n;
use archr_ui::kit::{Face, Style};
use sdl2::rect::Rect;

/// A screen's card: the `controls.js` table it shows, its name and its
/// buttons (key of each label) in S04's order (D-pad first, SELECT last).
pub struct Card {
    pub table: &'static str,
    pub name: &'static str,
    pub binds: &'static [(Hint, &'static str)],
}

/// A page: its title and its cards.
pub struct Page {
    pub title: &'static str,
    pub cards: &'static [Card],
}

/// One button of one card, in a language.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub page: usize,
    pub table: &'static str,
    pub card: String,
    pub hint: Hint,
    pub label: String,
}

/// Every button S04 shows, in `i18n`'s language.
pub fn entries(i18n: &I18n) -> Vec<Entry> {
    let mut out = Vec::new();
    for (page, p) in PAGES.iter().enumerate() {
        for c in p.cards {
            let card = i18n.text(c.name);
            for (hint, key) in c.binds {
                out.push(Entry {
                    page,
                    table: c.table,
                    card: card.clone(),
                    hint: *hint,
                    label: i18n.text(key),
                });
            }
        }
    }
    out
}

const HINTS: &[(Hint, &str)] = &[
    (Hint::LR, "player.hint.page"),
    (Hint::A, "player.hint.continue"),
];
/// A page longer than the screen (a longer language) says Up/Down scroll.
const HINTS_SCROLL: &[(Hint, &str)] = &[
    (Hint::LR, "player.hint.page"),
    (Hint::UD, "player.hint.scroll"),
    (Hint::A, "player.hint.continue"),
];

/// S04 on one of its pages.
pub struct Commands {
    page: usize,
    /// The first card shown.
    scroll: usize,
    /// The furthest `scroll` goes on this page (set when drawn).
    max_scroll: usize,
    dirty: bool,
}

impl Commands {
    pub fn new(page: usize) -> Self {
        Commands {
            page: page.min(COMMAND_PAGES - 1),
            scroll: 0,
            max_scroll: 0,
            dirty: true,
        }
    }

    pub fn page(&self) -> usize {
        self.page
    }

    fn turn(&mut self, to: usize) {
        self.page = to % COMMAND_PAGES;
        self.scroll = 0;
        self.max_scroll = 0;
    }
}

/// `.cc .b`: a button's glyph and its label, 6 apart; 15 px labels.
fn bind_w(f: &mut Frame, cx: &Cx, hint: Hint, label: &str, st: Style) -> i32 {
    chrome::glyph_w(f, cx, hint) + cx.m.px(6.) + f.measure(label, st) as i32
}

/// A card's buttons row by row: (hint, label, x offset).
type Flow = Vec<Vec<(Hint, String, i32)>>;

/// Where a card's buttons go: rows of (hint, label, x offset) in `width`
/// (`.bs`, flex-wrap, gaps 6 down and 12 across).
fn flow(f: &mut Frame, cx: &Cx, binds: &[(Hint, String)], st: Style, width: i32) -> Flow {
    let gap = cx.m.px(12.);
    let mut rows: Flow = vec![Vec::new()];
    let mut x = 0;
    for (hint, label) in binds {
        let w = bind_w(f, cx, *hint, label, st);
        let row = rows.last_mut().expect("one row");
        if !row.is_empty() && x + gap + w > width {
            rows.push(vec![(*hint, label.clone(), 0)]);
            x = w;
            continue;
        }
        let at = if row.is_empty() { 0 } else { x + gap };
        row.push((*hint, label.clone(), at));
        x = at + w;
    }
    rows
}

impl Screen for Commands {
    fn id(&self) -> ScreenId {
        ScreenId::S04(self.page as u8)
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::Left => self.turn(self.page + COMMAND_PAGES - 1),
            Button::Right => self.turn(self.page + 1),
            Button::Up => self.scroll = self.scroll.saturating_sub(1),
            Button::Down => self.scroll = (self.scroll + 1).min(self.max_scroll),
            // Continuar: the first run goes on, Options gets it back.
            Button::A | Button::B | Button::X | Button::Y => {
                if !cx.prefs.tutorial_done {
                    cx.prefs.tutorial_done = true;
                    cx.save_prefs();
                }
                return Nav::Pop;
            }
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = cx.m;
        let s = m.scale;
        chrome::top_bar(f, cx, None, &cx.t("player.cmd.title"))?;
        let page = &PAGES[self.page];
        let left = m.pad;
        let width = m.w as i32 - 2 * m.pad;
        // `.ph`: 26 high, the page's title (`.h2`), "n de 16" (`.small`)
        // and the dots at the right.
        let ph_mid = m.top_h + m.px(26.) / 2;
        let h2 = Style {
            face: Face::Semibold,
            size: ((18. * s - 0.01).ceil() as u16).max(1),
            color: cx.theme.text,
            tracking: (-0.01 * 18. * s * 64.).round() as i16,
        };
        let tw = chrome::label(f, &cx.t(page.title), h2, left, ph_mid)?;
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let count = cx.i18n.format(
            "player.cmd.count",
            &[
                ("n", &(self.page + 1).to_string()),
                ("total", &COMMAND_PAGES.to_string()),
            ],
        );
        chrome::label(f, &count, small, left + tw + m.px(10.), ph_mid)?;
        let (dot, on_w, dgap) = (m.px(6.), m.px(16.), m.px(5.));
        let total = on_w + (COMMAND_PAGES as i32 - 1) * (dot + dgap);
        let mut dx = left + width - total;
        for i in 0..COMMAND_PAGES {
            let dw = if i == self.page { on_w } else { dot };
            let ink = if i == self.page {
                cx.theme.text
            } else {
                white(0x40)
            };
            f.fill(
                Rect::new(dx, ph_mid - dot / 2, dw as u32, dot as u32),
                3. * s,
                ink,
            )?;
            dx += dw + dgap;
        }
        // `.cc`: the name (118, 150 on square screens; 15 semibold,
        // line-height 1.2) and the buttons, padding 5 12, min-height 34,
        // 5 apart.
        let square = m.class == Class::Square;
        let name_w = m.px(if square { 150. } else { 118. });
        let (pad_x, pad_y, border) = (m.px(12.), m.px(5.), (s.round() as i32).max(1));
        let col_gap = m.px(10.);
        // The names may reach into the gap: the font here measures a hair
        // wider than the mock-ups' ("legendas, timer)" on one line).
        let name_room = name_w + col_gap / 2;
        let name_st = style(Face::Semibold, m.hint_px, cx.theme.text_secondary);
        let name_step = (f32::from(m.hint_px) * 1.2).round() as i32;
        let bind_st = style(Face::Regular, m.hint_px, cx.theme.text);
        let key_h = m.px(22.);
        let row_gap = m.px(6.);
        let binds_w = width - 2 * (border + pad_x) - name_w - col_gap;
        let laid: Vec<(Vec<String>, Flow, i32)> = page
            .cards
            .iter()
            .map(|c| {
                let name = ui::wrap(f, &cx.t(c.name), name_st, name_room, usize::MAX);
                let binds: Vec<(Hint, String)> =
                    c.binds.iter().map(|(h, k)| (*h, cx.t(k))).collect();
                let rows = flow(f, cx, &binds, bind_st, binds_w);
                let n = rows.len() as i32;
                let inner = (name.len() as i32 * name_step).max(n * key_h + (n - 1) * row_gap);
                let h = (inner + 2 * (pad_y + border)).max(m.px(34.));
                (name, rows, h)
            })
            .collect();
        let card_gap = m.px(5.);
        let top = m.top_h + m.px(26.) + m.px(1.) + card_gap;
        let room = m.h as i32 - m.foot_h - m.px(4.) - top;
        // Scrolling stops where the last card's bottom meets the room.
        let mut below = 0;
        let mut first = laid.len();
        while first > 0 && below + laid[first - 1].2 <= room {
            below += laid[first - 1].2 + card_gap;
            first -= 1;
        }
        self.max_scroll = first;
        self.scroll = self.scroll.min(first);
        let mut y = top;
        for (name, rows, h) in laid.iter().skip(self.scroll) {
            if y + h > top + room {
                break;
            }
            let card = Rect::new(left, y, width as u32, *h as u32);
            f.panel(card, m.r_item, (white(0x0D), white(0x14), None))?;
            let mid = y + h / 2;
            let nx = left + border + pad_x;
            let nh = name.len() as i32 * name_step;
            let lift = (line_h(name_st.size) as i32 - name_step) / 2;
            let mut ny = mid - nh / 2 - lift;
            for l in name {
                ui::line(f, l, name_st, nx, ny, name_room)?;
                ny += name_step;
            }
            let bx = nx + name_w + col_gap;
            let n = rows.len() as i32;
            let bh = n * key_h + (n - 1) * row_gap;
            let mut row_mid = mid - bh / 2 + key_h / 2;
            for row in rows {
                for (hint, label, at) in row {
                    let x = bx + at;
                    chrome::glyph_keyed(f, cx, *hint, x, row_mid, false, key_h)?;
                    let gx = x + chrome::glyph_w(f, cx, *hint) + m.px(6.);
                    chrome::label(f, label, bind_st, gx, row_mid)?;
                }
                row_mid += key_h + row_gap;
            }
            y += h + card_gap;
        }
        chrome::footer_with(f, cx, self.hints(), false)?;
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.max_scroll > 0 {
            HINTS_SCROLL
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
}

/// `controls.js`, page by page (`onboarding.js`, `S04_PAGES`).
pub const PAGES: [Page; COMMAND_PAGES] = [
    Page {
        title: "player.cmd.page_home_menus",
        cards: &[
            Card {
                table: "home",
                name: "player.cmd.home",
                binds: &[
                    (Hint::DPad, "player.hint.navigate"),
                    (Hint::A, "player.hint.open"),
                    (Hint::X, "player.hint.weather"),
                    (Hint::Y, "player.hint.options"),
                    (Hint::L1R1, "player.hint.to_player"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "options",
                name: "player.cmd.options",
                binds: &[
                    (Hint::LR, "player.hint.adjust"),
                    (Hint::A, "player.hint.change"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.back"),
                    (Hint::Select, "player.hint.close"),
                ],
            },
            Card {
                table: "picker",
                name: "player.cmd.picker",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::LR, "player.hint.adjust"),
                    (Hint::A, "player.hint.apply"),
                    (Hint::B, "player.hint.back"),
                ],
            },
            Card {
                table: "modal",
                name: "player.cmd.modal",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::A, "player.hint.select"),
                    (Hint::B, "player.hint.close"),
                ],
            },
            Card {
                table: "confirm",
                name: "player.cmd.confirm",
                binds: &[
                    (Hint::LR, "player.hint.choose"),
                    (Hint::A, "player.hint.confirm"),
                    (Hint::B, "player.hint.cancel"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_mini_player",
        cards: &[
            Card {
                table: "global",
                name: "player.cmd.global",
                binds: &[(Hint::L3R3, "player.hint.open_mini")],
            },
            Card {
                table: "mini",
                name: "player.cmd.mini",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::LR, "player.hint.volume"),
                    (Hint::A, "player.hint.ok"),
                    (Hint::B, "player.hint.hide"),
                    (Hint::L2R2, "player.hint.track"),
                    (Hint::L3R3, "player.hint.close"),
                ],
            },
            Card {
                table: "miniRadio",
                name: "player.cmd.mini_radio",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::LR, "player.hint.filter"),
                    (Hint::A, "player.hint.play"),
                    (Hint::B, "player.hint.back"),
                    (Hint::L2R2, "player.hint.station"),
                ],
            },
            Card {
                table: "miniTuya",
                name: "player.cmd.mini_tuya",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::A, "player.hint.turn_on"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.refresh"),
                ],
            },
            Card {
                table: "minip",
                name: "player.cmd.minip",
                binds: &[
                    (Hint::A, "player.hint.activate"),
                    (Hint::B, "player.hint.back"),
                ],
            },
            Card {
                table: "minipOff",
                name: "player.cmd.minip_off",
                binds: &[
                    (Hint::A, "player.hint.deactivate"),
                    (Hint::B, "player.hint.back"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_opening",
        cards: &[
            Card {
                table: "welcome",
                name: "player.cmd.welcome",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::LR, "player.hint.change_value"),
                    (Hint::A, "player.hint.start"),
                    (Hint::X, "player.hint.start"),
                    (Hint::Y, "player.hint.terms"),
                ],
            },
            Card {
                table: "terms",
                name: "player.cmd.terms",
                binds: &[
                    (Hint::LR, "player.hint.page"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.back"),
                ],
            },
            Card {
                table: "tutorial",
                name: "player.cmd.tutorial",
                binds: &[
                    (Hint::LR, "player.hint.page"),
                    (Hint::A, "player.hint.continue"),
                    (Hint::B, "player.hint.continue"),
                    (Hint::X, "player.hint.continue"),
                    (Hint::Y, "player.hint.continue"),
                ],
            },
            Card {
                table: "news_ver",
                name: "player.cmd.news_ver",
                binds: &[
                    (Hint::UD, "player.hint.scroll"),
                    (Hint::A, "player.hint.close"),
                    (Hint::B, "player.hint.close"),
                ],
            },
            Card {
                table: "notice",
                name: "player.cmd.notice",
                binds: &[
                    (Hint::A, "player.hint.accept"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.terms"),
                ],
            },
            Card {
                table: "notice18",
                name: "player.cmd.notice18",
                binds: &[
                    (Hint::A, "player.hint.unlock_section"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.terms"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_library",
        cards: &[
            Card {
                table: "library",
                name: "player.cmd.library",
                binds: &[
                    (Hint::LR, "player.hint.tabs"),
                    (Hint::A, "player.hint.play"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.player"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.tabs"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "libraryOpen",
                name: "player.cmd.library_open",
                binds: &[
                    (Hint::A, "player.hint.open"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.player"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.tabs"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "folder",
                name: "player.cmd.folder",
                binds: &[
                    (Hint::A, "player.hint.open"),
                    (Hint::B, "player.hint.up"),
                    (Hint::X, "player.hint.player"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.tabs"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "search",
                name: "player.cmd.search",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.type"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.erase"),
                    (Hint::R1, "player.hint.clear"),
                ],
            },
            Card {
                table: "playlists",
                name: "player.cmd.playlists",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::A, "player.hint.play"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.delete"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_music",
        cards: &[
            Card {
                table: "music",
                name: "player.cmd.music",
                binds: &[
                    (Hint::LR, "player.hint.seek10"),
                    (Hint::A, "player.hint.pause"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.queue_folder"),
                    (Hint::Y, "player.hint.lyrics"),
                    (Hint::L1R1, "player.hint.track"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "musicQueue",
                name: "player.cmd.music_queue",
                binds: &[
                    (Hint::A, "player.hint.play"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.folder"),
                    (Hint::Y, "player.hint.remove"),
                    (Hint::L1R1, "player.hint.track"),
                    (Hint::L2R2, "player.hint.move"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "musicFolder",
                name: "player.cmd.music_folder",
                binds: &[
                    (Hint::A, "player.hint.play"),
                    (Hint::B, "player.hint.up"),
                    (Hint::X, "player.hint.queue"),
                    (Hint::Y, "player.hint.lyrics"),
                    (Hint::L1R1, "player.hint.track"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "lyrics",
                name: "player.cmd.lyrics",
                binds: &[
                    (Hint::UD, "player.hint.scroll"),
                    (Hint::A, "player.hint.pause"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.queue"),
                    (Hint::L1R1, "player.hint.track"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_video",
        cards: &[
            Card {
                table: "video",
                name: "player.cmd.video",
                binds: &[
                    (Hint::UD, "player.hint.line"),
                    (Hint::LR, "player.hint.seek10"),
                    (Hint::A, "player.hint.execute"),
                    (Hint::B, "player.cmd.video_exit"),
                    (Hint::X, "player.hint.hide"),
                    (Hint::Y, "player.hint.options"),
                    (Hint::L1R1, "player.hint.media"),
                    (Hint::L2R2, "player.hint.seek30"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "videoLocked",
                name: "player.cmd.video_locked",
                binds: &[
                    (Hint::X, "player.hint.unlock"),
                    (Hint::Select, "player.hint.unlock"),
                ],
            },
            Card {
                table: "viz",
                name: "player.cmd.viz",
                binds: &[
                    (Hint::B, "player.hint.exit"),
                    (Hint::X, "player.hint.lyrics"),
                    (Hint::Y, "player.hint.clock"),
                    (Hint::L1R1, "player.hint.visualizer"),
                    (Hint::Start, "player.hint.pause"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_radio_weather",
        cards: &[
            Card {
                table: "radio",
                name: "player.cmd.radio",
                binds: &[
                    (Hint::LR, "player.hint.category"),
                    (Hint::A, "player.hint.play"),
                    // Not in controls.js: on the station that plays, A
                    // stops it and says so (owner, 2026-12-11).
                    (Hint::A, "player.hint.stop"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.favorite"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.category"),
                    (Hint::L2R2, "player.hint.station"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "radioBusy",
                name: "player.cmd.radio_busy",
                binds: &[
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "weatherSetup",
                name: "player.cmd.weather_setup",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::A, "player.hint.confirm"),
                    (Hint::B, "player.hint.back"),
                ],
            },
            Card {
                table: "weatherSearch",
                name: "player.cmd.weather_search",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.type"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.erase"),
                ],
            },
            Card {
                table: "weather",
                name: "player.cmd.weather",
                binds: &[
                    (Hint::A, "player.hint.refresh"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.refresh"),
                    (Hint::Y, "player.hint.place"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            // Not in controls.js: the empty state of Rádio Online, IPTV and
            // the movies (nothing kept, nothing fetched) says Y Tentar de novo.
            Card {
                table: "empty",
                name: "player.cmd.empty",
                binds: &[(Hint::Y, "player.hint.retry")],
            },
        ],
    },
    Page {
        title: "player.cmd.page_iptv",
        cards: &[
            Card {
                table: "iptv",
                name: "player.cmd.iptv",
                binds: &[
                    (Hint::LR, "player.hint.source"),
                    (Hint::A, "player.hint.open"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.source"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "iptvChannel",
                name: "player.cmd.iptv_channel",
                binds: &[
                    (Hint::Right, "player.cmd.channel_guide"),
                    (Hint::A, "player.hint.watch"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.favorite"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "iptvItems",
                name: "player.cmd.iptv_items",
                binds: &[
                    (Hint::A, "player.hint.watch"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.favorite"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "iptvEpisodes",
                name: "player.cmd.iptv_episodes",
                binds: &[
                    (Hint::A, "player.hint.watch"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "iptvUser",
                name: "player.cmd.iptv_user",
                binds: &[
                    (Hint::A, "player.hint.open"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_iptv_guide_adult",
        cards: &[
            Card {
                table: "epg",
                name: "player.cmd.epg",
                binds: &[
                    (Hint::DPad, "player.hint.navigate"),
                    (Hint::A, "player.hint.watch"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "vodEmpty",
                name: "player.cmd.vod_empty",
                binds: &[
                    (Hint::LR, "player.hint.category"),
                    (Hint::A, "player.hint.my_lists"),
                    (Hint::B, "player.hint.back"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "iptvLocked",
                name: "player.cmd.iptv_locked",
                binds: &[
                    (Hint::A, "player.hint.unlock_section"),
                    (Hint::B, "player.hint.back"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "age",
                name: "player.cmd.age",
                binds: &[
                    (Hint::LR, "player.hint.choose"),
                    (Hint::A, "player.hint.confirm"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.terms"),
                ],
            },
            Card {
                table: "pin",
                name: "player.cmd.pin",
                binds: &[
                    (Hint::DPad, "player.hint.type"),
                    (Hint::B, "player.hint.cancel"),
                    (Hint::X, "player.hint.erase"),
                ],
            },
            Card {
                table: "iptvAdult",
                name: "player.cmd.iptv_adult",
                binds: &[
                    (Hint::DPad, "player.hint.navigate"),
                    (Hint::A, "player.hint.watch"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.source"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_news",
        cards: &[
            Card {
                table: "news",
                name: "player.cmd.news",
                binds: &[
                    (Hint::LR, "player.hint.filter"),
                    (Hint::A, "player.hint.read"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.filter"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.scores"),
                    (Hint::Start, "player.hint.video"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "reader",
                name: "player.cmd.reader",
                binds: &[
                    (Hint::UD, "player.hint.scroll"),
                    (Hint::LR, "player.hint.story"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.video"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.story"),
                ],
            },
            Card {
                table: "scores",
                name: "player.cmd.scores",
                binds: &[
                    (Hint::LR, "player.hint.filter"),
                    (Hint::A, "player.hint.details"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.filter"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.news"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "match",
                name: "player.cmd.match",
                binds: &[
                    (Hint::UD, "player.hint.scroll"),
                    (Hint::LR, "player.hint.tab"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.tab"),
                    (Hint::Y, "player.hint.refresh"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_smart_wifi",
        cards: &[
            Card {
                table: "smart",
                name: "player.cmd.smart",
                binds: &[
                    (Hint::A, "player.hint.turn_on"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.settings"),
                    (Hint::Y, "player.hint.refresh"),
                    (Hint::L1R1, "player.hint.filter"),
                    (Hint::L2, "player.hint.code"),
                    (Hint::R2, "player.hint.sign_out"),
                ],
            },
            Card {
                table: "device",
                name: "player.cmd.device",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::LR, "player.hint.adjust"),
                    (Hint::A, "player.hint.toggle"),
                    (Hint::B, "player.hint.back"),
                ],
            },
            Card {
                table: "smartCode",
                name: "player.cmd.smart_code",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.type"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.erase"),
                    (Hint::Start, "player.hint.make_qr"),
                ],
            },
            Card {
                table: "smartQr",
                name: "player.cmd.smart_qr",
                binds: &[(Hint::B, "player.hint.back")],
            },
            Card {
                table: "wifi",
                name: "player.cmd.wifi",
                binds: &[
                    (Hint::A, "player.hint.new_pin"),
                    (Hint::B, "player.hint.stop"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_files",
        cards: &[
            Card {
                table: "files",
                name: "player.cmd.files",
                binds: &[
                    (Hint::A, "player.hint.open"),
                    (Hint::B, "player.hint.up"),
                    (Hint::X, "player.hint.actions"),
                    (Hint::Y, "player.hint.mark"),
                    (Hint::L1, "player.hint.shortcuts"),
                    (Hint::R1, "player.hint.paste"),
                    (Hint::L2R2, "player.hint.skip8"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "archive",
                name: "player.cmd.archive",
                binds: &[
                    (Hint::A, "player.hint.open"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.actions"),
                    (Hint::Y, "player.hint.mark"),
                    (Hint::L2R2, "player.hint.skip8"),
                ],
            },
            Card {
                table: "editor",
                name: "player.cmd.editor",
                binds: &[
                    (Hint::A, "player.hint.edit"),
                    (Hint::B, "player.hint.exit"),
                    (Hint::X, "player.hint.menu"),
                    (Hint::Y, "player.hint.new_line"),
                    (Hint::L1R1, "player.hint.ten_lines"),
                ],
            },
            Card {
                table: "medialist",
                name: "player.cmd.medialist",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::A, "player.hint.play"),
                    (Hint::B, "player.hint.back"),
                ],
            },
            Card {
                table: "pdf",
                name: "player.cmd.pdf",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.reader"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.zoom"),
                    (Hint::Y, "player.hint.text"),
                    (Hint::L1R1, "player.hint.page"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_keyboards",
        cards: &[
            Card {
                table: "urlkb",
                name: "player.cmd.urlkb",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.type"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.erase"),
                    (Hint::Start, "player.hint.save"),
                ],
            },
            Card {
                table: "kbfm",
                name: "player.cmd.kbfm",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.type"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.erase"),
                    (Hint::Start, "player.hint.ok"),
                ],
            },
            Card {
                table: "progress",
                name: "player.cmd.progress",
                binds: &[(Hint::B, "player.hint.cancel")],
            },
            Card {
                table: "diag",
                name: "player.cmd.diag",
                binds: &[
                    (Hint::UD, "player.hint.choose"),
                    (Hint::A, "player.hint.execute"),
                    (Hint::B, "player.hint.back"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_spotify_setup",
        cards: &[
            Card {
                table: "spOff",
                name: "player.cmd.sp_off",
                binds: &[
                    (Hint::A, "player.hint.set_up"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.learn_more"),
                    (Hint::L1R1, "player.hint.tabs"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "spSetup",
                name: "player.cmd.sp_setup",
                binds: &[
                    (Hint::A, "player.hint.continue"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.spotify_terms"),
                ],
            },
            Card {
                table: "spKeyQr",
                name: "player.cmd.sp_key_qr",
                binds: &[
                    (Hint::A, "player.hint.new_pin"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.type_here"),
                ],
            },
            Card {
                table: "spKeyKb",
                name: "player.cmd.sp_key_kb",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.type"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.erase"),
                    (Hint::Start, "player.hint.save"),
                ],
            },
            Card {
                table: "spDone",
                name: "player.cmd.sp_done",
                binds: &[
                    (Hint::A, "player.hint.continue"),
                    (Hint::B, "player.hint.close"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_spotify_play",
        cards: &[
            Card {
                table: "spWait",
                name: "player.cmd.sp_wait",
                binds: &[
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.rename"),
                    (Hint::Y, "player.hint.library"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "spMusic",
                name: "player.cmd.sp_music",
                binds: &[
                    (Hint::LR, "player.hint.seek10"),
                    (Hint::A, "player.hint.pause"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.queue"),
                    (Hint::Y, "player.hint.library"),
                    (Hint::L1R1, "player.hint.track"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "spLib",
                name: "player.cmd.sp_lib",
                binds: &[
                    (Hint::A, "player.hint.open"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.player"),
                    (Hint::Y, "player.hint.search"),
                    (Hint::L1R1, "player.hint.tabs"),
                    (Hint::L2R2, "player.hint.section"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "spList",
                name: "player.cmd.sp_list",
                binds: &[
                    (Hint::A, "player.hint.play"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.player"),
                    (Hint::Y, "player.hint.shuffle"),
                    (Hint::L1R1, "player.hint.tabs"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "spSearch",
                name: "player.cmd.sp_search",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.type"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.erase"),
                    (Hint::R1, "player.hint.clear"),
                    (Hint::Start, "player.hint.search"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_spotify_notices",
        cards: &[
            Card {
                table: "spLink",
                name: "player.cmd.sp_link",
                binds: &[
                    (Hint::A, "player.hint.new_pin"),
                    (Hint::B, "player.hint.not_now"),
                    (Hint::L1R1, "player.hint.tabs"),
                ],
            },
            Card {
                table: "spPremium",
                name: "player.cmd.sp_premium",
                binds: &[
                    (Hint::A, "player.hint.other_key"),
                    (Hint::B, "player.hint.back"),
                ],
            },
            Card {
                table: "spBadKey",
                name: "player.cmd.sp_bad_key",
                binds: &[
                    (Hint::A, "player.hint.send_again"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.type_here"),
                ],
            },
            Card {
                table: "spOffline",
                name: "player.cmd.sp_offline",
                binds: &[
                    (Hint::A, "player.hint.retry"),
                    (Hint::B, "player.hint.back"),
                    (Hint::L1R1, "player.hint.tabs"),
                ],
            },
            Card {
                table: "spElsewhere",
                name: "player.cmd.sp_elsewhere",
                binds: &[
                    (Hint::A, "player.hint.play_here"),
                    (Hint::B, "player.hint.back"),
                    (Hint::Y, "player.hint.library"),
                    (Hint::L1R1, "player.hint.tabs"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_spotify_texts",
        cards: &[
            Card {
                table: "spInfo",
                name: "player.cmd.sp_info",
                binds: &[
                    (Hint::A, "player.hint.set_up"),
                    (Hint::B, "player.hint.close"),
                ],
            },
            Card {
                table: "spTerms",
                name: "player.cmd.sp_terms",
                binds: &[(Hint::B, "player.hint.back")],
            },
            Card {
                table: "spName",
                name: "player.cmd.sp_name",
                binds: &[
                    (Hint::DPad, "player.hint.move"),
                    (Hint::A, "player.hint.type"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.delete"),
                    (Hint::Start, "player.hint.save"),
                ],
            },
        ],
    },
    Page {
        title: "player.cmd.page_spotify_artists",
        cards: &[
            Card {
                table: "spArtist",
                name: "player.cmd.sp_artist",
                binds: &[
                    (Hint::DPad, "player.hint.navigate"),
                    (Hint::A, "player.hint.play_or_open"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.player"),
                    (Hint::Y, "player.hint.shuffle"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
            Card {
                table: "spRecent",
                name: "player.cmd.sp_recent",
                binds: &[
                    (Hint::A, "player.hint.play"),
                    (Hint::B, "player.hint.back"),
                    (Hint::X, "player.hint.player"),
                    (Hint::Y, "player.hint.search"),
                    (Hint::L1R1, "player.hint.tabs"),
                    (Hint::L2R2, "player.hint.section"),
                    (Hint::Start, "player.hint.pause"),
                    (Hint::Select, "player.hint.options"),
                ],
            },
        ],
    },
];
