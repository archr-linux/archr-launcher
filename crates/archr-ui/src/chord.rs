//! L1 and R1 are also the system's hotkey modifiers: input_sense takes a
//! screenshot on L1 + A (`key.hotkey.a` = BTN_TL, `hotkey.screenshot` =
//! BTN_EAST). A shoulder that paged at once changed the screen before the
//! capture (#131). So a shoulder acts when it is let go, or once held past
//! the repeat's delay, and never when another button came while it was
//! down: that press was a hotkey, and it does nothing in the launcher
//! either. Both launchers' input layers use this.
use crate::state::Button;
use std::time::{Duration, Instant};

/// A shoulder held this long acts and starts repeating (the repeat's delay).
pub const HOLD: Duration = Duration::from_millis(300);

/// What a button going down does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Down {
    /// It acts at once (the shoulders are up).
    Act,
    /// A shoulder: it waits for its release or `HOLD`.
    Wait,
    /// A button that came while a shoulder was down: a hotkey chord, so
    /// neither acts.
    Chord,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    button: Button,
    since: Instant,
    /// Another button came: nothing of this hold acts any more.
    chord: bool,
    /// Held past `HOLD`: it acted and repeats.
    acted: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Shoulders {
    held: Option<Held>,
}

impl Shoulders {
    pub fn is_shoulder(button: Button) -> bool {
        matches!(button, Button::L | Button::R)
    }
    /// `button` went down at `now`.
    pub fn down(&mut self, button: Button, now: Instant) -> Down {
        match &mut self.held {
            Some(held) => {
                held.chord = true;
                Down::Chord
            }
            None if Self::is_shoulder(button) => {
                self.held = Some(Held {
                    button,
                    since: now,
                    chord: false,
                    acted: false,
                });
                Down::Wait
            }
            None => Down::Act,
        }
    }
    /// `button` went up: a shoulder let go before `HOLD`, with nothing
    /// else pressed meanwhile, acts now (a tap).
    pub fn up(&mut self, button: Button) -> Option<Button> {
        let held = self.held.filter(|h| h.button == button)?;
        self.held = None;
        (!held.chord && !held.acted).then_some(button)
    }
    /// A shoulder held past `HOLD` alone acts (once; the repeat goes on
    /// from there).
    pub fn due(&mut self, now: Instant) -> Option<Button> {
        let held = self.held.as_mut()?;
        if held.chord || held.acted || now < held.since + HOLD {
            return None;
        }
        held.acted = true;
        Some(held.button)
    }
    /// A chord came while this shoulder repeated: its repeat must stop.
    pub fn chorded(&self) -> bool {
        self.held.is_some_and(|h| h.chord)
    }
    /// Milliseconds until a held shoulder acts; None when none waits.
    pub fn wait_ms(&self, now: Instant) -> Option<u32> {
        let held = self.held.filter(|h| !h.chord && !h.acted)?;
        Some(
            (held.since + HOLD)
                .saturating_duration_since(now)
                .as_millis()
                .clamp(1, 100) as u32,
        )
    }
    /// Held buttons forgotten (a dialog took them, FN came).
    pub fn clear(&mut self) {
        self.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tapped_shoulder_acts_on_release() {
        let now = Instant::now();
        let mut s = Shoulders::default();
        assert_eq!(s.down(Button::L, now), Down::Wait);
        assert_eq!(s.due(now + Duration::from_millis(299)), None);
        assert_eq!(s.up(Button::L), Some(Button::L));
        assert_eq!(s.down(Button::A, now), Down::Act);
    }

    #[test]
    fn a_shoulder_with_another_button_is_a_hotkey_and_acts_never() {
        let now = Instant::now();
        let mut s = Shoulders::default();
        assert_eq!(s.down(Button::L, now), Down::Wait);
        assert_eq!(s.down(Button::A, now), Down::Chord);
        assert_eq!(s.due(now + HOLD), None);
        assert_eq!(s.up(Button::A), None);
        assert_eq!(s.up(Button::L), None);
        assert_eq!(s.down(Button::A, now), Down::Act);
    }

    #[test]
    fn a_held_shoulder_acts_at_the_repeat_delay_once() {
        let now = Instant::now();
        let mut s = Shoulders::default();
        s.down(Button::R, now);
        assert_eq!(s.wait_ms(now), Some(100));
        assert_eq!(s.due(now + HOLD), Some(Button::R));
        assert_eq!(s.due(now + HOLD * 2), None);
        assert_eq!(s.up(Button::R), None, "it acted already");
    }
}
