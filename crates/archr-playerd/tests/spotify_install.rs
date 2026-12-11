//! Installing and renewing Soloist (plan 4, Task 4) and keeping the key
//! secret. No network: archives are built here, served by a fake `Http`
//! or a local HTTP server, and `soloist` is a shell script inside them.

use archr_playerd::spotify::install::{
    self, current, forget, key_looks_valid, prune, renew_due, renew_from, set_key, Build,
    InstallError, Source, MAX_DOWNLOAD, RENEW_AT, VALID_FOR,
};
use archr_scraper::{Curl, Http, NetError, Response, ANY_HOST_LAN};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, SystemTime};

// ---------------------------------------------------------------- log

static LOG: Mutex<String> = Mutex::new(String::new());

struct Capture;
impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        LOG.lock().unwrap().push_str(&format!("{}\n", r.args()));
    }
    fn flush(&self) {}
}

fn capture_log() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        log::set_logger(&Capture).unwrap();
        log::set_max_level(log::LevelFilter::Trace);
    });
}

// ---------------------------------------------------------------- archives

enum Entry<'a> {
    File(&'a str, &'a [u8], u32),
    Dir(&'a str),
    Symlink(&'a str, &'a str),
    Hardlink(&'a str, &'a str),
}

fn octal(field: &mut [u8], value: u64) {
    let s = format!("{:0width$o}\0", value, width = field.len() - 1);
    field.copy_from_slice(s.as_bytes());
}

fn header(name: &str, kind: u8, size: u64, mode: u32, link: &str) -> [u8; 512] {
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    octal(&mut h[100..108], mode as u64);
    octal(&mut h[108..116], 0);
    octal(&mut h[116..124], 0);
    octal(&mut h[124..136], size);
    octal(&mut h[136..148], 946_684_800);
    h[156] = kind;
    h[157..157 + link.len()].copy_from_slice(link.as_bytes());
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[148..156].copy_from_slice(b"        ");
    let sum: u32 = h.iter().map(|&b| b as u32).sum();
    let s = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(s.as_bytes());
    h
}

fn tar(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    for e in entries {
        match e {
            Entry::File(name, body, mode) => {
                out.extend_from_slice(&header(name, b'0', body.len() as u64, *mode, ""));
                out.extend_from_slice(body);
                out.resize(out.len().div_ceil(512) * 512, 0);
            }
            Entry::Dir(name) => out.extend_from_slice(&header(name, b'5', 0, 0o755, "")),
            Entry::Symlink(name, to) => out.extend_from_slice(&header(name, b'2', 0, 0o777, to)),
            Entry::Hardlink(name, to) => out.extend_from_slice(&header(name, b'1', 0, 0o644, to)),
        }
    }
    out.extend_from_slice(&[0u8; 1024]);
    out
}

fn gz(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

/// A Soloist that answers `--version` with `version`, and records what
/// `setup-api-key` gets (argv and stdin next to itself), saving the key
/// where Soloist does and echoing it on stderr (as a careless program
/// might) before exiting with `rc`.
fn fake_soloist(version: &str, rc: i32) -> String {
    fake_soloist_at(version, rc, "soloist.api_key")
}

/// `fake_soloist` saving the key at `<data>/<file>`, its folders made with
/// the default modes (what Soloist 2.0 leaves: a 0755 folder, a 0644 file).
fn fake_soloist_at(version: &str, rc: i32, file: &str) -> String {
    format!(
        "#!/bin/sh\n\
         case \"$1\" in\n\
         --version) echo '{version}'; exit 0 ;;\n\
         setup-api-key)\n\
           printf '%s\\n' \"$@\" > \"$0.argv\"\n\
           cat > \"$0.stdin\"\n\
           mkdir -p \"$(dirname \"$3/{file}\")\"\n\
           cp \"$0.stdin\" \"$3/{file}\"\n\
           echo \"saved $(cat \"$0.stdin\")\" >&2\n\
           echo \"saved $(cat \"$0.stdin\")\"\n\
           exit {rc} ;;\n\
         esac\n\
         exit 1\n"
    )
}

fn good_archive(version: &str) -> Vec<u8> {
    let script = fake_soloist(version, 0);
    gz(&tar(&[
        Entry::Dir("./"),
        Entry::File("./soloist", script.as_bytes(), 0o755),
        Entry::File("./CHANGELOG.md", b"# Soloist Changelog\n", 0o644),
    ]))
}

// ---------------------------------------------------------------- http

/// Serves one body for every GET; counts the calls; fails the first
/// `fail_first` of them.
struct Serve {
    body: Vec<u8>,
    calls: AtomicUsize,
    fail_first: usize,
}

impl Serve {
    fn new(body: Vec<u8>) -> Self {
        Serve {
            body,
            calls: AtomicUsize::new(0),
            fail_first: 0,
        }
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Http for Serve {
    fn get(&self, url: &str, limit: u64, cancel: &AtomicBool) -> Result<Response, NetError> {
        self.get_watched(url, limit, cancel, &mut |_| {})
    }
    fn get_watched(
        &self,
        _url: &str,
        _limit: u64,
        _cancel: &AtomicBool,
        seen: &mut dyn FnMut(u64),
    ) -> Result<Response, NetError> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        if n < self.fail_first {
            return Err(NetError::Failed);
        }
        seen(self.body.len() as u64 / 2);
        seen(self.body.len() as u64);
        Ok(Response {
            status: 200,
            body: self.body.clone(),
        })
    }
}

fn plenty(_: &Path) -> Option<u64> {
    Some(1 << 40)
}

fn src<'a>(http: &'a dyn Http) -> Source<'a> {
    Source {
        url: "https://example.invalid/soloist.tar.gz",
        http,
        free: plenty,
    }
}

fn root(name: &str) -> PathBuf {
    let r = std::env::temp_dir().join(format!("archr-inst-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(&r).unwrap();
    r
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

fn install_good(r: &Path, version: &str) -> Build {
    let http = Serve::new(good_archive(version));
    install::install_from(r, &src(&http), &mut |_| {}, &no()).expect("installs")
}

fn builds(r: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(r.join("builds"))
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

// ---------------------------------------------------------------- tests

#[test]
fn good_archive_installs_and_swaps() {
    let r = root("good");
    let mut seen = Vec::new();
    let http = Serve::new(good_archive("soloist 2.0.0.15"));
    let b = install::install_from(&r, &src(&http), &mut |p| seen.push(p), &no()).unwrap();
    assert_eq!(b.version, "soloist 2.0.0.15");
    assert!(r.join("current/soloist").exists());
    assert!(r.join("current/CHANGELOG.md").exists());
    let mode = std::fs::metadata(r.join("current/soloist"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111, "soloist is executable");
    let cur = current(&r).expect("a current build");
    assert_eq!(cur.version, "soloist 2.0.0.15");
    assert_eq!(cur.dir, b.dir);
    let age = SystemTime::now().duration_since(cur.fetched).unwrap();
    assert!(age < Duration::from_secs(60));
    assert_eq!(*seen.last().unwrap(), 100);
    assert!(
        seen.windows(2).all(|w| w[0] <= w[1]),
        "progress only grows: {seen:?}"
    );
    assert!(
        !r.join("tmp")
            .read_dir()
            .is_ok_and(|mut d| d.next().is_some()),
        "tmp left empty"
    );

    // A second install swaps `current`; the old build stays until pruned.
    std::thread::sleep(Duration::from_millis(1100));
    let b2 = install_good(&r, "soloist 2.0.0.16");
    assert_ne!(b2.dir, b.dir);
    assert_eq!(current(&r).unwrap().version, "soloist 2.0.0.16");
    assert_eq!(builds(&r).len(), 2, "old build kept until the new one ran");
    prune(&r).unwrap();
    assert_eq!(builds(&r).len(), 1);
    assert_eq!(current(&r).unwrap().version, "soloist 2.0.0.16");
}

#[test]
fn dotdot_absolute_and_symlink_out_refused() {
    let script = fake_soloist("v", 0);
    let s = script.as_bytes();
    let hostile: Vec<(&str, Vec<u8>)> = vec![
        (
            "dotdot",
            tar(&[
                Entry::File("soloist", s, 0o755),
                Entry::File("../x", b"x", 0o644),
            ]),
        ),
        (
            "dotdot-inner",
            tar(&[
                Entry::File("soloist", s, 0o755),
                Entry::File("a/../../x", b"x", 0o644),
            ]),
        ),
        (
            "absolute",
            tar(&[
                Entry::File("soloist", s, 0o755),
                Entry::File("/tmp/x", b"x", 0o644),
            ]),
        ),
        (
            "symlink-out",
            tar(&[
                Entry::Symlink("lib", "/tmp"),
                Entry::File("lib/x", b"x", 0o644),
                Entry::File("soloist", s, 0o755),
            ]),
        ),
        (
            "symlink-up",
            tar(&[
                Entry::Symlink("up", "../.."),
                Entry::File("soloist", s, 0o755),
            ]),
        ),
        (
            "hardlink",
            tar(&[Entry::Hardlink("soloist", "/etc/passwd")]),
        ),
        ("no-soloist", tar(&[Entry::File("README", b"x", 0o644)])),
    ];
    for (name, t) in hostile {
        let r = root(&format!("hostile-{name}"));
        let http = Serve::new(gz(&t));
        let e = install::install_from(&r, &src(&http), &mut |_| {}, &no()).unwrap_err();
        assert_eq!(e, InstallError::BadArchive, "{name}");
        assert!(
            builds(&r).is_empty(),
            "{name}: nothing in builds/: {:?}",
            builds(&r)
        );
        assert!(current(&r).is_none(), "{name}");
        assert!(!r.join("x").exists() && !r.parent().unwrap().join("x").exists());
    }
}

#[test]
fn truncated_download_keeps_old_build() {
    let r = root("truncated");
    let old = install_good(&r, "old");
    let mut cut = good_archive("new");
    cut.truncate(cut.len() / 2);
    let http = Serve::new(cut);
    let e = install::install_from(&r, &src(&http), &mut |_| {}, &no()).unwrap_err();
    assert_eq!(e, InstallError::BadArchive);
    assert_eq!(current(&r).unwrap().dir, old.dir);
    assert_eq!(builds(&r).len(), 1, "half-installed build removed");
}

#[test]
fn plain_tar_is_taken_too() {
    let r = root("plain");
    let script = fake_soloist("plain", 0);
    let http = Serve::new(tar(&[Entry::File("soloist", script.as_bytes(), 0o755)]));
    let b = install::install_from(&r, &src(&http), &mut |_| {}, &no()).unwrap();
    assert_eq!(b.version, "plain");
}

#[test]
fn wont_run_keeps_old_build() {
    let r = root("wontrun");
    let old = install_good(&r, "old");
    let bad = gz(&tar(&[Entry::File(
        "soloist",
        b"#!/bin/sh\nexit 1\n",
        0o755,
    )]));
    let http = Serve::new(bad);
    let e = install::install_from(&r, &src(&http), &mut |_| {}, &no()).unwrap_err();
    assert_eq!(e, InstallError::WontRun);
    assert_eq!(current(&r).unwrap().dir, old.dir);
    assert_eq!(builds(&r).len(), 1);
}

#[test]
fn no_space_refused_before_download() {
    let r = root("nospace");
    let http = Serve::new(good_archive("v"));
    let tight = Source {
        free: |_| Some(10 << 20),
        ..src(&http)
    };
    let e = install::install_from(&r, &tight, &mut |_| {}, &no()).unwrap_err();
    assert_eq!(e, InstallError::NoSpace);
    assert_eq!(http.calls(), 0, "refused before downloading");
}

#[test]
fn archive_larger_than_it_should_be_is_too_big() {
    // A header claiming more than the build may hold (a gzip bomb's way).
    let r = root("toobig");
    let mut t = header("soloist", b'0', 300 << 20, 0o755, "").to_vec();
    t.extend_from_slice(&[0u8; 4096]);
    let http = Serve::new(gz(&t));
    let e = install::install_from(&r, &src(&http), &mut |_| {}, &no()).unwrap_err();
    assert_eq!(e, InstallError::TooBig);
    assert!(builds(&r).is_empty());
}

#[test]
fn cancelled_install_leaves_nothing() {
    let r = root("cancel");
    let http = Serve::new(good_archive("v"));
    let cancel = AtomicBool::new(true);
    let e = install::install_from(&r, &src(&http), &mut |_| {}, &cancel).unwrap_err();
    assert_eq!(e, InstallError::Cancelled);
    assert!(builds(&r).is_empty());
    assert!(current(&r).is_none());
}

#[test]
fn network_failure_is_network() {
    let r = root("net");
    let mut http = Serve::new(good_archive("v"));
    http.fail_first = 1;
    let e = install::install_from(&r, &src(&http), &mut |_| {}, &no()).unwrap_err();
    assert_eq!(e, InstallError::Network);
}

#[test]
fn renew_retries_with_waits() {
    let r = root("retry");
    let old = install_good(&r, "old");
    let mut http = Serve::new(good_archive("new"));
    http.fail_first = 2;
    let waits = [
        Duration::from_secs(30),
        Duration::from_secs(120),
        Duration::from_secs(600),
    ];
    let mut slept = Vec::new();
    let b = renew_from(&r, &src(&http), &mut |_| {}, &no(), &waits, &mut |d| {
        slept.push(d)
    })
    .unwrap();
    assert_eq!(b.version, "new");
    assert_eq!(slept, vec![waits[0], waits[1]]);
    assert_eq!(http.calls(), 3);
    assert_ne!(current(&r).unwrap().dir, old.dir);
}

#[test]
fn renew_gives_up_after_the_last_wait() {
    let r = root("giveup");
    let old = install_good(&r, "old");
    let mut http = Serve::new(good_archive("new"));
    http.fail_first = 100;
    let waits = [Duration::from_secs(1), Duration::from_secs(2)];
    let mut slept = Vec::new();
    let e = renew_from(&r, &src(&http), &mut |_| {}, &no(), &waits, &mut |d| {
        slept.push(d)
    })
    .unwrap_err();
    assert_eq!(e, InstallError::Network);
    assert_eq!(http.calls(), 3);
    assert_eq!(current(&r).unwrap().dir, old.dir, "old build kept");
}

#[test]
fn renew_does_not_retry_what_waiting_cannot_fix() {
    let r = root("noretry");
    let http = Serve::new(good_archive("v"));
    let tight = Source {
        free: |_| Some(1),
        ..src(&http)
    };
    let mut slept = 0;
    let e = renew_from(
        &r,
        &tight,
        &mut |_| {},
        &no(),
        &[Duration::from_secs(1)],
        &mut |_| slept += 1,
    )
    .unwrap_err();
    assert_eq!(e, InstallError::NoSpace);
    assert_eq!(slept, 0);
}

#[test]
fn renew_due_at_80_days() {
    let now = SystemTime::now();
    let at = |days: u64| Build {
        dir: PathBuf::from("/x"),
        version: String::new(),
        fetched: now - Duration::from_secs(days * 86_400),
        expires: None,
    };
    assert_eq!(RENEW_AT, Duration::from_secs(80 * 86_400));
    assert_eq!(VALID_FOR, Duration::from_secs(90 * 86_400));
    assert!(!renew_due(&at(0), now));
    assert!(!renew_due(&at(79), now));
    assert!(renew_due(&at(80), now));
    assert!(renew_due(&at(95), now));
    assert_eq!(at(0).valid_until(), now + VALID_FOR);
    // Soloist's own word on the expiry wins over the download date.
    let mut b = at(0);
    b.expires = Some(now + Duration::from_secs(5 * 86_400));
    assert!(renew_due(&b, now), "5 days left");
    assert_eq!(b.valid_until(), now + Duration::from_secs(5 * 86_400));
}

#[test]
fn expiry_from_soloist_log() {
    let r = root("expiry");
    install_good(&r, "v");
    assert!(install::note_expiry(
        &r,
        "2026-12-11 10:57:33.938: client expires in 87 days"
    ));
    let left = current(&r)
        .unwrap()
        .valid_until()
        .duration_since(SystemTime::now())
        .unwrap();
    assert!(left > Duration::from_secs(86 * 86_400) && left <= Duration::from_secs(87 * 86_400));
    assert!(install::note_expiry(
        &r,
        "x: client expires in 1 day, update to continue using it"
    ));
    let b = current(&r).unwrap();
    assert!(renew_due(&b, SystemTime::now()));
    assert!(!install::note_expiry(&r, "logged in"));
}

#[test]
fn set_key_uses_stdin_not_argv() {
    capture_log();
    let r = root("setkey");
    install_good(&r, "v");
    let key = "a1b2c3d4e5f6a7b8c9d0";
    set_key(&r, &format!("  {key}\n")).unwrap();
    let argv = std::fs::read_to_string(r.join("current/soloist.argv")).unwrap();
    let stdin = std::fs::read_to_string(r.join("current/soloist.stdin")).unwrap();
    assert!(!argv.contains(key), "key in argv: {argv}");
    assert_eq!(stdin.trim(), key, "the trimmed key on stdin");
    assert_eq!(
        argv.lines().collect::<Vec<_>>(),
        vec![
            "setup-api-key",
            "--data-dir",
            r.join("data").to_str().unwrap()
        ]
    );
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&r.join("data/soloist.api_key")), 0o600);
    assert_eq!(mode(&r.join("data")), 0o700);
}

/// Soloist 2.0.0.24 (on the RG43V Pro, 2026-12-11) saves the key in
/// `<data>/credentials/api_key`, a 0644 file in a 0755 folder, not in
/// `soloist.api_key`: the key is found there and closed to root.
#[test]
fn set_key_finds_and_closes_soloist_2_key_file() {
    let r = root("setkey2");
    install_good(&r, "v");
    std::fs::write(
        r.join("current/soloist"),
        fake_soloist_at("v", 0, "credentials/api_key"),
    )
    .unwrap();
    assert_eq!(install::key_file(&r), None);
    let key = "a1b2c3d4e5f6a7b8c9d0";
    set_key(&r, key).unwrap();
    let file = r.join("data/credentials/api_key");
    assert_eq!(install::key_file(&r), Some(file.clone()));
    assert_eq!(install::read_key(&r).as_deref(), Some(key));
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(&r.join("data/credentials")), 0o700);
}

/// Builds before 2.0 kept the key in `<data>/soloist.api_key`: still found.
#[test]
fn key_file_finds_the_older_name() {
    let r = root("keyold");
    install_good(&r, "v");
    set_key(&r, "a1b2c3d4e5f6a7b8c9d0").unwrap();
    assert_eq!(install::key_file(&r), Some(r.join("data/soloist.api_key")));
    assert_eq!(
        install::read_key(&r).as_deref(),
        Some("a1b2c3d4e5f6a7b8c9d0")
    );
}

#[test]
fn key_never_in_logs_or_errors() {
    capture_log();
    let r = root("keylog");
    let key = "f00dfacecafe0123456789abcdef4242";
    // Install, a refused key, a failing setup-api-key: none may log it.
    install_good(&r, "v");
    let bad = format!("{key} x");
    let e = set_key(&r, &bad).unwrap_err();
    assert_eq!(e, InstallError::BadKey);
    std::fs::write(r.join("current/soloist"), fake_soloist("v", 3)).unwrap();
    let e = set_key(&r, key).unwrap_err();
    assert_eq!(e, InstallError::WontRun);
    for text in [format!("{e}"), format!("{e:?}")] {
        assert!(!text.contains(key), "{text}");
    }
    set_key(&r, &key[..20]).unwrap_err();
    let log = LOG.lock().unwrap().clone();
    assert!(
        !log.contains(key) && !log.contains(&key[..20]),
        "key in the log:\n{log}"
    );
}

#[test]
fn set_key_without_a_build_wont_run() {
    let r = root("nobuild");
    assert_eq!(
        set_key(&r, "abcdef123456").unwrap_err(),
        InstallError::WontRun
    );
}

#[test]
fn forget_removes_everything() {
    let r = root("forget");
    install_good(&r, "v");
    set_key(&r, "abcdef123456").unwrap();
    std::fs::create_dir_all(r.join("cache/x")).unwrap();
    std::fs::write(r.join("name"), "Meu console\n").unwrap();
    std::fs::write(r.join("webapi.json"), "{}").unwrap();
    forget(&r).unwrap();
    assert!(!r.exists() || std::fs::read_dir(&r).unwrap().next().is_none());
    forget(&r).unwrap(); // twice is fine
}

#[test]
fn key_validation() {
    assert!(key_looks_valid("0123456789ab"));
    assert!(key_looks_valid("  0123456789ab\n"));
    assert!(key_looks_valid("Ab_-09azAZ12"));
    assert!(!key_looks_valid("0123 456789ab"));
    assert!(!key_looks_valid(&"a".repeat(200)));
    assert!(key_looks_valid(&"a".repeat(128)));
    assert!(!key_looks_valid("1234567"));
    assert!(!key_looks_valid("01234567;rm"));
    assert!(!key_looks_valid(""));
}

#[test]
fn current_reads_a_build_without_build_json() {
    // Task 3's layout: a plain `current/soloist` put there by hand.
    let r = root("legacy");
    std::fs::create_dir_all(r.join("current")).unwrap();
    std::fs::write(r.join("current/soloist"), "#!/bin/sh\n").unwrap();
    let b = current(&r).expect("a build");
    assert_eq!(b.version, "");
    assert!(SystemTime::now().duration_since(b.fetched).unwrap() < Duration::from_secs(60));
    // Installing over it keeps it as a build until pruned.
    install_good(&r, "new");
    assert_eq!(current(&r).unwrap().version, "new");
    prune(&r).unwrap();
    assert_eq!(builds(&r).len(), 1);
}

// ---------------------------------------------------------------- local server

/// A one-request-at-a-time HTTP/1.0 server on 127.0.0.1: answers every
/// request with `head` then `body`. Returns the URL and the bytes sent.
fn serve_http(
    head: String,
    body: Vec<u8>,
    requests: usize,
) -> (String, std::thread::JoinHandle<usize>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let h = std::thread::spawn(move || {
        let mut sent = 0;
        for _ in 0..requests {
            let Ok((mut s, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let _ = s.write_all(head.as_bytes());
            for chunk in body.chunks(64 * 1024) {
                match s.write(chunk) {
                    Ok(n) => sent += n,
                    Err(_) => break,
                }
            }
        }
        sent
    });
    (
        format!("http://127.0.0.1:{port}/soloist_release_arm64.tar.gz"),
        h,
    )
}

fn curl(r: &Path) -> Curl {
    Curl {
        tmp: r.join("tmp"),
        user_agent: "test".into(),
        hosts: ANY_HOST_LAN,
    }
}

#[test]
fn download_from_a_local_server_installs() {
    let r = root("server");
    let body = good_archive("served");
    let head = format!(
        "HTTP/1.0 200 OK\r\nContent-Type: application/x-tar\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let (url, h) = serve_http(head, body, 1);
    let http = curl(&r);
    let source = Source {
        url: &url,
        http: &http,
        free: plenty,
    };
    let b = install::install_from(&r, &source, &mut |_| {}, &no()).unwrap();
    assert_eq!(b.version, "served");
    h.join().unwrap();
}

#[test]
fn server_404_is_network() {
    let r = root("404");
    let (url, h) = serve_http(
        "HTTP/1.0 404 Not Found\r\nContent-Length: 0\r\n\r\n".into(),
        Vec::new(),
        1,
    );
    let http = curl(&r);
    let source = Source {
        url: &url,
        http: &http,
        free: plenty,
    };
    assert_eq!(
        install::install_from(&r, &source, &mut |_| {}, &no()).unwrap_err(),
        InstallError::Network
    );
    h.join().unwrap();
    assert!(builds(&r).is_empty());
}

#[test]
fn over_max_download_is_refused_without_reading_it() {
    let r = root("huge");
    let head = format!(
        "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
        MAX_DOWNLOAD + 1
    );
    let (url, h) = serve_http(head, vec![0u8; 32 << 20], 1);
    let http = curl(&r);
    let source = Source {
        url: &url,
        http: &http,
        free: plenty,
    };
    let e = install::install_from(&r, &source, &mut |_| {}, &no()).unwrap_err();
    assert!(
        matches!(e, InstallError::Network | InstallError::TooBig),
        "{e:?}"
    );
    assert!(builds(&r).is_empty());
    let sent = h.join().unwrap();
    assert!(
        sent < (32 << 20),
        "curl stopped at the Content-Length ({sent} bytes went out)"
    );
}

#[test]
fn cdn_source_is_spotifys_https_only() {
    assert_eq!(
        install::CDN,
        "https://soloist-builds.spotifycdn.com/soloist_release_arm64.tar.gz"
    );
    let c = install::cdn_client(Path::new("/tmp/x"));
    assert!(archr_scraper::trusted_on(install::CDN, c.hosts));
    assert!(!archr_scraper::trusted_on(
        "http://soloist-builds.spotifycdn.com/x",
        c.hosts
    ));
    assert!(!archr_scraper::trusted_on(
        "https://evil.example/x",
        c.hosts
    ));
}
