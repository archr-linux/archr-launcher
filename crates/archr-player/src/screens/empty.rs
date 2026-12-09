//! S07a, the music library, in its empty state: no library yet (the scan
//! comes with Task 8) or the daemon away. The tabs, top bar and footer are
//! the mock-up's; the list and side art replace the message later.
use crate::app::{Cx, Frame};
use crate::chrome::{self, style, Tab};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use archr_ui::kit::{Align, Face, Glyph};
use sdl2::rect::Rect;

/// `controls.js`, `library`: the footer of S07a (A, X, Y, B).
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::X, "player.hint.player"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];

/// The mock-ups' tabs (`media.js`, LIB_TABS), search as an icon.
pub const TABS: [&str; 6] = [
    "player.tab.music",
    "player.tab.videos",
    "player.tab.artists",
    "player.tab.albums",
    "player.tab.folders",
    "player.tab.favorites",
];

pub struct LibraryEmpty {
    dirty: bool,
}

impl LibraryEmpty {
    pub fn new() -> Self {
        LibraryEmpty { dirty: true }
    }
}

impl Default for LibraryEmpty {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen for LibraryEmpty {
    fn id(&self) -> ScreenId {
        ScreenId::S07a
    }

    fn input(&mut self, b: Button, _cx: &mut Cx) -> Nav {
        match b {
            Button::B => Nav::Pop,
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.crumb.home")),
            &cx.t("player.title.library"),
        )?;
        let mut tabs: Vec<Tab> = TABS.iter().map(|k| Tab::Text(cx.t(k))).collect();
        tabs.push(Tab::Icon(Glyph::Search));
        let top = chrome::tabs(f, cx, &tabs, 0)?;
        let bottom = m.h as i32 - m.foot_h;
        let width = (m.w as i32 - 2 * m.pad).max(1) as u32;

        // The message, centered in the content area.
        let icon = m.px(40.);
        let h2 = style(Face::Semibold, m.px(18.) as u16, cx.theme.text);
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let warn = style(Face::Regular, m.small_px, cx.theme.warning);
        let away = !cx.daemon.connected();
        let lines = [
            (cx.t("player.empty.music"), h2, true),
            (
                cx.i18n.format(
                    "player.empty.music_hint",
                    &[("path", "/storage/roms/music")],
                ),
                sub,
                true,
            ),
            (cx.t("player.daemon.away"), warn, away),
        ];
        let gap = m.px(6.);
        let mut total = icon + m.px(12.);
        for (_, st, shown) in &lines {
            if *shown {
                total += chrome::line_h(st.size) as i32 + gap;
            }
        }
        let mut y = top + ((bottom - top) - total).max(0) / 2;
        f.icon(
            Glyph::FolderOpen,
            Rect::new((m.w as i32 - icon) / 2, y, icon as u32, icon as u32),
            cx.theme.muted,
        )?;
        y += icon + m.px(12.);
        for (text, st, shown) in &lines {
            if !*shown {
                continue;
            }
            let h = chrome::line_h(st.size);
            f.text(text, *st, Rect::new(m.pad, y, width, h), Align::Center)?;
            y += h as i32 + gap;
        }

        chrome::footer(f, cx, HINTS)?;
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
