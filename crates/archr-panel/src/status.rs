//! What the console is doing now, read when a page asks and never on its
//! own. What a model does not have, or gives as nonsense, is null.
use crate::app::{lock, App};
use crate::http::Response;
use crate::places::{places, space};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

/// USER_HZ, the unit of /proc/<pid>/stat on every Linux port.
const TICKS: f64 = 100.0;

fn text(p: &Path) -> Option<String> {
    let bytes = fs::read(p).ok()?;
    let s = String::from_utf8_lossy(&bytes);
    let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!s.is_empty()).then(|| s.to_owned())
}

fn number<T: std::str::FromStr>(p: &Path) -> Option<T> {
    text(p)?.parse().ok()
}

/// The folders in `dir`, in order.
fn inside(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

pub fn status(app: &App) -> Response {
    let uptime = uptime(app);
    Response::json(&json!({
        "battery": battery(app),
        "temperature": temperature(app),
        "cpu_mhz": cpu(app),
        "gpu_mhz": gpu(app),
        // gpudriver writes the setting before the first game.
        "gpu_driver": app.setting("gpu.driver"),
        "wifi": wifi(app),
        "memory": memory(app),
        "storage": storage(app),
        "uptime": uptime.map(|u| u as u64),
        "device": text(&app.at("/proc/device-tree/model")),
        "version": version(app),
        "game": playing(app, uptime),
        "lang": app.setting("system.language"),
        "default_password": app.default_password(),
    }))
}

fn uptime(app: &App) -> Option<f64> {
    text(&app.at("/proc/uptime"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn battery(app: &App) -> Option<Value> {
    let all = inside(&app.at("/sys/class/power_supply"));
    let battery = all
        .iter()
        .find(|d| text(&d.join("type")).as_deref() == Some("Battery"))?;
    let percent = number::<u8>(&battery.join("capacity")).filter(|p| *p <= 100)?;
    let plugged = all
        .iter()
        .any(|d| number::<u8>(&d.join("online")) == Some(1));
    let state = match text(&battery.join("status")).as_deref() {
        Some("Charging") => "charging",
        Some("Full") => "full",
        // Full and still on the charger, some models say "Discharging".
        _ if plugged && percent == 100 => "full",
        Some("Not charging") => "plugged",
        Some("Discharging") => "discharging",
        _ => return Some(json!({ "percent": percent, "state": null, "minutes": null })),
    };
    let read = |n: &str| number::<i64>(&battery.join(n));
    let minutes = (state == "discharging").then(|| {
        let charge = read("charge_now")?;
        let drain = read("current_now")
            .or_else(|| read("current_avg"))?
            .unsigned_abs();
        // Under 50 mA it is a reading, not a console that is on.
        (charge > 0 && drain >= 50_000).then(|| charge as u64 * 60 / drain)
    });
    Some(json!({ "percent": percent, "state": state, "minutes": minutes.flatten() }))
}

/// How well the network is heard: the driver's signal level, in dBm.
fn wifi(app: &App) -> Option<&'static str> {
    let table = text(&app.at("/proc/net/wireless"))?;
    let level = table.lines().find_map(|l| {
        let (_, fields) = l.split_once(':')?;
        let level = fields.split_whitespace().nth(2)?.trim_end_matches('.');
        level.parse::<i32>().ok().filter(|l| *l < 0)
    })?;
    Some(match level {
        -60.. => "strong",
        -72.. => "fair",
        _ => "weak",
    })
}

/// The processor's, in whole degrees.
fn temperature(app: &App) -> Option<i64> {
    let mut zones = inside(&app.at("/sys/class/thermal"));
    // The cooling devices are there too: "cpufreq-cpu0" has no temperature.
    zones.retain(|z| z.join("temp").exists());
    let kind = |z: &PathBuf| text(&z.join("type")).unwrap_or_default();
    let cpu = zones
        .iter()
        .find(|z| kind(z).contains("soc") || kind(z).contains("cpu"));
    let milli = number::<i64>(&cpu.or(zones.first())?.join("temp"))?;
    Some((milli + 500) / 1000)
}

fn cpu(app: &App) -> Option<u64> {
    let policies = inside(&app.at("/sys/devices/system/cpu/cpufreq"));
    let khz = policies
        .iter()
        .filter_map(|p| number::<u64>(&p.join("scaling_cur_freq")));
    khz.max().map(|k| k / 1000)
}

fn gpu(app: &App) -> Option<u64> {
    let all = inside(&app.at("/sys/class/devfreq"));
    let gpu = all
        .iter()
        .find(|d| d.extension().is_some_and(|e| e == "gpu"))?;
    number::<u64>(&gpu.join("cur_freq")).map(|hz| hz / 1_000_000)
}

fn memory(app: &App) -> Option<Value> {
    let info = text(&app.at("/proc/meminfo"))?;
    let kb = |name: &str| -> Option<u64> {
        info.lines().find_map(|l| {
            l.strip_prefix(name)?
                .strip_prefix(':')?
                .trim()
                .strip_suffix(" kB")?
                .trim()
                .parse()
                .ok()
        })
    };
    let (total, free) = (kb("MemTotal")?, kb("MemAvailable")?);
    Some(json!({ "used": total.saturating_sub(free) * 1024, "total": total * 1024 }))
}

/// The card of the games, the system's own space, the second card: each
/// file system once.
fn storage(app: &App) -> Vec<Value> {
    use std::os::unix::fs::MetadataExt;
    let mut seen = Vec::new();
    places(app, true)
        .iter()
        .filter(|p| ["games", "internal", "card2"].contains(&p.id))
        .filter(|p| {
            let dev = fs::metadata(&p.root).map(|m| m.dev()).ok();
            let new = !seen.contains(&dev);
            seen.push(dev);
            new
        })
        .map(|p| {
            let (free, total) = space(p);
            json!({ "id": p.id, "free": free, "total": total })
        })
        .collect()
}

/// What the version was read from: read again when an update wrote them.
pub type Stamp = [Option<SystemTime>; 2];

/// As the launcher shows it: the release reached, then the update.
fn version(app: &App) -> Option<String> {
    let stamp: Stamp = ["/var/lib/archr-update/version", "/usr/share/archr/releases"]
        .map(|p| fs::metadata(app.at(p)).and_then(|m| m.modified()).ok());
    let mut cached = lock(app.version());
    if let Some((at, shown)) = &*cached {
        if *at == stamp {
            return shown.clone();
        }
    }
    let ask = |what: &str| {
        let out = Command::new(app.at("/usr/bin/archr-update"))
            .arg(what)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        (out.status.success() && !said.is_empty()).then_some(said)
    };
    let image = || {
        let release = text(&app.at("/etc/os-release"))?;
        let id = release
            .lines()
            .find_map(|l| l.strip_prefix("VERSION_ID="))?;
        Some(id.trim_matches('"').to_owned())
    };
    let update = ask("version").or_else(image);
    let shown = update.map(|u| match ask("release") {
        Some(r) => format!("v{r} · {u}"),
        None => u,
    });
    *cached = Some((stamp, shown.clone()));
    shown
}

/// The game that runs, by runemu.sh's mark.
fn playing(app: &App, uptime: Option<f64>) -> Option<Value> {
    let mark = app.pause().mark()?;
    let line = |i: usize| mark.get(i).map(String::as_str).filter(|l| !l.is_empty());
    let (rom, pid) = (line(0)?, line(1)?);
    let seconds = uptime
        .zip(started(app, pid))
        .map(|(now, at)| (now - at).max(0.0) as u64);
    let (name, system) = app.game_names(rom, line(2).unwrap_or(""));
    Some(json!({
        "name": name,
        "system": Some(system).filter(|s| !s.is_empty()),
        "emulator": line(3),
        "core": line(4),
        "seconds": seconds,
    }))
}

/// Seconds from the boot to the process's start: the wall clock may jump.
fn started(app: &App, pid: &str) -> Option<f64> {
    let stat = text(&app.at(&format!("/proc/{pid}/stat")))?;
    // The name in parentheses may hold anything.
    let after = &stat[stat.rfind(')')? + 1..];
    let ticks: f64 = after.split_whitespace().nth(19)?.parse().ok()?;
    Some(ticks / TICKS)
}
