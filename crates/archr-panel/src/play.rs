//! `archr-panel play <pid>`: runemu.sh starts it beside a game. It sleeps,
//! looks at the screen once a minute, and writes one line when the game
//! ends, however it ends.
use crate::app::Pause;
use archr_index::playlog;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TICK: Duration = Duration::from_secs(60);
/// What runemu.sh also runs and nobody plays.
const NOT_GAMES: [&str; 2] = ["tools", "modules"];

/// Whether somebody can see the game: with the light suspend the game goes
/// on behind a dark screen. On a TV the console's own screen says nothing.
pub(crate) fn seen(root: &Path) -> bool {
    let read = |dir: &str, file: &str| -> Vec<(String, String)> {
        let all = std::fs::read_dir(root.join(dir))
            .into_iter()
            .flatten()
            .flatten();
        all.filter_map(|e| {
            let text = std::fs::read_to_string(e.path().join(file)).ok()?;
            Some((
                e.file_name().to_string_lossy().into_owned(),
                text.trim().to_owned(),
            ))
        })
        .collect()
    };
    let lights = read("sys/class/backlight", "bl_power");
    let tv = || {
        let outputs = read("sys/class/drm", "status");
        outputs
            .iter()
            .any(|(n, s)| n.contains("HDMI") && s == "connected")
    };
    lights.is_empty() || lights.iter().any(|(_, power)| power == "0") || tv()
}

/// How long process `pid` runs from now with the screen on. The clock
/// stops while the console sleeps.
pub fn measure(root: &Path, pid: u32, tick: Duration) -> io::Result<Duration> {
    // SAFETY: a plain syscall; the descriptor it gives is owned below.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new descriptor nobody else has.
    let process = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    let mut total = Duration::ZERO;
    let (mut last, mut lit) = (Instant::now(), seen(root));
    loop {
        let mut p = libc::pollfd {
            fd: process.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd for the call's duration.
        let ended = unsafe { libc::poll(&mut p, 1, tick.as_millis() as libc::c_int) } > 0;
        let (now, still) = (Instant::now(), seen(root));
        // The game's own end turns nothing off: its last minute counts by
        // how it began.
        if lit && (still || ended) {
            total += now - last;
        }
        (last, lit) = (now, still);
        if ended {
            return Ok(total);
        }
    }
}

/// Measures and records the run whose mark is there now.
pub fn run(root: &Path, pid: u32) {
    let Some(mark) = Pause::new(root)
        .mark()
        .filter(|m| m[1..].first().is_some_and(|p| p.trim() == pid.to_string()))
    else {
        return;
    };
    let (rom, system) = (&mark[0], mark.get(2).map_or("", String::as_str));
    if NOT_GAMES.contains(&system) {
        return;
    }
    let Ok(played) = measure(root, pid, TICK) else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let log = root.join("storage/.config/archr");
    if let Err(e) = playlog::append(&log, system, rom, played.as_secs_f64().round() as u64, now) {
        eprintln!("archr-panel: play: {e}");
    }
}

/// The game's end is what ends this one: at a power off both are told to
/// stop at the same time, and the line is still to be written.
pub fn outlive_the_session() {
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: ignoring a signal installs no handler.
        unsafe { libc::signal(signal, libc::SIG_IGN) };
    }
}
