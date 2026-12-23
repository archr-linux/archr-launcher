use archr_ui::{
    input::text_event,
    keyboard::{Key, Keyboard, Mode, TextKey},
    state::Button,
};
use sdl2::{
    event::Event,
    keyboard::{Keycode, Mod},
};

/// Moves the focus onto `target` with the pad's directions only.
fn goto(kb: &mut Keyboard, target: Key) {
    for row in 0..kb.rows().len() {
        for column in 0..kb.rows()[row].len() {
            if kb.rows()[row][column] != target {
                continue;
            }
            while kb.selected().0 != row {
                assert_eq!(kb.key(Button::Down), None);
            }
            while kb.selected().1 != column {
                assert_eq!(kb.key(Button::Right), None);
            }
            return;
        }
    }
    panic!("key {target:?} not on this layer");
}
fn down(key: Keycode, keymod: Mod) -> Event {
    Event::KeyDown {
        timestamp: 0,
        window_id: 0,
        keycode: Some(key),
        scancode: None,
        keymod,
        repeat: false,
    }
}

#[test]
fn code_keyboard_types_symbol_layer() {
    let mut kb = Keyboard::new(Mode::Code, String::new());
    goto(&mut kb, Key::Layer(1, "#+="));
    assert_eq!(kb.key(Button::A), None);
    for sym in [
        "$", "{", "}", "[", "]", "|", "&", ";", "<", ">", "\"", "'", "`", "~", "\\", "/", "=", "-",
        "_",
    ] {
        goto(&mut kb, Key::Char(sym));
        assert_eq!(
            kb.key(Button::A),
            Some(TextKey::Insert(sym.into())),
            "{sym}"
        );
    }
    goto(&mut kb, Key::Char("$"));
    assert_eq!(kb.key(Button::A), Some(TextKey::Insert("$".into())));
    // Back to letters; shift gives one capital.
    goto(&mut kb, Key::Layer(0, "ABC"));
    kb.key(Button::A);
    goto(&mut kb, Key::Shift);
    assert_eq!(kb.key(Button::A), None);
    goto(&mut kb, Key::Char("q"));
    assert_eq!(kb.key(Button::A), Some(TextKey::Insert("Q".into())));
    assert_eq!(kb.key(Button::A), Some(TextKey::Insert("q".into())));
}

#[test]
fn code_keyboard_enter_and_backspace() {
    let mut kb = Keyboard::new(Mode::Code, String::new());
    let bottom: Vec<Key> = kb.rows()[4].to_vec();
    assert_eq!(bottom.len(), 9);
    goto(&mut kb, Key::Char("⏎"));
    assert_eq!(kb.key(Button::A), Some(TextKey::Enter));
    goto(&mut kb, Key::Back);
    assert_eq!(kb.key(Button::A), Some(TextKey::Backspace));
    assert_eq!(kb.key(Button::Y), Some(TextKey::Backspace));
    goto(&mut kb, Key::Char("Tab"));
    assert_eq!(kb.key(Button::A), Some(TextKey::Tab));
    goto(&mut kb, Key::Char("←"));
    assert_eq!(kb.key(Button::A), Some(TextKey::Left));
    goto(&mut kb, Key::Char("→"));
    assert_eq!(kb.key(Button::A), Some(TextKey::Right));
    goto(&mut kb, Key::Space);
    assert_eq!(kb.key(Button::A), Some(TextKey::Insert(" ".into())));
    goto(&mut kb, Key::Submit);
    assert_eq!(kb.key(Button::A), Some(TextKey::Escape));
}

#[test]
fn key_is_code_only() {
    let mut kb = Keyboard::new(Mode::FileName, String::new());
    assert_eq!(kb.key(Button::A), None);
    assert_eq!(kb.key(Button::Y), None);
}

#[test]
fn text_event_ctrl_s() {
    let ctrl = down(Keycode::S, Mod::LCTRLMOD);
    assert_eq!(text_event(&ctrl), Some(TextKey::Shortcut('s')));
    let ctrl_shift = down(Keycode::Q, Mod::RCTRLMOD | Mod::LSHIFTMOD);
    assert_eq!(text_event(&ctrl_shift), Some(TextKey::Shortcut('q')));
    // Ctrl+1 is not a shortcut and not an Insert.
    assert_eq!(text_event(&down(Keycode::Num1, Mod::LCTRLMOD)), None);
    // Without Ctrl a letter's KeyDown is nothing: SDL's TextInput types it.
    assert_eq!(text_event(&down(Keycode::S, Mod::NOMOD)), None);
}

#[test]
fn text_event_textinput() {
    let e = Event::TextInput {
        timestamp: 0,
        window_id: 0,
        text: "ç".into(),
    };
    assert_eq!(text_event(&e), Some(TextKey::Insert("ç".into())));
}

#[test]
fn text_event_editing_keys_and_shift() {
    for (key, want) in [
        (Keycode::Backspace, TextKey::Backspace),
        (Keycode::Delete, TextKey::Delete),
        (Keycode::Return, TextKey::Enter),
        (Keycode::KpEnter, TextKey::Enter),
        (Keycode::Tab, TextKey::Tab),
        (Keycode::Left, TextKey::Left),
        (Keycode::Right, TextKey::Right),
        (Keycode::Up, TextKey::Up),
        (Keycode::Down, TextKey::Down),
        (Keycode::Home, TextKey::Home),
        (Keycode::End, TextKey::End),
        (Keycode::PageUp, TextKey::PageUp),
        (Keycode::PageDown, TextKey::PageDown),
        (Keycode::Escape, TextKey::Escape),
    ] {
        assert_eq!(text_event(&down(key, Mod::NOMOD)), Some(want.clone()));
        // Shift held: the same key; the editor reads the Select flag.
        assert_eq!(text_event(&down(key, Mod::LSHIFTMOD)), Some(want));
    }
    assert_eq!(
        text_event(&down(Keycode::LShift, Mod::LSHIFTMOD)),
        Some(TextKey::Select(true))
    );
    let up = Event::KeyUp {
        timestamp: 0,
        window_id: 0,
        keycode: Some(Keycode::RShift),
        scancode: None,
        keymod: Mod::NOMOD,
        repeat: false,
    };
    assert_eq!(text_event(&up), Some(TextKey::Select(false)));
}
