//! Achievements page (Config-ra): options on the left, the account card on
//! the right. Layout is fixed like every settings page.
use super::*;

/// Left edge and width of the account card; the rows stop 16 px before it.
const CARD: (f32, f32) = (390., 230.);
pub(super) const ROWS_RIGHT: f32 = CARD.0 - 16.;

impl View<'_, '_, '_> {
    pub(super) fn cheevos_panel(&mut self, state: &Settings) -> Result<(), String> {
        let cheevos = &state.cheevos;
        let (x, w) = CARD;
        let theme = self.theme;
        self.ui.rounded(
            self.rect((x, VIEW_TOP, w, 374.)),
            self.ui.px(12.) as f32,
            theme.surface,
            Some(theme.border),
        )?;
        let (left, inner) = (x + 14., w - 28.);
        let top = VIEW_TOP + 14.;
        // Avatar: the user's initial, or the trophy while signed out.
        let avatar = self.rect((left, top, 44., 44.));
        self.ui
            .rounded(avatar, self.ui.px(22.) as f32, theme.badge, None)?;
        let initial = cheevos
            .user
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string());
        match &initial {
            Some(initial) => self.text_face(
                (left, top, 44., 44.),
                initial,
                (18., theme.highlight_bg, Align::Center),
                Face::Semibold,
            )?,
            None => self.ui.icon(
                Glyph::Trophy,
                self.rect((left + 12., top + 12., 20., 20.)),
                theme.highlight_bg,
            )?,
        }
        let name_x = left + 56.;
        let (name, detail) = if cheevos.verifying {
            (self.tr("settings.verifying"), String::new())
        } else if cheevos.user.is_empty() {
            (self.tr("settings.not_signed_in"), String::new())
        } else {
            let since = cheevos
                .profile
                .as_ref()
                .filter(|p| !p.since.is_empty())
                .map(|p| self.tr(&format!("settings.cheevos_since|year={}", p.since)))
                .unwrap_or_default();
            (cheevos.user.clone(), since)
        };
        let name_h = if detail.is_empty() { 44. } else { 26. };
        self.text_face(
            (name_x, top, left + inner - name_x, name_h),
            &name,
            (16., theme.text, Align::Left),
            Face::Semibold,
        )?;
        if !detail.is_empty() {
            self.note(
                (name_x, top + 24., left + inner - name_x, 18.),
                &detail,
                12.,
            )?;
        }
        let mut y = top + 44. + 10.;
        if cheevos.user.is_empty() {
            return self.paragraph((left, y, inner), &self.tr("settings.cheevos_card_note"));
        }
        // Points, hardcore and softcore, in two tiles.
        let profile = cheevos.profile.as_ref();
        let tile = (inner - 8.) / 2.;
        for (n, (value, label)) in [
            (profile.map(|p| p.points), "settings.cheevos_points"),
            (profile.map(|p| p.softcore), "settings.cheevos_softcore"),
        ]
        .into_iter()
        .enumerate()
        {
            let tx = left + n as f32 * (tile + 8.);
            self.ui.rounded(
                self.rect((tx, y, tile, 52.)),
                self.ui.px(8.) as f32,
                theme.background,
                None,
            )?;
            let value = value.map_or_else(
                || "—".to_owned(),
                |v| {
                    let mut digits = v.to_string();
                    let group = match self.ui.shell.catalog.language() {
                        "pt_BR" | "es" | "de" => ".",
                        "ru" => "\u{a0}",
                        _ => ",",
                    };
                    for i in (1..digits.len()).rev().skip(2).step_by(3) {
                        digits.insert_str(i, group);
                    }
                    digits
                },
            );
            self.text_face(
                (tx + 8., y + 7., tile - 16., 22.),
                &value,
                (16., theme.text, Align::Center),
                Face::Semibold,
            )?;
            self.text(
                (tx + 8., y + 29., tile - 16., 16.),
                &self.tr(label),
                (12., theme.muted, Align::Center),
            )?;
        }
        let queue = &cheevos.offline;
        let enabled = state.offline_active();
        let suspended = !enabled && state.value(Id::CheevosOffline) == "1";
        let game = if queue.game.is_empty() {
            profile.map_or("", |p| p.last_game.as_str())
        } else {
            &queue.game
        };
        y += 66.;
        self.capsule((left, y, inner, 1.), theme.border)?;
        self.note(
            (left, y + 10., inner, 18.),
            &self.tr("settings.ra_last_game"),
            12.,
        )?;
        let title = if game.is_empty() { "—" } else { game };
        let max_width = self.rect((0., 0., inner, 1.)).width();
        let title = if self.ui.measure(title, Face::Semibold, 15.)? > max_width {
            self.ellipsized(title, 15., Face::Semibold, max_width)?
        } else {
            title.to_owned()
        };
        self.text_face(
            (left, y + 29., inner, 22.),
            &title,
            (15., theme.text, Align::Left),
            Face::Semibold,
        )?;
        if enabled || suspended || queue.pending > 0 {
            let (key, color) = if !enabled {
                ("settings.ra_suspended", theme.warning)
            } else if cheevos.expired || queue.error == "auth" {
                ("settings.ra_login", theme.warning)
            } else if queue.error == "clock" {
                ("settings.ra_clock", theme.warning)
            } else if matches!(queue.error.as_str(), "storage" | "service") {
                ("settings.ra_unavailable", theme.warning)
            } else if queue.error == "stale" {
                ("settings.ra_stale", theme.warning)
            } else if queue.ready {
                ("settings.ra_ready", theme.success)
            } else {
                ("settings.ra_not_ready", theme.warning)
            };
            if !enabled {
                for dx in [2., 7.] {
                    self.ui.rounded(
                        self.rect((left + dx, y + 59., 3., 10.)),
                        self.ui.px(1.) as f32,
                        theme.surface,
                        Some(color),
                    )?;
                }
            } else {
                let glyph = if key == "settings.ra_ready" {
                    Glyph::CircleCheck
                } else {
                    Glyph::Clock
                };
                self.ui
                    .icon(glyph, self.rect((left, y + 58., 13., 13.)), color)?;
            }
            self.text_face(
                (left + 19., y + 52., inner - 19., 26.),
                &self.tr(key),
                (13., color, Align::Left),
                Face::Semibold,
            )?;
            y += 88.;
            self.capsule((left, y, inner, 1.), theme.border)?;
            let count = queue.pending.to_string();
            let width = (count.len() as f32 * 9. + 12.).max(24.);
            self.text_face(
                (left, y + 9., inner - width - 4., 26.),
                &self.tr("settings.ra_pending"),
                (13., theme.text, Align::Left),
                Face::Semibold,
            )?;
            let ink = if queue.pending > 0 {
                theme.warning
            } else {
                theme.success
            };
            let badge = (left + inner - width, y + 12., width, 19.);
            self.capsule(badge, mix(theme.surface, ink, 0.14))?;
            self.text_face(badge, &count, (12., ink, Align::Center), Face::Semibold)?;
            self.note(
                (left, y + 39., inner, 19.),
                &self.tr("settings.ra_last_sync"),
                12.,
            )?;
            let stamp = if queue.sync_time.is_empty() {
                self.tr("settings.never")
            } else if queue.today {
                self.tr(&format!("settings.ra_today|time={}", queue.sync_time))
            } else {
                queue.sync_time.clone()
            };
            self.text(
                (left, y + 58., inner, 22.),
                &stamp,
                (14., theme.text, Align::Left),
            )?;
        }
        let focused = state.visible_rows().get(state.cursor).map(|row| row.id);
        let key = if queue.pending > 0 && focused == Some(Id::CheevosLogout) {
            "settings.ra_keep"
        } else if suspended && state.value(Id::CheevosHardcore) == "1" {
            "settings.ra_resume"
        } else if !enabled {
            "settings.ra_enable"
        } else if !queue.ready && queue.pending == 0 {
            "settings.ra_prepare"
        } else if queue.pending > 0 {
            "settings.ra_send"
        } else {
            "settings.ra_clear"
        };
        let text = self.tr(key);
        let lines = self
            .lines(&text, 12., self.rect((left, 0., inner, 1.)).width())?
            .len()
            .min(if enabled || suspended || queue.pending > 0 {
                3
            } else {
                6
            }) as f32;
        self.note(
            (left, VIEW_TOP + 358. - lines * 15., inner, lines * 15.),
            &text,
            12.,
        )?;
        Ok(())
    }
    /// Muted 12 px text from the top of the space, as tall as its lines.
    pub(super) fn paragraph(
        &mut self,
        (x, y, w): (f32, f32, f32),
        text: &str,
    ) -> Result<(), String> {
        let width = self.rect((x, y, w, 1.)).width();
        let lines = self.lines(text, 12., width)?.len() as f32;
        self.note((x, y, w, lines * 15.), text, 12.)
    }
}
