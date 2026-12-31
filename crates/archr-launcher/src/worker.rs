//! Background index/configuration work. Construct only after the first present.
use crate::{handoff::read_last_exit, paths::Paths};
use archr_config::{rom_key, SystemCfg};
use archr_index::{
    cache::{self, Overview},
    load_systems, Game, SystemDef,
};
use archr_ui::i18n::Message;
use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

/// automount publishes the second card's ROM folder here (a symlink in /run).
pub const SECOND_CARD: &str = "/run/archr/roms2";
/// Where `archr-panel play` records each run.
const PLAYLOG: &str = "/storage/.config/archr";
/// One readlink on tmpfs: cheap enough to notice a card within seconds.
const CARD_POLL: Duration = Duration::from_secs(2);

pub enum Work {
    Games {
        name: String,
        background: bool,
    },
    /// This game's own keys (`system["rom"].key`); an empty value removes
    /// one, so the system's applies again. `error` names the failure banner.
    Game {
        system: String,
        rom: String,
        entries: Vec<(&'static str, String)>,
        error: &'static str,
    },
    /// Every key of this game's own goes (Restore this game's settings).
    Forget {
        system: String,
        rom: String,
        error: &'static str,
    },
    /// Rescan a loaded system whose files changed (new scraped art).
    Reload(String),
    /// Count every system's games again (a module installed one).
    Count,
    /// Re-read system.cfg after the settings changed launch choices.
    Config,
}
pub enum Update {
    Boot {
        systems: Vec<SystemDef>,
        config: Option<SystemCfg>,
        banner: Option<Message>,
    },
    Overview(Overview),
    /// The second card came or went: new folders, loaded lists are stale.
    Systems(Vec<SystemDef>),
    Games(String, Vec<Game>),
    /// System, ROM, the banner for a failure, and the re-read config.
    GameSaved(
        String,
        String,
        &'static str,
        Result<Option<SystemCfg>, String>,
    ),
    Config(Option<SystemCfg>),
}
pub struct Worker {
    pub send: Sender<Work>,
    pub ready: Receiver<Update>,
}

pub fn definitions(paths: &Paths) -> Result<Vec<SystemDef>, String> {
    let mut systems = load_systems(&paths.systems)
        .map_err(|error| format!("Cannot read {}: {error}", paths.systems.display()))?;
    for system in &mut systems {
        system.path = paths.remap(&system.path);
    }
    attach_card(&mut systems, second_card(paths).as_deref(), paths);
    Ok(systems)
}

/// What the library follows: the second card's folder, and whether
/// unified storage joins both cards under /storage/roms (then there is no
/// second folder, and a pulled card changes /storage/roms itself).
fn cards(paths: &Paths) -> (Option<PathBuf>, bool) {
    let unified = fs::read_to_string(paths.at("/proc/mounts")).is_ok_and(|mounts| {
        mounts.lines().any(|line| {
            let mut fields = line.split_whitespace().skip(1);
            fields.next() == Some("/storage/roms") && fields.next() == Some("fuse.mergerfs")
        })
    });
    (second_card(paths), unified)
}

/// When the second card's ROM folder last changed: a system folder copied
/// onto a card already in the console (by cable or network) changes it, and
/// the counts must see that folder without a new card event.
fn card_mtime(card: Option<&Path>) -> Option<std::time::SystemTime> {
    card.and_then(|path| fs::metadata(path).ok())
        .and_then(|meta| meta.modified().ok())
}

/// The second card's ROM folder, resolved to its real path for launching.
pub fn second_card(paths: &Paths) -> Option<PathBuf> {
    fs::canonicalize(paths.at(SECOND_CARD))
        .ok()
        .filter(|path| path.is_dir())
}

/// `/storage/roms/<system>` gets `<card>/<system>` as its second folder.
fn attach_card(systems: &mut [SystemDef], card: Option<&Path>, paths: &Paths) {
    let roms = paths.at("/storage/roms");
    for system in systems {
        system.external = card
            .zip(system.path.strip_prefix(&roms).ok())
            .map(|(card, relative)| card.join(relative));
    }
}

/// Counts for every system, off the selected-system lane.
fn refresh_overview(paths: &Paths, systems: &[SystemDef], done: &Sender<Update>) {
    let (paths, systems, done) = (paths.clone(), systems.to_vec(), done.clone());
    std::thread::spawn(move || {
        let old = cache::load_overview(&paths.cache).unwrap_or_default();
        let (overview, changed) =
            cache::refresh_overview_with_mapper(&old, &systems, &|path| paths.remap(path));
        if changed {
            if let Err(error) = cache::save_overview(&paths.cache, &overview) {
                eprintln!("overview cache: {error}");
            }
        }
        let _ = done.send(Update::Overview(overview));
    });
}

/// The time of the runs since the last start goes to the games' lists.
/// Nothing pending: one failed rename.
fn add_playtime(paths: &Paths, systems: &[SystemDef]) {
    let place = |play: &archr_index::playlog::Play| {
        let system = systems.iter().find(|s| s.name == play.system)?;
        // runemu.sh gets either name of the ROMs' folder.
        let rom = match play.rom.strip_prefix("/roms/") {
            Some(rest) => paths.at("/storage/roms").join(rest),
            None => paths.remap(Path::new(&play.rom)),
        };
        let list = system
            .roots()
            .find(|root| rom.starts_with(root))?
            .to_path_buf();
        Some((rom, list))
    };
    if let Err(error) = archr_index::playlog::fold(&paths.at(PLAYLOG), &place) {
        log::warn!("Cannot add the time played: {error}");
    }
}

/// The note archr-memory-guard leaves in the run folder: the game it closed.
const OUT_OF_MEMORY: &str = "out-of-memory";

pub fn start(paths: Paths, initial: Vec<SystemDef>) -> Worker {
    let (send, jobs) = mpsc::channel();
    let (done, ready) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut systems, mut banner) = if initial.is_empty() {
            match definitions(&paths) {
                Ok(systems) => (systems, None),
                Err(error) => {
                    log::warn!("Cannot load systems: {error}");
                    (Vec::new(), Some(Message::new("error.systems")))
                }
            }
        } else {
            (initial, None)
        };
        let mut card = cards(&paths);
        let mut card_changed = card_mtime(card.0.as_deref());
        attach_card(&mut systems, card.0.as_deref(), &paths);
        if let Some(code) = read_last_exit(&paths.run).filter(|code| *code != 0) {
            log::warn!("Game exited with code {code}; log: /var/log/exec.log");
            banner = Some(Message::new("error.game_exit").with("code", code));
        }
        // archr-memory-guard closed it (System › During a game): say why.
        let out_of_memory = paths.run.join(OUT_OF_MEMORY);
        if let Ok(game) = fs::read_to_string(&out_of_memory) {
            let game = game.lines().next().unwrap_or("").trim().to_owned();
            log::warn!("The memory guard closed {game}");
            banner = Some(Message::new("error.game_out_of_memory").with("game", game));
            let _ = fs::remove_file(&out_of_memory);
        }
        // A ROMs move the launcher armed ran at boot, before it: say how it went.
        if banner.is_none() {
            banner = crate::settings::migration_notice(&paths);
        }
        match fs::remove_file(paths.run.join("last-exit")) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                eprintln!("last-exit: {error}")
            }
            _ => {}
        }
        let boot = Update::Boot {
            systems: systems.clone(),
            config: SystemCfg::load(&paths.config).ok(),
            banner,
        };
        if done.send(boot).is_err() {
            return;
        }
        // Before the first list is read, so it shows the time just played.
        add_playtime(&paths, &systems);
        // Overview rebuilding must not delay selected-system loads.
        refresh_overview(&paths, &systems, &done);
        let mut pending = VecDeque::new();
        let mut loaded = HashSet::new();
        loop {
            let job = match next_work(&jobs, &mut pending) {
                Ok(job) => job,
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    let now = cards(&paths);
                    if now == card {
                        let changed = card_mtime(card.0.as_deref());
                        if changed != card_changed {
                            card_changed = changed;
                            refresh_overview(&paths, &systems, &done);
                        }
                        continue;
                    }
                    card_changed = card_mtime(now.0.as_deref());
                    log::info!("Cards (second folder, unified): {now:?}");
                    card = now;
                    attach_card(&mut systems, card.0.as_deref(), &paths);
                    loaded.clear();
                    refresh_overview(&paths, &systems, &done);
                    if done.send(Update::Systems(systems.clone())).is_err() {
                        break;
                    }
                    continue;
                }
            };
            let update = match job {
                Work::Count => {
                    refresh_overview(&paths, &systems, &done);
                    continue;
                }
                Work::Config => Update::Config(SystemCfg::load(&paths.config).ok()),
                Work::Reload(name) => {
                    loaded.remove(&name);
                    pending.push_front(Work::Games {
                        name,
                        background: false,
                    });
                    continue;
                }
                Work::Games { name, .. } => {
                    if !loaded.insert(name.clone()) {
                        continue;
                    }
                    let mut games = systems
                        .iter()
                        .find(|system| system.name == name)
                        .map(|system| {
                            cache::load_games_with_mapper(&paths.cache, system, &|path| {
                                paths.remap(path)
                            })
                        })
                        .unwrap_or_default();
                    for game in &mut games {
                        game.path = paths.remap(&game.path);
                        game.image = game.image.as_deref().map(|path| paths.remap(path));
                        game.video = game.video.as_deref().map(|path| paths.remap(path));
                    }
                    Update::Games(name, games)
                }
                Work::Game {
                    system,
                    rom,
                    entries,
                    error,
                } => {
                    let result = save_game(&paths, &system, &rom, &entries)
                        .map(|()| SystemCfg::load(&paths.config).ok())
                        .map_err(|error| error.to_string());
                    Update::GameSaved(system, rom, error, result)
                }
                Work::Forget { system, rom, error } => {
                    let result = forget_game(&paths, &system, &rom)
                        .map(|()| SystemCfg::load(&paths.config).ok())
                        .map_err(|error| error.to_string());
                    Update::GameSaved(system, rom, error, result)
                }
            };
            if done.send(update).is_err() {
                break;
            }
        }
    });
    Worker { send, ready }
}
/// Urgent selected-system/core work overtakes queued collection resolution.
/// A scan already in flight is allowed to finish; duplicate promotions are skipped.
/// Idle for CARD_POLL: a timeout, to look at the second card.
fn next_work(
    jobs: &Receiver<Work>,
    pending: &mut VecDeque<Work>,
) -> Result<Work, RecvTimeoutError> {
    if pending.is_empty() {
        pending.push_back(jobs.recv_timeout(CARD_POLL)?);
    }
    pending.extend(jobs.try_iter());
    let next = pending
        .iter()
        .position(|job| {
            !matches!(
                job,
                Work::Games {
                    background: true,
                    ..
                }
            )
        })
        .unwrap_or(0);
    pending.remove(next).ok_or(RecvTimeoutError::Disconnected)
}

/// No system.cfg: nothing of the game's own to remove.
fn forget_game(paths: &Paths, system: &str, rom: &str) -> std::io::Result<()> {
    if !paths.config.is_file() {
        return Ok(());
    }
    SystemCfg::remove_game_and_save(&paths.config, &paths.lock, system, rom)
}

fn save_game(
    paths: &Paths,
    system: &str,
    rom: &str,
    entries: &[(&str, String)],
) -> std::io::Result<()> {
    if let Some(parent) = paths.config.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(parent) = paths.lock.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&paths.config)
    {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let keys: Vec<(String, &str)> = entries
        .iter()
        .map(|(key, value)| (rom_key(system, rom, key), value.as_str()))
        .collect();
    for (key, _) in keys.iter().filter(|(_, value)| value.is_empty()) {
        SystemCfg::remove_and_save(&paths.config, &paths.lock, key)?;
    }
    let set: Vec<(&str, &str)> = keys
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| (key.as_str(), *value))
        .collect();
    if set.is_empty() {
        return Ok(());
    }
    SystemCfg::set_many_and_save(&paths.config, &paths.lock, &set)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_system_overtakes_queued_collection_work() {
        let (send, jobs) = mpsc::channel();
        send.send(Work::Games {
            name: "background-one".into(),
            background: true,
        })
        .unwrap();
        send.send(Work::Games {
            name: "background-two".into(),
            background: true,
        })
        .unwrap();
        send.send(Work::Games {
            name: "selected".into(),
            background: false,
        })
        .unwrap();
        let mut pending = std::collections::VecDeque::new();
        assert!(
            matches!(next_work(&jobs,&mut pending),Ok(Work::Games {name,background:false}) if name=="selected")
        );
        assert!(
            matches!(next_work(&jobs,&mut pending),Ok(Work::Games {name,..}) if name=="background-one")
        );
    }
    #[test]
    fn the_time_just_played_is_in_the_first_list() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(root.path().to_owned()));
        let (card, second) = (
            root.path().join("storage/roms/snes"),
            root.path().join("media/roms/snes"),
        );
        for dir in [&card, &second] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(card.join("A.sfc"), b"rom").unwrap();
        fs::write(second.join("B.sfc"), b"rom").unwrap();
        let run = root.path().join("run/archr");
        fs::create_dir_all(&run).unwrap();
        std::os::unix::fs::symlink(root.path().join("media/roms"), run.join("roms2")).unwrap();
        let log = root.path().join("storage/.config/archr");
        let b = second.join("B.sfc");
        for (rom, seconds) in [
            ("/roms/snes/A.sfc", 60),
            ("/storage/roms/snes/A.sfc", 30),
            (b.to_str().unwrap(), 20),
        ] {
            assert!(
                archr_index::playlog::append(&log, "snes", rom, seconds, 1_798_750_000).unwrap()
            );
        }
        let system = SystemDef {
            name: "snes".into(),
            path: card.clone(),
            extensions: vec![".sfc".into()],
            ..Default::default()
        };
        let worker = start(paths, vec![system]);
        worker
            .send
            .send(Work::Games {
                name: "snes".into(),
                background: false,
            })
            .unwrap();
        let games = loop {
            let next = worker
                .ready
                .recv_timeout(std::time::Duration::from_secs(10));
            if let Update::Games(_, games) = next.unwrap() {
                break games;
            }
        };
        let mut times: Vec<_> = games
            .iter()
            .map(|g| (g.name.as_str(), g.details.playtime))
            .collect();
        times.sort();
        assert_eq!(times, [("A", 90), ("B", 20)]);
        assert!(second.join("gamelist.xml").exists());
    }
    #[test]
    fn reload_rescans_a_loaded_system_and_sees_new_art() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(root.path().to_owned()));
        let dir = root.path().join("roms/snes");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Game.sfc"), b"rom").unwrap();
        let system = SystemDef {
            name: "snes".into(),
            path: dir.clone(),
            extensions: vec![".sfc".into()],
            ..Default::default()
        };
        let worker = start(paths, vec![system]);
        let games = |worker: &Worker| loop {
            if let Update::Games(_, games) = worker
                .ready
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap()
            {
                return games;
            }
        };
        let load = || Work::Games {
            name: "snes".into(),
            background: false,
        };
        worker.send.send(load()).unwrap();
        assert_eq!(games(&worker)[0].image, None);
        fs::create_dir_all(dir.join("images")).unwrap();
        fs::write(dir.join("images/Game.png"), b"png").unwrap();
        worker.send.send(Work::Reload("snes".into())).unwrap();
        assert!(games(&worker)[0].image.is_some());
    }
    #[test]
    fn a_system_folder_copied_onto_an_inserted_card_is_counted() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(root.path().to_owned()));
        let sd1 = paths.at("/storage/roms/gba");
        let card = root.path().join("card");
        fs::create_dir_all(&sd1).unwrap();
        fs::create_dir_all(&card).unwrap();
        let link = paths.at(SECOND_CARD);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&card, &link).unwrap();
        let system = SystemDef {
            name: "gba".into(),
            path: sd1,
            extensions: vec![".gba".into()],
            ..Default::default()
        };
        let worker = start(paths.clone(), vec![system]);
        let count = |worker: &Worker| loop {
            if let Update::Overview(overview) =
                worker.ready.recv_timeout(Duration::from_secs(10)).unwrap()
            {
                return overview.systems[0].game_count;
            }
        };
        assert_eq!(count(&worker), 0);
        // The card stays in; its gba folder arrives over the cable later
        // (a later mtime than the one the worker saw).
        std::thread::sleep(Duration::from_millis(20));
        fs::create_dir_all(card.join("gba")).unwrap();
        fs::write(card.join("gba/Game.gba"), b"rom").unwrap();
        assert_eq!(count(&worker), 1);
    }
    #[test]
    fn a_second_card_adds_its_games_and_takes_them_away() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(root.path().to_owned()));
        let sd1 = paths.at("/storage/roms/snes");
        let card = root.path().join("card");
        fs::create_dir_all(&sd1).unwrap();
        fs::create_dir_all(card.join("snes")).unwrap();
        fs::write(sd1.join("A.sfc"), b"rom").unwrap();
        fs::write(card.join("snes/B.sfc"), b"rom").unwrap();
        let system = SystemDef {
            name: "snes".into(),
            path: sd1.clone(),
            extensions: vec![".sfc".into()],
            ..Default::default()
        };
        let worker = start(paths.clone(), vec![system]);
        let next = |worker: &Worker| loop {
            match worker.ready.recv_timeout(Duration::from_secs(10)).unwrap() {
                Update::Games(_, games) => return Err(games),
                Update::Systems(systems) => return Ok(systems),
                _ => {}
            }
        };
        let load = |worker: &Worker| {
            worker.send.send(Work::Reload("snes".into())).unwrap();
            loop {
                if let Err(games) = next(worker) {
                    return games.into_iter().map(|g| g.path).collect::<Vec<_>>();
                }
            }
        };
        assert_eq!(load(&worker), [sd1.join("A.sfc")]);
        // automount publishes the card: the worker notices on its own.
        let link = paths.at(SECOND_CARD);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&card, &link).unwrap();
        let systems = next(&worker).unwrap();
        assert_eq!(systems[0].external, Some(card.join("snes")));
        assert_eq!(load(&worker), [sd1.join("A.sfc"), card.join("snes/B.sfc")]);
        // Unified: automount drops the link and joins the cards under
        // /storage/roms; the library reads that folder alone.
        fs::remove_file(&link).unwrap();
        fs::create_dir_all(paths.at("/proc")).unwrap();
        let mounts = paths.at("/proc/mounts");
        fs::write(&mounts, "archr-roms /storage/roms fuse.mergerfs rw 0 0\n").unwrap();
        assert_eq!(next(&worker).unwrap()[0].external, None);
        assert_eq!(load(&worker), [sd1.join("A.sfc")]);
        // The card pulled while joined: only the union goes, and the
        // library reloads although no second folder came or went.
        fs::write(&mounts, "").unwrap();
        assert_eq!(next(&worker).unwrap()[0].external, None);
        assert_eq!(load(&worker), [sd1.join("A.sfc")]);
    }
}
