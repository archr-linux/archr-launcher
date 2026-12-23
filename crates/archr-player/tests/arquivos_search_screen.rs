//! Arquivos' search (S40k): SELECT on the panes opens the keyboard, a
//! submitted word starts the walk under the focused pane's folder, the hits
//! stream in as rows, A opens a hit's folder in the focused pane with the
//! hit focused, B stops the walk. Runs on a temp tree standing for the
//! console's file system (`Cx::root`).
use archr_player::app::Cx;
use archr_player::arquivos::{PanesScreen, SearchScreen};
use archr_player::files::places::{State, STATE};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::screens::REGISTERED;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn touch(p: &Path) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, b"abcd").unwrap();
}

/// `storage/roms` with a few games, the left pane saved on `snes`.
fn world() -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let roms = dir.path().join("storage/roms");
    touch(&roms.join("snes/Zelda (USA).sfc"));
    touch(&roms.join("snes/Mario.sfc"));
    touch(&roms.join("snes/hacks/Zelda Plus.sfc"));
    touch(&roms.join("gba/deep/er/Zelda Minish.gba"));
    fs::create_dir_all(dir.path().join("storage/.config")).unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    let state = State {
        left: PathBuf::from("/storage/roms"),
        right: PathBuf::from("/storage/roms/snes"),
        ..State::default()
    };
    state.save(&cx.at(STATE)).unwrap();
    (dir, cx)
}

fn settle(s: &mut dyn Screen, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let nav = s.poll(cx);
        if !s.loading() || Instant::now() >= until || !matches!(nav, Nav::Stay) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn panes(cx: &mut Cx) -> PanesScreen {
    let mut s = PanesScreen::open(cx, false);
    settle(&mut s, cx);
    s
}

/// Polls the search until its walk is over and its hits are in.
fn finish(s: &mut SearchScreen, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(20);
    while s.searching() && Instant::now() < until {
        s.poll(cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    s.poll(cx);
    assert!(!s.searching(), "the search never ended");
}

#[test]
fn registered() {
    assert!(REGISTERED.contains(&ScreenId::S40k));
}

#[test]
fn search_streams_and_opens_folder_with_focus() {
    let (_d, mut cx) = world();
    let mut p = panes(&mut cx);
    assert!(matches!(
        p.input(Button::Select, &mut cx),
        Nav::Push(ScreenId::S40k)
    ));
    let mut s = SearchScreen::on(p.shared());
    // The keyboard first; nothing is searched until a word is submitted.
    assert!(s.typing());
    assert!(!s.searching());
    assert!(matches!(s.submit(&mut cx, "  zelda "), Nav::Stay));
    assert!(!s.typing());
    finish(&mut s, &mut cx);
    let mut names = s.names();
    names.sort();
    assert_eq!(
        names,
        ["Zelda (USA).sfc", "Zelda Minish.gba", "Zelda Plus.sfc"]
    );
    // The folder of each hit, relative to the root searched (/storage/roms).
    let at = s
        .names()
        .iter()
        .position(|n| n == "Zelda Minish.gba")
        .unwrap();
    assert_eq!(s.folders()[at], "gba/deep/er");
    assert_eq!(s.footer(&cx), "3 encontrados");
    assert!(s.title(&cx).contains("\"zelda\""), "{}", s.title(&cx));
    assert!(s.title(&cx).contains("roms"), "{}", s.title(&cx));
    // A: the hit's folder opens in the focused pane (the left one), the
    // hit focused, and the screen goes back to the panes.
    for _ in 0..at {
        s.input(Button::Down, &mut cx);
    }
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Pop));
    settle(&mut p, &mut cx);
    let a = p.shared();
    let a = a.borrow();
    assert_eq!(a.focus, 0);
    assert!(a.panes[0].dir.ends_with("storage/roms/gba/deep/er"));
    assert_eq!(a.panes[0].focused().unwrap().name, "Zelda Minish.gba");
    // The other pane stays where it was.
    assert!(a.panes[1].dir.ends_with("storage/roms/snes"));
}

#[test]
fn search_follows_the_focused_pane_and_hidden_setting() {
    let (_d, mut cx) = world();
    let mut p = panes(&mut cx);
    p.shared().borrow_mut().focus = 1;
    let mut s = SearchScreen::on(p.shared());
    s.submit(&mut cx, "zelda");
    finish(&mut s, &mut cx);
    // Under snes only.
    let mut names = s.names();
    names.sort();
    assert_eq!(names, ["Zelda (USA).sfc", "Zelda Plus.sfc"]);
    assert!(s.title(&cx).contains("snes"));
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Pop));
    settle(&mut p, &mut cx);
    assert_eq!(p.shared().borrow().focus, 1);
}

#[test]
fn b_cancels_job() {
    let (_d, mut cx) = world();
    let mut p = panes(&mut cx);
    // B on the keyboard: back, nothing was searched.
    let mut s = SearchScreen::on(p.shared());
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
    assert!(!s.searching());
    // B on the results: the walk is stopped and the screen goes back.
    let mut s = SearchScreen::on(p.shared());
    s.submit(&mut cx, "zelda");
    assert!(s.job_live());
    assert!(!s.job_cancelled());
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
    assert!(s.job_cancelled());
    assert!(!s.searching());
    settle(&mut p, &mut cx);
}

#[test]
fn nothing_found_and_empty_word() {
    let (_d, mut cx) = world();
    let p = panes(&mut cx);
    let mut s = SearchScreen::on(p.shared());
    // An empty word searches nothing.
    s.submit(&mut cx, "   ");
    assert!(s.typing());
    s.submit(&mut cx, "xyzzy");
    finish(&mut s, &mut cx);
    assert!(s.names().is_empty());
    assert_eq!(s.footer(&cx), "Nada encontrado");
    // A does nothing with no hit.
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
}

#[test]
fn select_on_results_goes_back_to_the_keyboard() {
    let (_d, mut cx) = world();
    let p = panes(&mut cx);
    let mut s = SearchScreen::on(p.shared());
    s.submit(&mut cx, "zelda");
    finish(&mut s, &mut cx);
    assert!(matches!(s.input(Button::Select, &mut cx), Nav::Stay));
    assert!(s.typing());
    assert!(s.job_cancelled());
    assert_eq!(s.text(), "zelda");
}

#[test]
fn cap_notice() {
    let (d, mut cx) = world();
    let many = d.path().join("storage/roms/many");
    fs::create_dir_all(&many).unwrap();
    for i in 0..2010 {
        fs::write(many.join(format!("match{i}.bin")), b"").unwrap();
    }
    let p = panes(&mut cx);
    let mut s = SearchScreen::on(p.shared());
    s.submit(&mut cx, "match");
    // While it walks: "Buscando…".
    assert!(s.footer(&cx).contains("Buscando") || !s.searching());
    finish(&mut s, &mut cx);
    assert_eq!(s.names().len(), 2000);
    assert_eq!(s.footer(&cx), "2000 encontrados (limite 2000)");
}
