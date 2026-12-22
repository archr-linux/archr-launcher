//! The idle screen's host side: the backlight while it shows, and what the
//! Arch Player knows (the weather and the music), asked off the draw
//! thread. The timer and the drawing are archr-ui's (`archr_ui::idle`).
use crate::paths::Paths;
use archr_ui::idle::{Now, Prefs, Timer, View, IMAGES};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// The player's one-line answer (`archr-player --now`): cached weather and
/// a quick question to its daemon, no network.
const PLAYER: &str = "/usr/bin/archr-player";
const NOW_TIMEOUT: Duration = Duration::from_secs(3);
const NOW_LIMIT: u64 = 16 * 1024;
/// Asked again this often while it shows; sooner while music plays, to
/// catch the next song (the position moves on by itself in between).
const NOW_EVERY: Duration = Duration::from_secs(5 * 60);
const NOW_EVERY_PLAYING: Duration = Duration::from_secs(2 * 60);
/// While an answer is on its way, the loop looks this often.
const NOW_POLL_MS: u32 = 100;
/// The backlight archr-levels drives (its first one).
const BACKLIGHT: &str = "/sys/class/backlight";
const LEVELS: &str = "archr-levels";
/// Left while the backlight is down: a launcher that died with it down
/// gives it back at its next start.
const DIMMED: &str = "/run/archr/idle-dimmed";
/// archr-levels' curve: a 2.2 gamma above a legible 5.
const LEVEL_MIN: f64 = 5.;
const GAMMA: f64 = 2.2;

/// The raw backlight value for `level` (5-100) out of `max`, as
/// archr-levels' `set_brightness` computes it.
pub fn raw_level(level: u8, max: u64) -> u64 {
    let level = f64::from(level.clamp(5, 100));
    let x = (level - LEVEL_MIN) / (100. - LEVEL_MIN);
    let raw = (max as f64 * (LEVEL_MIN / 100. + (1. - LEVEL_MIN / 100.) * x.powf(GAMMA))).round();
    (raw as u64).clamp(1, max.max(1))
}

/// The first backlight in name order, as archr-levels picks it.
fn first_backlight(base: &Path) -> Option<PathBuf> {
    let mut names: Vec<_> = fs::read_dir(base)
        .ok()?
        .flatten()
        .map(|e| e.file_name())
        .filter(|n| !n.to_string_lossy().starts_with('.'))
        .collect();
    names.sort();
    names.first().map(|n| base.join(n))
}

/// Writes `level` straight to the backlight: archr-levels keeps (and
/// saves) the user's own level untouched, so nothing of this is saved.
fn write_level(base: &Path, level: u8) -> std::io::Result<()> {
    let dir = first_backlight(base).ok_or(std::io::ErrorKind::NotFound)?;
    let max: u64 = fs::read_to_string(dir.join("max_brightness"))?
        .trim()
        .parse()
        .map_err(|_| std::io::ErrorKind::InvalidData)?;
    if max == 0 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    fs::write(
        dir.join("brightness"),
        format!("{}\n", raw_level(level, max)),
    )
}

enum Job {
    Dim(u8),
    /// Back to the user's level (archr-levels' own, else this one).
    Restore(u8),
}

/// One thread sets the backlight, in the order asked: a restore asked right
/// after a dim always lands last.
struct Backlight {
    tx: Option<Sender<Job>>,
    base: PathBuf,
    marker: PathBuf,
}
impl Backlight {
    fn new(paths: &Paths) -> Self {
        let light = Self {
            tx: None,
            base: paths.at(BACKLIGHT),
            marker: paths.at(DIMMED),
        };
        // Down when a launcher before this one died: archr-levels applies
        // the user's level again (it never knew of the dim).
        if light.marker.exists() {
            let _ = fs::remove_file(&light.marker);
            restore_levels();
        }
        light
    }
    fn send(&mut self, job: Job) {
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = channel::<Job>();
            let (base, marker) = (self.base.clone(), self.marker.clone());
            std::thread::spawn(move || {
                for job in rx {
                    run(&base, &marker, job);
                }
            });
            tx
        });
        let _ = tx.send(job);
    }
}
fn run(base: &Path, marker: &Path, job: Job) {
    match job {
        Job::Dim(level) => {
            if let Some(dir) = marker.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(marker, b"1\n");
            if let Err(error) = write_level(base, level) {
                log::warn!("idle screen: backlight: {error}");
            }
        }
        Job::Restore(level) => {
            if !restore_levels() {
                if let Err(error) = write_level(base, level) {
                    log::warn!("idle screen: backlight: {error}");
                }
            }
            let _ = fs::remove_file(marker);
        }
    }
}
/// `archr-levels brightness restore`: the daemon applies its level again.
fn restore_levels() -> bool {
    let mut command = Command::new(LEVELS);
    command.args(["brightness", "restore"]);
    crate::process::capture(&mut command, NOW_TIMEOUT, &AtomicBool::new(false), 4096)
        .is_ok_and(|out| out.status.success())
}

/// The player's answer, read on a thread of its own.
fn ask_player(player: PathBuf) -> Receiver<Option<Now>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut command = Command::new(&player);
        command.arg("--now");
        let answer = crate::process::capture(
            &mut command,
            NOW_TIMEOUT,
            &AtomicBool::new(false),
            NOW_LIMIT,
        )
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| Now::parse(&String::from_utf8_lossy(&out.stdout), Instant::now()));
        let _ = tx.send(answer);
    });
    rx
}

/// The idle screen while the launcher runs: when it opens, what it shows,
/// and putting the backlight back.
pub struct Idle {
    pub timer: Timer,
    backlight: Backlight,
    player: PathBuf,
    images: [PathBuf; 2],
    asking: Option<Receiver<Option<Now>>>,
    next_ask: Option<Instant>,
    /// The minute last drawn (Unix minutes).
    minute: u64,
    /// The backlight is down (put back on close).
    dimmed: bool,
}
impl Idle {
    pub fn new(paths: &Paths, now: Instant) -> Self {
        Self {
            timer: Timer::new(now),
            backlight: Backlight::new(paths),
            player: paths.at(PLAYER),
            images: IMAGES.map(|p| paths.at(p)),
            asking: None,
            next_ask: None,
            minute: 0,
            dimmed: false,
        }
    }
    /// The user's background image, when it is there.
    pub fn image(&self) -> Option<PathBuf> {
        self.images.iter().find(|p| p.is_file()).cloned()
    }
    /// It opens: the backlight down to the chosen level (never up, when the
    /// user's is lower), the player asked. Returns what to draw first.
    pub fn open(&mut self, prefs: Prefs, user_level: u8, now: Instant, unix: u64) -> View {
        let level = prefs.brightness.min(user_level.max(5));
        if level < user_level {
            self.backlight.send(Job::Dim(level));
        }
        self.dimmed = level < user_level;
        self.minute = unix / 60;
        self.asking = None;
        self.next_ask = prefs.wants_player().then_some(now);
        View {
            prefs,
            picture: match prefs.background {
                archr_ui::idle::Background::Image => self.image(),
                _ => None,
            },
            ..View::default()
        }
    }
    /// It closed: the user's level again.
    pub fn close(&mut self, user_level: u8) {
        if std::mem::take(&mut self.dimmed) {
            self.backlight.send(Job::Restore(user_level.max(5)));
        }
        self.asking = None;
        self.next_ask = None;
    }
    /// Work while it shows; true when `view` changed (a new minute, the
    /// player's answer).
    pub fn poll(&mut self, view: &mut View, now: Instant, unix: u64) -> bool {
        let mut changed = unix / 60 != self.minute;
        self.minute = unix / 60;
        if self.next_ask.is_some_and(|at| now >= at) && self.asking.is_none() {
            self.next_ask = None;
            self.asking = Some(ask_player(self.player.clone()));
        }
        if let Some(rx) = &self.asking {
            match rx.try_recv() {
                Ok(answer) => {
                    let answer = answer.unwrap_or_default();
                    let every = if answer.playing.as_ref().is_some_and(|p| p.running) {
                        NOW_EVERY_PLAYING
                    } else {
                        NOW_EVERY
                    };
                    changed |= view.now != answer;
                    view.now = answer;
                    self.asking = None;
                    self.next_ask = Some(now + every);
                }
                Err(TryRecvError::Disconnected) => {
                    self.asking = None;
                    self.next_ask = Some(now + NOW_EVERY);
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        changed
    }
    /// How long the loop may sleep for it.
    pub fn wait_ms(&self, now: Instant, unix_ms: u64, prefs: &Prefs) -> u32 {
        let mut wait = self.timer.wait_ms(now, unix_ms, prefs);
        if self.timer.shown() {
            if self.asking.is_some() {
                wait = wait.min(NOW_POLL_MS);
            }
            if let Some(at) = self.next_ask {
                wait = wait.min(at.saturating_duration_since(now).as_millis() as u32);
            }
        }
        wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_archr_levels() {
        // archr-levels: lround(max * (0.05 + 0.95 * x^2.2)), at least 1.
        assert_eq!(raw_level(100, 255), 255);
        assert_eq!(raw_level(5, 255), 13);
        assert_eq!(raw_level(10, 255), 13);
        assert_eq!(raw_level(50, 255), 60);
        assert_eq!(raw_level(5, 10), 1);
        assert_eq!(raw_level(0, 255), 13, "never under the legible least");
    }

    #[test]
    fn the_first_backlight_gets_the_level_and_nothing_else_is_touched() {
        let dir = tempfile::tempdir().unwrap();
        for (name, max) in [("panel1", "100"), ("backlight", "255"), (".hidden", "9")] {
            let light = dir.path().join(name);
            fs::create_dir(&light).unwrap();
            fs::write(light.join("max_brightness"), max).unwrap();
            fs::write(light.join("brightness"), "200\n").unwrap();
        }
        write_level(dir.path(), 10).unwrap();
        let read = |n: &str| fs::read_to_string(dir.path().join(n).join("brightness")).unwrap();
        assert_eq!(read("backlight"), "13\n");
        assert_eq!(read("panel1"), "200\n");
        assert!(write_level(&dir.path().join("none"), 10).is_err());
    }

    #[test]
    fn the_dim_leaves_a_mark_that_the_restore_takes_away() {
        let dir = tempfile::tempdir().unwrap();
        let light = dir.path().join("sys/backlight/bl");
        fs::create_dir_all(&light).unwrap();
        fs::write(light.join("max_brightness"), "255").unwrap();
        let marker = dir.path().join("run/idle-dimmed");
        run(&dir.path().join("sys/backlight"), &marker, Job::Dim(10));
        assert!(marker.exists());
        assert_eq!(
            fs::read_to_string(light.join("brightness")).unwrap(),
            "13\n"
        );
        // No archr-levels here: the user's level is written back directly.
        run(&dir.path().join("sys/backlight"), &marker, Job::Restore(50));
        assert!(!marker.exists());
        assert_eq!(
            fs::read_to_string(light.join("brightness")).unwrap(),
            "60\n"
        );
    }

    #[test]
    fn it_dims_only_down_and_asks_the_player_only_for_what_it_shows() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().to_path_buf()));
        let now = Instant::now();
        let mut idle = Idle::new(&paths, now);
        let prefs = Prefs::default();
        idle.open(prefs, 60, now, 0);
        assert!(idle.dimmed);
        idle.close(60);
        assert!(!idle.dimmed);
        // The user's own level is lower than the idle one: left as it is.
        idle.open(prefs, 8, now, 0);
        assert!(!idle.dimmed);
        assert!(idle.next_ask.is_some());
        let quiet = Prefs {
            weather: false,
            music: false,
            ..prefs
        };
        idle.open(quiet, 60, now, 0);
        assert!(idle.next_ask.is_none());
        idle.close(60);
    }

    #[test]
    fn no_player_means_nothing_to_show_and_a_minute_means_a_redraw() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().to_path_buf()));
        let now = Instant::now();
        let mut idle = Idle::new(&paths, now);
        let prefs = Prefs::default();
        let mut view = idle.open(prefs, 60, now, 600);
        idle.timer.ask();
        assert!(idle.timer.open(now, &prefs, true));
        // The player is asked at once; a missing binary answers nothing.
        assert!(!idle.poll(&mut view, now, 600));
        assert!(idle.asking.is_some());
        assert_eq!(idle.wait_ms(now, 600_000, &prefs), NOW_POLL_MS);
        let until = Instant::now() + Duration::from_secs(5);
        while idle.asking.is_some() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
            idle.poll(&mut view, now, 600);
        }
        assert!(idle.asking.is_none());
        assert_eq!(view.now, Now::default());
        // The next question is minutes away; the next minute redraws.
        assert!(idle.wait_ms(now, 600_000, &prefs) > NOW_POLL_MS);
        assert!(!idle.poll(&mut view, now, 659));
        assert!(idle.poll(&mut view, now, 660));
        idle.close(60);
    }
}
