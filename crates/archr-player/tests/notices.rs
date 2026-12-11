//! The transparency notices before Rádio Online and IPTV (S03a, S03b;
//! F004): drawn over the home, asked once per version of their text
//! (owner's decision 2; KPlayer asked every run), A accepts and saves, B
//! goes back home with nothing saved, Y the terms (S02, Task 18).
use archr_player::app::Cx;
use archr_player::nav::{Button, Hint, Nav, ScreenId, Stack};
use archr_player::prefs::{Prefs, PREFS_PATH};
use archr_player::screens::home::{Card, CARDS};
use archr_player::screens::notices::{gate, notice_screen, Notice, NOTICE_VERSION};
use archr_player::screens::{self, stack_on};

/// A fixture context whose files go to a temp dir.
fn cx_in(dir: &std::path::Path) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx
}

/// The home at the root with `card` focused (3x2 grid, 640x480).
fn home_on(cx: &mut Cx, card: Card) -> Stack {
    let mut stack = stack_on(ScreenId::S06a, cx);
    let at = CARDS.iter().position(|c| *c == card).unwrap();
    if at >= 3 {
        press(&mut stack, cx, Button::Down);
    }
    for _ in 0..at % 3 {
        press(&mut stack, cx, Button::Right);
    }
    stack
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx| screens::build(id, cx))
}

fn saved(dir: &std::path::Path) -> Prefs {
    Prefs::load(&dir.join(PREFS_PATH.trim_start_matches('/')))
}

/// A on `card` the first time: its notice; A there saves the version and
/// goes on (to its screen once built, "Em breve" back on the home until
/// then); A on the card again: no notice.
fn card_asks_first_time_only(card: Card, notice: ScreenId, target: ScreenId) {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut stack = home_on(&mut cx, card);
    assert!(press(&mut stack, &mut cx, Button::A));
    assert_eq!(stack.top_id(), notice, "asked the first time");
    assert_eq!(stack.depth(), 2, "over the home");
    assert!(press(&mut stack, &mut cx, Button::A));
    let version = |p: &Prefs| match card {
        Card::Radio => p.notice_radio,
        _ => p.notice_iptv,
    };
    assert_eq!(version(&cx.prefs), NOTICE_VERSION);
    assert_eq!(version(&saved(dir.path())), NOTICE_VERSION, "on disk");
    if screens::REGISTERED.contains(&target) {
        assert_eq!(stack.top_id(), target, "the notice gave way to it");
        assert_eq!(stack.depth(), 2);
        assert!(press(&mut stack, &mut cx, Button::B));
    } else {
        assert_eq!(stack.top_id(), ScreenId::S06a);
        assert_eq!(cx.toast.as_ref().unwrap().text, "Em breve");
    }
    assert_eq!(stack.top_id(), ScreenId::S06a);
    cx.toast = None;
    press(&mut stack, &mut cx, Button::A);
    assert_ne!(stack.top_id(), notice, "not asked again");
    // Nor in the next run (the file read back).
    let mut cx = cx_in(dir.path());
    cx.prefs = saved(dir.path());
    let mut stack = home_on(&mut cx, card);
    press(&mut stack, &mut cx, Button::A);
    assert_ne!(stack.top_id(), notice, "not asked in the next run");
}

#[test]
fn radio_card_asks_first_time_only() {
    card_asks_first_time_only(Card::Radio, ScreenId::S03a, ScreenId::S11a);
}

#[test]
fn iptv_card_asks_first_time_only() {
    card_asks_first_time_only(Card::Iptv, ScreenId::S03b, ScreenId::S12a);
}

#[test]
fn b_on_notice_returns_home_nothing_saved() {
    for (card, notice) in [(Card::Radio, ScreenId::S03a), (Card::Iptv, ScreenId::S03b)] {
        let dir = tempfile::tempdir().unwrap();
        let mut cx = cx_in(dir.path());
        let mut stack = home_on(&mut cx, card);
        press(&mut stack, &mut cx, Button::A);
        assert_eq!(stack.top_id(), notice);
        assert!(press(&mut stack, &mut cx, Button::B), "the app stays");
        assert_eq!(stack.top_id(), ScreenId::S06a);
        assert_eq!(stack.depth(), 1);
        assert_eq!(cx.prefs, Prefs::default(), "{card:?}: nothing accepted");
        assert!(
            !dir.path().join(PREFS_PATH.trim_start_matches('/')).exists(),
            "{card:?}: nothing written"
        );
        // Asked again.
        press(&mut stack, &mut cx, Button::A);
        assert_eq!(stack.top_id(), notice);
    }
}

#[test]
fn new_notice_version_asks_again() {
    assert_eq!(NOTICE_VERSION, 1);
    let mut cx = Cx::fixture(640, 480);
    // Accepted an older text (0 = never): asked.
    cx.prefs.notice_radio = 0;
    cx.prefs.notice_iptv = 0;
    assert!(matches!(
        gate(&mut cx, Notice::Radio, ScreenId::S11a),
        Nav::Push(ScreenId::S03a)
    ));
    assert!(matches!(
        gate(&mut cx, Notice::Iptv, ScreenId::S12a),
        Nav::Push(ScreenId::S03b)
    ));
    // The text accepted is this one: not asked.
    cx.prefs.notice_radio = NOTICE_VERSION;
    cx.prefs.notice_iptv = NOTICE_VERSION;
    assert!(!matches!(
        gate(&mut cx, Notice::Radio, ScreenId::S11a),
        Nav::Push(ScreenId::S03a)
    ));
    assert!(!matches!(
        gate(&mut cx, Notice::Iptv, ScreenId::S12a),
        Nav::Push(ScreenId::S03b)
    ));
    // A text newer than this build knows (a downgrade): asked, it is not
    // the text shown.
    cx.prefs.notice_radio = NOTICE_VERSION + 1;
    assert!(matches!(
        gate(&mut cx, Notice::Radio, ScreenId::S11a),
        Nav::Push(ScreenId::S03a)
    ));
}

#[test]
fn y_on_notice_opens_the_terms() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut screen = notice_screen(&mut cx, Notice::Radio, ScreenId::S11a);
    // F003: S02 on Transparência (Task 18).
    assert!(matches!(
        screen.input(Button::Y, &mut cx),
        Nav::Push(ScreenId::S02)
    ));
    assert!(cx.toast.is_none(), "no Em breve");
    assert_eq!(cx.prefs, Prefs::default(), "nothing accepted");
    // Other buttons do nothing.
    cx.toast = None;
    for b in [
        Button::X,
        Button::Up,
        Button::Left,
        Button::Start,
        Button::Select,
    ] {
        assert!(matches!(screen.input(b, &mut cx), Nav::Stay), "{b:?}");
    }
    assert_eq!(cx.prefs, Prefs::default());
}

#[test]
fn notice_hints_follow_controls_js() {
    // controls.js `notice`: A Aceitar, B Voltar, Y Termos; the mock-up's
    // footer order is A, Y, B.
    let mut cx = Cx::fixture(640, 480);
    for (n, id) in [
        (Notice::Radio, ScreenId::S03a),
        (Notice::Iptv, ScreenId::S03b),
    ] {
        let screen = notice_screen(&mut cx, n, ScreenId::S06a);
        assert_eq!(screen.id(), id);
        let hints: Vec<(Hint, String)> =
            screen.hints().iter().map(|(h, k)| (*h, cx.t(k))).collect();
        assert_eq!(
            hints,
            [
                (Hint::A, "Aceitar".to_owned()),
                (Hint::Y, "Termos".to_owned()),
                (Hint::B, "Voltar".to_owned()),
            ]
        );
    }
}

#[test]
fn notice_codes_and_slugs_are_the_mockups() {
    assert_eq!(ScreenId::parse("s03a"), Some(ScreenId::S03a));
    assert_eq!(ScreenId::S03a.slug(), "s03a-aviso-radio");
    assert_eq!(ScreenId::S03b.slug(), "s03b-aviso-iptv");
    assert!(screens::REGISTERED.contains(&ScreenId::S03a));
    assert!(screens::REGISTERED.contains(&ScreenId::S03b));
}

#[test]
fn notice_texts_in_every_language() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
    for lang in ["en", "es", "pt_BR", "ru", "de", "zh_CN"] {
        let text = std::fs::read_to_string(root.join(format!("{lang}.toml"))).unwrap();
        for key in [
            "player.notice.radio_text",
            "player.notice.iptv_text",
            "player.hint.accept",
            "player.hint.terms",
        ] {
            assert!(text.contains(&format!("\"{key}\" = ")), "{lang}: {key}");
        }
    }
}

#[test]
fn dialog_text_wraps_words_and_chinese_characters() {
    use archr_player::screens::ui::wrap_with;
    // 10 px a character.
    let measure = |s: &str| s.chars().count() as i32 * 10;
    assert_eq!(
        wrap_with("um dois tres quatro", 90, 5, measure),
        ["um dois", "tres", "quatro"]
    );
    // The last line allowed holds the rest.
    assert_eq!(
        wrap_with("um dois tres quatro", 90, 2, measure),
        ["um dois", "tres quatro"]
    );
    // No spaces in Chinese: it breaks between characters, never before
    // a closing mark.
    assert_eq!(
        wrap_with("电视台发布的免费频道。你添加的列表", 60, 5, measure),
        ["电视台发布的", "免费频道。你", "添加的列表"]
    );
    assert_eq!(
        wrap_with("电视台发布的。免费", 60, 5, measure),
        ["电视台发布", "的。免费"]
    );
    // Mixed: a Latin word stays whole, the space before it kept.
    assert_eq!(
        wrap_with("目录 Radio Browser。Arch", 100, 5, measure),
        ["目录 Radio", "Browser。", "Arch"]
    );
    assert!(wrap_with("", 100, 5, measure).is_empty());
}
