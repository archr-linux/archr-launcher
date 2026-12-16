//! Soloist's WebSocket messages into the daemon's snapshot, and the daemon's
//! commands into Soloist's (plan 4, Task 2).
//!
//! Fixtures in `tests/fixtures/soloist/`, by prefix:
//! - `rec-`: recorded from Soloist 2.0.0.15 on the R36S (.14), logged out
//!   and then paired from a phone (2026-12-11), scrubbed: the device name
//!   replaced by a neutral one, names of tracks, albums, artists and
//!   playlists by "Track 1" and the like, cover URLs by
//!   `https://i.scdn.co/image/cover-<size>`, catalogue ids by placeholders
//!   of the same shape (`T000…013`: T track, A album, R artist, P playlist)
//!   and queue uids by counters;
//! - `syn-`: written here (Soloist's account errors carry only a message;
//!   their texts are not known yet: no free account, mangled key or Family
//!   member was recorded).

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

/// `timestamp_ms` of rec-playback_state.json.
const T: u64 = 1_796_997_460_994;

/// Paired and active, paused 5.461 s into a 187.906 s track (the recorded
/// state when the drive began).
fn paired() -> Bridge {
    let mut b = Bridge::new();
    b.on_message(&fx("rec-auth_state.json"));
    b.on_message(&fx("rec-playback_state.json"));
    b
}

/// A recorded fixture with one field changed (`path` is a JSON pointer).
fn fx_with(name: &str, path: &str, value: Value) -> String {
    let mut v: Value = serde_json::from_str(&fx(name)).unwrap();
    *v.pointer_mut(path)
        .unwrap_or_else(|| panic!("{name}: no {path}")) = value;
    v.to_string()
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
        .on_message(&fx("rec-auth_state.json"))
        .contains(&Change::State));
    let changes = b.on_message(&fx("rec-playback_state.json"));
    assert!(changes.contains(&Change::State), "{changes:?}");
    assert!(changes.contains(&Change::Track), "{changes:?}");
    let s = b.snapshot(T);
    assert_eq!(s.kind, Some(Kind::Spotify));
    assert!(!s.playing, "recorded paused");
    assert!(!s.stopped);
    assert_eq!(s.queue_len, 1);
    let item = s.item.expect("item");
    assert_eq!(item.path, "spotify:track:T000000000000000000002");
    assert_eq!(item.title.as_deref(), Some("Track 1"));
    assert_eq!(item.artist.as_deref(), Some("Artist 1, Artist 2, Artist 3"));
    assert_eq!(item.album.as_deref(), Some("Album 1"));
    assert_eq!(s.dur, Some(187.906));
    // Paused: Soloist's speed is the integer 0, the position stays.
    assert_eq!(s.pos, 5.461);
    assert_eq!(b.snapshot(T + 60_000).pos, 5.461);
    // Soloist's volume is 0-100, like ours.
    assert_eq!(s.volume, 30);
    assert!(!s.shuffle);
    assert_eq!(s.repeat, Repeat::Off);
    assert_eq!(s.speed, 1.0, "playback_speed is the integer 1");
    let sp = s.spotify.expect("spotify");
    assert_eq!(sp.state, SpotifyState::Active);
    assert_eq!(sp.device, "ArcherOS (R36S)");
    assert_eq!(
        sp.cover.as_deref(),
        Some("https://i.scdn.co/image/cover-large")
    );
    assert_eq!(sp.album.as_deref(), Some("Album 1"));
    assert!(!sp.repeat_context);
}

/// Logged in with nothing played yet, Soloist sends `idle` with an item
/// and a context whose fields are all empty strings.
#[test]
fn idle_playback_state_has_no_item() {
    let mut b = Bridge::new();
    b.on_message(&fx("rec-auth_state-logged-in-inactive.json"));
    b.on_message(&fx("rec-playback_state-idle.json"));
    let s = b.snapshot(T);
    assert_eq!(s.item, None);
    assert_eq!(s.queue_len, 0);
    assert_eq!(s.dur, None);
    assert!(s.stopped);
    assert!(!s.playing);
    let sp = s.spotify.unwrap();
    assert_eq!(sp.state, SpotifyState::Waiting);
    assert_eq!(sp.cover, None);
    assert_eq!(sp.album, None);
}

/// Another device playing on the account while this console is paired
/// but not active: Soloist describes that playback (`is_active` false,
/// status `playing`); the console does not play it.
#[test]
fn playback_elsewhere_is_described_not_played() {
    let mut b = paired();
    let changes = b.on_message(&fx("rec-playback_state-elsewhere.json"));
    assert!(
        changes.contains(&Change::ControllerElsewhere(String::new())),
        "{changes:?}"
    );
    let s = b.snapshot(T);
    assert!(!s.playing);
    assert_eq!(s.item.unwrap().title.as_deref(), Some("Track 21"));
    assert_eq!(s.volume, 100);
    assert_eq!(s.spotify.unwrap().state, SpotifyState::Elsewhere);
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
    assert_eq!(sp.device, "ArcherOS (R36S)");
}

#[test]
fn position_interpolates_with_speed() {
    let mut b = paired();
    // Recorded: paused, speed the integer 0.
    let at = 1_796_997_462_431;
    assert_eq!(
        b.on_message(&fx("rec-position_sync.json")),
        vec![Change::Position]
    );
    assert_eq!(b.snapshot(at + 60_000).pos, 5.461);
    // Playing: speed the integer 1, positions and times in ms.
    let mut sync: Value = serde_json::from_str(&fx("rec-position_sync.json")).unwrap();
    sync["position"]["speed"] = json!(1);
    sync["position"]["position_ms"] = json!(10_000);
    assert_eq!(b.on_message(&sync.to_string()), vec![Change::Position]);
    assert_eq!(b.snapshot(at + 2_500).pos, 12.5);
    // Never before the sync's own time, never past the track's end.
    assert_eq!(b.snapshot(at - 5_000).pos, 10.0);
    assert_eq!(b.snapshot(at + 900_000).pos, 187.906);
}

#[test]
fn track_changed_updates_item() {
    let mut b = paired();
    assert_eq!(
        b.on_message(&fx("rec-track_changed.json")),
        vec![Change::Track]
    );
    let s = b.snapshot(T);
    let item = s.item.expect("item");
    assert_eq!(item.title.as_deref(), Some("Track 2"));
    assert_eq!(
        item.artist.as_deref(),
        Some("Artist 4, Artist 2, Artist 5, Artist 6, Artist 7")
    );
    assert_eq!(item.album.as_deref(), Some("Album 2"));
    assert_eq!(s.dur, Some(224.877));
    let sp = s.spotify.expect("spotify");
    assert_eq!(sp.album.as_deref(), Some("Album 2"));
    assert_eq!(
        sp.cover.as_deref(),
        Some("https://i.scdn.co/image/cover-large")
    );
}

#[test]
fn granular_updates_change_the_snapshot() {
    let mut b = paired();
    // Recorded "buffering" (before play resumes) counts as playing.
    assert_eq!(
        b.on_message(&fx("rec-playback_changed.json")),
        vec![Change::State]
    );
    assert!(b.snapshot(T).playing);
    let paused = fx_with("rec-playback_changed.json", "/status", json!("paused"));
    assert_eq!(b.on_message(&paused), vec![Change::State]);
    assert!(!b.snapshot(T).playing);
    assert_eq!(
        b.on_message(&fx("rec-volume_changed.json")),
        vec![Change::State]
    );
    assert_eq!(b.snapshot(T).volume, 35);
    assert_eq!(
        b.on_message(&fx("rec-options_changed.json")),
        vec![Change::State]
    );
    let s = b.snapshot(T);
    assert!(s.shuffle);
    assert_eq!(s.repeat, Repeat::Off);
    assert_eq!(s.speed, 1.0);
    // The repeat values recorded after set_repeat_*: "context", "track".
    for (value, mode, context) in [
        ("context", Repeat::All, true),
        ("track", Repeat::One, false),
        ("off", Repeat::Off, false),
    ] {
        let o = fx_with("rec-options_changed.json", "/options/repeat", json!(value));
        assert_eq!(b.on_message(&o), vec![Change::State]);
        let s = b.snapshot(T);
        assert_eq!(s.repeat, mode, "{value}");
        assert_eq!(s.spotify.unwrap().repeat_context, context, "{value}");
    }
}

#[test]
fn other_controller_is_elsewhere() {
    let mut b = paired();
    let changes = b.on_message(&fx("rec-device_changed.json"));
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
    assert_eq!(
        b.on_message(&fx("rec-device_changed-active.json")),
        vec![Change::State]
    );
    assert_eq!(b.snapshot(T).spotify.unwrap().state, SpotifyState::Active);
}

/// The recorded order of Soloist's messages, from the pairing to the
/// phone taking playback back: the console waits, plays, and ends
/// `elsewhere`. The pairing part is the 2026-12-11 first run (logged out,
/// then a phone logs in and picks the console, which goes active, inactive
/// 0.3 s later while the phone's app settles, and active again); the rest
/// is the second run (every command once, then the phone takes over: a
/// lone `device_changed`, no `playback_state` after it).
#[test]
fn recorded_sequence_pairs_and_hands_back() {
    fn state(b: &Bridge) -> SpotifyState {
        b.snapshot(T).spotify.unwrap().state
    }
    let elsewhere = Change::ControllerElsewhere(String::new());
    let mut b = Bridge::new();
    for name in [
        "rec-auth_state-logged-out.json",
        "rec-auth_state-logged-in-inactive.json",
        "rec-playback_changed-idle.json",
        "rec-context_changed.json",
        "rec-options_changed.json",
        "rec-queue_changed-empty.json",
        "rec-playback_state-idle.json",
        "rec-position_sync.json",
    ] {
        let changes = b.on_message(&fx(name));
        assert!(!changes.contains(&elsewhere), "{name}: {changes:?}");
        assert_eq!(state(&b), SpotifyState::Waiting, "{name}");
        assert!(!b.snapshot(T).playing, "{name}");
    }
    assert_eq!(b.snapshot(T).item, None);
    // The phone picks the console.
    assert_eq!(
        b.on_message(&fx("rec-device_changed-active.json")),
        vec![Change::State]
    );
    assert_eq!(state(&b), SpotifyState::Active);
    // The first run's flicker: inactive for a moment, the phone's own
    // playback described, then active again.
    assert!(b
        .on_message(&fx("rec-device_changed.json"))
        .contains(&elsewhere));
    assert_eq!(state(&b), SpotifyState::Elsewhere);
    b.on_message(&fx("rec-playback_state-elsewhere.json"));
    assert!(!b.snapshot(T).playing);
    b.on_message(&fx("rec-device_changed-active.json"));
    assert_eq!(state(&b), SpotifyState::Active);
    // Second run: the drive.
    for name in [
        "rec-auth_state.json",
        "rec-playback_state.json",
        "rec-playback_changed.json",
        "rec-volume_changed.json",
        "rec-command_result.json",
        "rec-track_changed.json",
        "rec-queue_changed.json",
        "rec-position_sync.json",
        "rec-options_changed.json",
    ] {
        let changes = b.on_message(&fx(name));
        assert!(!changes.contains(&elsewhere), "{name}: {changes:?}");
        assert_eq!(state(&b), SpotifyState::Active, "{name}");
    }
    let s = b.snapshot(T);
    assert!(s.playing);
    assert_eq!(s.item.unwrap().title.as_deref(), Some("Track 2"));
    assert_eq!(s.volume, 35);
    assert!(s.shuffle);
    // The phone takes playback back.
    let changes = b.on_message(&fx("rec-device_changed.json"));
    assert_eq!(changes, vec![elsewhere.clone(), Change::State]);
    let s = b.snapshot(T);
    assert!(!s.playing);
    let sp = s.spotify.unwrap();
    assert_eq!(sp.state, SpotifyState::Elsewhere);
    assert_eq!(sp.controller, None);
    // get_auth_state a minute later: still logged in, still elsewhere.
    assert_eq!(
        b.on_message(&fx("rec-auth_state-logged-in-inactive.json")),
        vec![Change::State]
    );
    assert_eq!(state(&b), SpotifyState::Elsewhere);
}

#[test]
fn logged_in_but_never_active_waits() {
    let mut b = Bridge::new();
    b.on_message(&fx("rec-auth_state-logged-in-inactive.json"));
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
    b.on_message(&fx("rec-auth_state.json"));
    assert_eq!(b.snapshot(T).spotify.unwrap().state, SpotifyState::Active);
}

#[test]
fn commands_translate() {
    // Playing, 10 s into a 187.906 s track.
    let mut snap = paired().snapshot(T);
    snap.playing = true;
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
        vec![json!({"type": "command", "command": "seek", "position_ms": 187_906})]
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
                uri: "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M".into(),
                then: Vec::new(),
            },
            &snap
        ),
        vec![json!({"type": "command", "command": "play",
            "uri": "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"})]
    );
    // A track and the ones after it (S33b's A): play, then add to the queue.
    assert_eq!(
        sent(
            Command::SpotifyPlay {
                uri: "spotify:track:T000000000000000000001".into(),
                then: vec![
                    "spotify:track:T000000000000000000002".into(),
                    "spotify:track:T000000000000000000003".into(),
                ],
            },
            &snap
        ),
        vec![
            json!({"type": "command", "command": "play",
                "uri": "spotify:track:T000000000000000000001"}),
            json!({"type": "command", "command": "add_to_queue",
                "uri": "spotify:track:T000000000000000000002"}),
            json!({"type": "command", "command": "add_to_queue",
                "uri": "spotify:track:T000000000000000000003"}),
        ]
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
    let mut b = paired();
    let before = b.snapshot(T);
    for text in [
        r#"{"type":"something_new","x":1}"#,
        "not json",
        "[]",
        r#"{"type":"playback_state","status":42}"#,
        // Soloist's answer to every command: only its name, never an
        // outcome (a refused command comes back as an `error`).
        &fx("rec-command_result.json"),
        &fx("rec-context_changed.json"),
        // queue_changed is read since Task 7 (queue_changed_lists_upcoming).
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
        if let Some(id) = real_id_in(&text) {
            panic!("{name}: catalogue id {id:?} is not a placeholder");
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
    assert!(real_id_in(r#"{"uri":"spotify:track:2JRo0gjbX4GrCqBYdRohoo"}"#).is_some());
    assert!(real_id_in(r#"{"uri":"spotify:album:A00000000000000000000x"}"#).is_some());
    assert_eq!(
        real_id_in(
            r#"{"uri":"spotify:track:T000000000000000000013","c":"spotify:playlist:P000000000000000000001"}"#
        ),
        None
    );
}

/// Catalogue ids say what the owner listened to: fixtures carry only
/// placeholders, a letter for the kind and a counter, 22 characters like
/// the real ones (`spotify:track:T000000000000000000013`).
fn real_id_in(text: &str) -> Option<String> {
    for (i, _) in text.match_indices("spotify:") {
        let rest = &text[i + "spotify:".len()..];
        let Some((kind, tail)) = rest.split_once(':') else {
            continue;
        };
        if !kind.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        let id: String = tail
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        let placeholder = id.len() == 22
            && id.starts_with(['T', 'A', 'R', 'P', 'S', 'E'])
            && id[1..].bytes().all(|b| b.is_ascii_digit());
        if !placeholder {
            return Some(format!("spotify:{kind}:{id}"));
        }
    }
    None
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

/// Every device name is a neutral "ArcherOS ..." one.
fn check_names(file: &str, v: &Value) {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(d)) = m.get("device_name") {
                assert!(d.starts_with("ArcherOS"), "{file}: device_name {d:?}");
            }
            m.values().for_each(|v| check_names(file, v));
        }
        Value::Array(a) => a.iter().for_each(|v| check_names(file, v)),
        _ => {}
    }
}

/// Plan 4, Task 7: S32b's X lists Soloist's queue (`queue_changed`'s
/// `upcoming`, at most `MAX_QUEUE_SHOWN`), the recorded shape.
#[test]
fn queue_changed_lists_upcoming() {
    use archr_playerd::spotify::ws::MAX_QUEUE_SHOWN;
    let mut b = paired();
    assert!(b.snapshot(T).spotify.unwrap().queue.is_empty());
    let changes = b.on_message(&fx("rec-queue_changed.json"));
    assert_eq!(changes, vec![Change::Queue]);
    let s = b.snapshot(T);
    let q = &s.spotify.as_ref().unwrap().queue;
    assert_eq!(q.len(), 10);
    assert!(q.len() <= MAX_QUEUE_SHOWN);
    assert_eq!(q[0].title.as_deref(), Some("Track 3"));
    assert_eq!(q[0].path, "spotify:track:T000000000000000000003");
    assert!(q[0].artist.is_some());
    assert_eq!(s.queue_len, 1 + q.len(), "what plays and what comes");
    // An empty queue empties the list.
    b.on_message(&fx("rec-queue_changed-empty.json"));
    assert!(b.snapshot(T).spotify.unwrap().queue.is_empty());
    // A longer list is cut.
    let mut v: Value = serde_json::from_str(&fx("rec-queue_changed.json")).unwrap();
    let one = v["upcoming"][0].clone();
    v["upcoming"] = Value::Array(vec![one; MAX_QUEUE_SHOWN + 5]);
    b.on_message(&v.to_string());
    assert_eq!(b.snapshot(T).spotify.unwrap().queue.len(), MAX_QUEUE_SHOWN);
}

#[test]
fn get_queue_asks_for_the_shown_length() {
    use archr_playerd::spotify::ws::{get_queue, MAX_QUEUE_SHOWN};
    let Out::Cmd(v) = get_queue();
    assert_eq!(v["type"], "command");
    assert_eq!(v["command"], "get_queue");
    assert_eq!(v["limit"], MAX_QUEUE_SHOWN as u64);
}

/// Before Soloist reports a volume the snapshot shows unity, the same 100
/// as mpv's (Soloist is started at 100: `-i 100`).
#[test]
fn volume_before_any_report_is_unity_like_mpv() {
    let b = Bridge::new();
    assert_eq!(b.volume(), 100);
    assert_eq!(b.snapshot(T).volume, Snapshot::default().volume);
}
