//! Arquivos' actions (S40c), the NOVO ARQUIVO submenu (S40d), Exibir (S40l)
//! and the name keyboard (S40o), driven with buttons over the panes on a
//! temp tree standing for the console's file system (`Cx::root`). Nothing
//! here touches a path outside the temp tree.
use archr_player::app::Cx;
use archr_player::arquivos::{ActionsScreen, Clip, NameScreen, PanesScreen, ViewScreen};
use archr_player::files::mounts::{Fs, Mount};
use archr_player::files::places::{Sort, State, STATE};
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

/// `storage/roms/snes` (a 4 MiB and a 512 KiB game) and `gba`, the panes
/// saved on them.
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

fn panes(cx: &mut Cx) -> PanesScreen {
    let mut s = PanesScreen::open(cx, false);
    settle(&mut s, cx);
    s
}

fn toast(cx: &Cx) -> Option<String> {
    cx.toast.as_ref().map(|t| t.text.clone())
}

/// The actions over `s`, as Y on the panes opens them.
fn actions(s: &mut PanesScreen, cx: &mut Cx) -> ActionsScreen {
    assert!(matches!(press(s, cx, Button::Y), Nav::Push(ScreenId::S40c)));
    let mut menu = ActionsScreen::on(s.shared(), false);
    settle(&mut menu, cx);
    menu
}

/// Moves the menu's focus to `label` and presses A.
fn choose(menu: &mut dyn Screen, cx: &mut Cx, labels: &[String], label: &str) -> Nav {
    let at = labels
        .iter()
        .position(|l| l == label)
        .unwrap_or_else(|| panic!("{label} not in {labels:?}"));
    for _ in 0..at {
        press(menu, cx, Button::Down);
    }
    press(menu, cx, Button::A)
}

fn labels(menu: &ActionsScreen, cx: &Cx) -> Vec<String> {
    menu.lines(cx).into_iter().map(|(l, _)| l).collect()
}

fn why(menu: &ActionsScreen, cx: &Cx, label: &str) -> Option<String> {
    menu.lines(cx)
        .into_iter()
        .find(|(l, _)| l == label)
        .unwrap_or_else(|| panic!("{label}"))
        .1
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

#[test]
fn the_four_screens_are_registered() {
    for id in [
        ScreenId::S40c,
        ScreenId::S40d,
        ScreenId::S40l,
        ScreenId::S40o,
    ] {
        assert!(REGISTERED.contains(&id), "{id:?}");
    }
}

#[test]
fn menu_lists_the_mockups_actions() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let menu = actions(&mut s, &mut cx);
    assert_eq!(
        labels(&menu, &cx),
        [
            "Copiar",
            "Recortar",
            "Colar aqui",
            "Renomear",
            "Apagar…",
            "Novo arquivo",
            "Nova pasta",
            "Permissões",
            "Propriedades",
            "Adicionar aos favoritos",
        ]
    );
    // The item's name, its size and its folder on top.
    assert_eq!(
        menu.head(&cx),
        (
            "Chrono Trigger (USA).sfc".into(),
            "4,0 MB · roms/snes".into()
        )
    );
}

#[test]
fn menu_greys_paste_without_clip() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut menu = actions(&mut s, &mut cx);
    assert_eq!(
        why(&menu, &cx, "Colar aqui").as_deref(),
        Some("Nada copiado ainda")
    );
    cx.toast = None;
    // Greyed: A says why and nothing happens.
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Colar aqui"),
        Nav::Stay
    ));
    assert_eq!(toast(&cx).as_deref(), Some("Nada copiado ainda"));
    s.shared().borrow_mut().clip = Some(Clip {
        paths: vec![cx.at("/storage/roms/gba/Golden Sun (USA).gba")],
        cut: false,
        from: cx.at("/storage/roms/gba"),
    });
    assert_eq!(why(&menu, &cx, "Colar aqui"), None);
}

#[test]
fn menu_greys_writes_in_a_protected_place() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    // /storage/roms: the engine never writes into its root.
    press(&mut s, &mut cx, Button::B);
    let menu = actions(&mut s, &mut cx);
    for label in [
        "Recortar",
        "Renomear",
        "Apagar…",
        "Novo arquivo",
        "Nova pasta",
        "Permissões",
    ] {
        assert_eq!(
            why(&menu, &cx, label).as_deref(),
            Some("Esta pasta não pode ser alterada"),
            "{label}"
        );
    }
    assert_eq!(why(&menu, &cx, "Copiar"), None);
    assert_eq!(why(&menu, &cx, "Propriedades"), None);
}

#[test]
fn menu_greys_permissions_without_them() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    s.shared().borrow_mut().mounts = vec![Mount {
        root: PathBuf::from("/storage/roms/snes"),
        dev: 0,
        source: "/dev/sda1".into(),
        fs: Fs::Vfat,
        read_only: false,
    }];
    let menu = actions(&mut s, &mut cx);
    assert_eq!(
        why(&menu, &cx, "Permissões").as_deref(),
        Some("Este cartão não guarda permissões")
    );
}

#[test]
fn menu_marked_applies_to_all() {
    let (dir, mut cx) = world();
    sized(&dir.path().join("storage/roms/snes/Yoshi (USA).sfc"), 10);
    let mut s = panes(&mut cx);
    s.select_all(&mut cx);
    assert_eq!(s.shared().borrow().panes[0].marked.len(), 3);
    let mut menu = actions(&mut s, &mut cx);
    assert_eq!(menu.head(&cx).0, "3 itens");
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Copiar"),
        Nav::Pop
    ));
    let a = s.shared();
    let a = a.borrow();
    let clip = a.clip.as_ref().expect("a clip");
    assert_eq!(clip.paths.len(), 3);
    assert!(!clip.cut);
    assert_eq!(clip.from, cx.at("/storage/roms/snes"));
    // The marks did their job.
    assert!(a.panes[0].marked.is_empty());
}

#[test]
fn cut_then_paste_moves_and_refreshes_both_panes() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx);
    // Recortar Chrono Trigger in the left pane.
    let mut menu = actions(&mut s, &mut cx);
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Recortar"),
        Nav::Pop
    ));
    assert!(s.shared().borrow().clip.as_ref().unwrap().cut);
    // Colar aqui in the right pane.
    press(&mut s, &mut cx, Button::R);
    let mut menu = actions(&mut s, &mut cx);
    let all = labels(&menu, &cx);
    let nav = choose(&mut menu, &mut cx, &all, "Colar aqui");
    assert!(matches!(nav, Nav::Pop | Nav::Replace(ScreenId::S40e)));
    // The job's end lists both panes again.
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until
        && !s
            .shared()
            .borrow()
            .names(1)
            .contains(&"Chrono Trigger (USA).sfc")
    {
        s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    settle(&mut s, &mut cx);
    let a = s.shared();
    let a = a.borrow();
    assert!(dir
        .path()
        .join("storage/roms/gba/Chrono Trigger (USA).sfc")
        .is_file());
    assert_eq!(a.names(0), ["F-Zero (USA).sfc"]);
    assert!(a.names(1).contains(&"Chrono Trigger (USA).sfc"));
    // A move empties the clipboard.
    assert!(a.clip.is_none());
}

#[test]
fn rename_disabled_with_many() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    s.select_all(&mut cx);
    let mut menu = actions(&mut s, &mut cx);
    assert_eq!(
        why(&menu, &cx, "Renomear").as_deref(),
        Some("Só com um item")
    );
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Renomear"),
        Nav::Stay
    ));
    // One marked: Renomear is there again.
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    press(&mut s, &mut cx, Button::X);
    let menu = actions(&mut s, &mut cx);
    assert_eq!(why(&menu, &cx, "Renomear"), None);
}

#[test]
fn rename_keeps_the_extension() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut menu = actions(&mut s, &mut cx);
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Renomear"),
        Nav::Replace(ScreenId::S40o)
    ));
    let mut name = NameScreen::open(&cx, s.shared());
    assert_eq!(name.text(), "Chrono Trigger (USA)");
    assert!(matches!(name.submit(&mut cx, "Chrono"), Nav::Stay));
    assert!(matches!(until_nav(&mut name, &mut cx), Nav::Pop));
    assert!(dir.path().join("storage/roms/snes/Chrono.sfc").is_file());
}

#[test]
fn rename_onto_an_existing_name_says_so() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut menu = actions(&mut s, &mut cx);
    let all = labels(&menu, &cx);
    choose(&mut menu, &mut cx, &all, "Renomear");
    let mut name = NameScreen::open(&cx, s.shared());
    cx.toast = None;
    assert!(matches!(name.submit(&mut cx, "F-Zero (USA)"), Nav::Stay));
    assert_eq!(
        toast(&cx).as_deref(),
        Some("Já existe um item com esse nome")
    );
}

/// The NOVO ARQUIVO submenu, opened from the actions.
fn new_file_menu(s: &mut PanesScreen, cx: &mut Cx) -> ActionsScreen {
    let mut menu = actions(s, cx);
    let all = labels(&menu, cx);
    assert!(matches!(
        choose(&mut menu, cx, &all, "Novo arquivo"),
        Nav::Stay
    ));
    assert_eq!(menu.id(), ScreenId::S40d);
    menu
}

#[test]
fn new_file_submenu_lists_the_templates() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let menu = new_file_menu(&mut s, &mut cx);
    let lines = menu.sub_lines(&cx);
    let names: Vec<&str> = lines.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "Texto",
            "Script",
            "Configuração",
            "Configuração",
            "Lista de discos"
        ]
    );
    assert_eq!(lines[0].1, ".txt");
    assert_eq!(lines[1].1, ".sh · #!/bin/bash · executável");
    assert_eq!(lines[4].1, ".m3u");
}

#[test]
fn new_sh_on_vfat_says_no_exec_bit() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    s.shared().borrow_mut().mounts = vec![Mount {
        root: PathBuf::from("/storage/roms/snes"),
        dev: 0,
        source: "/dev/sda1".into(),
        fs: Fs::Vfat,
        read_only: false,
    }];
    let menu = new_file_menu(&mut s, &mut cx);
    let script = &menu.sub_lines(&cx)[1].1;
    assert!(
        script.contains("sem bit de execução neste cartão"),
        "{script}"
    );
}

#[test]
fn b_closes_the_submenu_first() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut menu = new_file_menu(&mut s, &mut cx);
    assert!(matches!(press(&mut menu, &mut cx, Button::B), Nav::Stay));
    assert_eq!(menu.id(), ScreenId::S40c);
    assert!(matches!(press(&mut menu, &mut cx, Button::B), Nav::Pop));
}

#[test]
fn new_file_opens_editor() {
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut menu = new_file_menu(&mut s, &mut cx);
    // Texto .txt.
    assert!(matches!(
        press(&mut menu, &mut cx, Button::A),
        Nav::Replace(ScreenId::S40o)
    ));
    let mut name = screens::build(ScreenId::S40o, &mut cx);
    assert_eq!(name.id(), ScreenId::S40o);
    // novo.txt, the stem to type: START takes it.
    let nav = match press(name.as_mut(), &mut cx, Button::Start) {
        Nav::Stay => until_nav(name.as_mut(), &mut cx),
        nav => nav,
    };
    assert!(matches!(nav, Nav::Replace(ScreenId::S40h)));
    let file = dir.path().join("storage/roms/snes/novo.txt");
    assert!(file.is_file());
    let a = s.shared();
    assert_eq!(a.borrow().editing(), Some(file.as_path()));
    // The editor gets the panes' state.
    assert!(matches!(cx.pending, Some(screens::Open::Arquivos(_))));
}

#[test]
fn new_script_is_executable() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut menu = new_file_menu(&mut s, &mut cx);
    press(&mut menu, &mut cx, Button::Down);
    assert!(matches!(
        press(&mut menu, &mut cx, Button::A),
        Nav::Replace(ScreenId::S40o)
    ));
    let mut name = NameScreen::open(&cx, s.shared());
    assert_eq!(name.text(), "novo");
    name.submit(&mut cx, "abrir");
    assert!(matches!(
        until_nav(&mut name, &mut cx),
        Nav::Replace(ScreenId::S40h)
    ));
    let file = dir.path().join("storage/roms/snes/abrir.sh");
    assert_eq!(fs::read(&file).unwrap(), b"#!/bin/bash\n\n");
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o755
    );
}

#[test]
fn name_keyboard_refuses_fat_illegal() {
    let (dir, mut cx) = world();
    let usb = dir.path().join("storage/usb");
    fs::create_dir_all(&usb).unwrap();
    let mut s = panes(&mut cx);
    {
        let a = s.shared();
        let mut a = a.borrow_mut();
        a.mounts = vec![Mount {
            root: PathBuf::from("/storage/usb"),
            dev: 0,
            source: "/dev/sda1".into(),
            fs: Fs::Vfat,
            read_only: false,
        }];
        a.go(0, usb.clone(), None);
    }
    settle(&mut s, &mut cx);
    let mut menu = actions(&mut s, &mut cx);
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Nova pasta"),
        Nav::Replace(ScreenId::S40o)
    ));
    let mut name = NameScreen::open(&cx, s.shared());
    cx.toast = None;
    for bad in ["a:b", "a?b", "fim."] {
        assert!(matches!(name.submit(&mut cx, bad), Nav::Stay));
        assert_eq!(
            toast(&cx).as_deref(),
            Some(format!("Nome inválido neste cartão: {bad}").as_str())
        );
        assert!(!usb.join(bad).exists());
    }
    // A name FAT keeps: the folder is made.
    assert!(matches!(name.submit(&mut cx, "saves"), Nav::Stay));
    assert!(matches!(until_nav(&mut name, &mut cx), Nav::Pop));
    assert!(usb.join("saves").is_dir());
}

#[test]
fn y_on_the_menu_adds_to_favorites() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut menu = actions(&mut s, &mut cx);
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Adicionar aos favoritos"),
        Nav::Pop
    ));
    assert_eq!(toast(&cx).as_deref(), Some("Adicionado aos favoritos"));
    let a = s.shared();
    assert_eq!(
        a.borrow().state.favorites,
        [PathBuf::from("/storage/roms/snes/Chrono Trigger (USA).sfc")]
    );
    let menu = actions(&mut s, &mut cx);
    assert!(labels(&menu, &cx).contains(&"Remover dos favoritos".to_owned()));
}

#[test]
fn delete_and_properties_open_their_screens() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut menu = actions(&mut s, &mut cx);
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Apagar…"),
        Nav::Replace(ScreenId::S40g)
    ));
    assert_eq!(
        s.shared().borrow().subject(),
        [cx.at("/storage/roms/snes/Chrono Trigger (USA).sfc")]
    );
    let mut menu = actions(&mut s, &mut cx);
    let all = labels(&menu, &cx);
    assert!(matches!(
        choose(&mut menu, &mut cx, &all, "Propriedades"),
        Nav::Replace(ScreenId::S40i)
    ));
}

// ---------------------------------------------------------------- S40l

fn view(s: &mut PanesScreen, cx: &mut Cx) -> ViewScreen {
    assert!(matches!(
        press(s, cx, Button::Start),
        Nav::Push(ScreenId::S40l)
    ));
    let mut v = ViewScreen::on(s.shared());
    settle(&mut v, cx);
    v
}

#[test]
fn view_sheet_lists_its_choices() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let v = view(&mut s, &mut cx);
    assert_eq!(
        v.lines(&cx),
        [
            "Nome ↑",
            "Tamanho",
            "Data",
            "Tipo",
            "Mostrar ocultos",
            "Selecionar tudo",
            "Inverter seleção",
            "Locais",
            "Lixeira",
        ]
    );
}

#[test]
fn view_sheet_sort_size_persists() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut v = view(&mut s, &mut cx);
    let all = v.lines(&cx);
    assert!(matches!(
        choose(&mut v, &mut cx, &all, "Tamanho"),
        Nav::Stay
    ));
    assert_eq!(v.lines(&cx)[1], "Tamanho ↑");
    settle(&mut s, &mut cx);
    let a = s.shared();
    assert_eq!(a.borrow().state.sort, Sort::Size);
    assert_eq!(
        a.borrow().names(0),
        ["F-Zero (USA).sfc", "Chrono Trigger (USA).sfc"]
    );
    // A again: the other way.
    press(&mut v, &mut cx, Button::A);
    assert_eq!(v.lines(&cx)[1], "Tamanho ↓");
    settle(&mut s, &mut cx);
    assert_eq!(
        a.borrow().names(0),
        ["Chrono Trigger (USA).sfc", "F-Zero (USA).sfc"]
    );
    // Saved.
    let until = Instant::now() + Duration::from_secs(5);
    while a.borrow().saving() && Instant::now() < until {
        a.borrow_mut().tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    let saved = State::load(&cx.at(STATE));
    assert_eq!(saved.sort, Sort::Size);
    assert!(saved.descending);
}

#[test]
fn view_sheet_shows_hidden_files() {
    let (dir, mut cx) = world();
    sized(&dir.path().join("storage/roms/snes/.oculto"), 1);
    let mut s = panes(&mut cx);
    assert!(!s.shared().borrow().names(0).contains(&".oculto"));
    let mut v = view(&mut s, &mut cx);
    let all = v.lines(&cx);
    choose(&mut v, &mut cx, &all, "Mostrar ocultos");
    settle(&mut s, &mut cx);
    let a = s.shared();
    assert!(a.borrow().state.hidden);
    assert!(a.borrow().names(0).contains(&".oculto"));
}

#[test]
fn invert_selection() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    // Chrono Trigger marked.
    press(&mut s, &mut cx, Button::X);
    let mut v = view(&mut s, &mut cx);
    let all = v.lines(&cx);
    assert!(matches!(
        choose(&mut v, &mut cx, &all, "Inverter seleção"),
        Nav::Pop
    ));
    let a = s.shared();
    let a = a.borrow();
    let marked: Vec<&PathBuf> = a.panes[0].marked.iter().collect();
    assert_eq!(marked, [&cx.at("/storage/roms/snes/F-Zero (USA).sfc")]);
    assert_eq!(s.status(&cx).as_deref(), Some("1 selecionado · 512 KB"));
}

#[test]
fn view_sheet_opens_places_and_trash() {
    let (_dir, mut cx) = world();
    let mut s = panes(&mut cx);
    let mut v = view(&mut s, &mut cx);
    let all = v.lines(&cx);
    assert!(matches!(
        choose(&mut v, &mut cx, &all, "Locais"),
        Nav::Replace(ScreenId::S40b)
    ));
    let mut v = view(&mut s, &mut cx);
    let all = v.lines(&cx);
    assert!(matches!(
        choose(&mut v, &mut cx, &all, "Lixeira"),
        Nav::Replace(ScreenId::S40j)
    ));
}

// ---------------------------------------------------- fix round (review)

/// The panes with `caf\xE9.sfc` (not UTF-8) in snes, the focus on it, and
/// Renomear chosen: the name keyboard on it.
fn rename_latin1(cx: &mut Cx, dir: &Path) -> (PanesScreen, NameScreen, PathBuf) {
    use std::os::unix::ffi::OsStrExt;
    let odd = dir
        .join("storage/roms/snes")
        .join(std::ffi::OsStr::from_bytes(b"caf\xe9.sfc"));
    sized(&odd, 3);
    let mut s = panes(cx);
    {
        let a = s.shared();
        let mut a = a.borrow_mut();
        let at = a.panes[0]
            .listing
            .entries
            .iter()
            .position(|e| e.path == odd)
            .expect("listed");
        a.panes[0].scroll.focus = at;
    }
    let mut menu = actions(&mut s, cx);
    let all = labels(&menu, cx);
    assert!(matches!(
        choose(&mut menu, cx, &all, "Renomear"),
        Nav::Replace(ScreenId::S40o)
    ));
    let name = NameScreen::open(cx, s.shared());
    (s, name, odd)
}

#[test]
fn unchanged_rename_keeps_a_non_utf8_name() {
    let (dir, mut cx) = world();
    let (s, mut name, odd) = rename_latin1(&mut cx, dir.path());
    assert_eq!(name.text(), "caf\u{FFFD}");
    // START with nothing typed: nothing renamed, the bytes stay.
    let typed = name.text().to_owned();
    assert!(matches!(name.submit(&mut cx, &typed), Nav::Pop));
    assert!(!s.shared().borrow().busy());
    assert!(odd.is_file());
    let names: Vec<_> = fs::read_dir(dir.path().join("storage/roms/snes"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(!names
        .iter()
        .any(|n| n.to_string_lossy().contains('\u{FFFD}') && n != odd.file_name().unwrap()));
}

#[test]
fn a_typed_replacement_char_is_refused() {
    let (dir, mut cx) = world();
    let (_s, mut name, odd) = rename_latin1(&mut cx, dir.path());
    cx.toast = None;
    assert!(matches!(name.submit(&mut cx, "caf\u{FFFD}2"), Nav::Stay));
    assert_eq!(
        toast(&cx).as_deref(),
        Some("Nome inválido neste cartão: caf\u{FFFD}2.sfc")
    );
    assert!(odd.is_file());
}

#[test]
fn edited_rename_of_a_non_utf8_name_works() {
    let (dir, mut cx) = world();
    let (_s, mut name, odd) = rename_latin1(&mut cx, dir.path());
    assert!(matches!(name.submit(&mut cx, "cafe"), Nav::Stay));
    assert!(matches!(until_nav(&mut name, &mut cx), Nav::Pop));
    assert!(!odd.exists());
    assert!(dir.path().join("storage/roms/snes/cafe.sfc").is_file());
}

/// The name keyboard of a new .txt file over the panes.
fn new_txt(cx: &mut Cx) -> (PanesScreen, NameScreen) {
    let mut s = panes(cx);
    let mut menu = new_file_menu(&mut s, cx);
    assert!(matches!(
        press(&mut menu, cx, Button::A),
        Nav::Replace(ScreenId::S40o)
    ));
    let name = NameScreen::open(cx, s.shared());
    (s, name)
}

#[test]
fn the_new_files_stem_is_selected() {
    let (_dir, mut cx) = world();
    let (_s, mut name) = new_txt(&mut cx);
    assert_eq!(name.text(), "novo");
    assert!(name.selected());
    // Moving over the keys keeps it (the field has no caret to move).
    press(&mut name, &mut cx, Button::Right);
    press(&mut name, &mut cx, Button::Down);
    assert!(name.selected());
    // A on a letter types over the stem.
    press(&mut name, &mut cx, Button::A);
    assert!(!name.selected());
    assert_eq!(name.text().chars().count(), 1);
    assert_ne!(name.text(), "n");
}

#[test]
fn erase_on_the_selected_stem_takes_it_all() {
    for erase in [Button::Y, Button::X] {
        let (_dir, mut cx) = world();
        let (_s, mut name) = new_txt(&mut cx);
        press(&mut name, &mut cx, erase);
        assert_eq!(name.text(), "");
        assert!(!name.selected());
    }
}
