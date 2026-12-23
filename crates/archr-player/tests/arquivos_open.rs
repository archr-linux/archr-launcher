//! What A does on a file in Arquivos' panes (S40a), by kind: the run
//! question for a script or a program, the output shown in the app (S40n),
//! the full-screen handoff (exit 43) and the media S16 plays the same way.
//! Driven with buttons on a temp tree standing for the console's file
//! system (`Cx::root`); the scripts run are the test's own, in it.
use archr_player::app::Cx;
use archr_player::arquivos::{OutputScreen, PanesScreen};
use archr_player::daemon::DaemonLink;
use archr_player::files::places::{State, STATE};
use archr_player::files::run::{RunStatus, EXIT_RUN, RUN_FILE};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::screens::files::FilesScreen;
use archr_player::screens::REGISTERED;
use archr_player_proto::{Command, Kind};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CUPHEAD: &str = "/storage/roms/ports/cuphead";
const MUSIC: &str = "/storage/roms/music";

fn put(path: &Path, mode: u32, data: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Cuphead's folder (a script, a program, a text, a data file) on the
/// left pane, a folder of songs on the right; the runtime folder made.
fn world(script: &str) -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    cx.daemon = DaemonLink::recording();
    let game = cx.at(CUPHEAD);
    put(&game.join("start.sh"), 0o644, script.as_bytes());
    put(&game.join("run"), 0o755, b"#!/bin/sh\necho programa\n");
    put(&game.join("notes.txt"), 0o644, b"Cuphead\n");
    put(&game.join("data.bin"), 0o644, b"\x00\x01");
    let music = cx.at(MUSIC);
    for n in ["a.mp3", "b.mp3", "c.mp3"] {
        put(&music.join(n), 0o644, b"ID3");
    }
    put(&music.join("notes.txt"), 0o644, b"x");
    fs::create_dir_all(cx.at("/run")).unwrap();
    let state = State {
        left: PathBuf::from(CUPHEAD),
        right: PathBuf::from(MUSIC),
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

fn panes(cx: &mut Cx) -> PanesScreen {
    let mut s = PanesScreen::open(cx, false);
    settle(&mut s, cx);
    s
}

/// The focus of pane `pane` on `name`.
fn focus_on(s: &mut PanesScreen, cx: &mut Cx, pane: usize, name: &str) {
    s.input(if pane == 0 { Button::L } else { Button::R }, cx);
    for _ in 0..16 {
        let at = {
            let a = s.shared();
            let a = a.borrow();
            a.panes[pane].focused().map(|e| e.name.clone())
        };
        if at.as_deref() == Some(name) {
            return;
        }
        s.input(Button::Down, cx);
    }
    panic!("{name} not in pane {pane}");
}

fn loads(cx: &Cx) -> Vec<(Kind, Vec<String>, usize)> {
    cx.daemon
        .sent()
        .iter()
        .filter_map(|c| match c {
            Command::Load {
                kind, items, start, ..
            } => Some((
                *kind,
                items.iter().map(|i| i.path.clone()).collect(),
                *start,
            )),
            _ => None,
        })
        .collect()
}

fn pushed(nav: &Nav) -> Option<ScreenId> {
    match nav {
        Nav::Push(id) => Some(*id),
        _ => None,
    }
}

/// The output screen as the stack builds it after "Ver a saída aqui".
fn output(s: &mut PanesScreen, cx: &mut Cx) -> OutputScreen {
    focus_on(s, cx, 0, "start.sh");
    assert!(matches!(press(s, cx, Button::A), Nav::Stay));
    let nav = press(s, cx, Button::A);
    assert_eq!(pushed(&nav), Some(ScreenId::S40n));
    OutputScreen::build(cx)
}

/// Polls `s` until `done` or 10 s.
fn wait(s: &mut OutputScreen, cx: &mut Cx, done: impl Fn(&OutputScreen) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done(s) {
        assert!(Instant::now() < until, "timed out");
        s.poll(cx);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn output_is_registered() {
    assert!(REGISTERED.contains(&ScreenId::S40n));
}

#[test]
fn a_on_sh_asks_run_choice() {
    let (_d, mut cx) = world("echo oi\n");
    let mut s = panes(&mut cx);
    assert_eq!(s.run_menu(&cx), None);
    focus_on(&mut s, &mut cx, 0, "start.sh");
    assert!(matches!(press(&mut s, &mut cx, Button::A), Nav::Stay));
    assert_eq!(
        s.run_menu(&cx).unwrap(),
        ["Ver a saída aqui", "Em tela cheia", "Editar", "Cancelar"]
    );
    // B closes it, nothing written, nothing run.
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Stay));
    assert_eq!(s.run_menu(&cx), None);
    assert!(!cx.at("/run").join(RUN_FILE).exists());
    // A program: no Editar.
    focus_on(&mut s, &mut cx, 0, "run");
    press(&mut s, &mut cx, Button::A);
    assert_eq!(
        s.run_menu(&cx).unwrap(),
        ["Ver a saída aqui", "Em tela cheia", "Cancelar"]
    );
    // Cancelar closes it too.
    press(&mut s, &mut cx, Button::Down);
    press(&mut s, &mut cx, Button::Down);
    assert!(matches!(press(&mut s, &mut cx, Button::A), Nav::Stay));
    assert_eq!(s.run_menu(&cx), None);
    assert_eq!(cx.exit_code, 0);
}

#[test]
fn editar_opens_the_editor_on_the_script() {
    let (_d, mut cx) = world("echo oi\n");
    let mut s = panes(&mut cx);
    focus_on(&mut s, &mut cx, 0, "start.sh");
    press(&mut s, &mut cx, Button::A);
    press(&mut s, &mut cx, Button::Down);
    press(&mut s, &mut cx, Button::Down);
    let nav = press(&mut s, &mut cx, Button::A);
    assert_eq!(pushed(&nav), Some(ScreenId::S40h));
    assert_eq!(
        s.shared().borrow().editing(),
        Some(cx.at(CUPHEAD).join("start.sh").as_path())
    );
}

#[test]
fn a_opens_text_in_the_editor_and_other_in_properties() {
    let (_d, mut cx) = world("echo oi\n");
    let mut s = panes(&mut cx);
    focus_on(&mut s, &mut cx, 0, "notes.txt");
    assert_eq!(
        pushed(&press(&mut s, &mut cx, Button::A)),
        Some(ScreenId::S40h)
    );
    assert_eq!(
        s.shared().borrow().editing(),
        Some(cx.at(CUPHEAD).join("notes.txt").as_path())
    );
    focus_on(&mut s, &mut cx, 0, "data.bin");
    assert_eq!(
        pushed(&press(&mut s, &mut cx, Button::A)),
        Some(ScreenId::S40i)
    );
    assert_eq!(
        s.shared().borrow().subject(),
        [cx.at(CUPHEAD).join("data.bin")]
    );
    assert!(!s.shared().borrow().subject_perms());
}

#[test]
fn output_screen_streams_and_b_stops() {
    let (_d, mut cx) = world("echo um\necho dois\nexec sleep 30\n");
    let mut s = panes(&mut cx);
    let mut o = output(&mut s, &mut cx);
    assert_eq!(o.id(), ScreenId::S40n);
    wait(&mut o, &mut cx, |o| o.lines() == ["um", "dois"]);
    assert_eq!(o.status(), Some(RunStatus::Running));
    assert_eq!(o.title(&cx), "Executando start.sh…");
    assert!(o.follow());
    // ↑ turns auto-scroll off, START back on.
    o.input(Button::Up, &mut cx);
    assert!(!o.follow());
    o.input(Button::Start, &mut cx);
    assert!(o.follow());
    // B stops it (the screen stays), a second B closes.
    assert!(matches!(o.input(Button::B, &mut cx), Nav::Stay));
    wait(&mut o, &mut cx, |o| o.status() == Some(RunStatus::Stopped));
    assert_eq!(o.title(&cx), "Parado");
    assert_eq!(o.lines(), ["um", "dois"]);
    assert!(matches!(o.input(Button::B, &mut cx), Nav::Pop));
}

#[test]
fn output_says_the_exit_code_and_b_closes() {
    let (_d, mut cx) = world("echo \"em $(basename \"$PWD\")\"\nexit 3\n");
    let mut s = panes(&mut cx);
    let mut o = output(&mut s, &mut cx);
    wait(&mut o, &mut cx, |o| {
        o.status() == Some(RunStatus::Exited(3)) && !o.lines().is_empty()
    });
    assert_eq!(o.title(&cx), "Terminou (código 3)");
    // The script ran in its own folder.
    assert_eq!(o.lines(), ["em cuphead"]);
    assert!(matches!(o.input(Button::B, &mut cx), Nav::Pop));
}

#[test]
fn fullscreen_choice_writes_request_and_quits_43() {
    let (d, mut cx) = world("echo oi\n");
    let mut s = panes(&mut cx);
    focus_on(&mut s, &mut cx, 0, "start.sh");
    press(&mut s, &mut cx, Button::A);
    press(&mut s, &mut cx, Button::Down);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Exit));
    assert_eq!(cx.exit_code, EXIT_RUN);
    let f = d.path().join("run").join(RUN_FILE);
    assert_eq!(
        fs::metadata(&f).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
    // The absolute path, with the Mini-Player.
    assert_eq!(v["path"], cx.at(CUPHEAD).join("start.sh").to_str().unwrap());
    assert_eq!(v["mini"], true);
}

#[test]
fn a_program_without_execute_bit_is_not_offered() {
    let (_d, mut cx) = world("echo oi\n");
    let game = cx.at(CUPHEAD);
    // An ELF header with no x bit: a program the start script would skip.
    put(&game.join("elf"), 0o644, b"\x7fELF\x02\x01\x01");
    let mut s = panes(&mut cx);
    focus_on(&mut s, &mut cx, 0, "elf");
    assert!(matches!(press(&mut s, &mut cx, Button::A), Nav::Stay));
    assert_eq!(s.run_menu(&cx), None);
    assert_eq!(
        cx.toast.as_ref().map(|t| t.text.clone()).as_deref(),
        Some("Sem permissão de execução")
    );
}

#[test]
fn audio_opens_like_s16() {
    // S16 on the folder of songs.
    let (_d, mut cx) = world("echo oi\n");
    let music = cx.at(MUSIC);
    let mut f = FilesScreen::open_at(&mut cx, music);
    settle(&mut f, &mut cx);
    for _ in 0..f.names().iter().position(|n| *n == "b.mp3").unwrap() {
        f.input(Button::Down, &mut cx);
    }
    let s16 = press(&mut f, &mut cx, Button::A);
    let s16_load = loads(&cx);
    // Arquivos on the same folder.
    let (_d2, mut cx2) = world("echo oi\n");
    let mut s = panes(&mut cx2);
    focus_on(&mut s, &mut cx2, 1, "b.mp3");
    let s40 = press(&mut s, &mut cx2, Button::A);
    assert_eq!(pushed(&s16), Some(ScreenId::S08a));
    assert_eq!(pushed(&s40), pushed(&s16));
    let s40_load = loads(&cx2);
    assert_eq!(s16_load.len(), 1);
    assert_eq!(s40_load.len(), 1);
    let rel = |cx: &Cx, l: &(Kind, Vec<String>, usize)| {
        let root = cx.root.clone().unwrap();
        (
            l.0,
            l.1.iter()
                .map(|p| Path::new(p).strip_prefix(&root).unwrap().to_path_buf())
                .collect::<Vec<_>>(),
            l.2,
        )
    };
    assert_eq!(rel(&cx, &s16_load[0]), rel(&cx2, &s40_load[0]));
    let (kind, items, start) = rel(&cx2, &s40_load[0]);
    assert_eq!(kind, Kind::Music);
    assert_eq!(items.len(), 3);
    assert_eq!(start, 1);
}
