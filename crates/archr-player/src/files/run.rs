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
