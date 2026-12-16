//! Soloist's build: downloaded from Spotify's own server by the user's
//! action (Arch R never ships it), checked, run once and swapped in; renewed
//! before it expires (a build lives 90 days, then exits `10`). Also the
//! key: it reaches Soloist on stdin only, never in argv, logs or errors.
//!
//! Layout of the root (`/storage/.config/arch-player/spotify`):
//! `builds/<stamp>/` (a build: `soloist`, Spotify's own files and our
//! `build.json`), `current` (a relative link to the build in use; Task 3's
//! supervisor runs `current/soloist`), `tmp/` (the download), `data/`
//! (Soloist's `-D`: the key in `credentials/api_key` — `soloist.api_key`
//! before 2.0, see [`KEY_FILES`] — the pairing; 0700).
//!
//! The archive is read here, not by the system `tar`: only plain files and
//! folders with relative paths are taken (no `..`, no links of any kind,
//! no devices), and nothing is written outside the new build's folder.
//! The previous build stays until the new one has started once (`prune`,
//! called by the supervisor when the new Soloist answers).

use archr_scraper::{Curl, Http, NetError};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Where Soloist's Linux arm64 build lives (Spotify's CDN).
pub const CDN: &str = "https://soloist-builds.spotifycdn.com/soloist_release_arm64.tar.gz";
/// The hosts the download may touch, redirects included (https only).
pub const CDN_HOSTS: &[&str] = &["soloist-builds.spotifycdn.com"];
/// The archive is refused past this size (13.5 MB on 2026-12-11).
pub const MAX_DOWNLOAD: u64 = 64 * 1024 * 1024;
/// What a build may hold once unpacked (33 MB on 2026-12-11).
pub const MAX_BUILD: u64 = 256 * 1024 * 1024;
/// A build's life, from its download when Soloist has not said otherwise.
pub const VALID_FOR: Duration = Duration::from_secs(90 * 86_400);
/// Renewed this long after the download (10 days before the end).
pub const RENEW_AT: Duration = Duration::from_secs(80 * 86_400);
/// `soloist --version` and `setup-api-key` must end within this.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(10);
/// `renew`'s waits before each new try (network errors, broken archives).
pub const RENEW_RETRY: [Duration; 3] = [
    Duration::from_secs(30),
    Duration::from_secs(120),
    Duration::from_secs(600),
];
/// The archive's size assumed before the first download (space check).
const EXPECTED: u64 = 16 * 1024 * 1024;
/// Free space asked for: this many times the archive's size (the download,
/// the unpacked build beside the old one).
const SPACE_FACTOR: u64 = 3;

/// One installed build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    pub dir: PathBuf,
    /// `soloist --version`'s first line ("" for a build put there by hand).
    pub version: String,
    /// When it was downloaded.
    pub fetched: SystemTime,
    /// When it expires, as Soloist said in its log ("client expires in N
    /// days"); None until it did.
    pub expires: Option<SystemTime>,
}

impl Build {
    /// Soloist's own word, else the download date + `VALID_FOR`.
    pub fn valid_until(&self) -> SystemTime {
        self.expires.unwrap_or(self.fetched + VALID_FOR)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallError {
    /// No answer, a timeout, an HTTP error, or curl gave up.
    Network,
    TooBig,
    /// Truncated, not a tar, a path leaving the build, a link, no `soloist`.
    BadArchive,
    /// `soloist` did not run (`--version` or `setup-api-key` failed).
    WontRun,
    NoSpace,
    Cancelled,
    /// The key is not shaped like one (`key_looks_valid`).
    BadKey,
    /// Any other file error.
    Io,
}

impl std::fmt::Display for InstallError {
    // Fixed texts: an error never carries a path, a URL or the key.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            InstallError::Network => "download failed",
            InstallError::TooBig => "download too big",
            InstallError::BadArchive => "broken or unsafe archive",
            InstallError::WontRun => "soloist does not run",
            InstallError::NoSpace => "not enough space",
            InstallError::Cancelled => "cancelled",
            InstallError::BadKey => "not a key",
            InstallError::Io => "file error",
        })
    }
}

impl std::error::Error for InstallError {}

fn io_err(e: io::Error) -> InstallError {
    match e.raw_os_error() {
        Some(libc::ENOSPC) | Some(libc::EDQUOT) => InstallError::NoSpace,
        _ => InstallError::Io,
    }
}

/// Where the build comes from: Spotify's CDN in the console, a fake in
/// tests. `free` tells the free bytes under a path.
pub struct Source<'a> {
    pub url: &'a str,
    pub http: &'a dyn Http,
    pub free: fn(&Path) -> Option<u64>,
}

impl<'a> Source<'a> {
    pub fn cdn(http: &'a dyn Http) -> Self {
        Source {
            url: CDN,
            http,
            free: free_space,
        }
    }
}

/// The system curl for `CDN` (https only, `CDN_HOSTS` only), its
/// temporary file under `<root>/tmp`.
pub fn cdn_client(root: &Path) -> Curl {
    Curl {
        tmp: root.join("tmp"),
        user_agent: "ArcherPlayer (ArcherOS)".into(),
        hosts: CDN_HOSTS,
    }
}

/// Free bytes for an unprivileged user under `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c is NUL-terminated, s a valid out-parameter.
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    Some(s.f_bavail as u64 * s.f_frsize as u64)
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn from_secs(s: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(s)
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Meta {
    #[serde(default)]
    version: String,
    #[serde(default)]
    fetched: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expires: Option<u64>,
    #[serde(default)]
    size: u64,
}

fn read_meta(dir: &Path) -> Option<Meta> {
    let text = fs::read_to_string(dir.join("build.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_meta(dir: &Path, meta: &Meta) -> io::Result<()> {
    let tmp = dir.join("build.json.tmp");
    fs::write(&tmp, serde_json::to_vec(meta).map_err(io::Error::other)?)?;
    fs::rename(tmp, dir.join("build.json"))
}

/// A build put in `current/` by hand (no `build.json`): dated by when the
/// file got there.
fn legacy_meta(dir: &Path) -> Option<Meta> {
    let m = fs::metadata(dir.join("soloist")).ok()?;
    Some(Meta {
        fetched: m.ctime().max(0) as u64,
        ..Meta::default()
    })
}

/// The build in use (`<root>/current`), None when there is none.
pub fn current(root: &Path) -> Option<Build> {
    let link = root.join("current");
    if !link.join("soloist").is_file() {
        return None;
    }
    let dir = fs::canonicalize(&link).ok()?;
    let meta = read_meta(&dir).or_else(|| legacy_meta(&dir))?;
    Some(Build {
        dir,
        version: meta.version,
        fetched: from_secs(meta.fetched),
        expires: meta.expires.map(from_secs),
    })
}

/// Time to fetch a new build: less than `VALID_FOR - RENEW_AT` left.
pub fn renew_due(b: &Build, now: SystemTime) -> bool {
    now + (VALID_FOR - RENEW_AT) >= b.valid_until()
}

/// Reads Soloist's "client expires in N days" (or hours, minutes,
/// seconds) and keeps the date with the build in use; true when it did.
pub fn note_expiry(root: &Path, line: &str) -> bool {
    let Some(rest) = line.split("client expires in ").nth(1) else {
        return false;
    };
    let mut words = rest.split(|c: char| c.is_whitespace() || c == ',');
    let Some(n) = words.next().and_then(|w| w.parse::<u64>().ok()) else {
        return false;
    };
    let unit = match words.next().unwrap_or("").trim_end_matches('s') {
        "day" => 86_400,
        "hour" => 3_600,
        "minute" => 60,
        "second" => 1,
        _ => return false,
    };
    let Ok(dir) = fs::canonicalize(root.join("current")) else {
        return false;
    };
    let Some(mut meta) = read_meta(&dir).or_else(|| legacy_meta(&dir)) else {
        return false;
    };
    meta.expires = Some(secs(SystemTime::now()) + n.saturating_mul(unit));
    match write_meta(&dir, &meta) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("soloist: build.json: {e}");
            false
        }
    }
}

/// Downloads Soloist from Spotify's server and installs it (see
/// `install_from`).
pub fn install(
    root: &Path,
    http: &dyn Http,
    progress: &mut dyn FnMut(u8),
    cancel: &AtomicBool,
) -> Result<Build, InstallError> {
    install_from(root, &Source::cdn(http), progress, cancel)
}

/// `install`, trying again after each of `RENEW_RETRY`'s waits while the
/// error is one waiting can fix (network, a broken download).
pub fn renew(
    root: &Path,
    http: &dyn Http,
    progress: &mut dyn FnMut(u8),
    cancel: &AtomicBool,
) -> Result<Build, InstallError> {
    let mut sleep = |d: Duration| {
        let end = Instant::now() + d;
        while Instant::now() < end && !cancel.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
        }
    };
    renew_from(
        root,
        &Source::cdn(http),
        progress,
        cancel,
        &RENEW_RETRY,
        &mut sleep,
    )
}

/// `renew` with its source, waits and sleep given (tests).
pub fn renew_from(
    root: &Path,
    src: &Source,
    progress: &mut dyn FnMut(u8),
    cancel: &AtomicBool,
    waits: &[Duration],
    sleep: &mut dyn FnMut(Duration),
) -> Result<Build, InstallError> {
    let mut tries = waits.iter();
    loop {
        match install_from(root, src, progress, cancel) {
            Err(e @ (InstallError::Network | InstallError::BadArchive)) => {
                let Some(wait) = tries.next() else {
                    return Err(e);
                };
                log::warn!("soloist download: {e}, again in {}s", wait.as_secs());
                sleep(*wait);
                if cancel.load(Relaxed) {
                    return Err(InstallError::Cancelled);
                }
            }
            r => return r,
        }
    }
}

/// Download, check, unpack into `builds/<stamp>.tmp`, run `--version`,
/// rename to `builds/<stamp>` and point `current` at it. On any error
/// nothing new stays and the build in use is untouched.
pub fn install_from(
    root: &Path,
    src: &Source,
    progress: &mut dyn FnMut(u8),
    cancel: &AtomicBool,
) -> Result<Build, InstallError> {
    let mut shown = 0u8;
    let mut tell = |p: u8| {
        if p > shown {
            shown = p;
            progress(p);
        }
    };
    if cancel.load(Relaxed) {
        return Err(InstallError::Cancelled);
    }
    let builds = root.join("builds");
    let tmp = root.join("tmp");
    for d in [&builds, &tmp] {
        fs::create_dir_all(d).map_err(io_err)?;
    }
    clean_leftovers(&builds, &tmp);

    let expected = current(root)
        .and_then(|b| read_meta(&b.dir))
        .map(|m| m.size)
        .filter(|&s| s > 0)
        .unwrap_or(EXPECTED);
    let enough = |size: u64| (src.free)(root).is_none_or(|f| f >= size * SPACE_FACTOR);
    if !enough(expected) {
        return Err(InstallError::NoSpace);
    }

    let mut seen = |n: u64| tell((n.saturating_mul(90) / expected).min(90) as u8);
    let body = match src
        .http
        .get_watched(src.url, MAX_DOWNLOAD, cancel, &mut seen)
    {
        Ok(r) if r.status == 200 => r.body,
        Ok(r) => {
            log::warn!("soloist download: HTTP {}", r.status);
            return Err(InstallError::Network);
        }
        Err(NetError::Cancelled) => return Err(InstallError::Cancelled),
        Err(_) => return Err(InstallError::Network),
    };
    if cancel.load(Relaxed) {
        return Err(InstallError::Cancelled);
    }
    if body.len() as u64 > MAX_DOWNLOAD {
        return Err(InstallError::TooBig);
    }
    if !enough(body.len() as u64) {
        return Err(InstallError::NoSpace);
    }
    tell(90);

    let now = SystemTime::now();
    let mut stamp = secs(now).to_string();
    let mut n = 1;
    while builds.join(&stamp).exists() || builds.join(format!("{stamp}.tmp")).exists() {
        stamp = format!("{}-{n}", secs(now));
        n += 1;
    }
    let staging = builds.join(format!("{stamp}.tmp"));
    let done = (|| {
        unpack(&body, &staging, cancel)?;
        tell(95);
        let version = run_version(&staging.join("soloist"))?;
        let meta = Meta {
            version,
            fetched: secs(now),
            expires: None,
            size: body.len() as u64,
        };
        write_meta(&staging, &meta).map_err(io_err)?;
        Ok(meta)
    })();
    let meta = match done {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    drop(body);
    let dir = builds.join(&stamp);
    if let Err(e) = fs::rename(&staging, &dir) {
        let _ = fs::remove_dir_all(&staging);
        return Err(io_err(e));
    }
    if let Err(e) = point_current(root, &stamp) {
        let _ = fs::remove_dir_all(&dir);
        return Err(io_err(e));
    }
    log::info!("soloist: build {} installed", meta.version);
    tell(100);
    Ok(Build {
        dir: fs::canonicalize(&dir).unwrap_or(dir),
        version: meta.version,
        fetched: from_secs(meta.fetched),
        expires: None,
    })
}

/// Half-done builds and downloads of an earlier run.
fn clean_leftovers(builds: &Path, tmp: &Path) {
    if let Ok(d) = fs::read_dir(builds) {
        for e in d.flatten() {
            if e.file_name().to_string_lossy().ends_with(".tmp") {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
    if let Ok(d) = fs::read_dir(tmp) {
        for e in d.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// `current` → `builds/<stamp>`, swapped atomically. A `current` folder
/// put there by hand becomes a build of its own first (pruned later).
fn point_current(root: &Path, stamp: &str) -> io::Result<()> {
    let link = root.join("current");
    if fs::symlink_metadata(&link).is_ok_and(|m| m.is_dir()) {
        let legacy = format!("legacy-{}", secs(SystemTime::now()));
        fs::rename(&link, root.join("builds").join(&legacy))?;
    }
    let new = root.join("current.new");
    let _ = fs::remove_file(&new);
    std::os::unix::fs::symlink(Path::new("builds").join(stamp), &new)?;
    fs::rename(&new, &link)
}

/// Removes every build but the one in use (and leftovers); the supervisor
/// calls it once the new Soloist answered.
pub fn prune(root: &Path) -> io::Result<()> {
    let keep = fs::read_link(root.join("current"))
        .ok()
        .and_then(|t| t.file_name().map(|n| n.to_os_string()));
    let builds = root.join("builds");
    let d = match fs::read_dir(&builds) {
        Ok(d) => d,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for e in d.flatten() {
        let name = e.file_name();
        let in_use = keep.as_ref() == Some(&name);
        // Without a link, `current` is a folder of its own: every build
        // here is a leftover.
        if !in_use {
            fs::remove_dir_all(e.path())?;
        }
    }
    Ok(())
}

/// `<bin> --version` within `RUN_TIMEOUT`, exit 0; its first line.
fn run_version(bin: &Path) -> Result<String, InstallError> {
    let out = run(bin, &["--version"], None, true)?;
    let line = String::from_utf8_lossy(&out)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect();
    Ok(line)
}

/// Runs `bin args` with a clean environment, `stdin` written then closed,
/// stderr dropped, stdout kept (bounded) only when `keep_out`. Exit 0
/// within `RUN_TIMEOUT`, else `WontRun`.
fn run(
    bin: &Path,
    args: &[&str],
    stdin: Option<&[u8]>,
    keep_out: bool,
) -> Result<Vec<u8>, InstallError> {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(if keep_out {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::null())
        .process_group(0);
    if let Some(home) = std::env::var_os("HOME") {
        cmd.env("HOME", home);
    }
    // A file just written can be "busy" for a moment when another thread
    // forked meanwhile (its copy of the descriptor lives until exec).
    let mut tries = 0;
    let mut child = loop {
        match cmd.spawn() {
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            r => break r.map_err(|_| InstallError::WontRun)?,
        }
    };
    if let (Some(data), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(data);
    }
    let reader = child.stdout.take().map(|out| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.take(64 * 1024).read_to_end(&mut buf);
            buf
        })
    });
    let end = Instant::now() + RUN_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            _ => break None,
        }
    };
    if status.is_none() {
        // SAFETY: the group the child leads (process_group(0)).
        unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
        let _ = child.wait();
    }
    let out = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    match status {
        Some(s) if s.success() => Ok(out),
        _ => Err(InstallError::WontRun),
    }
}

/// A shape check before anything runs: trimmed, 8 to 128 of
/// `[A-Za-z0-9_-]`.
pub fn key_looks_valid(key: &str) -> bool {
    let k = key.trim();
    (8..=128).contains(&k.len())
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Where `setup-api-key` leaves the key, under `<root>/data`: Soloist
/// 2.0 (2.0.0.24 on the RG43V Pro, 2026-12-11) in `credentials/api_key`,
/// the builds before it in `soloist.api_key`.
pub const KEY_FILES: [&str; 2] = ["credentials/api_key", "soloist.api_key"];

/// The saved key's file, if Soloist saved one.
pub fn key_file(root: &Path) -> Option<PathBuf> {
    let data = root.join("data");
    KEY_FILES.iter().map(|f| data.join(f)).find(|p| p.is_file())
}

/// The saved key, trimmed (the supervisor keeps it out of the log).
pub fn read_key(root: &Path) -> Option<String> {
    let key = fs::read_to_string(key_file(root)?).ok()?;
    Some(key.trim().to_owned()).filter(|k| !k.is_empty())
}

/// Saves the key with `soloist setup-api-key --data-dir <root>/data`, the
/// key on its stdin (never in argv). `data/` is 0700, the key file 0600
/// and its folder 0700 ([`KEY_FILES`]). Neither the key nor Soloist's
/// output is logged or returned.
pub fn set_key(root: &Path, key: &str) -> Result<(), InstallError> {
    let key = key.trim();
    if !key_looks_valid(key) {
        return Err(InstallError::BadKey);
    }
    let bin = root.join("current/soloist");
    if !bin.is_file() {
        return Err(InstallError::WontRun);
    }
    let data = root.join("data");
    fs::create_dir_all(&data).map_err(io_err)?;
    fs::set_permissions(&data, fs::Permissions::from_mode(0o700)).map_err(io_err)?;
    let data_arg = data.to_str().ok_or(InstallError::Io)?;
    let mut input = Vec::with_capacity(key.len() + 1);
    input.extend_from_slice(key.as_bytes());
    input.push(b'\n');
    let r = run(
        &bin,
        &["setup-api-key", "--data-dir", data_arg],
        Some(&input),
        false,
    );
    input.fill(0);
    r?;
    // Soloist makes the key's file and folder world-readable: root only.
    if let Some(file) = key_file(root) {
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).map_err(io_err)?;
        if let Some(dir) = file.parent().filter(|d| *d != data) {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(io_err)?;
        }
    }
    log::info!("soloist: key saved");
    Ok(())
}

/// "Esquecer chave": the key, the pairing, the builds, the cache, the
/// name and the Web API tokens: the whole root.
pub fn forget(root: &Path) -> io::Result<()> {
    match fs::remove_dir_all(root) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------- tar

/// The archive (gzip or plain tar) into `dest`, which must not exist yet.
fn unpack(data: &[u8], dest: &Path, cancel: &AtomicBool) -> Result<(), InstallError> {
    fs::create_dir(dest).map_err(io_err)?;
    let reader: Box<dyn Read + '_> = if data.starts_with(&[0x1f, 0x8b]) {
        Box::new(flate2::read::MultiGzDecoder::new(data))
    } else {
        Box::new(data)
    };
    let mut tar = TarReader {
        r: reader,
        budget: MAX_BUILD,
    };
    tar.extract(dest, cancel)?;
    if !fs::symlink_metadata(dest.join("soloist")).is_ok_and(|m| m.is_file()) {
        return Err(InstallError::BadArchive);
    }
    Ok(())
}

struct TarReader<R> {
    r: R,
    budget: u64,
}

fn bad<E>(_: E) -> InstallError {
    InstallError::BadArchive
}

/// A NUL-terminated header field.
fn field(b: &[u8]) -> &[u8] {
    b.split(|&c| c == 0).next().unwrap_or(b)
}

fn octal_field(b: &[u8]) -> Result<u64, InstallError> {
    let s = std::str::from_utf8(field(b)).map_err(bad)?.trim();
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(s, 8).map_err(bad)
}

/// The path inside the build: relative, no `..`; "" for the root itself.
fn safe_path(name: &[u8]) -> Result<PathBuf, InstallError> {
    let name = std::str::from_utf8(name).map_err(bad)?;
    if name.starts_with('/') {
        return Err(InstallError::BadArchive);
    }
    let mut out = PathBuf::new();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(InstallError::BadArchive),
            p if p.chars().any(|c| c.is_control() || c == '\\') => {
                return Err(InstallError::BadArchive)
            }
            p => out.push(p),
        }
    }
    Ok(out)
}

impl<R: Read> TarReader<R> {
    fn block(&mut self) -> Result<[u8; 512], InstallError> {
        let mut b = [0u8; 512];
        self.r.read_exact(&mut b).map_err(bad)?;
        Ok(b)
    }

    /// `size` bytes of an extended header (bounded), then its padding.
    fn small(&mut self, size: u64, cap: u64) -> Result<Vec<u8>, InstallError> {
        if size > cap {
            return Err(InstallError::BadArchive);
        }
        let mut v = vec![0u8; size as usize];
        self.r.read_exact(&mut v).map_err(bad)?;
        self.skip(pad(size))?;
        Ok(v)
    }

    fn skip(&mut self, n: u64) -> Result<(), InstallError> {
        let got = io::copy(&mut (&mut self.r).take(n), &mut io::sink()).map_err(bad)?;
        if got != n {
            return Err(InstallError::BadArchive);
        }
        Ok(())
    }

    fn extract(&mut self, dest: &Path, cancel: &AtomicBool) -> Result<(), InstallError> {
        let mut long_name: Option<Vec<u8>> = None;
        loop {
            if cancel.load(Relaxed) {
                return Err(InstallError::Cancelled);
            }
            let h = self.block()?;
            if h.iter().all(|&b| b == 0) {
                return Ok(());
            }
            let stored = octal_field(&h[148..156])?;
            let sum: u64 = h
                .iter()
                .enumerate()
                .map(|(i, &b)| {
                    if (148..156).contains(&i) {
                        32
                    } else {
                        b as u64
                    }
                })
                .sum();
            if stored != sum {
                return Err(InstallError::BadArchive);
            }
            if h[124] & 0x80 != 0 {
                // base-256 size: only for files past 8 GB.
                return Err(InstallError::TooBig);
            }
            let size = octal_field(&h[124..136])?;
            let kind = h[156];
            match kind {
                b'L' => {
                    let v = self.small(size, 4096)?;
                    long_name = Some(field(&v).to_vec());
                    continue;
                }
                b'x' => {
                    let v = self.small(size, 64 * 1024)?;
                    if let Some(p) = pax_path(&v) {
                        long_name = Some(p);
                    }
                    continue;
                }
                b'g' => {
                    self.small(size, 64 * 1024)?;
                    continue;
                }
                _ => {}
            }
            let name = match long_name.take() {
                Some(n) => n,
                None => {
                    let name = field(&h[0..100]);
                    let prefix = field(&h[345..500]);
                    if &h[257..262] == b"ustar" && !prefix.is_empty() {
                        [prefix, b"/", name].concat()
                    } else {
                        name.to_vec()
                    }
                }
            };
            let rel = safe_path(&name)?;
            match kind {
                b'0' | 0 | b'7' => {
                    if rel.as_os_str().is_empty() {
                        return Err(InstallError::BadArchive);
                    }
                    if size > self.budget {
                        return Err(InstallError::TooBig);
                    }
                    self.budget -= size;
                    let mode = octal_field(&h[100..108])?;
                    self.file(&dest.join(&rel), size, mode)?;
                    self.skip(pad(size))?;
                }
                b'5' => {
                    if !rel.as_os_str().is_empty() {
                        fs::create_dir_all(dest.join(&rel)).map_err(io_err)?;
                    }
                    self.skip(size + pad(size))?;
                }
                // Links (hard and symbolic), devices, FIFOs, anything else.
                _ => return Err(InstallError::BadArchive),
            }
        }
    }

    fn file(&mut self, path: &Path, size: u64, mode: u64) -> Result<(), InstallError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io_err)?;
        }
        let perm = if mode & 0o111 != 0 { 0o755 } else { 0o644 };
        let mut f: File = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(perm)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
            .map_err(|e| match e.kind() {
                ErrorKind::AlreadyExists => InstallError::BadArchive,
                _ => io_err(e),
            })?;
        let mut src = (&mut self.r).take(size);
        let mut buf = vec![0u8; 64 * 1024];
        let mut copied = 0u64;
        loop {
            let n = match src.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err(InstallError::BadArchive),
            };
            f.write_all(&buf[..n]).map_err(io_err)?;
            copied += n as u64;
        }
        if copied != size {
            return Err(InstallError::BadArchive);
        }
        Ok(())
    }
}

fn pad(size: u64) -> u64 {
    (512 - size % 512) % 512
}

/// `path=` of a pax extended header ("<len> path=<value>\n" records).
fn pax_path(v: &[u8]) -> Option<Vec<u8>> {
    let mut rest = v;
    while !rest.is_empty() {
        let sp = rest.iter().position(|&c| c == b' ')?;
        let len: usize = std::str::from_utf8(&rest[..sp]).ok()?.parse().ok()?;
        if len <= sp || len > rest.len() {
            return None;
        }
        let rec = &rest[sp + 1..len];
        let rec = rec.strip_suffix(b"\n").unwrap_or(rec);
        if let Some(p) = rec.strip_prefix(b"path=") {
            return Some(p.to_vec());
        }
        rest = &rest[len..];
    }
    None
}
