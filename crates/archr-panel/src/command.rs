//! The console's own commands, run with a time limit.
use crate::app::App;
use std::io::{self, ErrorKind, Read};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The session's screen, for a service outside it.
const RUNTIME: &str = "/var/run/0-runtime-dir";
const DISPLAY: &str = "wayland-1";
/// More than any of them says.
const MAX_OUTPUT: u64 = 8 * 1024 * 1024;

/// `/usr/bin/<name>`, able to reach the screen.
pub fn command(app: &App, name: &str) -> Command {
    let mut c = Command::new(app.at("/usr/bin").join(name));
    c.env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", DISPLAY);
    c
}

/// `name args`, in a unit of its own: outside the panel's memory and
/// priority, and going on if the panel stops.
pub fn unit(app: &App, name: &str, args: &[&str]) -> Command {
    let mut c = command(app, "systemd-run");
    c.args(["--wait", "--collect", "--quiet", "--pipe"])
        .arg(app.at("/usr/bin").join(name))
        .args(args);
    c
}

/// Runs it to its end: exit code (128 and up for a signal) and output. Past
/// `limit` it is killed with everything it started.
pub fn run(mut command: Command, limit: Duration) -> io::Result<(i32, Vec<u8>)> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    let group = child.id() as libc::pid_t;
    let out = child.stdout.take().expect("piped above");
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = out.take(MAX_OUTPUT).read_to_end(&mut bytes);
        read.map(|_| bytes)
    });
    let end = Instant::now() + limit;
    // Its output ends when it does; one that closed it early still has to
    // be waited for.
    while !reader.is_finished() || child.try_wait()?.is_none() {
        if Instant::now() >= end {
            // SAFETY: the group made above, whose leader was not reaped or
            // left children that keep it alive through the pipe.
            unsafe { libc::kill(-group, libc::SIGKILL) };
            let _ = child.wait();
            let _ = reader.join();
            return Err(ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let status = child.wait()?;
    let bytes = reader.join().map_err(|_| ErrorKind::Other)??;
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    Ok((status.code().unwrap_or(128 + signal.unwrap_or(0)), bytes))
}
