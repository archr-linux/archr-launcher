use archr_player_proto::*;

fn item(path: &str) -> Item {
    Item {
        path: path.into(),
        title: Some("t".into()),
        artist: None,
        album: None,
    }
}

fn every_command() -> Vec<Command> {
    vec![
        Command::Load {
            kind: Kind::Music,
            items: vec![item("/a.flac"), item("/b.mp3")],
            start: 1,
            at: Some(12.5),
        },
        Command::Play,
        Command::Pause,
        Command::Toggle,
        Command::Stop,
        Command::Seek {
            secs: -10.0,
            relative: true,
        },
        Command::Next,
        Command::Prev,
        Command::Jump { index: 3 },
        Command::QueueAdd {
            items: vec![item("/c.ogg")],
        },
        Command::QueueRemove { index: 0 },
        Command::QueueMove { from: 0, to: 2 },
        Command::SetVolume { percent: 80 },
        Command::SetShuffle { on: true },
        Command::SetRepeat { mode: Repeat::All },
        Command::SetSpeed { speed: 1.5 },
        Command::SetEq {
            preset: "rock".into(),
        },
        Command::SetSleep {
            minutes: 30,
            action: SleepAction::PowerOff,
        },
        Command::SetAspect {
            aspect: Aspect::Fill,
        },
        Command::CycleTrack { track: Track::Sub },
        Command::AbLoop,
        Command::Overlay {
            path: "/dev/shm/archr-player-osd".into(),
            x: 0,
            y: 345,
            w: 640,
            h: 134,
            stride: 2560,
        },
        Command::OverlayClear,
        Command::GetState,
        Command::Subscribe,
    ]
}

#[test]
fn request_round_trip_every_command() {
    for (id, cmd) in every_command().into_iter().enumerate() {
        let req = Request { id: id as u64, cmd };
        let line = encode(&req);
        assert!(line.ends_with('\n') && !line[..line.len() - 1].contains('\n'));
        assert_eq!(decode_request(&line).unwrap(), req, "{line}");
    }
}

#[test]
fn decode_rejects_line_over_max_line() {
    let pad = "x".repeat(MAX_LINE);
    let line = format!(r#"{{"id":1,"cmd":"set_eq","preset":"{pad}"}}"#);
    assert!(line.len() > MAX_LINE);
    assert!(decode_request(&line).is_err());
}

#[test]
fn decode_rejects_unknown_cmd() {
    let err = decode_request(r#"{"id":1,"cmd":"self_destruct"}"#).unwrap_err();
    assert!(err.contains("self_destruct"), "{err}");
}

#[test]
fn load_refuses_more_than_max_queue() {
    let items: Vec<String> = (0..MAX_QUEUE + 1)
        .map(|i| format!(r#"{{"path":"/storage/roms/music/Some Artist/Some Album/{i:04} - Title.flac","title":"Title {i}"}}"#))
        .collect();
    let line = format!(
        r#"{{"id":1,"cmd":"load","kind":"music","items":[{}],"start":0}}"#,
        items.join(",")
    );
    // A whole scanned folder with real paths fits one line: the queue limit
    // is what refuses it, not the line limit.
    assert!(line.len() <= MAX_LINE, "{} > MAX_LINE", line.len());
    assert!(decode_request(&line).is_err());
    let ok = format!(
        r#"{{"id":1,"cmd":"load","kind":"music","items":[{}],"start":0}}"#,
        items[..MAX_QUEUE].join(",")
    );
    assert!(ok.len() <= MAX_LINE);
    assert!(decode_request(&ok).is_ok());
}

#[test]
fn snapshot_live_has_no_dur() {
    let snap = Snapshot {
        kind: Some(Kind::Stream),
        playing: true,
        index: 0,
        queue_len: 1,
        item: Some(item("http://example.invalid/live")),
        pos: 42.0,
        dur: None,
        volume: 100,
        shuffle: false,
        repeat: Repeat::Off,
        speed: 1.0,
        eq: "flat".into(),
        sleep_left: None,
        audio: None,
    };
    let line = encode(&Event::State(snap.clone()));
    assert!(line.contains(r#""dur":null"#), "{line}");
    match decode_event(&line).unwrap() {
        Event::State(s) => assert_eq!(s, snap),
        e => panic!("{e:?}"),
    }
}

#[test]
fn socket_path_uses_xdg_runtime_dir() {
    let dir = std::env::temp_dir().join(format!("archr-proto-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    assert_eq!(socket_path(), dir.join("archr-playerd.sock"));
    std::env::remove_var("XDG_RUNTIME_DIR");
    assert_eq!(
        socket_path(),
        std::path::PathBuf::from("/run/archr-playerd.sock")
    );
    let _ = std::fs::remove_dir(&dir);
}
