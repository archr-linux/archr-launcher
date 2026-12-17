//! Diagnóstico (plan 5, Task 14; S20, F144): what the system reports and
//! nothing else. Every reader runs over a fake `/sys` and `/proc`.
use archr_player::diag::{self, MiniState};
use archr_player::prefs::Prefs;
use std::fs;
use std::path::Path;

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// The console's files as the kernel writes them.
fn console(root: &Path) {
    put(root, "sys/class/power_supply/battery/type", "Battery\n");
    put(root, "sys/class/power_supply/battery/capacity", "87\n");
    put(
        root,
        "sys/class/power_supply/battery/status",
        "Discharging\n",
    );
    put(
        root,
        "sys/class/power_supply/battery/voltage_now",
        "3980000\n",
    );
    put(
        root,
        "sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq",
        "1296000\n",
    );
    put(root, "sys/class/thermal/thermal_zone0/temp", "52000\n");
    put(
        root,
        "sys/class/backlight/backlight/max_brightness",
        "255\n",
    );
    put(root, "sys/class/backlight/backlight/brightness", "204\n");
}

#[test]
fn fields_from_fake_tree() {
    let root = tempfile::tempdir().unwrap();
    console(root.path());
    fs::create_dir_all(root.path().join("storage/roms")).unwrap();
    let s = diag::read(root.path(), &Prefs::default());
    let (percent, volts) = s.battery.unwrap();
    assert_eq!(percent, 87);
    assert!((volts.unwrap() - 3.98).abs() < 0.001);
    let (mhz, temp) = s.cpu.unwrap();
    assert_eq!(mhz, 1296);
    assert!((temp.unwrap() - 52.0).abs() < 0.001);
    // 204 of 255: archr-levels' level 90 (80 % of the raw range).
    assert_eq!(s.brightness, Some(90));
    // The roms folder exists in the tree: the file system holding it.
    let (free, total) = s.free.unwrap();
    assert!(total > 0 && free <= total);
}

#[test]
fn missing_values_are_none_not_zero() {
    let root = tempfile::tempdir().unwrap();
    let s = diag::read(root.path(), &Prefs::default());
    assert_eq!(s.battery, None);
    assert_eq!(s.cpu, None);
    assert_eq!(s.brightness, None);
    assert_eq!(s.free, None);
    assert_eq!(s.wifi, None);
    assert_eq!(s.audio, None);
    // A battery with no voltage and a CPU with no thermal zone: the part
    // that is there, the rest None.
    put(
        root.path(),
        "sys/class/power_supply/battery/type",
        "Battery\n",
    );
    put(
        root.path(),
        "sys/class/power_supply/battery/capacity",
        "40\n",
    );
    put(
        root.path(),
        "sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq",
        "600000\n",
    );
    // A temperature above 200 degrees is a bad read, not a number.
    put(
        root.path(),
        "sys/class/thermal/thermal_zone0/temp",
        "999000\n",
    );
    let s = diag::read(root.path(), &Prefs::default());
    assert_eq!(s.battery, Some((40, None)));
    assert_eq!(s.cpu, Some((600, None)));
}

#[test]
fn audio_backend_names() {
    assert_eq!(
        diag::audio_backend("PulseAudio (on PipeWire 1.4.2)"),
        "PipeWire"
    );
    assert_eq!(diag::audio_backend("pulseaudio"), "PulseAudio");
    assert_eq!(diag::audio_backend("PulseAudio"), "PulseAudio");
    // Anything else: what the server called itself.
    assert_eq!(diag::audio_backend("  Other 2  "), "Other 2");
}

#[test]
fn mini_states() {
    let root = tempfile::tempdir().unwrap();
    let on = Prefs::default();
    let off = Prefs {
        mini_player: false,
        ..Prefs::default()
    };
    assert_eq!(diag::read(root.path(), &on).mini, MiniState::NotRunning);
    put(root.path(), "proc/412/comm", "bash\n");
    put(root.path(), "proc/self/comm", "x\n");
    assert_eq!(diag::read(root.path(), &on).mini, MiniState::NotRunning);
    put(root.path(), "proc/731/comm", "archr-osd\n");
    assert_eq!(diag::read(root.path(), &on).mini, MiniState::Active);
    // The switch off wins: the daemon runs but does not open.
    assert_eq!(diag::read(root.path(), &off).mini, MiniState::SwitchOff);
    fs::remove_dir_all(root.path().join("proc/731")).unwrap();
    assert_eq!(diag::read(root.path(), &off).mini, MiniState::SwitchOff);
}

#[test]
fn tone_length_and_peak() {
    for rate in [44_100u32, 48_000] {
        let t = diag::tone(rate);
        // One second, stereo, interleaved.
        assert_eq!(t.len(), 2 * rate as usize);
        let half = rate as usize / 2;
        let left: Vec<i16> = t.iter().step_by(2).copied().collect();
        let right: Vec<i16> = t.iter().skip(1).step_by(2).copied().collect();
        // -12 dBFS: 0.2512 of full scale.
        let peak = |s: &[i16]| s.iter().map(|v| i32::from(*v).abs()).max().unwrap();
        let want = (32767. * 10f32.powf(-12. / 20.)) as i32;
        assert!((peak(&left[..half]) - want).abs() < 60, "{}", peak(&left));
        assert!((peak(&right[half..]) - want).abs() < 60);
        // Left first, then right: each side silent in the other's half.
        assert!(right[..half].iter().all(|v| *v == 0));
        assert!(left[half..].iter().all(|v| *v == 0));
        // 10 ms fades: the ends of each half are quiet.
        let fade = rate as usize / 100;
        assert!(left[0].abs() < 100 && left[half - 1].abs() < 100);
        assert!(right[half].abs() < 100 && right[2 * half - 1].abs() < 100);
        assert!(left[fade * 2..half - fade * 2]
            .iter()
            .any(|v| i32::from(*v).abs() > want / 2));
    }
}

#[test]
fn wav_header_matches_the_samples() {
    let t = diag::tone(44_100);
    let w = diag::wav(44_100, &t);
    assert_eq!(&w[..4], b"RIFF");
    assert_eq!(&w[8..16], b"WAVEfmt ");
    assert_eq!(w.len(), 44 + t.len() * 2);
    assert_eq!(
        u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize,
        t.len() * 2
    );
    assert_eq!(u16::from_le_bytes(w[22..24].try_into().unwrap()), 2);
    assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 44_100);
}

/// Diagnóstico's brightness is the system's level, the one the launcher's
/// settings, the OSD and Opções show (archr-levels: a 2.2 gamma above 5 %),
/// not the raw backlight's percent: 129 of 255 is 73, not 51.
#[test]
fn brightness_is_the_systems_level() {
    let root = tempfile::tempdir().unwrap();
    put(
        root.path(),
        "sys/class/backlight/backlight/max_brightness",
        "255\n",
    );
    put(
        root.path(),
        "sys/class/backlight/backlight/brightness",
        "129\n",
    );
    assert_eq!(
        diag::read(root.path(), &Prefs::default()).brightness,
        Some(73)
    );
}
