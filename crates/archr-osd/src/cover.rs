//! The cover of what plays, for the mini-player card (S24a). archr-osd
//! links no picture decoder or tag reader: `archr-player --thumb` (the
//! app's own cover finder: side-car pictures, then the embedded one, with
//! its caps) decodes the cover once per track at the card's size and
//! writes a small PNG, which is read here with tiny-skia. Only that
//! thumbnail is kept, one at a time; the helper runs at a low priority,
//! only while the card is open, and is killed after `TIMEOUT`. Spotify's
//! covers (s35) come the same way through `archr-player --thumb-url`.
use resvg::tiny_skia as sk;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A helper that has not answered by then is killed (no cover).
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// The largest side asked for (1024x768's card is 288 px).
pub const MAX_SIDE: u32 = 512;

/// A decoded thumbnail; equal when it is the same one.
#[derive(Clone)]
pub struct Cover {
    id: u64,
    pub path: String,
    pub pixmap: Rc<sk::Pixmap>,
}

impl Cover {
    #[cfg(test)]
    pub fn test(pixmap: sk::Pixmap) -> Self {
        Self {
            id: u64::MAX,
            path: String::new(),
            pixmap: Rc::new(pixmap),
        }
    }
}

impl PartialEq for Cover {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for Cover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Cover({}, {}x{})",
            self.id,
            self.pixmap.width(),
            self.pixmap.height()
        )
    }
}

struct Running {
    child: Child,
    path: String,
    side: u32,
    started: Instant,
}

/// Asks the helper for covers and keeps the last one.
pub struct Thumbs {
    program: PathBuf,
    out: PathBuf,
    /// The last track and side asked for, done or failed: never twice.
    asked: Option<(String, u32)>,
    running: Option<Running>,
    done: Option<Cover>,
    next_id: u64,
}

impl Thumbs {
    pub fn new(program: PathBuf, dir: &Path) -> Self {
        let out = dir.join(format!("archr-osd-cover-{}.png", std::process::id()));
        Self {
            program,
            out,
            asked: None,
            running: None,
            done: None,
            next_id: 1,
        }
    }

    /// `archr-player` on the PATH, writing in `$XDG_RUNTIME_DIR` (else /tmp).
    pub fn system() -> Self {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|d| d.is_absolute())
            .unwrap_or_else(std::env::temp_dir);
        Self::new(PathBuf::from("archr-player"), &dir)
    }

    /// Asks for the cover of `path` at most `side` px a side, unless it
    /// was asked already. Only local files have covers.
    pub fn want(&mut self, path: &str, side: u32) {
        if path.starts_with('/') {
            self.ask(path, side, "--thumb", path);
        }
    }

    /// Asks for Spotify's cover at `url` (`archr-player --thumb-url`, which
    /// fetches only from Spotify's cover hosts) as the cover of `key`, the
    /// track, unless it was asked already. Only https URLs are asked.
    pub fn want_url(&mut self, key: &str, url: &str, side: u32) {
        if url.starts_with("https://") && !key.is_empty() {
            self.ask(key, side, "--thumb-url", url);
        }
    }

    fn ask(&mut self, key: &str, side: u32, flag: &str, source: &str) {
        let side = side.clamp(1, MAX_SIDE);
        if self
            .asked
            .as_ref()
            .is_some_and(|(p, s)| p == key && *s == side)
        {
            return;
        }
        self.stop();
        self.asked = Some((key.to_owned(), side));
        let _ = std::fs::remove_file(&self.out);
        let spawned = Command::new(&self.program)
            .arg(flag)
            .arg(source)
            .arg("--side")
            .arg(side.to_string())
            .arg("--out")
            .arg(&self.out)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => {
                // Below the game: the picture can wait.
                // SAFETY: plain syscall on the child's pid.
                unsafe {
                    libc::setpriority(libc::PRIO_PROCESS, child.id(), 10);
                }
                self.running = Some(Running {
                    child,
                    path: key.to_owned(),
                    side,
                    started: Instant::now(),
                });
            }
            Err(e) => eprintln!("archr-osd: cover: {}: {e}", self.program.display()),
        }
    }

    /// Whether a helper is running.
    pub fn pending(&self) -> bool {
        self.running.is_some()
    }

    /// Collects a finished (or late) helper; true when a cover arrived.
    pub fn poll(&mut self, now: Instant) -> bool {
        let Some(run) = &mut self.running else {
            return false;
        };
        let status = match run.child.try_wait() {
            Ok(Some(status)) => status,
            Ok(None) if now.saturating_duration_since(run.started) < TIMEOUT => return false,
            Ok(None) | Err(_) => {
                // Given up on: not asked again for this track.
                self.kill();
                return false;
            }
        };
        let Some(run) = self.running.take() else {
            return false;
        };
        let pixmap = status.success().then(|| self.load(run.side)).flatten();
        let _ = std::fs::remove_file(&self.out);
        let Some(pixmap) = pixmap else {
            return false;
        };
        self.done = Some(Cover {
            id: self.next_id,
            path: run.path,
            pixmap: Rc::new(pixmap),
        });
        self.next_id += 1;
        true
    }

    /// The helper's PNG, refused when bigger than asked (bounded memory).
    fn load(&self, side: u32) -> Option<sk::Pixmap> {
        let len = std::fs::metadata(&self.out).ok()?.len();
        let most = u64::from(side) * u64::from(side) * 4 + 64 * 1024;
        if len == 0 || len > most {
            return None;
        }
        let pixmap = sk::Pixmap::load_png(&self.out).ok()?;
        (pixmap.width() <= side && pixmap.height() <= side).then_some(pixmap)
    }

    /// The cover of `path`, when it is the one kept.
    pub fn cover_for(&self, path: &str) -> Option<Cover> {
        self.done.as_ref().filter(|c| c.path == path).cloned()
    }

    /// Kills a running helper (the card closed); its track is asked again
    /// next time.
    pub fn stop(&mut self) {
        if let Some(run) = self.kill() {
            if self
                .asked
                .as_ref()
                .is_some_and(|(p, s)| *p == run.path && *s == run.side)
            {
                self.asked = None;
            }
        }
    }

    fn kill(&mut self) -> Option<Running> {
        let mut run = self.running.take()?;
        let _ = run.child.kill();
        let _ = run.child.wait();
        let _ = std::fs::remove_file(&self.out);
        Some(run)
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{Mutex, MutexGuard};

    /// Tests that write a helper and run it hold this: a script being
    /// written while another test forks cannot be run (ETXTBSY).
    pub(crate) fn serial() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A helper double: logs its arguments, then copies `png` (or exits 1
    /// when there is none) to the path after `--out`.
    pub(crate) fn helper(dir: &Path, png: Option<&Path>) -> PathBuf {
        let script = dir.join("archr-player");
        let body = match png {
            Some(png) => format!("cp '{}' \"$6\"", png.display()),
            None => "exit 1".into(),
        };
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\n{body}\n",
                dir.join("calls").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    pub(crate) fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("archr-osd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn png(path: &Path, w: u32, h: u32) {
        let mut p = sk::Pixmap::new(w, h).unwrap();
        p.fill(sk::Color::from_rgba8(220, 20, 30, 255));
        p.save_png(path).unwrap();
    }

    fn calls(dir: &Path) -> Vec<String> {
        std::fs::read_to_string(dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn settle(t: &mut Thumbs) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if t.poll(Instant::now()) {
                return true;
            }
            if !t.pending() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn a_cover_is_asked_once_per_track_at_the_card_size() {
        let _serial = serial();
        let d = dir("thumbs");
        png(&d.join("red.png"), 180, 120);
        let mut t = Thumbs::new(helper(&d, Some(&d.join("red.png"))), &d);
        t.want("/music/a.flac", 180);
        assert!(t.pending(), "the helper runs");
        assert!(settle(&mut t));
        let cover = t.cover_for("/music/a.flac").expect("the cover of a.flac");
        assert_eq!((cover.pixmap.width(), cover.pixmap.height()), (180, 120));
        assert!(t.cover_for("/music/b.flac").is_none());
        assert!(!d
            .join(format!("archr-osd-cover-{}.png", std::process::id()))
            .exists());
        // Asked again (every refresh): no second helper.
        t.want("/music/a.flac", 180);
        assert!(!t.pending());
        assert_eq!(
            calls(&d),
            [format!(
                "--thumb /music/a.flac --side 180 --out {}",
                d.join(format!("archr-osd-cover-{}.png", std::process::id()))
                    .display()
            )]
        );
        // Another track replaces it; radio streams ask nothing.
        t.want("/music/b.flac", 180);
        assert!(settle(&mut t));
        assert!(t.cover_for("/music/a.flac").is_none());
        assert!(t.cover_for("/music/b.flac").is_some());
        t.want("https://radio.example/stream", 180);
        assert!(!t.pending());
        assert_eq!(calls(&d).len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_cover_or_a_picture_too_big_keeps_the_icon() {
        let _serial = serial();
        let d = dir("thumbs-none");
        let mut t = Thumbs::new(helper(&d, None), &d);
        t.want("/music/a.flac", 180);
        assert!(!settle(&mut t));
        assert!(t.cover_for("/music/a.flac").is_none());
        t.want("/music/a.flac", 180);
        assert_eq!(calls(&d).len(), 1, "a failed track is not asked again");
        // A helper answering bigger than asked is not trusted.
        png(&d.join("big.png"), 900, 900);
        let mut t = Thumbs::new(helper(&d, Some(&d.join("big.png"))), &d);
        t.want("/music/c.flac", 180);
        assert!(!settle(&mut t));
        assert!(t.cover_for("/music/c.flac").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_helper_that_hangs_is_killed() {
        let _serial = serial();
        let d = dir("thumbs-hang");
        let script = d.join("archr-player");
        std::fs::write(&script, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut t = Thumbs::new(script, &d);
        t.want("/music/a.flac", 180);
        assert!(t.pending());
        assert!(!t.poll(Instant::now() + TIMEOUT + Duration::from_millis(1)));
        assert!(!t.pending(), "killed and reaped");
        let _ = std::fs::remove_dir_all(&d);
    }
}
