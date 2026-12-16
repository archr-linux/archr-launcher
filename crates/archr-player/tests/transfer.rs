//! Wi-Fi Transfer (plan 5, Task 13; S19, F026, F143): the server the app
//! runs on the LAN while S19 is open. Every test runs the real server on
//! 127.0.0.1 (an ephemeral port) over a plain socket, with a temp roms
//! folder; nothing leaves the loopback and nothing outside the temp tree
//! is written.
use archr_player::transfer::{
    category_dir, clean_name, Bind, Category, Limits, TransferError, TransferEvent, TransferServer,
    EXTENSIONS, IDLE_STOP, MAX_FILE, RECEIVED_SHOWN, SLOW_READ, SPACE_RESERVE,
};
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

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

fn plenty(_: &Path) -> Option<u64> {
    Some(u64::MAX / 4)
}
fn little(_: &Path) -> Option<u64> {
    Some(1 << 20)
}

fn limits() -> Limits {
    Limits {
        free: plenty,
        ..Limits::default()
    }
}

fn local() -> Bind {
    Bind {
        ports: 0..=0,
        wrong_pin_delay: Duration::ZERO,
        ..TransferServer::default_bind(IpAddr::V4(Ipv4Addr::LOCALHOST))
    }
}

struct World {
    dir: tempfile::TempDir,
    roms: PathBuf,
    server: TransferServer,
}

fn world_with(bind: Bind, limits: Limits) -> World {
    capture_log();
    let dir = tempfile::tempdir().unwrap();
    let roms = dir.path().join("roms");
    fs::create_dir_all(&roms).unwrap();
    let server = TransferServer::start_with_limits("pt_BR", &roms, bind, limits).unwrap();
    World { dir, roms, server }
}

fn world() -> World {
    world_with(local(), limits())
}

impl World {
    fn addr(&self) -> SocketAddr {
        self.server.addr
    }
    fn pin(&self) -> String {
        digits(&self.server.pin)
    }
    /// The names in a folder, sorted.
    fn names(&self, dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
    fn music(&self) -> PathBuf {
        category_dir(Category::Music, &self.roms)
    }
}

fn digits(pin: &str) -> String {
    pin.chars().filter(char::is_ascii_digit).collect()
}

fn connect(addr: SocketAddr) -> TcpStream {
    let s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s
}

/// `raw` with the server's own `Host` (put in when it has none), as a
/// browser on the LAN sends it.
fn with_host(addr: SocketAddr, raw: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(raw).into_owned();
    if text.contains("\r\nHost:") {
        return raw.to_vec();
    }
    let (first, rest) = text.split_once("\r\n").unwrap_or((&text, ""));
    format!("{first}\r\nHost: {addr}\r\n{rest}").into_bytes()
}

/// The status code and the whole answer of one request.
fn request(addr: SocketAddr, raw: &[u8]) -> (u16, String) {
    request_raw(addr, &with_host(addr, raw))
}

/// The request exactly as given (no `Host` added).
fn request_raw(addr: SocketAddr, raw: &[u8]) -> (u16, String) {
    let mut s = connect(addr);
    s.write_all(raw).unwrap();
    read_answer(&mut s)
}

fn read_answer(s: &mut TcpStream) -> (u16, String) {
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let code = text
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (code, text)
}

fn get(addr: SocketAddr, path: &str, pin: Option<&str>) -> (u16, String) {
    let pin = pin.map(|p| format!("X-Pin: {p}\r\n")).unwrap_or_default();
    request(
        addr,
        format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\n{pin}\r\n").as_bytes(),
    )
}

fn head_of(addr: SocketAddr, category: &str, name: &str, pin: Option<&str>, len: usize) -> String {
    let pin = pin.map(|p| format!("X-Pin: {p}\r\n")).unwrap_or_default();
    format!(
        "POST /upload?category={category}&name={name} HTTP/1.1\r\nHost: {addr}\r\n{pin}Content-Length: {len}\r\n\r\n"
    )
}

fn upload(addr: SocketAddr, pin: &str, category: &str, name: &str, body: &[u8]) -> (u16, String) {
    let mut raw = head_of(addr, category, name, Some(pin), body.len()).into_bytes();
    raw.extend_from_slice(body);
    request(addr, &raw)
}

fn events(w: &mut World) -> Vec<TransferEvent> {
    // The thread sends before the answer is written, so one poll is enough.
    w.server.poll()
}

fn refused(why: TransferError, name: &str) -> TransferEvent {
    TransferEvent::Refused {
        name: name.to_owned(),
        why,
    }
}

#[test]
fn constants_are_the_brief_s() {
    assert_eq!(MAX_FILE, 512 * 1024 * 1024);
    assert_eq!(SPACE_RESERVE, 64 * 1024 * 1024);
    assert_eq!(IDLE_STOP, Duration::from_secs(30 * 60));
    assert_eq!(SLOW_READ, Duration::from_secs(30));
    assert_eq!(RECEIVED_SHOWN, 5);
    assert_eq!(EXTENSIONS.len(), 26);
}

#[test]
fn binds_given_ip_only() {
    let w = world();
    assert_eq!(w.addr().ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert!(!w.addr().ip().is_unspecified());
    // Another loopback address does not reach it: one address, not the
    // whole interface.
    let other = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)), w.addr().port());
    assert!(TcpStream::connect_timeout(&other, Duration::from_millis(500)).is_err());
    // 0.0.0.0 and :: are not accepted at all.
    for ip in ["0.0.0.0", "::"] {
        let bind = Bind {
            ip: ip.parse().unwrap(),
            ..local()
        };
        let roms = w.dir.path().join("x");
        assert!(
            TransferServer::start_with("pt_BR", &roms, bind).is_err(),
            "{ip}"
        );
    }
}

#[test]
fn url_holds_the_pin_in_the_fragment() {
    let w = world();
    let url = w.server.url();
    assert_eq!(
        url,
        format!("http://{}/#p={}", w.addr(), w.pin()),
        "the PIN is after the #"
    );
    assert!(!url.contains('?'));
    assert_eq!(w.server.pin.len(), 7);
    assert_eq!(&w.server.pin[3..4], " ");
}

#[test]
fn index_without_pin_ok_status_without_pin_401() {
    let w = world();
    let (code, page) = get(w.addr(), "/", None);
    assert_eq!(code, 200);
    assert!(page.contains("<html"));
    let (code, _) = get(w.addr(), "/status", None);
    assert_eq!(code, 401);
    let (code, body) = get(w.addr(), "/status", Some(&w.pin()));
    assert_eq!(code, 200);
    assert!(body.ends_with(r#"{"count":0,"ok":true}"#), "{body}");
}

#[test]
fn upload_needs_pin() {
    let mut w = world();
    let (code, _) = request(
        w.addr(),
        &[
            head_of(w.addr(), "music", "a.mp3", None, 3).as_bytes(),
            b"abc",
        ]
        .concat(),
    );
    assert_eq!(code, 401);
    // The PIN in the query string is no PIN.
    let pin = w.pin();
    let (code, _) = request(
        w.addr(),
        format!(
            "POST /upload?category=music&name=a.mp3&pin={pin}&p={pin} HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc"
        )
        .as_bytes(),
    );
    assert_eq!(code, 401);
    let (code, _) = upload(w.addr(), "000000", "music", "a.mp3", b"abc");
    assert_eq!(code, 403);
    assert!(!w.music().exists() || w.names(&w.music()).is_empty());
    let (code, _) = upload(w.addr(), &pin, "music", "a.mp3", b"abc");
    assert_eq!(code, 200);
    assert_eq!(fs::read(w.music().join("a.mp3")).unwrap(), b"abc");
    let ev = events(&mut w);
    assert!(ev.contains(&TransferEvent::WrongPin));
    assert!(ev.contains(&TransferEvent::Received {
        name: "a.mp3".into(),
        bytes: 3,
        category: Category::Music
    }));
}

#[test]
fn pin_accepts_the_spaced_form_and_checks_every_digit() {
    let w = world();
    let spaced = w.server.pin.clone();
    let (code, _) = get(w.addr(), "/status", Some(&spaced));
    assert_eq!(code, 200);
    // A PIN with a wrong last digit, and a prefix of the right one.
    let pin = w.pin();
    let last = pin.chars().last().unwrap();
    let off = if last == '0' { '1' } else { '0' };
    let wrong = format!("{}{off}", &pin[..5]);
    assert_eq!(get(w.addr(), "/status", Some(&wrong)).0, 403);
    assert_eq!(get(w.addr(), "/status", Some(&pin[..5])).0, 403);
    assert_eq!(get(w.addr(), "/status", Some(&format!("{pin}0"))).0, 403);
}

#[test]
fn new_pin_after_five_wrong() {
    let mut w = world();
    let old = w.pin();
    let wrong = if old == "000000" { "000001" } else { "000000" };
    assert_eq!(get(w.addr(), "/status", Some(wrong)).0, 403);
    // A right PIN resets the count.
    assert_eq!(get(w.addr(), "/status", Some(&old)).0, 200);
    for _ in 0..4 {
        assert_eq!(get(w.addr(), "/status", Some(wrong)).0, 403);
    }
    assert!(!events(&mut w)
        .iter()
        .any(|e| matches!(e, TransferEvent::NewPin(_))));
    assert_eq!(get(w.addr(), "/status", Some(wrong)).0, 403);
    // The fifth wrong in a row drew a new PIN: the old one is dead.
    let ev = events(&mut w);
    let new = ev
        .iter()
        .find_map(|e| match e {
            TransferEvent::NewPin(p) => Some(digits(p)),
            _ => None,
        })
        .expect("a new PIN");
    assert_eq!(new, w.pin());
    assert_ne!(new, old);
    assert_eq!(get(w.addr(), "/status", Some(&new)).0, 200);
}

#[test]
fn new_pin_by_the_screen_kills_the_old_one() {
    let mut w = world();
    let old = w.pin();
    let shown = w.server.new_pin();
    assert_eq!(digits(&shown), w.pin());
    assert_ne!(w.pin(), old);
    assert_eq!(get(w.addr(), "/status", Some(&old)).0, 403);
    assert_eq!(get(w.addr(), "/status", Some(&w.pin())).0, 200);
}

#[test]
fn traversal_names_cleaned() {
    let mut w = world();
    let pin = w.pin();
    let (code, _) = upload(w.addr(), &pin, "music", "..%2F..%2Fetc%2Fpasswd", b"x");
    assert_eq!(code, 400);
    assert!(events(&mut w).contains(&refused(TransferError::Extension, "passwd")));
    let (code, body) = upload(w.addr(), &pin, "music", "..%2Fa.mp3", b"x");
    assert_eq!(code, 200, "{body}");
    assert_eq!(w.names(&w.music()), ["a.mp3"]);
    for raw in [
        "..%5C..%5Cb.mp3",
        "%2Fetc%2Fc.mp3",
        "d%00.mp3",
        "..%2F..%2F",
    ] {
        let _ = upload(w.addr(), &pin, "music", raw, b"x");
    }
    // Only base names, in the music folder, nowhere else under the temp tree.
    assert_eq!(w.names(&w.music()), ["a.mp3", "b.mp3", "c.mp3", "d.mp3"]);
    assert_eq!(w.names(&w.roms), ["music"]);
    assert_eq!(w.names(w.dir.path()), ["roms"]);
}

#[test]
fn clean_name_rules() {
    let ok = |a: &str, b: &str| assert_eq!(clean_name(a).as_deref(), Some(b), "{a:?}");
    let no = |a: &str| assert_eq!(clean_name(a), None, "{a:?}");
    ok("a.mp3", "a.mp3");
    ok("Caju.FLAC", "Caju.FLAC");
    ok("../../x/y/Foto.JPG", "Foto.JPG");
    ok("C:\\Users\\me\\Musicas\\b.m4a", "b.m4a");
    ok("a\0b.mp3", "ab.mp3");
    ok("tab\tand\nnewline.mp3", "tabandnewline.mp3");
    ok("a<b>:c|d?e*f\"g.mp3", "a_b__c_d_e_f_g.mp3");
    ok("  spaced name .mp3", "spaced name.mp3");
    ok("a.mp3.", "a.mp3");
    ok("a.mp3 ", "a.mp3");
    ok("a\u{202e}b.mp3", "ab.mp3");
    ok("a.b.c.srt", "a.b.c.srt");
    ok("canção ção.mp3", "canção ção.mp3");
    no("");
    no(".");
    no("..");
    no("../");
    no(".hidden.mp3");
    no("..a.mp3");
    no(".mp3");
    no("noext");
    no("evil.exe");
    no("evil.mp3.exe");
    no("script.sh");
    no("a.mp3/");
    no("dir\\");
    for e in EXTENSIONS {
        ok(&format!("x.{e}"), &format!("x.{e}"));
        ok(
            &format!("x.{}", e.to_uppercase()),
            &format!("x.{}", e.to_uppercase()),
        );
    }
    // 180 bytes, the extension kept, cut on a character boundary.
    let long = format!("{}.flac", "ã".repeat(200));
    let cut = clean_name(&long).unwrap();
    assert!(cut.len() <= 180, "{}", cut.len());
    assert!(cut.ends_with(".flac"));
    assert!(cut.starts_with('ã'));
    let exact = format!("{}.mp3", "a".repeat(176));
    assert_eq!(clean_name(&exact).unwrap(), exact);
    let over = format!("{}.mp3", "a".repeat(300));
    assert_eq!(clean_name(&over).unwrap().len(), 180);
}

#[test]
fn unknown_category_refused() {
    let w = world();
    let pin = w.pin();
    for c in ["", "etc", "..", "../music", "MUSIC", "music/", "roms"] {
        let (code, _) = upload(w.addr(), &pin, c, "a.mp3", b"x");
        assert_eq!(code, 400, "{c:?}");
    }
    assert_eq!(w.names(&w.roms), Vec::<String>::new(), "nothing created");
    let (code, _) = request(
        w.addr(),
        b"POST /upload?name=a.mp3 HTTP/1.1\r\nContent-Length: 1\r\n\r\nx",
    );
    assert_eq!(code, 401, "no PIN is asked about first");
}

#[test]
fn the_six_folders_and_only_them() {
    let w = world();
    let pin = w.pin();
    let name = |c: Category| format!("f-{}.mp3", c.key());
    for c in Category::ALL {
        let (code, body) = upload(w.addr(), &pin, c.key(), &name(c), b"x");
        assert_eq!(code, 200, "{c:?}: {body}");
        assert!(category_dir(c, &w.roms).join(name(c)).is_file());
    }
    assert_eq!(
        w.names(&w.roms),
        ["documents", "iptv", "music", "radios", "videos"]
    );
    assert_eq!(w.names(&w.roms.join("music")), ["f-music.mp3", "playlists"]);
    assert_eq!(
        w.names(&w.roms.join("music/playlists")),
        ["f-playlists.mp3"]
    );
    assert_eq!(
        category_dir(Category::Playlists, Path::new("/r")),
        Path::new("/r/music/playlists")
    );
}

#[test]
fn extension_not_listed_refused() {
    let mut w = world();
    let (code, _) = upload(w.addr(), &w.pin(), "documents", "run.sh", b"#!/bin/sh");
    assert_eq!(code, 400);
    assert!(events(&mut w).contains(&refused(TransferError::Extension, "run.sh")));
    assert!(w.names(&w.roms).is_empty());
}

#[test]
fn over_512_mib_refused_before_reading() {
    let mut w = world();
    let started = Instant::now();
    let mut s = connect(w.addr());
    // The head only: the server answers without waiting for a body.
    let len = (MAX_FILE + 1) as usize;
    s.write_all(head_of(w.addr(), "videos", "big.mp4", Some(&w.pin()), len).as_bytes())
        .unwrap();
    let (code, _) = read_answer(&mut s);
    assert_eq!(code, 413);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(events(&mut w).contains(&refused(TransferError::TooBig, "big.mp4")));
    assert!(w.names(&w.roms).is_empty() || w.names(&w.roms.join("videos")).is_empty());
    // 512 MiB exactly is not too big (refused later for nothing here: no
    // body comes, so the read times out; only the head is judged).
}

#[test]
fn no_space_refused_before_reading() {
    let mut w = world_with(
        local(),
        Limits {
            free: little,
            ..Limits::default()
        },
    );
    let mut s = connect(w.addr());
    s.write_all(head_of(w.addr(), "music", "big.flac", Some(&w.pin()), 10 << 20).as_bytes())
        .unwrap();
    let (code, _) = read_answer(&mut s);
    assert_eq!(code, 507);
    assert!(events(&mut w).contains(&refused(TransferError::NoSpace, "big.flac")));
    assert!(w.names(&w.music()).is_empty());
    // The reserve counts: 1 MiB free minus 64 MiB reserve takes nothing.
    let (code, _) = upload(w.addr(), &w.pin(), "music", "tiny.mp3", b"x");
    assert_eq!(code, 507);
    // A fail-closed answer when the free space cannot be read.
    fn unknown(_: &Path) -> Option<u64> {
        None
    }
    let w2 = world_with(
        local(),
        Limits {
            free: unknown,
            ..Limits::default()
        },
    );
    assert_eq!(upload(w2.addr(), &w2.pin(), "music", "a.mp3", b"x").0, 507);
}

#[test]
fn reserve_is_kept_free() {
    // 100 MiB free, 64 reserved: 36 MiB fit, 37 do not (judged by the head).
    fn hundred(_: &Path) -> Option<u64> {
        Some(100 << 20)
    }
    let w = world_with(
        local(),
        Limits {
            free: hundred,
            ..Limits::default()
        },
    );
    let mut s = connect(w.addr());
    s.write_all(head_of(w.addr(), "music", "a.flac", Some(&w.pin()), 37 << 20).as_bytes())
        .unwrap();
    assert_eq!(read_answer(&mut s).0, 507);
}

#[test]
fn slow_client_dropped_and_part_removed() {
    let mut w = world_with(
        local(),
        Limits {
            slow_read: Duration::from_millis(300),
            ..limits()
        },
    );
    let mut s = connect(w.addr());
    s.write_all(head_of(w.addr(), "music", "slow.mp3", Some(&w.pin()), 1000).as_bytes())
        .unwrap();
    s.write_all(&[7u8; 100]).unwrap();
    // The part file exists while the body trickles...
    let until = Instant::now() + Duration::from_secs(3);
    while !w.music().join(".slow.mp3.part").exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(w.music().join(".slow.mp3.part").exists());
    // ...and goes with the connection when no byte comes for slow_read.
    let t = Instant::now();
    let mut buf = [0u8; 16];
    let n = s.read(&mut buf).unwrap_or(0);
    assert_eq!(n, 0, "the server closed without an answer");
    assert!(t.elapsed() < Duration::from_secs(5));
    assert_eq!(w.names(&w.music()), Vec::<String>::new());
    assert!(events(&mut w).iter().any(|e| matches!(
        e,
        TransferEvent::Refused {
            why: TransferError::Io,
            ..
        }
    )));
    // The server is free for the next request.
    assert_eq!(get(w.addr(), "/", None).0, 200);
}

#[test]
fn client_that_leaves_midway_leaves_no_file() {
    let w = world();
    {
        let mut s = connect(w.addr());
        s.write_all(head_of(w.addr(), "music", "gone.mp3", Some(&w.pin()), 1000).as_bytes())
            .unwrap();
        s.write_all(&[1u8; 10]).unwrap();
    }
    // Served next once the dropped one is let go.
    let (code, _) = upload(w.addr(), &w.pin(), "music", "next.mp3", b"ok");
    assert_eq!(code, 200);
    assert_eq!(w.names(&w.music()), ["next.mp3"]);
}

#[test]
fn part_file_then_rename() {
    let w = world();
    let mut s = connect(w.addr());
    let body = vec![9u8; 100_000];
    s.write_all(head_of(w.addr(), "music", "song.mp3", Some(&w.pin()), body.len()).as_bytes())
        .unwrap();
    s.write_all(&body[..50_000]).unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while !w.music().join(".song.mp3.part").exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(w.names(&w.music()), [".song.mp3.part"]);
    s.write_all(&body[50_000..]).unwrap();
    let (code, answer) = read_answer(&mut s);
    assert_eq!(code, 200);
    assert!(answer.contains(r#""name":"song.mp3""#), "{answer}");
    assert_eq!(w.names(&w.music()), ["song.mp3"]);
    assert_eq!(fs::read(w.music().join("song.mp3")).unwrap(), body);
}

#[test]
fn short_body_then_close_is_not_a_file() {
    let w = world();
    {
        let mut s = connect(w.addr());
        s.write_all(head_of(w.addr(), "music", "short.mp3", Some(&w.pin()), 500).as_bytes())
            .unwrap();
        s.write_all(&[1u8; 100]).unwrap();
        s.shutdown(std::net::Shutdown::Write).unwrap();
        let (_, _) = read_answer(&mut s);
    }
    assert!(w.names(&w.music()).is_empty());
}

#[test]
fn same_name_twice_gets_suffix() {
    let mut w = world();
    let pin = w.pin();
    assert_eq!(upload(w.addr(), &pin, "music", "a.mp3", b"first").0, 200);
    let (code, body) = upload(w.addr(), &pin, "music", "a.mp3", b"second");
    assert_eq!(code, 200);
    assert!(body.contains("a (1).mp3"), "{body}");
    assert_eq!(upload(w.addr(), &pin, "music", "a.mp3", b"third").0, 200);
    assert_eq!(w.names(&w.music()), ["a (1).mp3", "a (2).mp3", "a.mp3"]);
    assert_eq!(fs::read(w.music().join("a.mp3")).unwrap(), b"first");
    assert_eq!(fs::read(w.music().join("a (1).mp3")).unwrap(), b"second");
    let ev = events(&mut w);
    assert!(ev.contains(&TransferEvent::Received {
        name: "a (1).mp3".into(),
        bytes: 6,
        category: Category::Music
    }));
}

#[test]
fn an_existing_file_is_never_overwritten() {
    let w = world();
    fs::create_dir_all(w.music()).unwrap();
    fs::write(w.music().join("mine.mp3"), b"mine").unwrap();
    // A link under the name does not get written through either.
    std::os::unix::fs::symlink(w.dir.path().join("elsewhere"), w.music().join("link.mp3")).unwrap();
    let pin = w.pin();
    assert_eq!(
        upload(w.addr(), &pin, "music", "mine.mp3", b"theirs").0,
        200
    );
    assert_eq!(
        upload(w.addr(), &pin, "music", "link.mp3", b"theirs").0,
        200
    );
    assert_eq!(fs::read(w.music().join("mine.mp3")).unwrap(), b"mine");
    assert!(!w.dir.path().join("elsewhere").exists());
    assert_eq!(fs::read(w.music().join("mine (1).mp3")).unwrap(), b"theirs");
    assert_eq!(fs::read(w.music().join("link (1).mp3")).unwrap(), b"theirs");
}

#[test]
fn a_leftover_part_is_replaced_not_followed() {
    let w = world();
    fs::create_dir_all(w.music()).unwrap();
    let target = w.dir.path().join("victim");
    fs::write(&target, b"keep").unwrap();
    std::os::unix::fs::symlink(&target, w.music().join(".a.mp3.part")).unwrap();
    assert_eq!(upload(w.addr(), &w.pin(), "music", "a.mp3", b"new").0, 200);
    assert_eq!(fs::read(&target).unwrap(), b"keep");
    assert_eq!(fs::read(w.music().join("a.mp3")).unwrap(), b"new");
}

#[test]
fn directories_are_made_only_inside_the_destination() {
    let w = world();
    assert_eq!(
        upload(w.addr(), &w.pin(), "playlists", "p.m3u", b"#EXTM3U").0,
        200
    );
    assert_eq!(w.names(&w.roms), ["music"]);
    assert_eq!(w.names(&w.roms.join("music")), ["playlists"]);
    // No roms folder: nothing is made, the upload fails.
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope/roms");
    let s = TransferServer::start_with_limits("pt_BR", &missing, local(), limits()).unwrap();
    let pin = digits(&s.pin);
    assert_eq!(upload(s.addr, &pin, "music", "a.mp3", b"x").0, 500);
    assert!(!dir.path().join("nope").exists());
}

#[test]
fn a_destination_that_links_into_the_system_is_refused() {
    let w = world();
    std::os::unix::fs::symlink("/etc", w.roms.join("music")).unwrap();
    let (code, _) = upload(w.addr(), &w.pin(), "music", "zz-transfer-test.mp3", b"x");
    assert_eq!(code, 500);
    assert!(!Path::new("/etc/zz-transfer-test.mp3").exists());
    assert!(!Path::new("/etc/.zz-transfer-test.mp3.part").exists());
}

#[test]
fn only_upload_nothing_to_list_read_or_delete() {
    let w = world();
    let pin = w.pin();
    assert_eq!(upload(w.addr(), &pin, "music", "a.mp3", b"x").0, 200);
    for (method, path) in [
        ("GET", "/music"),
        ("GET", "/music/a.mp3"),
        ("GET", "/files"),
        ("GET", "/list"),
        ("GET", "/upload"),
        ("GET", "/upload?category=music&name=a.mp3"),
        ("GET", "/../etc/passwd"),
        ("GET", "//"),
        ("DELETE", "/upload?category=music&name=a.mp3"),
        ("DELETE", "/a.mp3"),
        ("PUT", "/upload?category=music&name=b.mp3"),
        ("HEAD", "/"),
        ("POST", "/"),
        ("POST", "/status"),
        ("OPTIONS", "/upload"),
    ] {
        let (code, _) = request(
            w.addr(),
            format!("{method} {path} HTTP/1.1\r\nX-Pin: {pin}\r\nContent-Length: 0\r\n\r\n")
                .as_bytes(),
        );
        assert_eq!(code, 404, "{method} {path}");
    }
    assert_eq!(w.names(&w.music()), ["a.mp3"]);
}

#[test]
fn bad_requests_are_refused() {
    let w = world();
    let pin = w.pin();
    let send = |extra: &str| {
        request(
            w.addr(),
            format!(
                "POST /upload?category=music&name=a.mp3 HTTP/1.1\r\nX-Pin: {pin}\r\n{extra}\r\n"
            )
            .as_bytes(),
        )
        .0
    };
    assert_eq!(send(""), 411);
    assert_eq!(send("Content-Length: abc\r\n"), 400);
    assert_eq!(send("Content-Length: -5\r\n"), 400);
    assert_eq!(send("Content-Length: 0\r\n"), 400);
    assert_eq!(send("Content-Length: 99999999999999999999999\r\n"), 400);
    assert_eq!(
        send("Content-Length: 3\r\nContent-Length: 4\r\n\r\nabcd"),
        400
    );
    assert_eq!(
        send("Transfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n"),
        411
    );
    assert_eq!(
        request(w.addr(), b"GET / HTTP/0.9\r\n\r\n").0,
        400,
        "not HTTP/1.x"
    );
    assert!(w.names(&w.roms).is_empty());
}

#[test]
fn head_over_4_kib_refused() {
    let w = world();
    let big = format!("GET / HTTP/1.1\r\nX-Junk: {}\r\n\r\n", "a".repeat(5000));
    let mut s = connect(w.addr());
    let _ = s.write_all(big.as_bytes());
    let (code, _) = read_answer(&mut s);
    assert_eq!(code, 431);
    // Just under the cap still works.
    let ok = format!("GET / HTTP/1.1\r\nX-Junk: {}\r\n\r\n", "a".repeat(3800));
    assert_eq!(request(w.addr(), ok.as_bytes()).0, 200);
}

#[test]
fn a_head_that_never_ends_is_dropped() {
    let bind = Bind {
        read_timeout: Duration::from_millis(300),
        ..local()
    };
    let w = world_with(bind, limits());
    let mut s = connect(w.addr());
    s.write_all(b"POST /upload?category=music&name=a.mp3 HTT")
        .unwrap();
    let t = Instant::now();
    let mut buf = [0u8; 8];
    assert_eq!(s.read(&mut buf).unwrap_or(0), 0);
    assert!(t.elapsed() < Duration::from_secs(3));
    assert_eq!(get(w.addr(), "/", None).0, 200, "the next one is served");
    // A silent connection too.
    let mut quiet = connect(w.addr());
    let mut buf = [0u8; 8];
    assert_eq!(quiet.read(&mut buf).unwrap_or(0), 0);
}

#[test]
fn expect_continue_is_answered_after_the_checks() {
    let w = world();
    let mut s = connect(w.addr());
    let head = head_of(w.addr(), "music", "e.mp3", Some(&w.pin()), 4)
        .replace("Content-Length", "Expect: 100-continue\r\nContent-Length");
    s.write_all(head.as_bytes()).unwrap();
    let mut first = [0u8; 25];
    s.read_exact(&mut first).unwrap();
    assert!(String::from_utf8_lossy(&first).starts_with("HTTP/1.1 100 Continue"));
    s.write_all(b"abcd").unwrap();
    let (code, _) = read_answer(&mut s);
    assert_eq!(code, 200);
    // A refused one gets no 100.
    let mut s = connect(w.addr());
    let head = head_of(w.addr(), "music", "e.exe", Some(&w.pin()), 4)
        .replace("Content-Length", "Expect: 100-continue\r\nContent-Length");
    s.write_all(head.as_bytes()).unwrap();
    let (code, text) = read_answer(&mut s);
    assert_eq!(code, 400);
    assert!(!text.contains("100 Continue"));
}

#[test]
fn drop_closes_port() {
    let w = world();
    let addr = w.addr();
    assert!(TcpStream::connect(addr).is_ok());
    let World { dir, server, .. } = w;
    let t = Instant::now();
    drop(server);
    assert!(t.elapsed() < Duration::from_secs(2));
    assert!(
        TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err(),
        "the port is closed once drop returns"
    );
    drop(dir);
}

#[test]
fn drop_during_an_upload_removes_the_part() {
    let w = world();
    let addr = w.addr();
    let mut s = connect(addr);
    s.write_all(head_of(w.addr(), "music", "cut.mp3", Some(&w.pin()), 1 << 20).as_bytes())
        .unwrap();
    s.write_all(&[1u8; 1000]).unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while !w.music().join(".cut.mp3.part").exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let music = w.music();
    drop(w.server);
    assert!(
        !music.join(".cut.mp3.part").exists() && !music.join("cut.mp3").exists(),
        "{:?}",
        fs::read_dir(&music).map(|d| d.count())
    );
}

#[test]
fn idle_stop_after_30_min() {
    // The idle time of the console is IDLE_STOP; a test bind makes it 200 ms.
    let bind = Bind {
        lifetime: Duration::from_millis(200),
        ..local()
    };
    let mut w = world_with(bind, limits());
    assert!(w.server.running());
    std::thread::sleep(Duration::from_millis(700));
    assert!(!w.server.running());
    assert!(events(&mut w).contains(&TransferEvent::Stopped));
    assert!(TcpStream::connect_timeout(&w.addr(), Duration::from_millis(500)).is_err());
    // The default is the brief's 30 minutes.
    assert_eq!(
        TransferServer::default_bind(IpAddr::V4(Ipv4Addr::LOCALHOST)).lifetime,
        Duration::from_secs(30 * 60)
    );
}

#[test]
fn an_upload_restarts_the_idle_time() {
    let bind = Bind {
        lifetime: Duration::from_millis(600),
        ..local()
    };
    let w = world_with(bind, limits());
    for i in 0..3 {
        std::thread::sleep(Duration::from_millis(350));
        let (code, _) = upload(w.addr(), &w.pin(), "music", &format!("n{i}.mp3"), b"x");
        assert_eq!(code, 200, "upload {i}");
    }
    assert!(w.server.running());
    // Pages and status do not count as activity.
    std::thread::sleep(Duration::from_millis(350));
    let _ = get(w.addr(), "/", None);
    std::thread::sleep(Duration::from_millis(450));
    assert!(!w.server.running());
}

#[test]
fn pin_never_in_logs() {
    let mut w = world_with(
        local(),
        Limits {
            slow_read: Duration::from_millis(200),
            ..limits()
        },
    );
    let pin = w.pin();
    let _ = upload(w.addr(), &pin, "music", "Segredo Do PIN.mp3", b"x");
    for _ in 0..5 {
        let _ = get(w.addr(), "/status", Some("000000"));
    }
    let new = w.server.new_pin();
    let _ = upload(w.addr(), &digits(&new), "music", "bad.exe", b"x");
    let evs = events(&mut w);
    let log = LOG.lock().unwrap().clone();
    assert!(log.contains("wifi transfer"), "the server logs");
    for p in [pin.as_str(), &digits(&new), &w.server.pin] {
        assert!(!log.contains(p), "a PIN is in the log: {log}");
    }
    assert!(!log.contains("Segredo"), "file names stay out: {log}");
    let shown = format!("{evs:?} {:?}", w.server);
    for p in [pin.as_str(), &digits(&new)] {
        assert!(!shown.contains(p), "a PIN is in a Debug: {shown}");
    }
    assert!(shown.contains("NewPin(<pin>)"));
}

#[test]
fn page_has_csp_and_no_external_urls() {
    let w = world();
    let (code, answer) = get(w.addr(), "/", None);
    assert_eq!(code, 200);
    let (head, page) = answer.split_once("\r\n\r\n").unwrap();
    let head = head.to_ascii_lowercase();
    assert!(head.contains(
        "content-security-policy: default-src 'self'; script-src 'self' 'unsafe-inline'"
    ));
    assert!(head.contains("frame-ancestors 'none'"));
    assert!(head.contains("cache-control: no-store"));
    assert!(head.contains("x-content-type-options: nosniff"));
    assert!(head.contains("content-type: text/html; charset=utf-8"));
    // No resource from anywhere else: no absolute URL, no protocol-relative
    // one, no CSS url(), no import.
    for bad in [
        "http:", "https:", "://", "//", "url(", "@import", "<link", "<img", "<iframe",
    ] {
        assert!(!page.contains(bad), "{bad} in the page");
    }
    // Where the script sends the PIN: a header, never the address.
    assert!(page.contains("X-Pin"));
    assert!(page.contains("location.hash"));
    assert!(
        !page.contains("?pin") && !page.contains("&pin"),
        "pin in a URL"
    );
    // The page lists the extensions the console takes.
    assert!(page.contains(".flac") && page.contains(".m3u8"));
}

#[test]
fn page_is_in_the_system_language() {
    capture_log();
    let dir = tempfile::tempdir().unwrap();
    let mut seen = Vec::new();
    for lang in ["pt_BR", "en", "es", "de", "ru", "zh_CN"] {
        let s = TransferServer::start_with_limits(lang, dir.path(), local(), limits()).unwrap();
        let (_, answer) = get(s.addr, "/", None);
        let page = answer.split_once("\r\n\r\n").unwrap().1.to_owned();
        let attr = format!("lang=\"{}\"", lang.replace('_', "-"));
        assert!(page.contains(&attr), "{lang}");
        // No catalog key left over.
        assert!(!page.contains("player.transfer"), "{lang}");
        assert!(!page.contains("{{"), "{lang}");
        seen.push(page);
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 6, "six different pages");
}

#[test]
fn status_counts_what_came() {
    let w = world();
    let pin = w.pin();
    for n in 0..3 {
        assert_eq!(
            upload(w.addr(), &pin, "music", &format!("s{n}.mp3"), b"x").0,
            200
        );
    }
    let _ = upload(w.addr(), &pin, "music", "s.exe", b"x");
    let (_, body) = get(w.addr(), "/status", Some(&pin));
    assert!(body.contains(r#""count":3"#), "{body}");
}

/// A browser fooled by DNS rebinding sends the attacker's name as `Host`
/// (and its page's origin as `Origin`) to the console's own address.
#[test]
fn rebinding_host_refused_and_no_pin_attempt_counted() {
    let mut w = world();
    let a = w.addr();
    let pin = w.pin();
    let evil = |extra: &str, path: &str, pin: &str| {
        format!(
            "GET {path} HTTP/1.1\r\nHost: evil.example:{}\r\nX-Pin: {pin}\r\n{extra}\r\n",
            a.port()
        )
    };
    // The page, the status and an upload, with the right PIN and a wrong one.
    for p in [pin.as_str(), "000000"] {
        for path in ["/", "/status"] {
            let (code, body) = request_raw(a, evil("", path, p).as_bytes());
            assert_eq!(code, 421, "{path} {p}");
            assert!(
                !body.contains("evil.example") && !body.contains(&pin),
                "no echo"
            );
        }
    }
    let up = format!(
        "POST /upload?category=music&name=a.mp3 HTTP/1.1\r\nHost: evil.example:{}\r\nX-Pin: {pin}\r\nContent-Length: 3\r\n\r\nabc",
        a.port()
    );
    assert_eq!(request_raw(a, up.as_bytes()).0, 421);
    assert!(w.names(&w.music()).is_empty(), "nothing written");
    // Ten wrong PINs through the rebound name: none counted, no PIN drawn.
    for _ in 0..10 {
        assert_eq!(
            request_raw(a, evil("", "/status", "000000").as_bytes()).0,
            421
        );
    }
    let ev = events(&mut w);
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(w.pin(), pin, "the PIN did not move");
    // Our own address works, and a wrong PIN there is still counted.
    assert_eq!(get(a, "/status", Some(&pin)).0, 200);
    assert_eq!(upload(a, &pin, "music", "a.mp3", b"abc").0, 200);
    assert_eq!(get(a, "/status", Some("000000")).0, 403);
    assert!(events(&mut w).contains(&TransferEvent::WrongPin));
}

#[test]
fn host_must_be_exactly_ip_and_port() {
    let w = world();
    let a = w.addr();
    let pin = w.pin();
    let send = |lines: &str| {
        request_raw(
            a,
            format!("GET /status HTTP/1.1\r\n{lines}X-Pin: {pin}\r\n\r\n").as_bytes(),
        )
        .0
    };
    assert_eq!(send(&format!("Host: {a}\r\n")), 200);
    assert_eq!(send(""), 421, "no Host");
    assert_eq!(send("Host: \r\n"), 421);
    assert_eq!(send(&format!("Host: {}\r\n", a.ip())), 421, "no port");
    assert_eq!(send(&format!("Host: localhost:{}\r\n", a.port())), 421);
    assert_eq!(send(&format!("Host: {}:{}\r\n", a.ip(), a.port() + 1)), 421);
    assert_eq!(send(&format!("Host: {a}.evil.example\r\n")), 421);
    assert_eq!(
        send(&format!("Host: {a}\r\nHost: evil.example\r\n")),
        421,
        "two Hosts"
    );
    // Origin, when sent, must be the page's own.
    assert_eq!(send(&format!("Host: {a}\r\nOrigin: http://{a}\r\n")), 200);
    assert_eq!(
        send(&format!(
            "Host: {a}\r\nOrigin: http://evil.example:{}\r\n",
            a.port()
        )),
        421
    );
    assert_eq!(send(&format!("Host: {a}\r\nOrigin: null\r\n")), 421);
    assert_eq!(send(&format!("Host: {a}\r\nOrigin: https://{a}\r\n")), 421);
}

/// A client socket bound to `src` before it connects (the server sees that
/// address as the peer; 127.0.0.0/8 is all loopback).
fn connect_from(src: Ipv4Addr, to: SocketAddr) -> TcpStream {
    use std::os::fd::FromRawFd;
    let SocketAddr::V4(to) = to else { panic!("v4") };
    // SAFETY: plain socket calls on a descriptor this function owns; on
    // success it is handed to a TcpStream, on failure it is closed.
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        assert!(fd >= 0);
        let sa = |ip: Ipv4Addr, port: u16| libc::sockaddr_in {
            sin_family: libc::AF_INET as u16,
            sin_port: port.to_be(),
            sin_addr: libc::in_addr {
                s_addr: u32::from(ip).to_be(),
            },
            sin_zero: [0; 8],
        };
        let size = std::mem::size_of::<libc::sockaddr_in>() as u32;
        let (b, c) = (sa(src, 0), sa(*to.ip(), to.port()));
        let ok = libc::bind(fd, &b as *const _ as *const libc::sockaddr, size) == 0
            && libc::connect(fd, &c as *const _ as *const libc::sockaddr, size) == 0;
        if !ok {
            libc::close(fd);
            panic!("connect from {src}: {}", std::io::Error::last_os_error());
        }
        let s = TcpStream::from_raw_fd(fd);
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s
    }
}

fn status_from(src: Ipv4Addr, w: &World, pin: &str) -> (u16, String, Duration) {
    let t = Instant::now();
    let mut s = connect_from(src, w.addr());
    let raw = format!(
        "GET /status HTTP/1.1\r\nHost: {}\r\nX-Pin: {pin}\r\n\r\n",
        w.addr()
    );
    s.write_all(raw.as_bytes()).unwrap();
    let (code, text) = read_answer(&mut s);
    (code, text, t.elapsed())
}

const A: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 1);
const B: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);

#[test]
fn a_guessing_peer_does_not_delay_another() {
    // A one-minute base: any sleeping would show at once.
    let bind = Bind {
        wrong_pin_delay: Duration::from_secs(60),
        ..local()
    };
    let mut w = world_with(bind, limits());
    let pin = w.pin();
    let (code, _, took) = status_from(A, &w, "000000");
    assert_eq!(code, 403);
    assert!(
        took < Duration::from_secs(2),
        "answered without waiting: {took:?}"
    );
    // A, inside its window: 429 at once, with Retry-After, whatever it
    // sends (even the right PIN), and the attempt is not counted.
    for p in ["000000", "111111", pin.as_str()] {
        let (code, text, took) = status_from(A, &w, p);
        assert_eq!(code, 429, "{p}");
        assert!(took < Duration::from_secs(2), "{took:?}");
        let head = text.to_ascii_lowercase();
        assert!(head.contains("retry-after: "), "{text}");
        let secs: u64 = head
            .split("retry-after: ")
            .nth(1)
            .and_then(|r| r.split("\r\n").next())
            .and_then(|n| n.trim().parse().ok())
            .unwrap();
        assert!((1..=30).contains(&secs), "{secs}");
        assert!(!text.contains(&pin), "no echo");
    }
    let ev = events(&mut w);
    assert_eq!(ev, [TransferEvent::WrongPin], "only the first counted");
    // B, the user's phone, is not touched: its right PIN works at once and
    // so does an upload; its own wrong PIN is judged on its own.
    let (code, _, took) = status_from(B, &w, &pin);
    assert_eq!(code, 200);
    assert!(took < Duration::from_secs(2), "{took:?}");
    let mut s = connect_from(B, w.addr());
    s.write_all(
        format!(
            "POST /upload?category=music&name=b.mp3 HTTP/1.1\r\nHost: {}\r\nX-Pin: {pin}\r\nContent-Length: 2\r\n\r\nok",
            w.addr()
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(read_answer(&mut s).0, 200);
    assert_eq!(fs::read(w.music().join("b.mp3")).unwrap(), b"ok");
    // B's right PIN did not lift A's window.
    assert_eq!(status_from(A, &w, &pin).0, 429);
    assert_eq!(status_from(B, &w, "000000").0, 403);
    assert_eq!(status_from(B, &w, "000000").0, 429);
}

#[test]
fn a_peer_gets_its_window_back_after_it_passes() {
    let bind = Bind {
        wrong_pin_delay: Duration::from_millis(400),
        ..local()
    };
    let w = world_with(bind, limits());
    let pin = w.pin();
    assert_eq!(status_from(A, &w, "000000").0, 403);
    assert_eq!(status_from(A, &w, &pin).0, 429);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(status_from(A, &w, &pin).0, 200, "window over; right PIN");
    // A right PIN forgot the window: a wrong one now opens the first again.
    assert_eq!(status_from(A, &w, "000000").0, 403);
}

#[test]
fn throttle_window_doubles_caps_resets_and_is_per_peer() {
    use archr_player::transfer::{pin_delay, Throttle, MAX_PIN_DELAY};
    let base = Duration::from_secs(1);
    let mut t = Throttle::new(base);
    let (a, b): (IpAddr, IpAddr) = (
        "192.168.3.40".parse().unwrap(),
        "192.168.3.41".parse().unwrap(),
    );
    let t0 = Instant::now();
    assert_eq!(t.check(a, t0), None);
    // Each wrong try opens a window twice the one before, up to 30 s.
    let mut now = t0;
    let mut seen = Vec::new();
    for _ in 0..8 {
        t.wrong(a, now);
        let left = t.check(a, now).expect("inside the window");
        seen.push(left);
        now += left; // the peer waits it out and tries again
        assert_eq!(t.check(a, now), None, "window over");
    }
    let secs: Vec<u64> = seen.iter().map(|d| d.as_secs()).collect();
    assert_eq!(secs, [1, 2, 4, 8, 16, 30, 30, 30]);
    assert_eq!(*seen.last().unwrap(), MAX_PIN_DELAY);
    // Inside a window the time left shrinks.
    t.wrong(a, now);
    let left = t.check(a, now + Duration::from_secs(10)).unwrap();
    assert_eq!(left, Duration::from_secs(20));
    // Another peer is not affected.
    assert_eq!(t.check(b, now), None);
    t.wrong(b, now);
    assert_eq!(t.check(b, now), Some(base), "B starts at the base");
    assert!(t.check(a, now + Duration::from_secs(1)).is_some());
    // A right PIN forgets the peer.
    t.right(a);
    assert_eq!(t.check(a, now), None);
    t.wrong(a, now);
    assert_eq!(t.check(a, now), Some(base), "back to the base");
    // The curve itself: doubling, capped.
    assert_eq!(pin_delay(base, 0), base);
    assert_eq!(pin_delay(base, 3), Duration::from_secs(8));
    assert_eq!(pin_delay(base, 5), MAX_PIN_DELAY);
    assert_eq!(pin_delay(base, 200), MAX_PIN_DELAY);
    assert_eq!(MAX_PIN_DELAY, Duration::from_secs(30));
    assert_eq!(pin_delay(Duration::ZERO, 9), Duration::ZERO);
}

#[test]
fn a_flood_of_peers_cannot_evict_an_open_window() {
    use archr_player::transfer::{Throttle, THROTTLE_PEERS};
    let base = Duration::from_secs(1);
    let mut t = Throttle::new(base);
    let t0 = Instant::now();
    let victim: IpAddr = "10.0.0.1".parse().unwrap();
    t.wrong(victim, t0);
    t.wrong(victim, t0 + Duration::from_millis(1));
    // Fill the table with open windows, then keep sending new peers.
    for n in 2..=(THROTTLE_PEERS as u8) {
        t.wrong(
            format!("10.0.0.{n}").parse().unwrap(),
            t0 + Duration::from_millis(n as u64),
        );
    }
    let now = t0 + Duration::from_millis(100);
    for n in 100..160u8 {
        let ip: IpAddr = format!("10.0.1.{n}").parse().unwrap();
        // An unknown peer meets a full table of open windows: refused,
        // no entry made, nobody evicted.
        assert!(t.check(ip, now).is_some(), "{ip} waits");
        t.wrong(ip, now);
    }
    assert_eq!(t.len(), THROTTLE_PEERS);
    assert!(
        t.check(victim, now).is_some(),
        "the open window survived the flood"
    );
    // Once windows close, a new peer is let in (a closed one makes room).
    let later = t0 + Duration::from_secs(60);
    let fresh: IpAddr = "10.0.2.1".parse().unwrap();
    assert_eq!(t.check(fresh, later), None);
    t.wrong(fresh, later);
    assert!(t.check(fresh, later).is_some());
    assert_eq!(t.len(), THROTTLE_PEERS);
}

#[test]
fn ipv6_peers_share_a_window_per_64() {
    use archr_player::transfer::Throttle;
    let mut t = Throttle::new(Duration::from_secs(1));
    let now = Instant::now();
    let a: IpAddr = "fd12:3456:789a:1::1".parse().unwrap();
    let same64: IpAddr = "fd12:3456:789a:1:dead:beef:0:2".parse().unwrap();
    let other64: IpAddr = "fd12:3456:789a:2::1".parse().unwrap();
    t.wrong(a, now);
    assert!(t.check(same64, now).is_some(), "same /64, same window");
    assert_eq!(t.check(other64, now), None);
    assert_eq!(t.len(), 1);
    // Wrong tries from the whole /64 double one window.
    t.wrong(same64, now + Duration::from_secs(2));
    assert_eq!(t.len(), 1);
    assert!(t.check(a, now + Duration::from_secs(2)).unwrap() > Duration::from_millis(1500));
    // IPv4 stays per address.
    let (x, y): (IpAddr, IpAddr) = (
        "192.168.3.40".parse().unwrap(),
        "192.168.3.41".parse().unwrap(),
    );
    t.wrong(x, now);
    assert_eq!(t.check(y, now), None);
}

#[test]
fn twenty_wrong_pins_pause_uploads_until_the_screen_is_reopened() {
    use archr_player::transfer::MAX_TOTAL_WRONG;
    assert_eq!(MAX_TOTAL_WRONG, 20);
    let mut w = world();
    let roms = w.roms.clone();
    // 20 wrong PINs from twenty different peers (no window applies to a
    // peer on its first try).
    for n in 0..MAX_TOTAL_WRONG {
        let src = Ipv4Addr::new(127, 0, 1, 1 + n as u8);
        let (code, _, _) = status_from(src, &w, "000000");
        assert!(code == 403, "try {n}: {code}");
    }
    let pin = w.pin();
    // Even a new peer with the right PIN is refused now, and told why.
    let (code, text, took) = status_from(Ipv4Addr::new(127, 0, 2, 1), &w, &pin);
    assert_eq!(code, 403);
    assert!(text.contains("locked"), "{text}");
    assert!(took < Duration::from_secs(2));
    let (code, _) = upload(w.addr(), &pin, "music", "a.mp3", b"abc");
    assert_eq!(code, 403);
    assert!(w.names(&w.music()).is_empty());
    assert!(events(&mut w).contains(&TransferEvent::Locked));
    // Leaving and re-entering S19 is a new server: it works again.
    let World { server, .. } = w;
    drop(server);
    let w2 = TransferServer::start_with_limits("pt_BR", &roms, local(), limits()).unwrap();
    let pin = digits(&w2.pin);
    assert_eq!(upload(w2.addr, &pin, "music", "a.mp3", b"abc").0, 200);
}
