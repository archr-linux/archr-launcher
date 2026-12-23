//! Arquivos' paste progress (S40e) and conflict (S40f), driven with buttons
//! over the panes on a temp tree standing for the console's file system
//! (`Cx::root`). A conflict holds the paste job on its question, so the
//! tests never race a copy. Nothing here touches a path outside the tree.
use archr_player::app::Cx;
use archr_player::arquivos::{ActionsScreen, ConflictScreen, PanesScreen, TransferScreen};
use archr_player::files::places::{State, STATE};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::screens::REGISTERED;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MIB: u64 = 1_048_576;

fn sized(path: &Path, len: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::File::create(path).unwrap().set_len(len).unwrap();
}

/// `storage/roms/gba` on the left and `storage/roms/snes` on the right,
/// with whatever `left` and `right` hold (a name ending in `/` is a folder
/// holding one 1 MiB file).
fn world(left: &[&str], right: &[&str]) -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let roms = dir.path().join("storage/roms");
    for (side, names) in [("gba", left), ("snes", right)] {
        fs::create_dir_all(roms.join(side)).unwrap();
        for name in names {
            match name.strip_suffix('/') {
                Some(folder) => sized(&roms.join(side).join(folder).join("save.srm"), MIB),
                None => sized(&roms.join(side).join(name), 2 * MIB),
            }
        }
    }
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    let state = State {
        left: PathBuf::from("/storage/roms/gba"),
        right: PathBuf::from("/storage/roms/snes"),
        ..State::default()
    };
    state.save(&cx.at(STATE)).unwrap();
    (dir, cx)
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

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

fn choose(menu: &mut ActionsScreen, cx: &mut Cx, label: &str) -> Nav {
    let labels: Vec<String> = menu.lines(cx).into_iter().map(|(l, _)| l).collect();
    let at = labels
        .iter()
        .position(|l| l == label)
        .unwrap_or_else(|| panic!("{label} not in {labels:?}"));
    for _ in 0..at {
        press(menu, cx, Button::Down);
    }
    press(menu, cx, Button::A)
}

/// The panes listed, every item of the left pane marked (or only the
/// focused one with `all` false), copied, and pasted into the right pane:
/// the panes and the progress screen Colar aqui replaced the menu with.
fn paste(cx: &mut Cx, all: bool) -> (PanesScreen, TransferScreen) {
    let mut s = PanesScreen::open(cx, false);
    settle(&mut s, cx);
    if all {
        s.select_all(cx);
    }
    assert!(matches!(
        press(&mut s, cx, Button::Y),
        Nav::Push(ScreenId::S40c)
    ));
    let mut menu = ActionsScreen::on(s.shared(), false);
    settle(&mut menu, cx);
    assert!(matches!(choose(&mut menu, cx, "Copiar"), Nav::Pop));
    press(&mut s, cx, Button::R);
    assert!(matches!(
        press(&mut s, cx, Button::Y),
        Nav::Push(ScreenId::S40c)
    ));
    let mut menu = ActionsScreen::on(s.shared(), false);
    settle(&mut menu, cx);
    let nav = choose(&mut menu, cx, "Colar aqui");
    assert!(matches!(nav, Nav::Replace(ScreenId::S40e)));
    let t = TransferScreen::on(s.shared());
    (s, t)
}

/// The progress screen until it opens the conflict screen.
fn conflict(t: &mut TransferScreen, s: &PanesScreen, cx: &mut Cx) -> ConflictScreen {
    let nav = until_nav(t, cx);
    assert!(matches!(nav, Nav::Push(ScreenId::S40f)));
    ConflictScreen::open(cx, s.shared())
}

/// The progress screen until the paste ends, then the panes (they say how
/// it went).
fn finish(t: &mut TransferScreen, s: &mut PanesScreen, cx: &mut Cx) {
    let nav = until_nav(t, cx);
    assert!(matches!(nav, Nav::Pop));
    settle(s, cx);
    s.poll(cx);
}

#[test]
fn progress_and_conflict_are_registered() {
    assert!(REGISTERED.contains(&ScreenId::S40e));
    assert!(REGISTERED.contains(&ScreenId::S40f));
}

#[test]
fn progress_shows_after_150ms_only() {
    let (_dir, mut cx) = world(&["Golden Sun (USA).gba"], &["Golden Sun (USA).gba"]);
    let (s, t) = paste(&mut cx, false);
    // The job waits on its question (nobody polls it here): still running.
    assert!(s.shared().borrow().transfer_running());
    assert!(!t.shown(), "a paste shorter than 150 ms never flashes S40e");
    std::thread::sleep(Duration::from_millis(170));
    assert!(t.shown(), "S40e once the paste outlived 150 ms");
}

#[test]
fn conflict_screen_answers_control() {
    let (dir, mut cx) = world(&["Golden Sun (USA).gba"], &["Golden Sun (USA).gba"]);
    let (mut s, mut t) = paste(&mut cx, false);
    let mut c = conflict(&mut t, &s, &mut cx);
    assert_eq!(c.title(), "Já existe no destino");
    assert_eq!(c.buttons(), ["Substituir", "Manter os dois", "Pular"]);
    // Manter os dois has the focus and shows the name the copy gets.
    assert_eq!(c.focus(), 1);
    assert_eq!(c.keep_name(), "Golden Sun (USA) (1).gba");
    assert!(!c.apply_all());
    // A answers KeepBoth (not for all) and goes back to the progress.
    assert!(matches!(c.input(Button::A, &mut cx), Nav::Pop));
    finish(&mut t, &mut s, &mut cx);
    let gba = dir.path().join("storage/roms/snes");
    assert!(gba.join("Golden Sun (USA).gba").is_file());
    assert!(gba.join("Golden Sun (USA) (1).gba").is_file());
    assert_eq!(toast(&cx).as_deref(), Some("1 item copiado"));
    assert!(!s.shared().borrow().transfer_running());
}

#[test]
fn apply_all_toggle_with_x() {
    let names = ["Advance Wars (USA).gba", "Golden Sun (USA).gba"];
    let (dir, mut cx) = world(&names, &names);
    let (mut s, mut t) = paste(&mut cx, true);
    let mut c = conflict(&mut t, &s, &mut cx);
    // One more conflict follows this one.
    assert!(!c.apply_all());
    assert_eq!(c.all_text(), "Aplicar a todos (1 restante)");
    assert!(matches!(c.input(Button::X, &mut cx), Nav::Stay));
    assert!(c.apply_all());
    assert!(matches!(c.input(Button::X, &mut cx), Nav::Stay));
    assert!(!c.apply_all());
    c.input(Button::X, &mut cx);
    // Pular for all: the second conflict is never asked.
    c.input(Button::Down, &mut cx);
    assert_eq!(c.focus(), 2);
    assert!(matches!(c.input(Button::A, &mut cx), Nav::Pop));
    finish(&mut t, &mut s, &mut cx);
    let snes = dir.path().join("storage/roms/snes");
    let left = fs::read_dir(&snes).unwrap().count();
    assert_eq!(left, 2, "both skipped: nothing new in the folder");
    assert_eq!(toast(&cx).as_deref(), Some("Nada copiado · 2 pulados"));
}

#[test]
fn folder_conflict_label_is_mesclar() {
    let (dir, mut cx) = world(&["Saves/"], &["Saves/"]);
    let (mut s, mut t) = paste(&mut cx, false);
    let mut c = conflict(&mut t, &s, &mut cx);
    assert_eq!(c.buttons(), ["Mesclar", "Manter os dois", "Pular"]);
    // Mesclar: the folders become one (the file inside asks again).
    c.input(Button::Up, &mut cx);
    assert!(matches!(c.input(Button::A, &mut cx), Nav::Pop));
    let mut inner = conflict(&mut t, &s, &mut cx);
    assert_eq!(inner.buttons()[0], "Substituir");
    inner.input(Button::Up, &mut cx);
    assert!(matches!(inner.input(Button::A, &mut cx), Nav::Pop));
    finish(&mut t, &mut s, &mut cx);
    let snes = dir.path().join("storage/roms/snes");
    assert_eq!(fs::read_dir(&snes).unwrap().count(), 1);
    assert!(snes.join("Saves/save.srm").is_file());
}

#[test]
fn cancel_toast_counts_done() {
    // Advance Wars goes in, Golden Sun asks, B cancels before Zelda.
    let left = [
        "Advance Wars (USA).gba",
        "Golden Sun (USA).gba",
        "Zelda (USA).gba",
    ];
    let (dir, mut cx) = world(&left, &["Golden Sun (USA).gba"]);
    let (mut s, mut t) = paste(&mut cx, true);
    let mut c = conflict(&mut t, &s, &mut cx);
    assert!(matches!(c.input(Button::B, &mut cx), Nav::Pop));
    finish(&mut t, &mut s, &mut cx);
    let snes = dir.path().join("storage/roms/snes");
    assert!(snes.join("Advance Wars (USA).gba").is_file());
    assert!(!snes.join("Zelda (USA).gba").exists());
    assert_eq!(toast(&cx).as_deref(), Some("1 de 3 copiados (cancelado)"));
}

#[test]
fn b_on_the_progress_cancels_the_paste() {
    let (_dir, mut cx) = world(&["Golden Sun (USA).gba"], &["Golden Sun (USA).gba"]);
    let (mut s, mut t) = paste(&mut cx, false);
    // Counted and asking: B on the progress (not on the question).
    assert!(matches!(
        until_nav(&mut t, &mut cx),
        Nav::Push(ScreenId::S40f)
    ));
    assert!(matches!(t.input(Button::B, &mut cx), Nav::Stay));
    finish(&mut t, &mut s, &mut cx);
    assert_eq!(toast(&cx).as_deref(), Some("0 de 1 copiado (cancelado)"));
}

#[test]
fn progress_texts_follow_the_mockup() {
    use archr_player::arquivos::transfer::{eta_text, pair_text, paste_title};
    let cx = Cx::fixture(640, 480);
    assert_eq!(paste_title(&cx, false, 5), "Copiando 5 itens");
    assert_eq!(paste_title(&cx, true, 1), "Movendo 1 item");
    assert_eq!(
        eta_text(&cx, Duration::from_secs(40)),
        "falta menos de 1 min"
    );
    assert_eq!(
        eta_text(&cx, Duration::from_secs(60 * 7 + 5)),
        "faltam 7 min"
    );
    assert_eq!(
        eta_text(&cx, Duration::from_secs(3600 + 5 * 60)),
        "faltam 1 h 05 min"
    );
    assert_eq!(pair_text(&cx, 2 * MIB - MIB / 10, 3 * MIB), "1,9 / 3,0 MB");
    assert_eq!(pair_text(&cx, 512 * 1024, 14 * MIB), "0,5 / 14,0 MB");
}
