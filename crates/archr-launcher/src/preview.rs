//! The muted preview video of the details screen and of a free screen's
//! `video` element. ffmpeg (already in the image) decodes, scales, crops
//! and paces the clip in its own process; a reader thread keeps only the
//! newest frame, and the draw thread uploads it.
use crate::process;
use archr_ui::layout::ImageFit;
use sdl2::{
    pixels::PixelFormatEnum,
    render::{Texture, TextureCreator},
    video::WindowContext,
};
use std::{
    io::{BufRead, Read},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

/// Resting on the game this long starts the details' video.
pub const DELAY: Duration = Duration::from_secs(1);
const FPS: u32 = 25;

/// What should play: the clip, the frame size, how it fills the frame,
/// the rest before it starts and whether it starts again at its end.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub path: PathBuf,
    pub size: (u32, u32),
    pub fit: ImageFit,
    pub delay: Duration,
    pub repeat: bool,
}
impl Want {
    /// The details' preview: filling the box, after a second, in a loop.
    pub fn details(path: PathBuf, size: (u32, u32)) -> Self {
        Self {
            path,
            size,
            fit: ImageFit::Cover,
            delay: DELAY,
            repeat: true,
        }
    }
    /// A free screen's clip, while videos are on and the screen is shown.
    pub fn scene(clip: Option<&archr_ui::render::Clip>, on: bool) -> Option<Self> {
        let clip = clip.filter(|_| on)?;
        Some(Self {
            path: clip.file.clone(),
            size: clip.size,
            fit: clip.fit,
            delay: clip.delay,
            repeat: clip.repeat,
        })
    }
    /// Bytes a pixel: a contained clip has clear bars around it.
    fn depth(&self) -> usize {
        if self.fit == ImageFit::Contain {
            4
        } else {
            3
        }
    }
}

#[derive(Default)]
struct Slot {
    frame: Vec<u8>,
    /// Frames delivered so far; 0 before the first.
    seq: u64,
    progress: f32,
    /// The reader stopped: ffmpeg failed or ended.
    done: bool,
}

/// ffmpeg's process group while it runs unreaped; 0 before and after.
/// The reader clears it, under the lock, before it reaps the child, so a
/// kill through it never reaches a reused PID.
type Group = Arc<Mutex<i32>>;

/// One running clip. Dropping it kills ffmpeg's group at once, wherever the
/// reader is (even blocked before the first frame); the reader then reaps.
struct Player {
    slot: Arc<Mutex<Slot>>,
    stop: Arc<AtomicBool>,
    group: Group,
}
impl Player {
    fn start(want: Want) -> Self {
        let slot = Arc::new(Mutex::new(Slot::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let group = Group::default();
        let (shared, cancel, pgid) = (slot.clone(), stop.clone(), group.clone());
        let spawned = thread::Builder::new()
            .name("preview".into())
            .spawn(move || {
                let frames = || shared.lock().unwrap_or_else(|e| e.into_inner()).seq;
                loop {
                    let before = frames();
                    let Err(error) = play(&want, &shared, &cancel, &pgid) else {
                        break;
                    };
                    log::warn!("Preview {}: {error}", want.path.display());
                    // ffmpeg died after a second or more of video: play the
                    // clip again after the usual pause. A clip that fails
                    // sooner is given up, so a broken one never loops.
                    if frames() < before + u64::from(FPS) {
                        break;
                    }
                    thread::sleep(DELAY);
                    if cancel.load(Ordering::SeqCst) {
                        break;
                    }
                }
                shared.lock().unwrap_or_else(|e| e.into_inner()).done = true;
            });
        if spawned.is_err() {
            slot.lock().unwrap_or_else(|e| e.into_inner()).done = true;
        }
        Self { slot, stop, group }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let group = *self.group.lock().unwrap_or_else(|e| e.into_inner());
        if group > 0 {
            // SAFETY: plain syscall; the group is live and unreaped (see Group).
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }
}

/// ffmpeg dies with the thread that started them, so a launcher
/// that exits (a game starting) never leaves one behind.
fn die_with_parent(command: &mut Command) {
    // SAFETY: prctl is async-signal-safe; nothing is allocated after fork.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
}

/// Clip length in seconds, from ffmpeg's own header line
/// ("  Duration: 00:00:06.00, ..."); later lines are read and dropped so
/// ffmpeg never blocks on a full pipe.
fn duration(stderr: impl Read, found: &Mutex<Option<f32>>) {
    let mut lines = std::io::BufReader::new(stderr).lines();
    let length = lines.by_ref().map_while(Result::ok).find_map(|line| {
        let time = line.trim().strip_prefix("Duration: ")?.split(',').next()?;
        let mut parts = time.split(':').map(str::parse::<f32>);
        let (h, m, s) = (
            parts.next()?.ok()?,
            parts.next()?.ok()?,
            parts.next()?.ok()?,
        );
        Some(h * 3600. + m * 60. + s).filter(|l| *l > 0.)
    });
    *found.lock().unwrap_or_else(|e| e.into_inner()) = length;
    lines.for_each(drop);
}

fn play(
    want: &Want,
    slot: &Mutex<Slot>,
    stop: &AtomicBool,
    group: &Mutex<i32>,
) -> Result<(), String> {
    let (path, (w, h)) = (&want.path, want.size);
    let filter = match want.fit {
        ImageFit::Cover => format!(
            "fps={FPS},scale={w}:{h}:force_original_aspect_ratio=increase:flags=bilinear,crop={w}:{h}"
        ),
        ImageFit::Contain => format!(
            "fps={FPS},scale={w}:{h}:force_original_aspect_ratio=decrease:flags=bilinear,format=rgba,pad={w}:{h}:-1:-1:color=0x00000000"
        ),
        ImageFit::Stretch => format!("fps={FPS},scale={w}:{h}:flags=bilinear"),
    };
    let format = if want.depth() == 4 { "rgba" } else { "rgb24" };
    let repeat = if want.repeat { "-1" } else { "0" };
    let mut command = Command::new("ffmpeg");
    die_with_parent(&mut command);
    command
        // Info level for the header's duration; -nostats keeps it quiet after.
        .args(["-nostdin", "-hide_banner", "-nostats", "-loglevel", "info"])
        // Only a local MP4 file: no network or other protocol, no demuxer guessing.
        .args(["-protocol_whitelist", "file", "-f", "mp4"])
        // Real time, in a loop or once, one decoding thread: the menus stay first.
        .args(["-re", "-stream_loop", repeat, "-threads", "1", "-i"])
        .arg(path)
        .args(["-an", "-sn", "-dn", "-vf", &filter])
        .args(["-pix_fmt", format, "-f", "rawvideo", "pipe:1"])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = process::spawn(&mut command).map_err(|e| format!("ffmpeg: {e}"))?;
    let mut child = process::Running(child);
    {
        let mut pgid = group.lock().unwrap_or_else(|e| e.into_inner());
        if stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        *pgid = child.0.id() as i32;
    }
    // Cleared before any return reaps the child (Running's drop).
    struct Clear<'a>(&'a Mutex<i32>);
    impl Drop for Clear<'_> {
        fn drop(&mut self) {
            *self.0.lock().unwrap_or_else(|e| e.into_inner()) = 0;
        }
    }
    let clear = Clear(group);
    let mut out = child.0.stdout.take().ok_or("ffmpeg: no output")?;
    let length = Arc::new(Mutex::new(None));
    if let Some(stderr) = child.0.stderr.take() {
        let found = length.clone();
        // Ends with ffmpeg (EOF), so it never outlives the clip.
        let _ = thread::Builder::new()
            .name("preview-log".into())
            .spawn(move || duration(stderr, &found));
    }
    let mut frame = vec![0; w as usize * h as usize * want.depth()];
    // Frames of this run; the slot counts every run's.
    let mut seq = 0u64;
    while !stop.load(Ordering::Relaxed) {
        if let Err(error) = out.read_exact(&mut frame) {
            // Leaving the screen kills ffmpeg mid-frame: not a failure.
            if stop.load(Ordering::SeqCst) {
                break;
            }
            // Wait for its exit without reaping, so a drop meanwhile still
            // reaches the group; then clear it and reap for the status.
            // SAFETY: plain syscall on our own unreaped child.
            unsafe {
                let mut info: libc::siginfo_t = std::mem::zeroed();
                libc::waitid(
                    libc::P_PID,
                    child.0.id(),
                    &mut info,
                    libc::WEXITED | libc::WNOWAIT,
                );
            }
            drop(clear);
            return match child.0.wait() {
                // A clip played once came to its end.
                Ok(status) if status.success() && !want.repeat && seq > 0 => Ok(()),
                Ok(status) => Err(format!("ffmpeg ended after {seq} frames ({status})")),
                Err(_) => Err(format!("ffmpeg: {error}")),
            };
        }
        seq += 1;
        let at = seq as f32 / FPS as f32;
        let mut shared = slot.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::swap(&mut shared.frame, &mut frame);
        if frame.len() != shared.frame.len() {
            frame = vec![0; shared.frame.len()];
        }
        shared.seq += 1;
        let length = *length.lock().unwrap_or_else(|e| e.into_inner());
        shared.progress = length.map_or(0., |l| (at % l) / l);
    }
    drop(clear);
    drop(child);
    Ok(())
}

/// What the details screen shows of the preview, kept across frames.
pub struct Preview<'t> {
    creator: &'t TextureCreator<WindowContext>,
    /// Two textures, drawn in turn: a frame is written into the one the
    /// GPU drew two frames ago, never the one it may still be reading
    /// (the Mali driver then keeps a copy of it, and some copies stay).
    textures: [Option<Texture<'t>>; 2],
    /// The texture holding the newest frame.
    front: usize,
    want: Option<Want>,
    since: Instant,
    player: Option<Player>,
    seen: u64,
    progress: f32,
    /// A clip ffmpeg could not play: its still stays, it is not retried.
    failed: Option<PathBuf>,
    /// The clip asked for, played once, came to its end.
    over: bool,
}
impl<'t> Preview<'t> {
    pub fn new(creator: &'t TextureCreator<WindowContext>) -> Self {
        Self {
            creator,
            textures: [None, None],
            front: 0,
            want: None,
            since: Instant::now(),
            player: None,
            seen: 0,
            progress: 0.,
            failed: None,
            over: false,
        }
    }
    /// Follow what should play now; true when the picture changed.
    pub fn poll(&mut self, want: Option<Want>, now: Instant) -> bool {
        let mut changed = false;
        if want != self.want {
            changed = self.seen > 0;
            self.player = None;
            self.seen = 0;
            self.want = want;
            self.since = now;
            self.over = false;
        }
        let Some(want) = &self.want else {
            return changed;
        };
        let (path, (w, h)) = (&want.path, &want.size);
        if self.player.is_none() {
            if self.waiting() || now < self.since + want.delay {
                return changed;
            }
            self.player = Some(Player::start(want.clone()));
        }
        let Some(player) = &self.player else {
            return changed;
        };
        let slot = player.slot.lock().unwrap_or_else(|e| e.into_inner());
        if slot.done {
            drop(slot);
            if want.repeat {
                self.failed = Some(path.clone());
            } else {
                self.over = true;
            }
            self.player = None;
            return std::mem::take(&mut self.seen) > 0 || changed;
        }
        if slot.seq == self.seen {
            return changed;
        }
        let format = if want.depth() == 4 {
            PixelFormatEnum::RGBA32
        } else {
            PixelFormatEnum::RGB24
        };
        let back = 1 - self.front;
        let fits = self.textures[back].as_ref().is_some_and(|t| {
            let q = t.query();
            (q.width, q.height, q.format) == (*w, *h, format)
        });
        if !fits {
            self.textures[back] = self
                .creator
                .create_texture_streaming(format, *w, *h)
                .map_err(|e| log::warn!("Preview texture: {e}"))
                .ok();
            if let Some(texture) = &mut self.textures[back] {
                archr_ui::blackbox::count(texture);
                // Clear bars, and a theme's opacity.
                texture.set_blend_mode(sdl2::render::BlendMode::Blend);
            }
        }
        let Some(texture) = self.textures[back].as_mut() else {
            return changed;
        };
        if let Err(error) = texture.update(None, &slot.frame, *w as usize * want.depth()) {
            log::warn!("Preview frame: {error}");
            return changed;
        }
        self.front = back;
        self.seen = slot.seq;
        self.progress = slot.progress;
        true
    }
    /// Stop now, before the launcher hands the screen to a game.
    pub fn stop(&mut self) {
        self.poll(None, Instant::now());
    }
    /// The newest frame and the clip's progress, once one arrived.
    pub fn frame(&self) -> Option<(&Texture<'t>, f32)> {
        (self.seen > 0)
            .then_some(self.textures[self.front].as_ref())
            .flatten()
            .map(|t| (t, self.progress))
    }
    /// The clip the frame is of.
    pub fn file(&self) -> Option<&Path> {
        self.frame()?;
        self.want.as_ref().map(|w| w.path.as_path())
    }
    /// "playing 640x480 frames 812" or "off" (the black box's).
    pub fn stats(&self) -> String {
        let Some(want) = &self.want else {
            return "off".into();
        };
        let (w, h) = want.size;
        let state = match (&self.player, self.waiting()) {
            (Some(_), _) => "playing",
            (None, true) => "ended",
            (None, false) => "waiting",
        };
        let frame = self.player.as_ref().map_or(0, |p| {
            p.slot
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .frame
                .capacity()
        });
        format!("{state} {w}x{h} frames {} buf {}K", self.seen, frame >> 10)
    }
    /// The clip asked for will not start again: it failed, or played once.
    fn waiting(&self) -> bool {
        self.over || self.failed.as_ref() == self.want.as_ref().map(|w| &w.path)
    }
    /// ffmpeg runs: decoding, or about to.
    pub fn playing(&self) -> bool {
        self.player.is_some()
    }
    /// How long the loop may sleep before the preview needs it again.
    pub fn wait_ms(&self, now: Instant) -> u32 {
        match (&self.want, &self.player) {
            (Some(_), Some(_)) => 1000 / FPS / 2,
            (Some(want), None) if !self.waiting() => {
                (self.since + want.delay)
                    .saturating_duration_since(now)
                    .as_millis() as u32
                    + 1
            }
            _ => u32::MAX,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-second clip, when this machine has ffmpeg (the device does).
    fn clip(dir: &Path) -> Option<PathBuf> {
        let path = dir.join("Clip.mp4");
        let made = Command::new("ffmpeg")
            .args(["-loglevel", "error", "-f", "lavfi", "-i"])
            .args(["testsrc=size=160x120:rate=25", "-t", "1", "-c:v", "mpeg4"])
            .arg(&path)
            .status()
            .is_ok_and(|status| status.success());
        made.then_some(path)
    }

    fn scene(path: PathBuf, fit: ImageFit, delay: u64, repeat: bool) -> Want {
        Want {
            path,
            size: (80, 30),
            fit,
            delay: Duration::from_millis(delay),
            repeat,
        }
    }

    #[test]
    fn a_free_screens_clip_plays_only_with_videos_on() {
        let clip = archr_ui::render::Clip {
            file: "/c.mp4".into(),
            size: (320, 240),
            fit: ImageFit::Stretch,
            delay: Duration::from_millis(1500),
            repeat: false,
        };
        assert_eq!(Want::scene(Some(&clip), false), None);
        assert_eq!(Want::scene(None, true), None);
        let want = Want::scene(Some(&clip), true).unwrap();
        assert_eq!(
            want,
            Want {
                path: "/c.mp4".into(),
                size: (320, 240),
                fit: ImageFit::Stretch,
                delay: Duration::from_millis(1500),
                repeat: false,
            }
        );
    }

    #[test]
    fn a_contained_clip_comes_with_clear_bars() {
        let dir = tempfile::tempdir().unwrap();
        let Some(path) = clip(dir.path()) else {
            eprintln!("ffmpeg missing: preview test skipped");
            return;
        };
        // 4:3 in a 8:3 box: bars on the left and right.
        let player = Player::start(scene(path, ImageFit::Contain, 0, true));
        let deadline = Instant::now() + Duration::from_secs(10);
        let frame = loop {
            let slot = player.slot.lock().unwrap();
            assert!(!slot.done, "ffmpeg stopped before a frame");
            if slot.seq >= 1 {
                break slot.frame.clone();
            }
            drop(slot);
            assert!(Instant::now() < deadline, "no frames");
            thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(frame.len(), 80 * 30 * 4);
        let alpha = |x: usize, y: usize| frame[(y * 80 + x) * 4 + 3];
        assert_eq!(alpha(2, 15), 0);
        assert_eq!(alpha(77, 15), 0);
        assert_eq!(alpha(40, 15), 255);
    }

    /// The preview on a hidden SDL window: the rest before a clip starts,
    /// a new item stopping the old clip at once, a clip played once
    /// ending in its still, and stop.
    #[test]
    fn the_preview_waits_follows_the_item_and_ends_a_clip_played_once() {
        let dir = tempfile::tempdir().unwrap();
        let Some(path) = clip(dir.path()) else {
            eprintln!("ffmpeg missing: preview test skipped");
            return;
        };
        // SDL is one per process: the audio tests' turn.
        let _sdl = crate::audio::tests::mixer_lock();
        std::env::set_var("SDL_VIDEODRIVER", "offscreen");
        let sdl = sdl2::init().unwrap();
        let window = sdl
            .video()
            .unwrap()
            .window("t", 64, 64)
            .hidden()
            .build()
            .unwrap();
        let canvas = window.into_canvas().software().build().unwrap();
        let creator = canvas.texture_creator();
        let mut preview = Preview::new(&creator);
        let start = Instant::now();
        let want = scene(path.clone(), ImageFit::Cover, 400, true);
        preview.poll(Some(want.clone()), start);
        preview.poll(Some(want.clone()), start + Duration::from_millis(200));
        assert!(!preview.playing(), "started before its rest");
        let wait = preview.wait_ms(start + Duration::from_millis(200));
        assert!((190..=210).contains(&wait), "{wait}");
        // Frames come, from this clip.
        let first = |preview: &mut Preview, want: &Want| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while preview.frame().is_none() {
                assert!(Instant::now() < deadline, "no frames");
                preview.poll(Some(want.clone()), Instant::now() + Duration::from_secs(1));
                thread::sleep(Duration::from_millis(10));
            }
        };
        first(&mut preview, &want);
        assert!(preview.playing());
        assert_eq!(preview.file(), Some(path.as_path()));
        // Another item: the frame goes and ffmpeg with it, before its rest.
        let other = dir.path().join("Other.mp4");
        std::fs::copy(&path, &other).unwrap();
        let next = scene(other.clone(), ImageFit::Cover, 400, false);
        assert!(preview.poll(Some(next.clone()), Instant::now()));
        assert!(preview.frame().is_none() && !preview.playing());
        assert_eq!(preview.file(), None);
        // Played once (one second), it ends in the still, and stays there.
        first(&mut preview, &next);
        assert_eq!(preview.file(), Some(other.as_path()));
        let deadline = Instant::now() + Duration::from_secs(10);
        while preview.frame().is_some() {
            assert!(Instant::now() < deadline, "the clip never ended");
            preview.poll(Some(next.clone()), Instant::now());
            thread::sleep(Duration::from_millis(20));
        }
        preview.poll(Some(next.clone()), Instant::now() + Duration::from_secs(5));
        assert!(!preview.playing(), "a clip played once started again");
        assert_eq!(preview.wait_ms(Instant::now()), u32::MAX);
        // Coming back to it plays it again; leaving stops it.
        preview.poll(Some(want.clone()), Instant::now());
        preview.poll(Some(next.clone()), Instant::now());
        first(&mut preview, &next);
        preview.stop();
        assert!(preview.frame().is_none() && !preview.playing());
    }

    #[test]
    fn frames_arrive_at_the_box_size_with_progress_and_stop_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let Some(path) = clip(dir.path()) else {
            eprintln!("ffmpeg missing: preview test skipped");
            return;
        };
        let player = Player::start(Want::details(path, (40, 30)));
        let deadline = Instant::now() + Duration::from_secs(10);
        let (frame, progress) = loop {
            let slot = player.slot.lock().unwrap();
            assert!(!slot.done, "ffmpeg stopped before a frame");
            if slot.seq >= 3 {
                break (slot.frame.len(), slot.progress);
            }
            drop(slot);
            assert!(Instant::now() < deadline, "no frames");
            thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(frame, 40 * 30 * 3);
        assert!(progress > 0. && progress < 1., "{progress}");
        let slot = player.slot.clone();
        drop(player);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !slot.lock().unwrap().done {
            assert!(Instant::now() < deadline, "reader kept running");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Plays `clip` on a helper thread until frames flow, then hands
    /// over ffmpeg's group and the stop flag.
    fn playing(clip: PathBuf) -> (thread::JoinHandle<Result<(), String>>, i32, Arc<AtomicBool>) {
        let slot = Arc::new(Mutex::new(Slot::default()));
        let (stop, group) = (Arc::new(AtomicBool::new(false)), Group::default());
        let (s, st, g) = (slot.clone(), stop.clone(), group.clone());
        let reader = thread::spawn(move || play(&Want::details(clip, (40, 30)), &s, &st, &g));
        let deadline = Instant::now() + Duration::from_secs(10);
        while slot.lock().unwrap().seq < 3 {
            assert!(Instant::now() < deadline, "no frames");
            thread::sleep(Duration::from_millis(20));
        }
        let pgid = *group.lock().unwrap();
        (reader, pgid, stop)
    }

    #[test]
    fn leaving_the_screen_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let Some(path) = clip(dir.path()) else {
            eprintln!("ffmpeg missing: preview test skipped");
            return;
        };
        // What Player's drop does: stop, then kill the group mid-frame.
        let (reader, pgid, stop) = playing(path);
        stop.store(true, Ordering::SeqCst);
        // SAFETY: the group is live; the reader has not reaped it.
        unsafe { libc::kill(-pgid, libc::SIGKILL) };
        assert_eq!(reader.join().unwrap(), Ok(()));
    }

    #[test]
    fn ffmpeg_dying_mid_clip_says_how() {
        let dir = tempfile::tempdir().unwrap();
        let Some(path) = clip(dir.path()) else {
            eprintln!("ffmpeg missing: preview test skipped");
            return;
        };
        let (reader, pgid, _stop) = playing(path);
        // SAFETY: as above.
        unsafe { libc::kill(-pgid, libc::SIGKILL) };
        let error = reader.join().unwrap().unwrap_err();
        assert!(error.contains("signal: 9"), "{error}");
    }

    #[test]
    fn a_clip_whose_ffmpeg_dies_mid_play_plays_again() {
        let dir = tempfile::tempdir().unwrap();
        let Some(path) = clip(dir.path()) else {
            eprintln!("ffmpeg missing: preview test skipped");
            return;
        };
        let player = Player::start(Want::details(path, (40, 30)));
        let wait = |what: &str, done: &dyn Fn(&Slot, i32) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let group = *player.group.lock().unwrap();
                let slot = player.slot.lock().unwrap();
                assert!(!slot.done, "gave up while {what}");
                if done(&slot, group) {
                    return (slot.seq, group);
                }
                drop(slot);
                assert!(Instant::now() < deadline, "{what}");
                thread::sleep(Duration::from_millis(20));
            }
        };
        let (seen, first) = wait("playing", &|s, g| s.seq > u64::from(FPS) && g > 0);
        // SAFETY: the group is live; the reader has not reaped it.
        unsafe { libc::kill(-first, libc::SIGKILL) };
        let (_, second) = wait("restarting", &|s, g| {
            s.seq > seen + 3 && g > 0 && g != first
        });
        assert_ne!(second, first);
    }

    #[test]
    fn dropping_the_player_kills_ffmpeg_blocked_before_its_first_frame() {
        if Command::new("ffmpeg").arg("-version").output().is_err() {
            eprintln!("ffmpeg missing: preview test skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("Waiting.mp4");
        let name = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        // No writer ever comes: ffmpeg waits in open(), no frame arrives.
        let player = Player::start(Want::details(fifo, (40, 30)));
        let deadline = Instant::now() + Duration::from_secs(10);
        let pid = loop {
            let pid = *player.group.lock().unwrap();
            if pid > 0 {
                break pid;
            }
            assert!(Instant::now() < deadline, "ffmpeg never started");
            thread::sleep(Duration::from_millis(10));
        };
        let slot = player.slot.clone();
        drop(player);
        let deadline = Instant::now() + Duration::from_secs(5);
        // SAFETY: signal 0 only checks that the process exists.
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(
                Instant::now() < deadline,
                "ffmpeg {pid} outlived its player"
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(slot.lock().unwrap().seq, 0);
    }

    #[test]
    fn a_clip_ffmpeg_cannot_read_ends_without_frames() {
        let dir = tempfile::tempdir().unwrap();
        // A playlist named .mp4 would make ffmpeg fetch its URL: it is read
        // as MP4 only, and refused.
        let playlist = b"#EXTM3U\n#EXTINF:1,\nhttp://127.0.0.1:9/clip.ts\n";
        for (name, bytes) in [("Broken.mp4", &b"not a video"[..]), ("List.mp4", playlist)] {
            check_no_frames(dir.path(), name, bytes);
        }
    }

    fn check_no_frames(dir: &Path, name: &str, bytes: &[u8]) {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        let player = Player::start(Want::details(path, (40, 30)));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !player.slot.lock().unwrap().done {
            assert!(Instant::now() < deadline, "reader kept running");
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(player.slot.lock().unwrap().seq, 0);
    }
}
