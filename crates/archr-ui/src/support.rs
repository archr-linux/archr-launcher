//! Remote support (Settings › System › Remote support): the session as
//! archr-remote-support writes it in /run, read by the status worker with
//! the battery. The file never holds the connect string.

/// The state file: `state=`, `reason=`, `code=`, `expires=`, `guests=`.
pub const STATE: &str = "/run/archr-remote-support/state";
/// The console's command; the page shows where it is installed.
pub const TOOL: &str = "/usr/bin/archr-remote-support";
/// A session's length, as the page says it.
pub const MINUTES: u32 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The relay is being asked for a session.
    Connecting,
    /// Open: the code is shown and the team may join.
    Ready,
    /// Over: the deadline, the user's stop.
    Ended,
    /// It could not open, or it dropped.
    Error,
}
/// Why a session is over or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Offline,
    /// The relay refused or dropped it.
    Relay,
    /// The team's inbox did not take it: nobody could find it.
    Inbox,
    Expired,
    Stopped,
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Support {
    pub phase: Phase,
    pub reason: Reason,
    /// Six characters, shown `XXX-XXX`.
    pub code: String,
    /// When it ends, in Unix seconds.
    pub expires: u64,
    /// Team members in the terminal now.
    pub guests: u32,
}
impl Support {
    /// The state file's text; None when it says nothing known.
    pub fn parse(text: &str) -> Option<Self> {
        let get = |key: &str| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
                .unwrap_or_default()
        };
        let phase = match get("state") {
            "connecting" => Phase::Connecting,
            "ready" => Phase::Ready,
            "ended" => Phase::Ended,
            "error" => Phase::Error,
            _ => return None,
        };
        let reason = match get("reason") {
            "offline" => Reason::Offline,
            "relay" => Reason::Relay,
            "inbox" => Reason::Inbox,
            "expired" => Reason::Expired,
            "stopped" => Reason::Stopped,
            _ => Reason::Unknown,
        };
        // Only the code's own alphabet: nothing else reaches the screen.
        let code: String = get("code")
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(6)
            .collect();
        Some(Self {
            phase,
            reason,
            code: code.to_ascii_uppercase(),
            expires: get("expires").parse().unwrap_or(0),
            guests: get("guests").parse().unwrap_or(0),
        })
    }
    /// A session the team can use, or one being opened: the launcher shows it.
    pub fn live(&self) -> bool {
        matches!(self.phase, Phase::Connecting | Phase::Ready)
    }
    pub fn ready(&self) -> bool {
        self.phase == Phase::Ready
    }
    /// `K7M-42Q`.
    pub fn shown_code(&self) -> String {
        let (a, b) = self.code.split_at(self.code.len().min(3));
        if b.is_empty() {
            a.into()
        } else {
            format!("{a}-{b}")
        }
    }
    /// Seconds left at `now` (Unix seconds).
    pub fn left(&self, now: u64) -> u64 {
        self.expires.saturating_sub(now)
    }
    /// Whole minutes left, as the clock reads them ("59 min" at 59:42), and
    /// never 0 before the end.
    pub fn minutes(&self, now: u64) -> u64 {
        match self.left(now) {
            0 => 0,
            left => (left / 60).max(1),
        }
    }
    /// When `minutes` changes next, in Unix seconds.
    pub fn next_minute(&self, now: u64) -> u64 {
        (now + self.left(now) % 60 + 1).min(self.expires.max(now + 1))
    }
    /// `59:42`.
    pub fn clock(&self, now: u64) -> String {
        let left = self.left(now);
        format!("{:02}:{:02}", left / 60, left % 60)
    }
}

/// The chip beside the status pill while a session is open: the minutes
/// left and whether the team is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chip {
    pub minutes: u64,
    pub connected: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_file_is_read() {
        let s = Support::parse("state=ready\ncode=K7M42Q\nexpires=1000\nguests=1\n").unwrap();
        assert_eq!(
            (s.phase, s.reason, s.code.as_str(), s.expires, s.guests),
            (Phase::Ready, Reason::Unknown, "K7M42Q", 1000, 1)
        );
        assert_eq!(s.shown_code(), "K7M-42Q");
        assert!(s.live() && s.ready());
        let e = Support::parse("state=error\nreason=inbox\n").unwrap();
        assert_eq!((e.phase, e.reason), (Phase::Error, Reason::Inbox));
        assert!(!e.live());
        assert_eq!(
            Support::parse("state=ended\nreason=expired")
                .unwrap()
                .reason,
            Reason::Expired
        );
        assert_eq!(Support::parse(""), None);
        assert_eq!(Support::parse("state=what"), None);
    }

    #[test]
    fn only_the_codes_letters_reach_the_screen() {
        let s = Support::parse("state=ready\ncode=k7m\u{1b}[31m42q99\n").unwrap();
        assert_eq!(s.code, "K7M31M");
    }

    #[test]
    fn minutes_follow_the_clock_and_the_clock_counts_seconds() {
        let s = Support::parse("state=ready\nexpires=3600\n").unwrap();
        assert_eq!(s.minutes(0), 60);
        assert_eq!(s.minutes(1), 59);
        assert_eq!(s.minutes(18), 59);
        assert_eq!(s.minutes(3570), 1, "never 0 before the end");
        assert_eq!(s.minutes(3600), 0);
        assert_eq!(s.minutes(4000), 0);
        assert_eq!(s.clock(18), "59:42");
        assert_eq!(s.clock(5000), "00:00");
        // The chip changes when the minutes do.
        assert_eq!(s.next_minute(0), 1);
        assert_eq!(s.next_minute(1), 61);
        assert_eq!(s.next_minute(18), 61);
        assert_eq!(s.next_minute(60), 61);
        for now in [0, 1, 18, 59, 60, 61, 1799] {
            let next = s.next_minute(now);
            assert!(
                s.minutes(next - 1) == s.minutes(now) && s.minutes(next) != s.minutes(now),
                "{now}"
            );
        }
        assert_eq!(s.next_minute(3599), 3600);
    }
}
