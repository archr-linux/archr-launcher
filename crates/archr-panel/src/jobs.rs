//! What changes files already on the card. A folder and a new name are
//! done at once; deleting, copying and moving run on their own, one at a
//! time, and the page asks how far they are.
use crate::app::{lock, App};
use crate::files::{advanced, refused};
use crate::http::{Request, Response};
use crate::news::Changed;
use crate::places::{entry, resolve};
use archr_files::files::ops::{self, Choice, Control, Job, Op, OpError, Outcome, Policy};
use archr_files::upload::safe_name;
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Running {
    id: u64,
    kind: &'static str,
    job: Job,
    /// Read by the job's own thread while it waits for a game to close.
    cancel: Arc<AtomicBool>,
}

impl Running {
    fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.job.cancel();
    }
}

/// The one that runs, or the last that did.
#[derive(Default)]
pub struct Jobs(Mutex<Option<Running>>);

impl Jobs {
    /// Cancels what runs and gives it a moment to clean up after itself.
    pub fn close(&self) {
        let until = Instant::now() + Duration::from_secs(5);
        if let Some(r) = &*lock(&self.0) {
            r.cancel();
            while r.job.outcome().is_none() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn word(e: &OpError) -> (u16, &'static str) {
    match e {
        OpError::Protected(_) => (403, "protected"),
        OpError::IntoItself => (400, "into_itself"),
        OpError::NoSpace => (507, "no_space"),
        OpError::NotFound => (404, "missing"),
        OpError::NameInvalid | OpError::NameInvalidFor { .. } => (400, "name"),
        OpError::TooBigForFs { .. } => (413, "too_big"),
        OpError::Removed => (500, "removed"),
        _ => (500, "io"),
    }
}

fn failed(e: &OpError) -> Response {
    let (code, why) = word(e);
    if why == "io" {
        log::warn!("panel: files: {e:?}");
    }
    Response::error(code, why)
}

/// Runs `op` on this thread.
fn now(app: &App, op: Op) -> Response {
    match ops::run(&op, app.env(), &Control::new()) {
        Outcome::Failed(e) => failed(&e),
        _ => Response::json(&json!({})),
    }
}

/// The name as typed, or a refusal: a person renaming must get what they
/// wrote, not a repaired version of it.
fn name(body: &Value) -> Result<&str, Response> {
    let typed = body["name"].as_str().unwrap_or("");
    let good = safe_name(typed).is_some_and(|n| n == typed) && typed.len() <= 255;
    good.then_some(typed)
        .ok_or_else(|| Response::error(400, "name"))
}

pub fn mkdir(app: &App, r: &Request, body: &Value) -> Result<Response, Response> {
    let (place, path) = (text(body, "place")?, text(body, "path")?);
    let dir = resolve(app, place, path, advanced(r)).map_err(refused)?;
    let new = dir.join(name(body)?);
    if fs::symlink_metadata(&new).is_ok() {
        return Err(Response::error(409, "exists"));
    }
    Ok(now(app, Op::Mkdir(new)))
}

pub fn rename(app: &App, r: &Request, body: &Value) -> Result<Response, Response> {
    let from =
        entry(app, text(body, "place")?, text(body, "path")?, advanced(r)).map_err(refused)?;
    let name = name(body)?;
    let to = from.with_file_name(name);
    let _changed = Changed::new(app, [from.as_path(), to.as_path()]);
    let id = |p: &Path| fs::symlink_metadata(p).map(|m| (m.dev(), m.ino())).ok();
    if let Some(there) = id(&to) {
        // On a card "mario" and "Mario" are one file: only its case changes.
        let case = from.file_name().is_some_and(|f| {
            f != name && f.to_string_lossy().to_lowercase() == name.to_lowercase()
        });
        if case && id(&from) == Some(there) {
            return Ok(match fs::rename(&from, &to) {
                Ok(()) => Response::json(&json!({})),
                Err(e) => failed(&OpError::Io(e.to_string())),
            });
        }
        return Err(Response::error(409, "exists"));
    }
    Ok(now(
        app,
        Op::Rename {
            from,
            name: name.into(),
        },
    ))
}

fn text<'b>(body: &'b Value, key: &str) -> Result<&'b str, Response> {
    body[key]
        .as_str()
        .ok_or_else(|| Response::error(400, "request"))
}

/// The chosen items, each checked before anything starts.
fn chosen(app: &App, r: &Request, body: &Value) -> Result<Vec<PathBuf>, Response> {
    let place = text(body, "place")?;
    let bad = || Response::error(400, "request");
    let list = body["paths"]
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or_else(bad)?;
    list.iter()
        .map(|p| entry(app, place, p.as_str().ok_or_else(bad)?, advanced(r)).map_err(refused))
        .collect()
}

pub fn delete(app: &App, r: &Request, body: &Value) -> Result<Response, Response> {
    let paths = chosen(app, r, body)?;
    let changed = Changed::new(app, paths.iter().map(PathBuf::as_path));
    start(app, "delete", Op::Delete(paths), changed)
}

pub fn paste(app: &App, r: &Request, body: &Value, cut: bool) -> Result<Response, Response> {
    let from = chosen(app, r, body)?;
    let to =
        resolve(app, text(body, "to_place")?, text(body, "to")?, advanced(r)).map_err(refused)?;
    if from.iter().any(|f| to.starts_with(f)) {
        return Err(Response::error(400, "into_itself"));
    }
    if cut && from.iter().any(|f| f.parent() == Some(&to)) {
        return Err(Response::error(400, "same"));
    }
    let there: Vec<PathBuf> = from
        .iter()
        .filter_map(|f| Some(to.join(f.file_name()?)))
        .collect();
    let left = if cut { &from[..] } else { &[] };
    let changed = Changed::new(app, left.iter().chain(&there).map(PathBuf::as_path));
    let policy = Policy::Always(Choice::KeepBoth);
    start(
        app,
        if cut { "move" } else { "copy" },
        Op::Paste {
            from,
            to,
            cut,
            policy,
        },
        changed,
    )
}

fn start(app: &App, kind: &'static str, op: Op, changed: Changed) -> Result<Response, Response> {
    let mut current = lock(&app.jobs().0);
    if current.as_ref().is_some_and(|r| r.job.outcome().is_none()) {
        return Err(Response::error(409, "busy"));
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let mut env = app.env().clone();
    let (first, pause, stop) = (env.on_block.take(), app.pause().clone(), cancel.clone());
    env.on_block = Some(Arc::new(move || {
        // The job's thread owns this closure: it goes, and tells, at its end.
        let _ = &changed;
        if let Some(f) = &first {
            f();
        }
        while pause.playing() && !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }));
    let id = current.as_ref().map_or(1, |r| r.id + 1);
    *current = Some(Running {
        id,
        kind,
        job: Job::start_with(op, env),
        cancel,
    });
    Ok(Response::json(&json!({ "job": id })))
}

/// `GET /api/jobs`.
pub fn state(app: &App) -> Response {
    let current = lock(&app.jobs().0);
    let Some(r) = &*current else {
        return Response::json(&json!({ "job": null }));
    };
    let outcome = r.job.outcome();
    let p = r.job.progress();
    let (state, error) = match &outcome {
        None => ("running", None),
        Some(Outcome::Done { .. }) => ("done", None),
        Some(Outcome::Failed(e)) => ("failed", Some(word(e).1)),
        Some(_) => ("cancelled", None),
    };
    Response::json(&json!({ "job": {
        "id": r.id, "kind": r.kind, "state": state, "error": error,
        "bytes": p.bytes, "total": p.total, "items": p.items, "total_items": p.total_items,
        "current": p.current, "speed": p.speed, "eta": p.eta.map(|e| e.as_secs()),
        "paused": outcome.is_none() && app.pause().playing(),
    }}))
}

/// `POST /api/jobs/cancel`; allowed during a game: it only stops work.
pub fn cancel(app: &App) -> Response {
    if let Some(r) = &*lock(&app.jobs().0) {
        r.cancel();
    }
    Response::json(&json!({}))
}
