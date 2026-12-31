//! Who is signed in. The password is the console's own (`root.password`);
//! sessions live in memory only and end [`LIFE`] after their last use, or
//! when the password changes.
use archr_files::lan::same;
use archr_files::random::bytes16;
use std::io;
use std::time::{Duration, Instant};

pub const LIFE: Duration = Duration::from_secs(12 * 3600);
/// What the first wrong password costs its sender; doubled for each, at
/// most 30 s.
pub const WRONG: Duration = Duration::from_secs(1);
const MOST: usize = 32;
const COOKIE: &str = "panel";

struct Session {
    token: String,
    used: Instant,
}

#[derive(Default)]
pub struct Sessions {
    open: Vec<Session>,
    /// The password they were opened with.
    password: String,
}

impl Sessions {
    /// A new session under the current `password`: its token.
    pub fn open(&mut self, password: &str, now: Instant) -> io::Result<String> {
        self.keep(password, now);
        if self.open.len() >= MOST {
            if let Some(i) = (0..self.open.len()).min_by_key(|&i| self.open[i].used) {
                self.open.remove(i);
            }
        }
        let token: String = bytes16()?.iter().map(|b| format!("{b:02x}")).collect();
        self.open.push(Session {
            token: token.clone(),
            used: now,
        });
        Ok(token)
    }

    /// Whether `token` is signed in now; its time starts again.
    pub fn valid(&mut self, token: &str, password: &str, now: Instant) -> bool {
        self.keep(password, now);
        let found = self
            .open
            .iter_mut()
            .find(|s| same(s.token.as_bytes(), token.as_bytes()));
        found.map(|s| s.used = now).is_some()
    }

    pub fn close(&mut self, token: &str) {
        self.open
            .retain(|s| !same(s.token.as_bytes(), token.as_bytes()));
    }

    /// Drops what is over.
    fn keep(&mut self, password: &str, now: Instant) {
        if self.password != password {
            self.open.clear();
            self.password = password.to_owned();
        }
        self.open
            .retain(|s| now.saturating_duration_since(s.used) < LIFE);
    }
}

pub fn cookie(token: &str) -> String {
    format!(
        "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}",
        LIFE.as_secs()
    )
}

/// The token of a `Cookie` header.
pub fn token(header: &str) -> Option<&str> {
    header
        .split(';')
        .find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}
