//! The user's stations (F085): `.pls`, `.asx`, `.m3u` and `.m3u8` files
//! in `/storage/roms/radios` (the PC share), one station per http(s) URL,
//! as KPlayer's `radio_read_user_folder` (`radios_usuario/`). The name is
//! the entry's own title when the file gives one (`TitleN=`, `#EXTINF`,
//! `<title>`), else KPlayer's: the file name, "(n)" from the second URL.
use super::{clean_text, stream_url, Station, MAX_STATIONS};
use quick_xml::events::Event;
use std::fs::File;
use std::path::Path;

/// The largest station file read; bigger ones are skipped.
pub const USER_FILE_MAX: u64 = 64 * 1024;
/// The user's stations folder.
pub const DIR: &str = "/storage/roms/radios";

/// The stations of every station file in `dir` (files in name order), at
/// most [`MAX_STATIONS`]; codec "STREAM", tags the folder's name. A
/// missing folder, a file that is not regular, empty or over
/// [`USER_FILE_MAX`] gives nothing.
pub fn load_dir(dir: &Path) -> Vec<Station> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let tags = dir
        .file_name()
        .map(|n| clean_text(&n.to_string_lossy()))
        .unwrap_or_default();
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| kind(p).is_some())
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        if out.len() >= MAX_STATIONS {
            break;
        }
        let Some(text) = read(&path) else {
            continue;
        };
        let stem = path
            .file_stem()
            .map(|s| clean_text(&s.to_string_lossy()))
            .unwrap_or_default();
        let entries = match kind(&path) {
            Some(Kind::Pls) => pls(&text),
            Some(Kind::Asx) => asx(&text),
            _ => m3u(&text),
        };
        let stations = entries
            .into_iter()
            .filter_map(|(title, url)| Some((title, stream_url(&url)?)))
            .enumerate()
            .map(|(i, (title, url))| Station {
                uuid: None,
                name: title
                    .map(|t| clean_text(&t))
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| numbered(&stem, i + 1)),
                url,
                tags: tags.clone(),
                country: String::new(),
                codec: "STREAM".into(),
                bitrate: 0,
                favicon: None,
            });
        out.extend(stations.take(MAX_STATIONS - out.len()));
    }
    out
}

/// KPlayer's name for the n-th station of a file without titles.
fn numbered(stem: &str, n: usize) -> String {
    let stem: String = stem.chars().take(100).collect();
    if n == 1 {
        stem
    } else {
        format!("{stem} ({n})")
    }
}

enum Kind {
    Pls,
    Asx,
    M3u,
}

fn kind(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "pls" => Some(Kind::Pls),
        "asx" => Some(Kind::Asx),
        "m3u" | "m3u8" => Some(Kind::M3u),
        _ => None,
    }
}

fn read(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let bytes = archr_io::read_bounded(&file, USER_FILE_MAX).ok()?;
    (!bytes.is_empty()).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// `FileN=` with its `TitleN=`, in the order of the `File` lines.
pub(crate) fn pls(text: &str) -> Vec<(Option<String>, String)> {
    let mut files: Vec<(String, String)> = Vec::new();
    let mut titles: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if let Some(n) = key.strip_prefix("file") {
            files.push((n.to_owned(), value.trim().to_owned()));
        } else if let Some(n) = key.strip_prefix("title") {
            titles.push((n.to_owned(), value.trim().to_owned()));
        }
    }
    files
        .into_iter()
        .map(|(n, url)| {
            let title = titles.iter().find(|(m, _)| *m == n).map(|(_, t)| t.clone());
            (title, url)
        })
        .collect()
}

/// Each URL line, with the `#EXTINF` title before it; comments skipped.
pub(crate) fn m3u(text: &str) -> Vec<(Option<String>, String)> {
    let mut out = Vec::new();
    let mut title = None;
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            // The title follows the first comma outside quotes.
            let mut quoted = false;
            let comma = info.char_indices().find(|&(_, c)| {
                quoted ^= c == '"';
                c == ',' && !quoted
            });
            title = comma.map(|(i, _)| info[i + 1..].to_owned());
        } else if line.starts_with('#') || line.is_empty() {
            continue;
        } else {
            out.push((title.take(), line.to_owned()));
        }
    }
    out
}

/// Each `<entry>`'s `<ref href>`, with the entry's `<title>`. Tag and
/// attribute names in any case, as ASX files come.
fn asx(text: &str) -> Vec<(Option<String>, String)> {
    let mut reader = quick_xml::Reader::from_str(text);
    let mut out = Vec::new();
    let mut in_entry = false;
    let mut in_title = false;
    let mut title: Option<String> = None;
    let mut refs: Vec<String> = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let name = e.name().as_ref().to_ascii_lowercase();
                match name.as_slice() {
                    b"entry" => {
                        in_entry = true;
                        title = None;
                        refs.clear();
                    }
                    b"title" if in_entry => in_title = true,
                    b"ref" if in_entry => {
                        let href = e.attributes().flatten().find_map(|a| {
                            if !a.key.as_ref().eq_ignore_ascii_case(b"href") {
                                return None;
                            }
                            a.unescape_value().ok().map(|v| v.into_owned())
                        });
                        refs.extend(href);
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) if in_title => {
                if let Ok(t) = t.unescape() {
                    title.get_or_insert_with(String::new).push_str(&t);
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref().to_ascii_lowercase().as_slice() {
                b"title" => in_title = false,
                b"entry" => {
                    in_entry = false;
                    // An entry's refs are fallbacks of one stream: the first.
                    if let Some(url) = refs.drain(..).next() {
                        out.push((title.take(), url));
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}
