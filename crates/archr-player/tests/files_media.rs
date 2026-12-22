//! Archives and media lists inside Arquivos (plan 5, Task 11; F127, F132,
//! F134): a compressed file's tree (S16b) and its extraction, a media list's
//! items (S16d), and playing from the manager with the way back to the
//! folder. 7-Zip is a shell script standing in for it; every path is under a
//! temp tree standing for the console's file system.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::files::ops::Env;
use archr_player::nav::{Button, Nav, Screen, ScreenId, Stack};
use archr_player::screens::archive::ArchiveScreen;
use archr_player::screens::files::FilesScreen;
use archr_player::screens::medialist::{self, MediaListScreen, Target};
use archr_player::screens::{self, Open, REGISTERED};
use archr_player_proto::{Command, Kind};
use archr_ui::keyboard::{Key, Mode};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn world() -> (tempfile::TempDir, Cx) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("storage/roms")).unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    cx.daemon = DaemonLink::recording();
    (dir, cx)
}

fn roms(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("storage/roms")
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

/// A shell script standing for 7-Zip: `l` lists `listing`; `x` extracts a
/// file `f.txt` into the `-o` folder when the password on stdin is `good`
/// (any, when `open`), else says "Wrong password"; every `x` is logged.
fn fake_7z(dir: &Path, listing: &str, locked: bool, header: bool) -> PathBuf {
    let log = dir.join("x.log");
    let p = dir.join("fake7z");
    let body = format!(
        "#!/bin/sh\npw=$(cat)\nif [ \"$1\" = l ]; then\n{head}cat <<'EOT'\n{listing}\nEOT\nexit 0\nfi\necho x >> {log}\n{gate}for a in \"$@\"; do case \"$a\" in -o*) out=\"${{a#-o}}\";; esac; done\nmkdir -p \"$out\"\necho hi > \"$out/f.txt\"\nexit 0\n",
        head = if header {
            "[ \"$pw\" = good ] || { echo 'ERROR: Wrong password : x' >&2; exit 2; }\n"
        } else {
            ""
        },
        gate = if locked {
            "[ \"$pw\" = good ] || { echo 'ERROR: Wrong password : x' >&2; exit 2; }\n"
        } else {
            ""
        },
        log = log.display(),
    );
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn env_for(dir: &tempfile::TempDir, seven: &Path) -> Env {
    Env {
        trusted_roots: vec![dir.path().to_path_buf()],
        seven_zip: seven.to_path_buf(),
        ..Env::default()
    }
}

const TREE: &str = "Path = Natal\nSize = 0\nFolder = +\nEncrypted = -\n\nPath = Natal/a.jpg\nSize = 3100000\nFolder = -\nEncrypted = -\n\nPath = Praia/sub/b.mp4\nSize = 84000000\nFolder = -\nEncrypted = -\n\nPath = IMG_1.jpg\nSize = 2800000\nFolder = -\nEncrypted = -\n\nPath = leia-me.txt\nSize = 1000\nFolder = -\nEncrypted = -\n";

fn archive_at(dir: &tempfile::TempDir, cx: &mut Cx, seven: &Path) -> ArchiveScreen {
    let zip = roms(dir).join("pack.zip");
    fs::write(&zip, vec![1u8; 5000]).unwrap();
    let mut s = ArchiveScreen::at_with(cx, zip, env_for(dir, seven));
    settle(&mut s, cx);
    s
}

fn choose(s: &mut ArchiveScreen, cx: &mut Cx, label: &str) -> Nav {
    press(s, cx, Button::X);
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

fn type_key(s: &mut ArchiveScreen, cx: &mut Cx, key: Key) {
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

fn type_word(s: &mut ArchiveScreen, cx: &mut Cx, word: &'static str) {
    for i in 0..word.len() {
        type_key(s, cx, Key::Char(&word[i..=i]));
    }
    type_key(s, cx, Key::Submit);
}

#[test]
fn registered_and_ids() {
    for (id, code, slug) in [
        (ScreenId::S16b, "s16b", "s16b-compactado"),
        (ScreenId::S16d, "s16d", "s16d-lista-de-midia"),
    ] {
        assert!(REGISTERED.contains(&id));
        assert_eq!(id.code(), code);
        assert_eq!(id.slug(), slug);
    }
}

#[test]
fn archive_tree_navigation() {
    let (dir, mut cx) = world();
    let seven = fake_7z(dir.path(), TREE, false, false);
    let mut s = archive_at(&dir, &mut cx, &seven);
    // Folders first (a folder no entry names is still a folder), then files.
    assert_eq!(s.names(), ["Natal", "Praia", "IMG_1.jpg", "leia-me.txt"]);
    assert_eq!(s.cwd(), "");
    assert_eq!(s.id(), ScreenId::S16b);
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.names(), ["a.jpg"]);
    assert_eq!(s.cwd(), "Natal");
    // B goes up, the focus on the folder it came from.
    press(&mut s, &mut cx, Button::B);
    assert_eq!(s.cwd(), "");
    assert_eq!(s.focus(), 0);
    press(&mut s, &mut cx, Button::Down);
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.names(), ["sub"]);
    press(&mut s, &mut cx, Button::A);
    assert_eq!(s.names(), ["b.mp4"]);
    assert_eq!(s.cwd(), "Praia/sub");
    press(&mut s, &mut cx, Button::B);
    press(&mut s, &mut cx, Button::B);
    assert_eq!(s.cwd(), "");
    assert_eq!(s.focus(), 1, "back on Praia");
    // At the root, B goes back to the folder of Arquivos.
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Pop));
    // The pill: the kind and the size of the file.
    assert_eq!(s.pill(&cx), "ZIP · 4,9 KB");
}

#[test]
fn extract_here_and_subfolder_names() {
    let (dir, mut cx) = world();
    let seven = fake_7z(dir.path(), TREE, false, false);
    let mut s = archive_at(&dir, &mut cx, &seven);
    let labels: Vec<String> = s.menu(&cx).into_iter().map(|(l, _)| l).collect();
    assert_eq!(
        labels,
        ["Descompactar aqui", "Descompactar em subpasta", "Cancelar"]
    );
    choose(&mut s, &mut cx, "Descompactar aqui");
    settle(&mut s, &mut cx);
    assert_eq!(toast(&cx).as_deref(), Some("Descompactado"));
    assert!(roms(&dir).join("f.txt").is_file(), "next to the archive");
    assert!(cx.files_changed, "the folder under it must list again");
    choose(&mut s, &mut cx, "Descompactar em subpasta");
    settle(&mut s, &mut cx);
    assert!(
        roms(&dir).join("pack/f.txt").is_file(),
        "a folder of its name"
    );
    choose(&mut s, &mut cx, "Descompactar em subpasta");
    settle(&mut s, &mut cx);
    assert!(
        roms(&dir).join("pack (1)/f.txt").is_file(),
        "never into one that exists"
    );
    // Cancelar closes the menu and does nothing more.
    let before = fs::read_dir(roms(&dir)).unwrap().count();
    choose(&mut s, &mut cx, "Cancelar");
    settle(&mut s, &mut cx);
    assert_eq!(fs::read_dir(roms(&dir)).unwrap().count(), before);
    assert_eq!(s.id(), ScreenId::S16b);
}

#[test]
fn encrypted_asks_password_once() {
    let (dir, mut cx) = world();
    let seven = fake_7z(dir.path(), TREE, true, false);
    let mut s = archive_at(&dir, &mut cx, &seven);
    assert!(s.keyboard().is_none());
    choose(&mut s, &mut cx, "Descompactar aqui");
    settle(&mut s, &mut cx);
    let kb = s.keyboard().expect("the password is asked");
    assert_eq!(kb.mode, Mode::Secret);
    assert!(!roms(&dir).join("f.txt").exists());
    type_word(&mut s, &mut cx, "good");
    settle(&mut s, &mut cx);
    assert!(s.keyboard().is_none(), "asked once");
    assert_eq!(toast(&cx).as_deref(), Some("Descompactado"));
    assert!(roms(&dir).join("f.txt").is_file());
    // Two runs of 7z: the first without the password, the second with it.
    let log = fs::read_to_string(dir.path().join("x.log")).unwrap();
    assert_eq!(log.lines().count(), 2);
}

#[test]
fn wrong_password_toasts_and_asks_again() {
    let (dir, mut cx) = world();
    let seven = fake_7z(dir.path(), TREE, true, false);
    let mut s = archive_at(&dir, &mut cx, &seven);
    choose(&mut s, &mut cx, "Descompactar aqui");
    settle(&mut s, &mut cx);
    type_word(&mut s, &mut cx, "bad");
    settle(&mut s, &mut cx);
    assert_eq!(toast(&cx).as_deref(), Some("Senha incorreta"));
    let kb = s.keyboard().expect("asked again");
    assert_eq!(kb.text(), "", "a fresh field");
    assert!(!roms(&dir).join("f.txt").exists());
    assert!(!cx.files_changed);
    type_word(&mut s, &mut cx, "good");
    settle(&mut s, &mut cx);
    assert!(s.keyboard().is_none());
    assert!(roms(&dir).join("f.txt").is_file());
    // B on the question gives it up.
    let (dir, mut cx) = world();
    let seven = fake_7z(dir.path(), TREE, true, false);
    let mut s = archive_at(&dir, &mut cx, &seven);
    choose(&mut s, &mut cx, "Descompactar aqui");
    settle(&mut s, &mut cx);
    press(&mut s, &mut cx, Button::B);
    assert!(s.keyboard().is_none());
    assert_eq!(s.id(), ScreenId::S16b);
}

#[test]
fn header_encrypted_lists_after_the_password() {
    let (dir, mut cx) = world();
    let seven = fake_7z(dir.path(), TREE, true, true);
    let mut s = archive_at(&dir, &mut cx, &seven);
    assert!(s.keyboard().is_some(), "the names themselves are locked");
    assert!(s.names().is_empty());
    type_word(&mut s, &mut cx, "good");
    settle(&mut s, &mut cx);
    assert_eq!(s.names(), ["Natal", "Praia", "IMG_1.jpg", "leia-me.txt"]);
    // Without a password B leaves.
    let (dir, mut cx) = world();
    let seven = fake_7z(dir.path(), TREE, true, true);
    let mut s = archive_at(&dir, &mut cx, &seven);
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Pop));
}

/// p7zip 16.02, the console's 7z, on a header-encrypted archive: the prompt
/// on stdout with no newline, the first entry on its line; a wrong password
/// says "Can not open encrypted archive. Wrong password?" (exit 2).
fn p7zip_like(dir: &Path) -> PathBuf {
    let p = dir.join("fake7z");
    fs::write(
        &p,
        "#!/bin/sh\npw=$(cat)\nprintf '\\nEnter password (will not be echoed):'\nif [ \"$pw\" != as ]; then printf '\\nERROR: senha.7z : Can not open encrypted archive. Wrong password?\\n\\nERRORS:\\nHeaders Error\\n\\n'; exit 2; fi\nprintf 'Path = in.txt\\nSize = 3\\nEncrypted = +\\n\\n'\n",
    )
    .unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn header_encrypted_7z_lists_with_the_right_password_and_tells_a_wrong_one() {
    let (dir, mut cx) = world();
    let seven = p7zip_like(dir.path());
    let a = roms(&dir).join("senha.7z");
    fs::write(&a, vec![1u8; 198]).unwrap();
    let mut s = ArchiveScreen::at_with(&mut cx, a, env_for(&dir, &seven));
    settle(&mut s, &mut cx);
    assert!(s.keyboard().is_some(), "the names are locked: asked");
    assert_eq!(toast(&cx), None, "the first ask says nothing");
    type_word(&mut s, &mut cx, "xx");
    settle(&mut s, &mut cx);
    assert_eq!(toast(&cx).as_deref(), Some("Senha incorreta"));
    assert_eq!(s.keyboard().expect("asked again").text(), "");
    type_word(&mut s, &mut cx, "as");
    settle(&mut s, &mut cx);
    assert!(s.keyboard().is_none());
    assert_eq!(s.names(), ["in.txt"], "the right password lists the file");
}

#[test]
fn a_bad_archive_says_so() {
    let (dir, mut cx) = world();
    let p = dir.path().join("fake7z");
    fs::write(
        &p,
        "#!/bin/sh\necho 'ERROR: x : Can not open the file as archive' >&2\nexit 2\n",
    )
    .unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    let s = archive_at(&dir, &mut cx, &p);
    assert!(s.failed().is_some());
    assert!(s.names().is_empty());
}

// ---------------------------------------------------------------- lists

fn write(p: &Path, text: &str) -> PathBuf {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
    p.to_path_buf()
}

fn urls(items: &[medialist::MediaItem]) -> Vec<String> {
    items
        .iter()
        .filter_map(|i| match &i.target {
            Target::Url(u) => Some(u.clone()),
            Target::File(_) => None,
        })
        .collect()
}

#[test]
fn medialist_parses_five_formats() {
    let td = tempfile::tempdir().unwrap();
    let d = td.path();
    let m3u = write(
        &d.join("a.m3u"),
        "\u{feff}#EXTM3U\n#EXTINF:-1,Antena 1\nhttp://a.example/1\n#EXTINF:-1 tvg-id=\"x\",Inconfidência\nhttps://b.example/2\n",
    );
    let m3u8 = write(
        &d.join("b.m3u8"),
        "#EXTM3U\n#EXTINF:-1,Antena 1\nhttp://a.example/1\n#EXTINF:-1,Inconfidência\nhttps://b.example/2\n",
    );
    let pls = write(
        &d.join("c.pls"),
        "[playlist]\nFile1=http://a.example/1\nTitle1=Antena 1\nFile2=https://b.example/2\nTitle2=Inconfidência\nNumberOfEntries=2\n",
    );
    let tsv = write(
        &d.join("d.tsv"),
        "Antena 1\thttp://a.example/1\nInconfidência\thttps://b.example/2\n",
    );
    let xspf = write(
        &d.join("e.xspf"),
        "<?xml version=\"1.0\"?><playlist version=\"1\" xmlns=\"http://xspf.org/ns/0/\"><trackList><track><location>http://a.example/1</location><title>Antena 1</title></track><track><title>Inconfidência</title><location>https://b.example/2</location></track></trackList></playlist>",
    );
    for p in [m3u, m3u8, pls, tsv, xspf] {
        let items = medialist::parse(&p);
        assert_eq!(
            urls(&items),
            ["http://a.example/1", "https://b.example/2"],
            "{}",
            p.display()
        );
        assert_eq!(items[0].title, "Antena 1", "{}", p.display());
        assert_eq!(items[1].title, "Inconfidência", "{}", p.display());
    }
    // A local song is read from the folder of the list, relative or not.
    let song = write(&d.join("music/um.mp3"), "x");
    let l = write(
        &d.join("l.m3u"),
        &format!("music/um.mp3\n{}\nmusic/nada.txt\n", song.display()),
    );
    let items = medialist::parse(&l);
    assert_eq!(items.len(), 2, "the text file is no media");
    assert!(matches!(&items[0].target, Target::File(p) if *p == song));
    assert_eq!(items[0].title, "um");
}

#[test]
fn medialist_drops_non_http_urls() {
    let td = tempfile::tempdir().unwrap();
    let d = td.path();
    let m3u = write(
        &d.join("a.m3u"),
        "file:///etc/passwd\nrtmp://x.example/live\nftp://x.example/a.mp3\nmms://x.example/s\nC:\\Musicas\\a.mp3\nhttp://ok.example/stream\nhttp://\nhttp://bad host/x\n",
    );
    assert_eq!(urls(&medialist::parse(&m3u)), ["http://ok.example/stream"]);
    assert_eq!(medialist::parse(&m3u).len(), 1);
    let xspf = write(
        &d.join("b.xspf"),
        "<playlist><trackList><track><location>file:///a.mp3</location></track><track><location>rtmp://x/y</location></track><track><location>https://ok.example/s</location></track></trackList></playlist>",
    );
    assert_eq!(urls(&medialist::parse(&xspf)), ["https://ok.example/s"]);
    assert_eq!(medialist::parse(&xspf).len(), 1);
    let tsv = write(
        &d.join("c.tsv"),
        "A\tfile:///x\nB\trtmp://y\nC\thttp://ok.example/c\n",
    );
    assert_eq!(medialist::parse(&tsv).len(), 1);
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

fn list_world() -> (tempfile::TempDir, Cx, PathBuf) {
    let (dir, mut cx) = world();
    let r = roms(&dir);
    write(&r.join("music/um.mp3"), "x");
    write(&r.join("videos/cena.mp4"), "x");
    let list = write(
        &r.join("lista.m3u"),
        "#EXTINF:-1,Rádio Um\nhttp://r1.example/s\nmusic/um.mp3\nvideos/cena.mp4\n#EXTINF:-1,Rádio Dois\nhttp://r2.example/s\nmusic/falta.mp3\n",
    );
    cx.pending = Some(Open::File(list.clone()));
    (dir, cx, list)
}

#[test]
fn a_plays_local_and_remote() {
    let (dir, mut cx, list) = list_world();
    let mut s = MediaListScreen::open(&mut cx);
    settle(&mut s, &mut cx);
    assert_eq!(s.id(), ScreenId::S16d);
    assert_eq!(s.names(), ["Rádio Um", "um", "cena", "Rádio Dois", "falta"]);
    assert_eq!(s.meta(&cx), ("5 itens ·".to_owned(), "M3U".to_owned()));
    // A station: Radio, every station of the list queued, this one first.
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S08a)));
    let l = loads(&cx);
    assert_eq!(
        l.last().unwrap(),
        &(
            Kind::Radio,
            vec![
                "http://r1.example/s".to_owned(),
                "http://r2.example/s".to_owned()
            ],
            0
        )
    );
    // The second station.
    press(&mut s, &mut cx, Button::Down);
    press(&mut s, &mut cx, Button::Down);
    press(&mut s, &mut cx, Button::Down);
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S08a)));
    assert_eq!(loads(&cx).last().unwrap().2, 1);
    // A song: Music, the songs that exist.
    for _ in 0..2 {
        press(&mut s, &mut cx, Button::Up);
    }
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S08a)));
    let r = roms(&dir);
    assert_eq!(
        loads(&cx).last().unwrap(),
        &(
            Kind::Music,
            vec![r.join("music/um.mp3").to_string_lossy().into_owned()],
            0
        )
    );
    // A video.
    press(&mut s, &mut cx, Button::Down);
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S09a)));
    assert_eq!(loads(&cx).last().unwrap().0, Kind::Video);
    // A file that is gone toasts and plays nothing.
    let n = loads(&cx).len();
    press(&mut s, &mut cx, Button::Down);
    press(&mut s, &mut cx, Button::Down);
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Stay));
    assert_eq!(loads(&cx).len(), n);
    assert_eq!(toast(&cx).as_deref(), Some("O item não existe mais"));
    assert!(matches!(press(&mut s, &mut cx, Button::B), Nav::Pop));
    let _ = list;
}

#[test]
fn a_video_url_streams() {
    let (dir, mut cx) = world();
    let list = write(
        &roms(&dir).join("tv.m3u"),
        "#EXTINF:-1,Filme\nhttp://v.example/a.mp4\n",
    );
    cx.pending = Some(Open::File(list));
    let mut s = MediaListScreen::open(&mut cx);
    settle(&mut s, &mut cx);
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S09f)));
    assert_eq!(loads(&cx).last().unwrap().0, Kind::Stream);
}

fn files_world() -> (tempfile::TempDir, Cx) {
    let (dir, mut cx) = world();
    let r = roms(&dir);
    for n in ["a.mp3", "b.mp3", "c.mp3"] {
        write(&r.join("music").join(n), "x");
    }
    write(&r.join("music/z.txt"), "x");
    write(&r.join("pack.zip"), "zip");
    write(&r.join("radios.m3u"), "http://r.example/s\n");
    write(
        &r.join("estacoes.pls"),
        "[playlist]\nFile1=http://r.example/s\n",
    );
    cx.pending = None;
    (dir, cx)
}

fn files_at(cx: &mut Cx, dir: PathBuf) -> FilesScreen {
    let mut s = FilesScreen::open_at(cx, dir);
    settle(&mut s, cx);
    s
}

fn focus_on(s: &mut FilesScreen, cx: &mut Cx, name: &str) {
    let at = s.names().iter().position(|n| *n == name).unwrap();
    while s.focus() < at {
        press(s, cx, Button::Down);
    }
    while s.focus() > at {
        press(s, cx, Button::Up);
    }
}

#[test]
fn files_open_archives_and_lists() {
    let (dir, mut cx) = files_world();
    let r = roms(&dir);
    let mut s = files_at(&mut cx, r.clone());
    focus_on(&mut s, &mut cx, "pack.zip");
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S16b)));
    assert_eq!(cx.pending, Some(Open::File(r.join("pack.zip"))));
    cx.pending = None;
    focus_on(&mut s, &mut cx, "radios.m3u");
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S16d)));
    assert_eq!(cx.pending, Some(Open::File(r.join("radios.m3u"))));
    cx.pending = None;
    focus_on(&mut s, &mut cx, "estacoes.pls");
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S16d)));
}

#[test]
fn files_list_again_after_an_extraction_above_them() {
    let (dir, mut cx) = files_world();
    let r = roms(&dir);
    let mut s = files_at(&mut cx, r.clone());
    assert!(!s.names().contains(&"f.txt"));
    write(&r.join("f.txt"), "new");
    cx.files_changed = true;
    settle(&mut s, &mut cx);
    assert!(s.names().contains(&"f.txt"));
    assert!(!cx.files_changed);
}

#[test]
fn a_on_a_song_plays_its_folder_and_remembers_it() {
    let (dir, mut cx) = files_world();
    let r = roms(&dir);
    let mut s = files_at(&mut cx, r.join("music"));
    focus_on(&mut s, &mut cx, "b.mp3");
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S08a)));
    let l = loads(&cx);
    let (kind, items, start) = l.last().unwrap();
    assert_eq!(*kind, Kind::Music);
    // The songs of the folder, not the text file; this one first in play.
    assert_eq!(items.len(), 3);
    assert_eq!(*start, 1);
    assert!(items[*start].ends_with("music/b.mp3"));
}

#[test]
fn back_from_player_returns_to_folder_focus() {
    let (dir, mut cx) = files_world();
    let r = roms(&dir);
    let mut build = |id, cx: &mut Cx| screens::build(id, cx);
    let files = files_at(&mut cx, r.join("music"));
    let mut stack = Stack::new(Box::new(files));
    for _ in 0..2 {
        assert!(stack.input(Button::Down, &mut cx, &mut build));
    }
    // Focus is on c.mp3 now; A plays it and opens the player over the folder.
    assert!(stack.input(Button::A, &mut cx, &mut build));
    assert_eq!(stack.depth(), 2);
    assert_eq!(stack.top_id(), ScreenId::S08a);
    assert_eq!(loads(&cx).last().unwrap().2, 2);
    // B from the player is the folder again, on the song that played.
    assert!(stack.input(Button::B, &mut cx, &mut build));
    assert_eq!(stack.depth(), 1);
    assert_eq!(stack.top_id(), ScreenId::S16a);
    let n = loads(&cx).len();
    assert!(stack.input(Button::A, &mut cx, &mut build));
    settle(stack.top(), &mut cx);
    let l = loads(&cx);
    assert_eq!(l.len(), n + 1);
    assert_eq!(l.last().unwrap().2, 2, "the focus stayed on c.mp3");
}

#[test]
fn a_list_in_the_iptv_folder_opens_iptv_not_the_media_list() {
    // A user sent link.m3u as IPTV; opened from the manager it showed as a
    // music list. In /storage/roms/iptv a list opens IPTV's own lists
    // (S12f), behind the IPTV notice the first time.
    let (dir, mut cx) = files_world();
    let iptv = roms(&dir).join("iptv");
    write(&iptv.join("link.m3u"), "http://tv.example/get.php?a=1\n");
    let mut s = files_at(&mut cx, iptv.clone());
    focus_on(&mut s, &mut cx, "link.m3u");
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S03b)));
    assert_eq!(cx.pending, Some(Open::Then(ScreenId::S12f)));
    cx.pending = None;
    cx.prefs.notice_iptv = archr_player::screens::notices::NOTICE_VERSION;
    let nav = press(&mut s, &mut cx, Button::A);
    assert!(matches!(nav, Nav::Push(ScreenId::S12f)));
}
