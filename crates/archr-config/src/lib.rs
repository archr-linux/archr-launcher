//! Ordered `system.cfg` access using the shell helpers' PID-file lock protocol.

use archr_io::{
    atomic_publish, open_regular, parent_dir, read_bounded, read_bytes, read_utf8, Symlinks::Follow,
};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const LOCK_TIMEOUT: Duration = Duration::from_secs(10);
const LOCK_RETRY_INTERVAL: Duration = Duration::from_millis(100);
const INVALID_LOCK_TIMEOUT: Duration = Duration::from_secs(2);

/// A snapshot of the configuration, including comments and original line endings.
pub struct SystemCfg {
    lines: Vec<String>,
}

impl SystemCfg {
    /// Read a snapshot without changing the configuration.
    pub fn load(path: &Path) -> io::Result<SystemCfg> {
        let contents = read_utf8(path, 1024 * 1024, Follow)?;
        Ok(Self {
            lines: contents.split_inclusive('\n').map(String::from).collect(),
        })
    }

    /// Look up an exact key in game, system, then global scope.
    pub fn get(&self, system: &str, rom: Option<&str>, key: &str) -> Option<String> {
        rom.and_then(|name| self.entry(&rom_key(system, name, key)))
            .or_else(|| self.entry(&format!("{system}.{key}")))
            .or_else(|| self.entry(&format!("global.{key}")))
            .map(String::from)
    }

    /// Game then system scope only, for keys whose fallback is the systems catalog.
    pub fn get_local(&self, system: &str, rom: Option<&str>, key: &str) -> Option<String> {
        rom.and_then(|name| self.entry(&rom_key(system, name, key)))
            .or_else(|| self.entry(&format!("{system}.{key}")))
            .map(String::from)
    }

    /// The game's own entry only, without the system's or global fallback.
    pub fn get_game(&self, system: &str, rom: &str, key: &str) -> Option<String> {
        self.entry(&rom_key(system, rom, key)).map(String::from)
    }

    /// Shell `get_setting` precedence, ignoring empty values. Fully qualified
    /// keys also work without a system argument (e.g. `audio.volume`).
    pub fn get_setting(
        &self,
        key: &str,
        system: Option<&str>,
        rom: Option<&str>,
    ) -> Option<String> {
        let mut keys = Vec::new();
        if let Some(system) = system {
            if let Some(rom) = rom {
                keys.push(rom_key(system, rom, key));
            }
            keys.push(format!("{system}.{key}"));
        }
        keys.extend([
            format!("system.{key}"),
            key.to_owned(),
            format!("global.{key}"),
        ]);
        keys.iter()
            .find_map(|key| self.entry(key).filter(|v| !v.is_empty()))
            .map(str::to_owned)
    }

    /// Re-read under the shared shell lock and atomically replace one entry.
    ///
    /// A live lock holder is retried for up to ten seconds. Dead PID locks are
    /// reclaimed; unchanged invalid contents must be observed for two seconds
    /// before serialized recovery, regardless of their on-disk age. The lock is
    /// released on success and I/O errors, provided it still contains our PID.
    pub fn set_and_save(path: &Path, lock: &Path, entry_key: &str, value: &str) -> io::Result<()> {
        Self::set_many_and_save(path, lock, &[(entry_key, value)])
    }

    /// Apply all entries under one lock and publish them with one atomic rename.
    pub fn set_many_and_save(path: &Path, lock: &Path, entries: &[(&str, &str)]) -> io::Result<()> {
        Self::set_many_with_timeout(path, lock, entries, LOCK_TIMEOUT)
    }

    /// Remove every line of one key, under the same lock and atomic publish,
    /// so the shell's fallback (system, then global) applies again.
    pub fn remove_and_save(path: &Path, lock: &Path, entry_key: &str) -> io::Result<()> {
        Self::edit_with_timeout(path, lock, LOCK_TIMEOUT, |cfg| {
            cfg.lines
                .retain(|line| entry_value(line, entry_key).is_none());
        })
    }

    /// Every key of one game's own (`system["rom"].*`), in file order.
    pub fn game_keys(&self, system: &str, rom: &str) -> Vec<String> {
        let prefix = rom_key(system, rom, "");
        self.entries()
            .map(|(key, _)| key)
            .filter(|key| key.len() > prefix.len() && key.starts_with(&prefix))
            .map(str::to_owned)
            .collect()
    }

    /// Remove every key of one game's own under one lock and atomic
    /// publish: the system's and the global settings apply to it again.
    pub fn remove_game_and_save(
        path: &Path,
        lock: &Path,
        system: &str,
        rom: &str,
    ) -> io::Result<()> {
        let prefix = rom_key(system, rom, "");
        Self::edit_with_timeout(path, lock, LOCK_TIMEOUT, |cfg| {
            cfg.lines.retain(|line| {
                let line = split_line_ending(line).0;
                line.trim_start().starts_with('#')
                    || !line.split_once('=').is_some_and(|(key, _)| {
                        key.len() > prefix.len() && key.starts_with(&prefix)
                    })
            });
        })
    }

    /// Every `key=value` line, in file order (comments and blanks skipped).
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.lines.iter().filter_map(|line| {
            let line = split_line_ending(line).0;
            (!line.trim_start().starts_with('#')).then(|| line.split_once('='))?
        })
    }

    fn entry(&self, key: &str) -> Option<&str> {
        self.lines.iter().find_map(|line| entry_value(line, key))
    }

    #[cfg(test)]
    fn set_and_save_with_timeout(
        path: &Path,
        lock: &Path,
        entry_key: &str,
        value: &str,
        timeout: Duration,
    ) -> io::Result<()> {
        Self::set_many_with_timeout(path, lock, &[(entry_key, value)], timeout)
    }

    fn set_many_with_timeout(
        path: &Path,
        lock: &Path,
        entries: &[(&str, &str)],
        timeout: Duration,
    ) -> io::Result<()> {
        Self::edit_with_timeout(path, lock, timeout, |cfg| cfg.set_entries(entries))
    }

    fn set_entries(&mut self, entries: &[(&str, &str)]) {
        for &(entry_key, value) in entries {
            if let Some(line) = self
                .lines
                .iter_mut()
                .find(|line| entry_value(line, entry_key).is_some())
            {
                let (_, ending) = split_line_ending(line);
                *line = format!("{entry_key}={value}{ending}");
            } else {
                if let Some(last) = self.lines.last_mut() {
                    if !last.ends_with('\n') {
                        last.push('\n');
                    }
                }
                self.lines.push(format!("{entry_key}={value}\n"));
            }
        }
    }

    fn edit_with_timeout(
        path: &Path,
        lock: &Path,
        timeout: Duration,
        edit: impl FnOnce(&mut Self),
    ) -> io::Result<()> {
        let _guard = PidLock::acquire(lock, timeout)?;
        let mut cfg = Self::load(path)?;
        edit(&mut cfg);
        if cfg.lines.iter().map(String::len).sum::<usize>() > 1024 * 1024 {
            return Err(archr_io::invalid_data("configuration exceeds 1 MiB"));
        }
        atomic_publish(path, true, |file| {
            file.set_permissions(fs::metadata(path)?.permissions())?;
            for line in &cfg.lines {
                file.write_all(line.as_bytes())?;
            }
            Ok(())
        })
    }
}

/// Build the literal key format understood by the existing shell helpers.
pub fn rom_key(system: &str, rom_file_name: &str, key: &str) -> String {
    format!("{system}[\"{rom_file_name}\"].{key}")
}

fn split_line_ending(line: &str) -> (&str, &str) {
    if let Some(content) = line.strip_suffix("\r\n") {
        (content, "\r\n")
    } else if let Some(content) = line.strip_suffix('\n') {
        (content, "\n")
    } else {
        (line, "")
    }
}

fn entry_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    split_line_ending(line)
        .0
        .strip_prefix(key)?
        .strip_prefix('=')
}

fn lock_pid(contents: &[u8]) -> Option<u32> {
    let pid = std::str::from_utf8(contents).ok()?.trim().parse().ok()?;
    (pid != 0).then_some(pid)
}

#[derive(Clone, PartialEq, Eq)]
struct LockSnapshot {
    contents: Vec<u8>,
    identity: (u64, u64, SystemTime),
}

impl LockSnapshot {
    fn read(path: &Path) -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let file = open_regular(path, Follow)?;
        let meta = file.metadata()?;
        let contents = match read_bounded(&file, 64) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::InvalidData => Vec::new(),
            Err(error) => return Err(error),
        };
        Ok(Self {
            contents,
            identity: (meta.ino(), meta.len(), meta.modified()?),
        })
    }

    fn is_stale(&self) -> io::Result<bool> {
        if let Some(pid) = lock_pid(&self.contents) {
            return Ok(!Path::new("/proc").join(pid.to_string()).try_exists()?);
        }
        Ok(false)
    }
}

struct PidLock {
    path: PathBuf,
    pid: u32,
}

impl PidLock {
    fn check_deadline(path: &Path, deadline: Instant) -> io::Result<()> {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("configuration lock timeout: {}", path.display()),
            ));
        }
        Ok(())
    }

    fn reclaim_if_stale(
        path: &Path,
        deadline: Instant,
        expired: Option<&LockSnapshot>,
    ) -> io::Result<()> {
        let mut helper_path = path.as_os_str().to_os_string();
        helper_path.push(".reclaim");
        let helper = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(Path::new(&helper_path))?;
        // Keep this file permanently so all reclaimers lock the same inode.
        // Closing the handle releases the advisory lock on every return path.
        loop {
            Self::check_deadline(path, deadline)?;
            match helper.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::WouldBlock) => thread::sleep(
                    LOCK_RETRY_INTERVAL.min(deadline.saturating_duration_since(Instant::now())),
                ),
                Err(fs::TryLockError::Error(error)) => return Err(error),
            }
        }
        Self::check_deadline(path, deadline)?;
        let snapshot = match LockSnapshot::read(path) {
            Ok(snapshot) => snapshot,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        // Discard any earlier stale judgment: another reclaimer may have
        // removed the old lock and a live owner may already have replaced it.
        if snapshot.is_stale()?
            || (expired == Some(&snapshot) && lock_pid(&snapshot.contents).is_none())
        {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn acquire(path: &Path, timeout: Duration) -> io::Result<Self> {
        let deadline = Instant::now() + timeout;
        let pid = std::process::id();
        let mut invalid: Option<(LockSnapshot, Instant)> = None;
        let mut published = tempfile::NamedTempFile::new_in(parent_dir(path))?;
        writeln!(published, "{pid}")?;
        loop {
            Self::check_deadline(path, deadline)?;
            // Publish a complete PID in one no-clobber filesystem operation.
            match fs::hard_link(published.path(), path) {
                Ok(()) => {
                    return Ok(Self {
                        path: path.to_path_buf(),
                        pid,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let snapshot = match LockSnapshot::read(path) {
                        Ok(snapshot) => snapshot,
                        Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                        Err(error) => return Err(error),
                    };
                    let observed =
                        invalid.get_or_insert_with(|| (snapshot.clone(), Instant::now()));
                    if observed.0 != snapshot {
                        *observed = (snapshot.clone(), Instant::now());
                    }
                    let expired = lock_pid(&snapshot.contents).is_none()
                        && observed.1.elapsed() >= INVALID_LOCK_TIMEOUT;
                    if snapshot.is_stale()? || expired {
                        Self::reclaim_if_stale(path, deadline, expired.then_some(&snapshot))?;
                        continue;
                    }
                }
                Err(error) => return Err(error),
            }
            thread::sleep(
                LOCK_RETRY_INTERVAL.min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }
}

impl Drop for PidLock {
    fn drop(&mut self) {
        if read_bytes(&self.path, 64, Follow)
            .is_ok_and(|contents| lock_pid(&contents) == Some(self.pid))
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn a_games_own_keys_go_and_everything_else_stays() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("system.cfg");
        let lock = dir.path().join(".system.cfg.lock");
        let text = "# comment\r\n\
            global.core=wrong\n\
            neogeo.core=fbneo\n\
            neogeo[\"kof98.zip\"].core=fbneo\n\
            neogeo[\"kof98.zip\"].archr.mangohud.enabled=1\n\
            neogeo[\"kof98.zip.bak\"].core=other\n\
            neogeo[\"mslug.zip\"].core=fbneo\n\
            mame[\"kof98.zip\"].core=mame2003\n\
            neogeo[\"kof98.zip\"].npu_upscale=x2";
        fs::write(&path, text).unwrap();
        let cfg = SystemCfg::load(&path).unwrap();
        assert_eq!(
            cfg.game_keys("neogeo", "kof98.zip"),
            [
                "neogeo[\"kof98.zip\"].core",
                "neogeo[\"kof98.zip\"].archr.mangohud.enabled",
                "neogeo[\"kof98.zip\"].npu_upscale",
            ]
        );
        SystemCfg::remove_game_and_save(&path, &lock, "neogeo", "kof98.zip").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# comment\r\n\
            global.core=wrong\n\
            neogeo.core=fbneo\n\
            neogeo[\"kof98.zip.bak\"].core=other\n\
            neogeo[\"mslug.zip\"].core=fbneo\n\
            mame[\"kof98.zip\"].core=mame2003\n"
        );
        let cfg = SystemCfg::load(&path).unwrap();
        assert!(cfg.game_keys("neogeo", "kof98.zip").is_empty());
        assert!(!lock.exists());
    }

    #[test]
    fn invalid_pid_waits_even_with_old_mtime() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("system.cfg");
        let lock = dir.path().join(".system.cfg.lock");
        fs::write(&path, "snes.core=old\n").unwrap();
        for age in [0, 60] {
            for contents in [b"".as_slice(), b"invalid\n", b"\xff", b"0\n", &[b'x'; 65]] {
                fs::write(&lock, contents).unwrap();
                fs::File::open(&lock)
                    .unwrap()
                    .set_modified(SystemTime::now() - Duration::from_secs(age))
                    .unwrap();
                let timeout = Duration::from_millis(30);
                let started = Instant::now();
                let result =
                    SystemCfg::set_and_save_with_timeout(&path, &lock, "snes.core", "new", timeout);
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
                assert!(started.elapsed() >= timeout);
                assert_eq!(fs::read(&lock).unwrap(), contents);
                assert_eq!(fs::read_to_string(&path).unwrap(), "snes.core=old\n");
                assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
            }
        }
    }

    #[test]
    fn unchanged_invalid_lock_recovers_after_observation_timeout() {
        let dir = tempdir().unwrap();
        let lock = dir.path().join(".system.cfg.lock");
        fs::write(&lock, "invalid\n").unwrap();
        let started = Instant::now();
        let guard = PidLock::acquire(&lock, Duration::from_secs(3)).unwrap();
        assert!(started.elapsed() >= Duration::from_secs(2));
        drop(guard);
        assert!(!lock.exists());
    }

    #[test]
    fn guard_does_not_remove_a_successors_pid() {
        let dir = tempdir().unwrap();
        let lock = dir.path().join(".system.cfg.lock");
        let guard = PidLock::acquire(&lock, Duration::from_millis(100)).unwrap();
        assert_eq!(
            fs::read_to_string(&lock).unwrap(),
            format!("{}\n", std::process::id())
        );
        let successor = format!("{}\n", std::process::id() + 1);
        fs::write(&lock, &successor).unwrap();

        drop(guard);

        assert_eq!(fs::read_to_string(&lock).unwrap(), successor);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn competing_reclaimers_rejudge_after_the_first_acquires() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{mpsc, Barrier};

        let dir = tempdir().unwrap();
        let lock = dir.path().join(".system.cfg.lock");
        fs::write(&lock, "4294967295\n").unwrap();
        let both_judged_stale = Barrier::new(2);
        let holders = AtomicUsize::new(0);
        let (acquired_tx, acquired_rx) = mpsc::channel();
        let (checked_tx, checked_rx) = mpsc::channel();

        thread::scope(|scope| {
            let lock = &lock;
            let both_judged_stale = &both_judged_stale;
            let holders = &holders;
            let first = scope.spawn(move || {
                assert!(LockSnapshot::read(lock).unwrap().is_stale().unwrap());
                both_judged_stale.wait();
                PidLock::reclaim_if_stale(lock, Instant::now() + Duration::from_millis(100), None)
                    .unwrap();
                let guard = PidLock::acquire(lock, Duration::from_millis(100)).unwrap();
                assert_eq!(holders.fetch_add(1, Ordering::SeqCst), 0);
                acquired_tx.send(()).unwrap();
                checked_rx.recv().unwrap();
                assert_eq!(holders.fetch_sub(1, Ordering::SeqCst), 1);
                drop(guard);
            });
            let second = scope.spawn(move || {
                assert!(LockSnapshot::read(lock).unwrap().is_stale().unwrap());
                both_judged_stale.wait();
                acquired_rx.recv().unwrap();

                PidLock::reclaim_if_stale(lock, Instant::now() + Duration::from_millis(100), None)
                    .unwrap();
                let result = PidLock::acquire(lock, Duration::from_millis(30));
                if result.is_ok() {
                    assert_eq!(
                        holders.fetch_add(1, Ordering::SeqCst),
                        0,
                        "overlapping owners"
                    );
                }
                assert_eq!(result.err().unwrap().kind(), io::ErrorKind::TimedOut);
                assert_eq!(holders.load(Ordering::SeqCst), 1);
                assert_eq!(
                    fs::read_to_string(lock).unwrap(),
                    format!("{}\n", std::process::id())
                );
                checked_tx.send(()).unwrap();
            });
            first.join().unwrap();
            second.join().unwrap();
        });

        assert_eq!(holders.load(Ordering::SeqCst), 0);
        assert!(!lock.exists());
        let helper = fs::File::open(dir.path().join(".system.cfg.lock.reclaim")).unwrap();
        helper.try_lock().unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn held_reclaim_helper_obeys_the_original_acquisition_deadline() {
        use std::sync::mpsc;

        let dir = tempdir().unwrap();
        let path = dir.path().join("system.cfg");
        let lock = dir.path().join(".system.cfg.lock");
        fs::write(&path, "snes.core=old\n").unwrap();
        fs::write(&lock, "4294967295\n").unwrap();
        let blocker = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(dir.path().join(".system.cfg.lock.reclaim"))
            .unwrap();
        blocker.lock().unwrap();
        let timeout = Duration::from_millis(30);
        let (completed_tx, completed_rx) = mpsc::channel();

        thread::scope(|scope| {
            let started = Instant::now();
            let worker = scope.spawn(|| {
                let result =
                    SystemCfg::set_and_save_with_timeout(&path, &lock, "snes.core", "new", timeout);
                completed_tx.send(result).unwrap();
            });
            let while_held = completed_rx.recv_timeout(Duration::from_millis(250));
            let elapsed = started.elapsed();
            let contents_while_held = fs::read_to_string(&lock).unwrap();
            // Unblock even the old implementation so a regression fails, not hangs.
            blocker.unlock().unwrap();
            worker.join().unwrap();

            let error = while_held
                .expect("acquisition must finish while the helper is still held")
                .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::TimedOut);
            assert!(elapsed >= timeout);
            assert_eq!(contents_while_held, "4294967295\n");
        });

        assert_eq!(fs::read_to_string(&path).unwrap(), "snes.core=old\n");
        assert_eq!(fs::read_to_string(&lock).unwrap(), "4294967295\n");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn reclaim_helper_unlocks_on_missing_or_nonregular_main_lock() {
        for nonregular in [false, true] {
            let dir = tempdir().unwrap();
            let lock = dir.path().join(".system.cfg.lock");
            if nonregular {
                fs::create_dir(&lock).unwrap();
            }
            let result =
                PidLock::reclaim_if_stale(&lock, Instant::now() + Duration::from_millis(100), None);
            assert_eq!(result.is_err(), nonregular);
            assert_eq!(lock.is_dir(), nonregular);
            let helper = fs::File::open(dir.path().join(".system.cfg.lock.reclaim")).unwrap();
            helper.try_lock().unwrap();
            assert_eq!(
                fs::read_dir(dir.path()).unwrap().count(),
                1 + usize::from(nonregular)
            );
        }
    }

    #[test]
    fn expired_invalid_snapshot_cannot_remove_a_replacement_lock() {
        let dir = tempdir().unwrap();
        let lock = dir.path().join("lock");
        fs::write(&lock, "invalid").unwrap();
        let expired = LockSnapshot::read(&lock).unwrap();
        let old = fs::File::open(&lock).unwrap(); // pin the old inode
        fs::remove_file(&lock).unwrap();
        fs::write(&lock, "invalid").unwrap();
        PidLock::reclaim_if_stale(
            &lock,
            Instant::now() + Duration::from_millis(100),
            Some(&expired),
        )
        .unwrap();
        assert_eq!(fs::read(&lock).unwrap(), b"invalid");
        drop(old);
    }

    #[test]
    fn live_pid_lock_waits_then_times_out_without_removing_lock() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("system.cfg");
        let lock = dir.path().join(".system.cfg.lock");
        let pid = format!("{}\n", std::process::id());
        fs::write(&path, "snes.core=old\n").unwrap();
        fs::write(&lock, &pid).unwrap();
        let timeout = Duration::from_millis(30);
        let started = Instant::now();

        let error = SystemCfg::set_and_save_with_timeout(&path, &lock, "snes.core", "new", timeout)
            .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() >= timeout);
        assert_eq!(fs::read_to_string(&lock).unwrap(), pid);
        assert_eq!(fs::read_to_string(&path).unwrap(), "snes.core=old\n");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
