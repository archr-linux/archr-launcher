//! What the state machine needs from the player backend (libmpv in
//! production, `fake::FakeEngine` in tests).

use crate::tracks::HlsVariant;
use archr_player_proto::{Aspect, AudioInfo, Item, Kind, Track, TrackInfo, VideoInfo};
use std::time::Duration;

/// An image composited over the video (mpv `overlay-add`).
#[derive(Clone, PartialEq, Debug)]
pub struct OverlaySpec {
    pub path: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub stride: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum EngineEvent {
    Position {
        pos: f64,
        dur: Option<f64>,
    },
    AudioInfo(AudioInfo),
    /// The tracks changed (a file opened, a track chosen).
    Tracks {
        video: Option<VideoInfo>,
        tracks: Vec<TrackInfo>,
        /// An HLS master's sizes (`tracks::hls_variants`); empty for a
        /// file or a stream of one size.
        variants: Vec<HlsVariant>,
    },
    /// A file is open and its tracks known, nothing decoded yet (mpv's
    /// `on_preloaded` hook): the moment to pick a variant. The backend
    /// waits until [`Engine::preloaded`].
    Preloaded,
    /// The current file ended; `error` when it could not be played.
    EndOfFile {
        error: Option<String>,
    },
    Idle,
}

/// mpv's `sub-margin-y` for subtitles lifted by `permille` of a
/// `window_h`-line window: mpv counts it in pixels of a 720-line frame of
/// the video as shown (`video_h` lines; a 640x360 video letterboxed in
/// 640x480 shows 360), above its own 22. Without the video's height, the
/// window's.
pub fn sub_margin_y(permille: u16, window_h: u32, video_h: Option<u32>) -> u32 {
    let window_h = window_h.max(1);
    let video_h = video_h.filter(|h| *h > 0).unwrap_or(window_h);
    let up = u64::from(permille) * u64::from(window_h) * 720;
    22 + (up / (1000 * u64::from(video_h))) as u32
}

pub trait Engine {
    fn open(&mut self, item: &Item, kind: Kind, at: f64) -> Result<(), String>;
    fn set_pause(&mut self, pause: bool);
    fn stop(&mut self);
    fn seek(&mut self, secs: f64, relative: bool);
    fn set_volume(&mut self, percent: u8);
    fn set_speed(&mut self, speed: f32);
    /// A labelled audio filter; None removes it.
    fn set_af(&mut self, label: &str, filter: Option<&str>);
    fn set_aspect(&mut self, aspect: Aspect);
    fn cycle(&mut self, track: Track);
    /// One track by id; None turns it off.
    fn set_track(&mut self, track: Track, id: Option<i64>);
    fn ab_loop(&mut self);
    /// Plays one HLS variant: its video track and, when muxed with it,
    /// its audio track (mpv `vid`, `aid`).
    fn select_variant(&mut self, video: i64, audio: Option<i64>);
    /// Lets the file opened go on after [`EngineEvent::Preloaded`].
    fn preloaded(&mut self);
    /// Subtitle languages to pick from on the next open (mpv `slang`).
    fn set_sub_langs(&mut self, langs: &str);
    fn overlay(&mut self, o: Option<&OverlaySpec>);
    /// Subtitles lifted by this share of the screen's height (per mille,
    /// 0 = mpv's own margin): the video controls cover the bottom band.
    fn set_sub_margin(&mut self, permille: u16);
    fn poll(&mut self, timeout: Duration) -> Vec<EngineEvent>;
    /// Frees the backend (idle release); the next open brings it back.
    fn shutdown(&mut self);
    /// Gives back what closed files left (the heap's free pages, code
    /// pages no longer in use). Called a moment after a file closes and
    /// after `shutdown`.
    fn release_memory(&mut self);
    /// What the open radio or stream says is playing (ICY title, F088),
    /// as the backend read it at its last metadata change; None when it
    /// says nothing. A plain getter: the daemon cleans and compares it.
    fn stream_title(&mut self) -> Option<String>;
}

#[cfg(any(test, feature = "fake"))]
pub mod fake {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Log {
        calls: Vec<String>,
        events: VecDeque<EngineEvent>,
        fail: Vec<String>,
        shutdowns: usize,
        title: Option<String>,
    }

    /// Records every call as a short string; clones share the record.
    #[derive(Clone, Default)]
    pub struct FakeEngine(Arc<Mutex<Log>>);

    impl FakeEngine {
        pub fn calls(&self) -> Vec<String> {
            self.0.lock().unwrap().calls.clone()
        }
        pub fn push(&self, e: EngineEvent) {
            self.0.lock().unwrap().events.push_back(e);
        }
        /// Opening this path fails, as a missing file does.
        pub fn fail(&self, path: &str) {
            self.0.lock().unwrap().fail.push(path.into());
        }
        /// What the station says from now on (the next `stream_title`).
        pub fn set_stream_title(&self, title: Option<&str>) {
            self.0.lock().unwrap().title = title.map(str::to_owned);
        }
        pub fn shutdowns(&self) -> usize {
            self.0.lock().unwrap().shutdowns
        }
        fn call(&self, s: String) {
            self.0.lock().unwrap().calls.push(s);
        }
    }

    impl Engine for FakeEngine {
        fn open(&mut self, item: &Item, kind: Kind, at: f64) -> Result<(), String> {
            let k = format!("{kind:?}").to_lowercase();
            let headers = if item.headers.is_empty() {
                String::new()
            } else {
                let h: Vec<String> = item
                    .headers
                    .iter()
                    .map(|h| format!("{}: {}", h.name, h.value))
                    .collect();
                format!(" [{}]", h.join("|"))
            };
            self.call(format!("open {} {k} {at}{headers}", item.path));
            if self.0.lock().unwrap().fail.contains(&item.path) {
                return Err(format!("{}: no such file", item.path));
            }
            Ok(())
        }
        fn set_pause(&mut self, pause: bool) {
            self.call(format!("pause {pause}"));
        }
        fn stop(&mut self) {
            self.call("stop".into());
        }
        fn seek(&mut self, secs: f64, relative: bool) {
            self.call(format!("seek {secs} {relative}"));
        }
        fn set_volume(&mut self, percent: u8) {
            self.call(format!("volume {percent}"));
        }
        fn set_speed(&mut self, speed: f32) {
            self.call(format!("speed {speed}"));
        }
        fn set_af(&mut self, label: &str, filter: Option<&str>) {
            self.call(format!("af {label} {}", filter.unwrap_or("none")));
        }
        fn set_aspect(&mut self, aspect: Aspect) {
            self.call(format!("aspect {aspect:?}"));
        }
        fn set_sub_margin(&mut self, permille: u16) {
            self.call(format!("sub_margin {permille}"));
        }
        fn cycle(&mut self, track: Track) {
            self.call(format!("cycle {track:?}"));
        }
        fn set_track(&mut self, track: Track, id: Option<i64>) {
            let id = id.map_or("no".into(), |i| i.to_string());
            self.call(format!("track {track:?} {id}"));
        }
        fn ab_loop(&mut self) {
            self.call("ab_loop".into());
        }
        fn select_variant(&mut self, video: i64, audio: Option<i64>) {
            let audio = audio.map_or("-".into(), |a| a.to_string());
            self.call(format!("variant {video} {audio}"));
        }
        fn preloaded(&mut self) {
            self.call("preloaded".into());
        }
        fn set_sub_langs(&mut self, langs: &str) {
            self.call(format!("sub_langs {langs}"));
        }
        fn overlay(&mut self, o: Option<&OverlaySpec>) {
            self.call(format!("overlay {}", o.map_or("none", |o| o.path.as_str())));
        }
        fn poll(&mut self, _timeout: Duration) -> Vec<EngineEvent> {
            self.0.lock().unwrap().events.drain(..).collect()
        }
        fn shutdown(&mut self) {
            let mut l = self.0.lock().unwrap();
            l.shutdowns += 1;
            l.calls.push("shutdown".into());
        }
        fn release_memory(&mut self) {
            self.call("release_memory".into());
        }
        fn stream_title(&mut self) -> Option<String> {
            self.0.lock().unwrap().title.clone()
        }
    }
}
