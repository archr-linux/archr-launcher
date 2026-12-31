//! Reading: what is in a folder, a file (whole or a part of it), several as
//! one zip.
use crate::app::{App, Pause};
use crate::http::{Content, Request, Response};
use crate::places::{places, resolve, space, Refused};
use crate::upload;
use crate::zip::Zip;
use archr_files::files::{natural_cmp, ops, trash};
use serde_json::json;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A folder shows this many entries, at most.
const MOST: usize = 20_000;

pub(crate) fn refused(why: Refused) -> Response {
    match why {
        Refused::Missing => Response::error(404, "missing"),
        Refused::Outside => Response::error(403, "outside"),
        Refused::Protected => Response::error(403, "protected"),
        Refused::Io => Response::error(500, "io"),
    }
}

pub(crate) fn advanced(r: &Request) -> bool {
    r.arg("advanced").as_deref() == Some("1")
}

pub fn list_places(app: &App, r: &Request) -> Response {
    let all: Vec<_> = places(app, advanced(r))
        .iter()
        .map(|p| {
            let (free, total) = space(p);
            json!({ "id": p.id, "free": free, "total": total })
        })
        .collect();
    Response::json(&json!({ "places": all }))
}

struct Entry {
    name: String,
    dir: bool,
    size: u64,
    modified: u64,
}

pub fn list(app: &App, r: &Request) -> Response {
    let advanced = advanced(r);
    let (Some(place), rel) = (r.arg("place"), r.arg("path").unwrap_or_default()) else {
        return Response::error(400, "request");
    };
    let dir = match resolve(app, &place, &rel, advanced) {
        Ok(p) => p,
        Err(e) => return refused(e),
    };
    let read = match fs::read_dir(&dir) {
        Ok(d) => d,
        Err(_) if !dir.is_dir() => return refused(Refused::Missing),
        Err(_) => return refused(Refused::Io),
    };
    let (mut entries, mut truncated) = (Vec::new(), false);
    let quiet = app.pause().playing();
    for e in read.flatten() {
        // A name that is not UTF-8 cannot come back from the page.
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') && !quiet {
            upload::sweep(app, &e.path());
            ops::sweep_stale_temp(&e.path());
        }
        if name == trash::DIR || (name.starts_with('.') && !advanced) {
            continue;
        }
        if entries.len() == MOST {
            truncated = true;
            break;
        }
        let Ok(meta) = fs::metadata(e.path()).or_else(|_| e.metadata()) else {
            continue;
        };
        entries.push(Entry {
            dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: unix(meta.modified().ok()),
            name,
        });
    }
    entries.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    let entries: Vec<_> = entries
        .into_iter()
        .map(|e| json!({ "name": e.name, "dir": e.dir, "size": e.size, "modified": e.modified }))
        .collect();
    Response::json(&json!({ "entries": entries, "truncated": truncated }))
}

fn unix(t: Option<SystemTime>) -> u64 {
    t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// A file on its way to a browser; it waits while a game is open.
struct Paced {
    file: io::Take<File>,
    pause: Pause,
}

impl Read for Paced {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.pause.wait()?;
        self.file.read(out)
    }
}

pub fn get(app: &App, r: &Request) -> Response {
    if app.pause().playing() {
        return Response::error(409, "paused");
    }
    let (Some(place), Some(rel)) = (r.arg("place"), r.arg("path")) else {
        return Response::error(400, "request");
    };
    let path = match resolve(app, &place, &rel, advanced(r)) {
        Ok(p) => p,
        Err(e) => return refused(e),
    };
    let opened = File::open(&path).and_then(|f| f.metadata().map(|m| (f, m)));
    let (mut file, meta) = match opened {
        Ok(o) if o.1.is_file() => o,
        Ok(_) => return refused(Refused::Missing),
        Err(_) => return refused(Refused::Io),
    };
    let size = meta.len();
    let (from, len, code) = match r.header("range").and_then(|v| range(v, size)) {
        None => (0, size, 200),
        Some(Some((from, len))) => (from, len, 206),
        Some(None) => {
            return Response::error(416, "range").with("Content-Range", format!("bytes */{size}"))
        }
    };
    if from > 0 && file.seek(SeekFrom::Start(from)).is_err() {
        return refused(Refused::Io);
    }
    let body = Paced {
        file: file.take(len),
        pause: app.pause().clone(),
    };
    // The name the page showed, not the one behind a link.
    let name = Path::new(&rel)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = Response::new(
        code,
        "application/octet-stream",
        Content::Stream(Box::new(body), Some(len)),
    )
    .with("Content-Disposition", attachment(&name))
    .with("Accept-Ranges", "bytes");
    if code == 206 {
        out = out.with(
            "Content-Range",
            format!("bytes {from}-{}/{size}", from + len - 1),
        );
    }
    out
}

/// None: no range this server knows, the whole file is sent. `Some(None)`:
/// past the end. Else (first byte, how many).
fn range(header: &str, size: u64) -> Option<Option<(u64, u64)>> {
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    let number = |s: &str| {
        (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())).then(|| s.parse::<u64>().ok())?
    };
    let (from, to) = match (number(a), number(b)) {
        (Some(from), Some(to)) if to >= from => (from, to),
        (Some(from), None) if b.is_empty() => (from, u64::MAX),
        (None, Some(last)) if a.is_empty() && last > 0 => (size.saturating_sub(last), u64::MAX),
        _ => return None,
    };
    Some((from < size).then(|| (from, to.min(size - 1) - from + 1)))
}

/// Always saved, never shown: a page on the card must not run as the
/// panel's own.
fn attachment(name: &str) -> String {
    let mut o = String::from("attachment; filename*=UTF-8''");
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            o.push(b as char);
        } else {
            o += &format!("%{b:02X}");
        }
    }
    o
}

pub fn zip(app: &App, r: &Request) -> Response {
    if app.pause().playing() {
        return Response::error(409, "paused");
    }
    let (Some(place), chosen) = (r.arg("place"), r.args("path")) else {
        return Response::error(400, "request");
    };
    if chosen.is_empty() {
        return Response::error(400, "request");
    }
    let mut paths = Vec::new();
    for rel in &chosen {
        match resolve(app, &place, rel, advanced(r)) {
            Ok(p) => {
                let name = Path::new(rel)
                    .file_name()
                    .map_or_else(|| place.clone(), |n| n.to_string_lossy().into_owned());
                paths.push((name, p));
            }
            Err(e) => return refused(e),
        }
    }
    let name = match &paths[..] {
        [(one, _)] => format!("{one}.zip"),
        _ => {
            let parent = Path::new(&chosen[0]).parent().and_then(Path::file_name);
            format!(
                "{}.zip",
                parent.map_or(place.into(), |p| p.to_string_lossy())
            )
        }
    };
    let pause = app.pause().clone();
    let write = move |out: &mut dyn Write| {
        let mut z = Zip::new(out);
        for (name, path) in &paths {
            add(&mut z, name, path, &pause, 0)?;
        }
        z.finish().map(|_| ())
    };
    Response::new(200, "application/zip", Content::Write(Box::new(write)))
        .with("Content-Disposition", attachment(&name))
}

/// `path` under the name `name`. Links inside a folder are left out: they
/// may lead anywhere.
fn add<W: Write>(
    z: &mut Zip<W>,
    name: &str,
    path: &Path,
    pause: &Pause,
    depth: usize,
) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        z.folder(&format!("{name}/"), meta.modified().ok())?;
        let mut inside: Vec<PathBuf> = fs::read_dir(path)?.flatten().map(|e| e.path()).collect();
        inside.sort();
        for p in inside {
            if let Some(n) = p
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| *n != trash::DIR && depth < 32)
            {
                add(z, &format!("{name}/{n}"), &p, pause, depth + 1)?;
            }
        }
    } else if meta.is_file() {
        let file = Paced {
            file: File::open(path)?.take(u64::MAX),
            pause: pause.clone(),
        };
        z.file(name, meta.len(), meta.modified().ok(), file)?;
    }
    Ok(())
}
