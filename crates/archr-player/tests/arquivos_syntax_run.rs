//! Syntax tokens and captured script runs (plan 5, Task 10).
use archr_player::files::run::{Captured, RunStatus};
use archr_player::files::syntax::{lang_of, tokens, Lang, Tok};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn wait_done(c: &Captured) -> RunStatus {
    let t = Instant::now();
    loop {
        let s = c.status();
        if s != RunStatus::Running || t.elapsed() > Duration::from_secs(10) {
            return s;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Polls until at least `n` lines exist (bounded), then returns them all.
fn wait_lines(c: &Captured, n: usize) -> Vec<String> {
    let t = Instant::now();
    loop {
        let (first, l) = c.lines(0);
        if first + l.len() >= n || t.elapsed() > Duration::from_secs(10) {
            return l;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn all(c: &Captured) -> Vec<String> {
    c.lines(0).1
}

#[test]
fn sh_tokens_comment_string_var() {
    let line = r#"echo "$HOME" # x"#;
    let t = tokens(Lang::Sh, line);
    let has = |k: Tok, s: &str| t.iter().any(|(tk, r)| *tk == k && &line[r.clone()] == s);
    assert!(has(Tok::Keyword, "echo"));
    assert!(has(Tok::String, "\"$HOME\""));
    assert!(has(Tok::Comment, "# x"));
    let mut end = 0;
    for (_, r) in &t {
        assert!(r.start >= end && r.end <= line.len());
        end = r.end;
    }
    let v = tokens(Lang::Sh, "x=$FOO ${BAR}");
    assert!(v.iter().any(|(k, _)| *k == Tok::Variable));
}

#[test]
fn ini_section_key() {
    let t = tokens(Lang::Ini, "[main]");
    assert_eq!(t, vec![(Tok::Section, 0..6)]);
    let line = "name = 42";
    let t = tokens(Lang::Ini, line);
    assert!(t
        .iter()
        .any(|(k, r)| *k == Tok::Key && &line[r.clone()] == "name"));
    assert!(t
        .iter()
        .any(|(k, r)| *k == Tok::Number && &line[r.clone()] == "42"));
    let t = tokens(Lang::Ini, "; note");
    assert_eq!(t[0].0, Tok::Comment);
    let t = tokens(Lang::M3u, "#EXTINF:1,x");
    assert_eq!(t[0].0, Tok::Comment);
}

#[test]
fn shebang_selects_sh() {
    assert_eq!(lang_of("run", "#!/bin/bash"), Lang::Sh);
    assert_eq!(lang_of("run", "#!/usr/bin/env sh"), Lang::Sh);
    assert_eq!(lang_of("a.ini", "#!/bin/sh"), Lang::Sh);
    assert_eq!(lang_of("a.sh", ""), Lang::Sh);
    assert_eq!(lang_of("a.ini", "[x]"), Lang::Ini);
    assert_eq!(lang_of("a.m3u8", ""), Lang::M3u);
    assert_eq!(lang_of("a.txt", "hello"), Lang::Plain);
}

#[test]
fn captured_merges_stdout_stderr() {
    let d = tempfile::tempdir().unwrap();
    let p = script(
        d.path(),
        "a.sh",
        "echo one\necho two >&2\necho three\npwd\nread x; echo stdin-$x\n",
    );
    let c = Captured::start(&p).unwrap();
    assert_eq!(wait_done(&c), RunStatus::Exited(0));
    let l = wait_lines(&c, 5);
    assert_eq!(&l[..3], ["one", "two", "three"]);
    let cwd = fs::canonicalize(d.path()).unwrap();
    assert_eq!(l[3], cwd.to_str().unwrap());
    assert_eq!(l[4], "stdin-");
}

#[test]
fn captured_exit_code_and_non_utf8() {
    let d = tempfile::tempdir().unwrap();
    let p = script(d.path(), "b.sh", "printf 'a\\377b\\n'; exit 7\n");
    let c = Captured::start(&p).unwrap();
    assert_eq!(wait_done(&c), RunStatus::Exited(7));
    assert_eq!(wait_lines(&c, 1), vec!["a\u{fffd}b".to_string()]);
}

#[test]
fn captured_ring_drops_oldest() {
    let d = tempfile::tempdir().unwrap();
    let p = script(
        d.path(),
        "big.sh",
        "i=0; while [ $i -lt 16384 ]; do echo \"line $i 0123456789012345678901234567890123456789012345678901234567890123\"; i=$((i+1)); done\n",
    );
    let c = Captured::start(&p).unwrap();
    assert_eq!(wait_done(&c), RunStatus::Exited(0));
    wait_lines(&c, 16384);
    let (first, lines) = c.lines(0);
    assert!(first > 0, "oldest lines must be dropped");
    assert!(lines.last().unwrap().starts_with("line 16383 "));
    let bytes: usize = lines.iter().map(|l| l.len() + 1).sum();
    assert!(bytes <= 256 * 1024, "ring over bound: {bytes}");
    assert_eq!(first + lines.len(), 16384);
    let (f2, tail) = c.lines(first + lines.len() - 2);
    assert_eq!(f2, first);
    assert_eq!(tail.len(), 2);
}

fn group_gone(pgid: i32) -> bool {
    unsafe { libc::kill(-pgid, 0) == -1 && *libc::__errno_location() == libc::ESRCH }
}

fn wait_group_gone(pgid: i32, secs: u64) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs) {
        if group_gone(pgid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    group_gone(pgid)
}

fn wait_output(c: &Captured) {
    let t = Instant::now();
    while all(c).is_empty() && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn captured_stop_kills_group() {
    let d = tempfile::tempdir().unwrap();
    let p = script(d.path(), "s.sh", "sleep 100 &\necho started\nwait\n");
    let c = Captured::start(&p).unwrap();
    wait_output(&c);
    let pgid = c.pid() as i32;
    assert!(!group_gone(pgid));
    let t = Instant::now();
    c.stop();
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "stop must not block"
    );
    assert!(wait_group_gone(pgid, 2), "group still alive");
    assert_eq!(wait_done(&c), RunStatus::Stopped);
}

#[test]
fn captured_stop_sigkill_after_grace() {
    let d = tempfile::tempdir().unwrap();
    let p = script(
        d.path(),
        "t.sh",
        "trap '' TERM\necho ready\nwhile true; do sleep 1; done\n",
    );
    let c = Captured::start(&p).unwrap();
    wait_output(&c);
    let pgid = c.pid() as i32;
    c.stop();
    assert!(
        !wait_group_gone(pgid, 1),
        "should survive SIGTERM during the grace period"
    );
    assert!(wait_group_gone(pgid, 5), "SIGKILL must follow");
}

#[test]
fn captured_drop_stops_child() {
    let d = tempfile::tempdir().unwrap();
    let p = script(d.path(), "d.sh", "sleep 100 &\necho up\nwait\n");
    let c = Captured::start(&p).unwrap();
    let pgid = c.pid() as i32;
    wait_output(&c);
    drop(c);
    assert!(wait_group_gone(pgid, 5));
}

#[test]
fn ansi_stripped() {
    let d = tempfile::tempdir().unwrap();
    let p = script(
        d.path(),
        "c.sh",
        "printf '\\033[31mred\\033[0m plain \\033[1;32mgreen\\033[K\\n'\n",
    );
    let c = Captured::start(&p).unwrap();
    assert_eq!(wait_done(&c), RunStatus::Exited(0));
    assert_eq!(wait_lines(&c, 1), vec!["red plain green".to_string()]);
}

#[test]
fn crlf_lines_survive() {
    let d = tempfile::tempdir().unwrap();
    let p = script(
        d.path(),
        "w.sh",
        "printf 'a\\r\\nb\\r\\n'\nprintf 'x\\ry\\n'\n",
    );
    let c = Captured::start(&p).unwrap();
    assert_eq!(wait_done(&c), RunStatus::Exited(0));
    assert_eq!(wait_lines(&c, 3), vec!["a", "b", "y"]);
}
