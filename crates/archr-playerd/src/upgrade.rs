//! An update (pacman) replaces /usr/bin/archr-playerd while the old one
//! runs, and systemd keeps it running: the new app would talk to the old
//! daemon until the next boot. The daemon notices its file went (the
//! kernel's /proc/self/exe then reads "<path> (deleted)") and, once idle
//! (`Player::restart_due`), the server returns and main exits with
//! [`EXIT_UPGRADED`]; the unit restarts it on that code
//! (`RestartForceExitStatus`), which starts the new file.

use std::time::Duration;

/// The exit code of a daemon leaving for its update (EX_TEMPFAIL).
pub const EXIT_UPGRADED: u8 = 75;

/// Between two looks at /proc/self/exe (never per tick).
pub const CHECK_EVERY: Duration = Duration::from_secs(5);

/// `link` (what /proc/self/exe points at) names a file that was replaced
/// or removed.
pub fn replaced(link: &str) -> bool {
    link.ends_with(" (deleted)")
}

/// This process's file was replaced since it started.
pub fn exe_replaced() -> bool {
    std::fs::read_link("/proc/self/exe")
        .map(|p| replaced(&p.to_string_lossy()))
        .unwrap_or(false)
}
