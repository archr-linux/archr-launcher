//! How long each game was played. `archr-panel play` measures a run and
//! appends it here; the panel reads the log, and the launcher, the only one
//! that edits game lists, adds the pending seconds to each game's
//! `playtime` when it comes back.
//!
//! One line a run, in `playlog.tsv`: start (seconds since 1970, 0 when the
//! clock was not set yet), seconds, system, ROM.
use archr_io::{atomic_publish, read_bytes, Symlinks::Follow};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const LOG: &str = "playlog.tsv";
/// The runs not yet added to the game lists.
const PENDING: &str = "playtime.pending";
/// Those being added now.
const TAKEN: &str = "playtime.taken";
/// A shorter run was a mistake or a game that did not open.
pub const SHORTEST: u64 = 10;
/// A longer one is a broken measure.
pub const LONGEST: u64 = 24 * 3600;
/// Older runs leave the log.
pub const KEPT: u64 = 2 * 366 * 24 * 3600;
/// Before 2026 a console's clock was not set yet.
const CLOCK_SET: u64 = 1_767_225_600;
const LIMIT: u64 = 16 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Play {
    pub start: u64,
    pub seconds: u64,
    pub system: String,
    /// As it was launched.
    pub rom: String,
}

impl Play {
    fn parse(line: &str) -> Option<Play> {
        let mut f = line.split('\t');
        let play = Play {
            start: f.next()?.parse().ok()?,
            seconds: f.next()?.parse().ok()?,
            system: f.next()?.to_owned(),
            rom: f.next()?.to_owned(),
        };
        let good = f.next().is_none()
            && (SHORTEST..=LONGEST).contains(&play.seconds)
            && !play.system.is_empty()
            && !play.rom.is_empty();
        good.then_some(play)
    }

    fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\n",
            self.start, self.seconds, self.system, self.rom
        )
    }
}

fn load(path: &Path) -> Vec<Play> {
    let bytes = read_bytes(path, LIMIT, Follow).unwrap_or_default();
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(Play::parse)
        .collect()
}

fn add(path: &Path, line: &str) -> io::Result<()> {
    // A line cut by a power loss must not swallow this one.
    let whole = fs::read(path).map_or(true, |b| b.last().is_none_or(|l| *l == b'\n'));
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    let text = if whole {
        line.to_owned()
    } else {
        format!("\n{line}")
    };
    f.write_all(text.as_bytes())?;
    f.sync_data()
}

/// Records a run of `seconds` that ended at `now` (the clock is likelier to
/// be right at its end). False when it does not count.
pub fn append(dir: &Path, system: &str, rom: &str, seconds: u64, now: u64) -> io::Result<bool> {
    let seconds = seconds.min(LONGEST);
    let start = if now >= CLOCK_SET { now - seconds } else { 0 };
    let play = Play {
        start,
        seconds,
        system: system.into(),
        rom: rom.into(),
    };
    // What cannot be read back (a tab in a name) is not written.
    let line = play.line();
    if Play::parse(line.trim_end_matches('\n')).as_ref() != Some(&play)
        || rom.contains(['\n', '\r'])
    {
        return Ok(false);
    }
    fs::create_dir_all(dir)?;
    let log = dir.join(LOG);
    let old = |p: &Play| p.start != 0 && now >= CLOCK_SET && p.start + KEPT < now;
    let all = load(&log);
    if all.iter().any(old) {
        atomic_publish(&log, true, |f| {
            all.iter()
                .filter(|p| !old(p))
                .try_for_each(|p| f.write_all(p.line().as_bytes()))
        })?;
    }
    add(&log, &line)?;
    add(&dir.join(PENDING), &line)?;
    Ok(true)
}

/// Every run in the log that began at `since` or later, oldest first;
/// `since` 0 includes those with no date.
pub fn read(dir: &Path, since: u64) -> Vec<Play> {
    let mut all = load(&dir.join(LOG));
    all.retain(|p| p.start >= since);
    all
}

/// Adds the pending seconds to the games' `playtime`. `place` gives a ROM's
/// real path and the folder of its game list. True when a list changed.
pub fn fold(dir: &Path, place: &dyn Fn(&Play) -> Option<(PathBuf, PathBuf)>) -> io::Result<bool> {
    let (pending, taken) = (dir.join(PENDING), dir.join(TAKEN));
    // One left by a launcher that died in the middle goes first; the new
    // runs wait for the next time.
    if !taken.exists() {
        match fs::rename(&pending, &taken) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            other => other?,
        }
    }
    let mut lists: HashMap<PathBuf, HashMap<PathBuf, u64>> = HashMap::new();
    for play in load(&taken) {
        // The list says nothing of a game that is gone: its old total would
        // be lost under the new seconds.
        if let Some((rom, list)) = place(&play).filter(|(rom, _)| rom.exists()) {
            *lists.entry(list).or_default().entry(rom).or_default() += play.seconds;
        }
    }
    let mut changed = false;
    for (list, games) in lists {
        let known: HashMap<PathBuf, u64> = crate::listed(&list, &|p| p.to_path_buf())
            .into_iter()
            .map(|g| (g.rom, g.playtime))
            .collect();
        let updates: Vec<_> = games
            .into_iter()
            .map(|(rom, seconds)| {
                let total = known
                    .get(&rom)
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(seconds);
                crate::GameUpdate {
                    rom,
                    fields: vec![("playtime", total.to_string())],
                }
            })
            .collect();
        // A list that cannot be written only loses its total: the log has it.
        match crate::update_gamelist(&list, &updates, true) {
            Ok(()) => changed = true,
            Err(e) => eprintln!("playtime in {}: {e}", list.display()),
        }
    }
    fs::remove_file(&taken)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_798_750_000;

    fn log(dir: &Path) -> String {
        fs::read_to_string(dir.join(LOG)).unwrap_or_default()
    }

    #[test]
    fn a_run_is_one_line_with_its_start() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("archr");
        assert!(append(&dir, "gba", "/roms/gba/Ação (USA).gba", 90, NOW).unwrap());
        assert_eq!(
            log(&dir),
            format!("{}\t90\tgba\t/roms/gba/Ação (USA).gba\n", NOW - 90)
        );
        assert_eq!(read(&dir, 0).len(), 1);
        assert_eq!(read(&dir, NOW).len(), 0);
    }

    #[test]
    fn what_does_not_count_is_not_written() {
        let d = tempfile::tempdir().unwrap();
        for (system, rom, seconds) in [
            ("gba", "/a", 9),
            ("", "/a", 60),
            ("gba", "", 60),
            ("gba", "/a\tb", 60),
            ("gba", "/a\nb", 60),
        ] {
            assert!(
                !append(d.path(), system, rom, seconds, NOW).unwrap(),
                "{rom:?}"
            );
        }
        assert!(append(d.path(), "gba", "/a", 10, NOW).unwrap());
        assert_eq!(read(d.path(), 0).len(), 1);
    }

    #[test]
    fn a_run_is_at_most_a_day_and_an_unset_clock_gives_no_date() {
        let d = tempfile::tempdir().unwrap();
        append(d.path(), "gba", "/a", 90 * 3600, NOW).unwrap();
        append(d.path(), "gba", "/a", 60, 1000).unwrap();
        let all = read(d.path(), 0);
        assert_eq!((all[0].seconds, all[0].start), (24 * 3600, NOW - 24 * 3600));
        assert_eq!((all[1].seconds, all[1].start), (60, 0));
    }

    #[test]
    fn a_broken_line_is_skipped_and_never_joined_to_the_next() {
        let d = tempfile::tempdir().unwrap();
        let good = format!("{NOW}\t60\tgba\t/a\n");
        fs::write(
            d.path().join(LOG),
            format!("lixo\n{NOW}\t-5\tgba\t/a\n{good}{NOW}\t99999999\tgba\t/a\n{NOW}\t6"),
        )
        .unwrap();
        append(d.path(), "gba", "/b", 70, NOW).unwrap();
        let roms: Vec<_> = read(d.path(), 0).into_iter().map(|p| p.rom).collect();
        assert_eq!(roms, ["/a", "/b"]);
    }

    #[test]
    fn runs_older_than_two_years_leave_the_log() {
        let d = tempfile::tempdir().unwrap();
        let later = NOW + 5 * 366 * 24 * 3600;
        append(d.path(), "gba", "/velho", 60, later - KEPT - 1000).unwrap();
        append(d.path(), "gba", "/novo", 60, later - 1000).unwrap();
        append(d.path(), "gba", "/a", 60, later).unwrap();
        // A clock back at 1970 throws nothing away.
        append(d.path(), "gba", "/b", 60, 1000).unwrap();
        let roms: Vec<_> = read(d.path(), 0).into_iter().map(|p| p.rom).collect();
        assert_eq!(roms, ["/novo", "/a", "/b"]);
    }

    #[test]
    fn pending_runs_add_to_the_playtime_once() {
        let d = tempfile::tempdir().unwrap();
        let (dir, gba) = (d.path().join("cfg"), d.path().join("gba"));
        fs::create_dir_all(&gba).unwrap();
        fs::write(
            gba.join("gamelist.xml"),
            "<gameList><game><path>./a.gba</path><name>A</name><playtime>100</playtime></game></gameList>",
        )
        .unwrap();
        for rom in ["a.gba", "b.gba"] {
            fs::write(gba.join(rom), "x").unwrap();
        }
        let place = |p: &Play| {
            let name = p.rom.strip_prefix("/roms/gba/")?;
            Some((gba.join(name), gba.clone()))
        };
        for (rom, s) in [
            ("/roms/gba/a.gba", 60),
            ("/roms/gba/a.gba", 30),
            ("/roms/gba/b.gba", 20),
            ("/roms/gba/foi.gba", 40),
            ("/x", 50),
        ] {
            append(&dir, "gba", rom, s, NOW).unwrap();
        }
        assert!(fold(&dir, &place).unwrap());
        assert!(!fold(&dir, &place).unwrap());
        let time = |rom: &str| {
            let all = crate::listed(&gba, &|p| p.to_path_buf());
            all.into_iter().find(|g| g.rom == gba.join(rom)).unwrap()
        };
        assert_eq!(
            (time("a.gba").playtime, time("a.gba").name.as_str()),
            (190, "A")
        );
        assert_eq!(time("b.gba").playtime, 20);
        // The log keeps every run.
        assert_eq!(read(&dir, 0).len(), 5);
        let text = fs::read_to_string(gba.join("gamelist.xml")).unwrap();
        assert!(!text.contains("foi.gba"));
    }
}
