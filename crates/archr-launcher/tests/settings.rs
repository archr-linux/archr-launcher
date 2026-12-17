use archr_launcher::{paths::Paths, settings::Backend};
use archr_ui::settings::Id;
use std::{fs, os::unix::fs::PermissionsExt};
use tempfile::{tempdir, TempDir};
// The shared process runner retries ETXTBSY from parallel fixture scripts.
fn fixture() -> (TempDir, Backend) {
    let dir = tempdir().unwrap();
    let paths = Paths::new(Some(dir.path().to_owned()));
    fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
    fs::create_dir_all(paths.lock.parent().unwrap()).unwrap();
    fs::create_dir_all(paths.at("/usr/bin")).unwrap();
    fs::create_dir_all(paths.at("/sys/power")).unwrap();
    fs::write(paths.at("/sys/power/state"), "freeze mem disk").unwrap();
    fs::write(&paths.config, "system.suspendmode=off\naudio.volume=60\n").unwrap();
    let backend = Backend::new(paths);
    (dir, backend)
}
fn script(dir: &TempDir, name: &str, body: &str) {
    let path = dir.path().join("usr/bin").join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
#[test]
fn scripts_are_single_owners_and_runtime_only_operations_publish_after_success() {
    let (dir, backend) = fixture();
    script(&dir, "suspendmode", "case \"$(/bin/cat \"$ARCHR_LAUNCHER_ROOT/storage/.config/system/configs/system.cfg\")\" in *system.suspendmode=off*) printf 'system.suspendmode=mem\n' > \"$ARCHR_LAUNCHER_ROOT/storage/.config/system/configs/system.cfg\";; *) exit 23;; esac");
    assert_eq!(backend.apply(Id::Suspend, "mem").unwrap(), "mem");
    assert!(
        fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg"))
            .unwrap()
            .contains("system.suspend.auto=0")
    );
    // archr-levels owns both levels and saves them itself, once they settle.
    script(
        &dir,
        "archr-levels",
        "[ \"$*\" = 'volume 66 seq' ] && echo 66 1",
    );
    assert_eq!(backend.apply(Id::Volume, "66").unwrap(), "66");
    script(
        &dir,
        "archr-levels",
        "[ \"$*\" = 'brightness 75 seq' ] && echo 75 2",
    );
    assert_eq!(backend.apply(Id::Brightness, "75").unwrap(), "75");
    let cfg =
        fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg")).unwrap();
    assert!(!cfg.contains("audio.volume") && !cfg.contains("display.brightness"));
}
#[test]
fn failure_reports_status_and_stderr_without_publishing_value() {
    let (dir, backend) = fixture();
    script(&dir, "archr-levels", "echo 'sink unavailable' >&2; exit 7");
    let error = backend.apply(Id::Volume, "65").unwrap_err();
    assert!(
        error.contains('7') && error.contains("sink unavailable"),
        "{error}"
    );
    assert!(
        fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg"))
            .unwrap()
            .contains("audio.volume=60")
    );
}
#[test]
fn invalid_values_never_reach_scripts_or_config() {
    let (_dir, backend) = fixture();
    for (id, value) in [
        (Id::Volume, "101"),
        (Id::Brightness, "0"),
        (Id::Gpu, "bad"),
        (Id::Governor, "bad; reboot"),
        (Id::Language, "xx"),
        (Id::Timezone, "../../etc/passwd"),
    ] {
        assert!(backend.apply(id, value).is_err());
    }
}
#[test]
fn load_parses_comma_timezones_and_includes_current_suspend_mode() {
    let (dir, backend) = fixture();
    script(
        &dir,
        "timeinfo",
        "printf 'Europe/London,\\nAmerica/Sao_Paulo,\\n'",
    );
    script(&dir, "set-audio", "printf 'Speakers\\nHeadphones\\n'");
    let state = backend.load().unwrap();
    assert!(state.options[&Id::Timezone].contains(&"Europe/London".into()));
    assert!(state.options[&Id::Timezone].contains(&"UTC".into()));
    assert!(state.options[&Id::Suspend].contains(&"off".into()));
}

#[test]
fn kernel_sleep_states_are_left_out_where_the_quirk_says_they_hang() {
    let (dir, backend) = fixture();
    // Elsewhere the kernel's states are offered.
    let state = backend.load().unwrap();
    assert_eq!(
        state.options[&Id::Suspend],
        ["default", "freeze", "mem", "off"].map(String::from)
    );
    // The RK3326 quirk: only the alternative sleep, even with mem saved.
    let profile = dir.path().join("storage/.config/profile.d");
    fs::create_dir_all(&profile).unwrap();
    fs::write(
        profile.join("030-suspend-kernel"),
        "DEVICE_SUSPEND_KERNEL=\"false\"\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("storage/.config/system/configs/system.cfg"),
        "system.suspendmode=mem\n",
    )
    .unwrap();
    let state = backend.load().unwrap();
    assert_eq!(
        state.options[&Id::Suspend],
        ["default", "off"].map(String::from)
    );
}

#[test]
fn the_experimental_real_sleep_is_saved_and_the_quirk_decides_the_modes() {
    let (dir, backend) = fixture();
    let profile = dir.path().join("storage/.config/profile.d");
    fs::create_dir_all(&profile).unwrap();
    let quirk = |kernel: &str| {
        fs::write(
            profile.join("030-suspend-kernel"),
            format!("DEVICE_SUSPEND_KERNEL=\"{kernel}\"\n"),
        )
        .unwrap()
    };
    quirk("false");
    assert_eq!(backend.load().unwrap().value(Id::SuspendKernel), "0");
    assert!(backend.apply(Id::SuspendKernel, "2").is_err());
    assert_eq!(backend.apply(Id::SuspendKernel, "1").unwrap(), "1");
    let cfg = fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg"));
    let cfg = cfg.unwrap();
    assert!(cfg.contains("system.suspend.experimental=1"));
    assert!(cfg.contains("system.suspend.auto=0"));
    // The quirk, on, writes "true": the kernel's states are offered.
    quirk("true");
    let state = backend.load().unwrap();
    assert_eq!(state.value(Id::SuspendKernel), "1");
    assert_eq!(
        state.options[&Id::Suspend],
        ["default", "freeze", "mem", "off"].map(String::from)
    );
    assert_eq!(backend.apply(Id::SuspendKernel, "0").unwrap(), "0");
    quirk("false");
    assert_eq!(
        backend.load().unwrap().options[&Id::Suspend],
        ["default", "off"].map(String::from)
    );
}

#[test]
fn inactivity_keys_store_minutes_and_default_to_never() {
    let (_dir, backend) = fixture();
    let state = backend.load().unwrap();
    for (id, key) in [
        (Id::Idle, "idle.timeout"),
        (Id::IdleGame, "idle.timeout.game"),
    ] {
        assert_eq!(id.key(), key);
        assert_eq!(state.value(id), "0");
        assert_eq!(state.options[&id], ["0", "1", "2", "5", "10", "15", "30"]);
        for value in ["0", "1", "2", "5", "10", "15", "30"] {
            assert_eq!(backend.apply(id, value).unwrap(), value);
            assert_eq!(backend.load().unwrap().value(id), value);
        }
        assert!(backend.apply(id, "60").is_err());
    }
}

#[test]
fn level_holds_go_to_archr_levels_without_blocking_input() {
    use archr_launcher::{
        settings::Runtime,
        state::{Button, Outcome},
    };
    use archr_ui::settings::Page;
    use std::time::{Duration, Instant};
    let (dir, _) = fixture();
    script(&dir, "set-audio", "printf 'Speakers\\n'");
    script(&dir, "timeinfo", "printf 'UTC,\\n'");
    // archr-levels logs its calls; a hold answers 62 slowly, a read 64.
    let log = dir.path().join("levels.log");
    script(
        &dir,
        "archr-levels",
        &format!(
            "echo \"$*\" >>{}; counter=\"$ARCHR_LAUNCHER_ROOT/level-seq\"; n=$(/bin/cat \"$counter\" 2>/dev/null); n=$((${{n:-0}} + 1)); echo $n >\"$counter\"; case $2 in hold) /bin/sleep 0.2; echo 62 $n;; *) echo 64 $n;; esac",
            log.display()
        ),
    );
    let calls = || fs::read_to_string(&log).unwrap_or_default();
    let mut runtime = Runtime::new(Paths::new(Some(dir.path().to_owned())));
    runtime.open();
    let deadline = Instant::now() + Duration::from_secs(5);
    let settle = |runtime: &mut Runtime| {
        while runtime.busy() {
            runtime.poll();
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
    };
    while runtime.state.loading {
        runtime.poll();
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    std::fs::remove_file(&log).ok();
    runtime.state.open(Page::Sound);
    // A press starts a hold in archr-levels without blocking input.
    let began = Instant::now();
    assert_eq!(runtime.handle(Button::R), Outcome::None);
    assert!(began.elapsed() < Duration::from_millis(50));
    assert_eq!(runtime.state.pending, None);
    runtime.track_hold(true);
    assert!(runtime.mutations_pending());
    settle(&mut runtime);
    assert_eq!(runtime.state.value(Id::Volume), "62");
    // Repeats renew it and read the level back; letting go releases it.
    runtime.state.held = 1;
    runtime.handle(Button::R);
    settle(&mut runtime);
    assert_eq!(runtime.state.value(Id::Volume), "64");
    runtime.track_hold(false);
    settle(&mut runtime);
    assert!(!runtime.mutations_pending());
    assert_eq!(
        calls(),
        "volume hold up seq\nrenew\nvolume seq\nrelease\nvolume seq\n"
    );
    // A hold never outlives the page being closed.
    runtime.state.held = 0;
    runtime.handle(Button::L);
    runtime.close();
    runtime.track_hold(true);
    settle(&mut runtime);
    assert!(calls().ends_with("volume hold down seq\nrelease\nvolume seq\n"));
    assert!(!runtime.mutations_pending());
}

#[test]
fn load_uses_the_live_levels() {
    let (dir, backend) = fixture();
    script(
        &dir,
        "archr-levels",
        "case $1 in volume) echo 50 1;; brightness) echo 25 2;; *) exit 1;; esac",
    );
    let state = backend.load().unwrap();
    assert_eq!(state.value(Id::Volume), "50");
    assert_eq!(state.value(Id::Brightness), "25");
}

#[test]
fn load_normalizes_stored_sliders_and_rejects_nonregular_probes() {
    let (dir, backend) = fixture();
    let cfg = dir.path().join("storage/.config/system/configs/system.cfg");
    fs::write(&cfg, "audio.volume=32767\ndisplay.brightness=-500\n").unwrap();
    fs::create_dir_all(dir.path().join("proc")).unwrap();
    let fifo = std::ffi::CString::new(dir.path().join("proc/cpuinfo").to_str().unwrap()).unwrap();
    // SAFETY: a valid NUL-terminated fixture path, no retained pointer.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let began = std::time::Instant::now();
    let state = backend.load().unwrap();
    assert!(began.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(state.value(Id::Volume), "100");
    assert_eq!(state.value(Id::Brightness), "5");
}

#[test]
fn information_distinguishes_active_driver_and_detects_hardware_and_metrics() {
    use std::os::unix::fs::symlink;
    let (dir, backend) = fixture();
    let root = dir.path();
    for (path, value) in [
        (
            "proc/cpuinfo",
            "processor : 0\nmodel name : Example x86 CPU\n",
        ),
        ("proc/uptime", "7380.0 9000.0"),
        ("sys/class/thermal/thermal_zone0/temp", "43000"),
        ("sys/class/graphics/fb0/virtual_size", "640,480"),
        (
            "sys/devices/system/cpu/cpufreq/policy0/scaling_governor",
            "performance",
        ),
    ] {
        let p = root.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, value).unwrap();
    }
    let display = root.join("sys/class/drm/card0/device/driver");
    fs::create_dir_all(display.parent().unwrap()).unwrap();
    symlink("/drivers/rockchip-drm", display).unwrap();
    let driver = root.join("sys/class/drm/renderD128/device/driver");
    fs::create_dir_all(driver.parent().unwrap()).unwrap();
    symlink("/drivers/panfrost", &driver).unwrap();
    let info = backend.load().unwrap().info;
    assert!(info.cards[0]
        .detail
        .rows
        .iter()
        .any(|(key, value)| *key == "settings.uptime_label"
            && value == "settings.duration_hours|hours=2|minutes=3"));
    assert_eq!(info.cards.len(), 6);
    assert_eq!(info.cards[0].detail.heading, "Example x86 CPU");
    assert!(info.cards[0]
        .detail
        .rows
        .iter()
        .any(|(_, v)| v == "performance"));
    assert!(info.cards[0].lines.iter().any(|l| l.contains("43.0 °C")));
    assert!(info.cards[1]
        .detail
        .rows
        .iter()
        .any(|(_, v)| v == "panfrost"));
    assert!(info.cards[1]
        .detail
        .rows
        .iter()
        .any(|(_, v)| v == "libmali"));
    assert!(info.cards[1]
        .detail
        .rows
        .iter()
        .any(|(_, v)| v == "640 × 480"));
    fs::remove_file(driver).unwrap();
    assert!(backend.load().unwrap().info.cards[1]
        .detail
        .rows
        .iter()
        .any(|(k, v)| *k == "settings.active_driver" && v.is_empty()));
    assert!(!info
        .cards
        .iter()
        .flat_map(|c| &c.lines)
        .any(|l| l.contains("Cortex-A35") || l.contains("Mali-G31")));
}

#[test]
fn information_collects_detail_rows_and_core_deltas_without_commands() {
    let (dir, backend) = fixture();
    for (path, value) in [
        ("proc/cpuinfo", "processor : 0\nHardware : Rockchip RK3326\n"),
        ("proc/stat", "cpu 10 0 10 80 0 0 0 0\ncpu0 10 0 10 80 0 0 0 0\n"),
        ("proc/meminfo", "MemTotal: 1000000 kB\nMemAvailable: 750000 kB\nCached: 50000 kB\nSwapTotal: 100000 kB\nSwapFree: 90000 kB\n"),
        ("proc/uptime", "3540.0 0.0"),
        ("proc/swaps", "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n/dev/zram0                              partition\t1048572\t\t262143\t\t100\n/storage/.cache/swapfile                file\t\t524284\t\t0\t\t-2\n"),
        ("proc/net/route", "Iface Destination Gateway Flags\nwlan0 00000000 0103A8C0 0003\n"),
        ("etc/resolv.conf", "nameserver 1.1.1.1\n"),
        ("proc/sys/kernel/hostname", "archr-test"),
        ("sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq", "1008000"),
        ("sys/devices/system/cpu/cpufreq/policy0/scaling_min_freq", "408000"),
        ("sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq", "1512000"),
        ("sys/kernel/debug/clk/sclk_ddrc/clk_rate", "664000000"),
    ] {
        let p = dir.path().join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, value).unwrap();
    }
    let first = backend.load().unwrap().info;
    assert_eq!(first.cards[0].detail.rows[0].1, "@1008 MHz");
    fs::write(
        dir.path().join("proc/stat"),
        "cpu 20 0 20 100 0 0 0 0\ncpu0 20 0 20 100 0 0 0 0\n",
    )
    .unwrap();
    let second = backend.load().unwrap().info;
    assert_eq!(second.cards[0].detail.meters[0].percent, Some(50));
    assert_eq!(second.cards[2].percent, Some(25));
    assert!(second.cards[2]
        .detail
        .rows
        .iter()
        .any(|(k, v)| *k == "settings.frequency" && v == "@664 MHz"));
    assert!(second.cards[4]
        .detail
        .rows
        .iter()
        .any(|(_, v)| v == "1.1.1.1"));
    assert!(second.cards[4]
        .detail
        .rows
        .iter()
        .any(|(_, v)| v == "192.168.3.1"));
    assert!(second.cards[0].lines[0].contains("Rockchip RK3326"));
    // The compressed memory and RAM Plus, each on its own line.
    let memory = &second.cards[2].detail;
    let label = |key: &str| {
        memory
            .meters
            .iter()
            .find(|m| m.label == key)
            .map(|m| m.percent)
    };
    assert_eq!(label("settings.zram"), Some(Some(25)));
    assert_eq!(label("settings.ramplus"), Some(Some(0)));
    assert_eq!(label("settings.swap"), None);
}

#[test]
fn cpu_hotplug_preserves_core_identity_and_reappearing_core_has_no_delta() {
    let (dir, backend) = fixture();
    let path = dir.path().join("proc/stat");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        "cpu0 10 0 10 80
cpu2 90 0 10 100
",
    )
    .unwrap();
    backend.load().unwrap();
    fs::write(
        &path,
        "cpu2 140 0 10 150
",
    )
    .unwrap();
    let info = backend.load().unwrap().info;
    assert_eq!(info.cards[0].detail.meters[0].label, "CPU2");
    assert_eq!(info.cards[0].detail.meters[0].percent, Some(50));
    fs::write(
        &path,
        "cpu0 30 0 10 100
cpu2 190 0 10 200
",
    )
    .unwrap();
    let info = backend.load().unwrap().info;
    assert_eq!(info.cards[0].detail.meters[0].percent, None);
    assert_eq!(info.cards[0].detail.meters[1].percent, Some(50));
}
#[test]
fn arm64_identity_uses_compatible_and_cpu_part_without_hardware_field() {
    let (dir, backend) = fixture();
    for (path, value) in [
        (
            "proc/cpuinfo",
            "processor : 0
CPU part : 0xd03
",
        ),
        (
            "sys/firmware/devicetree/base/compatible",
            "board,example\0allwinner,sun50i-h616\0",
        ),
    ] {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }
    let info = backend.load().unwrap().info;
    assert!(info.cards[0].detail.heading.contains("SUN50I-H616"));
    assert!(info.cards[0].detail.subtitle.contains("Cortex-A53"));
    assert!(info.cards[0]
        .detail
        .subtitle
        .ends_with(&format!("|bits={}", usize::BITS)));
}

#[test]
fn rk3562_names_its_gpu() {
    let (dir, backend) = fixture();
    for (path, value) in [
        ("proc/cpuinfo", "processor : 0\nCPU part : 0xd03\n"),
        (
            "sys/firmware/devicetree/base/compatible",
            "aislpc,rg43v-pro\0rockchip,rk3562\0",
        ),
    ] {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }
    let info = backend.load().unwrap().info;
    assert!(info.cards.iter().any(|c| c
        .lines
        .iter()
        .chain([&c.detail.heading, &c.detail.subtitle])
        .chain(c.detail.rows.iter().map(|(_, v)| v))
        .any(|l| l.contains("Mali-G52 2EE"))));
}

#[test]
fn battery_formats_integer_current_and_capacity_without_a_restart_timer() {
    let (dir, backend) = fixture();
    for (name, value) in [
        ("capacity", "83"),
        ("status", "Discharging"),
        ("voltage_now", "4100000"),
        ("current_now", "650000"),
        ("charge_full_design", "3200000"),
    ] {
        let path = dir.path().join("sys/class/power_supply/battery").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }
    let info = backend.load().unwrap().info;
    let rows = &info.cards[5].detail.rows;
    for (key, expected) in [
        ("settings.voltage", "@4.10 V"),
        ("settings.current", "@650 mA"),
        ("settings.design_capacity", "@3200 mAh"),
    ] {
        assert!(rows.iter().any(|(k, v)| *k == key && v == expected));
    }
    assert!(!rows.iter().any(|(k, _)| *k == "settings.on_battery"));
}

#[test]
fn battery_falls_back_to_the_averaged_readings_of_the_rk817_gauge() {
    let (dir, backend) = fixture();
    for (name, value) in [
        ("capacity", "94"),
        ("status", "Discharging"),
        ("voltage_avg", "3999330"),
        ("current_avg", "-380000"),
    ] {
        let path = dir.path().join("sys/class/power_supply/battery").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }
    let info = backend.load().unwrap().info;
    let rows = &info.cards[5].detail.rows;
    for (key, expected) in [
        ("settings.voltage", "@4.00 V"),
        ("settings.current", "@-380 mA"),
    ] {
        assert!(
            rows.iter().any(|(k, v)| *k == key && v == expected),
            "{key}"
        );
    }
}

#[test]
fn stale_saved_audio_device_is_never_offered_and_one_sink_is_read_only() {
    use archr_ui::{settings::Page, state::Button};
    let (dir, backend) = fixture();
    fs::write(
        dir.path().join("storage/.config/system/configs/system.cfg"),
        "audio.device=headphone\n",
    )
    .unwrap();
    script(
        &dir,
        "set-audio",
        "case \"$1\" in list|get) printf 'Built-in Audio Internal Speaker\\n';; *) exit 1;; esac",
    );
    script(&dir, "timeinfo", "printf 'UTC\\n'");
    let mut state = backend.load().unwrap();
    assert_eq!(
        state.options[&Id::Audio],
        ["Built-in Audio Internal Speaker"]
    );
    assert_eq!(state.value(Id::Audio), "Built-in Audio Internal Speaker");
    assert!(state.fixed(Id::Audio));
    state.open(Page::Sound);
    state.cursor = 2;
    for button in [Button::L, Button::R, Button::A] {
        assert_eq!(state.handle(button), archr_ui::settings::Effect::None);
    }
    assert_eq!(state.hints().len(), 1);
}
#[test]
fn usbgadget_exit_three_maps_to_specific_messages() {
    let (dir, backend) = fixture();
    script(&dir, "usbgadget", "exit 3");
    assert_eq!(
        backend.apply(Id::UsbMode, "network").unwrap_err(),
        "settings.usb_busy"
    );
    script(
        &dir,
        "usbgadget",
        "echo \"CDC gadget not configured. Run 'x prepare' first!\" >&2; exit 3",
    );
    assert_eq!(
        backend.apply(Id::UsbMode, "network").unwrap_err(),
        "settings.usb_unprepared"
    );
    script(&dir, "usbgadget", "exit 1");
    assert!(backend
        .apply(Id::UsbMode, "network")
        .unwrap_err()
        .contains("exit status: 1"));
    script(&dir, "usbgadget", "exit 0");
    assert_eq!(backend.apply(Id::UsbMode, "network").unwrap(), "network");
    // "internet" and the RNDIS switch go through the same guard and errors.
    script(&dir, "usbgadget", "exit 3");
    for (id, value) in [(Id::UsbMode, "internet"), (Id::UsbCompat, "1")] {
        assert_eq!(backend.apply(id, value).unwrap_err(), "settings.usb_busy");
    }
    script(
        &dir,
        "usbgadget",
        "echo \"$*\" >> \"$ARCHR_LAUNCHER_ROOT/calls\"",
    );
    assert_eq!(backend.apply(Id::UsbMode, "internet").unwrap(), "internet");
    assert_eq!(backend.apply(Id::UsbCompat, "1").unwrap(), "1");
    assert!(backend.apply(Id::UsbCompat, "2").is_err());
    script(&dir, "usbgadget", "exit 4");
    assert_eq!(
        backend.apply(Id::UsbCompat, "0").unwrap_err(),
        "settings.usb_rebuild_failed"
    );
    assert!(backend.apply(Id::UsbMode, "ecm").is_err());
    let calls = fs::read_to_string(dir.path().join("calls")).unwrap();
    assert_eq!(calls, "internet\ncompat 1\n");
}
#[test]
fn load_reads_the_usb_network_from_usbgadget_status() {
    let (dir, backend) = fixture();
    script(
        &dir,
        "usbgadget",
        "if [ \"$1\" = status ]; then printf 'mode=internet\\ncompat=1\\nlink=online\\naddress=192.168.137.42\\nwifi=held\\n'; else echo internet; fi",
    );
    let state = backend.load().unwrap();
    assert_eq!(state.value(Id::UsbMode), "internet");
    assert_eq!(state.value(Id::UsbCompat), "1");
    assert_eq!(state.usb.address, "192.168.137.42");
    assert!(state.usb.wifi_held && state.usb.link == "online");
}
#[test]
fn load_flags_a_busy_usb_port_from_the_same_sysfs_state_usbgadget_checks() {
    let (dir, backend) = fixture();
    script(&dir, "usbgadget", "echo disabled");
    let root = dir.path().join("sys/class/udc/ff300000.usb");
    fs::create_dir_all(&root).unwrap();
    let port = root.join("device/usb1/1-0:1.0/usb1-port1");
    fs::create_dir_all(&port).unwrap();
    fs::write(port.join("state"), "configured\n").unwrap();
    assert!(backend.load().unwrap().usb_busy);
    fs::write(port.join("state"), "not attached\n").unwrap();
    assert!(!backend.load().unwrap().usb_busy);
}
#[test]
fn theme_sound_settings_persist_without_running_anything() {
    let (dir, backend) = fixture();
    assert_eq!(backend.apply(Id::SoundsVolume, "70").unwrap(), "70");
    assert_eq!(backend.apply(Id::Sounds, "0").unwrap(), "0");
    for (id, value) in [(Id::SoundsVolume, "101"), (Id::Sounds, "2")] {
        assert!(backend.apply(id, value).is_err(), "{value}");
    }
    let saved =
        fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg")).unwrap();
    assert!(saved.contains("launcher.sounds_volume=70") && saved.contains("launcher.sounds=0"));
}

#[test]
fn preview_video_switch_is_saved_and_loaded_on() {
    let (dir, backend) = fixture();
    assert_eq!(backend.load().unwrap().value(Id::PreviewVideo), "1");
    assert_eq!(backend.apply(Id::PreviewVideo, "0").unwrap(), "0");
    assert!(backend.apply(Id::PreviewVideo, "2").is_err());
    let saved =
        fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg")).unwrap();
    assert!(saved.contains("launcher.preview_video=0"), "{saved}");
    assert_eq!(backend.load().unwrap().value(Id::PreviewVideo), "0");
}

#[test]
fn hotkeys_save_evdev_names_and_restart_a_running_input_service() {
    let (dir, backend) = fixture();
    let log = dir.path().join("systemctl.log");
    script(
        &dir,
        "systemctl",
        &format!(
            "echo \"$*\" >> '{}'; [ \"$1\" = is-active ] && echo active; exit 0",
            log.display()
        ),
    );
    let retroarch = dir.path().join("retroarch.log");
    script(
        &dir,
        "archr-retroarch-hotkeys",
        &format!("echo \"$*\" >> '{}'", retroarch.display()),
    );
    let config = || {
        fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg")).unwrap()
    };
    assert_eq!(backend.apply(Id::Hotkey(1), "BTN_TR2").unwrap(), "BTN_TR2");
    assert!(config().contains("hotkey.mangohud=BTN_TR2"));
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "is-active input\nrestart input\n"
    );
    backend.apply(Id::Hotkey(0), "BTN_TR+BTN_START").unwrap();
    backend.apply(Id::HotkeyModifier, "BTN_MODE").unwrap();
    backend.apply(Id::HotkeyOn(2), "0").unwrap();
    backend.apply(Id::Idle, "5").unwrap();
    for line in [
        "hotkey.exit=BTN_TR+BTN_START",
        "key.hotkey.a=BTN_MODE",
        "hotkey.screenshot.enabled=0",
        "idle.timeout=5",
    ] {
        assert!(config().contains(line), "{line}");
    }
    assert_eq!(
        fs::read_to_string(&log).unwrap().matches("restart").count(),
        5
    );
    // RetroArch's own hotkeys stay as the user left them...
    assert!(!retroarch.exists());
    // ...until asked to restore them.
    assert_eq!(backend.apply(Id::RaHotkeys, "").unwrap(), "");
    assert_eq!(fs::read_to_string(&retroarch).unwrap(), "--force\n");
    script(&dir, "archr-retroarch-hotkeys", "exit 1");
    assert_eq!(
        backend.apply(Id::RaHotkeys, ""),
        Err("settings.ra_hotkeys_failed".into())
    );
    let state = backend.load().unwrap();
    assert_eq!(state.hotkey_pads(0), ["FN", "R1", "START"]);
    assert_eq!(state.value(Id::HotkeyOn(2)), "0");

    fs::remove_file(&log).unwrap();
    for (id, value) in [
        (Id::Hotkey(0), "BTN_EAST"),
        (Id::Hotkey(0), "BTN_EAST+BTN_EAST"),
        (Id::Hotkey(1), "BTN_MODE"),
        (Id::Hotkey(2), "KEY_POWER"),
        (Id::Hotkey(2), "BTN_EAST\nkey.hotkey.a=BTN_A"),
        (Id::HotkeyModifier, "BTN_EAST"),
        (Id::HotkeyOn(0), "yes"),
        (Id::Idle, "2h"),
    ] {
        assert!(backend.apply(id, value).is_err(), "{id:?} {value}");
    }
    assert!(!log.exists());
}

#[test]
fn volume_and_brightness_share_the_dpad_switch_without_waking_each_other() {
    let (dir, backend) = fixture();
    script(&dir, "systemctl", "echo inactive; exit 3");
    let config = || {
        fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg")).unwrap()
    };
    assert_eq!(backend.load().unwrap().value(Id::HotkeyOn(3)), "0");
    backend.apply(Id::HotkeyOn(3), "1").unwrap();
    for line in [
        "hotkey.volume.enabled=1",
        "hotkey.brightness.enabled=0",
        "key.dpad.events=1",
    ] {
        assert!(config().contains(line), "{line}");
    }
    let state = backend.load().unwrap();
    assert_eq!(
        (state.value(Id::HotkeyOn(3)), state.value(Id::HotkeyOn(4))),
        ("1", "0")
    );
    backend.apply(Id::HotkeyOn(4), "1").unwrap();
    backend.apply(Id::HotkeyOn(3), "0").unwrap();
    assert!(config().contains("key.dpad.events=1"));
    backend.apply(Id::HotkeyOn(4), "0").unwrap();
    assert!(config().contains("key.dpad.events=0"));
}

#[test]
fn launcher_buttons_accept_only_a_full_mapping() {
    let (_dir, backend) = fixture();
    assert_eq!(
        backend.apply(Id::Buttons, "B,A,X,Y,L2,R2,SELECT").unwrap(),
        "B,A,X,Y,L2,R2,SELECT"
    );
    assert_eq!(
        backend.load().unwrap().value(Id::Buttons),
        "B,A,X,Y,L2,R2,SELECT"
    );
    for value in ["A,A,X,Y,L1,R1,START", "A,B", "↑,B,X,Y,L1,R1,START"] {
        assert!(backend.apply(Id::Buttons, value).is_err(), "{value}");
    }
}

#[test]
fn vibration_and_stick_leds_show_only_where_their_tools_say_supported() {
    // No tools (R36S, PC): no pages.
    let (_dir, backend) = fixture();
    let state = backend.load().unwrap();
    assert!(!state.rumble_supported && !state.leds_supported);
    // A tool that answers "not here" hides its page too.
    let (dir, backend) = fixture();
    script(
        &dir,
        "archr-rumble",
        "[ \"$1\" = supported ] && exit 1; exit 0",
    );
    script(&dir, "archr-stick-leds", "exit 0");
    let state = backend.load().unwrap();
    assert!(!state.rumble_supported && state.leds_supported);
    // Asked once: the answer stays for the launcher's life.
    script(&dir, "archr-rumble", "exit 0");
    assert!(!backend.load().unwrap().rumble_supported);
}

#[test]
fn npu_upscaling_is_offered_only_where_npu_upscale_says_supported() {
    use archr_launcher::settings::npu_systems;
    let (dir, _backend) = fixture();
    let paths = Paths::new(Some(dir.path().to_owned()));
    // No tool (R36S, PC), or a board without the NPU stack: no systems.
    assert!(npu_systems(&paths).is_empty());
    script(
        &dir,
        "npu-upscale",
        "[ \"$1\" = supported ] && exit 1; echo psp",
    );
    assert!(npu_systems(&paths).is_empty());
    script(
        &dir,
        "npu-upscale",
        "[ \"$1\" = systems ] && printf 'psp\\n\\n snes \\n'; exit 0",
    );
    assert_eq!(npu_systems(&paths), ["psp", "snes"]);
}

#[test]
fn output_scale_is_offered_only_where_archr_output_scale_answers() {
    use archr_launcher::settings::output_scale_systems;
    let (dir, _backend) = fixture();
    let paths = Paths::new(Some(dir.path().to_owned()));
    // No tool (older system), or a screen too small to halve: no row.
    assert_eq!(output_scale_systems(&paths), None);
    script(&dir, "archr-output-scale", "exit 1");
    assert_eq!(output_scale_systems(&paths), None);
    script(&dir, "archr-output-scale", "exit 0");
    assert_eq!(output_scale_systems(&paths), Some(Vec::new()));
    script(
        &dir,
        "archr-output-scale",
        "[ \"$1\" = systems ] && printf 'psp\\n\\n pspminis \\n'",
    );
    assert_eq!(
        output_scale_systems(&paths),
        Some(vec!["psp".into(), "pspminis".into()])
    );
}

#[test]
fn vibration_and_stick_leds_save_then_apply_and_test() {
    let (dir, backend) = fixture();
    let log = dir.path().join("hw.log");
    for name in ["archr-rumble", "archr-stick-leds"] {
        script(
            &dir,
            name,
            &format!("echo \"{name} $*\" >> '{}'", log.display()),
        );
    }
    let config = || {
        fs::read_to_string(dir.path().join("storage/.config/system/configs/system.cfg")).unwrap()
    };
    let state = backend.load().unwrap();
    assert!(state.rumble_supported && state.leds_supported);
    assert_eq!(
        (state.value(Id::Rumble), state.value(Id::RumbleStrength)),
        ("1", "100")
    );
    assert_eq!(state.value(Id::LedsMode), "rainbow");
    assert_eq!(backend.apply(Id::RumbleStrength, "40").unwrap(), "40");
    assert_eq!(backend.apply(Id::Rumble, "0").unwrap(), "0");
    assert_eq!(backend.apply(Id::LedsMode, "static").unwrap(), "static");
    assert_eq!(backend.apply(Id::LedsColor, "cyan").unwrap(), "cyan");
    assert_eq!(backend.apply(Id::LedsBrightness, "5").unwrap(), "5");
    assert_eq!(backend.apply(Id::RumbleTest, "").unwrap(), "");
    for line in [
        "rumble.strength=40",
        "rumble.enabled=0",
        "leds.sticks.mode=static",
        "leds.sticks.color=cyan",
        "leds.sticks.brightness=5",
    ] {
        assert!(config().contains(line), "{line}");
    }
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "archr-rumble supported\narchr-stick-leds supported\n\
         archr-rumble apply\narchr-rumble apply\narchr-stick-leds apply\n\
         archr-stick-leds apply\narchr-stick-leds apply\narchr-rumble test\n"
    );
    let state = backend.load().unwrap();
    assert_eq!(state.value(Id::LedsColor), "cyan");
    for (id, value) in [
        (Id::RumbleStrength, "101"),
        (Id::Rumble, "yes"),
        (Id::LedsMode, "blink"),
        (Id::LedsColor, "orange"),
        (Id::LedsBrightness, "0"),
        (Id::LedsBrightness, "3\nrumble.enabled=1"),
    ] {
        assert!(backend.apply(id, value).is_err(), "{id:?} {value}");
    }
    // A failed apply leaves the value the console has.
    script(&dir, "archr-stick-leds", "exit 1");
    assert_eq!(
        backend.apply(Id::LedsColor, "red"),
        Err("controls.apply_failed".into())
    );
    assert!(config().contains("leds.sticks.color=cyan"));
    script(&dir, "archr-rumble", "exit 1");
    assert_eq!(
        backend.apply(Id::RumbleTest, ""),
        Err("rumble.test_failed".into())
    );
}
