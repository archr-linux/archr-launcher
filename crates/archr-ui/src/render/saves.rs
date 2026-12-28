//! A game's save states (Saves) and screenshots (Screenshots, and one over
//! the whole screen), with the question before playing or deleting. The
//! list, the card and the grid sit in theme rectangles (`saves_*`,
//! `shots_grid`), like the details.
use super::details::{fit, lowered};
use super::*;
use crate::{
    primitives::crop,
    saves::{Action, Blocked, Kind, Save},
};

/// Saves rows, and the screenshot cells (4:3 near 138×104; their gap is
/// the theme's `[shots]` one, 12 px by default), at the 640×480 reference.
const ROW: f32 = 62.;
const ROW_GAP: f32 = 4.;
const CELL: f32 = 138.;

impl Ui<'_, '_> {
    /// A date in the locale's `key` pattern: {day} {d} {month} {month_name}
    /// {year} {time}.
    fn when(&self, unix: u64, key: &str) -> String {
        let Some(tm) = crate::status::local_time(unix) else {
            return String::new();
        };
        let clock_12 = self.shell.status.as_ref().is_some_and(Status::clock_12);
        let months = self.shell.catalog.text("saves.months");
        let month = usize::try_from(tm.tm_mon).unwrap_or(0);
        self.shell.catalog.format(
            key,
            &[
                ("day", &format!("{:02}", tm.tm_mday)),
                ("d", &tm.tm_mday.to_string()),
                ("month", &format!("{:02}", month + 1)),
                ("month_name", months.split(' ').nth(month).unwrap_or("")),
                ("year", &(tm.tm_year + 1900).to_string()),
                ("time", &crate::status::local_clock(unix, clock_12)),
            ],
        )
    }
    fn slot_name(&self, save: &Save) -> String {
        match save.slot {
            Some(n) => self
                .shell
                .catalog
                .format("saves.slot", &[("n", &n.to_string())]),
            None => self.shell.catalog.text("saves.auto"),
        }
    }
    /// A picture filling `rect` (cropped), or the image icon on a plain box.
    fn filled(
        &mut self,
        texture: Option<&Texture<'_>>,
        rect: Rect,
        radius: f32,
        theme: &Theme,
    ) -> Result<(), String> {
        let radius = self.px(radius) as f32;
        if let Some(texture) = texture {
            let size = texture.query();
            let part = crop((size.width, size.height), (rect.width(), rect.height()));
            return self
                .geometry
                .cover(&mut self.canvas, texture, rect, radius, 255, part);
        }
        self.rounded(rect, radius, theme.surface, Some(theme.border))?;
        let side = (rect.height() as f32 * 0.4).round().max(1.) as u32;
        let icon = Rect::new(
            rect.x() + (rect.width() - side) as i32 / 2,
            rect.y() + (rect.height() - side) as i32 / 2,
            side,
            side,
        );
        self.icon(Glyph::Image, icon, theme.dim_text)
    }
    /// `rect` shaded from `top` to `bottom`, a line at a time.
    fn veil(&mut self, rect: Rect, top: Rgba, bottom: Rgba) -> Result<(), String> {
        let h = rect.height().max(1);
        for line in 0..h {
            let t = line as f32 / (h - 1).max(1) as f32;
            let a = (f32::from(top.a) + (f32::from(bottom.a) - f32::from(top.a)) * t).round();
            self.canvas.set_draw_color(color(Rgba {
                a: a as u8,
                ..bottom
            }));
            self.canvas
                .fill_rect(Rect::new(rect.x(), rect.y() + line as i32, rect.width(), 1))?;
        }
        Ok(())
    }
    /// The bottom bar: a summary at the left, the buttons at the right.
    pub(super) fn progress_footer(
        &mut self,
        summary: &str,
        hints: &[(HintButton, &str)],
        theme: &Theme,
    ) -> Result<(), String> {
        let Frame { width, height, .. } = self.frame;
        let h = self.frame.size(theme.footer_height).round().max(1.) as u32;
        let y = height as i32 - h as i32;
        // The theme's hints ([hints], a capsule) need no rule above them.
        let placed = theme.screens.hints != crate::screens::Hints::default();
        if !self.has_frame("footer") && !placed {
            self.divider(0, y, width, theme.border)?;
        }
        // Outlined like the other footers, over a theme's picture.
        self.look.outlining = true;
        let drawn = self
            .placed_hints(hints, theme, (width, y, h))
            .and_then(|left| {
                self.label(
                    summary,
                    (Face::Regular, 13., theme.muted),
                    Rect::new(self.px(24.), y, (left - self.px(40.)).max(1) as u32, h),
                )
            });
        self.look.outlining = false;
        drawn
    }
    /// The path (or the theme's capsule header) over Saves or Screenshots;
    /// returns how far the content lowers.
    fn progress_crumbs(
        &mut self,
        (system, game): (&str, usize),
        key: &str,
        data: &dyn DataSource,
        theme: &Theme,
    ) -> Result<i32, String> {
        let name = data.games(system).get(game).map_or("", |g| g.name.as_str());
        let trail = format!(
            "{} / {name}",
            system_title(system, data, &self.shell.catalog)
        );
        let current = self.shell.catalog.text(key);
        self.game_header((&trail, name), &current, true, theme)
    }

    /// The game menu's value for Saves ("5 · last 2 h ago") and Screenshots.
    pub(super) fn progress_value(&self, app: &App, item: QuickItem) -> Option<(String, String)> {
        let progress = &app.progress;
        match item {
            QuickItem::Saves => {
                let count = progress.saves.len().to_string();
                let ago = progress
                    .latest()
                    .map(|at| self.shell.catalog.relative_time(at, self.frame.unix))
                    .unwrap_or_default();
                let full = self
                    .shell
                    .catalog
                    .format("menu.saves_value", &[("count", &count), ("ago", &ago)]);
                Some((full, count))
            }
            QuickItem::Shots => {
                let count = progress.shots.len().to_string();
                Some((count.clone(), count))
            }
            _ => None,
        }
    }

    pub(super) fn saves(
        &mut self,
        app: &App,
        game: (&str, usize),
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
    ) -> Result<(), String> {
        let lower = self.progress_crumbs(game, "menu.saves", data, theme)?;
        if theme.screens.saves.preview {
            self.saves_preview(app, theme, art, lower)?;
            return self.saves_footer(app, theme);
        }
        let Frame { width, height, .. } = self.frame;
        let saves = &app.progress.saves;
        let list = lowered(pixels(theme.saves_list, width, height), lower);
        let card = lowered(pixels(theme.saves_card, width, height), lower);
        let (row, gap) = (self.px(ROW), self.px(ROW_GAP));
        let visible = ((list.height() as i32 + gap) / (row + gap)).max(1) as usize;
        self.saves_page = visible;
        let first = app.cursor / visible * visible;
        for (n, save) in saves.iter().enumerate().skip(first).take(visible) {
            let y = list.y() + (n - first) as i32 * (row + gap);
            let rect = Rect::new(list.x(), y, list.width(), row as u32);
            let selected = n == app.cursor;
            if selected && !self.framed("selected", rect)? {
                let radius = self.frame.size(theme.radius_item);
                self.rounded(rect, radius, theme.highlight_bg, None)?;
            }
            let thumb = Rect::new(
                rect.x() + self.px(6.),
                y + (row - self.px(48.)) / 2,
                self.px(64.) as u32,
                self.px(48.) as u32,
            );
            let texture = save
                .picture
                .as_ref()
                .and_then(|path| art.thumbs.and_then(|cache| cache.peek(path)));
            self.filled(texture, thumb, 5., theme)?;
            let soft = selection(selected, theme.dim_text, theme.accent_text_secondary);
            let ago = self
                .shell
                .catalog
                .relative_time(save.saved, self.frame.unix);
            let x = thumb.right() + self.px(12.);
            let end = rect.right() - self.px(10.);
            // The date never loses characters: it shrinks, and when it
            // still does not fit beside the age the age gives way.
            let date = self.when(save.saved, "saves.date");
            let floor = self.frame.min_size();
            let age_w = self.measure(&ago, Face::Regular, 12.)? as i32;
            let beside = (end - age_w - self.px(8.) - x).max(1) as u32;
            let (room, date_size) = match self.shrink(&date, Face::Mono, 12., floor, beside)? {
                Some(size) => {
                    let style = (Face::Regular, 12., soft);
                    self.packed_label(&ago, style, (end, y, row as u32), u32::MAX, Align::Left)?;
                    (beside, size)
                }
                None => {
                    let room = (end - x).max(1) as u32;
                    let size = self.shrink(&date, Face::Mono, 12., floor, room)?;
                    (room, size.unwrap_or(floor))
                }
            };
            let ink = selection(selected, theme.text, theme.highlight_text);
            let face = selection(selected, Face::Regular, Face::Semibold);
            let title = self.slot_name(save);
            let line = Rect::new(x, y + self.px(11.), room, self.px(20.) as u32);
            let title_w = self.measure(&title, face, 15.)?.min(room);
            self.label(&title, (face, 15., ink), line)?;
            let note = self.shell.catalog.text("saves.on_exit");
            let note_w = self.measure(&note, Face::Regular, 11.)? as i32;
            // The automatic state says when it is written, where that fits.
            if save.slot.is_none() && title_w as i32 + self.px(23.) + note_w <= room as i32 {
                let icon_x = x + title_w as i32 + self.px(8.);
                let icon = self.frame.square(icon_x, line.y() + self.px(4.), 11.);
                self.icon(Glyph::Recent, icon, soft)?;
                let note_x = icon.right() + self.px(4.);
                let note_w = (x + room as i32 - note_x).max(1) as u32;
                self.label(
                    &note,
                    (Face::Regular, 11., soft),
                    Rect::new(note_x, line.y(), note_w, line.height()),
                )?;
            }
            let muted = selection(selected, theme.muted, theme.accent_text_secondary);
            self.label(
                &date,
                (Face::Mono, date_size, muted),
                Rect::new(x, y + self.px(34.), room, self.px(16.) as u32),
            )?;
        }

        // The selected state: its picture, facts and what playing it does.
        let selected = saves.get(app.cursor);
        let shot = Rect::new(
            card.x(),
            card.y(),
            card.width(),
            (card.width() * 3 / 4).min(card.height()),
        );
        self.rounded(shot, self.px(10.) as f32, theme.surface, Some(theme.border))?;
        let inner = Rect::new(
            shot.x() + 1,
            shot.y() + 1,
            shot.width().saturating_sub(2).max(1),
            shot.height().saturating_sub(2).max(1),
        );
        self.filled(art.picture, inner, 9., theme)?;
        let mut y = shot.bottom() + self.px(10.);
        if let Some(save) = selected {
            let facts = [
                (
                    "saves.saved_at",
                    self.when(save.saved, "saves.date_long"),
                    Face::Regular,
                ),
                ("saves.emulator", save.emulator.clone(), Face::Regular),
                (
                    "saves.size",
                    self.shell.catalog.size(save.bytes),
                    Face::Mono,
                ),
            ];
            let line = self.px(27.);
            for (key, value, face) in facts {
                if y + line > card.bottom() {
                    break;
                }
                let label = self.shell.catalog.text(key);
                let lw = self.measure(&label, Face::Regular, 13.)?;
                let room = card.width().saturating_sub(lw + self.px(12.) as u32).max(1);
                let floor = self.frame.min_size();
                let size = self
                    .shrink(&value, face, 13., floor, room)?
                    .unwrap_or(floor);
                let band = Rect::new(card.x(), y, card.width(), (line - 1) as u32);
                self.label(&label, (Face::Regular, 13., theme.muted), band)?;
                self.label_aligned(&value, (face, size, theme.text), band, Align::Right)?;
                self.divider(card.x(), y + line - 1, card.width(), theme.border)?;
                y += line;
            }
            let note = self.save_note(app, save);
            let lines = self.wrap(&note, Face::Regular, 12., card.width())?;
            let step = self.px(17.);
            y += self.px(8.);
            for text in lines {
                if y + step > card.bottom() {
                    break;
                }
                let band = Rect::new(card.x(), y, card.width(), step as u32);
                self.label(&text, (Face::Regular, 12., theme.muted), band)?;
                y += step;
            }
        }

        self.saves_footer(app, theme)
    }
    /// What playing `save` does, or why it cannot.
    fn save_note(&self, app: &App, save: &Save) -> String {
        match (save.kind, save.slot) {
            _ if !save.playable => self.shell.catalog.text("saves.note_other"),
            (Kind::RetroArch, _) if app.progress.blocked == Some(Blocked::Hardcore) => {
                self.shell.catalog.text("saves.note_hardcore")
            }
            (Kind::RetroArch, _) if app.progress.blocked == Some(Blocked::Netplay) => {
                self.shell.catalog.text("saves.note_netplay")
            }
            (Kind::RetroArch, Some(n)) => self
                .shell
                .catalog
                .format("saves.note_slot", &[("n", &n.to_string())]),
            (Kind::RetroArch, None) => self.shell.catalog.text("saves.note_auto"),
            (Kind::Standalone, _) => self.shell.catalog.text("saves.note_state"),
        }
    }
    /// The saves' count and size, and the buttons.
    fn saves_footer(&mut self, app: &App, theme: &Theme) -> Result<(), String> {
        let saves = &app.progress.saves;
        let selected = saves.get(app.cursor);
        let total: u64 = saves.iter().map(|s| s.bytes).sum();
        let summary = self.shell.catalog.plural(
            "saves.total",
            saves.len() as f64,
            &[
                ("count", &saves.len().to_string()),
                ("size", &self.shell.catalog.size(total)),
            ],
        );
        let mut hints: Vec<(HintButton, &str)> = Vec::new();
        if selected.is_some_and(|save| app.can_play(save)) {
            hints.push(('A'.into(), "hint.play_here"));
        }
        hints.extend([('X'.into(), "hint.delete"), ('B'.into(), "hint.back")]);
        self.progress_footer(&summary, &hints, theme)
    }

    /// The selected state's picture large in the card's place, its name
    /// and when it was saved over its foot; the states in a group of glass
    /// in the list's place, each with its picture.
    fn saves_preview(
        &mut self,
        app: &App,
        theme: &Theme,
        art: Art<'_, '_>,
        lower: i32,
    ) -> Result<(), String> {
        let Frame { width, height, .. } = self.frame;
        let style = theme.screens.saves;
        let saves = &app.progress.saves;
        let card = lowered(pixels(theme.saves_card, width, height), lower);
        let list = lowered(pixels(theme.saves_list, width, height), lower);
        // The picture, 4:3 as wide as the card allows with what playing
        // the state does whole under it: a shorter card (a lower screen, a
        // header's title line) takes a smaller picture, never the note.
        let note = saves.get(app.cursor).map(|save| self.save_note(app, save));
        let step = self.px(17.);
        let mut h = (card.width() * 3 / 4).min(card.height());
        let mut w = (h * 4 / 3).min(card.width());
        let mut lines = Vec::new();
        for _ in 0..3 {
            if let Some(note) = &note {
                lines = self.wrap(note, Face::Regular, 12., w)?;
            }
            let under = if lines.is_empty() {
                0
            } else {
                self.px(14.) + step * lines.len() as i32
            };
            let room = (card.height() as i32 - under).max(card.height() as i32 / 2) as u32;
            if h <= room {
                break;
            }
            h = room;
            w = (h * 4 / 3).min(card.width());
        }
        let shot = Rect::new(card.x(), card.y(), w, h);
        let radius = self.px(16.) as f32;
        self.cast_shadow(shot, radius)?;
        match art.picture {
            Some(texture) => {
                let size = texture.query();
                let part = crop((size.width, size.height), (shot.width(), shot.height()));
                self.geometry
                    .cover(&mut self.canvas, texture, shot, radius, 255, part)?;
            }
            None => self.filled(None, shot, 16., theme)?,
        }
        if let Some(save) = saves.get(app.cursor) {
            let foot = self.px(64.).min(shot.height() as i32);
            let band = Rect::new(shot.x(), shot.bottom() - foot, shot.width(), foot as u32);
            let shade = Rgba {
                a: 230,
                ..theme.background
            };
            self.veil(band, Rgba { a: 0, ..shade }, shade)?;
            let x = shot.x() + self.px(16.);
            let room = shot.width().saturating_sub(self.px(32.) as u32).max(1);
            let title = self.slot_name(save);
            let size = self
                .shrink(&title, Face::Bold, 20., 13., room)?
                .unwrap_or(13.);
            self.label(
                &title,
                (Face::Bold, size, theme.text),
                Rect::new(x, shot.bottom() - self.px(48.), room, self.px(24.) as u32),
            )?;
            let ago = self
                .shell
                .catalog
                .relative_time(save.saved, self.frame.unix);
            let date = self.when(save.saved, "saves.date_long");
            let line = self
                .shell
                .catalog
                .format("saves.saved_line", &[("date", &date), ("ago", &ago)]);
            let size = self
                .shrink(&line, Face::Regular, 12., 10., room)?
                .unwrap_or(10.);
            self.label(
                &line,
                (Face::Regular, size, theme.text_secondary),
                Rect::new(x, shot.bottom() - self.px(24.), room, self.px(16.) as u32),
            )?;
        }
        // What playing it does, under the picture.
        let mut y = shot.bottom() + self.px(14.);
        for text in &lines {
            if y + step > card.bottom() {
                break;
            }
            let band = Rect::new(shot.x(), y, shot.width(), step as u32);
            self.label(text, (Face::Regular, 12., theme.muted), band)?;
            y += step;
        }
        // The list in a group of glass, a page at a time.
        let row = self.px(style.row * 480.);
        let visible = (list.height() as i32 / row).max(1) as usize;
        self.saves_page = visible;
        let first = app.cursor / visible * visible;
        let shown = saves.len().saturating_sub(first).min(visible) as i32;
        if shown == 0 {
            return Ok(());
        }
        let group = Rect::new(list.x(), list.y(), list.width(), (shown * row) as u32);
        self.glass(group, self.px(16.) as f32, &theme.glass_or_default())?;
        let thumb_w = self.px(style.thumb * 480.);
        for (n, save) in saves.iter().enumerate().skip(first).take(visible) {
            let y = list.y() + (n - first) as i32 * row;
            let rect = Rect::new(list.x(), y, list.width(), row as u32);
            let selected = n == app.cursor;
            if selected {
                let band = Rect::new(
                    rect.x() + self.px(4.),
                    y + self.px(3.),
                    rect.width().saturating_sub(self.px(8.) as u32).max(1),
                    (row - self.px(6.)).max(1) as u32,
                );
                let lit = Rgba {
                    a: 0x24,
                    ..theme.text
                };
                self.rounded(band, self.px(12.) as f32, lit, None)?;
            } else if n + 1 < first + shown as usize && n + 1 != app.cursor {
                let inset = self.px(12.) + thumb_w + self.px(12.);
                self.divider(
                    rect.x() + inset,
                    rect.bottom(),
                    rect.width()
                        .saturating_sub(inset as u32 + self.px(12.) as u32),
                    Rgba {
                        a: 0x1A,
                        ..theme.text
                    },
                )?;
            }
            let th = (thumb_w * 3 / 4).min(row - self.px(10.)).max(1);
            let thumb = Rect::new(
                rect.x() + self.px(12.),
                y + (row - th) / 2,
                thumb_w.max(1) as u32,
                th as u32,
            );
            let texture = save
                .picture
                .as_ref()
                .and_then(|path| art.thumbs.and_then(|cache| cache.peek(path)));
            self.filled(texture, thumb, 6., theme)?;
            let x = thumb.right() + self.px(12.);
            let room = (rect.right() - self.px(12.) - x).max(1) as u32;
            let face = if selected {
                Face::Semibold
            } else {
                Face::Regular
            };
            let middle = y + row / 2;
            self.label(
                &self.slot_name(save),
                (face, 14., theme.text),
                Rect::new(x, middle - self.px(19.), room, self.px(19.) as u32),
            )?;
            let ago = self
                .shell
                .catalog
                .relative_time(save.saved, self.frame.unix);
            self.label(
                &ago,
                (Face::Regular, 12., theme.text_secondary),
                Rect::new(x, middle + self.px(1.), room, self.px(16.) as u32),
            )?;
        }
        Ok(())
    }

    pub(super) fn shots(
        &mut self,
        app: &App,
        game: (&str, usize),
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
    ) -> Result<(), String> {
        let lower = self.progress_crumbs(game, "menu.shots", data, theme)?;
        let Frame { width, height, .. } = self.frame;
        let shots = &app.progress.shots;
        let grid = lowered(pixels(theme.shots_grid, width, height), lower);
        let style = theme.screens.shots;
        let gap = self.px(style.gap * 480.);
        // As many cells near the reference width as fit, stretched to fill,
        // or the theme's columns.
        let columns = match style.columns {
            0 => ((grid.width() as i32 + gap) / (self.px(CELL) + gap)).max(1),
            n => n as i32,
        };
        let cell_w = ((grid.width() as i32 - gap * (columns - 1)) / columns).max(1);
        let cell_h = (cell_w * 104 / 138).max(1);
        // Grouped by when they were taken: this week, then before, each
        // under its title and starting a row of its own.
        let week = self.frame.unix.saturating_sub(7 * 86_400);
        let sorted = shots.windows(2).all(|w| w[0].taken >= w[1].taken);
        let sections = style.sections && sorted;
        let split = shots
            .iter()
            .position(|s| s.taken < week)
            .filter(|_| sections);
        self.shots_split = split.filter(|&n| n > 0);
        let title_h = if sections { self.px(28.) } else { 0 };
        let titles = if sections { 2 } else { 0 };
        let rows = ((grid.height() as i32 - title_h * titles + gap) / (cell_h + gap)).max(1);
        let page = (columns * rows) as usize;
        self.shots_grid = (columns as usize, page);
        let first = app.cursor / page * page;
        let radius = self.px(style.radius * 480.) as f32;
        // Where each section starts on this page, and its row there.
        let split_here = self.shots_split.filter(|&n| n > first && n < first + page);
        let before = split_here.map_or(0, |n| n - first) as i32;
        let rows_before = (before + columns - 1) / columns;
        let place = |n: usize| -> Rect {
            let (k, top) = match split_here {
                Some(at) if n >= at => (
                    (n - at) as i32,
                    grid.y() + 2 * title_h + rows_before * (cell_h + gap),
                ),
                _ => ((n - first) as i32, grid.y() + title_h),
            };
            Rect::new(
                grid.x() + k % columns * (cell_w + gap),
                top + k / columns * (cell_h + gap),
                cell_w as u32,
                cell_h as u32,
            )
        };
        if sections && first < shots.len() {
            let older = |n: usize| split.is_some_and(|at| n >= at);
            let mut heads = vec![(first, older(first))];
            if let Some(at) = split_here {
                heads.push((at, true));
            }
            for (n, old) in heads {
                let key = if old {
                    "shots.earlier"
                } else {
                    "shots.this_week"
                };
                let cell = place(n);
                let at = Rect::new(
                    grid.x(),
                    cell.y() - title_h,
                    grid.width(),
                    (title_h - self.px(6.)).max(1) as u32,
                );
                self.label(
                    &self.shell.catalog.text(key),
                    (Face::Bold, 15., theme.text),
                    at,
                )?;
            }
        }
        for (n, shot) in shots.iter().enumerate().skip(first).take(page) {
            let cell = place(n);
            let grow = |r: Rect, by: i32| {
                Rect::new(
                    r.x() - by,
                    r.y() - by,
                    (r.width() as i32 + 2 * by) as u32,
                    (r.height() as i32 + 2 * by) as u32,
                )
            };
            let selected = n == app.cursor;
            if selected {
                let glow = Rgba {
                    a: 64,
                    ..theme.highlight_bg
                };
                let ring = self.px(5.);
                self.rounded(grow(cell, ring), radius + ring as f32, glow, None)?;
                let edge = self.px(2.);
                self.rounded(
                    grow(cell, edge),
                    radius + edge as f32,
                    theme.highlight_bg,
                    None,
                )?;
            } else {
                self.rounded(grow(cell, 1), radius + 1., theme.border, None)?;
            }
            let texture = art.thumbs.and_then(|cache| cache.peek(&shot.path));
            self.filled(texture, cell, 8., theme)?;
            let strip = self.px(26.);
            let band = Rect::new(cell.x(), cell.bottom() - strip, cell.width(), strip as u32);
            let shade = Rgba {
                a: 217,
                ..theme.background
            };
            self.veil(band, Rgba { a: 0, ..shade }, shade)?;
            let ink = selection(selected, theme.text_secondary, theme.text);
            let room = cell.width().saturating_sub(self.px(16.) as u32).max(1);
            let floor = self.frame.min_size();
            let mut date = self.when(shot.taken, "saves.date_short");
            let mut size = self.shrink(&date, Face::Mono, 11., floor, room)?;
            if size.is_none() {
                // The day alone rather than a cut time.
                date = self.when(shot.taken, "saves.day_short");
                size = self.shrink(&date, Face::Mono, 11., floor, room)?;
            }
            let h = self
                .px(14.)
                .max(f32::from(self.frame.font_size(size.unwrap_or(floor))) as i32);
            self.label(
                &date,
                (Face::Mono, size.unwrap_or(floor), ink),
                Rect::new(
                    cell.x() + self.px(8.),
                    cell.bottom() - self.px(5.) - h,
                    room,
                    h as u32,
                ),
            )?;
            if shot.details {
                let at = (cell.x() + self.px(6.), cell.y() + self.px(6.));
                self.details_chip(at, "shots.in_details", 11., theme)?;
            }
        }
        let total: u64 = shots.iter().map(|s| s.bytes).sum();
        let summary = self.shell.catalog.format(
            "shots.position",
            &[
                ("n", &(app.cursor + 1).min(shots.len()).to_string()),
                ("total", &shots.len().to_string()),
                ("size", &self.shell.catalog.size(total)),
            ],
        );
        let hints = [
            ('A'.into(), "hint.open"),
            ('X'.into(), "hint.delete"),
            ('B'.into(), "hint.back"),
        ];
        self.progress_footer(&summary, &hints, theme)
    }

    /// The "used on the details screen" tag: image icon and text on a pill.
    fn details_chip(
        &mut self,
        (x, y): (i32, i32),
        key: &str,
        size: f32,
        theme: &Theme,
    ) -> Result<Rect, String> {
        let text = self.shell.catalog.text(key);
        let (icon, gap, pad) = (self.px(12.), self.px(4.), self.px(7.));
        let tw = self.measure(&text, Face::Regular, size)? as i32;
        let h = self.px(if size > 11. { 24. } else { 20. });
        let chip = Rect::new(x, y, (pad * 2 + icon + gap + tw) as u32, h as u32);
        let veil = Rgba {
            a: 209,
            ..theme.background
        };
        self.rounded(chip, h as f32 / 2., veil, Some(theme.border))?;
        let glyph = Rect::new(
            chip.x() + pad,
            chip.y() + (h - icon) / 2,
            icon as u32,
            icon as u32,
        );
        self.icon(Glyph::Image, glyph, theme.highlight_bg)?;
        self.label(
            &text,
            (Face::Regular, size, theme.text),
            Rect::new(
                glyph.right() + gap,
                chip.y(),
                tw.max(1) as u32,
                chip.height(),
            ),
        )?;
        Ok(chip)
    }

    /// One screenshot over the whole screen, its date and place, the buttons.
    pub(super) fn shot(
        &mut self,
        app: &App,
        (system, game): (&str, usize),
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
    ) -> Result<(), String> {
        let Frame { width, height, .. } = self.frame;
        let screen = Rect::new(0, 0, width, height);
        self.canvas.set_draw_color(color(theme.background));
        self.canvas.fill_rect(screen)?;
        if let Some(texture) = art.picture {
            self.canvas
                .copy(texture, None, fit(texture, screen, false))?;
        }
        let shots = &app.progress.shots;
        let Some(shot) = shots.get(app.cursor) else {
            return Ok(());
        };
        // A plate under the title and date: readable over any picture.
        let plate = Rgba {
            a: (f32::from(theme.scrim.a) * 1.2).round().min(255.) as u8,
            ..theme.scrim
        };
        self.canvas.set_draw_color(color(plate));
        self.canvas
            .fill_rect(Rect::new(0, 0, width, self.px(58.) as u32))?;
        let name = data.games(system).get(game).map_or("", |g| g.name.as_str());
        let counter = format!("{} / {}", app.cursor + 1, shots.len());
        let cw = self.measure(&counter, Face::Mono, 12.)? + self.px(20.) as u32;
        let pill = Rect::new(
            width as i32 - self.px(20.) - cw as i32,
            self.px(12.),
            cw,
            self.px(24.) as u32,
        );
        self.rounded(
            pill,
            pill.height() as f32 / 2.,
            Rgba {
                a: 204,
                ..theme.background
            },
            Some(theme.border),
        )?;
        self.label_aligned(&counter, (Face::Mono, 12., theme.text), pill, Align::Center)?;
        let room = (pill.x() - self.px(32.)).max(1) as u32;
        self.label(
            name,
            (Face::Semibold, 15., theme.text),
            Rect::new(self.px(20.), self.px(12.), room, self.px(20.) as u32),
        )?;
        let mut line = self.when(shot.taken, "saves.date_long");
        if let Some((w, h)) = shot.size {
            line = format!("{line} · {w}×{h}");
        }
        self.label(
            &line,
            (Face::Mono, 12., theme.text_secondary),
            Rect::new(self.px(20.), self.px(34.), room, self.px(16.) as u32),
        )?;
        let footer = self.frame.size(theme.footer_height).round().max(1.) as u32;
        let y = height as i32 - footer as i32;
        if shot.details {
            let at = (self.px(20.), y - self.px(36.));
            self.details_chip(at, "shots.details_chip", 12., theme)?;
        }
        self.canvas.set_draw_color(color(Rgba {
            a: 224,
            ..theme.background
        }));
        self.canvas.fill_rect(Rect::new(0, y, width, footer))?;
        self.divider(0, y, width, theme.border)?;
        let mut hints: Vec<(HintButton, &str)> = Vec::new();
        if !shot.details {
            hints.push(('Y'.into(), "hint.use_details"));
        }
        hints.extend([('X'.into(), "hint.delete"), ('B'.into(), "hint.back")]);
        let left = self.hints(&hints, theme, width, y, footer)?;
        // ‹ › at the left edge: the pair is two 20px badges and a slash.
        let browse = [(HintButton::Pair('‹', '›'), "hint.browse")];
        let label = self.shell.catalog.text("hint.browse");
        let w = self.measure(&label, Face::Regular, 13.)? as i32 + self.px(56.);
        if self.px(24.) + w < left - self.px(16.) {
            let end = (self.px(48.) + w) as u32;
            self.hints(&browse, theme, end, y, footer)?;
        }
        Ok(())
    }

    /// Play from a state, or delete a state or a screenshot: the item, what
    /// happens, Cancel and the action (Saves-apagar).
    pub(super) fn progress_question(
        &mut self,
        app: &App,
        (system, game): (&str, usize),
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
    ) -> Result<(), String> {
        let Some(confirm) = &app.confirm else {
            return Ok(());
        };
        let progress = &app.progress;
        let save = progress.saves.iter().find(|s| s.path == confirm.path);
        let shot = progress.shots.iter().find(|s| s.path == confirm.path);
        let (question, detail, picture, taken) = match (confirm.action, save, shot) {
            (Action::Play, Some(save), _) => {
                let question = match save.slot {
                    Some(n) => self
                        .shell
                        .catalog
                        .format("saves.play_question", &[("n", &n.to_string())]),
                    None => self.shell.catalog.text("saves.play_auto_question"),
                };
                let detail = match (!save.backup.is_empty(), save.kind) {
                    (false, _) => "saves.play_detail",
                    (true, Kind::RetroArch) => "saves.play_detail_srm",
                    (true, Kind::Standalone) => "saves.play_detail_backup",
                };
                (
                    question,
                    self.shell.catalog.text(detail),
                    save.picture.as_ref(),
                    save.saved,
                )
            }
            (Action::DeleteSave, Some(save), _) => {
                let question = match save.slot {
                    Some(n) => self
                        .shell
                        .catalog
                        .format("saves.delete_question", &[("n", &n.to_string())]),
                    None => self.shell.catalog.text("saves.delete_auto_question"),
                };
                let detail = self.shell.catalog.text("saves.delete_detail");
                (question, detail, save.picture.as_ref(), save.saved)
            }
            (Action::DeleteShot, _, Some(shot)) => (
                self.shell.catalog.text("shots.delete_question"),
                self.shell.catalog.text("shots.delete_detail"),
                Some(&shot.path),
                shot.taken,
            ),
            _ => return Ok(()),
        };
        let play = confirm.action == Action::Play;
        let texture = picture.and_then(|path| art.thumbs.and_then(|cache| cache.peek(path)));
        let name = data.games(system).get(game).map_or("", |g| g.name.as_str());
        let when = self.when(taken, "saves.date");
        self.question_card(
            theme,
            (&question, &detail),
            (texture, name, &when),
            (Answer::of_play(play), confirm.on_action),
        )
    }

    /// Delete a game or a port (Apagar-jogo): its cover and name, what
    /// goes, that it cannot be undone, Cancel and Delete.
    pub(super) fn removal_question(
        &mut self,
        removal: &crate::state::Removal,
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
    ) -> Result<(), String> {
        const LISTED: usize = 4;
        let question = self
            .shell
            .catalog
            .format("remove.question", &[("name", &removal.name)]);
        let mut lines: Vec<String> = removal.shown.iter().take(LISTED).cloned().collect();
        let more = removal.shown.len().saturating_sub(LISTED);
        if more > 0 {
            let count = more.to_string();
            let text = self
                .shell
                .catalog
                .plural("remove.more", more as f64, &[("count", &count)]);
            lines.push(text);
        }
        if removal.media > 0 {
            let (n, count) = (removal.media as f64, removal.media.to_string());
            lines.push(
                self.shell
                    .catalog
                    .plural("remove.media", n, &[("count", &count)]),
            );
        }
        let folder = removal.shown.iter().any(|s| s.ends_with('/'));
        if removal.port && !folder {
            lines.push(self.shell.catalog.text("remove.script_only"));
        }
        lines.push(self.shell.catalog.text(if removal.port && folder {
            "remove.port_detail"
        } else {
            "remove.game_detail"
        }));
        let system = super::system_title(&removal.system, data, &self.shell.catalog);
        let texture = data
            .games(&removal.system)
            .iter()
            .find(|g| g.path == removal.rom)
            .and_then(|g| g.image.as_ref())
            .and_then(|path| art.covers.and_then(|cache| cache.peek(path)))
            .or(art.cover);
        self.question_card(
            theme,
            (&question, &lines.join("\n")),
            (texture, &removal.name, &system),
            (Answer::Delete, removal.on_action),
        )
    }

    /// Restore a game's settings (Restaurar-ajustes): its cover and name,
    /// what goes, that the saves stay, Cancel and Restore.
    pub(super) fn restore_question(
        &mut self,
        restore: &crate::state::Restore,
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
    ) -> Result<(), String> {
        const LISTED: usize = 3;
        let question = self
            .shell
            .catalog
            .format("restore.question", &[("name", &restore.name)]);
        let mut lines: Vec<String> = restore.shown.iter().take(LISTED).cloned().collect();
        let more = restore.shown.len().saturating_sub(LISTED);
        if more > 0 {
            let count = more.to_string();
            let text = self
                .shell
                .catalog
                .plural("remove.more", more as f64, &[("count", &count)]);
            lines.push(text);
        }
        if restore.keys > 0 {
            let (n, count) = (restore.keys as f64, restore.keys.to_string());
            lines.push(
                self.shell
                    .catalog
                    .plural("restore.keys", n, &[("count", &count)]),
            );
        }
        if !restore.folder.is_empty() {
            lines.push(restore_folder_line(&self.shell.catalog, restore));
        }
        lines.push(self.shell.catalog.text("restore.detail"));
        let system = super::system_title(&restore.system, data, &self.shell.catalog);
        let texture = data
            .games(&restore.system)
            .iter()
            .find(|g| g.path == restore.rom)
            .and_then(|g| g.image.as_ref())
            .and_then(|path| art.covers.and_then(|cache| cache.peek(path)))
            .or(art.cover);
        self.question_card(
            theme,
            (&question, &lines.join("\n")),
            (texture, &restore.name, &system),
            (Answer::Restore, restore.on_action),
        )
    }

    /// A question over the dimmed screen: the item (its picture, a name and
    /// a second line), what happens, Cancel and the action, Play or Delete;
    /// as the theme's `[dialog]` draws it when it has one.
    fn question_card(
        &mut self,
        theme: &Theme,
        (question, detail): (&str, &str),
        (texture, name, second): (Option<&Texture<'_>>, &str, &str),
        (answer, on_action): (Answer, bool),
    ) -> Result<(), String> {
        let play = answer == Answer::Play;
        let Frame { width, height, .. } = self.frame;
        let footer = self.frame.size(theme.footer_height).round().max(1.) as u32;
        self.scrim(theme, 1.2)?;
        if theme.screens.dialog != crate::screens::DialogStyle::default() {
            self.progress_alert((question, detail), (answer, on_action), theme)?;
            return self.question_footer(theme);
        }
        let w = self.question_width(theme, 360.);
        let pad = self.px(20.);
        let inner = (w - 2 * pad).max(1) as u32;
        let badge = self.px(36.);
        let title_room = (inner as i32 - badge - self.px(12.)).max(1) as u32;
        // The question shrinks a little before it wraps.
        let title_size = self
            .shrink(question, Face::Semibold, 17., 15., title_room)?
            .unwrap_or(17.);
        let titles = self.wrap(question, Face::Semibold, title_size, title_room)?;
        let title_step = self.px(22.);
        let title_h = (title_step * titles.len() as i32).max(badge);
        let body = self.wrap(detail, Face::Regular, 13., inner)?;
        let body_step = self.px(19.);
        let gap = self.px(14.);
        let item_h = self.px(70.);
        let button_h = self.px(40.);
        let h = self.px(22.)
            + title_h
            + gap
            + item_h
            + gap
            + body_step * body.len() as i32
            + gap
            + self.px(2.)
            + button_h
            + self.px(18.);
        let room = height as i32 - footer as i32;
        let panel = Rect::new(
            (width as i32 - w) / 2,
            ((room - h) / 2).max(0),
            w as u32,
            h as u32,
        );
        self.question_panel(theme, panel, self.px(16.) as f32, theme.surface_elevated)?;
        let x = panel.x() + pad;
        let mut y = panel.y() + self.px(22.);
        let accent = if play {
            theme.highlight_bg
        } else {
            theme.danger
        };
        let circle = Rect::new(x, y + (title_h - badge) / 2, badge as u32, badge as u32);
        self.rounded(circle, badge as f32 / 2., Rgba { a: 36, ..accent }, None)?;
        let glyph = answer.glyph();
        let side = self.px(18.);
        let icon = Rect::new(
            circle.x() + (badge - side) / 2,
            circle.y() + (badge - side) / 2,
            side as u32,
            side as u32,
        );
        self.icon(glyph, icon, accent)?;
        let text_x = circle.right() + self.px(12.);
        let text_top = y + (title_h - title_step * titles.len() as i32) / 2;
        for (k, line) in titles.iter().enumerate() {
            self.label(
                line,
                (Face::Semibold, title_size, theme.text),
                Rect::new(
                    text_x,
                    text_top + k as i32 * title_step,
                    title_room,
                    title_step as u32,
                ),
            )?;
        }
        y += title_h + gap;

        // The item: its picture, the game and when.
        let item = Rect::new(x, y, inner, item_h as u32);
        self.rounded(
            item,
            self.px(10.) as f32,
            theme.background,
            Some(theme.border),
        )?;
        let thumb = Rect::new(
            item.x() + self.px(10.),
            item.y() + (item_h - self.px(48.)) / 2,
            self.px(64.) as u32,
            self.px(48.) as u32,
        );
        self.filled(texture, thumb, 5., theme)?;
        let tx = thumb.right() + self.px(12.);
        let tw = (item.right() - self.px(10.) - tx).max(1) as u32;
        let middle = item.y() + item_h / 2;
        self.label(
            name,
            (Face::Regular, 14., theme.text),
            Rect::new(tx, middle - self.px(19.), tw, self.px(19.) as u32),
        )?;
        self.label(
            second,
            (Face::Mono, 12., theme.muted),
            Rect::new(tx, middle + self.px(2.), tw, self.px(16.) as u32),
        )?;
        y += item_h + gap;
        for line in &body {
            self.label(
                line,
                (Face::Regular, 13., theme.muted),
                Rect::new(x, y, inner, body_step as u32),
            )?;
            y += body_step;
        }
        y += gap + self.px(2.);

        // Cancel, then the action; the focused one is filled.
        let half = ((inner as i32 - self.px(10.)) / 2).max(1) as u32;
        let radius = self.px(10.) as f32;
        let action_key = answer.key();
        for (n, key) in ["hint.cancel", action_key].into_iter().enumerate() {
            let rect = Rect::new(
                x + n as i32 * (half as i32 + self.px(10.)),
                y,
                half,
                button_h as u32,
            );
            let focused = (n == 1) == on_action;
            let (fill, border, ink, face) = match (focused, n) {
                (true, 0) => (
                    theme.highlight_bg,
                    None,
                    theme.highlight_text,
                    Face::Semibold,
                ),
                (true, _) if play => (
                    theme.highlight_bg,
                    None,
                    theme.highlight_text,
                    Face::Semibold,
                ),
                (true, _) => (theme.danger, None, theme.highlight_text, Face::Semibold),
                (false, 0) => (theme.badge, Some(theme.border), theme.text, Face::Regular),
                (false, _) => (theme.badge, Some(theme.border), accent, Face::Regular),
            };
            let danger = n == 1 && !play;
            let (ink, face) = self.answer_button(
                theme,
                rect,
                radius,
                (focused, danger),
                (fill, border, ink, face),
            )?;
            let label = self.shell.catalog.text(key);
            let floor = self.frame.min_size();
            let lw_room = rect.width().saturating_sub(self.px(40.) as u32).max(1);
            let size = self
                .shrink(&label, face, 15., floor, lw_room)?
                .unwrap_or(floor);
            if n == 0 {
                self.label_aligned(&label, (face, size, ink), rect, Align::Center)?;
                continue;
            }
            // The action carries its icon before the word.
            let lw = self.measure(&label, face, size)? as i32;
            let side = self.px(16.);
            let start = rect.x() + (rect.width() as i32 - side - self.px(8.) - lw) / 2;
            let glyph_rect = Rect::new(
                start,
                rect.y() + (button_h - side) / 2,
                side as u32,
                side as u32,
            );
            self.icon(glyph, glyph_rect, ink)?;
            self.label(
                &label,
                (face, size, ink),
                Rect::new(
                    glyph_rect.right() + self.px(8.),
                    rect.y(),
                    lw.max(1) as u32,
                    rect.height(),
                ),
            )?;
        }

        self.question_footer(theme)
    }

    /// The question as the theme's `[dialog]` draws its alerts: centered,
    /// its width, corners and glass, the icon in a disc on top, the
    /// question and what happens under it, centered, and Cancel and the
    /// action side by side: with `buttons = "row"` pills, the action in
    /// its color (red when it deletes), the focused one ringed.
    fn progress_alert(
        &mut self,
        (question, detail): (&str, &str),
        (answer, on_action): (Answer, bool),
        theme: &Theme,
    ) -> Result<(), String> {
        let play = answer == Answer::Play;
        let style = theme.screens.dialog;
        let Frame { width, height, .. } = self.frame;
        let footer = self.frame.size(theme.footer_height).round().max(1.) as i32;
        let w = self.question_width(theme, 360.);
        let pad = self.px(18.);
        let inner = (w - 2 * pad).max(1) as u32;
        let disc = if style.icon { self.px(44.) } else { 0 };
        let titles = self.wrap(question, Face::Semibold, 16., inner)?;
        let title_step = self.px(21.);
        let body = self.wrap(detail, Face::Regular, 13., inner)?;
        let body_step = self.px(18.);
        let gap = self.px(8.);
        let button_h = self.px(40.);
        let lead = if style.icon {
            disc + gap + self.px(4.)
        } else {
            0
        };
        let h = self.px(22.)
            + lead
            + title_step * titles.len() as i32
            + gap
            + body_step * body.len() as i32
            + self.px(18.)
            + button_h
            + self.px(16.);
        let room = height as i32 - footer;
        let panel = Rect::new(
            (width as i32 - w) / 2,
            ((room - h) / 2).max(0),
            w as u32,
            h as u32,
        );
        self.question_panel(theme, panel, self.px(16.) as f32, theme.surface_elevated)?;
        let x = panel.x() + pad;
        let mut y = panel.y() + self.px(22.);
        let accent = if play {
            theme.highlight_bg
        } else {
            theme.danger
        };
        if style.icon {
            let circle = Rect::new(panel.x() + (w - disc) / 2, y, disc as u32, disc as u32);
            self.rounded(circle, disc as f32 / 2., Rgba { a: 41, ..accent }, None)?;
            let side = self.px(20.);
            let icon = Rect::new(
                circle.x() + (disc - side) / 2,
                circle.y() + (disc - side) / 2,
                side as u32,
                side as u32,
            );
            self.icon(answer.glyph(), icon, accent)?;
            y += lead;
        }
        for line in &titles {
            self.label_aligned(
                line,
                (Face::Semibold, 16., theme.text),
                Rect::new(x, y, inner, title_step as u32),
                Align::Center,
            )?;
            y += title_step;
        }
        y += gap;
        for line in &body {
            self.label_aligned(
                line,
                (Face::Regular, 13., theme.text_secondary),
                Rect::new(x, y, inner, body_step as u32),
                Align::Center,
            )?;
            y += body_step;
        }
        y += self.px(18.);
        let half = ((inner as i32 - gap) / 2).max(1) as u32;
        let action_key = answer.key();
        for (n, key) in ["hint.cancel", action_key].into_iter().enumerate() {
            let rect = Rect::new(x + n as i32 * (half as i32 + gap), y, half, button_h as u32);
            let focused = (n == 1) == on_action;
            let (ink, face) = if style.buttons_row {
                let (fill, ink) = if n == 0 {
                    (
                        Rgba {
                            a: 0x1F,
                            ..theme.text
                        },
                        theme.text,
                    )
                } else {
                    (accent, theme.highlight_text)
                };
                let round = rect.height() as f32 / 2.;
                let frame = if focused { "button_selected" } else { "button" };
                if !self.framed(frame, rect)? {
                    self.rounded(rect, round, fill, None)?;
                }
                if focused {
                    let out = self.px(2.);
                    let ring = Rect::new(
                        rect.x() - out,
                        rect.y() - out,
                        rect.width() + 2 * out as u32,
                        rect.height() + 2 * out as u32,
                    );
                    self.focus_ring(ring, round + out as f32, theme)?;
                }
                (ink, Face::Semibold)
            } else {
                let plain = match (focused, n) {
                    (true, 1) if !play => {
                        (theme.danger, None, theme.highlight_text, Face::Semibold)
                    }
                    (true, _) => (
                        theme.highlight_bg,
                        None,
                        theme.highlight_text,
                        Face::Semibold,
                    ),
                    (false, 0) => (theme.badge, Some(theme.border), theme.text, Face::Regular),
                    (false, _) => (theme.badge, Some(theme.border), accent, Face::Regular),
                };
                let radius = self.px(10.) as f32;
                self.answer_button(theme, rect, radius, (focused, n == 1 && !play), plain)?
            };
            let label = self.shell.catalog.text(key);
            let floor = self.frame.min_size();
            let lw_room = rect.width().saturating_sub(self.px(16.) as u32).max(1);
            let size = self
                .shrink(&label, face, 14., floor, lw_room)?
                .unwrap_or(floor);
            self.label_aligned(&label, (face, size, ink), rect, Align::Center)?;
        }
        Ok(())
    }

    /// The footer under a question about a state or a screenshot.
    fn question_footer(&mut self, theme: &Theme) -> Result<(), String> {
        let Frame { width, height, .. } = self.frame;
        let footer = self.frame.size(theme.footer_height).round().max(1.) as u32;
        // The footer answers the question, over the screen's own hints: on
        // a bar, or in the theme's capsule ([hints]) on the background as
        // the scrim leaves it, so no band shows.
        let fy = height as i32 - footer as i32;
        let bar = theme.screens.hints == crate::screens::Hints::default();
        let ground = if bar {
            theme.background
        } else {
            let veil = Rgba {
                a: 255,
                ..theme.scrim
            };
            crate::appearance::mix(theme.background, veil, f32::from(theme.scrim.a) / 255.)
        };
        self.canvas.set_draw_color(color(ground));
        self.canvas.fill_rect(Rect::new(0, fy, width, footer))?;
        if bar {
            self.divider(0, fy, width, theme.border)?;
        }
        self.placed_hints(
            &[
                (HintButton::Pair('‹', '›'), "hint.choose"),
                ('A'.into(), "hint.confirm"),
                ('B'.into(), "hint.cancel"),
            ],
            theme,
            (width, fy, footer),
        )?;
        Ok(())
    }
}

/// The action of a question card: Play is the safe one; Delete and Restore
/// take something away, in the danger colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Play,
    Delete,
    Restore,
}
impl Answer {
    fn of_play(play: bool) -> Self {
        if play {
            Self::Play
        } else {
            Self::Delete
        }
    }
    fn glyph(self) -> Glyph {
        match self {
            Self::Play => Glyph::Play,
            Self::Delete => Glyph::Trash,
            Self::Restore => Glyph::RefreshCw,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Play => "hint.play",
            Self::Delete => "hint.delete",
            Self::Restore => "hint.restore",
        }
    }
}

/// The folder's own files, named, and that they were every game's there.
pub(crate) fn restore_folder_line(
    catalog: &crate::i18n::I18n,
    restore: &crate::state::Restore,
) -> String {
    let folder = restore
        .rom
        .parent()
        .and_then(std::path::Path::file_name)
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    catalog.format(
        "restore.folder",
        &[("files", &restore.folder.join(", ")), ("folder", folder)],
    )
}
