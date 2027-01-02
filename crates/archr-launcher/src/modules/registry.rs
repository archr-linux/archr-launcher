//! What is installed and what the user decided (modules.toml), the settings
//! files, and the `View` the screens draw, in the launcher's language.
use super::manifest::{self, Manifest, ALIASES};
use archr_io::{atomic_publish, read_bytes, read_utf8, Symlinks};
use archr_ui::modules::{Module, Permission, RowKind, Status};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};
use toml::{Table, Value};

/// Where modules live; every path under the launcher's own folder.
#[derive(Clone, Debug)]
pub struct Dirs {
    /// `modules/<id>/`: the code, root-owned.
    pub modules: PathBuf,
    /// modules.toml: one record per module.
    pub state: PathBuf,
    /// `module-settings/<id>.json`, written only by the launcher.
    pub settings: PathBuf,
    /// `module-data/<id>/`, the module's own writable folder.
    pub data: PathBuf,
    /// The reviewed list that came with the launcher, for a console that
    /// never had a network; its signature beside it (`.sig`).
    pub shipped: Option<PathBuf>,
}
impl Dirs {
    pub fn new(base: &Path) -> Self {
        Self {
            modules: base.join("modules"),
            state: base.join("modules.toml"),
            settings: base.join("module-settings"),
            data: base.join("module-data"),
            shipped: None,
        }
    }
    pub fn with_shipped(mut self, list: PathBuf) -> Self {
        self.shipped = Some(list);
        self
    }
    pub fn module(&self, id: &str) -> PathBuf {
        self.modules.join(id)
    }
    pub fn previous(&self, id: &str) -> PathBuf {
        self.modules.join(format!(".previous-{id}"))
    }
    pub fn settings_file(&self, id: &str) -> PathBuf {
        self.settings.join(format!("{id}.json"))
    }
    /// The values of `secret` keyboard rows, apart: 0600, the module's own.
    pub fn secrets_file(&self, id: &str) -> PathBuf {
        self.settings.join(format!("{id}.secret.json"))
    }
    pub fn data_dir(&self, id: &str) -> PathBuf {
        self.data.join(id)
    }
}

/// The user's decisions about one module.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// `owner/repo` of the store release; empty for a local folder.
    pub source: String,
    pub version: String,
    /// Permission tokens the user accepted (`Permissions::tokens`).
    pub granted: Vec<String>,
    /// The user saw the permission page and accepted it.
    pub consent: bool,
    pub enabled: bool,
    /// Switched off after repeated failures, until the user switches it on.
    pub failed: bool,
    /// SHA-256 of the installed package, for the reviewed badge.
    pub digest: String,
    /// `tree` of the folder as the store installed it: the badge needs the
    /// files on disk to still be those.
    pub content: String,
    /// The digest of the version before the last update, for a rollback.
    pub previous_digest: String,
    /// Its `tree`, restored with it.
    pub previous_content: String,
    /// A package that failed and was rolled back: automatic updates never
    /// take it again.
    pub bad_digest: String,
    /// When it last ran, and when the store last updated it on its own
    /// (seconds since 1970; 0 = never).
    pub used: u64,
    pub auto_updated: u64,
}
/// The most bytes of file content `tree` reads: past it, no hash.
pub const TREE_LIMIT: u64 = 32 << 20;
/// SHA-256 of a module folder's files: every path, kind and content, in
/// name order. `None` with anything but files and folders (a link), or
/// past `TREE_LIMIT` bytes of content.
pub fn tree(dir: &Path) -> Option<String> {
    tree_within(dir, TREE_LIMIT)
}
/// `tree` with another limit. Files are read in blocks, each counted
/// against what is left before it is read: a big file never lands in memory.
pub fn tree_within(dir: &Path, limit: u64) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    fn file(path: &Path, size: u64, hash: &mut Sha256, left: &mut u64) -> Option<()> {
        *left = left.checked_sub(size)?;
        let mut file = fs::File::open(path).ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut block = vec![0u8; 64 << 10];
        let mut read = 0u64;
        loop {
            let n = file.read(&mut block).ok()?;
            if n == 0 {
                break;
            }
            read += n as u64;
            // It grew since it was measured: not the counted file.
            if read > size {
                return None;
            }
            hash.update(&block[..n]);
        }
        (read == size).then_some(())
    }
    fn walk(dir: &Path, base: &Path, hash: &mut Sha256, left: &mut u64) -> Option<()> {
        let mut entries: Vec<_> = fs::read_dir(dir).ok()?.collect::<Result<_, _>>().ok()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let name = path.strip_prefix(base).ok()?.to_str()?.to_owned();
            let kind = entry.file_type().ok()?;
            if kind.is_dir() {
                hash.update(format!("d {name}\0"));
                walk(&path, base, hash, left)?;
            } else if kind.is_file() {
                let size = entry.metadata().ok()?.len();
                hash.update(format!("f {name} {size}\0"));
                file(&path, size, hash, left)?;
            } else {
                return None;
            }
        }
        Some(())
    }
    let mut hash = Sha256::new();
    let mut left = limit;
    walk(dir, dir, &mut hash, &mut left)?;
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Some(format!("sha256:{hex}"))
}

/// Module uids, which are also their gids: above useradd's UID_MAX (60000)
/// and systemd-homed's 60001–60513, below DynamicUser's 61184–65519.
pub const UIDS: std::ops::Range<u32> = 60600..61100;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub modules: BTreeMap<String, Record>,
    /// Each module's own uid. Kept when the module is removed with its data
    /// kept, so the files still belong to it if it comes back.
    pub uids: BTreeMap<String, u32>,
    /// When the store was last asked for automatic updates (seconds since
    /// 1970).
    pub checked: u64,
}
impl State {
    /// The module's uid: the one it has, else the first free one from a
    /// hash of its id; `None` once the range is full.
    pub fn uid(&mut self, id: &str) -> Option<u32> {
        let taken = |uids: &BTreeMap<String, u32>, uid: u32| {
            !UIDS.contains(&uid) || uids.iter().any(|(k, v)| k != id && *v == uid)
        };
        match self.uids.get(id) {
            Some(&uid) if !taken(&self.uids, uid) => return Some(uid),
            _ => self.uids.remove(id),
        };
        let span = UIDS.end - UIDS.start;
        // FNV-1a: the same first choice on every build.
        let hash = id.bytes().fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
        let uid = (0..span)
            .map(|i| UIDS.start + (hash % span + i) % span)
            .find(|&uid| !taken(&self.uids, uid))?;
        self.uids.insert(id.to_owned(), uid);
        Some(uid)
    }
    pub fn load(path: &Path) -> Self {
        read_utf8(path, 256 << 10, Symlinks::Reject)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        atomic_publish(path, true, |file| {
            io::Write::write_all(file, text.as_bytes())
        })
    }
}

/// One folder of `modules/`.
#[derive(Clone, Debug)]
pub struct Installed {
    pub id: String,
    pub dir: PathBuf,
    pub manifest: Option<Manifest>,
    /// Why it cannot run.
    pub problem: String,
    pub compatible: bool,
    /// The module's catalog in the launcher's language, then English.
    pub catalog: (Table, Table),
}
impl Installed {
    pub fn read(dir: &Path, language: &str) -> Self {
        let id = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        let (manifest, problem) = match manifest::check(dir) {
            Ok((manifest, warnings)) => {
                for warning in warnings {
                    log::warn!("Module {id}: {warning}");
                }
                (Some(manifest), String::new())
            }
            Err(errors) => {
                log::warn!("Module {id} is not valid: {}", errors.join("; "));
                (None, errors.join("\n"))
            }
        };
        let compatible = manifest.as_ref().is_some_and(|m| {
            manifest::api_ok(m.api_version)
                && !archr_ui::settings::store::newer(&m.min_launcher, env!("CARGO_PKG_VERSION"))
        });
        let file = language.replace('-', "_");
        let short = file.split('_').next().unwrap_or("en");
        let local = manifest::locale(dir, &file)
            .or_else(|| manifest::locale(dir, short))
            .unwrap_or_default();
        Self {
            id,
            dir: dir.to_owned(),
            manifest,
            problem,
            compatible,
            catalog: (local, manifest::locale(dir, "en").unwrap_or_default()),
        }
    }
    /// `@key` from the module's catalog; other text as it is.
    pub fn tr(&self, text: &str) -> String {
        let Some(key) = text.strip_prefix('@') else {
            return text.to_owned();
        };
        [&self.catalog.0, &self.catalog.1]
            .iter()
            .find_map(|table| table.get(key).and_then(Value::as_str))
            .unwrap_or(key)
            .to_owned()
    }
    /// A `ui.update`/`ui.notify` value: text, `@key`, or `{key, args}`.
    pub fn message(&self, value: &Json) -> Option<String> {
        let text = match value {
            Json::String(text) => self.tr(text),
            Json::Object(map) => {
                let args = map.get("args").and_then(Json::as_object);
                fill(&self.tr(map.get("key")?.as_str()?), |name| {
                    match args?.get(name)? {
                        Json::String(s) => Some(s.clone()),
                        Json::Number(n) => Some(n.to_string()),
                        _ => None,
                    }
                })
            }
            _ => return None,
        };
        Some(
            text.chars()
                .filter(|c| !c.is_control())
                .take(MESSAGE)
                .collect(),
        )
    }
    /// `name` or `description`: `@key`, text, or a table by language.
    fn names(&self, value: Option<&Value>, language: &str) -> String {
        match value {
            Some(Value::Table(_)) => archr_ui::layout::Names::parse(value, "module")
                .get(language)
                .unwrap_or_default()
                .to_owned(),
            Some(Value::String(text)) => self.tr(text),
            _ => String::new(),
        }
    }
}

/// A message's text: `{name}` filled from `arg` in one pass over the
/// template, never over what an argument brought, and no longer than
/// `MESSAGE` characters however long the arguments are.
fn fill(template: &str, arg: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while out.chars().count() < MESSAGE {
        let Some(open) = rest.find('{') else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after
            .find('}')
            .and_then(|close| Some((close, arg(&after[..close])?)))
        {
            Some((close, value)) => {
                out.extend(value.chars().take(MESSAGE));
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.chars().take(MESSAGE).collect()
}
/// The longest text a module's message becomes.
const MESSAGE: usize = 200;

/// Every module folder, by id; staging and previous versions are skipped.
pub fn scan(dirs: &Dirs, language: &str) -> Vec<Installed> {
    let mut found: Vec<Installed> = fs::read_dir(&dirs.modules)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| Installed::read(&e.path(), language))
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// The systems' full names by folder name, from the catalog; `ports` is
/// PortMaster's.
pub fn system_names(catalog: Option<&Path>) -> BTreeMap<String, String> {
    let mut names: BTreeMap<String, String> = catalog
        .and_then(|path| archr_index::load_systems(path).ok())
        .into_iter()
        .flatten()
        .map(|s| (s.name, s.fullname))
        .collect();
    names.insert(super::app::PORTS.into(), "Ports (PortMaster)".into());
    names
}

/// What a module asks for, as the permission page lists it; `names` gives
/// the systems' full names.
pub fn permissions(manifest: &Manifest, names: &BTreeMap<String, String>) -> Vec<Permission> {
    let line = |key, detail: &str, sensitive| Permission {
        key,
        detail: detail.to_owned(),
        sensitive,
    };
    let granted = &manifest.permissions;
    let mut list = Vec::new();
    // A system app (API 5): every file of the user, as the system.
    if granted.files {
        list.push(line("modules.perm_files", "", true));
    }
    if granted.net {
        list.push(line("modules.perm_net", "modules.perm_net_detail", true));
    }
    if granted.roms_folder {
        // Its folder and the internet together could fetch or send files.
        let path = format!("{}/{}", manifest::ROMS_ROOT, manifest.id);
        list.push(line("modules.perm_roms_folder", &path, granted.net));
    }
    for alias in &granted.read {
        let path = ALIASES.iter().find(|(a, _)| a == alias).map_or("", |a| a.1);
        let key = match alias.as_str() {
            "roms" => "modules.perm_read_roms",
            "bios" => "modules.perm_read_bios",
            _ => "modules.perm_read_screenshots",
        };
        // Reading and the internet together could send the files away.
        list.push(line(key, path, granted.net));
    }
    if !granted.config_read.is_empty() {
        list.push(line(
            "modules.perm_config_read",
            &granted.config_read.join(", "),
            false,
        ));
    }
    if !granted.config_write.is_empty() {
        // It changes what the user chose.
        list.push(line(
            "modules.perm_config_write",
            &granted.config_write.join(", "),
            true,
        ));
    }
    if granted.hooks.iter().any(|h| h == "launch") {
        list.push(line(
            "modules.perm_hooks_launch",
            "modules.perm_hooks_launch_detail",
            false,
        ));
    }
    // A screenshot it can also read could leave with the module.
    let reads_shots = granted.read.iter().any(|a| a == "screenshots");
    for (system, key, detail, sensitive) in [
        (
            "cpu-profile",
            "modules.perm_cpu_profile",
            "modules.perm_cpu_profile_detail",
            false,
        ),
        (
            "cpu-tune",
            "modules.perm_cpu_tune",
            "modules.perm_cpu_tune_detail",
            false,
        ),
        // It caps the clocks the games get.
        (
            "perf-limits",
            "modules.perm_perf_limits",
            "modules.perm_perf_limits_detail",
            true,
        ),
        // A voltage too low hangs the console until the guard undoes it.
        (
            "boot-tuning",
            "modules.perm_boot_tuning",
            "modules.perm_boot_tuning_detail",
            true,
        ),
        // A speed the RAM cannot take hangs the console until it drops.
        (
            "ddr-speed",
            "modules.perm_ddr_speed",
            "modules.perm_ddr_speed_detail",
            true,
        ),
        // The launcher asks the user, and the screen goes back by itself.
        (
            "refresh-rate",
            "modules.perm_refresh_rate",
            "modules.perm_refresh_rate_detail",
            false,
        ),
        (
            "brightness",
            "modules.perm_brightness",
            "modules.perm_brightness_detail",
            false,
        ),
        (
            "volume",
            "modules.perm_volume",
            "modules.perm_volume_detail",
            false,
        ),
        // It can cut the user's connection.
        (
            "wifi",
            "modules.perm_wifi",
            "modules.perm_wifi_detail",
            true,
        ),
        (
            "screenshot",
            "modules.perm_screenshot",
            "modules.perm_screenshot_detail",
            reads_shots,
        ),
    ] {
        if granted.system.iter().any(|s| s == system) {
            list.push(line(key, detail, sensitive));
        }
    }
    if granted.launch {
        list.push(line(
            "modules.perm_launch",
            "modules.perm_launch_detail",
            false,
        ));
    }
    if !granted.install.is_empty() {
        let systems: Vec<&str> = granted
            .install
            .iter()
            .map(|s| names.get(s).map_or(s.as_str(), String::as_str))
            .collect();
        // It writes into the user's library. The label takes the list.
        let detail = format!("|systems={}", systems.join(", "));
        list.push(line("modules.perm_install", &detail, true));
    }
    // The amber ones first: a list cut short never hides them.
    list.sort_by_key(|p| !p.sensitive);
    if list.is_empty() {
        list.push(line("modules.perm_none", "modules.perm_none_detail", false));
    }
    for (used, key) in [
        (!manifest.tiles.is_empty(), "modules.perm_tile"),
        (!manifest.shortcuts.is_empty(), "modules.perm_shortcut"),
        (!manifest.widgets.is_empty(), "modules.perm_widget"),
        (!manifest.quick.is_empty(), "modules.perm_quick"),
        (!manifest.pages.is_empty(), "modules.perm_page"),
        (manifest.app.is_some(), "modules.perm_app"),
        (super::permanent(manifest), "modules.perm_daemon"),
    ] {
        if used {
            list.push(line(key, "", false));
        }
    }
    list
}

/// Saved settings, string-typed for the screens; defaults fill the gaps.
pub fn settings(dirs: &Dirs, manifest: &Manifest) -> BTreeMap<String, String> {
    let load = |path: &Path| -> serde_json::Map<String, Json> {
        read_bytes(path, 64 << 10, Symlinks::Reject)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    };
    let saved = load(&dirs.settings_file(&manifest.id));
    let secrets = load(&dirs.secrets_file(&manifest.id));
    let mut values = BTreeMap::new();
    for row in manifest.pages.iter().flat_map(|p| &p.rows) {
        let Some(key) = row.kind.key() else { continue };
        let saved = if secret(&row.kind) { &secrets } else { &saved };
        let value = match saved.get(key) {
            Some(Json::Bool(on)) => if *on { "1" } else { "0" }.to_owned(),
            Some(Json::String(text)) => text.clone(),
            Some(Json::Number(n)) => n.to_string(),
            _ => row.default.clone(),
        };
        values.insert(key.to_owned(), value);
    }
    values
}

/// The JSON a module reads: toggles and checks as booleans, sliders as
/// numbers, the rest as text.
pub fn settings_json(manifest: &Manifest, values: &BTreeMap<String, String>) -> Json {
    let mut map = serde_json::Map::new();
    for row in manifest.pages.iter().flat_map(|p| &p.rows) {
        let Some(key) = row.kind.key() else { continue };
        let value = values.get(key).unwrap_or(&row.default);
        let json = match &row.kind {
            RowKind::Toggle { .. } | RowKind::Check { .. } => Json::Bool(value == "1"),
            // Choices the module sends itself (`choices = []`) stay text.
            RowKind::Value {
                labels, choices, ..
            } if !choices.is_empty() && labels == choices && value.parse::<i64>().is_ok() => {
                Json::from(value.parse::<i64>().unwrap_or(0))
            }
            _ => Json::String(value.clone()),
        };
        map.insert(key.to_owned(), json);
    }
    Json::Object(map)
}

fn secret(kind: &RowKind) -> bool {
    matches!(kind, RowKind::Keyboard { secret: true, .. })
}
/// Whether the module has `secret` rows, and so a secrets file.
pub fn has_secrets(manifest: &Manifest) -> bool {
    manifest
        .pages
        .iter()
        .flat_map(|p| &p.rows)
        .any(|r| secret(&r.kind))
}

/// Writes what a module reads: its settings (0644, the launcher's) and the
/// `secret` values apart (0600, handed to `owner`, the module's uid).
pub fn save_settings(
    dirs: &Dirs,
    manifest: &Manifest,
    values: &BTreeMap<String, String>,
    owner: Option<u32>,
) -> io::Result<()> {
    let all = settings_json(manifest, values);
    let hidden: Vec<&str> = manifest
        .pages
        .iter()
        .flat_map(|p| &p.rows)
        .filter(|r| secret(&r.kind))
        .filter_map(|r| r.kind.key())
        .collect();
    let part = |secrets: bool| -> Json {
        let map = all.as_object().into_iter().flatten();
        map.filter(|(k, _)| hidden.contains(&k.as_str()) == secrets)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    write_json(&dirs.settings_file(&manifest.id), &part(false), 0o644, None)?;
    let path = dirs.secrets_file(&manifest.id);
    if hidden.is_empty() {
        let _ = fs::remove_file(path);
        return Ok(());
    }
    write_json(&path, &part(true), 0o600, owner)
}
/// Mode and owner are set before the content is written: a secret is never
/// readable by anyone else, not even for a moment.
fn write_json(path: &Path, json: &Json, mode: u32, owner: Option<u32>) -> io::Result<()> {
    use std::os::unix::fs::{fchown, PermissionsExt};
    let text = json.to_string();
    atomic_publish(path, true, |file| {
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        if let Some(uid) = owner {
            fchown(&*file, Some(uid), Some(uid))?;
        }
        io::Write::write_all(file, text.as_bytes())
    })
}

/// One module for the screens, texts resolved.
pub fn module(
    dirs: &Dirs,
    installed: &Installed,
    record: Option<&Record>,
    (language, names): (&str, &BTreeMap<String, String>),
) -> Module {
    let record = record.cloned().unwrap_or_default();
    let Some(manifest) = &installed.manifest else {
        return Module {
            id: installed.id.clone(),
            name: installed.id.clone(),
            source: record.source,
            status: Status::Invalid,
            problem: installed.problem.clone(),
            ..Module::default()
        };
    };
    let tr = |text: &str| installed.tr(text);
    let svg = |name: &str| -> Option<Arc<str>> {
        let path = installed.dir.join("icons").join(format!("{name}.svg"));
        read_utf8(&path, 16 << 10, Symlinks::Reject)
            .ok()
            .map(Into::into)
    };
    let entries = |list: &[archr_ui::modules::Entry]| {
        list.iter()
            .map(|e| archr_ui::modules::Entry {
                id: e.id.clone(),
                label: tr(&e.label),
                icon: e.icon.as_deref().or(manifest.icon.as_deref()).and_then(svg),
                target: e.target.clone(),
            })
            .collect()
    };
    let granted = record.consent
        && manifest
            .permissions
            .tokens()
            .iter()
            .all(|t| record.granted.contains(t));
    let status = if record.failed {
        Status::Failed
    } else if !installed.compatible {
        Status::Incompatible
    } else {
        Status::Ready
    };
    Module {
        id: manifest.id.clone(),
        name: Some(installed.names(manifest.name.as_ref(), language))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| manifest.id.clone()),
        description: installed.names(manifest.description.as_ref(), language),
        author: manifest.author.clone(),
        version: manifest.version.clone(),
        license: manifest.license.clone(),
        icon: manifest.icon.as_deref().and_then(svg),
        enabled: record.enabled,
        granted,
        status,
        source: record.source.clone(),
        reviewed: false,
        update: None,
        permissions: permissions(manifest, names),
        problem: if installed.compatible {
            String::new()
        } else {
            "modules.incompatible".into()
        },
        tiles: entries(&manifest.tiles),
        shortcuts: entries(&manifest.shortcuts),
        widgets: entries(&manifest.widgets),
        digest: record.digest.clone(),
        used: record.used,
        auto_updated: record.auto_updated,
        failures: 0,
        quick: manifest
            .quick
            .iter()
            .map(|q| archr_ui::modules::Quick {
                label: tr(&q.label),
                ..q.clone()
            })
            .collect(),
        pages: manifest
            .pages
            .iter()
            .map(|page| archr_ui::modules::Page {
                id: page.id.clone(),
                title: tr(&page.title),
                detail: page.detail,
                hint: page.hint.as_deref().map(tr),
                aside: page
                    .aside
                    .iter()
                    .map(|(title, text)| (tr(title), tr(text)))
                    .collect(),
                aside_note: page.aside_note.as_deref().map(tr),
                rows: page
                    .rows
                    .iter()
                    .map(|row| archr_ui::modules::Row {
                        label: tr(&row.label),
                        subtitle: row.subtitle.as_deref().map(tr),
                        section: row.section.as_deref().map(tr),
                        kind: match &row.kind {
                            RowKind::Value {
                                key,
                                choices,
                                labels,
                                action,
                                alt,
                            } => RowKind::Value {
                                key: key.clone(),
                                choices: choices.clone(),
                                labels: labels
                                    .iter()
                                    .zip(choices)
                                    .map(|(l, c)| if l.is_empty() { c.clone() } else { tr(l) })
                                    .collect(),
                                action: action.as_ref().map(|(a, label)| (a.clone(), tr(label))),
                                alt: alt.as_ref().map(|(a, label)| (a.clone(), tr(label))),
                            },
                            RowKind::Action {
                                action,
                                confirm,
                                icon,
                            } => RowKind::Action {
                                action: action.clone(),
                                confirm: confirm.as_deref().map(tr),
                                icon: icon.as_deref().and_then(svg),
                            },
                            RowKind::List { id, open, alt } => RowKind::List {
                                id: id.clone(),
                                open: *open,
                                alt: alt.as_ref().map(|(a, label)| (a.clone(), tr(label))),
                            },
                            other => other.clone(),
                        },
                        // A text row's first value may be an `@key` too.
                        default: match row.kind {
                            RowKind::Text { .. } => tr(&row.default),
                            _ => row.default.clone(),
                        },
                    })
                    .collect(),
            })
            .collect(),
        settings: settings(dirs, manifest),
        // A system app's row is the host's (`View::system_apps`): on by
        // default even without this module, and never a module process.
        app: manifest
            .app
            .as_ref()
            .filter(|_| manifest.runtime != manifest::Runtime::System)
            .map(|app| archr_ui::apps::Row {
                key: archr_ui::apps::row(&manifest.id),
                name: Some(tr(&app.label))
                    .filter(|l| !l.is_empty())
                    .or_else(|| Some(installed.names(manifest.name.as_ref(), language)))
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| manifest.id.clone()),
                subtitle: tr(&app.subtitle),
                summary: String::new(),
                icon: app
                    .icon
                    .as_deref()
                    .or(manifest.icon.as_deref())
                    .and_then(svg),
                art: app.art.as_ref().map(|art| installed.dir.join(art)),
            }),
    }
}

/// A system app's carousel row (API 5): the installed module's label and
/// icon, else the launcher's own (`builtin`, already translated).
pub fn system_row(
    id: &str,
    installed: Option<&Installed>,
    language: &str,
    builtin: &str,
) -> archr_ui::apps::Row {
    let found = installed.and_then(|i| {
        let manifest = i.manifest.as_ref()?;
        (manifest.runtime == manifest::Runtime::System).then_some((i, manifest))
    });
    let (mut name, mut subtitle, mut icon) = (builtin.to_owned(), String::new(), None);
    if let Some((installed, manifest)) = found {
        let app = manifest.app.as_ref();
        if let Some(own) = app
            .map(|a| installed.tr(&a.label))
            .filter(|l| !l.is_empty())
            .or_else(|| Some(installed.names(manifest.name.as_ref(), language)))
            .filter(|n| !n.is_empty())
        {
            name = own;
        }
        subtitle = app.map(|a| installed.tr(&a.subtitle)).unwrap_or_default();
        icon = app
            .and_then(|a| a.icon.as_deref())
            .or(manifest.icon.as_deref())
            .and_then(|name| {
                let path = installed.dir.join("icons").join(format!("{name}.svg"));
                read_utf8(&path, 16 << 10, Symlinks::Reject).ok()
            })
            .map(Into::into);
    }
    archr_ui::apps::Row {
        key: archr_ui::apps::row(id),
        name,
        subtitle,
        summary: String::new(),
        icon: icon.or_else(|| Some(super::system_app::ICON.into())),
        art: None,
    }
}

/// The record a module gets on its first sight: a local folder starts off
/// and without consent; the screens ask before it runs.
pub fn record<'a>(state: &'a mut State, id: &str) -> &'a mut Record {
    state.modules.entry(id.to_owned()).or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_hash_follows_every_file_and_refuses_links() {
        let dir = tempfile::tempdir().unwrap();
        let module = dir.path().join("m");
        fs::create_dir_all(module.join("locales")).unwrap();
        fs::write(module.join("main.sh"), "a").unwrap();
        fs::write(module.join("locales/en.toml"), "b").unwrap();
        let first = tree(&module).unwrap();
        assert_eq!(
            tree(&module).unwrap(),
            first,
            "the same files, the same hash"
        );
        fs::write(module.join("locales/en.toml"), "c").unwrap();
        assert_ne!(tree(&module).unwrap(), first, "a changed file");
        fs::write(module.join("locales/en.toml"), "b").unwrap();
        fs::write(module.join("extra"), "").unwrap();
        assert_ne!(tree(&module).unwrap(), first, "an added file");
        fs::remove_file(module.join("extra")).unwrap();
        assert_eq!(tree(&module).unwrap(), first);
        std::os::unix::fs::symlink("/etc/passwd", module.join("link")).unwrap();
        assert_eq!(tree(&module), None, "a link");
        fs::remove_file(module.join("link")).unwrap();
        // Two files of 1 and 1 bytes: 2 fits, 1 does not.
        assert_eq!(tree_within(&module, 2).as_deref(), Some(first.as_str()));
        assert_eq!(tree_within(&module, 1), None, "past the limit");
        fs::write(module.join("big"), vec![0u8; 200 << 10]).unwrap();
        assert!(tree_within(&module, 100 << 10).is_none(), "a file past it");
        assert!(tree_within(&module, 300 << 10).is_some());
    }

    #[test]
    fn uids_stay_put_across_restarts_and_never_collide() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("modules.toml");
        let mut state = State::default();
        let alpha = state.uid("alpha").unwrap();
        let beta = state.uid("beta").unwrap();
        assert!(UIDS.contains(&alpha) && UIDS.contains(&beta) && alpha != beta);
        state.save(&path).unwrap();
        let mut loaded = State::load(&path);
        assert_eq!(
            (loaded.uid("alpha"), loaded.uid("beta")),
            (Some(alpha), Some(beta))
        );
        // Someone else already holds alpha's first choice: the next one.
        let mut taken = State::default();
        taken.uids.insert("other".into(), alpha);
        let moved = taken.uid("alpha").unwrap();
        assert_ne!(moved, alpha);
        assert_eq!(taken.uid("alpha"), Some(moved));
        // A duplicate or out-of-range record is given a fresh uid.
        let mut broken = State::default();
        broken.uids.insert("a".into(), 61000);
        broken.uids.insert("b".into(), 61000);
        broken.uids.insert("c".into(), 1000);
        let (a, b, c) = (broken.uid("a"), broken.uid("b"), broken.uid("c"));
        assert!(a != b && UIDS.contains(&c.unwrap()));
        // The range is finite.
        let mut full = State::default();
        for n in 0..UIDS.len() {
            assert!(full.uid(&format!("m{n}")).is_some());
        }
        assert_eq!(full.uid("one-more"), None);
        let mut seen: Vec<u32> = full.uids.values().copied().collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), UIDS.len());
    }

    #[test]
    fn secret_values_go_to_their_own_private_file() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = Dirs::new(dir.path());
        fs::create_dir_all(dirs.module("sec")).unwrap();
        fs::write(
            dirs.module("sec").join("module.toml"),
            "id = \"sec\"\nversion = \"1.0.0\"\napi_version = 1\nname = \"X\"\n\
             [run]\nruntime = \"sh\"\nentry = \"main.sh\"\nmode = \"oneshot\"\n\
             [[settings.pages]]\nid = \"p\"\n\
             [[settings.pages.rows]]\ntype = \"keyboard\"\nkey = \"pin\"\nsecret = true\n\
             [[settings.pages.rows]]\ntype = \"keyboard\"\nkey = \"name\"\n",
        )
        .unwrap();
        fs::write(dirs.module("sec").join("main.sh"), "").unwrap();
        fs::create_dir_all(dirs.module("sec").join("locales")).unwrap();
        fs::write(dirs.module("sec").join("locales/en.toml"), "").unwrap();
        let (manifest, _) = manifest::check(&dirs.module("sec")).unwrap();
        let values = BTreeMap::from([("pin".into(), "1234".into()), ("name".into(), "ana".into())]);
        save_settings(&dirs, &manifest, &values, None).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            fs::read_to_string(dirs.settings_file("sec")).unwrap(),
            r#"{"name":"ana"}"#
        );
        assert_eq!(mode(&dirs.settings_file("sec")), 0o644);
        assert_eq!(
            fs::read_to_string(dirs.secrets_file("sec")).unwrap(),
            r#"{"pin":"1234"}"#
        );
        assert_eq!(mode(&dirs.secrets_file("sec")), 0o600);
        assert_eq!(settings(&dirs, &manifest), values);
    }

    #[test]
    fn screenshots_are_amber_when_the_module_can_also_read_them() {
        let base = "id = \"x-y\"\nversion = \"1.0.0\"\napi_version = 2\n\
            [run]\nruntime = \"sh\"\nentry = \"main.sh\"\nmode = \"oneshot\"\n\
            [permissions]\nsystem = [\"screenshot\"]\n";
        let shot = |source: &str| {
            let (manifest, _) = manifest::parse(source).unwrap();
            permissions(&manifest, &BTreeMap::new())
                .into_iter()
                .find(|p| p.key == "modules.perm_screenshot")
                .unwrap()
                .sensitive
        };
        assert!(!shot(base));
        assert!(shot(&format!("{base}read = [\"screenshots\"]\n")));
    }

    #[test]
    fn amber_permissions_come_first() {
        let source = "id = \"x-y\"\nversion = \"1.0.0\"\napi_version = 2\n\
            [run]\nruntime = \"sh\"\nentry = \"main.sh\"\nmode = \"oneshot\"\n\
            [permissions]\nconfig_read = [\"system.language\"]\nlaunch = true\n\
            config_write = [\"system.cpugovernor\"]\n";
        let (manifest, _) = manifest::parse(source).unwrap();
        let keys: Vec<&str> = permissions(&manifest, &BTreeMap::new())
            .iter()
            .map(|p| p.key)
            .collect();
        assert_eq!(
            keys,
            [
                "modules.perm_config_write",
                "modules.perm_config_read",
                "modules.perm_launch"
            ]
        );
    }

    #[test]
    fn an_app_lists_its_screens_and_the_systems_it_installs_in() {
        let source = "id = \"loja\"\nversion = \"1.0.0\"\napi_version = 4\n\
            [run]\nruntime = \"sh\"\nentry = \"main.sh\"\nmode = \"daemon\"\n\
            [app]\nhome = \"catalog\"\n\
            [permissions]\nnet = true\ninstall = [\"gb\", \"ports\", \"zz\"]\n";
        let (manifest, _) = manifest::parse(source).unwrap();
        let names = BTreeMap::from([("gb".to_owned(), "Game Boy".to_owned())]);
        let names = {
            let mut all = system_names(None);
            all.extend(names);
            all
        };
        let lines = permissions(&manifest, &names);
        let keys: Vec<&str> = lines.iter().map(|p| p.key).collect();
        assert_eq!(
            keys,
            [
                "modules.perm_net",
                "modules.perm_install",
                "modules.perm_app"
            ],
            "no daemon line: it runs only while the app is open"
        );
        assert_eq!(lines[1].detail, "|systems=Game Boy, Ports (PortMaster), zz");
        assert!(lines[1].sensitive);
    }

    #[test]
    fn arguments_fill_the_template_once_and_stay_short() {
        let big = "{a}".repeat(100);
        let args = |name: &str| (name == "a").then(|| big.clone());
        let text = fill("{a}{a}{a} {b}", args);
        assert_eq!(text.chars().count(), 200, "capped");
        assert!(
            text.starts_with("{a}{a}"),
            "an argument is never filled again"
        );
        assert_eq!(fill("x {b} {", |_| None), "x {b} {");
        assert_eq!(fill("{n} games", |_| Some("4".into())), "4 games");
    }

    #[test]
    fn texts_come_from_the_module_catalog_with_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let module = dir.path().join("teste");
        fs::create_dir_all(module.join("locales")).unwrap();
        fs::write(
            module.join("locales/pt_BR.toml"),
            "\"st\" = \"{pct} % · {w} W\"\n",
        )
        .unwrap();
        fs::write(module.join("locales/en.toml"), "\"other\" = \"Other\"\n").unwrap();
        let installed = Installed::read(&module, "pt_BR");
        let value = serde_json::json!({"key": "@st", "args": {"pct": 87, "w": "1.9"}});
        assert_eq!(installed.message(&value).unwrap(), "87 % · 1.9 W");
        assert_eq!(installed.tr("@other"), "Other");
        assert_eq!(installed.tr("@missing"), "missing");
        assert_eq!(installed.tr("plain"), "plain");
        assert!(installed.manifest.is_none(), "no module.toml");
    }

    #[test]
    fn the_tuning_module_reaches_the_screens_translated() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/modules/ajuste-cpu");
        let installed = Installed::read(&dir, "pt_BR");
        assert!(installed.manifest.is_some(), "{}", installed.problem);
        let data = tempfile::tempdir().unwrap();
        let module = module(
            &Dirs::new(data.path()),
            &installed,
            None,
            ("pt_BR", &BTreeMap::new()),
        );
        let detail = &module.pages[1];
        assert!(detail.detail);
        assert_eq!(
            module.pages[0].hint.as_deref(),
            Some("Desce só com folga clara; um jogo que chegar ao limite sobe um degrau")
        );
        let note = detail
            .rows
            .iter()
            .find(|r| matches!(r.kind, RowKind::Text { .. }))
            .unwrap();
        assert!(
            note.default.contains("não conta quadros"),
            "{}",
            note.default
        );
        assert!(detail.rows.iter().any(|r| matches!(
            &r.kind,
            RowKind::Action { icon: Some(svg), .. } if svg.contains("<svg")
        )));
        assert!(matches!(
            &module.pages[0].rows[1].kind,
            RowKind::List { open: Some(1), alt: Some((_, label)), .. } if label == "Reaprender"
        ));
    }

    #[test]
    fn a_side_panel_and_the_buttons_of_a_value_row_come_translated() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("desempenho");
        std::fs::create_dir_all(dir.join("locales")).unwrap();
        std::fs::write(dir.join("locales/en.toml"), "").unwrap();
        std::fs::write(
            dir.join("module.toml"),
            "id = \"desempenho\"\nversion = \"1.0.0\"\napi_version = 3\n\
             [run]\nruntime = \"bash\"\nentry = \"main.sh\"\nmode = \"daemon\"\n\
             [[settings.pages]]\nid = \"main\"\n\
             aside = [{ title = \"@boot\", text = \"@boot_text\" }]\n\
             aside_note = \"@note\"\n\
             [[settings.pages.rows]]\ntype = \"value\"\nkey = \"cpu\"\nchoices = []\n\
             action = \"aplicar\"\naction_label = \"@apply\"\n\
             alt_action = \"todos\"\nalt_label = \"@all\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("locales/pt_BR.toml"),
            "boot = \"Ao reiniciar\"\nboot_text = \"Tudo vai para o overlay.\"\n\
             note = \"Margem pequena.\"\napply = \"Aplicar\"\nall = \"Todos\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("main.sh"), "").unwrap();
        let installed = Installed::read(&dir, "pt_BR");
        assert!(installed.manifest.is_some(), "{}", installed.problem);
        let data = tempfile::tempdir().unwrap();
        let module = module(
            &Dirs::new(data.path()),
            &installed,
            None,
            ("pt_BR", &BTreeMap::new()),
        );
        let page = &module.pages[0];
        assert_eq!(
            page.aside,
            [("Ao reiniciar".into(), "Tudo vai para o overlay.".into())]
        );
        assert_eq!(page.aside_note.as_deref(), Some("Margem pequena."));
        assert!(matches!(
            &page.rows[0].kind,
            RowKind::Value { action: Some((_, a)), alt: Some((_, x)), .. }
                if a == "Aplicar" && x == "Todos"
        ));
    }
}
