//! module.toml and the package around it (docs/modulos.md, "Manifesto").
//! Unknown keys and wrong types are warnings and the field is dropped; only
//! what decides how and whether the module runs is fatal.
use archr_io::{read_bytes, read_utf8, Symlinks};
use archr_ui::modules::{Context, Entry, Page, Quick, Row, RowKind, Target, ASIDE};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, path::Path};
use toml::{Table, Value};

/// The newest API this launcher speaks; every one from 1 up runs.
pub const API_VERSION: i64 = 6;
/// The API that brought `config_write`, `hooks`, `system` and `launch`.
const API_2: i64 = 2;
/// The API that brought `cpu-tune`, the detail page and the rows and
/// fields it draws (`stats`, `header`, `bars`, `facts`).
pub const API_3: i64 = 3;
/// The API that brought apps (`[app]`) and `install`.
pub const API_4: i64 = 4;
/// The API that brought system apps (`runtime = "system"`, `files`).
pub use super::system_app::API_5;
/// The API that brought `roms_folder` (a folder of its own the PC sees).
pub const API_6: i64 = 6;
/// Where a module's own folder is: `<ROMS_ROOT>/<id>`.
pub const ROMS_ROOT: &str = "/storage/roms";
pub const FILE: &str = "module.toml";
/// Path aliases a module may read; never a free path.
pub const ALIASES: &[(&str, &str)] = &[
    ("roms", "/storage/roms"),
    ("bios", "/storage/roms/bios"),
    ("screenshots", "/storage/roms/screenshots"),
];
/// Folders inside the aliases that stay hidden from every module: the
/// backuptool's archives (system.cfg with passwords and tokens, Wi-Fi with
/// `--with-wifi`) and archr-bluetooth's (pairing keys).
pub const HIDDEN: &[&str] = &["/storage/roms/backup", "/storage/roms/backups"];
/// Settings `config_read` may list. Passwords, tokens and keys never are.
pub const READABLE: &[&str] = &[
    "system.language",
    "system.timezone",
    "system.cpugovernor",
    "system.hostname",
    "global.netplay.nickname",
    "global.retroachievements",
    "audio.volume",
    "display.brightness",
];
/// Settings `config_write` may list: user choices whose owner is
/// archr-config and that the next game reads. Each value is checked by
/// `writable`.
pub const WRITABLE: &[&str] = &["system.cpugovernor", "global.netplay.nickname"];
/// The CPU governors runemu.sh knows. It runs the value as a shell function
/// name, so nothing else may ever reach it.
pub const GOVERNORS: &[&str] = &["performance", "ondemand", "schedutil", "powersave"];
/// Hooks a module may ask for: `launch` answers `launch.before`.
pub const HOOKS: &[&str] = &["launch"];
/// System capabilities, a closed list: `cpu-profile` picks the governor of
/// one launch from `launch.before`, `cpu-tune` (API 3) its CPU ceiling and
/// gets the run's measurement; the rest are `system.call` actions that the
/// launcher runs through the script that owns each one.
pub const SYSTEM: &[&str] = &[
    "cpu-profile",
    "cpu-tune",
    "perf-limits",
    "boot-tuning",
    "ddr-speed",
    "refresh-rate",
    "brightness",
    "volume",
    "wifi",
    "screenshot",
];
/// The events this launcher delivers.
pub const EVENTS: &[&str] = &[
    "launcher.started",
    "focus.system",
    "focus.game",
    "game.started",
    "game.ended",
];
/// Permissions of later API versions: asked for, they block the module.
const LATER: &[&str] = &["write"];
/// Extension points of later API versions: ignored with a warning.
const LATER_KEYS: &[&str] = &["screens", "collections", "replace", "provider"];
const PAGES: usize = 8;
const ROWS: usize = 48;
const TEXT: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    Sh,
    Bash,
    Native,
    /// API 5: a system app; `entry` is its id in `system_app::KNOWN` and
    /// the module has no code and never a process.
    System,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Daemon,
    Oneshot,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    pub net: bool,
    /// Aliases from `ALIASES`.
    pub read: Vec<String>,
    /// Keys from `READABLE`.
    pub config_read: Vec<String>,
    /// Keys from `WRITABLE`.
    pub config_write: Vec<String>,
    /// From `HOOKS`.
    pub hooks: Vec<String>,
    /// From `SYSTEM`.
    pub system: Vec<String>,
    /// `game.launch` right after the user chose one of its actions.
    pub launch: bool,
    /// Systems `rom.install` may write to (API 4); `ports` is PortMaster.
    pub install: Vec<String>,
    /// API 5, system apps only: the app reads, changes and deletes all the
    /// user's files and runs as the system.
    pub files: bool,
    /// API 6: `/storage/roms/<id>/`, created on install, its own to write
    /// (and the PC's, over the network shares); every other folder of the
    /// ROMs stays as `read` grants it.
    pub roms_folder: bool,
}
impl Permissions {
    fn lists(&self) -> [(&'static str, &Vec<String>); 6] {
        [
            ("read", &self.read),
            ("config_read", &self.config_read),
            ("config_write", &self.config_write),
            ("hooks", &self.hooks),
            ("system", &self.system),
            ("install", &self.install),
        ]
    }
    /// What a grant records, to tell which permissions an update adds.
    pub fn tokens(&self) -> BTreeSet<String> {
        let mut tokens: BTreeSet<String> = self
            .lists()
            .iter()
            .flat_map(|(name, list)| list.iter().map(move |v| format!("{name}:{v}")))
            .collect();
        for (on, token) in [
            (self.net, "net"),
            (self.launch, "launch"),
            (self.files, "files"),
            (self.roms_folder, "roms_folder"),
        ] {
            if on {
                tokens.insert(token.into());
            }
        }
        tokens
    }
    /// Only what `granted` does not hold yet.
    pub fn without(&self, granted: &[String]) -> Self {
        let new = |name: &str, list: &[String]| -> Vec<String> {
            list.iter()
                .filter(|v| !granted.contains(&format!("{name}:{v}")))
                .cloned()
                .collect()
        };
        let has = |token: &str| granted.iter().any(|t| t == token);
        Self {
            net: self.net && !has("net"),
            read: new("read", &self.read),
            config_read: new("config_read", &self.config_read),
            config_write: new("config_write", &self.config_write),
            hooks: new("hooks", &self.hooks),
            system: new("system", &self.system),
            launch: self.launch && !has("launch"),
            install: new("install", &self.install),
            files: self.files && !has("files"),
            roms_folder: self.roms_folder && !has("roms_folder"),
        }
    }
    /// Only what `granted` already holds.
    pub fn only(&self, granted: &[String]) -> Self {
        let new = self.without(granted);
        let old = |list: &[String], new: &[String]| -> Vec<String> {
            list.iter().filter(|v| !new.contains(v)).cloned().collect()
        };
        Self {
            net: self.net && !new.net,
            read: old(&self.read, &new.read),
            config_read: old(&self.config_read, &new.config_read),
            config_write: old(&self.config_write, &new.config_write),
            hooks: old(&self.hooks, &new.hooks),
            system: old(&self.system, &new.system),
            launch: self.launch && !new.launch,
            install: old(&self.install, &new.install),
            files: self.files && !new.files,
            roms_folder: self.roms_folder && !new.roms_folder,
        }
    }
    /// Anything API 1 did not have.
    fn api_2(&self) -> bool {
        self.launch
            || !(self.config_write.is_empty() && self.hooks.is_empty() && self.system.is_empty())
    }
}

/// A value `config.set` may store under a `WRITABLE` key.
pub fn writable(key: &str, value: &str) -> bool {
    match key {
        "system.cpugovernor" => GOVERNORS.contains(&value),
        "global.netplay.nickname" => {
            !value.trim().is_empty()
                && value.chars().count() <= crate::handoff::NICK_MAX
                && value.chars().all(crate::handoff::nick_char)
        }
        _ => false,
    }
}
/// The API versions this launcher runs.
pub fn api_ok(version: i64) -> bool {
    (1..=API_VERSION).contains(&version)
}

/// A parsed module.toml. Texts may be `@keys` of the module's locales.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub version: String,
    pub api_version: i64,
    pub min_launcher: String,
    /// Text, `@key` or a table by language.
    pub name: Option<Value>,
    pub description: Option<Value>,
    pub author: String,
    pub license: String,
    pub homepage: String,
    pub icon: Option<String>,
    pub runtime: Runtime,
    pub entry: String,
    pub mode: Mode,
    pub memory_mb: u32,
    pub permissions: Permissions,
    pub hooks: Vec<String>,
    pub tiles: Vec<Entry>,
    pub shortcuts: Vec<Entry>,
    pub quick: Vec<Quick>,
    pub pages: Vec<Page>,
    pub widgets: Vec<Entry>,
    /// API 4: its own screens, opened from a carousel row.
    pub app: Option<App>,
}

/// `[app]`: the carousel row and the first screen (API 4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub label: String,
    pub subtitle: String,
    pub icon: Option<String>,
    /// A picture inside the module, for the carousel.
    pub art: Option<String>,
    /// The id of the first screen, sent with `screen.opened`.
    pub home: String,
}
/// The carousel picture of an app is at most this big.
pub const ART_BYTES: u64 = 1 << 20;

/// `id` rules: `[a-z0-9-]{3,40}`.
pub fn id_ok(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
/// `x.y.z`, digits only.
pub fn semver_ok(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| (1..=6).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}
/// A Lucide name: lowercase words joined by dashes.
fn icon_ok(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Reads typed fields off a table, collecting warnings for the rest.
struct Reader<'a> {
    table: &'a Table,
    at: String,
    warnings: &'a mut Vec<String>,
}
impl Reader<'_> {
    fn check(&mut self, known: &[&str]) {
        for key in self.table.keys() {
            if LATER_KEYS.contains(&key.as_str()) {
                self.warnings
                    .push(format!("{}{key}: not supported by API 1, ignored", self.at));
            } else if !known.contains(&key.as_str()) {
                self.warnings
                    .push(format!("{}{key}: unknown key, ignored", self.at));
            }
        }
    }
    fn typed<T>(&mut self, key: &str, kind: &str, get: impl Fn(&Value) -> Option<T>) -> Option<T> {
        let value = self.table.get(key)?;
        let typed = get(value);
        if typed.is_none() {
            self.warnings
                .push(format!("{}{key}: expected {kind}, ignored", self.at));
        }
        typed
    }
    fn text(&mut self, key: &str) -> Option<String> {
        self.typed(key, "text", |v| {
            v.as_str()
                .filter(|s| s.chars().count() <= TEXT && !s.chars().any(char::is_control))
                .map(str::to_owned)
        })
    }
    fn texts(&mut self, key: &str) -> Vec<String> {
        self.typed(key, "a list of texts", |v| {
            v.as_array()?
                .iter()
                .map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
    }
    fn int(&mut self, key: &str) -> Option<i64> {
        self.typed(key, "an integer", Value::as_integer)
    }
    fn flag(&mut self, key: &str) -> Option<bool> {
        self.typed(key, "true or false", Value::as_bool)
    }
    fn tables(&mut self, key: &str) -> Vec<Table> {
        self.typed(key, "a list of tables", |v| {
            v.as_array()?
                .iter()
                .map(|t| t.as_table().cloned())
                .collect()
        })
        .unwrap_or_default()
    }
    fn table(&mut self, key: &str) -> Table {
        self.typed(key, "a table", |v| v.as_table().cloned())
            .unwrap_or_default()
    }
}
fn reader<'a>(table: &'a Table, at: &str, warnings: &'a mut Vec<String>) -> Reader<'a> {
    Reader {
        table,
        at: at.to_owned(),
        warnings,
    }
}

/// The manifest and its warnings, or the fatal problems.
pub fn parse(source: &str) -> Result<(Manifest, Vec<String>), Vec<String>> {
    let table: Table = toml::from_str(source).map_err(|e| vec![format!("module.toml: {e}")])?;
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let mut top = reader(&table, "", &mut warnings);
    top.check(&[
        "id",
        "version",
        "api_version",
        "min_launcher",
        "name",
        "description",
        "author",
        "license",
        "homepage",
        "icon",
        "run",
        "limits",
        "permissions",
        "hooks",
        "start",
        "quick",
        "settings",
        "app",
    ]);
    let id = top.text("id").filter(|id| id_ok(id));
    let version = top.text("version").filter(|v| semver_ok(v));
    let api_version = top.int("api_version");
    let min_launcher = top
        .text("min_launcher")
        .filter(|v| semver_ok(v))
        .unwrap_or_default();
    let author = top.text("author").unwrap_or_default();
    let license = top.text("license").unwrap_or_default();
    let homepage = top.text("homepage").unwrap_or_default();
    let icon = top.text("icon").filter(|i| icon_ok(i));
    let run = top.table("run");
    let limits = top.table("limits");
    let permissions = top.table("permissions");
    let hooks = top.tables("hooks");
    let start = top.table("start");
    let quick = top.tables("quick");
    let settings = top.table("settings");
    let app = table.contains_key("app").then(|| top.table("app"));
    for (ok, problem) in [
        (id.is_some(), "id: required, [a-z0-9-]{3,40}"),
        (version.is_some(), "version: required, x.y.z"),
        (api_version.is_some(), "api_version: required integer"),
    ] {
        if !ok {
            errors.push(problem.to_owned());
        }
    }
    let mut run = reader(&run, "run.", &mut warnings);
    run.check(&["runtime", "entry", "mode"]);
    let runtime = match run.text("runtime").as_deref() {
        Some("sh") => Some(Runtime::Sh),
        Some("bash") => Some(Runtime::Bash),
        Some("native") => Some(Runtime::Native),
        Some("system") => Some(Runtime::System),
        _ => None,
    };
    let system = runtime == Some(Runtime::System);
    let asked_mode = run.text("mode");
    let mode = match asked_mode.as_deref() {
        Some("daemon") => Some(Mode::Daemon),
        Some("oneshot") => Some(Mode::Oneshot),
        // A system app has no process: nothing ever starts it.
        None if system => Some(Mode::Oneshot),
        _ => None,
    };
    let entry = run.text("entry").filter(|e| {
        !e.is_empty()
            && !e.starts_with(['/', '.'])
            && e.split('/').all(|part| !part.is_empty() && part != "..")
    });
    for (ok, problem) in [
        (runtime.is_some(), "run.runtime: sh, bash, native or system"),
        (mode.is_some(), "run.mode: daemon or oneshot"),
        (entry.is_some(), "run.entry: a file inside the module"),
    ] {
        if !ok {
            errors.push(problem.to_owned());
        }
    }
    if system {
        system_rules(
            &table,
            (api_version, id.as_deref(), entry.as_deref()),
            asked_mode.is_some(),
            &mut errors,
        );
    } else if id.as_deref().is_some_and(super::system_app::reserved) {
        errors.push("id: reserved for a system app (runtime = \"system\")".into());
    }
    let mut limits = reader(&limits, "limits.", &mut warnings);
    limits.check(&["memory_mb"]);
    let memory_mb = limits
        .int("memory_mb")
        .map_or(32, |m| m.clamp(8, 64) as u32);
    let permissions = read_permissions(&permissions, &mut warnings, &mut errors);
    if permissions.api_2() && api_version.is_some_and(|v| v < API_2) {
        errors.push(format!(
            "permissions: config_write, hooks, system and launch need api_version = {API_2}"
        ));
    }
    for system in [
        "cpu-tune",
        "perf-limits",
        "boot-tuning",
        "ddr-speed",
        "refresh-rate",
    ] {
        if permissions.system.iter().any(|s| s == system) && api_version.is_some_and(|v| v < API_3)
        {
            errors.push(format!(
                "permissions.system: {system} needs api_version = {API_3}"
            ));
        }
    }
    if !permissions.install.is_empty() && api_version.is_some_and(|v| v < API_4) {
        errors.push(format!("permissions.install: needs api_version = {API_4}"));
    }
    if permissions.roms_folder && api_version.is_some_and(|v| v < API_6) {
        errors.push(format!(
            "permissions.roms_folder: needs api_version = {API_6}"
        ));
    }
    if permissions.files && !system {
        errors.push("permissions.files: only for a system app (runtime = \"system\")".into());
    }
    let api = api_version.unwrap_or(1);
    let app = match app {
        Some(app) if system => Some(read_system_app(&app, &mut warnings)),
        Some(app) => read_app(&app, api, mode, &mut warnings, &mut errors),
        None => None,
    };
    let hooks = hooks
        .iter()
        .filter_map(|hook| {
            let mut hook = reader(hook, "hooks.", &mut warnings);
            hook.check(&["event"]);
            let event = hook.text("event")?;
            if !EVENTS.contains(&event.as_str()) {
                hook.warnings
                    .push(format!("hooks.event: {event} is not delivered by API 1"));
                return None;
            }
            Some(event)
        })
        .collect();
    let mut start = reader(&start, "start.", &mut warnings);
    start.check(&["tiles", "shortcuts", "widgets"]);
    let (tiles, shortcuts) = (start.tables("tiles"), start.tables("shortcuts"));
    let widgets = start.tables("widgets");
    let mut settings = reader(&settings, "settings.", &mut warnings);
    settings.check(&["pages"]);
    let tables: Vec<Table> = settings.tables("pages").into_iter().take(PAGES).collect();
    // A list row may open any page, also a later one.
    let ids: Vec<&str> = tables
        .iter()
        .filter_map(|t| t.get("id").and_then(Value::as_str))
        .collect();
    let pages: Vec<Page> = tables
        .iter()
        .filter_map(|page| read_page(page, api, &ids, &mut warnings))
        .collect();
    let rows: usize = pages.iter().map(|p| p.rows.len()).sum();
    if rows > ROWS {
        errors.push(format!("settings: {rows} rows, at most {ROWS}"));
    }
    let entries = |list: &[Table], at: &str, warnings: &mut Vec<String>| -> Vec<Entry> {
        list.iter()
            .filter_map(|t| read_entry(t, at, &pages, warnings))
            .collect()
    };
    let tiles = entries(&tiles, "start.tiles.", &mut warnings);
    let shortcuts = entries(&shortcuts, "start.shortcuts.", &mut warnings);
    let widgets = entries(&widgets, "start.widgets.", &mut warnings);
    let quick = quick
        .iter()
        .filter_map(|q| read_quick(q, &mut warnings))
        .collect();
    let (name, description) = (
        table.get("name").cloned(),
        table.get("description").cloned(),
    );
    match (id, version, api_version, runtime, entry, mode) {
        (Some(id), Some(version), Some(api_version), Some(runtime), Some(entry), Some(mode))
            if errors.is_empty() =>
        {
            Ok((
                Manifest {
                    id,
                    version,
                    api_version,
                    min_launcher,
                    name,
                    description,
                    author,
                    license,
                    homepage,
                    icon,
                    runtime,
                    entry,
                    mode,
                    memory_mb,
                    permissions,
                    hooks,
                    tiles,
                    shortcuts,
                    quick,
                    pages,
                    widgets,
                    app,
                },
                warnings,
            ))
        }
        _ => Err(errors),
    }
}

fn read_permissions(
    table: &Table,
    warnings: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> Permissions {
    for key in table.keys() {
        if LATER.contains(&key.as_str()) {
            errors.push(format!(
                "permissions.{key}: not available in this launcher yet"
            ));
        } else if ![
            "net",
            "read",
            "config_read",
            "config_write",
            "hooks",
            "system",
            "launch",
            "install",
            "files",
            "roms_folder",
        ]
        .contains(&key.as_str())
        {
            errors.push(format!("permissions.{key}: unknown permission"));
        }
    }
    let mut reader = reader(table, "permissions.", warnings);
    let net = reader.flag("net").unwrap_or(false);
    let launch = reader.flag("launch").unwrap_or(false);
    let files = reader.flag("files").unwrap_or(false);
    let roms_folder = reader.flag("roms_folder").unwrap_or(false);
    let mut list = |key: &str, allowed: &[&str]| -> Vec<String> {
        let values = reader.texts(key);
        for value in &values {
            if !allowed.contains(&value.as_str()) {
                errors.push(format!("permissions.{key}: {value} is not allowed"));
            }
        }
        values
    };
    let aliases: Vec<&str> = ALIASES.iter().map(|(a, _)| *a).collect();
    let read = list("read", &aliases);
    let config_read = list("config_read", READABLE);
    let config_write = list("config_write", WRITABLE);
    let hooks = list("hooks", HOOKS);
    let system = list("system", SYSTEM);
    let install = reader.texts("install");
    for value in &install {
        if !system_ok(value) {
            errors.push(format!("permissions.install: {value} is not a system name"));
        } else if RUNNERS.contains(&value.as_str()) {
            errors.push(format!(
                "permissions.install: {value} runs programs, not games"
            ));
        }
    }
    Permissions {
        net,
        read,
        config_read,
        config_write,
        hooks,
        system,
        launch,
        install,
        files,
        roms_folder,
    }
}
/// Systems whose entries are programs the device runs: never `install`.
/// The catalog's own extensions are checked again at each install.
pub const RUNNERS: &[&str] = &[
    "tools",
    "windows",
    "setup",
    "shell",
    "moonlight",
    "music",
    "idtech",
    "scummvm",
    "j2me",
];
/// A system's folder name (`gb`, `pico-8`), checked against the catalog
/// only when a game is installed.
pub fn system_ok(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b))
}

/// What a system app (API 5) may hold: `[app]` for its row and
/// `permissions.files`, nothing else. No code, no mode, no process.
fn system_rules(
    table: &Table,
    (api, id, entry): (Option<i64>, Option<&str>, Option<&str>),
    mode: bool,
    errors: &mut Vec<String>,
) {
    if api.is_some_and(|v| v < API_5) {
        errors.push(format!("run.runtime: system needs api_version = {API_5}"));
    }
    match entry {
        Some(entry) if super::system_app::reserved(entry) => {
            if id.is_some_and(|id| id != entry) {
                errors.push(format!("id: a system app's id is its run.entry ({entry})"));
            }
        }
        _ => errors.push("run.entry: not a system app of this launcher".into()),
    }
    if mode {
        errors.push("run.mode: a system app has no process".into());
    }
    if !table.contains_key("app") {
        errors.push("app: required for a system app (its carousel row)".into());
    }
    let permissions = table.get("permissions").and_then(Value::as_table);
    if permissions
        .and_then(|p| p.get("files"))
        .and_then(Value::as_bool)
        != Some(true)
    {
        errors.push("permissions.files: required for a system app".into());
    }
    for key in permissions.into_iter().flat_map(|p| p.keys()) {
        if key != "files" {
            errors.push(format!("permissions.{key}: not for a system app"));
        }
    }
    for key in ["hooks", "start", "quick", "settings", "limits"] {
        if table.contains_key(key) {
            errors.push(format!("{key}: not for a system app"));
        }
    }
}
/// A system app's `[app]`: the row's texts and icon; no screens.
fn read_system_app(table: &Table, warnings: &mut Vec<String>) -> App {
    let mut app = reader(table, "app.", warnings);
    app.check(&["label", "subtitle", "icon"]);
    App {
        label: app.text("label").unwrap_or_default(),
        subtitle: app.text("subtitle").unwrap_or_default(),
        icon: app.text("icon").filter(|i| icon_ok(i)),
        art: None,
        home: String::new(),
    }
}

/// `[app]`: API 4 and a daemon only; an older manifest gets a warning.
fn read_app(
    table: &Table,
    api: i64,
    mode: Option<Mode>,
    warnings: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> Option<App> {
    if api < API_4 {
        warnings.push(format!("app: needs api_version = {API_4}, ignored"));
        return None;
    }
    if mode == Some(Mode::Oneshot) {
        errors.push("app: needs run.mode = daemon".into());
        return None;
    }
    let mut app = reader(table, "app.", warnings);
    app.check(&["label", "subtitle", "icon", "art", "home"]);
    let home = app.text("home").filter(|h| key_ok(h));
    let art = app.text("art").filter(|a| {
        !a.starts_with(['/', '.']) && a.split('/').all(|part| !part.is_empty() && part != "..")
    });
    let Some(home) = home else {
        errors.push("app.home: required, the id of the first screen".into());
        return None;
    };
    Some(App {
        label: app.text("label").unwrap_or_default(),
        subtitle: app.text("subtitle").unwrap_or_default(),
        icon: app.text("icon").filter(|i| icon_ok(i)),
        art,
        home,
    })
}

fn read_entry(
    table: &Table,
    at: &str,
    pages: &[Page],
    warnings: &mut Vec<String>,
) -> Option<Entry> {
    let mut entry = reader(table, at, warnings);
    entry.check(&["id", "label", "icon", "open", "action"]);
    let id = entry.text("id").filter(|id| key_ok(id))?;
    let label = entry.text("label").unwrap_or_default();
    let icon = entry.text("icon").filter(|i| icon_ok(i));
    let target = match (entry.text("open"), entry.text("action")) {
        (Some(open), _) => match pages.iter().position(|p| p.id == open) {
            Some(page) => Target::Page(page as u8),
            None => {
                entry
                    .warnings
                    .push(format!("{at}open: no page {open}, entry ignored"));
                return None;
            }
        },
        (None, Some(action)) => Target::Action(action),
        (None, None) => {
            entry
                .warnings
                .push(format!("{at}{id}: needs open or action, ignored"));
            return None;
        }
    };
    // The icon name rides in `icon` until the registry swaps in the SVG.
    Some(Entry {
        id,
        label,
        icon: icon.map(|i| i.as_str().into()),
        target,
    })
}

fn read_quick(table: &Table, warnings: &mut Vec<String>) -> Option<Quick> {
    let mut quick = reader(table, "quick.", warnings);
    quick.check(&["id", "label", "context", "systems", "action"]);
    let context = match quick.text("context").as_deref() {
        Some("game") => Context::Game,
        Some("system") => Context::System,
        _ => {
            quick
                .warnings
                .push("quick.context: game or system, item ignored".into());
            return None;
        }
    };
    Some(Quick {
        id: quick.text("id")?,
        label: quick.text("label").unwrap_or_default(),
        context,
        systems: quick.texts("systems"),
        action: quick.text("action")?,
    })
}

/// Keys and row types a manifest may use only from API 3 on.
const PAGE_3: &[&str] = &["layout", "hint", "aside", "aside_note"];
const ROW_3: &[&str] = &[
    "open",
    "alt_action",
    "alt_label",
    "icon",
    "action_label",
    "page",
];
const TYPES_3: &[&str] = &["stats", "header", "bars", "facts", "page"];

/// Warns about and drops the API 3 keys of an older manifest.
fn older(table: &Table, keys: &[&str], api: i64, at: &str, warnings: &mut Vec<String>) -> Table {
    let mut table = table.clone();
    if api < API_3 {
        for key in keys {
            if table.remove(*key).is_some() {
                warnings.push(format!("{at}{key}: needs api_version = {API_3}, ignored"));
            }
        }
    }
    table
}

fn read_page(table: &Table, api: i64, ids: &[&str], warnings: &mut Vec<String>) -> Option<Page> {
    let table = older(table, PAGE_3, api, "settings.pages.", warnings);
    let mut page = reader(&table, "settings.pages.", warnings);
    page.check(&[
        "id",
        "title",
        "rows",
        "layout",
        "hint",
        "aside",
        "aside_note",
    ]);
    let id = page.text("id")?;
    let title = page.text("title").unwrap_or_default();
    let detail = match page.text("layout").as_deref() {
        None | Some("list") => false,
        Some("detail") => true,
        Some(other) => {
            page.warnings
                .push(format!("settings.pages.layout: {other} unknown, list"));
            false
        }
    };
    let hint = page.text("hint");
    let blocks = page.tables("aside");
    if blocks.len() > ASIDE {
        page.warnings.push(format!(
            "settings.pages.aside: more than {ASIDE} blocks, the rest ignored"
        ));
    }
    let aside = blocks
        .iter()
        .take(ASIDE)
        .filter_map(|block| {
            let mut block = reader(block, "settings.pages.aside.", &mut *page.warnings);
            block.check(&["title", "text"]);
            let (title, text) = (block.text("title"), block.text("text"));
            if title.is_none() && text.is_none() {
                block
                    .warnings
                    .push("settings.pages.aside: an empty block, ignored".into());
            }
            Some((title.unwrap_or_default(), text.unwrap_or_default()))
                .filter(|(t, x)| !t.is_empty() || !x.is_empty())
        })
        .collect();
    let aside_note = page.text("aside_note");
    let rows = page.tables("rows");
    let rows = rows
        .iter()
        .filter_map(|row| read_row(row, api, ids, warnings))
        .collect();
    Some(Page {
        id,
        title,
        rows,
        detail,
        hint,
        aside,
        aside_note,
    })
}

fn read_row(table: &Table, api: i64, ids: &[&str], warnings: &mut Vec<String>) -> Option<Row> {
    let at = "settings.pages.rows.";
    let table = &older(table, ROW_3, api, at, warnings);
    let mut row = reader(table, at, warnings);
    row.check(&[
        "type",
        "label",
        "subtitle",
        "section",
        "key",
        "default",
        "choices",
        "labels",
        "min",
        "max",
        "step",
        "action",
        "confirm",
        "id",
        "value",
        "secret",
        "open",
        "alt_action",
        "alt_label",
        "icon",
        "action_label",
        "page",
    ]);
    let kind = row.text("type")?;
    if api < API_3 && TYPES_3.contains(&kind.as_str()) {
        row.warnings.push(format!(
            "settings.pages.rows: type {kind} needs api_version = {API_3}, ignored"
        ));
        return None;
    }
    let key = || row_key(table);
    let flag = |row: &mut Reader| {
        row.flag("default")
            .map_or("0", |on| if on { "1" } else { "0" })
            .to_owned()
    };
    let (kind, default) = match kind.as_str() {
        "toggle" => (RowKind::Toggle { key: key()? }, flag(&mut row)),
        "check" => (RowKind::Check { key: key()? }, flag(&mut row)),
        "value" => {
            if !table.contains_key("choices") {
                row.warnings
                    .push(format!("{at}choices: missing in a value row, ignored"));
                return None;
            }
            let choices = row.texts("choices");
            let mut labels = row.texts("labels");
            labels.resize(choices.len(), String::new());
            // `choices = []`: the module sends them with `ui.update`; until
            // then the row shows "…" and its saved value, or `default`.
            let default = if choices.is_empty() {
                row.text("default").unwrap_or_default()
            } else {
                row.text("default")
                    .filter(|d| choices.contains(d))
                    .or_else(|| choices.first().cloned())?
            };
            let key = key()?;
            let action = row
                .text("action")
                .filter(|_| api >= API_3)
                .map(|action| (action, row.text("action_label").unwrap_or_default()));
            let alt = row
                .text("alt_action")
                .map(|action| (action, row.text("alt_label").unwrap_or_default()));
            (
                RowKind::Value {
                    key,
                    choices,
                    labels,
                    action,
                    alt,
                },
                default,
            )
        }
        "slider" => {
            let (min, max) = (row.int("min").unwrap_or(0), row.int("max").unwrap_or(100));
            let step = row.int("step").unwrap_or(1).max(1);
            if min > max || (max - min) / step > 200 {
                row.warnings
                    .push("settings.pages.rows: slider range too wide, ignored".into());
                return None;
            }
            let choices: Vec<String> = (min..=max)
                .step_by(step as usize)
                .map(|n| n.to_string())
                .collect();
            let default = row
                .int("default")
                .map(|d| d.to_string())
                .filter(|d| choices.contains(d))
                .unwrap_or_else(|| choices[0].clone());
            let labels = choices.clone();
            (
                RowKind::Value {
                    key: key()?,
                    choices,
                    labels,
                    action: None,
                    alt: None,
                },
                default,
            )
        }
        "action" => (
            RowKind::Action {
                action: row.text("action")?,
                confirm: row.text("confirm"),
                // The name rides here until the registry swaps in the SVG.
                icon: row.text("icon").filter(|i| icon_ok(i)).map(Into::into),
            },
            String::new(),
        ),
        "text" => (
            RowKind::Text {
                id: row.text("id")?,
            },
            row.text("value").unwrap_or_default(),
        ),
        "progress" => (
            RowKind::Progress {
                id: row.text("id")?,
            },
            String::new(),
        ),
        "list" => {
            let open = row.text("open").and_then(|open| {
                let page = ids.iter().position(|id| *id == open);
                if page.is_none() {
                    row.warnings
                        .push(format!("{at}open: no page {open}, ignored"));
                }
                page.map(|p| p as u8)
            });
            let alt = row
                .text("alt_action")
                .map(|action| (action, row.text("alt_label").unwrap_or_default()));
            (
                RowKind::List {
                    id: row.text("id")?,
                    open,
                    alt,
                },
                String::new(),
            )
        }
        "stats" => (
            RowKind::Stats {
                id: row.text("id")?,
            },
            String::new(),
        ),
        "header" => (
            RowKind::Header {
                id: row.text("id")?,
            },
            String::new(),
        ),
        "bars" => (
            RowKind::Bars {
                id: row.text("id")?,
            },
            String::new(),
        ),
        "facts" => (
            RowKind::Facts {
                id: row.text("id")?,
            },
            String::new(),
        ),
        "page" => {
            let wanted = row.text("page")?;
            let Some(page) = ids.iter().position(|id| *id == wanted) else {
                row.warnings
                    .push(format!("{at}page: no page {wanted}, ignored"));
                return None;
            };
            (RowKind::Page { page: page as u8 }, String::new())
        }
        "keyboard" => (
            RowKind::Keyboard {
                key: key()?,
                max: row.int("max").map_or(64, |m| m.clamp(1, 64) as u8),
                secret: row.flag("secret").unwrap_or(false),
            },
            row.text("default").unwrap_or_default(),
        ),
        other => {
            row.warnings.push(format!(
                "settings.pages.rows: type {other} unknown, ignored"
            ));
            return None;
        }
    };
    Some(Row {
        label: row.text("label").unwrap_or_default(),
        subtitle: row.text("subtitle"),
        section: row.text("section"),
        kind,
        default,
    })
}
/// Setting keys and entry ids: short ASCII words.
fn key_ok(key: &str) -> bool {
    (1..=40).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}
/// A settings key: what `settings.set` and the JSON file use.
fn row_key(table: &Table) -> Option<String> {
    table
        .get("key")
        .and_then(Value::as_str)
        .filter(|k| key_ok(k))
        .map(str::to_owned)
}

/// The module's `locales/<language>.toml`: flat text keys.
pub fn locale(dir: &Path, language: &str) -> Option<Table> {
    let text = read_utf8(
        &dir.join("locales").join(format!("{language}.toml")),
        256 << 10,
        Symlinks::Reject,
    )
    .ok()?;
    let table: Table = toml::from_str(&text).ok()?;
    Some(
        table
            .into_iter()
            .filter(|(_, v)| v.is_str())
            .collect::<Table>(),
    )
}

/// The SVG is one of Lucide 0.468.0's icons, unmodified (first 16 bytes of
/// each SHA-256, sorted).
pub fn lucide(svg: &[u8]) -> bool {
    static TABLE: &[u8] = include_bytes!("lucide.bin");
    let digest = Sha256::digest(svg);
    TABLE
        .chunks_exact(16)
        .collect::<Vec<_>>()
        .binary_search(&&digest[..16])
        .is_ok()
}

/// Everything `--check-module` and an install verify in a module folder.
pub fn check(dir: &Path) -> Result<(Manifest, Vec<String>), Vec<String>> {
    let source = read_utf8(&dir.join(FILE), 64 << 10, Symlinks::Reject)
        .map_err(|e| vec![format!("{FILE}: {e}")])?;
    let (manifest, warnings) = parse(&source)?;
    let mut errors = Vec::new();
    if dir.file_name().and_then(|n| n.to_str()) != Some(manifest.id.as_str()) {
        errors.push(format!("the folder must be named {}", manifest.id));
    }
    // A system app's code ships with the system, never in the module.
    let entry = dir.join(&manifest.entry);
    if manifest.runtime != Runtime::System
        && !fs::symlink_metadata(&entry).is_ok_and(|m| m.is_file())
    {
        errors.push(format!("run.entry: {} is not a file", manifest.entry));
    }
    if locale(dir, "en").is_none() {
        errors.push("locales/en.toml: required".into());
    }
    let icons: BTreeSet<&str> = manifest
        .icon
        .iter()
        .map(String::as_str)
        .chain(
            manifest
                .tiles
                .iter()
                .chain(&manifest.shortcuts)
                .chain(&manifest.widgets)
                .filter_map(|e| e.icon.as_deref()),
        )
        .chain(manifest.app.iter().filter_map(|a| a.icon.as_deref()))
        .chain(
            manifest
                .pages
                .iter()
                .flat_map(|p| &p.rows)
                .filter_map(|r| match &r.kind {
                    RowKind::Action { icon, .. } => icon.as_deref(),
                    _ => None,
                }),
        )
        .collect();
    for icon in icons {
        let path = dir.join("icons").join(format!("{icon}.svg"));
        match read_bytes(&path, 16 << 10, Symlinks::Reject) {
            Ok(svg) if lucide(&svg) => {}
            Ok(_) => errors.push(format!("icons/{icon}.svg: not an unmodified Lucide icon")),
            Err(_) => errors.push(format!("icons/{icon}.svg: missing")),
        }
    }
    if let Some(art) = manifest.app.as_ref().and_then(|a| a.art.as_ref()) {
        match read_bytes(&dir.join(art), ART_BYTES, Symlinks::Reject) {
            Ok(bytes) if super::app::picture(&bytes) => {}
            Ok(_) => errors.push(format!("app.art: {art} is not a PNG, JPEG or WebP")),
            Err(_) => errors.push(format!("app.art: {art} is missing or over 1 MiB")),
        }
    }
    if errors.is_empty() {
        Ok((manifest, warnings))
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
id = "bateria-detalhada"
version = "1.0.0"
api_version = 1
name = "@name"
icon = "battery-full"
color = "red"
[run]
runtime = "bash"
entry = "main.sh"
mode = "daemon"
[limits]
memory_mb = 500
[permissions]
read = ["roms"]
[[hooks]]
event = "focus.game"
[[hooks]]
event = "launch.before"
[[start.tiles]]
id = "bateria"
label = "@name"
open = "main"
[[start.tiles]]
id = "lost"
open = "nowhere"
[[start.widgets]]
id = "carga"
label = "@name"
open = "main"
[[settings.pages]]
id = "main"
title = "@name"
[[settings.pages.rows]]
type = "slider"
key = "brilho"
min = 0
max = 100
step = 25
default = 50
[[settings.pages.rows]]
type = "toggle"
key = "watts"
default = true
[[settings.pages.rows]]
type = "radio"
[[settings.pages.rows]]
type = "progress"
id = "envio"
[[settings.pages.rows]]
type = "list"
id = "jogos"
"#;

    #[test]
    fn a_good_manifest_parses_with_warnings_for_what_is_dropped() {
        let (manifest, warnings) = parse(GOOD).unwrap();
        assert_eq!(manifest.id, "bateria-detalhada");
        assert_eq!(manifest.memory_mb, 64, "clamped");
        assert_eq!(
            manifest.permissions.tokens(),
            ["read:roms".to_owned()].into()
        );
        assert_eq!(manifest.hooks, ["focus.game"]);
        assert_eq!(manifest.tiles.len(), 1);
        assert_eq!(manifest.tiles[0].target, Target::Page(0));
        assert_eq!(manifest.widgets[0].id, "carga");
        let rows = &manifest.pages[0].rows;
        assert_eq!(rows.len(), 4);
        assert!(matches!(&rows[2].kind, RowKind::Progress { id } if id == "envio"));
        assert!(matches!(&rows[3].kind, RowKind::List { id, .. } if id == "jogos"));
        assert_eq!(rows[0].default, "50");
        assert!(matches!(&rows[0].kind, RowKind::Value { choices, .. } if choices.len() == 5));
        assert_eq!(rows[1].default, "1");
        for expected in ["color", "launch.before", "nowhere", "radio"] {
            assert!(
                warnings.iter().any(|w| w.contains(expected)),
                "{expected}: {warnings:?}"
            );
        }
    }

    #[test]
    fn roms_folder_needs_api_6_and_is_granted_apart() {
        let module = |api: i64| {
            format!(
                "id = \"ajuste-cpu\"\nversion = \"1.0.0\"\napi_version = {api}\nname = \"A\"\n\
                 [run]\nruntime = \"sh\"\nentry = \"main.sh\"\nmode = \"oneshot\"\n\
                 [permissions]\nroms_folder = true\n"
            )
        };
        let (ok, _) = parse(&module(6)).expect("api 6");
        assert!(ok.permissions.roms_folder);
        assert!(ok.permissions.tokens().contains("roms_folder"));
        assert!(!ok.permissions.without(&["roms_folder".into()]).roms_folder);
        let old = parse(&module(5)).unwrap_err();
        assert!(old.iter().any(|e| e.contains("roms_folder")), "{old:?}");
    }
    #[test]
    fn identity_run_and_permissions_are_fatal() {
        let errors = parse("id = \"X\"\nversion = \"1\"\n[permissions]\nwrite = [\"saves\"]\nfoo = 1\n[permissions.x]\n")
            .unwrap_err();
        for expected in [
            "id:",
            "version:",
            "api_version:",
            "run.runtime",
            "run.entry",
            "write",
            "foo",
            "x",
        ] {
            assert!(
                errors.iter().any(|e| e.contains(expected)),
                "{expected}: {errors:?}"
            );
        }
        let python = GOOD.replace("runtime = \"bash\"", "runtime = \"python3\"");
        assert!(parse(&python).is_err(), "only shell and native code");
        let escape = GOOD.replace("main.sh", "../../bin/sh");
        assert!(parse(&escape).is_err());
        let secret = GOOD.replace("read = [\"roms\"]", "config_read = [\"wifi.key\"]");
        assert!(parse(&secret).is_err());
    }

    #[test]
    fn api_2_permissions_are_closed_lists_and_need_api_2() {
        let asks = "launch = true\nconfig_write = [\"system.cpugovernor\"]\n\
                    hooks = [\"launch\"]\nsystem = [\"cpu-profile\"]";
        let two = GOOD
            .replace("api_version = 1", "api_version = 2")
            .replace("read = [\"roms\"]", asks);
        let (manifest, _) = parse(&two).unwrap();
        let tokens: Vec<String> = manifest.permissions.tokens().into_iter().collect();
        assert_eq!(
            tokens,
            [
                "config_write:system.cpugovernor",
                "hooks:launch",
                "launch",
                "system:cpu-profile"
            ]
        );
        let granted = ["launch".to_owned(), "hooks:launch".to_owned()];
        let added = manifest.permissions.without(&granted).tokens();
        assert_eq!(added.len(), 2, "{added:?}");
        let kept = manifest.permissions.only(&granted).tokens();
        assert_eq!(kept, granted.into_iter().collect());
        let one = GOOD.replace("read = [\"roms\"]", asks);
        let errors = parse(&one).unwrap_err();
        assert!(
            errors.iter().any(|e| e.contains("api_version = 2")),
            "{errors:?}"
        );
        for (key, value) in [
            ("config_write", "\"wifi.key\""),
            ("config_write", "\"system.timezone\""),
            ("hooks", "\"input\""),
            ("system", "\"reboot\""),
            ("system", "\"wifictl connect\""),
        ] {
            let bad = two.replace("launch = true", &format!("launch = true\n{key}_x = 0"));
            assert!(parse(&bad).is_err(), "unknown key");
            let line = format!("{key} = [{value}]");
            let bad = two
                .lines()
                .map(|l| {
                    if l.starts_with(&format!("{key} =")) {
                        line.as_str()
                    } else {
                        l
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(parse(&bad).is_err(), "{line}");
        }
        assert!(
            api_ok(1)
                && api_ok(3)
                && api_ok(4)
                && api_ok(5)
                && api_ok(6)
                && !api_ok(7)
                && !api_ok(0)
        );
    }

    #[test]
    fn api_3_brings_cpu_tune_and_the_detail_page() {
        let three = r#"
id = "ajuste-cpu"
version = "1.0.0"
api_version = 3
[run]
runtime = "bash"
entry = "main.sh"
mode = "daemon"
[permissions]
hooks = ["launch"]
system = ["cpu-tune"]
[[settings.pages]]
id = "main"
hint = "@hint"
[[settings.pages.rows]]
type = "stats"
id = "resumo"
[[settings.pages.rows]]
type = "list"
id = "jogos"
open = "jogo"
alt_action = "reaprender"
alt_label = "@relearn"
[[settings.pages.rows]]
type = "list"
id = "outros"
open = "nenhuma"
[[settings.pages]]
id = "jogo"
layout = "detail"
[[settings.pages.rows]]
type = "header"
id = "cabeca"
[[settings.pages.rows]]
type = "bars"
id = "barras"
[[settings.pages.rows]]
type = "facts"
id = "fatos"
[[settings.pages.rows]]
type = "action"
action = "maximo"
icon = "zap"
"#;
        let (manifest, warnings) = parse(three).unwrap();
        assert_eq!(manifest.permissions.system, ["cpu-tune"]);
        let (main, detail) = (&manifest.pages[0], &manifest.pages[1]);
        assert_eq!(main.hint.as_deref(), Some("@hint"));
        assert!(!main.detail && detail.detail);
        assert!(matches!(&main.rows[0].kind, RowKind::Stats { id } if id == "resumo"));
        assert!(matches!(
            &main.rows[1].kind,
            RowKind::List { open: Some(1), alt: Some((action, label)), .. }
                if action == "reaprender" && label == "@relearn"
        ));
        assert!(matches!(
            &main.rows[2].kind,
            RowKind::List { open: None, .. }
        ));
        assert!(
            warnings.iter().any(|w| w.contains("nenhuma")),
            "{warnings:?}"
        );
        assert_eq!(detail.rows.len(), 4);
        assert!(matches!(
            &detail.rows[3].kind,
            RowKind::Action { icon: Some(icon), .. } if &**icon == "zap"
        ));
        // An API 2 module keeps working, without what API 3 brought.
        let two = three.replace("api_version = 3", "api_version = 2");
        let errors = parse(&two).unwrap_err();
        assert!(errors.iter().any(|e| e.contains("cpu-tune")), "{errors:?}");
        let two = two.replace("system = [\"cpu-tune\"]", "system = [\"cpu-profile\"]");
        let (manifest, warnings) = parse(&two).unwrap();
        let (main, detail) = (&manifest.pages[0], &manifest.pages[1]);
        assert!(main.hint.is_none() && !detail.detail);
        assert_eq!(main.rows.len(), 2, "stats needs API 3");
        assert!(matches!(
            &main.rows[0].kind,
            RowKind::List {
                open: None,
                alt: None,
                ..
            }
        ));
        assert_eq!(detail.rows.len(), 1, "only the action");
        assert!(matches!(
            &detail.rows[0].kind,
            RowKind::Action { icon: None, .. }
        ));
        for expected in ["layout", "hint", "open", "alt_action", "icon", "type stats"] {
            assert!(
                warnings.iter().any(|w| w.contains(expected)),
                "{expected}: {warnings:?}"
            );
        }
    }

    #[test]
    fn api_3_pages_get_a_side_panel_tuner_rows_and_page_links() {
        let three = r#"
id = "desempenho"
version = "1.0.0"
api_version = 3
[run]
runtime = "bash"
entry = "main.sh"
mode = "daemon"
[[settings.pages]]
id = "main"
[[settings.pages.rows]]
type = "page"
page = "tensoes"
label = "@row.tensoes"
[[settings.pages.rows]]
type = "page"
page = "nenhuma"
[[settings.pages]]
id = "tensoes"
aside = [
    { title = "@aside.boot", text = "@aside.boot_text" },
    { title = "@aside.steps", text = "@aside.steps_text" },
    { text = "@aside.more" },
    { title = "@aside.fourth", text = "@aside.fourth" },
]
aside_note = "@aside.note"
[[settings.pages.rows]]
type = "value"
key = "cpu_1416"
choices = []
action = "aplicar"
action_label = "@apply"
alt_action = "todos"
alt_label = "@all"
[[settings.pages.rows]]
type = "value"
key = "cpu_1296"
choices = []
default = "1300"
[[settings.pages.rows]]
type = "value"
key = "sem_escolhas"
"#;
        let (manifest, warnings) = parse(three).unwrap();
        let (main, tuner) = (&manifest.pages[0], &manifest.pages[1]);
        assert_eq!(main.rows.len(), 1, "{warnings:?}");
        assert!(matches!(main.rows[0].kind, RowKind::Page { page: 1 }));
        assert!(warnings.iter().any(|w| w.contains("no page nenhuma")));
        assert_eq!(
            tuner.aside,
            [
                ("@aside.boot".into(), "@aside.boot_text".into()),
                ("@aside.steps".into(), "@aside.steps_text".into()),
                (String::new(), "@aside.more".into()),
            ]
        );
        assert!(warnings.iter().any(|w| w.contains("more than 3 blocks")));
        assert_eq!(tuner.aside_note.as_deref(), Some("@aside.note"));
        assert_eq!(tuner.rows.len(), 2, "a value row needs choices, if empty");
        assert!(warnings.iter().any(|w| w.contains("choices: missing")));
        assert!(matches!(
            &tuner.rows[0].kind,
            RowKind::Value { choices, action: Some((a, al)), alt: Some((x, xl)), .. }
                if choices.is_empty() && a == "aplicar" && al == "@apply"
                    && x == "todos" && xl == "@all"
        ));
        assert_eq!(tuner.rows[0].default, "");
        assert_eq!(tuner.rows[1].default, "1300", "kept until the choices come");
        // Before API 3: no panel, no page row, no buttons on a value row.
        let (manifest, warnings) =
            parse(&three.replace("api_version = 3", "api_version = 2")).unwrap();
        let (main, tuner) = (&manifest.pages[0], &manifest.pages[1]);
        assert!(main.rows.is_empty());
        assert!(tuner.aside.is_empty() && tuner.aside_note.is_none());
        assert!(matches!(
            &tuner.rows[0].kind,
            RowKind::Value {
                action: None,
                alt: None,
                ..
            }
        ));
        for expected in ["aside", "aside_note", "action_label", "type page"] {
            assert!(
                warnings.iter().any(|w| w.contains(expected)),
                "{expected}: {warnings:?}"
            );
        }
    }

    #[test]
    fn api_4_brings_apps_and_install() {
        let four = r#"
id = "catalogo"
version = "1.0.0"
api_version = 4
[run]
runtime = "sh"
entry = "main.sh"
mode = "daemon"
[app]
label = "@app"
icon = "store"
art = "art/app.png"
home = "catalog"
[permissions]
net = true
install = ["gb", "ports"]
launch = true
"#;
        assert!(
            parse(&four.replace("\"gb\"", "\"tools\"")).is_err(),
            "never a runner"
        );
        let (manifest, warnings) = parse(four).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let app = manifest.app.clone().unwrap();
        assert_eq!(app.home, "catalog");
        assert_eq!(app.art.as_deref(), Some("art/app.png"));
        assert!(manifest.permissions.tokens().contains("install:ports"));
        assert!(
            !super::super::permanent(&manifest),
            "only while the app is open"
        );
        // An app is a daemon, and says where it starts.
        let oneshot = four.replace("mode = \"daemon\"", "mode = \"oneshot\"");
        assert!(parse(&oneshot)
            .unwrap_err()
            .iter()
            .any(|e| e.contains("app")));
        assert!(parse(&four.replace("home = \"catalog\"", "")).is_err());
        let escape = four.replace("art/app.png", "../x.png");
        assert!(parse(&escape).unwrap().0.app.unwrap().art.is_none());
        assert!(parse(&four.replace("\"gb\", ", "\"../gb\", ")).is_err());
        // Older manifests: install is refused, [app] ignored with a warning.
        let three = four.replace("api_version = 4", "api_version = 3");
        let errors = parse(&three).unwrap_err();
        assert!(errors.iter().any(|e| e.contains("install")), "{errors:?}");
        let three = three.replace("install = [\"gb\", \"ports\"]\n", "");
        let (manifest, warnings) = parse(&three).unwrap();
        assert!(manifest.app.is_none());
        assert!(
            warnings.iter().any(|w| w.starts_with("app:")),
            "{warnings:?}"
        );
    }

    #[test]
    fn only_safe_values_reach_writable_settings() {
        assert!(writable("system.cpugovernor", "performance"));
        for bad in ["performance; reboot", "$(reboot)", "userspace", ""] {
            assert!(!writable("system.cpugovernor", bad), "{bad}");
        }
        assert!(writable("global.netplay.nickname", "Ana 2"));
        for bad in ["--host", "a\nb", "   ", &"x".repeat(33)] {
            assert!(!writable("global.netplay.nickname", bad), "{bad:?}");
        }
        assert!(!writable("system.timezone", "UTC"));
    }

    #[test]
    fn only_unmodified_lucide_icons_pass() {
        let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default/icons");
        let svg = fs::read(icons.join("cpu.svg")).unwrap();
        assert!(lucide(&svg));
        let mut changed = svg.clone();
        changed.extend_from_slice(b" ");
        assert!(!lucide(&changed));
    }
}
