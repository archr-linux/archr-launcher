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

/// The selected video track's codec and size (else the first one's: a
/// stream opened without video), and the audio and subtitle
/// tracks in mpv's order (at most [`MAX_TRACKS`]). Cover art shown as a
/// video track (`albumart`) is not a video. Text that is not a track list
/// gives nothing.
pub fn parse(json: &str) -> (Option<VideoInfo>, Vec<TrackInfo>) {
    let Ok(list) = serde_json::from_str::<Vec<Entry>>(json) else {
        return (None, Vec::new());
    };
    // The selected video track, else the first one (a radio is opened
    // with vid=no: its video track is listed unselected, and the app
    // moves such a station to the video player).
    let mut video: Option<(bool, VideoInfo)> = None;
    let mut tracks = Vec::new();
    for e in list {
        let track = match e.kind.as_str() {
            "video" => {
                let better = match &video {
                    None => true,
                    Some((selected, _)) => e.selected && !selected,
                };
                if !e.albumart && better {
                    video = Some((
                        e.selected,
                        VideoInfo {
                            codec: e.codec.unwrap_or_default(),
                            w: e.w.unwrap_or(0),
                            h: e.h.unwrap_or(0),
                        },
                    ));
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
    (video.map(|(_, v)| v), tracks)
}

/// ISO 639-2 codes (bibliographic first, then terminology when they
/// differ) of the launcher's languages; files tag tracks with either.
const ISO639_2: [(&str, &str); 8] = [
    ("pt", "por"),
    ("en", "eng"),
    ("es", "spa"),
    ("de", "ger,deu"),
    ("fr", "fre,fra"),
    ("it", "ita"),
    ("ru", "rus"),
    ("zh", "chi,zho"),
];

/// mpv's `slang` for the app's language ("pt_BR", a LANG value): the
/// region tag, the ISO 639-1 code and the 639-2 ones ("pt-BR,pt,por").
/// None for anything that is not a plain language code.
pub fn sub_langs(locale: &str) -> Option<String> {
    let locale = locale.split(['.', '@']).next().unwrap_or("");
    let mut parts = locale.split(['_', '-']);
    let lang = parts.next()?.to_ascii_lowercase();
    let region = parts.next();
    let plain =
        |s: &str| !s.is_empty() && s.len() <= 3 && s.bytes().all(|b| b.is_ascii_alphabetic());
    if !plain(&lang) || region.is_some_and(|r| !plain(r)) || parts.next().is_some() {
        return None;
    }
    let mut out = Vec::new();
    if let Some(r) = region {
        out.push(format!("{lang}-{}", r.to_ascii_uppercase()));
    }
    out.push(lang.clone());
    if let Some((_, long)) = ISO639_2.iter().find(|(short, _)| *short == lang) {
        out.push((*long).to_owned());
    }
    Some(out.join(","))
}
