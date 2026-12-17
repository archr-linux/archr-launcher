use archr_player_proto::*;

fn item(path: &str) -> Item {
    Item {
        path: path.into(),
        title: Some("t".into()),
        artist: None,
        album: None,
        headers: Vec::new(),
        variants: Vec::new(),
    }
}

fn every_command() -> Vec<Command> {
    vec![
        Command::Load {
            kind: Kind::Music,
            items: vec![item("/a.flac"), item("/b.mp3")],
            start: 1,
            at: Some(12.5),
            lang: Some("pt_BR".into()),
            max_height: Some(480),
            live: false,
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
        Command::SetTrack {
            track: Track::Audio,
            track_id: Some(2),
        },
        Command::SetTrack {
            track: Track::Sub,
            track_id: None,
        },
        Command::AbLoop,
        Command::SubLift { permille: 250 },
        Command::Overlay {
            path: "/dev/shm/archr-player-osd".into(),
            x: 0,
            y: 345,
            w: 640,
            h: 134,
            stride: 2560,
        },
        Command::OverlayClear,
        Command::SetVariant { variant: Some(2) },
        Command::SetVariant { variant: None },
        Command::Pocket { level: Some(60) },
        Command::Pocket { level: None },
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
        video: None,
        tracks: Vec::new(),
        stopped: false,
        stream_title: None,
        reconnect: None,
        spotify: None,
        variants: Vec::new(),
        variant: None,
        variant_now: None,
        tuya: None,
        daemon: Some("0.17.24".into()),
    };
    let line = encode(&Event::State(snap.clone()));
    assert!(line.contains(r#""dur":null"#), "{line}");
    assert!(line.contains(r#""daemon":"0.17.24""#), "{line}");
    assert!(!line.contains("stopped"), "{line}");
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

#[test]
fn snapshot_from_older_daemon_decodes_without_tracks() {
    // A state line as Tasks 2-14's daemon wrote it: no video, no tracks.
    let line = r#"{"event":"state","kind":"video","playing":true,"index":0,"queue_len":1,"item":{"path":"/v.mkv"},"pos":3.0,"dur":60.0,"volume":100,"shuffle":false,"repeat":"off","speed":1.0,"eq":"flat","sleep_left":null,"audio":null}"#;
    match decode_event(line).unwrap() {
        Event::State(s) => {
            assert_eq!(s.video, None);
            assert!(s.tracks.is_empty());
            assert_eq!(s.dur, Some(60.0));
            assert_eq!(s.daemon, None, "an older daemon says no version");
        }
        e => panic!("{e:?}"),
    }
}

#[test]
fn snapshot_with_tracks_round_trips() {
    let snap = Snapshot {
        kind: Some(Kind::Video),
        item: Some(item("/v.mkv")),
        video: Some(VideoInfo {
            codec: "h264".into(),
            w: 1280,
            h: 720,
        }),
        tracks: vec![
            TrackInfo {
                track: Track::Audio,
                id: 1,
                title: None,
                lang: Some("por".into()),
                channels: Some(2),
                selected: true,
            },
            TrackInfo {
                track: Track::Sub,
                id: 1,
                title: Some("Forced".into()),
                lang: Some("eng".into()),
                channels: None,
                selected: false,
            },
        ],
        ..Snapshot::default()
    };
    let line = encode(&Event::State(snap.clone()));
    match decode_event(&line).unwrap() {
        Event::State(s) => assert_eq!(s, snap),
        e => panic!("{e:?}"),
    }
}

#[test]
fn audio_bit_depth_is_optional_on_the_wire() {
    let flac = AudioInfo {
        codec: "flac".into(),
        rate: 44_100,
        channels: 2,
        bitrate: Some(921_000),
        bits: Some(16),
        float: false,
    };
    let state = |audio: AudioInfo| {
        Event::State(Snapshot {
            audio: Some(audio),
            ..Snapshot::default()
        })
    };
    let line = encode(&state(flac.clone()));
    assert!(line.contains(r#""bits":16"#), "{line}");
    assert!(!line.contains("float"), "{line}");
    match decode_event(&line).unwrap() {
        Event::State(s) => assert_eq!(s.audio, Some(flac.clone())),
        e => panic!("{e:?}"),
    }
    // Unknown depth: the audio object an older daemon wrote.
    let line = encode(&state(AudioInfo {
        bits: None,
        ..flac.clone()
    }));
    assert!(
        line.contains(r#""audio":{"codec":"flac","rate":44100,"channels":2,"bitrate":921000}"#),
        "{line}"
    );
    // An older daemon's line decodes with no depth.
    let old = r#"{"event":"state","kind":"music","playing":true,"index":0,"queue_len":1,"item":{"path":"/a.mp3"},"pos":3.0,"dur":60.0,"volume":100,"shuffle":false,"repeat":"off","speed":1.0,"eq":"flat","sleep_left":null,"audio":{"codec":"mp3","rate":48000,"channels":2,"bitrate":320000}}"#;
    match decode_event(old).unwrap() {
        Event::State(s) => {
            let a = s.audio.unwrap();
            assert_eq!(a.bits, None);
            assert!(!a.float);
            assert_eq!(a.rate, 48_000);
        }
        e => panic!("{e:?}"),
    }
    // An older client (no bits, no float) reads a new audio object.
    #[derive(serde::Deserialize)]
    #[allow(dead_code)]
    struct OldAudio {
        codec: String,
        rate: u32,
        channels: u8,
        bitrate: Option<u32>,
    }
    let new = encode(&AudioInfo {
        bits: Some(32),
        float: true,
        ..flac
    });
    assert!(new.contains(r#""bits":32,"float":true"#), "{new}");
    let old: OldAudio = serde_json::from_str(new.trim_end()).unwrap();
    assert_eq!(old.rate, 44_100);
}

#[test]
fn mpv_sample_formats_give_bit_depth() {
    use archr_player_proto::sample_depth;
    assert_eq!(sample_depth("u8"), Some((8, false)));
    assert_eq!(sample_depth("s16"), Some((16, false)));
    assert_eq!(sample_depth("s16p"), Some((16, false)));
    assert_eq!(sample_depth("s24"), Some((24, false)));
    assert_eq!(sample_depth("s32"), Some((32, false)));
    assert_eq!(sample_depth("s32p"), Some((32, false)));
    assert_eq!(sample_depth("s64"), Some((64, false)));
    assert_eq!(sample_depth("float"), Some((32, true)));
    assert_eq!(sample_depth("floatp"), Some((32, true)));
    assert_eq!(sample_depth("double"), Some((64, true)));
    assert_eq!(sample_depth("spdif-ac3"), None);
    assert_eq!(sample_depth(""), None);
    assert_eq!(sample_depth("s17"), None);
}

#[test]
fn pocket_line_is_stable() {
    // "Apagar tela" arms the daemon with the level to set back; the line
    // older daemons refuse as an unknown command (the app ignores that).
    let req = Request {
        id: 7,
        cmd: Command::Pocket { level: Some(60) },
    };
    assert_eq!(encode(&req), "{\"id\":7,\"cmd\":\"pocket\",\"level\":60}\n");
    let off = decode_request("{\"id\":8,\"cmd\":\"pocket\",\"level\":null}").unwrap();
    assert_eq!(off.cmd, Command::Pocket { level: None });
}

#[test]
fn stopped_is_optional_on_the_wire() {
    let stopped = Event::State(Snapshot {
        item: Some(item("/a.flac")),
        stopped: true,
        ..Snapshot::default()
    });
    let line = encode(&stopped);
    assert!(line.contains(r#""stopped":true"#), "{line}");
    assert_eq!(decode_event(&line).unwrap(), stopped);
    // An older daemon's line: not known to be stopped.
    let old = r#"{"event":"state","kind":"music","playing":false,"index":0,"queue_len":1,"item":{"path":"/a.mp3"},"pos":3.0,"dur":60.0,"volume":100,"shuffle":false,"repeat":"off","speed":1.0,"eq":"flat","sleep_left":null,"audio":null}"#;
    match decode_event(old).unwrap() {
        Event::State(s) => assert!(!s.stopped),
        e => panic!("{e:?}"),
    }
}

#[test]
fn load_carries_the_app_language_optionally() {
    let load = Command::Load {
        kind: Kind::Video,
        items: vec![item("/v.mkv")],
        start: 0,
        at: None,
        lang: Some("pt_BR".into()),
        max_height: None,
        live: false,
    };
    let line = encode(&Request {
        id: 1,
        cmd: load.clone(),
    });
    assert!(line.contains(r#""lang":"pt_BR""#), "{line}");
    assert_eq!(decode_request(&line).unwrap().cmd, load);
    // An older app's Load: no language, the daemon keeps what it had.
    let old = r#"{"id":1,"cmd":"load","kind":"video","items":[{"path":"/v.mkv"}],"start":0}"#;
    match decode_request(old).unwrap().cmd {
        Command::Load { lang, .. } => assert_eq!(lang, None),
        c => panic!("{c:?}"),
    }
}

#[test]
fn radio_kind_is_radio_on_the_wire() {
    assert_eq!(encode(&Kind::Radio), "\"radio\"\n");
}

#[test]
fn snapshot_without_new_fields_decodes() {
    // The state line api.md documents for plan 2's daemon.
    let line = r#"{"reply":"state","id":24,"state":{"kind":"music","playing":true,"index":0,"queue_len":1,"item":{"path":"/storage/roms/music/a.flac"},"pos":12.5,"dur":215.0,"volume":100,"shuffle":false,"repeat":"off","speed":1.0,"eq":"flat","sleep_left":null,"audio":{"codec":"flac","rate":44100,"channels":2,"bitrate":null}}}"#;
    match decode_reply(line).unwrap() {
        Reply::State { state, .. } => {
            assert_eq!(state.stream_title, None);
            assert_eq!(state.reconnect, None);
            assert!(state.item.unwrap().headers.is_empty());
        }
        r => panic!("{r:?}"),
    }
    // A snapshot without them writes neither.
    let line = encode(&Event::State(Snapshot::default()));
    assert!(!line.contains("stream_title"), "{line}");
    assert!(!line.contains("reconnect"), "{line}");
}

#[test]
fn stream_fields_round_trip() {
    let snap = Event::State(Snapshot {
        kind: Some(Kind::Radio),
        stream_title: Some("Djavan - Flor de Lis".into()),
        reconnect: Some(Reconnect { attempt: 2, of: 3 }),
        ..Snapshot::default()
    });
    let line = encode(&snap);
    assert!(
        line.contains(r#""reconnect":{"attempt":2,"of":3}"#),
        "{line}"
    );
    assert_eq!(decode_event(&line).unwrap(), snap);
}

#[test]
fn headers_absent_when_empty() {
    let line = encode(&item("/a.flac"));
    assert!(!line.contains("headers"), "{line}");
    let mut it = item("https://radio.example/stream");
    it.headers.push(Header {
        name: "Referer".into(),
        value: "https://radio.example/".into(),
    });
    let line = encode(&it);
    assert!(
        line.contains(r#""headers":[{"name":"Referer","value":"https://radio.example/"}]"#),
        "{line}"
    );
    assert_eq!(serde_json::from_str::<Item>(line.trim()).unwrap(), it);
}

// Plan 4: Spotify through Soloist.

#[test]
fn spotify_kind_on_the_wire() {
    assert_eq!(encode(&Kind::Spotify), "\"spotify\"\n");
    let snap = Event::State(Snapshot {
        kind: Some(Kind::Spotify),
        spotify: Some(SpotifyInfo {
            state: SpotifyState::Renewing { pct: 40 },
            device: "ArcherOS (R36S)".into(),
            controller: None,
            cover: Some("https://i.scdn.co/image/cover".into()),
            album: Some("Album".into()),
            year: None,
            valid_until: Some(1_800_000_000),
            repeat_context: true,
            queue: Vec::new(),
            keep_in_games: false,
        }),
        ..Snapshot::default()
    });
    let line = encode(&snap);
    assert!(line.contains(r#""kind":"spotify""#), "{line}");
    assert!(
        line.contains(r#""state":{"renewing":{"pct":40}}"#),
        "{line}"
    );
    // Unknown optional fields are not written.
    assert!(
        !line.contains("controller") && !line.contains("year"),
        "{line}"
    );
    assert_eq!(decode_event(&line).unwrap(), snap);
    let failed = SpotifyState::Failed {
        error: SpotifyError::NoPremium,
    };
    assert_eq!(encode(&failed), "{\"failed\":{\"error\":\"no_premium\"}}\n");
    assert_eq!(encode(&SpotifyState::Waiting), "\"waiting\"\n");
}

#[test]
fn old_snapshot_decodes_without_spotify() {
    let line = r#"{"event":"state","kind":"music","playing":false,"index":0,"queue_len":1,"item":null,"pos":0.0,"dur":null,"volume":100,"shuffle":false,"repeat":"off","speed":1.0,"eq":"flat","sleep_left":null,"audio":null}"#;
    match decode_event(line).unwrap() {
        Event::State(s) => assert_eq!(s.spotify, None),
        e => panic!("{e:?}"),
    }
    let line = encode(&Event::State(Snapshot::default()));
    assert!(!line.contains("spotify"), "{line}");
}

#[test]
fn spotify_commands_on_the_wire() {
    let cmds = [
        (
            Command::SpotifyEnable { on: true },
            r#"{"id":1,"cmd":"spotify_enable","on":true}"#,
        ),
        (
            Command::SpotifyPlay {
                uri: "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M".into(),
                then: Vec::new(),
            },
            r#"{"id":1,"cmd":"spotify_play","uri":"spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"}"#,
        ),
        (
            Command::SpotifyPlay {
                uri: "spotify:track:2JRo0gjbX4GrCqBYdRohoo".into(),
                then: vec!["spotify:track:4aawyAB9vmqN3uQ7FjRGTy".into()],
            },
            r#"{"id":1,"cmd":"spotify_play","uri":"spotify:track:2JRo0gjbX4GrCqBYdRohoo","then":["spotify:track:4aawyAB9vmqN3uQ7FjRGTy"]}"#,
        ),
        (Command::SpotifyHere, r#"{"id":1,"cmd":"spotify_here"}"#),
        (
            Command::SpotifyRename {
                name: "ArcherOS (R36S)".into(),
            },
            r#"{"id":1,"cmd":"spotify_rename","name":"ArcherOS (R36S)"}"#,
        ),
        (Command::SpotifyRenew, r#"{"id":1,"cmd":"spotify_renew"}"#),
    ];
    for (cmd, wire) in cmds {
        let req = Request { id: 1, cmd };
        assert_eq!(encode(&req), format!("{wire}\n"));
        assert_eq!(decode_request(wire).unwrap(), req);
    }
}

#[test]
fn spotify_play_accepts_only_spotify_uris() {
    for ok in [
        "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M",
        "spotify:album:4aawyAB9vmqN3uQ7FjRGTy",
        "spotify:track:2JRo0gjbX4GrCqBYdRohoo",
    ] {
        let line = format!(r#"{{"id":1,"cmd":"spotify_play","uri":"{ok}"}}"#);
        assert!(decode_request(&line).is_ok(), "{ok}");
    }
    let long = format!("spotify:track:{}", "a".repeat(65));
    for bad in [
        "",
        "https://open.spotify.com/track/2JRo0gjbX4GrCqBYdRohoo",
        "spotify:artist:0OdUWJ0sBjDrqHygGUXeCF",
        "spotify:track:",
        "spotify:track:2JRo0gjb/../X",
        "spotify:track:2JRo0gjbX4GrCqBYdRohoo:extra",
        "/storage/roms/music/a.flac",
        &long,
    ] {
        let line = format!(r#"{{"id":1,"cmd":"spotify_play","uri":"{bad}"}}"#);
        assert!(decode_request(&line).is_err(), "{bad:?} accepted");
    }
}

#[test]
fn spotify_rename_checks_the_name() {
    let ok = format!(
        r#"{{"id":1,"cmd":"spotify_rename","name":"{}"}}"#,
        "é".repeat(64)
    );
    assert!(decode_request(&ok).is_ok());
    let long = "x".repeat(65);
    for bad in ["", "   ", "a\\nb", &long] {
        let line = format!(r#"{{"id":1,"cmd":"spotify_rename","name":"{bad}"}}"#);
        assert!(decode_request(&line).is_err(), "{bad:?} accepted");
    }
}

fn v(height: u32, bitrate: Option<u32>) -> Variant {
    Variant {
        height,
        bitrate,
        path: None,
    }
}

#[test]
fn choose_takes_the_tallest_within_the_cap() {
    // Highest first, as the daemon lists them (S09h).
    let all = [
        v(1080, Some(4_200_000)),
        v(720, Some(2_100_000)),
        v(480, Some(1_000_000)),
        v(360, None),
    ];
    assert_eq!(choose(&all, Some(480)), Some(2));
    assert_eq!(choose(&all, Some(720)), Some(1));
    assert_eq!(choose(&all, Some(768)), Some(1), "a 1024x768 screen");
    // No cap: the tallest.
    assert_eq!(choose(&all, None), Some(0));
    // Every variant taller than the cap: the lowest, never nothing.
    assert_eq!(choose(&all, Some(240)), Some(3));
    // Unordered and with the same height twice: the higher bitrate.
    let mixed = [
        v(480, Some(800_000)),
        v(1080, None),
        v(480, Some(1_200_000)),
    ];
    assert_eq!(choose(&mixed, Some(480)), Some(2));
    // A size mpv could not name (0): the cap read as a bitrate budget,
    // the usual H.264 ladder (480 lines: 2 Mb/s; 720: 4,5; 1080: 8).
    // DW at .14's on_preloaded, one opening in four:
    let dw = [
        v(0, Some(6_221_313)),
        v(0, Some(4_061_313)),
        v(540, Some(2_141_313)),
        v(0, Some(1_661_313)),
        v(0, Some(1_061_313)),
    ];
    assert_eq!(choose(&dw, Some(480)), Some(3), "1,7 Mb/s: DW's 360p");
    assert_eq!(choose(&dw, Some(720)), Some(1), "4,1 Mb/s: its 720p");
    assert_eq!(choose(&dw, Some(768)), Some(1));
    assert_eq!(choose(&dw, Some(1080)), Some(0));
    assert_eq!(choose(&dw, None), Some(0));
    assert_eq!(choose(&dw, Some(240)), Some(4), "nothing fits: the lowest");
    let unknown = [v(0, Some(5_000_000)), v(360, None)];
    assert_eq!(choose(&unknown, Some(1080)), Some(0));
    assert_eq!(choose(&unknown, Some(480)), Some(1));
    let none_known = [v(0, Some(500_000)), v(0, Some(900_000))];
    assert_eq!(
        choose(&none_known, Some(480)),
        Some(1),
        "the higher bitrate"
    );
    assert_eq!(choose(&[], Some(480)), None);
}

#[test]
fn quality_fields_are_optional_on_the_wire() {
    // Absent when there is nothing to choose: older apps and daemons see
    // the lines they knew.
    let line = encode(&Event::State(Snapshot::default()));
    for field in ["variants", "variant", "variant_now"] {
        assert!(!line.contains(&format!("\"{field}\"")), "{line}");
    }
    assert!(!encode(&item("/a.mkv")).contains("variants"));
    let load = Command::Load {
        kind: Kind::Stream,
        items: vec![item("https://tv.example/master.m3u8")],
        start: 0,
        at: None,
        lang: None,
        max_height: None,
        live: false,
    };
    assert!(!encode(&Request { id: 1, cmd: load }).contains("max_height"));
    // An older app's Load has no cap.
    let old = r#"{"id":1,"cmd":"load","kind":"stream","items":[{"path":"https://tv.example/a.m3u8"}],"start":0}"#;
    match decode_request(old).unwrap().cmd {
        Command::Load { max_height, .. } => assert_eq!(max_height, None),
        c => panic!("{c:?}"),
    }
    // With them, they round-trip.
    let snap = Event::State(Snapshot {
        kind: Some(Kind::Stream),
        variants: vec![v(1080, Some(4_200_000)), v(480, None)],
        variant: Some(1),
        variant_now: Some(1),
        ..Snapshot::default()
    });
    let line = encode(&snap);
    assert!(
        line.contains(r#""variants":[{"height":1080,"bitrate":4200000},{"height":480}]"#),
        "{line}"
    );
    assert_eq!(decode_event(&line).unwrap(), snap);
    let mut it = item("https://archive.example/a.mp4");
    it.variants = vec![Variant {
        height: 480,
        bitrate: None,
        path: Some("https://archive.example/a_480.mp4".into()),
    }];
    let line = encode(&it);
    assert!(
        line.contains(r#""variants":[{"height":480,"path":"https://archive.example/a_480.mp4"}]"#),
        "{line}"
    );
    assert_eq!(serde_json::from_str::<Item>(line.trim()).unwrap(), it);
}

// Plan 4, Task 7: Soloist's queue, "Continuar tocando nos jogos" and the
// game-start signal.

#[test]
fn spotify_queue_and_games_setting_on_the_wire() {
    let mut info = SpotifyInfo {
        state: SpotifyState::Active,
        device: "ArcherOS (R36S)".into(),
        controller: None,
        cover: None,
        album: None,
        year: None,
        valid_until: None,
        repeat_context: false,
        queue: Vec::new(),
        keep_in_games: false,
    };
    let line = encode(&info);
    assert!(
        !line.contains("queue") && !line.contains("keep_in_games"),
        "absent when empty or off: {line}"
    );
    info.queue = vec![Item {
        path: "spotify:track:T000000000000000000003".into(),
        title: Some("Track 3".into()),
        artist: Some("Artist 1".into()),
        album: Some("Album 1".into()),
        headers: Vec::new(),
        variants: Vec::new(),
    }];
    info.keep_in_games = true;
    let line = encode(&info);
    assert!(line.contains(r#""keep_in_games":true"#), "{line}");
    assert!(line.contains(r#""title":"Track 3""#), "{line}");
    assert_eq!(
        serde_json::from_str::<SpotifyInfo>(line.trim()).unwrap(),
        info
    );
    // A snapshot of Task 6's daemon still decodes.
    let old = r#"{"state":"waiting","device":"ArcherOS (R36S)"}"#;
    let info: SpotifyInfo = serde_json::from_str(old).unwrap();
    assert!(info.queue.is_empty() && !info.keep_in_games);
}

#[test]
fn game_and_keep_playing_commands_on_the_wire() {
    let cmds = [
        (Command::GameStarted, r#"{"id":1,"cmd":"game_started"}"#),
        (
            Command::SpotifyKeepInGames { on: true },
            r#"{"id":1,"cmd":"spotify_keep_in_games","on":true}"#,
        ),
    ];
    for (cmd, wire) in cmds {
        let req = Request { id: 1, cmd };
        assert_eq!(encode(&req), format!("{wire}\n"));
        assert_eq!(decode_request(wire).unwrap(), req);
    }
}

#[test]
fn spotify_play_then_takes_only_tracks() {
    use archr_player_proto::MAX_SPOTIFY_THEN;
    assert_eq!(MAX_SPOTIFY_THEN, 50);
    let t = "spotify:track:2JRo0gjbX4GrCqBYdRohoo";
    let line =
        |then: &str| format!(r#"{{"id":1,"cmd":"spotify_play","uri":"{t}","then":[{then}]}}"#);
    let ok: Vec<String> = (0..MAX_SPOTIFY_THEN).map(|_| format!("\"{t}\"")).collect();
    assert!(decode_request(&line(&ok.join(","))).is_ok());
    let over: Vec<String> = (0..=MAX_SPOTIFY_THEN).map(|_| format!("\"{t}\"")).collect();
    assert!(
        decode_request(&line(&over.join(","))).is_err(),
        "more than 50"
    );
    for bad in [
        "\"spotify:playlist:37i9dQZF1DXcBWIGoYBM5M\"",
        "\"spotify:album:4aawyAB9vmqN3uQ7FjRGTy\"",
        "\"/storage/roms/music/a.flac\"",
        "\"spotify:track:x/../y\"",
    ] {
        assert!(decode_request(&line(bad)).is_err(), "{bad}");
    }
}

#[test]
fn tuya_on_the_wire() {
    use archr_player_proto::{TuyaCategory, TuyaFail, TuyaInfo, TuyaRow, TuyaSet, TuyaState};
    let cmds = [
        (
            Command::TuyaLinkStart {
                user_code: "ab12cd".into(),
            },
            r#"{"id":1,"cmd":"tuya_link_start","user_code":"ab12cd"}"#,
        ),
        (
            Command::TuyaLinkCancel,
            r#"{"id":1,"cmd":"tuya_link_cancel"}"#,
        ),
        (
            Command::TuyaList { refresh: true },
            r#"{"id":1,"cmd":"tuya_list","refresh":true}"#,
        ),
        (
            Command::TuyaSet {
                device: "bf01aa02".into(),
                set: TuyaSet::Power { on: true },
            },
            r#"{"id":1,"cmd":"tuya_set","device":"bf01aa02","set":{"power":{"on":true}}}"#,
        ),
        (Command::TuyaForget, r#"{"id":1,"cmd":"tuya_forget"}"#),
    ];
    for (cmd, wire) in cmds {
        let req = Request { id: 1, cmd };
        assert_eq!(encode(&req), format!("{wire}\n"));
        assert_eq!(decode_request(wire).unwrap(), req);
    }
    for set in [
        TuyaSet::Bright { value: 600 },
        TuyaSet::ColorTemp { value: 300 },
        TuyaSet::AcTemp { value: 24 },
        TuyaSet::Timer { secs: 1800 },
    ] {
        let s = serde_json::to_string(&set).unwrap();
        assert_eq!(serde_json::from_str::<TuyaSet>(&s).unwrap(), set, "{s}");
    }
    let info = TuyaInfo {
        state: TuyaState::Linking {
            qr: "tuyaSmart--qrLogin?token=abc".into(),
        },
        user_code: "ab12cd".into(),
        rows: vec![TuyaRow {
            id: "bf01aa02".into(),
            name: "Sala".into(),
            room: "Casa".into(),
            category: TuyaCategory::Light,
            online: true,
            on: Some(true),
            bright: Some(800),
            state: "80%".into(),
            ..Default::default()
        }],
    };
    let snap = Snapshot {
        tuya: Some(info.clone()),
        ..Snapshot::default()
    };
    let line = encode(&snap);
    assert!(
        line.contains(r#""tuya":{"state":{"linking":{"qr":"#),
        "{line}"
    );
    assert!(
        !line.contains("color_temp"),
        "empty options are skipped: {line}"
    );
    assert_eq!(
        decode_reply(&format!(
            r#"{{"reply":"state","id":1,"state":{}}}"#,
            line.trim()
        ))
        .map(|r| match r {
            Reply::State { state, .. } => state.tuya,
            _ => None,
        }),
        Ok(Some(info))
    );
    for st in [
        TuyaState::NotLinked,
        TuyaState::Loading,
        TuyaState::Ready,
        TuyaState::Failed {
            error: TuyaFail::Region,
        },
    ] {
        let s = serde_json::to_string(&st).unwrap();
        assert_eq!(serde_json::from_str::<TuyaState>(&s).unwrap(), st, "{s}");
    }
}

#[test]
fn old_snapshot_decodes_without_tuya() {
    let old = r#"{"kind":null,"playing":false,"index":0,"queue_len":0,"item":null,"pos":0.0,"dur":null,"volume":100,"shuffle":false,"repeat":"off","speed":1.0,"eq":"flat","sleep_left":null,"audio":null}"#;
    let snap: Snapshot = serde_json::from_str(old).unwrap();
    assert!(snap.tuya.is_none());
    assert!(!encode(&snap).contains("tuya"));
}
