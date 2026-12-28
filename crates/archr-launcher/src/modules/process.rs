//! Starting module processes. `Systemd` sandboxes each one in its own unit
//! (docs/modulos.md, "Segurança"); `Direct` runs it plainly, for tests and
//! for development on a PC only.
use super::manifest::HIDDEN;
use std::{
    ffi::OsString,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{mpsc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

/// A protocol line is at most this long.
pub const LINE: usize = 64 << 10;
/// stderr lines kept in the launcher's log per process.
const STDERR_LINES: usize = 8;

/// Everything needed to start one module process.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// systemd unit name (`archr-mod-<id>`, with a suffix for one-shots).
    pub unit: String,
    pub id: String,
    /// The module's code, read only.
    pub dir: PathBuf,
    /// Program and arguments.
    pub argv: Vec<OsString>,
    /// The module's writable folder.
    pub data: PathBuf,
    /// Its settings file, read only.
    pub settings: PathBuf,
    /// Its secret values, read only; absent without `secret` rows.
    pub secrets: PathBuf,
    /// The module's own uid, also its gid.
    pub uid: u32,
    pub env: Vec<(String, String)>,
    pub net: bool,
    /// Read-only folders granted by `read`.
    pub read: Vec<PathBuf>,
    /// Its own writable folder under the ROMs (`roms_folder`), the PC's too.
    pub roms: Option<PathBuf>,
    /// The system's resolv.conf, for a `net` module's DNS.
    pub resolv: String,
    pub memory_mb: u32,
    /// Processes and threads; never fewer than 16.
    pub tasks: u32,
}

pub trait Executor: Send + Sync {
    /// The command that runs `plan` with piped stdio.
    fn command(&self, plan: &Plan) -> Command;
    /// Kills one unit, or every module unit with `None`.
    fn kill(&self, unit: Option<&str>);
}

/// `systemd-run --pipe` as the module's own user, one transient unit per
/// process.
pub struct Systemd {
    pub run: PathBuf,
    pub ctl: PathBuf,
    /// Only conclusive results survive a module start. Probes run on a module thread.
    seccomp: OnceLock<bool>,
}
impl Systemd {
    pub fn new(run: PathBuf, ctl: PathBuf) -> Self {
        Self {
            run,
            ctl,
            seccomp: OnceLock::new(),
        }
    }
    pub fn seccomp(&self) -> bool {
        if let Some(&value) = self.seccomp.get() {
            return value;
        }
        let answer = probe(&self.ctl).or_else(|| property_probe(&self.run));
        let Some(found) = answer else {
            // Keep the filter for this start, and retry on the next one.
            return true;
        };
        *self.seccomp.get_or_init(|| {
            if !found {
                log::warn!("systemd has no seccomp: modules run without a system call filter");
            }
            found
        })
    }
}

/// Bound both the wait and the pipe read, including a pipe held open by a grandchild.
fn probe_output(command: &mut Command, diagnostic: bool, limit: Duration) -> Option<(i32, String)> {
    let deadline = Instant::now() + limit;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(if diagnostic {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(if diagnostic {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()
        .ok()?;
    let mut pipe: Box<dyn Read + Send> = if diagnostic {
        Box::new(child.stderr.take()?)
    } else {
        Box::new(child.stdout.take()?)
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut text = String::new();
        if matches!(
            (&mut pipe).take(65537).read_to_string(&mut text),
            Ok(0..=65536)
        ) {
            let _ = tx.send(text);
        }
    });
    let code = wait_for(child, deadline.saturating_duration_since(Instant::now()))?;
    let text = rx
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok()?;
    Some((code, text))
}

fn probe(ctl: &Path) -> Option<bool> {
    let (code, text) = probe_output(
        Command::new(ctl).arg("--version"),
        false,
        Duration::from_secs(3),
    )?;
    seccomp(Some(code), &text)
}

fn seccomp(code: Option<i32>, version: &str) -> Option<bool> {
    if code != Some(0) {
        return None;
    }
    let has = |flag| version.split_whitespace().any(|f| f == flag);
    match (has("+SECCOMP"), has("-SECCOMP")) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// Only trust systemd-run's own diagnostic. A module can write arbitrary
/// stderr under --pipe, so try the property with a fixed no-op first.
/// The real module, including a one-shot with side effects, starts only once.
fn property_probe(run: &Path) -> Option<bool> {
    let (code, text) = probe_output(
        Command::new(run).env_clear().env("LC_ALL", "C").args([
            "--quiet",
            "--wait",
            "--collect",
            "-p",
            "SystemCallFilter=@system-service",
            "--",
            "/usr/bin/true",
        ]),
        true,
        Duration::from_secs(1),
    )?;
    match code {
        0 => Some(true),
        1 if text.trim() == "Failed to start transient service unit: Cannot set property SystemCallFilter, or unknown property." => Some(false),
        _ => None,
    }
}
impl Executor for Systemd {
    fn command(&self, plan: &Plan) -> Command {
        let mut command = Command::new(&self.run);
        command
            .args(sandbox(plan, self.seccomp()))
            .arg("--")
            .args(&plan.argv);
        command.env_clear();
        command
    }
    fn kill(&self, unit: Option<&str>) {
        let pattern = unit.map_or_else(|| "archr-mod-*".to_owned(), |u| format!("{u}.service"));
        let child = Command::new(&self.ctl)
            .args(["kill", "--signal=SIGKILL", "--", &pattern])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(child) = child {
            wait_for(child, Duration::from_secs(2));
        }
    }
}

/// The `systemd-run` arguments for `plan`, before `--`. Without `seccomp`
/// systemd refuses the properties built on it (the system call filter and
/// the socket families), so they are left out; the rest stays.
pub fn sandbox(plan: &Plan, seccomp: bool) -> Vec<String> {
    let mut args: Vec<String> = [
        "--pipe",
        "--quiet",
        "--collect",
        "--service-type=exec",
        "-p NoNewPrivileges=yes",
        "-p CapabilityBoundingSet=",
        "-p AmbientCapabilities=",
        "-p ProtectSystem=strict",
        "-p ProtectHome=yes",
        "-p PrivateTmp=yes",
        "-p PrivateDevices=yes",
        "-p ProtectKernelTunables=yes",
        "-p ProtectKernelModules=yes",
        "-p ProtectKernelLogs=yes",
        "-p ProtectControlGroups=yes",
        "-p ProtectClock=yes",
        "-p ProtectHostname=yes",
        // Other uids' processes are hidden: with a uid per module, the
        // other modules' too. systemd 255 has no PrivatePIDs= (257).
        "-p ProtectProc=invisible",
        // Every uid but root and the module's own is `nobody` inside.
        "-p PrivateUsers=yes",
        "-p RestrictSUIDSGID=yes",
        "-p LockPersonality=yes",
        "-p RestrictNamespaces=yes",
        "-p TemporaryFileSystem=/storage:ro",
        // The system bus is AF_UNIX too: no module talks to the services.
        "-p InaccessiblePaths=-/run/dbus",
        // userdbd's varlink sockets; the module's own record stays readable
        // in /run/userdb, which nss-systemd reads directly without them.
        "-p InaccessiblePaths=-/run/systemd/userdb",
        "-p MemorySwapMax=0",
        "-p CPUWeight=20",
        "-p Nice=10",
        "-p IOWeight=20",
    ]
    .iter()
    .flat_map(|a| a.split_once(' ').map_or(vec![*a], |(f, v)| vec![f, v]))
    .map(str::to_owned)
    .collect();
    if seccomp {
        args.extend(
            [
                "SystemCallFilter=@system-service",
                "SystemCallArchitectures=native",
            ]
            .into_iter()
            .flat_map(|p| ["-p".to_owned(), p.to_owned()]),
        );
    }
    args.push(format!("--unit={}", plan.unit));
    args.extend(["-p".into(), format!("User={}", plan.uid)]);
    args.extend(["-p".into(), format!("Group={}", plan.uid)]);
    args.extend(plan.env.iter().map(|(k, v)| format!("--setenv={k}={v}")));
    let mut property = |value: String| args.extend(["-p".to_owned(), value]);
    property(format!("BindReadOnlyPaths={}", plan.dir.display()));
    property(format!("BindPaths={}", plan.data.display()));
    property(format!("BindReadOnlyPaths={}", plan.settings.display()));
    // "-": a path that does not exist is skipped, not an error.
    property(format!("BindReadOnlyPaths=-{}", plan.secrets.display()));
    for path in &plan.read {
        property(format!("BindReadOnlyPaths=-{}", path.display()));
    }
    // After the read-only ROMs: this one folder inside them is writable.
    if let Some(roms) = &plan.roms {
        property(format!("BindPaths={}", roms.display()));
    }
    for hidden in HIDDEN {
        if plan
            .read
            .iter()
            .any(|path| Path::new(hidden).starts_with(path))
        {
            property(format!("InaccessiblePaths=-{hidden}"));
        }
    }
    if plan.net {
        // The internet, not netlink or raw packets, and not the services
        // listening on this device (RetroArch's command port, sshd...).
        if seccomp {
            property("RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6".into());
        }
        property("IPAddressDeny=localhost".into());
        for stub in loopback_dns(&plan.resolv) {
            property(format!("IPAddressAllow={stub}"));
        }
    } else {
        property("PrivateNetwork=yes".into());
        if seccomp {
            property("RestrictAddressFamilies=AF_UNIX".into());
        }
    }
    property(format!("MemoryMax={}M", plan.memory_mb));
    property(format!("TasksMax={}", plan.tasks.max(16)));
    property(format!("WorkingDirectory={}", plan.dir.display()));
    args
}

/// The loopback name servers of a resolv.conf a `net` module may still
/// reach: systemd-resolved's stubs only, which serve nothing but DNS. Any
/// other loopback server (127.0.0.1, ::1) shares its address with other
/// services, so it stays denied and the module has no DNS there.
pub fn loopback_dns(resolv: &str) -> Vec<&'static str> {
    const STUBS: [&str; 2] = ["127.0.0.53", "127.0.0.54"];
    let servers: Vec<&str> = resolv
        .lines()
        .filter_map(|l| l.trim().strip_prefix("nameserver"))
        .map(str::trim)
        .collect();
    for server in &servers {
        let loopback = server
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
        if loopback && !STUBS.contains(server) {
            log::warn!("Modules with net cannot use the name server {server}");
        }
    }
    STUBS
        .into_iter()
        .filter(|stub| servers.contains(stub))
        .collect()
}

/// The module's user and group as nss-systemd drop-ins (`/run/userdb`):
/// systemd 255 refuses a numeric `User=` that no user database knows.
pub fn user(userdb: &Path, uid: u32) -> io::Result<()> {
    let name = format!("archr-mod-{uid}");
    let user = serde_json::json!({"userName": name, "uid": uid, "gid": uid,
        "disposition": "system", "homeDirectory": "/", "shell": "/usr/bin/nologin", "locked": true});
    let group = serde_json::json!({"groupName": name, "gid": uid, "disposition": "system"});
    for (file, record) in [
        (format!("{uid}.user"), &user),
        (format!("{name}.user"), &user),
        (format!("{uid}.group"), &group),
        (format!("{name}.group"), &group),
    ] {
        let path = userdb.join(file);
        if !path.is_file() {
            archr_io::atomic_publish(&path, false, |file| {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(0o644))?;
                file.write_all(record.to_string().as_bytes())
            })?;
        }
    }
    Ok(())
}

/// No sandbox: the plain process, in its own process group. Only for tests
/// and `--modules-dir` on a development PC.
#[derive(Default)]
pub struct Direct {
    groups: Mutex<Vec<(String, u32)>>,
}
impl Executor for Direct {
    fn command(&self, plan: &Plan) -> Command {
        let mut command = Command::new(&plan.argv[0]);
        command
            .args(&plan.argv[1..])
            .current_dir(&plan.dir)
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .envs(plan.env.iter().map(|(k, v)| (k, v)));
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        command
    }
    fn kill(&self, unit: Option<&str>) {
        let mut groups = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        groups.retain(|(name, pid)| {
            let hit = unit.is_none_or(|u| u == name);
            if hit {
                // SAFETY: signalling a process group we created.
                unsafe { libc::kill(-(*pid as i32), libc::SIGKILL) };
            }
            !hit
        });
    }
}
impl Direct {
    fn track(&self, unit: &str, pid: u32) {
        let mut groups = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        groups.retain(|(name, _)| name != unit);
        groups.push((unit.to_owned(), pid));
    }
}

/// Starts `plan`: the child, its stdin, and a thread that hands each stdout
/// line to `line` (`None` once at the end; a line too long ends the reading).
pub fn spawn(
    exec: &dyn Executor,
    direct: Option<&Direct>,
    plan: &Plan,
    line: impl Fn(Option<Result<String, ()>>) + Send + 'static,
) -> std::io::Result<(Child, ChildStdin)> {
    let mut child = exec
        .command(plan)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(direct) = direct {
        direct.track(&plan.unit, child.id());
    }
    let stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let id = plan.id.clone();
    thread::spawn(move || {
        // The first lines and, at the end, the last ones (a crash's panic)
        // reach the launcher's log; what lies between is only counted.
        let mut reader = BufReader::new(stderr);
        let (mut count, mut tail) = (0usize, std::collections::VecDeque::new());
        loop {
            let mut bytes = Vec::new();
            match (&mut reader).take(4096).read_until(b'\n', &mut bytes) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let text: String = String::from_utf8_lossy(&bytes)
                .trim_end()
                .chars()
                .take(200)
                .collect();
            if count < STDERR_LINES {
                log::warn!("Module {id}: {text}");
            } else {
                tail.push_back(text);
                if tail.len() > STDERR_LINES {
                    tail.pop_front();
                }
            }
            count += 1;
        }
        let skipped = count.saturating_sub(STDERR_LINES + tail.len());
        if skipped > 0 {
            log::warn!("Module {id}: ({skipped} lines)");
        }
        for text in tail {
            log::warn!("Module {id}: {text}");
        }
    });
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut bytes = Vec::new();
            match (&mut reader)
                .take(LINE as u64 + 1)
                .read_until(b'\n', &mut bytes)
            {
                Ok(0) | Err(_) => break,
                Ok(_) if bytes.len() > LINE => {
                    line(Some(Err(())));
                    break;
                }
                Ok(_) => line(Some(String::from_utf8(bytes).map_err(|_| ()))),
            }
        }
        line(None);
    });
    Ok((child, stdin))
}

/// A writer thread per process: a module that stops reading never blocks
/// the host. `false` from `send` means the queue is full or closed.
pub fn writer(mut stdin: ChildStdin) -> mpsc::SyncSender<String> {
    let (tx, rx) = mpsc::sync_channel::<String>(64);
    thread::spawn(move || {
        for message in rx {
            if stdin
                .write_all(message.as_bytes())
                .and_then(|()| stdin.write_all(b"\n"))
                .and_then(|()| stdin.flush())
                .is_err()
            {
                break;
            }
        }
    });
    tx
}

/// Reaps `child`, killing it after `limit`; its exit code if it exited.
pub fn wait_for(mut child: Child, limit: Duration) -> Option<i32> {
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sandbox_hides_storage_and_binds_only_what_was_granted() {
        let plan = Plan {
            unit: "archr-mod-x".into(),
            id: "x".into(),
            dir: "/storage/.config/archr-launcher/modules/x".into(),
            data: "/storage/.config/archr-launcher/module-data/x".into(),
            settings: "/storage/.config/archr-launcher/module-settings/x.json".into(),
            secrets: "/storage/.config/archr-launcher/module-settings/x.secret.json".into(),
            uid: 60642,
            read: vec!["/storage/roms".into()],
            memory_mb: 24,
            env: vec![("HOME".into(), "/data".into())],
            ..Plan::default()
        };
        let args = sandbox(&plan, true).join(" ");
        for expected in [
            "--pipe",
            "--unit=archr-mod-x",
            "-p User=60642",
            "-p Group=60642",
            "-p PrivateUsers=yes",
            "-p ProtectProc=invisible",
            "-p TemporaryFileSystem=/storage:ro",
            "-p BindReadOnlyPaths=/storage/.config/archr-launcher/modules/x",
            "-p BindPaths=/storage/.config/archr-launcher/module-data/x",
            "-p BindReadOnlyPaths=-/storage/roms",
            "-p BindReadOnlyPaths=-/storage/.config/archr-launcher/module-settings/x.secret.json",
            "-p InaccessiblePaths=-/storage/roms/backup",
            "-p InaccessiblePaths=-/storage/roms/backups",
            "-p PrivateNetwork=yes",
            "-p MemoryMax=24M",
            "--setenv=HOME=/data",
        ] {
            assert!(args.contains(expected), "{expected} in {args}");
        }
        assert!(!args.contains("archr-mod "), "no shared user: {args}");
        // Without roms_folder nothing under the ROMs is writable.
        assert!(!args.contains("BindPaths=/storage/roms"), "{args}");
        let own = sandbox(
            &Plan {
                roms: Some("/storage/roms/x".into()),
                ..plan.clone()
            },
            true,
        );
        let at = |p: &str| {
            own.iter()
                .position(|a| a == p)
                .unwrap_or_else(|| panic!("{p}"))
        };
        // Its own folder writable, bound after the read-only ROMs; the rest
        // of them stays read-only.
        assert!(at("BindPaths=/storage/roms/x") > at("BindReadOnlyPaths=-/storage/roms"));
        let writable: Vec<&String> = own
            .iter()
            .filter(|a| a.starts_with("BindPaths=/storage/roms"))
            .collect();
        assert_eq!(writable, ["BindPaths=/storage/roms/x"]);
        assert!(args.contains("-p TasksMax=16"), "the least: {args}");
        let app = sandbox(
            &Plan {
                tasks: 32,
                ..plan.clone()
            },
            true,
        )
        .join(" ");
        assert!(app.contains("-p TasksMax=32"), "an app's: {app}");
        let online = sandbox(
            &Plan {
                net: true,
                ..plan.clone()
            },
            true,
        )
        .join(" ");
        assert!(!online.contains("PrivateNetwork"));
        assert!(online.contains("-p RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6"));
        assert!(args.contains("-p InaccessiblePaths=-/run/dbus"));
        assert!(args.contains("-p InaccessiblePaths=-/run/systemd/userdb"));
        assert!(online.contains("-p IPAddressDeny=localhost"));
        assert!(
            !online.contains("IPAddressAllow"),
            "no loopback DNS: {online}"
        );
        assert!(!args.contains("IPAddressDeny"), "PrivateNetwork covers it");
        let stub = sandbox(
            &Plan {
                net: true,
                resolv: "# resolved\nnameserver 127.0.0.53\noptions edns0\n".into(),
                ..plan.clone()
            },
            true,
        )
        .join(" ");
        assert!(stub.contains("-p IPAddressAllow=127.0.0.53"), "{stub}");
        // Only the folders above a hidden one hide it.
        let bios = sandbox(
            &Plan {
                read: vec!["/storage/roms/bios".into()],
                ..plan
            },
            true,
        )
        .join(" ");
        assert!(!bios.contains("InaccessiblePaths=-/storage"), "{bios}");
    }

    #[test]
    fn without_seccomp_only_the_properties_built_on_it_are_left_out() {
        let plan = Plan {
            unit: "archr-mod-x".into(),
            uid: 60642,
            memory_mb: 24,
            ..Plan::default()
        };
        let seccomp = [
            "SystemCallFilter=",
            "SystemCallArchitectures=",
            "RestrictAddressFamilies=",
        ];
        for net in [false, true] {
            let plan = Plan {
                net,
                ..plan.clone()
            };
            let (with, without) = (sandbox(&plan, true), sandbox(&plan, false));
            let (shown, hidden) = (with.join(" "), without.join(" "));
            for property in seccomp {
                assert!(shown.contains(property), "{property} in {shown}");
                assert!(!hidden.contains(property), "no {property} in {hidden}");
            }
            // The same arguments, in the same order, minus those "-p" pairs.
            let rest: Vec<&String> = with
                .iter()
                .enumerate()
                .filter(|(n, arg)| {
                    let property = |a: &String| seccomp.iter().any(|s| a.starts_with(s));
                    !property(arg) && !(*arg == "-p" && with.get(n + 1).is_some_and(property))
                })
                .map(|(_, arg)| arg)
                .collect();
            assert_eq!(
                rest,
                without.iter().collect::<Vec<_>>(),
                "everything else stays"
            );
        }
        let built = "systemd 255 (255.8)\n+PAM -AUDIT -SELINUX +SECCOMP +GCRYPT -GNUTLS\n";
        assert_eq!(super::seccomp(Some(0), built), Some(true));
        let device =
            "systemd 255 (255.8)\n-PAM -AUDIT -SELINUX -APPARMOR -IMA -SMACK -SECCOMP +GCRYPT\n";
        assert_eq!(super::seccomp(Some(0), device), Some(false));
        assert_eq!(super::seccomp(Some(1), device), None);
        assert_eq!(super::seccomp(None, device), None);
        assert_eq!(super::seccomp(Some(0), ""), None);
    }

    /// A timeout, failure or ambiguous output must not poison the next start.
    #[test]
    fn the_seccomp_probe_needs_a_clean_answer() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let ctl = |name: &str, body: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            Systemd::new("/nonexistent".into(), path)
        };
        let none = "echo 'systemd 255' && echo '-PAM -SECCOMP +GCRYPT'";
        assert!(!ctl("none", none).seccomp());
        assert!(ctl("built", "echo '+PAM +SECCOMP'").seccomp());
        for body in [
            format!("{none}; exit 2"),
            "echo systemd".into(),
            "echo '+SECCOMP -SECCOMP'".into(),
        ] {
            let failed = ctl("failed", &body);
            assert!(failed.seccomp());
            assert_eq!(failed.seccomp.get(), None);
        }
        assert!(!ctl("busy", &format!("sleep 2; {none}")).seccomp());
        let slow = ctl("slow", &format!("sleep 6; {none}"));
        let started = Instant::now();
        assert!(slow.seccomp());
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(slow.seccomp.get(), None);
        ctl("slow", none);
        assert!(!slow.seccomp());
        ctl("slow", "exit 1");
        assert!(!slow.seccomp(), "cache a clean answer");
        assert!(Systemd::new("/x".into(), "/nonexistent".into()).seccomp());
    }

    #[test]
    fn seccomp_unknown_checks_the_property_without_starting_a_module_twice() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path().join("systemd-run");
        let plan = Plan {
            argv: vec!["/untrusted-program".into()],
            ..Plan::default()
        };
        for (reason, filtered) in [
            (
                "Cannot set property SystemCallFilter, or unknown property.",
                false,
            ),
            ("Cannot set property User, or unknown property.", true),
            ("Permission denied", true),
        ] {
            std::fs::write(&run, format!("#!/bin/sh\ncase \"$*\" in *untrusted*) exit 2;; esac\necho 'Failed to start transient service unit: {reason}' >&2\nexit 1\n")).unwrap();
            std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
            let systemd = Systemd::new(run.clone(), "/nonexistent".into());
            let cmd = systemd.command(&plan);
            assert_eq!(
                cmd.get_args()
                    .any(|s| s == "SystemCallFilter=@system-service"),
                filtered
            );
            assert_eq!(
                systemd.seccomp.get().copied(),
                if filtered { None } else { Some(false) }
            );
            assert!(cmd.get_args().any(|s| s == "NoNewPrivileges=yes"));
        }
    }

    #[test]
    fn only_resolved_stubs_are_reachable_loopback_dns() {
        assert_eq!(
            loopback_dns("nameserver 192.168.0.1\nnameserver 1.1.1.1\n"),
            Vec::<&str>::new()
        );
        assert_eq!(loopback_dns("nameserver 127.0.0.53\n"), ["127.0.0.53"]);
        assert_eq!(
            loopback_dns("  nameserver   127.0.0.54  \n"),
            ["127.0.0.54"]
        );
        assert!(loopback_dns("nameserver 127.0.0.1\nnameserver ::1\n").is_empty());
        assert!(loopback_dns("# nameserver 127.0.0.53\n").is_empty());
    }

    #[test]
    fn user_records_name_the_uid_for_systemd() {
        let dir = tempfile::tempdir().unwrap();
        user(dir.path(), 60642).unwrap();
        for file in ["60642.user", "archr-mod-60642.user"] {
            let record: serde_json::Value =
                serde_json::from_slice(&std::fs::read(dir.path().join(file)).unwrap()).unwrap();
            assert_eq!(record["uid"], 60642);
            assert_eq!(record["userName"], "archr-mod-60642");
        }
        let group = std::fs::read_to_string(dir.path().join("60642.group")).unwrap();
        assert!(group.contains("\"gid\":60642"), "{group}");
    }
}
