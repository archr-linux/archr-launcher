//! The 18+ section's gate (F005, F102, F103; KPlayer's "Seção +18"): off
//! by default, it opens only after the consent (S03c) and the declaration
//! "Tenho 18 anos ou mais" (S03d, kept with its time in
//! `preferences.json`), and, with "Pedir PIN ao abrir", the PIN of four
//! directions once per app session (S22, [`crate::screens::pin`]).
//!
//! Nothing adult is shown anywhere but the +18 tab: the lists' adult
//! channels reach the screen only through [`crate::iptv::adult_channels`],
//! which asks for an [`AdultPass`], and only [`pass`] makes one, while the
//! section is open. Locking (Options › IPTV › Seção +18) hides it all at
//! once; favourites stay on disk.
use crate::app::{Cx, Frame};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::prefs::{now_secs, AdultPrefs};
use crate::screens::home::Home;
use crate::screens::pin::PinStep;
use crate::screens::ui::{self, DialogFocus, Icon};
use crate::screens::{icons, Open};
use archr_ui::kit::Rgba;

/// Whether the 18+ section shows: unlocked with the declaration and, with
/// "Pedir PIN ao abrir", the PIN entered in this session.
pub fn adult_visible(cx: &Cx) -> bool {
    let a = &cx.prefs.adult;
    a.open() && (!a.pin_on_open || cx.adult_pin_ok)
}

/// Proof that the section is open, asked by everything that hands out
/// adult items. Only [`pass`] makes one.
pub struct AdultPass(());

/// A pass while [`adult_visible`], none otherwise.
pub fn pass(cx: &Cx) -> Option<AdultPass> {
    adult_visible(cx).then_some(AdultPass(()))
}

/// The toast of a section closed after three wrong PINs.
pub fn say_blocked(cx: &mut Cx, secs: u64) {
    let text = cx
        .i18n
        .format("player.pin.blocked", &[("secs", &secs.to_string())]);
    cx.say(text);
}

/// The section closed by wrong PINs: a toast, and true.
fn blocked(cx: &mut Cx) -> bool {
    match cx.prefs.adult.blocked_for(now_secs()) {
        Some(secs) => {
            say_blocked(cx, secs);
            true
        }
        None => false,
    }
}

/// The way in (A on S12h, A on Options › IPTV › Seção +18): the PIN first
/// when one is set, then the consent (S03c) and the declaration (S03d).
pub fn start_unlock(cx: &mut Cx, from_options: bool) -> Nav {
    cx.adult_from_options = from_options;
    if blocked(cx) {
        return Nav::Stay;
    }
    if cx.prefs.adult.pin.is_some() && !cx.adult_pin_ok {
        cx.pending = Some(Open::Pin(PinStep::Unlock));
        return Nav::Push(ScreenId::S22);
    }
    Nav::Push(ScreenId::S03c)
}

/// Options › IPTV › PIN da seção +18: on, the current PIN first (S22)
/// and the PIN goes; off, a new PIN (S22b, then again to confirm).
pub fn toggle_pin(cx: &mut Cx) -> Nav {
    cx.adult_from_options = true;
    if cx.prefs.adult.pin_on_open {
        if blocked(cx) {
            return Nav::Stay;
        }
        cx.pending = Some(Open::Pin(PinStep::Disable));
        return Nav::Push(ScreenId::S22);
    }
    cx.pending = Some(Open::Pin(PinStep::Define(
        crate::screens::pin::Finish::Options,
    )));
    Nav::Push(ScreenId::S22b)
}

/// The +18 tab opened while unlocked: the PIN when it is asked and was
/// not entered in this session (`None`: nothing to ask).
pub fn ask_on_open(cx: &mut Cx) -> Option<Nav> {
    let a = &cx.prefs.adult;
    if !a.open() || !a.pin_on_open || cx.adult_pin_ok {
        return None;
    }
    cx.adult_from_options = false;
    if blocked(cx) {
        return Some(Nav::Stay);
    }
    cx.pending = Some(Open::Pin(PinStep::Open));
    Some(Nav::Push(ScreenId::S22))
}

/// Locks the section again (no question): hidden everywhere at once, the
/// PIN kept, the declaration asked again next time.
pub fn lock(cx: &mut Cx) {
    let a = &mut cx.prefs.adult;
    a.unlocked = false;
    a.declared_18 = false;
    a.declared_at = None;
    cx.adult_pin_ok = false;
    cx.save_prefs();
    cx.say(cx.t("player.iptv.adult_locked"));
}

/// Opens the section with the declaration made now; `pin` is the PIN to
/// keep (the toggle "Pedir PIN ao abrir" on) or none (off).
pub fn unlock(cx: &mut Cx, pin: Option<crate::prefs::PinHash>) {
    let failures = cx.prefs.adult.pin_failures;
    let until = cx.prefs.adult.pin_blocked_until;
    cx.prefs.adult = AdultPrefs {
        unlocked: true,
        declared_18: true,
        declared_at: Some(now_secs()),
        pin_on_open: pin.is_some(),
        pin,
        pin_failures: failures,
        pin_blocked_until: until,
    };
    // The PIN was just entered or defined.
    cx.adult_pin_ok = true;
    cx.save_prefs();
    cx.say(cx.t("player.adult.unlocked"));
}

/// `controls.js`, `age` (the mock-up's footer: A, LR, B).
const AGE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.confirm"),
    (Hint::LR, "player.hint.choose"),
    (Hint::B, "player.hint.back"),
];

/// The mock-up's amber (`shield-check`, #FF9F0A).
const AMBER: Rgba = Rgba {
    r: 0xFF,
    g: 0x9F,
    b: 0x0A,
    a: 0xFF,
};

/// S03d: "Confirme sua idade" over the home, two toggles ("Tenho 18 anos
/// ou mais", "Pedir PIN ao abrir") and Voltar / Confirmar. Up/Down move
/// between the two rows and the buttons; A or Left/Right turn a row's
/// toggle, Left/Right choose a button. Confirmar does nothing while the
/// 18+ toggle is off (a toast says why); with "Pedir PIN ao abrir" on and
/// no PIN yet it defines one first (S22b).
pub struct AgeScreen {
    home: Home,
    adult: bool,
    ask_pin: bool,
    focus: DialogFocus,
    dirty: bool,
}

impl AgeScreen {
    pub fn new(cx: &mut Cx) -> Self {
        AgeScreen {
            home: Home::under(cx),
            adult: false,
            ask_pin: cx.prefs.adult.pin_on_open && cx.prefs.adult.pin.is_some(),
            focus: DialogFocus::Toggle(0),
            dirty: true,
        }
    }

    fn confirm(&mut self, cx: &mut Cx) -> Nav {
        if !self.adult {
            cx.say(cx.t("player.age.need_18"));
            self.dirty = true;
            return Nav::Stay;
        }
        // A PIN set before: only who entered it may keep or drop it
        // (`--screen s03d` does not get past it).
        if cx.prefs.adult.pin.is_some() && !cx.adult_pin_ok {
            cx.pending = Some(Open::Pin(PinStep::Unlock));
            return Nav::Replace(ScreenId::S22);
        }
        match (self.ask_pin, cx.prefs.adult.pin.clone()) {
            (true, Some(pin)) => unlock(cx, Some(pin)),
            (true, None) => {
                cx.pending = Some(Open::Pin(PinStep::Define(
                    crate::screens::pin::Finish::Unlock,
                )));
                return Nav::Replace(ScreenId::S22b);
            }
            (false, _) => unlock(cx, None),
        }
        Nav::Pop
    }
}

impl Screen for AgeScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S03d
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match (b, self.focus) {
            (Button::B, _) => return Nav::Pop,
            (Button::Up, DialogFocus::Toggle(n)) => {
                self.focus = DialogFocus::Toggle(n.saturating_sub(1))
            }
            (Button::Up, _) => self.focus = DialogFocus::Toggle(1),
            (Button::Down, DialogFocus::Toggle(0)) => self.focus = DialogFocus::Toggle(1),
            (Button::Down, DialogFocus::Toggle(_)) => self.focus = DialogFocus::Action,
            (Button::A | Button::Left | Button::Right, DialogFocus::Toggle(0)) => {
                self.adult = !self.adult
            }
            (Button::A | Button::Left | Button::Right, DialogFocus::Toggle(_)) => {
                self.ask_pin = !self.ask_pin
            }
            (Button::Left, _) => self.focus = DialogFocus::Cancel,
            (Button::Right, _) => self.focus = DialogFocus::Action,
            (Button::A, DialogFocus::Cancel) => return Nav::Pop,
            (Button::A, DialogFocus::Action) => return self.confirm(cx),
            // The terms (S02, page 5) come with Task 18.
            (Button::Y, _) => cx.say(cx.t("player.soon")),
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.home.draw(f, cx)?;
        let adult = cx.t("player.age.adult");
        let ask_pin = cx.t("player.age.pin");
        let back = cx.t("player.hint.back");
        let confirm = cx.t("player.hint.confirm");
        ui::dialog(
            f,
            cx,
            &ui::Dialog {
                icon: Icon::Svg(icons::SHIELD_CHECK),
                tint: AMBER,
                title: &cx.t("player.age.title"),
                text: &cx.t("player.age.text"),
                cancel: &back,
                action: &confirm,
                action_fill: cx.theme.text,
                action_text: Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0xFF,
                },
                hints: AGE_HINTS,
                toggles: &[(&adult, self.adult), (&ask_pin, self.ask_pin)],
            },
            self.focus,
        )?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        AGE_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
        self.home.touch();
    }

    fn playback(&mut self, cx: &Cx) {
        self.home.playback(cx);
        self.dirty |= self.home.dirty();
    }
}
