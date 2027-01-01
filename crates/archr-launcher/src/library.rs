//! Lazy library adapter for the navigation model.
use crate::{
    handoff::{catalog_command, launch_command_with, netplay_command, write_next},
    paths::Paths,
    persistence::StoreWriter,
    state::{App, DataSource, Outcome},
    store::{game_key, Place, Store},
    worker::{self, Update, Work, Worker},
};
use archr_config::SystemCfg;
use archr_index::{
    cache::{self, Overview, SystemEntry},
    Game, SystemDef,
};
use archr_ui::{i18n::Message, startup::StartupTrace, startup_phase};
use std::collections::HashMap;

const PLAYER: &str = "/usr/bin/start_archplayer.sh";

/// The native player lives alongside module apps, even without a ROM or a
/// module host. Module refreshes must preserve its row.
pub fn app_rows(paths: &Paths, mut modules: Vec<archr_ui::apps::Row>) -> Vec<archr_ui::apps::Row> {
    use archr_ui::apps;
    if paths.at(PLAYER).is_file() {
        modules.insert(0, apps::Row {
            key: apps::row(apps::PLAYER),
            name: "Archer Player".into(),
            subtitle: String::new(),
            summary: String::new(),
            icon: Some(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M10 8l6 4-6 4z"/></svg>"#.into()),
            art: None,
        });
    }
    modules
}

pub struct Library {
    pub paths: Paths,
    pub ready: bool,
    pub counts_known: bool,
    pub banner: Option<Message>,
    pub pending_writes: usize,
    pub write_failed: bool,
    /// What the modules chose for the next launch only.
    pub tune: crate::modules::Tune,
    /// The save state the next launch starts from.
    pub entry: Option<crate::saves::Entry>,
    /// The native player and the active module apps (API 4).
    pub apps: Vec<archr_ui::apps::Row>,
    moonlight_available: bool,
    overview: Overview,
    definitions: Vec<SystemDef>,
    games: HashMap<String, Vec<Game>>,
    origins: HashMap<String, Vec<(String, usize)>>,
    members: HashMap<String, (String, usize)>,
    requested: HashMap<String, bool>,
    config: Option<SystemCfg>,
    overrides: HashMap<(String, String), (String, String)>,
    /// MangoHud and a port's compatibility chosen per game, until
    /// system.cfg is read back.
    mangohud: HashMap<(String, String), String>,
    /// NPU upscaling chosen per game, likewise.
    npu: HashMap<(String, String), String>,
    /// The output scale chosen per game, likewise.
    output: HashMap<(String, String), String>,
    refresh: HashMap<(String, String), String>,
    compat: HashMap<(String, String), String>,
    store: Store,
    store_writer: Option<StoreWriter>,
    worker: Option<Worker>,
    /// Settings › Launcher › Show empty systems.
    pub show_empty: bool,
    /// Systems whose output scale starts at half (`archr-output-scale systems`).
    pub output_half: Vec<String>,
    /// The theme lists the collections last.
    pub collections_last: bool,
    /// Bumped by every new overview: a resync is over once it moves.
    pub overview_seq: u64,
}
impl Library {
    /// What it holds, as "systems 124 lists 3 games 812 ..." (the black box's).
    pub fn stats(&self) -> String {
        format!(
            "systems {} lists {} games {} origins {} members {} apps {} favs {} recent {} writes {}",
            self.overview.systems.len(),
            self.games.len(),
            self.games.values().map(Vec::len).sum::<usize>(),
            self.origins.values().map(Vec::len).sum::<usize>(),
            self.members.len(),
            self.apps.len(),
            self.store.favorites_len(),
            self.store.recent_len(),
            self.pending_writes
        )
    }
    /// Only the overview and (on a cold start) system names are read here.
    pub fn initial(paths: Paths) -> Self {
        Self::initial_traced(paths, StartupTrace::default())
    }
    pub fn initial_traced(paths: Paths, trace: StartupTrace) -> Self {
        let cached = cache::load_overview(&paths.cache);
        startup_phase!(trace, "overview cache read");
        // Tiny file, read in the startup worker alongside video setup: the first
        // frame already shows the user's order, and the Store is complete before
        // any input can change it.
        let store = Store::load(&paths.store);
        startup_phase!(trace, "store read");
        let counts_known = cached.is_some();
        let (definitions, banner) = if counts_known {
            (Vec::new(), None)
        } else {
            let definitions = worker::definitions(&paths);
            startup_phase!(trace, "system definitions read");
            match definitions {
                Ok(defs) => (defs, None),
                Err(error) => {
                    log::warn!("Cannot load systems: {error}");
                    (Vec::new(), Some(Message::new("error.systems")))
                }
            }
        };
        let banner = banner.or_else(|| {
            store
                .load_error
                .is_some()
                .then(|| Message::new("error.store_load"))
        });
        let mut overview = cached.unwrap_or_else(|| Overview {
            systems: definitions
                .iter()
                .map(|system| SystemEntry {
                    name: system.name.clone(),
                    fullname: system.fullname.clone(),
                    game_count: 1,
                    dir_mtime: 0,
                    source_fingerprint: 0,
                })
                .collect(),
        });
        let moonlight_available = paths.at("/usr/bin/moonlight").is_file();
        crate::moonlight::collection(&mut overview, moonlight_available);
        Self {
            moonlight_available,
            apps: app_rows(&paths, Vec::new()),
            paths,
            ready: false,
            counts_known,
            banner,
            pending_writes: 0,
            write_failed: false,
            tune: Default::default(),
            entry: None,
            overview,
            definitions,
            games: HashMap::new(),
            origins: HashMap::new(),
            requested: HashMap::new(),
            members: HashMap::new(),
            config: None,
            overrides: HashMap::new(),
            mangohud: HashMap::new(),
            npu: HashMap::new(),
            output: HashMap::new(),
            refresh: HashMap::new(),
            compat: HashMap::new(),
            store,
            store_writer: None,
            worker: None,
            show_empty: false,
            output_half: Vec::new(),
            collections_last: false,
            overview_seq: 0,
        }
    }
    /// The Modules row's list: the modules on with a Settings page.
    pub fn modules(&self) -> &[Game] {
        self.games(archr_ui::modules::SYSTEM)
    }
    /// A new Modules list (`modules::View::listed_games`); the row goes
    /// away while it is empty.
    pub fn set_modules(&mut self, games: Vec<Game>) {
        archr_ui::modules::collection(&mut self.overview.systems, games.len());
        if games.is_empty() {
            self.games.remove(archr_ui::modules::SYSTEM);
        } else {
            self.games
                .insert(archr_ui::modules::SYSTEM.to_owned(), games);
        }
    }
    pub fn start(&mut self) {
        self.store_writer = Some(StoreWriter::new(self.paths.store.clone()));
        self.worker = Some(worker::start(self.paths.clone(), self.definitions.clone()));
    }
    pub fn ensure(&mut self, system: &str) {
        if !self.ready {
            return;
        }
        if let Some(keys) = self.collection_keys(system) {
            let names: Vec<_> = keys
                .iter()
                .filter_map(|key| key.split_once('/').map(|(name, _)| name.to_owned()))
                .collect();
            for name in names {
                self.ensure_system(&name, true);
            }
            if !self.origins.contains_key(system) {
                self.origins.insert(system.to_owned(), Vec::new());
                self.refresh_collection(system);
            }
        } else if !system.starts_with('@') {
            self.ensure_system(system, false);
        }
    }
    fn ensure_system(&mut self, system: &str, background: bool) {
        if self.games.contains_key(system)
            || self
                .requested
                .get(system)
                .is_some_and(|urgent| background || *urgent)
        {
            return;
        }
        let work = Work::Games {
            name: system.to_owned(),
            background,
        };
        if self.send(work).is_ok() {
            self.requested.insert(system.to_owned(), !background);
        }
    }
    /// After scraping: rescan the systems already loaded, off-thread. The old
    /// list stays on screen until the new one arrives; the media fingerprint
    /// changed, so the worker rebuilds the cache instead of reusing it.
    pub fn reload(&mut self, systems: &[String]) {
        for name in systems {
            if (self.games.contains_key(name) || self.requested.contains_key(name))
                && self.send(Work::Reload(name.clone())).is_ok()
            {
                self.requested.insert(name.clone(), true);
            }
        }
    }
    /// Folders another program changed (the panel's page): their lists are
    /// read again if they were read before, and the counts follow.
    pub fn folders_changed(&mut self, folders: &[String]) {
        let named = |d: &&SystemDef| {
            let folder = d.path.file_name().and_then(|f| f.to_str());
            folder.is_some_and(|f| folders.iter().any(|c| c == f))
        };
        let systems: Vec<String> = self
            .definitions
            .iter()
            .filter(named)
            .map(|d| d.name.clone())
            .collect();
        if systems.is_empty() {
            return;
        }
        self.reload(&systems);
        let _ = self.send(Work::Count);
    }
    /// Settings › Launcher › Resync: the cached lists and counts are
    /// dropped, then every list already read and the counts are read again
    /// from the folders, off-thread. The old lists stay on screen meanwhile.
    pub fn resync(&mut self) {
        let cache = &self.paths.cache;
        if let Ok(entries) = std::fs::read_dir(cache.join("systems")) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let _ = std::fs::remove_file(cache.join(cache::OVERVIEW_FILE));
        let names: Vec<_> = self
            .games
            .keys()
            .chain(self.requested.keys())
            .filter(|name| !name.starts_with('@'))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        for name in names {
            if self.send(Work::Reload(name.clone())).is_ok() {
                self.requested.insert(name, true);
            }
        }
        let _ = self.send(Work::Count);
    }
    /// Every game the overview counts.
    pub fn game_total(&self) -> usize {
        self.overview
            .systems
            .iter()
            .filter(|system| !system.name.starts_with('@'))
            .map(|system| system.game_count as usize)
            .sum()
    }
    /// Favorites and recents whose file is gone from the cards.
    pub fn missing_games(&self) -> Vec<String> {
        self.store
            .missing(&self.definitions, |path| self.paths.remap(path).exists())
    }
    /// Takes them off favorites and recents; how many went.
    pub fn prune_missing(&mut self) -> usize {
        let missing = self.missing_games();
        if !missing.is_empty() {
            self.store.forget(&missing);
            self.rebuild_collections();
            self.queue_store();
        }
        missing.len()
    }
    pub fn clear_recent(&mut self) {
        self.store.clear_recent();
        self.rebuild_collections();
        self.queue_store();
    }
    pub fn hidden_count(&self) -> usize {
        self.store.hidden().len()
    }
    pub fn recent_count(&self) -> usize {
        self.store.recent().len()
    }
    /// Settings › Launcher › Restore: order, hidden systems, folders and the
    /// Start row back to their defaults.
    /// One more launch of `game`: its `playcount` and `lastplayed` in the
    /// gamelist, as EmulationStation keeps them (`${game.playcount}`). A
    /// gamelist that cannot be written only loses the count.
    fn count_play(&mut self, system: &str, game: usize) {
        let Some(found) = self.games.get_mut(system).and_then(|g| g.get_mut(game)) else {
            return;
        };
        found.details.playcount = found.details.playcount.saturating_add(1);
        let (rom, count) = (found.path.clone(), found.details.playcount);
        let Some(definition) = self.definitions.iter().find(|d| d.name == system) else {
            return;
        };
        let root = definition.root_of(&rom).to_path_buf();
        let rom = if rom.is_absolute() {
            rom
        } else {
            root.join(rom)
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let update = archr_index::GameUpdate {
            rom,
            fields: vec![
                ("playcount", count.to_string()),
                ("lastplayed", es_time(now)),
            ],
        };
        if let Err(error) = archr_index::update_gamelist(&root, &[update], true) {
            log::warn!("Cannot count the play in {}: {error}", root.display());
        }
    }
    pub fn restore_defaults(&mut self) {
        self.store.restore_defaults();
        self.queue_store();
    }
    /// After favorites or recents changed in bulk: every list's star, then
    /// both collections built again.
    fn rebuild_collections(&mut self) {
        for games in self.games.values_mut() {
            for game in games.iter_mut() {
                game.favorite = false;
            }
        }
        for (key, (system, index)) in &self.members {
            if self.store.is_favorite(key) {
                if let Some(game) = self.games.get_mut(system).and_then(|g| g.get_mut(*index)) {
                    game.favorite = true;
                }
            }
        }
        for name in ["@favorites", "@recent"] {
            if self.origins.get_mut(name).map(Vec::clear).is_some() {
                self.games.remove(name);
            }
            self.refresh_collection(name);
        }
    }
    /// A module installed or removed a game of `system`: its list and the
    /// counts are read again, even for a system never opened (it may just
    /// have got its first game).
    pub fn installed(&mut self, system: &str) {
        if self.send(Work::Reload(system.to_owned())).is_ok() {
            self.requested.insert(system.to_owned(), true);
        }
        let _ = self.send(Work::Count);
    }
    /// Ports-panfrost and Ports-libmali: the port's title and the driver it
    /// needs, when that is not the GPU driver set.
    pub fn needs_driver(
        &self,
        system: &str,
        game: usize,
    ) -> Option<(String, archr_ui::state::GpuDriver)> {
        use archr_ui::{settings::Id, state::GpuDriver};
        let game = self.games(system).get(game).filter(|_| system == "ports")?;
        let driver = SystemCfg::load(&self.paths.config)
            .ok()
            .and_then(|cfg| cfg.get_setting(Id::Gpu.key(), None, None))
            .unwrap_or_else(|| Id::Gpu.default_value().into());
        let needed = if driver == "libmali" {
            crate::panfrost::needed(&game.path, &self.paths.at(crate::panfrost::LIST))
                .then_some(GpuDriver::Panfrost)
        } else {
            crate::panfrost::needs_libmali(&game.path, &self.paths.at(crate::panfrost::LIBMALI))
                .then_some(GpuDriver::Libmali)
        };
        needed.map(|driver| (game.name.clone(), driver))
    }
    /// Ports-compat: whether this port asks before it opens, because it runs
    /// in compatibility mode and was not seen as it is now. A choice made in
    /// the game menu this session answers before system.cfg has it.
    pub fn compat_notice(&self, system: &str, game: usize) -> bool {
        use crate::compat_notice as notice;
        let Some(port) = self.games(system).get(game).filter(|_| system == "ports") else {
            return false;
        };
        let script = &port.path;
        let rom = self.rom_name(system, game).unwrap_or_default();
        let runs = match self
            .compat
            .get(&(system.to_owned(), rom))
            .map(String::as_str)
        {
            Some("debian" | "on" | "1") => true,
            Some("native" | "off" | "0") => false,
            _ => notice::runs_in_compat(&self.paths, script),
        };
        let now = notice::fingerprint(script);
        let seen = notice::seen(&self.paths.store.join(notice::SEEN), script);
        notice::should_show(runs, seen.as_deref(), now.as_deref())
    }
    /// Ports-compat answered with A: this port, as it is now, was seen.
    pub fn compat_seen(&self, system: &str, game: usize) {
        use crate::compat_notice as notice;
        let Some(port) = self.games(system).get(game) else {
            return;
        };
        if let Some(print) = notice::fingerprint(&port.path) {
            let file = self.paths.store.join(notice::SEEN);
            if let Err(error) = notice::remember(&file, &port.path, &print) {
                log::warn!("Cannot keep {}: {error}", file.display());
            }
        }
    }
    /// Launch choices saved elsewhere (the Games settings page) apply next launch.
    pub fn reload_config(&self) {
        if let Err(error) = self.send(Work::Config) {
            log::warn!("Cannot reload system.cfg: {error}");
        }
    }
    fn send(&self, work: Work) -> Result<(), String> {
        let worker = self.worker.as_ref().ok_or("error.index")?;
        worker.send.send(work).map_err(|error| error.to_string())
    }
    fn collection_keys(&self, name: &str) -> Option<&[String]> {
        match name {
            "@favorites" => Some(self.store.favorites()),
            "@recent" => Some(self.store.recent()),
            _ => None,
        }
    }
    pub fn loading(&self, system: &str) -> bool {
        if let Some(keys) = self.collection_keys(system) {
            keys.iter()
                .filter_map(|key| key.split_once('/'))
                .any(|(name, _)| !self.games.contains_key(name))
        } else {
            !self.games.contains_key(system)
        }
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Some(update) = self
            .worker
            .as_ref()
            .and_then(|worker| worker.ready.try_recv().ok())
        {
            match update {
                Update::Boot {
                    systems,
                    config,
                    banner,
                } => {
                    self.definitions = systems;
                    self.config = config;
                    if self.store.migrate(&self.definitions) {
                        self.queue_store();
                    }
                    if banner.is_some() {
                        self.banner = banner;
                    }
                    self.ready = true;
                }
                // Lists already shown are read again; the old ones stay
                // on screen until each new one arrives.
                Update::Systems(systems) => {
                    self.definitions = systems;
                    let names: Vec<_> = self.definitions.iter().map(|s| s.name.clone()).collect();
                    self.reload(&names);
                }
                Update::Overview(overview) => {
                    self.overview = overview;
                    crate::moonlight::collection(&mut self.overview, self.moonlight_available);
                    let listed = self.modules().len();
                    archr_ui::modules::collection(&mut self.overview.systems, listed);
                    self.counts_known = true;
                    self.overview_seq += 1;
                }
                Update::Games(system, games) => self.put_games(system, games),
                // A failed read keeps the last good snapshot.
                Update::Config(config) => {
                    if config.is_some() {
                        self.config = config;
                    }
                }
                Update::GameSaved(system, rom, banner, result) => {
                    self.pending_writes = self.pending_writes.saturating_sub(1);
                    match result {
                        Ok(config) => self.config = config,
                        Err(error) => {
                            let key = (system, rom);
                            self.overrides.remove(&key);
                            self.mangohud.remove(&key);
                            self.npu.remove(&key);
                            self.output.remove(&key);
                            self.compat.remove(&key);
                            log::warn!("Cannot save the game's setting: {error}");
                            self.banner = Some(Message::new(banner));
                            self.write_failed = true;
                        }
                    }
                }
            }
            changed = true;
        }
        while let Some(error) = self.store_writer.as_ref().and_then(StoreWriter::error) {
            log::warn!("Cannot save favorites/history: {error}");
            self.banner = Some(Message::new("error.store_save"));
            changed = true;
        }
        changed
    }
    pub fn handle(&mut self, outcome: Outcome, controllers: &str) -> Result<bool, String> {
        match outcome {
            Outcome::None
            | Outcome::Settings
            | Outcome::Updates
            | Outcome::Open(_)
            | Outcome::OpenNetplay
            | Outcome::IdlePreview
            | Outcome::Moonlight
            | Outcome::Rescrape { .. }
            | Outcome::Achievements { .. }
            | Outcome::SkipResume
            | Outcome::Module(_) => {}
            Outcome::HideSystem(row) => {
                self.store.hide(&row);
                self.queue_store();
            }
            Outcome::ShowSystems => {
                self.store.show_all();
                self.queue_store();
            }
            Outcome::ShowFolders { system, on } => {
                self.store.set_folders(&system, on);
                self.queue_store();
            }
            Outcome::FavoritesFirst(on) => {
                self.store.set_favorites_first(on);
                self.queue_store();
            }
            Outcome::ForgetRecent { system, game } => {
                let key = self.game_key(&system, game).ok_or("error.game_missing")?;
                self.store.forget_recent(&key);
                self.refresh_collection("@recent");
                self.queue_store();
            }
            Outcome::ToggleFavorite { system, game } => {
                let key = self.game_key(&system, game).ok_or("error.game_missing")?;
                self.store.toggle_favorite(&key);
                let favorite = self.store.is_favorite(&key);
                self.games.get_mut(&system).unwrap()[game].favorite = favorite;
                if let Some(index) = self.origins.get("@recent").and_then(|origins| {
                    origins
                        .iter()
                        .position(|origin| origin.0 == system && origin.1 == game)
                }) {
                    self.games.get_mut("@recent").unwrap()[index].favorite = favorite;
                }
                self.queue_store();
                self.refresh_collection("@favorites");
            }
            Outcome::SetCore {
                system,
                game,
                emulator,
                core,
            } => {
                let rom = self.rom_name(&system, game)?;
                self.overrides.insert(
                    (system.clone(), rom.clone()),
                    (emulator.clone(), core.clone()),
                );
                let entries = vec![("emulator", emulator), ("core", core)];
                self.save_game(system, rom, entries, "error.core_save")?;
            }
            Outcome::SetMangohud {
                system,
                game,
                value,
            } => {
                let rom = self.rom_name(&system, game)?;
                self.mangohud
                    .insert((system.clone(), rom.clone()), value.clone());
                let entries = vec![(MANGOHUD, value)];
                self.save_game(system, rom, entries, "error.mangohud_save")?;
            }
            Outcome::SetNpu {
                system,
                game,
                value,
            } => {
                let rom = self.rom_name(&system, game)?;
                self.npu
                    .insert((system.clone(), rom.clone()), value.clone());
                let entries = vec![(NPU, value)];
                self.save_game(system, rom, entries, "error.npu_save")?;
            }
            Outcome::SetOutputScale {
                system,
                game,
                value,
            } => {
                let rom = self.rom_name(&system, game)?;
                self.output
                    .insert((system.clone(), rom.clone()), value.clone());
                let entries = vec![(OUTPUT_SCALE, value)];
                self.save_game(system, rom, entries, "error.output_scale_save")?;
            }
            Outcome::SetRefreshRate {
                system,
                game,
                value,
            } => {
                let rom = self.rom_name(&system, game)?;
                self.refresh
                    .insert((system.clone(), rom.clone()), value.clone());
                let entries = vec![(REFRESH_RATE, value)];
                self.save_game(system, rom, entries, "error.refresh_rate_save")?;
            }
            Outcome::SetCoreOption {
                system,
                game,
                key,
                value,
            } => self.set_core_option(&system, game, &key, &value)?,
            Outcome::SetCompat {
                system,
                game,
                value,
            } => {
                let rom = self.rom_name(&system, game)?;
                self.compat
                    .insert((system.clone(), rom.clone()), value.clone());
                self.save_game(system, rom, vec![(COMPAT, value)], "error.compat_save")?;
            }
            Outcome::ArcherPlayer => {
                let start = self.paths.at(PLAYER);
                if !start.is_file() {
                    return Err("error.operation".into());
                }
                let command = crate::handoff::quote(start.to_str().ok_or("error.operation")?);
                self.flush_store()?;
                write_next(&self.paths.run, &command).map_err(|error| error.to_string())?;
                return Ok(true);
            }
            Outcome::SystemApp(start) => {
                // Only a start script the launcher knows, never a path a
                // module chose; an older system lacks it.
                let known = start
                    .to_str()
                    .filter(|_| archr_ui::apps::system_app_of(&start).is_some())
                    .ok_or("error.operation")?;
                let script = self.paths.at(known);
                if !script.is_file() {
                    return Err(crate::modules::system_app::MISSING.into());
                }
                let command = crate::handoff::quote(script.to_str().ok_or("error.operation")?);
                self.flush_store()?;
                write_next(&self.paths.run, &command).map_err(|error| error.to_string())?;
                return Ok(true);
            }
            Outcome::MoonlightStream(stream) => {
                let command = crate::moonlight::stream_command(&self.paths, &stream)?;
                self.flush_store()?;
                write_next(&self.paths.run, &command).map_err(|error| error.to_string())?;
                return Ok(true);
            }
            Outcome::Launch { system, game } => {
                let tune = std::mem::take(&mut self.tune);
                // The state is for this launch of this game only: taken
                // first, so no failure below leaves it for another.
                let entry = self.entry.take().filter(|entry| {
                    entry.system == system
                        && self.games(&system).get(game).map(|g| &g.path) == Some(&entry.rom)
                });
                let mut command = self.launch_command(&system, game, controllers)?;
                // runemu.sh runs the governor as a function name: only the
                // known ones, and only on its own command line. The ceiling
                // is a number it checks against the CPU's own frequencies.
                if self.current_core(&system, game).is_some() {
                    if let Some(governor) = tune
                        .governor
                        .filter(|g| crate::modules::manifest::GOVERNORS.contains(&g.as_str()))
                    {
                        command.push_str(&format!(" --governor={governor}"));
                    }
                    if let Some(khz) = tune.cpu_max_khz {
                        command.push_str(&format!(" --cpu-max={khz}"));
                    }
                    if tune.measure {
                        command.push_str(" --measure");
                    }
                }
                // The saves worker backed up the cartridge save already.
                if let Some(entry) = entry {
                    if self.current_core(&system, game).is_some() {
                        command.push(' ');
                        command.push_str(&crate::handoff::quote(&entry.argument));
                    }
                }
                let key = self.game_key(&system, game).ok_or("error.game_missing")?;
                if !self.is_tools(&system) {
                    self.store.push_recent(&key);
                    self.refresh_collection("@recent");
                }
                self.count_play(&system, game);
                self.flush_store()?;
                write_next(&self.paths.run, &command).map_err(|error| error.to_string())?;
                return Ok(true);
            }
            Outcome::Netplay(join) => {
                let nickname = self
                    .config
                    .as_ref()
                    .and_then(|config| config.get_setting("global.netplay.nickname", None, None))
                    .unwrap_or_else(|| "ArcherOS Player".to_owned());
                let runemu = self.paths.at("/usr/bin/runemu.sh");
                let game = (&*join.system, &*join.core, &*join.emulator, controllers);
                let peer = (&*join.ip, join.port, &*nickname, &*join.session);
                let command = netplay_command(&runemu, &join.rom, game, peer, join.spectate)
                    .map_err(|error| error.to_string())?;
                self.flush_store()?;
                write_next(&self.paths.run, &command).map_err(|error| error.to_string())?;
                return Ok(true);
            }
            Outcome::SetOrder(order) => {
                // The default arrangement is stored as no custom order.
                if order.is_empty() || order == App::default_rows(self) {
                    self.store.clear_order();
                } else {
                    let overview = &self.overview;
                    let exist = |id: &str| {
                        id.starts_with('@') || overview.systems.iter().any(|s| s.name == id)
                    };
                    self.store.set_order(order, exist);
                }
                self.queue_store();
            }
            Outcome::Action(_)
            | Outcome::ToggleWifi
            | Outcome::ToggleBluetooth
            | Outcome::Eject(_)
            | Outcome::PlayFrom { .. }
            | Outcome::Continue { .. }
            | Outcome::Delete { .. }
            | Outcome::UseShot { .. }
            | Outcome::Convert(_)
            | Outcome::ReportsNotice(_)
            | Outcome::LauncherChoice(_)
            | Outcome::SwitchGpu(_)
            | Outcome::LaunchCompat { .. }
            | Outcome::AskRemove { .. }
            | Outcome::Remove(_)
            | Outcome::AskRestore { .. }
            | Outcome::Restore(_)
            | Outcome::Launcher(_) => return Err("error.operation".to_owned()),
        }
        Ok(false)
    }
    /// Emulated systems use the runemu contract; systems without emulators
    /// (tools, moonlight) run their catalog `<command>`.
    fn launch_command(
        &self,
        system: &str,
        game: usize,
        controllers: &str,
    ) -> Result<String, String> {
        let rom = &self
            .games(system)
            .get(game)
            .ok_or("error.game_missing")?
            .path;
        if let Some((emulator, core)) = self.current_core(system, game) {
            let runemu = self.paths.at("/usr/bin/runemu.sh");
            return launch_command_with(&runemu, rom, system, &core, &emulator, controllers)
                .map_err(|error| error.to_string());
        }
        let template = self
            .definition(system)
            .map(|definition| definition.command.as_str())
            .filter(|command| !command.is_empty())
            .ok_or("error.no_core")?;
        catalog_command(template, rom, system).map_err(|error| {
            log::warn!("Cannot launch {system}: {error}");
            "error.no_core".to_owned()
        })
    }
    pub fn shortcuts(&self) -> &archr_ui::shortcuts::Saved {
        self.store.shortcuts()
    }
    /// The START menu's row as arranged in Settings, saved with the rest.
    pub fn set_shortcuts(&mut self, shortcuts: archr_ui::shortcuts::Saved) {
        self.store.set_shortcuts(shortcuts);
        self.queue_store();
    }
    fn queue_store(&self) {
        if let Some(writer) = &self.store_writer {
            writer.queue(self.store.clone());
        }
    }
    /// Closing also waits for queued favorite/import snapshots.
    pub fn finish(&self) -> Result<(), String> {
        if self.ready {
            self.flush_store()
        } else {
            Ok(())
        }
    }
    fn flush_store(&self) -> Result<(), String> {
        if !self.ready {
            return Err("error.loading".to_owned());
        }
        self.store_writer
            .as_ref()
            .ok_or("error.persistence")?
            .flush(self.store.clone())
    }
    /// What the Saves and Screenshots screens need to know about a game.
    pub fn progress_game(&self, system: &str, index: usize) -> Option<crate::saves::Game> {
        let game = self.games(system).get(index)?;
        Some(crate::saves::Game {
            system: system.to_owned(),
            index,
            rom: game.path.clone(),
            emulator: self.current_core(system, index),
            details: game.details.screenshot.clone(),
            root: self.definition(system)?.root_of(&game.path).to_owned(),
        })
    }
    fn definition(&self, name: &str) -> Option<&SystemDef> {
        self.definitions.iter().find(|system| system.name == name)
    }
    /// The game with this key, when it opens through runemu.sh: an emulated
    /// game, never a tool or a port. Unloaded systems start loading.
    pub fn emulated(&mut self, system: &str, key: &str) -> Option<usize> {
        if system.starts_with('@') || self.is_tools(system) {
            return None;
        }
        self.ensure(system);
        let index = (0..self.games(system).len())
            .find(|&n| self.game_key(system, n).as_deref() == Some(key))?;
        self.current_core(system, index).map(|_| index)
    }
    /// Any game with this key (a port an app installed); its system loads.
    pub fn find(&mut self, system: &str, key: &str) -> Option<usize> {
        self.ensure(system);
        (0..self.games(system).len()).find(|&n| self.game_key(system, n).as_deref() == Some(key))
    }
    /// Keeps where this launch was chosen (`App::place`), by the game's key,
    /// for the next start. A launch from no list or row (the switcher, the
    /// resume) comes back to the launched game's own system.
    pub fn remember_place(
        &mut self,
        place: Option<(String, Option<usize>)>,
        launched: (&str, usize),
    ) {
        let (row, game) = place.unwrap_or_else(|| (launched.0.to_owned(), Some(launched.1)));
        let game = game.and_then(|n| {
            let (system, index) = self.origin(&row, n)?;
            self.game_key(&system, index)
        });
        self.store.set_place(Some(Place { row, game }));
    }
    pub fn place(&self) -> Option<&Place> {
        self.store.place()
    }
    /// The place's game in its row's list, once that list is loaded (None
    /// until then); Some(None) when the place has no game or it is gone.
    pub fn locate(&mut self, place: &Place) -> Option<Option<usize>> {
        let Some(key) = &place.game else {
            return Some(None);
        };
        // A row taken off the systems screen opens no list.
        if !App::system_rows(self).contains(&place.row) {
            return Some(None);
        }
        self.ensure(&place.row);
        if self.loading(&place.row) {
            return None;
        }
        Some((0..self.games(&place.row).len()).find(|&n| {
            self.origin(&place.row, n)
                .and_then(|(system, index)| self.game_key(&system, index))
                .as_ref()
                == Some(key)
        }))
    }
    pub fn game_key(&self, system: &str, index: usize) -> Option<String> {
        game_key(
            self.definition(system)?,
            &self.games(system).get(index)?.path,
        )
    }
    /// A system's list, new or read again; favorites and recents follow.
    fn put_games(&mut self, system: String, mut games: Vec<Game>) {
        // A rescan may hold other games (a card came or left).
        self.members.retain(|_, origin| origin.0 != system);
        if let Some(definition) = self.definitions.iter().find(|sys| sys.name == system) {
            if self.store.import_games(definition, &games) {
                self.queue_store();
            }
            for (index, game) in games.iter_mut().enumerate() {
                if let Some(key) = game_key(definition, &game.path) {
                    game.favorite = self.store.is_favorite(&key);
                    self.members.insert(key, (system.clone(), index));
                }
            }
        }
        let replaced = self.games.insert(system, games).is_some();
        for name in ["@favorites", "@recent"] {
            // A rescan moves indices: rebuild instead of reusing payloads.
            if replaced && self.origins.get_mut(name).map(Vec::clear).is_some() {
                self.games.remove(name);
            }
            self.refresh_collection(name);
        }
    }
    /// The card folder `rom` of `system` is in.
    fn root(&self, system: &str, rom: &std::path::Path) -> Option<std::path::PathBuf> {
        self.definition(system)?
            .roots()
            .map(|root| self.paths.remap(root))
            .find(|root| rom.starts_with(root))
    }
    /// The game menu's Delete: what would go with this game, for the question.
    pub fn removal(&self, system: &str, index: usize) -> Option<archr_ui::state::Removal> {
        let game = self.games(system).get(index)?;
        let root = self.root(system, &game.path)?;
        let port = system == "ports";
        let plan = crate::remove::plan(&root, game, port);
        Some(archr_ui::state::Removal {
            system: system.to_owned(),
            rom: game.path.clone(),
            name: game.name.clone(),
            port,
            shown: plan.shown(root.parent().unwrap_or(&root)),
            media: plan.media,
            paths: plan.paths,
            on_action: false,
        })
    }
    /// Deletes what the question showed. Once the game's file is gone it
    /// leaves its list, its gamelist, the favorites and the recent games at
    /// once; the list is read again behind. Err: the toast's detail.
    pub fn remove(&mut self, removal: &archr_ui::state::Removal) -> Result<(), &'static str> {
        let system = &removal.system;
        // A card taken out: nothing to do, nothing forgotten.
        let root = self
            .root(system, &removal.rom)
            .filter(|root| root.is_dir())
            .ok_or("remove.gone")?;
        if !removal
            .paths
            .iter()
            .all(|p| crate::remove::inside(&root, p))
        {
            return Err("remove.failed");
        }
        let result = crate::remove::delete(&removal.paths);
        if !matches!(result, Err((false, _))) {
            let rom = std::slice::from_ref(&removal.rom);
            if let Err(error) = archr_index::remove_games(&root, rom) {
                log::warn!(
                    "Cannot take {} off the gamelist: {error}",
                    removal.rom.display()
                );
            }
            self.forget_game(system, &removal.rom);
        }
        result.map_err(|(_, error)| match error.raw_os_error() {
            Some(libc::EROFS | libc::EACCES | libc::EPERM) => "remove.read_only",
            Some(libc::ENOENT | libc::ENODEV | libc::EIO) => "remove.gone",
            _ => "remove.failed",
        })
    }
    /// The game menu's "Restore this game's settings": what the game has of
    /// its own, for the question (empty: nothing to restore).
    pub fn restore_plan(&self, system: &str, index: usize) -> Option<archr_ui::state::Restore> {
        let game = self.games(system).get(index)?;
        let rom = self.rom_name(system, index).ok()?;
        let files = self.own_files(system, &game.path);
        let folder = self.folder_files(system, &game.path);
        Some(archr_ui::state::Restore {
            system: system.to_owned(),
            rom: game.path.clone(),
            name: game.name.clone(),
            shown: files.into_iter().map(|(_, shown)| shown).collect(),
            folder: folder.into_iter().map(|(_, shown)| shown).collect(),
            keys: self.own_keys(system, &rom).len(),
            on_action: false,
        })
    }
    /// Takes away what the game has of its own, as found now (the question
    /// may be old): RetroArch's files at once, the launcher's keys in
    /// system.cfg through the worker, after any choice still queued there.
    /// Saves and states stay. Err: the toast's detail.
    pub fn restore(&mut self, plan: &archr_ui::state::Restore) -> Result<(), &'static str> {
        let system = plan.system.clone();
        let index = self
            .games(&system)
            .iter()
            .position(|g| g.path == plan.rom)
            .ok_or("remove.gone")?;
        let rom = self.rom_name(&system, index).map_err(|_| "remove.gone")?;
        crate::restore::remove(&self.own_files(&system, &plan.rom))?;
        // The folder's files only when the question named them.
        if !plan.folder.is_empty() {
            crate::restore::remove(&self.folder_files(&system, &plan.rom))?;
        }
        let key = (system.clone(), rom.clone());
        self.overrides.remove(&key);
        self.mangohud.remove(&key);
        self.npu.remove(&key);
        self.output.remove(&key);
        self.compat.remove(&key);
        self.send(Work::Forget {
            system,
            rom,
            error: "error.restore_save",
        })
        .map_err(|_| "remove.failed")?;
        self.pending_writes += 1;
        self.write_failed = false;
        Ok(())
    }
    /// The game's own keys in system.cfg, and the choices made in the menu
    /// still on their way there.
    fn own_keys(&self, system: &str, rom: &str) -> Vec<String> {
        let mut keys = self
            .config
            .as_ref()
            .map(|cfg| cfg.game_keys(system, rom))
            .unwrap_or_default();
        let key = (system.to_owned(), rom.to_owned());
        let queued = [
            (self.overrides.contains_key(&key), "core"),
            (self.mangohud.contains_key(&key), MANGOHUD),
            (self.npu.contains_key(&key), NPU),
            (self.output.contains_key(&key), OUTPUT_SCALE),
            (self.refresh.contains_key(&key), REFRESH_RATE),
            (self.compat.contains_key(&key), COMPAT),
        ];
        for (_, name) in queued.iter().filter(|(on, _)| *on) {
            let full = archr_config::rom_key(system, rom, name);
            if !keys.contains(&full) {
                keys.push(full);
            }
        }
        keys
    }
    /// RetroArch's files of this game under every core its system runs.
    fn own_files(&self, system: &str, rom: &std::path::Path) -> Vec<(std::path::PathBuf, String)> {
        let places = crate::restore::Places::new(&self.paths);
        crate::restore::files(&places, rom, &self.corenames(system))
    }
    /// The content-directory files of the game's folder, the same cores.
    fn folder_files(
        &self,
        system: &str,
        rom: &std::path::Path,
    ) -> Vec<(std::path::PathBuf, String)> {
        let places = crate::restore::Places::new(&self.paths);
        crate::restore::folder_files(&places, rom, &self.corenames(system))
    }
    /// The game's RetroArch per-game options file under its current core,
    /// and that core's option the menu shows (`core_options`).
    fn option_file(
        &self,
        system: &str,
        game: usize,
    ) -> Option<(
        &'static archr_ui::core_options::CoreOption,
        std::path::PathBuf,
        std::path::PathBuf,
    )> {
        use archr_ui::state::DataSource as _;
        let (emulator, core) = self.current_core(system, game)?;
        let option = archr_ui::core_options::for_core(&emulator, &core)?;
        let places = crate::restore::Places::new(&self.paths);
        let corename = crate::restore::corename(&places.cores, &core)?;
        let rom = &self.games(system).get(game)?.path;
        let stem = rom.file_stem()?.to_str()?;
        let dir = places.config.join(&corename);
        Some((
            option,
            dir.join(format!("{stem}.opt")),
            dir.join(format!("{corename}.opt")),
        ))
    }
    /// The game's core option set (or taken away, ""), in its per-game
    /// options file: started from the core's own options the first time,
    /// so the game keeps the user's other choices; removed when empty.
    fn set_core_option(
        &self,
        system: &str,
        game: usize,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        let Some((option, file, core)) = self.option_file(system, game) else {
            return Err("error.operation".into());
        };
        if option.key != key || !option.choices.contains(&value) {
            return Err("error.operation".into());
        }
        let read = |path: &std::path::Path| {
            archr_io::read_utf8(path, 256 << 10, archr_io::Symlinks::Reject).ok()
        };
        let before = read(&file).or_else(|| read(&core)).unwrap_or_default();
        let text = archr_ui::core_options::write(&before, key, value);
        let result = if text.is_empty() || (value.is_empty() && !file.exists()) {
            match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        } else {
            std::fs::create_dir_all(file.parent().unwrap_or(&file)).and_then(|()| {
                // Beside it, then over it in one step.
                let mut tmp = file.clone().into_os_string();
                tmp.push(".tmp");
                let tmp = std::path::PathBuf::from(tmp);
                std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &file))
            })
        };
        result.map_err(|e| {
            log::warn!("{}: {e}", file.display());
            "error.core_option_save".to_owned()
        })
    }
    /// The `corename`s of the RetroArch cores the system runs.
    fn corenames(&self, system: &str) -> Vec<String> {
        let places = crate::restore::Places::new(&self.paths);
        let mut names: Vec<String> = self
            .definition(system)
            .into_iter()
            .flat_map(|d| &d.emulators)
            .filter(|e| e.name == "retroarch")
            .flat_map(|e| &e.cores)
            .filter_map(|core| crate::restore::corename(&places.cores, &core.name))
            .collect();
        names.sort();
        names.dedup();
        names
    }
    fn forget_game(&mut self, system: &str, rom: &std::path::Path) {
        let Some(at) = self.games(system).iter().position(|g| g.path == rom) else {
            return;
        };
        if let Some(key) = self.game_key(system, at) {
            self.store.forget(&[key]);
            self.queue_store();
        }
        let mut games = self.games(system).to_vec();
        games.remove(at);
        self.put_games(system.to_owned(), games);
        if let Some(entry) = self.overview.systems.iter_mut().find(|s| s.name == system) {
            entry.game_count = entry.game_count.saturating_sub(1);
        }
        self.installed(system);
    }
    fn refresh_collection(&mut self, name: &str) {
        if !self.origins.contains_key(name) {
            return;
        }
        let keys = self.collection_keys(name).unwrap();
        let desired: Vec<_> = keys
            .iter()
            .filter_map(|key| self.members.get(key).cloned())
            .collect();
        let mut games = self.games.remove(name).unwrap_or_default();
        let origins = self.origins.get_mut(name).unwrap();
        for (index, origin) in desired.iter().enumerate() {
            if origins.get(index) == Some(origin) {
                continue;
            }
            if let Some(offset) = origins[index..].iter().position(|entry| entry == origin) {
                // Keep payloads in place; only a newly visible member needs a clone.
                origins.swap(index, index + offset);
                games.swap(index, index + offset);
            } else {
                origins.insert(index, origin.clone());
                games.insert(index, self.games[&origin.0][origin.1].clone());
            }
        }
        origins.truncate(desired.len());
        games.truncate(desired.len());
        self.games.insert(name.to_owned(), games);
    }
}
impl Library {
    fn rom_name(&self, system: &str, game: usize) -> Result<String, String> {
        Ok(self
            .games(system)
            .get(game)
            .and_then(|game| game.path.file_name())
            .and_then(|name| name.to_str())
            .ok_or("error.rom_name")?
            .to_owned())
    }
    fn save_game(
        &mut self,
        system: String,
        rom: String,
        entries: Vec<(&'static str, String)>,
        error: &'static str,
    ) -> Result<(), String> {
        self.send(Work::Game {
            system,
            rom,
            entries,
            error,
        })?;
        self.pending_writes += 1;
        self.write_failed = false;
        Ok(())
    }
}
/// The key runemu.sh reads, per game first (`get_setting` with the ROM).
const MANGOHUD: &str = "archr.mangohud.enabled";
/// `<system>["<rom>"].npu_upscale`, then `<system>.npu_upscale`.
const NPU: &str = "npu_upscale";
/// `<system>["<rom>"].output_scale`, then `<system>.output_scale`.
const OUTPUT_SCALE: &str = "output_scale";
/// `<system>["<rom>"].display_mode`, then `<system>.display_mode`: runemu.sh
/// sets it for the run and goes back to the system's.
const REFRESH_RATE: &str = "display_mode";
/// runemu.sh's `get_setting compat ports "<script>"`.
const COMPAT: &str = "compat";
impl DataSource for Library {
    fn systems(&self) -> &[SystemEntry] {
        &self.overview.systems
    }
    fn collection_len(&self, collection: &str) -> usize {
        self.collection_keys(collection).map_or(0, <[String]>::len)
    }
    fn games(&self, system: &str) -> &[Game] {
        self.games.get(system).map_or(&[], Vec::as_slice)
    }
    fn origin(&self, system: &str, game: usize) -> Option<(String, usize)> {
        if system.starts_with('@') {
            self.origins.get(system)?.get(game).cloned()
        } else {
            self.games(system).get(game)?;
            Some((system.to_owned(), game))
        }
    }
    fn manufacturer(&self, system: &str) -> Option<(&str, &str)> {
        let def = self.definition(system)?;
        Some((&def.manufacturer, &def.release))
    }
    fn system_order(&self) -> &[String] {
        self.store.order()
    }
    fn apps(&self) -> &[archr_ui::apps::Row] {
        &self.apps
    }
    fn hidden_systems(&self) -> &[String] {
        self.store.hidden()
    }
    fn show_empty(&self) -> bool {
        self.show_empty
    }
    fn collections_last(&self) -> bool {
        self.collections_last
    }
    fn shows_folders(&self, system: &str) -> bool {
        self.store.shows_folders(system)
    }
    fn favorites_first(&self) -> bool {
        self.store.favorites_first()
    }
    fn folders(&self, system: &str) -> Vec<&str> {
        let Some(def) = self.definition(system) else {
            return Vec::new();
        };
        self.games(system)
            .iter()
            .map(|game| {
                let dir = game.path.parent().unwrap_or(&game.path);
                dir.strip_prefix(def.root_of(&game.path))
                    .ok()
                    .and_then(std::path::Path::to_str)
                    .unwrap_or("")
            })
            .collect()
    }
    fn is_tools(&self, system: &str) -> bool {
        self.definition(system).is_some_and(crate::store::is_tools)
    }
    fn favorite_count(&self, system: &str) -> usize {
        self.store
            .favorites()
            .iter()
            .filter(|key| key.split_once('/').is_some_and(|(name, _)| name == system))
            .count()
    }
    fn cores(&self, system: &str) -> Vec<(String, String)> {
        self.definition(system)
            .into_iter()
            .flat_map(|definition| &definition.emulators)
            .flat_map(|emulator| {
                emulator
                    .cores
                    .iter()
                    .map(|core| (emulator.name.clone(), core.name.clone()))
            })
            .collect()
    }
    fn game_key(&self, system: &str, game: usize) -> Option<String> {
        let (system, game) = self.origin(system, game)?;
        Library::game_key(self, &system, game)
    }
    fn current_core(&self, system: &str, game: usize) -> Option<(String, String)> {
        let game = self.games(system).get(game)?;
        let rom = game.path.file_name()?.to_str()?;
        if let Some(pair) = self.overrides.get(&(system.to_owned(), rom.to_owned())) {
            return Some(pair.clone());
        }
        let get = |key| {
            self.config
                .as_ref()
                .and_then(|cfg| cfg.get_local(system, Some(rom), key))
        };
        let (emulator, core) = (get("emulator"), get("core"));
        match self.definition(system) {
            Some(definition) => {
                definition.resolve_emulator_core(emulator.as_deref(), core.as_deref())
            }
            None => Some((emulator?, core?)),
        }
    }
    fn mangohud(&self, system: &str, game: usize) -> (String, String) {
        let rom = self.rom_name(system, game).unwrap_or_default();
        let config = self.config.as_ref();
        let own = self
            .mangohud
            .get(&(system.to_owned(), rom.clone()))
            .cloned()
            .or_else(|| config.and_then(|cfg| cfg.get_game(system, &rom, MANGOHUD)))
            .unwrap_or_default();
        let on = config.and_then(|cfg| cfg.get_setting(MANGOHUD, Some(system), None));
        let system = if on.as_deref() == Some("1") { "1" } else { "0" };
        (own, system.to_owned())
    }
    fn core_option(
        &self,
        system: &str,
        game: usize,
    ) -> Option<(&'static archr_ui::core_options::CoreOption, String)> {
        let (option, file, _) = self.option_file(system, game)?;
        let value = archr_io::read_utf8(&file, 256 << 10, archr_io::Symlinks::Reject)
            .ok()
            .and_then(|text| archr_ui::core_options::read(&text, option.key))
            .filter(|v| option.choices.contains(&v.as_str()))
            .unwrap_or_default();
        Some((option, value))
    }
    fn npu(&self, system: &str, game: usize) -> (String, String) {
        let rom = self.rom_name(system, game).unwrap_or_default();
        let config = self.config.as_ref();
        let own = self
            .npu
            .get(&(system.to_owned(), rom.clone()))
            .cloned()
            .or_else(|| config.and_then(|cfg| cfg.get_game(system, &rom, NPU)))
            .unwrap_or_default();
        let shared = config
            .and_then(|cfg| cfg.get_local(system, None, NPU))
            .unwrap_or_else(|| archr_ui::settings::Id::NpuUpscale.default_value().into());
        (own, shared)
    }
    fn output_scale(&self, system: &str, game: usize) -> (String, String) {
        let rom = self.rom_name(system, game).unwrap_or_default();
        let config = self.config.as_ref();
        let own = self
            .output
            .get(&(system.to_owned(), rom.clone()))
            .cloned()
            .or_else(|| config.and_then(|cfg| cfg.get_game(system, &rom, OUTPUT_SCALE)))
            .unwrap_or_default();
        let shared = config
            .and_then(|cfg| cfg.get_local(system, None, OUTPUT_SCALE))
            .unwrap_or_else(|| {
                let half = self.output_half.iter().any(|name| name == system);
                if half { "half" } else { "full" }.into()
            });
        (own, shared)
    }
    fn refresh_rate(&self, system: &str, game: usize) -> (String, String) {
        let rom = self.rom_name(system, game).unwrap_or_default();
        let config = self.config.as_ref();
        let own = self
            .refresh
            .get(&(system.to_owned(), rom.clone()))
            .cloned()
            .or_else(|| config.and_then(|cfg| cfg.get_game(system, &rom, REFRESH_RATE)))
            .unwrap_or_default();
        let shared = config
            .and_then(|cfg| cfg.get_local(system, None, REFRESH_RATE))
            .unwrap_or_default();
        (own, shared)
    }
    fn compat(&self, system: &str, game: usize) -> (String, String) {
        let rom = self.rom_name(system, game).unwrap_or_default();
        let own = self
            .compat
            .get(&(system.to_owned(), rom.clone()))
            .cloned()
            .or_else(|| self.config.as_ref()?.get_game(system, &rom, COMPAT))
            .unwrap_or_default();
        let state = self.paths.at(crate::settings::COMPAT_STATE);
        let mark = ["wanted", "no"]
            .into_iter()
            .find(|dir| !rom.is_empty() && state.join(dir).join(&rom).exists())
            .unwrap_or_default();
        (own, mark.to_owned())
    }
}

/// A UTC time as EmulationStation writes it in a gamelist: 20261129T143200.
fn es_time(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}
