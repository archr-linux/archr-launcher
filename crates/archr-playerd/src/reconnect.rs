//! When to try a dropped radio or stream again (F089, KPlayer's policy):
//! after 3, 6 and 12 s, then give up; 30 s of steady play forgets earlier
//! drops. A radio the user keeps chosen goes on after those at the
//! LATER waits (the network may take minutes to come back).

use std::time::{Duration, Instant};

/// The waits before each new try.
pub const DELAYS: [Duration; 3] = [
    Duration::from_secs(3),
    Duration::from_secs(6),
    Duration::from_secs(12),
];
/// After the quick tries, a radio is tried again after 10, 20, then every
/// 30 s, for as long as it stays chosen ("reconecta sozinha").
pub const LATER: [Duration; 3] = [
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(30),
];

/// The wait before the `n`-th later try (0-based).
pub fn later(n: u32) -> Duration {
    LATER[(n as usize).min(LATER.len() - 1)]
}

/// Playing this long without a drop resets the count.
pub const STABLE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Default, Debug)]
pub struct Policy {
    /// Tries made since the last steady play.
    attempts: u8,
    /// Playing since then (the stream gave data); None while it is not.
    playing_since: Option<Instant>,
}

impl Policy {
    /// The stream dropped: when to try again, None to give up.
    pub fn on_drop(&mut self, now: Instant) -> Option<Instant> {
        self.tick(now);
        self.playing_since = None;
        let delay = DELAYS.get(self.attempts as usize)?;
        self.attempts += 1;
        Some(now + *delay)
    }

    /// The stream gives data (again).
    pub fn on_playing(&mut self, now: Instant) {
        self.playing_since.get_or_insert(now);
    }

    /// Forgets the drops once the stream has played STABLE in one go.
    pub fn tick(&mut self, now: Instant) {
        if self
            .playing_since
            .is_some_and(|t| now.duration_since(t) >= STABLE)
        {
            self.attempts = 0;
        }
    }

    /// The try under way or waited for, 1-based (0: none).
    pub fn attempt(&self) -> u8 {
        self.attempts
    }

    /// How many tries there are before giving up.
    pub fn of(&self) -> u8 {
        DELAYS.len() as u8
    }
}
