//! A stand-in for Spotify Soloist in the supervisor's tests (no network,
//! no real binary). It takes Soloist's command line, appends its argv and
//! pid to `<data>/../fake-runs.jsonl`, and follows the script in
//! `<data>/../fake-script`, one step per line:
//!
//! - `exit <code>`: exit at once with that code;
//! - `alloc <MiB>`: allocate and touch that much memory (RSS);
//! - `listen`: bind 127.0.0.1:0 and write the port to `<data>/ws.port`,
//!   as Soloist does with `--ws 127.0.0.1:0`;
//! - `accept`: wait for a WebSocket client;
//! - `send <fixture>`: a recorded fixture of tests/fixtures/soloist as one
//!   text frame;
//! - `raw <json>`: that line as one text frame;
//! - `frag <json>`: that line padded with spaces to 10 KiB and sent as
//!   fragmented frames of 4096 bytes (Soloist splits messages over 4 KiB);
//! - `sleep <ms>`;
//! - `say <text>`: that line on stderr (Soloist's log);
//! - `close`: drop the client;
//! - `hang`: never answer again (the process stays).
//!
//! After the last step it serves: every command it receives is appended
//! to `<data>/../fake-recv.jsonl` and answered (`get_state` with the
//! recorded "requires authentication" error, anything else with a
//! `command_result`); a client that goes is replaced by the next one.
//! Without a script: `listen`, `accept`, then serve. Every client
//! accepted adds a line to `<data>/../fake-accepts.log`.

use std::io::{ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tungstenite::protocol::frame::coding::{Data, OpCode};
use tungstenite::protocol::frame::Frame;
use tungstenite::{Message, WebSocket};

fn fixture(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/soloist")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn append(path: &Path, line: &str) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(f, "{line}").unwrap();
}

struct Fake {
    data: PathBuf,
    listener: Option<TcpListener>,
    ws: Option<WebSocket<TcpStream>>,
    memory: Vec<Vec<u8>>,
}

impl Fake {
    fn listen(&mut self) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let tmp = self.data.join("ws.port.tmp");
        std::fs::write(&tmp, port.to_string()).unwrap();
        std::fs::rename(&tmp, self.data.join("ws.port")).unwrap();
        self.listener = Some(l);
    }

    fn accept(&mut self) {
        let (stream, _) = self
            .listener
            .as_ref()
            .expect("listen first")
            .accept()
            .unwrap();
        let ws = tungstenite::accept(stream).unwrap();
        append(&self.data.join("../fake-accepts.log"), "accept");
        ws.get_ref()
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        self.ws = Some(ws);
    }

    fn text(&mut self, s: &str) {
        let ws = self.ws.as_mut().expect("accept first");
        ws.send(Message::text(s)).unwrap();
    }

    fn frag(&mut self, s: &str) {
        let mut body = s.as_bytes().to_vec();
        body.resize(body.len().max(10 * 1024), b' ');
        let ws = self.ws.as_mut().expect("accept first");
        let pieces: Vec<&[u8]> = body.chunks(4096).collect();
        for (i, p) in pieces.iter().enumerate() {
            let op = if i == 0 {
                OpCode::Data(Data::Text)
            } else {
                OpCode::Data(Data::Continue)
            };
            let last = i + 1 == pieces.len();
            ws.write(Message::Frame(Frame::message(p.to_vec(), op, last)))
                .unwrap();
        }
        ws.flush().unwrap();
    }

    fn step(&mut self, line: &str) {
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        match cmd {
            "exit" => std::process::exit(arg.parse().unwrap()),
            "alloc" => {
                let mb: usize = arg.parse().unwrap();
                for _ in 0..mb {
                    self.memory.push(vec![1u8; 1 << 20]);
                }
            }
            "listen" => self.listen(),
            "accept" => self.accept(),
            "send" => self.text(&fixture(arg)),
            "raw" => self.text(arg),
            "frag" => self.frag(arg),
            "sleep" => std::thread::sleep(Duration::from_millis(arg.parse().unwrap())),
            "say" => eprintln!("{arg}"),
            "close" => {
                if let Some(mut ws) = self.ws.take() {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                }
            }
            "hang" => loop {
                std::thread::sleep(Duration::from_secs(3600));
            },
            "" => {}
            other => panic!("fake_soloist: unknown step {other:?}"),
        }
    }

    fn serve(&mut self) -> ! {
        let recv = self.data.join("../fake-recv.jsonl");
        loop {
            if self.ws.is_none() {
                if self.listener.is_none() {
                    self.listen();
                }
                self.accept();
            }
            let ws = self.ws.as_mut().unwrap();
            match ws.read() {
                Ok(Message::Text(t)) => {
                    append(&recv, t.as_str());
                    let v: serde_json::Value = serde_json::from_str(t.as_str()).unwrap_or_default();
                    let name = v["command"].as_str().unwrap_or("").to_owned();
                    let reply = if name == "get_state" {
                        fixture("rec-error-requires-auth.json")
                    } else {
                        serde_json::json!({"type": "command_result", "command": name}).to_string()
                    };
                    let _ = ws.send(Message::text(reply));
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(_) => self.ws = None,
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = args
        .iter()
        .position(|a| a == "-D")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .expect("-D <data dir>");
    std::fs::create_dir_all(&data).unwrap();
    let run = serde_json::json!({"pid": std::process::id(), "argv": args});
    append(&data.join("../fake-runs.jsonl"), &run.to_string());
    let script = std::fs::read_to_string(data.join("../fake-script"))
        .unwrap_or_else(|_| "listen\naccept\n".into());
    let mut fake = Fake {
        data,
        listener: None,
        ws: None,
        memory: Vec::new(),
    };
    for line in script.lines() {
        fake.step(line.trim_end());
    }
    let _ = &fake.memory;
    fake.serve()
}
