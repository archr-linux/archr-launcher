//! Sons das teclas (F156, Options › Geral): the theme's navigation sounds
//! (`archr_ui::sounds`, the launcher's own files; owner's decision 5), not
//! KPlayer's five synthesised clicks. As KPlayer: never while media plays,
//! and the output is let go when quiet so it never holds the sound the
//! daemon plays. They sound only with the player's switch and the system's
//! "Sons" both on, at the system's volume.
//!
//! The output lives on its own thread ([`Mixer`]): opening it takes the
//! sound server a while, and a press must never wait for it.
use crate::app::Cx;
use crate::nav::Button;
use archr_ui::sounds::{Event, Sounds};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::time::Duration;

/// Where the sounds go (the mixer thread, or a test's record).
pub trait ClickOut {
    /// Plays `file` at `volume` (0-100), cutting the one before.
    fn play(&mut self, file: &Path, volume: u8);
    /// Media started: stop and let the output go.
    fn quiet(&mut self);
}

/// The sound of a press: moves, confirm, back, the tabs; other buttons are
/// silent.
pub fn sound_of(b: Button) -> Option<Event> {
    match b {
        Button::Up | Button::Down | Button::Left | Button::Right => Some(Event::Move),
        Button::A => Some(Event::Select),
        Button::B => Some(Event::Back),
        Button::L | Button::R => Some(Event::Page),
        _ => None,
    }
}

/// Something plays (music, radio, video, IPTV): paused does not count.
pub fn media_playing(cx: &Cx) -> bool {
    cx.now_playing
        .as_ref()
        .is_some_and(|s| s.playing && s.kind.is_some())
}

pub struct KeySounds {
    sounds: Sounds,
    /// The system's "Sons" switch and volume (the launcher's Settings).
    system_on: bool,
    volume: u8,
    out: Box<dyn ClickOut>,
    /// The output was told to be quiet since the last sound.
    quiet: bool,
}

impl KeySounds {
    pub fn new(sounds: Sounds, system_on: bool, volume: u8, out: Box<dyn ClickOut>) -> Self {
        KeySounds {
            sounds,
            system_on,
            volume: volume.min(100),
            out,
            quiet: true,
        }
    }

    /// `b` was pressed: its sound, unless something plays or a switch is
    /// off.
    pub fn press(&mut self, b: Button, cx: &Cx) {
        if !self.system_on || !cx.prefs.key_sounds {
            return;
        }
        if media_playing(cx) {
            if !self.quiet {
                self.quiet = true;
                self.out.quiet();
            }
            return;
        }
        let Some(file) = sound_of(b).and_then(|e| self.sounds.event(e)) else {
            return;
        };
        self.quiet = false;
        self.out.play(file, self.volume);
    }
}

/// The output is let go after this long with no sound.
const PARK_AFTER: Duration = Duration::from_secs(3);
/// Decoded sounds kept (a theme has a few navigation files).
const MAX_CHUNKS: usize = 16;
/// Presses waiting for the thread; more are dropped.
const QUEUE: usize = 4;
/// How long dropping the [`Mixer`] waits for the thread to close the
/// output (a close takes one buffer, ~23 ms).
const CLOSE_WAIT: Duration = Duration::from_secs(2);

enum Msg {
    Play(PathBuf, u8),
    Quiet,
}

/// The SDL_mixer output on its own thread, opened at the first sound and
/// closed after [`PARK_AFTER`] of quiet or when media starts.
///
/// Dropping it waits for the thread to close the output: the app's `Sdl`
/// is dropped after it, and SDL_Quit closing the device while the thread
/// still closes it joins the device's thread twice and hangs the exit.
pub struct Mixer {
    tx: Option<SyncSender<Msg>>,
    /// Told when the thread has closed the output and ended.
    done: Option<mpsc::Receiver<()>>,
}

impl Mixer {
    pub fn new() -> Self {
        Mixer {
            tx: None,
            done: None,
        }
    }

    fn send(&mut self, msg: Msg) {
        if self.tx.is_none() {
            let (tx, rx) = mpsc::sync_channel(QUEUE);
            let (done_tx, done_rx) = mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("key-sounds".into())
                .spawn(move || {
                    run(rx);
                    let _ = done_tx.send(());
                });
            match spawned {
                Ok(_) => {
                    self.tx = Some(tx);
                    self.done = Some(done_rx);
                }
                Err(e) => {
                    log::warn!("Archer Player: key sounds: {e}");
                    return;
                }
            }
        }
        if let Some(tx) = &self.tx {
            match tx.try_send(msg) {
                Ok(()) | Err(TrySendError::Full(_)) => {}
                Err(TrySendError::Disconnected(_)) => self.tx = None,
            }
        }
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        let Some(tx) = self.tx.take() else {
            return;
        };
        drop(tx);
        let closed = self
            .done
            .take()
            .is_some_and(|done| done.recv_timeout(CLOSE_WAIT).is_ok());
        if !closed {
            log::warn!("Archer Player: key sounds: the output did not close");
        }
    }
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}

impl ClickOut for Mixer {
    fn play(&mut self, file: &Path, volume: u8) {
        self.send(Msg::Play(file.to_path_buf(), volume));
    }

    fn quiet(&mut self) {
        // Nothing to let go when the thread was never started.
        if self.tx.is_some() {
            self.send(Msg::Quiet);
        }
    }
}

/// The mixer thread: ends when the app drops its [`Mixer`].
fn run(rx: mpsc::Receiver<Msg>) {
    use sdl2::mixer::{self, Channel, Chunk};
    let mut open = false;
    // The output could not be opened: stay silent, try no more.
    let mut mute = false;
    let mut chunks: std::collections::HashMap<PathBuf, Chunk> = Default::default();
    let close = |open: &mut bool, chunks: &mut std::collections::HashMap<PathBuf, Chunk>| {
        if std::mem::take(open) {
            Channel::all().halt();
            chunks.clear();
            mixer::close_audio();
        }
    };
    loop {
        let msg = if open {
            rx.recv_timeout(PARK_AFTER)
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match msg {
            Ok(Msg::Play(file, volume)) => {
                if mute {
                    continue;
                }
                if !open {
                    let opened = mixer::open_audio(44100, mixer::AUDIO_S16LSB, 2, 1024);
                    if let Err(e) = opened {
                        log::warn!("Archer Player: key sounds are off: {e}");
                        mute = true;
                        continue;
                    }
                    mixer::allocate_channels(1);
                    open = true;
                }
                if !chunks.contains_key(&file) {
                    if chunks.len() >= MAX_CHUNKS {
                        Channel::all().halt();
                        chunks.clear();
                    }
                    match Chunk::from_file(&file) {
                        Ok(chunk) => {
                            chunks.insert(file.clone(), chunk);
                        }
                        Err(e) => {
                            log::warn!("Archer Player: sound {}: {e}", file.display());
                            continue;
                        }
                    }
                }
                if let Some(chunk) = chunks.get(&file) {
                    let channel = Channel(0);
                    channel.set_volume(i32::from(volume) * mixer::MAX_VOLUME / 100);
                    if let Err(e) = channel.play(chunk, 0) {
                        log::debug!("Archer Player: sound: {e}");
                    }
                }
            }
            Ok(Msg::Quiet) | Err(RecvTimeoutError::Timeout) => close(&mut open, &mut chunks),
            Err(RecvTimeoutError::Disconnected) => {
                close(&mut open, &mut chunks);
                return;
            }
        }
    }
}
