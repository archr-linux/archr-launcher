//! Files coming in. Each goes to `.<name>.part` beside its place and gets
//! its name only when whole; a cut one goes on from where it stopped, as
//! long as this process remembers whose part it is.
use crate::app::{lock, App};
use crate::files::{advanced, refused};
use crate::http::{Request, Response};
use crate::news::Changed;
use crate::places::{resolve, Refused};
use archr_files::upload::{place, safe_name};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// Left free on the card.
const RESERVE: u64 = 64 * 1024 * 1024;
/// The card gets what was written this often: little memory waits for it.
const SYNC_EVERY: u64 = 32 * 1024 * 1024;
const BLOCK: usize = 64 * 1024;
/// A part nobody touched for this long is swept.
const OLD: Duration = Duration::from_secs(24 * 3600);
/// A file name's most, on every file system of a card.
const NAME_MAX: usize = 255;

struct State {
    /// The connection that writes; a newer one of the same file takes over.
    turn: u64,
    received: u64,
    active: bool,
}

struct Upload {
    size: u64,
    /// The page's word for this very file (its date): another file of the
    /// same name and size must not go on from this one's part.
    stamp: String,
    state: Mutex<State>,
}

/// By part file.
#[derive(Default)]
pub struct Uploads(Mutex<HashMap<PathBuf, Arc<Upload>>>);

fn part_of(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!(".{name}.part"))
}

struct Target {
    dir: PathBuf,
    name: String,
    part: PathBuf,
}

/// Where a file called `name` goes. Never a folder that is not there.
fn target(
    app: &App,
    place: &str,
    path: &str,
    name: &str,
    advanced: bool,
) -> Result<Target, Response> {
    let dir = resolve(app, place, path, advanced).map_err(refused)?;
    if !dir.is_dir() {
        return Err(refused(Refused::Missing));
    }
    let name = safe_name(name)
        .filter(|n| n.len() + ".".len() + ".part".len() <= NAME_MAX)
        .ok_or_else(|| Response::error(400, "name"))?;
    let part = part_of(&dir, &name);
    Ok(Target { dir, name, part })
}

fn from_query(app: &App, r: &Request) -> Result<(Target, u64, String), Response> {
    let bad = || Response::error(400, "request");
    let arg = |n: &str| r.arg(n).ok_or_else(bad);
    let (size, stamp) = (arg("size")?.parse().map_err(|_| bad())?, arg("stamp")?);
    if stamp.len() > 64 {
        return Err(bad());
    }
    let t = target(
        app,
        &arg("place")?,
        &arg("path")?,
        &arg("name")?,
        advanced(r),
    )?;
    Ok((t, size, stamp))
}

/// `GET /api/put`: how much of this file is here already.
pub fn ask(app: &App, r: &Request) -> Response {
    let (t, size, stamp) = match from_query(app, r) {
        Ok(q) => q,
        Err(e) => return e,
    };
    let all = lock(&app.uploads().0);
    let mine = all
        .get(&t.part)
        .filter(|u| u.size == size && u.stamp == stamp && t.part.exists());
    let received = mine.map_or(0, |u| lock(&u.state).received);
    Response::json(&json!({ "received": received, "paused": app.pause().playing() }))
}

/// `PUT /api/put`: the file from `offset` to its end.
pub fn put(app: &App, r: &mut Request) -> Response {
    if app.pause().playing() {
        return Response::error(409, "paused");
    }
    let (t, size, stamp) = match from_query(app, r) {
        Ok(q) => q,
        Err(e) => return e,
    };
    let offset = r.arg("offset").and_then(|o| o.parse::<u64>().ok());
    let Some(offset) = offset.filter(|o| o.checked_add(r.body.declared()) == Some(size)) else {
        return Response::error(400, "request");
    };
    let (upload, turn, file) = match begin(app, &t, size, stamp, offset) {
        Ok(b) => b,
        Err(e) => return e,
    };
    match receive(app, r, &upload, turn, &file) {
        Ok(()) => finish(app, &t, &upload, turn, &file),
        Err(Cut::Browser) => {
            let mut s = lock(&upload.state);
            if s.turn == turn {
                s.active = false;
            }
            Response::error(400, "cut")
        }
        Err(Cut::Card(e)) => {
            forget(app, &t.part, &upload, turn);
            card(&e)
        }
    }
}

fn card(e: &io::Error) -> Response {
    match e.raw_os_error() {
        Some(libc::ENOSPC | libc::EDQUOT) => Response::error(507, "no_space"),
        Some(libc::EFBIG) => Response::error(413, "too_big"),
        Some(libc::ENAMETOOLONG | libc::EINVAL) => Response::error(400, "name"),
        Some(libc::ENODEV | libc::ENXIO | libc::EIO) => Response::error(500, "removed"),
        _ => {
            log::warn!("panel: upload: {e}");
            Response::error(500, "io")
        }
    }
}

fn offset_is(received: u64) -> Response {
    let mut r = Response::json(&json!({ "error": "offset", "received": received }));
    r.code = 409;
    r
}

/// Takes the part over, or makes it; nothing is written yet.
fn begin(
    app: &App,
    t: &Target,
    size: u64,
    stamp: String,
    offset: u64,
) -> Result<(Arc<Upload>, u64, File), Response> {
    let mut all = lock(&app.uploads().0);
    all.retain(|part, u| lock(&u.state).active || part.exists());
    if let Some(u) = all.get(&t.part) {
        let same = u.size == size && u.stamp == stamp;
        let mut s = lock(&u.state);
        if !same && s.active {
            return Err(Response::error(409, "busy"));
        }
        if same {
            // A connection that hangs writes no more from here on.
            s.turn += 1;
            s.active = false;
            if offset != s.received {
                return Err(offset_is(s.received));
            }
            let file = File::options()
                .write(true)
                .open(&t.part)
                .map_err(|e| card(&e))?;
            s.active = true;
            let turn = s.turn;
            drop(s);
            return Ok((u.clone(), turn, file));
        }
    }
    if offset != 0 {
        return Err(offset_is(0));
    }
    let env = app.env();
    if (env.caps_of)(&t.dir).max_file.is_some_and(|m| size > m) {
        return Err(Response::error(413, "too_big"));
    }
    // What the old part of this name holds comes back.
    let _ = fs::remove_file(&t.part);
    let free = (env.free)(&t.dir).map_err(|e| card(&e))?;
    if size > free.saturating_sub(RESERVE) {
        return Err(Response::error(507, "no_space"));
    }
    let file = File::options()
        .write(true)
        .create_new(true)
        .open(&t.part)
        .map_err(|e| card(&e))?;
    let state = State {
        turn: 0,
        received: 0,
        active: true,
    };
    let upload = Arc::new(Upload {
        size,
        stamp,
        state: Mutex::new(state),
    });
    all.insert(t.part.clone(), upload.clone());
    Ok((upload, 0, file))
}

enum Cut {
    /// The connection ended, or another took over.
    Browser,
    Card(io::Error),
}

fn receive(app: &App, r: &mut Request, u: &Upload, turn: u64, file: &File) -> Result<(), Cut> {
    let mut buf = vec![0u8; BLOCK];
    let mut unsynced = 0;
    loop {
        // While a game is open the browser waits: its bytes stay unread.
        app.pause().wait().map_err(|_| Cut::Browser)?;
        let n = match r.body.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(Cut::Browser),
        };
        app.pause().wait().map_err(|_| Cut::Browser)?;
        let mut s = lock(&u.state);
        if s.turn != turn {
            return Err(Cut::Browser);
        }
        file.write_all_at(&buf[..n], s.received)
            .map_err(Cut::Card)?;
        s.received += n as u64;
        drop(s);
        unsynced += n as u64;
        if unsynced >= SYNC_EVERY {
            unsynced = 0;
            file.sync_data().map_err(Cut::Card)?;
        }
    }
}

fn finish(app: &App, t: &Target, u: &Arc<Upload>, turn: u64, file: &File) -> Response {
    let done = file.sync_all().and_then(|()| {
        let s = lock(&u.state);
        if s.turn != turn || s.received != u.size {
            return Err(ErrorKind::Interrupted.into());
        }
        place(&t.part, &t.dir, &t.name)
    });
    forget(app, &t.part, u, turn);
    match done {
        Ok(p) => {
            drop(Changed::new(app, [p.as_path()]));
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            Response::json(&json!({ "name": name, "received": u.size }))
        }
        Err(e) if e.kind() == ErrorKind::Interrupted => Response::error(409, "busy"),
        Err(e) => card(&e),
    }
}

/// Drops an upload and what is left of its part, unless a newer connection
/// has it.
fn forget(app: &App, part: &Path, u: &Arc<Upload>, turn: u64) {
    let mut all = lock(&app.uploads().0);
    if lock(&u.state).turn == turn && all.get(part).is_some_and(|x| Arc::ptr_eq(x, u)) {
        all.remove(part);
        let _ = fs::remove_file(part);
    }
}

/// `POST /api/put/cancel`: the person gave up on this file.
pub fn cancel(app: &App, r: &Request, body: &Value) -> Response {
    let text = |k: &str| body[k].as_str().unwrap_or("");
    let t = match target(app, text("place"), text("path"), text("name"), advanced(r)) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let mut all = lock(&app.uploads().0);
    if let Some(u) = all.remove(&t.part) {
        lock(&u.state).turn += 1;
        let _ = fs::remove_file(&t.part);
    }
    Response::json(&json!({}))
}

/// Removes `path` when it is a part left behind long ago.
pub fn sweep(app: &App, path: &Path) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    if !(name.starts_with('.') && name.ends_with(".part")) {
        return;
    }
    let old = fs::symlink_metadata(path).is_ok_and(|m| {
        let age = m
            .modified()
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        m.is_file() && age.is_some_and(|a| a > OLD)
    });
    // In use, it is a day old only when the clock jumped (no battery clock:
    // the first minutes after a boot).
    let all = lock(&app.uploads().0);
    if old && !all.contains_key(path) && fs::remove_file(path).is_ok() {
        log::info!("panel: an old part file was removed");
    }
}
