//! Arquivos' two panes (S40a): driven with buttons on a temp tree standing
//! for the console's file system (`Cx::root`), as files_screens.rs drives
//! S16. Nothing here touches a path outside the temp tree.
use archr_player::app::Cx;
use archr_player::arquivos::{installed, Arquivos, Clip, Column, PanesScreen, PlacesScreen, Probe};
use archr_player::files::mounts::{Fs, Mount};
use archr_player::files::places::{State, STATE};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::screens::{self, REGISTERED};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MIB: u64 = 1_048_576;

fn sized(path: &Path, len: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::File::create(path).unwrap().set_len(len).unwrap();
}

/// `storage/roms` with `snes` (a 4 MiB and a 512 KiB game) and `gba`, the
/// panes saved on them.
fn world() -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let roms = dir.path().join("storage/roms");
    sized(&roms.join("snes/Chrono Trigger (USA).sfc"), 4 * MIB);
    sized(&roms.join("snes/F-Zero (USA).sfc"), 512 * 1024);
    sized(&roms.join("gba/Golden Sun (USA).gba"), 8 * MIB);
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

fn open(cx: &mut Cx, standalone: bool) -> PanesScreen {
    let mut s = PanesScreen::open(cx, standalone);
    settle(&mut s, cx);
    s
}

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

#[test]
fn ids_and_registered() {
    assert!(REGISTERED.contains(&ScreenId::S40a));
    assert!(REGISTERED.contains(&ScreenId::S40b));
    for id in [
        ScreenId::S40c,
        ScreenId::S40d,
        ScreenId::S40e,
        ScreenId::S40f,
        ScreenId::S40l,
        ScreenId::S40o,
        ScreenId::S40g,
        ScreenId::S40j,
        ScreenId::S40i,
        ScreenId::S40k,
        ScreenId::S40h,
        ScreenId::S40m,
        ScreenId::S40q,
        ScreenId::S40n,
    ] {
        assert!(REGISTERED.contains(&id), "{id:?}");
    }
    let id = ScreenId::S40n;
    assert_eq!(ScreenId::parse(id.code()), Some(id));
    assert_eq!(ScreenId::S40a.code(), "s40a");
    assert_eq!(ScreenId::parse("s40q"), Some(ScreenId::S40q));
}

#[test]
fn opens_on_the_saved_folders() {
    let (_dir, mut cx) = world();
    let s = open(&mut cx, false);
    let a = s.shared();
    let a = a.borrow();
    assert_eq!(a.panes[0].dir, cx.at("/storage/roms/snes"));
    assert_eq!(a.panes[1].dir, cx.at("/storage/roms/gba"));
    assert_eq!(a.names(0), ["Chrono Trigger (USA).sfc", "F-Zero (USA).sfc"]);
    assert_eq!(a.names(1), ["Golden Sun (USA).gba"]);
    assert_eq!(a.focus, 0);
}

#[test]
fn l1_r1_switch_focus() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    assert_eq!(s.shared().borrow().focus, 0);
    press(&mut s, &mut cx, Button::R);
    assert_eq!(s.shared().borrow().focus, 1);
    // ↓ moves the focused pane only.
    press(&mut s, &mut cx, Button::Down);
    {
        let a = s.shared();
        let a = a.borrow();
        assert_eq!(a.panes[0].scroll.focus, 0);
    }
    press(&mut s, &mut cx, Button::L);
    assert_eq!(s.shared().borrow().focus, 0);
    press(&mut s, &mut cx, Button::Down);
    assert_eq!(s.shared().borrow().panes[0].scroll.focus, 1);
}

#[test]
fn x_marks_and_status_counts_size() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    assert_eq!(s.status(&cx), None);
    press(&mut s, &mut cx, Button::X);
    {
        let a = s.shared();
        let a = a.borrow();
        assert!(a.panes[0]
            .marked
            .contains(&cx.at("/storage/roms/snes/Chrono Trigger (USA).sfc")));
        // X goes on to the next line.
        assert_eq!(a.panes[0].scroll.focus, 1);
    }
    assert_eq!(s.status(&cx).as_deref(), Some("1 selecionado · 4,0 MB"));
    press(&mut s, &mut cx, Button::X);
    assert_eq!(s.status(&cx).as_deref(), Some("2 selecionados · 4,5 MB"));
    // X again on a marked line takes the mark off (the last line keeps
    // the focus: Up is the first).
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::X);
    assert_eq!(s.status(&cx).as_deref(), Some("1 selecionado · 512 KB"));
}

#[test]
fn b_goes_up_with_the_focus_on_the_folder_left() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Stay));
    let a = s.shared();
    let a = a.borrow();
    assert_eq!(a.panes[0].dir, cx.at("/storage/roms"));
    let at = a.panes[0].scroll.focus;
    assert_eq!(a.names(0)[at], "snes");
}

#[test]
fn b_at_shortcut_root_opens_places() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    press(&mut s, &mut cx, Button::B);
    assert_eq!(s.shared().borrow().panes[0].dir, cx.at("/storage/roms"));
    // /storage/roms is the Jogos shortcut: B there opens Locais.
    assert!(matches!(
        press(&mut s, &mut cx, Button::B),
        Nav::Push(ScreenId::S40b)
    ));
}

#[test]
fn read_only_folder_shows_lock_and_greys_paste() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    {
        let a = s.shared();
        let mut a = a.borrow_mut();
        a.mounts = vec![Mount {
            root: PathBuf::from("/storage/roms/gba"),
            dev: 0,
            source: "/dev/sda1".into(),
            fs: Fs::Vfat,
            read_only: true,
        }];
        a.refresh(1);
        a.clip = Some(Clip {
            paths: vec![cx.at("/storage/roms/snes/F-Zero (USA).sfc")],
            cut: false,
            from: cx.at("/storage/roms/snes"),
        });
    }
    settle(&mut s, &mut cx);
    let a = s.shared();
    let a = a.borrow();
    assert!(a.panes[1].lock, "a read-only mount");
    assert!(!a.can_paste(1));
    assert!(!a.panes[0].lock);
    assert!(a.can_paste(0));
}

#[test]
fn protected_folder_shows_lock() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    // /storage/roms: the engine never writes into its root.
    press(&mut s, &mut cx, Button::B);
    let a = s.shared();
    let a = a.borrow();
    assert!(a.panes[0].lock);
    assert!(!a.can_paste(0));
}

#[test]
fn select_all_on_truncated_listing_says_so() {
    let (dir, mut cx) = world();
    let big = dir.path().join("storage/roms/big");
    fs::create_dir_all(&big).unwrap();
    for i in 0..4097 {
        fs::File::create(big.join(format!("{i:05}.bin"))).unwrap();
    }
    let mut s = open(&mut cx, false);
    s.shared().borrow_mut().go(0, big.clone(), None);
    settle(&mut s, &mut cx);
    assert!(s.shared().borrow().panes[0].listing.truncated);
    cx.toast = None;
    s.select_all(&mut cx);
    assert_eq!(s.shared().borrow().panes[0].marked.len(), 4096);
    assert_eq!(
        toast(&cx).as_deref(),
        Some("Só os 4096 primeiros foram selecionados")
    );
}

#[test]
fn select_all_on_whole_listing_says_nothing() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    cx.toast = None;
    s.select_all(&mut cx);
    assert_eq!(s.shared().borrow().panes[0].marked.len(), 2);
    assert_eq!(toast(&cx), None);
    assert_eq!(s.status(&cx).as_deref(), Some("2 selecionados · 4,5 MB"));
}

#[test]
fn pane_on_vanished_mount_falls_back_to_places() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    cx.toast = None;
    fs::remove_dir_all(dir.path().join("storage/roms/snes")).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    let nav = loop {
        let nav = s.poll(&mut cx);
        if !matches!(nav, Nav::Stay) || Instant::now() >= until {
            break nav;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(matches!(nav, Nav::Push(ScreenId::S40b)));
    assert!(toast(&cx).is_some());
    // The pane left the folder that is gone (never a panic, never a
    // listing of nothing).
    settle(&mut s, &mut cx);
    let a = s.shared();
    let a = a.borrow();
    assert!(a.panes[0].dir.is_dir());
    assert_eq!(a.panes[1].dir, cx.at("/storage/roms/gba"));
}

#[test]
fn standalone_b_at_places_exits() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, true);
    press(&mut s, &mut cx, Button::B);
    assert!(matches!(
        press(&mut s, &mut cx, Button::B),
        Nav::Push(ScreenId::S40b)
    ));
    let mut places = screens::build(ScreenId::S40b, &mut cx);
    assert_eq!(places.id(), ScreenId::S40b);
    settle(places.as_mut(), &mut cx);
    // Locais is Arquivos' top level: B leaves the app (once the state is
    // saved).
    assert!(matches!(
        press(places.as_mut(), &mut cx, Button::B),
        Nav::Exit
    ));
}

#[test]
fn in_player_b_at_places_pops() {
    let (_dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    press(&mut s, &mut cx, Button::B);
    assert!(matches!(
        press(&mut s, &mut cx, Button::B),
        Nav::Push(ScreenId::S40b)
    ));
    let mut places = screens::build(ScreenId::S40b, &mut cx);
    settle(places.as_mut(), &mut cx);
    assert!(matches!(
        press(places.as_mut(), &mut cx, Button::B),
        Nav::Pop
    ));
    // The panes under it leave too: back to the screen that opened
    // Arquivos, no trap between the panes and Locais.
    assert!(matches!(s.poll(&mut cx), Nav::Pop));
}

#[test]
fn l2_r2_jump_rows() {
    let (dir, mut cx) = world();
    let many = dir.path().join("storage/roms/many");
    for i in 0..20 {
        sized(&many.join(format!("{i:02}.bin")), 1);
    }
    let mut s = open(&mut cx, false);
    s.shared().borrow_mut().go(0, many, None);
    settle(&mut s, &mut cx);
    s.trigger(archr_player::nav::Trigger::R2, &mut cx);
    assert_eq!(
        s.shared().borrow().panes[0].scroll.focus,
        archr_player::files::JUMP
    );
    s.trigger(archr_player::nav::Trigger::L2, &mut cx);
    assert_eq!(s.shared().borrow().panes[0].scroll.focus, 0);
}

#[test]
fn header_says_where_it_was_opened_from() {
    let (_dir, mut cx) = world();
    let s = open(&mut cx, true);
    assert_eq!(s.crumb(&cx), "Módulos");
    let s = open(&mut cx, false);
    assert_eq!(s.crumb(&cx), "Archer Player");
}

#[test]
fn installed_needs_the_script_and_the_marker() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    let marker = cx.at("/storage/.config/archr-launcher/system-apps");
    // No start script: off.
    assert!(!installed(&cx));
    sized(&cx.at("/usr/bin/start_archfiles.sh"), 10);
    // Script and no marker: on (Arquivos is on by default).
    assert!(installed(&cx));
    // A marker without arquivos: switched off.
    sized(&marker, 0);
    assert!(!installed(&cx));
    fs::write(&marker, "outro\narquivos-extra\n").unwrap();
    assert!(!installed(&cx));
    fs::write(&marker, "outro\narquivos\n").unwrap();
    assert!(installed(&cx));
}

/// Polls the panes until they move to another screen (at most 5 s).
fn until_nav(s: &mut PanesScreen, cx: &mut Cx) -> Nav {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let nav = s.poll(cx);
        if !matches!(nav, Nav::Stay) || Instant::now() >= until {
            return nav;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A pane on `storage/roms/usb`, a mount of its own (device `dev`), the
/// mount table now without it.
fn on_usb(dev: impl Fn(u64) -> u64) -> (tempfile::TempDir, Cx, PanesScreen) {
    use std::os::unix::fs::MetadataExt;
    let (dir, mut cx) = world();
    let usb = dir.path().join("storage/roms/usb");
    sized(&usb.join("jogo.gba"), 1);
    let real_dev = fs::metadata(&usb).unwrap().dev();
    let mut s = open(&mut cx, false);
    {
        let a = s.shared();
        let mut a = a.borrow_mut();
        a.mounts = vec![Mount {
            root: PathBuf::from("/storage/roms/usb"),
            dev: dev(real_dev),
            source: "/dev/sda1".into(),
            fs: Fs::Vfat,
            read_only: false,
        }];
        a.mount_source = std::sync::Arc::new(Vec::new);
        a.go(0, usb, None);
    }
    settle(&mut s, &mut cx);
    cx.toast = None;
    (dir, cx, s)
}

#[test]
fn removed_device_says_so() {
    let (dir, mut cx, mut s) = on_usb(|d| d);
    fs::remove_dir_all(dir.path().join("storage/roms/usb")).unwrap();
    assert!(matches!(
        until_nav(&mut s, &mut cx),
        Nav::Push(ScreenId::S40b)
    ));
    assert_eq!(toast(&cx).as_deref(), Some("O dispositivo foi removido"));
    assert!(
        s.shared().borrow().mounts.is_empty(),
        "the table read again"
    );
}

#[test]
fn mount_point_left_behind_counts_as_removed() {
    // The folder is still there, but no longer on the device it was on.
    let (_dir, mut cx, mut s) = on_usb(|d| d + 1);
    assert!(matches!(
        until_nav(&mut s, &mut cx),
        Nav::Push(ScreenId::S40b)
    ));
    assert_eq!(toast(&cx).as_deref(), Some("O dispositivo foi removido"));
}

#[test]
fn a_modal_on_top_keeps_the_events_for_the_panes() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, false);
    fs::remove_dir_all(dir.path().join("storage/roms/snes")).unwrap();
    // A modal over the panes ticks the shared state: the work goes on, the
    // event waits.
    let a = s.shared();
    let until = Instant::now() + Duration::from_secs(5);
    while a.borrow().events().is_empty() && Instant::now() < until {
        a.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(a.borrow().events().len(), 1);
    assert!(toast(&cx).is_none());
    // Back on top, the panes act on it.
    assert!(matches!(s.poll(&mut cx), Nav::Push(ScreenId::S40b)));
    assert!(toast(&cx).is_some());
    assert!(a.borrow().events().is_empty());
}

#[test]
fn truncated_toast_only_when_the_folder_is_opened() {
    let (dir, mut cx) = world();
    let big = dir.path().join("storage/roms/big");
    fs::create_dir_all(&big).unwrap();
    for i in 0..4097 {
        fs::File::create(big.join(format!("{i:05}.bin"))).unwrap();
    }
    let mut s = open(&mut cx, false);
    cx.toast = None;
    s.shared().borrow_mut().go(0, big.clone(), None);
    settle(&mut s, &mut cx);
    assert_eq!(
        toast(&cx).as_deref(),
        Some("Mostrando os primeiros 4096 itens")
    );
    cx.toast = None;
    // Written from outside: listed again by the look, no toast again.
    fs::File::create(big.join("nova.bin")).unwrap();
    let until = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < until {
        s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(toast(&cx), None);
}

#[test]
fn the_mockup_capture_is_the_launchers_arquivos() {
    let fx = archr_player::fixture::Mockups::create().unwrap();
    let mut cx = Cx::fixture(640, 480);
    fx.apply(&mut cx, ScreenId::S40a);
    match &cx.pending {
        Some(screens::Open::Arquivos(archr_player::arquivos::Shared(a))) => {
            assert!(a.borrow().standalone, "the mock-up's header: Módulos")
        }
        _ => panic!("S40a's capture opens a standalone Arquivos"),
    }
}

#[test]
fn a_screen_not_built_yet_is_cheap_and_leaves() {
    let mut cx = Cx::fixture(640, 480);
    let mut s = screens::build(ScreenId::S40n, &mut cx);
    assert!(!s.loading());
    assert!(matches!(s.poll(&mut cx), Nav::Stay));
    assert!(matches!(s.input(Button::B, &mut cx), Nav::Pop));
}

// ---- Task 21: the player's Files card and the standalone entry ----

/// The player's Files card (the home's second), chosen with A.
fn files_card(cx: &mut Cx) -> Nav {
    use archr_player::screens::home::{Card, Focus, Home};
    let mut home = Home::new(cx);
    Screen::input(&mut home, Button::Right, cx);
    assert_eq!(home.focus(), Focus::Card(Card::Files));
    Screen::input(&mut home, Button::A, cx)
}

#[test]
fn home_files_opens_s40a_when_marker() {
    let (_dir, mut cx) = world();
    sized(&cx.at(archr_player::arquivos::START_SCRIPT), 10);
    // No marker yet: Arquivos is on by default.
    assert!(matches!(files_card(&mut cx), Nav::Push(ScreenId::S40a)));
    let marker = cx.at(archr_player::arquivos::SYSTEM_APPS);
    sized(&marker, 0);
    fs::write(&marker, "arquivos\n").unwrap();
    assert!(matches!(files_card(&mut cx), Nav::Push(ScreenId::S40a)));
}

#[test]
fn home_files_opens_s16a_without_marker() {
    let (_dir, mut cx) = world();
    // Not installed (no start script): the player's own files (S16a).
    assert!(matches!(files_card(&mut cx), Nav::Push(ScreenId::S16a)));
    // Installed but switched off (the marker does not list it).
    sized(&cx.at(archr_player::arquivos::START_SCRIPT), 10);
    sized(&cx.at(archr_player::arquivos::SYSTEM_APPS), 0);
    assert!(matches!(files_card(&mut cx), Nav::Push(ScreenId::S16a)));
}

/// Polls the stack's top until it stops loading (at most 10 s).
fn settle_stack(stack: &mut archr_player::nav::Stack, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(10);
    let mut build = |id: ScreenId, cx: &mut Cx| screens::build(id, cx);
    while Instant::now() < until {
        assert!(stack.poll(cx, &mut build));
        if !stack.top().loading() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn standalone_starts_on_the_panes_and_quits_at_places() {
    let (_dir, mut cx) = world();
    let mut stack = archr_player::app::arquivos_stack(&mut cx, None);
    // No splash, no first-run steps, no home under it.
    assert_eq!(stack.depth(), 1);
    assert_eq!(stack.top_id(), ScreenId::S40a);
    settle_stack(&mut stack, &mut cx);
    let mut build = |id: ScreenId, cx: &mut Cx| screens::build(id, cx);
    // snes → roms (a Locais root) → Locais; B there leaves the app.
    assert!(stack.input(Button::B, &mut cx, &mut build));
    settle_stack(&mut stack, &mut cx);
    assert!(stack.input(Button::B, &mut cx, &mut build));
    assert_eq!(stack.top_id(), ScreenId::S40b);
    // B at Locais quits (at once, or once Locais has saved the state).
    let mut alive = stack.input(Button::B, &mut cx, &mut build);
    let until = Instant::now() + Duration::from_secs(5);
    while alive && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
        alive = stack.poll(&mut cx, &mut build);
    }
    assert!(!alive, "B at Locais quits");
    assert_eq!(cx.exit_code, 0);
}

#[test]
fn standalone_dir_opens_in_the_focused_pane() {
    use archr_player::arquivos::Arquivos;
    let (dir, mut cx) = world();
    let gba = PathBuf::from("/storage/roms/gba");
    let a = Arquivos::open_at(&cx, true, Some(gba)).shared();
    let mut s = PanesScreen::on(a);
    settle(&mut s, &mut cx);
    {
        let a = s.shared();
        let a = a.borrow();
        assert!(a.standalone);
        assert_eq!(a.focus, 0);
        assert_eq!(a.panes[0].dir, dir.path().join("storage/roms/gba"));
        assert_eq!(a.names(0), ["Golden Sun (USA).gba"]);
        // The other pane stays on its saved folder.
        assert_eq!(a.panes[1].dir, dir.path().join("storage/roms/gba"));
    }
    // A folder that is not there: the saved one.
    let a = Arquivos::open_at(&cx, true, Some(PathBuf::from("/storage/roms/nope"))).shared();
    let mut s = PanesScreen::on(a);
    settle(&mut s, &mut cx);
    assert_eq!(
        s.shared().borrow().panes[0].dir,
        dir.path().join("storage/roms/snes")
    );
}

// ---------------------------------------------------------------- S40b

const GIB: u64 = 1 << 30;

fn mount(root: &str, source: &str, fs: Fs) -> Mount {
    Mount {
        root: PathBuf::from(root),
        dev: 0,
        source: source.into(),
        fs,
        read_only: false,
    }
}

/// The main card, and the 2nd card when `card2` (its folder made).
fn card_mounts(dir: &Path, card2: bool) -> Vec<Mount> {
    let mut m = vec![mount("/storage", "/dev/mmcblk0", Fs::Ext4)];
    if card2 {
        fs::create_dir_all(dir.join("roms2")).unwrap();
        m.push(mount("/roms2", "/dev/mmcblk1", Fs::Exfat));
    }
    m
}

/// The shortcuts' folders of the fixture tree (a missing one is hidden).
fn shortcut_dirs(dir: &Path) {
    for d in ["bios", "ports", "music", "videos"] {
        fs::create_dir_all(dir.join("storage/roms").join(d)).unwrap();
    }
    fs::create_dir_all(dir.join("storage/.config")).unwrap();
}

/// The panes, then Locais over them (as B at a root pushes it), with
/// `mounts` as the console's table and the mock-up's free/total.
fn places_over(
    dir: &Path,
    cx: &mut Cx,
    standalone: bool,
    mounts: Vec<Mount>,
) -> (PanesScreen, PlacesScreen) {
    shortcut_dirs(dir);
    let s = open(cx, standalone);
    {
        let a = s.shared();
        let mut a = a.borrow_mut();
        a.mount_source = std::sync::Arc::new(move || mounts.clone());
        a.probe = Probe {
            space: std::sync::Arc::new(|root: &Path| {
                if root.ends_with("roms2") {
                    (201 * GIB, 238 * GIB)
                } else {
                    ((58.2 * GIB as f64) as u64, 119 * GIB)
                }
            }),
            label: std::sync::Arc::new(|source: &str| {
                (source == "/dev/mmcblk0").then(|| "ROMS".to_owned())
            }),
        };
    }
    let mut p = PlacesScreen::on(s.shared());
    settle(&mut p, cx);
    (s, p)
}

#[test]
fn places_hide_missing_card2() {
    let (dir, mut cx) = world();
    let (_s, p) = places_over(dir.path(), &mut cx, false, card_mounts(dir.path(), false));
    let names = p.names(Column::Shortcuts);
    assert_eq!(
        names,
        [
            "Jogos",
            "BIOS",
            "Ports",
            "Músicas",
            "Vídeos",
            "Configurações",
            "Sistema"
        ]
    );
    let (dir, mut cx) = world();
    let (_s, p) = places_over(dir.path(), &mut cx, false, card_mounts(dir.path(), true));
    assert!(p.names(Column::Shortcuts).iter().any(|n| n == "2º cartão"));
}

#[test]
fn a_opens_in_focused_pane() {
    let (dir, mut cx) = world();
    let (mut s, mut p) = places_over(dir.path(), &mut cx, false, card_mounts(dir.path(), false));
    s.shared().borrow_mut().focus = 1;
    // BIOS, the second shortcut.
    press(&mut p, &mut cx, Button::Down);
    assert!(matches!(press(&mut p, &mut cx, Button::A), Nav::Pop));
    settle(&mut s, &mut cx);
    let a = s.shared();
    let a = a.borrow();
    assert_eq!(a.panes[1].dir, cx.at("/storage/roms/bios"));
    assert_eq!(a.panes[0].dir, cx.at("/storage/roms/snes"));
    // Going there is the user's: it is the first recent.
    assert_eq!(a.state.recents[0], PathBuf::from("/storage/roms/bios"));
}

#[test]
fn y_toggles_favorite_and_saves() {
    let (dir, mut cx) = world();
    let (s, mut p) = places_over(dir.path(), &mut cx, false, card_mounts(dir.path(), false));
    // Into the panes' recents: snes and gba were visited (B up to roms).
    {
        let a = s.shared();
        let mut a = a.borrow_mut();
        let snes = cx.at("/storage/roms/snes");
        a.go(0, snes, None);
    }
    settle(&mut p, &mut cx);
    assert!(p.names(Column::Favorites).is_empty());
    assert_eq!(p.names(Column::Recents)[0], "snes");
    // → to the favorites (empty: skipped), the recents; Y on snes.
    press(&mut p, &mut cx, Button::Right);
    assert_eq!(p.column(), Column::Recents);
    press(&mut p, &mut cx, Button::Y);
    assert_eq!(toast(&cx).as_deref(), Some("Adicionado aos favoritos"));
    assert_eq!(p.names(Column::Favorites), ["snes"]);
    let saved = State::load(&cx.at(STATE));
    assert_eq!(saved.favorites, [PathBuf::from("/storage/roms/snes")]);
    // Y on the favorite takes it off, and that is saved too.
    press(&mut p, &mut cx, Button::Left);
    assert_eq!(p.column(), Column::Favorites);
    press(&mut p, &mut cx, Button::Y);
    assert_eq!(toast(&cx).as_deref(), Some("Removido dos favoritos"));
    assert!(p.names(Column::Favorites).is_empty());
    assert!(State::load(&cx.at(STATE)).favorites.is_empty());
}

#[test]
fn storage_band_shows_free_of_total() {
    let (dir, mut cx) = world();
    let (_s, p) = places_over(dir.path(), &mut cx, false, card_mounts(dir.path(), true));
    let cards = p.storage_lines();
    assert_eq!(cards.len(), 2);
    assert_eq!(
        cards[0],
        [
            "Cartão principal",
            "mmcblk0 · ROMS",
            "58,2 GB livres",
            "de 119 GB"
        ]
    );
    assert_eq!(
        cards[1],
        ["2º cartão", "mmcblk1 · exFAT", "201 GB livres", "de 238 GB"]
    );
    // The bar: what is used.
    let used = p.storage_used();
    assert!((used[0] - (1. - 58.2 / 119.)).abs() < 0.01, "{used:?}");
}

#[test]
fn lixeira_row_only_when_trash_not_empty() {
    let (dir, mut cx) = world();
    let (_s, p) = places_over(dir.path(), &mut cx, false, card_mounts(dir.path(), false));
    assert_eq!(
        p.names(Column::Shortcuts).last().map(String::as_str),
        Some("Sistema")
    );
    // Something in the main card's trash.
    let (dir, mut cx) = world();
    let trash = dir.path().join("storage/.Trash-0");
    sized(&trash.join("files/velho.txt"), 3);
    fs::create_dir_all(trash.join("info")).unwrap();
    fs::write(
        trash.join("info/velho.txt.trashinfo"),
        "[Trash Info]\nPath=/storage/roms/velho.txt\nDeletionDate=2026-12-20T10:00:00\n",
    )
    .unwrap();
    let (_s, mut p) = places_over(dir.path(), &mut cx, false, card_mounts(dir.path(), false));
    let names = p.names(Column::Shortcuts);
    assert_eq!(names.last().map(String::as_str), Some("Lixeira"));
    for _ in 1..names.len() {
        press(&mut p, &mut cx, Button::Down);
    }
    assert!(matches!(
        press(&mut p, &mut cx, Button::A),
        Nav::Push(ScreenId::S40j)
    ));
}

#[test]
fn a_quick_exit_never_saves_the_defaults() {
    let (_dir, cx) = world();
    let before = fs::read(cx.at(STATE)).unwrap();
    // Still opening (the state not read yet): nothing is saved.
    let mut a = Arquivos::open(&cx, true);
    assert!(!a.save_state());
    drop(a);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(fs::read(cx.at(STATE)).unwrap(), before);
}

#[test]
fn opening_keeps_the_recents_order() {
    let (_dir, mut cx) = world();
    let state = State {
        left: PathBuf::from("/storage/roms/snes"),
        right: PathBuf::from("/storage/roms/gone"),
        recents: vec![
            PathBuf::from("/storage/roms/gba"),
            PathBuf::from("/storage/roms/x"),
            PathBuf::from("/storage/roms/snes"),
        ],
        ..State::default()
    };
    state.save(&cx.at(STATE)).unwrap();
    let s = open(&mut cx, false);
    let a = s.shared();
    let a = a.borrow();
    // The right pane fell back to Jogos; nothing was visited.
    assert_eq!(a.panes[1].dir, cx.at("/storage/roms"));
    assert_eq!(a.state.recents, state.recents);
}

#[test]
fn a_listing_on_a_pulled_device_reads_the_mounts_again() {
    let (dir, mut cx, mut s) = on_usb(|d| d);
    let usb = dir.path().join("storage/roms/usb");
    fs::remove_dir_all(&usb).unwrap();
    // Opened by the user before the look saw it: the listing fails.
    s.shared().borrow_mut().go(0, usb, None);
    assert!(matches!(
        until_nav(&mut s, &mut cx),
        Nav::Push(ScreenId::S40b)
    ));
    assert_eq!(toast(&cx).as_deref(), Some("O dispositivo foi removido"));
    assert!(
        s.shared().borrow().mounts.is_empty(),
        "the table read again"
    );
}

#[test]
fn places_draw_before_the_places_are_known() {
    // B on Jogos pushes Locais at once: its first frame comes before the
    // worker has looked at the shortcuts (every column empty).
    let (_dir, mut cx) = world();
    let s = open(&mut cx, true);
    let mut p = PlacesScreen::on(s.shared());
    archr_player::app::draw_ms(&mut p, &cx, 1).expect("an off-screen canvas");
}
