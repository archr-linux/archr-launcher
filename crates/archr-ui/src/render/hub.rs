//! START hub: a fixed 640×480 composition scaled with the theme's screen height.
use super::{Align, App, DataSource, Face, Glyph, Rect, Rgba, Screen, Theme, Ui};
use crate::shortcuts::{Builtin, Shortcut};
use crate::status::Radio;

/// Bands shorter than this (the Start menu's "control" style has 64) draw
/// the widgets compact: value on the name's row, bar and detail below.
const COMPACT_BAND: f32 = 90.;

/// What waits behind a shortcut: system update packages, store updates.
pub(super) fn pending(app: &App, item: &Shortcut) -> usize {
    match item {
        Shortcut::Builtin(Builtin::Update) => app.updates,
        Shortcut::Builtin(Builtin::Themes) => app.theme_updates,
        Shortcut::Builtin(Builtin::Modules) => app.module_updates,
        _ => 0,
    }
}

/// The update badge of the START shortcut drawn in `shortcut`: a dot at its
/// top right, cut out of the circle by a ring of the background. One look
/// for the system, the theme store and the module store; the caption under
/// the focused one says how many. `None` with nothing waiting.
pub(super) fn badge(app: &App, item: &Shortcut, shortcut: Rect, scale: f32) -> Option<Rect> {
    let px = |n: f32| (n * scale).round() as i32;
    let dot = px(12.);
    let right = shortcut.x() + shortcut.width() as i32;
    (pending(app, item) > 0).then(|| {
        Rect::new(
            right - dot + px(1.),
            shortcut.y() - px(1.),
            dot as u32,
            dot as u32,
        )
    })
}

/// The caption of a radio's switch, and the address to follow it in mono:
/// Wi-Fi names the network joined, Bluetooth says whether a device is
/// linked. `None` for any other shortcut.
pub(super) fn radio_caption(
    catalog: &crate::i18n::I18n,
    item: Builtin,
    (wifi, bluetooth): (Radio, Radio),
    network: Option<&(String, String)>,
) -> Option<(String, String)> {
    let key = match (item, wifi, bluetooth) {
        (Builtin::Wifi, Radio::Connected, _) => match network {
            Some((ssid, ip)) if !ssid.is_empty() => {
                let joined = catalog.format("start.wifi_joined", &[("ssid", ssid)]);
                return Some(match ip.as_str() {
                    "" => (joined, String::new()),
                    ip => (format!("{joined} · "), ip.to_owned()),
                });
            }
            _ => "start.wifi_on",
        },
        (Builtin::Wifi, Radio::On, _) => "start.wifi_on",
        (Builtin::Wifi, Radio::Off, _) => "start.wifi_off",
        (Builtin::Bluetooth, _, Radio::Connected) => "start.bluetooth_connected",
        (Builtin::Bluetooth, _, Radio::On) => "start.bluetooth_on",
        (Builtin::Bluetooth, _, Radio::Off) => "start.bluetooth_off",
        _ => return None,
    };
    Some((catalog.text(key), String::new()))
}

pub(super) const TILES: [(&str, Glyph); 3] = [
    ("collections.recent", Glyph::Recent),
    ("start.games", Glyph::Games),
    ("start.tools", Glyph::Tools),
];

/// Where the Start menu puts things, on the 640×480 reference. The theme's
/// `start_widgets` band is not trusted: it is kept under room for the tiles
/// and over room for the shortcuts and their label above the footer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    tile_top: f32,
    tile_h: f32,
    tile_w: f32,
    gap: f32,
    /// Top of the shortcuts row; its label sits 55 px lower.
    row_y: f32,
    /// x, y, w, h of the widgets band.
    band: (f32, f32, f32, f32),
}
impl Layout {
    /// The footer starts here; the shortcut row and its label need 77 px.
    const FOOTER: f32 = 432.;
    const TILE_TOP: f32 = 90.;
    const TILE_MIN: f32 = 72.;
    const BAND_MIN: f32 = 40.;
    fn new(band: crate::theme::Rect01, widgets: bool) -> Self {
        let lowest_row = Self::FOOTER - 77.;
        let x = (band.x * 640.).clamp(0., 639.);
        let w = (band.w * 640.).clamp(1., 640. - x);
        let top_min = Self::TILE_TOP + Self::TILE_MIN + 16.;
        let bottom_max = lowest_row - 18.;
        let y = (band.y * 480.).clamp(top_min, bottom_max - Self::BAND_MIN);
        let h = (band.h * 480.).clamp(Self::BAND_MIN, bottom_max - y);
        if !widgets {
            return Self {
                tile_top: 104.,
                tile_h: 148.,
                tile_w: 148.,
                gap: 22.,
                row_y: 278.,
                band: (x, y, w, h),
            };
        }
        let tile_h = (y - 16. - Self::TILE_TOP).clamp(Self::TILE_MIN, 148.);
        Self {
            tile_top: Self::TILE_TOP,
            tile_h,
            tile_w: (tile_h + 24.).min(148.),
            gap: 18.,
            row_y: y + h + 18.,
            band: (x, y, w, h),
        }
    }
}

impl Ui<'_, '_> {
    pub(super) fn hub(
        &mut self,
        app: &App,
        data: &dyn DataSource,
        theme: &Theme,
    ) -> Result<(), String> {
        let Screen::StartHub {
            row,
            tile,
            shortcut,
        } = app.screen
        else {
            return Ok(());
        };
        if theme.screens.start.control {
            return self.hub_control(app, data, theme, (row, tile, shortcut));
        }
        // The title, the shortcut's name and the hints lie over the
        // background: they take the theme's outline. Tiles have their own.
        self.look.outlining = true;
        let drawn = self.hub_page(app, data, theme, (row, tile, shortcut));
        self.look.outlining = false;
        drawn
    }
    fn hub_page(
        &mut self,
        app: &App,
        data: &dyn DataSource,
        theme: &Theme,
        (row, tile, shortcut): (usize, usize, usize),
    ) -> Result<(), String> {
        let width = self.frame.width;
        // Unlike `Ui::px`, offsets may be negative, so no lower clamp.
        let scale = self.frame.scale;
        let px = |n: f32| (n * scale).round() as i32;
        let center = width as i32 / 2;
        // A view that titles screens already says "Start" in the header.
        let title = if self.view(theme).systems.brand {
            self.shell.catalog.text("start.title")
        } else {
            String::new()
        };
        self.label_aligned(
            &title,
            (Face::Semibold, 17., theme.text),
            Rect::new(0, px(57.), width, px(28.) as u32),
            Align::Center,
        )?;

        // With module widgets the tiles shrink above their band
        // (`start_widgets`) and the shortcuts go under it.
        let widgets = app.modules.widgets();
        // Until the next press the state still names a widget row that is
        // gone: the tiles show the focus, as the press will put it there.
        let row = if row == 2 && widgets.is_empty() {
            0
        } else {
            row
        };
        let layout = Layout::new(theme.start_widgets, !widgets.is_empty());
        let (tile_top, tile_h, tile_w, gap, row_y) = (
            layout.tile_top,
            layout.tile_h,
            layout.tile_w,
            layout.gap,
            layout.row_y,
        );
        let f = tile_h / 148.;
        let step_x = tile_w + gap;
        let modules = app.modules.tiles();
        let count = TILES.len() + modules.len();
        let labels: Vec<String> = (0..count)
            .map(|i| match i.checked_sub(TILES.len()) {
                Some(n) => modules[n].1.label.clone(),
                None => self.shell.catalog.text(TILES[i].0),
            })
            .collect();
        // Tile labels may go 2 px under the theme's smallest text, so a
        // long word ("Ferramentas") keeps the theme's font; the frame is
        // rebuilt each draw, so the next screen has the usual minimum.
        let minimum = self.frame.min;
        self.frame.min = (minimum - 2.).max(8.);
        let (label_face, label_size) =
            self.tile_labels(&labels, (px(tile_w) - px(8.)).max(1) as u32)?;
        // More tiles than the screen holds: the row slides to keep the focus in.
        let half = tile_w / 2.;
        let span = count as f32 * step_x - gap;
        let first = if span <= 600. {
            320. - span / 2. + half
        } else {
            (320. - tile as f32 * step_x)
                .clamp(640. - 20. - half - (count - 1) as f32 * step_x, 20. + half)
        };
        for index in 0..count {
            let (key, glyph) = TILES.get(index).copied().unwrap_or(("", Glyph::Puzzle));
            let module = index.checked_sub(TILES.len()).map(|n| modules[n]);
            let enabled = app.hub_tile_enabled(data, index);
            let focus = row == 0 && tile == index;
            let grow = if focus { 6. } else { 0. };
            let (side, high) = (px(tile_w + grow), px(tile_h + grow));
            let x = px(first + index as f32 * step_x) - side / 2 + center - px(320.);
            let y = px(tile_top) - (high - px(tile_h)) / 2;
            let tile_rect = Rect::new(x, y, side as u32, high as u32);
            if focus {
                // Two translucent shells make an inexpensive, soft blue halo.
                for (spread, alpha) in [(9., 14), (5., 25)] {
                    self.rounded(
                        Rect::new(
                            x - px(spread),
                            y - px(spread),
                            (side + px(spread * 2.)) as u32,
                            (high + px(spread * 2.)) as u32,
                        ),
                        px(18. + spread) as f32,
                        Rgba {
                            a: alpha,
                            ..theme.highlight_bg
                        },
                        None,
                    )?;
                }
            }
            self.rounded(
                tile_rect,
                px(18.) as f32,
                if focus {
                    theme.highlight_bg
                } else {
                    theme.surface
                },
                if focus { None } else { Some(theme.border) },
            )?;
            let ink = if focus {
                theme.highlight_text
            } else if enabled {
                theme.text_secondary
            } else {
                theme.dim_text
            };
            let size = px(48. * f);
            let icon = Rect::new(
                x + (side - size) / 2,
                y + px(29. * f),
                size as u32,
                size as u32,
            );
            let (label, value) = match module {
                Some((n, entry)) => {
                    let id = &app.modules.modules[n].id;
                    self.module_icon((entry.icon.as_deref(), ""), icon, ink)?;
                    let value = app.modules.value(id, &format!("tile:{}", entry.id));
                    (entry.label.clone(), value.map(str::to_owned))
                }
                None => {
                    self.icon(glyph, icon, ink)?;
                    (self.shell.catalog.text(key), None)
                }
            };
            // Tile text sits on the tile, not the background: no outline.
            self.look.outlining = false;
            if let Some(value) = value {
                // The live value sits under a raised title.
                self.fitted(
                    &value,
                    (Face::Regular, 13., ink),
                    Rect::new(
                        x + px(5.),
                        y + px(118. * f),
                        (side - px(10.)) as u32,
                        px(20.) as u32,
                    ),
                    Align::Center,
                )?;
            }
            let raise = if module.is_some_and(|(n, e)| {
                app.modules
                    .value(&app.modules.modules[n].id, &format!("tile:{}", e.id))
                    .is_some()
            }) {
                px(8. * f)
            } else {
                0
            };
            // Every tile label shares one size and face, the largest that
            // fits them all; words are never split.
            let room = (side - px(8.)).max(1) as u32;
            let lines = if self.measure(&label, label_face, label_size)? > room {
                self.wrap(&label, label_face, label_size, room)?
            } else {
                vec![label]
            };
            let step = (f32::from(self.frame.font_size(label_size)) * 1.2).round() as i32;
            let top = y + px(114. * f) - raise - step * lines.len() as i32 / 2;
            for (n, line) in lines.iter().enumerate() {
                self.label_aligned(
                    line,
                    (label_face, label_size, ink),
                    Rect::new(x + px(4.), top + step * n as i32, room, step.max(1) as u32),
                    Align::Center,
                )?;
            }
            self.look.outlining = true;
        }

        self.frame.min = minimum;
        self.hub_widgets(app, theme, row, &widgets, None)?;
        let side = px(46.);
        let gap = px(12.);
        let shortcuts = app.hub_shortcuts();
        let count = shortcuts.len() as i32;
        let start = center - (side * count + gap * (count - 1).max(0)) / 2;
        let wifi_on = self.wifi_enabled();
        let wifi = Shortcut::Builtin(Builtin::Wifi);
        let bluetooth = Shortcut::Builtin(Builtin::Bluetooth);
        let bluetooth_on = self.bluetooth_enabled();
        for (index, item) in shortcuts.iter().enumerate() {
            let focus = row == 1 && shortcut == index;
            let active = (*item == wifi && wifi_on) || (*item == bluetooth && bluetooth_on);
            let x = start + index as i32 * (side + gap);
            let rect = Rect::new(x, px(row_y), side as u32, side as u32);
            let (fill, edge, ink) = if focus {
                (theme.highlight_bg, theme.highlight_bg, theme.highlight_text)
            } else if active {
                (theme.surface, theme.highlight_bg, theme.highlight_bg)
            } else {
                (theme.surface, theme.border, theme.text_secondary)
            };
            self.rounded(rect, side as f32 / 2., fill, Some(edge))?;
            let icon = Rect::new(x + px(11.), px(row_y + 11.), px(24.) as u32, px(24.) as u32);
            match item {
                Shortcut::Module(_, entry) => {
                    self.module_icon((entry.icon.as_deref(), ""), icon, ink)?
                }
                _ if *item == wifi && !wifi_on => self.icon(Glyph::WifiOff, icon, ink)?,
                Shortcut::Builtin(builtin) => self.icon(builtin.glyph(), icon, ink)?,
            }
            let Some(badge) = badge(app, item, rect, scale) else {
                continue;
            };
            let ring = px(2.);
            self.rounded(
                Rect::new(
                    badge.x() - ring,
                    badge.y() - ring,
                    badge.width() + ring as u32 * 2,
                    badge.height() + ring as u32 * 2,
                ),
                (badge.height() as i32 / 2 + ring) as f32,
                theme.background,
                None,
            )?;
            self.rounded(badge, (badge.height() / 2) as f32, theme.highlight_bg, None)?;
        }
        if row == 2 {
            if let Some((_, entry)) =
                widgets.get(app.hub_widget.min(widgets.len().saturating_sub(1)))
            {
                self.fitted(
                    &entry.label,
                    (Face::Regular, 14., theme.text_secondary),
                    Rect::new(
                        px(12.),
                        px(row_y + 55.),
                        width.saturating_sub(px(24.) as u32),
                        px(22.) as u32,
                    ),
                    Align::Center,
                )?;
            }
        }
        if let Some(item) = shortcuts.get(shortcut).filter(|_| row == 1) {
            let count = pending(app, item);
            let radios = self
                .shell
                .status
                .as_ref()
                .map(|s| ((s.wifi, s.bluetooth), s.network.clone()));
            let caption = match (item, radios) {
                (Shortcut::Builtin(builtin), Some((radios, network))) => {
                    radio_caption(&self.shell.catalog, *builtin, radios, network.as_ref())
                }
                _ => None,
            };
            let (label, address) = caption.unwrap_or_default();
            let label = match *item {
                _ if !label.is_empty() => label,
                Shortcut::Module(n, entry) => {
                    let value = app.modules.value(
                        &app.modules.modules[n].id,
                        &format!("shortcut:{}", entry.id),
                    );
                    match value {
                        Some(value) => format!("{} · {value}", entry.label),
                        None => entry.label.clone(),
                    }
                }
                Shortcut::Builtin(Builtin::Eject) => {
                    let (name, detail) = app.eject_caption();
                    let value =
                        |text: &str| crate::settings::information::value(&self.shell.catalog, text);
                    match detail.as_str() {
                        "" => value(&name),
                        detail => format!("{} · {}", value(&name), value(detail)),
                    }
                }
                Shortcut::Builtin(Builtin::Update) if count > 0 => self.shell.catalog.plural(
                    "start.update_ready",
                    count as f64,
                    &[("count", &count.to_string())],
                ),
                Shortcut::Builtin(builtin) if count > 0 => self.shell.catalog.plural(
                    "start.store_updates",
                    count as f64,
                    &[
                        ("name", &self.shell.catalog.text(builtin.label())),
                        ("count", &count.to_string()),
                    ],
                ),
                Shortcut::Builtin(builtin) => self.shell.catalog.text(builtin.label()),
            };
            let line = Rect::new(
                px(12.),
                px(row_y + 55.),
                width.saturating_sub(px(24.) as u32),
                px(22.) as u32,
            );
            let style = (Face::Regular, 14., theme.text_secondary);
            // The address in mono after the words, centred together, when
            // both fit at full size; otherwise one line like the others.
            let (words, mono) = (
                self.measure(&label, Face::Regular, 14.)?,
                self.measure(&address, Face::Mono, 14.)?,
            );
            if address.is_empty() || words + mono > line.width() {
                self.fitted(&format!("{label}{address}"), style, line, Align::Center)?;
            } else {
                let left = center - (words + mono) as i32 / 2;
                let at = |x, w| Rect::new(x, line.y(), w, line.height());
                self.label(&label, style, at(left, words))?;
                self.label(
                    &address,
                    (Face::Mono, 14., theme.text_secondary),
                    at(left + words as i32, mono),
                )?;
            }
        }
        Ok(())
    }
    /// The Start menu's footer, at the bottom of the screen wherever the
    /// composition sits.
    pub(super) fn hub_footer(&mut self, app: &App, theme: &Theme) -> Result<(), String> {
        let (width, height) = (self.frame.width, self.frame.height);
        let footer_y = height as i32 - self.px(48.);
        self.look.outlining = true;
        if !theme.screens.start.control {
            self.divider(0, footer_y, width, theme.border)?;
        }
        // On Eject, A ejects (m24f); "Eject which?" answers with it too.
        let on_eject = matches!(app.screen, Screen::StartHub { row: 1, shortcut, .. }
            if app.hub_shortcuts().get(shortcut) == Some(&Shortcut::Builtin(Builtin::Eject)));
        let hints: &[(char, &str)] = match (app.eject_pick.is_some(), on_eject) {
            (true, _) => &[('A', "settings.eject"), ('B', "hint.cancel")],
            (false, true) => &[('A', "settings.eject"), ('B', "hint.back")],
            _ => &[('A', "hint.open"), ('B', "hint.back")],
        };
        let drawn = if app.eject_pick.is_some() && theme.screens.settings.themed() {
            // Over the question, the hints in the theme's capsule, as on
            // the Settings questions.
            self.placed_hints(hints, theme, (width, footer_y, self.px(48.) as u32))
        } else {
            self.hints(hints, theme, width, footer_y, self.px(48.) as u32)
        };
        self.look.outlining = false;
        drawn.map(drop)
    }
    /// Module widgets (Start-widget): side by side in `start_widgets`; the
    /// module's icon and name, its value large with the detail beside it,
    /// and a bar when it sent one. A band shorter than `COMPACT_BAND` gets
    /// the compact layout instead.
    pub(super) fn hub_widgets(
        &mut self,
        app: &App,
        theme: &Theme,
        row: usize,
        widgets: &[(usize, &crate::modules::Entry)],
        band: Option<(f32, f32, f32, f32)>,
    ) -> Result<(), String> {
        if widgets.is_empty() {
            return Ok(());
        }
        let scale = self.frame.scale;
        let px = |n: f32| (n * scale).round() as i32;
        let width = self.frame.width;
        let offset = width as i32 / 2 - px(320.);
        let (bx, by, bw, bh) = band.unwrap_or(Layout::new(theme.start_widgets, true).band);
        let gap = 16.;
        let each = ((bw - gap * (widgets.len() as f32 - 1.)) / widgets.len() as f32).max(1.);
        let focused = app.hub_widget.min(widgets.len() - 1);
        // Text on the widget, not the background: no outline.
        let outlining = std::mem::replace(&mut self.look.outlining, false);
        for (n, (module, entry)) in widgets.iter().enumerate() {
            let id = &app.modules.modules[*module].id;
            let target = format!("widget:{}", entry.id);
            let x = bx + n as f32 * (each + gap);
            let rect = Rect::new(px(x) + offset, px(by), px(each) as u32, px(bh) as u32);
            let focus = row == 2 && n == focused;
            self.rounded(
                rect,
                px(16.) as f32,
                theme.surface,
                Some(if focus {
                    theme.highlight_bg
                } else {
                    theme.border
                }),
            )?;
            if focus {
                // A second ring: the focus border is 2 px.
                let inner = Rect::new(
                    rect.x() + 1,
                    rect.y() + 1,
                    rect.width().saturating_sub(2),
                    rect.height().saturating_sub(2),
                );
                self.rounded(
                    inner,
                    px(15.) as f32,
                    theme.surface,
                    Some(theme.highlight_bg),
                )?;
            }
            let left = px(x + 18.) + offset;
            let inner_w = px(each - 36.).max(1) as u32;
            let value = app
                .modules
                .value(id, &target)
                .unwrap_or_default()
                .to_owned();
            let detail = app
                .modules
                .detail(id, &target)
                .unwrap_or_default()
                .to_owned();
            let progress = app.modules.progress(id, &target);
            if bh < COMPACT_BAND {
                // A short band (the Start menu's "control" style): the
                // value on the name's row, the bar under it, the detail
                // under the bar.
                let value_w = if value.is_empty() {
                    0
                } else {
                    self.measure(&value, Face::Mono, 18.)?.min(inner_w / 2) + 2
                };
                let icon = Rect::new(left, px(by + 10.), px(16.) as u32, px(16.) as u32);
                self.module_icon((entry.icon.as_deref(), ""), icon, theme.muted)?;
                let name_w =
                    inner_w
                        .saturating_sub(px(24.) as u32)
                        .saturating_sub(if value_w > 0 {
                            value_w + px(8.) as u32
                        } else {
                            0
                        });
                self.fitted(
                    &entry.label,
                    (Face::Regular, 13., theme.muted),
                    Rect::new(left + px(24.), px(by + 8.), name_w.max(1), px(20.) as u32),
                    Align::Left,
                )?;
                if value_w > 0 {
                    let at = left + inner_w as i32 - value_w as i32;
                    self.fitted(
                        &value,
                        (Face::Mono, 18., theme.text),
                        Rect::new(at, px(by + 6.), value_w, px(24.) as u32),
                        Align::Right,
                    )?;
                }
                let mut below = by + 32.;
                if let Some(progress) = progress {
                    self.widget_bar(left, px(below), inner_w, progress, theme)?;
                    below += 10.;
                }
                if !detail.is_empty() {
                    let h = (by + bh - 4. - below).max(12.);
                    self.fitted(
                        &detail,
                        (Face::Regular, 12., theme.text_secondary),
                        Rect::new(left, px(below), inner_w, px(h) as u32),
                        Align::Left,
                    )?;
                }
                continue;
            }
            let icon = Rect::new(left, px(by + 14.), px(16.) as u32, px(16.) as u32);
            self.module_icon((entry.icon.as_deref(), ""), icon, theme.muted)?;
            self.fitted(
                &entry.label,
                (Face::Regular, 13., theme.muted),
                Rect::new(
                    left + px(24.),
                    px(by + 12.),
                    inner_w.saturating_sub(px(24.) as u32),
                    px(20.) as u32,
                ),
                Align::Left,
            )?;
            // The value keeps at most two thirds when a detail follows it.
            let cap = if detail.is_empty() {
                inner_w
            } else {
                inner_w * 2 / 3
            };
            let value_w = self.measure(&value, Face::Mono, 30.)?.min(cap);
            self.fitted(
                &value,
                (Face::Mono, 30., theme.text),
                Rect::new(left, px(by + 36.), value_w + 2, px(40.) as u32),
                Align::Left,
            )?;
            if !detail.is_empty() {
                let at = left + value_w as i32 + px(12.);
                let room = (left + inner_w as i32 - at).max(1) as u32;
                self.fitted(
                    &detail,
                    (Face::Regular, 12., theme.text_secondary),
                    Rect::new(at, px(by + 40.), room, px(34.) as u32),
                    Align::Left,
                )?;
            }
            if let Some(progress) = progress {
                self.widget_bar(left, px(by + bh - 26.), inner_w, progress, theme)?;
            }
        }
        self.look.outlining = outlining;
        Ok(())
    }
    /// A widget's progress bar, 6 px tall, `progress` percent filled.
    fn widget_bar(
        &mut self,
        left: i32,
        y: i32,
        width: u32,
        progress: u8,
        theme: &Theme,
    ) -> Result<(), String> {
        let scale = self.frame.scale;
        let px = |n: f32| (n * scale).round() as i32;
        let bar = Rect::new(left, y, width, px(6.) as u32);
        self.rounded(bar, px(3.) as f32, theme.badge, None)?;
        let filled = width * u32::from(progress) / 100;
        if filled > 0 {
            let fill = Rect::new(left, bar.y(), filled, bar.height());
            self.rounded(fill, px(3.) as f32, theme.success, None)?;
        }
        Ok(())
    }
    /// A module's text in `rect`: as large as fits up to `start`, down to
    /// the theme's smallest; still too wide, wrapped at that size. Never cut
    /// with an ellipsis.
    pub(super) fn fitted(
        &mut self,
        text: &str,
        (face, start, color): (Face, f32, Rgba),
        rect: Rect,
        align: Align,
    ) -> Result<(), String> {
        let floor = self.frame.min_size().min(start);
        let width = rect.width().max(1);
        if let Some(size) = self.shrink(text, face, start, floor, width)? {
            return self.label_aligned(text, (face, size, color), rect, align);
        }
        let lines = self.wrap(text, face, floor, width)?;
        let step = (f32::from(self.frame.font_size(floor)) * 1.2).round() as i32;
        let top = rect.y() + (rect.height() as i32 - step * lines.len() as i32) / 2;
        for (n, line) in lines.iter().enumerate() {
            let at = Rect::new(rect.x(), top + step * n as i32, width, step.max(1) as u32);
            self.label_aligned(line, (face, floor, color), at, align)?;
        }
        Ok(())
    }
    /// The face and size every tile label is drawn with: the theme's
    /// semibold, else its regular, else the launcher's font, each from 16 px
    /// down to the theme's smallest, as large as fits every word of every
    /// label in `room`.
    fn tile_labels(&mut self, labels: &[String], room: u32) -> Result<(Face, f32), String> {
        let floor = self.frame.min_size();
        for face in [Face::Semibold, Face::Regular, Face::Fallback] {
            let mut size = 16f32;
            loop {
                let mut fits = true;
                for word in labels.iter().flat_map(|l| l.split_whitespace()) {
                    fits &= self.measure(word, face, size)? <= room;
                }
                if fits {
                    return Ok((face, size));
                }
                if size <= floor {
                    break;
                }
                size = (size - 1.).max(floor);
            }
        }
        Ok((Face::Fallback, floor))
    }
}

#[cfg(test)]
mod tests {
    use super::{badge, radio_caption, Builtin, Layout, Radio, Rect, Shortcut};
    use crate::theme::Rect01;

    #[test]
    fn the_system_and_both_stores_share_one_badge() {
        let mut app = crate::state::App::new(1);
        let shortcut = Rect::new(100, 340, 46, 46);
        let items = [Builtin::Update, Builtin::Themes, Builtin::Modules].map(Shortcut::Builtin);
        for item in &items {
            assert_eq!(badge(&app, item, shortcut, 1.), None, "nothing waits");
        }
        // One waiting or a dozen: the same dot, never a number's width.
        for (updates, themes, modules) in [(1, 1, 1), (3, 1, 12)] {
            (app.updates, app.theme_updates, app.module_updates) = (updates, themes, modules);
            for scale in [1., 1.5, 0.6667] {
                let drawn = items
                    .each_ref()
                    .map(|item| badge(&app, item, shortcut, scale));
                assert!(drawn[0].is_some());
                assert!(drawn.iter().all(|b| *b == drawn[0]), "{drawn:?}");
            }
        }
        assert_eq!(
            badge(&app, &items[2], shortcut, 1.),
            Some(Rect::new(135, 339, 12, 12))
        );
        // Shortcuts with nothing to update never get one.
        let settings = Shortcut::Builtin(Builtin::Settings);
        assert_eq!(badge(&app, &settings, shortcut, 1.), None);
    }

    #[test]
    fn radio_captions_name_the_network_and_its_address_only_while_joined() {
        let catalog =
            crate::i18n::I18n::load(std::path::Path::new("/nonexistent"), Some("pt_BR"), None);
        let caption = |item, radios, network: Option<(&str, &str)>| {
            let network = network.map(|(a, b)| (a.to_owned(), b.to_owned()));
            radio_caption(&catalog, item, radios, network.as_ref())
        };
        let text = |words: &str, ip: &str| Some((words.to_owned(), ip.to_owned()));
        let joined = Some(("Casa", "192.168.0.42"));
        assert_eq!(
            caption(Builtin::Wifi, (Radio::Connected, Radio::Off), joined),
            text("Wi-Fi · Casa · ", "192.168.0.42")
        );
        // No address yet (DHCP), or no network name: no dangling separator.
        assert_eq!(
            caption(
                Builtin::Wifi,
                (Radio::Connected, Radio::Off),
                Some(("Casa", ""))
            ),
            text("Wi-Fi · Casa", "")
        );
        assert_eq!(
            caption(
                Builtin::Wifi,
                (Radio::Connected, Radio::Off),
                Some(("", "10.0.0.2"))
            ),
            text("Wi-Fi · ligado", "")
        );
        // Not joined: on or off, whatever network was last known.
        assert_eq!(
            caption(Builtin::Wifi, (Radio::On, Radio::Off), joined),
            text("Wi-Fi · ligado", "")
        );
        assert_eq!(
            caption(Builtin::Wifi, (Radio::Off, Radio::Connected), None),
            text("Wi-Fi · desligado", "")
        );
        for (bluetooth, words) in [
            (Radio::Off, "Bluetooth · desligado"),
            (Radio::On, "Bluetooth · ligado"),
            (Radio::Connected, "Bluetooth · dispositivo conectado"),
        ] {
            assert_eq!(
                caption(Builtin::Bluetooth, (Radio::Connected, bluetooth), joined),
                text(words, "")
            );
        }
        assert_eq!(
            caption(Builtin::Settings, (Radio::Connected, Radio::On), joined),
            None
        );
    }

    #[test]
    fn any_widget_band_keeps_tiles_and_shortcuts_on_screen() {
        let bands = [
            (0.153125, 0.454_166_7, 0.69375, 0.216_666_7),
            (0., 0., 1., 1.),
            (0., 0.95, 1., 0.05),
            (0.999, 0.2, 0.001, 0.0),
            (0.5, 0.5, 0.0, 0.0),
            (0., 0., 0., 0.),
        ];
        for (x, y, w, h) in bands {
            let layout = Layout::new(Rect01 { x, y, w, h }, true);
            let (bx, by, bw, bh) = layout.band;
            assert!(bx >= 0. && bw >= 1. && bx + bw <= 640., "{layout:?}");
            assert!(bh >= Layout::BAND_MIN, "{layout:?}");
            assert!(
                layout.tile_top + layout.tile_h + 16. <= by,
                "tiles over the band: {layout:?}"
            );
            assert!(
                layout.row_y >= by + bh,
                "shortcuts over the band: {layout:?}"
            );
            assert!(
                layout.row_y + 77. <= Layout::FOOTER,
                "shortcuts off the screen: {layout:?}"
            );
        }
        // The default theme's band is used as it is.
        let default = Layout::new(
            Rect01 {
                x: 0.153125,
                y: 0.454_166_7,
                w: 0.69375,
                h: 0.216_666_7,
            },
            true,
        );
        assert_eq!(default.tile_h.round(), 112.);
        assert_eq!(default.row_y.round(), 340.);
    }
}
