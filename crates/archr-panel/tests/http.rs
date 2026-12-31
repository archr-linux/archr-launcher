//! The server itself, over real connections: who may talk to it, what a
//! broken or hostile request gets, and that a connection serves many.
use archr_panel::http::{serve, Limits, Request, Response, Site};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.thread.take().unwrap().join().unwrap();
    }
}

/// Echoes what it was asked; `/body` answers the body's length.
fn handler(r: &mut Request) -> Response {
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") => Response::bytes(200, "text/html", b"the page".to_vec()),
        ("GET", "/api/slow") => {
            std::thread::sleep(Duration::from_millis(300));
            Response::error(200, "slow")
        }
        ("POST", "/api/body") => {
            let mut v = Vec::new();
            match r.body.read_to_end(&mut v) {
                Ok(_) => Response::bytes(200, "text/plain", v.len().to_string().into_bytes()),
                Err(_) => Response::error(400, "cut"),
            }
        }
        ("POST", "/api/unread") => Response::error(409, "paused"),
        _ => Response::error(404, "not_found"),
    }
}

fn start(change: impl FnOnce(&mut Limits)) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let mut limits = Limits::default();
    change(&mut limits);
    let site = Site {
        names: vec!["archr".into(), "R36S-sala".into()],
        limits,
    };
    let s = stop.clone();
    let thread = std::thread::spawn(move || serve(listener, site, Arc::new(handler), s));
    Server {
        addr,
        stop,
        thread: Some(thread),
    }
}

/// Sends `raw` and reads until the server closes.
fn talk(s: &Server, raw: &str) -> String {
    let mut c = TcpStream::connect(s.addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    c.write_all(raw.as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    String::from_utf8_lossy(&out).into_owned()
}

fn get(s: &Server, path: &str, host: &str) -> String {
    talk(
        s,
        &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
    )
}

fn code(answer: &str) -> &str {
    answer.split(' ').nth(1).unwrap_or("none")
}

#[test]
fn the_page_answers_by_address_with_the_security_headers() {
    let s = start(|_| {});
    let a = get(&s, "/", &s.addr.to_string());
    assert_eq!(code(&a), "200", "{a}");
    assert!(a.ends_with("\r\n\r\nthe page"), "{a}");
    for h in [
        "Content-Security-Policy: default-src 'self'",
        "frame-ancestors 'none'",
        "X-Content-Type-Options: nosniff",
        "Referrer-Policy: no-referrer",
    ] {
        assert!(a.contains(h), "{h} missing in {a}");
    }
    assert!(!a.contains("unsafe-inline"));
}

#[test]
fn a_visit_by_the_consoles_name_goes_to_its_address() {
    let s = start(|_| {});
    for host in ["archr.local", "ARCHR.local", "r36s-sala.local", "archr"] {
        let a = get(&s, "/", &format!("{host}:{}", s.addr.port()));
        assert_eq!(code(&a), "302", "{host}: {a}");
        assert!(
            a.contains(&format!("Location: http://{}/\r\n", s.addr)),
            "{a}"
        );
    }
}

#[test]
fn another_name_or_no_name_is_refused() {
    let s = start(|_| {});
    for host in ["evil.example", "archr.local.evil.example", "10.0.0.1", ""] {
        assert_eq!(code(&get(&s, "/", host)), "421", "{host}");
    }
    assert_eq!(
        code(&talk(&s, "GET / HTTP/1.1\r\nConnection: close\r\n\r\n")),
        "421"
    );
    let two = format!(
        "GET / HTTP/1.1\r\nHost: {0}\r\nHost: evil.example\r\nConnection: close\r\n\r\n",
        s.addr
    );
    assert_eq!(code(&talk(&s, &two)), "421");
    // The API never answers by name: a session lives on the address.
    let a = get(&s, "/api/slow", &format!("archr.local:{}", s.addr.port()));
    assert_eq!(code(&a), "421");
}

#[test]
fn a_change_needs_the_pages_own_origin() {
    let s = start(|_| {});
    let post = |origin: &str| {
        talk(
            &s,
            &format!(
                "POST /api/body HTTP/1.1\r\nHost: {}\r\n{origin}Content-Length: 3\r\nConnection: close\r\n\r\nabc",
                s.addr
            ),
        )
    };
    assert_eq!(code(&post("")), "403");
    assert_eq!(code(&post("Origin: null\r\n")), "403");
    assert_eq!(code(&post("Origin: http://evil.example\r\n")), "403");
    let a = post(&format!("Origin: http://{}\r\n", s.addr));
    assert_eq!(code(&a), "200", "{a}");
    assert!(a.ends_with("\r\n\r\n3"), "{a}");
}

#[test]
fn a_connection_serves_one_request_after_another() {
    let s = start(|_| {});
    let one = format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", s.addr);
    let last = format!(
        "GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        s.addr
    );
    // Both in one write: the second head arrives with the first.
    let a = talk(&s, &format!("{one}{last}"));
    assert_eq!(a.matches("HTTP/1.1 200").count(), 2, "{a}");
}

#[test]
fn a_refused_body_does_not_become_the_next_request() {
    let s = start(|_| {});
    let body = "GET / HTTP/1.1\r\nHost: evil\r\n\r\n";
    let raw = format!(
        "POST /api/unread HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\nContent-Length: {1}\r\n\r\n{body}GET / HTTP/1.1\r\nHost: {0}\r\nConnection: close\r\n\r\n",
        s.addr,
        body.len()
    );
    let a = talk(&s, &raw);
    assert_eq!(a.matches("HTTP/1.1").count(), 2, "{a}");
    assert!(a.starts_with("HTTP/1.1 409"), "{a}");
    assert!(a.contains("HTTP/1.1 200"), "{a}");
}

#[test]
fn broken_heads_are_answered_and_closed() {
    let s = start(|l| l.head = Duration::from_millis(400));
    let long = format!(
        "GET / HTTP/1.1\r\nHost: {}\r\nX: {}\r\n\r\n",
        s.addr,
        "a".repeat(9000)
    );
    assert_eq!(code(&talk(&s, &long)), "431");
    assert_eq!(code(&talk(&s, "nonsense\r\n\r\n")), "400");
    let own = format!("Host: {0}\r\nOrigin: http://{0}\r\n", s.addr);
    for bad in [
        "Content-Length: 3\r\nContent-Length: 4\r\n",
        "Content-Length: +3\r\n",
        "Transfer-Encoding: chunked\r\n",
        "",
    ] {
        let a = talk(&s, &format!("POST /api/body HTTP/1.1\r\n{own}{bad}\r\nabc"));
        assert!(matches!(code(&a), "400" | "411"), "{bad}: {a}");
    }
    // A head that never ends: closed with nothing said.
    let t = Instant::now();
    assert_eq!(talk(&s, "GET / HT"), "");
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
}

#[test]
fn a_cut_body_reaches_the_handler_as_an_error() {
    let s = start(|l| l.body = Duration::from_millis(300));
    let a = talk(
        &s,
        &format!(
            "POST /api/body HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\nContent-Length: 10\r\n\r\nabc",
            s.addr
        ),
    );
    assert_eq!(code(&a), "400", "{a}");
}

#[test]
fn a_peer_outside_the_lan_gets_nothing() {
    let s = start(|l| l.peer = |_| false);
    assert_eq!(get(&s, "/", &s.addr.to_string()), "");
}

#[test]
fn idle_connections_give_way_when_the_server_is_full() {
    let s = start(|l| {
        l.connections = 2;
        l.idle = Duration::from_secs(60);
    });
    // Two browsers' connections, kept open after one answer each.
    let mut kept = Vec::new();
    for _ in 0..2 {
        let mut c = TcpStream::connect(s.addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(c, "GET / HTTP/1.1\r\nHost: {}\r\n\r\n", s.addr).unwrap();
        let mut b = [0u8; 12];
        c.read_exact(&mut b).unwrap();
        kept.push(c);
    }
    let t = Instant::now();
    assert_eq!(code(&get(&s, "/", &s.addr.to_string())), "200");
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
}

#[test]
fn stopping_does_not_wait_for_an_idle_connection() {
    let s = start(|l| l.idle = Duration::from_secs(60));
    let mut c = TcpStream::connect(s.addr).unwrap();
    write!(c, "GET / HTTP/1.1\r\nHost: {}\r\n\r\n", s.addr).unwrap();
    let mut b = [0u8; 12];
    c.read_exact(&mut b).unwrap();
    let t = Instant::now();
    drop(s);
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
}
