//! The daemon's state machine over an `Engine`: queue, ownership, resume
//! saves, sleep timer and idle release. No I/O of its own besides the
//! resume file; `server` drives it.

use crate::engine::{Engine, EngineEvent, OverlaySpec};
use crate::queue::Queue;
use crate::resume::ResumeStore;
use crate::sleep::Sleep;
use archr_player_proto::{Command, Event, Kind, Reply, SleepAction, Snapshot};
use std::time::{Duration, Instant};

/// A connection to the daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClientId(pub u64);

pub trait Power {
    fn power_off(&mut self);
    /// Sets the backlight to `level` % (the app's pocket mode left it
    /// down when it went). Nothing by default.
    fn backlight(&mut self, _level: u8) {}
}

/// `systemctl poweroff`; the backlight through `archr-levels`.
pub struct Systemctl;
impl Power for Systemctl {
    fn power_off(&mut self) {
        if let Err(e) = std::process::Command::new("systemctl")
            .arg("poweroff")
            .status()
        {
            log::error!("poweroff: {e}");
        }
    }

    fn backlight(&mut self, level: u8) {
        let status = std::process::Command::new("archr-levels")
            .args(["brightness", &level.to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .status();
        match status {
            Ok(s) if s.success() => log::info!("pocket: backlight set back to {level} %"),
            Ok(s) => log::error!("archr-levels brightness {level}: {s}"),
            Err(e) => log::error!("archr-levels: {e}"),
        }
    }
}

/// The lowest level set back after the pocket mode: archr-levels'
/// legible minimum (the app's BRIGHTNESS_MIN).
pub const BACKLIGHT_MIN: u8 = 10;

const SAVE_EVERY: Duration = Duration::from_secs(10);
const IDLE_RELEASE: Duration = Duration::from_secs(120);
/// After a file closes, how long before its memory is given back: mpv
/// frees the old file's buffers on its own threads after the switch, and
/// the next file is playing steadily by then (a video starts in ~2.5 s on
/// the RK3326; a release inside that start cost it ~100 ms on .14).
const RELEASE_AFTER: Duration = Duration::from_secs(5);
/// At most 4 position events per second.
const POS_EVERY: Duration = Duration::from_millis(250);
pub const SPEED_MIN: f32 = 0.5;
pub const SPEED_MAX: f32 = 2.0;

pub struct Player<E: Engine, P: Power> {
    engine: E,
    power: P,
    resume: ResumeStore,
    sleep: Sleep,
    queue: Option<Queue>,
    snap: Snapshot,
    /// The client that loaded the video or stream; music has none.
    owner: Option<ClientId>,
    /// "Apagar tela": the client that turned the backlight down and the
    /// level to set back if it goes without waking the screen (killed,
    /// crashed: the kernel closes its socket however it died).
    pocket: Option<(ClientId, u8)>,
    /// A file is open in the engine (playing or paused).
    open: bool,
    /// The engine's backend is alive (released after IDLE_RELEASE stopped).
    live: bool,
    stopped_at: Option<Instant>,
    last_save: Instant,
    /// The position moved since the last resume save.
    dirty: bool,
    last_pos_event: Option<Instant>,
    /// When to give back what the last closed file left (follow-up n).
    release_at: Option<Instant>,
    /// A State event is due.
    changed: bool,
    pending: Vec<Event>,
    seed: u64,
}

impl<E: Engine, P: Power> Player<E, P> {
    pub fn new(engine: E, power: P, resume: ResumeStore, now: Instant) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Player {
            engine,
            power,
            resume,
            sleep: Sleep::default(),
            queue: None,
            snap: Snapshot::default(),
            owner: None,
            pocket: None,
            open: false,
            live: false,
            stopped_at: Some(now),
            last_save: now,
            dirty: false,
            last_pos_event: None,
            release_at: None,
            changed: false,
            pending: Vec::new(),
            seed,
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snap
    }

    /// The reply carries id 0; the server puts the request's id in.
    pub fn handle(&mut self, client: ClientId, cmd: Command, now: Instant) -> Reply {
        match cmd {
            Command::GetState => {
                return Reply::State {
                    id: 0,
                    state: self.snap.clone(),
                }
            }
            Command::Subscribe => return Reply::Ok { id: 0 },
            Command::Pocket { level } => {
                self.pocket = level.map(|l| (client, l.clamp(BACKLIGHT_MIN, 100)));
                return Reply::Ok { id: 0 };
            }
            _ => {}
        }
        self.changed = true;
        match self.apply(client, cmd, now) {
            Ok(()) => Reply::Ok { id: 0 },
            Err(error) => Reply::Err { id: 0, error },
        }
    }

    fn apply(&mut self, client: ClientId, cmd: Command, now: Instant) -> Result<(), String> {
        match cmd {
            Command::Load {
                kind,
                items,
                start,
                at,
                lang,
            } => {
                if items.is_empty() {
                    return Err("nothing to play".into());
                }
                if let Some(langs) = lang.as_deref().and_then(crate::tracks::sub_langs) {
                    self.engine.set_sub_langs(&langs);
                }
                if self.open {
                    self.save_resume(now);
                }
                self.halt(now);
                self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let q = Queue::new(items, start, self.seed);
                let at = match (at, kind) {
                    (Some(at), _) => at,
                    (None, Kind::Video) => q
                        .current()
                        .and_then(|(_, it)| self.resume.video_at(&it.path))
                        .unwrap_or(0.0),
                    (None, _) => 0.0,
                };
                self.snap.queue_len = q.items().len();
                self.queue = Some(q);
                self.snap.kind = Some(kind);
                self.owner = (kind != Kind::Music).then_some(client);
                self.open_current(at, now);
                self.queue_event();
            }
            Command::Play => {
                if self.open {
                    self.engine.set_pause(false);
                    self.snap.playing = true;
                } else if self.queue.is_some() {
                    self.open_current(self.snap.pos, now);
                } else {
                    return Err("nothing loaded".into());
                }
            }
            Command::Pause => self.pause(),
            Command::Toggle => {
                if self.snap.playing {
                    self.pause();
                } else {
                    return self.apply(client, Command::Play, now);
                }
            }
            Command::Stop => {
                self.save_resume(now);
                self.halt(now);
                self.owner = None;
            }
            Command::Seek { secs, relative } => {
                if self.open {
                    self.engine.seek(secs, relative);
                }
            }
            Command::Next => {
                let (repeat, shuffle) = (self.snap.repeat, self.snap.shuffle);
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                q.advance(repeat, shuffle, true).ok_or("end of queue")?;
                self.open_current(0.0, now);
            }
            Command::Prev => {
                let shuffle = self.snap.shuffle;
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                q.back(shuffle).ok_or("start of queue")?;
                self.open_current(0.0, now);
            }
            Command::Jump { index } => {
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                q.jump(index).ok_or("no such item")?;
                self.open_current(0.0, now);
            }
            Command::QueueAdd { items } => {
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                if !items.is_empty() && q.add(items) == 0 {
                    return Err("queue full".into());
                }
                self.snap.queue_len = q.items().len();
                self.queue_event();
            }
            Command::QueueRemove { index } => {
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                let was_current = q.current().map(|(i, _)| i) == Some(index);
                if !q.remove(index) {
                    return Err("no such item".into());
                }
                self.snap.queue_len = q.items().len();
                if let Some((i, _)) = q.current() {
                    self.snap.index = i;
                }
                if was_current && self.open {
                    self.open_current(0.0, now);
                }
                self.queue_event();
            }
            Command::QueueMove { from, to } => {
                let q = self.queue.as_mut().ok_or("nothing loaded")?;
                if !q.move_item(from, to) {
                    return Err("no such item".into());
                }
                if let Some((i, _)) = q.current() {
                    self.snap.index = i;
                }
                self.queue_event();
            }
            Command::SetVolume { percent } => {
                let v = percent.min(100);
                self.engine.set_volume(v);
                self.snap.volume = v;
            }
            Command::SetShuffle { on } => self.snap.shuffle = on,
            Command::SetRepeat { mode } => self.snap.repeat = mode,
            Command::SetSpeed { speed } => {
                if !(SPEED_MIN..=SPEED_MAX).contains(&speed) {
                    return Err(format!("speed must be {SPEED_MIN} to {SPEED_MAX}"));
                }
                self.engine.set_speed(speed);
                self.snap.speed = speed;
            }
            Command::SetEq { preset } => {
                let filter = crate::eq::filter(&preset)
                    .ok_or_else(|| format!("unknown equalizer preset {preset:?}"))?;
                self.engine.set_af("eq", filter.as_deref());
                self.snap.eq = preset;
            }
            Command::SetSleep { minutes, action } => {
                self.sleep.set(minutes, action, now)?;
                self.snap.sleep_left = self.sleep.left(now);
            }
            Command::SetAspect { aspect } => self.engine.set_aspect(aspect),
            Command::CycleTrack { track } => self.engine.cycle(track),
            Command::SetTrack { track, track_id } => self.engine.set_track(track, track_id),
            Command::AbLoop => self.engine.ab_loop(),
            Command::Overlay {
                path,
                x,
                y,
                w,
                h,
                stride,
            } => self.engine.overlay(Some(&OverlaySpec {
                path,
                x,
                y,
                w,
                h,
                stride,
            })),
            Command::OverlayClear => self.engine.overlay(None),
            // Answered in handle(): nothing a client sees changes.
            Command::Pocket { .. } | Command::GetState | Command::Subscribe => {}
        }
        Ok(())
    }

    /// Engine events, the sleep timer, resume saves and idle release.
    pub fn tick(&mut self, now: Instant) -> Vec<Event> {
        for ev in self.engine.poll(Duration::ZERO) {
            match ev {
                EngineEvent::Position { pos, dur } => {
                    if pos != self.snap.pos || dur != self.snap.dur {
                        self.snap.pos = pos;
                        self.snap.dur = dur;
                        self.dirty = true;
                        if self
                            .last_pos_event
                            .is_none_or(|t| now.duration_since(t) >= POS_EVERY)
                        {
                            self.last_pos_event = Some(now);
                            self.pending.push(Event::Position { pos, dur });
                        }
                    }
                }
                EngineEvent::AudioInfo(a) => {
                    self.snap.audio = Some(a);
                    self.changed = true;
                }
                EngineEvent::Tracks { video, tracks } => {
                    if self.snap.video != video || self.snap.tracks != tracks {
                        self.snap.video = video;
                        self.snap.tracks = tracks;
                        self.changed = true;
                    }
                }
                EngineEvent::EndOfFile { error } => self.end_of_file(error, now),
                EngineEvent::Idle => {}
            }
        }
        if let Some(action) = self.sleep.due(now) {
            self.save_resume(now);
            match action {
                SleepAction::Pause => self.pause(),
                SleepAction::PowerOff => {
                    self.halt(now);
                    self.power.power_off();
                }
            }
            self.changed = true;
        }
        let left = self.sleep.left(now);
        if left != self.snap.sleep_left {
            self.snap.sleep_left = left;
            self.changed = true;
        }
        if self.open && self.dirty && now.duration_since(self.last_save) >= SAVE_EVERY {
            self.save_resume(now);
        }
        if self.live
            && !self.open
            && self
                .stopped_at
                .is_some_and(|t| now.duration_since(t) >= IDLE_RELEASE)
        {
            self.engine.shutdown();
            self.live = false;
            self.release_at = None;
            self.engine.release_memory();
        }
        if self.release_at.is_some_and(|t| now >= t) {
            self.release_at = None;
            self.engine.release_memory();
        }
        if self.changed {
            self.changed = false;
            self.pending.push(Event::State(self.snap.clone()));
        }
        std::mem::take(&mut self.pending)
    }

    /// The client went away: a video or stream it owned stops.
    pub fn client_gone(&mut self, client: ClientId) -> Vec<Event> {
        if let Some((_, level)) = self.pocket.filter(|(c, _)| *c == client) {
            self.pocket = None;
            self.power.backlight(level);
        }
        if self.owner == Some(client) {
            self.owner = None;
            self.save_resume(Instant::now());
            self.halt(Instant::now());
            self.changed = true;
            self.pending.push(Event::State(self.snap.clone()));
            self.changed = false;
        }
        std::mem::take(&mut self.pending)
    }

    fn end_of_file(&mut self, error: Option<String>, now: Instant) {
        let (repeat, shuffle) = (self.snap.repeat, self.snap.shuffle);
        self.changed = true;
        let Some(q) = self.queue.as_mut() else {
            return;
        };
        if let Some(error) = error {
            let message = match q.current() {
                Some((i, item)) => {
                    let m = format!("{}: {error}", item.path);
                    q.mark_missing(i);
                    m
                }
                None => error,
            };
            self.pending.push(Event::Error { message });
        } else if let (Some(item), Some(Kind::Video)) = (&self.snap.item, self.snap.kind) {
            // Watched to the end: its saved position is dropped (>= 95 %).
            let end = self.snap.dur.unwrap_or(0.0);
            self.resume.record(item, Kind::Video, end, self.snap.dur);
        }
        if q.advance(repeat, shuffle, false).is_some() {
            self.open_current(0.0, now);
        } else {
            self.halt(now);
            self.pending.push(Event::Ended);
        }
    }

    /// Opens the queue's current item; items that fail are marked missing,
    /// reported, and skipped.
    fn open_current(&mut self, mut at: f64, now: Instant) {
        let (repeat, shuffle) = (self.snap.repeat, self.snap.shuffle);
        let kind = self.snap.kind.unwrap_or(Kind::Music);
        loop {
            let Some(q) = self.queue.as_mut() else {
                return self.halt(now);
            };
            let Some((i, item)) = q.current() else {
                return self.halt(now);
            };
            self.live = true;
            match self.engine.open(item, kind, at) {
                Ok(()) => {
                    self.open = true;
                    self.stopped_at = None;
                    self.release_at = Some(now + RELEASE_AFTER);
                    self.snap.playing = true;
                    self.snap.stopped = false;
                    self.snap.index = i;
                    self.snap.item = Some(item.clone());
                    self.snap.pos = at;
                    self.snap.dur = None;
                    self.snap.audio = None;
                    self.snap.video = None;
                    self.snap.tracks.clear();
                    self.changed = true;
                    return;
                }
                Err(message) => {
                    self.pending.push(Event::Error { message });
                    q.mark_missing(i);
                    // by_user: repeat-one must not retry the missing item.
                    if q.advance(repeat, shuffle, true).is_none() {
                        // Nothing left to play: the app leaves the video
                        // (F080) as at the end of the queue.
                        self.halt(now);
                        self.pending.push(Event::Ended);
                        return;
                    }
                    at = 0.0;
                }
            }
        }
    }

    fn pause(&mut self) {
        if self.open {
            self.engine.set_pause(true);
        }
        self.snap.playing = false;
    }

    /// Nothing open any more (stopped, queue over, owner gone).
    fn halt(&mut self, now: Instant) {
        if self.open {
            self.engine.stop();
            self.open = false;
            self.release_at = Some(now + RELEASE_AFTER);
        }
        if self.stopped_at.is_none() {
            self.stopped_at = Some(now);
        }
        self.snap.playing = false;
        self.snap.stopped = true;
        self.changed = true;
    }

    fn save_resume(&mut self, now: Instant) {
        self.last_save = now;
        self.dirty = false;
        if let (Some(item), Some(kind)) = (&self.snap.item, self.snap.kind) {
            self.resume.record(item, kind, self.snap.pos, self.snap.dur);
            if let Err(e) = self.resume.save() {
                log::warn!("resume save: {e}");
            }
        }
    }

    fn queue_event(&mut self) {
        if let Some(q) = &self.queue {
            self.pending.push(Event::Queue {
                items: q.items().to_vec(),
                index: self.snap.index,
            });
        }
    }
}
