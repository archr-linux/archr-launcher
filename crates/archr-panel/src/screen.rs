//! `GET /api/screen`: what the console shows now. One capture at a time,
//! the same picture for every page.
use crate::app::{lock, App};
use crate::command::{command, run};
use crate::http::{Content, Response};
use crate::play;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MENU: Duration = Duration::from_millis(500);
const GAME: Duration = Duration::from_secs(2);
const LIMIT: Duration = Duration::from_secs(3);

/// When a capture ended, and its picture; None when it failed.
type Capture = (Instant, Option<Arc<[u8]>>);

/// The last one.
#[derive(Default)]
pub struct Screen(Mutex<Option<Capture>>);

pub fn screen(app: &App) -> Response {
    // A light suspend: a capture would only wake the processor.
    if !play::seen(app.root()) {
        return Response::error(503, "screen_off");
    }
    let every = if app.pause().playing() { GAME } else { MENU };
    let picture = {
        // Held while it captures: the others wait and take the same one.
        let mut last = lock(&app.screen().0);
        match &*last {
            Some((at, picture)) if at.elapsed() < every => picture.clone(),
            _ => {
                let picture = capture(app);
                *last = Some((Instant::now(), picture.clone()));
                picture
            }
        }
    };
    match picture {
        Some(p) => Response::new(200, "image/jpeg", Content::Bytes(p.to_vec())),
        None => Response::error(503, "screen"),
    }
}

fn capture(app: &App) -> Option<Arc<[u8]>> {
    let mut grim = command(app, "grim");
    grim.args(["-t", "jpeg", "-q", "60", "-"]);
    match run(grim, LIMIT) {
        Ok((0, bytes)) if !bytes.is_empty() => Some(bytes.into()),
        Ok((code, _)) => {
            log::warn!("panel: grim: exit {code}");
            None
        }
        Err(e) => {
            log::warn!("panel: grim: {e}");
            None
        }
    }
}
