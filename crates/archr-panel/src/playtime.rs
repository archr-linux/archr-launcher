//! `GET /api/playtime`: the week, the games and the systems, from the play
//! log; what was opened before the log began, from the game lists.
use crate::app::{lock, App};
use crate::http::Response;
use archr_index::{playlog, Listed};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: i64 = 24 * 3600;
const TOP: usize = 10;

/// The games of each list that were ever opened, read again when the list
/// changes.
pub type Lists = HashMap<PathBuf, (SystemTime, Vec<Listed>)>;

/// The seven days up to today, each with its seconds; `offset` is the
/// console's distance from UTC at a moment.
pub fn week(runs: &[(u64, u64)], now: u64, offset: &dyn Fn(u64) -> i64) -> Vec<(String, u64)> {
    let local = |t: u64| t as i64 + offset(t);
    let today = local(now).div_euclid(DAY);
    let mut days = [0u64; 7];
    for &(start, seconds) in runs {
        let (from, to) = (local(start), local(start) + seconds as i64);
        for (i, day) in days.iter_mut().enumerate() {
            let begin = (today - 6 + i as i64) * DAY;
            *day += (to.min(begin + DAY) - from.max(begin)).max(0) as u64;
        }
    }
    let name = |i: usize| date(today - 6 + i as i64);
    days.iter()
        .enumerate()
        .map(|(i, s)| (name(i), *s))
        .collect()
}

/// "2026-12-31" from the days since 1970 (Howard Hinnant's algorithm).
fn date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

fn console_offset(t: u64) -> i64 {
    let t = t as libc::time_t;
    // SAFETY: localtime_r fills the zeroed tm it is given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm.tm_gmtoff as i64
    }
}

/// Every folder with a game list: the systems of both cards.
fn folders(app: &App) -> Vec<PathBuf> {
    ["/storage/roms", "/storage/games-external/roms"]
        .iter()
        .flat_map(|d| fs::read_dir(app.at(d)).into_iter().flatten().flatten())
        .map(|e| e.path())
        .collect()
}

fn refresh(app: &App, lists: &mut Lists) {
    let mut now = Lists::new();
    let mut read = false;
    for dir in folders(app) {
        let Ok(at) = fs::metadata(dir.join("gamelist.xml")).and_then(|m| m.modified()) else {
            continue;
        };
        let known = lists.remove(&dir).filter(|(was, _)| *was == at);
        let games = known.map(|(_, g)| g).unwrap_or_else(|| {
            read = true;
            let mut all = archr_index::listed(&dir, &|p| app.rom(&p.to_string_lossy()));
            all.retain(|g| g.playcount > 0 || g.playtime > 0 || g.last_played.is_some());
            all
        });
        now.insert(dir, (at, games));
    }
    *lists = now;
    if read {
        // A big list takes tens of MB for a moment: they go back.
        // SAFETY: no arguments that could be wrong.
        unsafe { libc::malloc_trim(0) };
    }
}

#[derive(Default)]
struct Sum {
    seconds: u64,
    system: String,
    /// Its last run.
    start: u64,
    last: u64,
}

pub fn playtime(app: &App) -> Response {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let plays = playlog::read(&app.at("/storage/.config/archr"), 0);
    let mut lists = lock(app.lists());
    refresh(app, &mut lists);
    let listed: HashMap<&Path, &Listed> = lists
        .values()
        .flat_map(|(_, g)| g)
        .map(|g| (g.rom.as_path(), g))
        .collect();
    let full = app.system_names();
    let system = |id: &str| full.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let name = |rom: &Path| {
        let known = listed
            .get(rom)
            .map(|g| g.name.clone())
            .filter(|n| !n.is_empty());
        known.unwrap_or_else(|| {
            rom.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
    };

    let mut games: HashMap<PathBuf, Sum> = HashMap::new();
    let mut systems: HashMap<&str, u64> = HashMap::new();
    for p in &plays {
        let g = games.entry(app.rom(&p.rom)).or_default();
        g.seconds += p.seconds;
        g.system.clone_from(&p.system);
        if p.start >= g.start {
            (g.start, g.last) = (p.start, p.seconds);
        }
        *systems.entry(&p.system).or_default() += p.seconds;
    }
    let mut top: Vec<_> = games.iter().collect();
    top.sort_by(|a, b| b.1.seconds.cmp(&a.1.seconds).then_with(|| a.0.cmp(b.0)));
    let mut recent = top.clone();
    recent.retain(|g| g.1.start > 0);
    recent.sort_by_key(|g| std::cmp::Reverse(g.1.start));
    let mut by_system: Vec<_> = systems.into_iter().collect();
    by_system.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let mut opened: Vec<(&str, &Listed)> = lists
        .iter()
        .flat_map(|(dir, (_, g))| {
            let id = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
            g.iter().filter(|g| g.playcount > 0).map(move |g| (id, g))
        })
        .collect();
    opened.sort_by(|a, b| {
        b.1.last_played
            .cmp(&a.1.last_played)
            .then_with(|| a.1.rom.cmp(&b.1.rom))
    });

    let dated: Vec<_> = plays
        .iter()
        .filter(|p| p.start > 0)
        .map(|p| (p.start, p.seconds))
        .collect();
    let playing = app.pause().mark().map(|mark| {
        let rom = app.rom(&mark[0]);
        json!({
            "seconds": games.get(&rom).map_or(0, |g| g.seconds),
            "count": listed.get(rom.as_path()).map_or(0, |l| l.playcount),
        })
    });
    let days = week(&dated, now, &console_offset);
    let list = |v: Vec<Value>| Value::Array(v);
    Response::json(&json!({
        "since": dated.iter().map(|d| d.0).min(),
        "playing": playing,
        "week": list(days.iter().map(|(d, s)| json!({ "day": d, "seconds": s })).collect()),
        "top": list(top.iter().take(TOP).map(|(rom, g)| json!({
            "name": name(rom), "system": system(&g.system), "seconds": g.seconds,
            "count": listed.get(rom.as_path()).map_or(0, |l| l.playcount),
        })).collect()),
        "by_system": list(by_system.iter().take(TOP).map(|(id, s)| json!({ "system": system(id), "seconds": s })).collect()),
        "recent": list(recent.iter().take(TOP).map(|(rom, g)| json!({
            "name": name(rom), "system": system(&g.system), "start": g.start, "seconds": g.last,
        })).collect()),
        "opened": list(opened.iter().take(TOP).map(|(id, g)| json!({
            "name": name(&g.rom), "system": system(id), "count": g.playcount, "last": g.last_played,
        })).collect()),
    }))
}
