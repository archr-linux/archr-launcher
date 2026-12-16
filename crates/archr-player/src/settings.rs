//! The player's own settings (KPlayer's `settings.cfg` fields this plan
//! covers, OPT ids 0, 1, 4, 12, 16, 80, 81): one small JSON file written
//! atomically when a value changes, never per frame. The daemon is the
//! source of truth while it runs; the app keeps the choices across runs and
//! sends them again whenever it (re)connects ([`commands`]).
use archr_player_proto::{Aspect, Command, Repeat, SleepAction};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const SETTINGS_PATH: &str = "/storage/.config/arch-player/settings.json";
/// A settings file is a few hundred bytes; a bigger one is not ours.
const MAX_FILE: u64 = 64 * 1024;

/// The equalizer presets in the daemon's order (`archr_playerd::eq::PRESETS`,
/// VLC 3's 18), named `player.eq.<id>`.
pub const EQ_PRESETS: [&str; 18] = [
    "flat",
    "classical",
    "club",
    "dance",
    "fullbass",
    "fullbasstreble",
    "fulltreble",
    "headphones",
    "largehall",
    "live",
    "party",
    "pop",
    "reggae",
    "rock",
    "ska",
    "soft",
    "softrock",
    "techno",
];
/// KPlayer's option 0 of the equalizer: no filter at all ("Desativado").
/// The daemon knows it as "flat" (VLC's flat preset is unity gain).
pub const EQ_OFF: &str = "off";

/// The sleep timer's values (F045, `archr_playerd::sleep::SLEEP_MINUTES`).
pub const SLEEP_MINUTES: [u32; 7] = [0, 15, 30, 45, 60, 90, 120];

/// Speed: 0.50x to 2.00x in steps of 0.25 (F047, KPlayer's OPT 0).
pub const SPEED_MIN: f32 = 0.5;
pub const SPEED_MAX: f32 = 2.0;
pub const SPEED_STEP: f32 = 0.25;

/// Brightness: 10 % to 100 % in steps of 10 (F146, KPlayer's OPT 81).
pub const BRIGHTNESS_MIN: u8 = 10;
pub const BRIGHTNESS_STEP: u8 = 10;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// [`EQ_OFF`] or one of [`EQ_PRESETS`].
    pub eq: String,
    pub speed: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// The last level the player set (the system keeps the real one).
    pub brightness: u8,
    pub sleep_action: SleepAction,
    /// "Formato da imagem" (KPlayer's `fit`).
    pub aspect: Aspect,
    /// The sleep timer's last choice; not kept (KPlayer keeps none).
    #[serde(skip)]
    pub sleep_minutes: u32,
    /// "Travar controles" of the video (OPT 88); not kept.
    #[serde(skip)]
    pub locked: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            eq: EQ_OFF.into(),
            speed: 1.0,
            shuffle: false,
            repeat: Repeat::Off,
            brightness: 80,
            sleep_action: SleepAction::Pause,
            aspect: Aspect::Original,
            sleep_minutes: 0,
            locked: false,
        }
    }
}

impl Settings {
    /// The file at `p`, or the defaults when it is missing, unreadable or
    /// not ours; a value out of range falls back to its default alone.
    pub fn load(p: &Path) -> Self {
        let mut text = String::new();
        let read = fs::File::open(p).and_then(|f| f.take(MAX_FILE).read_to_string(&mut text));
        if read.is_err() {
            return Self::default();
        }
        match serde_json::from_str::<Settings>(&text) {
            Ok(s) => s.checked(),
            Err(e) => {
                log::warn!("Archer Player: {}: {e}; defaults used", p.display());
                Self::default()
            }
        }
    }

    /// Writes the file (a temp file renamed over the old one).
    pub fn save(&self, p: &Path) -> io::Result<()> {
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let write = || -> io::Result<()> {
            let mut out = fs::File::create(&tmp)?;
            let text = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
            out.write_all(&text)?;
            out.write_all(b"\n")?;
            out.sync_all()
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        fs::rename(&tmp, p)
    }

    /// Every value inside its range (a hand-edited file).
    fn checked(mut self) -> Self {
        let d = Self::default();
        if self.eq != EQ_OFF && !EQ_PRESETS.contains(&self.eq.as_str()) {
            self.eq = d.eq;
        }
        let steps = (self.speed - SPEED_MIN) / SPEED_STEP;
        if !(SPEED_MIN..=SPEED_MAX).contains(&self.speed) || (steps - steps.round()).abs() > 1e-3 {
            self.speed = d.speed;
        }
        if !(BRIGHTNESS_MIN..=100).contains(&self.brightness)
            || !self.brightness.is_multiple_of(BRIGHTNESS_STEP)
        {
            self.brightness = d.brightness;
        }
        self
    }

    /// The preset id the daemon takes for [`Settings::eq`].
    pub fn eq_preset(&self) -> &str {
        if self.eq == EQ_OFF {
            "flat"
        } else {
            &self.eq
        }
    }

    /// The commands that bring a daemon to these settings.
    pub fn commands(&self) -> [Command; 4] {
        [
            Command::SetShuffle { on: self.shuffle },
            Command::SetRepeat { mode: self.repeat },
            Command::SetSpeed { speed: self.speed },
            Command::SetEq {
                preset: self.eq_preset().into(),
            },
        ]
    }
}

/// `speed` one step up (`up`) or down, wrapping at the ends (KPlayer's
/// option cycles).
pub fn step_speed(speed: f32, up: bool) -> f32 {
    let n = ((SPEED_MAX - SPEED_MIN) / SPEED_STEP).round() as i32 + 1;
    let at = ((speed - SPEED_MIN) / SPEED_STEP).round() as i32;
    let next = (at + if up { 1 } else { -1 }).rem_euclid(n);
    SPEED_MIN + next as f32 * SPEED_STEP
}

/// Off, repeat the track, repeat the queue, off (OPT 4).
pub fn next_repeat(r: Repeat, up: bool) -> Repeat {
    const ORDER: [Repeat; 3] = [Repeat::Off, Repeat::One, Repeat::All];
    let at = ORDER.iter().position(|o| *o == r).unwrap_or(0) as i32;
    ORDER[(at + if up { 1 } else { -1 }).rem_euclid(3) as usize]
}

/// Original, fill, stretch (OPT 1).
pub fn next_aspect(a: Aspect, up: bool) -> Aspect {
    const ORDER: [Aspect; 3] = [Aspect::Original, Aspect::Fill, Aspect::Stretch];
    let at = ORDER.iter().position(|o| *o == a).unwrap_or(0) as i32;
    ORDER[(at + if up { 1 } else { -1 }).rem_euclid(3) as usize]
}
