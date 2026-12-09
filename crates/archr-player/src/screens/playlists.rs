//! S21, the saved playlists (`tools.js`, s21-playlists; KPlayer's mode 19):
//! the lists of the playlists folder, newest first, with the focused one's
//! cover mosaic, name and length at the side (above the list on square
//! screens). A plays the list, Y deletes it after a question (the
//! mock-ups' `.dialog`, `controls.js` `confirm`), B goes back
//! (`controls.js`, `playlists`).
//!
//! A list is read only when its row is on screen (or focused), once; what
//! a row shows is kept until the list changes.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::playlists::{self, DIR};
use crate::screens::ui::{self, Icon, Lead, Row, Scroll};
use crate::screens::{self, icons};
use archr_player_proto::{Command, Kind};
use archr_ui::kit::{Align, Face, Glyph, Rgba, Style};
use sdl2::rect::Rect;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `controls.js`, `playlists`.
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::Y, "player.hint.delete"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `confirm`.
const CONFIRM_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.confirm"),
    (Hint::LR, "player.hint.choose"),
    (Hint::B, "player.hint.cancel"),
];
/// The row tiles' pink (`icBg: '#FF375F'`).
const TILE: Rgba = Rgba {
    r: 0xFF,
    g: 0x37,
    b: 0x5F,
    a: 0xFF,
};
/// `.scrim` (#000000C2) and `.dialog` (#2A2A33D9).
const SCRIM: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0xC2,
};
const DIALOG_FILL: Rgba = Rgba {
    r: 0x2A,
    g: 0x2A,
    b: 0x33,
    a: 0xD9,
};
/// Most covers in the mosaic.
const MOSAIC: usize = 4;

/// What a row shows of its list.
#[derive(Clone, Debug, Default)]
struct Summary {
    tracks: usize,
    /// Seconds, when every song's length is known.
    secs: Option<u64>,
    /// Songs whose covers make the mosaic (different folders first).
    covers: Vec<PathBuf>,
}

struct List {
    path: PathBuf,
    name: String,
    summary: Option<Summary>,
}

pub struct Playlists {
    lists: Vec<List>,
    scroll: Scroll,
    /// Y's question, open: whether "Apagar" (true) or "Cancelar" has the
    /// focus.
    confirm: Option<bool>,
    asked: Vec<PathBuf>,
    /// The folder may have changed (back from another screen).
    stale: bool,
    dirty: bool,
}

/// The lengths the library knows of `paths`, in one pass over the index.
fn known_lengths(cx: &Cx, paths: &[&Path]) -> HashMap<PathBuf, u32> {
    let wanted: std::collections::HashSet<&Path> = paths.iter().copied().collect();
    let index = cx.library.index();
    index
        .entries
        .iter()
        .filter(|e| wanted.contains(e.path.as_path()))
        .filter_map(|e| e.duration.map(|d| (e.path.clone(), d)))
        .collect()
}

fn summarize(cx: &Cx, path: &Path) -> Summary {
    let songs = playlists::load_timed(path).unwrap_or_default();
    let paths: Vec<&Path> = songs.iter().map(|(i, _)| Path::new(&i.path)).collect();
    let known = known_lengths(cx, &paths);
    let mut secs = Some(0u64);
    for (item, given) in &songs {
        let len = known.get(Path::new(&item.path)).copied().or(*given);
        secs = match (secs, len) {
            (Some(total), Some(l)) => Some(total + u64::from(l)),
            _ => None,
        };
    }
    // Covers: songs that are here, one per folder first.
    let here: Vec<&Path> = paths.iter().copied().filter(|p| p.is_file()).collect();
    let mut covers: Vec<PathBuf> = Vec::with_capacity(MOSAIC);
    for p in &here {
        if covers.len() == MOSAIC {
            break;
        }
        if !covers.iter().any(|c| c.parent() == p.parent()) {
            covers.push(p.to_path_buf());
        }
    }
    for p in &here {
        if covers.len() == MOSAIC {
            break;
        }
        if !covers.iter().any(|c| c == p) {
            covers.push(p.to_path_buf());
        }
    }
    Summary {
        tracks: songs.len(),
        secs: secs.filter(|_| !songs.is_empty()),
        covers,
    }
}

/// "1 h 04 min" or "52 min".
fn length(cx: &Cx, secs: u64) -> String {
    let minutes = (secs + 30) / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    if h > 0 {
        cx.i18n.format(
            "player.length.hours",
            &[("h", &h.to_string()), ("m", &format!("{m:02}"))],
        )
    } else {
        cx.i18n
            .format("player.length.minutes", &[("m", &m.to_string())])
    }
}

/// "18 faixas · 1 h 04 min".
fn subtitle(cx: &Cx, s: &Summary) -> String {
    let count = cx.i18n.plural(
        "player.count.tracks",
        s.tracks as f64,
        &[("count", &s.tracks.to_string())],
    );
    match s.secs {
        Some(secs) if secs > 0 => format!("{count} · {}", length(cx, secs)),
        _ => count,
    }
}

impl Playlists {
    pub fn new(cx: &mut Cx) -> Self {
        let mut s = Playlists {
            lists: Vec::new(),
            scroll: Scroll::default(),
            confirm: None,
            asked: Vec::with_capacity(MOSAIC + 1),
            stale: false,
            dirty: true,
        };
        s.reload(cx);
        s
    }

    /// Reads the folder again (after a delete; on open).
    fn reload(&mut self, cx: &Cx) {
        self.lists = playlists::list_in(&cx.at(DIR))
            .into_iter()
            .map(|path| List {
                name: path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path,
                summary: None,
            })
            .collect();
        self.scroll.clamp(self.lists.len());
        self.stale = false;
        self.dirty = true;
    }

    /// The lists shown, by file.
    pub fn lists(&self) -> Vec<&Path> {
        self.lists.iter().map(|l| l.path.as_path()).collect()
    }

    /// Whether the delete question is open.
    pub fn confirming(&self) -> bool {
        self.confirm.is_some()
    }

    fn summary(&mut self, cx: &Cx, i: usize) -> Summary {
        let list = &mut self.lists[i];
        list.summary
            .get_or_insert_with(|| summarize(cx, &list.path))
            .clone()
    }

    fn play(&mut self, cx: &mut Cx) -> Nav {
        let Some(list) = self.lists.get(self.scroll.focus) else {
            return Nav::Stay;
        };
        let items = match playlists::load(&list.path) {
            Ok(items) => items,
            Err(e) => {
                log::warn!("Arch Player: {}: {e}", list.path.display());
                Vec::new()
            }
        };
        if items.is_empty() {
            cx.say(cx.t("player.toast.playlist_empty"));
            return Nav::Stay;
        }
        if screens::load(cx, Kind::Music, items, 0) {
            screens::open(ScreenId::S08a)
        } else {
            Nav::Stay
        }
    }

    fn delete(&mut self, cx: &mut Cx) {
        let Some(list) = self.lists.get(self.scroll.focus) else {
            return;
        };
        match playlists::delete_in(&cx.at(DIR), &list.path) {
            Ok(()) => cx.say(cx.t("player.toast.playlist_deleted")),
            Err(e) => {
                log::warn!("Arch Player: delete {}: {e}", list.path.display());
                cx.say(cx.t("player.toast.playlist_delete_failed"));
            }
        }
        self.reload(cx);
    }

    /// The mosaic: four covers (one fills it alone, two or three repeat),
    /// rounded only at its outer corners.
    fn draw_mosaic(
        &self,
        f: &mut Frame,
        cx: &Cx,
        rect: Rect,
        covers: &[PathBuf],
    ) -> Result<(), String> {
        let radius = 16. * cx.m.scale;
        let mark = Icon::Svg(icons::LIST_MUSIC);
        let side = rect.width();
        if covers.len() <= 1 {
            return ui::cover(
                f,
                cx,
                covers.first().map(PathBuf::as_path),
                side,
                rect,
                radius,
                mark,
            );
        }
        let q = rect.width() as i32 / 2;
        let qh = rect.height() as i32 / 2;
        let r = (radius.ceil() as i32).min(q.min(qh));
        let ask = q as u32;
        for n in 0..MOSAIC {
            let (col, row) = ((n % 2) as i32, (n / 2) as i32);
            let cell = Rect::new(
                rect.x() + col * q,
                rect.y() + row * qh,
                (if col == 0 { q } else { rect.width() as i32 - q }) as u32,
                (if row == 0 {
                    qh
                } else {
                    rect.height() as i32 - qh
                }) as u32,
            );
            let path = Some(covers[n % covers.len()].as_path());
            // The cell rounded at its four corners, then its three inner
            // corners drawn again square: only the mosaic's outer corner
            // stays round (one radius per mesh in `Geometry::cover`).
            f.canvas.set_clip_rect(Some(cell));
            let mut drawn = ui::cover(f, cx, path, ask, cell, radius, mark);
            for (cx_, cy_) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                if drawn.is_err() || (cx_ == col && cy_ == row) {
                    continue;
                }
                let corner = Rect::new(
                    if cx_ == 0 { cell.x() } else { cell.right() - r },
                    if cy_ == 0 {
                        cell.y()
                    } else {
                        cell.bottom() - r
                    },
                    r.max(1) as u32,
                    r.max(1) as u32,
                );
                f.canvas.set_clip_rect(Some(corner));
                drawn = ui::cover(f, cx, path, ask, cell, 0., mark);
            }
            f.canvas.set_clip_rect(None);
            drawn?;
        }
        Ok(())
    }

    fn draw_confirm(&self, f: &mut Frame, cx: &Cx, ok: bool) -> Result<(), String> {
        let m = cx.m;
        let s = m.scale;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., SCRIM)?;
        let name = self
            .lists
            .get(self.scroll.focus)
            .map(|l| l.name.as_str())
            .unwrap_or_default();
        // `.dialog`: 400 wide, padding 22 22 20, gap 12.
        let (pad, gap) = (m.px(22.), m.px(12.));
        let w = m.px(400.).min(m.w as i32 - 2 * m.pad);
        let inner = w - 2 * pad;
        let dt = Style {
            face: Face::Bold,
            size: ((19. * s - 0.01).ceil() as u16).max(1),
            color: cx.theme.text,
            tracking: (-0.01 * 19. * s * 64.).round() as i16,
        };
        let dd = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let text = cx
            .i18n
            .format("player.playlist.delete_text", &[("name", name)]);
        let lines = ui::wrap2(f, &text, dd, inner);
        let (icon, btn) = (m.px(44.), m.px(40.));
        let dt_h = (19. * 1.2 * s).round() as i32;
        let dd_line = (15. * 1.35 * s).round() as i32;
        let dd_h = dd_line * lines.len() as i32;
        let h = pad + icon + gap + dt_h + gap + dd_h + gap + m.px(4.) + btn + m.px(20.);
        let x = (m.w as i32 - w) / 2;
        let y = (m.h as i32 - h) / 2;
        f.panel(
            Rect::new(x, y, w as u32, h as u32),
            26. * s,
            (DIALOG_FILL, white(0x26), Some(white(0x33))),
        )?;
        let danger = cx.theme.danger;
        let mut ty = y + pad;
        let c = Rect::new(x + (w - icon) / 2, ty, icon as u32, icon as u32);
        f.fill(c, icon as f32 / 2. - 0.5, Rgba { a: 0x29, ..danger })?;
        f.icon(
            Glyph::Trash,
            ui::square(c.center().x(), c.center().y(), m.px(22.)),
            danger,
        )?;
        ty += icon + gap;
        let lh = line_h(dt.size) as i32;
        ui::line_centered(
            f,
            &cx.t("player.playlist.delete_title"),
            dt,
            x + pad,
            ty + dt_h / 2 - lh / 2,
            inner,
        )?;
        ty += dt_h + gap;
        let lh = line_h(dd.size) as i32;
        for l in &lines {
            ui::line_centered(f, l, dd, x + pad, ty + dd_line / 2 - lh / 2, inner)?;
            ty += dd_line;
        }
        ty += gap + m.px(4.);
        // `.btns`: Cancelar, then Apagar (`.btn.red`), gap 10.
        let bg = m.px(10.);
        let bw = (inner - bg) / 2;
        let label = style(Face::Semibold, m.body_px, cx.theme.text);
        for (n, (key, on)) in [("player.hint.cancel", !ok), ("player.playlist.delete", ok)]
            .iter()
            .enumerate()
        {
            let r = Rect::new(x + pad + n as i32 * (bw + bg), ty, bw as u32, btn as u32);
            let fill = if n == 1 { danger } else { white(0x1F) };
            f.fill(r, btn as f32 / 2. - 0.5, fill)?;
            if *on {
                ui::ring(f, cx, r, btn as f32 / 2., 2.)?;
            }
            let lh = line_h(label.size) as i32;
            let st = if n == 1 {
                Style {
                    color: white(0xFF),
                    ..label
                }
            } else {
                label
            };
            f.text(
                &cx.t(key),
                st,
                Rect::new(r.x(), r.center().y() - lh / 2, r.width(), lh as u32),
                Align::Center,
            )?;
        }
        chrome::footer_with(f, cx, CONFIRM_HINTS, false)
    }
}

impl Screen for Playlists {
    fn id(&self) -> ScreenId {
        ScreenId::S21
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        if self.stale {
            self.reload(cx);
        }
        self.dirty = true;
        if let Some(ok) = self.confirm {
            match b {
                Button::Left | Button::Right => self.confirm = Some(!ok),
                Button::A => {
                    self.confirm = None;
                    if ok {
                        self.delete(cx);
                    }
                }
                Button::B => self.confirm = None,
                _ => {}
            }
            return Nav::Stay;
        }
        let len = self.lists.len();
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
                Nav::Stay
            }
            Button::Down => {
                self.scroll.step(len, 1);
                Nav::Stay
            }
            Button::A => self.play(cx),
            Button::Y if len > 0 => {
                // The mock-ups focus the action ("Apagar").
                self.confirm = Some(true);
                Nav::Stay
            }
            Button::B => Nav::Pop,
            Button::Start => {
                screens::command(cx, Command::Toggle);
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        if self.stale {
            self.reload(cx);
        }
        self.dirty = false;
        let m = cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.title.options")),
            &cx.t("player.title.playlists"),
        )?;
        let top = m.top_h;
        let bottom = m.h as i32 - m.foot_h;
        if self.lists.is_empty() {
            ui::empty(
                f,
                cx,
                (top, bottom),
                &cx.t("player.empty.playlists"),
                Some(&cx.t("player.empty.playlists_hint")),
            )?;
            chrome::footer_with(f, cx, &HINTS[2..], false)?;
            return ui::toast(f, cx);
        }
        // `.pls`: list | side (196, gap 16); square: side row above.
        let square = m.class == Class::Square;
        let side = m.cover;
        let gap = m.px(16.);
        let (left, right) = (m.pad, m.w as i32 - m.pad);
        let (list, art) = if square {
            let list_top = top + side + gap;
            (
                Rect::new(
                    left,
                    list_top,
                    (right - left) as u32,
                    (bottom - list_top).max(1) as u32,
                ),
                Rect::new(left, top, (right - left) as u32, side as u32),
            )
        } else {
            let list_w = right - left - gap - side;
            (
                Rect::new(
                    left,
                    top,
                    list_w.max(1) as u32,
                    (bottom - top).max(1) as u32,
                ),
                Rect::new(
                    left + list_w + gap,
                    top,
                    side as u32,
                    (bottom - top).max(1) as u32,
                ),
            )
        };
        let pitch = m.row2_h + m.row_gap;
        let lines = ((list.height() as i32 + m.px(8.) + m.row_gap) / pitch.max(1)).max(1) as usize;
        let first = self.scroll.view(self.lists.len(), 1, lines);
        let last = self.lists.len().min(first + lines);
        let focus = self.scroll.focus;
        let focused = self.summary(cx, focus);
        // The mosaic's covers only (rows have tiles).
        self.asked.clear();
        self.asked.extend(focused.covers.iter().cloned());
        ui::ask_playing(cx, &mut self.asked);
        let ask = if focused.covers.len() <= 1 {
            side
        } else {
            side / 2
        } as u32;
        f.covers.request(&self.asked, ask);

        let mut y = list.y();
        for i in first..last {
            let sum = self.summary(cx, i);
            let sub = subtitle(cx, &sum);
            let mut row = Row::new(&self.lists[i].name);
            row.sub = Some(&sub);
            row.lead = Lead::Tile(TILE, Icon::Svg(icons::LIST_MUSIC));
            row.focus = i == focus;
            ui::row(
                f,
                cx,
                Rect::new(list.x(), y, list.width(), m.row2_h as u32),
                &row,
            )?;
            y += pitch;
        }

        // The focused list at the side.
        let mosaic = Rect::new(art.x(), art.y(), side as u32, side as u32);
        self.draw_mosaic(f, cx, mosaic, &focused.covers)?;
        let h2 = style(Face::Semibold, m.px(18.) as u16, cx.theme.text);
        let sub_st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let name = self.lists[focus].name.clone();
        let sub = subtitle(cx, &focused);
        let gap3 = m.px(3.);
        if square {
            let x = art.x() + side + m.px(14.);
            let w = art.right() - x;
            let total = line_h(h2.size) as i32 + gap3 + line_h(sub_st.size) as i32;
            let mut ty = art.y() + (side - total) / 2;
            ty += ui::line(f, &name, h2, x, ty, w)? + gap3;
            ui::line(f, &sub, sub_st, x, ty, w)?;
        } else {
            // `.side` gap 4 and the heading's margin 6.
            let mut ty = mosaic.bottom() + m.px(10.);
            ty += ui::line(f, &name, h2, art.x(), ty, side)? + gap3;
            ui::line(f, &sub, sub_st, art.x(), ty, side)?;
        }
        match self.confirm {
            Some(ok) => self.draw_confirm(f, cx, ok)?,
            None => chrome::footer_with(f, cx, HINTS, false)?,
        }
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.confirm.is_some() {
            CONFIRM_HINTS
        } else {
            HINTS
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.stale = true;
        self.dirty = true;
    }

    /// Nothing here shows what plays (the footer has no chip): the daemon's
    /// changes neither redraw nor read the folder again.
    fn playback(&mut self, _cx: &Cx) {}
}
