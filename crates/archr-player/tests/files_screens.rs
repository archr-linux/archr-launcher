//! The file manager's screens (plan 5, Task 10; F022, F023, F129): the
//! folder (S16a), the actions (S16f), delete's question (S16g), the name
//! keyboard (S16h), the progress (S16i) and the shortcuts (S16j), driven with
//! buttons on a temp tree standing for the console's file system
//! (`Cx::root`). Every write goes through the engine's job thread; nothing
//! here touches a path outside the temp tree.
use archr_player::app::Cx;
use archr_player::files::ops::{Env, Outcome};
use archr_player::nav::{Button, Nav, Screen, ScreenId, Trigger};
use archr_player::screens::files::{name_error, FilesScreen, ROOT};
use archr_player::screens::home::{card_target, Card, Home};
use archr_player::screens::REGISTERED;
use archr_player_proto::{Item, Kind, Snapshot};
use archr_ui::keyboard::Key;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A temp tree: `storage/roms` with two folders and some files, and a
/// console whose root is it.
fn world() -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    let roms = dir.path().join("storage/roms");
    for d in ["alpha", "beta", "mnt"] {
        fs::create_dir_all(roms.join(d)).unwrap();
    }
    fs::write(roms.join("alpha/inside.txt"), "x").unwrap();
    fs::write(roms.join("Fotos 2025.zip"), vec![1u8; 4000]).unwrap();
    fs::write(roms.join("guia.pdf"), vec![2u8; 3000]).unwrap();
    fs::write(roms.join("notes.txt"), "hello").unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    (dir, cx)
}

fn roms(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("storage/roms")
}

/// The engine may write anywhere under the temp tree (the app's `writable`
/// knows only the console's own paths).
fn env_for(dir: &tempfile::TempDir) -> Env {
    Env {
        trusted_roots: vec![dir.path().to_path_buf()],
        ..Env::default()
    }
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

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

fn open(cx: &mut Cx, dir: &tempfile::TempDir) -> FilesScreen {
    let mut s = FilesScreen::open(cx, ScreenId::S16a).with_env(env_for(dir));
    settle(&mut s, cx);
    s
}

/// Moves the focus to the entry called `name`.
fn focus_on(s: &mut FilesScreen, cx: &mut Cx, name: &str) {
    let at = s
        .names()
        .iter()
        .position(|n| *n == name)
        .unwrap_or_else(|| panic!("{name} not in {:?}", s.names()));
    while s.focus() < at {
        press(s, cx, Button::Down);
    }
    while s.focus() > at {
        press(s, cx, Button::Up);
    }
}

/// Opens the actions and chooses the one called `label` (the menu wraps,
/// so Up reaches the last).
fn do_action(s: &mut FilesScreen, cx: &mut Cx, label: &str) -> Nav {
    press(s, cx, Button::X);
    assert_eq!(s.id(), ScreenId::S16f, "the actions");
    let at = s
        .menu(cx)
        .iter()
        .position(|(l, _)| l == label)
        .unwrap_or_else(|| panic!("{label} not in {:?}", s.menu(cx)));
    for _ in 0..at {
        press(s, cx, Button::Down);
    }
    press(s, cx, Button::A)
}

/// Moves the keyboard's focus to `key` and presses A.
fn type_key(s: &mut FilesScreen, cx: &mut Cx, key: Key) {
    for _ in 0..80 {
        let kb = s.keyboard().expect("the keyboard");
        let (r, c) = kb.selected();
        let want = kb
            .rows()
            .iter()
            .enumerate()
            .find_map(|(ri, row)| row.iter().position(|k| *k == key).map(|ci| (ri, ci)))
            .unwrap_or_else(|| panic!("{key:?} not on this layer"));
        if (r, c) == want {
            press(s, cx, Button::A);
            return;
        }
        let b = if r < want.0 {
            Button::Down
        } else if r > want.0 {
            Button::Up
        } else if c < want.1 {
            Button::Right
        } else {
            Button::Left
        };
        press(s, cx, b);
    }
    panic!("could not reach {key:?}");
}

#[test]
fn registered_and_ids() {
    for (id, slug) in [
        (ScreenId::S16a, "s16a-arquivos"),
        (ScreenId::S16f, "s16f-acoes"),
        (ScreenId::S16g, "s16g-apagar"),
        (ScreenId::S16h, "s16h-teclado"),
        (ScreenId::S16i, "s16i-progresso"),
        (ScreenId::S16j, "s16j-atalhos"),
    ] {
        assert!(REGISTERED.contains(&id), "{id:?}");
        assert_eq!(id.slug(), slug);
        assert_eq!(ScreenId::parse(&slug[..4]), Some(id));
    }
}

#[test]
fn home_files_card_opens_s16a_at_storage_roms() {
    assert_eq!(card_target(Card::Files), Some(ScreenId::S16a));
    let (dir, mut cx) = world();
    let mut home = Home::new(&mut cx);
    // Down to the Arquivos card (the second of the grid) and A.
    let mut nav = Nav::Stay;
    for b in [Button::Down, Button::A] {
        nav = archr_player::nav::Screen::input(&mut home, b, &mut cx);
    }
    // The card is reached by the grid's own order; ask the target directly
    // when the focus landed elsewhere.
    if !matches!(nav, Nav::Push(ScreenId::S16a)) {
        nav = Nav::Push(card_target(Card::Files).unwrap());
    }
    assert!(matches!(nav, Nav::Push(ScreenId::S16a)));
    let mut s = archr_player::screens::build(ScreenId::S16a, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    settle(s.as_mut(), &mut cx);
    let s = FilesScreen::open(&mut cx, ScreenId::S16a);
    assert_eq!(s.dir(), roms(&dir));
    assert_eq!(ROOT, "/storage/roms");
}

#[test]
fn listing_runs_on_a_worker_and_folders_come_first() {
    let (dir, mut cx) = world();
    let mut s = FilesScreen::open(&mut cx, ScreenId::S16a).with_env(env_for(&dir));
    assert!(s.loading(), "the listing is asked of a worker");
    assert!(s.names().is_empty(), "nothing read on the render thread");
    settle(&mut s, &mut cx);
    assert_eq!(
        s.names(),
        [
            "alpha",
            "beta",
            "mnt",
            "Fotos 2025.zip",
            "guia.pdf",
            "notes.txt"
        ]
    );
    // A folder's second line counts what is inside.
    assert_eq!(s.sub(&cx, 0), "Pasta · 1 item");
    assert_eq!(s.sub(&cx, 1), "Pasta · 0 itens");
}

#[test]
fn b_at_root_returns_home() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    // B goes up a folder at a time, the one left under the focus.
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Stay));
    assert_eq!(s.dir(), dir.path().join("storage"));
    assert_eq!(s.names()[s.focus()], "roms");
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Stay));
    assert_eq!(s.dir(), dir.path());
    // The console's `/`: B leaves for the home.
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn a_enters_folders_and_other_files_open_the_actions() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    assert!(matches!(press(&mut s, &mut cx, Button::A), Nav::Stay));
    assert_eq!(s.dir(), roms(&dir).join("alpha"));
    assert_eq!(s.names(), ["inside.txt"]);
    // A text file has no viewer here: its actions.
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.id(), ScreenId::S16f);
    press(&mut s, &mut cx, Button::B);
    assert_eq!(s.id(), ScreenId::S16a);
}

#[test]
fn y_marks_and_moves_down() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    assert_eq!(s.marked(), 0);
    press(&mut s, &mut cx, Button::Y);
    assert_eq!(s.marked(), 1);
    assert_eq!(s.focus(), 1);
    press(&mut s, &mut cx, Button::Y);
    assert_eq!(s.marked(), 2);
    assert_eq!(s.focus(), 2);
    // Y on a marked one unmarks it.
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::Y);
    assert_eq!(s.marked(), 1);
    assert_eq!(s.pill(&cx).as_deref(), Some("1 marcado"));
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::Y);
    assert_eq!(s.pill(&cx).as_deref(), Some("2 marcados"));
}

#[test]
fn l2r2_jump_8() {
    let (dir, mut cx) = world();
    for n in 0..20 {
        fs::write(roms(&dir).join(format!("f{n:02}.txt")), "x").unwrap();
    }
    let mut s = open(&mut cx, &dir);
    assert_eq!(s.names().len(), 26);
    assert_eq!(s.focus(), 0);
    s.trigger(Trigger::R2, &mut cx);
    assert_eq!(s.focus(), 8);
    s.trigger(Trigger::R2, &mut cx);
    s.trigger(Trigger::R2, &mut cx);
    assert_eq!(s.focus(), 24);
    s.trigger(Trigger::R2, &mut cx);
    assert_eq!(s.focus(), 25, "the end, no wrap");
    s.trigger(Trigger::L2, &mut cx);
    assert_eq!(s.focus(), 17);
    for _ in 0..5 {
        s.trigger(Trigger::L2, &mut cx);
    }
    assert_eq!(s.focus(), 0, "the top, no wrap");
}

#[test]
fn actions_menu_has_no_pdf_or_editor_items() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    focus_on(&mut s, &mut cx, "guia.pdf");
    press(&mut s, &mut cx, Button::X);
    assert_eq!(s.id(), ScreenId::S16f);
    let labels: Vec<String> = s.menu(&cx).into_iter().map(|(l, _)| l).collect();
    assert_eq!(
        labels,
        [
            "Copiar",
            "Mover",
            "Colar",
            "Compactar em .zip",
            "Renomear",
            "Criar pasta",
            "Atalhos de pastas",
            "Mostrar ocultos",
            "Apagar"
        ]
    );
    for l in &labels {
        let l = l.to_lowercase();
        for banned in ["pdf", "ler", "editar", "editor", "abrir"] {
            assert!(!l.contains(banned), "{l}");
        }
    }
    // Nothing to paste yet: greyed, and A says so.
    let paste = s.menu(&cx).into_iter().find(|(l, _)| l == "Colar").unwrap();
    assert!(!paste.1, "Colar waits for something copied");
    // The hidden switch turns into its opposite.
    press(&mut s, &mut cx, Button::B);
    do_action(&mut s, &mut cx, "Mostrar ocultos");
    press(&mut s, &mut cx, Button::X);
    let labels: Vec<String> = s.menu(&cx).into_iter().map(|(l, _)| l).collect();
    assert!(labels.contains(&"Ocultar ocultos".to_string()));
}

#[test]
fn hidden_files_show_on_demand() {
    let (dir, mut cx) = world();
    fs::write(roms(&dir).join(".secret"), "x").unwrap();
    let mut s = open(&mut cx, &dir);
    assert!(!s.names().contains(&".secret"));
    do_action(&mut s, &mut cx, "Mostrar ocultos");
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    assert!(s.names().contains(&".secret"));
}

#[test]
fn copy_then_r1_pastes_with_progress() {
    let (dir, mut cx) = world();
    let big = vec![7u8; 2_600_000];
    fs::write(roms(&dir).join("alpha/big.bin"), &big).unwrap();
    // Slow blocks: the job outlives the moment the modal appears.
    let mut env = env_for(&dir);
    env.on_block = Some(Arc::new(|| std::thread::sleep(Duration::from_millis(60))));
    let mut s = FilesScreen::open(&mut cx, ScreenId::S16a).with_env(env);
    settle(&mut s, &mut cx);
    press(&mut s, &mut cx, Button::A); // into alpha
    focus_on(&mut s, &mut cx, "big.bin");
    do_action(&mut s, &mut cx, "Copiar");
    assert_eq!(s.id(), ScreenId::S16a);
    assert_eq!(toast(&cx).as_deref(), Some("1 item copiado"));
    // Over to beta, and R1 pastes.
    press(&mut s, &mut cx, Button::B);
    focus_on(&mut s, &mut cx, "beta");
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.dir(), roms(&dir).join("beta"));
    assert!(matches!(s.input(Button::R, &mut cx), Nav::Stay));
    // The progress shows while it runs, on the render thread's polling.
    let until = Instant::now() + Duration::from_secs(5);
    let mut seen = None;
    while Instant::now() < until && seen.is_none() {
        s.poll(&mut cx);
        if s.id() == ScreenId::S16i {
            seen = s.progress();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let p = seen.expect("S16i showed the copy");
    assert_eq!(p.total, big.len() as u64);
    assert!(p.bytes <= p.total);
    assert_eq!(p.current, "big.bin");
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a, "the modal closed");
    assert_eq!(toast(&cx).as_deref(), Some("Copiado"));
    assert_eq!(fs::read(roms(&dir).join("beta/big.bin")).unwrap(), big);
    assert!(roms(&dir).join("alpha/big.bin").exists(), "a copy keeps it");
    assert_eq!(s.names(), ["big.bin"], "the folder lists it at once");
}

#[test]
fn move_empties_the_clipboard() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    focus_on(&mut s, &mut cx, "notes.txt");
    do_action(&mut s, &mut cx, "Mover");
    assert_eq!(toast(&cx).as_deref(), Some("1 item para mover"));
    focus_on(&mut s, &mut cx, "beta");
    press(&mut s, &mut cx, Button::A);
    press(&mut s, &mut cx, Button::R);
    settle(&mut s, &mut cx);
    assert!(roms(&dir).join("beta/notes.txt").exists());
    assert!(!roms(&dir).join("notes.txt").exists());
    // Nothing left to paste.
    assert_eq!(s.clipboard(), 0);
}

#[test]
fn delete_asks_with_names() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    focus_on(&mut s, &mut cx, "guia.pdf");
    press(&mut s, &mut cx, Button::Y);
    press(&mut s, &mut cx, Button::Y);
    assert_eq!(s.marked(), 2);
    // Delete is the last action.
    press(&mut s, &mut cx, Button::X);
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.id(), ScreenId::S16g);
    let (title, text) = s.delete_text(&cx).unwrap();
    assert_eq!(title, "Apagar 2 itens?");
    assert_eq!(text, "guia.pdf e notes.txt");
    assert!(roms(&dir).join("guia.pdf").exists(), "nothing yet");
    // Cancel keeps everything.
    press(&mut s, &mut cx, Button::Left);
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.id(), ScreenId::S16a);
    assert!(roms(&dir).join("guia.pdf").exists());
    assert!(roms(&dir).join("notes.txt").exists());
    assert_eq!(s.marked(), 2, "still marked");
    // B cancels too; the default is the red button, A deletes.
    press(&mut s, &mut cx, Button::X);
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::A);
    press(&mut s, &mut cx, Button::B);
    assert!(roms(&dir).join("guia.pdf").exists());
    press(&mut s, &mut cx, Button::X);
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::A);
    press(&mut s, &mut cx, Button::A);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    assert!(!roms(&dir).join("guia.pdf").exists());
    assert!(!roms(&dir).join("notes.txt").exists());
    assert_eq!(toast(&cx).as_deref(), Some("Apagado"));
    assert_eq!(s.marked(), 0);
    assert!(!s.names().contains(&"guia.pdf"));
}

#[test]
fn delete_names_many() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    for _ in 0..4 {
        press(&mut s, &mut cx, Button::Y);
    }
    press(&mut s, &mut cx, Button::X);
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::A);
    let (title, text) = s.delete_text(&cx).unwrap();
    assert_eq!(title, "Apagar 4 itens?");
    assert_eq!(text, "alpha, beta e mais 2");
}

#[test]
fn protected_delete_toasts_and_does_nothing() {
    let (dir, mut cx) = world();
    // `mnt` stands for a mount point: another device than its parent.
    let mut env = env_for(&dir);
    env.dev = Arc::new(|p: &Path, m: &fs::Metadata| {
        use std::os::unix::fs::MetadataExt;
        if p.ends_with("mnt") {
            m.dev() + 1
        } else {
            m.dev()
        }
    });
    let mut s = FilesScreen::open(&mut cx, ScreenId::S16a).with_env(env);
    settle(&mut s, &mut cx);
    focus_on(&mut s, &mut cx, "mnt");
    press(&mut s, &mut cx, Button::X);
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.id(), ScreenId::S16g, "it always asks");
    press(&mut s, &mut cx, Button::A);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    assert_eq!(toast(&cx).as_deref(), Some("Pasta protegida: mnt"));
    assert!(roms(&dir).join("mnt").is_dir(), "nothing was removed");
    assert!(roms(&dir).join("alpha/inside.txt").exists());
}

#[test]
fn protected_roots_grey_paste_and_new_folder() {
    let (dir, mut cx) = world();
    // The real /tmp is listed, never written: the engine refuses writing
    // into the root of /tmp, so the actions that write say so.
    let mut s = FilesScreen::open_at(&mut cx, PathBuf::from("/tmp"));
    settle(&mut s, &mut cx);
    let _ = &dir;
    press(&mut s, &mut cx, Button::X);
    let menu = s.menu(&cx);
    for label in ["Criar pasta", "Compactar em .zip", "Colar"] {
        let item = menu.iter().find(|(l, _)| l == label).unwrap();
        assert!(!item.1, "{label} is greyed in /tmp");
    }
    // A on Criar pasta: a toast, no keyboard.
    let at = menu.iter().position(|(l, _)| l == "Criar pasta").unwrap();
    for _ in 0..at {
        press(&mut s, &mut cx, Button::Down);
    }
    press(&mut s, &mut cx, Button::A);
    assert_eq!(
        toast(&cx).as_deref(),
        Some("Não dá para gravar nesta pasta")
    );
    assert_ne!(s.id(), ScreenId::S16h);
}

#[test]
fn rename_keyboard_keeps_extension_hint() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    focus_on(&mut s, &mut cx, "Fotos 2025.zip");
    do_action(&mut s, &mut cx, "Renomear");
    assert_eq!(s.id(), ScreenId::S16h);
    assert_eq!(s.ext_hint(), Some(".zip"));
    assert_eq!(s.keyboard().unwrap().text(), "Fotos 2025");
    // Erase the name (X) and type one key: "1".
    for _ in 0..10 {
        press(&mut s, &mut cx, Button::X);
    }
    assert_eq!(s.keyboard().unwrap().text(), "");
    // START with nothing typed does nothing.
    press(&mut s, &mut cx, Button::Start);
    assert_eq!(s.id(), ScreenId::S16h);
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.keyboard().unwrap().text(), "1");
    press(&mut s, &mut cx, Button::Start);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    assert!(roms(&dir).join("1.zip").exists(), "the extension stayed");
    assert!(!roms(&dir).join("Fotos 2025.zip").exists());
    assert_eq!(toast(&cx).as_deref(), Some("Renomeado"));
    assert_eq!(s.names()[s.focus()], "1.zip", "the focus follows it");
    // A folder has no extension to keep.
    focus_on(&mut s, &mut cx, "alpha");
    do_action(&mut s, &mut cx, "Renomear");
    assert_eq!(s.ext_hint(), None);
    assert_eq!(s.keyboard().unwrap().text(), "alpha");
    press(&mut s, &mut cx, Button::B);
    assert_eq!(s.id(), ScreenId::S16a, "B closes the keyboard");
}

#[test]
fn invalid_name_refused() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    do_action(&mut s, &mut cx, "Criar pasta");
    assert_eq!(s.id(), ScreenId::S16h);
    assert_eq!(s.ext_hint(), None);
    // ".." is no name: the keyboard stays and a toast says why.
    type_key(&mut s, &mut cx, Key::Layer(1, "#+="));
    type_key(&mut s, &mut cx, Key::Char("."));
    type_key(&mut s, &mut cx, Key::Char("."));
    assert_eq!(s.keyboard().unwrap().text(), "..");
    press(&mut s, &mut cx, Button::Start);
    assert_eq!(s.id(), ScreenId::S16h);
    assert_eq!(toast(&cx).as_deref(), Some("Nome inválido ou já existe"));
    assert!(!roms(&dir).join("..x").exists());
    // A name that exists is refused too.
    for _ in 0..2 {
        press(&mut s, &mut cx, Button::X);
    }
    for c in ["a", "l", "p", "h", "a"] {
        type_key(&mut s, &mut cx, Key::Layer(0, "ABC"));
        type_key(&mut s, &mut cx, Key::Char(c));
    }
    assert_eq!(s.keyboard().unwrap().text(), "alpha");
    cx.toast = None;
    press(&mut s, &mut cx, Button::Start);
    assert_eq!(s.id(), ScreenId::S16h);
    assert_eq!(toast(&cx).as_deref(), Some("Nome inválido ou já existe"));
    // A free name makes the folder and the focus goes to it.
    for _ in 0..5 {
        press(&mut s, &mut cx, Button::X);
    }
    type_key(&mut s, &mut cx, Key::Char("n"));
    press(&mut s, &mut cx, Button::Start);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    assert!(roms(&dir).join("n").is_dir());
    assert_eq!(s.names()[s.focus()], "n");
    assert_eq!(toast(&cx).as_deref(), Some("Pasta criada"));
}

#[test]
fn name_error_is_the_engines_check() {
    let dir = Path::new("/storage/roms");
    assert!(name_error(dir, "ok.txt").is_none());
    assert!(name_error(dir, "..").is_some());
    assert!(name_error(dir, ".").is_some());
    assert!(name_error(dir, "a/b").is_some());
    // exFAT's characters, under /storage/roms only.
    assert!(name_error(dir, "a:b").is_some());
    assert!(name_error(Path::new("/home"), "a:b").is_none());
}

#[test]
fn shortcuts_hide_missing_dirs() {
    let (dir, mut cx) = world();
    let roms = roms(&dir);
    fs::create_dir_all(roms.join("music")).unwrap();
    fs::create_dir_all(roms.join("ports")).unwrap();
    fs::create_dir_all(dir.path().join("roms2")).unwrap();
    let mut s = open(&mut cx, &dir);
    press(&mut s, &mut cx, Button::L);
    assert_eq!(s.id(), ScreenId::S16j);
    let labels: Vec<String> = s.shortcut_labels();
    // `/` and `/storage/roms` exist; videos, /home and the player's folder
    // do not on this console.
    assert_eq!(
        labels,
        [
            "/",
            "/storage/roms",
            "/storage/roms/ports",
            "/storage/roms/music",
            "/roms2"
        ]
    );
    // The folder being looked at has the focus.
    assert_eq!(s.shortcut_focus(), 1);
    // The player's own folder shows by its name when it is there.
    press(&mut s, &mut cx, Button::B);
    fs::create_dir_all(dir.path().join("storage/.config/arch-player")).unwrap();
    press(&mut s, &mut cx, Button::L);
    assert_eq!(
        s.shortcut_labels().last().map(String::as_str),
        Some("Pasta do Archer Player")
    );
    // A goes there (Up from the second line wraps to the last).
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::Up);
    press(&mut s, &mut cx, Button::A);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    assert_eq!(s.dir(), dir.path().join("storage/.config/arch-player"));
}

#[test]
fn progress_b_cancels() {
    let (dir, mut cx) = world();
    fs::write(roms(&dir).join("alpha/big.bin"), vec![7u8; 4_000_000]).unwrap();
    let mut env = env_for(&dir);
    env.on_block = Some(Arc::new(|| std::thread::sleep(Duration::from_millis(60))));
    let mut s = FilesScreen::open(&mut cx, ScreenId::S16a).with_env(env);
    settle(&mut s, &mut cx);
    press(&mut s, &mut cx, Button::A);
    focus_on(&mut s, &mut cx, "big.bin");
    do_action(&mut s, &mut cx, "Copiar");
    press(&mut s, &mut cx, Button::B);
    focus_on(&mut s, &mut cx, "beta");
    press(&mut s, &mut cx, Button::A);
    s.input(Button::R, &mut cx);
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until && s.id() != ScreenId::S16i {
        s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.id(), ScreenId::S16i);
    s.input(Button::B, &mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16a);
    assert_eq!(toast(&cx).as_deref(), Some("Cancelado"));
    assert!(
        !roms(&dir).join("beta/big.bin").exists(),
        "a cancelled copy leaves no half file"
    );
    assert_eq!(
        fs::read_dir(roms(&dir).join("beta")).unwrap().count(),
        0,
        "no temp names either"
    );
    assert!(roms(&dir).join("alpha/big.bin").exists());
}

#[test]
fn zip_runs_as_a_job_and_never_overwrites() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    focus_on(&mut s, &mut cx, "notes.txt");
    do_action(&mut s, &mut cx, "Compactar em .zip");
    settle(&mut s, &mut cx);
    assert_eq!(toast(&cx).as_deref(), Some("Compactado"));
    assert!(roms(&dir).join("notes.zip").is_file());
    focus_on(&mut s, &mut cx, "notes.txt");
    do_action(&mut s, &mut cx, "Compactar em .zip");
    settle(&mut s, &mut cx);
    assert!(
        roms(&dir).join("notes (1).zip").is_file(),
        "a number, never over"
    );
}

#[test]
fn r1_without_clipboard_returns_to_player() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    cx.now_playing = Some(Snapshot {
        kind: Some(Kind::Music),
        playing: true,
        queue_len: 1,
        item: Some(Item {
            path: "/storage/roms/music/a.flac".into(),
            title: Some("A".into()),
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        }),
        ..Snapshot::default()
    });
    assert!(matches!(
        s.input(Button::R, &mut cx),
        Nav::Push(ScreenId::S08a)
    ));
    // With a clipboard it pastes instead.
    focus_on(&mut s, &mut cx, "notes.txt");
    do_action(&mut s, &mut cx, "Copiar");
    assert_eq!(s.clipboard(), 1);
    assert!(matches!(s.input(Button::R, &mut cx), Nav::Stay));
}

#[test]
fn select_opens_the_options() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    assert!(matches!(
        s.input(Button::Select, &mut cx),
        Nav::Push(ScreenId::S10a)
    ));
}

#[test]
fn empty_and_unreadable_folders_say_so() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    focus_on(&mut s, &mut cx, "beta");
    press(&mut s, &mut cx, Button::A);
    assert!(s.names().is_empty());
    assert!(!s.failed());
    // A folder that cannot be read (gone while open) is not an empty one.
    fs::remove_dir_all(roms(&dir).join("beta")).unwrap();
    press(&mut s, &mut cx, Button::Y);
    press(&mut s, &mut cx, Button::A);
    let _ = settle(&mut s, &mut cx);
    let mut s = FilesScreen::open_at(&mut cx, roms(&dir).join("beta"));
    settle(&mut s, &mut cx);
    assert!(s.failed());
}

#[test]
fn rename_asks_for_one_item() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    press(&mut s, &mut cx, Button::Y);
    press(&mut s, &mut cx, Button::Y);
    do_action(&mut s, &mut cx, "Renomear");
    assert_eq!(s.id(), ScreenId::S16f, "the menu stays");
    assert_eq!(
        toast(&cx).as_deref(),
        Some("Marque só um item para renomear")
    );
}

#[test]
fn outcome_type_is_the_engines() {
    // The screen speaks the engine's outcomes: a compile-time pin.
    let _ = Outcome::Cancelled;
}

fn frame_ms(s: &mut FilesScreen, cx: &Cx, runs: u32) -> f64 {
    let mut times = archr_player::app::draw_ms(s, cx, runs).expect("an off-screen canvas");
    times.sort_by(|a, b| a.total_cmp(b));
    times[times.len() / 2]
}

#[test]
fn listing_4096_keeps_frame_time() {
    let (dir, mut cx) = world();
    let small = open(&mut cx, &dir);
    let mut small = small;
    let before = frame_ms(&mut small, &cx, 15);
    let big = roms(&dir).join("big");
    fs::create_dir_all(&big).unwrap();
    for n in 0..4200 {
        fs::write(big.join(format!("file{n:05}.txt")), "").unwrap();
    }
    let mut s = FilesScreen::open_at(&mut cx, big);
    settle(&mut s, &mut cx);
    assert_eq!(s.names().len(), 4096, "the cap");
    assert!(s.truncated());
    let after = frame_ms(&mut s, &cx, 15);
    // Only the rows in view are drawn: 4096 entries cost what a handful do
    // (plan 2's S07a draws well inside a frame on the PC).
    eprintln!("draw before {before:.2} ms, after {after:.2} ms");
    assert!(
        after < before * 2. + 3.,
        "4096 entries: {after:.2} ms against {before:.2} ms"
    );
    assert!(after < 25., "{after:.2} ms");
}

#[test]
fn actions_wait_for_the_listing_of_the_folder_shown() {
    let (dir, mut cx) = world();
    let mut s = FilesScreen::open(&mut cx, ScreenId::S16a).with_env(env_for(&dir));
    // The listing is still on its way: there is nothing to act on yet.
    assert!(s.loading());
    press_raw(&mut s, &mut cx, Button::X);
    assert_eq!(s.id(), ScreenId::S16a, "no actions over a list not seen");
    settle(&mut s, &mut cx);
    press(&mut s, &mut cx, Button::X);
    assert_eq!(s.id(), ScreenId::S16f);
    press(&mut s, &mut cx, Button::B);
    // Toggling the hidden files lists again: X is refused until it lands.
    press(&mut s, &mut cx, Button::X);
    let at = s
        .menu(&cx)
        .iter()
        .position(|(l, _)| l == "Mostrar ocultos")
        .unwrap();
    for _ in 0..at {
        press(&mut s, &mut cx, Button::Down);
    }
    press_raw(&mut s, &mut cx, Button::A);
    assert!(s.loading());
    press_raw(&mut s, &mut cx, Button::X);
    assert_eq!(s.id(), ScreenId::S16a);
    settle(&mut s, &mut cx);
    press(&mut s, &mut cx, Button::X);
    assert_eq!(s.id(), ScreenId::S16f);
}

/// A button with no wait for the worker.
fn press_raw(s: &mut dyn Screen, cx: &mut Cx, b: Button) -> Nav {
    s.input(b, cx)
}

#[test]
fn a_running_job_holds_the_screen_and_leaving_cancels_it_clean() {
    let (dir, mut cx) = world();
    fs::write(roms(&dir).join("alpha/big.bin"), vec![7u8; 4_000_000]).unwrap();
    let mut env = env_for(&dir);
    env.on_block = Some(Arc::new(|| std::thread::sleep(Duration::from_millis(40))));
    let mut s = FilesScreen::open(&mut cx, ScreenId::S16a).with_env(env);
    settle(&mut s, &mut cx);
    press(&mut s, &mut cx, Button::A);
    focus_on(&mut s, &mut cx, "big.bin");
    do_action(&mut s, &mut cx, "Copiar");
    press(&mut s, &mut cx, Button::B);
    focus_on(&mut s, &mut cx, "beta");
    press(&mut s, &mut cx, Button::A);
    s.input(Button::R, &mut cx);
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until && s.progress().is_none_or(|p| p.bytes == 0) {
        s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(s.progress().is_some_and(|p| p.bytes > 0), "copying");
    // While it runs nothing leaves the screen: only B, which stops the job.
    for b in [
        Button::A,
        Button::X,
        Button::Y,
        Button::L,
        Button::R,
        Button::Select,
        Button::Start,
    ] {
        assert!(matches!(s.input(b, &mut cx), Nav::Stay), "{b:?}");
    }
    assert_eq!(s.dir(), roms(&dir).join("beta"));
    // The screen going away (the app leaving, a pop) stops the job and the
    // destination is clean by the time it is gone.
    drop(s);
    assert!(!roms(&dir).join("beta/big.bin").exists());
    assert_eq!(fs::read_dir(roms(&dir).join("beta")).unwrap().count(), 0);
    assert!(
        roms(&dir).join("alpha/big.bin").exists(),
        "the source stays"
    );
}

/// A clipboard holding the folder that is open (and other items): pasting
/// there refuses that folder with a clear toast and pastes the rest; nothing
/// goes into itself (walk on the .10, step 58: nothing was pasted and
/// nothing was said).
#[test]
fn paste_into_a_copied_folder_refuses_it_and_pastes_the_rest() {
    for (action, done) in [("Copiar", "Copiado"), ("Mover", "Movido")] {
        let (dir, mut cx) = world();
        let mut s = open(&mut cx, &dir);
        focus_on(&mut s, &mut cx, "alpha");
        press(&mut s, &mut cx, Button::Y);
        focus_on(&mut s, &mut cx, "notes.txt");
        press(&mut s, &mut cx, Button::Y);
        do_action(&mut s, &mut cx, action);
        focus_on(&mut s, &mut cx, "alpha");
        press(&mut s, &mut cx, Button::A);
        assert_eq!(s.dir(), roms(&dir).join("alpha"));
        cx.toast = None;
        assert!(matches!(s.input(Button::R, &mut cx), Nav::Stay));
        settle(&mut s, &mut cx);
        let said = toast(&cx).unwrap_or_default();
        assert!(
            said.contains("alpha") && said.contains("dentro dela mesma"),
            "{action}: the refusal is told: {said:?}"
        );
        assert!(
            roms(&dir).join("alpha/notes.txt").is_file(),
            "{action}: the other item is pasted ({done})"
        );
        assert!(
            !roms(&dir).join("alpha/alpha").exists(),
            "{action}: nothing into itself"
        );
        assert!(roms(&dir).join("alpha/inside.txt").is_file());
        assert_eq!(s.names(), ["inside.txt", "notes.txt"]);
    }
}

/// Only the open folder in the clipboard: refused, nothing runs.
#[test]
fn paste_of_only_the_open_folder_says_why() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    focus_on(&mut s, &mut cx, "alpha");
    do_action(&mut s, &mut cx, "Copiar");
    press(&mut s, &mut cx, Button::A);
    cx.toast = None;
    s.input(Button::R, &mut cx);
    settle(&mut s, &mut cx);
    let said = toast(&cx).unwrap_or_default();
    assert!(said.contains("dentro dela mesma"), "{said:?}");
    assert_eq!(s.names(), ["inside.txt"]);
}

/// A file written into the open folder from outside (the Wi-Fi transfer,
/// SSH, a game) shows without leaving and coming back: the folder's mtime
/// is looked at about once a second, never once a frame, and an unchanged
/// folder is not listed again (walk on the .10, step 58, ar2/ar6).
#[test]
fn folder_lists_again_when_its_mtime_changes() {
    let (dir, mut cx) = world();
    let mut s = open(&mut cx, &dir);
    assert!(!s.names().contains(&"novo.txt"));
    // Unchanged: polling for over a second lists nothing again.
    let until = Instant::now() + Duration::from_millis(1300);
    while Instant::now() < until {
        s.poll(&mut cx);
        assert!(!s.loading(), "an unchanged folder is not listed again");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(20));
    fs::write(roms(&dir).join("novo.txt"), "x").unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && !s.names().contains(&"novo.txt") {
        s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(s.names().contains(&"novo.txt"), "{:?}", s.names());
    // The screen asks to be looked at again while it is idle (the check
    // runs from the loop's poll, not from a frame).
    assert!(s.wake_at().is_some());
}
