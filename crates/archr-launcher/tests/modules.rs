//! The module host against fake modules written in shell, run without a
//! sandbox by the `Direct` executor: protocol, time limits, repeated
//! failures, permissions and the stop before a game.
use archr_launcher::modules::{
    process::{self, Direct, Executor, Plan},
    registry::{Dirs, Record, State},
    Config, Event, Modules, Notice, Tune,
};
use archr_ui::modules::{Request, Status, Tone, View};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// The game a launch hands to the modules.
fn game(system: &str, key: &str, name: &str) -> serde_json::Value {
    serde_json::json!({"system": system, "game_key": key, "name": name})
}
/// A module folder: module.toml, an English catalog and main.sh.
fn module(base: &Path, id: &str, mode: &str, extra: &str, script: &str) {
    let dir = base.join("modules").join(id);
    fs::create_dir_all(dir.join("locales")).unwrap();
    fs::write(
        dir.join("module.toml"),
        format!(
            "id = \"{id}\"\nversion = \"1.0.0\"\napi_version = 1\nname = \"@name\"\n\
             [run]\nruntime = \"bash\"\nentry = \"main.sh\"\nmode = \"{mode}\"\n{extra}"
        ),
    )
    .unwrap();
    fs::write(
        dir.join("locales/en.toml"),
        "\"name\" = \"Test {id}\"\n\"hello\" = \"Hello {who}\"\n".replace("{id}", id),
    )
    .unwrap();
    fs::write(dir.join("main.sh"), script).unwrap();
}
/// Consent given and switched on, as after the permission page.
fn allow(base: &Path, ids: &[(&str, &[&str])]) {
    let mut state = State::default();
    for (id, granted) in ids {
        state.modules.insert(
            (*id).into(),
            Record {
                consent: true,
                enabled: true,
                granted: granted.iter().map(|g| (*g).into()).collect(),
                ..Record::default()
            },
        );
    }
    state.save(&base.join("modules.toml")).unwrap();
}
fn start(base: &Path) -> Modules {
    let direct = Arc::new(Direct::default());
    start_with(base, direct.clone(), Some(direct), None)
}
fn start_with(
    base: &Path,
    executor: Arc<dyn Executor>,
    direct: Option<Arc<Direct>>,
    userdb: Option<std::path::PathBuf>,
) -> Modules {
    Modules::start(Config {
        dirs: Dirs::new(base),
        run: base.join("run"),
        system_cfg: base.join("system.cfg"),
        lock: base.join("system.cfg.lock"),
        executor,
        direct,
        userdb,
        language: "en".into(),
        device: "test".into(),
        delay: Duration::ZERO,
        auto_delay: Duration::ZERO,
        firewall: None,
        bin: base.join("bin"),
        shop: None,
        cpufreq: base.join("cpufreq/policy0"),
        gpufreq: base.join("gpufreq"),
        perf: base.join("run/perf-last.json"),
        library: Some(archr_launcher::paths::Paths::new(Some(base.to_owned()))),
    })
}
/// The host's handle with what it published so far.
struct Probe {
    modules: Modules,
    view: Arc<View>,
    notices: Vec<Notice>,
    /// `Event::Launch`es: system and game key.
    launches: Vec<(String, String)>,
    configs: usize,
    /// `Event::Refresh`es.
    rates: Vec<String>,
}
impl Probe {
    fn new(base: &Path) -> Self {
        Self {
            modules: start(base),
            view: Arc::default(),
            notices: Vec::new(),
            launches: Vec::new(),
            configs: 0,
            rates: Vec::new(),
        }
    }
    /// Polls until `done` holds for the latest view.
    fn wait(&mut self, done: impl Fn(&View, &[Notice]) -> bool) -> Arc<View> {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            for event in self.modules.poll() {
                match event {
                    Event::View(view) => self.view = view,
                    Event::Notice(notice) => self.notices.push(notice),
                    Event::Store(_) => {}
                    Event::Config => self.configs += 1,
                    Event::Refresh(rate) => self.rates.push(rate),
                    Event::Launch {
                        system, game_key, ..
                    } => self.launches.push((system, game_key)),
                    Event::Screens(..)
                    | Event::AppClosed(_)
                    | Event::Installed(_)
                    | Event::Pictures(..) => {}
                }
            }
            if done(&self.view, &self.notices) {
                return self.view.clone();
            }
            assert!(
                Instant::now() < deadline,
                "timed out: {:?} {:?}",
                self.view,
                self.notices
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn request(&self, request: Request) {
        self.modules.request(request);
    }
    fn invoke(&self, module: &str, action: &str) {
        self.request(Request::Invoke {
            module: module.into(),
            action: action.into(),
            call: None,
        });
    }
}
fn value<'a>(view: &'a View, id: &str, target: &str) -> Option<&'a str> {
    view.value(id, target)
}

/// A bash daemon: answers initialize and shutdown, logs every line it gets
/// in its data folder and replies to actions with the protocol under test.
const DAEMON: &str = r#"#!/bin/bash
log="$HOME/seen.log"
echo $$ > "$HOME/pid"
send() { printf '%s\n' "$1"; }
while IFS= read -r line; do
    printf '%s\n' "$line" >> "$log"
    id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
    case "$line" in
    *'"method":"initialize"'*)
        send "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"ready\":true}}"
        send '{"jsonrpc":"2.0","method":"ui.update","params":{"target":"tile:t","value":{"key":"@hello","args":{"who":"R36S"}}}}' ;;
    *'"action":"ask"'*)
        send "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{}}"
        send '{"jsonrpc":"2.0","id":"c1","method":"config.get","params":{"key":"system.language"}}'
        send '{"jsonrpc":"2.0","id":"c2","method":"config.get","params":{"key":"system.timezone"}}'
        send '{"jsonrpc":"2.0","id":"s1","method":"settings.set","params":{"key":"watts","value":false}}'
        send '{"jsonrpc":"2.0","id":"s2","method":"settings.set","params":{"key":"other","value":"x"}}' ;;
    *'"id":"c1"'*) case "$line" in *'"result"'*)
        send '{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:lang","value":"granted"}}' ;; esac ;;
    *'"id":"c2"'*) case "$line" in *-32001*)
        send '{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:tz","value":"denied"}}' ;; esac ;;
    *'"id":"s2"'*) case "$line" in *-32001*)
        send '{"jsonrpc":"2.0","method":"ui.notify","params":{"text":"undeclared refused","level":"info"}}' ;; esac ;;
    *'"action":"garbage"'*) send 'not json at all' ;;
    *'"method":"shutdown"'*) send "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{}}"; exit 0 ;;
    esac
done
"#;
const PAGE: &str = "[permissions]\nconfig_read = [\"system.language\"]\n\
    [[hooks]]\nevent = \"game.started\"\n[[hooks]]\nevent = \"game.ended\"\n\
    [[hooks]]\nevent = \"focus.system\"\n\
    [[start.tiles]]\nid = \"t\"\nlabel = \"@name\"\naction = \"ask\"\n\
    [[settings.pages]]\nid = \"main\"\n\
    [[settings.pages.rows]]\ntype = \"toggle\"\nkey = \"watts\"\ndefault = true\n";

#[test]
fn a_daemon_speaks_the_protocol_and_only_gets_what_it_was_granted() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    module(base, "bateria", "daemon", PAGE, DAEMON);
    allow(base, &[("bateria", &["config_read:system.language"])]);
    fs::write(
        base.join("system.cfg"),
        "system.language=pt_BR\nsystem.timezone=UTC\n",
    )
    .unwrap();
    let mut probe = Probe::new(base);
    let view = probe.wait(|v, _| value(v, "bateria", "tile:t").is_some());
    assert_eq!(value(&view, "bateria", "tile:t"), Some("Hello R36S"));
    assert_eq!(view.tiles().len(), 1);
    let settings = base.join("module-settings/bateria.json");
    assert_eq!(fs::read_to_string(&settings).unwrap(), r#"{"watts":true}"#);
    probe.invoke("bateria", "ask");
    let view = probe.wait(|v, _| {
        value(v, "bateria", "row:lang").is_some() && value(v, "bateria", "row:tz").is_some()
    });
    assert_eq!(value(&view, "bateria", "row:lang"), Some("granted"));
    assert_eq!(
        value(&view, "bateria", "row:tz"),
        Some("denied"),
        "not in config_read"
    );
    probe.wait(|v, n| {
        v.modules[0].settings["watts"] == "0"
            && n.contains(&Notice::Text("undeclared refused".into()))
    });
    assert_eq!(fs::read_to_string(&settings).unwrap(), r#"{"watts":false}"#);
    // The launcher's own change reaches the module as an event.
    probe.request(Request::Set {
        module: "bateria".into(),
        key: "watts".into(),
        value: "1".into(),
    });
    probe.modules.focus("snes", None);
    probe.modules.focus("nes", None);
    let seen = until(&base.join("module-data/bateria/seen.log"), "focus.system");
    assert!(seen.contains(r#""name":"settings.changed""#) && seen.contains(r#""value":true"#));
    assert_eq!(
        seen.matches("focus.system").count(),
        1,
        "the cursor rested once: {seen}"
    );
    assert!(seen.contains(r#""system":"nes""#));
}

/// Runs modules plainly and records the sandbox each one would get.
#[derive(Default)]
struct Sandboxes(Mutex<Vec<(String, Vec<String>)>>);
impl Executor for Sandboxes {
    fn command(&self, plan: &Plan) -> Command {
        let args = process::sandbox(plan, true);
        self.0.lock().unwrap().push((plan.id.clone(), args));
        Direct::default().command(plan)
    }
    fn kill(&self, _: Option<&str>) {}
}
impl Sandboxes {
    fn args(&self, id: &str) -> String {
        let runs = self.0.lock().unwrap();
        runs.iter()
            .rev()
            .find(|(m, _)| m == id)
            .unwrap()
            .1
            .join(" ")
    }
    fn user(&self, id: &str) -> u32 {
        let args = self.args(id);
        let user = args.split(" -p ").find_map(|a| a.strip_prefix("User="));
        user.unwrap().parse().unwrap()
    }
}
/// Whether `uid` (with gid = uid, no other groups) may list or read `path`.
fn readable(path: &Path, uid: u32) -> bool {
    let meta = fs::metadata(path).unwrap();
    let mode = meta.permissions().mode();
    uid == 0
        || if meta.uid() == uid {
            mode & 0o400 != 0
        } else if meta.gid() == uid {
            mode & 0o040 != 0
        } else {
            mode & 0o004 != 0
        }
}

#[test]
fn each_module_runs_as_its_own_user_and_keeps_its_secrets_apart() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let page = "[[start.tiles]]\nid = \"t\"\nlabel = \"@name\"\naction = \"ask\"\n\
        [[settings.pages]]\nid = \"main\"\n\
        [[settings.pages.rows]]\ntype = \"keyboard\"\nkey = \"token\"\nsecret = true\n\
        [[settings.pages.rows]]\ntype = \"toggle\"\nkey = \"watts\"\ndefault = true\n";
    for id in ["alpha", "beta"] {
        module(base, id, "daemon", page, DAEMON);
    }
    allow(base, &[("alpha", &[]), ("beta", &[])]);
    // As root (a CI container) the files are really handed to each uid.
    // SAFETY: geteuid has no preconditions.
    let root_user = unsafe { libc::geteuid() } == 0;
    let both = |v: &View, _: &[Notice]| {
        ["alpha", "beta"]
            .iter()
            .all(|id| value(v, id, "tile:t").is_some())
    };
    let sandboxes = Arc::new(Sandboxes::default());
    let userdb = root_user.then(|| base.join("userdb"));
    let mut probe = Probe {
        modules: start_with(base, sandboxes.clone(), None, userdb.clone()),
        view: Arc::default(),
        notices: Vec::new(),
        launches: Vec::new(),
        configs: 0,
        rates: Vec::new(),
    };
    probe.wait(both);
    let (alpha, beta) = (sandboxes.user("alpha"), sandboxes.user("beta"));
    assert_ne!(alpha, beta);
    for (id, uid) in [("alpha", alpha), ("beta", beta)] {
        let args = sandboxes.args(id);
        assert!(args.contains(&format!("-p Group={uid}")), "{args}");
        assert!(args.contains("-p PrivateUsers=yes"), "{args}");
        let data = base.join("module-data").join(id);
        assert_eq!(
            fs::metadata(&data).unwrap().permissions().mode() & 0o777,
            0o700
        );
        if root_user {
            assert_eq!(fs::metadata(&data).unwrap().uid(), uid);
        }
    }
    // Neither module's uid can read the other's folder.
    assert!(!readable(&base.join("module-data/alpha"), beta));
    assert!(!readable(&base.join("module-data/beta"), alpha));

    probe.request(Request::Set {
        module: "alpha".into(),
        key: "token".into(),
        value: "s3cr3t-value".into(),
    });
    probe.wait(|v, _| v.modules[0].settings["token"] == "s3cr3t-value");
    let secrets = base.join("module-settings/alpha.secret.json");
    assert_eq!(
        fs::read_to_string(&secrets).unwrap(),
        r#"{"token":"s3cr3t-value"}"#
    );
    assert_eq!(
        fs::metadata(&secrets).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!readable(&secrets, beta));
    if root_user {
        assert_eq!(fs::metadata(&secrets).unwrap().uid(), alpha);
        assert!(userdb.unwrap().join(format!("{alpha}.user")).is_file());
    }
    let settings = fs::read_to_string(base.join("module-settings/alpha.json")).unwrap();
    assert_eq!(
        settings, r#"{"watts":true}"#,
        "no secret among the settings"
    );
    // The value reaches the module on its stdin, never in an argument.
    until(&base.join("module-data/alpha/seen.log"), "s3cr3t-value");
    assert!(sandboxes
        .0
        .lock()
        .unwrap()
        .iter()
        .all(|(_, args)| !args.join(" ").contains("s3cr3t")));
    assert!(sandboxes
        .args("alpha")
        .contains(&format!("BindReadOnlyPaths=-{}", secrets.display())));

    // A restart keeps every uid.
    drop(probe);
    let again = Arc::new(Sandboxes::default());
    let mut probe = Probe {
        modules: start_with(base, again.clone(), None, None),
        view: Arc::default(),
        notices: Vec::new(),
        launches: Vec::new(),
        configs: 0,
        rates: Vec::new(),
    };
    let view = probe.wait(both);
    assert_eq!((again.user("alpha"), again.user("beta")), (alpha, beta));
    assert_eq!(view.modules[0].settings["token"], "s3cr3t-value");
}

/// The file's text once it holds `wanted`.
fn until(path: &Path, wanted: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let text = fs::read_to_string(path).unwrap_or_default();
        if text.contains(wanted) {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "{wanted} never reached {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_stop_before_a_game_ends_every_module_and_the_return_reports_the_game() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    module(base, "bateria", "daemon", PAGE, DAEMON);
    // A daemon that ignores shutdown must still be gone.
    module(
        base,
        "teimoso",
        "daemon",
        "",
        "#!/bin/bash\necho $$ > \"$HOME/pid\"\ntrap '' TERM\nread -r line\nid=$(printf '%s' \"$line\" | sed -n 's/.*\"id\":\\([0-9]*\\).*/\\1/p')\n\
         printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"ready\":true}}\\n' \"$id\"\nwhile :; do sleep 1; done\n",
    );
    allow(
        base,
        &[
            ("bateria", &["config_read:system.language"]),
            ("teimoso", &[]),
        ],
    );
    let mut probe = Probe::new(base);
    let pid = |id: &str| -> i32 {
        until(&base.join("module-data").join(id).join("pid"), "\n")
            .trim()
            .parse()
            .unwrap()
    };
    let pids = [pid("bateria"), pid("teimoso")];
    probe.wait(|v, _| value(v, "bateria", "tile:t").is_some());
    let began = Instant::now();
    probe
        .modules
        .hand_off(game("snes", "snes/Chrono.sfc", "Chrono Trigger"));
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "{:?}",
        began.elapsed()
    );
    std::thread::sleep(Duration::from_millis(100));
    for pid in pids {
        // SAFETY: probing with signal 0.
        let alive = unsafe { libc::kill(pid, 0) } == 0;
        assert!(!alive, "process {pid} survived the hand-off");
    }
    let seen = fs::read_to_string(base.join("module-data/bateria/seen.log")).unwrap();
    assert!(seen.contains(r#""name":"game.started""#) && seen.contains("Chrono Trigger"));
    assert!(seen.contains(r#""method":"shutdown""#));
    assert!(base.join("run/last-launch.json").is_file());
    drop(probe);
    // The launcher comes back: the game's end is the first news.
    fs::remove_file(base.join("module-data/bateria/seen.log")).unwrap();
    let probe = Probe::new(base);
    let seen = until(&base.join("module-data/bateria/seen.log"), "game.ended");
    assert!(seen.contains("snes/Chrono.sfc"));
    assert!(!base.join("run/last-launch.json").exists());
    drop(probe);
    // The second launcher started teimoso again, and it ignores TERM:
    // without this it outlives the test (and holds whatever the test
    // runner held, a build lock included).
    let script = base.join("modules/teimoso/main.sh");
    let script = script.to_string_lossy();
    for _ in 0..20 {
        let mut left = false;
        for entry in fs::read_dir("/proc").unwrap().flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            let cmdline = fs::read(entry.path().join("cmdline")).unwrap_or_default();
            if String::from_utf8_lossy(&cmdline).contains(script.as_ref()) {
                left = true;
                // SAFETY: a process running this test's own module script.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        }
        if !left {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_oneshot_that_hangs_three_times_is_switched_off_with_a_notice() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    module(
        base,
        "lento",
        "oneshot",
        "[[start.tiles]]\nid = \"t\"\naction = \"go\"\n",
        "#!/bin/bash\nread -r line\nsleep 30\n",
    );
    allow(base, &[("lento", &[])]);
    let mut probe = Probe::new(base);
    probe.wait(|v, _| v.modules.len() == 1);
    for _ in 0..3 {
        probe.invoke("lento", "go");
    }
    let view = probe.wait(|v, _| v.modules[0].status == Status::Failed);
    assert!(view.tiles().is_empty(), "its tile is gone");
    probe.wait(|v, n| v.busy.is_empty() && n.contains(&Notice::Disabled("Test lento".into())));
    assert!(fs::read_to_string(base.join("modules.toml"))
        .unwrap()
        .contains("failed = true"));
    // Switching it on again forgives it.
    probe.request(Request::Enable {
        module: "lento".into(),
        on: true,
        grant: false,
    });
    probe.wait(|v, _| v.modules[0].status == Status::Ready);
}

#[test]
fn a_daemon_that_breaks_the_protocol_is_switched_off() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    module(base, "bateria", "daemon", PAGE, DAEMON);
    allow(base, &[("bateria", &["config_read:system.language"])]);
    let mut probe = Probe::new(base);
    probe.wait(|v, _| value(v, "bateria", "tile:t").is_some());
    for _ in 0..3 {
        probe.invoke("bateria", "garbage");
    }
    probe.wait(|v, n| {
        v.modules[0].status == Status::Failed
            && n.contains(&Notice::Disabled("Test bateria".into()))
    });
}

#[test]
fn modules_without_consent_or_with_new_permissions_never_run() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    module(base, "bateria", "daemon", PAGE, DAEMON);
    module(base, "copiado", "daemon", PAGE, DAEMON);
    // Accepted before it asked to read the language.
    allow(base, &[("bateria", &[])]);
    let mut probe = Probe::new(base);
    let view = probe.wait(|v, _| v.modules.len() == 2);
    assert!(view.modules.iter().all(|m| !m.active()));
    std::thread::sleep(Duration::from_millis(500));
    assert!(!base.join("module-data/bateria/pid").exists());
    assert!(!base.join("module-data/copiado/pid").exists());
    // The permission page's "allow" records the grant and starts it.
    probe.request(Request::Enable {
        module: "copiado".into(),
        on: true,
        grant: true,
    });
    probe.wait(|v, _| value(v, "copiado", "tile:t").is_some());
    let state = State::load(&base.join("modules.toml"));
    assert_eq!(
        state.modules["copiado"].granted,
        ["config_read:system.language"]
    );
}

#[test]
fn at_most_three_daemons_run() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let ids = ["uno", "dois", "tres", "quatro"];
    for id in ids {
        module(base, id, "daemon", PAGE, DAEMON);
    }
    let granted: &[&str] = &["config_read:system.language"];
    allow(
        base,
        &[("uno", granted), ("dois", granted), ("tres", granted)],
    );
    let mut probe = Probe::new(base);
    probe.wait(|v, _| ids[..3].iter().all(|id| value(v, id, "tile:t").is_some()));
    probe.request(Request::Enable {
        module: "quatro".into(),
        on: true,
        grant: true,
    });
    probe.wait(|_, n| n.contains(&Notice::TooMany("Test quatro".into())));
    assert!(!base.join("module-data/quatro/pid").exists());
}

#[test]
fn an_update_that_keeps_failing_gives_way_to_the_previous_version() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let tile = "[[start.tiles]]\nid = \"t\"\naction = \"go\"\n";
    module(
        base,
        "lento",
        "oneshot",
        tile,
        "#!/bin/bash\nread -r line\nexit 0\n",
    );
    let modules = base.join("modules");
    fs::rename(modules.join("lento"), modules.join(".previous-lento")).unwrap();
    module(
        base,
        "lento",
        "oneshot",
        tile,
        "#!/bin/bash\nread -r line\nexit 3\n",
    );
    let toml = modules.join("lento/module.toml");
    fs::write(
        &toml,
        fs::read_to_string(&toml).unwrap().replace("1.0.0", "1.1.0"),
    )
    .unwrap();
    allow(base, &[("lento", &[])]);
    let path = base.join("modules.toml");
    let mut state = State::load(&path);
    let record = state.modules.get_mut("lento").unwrap();
    record.digest = "sha256:new".into();
    record.previous_digest = "sha256:old".into();
    record.content = "sha256:new-files".into();
    record.previous_content = "sha256:old-files".into();
    state.save(&path).unwrap();
    let mut probe = Probe::new(base);
    probe.wait(|v, _| v.modules.first().is_some_and(|m| m.version == "1.1.0"));
    for _ in 0..3 {
        probe.invoke("lento", "go");
    }
    probe.wait(|v, n| {
        v.modules[0].version == "1.0.0" && n.contains(&Notice::RolledBack("Test lento".into()))
    });
    assert!(!modules.join(".previous-lento").exists());
    // The old package's digest is back; the failed one is never taken again.
    let record = State::load(&path).modules["lento"].clone();
    assert_eq!(
        (record.digest.as_str(), record.bad_digest.as_str()),
        ("sha256:old", "sha256:new")
    );
    // Its content hash comes back with it: the badge is derived from both.
    assert_eq!(
        (record.content.as_str(), record.previous_content.as_str()),
        ("sha256:old-files", "")
    );
    assert_eq!(
        probe.view.modules[0].status,
        Status::Ready,
        "the old one runs on"
    );
    probe.invoke("lento", "go");
    probe.wait(|v, _| v.busy.is_empty());
}

/// The two examples of docs/modulos.md pass the checks and run (they need
/// jq, as on the device).
#[test]
fn the_documented_examples_check_and_run() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/modules");
    for id in ["bateria-detalhada", "perfil-cpu"] {
        let warnings = archr_launcher::modules::check_module(&examples.join(id)).unwrap();
        assert!(warnings.is_empty(), "{id}: {warnings:?}");
    }
    if std::process::Command::new("jq")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("jq missing: the examples were only checked");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    for id in ["bateria-detalhada", "perfil-cpu"] {
        let to = base.join("modules").join(id);
        for entry in walk(&examples.join(id)) {
            let target = to.join(entry.strip_prefix(examples.join(id)).unwrap());
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(&entry, target).unwrap();
        }
    }
    allow(base, &[("bateria-detalhada", &[]), ("perfil-cpu", &[])]);
    let mut probe = Probe::new(base);
    // A PC has no battery: the daemon hides its tile.
    probe.wait(|v, _| {
        v.hidden
            .contains(&("bateria-detalhada".into(), "tile:bateria".into()))
    });
    probe.request(Request::Invoke {
        module: "perfil-cpu".into(),
        action: "sugerir".into(),
        call: Some(archr_ui::modules::Call {
            system: "n64".into(),
            ..Default::default()
        }),
    });
    probe.wait(|_, n| n.contains(&Notice::Text("n64: maximum performance suggested".into())));
    probe.request(Request::Set {
        module: "perfil-cpu".into(),
        key: "pesados".into(),
        value: "schedutil".into(),
    });
    probe.wait(|v, _| v.modules[1].settings["pesados"] == "schedutil");
    std::thread::sleep(Duration::from_secs(10));
    probe.request(Request::Invoke {
        module: "perfil-cpu".into(),
        action: "sugerir".into(),
        call: Some(archr_ui::modules::Call {
            system: "psp".into(),
            ..Default::default()
        }),
    });
    probe.wait(|_, n| n.contains(&Notice::Text("psp: balanced profile suggested".into())));
}
fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        if entry.file_type().unwrap().is_dir() {
            files.extend(walk(&entry.path()));
        } else {
            files.push(entry.path());
        }
    }
    files
}

/// An API 2 daemon driven by files in its folder: `<action>.jsonl` holds
/// the lines it sends after answering that action; `before.json` is its
/// `launch.before` result and `delay` how long it thinks first.
const SCRIPTED: &str = r#"#!/bin/bash
send() { printf '%s\n' "$1"; }
while IFS= read -r line; do
    printf '%s\n' "$line" >> "$HOME/seen.log"
    id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
    case "$line" in
    *'"method":"initialize"'*)
        send "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"ready\":true}}" ;;
    *'"method":"launch.before"'*)
        sleep "$(cat "$ARCHR_MODULE_DIR/delay" 2>/dev/null || echo 0)"
        send "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":$(cat "$ARCHR_MODULE_DIR/before.json")}" ;;
    *'"method":"action.invoke"'*)
        action=$(printf '%s' "$line" | sed -n 's/.*"action":"\([a-z]*\)".*/\1/p')
        send "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{}}"
        while IFS= read -r out; do send "$out"; done < "$ARCHR_MODULE_DIR/$action.jsonl" ;;
    *'"method":"shutdown"'*)
        send "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{}}"; exit 0 ;;
    esac
done
"#;
/// An API 2 module running `SCRIPTED` with these permissions, all granted.
fn api_2(base: &Path, id: &str, permissions: &str, granted: &[&str]) -> std::path::PathBuf {
    module(
        base,
        id,
        "daemon",
        &format!("[permissions]\n{permissions}\n"),
        SCRIPTED,
    );
    let dir = base.join("modules").join(id);
    let toml = fs::read_to_string(dir.join("module.toml")).unwrap();
    fs::write(
        dir.join("module.toml"),
        toml.replace("api_version = 1", "api_version = 2"),
    )
    .unwrap();
    let mut state = State::load(&base.join("modules.toml"));
    state.modules.insert(
        id.into(),
        Record {
            consent: true,
            enabled: true,
            granted: granted.iter().map(|g| (*g).into()).collect(),
            ..Record::default()
        },
    );
    state.save(&base.join("modules.toml")).unwrap();
    dir
}
fn rpc(id: &str, method: &str, params: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":\"{id}\",\"method\":\"{method}\",\"params\":{params}}}\n")
}
/// The daemons got `initialize`, and the host had time to read "ready".
fn ready(base: &Path, ids: &[&str]) {
    for id in ids {
        until(
            &base.join(format!("module-data/{id}/seen.log")),
            "initialize",
        );
    }
    std::thread::sleep(Duration::from_millis(300));
}
/// The answer the module got to its request `id`.
fn answer(log: &str, id: &str) -> String {
    let tag = format!("\"id\":\"{id}\"");
    log.lines()
        .find(|l| l.contains(&tag))
        .unwrap_or("")
        .to_owned()
}

#[test]
fn config_set_writes_only_allowed_keys_and_values_at_a_bounded_rate() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let dir = api_2(
        base,
        "perfil",
        "config_write = [\"system.cpugovernor\"]",
        &["config_write:system.cpugovernor"],
    );
    fs::write(base.join("system.cfg"), "system.cpugovernor=ondemand\n").unwrap();
    let lines = [
        rpc(
            "w1",
            "config.set",
            r#"{"key":"system.cpugovernor","value":"performance"}"#,
        ),
        rpc(
            "w2",
            "config.set",
            r#"{"key":"system.cpugovernor","value":"powersave"}"#,
        ),
        rpc(
            "w3",
            "config.set",
            r#"{"key":"system.timezone","value":"UTC"}"#,
        ),
        rpc("w4", "config.get", r#"{"key":"system.cpugovernor"}"#),
    ];
    fs::write(dir.join("go.jsonl"), lines.concat()).unwrap();
    let bad = rpc(
        "w5",
        "config.set",
        r#"{"key":"system.cpugovernor","value":"$(reboot)"}"#,
    );
    fs::write(dir.join("bad.jsonl"), bad).unwrap();
    let mut probe = Probe::new(base);
    probe.wait(|v, _| !v.modules.is_empty());
    let log = base.join("module-data/perfil/seen.log");
    ready(base, &["perfil"]);
    probe.invoke("perfil", "go");
    let seen = until(&log, "\"id\":\"w4\"");
    assert!(answer(&seen, "w1").contains("\"result\""), "{seen}");
    assert!(
        answer(&seen, "w2").contains("-32003"),
        "one a second: {seen}"
    );
    assert!(
        answer(&seen, "w3").contains("-32001"),
        "not granted: {seen}"
    );
    assert!(
        answer(&seen, "w4").contains("-32001"),
        "writing is not reading: {seen}"
    );
    let cfg = fs::read_to_string(base.join("system.cfg")).unwrap();
    assert!(cfg.contains("system.cpugovernor=performance"), "{cfg}");
    probe.wait(|_, _| true);
    std::thread::sleep(Duration::from_millis(1100));
    probe.invoke("perfil", "bad");
    let seen = until(&log, "\"id\":\"w5\"");
    assert!(answer(&seen, "w5").contains("-32602"), "{seen}");
    let cfg = fs::read_to_string(base.join("system.cfg")).unwrap();
    assert!(cfg.contains("system.cpugovernor=performance"), "{cfg}");
    // The same value again: nothing written, nothing counted.
    std::thread::sleep(Duration::from_millis(1100));
    let same = rpc(
        "w6",
        "config.set",
        r#"{"key":"system.cpugovernor","value":"performance"}"#,
    );
    fs::write(dir.join("same.jsonl"), same).unwrap();
    // A save publishes a new file: the inode tells a rewrite.
    let inode = || fs::metadata(base.join("system.cfg")).unwrap().ino();
    let before = inode();
    probe.invoke("perfil", "same");
    let seen = until(&log, "\"id\":\"w6\"");
    assert!(answer(&seen, "w6").contains("\"result\""), "{seen}");
    assert_eq!(inode(), before, "not rewritten");
    // Unchanged values too wait their second: system.cfg is not read for them.
    std::thread::sleep(Duration::from_millis(1100));
    let twice = ["w7", "w8"]
        .map(|id| {
            rpc(
                id,
                "config.set",
                r#"{"key":"system.cpugovernor","value":"performance"}"#,
            )
        })
        .concat();
    fs::write(dir.join("twice.jsonl"), twice).unwrap();
    probe.invoke("perfil", "twice");
    let seen = until(&log, "\"id\":\"w8\"");
    assert!(answer(&seen, "w7").contains("\"result\""), "{seen}");
    assert!(answer(&seen, "w8").contains("-32003"), "{seen}");
    probe.wait(|_, _| true);
    assert_eq!(probe.configs, 1, "the launcher re-reads system.cfg once");
}

#[test]
fn config_set_allows_ten_writes_an_hour() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let dir = api_2(
        base,
        "perfil",
        "config_write = [\"global.netplay.nickname\"]",
        &["config_write:global.netplay.nickname"],
    );
    fs::write(base.join("system.cfg"), "").unwrap();
    let mut probe = Probe::new(base);
    let log = base.join("module-data/perfil/seen.log");
    ready(base, &["perfil"]);
    for n in 1..=11 {
        let line = rpc(
            &format!("n{n}"),
            "config.set",
            &format!(r#"{{"key":"global.netplay.nickname","value":"Ana {n}"}}"#),
        );
        fs::write(dir.join("go.jsonl"), line).unwrap();
        probe.invoke("perfil", "go");
        until(&log, &format!("\"id\":\"n{n}\""));
        std::thread::sleep(Duration::from_millis(1050));
    }
    let seen = fs::read_to_string(&log).unwrap();
    for n in 1..=10 {
        assert!(
            answer(&seen, &format!("n{n}")).contains("\"result\""),
            "n{n}: {seen}"
        );
    }
    assert!(answer(&seen, "n11").contains("-32003"), "{seen}");
    let cfg = fs::read_to_string(base.join("system.cfg")).unwrap();
    assert!(cfg.contains("Ana 10") && !cfg.contains("Ana 11"), "{cfg}");
    probe.wait(|_, _| true);
}

#[test]
fn launch_before_picks_the_governor_only_with_cpu_profile_and_in_time() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let both = ["hooks:launch", "system:cpu-profile"];
    let fast = api_2(
        base,
        "a-fast",
        "hooks = [\"launch\"]\nsystem = [\"cpu-profile\"]",
        &both,
    );
    let modify = r#"{"decision":"modify","changes":{"governor":"performance"}}"#;
    fs::write(fast.join("before.json"), modify).unwrap();
    // Asks without the system capability: heard, not obeyed.
    let plain = api_2(base, "b-plain", "hooks = [\"launch\"]", &["hooks:launch"]);
    fs::write(
        plain.join("before.json"),
        modify.replace("performance", "powersave"),
    )
    .unwrap();
    let mut probe = Probe::new(base);
    for id in ["a-fast", "b-plain"] {
        until(
            &base.join(format!("module-data/{id}/seen.log")),
            "initialize",
        );
    }
    probe.wait(|_, _| true);
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    let tune = probe
        .modules
        .hand_off(game("n64", "n64/mario.z64", "Mario"));
    assert_eq!(tune.governor.as_deref(), Some("performance"));
    assert!(!tune.measure, "nobody learns from the run");
    assert!(started.elapsed() < Duration::from_secs(2));
    let seen = fs::read_to_string(base.join("module-data/b-plain/seen.log")).unwrap();
    assert!(seen.contains("\"method\":\"launch.before\""), "{seen}");
    assert!(seen.contains("\"game_key\":\"n64/mario.z64\""), "{seen}");
    // Back from the game: a module that thinks too long is not waited for.
    fs::write(fast.join("delay"), "1").unwrap();
    for id in ["a-fast", "b-plain"] {
        let _ = fs::remove_file(base.join(format!("module-data/{id}/seen.log")));
    }
    probe.modules.resume();
    for id in ["a-fast", "b-plain"] {
        until(
            &base.join(format!("module-data/{id}/seen.log")),
            "initialize",
        );
    }
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    assert_eq!(
        probe
            .modules
            .hand_off(game("n64", "n64/mario.z64", "Mario")),
        Tune::default()
    );
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
    // Netplay and streams have no game of their own: nobody is asked.
    probe.modules.resume();
    assert_eq!(probe.modules.hand_off(game("", "", "")), Tune::default());
}

#[test]
fn cpu_tune_chooses_a_ceiling_of_this_cpu_and_learns_from_the_measurement() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let cpufreq = base.join("cpufreq/policy0");
    fs::create_dir_all(&cpufreq).unwrap();
    fs::write(
        cpufreq.join("scaling_available_frequencies"),
        "408000 816000 1008000 1416000 \n",
    )
    .unwrap();
    fs::write(cpufreq.join("scaling_boost_frequencies"), "1512000 \n").unwrap();
    fs::write(base.join("cpufreq/boost"), "0\n").unwrap();
    let ended = "\n[[hooks]]\nevent = \"game.ended\"";
    let api_3 = |id: &str, permissions: &str, granted: &[&str], ceiling: u32| {
        let dir = api_2(base, id, &format!("{permissions}{ended}"), granted);
        let toml = fs::read_to_string(dir.join("module.toml")).unwrap();
        fs::write(
            dir.join("module.toml"),
            toml.replace("api_version = 2", "api_version = 3"),
        )
        .unwrap();
        let changes = format!(r#"{{"governor":"powersave","cpu_max_khz":{ceiling}}}"#);
        fs::write(
            dir.join("before.json"),
            format!(r#"{{"decision":"modify","changes":{changes}}}"#),
        )
        .unwrap();
    };
    let tune = "hooks = [\"launch\"]\nsystem = [\"cpu-tune\"]";
    let granted = ["hooks:launch", "system:cpu-tune"];
    // A boost frequency with boost off is not one of this CPU's now.
    api_3("a-boost", tune, &granted, 1_512_000);
    api_3("c-tune", tune, &granted, 816_000);
    // Without cpu-tune: heard, not obeyed.
    api_3(
        "d-plain",
        "hooks = [\"launch\"]",
        &["hooks:launch"],
        408_000,
    );
    let ids = ["a-boost", "c-tune", "d-plain"];
    let mut probe = Probe::new(base);
    ready(base, &ids);
    probe.wait(|_, _| true);
    let seen = |id: &str| fs::read_to_string(base.join(format!("module-data/{id}/seen.log")));
    let init = seen("c-tune").unwrap();
    assert!(
        init.contains(r#""cpu":{"max_khz":1416000,"opps":[408000,816000,1008000,1416000]}"#),
        "{init}"
    );
    assert!(!seen("d-plain").unwrap().contains("opps"));
    let tune = probe
        .modules
        .hand_off(game("snes", "snes/smw.sfc", "Super Mario World"));
    assert_eq!(
        tune,
        Tune {
            governor: None,
            cpu_max_khz: Some(816_000),
            measure: true,
        },
        "the governor needs cpu-profile"
    );
    // runemu.sh measured the game; the launcher starts again after it.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(
        base.join("run/perf-last.json"),
        format!(
            r#"{{"started":{now},"cpu_max_khz":816000,"seconds":150,"busy_p95":71,"limit_seconds":0,"idle_seconds":3,"current_ma":420,"fastforward_seconds":12}}"#
        ),
    )
    .unwrap();
    drop(probe);
    for id in ids {
        let _ = fs::remove_file(base.join(format!("module-data/{id}/seen.log")));
    }
    // One-shots hear game.ended too, filtered the same way.
    let oneshot =
        "#!/bin/bash\nIFS= read -r line; printf '%s\\n' \"$line\" >> \"$HOME/seen.log\"\n";
    for (id, permissions, granted) in [
        (
            "e-once",
            "hooks = [\"launch\"]\nsystem = [\"cpu-tune\"]",
            &granted[..],
        ),
        ("f-once", "hooks = [\"launch\"]", &["hooks:launch"][..]),
    ] {
        module(
            base,
            id,
            "oneshot",
            &format!("[permissions]\n{permissions}{ended}\n"),
            oneshot,
        );
        let toml = base.join(format!("modules/{id}/module.toml"));
        let text = fs::read_to_string(&toml)
            .unwrap()
            .replace("api_version = 1", "api_version = 3");
        fs::write(&toml, text).unwrap();
        let mut state = State::load(&base.join("modules.toml"));
        state.modules.insert(
            id.into(),
            Record {
                consent: true,
                enabled: true,
                granted: granted.iter().map(|g| (*g).into()).collect(),
                ..Record::default()
            },
        );
        state.save(&base.join("modules.toml")).unwrap();
    }
    let _probe = Probe::new(base);
    let log = until(&base.join("module-data/c-tune/seen.log"), "game.ended");
    assert!(
        log.contains(r#""perf":{"busy_p95":71,"cpu_max_khz":816000,"current_ma":420,"fastforward_seconds":12,"idle_seconds":3,"limit_seconds":0,"seconds":150}"#),
        "{log}"
    );
    let log = until(&base.join("module-data/d-plain/seen.log"), "game.ended");
    assert!(!log.contains("perf"), "only for cpu-tune: {log}");
    let log = until(&base.join("module-data/e-once/seen.log"), "game.ended");
    assert!(log.contains(r#""perf":{"#), "{log}");
    let log = until(&base.join("module-data/f-once/seen.log"), "game.ended");
    assert!(!log.contains("perf"), "only for cpu-tune: {log}");
    assert!(!base.join("run/perf-last.json").exists(), "read once");
}

#[test]
fn game_launch_needs_the_permission_and_a_fresh_user_action() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let open = rpc(
        "l1",
        "game.launch",
        r#"{"system":"snes","game_key":"snes/zelda.sfc"}"#,
    );
    let twice = [open.clone(), open.replace("l1", "l2")].concat();
    let allowed = api_2(base, "abre", "launch = true", &["launch"]);
    fs::write(allowed.join("go.jsonl"), &twice).unwrap();
    let denied = api_2(base, "nega", "", &[]);
    fs::write(denied.join("go.jsonl"), &open).unwrap();
    let mut probe = Probe::new(base);
    ready(base, &["abre", "nega"]);
    probe.invoke("abre", "go");
    probe.invoke("nega", "go");
    let seen = until(&base.join("module-data/abre/seen.log"), "\"id\":\"l2\"");
    assert!(answer(&seen, "l1").contains("\"result\""), "{seen}");
    assert!(
        answer(&seen, "l2").contains("-32001"),
        "one launch per action: {seen}"
    );
    let seen = until(&base.join("module-data/nega/seen.log"), "\"id\":\"l1\"");
    assert!(answer(&seen, "l1").contains("-32001"), "{seen}");
    probe.wait(|_, _| true);
    assert_eq!(
        probe.launches,
        [("snes".to_owned(), "snes/zelda.sfc".to_owned())]
    );
}

#[test]
fn late_launch_answers_are_allowed_and_count_only_as_a_habit() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let both = ["hooks:launch", "system:cpu-profile"];
    let dir = api_2(
        base,
        "lento",
        "hooks = [\"launch\"]\nsystem = [\"cpu-profile\"]",
        &both,
    );
    fs::write(dir.join("before.json"), r#"{"decision":"allow"}"#).unwrap();
    fs::write(dir.join("delay"), "1").unwrap();
    let mut probe = Probe::new(base);
    let log = base.join("module-data/lento/seen.log");
    // Two late launches in a row: allowed, no strike, it comes back.
    for _ in 0..2 {
        ready(base, &["lento"]);
        assert_eq!(
            probe.modules.hand_off(game("n64", "n64/m.z64", "M")),
            Tune::default()
        );
        let _ = fs::remove_file(&log);
        probe.modules.resume();
    }
    ready(base, &["lento"]);
    let view = probe.wait(|_, _| true);
    assert!(view.modules[0].active(), "{:?}", probe.notices);
    assert!(probe.notices.is_empty(), "{:?}", probe.notices);
}

#[test]
fn widgets_bars_and_lists_reach_the_screens_and_items_answer_with_their_index() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let dir = api_2(base, "nuvem", "", &[]);
    let updates = [
        r#"{"jsonrpc":"2.0","method":"ui.update","params":{"target":"widget:carga","value":"87 %","detail":"1,9 W","progress":87.4}}"#,
        r#"{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:envio","value":"12 de 31","progress":250}}"#,
        r#"{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:jogos","items":[{"id":"snes-mario","title":"Mario","subtitle":{"key":"@hello","args":{"who":"SNES"}},"value":"ontem","action":"abrir"},{"id":"zelda","title":"Zelda"},{"title":"Sem id","action":"abrir"}]}}"#,
    ];
    fs::write(dir.join("go.jsonl"), updates.join("\n") + "\n").unwrap();
    fs::write(dir.join("abrir.jsonl"), "").unwrap();
    let mut probe = Probe::new(base);
    ready(base, &["nuvem"]);
    probe.invoke("nuvem", "go");
    let view = probe.wait(|v, _| !v.items.is_empty());
    assert_eq!(view.value("nuvem", "widget:carga"), Some("87 %"));
    assert_eq!(view.detail("nuvem", "widget:carga"), Some("1,9 W"));
    assert_eq!(view.progress("nuvem", "widget:carga"), Some(87));
    assert_eq!(view.progress("nuvem", "row:envio"), Some(100), "clamped");
    let items = view.items("nuvem", "row:jogos");
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].id, "snes-mario");
    assert_eq!(items[2].action, None, "a row without an id answers nothing");
    assert_eq!(items[0].subtitle, "Hello SNES");
    assert_eq!(items[0].action.as_deref(), Some("abrir"));
    assert_eq!(items[1].action, None);
    probe.request(Request::Invoke {
        module: "nuvem".into(),
        action: "abrir".into(),
        call: Some(archr_ui::modules::Call {
            item: Some("zelda".into()),
            ..Default::default()
        }),
    });
    let seen = until(
        &base.join("module-data/nuvem/seen.log"),
        "\"action\":\"abrir\"",
    );
    assert!(seen.contains(r#""context":{"item":"zelda"}"#), "{seen}");
}

/// API 3: a `value` row declared with `choices = []` gets them, a tag, a
/// subtitle and its value from the module, saved without
/// `settings.changed`; bad ones change nothing. A and X answer with the
/// row's key and value.
#[test]
fn value_rows_take_their_choices_from_the_module_and_answer_with_their_setting() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let pages = r#"
[[settings.pages]]
id = "main"
[[settings.pages.rows]]
type = "value"
key = "cpu"
label = "CPU"
choices = []
action = "aplicar"
action_label = "Apply"
[[settings.pages.rows]]
type = "action"
action = "teste"
label = "Test"
"#;
    let dir = api_2(base, "tuner", pages, &[]);
    let toml = fs::read_to_string(dir.join("module.toml")).unwrap();
    fs::write(
        dir.join("module.toml"),
        toml.replace("api_version = 2", "api_version = 3"),
    )
    .unwrap();
    let many: Vec<String> = (0..33).map(|n| format!("\"{n}\"")).collect();
    let updates = [
        r#"{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:cpu","choices":["1350","1325"],"labels":["1350 mV",{"key":"@hello","args":{"who":"1325"}}],"value":"1325","badge":"novo","tone":"info","subtitle":"padrão 1350 mV"}}"#.to_owned(),
        r#"{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:cpu","value":"999"}}"#.to_owned(),
        format!(
            r#"{{"jsonrpc":"2.0","method":"ui.update","params":{{"target":"row:cpu","choices":[{}]}}}}"#,
            many.join(",")
        ),
        r#"{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:cpu","hidden":true}}"#.to_owned(),
        // An action row, by its action: another subtitle, then hidden.
        r#"{"jsonrpc":"2.0","method":"ui.update","params":{"target":"row:teste","subtitle":"10 min","hidden":true}}"#.to_owned(),
        r#"{"jsonrpc":"2.0","method":"ui.update","params":{"target":"tile:fim","value":"1"}}"#.to_owned(),
    ];
    fs::write(dir.join("go.jsonl"), updates.join("\n") + "\n").unwrap();
    fs::write(dir.join("aplicar.jsonl"), "").unwrap();
    let mut probe = Probe::new(base);
    ready(base, &["tuner"]);
    probe.invoke("tuner", "go");
    let view = probe.wait(|v, _| value(v, "tuner", "tile:fim").is_some());
    let row = view.row("tuner", "cpu").expect("the row's state");
    let (choices, labels) = row.choices.clone().unwrap();
    assert_eq!(choices, ["1350", "1325"], "33 choices are too many");
    assert_eq!(labels, ["1350 mV", "Hello 1325"]);
    assert_eq!((row.badge.as_str(), row.tone), ("novo", Tone::Info));
    assert_eq!(row.subtitle.as_deref(), Some("padrão 1350 mV"));
    assert_eq!(view.modules[0].settings["cpu"], "1325", "999 is no choice");
    assert!(view.hidden.contains(&("tuner".into(), "row:cpu".into())));
    assert!(view.hidden.contains(&("tuner".into(), "row:teste".into())));
    assert_eq!(
        view.row("tuner", "teste")
            .and_then(|r| r.subtitle.as_deref()),
        Some("10 min")
    );
    let settings = base.join("module-settings/tuner.json");
    assert_eq!(fs::read_to_string(&settings).unwrap(), r#"{"cpu":"1325"}"#);
    // The user's choice among the module's own reaches it as an event.
    probe.request(Request::Set {
        module: "tuner".into(),
        key: "cpu".into(),
        value: "1350".into(),
    });
    probe.wait(|v, _| v.modules[0].settings["cpu"] == "1350");
    probe.request(Request::Invoke {
        module: "tuner".into(),
        action: "aplicar".into(),
        call: Some(archr_ui::modules::Call {
            setting: Some(("cpu".into(), "1350".into())),
            ..Default::default()
        }),
    });
    let seen = until(
        &base.join("module-data/tuner/seen.log"),
        "\"action\":\"aplicar\"",
    );
    assert!(
        seen.contains(r#""context":{"key":"cpu","value":"1350"}"#),
        "{seen}"
    );
    assert_eq!(
        seen.matches("settings.changed").count(),
        1,
        "only the user's change: {seen}"
    );
}

#[test]
fn no_module_gets_the_network_before_the_modules_firewall_is_up() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let tile = "[permissions]\nnet = true\n[[start.tiles]]\nid = \"t\"\nlabel = \"@name\"\naction = \"ask\"\n";
    module(base, "rede", "daemon", tile, DAEMON);
    allow(base, &[("rede", &["net"])]);
    let marker = base.join("run/modules-firewall");
    let sandboxes = Arc::new(Sandboxes::default());
    let mut probe = Probe {
        modules: Modules::start(Config {
            dirs: Dirs::new(base),
            run: base.join("run"),
            system_cfg: base.join("system.cfg"),
            lock: base.join("system.cfg.lock"),
            executor: sandboxes.clone(),
            direct: None,
            userdb: None,
            language: "en".into(),
            device: "test".into(),
            delay: Duration::ZERO,
            auto_delay: Duration::ZERO,
            firewall: Some(marker.clone()),
            bin: base.join("bin"),
            shop: None,
            cpufreq: base.join("cpufreq/policy0"),
            gpufreq: base.join("gpufreq"),
            perf: base.join("run/perf-last.json"),
            library: None,
        }),
        view: Arc::default(),
        notices: Vec::new(),
        launches: Vec::new(),
        configs: 0,
        rates: Vec::new(),
    };
    probe.wait(|v, _| value(v, "rede", "tile:t").is_some());
    assert!(
        sandboxes.args("rede").contains("PrivateNetwork=yes"),
        "no firewall yet"
    );
    // The firewall came up: the next run has the internet.
    fs::create_dir_all(marker.parent().unwrap()).unwrap();
    fs::write(&marker, "").unwrap();
    probe.request(Request::Enable {
        module: "rede".into(),
        on: false,
        grant: false,
    });
    probe.request(Request::Enable {
        module: "rede".into(),
        on: true,
        grant: false,
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while sandboxes.args("rede").contains("PrivateNetwork") {
        assert!(Instant::now() < deadline, "{}", sandboxes.args("rede"));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(sandboxes.args("rede").contains("IPAddressDeny=localhost"));
}

/// The log once it holds the answers to all these requests.
fn until_all(log: &Path, ids: &[&str]) -> String {
    let mut seen = String::new();
    for id in ids {
        seen = until(log, &format!("\"id\":\"{id}\""));
    }
    seen
}
/// Fake system scripts in `<base>/bin`: each logs its name and arguments;
/// `wifictl` fails when `<base>/bin/fail` exists, and any script waits the
/// seconds in `<base>/bin/<name>.slow` first.
fn system_bin(base: &Path) {
    let bin = base.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for name in [
        "brightness",
        "volume",
        "wifictl",
        "archr-screenshot",
        "archr-osd",
    ] {
        let script = format!(
            "#!/bin/sh
[ -e \"{bin}/{name}.slow\" ] && sleep \"$(cat \"{bin}/{name}.slow\")\"
\
             echo \"{name} $*\" >> \"{log}\"
\
             [ \"{name}\" = wifictl ] && [ -e \"{bin}/fail\" ] && exit 1
exit 0
",
            bin = bin.display(),
            log = base.join("system.log").display(),
        );
        let path = bin.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::write(base.join("system.cfg"), "archr.screenshot.enabled=1\n").unwrap();
}
/// The launcher's Wi-Fi switch is one for the whole process: tests that
/// use it take turns.
static WIFI: Mutex<()> = Mutex::new(());

#[test]
fn system_calls_run_only_granted_checked_actions_through_their_owners() {
    let _wifi = WIFI.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    let dir = api_2(
        base,
        "painel",
        "system = [\"brightness\", \"volume\", \"wifi\", \"screenshot\"]",
        &[
            "system:brightness",
            "system:volume",
            "system:wifi",
            "system:screenshot",
        ],
    );
    let call = |id: &str, params: &str| rpc(id, "system.call", params);
    let lines = [
        call("b1", r#"{"name":"brightness","value":40}"#),
        call("b2", r#"{"name":"brightness","value":50}"#),
        call("b3", r#"{"name":"brightness","value":3}"#),
        call("v1", r#"{"name":"volume","value":"80; reboot"}"#),
        call("v2", r#"{"name":"volume","value":0}"#),
        call("w1", r#"{"name":"wifi","value":false}"#),
        call("w2", r#"{"name":"wifi","value":true}"#),
        call("x1", r#"{"name":"reboot"}"#),
    ];
    fs::write(dir.join("go.jsonl"), lines.concat()).unwrap();
    let mut probe = Probe::new(base);
    ready(base, &["painel"]);
    probe.invoke("painel", "go");
    let log = base.join("module-data/painel/seen.log");
    let seen = until_all(&log, &["b1", "b2", "b3", "v1", "v2", "w1", "w2", "x1"]);
    let ok = |id: &str| answer(&seen, id).contains("\"result\"");
    let refused = |id: &str, code: &str| answer(&seen, id).contains(code);
    assert!(ok("b1") && ok("v2") && ok("w1"), "{seen}");
    assert!(refused("b2", "-32003"), "one a second: {seen}");
    assert!(refused("b3", "-32602"), "never darker than 10 %: {seen}");
    assert!(refused("v1", "-32602") && refused("x1", "-32602"), "{seen}");
    assert!(refused("w2", "-32003"), "one a minute: {seen}");
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    for expected in [
        "brightness set 40",
        "archr-osd send brightness 40",
        "volume 0",
        "archr-osd send volume 0",
        "wifictl disable",
    ] {
        assert!(ran.lines().any(|l| l == expected), "{expected}: {ran}");
    }
    assert_eq!(ran.lines().count(), 5, "nothing else ran: {ran}");
    // Through the launcher's own switch: the setting is the user's record.
    let cfg = fs::read_to_string(base.join("system.cfg")).unwrap();
    assert!(cfg.contains("wifi.enabled=0"), "{cfg}");
    probe.wait(|_, n| n.contains(&Notice::System("Test painel".into(), "modules.did_wifi")));
    // No screenshot with any Settings page open; one once they are closed.
    let shot = |probe: &Probe, id: &str| {
        fs::write(dir.join("shot.jsonl"), call(id, r#"{"name":"screenshot"}"#)).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        probe.invoke("painel", "shot");
        until(&log, &format!("\"id\":\"{id}\""))
    };
    probe.modules.private(true);
    assert!(answer(&shot(&probe, "s1"), "s1").contains("-32001"));
    probe.modules.private(false);
    assert!(answer(&shot(&probe, "s2"), "s2").contains("\"result\""));
    assert!(fs::read_to_string(base.join("system.log"))
        .unwrap()
        .contains("archr-screenshot"));
    // Screenshots switched off by the user: a reason of its own.
    std::thread::sleep(Duration::from_millis(10_100));
    fs::write(base.join("system.cfg"), "archr.screenshot.enabled=0\n").unwrap();
    assert!(answer(&shot(&probe, "s3"), "s3").contains("-32005"));
}

#[test]
fn system_calls_need_the_permission_and_report_a_failing_script() {
    let _wifi = WIFI.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    fs::write(base.join("bin/fail"), "").unwrap();
    let dir = api_2(base, "rede", "system = [\"wifi\"]", &["system:wifi"]);
    let lines = [
        rpc("w1", "system.call", r#"{"name":"wifi","value":true}"#),
        rpc("b1", "system.call", r#"{"name":"brightness","value":50}"#),
    ];
    fs::write(dir.join("go.jsonl"), lines.concat()).unwrap();
    let mut probe = Probe::new(base);
    ready(base, &["rede"]);
    probe.invoke("rede", "go");
    let log = base.join("module-data/rede/seen.log");
    let seen = until_all(&log, &["w1", "b1"]);
    assert!(
        answer(&seen, "w1").contains("-32000"),
        "the script failed: {seen}"
    );
    assert!(
        answer(&seen, "b1").contains("-32001"),
        "not granted: {seen}"
    );
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    assert_eq!(ran.trim(), "wifictl enable");
    probe.wait(|_, _| true);
    assert!(
        probe.notices.is_empty(),
        "nothing happened: {:?}",
        probe.notices
    );
}

#[test]
fn perf_limits_sets_only_the_kernels_own_ceilings_and_returns_the_gpu_score() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    // archr-perf-limits logs its arguments; gpu-bench answers with a score.
    let script = format!(
        "#!/bin/sh\necho \"archr-perf-limits $*\" >> \"{log}\"\n\
         [ \"$1\" = gpu-bench ] && echo 'glmark2 noise' && echo 'result score=695'\nexit 0\n",
        log = base.join("system.log").display()
    );
    let path = base.join("bin/archr-perf-limits");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let cpufreq = base.join("cpufreq/policy0");
    fs::create_dir_all(&cpufreq).unwrap();
    fs::write(
        cpufreq.join("scaling_available_frequencies"),
        "408000 816000 1008000 1416000 \n",
    )
    .unwrap();
    fs::write(cpufreq.join("scaling_boost_frequencies"), "1512000 \n").unwrap();
    fs::write(base.join("cpufreq/boost"), "0\n").unwrap();
    fs::create_dir_all(base.join("gpufreq")).unwrap();
    fs::write(
        base.join("gpufreq/available_frequencies"),
        "650000000 200000000 400000000\n",
    )
    .unwrap();
    let dir = api_2(
        base,
        "desempenho",
        "system = [\"perf-limits\"]",
        &["system:perf-limits"],
    );
    let toml = fs::read_to_string(dir.join("module.toml")).unwrap();
    fs::write(
        dir.join("module.toml"),
        toml.replace("api_version = 2", "api_version = 3"),
    )
    .unwrap();
    let call = |id: &str, params: &str| rpc(id, "system.call", params);
    let lines = [
        call("c1", r#"{"name":"cpu_max","value":1008000}"#),
        // A boost frequency with boost off, a made-up one, a string.
        call("c2", r#"{"name":"gpu_max","value":400000000}"#),
        call("c3", r#"{"name":"cpu_max","value":1512000}"#),
        call("c4", r#"{"name":"gpu_max","value":123}"#),
        call("c5", r#"{"name":"gpu_max","value":"650000000; reboot"}"#),
        call("g1", r#"{"name":"gpu_bench"}"#),
        // Not this module's.
        call("b1", r#"{"name":"brightness","value":50}"#),
    ];
    fs::write(dir.join("go.jsonl"), lines.concat()).unwrap();
    let probe = Probe::new(base);
    ready(base, &["desempenho"]);
    let log = base.join("module-data/desempenho/seen.log");
    let init = fs::read_to_string(&log).unwrap();
    assert!(
        init.contains(r#""cpu":{"max_khz":1416000,"opps":[408000,816000,1008000,1416000]}"#),
        "{init}"
    );
    assert!(
        init.contains(r#""gpu":{"max_hz":650000000,"opps":[200000000,400000000,650000000]}"#),
        "{init}"
    );
    probe.invoke("desempenho", "go");
    let seen = until_all(&log, &["c1", "c2", "c3", "c4", "c5", "g1", "b1"]);
    let ok = |id: &str| answer(&seen, id).contains("\"result\"");
    let refused = |id: &str, code: &str| answer(&seen, id).contains(code);
    assert!(ok("c1") && ok("c2"), "{seen}");
    assert!(refused("c3", "-32602") && refused("c4", "-32602"), "{seen}");
    assert!(refused("c5", "-32602"), "{seen}");
    assert!(
        answer(&seen, "g1").contains(r#""result":{"output":"result score=695"}"#),
        "the script's last line: {seen}"
    );
    assert!(refused("b1", "-32001"), "{seen}");
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    for expected in [
        "archr-perf-limits cpu 1008000",
        "archr-perf-limits gpu 400000000",
        "archr-perf-limits gpu-bench",
    ] {
        assert!(ran.lines().any(|l| l == expected), "{expected}: {ran}");
    }
    assert_eq!(ran.lines().count(), 3, "nothing else ran: {ran}");
    // 0 lifts a ceiling: "default" for the script.
    std::thread::sleep(Duration::from_millis(1_100));
    fs::write(
        dir.join("reset.jsonl"),
        call("r1", r#"{"name":"cpu_max","value":0}"#),
    )
    .unwrap();
    probe.invoke("desempenho", "reset");
    let seen = until(&log, "\"id\":\"r1\"");
    assert!(answer(&seen, "r1").contains("\"result\""), "{seen}");
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    assert!(
        ran.lines().any(|l| l == "archr-perf-limits cpu default"),
        "{ran}"
    );
}

#[test]
fn refresh_rate_asks_the_user_and_only_for_the_screens_rates() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    let path = base.join("bin/archr-refresh-rate");
    fs::write(
        &path,
        format!(
            "#!/bin/sh\necho \"$*\" >> \"{}\"\ncase $1 in\n\
             list) printf '58.5 preferred current\\n60\\n' ;;\n\
             status) echo 58.5 58.5 58.5,60 ;;\nesac\n",
            base.join("refresh.log").display()
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let dir = api_2(
        base,
        "taxa",
        "system = [\"refresh-rate\"]",
        &["system:refresh-rate"],
    );
    let toml = fs::read_to_string(dir.join("module.toml")).unwrap();
    fs::write(
        dir.join("module.toml"),
        toml.replace("api_version = 2", "api_version = 3"),
    )
    .unwrap();
    let call = |id: &str, params: &str| rpc(id, "system.call", params);
    let step = |file: &str, lines: &[String]| {
        fs::write(dir.join(format!("{file}.jsonl")), lines.concat()).unwrap();
    };
    step(
        "closed",
        &[
            call("s1", r#"{"name":"refresh_status"}"#),
            call("x1", r#"{"name":"refresh_rate","value":"60; reboot"}"#),
            call("x2", r#"{"name":"refresh_rate","value":"60"}"#),
        ],
    );
    step(
        "open",
        &[call("r1", r#"{"name":"refresh_rate","value":"60"}"#)],
    );
    step(
        "lacks",
        &[call("r2", r#"{"name":"refresh_rate","value":"61"}"#)],
    );
    let mut probe = Probe::new(base);
    ready(base, &["taxa"]);
    let log = base.join("module-data/taxa/seen.log");
    probe.invoke("taxa", "closed");
    let seen = until_all(&log, &["s1", "x1", "x2"]);
    assert!(
        answer(&seen, "s1").contains(r#"{"output":"58.5 58.5 58.5,60"}"#),
        "{seen}"
    );
    assert!(answer(&seen, "x1").contains("-32602"), "{seen}");
    // Nobody could answer the question: no page is open.
    assert!(answer(&seen, "x2").contains("-32001"), "{seen}");
    probe.modules.private(true);
    probe.invoke("taxa", "open");
    let seen = until(&log, "\"id\":\"r1\"");
    assert!(answer(&seen, "r1").contains("\"result\""), "{seen}");
    probe.wait(|_, _| true);
    assert_eq!(probe.rates, ["60"], "the launcher asks the user");
    std::thread::sleep(Duration::from_millis(5_100));
    probe.invoke("taxa", "lacks");
    let seen = until(&log, "\"id\":\"r2\"");
    assert!(answer(&seen, "r2").contains("-32000"), "{seen}");
    probe.wait(|_, _| true);
    assert_eq!(probe.rates, ["60"]);
    let ran = fs::read_to_string(base.join("refresh.log")).unwrap();
    assert!(!ran.contains("try"), "the module never changes it: {ran}");
}

#[test]
fn perf_limits_finds_another_chips_gpu() {
    // No PX30 GPU (ff400000.gpu); the RK3562's ff320000.gpu beside it.
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    let path = base.join("bin/archr-perf-limits");
    fs::write(
        &path,
        format!(
            "#!/bin/sh\necho \"archr-perf-limits $*\" >> \"{}\"\n",
            base.join("system.log").display()
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir_all(base.join("ff320000.gpu")).unwrap();
    fs::write(
        base.join("ff320000.gpu/available_frequencies"),
        "900000000 800000000 300000000\n",
    )
    .unwrap();
    let dir = api_2(
        base,
        "desempenho",
        "system = [\"perf-limits\"]",
        &["system:perf-limits"],
    );
    let toml = fs::read_to_string(dir.join("module.toml")).unwrap();
    fs::write(
        dir.join("module.toml"),
        toml.replace("api_version = 2", "api_version = 3"),
    )
    .unwrap();
    fs::write(
        dir.join("go.jsonl"),
        rpc(
            "c1",
            "system.call",
            r#"{"name":"gpu_max","value":800000000}"#,
        ),
    )
    .unwrap();
    let probe = Probe::new(base);
    ready(base, &["desempenho"]);
    let log = base.join("module-data/desempenho/seen.log");
    let init = fs::read_to_string(&log).unwrap();
    assert!(
        init.contains(r#""gpu":{"max_hz":900000000,"opps":[300000000,800000000,900000000]}"#),
        "{init}"
    );
    probe.invoke("desempenho", "go");
    let seen = until_all(&log, &["c1"]);
    assert!(answer(&seen, "c1").contains("\"result\""), "{seen}");
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    assert_eq!(ran.trim(), "archr-perf-limits gpu 800000000");
}

#[test]
fn boot_tuning_asks_only_for_voltages_in_the_regulators_steps() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    // archr-boot-tuning logs its arguments; brief answers with a table
    // longer than the 200 bytes of the other calls.
    let table = format!(
        "{{\"cpu\": [{}]}}",
        vec!["[1416, 1350, 1350, 1300, 1375]"; 30].join(", ")
    );
    // With the ladder the table outgrew the first 600 bytes.
    assert!(table.len() > 600 && table.len() < 1200);
    let script = format!(
        "#!/bin/sh\necho \"archr-boot-tuning $*\" >> \"{log}\"\n\
         [ \"$1\" = brief ] && echo '{table}'\n\
         [ \"$1\" != brief ] && echo '{{\"ok\": true, \"reboot\": true}}'\nexit 0\n",
        log = base.join("system.log").display()
    );
    let path = base.join("bin/archr-boot-tuning");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let dir = api_2(
        base,
        "desempenho",
        "system = [\"boot-tuning\"]",
        &["system:boot-tuning"],
    );
    let toml = fs::read_to_string(dir.join("module.toml")).unwrap();
    fs::write(
        dir.join("module.toml"),
        toml.replace("api_version = 2", "api_version = 3"),
    )
    .unwrap();
    let call = |id: &str, params: &str| rpc(id, "system.call", params);
    let lines = [
        call("o1", r#"{"name":"cpu_offset","value":-25000}"#),
        // Past the range, off the 12.5 mV step, a string.
        call("o2", r#"{"name":"cpu_offset","value":-162500}"#),
        call("o3", r#"{"name":"cpu_offset","value":-5000}"#),
        call("o4", r#"{"name":"cpu_offset","value":"-25000; reboot"}"#),
        call(
            "t1",
            r#"{"name":"tuning_set","value":{"table":"cpu","mhz":1296,"uv":1312500}}"#,
        ),
        // A table of its own, a voltage off the step, past the rail.
        call(
            "t2",
            r#"{"name":"tuning_set","value":{"table":"dmc","mhz":666,"uv":1150000}}"#,
        ),
        call(
            "t3",
            r#"{"name":"tuning_set","value":{"table":"gpu","mhz":650,"uv":1130000}}"#,
        ),
        call(
            "t4",
            r#"{"name":"tuning_set","value":{"table":"gpu","mhz":650,"uv":1500000}}"#,
        ),
        call("s1", r#"{"name":"tuning_status"}"#),
        // The test of a step under 0; never 0, over, off the step, past the end.
        call("u1", r#"{"name":"uv_test","value":-100000}"#),
        call("u2", r#"{"name":"uv_test","value":0}"#),
        call("u3", r#"{"name":"uv_test","value":12500}"#),
        call("u4", r#"{"name":"uv_test","value":-101000}"#),
        call("u5", r#"{"name":"uv_test","value":-162500}"#),
        // Not this module's.
        call("p1", r#"{"name":"cpu_max","value":0}"#),
        call("p2", r#"{"name":"ddr_set","value":528}"#),
    ];
    fs::write(dir.join("go.jsonl"), lines.concat()).unwrap();
    let probe = Probe::new(base);
    ready(base, &["desempenho"]);
    let log = base.join("module-data/desempenho/seen.log");
    let init = fs::read_to_string(&log).unwrap();
    assert!(
        init.contains(
            r#""boot_tuning":{"cpu_offset_uv":[-150000,25000],"free_uv":-50000,"step_uv":12500}"#
        ),
        "{init}"
    );
    assert!(!init.contains("ddr_speed"), "{init}");
    probe.invoke("desempenho", "go");
    let seen = until_all(
        &log,
        &[
            "o1", "o2", "o3", "o4", "t1", "t2", "t3", "t4", "s1", "u1", "u2", "u3", "u4", "u5",
            "p1", "p2",
        ],
    );
    let refused = |id: &str, code: &str| answer(&seen, id).contains(code);
    let applied = r#""output":"{\"ok\": true, \"reboot\": true}""#;
    assert!(answer(&seen, "o1").contains(applied), "{seen}");
    assert!(answer(&seen, "t1").contains(applied), "{seen}");
    assert!(answer(&seen, "u1").contains(applied), "{seen}");
    for id in ["o2", "o3", "o4", "t2", "t3", "t4", "u2", "u3", "u4", "u5"] {
        assert!(refused(id, "-32602"), "{id}: {seen}");
    }
    let whole = format!("\"output\":{}", serde_json::to_string(&table).unwrap());
    assert!(
        answer(&seen, "s1").contains(&whole),
        "the whole table: {seen}"
    );
    assert!(refused("p1", "-32001"), "{seen}");
    assert!(refused("p2", "-32001"), "{seen}");
    // Each call runs on its own thread: in any order.
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    let mut ran: Vec<_> = ran.lines().collect();
    ran.sort_unstable();
    assert_eq!(
        ran,
        [
            "archr-boot-tuning brief",
            "archr-boot-tuning offset cpu -25000",
            "archr-boot-tuning set cpu 1296 1312500",
            "archr-boot-tuning test cpu -100000",
        ],
        "nothing else ran"
    );
    // The stock voltages everywhere, after the 5 s between two offsets.
    std::thread::sleep(Duration::from_millis(5_100));
    fs::write(
        dir.join("reset.jsonl"),
        call("r1", r#"{"name":"tuning_reset"}"#),
    )
    .unwrap();
    probe.invoke("desempenho", "reset");
    let seen = until(&log, "\"id\":\"r1\"");
    assert!(answer(&seen, "r1").contains("\"result\""), "{seen}");
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    assert!(ran.lines().any(|l| l == "archr-boot-tuning reset"), "{ran}");
}

#[test]
fn ddr_speed_picks_only_the_speeds_of_the_table() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    // archr-ddr-speed logs its arguments; status answers with its line.
    let status = r#"{"supported":true,"mhz":666,"target":666,"setting":"auto","levels":[450,528,666,786],"default":666,"ddr_type":"lpddr3","tested":false,"pending":false,"busy":null,"test":null}"#;
    let script = format!(
        "#!/bin/sh\necho \"archr-ddr-speed $*\" >> \"{log}\"\n\
         [ \"$1\" = status ] && echo '{status}'\n\
         [ \"$1\" != status ] && echo '{{\"ok\":true}}'\nexit 0\n",
        log = base.join("system.log").display()
    );
    let path = base.join("bin/archr-ddr-speed");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let dir = api_2(
        base,
        "desempenho",
        "system = [\"ddr-speed\"]",
        &["system:ddr-speed"],
    );
    let toml = fs::read_to_string(dir.join("module.toml")).unwrap();
    fs::write(
        dir.join("module.toml"),
        toml.replace("api_version = 2", "api_version = 3"),
    )
    .unwrap();
    let call = |id: &str, params: &str| rpc(id, "system.call", params);
    let lines = [
        call("d1", r#"{"name":"ddr_status"}"#),
        call("d2", r#"{"name":"ddr_set","value":450}"#),
        // Not a speed of the table, a string, a negative one.
        call("d3", r#"{"name":"ddr_set","value":924}"#),
        call("d4", r#"{"name":"ddr_set","value":"528; reboot"}"#),
        call("d5", r#"{"name":"ddr_set","value":-1}"#),
        call("d6", r#"{"name":"ddr_test"}"#),
        // Not this module's.
        call("d7", r#"{"name":"tuning_status"}"#),
    ];
    fs::write(dir.join("go.jsonl"), lines.concat()).unwrap();
    let probe = Probe::new(base);
    ready(base, &["desempenho"]);
    let log = base.join("module-data/desempenho/seen.log");
    let init = fs::read_to_string(&log).unwrap();
    assert!(
        init.contains(r#""ddr_speed":{"mhz":[0,450,528,666,786]}"#),
        "{init}"
    );
    probe.invoke("desempenho", "go");
    let seen = until_all(&log, &["d1", "d2", "d3", "d4", "d5", "d6", "d7"]);
    let refused = |id: &str, code: &str| answer(&seen, id).contains(code);
    let whole = format!("\"output\":{}", serde_json::to_string(status).unwrap());
    assert!(answer(&seen, "d1").contains(&whole), "{seen}");
    assert!(answer(&seen, "d2").contains(r#"{\"ok\":true}"#), "{seen}");
    assert!(answer(&seen, "d6").contains(r#"{\"ok\":true}"#), "{seen}");
    for id in ["d3", "d4", "d5"] {
        assert!(refused(id, "-32602"), "{id}: {seen}");
    }
    assert!(refused("d7", "-32001"), "{seen}");
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    let mut ran: Vec<_> = ran.lines().collect();
    ran.sort_unstable();
    assert_eq!(
        ran,
        [
            "archr-ddr-speed set 450",
            "archr-ddr-speed status",
            "archr-ddr-speed test 786",
        ],
        "nothing else ran"
    );
    // The default is "auto", after the 5 s between two changes.
    std::thread::sleep(Duration::from_millis(5_100));
    fs::write(
        dir.join("auto.jsonl"),
        call("a1", r#"{"name":"ddr_set","value":0}"#),
    )
    .unwrap();
    probe.invoke("desempenho", "auto");
    let seen = until(&log, "\"id\":\"a1\"");
    assert!(answer(&seen, "a1").contains("\"result\""), "{seen}");
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    assert!(
        ran.lines().any(|l| l == "archr-ddr-speed set auto"),
        "{ran}"
    );
}

#[test]
fn the_user_and_a_module_never_switch_the_wifi_at_once() {
    let _wifi = WIFI.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    fs::write(base.join("bin/wifictl.slow"), "1").unwrap();
    let dir = api_2(base, "rede", "system = [\"wifi\"]", &["system:wifi"]);
    fs::write(
        dir.join("go.jsonl"),
        rpc("w1", "system.call", r#"{"name":"wifi","value":false}"#),
    )
    .unwrap();
    let probe = Probe::new(base);
    ready(base, &["rede"]);
    // The user's press is running when the module asks.
    let (tx, rx) = std::sync::mpsc::channel();
    let tool = (
        base.join("bin/wifictl"),
        base.join("system.cfg"),
        base.join("system.cfg.lock"),
    );
    assert!(archr_launcher::wifi::switch(tool, true, move |ok| {
        let _ = tx.send(ok);
    })
    .unwrap());
    probe.invoke("rede", "go");
    let seen = until(&base.join("module-data/rede/seen.log"), "\"id\":\"w1\"");
    assert!(
        answer(&seen, "w1").contains("-32003"),
        "the switch is busy: {seen}"
    );
    assert!(rx.recv_timeout(Duration::from_secs(10)).unwrap());
    let cfg = fs::read_to_string(base.join("system.cfg")).unwrap();
    assert!(
        cfg.contains("wifi.enabled=1"),
        "the user's choice stands: {cfg}"
    );
}

#[test]
fn one_call_per_action_at_a_time_and_a_shared_limit_for_all_modules() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    fs::write(base.join("bin/volume.slow"), "1").unwrap();
    let grant = ["system:volume"];
    let a = api_2(base, "a-som", "system = [\"volume\"]", &grant);
    let b = api_2(base, "b-som", "system = [\"volume\"]", &grant);
    fs::write(
        a.join("go.jsonl"),
        rpc("a1", "system.call", r#"{"name":"volume","value":30}"#),
    )
    .unwrap();
    fs::write(
        b.join("go.jsonl"),
        rpc("b1", "system.call", r#"{"name":"volume","value":90}"#),
    )
    .unwrap();
    let probe = Probe::new(base);
    ready(base, &["a-som", "b-som"]);
    probe.invoke("a-som", "go");
    std::thread::sleep(Duration::from_millis(200));
    probe.invoke("b-som", "go");
    let seen = until(&base.join("module-data/b-som/seen.log"), "\"id\":\"b1\"");
    assert!(answer(&seen, "b1").contains("-32003"), "{seen}");
    let seen = until(&base.join("module-data/a-som/seen.log"), "\"id\":\"a1\"");
    assert!(answer(&seen, "a1").contains("\"result\""), "{seen}");
    let ran = fs::read_to_string(base.join("system.log")).unwrap();
    assert!(!ran.contains("volume 90"), "{ran}");
}

#[test]
fn an_answer_never_reaches_a_restarted_process() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    system_bin(base);
    fs::write(base.join("bin/brightness.slow"), "2").unwrap();
    // The first process asks and leaves at once; the next only listens.
    let script = r#"#!/bin/bash
while IFS= read -r line; do
    printf '%s\n' "$line" >> "$HOME/seen.log"
    id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
    case "$line" in
    *'"method":"initialize"'*)
        printf '{"jsonrpc":"2.0","id":%s,"result":{"ready":true}}\n' "$id"
        if [ ! -e "$HOME/asked" ]; then
            : > "$HOME/asked"
            printf '%s\n' '{"jsonrpc":"2.0","id":"l1","method":"system.call","params":{"name":"brightness","value":50}}'
            sleep 0.3
            exit 0
        fi ;;
    esac
done
"#;
    module(
        base,
        "brilho",
        "daemon",
        "[permissions]\nsystem = [\"brightness\"]\n",
        script,
    );
    let toml = base.join("modules/brilho/module.toml");
    let text = fs::read_to_string(&toml)
        .unwrap()
        .replace("api_version = 1", "api_version = 2");
    fs::write(&toml, text).unwrap();
    allow(base, &[("brilho", &["system:brightness"])]);
    let _probe = Probe::new(base);
    let log = base.join("module-data/brilho/seen.log");
    // The second process starts, then the slow answer comes.
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read_to_string(&log)
        .unwrap_or_default()
        .matches("initialize")
        .count()
        < 2
    {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    until(&base.join("system.log"), "brightness set 50");
    std::thread::sleep(Duration::from_millis(500));
    let seen = fs::read_to_string(&log).unwrap();
    assert!(!seen.contains("\"id\":\"l1\""), "{seen}");
}

// ---- API 5: system apps (Arquivos) ----

/// The Loja's codeless module: it only switches the system's Arquivos on.
const SYSTEM_APP: &str = "id = \"arquivos\"\nversion = \"1.0.0\"\napi_version = 5\n\
    name = \"@name\"\n[run]\nruntime = \"system\"\nentry = \"arquivos\"\n\
    [app]\nlabel = \"@app\"\n[permissions]\nfiles = true\n";
fn system_module(base: &Path, toml: &str) {
    let dir = base.join("modules/arquivos");
    fs::create_dir_all(dir.join("locales")).unwrap();
    fs::write(dir.join("module.toml"), toml).unwrap();
    fs::write(
        dir.join("locales/en.toml"),
        "\"name\" = \"Arquivos\"\n\"app\" = \"My files\"\n",
    )
    .unwrap();
}
/// What the system package ships: /usr/bin/start_archfiles.sh.
fn start_script(base: &Path) {
    fs::create_dir_all(base.join("bin")).unwrap();
    fs::write(base.join("bin/start_archfiles.sh"), "#!/bin/sh\n").unwrap();
}
fn marker(base: &Path) -> Option<String> {
    fs::read_to_string(base.join("system-apps")).ok()
}
fn parse_errors(toml: &str) -> Vec<String> {
    archr_launcher::modules::manifest::parse(toml).unwrap_err()
}

#[test]
fn system_runtime_needs_api_5() {
    assert!(archr_launcher::modules::manifest::parse(SYSTEM_APP).is_ok());
    let errors = parse_errors(&SYSTEM_APP.replace("api_version = 5", "api_version = 4"));
    assert!(
        errors.iter().any(|e| e.contains("api_version = 5")),
        "{errors:?}"
    );
}

#[test]
fn system_entry_must_be_known() {
    let errors = parse_errors(&SYSTEM_APP.replace("entry = \"arquivos\"", "entry = \"x\""));
    assert!(errors.iter().any(|e| e.contains("run.entry")), "{errors:?}");
    // The reserved id belongs to the system app alone.
    let errors = parse_errors(
        &SYSTEM_APP
            .replace(
                "runtime = \"system\"",
                "runtime = \"bash\"\nmode = \"daemon\"",
            )
            .replace("files = true", "net = true")
            .replace("label = \"@app\"", "home = \"main\""),
    );
    assert!(errors.iter().any(|e| e.contains("id")), "{errors:?}");
    // No process: a mode, or `files` without the system runtime, is refused.
    let errors = parse_errors(&SYSTEM_APP.replace("[app]", "mode = \"daemon\"\n[app]"));
    assert!(errors.iter().any(|e| e.contains("run.mode")), "{errors:?}");
    let errors = parse_errors(
        "id = \"outro\"\nversion = \"1.0.0\"\napi_version = 5\n[run]\nruntime = \"bash\"\n\
         entry = \"main.sh\"\nmode = \"oneshot\"\n[permissions]\nfiles = true\n",
    );
    assert!(
        errors.iter().any(|e| e.contains("permissions.files")),
        "{errors:?}"
    );
}

#[test]
fn system_refuses_other_permissions() {
    for extra in [
        "net = true",
        "read = [\"roms\"]",
        "launch = true",
        "config_read = [\"system.language\"]",
    ] {
        let toml = SYSTEM_APP.replace("files = true", &format!("files = true\n{extra}"));
        assert!(!parse_errors(&toml).is_empty(), "{extra}");
    }
    let errors = parse_errors(&SYSTEM_APP.replace("files = true", ""));
    assert!(
        errors.iter().any(|e| e.contains("permissions.files")),
        "{errors:?}"
    );
    let pages = format!(
        "{SYSTEM_APP}[[settings.pages]]\nid = \"main\"\n\
         [[settings.pages.rows]]\ntype = \"toggle\"\nkey = \"k\"\ndefault = true\n"
    );
    assert!(!parse_errors(&pages).is_empty());
    let tiles = format!("{SYSTEM_APP}[[start.tiles]]\nid = \"t\"\nlabel = \"x\"\naction = \"a\"\n");
    assert!(!parse_errors(&tiles).is_empty());
    let (manifest, _) = archr_launcher::modules::manifest::parse(SYSTEM_APP).unwrap();
    let lines = archr_launcher::modules::registry::permissions(&manifest, &Default::default());
    assert_eq!(lines[0].key, "modules.perm_files");
    assert!(lines[0].sensitive, "the files line is amber");
    assert!(manifest.permissions.tokens().contains("files"));
}

#[test]
fn system_module_never_spawns() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    start_script(base);
    system_module(base, SYSTEM_APP);
    allow(base, &[("arquivos", &["files"])]);
    let runs = Arc::new(Sandboxes::default());
    let modules = start_with(base, runs.clone(), None, None);
    let mut probe = Probe {
        modules,
        view: Arc::default(),
        notices: Vec::new(),
        launches: Vec::new(),
        configs: 0,
        rates: Vec::new(),
    };
    probe.wait(|v, _| v.modules.iter().any(|m| m.id == "arquivos" && m.active()));
    probe.request(Request::OpenApp("arquivos".into()));
    probe.invoke("arquivos", "anything");
    probe.request(Request::Enable {
        module: "arquivos".into(),
        on: true,
        grant: true,
    });
    std::thread::sleep(Duration::from_millis(800));
    probe.wait(|_, _| true);
    assert!(runs.0.lock().unwrap().is_empty(), "a system module ran");
    assert!(!base.join("module-data/arquivos").exists());
}

#[test]
fn arquivos_on_by_default_without_loja_install() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    start_script(base);
    let mut probe = Probe::new(base);
    let view = probe.wait(|v, _| !v.system_apps.is_empty());
    let [row] = view.system_apps.as_slice() else {
        panic!("{:?}", view.system_apps)
    };
    assert_eq!(row.key, "@app:arquivos");
    assert_eq!(row.name, "Files");
    assert!(row.icon.as_deref().is_some_and(|i| i.contains("<svg")));
    assert!(view.apps().iter().any(|r| r.key == "@app:arquivos"));
    assert_eq!(marker(base).as_deref(), Some("arquivos\n"));
    // Without the system's code there is no row; the switch is still on.
    let other = tempfile::tempdir().unwrap();
    let mut probe = Probe::new(other.path());
    probe.wait(|_, _| marker(other.path()).is_some());
    std::thread::sleep(Duration::from_millis(200));
    assert!(probe.wait(|_, _| true).system_apps.is_empty());
    assert_eq!(marker(other.path()).as_deref(), Some("arquivos\n"));
}

#[test]
fn switch_off_writes_empty_marker() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    start_script(base);
    system_module(base, SYSTEM_APP);
    allow(base, &[("arquivos", &["files"])]);
    let mut probe = Probe::new(base);
    let view = probe.wait(|v, _| !v.system_apps.is_empty());
    // The installed module's own label names the row.
    assert_eq!(view.system_apps[0].name, "My files");
    assert_eq!(marker(base).as_deref(), Some("arquivos\n"));
    probe.request(Request::Enable {
        module: "arquivos".into(),
        on: false,
        grant: false,
    });
    probe.wait(|v, _| v.system_apps.is_empty());
    assert_eq!(marker(base).as_deref(), Some(""));
    // A restart keeps the user's switch.
    drop(probe);
    let mut probe = Probe::new(base);
    probe.wait(|v, _| !v.modules.is_empty());
    assert_eq!(marker(base).as_deref(), Some(""));
    assert!(probe.wait(|_, _| true).system_apps.is_empty());
}

#[test]
fn marker_lists_enabled_consented_system_apps() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    start_script(base);
    // Copied by hand, never accepted: off until the user consents.
    system_module(base, SYSTEM_APP);
    let mut probe = Probe::new(base);
    probe.wait(|v, _| !v.modules.is_empty());
    assert_eq!(marker(base).as_deref(), Some(""));
    probe.request(Request::Enable {
        module: "arquivos".into(),
        on: true,
        grant: true,
    });
    probe.wait(|v, _| !v.system_apps.is_empty());
    assert_eq!(marker(base).as_deref(), Some("arquivos\n"));
    // Removing it from the Loja switches it off; the system's code stays.
    probe.request(Request::Remove {
        module: "arquivos".into(),
        data: true,
    });
    probe.wait(|v, _| v.modules.is_empty() && v.system_apps.is_empty());
    assert_eq!(marker(base).as_deref(), Some(""));
    assert!(base.join("bin/start_archfiles.sh").exists());
    assert!(!base.join("modules/arquivos").exists());
    drop(probe);
    let mut probe = Probe::new(base);
    std::thread::sleep(Duration::from_millis(300));
    assert!(probe.wait(|_, _| true).system_apps.is_empty());
    assert_eq!(marker(base).as_deref(), Some(""));
}

#[test]
fn uninstalling_arquivos_on_by_default_switches_it_off() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    start_script(base);
    let mut probe = Probe::new(base);
    probe.wait(|v, _| !v.system_apps.is_empty());
    assert_eq!(marker(base).as_deref(), Some("arquivos\n"));
    // Never installed from the Loja, the Loja's Desinstalar still works.
    probe.request(Request::Remove {
        module: "arquivos".into(),
        data: false,
    });
    probe.wait(|v, _| v.system_apps.is_empty());
    assert_eq!(marker(base).as_deref(), Some(""));
    assert!(base.join("bin/start_archfiles.sh").exists());
    drop(probe);
    let mut probe = Probe::new(base);
    std::thread::sleep(Duration::from_millis(300));
    assert!(probe.wait(|_, _| true).system_apps.is_empty());
    assert_eq!(marker(base).as_deref(), Some(""));
}

#[test]
fn check_module_accepts_codeless_system_manifest() {
    let root = tempfile::tempdir().unwrap();
    system_module(root.path(), SYSTEM_APP);
    let dir = root.path().join("modules/arquivos");
    let warnings = archr_launcher::modules::check_module(&dir).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(fs::read_dir(&dir)
        .unwrap()
        .all(|e| e.unwrap().file_name() != "main.sh"));
}
