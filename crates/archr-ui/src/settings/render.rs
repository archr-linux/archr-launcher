//! Shared, bounded settings layout. The common text cache only sees fitted lines.
use super::*;
#[path = "render/bluetooth.rs"]
mod bluetooth;
use crate::appearance::{mix, rgb};
use crate::motion::SWITCH;
use crate::settings::hardware::{COLORS, COLOR_RGB};
use crate::settings::{
    pages::{MEDIA, MEDIA_SECTION},
    Id, Kind, Page, Row, Settings, CATEGORIES,
};
#[path = "render/appearance.rs"]
mod appearance;
#[path = "render/bios.rs"]
mod bios;
#[path = "render/cheevos.rs"]
mod cheevos;
#[path = "render/controls.rs"]
mod controls;
#[path = "render/custom.rs"]
mod custom;
#[path = "render/diag.rs"]
mod diag;
#[path = "render/information.rs"]
mod information;
#[path = "render/joypad.rs"]
mod joypad;
#[path = "render/mangohud.rs"]
mod mangohud;
#[path = "render/modules.rs"]
mod modules;
#[path = "render/network.rs"]
mod network;
#[path = "render/picker.rs"]
mod picker;
#[path = "render/picture.rs"]
mod picture;
#[path = "render/progress.rs"]
mod progress;
#[path = "render/raimport.rs"]
mod raimport;
#[path = "render/remote.rs"]
mod remote;
#[path = "render/reports.rs"]
mod reports;
#[path = "render/roms.rs"]
mod roms;
#[path = "render/savesync.rs"]
mod savesync;
#[path = "render/shortcuts.rs"]
mod shortcuts;
#[path = "render/store.rs"]
mod store;
#[path = "render/updates.rs"]
mod updates;
#[path = "render/usb.rs"]
mod usb;
const VIEW_TOP: f32 = 50.;
const VIEW_BOTTOM: f32 = 428.;
const FOOTER: f32 = 432.;
const ROW_GAP: f32 = 3.;
const SECTION_HEIGHT: f32 = 21.;
/// Space between two groups of rows that follow without a heading.
/// A placeholder row standing in for a network the search has not found yet.
const SKELETON: f32 = 34.;
/// Usage bar and percentage under the games card row (Config-armazenamento).
const CARD_METER: f32 = 34.;
/// The rule under the hotkey modifier row (Atalhos-jogos): 3 + 1 + 3 px.
const HOTKEY_DIVIDER: f32 = 7.;
/// Right edge of full-width rows; pages with a side panel stop earlier.
const RIGHT: f32 = 624.;
/// The line a page's title takes under the capsule (`[settings]`
/// `title = "below"`), and the title's size.
const TITLE_LINE: f32 = 36.;
const TITLE_SIZE: f32 = 28.;
#[derive(Clone, Copy)]
struct Placement {
    top: f32,
    height: f32,
    section: Option<&'static str>,
    /// The section is a running search: height of the placeholder rows under it.
    searching: Option<f32>,
    /// Space below the row that belongs to it (a note), kept in view with it.
    trail: f32,
}
/// `c` at `alpha` opacity, in sixteenths so a slow pulse never shimmers.
fn faded(c: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: (f32::from(c.a) * (alpha * 16.).round() / 16.) as u8,
        ..c
    }
}
/// Punctuation a CJK line may not start with, and may not end with.
const CJK_CLOSING: &str = "。，、；：！？）」』》〉】〕…—．,.;:!?)";
const CJK_OPENING: &str = "（「『《〈【〔";
/// Answers that destroy or restart: red in the theme's `[dialog]` row.
const DESTRUCTIVE: &[&str] = &[
    "settings.forget",
    "store.remove",
    "modules.remove",
    "menu.reboot",
    "hint.delete",
];

impl Placement {
    fn selected_top(self) -> f32 {
        self.top - self.lead()
    }
    /// Space above the row taken by its section heading and placeholders.
    fn lead(self) -> f32 {
        match (self.section, self.searching) {
            (None, _) => 0.,
            (Some(_), skeleton) => SECTION_HEIGHT + skeleton.unwrap_or(0.),
        }
    }
    fn bottom(self) -> f32 {
        self.top + self.height
    }
    /// Bottom of the row and what trails it.
    fn end(self) -> f32 {
        self.bottom() + self.trail
    }
}
/// How far a group cut by the list's window stands past it: more than
/// its corner, so the cut edge is square and its outline stays outside.
const GROUP_OVERHANG: f32 = 32.;
/// One group of rows as drawn (`groups = "inset"`), in view coordinates.
#[derive(Debug, PartialEq)]
struct GroupBox {
    top: f32,
    bottom: f32,
    /// The rules in the gaps between its rows.
    rules: Vec<f32>,
}
/// Rows that follow each other with no heading between share a group. Each
/// box comes from the rows' places with the scroll (`offset`) taken off,
/// reaches the bottom of everything its rows hold (notes, trails), and is
/// cut to the list's window `top..bottom` with `GROUP_OVERHANG` to spare:
/// a group scrolled past an edge never moves, nor grows over the next.
fn group_boxes(positions: &[Placement], offset: f32, (top, bottom): (f32, f32)) -> Vec<GroupBox> {
    let mut runs: Vec<GroupBox> = Vec::new();
    for place in positions {
        let (y, end) = (place.top - offset, place.end() - offset);
        match runs.last_mut() {
            Some(run) if place.section.is_none() && y - run.bottom <= ROW_GAP + 0.5 => {
                run.rules.push(y - ROW_GAP / 2.);
                run.bottom = run.bottom.max(end);
            }
            _ => runs.push(GroupBox {
                top: y,
                bottom: end,
                rules: Vec::new(),
            }),
        }
    }
    runs.into_iter()
        .filter(|run| run.bottom > top && run.top < bottom)
        .map(|run| GroupBox {
            top: run.top.max(top - GROUP_OVERHANG),
            bottom: run.bottom.min(bottom + GROUP_OVERHANG),
            rules: run
                .rules
                .into_iter()
                .filter(|y| (top..bottom).contains(y))
                .collect(),
        })
        .collect()
}
/// Mockup row heights: dense Netplay and Network lists, 40/46 elsewhere.
fn placements(page: Page, rows: &[Row]) -> Vec<Placement> {
    let mut top = if page == Page::Updates {
        updates::ROWS_TOP
    } else if page == Page::Image {
        picture::ROWS_TOP
    } else {
        VIEW_TOP
    };
    let mut previous = None;
    rows.iter()
        .map(|row| {
            // Rows that share a section (one of them may be hidden) show
            // its header once.
            let section = row.section.filter(|_| row.section != previous);
            previous = row.section.or(previous);
            if section.is_some() {
                top += SECTION_HEIGHT;
            }
            let height = match page {
                Page::Resume
                | Page::Power
                | Page::InGame
                | Page::Performance
                | Page::Launcher
                | Page::System => 38.,
                // Config-inatividade: the switches are lower.
                Page::IdleScreen if row.kind == Kind::Toggle => 34.,
                Page::IdleScreen => 38.,
                Page::Image | Page::RemoteSupport => 44.,
                Page::Games if row.subtitle.is_some() => 40.,
                Page::Netplay if row.subtitle.is_some() => 40.,
                Page::Netplay | Page::Games => 34.,
                Page::Network => 38.,
                Page::Storage | Page::ScraperMedia | Page::Roms | Page::Diagnostics => 40.,
                Page::Mangohud if row.subtitle.is_some() => 44.,
                Page::LauncherControls if row.id == Id::ButtonsRestore => 36.,
                Page::LauncherControls | Page::Hotkeys if row.subtitle.is_none() => 38.,
                Page::Hotkeys => 44.,
                Page::Achievements if row.subtitle.is_some() => 48.,
                Page::Updates if row.subtitle.is_some() => 44.,
                Page::RaImport => 35.,
                Page::Updates => 40.,
                _ if row.subtitle.is_some() => 46.,
                _ => 40.,
            };
            if row.id == Id::ModulesAuto {
                // Room for the rule under the modules.
                top += 12.;
            }
            let place = Placement {
                top,
                height,
                section,
                searching: None,
                trail: 0.,
            };
            top += height
                + if page == Page::Achievements {
                    0.
                } else {
                    ROW_GAP
                };
            if matches!(row.id, Id::UnifiedCard | Id::StorageCard | Id::SecondCard) {
                top += CARD_METER;
            }
            if row.id == Id::HotkeyModifier {
                top += HOTKEY_DIVIDER;
            }
            place
        })
        .collect()
}
pub(super) struct Scroll {
    page: Option<Page>,
    pub(super) tween: Tween,
}
impl Default for Scroll {
    fn default() -> Self {
        Self {
            page: None,
            tween: Tween::new(0., crate::motion::SELECT),
        }
    }
}
impl Scroll {
    fn offset(
        &mut self,
        page: Page,
        selected_top: f32,
        selected_bottom: f32,
        (content_bottom, view_bottom): (f32, f32),
        now: Instant,
    ) -> f32 {
        let changed = self.page != Some(page);
        let previous = if changed { 0. } else { self.tween.target };
        let target = previous
            .min(selected_top - VIEW_TOP)
            .max(selected_bottom - view_bottom)
            .clamp(0., (content_bottom - view_bottom).max(0.));
        self.tween.retarget(target, now);
        if changed {
            self.tween.snap();
            self.page = Some(page);
        }
        self.tween.value(now)
    }
}
/// How long a message stays up, a confirmation (`brief`) for less, and the
/// fade that removes it.
const BANNER_TIME: Duration = Duration::from_secs(4);
const BRIEF_TIME: Duration = Duration::from_secs(2);
const BANNER_FADE: Duration = crate::motion::NOTICE;
/// The visible message: fades out on a timer or when the state drops it, and
/// a different message shows at once and restarts the timer.
pub(super) struct Banner {
    shown: Option<(Option<Id>, String)>,
    seq: u64,
    since: Instant,
    hold: Duration,
    pub(super) fade: Tween,
}
impl Default for Banner {
    fn default() -> Self {
        Self {
            shown: None,
            seq: 0,
            since: Instant::now(),
            hold: BANNER_TIME,
            fade: Tween::new(0., BANNER_FADE),
        }
    }
}
impl Banner {
    /// Opacity (0..=1) to draw `error` with this frame; it stays up `hold`.
    fn alpha(
        &mut self,
        error: Option<&(Option<Id>, String)>,
        (seq, hold): (u64, Duration),
        now: Instant,
    ) -> f32 {
        match error {
            Some(error) if self.shown.as_ref() != Some(error) || self.seq != seq => {
                self.shown = Some(error.clone());
                self.seq = seq;
                self.since = now;
                self.hold = hold;
                // Rises into place from transparent.
                self.fade.retarget(0., now);
                self.fade.snap();
                self.fade.retarget(1., now);
            }
            Some(_) if now.saturating_duration_since(self.since) >= self.hold => {
                self.fade.retarget(0., now)
            }
            Some(_) => {}
            None => {
                self.fade.retarget(0., now);
                if !self.fade.active(now) {
                    self.shown = None;
                }
            }
        }
        self.fade.value(now)
    }
    /// A frame is due while fading or while the timer is still running.
    pub(super) fn busy(&self, now: Instant) -> bool {
        self.fade.active(now)
            || (self.shown.is_some()
                && self.fade.target > 0.
                && now.saturating_duration_since(self.since) < self.hold + BANNER_FADE)
    }
}
type Bounds = (f32, f32, f32, f32);
/// `theme` as Settings draw it with a lit focus: the focused row is a light
/// pane over the page, not the accent, so its text keeps the page's inks.
fn lit(theme: &Theme) -> Theme {
    let mut lit = theme.clone();
    lit.highlight_text = theme.text;
    lit.accent_text_secondary = theme.text_secondary;
    lit
}
/// Rows that show a reading in monospace (Config-usb).
fn reading(id: Id) -> bool {
    matches!(id, Id::UsbAddress | Id::UsbState)
}
struct View<'a, 'ttf, 'tex> {
    ui: &'a mut Ui<'ttf, 'tex>,
    theme: &'a Theme,
}
impl Ui<'_, '_> {
    pub fn invalidate_settings_clock(&mut self) {
        if let Some(status) = &mut self.shell.status {
            status.invalidate_clock();
        }
    }
    pub fn set_settings_clock_format(&mut self, format: &str) {
        if let Some(status) = &mut self.shell.status {
            status.set_clock_format(format);
        }
    }
    pub(super) fn settings_page(&mut self, state: &Settings, theme: &Theme) -> Result<(), String> {
        let look = theme.screens.settings;
        // A theme that reshapes Settings brings its style in with it.
        self.finish(theme, !look.themed());
        self.store_wanted.clear();
        if state.visible_rows().is_empty() && state.page() != Page::UpdatePackages {
            self.settings_scroll.page = None;
            self.settings_scroll.tween.retarget(0., self.frame.now);
            self.settings_scroll.tween.snap();
        }
        // The 640-wide design, centered on a wider screen; a taller one
        // gives the page more rows.
        let tall = self.frame.reference().1;
        if !look.light_focus() {
            return self.staged((640., tall), |ui| View { ui, theme }.draw(state));
        }
        let lit = match self.settings_look.take() {
            Some((seen, lit)) if seen == *theme => (seen, lit),
            _ => (theme.clone(), self::lit(theme)),
        };
        let drawn = self.staged((640., tall), |ui| View { ui, theme: &lit.1 }.draw(state));
        self.settings_look = Some(lit);
        drawn
    }
}
impl View<'_, '_, '_> {
    /// Reference pixels from one line of `size` text to the next: the
    /// design's `pitch`, or more where the screen-pixel floor makes the
    /// text taller than the design drew it.
    fn pitch(&self, size: f32, pitch: f32) -> f32 {
        let drawn = f32::from(self.ui.frame.font_size(size)) / self.ui.frame.scale;
        pitch.max(drawn + 2.)
    }
    /// `line` cut to fit `width` screen pixels with an ellipsis.
    fn ellipsized(
        &mut self,
        line: &str,
        size: f32,
        face: Face,
        width: u32,
    ) -> Result<String, String> {
        let mut kept: Vec<char> = line.trim_end().chars().collect();
        loop {
            let text = format!("{}…", kept.iter().collect::<String>().trim_end());
            if kept.is_empty() || self.ui.measure(&text, face, size)? <= width {
                return Ok(text);
            }
            kept.pop();
        }
    }
    /// Width of `text` in reference pixels, like every other settings measure.
    fn span(&mut self, text: &str, face: Face, size: f32) -> Result<f32, String> {
        Ok(self.ui.measure(text, face, size)? as f32 / self.ui.frame.scale)
    }
    /// The bottom of the screen in reference pixels: 480, more on a taller screen.
    fn bottom(&self) -> f32 {
        self.ui.frame.reference().1
    }
    /// Where scrolled rows stop and the footer starts.
    fn view_bottom(&self) -> f32 {
        VIEW_BOTTOM + self.bottom() - 480.
    }
    fn footer_top(&self) -> f32 {
        FOOTER + self.bottom() - 480.
    }
    /// The one check box of the settings pages: an accent box with a tick
    /// when on, a thin ring over `back` when off.
    fn checkbox(
        &mut self,
        (x, y): (f32, f32),
        on: bool,
        selected: bool,
        back: Rgba,
    ) -> Result<(), String> {
        let rect = self.rect((x, y, 18., 18.));
        let corner = self.ui.px(5.) as f32;
        if on {
            // On the highlighted row the box inverts, like a switch's track.
            let (fill, ink) = selection(
                selected,
                (self.theme.highlight_bg, self.theme.highlight_text),
                (self.theme.highlight_text, self.theme.highlight_bg),
            );
            self.ui.rounded(rect, corner, fill, Some(fill))?;
            let tick = self.rect((x + 3., y + 3., 12., 12.));
            return self.ui.icon(Glyph::Check, tick, ink);
        }
        let edge = selection(
            selected,
            self.theme.dim_text,
            self.theme.accent_text_secondary,
        );
        self.ui.rounded(rect, corner, back, Some(edge))
    }
    /// Seconds since the window opened: the phase of every looping animation.
    fn clock(&self) -> f32 {
        self.ui
            .frame
            .now
            .saturating_duration_since(self.ui.born)
            .as_secs_f32()
    }
    /// Three dots pulsing in turn at the right of a control that is applying
    /// a change; on the selected row they take the row's text color.
    fn busy_dots(&mut self, (x, y, w, h): Bounds, selected: bool) -> Result<(), String> {
        let (secs, motion) = (self.clock(), self.ui.motion);
        let ink = selection(selected, self.theme.highlight_bg, self.theme.highlight_text);
        let mid = y + h / 2.;
        for n in 0..3 {
            let (alpha, lift) = motion.search_dot(secs, n);
            let dot = self.rect((x + w - 26. + 10. * n as f32, mid - 3. - lift, 6., 6.));
            self.ui
                .rounded(dot, self.ui.px(3.) as f32, faded(ink, alpha), None)?;
        }
        Ok(())
    }
    /// "Searching" heading with pulsing dots at `top`, then `skeleton` pixels
    /// of placeholder rows. Looping state comes from the clock, never stored.
    fn searching(&mut self, key: &str, top: f32, skeleton: f32) -> Result<(), String> {
        let (secs, motion) = (self.clock(), self.ui.motion);
        if self.look().inset {
            // Over a group: the heading as every other, a spinner after it.
            let heading = self.tr(key).to_uppercase();
            self.text(
                (28., top, 540., SECTION_HEIGHT),
                &heading,
                (11., self.theme.muted, Align::Left),
            )?;
            let x = 28. + self.span(&heading, Face::Regular, 11.)? + 7.;
            let angle = if motion == crate::motion::Motion::Off {
                0.
            } else {
                f64::from(secs * 360.) % 360.
            };
            let mark = self.rect((x, top + (SECTION_HEIGHT - 12.) / 2., 12., 12.));
            return self
                .ui
                .icon_turned(Glyph::Loader, mark, self.theme.text_secondary, angle);
        }
        let mid = top + SECTION_HEIGHT / 2. + 1.;
        for n in 0..3 {
            let (alpha, lift) = motion.search_dot(secs, n);
            let dot = self.rect((28. + 10. * n as f32, mid - 3. - lift, 6., 6.));
            let fill = faded(self.theme.highlight_bg, alpha);
            self.ui.rounded(dot, self.ui.px(3.) as f32, fill, None)?;
        }
        self.text(
            (64., top, 540., SECTION_HEIGHT),
            &self.tr(key),
            (12., self.theme.text_secondary, Align::Left),
        )?;
        let rows = if skeleton > 0. { 2 } else { 0 };
        for (n, width) in [120., 90.].into_iter().take(rows).enumerate() {
            let y = top + SECTION_HEIGHT + n as f32 * (SKELETON + ROW_GAP) + 11.;
            let fill = faded(self.theme.border, motion.search_skeleton(secs, n));
            for (x, w) in [(28., width), (594., 18.)] {
                let bar = self.rect((x, y, w, 12.));
                self.ui.rounded(bar, self.ui.px(6.) as f32, fill, None)?;
            }
        }
        Ok(())
    }
    fn rect(&self, (x, y, w, h): Bounds) -> Rect {
        Rect::new(
            self.ui.px(x),
            self.ui.px(y),
            self.ui.px(w) as u32,
            self.ui.px(h) as u32,
        )
    }
    /// What the theme's `[settings]` asks for.
    fn look(&self) -> crate::screens::SettingsStyle {
        self.theme.screens.settings
    }
    /// The lit focus (`light_focus`): a light pane and the theme's ring.
    fn lit_focus(&mut self, bounds: Bounds, radius: f32) -> Result<(), String> {
        let rect = self.rect(bounds);
        let radius = self.ui.px(radius) as f32;
        self.ui
            .rounded(rect, radius, faded(self.theme.text, 0.125), None)?;
        self.ui.focus_ring(rect, radius, self.theme)
    }
    /// The fill of a group of rows (`groups = "inset"`): the theme's glass,
    /// else the text faint over the page; and the rules between its rows.
    fn group_fill(&self) -> Rgba {
        self.theme
            .glass
            .map_or(faded(self.theme.text, 0.0625), |g| g.fill)
    }
    fn group_rule(&self) -> Rgba {
        self.theme
            .glass
            .map_or(faded(self.theme.text, 0.125), |g| g.border)
    }
    /// A group of rows from `top` to `bottom` with rules at `rules`.
    fn group(&mut self, (x, top, w, h): Bounds, rules: &[f32]) -> Result<(), String> {
        let radius = self.ui.px(14.) as f32;
        let fill = self.group_fill();
        self.ui
            .rounded(self.rect((x, top, w, h)), radius, fill, None)?;
        let ink = self.group_rule();
        for y in rules {
            self.ui.divider(
                self.ui.px(x + 14.),
                self.ui.px(*y),
                self.ui.px(w - 28.) as u32,
                ink,
            )?;
        }
        Ok(())
    }
    /// The groups of the list in its window from `top` to the view's bottom.
    fn groups(
        &mut self,
        positions: &[Placement],
        offset: f32,
        (top, right): (f32, f32),
    ) -> Result<(), String> {
        for group in group_boxes(positions, offset, (top, self.view_bottom())) {
            let height = group.bottom - group.top;
            self.group((16., group.top, right - 16., height), &group.rules)?;
        }
        Ok(())
    }
    fn panel(&mut self, bounds: Bounds, selected: bool) -> Result<(), String> {
        if selected && self.look().light_focus() {
            return self.lit_focus(bounds, 10.);
        }
        self.ui.rounded(
            self.rect(bounds),
            self.ui.px(10.) as f32,
            selection(selected, self.theme.surface, self.theme.highlight_bg),
            (!selected).then_some(self.theme.border),
        )
    }
    fn row_panel(&mut self, bounds: Bounds, selected: bool) -> Result<(), String> {
        if !selected {
            return Ok(());
        }
        // Clip the mesh's antialias fringe to the placement's exact height.
        let previous = self.ui.canvas.clip_rect();
        self.ui
            .canvas
            .set_clip_rect(previous.intersect_rect(self.rect(bounds)));
        let result = self.panel(bounds, true);
        self.ui.canvas.set_clip_rect(previous);
        result
    }
    fn ink(&self, selected: bool) -> Rgba {
        selection(selected, self.theme.text, self.theme.highlight_text)
    }
    fn tr(&self, text: &str) -> String {
        crate::settings::information::value(&self.ui.shell.catalog, text)
    }
    /// Wrap at measured character boundaries, preserve explicit newlines, never
    /// send an oversized line to the ellipsizing game-text API. Minimum: 12 px.
    fn lines(&mut self, text: &str, size: f32, width: u32) -> Result<Vec<String>, String> {
        self.lines_face(text, size, width, Face::Regular)
    }
    fn lines_face(
        &mut self,
        text: &str,
        size: f32,
        width: u32,
        face: Face,
    ) -> Result<Vec<String>, String> {
        Ok(self.lines_split(text, size, width, face)?.0)
    }
    /// The lines, and whether a word wider than `width` had to be split.
    fn lines_split(
        &mut self,
        text: &str,
        size: f32,
        width: u32,
        face: Face,
    ) -> Result<(Vec<String>, bool), String> {
        let mut split = false;
        let mut lines = vec![String::new()];
        for ch in text.chars() {
            let line = lines.last_mut().expect("one line");
            if ch == '\n' {
                lines.push(String::new());
                continue;
            }
            if !line.is_empty() && self.ui.measure(&format!("{line}{ch}"), face, size)? > width {
                if let Some(at) = line.rfind(' ') {
                    let rest = line.split_off(at + 1);
                    line.truncate(at);
                    lines.push(format!("{rest}{ch}"));
                } else {
                    split |= ch != ' ';
                    // CJK line rules: closing punctuation never starts a
                    // line, opening punctuation never ends one; the
                    // character next to it moves along.
                    let mut carried = String::new();
                    let last = line.chars().last();
                    if line.chars().count() > 1
                        && (CJK_CLOSING.contains(ch)
                            || last.is_some_and(|c| CJK_OPENING.contains(c)))
                    {
                        carried.push(line.pop().expect("a character"));
                    }
                    carried.push(ch);
                    lines.push(carried);
                }
            } else {
                line.push(ch);
            }
        }
        Ok((lines, split))
    }
    fn text(
        &mut self,
        bounds: Bounds,
        text: &str,
        style: (f32, Rgba, Align),
    ) -> Result<(), String> {
        self.text_face(bounds, text, style, Face::Regular)
    }
    fn text_face(
        &mut self,
        bounds: Bounds,
        text: &str,
        style: (f32, Rgba, Align),
        face: Face,
    ) -> Result<(), String> {
        let (_, ink, align) = style;
        let (lines, size, face) = self.fit(bounds, text, style.0, face)?;
        let step = self.pitch(size, size + 3.);
        let top = bounds.1 + (bounds.3 - lines.len() as f32 * step) / 2.;
        for (n, line) in lines.iter().enumerate() {
            self.ui.label_aligned(
                line,
                (face, size, ink),
                self.rect((bounds.0, top + n as f32 * step, bounds.2, step)),
                align,
            )?;
        }
        Ok(())
    }
    /// Lines, size and face that fit the bounds, or the localized
    /// "unavailable". Words are never split: the text shrinks down to the
    /// theme's smallest size, then tries the launcher's own font.
    fn fit(
        &mut self,
        bounds: Bounds,
        text: &str,
        start: f32,
        face: Face,
    ) -> Result<(Vec<String>, f32, Face), String> {
        let rect = self.rect(bounds);
        let floor = self.ui.frame.min_size().max(12.);
        let (mut size, mut face) = (start, face);
        Ok(loop {
            let (lines, split) = self.lines_split(text, size, rect.width(), face)?;
            let limit = (bounds.3 / self.pitch(size, size + 3.)).floor().max(1.) as usize;
            let fallback = face == Face::Fallback;
            if lines.len() <= limit && (!split || fallback && size <= floor) {
                break (lines, size, face);
            }
            if size > floor {
                size = (size - 1.).max(floor);
            } else if split && !fallback {
                (size, face) = (start, Face::Fallback);
            } else if self.ui.frame.scale < 1. {
                // Where the screen-pixel floor makes text larger than the
                // design, a long text keeps as many lines as the box holds,
                // the last one ending in an ellipsis.
                let (mut lines, _) = self.lines_split(text, floor, rect.width(), face)?;
                let limit = (bounds.3 / self.pitch(floor, floor + 3.)).floor().max(1.) as usize;
                if lines.len() > limit {
                    lines.truncate(limit);
                    let last = lines.pop().unwrap_or_default();
                    lines.push(self.ellipsized(&last, floor, face, rect.width())?);
                }
                break (lines, floor, face);
            } else {
                log::warn!("Settings text unavailable in this layout: {text}");
                // "Unavailable" as usual; where it would split a word, in the
                // launcher's font at the smallest size; else the box stays empty.
                let unavailable = self.tr("settings.unavailable");
                let (lines, split) =
                    self.lines_split(&unavailable, start, rect.width(), Face::Regular)?;
                if !split {
                    break (lines, start, Face::Regular);
                }
                let (lines, split) =
                    self.lines_split(&unavailable, floor, rect.width(), Face::Fallback)?;
                break (
                    if split { Vec::new() } else { lines },
                    floor,
                    Face::Fallback,
                );
            }
        })
    }
    fn label(&mut self, bounds: Bounds, text: &str, size: f32) -> Result<(), String> {
        self.text(bounds, text, (size, self.theme.text, Align::Left))
    }
    fn note(&mut self, bounds: Bounds, text: &str, size: f32) -> Result<(), String> {
        self.text(bounds, text, (size, self.theme.muted, Align::Left))
    }
    /// "Settings / Parent /" in muted 13 px, the current page in 15 px semibold.
    fn breadcrumbs(&mut self, state: &Settings, right: f32) -> Result<(), String> {
        let (trail, current) = self.crumbs(state);
        let trail: Vec<String> = trail.into_iter().map(|t| format!("{t} /")).collect();
        let (mut small, mut large) = (13., 15.);
        let widths = loop {
            let mut widths = Vec::new();
            for part in &trail {
                widths.push(self.span(part, Face::Regular, small)? + 8.);
            }
            widths.push(self.span(&current, Face::Semibold, large)?);
            if widths.iter().sum::<f32>() <= right - 24. || small <= 12. {
                break widths;
            }
            small -= 0.5;
            large -= 1.;
        };
        let mut x = 24.;
        for (part, width) in trail.iter().zip(&widths) {
            self.text(
                (x, 1., *width, 44.),
                part,
                (small, self.theme.muted, Align::Left),
            )?;
            x += width;
        }
        self.text_face(
            (x, 0., (right - x).max(40.), 44.),
            &current,
            (large, self.theme.text, Align::Left),
            Face::Semibold,
        )
    }
    /// The pages above the current one, and the current page's title.
    fn crumbs(&mut self, state: &Settings) -> (Vec<String>, String) {
        let page = state.page();
        let mut trail = Vec::new();
        let current = match page {
            // Lista-longa: "Região / Fuso horário".
            _ if state.picker.as_ref().is_some_and(|p| p.full()) => {
                trail.push(self.tr(page.title()));
                let row = &state.picker.as_ref().expect("open list").row;
                self.tr(&state.label(row))
            }
            Page::Root => self.tr("settings.title"),
            Page::Achievements => self.tr("settings.cheevos"),
            // Loja-tema: "Aparência / Loja de temas / <theme>".
            Page::StoreTheme => {
                trail.extend(page.parent().iter().map(|key| self.tr(key)));
                let card = state.store.detail.as_ref().map(|d| &d.card);
                let card = card.or_else(|| state.store.cards().get(state.cursor));
                card.map_or_else(
                    || self.tr(page.title()),
                    |c| c.title(self.ui.shell.catalog.language()).to_owned(),
                )
            }
            // Calibrar-*: "Testar controle / Calibrar analógicos".
            Page::PadCalibrate => {
                trail.push(self.tr(Page::PadTest.title()));
                self.tr(page.title())
            }
            Page::Keyboard => {
                trail.push(self.tr("settings.title"));
                trail.push(self.tr(state.parent_page().title()));
                self.keyboard_name(state)
            }
            Page::Updates if state.updates.run.is_some() => {
                let (parents, current) = self.updates_trail(state).expect("a run");
                trail = parents;
                current
            }
            // Loja-modulo: "Sistema / Loja de módulos / <module>".
            Page::ModuleOffer => {
                trail.extend(page.parent().iter().map(|key| self.tr(key)));
                let card = state.modules.offer.as_ref().map(|o| &o.card);
                let card = card.or_else(|| state.modules.cards().get(state.cursor));
                card.map_or_else(|| self.tr(page.title()), |c| c.title().to_owned())
            }
            // A detail page: "Módulos / <first page> / <its item>"; another
            // page of the module: "Módulos / <first page> / <page>".
            Page::Module(m, p)
                if p > 0 || state.modules.declared(page).is_some_and(|d| d.detail) =>
            {
                let module = state.modules.view.modules.get(usize::from(m));
                trail.push(self.tr("settings.modules"));
                trail.extend(module.map(|m| {
                    m.pages
                        .first()
                        .map(|p| p.title.clone())
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| m.name.clone())
                }));
                let header = state.modules.detail_header(page);
                header
                    .map(|h| h.title.clone())
                    .or_else(|| state.modules.declared(page).map(|d| d.title.clone()))
                    .unwrap_or_default()
            }
            // "Sistema / Módulos / <module>" and its pages.
            Page::ModuleInfo | Page::Module(..) => {
                trail.extend(page.parent().iter().map(|key| self.tr(key)));
                let module = state.modules.module();
                let title = match page {
                    Page::Module(m, p) => state
                        .modules
                        .view
                        .modules
                        .get(usize::from(m))
                        .and_then(|m| m.pages.get(usize::from(p)))
                        .map(|p| p.title.clone())
                        .filter(|t| !t.is_empty()),
                    _ => None,
                };
                title
                    .or_else(|| module.map(|m| m.name.clone()))
                    .unwrap_or_else(|| self.tr(page.title()))
            }
            _ => {
                trail.push(self.tr("settings.title"));
                trail.extend(page.parent().iter().map(|key| self.tr(key)));
                self.tr(page.title())
            }
        };
        (trail, current)
    }
    /// A pane of the theme's glass, or the plain surface when the sidebar
    /// asks for `style = "plain"`.
    fn pane(&mut self, bounds: Bounds, radius: f32) -> Result<(), String> {
        let (rect, radius) = (self.rect(bounds), self.ui.px(radius) as f32);
        if self.look().bar.glass {
            let glass = self.theme.glass_or_default();
            self.ui.glass(rect, radius, &glass)
        } else {
            self.ui
                .rounded(rect, radius, self.theme.surface, Some(self.theme.border))
        }
    }
    /// The sidebar's page header: "‹ Parent" in a capsule, then the page's
    /// title in bold, as large as the line holds.
    fn back_header(&mut self, state: &Settings, right: f32) -> Result<(), String> {
        let (trail, current) = self.crumbs(state);
        let parent = trail
            .last()
            .cloned()
            .unwrap_or_else(|| self.tr("settings.title"));
        let x = self.back_capsule(&parent, 9.)? + 12.;
        let room = (right - 12. - x).max(40.);
        let mut size = 22.;
        while size > 15. && self.span(&current, Face::Bold, size)? > room {
            size -= 1.;
        }
        self.text_face(
            (x, 0., room, 46.),
            &current,
            (size, self.theme.text, Align::Left),
            Face::Bold,
        )
    }
    /// Whether this page's title stands on its own line under the capsule:
    /// the theme asks for it, and the page is rows the line can move down
    /// (pages laid out to the footer keep the title beside the capsule).
    fn title_below(&self, state: &Settings) -> bool {
        let look = self.look();
        look.sidebar
            && look.title_below
            && !matches!(
                state.page(),
                Page::Root | Page::Keyboard | Page::Achievements
            )
    }
    /// "‹ Parent" in its capsule, and the page's title large on the line
    /// under it, aligned with the rows' text.
    fn title_header(&mut self, state: &Settings) -> Result<(), String> {
        let (trail, current) = self.crumbs(state);
        let parent = trail
            .last()
            .cloned()
            .unwrap_or_else(|| self.tr("settings.title"));
        // Level with the status pill, as the title's line leaves room.
        self.back_capsule(&parent, 13.)?;
        let room = RIGHT - 28. - 12.;
        let mut size = TITLE_SIZE;
        while size > 18. && self.span(&current, Face::Bold, size)? > room {
            size -= 1.;
        }
        self.text_face(
            (28., 42., room, TITLE_LINE),
            &current,
            (size, self.theme.text, Align::Left),
            Face::Bold,
        )
    }
    /// "‹ Parent" in a capsule of the sidebar's material at the top left;
    /// its right edge in reference pixels.
    fn back_capsule(&mut self, parent: &str, top: f32) -> Result<f32, String> {
        let mut back = format!("‹ {parent}");
        let most = self.rect((0., 0., 150., 1.)).width();
        if self.ui.measure(&back, Face::Semibold, 13.)? > most {
            back = self.ellipsized(&back, 13., Face::Semibold, most)?;
        }
        let width = self.span(&back, Face::Semibold, 13.)? + 26.;
        self.pane((16., top, width, 28.), 14.)?;
        self.text_face(
            (16., top, width, 28.),
            &back,
            (13., self.theme.text, Align::Center),
            Face::Semibold,
        )?;
        Ok(16. + width)
    }
    fn draw(&mut self, state: &Settings) -> Result<(), String> {
        // The keyboard on a sheet opens over the page it was called from,
        // dimmed; the sheet carries its own title.
        let sheet = state.page() == Page::Keyboard && self.theme.screens.keyboard.sheet;
        if let Some(behind) = state.under_keyboard().filter(|_| sheet) {
            self.draw(&behind)?;
            self.ui.scrim(self.theme, 1.)?;
        }
        let right = self.ui.status_header(self.theme)? as f32 / self.ui.frame.scale;
        if let (Page::InfoDetail(index), true) = (state.page(), self.title_below(state)) {
            // "‹ System information" and the item as the large title.
            self.back_capsule(&self.tr("settings.info"), 13.)?;
            let item = self.tr(crate::settings::information::ITEMS[index.min(5)].0);
            self.text_face(
                (28., 42., RIGHT - 40., TITLE_LINE),
                &item,
                (TITLE_SIZE, self.theme.text, Align::Left),
                Face::Bold,
            )?;
        } else if let Page::InfoDetail(index) = state.page() {
            let base = self.tr("settings.info");
            let item = self.tr(crate::settings::information::ITEMS[index.min(5)].0);
            let title = format!("{base} › {item}");
            let mut size = 15.;
            while size > 12. && self.span(&title, Face::Semibold, size)? > right - 24. {
                size -= 1.;
            }
            let base_width = self.span(&base, Face::Semibold, size)?;
            let arrow_width = self.span(" › ", Face::Semibold, size)?;
            self.text_face(
                (24., 0., base_width, 44.),
                &base,
                (size, self.theme.text, Align::Left),
                Face::Semibold,
            )?;
            self.text_face(
                (24. + base_width, 0., arrow_width, 44.),
                " › ",
                (size, self.theme.muted, Align::Left),
                Face::Semibold,
            )?;
            self.text_face(
                (
                    24. + base_width + arrow_width,
                    0.,
                    right - 24. - base_width - arrow_width,
                    44.,
                ),
                &item,
                (size, self.theme.text, Align::Left),
                Face::Semibold,
            )?;
        } else if state.page() == Page::Info && self.title_below(state) {
            self.title_header(state)?;
        } else if state.page() == Page::Info {
            self.text_face(
                (24., 0., right - 24., 44.),
                &self.tr("settings.info"),
                (15., self.theme.text, Align::Left),
                Face::Semibold,
            )?;
        } else {
            let right = self.pad_steps(state, right)?;
            match (self.look().sidebar, state.page()) {
                _ if sheet => {}
                // The sidebar holds the root's title.
                (true, Page::Root) => {}
                (true, _) if self.title_below(state) => self.title_header(state)?,
                (true, _) => self.back_header(state, right)?,
                (false, _) => self.breadcrumbs(state, right)?,
            }
        }
        let rows: Vec<Row> = state.visible_rows();
        let picker = state.picker.as_ref();
        self.under_title(state, |view| view.content(state, &rows))?;
        if let Some(picker) = picker.filter(|p| !p.full()) {
            // The whole screen dimmed, the header too; then the list.
            self.ui.scrim(self.theme, 1.)?;
            self.under_title(state, |view| view.picker_panel(state, &rows, picker))?;
        }
        let error = state.error.as_ref().filter(|(id, _)| {
            !matches!(state.page(), Page::Info | Page::InfoDetail(_))
                && (id.is_none() || rows.iter().any(|r| Some(r.id) == *id))
        });
        // Failures and confirmations count apart; either restarts the timer.
        let seq = state.error_seq.wrapping_add(state.note_seq);
        let hold = if state.brief { BRIEF_TIME } else { BANNER_TIME };
        let alpha = self
            .ui
            .settings_banner
            .alpha(error, (seq, hold), self.ui.frame.now);
        if let Some((id, error)) = self.ui.settings_banner.shown.clone().filter(|_| alpha > 0.) {
            let fade = |c: Rgba| Rgba {
                a: (f32::from(c.a) * alpha) as u8,
                ..c
            };
            let (x, y, w, h) = if state.page() == Page::Root && self.look().sidebar {
                let x = self.sidebar_right() + 16.;
                (x, 318., RIGHT - x, 80.)
            } else if state.page() == Page::Root {
                (386., 318., 230., 110.)
            } else if sheet {
                // Over the sheet's top, in sight above the keys.
                let top = self.sheet_top(state);
                (24., top - 48., 592., 40.)
            } else if state.page() == Page::Keyboard {
                (24., 296., 592., 40.)
            } else if state.page() == Page::StoreTheme {
                // Above the install button, which must stay in sight.
                (20., 336., 600., 40.)
            } else {
                (24., 384., 592., 40.)
            };
            let rise = self.ui.motion().distance(24.) * (1. - alpha);
            let bounds = (x, y + rise, w, h);
            self.ui.rounded(
                self.rect(bounds),
                self.ui.px(10.) as f32,
                fade(self.theme.surface),
                Some(fade(self.theme.border)),
            )?;
            let (x, y, w, h) = bounds;
            // Known failures arrive as locale keys; anything else stays generic.
            let message = if translated(&error) {
                self.tr(&error)
            } else {
                log::debug!("Settings error on {id:?}: {error}");
                self.tr("settings.failed")
            };
            self.text(
                (x + 12., y + 4., w - 24., h - 8.),
                &message,
                (13., fade(self.theme.text), Align::Left),
            )?;
        }
        let footer = self.footer_top();
        let themed = self.look().themed();
        if !themed {
            self.ui.divider(
                0,
                self.ui.px(footer),
                self.ui.frame.width,
                self.theme.border,
            )?;
        }
        let left = self.footer_hints(state)?;
        let status = if state.loading {
            Some(self.ui.shell.catalog.text("loading"))
        } else if let Some(picker) = picker.filter(|p| p.full()) {
            Some(self.picker_status(picker))
        } else if matches!(state.page(), Page::Store | Page::StoreTheme) {
            self.store_status(state, left - 36.)
        } else if matches!(state.page(), Page::Updates | Page::UpdatePackages) {
            self.updates_status(state)
        } else if state.raimport.working && state.page() == Page::RaImport {
            Some(self.tr("raimport.importing"))
        } else if let Some(note) = self.modules_status(state) {
            Some(note)
        } else if state.page() == Page::Hotkeys {
            Some(self.tr("controls.hotkeys_note"))
        } else if state.page() == Page::UsbAdapters {
            state
                .adapters
                .as_ref()
                .map(|usb| match usb.table.date.as_str() {
                    "" => self.tr("usb.no_table"),
                    _ => self.ui.shell.catalog.format(
                        "usb.table_date",
                        &[("date", &usb.table.day(self.ui.shell.catalog.language()))],
                    ),
                })
        } else if let Some(note) = state.joypad_note() {
            Some(self.tr(note))
        } else if state.page() == Page::Bios {
            Some(self.tr("bios.footer"))
        } else if state.page() == Page::ReportText {
            self.report_status(state)
        } else if let Some(ago) = state.launcher_note(std::time::SystemTime::now()) {
            let ago = crate::settings::information::value(&self.ui.shell.catalog, &ago);
            Some(
                self.ui
                    .shell
                    .catalog
                    .format("launcher.synced", &[("time", &ago)]),
            )
        } else if state.page() == Page::Resume {
            Some(self.tr("resume.note"))
        } else if state.page() == Page::Power {
            Some(self.tr("power.note"))
        } else if state.page() == Page::InGame {
            Some(self.tr("in_game.note"))
        } else if state.page() == Page::Performance {
            Some(self.tr("perf.note"))
        } else if state.page() == Page::Image {
            Some(self.tr("image.hint"))
        } else if let Some(note) = state.savesync_note() {
            Some(self.tr(&note))
        } else if let Some(note) = state.remote_note() {
            Some(self.tr(&note))
        } else if state.capturing() && state.page() == Page::LauncherControls {
            Some(self.tr(&format!(
                "controls.press_hint|button={}",
                state.cancel_pad().name()
            )))
        } else if matches!(state.page(), Page::Info | Page::InfoDetail(_)) {
            Some(self.tr(if state.page() == Page::Info {
                "settings.updated_now"
            } else {
                "settings.refresh_interval"
            }))
        } else if state.page() == Page::Achievements && state.value(Id::Cheevos) != "1" {
            Some(self.tr("settings.cheevos_off_note"))
        } else if let Some((busy, at)) = state.refreshing() {
            if busy {
                Some(self.tr("settings.refreshing"))
            } else {
                at.map(|at| {
                    let seconds = self.ui.frame.now.saturating_duration_since(at).as_secs();
                    self.ui
                        .shell
                        .catalog
                        .format("settings.updated_ago", &[("count", &seconds.to_string())])
                })
            }
        } else {
            None
        };
        if let Some(status) = status {
            // Beside the sidebar, not under it.
            let x = if self.look().sidebar && state.page() == Page::Root {
                self.sidebar_right() + 16.
            } else {
                24.
            };
            self.note((x, footer, (left - 12. - x).max(60.), 48.), &status, 13.)?;
        }
        if let Some(offer) = &state.convert {
            return self.ui.convert_question(offer, self.theme);
        }
        // A theme install shows its progress, not a question.
        if let (Some("store.installing"), Some(progress), Some(detail)) = (
            state.store.working,
            state.store.progress.as_ref(),
            state.store.detail.as_ref(),
        ) {
            let name = detail
                .card
                .title(self.ui.shell.catalog.language())
                .to_owned();
            let title = self
                .ui
                .shell
                .catalog
                .format("store.installing", &[("name", &name)]);
            return self.progress_window(
                &title,
                &crate::settings::store::INSTALL_STEPS,
                progress,
                state.store.cancelling,
            );
        }
        // So does a module install.
        if let (true, Some(progress), Some(offer)) = (
            state.modules.working,
            state.modules.progress.as_ref(),
            state.modules.offer.as_ref(),
        ) {
            let title = self
                .ui
                .shell
                .catalog
                .format("store.installing", &[("name", offer.card.title())]);
            return self.progress_window(
                &title,
                &crate::settings::store::INSTALL_STEPS,
                progress,
                false,
            );
        }
        use crate::HintButton::Key;
        type Hints = &'static [(crate::HintButton, &'static str)];
        // Question, explanation, and the answers (none while the host works).
        let dialog: Option<(String, Option<String>, Option<Hints>)> =
            if let Some(key) = state.reboot_prompt {
                Some((
                    self.tr(key),
                    None,
                    Some(&[(Key('A'), "menu.reboot"), (Key('B'), "settings.later")]),
                ))
            } else if let Some(name) = &state.confirm_forget {
                let bluetooth = state.page() == Page::Bluetooth;
                let name = state
                    .bt
                    .iter()
                    .find(|d| bluetooth && d.addr == *name)
                    .map_or(name, |d| &d.name);
                let key = if bluetooth {
                    "settings.bt_forget_question"
                } else {
                    "settings.forget_question"
                };
                Some((
                    self.ui.shell.catalog.format(key, &[("name", name)]),
                    None,
                    Some(&[(Key('A'), "settings.forget"), (Key('B'), "hint.cancel")]),
                ))
            } else if let Some(confirm) = &state.storage.confirm {
                let (question, detail, hints) = confirm.dialog();
                Some((self.tr(question), Some(self.tr(detail)), Some(hints)))
            } else if let Some(card) = state
                .updates
                .card
                .as_ref()
                .filter(|_| state.updates.confirm_card)
            {
                Some((
                    self.ui
                        .shell
                        .catalog
                        .format("updates.card_question", &[("id", &card.id)]),
                    Some(self.tr("updates.card_what")),
                    Some(&[(Key('A'), "hint.confirm"), (Key('B'), "hint.cancel")]),
                ))
            } else if state.diag.confirm_send {
                Some((
                    self.tr("diag.send_question"),
                    Some(self.tr("diag.send_what")),
                    Some(crate::settings::diag::SEND_HINTS),
                ))
            } else if let Some((question, detail)) = state.launcher_question() {
                Some((
                    crate::settings::information::value(&self.ui.shell.catalog, &question),
                    Some(self.tr(detail)),
                    Some(crate::settings::launcher::CONFIRM_HINTS),
                ))
            } else if let Some((question, detail, hints)) = state.remote_question() {
                Some((self.tr(question), Some(self.tr(detail)), Some(hints)))
            } else if let Some((question, detail)) = state.compat_question() {
                Some((
                    crate::settings::information::value(&self.ui.shell.catalog, &question),
                    Some(self.tr(detail)),
                    Some(crate::settings::compat::CONFIRM_HINTS),
                ))
            } else if let Some((title, detail)) = state.hotkey_prompt() {
                Some((
                    self.tr(&title),
                    Some(self.tr(&detail)),
                    Some(&[(Key('B'), "hint.cancel")]),
                ))
            } else if let Some(detail) = state
                .store
                .detail
                .as_ref()
                .filter(|_| state.store.working.is_some() || state.store.confirm_remove)
            {
                let name = detail
                    .card
                    .title(self.ui.shell.catalog.language())
                    .to_owned();
                Some(match state.store.working {
                    Some(key) => (
                        self.ui.shell.catalog.format(key, &[("name", &name)]),
                        Some(self.tr("store.wait")),
                        None,
                    ),
                    None => (
                        self.ui
                            .shell
                            .catalog
                            .format("store.remove_question", &[("name", &name)]),
                        Some(self.tr("store.remove_detail")),
                        Some(&[(Key('A'), "store.remove"), (Key('B'), "hint.cancel")]),
                    ),
                })
            } else if let Some((_, question)) = &state.modules.confirm {
                Some((
                    question.clone(),
                    None,
                    Some(&[(Key('A'), "hint.confirm"), (Key('B'), "hint.cancel")]),
                ))
            } else if let Some(module) = state
                .modules
                .module()
                .filter(|_| state.modules.confirm_remove)
            {
                Some((
                    self.ui
                        .shell
                        .catalog
                        .format("modules.remove_question", &[("name", &module.name)]),
                    Some(self.tr("modules.remove_detail")),
                    Some(&[
                        (Key('A'), "modules.remove"),
                        (Key('X'), "modules.remove_all"),
                        (Key('B'), "hint.cancel"),
                    ]),
                ))
            } else if let Some(offer) = state
                .modules
                .offer
                .as_ref()
                .filter(|_| state.modules.working)
            {
                Some((
                    self.ui
                        .shell
                        .catalog
                        .format("store.installing", &[("name", offer.card.title())]),
                    Some(self.tr("store.wait")),
                    None,
                ))
            } else if let Some(name) = state
                .bios_system()
                .filter(|_| state.bios.installing)
                .map(|s| s.name.clone())
            {
                Some((
                    self.ui
                        .shell
                        .catalog
                        .format("bios.installing", &[("name", &name)]),
                    Some(self.tr("bios.wait")),
                    None,
                ))
            } else if let Some(key) = state.storage.working {
                Some((self.tr(key), Some(self.tr("settings.wait_storage")), None))
            } else if state.converting {
                Some((
                    self.tr("convert.working"),
                    Some(self.tr("convert.wait")),
                    None,
                ))
            } else if let Some(adapter) = state.usb_adapter().filter(|_| state.usb_details) {
                let chips = state
                    .adapters
                    .as_ref()
                    .map_or(&[][..], |u| &u.table.chips[..]);
                Some((
                    adapter.name.clone(),
                    Some(adapter.advice(chips, &self.ui.shell.catalog)),
                    Some(&[(Key('B'), "hint.back")]),
                ))
            } else {
                // The rejoin after the switch went on can be cancelled.
                const CANCEL: &[(crate::HintButton, &str)] =
                    &[(crate::HintButton::Key('B'), "hint.cancel")];
                state.connecting.as_ref().map(|ssid| {
                    (
                        self.ui
                            .shell
                            .catalog
                            .format("settings.connecting", &[("name", ssid)]),
                        Some(self.tr("settings.wait")),
                        state.rejoining.then_some(CANCEL),
                    )
                })
            };
        // A question dims the page, its footer too: the question's own
        // hints are drawn again over the dimming, never left under it.
        if state.page() == Page::Bios && state.bios.confirm {
            let theme = self.theme;
            self.ui
                .pop_in(crate::render::Pop::Dialog, "bios", (theme, 1.17), |ui| {
                    View { ui, theme }.bios_question(state)
                })?;
            return self.footer_hints(state).map(|_| ());
        }
        if let Some((question, detail, hints)) = dialog {
            let theme = self.theme;
            self.ui
                .pop_in(crate::render::Pop::Dialog, &question, (theme, 1.), |ui| {
                    // Designed on 640x480: centered on a taller screen.
                    ui.staged((640., 480.), |ui| {
                        View { ui, theme }.dialog(&question, detail.as_deref(), hints)
                    })
                })?;
            return self.footer_hints(state).map(|_| ());
        }
        Ok(())
    }
    /// The page under its header: rows, panels and the open list.
    fn content(&mut self, state: &Settings, rows: &[Row]) -> Result<(), String> {
        let picker = state.picker.as_ref();
        match state.page() {
            _ if picker.is_some_and(|p| p.full()) => self.picker_page(state)?,
            Page::Root => self.root(state)?,
            Page::Info => self.info(state)?,
            Page::InfoDetail(index) => self.info_detail(state, index)?,
            Page::Soon(_) => {
                self.panel((24., 90., 592., 100.), false)?;
                self.text(
                    (40., 100., 560., 80.),
                    &self.tr("settings.soon"),
                    (20., self.theme.text, Align::Center),
                )?;
            }
            Page::Appearance => self.appearance_page(state, rows)?,
            Page::Store => self.store_grid(state)?,
            Page::StoreTheme => self.store_detail(state)?,
            Page::Modules => self.modules_list(state, rows)?,
            Page::Module(..) => self.module_page(state, rows)?,
            Page::ModuleStore => self.module_store(state)?,
            Page::ModuleInfo | Page::ModuleOffer => self.module_offer(state)?,
            Page::AccentColor => self.custom_page(state)?,
            Page::Mangohud => self.mangohud_page(state, rows)?,
            Page::MangohudItems => self.mangohud_items(state)?,
            Page::Wifi => self.wifi(state)?,
            Page::Network => self.services(state, rows)?,
            Page::Bluetooth => self.bluetooth(state)?,
            Page::Keyboard => self.keyboard(state)?,
            Page::Updates => self.updates_page(state, rows)?,
            Page::UpdatePackages => self.update_packages(state)?,
            Page::RaImport => self.raimport_page(state, rows)?,
            Page::RaImportList => self.raimport_list(state)?,
            Page::Roms => self.roms_page(state, rows)?,
            Page::RomsList => self.roms_list(state)?,
            Page::UsbAdapters => self.usb_page(state)?,
            Page::Diagnostics => self.diag_page(state, rows)?,
            Page::ErrorReports => self.reports_page(state, rows)?,
            Page::RemoteSupport => self.remote_page(state, rows)?,
            Page::ReportText => self.report_text(state)?,
            Page::LauncherLog => {
                let launcher = &state.launcher;
                self.text_lines(&launcher.log, launcher.scroll)?
            }
            Page::Bios => self.bios_page(state)?,
            Page::Shortcuts => self.shortcuts_page(state)?,
            Page::PadTest => self.pad_test(state)?,
            Page::PadCalibrate => self.pad_calibrate(state)?,
            Page::Scraper => {
                self.rows_at(state, rows, &placements(Page::Scraper, rows), 384.)?;
                self.scraper_panel(state)?;
            }
            Page::Achievements => {
                let right = cheevos::ROWS_RIGHT;
                self.rows_at(state, rows, &placements(Page::Achievements, rows), right)?;
                self.cheevos_panel(state)?;
            }
            Page::Storage => {
                let positions = placements(Page::Storage, rows);
                self.list(
                    state,
                    &positions,
                    RIGHT,
                    |view, n, y, position, selected| {
                        view.row(state, &rows[n], (y, position.height), RIGHT, selected)?;
                        let card = match rows[n].id {
                            Id::UnifiedCard => state.storage.unified.as_ref(),
                            Id::StorageCard => state.storage.card.as_ref(),
                            Id::SecondCard => state.storage.second.as_ref(),
                            _ => None,
                        };
                        match card {
                            Some(card) => view.card_meter(card.percent, y + position.height),
                            None => Ok(()),
                        }
                    },
                )?
            }
            Page::Hotkeys => {
                let positions = placements(Page::Hotkeys, rows);
                self.rows_at(state, rows, &positions, RIGHT)?;
                let rule = positions[0].bottom() + ROW_GAP + 3.;
                self.ui.divider(
                    self.ui.px(28.),
                    self.ui.px(rule),
                    self.ui.px(RIGHT - 40.) as u32,
                    self.theme.border,
                )?;
            }
            Page::Image => self.picture_page(state, rows)?,
            Page::SaveSync | Page::SaveSyncTarget => self.savesync_page(state, rows)?,
            Page::SaveSyncConflict => self.savesync_conflict_page(state)?,
            page => self.rows_at(state, rows, &placements(page, rows), RIGHT)?,
        }
        Ok(())
    }
    /// `draw` where the page's content stands: under the title's own line
    /// when it has one (`title_below`), the whole page moved down by that
    /// line and ending where it always did; else the page as it is.
    fn under_title(
        &mut self,
        state: &Settings,
        draw: impl FnOnce(&mut View<'_, '_, '_>) -> Result<(), String>,
    ) -> Result<(), String> {
        if !self.title_below(state) {
            return draw(self);
        }
        let theme = self.theme;
        let line = self.ui.px(TITLE_LINE);
        let (width, height) = (self.ui.frame.width, self.ui.frame.height);
        let area = Rect::new(0, line, width, height.saturating_sub(line as u32).max(1));
        let tall = self.bottom() - TITLE_LINE;
        self.ui
            .staged_in(area, (640., tall), |ui| draw(&mut View { ui, theme }))
    }
    /// The footer's hints, where the theme puts them; their left edge in
    /// reference pixels. On the keyboard's sheet they sit inside the sheet,
    /// without a capsule of their own over it.
    fn footer_hints(&mut self, state: &Settings) -> Result<f32, String> {
        let footer = self.footer_top();
        let (width, y, h) = (
            self.ui.frame.width,
            self.ui.px(footer),
            self.ui.px(self.bottom() - footer) as u32,
        );
        let sheet = state.page() == Page::Keyboard && self.theme.screens.keyboard.sheet;
        let left = match self.module_hints(state) {
            // A module's own texts, in the theme's capsule too.
            Some(labels) if self.look().themed() && !sheet => {
                self.ui.placed_labels(&labels, self.theme, (width, y, h))?
            }
            Some(labels) => self.ui.hint_labels(&labels, self.theme, width, y, h)?,
            None if self.look().themed() && !sheet => {
                self.ui
                    .placed_hints(state.hints(), self.theme, (width, y, h))?
            }
            None => self.ui.hints(state.hints(), self.theme, width, y, h)?,
        };
        Ok(left as f32 / self.ui.frame.scale)
    }
    /// A question with its explanation and answers, or a wait message.
    fn dialog(
        &mut self,
        question: &str,
        detail: Option<&str>,
        hints: Option<&[(crate::HintButton, &str)]>,
    ) -> Result<(), String> {
        if let (Some(detail), Some(hints)) = (detail, hints) {
            return self.question(question, detail, hints);
        }
        // A question without an explanation, in the theme's [dialog] too.
        let style = self.theme.screens.dialog;
        if let (Some(hints), true) = (hints, style != crate::screens::DialogStyle::default()) {
            return self.styled_question(question, detail.unwrap_or(""), hints, style);
        }
        self.panel((80., 158., 480., 164.), false)?;
        self.label((104., 174., 432., 80.), question, 18.)?;
        if let Some(detail) = detail {
            self.note((104., 262., 432., 40.), detail, 14.)?;
        }
        if let Some(hints) = hints {
            self.ui.hints(
                hints,
                self.theme,
                self.ui.px(550.) as u32,
                self.ui.px(264.),
                self.ui.px(34.) as u32,
            )?;
        }
        Ok(())
    }
    /// A question, its explanation and the answers, in a panel sized to the
    /// wrapped text and centered above the footer.
    fn question(
        &mut self,
        question: &str,
        detail: &str,
        hints: &[(crate::HintButton, &str)],
    ) -> Result<(), String> {
        let style = self.theme.screens.dialog;
        if style != crate::screens::DialogStyle::default() {
            return self.styled_question(question, detail, hints, style);
        }
        let height = |view: &mut Self, text: &str, size: f32, most: f32| {
            view.fit((104., 0., 432., most), text, size, Face::Regular)
                .map(|(lines, size, _)| lines.len() as f32 * view.pitch(size, size + 3.))
        };
        let title = height(self, question, 18., 63.)?;
        let body = height(self, detail, 14., 136.)?;
        let total = 20. + title + 8. + body + 18. + 34. + 16.;
        let top = ((432. - total) / 2.).round();
        self.panel((80., top, 480., total), false)?;
        self.label((104., top + 20., 432., title), question, 18.)?;
        self.note((104., top + 28. + title, 432., body), detail, 14.)?;
        self.ui
            .hints(
                hints,
                self.theme,
                self.ui.px(550.) as u32,
                self.ui.px(top + total - 50.),
                self.ui.px(34.) as u32,
            )
            .map(|_| ())
    }
    /// The question as the theme's `[dialog]` draws it: its width, corners
    /// and glass, a disc with an icon on top and the answers as buttons
    /// side by side, the one A takes last and lit.
    fn styled_question(
        &mut self,
        question: &str,
        detail: &str,
        hints: &[(crate::HintButton, &str)],
        style: crate::screens::DialogStyle,
    ) -> Result<(), String> {
        let w = style.width.map_or(480., |w| (w * 480.).min(600.));
        let x = ((640. - w) / 2.).round();
        let tw = w - 48.;
        let height = |view: &mut Self, text: &str, size: f32, most: f32| {
            view.fit((x + 24., 0., tw, most), text, size, Face::Regular)
                .map(|(lines, size, _)| lines.len() as f32 * view.pitch(size, size + 3.))
        };
        let title = height(self, question, 18., 63.)?;
        // A question without explanation closes up on its answers.
        let (body, gap) = if detail.trim().is_empty() {
            (0., 0.)
        } else {
            (height(self, detail, 14., 136.)?, 8.)
        };
        let icon = if style.icon { 56. } else { 0. };
        let buttons = if style.buttons_row { 38. } else { 34. };
        let total = 20. + icon + title + gap + body + 18. + buttons + 16.;
        let top = ((432. - total) / 2.).round();
        let rect = self.rect((x, top, w, total));
        let radius = self.ui.px(style.radius.map_or(10., |r| r * 480.)) as f32;
        if style.glass {
            // Over the page dimmed: the surface under the glass, so the
            // rows under the question never read through it.
            self.ui.cast_shadow(rect, radius)?;
            self.ui.rounded(
                rect,
                radius,
                Rgba {
                    a: 240,
                    ..self.theme.surface
                },
                None,
            )?;
            self.ui
                .glass(rect, radius, &self.theme.glass_or_default())?;
        } else {
            self.ui
                .rounded(rect, radius, self.theme.surface, Some(self.theme.border))?;
        }
        let align = if style.icon {
            Align::Center
        } else {
            Align::Left
        };
        if style.icon {
            let disc = self.rect((320. - 22., top + 18., 44., 44.));
            let ring = mix(self.theme.surface, self.theme.warning, 0.22);
            self.ui
                .rounded(disc, disc.width() as f32 / 2., ring, None)?;
            let glyph = self.rect((320. - 11., top + 29., 22., 22.));
            self.ui.icon(Glyph::Alert, glyph, self.theme.warning)?;
        }
        let y = top + 20. + icon;
        self.text(
            (x + 24., y, tw, title),
            question,
            (18., self.theme.text, align),
        )?;
        if body > 0. {
            self.text(
                (x + 24., y + title + gap, tw, body),
                detail,
                (14., self.theme.muted, align),
            )?;
        }
        let bottom = top + total - 16. - buttons;
        if !style.buttons_row {
            return self
                .ui
                .hints(
                    hints,
                    self.theme,
                    self.ui.px(x + w - 10.) as u32,
                    self.ui.px(bottom),
                    self.ui.px(34.) as u32,
                )
                .map(|_| ());
        }
        // Side by side, A's answer last (at the right) and lit.
        let mut answers: Vec<_> = hints.iter().collect();
        answers.sort_by_key(|(button, _)| *button == crate::HintButton::Key('A'));
        let n = answers.len().max(1) as f32;
        let bw = (tw - 8. * (n - 1.)) / n;
        for (k, (button, key)) in answers.into_iter().enumerate() {
            let at = (x + 24. + k as f32 * (bw + 8.), bottom, bw, buttons);
            let lit = *button == crate::HintButton::Key('A');
            // Forgetting, removing and restarting answer in red.
            let danger = DESTRUCTIVE.contains(key);
            let (fill, ink) = match (lit, danger) {
                (true, false) => (self.theme.highlight_bg, self.theme.highlight_text),
                (true, true) => (self.theme.danger, self.theme.highlight_text),
                (false, _) => (self.theme.surface_elevated, self.theme.text),
            };
            let pill = self.rect(at);
            self.ui
                .rounded(pill, pill.height() as f32 / 2., fill, None)?;
            let text = self.tr(key);
            self.text_face(at, &text, (14., ink, Align::Center), Face::Semibold)?;
        }
        Ok(())
    }
    /// Shared scrolling list: sections, clipping and the eased offset.
    fn list(
        &mut self,
        state: &Settings,
        positions: &[Placement],
        right: f32,
        draw: impl FnMut(&mut Self, usize, f32, Placement, bool) -> Result<(), String>,
    ) -> Result<(), String> {
        self.list_from(state, positions, (VIEW_TOP, right), draw)
    }
    /// The same list under something that stays put (`top`).
    fn list_from(
        &mut self,
        state: &Settings,
        positions: &[Placement],
        (top, right): (f32, f32),
        mut draw: impl FnMut(&mut Self, usize, f32, Placement, bool) -> Result<(), String>,
    ) -> Result<(), String> {
        let selected = positions.get(state.cursor).copied().unwrap_or(Placement {
            top,
            height: 0.,
            section: None,
            searching: None,
            trail: 0.,
        });
        let bottom = positions.last().map_or(top, |p| p.end());
        let offset = self.ui.settings_scroll.offset(
            state.page(),
            // A list under something fixed keeps the selection below it.
            selected.selected_top() - (top - VIEW_TOP),
            selected.end(),
            (bottom, self.view_bottom()),
            self.ui.frame.now,
        );
        self.ui
            .canvas
            .set_clip_rect(self.rect((16., top, right - 16., self.view_bottom() - top)));
        let result = (|| {
            if self.look().inset && state.page() != Page::Achievements {
                self.groups(positions, offset, (top, right))?;
            }
            for (n, position) in positions.iter().enumerate() {
                let y = position.top - offset;
                if state.page() == Page::Achievements
                    && (y < top || y + position.height > self.view_bottom())
                {
                    continue;
                }
                if position.end() - offset < top
                    || position.selected_top() - offset >= self.view_bottom()
                {
                    continue;
                }
                if let (Some(section), Some(skeleton)) = (position.section, position.searching) {
                    self.searching(section, y - position.lead(), skeleton)?;
                } else if let Some(section) = position.section {
                    let heading = if let Some(text) = self.module_section(state, section, n) {
                        text
                    } else if section == MEDIA_SECTION {
                        let count = state.media_tokens().len();
                        self.tr(&format!("{section}|count={count}|total={}", MEDIA.len()))
                    } else {
                        self.tr(section)
                    }
                    .to_uppercase();
                    self.text(
                        (28., y - SECTION_HEIGHT, right - 40., SECTION_HEIGHT),
                        &heading,
                        (11., self.theme.muted, Align::Left),
                    )?;
                }
                let selected = n == state.cursor;
                self.row_panel((16., y, right - 16., position.height), selected)?;
                draw(self, n, y, *position, selected)?;
            }
            Ok(())
        })();
        self.ui.canvas.set_clip_rect(None);
        if state.page() == Page::Achievements && bottom > self.view_bottom() {
            let span = self.view_bottom() - top - 8.;
            let scale = span / (bottom - top);
            self.capsule(
                (right + 4., top + 4. + offset * scale, 3., span * scale),
                faded(self.theme.muted, 0.38),
            )?;
        }
        result
    }
    /// Sections and variable-height rows share one geometry with scrolling.
    fn rows_at(
        &mut self,
        state: &Settings,
        rows: &[Row],
        positions: &[Placement],
        right: f32,
    ) -> Result<(), String> {
        self.list(state, positions, right, |view, n, y, position, selected| {
            view.row(state, &rows[n], (y, position.height), right, selected)
        })
    }
    fn row(
        &mut self,
        state: &Settings,
        row: &Row,
        (y, height): (f32, f32),
        right: f32,
        selected: bool,
    ) -> Result<(), String> {
        // The Debian row carries its download (Progresso-linha).
        if let (Id::CompatRuntime, true, Some(progress)) = (
            row.id,
            state.compat_downloading(),
            state.compat.progress.as_ref(),
        ) {
            let label = self.tr(&state.label(row));
            return self.progress_row(
                &label,
                (y, height),
                right,
                (
                    progress,
                    &crate::settings::compat::DOING,
                    state.compat.cancelling,
                ),
            );
        }
        // Signing out is a quiet action (Config-ra).
        let ink = if state.disabled(row.id) || (row.id == Id::CheevosLogout && !selected) {
            selection(selected, self.theme.muted, self.theme.accent_text_secondary)
        } else {
            self.ink(selected)
        };
        let face = selection(selected, Face::Regular, Face::Semibold);
        let mut label = self.tr(&state.label(row));
        // A switch needs little room: its title and subtitle take the rest.
        let full = if row.kind == Kind::Toggle {
            right - 98.
        } else {
            (right - 46.) * 0.48
        };
        // Action rows only show a short link on the right, and the USB rows a
        // short reading: the label may use the rest.
        let link = match row.kind {
            Kind::Action => {
                self.ui.measure(
                    &state.display_value(row.id, &self.ui.shell.catalog),
                    face,
                    14.,
                )? as f32
                    / self.ui.frame.scale
            }
            // Resume and Power: short choices between arrows leave the
            // long descriptions their room (Config-retomar, Config-energia).
            Kind::Value
                if matches!(
                    state.page(),
                    Page::Resume
                        | Page::Power
                        | Page::IdleScreen
                        | Page::InGame
                        | Page::Performance
                        | Page::Image
                        | Page::Launcher
                ) =>
            {
                self.ui
                    .measure(&state.display_value(row.id, &self.ui.shell.catalog), face, 14.)?
                    as f32
                    / self.ui.frame.scale
                    + 36.
                    // A long list's mark after the arrows ("Nunca" stays whole).
                    + if state.listable(row.id, row.kind) { 22. } else { 0. }
            }
            _ if reading(row.id) => {
                self.ui.measure(
                    &state.display_value(row.id, &self.ui.shell.catalog),
                    Face::Mono,
                    14.,
                )? as f32
                    / self.ui.frame.scale
            }
            _ => f32::MAX,
        };
        let full = full.max(right - 46. - link - 24.);
        let mut warning = false;
        let subtitle = match row.id {
            Id::ScraperMedia => Some(self.media_summary(state, full)?),
            Id::RaOverrides | Id::RaShaders => state
                .raimport_detail(row.id)
                .map(|refs: Vec<String>| {
                    crate::settings::raimport::joined(&self.ui.shell.catalog, &refs)
                })
                .or_else(|| row.subtitle.map(|key| self.tr(key))),
            Id::RomsLink | Id::RomsLeft | Id::RomsRetry => {
                warning = state.roms_warning(row.id);
                state.subtitle(row).map(|text| self.tr(&text))
            }
            Id::ModuleEntry(n) => state.modules.view.modules.get(usize::from(n)).map(|m| {
                let (line, warn) = self.module_line(m);
                warning = warn;
                line
            }),
            // What failed and the game's name are data: shortened, never dropped.
            Id::ReportsLatest => {
                let width = self.rect((0., 0., full, 1.)).width();
                if self.ui.measure(&label, face, 15.)? > width {
                    label = self.ellipsized(&label, 15., face, width)?;
                }
                match state.subtitle(row).map(|text| self.tr(&text)) {
                    Some(text) if self.ui.measure(&text, Face::Regular, 12.)? > width => {
                        Some(self.ellipsized(&text, 12., Face::Regular, width)?)
                    }
                    text => text,
                }
            }
            Id::CheevosWebKey if !state.cheevos.web_key && !state.cheevos.verifying => None,
            _ => state.subtitle(row).map(|text| self.tr(&text)),
        };
        let expand = subtitle.is_none()
            && (row.kind == Kind::Value
                || matches!(
                    row.id,
                    Id::MangohudItems | Id::SaveSyncAddress | Id::SaveSyncUser
                ))
            && self.span(
                &state.display_value(row.id, &self.ui.shell.catalog),
                face,
                14.,
            )? > right - full - 66.;
        let label_width = if expand {
            // The items summary is the long value of a short title.
            let least = if row.id == Id::MangohudItems {
                60.
            } else {
                120.
            };
            (self.span(&label, face, 15.)?).clamp(least, full)
        } else {
            full
        };
        let control_x = 30. + label_width + 16.;
        let control = (control_x, y, right - 14. - control_x, height);
        let sub_height = ((height - 4.) / 2.).floor();
        let title_height = if subtitle.is_some() {
            height - sub_height
        } else {
            height
        };
        self.text_face(
            (30., y, label_width, title_height),
            &label,
            (15., ink, Align::Left),
            face,
        )?;
        if let Some(subtitle) = subtitle {
            self.text(
                (30., y + title_height - 2., label_width, sub_height),
                &subtitle,
                (
                    12.,
                    match (warning, selected) {
                        (true, false) => self.theme.warning,
                        _ => {
                            selection(selected, self.theme.muted, self.theme.accent_text_secondary)
                        }
                    },
                    Align::Left,
                ),
            )?;
        }
        self.control(row.id, row.kind, state, selected, control)
    }
    /// "Cover · screen · logo", or "3 of 8" when the names do not fit.
    fn media_summary(&mut self, state: &Settings, width: f32) -> Result<String, String> {
        let chosen = state.media_tokens();
        if chosen.is_empty() {
            return Ok(self.tr("settings.media_none"));
        }
        let names: Vec<String> = chosen
            .iter()
            .map(|token| self.tr(&format!("media.{token}_short")))
            .collect();
        let mut summary = names.join(" · ");
        if let Some(first) = summary.chars().next() {
            summary = first
                .to_uppercase()
                .chain(summary.chars().skip(1))
                .collect();
        }
        Ok(
            if self.ui.measure(&summary, Face::Regular, 12.)? as f32 / self.ui.frame.scale <= width
            {
                summary
            } else {
                self.tr(&format!(
                    "settings.media_count|count={}|total={}",
                    chosen.len(),
                    MEDIA.len()
                ))
            },
        )
    }
    /// Thin usage bar and "35% in use" below the games card row.
    fn card_meter(&mut self, percent: u8, top: f32) -> Result<(), String> {
        let (x, width) = (30., RIGHT - 44.);
        self.capsule((x, top + 5., width, 6.), self.theme.border)?;
        if percent > 0 {
            let fill = (width * f32::from(percent.min(100)) / 100.).max(6.);
            self.capsule((x, top + 5., fill, 6.), self.theme.highlight_bg)?;
        }
        self.text_face(
            (x, top + 14., width, 16.),
            &self.tr(&format!("settings.percent_used|count={percent}")),
            (12., self.theme.muted, Align::Left),
            Face::Mono,
        )
    }
    fn capsule(&mut self, bounds: Bounds, ink: Rgba) -> Result<(), String> {
        let rect = self.rect(bounds);
        self.ui.rounded(rect, rect.height() as f32 / 2., ink, None)
    }
    /// A slider's bar: `ink` up to `value`, over its track. On the selected
    /// row the track is `ink` faint, not the theme's badge: the badge (dark)
    /// and the selected row's ink (dark over the accent) looked the same,
    /// and the value could not be read.
    fn bar(
        &mut self,
        (x, y, w, h): Bounds,
        value: u8,
        ink: Rgba,
        selected: bool,
    ) -> Result<(), String> {
        let track = if selected {
            Rgba {
                a: (u16::from(ink.a) * 30 / 100) as u8,
                ..ink
            }
        } else {
            self.theme.badge
        };
        self.capsule((x, y, w, h), track)?;
        if value > 0 {
            self.capsule(
                (x, y, (w * f32::from(value.min(100)) / 100.).max(1.), h),
                ink,
            )?;
        }
        Ok(())
    }
    fn control(
        &mut self,
        id: Id,
        kind: Kind,
        state: &Settings,
        selected: bool,
        (x, y, w, h): Bounds,
    ) -> Result<(), String> {
        if let Id::Bind(n) = id {
            let waiting = state.capture.as_ref().is_some_and(|c| c.id == id);
            let name = state.bindings()[usize::from(n)].name();
            return self.pads(&[(!waiting).then_some(name)], selected, (x, y, w, h));
        }
        if let Id::Hotkey(n) = id {
            if state.value(Id::HotkeyOn(n)) == "0" {
                let ink = selection(
                    selected,
                    self.theme.dim_text,
                    self.theme.accent_text_secondary,
                );
                return self.text(
                    (x, y, w, h),
                    &self.tr("settings.off"),
                    (14., ink, Align::Right),
                );
            }
            let names = state.hotkey_pads(usize::from(n));
            let names: Vec<Option<&str>> = names.iter().map(|n| Some(n.as_str())).collect();
            return self.pads(&names, selected, (x, y, w, h));
        }
        let busy = state.pending == Some(id);
        // The palette stays while a colour applies: the LEDs are the preview.
        if busy && kind != Kind::Toggle && id != Id::LedsColor {
            return self.busy_dots((x, y, w, h), selected);
        }
        if id == Id::CheevosRetry && state.cheevos.retrying {
            return self.busy_dots((x, y, w, h), selected);
        }
        if matches!(
            id,
            Id::CheevosRetry | Id::CheevosAccount | Id::CheevosWebKey
        ) {
            let glyph = if id == Id::CheevosRetry {
                Glyph::RefreshCw
            } else {
                Glyph::ChevronRight
            };
            return self.ui.icon(
                glyph,
                self.rect((x + w - 16., y + h / 2. - 8., 16., 16.)),
                self.ink(selected),
            );
        }
        if id == Id::CheevosOffline && state.value(Id::CheevosHardcore) == "1" {
            self.capsule(
                (x + w - 40., y + h / 2. - 12., 40., 24.),
                mix(self.theme.background, self.theme.text, 0.09),
            )?;
            return self.capsule((x + w - 38., y + h / 2. - 10., 20., 20.), self.theme.muted);
        }
        if let Some(chosen) = state.savesync_radio(id) {
            return self.savesync_radio(chosen, selected, (x, y, w, h));
        }
        let ink = match state
            .roms_ink(id)
            .or_else(|| state.diag_ink(id))
            .or_else(|| state.savesync_ink(id))
        {
            Some(power) if !selected => {
                if power {
                    self.theme.success
                } else {
                    self.theme.warning
                }
            }
            _ if state.disabled(id) => {
                selection(selected, self.theme.muted, self.theme.accent_text_secondary)
            }
            _ => self.ink(selected),
        };
        match kind {
            Kind::Slider { .. } => {
                let v = id
                    .normalize(state.value(id))
                    .parse::<u8>()
                    .expect("normalized");
                self.bar((x, y + h / 2. - 3., w - 80., 6.), v, ink, selected)?;
                self.text(
                    (x + w - 70., y, 70., h),
                    &format!("{v}%"),
                    (14., ink, Align::Right),
                )?;
            }
            Kind::Value if id == Id::Accent => self.swatches(state, selected, (x, y, w, h))?,
            Kind::Value if id == Id::LedsColor => {
                let chosen = COLORS.iter().position(|c| *c == state.value(id));
                // Greyed out, the dots fade into the row.
                let fade = if state.disabled(id) { 0.65 } else { 0. };
                let behind = selection(selected, self.theme.background, self.theme.highlight_bg);
                let colors: Vec<_> = COLOR_RGB
                    .iter()
                    .map(|c| Some(mix(rgb(*c), behind, fade)))
                    .collect();
                self.dots(
                    &colors,
                    chosen.unwrap_or(usize::MAX),
                    selected,
                    ink,
                    (x, y, w, h),
                )?
            }
            Kind::Check => {
                let (on, used) = match id {
                    Id::MediaKind(n) => {
                        let (token, _, _, used) = MEDIA[usize::from(n)];
                        (state.media_tokens().contains(&token), used)
                    }
                    Id::ModuleRow(_) => (state.value(id) == "1", None),
                    _ => return Ok(()),
                };
                // The page's own surface shows through an empty box.
                let back = selection(selected, self.theme.background, self.theme.highlight_bg);
                self.checkbox((x + w - 18., y + (h - 18.) / 2.), on, selected, back)?;
                if let Some(used) = used {
                    self.text(
                        (x, y, w - 28., h),
                        &self.tr(used),
                        (
                            11.,
                            selection(
                                selected,
                                self.theme.dim_text,
                                self.theme.accent_text_secondary,
                            ),
                            Align::Right,
                        ),
                    )?;
                }
            }
            Kind::Toggle => {
                let on = state.value(id) == "1";
                self.toggle(id, (on, busy), selected, (x, y, w, h))?;
            }
            _ => {
                let v = state.display_value(id, &self.ui.shell.catalog);
                let chevrons = kind == Kind::Value
                    && !Settings::text_input(id)
                    && !state.disabled(id)
                    && !state.fixed(id)
                    && id != Id::ScraperSource;
                let list_only = chevrons && Settings::list_only(id) && state.listable(id, kind);
                // A long list opens on A: its mark ends the row.
                let w = if chevrons && state.listable(id, kind) {
                    let mark = self.rect((x + w - 14., y + (h - 14.) / 2., 14., 14.));
                    self.ui.icon(Glyph::List, mark, ink)?;
                    w - 22.
                } else {
                    w
                };
                // A value taken from the list only: its mark, no arrows.
                let chevrons = chevrons && !list_only;
                if chevrons {
                    // "‹ value ›" hugs the value, as in the mockups.
                    let face = selection(selected, Face::Regular, Face::Semibold);
                    let (lines, size, face) = self.fit((x + 20., y, w - 40., h), &v, 14., face)?;
                    let mut width = 0.;
                    for line in &lines {
                        width = f32::max(width, self.ui.measure(line, face, size)? as f32);
                    }
                    let width = width / self.ui.frame.scale;
                    let left = (x + w - 20. - width - 20.).max(x);
                    if let Some(hex) = crate::appearance::parse_hex(state.value(id))
                        .filter(|_| Settings::is_colour(id))
                    {
                        let dot = (left - 20., y + (h - 14.) / 2., 14., 14.);
                        self.ui.rounded(
                            self.rect(dot),
                            self.ui.px(7.) as f32,
                            crate::appearance::rgb(hex),
                            Some(self.theme.border),
                        )?;
                    }
                    self.ui.icon(
                        Glyph::ChevronLeft,
                        self.rect((left, y + (h - 14.) / 2., 14., 14.)),
                        ink,
                    )?;
                    self.ui.icon(
                        Glyph::ChevronRight,
                        self.rect((x + w - 14., y + (h - 14.) / 2., 14., 14.)),
                        ink,
                    )?;
                }
                let inset = if chevrons { 20. } else { 0. };
                let (ink, face) = if reading(id) {
                    (
                        selection(selected, self.theme.text_secondary, ink),
                        Face::Mono,
                    )
                } else {
                    (ink, selection(selected, Face::Regular, Face::Semibold))
                };
                self.text_face(
                    (x + inset, y, w - 2. * inset, h),
                    &v,
                    (14., ink, Align::Right),
                    face,
                )?;
            }
        }
        Ok(())
    }
    /// A switch at the right of `bounds`; while a change applies, the knob
    /// waits halfway and breathes. Each `id` slides its own knob.
    fn toggle(
        &mut self,
        id: Id,
        (on, busy): (bool, bool),
        selected: bool,
        (x, y, w, h): Bounds,
    ) -> Result<(), String> {
        let target = if busy { 0.5 } else { f32::from(u8::from(on)) };
        let (now, motion) = (self.ui.frame.now, self.ui.motion());
        let knob = self
            .ui
            .switches
            .entry(id)
            .or_insert_with(|| Tween::new(target, motion.travel(SWITCH)));
        knob.retarget(target, now);
        let at = knob.value(now);
        if self.look().inset {
            // A switch of the phone kind: green when on, the knob white.
            let off = mix(self.theme.background, self.theme.text, 0.22);
            self.capsule(
                (x + w - 38., y + h / 2. - 10., 38., 20.),
                mix(off, self.theme.success, at),
            )?;
            let knob = Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: if busy {
                    (255. * motion.busy(self.clock())) as u8
                } else {
                    255
                },
            };
            return self.capsule((x + w - 36. + 18. * at, y + h / 2. - 8., 16., 16.), knob);
        }
        let track = mix(
            self.theme.badge,
            selection(selected, self.theme.highlight_bg, self.theme.highlight_text),
            at,
        );
        self.capsule((x + w - 38., y + h / 2. - 10., 38., 20.), track)?;
        let fill = if busy {
            let alpha = motion.busy(self.clock());
            faded(
                selection(selected, self.theme.text, self.theme.highlight_bg),
                alpha,
            )
        } else {
            selection(selected && on, self.theme.text, self.theme.highlight_bg)
        };
        self.capsule((x + w - 36. + 18. * at, y + h / 2. - 8., 16., 16.), fill)
    }
    /// Where the sidebar ends, in the page's reference pixels.
    fn sidebar_right(&self) -> f32 {
        let bar = self.look().bar;
        (bar.x + bar.w) * 640.
    }
    /// `[settings] layout = "sidebar"`: the pages in a pane at the left, the
    /// focused one's summary at the right; A or → opens it.
    fn sidebar_root(&mut self, state: &Settings) -> Result<(), String> {
        let look = self.look();
        let (x, w) = (look.bar.x * 640., look.bar.w * 640.);
        let (top, bottom) = (14., self.bottom() - 14.);
        self.pane((x, top, w, bottom - top), 24.)?;
        let title = look.bar.title * 480.;
        self.text_face(
            (x + 18., top + 8., w - 36., title + 16.),
            &self.tr("settings.title"),
            (title, self.theme.text, Align::Left),
            Face::Bold,
        )?;
        let first = top + title + 30.;
        let height = look.row * 480.;
        // Every page in sight: a long list draws its rows closer.
        let count = CATEGORIES.len() as f32;
        let pitch = (height + 3.).min((bottom - 8. - first) / count);
        let height = height.min(pitch - 2.);
        for (n, (page, _, glyph)) in CATEGORIES.iter().enumerate() {
            let y = first + n as f32 * pitch;
            let selected = n == state.cursor;
            if selected {
                self.lit_focus((x + 8., y, w - 16., height), 12.)?;
            }
            let ink = self.theme.text;
            let icon = 26_f32.min(height - 6.);
            let icon_x = x + 18.;
            if look.tiles {
                let tile = self.rect((icon_x, y + (height - icon) / 2., icon, icon));
                self.ui
                    .rounded(tile, self.ui.px(7.) as f32, look.tile(n), None)?;
                let white = Rgba {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: 255,
                };
                let inner = icon * 0.62;
                let at = (icon - inner) / 2.;
                let glyph_rect =
                    self.rect((icon_x + at, y + (height - icon) / 2. + at, inner, inner));
                self.ui.icon(*glyph, glyph_rect, white)?;
            } else {
                let glyph_rect = self.rect((icon_x + 4., y + (height - 18.) / 2., 18., 18.));
                self.ui.icon(*glyph, glyph_rect, ink)?;
            }
            let label_x = icon_x + icon + 12.;
            self.text_face(
                (label_x, y, x + w - 14. - label_x, height),
                &self.tr(root_title(*page)),
                (15., ink, Align::Left),
                selection(selected, Face::Regular, Face::Semibold),
            )?;
        }
        // The focused page's summary, its words in a group.
        let (page, detail, _) = CATEGORIES[state.cursor.min(CATEGORIES.len() - 1)];
        let px = x + w + 16.;
        let pw = RIGHT - px;
        let name = self.tr(root_title(page));
        let mut size = 26.;
        while size > 16. && self.span(&name, Face::Bold, size)? > pw - 8. {
            size -= 1.;
        }
        self.text_face(
            (px + 4., 56., pw - 8., 44.),
            &name,
            (size, self.theme.text, Align::Left),
            Face::Bold,
        )?;
        let detail = self.tr(detail);
        let width = self.rect((0., 0., pw - 32., 1.)).width();
        let lines = self.lines(&detail, 15., width)?.len().clamp(1, 8) as f32;
        let height = lines * self.pitch(15., 18.) + 8.;
        self.group((px, 110., pw, height + 24.), &[])?;
        self.note((px + 16., 122., pw - 32., height), &detail, 15.)?;
        self.text(
            (px + 4., 110. + height + 32., pw - 8., 36.),
            &self.tr("settings.instant"),
            (12., self.theme.dim_text, Align::Left),
        )
    }
    fn root(&mut self, state: &Settings) -> Result<(), String> {
        if self.look().sidebar {
            return self.sidebar_root(state);
        }
        // The rows end above the footer: 39 apart while they fit, closer
        // and shorter when they do not (twelve categories in 480 lines).
        let room = self.view_bottom() - 50. - 36.;
        let pitch = (room / (CATEGORIES.len().max(2) - 1) as f32).min(39.);
        let height = 36_f32.min(pitch - 2.);
        for (n, (page, _, glyph)) in CATEGORIES.iter().enumerate() {
            let key = root_title(*page);
            let y = 50. + n as f32 * pitch;
            let selected = n == state.cursor;
            let ink = self.ink(selected);
            self.row_panel((16., y, 358., height), selected)?;
            self.ui.icon(
                *glyph,
                self.rect((28., y + (height - 18.) / 2., 18., 18.)),
                ink,
            )?;
            self.text(
                (58., y, 300., height),
                &self.tr(key),
                (15., ink, Align::Left),
            )?;
        }
        let (page, detail, _) = CATEGORIES[state.cursor.min(CATEGORIES.len() - 1)];
        let key = root_title(page);
        self.panel((386., 66., 230., 240.), false)?;
        self.label((402., 82., 198., 64.), &self.tr(key), 18.)?;
        self.note((402., 146., 198., 112.), &self.tr(detail), 15.)?;
        self.text(
            (402., 268., 198., 36.),
            &self.tr("settings.instant"),
            (12., self.theme.dim_text, Align::Left),
        )
    }
}

/// A root entry's title.
fn root_title(page: Page) -> &'static str {
    page.title()
}

#[cfg(test)]
#[path = "../../tests/support/settings_capture.rs"]
mod capture_tests;
#[cfg(test)]
#[path = "../../tests/support/settings_scroll.rs"]
mod scroll_tests;
/// Pages whose messages arrive as locale keys; anything else (a raw error
/// from a tool) shows as the generic failure.
const TRANSLATED: &[&str] = &[
    "settings.",
    "cheevos.",
    "store.",
    "updates.",
    "modules.",
    "raimport.",
    "roms.",
    "convert.",
    "usb.",
    "diag.",
    "bios.",
    "shortcuts.",
    "pad.",
    "launcher.",
    "compat.",
    "savesync.",
    "controls.",
];
fn translated(message: &str) -> bool {
    TRANSLATED.iter().any(|prefix| message.starts_with(prefix))
}

#[cfg(test)]
mod banner_tests {
    use super::*;
    fn error(text: &str) -> Option<(Option<Id>, String)> {
        Some((None, text.into()))
    }
    #[test]
    fn every_page_s_own_messages_are_translated() {
        for key in [
            "compat.downloaded",
            "compat.download_cancelled",
            "savesync.title",
            "controls.apply_failed",
            "store.cancelled",
        ] {
            assert!(translated(key), "{key}");
        }
        assert!(!translated("Permission denied (os error 13)"));
    }
    #[test]
    fn message_fades_after_four_seconds_and_a_new_one_restarts_the_timer() {
        let (mut banner, t0) = (Banner::default(), Instant::now());
        let first = error("settings.failed");
        // It rises into view.
        assert_eq!(banner.alpha(first.as_ref(), (0, BANNER_TIME), t0), 0.);
        assert_eq!(
            banner.alpha(first.as_ref(), (0, BANNER_TIME), t0 + BANNER_FADE),
            1.
        );
        let late = t0 + Duration::from_millis(3900);
        assert_eq!(banner.alpha(first.as_ref(), (0, BANNER_TIME), late), 1.);
        // A different message replaces it, rising again, and restarts the clock.
        let second = error("settings.wifi_timeout");
        assert_eq!(banner.alpha(second.as_ref(), (1, BANNER_TIME), late), 0.);
        assert_eq!(
            banner.alpha(second.as_ref(), (1, BANNER_TIME), late + BANNER_FADE),
            1.
        );
        let later = late + Duration::from_millis(3900);
        assert_eq!(banner.alpha(second.as_ref(), (1, BANNER_TIME), later), 1.);
        // Past the timer the message fades, then stays gone while the state keeps it.
        let gone = later + Duration::from_millis(300);
        banner.alpha(second.as_ref(), (1, BANNER_TIME), gone);
        let end = gone + BANNER_FADE + Duration::from_millis(10);
        assert_eq!(banner.alpha(second.as_ref(), (1, BANNER_TIME), end), 0.);
        assert!(!banner.busy(end));
        assert_eq!(banner.alpha(second.as_ref(), (1, BANNER_TIME), end), 0.);
    }
    #[test]
    fn an_identical_message_arriving_again_restarts_the_timer() {
        let (mut banner, t0) = (Banner::default(), Instant::now());
        let message = error("settings.failed");
        banner.alpha(message.as_ref(), (1, BANNER_TIME), t0);
        let late = t0 + Duration::from_millis(3900);
        banner.alpha(message.as_ref(), (2, BANNER_TIME), late);
        assert_eq!(
            banner.alpha(message.as_ref(), (2, BANNER_TIME), late + BANNER_FADE),
            1.
        );
        let later = late + Duration::from_millis(3900);
        assert_eq!(banner.alpha(message.as_ref(), (2, BANNER_TIME), later), 1.);
    }
    #[test]
    fn a_confirmation_leaves_after_two_seconds() {
        let (mut banner, t0) = (Banner::default(), Instant::now());
        let note = error("settings.wifi_joined|name=Casa");
        banner.alpha(note.as_ref(), (1, BRIEF_TIME), t0);
        let up = t0 + Duration::from_millis(1900);
        assert_eq!(banner.alpha(note.as_ref(), (1, BRIEF_TIME), up), 1.);
        let past = t0 + BRIEF_TIME;
        banner.alpha(note.as_ref(), (1, BRIEF_TIME), past);
        let end = past + BANNER_FADE + Duration::from_millis(10);
        assert_eq!(banner.alpha(note.as_ref(), (1, BRIEF_TIME), end), 0.);
        assert!(!banner.busy(end));
        // A failure after it keeps the full time.
        let failure = error("settings.wifi_timeout");
        banner.alpha(failure.as_ref(), (2, BANNER_TIME), end);
        let later = end + Duration::from_millis(3900);
        assert_eq!(banner.alpha(failure.as_ref(), (2, BANNER_TIME), later), 1.);
    }
    #[test]
    fn input_dropping_the_message_fades_it_out_early() {
        let (mut banner, t0) = (Banner::default(), Instant::now());
        banner.alpha(error("settings.failed").as_ref(), (0, BANNER_TIME), t0);
        let now = t0 + Duration::from_millis(500);
        banner.alpha(None, (0, BANNER_TIME), now);
        assert!(banner.busy(now));
        let end = now + BANNER_FADE + Duration::from_millis(10);
        assert_eq!(banner.alpha(None, (0, BANNER_TIME), end), 0.);
        assert!(banner.shown.is_none());
    }
}
#[cfg(test)]
mod fit_tests {
    use super::*;

    #[test]
    fn a_word_wider_than_its_box_shrinks_or_changes_font_but_never_splits() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let themes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let default = themes.join("default");
        // A wide theme face: the mono family as the regular one.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("fonts")).unwrap();
        std::fs::copy(
            default.join("fonts/JetBrainsMono-Regular.ttf"),
            dir.path().join("fonts/Wide.ttf"),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("theme.toml"),
            "font = 'fonts/Wide.ttf'\nfont_min = 12",
        )
        .unwrap();
        let theme = Theme::load_over(dir.path(), &Theme::load(&default));
        let (ttf, creator);
        let mut ui = Ui::new(640, 480, true).unwrap();
        ttf = sdl2::ttf::init().unwrap();
        creator = ui.canvas.texture_creator();
        ui.default_theme_dir = Some(default);
        ui.configure(&ttf, &creator, &theme, None).unwrap();
        ui.frame.min = theme.font_min;
        // Narrow letters: wide in the mono face, narrow in the launcher's font.
        let word = "illimitable";
        let wide = ui.measure(word, Face::Regular, 14.).unwrap() as f32;
        let mut view = View {
            ui: &mut ui,
            theme: &theme,
        };
        // Fits a little smaller: one line, the whole word.
        let (lines, size, face) = view
            .fit((0., 0., wide - 4., 20.), word, 14., Face::Regular)
            .unwrap();
        assert_eq!((lines, face), (vec![word.to_owned()], Face::Regular));
        assert!((12. ..14.).contains(&size));
        // Too wide even at the smallest size: the launcher's own font takes it.
        let floor = view.ui.measure(word, Face::Regular, 12.).unwrap() as f32;
        let narrow = view.ui.measure(word, Face::Fallback, 12.).unwrap() as f32;
        assert!(narrow < floor, "the fallback is narrower");
        let (lines, _, face) = view
            .fit(
                (0., 0., (narrow + floor) / 2., 20.),
                word,
                14.,
                Face::Regular,
            )
            .unwrap();
        assert_eq!((lines, face), (vec![word.to_owned()], Face::Fallback));
    }
}
