//! The page's buttons, over the commands the console's own shortcuts and
//! launcher use.
use crate::app::App;
use crate::command::{command, run, unit};
use crate::http::Response;
use serde_json::{json, Value};
use std::time::Duration;

const SCREENSHOT: Duration = Duration::from_secs(10);
/// Longer than archr-game-save-exit gives an emulator to close.
const SAVE: Duration = Duration::from_secs(60);
/// The launcher's limit for the same command.
const REPORT: Duration = Duration::from_secs(180);
const POWER: Duration = Duration::from_secs(10);
const REPORTS: &str = "/storage/roms/";

fn done() -> Response {
    Response::json(&json!({}))
}

fn failed(what: &str, why: impl std::fmt::Display) -> Response {
    log::warn!("panel: {what}: {why}");
    Response::error(503, "io")
}

/// Into the console's folder, under the game's name, as its shortcut does.
pub fn screenshot(app: &App) -> Response {
    match run(command(app, "archr-screenshot"), SCREENSHOT) {
        Ok((0, _)) => done(),
        Ok(_) => Response::error(503, "screen"),
        Err(e) => failed("archr-screenshot", e),
    }
}

/// Only where the state is sure; otherwise the game stays open.
pub fn save_exit(app: &App) -> Response {
    match run(unit(app, "archr-game-save-exit", &["switch"]), SAVE) {
        Ok((0, _)) => done(),
        Ok((1, _)) => Response::error(409, "no_game"),
        Ok((3, _)) => Response::error(409, "no_state"),
        Ok((code, _)) => failed("archr-game-save-exit", format!("exit {code}")),
        Err(e) => failed("archr-game-save-exit", e),
    }
}

/// Makes the zip and says where `/api/get` finds it.
pub fn report(app: &App) -> Response {
    if app.pause().playing() {
        return Response::error(409, "paused");
    }
    let out = match run(unit(app, "archr-report", &[]), REPORT) {
        Ok((0, out)) => out,
        Ok((code, _)) => return failed("archr-report", format!("exit {code}")),
        Err(e) => return failed("archr-report", e),
    };
    let out = String::from_utf8_lossy(&out);
    let path = out
        .lines()
        .find_map(|l| l.strip_prefix("REPORT="))
        .and_then(|p| p.trim().strip_prefix(REPORTS));
    let size = path.and_then(|p| std::fs::metadata(app.at(REPORTS).join(p)).ok());
    match (path, size) {
        (Some(path), Some(meta)) => {
            Response::json(&json!({ "place": "games", "path": path, "size": meta.len() }))
        }
        _ => failed("archr-report", "no report"),
    }
}

/// `reboot` or `poweroff`, once the page asked and was told yes.
pub fn power(app: &App, action: &str, body: &Value) -> Response {
    if body["confirm"] != Value::Bool(true) {
        return Response::error(400, "confirm");
    }
    if app.pause().playing() {
        // The state is saved where the emulator can; the power goes anyway.
        match run(unit(app, "archr-game-save-exit", &["suspend"]), SAVE) {
            Ok((0 | 1, _)) => {}
            Ok((code, _)) => log::warn!("panel: archr-game-save-exit: exit {code}"),
            Err(e) => log::warn!("panel: archr-game-save-exit: {e}"),
        }
    }
    let mut systemctl = command(app, "systemctl");
    systemctl.args(["--no-block", action]);
    match run(systemctl, POWER) {
        Ok((0, _)) => done(),
        Ok((code, _)) => failed("systemctl", format!("exit {code}")),
        Err(e) => failed("systemctl", e),
    }
}
