//! The 18+ section's PIN of four directions (S22, S22b; F029, F103;
//! KPlayer's `kp_pin_*`): each direction of the D-pad fills a slot, the
//! fourth confirms by itself, X deletes the last one, B cancels. Entered
//! (S22) it is checked against the salted hash in `preferences.json`
//! (three wrong in a row close the section for 30 s); defined (S22b) it
//! is asked twice and kept only as a random salt and its SHA-256. The
//! directions typed live in this screen only: never saved, never logged.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::prefs::{hash_pin, new_salt, now_secs, Dir, PinCheck};
use crate::screens::adult;
use crate::screens::icons;
use crate::screens::ui::{self, Icon};
use crate::screens::Open;
use archr_ui::kit::{Face, Rgba, Style};
use sdl2::rect::Rect;

/// What a defined PIN is for once confirmed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    /// Options › IPTV › PIN da seção +18 turned on.
    Options,
    /// S03d's "Pedir PIN ao abrir": the section opens with it.
    Unlock,
}

/// Why the PIN is asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinStep {
    /// Opening the +18 tab with "Pedir PIN ao abrir" (once per session).
    Open,
    /// Unlocking again while a PIN is set: the consent comes after it.
    Unlock,
    /// Turning the PIN off (Options › IPTV): the current one first.
    Disable,
    /// S22b: the new PIN.
    Define(Finish),
    /// S22b again: the same four directions.
    Confirm(Finish, [Dir; 4]),
}

/// `controls.js`, `pin`.
const HINTS: &[(Hint, &str)] = &[
    (Hint::DPad, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::B, "player.hint.cancel"),
];

/// The capture's first PIN (S22b's confirm mock-up shows ↑ in its first
/// slot after ↑ ← ↓ in the first one).
const CAPTURE_FIRST: [Dir; 4] = [Dir::Up, Dir::Left, Dir::Down, Dir::Right];

pub struct PinScreen {
    step: PinStep,
    typed: Vec<Dir>,
    dirty: bool,
}

impl PinScreen {
    /// The step in `cx.pending`, or the one of `id` (`--screen`, captures).
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let step = match cx.pending.take() {
            Some(Open::Pin(step)) => step,
            other => {
                cx.pending = other;
                match id {
                    ScreenId::S22b => PinStep::Define(Finish::Options),
                    ScreenId::S22bConfirm => PinStep::Confirm(Finish::Options, CAPTURE_FIRST),
                    _ => PinStep::Open,
                }
            }
        };
        PinScreen {
            step,
            typed: Vec::with_capacity(4),
            dirty: true,
        }
    }

    pub fn step(&self) -> PinStep {
        self.step
    }

    /// The fourth direction: checked, or on to the next step.
    fn done(&mut self, cx: &mut Cx) -> Nav {
        let pin: [Dir; 4] = [self.typed[0], self.typed[1], self.typed[2], self.typed[3]];
        self.typed.clear();
        self.dirty = true;
        match self.step {
            PinStep::Open | PinStep::Unlock | PinStep::Disable => {
                let check = cx.prefs.adult.attempt(&pin, now_secs());
                cx.save_prefs();
                match check {
                    PinCheck::Right => {
                        cx.adult_pin_ok = true;
                        match self.step {
                            PinStep::Unlock => Nav::Replace(ScreenId::S03c),
                            PinStep::Disable => {
                                cx.prefs.adult.pin = None;
                                cx.prefs.adult.pin_on_open = false;
                                cx.save_prefs();
                                cx.say(cx.t("player.pin.off"));
                                Nav::Pop
                            }
                            _ => Nav::Pop,
                        }
                    }
                    PinCheck::Wrong => {
                        cx.say(cx.t("player.pin.wrong"));
                        Nav::Stay
                    }
                    PinCheck::Blocked(secs) => {
                        adult::say_blocked(cx, secs);
                        Nav::Pop
                    }
                }
            }
            PinStep::Define(finish) => {
                cx.pending = Some(Open::Pin(PinStep::Confirm(finish, pin)));
                Nav::Replace(ScreenId::S22bConfirm)
            }
            PinStep::Confirm(finish, first) => {
                if first != pin {
                    cx.say(cx.t("player.pin.mismatch"));
                    cx.pending = Some(Open::Pin(PinStep::Define(finish)));
                    return Nav::Replace(ScreenId::S22b);
                }
                // Replacing a PIN set before takes having entered it.
                if cx.prefs.adult.pin.is_some() && !cx.adult_pin_ok {
                    cx.say(cx.t("player.pin.wrong"));
                    return Nav::Pop;
                }
                let salt = match new_salt() {
                    Ok(salt) => salt,
                    Err(e) => {
                        log::warn!("Archer Player: no random salt for the PIN: {e}");
                        cx.say(cx.t("player.pin.failed"));
                        return Nav::Pop;
                    }
                };
                let hash = hash_pin(&pin, salt);
                match finish {
                    Finish::Unlock => adult::unlock(cx, Some(hash)),
                    Finish::Options => {
                        cx.prefs.adult.pin = Some(hash);
                        cx.prefs.adult.pin_on_open = true;
                        cx.adult_pin_ok = true;
                        cx.save_prefs();
                        cx.say(cx.t("player.pin.saved"));
                    }
                }
                Nav::Pop
            }
        }
    }

    fn title_key(&self) -> (&'static str, Option<&'static str>) {
        match self.step {
            PinStep::Define(_) => ("player.pin.define", Some("player.pin.define_hint")),
            PinStep::Confirm(..) => ("player.pin.confirm", Some("player.pin.confirm_hint")),
            _ => ("player.pin.enter", None),
        }
    }
}

impl Screen for PinScreen {
    fn id(&self) -> ScreenId {
        match self.step {
            PinStep::Define(_) => ScreenId::S22b,
            PinStep::Confirm(..) => ScreenId::S22bConfirm,
            _ => ScreenId::S22,
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let dir = match b {
            Button::Up => Dir::Up,
            Button::Down => Dir::Down,
            Button::Left => Dir::Left,
            Button::Right => Dir::Right,
            Button::X => {
                self.typed.pop();
                self.dirty = true;
                return Nav::Stay;
            }
            Button::B => return Nav::Pop,
            _ => return Nav::Stay,
        };
        self.typed.push(dir);
        self.dirty = true;
        if self.typed.len() == 4 {
            return self.done(cx);
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let s = m.scale;
        // The screen under the dialog (`.lk`): its crumb and a title.
        let crumb = if cx.adult_from_options
            || matches!(
                self.step,
                PinStep::Disable
                    | PinStep::Define(Finish::Options)
                    | PinStep::Confirm(Finish::Options, _)
            ) {
            "player.title.options"
        } else {
            "player.crumb.home"
        };
        chrome::top_bar(f, cx, Some(&cx.t(crumb)), &cx.t("player.title.iptv"))?;
        let h1 = Style {
            face: Face::Bold,
            size: ((22. * s - 0.01).ceil() as u16).max(1),
            color: cx.theme.text,
            tracking: 0,
        };
        let top = m.top_h;
        let bottom = m.h as i32 - m.foot_h;
        let lh = line_h(h1.size) as i32;
        ui::line_centered(
            f,
            &cx.t("player.opt.adult_section"),
            h1,
            m.pad,
            (top + bottom) / 2 - lh / 2,
            m.w as i32 - 2 * m.pad,
        )?;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., ui::SCRIM)?;
        // `.dialog`: 400 wide, padding 22 22 20, gap 12.
        let (pad, gap) = (m.px(22.), m.px(12.));
        let w = m.px(400.).min(m.w as i32 - 2 * m.pad);
        let (title_key, sub_key) = self.title_key();
        let icon = m.px(44.);
        let dt_h = (19. * 1.2 * s).round() as i32;
        let dd_h = if sub_key.is_some() {
            (15. * 1.35 * s).round() as i32 + gap
        } else {
            0
        };
        let slot = m.px(48.);
        let cell = m.px(30.);
        let pad_h = 3 * cell + 2 * m.px(3.);
        let h = pad + icon + gap + dt_h + gap + dd_h + slot + gap + m.px(4.) + pad_h + m.px(20.);
        let x = (m.w as i32 - w) / 2;
        let y = (m.h as i32 - h) / 2;
        let rect = Rect::new(x, y, w as u32, h as u32);
        ui::dialog_base(f, cx, rect)?;
        let mid = x + w / 2;
        let mut ty = y + pad;
        let danger = cx.theme.danger;
        let c = Rect::new(mid - icon / 2, ty, icon as u32, icon as u32);
        f.fill(c, icon as f32 / 2. - 0.5, Rgba { a: 0x29, ..danger })?;
        ui::icon(
            f,
            Icon::Svg(icons::LOCK_KEYHOLE),
            ui::square(mid, ty + icon / 2, m.px(22.)),
            danger,
        )?;
        ty += icon + gap;
        let dt = Style {
            face: Face::Bold,
            size: ((19. * s - 0.01).ceil() as u16).max(1),
            color: cx.theme.text,
            tracking: (-0.01 * 19. * s * 64.).round() as i16,
        };
        let inner = w - 2 * pad;
        let lh = line_h(dt.size) as i32;
        ui::line_centered(
            f,
            &cx.t(title_key),
            dt,
            x + pad,
            ty + dt_h / 2 - lh / 2,
            inner,
        )?;
        ty += dt_h + gap;
        if let Some(k) = sub_key {
            let dd = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            let lh = line_h(dd.size) as i32;
            let line = (15. * 1.35 * s).round() as i32;
            ui::line_centered(f, &cx.t(k), dd, x + pad, ty + line / 2 - lh / 2, inner)?;
            ty += dd_h;
        }
        // `.slots`: four of 48, gap 12; the next one focused.
        let sg = m.px(12.);
        let row_w = 4 * slot + 3 * sg;
        for i in 0..4 {
            let r = Rect::new(
                mid - row_w / 2 + i * (slot + sg),
                ty,
                slot as u32,
                slot as u32,
            );
            let radius = 14. * s;
            f.fill(
                r,
                radius,
                Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0x59,
                },
            )?;
            if self.typed.len() == i as usize {
                ui::ring(f, cx, r, radius, 2.)?;
            } else {
                f.shapes
                    .ring(f.canvas, r, radius, s.round().max(1.), white(0x26))?;
            }
            if let Some(d) = self.typed.get(i as usize) {
                ui::icon(
                    f,
                    Icon::Svg(chevron(*d)),
                    ui::square(r.center().x(), r.center().y(), m.px(22.)),
                    cx.theme.text,
                )?;
            }
        }
        ty += slot + gap + m.px(4.);
        // `.dpad`: a 3x3 grid of 30, gap 3, the four arrows.
        let g = m.px(3.);
        let gw = 3 * cell + 2 * g;
        let gx = mid - gw / 2;
        for (col, row, d) in [
            (1, 0, Dir::Up),
            (0, 1, Dir::Left),
            (2, 1, Dir::Right),
            (1, 2, Dir::Down),
        ] {
            let r = Rect::new(
                gx + col * (cell + g),
                ty + row * (cell + g),
                cell as u32,
                cell as u32,
            );
            f.fill(r, 8. * s, white(0x1F))?;
            ui::icon(
                f,
                Icon::Svg(chevron(d)),
                ui::square(r.center().x(), r.center().y(), m.px(16.)),
                cx.theme.text_secondary,
            )?;
        }
        chrome::footer_with(f, cx, HINTS, false)?;
        ui::toast(f, cx)?;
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

fn chevron(d: Dir) -> &'static str {
    match d {
        Dir::Up => icons::CHEVRON_UP,
        Dir::Down => icons::CHEVRON_DOWN,
        Dir::Left => icons::CHEVRON_LEFT,
        Dir::Right => icons::CHEVRON_RIGHT,
    }
}
