//! Soloist's WebSocket messages into the daemon's snapshot, and the daemon's
//! commands into Soloist's (plan 4, Task 2).
//!
//! Fixtures in `tests/fixtures/soloist/`, by prefix:
//! - `rec-`: recorded from Soloist 2.0.0.15 on the R36S (.14), the device
//!   name replaced by a neutral one;
//! - `doc-`: the shapes of Spotify's WebSocket API reference
//!   (developer.spotify.com/documentation/soloist/reference/websocket-api),
//!   with neutral names, until the same messages are recorded on a console
//!   paired from a phone;
//! - `syn-`: written here (Soloist's account errors carry only a message;
//!   their texts are not known yet).

use archr_player_proto::{Command, Kind, Repeat, Snapshot, SpotifyError, SpotifyState};
use archr_playerd::spotify::ws::{to_soloist, Bridge, Change, Out};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/soloist")
}

fn fx(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The fixture's `timestamp_ms`.
const T: u64 = 1_747_654_321_000;

fn playing() -> Bridge {
    let mut b = Bridge::new();
    b.on_message(&fx("doc-auth_state.json"));
    b.on_message(&fx("doc-playback_state.json"));
    b
}

fn sent(cmd: Command, snap: &Snapshot) -> Vec<Value> {
    to_soloist(&cmd, snap)
        .into_iter()
        .map(|Out::Cmd(v)| v)
        .collect()
}

fn command(name: &str) -> Value {
    json!({"type": "command", "command": name})
}

#[test]
fn playback_state_fills_snapshot() {
    let mut b = Bridge::new();
    assert!(b
        .on_message(&fx("doc-auth_state.json"))
        .contains(&Change::State));
    let changes = b.on_message(&fx("doc-playback_state.json"));
    assert!(changes.contains(&Change::State), "{changes:?}");
    assert!(changes.contains(&Change::Track), "{changes:?}");
    let s = b.snapshot(T);
    assert_eq!(s.kind, Some(Kind::Spotify));
    assert!(s.playing);
    assert!(!s.stopped);
    let item = s.item.expect("item");
    assert_eq!(item.path, "spotify:track:2JRo0gjbX4GrCqBYdRohoo");
    assert_eq!(item.title.as_deref(), Some("My Song"));
    assert_eq!(item.artist.as_deref(), Some("Artist Name, Second Artist"));
    assert_eq!(item.album.as_deref(), Some("Album Name"));
    assert_eq!(s.dur, Some(210.0));
    assert_eq!(s.pos, 45.0);
    assert_eq!(s.volume, 65);
    assert!(s.shuffle);
    assert_eq!(s.repeat, Repeat::All);
    let sp = s.spotify.expect("spotify");
    assert_eq!(sp.state, SpotifyState::Active);
    assert_eq!(sp.device, "Arch R (R36S)");
    assert_eq!(
        sp.cover.as_deref(),
        Some("https://i.scdn.co/image/cover-large")
    );
    assert_eq!(sp.album.as_deref(), Some("Album Name"));
    assert!(sp.repeat_context);
}

#[test]
fn logged_out_is_waiting() {
    let mut b = Bridge::new();
    b.on_message(&fx("rec-auth_state-logged-out.json"));
    let s = b.snapshot(T);
    assert_eq!(s.kind, Some(Kind::Spotify));
    assert!(!s.playing);
    assert_eq!(s.item, None);
    let sp = s.spotify.expect("spotify");
    assert_eq!(sp.state, SpotifyState::Waiting);
    assert_eq!(sp.device, "Arch R (R36S)");
}

#[test]
fn position_interpolates_with_speed() {
    let mut b = playing();
    let sync = json!({"type": "position_sync",
        "position": {"position_ms": 10_000, "timestamp_ms": T, "speed": 1.0}});
    assert_eq!(b.on_message(&sync.to_string()), vec![Change::Position]);
    assert_eq!(b.snapshot(T + 2_500).pos, 12.5);
    // Never before the sync's own time, never past the track's end.
    assert_eq!(b.snapshot(T - 5_000).pos, 10.0);
    assert_eq!(b.snapshot(T + 900_000).pos, 210.0);
    // Paused: speed 0, the position stays.
    let paused = json!({"type": "position_sync",
        "position": {"position_ms": 20_000, "timestamp_ms": T, "speed": 0.0}});
    b.on_message(&paused.to_string());
    assert_eq!(b.snapshot(T + 60_000).pos, 20.0);
}

#[test]
fn track_changed_updates_item() {
    let mut b = playing();
    assert_eq!(
        b.on_message(&fx("doc-track_changed.json")),
        vec![Change::Track]
    );
    let s = b.snapshot(T);
    let item = s.item.expect("item");
    assert_eq!(item.title.as_deref(), Some("Next Song"));
    assert_eq!(item.artist.as_deref(), Some("Other Artist"));
    assert_eq!(item.album.as_deref(), Some("Other Album"));
    assert_eq!(s.dur, Some(184.5));
    let sp = s.spotify.expect("spotify");
    assert_eq!(
        sp.cover.as_deref(),
        Some("https://i.scdn.co/image/next-large")
    );
}

#[test]
fn granular_updates_change_the_snapshot() {
    let mut b = playing();
    assert_eq!(
        b.on_message(&fx("doc-playback_changed.json")),
        vec![Change::State]
    );
    assert!(!b.snapshot(T).playing);
    assert_eq!(
        b.on_message(&fx("doc-volume_changed.json")),
        vec![Change::State]
    );
    assert_eq!(b.snapshot(T).volume, 42);
    assert_eq!(
        b.on_message(&fx("doc-options_changed.json")),
        vec![Change::State]
    );
    let s = b.snapshot(T);
    assert!(!s.shuffle);
    assert_eq!(s.repeat, Repeat::One);
    assert!(!s.spotify.unwrap().repeat_context);
}

#[test]
fn other_controller_is_elsewhere() {
    let mut b = playing();
    let changes = b.on_message(&fx("doc-device_changed.json"));
    assert!(
        changes
            .iter()
            .any(|c| matches!(c, Change::ControllerElsewhere(_))),
        "{changes:?}"
    );
    let s = b.snapshot(T);
    assert!(!s.playing, "a device that is not active does not play");
    let sp = s.spotify.unwrap();
    assert_eq!(sp.state, SpotifyState::Elsewhere);
    // Soloist 2.0 does not name the device that took over.
    assert_eq!(sp.controller, None);
    // Taken back ("Tocar aqui"): active again.
    let back = json!({"type": "device_changed", "is_active": true, "device_name": "Arch R (R36S)"});
    assert_eq!(b.on_message(&back.to_string()), vec![Change::State]);
    assert_eq!(b.snapshot(T).spotify.unwrap().state, SpotifyState::Active);
}

#[test]
fn logged_in_but_never_active_waits() {
    let mut b = Bridge::new();
    let idle = json!({"type": "auth_state", "logged_in": true, "is_active": false,
        "device_name": "Arch R (R36S)"});
    b.on_message(&idle.to_string());
    assert_eq!(b.snapshot(T).spotify.unwrap().state, SpotifyState::Waiting);
}

#[test]
fn auth_errors_map() {
    for (name, error) in [
        ("syn-error-no-premium.json", SpotifyError::NoPremium),
        ("syn-error-bad-key.json", SpotifyError::BadKey),
        ("syn-error-access-denied.json", SpotifyError::AccessDenied),
    ] {
        let mut b = Bridge::new();
        b.on_message(&fx("rec-auth_state-logged-out.json"));
        assert_eq!(
            b.on_message(&fx(name)),
            vec![Change::Error(error)],
            "{name}"
        );
        assert_eq!(
            b.snapshot(T).spotify.unwrap().state,
            SpotifyState::Failed { error },
            "{name}"
        );
    }
    // Soloist's answers to a bad command are not account errors.
    for name in [
        "rec-error-requires-auth.json",
        "rec-error-invalid-json.json",
    ] {
        let mut b = Bridge::new();
        b.on_message(&fx("rec-auth_state-logged-out.json"));
        assert_eq!(b.on_message(&fx(name)), vec![], "{name}");
        assert_eq!(b.snapshot(T).spotify.unwrap().state, SpotifyState::Waiting);
    }
    // A login clears the failure.
    let mut b = Bridge::new();
    b.on_message(&fx("syn-error-bad-key.json"));
    b.on_message(&fx("doc-auth_state.json"));
    assert_eq!(b.snapshot(T).spotify.unwrap().state, SpotifyState::Active);
}

#[test]
fn commands_translate() {
    // Playing, 10 s into a 210 s track.
    let mut snap = playing().snapshot(T);
    snap.pos = 10.0;
    assert_eq!(sent(Command::Toggle, &snap), vec![command("pause")]);
    snap.playing = false;
    assert_eq!(sent(Command::Toggle, &snap), vec![command("play")]);
    assert_eq!(sent(Command::Play, &snap), vec![command("play")]);
    assert_eq!(sent(Command::Pause, &snap), vec![command("pause")]);
    assert_eq!(sent(Command::Next, &snap), vec![command("skip_next")]);
    assert_eq!(sent(Command::Prev, &snap), vec![command("skip_prev")]);
    assert_eq!(
        sent(
            Command::Seek {
                secs: 30.0,
                relative: true
            },
            &snap
        ),
        vec![json!({"type": "command", "command": "seek", "position_ms": 40_000})]
    );
    assert_eq!(
        sent(
            Command::Seek {
                secs: -30.0,
                relative: true
            },
            &snap
        ),
        vec![json!({"type": "command", "command": "seek", "position_ms": 0})]
    );
    assert_eq!(
        sent(
            Command::Seek {
                secs: 999.0,
                relative: false
            },
            &snap
        ),
        vec![json!({"type": "command", "command": "seek", "position_ms": 210_000})]
    );
    assert_eq!(
        sent(Command::SetVolume { percent: 70 }, &snap),
        vec![json!({"type": "command", "command": "set_volume", "volume": 70})]
    );
    assert_eq!(
        sent(Command::SetVolume { percent: 250 }, &snap),
        vec![json!({"type": "command", "command": "set_volume", "volume": 100})]
    );
    assert_eq!(
        sent(Command::SetShuffle { on: true }, &snap),
        vec![json!({"type": "command", "command": "set_shuffle", "enabled": true})]
    );
    // Soloist's repeat modes: one of the two flags at most, the one turned
    // off first (its reference's order).
    let rep = |context: bool, track: bool| {
        let off = |c: &str| json!({"type": "command", "command": c, "enabled": false});
        let on = |c: &str| json!({"type": "command", "command": c, "enabled": true});
        match (context, track) {
            (true, _) => vec![off("set_repeat_track"), on("set_repeat_context")],
            (_, true) => vec![off("set_repeat_context"), on("set_repeat_track")],
            _ => vec![off("set_repeat_track"), off("set_repeat_context")],
        }
    };
    assert_eq!(
        sent(Command::SetRepeat { mode: Repeat::All }, &snap),
        rep(true, false)
    );
    assert_eq!(
        sent(Command::SetRepeat { mode: Repeat::One }, &snap),
        rep(false, true)
    );
    assert_eq!(
        sent(Command::SetRepeat { mode: Repeat::Off }, &snap),
        rep(false, false)
    );
    assert_eq!(
        sent(
            Command::SpotifyPlay {
                uri: "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M".into()
            },
            &snap
        ),
        vec![json!({"type": "command", "command": "play",
            "uri": "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"})]
    );
    assert_eq!(sent(Command::SpotifyHere, &snap), vec![command("activate")]);
    // The supervisor's own and mpv's commands send Soloist nothing.
    for cmd in [
        Command::SpotifyEnable { on: true },
        Command::SpotifyRenew,
        Command::SpotifyRename { name: "X".into() },
        Command::Stop,
        Command::SetSpeed { speed: 1.5 },
        Command::GetState,
    ] {
        assert_eq!(sent(cmd.clone(), &snap), Vec::<Value>::new(), "{cmd:?}");
    }
}

#[test]
fn unknown_message_ignored() {
    let mut b = playing();
    let before = b.snapshot(T);
    for text in [
        r#"{"type":"something_new","x":1}"#,
        "not json",
        "[]",
        r#"{"type":"playback_state","status":42}"#,
        &fx("doc-command_result.json"),
        &fx("doc-context_changed.json"),
        &fx("doc-queue_changed.json"),
    ] {
        assert_eq!(b.on_message(text), vec![], "{text}");
    }
    assert_eq!(b.snapshot(T), before);
}

/// Fixtures go into the repository: nothing in them may be a key, a token,
/// a device id, an e-mail, an address or a real device's name.
#[test]
fn fixtures_hold_no_secrets() {
    let mut seen = 0;
    for entry in std::fs::read_dir(dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            ["rec-", "doc-", "syn-"].iter().any(|p| name.starts_with(p)),
            "{name}: prefix rec-, doc- or syn-"
        );
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        if let Some(problem) = secret_in(&text) {
            panic!("{name}: {problem}");
        }
        check_names(&name, &v);
        seen += 1;
    }
    assert!(seen >= 10, "{seen} fixtures");
    // The check itself catches what it is for.
    for bad in [
        "a@b.example",
        "IP 10.20.30.40 here",
        "0f0f0f0f-1111-4222-8333-444455556666",
        "BQDxyzxyzxyzxyzxyzxyzxyzxyzxyz",
        "Authorization",
        "api_key",
    ] {
        assert!(secret_in(bad).is_some(), "{bad} passed");
    }
    assert_eq!(
        secret_in(r#"{"uri":"spotify:track:2JRo0gjbX4GrCqBYdRohoo","t":1747654321000}"#),
        None
    );
}

fn secret_in(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    for word in [
        "authorization",
        "bearer",
        "api_key",
        "apikey",
        "token\"",
        "password",
        "secret",
        "credential",
        "device_id",
        "username",
    ] {
        if lower.contains(word) {
            return Some(format!("contains {word:?}"));
        }
    }
    if text.contains('@') {
        return Some("an e-mail address ('@')".into());
    }
    // Runs of letters, digits, '-' and '_' (ids, keys, tokens).
    for run in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
        if run.len() >= 24 {
            return Some(format!("a long run {run:?} (key, token or id)"));
        }
        let groups: Vec<&str> = run.split('-').collect();
        if groups.len() == 5
            && groups
                .iter()
                .all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Some(format!("a UUID {run:?}"));
        }
    }
    // Dotted quads (IPv4).
    for (i, _) in text.match_indices('.') {
        let start = text[..i]
            .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
            .map_or(0, |p| p + 1);
        let end = text[i..]
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .map_or(text.len(), |p| i + p);
        let quad = &text[start..end];
        let parts: Vec<&str> = quad.split('.').collect();
        if parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3) {
            return Some(format!("an IPv4 address {quad:?}"));
        }
    }
    None
}

/// Every device name is a neutral "Arch R ..." one.
fn check_names(file: &str, v: &Value) {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(d)) = m.get("device_name") {
                assert!(d.starts_with("Arch R"), "{file}: device_name {d:?}");
            }
            m.values().for_each(|v| check_names(file, v));
        }
        Value::Array(a) => a.iter().for_each(|v| check_names(file, v)),
        _ => {}
    }
}
