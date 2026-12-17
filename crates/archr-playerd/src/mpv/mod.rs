//! The libmpv engine. The handle is created on the first open and freed by
//! `shutdown` (idle release); volume, speed and filters survive that.

mod ffi;

use crate::ending::Ending;
use crate::engine::{Engine, EngineEvent, OverlaySpec};
use archr_player_proto::{Aspect, AudioInfo, Item, Kind, Track};
use std::ffi::{c_void, CStr, CString};
use std::ptr;
use std::time::Duration;

/// Set once at creation. Video goes to mpv's own Wayland window (path B,
/// docs/arch-player/spike-video.md), music never opens one. gpu-context
/// stays auto: that picked waylandvk on libmali and wayland (GL) on
/// panfrost, the contexts measured.
const OPTIONS: [(&str, &str); 17] = [
    ("ao", "pipewire"),
    ("vo", "gpu"),
    ("fullscreen", "yes"),
    ("idle", "yes"),
    ("force-window", "no"),
    ("keep-open", "no"),
    ("input-default-bindings", "no"),
    ("osc", "no"),
    ("terminal", "no"),
    ("config", "no"),
    ("cache", "yes"),
    ("demuxer-max-bytes", DEMUX_FILE),
    // A radio or stream that stops answering for 7 s has dropped (F089:
    // the daemon tries it again); files never wait on the network.
    ("network-timeout", "7"),
    ("demuxer-max-back-bytes", "2MiB"),
    // Subtitles (follow-up q): a track in the user's language (`slang`,
    // from the app), even under audio in that language; else the file's
    // default or forced track; else none. mpv's defaults today, pinned.
    ("subs-with-matching-audio", "yes"),
    ("subs-fallback", "default"),
    ("subs-fallback-forced", "yes"),
];

/// mpv's read-ahead: files, and radio or IPTV (a live stream needs less;
/// both bounded).
const DEMUX_FILE: &str = "8MiB";
const DEMUX_STREAM: &str = "4MiB";

// Observed properties (reply_userdata).
const TIME_POS: u64 = 1;
const DURATION: u64 = 2;
const CODEC: u64 = 3;
const RATE: u64 = 4;
const CHANNELS: u64 = 5;
const BITRATE: u64 = 6;
const TRACKS: u64 = 7;
const FORMAT: u64 = 8;
const ICY_TITLE: u64 = 9;
const MEDIA_TITLE: u64 = 10;
/// The `on_preloaded` hook (Qualidade: a variant chosen before decoding).
const HOOK_PRELOADED: u64 = 11;

pub struct Mpv {
    /// The `on_preloaded` hook waiting for `preloaded` (its mpv id).
    hook: Option<u64>,
    h: *mut ffi::mpv_handle,
    hwdec: &'static str,
    volume: u8,
    speed: f32,
    /// Labelled audio filters to restore after an idle release.
    af: Vec<(String, String)>,
    pos: Option<f64>,
    dur: Option<f64>,
    moved: bool,
    audio: AudioInfo,
    audio_changed: bool,
    /// The last `track-list` read (JSON text), to report it once changed.
    tracks: Option<String>,
    /// mpv `slang`, restored after an idle release.
    slang: String,
    /// A video is open: its code stays resident (release_memory).
    video_open: bool,
    /// What the open stream says is playing: mpv's icy-title and
    /// media-title, changed by mpv's property notifications (no polling).
    icy_title: Option<String>,
    media_title: Option<String>,
    /// The open item's path or URL.
    url: String,
    /// Whether the file opened has ended (END_FILE or a bare IDLE).
    ending: Ending,
}

fn cstr(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| format!("{s:?}: contains a NUL byte"))
}

fn err_text(code: i32) -> String {
    // SAFETY: mpv_error_string returns a static string for any code.
    unsafe { CStr::from_ptr(ffi::mpv_error_string(code)) }
        .to_string_lossy()
        .into_owned()
}

impl Mpv {
    pub fn new(hwdec: &'static str) -> Self {
        Mpv {
            hook: None,
            h: ptr::null_mut(),
            hwdec,
            volume: 100,
            speed: 1.0,
            af: Vec::new(),
            pos: None,
            dur: None,
            moved: false,
            audio: AudioInfo {
                codec: String::new(),
                rate: 0,
                channels: 0,
                bitrate: None,
                bits: None,
                float: false,
            },
            audio_changed: false,
            tracks: None,
            slang: String::new(),
            video_open: false,
            icy_title: None,
            media_title: None,
            url: String::new(),
            ending: Ending::default(),
        }
    }

    fn ensure(&mut self) -> Result<(), String> {
        if !self.h.is_null() {
            return Ok(());
        }
        // SAFETY: plain constructor; null on failure.
        let h = unsafe { ffi::mpv_create() };
        if h.is_null() {
            return Err("libmpv: mpv_create failed".into());
        }
        for (k, v) in OPTIONS {
            let (k, v) = (cstr(k)?, cstr(v)?);
            // SAFETY: h is a live handle, k and v NUL-terminated.
            let r = unsafe { ffi::mpv_set_option_string(h, k.as_ptr(), v.as_ptr()) };
            if r < 0 {
                log::warn!("mpv option {k:?}={v:?}: {}", err_text(r));
            }
        }
        // SAFETY: h is a live, not yet initialized handle.
        let r = unsafe { ffi::mpv_initialize(h) };
        if r < 0 {
            // SAFETY: h is live and not used afterwards.
            unsafe { ffi::mpv_terminate_destroy(h) };
            return Err(format!("libmpv: {}", err_text(r)));
        }
        self.h = h;
        for (id, name, fmt) in [
            (TIME_POS, "time-pos", ffi::MPV_FORMAT_DOUBLE),
            (DURATION, "duration", ffi::MPV_FORMAT_DOUBLE),
            (CODEC, "audio-codec-name", ffi::MPV_FORMAT_STRING),
            (RATE, "audio-params/samplerate", ffi::MPV_FORMAT_INT64),
            (
                CHANNELS,
                "audio-params/channel-count",
                ffi::MPV_FORMAT_INT64,
            ),
            (BITRATE, "audio-bitrate", ffi::MPV_FORMAT_DOUBLE),
            // The decoded sample format ("s16", "floatp"): the bit depth.
            (FORMAT, "audio-params/format", ffi::MPV_FORMAT_STRING),
            // A node; as a string mpv prints it as JSON. It changes when a
            // file opens and when a track is chosen.
            (TRACKS, "track-list", ffi::MPV_FORMAT_STRING),
            // A station's now playing (F088): mpv notifies them when the
            // stream's metadata changes (libmpv 2 has no metadata event).
            (
                ICY_TITLE,
                "metadata/by-key/icy-title",
                ffi::MPV_FORMAT_STRING,
            ),
            (MEDIA_TITLE, "media-title", ffi::MPV_FORMAT_STRING),
        ] {
            let n = cstr(name)?;
            // SAFETY: live handle, NUL-terminated name.
            unsafe { ffi::mpv_observe_property(h, id, n.as_ptr(), fmt) };
        }
        // Each file stops after it opened, before its decoders start, until
        // `preloaded`: the daemon picks an HLS variant there (Qualidade).
        let hook = cstr("on_preloaded")?;
        // SAFETY: live handle, NUL-terminated name.
        let r = unsafe { ffi::mpv_hook_add(h, HOOK_PRELOADED, hook.as_ptr(), 0) };
        if r < 0 {
            log::warn!("mpv on_preloaded hook: {}", err_text(r));
        }
        self.hook = None;
        self.set_prop("volume", &self.volume.to_string());
        self.set_prop("speed", &self.speed.to_string());
        if !self.slang.is_empty() {
            let slang = self.slang.clone();
            self.set_prop("slang", &slang);
        }
        for i in 0..self.af.len() {
            let spec = format!("@{}:{}", self.af[i].0, self.af[i].1);
            self.command(&["af", "add", &spec]);
        }
        Ok(())
    }

    fn command(&mut self, args: &[&str]) -> i32 {
        if self.h.is_null() {
            return -1;
        }
        let owned: Result<Vec<CString>, String> = args.iter().map(|a| cstr(a)).collect();
        let Ok(owned) = owned else { return -1 };
        let mut ptrs: Vec<*const std::ffi::c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(ptr::null());
        // SAFETY: live handle; ptrs is a NULL-terminated array of C strings
        // that outlive the call.
        let r = unsafe { ffi::mpv_command(self.h, ptrs.as_mut_ptr()) };
        if r < 0 {
            log::warn!("mpv {args:?}: {}", err_text(r));
        }
        r
    }

    fn set_prop(&mut self, name: &str, value: &str) {
        if self.h.is_null() {
            return;
        }
        let (Ok(n), Ok(v)) = (cstr(name), cstr(value)) else {
            return;
        };
        // SAFETY: live handle, NUL-terminated strings.
        let r = unsafe { ffi::mpv_set_property_string(self.h, n.as_ptr(), v.as_ptr()) };
        if r < 0 {
            log::warn!("mpv {name}={value}: {}", err_text(r));
        }
    }

    /// A property as a string (for console tests and diagnostics).
    pub fn get_string(&mut self, name: &str) -> Option<String> {
        if self.h.is_null() {
            return None;
        }
        let n = cstr(name).ok()?;
        let mut out: *mut std::ffi::c_char = ptr::null_mut();
        // SAFETY: live handle; on success mpv stores a string we must free.
        let r = unsafe {
            ffi::mpv_get_property(
                self.h,
                n.as_ptr(),
                ffi::MPV_FORMAT_STRING,
                &mut out as *mut _ as *mut c_void,
            )
        };
        if r < 0 || out.is_null() {
            return None;
        }
        // SAFETY: out is a NUL-terminated string allocated by mpv.
        let s = unsafe { CStr::from_ptr(out) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: out came from mpv_get_property.
        unsafe { ffi::mpv_free(out as *mut c_void) };
        Some(s)
    }

    fn on_property(&mut self, id: u64, p: &ffi::mpv_event_property) {
        // SAFETY (all reads below): mpv guarantees data points at a value of
        // the given format for the event's lifetime; NONE means unavailable.
        let none = p.format == ffi::MPV_FORMAT_NONE || p.data.is_null();
        let f64v = || (!none).then(|| unsafe { *(p.data as *const f64) });
        let i64v = || (!none).then(|| unsafe { *(p.data as *const i64) });
        match id {
            TIME_POS => {
                self.pos = f64v();
                self.moved = true;
            }
            DURATION => {
                self.dur = f64v();
                self.moved = true;
            }
            CODEC => {
                let s = (!none)
                    .then(|| unsafe { CStr::from_ptr(*(p.data as *const *const std::ffi::c_char)) })
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if s != self.audio.codec {
                    self.audio.codec = s;
                    self.audio_changed = true;
                }
            }
            RATE => {
                let v = i64v().unwrap_or(0).clamp(0, u32::MAX as i64) as u32;
                self.audio_changed |= v != self.audio.rate;
                self.audio.rate = v;
            }
            CHANNELS => {
                let v = i64v().unwrap_or(0).clamp(0, u8::MAX as i64) as u8;
                self.audio_changed |= v != self.audio.channels;
                self.audio.channels = v;
            }
            FORMAT => {
                let depth = (!none)
                    .then(|| unsafe { CStr::from_ptr(*(p.data as *const *const std::ffi::c_char)) })
                    .and_then(|s| s.to_str().ok().and_then(archr_player_proto::sample_depth));
                let (bits, float) = (depth.map(|d| d.0), depth.is_some_and(|d| d.1));
                if bits != self.audio.bits || float != self.audio.float {
                    self.audio.bits = bits;
                    self.audio.float = float;
                    self.audio_changed = true;
                }
            }
            TRACKS => {
                let s = (!none)
                    .then(|| unsafe { CStr::from_ptr(*(p.data as *const *const std::ffi::c_char)) })
                    .map(|s| s.to_string_lossy().into_owned());
                if s.is_some() {
                    self.tracks = s;
                }
            }
            ICY_TITLE | MEDIA_TITLE => {
                let s = (!none)
                    .then(|| unsafe { CStr::from_ptr(*(p.data as *const *const std::ffi::c_char)) })
                    .map(|s| s.to_string_lossy().into_owned());
                if id == ICY_TITLE {
                    self.icy_title = s;
                } else {
                    self.media_title = s;
                }
            }
            BITRATE => {
                // Changes continuously on VBR files; reported with the rest.
                self.audio.bitrate = f64v().map(|b| b.max(0.0) as u32);
            }
            _ => {}
        }
    }
}

impl Engine for Mpv {
    fn open(&mut self, item: &Item, kind: Kind, at: f64) -> Result<(), String> {
        if item.path.starts_with('/') && !std::path::Path::new(&item.path).exists() {
            return Err(format!("{}: no such file", item.path));
        }
        self.ensure()?;
        let audio_only = matches!(kind, Kind::Music | Kind::Radio);
        let online = matches!(kind, Kind::Radio | Kind::Stream);
        self.video_open = !audio_only;
        self.set_prop("vid", if audio_only { "no" } else { "auto" });
        // A variant's audio track chosen for the last stream (select_variant)
        // is not the next file's.
        self.set_prop("aid", "auto");
        let display = if audio_only { "no" } else { "embedded-first" };
        self.set_prop("audio-display", display);
        let hwdec = if audio_only { "no" } else { self.hwdec };
        self.set_prop("hwdec", hwdec);
        let demux = if online { DEMUX_STREAM } else { DEMUX_FILE };
        self.set_prop("demuxer-max-bytes", demux);
        // Only Referer and User-Agent ever get here (state::allowed_headers);
        // appended one by one: a User-Agent holds commas. Emptied with
        // `clr`: setting the list to "" leaves one empty field, which ends
        // the request head before them (a host that checks the Referer
        // then refuses the stream).
        self.command(&["change-list", "http-header-fields", "clr", ""]);
        for h in &item.headers {
            let field = format!("{}: {}", h.name, h.value);
            self.command(&["change-list", "http-header-fields", "append", &field]);
        }
        self.icy_title = None;
        self.media_title = None;
        self.url = item.path.clone();
        self.set_prop("start", &format!("{at}"));
        self.set_prop("pause", "no");
        self.pos = None;
        self.dur = None;
        if self.command(&["loadfile", &item.path, "replace"]) < 0 {
            return Err(format!("{}: could not be opened", item.path));
        }
        self.ending.opened();
        Ok(())
    }

    fn set_pause(&mut self, pause: bool) {
        self.set_prop("pause", if pause { "yes" } else { "no" });
    }

    fn stop(&mut self) {
        self.video_open = false;
        self.ending.stopped();
        self.command(&["stop"]);
    }

    fn seek(&mut self, secs: f64, relative: bool) {
        let mode = if relative { "relative" } else { "absolute" };
        self.command(&["seek", &format!("{secs}"), mode]);
    }

    fn set_volume(&mut self, percent: u8) {
        self.volume = percent;
        self.set_prop("volume", &percent.to_string());
    }

    fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
        self.set_prop("speed", &speed.to_string());
    }

    fn set_af(&mut self, label: &str, filter: Option<&str>) {
        let tag = format!("@{label}");
        if self.af.iter().any(|(l, _)| l == label) {
            self.command(&["af", "remove", &tag]);
        }
        self.af.retain(|(l, _)| l != label);
        if let Some(f) = filter {
            self.af.push((label.into(), f.into()));
            self.command(&["af", "add", &format!("{tag}:{f}")]);
        }
    }

    fn set_aspect(&mut self, aspect: Aspect) {
        let (keep, panscan) = match aspect {
            Aspect::Original => ("yes", "0.0"),
            Aspect::Fill => ("yes", "1.0"),
            Aspect::Stretch => ("no", "0.0"),
        };
        self.set_prop("keepaspect", keep);
        self.set_prop("panscan", panscan);
    }

    fn set_sub_margin(&mut self, permille: u16) {
        // sub-margin-y counts in a 720-line frame of the video as shown,
        // not of the window (a letterboxed video lifted the line too
        // little: it sat on the progress bar).
        let num = |m: &mut Self, p: &str| {
            m.get_string(p)
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 0.)
        };
        let window = num(self, "osd-dimensions/h").map(|h| h.round() as u32);
        let bars = num(self, "osd-dimensions/mt").unwrap_or(0.)
            + num(self, "osd-dimensions/mb").unwrap_or(0.);
        let video = window.map(|h| (f64::from(h) - bars).round().max(0.) as u32);
        let margin = match window {
            Some(h) if h > 0 => crate::engine::sub_margin_y(permille, h, video),
            _ => crate::engine::sub_margin_y(permille, 720, None),
        };
        self.set_prop("sub-margin-y", &margin.to_string());
    }

    fn cycle(&mut self, track: Track) {
        let prop = match track {
            Track::Audio => "aid",
            Track::Sub => "sid",
        };
        self.command(&["cycle", prop]);
    }

    fn set_track(&mut self, track: Track, id: Option<i64>) {
        let prop = match track {
            Track::Audio => "aid",
            Track::Sub => "sid",
        };
        let value = id.map_or_else(|| "no".to_owned(), |i| i.to_string());
        self.set_prop(prop, &value);
    }

    fn ab_loop(&mut self) {
        self.command(&["ab-loop"]);
    }

    fn select_variant(&mut self, video: i64, audio: Option<i64>) {
        self.set_prop("vid", &video.to_string());
        if let Some(a) = audio {
            self.set_prop("aid", &a.to_string());
        }
    }

    fn preloaded(&mut self) {
        if let Some(id) = self.hook.take() {
            if !self.h.is_null() {
                // SAFETY: live handle; id came from this hook's event.
                unsafe { ffi::mpv_hook_continue(self.h, id) };
            }
        }
    }

    fn set_sub_langs(&mut self, langs: &str) {
        self.slang = langs.to_owned();
        self.set_prop("slang", langs);
    }

    fn overlay(&mut self, o: Option<&OverlaySpec>) {
        match o {
            Some(o) => {
                let (x, y, w, h, s) = (
                    o.x.to_string(),
                    o.y.to_string(),
                    o.w.to_string(),
                    o.h.to_string(),
                    o.stride.to_string(),
                );
                self.command(&["overlay-add", "0", &x, &y, &o.path, "0", "bgra", &w, &h, &s]);
            }
            None => {
                self.command(&["overlay-remove", "0"]);
            }
        }
    }

    fn poll(&mut self, timeout: Duration) -> Vec<EngineEvent> {
        let mut out = Vec::new();
        if self.h.is_null() {
            return out;
        }
        let mut wait = timeout.as_secs_f64();
        loop {
            // SAFETY: live handle; the event stays valid until the next call.
            let e = unsafe { &*ffi::mpv_wait_event(self.h, wait) };
            wait = 0.0;
            match e.event_id {
                ffi::MPV_EVENT_NONE => break,
                ffi::MPV_EVENT_PROPERTY_CHANGE if !e.data.is_null() => {
                    // SAFETY: PROPERTY_CHANGE carries an mpv_event_property.
                    let p = unsafe { &*(e.data as *const ffi::mpv_event_property) };
                    self.on_property(e.reply_userdata, p);
                }
                ffi::MPV_EVENT_END_FILE if !e.data.is_null() => {
                    // SAFETY: END_FILE carries an mpv_event_end_file.
                    let end = unsafe { &*(e.data as *const ffi::mpv_event_end_file) };
                    let ended = match end.reason {
                        ffi::MPV_END_FILE_REASON_EOF => self.ending.end_file(None),
                        ffi::MPV_END_FILE_REASON_ERROR => {
                            self.ending.end_file(Some(err_text(end.error)))
                        }
                        // Stop, quit, redirect: we asked for it.
                        _ => None,
                    };
                    out.extend(ended);
                }
                ffi::MPV_EVENT_HOOK if !e.data.is_null() => {
                    // SAFETY: HOOK carries an mpv_event_hook.
                    let hook = unsafe { &*(e.data as *const ffi::mpv_event_hook) };
                    if e.reply_userdata != HOOK_PRELOADED {
                        // SAFETY: live handle, the hook's own id.
                        unsafe { ffi::mpv_hook_continue(self.h, hook.id) };
                        continue;
                    }
                    self.hook = Some(hook.id);
                    // The tracks as they are now (the notification may
                    // come later), then the hook: the daemon picks and
                    // lets mpv go on.
                    if let Some(json) = self.get_string("track-list") {
                        self.tracks = None;
                        let (video, tracks) = crate::tracks::parse(&json);
                        let variants = crate::tracks::hls_variants(&json);
                        out.push(EngineEvent::Tracks {
                            video,
                            tracks,
                            variants,
                        });
                    }
                    out.push(EngineEvent::Preloaded);
                    break;
                }
                ffi::MPV_EVENT_IDLE => {
                    // An IDLE with no END_FILE before it still ends the
                    // file (a length that lies); not one queued by a stop
                    // when a new file is already loaded.
                    let has_entry = self
                        .get_string("playlist-pos")
                        .and_then(|p| p.parse::<i64>().ok())
                        .is_some_and(|p| p >= 0);
                    out.extend(self.ending.idle(has_entry));
                    out.push(EngineEvent::Idle);
                }
                ffi::MPV_EVENT_SHUTDOWN => {
                    self.shutdown();
                    break;
                }
                _ => {}
            }
        }
        if self.moved {
            self.moved = false;
            if let Some(pos) = self.pos {
                out.push(EngineEvent::Position { pos, dur: self.dur });
            }
        }
        if let Some(json) = self.tracks.take() {
            let (video, tracks) = crate::tracks::parse(&json);
            let variants = crate::tracks::hls_variants(&json);
            out.push(EngineEvent::Tracks {
                video,
                tracks,
                variants,
            });
        }
        if self.audio_changed && self.audio.rate > 0 {
            self.audio_changed = false;
            out.push(EngineEvent::AudioInfo(self.audio.clone()));
        }
        out
    }

    fn shutdown(&mut self) {
        if !self.h.is_null() {
            // SAFETY: live handle, not used afterwards.
            unsafe { ffi::mpv_terminate_destroy(self.h) };
            self.h = ptr::null_mut();
        }
        self.hook = None;
        self.video_open = false;
        self.ending.stopped();
    }

    fn release_memory(&mut self) {
        crate::mem::trim();
        // Code the last file needed and the next may not: the GPU driver's
        // and the video decoders' after a video, libmpv's own setup; what
        // plays faults its pages back from the page cache. Not under a
        // video: its decoder and GPU driver run hot, a fault there is a
        // late frame.
        if !self.video_open {
            crate::mem::drop_code();
        }
    }

    fn stream_title(&mut self) -> Option<String> {
        crate::state::title_from(
            self.icy_title.as_deref(),
            self.media_title.as_deref(),
            &self.url,
        )
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        self.shutdown();
    }
}
