//! The authenticated calls on the gateway the login named: homes, devices,
//! commands, token renewal, logout. Everything leaves through
//! [`KeyedHttp`]: the query and the body encrypted, the headers signed, the
//! access token in a `Secret` header (never in argv, a URL or a log).

use super::crypto;
use super::login::{now_ms, pct, save_user_code_only, Session};
use super::*;
use archr_scraper::keyed::{KeyedHttp, Method, Req, Secret};
use archr_scraper::NetError;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const ANSWER_LIMIT: u64 = 2 * 1024 * 1024;
/// Tuya's "token invalid / expired" codes: renew once and retry once.
const TOKEN_CODES: [&str; 3] = ["1010", "28841001", "1004"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Light,
    Plug,
    Climate,
    Sensor,
    Other,
}

/// KPlayer's lists of Tuya's product categories.
pub fn classify(tuya_category: &str) -> Category {
    match tuya_category.to_ascii_lowercase().as_str() {
        "dj" | "dd" | "fwd" | "xdd" | "dc" | "tgq" | "tgkg" => Category::Light,
        "cz" | "pc" | "kg" | "tdq" | "dlq" => Category::Plug,
        "kt" | "wk" | "fs" | "cs" | "qn" | "kj" => Category::Climate,
        "wsdcg" | "pir" | "mcs" | "rqbj" | "ywbj" | "sj" | "ldcg" => Category::Sensor,
        _ => Category::Other,
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub room: String,
    pub category: Category,
    pub online: bool,
    /// The boolean data point that switches it, as the device names it.
    pub power_code: Option<String>,
    pub on: Option<bool>,
    /// `bright_value_v2`.
    pub bright: Option<u16>,
    /// `temp_value_v2`.
    pub color_temp: Option<u16>,
    /// `temp_set`: the A/C's target.
    pub ac_set: Option<u8>,
    /// `temp_current`.
    pub ac_now: Option<i16>,
    /// `countdown_1`.
    pub countdown: Option<u32>,
    /// A sensor's reading as text: "23.5 °C · 61%".
    pub sensor: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    Power(bool),
    Bright(u16),
    ColorTemp(u16),
    AcTemp(u8),
    Timer(u32),
}

/// The `{"commands":[{"code","value"}]}` body for `s`, clamped to what the
/// device accepts; None when the device does not have that data point or
/// the timer is not one of the five values.
pub fn commands(d: &Device, s: Set) -> Option<Value> {
    let (code, value): (&str, Value) = match s {
        Set::Power(on) => (d.power_code.as_deref()?, json!(on)),
        Set::Bright(v) => {
            d.bright?;
            let step = (u32::from(v.clamp(100, 1000)) + 50) / 100 * 100;
            ("bright_value_v2", json!(step.min(1000)))
        }
        Set::ColorTemp(v) => {
            d.color_temp?;
            ("temp_value_v2", json!(v.min(1000)))
        }
        Set::AcTemp(v) => {
            d.ac_set?;
            ("temp_set", json!(v.clamp(16, 30)))
        }
        Set::Timer(secs) => {
            d.countdown?;
            if ![0, 900, 1800, 3600, 7200].contains(&secs) {
                return None;
            }
            ("countdown_1", json!(secs))
        }
    };
    valid_dp_code(code).then(|| json!({"commands":[{"code": code, "value": value}]}))
}

/// A name from Tuya: no control characters, at most 48 characters.
fn clean_name(s: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_control()).collect();
    t.trim().chars().take(48).collect()
}

/// KPlayer's order: `switch_led`, `switch_1`, `switch`, `Power`, `power`,
/// then any boolean data point with "switch" in its name.
fn power_of(status: &[(String, Value)]) -> (Option<String>, Option<bool>) {
    let boolean = |code: &str| {
        status
            .iter()
            .find(|(c, v)| c == code && v.is_boolean())
            .map(|(c, v)| (c.clone(), v.as_bool()))
    };
    for code in ["switch_led", "switch_1", "switch", "Power", "power"] {
        if let Some((c, v)) = boolean(code) {
            return (Some(c), v);
        }
    }
    status
        .iter()
        .find(|(c, v)| c.to_lowercase().contains("switch") && v.is_boolean() && valid_dp_code(c))
        .map_or((None, None), |(c, v)| (Some(c.clone()), v.as_bool()))
}

fn number_text(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

fn last4(id: &str) -> String {
    let n = id.chars().count();
    id.chars().skip(n.saturating_sub(4)).collect()
}

fn parse_device(d: &Value, home_name: &str) -> Option<Device> {
    let id = d["id"].as_str()?.trim().to_owned();
    if !valid_device_id(&id) {
        return None;
    }
    let status: Vec<(String, Value)> = d["status"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| Some((s["code"].as_str()?.to_owned(), s["value"].clone())))
                .collect()
        })
        .unwrap_or_default();
    let get = |code: &str| status.iter().find(|(c, _)| c == code).map(|(_, v)| v);
    let int = |code: &str| get(code).and_then(Value::as_i64);
    let (power_code, on) = power_of(&status);
    let temp = int("va_temperature").map(|t| number_text(t as f64 / 10.0));
    let hum = int("va_humidity")
        .or_else(|| int("humidity_value"))
        .map(|h| h.to_string());
    let sensor = match (temp, hum) {
        (None, None) => None,
        (Some(t), None) => Some(format!("{t} °C")),
        (None, Some(h)) => Some(format!("{h}%")),
        (Some(t), Some(h)) => Some(format!("{t} °C · {h}%")),
    };
    let name = clean_name(d["name"].as_str().unwrap_or(""));
    Some(Device {
        name: if name.is_empty() {
            format!("Smart {}", last4(&id))
        } else {
            name
        },
        room: clean_name(d["roomName"].as_str().unwrap_or(home_name)),
        category: classify(d["category"].as_str().unwrap_or("")),
        online: d["online"].as_bool() == Some(true),
        power_code,
        on,
        bright: int("bright_value_v2").and_then(|v| u16::try_from(v).ok()),
        color_temp: int("temp_value_v2").and_then(|v| u16::try_from(v).ok()),
        ac_set: int("temp_set").and_then(|v| u8::try_from(v).ok()),
        ac_now: int("temp_current").and_then(|v| i16::try_from(v).ok()),
        countdown: int("countdown_1").and_then(|v| u32::try_from(v).ok()),
        sensor,
        id,
    })
}

/// The list of an answer: an array, or an object with the list under
/// `list`, `devices`, `homes` or `data` (as KPlayer reads it).
fn list_of(result: &Value) -> Vec<&Value> {
    let arr = match result {
        Value::Array(a) => Some(a),
        Value::Object(o) => ["list", "devices", "homes", "data"]
            .iter()
            .find_map(|k| o.get(*k).and_then(Value::as_array)),
        _ => None,
    };
    arr.map(|a| a.iter().filter(|v| v.is_object()).collect())
        .unwrap_or_default()
}

/// Why one call failed.
enum CallErr {
    /// Tuya answered 200 with `success: false`.
    Tuya {
        code: String,
        msg: String,
    },
    /// Another HTTP status.
    Http {
        status: u16,
        code: String,
        msg: String,
    },
    Err(TuyaError),
}

impl From<TuyaError> for CallErr {
    fn from(e: TuyaError) -> Self {
        CallErr::Err(e)
    }
}

pub struct Client {
    session: Session,
    http: Arc<dyn KeyedHttp>,
    path: PathBuf,
    devices: Vec<Device>,
    /// No pre-emptive renewal before this (after a renewal that failed
    /// without ending the session).
    renew_after: Option<std::time::Instant>,
    /// The wait after the next such failure; doubles up to `RENEW_RETRY_MAX`.
    renew_wait: Duration,
    renew_base: Duration,
}

/// The first wait after a failed renewal, and the longest.
const RENEW_RETRY: Duration = Duration::from_secs(30);
const RENEW_RETRY_MAX: Duration = Duration::from_secs(600);

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("session", &self.session)
            .field("devices", &self.devices.len())
            .finish()
    }
}

fn code_msg(v: &Option<Value>) -> (String, String) {
    let code = match v.as_ref().map(|v| &v["code"]) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let msg = v
        .as_ref()
        .and_then(|v| v["msg"].as_str())
        .unwrap_or("")
        .to_owned();
    (code, msg)
}

impl Client {
    pub fn new(session: Session, http: Arc<dyn KeyedHttp>, path: PathBuf) -> Client {
        Client {
            session,
            http,
            path,
            devices: Vec::new(),
            renew_after: None,
            renew_wait: RENEW_RETRY,
            renew_base: RENEW_RETRY,
        }
    }

    /// Tests': the first wait after a failed renewal.
    pub fn with_renew_retry(mut self, wait: Duration) -> Client {
        self.renew_wait = wait;
        self.renew_base = wait;
        self
    }

    /// The saved session, if there is one.
    pub fn load(path: PathBuf, http: Arc<dyn KeyedHttp>) -> Option<Client> {
        Session::load(&path).map(|s| Client::new(s, http, path))
    }

    pub fn user_code(&self) -> &str {
        &self.session.user_code
    }

    /// The devices of the last `devices()`, with what `set` changed.
    pub fn cached(&self) -> &[Device] {
        &self.devices
    }

    /// One call, signed and encrypted; the answer's `result` decrypted.
    fn exec(
        &self,
        method: Method,
        api_path: &str,
        params: Option<&Value>,
        body: Option<&Value>,
        cancel: &AtomicBool,
    ) -> Result<(Value, Option<u64>), CallErr> {
        // Whatever the file or the login said: nothing leaves for a host
        // that is not one of Tuya's gateways.
        if !api_host_ok(&self.session.endpoint) {
            return Err(TuyaError::Region.into());
        }
        let rid = crypto::request_id();
        let hash_key = crypto::hash_key(&rid, self.session.refresh.expose());
        let secret = crypto::secret(&rid, "", &hash_key);
        let mut url = format!("{}{api_path}", self.session.endpoint);
        let mut query_enc = String::new();
        if let Some(p) = params {
            query_enc = crypto::encrypt(&p.to_string(), &secret, &crypto::nonce());
            url.push_str(&format!("?encdata={}", pct(&query_enc)));
        }
        let mut body_enc = String::new();
        let mut raw_body: Option<Vec<u8>> = None;
        if let Some(b) = body {
            body_enc = crypto::encrypt(&b.to_string(), &secret, &crypto::nonce());
            raw_body = Some(json!({"encdata": body_enc}).to_string().into_bytes());
        }
        let time = now_ms().to_string();
        let access = self.session.access.expose();
        let sign = crypto::sign(
            &hash_key,
            &[
                ("X-appKey", CLIENT_ID),
                ("X-requestId", &rid),
                ("X-sid", ""),
                ("X-time", &time),
                ("X-token", access),
            ],
            &query_enc,
            &body_enc,
        );
        let mut plain: Vec<(&str, &str)> = vec![
            ("X-appKey", CLIENT_ID),
            ("X-requestId", &rid),
            ("X-sid", ""),
            ("X-time", &time),
            ("X-sign", &sign),
        ];
        if raw_body.is_some() {
            plain.push(("Content-Type", "application/json"));
        }
        let token = Secret::new(access.to_owned());
        let secret_headers = [("X-token", &token)];
        let req = Req {
            method,
            url: &url,
            headers: if access.is_empty() {
                &[]
            } else {
                &secret_headers
            },
            plain_headers: &plain,
            body: raw_body.as_deref(),
            limit: ANSWER_LIMIT,
        };
        let resp = self.http.send(&req, cancel).map_err(|e| match e {
            NetError::Cancelled => CallErr::Err(TuyaError::Cancelled),
            _ => CallErr::Err(TuyaError::Network),
        })?;
        let v: Option<Value> = serde_json::from_slice(&resp.body).ok();
        if resp.status != 200 {
            let (code, msg) = code_msg(&v);
            return Err(CallErr::Http {
                status: resp.status,
                code,
                msg,
            });
        }
        let Some(mut v) = v.filter(Value::is_object) else {
            return Err(TuyaError::Format.into());
        };
        if v["success"].as_bool() != Some(true) {
            let (code, msg) = code_msg(&Some(v));
            return Err(CallErr::Tuya { code, msg });
        }
        let t = v["t"].as_u64();
        let result = match v["result"].take() {
            Value::String(s) if !s.is_empty() => {
                let text = crypto::decrypt(&s, &secret)?;
                serde_json::from_str(&text).unwrap_or(Value::String(text))
            }
            Value::Null => return Err(TuyaError::Format.into()),
            other => other,
        };
        Ok((result, t))
    }

    /// `exec` with the step's failure logged (scrubbed, by step).
    fn step(
        &self,
        step: &str,
        method: Method,
        api_path: &str,
        params: Option<&Value>,
        body: Option<&Value>,
        cancel: &AtomicBool,
    ) -> Result<(Value, Option<u64>), CallErr> {
        let r = self.exec(method, api_path, params, body, cancel);
        let secrets = self.session.secrets();
        match &r {
            Err(CallErr::Tuya { code, msg }) => {
                note(step, Some(200), Some(code), Some(msg), &secrets)
            }
            Err(CallErr::Http { status, code, msg }) => {
                let code = (!code.is_empty()).then_some(code.as_str());
                let msg = (!msg.is_empty()).then_some(msg.as_str());
                note(step, Some(*status), code, msg, &secrets)
            }
            Err(CallErr::Err(TuyaError::Format)) => {
                note(step, None, None, Some("unreadable answer"), &secrets)
            }
            Err(CallErr::Err(TuyaError::Network)) => {
                note(step, None, None, Some("no answer"), &secrets)
            }
            Err(CallErr::Err(TuyaError::Cancelled)) | Ok(_) => {}
            Err(CallErr::Err(e)) => note(step, None, None, Some(&e.to_string()), &secrets),
        }
        r
    }

    /// An authenticated call: renewed first when the token is about to
    /// end, renewed once and retried once after a token code.
    fn request(
        &mut self,
        step: &str,
        method: Method,
        api_path: &str,
        params: Option<Value>,
        body: Option<Value>,
        cancel: &AtomicBool,
    ) -> Result<Value, TuyaError> {
        let left = self.session.expires_ms as i128 - now_ms() as i128;
        let waiting = self
            .renew_after
            .is_some_and(|t| std::time::Instant::now() < t);
        if left <= RENEW_BEFORE.as_millis() as i128 && !waiting {
            // A renewal that only failed on the network leaves the old
            // token its last seconds; a refusal ends the session.
            if let Err(TuyaError::Revoked) = self.renew(cancel) {
                return Err(TuyaError::Revoked);
            }
        }
        let mut renewed = false;
        loop {
            match self.step(
                step,
                method,
                api_path,
                params.as_ref(),
                body.as_ref(),
                cancel,
            ) {
                Ok((v, _)) => return Ok(v),
                Err(CallErr::Err(e)) => return Err(e),
                Err(CallErr::Http { .. }) => return Err(TuyaError::Network),
                Err(CallErr::Tuya { code, msg }) => {
                    if !renewed && TOKEN_CODES.contains(&code.as_str()) {
                        renewed = true;
                        self.renew(cancel)?;
                        continue;
                    }
                    let text = scrub(&format!("({code}) {msg}"), &self.session.secrets());
                    return Err(TuyaError::Api(text));
                }
            }
        }
    }

    /// `GET /v1.0/m/token/<refresh_token>`: new tokens. Tuya refusing it is
    /// `Revoked`: the file keeps only the user code.
    fn renew(&mut self, cancel: &AtomicBool) -> Result<(), TuyaError> {
        let api_path = format!("/v1.0/m/token/{}", pct(self.session.refresh.expose()));
        match self.step("token renewal", Method::Get, &api_path, None, None, cancel) {
            Ok((v, t)) => {
                let access = v["accessToken"].as_str().unwrap_or("");
                let refresh = v["refreshToken"].as_str().unwrap_or("");
                if access.is_empty() || refresh.is_empty() {
                    note(
                        "token renewal",
                        Some(200),
                        None,
                        Some("tokens missing in the answer"),
                        &self.session.secrets(),
                    );
                    return self.renew_failed(TuyaError::Format);
                }
                self.renew_after = None;
                self.renew_wait = self.renew_base;
                self.session.access = Secret::new(access.to_owned());
                self.session.refresh = Secret::new(refresh.to_owned());
                if let Some(uid) = v["uid"].as_str().filter(|u| !u.is_empty()) {
                    self.session.uid = uid.to_owned();
                }
                let t = t.filter(|t| *t > 1_000_000_000_000).unwrap_or_else(now_ms);
                let expire = v["expireTime"].as_u64().unwrap_or(7200).min(30 * 24 * 3600);
                self.session.expires_ms = t + expire * 1000;
                if let Err(e) = self.session.save(&self.path) {
                    log::warn!("tuya: session not saved: {e}");
                }
                Ok(())
            }
            // Tuya says the refresh token itself is no good: the session
            // is over. Any other refusal (busy, rate limit, a 500) keeps
            // the tokens, as the SDK does, and is tried again later.
            Err(CallErr::Tuya { code, .. }) if TOKEN_CODES.contains(&code.as_str()) => {
                self.revoke()
            }
            Err(CallErr::Tuya { code, msg }) => {
                let text = scrub(&format!("({code}) {msg}"), &self.session.secrets());
                self.renew_failed(TuyaError::Api(text))
            }
            Err(CallErr::Http { .. }) => self.renew_failed(TuyaError::Network),
            Err(CallErr::Err(e)) => self.renew_failed(e),
        }
    }

    /// A renewal that did not end the session: no new try before a wait
    /// that doubles (30 s up to 10 min); the old token goes on meanwhile.
    fn renew_failed(&mut self, e: TuyaError) -> Result<(), TuyaError> {
        if e != TuyaError::Cancelled {
            self.renew_after = Some(std::time::Instant::now() + self.renew_wait);
            self.renew_wait = (self.renew_wait * 2).min(RENEW_RETRY_MAX);
        }
        Err(e)
    }

    fn revoke(&mut self) -> Result<(), TuyaError> {
        if let Err(e) = save_user_code_only(&self.path, &self.session.user_code) {
            log::warn!("tuya: session not cleared: {e}");
        }
        self.devices.clear();
        Err(TuyaError::Revoked)
    }

    /// The account's devices: every home's, else the access list; online
    /// first, then by name, at most `MAX_DEVICES`.
    pub fn devices(&mut self, cancel: &AtomicBool) -> Result<Vec<Device>, TuyaError> {
        let homes = self.request(
            "home list",
            Method::Get,
            "/v1.0/m/life/users/homes",
            None,
            None,
            cancel,
        )?;
        let mut merged: Vec<Device> = Vec::new();
        let add = |merged: &mut Vec<Device>, result: &Value, home_name: &str| {
            for d in list_of(result) {
                if let Some(dev) = parse_device(d, home_name) {
                    if !merged.iter().any(|m| m.id == dev.id) {
                        merged.push(dev);
                    }
                }
            }
        };
        for home in list_of(&homes).into_iter().take(MAX_HOMES) {
            let home_id = ["ownerId", "homeId", "id"]
                .iter()
                .find_map(|k| match &home[*k] {
                    Value::String(s) if !s.is_empty() => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .filter(|h| {
                    h.len() <= 32
                        && h.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                });
            let Some(home_id) = home_id else {
                continue;
            };
            let home_name = clean_name(home["name"].as_str().unwrap_or("Smart Life"));
            let result = self.request(
                "device list",
                Method::Get,
                "/v1.0/m/life/ha/home/devices",
                Some(json!({"homeId": home_id})),
                None,
                cancel,
            )?;
            add(&mut merged, &result, &home_name);
        }
        if merged.is_empty() {
            // Devices shared with the account but in no home of its own;
            // a failure here is not the list's.
            match self.request(
                "device list",
                Method::Get,
                "/v1.0/m/life/ha/access/devices",
                None,
                None,
                cancel,
            ) {
                Ok(result) => add(&mut merged, &result, "Smart Life"),
                Err(e @ (TuyaError::Revoked | TuyaError::Cancelled)) => return Err(e),
                Err(_) => {}
            }
        }
        merged.sort_by(|a, b| {
            b.online
                .cmp(&a.online)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        merged.truncate(MAX_DEVICES);
        self.devices = merged.clone();
        Ok(merged)
    }

    /// Sends one change to a device of the last list (asked for when there
    /// is none) and applies it to the cached row.
    pub fn set(&mut self, id: &str, s: Set, cancel: &AtomicBool) -> Result<(), TuyaError> {
        if !valid_device_id(id) {
            return Err(TuyaError::Api("invalid device id".into()));
        }
        if self.devices.is_empty() {
            self.devices(cancel)?;
        }
        let Some(dev) = self.devices.iter().find(|d| d.id == id) else {
            return Err(TuyaError::Api("unknown device".into()));
        };
        let Some(body) = commands(dev, s) else {
            return Err(TuyaError::Api("the device does not take that".into()));
        };
        let value = body["commands"][0]["value"].as_u64();
        let path = format!("/v1.1/m/thing/{}/commands", pct(id));
        self.request("command", Method::Post, &path, None, Some(body), cancel)?;
        if let Some(d) = self.devices.iter_mut().find(|d| d.id == id) {
            let v = value.and_then(|v| u16::try_from(v).ok());
            match s {
                Set::Power(on) => d.on = Some(on),
                Set::Bright(_) => d.bright = v.or(d.bright),
                Set::ColorTemp(_) => d.color_temp = v.or(d.color_temp),
                Set::AcTemp(_) => d.ac_set = v.and_then(|v| u8::try_from(v).ok()).or(d.ac_set),
                Set::Timer(secs) => d.countdown = Some(secs),
            }
        }
        Ok(())
    }

    /// Best effort: asks Tuya to end the session, then deletes the file.
    pub fn logout(mut self, cancel: &AtomicBool) {
        if !self.session.terminal_id.is_empty() {
            let body = json!({
                "accessToken": self.session.access.expose(),
                "terminalId": self.session.terminal_id,
            });
            let _ = self.step(
                "logout",
                Method::Post,
                "/v1.0/m/token/terminal/expire",
                None,
                Some(&body),
                cancel,
            );
        }
        let _ = std::fs::remove_file(&self.path);
        self.devices.clear();
    }
}
