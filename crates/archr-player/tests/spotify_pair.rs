//! The console's key page (plan 4, Task 5): a small HTTP page the app
//! serves on the LAN while S31b (or S33d) is open, where the phone pastes
//! the Soloist key (or the Web API Client ID) with the PIN shown on the
//! console. Every test runs the real server on 127.0.0.1 and talks to it
//! over a plain socket; nothing leaves the loopback.
use archr_player::spotify::pair::{
    Bind, Form, PairServer, Received, MAX_BODY, MAX_WRONG_PINS, PAGE_LIFETIME, PORTS,
};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

const KEY: &str = "Zk3vQ9-pL_2mXr8TnB4wYc7d";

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

fn local(lifetime: Duration) -> Bind {
    Bind {
        ports: 0..=0,
        lifetime,
        wrong_pin_delay: Duration::from_millis(20),
        ..PairServer::default_bind(IpAddr::V4(Ipv4Addr::LOCALHOST))
    }
}

fn server(form: Form) -> PairServer {
    capture_log();
    PairServer::start_with(form, "pt_BR", local(PAGE_LIFETIME)).unwrap()
}

fn digits(pin: &str) -> String {
    pin.chars().filter(char::is_ascii_digit).collect()
}

/// The status code and the whole answer of one request.
fn request(addr: SocketAddr, raw: &[u8]) -> (u16, String) {
    let text = String::from_utf8_lossy(raw).replace("Host: x\r\n", &format!("Host: {addr}\r\n"));
    request_raw(addr, text.as_bytes())
}

/// The request exactly as given.
fn request_raw(addr: SocketAddr, raw: &[u8]) -> (u16, String) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(raw).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let code = text
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (code, text)
}

fn get(addr: SocketAddr, path: &str) -> (u16, String) {
    request(
        addr,
        format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes(),
    )
}

fn post(addr: SocketAddr, body: &str) -> (u16, String) {
    request(
        addr,
        format!(
            "POST / HTTP/1.1\r\nHost: x\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    )
}

/// `poll` until something arrives (the server answers before it hands
/// the value over, so give the thread a moment).
fn wait(s: &mut PairServer) -> Option<Received> {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if let Some(r) = s.poll() {
            return Some(r);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

fn wrong_pin(pin: &str) -> String {
    let d = digits(pin);
    let n: u32 = d.parse().unwrap();
    format!("{:06}", (n + 1) % 1_000_000)
}

#[test]
fn constants_follow_the_plan() {
    assert_eq!(PORTS, 8080..=8089);
    assert_eq!(PAGE_LIFETIME, Duration::from_secs(600));
    assert_eq!(MAX_BODY, 2048);
    assert_eq!(MAX_WRONG_PINS, 5);
}

#[test]
fn serves_page_with_form() {
    let s = server(Form::SoloistKey);
    let (code, page) = get(s.addr, "/");
    assert_eq!(code, 200, "{page}");
    assert!(page.contains("text/html; charset=utf-8"), "{page}");
    assert!(page.contains("Cache-Control: no-store"), "{page}");
    assert!(page.contains("Content-Security-Policy"), "{page}");
    assert!(page.contains("<html lang=\"pt-BR\""), "{page}");
    assert!(page.contains("method=\"post\""), "{page}");
    assert!(page.contains("name=\"pin\""), "{page}");
    assert!(page.contains("name=\"value\""), "{page}");
    assert!(page.contains(">Enviar<"), "{page}");
    // One inline document: no external assets.
    for outside in ["src=", "href=\"http", "<link", "@import", "url("] {
        assert!(!page.contains(outside), "{outside} in {page}");
    }
    // The client id form is another field.
    let c = server(Form::ClientId);
    let (_, other) = get(c.addr, "/");
    assert!(other.contains("Client ID"), "{other}");
    assert_ne!(page.split("<body").nth(1), other.split("<body").nth(1));
}

#[test]
fn page_is_in_the_system_language() {
    capture_log();
    let s = PairServer::start_with(Form::SoloistKey, "en", local(PAGE_LIFETIME)).unwrap();
    let (_, page) = get(s.addr, "/");
    assert!(page.contains("<html lang=\"en\""), "{page}");
    assert!(page.contains(">Send<"), "{page}");
}

#[test]
fn qr_pin_fills_the_field_and_nothing_else_is_echoed() {
    let s = server(Form::SoloistKey);
    let (_, page) = get(s.addr, "/?p=123456");
    assert!(page.contains("value=\"123456\""), "{page}");
    let (_, page) = get(s.addr, "/?p=%22%3E%3Cscript%3E");
    assert!(!page.contains("<script"), "{page}");
    assert!(
        page.contains("name=\"pin\" inputmode=\"numeric\" maxlength=\"7\" required value=\"\""),
        "{page}"
    );
}

#[test]
fn other_paths_and_methods_refused() {
    let s = server(Form::SoloistKey);
    assert_eq!(get(s.addr, "/favicon.ico").0, 404);
    let (code, _) = request(
        s.addr,
        b"PUT / HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(code, 405);
}

#[test]
fn url_has_pin_without_spaces() {
    let s = server(Form::SoloistKey);
    assert_eq!(s.pin.len(), 7, "{:?}", s.pin);
    assert_eq!(s.pin.as_bytes()[3], b' ', "{:?}", s.pin);
    assert_eq!(digits(&s.pin).len(), 6);
    assert_eq!(s.url(), format!("http://{}/?p={}", s.addr, digits(&s.pin)));
    assert!(!s.url().contains(' '));
}

#[test]
fn pins_are_random() {
    let a = server(Form::SoloistKey);
    let b = server(Form::SoloistKey);
    let c = server(Form::SoloistKey);
    assert!(
        a.pin != b.pin || b.pin != c.pin,
        "{} {} {}",
        a.pin,
        b.pin,
        c.pin
    );
}

#[test]
fn right_pin_delivers_key_once() {
    let mut s = server(Form::SoloistKey);
    let body = format!("pin={}&value={KEY}", digits(&s.pin));
    let (code, page) = post(s.addr, &body);
    assert_eq!(code, 200, "{page}");
    assert!(!page.contains(KEY), "the answer echoes the key");
    assert_eq!(wait(&mut s), Some(Received::Key(KEY.into())));
    // Single use: the server is gone once the key arrived.
    let until = Instant::now() + Duration::from_secs(2);
    while s.running() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!s.running());
    assert!(TcpStream::connect(s.addr).is_err(), "still listening");
    assert_eq!(s.poll(), None);
}

#[test]
fn pin_with_space_and_spaces_around_value_accepted() {
    let mut s = server(Form::SoloistKey);
    let pin = s.pin.replace(' ', "+");
    let (code, _) = post(s.addr, &format!("value=+{KEY}+&pin={pin}"));
    assert_eq!(code, 200);
    assert_eq!(wait(&mut s), Some(Received::Key(KEY.into())));
}

#[test]
fn client_id_form_takes_a_client_id() {
    let mut s = server(Form::ClientId);
    let id = "0123456789ABCDEF0123456789abcdef";
    let (code, _) = post(s.addr, &format!("pin={}&value={id}", digits(&s.pin)));
    assert_eq!(code, 200);
    assert_eq!(
        wait(&mut s),
        Some(Received::ClientId(id.to_ascii_lowercase()))
    );
}

#[test]
fn value_of_the_wrong_shape_refused_without_echo() {
    let mut s = server(Form::SoloistKey);
    let bad = "not%20a%20key%20%3Cb%3E";
    let (code, page) = post(s.addr, &format!("pin={}&value={bad}", digits(&s.pin)));
    assert_eq!(code, 400, "{page}");
    assert!(
        !page.contains("not a key") && !page.contains("<b>"),
        "{page}"
    );
    assert_eq!(wait(&mut s), None);
    assert!(s.running(), "a bad value does not close the page");
    let c = server(Form::ClientId);
    assert_eq!(
        post(c.addr, &format!("pin={}&value={KEY}", digits(&c.pin))).0,
        400
    );
}

#[test]
fn wrong_pin_refused_and_counted() {
    let mut s = server(Form::SoloistKey);
    let (code, page) = post(s.addr, &format!("pin={}&value={KEY}", wrong_pin(&s.pin)));
    assert_eq!(code, 403, "{page}");
    assert!(!page.contains(KEY));
    assert_eq!(wait(&mut s), Some(Received::WrongPin));
    assert!(s.running());
    // The right one still works afterwards.
    post(s.addr, &format!("pin={}&value={KEY}", digits(&s.pin)));
    assert_eq!(wait(&mut s), Some(Received::Key(KEY.into())));
}

#[test]
fn wrong_pins_are_slowed_down() {
    capture_log();
    let mut bind = local(PAGE_LIFETIME);
    bind.wrong_pin_delay = Duration::from_millis(300);
    let mut s = PairServer::start_with(Form::SoloistKey, "pt_BR", bind).unwrap();
    let t = Instant::now();
    post(s.addr, &format!("pin={}&value={KEY}", wrong_pin(&s.pin)));
    post(s.addr, &format!("pin={}&value={KEY}", wrong_pin(&s.pin)));
    assert!(
        t.elapsed() >= Duration::from_millis(600),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(wait(&mut s), Some(Received::WrongPin));
    // The default delay is a second per wrong PIN.
    assert_eq!(
        PairServer::default_bind(IpAddr::V4(Ipv4Addr::LOCALHOST)).wrong_pin_delay,
        Duration::from_secs(1)
    );
}

#[test]
fn five_wrong_pins_change_pin() {
    let mut s = server(Form::SoloistKey);
    let old = s.pin.clone();
    for _ in 0..MAX_WRONG_PINS {
        post(s.addr, &format!("pin={}&value={KEY}", wrong_pin(&old)));
    }
    let mut got = Vec::new();
    while let Some(r) = wait(&mut s) {
        let done = matches!(r, Received::NewPin(_));
        got.push(r);
        if done {
            break;
        }
    }
    assert_eq!(got.len(), MAX_WRONG_PINS as usize, "{got:?}");
    assert!(got[..4].iter().all(|r| *r == Received::WrongPin), "{got:?}");
    let Received::NewPin(new) = &got[4] else {
        panic!("{got:?}")
    };
    assert_eq!(&s.pin, new);
    assert_eq!(s.url(), format!("http://{}/?p={}", s.addr, digits(new)));
    // The old PIN no longer opens it (unless the draw repeated it).
    if digits(&old) != digits(new) {
        let (code, _) = post(s.addr, &format!("pin={}&value={KEY}", digits(&old)));
        assert_eq!(code, 403);
        assert_eq!(wait(&mut s), Some(Received::WrongPin));
    }
    post(s.addr, &format!("pin={}&value={KEY}", digits(new)));
    assert_eq!(wait(&mut s), Some(Received::Key(KEY.into())));
}

#[test]
fn change_pin_from_the_console() {
    let mut s = server(Form::SoloistKey);
    let old = s.pin.clone();
    let mut new = s.change_pin();
    for _ in 0..5 {
        if digits(&new) != digits(&old) {
            break;
        }
        new = s.change_pin();
    }
    assert_ne!(digits(&new), digits(&old), "change_pin draws a new PIN");
    assert_eq!(s.pin, new);
    let (code, _) = post(s.addr, &format!("pin={}&value={KEY}", digits(&old)));
    assert_eq!(code, 403);
    assert_eq!(wait(&mut s), Some(Received::WrongPin));
    post(s.addr, &format!("pin={}&value={KEY}", digits(&new)));
    assert_eq!(wait(&mut s), Some(Received::Key(KEY.into())));
}

#[test]
fn body_over_2_kb_refused() {
    let mut s = server(Form::SoloistKey);
    let pad = "a".repeat(MAX_BODY);
    let (code, page) = post(
        s.addr,
        &format!("pin={}&value={KEY}&x={pad}", digits(&s.pin)),
    );
    assert_eq!(code, 413, "{page}");
    assert_eq!(wait(&mut s), None);
    // A Content-Length over the cap is refused before the body is read.
    let (code, _) = request(
        s.addr,
        format!("POST / HTTP/1.1\r\nHost: x\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", 10 * 1024 * 1024).as_bytes(),
    );
    assert_eq!(code, 413);
    // Headers that never end are cut too.
    let mut raw = b"GET / HTTP/1.1\r\n".to_vec();
    raw.extend(std::iter::repeat_n(b'a', 16 * 1024));
    assert_eq!(request(s.addr, &raw).0, 431);
    assert!(s.running());
}

#[test]
fn wrong_content_type_refused() {
    let mut s = server(Form::SoloistKey);
    let body = format!("pin={}&value={KEY}", digits(&s.pin));
    for ct in [
        "text/plain",
        "multipart/form-data; boundary=x",
        "application/json",
    ] {
        let (code, _) = request(
            s.addr,
            format!(
                "POST / HTTP/1.1\r\nHost: x\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
        assert_eq!(code, 415, "{ct}");
    }
    let (code, _) = request(
        s.addr,
        format!("POST / HTTP/1.1\r\nHost: x\r\nContent-Type: application/x-www-form-urlencoded\r\nConnection: close\r\n\r\n{body}").as_bytes(),
    );
    assert_eq!(code, 411);
    assert_eq!(wait(&mut s), None);
}

#[test]
fn slow_client_cut_after_read_timeout() {
    capture_log();
    let mut bind = local(PAGE_LIFETIME);
    bind.read_timeout = Duration::from_millis(300);
    let mut s = PairServer::start_with(Form::SoloistKey, "pt_BR", bind).unwrap();
    let mut slow = TcpStream::connect(s.addr).unwrap();
    slow.write_all(b"POST / HTTP/1.1\r\n").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    // The next client is served.
    post(s.addr, &format!("pin={}&value={KEY}", digits(&s.pin)));
    assert_eq!(wait(&mut s), Some(Received::Key(KEY.into())));
}

#[test]
fn stops_after_lifetime() {
    capture_log();
    let mut s =
        PairServer::start_with(Form::SoloistKey, "pt_BR", local(Duration::from_millis(300)))
            .unwrap();
    assert!(s.running());
    std::thread::sleep(Duration::from_millis(700));
    assert!(!s.running());
    assert!(TcpStream::connect(s.addr).is_err(), "still listening");
    assert_eq!(s.poll(), None);
}

#[test]
fn closed_when_the_screen_closes() {
    let s = server(Form::SoloistKey);
    let addr = s.addr;
    let t = Instant::now();
    drop(s);
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    assert!(TcpStream::connect(addr).is_err(), "still listening");
}

#[test]
fn closed_when_the_screen_closes_during_a_slow_request() {
    let s = server(Form::SoloistKey);
    let addr = s.addr;
    let mut slow = TcpStream::connect(addr).unwrap();
    slow.write_all(b"POST / HTTP/1.1\r\n").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let t = Instant::now();
    drop(s);
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    assert!(TcpStream::connect(addr).is_err(), "still listening");
}

#[test]
fn port_falls_back_when_8080_busy() {
    capture_log();
    // Two neighbouring free ports: hold the first, expect the second.
    let (busy, next) = loop {
        let a = TcpListener::bind("127.0.0.1:0").unwrap();
        let p = a.local_addr().unwrap().port();
        if p < u16::MAX && TcpListener::bind(("127.0.0.1", p + 1)).is_ok() {
            break (a, p + 1);
        }
    };
    let first = busy.local_addr().unwrap().port();
    let mut bind = local(PAGE_LIFETIME);
    bind.ports = first..=next;
    let s = PairServer::start_with(Form::SoloistKey, "pt_BR", bind).unwrap();
    assert_eq!(s.addr.port(), next);
    // Every port busy: an error, not a page somewhere else.
    let mut bind = local(PAGE_LIFETIME);
    bind.ports = first..=first;
    let e = PairServer::start_with(Form::SoloistKey, "pt_BR", bind).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::AddrInUse);
}

#[test]
fn nothing_logged() {
    let mut s = server(Form::SoloistKey);
    let pin = digits(&s.pin);
    post(s.addr, &format!("pin={}&value={KEY}", wrong_pin(&s.pin)));
    post(s.addr, &format!("pin={pin}&value=bad%20{KEY}"));
    get(s.addr, &format!("/?p={pin}"));
    post(s.addr, &format!("pin={pin}&value={KEY}"));
    assert_eq!(wait(&mut s), Some(Received::WrongPin));
    assert_eq!(wait(&mut s), Some(Received::Key(KEY.into())));
    let log = LOG.lock().unwrap().clone();
    assert!(!log.is_empty(), "the page logs what it does");
    assert!(!log.contains(KEY), "{log}");
    assert!(!log.contains(&pin), "{log}");
    assert!(!log.contains(&s.pin), "{log}");
    let shown = format!("{:?}", s);
    assert!(!shown.contains(&pin), "Debug shows the PIN: {shown}");
}

#[test]
fn client_id_page_sends_the_phone_to_the_login() {
    use archr_player::spotify::pair::Next;
    capture_log();
    let next: Next = Box::new(|id: &str| {
        format!("https://accounts.spotify.com/authorize?client_id={id}&response_type=code")
    });
    let mut s =
        PairServer::start_with_next(Form::ClientId, "pt_BR", local(PAGE_LIFETIME), Some(next))
            .unwrap();
    // The page tells what to add to the app first.
    let (_, page) = get(s.addr, "/");
    assert!(
        page.contains("https://arch-r.io/spotify/callback/"),
        "{page}"
    );
    let id = "0123456789ABCDEF0123456789abcdef";
    let (code, done) = post(s.addr, &format!("pin={}&value={id}", digits(&s.pin)));
    assert_eq!(code, 200, "{done}");
    let lower = id.to_ascii_lowercase();
    assert!(
        done.contains(&format!(
            "href=\"https://accounts.spotify.com/authorize?client_id={lower}&amp;response_type=code\""
        )),
        "{done}"
    );
    assert!(done.contains(">Entrar no Spotify<"), "{done}");
    assert_eq!(wait(&mut s), Some(Received::ClientId(lower.clone())));
    // Not in the log.
    assert!(!LOG.lock().unwrap().contains(&lower));
}

/// Plan 5, Task 2: the same page asks for an optional service key
/// (NewsData's or API-Football's), checks its shape, and hands it over once.
#[test]
fn service_page_hands_the_key_once() {
    use archr_player::keys::{Secret, Service};
    let news = "pub_0123456789abcdefghij0123456789";
    let scores = "0123456789abcdef0123456789abcdef";
    let mut s = server(Form::Service(Service::NewsData));
    // The page names the service and says what to paste.
    let (code, page) = get(s.addr, "/");
    assert_eq!(code, 200);
    assert!(page.contains("NewsData"), "{page}");
    // A key of the other service's shape is refused, not echoed.
    let (code, page) = post(s.addr, &format!("pin={}&value={scores}", digits(&s.pin)));
    assert_eq!(code, 400, "{page}");
    assert!(!page.contains(scores));
    assert_eq!(wait(&mut s), None);
    assert!(s.running());
    // The right one is handed over once, never echoed.
    let (code, page) = post(s.addr, &format!("pin={}&value={news}", digits(&s.pin)));
    assert_eq!(code, 200, "{page}");
    assert!(!page.contains(news), "the answer echoes the key");
    assert_eq!(
        wait(&mut s),
        Some(Received::ServiceKey(
            Service::NewsData,
            Secret::new(news.into())
        ))
    );
    let until = Instant::now() + Duration::from_secs(2);
    while s.running() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!s.running(), "single use");
    assert_eq!(s.poll(), None);
    // Neither the key nor its Debug nor the log holds it.
    let received = Received::ServiceKey(Service::NewsData, Secret::new(news.into()));
    assert!(!format!("{received:?}").contains(news));
    assert!(!LOG.lock().unwrap().contains(news));
    // API-Football's page takes its 32 hexadecimal digits.
    let mut s = server(Form::Service(Service::ApiFootball));
    let (_, page) = get(s.addr, "/");
    assert!(page.contains("API-Football"), "{page}");
    let (code, _) = post(s.addr, &format!("pin={}&value={scores}", digits(&s.pin)));
    assert_eq!(code, 200);
    assert_eq!(
        wait(&mut s),
        Some(Received::ServiceKey(
            Service::ApiFootball,
            Secret::new(scores.into())
        ))
    );
}

/// DNS rebinding: a page in a LAN browser reaches the console under the
/// attacker's name. The key page answers only to its own `ip:port` (and an
/// `Origin` that is its own), before any PIN is looked at; the same server
/// serves the Soloist key, the Client ID and the service keys.
#[test]
fn rebinding_host_refused_for_every_form_and_no_pin_counted() {
    use archr_player::keys::Service;
    for form in [
        Form::SoloistKey,
        Form::ClientId,
        Form::Service(Service::NewsData),
    ] {
        let mut s = server(form);
        let a = s.addr;
        let pin = digits(&s.pin);
        let body = format!("pin={pin}&value=x");
        let post = |host: &str, extra: &str, body: &str| {
            request_raw(
                a,
                format!(
                    "POST / HTTP/1.1\r\n{host}Content-Type: application/x-www-form-urlencoded\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
        };
        let evil = format!("Host: evil.example:{}\r\n", a.port());
        let ok = format!("Host: {a}\r\n");
        assert_eq!(
            request_raw(a, format!("GET / HTTP/1.1\r\n{evil}\r\n").as_bytes()).0,
            421,
            "{form:?}"
        );
        assert_eq!(post(&evil, "", &body).0, 421);
        assert_eq!(post("", "", &body).0, 421, "no Host");
        assert_eq!(
            post(&format!("{ok}Host: evil.example\r\n"), "", &body).0,
            421,
            "two Hosts"
        );
        assert_eq!(
            post(&ok, "Origin: http://evil.example\r\n", &body).0,
            421,
            "foreign Origin"
        );
        // Wrong PINs through the rebound name are not counted (more than
        // MAX_WRONG_PINS of them draw no new PIN).
        for _ in 0..(MAX_WRONG_PINS as usize + 3) {
            assert_eq!(post(&evil, "", "pin=000000&value=x").0, 421);
        }
        assert!(s.poll().is_none(), "{form:?}: nothing reached the screen");
        assert_eq!(digits(&s.pin), pin);
        // Its own address works: the page, and a wrong PIN counts.
        assert_eq!(
            request_raw(a, format!("GET / HTTP/1.1\r\n{ok}\r\n").as_bytes()).0,
            200
        );
        let (code, _) = post(&ok, "Origin: http://127.0.0.1:0\r\n", "pin=000000&value=x");
        assert_eq!(code, 421, "an Origin that is not this port");
        let (code, _) = post(
            &ok,
            &format!("Origin: http://{a}\r\n"),
            "pin=000000&value=x",
        );
        assert_eq!(code, 403);
        assert_eq!(s.poll(), Some(Received::WrongPin));
    }
}
