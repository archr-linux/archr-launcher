//! The keyed client: nothing secret in argv or the environment, exact hosts,
//! no redirects, a bounded answer, headers back, temporary files cleaned.
use archr_scraper::keyed::{CurlKeyed, KeyedHttp, Method, Req, Secret};
use archr_scraper::NetError;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const KEY: &str = "pub_0123456789abcdefghij0123456789";
const T: Duration = Duration::from_secs(10);

/// A server answering every request with `head` + `body`; counts requests.
fn serve(head: &'static str, body: Vec<u8>) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let n = hits.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { break };
            n.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let _ = write!(
                s,
                "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(&body);
        }
    });
    (port, hits)
}

fn get<'a>(url: &'a str, headers: &'a [(&'a str, &'a Secret)], limit: u64) -> Req<'a> {
    Req {
        method: Method::Get,
        url,
        headers,
        plain_headers: &[],
        body: None,
        limit,
    }
}

/// A fake curl that records argv, its environment and its stdin, and the
/// mode of the file curl was told to write; answers 200.
fn recorder(dir: &Path) -> (PathBuf, PathBuf) {
    let rec = dir.join("rec");
    std::fs::create_dir_all(&rec).unwrap();
    let script = dir.join("fakecurl");
    // Written by cp, not here: a test thread forking while this process
    // held the script open for writing would make running it fail with
    // "Text file busy" (ETXTBSY), as seen under a full workspace run.
    let text = dir.join("fakecurl.txt");
    std::fs::write(
        &text,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > {r}/argv\nenv > {r}/env\ncat > {r}/stdin\n\
             out=$(sed -n 's/^output = \"\\(.*\\)\"$/\\1/p' {r}/stdin)\n\
             stat -c %a \"$out\" > {r}/mode\nprintf 200\n",
            r = rec.display()
        ),
    )
    .unwrap();
    let copied = std::process::Command::new("cp")
        .arg(&text)
        .arg(&script)
        .status();
    assert!(copied.is_ok_and(|s| s.success()), "cp {}", script.display());
    std::fs::remove_file(&text).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    (script, rec)
}

static HOSTS: &[&str] = &["api.example.test"];

#[test]
fn no_secret_in_argv() {
    let dir = tempfile::tempdir().unwrap();
    let (script, rec) = recorder(dir.path());
    let c = CurlKeyed::new(HOSTS, dir.path().join("tmp"), T).with_program(script);
    let key = Secret::new(KEY.into());
    let hdrs = [("X-ACCESS-KEY", &key)];
    let r = c
        .send(
            &get("https://api.example.test/v1/news?lang=pt", &hdrs, 1024),
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!(r.status, 200);
    let argv = std::fs::read_to_string(rec.join("argv")).unwrap();
    let env = std::fs::read_to_string(rec.join("env")).unwrap();
    let stdin = std::fs::read_to_string(rec.join("stdin")).unwrap();
    assert!(!argv.contains(KEY), "argv: {argv}");
    assert!(!argv.contains("api.example.test"), "the URL is in argv");
    assert!(!env.contains(KEY), "env: {env}");
    assert!(stdin.contains(KEY), "the key must reach curl's config");
    assert!(stdin.contains("X-ACCESS-KEY"));
    assert_eq!(format!("{key:?}"), "<secret>");
    assert_eq!(format!("{key}"), "<secret>");
}

#[test]
fn refuses_unlisted_host() {
    let dir = tempfile::tempdir().unwrap();
    let (script, rec) = recorder(dir.path());
    let c = CurlKeyed::new(HOSTS, dir.path().join("tmp"), T).with_program(script);
    let no = AtomicBool::new(false);
    for url in [
        "https://evil.example.test/",
        "https://api.example.test.evil.test/",
        "https://sub.api.example.test/",
        "https://api.example.test@evil.test/",
        "https://user@api.example.test/",
        "https://api.example.test:8443/",
        "ftp://api.example.test/",
        "https://api.example.test/ x",
    ] {
        assert_eq!(
            c.send(&get(url, &[], 64), &no).err(),
            Some(NetError::Failed),
            "{url}"
        );
    }
    assert!(!rec.join("argv").exists(), "curl must not even start");
}

#[test]
fn refuses_http_and_redirects() {
    let dir = tempfile::tempdir().unwrap();
    let c = CurlKeyed::new(HOSTS, dir.path().join("tmp"), T);
    let no = AtomicBool::new(false);
    assert_eq!(
        c.send(&get("http://api.example.test/", &[], 64), &no).err(),
        Some(NetError::Failed)
    );
    // A redirect is the answer; it is not followed.
    let (port, hits) = serve(
        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/elsewhere",
        Vec::new(),
    );
    let lo = CurlKeyed::loopback(dir.path().join("tmp"), T);
    let url = format!("http://127.0.0.1:{port}/a");
    let r = lo.send(&get(&url, &[], 64), &no).unwrap();
    assert_eq!(r.status, 302);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    // The loopback client takes nothing else.
    assert_eq!(
        lo.send(&get("http://127.0.0.2:80/", &[], 64), &no).err(),
        Some(NetError::Failed)
    );
    assert_eq!(
        lo.send(&get("https://127.0.0.1:443/", &[], 64), &no).err(),
        Some(NetError::Failed)
    );
}

#[test]
fn body_over_limit_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (port, _) = serve("HTTP/1.1 200 OK", vec![b'x'; 1000]);
    let lo = CurlKeyed::loopback(dir.path().join("tmp"), T);
    let url = format!("http://127.0.0.1:{port}/");
    let no = AtomicBool::new(false);
    assert_eq!(
        lo.send(&get(&url, &[], 100), &no).err(),
        Some(NetError::Failed)
    );
    assert_eq!(
        lo.send(&get(&url, &[], 1000), &no).unwrap().body.len(),
        1000
    );
}

#[test]
fn response_headers_returned() {
    let dir = tempfile::tempdir().unwrap();
    let (port, _) = serve(
        "HTTP/1.1 200 OK\r\nx-ratelimit-requests-remaining: 97\r\nRetry-After: 7",
        b"{}".to_vec(),
    );
    let lo = CurlKeyed::loopback(dir.path().join("tmp"), T);
    let url = format!("http://127.0.0.1:{port}/");
    let r = lo
        .send(&get(&url, &[], 64), &AtomicBool::new(false))
        .unwrap();
    assert_eq!(r.status, 200);
    assert_eq!(r.header("X-RateLimit-Requests-Remaining"), Some("97"));
    assert_eq!(r.header("retry-after"), Some("7"));
    assert_eq!(r.body, b"{}");
}

#[test]
fn temp_files_removed_and_0600() {
    let dir = tempfile::tempdir().unwrap();
    let (script, rec) = recorder(dir.path());
    let tmp = dir.path().join("tmp");
    let c = CurlKeyed::new(HOSTS, tmp.clone(), T).with_program(script);
    c.send(
        &get("https://api.example.test/", &[], 64),
        &AtomicBool::new(false),
    )
    .unwrap();
    // While curl ran, the file it was to write was ours and 0600.
    assert_eq!(
        std::fs::read_to_string(rec.join("mode")).unwrap().trim(),
        "600"
    );
    assert_eq!(
        std::fs::read_dir(&tmp).unwrap().count(),
        0,
        "temp files left"
    );
    // And after a failure too.
    let _ = c.send(
        &get("https://api.example.test/", &[], 64),
        &AtomicBool::new(true),
    );
    assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 0);
}

#[test]
fn post_body_and_secret_header_go_in_the_config() {
    let dir = tempfile::tempdir().unwrap();
    let (script, rec) = recorder(dir.path());
    let c = CurlKeyed::new(HOSTS, dir.path().join("tmp"), T).with_program(script);
    let key = Secret::new(KEY.into());
    let hdrs = [("X-API-Key", &key)];
    let req = Req {
        method: Method::Post,
        url: "https://api.example.test/p",
        headers: &hdrs,
        plain_headers: &[("Content-Type", "application/json")],
        body: Some(br#"{"q":"a"}"#),
        limit: 64,
    };
    c.send(&req, &AtomicBool::new(false)).unwrap();
    let argv = std::fs::read_to_string(rec.join("argv")).unwrap();
    let stdin = std::fs::read_to_string(rec.join("stdin")).unwrap();
    assert!(!argv.contains("\"q\""));
    assert!(stdin.contains(r#"data = "{\"q\":\"a\"}""#), "{stdin}");
    assert!(stdin.contains("Content-Type: application/json"));
    // A header value with a line break is refused, not injected.
    let bad = Secret::new("k\r\nX-Evil: 1".into());
    let hdrs = [("X-API-Key", &bad)];
    assert_eq!(
        c.send(
            &get("https://api.example.test/", &hdrs, 8),
            &AtomicBool::new(false)
        )
        .err(),
        Some(NetError::Failed)
    );
}

fn region_host(host: &str) -> bool {
    host == "apigw.tuyaus.com" || host.starts_with("apigw-") && host.ends_with(".tuyaus.com")
}

#[test]
fn host_filter_decides_instead_of_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let (script, rec) = recorder(dir.path());
    let c = CurlKeyed::new(HOSTS, dir.path().join("tmp"), T)
        .with_host_filter(region_host)
        .with_program(script);
    assert!(c.allowed("https://apigw-ueaz.tuyaus.com/x"));
    assert!(c.allowed("https://apigw.tuyaus.com/x?a=b"));
    // The list is not consulted when a filter is set; https only, no userinfo, no port.
    assert!(!c.allowed("https://api.example.test/"));
    assert!(!c.allowed("http://apigw.tuyaus.com/"));
    assert!(!c.allowed("https://apigw.tuyaus.com:8443/"));
    assert!(!c.allowed("https://user@apigw.tuyaus.com/"));
    assert!(!c.allowed("https://apigw.tuyaus.com.evil.test/"));
    let r = c
        .send(
            &get("https://apigw-ueaz.tuyaus.com/v1", &[], 64),
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!(r.status, 200);
    assert!(rec.join("argv").exists());
}

#[test]
fn an_empty_plain_header_is_sent_empty_not_dropped() {
    // curl drops `Name:` with nothing after it; `Name;` sends it empty
    // (what Home Assistant's SDK and urllib do with `X-sid`).
    let dir = tempfile::tempdir().unwrap();
    let (script, rec) = recorder(dir.path());
    let c = CurlKeyed::new(HOSTS, dir.path().join("tmp"), T).with_program(script);
    let req = Req {
        method: Method::Get,
        url: "https://api.example.test/",
        headers: &[],
        plain_headers: &[("X-sid", ""), ("X-time", "17")],
        body: None,
        limit: 64,
    };
    c.send(&req, &AtomicBool::new(false)).unwrap();
    let stdin = std::fs::read_to_string(rec.join("stdin")).unwrap();
    assert!(stdin.contains("header = \"X-sid;\"\n"), "{stdin}");
    assert!(stdin.contains("header = \"X-time: 17\"\n"), "{stdin}");
    assert!(!stdin.contains("X-sid: "), "{stdin}");
    // Nor does it reach argv.
    let argv = std::fs::read_to_string(rec.join("argv")).unwrap();
    assert!(!argv.contains("X-sid"), "{argv}");
}
