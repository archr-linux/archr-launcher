use archr_player_proto::MAX_LINE;
use archr_playerd::engine::fake::FakeEngine;
use archr_playerd::resume::ResumeStore;
use archr_playerd::server::{serve, MAX_CLIENTS};
use archr_playerd::state::{Player, Power};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct NoPower;
impl Power for NoPower {
    fn power_off(&mut self) {}
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("archr-server-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn new_player(d: &std::path::Path) -> Player<FakeEngine, NoPower> {
    Player::new(
        FakeEngine::default(),
        NoPower,
        ResumeStore::load(&d.join("resume.json")),
        Instant::now(),
    )
}

/// Starts a daemon on DIR/sock in a thread and waits until it answers.
fn start(d: &std::path::Path) -> PathBuf {
    let sock = d.join("sock");
    let (s, p) = (sock.clone(), new_player(d));
    std::thread::spawn(move || serve(&s, p));
    for _ in 0..200 {
        if let Ok(mut c) = Conn::open(&sock) {
            if c.ask(r#"{"id":0,"cmd":"get_state"}"#).is_some() {
                return sock;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("daemon did not start");
}

struct Conn {
    w: UnixStream,
    r: BufReader<UnixStream>,
}

impl Conn {
    fn open(sock: &std::path::Path) -> std::io::Result<Self> {
        let w = UnixStream::connect(sock)?;
        w.set_read_timeout(Some(Duration::from_secs(2)))?;
        w.set_write_timeout(Some(Duration::from_secs(2)))?;
        Ok(Conn {
            r: BufReader::new(w.try_clone()?),
            w,
        })
    }
    /// The next line, None on EOF, error or timeout.
    fn line(&mut self) -> Option<String> {
        let mut l = String::new();
        match self.r.read_line(&mut l) {
            Ok(n) if n > 0 => Some(l),
            _ => None,
        }
    }
    fn send(&mut self, line: &str) {
        let _ = self.w.write_all(line.as_bytes());
        let _ = self.w.write_all(b"\n");
    }
    /// Sends a request and returns the first reply line.
    fn ask(&mut self, line: &str) -> Option<String> {
        self.send(line);
        loop {
            let l = self.line()?;
            if l.contains("\"reply\"") {
                return Some(l);
            }
        }
    }
    fn next_state_event(&mut self) -> Option<String> {
        loop {
            let l = self.line()?;
            if l.contains(r#""event":"state""#) {
                return Some(l);
            }
        }
    }
}

#[test]
fn two_clients_both_get_state_events() {
    let d = dir("two");
    let sock = start(&d);
    let mut a = Conn::open(&sock).unwrap();
    let mut b = Conn::open(&sock).unwrap();
    assert!(a
        .ask(r#"{"id":1,"cmd":"subscribe"}"#)
        .unwrap()
        .contains("ok"));
    assert!(b
        .ask(r#"{"id":1,"cmd":"subscribe"}"#)
        .unwrap()
        .contains("ok"));
    let mut c = Conn::open(&sock).unwrap();
    let r = c
        .ask(r#"{"id":7,"cmd":"load","kind":"music","items":[{"path":"/m/a.flac"}],"start":0}"#)
        .unwrap();
    assert!(
        r.contains(r#""reply":"ok""#) && r.contains(r#""id":7"#),
        "{r}"
    );
    for conn in [&mut a, &mut b] {
        let ev = conn.next_state_event().expect("state event");
        assert!(ev.contains(r#""playing":true"#), "{ev}");
    }
}

#[test]
fn ninth_client_is_refused() {
    let d = dir("ninth");
    let sock = start(&d);
    // start()'s probe connection is closed; let the daemon see it go.
    std::thread::sleep(Duration::from_millis(100));
    let mut conns: Vec<Conn> = (0..MAX_CLIENTS)
        .map(|_| Conn::open(&sock).unwrap())
        .collect();
    for c in conns.iter_mut() {
        assert!(c.ask(r#"{"id":1,"cmd":"get_state"}"#).is_some());
    }
    let mut ninth = Conn::open(&sock).unwrap();
    assert_eq!(ninth.ask(r#"{"id":1,"cmd":"get_state"}"#), None);
    // One leaves, a new one gets in.
    drop(conns.pop());
    std::thread::sleep(Duration::from_millis(100));
    let mut again = Conn::open(&sock).unwrap();
    assert!(again.ask(r#"{"id":1,"cmd":"get_state"}"#).is_some());
}

#[test]
fn overlong_line_closes_that_client_only() {
    let d = dir("overlong");
    let sock = start(&d);
    let mut good = Conn::open(&sock).unwrap();
    let mut bad = Conn::open(&sock).unwrap();
    let junk = vec![b'x'; MAX_LINE + 4096];
    let _ = bad.w.write_all(&junk);
    assert_eq!(
        bad.line(),
        None,
        "the daemon must close the overlong client"
    );
    assert!(good
        .ask(r#"{"id":2,"cmd":"get_state"}"#)
        .unwrap()
        .contains("state"));
}

#[test]
fn stale_socket_file_is_replaced() {
    let d = dir("stale");
    let sock = d.join("sock");
    drop(UnixListener::bind(&sock).unwrap());
    assert!(sock.exists());
    let (s, p) = (sock.clone(), new_player(&d));
    std::thread::spawn(move || serve(&s, p));
    let mut ok = false;
    for _ in 0..200 {
        if let Ok(mut c) = Conn::open(&sock) {
            ok = c.ask(r#"{"id":0,"cmd":"get_state"}"#).is_some();
            if ok {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(ok);
}

#[test]
fn second_daemon_refuses_to_start() {
    let d = dir("second");
    let sock = start(&d);
    let err = serve(&sock, new_player(&d)).unwrap_err();
    assert!(err.to_string().contains("already running"), "{err}");
    // The first one still answers.
    let mut c = Conn::open(&sock).unwrap();
    assert!(c.ask(r#"{"id":1,"cmd":"get_state"}"#).is_some());
}
