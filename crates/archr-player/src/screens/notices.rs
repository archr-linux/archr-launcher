//! The transparency notices (`onboarding.js`, `notice`; KPlayer's
//! `show_radio_notice` / `show_iptv_notice`, F004): before Rádio Online
//! (S03a) and IPTV (S03b) a dialog over the home says where the streams
//! come from. KPlayer asked every run; Arch Player asks once per version
//! of the text (owner's decision 2): accepting saves [`NOTICE_VERSION`] in
//! `preferences.json`, and a new text bumps it so everyone is asked again.
//! A accepts and goes on, B goes back to the home with nothing saved, Y
//! opens the terms (S02 at page 2, Task 18; "Em breve" until then).
use crate::app::{Cx, Frame};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::prefs::Prefs;
use crate::screens::home::{Card, Home};
use crate::screens::ui::{self, Icon};
use crate::screens::{self, Open};
use archr_ui::kit::Rgba;

/// The version of the notices' text. Bump it when a notice's text changes
/// in meaning: everyone is asked again.
pub const NOTICE_VERSION: u32 = 1;

/// `controls.js`, `notice` (the mock-up's footer order: A, Y, B).
pub const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.accept"),
    (Hint::Y, "player.hint.terms"),
    (Hint::B, "player.hint.back"),
];

/// A notice asked before a section opens. The 18+ consent (S03c) and the
/// mini-player switch (S03e, S03f) join with Tasks 13 and 15.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Notice {
    /// S03a, before Rádio Online.
    Radio,
    /// S03b, before IPTV.
    Iptv,
}

impl Notice {
    pub fn id(self) -> ScreenId {
        match self {
            Notice::Radio => ScreenId::S03a,
            Notice::Iptv => ScreenId::S03b,
        }
    }

    /// The notice of a screen id.
    pub fn of(id: ScreenId) -> Option<Self> {
        match id {
            ScreenId::S03a => Some(Notice::Radio),
            ScreenId::S03b => Some(Notice::Iptv),
            _ => None,
        }
    }

    /// Where it leads when nobody said (`--screen s03a`, captures).
    pub fn target(self) -> ScreenId {
        match self {
            Notice::Radio => ScreenId::S11a,
            Notice::Iptv => ScreenId::S12a,
        }
    }

    /// The home card of its section: its title, icon and colour.
    fn card(self) -> Card {
        match self {
            Notice::Radio => Card::Radio,
            Notice::Iptv => Card::Iptv,
        }
    }

    fn text_key(self) -> &'static str {
        match self {
            Notice::Radio => "player.notice.radio_text",
            Notice::Iptv => "player.notice.iptv_text",
        }
    }

    fn saved(self, p: &Prefs) -> u32 {
        match self {
            Notice::Radio => p.notice_radio,
            Notice::Iptv => p.notice_iptv,
        }
    }

    /// This text was accepted (an older or newer one is asked again).
    pub fn accepted(self, p: &Prefs) -> bool {
        self.saved(p) == NOTICE_VERSION
    }

    fn accept(self, p: &mut Prefs) {
        match self {
            Notice::Radio => p.notice_radio = NOTICE_VERSION,
            Notice::Iptv => p.notice_iptv = NOTICE_VERSION,
        }
    }
}

/// The way into a section behind a notice: the notice (it leads to `then`
/// once accepted) or, when this text was accepted, `then` itself ("Em
/// breve" while `then` is not built).
pub fn gate(cx: &mut Cx, n: Notice, then: ScreenId) -> Nav {
    if !n.accepted(&cx.prefs) {
        cx.pending = Some(Open::Then(then));
        return Nav::Push(n.id());
    }
    if screens::REGISTERED.contains(&then) {
        Nav::Push(then)
    } else {
        cx.say(cx.t("player.soon"));
        Nav::Stay
    }
}

/// The notice `n`, leading to `then` once accepted.
pub fn notice_screen(cx: &mut Cx, n: Notice, then: ScreenId) -> Box<dyn Screen> {
    Box::new(NoticeScreen {
        notice: n,
        then,
        home: Home::under(cx),
        dirty: true,
    })
}

/// S03a, S03b: the dialog over the home's body.
pub struct NoticeScreen {
    notice: Notice,
    then: ScreenId,
    /// Drawn under the scrim, as the mock-up (its first card focused).
    home: Home,
    dirty: bool,
}

impl Screen for NoticeScreen {
    fn id(&self) -> ScreenId {
        self.notice.id()
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::A => {
                self.notice.accept(&mut cx.prefs);
                cx.save_prefs();
                if screens::REGISTERED.contains(&self.then) {
                    Nav::Replace(self.then)
                } else {
                    cx.say(cx.t("player.soon"));
                    Nav::Pop
                }
            }
            Button::B => Nav::Pop,
            // The terms (S02, page 2) come with Task 18.
            Button::Y => {
                cx.say(cx.t("player.soon"));
                self.dirty = true;
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.home.draw(f, cx)?;
        let card = self.notice.card();
        let back = cx.t("player.hint.back");
        let accept = cx.t("player.hint.accept");
        ui::dialog(
            f,
            cx,
            &ui::Dialog {
                icon: Icon::Svg(card.icon()),
                tint: card.tint(),
                title: &cx.t(card.title_key()),
                text: &cx.t(self.notice.text_key()),
                cancel: &back,
                action: &accept,
                // `.btn.pri`: the text colour, black text.
                action_fill: cx.theme.text,
                action_text: Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0xFF,
                },
                hints: HINTS,
            },
            true,
        )?;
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
        self.home.touch();
    }

    fn playback(&mut self, cx: &Cx) {
        self.home.playback(cx);
        self.dirty |= self.home.dirty();
    }
}
