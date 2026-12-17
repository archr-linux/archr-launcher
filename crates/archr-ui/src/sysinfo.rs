//! System readers shared by the launcher's information cards and the
//! player's diagnostics. Every reader that walks `/sys` takes the root
//! (`Path::new("/")` on the console) so tests use a fake tree.
use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};

const LIMIT: u64 = 4096;

fn number(path: &Path) -> Option<u64> {
    archr_io::read_utf8(path, LIMIT, archr_io::Symlinks::Follow)
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn statvfs(path: &Path) -> Option<libc::statvfs> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: valid C path and writable output; initialized only on success.
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: successful statvfs initialized every field.
    Some(unsafe { stat.assume_init() })
}

/// `(used, total)` bytes of the filesystem holding `path`.
pub fn filesystem_usage(path: &Path) -> Option<(u64, u64)> {
    let s = statvfs(path)?;
    Some((
        s.f_blocks
            .saturating_sub(s.f_bfree)
            .saturating_mul(s.f_frsize),
        s.f_blocks.saturating_mul(s.f_frsize),
    ))
}

/// `(available to the user, total)` bytes of the filesystem holding `path`.
pub fn filesystem_free(path: &Path) -> Option<(u64, u64)> {
    let s = statvfs(path)?;
    Some((
        s.f_bavail.saturating_mul(s.f_frsize),
        s.f_blocks.saturating_mul(s.f_frsize),
    ))
}

/// The CPU's current frequency in MHz (policy0, kHz in sysfs).
pub fn cpu_mhz(root: &Path) -> Option<u32> {
    let khz = number(&root.join("sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq"))?;
    u32::try_from(khz / 1000).ok()
}

/// The first thermal zone in degrees Celsius; above 200 is a bad read.
pub fn cpu_temp_c(root: &Path) -> Option<f32> {
    let milli = number(&root.join("sys/class/thermal/thermal_zone0/temp"))?;
    (milli <= 200_000).then(|| milli as f32 / 1000.)
}

/// The first backlight (by name) as a percentage, rounded, at most 100.
pub fn backlight_percent(root: &Path) -> Option<u8> {
    let (now, max) = backlight_raw(root)?;
    Some(((now.min(max) * 100 + max / 2) / max) as u8)
}

/// The first backlight's level as the system shows it (the launcher's
/// settings, the OSD): archr-levels sets `raw = max * (5 % + 95 % * x^2.2)`
/// for a level `5 + 95 * x`, so every step looks the same size. This is
/// that curve backwards, rounded; 5 at or below the legible minimum.
pub fn backlight_level(root: &Path) -> Option<u8> {
    const MIN: f64 = 5.;
    const GAMMA: f64 = 2.2;
    let (now, max) = backlight_raw(root)?;
    let f = now.min(max) as f64 / max as f64;
    let x = ((f - MIN / 100.) / (1. - MIN / 100.)).max(0.);
    Some(
        (MIN + (100. - MIN) * x.powf(1. / GAMMA))
            .round()
            .clamp(MIN, 100.) as u8,
    )
}

/// The first backlight (by name): its brightness and max_brightness (> 0).
fn backlight_raw(root: &Path) -> Option<(u64, u64)> {
    let mut names: Vec<_> = std::fs::read_dir(root.join("sys/class/backlight"))
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    names.sort();
    let dir = names.into_iter().next()?;
    let max = number(&dir.join("max_brightness")).filter(|m| *m > 0)?;
    let now = number(&dir.join("brightness"))?;
    Some((now, max))
}

/// The battery's voltage in volts (`voltage_now` is in microvolts).
pub fn battery_volts(root: &Path) -> Option<f32> {
    let dir = crate::status::find_battery(root)?;
    number(&dir.join("voltage_now")).map(|micro| micro as f32 / 1_000_000.)
}

/// Wireless Extensions ESSID query, used only on the real system, never fixtures.
pub fn ssid(interface: &str) -> String {
    #[repr(C)]
    struct Point {
        pointer: *mut libc::c_void,
        length: u16,
        flags: u16,
    }
    #[repr(C)]
    union Data {
        point: std::mem::ManuallyDrop<Point>,
        padding: [u8; 16],
    }
    #[repr(C)]
    struct Request {
        name: [libc::c_char; libc::IFNAMSIZ],
        data: Data,
    }
    if interface.len() >= libc::IFNAMSIZ {
        return String::new();
    }
    // SAFETY: no pointers; creates a datagram control socket.
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return String::new();
    }
    let mut buffer = [0u8; 33];
    let mut request = Request {
        name: [0; libc::IFNAMSIZ],
        data: Data {
            point: std::mem::ManuallyDrop::new(Point {
                pointer: buffer.as_mut_ptr().cast(),
                length: 32,
                flags: 0,
            }),
        },
    };
    for (to, from) in request.name.iter_mut().zip(interface.bytes()) {
        *to = from as libc::c_char;
    }
    // SAFETY: iwreq has the Linux Wireless Extensions ABI; buffer holds 32 ESSID bytes.
    let result = unsafe { libc::ioctl(fd, 0x8B1B, &mut request) };
    // SAFETY: fd is owned by this function and no longer used.
    unsafe { libc::close(fd) };
    if result < 0 {
        return String::new();
    }
    // SAFETY: SIOCGIWESSID writes the point member, not another union alternative.
    let length = unsafe { request.data.point.length }.min(32) as usize;
    String::from_utf8_lossy(&buffer[..length])
        .trim_end_matches('\0')
        .into()
}

pub fn default_interface(routes: &str) -> &str {
    routes
        .lines()
        .find_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            (fields.len() > 3
                && fields[1] == "00000000"
                && u32::from_str_radix(fields[3], 16).is_ok_and(|flags| flags & 3 == 3))
            .then(|| fields[0])
        })
        .unwrap_or("")
}
