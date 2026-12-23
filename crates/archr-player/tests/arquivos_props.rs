//! Arquivos properties (Task 6): mode text, SHA-256 job, chmod/chown,
//! owners, new-file templates.

use archr_player::files::mounts::{Fs, Mount};
use archr_player::files::ops::{run, Control, Env, Op, OpError, Outcome};
use archr_player::files::props::{
    mode_text, parse_owners, props, sha256_job, sha256_job_with, Template,
};
use archr_player::files::Kind;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn root() -> (tempfile::TempDir, PathBuf) {
    let td = tempfile::tempdir().unwrap();
    let p = fs::canonicalize(td.path()).unwrap();
    (td, p)
}

fn env(r: &Path, fs_kind: Fs) -> Env {
    let caps = fs_kind.caps();
    Env {
        trusted_roots: vec![r.to_path_buf()],
        caps_of: Arc::new(move |_| caps.clone()),
        ..Env::default()
    }
}

fn go(op: Op, env: &Env) -> Outcome {
    run(&op, env, &Control::new())
}

fn wait(j: &archr_player::files::props::HashJob) {
    let end = Instant::now() + Duration::from_secs(20);
    while !j.finished() {
        assert!(Instant::now() < end, "hash never ended");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn mode_text_755() {
    assert_eq!(mode_text(0o100755), "-rwxr-xr-x");
    assert_eq!(mode_text(0o755), "-rwxr-xr-x");
    assert_eq!(mode_text(0o040755), "drwxr-xr-x");
    assert_eq!(mode_text(0o100644), "-rw-r--r--");
    assert_eq!(mode_text(0o104755), "-rwsr-xr-x");
    assert_eq!(mode_text(0o041777), "drwxrwxrwt");
}

#[test]
fn sha256_of_known_bytes() {
    let (_g, r) = root();
    let f = r.join("abc.txt");
    fs::write(&f, b"abc").unwrap();
    let j = sha256_job(f);
    wait(&j);
    assert_eq!(
        j.result(),
        Some(Ok(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string()
        ))
    );
    assert_eq!(j.progress(), (3, 3));
}

#[test]
fn sha256_cancel() {
    let (_g, r) = root();
    let f = r.join("big.bin");
    fs::write(&f, vec![7u8; 4 * 1024 * 1024]).unwrap();
    let flag = Arc::new(AtomicBool::new(false));
    let f2 = flag.clone();
    let j = sha256_job_with(f, Some(Arc::new(move || f2.store(true, Ordering::SeqCst))));
    while !flag.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(1));
    }
    j.cancel();
    wait(&j);
    // Either the cancel landed (no result, short of the total) or the whole
    // file had already been read; a cancelled job never reports a hash early.
    let (done, total) = j.progress();
    match j.result() {
        None => assert!(done < total),
        Some(r) => assert!(r.is_ok() && done == total),
    }
}

#[test]
fn sha256_cancel_before_first_block() {
    let (_g, r) = root();
    let f = r.join("big.bin");
    fs::write(&f, vec![1u8; 2 * 1024 * 1024]).unwrap();
    let gate = Arc::new(AtomicBool::new(false));
    let g2 = gate.clone();
    // The hook blocks after block 1 until released, so cancel is sure to land.
    let j = sha256_job_with(
        f,
        Some(Arc::new(move || {
            while !g2.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        })),
    );
    std::thread::sleep(Duration::from_millis(30));
    j.cancel();
    gate.store(true, Ordering::SeqCst);
    wait(&j);
    assert_eq!(j.result(), None);
    let (done, total) = j.progress();
    assert!(done < total, "stopped after {done} of {total}");
}

#[test]
fn chmod_on_vfat_unsupported() {
    let (_g, r) = root();
    let f = r.join("a.txt");
    fs::write(&f, b"x").unwrap();
    let before = fs::metadata(&f).unwrap().permissions().mode();
    let e = env(&r, Fs::Vfat);
    assert_eq!(
        go(
            Op::Chmod {
                path: f.clone(),
                mode: 0o600
            },
            &e
        ),
        Outcome::Failed(OpError::Unsupported)
    );
    let uid = 0;
    assert_eq!(
        go(
            Op::Chown {
                path: f.clone(),
                uid,
                gid: uid
            },
            &e
        ),
        Outcome::Failed(OpError::Unsupported)
    );
    assert_eq!(fs::metadata(&f).unwrap().permissions().mode(), before);
}

#[test]
fn chmod_on_ext4_changes_mode() {
    let (_g, r) = root();
    let f = r.join("a.txt");
    fs::write(&f, b"x").unwrap();
    let e = env(&r, Fs::Ext4);
    assert_eq!(
        go(
            Op::Chmod {
                path: f.clone(),
                mode: 0o100600
            },
            &e
        ),
        Outcome::Done { items: 1 }
    );
    assert_eq!(
        fs::metadata(&f).unwrap().permissions().mode() & 0o7777,
        0o600
    );
    // Chown to the current owner needs no privilege.
    let m = fs::metadata(&f).unwrap();
    use std::os::unix::fs::MetadataExt;
    assert_eq!(
        go(
            Op::Chown {
                path: f.clone(),
                uid: m.uid(),
                gid: m.gid()
            },
            &e
        ),
        Outcome::Done { items: 1 }
    );
}

#[test]
fn chmod_refuses_protected_and_links() {
    let (_g, r) = root();
    let e = Env::default();
    assert!(matches!(
        go(
            Op::Chmod {
                path: "/usr/bin/env".into(),
                mode: 0o777
            },
            &e
        ),
        Outcome::Failed(OpError::Protected(_))
    ));
    let t = r.join("t");
    fs::write(&t, b"x").unwrap();
    let l = r.join("l");
    std::os::unix::fs::symlink(&t, &l).unwrap();
    let e = env(&r, Fs::Ext4);
    assert!(matches!(
        go(
            Op::Chmod {
                path: l,
                mode: 0o777
            },
            &e
        ),
        Outcome::Failed(OpError::Io(_))
    ));
    assert_ne!(
        fs::metadata(&t).unwrap().permissions().mode() & 0o777,
        0o777
    );
}

#[test]
fn sh_template_has_shebang_and_exec() {
    let (_g, r) = root();
    let e = env(&r, Fs::Ext4);
    let op = Op::NewFile {
        dir: r.clone(),
        name: "run.sh".into(),
        template: Template::Sh,
    };
    assert_eq!(go(op, &e), Outcome::Done { items: 1 });
    let f = r.join("run.sh");
    assert_eq!(fs::read(&f).unwrap(), b"#!/bin/bash\n\n");
    assert_eq!(
        fs::metadata(&f).unwrap().permissions().mode() & 0o777,
        0o755
    );
    // The others are empty and 0644.
    for (n, t) in [
        ("a.txt", Template::Txt),
        ("a.cfg", Template::Cfg),
        ("a.ini", Template::Ini),
        ("a.m3u", Template::M3u),
    ] {
        let op = Op::NewFile {
            dir: r.clone(),
            name: n.into(),
            template: t,
        };
        assert_eq!(go(op, &e), Outcome::Done { items: 1 });
        let m = fs::metadata(r.join(n)).unwrap();
        assert_eq!(m.len(), 0);
        assert_eq!(m.permissions().mode() & 0o777, 0o644);
    }
    // No exec bit on FAT: the script is a plain 0644 file.
    let e = env(&r, Fs::Vfat);
    let op = Op::NewFile {
        dir: r.clone(),
        name: "v.sh".into(),
        template: Template::Sh,
    };
    assert_eq!(go(op, &e), Outcome::Done { items: 1 });
    assert_eq!(
        fs::metadata(r.join("v.sh")).unwrap().permissions().mode() & 0o111,
        0
    );
}

#[test]
fn new_file_never_overwrites() {
    let (_g, r) = root();
    let f = r.join("keep.txt");
    fs::write(&f, b"mine").unwrap();
    let e = env(&r, Fs::Ext4);
    let op = Op::NewFile {
        dir: r.clone(),
        name: "keep.txt".into(),
        template: Template::Txt,
    };
    assert_eq!(go(op, &e), Outcome::Failed(OpError::NameInvalid));
    assert_eq!(fs::read(&f).unwrap(), b"mine");
    // Neither does a dangling symlink get written through.
    let l = r.join("dang");
    std::os::unix::fs::symlink(r.join("nowhere"), &l).unwrap();
    let op = Op::NewFile {
        dir: r.clone(),
        name: "dang".into(),
        template: Template::Txt,
    };
    assert!(matches!(go(op, &e), Outcome::Failed(_)));
    assert!(!r.join("nowhere").exists());
}

#[test]
fn new_file_in_protected_dir_refused() {
    let e = Env::default();
    let op = Op::NewFile {
        dir: "/usr/bin".into(),
        name: OsString::from("x.txt"),
        template: Template::Txt,
    };
    assert!(matches!(go(op, &e), Outcome::Failed(OpError::Protected(_))));
    let (_g, r) = root();
    let op = Op::NewFile {
        dir: r.clone(),
        name: "a/b".into(),
        template: Template::Txt,
    };
    assert!(matches!(
        go(op, &env(&r, Fs::Ext4)),
        Outcome::Failed(OpError::NameInvalid)
    ));
}

#[test]
fn owners_parse_fixture() {
    let passwd = "# c\nroot:x:0:0:root:/root:/bin/bash\nnobody:x:65534:65534:Nobody:/:/usr/bin/nologin\nbad\n:x:5:5\ndaemon:x:1:1::/:/bin/false\n";
    let group = "root:x:0:\nwheel:x:998:douglas\nnobody:x:65534:\n";
    let (u, g) = parse_owners(passwd, group);
    assert_eq!(
        u,
        vec![
            (0, "root".into()),
            (1, "daemon".into()),
            (65534, "nobody".into())
        ]
    );
    assert_eq!(
        g,
        vec![
            (0, "root".into()),
            (998, "wheel".into()),
            (65534, "nobody".into())
        ]
    );
}

#[test]
fn props_of_file_and_folder() {
    let (_g, r) = root();
    let f = r.join("a.txt");
    fs::write(&f, b"hello").unwrap();
    fs::create_dir(r.join("d")).unwrap();
    fs::write(r.join("d/big"), vec![0u8; 5000]).unwrap();
    let mounts = vec![Mount {
        root: r.clone(),
        dev: 1,
        source: "t".into(),
        fs: Fs::Vfat,
        read_only: true,
    }];
    let p = props(&f, &mounts).unwrap();
    assert_eq!(
        (p.size, p.kind, p.location.as_path()),
        (5, Kind::Text, r.as_path())
    );
    assert!(p.read_only && !p.caps.perms);
    assert!(p.modified.is_some());
    let d = props(&r.join("d"), &mounts).unwrap();
    assert_eq!((d.kind, d.size), (Kind::Dir, 0));
    assert!(props(&r.join("none"), &mounts).is_err());
}

#[test]
fn hash_refuses_a_fifo_at_once_and_follows_a_link_to_a_file() {
    use std::os::unix::ffi::OsStrExt;
    let (_t, r) = root();
    let fifo = r.join("pipe");
    let c = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let j = sha256_job(fifo);
    let end = Instant::now() + Duration::from_secs(3);
    while !j.finished() {
        // A FIFO with no writer would block the hash thread forever.
        assert!(Instant::now() < end, "the hash waited on the FIFO");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(j.result(), Some(Err(OpError::Io(_)))));
    fs::write(r.join("a.txt"), b"abc").unwrap();
    std::os::unix::fs::symlink(r.join("a.txt"), r.join("link")).unwrap();
    let j = sha256_job(r.join("link"));
    wait(&j);
    assert_eq!(
        j.result(),
        Some(Ok(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into()
        ))
    );
}
