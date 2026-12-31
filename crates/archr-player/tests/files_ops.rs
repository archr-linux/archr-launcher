//! The file manager's engine (Task 9, F123-F128): listing, kinds, protected
//! folders, copy, move, delete, zip, 7z. Every test works in its own
//! temporary directory; nothing touches a real path.

use archr_player::files::archive::{self, MAX_ARCHIVE_ENTRIES};
use archr_player::files::ops::{
    only_case_changes, run, Control, Env, Job, Meter, Op, OpError, Outcome,
};
use archr_player::files::{
    free_name, kind_of, list, protected, valid_name, valid_name_in, writable, Kind, MAX_ENTRIES,
};
use archr_scraper::keyed::Secret;
use std::fs;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn write(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn names(dir: &Path, hidden: bool) -> Vec<String> {
    list(dir, hidden)
        .unwrap()
        .entries
        .into_iter()
        .map(|e| e.name)
        .collect()
}

fn run_sync(op: Op) -> Outcome {
    run(&op, &Env::default(), &Control::new())
}

fn tree(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let rel = e.path().strip_prefix(base).unwrap().display().to_string();
            out.push(rel);
            if e.file_type().unwrap().is_dir() {
                walk(base, &e.path(), out);
            }
        }
    }
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn folders_first_natural_order() {
    let td = tempfile::tempdir().unwrap();
    for f in ["file10", "file2", "File1", "z.txt"] {
        write(&td.path().join(f), b"x");
    }
    for d in ["b", "A"] {
        fs::create_dir(td.path().join(d)).unwrap();
    }
    assert_eq!(
        names(td.path(), false),
        ["A", "b", "File1", "file2", "file10", "z.txt"]
    );
}

#[test]
fn hidden_toggle() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join(".secret"), b"x");
    write(&td.path().join("shown"), b"x");
    assert_eq!(names(td.path(), false), ["shown"]);
    assert_eq!(names(td.path(), true), [".secret", "shown"]);
    let l = list(td.path(), true).unwrap();
    assert!(l.entries[0].hidden && !l.entries[1].hidden);
}

#[test]
fn listing_caps_at_4096_and_says_truncated() {
    let td = tempfile::tempdir().unwrap();
    for i in 0..(MAX_ENTRIES + 4) {
        fs::write(td.path().join(format!("f{i:05}")), b"").unwrap();
    }
    let l = list(td.path(), false).unwrap();
    assert_eq!(l.entries.len(), MAX_ENTRIES);
    assert!(l.truncated);
    let small = tempfile::tempdir().unwrap();
    write(&small.path().join("a"), b"");
    assert!(!list(small.path(), false).unwrap().truncated);
}

#[test]
fn kinds_from_extension_and_exec_bit() {
    let td = tempfile::tempdir().unwrap();
    let cases = [
        ("a.zip", Kind::Archive),
        ("a.CBR", Kind::Archive),
        ("a.tar.gz", Kind::Archive),
        ("a.iso", Kind::Archive),
        ("a.sh", Kind::Script),
        ("a.pdf", Kind::Pdf),
        ("a.m3u", Kind::Playlist),
        ("a.m3u8", Kind::Playlist),
        ("a.pls", Kind::Station),
        ("a.xspf", Kind::Station),
        ("a.tsv", Kind::Station),
        ("a.txt", Kind::Text),
        ("a.json", Kind::Text),
        ("a.mp3", Kind::Audio),
        ("a.FLAC", Kind::Audio),
        ("a.mkv", Kind::Video),
        ("a.png", Kind::Image),
        ("a.bin2", Kind::Other),
    ];
    for (name, want) in cases {
        let p = td.path().join(name);
        write(&p, b"data");
        let m = fs::symlink_metadata(&p).unwrap();
        assert_eq!(kind_of(&p, &m), want, "{name}");
    }
    let d = td.path().join("dir");
    fs::create_dir(&d).unwrap();
    assert_eq!(kind_of(&d, &fs::metadata(&d).unwrap()), Kind::Dir);
    // The exec bit makes a plain file an Exec; an ELF header does too.
    let x = td.path().join("run");
    write(&x, b"data");
    fs::set_permissions(&x, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(kind_of(&x, &fs::metadata(&x).unwrap()), Kind::Exec);
    let elf = td.path().join("prog");
    write(&elf, b"\x7fELF\x02\x01\x01rest");
    assert_eq!(kind_of(&elf, &fs::metadata(&elf).unwrap()), Kind::Exec);
    // A symlink to a folder lists as a folder.
    let l = td.path().join("link");
    symlink(&d, &l).unwrap();
    assert_eq!(kind_of(&l, &fs::metadata(&l).unwrap()), Kind::Dir);
}

#[test]
fn protected_paths_refused_for_delete_rename_move() {
    for p in [
        "/",
        "/etc",
        "/usr",
        "/storage",
        "/storage/roms",
        "/storage/.config",
        "/home",
        "/roms2",
        "/etc/passwd",
        "/usr/bin/7z",
        "/proc/1",
        "/sys/class",
        "/dev/null",
        "/boot/x",
        "/flash/x",
        "/etc/",
        "/storage/roms/..",
    ] {
        assert!(protected(Path::new(p)), "{p}");
    }
    for p in ["/storage/roms/snes", "/home/user", "/tmp/x", "/var/tmp"] {
        assert!(!protected(Path::new(p)), "{p}");
    }
    for op in [
        Op::Delete(vec!["/etc".into()]),
        Op::Delete(vec!["/storage/roms".into()]),
        Op::Delete(vec!["/".into()]),
        Op::Rename {
            from: "/storage/roms".into(),
            name: "x".into(),
        },
        Op::Rename {
            from: "/usr".into(),
            name: "x".into(),
        },
        Op::Move {
            from: vec!["/usr".into()],
            to: "/tmp".into(),
        },
        Op::Move {
            from: vec!["/storage".into()],
            to: "/tmp".into(),
        },
    ] {
        match run_sync(op) {
            Outcome::Failed(OpError::Protected(_)) => {}
            o => panic!("expected Protected, got {o:?}"),
        }
    }
    // A symlink to /etc inside an allowed folder does not open the door,
    // and neither does a ".." component.
    let td = tempfile::tempdir().unwrap();
    symlink("/etc", td.path().join("door")).unwrap();
    let o = run_sync(Op::Delete(vec![td.path().join("door/hostname")]));
    assert!(matches!(o, Outcome::Failed(OpError::Protected(_))), "{o:?}");
    fs::create_dir(td.path().join("sub")).unwrap();
    write(&td.path().join("keep"), b"k");
    let o = run_sync(Op::Delete(vec![td.path().join("sub/../keep")]));
    assert!(matches!(o, Outcome::Failed(OpError::NameInvalid)), "{o:?}");
    assert!(td.path().join("keep").exists());
    assert!(matches!(
        run_sync(Op::Delete(vec!["relative/path".into()])),
        Outcome::Failed(OpError::NameInvalid)
    ));
}

#[test]
fn delete_removes_a_symlink_not_its_target() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("real/inner.txt"), b"keep me");
    symlink(td.path().join("real"), td.path().join("link")).unwrap();
    write(&td.path().join("tree/a/b/c.txt"), b"x");
    write(&td.path().join("tree/a/d.txt"), b"x");
    symlink(td.path().join("real"), td.path().join("tree/a/inner-link")).unwrap();
    let o = run_sync(Op::Delete(vec![
        td.path().join("link"),
        td.path().join("tree"),
    ]));
    assert_eq!(o, Outcome::Done { items: 7 });
    assert!(!td.path().join("link").exists() && !td.path().join("tree").exists());
    assert_eq!(
        fs::read(td.path().join("real/inner.txt")).unwrap(),
        b"keep me"
    );
}

#[test]
fn delete_reports_progress_and_missing() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("a"), &[1u8; 1000]);
    let ctl = Control::new();
    let o = run(
        &Op::Delete(vec![td.path().join("a")]),
        &Env::default(),
        &ctl,
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    let p = ctl.progress();
    assert_eq!((p.items, p.total_items), (1, 1));
    assert_eq!(
        run_sync(Op::Delete(vec![td.path().join("gone")])),
        Outcome::Failed(OpError::NotFound)
    );
}

#[test]
fn system_dirs_not_writable() {
    for p in [
        "/etc/x",
        "/usr/bin",
        "/proc/1",
        "/",
        "/storage/roms",
        "/home",
        "/var/lib",
        "/nowhere",
    ] {
        assert!(!writable(Path::new(p)), "{p}");
    }
    for p in [
        "/storage/roms/snes",
        "/tmp/x",
        "/home/u/file",
        "/roms2/a",
        "/media/usb/x",
    ] {
        assert!(writable(Path::new(p)), "{p}");
    }
    // The operations refuse a target that is not writable, before writing.
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("a"), b"x");
    let o = run_sync(Op::Copy {
        from: vec![td.path().join("a")],
        to: "/etc".into(),
    });
    assert!(matches!(o, Outcome::Failed(OpError::Protected(_))), "{o:?}");
    let o = run_sync(Op::Mkdir("/usr/newdir".into()));
    assert!(matches!(o, Outcome::Failed(OpError::Protected(_))), "{o:?}");
}

#[test]
fn copy_never_overwrites() {
    let td = tempfile::tempdir().unwrap();
    let dest = td.path().join("dest");
    write(&td.path().join("src/a.txt"), b"new");
    write(&dest.join("a.txt"), b"old");
    fs::set_permissions(
        td.path().join("src/a.txt"),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    let o = run_sync(Op::Copy {
        from: vec![td.path().join("src/a.txt")],
        to: dest.clone(),
    });
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");
    assert_eq!(fs::read(dest.join("a (1).txt")).unwrap(), b"new");
    let (s, d) = (
        fs::metadata(td.path().join("src/a.txt")).unwrap(),
        fs::metadata(dest.join("a (1).txt")).unwrap(),
    );
    assert_eq!(s.modified().unwrap(), d.modified().unwrap());
    assert_eq!(d.mode() & 0o777, 0o640);
    // And again: (2).
    run_sync(Op::Copy {
        from: vec![td.path().join("src/a.txt")],
        to: dest.clone(),
    });
    assert!(dest.join("a (2).txt").exists());
    // A folder copies as a folder, recursively; no temp name is left.
    write(&td.path().join("src/d/x/y.bin"), &[7u8; 5000]);
    let o = run_sync(Op::Copy {
        from: vec![td.path().join("src/d")],
        to: dest.clone(),
    });
    assert!(matches!(o, Outcome::Done { .. }));
    assert_eq!(fs::read(dest.join("d/x/y.bin")).unwrap(), vec![7u8; 5000]);
    assert!(names(&dest, true).iter().all(|n| !n.starts_with(".ap")));
    // free_name keeps the extension and numbers the stem.
    assert_eq!(free_name(&dest, "a.txt").file_name().unwrap(), "a (3).txt");
    assert_eq!(free_name(&dest, "new.zip").file_name().unwrap(), "new.zip");
}

#[test]
fn copy_into_itself_refused() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("d/sub/f"), b"x");
    for to in [td.path().join("d"), td.path().join("d/sub")] {
        let o = run_sync(Op::Copy {
            from: vec![td.path().join("d")],
            to,
        });
        assert_eq!(o, Outcome::Failed(OpError::IntoItself));
    }
    let o = run_sync(Op::Move {
        from: vec![td.path().join("d")],
        to: td.path().join("d/sub"),
    });
    assert_eq!(o, Outcome::Failed(OpError::IntoItself));
    assert_eq!(tree(td.path()), ["d", "d/sub", "d/sub/f"]);
    // Through a symlink too.
    symlink(td.path().join("d"), td.path().join("alias")).unwrap();
    let o = run_sync(Op::Copy {
        from: vec![td.path().join("d")],
        to: td.path().join("alias/sub"),
    });
    assert_eq!(o, Outcome::Failed(OpError::IntoItself));
}

fn shm_dir() -> Option<tempfile::TempDir> {
    let d = tempfile::tempdir_in("/dev/shm").ok()?;
    let other = tempfile::tempdir().ok()?;
    if fs::metadata(d.path()).ok()?.dev() == fs::metadata(other.path()).ok()?.dev() {
        return None;
    }
    Some(d)
}

fn env_with(root: &Path) -> Env {
    let mut env = Env::default();
    env.trusted_roots = vec![root.to_path_buf()];
    env
}

#[test]
fn move_across_fs_deletes_sources_only_after_success() {
    let Some(shm) = shm_dir() else {
        eprintln!("skipped: no second filesystem at /dev/shm");
        return;
    };
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("m/a.bin"), &vec![3u8; 600_000]);
    write(&td.path().join("m/sub/b.txt"), b"bee");
    write(&td.path().join("one.txt"), b"one");
    let env = env_with(shm.path());
    let ctl = Control::new();
    let o = run(
        &Op::Move {
            from: vec![td.path().join("m"), td.path().join("one.txt")],
            to: shm.path().to_path_buf(),
        },
        &env,
        &ctl,
    );
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
    assert!(!td.path().join("m").exists() && !td.path().join("one.txt").exists());
    assert_eq!(fs::read(shm.path().join("m/a.bin")).unwrap().len(), 600_000);
    assert_eq!(fs::read(shm.path().join("m/sub/b.txt")).unwrap(), b"bee");
    assert_eq!(fs::read(shm.path().join("one.txt")).unwrap(), b"one");

    // A cancel in the middle keeps every source and leaves nothing behind.
    let back = tempfile::tempdir().unwrap();
    write(&back.path().join("big/a.bin"), &vec![1u8; 2_000_000]);
    write(&back.path().join("big/b.bin"), &vec![2u8; 2_000_000]);
    let dest = tempfile::tempdir_in("/dev/shm").unwrap();
    let mut env = env_with(dest.path());
    let ctl = Control::new();
    let n = Arc::new(AtomicUsize::new(0));
    let (flag, count) = (ctl.cancel_flag(), n.clone());
    env.on_block = Some(Arc::new(move || {
        if count.fetch_add(1, Ordering::SeqCst) == 9 {
            flag.store(true, Ordering::SeqCst);
        }
    }));
    let o = run(
        &Op::Move {
            from: vec![back.path().join("big")],
            to: dest.path().to_path_buf(),
        },
        &env,
        &ctl,
    );
    assert_eq!(o, Outcome::Cancelled);
    assert_eq!(
        fs::read(back.path().join("big/a.bin")).unwrap().len(),
        2_000_000
    );
    assert_eq!(
        fs::read(back.path().join("big/b.bin")).unwrap().len(),
        2_000_000
    );
    assert!(tree(dest.path()).is_empty(), "{:?}", tree(dest.path()));
}

#[test]
fn move_same_fs_renames() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("a/f.txt"), b"x");
    write(&td.path().join("dest/f.txt"), b"y");
    fs::create_dir_all(td.path().join("dest")).unwrap();
    let o = run_sync(Op::Move {
        from: vec![td.path().join("a/f.txt")],
        to: td.path().join("dest"),
    });
    assert_eq!(o, Outcome::Done { items: 1 });
    assert!(!td.path().join("a/f.txt").exists());
    assert_eq!(fs::read(td.path().join("dest/f.txt")).unwrap(), b"y");
    assert_eq!(fs::read(td.path().join("dest/f (1).txt")).unwrap(), b"x");
}

#[test]
fn cancel_mid_copy_removes_partial_keeps_source() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("src/big.bin"), &vec![5u8; 3_000_000]);
    let dest = td.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let mut env = Env::default();
    let ctl = Control::new();
    let (flag, n) = (ctl.cancel_flag(), Arc::new(AtomicUsize::new(0)));
    env.on_block = Some(Arc::new(move || {
        if n.fetch_add(1, Ordering::SeqCst) == 3 {
            flag.store(true, Ordering::SeqCst);
        }
    }));
    let o = run(
        &Op::Copy {
            from: vec![td.path().join("src/big.bin")],
            to: dest.clone(),
        },
        &env,
        &ctl,
    );
    assert_eq!(o, Outcome::Cancelled);
    assert!(tree(&dest).is_empty(), "{:?}", tree(&dest));
    assert_eq!(
        fs::read(td.path().join("src/big.bin")).unwrap().len(),
        3_000_000
    );
}

#[test]
fn no_space_refused_before_start() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("a.bin"), &vec![1u8; 1_000_000]);
    let dest = td.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let mut env = Env::default();
    env.free = Arc::new(|_| Ok(10 * 1024 * 1024)); // < 1 MB + 16 MiB
    let ctl = Control::new();
    let o = run(
        &Op::Copy {
            from: vec![td.path().join("a.bin")],
            to: dest.clone(),
        },
        &env,
        &ctl,
    );
    assert_eq!(o, Outcome::Failed(OpError::NoSpace));
    assert!(tree(&dest).is_empty());
    // With room for the data plus 16 MiB it runs.
    env.free = Arc::new(|_| Ok(1_000_000 + 16 * 1024 * 1024));
    let o = run(
        &Op::Copy {
            from: vec![td.path().join("a.bin")],
            to: dest.clone(),
        },
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
}

#[test]
fn symlink_loop_terminates() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("tree/a/f.txt"), b"x");
    symlink(".", td.path().join("tree/self")).unwrap();
    symlink("..", td.path().join("tree/a/up")).unwrap();
    symlink(td.path().join("tree"), td.path().join("tree/a/abs")).unwrap();
    let dest = td.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let o = run_sync(Op::Copy {
        from: vec![td.path().join("tree")],
        to: dest.clone(),
    });
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
    // Links stay links, with their text unchanged.
    assert_eq!(
        fs::read_link(dest.join("tree/self")).unwrap(),
        Path::new(".")
    );
    assert_eq!(
        fs::read_link(dest.join("tree/a/up")).unwrap(),
        Path::new("..")
    );
    assert!(fs::symlink_metadata(dest.join("tree/a/abs"))
        .unwrap()
        .file_type()
        .is_symlink());
    // Deleting the copy ends too, and never enters the links' targets.
    let o = run_sync(Op::Delete(vec![dest.join("tree")]));
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
    assert_eq!(fs::read(td.path().join("tree/a/f.txt")).unwrap(), b"x");
}

#[test]
fn zip_is_deflate_and_part_renamed() {
    let td = tempfile::tempdir().unwrap();
    let text = "hello zip ".repeat(5000);
    write(&td.path().join("pack/doc.txt"), text.as_bytes());
    write(&td.path().join("pack/sub/empty.bin"), b"");
    fs::create_dir(td.path().join("pack/emptydir")).unwrap();
    write(&td.path().join("solo.txt"), b"solo");
    let zip_path = td.path().join("out.zip");
    write(&zip_path, b"existing, never overwritten");
    let o = run_sync(Op::Zip {
        from: vec![td.path().join("pack"), td.path().join("solo.txt")],
        to: zip_path.clone(),
    });
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
    assert_eq!(fs::read(&zip_path).unwrap(), b"existing, never overwritten");
    let made = td.path().join("out (1).zip");
    assert!(made.exists());
    assert!(names(td.path(), true).iter().all(|n| !n.ends_with(".part")));
    let mut z = zip::ZipArchive::new(fs::File::open(&made).unwrap()).unwrap();
    let mut got: Vec<String> = z.file_names().map(String::from).collect();
    got.sort();
    assert_eq!(
        got,
        [
            "pack/",
            "pack/doc.txt",
            "pack/emptydir/",
            "pack/sub/",
            "pack/sub/empty.bin",
            "solo.txt"
        ]
    );
    {
        let f = z.by_name("pack/doc.txt").unwrap();
        assert_eq!(f.compression(), zip::CompressionMethod::Deflated);
        assert!(f.compressed_size() < f.size() / 4);
    }
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name("pack/doc.txt").unwrap(), &mut s).unwrap();
    assert_eq!(s, text);
    // A cancel leaves neither the zip nor its .part.
    let mut env = Env::default();
    let ctl = Control::new();
    let flag = ctl.cancel_flag();
    env.on_block = Some(Arc::new(move || flag.store(true, Ordering::SeqCst)));
    let o = run(
        &Op::Zip {
            from: vec![td.path().join("pack")],
            to: td.path().join("c.zip"),
        },
        &env,
        &ctl,
    );
    assert_eq!(o, Outcome::Cancelled);
    assert!(names(td.path(), true)
        .iter()
        .all(|n| !n.starts_with("c.zip")));
}

fn fake_7z(dir: &Path, body: &str) -> PathBuf {
    let p = dir.join("fake7z");
    // Written by cp, not here: a test thread forking while this process
    // held the script open for writing would make running it fail with
    // "Text file busy" (ETXTBSY), as seen under a full workspace run.
    let text = dir.join("fake7z.txt");
    fs::write(&text, format!("#!/bin/sh\n{body}\n")).unwrap();
    let copied = std::process::Command::new("cp").arg(&text).arg(&p).status();
    assert!(copied.is_ok_and(|s| s.success()), "cp {}", p.display());
    fs::remove_file(&text).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn extract_password_only_on_stdin() {
    let td = tempfile::tempdir().unwrap();
    let rec = td.path().join("rec");
    fs::create_dir(&rec).unwrap();
    let seven = fake_7z(
        td.path(),
        &format!(
            "[ \"$1\" = l ] && exit 0\nprintf '%s\\n' \"$@\" > {r}/argv\ncat > {r}/stdin\nfor a in \"$@\"; do case \"$a\" in -o*) out=\"${{a#-o}}\";; esac; done\nmkdir -p \"$out/inner\"\necho hi > \"$out/inner/f.txt\"\necho top > \"$out/top.txt\"\nexit 0",
            r = rec.display()
        ),
    );
    write(&td.path().join("work/pack.7z"), b"not really");
    write(&td.path().join("work/top.txt"), b"already here");
    let mut env = Env::default();
    env.seven_zip = seven;
    let pw = "s3cr3t-pass";
    let o = run(
        &Op::Extract {
            archive: td.path().join("work/pack.7z"),
            to: td.path().join("work"),
            password: Some(Secret::new(pw.into())),
        },
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
    let argv = fs::read_to_string(rec.join("argv")).unwrap();
    assert!(!argv.contains(pw), "password in argv: {argv}");
    assert!(argv.lines().all(|a| !a.starts_with("-p")), "{argv}");
    assert_eq!(argv.lines().next(), Some("x"));
    assert!(argv.contains("-y") && argv.contains("pack.7z"));
    assert_eq!(
        fs::read_to_string(rec.join("stdin")).unwrap(),
        format!("{pw}\n")
    );
    // Moved into place; an existing name is not overwritten; no staging left.
    assert_eq!(
        fs::read(td.path().join("work/inner/f.txt")).unwrap(),
        b"hi\n"
    );
    assert_eq!(
        fs::read(td.path().join("work/top.txt")).unwrap(),
        b"already here"
    );
    assert_eq!(
        fs::read(td.path().join("work/top (1).txt")).unwrap(),
        b"top\n"
    );
    assert!(names(&td.path().join("work"), true)
        .iter()
        .all(|n| !n.starts_with(".ap7z_")));
    // Into a folder that does not exist yet ("em subpasta").
    let sub = td.path().join("work/pack");
    let o = run(
        &Op::Extract {
            archive: td.path().join("work/pack.7z"),
            to: sub.clone(),
            password: None,
        },
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
    assert_eq!(fs::read(sub.join("inner/f.txt")).unwrap(), b"hi\n");
    assert_eq!(
        archive::subfolder_target(&td.path().join("work/pack.7z")),
        td.path().join("work/pack (1)")
    );
    assert_eq!(
        archive::here_target(&td.path().join("work/pack.7z")),
        td.path().join("work")
    );
    // The password never shows in a Debug of the op or of an error.
    let op = Op::Extract {
        archive: "/x.7z".into(),
        to: "/y".into(),
        password: Some(Secret::new(pw.into())),
    };
    assert!(!format!("{op:?}").contains(pw));
}

#[test]
fn wrong_password_maps() {
    let td = tempfile::tempdir().unwrap();
    let seven = fake_7z(
        td.path(),
        "cat > /dev/null\n[ \"$1\" = l ] && exit 0\nmkdir -p \"${2#-o}/partial\"\necho 'ERROR: Wrong password : x' >&2\nexit 2",
    );
    write(&td.path().join("w/a.7z"), b"x");
    let mut env = Env::default();
    env.seven_zip = seven;
    let op = |pw: Option<&str>| Op::Extract {
        archive: td.path().join("w/a.7z"),
        to: td.path().join("w"),
        password: pw.map(|p| Secret::new(p.into())),
    };
    let o = run(&op(Some("nope")), &env, &Control::new());
    assert_eq!(o, Outcome::Failed(OpError::WrongPassword));
    let o = run(&op(None), &env, &Control::new());
    assert_eq!(o, Outcome::NeedsPassword);
    assert_eq!(names(&td.path().join("w"), true), ["a.7z"]);
    // Listing maps the same way.
    let bad_dir = tempfile::tempdir().unwrap();
    let bad = fake_7z(
        bad_dir.path(),
        "cat > /dev/null\necho 'ERROR: Wrong password : x' >&2\nexit 2",
    );
    let r = archive::list_archive_with(
        &bad,
        &td.path().join("w/a.7z"),
        Some(&Secret::new("nope".into())),
    );
    assert_eq!(r.unwrap_err(), OpError::WrongPassword);
}

#[test]
fn bad_archive_maps() {
    let td = tempfile::tempdir().unwrap();
    let seven = fake_7z(
        td.path(),
        "echo 'ERROR: /x : Can not open the file as archive' >&2\nexit 2",
    );
    write(&td.path().join("b.zip"), b"junk");
    let mut env = Env::default();
    env.seven_zip = seven;
    let o = run(
        &Op::Extract {
            archive: td.path().join("b.zip"),
            to: td.path().to_path_buf(),
            password: None,
        },
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Failed(OpError::BadArchive));
    let mut env = Env::default();
    env.seven_zip = td.path().join("does-not-exist");
    let o = run(
        &Op::Extract {
            archive: td.path().join("b.zip"),
            to: td.path().to_path_buf(),
            password: None,
        },
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Failed(OpError::Io(_))), "{o:?}");
}

#[test]
fn archive_listing_parses_and_caps() {
    let td = tempfile::tempdir().unwrap();
    let seven = fake_7z(
        td.path(),
        "cat > /dev/null\ncat <<'EOT'\nPath = dir\nSize = 0\nFolder = +\nEncrypted = -\n\nPath = dir/a b.txt\nSize = 1234\nFolder = -\nEncrypted = +\n\nEOT",
    );
    let l = archive::list_archive_with(&seven, Path::new("/x.7z"), None).unwrap();
    assert_eq!(l.len(), 2);
    assert!(l[0].dir && l[0].path == "dir" && !l[0].encrypted);
    assert!(!l[1].dir && l[1].size == 1234 && l[1].encrypted && l[1].path == "dir/a b.txt");

    let big = fake_7z(
        td.path(),
        "i=0\nwhile [ $i -lt 25000 ]; do printf 'Path = f%s\\nSize = 1\\nFolder = -\\nEncrypted = -\\n\\n' $i; i=$((i+1)); done",
    );
    let l = archive::list_archive_with(&big, Path::new("/x.7z"), None).unwrap();
    assert_eq!(l.len(), MAX_ARCHIVE_ENTRIES);
    assert_eq!(l[0].path, "f0");
}

#[test]
fn fat_names_refused_on_roms() {
    assert!(!valid_name_in(Path::new("/storage/roms/snes"), "a:b"));
    assert!(!valid_name_in(Path::new("/storage/roms"), "what?"));
    assert!(!valid_name_in(Path::new("/storage/roms/x"), "a|b"));
    assert!(valid_name_in(Path::new("/tmp"), "a:b"));
    assert!(valid_name_in(
        Path::new("/storage/roms/snes"),
        "Sonic (USA).zip"
    ));
    for bad in ["", ".", "..", "a/b", "nul\0byte"] {
        assert!(!valid_name(bad), "{bad:?}");
    }
    assert!(!valid_name(&"a".repeat(256)) && valid_name(&"a".repeat(255)));
    assert!(valid_name("normal name.txt") && valid_name(".hidden"));
    // The operations apply it before touching the disk.
    assert_eq!(
        run_sync(Op::Mkdir("/storage/roms/bad:name".into())),
        Outcome::Failed(OpError::NameInvalid)
    );
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("a"), b"x");
    assert_eq!(
        run_sync(Op::Rename {
            from: td.path().join("a"),
            name: "b/c".into()
        }),
        Outcome::Failed(OpError::NameInvalid)
    );
}

#[test]
fn mkdir_and_rename_work() {
    let td = tempfile::tempdir().unwrap();
    assert_eq!(
        run_sync(Op::Mkdir(td.path().join("new"))),
        Outcome::Done { items: 1 }
    );
    assert!(td.path().join("new").is_dir());
    assert!(matches!(
        run_sync(Op::Mkdir(td.path().join("new"))),
        Outcome::Failed(OpError::Io(_))
    ));
    write(&td.path().join("a.txt"), b"x");
    write(&td.path().join("b.txt"), b"y");
    assert_eq!(
        run_sync(Op::Rename {
            from: td.path().join("a.txt"),
            name: "b.txt".into()
        }),
        Outcome::Failed(OpError::NameInvalid)
    );
    assert_eq!(
        run_sync(Op::Rename {
            from: td.path().join("a.txt"),
            name: "c.txt".into()
        }),
        Outcome::Done { items: 1 }
    );
    assert!(td.path().join("c.txt").exists() && !td.path().join("a.txt").exists());
}

/// On a FAT or exFAT card "mario" and "Mario" are one file, and rename(2)
/// between them does nothing (checked on a console): the change goes through
/// a third name. Two links to one file look the same and are two names.
#[test]
fn a_rename_never_takes_a_second_link_for_the_same_name() {
    let td = tempfile::tempdir().unwrap();
    let (a, b) = (td.path().join("mario.nes"), td.path().join("Mario.nes"));
    write(&a, b"x");
    fs::hard_link(&a, &b).unwrap();
    assert!(only_case_changes(&a, &b));
    assert_eq!(
        run_sync(Op::Rename {
            from: a.clone(),
            name: "Mario.nes".into()
        }),
        Outcome::Failed(OpError::NameInvalid)
    );
    let mut left: Vec<_> = fs::read_dir(td.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["Mario.nes", "mario.nes"]);
    // Two files, or one unchanged name, are no case change.
    fs::remove_file(&b).unwrap();
    write(&b, b"y");
    assert!(!only_case_changes(&a, &b) && !only_case_changes(&a, &a));
}

#[test]
fn progress_has_speed_and_eta() {
    let t0 = Instant::now();
    let mut m = Meter::new();
    assert_eq!(m.record(t0, 0), 0);
    assert_eq!(m.record(t0 + Duration::from_secs(1), 1_000_000), 1_000_000);
    // Over the 2 s window the old samples fall out: the speed follows the
    // recent rate (3 MB in the last 2 s, not the first fast second).
    let s = m.record(t0 + Duration::from_secs(3), 4_000_000);
    assert_eq!(s, 1_500_000, "{s}");
    let s = m.record(t0 + Duration::from_secs(5), 4_000_000);
    assert_eq!(s, 0);
    assert_eq!(
        archr_player::files::ops::eta(10_000_000, 4_000_000, 2_000_000),
        Some(Duration::from_secs(3))
    );
    assert_eq!(
        archr_player::files::ops::eta(10_000_000, 4_000_000, 0),
        None
    );

    // A real job ends with the totals filled and the outcome published.
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("a.bin"), &vec![9u8; 1_000_000]);
    let dest = td.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let job = Job::start(Op::Copy {
        from: vec![td.path().join("a.bin")],
        to: dest,
    });
    let start = Instant::now();
    let out = loop {
        if let Some(o) = job.outcome() {
            break o;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "job did not end");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(out, Outcome::Done { items: 1 });
    let p = job.progress();
    assert_eq!(
        (p.bytes, p.total, p.items, p.total_items),
        (1_000_000, 1_000_000, 1, 1)
    );
    assert_eq!(p.current, "a.bin");
}

#[test]
fn job_cancel_before_work_reports_cancelled() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("a.bin"), &vec![9u8; 4_000_000]);
    let dest = td.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let ctl = Control::new();
    ctl.cancel();
    let o = run(
        &Op::Copy {
            from: vec![td.path().join("a.bin")],
            to: dest.clone(),
        },
        &Env::default(),
        &ctl,
    );
    assert_eq!(o, Outcome::Cancelled);
    assert!(tree(&dest).is_empty());
}

fn marker_7z(dir: &Path, listing: &str, extract_body: &str) -> PathBuf {
    fake_7z(
        dir,
        &format!(
            "if [ \"$1\" = l ]; then\ncat > /dev/null\ncat <<'EOT'\n{listing}\nEOT\nexit 0\nfi\ntouch {m}/extract-ran\nfor a in \"$@\"; do case \"$a\" in -o*) out=\"${{a#-o}}\";; esac; done\n{extract_body}\nexit 0",
            m = dir.display()
        ),
    )
}

#[test]
fn extract_survives_large_output() {
    let td = tempfile::tempdir().unwrap();
    let seven = fake_7z(
        td.path(),
        "[ \"$1\" = l ] && exit 0\nfor a in \"$@\"; do case \"$a\" in -o*) out=\"${a#-o}\";; esac; done\nhead -c 2000000 /dev/zero | tr '\\0' x\necho\nhead -c 200000 /dev/zero | tr '\\0' y >&2\nsleep 0.3\necho hi > \"$out/f.txt\"\nexit 0",
    );
    write(&td.path().join("w/a.7z"), b"x");
    let mut env = Env::default();
    env.seven_zip = seven;
    let o = run(
        &Op::Extract {
            archive: td.path().join("w/a.7z"),
            to: td.path().join("w"),
            password: None,
        },
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
    assert_eq!(fs::read(td.path().join("w/f.txt")).unwrap(), b"hi\n");
    // 7z is asked to stay quiet as well.
}

#[test]
fn extract_refuses_unsafe_entries_before_extracting() {
    for (what, listing) in [
        (
            "absolute",
            "Path = /etc/cron.d/x\nSize = 1\nFolder = -\nEncrypted = -\n",
        ),
        (
            "dotdot",
            "Path = a/../../x\nSize = 1\nFolder = -\nEncrypted = -\n",
        ),
        (
            "dotdot-win",
            "Path = a\\..\\x\nSize = 1\nFolder = -\nEncrypted = -\n",
        ),
        (
            "symlink-attr",
            "Path = ln\nSize = 3\nFolder = -\nAttributes = A lrwxrwxrwx\nEncrypted = -\n",
        ),
        (
            "symlink-field",
            "Path = ln\nSize = 3\nFolder = -\nSymbolic Link = /etc\nEncrypted = -\n",
        ),
        (
            "hardlink",
            "Path = hl\nSize = 3\nFolder = -\nHard Link = other\nEncrypted = -\n",
        ),
    ] {
        let td = tempfile::tempdir().unwrap();
        let seven = marker_7z(td.path(), listing, "echo hi > \"$out/f\"");
        write(&td.path().join("w/a.7z"), b"x");
        let mut env = Env::default();
        env.seven_zip = seven;
        let o = run(
            &Op::Extract {
                archive: td.path().join("w/a.7z"),
                to: td.path().join("w"),
                password: None,
            },
            &env,
            &Control::new(),
        );
        assert_eq!(o, Outcome::Failed(OpError::BadArchive), "{what}: {o:?}");
        assert!(!td.path().join("extract-ran").exists(), "{what}: 7z x ran");
        assert_eq!(names(&td.path().join("w"), true), ["a.7z"], "{what}");
    }
}

#[test]
fn extract_refuses_links_found_in_staging() {
    let td = tempfile::tempdir().unwrap();
    let safe = "Path = f\nSize = 1\nFolder = -\nEncrypted = -\n";
    for (what, body) in [
        ("link", "ln -s /etc \"$out/ln\""),
        ("nested", "mkdir \"$out/d\"; ln -s ../../x \"$out/d/ln\""),
        ("dangling", "ln -s nowhere \"$out/ln\""),
    ] {
        let seven = marker_7z(td.path(), safe, &format!("echo hi > \"$out/ok\"; {body}"));
        write(&td.path().join("w/a.7z"), b"x");
        let mut env = Env::default();
        env.seven_zip = seven;
        let o = run(
            &Op::Extract {
                archive: td.path().join("w/a.7z"),
                to: td.path().join("w"),
                password: None,
            },
            &env,
            &Control::new(),
        );
        assert_eq!(o, Outcome::Failed(OpError::BadArchive), "{what}: {o:?}");
        assert_eq!(names(&td.path().join("w"), true), ["a.7z"], "{what}");
    }
}

fn fake_dev(mount: &'static str) -> Env {
    let mut env = Env::default();
    env.dev = Arc::new(
        move |p: &Path, m: &fs::Metadata| {
            if p.ends_with(mount) {
                0xDEAD
            } else {
                m.dev()
            }
        },
    );
    env
}

#[test]
fn delete_and_move_refuse_mount_points() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("usb/game.bin"), b"keep");
    let env = fake_dev("usb");
    let o = run(
        &Op::Delete(vec![td.path().join("usb")]),
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Failed(OpError::Protected(_))), "{o:?}");
    let dest = td.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let o = run(
        &Op::Move {
            from: vec![td.path().join("usb")],
            to: dest.clone(),
        },
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Failed(OpError::Protected(_))), "{o:?}");
    assert_eq!(fs::read(td.path().join("usb/game.bin")).unwrap(), b"keep");
    assert!(tree(&dest).is_empty());
}

#[test]
fn delete_never_crosses_into_another_filesystem() {
    let td = tempfile::tempdir().unwrap();
    write(&td.path().join("t/a.txt"), b"a");
    write(&td.path().join("t/b/b.txt"), b"b");
    write(&td.path().join("t/usb/game.bin"), b"keep");
    let before = tree(td.path());
    let o = run(
        &Op::Delete(vec![td.path().join("t")]),
        &fake_dev("usb"),
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Failed(OpError::Io(_))), "{o:?}");
    assert_eq!(tree(td.path()), before, "nothing may be removed");
}

#[test]
fn extract_refuses_archives_too_big_to_check() {
    let entries = |n: usize| -> String {
        (0..n)
            .map(|i| format!("Path = f{i}\nSize = 1\nFolder = -\nEncrypted = -\n"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    for (n, refused) in [
        (MAX_ARCHIVE_ENTRIES + 1, true),
        (MAX_ARCHIVE_ENTRIES, false),
    ] {
        let td = tempfile::tempdir().unwrap();
        let seven = marker_7z(td.path(), &entries(n), "echo hi > \"$out/f\"");
        write(&td.path().join("w/a.7z"), b"x");
        let mut env = Env::default();
        env.seven_zip = seven;
        let o = run(
            &Op::Extract {
                archive: td.path().join("w/a.7z"),
                to: td.path().join("w"),
                password: None,
            },
            &env,
            &Control::new(),
        );
        if refused {
            match o {
                Outcome::Failed(OpError::Io(ref m)) => {
                    assert!(m.contains("too many entries"), "{m}")
                }
                ref o => panic!("expected refusal, got {o:?}"),
            }
            assert!(!td.path().join("extract-ran").exists(), "7z x ran");
            assert_eq!(names(&td.path().join("w"), true), ["a.7z"]);
        } else {
            assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
        }
    }
}

#[test]
fn extract_refuses_when_the_unpacked_size_does_not_fit() {
    let td = tempfile::tempdir().unwrap();
    let listing = "Path = a\nSize = 6000000\nFolder = -\nEncrypted = -\n\n\
                   Path = b\nSize = 5000000\nFolder = -\nEncrypted = -\n";
    let seven = marker_7z(td.path(), listing, "echo hi > \"$out/f\"");
    write(&td.path().join("w/a.7z"), b"x");
    let mut env = Env::default();
    env.seven_zip = seven;
    env.free = std::sync::Arc::new(|_| Ok(10_000_000));
    let o = run(
        &Op::Extract {
            archive: td.path().join("w/a.7z"),
            to: td.path().join("w"),
            password: None,
        },
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Failed(OpError::NoSpace), "{o:?}");
    assert!(!td.path().join("extract-ran").exists(), "7z x ran");
    assert_eq!(names(&td.path().join("w"), true), ["a.7z"]);
    // With room for the sum plus the margin it goes ahead.
    env.free = std::sync::Arc::new(|_| Ok(u64::MAX / 2));
    let o = run(
        &Op::Extract {
            archive: td.path().join("w/a.7z"),
            to: td.path().join("w"),
            password: None,
        },
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Done { .. }), "{o:?}");
}

/// p7zip 16.02 (the console's 7z) prints its password prompt on stdout with
/// no newline after it, so the first entry rides on the prompt's line:
/// "Enter password (will not be echoed):Path = in.txt". A header-encrypted
/// archive listed with the right password lost that entry (a one-file
/// archive showed an empty folder).
#[test]
fn p7zip_prompt_does_not_eat_the_first_entry() {
    let td = tempfile::tempdir().unwrap();
    let seven = fake_7z(
        td.path(),
        "pw=$(cat)\nif [ \"$pw\" != as ]; then printf '\\nEnter password (will not be echoed):\\nERROR: x.7z : Can not open encrypted archive. Wrong password?\\n\\nERRORS:\\nHeaders Error\\n\\n'; exit 2; fi\nprintf '\\nEnter password (will not be echoed):Path = in.txt\\nSize = 3\\nAttributes = A_ -rw-r--r--\\nEncrypted = +\\n\\nPath = d/b.txt\\nSize = 4\\nEncrypted = +\\n\\n'",
    );
    let l = archive::list_archive_with(&seven, Path::new("/x.7z"), Some(&Secret::new("as".into())))
        .unwrap();
    assert_eq!(
        l.iter()
            .map(|e| (e.path.as_str(), e.size))
            .collect::<Vec<_>>(),
        [("in.txt", 3), ("d/b.txt", 4)]
    );
    assert!(l[0].encrypted);
    let wrong =
        archive::list_archive_with(&seven, Path::new("/x.7z"), Some(&Secret::new("no".into())));
    assert!(matches!(wrong, Err(OpError::WrongPassword)), "{wrong:?}");
}

/// A real 7-Zip for the password tests: `ARCHR_TEST_7Z`, else the system's.
/// None skips (with a note).
fn real_7z() -> Option<PathBuf> {
    let found = std::env::var_os("ARCHR_TEST_7Z")
        .map(PathBuf::from)
        .into_iter()
        .chain(["/usr/bin/7z", "/usr/bin/7za", "/usr/bin/7zz"].map(PathBuf::from))
        .find(|p| p.is_file());
    if found.is_none() {
        eprintln!("no 7-Zip found: real 7z tests skipped");
    }
    found
}

/// `7z a -p<pw> [-mhe=on]` of one file `in.txt` ("hi").
fn real_archive(seven: &Path, dir: &Path, name: &str, pw: &str, mhe: bool) -> PathBuf {
    write(&dir.join("src/in.txt"), b"hi\n");
    let out = dir.join(name);
    let mut cmd = std::process::Command::new(seven);
    cmd.arg("a").arg(format!("-p{pw}"));
    if mhe {
        cmd.arg("-mhe=on");
    }
    let st = cmd
        .arg(&out)
        .arg(dir.join("src/in.txt"))
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(st.success());
    out
}

#[test]
fn real_7z_password_listing() {
    let Some(seven) = real_7z() else { return };
    for mhe in [true, false] {
        let td = tempfile::tempdir().unwrap();
        let a = real_archive(&seven, td.path(), "senha.7z", "as", mhe);
        let right = archive::list_archive_with(&seven, &a, Some(&Secret::new("as".into())));
        let right = right.unwrap_or_else(|e| panic!("mhe={mhe}: right password: {e:?}"));
        assert_eq!(
            right.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
            ["in.txt"],
            "mhe={mhe}"
        );
        if mhe {
            // Names hidden: nothing is listed without the password, and a
            // wrong one is told as such.
            let none = archive::list_archive_with(&seven, &a, None);
            assert!(matches!(none, Err(OpError::WrongPassword)), "{none:?}");
            let wrong = archive::list_archive_with(&seven, &a, Some(&Secret::new("errada".into())));
            assert!(matches!(wrong, Err(OpError::WrongPassword)), "{wrong:?}");
        }
    }
}
