//! SDL event translation and deterministic held-direction repeat.
use crate::{controllers::Controllers, keyboard::TextKey, state::Button};
use sdl2::{controller::Button as Pad, event::Event, keyboard::Keycode};
use std::time::{Duration, Instant};

/// The launcher button of an event with the default controls.
pub fn map_event(e: &Event) -> Option<Button> {
    crate::pad::Remap::default().map(e)
}

/// A physical keyboard's typing, as the text editor takes it. SDL's text
/// input is `Insert`; KeyDown of Backspace, Delete, Return/Enter, Tab, the
/// arrows, Home, End, PageUp/PageDown and Escape give the matching
/// [`TextKey`] (also on key repeat); Ctrl plus a letter is `Shortcut` with
/// the lowercase letter and never an `Insert`. Shift going down is
/// `Select(true)` and coming up `Select(false)`: the editor keeps the flag
/// and extends its selection on the moves while it is set (arrows, Home and
/// End are the same keys with or without Shift). Anything else is `None`.
pub fn text_event(e: &Event) -> Option<TextKey> {
    use sdl2::keyboard::Mod;
    match e {
        Event::TextInput { text, .. } if !text.is_empty() => Some(TextKey::Insert(text.clone())),
        Event::KeyUp {
            keycode: Some(Keycode::LShift | Keycode::RShift),
            ..
        } => Some(TextKey::Select(false)),
        Event::KeyDown {
            keycode: Some(key),
            keymod,
            repeat,
            ..
        } => {
            if matches!(*key, Keycode::LShift | Keycode::RShift) {
                return (!repeat).then_some(TextKey::Select(true));
            }
            if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) {
                let name = key.name();
                let mut chars = name.chars();
                return match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii_alphabetic() => {
                        Some(TextKey::Shortcut(c.to_ascii_lowercase()))
                    }
                    _ => navigation(*key),
                };
            }
            navigation(*key)
        }
        _ => None,
    }
}
fn navigation(key: Keycode) -> Option<TextKey> {
    Some(match key {
        Keycode::Backspace => TextKey::Backspace,
        Keycode::Delete => TextKey::Delete,
        Keycode::Return | Keycode::KpEnter => TextKey::Enter,
        Keycode::Tab => TextKey::Tab,
        Keycode::Left => TextKey::Left,
        Keycode::Right => TextKey::Right,
        Keycode::Up => TextKey::Up,
        Keycode::Down => TextKey::Down,
        Keycode::Home => TextKey::Home,
        Keycode::End => TextKey::End,
        Keycode::PageUp => TextKey::PageUp,
        Keycode::PageDown => TextKey::PageDown,
        Keycode::Escape => TextKey::Escape,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Key(Keycode),
    ControllerButton(u32, Pad),
    JoystickButton(u32, u8),
    Hat(u32, u8),
    Axis(u32, u8),
}

impl Source {
    /// The SDL instance it comes from; None for the keyboard.
    fn device(self) -> Option<u32> {
        match self {
            Self::Key(_) => None,
            Self::ControllerButton(which, _)
            | Self::JoystickButton(which, _)
            | Self::Hat(which, _)
            | Self::Axis(which, _) => Some(which),
        }
    }
}

#[derive(Default)]
pub struct Repeat {
    held: Option<(Button, Instant)>,
    sources: Vec<(Source, Button)>,
    repeats: u32,
    /// FN (an unmapped raw button) held: L1 and R1 are input_sense's
    /// report shortcut then, never the launcher's.
    modifiers: Vec<(u32, u8)>,
    /// L1 and R1 act on release or once held, never in a hotkey (#131).
    shoulders: crate::chord::Shoulders,
}
impl Repeat {
    pub fn press(&mut self, button: Button, now: Instant) {
        if matches!(
            button,
            Button::Up | Button::Down | Button::L | Button::R | Button::Left | Button::Right
        ) && self.held.map(|(b, _)| b) != Some(button)
        {
            self.held = Some((button, now + Duration::from_millis(300)));
            self.repeats = 0;
        }
    }
    pub fn is_held(&self, button: Button) -> bool {
        self.held.map(|(held, _)| held) == Some(button)
    }
    /// A direction or shoulder is held (its repeat is armed).
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }
    pub fn release(&mut self, button: Button) {
        if self.held.map(|(b, _)| b) == Some(button) {
            self.held = None;
        }
    }
    pub fn clear(&mut self) {
        self.held = None;
        self.sources.clear();
        self.modifiers.clear();
        self.shoulders.clear();
    }
    /// FN went down or up on a pad. Down: that pad's L1 and R1 are dropped,
    /// so neither the page turn repeating nor a later release brings them
    /// back.
    fn modifier(&mut self, key: (u32, u8), down: bool) {
        self.modifiers.retain(|k| *k != key);
        if !down {
            return;
        }
        self.modifiers.push(key);
        // ← and → too, as when they were the shoulders' own buttons.
        let shoulder = |b: &Button| matches!(b.shoulder(), Button::L | Button::R);
        let pad = key.0;
        let before = self.sources.len();
        self.sources
            .retain(|(s, b)| !(shoulder(b) && s.device() == Some(pad)));
        if self.sources.len() != before {
            // A shoulder waiting for its release is FN's now.
            self.shoulders.clear();
        }
        if self.sources.len() != before
            && self.held.is_some_and(|(b, _)| {
                shoulder(&b) && !self.sources.iter().any(|(_, held)| *held == b)
            })
        {
            self.held = None;
        }
    }
    /// L1 or R1 from a pad whose FN is down.
    fn suppressed(&self, source: Source, button: Button) -> bool {
        matches!(button.shoulder(), Button::L | Button::R)
            && source
                .device()
                .is_some_and(|pad| self.modifiers.iter().any(|(m, _)| *m == pad))
    }
    fn event(&mut self, event: &Event, mut button: Option<Button>, now: Instant) -> Option<Button> {
        let (source, axis) = match *event {
            Event::KeyDown {
                keycode: Some(key),
                repeat: false,
                ..
            }
            | Event::KeyUp {
                keycode: Some(key), ..
            } => (Source::Key(key), None),
            Event::ControllerButtonDown { which, button, .. }
            | Event::ControllerButtonUp { which, button, .. } => {
                (Source::ControllerButton(which, button), None)
            }
            Event::JoyButtonDown {
                which, button_idx, ..
            }
            | Event::JoyButtonUp {
                which, button_idx, ..
            } => (Source::JoystickButton(which, button_idx), None),
            Event::JoyHatMotion { which, hat_idx, .. } => (Source::Hat(which, hat_idx), None),
            Event::JoyAxisMotion {
                which,
                axis_idx,
                value,
                ..
            } => (Source::Axis(which, axis_idx), Some(value)),
            Event::ControllerAxisMotion {
                which, axis, value, ..
            } => (Source::Axis(which, axis as u8), Some(value)),
            _ => return None,
        };
        let previous = self.sources.iter().position(|(s, _)| *s == source);
        if matches!(
            event,
            Event::KeyUp { .. } | Event::ControllerButtonUp { .. } | Event::JoyButtonUp { .. }
        ) {
            button = None;
        }
        if let Some(value) = axis {
            let magnitude = value.unsigned_abs();
            // Enter above 60%; retain the same direction down to 40%.
            if magnitude < 13107
                || (magnitude <= 19660 && previous.map(|i| self.sources[i].1) != button)
            {
                button = None;
            }
        }
        if previous.map(|i| self.sources[i].1) == button {
            return None;
        }
        let mut tap = None;
        if let Some(index) = previous {
            let (_, old) = self.sources.remove(index);
            if !self.sources.iter().any(|(_, b)| *b == old) {
                self.release(old);
                tap = self.shoulders.up(old);
                if self.held.is_none() {
                    if let Some((_, remaining)) = self.sources.iter().rev().find(|(_, b)| {
                        matches!(
                            b.shoulder(),
                            Button::Up | Button::Down | Button::L | Button::R
                        )
                    }) {
                        self.press(*remaining, now);
                    }
                }
            }
        }
        let Some(button) = button else {
            return tap;
        };
        if self.suppressed(source, button) {
            return tap;
        }
        let duplicate = self.sources.iter().any(|(_, b)| *b == button);
        self.sources.push((source, button));
        if duplicate {
            return tap;
        }
        match self.shoulders.down(button, now) {
            crate::chord::Down::Act => {}
            crate::chord::Down::Wait => return tap,
            crate::chord::Down::Chord => {
                // A shoulder repeating stops: the chord was a hotkey.
                if self
                    .held
                    .is_some_and(|(b, _)| crate::chord::Shoulders::is_shoulder(b))
                {
                    self.held = None;
                }
                return tap;
            }
        }
        self.press(button, now);
        Some(button)
    }
    pub fn poll(&mut self, now: Instant) -> Option<Button> {
        // A shoulder held alone acts at the repeat's delay, then repeats.
        if let Some(button) = self.shoulders.due(now) {
            self.held = Some((button, now + Duration::from_millis(80)));
            self.repeats = 1;
            return Some(button);
        }
        let (button, deadline) = self.held?;
        if now < deadline {
            return None;
        }
        self.held = Some((button, now + Duration::from_millis(80)));
        self.repeats += 1;
        Some(button)
    }
    /// Repeats of the held button so far: 0 for its press, 1 for the first
    /// repeat (300 ms in), then one every 80 ms.
    pub fn repeats(&self) -> u32 {
        self.repeats
    }
    pub fn wait_ms(&self, now: Instant) -> u32 {
        let held = self
            .held
            .map(|(_, deadline)| {
                deadline
                    .saturating_duration_since(now)
                    .as_millis()
                    .clamp(1, 100) as u32
            })
            .unwrap_or(100);
        held.min(self.shoulders.wait_ms(now).unwrap_or(u32::MAX))
    }
}

pub fn button_event(
    event: &Event,
    controllers: &Controllers,
    repeat: &mut Repeat,
) -> Option<Button> {
    if let Some((key, down)) = controllers.modifier(event) {
        repeat.modifier(key, down);
        return None;
    }
    repeat.event(event, controllers.read(event)?, Instant::now())
}

/// SDL instance identity and stream kind, shared by routing and translation.
pub(crate) fn device_event(event: &Event) -> Option<(u32, bool)> {
    match *event {
        Event::JoyButtonDown { which, .. }
        | Event::JoyButtonUp { which, .. }
        | Event::JoyHatMotion { which, .. }
        | Event::JoyAxisMotion { which, .. } => Some((which, true)),
        Event::ControllerButtonDown { which, .. }
        | Event::ControllerButtonUp { which, .. }
        | Event::ControllerAxisMotion { which, .. } => Some((which, false)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdl2::joystick::HatState;

    #[test]
    fn native_stick_navigates_and_repeats_like_dpad() {
        use sdl2::controller::Axis::{LeftX, LeftY};
        for (axis_id, value, button) in [
            (LeftX, -32768, Button::Left),
            (LeftX, 32767, Button::Right),
            (LeftY, -32768, Button::Up),
            (LeftY, 32767, Button::Down),
        ] {
            let now = Instant::now();
            let mut repeat = Repeat::default();
            let event = axis(axis_id, value);
            assert_eq!(repeat.event(&event, map_event(&event), now), Some(button));
            assert_eq!(repeat.poll(now + Duration::from_millis(299)), None);
            assert_eq!(repeat.poll(now + Duration::from_millis(300)), Some(button));
            assert_eq!(repeat.poll(now + Duration::from_millis(379)), None);
            assert_eq!(repeat.poll(now + Duration::from_millis(380)), Some(button));
            let centered = axis(axis_id, 0);
            assert_eq!(repeat.event(&centered, None, now), None);
            assert_eq!(repeat.poll(now + Duration::from_secs(1)), None);
        }
    }

    #[test]
    fn l1_and_r1_wait_while_fn_is_held() {
        let shoulder = |button, down| {
            if down {
                Event::ControllerButtonDown {
                    timestamp: 0,
                    which: 1,
                    button,
                }
            } else {
                Event::ControllerButtonUp {
                    timestamp: 0,
                    which: 1,
                    button,
                }
            }
        };
        let now = Instant::now();
        let mut repeat = Repeat::default();
        // L1 held, waiting for its release, when FN comes: it never acts.
        let l1 = shoulder(Pad::LeftShoulder, true);
        assert_eq!(repeat.event(&l1, map_event(&l1), now), None);
        repeat.modifier((1, 10), true);
        assert_eq!(repeat.poll(now + Duration::from_secs(1)), None);
        // R1 pressed with FN held: nothing, now or repeating.
        let r1 = shoulder(Pad::RightShoulder, true);
        assert_eq!(repeat.event(&r1, map_event(&r1), now), None);
        assert_eq!(repeat.poll(now + Duration::from_secs(2)), None);
        // Other buttons still work.
        let a = shoulder(Pad::A, true);
        assert_eq!(repeat.event(&a, map_event(&a), now), Some(Button::A));
        // All let go, FN up: R1 pages again.
        for (pad, _) in [(Pad::LeftShoulder, 0), (Pad::RightShoulder, 0), (Pad::A, 0)] {
            let up = shoulder(pad, false);
            repeat.event(&up, map_event(&up), now);
        }
        repeat.modifier((1, 10), false);
        assert_eq!(repeat.event(&r1, map_event(&r1), now), None);
        let up = shoulder(Pad::RightShoulder, false);
        assert_eq!(repeat.event(&up, map_event(&up), now), Some(Button::R));
    }

    fn shoulder(which: u32, button: Pad, down: bool) -> Event {
        if down {
            Event::ControllerButtonDown {
                timestamp: 0,
                which,
                button,
            }
        } else {
            Event::ControllerButtonUp {
                timestamp: 0,
                which,
                button,
            }
        }
    }

    #[test]
    fn releasing_l1_does_not_rearm_r1_while_fn_is_held() {
        let now = Instant::now();
        let mut repeat = Repeat::default();
        for event in [
            shoulder(1, Pad::LeftShoulder, true),
            shoulder(1, Pad::RightShoulder, true),
        ] {
            repeat.event(&event, map_event(&event), now);
        }
        repeat.modifier((1, 10), true);
        let up = shoulder(1, Pad::LeftShoulder, false);
        assert_eq!(repeat.event(&up, map_event(&up), now), None);
        assert_eq!(repeat.poll(now + Duration::from_secs(1)), None);
        assert_eq!(repeat.poll(now + Duration::from_secs(2)), None);
    }

    #[test]
    fn fn_on_one_pad_leaves_another_pads_shoulders_alone() {
        let now = Instant::now();
        let mut repeat = Repeat::default();
        repeat.modifier((1, 10), true);
        let r1 = shoulder(2, Pad::RightShoulder, true);
        assert_eq!(repeat.event(&r1, map_event(&r1), now), None);
        let l1 = shoulder(1, Pad::LeftShoulder, true);
        assert_eq!(repeat.event(&l1, map_event(&l1), now), None);
        let up = shoulder(2, Pad::RightShoulder, false);
        assert_eq!(repeat.event(&up, map_event(&up), now), Some(Button::R));
    }

    /// #131: L1 + A is the system's screenshot; L1 must not page first.
    #[test]
    fn a_tapped_l1_acts_on_its_release() {
        let now = Instant::now();
        let mut repeat = Repeat::default();
        let down = shoulder(1, Pad::LeftShoulder, true);
        assert_eq!(repeat.event(&down, map_event(&down), now), None);
        assert_eq!(repeat.poll(now + Duration::from_millis(299)), None);
        let up = shoulder(1, Pad::LeftShoulder, false);
        let later = now + Duration::from_millis(120);
        assert_eq!(repeat.event(&up, map_event(&up), later), Some(Button::L));
        assert_eq!(repeat.poll(now + Duration::from_secs(1)), None);
    }

    #[test]
    fn l1_with_a_is_a_hotkey_and_neither_acts() {
        let now = Instant::now();
        let mut repeat = Repeat::default();
        for (pad, down) in [
            (Pad::LeftShoulder, true),
            (Pad::A, true),
            (Pad::A, false),
            (Pad::LeftShoulder, false),
        ] {
            let event = shoulder(1, pad, down);
            assert_eq!(
                repeat.event(&event, map_event(&event), now),
                None,
                "{pad:?} {down}"
            );
            assert_eq!(repeat.poll(now + Duration::from_millis(200)), None);
        }
        // Held as long as the hotkey wanted, still nothing.
        assert_eq!(repeat.poll(now + Duration::from_secs(1)), None);
        // Afterwards A acts again.
        let a = shoulder(1, Pad::A, true);
        assert_eq!(repeat.event(&a, map_event(&a), now), Some(Button::A));
    }

    #[test]
    fn a_held_l1_repeats_from_the_repeat_delay_as_before() {
        let now = Instant::now();
        let mut repeat = Repeat::default();
        let down = shoulder(1, Pad::LeftShoulder, true);
        assert_eq!(repeat.event(&down, map_event(&down), now), None);
        assert_eq!(repeat.wait_ms(now), 100);
        assert_eq!(repeat.poll(now + Duration::from_millis(299)), None);
        let at = now + Duration::from_millis(300);
        assert_eq!(repeat.poll(at), Some(Button::L));
        assert!(repeat.is_held(Button::L));
        assert_eq!(repeat.poll(at + Duration::from_millis(79)), None);
        assert_eq!(repeat.poll(at + Duration::from_millis(80)), Some(Button::L));
        assert_eq!(
            repeat.poll(at + Duration::from_millis(160)),
            Some(Button::L)
        );
        // Let go after repeating: no extra step.
        let up = shoulder(1, Pad::LeftShoulder, false);
        assert_eq!(repeat.event(&up, map_event(&up), at), None);
        assert_eq!(repeat.poll(at + Duration::from_secs(1)), None);
    }

    fn axis(axis: sdl2::controller::Axis, value: i16) -> Event {
        Event::ControllerAxisMotion {
            timestamp: 0,
            which: 1,
            axis,
            value,
        }
    }

    #[test]
    fn remaining_direction_repeats_after_either_source_is_released() {
        use sdl2::controller::Axis::{LeftX, LeftY};
        for (axis_id, pad, buttons) in [
            (LeftY, Pad::DPadDown, [Button::Up, Button::Down]),
            (LeftX, Pad::DPadDown, [Button::Left, Button::Down]),
            (LeftY, Pad::DPadRight, [Button::Up, Button::Right]),
        ] {
            for stick_first in [false, true] {
                for release_active in [false, true] {
                    let now = Instant::now();
                    let mut repeat = Repeat::default();
                    let pressed = [
                        axis(axis_id, -32768),
                        Event::ControllerButtonDown {
                            timestamp: 0,
                            which: 1,
                            button: pad,
                        },
                    ];
                    let released = [
                        axis(axis_id, 0),
                        Event::ControllerButtonUp {
                            timestamp: 0,
                            which: 1,
                            button: pad,
                        },
                    ];
                    let first = usize::from(!stick_first);
                    let second = 1 - first;
                    for (index, elapsed) in [(first, 0), (second, 100)] {
                        let event = &pressed[index];
                        let button = map_event(event);
                        assert_eq!(
                            repeat.event(event, button, now + Duration::from_millis(elapsed)),
                            Some(buttons[index])
                        );
                    }
                    let released_index = if release_active { second } else { first };
                    let remaining = 1 - released_index;
                    let release_time = now + Duration::from_millis(200);
                    let event = &released[released_index];
                    assert_eq!(repeat.event(event, map_event(event), release_time), None);
                    // Resumed input gets 300 ms; untouched active input keeps its deadline.
                    let deadline =
                        now + Duration::from_millis(if release_active { 500 } else { 400 });
                    let expected = Some(buttons[remaining]);
                    assert_eq!(repeat.poll(deadline - Duration::from_millis(1)), None);
                    assert_eq!(repeat.poll(deadline), expected);
                    assert_eq!(repeat.poll(deadline + Duration::from_millis(79)), None);
                    assert_eq!(repeat.poll(deadline + Duration::from_millis(80)), expected);
                    let event = &released[remaining];
                    assert_eq!(repeat.event(event, map_event(event), deadline), None);
                    assert_eq!(repeat.poll(deadline + Duration::from_secs(1)), None);
                }
            }
        }
    }

    #[test]
    fn stick_hysteresis_rearms_only_below_forty_percent() {
        let now = Instant::now();
        let mut repeat = Repeat::default();
        for (value, expected) in [
            (0, None),
            (-19660, None),
            (-19661, Some(Button::Up)),
            (-18000, None),
            (-13107, None),
            (-13106, None),
            (-19000, None),
            (-32768, Some(Button::Up)),
            (32767, Some(Button::Down)),
            (0, None),
        ] {
            let event = axis(sdl2::controller::Axis::LeftY, value);
            assert_eq!(
                repeat.event(&event, map_event(&event), now),
                expected,
                "value={value}"
            );
        }
        assert_eq!(repeat.poll(now + Duration::from_secs(1)), None);
    }

    #[test]
    fn hat_and_axis_share_one_press_and_repeat_deadline() {
        for axis_first in [false, true] {
            let now = Instant::now();
            let mut repeat = Repeat::default();
            let stick = Event::JoyAxisMotion {
                timestamp: 0,
                which: 1,
                axis_idx: 1,
                value: -32768,
            };
            let hat = Event::JoyHatMotion {
                timestamp: 0,
                which: 1,
                hat_idx: 0,
                state: HatState::Up,
            };
            let events = if axis_first {
                [&stick, &hat]
            } else {
                [&hat, &stick]
            };
            assert_eq!(
                repeat.event(events[0], map_event(events[0]), now),
                Some(Button::Up)
            );
            assert_eq!(
                repeat.event(
                    events[1],
                    map_event(events[1]),
                    now + Duration::from_millis(100)
                ),
                None
            );
            let centered = Event::JoyHatMotion {
                timestamp: 0,
                which: 1,
                hat_idx: 0,
                state: HatState::Centered,
            };
            assert_eq!(repeat.event(&centered, None, now), None);
            for axis_id in [
                sdl2::controller::Axis::LeftX,
                sdl2::controller::Axis::RightY,
            ] {
                let event = axis(axis_id, 0);
                assert_eq!(repeat.event(&event, map_event(&event), now), None);
            }
            assert_eq!(repeat.poll(now + Duration::from_millis(299)), None);
            assert_eq!(
                repeat.poll(now + Duration::from_millis(300)),
                Some(Button::Up)
            );
            let centered = Event::JoyAxisMotion {
                timestamp: 0,
                which: 1,
                axis_idx: 1,
                value: 0,
            };
            assert_eq!(repeat.event(&centered, None, now), None);
            assert_eq!(repeat.poll(now + Duration::from_secs(1)), None);
        }
    }
}
