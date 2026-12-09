//! Lyrics (F034, F037): `.lrc` with several stamps per line and
//! `[offset:]`, the current line, plain lyrics, and lyrics in Latin-1 and
//! UTF-16 (a `.lrc` beside the file and an embedded USLT frame).
use archr_player::library::lrc::{current_line, find_lyrics, parse_lrc, Lyrics, MAX_LRC_BYTES};
use std::fs;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn texts(l: &Lyrics) -> Vec<(Option<u32>, &str)> {
    l.lines.iter().map(|(t, s)| (*t, s.as_str())).collect()
}

#[test]
fn multi_stamp_line_appears_twice() {
    let l = parse_lrc(
        "[ti:Song]\n[ar:Someone]\n[00:01.00]One\n[00:05.50][00:20.25]Chorus\n[00:10.123]Two\r\n[01:02:50]Three\n",
    );
    assert_eq!(
        texts(&l),
        vec![
            (Some(1_000), "One"),
            (Some(5_500), "Chorus"),
            (Some(10_123), "Two"),
            (Some(20_250), "Chorus"),
            (Some(62_500), "Three"),
        ]
    );
}

#[test]
fn offset_shifts_times() {
    // A positive offset shows the lines sooner (LRC convention).
    let l = parse_lrc("[offset:+500]\n[00:01.00]A\n[00:00.20]B\n");
    assert_eq!(texts(&l), vec![(Some(0), "B"), (Some(500), "A")]);
    let l = parse_lrc("[offset:-250]\n[00:01.00]A\n");
    assert_eq!(texts(&l), vec![(Some(1_250), "A")]);
    // A broken offset is ignored.
    let l = parse_lrc("[offset:soon]\n[00:01.00]A\n");
    assert_eq!(texts(&l), vec![(Some(1_000), "A")]);
}

#[test]
fn current_line_at_boundaries() {
    let l = parse_lrc("[00:01.00]A\n[00:02.00]B\n[00:03.00]C\n");
    assert_eq!(current_line(&l, 0), None);
    assert_eq!(current_line(&l, 999), None);
    assert_eq!(current_line(&l, 1_000), Some(0));
    assert_eq!(current_line(&l, 1_999), Some(0));
    assert_eq!(current_line(&l, 2_000), Some(1));
    assert_eq!(current_line(&l, 3_000), Some(2));
    assert_eq!(current_line(&l, u32::MAX), Some(2));
    assert_eq!(current_line(&Lyrics { lines: Vec::new() }, 5), None);
    // Plain lyrics have no current line: they scroll by hand.
    assert_eq!(current_line(&parse_lrc("la la\nla"), 5_000), None);
}

#[test]
fn plain_text_has_no_times() {
    let l = parse_lrc("\u{feff}First line\n\nSecond [not a stamp]\n");
    assert_eq!(
        texts(&l),
        vec![
            (None, "First line"),
            (None, ""),
            (None, "Second [not a stamp]")
        ]
    );
    assert!(parse_lrc("").lines.is_empty());
}

/// An ID3v2.3 tag with one USLT frame, before the fixture's MP3 frames.
fn mp3_with_uslt(dir: &Path, name: &str, encoding: u8, text: &[u8]) -> PathBuf {
    let mut body = vec![encoding];
    body.extend_from_slice(b"por");
    match encoding {
        0 | 3 => body.push(0),
        _ => body.extend_from_slice(&[0xff, 0xfe, 0, 0]),
    }
    body.extend_from_slice(text);
    let mut tag = b"USLT".to_vec();
    tag.extend_from_slice(&(body.len() as u32).to_be_bytes());
    tag.extend_from_slice(&[0, 0]);
    tag.extend_from_slice(&body);
    let n = tag.len();
    let mut file = b"ID3\x03\x00\x00".to_vec();
    file.extend_from_slice(&[
        (n >> 21) as u8 & 0x7f,
        (n >> 14) as u8 & 0x7f,
        (n >> 7) as u8 & 0x7f,
        n as u8 & 0x7f,
    ]);
    file.extend_from_slice(&tag);
    file.extend_from_slice(&fs::read(fixtures().join("id3v1.mp3")).unwrap());
    let path = dir.join(name);
    fs::write(&path, file).unwrap();
    path
}

fn utf16le(s: &str, bom: bool) -> Vec<u8> {
    let mut out = if bom { vec![0xff, 0xfe] } else { Vec::new() };
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

#[test]
fn latin1_and_utf16_lyrics_decoded() {
    let t = tempfile::tempdir().unwrap();
    let words = "Canção do mar\nÁgua";
    let latin1: Vec<u8> = words.chars().map(|c| c as u32 as u8).collect();

    // Embedded USLT, Latin-1 and UTF-16.
    let a = mp3_with_uslt(t.path(), "a.mp3", 0, &latin1);
    let b = mp3_with_uslt(t.path(), "b.mp3", 1, &utf16le(words, true));
    for path in [&a, &b] {
        let l = find_lyrics(path).unwrap_or_else(|| panic!("{}", path.display()));
        assert_eq!(
            texts(&l),
            vec![(None, "Canção do mar"), (None, "Água")],
            "{}",
            path.display()
        );
    }

    // A .lrc beside the file wins over the embedded lyrics: Latin-1 (not
    // UTF-8), then UTF-16 with its byte order mark.
    let lrc = "[00:01.00]Canção\n[00:02.00]Água\n";
    let want = vec![(Some(1_000), "Canção"), (Some(2_000), "Água")];
    fs::write(
        t.path().join("a.lrc"),
        lrc.chars().map(|c| c as u32 as u8).collect::<Vec<u8>>(),
    )
    .unwrap();
    assert_eq!(texts(&find_lyrics(&a).unwrap()), want);
    fs::write(t.path().join("b.lrc"), utf16le(lrc, true)).unwrap();
    assert_eq!(texts(&find_lyrics(&b).unwrap()), want);
    let mut be = vec![0xfe, 0xff];
    for u in lrc.encode_utf16() {
        be.extend_from_slice(&u.to_be_bytes());
    }
    let c = t.path().join("c.flac");
    fs::copy(fixtures().join("tagged.flac"), &c).unwrap();
    fs::write(t.path().join("c.lrc"), be).unwrap();
    assert_eq!(texts(&find_lyrics(&c).unwrap()), want);

    // No lyrics anywhere: nothing; a .lrc past the cap is not read.
    let d = t.path().join("d.flac");
    fs::copy(fixtures().join("tagged.flac"), &d).unwrap();
    assert!(find_lyrics(&d).is_none());
    let mut huge = b"[00:01.00]x\n".to_vec();
    huge.resize(MAX_LRC_BYTES + 1, b' ');
    fs::write(t.path().join("d.lrc"), huge).unwrap();
    assert!(find_lyrics(&d).is_none());
}
