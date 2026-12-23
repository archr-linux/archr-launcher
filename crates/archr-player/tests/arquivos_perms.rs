//! Arquivos' permissions and properties (S40i), opened from the actions
//! over the panes on a temp tree standing for the console's file system
//! (`Cx::root`), its `/storage` an ext4, exFAT or read-only mount. Nothing
//! here touches a path outside the temp tree.
use archr_player::app::Cx;
use archr_player::arquivos::{ActionsScreen, PanesScreen, PropsScreen};
use archr_player::files::mounts::{Fs, Mount};
use archr_player::files::places::{State, STATE};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::screens::REGISTERED;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SCRIPT: &str = "storage/roms/ports/cuphead/start.sh";

fn write(path: &Path, data: &[u8], mode: u32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// `storage/roms/ports/cuphead` with `start.sh` (0755, "abc") and a
/// `data` folder of 3 + 4 bytes, the left pane saved on it.
fn world() -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join(SCRIPT), b"abc", 0o755);
    let data = dir.path().join("storage/roms/ports/cuphead/data");
    write(&data.join("a.bin"), b"123", 0o644);
    write(&data.join("sub/b.bin"), b"4567", 0o644);
    fs::create_dir_all(dir.path().join("storage/.config")).unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    let state = State {
        left: PathBuf::from("/storage/roms/ports/cuphead"),
        right: PathBuf::from("/storage/roms"),
        ..State::default()
    };
    state.save(&cx.at(STATE)).unwrap();
    (dir, cx)
}

fn storage(fs: Fs, read_only: bool) -> Vec<Mount> {
    vec![Mount {
        root: PathBuf::from("/storage"),
        dev: 0,
        source: "/dev/mmcblk0p2".into(),
        fs,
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

/// Polls `s` until `done` holds (at most 5 s).
fn until<S: Screen>(s: &mut S, cx: &mut Cx, done: impl Fn(&S, &Cx) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !done(s, cx) && Instant::now() < end {
        s.poll(cx);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

fn panes(cx: &mut Cx, mounts: Vec<Mount>) -> PanesScreen {
    let mut s = PanesScreen::open(cx, false);
    s.shared().borrow_mut().mount_source = std::sync::Arc::new(move || mounts.clone());
    settle(&mut s, cx);
    s
}

fn focus_on(s: &PanesScreen, name: &str) {
    let a = s.shared();
    let mut a = a.borrow_mut();
    let at = a.names(0).iter().position(|n| *n == name).unwrap();
    a.panes[0].scroll.focus = at;
}

/// Y, then `action` (Permissões or Propriedades) on `name`: S40i in the
/// menu's place.
fn open(s: &mut PanesScreen, cx: &mut Cx, name: &str, action: &str) -> PropsScreen {
    focus_on(s, name);
    assert!(matches!(press(s, cx, Button::Y), Nav::Push(ScreenId::S40c)));
    let mut menu = ActionsScreen::on(s.shared(), false);
    settle(&mut menu, cx);
    let labels: Vec<String> = menu.lines(cx).into_iter().map(|(l, _)| l).collect();
    let at = labels.iter().position(|l| l == action).unwrap();
    for _ in 0..at {
        press(&mut menu, cx, Button::Down);
    }
    assert!(matches!(
        press(&mut menu, cx, Button::A),
        Nav::Replace(ScreenId::S40i)
    ));
    let mut p = PropsScreen::on(s.shared());
    settle(&mut p, cx);
    p
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn props_is_registered() {
    assert!(REGISTERED.contains(&ScreenId::S40i));
}

#[test]
fn toggle_updates_octal_text() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Ext4, false));
    let mut p = open(&mut s, &mut cx, "start.sh", "Permissões");
    assert_eq!(p.octal(), "755");
    assert_eq!(p.mode_text(), "-rwxr-xr-x");
    assert_eq!(p.perms_reason(), None);
    // Grupo · GRAVAR, the mock-up's lit cell.
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::Right);
    press(&mut p, &mut cx, Button::A);
    assert_eq!(p.octal(), "775");
    assert_eq!(p.mode_text(), "-rwxrwxr-x");
    press(&mut p, &mut cx, Button::A);
    assert_eq!(p.octal(), "755");
    // Outros · EXECUTAR.
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::Right);
    press(&mut p, &mut cx, Button::A);
    assert_eq!(p.octal(), "754");
    assert_eq!(p.mode_text(), "-rwxr-xr--");
    // Nothing is written before X.
    assert_eq!(mode_of(&_dir.path().join(SCRIPT)), 0o755);
}

#[test]
fn apply_calls_chmod_with_mode() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Ext4, false));
    let mut p = open(&mut s, &mut cx, "start.sh", "Permissões");
    // Outros · GRAVAR on, Dono · EXECUTAR off: 0657.
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::Right);
    press(&mut p, &mut cx, Button::A);
    press(&mut p, &mut cx, Button::Up);
    press(&mut p, &mut cx, Button::Up);
    press(&mut p, &mut cx, Button::Right);
    press(&mut p, &mut cx, Button::A);
    assert_eq!(p.octal(), "657");
    assert!(p.can_apply());
    assert!(matches!(press(&mut p, &mut cx, Button::X), Nav::Stay));
    until(&mut p, &mut cx, |_, cx| toast(cx).is_some());
    assert_eq!(toast(&cx).as_deref(), Some("Permissões aplicadas"));
    assert_eq!(mode_of(&dir.path().join(SCRIPT)), 0o657);
    // Read again: what the file now has.
    until(&mut p, &mut cx, |p, _| !p.loading());
    assert_eq!(p.octal(), "657");
    assert!(!s.shared().borrow().busy());
}

#[test]
fn perms_disabled_on_exfat_with_reason() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Exfat, false));
    let mut p = open(&mut s, &mut cx, "start.sh", "Propriedades");
    assert_eq!(
        p.perms_reason().as_deref(),
        Some("Este cartão (exFAT) não guarda permissões nem dono")
    );
    assert!(!p.can_apply());
    let before = p.octal();
    press(&mut p, &mut cx, Button::A);
    assert_eq!(p.octal(), before, "A toggles nothing");
    assert!(matches!(press(&mut p, &mut cx, Button::X), Nav::Stay));
    assert!(!s.shared().borrow().busy(), "X does nothing");
    assert_eq!(mode_of(&dir.path().join(SCRIPT)), 0o755);
    // FAT32 says its own name.
    let (_dir2, mut cx2) = world();
    let mut s2 = panes(&mut cx2, storage(Fs::Vfat, false));
    let p2 = open(&mut s2, &mut cx2, "start.sh", "Propriedades");
    assert_eq!(
        p2.perms_reason().as_deref(),
        Some("Este cartão (FAT32) não guarda permissões nem dono")
    );
}

#[test]
fn read_only_shows_lock_and_greys_apply() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Ext4, true));
    let mut p = open(&mut s, &mut cx, "start.sh", "Propriedades");
    assert!(p.locked());
    assert!(!p.can_apply());
    press(&mut p, &mut cx, Button::A);
    assert!(matches!(press(&mut p, &mut cx, Button::X), Nav::Stay));
    assert!(!s.shared().borrow().busy());
    assert_eq!(mode_of(&dir.path().join(SCRIPT)), 0o755);
}

#[test]
fn sha_on_demand_shows_digest() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Ext4, false));
    let mut p = open(&mut s, &mut cx, "start.sh", "Propriedades");
    assert_eq!(p.sha(), "—", "not computed before Y");
    assert!(matches!(press(&mut p, &mut cx, Button::Y), Nav::Stay));
    until(&mut p, &mut cx, |p, _| !p.hashing());
    assert_eq!(
        p.sha(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    // B leaves once nothing is hashed.
    assert!(matches!(press(&mut p, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn sha_is_cancelled_with_b() {
    let (dir, mut cx) = world();
    let big = dir.path().join("storage/roms/ports/cuphead/big.bin");
    fs::File::create(&big)
        .unwrap()
        .set_len(1024 * 1_048_576)
        .unwrap();
    let mut s = panes(&mut cx, storage(Fs::Ext4, false));
    let mut p = open(&mut s, &mut cx, "big.bin", "Propriedades");
    p.input(Button::Y, &mut cx);
    assert!(p.hashing());
    // B stops the hash and stays.
    assert!(matches!(p.input(Button::B, &mut cx), Nav::Stay));
    until(&mut p, &mut cx, |p, _| !p.hashing());
    assert_eq!(p.sha(), "—");
    assert_eq!(toast(&cx), None, "a cancelled hash says no error");
}

#[test]
fn folder_size_and_fields() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Ext4, false));
    let mut p = open(&mut s, &mut cx, "data", "Propriedades");
    until(&mut p, &mut cx, |p, _| !p.loading());
    let fields = p.fields();
    let get = |k: &str| {
        fields
            .iter()
            .find(|(l, _)| l == k)
            .map(|(_, v)| v.clone())
            .unwrap()
    };
    assert_eq!(get("Tipo"), "Pasta");
    assert_eq!(get("Tamanho"), "7 bytes");
    assert_eq!(get("Local"), "/storage/roms/ports/cuphead");
    // Y hashes files only.
    press(&mut p, &mut cx, Button::Y);
    assert!(!p.hashing());
    assert_eq!(p.sha(), "—");
}

/// `notes.txt` (0644) and the `data` folder (0755) marked in the left pane.
fn mark_notes_and_data(dir: &Path, s: &mut PanesScreen, cx: &mut Cx) {
    let cup = dir.join("storage/roms/ports/cuphead");
    write(&cup.join("notes.txt"), b"n", 0o644);
    fs::set_permissions(cup.join("data"), fs::Permissions::from_mode(0o755)).unwrap();
    s.shared().borrow_mut().refresh(0);
    settle(s, cx);
    for name in ["notes.txt", "data"] {
        focus_on(s, name);
        s.shared().borrow_mut().toggle_mark(0);
    }
}

#[test]
fn multi_items_apply_only_the_toggled_bits() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Ext4, false));
    mark_notes_and_data(dir.path(), &mut s, &mut cx);
    let mut p = open(&mut s, &mut cx, "notes.txt", "Permissões");
    // Outros · LER off.
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::A);
    press(&mut p, &mut cx, Button::X);
    until(&mut p, &mut cx, |_, cx| toast(cx).is_some());
    assert_eq!(toast(&cx).as_deref(), Some("Permissões aplicadas"));
    let cup = dir.path().join("storage/roms/ports/cuphead");
    assert_eq!(mode_of(&cup.join("notes.txt")), 0o640);
    assert_eq!(
        mode_of(&cup.join("data")),
        0o751,
        "the folder keeps its x bits"
    );
}

#[test]
fn a_failing_item_says_how_many_were_applied() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Ext4, false));
    let cup = dir.path().join("storage/roms/ports/cuphead");
    write(&cup.join("z.txt"), b"z", 0o644);
    mark_notes_and_data(dir.path(), &mut s, &mut cx);
    for name in ["start.sh", "z.txt"] {
        focus_on(&s, name);
        s.shared().borrow_mut().toggle_mark(0);
    }
    let mut p = open(&mut s, &mut cx, "notes.txt", "Permissões");
    // The listing's order: data, notes.txt, start.sh, z.txt; start.sh goes.
    fs::remove_file(cup.join("start.sh")).unwrap();
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::A);
    press(&mut p, &mut cx, Button::X);
    until(&mut p, &mut cx, |_, cx| toast(cx).is_some());
    let said = toast(&cx).unwrap();
    assert!(said.starts_with("2 de 4 aplicados · "), "{said}");
    assert_eq!(mode_of(&cup.join("notes.txt")), 0o640);
    assert_eq!(
        mode_of(&cup.join("z.txt")),
        0o644,
        "the rest is not touched"
    );
}

#[test]
fn leaving_mid_apply_finishes_on_the_engine() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx, storage(Fs::Ext4, false));
    mark_notes_and_data(dir.path(), &mut s, &mut cx);
    let mut p = open(&mut s, &mut cx, "notes.txt", "Permissões");
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::Down);
    press(&mut p, &mut cx, Button::A);
    p.input(Button::X, &mut cx);
    assert!(matches!(p.input(Button::B, &mut cx), Nav::Pop));
    drop(p);
    // The panes on top again: they say how it went.
    let end = Instant::now() + Duration::from_secs(5);
    while toast(&cx).is_none() && Instant::now() < end {
        s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(toast(&cx).as_deref(), Some("Permissões aplicadas"));
    let cup = dir.path().join("storage/roms/ports/cuphead");
    assert_eq!(mode_of(&cup.join("notes.txt")), 0o640);
    assert_eq!(mode_of(&cup.join("data")), 0o751);
}
