//! Lyrics (F034, F037): `.lrc` beside the file (several stamps on one
//! line, `[offset:]`), else the embedded lyrics (ID3v2 USLT/ULT, Vorbis
//! LYRICS, MP4 ©lyr). Lyrics without stamps are "plain": they scroll by
//! hand and have no current line.
use super::tags;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// A `.lrc` bigger than this is not read (a long song's lyrics are a few
/// KB).
pub const MAX_LRC_BYTES: usize = 512 * 1024;
/// Lines kept of one song's lyrics.
pub const MAX_LINES: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lyrics {
    /// Milliseconds and text, in time order; None for plain lyrics.
    pub lines: Vec<(Option<u32>, String)>,
}

impl Lyrics {
    /// Whether the lines have times (a current line to highlight).
    pub fn timed(&self) -> bool {
        self.lines.first().is_some_and(|l| l.0.is_some())
    }
}

/// Parses LRC: `[mm:ss]`, `[mm:ss.xx]`, `[mm:ss.xxx]` and `[mm:ss:xx]`
/// stamps, several before one text; `[offset:+/-ms]` (positive shows the
/// lines sooner); other `[key:value]` lines are skipped. Text with no stamp
/// at all is plain lyrics, kept line by line.
pub fn parse_lrc(text: &str) -> Lyrics {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut timed: Vec<(u32, String)> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    let mut offset: i64 = 0;
    let mut stamps: Vec<u32> = Vec::new();
    for line in text.lines() {
        if timed.len() >= MAX_LINES {
            break;
        }
        let mut rest = line.trim_start();
        stamps.clear();
        let mut meta = false;
        while let Some(body) = rest.strip_prefix('[') {
            let Some(close) = body.find(']') else {
                break;
            };
            let tag = &body[..close];
            if let Some(ms) = stamp(tag) {
                stamps.push(ms);
            } else if let Some((key, value)) = meta_tag(tag) {
                if key.eq_ignore_ascii_case("offset") {
                    offset = value.trim().parse().unwrap_or(offset);
                }
                meta = true;
            } else {
                break;
            }
            rest = &body[close + 1..];
        }
        let words = rest.trim();
        if !stamps.is_empty() {
            for &ms in &stamps {
                timed.push((ms, words.to_string()));
            }
        } else if !(meta && words.is_empty()) && plain.len() < MAX_LINES {
            plain.push(line.trim().to_string());
        }
    }
    if !timed.is_empty() {
        let shift = |ms: u32| (i64::from(ms) - offset).clamp(0, i64::from(u32::MAX)) as u32;
        // Stable: lines with one time keep the file's order.
        timed.sort_by_key(|l| l.0);
        timed.truncate(MAX_LINES);
        return Lyrics {
            lines: timed
                .into_iter()
                .map(|(ms, s)| (Some(shift(ms)), s))
                .collect(),
        };
    }
    while plain.last().is_some_and(|l| l.is_empty()) {
        plain.pop();
    }
    let first = plain
        .iter()
        .position(|l| !l.is_empty())
        .unwrap_or(plain.len());
    Lyrics {
        lines: plain.into_iter().skip(first).map(|s| (None, s)).collect(),
    }
}

/// `mm:ss`, `mm:ss.f..` or `mm:ss:cc` in milliseconds.
fn stamp(tag: &str) -> Option<u32> {
    let (min, sec) = tag.split_once(':')?;
    let digits = |s: &str| !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(min) {
        return None;
    }
    let (whole, frac) = match sec.split_once(['.', ':']) {
        Some((w, f)) => (w, f),
        None => (sec, ""),
    };
    if !digits(whole) || whole.len() > 2 || !(frac.is_empty() || digits(frac)) {
        return None;
    }
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<u32>().ok()? * 100,
        2 => frac.parse::<u32>().ok()? * 10,
        _ => frac[..3].parse::<u32>().ok()?,
    };
    let m: u32 = min.parse().ok()?;
    let s: u32 = whole.parse().ok()?;
    Some(m * 60_000 + s * 1_000 + frac_ms)
}

/// `key:value` with a key of letters (ar, ti, al, by, offset, length, ...).
fn meta_tag(tag: &str) -> Option<(&str, &str)> {
    let (key, value) = tag.split_once(':')?;
    (!key.is_empty()
        && key.len() <= 16
        && key.bytes().all(|b| b.is_ascii_alphabetic() || b == b'#'))
    .then_some((key, value))
}

/// The line playing at `pos_ms`: the last one whose time has come. None
/// before the first line and for plain lyrics.
pub fn current_line(l: &Lyrics, pos_ms: u32) -> Option<usize> {
    if !l.timed() {
        return None;
    }
    let n = l
        .lines
        .partition_point(|(t, _)| t.unwrap_or(u32::MAX) <= pos_ms);
    n.checked_sub(1)
}

/// The lyrics of `audio`: `<name>.lrc` beside it, else the embedded ones.
pub fn find_lyrics(audio: &Path) -> Option<Lyrics> {
    let found = |l: Lyrics| (!l.lines.is_empty()).then_some(l);
    if let (Some(dir), Some(stem)) = (audio.parent(), audio.file_stem()) {
        for ext in ["lrc", "LRC"] {
            let mut name = stem.to_os_string();
            name.push(".");
            name.push(ext);
            if let Some(text) = read_text(&dir.join(name)) {
                if let Some(l) = found(parse_lrc(&text)) {
                    return Some(l);
                }
            }
        }
    }
    tags::read_lyrics(audio).and_then(|text| found(parse_lrc(&text)))
}

/// A text file of at most [`MAX_LRC_BYTES`], decoded.
fn read_text(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_LRC_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_LRC_BYTES {
        log::debug!("lyrics {}: over {MAX_LRC_BYTES} bytes", path.display());
        return None;
    }
    Some(decode_text(&bytes))
}

/// UTF-8 (with or without its mark), UTF-16 with its byte order mark,
/// and Latin-1 for the rest (old players wrote it).
pub fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |b: &[u8], be: bool| {
        let units = b.chunks_exact(2).map(|c| {
            if be {
                u16::from_be_bytes([c[0], c[1]])
            } else {
                u16::from_le_bytes([c[0], c[1]])
            }
        });
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, false),
        [0xfe, 0xff, rest @ ..] => utf16(rest, true),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
        },
    }
}
