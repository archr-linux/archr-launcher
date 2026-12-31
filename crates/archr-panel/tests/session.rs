//! Signing in: nothing without a session, and what a wrong password costs.
mod common;
use archr_panel::session::{Sessions, LIFE};
use common::Console;
use std::io::Write;
use std::time::{Duration, Instant};

#[test]
fn nothing_of_the_console_answers_without_a_session() {
    let c = Console::locked("senha-boa");
    for (method, target) in [
        ("GET", "/api/status"),
        ("GET", "/api/places"),
        ("GET", "/api/screen"),
        ("GET", "/api/anything"),
        ("POST", "/api/delete"),
        ("POST", "/api/poweroff"),
        ("PUT", "/api/put"),
    ] {
        let a = c.send(method, target, "", b"");
        assert_eq!(
            (a.code, a.error().as_str()),
            (401, "session"),
            "{method} {target}"
        );
    }
    let forged = c.send(
        "GET",
        "/api/status",
        "Cookie: panel=00000000000000000000000000000000\r\n",
        b"",
    );
    assert_eq!(forged.code, 401);
}

#[test]
fn the_right_password_opens_a_session_the_page_cannot_read() {
    let c = Console::locked("senha-boa");
    let a = c.login("senha-boa");
    assert_eq!(a.code, 200);
    let cookie = a.header("Set-Cookie").unwrap();
    for part in ["HttpOnly", "SameSite=Strict", "Path=/", "Max-Age=43200"] {
        assert!(cookie.contains(part), "{cookie}");
    }
    let value = cookie.split(';').next().unwrap();
    assert_eq!(value.len(), "panel=".len() + 32, "{cookie}");
    let again = c.login("senha-boa").header("Set-Cookie").unwrap();
    assert_ne!(cookie, again);
}

#[test]
fn passwords_with_odd_characters_sign_in() {
    for password in ["a&b+c", "sênha", "com espaço", "\"aspas\\\"", "a=b"] {
        assert_eq!(
            Console::locked(password).login(password).code,
            200,
            "{password}"
        );
    }
}

#[test]
fn only_the_shipped_password_is_called_the_default() {
    let c = Console::locked("archr");
    assert_eq!(c.login("archr").json()["default_password"], true);
    let c = Console::locked("outra");
    assert_eq!(c.login("outra").json()["default_password"], false);
    // Never written yet: the shipped one.
    std::fs::remove_file(c.at("/storage/.config/system/configs/system.cfg")).unwrap();
    assert_eq!(c.login("archr").code, 200);
}

#[test]
fn a_wrong_password_makes_the_next_one_wait() {
    let c = Console::locked("senha-boa");
    let a = c.login("errada");
    assert_eq!((a.code, a.error().as_str()), (401, "password"));
    assert!(a.header("Set-Cookie").is_none());
    // The right one, too soon: not even looked at.
    let a = c.login("senha-boa");
    assert_eq!((a.code, a.error().as_str()), (429, "wait"));
    assert_eq!(a.header("Retry-After").as_deref(), Some("1"));
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(c.login("senha-boa").code, 200);
}

#[test]
fn a_login_that_is_not_one_is_refused() {
    let c = Console::locked("senha-boa");
    for body in [
        "",
        "{}",
        "[]",
        "senha-boa",
        "{\"password\":7}",
        "{\"password\":\"\"}",
    ] {
        assert_eq!(
            c.send("POST", "/api/login", "", body.as_bytes()).code,
            400,
            "{body}"
        );
    }
    let long = format!("{{\"password\":\"{}\"}}", "a".repeat(5000));
    assert_eq!(c.send("POST", "/api/login", "", long.as_bytes()).code, 413);
}

#[test]
fn signing_out_and_a_new_password_end_the_session() {
    let mut c = Console::new();
    assert_ne!(c.get("/api/nothing").code, 401);
    let other = c.login("senha-boa").header("Set-Cookie").unwrap();
    assert_eq!(c.post("/api/logout", &serde_json::json!({})).code, 200);
    assert_eq!(c.get("/api/nothing").code, 401);
    c.cookie = other.split(';').next().unwrap().to_owned();
    assert_ne!(c.get("/api/nothing").code, 401);
    c.setting("root.password", "nova");
    assert_eq!(c.get("/api/nothing").code, 401);
    // Not even when the old password comes back.
    c.setting("root.password", "senha-boa");
    assert_eq!(c.get("/api/nothing").code, 401);
}

#[test]
fn a_session_ends_twelve_hours_after_its_last_use() {
    assert_eq!(LIFE, Duration::from_secs(12 * 3600));
    let now = Instant::now();
    let mut s = Sessions::default();
    let t = s.open("p", now).unwrap();
    let hours = |h: u64| now + Duration::from_secs(h * 3600);
    assert!(s.valid(&t, "p", hours(11)));
    assert!(s.valid(&t, "p", hours(22)));
    assert!(!s.valid(&t, "p", hours(35)));
    assert!(!s.valid(&t, "p", hours(23)));
}

#[test]
fn sessions_are_bounded_and_the_least_used_leaves() {
    let now = Instant::now();
    let mut s = Sessions::default();
    let first = s.open("p", now).unwrap();
    let second = s.open("p", now + Duration::from_secs(1)).unwrap();
    assert!(s.valid(&first, "p", now + Duration::from_secs(2)));
    for i in 0..31 {
        s.open("p", now + Duration::from_secs(3 + i)).unwrap();
    }
    assert!(s.valid(&first, "p", now + Duration::from_secs(60)));
    assert!(!s.valid(&second, "p", now + Duration::from_secs(60)));
}

#[test]
fn guesses_sent_at_once_count_as_one() {
    let c = Console::locked("senha-boa");
    // Every head is in before any body: all of them pass the door together.
    let body = b"{\"password\":\"errada\"}";
    let head = c.head("POST", "/api/login", "", body.len() as u64);
    let mut all: Vec<_> = (0..10).map(|_| c.connect()).collect();
    for s in &mut all {
        s.write_all(head.as_bytes()).unwrap();
    }
    std::thread::sleep(Duration::from_millis(300));
    for s in &mut all {
        s.write_all(body).unwrap();
    }
    let codes: Vec<u16> = all.into_iter().map(|s| Console::receive(s).code).collect();
    assert_eq!(codes.iter().filter(|c| **c == 401).count(), 1, "{codes:?}");
    assert_eq!(codes.iter().filter(|c| **c == 429).count(), 9, "{codes:?}");
}

#[test]
fn a_login_sent_by_drops_does_not_hold_its_connection() {
    let c = Console::locked("senha-boa");
    let mut s = c.connect();
    s.write_all(c.head("POST", "/api/login", "", 4000).as_bytes())
        .unwrap();
    let start = Instant::now();
    let mut drops = s.try_clone().unwrap();
    let drip = std::thread::spawn(move || {
        while start.elapsed() < Duration::from_secs(12) && drops.write_all(b" ").is_ok() {
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    assert_eq!(Console::receive(s).code, 400);
    assert!(
        start.elapsed() < Duration::from_secs(8),
        "{:?}",
        start.elapsed()
    );
    drip.join().unwrap();
}
