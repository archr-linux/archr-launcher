//! The handheld's pads read straight from evdev for the mini-player (F139):
//! L3+R3 opens the card over anything, and while it is open the pads are
//! grabbed (EVIOCGRAB) so the game under it sees no presses.
//!
//! Safety, since this runs during games:
//! - closed, the pads are only read: non-blocking, never grabbed, and the
//!   fds ask the kernel for keys and the hat only (EVIOCSMASK), so moving a
//!   stick does not wake the OSD;
//! - the grab is taken only once every key of that pad is up (the game saw
//!   L3 and R3 go up, nothing stays held in it) and every path that ends it
//!   releases it: `grab(false)`, a pad that fails or goes away, a grab that
//!   fails, and `Drop` (the kernel also drops it when the fd closes, so a
//!   killed OSD never leaves it behind);
//! - nothing is ever written to an input device.
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    path::Path,
    time::Duration,
};

/// What the card reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKey {
    L3R3,
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    /// BTN_WEST, the launcher's Y.
    Y,
    Start,
    L2,
    R2,
}

/// L3 and R3 count as one chord when pressed this close together.
pub const CHORD: Duration = Duration::from_millis(150);

const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;
const BTN_SOUTH: u16 = 0x130;
const BTN_EAST: u16 = 0x131;
const BTN_WEST: u16 = 0x134;
const BTN_TL2: u16 = 0x138;
const BTN_TR2: u16 = 0x139;
const BTN_START: u16 = 0x13b;
const BTN_THUMBL: u16 = 0x13d;
const BTN_THUMBR: u16 = 0x13e;
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;
const KEY_MAX: usize = 0x2ff;

/// One evdev event; `at` is the kernel's timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawEvent {
    pub at: Duration,
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

/// One pad's events to keys: the launcher's evdev names (BTN_EAST is A,
/// BTN_SOUTH is B, as archr-ui's pad table), presses only, no autorepeat.
#[derive(Default)]
struct Decoder {
    l3: Option<Duration>,
    r3: Option<Duration>,
    /// Both sticks were up since the last chord: holding them does not
    /// open and close the card over and over (F139's debounce).
    spent: bool,
    hat: (i32, i32),
    /// Keys and hat axes down now: the grab waits until none is.
    held: Vec<u16>,
}

impl Decoder {
    fn feed(&mut self, e: RawEvent, out: &mut Vec<PadKey>) {
        match (e.kind, e.code) {
            (EV_ABS, ABS_HAT0X | ABS_HAT0Y) => {
                let value = e.value.signum();
                let (old, keys) = if e.code == ABS_HAT0X {
                    (&mut self.hat.0, [PadKey::Left, PadKey::Right])
                } else {
                    (&mut self.hat.1, [PadKey::Up, PadKey::Down])
                };
                if value != *old && value != 0 {
                    out.push(keys[usize::from(value > 0)]);
                }
                *old = value;
                self.held.retain(|&c| c != e.code);
                if value != 0 {
                    self.held.push(e.code);
                }
            }
            (EV_KEY, code) => {
                match e.value {
                    0 => self.held.retain(|&c| c != code),
                    1 if !self.held.contains(&code) => self.held.push(code),
                    _ => {}
                }
                if code == BTN_THUMBL || code == BTN_THUMBR {
                    self.stick(code, e, out);
                    return;
                }
                if e.value != 1 {
                    return;
                }
                let key = match code {
                    BTN_DPAD_UP => PadKey::Up,
                    BTN_DPAD_DOWN => PadKey::Down,
                    BTN_DPAD_LEFT => PadKey::Left,
                    BTN_DPAD_RIGHT => PadKey::Right,
                    BTN_EAST => PadKey::A,
                    BTN_SOUTH => PadKey::B,
                    BTN_WEST => PadKey::Y,
                    BTN_START => PadKey::Start,
                    BTN_TL2 => PadKey::L2,
                    BTN_TR2 => PadKey::R2,
                    _ => return,
                };
                out.push(key);
            }
            _ => {}
        }
    }

    fn stick(&mut self, code: u16, e: RawEvent, out: &mut Vec<PadKey>) {
        let (this, other) = if code == BTN_THUMBL {
            (&mut self.l3, self.r3)
        } else {
            (&mut self.r3, self.l3)
        };
        match e.value {
            0 => {
                *this = None;
                if self.l3.is_none() && self.r3.is_none() {
                    self.spent = false;
                }
            }
            1 => {
                *this = Some(e.at);
                if let Some(other) = other {
                    if !self.spent && e.at.saturating_sub(other) <= CHORD {
                        self.spent = true;
                        out.push(PadKey::L3R3);
                    }
                }
            }
            _ => {}
        }
    }
}

/// An input device the pads read from: the real evdev node, or a test's.
pub trait Device: Sized {
    /// Appends what is waiting without blocking; an error means the device
    /// is gone (or broken) and is dropped.
    fn read(&mut self, out: &mut Vec<RawEvent>) -> io::Result<()>;
    /// EVIOCGRAB.
    fn set_grab(&mut self, on: bool) -> io::Result<()>;
    /// For poll; -1 when there is none.
    fn fd(&self) -> RawFd;
    /// The devices that appeared since, given the ids already open.
    fn scan(_known: &[u64]) -> Vec<(u64, Self)> {
        Vec::new()
    }
}

struct Slot<D> {
    id: u64,
    dev: D,
    decoder: Decoder,
    grabbed: bool,
}

pub struct Pads<D: Device = Evdev> {
    slots: Vec<Slot<D>>,
    /// The grab was asked for: pads join it once their keys are up.
    want: bool,
    /// A pad went away or refused the grab while it was wanted.
    lost: bool,
    /// inotify on /dev/input (real pads only).
    watch: Option<OwnedFd>,
    events: Vec<RawEvent>,
}

impl<D: Device> Pads<D> {
    pub fn with(devices: Vec<(u64, D)>) -> Self {
        let mut pads = Self {
            slots: Vec::new(),
            want: false,
            lost: false,
            watch: None,
            events: Vec::new(),
        };
        pads.add(devices);
        pads
    }

    fn add(&mut self, devices: Vec<(u64, D)>) {
        for (id, dev) in devices {
            self.slots.push(Slot {
                id,
                dev,
                decoder: Decoder::default(),
                grabbed: false,
            });
        }
    }

    /// The fds to poll: the hotplug watch and every pad.
    pub fn fds(&self) -> impl Iterator<Item = RawFd> + '_ {
        self.watch
            .as_ref()
            .map(AsRawFd::as_raw_fd)
            .into_iter()
            .chain(self.slots.iter().map(|s| s.dev.fd()))
            .filter(|&fd| fd >= 0)
    }

    /// The keys pressed since the last call, from every pad; pads plugged
    /// in since join (and are grabbed if the grab is on), pads gone leave.
    pub fn read(&mut self) -> Vec<PadKey> {
        if let Some(watch) = &self.watch {
            if drain_fd(watch.as_raw_fd()) {
                let known: Vec<u64> = self.slots.iter().map(|s| s.id).collect();
                self.add(D::scan(&known));
            }
        }
        let mut keys = Vec::new();
        let mut n = 0;
        while n < self.slots.len() {
            let slot = &mut self.slots[n];
            self.events.clear();
            if let Err(e) = slot.dev.read(&mut self.events) {
                eprintln!("archr-osd: pad gone: {e}");
                let mut slot = self.slots.remove(n);
                if slot.grabbed {
                    // The fd is closed right after, which ends the grab
                    // anyway; this only says it in time.
                    let _ = slot.dev.set_grab(false);
                }
                self.lost |= self.want;
                continue;
            }
            for &e in &self.events {
                slot.decoder.feed(e, &mut keys);
            }
            n += 1;
        }
        if self.want {
            self.join();
        }
        keys
    }

    /// Grabs the wanted pads whose keys are all up; a refusal releases
    /// everything.
    fn join(&mut self) {
        let mut failed = false;
        for slot in &mut self.slots {
            if slot.grabbed || !slot.decoder.held.is_empty() {
                continue;
            }
            match slot.dev.set_grab(true) {
                Ok(()) => slot.grabbed = true,
                Err(e) => {
                    eprintln!("archr-osd: pad grab: {e}");
                    failed = true;
                    break;
                }
            }
        }
        if failed {
            let _ = self.grab(false);
            self.lost = true;
        }
    }

    /// On: every pad is grabbed now, or as soon as its keys are up. Off:
    /// every grab is released now (each pad is tried even if one fails).
    pub fn grab(&mut self, on: bool) -> io::Result<()> {
        self.want = on;
        if on {
            self.lost = false;
            self.join();
            if self.lost {
                return Err(io::Error::other("a pad refused the grab"));
            }
            return Ok(());
        }
        let mut result = Ok(());
        for slot in self.slots.iter_mut().filter(|s| s.grabbed) {
            slot.grabbed = false;
            if let Err(e) = slot.dev.set_grab(false) {
                result = Err(e);
            }
        }
        result
    }

    /// Some pad is grabbed now.
    pub fn grabbed(&self) -> bool {
        self.slots.iter().any(|s| s.grabbed)
    }

    /// A pad went away or refused the grab since the last call, while the
    /// grab was wanted: the card must close.
    pub fn take_lost(&mut self) -> bool {
        std::mem::take(&mut self.lost)
    }
}

impl<D: Device> Drop for Pads<D> {
    fn drop(&mut self) {
        let _ = self.grab(false);
    }
}

impl Pads<Evdev> {
    /// Every pad with L3 and R3 under /dev/input, watched for hotplug.
    pub fn open() -> Self {
        let mut pads = Self::with(Evdev::scan(&[]));
        // SAFETY: plain syscalls; the fd is owned right after.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd >= 0 {
            // SAFETY: inotify_init1 returned a new fd.
            let watch = unsafe { OwnedFd::from_raw_fd(fd) };
            let dir = c"/dev/input";
            let mask = libc::IN_CREATE | libc::IN_ATTRIB | libc::IN_MOVED_TO;
            // SAFETY: valid fd and NUL-terminated path.
            if unsafe { libc::inotify_add_watch(fd, dir.as_ptr(), mask) } >= 0 {
                pads.watch = Some(watch);
            }
        }
        pads
    }
}

/// Reads everything waiting on a non-blocking fd; true if anything was.
fn drain_fd(fd: RawFd) -> bool {
    let mut buf = [0u8; 4096];
    let mut any = false;
    loop {
        // SAFETY: buf is valid for its length.
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            return any;
        }
        any = true;
    }
}

const fn ioc(dir: u32, nr: u32, size: usize) -> libc::c_ulong {
    ((dir << 30) | ((size as u32) << 16) | ((b'E' as u32) << 8) | nr) as libc::c_ulong
}
const EVIOCGRAB: libc::c_ulong = ioc(1, 0x90, std::mem::size_of::<libc::c_int>());
const EVIOCSMASK: libc::c_ulong = ioc(1, 0x93, 16);
const fn eviocgbit(kind: u32, len: usize) -> libc::c_ulong {
    ioc(2, 0x20 + kind, len)
}

#[repr(C)]
struct InputMask {
    kind: u32,
    codes_size: u32,
    codes_ptr: u64,
}

/// A real /dev/input/event* node, opened read-only and non-blocking.
pub struct Evdev {
    fd: OwnedFd,
}

impl Evdev {
    /// The node if it is a pad with L3 and R3.
    fn open(path: &Path) -> Option<(u64, Self)> {
        use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
        let id = std::fs::metadata(path).ok()?.rdev();
        let mut name = path.as_os_str().as_bytes().to_vec();
        name.push(0);
        // SAFETY: NUL-terminated path.
        let fd = unsafe {
            libc::open(
                name.as_ptr().cast(),
                libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return None;
        }
        // SAFETY: open returned a new fd.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let mut keys = [0u8; KEY_MAX / 8 + 1];
        // SAFETY: the buffer is as long as the size in the request.
        let n = unsafe {
            libc::ioctl(
                fd.as_raw_fd(),
                eviocgbit(u32::from(EV_KEY), keys.len()),
                keys.as_mut_ptr(),
            )
        };
        let has = |code: u16| keys[usize::from(code / 8)] & (1 << (code % 8)) != 0;
        if n < 0 || !has(BTN_THUMBL) || !has(BTN_THUMBR) {
            return None;
        }
        // Only the hat of the axes: sticks moving in a game do not wake us.
        let mut abs = [0u8; 8];
        abs[usize::from(ABS_HAT0X / 8)] |= 1 << (ABS_HAT0X % 8);
        abs[usize::from(ABS_HAT0Y / 8)] |= 1 << (ABS_HAT0Y % 8);
        let mask = InputMask {
            kind: u32::from(EV_ABS),
            codes_size: abs.len() as u32,
            codes_ptr: abs.as_ptr() as u64,
        };
        // SAFETY: mask points at a live buffer of codes_size bytes. Only
        // this fd's own view changes; an older kernel just refuses it.
        unsafe { libc::ioctl(fd.as_raw_fd(), EVIOCSMASK, &mask) };
        Some((id, Self { fd }))
    }
}

impl Device for Evdev {
    fn read(&mut self, out: &mut Vec<RawEvent>) -> io::Result<()> {
        const SIZE: usize = std::mem::size_of::<libc::input_event>();
        // SAFETY: input_event is plain data; all zeroes is valid.
        let mut buf: [libc::input_event; 32] = unsafe { std::mem::zeroed() };
        loop {
            // SAFETY: buf is valid for its whole size.
            let n = unsafe {
                libc::read(
                    self.fd.as_raw_fd(),
                    buf.as_mut_ptr().cast(),
                    std::mem::size_of_val(&buf),
                )
            };
            if n < 0 {
                let e = io::Error::last_os_error();
                return match e.kind() {
                    io::ErrorKind::WouldBlock => Ok(()),
                    io::ErrorKind::Interrupted => continue,
                    _ => Err(e),
                };
            }
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            for e in &buf[..n as usize / SIZE] {
                out.push(RawEvent {
                    at: Duration::new(e.time.tv_sec.max(0) as u64, 0)
                        + Duration::from_micros(e.time.tv_usec.max(0) as u64),
                    kind: e.type_,
                    code: e.code,
                    value: e.value,
                });
            }
        }
    }

    fn set_grab(&mut self, on: bool) -> io::Result<()> {
        // SAFETY: EVIOCGRAB takes an int by value.
        let r = unsafe { libc::ioctl(self.fd.as_raw_fd(), EVIOCGRAB, libc::c_int::from(on)) };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    fn scan(known: &[u64]) -> Vec<(u64, Self)> {
        let Ok(dir) = std::fs::read_dir("/dev/input") else {
            return Vec::new();
        };
        let mut found: Vec<(u64, Self)> = Vec::new();
        for entry in dir.flatten() {
            let path = entry.path();
            let event = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("event"));
            if !event {
                continue;
            }
            use std::os::unix::fs::MetadataExt;
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if known.contains(&meta.rdev()) || found.iter().any(|f| f.0 == meta.rdev()) {
                continue;
            }
            if let Some(pad) = Self::open(&path) {
                found.push(pad);
            }
        }
        found
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! Pads with no kernel: a script of events per read and a log of every
    //! grab ioctl.
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    pub type Log = Rc<RefCell<Vec<String>>>;
    /// What each read returns, in order.
    pub type Script = Rc<RefCell<VecDeque<io::Result<Vec<RawEvent>>>>>;

    pub struct Fake {
        pub name: &'static str,
        pub log: Log,
        pub script: Script,
        pub refuse_grab: bool,
    }

    impl Device for Fake {
        fn read(&mut self, out: &mut Vec<RawEvent>) -> io::Result<()> {
            match self.script.borrow_mut().pop_front() {
                Some(Ok(events)) => {
                    out.extend(events);
                    Ok(())
                }
                Some(Err(e)) => Err(e),
                None => Ok(()),
            }
        }
        fn set_grab(&mut self, on: bool) -> io::Result<()> {
            if on && self.refuse_grab {
                self.log
                    .borrow_mut()
                    .push(format!("{} grab refused", self.name));
                return Err(io::Error::from_raw_os_error(libc::EBUSY));
            }
            let word = if on { "grab" } else { "ungrab" };
            self.log.borrow_mut().push(format!("{} {word}", self.name));
            Ok(())
        }
        fn fd(&self) -> RawFd {
            -1
        }
    }

    pub fn key(ms: u64, code: u16, value: i32) -> RawEvent {
        RawEvent {
            at: Duration::from_millis(ms),
            kind: EV_KEY,
            code,
            value,
        }
    }

    /// One pad and the handles to drive it.
    pub fn pad(name: &'static str, log: &Log) -> (Fake, Script) {
        let script = Rc::new(RefCell::new(VecDeque::new()));
        (
            Fake {
                name,
                log: log.clone(),
                script: script.clone(),
                refuse_grab: false,
            },
            script,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::fake::*;
    use super::*;

    fn one_pad() -> (Pads<Fake>, Log, Script) {
        let log = Log::default();
        let (dev, script) = pad("pad0", &log);
        (Pads::with(vec![(1, dev)]), log, script)
    }

    #[test]
    fn l3r3_within_150ms_opens() {
        let (mut pads, _, script) = one_pad();
        script
            .borrow_mut()
            .push_back(Ok(vec![key(1000, BTN_THUMBL, 1), key(1140, BTN_THUMBR, 1)]));
        assert_eq!(pads.read(), vec![PadKey::L3R3]);
        // Held, the chord does not repeat; up and down again it does.
        script.borrow_mut().push_back(Ok(vec![
            key(1300, BTN_THUMBR, 0),
            key(1310, BTN_THUMBR, 1),
            key(1400, BTN_THUMBL, 0),
            key(1405, BTN_THUMBR, 0),
            key(2000, BTN_THUMBR, 1),
            key(2010, BTN_THUMBL, 1),
        ]));
        assert_eq!(pads.read(), vec![PadKey::L3R3]);
    }

    #[test]
    fn l3_then_r3_late_does_not_open() {
        let (mut pads, _, script) = one_pad();
        script
            .borrow_mut()
            .push_back(Ok(vec![key(1000, BTN_THUMBL, 1), key(1151, BTN_THUMBR, 1)]));
        assert_eq!(pads.read(), vec![]);
        // Autorepeat (value 2) is no press.
        script.borrow_mut().push_back(Ok(vec![
            key(1200, BTN_THUMBL, 2),
            key(1210, BTN_DPAD_DOWN, 1),
            key(1250, BTN_DPAD_DOWN, 2),
        ]));
        assert_eq!(pads.read(), vec![PadKey::Down]);
    }

    #[test]
    fn keys_follow_the_launchers_evdev_names_and_the_hat() {
        let (mut pads, _, script) = one_pad();
        let hat = |code, value| RawEvent {
            at: Duration::ZERO,
            kind: EV_ABS,
            code,
            value,
        };
        script.borrow_mut().push_back(Ok(vec![
            key(0, BTN_EAST, 1),
            key(0, BTN_SOUTH, 1),
            key(0, BTN_WEST, 1),
            key(0, BTN_START, 1),
            key(0, BTN_TL2, 1),
            key(0, BTN_TR2, 1),
            hat(ABS_HAT0Y, -1),
            hat(ABS_HAT0Y, -1),
            hat(ABS_HAT0Y, 0),
            hat(ABS_HAT0X, 1),
        ]));
        assert_eq!(
            pads.read(),
            [
                PadKey::A,
                PadKey::B,
                PadKey::Y,
                PadKey::Start,
                PadKey::L2,
                PadKey::R2,
                PadKey::Up,
                PadKey::Right
            ]
        );
    }

    #[test]
    fn grab_released_on_drop() {
        let log = Log::default();
        let (a, _) = pad("pad0", &log);
        let (b, _) = pad("pad1", &log);
        let mut pads = Pads::with(vec![(1, a), (2, b)]);
        pads.grab(true).unwrap();
        assert!(pads.grabbed());
        drop(pads);
        assert_eq!(
            *log.borrow(),
            ["pad0 grab", "pad1 grab", "pad0 ungrab", "pad1 ungrab"]
        );
    }

    #[test]
    fn grab_released_on_unwind() {
        let log = Log::default();
        let (a, _) = pad("pad0", &log);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut pads = Pads::with(vec![(1, a)]);
            pads.grab(true).unwrap();
            panic!("something broke while the card was open");
        }));
        assert!(panicked.is_err());
        assert_eq!(*log.borrow(), ["pad0 grab", "pad0 ungrab"]);
    }

    #[test]
    fn grab_waits_for_the_chord_to_be_released() {
        let (mut pads, log, script) = one_pad();
        script
            .borrow_mut()
            .push_back(Ok(vec![key(0, BTN_THUMBL, 1), key(20, BTN_THUMBR, 1)]));
        assert_eq!(pads.read(), [PadKey::L3R3]);
        pads.grab(true).unwrap();
        // The game must see L3 and R3 go up: no grab while they are down.
        assert!(!pads.grabbed());
        script
            .borrow_mut()
            .push_back(Ok(vec![key(300, BTN_THUMBL, 0)]));
        pads.read();
        assert!(!pads.grabbed());
        script
            .borrow_mut()
            .push_back(Ok(vec![key(320, BTN_THUMBR, 0)]));
        pads.read();
        assert!(pads.grabbed());
        pads.grab(false).unwrap();
        assert!(!pads.grabbed());
        assert_eq!(*log.borrow(), ["pad0 grab", "pad0 ungrab"]);
        // Closed: nothing is grabbed again, whatever is pressed.
        script
            .borrow_mut()
            .push_back(Ok(vec![key(400, BTN_SOUTH, 1), key(450, BTN_SOUTH, 0)]));
        pads.read();
        assert_eq!(log.borrow().len(), 2);
    }

    #[test]
    fn a_pad_removed_while_grabbed_releases_and_is_reported() {
        let log = Log::default();
        let (a, script_a) = pad("pad0", &log);
        let (b, _) = pad("pad1", &log);
        let mut pads = Pads::with(vec![(1, a), (2, b)]);
        pads.grab(true).unwrap();
        script_a
            .borrow_mut()
            .push_back(Err(io::Error::from_raw_os_error(libc::ENODEV)));
        pads.read();
        assert!(pads.take_lost());
        assert!(!pads.take_lost());
        // The one left is still grabbed until the card closes.
        assert!(pads.grabbed());
        pads.grab(false).unwrap();
        assert_eq!(
            *log.borrow(),
            ["pad0 grab", "pad1 grab", "pad0 ungrab", "pad1 ungrab"]
        );
        // Closed, a pad going away is nothing to report.
        let (c, script_c) = pad("pad2", &log);
        let mut pads = Pads::with(vec![(3, c)]);
        script_c
            .borrow_mut()
            .push_back(Err(io::Error::from_raw_os_error(libc::ENODEV)));
        pads.read();
        assert!(!pads.take_lost());
    }

    #[test]
    fn a_refused_grab_releases_every_pad() {
        let log = Log::default();
        let (a, _) = pad("pad0", &log);
        let (mut b, _) = pad("pad1", &log);
        b.refuse_grab = true;
        let mut pads = Pads::with(vec![(1, a), (2, b)]);
        assert!(pads.grab(true).is_err());
        assert!(!pads.grabbed());
        assert!(pads.take_lost());
        assert_eq!(
            *log.borrow(),
            ["pad0 grab", "pad1 grab refused", "pad0 ungrab"]
        );
    }
}
