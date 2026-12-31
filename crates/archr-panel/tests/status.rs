//! What the page says about the console: read when asked, and a file this
//! model does not have only leaves its own field empty.
mod common;
use common::Console;
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;

const BAT: &str = "/sys/class/power_supply/battery";

/// An R36S in the menu, on battery.
fn rk3326(c: &Console) {
    for (f, v) in [
        ("type", "Battery"),
        ("capacity", "72"),
        ("status", "Discharging"),
        ("charge_now", "2280000"),
        ("current_avg", "-720000"),
    ] {
        c.put(&format!("{BAT}/{f}"), format!("{v}\n"));
    }
    c.put("/sys/class/power_supply/rk817-charger/type", "USB\n");
    c.put("/sys/class/power_supply/rk817-charger/online", "0\n");
    // In the same folder, and without a temperature.
    c.put("/sys/class/thermal/cooling_device0/type", "cpufreq-cpu0\n");
    c.put("/sys/class/thermal/thermal_zone0/type", "gpu-thermal\n");
    c.put("/sys/class/thermal/thermal_zone0/temp", "40000\n");
    c.put("/sys/class/thermal/thermal_zone1/type", "soc-thermal\n");
    c.put("/sys/class/thermal/thermal_zone1/temp", "60916\n");
    c.put(
        "/sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq",
        "1416000\n",
    );
    c.put("/sys/class/devfreq/dmc/cur_freq", "666000000\n");
    c.put("/sys/class/devfreq/ff400000.gpu/cur_freq", "520000000\n");
    c.put(
        "/proc/meminfo",
        "MemTotal: 1007080 kB\nMemFree: 1 kB\nMemAvailable: 656992 kB\n",
    );
    c.put("/proc/uptime", "8040.55 1.0\n");
    c.put("/proc/device-tree/model", "R36S Clone\0");
    c.put(
        "/etc/os-release",
        "NAME=\"ArchR\"\nVERSION_ID=\"20261217\"\n",
    );
}

fn status(c: &Console) -> Value {
    let a = c.get("/api/status");
    assert_eq!(a.code, 200, "{}", a.head);
    a.json()
}

#[test]
fn an_r36s_on_battery() {
    let c = Console::new();
    rk3326(&c);
    c.setting("system.language", "pt_BR");
    let v = status(&c);
    assert_eq!(
        v["battery"],
        json!({ "percent": 72, "state": "discharging", "minutes": 190 })
    );
    assert_eq!(v["temperature"], 61);
    assert_eq!(v["cpu_mhz"], 1416);
    assert_eq!(v["gpu_mhz"], 520);
    assert_eq!(
        v["memory"],
        json!({ "used": 350_088u64 * 1024, "total": 1_007_080u64 * 1024 })
    );
    assert_eq!(v["uptime"], 8040);
    assert_eq!(v["device"], "R36S Clone");
    assert_eq!(v["version"], "20261217");
    assert_eq!(v["lang"], "pt_BR");
    assert_eq!(v["default_password"], false);
    assert_eq!(v["game"], Value::Null);
    assert_eq!(v["storage"][0]["id"], "games");
    assert!(v["storage"][0]["total"].as_u64().unwrap() > 0);
}

#[test]
fn an_rg43v_pro_charging() {
    let c = Console::new();
    rk3326(&c);
    // No DDR governor, one thermal zone, another GPU address.
    fs::remove_dir_all(c.at("/sys/class/devfreq")).unwrap();
    fs::remove_dir_all(c.at("/sys/class/thermal/thermal_zone0")).unwrap();
    c.put("/sys/class/devfreq/ff320000.gpu/cur_freq", "900000000\n");
    c.put(&format!("{BAT}/status"), "Charging\n");
    c.put("/proc/device-tree/model", "AISLPC RG43V PRO\0");
    let v = status(&c);
    assert_eq!(
        v["battery"],
        json!({ "percent": 72, "state": "charging", "minutes": null })
    );
    assert_eq!(v["gpu_mhz"], 900);
    assert_eq!(v["device"], "AISLPC RG43V PRO");
}

#[test]
fn a_full_battery_on_the_charger_is_not_discharging() {
    // The RG43V PRO says "Discharging" at 100 % with the charger in.
    let c = Console::new();
    rk3326(&c);
    c.put(&format!("{BAT}/capacity"), "100\n");
    c.put("/sys/class/power_supply/rk817-charger/online", "1\n");
    let v = status(&c);
    assert_eq!(
        v["battery"],
        json!({ "percent": 100, "state": "full", "minutes": null })
    );
}

#[test]
fn what_is_missing_is_empty_and_the_rest_stays() {
    for (gone, field) in [
        (BAT, "battery"),
        ("/sys/class/thermal", "temperature"),
        ("/sys/devices/system/cpu/cpufreq", "cpu_mhz"),
        ("/sys/class/devfreq", "gpu_mhz"),
        ("/proc/meminfo", "memory"),
        ("/proc/uptime", "uptime"),
        ("/proc/device-tree/model", "device"),
        ("/etc/os-release", "version"),
    ] {
        let c = Console::new();
        rk3326(&c);
        let whole = status(&c);
        // Another run of the panel: what never changes is read once.
        let c = Console::new();
        rk3326(&c);
        let p = c.at(gone);
        if p.is_dir() {
            fs::remove_dir_all(p)
        } else {
            fs::remove_file(p)
        }
        .unwrap();
        let v = status(&c);
        for (k, was) in whole.as_object().unwrap() {
            if k == field {
                assert_eq!(v[k], Value::Null, "{gone}");
            } else if k != "storage" {
                assert_eq!(&v[k], was, "{gone}: {k}");
            }
        }
    }
}

#[test]
fn garbage_in_a_file_is_an_empty_field() {
    let c = Console::new();
    rk3326(&c);
    c.put(&format!("{BAT}/capacity"), "abc\n");
    c.put("/proc/meminfo", "MemTotal: x\n");
    c.put("/proc/uptime", "\n");
    let v = status(&c);
    for k in ["battery", "memory", "uptime"] {
        assert_eq!(v[k], Value::Null, "{k}");
    }
}

#[test]
fn the_version_is_what_the_launcher_shows() {
    let c = Console::new();
    rk3326(&c);
    let p = c.put(
        "/usr/bin/archr-update",
        "#!/bin/sh\ncase \"$1\" in version) echo 20261228.77 ;; release) echo 3.3.1 ;; esac\n",
    );
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(status(&c)["version"], "v3.3.1 · 20261228.77");
}

#[test]
fn the_game_that_runs_with_its_name_and_time() {
    let c = Console::new();
    rk3326(&c);
    c.put(
        "/storage/roms/gba/gamelist.xml",
        "<gameList><game><path>./azure (USA).gba</path><name>Azure &amp; Peak</name></game></gameList>",
    );
    c.put("/storage/roms/gba/azure (USA).gba", "x");
    // Started 6040.55 s after the boot, at 100 ticks a second.
    c.put(
        "/proc/4321/stat",
        format!(
            "4321 (run emu.sh) S 1 {} 604055 0\n",
            "0 ".repeat(17).trim()
        ),
    );
    let mark = |rom: &str| {
        c.put(
            "/run/archr/current-game",
            format!("{rom}\n4321\ngba\nretroarch\nmgba\n"),
        )
    };
    for rom in [
        "/roms/gba/azure (USA).gba",
        "/storage/roms/gba/azure (USA).gba",
    ] {
        mark(rom);
        assert_eq!(
            status(&c)["game"],
            json!({ "name": "Azure & Peak", "system": "gba", "emulator": "retroarch", "core": "mgba", "seconds": 2000 })
        );
    }
    // Not in the list: the file's own name.
    mark("/roms/gba/Outro Jogo.gba");
    assert_eq!(status(&c)["game"]["name"], "Outro Jogo");
}

#[test]
fn a_mark_left_by_a_run_that_died_is_no_game() {
    let c = Console::new();
    rk3326(&c);
    c.put(
        "/run/archr/current-game",
        "/roms/gba/a.gba\n999\ngba\nretroarch\nmgba\n",
    );
    assert_eq!(status(&c)["game"], Value::Null);
    let a = c.post(
        "/api/mkdir",
        &json!({ "place": "games", "path": "", "name": "gba" }),
    );
    assert_eq!(a.code, 200, "files stayed locked");
}

#[test]
fn the_wifi_is_said_in_three_steps() {
    let c = Console::new();
    assert_eq!(c.get("/api/status").json()["wifi"], Value::Null);
    let head = "Inter-| sta-|   Quality |\n face | tus | link level noise |\n";
    for (level, said) in [
        ("-22.", "strong"),
        ("-60.", "strong"),
        ("-61.", "fair"),
        ("-72.", "fair"),
        ("-73.", "weak"),
    ] {
        c.put(
            "/proc/net/wireless",
            format!("{head} wlan0: 0000   70.  {level}  -256        0\n"),
        );
        assert_eq!(c.get("/api/status").json()["wifi"], said, "{level}");
    }
    c.put(
        "/proc/net/wireless",
        format!("{head} wlan0: 0000   0.  0.  0  0\n"),
    );
    assert_eq!(c.get("/api/status").json()["wifi"], Value::Null);
    c.setting("gpu.driver", "panfrost");
    assert_eq!(c.get("/api/status").json()["gpu_driver"], "panfrost");
}
