//! The console behind the page: where its files are and which request gets
//! which answer.
use crate::actions;
use crate::files;
use crate::http::{Content, Request, Response};
use crate::jobs::{self, Jobs};
use crate::playtime::{self, Lists};
use crate::screen::{self, Screen};
use crate::session::{self, Sessions};
use crate::status;
use crate::upload::{self, Uploads};
use archr_config::SystemCfg;
use archr_files::files::ops::Env;
use archr_files::lan::same;
use archr_files::throttle::Throttle;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The password of a console that never changed it.
const SHIPPED: &str = "archr";
/// A login's JSON, at most.
const MAX_LOGIN: u64 = 4096;
/// Any other's: a few thousand chosen files.
const MAX_JSON: u64 = 1024 * 1024;
/// For either to arrive whole.
const JSON_TIME: Duration = Duration::from_secs(5);

/// While a game is open nothing reads or writes the card for a browser.
#[derive(Clone)]
pub struct Pause {
    game: PathBuf,
    proc: PathBuf,
    stop: Arc<AtomicBool>,
}

impl Pause {
    pub fn new(root: &Path) -> Self {
        Pause {
            game: root.join("run/archr/current-game"),
            proc: root.join("proc"),
            stop: Arc::default(),
        }
    }
    pub fn playing(&self) -> bool {
        self.mark().is_some()
    }
    /// The lines of runemu.sh's mark of the game that runs: ROM, PID,
    /// system, emulator, core. A mark whose process is gone was left by a
    /// run that died; one with no PID yet is being written.
    pub fn mark(&self) -> Option<Vec<String>> {
        let bytes = std::fs::read(&self.game).ok()?;
        let mark: Vec<String> = String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect();
        let pid = mark.get(1).and_then(|l| l.trim().parse::<u32>().ok());
        pid.is_none_or(|p| self.proc.join(p.to_string()).exists())
            .then_some(mark)
    }
    /// Returns once no game is open; an error when the panel is closing.
    pub fn wait(&self) -> io::Result<()> {
        loop {
            if self.stop.load(Ordering::SeqCst) {
                return Err(ErrorKind::ConnectionAborted.into());
            }
            if !self.playing() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

pub struct App {
    /// `/`; a test's folder.
    root: PathBuf,
    pause: Pause,
    env: Env,
    uploads: Uploads,
    jobs: Jobs,
    version: Mutex<Option<(status::Stamp, Option<String>)>>,
    /// The last game asked about, its name and its system's.
    named: Mutex<Option<(String, String, String)>>,
    lists: Mutex<Lists>,
    screen: Screen,
    sessions: Mutex<Sessions>,
    throttle: Mutex<Throttle>,
}

/// A panicked request must not lock the panel for the others.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub fn new(root: &Path) -> Self {
        Self::with_env(root, Env::default())
    }

    /// `env`: the world under the file operations.
    pub fn with_env(root: &Path, env: Env) -> Self {
        App {
            env,
            uploads: Uploads::default(),
            jobs: Jobs::default(),
            version: Mutex::default(),
            named: Mutex::default(),
            lists: Mutex::default(),
            screen: Screen::default(),
            root: root.to_path_buf(),
            pause: Pause::new(root),
            sessions: Mutex::default(),
            throttle: Mutex::new(Throttle::new(session::WRONG)),
        }
    }

    pub fn pause(&self) -> &Pause {
        &self.pause
    }

    pub(crate) fn env(&self) -> &Env {
        &self.env
    }

    pub(crate) fn uploads(&self) -> &Uploads {
        &self.uploads
    }

    pub(crate) fn jobs(&self) -> &Jobs {
        &self.jobs
    }

    pub(crate) fn version(&self) -> &Mutex<Option<(status::Stamp, Option<String>)>> {
        &self.version
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn screen(&self) -> &Screen {
        &self.screen
    }

    pub(crate) fn lists(&self) -> &Mutex<Lists> {
        &self.lists
    }

    /// Each system's full name, by its short one.
    pub(crate) fn system_names(&self) -> HashMap<String, String> {
        let mine = self.at("/storage/.config/archr/systems.cfg");
        let shipped = self.at("/usr/share/archr/systems.cfg");
        let all = archr_index::load_systems(&mine).or_else(|_| archr_index::load_systems(&shipped));
        let all = all.unwrap_or_default().into_iter();
        all.filter(|s| !s.fullname.is_empty())
            .map(|s| (s.name, s.fullname))
            .collect()
    }

    /// The names the launcher shows for `rom` (its game list's, else the
    /// file's own) and for its system.
    pub(crate) fn game_names(&self, rom: &str, system: &str) -> (String, String) {
        let mut named = lock(&self.named);
        if let Some((of, name, full)) = &*named {
            if of == rom {
                return (name.clone(), full.clone());
            }
        }
        let path = self.rom(rom);
        let listed = path.parent().and_then(|dir| {
            // A game in a folder of its own is in its system's list.
            let mut dirs = dir.ancestors().take_while(|d| d.starts_with(&self.root));
            let list = dirs.find(|d| d.join("gamelist.xml").is_file())?;
            archr_index::listed(list, &|p| self.rom(&p.to_string_lossy()))
                .into_iter()
                .find(|g| g.rom == path)
        });
        let stem = || {
            path.file_stem()
                .map_or_else(|| rom.to_owned(), |s| s.to_string_lossy().into_owned())
        };
        let name = listed
            .map(|g| g.name)
            .filter(|n| !n.is_empty())
            .unwrap_or_else(stem);
        let full = self
            .system_names()
            .remove(system)
            .unwrap_or_else(|| system.to_owned());
        *named = Some((rom.to_owned(), name.clone(), full.clone()));
        (name, full)
    }

    /// `/roms` and `/storage/roms` are one folder.
    pub(crate) fn rom(&self, rom: &str) -> PathBuf {
        match rom.strip_prefix("/roms/") {
            Some(rest) => self.at("/storage/roms").join(rest),
            None if Path::new(rom).starts_with(&self.root) => rom.into(),
            None => self.at(rom),
        }
    }

    /// Ends everything under way, cleanly.
    pub fn close(&self) {
        self.pause.stop.store(true, Ordering::SeqCst);
        self.jobs.close();
    }

    /// Set, everything under way ends.
    pub fn stop(&self) -> Arc<AtomicBool> {
        self.pause.stop.clone()
    }

    pub(crate) fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    pub(crate) fn setting(&self, key: &str) -> Option<String> {
        SystemCfg::load(&self.at("/storage/.config/system/configs/system.cfg"))
            .ok()?
            .get_setting(key, None, None)
            .filter(|v| !v.is_empty())
    }

    /// The names a browser may call the console by, without `.local`.
    pub fn names(&self) -> Vec<String> {
        let host = std::fs::read_to_string(self.at("/etc/hostname")).unwrap_or_default();
        let live =
            std::fs::read_to_string(self.at("/proc/sys/kernel/hostname")).unwrap_or_default();
        [host.trim(), live.trim(), "archr"]
            .into_iter()
            .map(str::to_owned)
            .chain(self.setting("system.hostname"))
            .filter(|n| !n.is_empty())
            .collect()
    }

    fn password(&self) -> String {
        self.setting("root.password")
            .unwrap_or_else(|| SHIPPED.into())
    }

    pub(crate) fn default_password(&self) -> bool {
        self.password() == SHIPPED
    }

    pub fn answer(&self, r: &mut Request) -> Response {
        if !r.path.starts_with("/api/") {
            return self.page(r);
        }
        if (r.method.as_str(), r.path.as_str()) == ("POST", "/api/login") {
            return self.login(r);
        }
        let token = r
            .header("cookie")
            .and_then(session::token)
            .map(str::to_owned);
        let signed =
            token.filter(|t| lock(&self.sessions).valid(t, &self.password(), Instant::now()));
        let Some(token) = signed else {
            return Response::error(401, "session");
        };
        match (r.method.as_str(), r.path.as_str()) {
            ("POST", "/api/logout") => {
                lock(&self.sessions).close(&token);
                Response::json(&json!({}))
            }
            ("GET", "/api/status") => status::status(self),
            ("GET", "/api/playtime") => playtime::playtime(self),
            ("GET", "/api/screen") => screen::screen(self),
            ("GET", "/api/places") => files::list_places(self, r),
            ("GET", "/api/list") => files::list(self, r),
            ("GET", "/api/get") => files::get(self, r),
            ("GET", "/api/zip") => files::zip(self, r),
            ("GET", "/api/put") => upload::ask(self, r),
            ("PUT", "/api/put") => upload::put(self, r),
            ("GET", "/api/jobs") => jobs::state(self),
            ("POST", "/api/jobs/cancel") => jobs::cancel(self),
            (
                "POST",
                "/api/screenshot" | "/api/save-exit" | "/api/report" | "/api/reboot"
                | "/api/poweroff",
            ) => self.act(r),
            ("POST", _) => self.change(r),
            _ => Response::error(404, "not_found"),
        }
    }

    /// The page's buttons.
    fn act(&self, r: &mut Request) -> Response {
        let body = match body_json(r, MAX_LOGIN) {
            Ok(b) => b,
            Err(refused) => return refused,
        };
        match r.path.as_str() {
            "/api/screenshot" => actions::screenshot(self),
            "/api/save-exit" => actions::save_exit(self),
            "/api/report" => actions::report(self),
            "/api/reboot" => actions::power(self, "reboot", &body),
            _ => actions::power(self, "poweroff", &body),
        }
    }

    /// What changes files: never while a game is open.
    fn change(&self, r: &mut Request) -> Response {
        let api = r.path.strip_prefix("/api/").unwrap_or("").to_owned();
        if !["mkdir", "rename", "delete", "copy", "move", "put/cancel"].contains(&api.as_str()) {
            return Response::error(404, "not_found");
        }
        if self.pause.playing() {
            return Response::error(409, "paused");
        }
        let body = match body_json(r, MAX_JSON) {
            Ok(b) => b,
            Err(refused) => return refused,
        };
        let done = match api.as_str() {
            "mkdir" => jobs::mkdir(self, r, &body),
            "rename" => jobs::rename(self, r, &body),
            "delete" => jobs::delete(self, r, &body),
            "copy" => jobs::paste(self, r, &body, false),
            "move" => jobs::paste(self, r, &body, true),
            _ => Ok(upload::cancel(self, r, &body)),
        };
        done.unwrap_or_else(|refused| refused)
    }

    fn page(&self, r: &Request) -> Response {
        match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/") => Response::new(
                200,
                "text/html; charset=utf-8",
                Content::Fixed(include_bytes!("../assets/index.html")),
            ),
            _ => Response::error(404, "not_found"),
        }
    }

    fn login(&self, r: &mut Request) -> Response {
        let body = match body_json(r, MAX_LOGIN) {
            Ok(b) => b,
            Err(refused) => return refused,
        };
        let Some(sent) = body["password"].as_str().filter(|p| !p.is_empty()) else {
            return Response::error(400, "request");
        };
        let password = self.password();
        {
            // Looked at, compared and counted in one go: guesses sent at
            // the same time go through one by one, and the first wrong one
            // shuts the door on the others.
            let mut throttle = lock(&self.throttle);
            // Inside its window a peer's password is not even looked at.
            if let Some(left) = throttle.check(r.peer, Instant::now()) {
                let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
                return Response::error(429, "wait").with("Retry-After", seconds.to_string());
            }
            if !same(sent.as_bytes(), password.as_bytes()) {
                log::info!("panel: a wrong password");
                throttle.wrong(r.peer, Instant::now());
                return Response::error(401, "password");
            }
            throttle.right(r.peer);
        }
        match lock(&self.sessions).open(&password, Instant::now()) {
            Ok(token) => Response::json(&json!({ "default_password": password == SHIPPED }))
                .with("Set-Cookie", session::cookie(&token)),
            Err(e) => {
                log::warn!("panel: {e}");
                Response::error(503, "io")
            }
        }
    }
}

/// The request's JSON body, an object of at most `most` bytes.
pub(crate) fn body_json(r: &mut Request, most: u64) -> Result<Value, Response> {
    if r.body.declared() > most {
        return Err(Response::error(413, "request"));
    }
    // The whole of it, however it is cut: drops must not hold the place.
    r.body.within(JSON_TIME);
    let mut bytes = Vec::new();
    r.body
        .read_to_end(&mut bytes)
        .map_err(|_| Response::error(400, "request"))?;
    serde_json::from_slice::<Value>(&bytes)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| Response::error(400, "request"))
}
