//! Sleep timer (F045): KPlayer's seven values, in minutes (0 = off).

use archr_player_proto::SleepAction;
use std::time::{Duration, Instant};

pub const SLEEP_MINUTES: [u32; 7] = [0, 15, 30, 45, 60, 90, 120];

#[derive(Default)]
pub struct Sleep {
    until: Option<(Instant, SleepAction)>,
}

impl Sleep {
    pub fn set(&mut self, minutes: u32, action: SleepAction, now: Instant) -> Result<(), String> {
        if !SLEEP_MINUTES.contains(&minutes) {
            return Err(format!("sleep minutes must be one of {SLEEP_MINUTES:?}"));
        }
        self.until =
            (minutes > 0).then(|| (now + Duration::from_secs(u64::from(minutes) * 60), action));
        Ok(())
    }

    /// Whole minutes left, rounded up; None when off.
    pub fn left(&self, now: Instant) -> Option<u32> {
        self.until.map(|(t, _)| {
            let s = t.saturating_duration_since(now).as_secs();
            s.div_ceil(60) as u32
        })
    }

    /// The action, once, when the time is up.
    pub fn due(&mut self, now: Instant) -> Option<SleepAction> {
        match self.until {
            Some((t, action)) if now >= t => {
                self.until = None;
                Some(action)
            }
            _ => None,
        }
    }
}
