//! Arquivos' delete question (S40g), the trash (S40j) and the automatic
//! 30-day purge, driven with buttons over the panes on a temp tree standing
//! for the console's file system (`Cx::root`), its `/storage` an ext4 mount
//! with its trash at `storage/.Trash-0`. Nothing here touches a path outside
//! the temp tree.
use archr_player::app::Cx;
use archr_player::arquivos::{
    ActionsScreen, ConflictScreen, DeleteScreen, PanesScreen, PlacesScreen, TrashScreen,
};
use archr_player::files::mounts::{Fs, Mount};
use archr_player::files::places::{State, STATE};
use archr_player::files::trash;
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::screens::REGISTERED;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const MIB: u64 = 1_048_576;
const STAMP: &str = "/storage/.config/arquivos/trash-purge";

fn sized(path: &Path, len: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::File::create(path).unwrap().set_len(len).unwrap();
}

/// `storage/roms/snes` (two games and a folder) and `gba`, the panes saved
/// on them; the console's config folder (the purge runs where it is).
fn world() -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let roms = dir.path().join("storage/roms");
    sized(&roms.join("snes/Chrono Trigger (USA).sfc"), 4 * MIB);
    sized(&roms.join("snes/F-Zero (USA).sfc"), 512 * 1024);
    sized(&roms.join("snes/imagens/capa.png"), MIB);
    sized(&roms.join("gba/Golden Sun (USA).gba"), 8 * MIB);
    fs::create_dir_all(dir.path().join("storage/.config")).unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    let state = State {
        left: PathBuf::from("/storage/roms/snes"),
        right: PathBuf::from("/storage/roms/gba"),
        ..State::default()
    };
    state.save(&cx.at(STATE)).unwrap();
    (dir, cx)
}

fn storage(read_only: bool) -> Vec<Mount> {
    vec![Mount {
        root: PathBuf::from("/storage"),
        dev: 0,
        source: "/dev/mmcblk0p2".into(),
        fs: Fs::Ext4,
        read_only,
    }]
}

fn settle(s: &mut dyn Screen, cx: &mut Cx) -> Nav {
    let until = Instant::now() + Duration::from_secs(10);
    let mut nav;
    loop {
        nav = s.poll(cx);
        if !s.loading() || Instant::now() >= until || !matches!(nav, Nav::Stay) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    nav
}

fn press(s: &mut dyn Screen, cx: &mut Cx, b: Button) -> Nav {
    let nav = s.input(b, cx);
    if !matches!(nav, Nav::Stay) {
        return nav;
    }
    settle(s, cx)
}

/// Polls `s` until it moves to another screen (at most 5 s).
fn until_nav(s: &mut dyn Screen, cx: &mut Cx) -> Nav {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let nav = s.poll(cx);
        if !matches!(nav, Nav::Stay) || Instant::now() >= until {
            return nav;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Polls `s` until `done` holds (at most 5 s).
fn until(s: &mut dyn Screen, cx: &mut Cx, done: impl Fn(&Cx) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !done(cx) && Instant::now() < end {
        s.poll(cx);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

/// The panes on the world, `/storage` mounted as `mounts`.
fn panes(cx: &mut Cx, mounts: Vec<Mount>) -> PanesScreen {
    let mut s = PanesScreen::open(cx, false);
    s.shared().borrow_mut().mount_source = std::sync::Arc::new(move || mounts.clone());
    settle(&mut s, cx);
    s
}

/// Moves the focus of the left pane to `name`.
fn focus_on(s: &PanesScreen, name: &str) {
    let a = s.shared();
    let mut a = a.borrow_mut();
    let at = a.names(0).iter().position(|n| *n == name).unwrap();
    a.panes[0].scroll.focus = at;
}

/// Y, then Apagar… on the panes: the delete question in the menu's place.
fn ask_delete(s: &mut PanesScreen, cx: &mut Cx) -> DeleteScreen {
    assert!(matches!(press(s, cx, Button::Y), Nav::Push(ScreenId::S40c)));
    let mut menu = ActionsScreen::on(s.shared(), false);
    settle(&mut menu, cx);
    let labels: Vec<String> = menu.lines(cx).into_iter().map(|(l, _)| l).collect();
    let at = labels.iter().position(|l| l == "Apagar…").unwrap();
    for _ in 0..at {
        press(&mut menu, cx, Button::Down);
    }
    assert!(matches!(
        press(&mut menu, cx, Button::A),
        Nav::Replace(ScreenId::S40g)
    ));
    let mut d = DeleteScreen::on(s.shared());
    settle(&mut d, cx);
    d
}

/// Waits for the operation started from a modal to end, the panes back on
/// top (they say how it went).
fn finish(s: &mut PanesScreen, cx: &mut Cx) {
    let end = Instant::now() + Duration::from_secs(5);
    while s.shared().borrow().busy() && Instant::now() < end {
        s.poll(cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    settle(s, cx);
    s.poll(cx);
}

/// A trashed item written as the engine does: `files/<name>` and its
/// `.trashinfo`, deleted at `when`.
fn trashed(root: &Path, name: &str, from: &str, when: SystemTime) {
    let t = root.join("storage").join(trash::DIR);
    sized(&t.join("files").join(name), 3);
    fs::create_dir_all(t.join("info")).unwrap();
    fs::write(
        t.join("info").join(format!("{name}.trashinfo")),
        format!(
            "[Trash Info]\nPath={from}\nDeletionDate={}\n",
            trash::format_date(when)
        ),
    )
    .unwrap();
}

fn days_ago(n: u64) -> SystemTime {
    SystemTime::now() - Duration::from_secs(n * 86_400)
}

#[test]
fn delete_and_trash_are_registered() {
    assert!(REGISTERED.contains(&ScreenId::S40g));
    assert!(REGISTERED.contains(&ScreenId::S40j));
}

#[test]
fn delete_defaults_to_cancel() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(false));
    focus_on(&s, "F-Zero (USA).sfc");
    let mut d = ask_delete(&mut s, &mut cx);
    assert_eq!(d.title(), "Apagar 1 item?");
    assert_eq!(
        d.buttons(),
        ["Mover para a lixeira", "Apagar definitivamente", "Cancelar"]
    );
    assert_eq!(d.focus(), 2, "Cancelar has the focus at first");
    assert_eq!(d.trash_reason(), None);
    assert!(matches!(press(&mut d, &mut cx, Button::A), Nav::Pop));
    let game = dir.path().join("storage/roms/snes/F-Zero (USA).sfc");
    assert!(game.is_file(), "Cancelar deletes nothing");
    assert!(!s.shared().borrow().busy());
    // B too.
    let mut d = ask_delete(&mut s, &mut cx);
    assert!(matches!(press(&mut d, &mut cx, Button::B), Nav::Pop));
    assert!(game.is_file());
}

#[test]
fn delete_lists_up_to_three_names_and_the_total() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(false));
    s.select_all(&mut cx);
    let d = ask_delete(&mut s, &mut cx);
    assert_eq!(d.title(), "Apagar 3 itens?");
    assert_eq!(d.names().len(), 3);
    assert!(d.subtitle().ends_with(" · roms/snes"), "{}", d.subtitle());
}

#[test]
fn trash_option_disabled_on_read_only() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(true));
    focus_on(&s, "F-Zero (USA).sfc");
    let mut d = ask_delete(&mut s, &mut cx);
    assert_eq!(d.trash_reason().as_deref(), Some("Sem lixeira neste local"));
    press(&mut d, &mut cx, Button::Up);
    press(&mut d, &mut cx, Button::Up);
    assert_eq!(d.focus(), 0);
    // A on the greyed line says why and stays.
    assert!(matches!(press(&mut d, &mut cx, Button::A), Nav::Stay));
    assert_eq!(toast(&cx).as_deref(), Some("Sem lixeira neste local"));
    assert!(!s.shared().borrow().busy());
    assert!(dir
        .path()
        .join("storage/roms/snes/F-Zero (USA).sfc")
        .is_file());
}

#[test]
fn delete_forever_removes() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(false));
    focus_on(&s, "F-Zero (USA).sfc");
    let mut d = ask_delete(&mut s, &mut cx);
    press(&mut d, &mut cx, Button::Up);
    assert_eq!(d.focus(), 1);
    assert!(matches!(press(&mut d, &mut cx, Button::A), Nav::Pop));
    finish(&mut s, &mut cx);
    assert!(!dir
        .path()
        .join("storage/roms/snes/F-Zero (USA).sfc")
        .exists());
    assert!(!dir
        .path()
        .join("storage")
        .join(trash::DIR)
        .join("files/F-Zero (USA).sfc")
        .exists());
    assert_eq!(toast(&cx).as_deref(), Some("1 item apagado"));
}

#[test]
fn delete_trash_then_restore_roundtrip() {
    let (dir, mut cx) = world();
    let game = dir.path().join("storage/roms/snes/F-Zero (USA).sfc");
    let mut s = panes(&mut cx, storage(false));
    focus_on(&s, "F-Zero (USA).sfc");
    let mut d = ask_delete(&mut s, &mut cx);
    press(&mut d, &mut cx, Button::Up);
    press(&mut d, &mut cx, Button::Up);
    assert!(matches!(press(&mut d, &mut cx, Button::A), Nav::Pop));
    finish(&mut s, &mut cx);
    assert!(!game.exists(), "moved out of the folder");
    assert!(dir
        .path()
        .join("storage")
        .join(trash::DIR)
        .join("files/F-Zero (USA).sfc")
        .is_file());
    assert_eq!(toast(&cx).as_deref(), Some("1 item movido para a lixeira"));
    // The trash lists it with where it came from; A puts it back.
    let mut t = TrashScreen::on(s.shared());
    settle(&mut t, &mut cx);
    assert_eq!(t.names(), ["F-Zero (USA).sfc"]);
    assert_eq!(t.origins(), ["roms/snes"]);
    assert!(t.total(&cx).starts_with("1 item · "), "{}", t.total(&cx));
    assert!(matches!(press(&mut t, &mut cx, Button::A), Nav::Stay));
    until(&mut t, &mut cx, |cx| {
        toast(cx).as_deref() == Some("1 item restaurado")
    });
    assert_eq!(toast(&cx).as_deref(), Some("1 item restaurado"));
    assert!(game.is_file(), "back where it was");
    settle(&mut t, &mut cx);
    assert!(t.names().is_empty());
    // B goes back to the panes.
    assert!(matches!(press(&mut t, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn x_marks_and_restore_takes_the_marked() {
    let (dir, mut cx) = world();
    trashed(dir.path(), "a.txt", "roms/a.txt", days_ago(1));
    trashed(dir.path(), "b.txt", "roms/b.txt", days_ago(2));
    let s = panes(&mut cx, storage(false));
    let mut t = TrashScreen::on(s.shared());
    settle(&mut t, &mut cx);
    assert_eq!(t.names(), ["a.txt", "b.txt"]);
    // X marks b (the focus moves on), A restores only it.
    press(&mut t, &mut cx, Button::Down);
    press(&mut t, &mut cx, Button::X);
    assert_eq!(t.marked(), 1);
    press(&mut t, &mut cx, Button::A);
    until(&mut t, &mut cx, |cx| toast(cx).is_some());
    assert!(dir.path().join("storage/roms/b.txt").is_file());
    assert!(!dir.path().join("storage/roms/a.txt").exists());
    settle(&mut t, &mut cx);
    assert_eq!(t.names(), ["a.txt"]);
}

#[test]
fn restore_conflict_goes_to_s40f() {
    let (dir, mut cx) = world();
    // F-Zero trashed, and another F-Zero put in its place since.
    trashed(
        dir.path(),
        "F-Zero (USA).sfc",
        "roms/snes/F-Zero (USA).sfc",
        days_ago(1),
    );
    let s = panes(&mut cx, storage(false));
    let mut t = TrashScreen::on(s.shared());
    settle(&mut t, &mut cx);
    t.input(Button::A, &mut cx);
    assert!(matches!(
        until_nav(&mut t, &mut cx),
        Nav::Push(ScreenId::S40f)
    ));
    let mut c = ConflictScreen::open(&cx, s.shared());
    assert_eq!(c.title(), "Já existe no destino");
    assert_eq!(c.keep_name(), "F-Zero (USA) (1).sfc");
    // Manter os dois.
    assert!(matches!(c.input(Button::A, &mut cx), Nav::Pop));
    until(&mut t, &mut cx, |cx| toast(cx).is_some());
    let snes = dir.path().join("storage/roms/snes");
    assert!(snes.join("F-Zero (USA).sfc").is_file());
    assert!(snes.join("F-Zero (USA) (1).sfc").is_file());
}

#[test]
fn empty_asks_first() {
    let (dir, mut cx) = world();
    trashed(dir.path(), "a.txt", "roms/a.txt", days_ago(1));
    trashed(dir.path(), "b.txt", "roms/b.txt", days_ago(2));
    let s = panes(&mut cx, storage(false));
    let mut t = TrashScreen::on(s.shared());
    settle(&mut t, &mut cx);
    let files = dir.path().join("storage").join(trash::DIR).join("files");
    // Y asks; Cancelar has the focus and A on it empties nothing.
    assert!(matches!(press(&mut t, &mut cx, Button::Y), Nav::Stay));
    let ask = t.asking().expect("the question is up");
    assert_eq!(ask.title, "Esvaziar a lixeira?");
    assert!(ask.sub.starts_with("2 itens · "), "{}", ask.sub);
    assert!(ask.sub.ends_with(" · Não dá para desfazer"), "{}", ask.sub);
    assert_eq!(ask.focus, 1);
    press(&mut t, &mut cx, Button::A);
    assert!(t.asking().is_none());
    assert!(files.join("a.txt").exists() && files.join("b.txt").exists());
    // B closes it too.
    press(&mut t, &mut cx, Button::Y);
    assert!(matches!(press(&mut t, &mut cx, Button::B), Nav::Stay));
    assert!(t.asking().is_none());
    // Up to Esvaziar, A: everything goes.
    press(&mut t, &mut cx, Button::Y);
    press(&mut t, &mut cx, Button::Up);
    assert_eq!(t.asking().unwrap().focus, 0);
    press(&mut t, &mut cx, Button::A);
    until(&mut t, &mut cx, |cx| toast(cx).is_some());
    assert_eq!(toast(&cx).as_deref(), Some("Lixeira esvaziada"));
    assert!(!files.join("a.txt").exists() && !files.join("b.txt").exists());
    settle(&mut t, &mut cx);
    assert!(t.names().is_empty());
}

#[test]
fn auto_purge_runs_once_a_day_and_not_during_copy() {
    let (dir, mut cx) = world();
    let files = dir.path().join("storage").join(trash::DIR).join("files");
    trashed(dir.path(), "velho.txt", "roms/velho.txt", days_ago(40));
    trashed(dir.path(), "novo.txt", "roms/novo.txt", days_ago(2));
    // Opening Arquivos purges what is older than 30 days, once a day.
    let s = panes(&mut cx, storage(false));
    let a = s.shared();
    let end = Instant::now() + Duration::from_secs(5);
    while a.borrow().purging() && Instant::now() < end {
        a.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!files.join("velho.txt").exists(), "older than 30 days");
    assert!(files.join("novo.txt").exists());
    let today = &trash::format_date(SystemTime::now())[..10];
    let stamp = cx.at(STAMP);
    assert_eq!(fs::read_to_string(&stamp).unwrap().trim(), today);
    // The same day again: not due.
    trashed(dir.path(), "velho2.txt", "roms/velho2.txt", days_ago(40));
    let s2 = panes(&mut cx, storage(false));
    let a2 = s2.shared();
    while a2.borrow().purging() {
        a2.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(files.join("velho2.txt").exists(), "once a day");
    // Due again (a new day), but a paste runs (held on its conflict): no
    // purge.
    sized(&dir.path().join("storage/roms/gba/F-Zero (USA).sfc"), 3);
    let mut s3 = panes(&mut cx, storage(false));
    focus_on(&s3, "F-Zero (USA).sfc");
    let a3 = s3.shared();
    while a3.borrow().purging() {
        a3.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    fs::remove_file(&stamp).unwrap();
    {
        let mut a = a3.borrow_mut();
        let from = a.panes[0].dir.clone();
        let path = from.join("F-Zero (USA).sfc");
        a.clip = Some(archr_player::arquivos::Clip {
            paths: vec![path],
            cut: false,
            from,
        });
        a.focus = 1;
    }
    assert!(matches!(
        press(&mut s3, &mut cx, Button::Y),
        Nav::Push(ScreenId::S40c)
    ));
    let mut menu = ActionsScreen::on(s3.shared(), false);
    settle(&mut menu, &mut cx);
    let labels: Vec<String> = menu.lines(&cx).into_iter().map(|(l, _)| l).collect();
    let at = labels.iter().position(|l| l == "Colar aqui").unwrap();
    for _ in 0..at {
        press(&mut menu, &mut cx, Button::Down);
    }
    press(&mut menu, &mut cx, Button::A);
    assert!(a3.borrow().transfer_running());
    assert!(!a3.borrow_mut().auto_purge(), "never while a paste runs");
    assert!(!a3.borrow().purging());
    std::thread::sleep(Duration::from_millis(50));
    assert!(files.join("velho2.txt").exists());
    assert!(!stamp.exists(), "not stamped: retried next open");
    // The paste ends (cancelled): the next try purges.
    a3.borrow().cancel_running();
    let end = Instant::now() + Duration::from_secs(5);
    while a3.borrow().busy() && Instant::now() < end {
        a3.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(a3.borrow_mut().auto_purge());
    while a3.borrow().purging() {
        a3.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!files.join("velho2.txt").exists());
    assert_eq!(fs::read_to_string(&stamp).unwrap().trim(), today);
    s3.poll(&mut cx);
}

#[test]
fn restore_conflict_left_behind_is_asked_from_the_panes() {
    let (dir, mut cx) = world();
    trashed(
        dir.path(),
        "F-Zero (USA).sfc",
        "roms/snes/F-Zero (USA).sfc",
        days_ago(1),
    );
    let mut s = panes(&mut cx, storage(false));
    let mut t = TrashScreen::on(s.shared());
    settle(&mut t, &mut cx);
    // A restores, B leaves S40j before it could ask.
    t.input(Button::A, &mut cx);
    assert!(matches!(t.input(Button::B, &mut cx), Nav::Pop));
    let a = s.shared();
    let end = Instant::now() + Duration::from_secs(5);
    let nav = loop {
        let nav = s.poll(&mut cx);
        if !matches!(nav, Nav::Stay) || Instant::now() >= end {
            break nav;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(matches!(nav, Nav::Push(ScreenId::S40f)));
    // Once only while that question waits.
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    let mut c = ConflictScreen::open(&cx, s.shared());
    assert_eq!(c.keep_name(), "F-Zero (USA) (1).sfc");
    assert!(matches!(c.input(Button::A, &mut cx), Nav::Pop));
    finish(&mut s, &mut cx);
    assert!(!a.borrow().busy());
    let snes = dir.path().join("storage/roms/snes");
    assert!(snes.join("F-Zero (USA).sfc").is_file());
    assert!(snes.join("F-Zero (USA) (1).sfc").is_file());
}

#[test]
fn two_restores_onto_one_name_are_both_asked() {
    let (dir, mut cx) = world();
    // Two F-Zeros trashed from the same place; another one is there now.
    trashed(
        dir.path(),
        "F-Zero (USA).sfc",
        "roms/snes/F-Zero (USA).sfc",
        days_ago(1),
    );
    trashed(
        dir.path(),
        "F-Zero (USA) (1).sfc",
        "roms/snes/F-Zero (USA).sfc",
        days_ago(2),
    );
    let s = panes(&mut cx, storage(false));
    let mut t = TrashScreen::on(s.shared());
    settle(&mut t, &mut cx);
    press(&mut t, &mut cx, Button::X);
    press(&mut t, &mut cx, Button::X);
    assert_eq!(t.marked(), 2);
    t.input(Button::A, &mut cx);
    for _ in 0..2 {
        assert!(matches!(
            until_nav(&mut t, &mut cx),
            Nav::Push(ScreenId::S40f)
        ));
        let mut c = ConflictScreen::open(&cx, s.shared());
        // Manter os dois.
        assert!(matches!(c.input(Button::A, &mut cx), Nav::Pop));
    }
    until(&mut t, &mut cx, |cx| toast(cx).is_some());
    assert!(!s.shared().borrow().busy());
    let snes = dir.path().join("storage/roms/snes");
    assert!(snes.join("F-Zero (USA) (1).sfc").is_file());
    assert!(snes.join("F-Zero (USA) (2).sfc").is_file());
}

#[test]
fn leaving_while_an_operation_runs_is_refused() {
    let (dir, mut cx) = world();
    trashed(
        dir.path(),
        "F-Zero (USA).sfc",
        "roms/snes/F-Zero (USA).sfc",
        days_ago(1),
    );
    let s = panes(&mut cx, storage(false));
    let a = s.shared();
    // A restore held on its question: an operation that runs.
    let mut t = TrashScreen::on(s.shared());
    settle(&mut t, &mut cx);
    t.input(Button::A, &mut cx);
    assert!(matches!(
        until_nav(&mut t, &mut cx),
        Nav::Push(ScreenId::S40f)
    ));
    assert!(a.borrow().busy());
    for standalone in [false, true] {
        a.borrow_mut().standalone = standalone;
        let mut p = PlacesScreen::on(s.shared());
        settle(&mut p, &mut cx);
        cx.toast = None;
        // B on Locais (the way out, standalone too): refused, said, and
        // the operation goes on.
        assert!(matches!(p.input(Button::B, &mut cx), Nav::Stay));
        assert_eq!(
            toast(&cx).as_deref(),
            Some("Espere a operação em andamento")
        );
        assert!(matches!(p.poll(&mut cx), Nav::Stay));
        assert!(!a.borrow().leaving());
        assert!(a.borrow().busy());
    }
    a.borrow_mut().standalone = false;
    let mut c = ConflictScreen::open(&cx, s.shared());
    assert!(matches!(c.input(Button::A, &mut cx), Nav::Pop));
    until(&mut t, &mut cx, |cx| {
        toast(cx).as_deref() == Some("1 item restaurado")
    });
    assert!(!a.borrow().busy());
    // Nothing runs: B leaves.
    let mut p = PlacesScreen::on(s.shared());
    settle(&mut p, &mut cx);
    let nav = p.input(Button::B, &mut cx);
    let nav = if matches!(nav, Nav::Stay) {
        until_nav(&mut p, &mut cx)
    } else {
        nav
    };
    assert!(matches!(nav, Nav::Pop));
}

#[test]
fn no_purge_while_any_operation_runs() {
    let (dir, mut cx) = world();
    trashed(
        dir.path(),
        "F-Zero (USA).sfc",
        "roms/snes/F-Zero (USA).sfc",
        days_ago(1),
    );
    trashed(dir.path(), "velho.txt", "roms/velho.txt", days_ago(40));
    let s = panes(&mut cx, storage(false));
    let a = s.shared();
    let end = Instant::now() + Duration::from_secs(5);
    while a.borrow().purging() && Instant::now() < end {
        a.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    fs::remove_file(cx.at(STAMP)).unwrap();
    trashed(dir.path(), "velho2.txt", "roms/velho2.txt", days_ago(40));
    // A restore (not a paste) held on its question.
    let mut t = TrashScreen::on(s.shared());
    settle(&mut t, &mut cx);
    let at = t
        .names()
        .iter()
        .position(|n| n == "F-Zero (USA).sfc")
        .unwrap();
    for _ in 0..at {
        press(&mut t, &mut cx, Button::Down);
    }
    t.input(Button::A, &mut cx);
    assert!(matches!(
        until_nav(&mut t, &mut cx),
        Nav::Push(ScreenId::S40f)
    ));
    assert!(a.borrow().busy());
    assert!(
        !a.borrow_mut().auto_purge(),
        "never while an operation runs"
    );
    assert!(!a.borrow().purging());
    a.borrow().cancel_running();
    let end = Instant::now() + Duration::from_secs(5);
    while a.borrow().busy() && Instant::now() < end {
        a.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(a.borrow_mut().auto_purge());
}

/// Polls the real stack until `done` holds (at most 5 s); false when the
/// app would have exited.
fn stack_until(
    stack: &mut archr_player::nav::Stack,
    cx: &mut Cx,
    done: impl Fn(&mut archr_player::nav::Stack) -> bool,
) -> bool {
    let mut build = |id: ScreenId, cx: &mut Cx| archr_player::screens::build(id, cx);
    let end = Instant::now() + Duration::from_secs(5);
    while !done(stack) && Instant::now() < end {
        if !stack.poll(cx, &mut build) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

#[test]
fn restore_conflict_left_on_the_real_stack_is_asked_from_locais() {
    use archr_player::arquivos::{Arquivos, Shared};
    use archr_player::screens::Open;
    let (dir, mut cx) = world();
    trashed(
        dir.path(),
        "F-Zero (USA).sfc",
        "roms/snes/F-Zero (USA).sfc",
        days_ago(1),
    );
    let a = Arquivos::open(&cx, false).shared();
    let ms = storage(false);
    a.borrow_mut().mount_source = std::sync::Arc::new(move || ms.clone());
    cx.pending = Some(Open::Arquivos(Shared(std::rc::Rc::clone(&a))));
    let mut stack =
        archr_player::nav::Stack::new(archr_player::screens::build(ScreenId::S40a, &mut cx));
    let mut build = |id: ScreenId, cx: &mut Cx| archr_player::screens::build(id, cx);
    stack_until(&mut stack, &mut cx, |s| !s.top().loading());
    // snes → roms → Locais.
    assert!(stack.input(Button::B, &mut cx, &mut build));
    stack_until(&mut stack, &mut cx, |s| !s.top().loading());
    assert!(stack.input(Button::B, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S40b);
    stack_until(&mut stack, &mut cx, |s| !s.top().loading());
    // Down to the last shortcut, Lixeira, and A: S40j.
    for _ in 0..12 {
        stack.input(Button::Down, &mut cx, &mut build);
    }
    assert!(stack.input(Button::A, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S40j);
    stack_until(&mut stack, &mut cx, |s| !s.top().loading());
    // A restores, B goes back to Locais before S40j could ask.
    stack.input(Button::A, &mut cx, &mut build);
    stack.input(Button::B, &mut cx, &mut build);
    assert_eq!(stack.top_id(), ScreenId::S40b);
    assert!(a.borrow().busy());
    assert!(stack_until(&mut stack, &mut cx, |s| s.top_id() == ScreenId::S40f));
    assert_eq!(stack.top_id(), ScreenId::S40f);
    // Manter os dois: the restore ends, Locais is back on top.
    stack.input(Button::A, &mut cx, &mut build);
    stack_until(&mut stack, &mut cx, |s| {
        s.top_id() == ScreenId::S40b && !a.borrow().busy()
    });
    assert!(!a.borrow().busy());
    assert_eq!(stack.top_id(), ScreenId::S40b);
    let snes = dir.path().join("storage/roms/snes");
    assert!(snes.join("F-Zero (USA).sfc").is_file());
    assert!(snes.join("F-Zero (USA) (1).sfc").is_file());
    // Nothing runs: B on Locais leaves Arquivos.
    cx.toast = None;
    stack.input(Button::B, &mut cx, &mut build);
    assert_ne!(
        toast(&cx).as_deref(),
        Some("Espere a operação em andamento")
    );
    assert!(a.borrow().leaving());
}
