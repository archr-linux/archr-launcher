//! Casa Smart's backend (plan 5, Task 15): Tuya's device-sharing protocol,
//! the one KPlayer's `tuya_ctl.py` and Home Assistant speak, with the QR
//! login of the Smart Life app.
//!
//! - [`crypto`]: the request secret, AES-128-GCM and the signature.
//! - [`login`]: the QR login (`apigw.iotbing.com`) and the saved session.
//! - [`api`]: homes, devices and commands on the gateway the login named.
//! - [`Service`]: the daemon's one worker thread that owns the client.
//!
//! Multi-region (owner, 2026-12-16): KPlayer throws away the endpoint the
//! login answers with and pins the US gateway; this keeps it, but only when
//! [`api_host_ok`] says it is one of Tuya's official API gateways.
//!
//! Secrets (the tokens) live in [`login::Session`]'s `Secret` fields and in
//! `tuya.json` (0600); they never reach a log line, an error text, a `{:?}`
//! or the snapshot. A failure is logged by step with the HTTP status and
//! Tuya's own code and message, scrubbed ([`note`]), so a user's report
//! tells which step failed.

pub mod api;
pub mod crypto;
pub mod login;
mod service;

pub use service::Service;

use std::fmt;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The QR broker, where a login starts (KPlayer's `TUYA_SHARING_GATEWAY`).
pub const LOGIN_HOST: &str = "https://apigw.iotbing.com";
/// Only for a saved session that predates multi-region.
pub const DEFAULT_API_HOST: &str = "https://apigw.tuyaus.com";
/// The client id KPlayer (and Home Assistant) use.
pub const CLIENT_ID: &str = "HA_3y9q4ak7g4ephrvke";
pub const SCHEMA: &str = "haauthorize";
/// The user code and the session, 0600.
pub const TUYA_PATH: &str = "/storage/.config/arch-player/tuya.json";
/// Hidden ids (F122), not secret.
pub const PANEL_PATH: &str = "/storage/.config/arch-player/tuya-panel.json";
pub const MAX_DEVICES: usize = 48;
/// A token this close to its end is renewed first.
pub const RENEW_BEFORE: Duration = Duration::from_secs(60);
/// A list younger than this is answered from memory.
pub const LIST_TTL: Duration = Duration::from_secs(30);
pub const QR_POLL: Duration = Duration::from_millis(2800);
pub const QR_GIVE_UP: Duration = Duration::from_secs(10 * 60);
/// The most homes asked of one account.
pub const MAX_HOMES: usize = 16;

fn all_in(s: &str, ok: impl Fn(u8) -> bool) -> bool {
    s.bytes().all(ok)
}

fn plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// `[A-Za-z0-9_-]{4,32}`.
pub fn valid_user_code(s: &str) -> bool {
    (4..=32).contains(&s.len()) && all_in(s, plain)
}

/// `[A-Za-z0-9._:-]{8,180}`.
pub fn valid_qr_token(s: &str) -> bool {
    (8..=180).contains(&s.len()) && all_in(s, |b| plain(b) || b == b'.' || b == b':')
}

/// `[A-Za-z0-9_-]{6,64}`.
pub fn valid_device_id(s: &str) -> bool {
    (6..=64).contains(&s.len()) && all_in(s, plain)
}

/// `[A-Za-z0-9_-]{1,48}`.
pub fn valid_dp_code(s: &str) -> bool {
    (1..=48).contains(&s.len()) && all_in(s, plain)
}

/// Tuya's official API gateways: `apigw.tuya<us|eu|cn|in>.com` and
/// `apigw-<region>.tuya<us|eu|cn|in>.com` (`<region>` lowercase letters).
pub fn gateway_host(host: &str) -> bool {
    let Some(rest) = host.strip_prefix("apigw") else {
        return false;
    };
    let Some(zone) = [".tuyaus.com", ".tuyaeu.com", ".tuyacn.com", ".tuyain.com"]
        .iter()
        .find_map(|z| rest.strip_suffix(z))
    else {
        return false;
    };
    match zone.strip_prefix('-') {
        None => zone.is_empty(),
        Some(region) => !region.is_empty() && all_in(region, |b| b.is_ascii_lowercase()),
    }
}

/// The system curl for Tuya: https to the QR broker and to the gateways
/// only, no redirects, tokens in curl's config on stdin (never argv).
pub fn transport(tmp: std::path::PathBuf) -> archr_scraper::keyed::CurlKeyed {
    archr_scraper::keyed::CurlKeyed::new(&[], tmp, Duration::from_secs(15))
        .with_host_filter(transport_host_ok)
}

/// An `endpoint`: `https://` and a [`gateway_host`], nothing else (no port,
/// path, query, fragment, userinfo or space).
pub fn api_host_ok(url: &str) -> bool {
    url.strip_prefix("https://").is_some_and(gateway_host)
}

/// What the daemon's transport lets through: the QR broker's host and the
/// gateways.
pub fn transport_host_ok(host: &str) -> bool {
    host == "apigw.iotbing.com" || gateway_host(host)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TuyaError {
    NotLinked,
    BadUserCode,
    QrExpired,
    /// The refresh token was refused: the user must link again.
    Revoked,
    /// The login named a gateway that is not one of Tuya's.
    Region,
    Network,
    /// An answer that cannot be read (shape or decryption).
    Format,
    /// Tuya refused: `(code) message`, scrubbed.
    Api(String),
    /// The caller cancelled.
    Cancelled,
}

impl fmt::Display for TuyaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TuyaError::NotLinked => f.write_str("not linked"),
            TuyaError::BadUserCode => f.write_str("user code not accepted"),
            TuyaError::QrExpired => f.write_str("the QR was not scanned in time"),
            TuyaError::Revoked => f.write_str("the session was refused"),
            TuyaError::Region => f.write_str("region not supported"),
            TuyaError::Network => f.write_str("network"),
            TuyaError::Format => f.write_str("unreadable answer"),
            TuyaError::Api(m) => write!(f, "tuya: {m}"),
            TuyaError::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for TuyaError {}

/// Time for the QR loop; the tests run it without waiting.
pub trait Clock: Send + Sync {
    /// Since an arbitrary start.
    fn now(&self) -> Duration;
    /// Sleeps `d`, or less when `cancel` is set.
    fn sleep(&self, d: Duration, cancel: &AtomicBool);
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed()
    }

    fn sleep(&self, d: Duration, cancel: &AtomicBool) {
        let end = std::time::Instant::now() + d;
        while std::time::Instant::now() < end && !cancel.load(std::sync::atomic::Ordering::Relaxed)
        {
            std::thread::sleep(Duration::from_millis(50).min(d));
        }
    }
}

/// The last four characters of an id: enough to tell devices apart in a
/// report, not enough to use.
pub(crate) fn short_id(id: &str) -> String {
    let n = id.chars().count();
    if n <= 4 {
        return "…".into();
    }
    format!("…{}", id.chars().skip(n - 4).collect::<String>())
}

/// Text from Tuya made safe for a log or an error: no control characters,
/// the `secrets` replaced, long runs of token-like characters (20 or more)
/// reduced to their last four, at most 120 characters.
pub(crate) fn scrub(text: &str, secrets: &[&str]) -> String {
    let mut s: String = text.chars().filter(|c| !c.is_control()).collect();
    for secret in secrets.iter().filter(|x| x.len() >= 4) {
        s = s.replace(secret, "<secret>");
    }
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.chars().count() >= 20 {
            out.push_str(&short_id(run));
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':') {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out.chars().take(120).collect()
}

/// One line for the daemon's log when `step` fails: the step, the HTTP
/// status and Tuya's code and message when there are any. `secrets` are
/// the values this call knows that must not be echoed.
pub(crate) fn note(
    step: &str,
    status: Option<u16>,
    code: Option<&str>,
    msg: Option<&str>,
    secrets: &[&str],
) {
    let mut line = format!("tuya {step} failed");
    if let Some(s) = status {
        line.push_str(&format!(": http {s}"));
    }
    if let Some(c) = code {
        line.push_str(&format!(" code {}", scrub(c, secrets)));
    }
    if let Some(m) = msg {
        line.push_str(&format!(" msg \"{}\"", scrub(m, secrets)));
    }
    log::warn!("{line}");
}

/// A host name from an answer, for the log: only when it is a plain one.
pub(crate) fn loggable_host(url: &str) -> String {
    let host = url
        .split_once("://")
        .map_or(url, |(_, r)| r)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if !host.is_empty()
        && host.len() <= 64
        && all_in(host, |b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-'
        })
    {
        host.to_owned()
    } else {
        "<invalid>".into()
    }
}
