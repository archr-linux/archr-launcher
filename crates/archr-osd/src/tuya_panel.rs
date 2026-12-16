//! The mini-player's Casa panel (s24c, F138): the visible devices of
//! Archer Player's Casa Smart with a switch each, Atualizar and Ocultar
//! painel. The state is the daemon's (`Snapshot.tuya`); the panel only
//! asks (`TuyaList`, `TuyaSet`), never starts a link (`TuyaLinkStart` is
//! S18c's alone), and never waits for Tuya: the daemon answers at once
//! and publishes the result.
use crate::mini::{icons, MiniAction, MiniRow, Panel, PanelProvider};
use crate::pads::PadKey;
use archr_player_proto::{Command, Snapshot, TuyaCategory, TuyaInfo, TuyaRow, TuyaSet, TuyaState};
use std::time::{Duration, Instant};

/// How long a switch the user flipped stays as the user left it while the
/// daemon has not published the device's answer; after it the daemon's
/// word is the one shown (a command Tuya did not take reverts).
pub const PENDING: Duration = Duration::from_secs(4);

/// What a failure happened in (the catalog's words, `player.smart.step_*`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// Listing the devices (opening the panel, Atualizar).
    #[default]
    List,
    /// A command to a device.
    Command,
}

#[derive(Default)]
pub struct TuyaPanel {
    /// Index into the panel's items: the visible devices, Atualizar,
    /// Ocultar painel.
    pub row: usize,
    available: bool,
    step: Step,
    pending: Vec<(String, bool, Instant)>,
}

impl PanelProvider for TuyaPanel {
    fn rows(&self) -> &[MiniRow] {
        if self.available {
            &[MiniRow::TuyaMenu]
        } else {
            &[]
        }
    }
}

/// A device row's pitch and an action row's (Atualizar, Ocultar painel),
/// in the mock-up's reference pixels.
pub const DEVICE_PITCH: f32 = 56.0;
pub const ACTION_PITCH: f32 = 40.0;
/// The gap between a row's pitch and its height.
const GAP: f32 = 2.0;
/// A lit device's tile and a dark one's (s24c's `icBg`).
const TILE_ON: [u8; 3] = [0xFF, 0x9F, 0x0A];
const TILE_OFF: [u8; 3] = [0x48, 0x48, 0x4A];

/// What the list has room for, in reference pixels, on a `w` x `h` screen:
/// the card's height (372, 460 on square screens) less the header, the
/// footer and a breath above the hints (s24c shows four devices at 640x480
/// and 1024x768, all six rows at 720x720).
pub fn list_room(w: u32, h: u32) -> f32 {
    let square = (w as f32) / (h as f32) < 1.2;
    (if square { 460.0 } else { 372.0 }) - (92.0 + 24.0)
}

/// The items drawn: the first fit while the focus is inside it, else the
/// ones that end at the focus (as the Radio list scrolls).
pub fn window(pitches: &[f32], focus: usize, room: f32) -> std::ops::Range<usize> {
    if pitches.is_empty() {
        return 0..0;
    }
    let fits = |a: usize, b: usize| pitches[a..b].iter().sum::<f32>() - GAP <= room;
    let focus = focus.min(pitches.len() - 1);
    let first_fit = (1..=pitches.len())
        .take_while(|&n| fits(0, n))
        .count()
        .max(1);
    if focus < first_fit {
        return 0..first_fit;
    }
    let first = (0..=focus).find(|&a| fits(a, focus + 1)).unwrap_or(focus);
    first..focus + 1
}

/// One row of the panel, in words.
#[derive(Clone, Debug, PartialEq)]
pub struct TuyaItem {
    pub icon: &'static str,
    pub label: String,
    pub sub: String,
    /// A device's tile colour; None for an action row.
    pub tile: Option<[u8; 3]>,
    pub toggle: Option<bool>,
}

impl TuyaItem {
    pub fn pitch(&self) -> f32 {
        if self.tile.is_some() {
            DEVICE_PITCH
        } else {
            ACTION_PITCH
        }
    }
}

fn icon_of(c: TuyaCategory) -> &'static str {
    match c {
        TuyaCategory::Light => icons::LIGHTBULB,
        TuyaCategory::Plug => icons::PLUG,
        TuyaCategory::Climate => icons::AIR_VENT,
        TuyaCategory::Sensor => icons::THERMOMETER,
        TuyaCategory::Other => icons::DOOR_OPEN,
    }
}

impl TuyaPanel {
    #[cfg(test)]
    pub fn step(&self) -> Step {
        self.step
    }

    /// The daemon's state, when it has one.
    pub fn info(snap: Option<&Snapshot>) -> Option<&TuyaInfo> {
        snap?.tuya.as_ref()
    }

    /// The devices the user left in the panel, in the daemon's order.
    pub fn visible(snap: Option<&Snapshot>) -> Vec<&TuyaRow> {
        Self::info(snap)
            .map(|t| t.rows.iter().filter(|r| !r.hidden).collect())
            .unwrap_or_default()
    }

    /// Whether the panel is worth keeping open: devices to show while the
    /// daemon is not unlinked or linking.
    pub fn keeps(snap: Option<&Snapshot>) -> bool {
        Self::info(snap).is_some_and(|t| {
            matches!(
                t.state,
                TuyaState::Ready | TuyaState::Loading | TuyaState::Failed { .. }
            )
        }) && !Self::visible(snap).is_empty()
    }

    /// A new snapshot: the row and the tab show when Ready with a visible
    /// device; a flipped switch the daemon has not answered yet is kept
    /// for [`PENDING`].
    pub fn sync(&mut self, snap: Option<&Snapshot>, now: Instant) {
        self.available = Self::info(snap).is_some_and(|t| t.state == TuyaState::Ready)
            && !Self::visible(snap).is_empty();
        let rows = Self::info(snap).map_or(&[][..], |t| &t.rows[..]);
        self.pending.retain(|(id, want, at)| {
            now.saturating_duration_since(*at) < PENDING
                && rows.iter().any(|r| &r.id == id && r.on != Some(*want))
        });
    }

    /// The switch as the user sees it.
    fn on(&self, r: &TuyaRow) -> Option<bool> {
        self.pending
            .iter()
            .find(|(id, ..)| *id == r.id)
            .map(|p| p.1)
            .or(r.on)
    }

    fn refresh(&mut self) -> MiniAction {
        self.step = Step::List;
        MiniAction::Send(Command::TuyaList { refresh: true })
    }

    pub fn input(&mut self, k: PadKey, snap: Option<&Snapshot>, now: Instant) -> MiniAction {
        let vis = Self::visible(snap);
        let count = vis.len() + 2;
        self.row = self.row.min(count - 1);
        match k {
            PadKey::L3R3 => MiniAction::Close,
            PadKey::B => MiniAction::Panel(Panel::Player),
            PadKey::Up => {
                self.row = self.row.saturating_sub(1);
                MiniAction::None
            }
            PadKey::Down => {
                self.row = (self.row + 1).min(count - 1);
                MiniAction::None
            }
            PadKey::Y => self.refresh(),
            PadKey::A | PadKey::Start => {
                if self.row == vis.len() {
                    return self.refresh();
                }
                if self.row > vis.len() {
                    return MiniAction::Close;
                }
                let r = vis[self.row];
                match (r.online, self.on(r)) {
                    (true, Some(on)) => {
                        self.pending.retain(|(id, ..)| *id != r.id);
                        self.pending.push((r.id.clone(), !on, now));
                        self.step = Step::Command;
                        MiniAction::Send(Command::TuyaSet {
                            device: r.id.clone(),
                            set: TuyaSet::Power { on: !on },
                        })
                    }
                    _ => MiniAction::None,
                }
            }
            PadKey::Left | PadKey::Right | PadKey::L2 | PadKey::R2 => MiniAction::None,
        }
    }

    /// A tile's second line: "Sala · 80%", "Quarto · desligada".
    fn sub(r: &TuyaRow, on: Option<bool>, tr: &dyn Fn(&str, &str) -> String) -> String {
        let status = if !r.online {
            tr("player.smart.offline", "offline")
        } else if !r.state.is_empty() && on == r.on {
            r.state.clone()
        } else {
            match on {
                Some(true) => tr("player.smart.on", "on"),
                Some(false) => tr("player.smart.off", "off"),
                None => String::new(),
            }
        };
        match (r.room.is_empty(), status.is_empty()) {
            (false, false) => format!("{} · {}", r.room, status),
            (false, true) => r.room.clone(),
            (true, _) => status,
        }
    }

    /// The rows: the visible devices, then Atualizar and Ocultar painel.
    pub fn items(
        &self,
        snap: Option<&Snapshot>,
        tr: &dyn Fn(&str, &str) -> String,
    ) -> Vec<TuyaItem> {
        let mut out: Vec<TuyaItem> = Self::visible(snap)
            .into_iter()
            .map(|r| {
                let on = self.on(r);
                TuyaItem {
                    icon: icon_of(r.category),
                    label: r.name.clone(),
                    sub: Self::sub(r, on, tr),
                    tile: Some(if r.online && on == Some(true) {
                        TILE_ON
                    } else {
                        TILE_OFF
                    }),
                    toggle: if r.online { on } else { None },
                }
            })
            .collect();
        out.push(TuyaItem {
            icon: icons::REFRESH_CW,
            label: tr("player.mini.home_refresh", "Refresh"),
            sub: String::new(),
            tile: None,
            toggle: None,
        });
        out.push(TuyaItem {
            icon: icons::EYE,
            label: tr("player.mini.home_hide", "Hide panel"),
            sub: String::new(),
            tile: None,
            toggle: None,
        });
        out
    }

    /// A failure's words: it names the step (the catalog's) and, apart,
    /// where to send the diagnosis.
    pub fn failure(
        &self,
        snap: Option<&Snapshot>,
        tr: &dyn Fn(&str, &str) -> String,
    ) -> Option<(String, String)> {
        if !matches!(Self::info(snap)?.state, TuyaState::Failed { .. }) {
            return None;
        }
        let step = match self.step {
            Step::List => tr("player.smart.step_list", "device list"),
            Step::Command => tr("player.smart.step_cmd", "command to the device"),
        };
        Some((
            tr("player.mini.home_fail", "Failed: {step}").replace("{step}", &step),
            tr(
                "player.smart.report_guide",
                "Hold FN + L1 + R1 for 3 s to make a report and send it in System > Diagnostics.",
            ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mini::tests::{open, rig};
    use crate::mini::{Mini, MiniRow, Panel};
    use archr_player_proto::{
        Command, TuyaCategory, TuyaFail, TuyaInfo, TuyaRow, TuyaSet, TuyaState,
    };

    fn dev(id: &str, name: &str, on: Option<bool>) -> TuyaRow {
        TuyaRow {
            id: id.into(),
            name: name.into(),
            room: "Sala".into(),
            category: TuyaCategory::Light,
            online: true,
            on,
            ..TuyaRow::default()
        }
    }

    pub(crate) fn snap(state: TuyaState, rows: Vec<TuyaRow>) -> Snapshot {
        Snapshot {
            tuya: Some(TuyaInfo {
                state,
                user_code: String::new(),
                rows,
            }),
            ..Snapshot::default()
        }
    }

    pub(crate) fn six() -> Vec<TuyaRow> {
        (1..=6)
            .map(|n| {
                dev(
                    &format!("dev{n:03}xx"),
                    &format!("Luz {n}"),
                    Some(n % 2 == 0),
                )
            })
            .collect()
    }

    fn ready(rows: Vec<TuyaRow>) -> Mini {
        let mut m = Mini::new(Some(snap(TuyaState::Ready, rows)));
        m.panel = Panel::Tuya;
        m
    }

    #[test]
    fn panel_absent_when_not_linked() {
        for state in [TuyaState::NotLinked, TuyaState::Loading] {
            let m = Mini::new(Some(snap(state, six())));
            assert_eq!(m.panels(), [Panel::Player]);
            assert!(!m.rows().contains(&MiniRow::TuyaMenu));
        }
        // The daemon never listed (older daemon, or nothing asked yet).
        let m = Mini::new(Some(Snapshot::default()));
        assert_eq!(m.panels(), [Panel::Player]);
        // Ready with devices: the row and the tab.
        let m = Mini::new(Some(snap(TuyaState::Ready, six())));
        assert_eq!(m.panels(), [Panel::Player, Panel::Tuya]);
        assert!(m.rows().contains(&MiniRow::TuyaMenu));
        // Revoked is NotLinked with the code kept: the tab goes at once.
        let mut s = snap(TuyaState::NotLinked, Vec::new());
        s.tuya.as_mut().unwrap().user_code = "ab12cd".into();
        let mut m = Mini::new(Some(snap(TuyaState::Ready, six())));
        m.set_snapshot(s, Instant::now());
        assert_eq!(m.panels(), [Panel::Player]);
    }

    #[test]
    fn panel_absent_while_linking() {
        let m = Mini::new(Some(snap(
            TuyaState::Linking {
                qr: "tuyaSmart--qrLogin?token=x".into(),
            },
            six(),
        )));
        assert_eq!(m.panels(), [Panel::Player]);
        assert!(!m.rows().contains(&MiniRow::TuyaMenu));
        // Failed is no Ready either.
        let m = Mini::new(Some(snap(
            TuyaState::Failed {
                error: TuyaFail::Network,
            },
            six(),
        )));
        assert_eq!(m.panels(), [Panel::Player]);
    }

    #[test]
    fn hidden_devices_left_out() {
        let mut rows = six();
        rows[1].hidden = true;
        rows[4].hidden = true;
        let s = snap(TuyaState::Ready, rows);
        let names: Vec<&str> = TuyaPanel::visible(Some(&s))
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(names, ["Luz 1", "Luz 3", "Luz 4", "Luz 6"]);
        // Every device hidden in the panel: no row, no tab.
        let mut all = six();
        all.iter_mut().for_each(|r| r.hidden = true);
        let m = Mini::new(Some(snap(TuyaState::Ready, all)));
        assert_eq!(m.panels(), [Panel::Player]);
    }

    #[test]
    fn a_sends_tuya_set_power() {
        let mut m = ready(six());
        // Luz 1 is off: A turns it on.
        assert_eq!(
            m.input(PadKey::A),
            MiniAction::Send(Command::TuyaSet {
                device: "dev001xx".into(),
                set: TuyaSet::Power { on: true },
            })
        );
        m.input(PadKey::Down);
        // Luz 2 is on: A turns it off.
        assert_eq!(
            m.input(PadKey::A),
            MiniAction::Send(Command::TuyaSet {
                device: "dev002xx".into(),
                set: TuyaSet::Power { on: false },
            })
        );
        // Pressed again before the daemon answers: the switch the user
        // sees is the one flipped.
        assert_eq!(
            m.input(PadKey::A),
            MiniAction::Send(Command::TuyaSet {
                device: "dev002xx".into(),
                set: TuyaSet::Power { on: true },
            })
        );
    }

    #[test]
    fn a_on_a_device_with_no_switch_or_offline_does_nothing() {
        let mut rows = six();
        rows[0].on = None;
        rows[1].online = false;
        let mut m = ready(rows);
        assert_eq!(m.input(PadKey::A), MiniAction::None);
        m.input(PadKey::Down);
        assert_eq!(m.input(PadKey::A), MiniAction::None);
    }

    #[test]
    fn y_sends_refresh() {
        let mut m = ready(six());
        assert_eq!(
            m.input(PadKey::Y),
            MiniAction::Send(Command::TuyaList { refresh: true })
        );
        // From any row, Atualizar's own row too.
        m.row = 0;
        for _ in 0..6 {
            m.input(PadKey::Down);
        }
        assert_eq!(
            m.input(PadKey::A),
            MiniAction::Send(Command::TuyaList { refresh: true })
        );
        // Ocultar painel closes the card, as the Player panel's Ocultar.
        m.input(PadKey::Down);
        assert_eq!(m.input(PadKey::A), MiniAction::Close);
        // Past the last row it stays.
        m.input(PadKey::Down);
        assert_eq!(m.input(PadKey::A), MiniAction::Close);
    }

    #[test]
    fn b_returns_to_player_panel() {
        let mut m = ready(six());
        assert_eq!(m.input(PadKey::B), MiniAction::Panel(Panel::Player));
        assert_eq!(m.panel, Panel::Player);
        let mut m = ready(six());
        assert_eq!(m.input(PadKey::L3R3), MiniAction::Close);
    }

    #[test]
    fn entering_the_panel_asks_for_the_list_without_refresh() {
        let mut r = rig();
        *r.link.state.borrow_mut() = snap(TuyaState::Ready, six());
        let t0 = Instant::now();
        open(&mut r, t0);
        assert!(!r
            .link
            .sent
            .borrow()
            .contains(&Command::TuyaList { refresh: false }));
        let m = r.ctl.mini.as_mut().unwrap();
        m.row = m
            .rows()
            .iter()
            .position(|&x| x == MiniRow::TuyaMenu)
            .unwrap();
        r.link.sent.borrow_mut().clear();
        r.ctl.handle(&[PadKey::A], t0);
        assert_eq!(r.ctl.mini.as_ref().unwrap().panel, Panel::Tuya);
        assert!(r
            .link
            .sent
            .borrow()
            .contains(&Command::TuyaList { refresh: false }));
    }

    #[test]
    fn opening_the_card_asks_once_when_the_daemon_never_listed() {
        let mut r = rig();
        open(&mut r, Instant::now());
        let asked = |r: &crate::mini::tests::Rig| {
            r.link
                .sent
                .borrow()
                .iter()
                .filter(|c| matches!(c, Command::TuyaList { .. }))
                .count()
        };
        assert_eq!(asked(&r), 1);
        // Known state (any): nothing asked at open.
        let mut r = rig();
        *r.link.state.borrow_mut() = snap(TuyaState::NotLinked, Vec::new());
        open(&mut r, Instant::now());
        assert_eq!(asked(&r), 0);
    }

    #[test]
    fn the_flipped_switch_survives_a_refresh_until_it_times_out() {
        let t0 = Instant::now();
        let mut m = ready(six());
        m.input(PadKey::A);
        // The daemon still says "off": the user's flip is what shows.
        m.set_snapshot(snap(TuyaState::Ready, six()), t0 + Duration::from_secs(1));
        let v = m.tuya_items();
        assert_eq!(v[0].toggle, Some(true));
        // It answered: the daemon's word, no pending left.
        let mut rows = six();
        rows[0].on = Some(true);
        m.set_snapshot(snap(TuyaState::Ready, rows), t0 + Duration::from_secs(2));
        assert_eq!(m.tuya_items()[0].toggle, Some(true));
        let mut back = six();
        back[0].on = Some(false);
        m.set_snapshot(snap(TuyaState::Ready, back), t0 + Duration::from_secs(3));
        assert_eq!(m.tuya_items()[0].toggle, Some(false));
        // Never answered: after PENDING it reverts.
        let mut m = ready(six());
        m.input(PadKey::A);
        m.set_snapshot(snap(TuyaState::Ready, six()), Instant::now() + PENDING * 2);
        assert_eq!(m.tuya_items()[0].toggle, Some(false));
    }

    #[test]
    fn rows_cap_fit_the_card() {
        // Six devices at 640x480: s24c shows four whole rows; the others
        // are one Down away, and the focused row is always in the window.
        let units = list_room(640, 480);
        let pitches: Vec<f32> = (0..8)
            .map(|n| if n < 6 { DEVICE_PITCH } else { ACTION_PITCH })
            .collect();
        assert_eq!(window(&pitches, 0, units), 0..4);
        assert_eq!(window(&pitches, 3, units), 0..4);
        assert_eq!(window(&pitches, 4, units), 1..5);
        for focus in 0..8 {
            let w = window(&pitches, focus, units);
            assert!(w.contains(&focus), "{focus}: {w:?}");
            let used: f32 = pitches[w.clone()].iter().sum::<f32>() - 2.0;
            assert!(used <= units, "{focus}: {used} > {units}");
        }
        // 720x720 shows the four devices and both actions (s24c).
        let four: Vec<f32> = [DEVICE_PITCH; 4]
            .into_iter()
            .chain([ACTION_PITCH; 2])
            .collect();
        assert_eq!(window(&four, 0, list_room(720, 720)), 0..6);
        // 1024x768 shows four, as the mock-up.
        assert_eq!(window(&four, 0, list_room(1024, 768)), 0..4);
    }

    #[test]
    fn a_failure_names_the_step_and_the_panel_stays() {
        let mut m = ready(six());
        m.input(PadKey::A);
        m.set_snapshot(
            snap(
                TuyaState::Failed {
                    error: TuyaFail::Network,
                },
                six(),
            ),
            Instant::now(),
        );
        assert_eq!(m.panel, Panel::Tuya);
        assert_eq!(m.tuya.step(), Step::Command);
        m.input(PadKey::Y);
        assert_eq!(m.tuya.step(), Step::List);
        // Nothing left to show (every device hidden, or unlinked): back.
        m.set_snapshot(snap(TuyaState::NotLinked, Vec::new()), Instant::now());
        assert_eq!(m.panel, Panel::Player);
    }

    /// s24c's four devices: the mock-up's `DEV` rows as Archer Player's
    /// Casa Smart lists them.
    fn mockup() -> Vec<TuyaRow> {
        let mut rows = vec![
            dev("luz-sala", "Luz da sala", Some(true)),
            dev("abajur00", "Abajur", Some(false)),
            dev("tomada-tv", "Tomada da TV", Some(true)),
            dev("ar-cond0", "Ar-condicionado", Some(true)),
        ];
        rows[0].state = "80%".into();
        rows[1].room = "Quarto".into();
        rows[2].room = "Sala".into();
        rows[2].category = TuyaCategory::Plug;
        rows[3].room = "Quarto".into();
        rows[3].category = TuyaCategory::Climate;
        rows[3].state = "23 °C".into();
        rows
    }

    fn casa_view(language: &str, failed: bool) -> crate::mini::View {
        use crate::mini::tests::{assets, status};
        let a = assets(language);
        let mut m = Mini::new(Some(snap(TuyaState::Ready, mockup())));
        let (_dir, path) = crate::radio_panel::tests::file(crate::radio_panel::tests::S24B);
        m.radio = crate::radio_panel::RadioPanel::load(&path);
        m.panel = Panel::Tuya;
        m.tuya.row = 1;
        if failed {
            m.input(PadKey::Y);
            m.set_snapshot(
                snap(
                    TuyaState::Failed {
                        error: TuyaFail::Network,
                    },
                    mockup(),
                ),
                Instant::now(),
            );
        }
        crate::mini::view(&m, &status(), &a)
    }

    #[test]
    fn the_view_is_s24c() {
        let v = casa_view("pt_BR", false);
        let tuya = v.tuya.as_ref().expect("the Casa body");
        let rows: Vec<(&str, &str)> = tuya
            .items
            .iter()
            .map(|i| (i.label.as_str(), i.sub.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Luz da sala", "Sala · 80%"),
                ("Abajur", "Quarto · desligada"),
                ("Tomada da TV", "Sala · ligada"),
                ("Ar-condicionado", "Quarto · 23 °C"),
                ("Atualizar", ""),
                ("Ocultar painel", ""),
            ]
        );
        assert_eq!(tuya.focus, 1);
        assert_eq!(
            tuya.items.iter().map(|i| i.toggle).collect::<Vec<_>>(),
            [Some(true), Some(false), Some(true), Some(true), None, None]
        );
        let tabs: Vec<&str> = v.tabs.iter().map(|t| t.1.as_str()).collect();
        assert_eq!((tabs, v.active), (vec!["Player", "Rádio", "Casa"], 2));
        let hints: Vec<&str> = v.hints.iter().map(|h| h.1.as_str()).collect();
        assert_eq!(hints, ["Ligar", "Atualizar", "Voltar"]);
        assert!(v.radio.is_none() && v.toast.is_none());
    }

    #[test]
    fn a_failure_shows_its_step_and_the_report_guide() {
        let v = casa_view("pt_BR", true);
        assert_eq!(v.toast.as_deref(), Some("Falhou: lista de dispositivos"));
        assert_eq!(
            v.tuya.unwrap().guide.as_deref(),
            Some("Segure FN + L1 + R1 por 3 s para gerar um relatório e envie em Sistema › Diagnóstico.")
        );
    }

    #[test]
    fn casa_strings_have_glyphs_in_every_language() {
        let mut missing = Vec::new();
        for language in ["en", "es", "de", "ru", "zh_CN", "pt_BR"] {
            let a = crate::mini::tests::assets(language);
            let (regular, semibold) = a.fonts().unwrap();
            for failed in [false, true] {
                let v = casa_view(language, failed);
                let t = v.tuya.as_ref().unwrap();
                let mut texts: Vec<String> = t
                    .items
                    .iter()
                    .flat_map(|i| [i.label.clone(), i.sub.clone()])
                    .collect();
                texts.extend(v.hints.iter().map(|h| h.1.clone()));
                texts.extend(v.toast.clone());
                texts.extend(t.guide.clone());
                for text in texts {
                    for font in [regular, semibold] {
                        for ch in text.chars().filter(|c| !c.is_whitespace()) {
                            if !crate::card::has_glyph(font, ch) {
                                missing.push(format!("{language}: {ch} in {text}"));
                            }
                        }
                    }
                }
            }
        }
        missing.dedup();
        assert!(missing.is_empty(), "no glyph: {missing:?}");
    }

    /// The card draws at the three sizes (a failure with its guide too)
    /// and the list stays above the hints capsule.
    #[test]
    fn the_card_draws_at_the_three_sizes() {
        for failed in [false, true] {
            let v = casa_view("pt_BR", failed);
            let a = crate::mini::tests::assets("pt_BR");
            for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
                let frame = crate::mini::render(&v, &a, (w, h));
                assert_eq!((frame.width(), frame.height()), (w, h));
            }
        }
    }

    /// s24c as the mock-up draws it, for `ARCHR_OSD_CAPTURE_DIR`: the
    /// launcher's default theme, Rádio and Casa tabs, Abajur lit.
    #[test]
    fn capture_s24c() {
        let Some(dir) = std::env::var_os("ARCHR_OSD_CAPTURE_DIR") else {
            return;
        };
        let mut a = crate::mini::tests::assets("pt_BR");
        a.restyle(&crate::look::Look::parse(
            "[colors]\nsurface = \"#16161C\"\ntext = \"#F5F5F7\"\ntext_secondary = \"#EBEBF59E\"\n\
             muted = \"#8E8E93\"\naccent = \"#0A84FF\"\nsuccess = \"#30D158\"\n",
        ));
        let v = {
            let mut m = Mini::new(Some(snap(TuyaState::Ready, mockup())));
            let (_dir, path) = crate::radio_panel::tests::file(crate::radio_panel::tests::S24B);
            m.radio = crate::radio_panel::RadioPanel::load(&path);
            m.panel = Panel::Tuya;
            m.tuya.row = 1;
            crate::mini::view(&m, &crate::mini::tests::status(), &a)
        };
        for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
            crate::mini::render(&v, &a, (w, h))
                .save_png(std::path::Path::new(&dir).join(format!("s24c-mini-casa-{w}x{h}.png")))
                .unwrap();
        }
    }
}
