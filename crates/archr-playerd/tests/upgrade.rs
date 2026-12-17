//! After an update the daemon running is the old file: it notices
//! (/proc/self/exe reads "... (deleted)") and exits with EXIT_UPGRADED
//! once idle; its unit restarts it on that code, the new file.
use archr_playerd::upgrade::{replaced, EXIT_UPGRADED};

#[test]
fn a_deleted_exe_is_a_replaced_daemon() {
    assert!(replaced("/usr/bin/archr-playerd (deleted)"));
    assert!(!replaced("/usr/bin/archr-playerd"));
    assert!(!replaced(""));
}

#[test]
fn the_unit_restarts_the_daemon_on_its_upgrade_exit() {
    let unit = include_str!("../../../session/archr-playerd.service");
    let code = EXIT_UPGRADED.to_string();
    let has = |key: &str| {
        unit.lines()
            .filter_map(|l| l.trim().strip_prefix(key))
            .any(|v| v.split_whitespace().any(|c| c == code))
    };
    assert!(has("RestartForceExitStatus="), "{unit}");
    assert!(has("SuccessExitStatus="), "not a failure: {unit}");
}
