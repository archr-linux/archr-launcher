//! Running a script or a program picked in Arquivos (F133, S16k). The app
//! never starts it: it writes a request and leaves with [`EXIT_RUN`], and
//! `start_archplayer.sh` (which owns the terminal after the app is gone, as
//! KPlayer's launcher did) reads the request, runs the exact path and comes
//! back to the launcher.
//!
//! The request is one line of JSON with two fixed keys, `path` and `mini`,
//! in a 0600 file in the runtime folder; the script parses those two keys
//! with no `jq` and no `eval`. The path is never put in a shell string:
//! the script passes it as one argument.
use super::{kind_of, Kind};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The request, in `$XDG_RUNTIME_DIR`, mode 0600.
pub const RUN_FILE: &str = "archer-player-run.json";
/// While it exists archr-osd's L3+R3 opens nothing (the script touches it
/// for "sem Mini-Player" and removes it when the program ends).
pub const MINI_OFF_FILE: &str = "archer-player-mini-off";
/// The app's exit code for "run what the request says" (KPlayer's handoff
/// code).
pub const EXIT_RUN: i32 = 43;

#[derive(Clone, Debug)]
pub struct RunRequest {
    pub path: PathBuf,
    /// The Mini-Player stays on (L3+R3) while the program runs.
    pub mini: bool,
}

fn refuse(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.to_owned())
}

/// The path is a regular file (not a link, not a folder) that is a script
/// or a program, absolute, with a name the request can carry.
pub fn check(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(refuse("not an absolute path"));
    }
    let text = path.to_str().ok_or_else(|| refuse("name is not UTF-8"))?;
    // A control character cannot be carried by the one-line request (and
    // no honest script needs one in its name).
    if text.chars().any(char::is_control) {
        return Err(refuse("control character in the name"));
    }
    // lstat: a symlink is refused whatever it points to.
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(refuse("not a regular file"));
    }
    match kind_of(path, &meta) {
        Kind::Script => Ok(()),
        // The start script runs a program only with an execute bit (a
        // `.sh` goes through bash whatever its mode).
        Kind::Exec if meta.permissions().mode() & 0o111 != 0 => Ok(()),
        Kind::Exec => Err(refuse("no execute permission")),
        _ => Err(refuse("not a script or a program")),
    }
}

/// Whether the start script will run `path`: what S16k may offer.
pub fn runnable(path: &Path) -> bool {
    check(path).is_ok()
}

/// `"` and `\` escaped, the rest as it is (control characters are refused
/// by [`check`]).
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for c in text.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Writes the request into `runtime` for the start script. Any earlier
/// request is replaced (never followed: a link in its place is removed).
pub fn request(req: &RunRequest, runtime: &Path) -> io::Result<()> {
    // A stale request must not outlive a refused one.
    let dest = runtime.join(RUN_FILE);
    let _ = fs::remove_file(&dest);
    check(&req.path)?;
    let path = req
        .path
        .to_str()
        .ok_or_else(|| refuse("name is not UTF-8"))?;
    let line = format!("{{\"path\":\"{}\",\"mini\":{}}}\n", escape(path), req.mini);
    // Whole or not at all: written beside and renamed over, with O_EXCL (a
    // planted link is not followed).
    let tmp = runtime.join(format!(".{RUN_FILE}.{}", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let done = file
        .write_all(line.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = done.and_then(|()| fs::rename(&tmp, &dest)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

// ---- Captured run (S40n): output shown inside the app ----

use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

/// How a captured run stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Running,
    Exited(i32),
    /// Ended by a signal nobody here sent.
    Signalled(i32),
    /// Ended after [`Captured::stop`].
    Stopped,
}

/// Total bytes kept of the output (a line counts its text plus one).
pub const OUTPUT_MAX: usize = 256 * 1024;
/// A line without a newline is cut here so one runaway line cannot fill the
/// memory before it reaches the ring.
const LINE_MAX: usize = 16 * 1024;
const STOP_GRACE: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Ring {
    lines: VecDeque<String>,
    bytes: usize,
    /// Index of `lines[0]` among all lines ever produced.
    first: usize,
}

impl Ring {
    fn push(&mut self, line: String) {
        self.bytes += line.len() + 1;
        self.lines.push_back(line);
        while self.bytes > OUTPUT_MAX && self.lines.len() > 1 {
            if let Some(old) = self.lines.pop_front() {
                self.bytes -= old.len() + 1;
                self.first += 1;
            }
        }
    }
}

struct Shared {
    ring: Mutex<Ring>,
    status: Mutex<RunStatus>,
    stopping: AtomicBool,
    /// The pipe reached EOF: no process of the group holds it any more.
    reader_done: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A script or program running with its output kept for the screen. It is in
/// its own session (so the whole group can be stopped), stdin is empty, and
/// stdout and stderr share one pipe so the lines keep their order.
pub struct Captured {
    shared: Arc<Shared>,
    pgid: libc::pid_t,
}

/// Drops ANSI CSI sequences (ESC `[` … final byte 0x40–0x7E) and stray ESC
/// bytes, keeps what follows the last carriage return, decodes lossily.
fn clean(raw: &[u8]) -> String {
    // A CRLF line end is not an overwrite: only a bare `\r` mid-line is.
    let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            0x1b => {
                if raw.get(i + 1) == Some(&b'[') {
                    i += 2;
                    while i < raw.len() && !(0x40..=0x7e).contains(&raw[i]) {
                        i += 1;
                    }
                }
                i += 1;
            }
            b'\r' => {
                out.clear();
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn group_alive(pgid: libc::pid_t) -> bool {
    // SAFETY: signal 0 only checks that the group exists.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

fn read_loop(mut pipe: File, shared: &Shared) {
    let mut buf = [0u8; 8192];
    let mut line: Vec<u8> = Vec::new();
    loop {
        let n = match pipe.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let mut ring = lock(&shared.ring);
        for &b in &buf[..n] {
            if b == b'\n' {
                ring.push(clean(&line));
                line.clear();
            } else {
                line.push(b);
                if line.len() >= LINE_MAX {
                    ring.push(clean(&line));
                    line.clear();
                }
            }
        }
    }
    if !line.is_empty() {
        lock(&shared.ring).push(clean(&line));
    }
    shared.reader_done.store(true, Ordering::SeqCst);
}

impl Captured {
    /// `bash -- path` for a `.sh`, the program itself otherwise; the working
    /// folder is the script's own.
    pub fn start(path: &Path) -> io::Result<Captured> {
        let mut cmd = if path.extension().is_some_and(|e| e == "sh") {
            let mut c = Command::new("bash");
            c.arg("--").arg(path);
            c
        } else {
            Command::new(path)
        };
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            cmd.current_dir(dir);
        }
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: `fds` has room for the two descriptors pipe2 fills in.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both descriptors are new and owned only here.
        let (rd, wr) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        let wr2 = wr.try_clone()?;
        cmd.stdin(Stdio::null())
            .stdout(Stdio::from(wr))
            .stderr(Stdio::from(wr2));
        // SAFETY: setsid is async-signal-safe and touches no memory.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = cmd.spawn()?;
        drop(cmd); // closes the parent's copies of the write end
        let pgid = child.id() as libc::pid_t;
        let shared = Arc::new(Shared {
            ring: Mutex::new(Ring::default()),
            status: Mutex::new(RunStatus::Running),
            stopping: AtomicBool::new(false),
            reader_done: AtomicBool::new(false),
        });
        // A thread that cannot start must not leave the child running.
        let abandon = |e: io::Error| {
            // SAFETY: the group is ours; the leader is reaped right after.
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
                libc::waitpid(pgid, std::ptr::null_mut(), 0);
            }
            e
        };
        let s = shared.clone();
        let pipe = File::from(rd);
        thread::Builder::new()
            .name("captured-read".into())
            .spawn(move || read_loop(pipe, &s))
            .map_err(abandon)?;
        let s = shared.clone();
        thread::Builder::new()
            .name("captured-wait".into())
            .spawn(move || {
                let end = match child.wait() {
                    Ok(st) => match (st.code(), st.signal()) {
                        (_, Some(_)) if s.stopping.load(Ordering::SeqCst) => RunStatus::Stopped,
                        (Some(c), _) => RunStatus::Exited(c),
                        (None, Some(sig)) => RunStatus::Signalled(sig),
                        _ => RunStatus::Exited(-1),
                    },
                    Err(_) => RunStatus::Exited(-1),
                };
                *lock(&s.status) = end;
            })
            .map_err(abandon)?;
        Ok(Captured { shared, pgid })
    }

    /// The process (and group, and session) id of the run.
    pub fn pid(&self) -> u32 {
        self.pgid as u32
    }

    /// `(index of the first line kept, the lines from index `from` on)`; a
    /// `from` before the first kept line starts at the first kept one.
    pub fn lines(&self, from: usize) -> (usize, Vec<String>) {
        let ring = lock(&self.shared.ring);
        let skip = from.saturating_sub(ring.first).min(ring.lines.len());
        (ring.first, ring.lines.iter().skip(skip).cloned().collect())
    }

    /// Never blocks.
    pub fn status(&self) -> RunStatus {
        *lock(&self.shared.status)
    }

    /// SIGTERM to the whole group; SIGKILL if it is still there 3 s later.
    /// Returns at once.
    pub fn stop(&self) {
        let sh = &self.shared;
        if sh.reader_done.load(Ordering::SeqCst) && self.status() != RunStatus::Running {
            return; // nothing of the group can be left holding the pipe
        }
        if sh.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        let pgid = self.pgid;
        // SAFETY: the group is ours (setsid) and cannot be reused while any
        // member lives; `reader_done` guards the case where none can.
        unsafe { libc::kill(-pgid, libc::SIGTERM) };
        let sh = self.shared.clone();
        let _ = thread::Builder::new()
            .name("captured-kill".into())
            .spawn(move || {
                let t = Instant::now();
                while t.elapsed() < STOP_GRACE {
                    if sh.reader_done.load(Ordering::SeqCst) || !group_alive(pgid) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                if group_alive(pgid) && !sh.reader_done.load(Ordering::SeqCst) {
                    // SAFETY: as above.
                    unsafe { libc::kill(-pgid, libc::SIGKILL) };
                }
            });
    }
}

impl Drop for Captured {
    fn drop(&mut self) {
        self.stop();
    }
}
