//! 7-Zip through its command line: list and extract. The password reaches
//! 7z on its stdin only; it is never in argv, a log or an error text.

use super::ops::OpError;
use archr_scraper::keyed::Secret;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const SEVEN_ZIP: &str = "/usr/bin/7z";
pub const ARCHIVE_EXT: [&str; 13] = [
    "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "tbz2", "txz", "cbz", "cbr", "iso",
];
pub const MAX_ARCHIVE_ENTRIES: usize = 20_000;
/// A listing bigger than this is cut (and the 7z process killed).
const MAX_LIST_BYTES: usize = 32 * 1024 * 1024;
const MAX_LOG_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveEntry {
    pub path: String,
    pub size: u64,
    pub dir: bool,
    pub encrypted: bool,
    /// A symbolic or hard link (never extracted).
    pub link: bool,
}

/// What a finished 7z left: exit code and its output (both streams).
pub(crate) struct Ran {
    pub code: i32,
    pub out: String,
    /// stdout went past its cap (the process was killed if it was asked to).
    pub over: bool,
}

impl Ran {
    pub fn wrong_password(&self) -> bool {
        self.out.contains("Wrong password") || self.out.contains("Enter password")
    }
    pub fn bad_archive(&self) -> bool {
        self.out.contains("Can not open the file as archive")
            || self.out.contains("is not supported archive")
            || self.out.contains("Is not archive")
    }
}

/// Runs `seven_zip args`, feeding `password` + newline on stdin (stdin is
/// null without one, so a prompt ends at once). `cancel` kills it (None is
/// returned). `cap` bounds what is kept of the output; an answer bigger than
/// that kills the process and what was kept is returned.
pub(crate) fn run_7z(
    seven_zip: &Path,
    args: &[std::ffi::OsString],
    password: Option<&Secret>,
    cancel: Option<&AtomicBool>,
    cap: usize,
    kill_over: bool,
) -> Result<Option<Ran>, OpError> {
    let mut child = Command::new(seven_zip)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(if password.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => OpError::Io("7z not found".into()),
            _ => OpError::Io(format!("7z: {e}")),
        })?;
    if let (Some(pw), Some(mut stdin)) = (password, child.stdin.take()) {
        // A 7z that exits before reading is no error here: its code speaks.
        let _ = stdin.write_all(pw.expose().as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    let over = Arc::new(AtomicBool::new(false));
    let t_out = reader(
        child.stdout.take().unwrap(),
        cap,
        kill_over.then(|| over.clone()),
    );
    let t_err = reader(child.stderr.take().unwrap(), MAX_LOG_BYTES, None);
    let mut cancelled = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {}
            Err(e) => return Err(OpError::Io(format!("7z: {e}"))),
        }
        let stop = cancel.is_some_and(|c| c.load(Ordering::Relaxed));
        if stop || over.load(Ordering::Relaxed) {
            let _ = child.kill();
            cancelled = stop;
            break child.wait().map_err(|e| OpError::Io(format!("7z: {e}")))?;
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let (o, e) = (
        t_out.join().unwrap_or_default(),
        t_err.join().unwrap_or_default(),
    );
    if cancelled {
        return Ok(None);
    }
    let mut out = String::from_utf8_lossy(&o).into_owned();
    out.push_str(&String::from_utf8_lossy(&e));
    let over = over.load(Ordering::Relaxed);
    Ok(Some(Ran {
        code: status.code().unwrap_or(-1),
        out,
        over,
    }))
}

/// Keeps up to `cap` bytes; more raises `over` (the caller kills 7z).
fn reader<R: Read + Send + 'static>(
    mut r: R,
    cap: usize,
    over: Option<Arc<AtomicBool>>,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let (mut buf, mut chunk) = (Vec::new(), [0u8; 16 * 1024]);
        loop {
            match r.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let room = cap.saturating_sub(buf.len());
                    buf.extend_from_slice(&chunk[..n.min(room)]);
                    // The rest is read and dropped; only a listing asks for a kill.
                    if n > room {
                        if let Some(o) = &over {
                            o.store(true, Ordering::Relaxed);
                        }
                    }
                }
            }
        }
        buf
    })
}

/// The entries of an archive (`7z l -slt -ba`), at most `MAX_ARCHIVE_ENTRIES`.
pub fn list_archive(p: &Path, password: Option<&Secret>) -> Result<Vec<ArchiveEntry>, OpError> {
    list_archive_with(Path::new(SEVEN_ZIP), p, password)
}

pub fn list_archive_with(
    seven_zip: &Path,
    p: &Path,
    password: Option<&Secret>,
) -> Result<Vec<ArchiveEntry>, OpError> {
    let (mut entries, _) = list_full(seven_zip, p, password)?;
    entries.truncate(MAX_ARCHIVE_ENTRIES);
    Ok(entries)
}

/// The listing and whether it was cut (more entries than the cap, or more
/// output than the byte cap): a cut listing cannot vouch for the rest.
pub(crate) fn list_full(
    seven_zip: &Path,
    p: &Path,
    password: Option<&Secret>,
) -> Result<(Vec<ArchiveEntry>, bool), OpError> {
    let args: Vec<std::ffi::OsString> = ["l", "-slt", "-ba", "-sccUTF-8", "--"]
        .iter()
        .map(Into::into)
        .chain([p.into()])
        .collect();
    let ran = run_7z(seven_zip, &args, password, None, MAX_LIST_BYTES, true)?
        .ok_or_else(|| OpError::Io("7z stopped".into()))?;
    let entries = parse_listing(&ran.out);
    let cut = ran.over || entries.len() > MAX_ARCHIVE_ENTRIES;
    // Hitting a cap kills 7z (a non-zero code): what was read is the answer.
    if ran.code != 0 && !cut {
        return Err(fail(&ran));
    }
    Ok((entries, cut))
}

/// 7z's exit and text as an `OpError` (never carries a password: 7z does
/// not echo one, and none is ever put in an argument).
pub(crate) fn fail(ran: &Ran) -> OpError {
    if ran.wrong_password() {
        OpError::WrongPassword
    } else if ran.bad_archive() {
        OpError::BadArchive
    } else if ran.out.contains("No space left") || ran.out.contains("not enough space") {
        OpError::NoSpace
    } else {
        let line = ran
            .out
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("failed");
        OpError::Io(format!(
            "7z exit {}: {}",
            ran.code,
            line.chars().take(160).collect::<String>()
        ))
    }
}

fn parse_listing(text: &str) -> Vec<ArchiveEntry> {
    let mut out: Vec<ArchiveEntry> = Vec::new();
    let mut cur: Option<ArchiveEntry> = None;
    for line in text.lines() {
        if out.len() > MAX_ARCHIVE_ENTRIES {
            break;
        }
        let line = after_prompt(line);
        if line.trim().is_empty() {
            out.extend(cur.take());
            continue;
        }
        let Some((k, v)) = line.split_once(" = ") else {
            continue;
        };
        if k == "Path" {
            out.extend(cur.take());
            cur = Some(ArchiveEntry {
                path: v.to_string(),
                size: 0,
                dir: false,
                encrypted: false,
                link: false,
            });
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        match k {
            "Size" => e.size = v.trim().parse().unwrap_or(0),
            "Folder" => e.dir |= v.trim() == "+",
            "Encrypted" => e.encrypted = v.trim() == "+",
            "Attributes" => {
                e.dir |= v.trim_start().starts_with('D');
                // The unix mode string ("lrwxrwxrwx") rides in the attributes.
                e.link |= v
                    .split_whitespace()
                    .any(|t| t.len() == 10 && t.starts_with('l'));
            }
            "Symbolic Link" | "Hard Link" | "Link" => e.link |= !v.trim().is_empty(),
            _ => {}
        }
    }
    out.extend(cur.take());
    out.truncate(MAX_ARCHIVE_ENTRIES + 1);
    out
}

/// A line without 7z's password prompt. p7zip 16.02 prints "Enter password
/// (will not be echoed):" with no newline, so the first entry's "Path = "
/// follows it on the same line.
fn after_prompt(line: &str) -> &str {
    match line.strip_prefix("Enter password") {
        Some(rest) => rest.split_once(':').map_or("", |(_, r)| r.trim_start()),
        None => line,
    }
}

/// An entry that would write outside the folder it is extracted into, or a
/// link: such an archive is refused whole.
pub fn unsafe_entry(e: &ArchiveEntry) -> bool {
    e.link
        || e.path.starts_with('/')
        || e.path.starts_with('\\')
        || e.path.split(['/', '\\']).any(|c| c == "..")
        || e.path.as_bytes().get(1) == Some(&b':')
}

/// "Extract here": the archive's own folder.
pub fn here_target(archive: &Path) -> PathBuf {
    archive
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// "Extract to a subfolder": a folder named after the archive, never an
/// existing one (`pack`, `pack (1)`, ...).
pub fn subfolder_target(archive: &Path) -> PathBuf {
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_ascii_lowercase();
    let stem = match lower.rfind(".tar.") {
        Some(i) if i > 0 => &name[..i],
        _ => match name.rfind('.') {
            Some(i) if i > 0 => &name[..i],
            _ => &name[..],
        },
    };
    let stem = if super::valid_name(stem) {
        stem
    } else {
        "extracted"
    };
    super::free_name(&here_target(archive), stem)
}
