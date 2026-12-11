//! mpv's `track-list` (read as JSON text) as the snapshot's tracks and
//! video info. Pure, so the host tests it without libmpv.

use archr_player_proto::{Track, TrackInfo, Variant, VideoInfo, MAX_TRACKS, MAX_VARIANTS};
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

/// One size of an HLS master playlist as mpv lists it: its video track
/// and the audio track muxed with it (same `hls-bitrate`), when there is
/// one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HlsVariant {
    pub size: Variant,
    pub video: i64,
    pub audio: Option<i64>,
    /// mpv plays its video track.
    pub selected: bool,
}

/// The `track-list` entries that carry `hls-bitrate`.
#[derive(Deserialize)]
struct HlsEntry {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    selected: bool,
    #[serde(default, rename = "demux-h")]
    h: Option<u32>,
    #[serde(default, rename = "hls-bitrate")]
    bitrate: Option<u32>,
}

/// The sizes of an HLS master playlist in `json` (mpv's `track-list`):
/// one per bitrate (a backup host repeats each: one copy is kept, the one
/// mpv named the size of when only one was), highest bitrate first, at
/// most [`MAX_VARIANTS`]. A size mpv could not probe yet stays with
/// height 0 ([`archr_player_proto::choose`] reads its bitrate). Each with
/// its muxed audio track (same `hls-bitrate`, the same id first). Empty
/// for a file, a stream of one size, or text that is not a track list.
pub fn hls_variants(json: &str) -> Vec<HlsVariant> {
    let Ok(list) = serde_json::from_str::<Vec<HlsEntry>>(json) else {
        return Vec::new();
    };
    let audio_of = |id: i64, bitrate: u32| {
        let same = |a: &&HlsEntry| a.kind == "audio" && a.bitrate == Some(bitrate);
        list.iter()
            .filter(same)
            .find(|a| a.id == id)
            .or_else(|| list.iter().find(same))
            .map(|a| a.id)
    };
    let mut out: Vec<HlsVariant> = Vec::new();
    for e in list.iter().filter(|e| e.kind == "video") {
        let Some(bitrate) = e.bitrate.filter(|b| *b > 0) else {
            continue;
        };
        let height = e.h.unwrap_or(0);
        let seen = out.iter_mut().find(|v| {
            v.size.bitrate == Some(bitrate)
                && (v.size.height == height || v.size.height == 0 || height == 0)
        });
        if let Some(seen) = seen {
            seen.selected |= e.selected;
            if seen.size.height == 0 && height > 0 {
                // The copy whose size mpv knows.
                seen.size.height = height;
                seen.video = e.id;
                seen.audio = audio_of(e.id, bitrate);
            }
            continue;
        }
        out.push(HlsVariant {
            size: Variant {
                height,
                bitrate: Some(bitrate),
                path: None,
            },
            video: e.id,
            audio: audio_of(e.id, bitrate),
            selected: e.selected,
        });
    }
    if out.len() < 2 {
        return Vec::new();
    }
    out.sort_by_key(|v| std::cmp::Reverse((v.size.bitrate.unwrap_or(0), v.size.height)));
    out.truncate(MAX_VARIANTS);
    out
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
