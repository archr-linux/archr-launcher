//! Event-loop adapter. Disposable probes never hold the close gate.
use super::{
    updates::{Check, Install},
    Work, Worker,
};
use crate::{
    paths::Paths,
    state::{Button, Outcome, SessionAction},
};
use archr_ui::settings::{Effect, Games, Id, Level, Page, Settings};
use std::time::{Duration, Instant};
/// Active radio scans are not free: refresh an open Wi-Fi page once a minute.
const SCAN_INTERVAL: Duration = Duration::from_secs(60);
/// A Bluetooth scan itself listens ~10 s; this is the whole period.
const BT_INTERVAL: Duration = Duration::from_secs(30);
/// How often an open Storage page looks at the mount table (the START
/// menu's own cadence): a pendrive plugged, pulled or ejected elsewhere.
const MOUNTS_EVERY: Duration = Duration::from_secs(2);
pub struct Runtime {
    pub state: Settings,
    pub active: bool,
    paths: Paths,
    worker: Option<Worker>,
    next_info: Instant,
    next_scan: Instant,
    next_internal_wifi: Instant,
    next_offline: Instant,
    next_bt_scan: Instant,
    /// The mount table the Storage page's facts were last asked for.
    mounts: crate::removable::MountWatch,
    next_mounts: Instant,
    /// The Storage page was open on the last poll.
    on_storage: bool,
    /// The mount table changed and the page's facts are still to be asked
    /// (the worker was busy).
    storage_stale: bool,
    /// Seconds shown in the Wi-Fi footer, redrawn as they change.
    scan_age: u64,
    job: Option<(archr_scraper::Job, Vec<String>)>,
    /// Systems whose art or games changed, for the library to reload.
    scraped: Option<Vec<String>>,
    /// A write the library reads at launch finished (Games page, netplay nickname).
    launch_saved: bool,
    closing: bool,
    check: Option<Check<Result<archr_ui::settings::updates::Report, String>>>,
    /// archr-update looking for an update file on the card.
    card: Option<Check<Option<archr_ui::settings::updates::Card>>>,
    /// A system update runs: nothing closes or powers off meanwhile.
    install: Option<Install>,
    /// `install` follows a run found going, not one started here.
    attaching: bool,
    /// That run was found: the host opens its progress screen.
    reattached: bool,
    /// A volume or brightness hold running in archr-levels.
    level_hold: Option<Id>,
    /// A Games page emulator or core change: the system and its pair before.
    switch: Option<(String, (String, String))>,
    /// Conversion work for the host's one runner.
    convert: Vec<crate::convert::Request>,
    /// The theme store's look for updates (`watch_themes`).
    themes: Option<std::sync::mpsc::Receiver<archr_ui::settings::store::Reply>>,
    /// Ports-panfrost's GPU driver switch is being applied.
    gpu_switch: bool,
    /// The second Remote support's countdown shows, redrawn as it changes.
    remote_second: u64,
}
impl Runtime {
    pub fn new(paths: Paths) -> Self {
        Self {
            state: Settings::default(),
            active: false,
            paths,
            worker: None,
            next_info: Instant::now(),
            next_scan: Instant::now(),
            next_internal_wifi: Instant::now(),
            next_offline: Instant::now(),
            next_bt_scan: Instant::now(),
            mounts: crate::removable::MountWatch::default(),
            next_mounts: Instant::now(),
            on_storage: false,
            storage_stale: false,
            scan_age: 0,
            job: None,
            scraped: None,
            launch_saved: false,
            closing: false,
            check: None,
            card: None,
            install: None,
            attaching: false,
            reattached: false,
            level_hold: None,
            switch: None,
            convert: Vec::new(),
            themes: None,
            gpu_switch: false,
            remote_second: 0,
        }
    }
    fn send(&mut self, work: Work) {
        let result = (|| {
            if self.worker.is_none() {
                self.worker = Some(Worker::start(self.paths.clone())?);
            }
            self.worker.as_mut().expect("worker started").send(work)
        })();
        self.sync_scanning();
        if let Err(error) = result {
            log::warn!("Settings worker failed: {error}");
            self.state.fail(self.state.pending, error);
            self.state.pending = None;
            self.state.storage.working = None;
            self.state.raimport.working = false;
            self.state.raimport.scanning = false;
            self.state.roms.scanning = false;
            self.state.loading = false;
        }
    }
    fn sync_scanning(&mut self) {
        self.state.scanning = self.worker.as_ref().is_some_and(Worker::scanning);
        self.state.bt_scanning = self.worker.as_ref().is_some_and(Worker::bt_scanning);
    }
    pub fn open(&mut self) {
        self.active = true;
        if !self.busy() {
            self.state.loading = true;
            self.send(Work::Load);
        }
    }
    /// The Games page starts on the system the launcher was showing.
    pub fn focus(&mut self, system: &str) {
        self.state.focus_system(system);
    }
    /// The library re-reads system.cfg after a write that changes launches.
    pub fn take_launch_saved(&mut self) -> bool {
        std::mem::take(&mut self.launch_saved)
    }
    /// Ports-panfrost and Ports-libmali: `driver` through the GPU driver
    /// row's own path (`gpudriver`, then the value read back).
    pub fn switch_gpu(&mut self, driver: &str) {
        self.state.error = None;
        self.state.pending = Some(Id::Gpu);
        self.gpu_switch = true;
        self.send(Work::Set(Id::Gpu, driver.into()));
    }
    /// The START menu's Eject: archr-eject on this worker, as the Storage
    /// page runs it; its end comes back in `Storage::ejected`.
    pub fn eject(&mut self, drive: archr_ui::settings::storage::Removable) {
        self.send(Work::Storage(archr_ui::settings::storage::Action::Eject {
            drive,
            start: true,
        }));
    }
    /// The START menu's Bluetooth shortcut: the Bluetooth page's own switch
    /// (`archr-bluetooth`), a failure told by a toast. Ignored while
    /// another setting is still being applied.
    pub fn switch_bluetooth(&mut self, on: bool) {
        if self.state.pending.is_some() {
            return;
        }
        self.state.error = None;
        self.state.pending = Some(Id::BtSwitch);
        self.send(Work::Set(Id::BtSwitch, if on { "1" } else { "0" }.into()));
    }
    /// The switch's answer, once: Ok to reboot, else its failure.
    pub fn take_gpu_switch(&mut self) -> Option<Result<(), String>> {
        if !self.gpu_switch || self.state.pending.is_some() {
            return None;
        }
        self.gpu_switch = false;
        // The host reboots or reports: the page's own question is not asked.
        self.state.reboot_prompt = None;
        match self.state.error.take() {
            Some((_, error)) => Some(Err(error)),
            None => Some(Ok(())),
        }
    }
    /// A module's refresh rate: tried and asked as one chosen in the list,
    /// while Settings are open to show the question.
    pub fn try_refresh(&mut self, rate: &str) {
        if !self.active || self.closing {
            return;
        }
        if let Some(Effect::Refresh(action)) = self.state.refresh_try(rate) {
            self.send(Work::Refresh(action));
        }
    }
    pub fn busy(&self) -> bool {
        self.worker.as_ref().is_some_and(Worker::busy)
    }
    pub fn mutations_pending(&self) -> bool {
        self.state.pending.is_some()
            || self.state.connecting.is_some()
            || self.state.storage.working.is_some()
            || self.state.cheevos.verifying
            || self.state.store.working.is_some()
            || self.state.screens.working.is_some()
            || self.state.raimport.working
            || !self.state.slides.is_empty()
            || self.state.converting
            || self.install.is_some()
            || self.level_hold.is_some()
    }
    /// Whether L or R is still held: a level hold ends when neither is.
    pub fn track_hold(&mut self, held: bool) {
        if let Some(id) = self
            .level_hold
            .filter(|_| !held || self.closing || !self.active)
        {
            self.level_hold = None;
            self.send(Work::Level(id, Level::Release));
        }
    }
    /// archr-update check in the background (also the one at startup).
    pub fn check_updates(&mut self) {
        if self.check.is_none() && self.install.is_none() {
            self.state.updates.checking = true;
            self.check = Some(Check::start(self.paths.clone()));
        }
    }
    /// Follows an update already running (started before this launcher, or
    /// from a shell); `take_reattached` tells when one was found.
    pub fn watch_update(&mut self) {
        if self.install.is_none() {
            self.install = Some(Install::attach(&self.paths));
            self.attaching = true;
        }
    }
    pub fn take_reattached(&mut self) -> bool {
        std::mem::take(&mut self.reattached)
    }
    /// From the USB adapter announcement: Network › USB adapters.
    pub fn open_usb(&mut self) {
        self.open();
        let effect = self.state.open_usb();
        self.apply(effect);
    }
    /// archr-usb-advisor wrote again: an open adapters page reads it.
    pub fn usb_changed(&mut self) {
        if self.active && self.state.page() == Page::UsbAdapters {
            self.send(Work::Adapters(None));
        }
    }
    /// What the store has for the installed themes, for the START menu:
    /// what was last seen at once, and GitHub's answer `look` later.
    pub fn watch_themes(&mut self, look: Option<Duration>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let shop = crate::themestore::Shop::production(
            self.paths.cache.join("store"),
            self.paths.at(crate::appearance::USER_THEMES),
        );
        let started = std::thread::Builder::new()
            .name("launcher-theme-look".into())
            .spawn(move || crate::themestore::watch(&shop, look, &tx));
        match started {
            Ok(_) => self.themes = Some(rx),
            Err(error) => log::warn!("Cannot look for theme updates: {error}"),
        }
    }
    /// A page a START shortcut opens (stores, Bluetooth, sound); the module
    /// store's listing comes back for the module host.
    pub fn open_page(&mut self, page: Page) -> Outcome {
        self.open();
        let effect = self.state.open_page(page);
        if page == Page::Bluetooth {
            self.next_bt_scan = Instant::now();
        }
        self.apply(effect)
    }
    /// The START menu's update shortcut.
    pub fn open_updates(&mut self) {
        self.open();
        self.state.open_updates();
    }
    fn poll_updates(&mut self) -> bool {
        let mut changed = false;
        if let Some(result) = self.check.as_ref().and_then(Check::poll) {
            self.check = None;
            // "busy": a run is going (perhaps from a shell): follow it.
            if result.as_ref().err().is_some_and(|reason| reason == "busy") {
                self.watch_update();
            }
            super::updates::checked(&mut self.state.updates, result);
            // The row under System says the same version as the check.
            if let Some(report) = &self.state.updates.report {
                self.state.values.insert(Id::Update, report.version.clone());
            }
            changed = true;
        }
        if let Some(install) = &self.install {
            let (dirty, ended) = install.poll(&mut self.state.updates);
            changed |= dirty;
            if self.attaching && self.state.updates.run.is_some() {
                self.attaching = false;
                self.reattached = true;
            }
            if ended {
                self.install = None;
                self.attaching = false;
                // A cancelled download goes back to the page with a note.
                if matches!(
                    &self.state.updates.run,
                    Some(archr_ui::settings::updates::Run::Failed { reason, .. }) if reason == "cancelled"
                ) {
                    self.state.updates.run = None;
                    self.state.fail(None, "updates.cancelled".into());
                }
            }
        }
        if let Some(card) = self.card.as_ref().and_then(Check::poll) {
            self.card = None;
            self.state.updates.card_found(card);
            changed = true;
        }
        if self.active
            && !self.closing
            && self.state.page() == Page::Updates
            && self.card.is_none()
            && self.state.updates.wants_card_scan()
        {
            self.state.updates.card_looking = true;
            self.card = Some(Check::card(self.paths.clone()));
            changed = true;
        }
        // Nothing known yet about an open Updates page: look.
        if self.active
            && !self.closing
            && self.state.page() == Page::Updates
            && self.state.pending.is_none()
            && self.state.updates.wants_check()
        {
            self.check_updates();
            changed = true;
        }
        changed
    }
    pub fn close(&mut self) {
        self.closing = true;
    }
    /// A control of the built-in pad while the controller tester is open.
    pub fn pad(&mut self, input: archr_ui::settings::joypad::Input) {
        self.state.joypad_input(input, Instant::now());
    }
    /// The longest the event loop may sleep: the tester's holds and
    /// the calibration's readings move the page.
    pub fn wait_ms(&self) -> u32 {
        if self.active && self.state.joypad_raw() {
            archr_ui::settings::joypad::SAMPLE_EVERY.as_millis() as u32
        } else if self.on_storage {
            // The Storage page's next look at the mount table.
            self.next_mounts
                .saturating_duration_since(Instant::now())
                .as_millis() as u32
                + 1
        } else {
            u32::MAX
        }
    }
    /// An open Storage page follows the mount table: on opening it, then
    /// every 2 s, the page's facts are asked again when the table changed
    /// (a pendrive udevil mounted after Settings opened, one pulled, one
    /// plugged again under the same label). Settings opened while the
    /// worker was busy skipped its load: the first look covers that too.
    fn poll_mounts(&mut self, now: Instant) -> bool {
        let on_storage = self.active && !self.closing && self.state.page() == Page::Storage;
        if on_storage && !self.on_storage {
            self.mounts.forget();
            self.next_mounts = now;
        }
        self.on_storage = on_storage;
        if !on_storage {
            self.storage_stale = false;
            return false;
        }
        if now >= self.next_mounts {
            self.next_mounts = now + MOUNTS_EVERY;
            self.storage_stale |= self.mounts.changed(&self.paths);
        }
        // An eject (or another storage action) brings the facts itself.
        if self.storage_stale && !self.busy() && self.state.storage.working.is_none() {
            self.storage_stale = false;
            self.send(Work::StorageFacts);
            return true;
        }
        false
    }
    /// The press an open "press a button" prompt waited for.
    pub fn capture(&mut self, pad: archr_ui::pad::Pad) {
        let effect = self.state.captured(pad);
        self.apply(effect);
    }
    pub fn handle(&mut self, button: Button) -> Outcome {
        let before = self.state.page();
        let effect = self.state.handle(button);
        let outcome = self.apply(effect);
        let page = self.state.page();
        if before != page && page == Page::Network {
            self.next_internal_wifi = Instant::now();
        }
        if before != page && matches!(page, Page::Wifi | Page::Network) && before != Page::Wifi {
            self.next_scan = Instant::now();
        }
        if before != Page::Bluetooth && self.state.page() == Page::Bluetooth {
            self.next_bt_scan = Instant::now();
        }
        if before != Page::Achievements
            && self.state.page() == Page::Achievements
            && !self.state.cheevos.user.is_empty()
        {
            self.next_offline = Instant::now();
            self.send(Work::CheevosProfile);
        }
        outcome
    }
    /// The Appearance choices as they stand, as system.cfg keys.
    fn appearance_entries(&self) -> Vec<(String, String)> {
        let state = &self.state;
        let theme = state.value(Id::Theme);
        let mut entries: Vec<(String, String)> = archr_ui::appearance::Appearance::IDS
            .into_iter()
            .map(|id| (id.key().to_owned(), id.normalize(state.value(id))))
            .collect();
        entries.extend(
            state
                .appearance()
                .options
                .into_iter()
                .filter_map(|(option, choice)| {
                    Some((archr_ui::appearance::option_key(theme, &option)?, choice))
                }),
        );
        entries
    }
    fn apply(&mut self, effect: Effect) -> Outcome {
        match effect {
            Effect::Close => self.active = false,
            Effect::Set(id, value) if Games::ROWS.contains(&id) => {
                let system = self.state.games.name().to_owned();
                if matches!(id, Id::Emulator | Id::Core) {
                    let pair = |id| self.state.value(id).to_owned();
                    self.switch = Some((system.clone(), (pair(Id::Emulator), pair(Id::Core))));
                }
                self.send(Work::Game(system, id, value));
            }
            Effect::Set(id, value) => {
                if matches!(id, Id::CheevosOffline | Id::Cheevos | Id::CheevosHardcore) {
                    self.next_offline = Instant::now();
                }
                self.send(Work::Set(id, value));
            }
            Effect::Picture(gamma, saturation, temperature) => {
                self.send(Work::Set(Id::Gamma, gamma));
                self.send(Work::Set(Id::Saturation, saturation));
                self.send(Work::Set(Id::ColorTemp, temperature));
            }
            Effect::Level(id, Level::Hold(up)) => {
                if let Some(old) = self.level_hold.replace(id).filter(|old| *old != id) {
                    self.send(Work::Level(old, Level::Release));
                }
                self.send(Work::Level(id, Level::Hold(up)));
            }
            // Repeats (every 80 ms) renew it and read the level back, one
            // request at a time.
            Effect::Level(id, Level::Renew) => {
                if self.level_hold == Some(id)
                    && self.worker.as_ref().is_some_and(|w| w.levels == 0)
                {
                    self.send(Work::Level(id, Level::Renew));
                }
            }
            Effect::Level(id, Level::Release) => self.send(Work::Level(id, Level::Release)),
            // Radio scans: on entry, on X, and every minute while open.
            Effect::Scan => {
                let now = Instant::now();
                (self.next_scan, self.next_bt_scan) = (now, now);
                self.next_internal_wifi = now;
            }
            Effect::Bluetooth(action, addr) => self.send(Work::Bt(action, addr)),
            Effect::Connect(ssid, password) => self.send(Work::Connect(ssid, password)),
            Effect::ConnectSaved(ssid) => self.send(Work::ConnectSaved(ssid)),
            Effect::Forget(ssid) => self.send(Work::Forget(ssid)),
            Effect::Login(user, password) => self.send(Work::Login(user, password)),
            Effect::CheevosLogin(user, password) => self.send(Work::CheevosLogin(user, password)),
            Effect::CheevosRetry => {
                self.next_offline = Instant::now() + Duration::from_secs(2);
                self.send(Work::Offline(true));
            }
            Effect::CheevosLogout => self.send(Work::CheevosLogout),
            Effect::ScraperLogout => self.send(Work::ScraperLogout),
            Effect::CheevosKey(key) => self.send(Work::CheevosKey(key)),
            Effect::Scrape if self.job.is_some() => self.state.scrape.starting = false,
            Effect::Scrape => self.send(Work::Scrape),
            Effect::CancelScrape => {
                if let Some((job, _)) = &self.job {
                    job.cancel();
                }
            }
            Effect::Theme(name) => self.send(Work::Theme(name)),
            // Loaded, then saved: the worker answers both in this order.
            Effect::UseTheme(name) => {
                let entries = self.appearance_entries();
                self.send(Work::UseTheme(name, entries));
            }
            Effect::Appearance => {
                let entries = self.appearance_entries();
                self.send(Work::Appearance(entries))
            }
            Effect::Storage(action) => self.send(Work::Storage(action)),
            Effect::Store(action) => self.send(Work::Store(action)),
            Effect::Screens(action) => self.send(Work::Screens(action)),
            Effect::CheckUpdates => self.check_updates(),
            Effect::Update if self.install.is_none() && self.check.is_none() => {
                self.install = Some(Install::start(&self.paths, None));
            }
            Effect::UpdateFromCard(file) if self.install.is_none() && self.check.is_none() => {
                self.install = Some(Install::start(&self.paths, Some(file)));
            }
            // A check still running: the page shows it; press again after.
            Effect::Update | Effect::UpdateFromCard(_) => self.state.updates.run = None,
            Effect::CancelUpdate => {
                if let Some(install) = &self.install {
                    install.cancel();
                }
            }
            Effect::RaImport { backup, seen } => self.send(Work::RaImport(backup, seen)),
            Effect::Adapters(forget) => self.send(Work::Adapters(forget)),
            Effect::Convert(offer) => self.convert.push(crate::convert::Request::Run(offer)),
            Effect::Report => self.send(Work::Report),
            Effect::SendReport(name) => self.send(Work::SendReport(name)),
            Effect::BiosInstall(free) => self.send(Work::BiosInstall(free)),
            Effect::SaveSync(action) => self.send(Work::SaveSync(action)),
            Effect::Compat(action) => self.send(Work::Compat(action)),
            Effect::Remote(action) => self.send(Work::Remote(action)),
            Effect::Battery(action) => self.send(Work::Battery(action)),
            Effect::Refresh(action) => self.send(Work::Refresh(action)),
            Effect::IdlePreview => return Outcome::IdlePreview,
            Effect::Module(request) => return Outcome::Module(request),
            Effect::Reboot => return Outcome::Action(SessionAction::Reboot),
            Effect::Launcher(action) => return Outcome::Launcher(action),
            Effect::None => {}
        }
        Outcome::None
    }
    /// Engine events arrive on the engine's own thread; this never blocks.
    fn poll_scrape(&mut self) -> bool {
        let Some((job, _)) = &self.job else {
            return false;
        };
        let mut changed = false;
        while let Some(event) = job.poll() {
            changed = true;
            let (progress, stop) = match event {
                archr_scraper::Event::Progress(progress) => (progress, None),
                archr_scraper::Event::Done(report) => (report.progress, Some(report.stop)),
            };
            let scrape = &mut self.state.scrape;
            scrape.system = progress.system;
            scrape.done = progress.done;
            scrape.total = progress.total;
            scrape.scraped = progress.scraped;
            scrape.missing = progress.not_found + progress.failed;
            if let Some(stop) = stop {
                scrape.running = false;
                scrape.outcome = Some(super::pages::scrape_outcome(stop));
                // Cancelled and failed runs may still have saved some art.
                self.scraped = self.job.take().map(|(_, systems)| systems);
                break;
            }
        }
        changed
    }

    /// After an emulator change: plan the offer to take the saves along.
    fn poll_convert(&mut self) {
        if self.state.pending.is_some() {
            return;
        }
        if let Some((system, before)) = self.switch.take() {
            let after = (
                self.state.value(Id::Emulator).to_owned(),
                self.state.value(Id::Core).to_owned(),
            );
            if after != before && system == self.state.games.name() {
                self.convert.push(crate::convert::Request::Plan {
                    system,
                    rom: None,
                    from: before,
                    to: after,
                });
            }
        }
    }
    /// Conversion work for the host's runner, which answers in main.
    pub fn take_convert(&mut self) -> Vec<crate::convert::Request> {
        std::mem::take(&mut self.convert)
    }
    /// Settings › Launcher › Restore: the look the page put back is shown
    /// and saved, as leaving Appearance does.
    pub fn persist_look(&mut self) {
        let theme = self.state.value(Id::Theme).to_owned();
        self.send(Work::Theme(theme));
        self.apply(Effect::Appearance);
    }
    /// Systems to reload once a scraping run has ended.
    pub fn take_scraped(&mut self) -> Option<Vec<String>> {
        self.scraped.take()
    }
    pub fn poll(&mut self) -> (bool, Option<String>) {
        let writing = self
            .state
            .pending
            .filter(|id| Games::ROWS.contains(id) || *id == Id::Nickname);
        let (mut dirty, language) = match self.worker.as_mut() {
            Some(worker) => worker.poll(&mut self.state, &mut self.job),
            None => (false, None),
        };
        self.launch_saved |= writing.is_some() && self.state.pending.is_none();
        dirty |= self.poll_scrape();
        dirty |= self.poll_updates();
        while let Some(reply) = self.themes.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.state.store_reply(reply);
            dirty = true;
        }
        self.poll_convert();
        // Remote support's countdown moves once a second, and only on its page.
        if self.active
            && self.state.page() == archr_ui::settings::Page::RemoteSupport
            && self.state.remote_face() == archr_ui::settings::remote::Face::Open
        {
            let second = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            if second != self.remote_second {
                self.remote_second = second;
                dirty = true;
            }
        }
        // A restore may come from a page already left: always sent.
        for command in self.state.joypad_commands() {
            self.send(Work::Joypad(command));
            dirty = true;
        }
        dirty |= self.active && self.state.joypad_tick(Instant::now());
        dirty |= self.state.refresh_tick(Instant::now());
        // Nothing known yet about an open import page: look.
        if self.active
            && !self.closing
            && self.state.page() == Page::RaImport
            && self.state.raimport.wants_scan()
        {
            self.state.raimport.scanning = true;
            self.send(Work::RaScan);
            dirty = true;
        }
        // Battery and power: whether the gauge can be reset, once a visit.
        if self.active && !self.closing && self.state.battery_wants_look() {
            self.state.battery.looking = true;
            self.send(Work::Battery(
                archr_ui::settings::battery::Action::Available,
            ));
            dirty = true;
        }
        if self.active && !self.closing && self.state.compat_wants_look() {
            self.state.compat.looking = true;
            self.send(Work::Compat(archr_ui::settings::compat::Action::Look));
            dirty = true;
        }
        if self.active && !self.closing && self.state.diag_wants_scan() {
            self.state.diag.scanning = true;
            self.send(Work::Diag);
            dirty = true;
        }
        if self.active && !self.closing && self.state.reports_wants_scan() {
            self.state.reports.scanning = true;
            self.send(Work::Reports);
            dirty = true;
        }
        if self.active && !self.closing && self.state.savesync_wants_status() {
            self.state.savesync.loading = true;
            self.send(Work::SaveSync(archr_ui::settings::savesync::Action::Status));
            dirty = true;
        }
        if self.active && !self.closing && self.state.bios_wants_scan() {
            self.state.bios.scanning = true;
            self.send(Work::Bios);
            dirty = true;
        }
        if self.active && !self.closing && self.state.roms_wants_scan() {
            self.state.roms.scanning = true;
            self.send(Work::Roms);
            dirty = true;
        }
        let now = Instant::now();
        dirty |= self.poll_mounts(now);
        if self.active
            && !self.closing
            && self.state.page() == Page::Achievements
            && !self.state.cheevos.user.is_empty()
            && now >= self.next_offline
            && !self.state.cheevos.retrying
        {
            self.next_offline = now + Duration::from_secs(10);
            self.send(Work::Offline(false));
        }
        // Read the hardware switch independently of the saved radio setting.
        if self.active
            && !self.closing
            && self.state.page() == Page::Network
            && now >= self.next_internal_wifi
            && !self.busy()
            && self.state.pending.is_none()
        {
            self.next_internal_wifi = now + Duration::from_secs(5);
            self.send(Work::InternalWifi);
        }
        // The Network hub shows the network joined, as the list does.
        let wifi = self.active
            && matches!(self.state.page(), Page::Wifi | Page::Network)
            && self.state.value(archr_ui::settings::Id::WifiSwitch) == "1";
        if wifi && !self.closing && !self.state.scanning && now >= self.next_scan {
            self.next_scan = now + SCAN_INTERVAL;
            self.send(Work::Scan);
            dirty = true;
        }
        let bluetooth = self.active
            && self.state.page() == Page::Bluetooth
            && self.state.value(archr_ui::settings::Id::BtSwitch) == "1";
        if bluetooth
            && !self.closing
            && !self.state.bt_scanning
            && self.state.connecting.is_none()
            && now >= self.next_bt_scan
        {
            self.next_bt_scan = now + BT_INTERVAL;
            self.send(Work::BtScan);
            dirty = true;
        }
        self.sync_scanning();
        let scanned = if bluetooth {
            self.state.bt_scanned
        } else {
            self.state.scanned
        };
        let age = scanned.map_or(0, |at| now.saturating_duration_since(at).as_secs());
        if (wifi || bluetooth) && age != self.scan_age {
            self.scan_age = age;
            dirty = true;
        }
        // Completion, not dispatch, starts the interval, even for a slow probe.
        if dirty {
            self.next_info = now + Duration::from_secs(2);
        }
        if !self.closing && !self.busy() && self.active && now >= self.next_info {
            match self.state.page() {
                // System too: its Update row shows the version, which an
                // update (perhaps from a shell) changes under it.
                Page::Info | Page::InfoDetail(_) | Page::System => self.send(Work::Info),
                Page::Network if self.state.usb_network() => self.send(Work::Usb),
                _ => {}
            }
        }
        (dirty, language)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use archr_ui::settings::Id;
    use std::{fs, os::unix::fs::PermissionsExt};
    #[test]
    fn physical_levels_update_open_settings_without_writing_back() {
        use std::os::unix::net::UnixDatagram;
        // A socket path holds at most 108 bytes: a short folder, whatever
        // TMPDIR is.
        let dir = tempfile::Builder::new()
            .prefix("lv")
            .tempdir_in("/tmp")
            .unwrap();
        fs::create_dir(dir.path().join("run")).unwrap();
        let mut runtime = Runtime::new(Paths::new(Some(dir.path().into())));
        runtime.active = true;
        runtime.state.loading = false;
        runtime.state.open(Page::Sound);
        runtime.send(Work::Usb);
        let path = dir.path().join("run/archr-launcher-levels.sock");
        let deadline = Instant::now() + Duration::from_secs(3);
        while !path.exists() || runtime.busy() {
            runtime.poll();
            assert!(Instant::now() < deadline, "no level listener");
            thread_yield();
        }
        let socket = UnixDatagram::unbound().unwrap();
        for (id, text, value) in [
            (Id::Volume, "volume 72 1", "72"),
            (Id::Brightness, "brightness 35 2", "35"),
            (Id::Volume, "volume 0 3", "0"),
        ] {
            socket.send_to(text.as_bytes(), &path).unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            let mut dirty = false;
            while runtime.state.value(id) != value {
                dirty |= runtime.poll().0;
                assert!(Instant::now() < deadline, "slider did not follow {text}");
                thread_yield();
            }
            assert!(dirty, "the updated slider must redraw");
            assert!(!runtime.busy() && !runtime.mutations_pending());
            assert!(runtime.state.error.is_none());
        }
        assert_eq!(runtime.state.page(), Page::Sound);
        assert!(!runtime.paths.config.exists(), "not a settings write");
        // A notice must not consume an unrelated command's completion.
        let bin = dir.path().join("usr/bin");
        fs::create_dir_all(&bin).unwrap();
        let tool = bin.join("archr-levels");
        fs::write(&tool, "#!/bin/sh\n/bin/sleep 0.3\necho 73 5\n").unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        runtime.state.pending = Some(Id::Volume);
        runtime.send(Work::Set(Id::Volume, "73".into()));
        socket.send_to(b"brightness 44 4", &path).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while runtime.state.value(Id::Brightness) != "44" {
            runtime.poll();
            assert!(Instant::now() < deadline);
            thread_yield();
        }
        assert!(runtime.busy());
        assert_eq!(runtime.state.pending, Some(Id::Volume));
        while runtime.busy() {
            runtime.poll();
            assert!(Instant::now() < deadline);
            thread_yield();
        }
        assert_eq!(runtime.state.value(Id::Volume), "73");
        assert!(!runtime.mutations_pending());
        runtime.worker = None;
        let deadline = Instant::now() + Duration::from_secs(2);
        while path.exists() {
            assert!(Instant::now() < deadline, "listener socket left behind");
            thread_yield();
        }
    }
    #[test]
    fn refresh_is_disposable_uses_two_second_interval_and_never_runs_ip() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("usr/bin");
        fs::create_dir_all(&bin).unwrap();
        let ip = bin.join("ip");
        fs::write(
            &ip,
            "#!/bin/sh\n/usr/bin/touch \"$ARCHR_LAUNCHER_ROOT/ip-was-run\"\n/bin/sleep 4.2\n",
        )
        .unwrap();
        fs::set_permissions(&ip, fs::Permissions::from_mode(0o755)).unwrap();
        let mut runtime = Runtime::new(Paths::new(Some(dir.path().into())));
        runtime.active = true;
        runtime.state.open(Page::Info);
        runtime.next_info = Instant::now() - Duration::from_secs(8);
        runtime.poll();
        assert!(runtime.busy());
        assert!(!runtime.mutations_pending());
        let deadline = Instant::now() + Duration::from_secs(6);
        while runtime.busy() {
            runtime.poll();
            assert!(Instant::now() < deadline);
            thread_yield();
        }
        assert!(runtime.next_info > Instant::now() + Duration::from_secs(1));
        assert!(!dir.path().join("ip-was-run").exists());
        runtime.close();
        runtime.next_info = Instant::now() - Duration::from_secs(1);
        runtime.poll();
        assert!(!runtime.busy());
    }
    #[test]
    fn a_slow_scan_never_delays_the_wifi_switch() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().into()));
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        fs::create_dir_all(paths.lock.parent().unwrap()).unwrap();
        fs::write(&paths.config, "wifi.enabled=1\n").unwrap();
        let bin = dir.path().join("usr/bin");
        fs::create_dir_all(&bin).unwrap();
        let wifictl = bin.join("wifictl");
        fs::write(
            &wifictl,
            "#!/bin/sh\n[ \"$1\" = scanlist ] && /bin/sleep 3\nexit 0\n",
        )
        .unwrap();
        fs::set_permissions(&wifictl, fs::Permissions::from_mode(0o755)).unwrap();
        let mut runtime = Runtime::new(paths);
        runtime.active = true;
        runtime.state.open(Page::Wifi);
        runtime.state.values.insert(Id::WifiSwitch, "1".into());
        runtime.poll();
        assert!(runtime.state.scanning, "the scan started");
        runtime.send(Work::Set(Id::WifiSwitch, "0".into()));
        let began = Instant::now();
        while runtime.state.value(Id::WifiSwitch) != "0" {
            runtime.poll();
            assert!(
                began.elapsed() < Duration::from_millis(1500),
                "switch waited"
            );
            thread_yield();
        }
        assert!(runtime.state.scanning, "the scan is still running");
        // Its late, failed or successful reply neither raises an error nor lists networks.
        while runtime.state.scanning {
            runtime.poll();
            thread_yield();
        }
        assert!(runtime.state.error.is_none() && runtime.state.networks.is_empty());
        runtime.poll();
        assert!(!runtime.state.scanning, "no scan after switching off");
    }
    /// wifictl whose first scan is slow and lists "Stale"; later ones list "Fresh".
    fn scan_fixture() -> (tempfile::TempDir, Runtime) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().into()));
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        fs::create_dir_all(paths.lock.parent().unwrap()).unwrap();
        fs::write(&paths.config, "wifi.enabled=1\n").unwrap();
        let bin = dir.path().join("usr/bin");
        fs::create_dir_all(&bin).unwrap();
        let wifictl = bin.join("wifictl");
        fs::write(
            &wifictl,
            "#!/bin/sh\n[ \"$1\" = scanlist ] || exit 0\nn=$(/bin/cat \"$ARCHR_LAUNCHER_ROOT/n\" 2>/dev/null || echo 0)\n\
             echo $((n + 1)) > \"$ARCHR_LAUNCHER_ROOT/n\"\n\
             if [ $n = 0 ]; then /bin/sleep 1; printf 'Stale\\twpa2\\t50\\t0\\t0\\n'; else printf 'Fresh\\twpa2\\t50\\t0\\t0\\n'; fi\n",
        )
        .unwrap();
        fs::set_permissions(&wifictl, fs::Permissions::from_mode(0o755)).unwrap();
        let mut runtime = Runtime::new(paths);
        runtime.active = true;
        runtime.state.open(Page::Wifi);
        runtime.state.values.insert(Id::WifiSwitch, "1".into());
        runtime.poll();
        assert!(runtime.state.scanning, "the scan started");
        (dir, runtime)
    }
    fn ssids(runtime: &Runtime) -> Vec<&str> {
        runtime
            .state
            .networks
            .iter()
            .map(|n| n.ssid.as_str())
            .collect()
    }
    #[test]
    fn network_rereads_the_internal_adapter_after_an_external_change() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().into()));
        let cmd = paths.at("/usr/bin/wifictl");
        fs::create_dir_all(cmd.parent().unwrap()).unwrap();
        fs::write(&cmd, "#!/bin/sh\n[ \"$*\" = 'internal status' ] || exit 1\n/bin/cat \"$ARCHR_LAUNCHER_ROOT/status\"\n").unwrap();
        fs::set_permissions(&cmd, fs::Permissions::from_mode(0o755)).unwrap();
        let status = dir.path().join("status");
        fs::write(&status, "on\n").unwrap();
        let mut runtime = Runtime::new(paths);
        runtime.active = true;
        runtime.state.loading = false;
        runtime.state.values.insert(Id::WifiSwitch, "0".into());
        runtime.state.internal_wifi_available = true;
        runtime.state.values.insert(Id::InternalWifi, "0".into());
        runtime.state.open(Page::Network);
        runtime.state.open(Page::Wifi);
        runtime.handle(Button::B);
        assert_eq!(runtime.state.page(), Page::Network);
        wait(&mut runtime, "re-enter", |r| {
            r.state.value(Id::InternalWifi) == "1"
        });
        fs::write(&status, "off\n").unwrap();
        runtime.apply(Effect::Scan);
        wait(&mut runtime, "refresh", |r| {
            r.state.value(Id::InternalWifi) == "0"
        });
        runtime.state.cursor = runtime.state.row_of(Id::BluetoothLink);
        fs::write(&status, "").unwrap();
        runtime.apply(Effect::Scan);
        wait(&mut runtime, "removed", |r| {
            !r.state.internal_wifi_available
        });
        assert_eq!(
            runtime.state.cursor,
            runtime.state.row_of(Id::BluetoothLink)
        );
        assert_eq!(runtime.state.value(Id::WifiSwitch), "0");
    }
    #[test]
    fn no_adapter_is_said_once_not_at_every_scan() {
        let (dir, mut runtime) = scan_fixture();
        wait(&mut runtime, "first scan", |r| !r.state.scanning);
        let wifictl = dir.path().join("usr/bin/wifictl");
        let working = fs::read(&wifictl).unwrap();
        let missing = "#!/bin/sh\necho 'wifictl: no WiFi interface' >&2\nexit 1\n";
        fs::write(&wifictl, missing).unwrap();
        let errors = runtime.state.error_seq;
        let rescan = |runtime: &mut Runtime| {
            runtime.send(Work::Scan);
            runtime.poll();
            wait(runtime, "scan", |r| !r.state.scanning);
        };
        rescan(&mut runtime);
        assert_eq!(runtime.state.error_seq, errors + 1, "said");
        assert!(runtime.state.networks.is_empty(), "no stale networks");
        rescan(&mut runtime);
        assert_eq!(runtime.state.error_seq, errors + 1, "not again");
        // Plugged in and out again: that is news.
        fs::write(&wifictl, working).unwrap();
        rescan(&mut runtime);
        assert_eq!(ssids(&runtime), ["Fresh"]);
        fs::write(&wifictl, missing).unwrap();
        rescan(&mut runtime);
        assert_eq!(runtime.state.error_seq, errors + 2, "said again");
    }
    #[test]
    fn a_scan_requested_during_a_scan_runs_when_it_ends() {
        let (_dir, mut runtime) = scan_fixture();
        // Connect or forget finished meanwhile and asks for a fresh list.
        runtime.send(Work::Scan);
        let deadline = Instant::now() + Duration::from_secs(5);
        while ssids(&runtime) != ["Fresh"] {
            runtime.poll();
            assert!(
                Instant::now() < deadline,
                "no second scan: {:?}",
                ssids(&runtime)
            );
            thread_yield();
        }
    }
    #[test]
    fn a_scan_started_before_a_wifi_toggle_is_discarded() {
        let (_dir, mut runtime) = scan_fixture();
        runtime.send(Work::Set(Id::WifiSwitch, "0".into()));
        runtime.send(Work::Set(Id::WifiSwitch, "1".into()));
        let deadline = Instant::now() + Duration::from_secs(5);
        while ssids(&runtime) != ["Fresh"] {
            runtime.poll();
            assert!(!ssids(&runtime).contains(&"Stale"), "stale list shown");
            assert!(runtime.state.error.is_none());
            assert!(Instant::now() < deadline, "no fresh scan");
            thread_yield();
        }
    }
    #[test]
    fn games_page_writes_the_focused_system_and_flags_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().into()));
        let catalog = paths.at("/usr/share/archr/systems.cfg");
        fs::create_dir_all(catalog.parent().unwrap()).unwrap();
        fs::write(
            &catalog,
            "<systemList>\
             <system><name>nes</name><fullname>NES</fullname><path>/r/nes</path><emulators>\
             <emulator name=\"retroarch\"><cores><core>fceumm</core></cores></emulator>\
             </emulators></system>\
             <system><name>snes</name><fullname>Super Nintendo</fullname><path>/r/snes</path>\
             <emulators><emulator name=\"retroarch\"><cores><core>snes9x</core>\
             <core>bsnes</core></cores></emulator></emulators></system></systemList>",
        )
        .unwrap();
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        fs::create_dir_all(paths.lock.parent().unwrap()).unwrap();
        fs::write(&paths.config, "").unwrap();
        let mut runtime = Runtime::new(Paths::new(Some(dir.path().into())));
        runtime.focus("snes");
        runtime.open();
        let deadline = Instant::now() + Duration::from_secs(10);
        while runtime.state.loading || runtime.busy() {
            runtime.poll();
            assert!(Instant::now() < deadline);
            thread_yield();
        }
        runtime.state.open(Page::Games);
        assert_eq!(runtime.state.games.name(), "snes");
        runtime.state.cursor = runtime
            .state
            .visible_rows()
            .iter()
            .position(|row| row.id == Id::Core)
            .unwrap();
        runtime.handle(Button::R);
        while runtime.state.pending.is_some() {
            runtime.poll();
            assert!(Instant::now() < deadline);
            thread_yield();
        }
        assert_eq!(runtime.state.value(Id::Core), "bsnes");
        assert_eq!(
            fs::read_to_string(&paths.config).unwrap(),
            "snes.core=bsnes\n"
        );
        assert!(runtime.take_launch_saved());
        assert!(!runtime.take_launch_saved());
        // The netplay nickname is read at join time from the library's config too.
        runtime.state.pending = Some(Id::Nickname);
        runtime.apply(Effect::Set(Id::Nickname, "Ana".into()));
        while runtime.state.pending.is_some() {
            runtime.poll();
            assert!(Instant::now() < deadline);
            thread_yield();
        }
        assert!(fs::read_to_string(&paths.config)
            .unwrap()
            .contains("global.netplay.nickname=Ana"));
        assert!(runtime.take_launch_saved());
    }
    #[test]
    fn start_shortcuts_open_the_stores_and_the_module_listing_goes_to_the_host() {
        let dir = tempfile::tempdir().unwrap();
        let mut runtime = Runtime::new(Paths::new(Some(dir.path().into())));
        let outcome = runtime.open_page(Page::ModuleStore);
        assert!(runtime.active);
        assert_eq!(runtime.state.page(), Page::ModuleStore);
        assert!(
            matches!(
                outcome,
                Outcome::Module(archr_ui::modules::Request::Store(
                    archr_ui::modules::StoreAction::List(..)
                ))
            ),
            "{outcome:?}"
        );
        assert_eq!(runtime.open_page(Page::Store), Outcome::None);
        assert_eq!(runtime.state.page(), Page::Store);
    }
    #[test]
    fn the_installed_tab_answers_from_the_store_lane_without_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().into()));
        let theme = paths.at("/storage/.config/archr-launcher/themes/kaio-dev-neon");
        fs::create_dir_all(&theme).unwrap();
        fs::write(theme.join("theme.toml"), "name = \"Neon\"\n").unwrap();
        fs::write(
            theme.join(".archr-store.toml"),
            "owner = \"kaio-dev\"\nrepo = \"neon\"\nbranch = \"main\"\n\
             reference = \"v1\"\ntree = \"t1\"\ndate = \"2026-10-12\"\nstars = 3\n",
        )
        .unwrap();
        let mut runtime = Runtime::new(paths);
        runtime.active = true;
        runtime.state.loading = false;
        runtime.state.open(Page::Appearance);
        runtime.state.store.tab = archr_ui::settings::store::Tab::Installed;
        runtime.state.cursor = 1;
        runtime.handle(Button::A);
        assert_eq!(runtime.state.page(), Page::Store);
        let deadline = Instant::now() + Duration::from_secs(5);
        while runtime.state.store.loading {
            runtime.poll();
            assert!(Instant::now() < deadline, "no answer");
            thread_yield();
        }
        let cards = runtime.state.store.cards();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].title("en"), "Neon");
        assert!(runtime.state.options[&Id::Theme].contains(&"kaio-dev-neon".to_owned()));
        assert!(
            !runtime.busy(),
            "the store lane never holds the settings worker"
        );
    }
    /// A saved "Casa" and a wifictl whose connect takes `delay` seconds,
    /// marks `joined` and exits with `status`; nothing else does anything.
    fn join_fixture(switch: &str, delay: &str, status: u8) -> (tempfile::TempDir, Runtime) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().into()));
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        fs::create_dir_all(paths.lock.parent().unwrap()).unwrap();
        fs::write(
            &paths.config,
            format!("wifi.enabled={switch}\nwifi.ssid=Casa\nwifi.key=12345678\n"),
        )
        .unwrap();
        let bin = dir.path().join("usr/bin");
        fs::create_dir_all(&bin).unwrap();
        let wifictl = bin.join("wifictl");
        fs::write(
            &wifictl,
            format!(
                "#!/bin/sh\necho \"$*\" >> \"$ARCHR_LAUNCHER_ROOT/calls\"\n\
                 [ \"$1\" = connect ] || exit 0\n/bin/sleep {delay}\n\
                 echo > \"$ARCHR_LAUNCHER_ROOT/joined\"\nexit {status}\n"
            ),
        )
        .unwrap();
        fs::set_permissions(&wifictl, fs::Permissions::from_mode(0o755)).unwrap();
        let mut runtime = Runtime::new(paths);
        runtime.active = true;
        runtime.state.loading = false;
        runtime.state.open(Page::Wifi);
        runtime.state.values.insert(Id::WifiSwitch, switch.into());
        (dir, runtime)
    }
    fn wait(runtime: &mut Runtime, what: &str, done: impl Fn(&Runtime) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(runtime) {
            runtime.poll();
            assert!(Instant::now() < deadline, "{what}");
            thread_yield();
        }
    }
    fn message(runtime: &Runtime) -> Option<&str> {
        runtime.state.error.as_ref().map(|(_, text)| text.as_str())
    }
    #[test]
    fn a_joined_network_is_confirmed_briefly_until_any_button() {
        let (_dir, mut runtime) = join_fixture("1", "0.2", 0);
        runtime.state.connecting = Some("Casa".into());
        runtime.apply(Effect::Connect("Casa".into(), "12345678".into()));
        wait(&mut runtime, "no reply", |r| r.state.connecting.is_none());
        assert_eq!(message(&runtime), Some("settings.wifi_joined|name=Casa"));
        assert!(runtime.state.brief, "a confirmation, not a failure");
        assert_eq!(runtime.state.error_seq, 0, "no error sound");
        runtime.state.handle(archr_ui::state::Button::Down);
        assert_eq!(message(&runtime), None);
    }
    #[test]
    fn switching_wifi_on_follows_the_saved_networks_rejoin() {
        let (dir, mut runtime) = join_fixture("0", "0.4", 0);
        runtime.state.pending = Some(Id::WifiSwitch);
        runtime.apply(Effect::Set(Id::WifiSwitch, "1".into()));
        wait(&mut runtime, "rejoin not shown", |r| {
            r.state.connecting.as_deref() == Some("Casa")
        });
        assert!(runtime.state.rejoining);
        assert_eq!(runtime.state.value(Id::WifiSwitch), "1");
        assert!(runtime.mutations_pending(), "settings wait for it");
        wait(&mut runtime, "no rejoin reply", |r| {
            r.state.connecting.is_none()
        });
        assert!(!runtime.state.rejoining);
        assert_eq!(message(&runtime), Some("settings.wifi_joined|name=Casa"));
        assert!(runtime.state.brief);
        let calls = fs::read_to_string(dir.path().join("calls")).unwrap();
        assert_eq!(calls.matches("connect").count(), 1, "{calls}");
        assert!(calls.contains("connect Casa\n"), "the saved key: {calls}");
        // A failed rejoin says the network is still saved.
        let (_dir, mut runtime) = join_fixture("0", "0.1", 1);
        runtime.state.pending = Some(Id::WifiSwitch);
        runtime.apply(Effect::Set(Id::WifiSwitch, "1".into()));
        wait(&mut runtime, "rejoin not shown", |r| r.state.rejoining);
        wait(&mut runtime, "no rejoin reply", |r| {
            r.state.connecting.is_none()
        });
        assert_eq!(
            message(&runtime),
            Some("settings.wifi_rejoin_failed|name=Casa")
        );
        assert!(!runtime.state.brief);
    }
    #[test]
    fn switching_wifi_off_during_the_rejoin_kills_it_and_shows_nothing() {
        let (dir, mut runtime) = join_fixture("0", "0.6", 0);
        runtime.state.pending = Some(Id::WifiSwitch);
        runtime.apply(Effect::Set(Id::WifiSwitch, "1".into()));
        wait(&mut runtime, "rejoin not shown", |r| r.state.rejoining);
        let effect = runtime.state.handle(archr_ui::state::Button::B);
        assert_eq!(effect, Effect::Set(Id::WifiSwitch, "0".into()));
        runtime.apply(effect);
        assert!(
            runtime.state.connecting.is_none(),
            "the dialog closes at once"
        );
        // The switch never waits for the join.
        wait(&mut runtime, "switch waited", |r| {
            r.state.value(Id::WifiSwitch) == "0" && r.state.pending.is_none()
        });
        // The join was killed: past its 0.6 s it never finished.
        let settle = Instant::now() + Duration::from_millis(900);
        while Instant::now() < settle {
            runtime.poll();
            thread_yield();
        }
        assert!(!dir.path().join("joined").exists(), "wifictl was killed");
        assert_eq!(message(&runtime), None, "no late reply is shown");
        assert!(runtime.state.connecting.is_none() && !runtime.state.rejoining);
        assert_eq!(runtime.state.value(Id::WifiSwitch), "0");
        assert!(runtime.state.networks.is_empty());
    }
    /// A saved "Casa" and a wifictl that logs each call; `forget` and
    /// `connect` run the given shell lines.
    fn lane_fixture(forget: &str, connect: &str) -> (tempfile::TempDir, Runtime) {
        let (dir, runtime) = join_fixture("1", "0", 0);
        fs::write(
            dir.path().join("usr/bin/wifictl"),
            format!(
                "#!/bin/sh\nlog=\"$ARCHR_LAUNCHER_ROOT/calls\"\necho \"$*\" >> \"$log\"\n\
                 case \"$1\" in\nforget) {forget} ;;\nconnect) {connect} ;;\nesac\nexit 0\n"
            ),
        )
        .unwrap();
        (dir, runtime)
    }
    fn switch(runtime: &mut Runtime, value: &str) {
        runtime.state.pending = Some(Id::WifiSwitch);
        runtime.apply(Effect::Set(Id::WifiSwitch, value.into()));
        wait(runtime, "switch reply", |r| {
            r.state.pending.is_none() && r.state.value(Id::WifiSwitch) == value
        });
    }
    fn calls(dir: &tempfile::TempDir, line: &str) -> usize {
        fs::read_to_string(dir.path().join("calls"))
            .unwrap_or_default()
            .lines()
            .filter(|l| *l == line)
            .count()
    }
    #[test]
    fn a_network_forgotten_before_the_switch_comes_back_on_is_not_rejoined() {
        let (dir, mut runtime) = lane_fixture("", "");
        let config = runtime.paths.config.clone();
        // wifictl forget clears the saved network, after a while.
        fs::write(
            dir.path().join("usr/bin/wifictl"),
            format!(
                "#!/bin/sh\necho \"$*\" >> \"$ARCHR_LAUNCHER_ROOT/calls\"\n\
                 [ \"$1\" = forget ] && /bin/sleep 0.5 && echo wifi.enabled=1 > {}\nexit 0\n",
                config.display()
            ),
        )
        .unwrap();
        runtime.apply(Effect::Forget("Casa".into()));
        switch(&mut runtime, "0");
        switch(&mut runtime, "1");
        wait(&mut runtime, "forget never ended", |r| !r.busy());
        let settle = Instant::now() + Duration::from_millis(300);
        while Instant::now() < settle {
            runtime.poll();
            thread_yield();
        }
        assert_eq!(calls(&dir, "forget Casa"), 1);
        assert_eq!(calls(&dir, "connect Casa"), 0, "the forgotten network");
        assert!(runtime.state.connecting.is_none() && !runtime.state.rejoining);
        assert_eq!(message(&runtime), None, "Wi-Fi is simply on");
        assert_eq!(runtime.state.value(Id::WifiSwitch), "1");
    }
    #[test]
    fn cancelled_rejoins_are_killed_or_skipped_and_never_hold_the_lane() {
        // A join that hangs far past the test, and a forget that holds the lane.
        let (dir, mut runtime) =
            lane_fixture("/bin/sleep 1", "/bin/sleep 30; echo finished >> \"$log\"");
        switch(&mut runtime, "0");
        // Running attempts: B kills each, and the next one starts at once.
        for round in 1..=3 {
            switch(&mut runtime, "1");
            // The state turns first; the script writes its call a moment later.
            wait(&mut runtime, "rejoin not started", |r| {
                r.state.rejoining && calls(&dir, "connect Casa") >= round
            });
            assert_eq!(calls(&dir, "connect Casa"), round);
            let effect = runtime.state.handle(archr_ui::state::Button::B);
            runtime.apply(effect);
            wait(&mut runtime, "switch off", |r| {
                r.state.pending.is_none() && r.state.value(Id::WifiSwitch) == "0"
            });
        }
        // Queued attempts: cancelled behind a forget, they never run.
        runtime.apply(Effect::Forget("Old".into()));
        for _ in 0..3 {
            switch(&mut runtime, "1");
            switch(&mut runtime, "0");
        }
        switch(&mut runtime, "1");
        wait(&mut runtime, "latest rejoin not started", |r| {
            r.state.rejoining
        });
        assert_eq!(calls(&dir, "connect Casa"), 4, "only the latest one ran");
        assert_eq!(calls(&dir, "finished"), 0, "killed, never finished");
        assert_eq!(runtime.state.connecting.as_deref(), Some("Casa"));
        assert_eq!(message(&runtime), None);
        let effect = runtime.state.handle(archr_ui::state::Button::B);
        runtime.apply(effect);
    }
    /// Bug 1 (0.21.25): the Storage page read the mount table once, when
    /// Settings opened (and not even then with the worker busy): a pendrive
    /// udevil mounted later, or plugged again under the same label after an
    /// eject, never got its row until the launcher restarted.
    #[test]
    fn the_open_storage_page_follows_the_mount_table() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(Some(dir.path().into()));
        for folder in [
            "/proc",
            "/usr/bin",
            "/storage/games-external",
            "/var/media/16GIB",
        ] {
            fs::create_dir_all(paths.at(folder)).unwrap();
        }
        let table = paths.at("/proc/mounts");
        let card = "/dev/mmcblk1p3 /storage ext4 rw 0 0\n\
            /dev/mmcblk0p1 /storage/games-external exfat rw 0 0\n";
        let stick = "/dev/sda1 /var/media/16GIB vfat rw,nosuid 0 0\n";
        fs::write(&table, card).unwrap();
        // archr-eject: unmounts what it is given.
        let tool = paths.at("/usr/bin/archr-eject");
        fs::write(
            &tool,
            format!(
                "#!/bin/sh\n/usr/bin/awk -v m=\"$2\" '$2 != m' {0} > {0}.new && /usr/bin/mv {0}.new {0}\n",
                table.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        let mut runtime = Runtime::new(paths);
        runtime.active = true;
        runtime.state.loading = false;
        runtime.state.open(Page::Storage);
        let settle = |runtime: &mut Runtime, done: &dyn Fn(&Runtime) -> bool, what: &str| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !done(runtime) || runtime.busy() {
                // The 2 s look, at once.
                runtime.next_mounts = Instant::now();
                runtime.poll();
                assert!(Instant::now() < deadline, "{what}");
                thread_yield();
            }
        };
        // Opened with nothing loaded: the page reads the table itself.
        settle(
            &mut runtime,
            &|r| r.state.storage.second.is_some(),
            "the card's row",
        );
        assert!(runtime.state.storage.usb.is_empty());
        assert!(
            runtime.wait_ms() <= 2001,
            "the loop wakes for the next look"
        );
        // udevil mounts the pendrive with the page open.
        fs::write(&table, format!("{card}{stick}")).unwrap();
        settle(
            &mut runtime,
            &|r| r.state.storage.usb.len() == 1,
            "the pendrive's row",
        );
        let rows = runtime.state.visible_rows();
        assert!(rows.iter().any(|r| r.id == Id::UsbDrive(0)));
        assert!(rows.iter().any(|r| r.id == Id::SecondCard));
        // Ejected (here from the START menu), then pulled.
        let drive = runtime.state.storage.usb[0].drive.clone();
        runtime.eject(drive);
        settle(
            &mut runtime,
            &|r| r.state.storage.ejected.is_some(),
            "the eject's end",
        );
        let ejected = runtime.state.storage.ejected.take().unwrap();
        assert_eq!(ejected.result, Ok(()));
        assert!(runtime.state.storage.usb.is_empty());
        // Another pendrive, the same label, the same folder.
        fs::write(&table, format!("{card}{}", stick.replace("sda1", "sdb1"))).unwrap();
        settle(
            &mut runtime,
            &|r| r.state.storage.usb.len() == 1,
            "the same label again",
        );
        assert_eq!(runtime.state.storage.usb[0].drive.mount, "/var/media/16GIB");
        // Left the page: the table is no longer read.
        runtime.state.open(Page::Sound);
        runtime.poll();
        fs::write(&table, card).unwrap();
        runtime.next_mounts = Instant::now();
        runtime.poll();
        std::thread::sleep(Duration::from_millis(50));
        runtime.poll();
        assert_eq!(
            runtime.state.storage.usb.len(),
            1,
            "only an open page follows"
        );
        assert_eq!(runtime.wait_ms(), u32::MAX);
    }
    fn thread_yield() {
        std::thread::sleep(Duration::from_millis(5));
    }
}
