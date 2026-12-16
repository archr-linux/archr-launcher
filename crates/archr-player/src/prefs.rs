//! `preferences.json`: the player's choices that are not playback
//! settings (those are `settings.rs`, KPlayer's `settings.cfg`). Created
//! with the home's layout (F154); the notices, the 18+ gate, the switches
//! and the first run add their fields, each with `serde(default)`, so an
//! older file still loads. A file that does not read as a whole gives the
//! defaults: nothing accepted and the 18+ section locked.
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const PREFS_PATH: &str = "/storage/.config/arch-player/preferences.json";
/// The largest file read; a bigger one is not ours.
pub const PREFS_LIMIT: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// F154: the weather card on top and the player at the bottom (S06b).
    pub home_inverted: bool,
    /// F004: the version of the Rádio Online notice accepted (S03a); 0 is
    /// never. Asked again when it is not
    /// [`crate::screens::notices::NOTICE_VERSION`].
    pub notice_radio: u32,
    /// F004: the same for the IPTV notice (S03b).
    pub notice_iptv: u32,
    /// F102, F103: the 18+ section's gate and its PIN.
    pub adult: AdultPrefs,
    /// F153: Adaptação de tela.
    pub display: crate::layout::Display,
    /// F006: "Mini-Player nos jogos" (on by default, owner's decision 4).
    /// archr-osd reads this key at each L3+R3 (`archr-osd/src/mini.rs`,
    /// `mini_enabled`): keep its name.
    pub mini_player: bool,
    /// F156: "Sons das teclas", the theme's navigation sounds (on).
    pub key_sounds: bool,
    /// F065, F062-F064: the screensaver (S10h, S17).
    pub saver: SaverPrefs,
    /// F002, F161: the welcome (S01) was finished with Começar.
    pub onboarding_done: bool,
    /// F007, F162: the commands (S04) were shown once.
    pub tutorial_done: bool,
    /// F008, F162: the version whose news (S05) were last closed ("" is
    /// none).
    pub seen_version: String,
    /// Qualidade padrão (S10b); None follows the chip
    /// ([`crate::quality::device_default`]).
    pub quality: Option<crate::quality::Quality>,
    /// F108: the news sources turned off (S10, Notícias); none is all on.
    pub news: crate::news::NewsPrefs,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            home_inverted: false,
            notice_radio: 0,
            notice_iptv: 0,
            adult: AdultPrefs::default(),
            display: crate::layout::Display::Auto,
            mini_player: true,
            key_sounds: true,
            saver: SaverPrefs::default(),
            onboarding_done: false,
            tutorial_done: false,
            seen_version: String::new(),
            quality: None,
            news: crate::news::NewsPrefs::default(),
        }
    }
}

/// The screensaver's choices (KPlayer's `ss_timeout_idx`, `ss_viz_style`,
/// `ss_show_clock`, `ss_show_lyrics`, with its defaults: 30 s, Auto, both
/// overlays on).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SaverPrefs {
    /// Idle time before it starts; None is "Desativado". Kept in seconds.
    #[serde(with = "secs")]
    pub after: Option<std::time::Duration>,
    /// The style's place in [`crate::viz::Style::ALL`]; None is Auto (a
    /// new one every [`crate::screens::screensaver::AUTO_EVERY`]).
    pub style: Option<usize>,
    /// "Relógio, data e clima".
    pub clock: bool,
    /// "Letras sobre o visualizador".
    pub lyrics: bool,
}

impl Default for SaverPrefs {
    fn default() -> Self {
        SaverPrefs {
            after: Some(std::time::Duration::from_secs(30)),
            style: None,
            clock: true,
            lyrics: true,
        }
    }
}

/// `Option<Duration>` as whole seconds (`null` is off).
mod secs {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::time::Duration;

    pub fn serialize<S: Serializer>(d: &Option<Duration>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.serialize_some(&d.as_secs()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Duration>, D::Error> {
        Ok(Option::<u64>::deserialize(d)?.map(Duration::from_secs))
    }
}

/// Three wrong PINs in a row close the section ([`PIN_BLOCK_SECS`]).
pub const PIN_TRIES: u8 = 3;
/// How long the section stays closed after [`PIN_TRIES`] wrong PINs.
pub const PIN_BLOCK_SECS: u64 = 30;

/// The 18+ section (S03c, S03d, S22, S12h). Locked unless the file says
/// otherwise in full: a file that does not read gives these defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdultPrefs {
    /// The section was unlocked (S03c accepted, S03d confirmed).
    pub unlocked: bool,
    /// "Tenho 18 anos ou mais" was on when it was unlocked.
    pub declared_18: bool,
    /// When (Unix seconds).
    pub declared_at: Option<u64>,
    /// The PIN, salted and hashed (KPlayer kept a fixed-salt FNV).
    pub pin: Option<PinHash>,
    /// "Pedir PIN ao abrir": the PIN is asked once per app session.
    pub pin_on_open: bool,
    /// Wrong PINs in a row (kept, so leaving the app does not reset it).
    pub pin_failures: u8,
    /// Closed until this Unix second after [`PIN_TRIES`] wrong PINs (0:
    /// not closed).
    pub pin_blocked_until: u64,
}

/// A PIN as kept on disk: a random salt and SHA-256 of salt and PIN.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinHash {
    pub salt: [u8; 16],
    pub sha256: [u8; 32],
}

/// Never printed: a log line must not carry what would let the PIN be
/// found (4 directions are 256 PINs: the hash alone gives it away).
impl std::fmt::Debug for PinHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PinHash(..)")
    }
}

/// One of the PIN's four directions (the D-pad).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    fn byte(self) -> u8 {
        // KPlayer's numbers (`kp_pin_handle_key`).
        match self {
            Dir::Up => 1,
            Dir::Down => 2,
            Dir::Left => 3,
            Dir::Right => 4,
        }
    }
}

/// KPlayer's default PIN, ↑ ↑ ↓ ↓: it opens only while no PIN is set
/// (F103).
pub const DEFAULT_PIN: [Dir; 4] = [Dir::Up, Dir::Up, Dir::Down, Dir::Down];

/// What a PIN entered gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinCheck {
    Right,
    Wrong,
    /// Closed for this many more seconds (the PIN was not looked at).
    Blocked(u64),
}

/// The hash of `pin` with `salt`.
pub fn hash_pin(pin: &[Dir; 4], salt: [u8; 16]) -> PinHash {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"arch-player pin v1\0");
    h.update(salt);
    h.update(pin.map(Dir::byte));
    PinHash {
        salt,
        sha256: h.finalize().into(),
    }
}

/// Equal, looking at every byte whatever comes first.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Whether `entered` opens the section: the PIN set, or
/// [`DEFAULT_PIN`] when none is.
pub fn check_pin(p: &AdultPrefs, entered: &[Dir; 4]) -> bool {
    match &p.pin {
        Some(h) => same(&hash_pin(entered, h.salt).sha256, &h.sha256),
        None => same(&entered.map(Dir::byte), &DEFAULT_PIN.map(Dir::byte)),
    }
}

/// A new random salt (the kernel's `getrandom`).
pub fn new_salt() -> io::Result<[u8; 16]> {
    let mut salt = [0u8; 16];
    let mut got = 0;
    while got < salt.len() {
        // SAFETY: the pointer and length are those of `salt`'s rest.
        let n = unsafe { libc::getrandom(salt[got..].as_mut_ptr().cast(), salt.len() - got, 0) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        got += n as usize;
    }
    Ok(salt)
}

/// Now, in Unix seconds.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl AdultPrefs {
    /// Seconds the section stays closed at `now`, if it is: never more
    /// than [`PIN_BLOCK_SECS`] (a clock set back does not lengthen it).
    pub fn blocked_for(&self, now: u64) -> Option<u64> {
        let left = self.pin_blocked_until.saturating_sub(now);
        (left > 0).then_some(left.min(PIN_BLOCK_SECS))
    }

    /// `entered` at `now`: right (the count starts again), wrong (counted;
    /// the third in a row closes it for [`PIN_BLOCK_SECS`]) or closed.
    /// The caller saves the prefs.
    pub fn attempt(&mut self, entered: &[Dir; 4], now: u64) -> PinCheck {
        if let Some(left) = self.blocked_for(now) {
            return PinCheck::Blocked(left);
        }
        self.pin_blocked_until = 0;
        if check_pin(self, entered) {
            self.pin_failures = 0;
            return PinCheck::Right;
        }
        self.pin_failures = self.pin_failures.saturating_add(1);
        if self.pin_failures >= PIN_TRIES {
            self.pin_failures = 0;
            self.pin_blocked_until = now + PIN_BLOCK_SECS;
            return PinCheck::Blocked(PIN_BLOCK_SECS);
        }
        PinCheck::Wrong
    }

    /// Open: unlocked with the 18+ declaration (the session's PIN is
    /// [`crate::screens::adult::adult_visible`]'s).
    pub fn open(&self) -> bool {
        self.unlocked && self.declared_18
    }
}

impl Prefs {
    /// The file, or the defaults when it is missing, too big, truncated or
    /// not ours (nothing accepted, nothing unlocked).
    pub fn load(p: &Path) -> Self {
        let read = fs::File::open(p).and_then(|f| {
            let mut text = Vec::new();
            f.take(PREFS_LIMIT + 1).read_to_end(&mut text)?;
            Ok(text)
        });
        let Ok(text) = read else {
            return Self::default();
        };
        if text.len() as u64 > PREFS_LIMIT {
            log::warn!("Archer Player: {} too big, ignored", p.display());
            return Self::default();
        }
        serde_json::from_slice(&text).unwrap_or_else(|e| {
            log::warn!("Archer Player: {}: {e}", p.display());
            Self::default()
        })
    }

    /// Writes the file: a temp file beside it, renamed over the old one,
    /// so a power cut leaves the old file or the new one, never half.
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
}
