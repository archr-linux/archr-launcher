//! Ports-compat: the notice before a port opens in compatibility mode shows
//! the first time, and again after the port changed; archr-compat-debian
//! would-use says whether the port runs there.
use archr_launcher::{compat_notice, paths::Paths};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    time::{Duration, SystemTime},
};

#[test]
fn shows_only_for_a_compat_port_not_seen_as_it_is_now() {
    use compat_notice::should_show;
    let now = Some("12:100.0");
    assert!(should_show(true, None, now), "the first time");
    assert!(!should_show(true, Some("12:100.0"), now), "seen as it is");
    assert!(should_show(true, Some("10:90.0"), now), "updated since");
    assert!(!should_show(false, None, now), "runs natively, or off");
    assert!(!should_show(false, Some("10:90.0"), now));
    assert!(!should_show(true, None, None), "no script to read");
}

#[test]
fn the_fingerprint_follows_the_scripts_content_and_time() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("Port.sh");
    assert_eq!(compat_notice::fingerprint(&script), None);
    fs::write(&script, "#!/bin/bash\n./game\n").unwrap();
    let first = compat_notice::fingerprint(&script).unwrap();
    assert_eq!(compat_notice::fingerprint(&script).unwrap(), first);
    // Same size, another time: PortMaster rewrote it.
    let file = fs::File::options().write(true).open(&script).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    let touched = compat_notice::fingerprint(&script).unwrap();
    assert_ne!(touched, first);
    fs::write(&script, "#!/bin/bash\n./game --new\n").unwrap();
    assert_ne!(compat_notice::fingerprint(&script).unwrap(), touched);
}

#[test]
fn what_was_seen_is_kept_per_port_and_forgets_removed_ports() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("store/compat-notice");
    let (a, b) = (dir.path().join("A b.sh"), dir.path().join("B.sh"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    assert_eq!(compat_notice::seen(&file, &a), None);
    compat_notice::remember(&file, &a, "1:1.0").unwrap();
    compat_notice::remember(&file, &b, "2:2.0").unwrap();
    assert_eq!(compat_notice::seen(&file, &a).as_deref(), Some("1:1.0"));
    assert_eq!(compat_notice::seen(&file, &b).as_deref(), Some("2:2.0"));
    compat_notice::remember(&file, &a, "3:3.0").unwrap();
    assert_eq!(compat_notice::seen(&file, &a).as_deref(), Some("3:3.0"));
    assert_eq!(compat_notice::seen(&file, &b).as_deref(), Some("2:2.0"));
    // A port deleted since leaves the file at the next write.
    fs::remove_file(&b).unwrap();
    compat_notice::remember(&file, &a, "4:4.0").unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
}

fn tool(root: &Path, body: &str) {
    let bin = root.join("usr/bin");
    fs::create_dir_all(&bin).unwrap();
    let path = bin.join("archr-compat-debian");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn the_tool_says_whether_a_port_runs_in_compatibility() {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::new(Some(root.path().to_path_buf()));
    let script = root.path().join("roms/ports/Apt.sh");
    assert!(
        !compat_notice::runs_in_compat(&paths, &script),
        "no tool: no compatibility mode"
    );
    let log = root.path().join("args");
    tool(
        root.path(),
        &format!(
            "echo \"$@\" >'{}'\n[ \"$1\" = would-use ] && exit 0\nexit 2",
            log.display()
        ),
    );
    assert!(compat_notice::runs_in_compat(&paths, &script));
    assert_eq!(
        fs::read_to_string(&log).unwrap().trim(),
        format!("would-use {}", script.display())
    );
    tool(root.path(), "exit 1");
    assert!(!compat_notice::runs_in_compat(&paths, &script), "native");
    // An older tool without would-use prints its usage and exits 2.
    tool(root.path(), "echo usage >&2; exit 2");
    assert!(!compat_notice::runs_in_compat(&paths, &script));
}
