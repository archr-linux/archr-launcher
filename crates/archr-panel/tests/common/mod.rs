//! A console in a temporary folder, with the real panel over it.
#![allow(dead_code)]
use archr_files::files::ops::Env;
use archr_panel::app::App;
use archr_panel::http::{serve, Limits, Site};
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

pub struct Console {
    pub dir: tempfile::TempDir,
    pub addr: SocketAddr,
    pub app: Arc<App>,
    pub cookie: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

pub struct Answer {
    pub code: u16,
    pub head: String,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    pub fn error(&self) -> String {
        self.json()["error"].as_str().unwrap_or("").to_owned()
    }
    pub fn header(&self, name: &str) -> Option<String> {
        self.head.split("\r\n").find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
        })
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.thread.take().unwrap().join();
    }
}

impl Console {
    /// Signed out.
    pub fn locked(password: &str) -> Self {
        Self::start(password, Env::default())
    }

    fn start(password: &str, env: Env) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::with_env(dir.path(), env));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = app.stop();
        let site = Site {
            names: app.names(),
            limits: Limits::default(),
        };
        let (a, s) = (app.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            serve(listener, site, Arc::new(move |r: &mut _| a.answer(r)), s)
        });
        let c = Console {
            dir,
            addr,
            app,
            cookie: String::new(),
            stop,
            thread: Some(thread),
        };
        fs::create_dir_all(c.at("/storage/roms")).unwrap();
        // The process the tests' game marks name.
        fs::create_dir_all(c.at("/proc/1")).unwrap();
        c.setting("root.password", password);
        c
    }

    /// Signed in.
    pub fn new() -> Self {
        Self::with_env(Env::default())
    }

    /// Signed in, with another world under the file operations.
    pub fn with_env(env: Env) -> Self {
        let mut c = Self::start("senha-boa", env);
        let a = c.login("senha-boa");
        assert_eq!(a.code, 200, "{}", a.head);
        c.cookie = a
            .header("Set-Cookie")
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        c
    }

    pub fn at(&self, p: &str) -> PathBuf {
        self.dir.path().join(p.trim_start_matches('/'))
    }

    pub fn put(&self, p: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let p = self.at(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        p
    }

    /// One line of system.cfg, replaced or added.
    pub fn setting(&self, key: &str, value: &str) {
        let p = self.at("/storage/.config/system/configs/system.cfg");
        let old = fs::read_to_string(&p).unwrap_or_default();
        let mut text: String = old
            .lines()
            .filter(|l| !l.starts_with(&format!("{key}=")))
            .map(|l| format!("{l}\n"))
            .collect();
        text += &format!("{key}={value}\n");
        self.put(
            Path::new("/storage/.config/system/configs/system.cfg")
                .to_str()
                .unwrap(),
            text,
        );
    }

    pub fn login(&self, password: &str) -> Answer {
        self.post("/api/login", &serde_json::json!({ "password": password }))
    }

    pub fn get(&self, target: &str) -> Answer {
        self.send("GET", target, "", b"")
    }

    pub fn post(&self, target: &str, body: &Value) -> Answer {
        self.send("POST", target, "", body.to_string().as_bytes())
    }

    /// `extra`: header lines, each with its CRLF.
    pub fn send(&self, method: &str, target: &str, extra: &str, body: &[u8]) -> Answer {
        let mut c = self.connect();
        c.write_all(
            self.head(method, target, extra, body.len() as u64)
                .as_bytes(),
        )
        .unwrap();
        let _ = c.write_all(body);
        Self::receive(c)
    }

    pub fn connect(&self) -> TcpStream {
        let c = TcpStream::connect(self.addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        c
    }

    pub fn head(&self, method: &str, target: &str, extra: &str, len: u64) -> String {
        let mut h = format!(
            "{method} {target} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{extra}",
            self.addr
        );
        if !self.cookie.is_empty() {
            h += &format!("Cookie: other=1; {}\r\n", self.cookie);
        }
        if method != "GET" {
            h += &format!("Origin: http://{}\r\nContent-Length: {len}\r\n", self.addr);
        }
        h + "\r\n"
    }

    pub fn receive(mut c: TcpStream) -> Answer {
        let mut raw = Vec::new();
        let _ = c.read_to_end(&mut raw);
        let i = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("no answer");
        let head = String::from_utf8_lossy(&raw[..i]).into_owned();
        Answer {
            code: head.split(' ').nth(1).unwrap().parse().unwrap(),
            body: raw[i + 4..].to_vec(),
            head,
        }
    }
}
