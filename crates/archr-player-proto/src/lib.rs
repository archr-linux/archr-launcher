//! archr-playerd's socket API: JSON lines over a Unix stream socket.
//!
//! A client sends one [`Request`] per line and gets one [`Reply`] line with
//! the same `id`. After `subscribe` the connection also carries [`Event`]
//! lines. Replies are tagged `"reply"`, events `"event"`. Limits are checked
//! in [`decode_request`]; see `docs/arch-player/api.md`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod client;
pub use client::{Client, Events};

/// Longer lines are refused (and the daemon drops that client). Big enough
/// for a Load of MAX_QUEUE items with real paths and tags (~250 bytes each).
pub const MAX_LINE: usize = 1024 * 1024;
/// Most items one queue holds; the library scan's limit (F032).
pub const MAX_QUEUE: usize = 4096;
/// Most audio and subtitle tracks a snapshot lists (a file with more keeps
/// the first ones).
pub const MAX_TRACKS: usize = 32;

/// `$XDG_RUNTIME_DIR/archr-playerd.sock`, or `/run/archr-playerd.sock`.
pub fn socket_path() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("archr-playerd.sock"),
        _ => PathBuf::from("/run/archr-playerd.sock"),
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Music,
    Video,
    /// IPTV and other online video: stops when the app that loaded it
    /// goes, as a video does.
    Stream,
    /// An online radio station (F089): audio with no owner, it keeps
    /// playing when the app closes and over games, as music does. Older
    /// daemons refuse it.
    Radio,
    /// Spotify through Spotify Soloist (plan 4): never loaded, the daemon
    /// reports it while Soloist is the active source; `Snapshot.spotify`
    /// carries the rest. Older apps do not know it.
    Spotify,
}

/// Where Spotify stands (plan 4). The daemon's supervisor sets `Off`,
/// `NotInstalled`, `Starting`, `Renewing` and `Offline`; Soloist's own
/// messages give the rest.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SpotifyState {
    Off,
    NotInstalled,
    Starting,
    /// Running, waiting for a phone to pick the console (S32a).
    Waiting,
    /// This console plays (S32b).
    Active,
    /// The account plays on another device (S34e).
    Elsewhere,
    /// A new Soloist build is downloading (S34c).
    Renewing {
        pct: u8,
    },
    /// No route to the internet (S34d).
    Offline,
    Failed {
        error: SpotifyError,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SpotifyError {
    /// S34a.
    NoPremium,
    /// S34b.
    BadKey,
    /// A Family account's member without access (`session_access_denied`).
    AccessDenied,
    /// The build could not be downloaded.
    Download,
    /// Soloist keeps crashing.
    Crashed,
}

/// The Spotify part of a snapshot; absent from older daemons and while
/// Spotify was never set up. `item`, `pos`, `dur`, `playing`, `volume`,
/// `shuffle` and `repeat` of the snapshot hold the track as for music.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct SpotifyInfo {
    pub state: SpotifyState,
    /// The console's name in the Spotify apps.
    #[serde(default)]
    pub device: String,
    /// The device that controls or plays, when Soloist names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<String>,
    /// The cover's https URL (Spotify's "large" size).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    /// Unix seconds when the Soloist build expires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<u64>,
    /// Repeat is the playlist/album (Spotify's "context"); the snapshot's
    /// `repeat` is then `all`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat_context: bool,
}

/// Longest name [`Command::SpotifyRename`] takes, in characters.
pub const MAX_SPOTIFY_NAME: usize = 64;

/// `spotify:playlist:`, `spotify:album:` or `spotify:track:` and an id of
/// 1 to 64 ASCII letters and digits: what [`Command::SpotifyPlay`] takes.
pub fn spotify_uri_ok(uri: &str) -> bool {
    let id = ["spotify:playlist:", "spotify:album:", "spotify:track:"]
        .iter()
        .find_map(|p| uri.strip_prefix(p));
    matches!(id, Some(id) if (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn spotify_name_ok(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= MAX_SPOTIFY_NAME
        && !name.chars().any(char::is_control)
}

/// An HTTP header sent with a stream. The daemon passes only `Referer` and
/// `User-Agent` (some official streams check them) and drops the rest.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Item {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// Sent with a stream (radio, IPTV); absent for files and from older
    /// apps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<Header>,
}

/// F040.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    Off,
    One,
    All,
}

/// F045.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SleepAction {
    Pause,
    PowerOff,
}

/// F068.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Aspect {
    Original,
    Fill,
    Stretch,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    Audio,
    Sub,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Load {
        kind: Kind,
        items: Vec<Item>,
        start: usize,
        #[serde(default)]
        at: Option<f64>,
        /// The app's language ("pt_BR"): the daemon picks a subtitle in
        /// it, else the file's default or forced one. None (older apps)
        /// keeps what the daemon had.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lang: Option<String>,
    },
    Play,
    Pause,
    Toggle,
    Stop,
    Seek {
        secs: f64,
        relative: bool,
    },
    Next,
    Prev,
    Jump {
        index: usize,
    },
    QueueAdd {
        items: Vec<Item>,
    },
    QueueRemove {
        index: usize,
    },
    QueueMove {
        from: usize,
        to: usize,
    },
    SetVolume {
        percent: u8,
    },
    SetShuffle {
        on: bool,
    },
    SetRepeat {
        mode: Repeat,
    },
    /// 0.5..=2.0 (F047).
    SetSpeed {
        speed: f32,
    },
    /// One of the equalizer preset ids; "flat" = off.
    SetEq {
        preset: String,
    },
    /// 0 = off.
    SetSleep {
        minutes: u32,
        action: SleepAction,
    },
    SetAspect {
        aspect: Aspect,
    },
    CycleTrack {
        track: Track,
    },
    /// One track by its id (`TrackInfo::id`); None turns it off. Not
    /// `id`: that is the request's own (flattened).
    SetTrack {
        track: Track,
        track_id: Option<i64>,
    },
    AbLoop,
    Overlay {
        path: String,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        stride: u32,
    },
    OverlayClear,
    /// "Apagar tela" (F079): the sender turned the backlight down; Some
    /// level is what the daemon sets back if the sender's connection
    /// closes first (the app killed or crashed), None disarms (the app
    /// set it back itself). Older daemons refuse it as unknown.
    Pocket {
        level: Option<u8>,
    },
    GetState,
    Subscribe,
    /// Plan 4: start (Spotify set up) or stop Soloist's supervisor.
    SpotifyEnable {
        on: bool,
    },
    /// Play a Spotify playlist, album or track on the console
    /// ([`spotify_uri_ok`]).
    SpotifyPlay {
        uri: String,
    },
    /// "Tocar aqui": take the playback over to this console.
    SpotifyHere,
    /// The console's name in the Spotify apps (at most
    /// [`MAX_SPOTIFY_NAME`] characters); Soloist restarts with it.
    SpotifyRename {
        name: String,
    },
    /// "Renovar agora": download a new Soloist build.
    SpotifyRenew,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub cmd: Command,
}

// A message is built once per change and sent at once: a boxed snapshot
// would buy nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum Reply {
    Ok { id: u64 },
    Err { id: u64, error: String },
    State { id: u64, state: Snapshot },
}

/// F038.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct AudioInfo {
    pub codec: String,
    pub rate: u32,
    pub channels: u8,
    pub bitrate: Option<u32>,
    /// Bits per sample of the decoded audio (mpv's `audio-params/format`:
    /// s16 is 16), when known; older daemons never send it, older clients
    /// ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u8>,
    /// The samples are floating point (mpv's float and double: 32 and 64).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub float: bool,
}

/// The bit depth of an mpv sample format (`audio-params/format`): "s16"
/// and "s16p" are 16 integer bits, "float" 32 floating ones. None for
/// formats with no depth of their own (spdif passthrough) and unknown
/// names.
pub fn sample_depth(format: &str) -> Option<(u8, bool)> {
    // Planar formats end in 'p' ("s16p", "floatp").
    let packed = format.strip_suffix('p').unwrap_or(format);
    match packed {
        "u8" => Some((8, false)),
        "s16" => Some((16, false)),
        "s24" => Some((24, false)),
        "s32" => Some((32, false)),
        "s64" => Some((64, false)),
        "float" => Some((32, true)),
        "double" => Some((64, true)),
        _ => None,
    }
}

/// The picture of what plays (F067): its codec (mpv's name: h264, hevc
/// ...) and size, 0 while unknown.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct VideoInfo {
    pub codec: String,
    pub w: u32,
    pub h: u32,
}

/// One audio or subtitle track of what plays (F069, F070).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct TrackInfo {
    pub track: Track,
    /// What [`Command::SetTrack`] takes.
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// As the file says it (ISO 639: "por", "en" ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// Audio only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u8>,
    pub selected: bool,
}

/// A dropped stream being tried again: "Tentativa 1 de 3" (S11b, F089).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reconnect {
    pub attempt: u8,
    pub of: u8,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Snapshot {
    pub kind: Option<Kind>,
    pub playing: bool,
    pub index: usize,
    pub queue_len: usize,
    pub item: Option<Item>,
    pub pos: f64,
    /// None = live.
    pub dur: Option<f64>,
    pub volume: u8,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub speed: f32,
    pub eq: String,
    pub sleep_left: Option<u32>,
    pub audio: Option<AudioInfo>,
    /// Video only; absent from older daemons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoInfo>,
    /// Audio and subtitle tracks (at most [`MAX_TRACKS`]); absent from
    /// older daemons.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackInfo>,
    /// Nothing is open (stopped, the queue ran out, a video's app went):
    /// `item` is only what played last. Paused is not stopped. Older
    /// daemons never send it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// What a radio or stream says is playing (ICY title, F088), without
    /// control characters, at most 256 characters. Absent from older
    /// daemons and when the station says nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_title: Option<String>,
    /// Some while a dropped radio or stream is being tried again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconnect: Option<Reconnect>,
    /// Plan 4: Spotify's state once it was set up; absent from older
    /// daemons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spotify: Option<SpotifyInfo>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            kind: None,
            playing: false,
            index: 0,
            queue_len: 0,
            item: None,
            pos: 0.0,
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
        }
    }
}

#[allow(clippy::large_enum_variant)]
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    State(Snapshot),
    Position { pos: f64, dur: Option<f64> },
    Ended,
    Error { message: String },
    Queue { items: Vec<Item>, index: usize },
}

/// One JSON line, '\n'-terminated.
pub fn encode<T: Serialize>(v: &T) -> String {
    // Our types only hold strings, numbers and maps with string keys.
    let mut s = serde_json::to_string(v).expect("serializable");
    s.push('\n');
    s
}

fn check_len(line: &str) -> Result<&str, String> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    if line.len() > MAX_LINE {
        return Err(format!("line over {MAX_LINE} bytes"));
    }
    Ok(line)
}

pub fn decode_request(line: &str) -> Result<Request, String> {
    let req: Request = serde_json::from_str(check_len(line)?).map_err(|e| e.to_string())?;
    match &req.cmd {
        Command::Load { items, .. } | Command::QueueAdd { items } if items.len() > MAX_QUEUE => {
            Err(format!("more than {MAX_QUEUE} items"))
        }
        Command::SpotifyPlay { uri } if !spotify_uri_ok(uri) => {
            Err("not a spotify playlist, album or track uri".into())
        }
        Command::SpotifyRename { name } if !spotify_name_ok(name) => Err(format!(
            "spotify name: 1 to {MAX_SPOTIFY_NAME} characters, no control characters"
        )),
        _ => Ok(req),
    }
}

pub fn decode_reply(line: &str) -> Result<Reply, String> {
    serde_json::from_str(check_len(line)?).map_err(|e| e.to_string())
}

pub fn decode_event(line: &str) -> Result<Event, String> {
    serde_json::from_str(check_len(line)?).map_err(|e| e.to_string())
}
