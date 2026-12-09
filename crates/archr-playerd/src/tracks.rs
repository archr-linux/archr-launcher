//! mpv's `track-list` (read as JSON text) as the snapshot's tracks and
//! video info. Pure, so the host tests it without libmpv.

use archr_player_proto::{Track, TrackInfo, VideoInfo, MAX_TRACKS};
use serde::Deserialize;

/// The fields of one `track-list` entry we read.
#[derive(Deserialize)]
struct Entry {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    selected: bool,
    #[serde(default)]
    albumart: bool,
    #[serde(default)]
    lang: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    codec: Option<String>,
    #[serde(default, rename = "demux-w")]
    w: Option<u32>,
    #[serde(default, rename = "demux-h")]
    h: Option<u32>,
    #[serde(default, rename = "demux-channel-count")]
    channels: Option<u32>,
}

/// The selected video track's codec and size, and the audio and subtitle
/// tracks in mpv's order (at most [`MAX_TRACKS`]). Cover art shown as a
/// video track (`albumart`) is not a video. Text that is not a track list
/// gives nothing.
pub fn parse(json: &str) -> (Option<VideoInfo>, Vec<TrackInfo>) {
    let Ok(list) = serde_json::from_str::<Vec<Entry>>(json) else {
        return (None, Vec::new());
    };
    let mut video = None;
    let mut tracks = Vec::new();
    for e in list {
        let track = match e.kind.as_str() {
            "video" => {
                if e.selected && !e.albumart && video.is_none() {
                    video = Some(VideoInfo {
                        codec: e.codec.unwrap_or_default(),
                        w: e.w.unwrap_or(0),
                        h: e.h.unwrap_or(0),
                    });
                }
                continue;
            }
            "audio" => Track::Audio,
            "sub" => Track::Sub,
            _ => continue,
        };
        if tracks.len() == MAX_TRACKS {
            continue;
        }
        let text = |s: Option<String>| s.filter(|s| !s.trim().is_empty());
        tracks.push(TrackInfo {
            track,
            id: e.id,
            title: text(e.title),
            lang: text(e.lang),
            channels: (track == Track::Audio)
                .then_some(e.channels)
                .flatten()
                .map(|c| c.min(u32::from(u8::MAX)) as u8),
            selected: e.selected,
        });
    }
    (video, tracks)
}
