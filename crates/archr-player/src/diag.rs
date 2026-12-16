//! Diagnóstico (S20, F144): what the system reports, read off the render
//! thread, and the sound test's tone. A value that cannot be read is None
//! (the screen draws "—"); nothing is ever made up.
use crate::clicks::ClickOut;
use crate::prefs::Prefs;
use std::cell::RefCell;
use std::net::IpAddr;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// The mini-player over games: archr-osd's process and the player's
/// "Mini-Player nos jogos" switch (`mini_player` of `preferences.json`,
/// which archr-osd reads at each L3+R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiniState {
    /// Running and switched on.
    Active,
    /// The player's switch is off (whether or not the process runs).
    SwitchOff,
    /// Switched on and no archr-osd process.
    NotRunning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub mini: MiniState,
    /// The sound server's kind ("PipeWire").
    pub audio: Option<String>,
    /// The network's name (the SSID, or the interface's when it has none)
    /// and the address of the default route.
    pub wifi: Option<(String, IpAddr)>,
    /// Percent and volts.
    pub battery: Option<(u8, Option<f32>)>,
    /// MHz and degrees Celsius.
    pub cpu: Option<(u32, Option<f32>)>,
    pub brightness: Option<u8>,
    /// Free and total bytes of the roms card.
    pub free: Option<(u64, u64)>,
}

/// The roms folder under the root: whose file system "Espaço livre" is.
const ROMS: &str = "storage/roms";
/// archr-osd's process name (`/proc/<pid>/comm`).
const OSD_COMM: &str = "archr-osd";

fn osd_running(root: &Path) -> bool {
    let Ok(procs) = std::fs::read_dir(root.join("proc")) else {
        return false;
    };
    procs
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
        })
        .any(|e| {
            archr_io::read_utf8(&e.path().join("comm"), 256, archr_io::Symlinks::Follow)
                .is_ok_and(|c| c.trim() == OSD_COMM)
        })
}

/// Everything the screen shows, from `root` (`/` on the console, a fake
/// tree in tests). What lives outside the tree (the sound server, the
/// wireless name, the address) is asked only when `root` is `/`, so a test
/// tree never talks to the machine it runs on.
pub fn read(root: &Path, prefs: &Prefs) -> Status {
    use archr_ui::sysinfo;
    let live = root == Path::new("/");
    let mini = if !prefs.mini_player {
        MiniState::SwitchOff
    } else if osd_running(root) {
        MiniState::Active
    } else {
        MiniState::NotRunning
    };
    let audio = if live {
        pulse_server_name()
            .map(|n| audio_backend(&n))
            .filter(|n| !n.is_empty())
    } else {
        None
    };
    let wifi = (|| {
        let routes = archr_io::read_utf8(
            &root.join("proc/net/route"),
            64 * 1024,
            archr_io::Symlinks::Follow,
        )
        .ok()?;
        let interface = sysinfo::default_interface(&routes);
        if interface.is_empty() || !live {
            return None;
        }
        let ip = crate::lan::lan_ip().ok()?;
        let ssid = sysinfo::ssid(interface);
        Some((
            if ssid.is_empty() {
                interface.to_owned()
            } else {
                ssid
            },
            ip,
        ))
    })();
    let battery =
        archr_ui::status::read_battery(root).map(|b| (b.percent, sysinfo::battery_volts(root)));
    let cpu = sysinfo::cpu_mhz(root).map(|mhz| (mhz, sysinfo::cpu_temp_c(root)));
    Status {
        mini,
        audio,
        wifi,
        battery,
        cpu,
        brightness: sysinfo::backlight_percent(root),
        free: sysinfo::filesystem_free(&root.join(ROMS)),
    }
}

/// "PulseAudio (on PipeWire 1.4.2)" is PipeWire's PulseAudio server: the
/// sound server is PipeWire. A plain PulseAudio says so; any other server
/// gives its own name.
pub fn audio_backend(server_name: &str) -> String {
    let name = server_name.trim();
    let lower = name.to_ascii_lowercase();
    if lower.contains("pipewire") {
        "PipeWire".into()
    } else if lower.contains("pulseaudio") {
        "PulseAudio".into()
    } else {
        name.into()
    }
}

/// The sound server's own name, asked through libpulse (the default
/// server, as every player of the system reaches it); None when it does
/// not answer in a second or two. Blocks: call it off the render thread.
pub fn pulse_server_name() -> Option<String> {
    with_pulse(|context, into: Rc<RefCell<Option<String>>>| {
        let op = context.introspect().get_server_info(move |info| {
            *into.borrow_mut() = info.server_name.as_ref().map(|s| s.to_string());
        });
        Box::new(move || op.get_state())
    })
    .filter(|n| !n.trim().is_empty())
}

/// Connects to the default sound server, runs `ask` (which starts one
/// introspection call filling the cell and returns how to look at its
/// state) and waits for it, two seconds at most.
fn with_pulse<T: 'static>(
    ask: impl FnOnce(
        &libpulse_binding::context::Context,
        Rc<RefCell<Option<T>>>,
    ) -> Box<dyn Fn() -> libpulse_binding::operation::State>,
) -> Option<T> {
    use libpulse_binding::context::{Context, FlagSet, State};
    use libpulse_binding::mainloop::standard::{IterateResult, Mainloop};
    use libpulse_binding::operation::State as OpState;
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut mainloop = Mainloop::new()?;
    let mut context = Context::new(&mainloop, "Archer Player diagnostics")?;
    context.connect(None, FlagSet::NOFLAGS, None).ok()?;
    let step = |mainloop: &mut Mainloop| -> bool {
        match mainloop.iterate(false) {
            IterateResult::Success(_) => {
                std::thread::sleep(Duration::from_millis(4));
                Instant::now() < deadline
            }
            _ => false,
        }
    };
    loop {
        match context.get_state() {
            State::Ready => break,
            State::Failed | State::Terminated => return None,
            _ => {}
        }
        if !step(&mut mainloop) {
            return None;
        }
    }
    let cell: Rc<RefCell<Option<T>>> = Rc::default();
    let state = ask(&context, Rc::clone(&cell));
    while state() == OpState::Running {
        if !step(&mut mainloop) {
            break;
        }
    }
    context.disconnect();
    let found = cell.borrow_mut().take();
    found
}

/// The sound test: one second, stereo, interleaved (left, right): 0.5 s of
/// 440 Hz in the left channel, then 0.5 s in the right, at -12 dBFS with
/// 10 ms fades at each end of each half. `rate` in Hz.
pub fn tone(rate: u32) -> Vec<i16> {
    const HZ: f64 = 440.;
    let amp = 32767. * 10f64.powf(-12. / 20.);
    let half = (rate / 2) as usize;
    let fade = (rate / 100).max(1) as usize;
    let mut out = vec![0i16; 2 * rate as usize];
    for n in 0..half {
        let edge = n.min(half - 1 - n);
        let env = (edge as f64 / fade as f64).min(1.);
        let s = (amp * env * (std::f64::consts::TAU * HZ * n as f64 / f64::from(rate)).sin())
            .round() as i16;
        out[2 * n] = s;
        out[2 * (half + n) + 1] = s;
    }
    out
}

/// `samples` (stereo, 16-bit, interleaved) as a WAV file's bytes.
pub fn wav(rate: u32, samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + samples.len() * 2);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 4).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&s.to_le_bytes());
    }
    w
}

/// The sound server's default output as the volume keys leave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sink {
    /// 0-100 (the average of the channels; above 100 is clipped to it).
    pub volume: u8,
    pub muted: bool,
}

/// Reads the sink now (blocks a little: off the render thread).
pub type SinkSource = Arc<dyn Fn() -> Option<Sink> + Send + Sync>;

/// The default sink's volume and mute through libpulse; None when the
/// server does not answer.
pub fn pulse_sink() -> Option<Sink> {
    use libpulse_binding::volume::Volume;
    let info = with_pulse(|context, into: Rc<RefCell<Option<Sink>>>| {
        let op = context
            .introspect()
            .get_sink_info_by_name("@DEFAULT_SINK@", move |r| {
                if let libpulse_binding::callbacks::ListResult::Item(i) = r {
                    let avg = i.volume.avg().0 as f64 / f64::from(Volume::NORMAL.0);
                    *into.borrow_mut() = Some(Sink {
                        volume: (avg * 100.).round().clamp(0., 100.) as u8,
                        muted: i.mute,
                    });
                }
            });
        Box::new(move || op.get_state())
    });
    info
}

/// The sample rate of the test's tone: the key sounds' mixer opens at it.
pub const TONE_RATE: u32 = 44_100;
/// The tone's length.
pub const TONE_SECS: u64 = 1;

/// Reads the status off the render thread.
pub type Source = Arc<dyn Fn(&Path, &Prefs) -> Status + Send + Sync>;
/// The output the sound test plays on: the key sounds' mixer, shared.
pub type Out = Arc<Mutex<dyn ClickOut + Send>>;

/// A [`ClickOut`] over a shared one: the key sounds and the sound test go
/// through the same SDL_mixer thread, so one output is ever open.
pub struct Shared(pub Out);

impl ClickOut for Shared {
    fn play(&mut self, file: &Path, volume: u8) {
        if let Ok(mut out) = self.0.lock() {
            out.play(file, volume);
        }
    }
    fn quiet(&mut self) {
        if let Ok(mut out) = self.0.lock() {
            out.quiet();
        }
    }
}

/// Nowhere: captures and tests that bring no sound.
pub struct Silent;

impl ClickOut for Silent {
    fn play(&mut self, _: &Path, _: u8) {}
    fn quiet(&mut self) {}
}

/// What S20 reaches outside the app: the reader of the system and the
/// sound's output.
#[derive(Clone)]
pub struct Env {
    pub source: Source,
    pub out: Out,
    /// The sound server's volume and mute, read when the test starts.
    pub sink: SinkSource,
}

impl Env {
    /// The console's: the real readers, `out` the mixer.
    pub fn system(out: Out) -> Self {
        Env {
            source: Arc::new(read),
            out,
            sink: Arc::new(pulse_sink),
        }
    }

    /// Nothing: no sound, the readers over whatever root the context has.
    pub fn offline() -> Self {
        Env {
            source: Arc::new(read),
            out: Arc::new(Mutex::new(Silent)),
            sink: Arc::new(|| None),
        }
    }
}
