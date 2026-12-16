//! The QR login of Smart Life's device sharing, and the saved session.
//!
//! `start` asks the broker for a QR token (the user code from the app's
//! "Conta e Segurança"), the phone scans `tuyaSmart--qrLogin?token=<token>`,
//! `poll` waits for the answer that carries the tokens and the endpoint of
//! the user's own region. The endpoint is kept (multi-region) after
//! [`api_host_ok`](super::api_host_ok) says it is one of Tuya's gateways.

use super::*;
use archr_scraper::keyed::{KeyedHttp, Method, Req, Secret};
use archr_scraper::NetError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const ANSWER_LIMIT: u64 = 64 * 1024;

pub struct Qr {
    pub token: String,
    /// What the phone scans: `tuyaSmart--qrLogin?token=<token>`.
    pub content: String,
}

/// A linked account. The tokens are `Secret`s; `Debug` shows neither them
/// nor the ids.
#[derive(Clone)]
pub struct Session {
    pub user_code: String,
    pub username: String,
    pub uid: String,
    pub terminal_id: String,
    pub access: Secret,
    pub refresh: Secret,
    /// When the access token ends, in Unix milliseconds.
    pub expires_ms: u64,
    /// The gateway the login answered with (checked by `api_host_ok`).
    pub endpoint: String,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("endpoint", &self.endpoint)
            .field("expires_ms", &self.expires_ms)
            .finish_non_exhaustive()
    }
}

/// What `tuya.json` holds. Without the tokens it is only the user code.
#[derive(Serialize, Deserialize, Default)]
struct File {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    user_code: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    username: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    uid: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    terminal_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    access_token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    refresh_token: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    expires_ms: u64,
    /// Absent from a session saved before multi-region.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    endpoint: String,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn read_file(p: &Path) -> Option<File> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// 0700 directory, a 0600 temporary file, renamed over `p`.
fn write_private(p: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = p.parent() {
        if !dir.as_os_str().is_empty() && !dir.exists() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
        }
    }
    let tmp = p.with_extension("json.tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let written = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = written.and_then(|_| std::fs::rename(&tmp, p)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

impl Session {
    /// The saved session; None without tokens or when its endpoint is not
    /// one of Tuya's gateways. A file with no endpoint is from before
    /// multi-region: the US gateway.
    pub fn load(p: &Path) -> Option<Session> {
        let f = read_file(p)?;
        if f.access_token.is_empty() || f.refresh_token.is_empty() || !valid_user_code(&f.user_code)
        {
            return None;
        }
        let endpoint = if f.endpoint.is_empty() {
            DEFAULT_API_HOST.to_owned()
        } else {
            f.endpoint
        };
        if !api_host_ok(&endpoint) {
            return None;
        }
        Some(Session {
            username: f.username,
            uid: f.uid,
            terminal_id: f.terminal_id,
            access: Secret::new(f.access_token),
            refresh: Secret::new(f.refresh_token),
            expires_ms: f.expires_ms,
            endpoint,
            user_code: f.user_code,
        })
    }

    pub fn save(&self, p: &Path) -> io::Result<()> {
        let f = File {
            user_code: self.user_code.clone(),
            username: self.username.clone(),
            uid: self.uid.clone(),
            terminal_id: self.terminal_id.clone(),
            access_token: self.access.expose().to_owned(),
            refresh_token: self.refresh.expose().to_owned(),
            expires_ms: self.expires_ms,
            endpoint: self.endpoint.clone(),
        };
        let mut text = serde_json::to_string_pretty(&f).map_err(io::Error::other)?;
        let r = write_private(p, &text);
        // SAFETY: zero bytes are valid UTF-8.
        unsafe { text.as_bytes_mut() }.fill(0);
        r
    }

    /// The values a log line must not echo.
    pub(crate) fn secrets(&self) -> [&str; 6] {
        [
            self.access.expose(),
            self.refresh.expose(),
            &self.uid,
            &self.terminal_id,
            &self.username,
            &self.user_code,
        ]
    }
}

/// The user code saved in `p`, with or without a session.
pub fn load_user_code(p: &Path) -> Option<String> {
    let f = read_file(p)?;
    valid_user_code(&f.user_code).then_some(f.user_code)
}

/// Keeps only the user code in `p` (after a refused renewal).
pub fn save_user_code_only(p: &Path, code: &str) -> io::Result<()> {
    let f = File {
        user_code: code.to_owned(),
        ..File::default()
    };
    write_private(p, &serde_json::to_string(&f).map_err(io::Error::other)?)
}

/// Remembers the user code in `p` without touching a session already there.
pub fn remember_user_code(p: &Path, code: &str) -> io::Result<()> {
    let mut f = read_file(p).unwrap_or_default();
    f.user_code = code.to_owned();
    write_private(p, &serde_json::to_string(&f).map_err(io::Error::other)?)
}

fn net(e: NetError) -> TuyaError {
    match e {
        NetError::Cancelled => TuyaError::Cancelled,
        _ => TuyaError::Network,
    }
}

/// Percent-encodes everything but the unreserved characters.
pub(crate) fn pct(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn broker(
    http: &dyn KeyedHttp,
    method: Method,
    url: &str,
    step: &str,
    secrets: &[&str],
    cancel: &AtomicBool,
) -> Result<(u16, Value), TuyaError> {
    let req = Req {
        method,
        url,
        headers: &[],
        plain_headers: &[],
        body: None,
        limit: ANSWER_LIMIT,
    };
    let resp = http.send(&req, cancel).map_err(|e| {
        if e != NetError::Cancelled {
            note(step, None, None, Some(&format!("{e:?}")), secrets);
        }
        net(e)
    })?;
    let value = serde_json::from_slice::<Value>(&resp.body);
    if resp.status != 200 {
        let (code, msg) = match &value {
            Ok(v) => (
                v["code"].as_str().map(str::to_owned),
                v["msg"].as_str().map(str::to_owned),
            ),
            Err(_) => (None, None),
        };
        note(
            step,
            Some(resp.status),
            code.as_deref(),
            msg.as_deref(),
            secrets,
        );
        return Err(TuyaError::Network);
    }
    match value {
        Ok(v) if v.is_object() => Ok((resp.status, v)),
        _ => {
            note(
                step,
                Some(resp.status),
                None,
                Some("answer is not JSON"),
                secrets,
            );
            Err(TuyaError::Format)
        }
    }
}

fn answer_text(v: &Value, key: &str) -> Option<String> {
    match &v[key] {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// POST `.../qrcode/tokens`: the QR to show. A user code the broker does
/// not accept is `BadUserCode`; one of the wrong shape never leaves.
pub fn start(http: &dyn KeyedHttp, user_code: &str, cancel: &AtomicBool) -> Result<Qr, TuyaError> {
    if !valid_user_code(user_code) {
        return Err(TuyaError::BadUserCode);
    }
    let url = format!(
        "{LOGIN_HOST}/v1.0/m/life/home-assistant/qrcode/tokens?clientid={}&usercode={}&schema={}",
        pct(CLIENT_ID),
        pct(user_code),
        pct(SCHEMA)
    );
    let secrets = [user_code];
    let (status, v) = broker(
        http,
        Method::Post,
        &url,
        "qr token request",
        &secrets,
        cancel,
    )?;
    let token = v["result"]["qrcode"].as_str().unwrap_or("");
    if v["success"].as_bool() != Some(true) || token.is_empty() {
        note(
            "qr token request",
            Some(status),
            answer_text(&v, "code").as_deref(),
            answer_text(&v, "msg").as_deref(),
            &secrets,
        );
        return Err(TuyaError::BadUserCode);
    }
    if !valid_qr_token(token) {
        note(
            "qr token request",
            Some(status),
            None,
            Some("token of an unexpected shape"),
            &secrets,
        );
        return Err(TuyaError::Format);
    }
    Ok(Qr {
        content: format!("tuyaSmart--qrLogin?token={token}"),
        token: token.to_owned(),
    })
}

/// GET `.../qrcode/tokens/<token>`: None while nobody scanned, the session
/// when the tokens come. An endpoint outside Tuya's gateways is `Region`.
pub fn poll(
    http: &dyn KeyedHttp,
    qr: &Qr,
    user_code: &str,
    cancel: &AtomicBool,
) -> Result<Option<Session>, TuyaError> {
    if !valid_user_code(user_code) {
        return Err(TuyaError::BadUserCode);
    }
    if !valid_qr_token(&qr.token) {
        return Err(TuyaError::Format);
    }
    let url = format!(
        "{LOGIN_HOST}/v1.0/m/life/home-assistant/qrcode/tokens/{}?clientid={}&usercode={}",
        pct(&qr.token),
        pct(CLIENT_ID),
        pct(user_code)
    );
    let secrets = [user_code, qr.token.as_str()];
    let (status, v) = broker(http, Method::Get, &url, "qr poll", &secrets, cancel)?;
    let res = &v["result"];
    let access = res["access_token"].as_str().unwrap_or("");
    let refresh = res["refresh_token"].as_str().unwrap_or("");
    if v["success"].as_bool() != Some(true) || access.is_empty() || refresh.is_empty() {
        // Not scanned yet: the usual answer, so only at debug level.
        log::debug!(
            "tuya qr poll: waiting (code {} msg \"{}\")",
            scrub(&answer_text(&v, "code").unwrap_or_default(), &secrets),
            scrub(&answer_text(&v, "msg").unwrap_or_default(), &secrets)
        );
        if v["success"].as_bool() == Some(true) && !res.is_object() {
            note(
                "qr poll",
                Some(status),
                None,
                Some("result is not an object"),
                &secrets,
            );
        }
        return Ok(None);
    }
    // The answer is the user's own: its endpoint is the gateway of their
    // region (KPlayer discards it and pins the US).
    let endpoint = match res["endpoint"].as_str().map(|e| e.trim_end_matches('/')) {
        None | Some("") => DEFAULT_API_HOST.to_owned(),
        Some(e) if api_host_ok(e) => e.to_owned(),
        Some(e) => {
            note(
                "qr poll",
                Some(status),
                None,
                Some(&format!("endpoint refused: {}", loggable_host(e))),
                &secrets,
            );
            return Err(TuyaError::Region);
        }
    };
    let t = v["t"]
        .as_u64()
        .filter(|t| *t > 1_000_000_000_000)
        .unwrap_or_else(now_ms);
    let expire = res["expire_time"]
        .as_u64()
        .unwrap_or(7200)
        .min(30 * 24 * 3600);
    Ok(Some(Session {
        user_code: user_code.to_owned(),
        username: answer_text(res, "username").unwrap_or_else(|| user_code.to_owned()),
        uid: answer_text(res, "uid").unwrap_or_default(),
        terminal_id: answer_text(res, "terminal_id").unwrap_or_default(),
        access: Secret::new(access.to_owned()),
        refresh: Secret::new(refresh.to_owned()),
        expires_ms: t + expire * 1000,
        endpoint,
    }))
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The whole login: the QR (shown through `on_qr`), then `poll` every
/// `QR_POLL` until a session, `cancel`, or `QR_GIVE_UP` (`QrExpired`). A
/// poll that fails on the network is tried again at the next beat.
pub fn link(
    http: &dyn KeyedHttp,
    user_code: &str,
    cancel: &AtomicBool,
    clock: &dyn Clock,
    on_qr: &mut dyn FnMut(&Qr),
) -> Result<Session, TuyaError> {
    let qr = start(http, user_code, cancel)?;
    on_qr(&qr);
    let began = clock.now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(TuyaError::Cancelled);
        }
        if clock.now().saturating_sub(began) >= QR_GIVE_UP {
            return Err(TuyaError::QrExpired);
        }
        match poll(http, &qr, user_code, cancel) {
            Ok(Some(s)) => return Ok(s),
            Ok(None) | Err(TuyaError::Network) => {}
            Err(e) => return Err(e),
        }
        clock.sleep(QR_POLL, cancel);
    }
}
