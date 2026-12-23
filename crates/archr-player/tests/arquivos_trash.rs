//! Arquivos trash (Task 5): the FreeDesktop trash per file system, restore
//! with the paste's conflict questions, and the 30-day purge.

use archr_player::files::mounts::{Fs, Mount};
use archr_player::files::ops::{run, Choice, Control, Env, Op, OpError, Outcome, Policy};
use archr_player::files::trash::{self, TrashItem, DIR};
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

fn root() -> (tempfile::TempDir, PathBuf) {
    let td = tempfile::tempdir().unwrap();
    let p = fs::canonicalize(td.path()).unwrap();
    (td, p)
}

fn mount(at: &Path, fs: Fs, read_only: bool) -> Mount {
    Mount {
        root: at.to_path_buf(),
        dev: 1,
        source: "test".into(),
        fs,
        read_only,
    }
}

fn env_with(roots: &[&Path], mounts: Vec<Mount>) -> Env {
    let mut env = Env::default();
    env.trusted_roots = roots.iter().map(|r| r.to_path_buf()).collect();
    env.free = Arc::new(|_| Ok(u64::MAX / 2));
    env.mounts = Arc::new(move || mounts.clone());
    env
}

fn env(r: &Path) -> Env {
    env_with(&[r], vec![mount(r, Fs::Ext4, false)])
}

fn write(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn stop() -> AtomicBool {
    AtomicBool::new(false)
}

fn list(r: &Path) -> Vec<TrashItem> {
    trash::list(&[mount(r, Fs::Ext4, false)], &stop())
}

fn done(o: Outcome) -> u32 {
    match o {
        Outcome::Done { items } => items,
        other => panic!("expected Done, got {other:?}"),
    }
}

/// Runs `op` and answers each question with `answers`, in order.
fn run_answering(op: Op, env: Env, answers: Vec<(Choice, bool)>) -> (Outcome, usize) {
    let ctl = Control::new();
    let c = ctl.clone();
    let t = std::thread::spawn(move || run(&op, &env, &c));
    let mut answers = answers.into_iter();
    let mut asked = 0;
    let deadline = Instant::now() + Duration::from_secs(20);
    while !t.is_finished() {
        assert!(Instant::now() < deadline, "the job never ended");
        if ctl.question().is_some() {
            asked += 1;
            let (choice, all) = answers.next().expect("asked more than expected");
            ctl.answer(choice, all);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    (t.join().unwrap(), asked)
}

#[test]
fn trash_moves_by_rename_and_writes_info() {
    let (_t, r) = root();
    write(&r.join("games/my rom ü.gba"), b"rom");
    let ino = fs::metadata(r.join("games/my rom ü.gba")).unwrap().ino();
    let o = run(
        &Op::Trash(vec![r.join("games/my rom ü.gba")]),
        &env(&r),
        &Control::new(),
    );
    assert_eq!(done(o), 1);
    assert!(!r.join("games/my rom ü.gba").exists());
    let stored = r.join(DIR).join("files/my rom ü.gba");
    assert_eq!(fs::metadata(&stored).unwrap().ino(), ino, "a rename");
    let info = fs::read_to_string(r.join(DIR).join("info/my rom ü.gba.trashinfo")).unwrap();
    assert!(info.starts_with("[Trash Info]\n"));
    let path_line = info.lines().find(|l| l.starts_with("Path=")).unwrap();
    assert_eq!(path_line, "Path=games/my%20rom%20%C3%BC.gba");
    assert_eq!(
        trash::decode_path(&path_line["Path=".len()..]),
        PathBuf::from("games/my rom ü.gba")
    );
    let date = info
        .lines()
        .find_map(|l| l.strip_prefix("DeletionDate="))
        .unwrap();
    let when = trash::parse_date(date).expect("the date parses back");
    let age = SystemTime::now().duration_since(when).unwrap_or_default();
    assert!(age < Duration::from_secs(60), "{date}");
    let items = list(&r);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].original, r.join("games/my rom ü.gba"));
    assert_eq!(items[0].size, 3);
    assert!(!items[0].dir);
}

#[test]
fn same_name_twice_gets_unique_stored_name() {
    let (_t, r) = root();
    for body in [b"one".as_slice(), b"three"] {
        write(&r.join("a/x.txt"), body);
        done(run(
            &Op::Trash(vec![r.join("a/x.txt")]),
            &env(&r),
            &Control::new(),
        ));
    }
    let items = list(&r);
    assert_eq!(items.len(), 2);
    assert_ne!(items[0].stored, items[1].stored);
    assert!(items.iter().all(|i| i.original == r.join("a/x.txt")));
    let mut sizes: Vec<u64> = items.iter().map(|i| i.size).collect();
    sizes.sort();
    assert_eq!(sizes, vec![3, 5]);
    for i in &items {
        assert!(trash::info_dir(&i.trash)
            .join(trash::info_name(&i.stored))
            .exists());
    }
}

#[test]
fn restore_puts_back_and_recreates_parent() {
    let (_t, r) = root();
    write(&r.join("deep/er/f.bin"), b"data");
    let e = env(&r);
    done(run(&Op::Trash(vec![r.join("deep")]), &e, &Control::new()));
    assert!(!r.join("deep").exists());
    // Also an item whose parent is gone: trash a file, then its folder.
    write(&r.join("p/q/g.txt"), b"g");
    done(run(
        &Op::Trash(vec![r.join("p/q/g.txt")]),
        &e,
        &Control::new(),
    ));
    fs::remove_dir_all(r.join("p")).unwrap();
    let items = list(&r);
    assert_eq!(items.len(), 2);
    let o = run(
        &Op::Restore {
            items,
            policy: Policy::Ask,
        },
        &e,
        &Control::new(),
    );
    assert_eq!(done(o), 2);
    assert_eq!(fs::read(r.join("deep/er/f.bin")).unwrap(), b"data");
    assert_eq!(fs::read(r.join("p/q/g.txt")).unwrap(), b"g");
    assert!(list(&r).is_empty());
    let left: Vec<_> = fs::read_dir(r.join(DIR).join("info")).unwrap().collect();
    assert!(left.is_empty(), "the infos went with the items");
}

#[test]
fn restore_conflict_uses_policy() {
    for (choice, orig, extra) in [
        (Choice::Replace, "new", None),
        (Choice::KeepBoth, "kept", Some("new")),
        (Choice::Skip, "kept", None),
    ] {
        let (_t, r) = root();
        write(&r.join("d/f.txt"), b"new");
        let e = env(&r);
        done(run(
            &Op::Trash(vec![r.join("d/f.txt")]),
            &e,
            &Control::new(),
        ));
        write(&r.join("d/f.txt"), b"kept");
        let items = list(&r);
        let (o, asked) = run_answering(
            Op::Restore {
                items: items.clone(),
                policy: Policy::Ask,
            },
            e.clone(),
            vec![(choice, false)],
        );
        done(o);
        assert_eq!(asked, 1, "{choice:?} asked once");
        let got = fs::read_to_string(r.join("d/f.txt")).unwrap();
        assert_eq!(
            got,
            if choice == Choice::Replace {
                "new"
            } else {
                orig
            }
        );
        match extra {
            Some(body) => assert_eq!(fs::read_to_string(r.join("d/f (1).txt")).unwrap(), body),
            None => assert!(!r.join("d/f (1).txt").exists()),
        }
        // Skip leaves the item in the trash; the others take it out.
        assert_eq!(list(&r).len(), usize::from(choice == Choice::Skip));
    }
    // A policy of Always never asks.
    let (_t, r) = root();
    write(&r.join("f.txt"), b"new");
    let e = env(&r);
    done(run(&Op::Trash(vec![r.join("f.txt")]), &e, &Control::new()));
    write(&r.join("f.txt"), b"kept");
    let o = run(
        &Op::Restore {
            items: list(&r),
            policy: Policy::Always(Choice::KeepBoth),
        },
        &e,
        &Control::new(),
    );
    assert_eq!(done(o), 1);
    assert_eq!(fs::read(r.join("f (1).txt")).unwrap(), b"new");
}

#[test]
fn empty_removes_files_and_info() {
    let (_t, r) = root();
    write(&r.join("a.txt"), b"a");
    write(&r.join("dir/b.txt"), b"b");
    let e = env(&r);
    done(run(
        &Op::Trash(vec![r.join("a.txt"), r.join("dir")]),
        &e,
        &Control::new(),
    ));
    let items = list(&r);
    assert_eq!(items.len(), 2);
    assert!(items.iter().any(|i| i.dir));
    let o = run(&Op::EmptyTrash(items), &e, &Control::new());
    assert_eq!(done(o), 2);
    assert!(list(&r).is_empty());
    for sub in ["files", "info"] {
        assert_eq!(fs::read_dir(r.join(DIR).join(sub)).unwrap().count(), 0);
    }
}

#[test]
fn orphan_info_or_file_is_listed_and_emptyable() {
    let (_t, r) = root();
    let t = r.join(DIR);
    // A file with no info, an info with no file.
    write(&t.join("files/lost.txt"), b"lost");
    write(
        &t.join("info/ghost.txt.trashinfo"),
        b"[Trash Info]\nPath=gone/ghost.txt\nDeletionDate=2020-01-02T03:04:05\n",
    );
    let items = list(&r);
    assert_eq!(items.len(), 2);
    let lost = items.iter().find(|i| i.stored == "lost.txt").unwrap();
    assert_eq!(
        lost.original,
        r.join("lost.txt"),
        "no info: the mount's top"
    );
    assert_eq!(lost.size, 4);
    let ghost = items.iter().find(|i| i.stored == "ghost.txt").unwrap();
    assert_eq!(ghost.original, r.join("gone/ghost.txt"));
    assert_eq!(ghost.size, 0);
    // A Path that climbs out of the mount: listed, emptyable, never restorable.
    write(
        &t.join("info/evil.trashinfo"),
        b"[Trash Info]\nPath=../../etc/passwd\nDeletionDate=2020-01-02T03:04:05\n",
    );
    write(&t.join("files/evil"), b"x");
    let evil = list(&r).into_iter().find(|i| i.stored == "evil").unwrap();
    assert!(!evil.restorable);
    assert!(list(&r)
        .iter()
        .filter(|i| i.stored != "evil")
        .all(|i| i.restorable));
    let o = run(&Op::EmptyTrash(list(&r)), &env(&r), &Control::new());
    assert_eq!(done(o), 3);
    assert!(list(&r).is_empty());
    assert_eq!(fs::read_dir(t.join("info")).unwrap().count(), 0);
}

#[test]
fn no_trash_on_read_only_mount() {
    let (_t, r) = root();
    let p = r.join("x.txt");
    let ms = |fs, ro| vec![mount(&r, fs, ro)];
    assert_eq!(
        trash::trash_for(&p, &ms(Fs::Ext4, false)),
        Some(r.join(DIR))
    );
    assert_eq!(trash::trash_for(&p, &ms(Fs::Ext4, true)), None);
    assert_eq!(trash::trash_for(&p, &ms(Fs::Tmpfs, false)), None);
    assert_eq!(trash::trash_for(&p, &ms(Fs::Squashfs, false)), None);
    assert_eq!(
        trash::trash_for(&r.join(DIR).join("files/x"), &ms(Fs::Ext4, false)),
        None
    );
    // Protected paths and the filesystem root have none.
    let sys = vec![mount(Path::new("/"), Fs::Ext4, false)];
    assert_eq!(trash::trash_for(Path::new("/etc/hosts"), &sys), None);
    assert_eq!(trash::trash_for(Path::new("/usr/bin/ls"), &sys), None);
    fs::create_dir_all(r.join("roms")).unwrap();
    // The longest mount wins: a second partition gets its own trash.
    let two = vec![
        mount(&r, Fs::Ext4, false),
        mount(&r.join("roms"), Fs::Exfat, false),
    ];
    assert_eq!(
        trash::trash_for(&r.join("roms/snes/a.sfc"), &two),
        Some(r.join("roms").join(DIR))
    );
    assert_eq!(
        trash::trash_for(&r.join("other/b"), &two),
        Some(r.join(DIR))
    );
    // And the operation refuses with NoTrash.
    write(&p, b"x");
    let e = env_with(&[&r], ms(Fs::Ext4, true));
    let o = run(&Op::Trash(vec![p.clone()]), &e, &Control::new());
    assert_eq!(o, Outcome::Failed(OpError::NoTrash(p.clone())));
    assert!(p.exists());
}

#[test]
fn listing_hides_trash_dir() {
    let (_t, r) = root();
    write(&r.join("keep.txt"), b"k");
    write(&r.join(".hidden"), b"h");
    write(&r.join("gone.txt"), b"g");
    done(run(
        &Op::Trash(vec![r.join("gone.txt")]),
        &env(&r),
        &Control::new(),
    ));
    assert!(r.join(DIR).is_dir());
    for show in [false, true] {
        let l = archr_player::files::list(&r, show).unwrap();
        let names: Vec<&str> = l.entries.iter().map(|e| e.name.as_str()).collect();
        assert!(!names.contains(&DIR), "show_hidden={show}: {names:?}");
        assert!(names.contains(&"keep.txt"));
        assert_eq!(names.contains(&".hidden"), show);
    }
}

#[test]
fn trash_root_is_dot_folder_ignored_by_index() {
    let (_t, r) = root();
    let roms = r.join("roms");
    write(&roms.join(DIR).join("files/snes/x.sfc"), b"x");
    write(&roms.join("snes/a.sfc"), b"a");
    let sys = archr_index::systems::SystemDef {
        name: "snes".into(),
        fullname: "Super Nintendo".into(),
        manufacturer: String::new(),
        release: String::new(),
        path: roms.clone(),
        external: None,
        extensions: vec![".sfc".into()],
        command: String::new(),
        emulators: Vec::new(),
    };
    let games = archr_index::games::scan_system(&sys);
    let names: Vec<_> = games.iter().map(|g| g.path.clone()).collect();
    assert_eq!(names, vec![roms.join("snes/a.sfc")], "{names:?}");
}

fn set_date(item: &TrashItem, when: SystemTime) {
    let p = trash::info_dir(&item.trash).join(trash::info_name(&item.stored));
    let text = fs::read_to_string(&p).unwrap();
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with("DeletionDate="))
        .collect();
    fs::write(
        &p,
        format!(
            "{}\nDeletionDate={}\n",
            kept.join("\n"),
            trash::format_date(when)
        ),
    )
    .unwrap();
}

#[test]
fn purge_removes_only_older_than_30_days() {
    let (_t, r) = root();
    let e = env(&r);
    let day = Duration::from_secs(86_400);
    let now = SystemTime::now();
    for n in ["old", "edge", "fresh"] {
        write(&r.join(format!("{n}.txt")), n.as_bytes());
    }
    write(&r.join("olddir/inner.txt"), b"i");
    done(run(
        &Op::Trash(
            ["old.txt", "edge.txt", "fresh.txt", "olddir"]
                .iter()
                .map(|n| r.join(n))
                .collect(),
        ),
        &e,
        &Control::new(),
    ));
    for it in list(&r) {
        let age = match it.stored.to_str().unwrap() {
            "old.txt" => 31 * day,
            "olddir" => 45 * day,
            "edge.txt" => 29 * day,
            _ => Duration::from_secs(0),
        };
        set_date(&it, now - age);
    }
    let ms = [mount(&r, Fs::Ext4, false)];
    let max = Duration::from_secs(trash::AUTO_EMPTY_DAYS * 86_400);
    assert_eq!(trash::AUTO_EMPTY_DAYS, 30);
    let n = trash::purge_older_than(&ms, max, now, &stop());
    assert_eq!(n, 2);
    let mut left: Vec<OsString> = list(&r).into_iter().map(|i| i.stored).collect();
    left.sort();
    assert_eq!(left, vec![OsString::from("edge.txt"), "fresh.txt".into()]);
    assert!(!r.join(DIR).join("info/old.txt.trashinfo").exists());
    assert!(!r.join(DIR).join("files/olddir").exists());
    // A read-only mount is left alone.
    let ro = [mount(&r, Fs::Ext4, true)];
    assert_eq!(
        trash::purge_older_than(&ro, Duration::ZERO, now + 40 * day, &stop()),
        0
    );
}

#[test]
fn purge_respects_cancel() {
    let (_t, r) = root();
    for n in 0..5 {
        write(&r.join(format!("f{n}.txt")), b"x");
    }
    done(run(
        &Op::Trash((0..5).map(|n| r.join(format!("f{n}.txt"))).collect()),
        &env(&r),
        &Control::new(),
    ));
    let now = SystemTime::now() + Duration::from_secs(40 * 86_400);
    let cancelled = AtomicBool::new(true);
    let ms = [mount(&r, Fs::Ext4, false)];
    let max = Duration::from_secs(30 * 86_400);
    assert_eq!(trash::purge_older_than(&ms, max, now, &cancelled), 0);
    assert_eq!(list(&r).len(), 5);
    assert_eq!(trash::purge_older_than(&ms, max, now, &stop()), 5);
}

#[test]
fn purge_due_once_per_day() {
    let (_t, r) = root();
    let stamp = r.join("config/arquivos/trash-purge");
    assert!(trash::purge_due(&stamp, "2026-12-23"), "no stamp: due");
    trash::mark_purged(&stamp, "2026-12-23").unwrap();
    assert!(!trash::purge_due(&stamp, "2026-12-23"));
    assert!(trash::purge_due(&stamp, "2026-12-24"));
    trash::mark_purged(&stamp, "2026-12-24").unwrap();
    assert!(!trash::purge_due(&stamp, "2026-12-24"));
    let names: Vec<_> = fs::read_dir(stamp.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![OsString::from("trash-purge")], "no temp left");
}

#[test]
fn date_round_trips_in_local_time() {
    let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let s = trash::format_date(t);
    assert_eq!(s.len(), 19);
    assert_eq!(trash::parse_date(&s), Some(t));
    assert_eq!(trash::parse_date("nonsense"), None);
}

#[test]
fn restore_refuses_a_trash_that_is_not_a_mounts() {
    let (_t, r) = root();
    write(&r.join("x/files/y"), b"y");
    let fake = TrashItem {
        trash: r.join("x"),
        stored: "y".into(),
        original: r.join("y"),
        deleted: SystemTime::now(),
        size: 1,
        dir: false,
        restorable: true,
    };
    let e = env(&r);
    for op in [
        Op::EmptyTrash(vec![fake.clone()]),
        Op::Restore {
            items: vec![fake],
            policy: Policy::Ask,
        },
    ] {
        assert!(matches!(
            run(&op, &e, &Control::new()),
            Outcome::Failed(OpError::Protected(_))
        ));
    }
    assert!(r.join("x/files/y").exists());
}

// ------------------------------------------------ symlink safety (fix round)

use std::os::unix::fs::symlink;

/// A folder outside the trash with a file in it that must survive.
fn outside(r: &Path) -> PathBuf {
    let o = r.join("outside");
    write(&o.join("files/victim.txt"), b"keep");
    write(
        &o.join("info/victim.txt.trashinfo"),
        b"[Trash Info]\nPath=v\nDeletionDate=2000-01-01T00:00:00\n",
    );
    write(&o.join("sub/deep.txt"), b"keep");
    o
}

fn victim_items(trash: &Path) -> Vec<TrashItem> {
    vec![TrashItem {
        trash: trash.to_path_buf(),
        stored: "victim.txt".into(),
        original: trash.parent().unwrap().join("v"),
        deleted: SystemTime::UNIX_EPOCH,
        size: 4,
        dir: false,
        restorable: true,
    }]
}

fn survives(o: &Path) {
    assert_eq!(fs::read(o.join("files/victim.txt")).unwrap(), b"keep");
    assert!(o.join("info/victim.txt.trashinfo").exists());
    assert_eq!(fs::read(o.join("sub/deep.txt")).unwrap(), b"keep");
}

fn far_future() -> SystemTime {
    SystemTime::now() + Duration::from_secs(400 * 86_400)
}

fn thirty() -> Duration {
    Duration::from_secs(30 * 86_400)
}

#[test]
fn symlinked_trash_dir_is_never_used() {
    let (_t, r) = root();
    let o = outside(&r);
    let mnt = r.join("mnt");
    fs::create_dir(&mnt).unwrap();
    symlink(&o, mnt.join(DIR)).unwrap();
    let ms = [mount(&mnt, Fs::Ext4, false)];
    assert!(trash::list(&ms, &stop()).is_empty());
    assert_eq!(
        trash::purge_older_than(&ms, thirty(), far_future(), &stop()),
        0
    );
    let e = env_with(&[&r], vec![mount(&mnt, Fs::Ext4, false)]);
    let o2 = run(
        &Op::EmptyTrash(victim_items(&mnt.join(DIR))),
        &e,
        &Control::new(),
    );
    assert!(
        matches!(o2, Outcome::Failed(OpError::Protected(_))),
        "{o2:?}"
    );
    let o3 = run(
        &Op::Restore {
            items: victim_items(&mnt.join(DIR)),
            policy: Policy::Ask,
        },
        &e,
        &Control::new(),
    );
    assert!(matches!(o3, Outcome::Failed(_)), "{o3:?}");
    survives(&o);
    // Trashing through the link is refused and the file stays put.
    write(&mnt.join("mine.txt"), b"mine");
    assert_eq!(trash::trash_for(&mnt.join("mine.txt"), &ms), None);
    let o4 = run(&Op::Trash(vec![mnt.join("mine.txt")]), &e, &Control::new());
    assert!(matches!(o4, Outcome::Failed(OpError::NoTrash(_))), "{o4:?}");
    assert!(mnt.join("mine.txt").exists());
    assert!(fs::read_dir(o.join("files")).unwrap().count() == 1);
}

#[test]
fn symlinked_files_or_info_dir_is_never_used() {
    for which in ["files", "info"] {
        let (_t, r) = root();
        let o = outside(&r);
        let mnt = r.join("mnt");
        fs::create_dir_all(mnt.join(DIR)).unwrap();
        symlink(o.join(which), mnt.join(DIR).join(which)).unwrap();
        let ms = [mount(&mnt, Fs::Ext4, false)];
        assert!(trash::list(&ms, &stop()).is_empty(), "{which}");
        assert_eq!(
            trash::purge_older_than(&ms, thirty(), far_future(), &stop()),
            0
        );
        let e = env_with(&[&r], vec![mount(&mnt, Fs::Ext4, false)]);
        let o2 = run(
            &Op::EmptyTrash(victim_items(&mnt.join(DIR))),
            &e,
            &Control::new(),
        );
        assert!(matches!(o2, Outcome::Failed(_)), "{which}: {o2:?}");
        write(&mnt.join("mine.txt"), b"mine");
        let o4 = run(&Op::Trash(vec![mnt.join("mine.txt")]), &e, &Control::new());
        assert!(matches!(o4, Outcome::Failed(_)), "{which}: {o4:?}");
        assert!(mnt.join("mine.txt").exists());
        survives(&o);
        assert!(!o.join("files/mine.txt").exists());
    }
}

#[test]
fn a_link_inside_the_trash_is_removed_not_followed() {
    let (_t, r) = root();
    let o = outside(&r);
    let t = r.join(DIR);
    fs::create_dir_all(t.join("files/folder")).unwrap();
    fs::create_dir_all(t.join("info")).unwrap();
    symlink(&o, t.join("files/folder/link")).unwrap();
    symlink(&o, t.join("files/toplink")).unwrap();
    for n in ["folder", "toplink"] {
        write(
            &t.join(format!("info/{n}.trashinfo")),
            b"[Trash Info]\nPath=x\nDeletionDate=2026-01-02T00:00:00\n",
        );
    }
    let ms = [mount(&r, Fs::Ext4, false)];
    assert_eq!(
        trash::purge_older_than(&ms, thirty(), SystemTime::now(), &stop()),
        2
    );
    survives(&o);
    assert!(list(&r).is_empty());
    // And by emptying.
    symlink(&o, t.join("files/again")).unwrap();
    let items = list(&r);
    assert_eq!(items.len(), 1);
    done(run(&Op::EmptyTrash(items), &env(&r), &Control::new()));
    survives(&o);
    assert!(t.join("files/again").symlink_metadata().is_err());
}

#[test]
fn bad_stored_names_are_refused() {
    let (_t, r) = root();
    let t = r.join(DIR);
    write(&t.join("info/...trashinfo"), b"[Trash Info]\nPath=x\n");
    write(&t.join("files/ok"), b"1");
    let items = list(&r);
    assert_eq!(items.len(), 1, "{items:?}");
    let e = env(&r);
    for bad in ["..", ".", "", "a/b", "../x"] {
        let it = TrashItem {
            stored: bad.into(),
            ..items[0].clone()
        };
        let o = run(&Op::EmptyTrash(vec![it.clone()]), &e, &Control::new());
        assert!(
            matches!(o, Outcome::Failed(OpError::Protected(_))),
            "{bad:?}: {o:?}"
        );
        let o = run(
            &Op::Restore {
                items: vec![it],
                policy: Policy::Ask,
            },
            &e,
            &Control::new(),
        );
        assert!(
            matches!(o, Outcome::Failed(OpError::Protected(_))),
            "{bad:?}: {o:?}"
        );
    }
}

#[test]
fn info_path_with_dotdot_is_refused() {
    let (_t, r) = root();
    let mnt = r.join("mnt");
    let t = mnt.join(DIR);
    write(&t.join("files/x.txt"), b"x");
    write(
        &t.join("info/x.txt.trashinfo"),
        b"[Trash Info]\nPath=../escaped.txt\nDeletionDate=2020-01-02T03:04:05\n",
    );
    let e = env_with(&[&r], vec![mount(&mnt, Fs::Ext4, false)]);
    let items = trash::list(&[mount(&mnt, Fs::Ext4, false)], &stop());
    assert_eq!(items.len(), 1);
    assert!(!items[0].restorable);
    let o = run(
        &Op::Restore {
            items,
            policy: Policy::Ask,
        },
        &e,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Failed(_)), "{o:?}");
    assert!(!r.join("escaped.txt").exists() && !mnt.join("x.txt").exists());
    assert!(t.join("files/x.txt").exists());
    // A hand-made item with the escaping original is refused too.
    let forged = TrashItem {
        original: mnt.join("../escaped.txt"),
        restorable: true,
        ..trash::list(&[mount(&mnt, Fs::Ext4, false)], &stop())[0].clone()
    };
    let o = run(
        &Op::Restore {
            items: vec![forged],
            policy: Policy::Ask,
        },
        &e,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Failed(_)), "{o:?}");
    assert!(!r.join("escaped.txt").exists());
}

#[test]
fn restore_through_a_symlinked_parent_is_refused() {
    let (_t, r) = root();
    let mnt = r.join("mnt");
    let out = r.join("elsewhere");
    fs::create_dir_all(&out).unwrap();
    write(&mnt.join("a/b/f.txt"), b"data");
    let e = env_with(&[&r], vec![mount(&mnt, Fs::Ext4, false)]);
    done(run(
        &Op::Trash(vec![mnt.join("a/b/f.txt")]),
        &e,
        &Control::new(),
    ));
    fs::remove_dir_all(mnt.join("a")).unwrap();
    symlink(&out, mnt.join("a")).unwrap();
    let items = trash::list(&[mount(&mnt, Fs::Ext4, false)], &stop());
    assert_eq!(items.len(), 1);
    let o = run(
        &Op::Restore {
            items,
            policy: Policy::Always(Choice::Replace),
        },
        &e,
        &Control::new(),
    );
    assert!(matches!(o, Outcome::Failed(OpError::Protected(_))), "{o:?}");
    assert_eq!(
        fs::read_dir(&out).unwrap().count(),
        0,
        "nothing written outside"
    );
    assert!(mnt.join(DIR).join("files/f.txt").exists());
}

// ------------------------------------------------------ review round 2

#[test]
fn trash_for_works_on_the_consoles_real_roots() {
    let ms = |roots: &[&str]| -> Vec<Mount> {
        roots
            .iter()
            .map(|r| mount(Path::new(r), Fs::Ext4, false))
            .collect()
    };
    let one = ms(&["/storage"]);
    assert_eq!(
        trash::trash_for(Path::new("/storage/roms/snes/a.sfc"), &one),
        Some(PathBuf::from("/storage/.Trash-0"))
    );
    let two = ms(&["/storage", "/storage/roms"]);
    assert_eq!(
        trash::trash_for(Path::new("/storage/roms/snes/a.sfc"), &two),
        Some(PathBuf::from("/storage/roms/.Trash-0"))
    );
    assert_eq!(
        trash::trash_for(Path::new("/storage/saves/x"), &two),
        Some(PathBuf::from("/storage/.Trash-0"))
    );
    assert_eq!(
        trash::trash_for(Path::new("/roms2/gba/a.gba"), &ms(&["/roms2"])),
        Some(PathBuf::from("/roms2/.Trash-0"))
    );
    assert_eq!(
        trash::trash_for(Path::new("/var/media/usb/a.gba"), &ms(&["/var/media/usb"])),
        Some(PathBuf::from("/var/media/usb/.Trash-0"))
    );
    assert_eq!(
        trash::trash_for(Path::new("/boot/x"), &ms(&["/boot"])),
        None
    );
    assert_eq!(
        trash::trash_for(Path::new("/flash/x"), &ms(&["/flash"])),
        None
    );
    // A protected path itself is never trashed.
    assert_eq!(trash::trash_for(Path::new("/storage/roms"), &two), None);
}

#[test]
fn removable_drives_are_writable_for_restore_too() {
    use archr_player::files::{protected, writable};
    assert!(writable(Path::new("/var/media/usb/games/a.gba")));
    assert!(writable(Path::new("/var/media/usb/.Trash-0")));
    // The folder holding the drives, and the rest of /var, stay off limits.
    assert!(protected(Path::new("/var/media")));
    assert!(!writable(Path::new("/var/media")));
    assert!(!writable(Path::new("/var/lib/x")));
    assert!(!writable(Path::new("/var/log/x")));
}

#[test]
fn restore_needs_no_trusted_root_under_a_user_area() {
    let (_t, r) = root();
    // tempdir lives under /tmp: writable by rule, no trusted_roots given.
    write(&r.join("a/f.txt"), b"x");
    let mut e = env_with(&[], vec![mount(&r, Fs::Ext4, false)]);
    e.trusted_roots.clear();
    done(run(
        &Op::Trash(vec![r.join("a/f.txt")]),
        &e,
        &Control::new(),
    ));
    let o = run(
        &Op::Restore {
            items: list(&r),
            policy: Policy::Ask,
        },
        &e,
        &Control::new(),
    );
    assert_eq!(done(o), 1);
    assert!(r.join("a/f.txt").exists());
}

#[test]
fn raw_cap_still_reads_the_infos() {
    let (_t, r) = root();
    for n in 0..6 {
        write(&r.join(format!("sub/f{n}.txt")), b"x");
    }
    done(run(
        &Op::Trash((0..6).map(|n| r.join(format!("sub/f{n}.txt"))).collect()),
        &env(&r),
        &Control::new(),
    ));
    let ms = [mount(&r, Fs::Ext4, false)];
    let items = trash::list_with_cap(&ms, &stop(), 3);
    assert_eq!(items.len(), 3);
    for i in &items {
        assert_eq!(i.original.parent().unwrap(), r.join("sub"), "{i:?}");
        assert!(
            SystemTime::now()
                .duration_since(i.deleted)
                .unwrap_or_default()
                < Duration::from_secs(60)
        );
    }
}

#[test]
fn undated_items_are_never_purged() {
    let (_t, r) = root();
    let t = r.join(DIR);
    // Orphan file (no info), info without a date, info with a bad date.
    write(&t.join("files/orphan.txt"), b"o");
    write(&t.join("files/nodate.txt"), b"n");
    write(
        &t.join("info/nodate.txt.trashinfo"),
        b"[Trash Info]\nPath=nodate.txt\n",
    );
    write(&t.join("files/baddate.txt"), b"b");
    write(
        &t.join("info/baddate.txt.trashinfo"),
        b"[Trash Info]\nPath=baddate.txt\nDeletionDate=soon\n",
    );
    let ms = [mount(&r, Fs::Ext4, false)];
    let n = trash::purge_older_than(&ms, thirty(), far_future(), &stop());
    assert_eq!(n, 0);
    assert_eq!(list(&r).len(), 3, "still listed");
    // But by hand they empty.
    done(run(&Op::EmptyTrash(list(&r)), &env(&r), &Control::new()));
    assert!(list(&r).is_empty());
}

#[test]
fn purge_distrusts_an_unset_clock() {
    let (_t, r) = root();
    let t = r.join(DIR);
    let floor = trash::clock_floor().unwrap();
    let put = |name: &str, date: &str| {
        write(&t.join(format!("files/{name}")), b"x");
        write(
            &t.join(format!("info/{name}.trashinfo")),
            format!("[Trash Info]\nPath={name}\nDeletionDate={date}\n").as_bytes(),
        );
    };
    put("epoch.txt", "1970-01-02T00:00:00");
    put("future.txt", "2090-01-01T00:00:00");
    put("real.txt", "2026-02-01T00:00:00");
    let ms = [mount(&r, Fs::Ext4, false)];
    let now = floor + Duration::from_secs(300 * 86_400);
    assert_eq!(trash::purge_older_than(&ms, thirty(), now, &stop()), 1);
    let mut left: Vec<OsString> = list(&r).into_iter().map(|i| i.stored).collect();
    left.sort();
    assert_eq!(left, vec![OsString::from("epoch.txt"), "future.txt".into()]);
    // A console whose own clock is before the floor purges nothing.
    let early = SystemTime::UNIX_EPOCH + Duration::from_secs(86_400 * 40);
    assert_eq!(
        trash::purge_older_than(&ms, Duration::ZERO, early, &stop()),
        0
    );
    assert_eq!(list(&r).len(), 2);
}

#[test]
fn long_utf8_names_are_cut_on_a_char_boundary() {
    let (_t, r) = root();
    // 200 bytes is mid-character for 2-byte letters only at odd offsets:
    // 'é' x 99 + 'ab' + 'é' puts a boundary issue right at byte 200.
    let name = format!("{}ab{}.txt", "é".repeat(99), "é".repeat(20));
    assert!(name.len() > 200);
    write(&r.join(&name), b"x");
    done(run(
        &Op::Trash(vec![r.join(&name)]),
        &env(&r),
        &Control::new(),
    ));
    let items = list(&r);
    assert_eq!(items.len(), 1);
    assert!(
        items[0].stored.to_str().is_some(),
        "stored stays valid UTF-8"
    );
    assert_eq!(items[0].original, r.join(&name));
    assert!(items[0].stored.len() <= 200);
}

#[test]
fn is_empty_stops_at_the_first_item_and_trusts_only_sound_trashes() {
    let (_t, r) = root();
    let ms = [mount(&r, Fs::Ext4, false)];
    // No trash folder, then an empty one.
    assert!(trash::is_empty(&ms));
    fs::create_dir_all(r.join(DIR).join("files")).unwrap();
    fs::create_dir_all(r.join(DIR).join("info")).unwrap();
    assert!(trash::is_empty(&ms));
    // A trashed folder holding a deep tree: not empty, and nothing sized.
    for i in 0..50 {
        write(&r.join(DIR).join(format!("files/pasta/d{i}/f")), b"x");
    }
    assert!(!trash::is_empty(&ms));
    fs::remove_dir_all(r.join(DIR).join("files/pasta")).unwrap();
    // An orphan info counts (list shows it).
    write(
        &r.join(DIR).join("info/ghost.txt.trashinfo"),
        b"[Trash Info]\nPath=ghost.txt\nDeletionDate=2026-02-02T03:04:05\n",
    );
    assert!(!trash::is_empty(&ms));
    assert_eq!(list(&r).len(), 1);
    fs::remove_file(r.join(DIR).join("info/ghost.txt.trashinfo")).unwrap();
    // A name list would not take is not an item.
    write(&r.join(DIR).join("info/.trashinfo"), b"");
    assert!(trash::is_empty(&ms));
    assert!(list(&r).is_empty());
    // A trash that is a link to somewhere else is never looked into.
    let o = outside(&r);
    let mnt = r.join("mnt");
    fs::create_dir(&mnt).unwrap();
    symlink(&o, mnt.join(DIR)).unwrap();
    assert!(trash::is_empty(&[mount(&mnt, Fs::Ext4, false)]));
}

#[test]
fn trash_flushes_its_file_system_once_per_batch_and_a_failed_flush_is_no_failure() {
    let (_t, r) = root();
    write(&r.join("a.txt"), b"a");
    write(&r.join("b.txt"), b"b");
    let calls = Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
    let mut e = env(&r);
    let c = Arc::clone(&calls);
    e.syncfs = Arc::new(move |p: &Path| {
        c.lock().unwrap().push(p.to_path_buf());
        Err(std::io::Error::from_raw_os_error(libc::EIO))
    });
    let o = run(
        &Op::Trash(vec![r.join("a.txt"), r.join("b.txt")]),
        &e,
        &Control::new(),
    );
    // Both moved: the batch is done even though the flush failed.
    assert_eq!(done(o), 2);
    assert_eq!(list(&r).len(), 2);
    let calls = calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].starts_with(r.join(DIR)), "{calls:?}");
}
