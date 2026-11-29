//! System › Remote support (Suporte-parado, Suporte-conectando,
//! Suporte-ativo): the rows beside the card that explains them; while a
//! session opens or is open, the code's card above its one row. Fixed
//! layout on 640x480; the theme gives colours and fonts.
use super::*;
use crate::settings::remote::Face as Shown;
use crate::support::Support;

/// The code's card: top and height; under it its section and row.
const CARD: (f32, f32) = (VIEW_TOP, 164.);
const CARD_GAP: f32 = 11.;

impl View<'_, '_, '_> {
    pub(super) fn remote_page(&mut self, state: &Settings, rows: &[Row]) -> Result<(), String> {
        let right = picture::ROWS_RIGHT;
        let face = state.remote_face();
        let mut positions = placements(Page::RemoteSupport, rows);
        if face != Shown::Stopped {
            let session = state.remote.session.as_ref().filter(|s| s.ready());
            self.code_card(session, (16., right))?;
            let below = CARD.1 + CARD_GAP;
            for place in &mut positions {
                place.top += below;
            }
        }
        self.rows_at(state, rows, &positions, right)?;
        let (blocks, foot) = state.remote_aside();
        self.aside(blocks, foot)
    }
    /// The code in large type, what the session waits for and its time
    /// left; or, while it opens, the wait.
    fn code_card(
        &mut self,
        session: Option<&Support>,
        (x, right): (f32, f32),
    ) -> Result<(), String> {
        let theme = self.theme;
        let (top, height) = CARD;
        let w = right - x;
        self.ui.rounded(
            self.rect((x, top, w, height)),
            self.ui.px(12.) as f32,
            theme.surface,
            Some(theme.border),
        )?;
        let (left, inner) = (x + 16., w - 32.);
        self.text(
            (left, top + 12., inner, 20.),
            &self.tr("remote.code_section").to_uppercase(),
            (11., theme.muted, Align::Left),
        )?;
        let (dot, status) = match session {
            None => {
                self.ui.icon(
                    Glyph::Loader,
                    self.rect((left, top + 48., 32., 32.)),
                    theme.highlight_bg,
                )?;
                self.text_face(
                    (left + 44., top + 48., inner - 44., 32.),
                    &self.tr("remote.opening"),
                    (20., theme.text, Align::Left),
                    Face::Semibold,
                )?;
                (theme.muted, "remote.reaching")
            }
            Some(session) => {
                self.text_face(
                    (left, top + 38., inner, 58.),
                    &session.shown_code(),
                    (44., theme.text, Align::Left),
                    Face::Mono,
                )?;
                if session.guests > 0 {
                    (theme.success, "remote.team_in")
                } else {
                    (theme.warning, "remote.waiting")
                }
            }
        };
        let rule = top + 112.;
        self.ui.divider(
            self.ui.px(left),
            self.ui.px(rule),
            self.ui.px(inner) as u32,
            theme.border,
        )?;
        let line = (rule + 13., 22.);
        let d = self.rect((left, line.0 + 7., 9., 9.));
        self.ui.rounded(d, d.width() as f32 / 2., dot, None)?;
        let status = self.tr(status);
        let mut room = inner - 18.;
        if let Some(session) = session {
            // "Termina em 59:42": the clock right-aligned, its label before it.
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let clock = session.clock(now);
            let clock_w = self.span(&clock, Face::Mono, 14.)?;
            let label = self.tr("remote.ends_in");
            let label_w = self.span(&label, Face::Regular, 13.)?;
            self.text_face(
                (left + inner - clock_w, line.0, clock_w, line.1),
                &clock,
                (14., theme.text, Align::Left),
                Face::Mono,
            )?;
            self.text(
                (
                    left + inner - clock_w - 6. - label_w,
                    line.0,
                    label_w,
                    line.1,
                ),
                &label,
                (13., theme.muted, Align::Left),
            )?;
            room -= clock_w + 6. + label_w + 12.;
        }
        self.text(
            (left + 18., line.0, room.max(40.), line.1),
            &status,
            (14., theme.text, Align::Left),
        )
    }
}
