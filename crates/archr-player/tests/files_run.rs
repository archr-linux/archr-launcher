//! Running a script or program from Arquivos (plan 5, Task 12; F133, S16k):
//! only regular scripts and programs are accepted, the request is a 0600
//! file the start script reads, and the app leaves with code 43.
use archr_player::app::Cx;
use archr_player::files::run::{self, RunRequest, EXIT_RUN, MINI_OFF_FILE, RUN_FILE};
use archr_player::nav::{Button, Nav, Screen, ScreenId};
use archr_player::screens::files::FilesScreen;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn put(dir: &Path, name: &str, mode: u32, body: &[u8]) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    p
}

fn req(path: &Path) -> RunRequest {
    RunRequest {
        path: path.to_path_buf(),
        mini: true,
    }
}

#[test]
fn constants_are_the_contract_with_the_start_script() {
    assert_eq!(RUN_FILE, "archer-player-run.json");
    assert_eq!(MINI_OFF_FILE, "archer-player-mini-off");
    assert_eq!(EXIT_RUN, 43);
}

#[test]
fn only_scripts_and_executables_accepted() {
    let d = tempfile::tempdir().unwrap();
    let rt = tempfile::tempdir().unwrap();
    let ok_sh = put(d.path(), "a.sh", 0o644, b"echo hi\n");
    let ok_bin = put(d.path(), "prog", 0o755, b"\x7fELF....");
    assert!(run::request(&req(&ok_sh), rt.path()).is_ok());
    assert!(run::request(&req(&ok_bin), rt.path()).is_ok());
    let refused = [
        put(d.path(), "readme.txt", 0o644, b"x"),
        put(d.path(), "song.mp3", 0o755, b"x"),
        put(d.path(), "data.bin", 0o644, b"x"),
        d.path().to_path_buf(),
        d.path().join("missing.sh"),
        PathBuf::from("relative.sh"),
        put(d.path(), "line\nbreak.sh", 0o644, b"x"),
    ];
    for p in &refused {
        let e = run::request(&req(p), rt.path()).expect_err(&format!("{p:?}"));
        // A file that is not there says NotFound, the rest InvalidInput.
        let want = if p.ends_with("missing.sh") {
            std::io::ErrorKind::NotFound
        } else {
            std::io::ErrorKind::InvalidInput
        };
        assert_eq!(e.kind(), want, "{p:?}");
    }
    // A refused request leaves no earlier one behind to be run by mistake.
    assert!(!rt.path().join(RUN_FILE).exists());
}

#[test]
fn missing_or_odd_target_refused() {
    let d = tempfile::tempdir().unwrap();
    let rt = tempfile::tempdir().unwrap();
    // A symlink to /etc (a folder) and to a regular file named .sh.
    let to_etc = d.path().join("etc.sh");
    symlink("/etc", &to_etc).unwrap();
    let to_file = d.path().join("link.sh");
    let real = put(d.path(), "real.sh", 0o644, b"x");
    symlink(&real, &to_file).unwrap();
    let to_passwd = d.path().join("passwd.sh");
    symlink("/etc/passwd", &to_passwd).unwrap();
    for p in [&to_etc, &to_file, &to_passwd, &d.path().to_path_buf()] {
        assert!(run::request(&req(p), rt.path()).is_err(), "{p:?}");
    }
    assert!(!rt.path().join(RUN_FILE).exists());
}

#[test]
fn request_file_is_0600_one_line_json_and_replaces_a_stale_one() {
    let d = tempfile::tempdir().unwrap();
    let rt = tempfile::tempdir().unwrap();
    let a = put(d.path(), "a.sh", 0o644, b"x");
    // A stale request (or a symlink planted in the runtime dir) is replaced,
    // never followed.
    let victim = d.path().join("victim");
    fs::write(&victim, "keep").unwrap();
    symlink(&victim, rt.path().join(RUN_FILE)).unwrap();
    run::request(&req(&a), rt.path()).unwrap();
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
    let f = rt.path().join(RUN_FILE);
    let meta = fs::symlink_metadata(&f).unwrap();
    assert!(meta.is_file());
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    let text = fs::read_to_string(&f).unwrap();
    assert_eq!(text.lines().count(), 1, "{text:?}");
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["path"], a.to_str().unwrap());
    assert_eq!(v["mini"], true);
    run::request(
        &RunRequest {
            path: a.clone(),
            mini: false,
        },
        rt.path(),
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
    assert_eq!(v["mini"], false);
}

#[test]
fn odd_names_survive_the_json_exactly() {
    let d = tempfile::tempdir().unwrap();
    let rt = tempfile::tempdir().unwrap();
    for name in [
        "with space.sh",
        "it's.sh",
        "say \"hi\".sh",
        "semi;colon.sh",
        "dollar$(touch pwned).sh",
        "back\\slash.sh",
        "tick`id`.sh",
        "ação ✓.sh",
        "-dash.sh",
    ] {
        let p = put(d.path(), name, 0o644, b"x");
        run::request(&req(&p), rt.path()).unwrap();
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(rt.path().join(RUN_FILE)).unwrap()).unwrap();
        assert_eq!(v["path"], p.to_str().unwrap(), "{name}");
    }
    assert!(!d.path().join("pwned").exists());
}

fn world() -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let roms = dir.path().join("storage/roms");
    fs::create_dir_all(&roms).unwrap();
    fs::create_dir_all(dir.path().join("run")).unwrap();
    put(&roms, "abrir videos.sh", 0o644, b"echo\n");
    put(&roms, "notes.txt", 0o644, b"x");
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    (dir, cx)
}

fn settle(s: &mut dyn Screen, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(10);
    while s.loading() && Instant::now() < until {
        s.poll(cx);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open(cx: &mut Cx) -> FilesScreen {
    let mut s = FilesScreen::open(cx, ScreenId::S16a);
    settle(&mut s, cx);
    s
}

fn on_script(s: &mut FilesScreen, cx: &mut Cx) {
    let at = s.names().iter().position(|n| n.ends_with(".sh")).unwrap();
    for _ in 0..at {
        s.input(Button::Down, cx);
    }
}

#[test]
fn menu_has_three_items_no_editor() {
    let (_d, mut cx) = world();
    let mut s = open(&mut cx);
    on_script(&mut s, &mut cx);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert_eq!(s.id(), ScreenId::S16k);
    assert_eq!(
        s.run_menu(&cx),
        [
            "Executar com Mini-Player",
            "Executar sem Mini-Player",
            "Cancelar"
        ]
    );
    // B closes it, back on the folder, nothing written.
    s.input(Button::B, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    assert!(!cx.at("/run").join(RUN_FILE).exists());
    assert_eq!(cx.exit_code, 0);
}

#[test]
fn cancel_item_closes_without_a_request() {
    let (_d, mut cx) = world();
    let mut s = open(&mut cx);
    on_script(&mut s, &mut cx);
    s.input(Button::A, &mut cx);
    s.input(Button::Down, &mut cx);
    s.input(Button::Down, &mut cx);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert_eq!(s.id(), ScreenId::S16a);
    assert!(!cx.at("/run").join(RUN_FILE).exists());
}

#[test]
fn request_file_is_0600_and_app_exits_43() {
    let (d, mut cx) = world();
    let mut s = open(&mut cx);
    on_script(&mut s, &mut cx);
    s.input(Button::A, &mut cx);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Exit));
    assert_eq!(cx.exit_code, EXIT_RUN);
    let f = d.path().join("run").join(RUN_FILE);
    assert_eq!(
        fs::metadata(&f).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
    assert_eq!(
        v["path"],
        d.path()
            .join("storage/roms/abrir videos.sh")
            .to_str()
            .unwrap()
    );
    assert_eq!(v["mini"], true);
}

#[test]
fn without_mini_player_writes_mini_false() {
    let (d, mut cx) = world();
    let mut s = open(&mut cx);
    on_script(&mut s, &mut cx);
    s.input(Button::A, &mut cx);
    s.input(Button::Down, &mut cx);
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Exit));
    assert_eq!(cx.exit_code, EXIT_RUN);
    let v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(d.path().join("run").join(RUN_FILE)).unwrap())
            .unwrap();
    assert_eq!(v["mini"], false);
}

#[test]
fn a_script_gone_before_the_choice_toasts_and_stays() {
    let (d, mut cx) = world();
    let mut s = open(&mut cx);
    on_script(&mut s, &mut cx);
    s.input(Button::A, &mut cx);
    fs::remove_file(d.path().join("storage/roms/abrir videos.sh")).unwrap();
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert_eq!(cx.exit_code, 0);
    assert!(cx.toast.is_some());
    assert!(!d.path().join("run").join(RUN_FILE).exists());
}

#[test]
fn a_program_without_the_exec_bit_is_refused_not_run() {
    let d = tempfile::tempdir().unwrap();
    let rt = tempfile::tempdir().unwrap();
    // An ELF header with no execute bit: the start script would skip it.
    let p = put(d.path(), "tool", 0o644, b"\x7fELF....");
    let e = run::request(&req(&p), rt.path()).expect_err("no exec bit");
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
    assert!(!rt.path().join(RUN_FILE).exists());
    // A script runs through bash whatever its mode.
    let sh = put(d.path(), "a.sh", 0o644, b"echo hi\n");
    assert!(run::request(&req(&sh), rt.path()).is_ok());
}

#[test]
fn a_on_a_program_without_exec_toasts_and_does_not_leave() {
    let (d, mut cx) = world();
    let roms = d.path().join("storage/roms");
    put(&roms, "tool", 0o644, b"\x7fELF....");
    put(&roms, "zprog", 0o755, b"\x7fELF....");
    let mut s = open(&mut cx);
    let at = |s: &FilesScreen, n: &str| s.names().iter().position(|x| *x == n).unwrap();
    for _ in 0..at(&s, "tool") {
        s.input(Button::Down, &mut cx);
    }
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert_eq!(s.id(), ScreenId::S16a, "no question for what will not run");
    assert_eq!(cx.exit_code, 0);
    let t = cx.toast.take().expect("a toast says why");
    assert_eq!(t.text, cx.t("player.files.run_noexec"));
    assert!(!d.path().join("run").join(RUN_FILE).exists());
    // The same with the bit set is offered.
    let mut s = open(&mut cx);
    for _ in 0..at(&s, "zprog") {
        s.input(Button::Down, &mut cx);
    }
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    assert_eq!(s.id(), ScreenId::S16k);
}
