//! Arquivos paste (Task 4): conflict questions, durable copy, move across
//! file systems, and the preflight that refuses before anything is written.
//! Every test works in its own temporary directories.

use archr_player::files::mounts::Fs;
use archr_player::files::ops::{run, Choice, Control, Env, Op, OpError, Outcome, Policy};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn write(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

/// Every path below `dir`, relative, sorted (hidden ones too).
fn tree(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            out.push(e.path().strip_prefix(base).unwrap().display().to_string());
            if e.file_type().unwrap().is_dir() {
                walk(base, &e.path(), out);
            }
        }
    }
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn no_temp(dir: &Path) -> bool {
    tree(dir).iter().all(|p| {
        Path::new(p)
            .file_name()
            .is_none_or(|n| !n.as_bytes().starts_with(b".arq_"))
    })
}

/// A real, canonical temp dir (the engine resolves paths).
fn root() -> (tempfile::TempDir, PathBuf) {
    let td = tempfile::tempdir().unwrap();
    let p = fs::canonicalize(td.path()).unwrap();
    (td, p)
}

fn env_for(roots: &[&Path]) -> Env {
    let mut env = Env::default();
    env.trusted_roots = roots.iter().map(|r| r.to_path_buf()).collect();
    env.free = Arc::new(|_| Ok(u64::MAX / 2));
    env
}

/// `b` plays a second file system: another device number.
fn two_devices(a: &Path, b: &Path) -> Env {
    let mut env = env_for(&[a, b]);
    let other = b.to_path_buf();
    env.dev = Arc::new(move |p: &Path, m: &fs::Metadata| {
        if p.starts_with(&other) {
            0xBEEF
        } else {
            m.dev()
        }
    });
    env
}

fn vfat_at(env: &mut Env, at: &Path) {
    let at = at.to_path_buf();
    env.caps_of = Arc::new(move |p: &Path| {
        if p.starts_with(&at) {
            Fs::Vfat.caps()
        } else {
            Fs::Ext4.caps()
        }
    });
}

fn paste(from: Vec<PathBuf>, to: &Path, cut: bool, policy: Policy) -> Op {
    Op::Paste {
        from,
        to: to.to_path_buf(),
        cut,
        policy,
    }
}

/// Runs `op` on a thread and answers each question with `answers`, in order.
/// Returns the outcome and the names asked about.
fn run_answering(op: Op, env: Env, answers: Vec<(Choice, bool)>) -> (Outcome, Vec<OsString>) {
    let ctl = Control::new();
    let c = ctl.clone();
    let t = std::thread::spawn(move || run(&op, &env, &c));
    let mut asked = Vec::new();
    let mut answers = answers.into_iter();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !t.is_finished() {
        assert!(Instant::now() < deadline, "the job never ended");
        if let Some(q) = ctl.question() {
            asked.push(q.name.clone());
            let (choice, all) = answers.next().expect("asked more than expected");
            ctl.answer(choice, all);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    (t.join().unwrap(), asked)
}

#[test]
fn paste_same_fs_cut_renames() {
    let (_t, r) = root();
    write(&r.join("a/rom.gba"), b"rom");
    fs::create_dir(r.join("dest")).unwrap();
    let ino = fs::metadata(r.join("a/rom.gba")).unwrap().ino();
    let mut env = env_for(&[&r]);
    // No byte is copied: a block would mean a copy.
    let blocks = Arc::new(AtomicUsize::new(0));
    let b = blocks.clone();
    env.on_block = Some(Arc::new(move || {
        b.fetch_add(1, Ordering::SeqCst);
    }));
    let o = run(
        &paste(
            vec![r.join("a/rom.gba")],
            &r.join("dest"),
            true,
            Policy::Ask,
        ),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert!(!r.join("a/rom.gba").exists());
    assert_eq!(fs::metadata(r.join("dest/rom.gba")).unwrap().ino(), ino);
    assert_eq!(blocks.load(Ordering::SeqCst), 0);
}

#[test]
fn paste_cross_fs_cut_copies_then_deletes() {
    let (_ta, a) = root();
    let (_tb, b) = root();
    write(&a.join("m/x.bin"), &vec![9u8; 700_000]);
    write(&a.join("m/sub/y.txt"), b"why");
    write(&a.join("one.txt"), b"one");
    let env = two_devices(&a, &b);
    let ctl = Control::new();
    let o = run(
        &paste(vec![a.join("m"), a.join("one.txt")], &b, true, Policy::Ask),
        &env,
        &ctl,
    );
    assert_eq!(o, Outcome::Done { items: 2 });
    assert!(!a.join("m").exists() && !a.join("one.txt").exists());
    assert_eq!(fs::read(b.join("m/x.bin")).unwrap(), vec![9u8; 700_000]);
    assert_eq!(fs::read(b.join("m/sub/y.txt")).unwrap(), b"why");
    assert_eq!(fs::read(b.join("one.txt")).unwrap(), b"one");
    assert!(no_temp(&b));
    assert_eq!(ctl.progress().items, 2);
}

#[test]
fn conflict_asks_and_replace_keeps_atomicity() {
    let (_t, r) = root();
    write(&r.join("src/save.srm"), b"new bytes");
    write(&r.join("dest/save.srm"), b"old");
    let env = env_for(&[&r]);
    let (o, asked) = run_answering(
        paste(
            vec![r.join("src/save.srm")],
            &r.join("dest"),
            false,
            Policy::Ask,
        ),
        env,
        vec![(Choice::Replace, false)],
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(asked, [OsString::from("save.srm")]);
    assert_eq!(fs::read(r.join("dest/save.srm")).unwrap(), b"new bytes");
    assert_eq!(fs::read(r.join("src/save.srm")).unwrap(), b"new bytes");
    assert_eq!(tree(&r.join("dest")), ["save.srm"]);
}

#[test]
fn question_describes_both_sides() {
    let (_t, r) = root();
    write(&r.join("src/a.txt"), b"12345");
    write(&r.join("src/b.txt"), b"1");
    write(&r.join("dest/a.txt"), b"12");
    write(&r.join("dest/b.txt"), b"1");
    let ctl = Control::new();
    let c = ctl.clone();
    let env = env_for(&[&r]);
    let op = paste(
        vec![r.join("src/a.txt"), r.join("src/b.txt")],
        &r.join("dest"),
        false,
        Policy::Ask,
    );
    let t = std::thread::spawn(move || run(&op, &env, &c));
    let q = loop {
        if let Some(q) = ctl.question() {
            break q;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    assert_eq!(q.name, OsString::from("a.txt"));
    assert_eq!(q.dest, r.join("dest/a.txt"));
    assert_eq!((q.incoming.size, q.incoming.dir), (5, false));
    assert_eq!((q.existing.size, q.existing.dir), (2, false));
    assert!(q.incoming.modified.is_some() && q.existing.modified.is_some());
    assert_eq!(q.remaining, 1);
    // A cancel wakes the waiting job.
    ctl.cancel();
    assert_eq!(t.join().unwrap(), Outcome::Cancelled);
    assert_eq!(fs::read(r.join("dest/a.txt")).unwrap(), b"12");
    assert!(no_temp(&r.join("dest")));
}

#[test]
fn keep_both_names_with_number() {
    let (_t, r) = root();
    let name = "Golden Sun (USA).gba";
    write(&r.join("src").join(name), b"new");
    write(&r.join("dest").join(name), b"old");
    write(&r.join("dest/Golden Sun (USA) (1).gba"), b"older");
    let (o, asked) = run_answering(
        paste(
            vec![r.join("src").join(name)],
            &r.join("dest"),
            false,
            Policy::Ask,
        ),
        env_for(&[&r]),
        vec![(Choice::KeepBoth, false)],
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(asked.len(), 1);
    assert_eq!(fs::read(r.join("dest").join(name)).unwrap(), b"old");
    assert_eq!(
        fs::read(r.join("dest/Golden Sun (USA) (2).gba")).unwrap(),
        b"new"
    );
}

#[test]
fn skip_all_applies_to_rest() {
    let (_t, r) = root();
    let mut from = Vec::new();
    for n in ["a.txt", "b.txt", "c.txt"] {
        write(&r.join("src").join(n), b"new");
        write(&r.join("dest").join(n), b"old");
        from.push(r.join("src").join(n));
    }
    write(&r.join("src/d.txt"), b"fresh");
    from.push(r.join("src/d.txt"));
    let ctl = Control::new();
    let c = ctl.clone();
    let env = env_for(&[&r]);
    let op = paste(from, &r.join("dest"), false, Policy::Ask);
    let t = std::thread::spawn(move || run(&op, &env, &c));
    let mut asked = 0;
    while !t.is_finished() {
        if ctl.question().is_some() {
            asked += 1;
            ctl.answer(Choice::Skip, true);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(t.join().unwrap(), Outcome::Done { items: 1 });
    assert_eq!(asked, 1);
    assert_eq!(ctl.progress().skipped, 3);
    for n in ["a.txt", "b.txt", "c.txt"] {
        assert_eq!(fs::read(r.join("dest").join(n)).unwrap(), b"old");
    }
    assert_eq!(fs::read(r.join("dest/d.txt")).unwrap(), b"fresh");
    // A policy given up front asks nothing.
    let ctl = Control::new();
    let o = run(
        &paste(
            vec![r.join("src/a.txt")],
            &r.join("dest"),
            false,
            Policy::Always(Choice::Replace),
        ),
        &env_for(&[&r]),
        &ctl,
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(fs::read(r.join("dest/a.txt")).unwrap(), b"new");
}

#[test]
fn folder_conflict_merges() {
    let (_t, r) = root();
    write(&r.join("src/Saves/keep.srm"), b"new keep");
    write(&r.join("src/Saves/only-new.srm"), b"only new");
    write(&r.join("src/Saves/deep/n.txt"), b"deep new");
    write(&r.join("dest/Saves/keep.srm"), b"old keep");
    write(&r.join("dest/Saves/only-old.srm"), b"only old");
    let (o, asked) = run_answering(
        paste(
            vec![r.join("src/Saves")],
            &r.join("dest"),
            false,
            Policy::Ask,
        ),
        env_for(&[&r]),
        vec![(Choice::Replace, false), (Choice::Replace, false)],
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(asked, [OsString::from("Saves"), OsString::from("keep.srm")]);
    assert_eq!(
        tree(&r.join("dest")),
        [
            "Saves",
            "Saves/deep",
            "Saves/deep/n.txt",
            "Saves/keep.srm",
            "Saves/only-new.srm",
            "Saves/only-old.srm"
        ]
    );
    assert_eq!(
        fs::read(r.join("dest/Saves/keep.srm")).unwrap(),
        b"new keep"
    );
    assert_eq!(
        fs::read(r.join("dest/Saves/only-old.srm")).unwrap(),
        b"only old"
    );

    // A cut merge across file systems: what was skipped stays in the source.
    let (_tb, b) = root();
    write(&r.join("cut/Saves/a.srm"), b"A new");
    write(&r.join("cut/Saves/b.srm"), b"B new");
    write(&b.join("Saves/a.srm"), b"A old");
    let (o, _) = run_answering(
        paste(vec![r.join("cut/Saves")], &b, true, Policy::Ask),
        two_devices(&r, &b),
        vec![(Choice::Replace, false), (Choice::Skip, false)],
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(fs::read(b.join("Saves/a.srm")).unwrap(), b"A old");
    assert_eq!(fs::read(b.join("Saves/b.srm")).unwrap(), b"B new");
    assert_eq!(tree(&r.join("cut")), ["Saves", "Saves/a.srm"]);
}

#[test]
fn too_big_for_vfat_refused_before_writing() {
    let (_ta, a) = root();
    let (_tb, b) = root();
    let big = a.join("big.iso");
    fs::File::create(&big)
        .unwrap()
        .set_len(4 * 1024 * 1024 * 1024)
        .unwrap();
    write(&a.join("small.txt"), b"s");
    let mut env = two_devices(&a, &b);
    vfat_at(&mut env, &b);
    let o = run(
        &paste(vec![a.join("small.txt"), big], &b, false, Policy::Ask),
        &env,
        &Control::new(),
    );
    assert_eq!(
        o,
        Outcome::Failed(OpError::TooBigForFs {
            name: "big.iso".into()
        })
    );
    assert!(tree(&b).is_empty(), "{:?}", tree(&b));
}

#[test]
fn no_space_refused_before_writing() {
    let (_t, r) = root();
    write(&r.join("a.bin"), &vec![1u8; 1_000_000]);
    fs::create_dir(r.join("dest")).unwrap();
    let mut env = env_for(&[&r]);
    env.free = Arc::new(|_| Ok(10 * 1024 * 1024));
    let o = run(
        &paste(vec![r.join("a.bin")], &r.join("dest"), false, Policy::Ask),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Failed(OpError::NoSpace));
    assert!(tree(&r.join("dest")).is_empty());
}

#[test]
fn cancel_mid_file_removes_temp() {
    let (_t, r) = root();
    write(&r.join("first.bin"), &vec![1u8; 300_000]);
    write(&r.join("big.bin"), &vec![5u8; 3_000_000]);
    fs::create_dir(r.join("dest")).unwrap();
    let mut env = env_for(&[&r]);
    let ctl = Control::new();
    let (c, n) = (ctl.clone(), Arc::new(AtomicUsize::new(0)));
    // first.bin is two blocks; the cancel lands inside big.bin.
    env.on_block = Some(Arc::new(move || {
        if n.fetch_add(1, Ordering::SeqCst) == 4 {
            c.cancel();
        }
    }));
    let o = run(
        &paste(
            vec![r.join("first.bin"), r.join("big.bin")],
            &r.join("dest"),
            false,
            Policy::Ask,
        ),
        &env,
        &ctl,
    );
    assert_eq!(o, Outcome::Cancelled);
    assert_eq!(tree(&r.join("dest")), ["first.bin"]);
    assert_eq!(ctl.progress().items, 1);
    assert_eq!(fs::read(r.join("big.bin")).unwrap().len(), 3_000_000);
}

#[test]
fn source_vanishes_mid_copy_fails_clean() {
    let (_ta, a) = root();
    let (_tb, b) = root();
    write(&a.join("card/1.bin"), &vec![1u8; 600_000]);
    write(&a.join("card/2.bin"), &vec![2u8; 600_000]);
    write(&a.join("card/3.bin"), &vec![3u8; 600_000]);
    let mut env = two_devices(&a, &b);
    let gone = a.join("card");
    let once = Arc::new(AtomicBool::new(false));
    env.on_block = Some(Arc::new(move || {
        if !once.swap(true, Ordering::SeqCst) {
            fs::remove_dir_all(&gone).unwrap();
        }
    }));
    let o = run(
        &paste(vec![a.join("card")], &b, true, Policy::Ask),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Failed(OpError::Removed));
    assert!(tree(&b).is_empty(), "{:?}", tree(&b));
}

#[test]
fn progress_reports_file_and_total() {
    let (_t, r) = root();
    write(&r.join("a.bin"), &vec![1u8; 400_000]);
    write(&r.join("b.bin"), &vec![2u8; 900_000]);
    fs::create_dir(r.join("dest")).unwrap();
    let mut env = env_for(&[&r]);
    let ctl = Control::new();
    let c = ctl.clone();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let s = seen.clone();
    env.on_block = Some(Arc::new(move || {
        // Slow enough for the 90 ms progress to be published mid-file.
        std::thread::sleep(Duration::from_millis(25));
        let p = c.progress();
        s.lock()
            .unwrap()
            .push((p.file_bytes, p.file_total, p.total));
    }));
    let o = run(
        &paste(
            vec![r.join("a.bin"), r.join("b.bin")],
            &r.join("dest"),
            false,
            Policy::Ask,
        ),
        &env,
        &ctl,
    );
    assert_eq!(o, Outcome::Done { items: 2 });
    let p = ctl.progress();
    assert_eq!(p.total, 1_300_000);
    assert_eq!(p.bytes, 1_300_000);
    assert_eq!((p.file_bytes, p.file_total), (900_000, 900_000));
    assert_eq!((p.items, p.total_items), (2, 2));
    let seen = seen.lock().unwrap();
    assert!(
        seen.iter()
            .any(|&(fb, ft, t)| ft == 900_000 && fb > 0 && fb < ft && t == 1_300_000),
        "{seen:?}"
    );
    assert!(seen.iter().all(|&(fb, ft, _)| fb <= ft));
}

#[test]
fn invalid_utf8_name_copies_byte_exact() {
    let (_t, r) = root();
    let name = OsStr::from_bytes(b"caf\xe9.txt");
    write(&r.join("src").join(name), b"latin1");
    fs::create_dir(r.join("dest")).unwrap();
    write(&r.join("dest2").join(name), b"there");
    let o = run(
        &paste(
            vec![r.join("src").join(name)],
            &r.join("dest"),
            false,
            Policy::Ask,
        ),
        &env_for(&[&r]),
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(fs::read(r.join("dest").join(name)).unwrap(), b"latin1");
    // Keep both numbers the stem and keeps the bytes.
    let o = run(
        &paste(
            vec![r.join("src").join(name)],
            &r.join("dest2"),
            false,
            Policy::Always(Choice::KeepBoth),
        ),
        &env_for(&[&r]),
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    let numbered = OsStr::from_bytes(b"caf\xe9 (1).txt");
    assert_eq!(fs::read(r.join("dest2").join(numbered)).unwrap(), b"latin1");
}

#[test]
fn fat_illegal_name_refused_before_writing() {
    let (_ta, a) = root();
    let (_tb, b) = root();
    write(&a.join("ok.txt"), b"fine");
    write(&a.join("a?.txt"), b"bad");
    let mut env = env_for(&[&a, &b]);
    vfat_at(&mut env, &b);
    let o = run(
        &paste(
            vec![a.join("ok.txt"), a.join("a?.txt")],
            &b,
            false,
            Policy::Ask,
        ),
        &env,
        &Control::new(),
    );
    assert_eq!(
        o,
        Outcome::Failed(OpError::NameInvalidFor {
            name: "a?.txt".into()
        })
    );
    assert!(tree(&b).is_empty(), "{:?}", tree(&b));
    // A bad name deep inside a folder is refused as well.
    write(&a.join("d/sub/x:y.txt"), b"bad");
    let o = run(
        &paste(vec![a.join("d")], &b, false, Policy::Ask),
        &env,
        &Control::new(),
    );
    assert_eq!(
        o,
        Outcome::Failed(OpError::NameInvalidFor {
            name: "x:y.txt".into()
        })
    );
    assert!(tree(&b).is_empty());
}

#[test]
fn paste_into_itself_refused_and_copy_beside_itself_keeps_both() {
    let (_t, r) = root();
    write(&r.join("d/sub/f"), b"x");
    let o = run(
        &paste(vec![r.join("d")], &r.join("d/sub"), false, Policy::Ask),
        &env_for(&[&r]),
        &Control::new(),
    );
    assert_eq!(o, Outcome::Failed(OpError::IntoItself));
    // A copy into its own folder asks nothing: it gets a number.
    let o = run(
        &paste(
            vec![r.join("d/sub/f")],
            &r.join("d/sub"),
            false,
            Policy::Ask,
        ),
        &env_for(&[&r]),
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(tree(&r.join("d/sub")), ["f", "f (1)"]);
    // A cut into its own folder changes nothing.
    let o = run(
        &paste(vec![r.join("d/sub/f")], &r.join("d/sub"), true, Policy::Ask),
        &env_for(&[&r]),
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(tree(&r.join("d/sub")), ["f", "f (1)"]);
}

/// Speed against S16's copy on a real disk (not run by default):
/// `ARQ_BENCH_DIR=/some/disk/dir cargo test --test arquivos_paste -- --ignored --nocapture`
#[test]
#[ignore]
fn paste_speed_vs_copy() {
    let Some(base) = std::env::var_os("ARQ_BENCH_DIR") else {
        return;
    };
    let td = tempfile::tempdir_in(base).unwrap();
    let r = fs::canonicalize(td.path()).unwrap();
    let data: Vec<u8> = (0..256 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
    write(&r.join("src/big.bin"), &data);
    drop(data);
    let env = env_for(&[&r]);
    for round in 0..4 {
        for (label, op) in [
            (
                "copy",
                Op::Copy {
                    from: vec![r.join("src/big.bin")],
                    to: r.join(format!("c{round}")),
                },
            ),
            (
                "paste",
                paste(
                    vec![r.join("src/big.bin")],
                    &r.join(format!("p{round}")),
                    false,
                    Policy::Ask,
                ),
            ),
        ] {
            let to = match &op {
                Op::Copy { to, .. } | Op::Paste { to, .. } => to.clone(),
                _ => unreachable!(),
            };
            fs::create_dir(&to).unwrap();
            let t = Instant::now();
            assert!(matches!(
                run(&op, &env, &Control::new()),
                Outcome::Done { .. }
            ));
            // S16's copy leaves the data in the page cache: count its flush too.
            fs::File::open(to.join("big.bin"))
                .unwrap()
                .sync_all()
                .unwrap();
            eprintln!("{label} round {round}: {:?}", t.elapsed());
        }
    }
}

#[test]
fn dest_device_changes_mid_job_fails_removed() {
    let (_t, r) = root();
    write(&r.join("src/a.bin"), &vec![1u8; 600_000]);
    write(&r.join("src/b.bin"), &vec![2u8; 600_000]);
    let dest = r.join("dest");
    fs::create_dir(&dest).unwrap();
    let mut env = env_for(&[&r]);
    // The card is pulled and the mount point now shows the root fs.
    let pulled = Arc::new(AtomicBool::new(false));
    let (p, d) = (pulled.clone(), dest.clone());
    env.dev = Arc::new(move |path: &Path, m: &fs::Metadata| {
        if p.load(Ordering::SeqCst) && path == d {
            0xDEAD
        } else {
            m.dev()
        }
    });
    env.on_block = Some(Arc::new(move || pulled.store(true, Ordering::SeqCst)));
    let o = run(
        &paste(
            vec![r.join("src/a.bin"), r.join("src/b.bin")],
            &dest,
            false,
            Policy::Ask,
        ),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Failed(OpError::Removed));
    assert!(tree(&dest).is_empty(), "{:?}", tree(&dest));
    assert_eq!(tree(&r.join("src")), ["a.bin", "b.bin"]);
}

#[test]
fn dest_folder_vanishes_mid_copy_fails_removed() {
    let (_ta, a) = root();
    let (_tb, b) = root();
    write(&a.join("1.bin"), &vec![1u8; 600_000]);
    write(&a.join("2.bin"), &vec![2u8; 600_000]);
    let dest = b.join("usb");
    fs::create_dir(&dest).unwrap();
    let mut env = two_devices(&a, &b);
    let gone = dest.clone();
    let once = Arc::new(AtomicBool::new(false));
    env.on_block = Some(Arc::new(move || {
        if !once.swap(true, Ordering::SeqCst) {
            fs::remove_dir_all(&gone).unwrap();
        }
    }));
    let o = run(
        &paste(
            vec![a.join("1.bin"), a.join("2.bin")],
            &dest,
            true,
            Policy::Ask,
        ),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Failed(OpError::Removed));
    // Nothing was deleted from the source.
    assert_eq!(tree(&a), ["1.bin", "2.bin"]);
    assert!(tree(&b).is_empty(), "{:?}", tree(&b));
}

#[test]
fn cut_same_fs_refuses_bad_name_before_moving() {
    let (_t, r) = root();
    write(&r.join("src/a?.gba"), b"rom");
    write(&r.join("src/ok.gba"), b"rom");
    fs::create_dir(r.join("dest")).unwrap();
    let mut env = env_for(&[&r]);
    vfat_at(&mut env, &r);
    let o = run(
        &paste(
            vec![r.join("src/ok.gba"), r.join("src/a?.gba")],
            &r.join("dest"),
            true,
            Policy::Ask,
        ),
        &env,
        &Control::new(),
    );
    assert_eq!(
        o,
        Outcome::Failed(OpError::NameInvalidFor {
            name: "a?.gba".into()
        })
    );
    assert_eq!(tree(&r.join("src")), ["a?.gba", "ok.gba"]);
    assert!(tree(&r.join("dest")).is_empty());
}

/// Many small files (5000 × 4 KiB in nested folders): Arquivos' paste
/// against S16's copy plus one `syncfs` (what S16 leaves unflushed), on
/// one file system (not run by default; the worktree's target by default,
/// `ARQ_BENCH_DIR` for another disk):
/// `cargo test --test arquivos_paste -- --ignored --nocapture small_files`
#[test]
#[ignore]
fn paste_small_files_speed_vs_copy() {
    use std::os::fd::AsRawFd;
    let base = std::env::var_os("ARQ_BENCH_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")));
    let td = tempfile::tempdir_in(base).unwrap();
    let r = fs::canonicalize(td.path()).unwrap();
    let block: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    for i in 0..5000u32 {
        let p = r.join(format!("src/tree/d{}/e{}/f{i}.bin", i % 10, (i / 10) % 10));
        write(&p, &block);
    }
    let syncfs = |p: &Path| {
        let d = fs::File::open(p).unwrap();
        // SAFETY: a valid open descriptor.
        assert_eq!(unsafe { libc::syncfs(d.as_raw_fd()) }, 0);
    };
    syncfs(&r);
    let env = env_for(&[&r]);
    let (mut copy_total, mut paste_total) = (Duration::ZERO, Duration::ZERO);
    for round in 0..4 {
        for label in ["copy", "paste"] {
            let to = r.join(format!("{label}{round}"));
            fs::create_dir(&to).unwrap();
            let from = vec![r.join("src/tree")];
            let op = match label {
                "copy" => Op::Copy {
                    from,
                    to: to.clone(),
                },
                _ => paste(from, &to, false, Policy::Ask),
            };
            syncfs(&r);
            let t = Instant::now();
            assert!(matches!(
                run(&op, &env, &Control::new()),
                Outcome::Done { .. }
            ));
            if label == "copy" {
                // S16's copy leaves its data in the page cache.
                syncfs(&to);
            }
            let took = t.elapsed();
            eprintln!("{label} round {round}: {took:?}");
            if round > 0 {
                match label {
                    "copy" => copy_total += took,
                    _ => paste_total += took,
                }
            }
        }
    }
    eprintln!(
        "mean of rounds 1-3: copy+syncfs {:?}, paste {:?}",
        copy_total / 3,
        paste_total / 3
    );
}

/// What the `syncfs` hook saw: each folder it was called on, and whether
/// `watch` (a cut source) was still there at that moment.
type Synced = Arc<std::sync::Mutex<Vec<(PathBuf, bool)>>>;

fn watch_syncfs(env: &mut Env, watch: &Path) -> Synced {
    let seen: Synced = Arc::default();
    let (s, w) = (Arc::clone(&seen), watch.to_path_buf());
    env.syncfs = Arc::new(move |p: &Path| {
        s.lock().unwrap().push((p.to_path_buf(), w.exists()));
        Ok(())
    });
    seen
}

#[test]
fn cut_across_devices_flushes_the_destination_before_deleting() {
    let (_t, r) = root();
    let (a, b) = (r.join("a"), r.join("b"));
    write(&a.join("pasta/sub/deep/f.bin"), b"deep");
    write(&a.join("pasta/g.bin"), b"top");
    fs::create_dir_all(&b).unwrap();
    let mut env = two_devices(&a, &b);
    let seen = watch_syncfs(&mut env, &a.join("pasta"));
    let o = run(
        &paste(vec![a.join("pasta")], &b, true, Policy::Ask),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert!(!a.join("pasta").exists());
    assert_eq!(fs::read(b.join("pasta/sub/deep/f.bin")).unwrap(), b"deep");
    let seen = seen.lock().unwrap().clone();
    // The destination's file system flushed while the source was still
    // there (vfat writes nested folders' entries only on a full flush).
    assert!(
        seen.iter().any(|(p, there)| p.starts_with(&b) && *there),
        "{seen:?}"
    );
}

#[test]
fn cut_keeps_its_source_when_the_flush_fails() {
    let (_t, r) = root();
    let (a, b) = (r.join("a"), r.join("b"));
    write(&a.join("pasta/sub/f.bin"), b"data");
    fs::create_dir_all(&b).unwrap();
    let mut env = two_devices(&a, &b);
    env.syncfs = Arc::new(|_: &Path| Err(std::io::Error::from_raw_os_error(libc::EIO)));
    let o = run(
        &paste(vec![a.join("pasta")], &b, true, Policy::Ask),
        &env,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Failed(_)), "{o:?}");
    assert_eq!(fs::read(a.join("pasta/sub/f.bin")).unwrap(), b"data");
}

#[test]
fn copy_paste_flushes_once_at_the_end() {
    let (_t, r) = root();
    for i in 0..20 {
        write(&r.join(format!("src/d{}/f{i}", i % 4)), b"x");
    }
    write(&r.join("one.txt"), b"y");
    fs::create_dir_all(r.join("dst")).unwrap();
    let mut env = env_for(&[&r]);
    let seen = watch_syncfs(&mut env, &r.join("src"));
    let o = run(
        &paste(
            vec![r.join("src"), r.join("one.txt")],
            &r.join("dst"),
            false,
            Policy::Ask,
        ),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 2 });
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(seen[0].0.starts_with(r.join("dst")), "{seen:?}");
    assert_eq!(tree(&r.join("dst/src")).len(), 24);
}

#[test]
fn copy_leaves_out_a_trash_and_a_mount_inside() {
    let (_t, r) = root();
    write(&r.join("usb/jogo.gba"), b"rom");
    write(&r.join("usb/.Trash-0/files/velho.gba"), b"old");
    write(&r.join("usb/mnt/outro.bin"), b"other fs");
    write(&r.join("usb/sub/a.txt"), b"a");
    fs::create_dir_all(r.join("dst")).unwrap();
    let mut env = env_for(&[&r]);
    env.dev = Arc::new(|p: &Path, m: &fs::Metadata| {
        if p.ends_with("usb/mnt") {
            0xBEEF
        } else {
            m.dev()
        }
    });
    let o = run(
        &paste(vec![r.join("usb")], &r.join("dst"), false, Policy::Ask),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert_eq!(tree(&r.join("dst/usb")), ["jogo.gba", "sub", "sub/a.txt"]);
}

/// A paste's temps left by a crash or a pulled card (`.arq_<pid>_<n>` of a
/// process that is gone, older than 10 minutes) go when Arquivos lists
/// their folder; a parked move (`.arq_m…`), a live process's temp and a
/// fresh one stay.
#[test]
fn stale_paste_temps_are_swept_when_the_folder_is_listed() {
    use archr_player::arquivos::PanesScreen;
    use archr_player::files::places::{State, STATE};
    use archr_player::nav::Screen;
    let dir = tempfile::tempdir().unwrap();
    let mut cx = archr_player::app::Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    let snes = cx.at("/storage/roms/snes");
    write(&snes.join("jogo.sfc"), b"rom");
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let dead = child.id();
    child.wait().unwrap();
    let me = std::process::id();
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    let aged = |p: &Path| {
        fs::File::open(p).unwrap().set_modified(old).unwrap();
    };
    for (name, is_dir, is_old) in [
        (format!(".arq_{dead}_0"), false, true),
        (format!(".arq_{dead}_1"), true, true),
        (format!(".arq_{dead}_2"), false, false),
        (format!(".arq_{me}_3"), false, true),
        (format!(".arq_m{dead}_4"), false, true),
        (".arq_x".to_string(), false, true),
    ] {
        let p = snes.join(&name);
        if is_dir {
            write(&p.join("dentro.bin"), b"part");
        } else {
            write(&p, b"part");
        }
        if is_old {
            aged(&p);
        }
    }
    let state = State {
        left: PathBuf::from("/storage/roms/snes"),
        right: PathBuf::from("/storage/roms"),
        ..State::default()
    };
    state.save(&cx.at(STATE)).unwrap();
    let mut s = PanesScreen::open(&mut cx, false);
    let end = Instant::now() + Duration::from_secs(10);
    while s.loading() && Instant::now() < end {
        s.poll(&mut cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut left: Vec<String> = fs::read_dir(&snes)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    let mut want = vec![
        format!(".arq_{dead}_2"),
        format!(".arq_{me}_3"),
        format!(".arq_m{dead}_4"),
        ".arq_x".to_string(),
        "jogo.sfc".to_string(),
    ];
    want.sort();
    assert_eq!(left, want);
}

#[test]
fn cut_across_devices_of_a_folder_holding_a_trash() {
    let (_t, r) = root();
    let (a, b) = (r.join("a"), r.join("b"));
    write(&a.join("pasta/jogo.gba"), b"rom");
    write(&a.join("pasta/.Trash-0/files/x"), b"old");
    fs::create_dir_all(&b).unwrap();
    let env = two_devices(&a, &b);
    let o = run(
        &paste(vec![a.join("pasta")], &b, true, Policy::Ask),
        &env,
        &Control::new(),
    );
    assert_eq!(o, Outcome::Done { items: 1 });
    assert!(!a.join("pasta").exists(), "the source went");
    assert_eq!(tree(&b.join("pasta")), ["jogo.gba"]);
    assert!(no_temp(&b));
}
