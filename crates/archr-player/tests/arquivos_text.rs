//! Arquivos editor buffer (Task 9): encodings, line endings, undo, find,
//! atomic save.

use archr_player::files::text::{Buffer, Dir, Encoding, Eol, LoadError, Pos, SaveError, MAX_FILE};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, SystemTime};

fn p(line: usize, col: usize) -> Pos {
    Pos { line, col }
}

fn load_bytes(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf, Buffer) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    fs::write(&path, bytes).unwrap();
    let b = Buffer::load(&path).unwrap();
    (dir, path, b)
}

#[test]
fn utf8_bom_roundtrip_byte_exact() {
    let src = b"\xEF\xBB\xBFol\xC3\xA1\nmundo\n";
    let (_d, path, mut b) = load_bytes(src);
    assert_eq!(b.encoding(), Encoding::Utf8Bom);
    assert_eq!(b.line(0), "olá");
    b.save(&path, false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), src);
}

#[test]
fn cp1252_roundtrip_byte_exact() {
    let (_d, path, mut b) = load_bytes(b"caf\xe9\n");
    assert_eq!(b.encoding(), Encoding::Cp1252);
    assert_eq!(b.line(0), "café");
    b.save(&path, false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"caf\xe9\n");
}

#[test]
fn cp1252_undefined_bytes_roundtrip() {
    let src: Vec<u8> = (0x80u8..=0xFF).chain(*b"\n").collect();
    let (_d, path, mut b) = load_bytes(&src);
    assert_eq!(b.encoding(), Encoding::Cp1252);
    b.save(&path, false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), src);
}

#[test]
fn cp1252_unencodable_char_moves_to_utf8() {
    let (_d, path, mut b) = load_bytes(b"caf\xe9\n");
    assert!(!b.encoding_changed());
    b.move_to(p(0, 4), false);
    b.insert("€"); // 1252 has the euro
    assert_eq!(b.encoding(), Encoding::Cp1252);
    b.insert("日");
    assert_eq!(b.encoding(), Encoding::Utf8);
    assert!(b.encoding_changed());
    b.save(&path, false).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "café€日\n");
}

#[test]
fn crlf_preserved() {
    let (_d, path, mut b) = load_bytes(b"a\r\nb\r\nc");
    assert_eq!(b.eol(), Eol::CrLf);
    assert_eq!(b.len(), 3);
    assert_eq!(b.line(1), "b");
    b.move_to(p(2, 1), false);
    b.insert("!");
    b.save(&path, false).unwrap();
    // final newline stays absent
    assert_eq!(fs::read(&path).unwrap(), b"a\r\nb\r\nc!");
}

#[test]
fn lf_final_newline_kept() {
    let (_d, path, mut b) = load_bytes(b"a\nb\n");
    assert_eq!(b.eol(), Eol::Lf);
    assert_eq!(b.len(), 2);
    b.save(&path, false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"a\nb\n");
}

#[test]
fn binary_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("b.bin");
    fs::write(&path, b"abc\0def").unwrap();
    assert!(matches!(Buffer::load(&path), Err(LoadError::Binary)));
}

#[test]
fn too_big_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big");
    let f = fs::File::create(&path).unwrap();
    f.set_len(3 << 20).unwrap();
    match Buffer::load(&path) {
        Err(LoadError::TooBig(n)) => assert_eq!(n, 3 << 20),
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert_eq!(MAX_FILE, 2 << 20);
}

#[test]
fn typing_groups_into_one_undo() {
    let mut b = Buffer::from_text("");
    for c in "hello".chars() {
        b.insert(&c.to_string());
    }
    assert_eq!(b.line(0), "hello");
    assert!(b.dirty());
    assert!(b.undo());
    assert_eq!(b.line(0), "");
    assert!(!b.undo());
    assert!(b.redo());
    assert_eq!(b.line(0), "hello");
    assert_eq!(b.cursor(), p(0, 5));
}

#[test]
fn cursor_jump_breaks_typing_group() {
    let mut b = Buffer::from_text("");
    b.insert("a");
    b.insert("b");
    b.move_to(p(0, 0), false);
    b.insert("c");
    assert_eq!(b.line(0), "cab");
    assert!(b.undo());
    assert_eq!(b.line(0), "ab");
    assert!(b.undo());
    assert_eq!(b.line(0), "");
}

#[test]
fn undo_cap_drops_oldest() {
    let mut b = Buffer::from_text("");
    for _ in 0..600 {
        b.newline();
    }
    assert_eq!(b.len(), 601);
    let mut n = 0;
    while b.undo() {
        n += 1;
    }
    assert_eq!(n, 500);
    assert_eq!(b.len(), 101);
}

#[test]
fn undo_cap_by_bytes() {
    let mut b = Buffer::from_text("");
    let big = "x".repeat(1 << 20);
    for _ in 0..6 {
        b.insert(&big);
        b.newline();
    }
    let mut n = 0;
    while b.undo() {
        n += 1;
    }
    assert_eq!(n, 7);
}

#[test]
fn selection_cut_and_paste() {
    let mut b = Buffer::from_text("one two three");
    b.move_to(p(0, 4), false);
    b.move_to(p(0, 7), true);
    assert_eq!(b.selection(), Some((p(0, 4), p(0, 7))));
    assert_eq!(b.selected_text(), "two");
    assert_eq!(b.cut(), "two");
    assert_eq!(b.line(0), "one  three");
    assert_eq!(b.selection(), None);
    b.insert("2");
    assert_eq!(b.line(0), "one 2 three");
    // typing over a selection replaces it
    b.select_all();
    b.insert("x\ny");
    assert_eq!(b.len(), 2);
    assert_eq!(b.line(1), "y");
    assert!(b.undo());
    assert_eq!(b.line(0), "one 2 three");
}

#[test]
fn reverse_selection_orders() {
    let mut b = Buffer::from_text("abcdef");
    b.move_to(p(0, 5), false);
    b.move_to(p(0, 2), true);
    assert_eq!(b.selection(), Some((p(0, 2), p(0, 5))));
    assert_eq!(b.selected_text(), "cde");
}

#[test]
fn multi_line_selection_and_backspace_join() {
    let mut b = Buffer::from_text("ab\ncd\nef");
    b.move_to(p(0, 1), false);
    b.move_to(p(2, 1), true);
    assert_eq!(b.selected_text(), "b\ncd\ne");
    b.backspace();
    assert_eq!(b.len(), 1);
    assert_eq!(b.line(0), "af");
    b.move_to(p(0, 1), false);
    b.newline();
    b.backspace();
    assert_eq!(b.len(), 1);
    b.delete();
    assert_eq!(b.line(0), "a");
}

#[test]
fn newline_keeps_indent() {
    let mut b = Buffer::from_text("\t  foo");
    b.move_to(p(0, 6), false);
    b.newline();
    assert_eq!(b.line(1), "\t  ");
    assert_eq!(b.cursor(), p(1, 3));
    // cursor inside the indentation only copies what is to its left
    let mut c = Buffer::from_text("    x");
    c.move_to(p(0, 2), false);
    c.newline();
    assert_eq!(c.line(0), "  ");
    assert_eq!(c.line(1), "  ".to_string() + "  x");
}

#[test]
fn find_case_insensitive_wraps() {
    let b = Buffer::from_text("Alpha beta\nBETA gamma\nalpha");
    assert_eq!(
        b.find("beta", p(0, 0), false, false),
        Some((p(0, 6), p(0, 10)))
    );
    assert_eq!(
        b.find("beta", p(0, 7), false, false),
        Some((p(1, 0), p(1, 4)))
    );
    // wraps past the end
    assert_eq!(
        b.find("beta", p(1, 1), false, false),
        Some((p(0, 6), p(0, 10)))
    );
    // case sensitive
    assert_eq!(
        b.find("beta", p(0, 7), true, false),
        Some((p(0, 6), p(0, 10)))
    );
    // backwards, wrapping
    assert_eq!(
        b.find("alpha", p(0, 0), false, true),
        Some((p(2, 0), p(2, 5)))
    );
    assert_eq!(
        b.find("alpha", p(2, 0), false, true),
        Some((p(0, 0), p(0, 5)))
    );
    assert_eq!(b.find("nope", p(0, 0), false, false), None);
    assert_eq!(b.find("", p(0, 0), false, false), None);
}

#[test]
fn replace_all_is_one_undo() {
    let mut b = Buffer::from_text("a b a\nA b a");
    assert_eq!(b.replace_all("a", "xx", false), 4);
    assert_eq!(b.line(0), "xx b xx");
    assert_eq!(b.line(1), "xx b xx");
    assert!(b.undo());
    assert_eq!(b.line(0), "a b a");
    assert_eq!(b.line(1), "A b a");
    assert!(!b.undo());
    assert_eq!(b.replace_all("zzz", "y", true), 0);
    assert!(!b.undo());
}

#[test]
fn step_and_goto() {
    let mut b = Buffer::from_text("hello world\nxy\nlonger line here");
    b.move_to(p(0, 11), false);
    b.step(Dir::Down, false);
    assert_eq!(b.cursor(), p(1, 2));
    b.step(Dir::Down, false);
    assert_eq!(b.cursor(), p(2, 11)); // sticky column
    b.step(Dir::Home, false);
    assert_eq!(b.cursor(), p(2, 0));
    b.step(Dir::WordRight, false);
    assert_eq!(b.cursor(), p(2, 7));
    b.step(Dir::WordLeft, true);
    assert_eq!(b.selection(), Some((p(2, 0), p(2, 7))));
    b.step(Dir::Left, false); // collapses to the start
    assert_eq!(b.cursor(), p(2, 0));
    b.step(Dir::Left, false);
    assert_eq!(b.cursor(), p(1, 2)); // wraps to previous line end
    b.step(Dir::PageDown, false);
    assert_eq!(b.cursor().line, 2);
    b.goto(0);
    assert_eq!(b.cursor(), p(0, 0));
    b.goto(99);
    assert_eq!(b.cursor().line, 2);
    b.select_line();
    assert_eq!(b.selected_text(), "longer line here");
}

#[test]
fn save_detects_change_on_disk() {
    let (_d, path, mut b) = load_bytes(b"one\n");
    b.insert("x");
    // someone else changes the file
    fs::write(&path, b"changed elsewhere\n").unwrap();
    let f = fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    drop(f);
    assert!(matches!(
        b.save(&path, false),
        Err(SaveError::ChangedOnDisk)
    ));
    assert_eq!(fs::read(&path).unwrap(), b"changed elsewhere\n");
    assert!(b.dirty());
    b.save(&path, true).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"xone\n");
    assert!(!b.dirty());
    // the stamp was refreshed: a plain save works again
    b.insert("y");
    b.save(&path, false).unwrap();
}

#[test]
fn save_missing_parent_fails_with_message() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Buffer::from_text("hi");
    b.insert("!");
    let path = dir.path().join("gone").join("a.txt");
    match b.save(&path, false) {
        Err(SaveError::Io(m)) => assert!(!m.is_empty()),
        other => panic!("{other:?}"),
    }
    assert!(b.dirty());
}

#[test]
fn save_new_file_and_no_temp_left() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.txt");
    let mut b = Buffer::from_text("hi\n");
    b.save(&path, false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"hi\n");
    let names: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn save_keeps_mode() {
    let (_d, path, b) = load_bytes(b"#!/bin/sh\n");
    drop(b);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    // chmod touches ctime only, but reload anyway to be independent of it
    let mut b = Buffer::load(&path).unwrap();
    b.insert("# ");
    b.save(&path, false).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o755
    );
}

#[test]
fn save_detects_deleted_file() {
    let (_d, path, mut b) = load_bytes(b"one\n");
    b.insert("x");
    fs::remove_file(&path).unwrap();
    assert!(matches!(
        b.save(&path, false),
        Err(SaveError::ChangedOnDisk)
    ));
    assert!(!path.exists());
    b.save(&path, true).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"xone\n");
}

#[test]
fn save_detects_mtime_only_change() {
    let (_d, path, mut b) = load_bytes(b"one\n");
    b.insert("x");
    let f = fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(3600))
        .unwrap();
    drop(f);
    assert_eq!(fs::read(&path).unwrap().len(), 4); // same size
    assert!(matches!(
        b.save(&path, false),
        Err(SaveError::ChangedOnDisk)
    ));
}

#[test]
fn lone_cr_at_end_roundtrips() {
    let (_d, path, mut b) = load_bytes(b"a\nb\r");
    assert_eq!(b.line(1), "b\r");
    b.save(&path, false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"a\nb\r");
    let (_d2, path2, mut c) = load_bytes(b"a\r\nb\r\n");
    assert_eq!(c.line(1), "b");
    c.save(&path2, false).unwrap();
    assert_eq!(fs::read(&path2).unwrap(), b"a\r\nb\r\n");
}

#[test]
fn dirty_follows_the_save_point() {
    let (_d, path, mut b) = load_bytes(b"one\n");
    assert!(!b.dirty());
    b.insert("x");
    assert!(b.dirty());
    assert!(b.undo());
    assert!(!b.dirty());
    assert!(b.redo());
    assert!(b.dirty());
    b.save(&path, false).unwrap();
    assert!(!b.dirty());
    b.insert("y"); // must not merge into the saved step
    assert!(b.dirty());
    assert!(b.undo());
    assert!(!b.dirty());
    assert_eq!(b.line(0), "xone");
    assert!(b.undo());
    assert!(b.dirty());
}

#[test]
fn undo_cap_holds_while_typing_merges() {
    let mut b = Buffer::from_text("");
    let big = "y".repeat(1 << 20);
    for _ in 0..5 {
        b.insert(&big);
        b.move_to(Pos { line: 0, col: 0 }, false);
    }
    let mut n = 0;
    while b.undo() {
        n += 1;
    }
    assert!(n <= 4, "{n}");
}

#[test]
fn save_keeps_new_file_umask_mode() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.txt");
    Buffer::from_text("x").save(&path, false).unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode & 0o600, 0o600);
    assert_eq!(mode & !0o666, 0);
}
