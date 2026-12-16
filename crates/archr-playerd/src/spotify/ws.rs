//! Soloist's WebSocket messages into the daemon's [`Snapshot`], and the
//! daemon's [`Command`]s into Soloist's.
//!
//! Soloist's API (developer.spotify.com/documentation/soloist/reference/
//! websocket-api): JSON text frames; commands are
//! `{"type":"command","command":"<name>",...}`; every event has a `type`.
//! On connect Soloist sends `auth_state`, and `playback_state` once a user
//! is logged in. Its `error` events carry only a `message`.
//!
//! Recorded from 2.0.0.15 paired with a phone (2026-12-11, fixtures
//! `tests/fixtures/soloist/rec-*`): the shapes are the reference's;
//! `speed` and `playback_speed` come as integers (0, 1); `command_result`
//! carries only the command's name; idle, the `item` and `context` are
//! there with empty strings; messages over 4 KiB (`queue_changed`) arrive
//! as fragmented frames.

use archr_player_proto::{
    Command, Item, Kind, Repeat, Snapshot, SpotifyError, SpotifyInfo, SpotifyState,
};
use serde_json::{json, Value};

/// One message for Soloist.
#[derive(Clone, PartialEq, Debug)]
pub enum Out {
    Cmd(Value),
}

fn cmd(name: &str) -> Out {
    Out::Cmd(json!({"type": "command", "command": name}))
}

fn cmd_with(name: &str, field: &str, value: Value) -> Out {
    let mut v = json!({"type": "command", "command": name});
    v[field] = value;
    Out::Cmd(v)
}

/// Most of Soloist's queue the snapshot carries (S32b's X); also what
/// [`get_queue`] asks for.
pub const MAX_QUEUE_SHOWN: usize = 10;

/// Soloist's `get_queue` for [`MAX_QUEUE_SHOWN`] tracks; answered with a
/// `queue_changed`.
pub fn get_queue() -> Out {
    cmd_with("get_queue", "limit", json!(MAX_QUEUE_SHOWN))
}

/// What `cmd` sends Soloist while Spotify is the active source; empty for
/// the commands that are not Soloist's (mpv's own, the supervisor's).
/// Repeat needs two messages: Soloist keeps one flag for the context and
/// one for the track, and its reference turns the other one off first.
pub fn to_soloist(command: &Command, snap: &Snapshot) -> Vec<Out> {
    match command {
        Command::Play => vec![cmd("play")],
        Command::Pause => vec![cmd("pause")],
        Command::Toggle if snap.playing => vec![cmd("pause")],
        Command::Toggle => vec![cmd("play")],
        Command::Next => vec![cmd("skip_next")],
        Command::Prev => vec![cmd("skip_prev")],
        Command::Seek { secs, relative } => {
            let to = if *relative { snap.pos + secs } else { *secs };
            let to = match snap.dur {
                Some(d) => to.min(d),
                None => to,
            };
            let ms = (to.max(0.0) * 1000.0).round() as u64;
            vec![cmd_with("seek", "position_ms", json!(ms))]
        }
        Command::SetVolume { percent } => {
            vec![cmd_with("set_volume", "volume", json!((*percent).min(100)))]
        }
        Command::SetShuffle { on } => vec![cmd_with("set_shuffle", "enabled", json!(on))],
        Command::SetRepeat { mode } => {
            let set = |name: &str, on: bool| cmd_with(name, "enabled", json!(on));
            match mode {
                Repeat::All => vec![
                    set("set_repeat_track", false),
                    set("set_repeat_context", true),
                ],
                Repeat::One => vec![
                    set("set_repeat_context", false),
                    set("set_repeat_track", true),
                ],
                Repeat::Off => vec![
                    set("set_repeat_track", false),
                    set("set_repeat_context", false),
                ],
            }
        }
        Command::SpotifyPlay { uri, then } => std::iter::once(cmd_with("play", "uri", json!(uri)))
            .chain(
                then.iter()
                    .take(archr_player_proto::MAX_SPOTIFY_THEN)
                    .map(|t| cmd_with("add_to_queue", "uri", json!(t))),
            )
            .collect(),
        Command::SpotifyHere => vec![cmd("activate")],
        _ => Vec::new(),
    }
}

/// What a message changed, for the daemon to tell its clients.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Change {
    /// Login, activity, play/pause, volume, options.
    State,
    /// Another track (and with it the state).
    Track,
    Position,
    /// An account error (S34a, S34b, a toast).
    Error(SpotifyError),
    /// What comes next changed (`queue_changed`).
    Queue,
    /// The account went on playing on another device (S34e); the
    /// device's name when Soloist gives one (2.0 does not: empty).
    ControllerElsewhere(String),
}

/// The track Soloist reports, in our terms.
#[derive(Clone, Default, Debug)]
struct Track {
    uri: String,
    title: Option<String>,
    artists: Vec<String>,
    album: Option<String>,
    cover: Option<String>,
    dur_ms: Option<u64>,
}

/// Soloist's `position`: `position_ms` at `timestamp_ms` (Unix ms),
/// advancing at `speed` (0 while paused).
#[derive(Clone, Copy, Default, Debug)]
struct Position {
    ms: u64,
    at: u64,
    speed: f64,
}

/// Soloist's state as its messages left it.
#[derive(Debug)]
pub struct Bridge {
    logged_in: bool,
    active: bool,
    /// This console played in this session: a later inactive state means
    /// another device took over (else it is still waiting for a phone).
    was_active: bool,
    device: String,
    /// "idle", "playing", "paused", "buffering".
    status: String,
    track: Option<Track>,
    position: Position,
    volume: u8,
    shuffle: bool,
    /// "off", "context", "track".
    repeat: String,
    speed: f32,
    error: Option<SpotifyError>,
    /// `queue_changed`'s `upcoming`, at most [`MAX_QUEUE_SHOWN`].
    upcoming: Vec<Track>,
}

impl Default for Bridge {
    fn default() -> Self {
        Self::new()
    }
}

fn name_of(entity: &Value) -> Option<String> {
    entity["decorations"]["identity"]["name"]
        .as_str()
        .map(str::to_owned)
}

/// The cover Spotify calls "large", else the biggest one there is.
fn cover_of(entity: &Value) -> Option<String> {
    let covers = entity["decorations"]["visual_identity"]["cover"].as_array()?;
    let rank = |c: &&Value| match c["size"].as_str() {
        Some("large") => 4,
        Some("xlarge") => 3,
        Some("default") => 2,
        Some("small") => 1,
        _ => 0,
    };
    covers
        .iter()
        .filter(|c| c["url"].as_str().is_some_and(|u| u.starts_with("https://")))
        .max_by_key(rank)
        .and_then(|c| c["url"].as_str())
        .map(str::to_owned)
}

/// The item Soloist reports; none when idle (Soloist then sends an item
/// whose `uri`, `entity_type` and `decorations` are all empty).
fn track_of(entity: &Value) -> Option<Track> {
    let uri = entity["uri"].as_str().filter(|u| !u.is_empty())?.to_owned();
    let artists = entity["decorations"]["creators"]
        .as_array()
        .map(|cs| cs.iter().filter_map(|c| name_of(&c["entity"])).collect())
        .unwrap_or_default();
    Some(Track {
        uri,
        title: name_of(entity),
        artists,
        album: name_of(&entity["decorations"]["parent"]["entity"]),
        cover: cover_of(entity),
        dur_ms: entity["decorations"]["playback"]["duration_ms"].as_u64(),
    })
}

fn artists_of(t: &Track) -> Option<String> {
    (!t.artists.is_empty()).then(|| t.artists.join(", "))
}

/// A track as the snapshot's items carry it (`path` its URI).
fn item_of(t: &Track) -> Item {
    Item {
        path: t.uri.clone(),
        title: t.title.clone(),
        artist: artists_of(t),
        album: t.album.clone(),
        headers: Vec::new(),
        variants: Vec::new(),
    }
}

fn position_of(p: &Value) -> Option<Position> {
    Some(Position {
        ms: p["position_ms"].as_u64()?,
        at: p["timestamp_ms"].as_u64()?,
        speed: p["speed"].as_f64().unwrap_or(0.0),
    })
}

/// Soloist's `error` messages that are about the account. Soloist 2.0
/// gives no codes, only a message: these texts are provisional until the
/// errors are recorded from real accounts (a free one, a mangled key, a
/// Family member).
fn account_error(message: &str) -> Option<SpotifyError> {
    let m = message.to_ascii_lowercase();
    if m.contains("access_denied") || m.contains("access denied") {
        Some(SpotifyError::AccessDenied)
    } else if m.contains("premium") {
        Some(SpotifyError::NoPremium)
    } else if m.contains("api key") || m.contains("api_key") || m.contains("invalid key") {
        Some(SpotifyError::BadKey)
    } else {
        None
    }
}

impl Bridge {
    pub fn new() -> Self {
        Bridge {
            logged_in: false,
            active: false,
            was_active: false,
            device: String::new(),
            status: "idle".into(),
            track: None,
            position: Position::default(),
            volume: super::supervisor::START_VOLUME,
            shuffle: false,
            repeat: "off".into(),
            speed: 1.0,
            error: None,
            upcoming: Vec::new(),
        }
    }

    /// A user is logged in (a phone paired the console).
    pub fn logged_in(&self) -> bool {
        self.logged_in
    }

    /// This console holds the account's playback.
    pub fn active(&self) -> bool {
        self.active
    }

    /// Spotify plays on this console (the snapshot's `playing`).
    pub fn playing(&self) -> bool {
        self.logged_in && self.active && matches!(self.status.as_str(), "playing" | "buffering")
    }

    /// Soloist's volume (0-100) as last reported.
    pub fn volume(&self) -> u8 {
        self.volume
    }

    fn set_active(&mut self, active: bool, changes: &mut Vec<Change>) {
        if self.active && !active && self.logged_in {
            changes.push(Change::ControllerElsewhere(String::new()));
        }
        self.active = active;
        self.was_active |= active;
    }

    fn set_options(&mut self, o: &Value) {
        if let Some(s) = o["shuffle"].as_bool() {
            self.shuffle = s;
        }
        if let Some(r) = o["repeat"].as_str() {
            self.repeat = r.to_owned();
        }
        if let Some(s) = o["playback_speed"].as_f64() {
            self.speed = s as f32;
        }
    }

    /// One text frame from Soloist. Anything not understood (another
    /// type, a field of the wrong type, not JSON) changes nothing.
    pub fn on_message(&mut self, text: &str) -> Vec<Change> {
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            return Vec::new();
        };
        let mut changes = Vec::new();
        match v["type"].as_str() {
            Some("auth_state") => {
                let (Some(logged_in), Some(active)) =
                    (v["logged_in"].as_bool(), v["is_active"].as_bool())
                else {
                    return changes;
                };
                self.logged_in = logged_in;
                if logged_in {
                    self.error = None;
                }
                if let Some(d) = v["device_name"].as_str() {
                    self.device = d.to_owned();
                }
                self.set_active(active, &mut changes);
                changes.push(Change::State);
            }
            Some("playback_state") => {
                let Some(status) = v["status"].as_str() else {
                    return changes;
                };
                self.status = status.to_owned();
                let track = track_of(&v["item"]);
                let new_track =
                    track.as_ref().map(|t| &t.uri) != self.track.as_ref().map(|t| &t.uri);
                self.track = track;
                if let Some(p) = position_of(&v["position"]) {
                    self.position = p;
                }
                if let Some(vol) = v["volume"].as_u64() {
                    self.volume = vol.min(100) as u8;
                }
                self.set_options(&v["options"]);
                if let Some(a) = v["is_active"].as_bool() {
                    self.set_active(a, &mut changes);
                }
                changes.push(Change::State);
                if new_track {
                    changes.push(Change::Track);
                }
            }
            Some("track_changed") => {
                if let Some(t) = track_of(&v["item"]) {
                    self.track = Some(t);
                    changes.push(Change::Track);
                }
            }
            Some("playback_changed") => {
                if let Some(s) = v["status"].as_str() {
                    self.status = s.to_owned();
                    changes.push(Change::State);
                }
            }
            Some("volume_changed") => {
                if let Some(vol) = v["volume"].as_u64() {
                    self.volume = vol.min(100) as u8;
                    changes.push(Change::State);
                }
            }
            Some("options_changed") if v["options"].is_object() => {
                self.set_options(&v["options"]);
                changes.push(Change::State);
            }
            Some("device_changed") => {
                if let Some(a) = v["is_active"].as_bool() {
                    if let Some(d) = v["device_name"].as_str() {
                        self.device = d.to_owned();
                    }
                    self.set_active(a, &mut changes);
                    changes.push(Change::State);
                }
            }
            Some("position_sync") => {
                if let Some(p) = position_of(&v["position"]) {
                    self.position = p;
                    changes.push(Change::Position);
                }
            }
            Some("error") => {
                if let Some(e) = v["message"].as_str().and_then(account_error) {
                    self.error = Some(e);
                    changes.push(Change::Error(e));
                }
            }
            Some("queue_changed") => {
                if let Some(up) = v["upcoming"].as_array() {
                    self.upcoming = up
                        .iter()
                        .filter_map(|e| track_of(&e["item"]))
                        .take(MAX_QUEUE_SHOWN)
                        .collect();
                    changes.push(Change::Queue);
                }
            }
            // context_changed, command_result and types newer than this
            // daemon: nothing shown depends on them yet.
            _ => {}
        }
        changes
    }

    fn state(&self) -> SpotifyState {
        match self.error {
            Some(error) => SpotifyState::Failed { error },
            None if self.logged_in && self.active => SpotifyState::Active,
            None if self.logged_in && self.was_active => SpotifyState::Elsewhere,
            None => SpotifyState::Waiting,
        }
    }

    fn pos_ms(&self, now_ms: u64) -> u64 {
        let p = self.position;
        let moved = now_ms.saturating_sub(p.at) as f64 * p.speed.max(0.0);
        let ms = p.ms + moved as u64;
        match self.track.as_ref().and_then(|t| t.dur_ms) {
            Some(d) => ms.min(d),
            None => ms,
        }
    }

    /// The snapshot at `now_ms` (Unix ms, Soloist's own clock): the
    /// position moves on from Soloist's last sync at its speed.
    pub fn snapshot(&self, now_ms: u64) -> Snapshot {
        let track = self.track.as_ref();
        let artist = track.and_then(artists_of);
        Snapshot {
            kind: Some(Kind::Spotify),
            playing: self.playing(),
            index: 0,
            queue_len: usize::from(track.is_some()) + self.upcoming.len(),
            item: track.map(|t| Item {
                artist,
                ..item_of(t)
            }),
            pos: self.pos_ms(now_ms) as f64 / 1000.0,
            dur: track.and_then(|t| t.dur_ms).map(|d| d as f64 / 1000.0),
            volume: self.volume,
            shuffle: self.shuffle,
            repeat: match self.repeat.as_str() {
                "context" => Repeat::All,
                "track" => Repeat::One,
                _ => Repeat::Off,
            },
            speed: self.speed,
            stopped: self.status == "idle" || track.is_none(),
            spotify: Some(SpotifyInfo {
                state: self.state(),
                device: self.device.clone(),
                controller: None,
                cover: track.and_then(|t| t.cover.clone()),
                album: track.and_then(|t| t.album.clone()),
                year: None,
                valid_until: None,
                repeat_context: self.repeat == "context",
                queue: self.upcoming.iter().map(item_of).collect(),
                keep_in_games: false,
            }),
            ..Snapshot::default()
        }
    }
}
