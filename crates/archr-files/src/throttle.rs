//! The cost of a wrong PIN or password, per remote address (Wi-Fi
//! Transfer, the browser panel).
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// The longest wait a wrong PIN costs.
pub const MAX_PIN_DELAY: Duration = Duration::from_secs(30);

/// The window after `rotations` earlier wrong tries: `base`, doubled for
/// each, at most 30 s.
pub fn pin_delay(base: Duration, rotations: u32) -> Duration {
    let factor = 1u32.checked_shl(rotations).unwrap_or(u32::MAX);
    base.saturating_mul(factor).min(MAX_PIN_DELAY)
}

/// How many peers the wrong-PIN windows remember.
pub const THROTTLE_PEERS: usize = 16;

/// The wrong-PIN cost per remote address: the time before which a peer's
/// next PIN is not even looked at. Nobody sleeps; a peer inside its window
/// is answered 429 at once and other peers are never touched.
pub struct Throttle {
    base: Duration,
    peers: Vec<Peer>,
}

struct Peer {
    ip: IpAddr,
    /// Wrong tries since its last right PIN.
    wrong: u32,
    /// Its next PIN is not looked at before this.
    until: Instant,
    touched: Instant,
}

/// What a peer is known by: an IPv4 address whole, an IPv6 address by its
/// /64 (a device owns a whole /64 and can use any address in it).
fn peer_key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => {
            let mut o = v6.octets();
            o[8..].fill(0);
            IpAddr::V6(o.into())
        }
        v4 => v4,
    }
}

impl Throttle {
    pub fn new(base: Duration) -> Self {
        Throttle {
            base,
            peers: Vec::new(),
        }
    }

    /// How long `ip` still has to wait, if it is inside its window. A peer
    /// not yet known meets a full table of open windows as a wait for the
    /// first of them to close: a flood of addresses never gets a free try.
    pub fn check(&self, ip: IpAddr, now: Instant) -> Option<Duration> {
        let key = peer_key(ip);
        let left = |p: &Peer| p.until.checked_duration_since(now).filter(|d| !d.is_zero());
        match self.peers.iter().find(|p| p.ip == key) {
            Some(p) => left(p),
            None if self.peers.len() >= THROTTLE_PEERS => {
                self.peers.iter().map(left).min().flatten().or_else(|| {
                    // Some window is closed: it makes room.
                    None
                })
            }
            None => None,
        }
    }

    /// `ip` sent a wrong PIN at `now`: its window opens, twice the last
    /// (`base`, 2 x base, ... at most 30 s). A new peer takes the place of
    /// a peer whose window is closed (the one touched longest ago); a peer
    /// whose window is open is never evicted, and with none to evict the
    /// new peer is not remembered (`check` refused it before).
    pub fn wrong(&mut self, ip: IpAddr, now: Instant) {
        let key = peer_key(ip);
        let at = match self.peers.iter().position(|p| p.ip == key) {
            Some(i) => i,
            None => {
                if self.peers.len() >= THROTTLE_PEERS {
                    let closed = (0..self.peers.len())
                        .filter(|&i| self.peers[i].until <= now)
                        .min_by_key(|&i| self.peers[i].touched);
                    match closed {
                        Some(old) => {
                            self.peers.swap_remove(old);
                        }
                        None => return,
                    }
                }
                self.peers.push(Peer {
                    ip: key,
                    wrong: 0,
                    until: now,
                    touched: now,
                });
                self.peers.len() - 1
            }
        };
        let p = &mut self.peers[at];
        p.until = now + pin_delay(self.base, p.wrong);
        p.wrong = p.wrong.saturating_add(1);
        p.touched = now;
    }

    /// `ip` sent the right PIN: its window is forgotten.
    pub fn right(&mut self, ip: IpAddr) {
        let key = peer_key(ip);
        self.peers.retain(|p| p.ip != key);
    }

    /// How many peers are remembered.
    pub fn len(&self) -> usize {
        self.peers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.peers.is_empty()
    }
}
