//! System readers shared by the launcher's information cards and the
//! player's diagnostics: every reader takes the root, so the tests build
//! a fake `/sys` in a temp dir.
use archr_ui::sysinfo::{
    backlight_level, backlight_percent, battery_volts, cpu_mhz, cpu_temp_c, default_interface,
    filesystem_free, filesystem_usage,
};
use std::{fs, path::Path};

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn free_space_of_tmp_is_some() {
    let (free, total) = filesystem_free(Path::new("/tmp")).unwrap();
    assert!(total > 0 && free <= total);
    let (used, total_used) = filesystem_usage(Path::new("/tmp")).unwrap();
    assert_eq!(total, total_used);
    assert!(used <= total);
    assert_eq!(filesystem_free(Path::new("/no/such/place")), None);
}

#[test]
fn cpu_mhz_from_khz() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(cpu_mhz(root.path()), None);
    put(
        root.path(),
        "sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq",
        "1296000\n",
    );
    assert_eq!(cpu_mhz(root.path()), Some(1296));
}

#[test]
fn temp_over_200_is_none() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(cpu_temp_c(root.path()), None);
    put(
        root.path(),
        "sys/class/thermal/thermal_zone0/temp",
        "47500\n",
    );
    assert_eq!(cpu_temp_c(root.path()), Some(47.5));
    put(
        root.path(),
        "sys/class/thermal/thermal_zone0/temp",
        "200001\n",
    );
    assert_eq!(cpu_temp_c(root.path()), None);
}

#[test]
fn backlight_percent_rounds() {
    let root = tempfile::tempdir().unwrap();
    put(
        root.path(),
        "sys/class/backlight/panel/max_brightness",
        "255\n",
    );
    put(root.path(), "sys/class/backlight/panel/brightness", "128\n");
    assert_eq!(backlight_percent(root.path()), Some(50));
    put(root.path(), "sys/class/backlight/panel/brightness", "255\n");
    assert_eq!(backlight_percent(root.path()), Some(100));
    put(
        root.path(),
        "sys/class/backlight/panel/max_brightness",
        "0\n",
    );
    assert_eq!(backlight_percent(root.path()), None);
}

/// archr-levels' curve backwards: 129 of 255 is the level 73 its
/// `brightness 73` set; the ends are 5 and 100.
#[test]
fn backlight_level_is_archr_levels_scale() {
    let root = tempfile::tempdir().unwrap();
    put(
        root.path(),
        "sys/class/backlight/panel/max_brightness",
        "255\n",
    );
    // At the bottom one raw step holds several levels (13 is 5 to 9).
    for (raw, level) in [(129, 73), (255, 100), (12, 5), (0, 5), (204, 90)] {
        put(
            root.path(),
            "sys/class/backlight/panel/brightness",
            &format!("{raw}\n"),
        );
        assert_eq!(backlight_level(root.path()), Some(level), "raw {raw}");
    }
}

#[test]
fn no_backlight_is_none() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(backlight_percent(root.path()), None);
    assert_eq!(backlight_level(root.path()), None);
    fs::create_dir_all(root.path().join("sys/class/backlight")).unwrap();
    assert_eq!(backlight_percent(root.path()), None);
}

#[test]
fn battery_volts_from_microvolts() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(battery_volts(root.path()), None);
    put(
        root.path(),
        "sys/class/power_supply/battery/capacity",
        "80\n",
    );
    assert_eq!(battery_volts(root.path()), None);
    put(
        root.path(),
        "sys/class/power_supply/battery/voltage_now",
        "4100000\n",
    );
    assert_eq!(battery_volts(root.path()), Some(4.1));
}

#[test]
fn default_interface_needs_up_and_gateway_flags() {
    assert_eq!(
        default_interface("usb0 00000000 0100007F 0000\nwlan0 00000000 0103A8C0 0003"),
        "wlan0"
    );
    assert_eq!(default_interface("eth0 00000000 0103A8C0 0003"), "eth0");
    assert_eq!(default_interface("eth0 00000000 0103A8C0 0001"), "");
}
