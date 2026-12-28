//! The handheld's controls read straight from evdev, without SDL: the
//! launcher's control names are the evdev key names (`archr_ui::pad`), so
//! a key code goes to its `Pad` and through the user's `Remap` as in the
//! full launcher. Pads are only read, never grabbed.
use archr_ui::{
    chord::{Down, Shoulders},
    pad::{Pad, Remap},
    settings::joypad::Input,
    state::Button,
};
use std::{
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    path::Path,
    time::{Duration, Instant},
};

const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;
const BTN_SOUTH: u16 = 0x130;
const BTN_EAST: u16 = 0x131;
const BTN_MODE: u16 = 0x13c;

/// The evdev name of a gamepad key, as `archr_ui::pad` spells it.
fn key_name(code: u16) -> Option<&'static str> {
    Some(match code {
        0x130 => "BTN_SOUTH",
        0x131 => "BTN_EAST",
        0x133 => "BTN_NORTH",
        0x134 => "BTN_WEST",
        0x136 => "BTN_TL",
        0x137 => "BTN_TR",
        0x138 => "BTN_TL2",
        0x139 => "BTN_TR2",
        0x13a => "BTN_SELECT",
        0x13b => "BTN_START",
        0x13c => "BTN_MODE",
        0x13d => "BTN_THUMBL",
        0x13e => "BTN_THUMBR",
        0x220 => "BTN_DPAD_UP",
        0x221 => "BTN_DPAD_DOWN",
        0x222 => "BTN_DPAD_LEFT",
        0x223 => "BTN_DPAD_RIGHT",
        _ => return None,
    })
}

/// The launcher button a keyboard key stands for (evdev codes, as
/// `wl_keyboard` gives them): the full launcher's keyboard map.
pub fn keyboard_pad(code: u32) -> Option<Pad> {
    Some(match code {
        28 | 96 => Pad::A, // Enter, keypad Enter
        14 => Pad::B,      // Backspace
        45 => Pad::X,      // X
        21 => Pad::Y,      // Y
        104 => Pad::L1,    // Page Up
        109 => Pad::R1,    // Page Down
        103 => Pad::Up,
        108 => Pad::Down,
        105 => Pad::Left,
        106 => Pad::Right,
        _ => return None,
    })
}

/// Where a press comes from: a pad's key or axis, or the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Key(u32),
    PadKey(u32, u16),
    Axis(u32, u16),
}

/// Presses to launcher buttons and the held-button repeat: 300 ms, then
/// every 80 ms, for the directions and the shoulders, as the full
/// launcher's; the shoulders act on release or once held, never in a
/// hotkey (`archr_ui::chord`).
#[derive(Default)]
pub struct Repeat {
    held: Option<(Button, Instant)>,
    repeats: u32,
    sources: Vec<(Source, Button)>,
    shoulders: Shoulders,
    /// Pads whose FN is down: their L1 and R1 are input_sense's.
    fn_down: Vec<u32>,
}

impl Repeat {
    fn press(&mut self, button: Button, now: Instant) {
        if matches!(
            button,
            Button::Up | Button::Down | Button::L | Button::R | Button::Left | Button::Right
        ) && self.held.map(|(b, _)| b) != Some(button)
        {
            self.held = Some((button, now + Duration::from_millis(300)));
            self.repeats = 0;
        }
    }
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }
    pub fn is_held(&self, button: Button) -> bool {
        self.held.is_some_and(|(b, _)| b == button)
    }
    pub fn repeats(&self) -> u32 {
        self.repeats
    }
    pub fn clear(&mut self) {
        self.held = None;
        self.sources.clear();
        self.shoulders.clear();
    }
    pub fn set_fn(&mut self, pad: u32, down: bool) {
        self.fn_down.retain(|p| *p != pad);
        if down {
            self.fn_down.push(pad);
            let before = self.sources.len();
            self.sources.retain(|(s, b)| {
                !(matches!(b, Button::L | Button::R)
                    && matches!(s, Source::PadKey(p, _) if *p == pad))
            });
            if before != self.sources.len() {
                self.shoulders.clear();
                if self
                    .held
                    .is_some_and(|(b, _)| matches!(b, Button::L | Button::R))
                {
                    self.held = None;
                }
            }
        }
    }
    /// `source` now says `button` (None: let go, or centred).
    pub fn event(
        &mut self,
        source: Source,
        button: Option<Button>,
        now: Instant,
    ) -> Option<Button> {
        let previous = self.sources.iter().position(|(s, _)| *s == source);
        if previous.map(|i| self.sources[i].1) == button {
            return None;
        }
        let mut tap = None;
        if let Some(index) = previous {
            let (_, old) = self.sources.remove(index);
            if !self.sources.iter().any(|(_, b)| *b == old) {
                if self.held.is_some_and(|(b, _)| b == old) {
                    self.held = None;
                }
                tap = self.shoulders.up(old);
            }
        }
        let Some(button) = button else {
            return tap;
        };
        let pad = match source {
            Source::PadKey(pad, _) | Source::Axis(pad, _) => Some(pad),
            Source::Key(_) => None,
        };
        if matches!(button, Button::L | Button::R) && pad.is_some_and(|p| self.fn_down.contains(&p))
        {
            return tap;
        }
        let duplicate = self.sources.iter().any(|(_, b)| *b == button);
        self.sources.push((source, button));
        if duplicate {
            return tap;
        }
        match self.shoulders.down(button, now) {
            Down::Act => {}
            Down::Wait => return tap,
            Down::Chord => {
                if self.held.is_some_and(|(b, _)| Shoulders::is_shoulder(b)) {
                    self.held = None;
                }
                return tap;
            }
        }
        self.press(button, now);
        Some(button)
    }
    pub fn poll(&mut self, now: Instant) -> Option<Button> {
        if let Some(button) = self.shoulders.due(now) {
            self.held = Some((button, now + Duration::from_millis(80)));
            self.repeats = 1;
            return Some(button);
        }
        let (button, deadline) = self.held?;
        if now < deadline {
            return None;
        }
        self.held = Some((button, now + Duration::from_millis(80)));
        self.repeats += 1;
        Some(button)
    }
    /// Milliseconds until the next repeat (100 at most).
    pub fn wait_ms(&self, now: Instant) -> u32 {
        let held = self.held.map_or(100, |(_, at)| {
            at.saturating_duration_since(now).as_millis().clamp(1, 100) as u32
        });
        held.min(self.shoulders.wait_ms(now).unwrap_or(u32::MAX))
    }
}

/// An axis's range, for the stick's 60 % / 40 % thresholds.
#[derive(Clone, Copy, Default)]
struct Range {
    min: i32,
    max: i32,
}

struct Device {
    fd: OwnedFd,
    id: u32,
    pub name: String,
    /// It has FN (BTN_MODE).
    pub has_fn: bool,
    /// The SDL GUID of the pad, for the game's controller arguments.
    guid: String,
    axes: [Range; 2],
    /// The right stick's ranges (ABS_RX, ABS_RY), for the tester.
    right: [Range; 2],
    hat: (i32, i32),
    stick: (Option<Button>, Option<Button>),
}

/// The pads plugged now.
#[derive(Default)]
pub struct Pads {
    devices: Vec<Device>,
    next_id: u32,
}

const fn ioc(dir: u32, nr: u32, size: usize) -> libc::c_ulong {
    ((dir << 30) | ((size as u32) << 16) | ((b'E' as u32) << 8) | nr) as libc::c_ulong
}
const READ: u32 = 2;

impl Pads {
    /// Every event device with gamepad buttons.
    pub fn open() -> Self {
        let mut pads = Self::default();
        pads.scan();
        pads
    }
    /// Looks for pads plugged since (by path).
    pub fn scan(&mut self) {
        let Ok(dir) = std::fs::read_dir("/dev/input") else {
            return;
        };
        let mut paths: Vec<_> = dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("event"))
            })
            .collect();
        paths.sort_by_key(|p| {
            p.file_name()
                .and_then(|n| n.to_str()?.strip_prefix("event")?.parse::<u32>().ok())
                .unwrap_or(u32::MAX)
        });
        for path in paths {
            if let Some(device) = self.open_device(&path) {
                if !self
                    .devices
                    .iter()
                    .any(|d| d.name == device.name && d.guid == device.guid)
                {
                    self.devices.push(device);
                }
            }
        }
    }
    fn open_device(&mut self, path: &Path) -> Option<Device> {
        let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        // SAFETY: a valid C string; the fd is owned below.
        let raw = unsafe {
            libc::open(
                c.as_ptr(),
                libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if raw < 0 {
            return None;
        }
        // SAFETY: `raw` is a fresh descriptor nobody else owns.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        let mut keys = [0u8; 0x300 / 8];
        // SAFETY: EVIOCGBIT(EV_KEY) fills at most `keys.len()` bytes.
        let n = unsafe {
            libc::ioctl(
                raw,
                ioc(READ, 0x20 + u32::from(EV_KEY), keys.len()),
                keys.as_mut_ptr(),
            )
        };
        let has = |code: u16| keys[usize::from(code / 8)] & (1 << (code % 8)) != 0;
        if n < 0 || !(has(BTN_SOUTH) || has(BTN_EAST)) {
            return None;
        }
        let mut name = [0u8; 128];
        // SAFETY: EVIOCGNAME fills at most `name.len()` bytes.
        unsafe { libc::ioctl(raw, ioc(READ, 0x06, name.len()), name.as_mut_ptr()) };
        let name = String::from_utf8_lossy(&name[..name.iter().position(|b| *b == 0).unwrap_or(0)])
            .into_owned();
        let mut id = [0u16; 4];
        // SAFETY: EVIOCGID fills a struct input_id (four u16).
        unsafe { libc::ioctl(raw, ioc(READ, 0x02, 8), id.as_mut_ptr()) };
        let mut axes = [Range::default(); 2];
        for (i, axis) in [ABS_X, ABS_Y].into_iter().enumerate() {
            let mut info = [0i32; 6];
            // SAFETY: EVIOCGABS(axis) fills a struct input_absinfo (six i32).
            if unsafe {
                libc::ioctl(
                    raw,
                    ioc(READ, 0x40 + u32::from(axis), 24),
                    info.as_mut_ptr(),
                )
            } == 0
            {
                axes[i] = Range {
                    min: info[1],
                    max: info[2],
                };
            }
        }
        let mut right = [Range::default(); 2];
        for (i, axis) in [3u32, 4u32].into_iter().enumerate() {
            let mut info = [0i32; 6];
            // SAFETY: EVIOCGABS(axis) fills a struct input_absinfo (six i32).
            if unsafe { libc::ioctl(raw, ioc(READ, 0x40 + axis, 24), info.as_mut_ptr()) } == 0 {
                right[i] = Range {
                    min: info[1],
                    max: info[2],
                };
            }
        }
        let has_fn = has(BTN_MODE);
        let guid = sdl_guid(id[0], id[1], id[2], id[3], &name);
        self.next_id += 1;
        Some(Device {
            fd,
            id: self.next_id,
            name,
            has_fn,
            guid,
            axes,
            right,
            hat: (0, 0),
            stick: (None, None),
        })
    }
    pub fn fds(&self) -> impl Iterator<Item = RawFd> + '_ {
        self.devices.iter().map(|d| d.fd.as_raw_fd())
    }
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }
    /// The built-in pad (the first) and whether it has FN, for the tester.
    pub fn builtin(&self) -> Option<(String, bool)> {
        self.devices.first().map(|d| (d.name.clone(), d.has_fn))
    }
    /// Every pad's events as the controller tester takes them: each control
    /// up and down, the sticks in SDL's range. Nothing goes to the buttons.
    pub fn read_raw(&mut self, out: &mut Vec<Input>) {
        let mut buf = [0u8; 24 * 32];
        for device in &mut self.devices {
            loop {
                // SAFETY: reads into a local buffer of whole input_event records.
                let n = unsafe {
                    libc::read(device.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len())
                };
                if n <= 0 {
                    break;
                }
                for chunk in buf[..n as usize].chunks_exact(24) {
                    let kind = u16::from_ne_bytes([chunk[16], chunk[17]]);
                    let code = u16::from_ne_bytes([chunk[18], chunk[19]]);
                    let value = i32::from_ne_bytes([chunk[20], chunk[21], chunk[22], chunk[23]]);
                    out.extend(device.raw(kind, code, value));
                }
            }
        }
    }
    /// The game's controller arguments (ES's configureEmulators), as the
    /// full launcher gives them: SDL's index and GUID for each pad.
    pub fn configuration(&self) -> String {
        self.devices
            .iter()
            .take(4)
            .enumerate()
            .map(|(i, d)| {
                let player = i + 1;
                format!(" -p{player}index {i} -p{player}guid {} ", d.guid)
            })
            .collect()
    }
    /// Reads every pad's events into launcher buttons; `pressed` is set by
    /// any fresh press (it ends the idle screen). Pads that fail go away.
    pub fn read(
        &mut self,
        remap: &Remap,
        repeat: &mut Repeat,
        out: &mut Vec<Button>,
        pressed: &mut bool,
    ) {
        let now = Instant::now();
        let mut gone = Vec::new();
        for (index, device) in self.devices.iter_mut().enumerate() {
            let mut buf = [0u8; 24 * 32];
            loop {
                // SAFETY: reads into a local buffer of whole input_event records.
                let n = unsafe {
                    libc::read(device.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len())
                };
                if n <= 0 {
                    if n == 0
                        || std::io::Error::last_os_error().kind() != std::io::ErrorKind::WouldBlock
                    {
                        gone.push(index);
                    }
                    break;
                }
                for chunk in buf[..n as usize].chunks_exact(24) {
                    let kind = u16::from_ne_bytes([chunk[16], chunk[17]]);
                    let code = u16::from_ne_bytes([chunk[18], chunk[19]]);
                    let value = i32::from_ne_bytes([chunk[20], chunk[21], chunk[22], chunk[23]]);
                    device.feed(kind, code, value, remap, repeat, now, out, pressed);
                }
            }
        }
        for index in gone.into_iter().rev() {
            let device = self.devices.remove(index);
            repeat.set_fn(device.id, false);
        }
    }
}

impl Device {
    /// One event for the tester.
    fn raw(&mut self, kind: u16, code: u16, value: i32) -> Option<Input> {
        let scale = |r: Range, v: i32| {
            let half = ((r.max - r.min) / 2).max(1);
            ((v - (r.min + half)) as i64 * 32767 / half as i64).clamp(-32768, 32767) as i16
        };
        match kind {
            EV_KEY if value != 2 => {
                let pad = key_name(code).and_then(Pad::from_evdev)?;
                Some(Input::Button(pad, value == 1))
            }
            EV_ABS => match code {
                0 => Some(Input::Stick(0, scale(self.axes[0], value))),
                1 => Some(Input::Stick(1, scale(self.axes[1], value))),
                3 => Some(Input::Stick(2, scale(self.right[0], value))),
                4 => Some(Input::Stick(3, scale(self.right[1], value))),
                ABS_HAT0X | ABS_HAT0Y => {
                    let (neg, pos) = if code == ABS_HAT0X {
                        (Pad::Left, Pad::Right)
                    } else {
                        (Pad::Up, Pad::Down)
                    };
                    let old = if code == ABS_HAT0X {
                        self.hat.0
                    } else {
                        self.hat.1
                    };
                    if code == ABS_HAT0X {
                        self.hat.0 = value.signum();
                    } else {
                        self.hat.1 = value.signum();
                    }
                    match value.signum() {
                        -1 => Some(Input::Button(neg, true)),
                        1 => Some(Input::Button(pos, true)),
                        _ => Some(Input::Button(if old < 0 { neg } else { pos }, false)),
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn feed(
        &mut self,
        kind: u16,
        code: u16,
        value: i32,
        remap: &Remap,
        repeat: &mut Repeat,
        now: Instant,
        out: &mut Vec<Button>,
        pressed: &mut bool,
    ) {
        match kind {
            EV_KEY if value != 2 => {
                if code == BTN_MODE {
                    repeat.set_fn(self.id, value == 1);
                    return;
                }
                let Some(pad) = key_name(code).and_then(Pad::from_evdev) else {
                    return;
                };
                if value == 1 {
                    *pressed = true;
                }
                let button = (value == 1).then(|| remap.button(pad)).flatten();
                out.extend(repeat.event(Source::PadKey(self.id, code), button, now));
            }
            EV_ABS if code == ABS_HAT0X || code == ABS_HAT0Y => {
                let (axis, negative, positive) = if code == ABS_HAT0X {
                    (&mut self.hat.0, Button::Left, Button::Right)
                } else {
                    (&mut self.hat.1, Button::Up, Button::Down)
                };
                *axis = value.signum();
                if value != 0 {
                    *pressed = true;
                }
                let button = match value.signum() {
                    -1 => Some(negative),
                    1 => Some(positive),
                    _ => None,
                };
                out.extend(repeat.event(Source::Axis(self.id, code), button, now));
            }
            EV_ABS if code == ABS_X || code == ABS_Y => {
                let i = usize::from(code);
                let range = self.axes[i];
                let half = (range.max - range.min) / 2;
                if half <= 0 {
                    return;
                }
                let centred = value - (range.min + half);
                let magnitude = centred.unsigned_abs() as i64 * 100 / half as i64;
                let (negative, positive) = if code == ABS_X {
                    (Button::Left, Button::Right)
                } else {
                    (Button::Up, Button::Down)
                };
                let want = if centred < 0 { negative } else { positive };
                let held = if code == ABS_X {
                    &mut self.stick.0
                } else {
                    &mut self.stick.1
                };
                // Enter above 60 %; keep the same direction down to 40 %.
                let button = if magnitude > 60 || (magnitude >= 40 && *held == Some(want)) {
                    Some(want)
                } else {
                    None
                };
                if button.is_some() && *held != button {
                    *pressed = true;
                }
                *held = button;
                out.extend(repeat.event(Source::Axis(self.id, code), button, now));
            }
            _ => {}
        }
    }
}

/// SDL 2's GUID of an evdev joystick (SDL 2.26 on, the console has
/// 2.32): bus, the CRC-16 of the name, then (with a vendor and a product)
/// vendor, product and version, little-endian, as SDL writes it.
pub fn sdl_guid(bus: u16, vendor: u16, product: u16, version: u16, name: &str) -> String {
    let mut data = [0u8; 16];
    data[0..2].copy_from_slice(&bus.to_le_bytes());
    data[2..4].copy_from_slice(&crc16(name.as_bytes()).to_le_bytes());
    if vendor != 0 && product != 0 {
        data[4..6].copy_from_slice(&vendor.to_le_bytes());
        data[8..10].copy_from_slice(&product.to_le_bytes());
        data[12..14].copy_from_slice(&version.to_le_bytes());
    } else {
        let room = name.len().min(11);
        data[4..4 + room].copy_from_slice(&name.as_bytes()[..room]);
    }
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// SDL_crc16: CRC-16 (polynomial 0xA001, reflected), from 0.
fn crc16(bytes: &[u8]) -> u16 {
    let for_byte = |mut r: u8| {
        let mut crc = 0u16;
        for _ in 0..8 {
            crc = (if (crc ^ u16::from(r)) & 1 != 0 {
                0xA001
            } else {
                0
            }) ^ (crc >> 1);
            r >>= 1;
        }
        crc
    };
    bytes
        .iter()
        .fold(0u16, |crc, b| for_byte((crc as u8) ^ b) ^ (crc >> 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_of_l1_acts_on_release_and_l1_with_a_never() {
        let now = Instant::now();
        let mut r = Repeat::default();
        let l1 = Source::PadKey(1, 0x136);
        let a = Source::PadKey(1, 0x131);
        assert_eq!(r.event(l1, Some(Button::L), now), None);
        assert_eq!(r.event(l1, None, now), Some(Button::L));
        assert_eq!(r.event(l1, Some(Button::L), now), None);
        assert_eq!(r.event(a, Some(Button::A), now), None);
        assert_eq!(r.event(a, None, now), None);
        assert_eq!(r.event(l1, None, now), None);
        assert_eq!(r.event(a, Some(Button::A), now), Some(Button::A));
    }

    #[test]
    fn held_directions_repeat_after_300_then_80_ms() {
        let now = Instant::now();
        let mut r = Repeat::default();
        let down = Source::PadKey(1, 0x221);
        assert_eq!(r.event(down, Some(Button::Down), now), Some(Button::Down));
        assert_eq!(r.poll(now + Duration::from_millis(299)), None);
        assert_eq!(r.poll(now + Duration::from_millis(300)), Some(Button::Down));
        assert_eq!(r.poll(now + Duration::from_millis(379)), None);
        assert_eq!(r.poll(now + Duration::from_millis(380)), Some(Button::Down));
        assert_eq!(r.event(down, None, now), None);
        assert!(!r.holding());
    }

    #[test]
    fn fn_takes_the_shoulders_of_its_pad() {
        let now = Instant::now();
        let mut r = Repeat::default();
        r.set_fn(1, true);
        assert_eq!(
            r.event(Source::PadKey(1, 0x137), Some(Button::R), now),
            None
        );
        assert_eq!(r.event(Source::PadKey(1, 0x137), None, now), None);
        assert_eq!(r.poll(now + Duration::from_secs(1)), None);
    }

    #[test]
    fn the_guid_is_sdls_for_a_usb_pad() {
        // CRC-16/ARC of "123456789" is 0xBB3D.
        assert_eq!(crc16(b"123456789"), 0xbb3d);
        assert_eq!(
            sdl_guid(3, 0x2dc8, 0x3106, 0x0110, ""),
            "03000000c82d00000631000010010000"
        );
        assert!(sdl_guid(0x19, 1, 0x1188, 0x188, "r36s_Gamepad").starts_with("1900"));
    }

    #[test]
    fn evdev_names_are_the_launchers_controls() {
        assert_eq!(key_name(0x131).and_then(Pad::from_evdev), Some(Pad::A));
        assert_eq!(key_name(0x130).and_then(Pad::from_evdev), Some(Pad::B));
        assert_eq!(key_name(0x220).and_then(Pad::from_evdev), Some(Pad::Up));
        assert_eq!(key_name(0x13c).and_then(Pad::from_evdev), Some(Pad::Fn));
        assert_eq!(keyboard_pad(28), Some(Pad::A));
    }
}
