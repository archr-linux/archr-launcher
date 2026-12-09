//! The app's link to archr-playerd: away, it says so and never panics;
//! back, it reconnects (every 2 s) and brings the daemon's state.
use archr_player::daemon::DaemonLink;
use archr_player_proto::{encode, Command, Event, Reply, Snapshot};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::time::{Duration, Instant};

#[test]
fn daemon_away_then_back() {
    let dir = std::env::temp_dir().join(format!("arch-player-daemon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);

    let mut link = DaemonLink::start();
    std::thread::sleep(Duration::from_millis(200));
    assert!(!link.connected());
    assert!(link.send(Command::Play).is_err());
    assert_eq!(link.drain(), None);

    // The daemon comes up: the link subscribes and gets a state event.
    let listener = UnixListener::bind(archr_player_proto::socket_path()).unwrap();
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut writer = stream;
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let req = archr_player_proto::decode_request(&line).unwrap();
        assert_eq!(req.cmd, Command::Subscribe);
        writer
            .write_all(encode(&Reply::Ok { id: req.id }).as_bytes())
            .unwrap();
        let state = Snapshot {
            playing: true,
            ..Snapshot::default()
        };
        writer
            .write_all(encode(&Event::State(state)).as_bytes())
            .unwrap();
        // Keep the connection until the test has seen the state.
        let _ = wait.recv();
    });
    let began = Instant::now();
    let mut got = None;
    while began.elapsed() < Duration::from_secs(5) && got.is_none() {
        got = link.drain();
        std::thread::sleep(Duration::from_millis(20));
    }
    let snapshot = got.expect("state within 5 s (reconnect every 2 s)");
    assert!(snapshot.playing);
    assert!(link.connected());
    done.send(()).unwrap();
    server.join().unwrap();
    // The daemon went away again: no panic, the link says so.
    let began = Instant::now();
    while link.connected() && began.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!link.connected());
    let _ = std::fs::remove_dir_all(&dir);
}
