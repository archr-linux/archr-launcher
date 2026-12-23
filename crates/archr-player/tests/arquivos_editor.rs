//! Arquivos' text editor (S40h), its find/replace bar (S40q) and the
//! system-config warning (S40m), driven with buttons, the code keyboard and
//! a physical keyboard's keys on a temp tree standing for the console's
//! file system (`Cx::root`). Nothing here touches a path outside it.
use archr_player::app::Cx;
use archr_player::arquivos::{Arquivos, EditorScreen, WarnScreen};
use archr_player::files::text::Pos;
use archr_player::nav::{Button, Nav, Screen, ScreenId, Trigger};
use archr_player::screens::{self, Open, REGISTERED};
use archr_ui::keyboard::TextKey;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const SCRIPT: &str = "/storage/roms/ports/cuphead/start.sh";
const CONFIG: &str = "/storage/.config/retroarch/retroarch.cfg";
const LINES: &str =
    "#!/bin/bash\n# Cuphead\nGAMEDIR=\"/roms/ports/cuphead\"\ncd \"$GAMEDIR\"\n./run\n";

fn write(p: &Path, data: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

fn world() -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    write(&cx.at(SCRIPT), LINES.as_bytes());
    write(
        &cx.at(CONFIG),
        b"video_driver = \"gl\"\naudio_latency = \"64\"\n",
    );
    fs::create_dir_all(cx.at("/storage/roms/snes")).unwrap();
    (dir, cx)
}

fn shared(cx: &Cx) -> Rc<RefCell<Arquivos>> {
    Arquivos::open(cx, false).shared()
}

fn settle(s: &mut dyn Screen, cx: &mut Cx) -> Nav {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let nav = s.poll(cx);
        if !matches!(nav, Nav::Stay) {
            return nav;
        }
        if !s.loading() || Instant::now() >= until {
            return nav;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The editor on `path` (a console path), loaded.
fn editor(cx: &mut Cx, path: &str) -> (Rc<RefCell<Arquivos>>, EditorScreen) {
    let a = shared(cx);
    let real = cx.at(path);
    assert_eq!(a.borrow_mut().edit(real), ScreenId::S40h);
    let mut e = EditorScreen::on(Rc::clone(&a));
    assert!(matches!(settle(&mut e, cx), Nav::Stay));
    assert!(!e.loading());
    (a, e)
}

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

fn read(cx: &Cx, path: &str) -> String {
    fs::read_to_string(cx.at(path)).unwrap()
}

fn key(e: &mut EditorScreen, cx: &mut Cx, k: TextKey) -> Nav {
    let nav = e.text(k, cx);
    if !matches!(nav, Nav::Stay) {
        return nav;
    }
    settle(e, cx)
}

fn press(e: &mut dyn Screen, cx: &mut Cx, b: Button) -> Nav {
    let nav = e.input(b, cx);
    if !matches!(nav, Nav::Stay) {
        return nav;
    }
    settle(e, cx)
}

fn pos(line: usize, col: usize) -> Pos {
    Pos { line, col }
}

#[test]
fn registered() {
    for id in [ScreenId::S40h, ScreenId::S40m, ScreenId::S40q] {
        assert!(REGISTERED.contains(&id), "{id:?}");
    }
}

#[test]
fn dpad_moves_caret_l2_extends_selection() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    assert_eq!(e.cursor(), pos(0, 0));
    press(&mut e, &mut cx, Button::Down);
    press(&mut e, &mut cx, Button::Right);
    assert_eq!(e.cursor(), pos(1, 1));
    assert_eq!(e.selection(), None);
    // L2 held: the moves extend the selection.
    e.trigger(Trigger::L2, &mut cx);
    for _ in 0..3 {
        press(&mut e, &mut cx, Button::Right);
    }
    assert_eq!(e.selection(), Some((pos(1, 1), pos(1, 4))));
    assert!(
        e.status(&cx).contains("3 selecionados"),
        "{}",
        e.status(&cx)
    );
    // Let go: a plain move collapses it.
    e.trigger_up(Trigger::L2, &mut cx);
    press(&mut e, &mut cx, Button::Down);
    assert_eq!(e.selection(), None);
    // R2 does the same.
    e.trigger(Trigger::R2, &mut cx);
    press(&mut e, &mut cx, Button::Down);
    assert!(e.selection().is_some());
    e.trigger_up(Trigger::R2, &mut cx);
}

#[test]
fn keyboard_insert_marks_dirty_dot() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    assert!(!e.dirty_dot());
    assert!(!e.typing());
    // A shows the code keyboard; its first key is "1".
    press(&mut e, &mut cx, Button::A);
    assert!(e.typing());
    press(&mut e, &mut cx, Button::A);
    assert!(e.line(0).starts_with("1#!"), "{}", e.line(0));
    assert!(e.dirty_dot());
    // B hides the keyboard, the change stays.
    assert!(matches!(press(&mut e, &mut cx, Button::B), Nav::Stay));
    assert!(!e.typing());
    assert!(e.dirty_dot());
    // Y shows it too.
    press(&mut e, &mut cx, Button::Y);
    assert!(e.typing());
}

#[test]
fn start_saves_and_clears_dirty() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    press(&mut e, &mut cx, Button::A);
    press(&mut e, &mut cx, Button::A);
    press(&mut e, &mut cx, Button::B);
    assert!(e.dirty_dot());
    press(&mut e, &mut cx, Button::Start);
    assert!(!e.loading());
    assert!(!e.dirty_dot());
    assert_eq!(read(&cx, SCRIPT), format!("1{LINES}"));
    // Saved: B leaves without asking.
    assert!(matches!(press(&mut e, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn b_dirty_asks_three_choices() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    // No change: B leaves at once.
    assert!(e.asking().is_none());
    key(&mut e, &mut cx, TextKey::Insert("x".into()));
    assert!(matches!(press(&mut e, &mut cx, Button::B), Nav::Stay));
    let (labels, focus) = e.asking().expect("the question");
    assert_eq!(labels, ["Salvar", "Descartar", "Cancelar"]);
    assert_eq!(focus, 2, "Cancelar first");
    // Cancelar: back to the text, the change kept.
    assert!(matches!(press(&mut e, &mut cx, Button::A), Nav::Stay));
    assert!(e.asking().is_none());
    assert!(e.dirty_dot());
    // Descartar: leaves, the file untouched.
    press(&mut e, &mut cx, Button::B);
    press(&mut e, &mut cx, Button::Up);
    assert!(matches!(press(&mut e, &mut cx, Button::A), Nav::Pop));
    assert_eq!(read(&cx, SCRIPT), LINES);
    // Salvar: saves, then leaves.
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    key(&mut e, &mut cx, TextKey::Insert("y".into()));
    press(&mut e, &mut cx, Button::B);
    press(&mut e, &mut cx, Button::Up);
    press(&mut e, &mut cx, Button::Up);
    assert!(matches!(press(&mut e, &mut cx, Button::A), Nav::Pop));
    assert_eq!(read(&cx, SCRIPT), format!("y{LINES}"));
}

#[test]
fn config_file_warns_first_defaults_cancel() {
    let (_d, mut cx) = world();
    let a = shared(&cx);
    assert_eq!(a.borrow_mut().edit(cx.at(CONFIG)), ScreenId::S40m);
    // S40h opened on it shows the warning first.
    cx.pending = Some(Open::Arquivos(archr_player::arquivos::Shared(Rc::clone(
        &a,
    ))));
    let s = screens::build(ScreenId::S40h, &mut cx);
    assert_eq!(s.id(), ScreenId::S40m);
    let mut w = WarnScreen::on(Rc::clone(&a));
    assert_eq!(
        w.buttons(&cx),
        ["Editar mesmo assim", "Só ler", "Cancelar"].map(String::from)
    );
    assert_eq!(w.focus(), 2);
    assert!(w.message(&cx).contains("Um erro aqui pode impedir"));
    assert!(matches!(press(&mut w, &mut cx, Button::A), Nav::Pop));
    // A file elsewhere goes straight to the editor.
    assert_eq!(a.borrow_mut().edit(cx.at(SCRIPT)), ScreenId::S40h);
}

/// S40m on the config file, `steps` Up from Cancelar, A: the editor that
/// opens.
fn through_warning(cx: &mut Cx, steps: usize) -> (Rc<RefCell<Arquivos>>, EditorScreen) {
    let a = shared(cx);
    assert_eq!(a.borrow_mut().edit(cx.at(CONFIG)), ScreenId::S40m);
    let mut w = WarnScreen::on(Rc::clone(&a));
    for _ in 0..steps {
        press(&mut w, cx, Button::Up);
    }
    assert!(matches!(
        press(&mut w, cx, Button::A),
        Nav::Replace(ScreenId::S40h)
    ));
    let s = screens::build(ScreenId::S40h, cx);
    assert_eq!(s.id(), ScreenId::S40h);
    let mut e = EditorScreen::on(Rc::clone(&a));
    settle(&mut e, cx);
    assert!(!e.loading());
    (a, e)
}

#[test]
fn read_only_mode_refuses_edits() {
    let (_d, mut cx) = world();
    let before = read(&cx, CONFIG);
    let (_a, mut e) = through_warning(&mut cx, 1);
    assert!(e.read_only());
    // No keyboard, no typing.
    press(&mut e, &mut cx, Button::A);
    assert!(!e.typing());
    key(&mut e, &mut cx, TextKey::Insert("x".into()));
    key(&mut e, &mut cx, TextKey::Backspace);
    assert_eq!(e.line(0), "video_driver = \"gl\"");
    assert!(!e.dirty_dot());
    // START refuses, saying why.
    cx.toast = None;
    press(&mut e, &mut cx, Button::Start);
    assert!(
        toast(&cx).is_some_and(|t| t.contains("leitura")),
        "{:?}",
        toast(&cx)
    );
    assert_eq!(read(&cx, CONFIG), before);
    // Moving and copying still work.
    press(&mut e, &mut cx, Button::Down);
    assert_eq!(e.cursor().line, 1);
    assert!(e.status(&cx).contains("Só leitura"), "{}", e.status(&cx));
    // B leaves without asking.
    assert!(matches!(press(&mut e, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn bak_written_once_per_session() {
    let (_d, mut cx) = world();
    let original = read(&cx, CONFIG);
    let bak = cx.at("/storage/.config/retroarch/retroarch.cfg.bak");
    // An older copy is replaced.
    fs::write(&bak, "old").unwrap();
    let (_a, mut e) = through_warning(&mut cx, 2);
    assert!(!e.read_only());
    key(&mut e, &mut cx, TextKey::Insert("a".into()));
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    assert!(!e.dirty_dot());
    assert_eq!(fs::read_to_string(&bak).unwrap(), original);
    assert_eq!(read(&cx, CONFIG), format!("a{original}"));
    // The second save keeps the first copy (the file as it was).
    key(&mut e, &mut cx, TextKey::Insert("b".into()));
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    assert_eq!(fs::read_to_string(&bak).unwrap(), original);
    assert_eq!(read(&cx, CONFIG), format!("ab{original}"));
    // A file outside /storage/.config gets no copy.
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    key(&mut e, &mut cx, TextKey::Insert("z".into()));
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    assert!(!PathBuf::from(format!("{}.bak", cx.at(SCRIPT).display())).exists());
}

#[test]
fn physical_ctrl_s_saves() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    assert!(e.wants_text());
    key(&mut e, &mut cx, TextKey::End);
    key(&mut e, &mut cx, TextKey::Insert(" -x".into()));
    // Shift+← selects, Ctrl+X cuts, Ctrl+V puts it back at the end.
    key(&mut e, &mut cx, TextKey::Select(true));
    key(&mut e, &mut cx, TextKey::Left);
    key(&mut e, &mut cx, TextKey::Left);
    key(&mut e, &mut cx, TextKey::Select(false));
    assert_eq!(e.selection(), Some((pos(0, 12), pos(0, 14))));
    key(&mut e, &mut cx, TextKey::Shortcut('x'));
    assert_eq!(e.line(0), "#!/bin/bash ");
    key(&mut e, &mut cx, TextKey::Shortcut('v'));
    assert_eq!(e.line(0), "#!/bin/bash -x");
    // Ctrl+Z undoes the paste, Ctrl+Y redoes it.
    key(&mut e, &mut cx, TextKey::Shortcut('z'));
    assert_eq!(e.line(0), "#!/bin/bash ");
    key(&mut e, &mut cx, TextKey::Shortcut('y'));
    assert_eq!(e.line(0), "#!/bin/bash -x");
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    assert!(!e.dirty_dot());
    assert!(read(&cx, SCRIPT).starts_with("#!/bin/bash -x\n"));
    // Esc is B: nothing to ask, it leaves.
    assert!(matches!(key(&mut e, &mut cx, TextKey::Escape), Nav::Pop));
}

#[test]
fn goto_line_moves_caret() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    // SELECT: the digits keyboard ("1" first), 1-based.
    press(&mut e, &mut cx, Button::Select);
    assert!(e.going());
    press(&mut e, &mut cx, Button::Right);
    press(&mut e, &mut cx, Button::Right);
    press(&mut e, &mut cx, Button::A);
    press(&mut e, &mut cx, Button::Start);
    assert!(!e.going());
    assert_eq!(e.cursor(), pos(2, 0));
    assert!(
        e.status(&cx).starts_with("Ln 3, Col 1"),
        "{}",
        e.status(&cx)
    );
    // Ctrl+G from a physical keyboard; past the end it stops at the last.
    key(&mut e, &mut cx, TextKey::Shortcut('g'));
    assert!(e.going());
    key(&mut e, &mut cx, TextKey::Insert("99".into()));
    key(&mut e, &mut cx, TextKey::Enter);
    assert!(!e.going());
    assert_eq!(e.cursor().line, 4);
}

#[test]
fn replace_all_counts() {
    let (_d, mut cx) = world();
    write(&cx.at("/storage/roms/foo.txt"), b"foo Foo\nbar foo\n");
    let (_a, mut e) = editor(&mut cx, "/storage/roms/foo.txt");
    // R1 opens the bar on the Buscar field.
    press(&mut e, &mut cx, Button::R);
    assert_eq!(e.id(), ScreenId::S40q);
    key(&mut e, &mut cx, TextKey::Insert("foo".into()));
    press(&mut e, &mut cx, Button::Right);
    key(&mut e, &mut cx, TextKey::Insert("baz".into()));
    // The second row: Diferenciar maiúsculas, Anterior, Próximo,
    // Substituir, Substituir tudo.
    press(&mut e, &mut cx, Button::Down);
    for _ in 0..4 {
        press(&mut e, &mut cx, Button::Right);
    }
    cx.toast = None;
    press(&mut e, &mut cx, Button::A);
    assert_eq!(toast(&cx).as_deref(), Some("3 substituídos"));
    assert_eq!(e.line(0), "baz baz");
    assert_eq!(e.line(1), "bar baz");
    // One undo step.
    press(&mut e, &mut cx, Button::L);
    assert_eq!(e.line(0), "foo Foo");
    // Diferenciar maiúsculas on: two.
    for _ in 0..4 {
        press(&mut e, &mut cx, Button::Left);
    }
    press(&mut e, &mut cx, Button::A);
    for _ in 0..4 {
        press(&mut e, &mut cx, Button::Right);
    }
    press(&mut e, &mut cx, Button::A);
    assert_eq!(toast(&cx).as_deref(), Some("2 substituídos"));
    assert_eq!(e.line(0), "baz Foo");
    // B closes the bar.
    press(&mut e, &mut cx, Button::B);
    assert_eq!(e.id(), ScreenId::S40h);
}

#[test]
fn find_next_selects_the_match() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    press(&mut e, &mut cx, Button::R);
    key(&mut e, &mut cx, TextKey::Insert("GAMEDIR".into()));
    // Enter on the field: the next match.
    key(&mut e, &mut cx, TextKey::Enter);
    assert_eq!(e.selection(), Some((pos(2, 0), pos(2, 7))));
    key(&mut e, &mut cx, TextKey::Enter);
    assert_eq!(e.selection(), Some((pos(3, 5), pos(3, 12))));
}

#[test]
fn too_big_toast_no_open() {
    let (_d, mut cx) = world();
    let big = cx.at("/storage/roms/big.txt");
    fs::File::create(&big)
        .unwrap()
        .set_len(archr_player::files::text::MAX_FILE + 1)
        .unwrap();
    let a = shared(&cx);
    a.borrow_mut().edit(big);
    let mut e = EditorScreen::on(Rc::clone(&a));
    assert!(matches!(settle(&mut e, &mut cx), Nav::Pop));
    assert!(
        toast(&cx).is_some_and(|t| t.contains("grande")),
        "{:?}",
        toast(&cx)
    );
    // A binary file neither.
    let bin = cx.at("/storage/roms/game.bin");
    write(&bin, b"\x7fELF\x00\x00\x01\x02");
    a.borrow_mut().edit(bin);
    let mut e = EditorScreen::on(Rc::clone(&a));
    assert!(matches!(settle(&mut e, &mut cx), Nav::Pop));
    assert!(
        toast(&cx).is_some_and(|t| t.contains("binário")),
        "{:?}",
        toast(&cx)
    );
}

#[test]
fn changed_on_disk_asks_to_replace() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    key(&mut e, &mut cx, TextKey::Insert("x".into()));
    // Another program writes the file meanwhile.
    std::thread::sleep(Duration::from_millis(20));
    fs::write(cx.at(SCRIPT), "outro\nconteudo maior\n").unwrap();
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    let (labels, focus) = e.asking().expect("the question");
    assert_eq!(labels, ["Substituir", "Cancelar"]);
    assert_eq!(focus, 1);
    // Substituir saves over it.
    press(&mut e, &mut cx, Button::Up);
    press(&mut e, &mut cx, Button::A);
    assert!(e.asking().is_none());
    assert_eq!(read(&cx, SCRIPT), format!("x{LINES}"));
    assert!(!e.dirty_dot());
}

#[test]
fn bar_keeps_physical_typing_after_the_keyboard_hides() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    press(&mut e, &mut cx, Button::R);
    press(&mut e, &mut cx, Button::Y);
    assert!(e.typing());
    press(&mut e, &mut cx, Button::B);
    assert!(!e.typing());
    assert_eq!(e.id(), ScreenId::S40q);
    key(&mut e, &mut cx, TextKey::Insert("x".into()));
    key(&mut e, &mut cx, TextKey::Insert("y".into()));
    key(&mut e, &mut cx, TextKey::Backspace);
    assert_eq!(e.find_words(), Some(("x", "")));
    assert_eq!(e.line(0), "#!/bin/bash");
    assert!(!e.dirty_dot());
    // The arrows move over the bar, not the caret.
    key(&mut e, &mut cx, TextKey::Down);
    assert_eq!(e.cursor(), pos(0, 0));
    // The keyboard's OK hides it the same way.
    press(&mut e, &mut cx, Button::Up);
    press(&mut e, &mut cx, Button::Right);
    press(&mut e, &mut cx, Button::A);
    assert!(e.typing());
    press(&mut e, &mut cx, Button::Start);
    press(&mut e, &mut cx, Button::B);
    key(&mut e, &mut cx, TextKey::Insert("z".into()));
    assert_eq!(e.find_words(), Some(("x", "z")));
    assert!(!e.dirty_dot());
}

#[test]
fn shift_released_under_a_question_does_not_stick() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    key(&mut e, &mut cx, TextKey::Insert("x".into()));
    key(&mut e, &mut cx, TextKey::Select(true));
    // Esc with changes: the question; Shift comes up under it.
    key(&mut e, &mut cx, TextKey::Escape);
    assert!(e.asking().is_some());
    key(&mut e, &mut cx, TextKey::Select(false));
    // Cancelar (focused).
    key(&mut e, &mut cx, TextKey::Enter);
    assert!(e.asking().is_none());
    key(&mut e, &mut cx, TextKey::Right);
    assert_eq!(e.selection(), None);
}

#[test]
fn changed_on_disk_cancelled_keeps_the_older_bak() {
    let (_d, mut cx) = world();
    let bak = cx.at("/storage/.config/retroarch/retroarch.cfg.bak");
    fs::write(&bak, "old").unwrap();
    let (_a, mut e) = through_warning(&mut cx, 2);
    key(&mut e, &mut cx, TextKey::Insert("a".into()));
    std::thread::sleep(Duration::from_millis(20));
    fs::write(cx.at(CONFIG), "mudou fora\ncom outro tamanho\n").unwrap();
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    assert!(e.asking().is_some());
    // Cancelar: nothing written, the older copy untouched.
    press(&mut e, &mut cx, Button::A);
    assert_eq!(fs::read_to_string(&bak).unwrap(), "old");
    assert_eq!(read(&cx, CONFIG), "mudou fora\ncom outro tamanho\n");
    // Substituir: the copy is what was on disk, then the save.
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    press(&mut e, &mut cx, Button::Up);
    press(&mut e, &mut cx, Button::A);
    assert_eq!(
        fs::read_to_string(&bak).unwrap(),
        "mudou fora\ncom outro tamanho\n"
    );
    assert!(read(&cx, CONFIG).starts_with("avideo_driver"));
}

#[test]
fn replace_takes_exactly_what_find_selected() {
    let (_d, mut cx) = world();
    // "İ" lowercases to "i̇" (two chars); the engine folds it to "i".
    write(&cx.at("/storage/roms/i.txt"), "xİx\n".as_bytes());
    let (_a, mut e) = editor(&mut cx, "/storage/roms/i.txt");
    press(&mut e, &mut cx, Button::R);
    key(&mut e, &mut cx, TextKey::Insert("i".into()));
    key(&mut e, &mut cx, TextKey::Enter);
    assert_eq!(e.selection(), Some((pos(0, 1), pos(0, 2))));
    // Substituir (focus 5) with an empty Substituir por.
    press(&mut e, &mut cx, Button::Down);
    for _ in 0..3 {
        press(&mut e, &mut cx, Button::Right);
    }
    press(&mut e, &mut cx, Button::A);
    assert_eq!(e.line(0), "xx");
}

#[test]
fn save_into_a_missing_folder_says_why() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    key(&mut e, &mut cx, TextKey::Insert("x".into()));
    fs::remove_dir_all(cx.at("/storage/roms/ports/cuphead")).unwrap();
    cx.toast = None;
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    assert!(e.asking().is_none());
    let t = toast(&cx).unwrap_or_default();
    assert!(
        t.contains("Não deu para salvar") && t.contains("pasta"),
        "{t}"
    );
    assert!(e.dirty_dot());
}

#[test]
fn a_file_deleted_while_open_is_recreated_by_substituir() {
    let (_d, mut cx) = world();
    let (_a, mut e) = editor(&mut cx, SCRIPT);
    key(&mut e, &mut cx, TextKey::Insert("x".into()));
    fs::remove_file(cx.at(SCRIPT)).unwrap();
    key(&mut e, &mut cx, TextKey::Shortcut('s'));
    let (labels, _) = e.asking().expect("the question");
    assert_eq!(labels, ["Substituir", "Cancelar"]);
    press(&mut e, &mut cx, Button::Up);
    press(&mut e, &mut cx, Button::A);
    assert_eq!(read(&cx, SCRIPT), format!("x{LINES}"));
    assert!(!e.dirty_dot());
}
