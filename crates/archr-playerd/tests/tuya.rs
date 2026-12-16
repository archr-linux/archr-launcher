//! Casa Smart's backend (plan 5, Task 15): the Tuya device-sharing protocol
//! KPlayer's tuya_ctl.py and Home Assistant's tuya-device-sharing-sdk speak.
//!
//! The fixtures under tests/fixtures/tuya are HAND-MADE from tuya_ctl.py's
//! request and response shapes (nobody with a Smart Life account has
//! recorded them: see docs/arch-player/raw/ledger-plan5.md). The fake
//! transport below plays Tuya's part faithfully: it derives the same
//! hash_key and secret from the request's own `X-requestId`, CHECKS the
//! signature, decrypts the query and body, and encrypts every `result`.

use archr_player_proto::{Command, Reply, TuyaFail, TuyaSet, TuyaState};
use archr_playerd::engine::fake::FakeEngine;
use archr_playerd::resume::ResumeStore;
use archr_playerd::state::{ClientId, Player, Power};
use archr_playerd::tuya::api::{classify, commands, Category, Client, Device, Set};
use archr_playerd::tuya::crypto;
use archr_playerd::tuya::login::{self, Qr, Session};
use archr_playerd::tuya::{
    api_host_ok, valid_device_id, valid_dp_code, valid_qr_token, valid_user_code, Clock, Service,
    TuyaError, CLIENT_ID, DEFAULT_API_HOST, LIST_TTL, LOGIN_HOST, MAX_DEVICES, QR_GIVE_UP, QR_POLL,
    RENEW_BEFORE, SCHEMA,
};
use archr_scraper::keyed::{KeyedHttp, Method, Req, Resp, Secret};
use archr_scraper::NetError;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static NEVER: AtomicBool = AtomicBool::new(false);

const RID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";
const RT: &str = "6f1c2b8e9a3d4c5b7e8f9a0b1c2d3e4f";
const HK: &str = "4cae3c9478ca94f4ba5d467cb6ce3a75";
const SECRET: &str = "1b7fcbe33deb0685";

fn fixture(name: &str) -> Value {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/tuya")
            .join(name),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

// ---------------------------------------------------------------- the log

static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;
impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        LOGS.lock().unwrap().push(format!("{}", r.args()));
    }
    fn flush(&self) {}
}

fn capture_logs() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        log::set_logger(&Capture).unwrap();
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn logged() -> String {
    LOGS.lock().unwrap().join("\n")
}

// ------------------------------------------------------- the fake of Tuya

#[derive(Clone)]
enum Ans {
    /// Sent as is (the QR broker's answers are not encrypted).
    Plain(Value),
    /// Tuya's authenticated answer: `result` is encrypted for the request.
    Enc(Value),
    Http(u16),
    Net,
}

struct Route {
    method: Method,
    prefix: String,
    answers: VecDeque<Ans>,
}

#[derive(Clone, Debug)]
struct Call {
    method: Method,
    url: String,
    /// Decrypted query (`encdata`) and body, when sent.
    params: Option<Value>,
    body: Option<Value>,
    token: Option<String>,
    sign_ok: bool,
    raw_body: Option<String>,
}

struct Web {
    routes: Mutex<Vec<Route>>,
    calls: Mutex<Vec<Call>>,
    /// The refresh token the client holds: what Tuya's secret is made of.
    refresh: Mutex<String>,
    gate: Mutex<()>,
}

impl Web {
    fn new(refresh: &str) -> Arc<Web> {
        Arc::new(Web {
            routes: Mutex::new(Vec::new()),
            calls: Mutex::new(Vec::new()),
            refresh: Mutex::new(refresh.to_owned()),
            gate: Mutex::new(()),
        })
    }

    fn route(&self, method: Method, prefix: &str, answers: Vec<Ans>) {
        self.routes.lock().unwrap().push(Route {
            method,
            prefix: prefix.to_owned(),
            answers: answers.into(),
        });
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    fn urls(&self) -> Vec<String> {
        self.calls().into_iter().map(|c| c.url).collect()
    }

    fn count(&self, needle: &str) -> usize {
        self.calls()
            .iter()
            .filter(|c| c.url.contains(needle))
            .count()
    }
}

fn header<'a>(req: &'a Req, name: &str) -> Option<&'a str> {
    req.plain_headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| *v)
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

impl KeyedHttp for Web {
    fn send(&self, req: &Req, _cancel: &AtomicBool) -> Result<Resp, NetError> {
        let _one = self.gate.lock().unwrap();
        let url = req.url.to_owned();
        let mut call = Call {
            method: req.method,
            url: url.clone(),
            params: None,
            body: None,
            token: req
                .headers
                .iter()
                .find(|(n, _)| *n == "X-token")
                .map(|(_, v)| v.expose().to_owned()),
            sign_ok: true,
            raw_body: req.body.map(|b| String::from_utf8(b.to_vec()).unwrap()),
        };
        // The authenticated calls carry the headers of the protocol.
        let rid = header(req, "X-requestId").map(str::to_owned);
        let mut secret = String::new();
        if let Some(rid) = &rid {
            assert_eq!(header(req, "X-appKey"), Some(CLIENT_ID));
            assert_eq!(
                header(req, "X-sid"),
                Some(""),
                "sent, empty, as the SDK does"
            );
            let hash_key = crypto::hash_key(rid, &self.refresh.lock().unwrap());
            secret = crypto::secret(rid, "", &hash_key);
            let query_enc = url
                .split_once("encdata=")
                .map(|(_, q)| pct_decode(q))
                .unwrap_or_default();
            let body_enc = match &call.raw_body {
                Some(b) => {
                    let v: Value = serde_json::from_str(b).unwrap();
                    v["encdata"].as_str().unwrap().to_owned()
                }
                None => String::new(),
            };
            let token = call.token.clone().unwrap_or_default();
            let time = header(req, "X-time").unwrap_or("");
            let h = [
                ("X-appKey", CLIENT_ID),
                ("X-requestId", rid.as_str()),
                ("X-sid", header(req, "X-sid").unwrap_or("")),
                ("X-time", time),
                ("X-token", token.as_str()),
            ];
            let want = crypto::sign(&hash_key, &h, &query_enc, &body_enc);
            call.sign_ok = header(req, "X-sign") == Some(want.as_str());
            if !query_enc.is_empty() {
                call.params = Some(
                    serde_json::from_str(&crypto::decrypt(&query_enc, &secret).unwrap()).unwrap(),
                );
            }
            if !body_enc.is_empty() {
                call.body = Some(
                    serde_json::from_str(&crypto::decrypt(&body_enc, &secret).unwrap()).unwrap(),
                );
            }
            if req.body.is_some() {
                assert_eq!(header(req, "Content-Type"), Some("application/json"));
            }
        }
        self.calls.lock().unwrap().push(call);
        let mut routes = self.routes.lock().unwrap();
        let path = url.split_once("://").unwrap().1;
        let path = &path[path.find('/').unwrap()..];
        let Some(route) = routes
            .iter_mut()
            .filter(|r| r.method == req.method && path.starts_with(&r.prefix))
            .max_by_key(|r| r.prefix.len())
        else {
            return Err(NetError::Failed);
        };
        let ans = if route.answers.len() > 1 {
            route.answers.pop_front().unwrap()
        } else {
            route.answers.front().cloned().unwrap()
        };
        let ok = |v: &Value| {
            Ok(Resp {
                status: 200,
                headers: Vec::new(),
                body: serde_json::to_vec(v).unwrap(),
            })
        };
        match ans {
            Ans::Net => Err(NetError::Failed),
            Ans::Http(status) => Ok(Resp {
                status,
                headers: Vec::new(),
                body: b"<html>gateway</html>".to_vec(),
            }),
            Ans::Plain(v) => ok(&v),
            Ans::Enc(mut v) => {
                // Tuya's `t` is its own clock: now (the fixtures' is old).
                if v.get("t").is_some() {
                    v["t"] = json!(now_ms());
                }
                if let Some(result) = v.get("result").filter(|r| !r.is_string() && !r.is_null()) {
                    if path.starts_with("/v1.0/m/token/") && !path.contains("terminal") {
                        if let Some(n) = result["refreshToken"].as_str() {
                            *self.refresh.lock().unwrap() = n.to_owned();
                        }
                    }
                    let enc = crypto::encrypt(&result.to_string(), &secret, &crypto::nonce());
                    v["result"] = Value::String(enc);
                }
                ok(&v)
            }
        }
    }
}

// ----------------------------------------------------------------- helpers

fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn session(endpoint: &str, expires_in_ms: i64) -> Session {
    Session {
        user_code: "ab12cd".into(),
        username: "someone@example.invalid".into(),
        uid: "eu0123456789abcdefgh".into(),
        terminal_id: "term0123456789abcdef".into(),
        access: Secret::new("dummy-access-start-00000000".into()),
        refresh: Secret::new(RT.into()),
        expires_ms: (now_ms() as i64 + expires_in_ms) as u64,
        endpoint: endpoint.to_owned(),
    }
}

fn web_with_account() -> Arc<Web> {
    let web = Web::new(RT);
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(fixture("homes.json"))],
    );
    web.route(
        Method::Get,
        "/v1.0/m/life/ha/home/devices",
        vec![Ans::Enc(fixture("devices_home1.json"))],
    );
    web.route(
        Method::Post,
        "/v1.1/m/thing/",
        vec![Ans::Enc(fixture("command_ok.json"))],
    );
    web.route(
        Method::Get,
        "/v1.0/m/token/",
        vec![Ans::Enc(fixture("token_ok.json"))],
    );
    web.route(
        Method::Post,
        "/v1.0/m/token/terminal/expire",
        vec![Ans::Enc(json!({"success":true,"result":true,"t":1}))],
    );
    web
}

fn client(web: &Arc<Web>, endpoint: &str, expires_in_ms: i64, path: &Path) -> Client {
    Client::new(
        session(endpoint, expires_in_ms),
        web.clone(),
        path.to_path_buf(),
    )
}

fn device(code_values: &[(&str, Value)]) -> Device {
    let mut d = Device {
        id: "bf0000000000000001aaaa".into(),
        name: "x".into(),
        room: String::new(),
        category: Category::Light,
        online: true,
        power_code: None,
        on: None,
        bright: None,
        color_temp: None,
        ac_set: None,
        ac_now: None,
        countdown: None,
        sensor: None,
    };
    for (c, v) in code_values {
        match *c {
            "power" => {
                d.power_code = Some("switch_led".into());
                d.on = v.as_bool();
            }
            "bright" => d.bright = v.as_u64().map(|n| n as u16),
            "temp" => d.color_temp = v.as_u64().map(|n| n as u16),
            "ac" => d.ac_set = v.as_u64().map(|n| n as u8),
            "cd" => d.countdown = v.as_u64().map(|n| n as u32),
            _ => panic!(),
        }
    }
    d
}

// ------------------------------------------------------------------ crypto

#[test]
fn secret_matches_tuya_sharing() {
    // The inputs and outputs below were produced from the algorithm of
    // tuya-device-sharing-sdk's `_secret_generating` (HMAC-SHA256 keyed by
    // the request id over hash_key, plus "_" and the sid's ecode when a sid
    // exists; the first 16 hex characters).
    assert_eq!(crypto::hash_key(RID, RT), HK);
    assert_eq!(crypto::secret(RID, "", HK), SECRET);
    assert_eq!(
        crypto::secret(RID, "AbCdEfGhIjKlMnOpQrSt", HK),
        "6a03db910f7fc5bf"
    );
    // A short sid whose characters point past its end does not panic.
    let _ = crypto::secret(RID, "zz", HK);
}

const ENC_VECTOR: &str = "QUJDREVGR0hKS01OnaEnoPNI9vCdkmbetLOUMAscv0+AzBfV9SxV8JeB6+ZAhvM=";

#[test]
fn encrypt_decrypt_round_trip() {
    for text in [
        "{}",
        r#"{"homeId":"123456"}"#,
        "ação – 日本語 ✓",
        &"x".repeat(5000),
    ] {
        let n = crypto::nonce();
        let enc = crypto::encrypt(text, SECRET, &n);
        assert_eq!(crypto::decrypt(&enc, SECRET).unwrap(), text);
        // The nonce leads: 12 bytes are 16 base64 characters.
        let b = base64_nonce(&n);
        assert!(enc.starts_with(&b), "{enc}");
    }
}

fn base64_nonce(n: &[u8; 12]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(n)
}

#[test]
fn decrypt_known_vector() {
    assert_eq!(
        crypto::decrypt(ENC_VECTOR, SECRET).unwrap(),
        r#"{"homeId":"123456"}"#
    );
    assert_eq!(
        crypto::encrypt(r#"{"homeId":"123456"}"#, SECRET, b"ABCDEFGHJKMN"),
        ENC_VECTOR
    );
}

#[test]
fn decrypt_failures_are_errors_never_panics() {
    let mut tampered = ENC_VECTOR.to_owned().into_bytes();
    tampered[30] ^= 1;
    let tampered = String::from_utf8(tampered).unwrap();
    for bad in [
        "",
        "!!!not base64!!!",
        "QUJD",
        &ENC_VECTOR[..40],
        tampered.as_str(),
    ] {
        assert_eq!(
            crypto::decrypt(bad, SECRET),
            Err(TuyaError::Format),
            "{bad}"
        );
    }
    // The wrong key, and a key of the wrong length.
    assert_eq!(
        crypto::decrypt(ENC_VECTOR, "0000000000000000"),
        Err(TuyaError::Format)
    );
    assert_eq!(crypto::decrypt(ENC_VECTOR, "short"), Err(TuyaError::Format));
    assert_eq!(crypto::encrypt("{}", "short", &[0; 12]), "");
}

#[test]
fn sign_header_order_and_skips_empty() {
    let enc = ENC_VECTOR;
    // Order is the protocol's whatever the caller's; empty values are left out.
    let h = [
        ("X-token", "tok123"),
        ("X-time", "1765900000000"),
        ("X-sid", ""),
        ("X-requestId", RID),
        ("X-appKey", CLIENT_ID),
    ];
    assert_eq!(
        crypto::sign(HK, &h, enc, ""),
        "f2c4b0e467a48e9494df0f296040c6cadecd847a3267b72e848d62dbb7b540aa"
    );
    // Query and body follow the headers.
    let h = [
        ("X-appKey", "A"),
        ("X-requestId", "R"),
        ("X-sid", ""),
        ("X-time", "1"),
        ("X-token", ""),
    ];
    assert_eq!(
        crypto::sign(HK, &h, "qq", "bb"),
        "5844c253d368a903dba173cd8e9c0b4230b59045b7c9e55b184895fc47370e83"
    );
}

#[test]
fn nonce_alphabet_and_length() {
    const A: &str = "ABCDEFGHJKMNPQRSTWXYZabcdefhijkmnprstwxyz2345678";
    let mut seen = std::collections::HashSet::new();
    for _ in 0..200 {
        let n = crypto::nonce();
        assert_eq!(n.len(), 12);
        assert!(n.iter().all(|b| A.as_bytes().contains(b)), "{n:?}");
        seen.insert(n);
    }
    assert!(seen.len() > 190, "random");
}

// --------------------------------------------------------------- the hosts

#[test]
fn api_host_ok_rules() {
    for ok in [
        "https://apigw.tuyaus.com",
        "https://apigw.tuyaeu.com",
        "https://apigw.tuyacn.com",
        "https://apigw.tuyain.com",
        "https://apigw-ueaz.tuyaus.com",
        "https://apigw-weaz.tuyaeu.com",
    ] {
        assert!(api_host_ok(ok), "{ok}");
    }
    for no in [
        "http://apigw.tuyaus.com",
        "https://apigw.tuyaus.com:8443",
        "https://apigw.tuyaus.com/x",
        "https://apigw.tuyaus.com/",
        "https://user@apigw.tuyaus.com",
        "https://apigw.tuyaus.com@evil.example",
        "https://apigw.tuyaus.com.evil.example",
        "https://tuyaus.com.evil",
        "https://apigw.iotbing.com",
        "https://apigw.tuyajp.com",
        "https://apigw-.tuyaus.com",
        "https://apigw-u3az.tuyaus.com",
        "https://apigw-UEAZ.tuyaus.com",
        "https://APIGW.TUYAUS.COM",
        "https://apigw-ue.az.tuyaus.com",
        "https://evil.example/apigw.tuyaus.com",
        "https://apigw.tuyaus.com?x",
        "https://apigw.tuyaus.com#x",
        "https://apigw.tuyaus.com ",
        "",
        "apigw.tuyaus.com",
    ] {
        assert!(!api_host_ok(no), "{no:?}");
    }
    assert_eq!(LOGIN_HOST, "https://apigw.iotbing.com");
    assert_eq!(DEFAULT_API_HOST, "https://apigw.tuyaus.com");
    assert_eq!(CLIENT_ID, "HA_3y9q4ak7g4ephrvke");
    assert_eq!(SCHEMA, "haauthorize");
}

#[test]
fn the_transport_filter_matches_the_rules() {
    use archr_playerd::tuya::transport_host_ok;
    for ok in [
        "apigw.iotbing.com",
        "apigw.tuyaeu.com",
        "apigw-ueaz.tuyaus.com",
    ] {
        assert!(transport_host_ok(ok), "{ok}");
    }
    for no in [
        "evil.example",
        "apigw.tuyaus.com.evil",
        "apigw.iotbing.com.x",
        "a b",
    ] {
        assert!(!transport_host_ok(no), "{no}");
    }
}

#[test]
fn the_daemons_curl_reaches_only_the_broker_and_the_gateways() {
    let c = archr_playerd::tuya::transport(std::env::temp_dir().join("archr-tuya-test-tmp"));
    for ok in [
        "https://apigw.iotbing.com/v1.0/x",
        "https://apigw.tuyaeu.com/v1.0/x?encdata=a%2Bb",
        "https://apigw-ueaz.tuyaus.com/x",
    ] {
        assert!(c.allowed(ok), "{ok}");
    }
    for no in [
        "http://apigw.iotbing.com/",
        "https://apigw.iotbing.com:8443/",
        "https://evil.example/apigw.tuyaus.com",
        "https://apigw.tuyaus.com@evil.example/",
        "https://apigw.tuyaus.com.evil.example/",
        "https://api.spotify.com/",
    ] {
        assert!(!c.allowed(no), "{no}");
    }
}

#[test]
fn validators() {
    assert!(
        valid_user_code("ab12") && valid_user_code("A_b-9") && valid_user_code(&"a".repeat(32))
    );
    for no in ["ab", "a b", &"a".repeat(33), "ab\n12", "ab/12", "ação1"] {
        assert!(!valid_user_code(no), "{no:?}");
    }
    assert!(valid_qr_token("abcdefgh") && valid_qr_token("a.b:c-d_e12345"));
    assert!(
        !valid_qr_token("short")
            && !valid_qr_token("abcdefgh/..")
            && !valid_qr_token(&"a".repeat(181))
    );
    assert!(valid_device_id("abcdef") && valid_device_id(&"a".repeat(64)));
    assert!(
        !valid_device_id("abcde")
            && !valid_device_id("ab/../cdef")
            && !valid_device_id(&"a".repeat(65))
    );
    assert!(valid_dp_code("switch_1") && valid_dp_code(&"a".repeat(48)));
    assert!(!valid_dp_code("") && !valid_dp_code("a b") && !valid_dp_code(&"a".repeat(49)));
}

// ------------------------------------------------------------------- login

fn login_web() -> Arc<Web> {
    let web = Web::new(RT);
    web.route(
        Method::Post,
        "/v1.0/m/life/home-assistant/qrcode/tokens?",
        vec![Ans::Plain(fixture("login_start.json"))],
    );
    web
}

#[test]
fn start_url_has_client_id_user_code_schema() {
    let web = login_web();
    let qr = login::start(&*web, "ab12cd", &NEVER).unwrap();
    let calls = web.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].url,
        "https://apigw.iotbing.com/v1.0/m/life/home-assistant/qrcode/tokens?clientid=HA_3y9q4ak7g4ephrvke&usercode=ab12cd&schema=haauthorize"
    );
    assert_eq!(calls[0].method, Method::Post);
    assert!(calls[0].raw_body.as_deref().is_none_or(str::is_empty));
    assert_eq!(qr.token, "Qr9xK2mP7vL4nB8tZ3cY");
}

#[test]
fn qr_content_format() {
    let web = login_web();
    let qr = login::start(&*web, "ab12cd", &NEVER).unwrap();
    assert_eq!(qr.content, "tuyaSmart--qrLogin?token=Qr9xK2mP7vL4nB8tZ3cY");
}

#[test]
fn bad_user_code_refused_before_request() {
    let web = login_web();
    for bad in ["ab", "a b", &"a".repeat(33), "", "ab%2fcd", "a&b=c1"] {
        assert_eq!(
            login::start(&*web, bad, &NEVER).err(),
            Some(TuyaError::BadUserCode),
            "{bad:?}"
        );
    }
    let qr = Qr {
        token: "Qr9xK2mP7vL4nB8tZ3cY".into(),
        content: String::new(),
    };
    assert_eq!(
        login::poll(&*web, &qr, "a b", &NEVER).err(),
        Some(TuyaError::BadUserCode)
    );
    let evil = Qr {
        token: "../../x/../../etc".into(),
        content: String::new(),
    };
    assert_eq!(
        login::poll(&*web, &evil, "ab12cd", &NEVER).err(),
        Some(TuyaError::Format)
    );
    assert!(web.calls().is_empty(), "nothing left the daemon");
}

#[test]
fn a_refused_user_code_is_bad_user_code() {
    let web = Web::new(RT);
    web.route(
        Method::Post,
        "/v1.0/m/life/home-assistant/qrcode/tokens?",
        vec![Ans::Plain(
            json!({"success":false,"code":"2017","msg":"user code invalid","t":1}),
        )],
    );
    assert_eq!(
        login::start(&*web, "ab12cd", &NEVER).err(),
        Some(TuyaError::BadUserCode)
    );
    // A token that is not the shape the poll takes is not followed.
    let web = Web::new(RT);
    web.route(
        Method::Post,
        "/v1.0/m/life/home-assistant/qrcode/tokens?",
        vec![Ans::Plain(
            json!({"success":true,"result":{"qrcode":"../x"},"t":1}),
        )],
    );
    assert_eq!(
        login::start(&*web, "ab12cd", &NEVER).err(),
        Some(TuyaError::Format)
    );
}

fn poll_web(done: &str) -> (Arc<Web>, Qr) {
    let web = login_web();
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![
            Ans::Plain(fixture("login_pending.json")),
            Ans::Plain(fixture(done)),
        ],
    );
    let qr = login::start(&*web, "ab12cd", &NEVER).unwrap();
    (web, qr)
}

#[test]
fn poll_none_until_tokens_then_session_saved_0600() {
    let (web, qr) = poll_web("login_done_us.json");
    assert!(login::poll(&*web, &qr, "ab12cd", &NEVER).unwrap().is_none());
    let s = login::poll(&*web, &qr, "ab12cd", &NEVER).unwrap().unwrap();
    assert_eq!(
        web.urls().last().unwrap(),
        "https://apigw.iotbing.com/v1.0/m/life/home-assistant/qrcode/tokens/Qr9xK2mP7vL4nB8tZ3cY?clientid=HA_3y9q4ak7g4ephrvke&usercode=ab12cd"
    );
    assert_eq!(s.user_code, "ab12cd");
    assert_eq!(s.username, "someone@example.invalid");
    assert_eq!(s.terminal_id, "term0123456789abcdef");
    assert_eq!(s.endpoint, "https://apigw.tuyaus.com");
    // expire_time is seconds from the answer's own `t`.
    assert_eq!(s.expires_ms, 1765900009000 + 7200 * 1000);

    let d = dir();
    let path = d.path().join("cfg/tuya.json");
    s.save(&path).unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert!(
        !std::fs::read_dir(path.parent().unwrap()).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("tmp"))
    );
    let back = Session::load(&path).unwrap();
    assert_eq!(back.access.expose(), s.access.expose());
    assert_eq!(back.refresh.expose(), s.refresh.expose());
    assert_eq!(back.endpoint, s.endpoint);
    assert_eq!(back.expires_ms, s.expires_ms);
    assert_eq!(back.user_code, "ab12cd");
}

#[test]
fn login_keeps_the_answers_endpoint() {
    for (done, endpoint) in [
        ("login_done_eu.json", "https://apigw.tuyaeu.com"),
        ("login_done_regional.json", "https://apigw-ueaz.tuyaus.com"),
    ] {
        let (web, qr) = poll_web(done);
        login::poll(&*web, &qr, "ab12cd", &NEVER).unwrap();
        let s = login::poll(&*web, &qr, "ab12cd", &NEVER).unwrap().unwrap();
        assert_eq!(s.endpoint, endpoint);
        // Every later call, and the renewal, goes to that gateway.
        let api = web_with_account();
        *api.refresh.lock().unwrap() = s.refresh.expose().to_owned();
        let d = dir();
        let mut c = Client::new(
            Session {
                expires_ms: now_ms() + 30_000,
                ..s
            },
            api.clone(),
            d.path().join("tuya.json"),
        );
        c.devices(&NEVER).unwrap();
        assert!(api.count("/v1.0/m/token/") >= 1, "renewed");
        let urls = api.urls();
        assert!(!urls.is_empty());
        for u in urls {
            assert!(u.starts_with(&format!("{endpoint}/")), "{u}");
        }
        assert!(Session::load(&d.path().join("tuya.json"))
            .unwrap()
            .endpoint
            .eq(endpoint));
    }
}

#[test]
fn foreign_endpoint_refused_as_unsupported_region() {
    capture_logs();
    let (web, qr) = poll_web("login_done_foreign.json");
    assert!(login::poll(&*web, &qr, "ab12cd", &NEVER).unwrap().is_none());
    assert_eq!(
        login::poll(&*web, &qr, "ab12cd", &NEVER).err(),
        Some(TuyaError::Region)
    );
    // Nothing was sent to the foreign host: the only requests are the
    // broker's.
    for u in web.urls() {
        assert!(u.starts_with(LOGIN_HOST), "{u}");
    }
    assert!(
        logged().contains("apigw.evil.example"),
        "the host is logged"
    );
    assert!(!logged().contains("dummy-access-xx"), "never the tokens");
    // A saved session naming a foreign gateway is not loaded either.
    let d = dir();
    let p = d.path().join("tuya.json");
    std::fs::write(
        &p,
        r#"{"user_code":"ab12cd","access_token":"a","refresh_token":"r","endpoint":"https://apigw.evil.example","expires_ms":1}"#,
    )
    .unwrap();
    assert!(Session::load(&p).is_none());
}

#[test]
fn an_answer_without_endpoint_and_old_files_use_the_default_gateway() {
    let (web, qr) = poll_web("login_done_no_endpoint.json");
    login::poll(&*web, &qr, "ab12cd", &NEVER).unwrap();
    let s = login::poll(&*web, &qr, "ab12cd", &NEVER).unwrap().unwrap();
    assert_eq!(s.endpoint, DEFAULT_API_HOST);
    // A session saved before multi-region has no endpoint.
    let d = dir();
    let p = d.path().join("tuya.json");
    std::fs::write(
        &p,
        r#"{"user_code":"ab12cd","access_token":"a","refresh_token":"r","expires_ms":1}"#,
    )
    .unwrap();
    assert_eq!(Session::load(&p).unwrap().endpoint, DEFAULT_API_HOST);
    // No tokens: no session, but the user code is there.
    std::fs::write(&p, r#"{"user_code":"ab12cd"}"#).unwrap();
    assert!(Session::load(&p).is_none());
    assert_eq!(login::load_user_code(&p).as_deref(), Some("ab12cd"));
    // Garbage is no session and no panic.
    std::fs::write(&p, "{{{{").unwrap();
    assert!(Session::load(&p).is_none());
    assert!(login::load_user_code(&p).is_none());
}

struct FakeClock {
    t: Mutex<Duration>,
    sleeps: Mutex<Vec<Duration>>,
    on_sleep: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock {
            t: Mutex::new(Duration::ZERO),
            sleeps: Mutex::new(Vec::new()),
            on_sleep: Mutex::new(None),
        }
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        *self.t.lock().unwrap()
    }
    fn sleep(&self, d: Duration, _cancel: &AtomicBool) {
        *self.t.lock().unwrap() += d;
        self.sleeps.lock().unwrap().push(d);
        if let Some(f) = &*self.on_sleep.lock().unwrap() {
            f();
        }
    }
}

#[test]
fn qr_gives_up_after_10_min() {
    let web = login_web();
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(fixture("login_pending.json"))],
    );
    let clock = FakeClock::new();
    let mut shown = Vec::new();
    let r = login::link(&*web, "ab12cd", &NEVER, &clock, &mut |q: &Qr| {
        shown.push(q.content.clone())
    });
    assert_eq!(r.err(), Some(TuyaError::QrExpired));
    assert_eq!(shown.len(), 1);
    assert!(clock.now() >= QR_GIVE_UP && clock.now() < QR_GIVE_UP + QR_POLL * 2);
    let polls = web.count("/qrcode/tokens/Qr9");
    assert!((200..=220).contains(&polls), "{polls} polls in 10 minutes");
    assert!(clock.sleeps.lock().unwrap().iter().all(|d| *d == QR_POLL));
}

#[test]
fn link_ends_with_the_session_and_tolerates_a_dropped_poll() {
    let web = login_web();
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![
            Ans::Plain(fixture("login_pending.json")),
            Ans::Net,
            Ans::Plain(fixture("login_done_eu.json")),
        ],
    );
    let clock = FakeClock::new();
    let s = login::link(&*web, "ab12cd", &NEVER, &clock, &mut |_| {}).unwrap();
    assert_eq!(s.endpoint, "https://apigw.tuyaeu.com");
    assert_eq!(web.count("/qrcode/tokens/Qr9"), 3);
}

#[test]
fn link_cancel_stops_polling() {
    let web = login_web();
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(fixture("login_pending.json"))],
    );
    let clock = FakeClock::new();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    *clock.on_sleep.lock().unwrap() = Some(Box::new(move || c2.store(true, Ordering::SeqCst)));
    let r = login::link(&*web, "ab12cd", &cancel, &clock, &mut |_| {});
    assert_eq!(r.err(), Some(TuyaError::Cancelled));
    assert_eq!(
        web.count("/qrcode/tokens/Qr9"),
        1,
        "no poll after the cancel"
    );
}

// --------------------------------------------------------------------- api

#[test]
fn classify_kplayer_lists() {
    for c in ["dj", "dd", "fwd", "xdd", "dc", "tgq", "tgkg", "DJ"] {
        assert_eq!(classify(c), Category::Light, "{c}");
    }
    for c in ["cz", "pc", "kg", "tdq", "dlq"] {
        assert_eq!(classify(c), Category::Plug, "{c}");
    }
    for c in ["kt", "wk", "fs", "cs", "qn", "kj"] {
        assert_eq!(classify(c), Category::Climate, "{c}");
    }
    for c in ["wsdcg", "pir", "mcs", "rqbj", "ywbj", "sj", "ldcg"] {
        assert_eq!(classify(c), Category::Sensor, "{c}");
    }
    for c in ["", "zzz", "dj2"] {
        assert_eq!(classify(c), Category::Other, "{c}");
    }
}

#[test]
fn homes_then_devices_then_fallback() {
    let web = web_with_account();
    let d = dir();
    let mut c = client(
        &web,
        "https://apigw.tuyaeu.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    let list = c.devices(&NEVER).unwrap();
    // Both homes were asked, each with its id in the encrypted query.
    let calls = web.calls();
    assert!(
        calls.iter().all(|c| c.sign_ok),
        "every call is signed right"
    );
    assert!(calls[0]
        .url
        .starts_with("https://apigw.tuyaeu.com/v1.0/m/life/users/homes"));
    assert!(calls[0].params.is_none() && calls[0].body.is_none());
    let homes: Vec<Value> = calls
        .iter()
        .filter(|c| c.url.contains("/ha/home/devices"))
        .map(|c| c.params.clone().unwrap())
        .collect();
    assert_eq!(
        homes,
        vec![json!({"homeId":"10000001"}), json!({"homeId":"10000002"})]
    );
    assert!(calls
        .iter()
        .all(|c| c.token.as_deref() == Some("dummy-access-start-00000000")));
    // The same device list comes for both homes: one entry per id.
    assert_eq!(list.len(), 5);
    // Online first, then by name.
    let names: Vec<_> = list.iter().map(|d| (d.online, d.name.as_str())).collect();
    assert_eq!(
        names,
        vec![
            (true, "Ar condicionado"),
            (true, "Luz da sala"),
            (true, "Sensor da varanda"),
            (true, "Tomada do ventilador"),
            (false, "Abajur"),
        ]
    );
    let by = |n: &str| list.iter().find(|d| d.name == n).unwrap();
    let luz = by("Luz da sala");
    assert_eq!(luz.id, "bf0000000000000001aaaa");
    assert_eq!(luz.room, "Sala");
    assert_eq!(luz.category, Category::Light);
    assert_eq!(luz.power_code.as_deref(), Some("switch_led"));
    assert_eq!(luz.on, Some(true));
    assert_eq!(
        (luz.bright, luz.color_temp, luz.countdown),
        (Some(800), Some(500), Some(0))
    );
    let ar = by("Ar condicionado");
    assert_eq!(
        (ar.power_code.as_deref(), ar.ac_set, ar.ac_now),
        (Some("switch"), Some(24), Some(26))
    );
    let s = by("Sensor da varanda");
    assert_eq!(s.category, Category::Sensor);
    assert_eq!(s.power_code, None);
    assert_eq!(s.sensor.as_deref(), Some("23.5 °C · 61%"));
    // A home of no devices at all: the access list answers instead.
    let web = web_with_account();
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(fixture("homes_empty.json"))],
    );
    web.route(
        Method::Get,
        "/v1.0/m/life/ha/access/devices",
        vec![Ans::Enc(fixture("access_devices.json"))],
    );
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    let list = c.devices(&NEVER).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Luz compartilhada");
    assert_eq!(web.count("/ha/access/devices"), 1);
    assert_eq!(web.count("/ha/home/devices"), 0);
    // When the first homes' devices are there the fallback is not asked.
    let web = web_with_account();
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    c.devices(&NEVER).unwrap();
    assert_eq!(web.count("/ha/access/devices"), 0);
}

#[test]
fn malformed_devices_are_dropped_not_trusted() {
    let web = web_with_account();
    web.route(
        Method::Get,
        "/v1.0/m/life/ha/home/devices",
        vec![Ans::Enc(json!({"success":true,"t":1,"result":[
            {"id":"../../etc/passwd","name":"evil","category":"dj","online":true,"status":[]},
            {"id":"bf0000000000000009zzzz","name":"  Nome\u{7}com\u{1b}controle  ","category":"dj","online":true,
             "status":[{"code":"switch_led","value":"yes"},{"code":"bright_value_v2","value":"high"},{"code":7,"value":true},"junk"]},
            {"id":"bf0000000000000010zzzz","name":"","category":"cz","online":1},
            "junk", 5, null
        ]}))],
    );
    let d = dir();
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    let list = c.devices(&NEVER).unwrap();
    assert_eq!(list.len(), 2, "{list:?}");
    let a = list.iter().find(|d| d.id.ends_with("9zzzz")).unwrap();
    assert_eq!(a.name, "Nomecomcontrole");
    assert_eq!((a.on, a.bright, a.power_code.clone()), (None, None, None));
    let b = list.iter().find(|d| d.id.ends_with("0zzzz")).unwrap();
    assert_eq!(b.name, "Smart zzzz");
    assert!(!b.online, "a number is not `true`");
}

#[test]
fn power_code_detected_in_kplayer_order() {
    let status = |codes: &[(&str, Value)]| -> Option<String> {
        let web = web_with_account();
        let list: Vec<Value> = vec![
            json!({"id":"bf0000000000000001aaaa","name":"d","category":"cz","online":true,
            "status": codes.iter().map(|(c, v)| json!({"code": c, "value": v})).collect::<Vec<_>>()}),
        ];
        web.route(
            Method::Get,
            "/v1.0/m/life/ha/home/devices",
            vec![Ans::Enc(json!({"success":true,"t":1,"result":list}))],
        );
        let d = dir();
        let mut c = client(
            &web,
            "https://apigw.tuyaus.com",
            3_600_000,
            &d.path().join("t.json"),
        );
        c.devices(&NEVER).unwrap().remove(0).power_code
    };
    let t = json!(true);
    // The order is switch_led, switch_1, switch, Power, power ...
    assert_eq!(
        status(&[
            ("switch", t.clone()),
            ("switch_1", t.clone()),
            ("switch_led", t.clone())
        ])
        .as_deref(),
        Some("switch_led")
    );
    assert_eq!(
        status(&[
            ("power", t.clone()),
            ("switch", t.clone()),
            ("switch_1", t.clone())
        ])
        .as_deref(),
        Some("switch_1")
    );
    assert_eq!(
        status(&[
            ("power", t.clone()),
            ("Power", t.clone()),
            ("switch", t.clone())
        ])
        .as_deref(),
        Some("switch")
    );
    assert_eq!(
        status(&[("power", t.clone()), ("Power", t.clone())]).as_deref(),
        Some("Power")
    );
    assert_eq!(status(&[("power", t.clone())]).as_deref(), Some("power"));
    // ... then any boolean whose name has "switch" in it.
    assert_eq!(
        status(&[("switch_usb1", json!(false)), ("cur_power", json!(3))]).as_deref(),
        Some("switch_usb1")
    );
    // A value that is not a boolean does not count.
    assert_eq!(
        status(&[("switch_1", json!("on")), ("countdown_1", json!(0))]),
        None
    );
    assert_eq!(status(&[]), None);
}

#[test]
fn commands_ranges_clamped() {
    let light = device(&[
        ("power", json!(true)),
        ("bright", json!(800)),
        ("temp", json!(500)),
        ("cd", json!(0)),
    ]);
    let one = |v: Option<Value>| v.map(|v| v["commands"].clone());
    assert_eq!(
        one(commands(&light, Set::Power(false))),
        Some(json!([{"code":"switch_led","value":false}]))
    );
    assert_eq!(
        one(commands(&light, Set::Bright(1050))),
        Some(json!([{"code":"bright_value_v2","value":1000}]))
    );
    assert_eq!(
        one(commands(&light, Set::Bright(0))),
        Some(json!([{"code":"bright_value_v2","value":100}]))
    );
    assert_eq!(
        one(commands(&light, Set::Bright(640))),
        Some(json!([{"code":"bright_value_v2","value":600}]))
    );
    assert_eq!(
        one(commands(&light, Set::ColorTemp(1500))),
        Some(json!([{"code":"temp_value_v2","value":1000}]))
    );
    assert_eq!(
        one(commands(&light, Set::ColorTemp(0))),
        Some(json!([{"code":"temp_value_v2","value":0}]))
    );
    for (secs, want) in [
        (0, Some(0)),
        (900, Some(900)),
        (1800, Some(1800)),
        (3600, Some(3600)),
        (7200, Some(7200)),
        (600, None),
        (7201, None),
    ] {
        assert_eq!(
            one(commands(&light, Set::Timer(secs))),
            want.map(|n| json!([{"code":"countdown_1","value":n}])),
            "{secs}"
        );
    }
    let ac = device(&[("power", json!(true)), ("ac", json!(24))]);
    assert_eq!(
        one(commands(&ac, Set::AcTemp(31))),
        Some(json!([{"code":"temp_set","value":30}]))
    );
    assert_eq!(
        one(commands(&ac, Set::AcTemp(5))),
        Some(json!([{"code":"temp_set","value":16}]))
    );
    assert_eq!(
        one(commands(&ac, Set::AcTemp(22))),
        Some(json!([{"code":"temp_set","value":22}]))
    );
    // What a device does not have is not sent to it.
    assert!(commands(&ac, Set::Bright(500)).is_none());
    assert!(commands(&ac, Set::ColorTemp(500)).is_none());
    assert!(commands(&ac, Set::Timer(900)).is_none());
    assert!(commands(&light, Set::AcTemp(22)).is_none());
    let bare = device(&[]);
    assert!(commands(&bare, Set::Power(true)).is_none());
}

#[test]
fn devices_cap_48_online_first() {
    let web = web_with_account();
    let many: Vec<Value> = (0..70)
        .map(|i| {
            json!({"id": format!("bf00000000000000{i:02}xxxx"), "name": format!("Lamp {:02}", 70 - i),
                   "category":"dj","online": i % 2 == 0, "status":[{"code":"switch_led","value":true}]})
        })
        .collect();
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(
            json!({"success":true,"t":1,"result":[{"ownerId":"1","name":"Casa"}]}),
        )],
    );
    web.route(
        Method::Get,
        "/v1.0/m/life/ha/home/devices",
        vec![Ans::Enc(json!({"success":true,"t":1,"result":many}))],
    );
    let d = dir();
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    let list = c.devices(&NEVER).unwrap();
    assert_eq!(MAX_DEVICES, 48);
    assert_eq!(list.len(), 48);
    // 35 are online: all of them are in, sorted by name, then the offline.
    assert!(list[..35].iter().all(|d| d.online));
    assert!(list[35..].iter().all(|d| !d.online));
    assert!(list[..35].windows(2).all(|w| w[0].name <= w[1].name));
}

#[test]
fn set_sends_the_clamped_command_for_the_listed_device() {
    let web = web_with_account();
    let d = dir();
    let mut c = client(
        &web,
        "https://apigw.tuyaeu.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    c.devices(&NEVER).unwrap();
    c.set("bf0000000000000001aaaa", Set::Bright(1050), &NEVER)
        .unwrap();
    let post = web
        .calls()
        .into_iter()
        .find(|c| c.method == Method::Post)
        .unwrap();
    assert!(post.sign_ok);
    assert!(post
        .url
        .starts_with("https://apigw.tuyaeu.com/v1.1/m/thing/bf0000000000000001aaaa/commands"));
    assert_eq!(
        post.body,
        Some(json!({"commands":[{"code":"bright_value_v2","value":1000}]}))
    );
    // The cached row follows what was asked.
    let row = c
        .cached()
        .iter()
        .find(|d| d.id == "bf0000000000000001aaaa")
        .unwrap()
        .clone();
    assert_eq!(row.bright, Some(1000));
    // Unknown, malformed and unsupported ones never reach Tuya.
    let before = web.calls().len();
    for (id, s) in [
        ("bf0000000000000099nope", Set::Power(true)),
        ("../../x", Set::Power(true)),
        ("bf0000000000000004dddd", Set::Power(true)),
        ("bf0000000000000003cccc", Set::Bright(500)),
    ] {
        assert!(c.set(id, s, &NEVER).is_err(), "{id}");
    }
    assert_eq!(web.calls().len(), before);
}

#[test]
fn token_renewed_before_expiry_once() {
    let web = web_with_account();
    let d = dir();
    let path = d.path().join("tuya.json");
    // 30 s left: inside RENEW_BEFORE.
    assert_eq!(RENEW_BEFORE, Duration::from_secs(60));
    let c = Arc::new(Mutex::new(client(
        &web,
        "https://apigw.tuyaeu.com",
        30_000,
        &path,
    )));
    c.lock().unwrap().devices(&NEVER).unwrap();
    // Two sets at the same time share the one client: one renewal.
    let ids = ["bf0000000000000001aaaa", "bf0000000000000002bbbb"];
    let hs: Vec<_> = ids
        .iter()
        .map(|id| {
            let c = c.clone();
            let id = id.to_string();
            std::thread::spawn(move || {
                c.lock()
                    .unwrap()
                    .set(&id, Set::Power(true), &NEVER)
                    .unwrap()
            })
        })
        .collect();
    for h in hs {
        h.join().unwrap();
    }
    assert_eq!(web.count("/v1.0/m/token/dummy-refresh"), 0);
    assert_eq!(
        web.count(&format!("/v1.0/m/token/{RT}")),
        1,
        "{:?}",
        web.urls()
    );
    // The calls after it carry the new access token; the file the new tokens.
    let calls = web.calls();
    let renew = calls
        .iter()
        .position(|c| c.url.contains("/v1.0/m/token/"))
        .unwrap();
    assert_eq!(
        calls[renew].token.as_deref(),
        Some("dummy-access-start-00000000")
    );
    assert!(calls[renew + 1..]
        .iter()
        .all(|c| c.token.as_deref() == Some("dummy-access-new-000000000000")));
    assert!(calls.iter().all(|c| c.sign_ok));
    let saved = Session::load(&path).unwrap();
    assert_eq!(saved.access.expose(), "dummy-access-new-000000000000");
    assert_eq!(saved.refresh.expose(), "dummy-refresh-new-1111111111");
    assert!(
        saved.expires_ms > now_ms() + 7000 * 1000,
        "expireTime counts from Tuya's t"
    );
    assert_eq!(saved.endpoint, "https://apigw.tuyaeu.com");
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // A client with time left does not renew.
    let web = web_with_account();
    let mut c = client(
        &web,
        "https://apigw.tuyaeu.com",
        3_600_000,
        &d.path().join("t2.json"),
    );
    c.devices(&NEVER).unwrap();
    assert_eq!(web.count("/v1.0/m/token/"), 0);
}

#[test]
fn code_1010_renews_and_retries_once() {
    for code in ["1010", "28841001", "1004"] {
        let web = web_with_account();
        web.route(
            Method::Get,
            "/v1.0/m/life/users/homes",
            vec![
                Ans::Enc(json!({"success":false,"code":code,"msg":"token invalid","t":1})),
                Ans::Enc(fixture("homes.json")),
            ],
        );
        let d = dir();
        let mut c = client(
            &web,
            "https://apigw.tuyaus.com",
            3_600_000,
            &d.path().join("tuya.json"),
        );
        c.devices(&NEVER).unwrap();
        assert_eq!(web.count("/v1.0/m/token/"), 1, "{code}");
        assert_eq!(
            web.count("/v1.0/m/life/users/homes"),
            2,
            "{code}: once more, not again"
        );
    }
    // Still refused after the renewal: the error is Tuya's, no third try.
    let web = web_with_account();
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(
            json!({"success":false,"code":"1010","msg":"token invalid","t":1}),
        )],
    );
    let d = dir();
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    assert!(matches!(c.devices(&NEVER), Err(TuyaError::Api(_))));
    assert_eq!(web.count("/v1.0/m/life/users/homes"), 2);
    assert_eq!(web.count("/v1.0/m/token/"), 1);
    // Another code is not a reason to renew.
    let web = web_with_account();
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(fixture("error_other.json"))],
    );
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    assert_eq!(
        c.devices(&NEVER).err(),
        Some(TuyaError::Api("(2406) permission deny".into()))
    );
    assert_eq!(web.count("/v1.0/m/token/"), 0);
}

#[test]
fn refused_renewal_is_revoked_and_keeps_user_code() {
    let web = web_with_account();
    web.route(
        Method::Get,
        "/v1.0/m/token/",
        vec![Ans::Enc(fixture("token_refused.json"))],
    );
    let d = dir();
    let path = d.path().join("tuya.json");
    session("https://apigw.tuyaeu.com", 30_000)
        .save(&path)
        .unwrap();
    let mut c = Client::new(Session::load(&path).unwrap(), web.clone(), path.clone());
    assert_eq!(c.devices(&NEVER).err(), Some(TuyaError::Revoked));
    assert!(Session::load(&path).is_none(), "no session left");
    let text = std::fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v, json!({"user_code":"ab12cd"}), "only the user code stays");
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!text.contains("dummy-") && !text.contains(RT));
    // The same through a 1010 on a call.
    let web = web_with_account();
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(fixture("error_1010.json"))],
    );
    web.route(
        Method::Get,
        "/v1.0/m/token/",
        vec![Ans::Enc(fixture("token_refused.json"))],
    );
    session("https://apigw.tuyaeu.com", 3_600_000)
        .save(&path)
        .unwrap();
    let mut c = Client::new(Session::load(&path).unwrap(), web, path.clone());
    assert_eq!(c.devices(&NEVER).err(), Some(TuyaError::Revoked));
    assert_eq!(login::load_user_code(&path).as_deref(), Some("ab12cd"));
    // A renewal that fails on the network does not revoke anything.
    let web = web_with_account();
    web.route(Method::Get, "/v1.0/m/token/", vec![Ans::Net]);
    session("https://apigw.tuyaeu.com", 30_000)
        .save(&path)
        .unwrap();
    let mut c = Client::new(Session::load(&path).unwrap(), web, path.clone());
    assert!(c.devices(&NEVER).is_ok(), "the old token still has 30 s");
    assert!(Session::load(&path).is_some());
}

#[test]
fn logout_calls_expire_then_deletes_file() {
    let web = web_with_account();
    let d = dir();
    let path = d.path().join("tuya.json");
    session("https://apigw.tuyaeu.com", 3_600_000)
        .save(&path)
        .unwrap();
    let c = Client::new(Session::load(&path).unwrap(), web.clone(), path.clone());
    c.logout(&NEVER);
    let calls = web.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, Method::Post);
    assert!(calls[0]
        .url
        .starts_with("https://apigw.tuyaeu.com/v1.0/m/token/terminal/expire"));
    assert_eq!(
        calls[0].body,
        Some(
            json!({"accessToken":"dummy-access-start-00000000","terminalId":"term0123456789abcdef"})
        )
    );
    assert!(!path.exists());
    // Best effort: a dead network still deletes the file.
    let web = Web::new(RT);
    session("https://apigw.tuyaeu.com", 3_600_000)
        .save(&path)
        .unwrap();
    Client::new(Session::load(&path).unwrap(), web, path.clone()).logout(&NEVER);
    assert!(!path.exists());
}

#[test]
fn requests_only_to_the_two_hosts() {
    let d = dir();
    let login = login_web();
    login.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(fixture("login_done_regional.json"))],
    );
    let clock = FakeClock::new();
    let s = login::link(&*login, "ab12cd", &NEVER, &clock, &mut |_| {}).unwrap();
    let api = web_with_account();
    *api.refresh.lock().unwrap() = s.refresh.expose().to_owned();
    let mut c = Client::new(
        Session {
            expires_ms: now_ms() + 30_000,
            ..s
        },
        api.clone(),
        d.path().join("tuya.json"),
    );
    c.devices(&NEVER).unwrap();
    c.set("bf0000000000000001aaaa", Set::Power(false), &NEVER)
        .unwrap();
    c.logout(&NEVER);
    let mut all = login.urls();
    all.extend(api.urls());
    assert!(all.len() >= 8, "{all:?}");
    for u in &all {
        assert!(
            u.starts_with(LOGIN_HOST) || u.starts_with("https://apigw-ueaz.tuyaus.com/"),
            "{u}"
        );
    }
    // The client refuses to send anywhere else even if told to.
    let web = web_with_account();
    let mut bad = session("https://apigw.evil.example", 3_600_000);
    bad.endpoint = "https://apigw.evil.example".into();
    let mut c = Client::new(bad, web.clone(), d.path().join("x.json"));
    assert_eq!(c.devices(&NEVER).err(), Some(TuyaError::Region));
    assert!(web.calls().is_empty());
}

#[test]
fn answer_trouble_is_an_error_never_a_panic() {
    let d = dir();
    let cases: Vec<(Vec<Ans>, TuyaError)> = vec![
        (vec![Ans::Net], TuyaError::Network),
        (vec![Ans::Http(502)], TuyaError::Network),
        (vec![Ans::Plain(json!("a string"))], TuyaError::Format),
        (
            vec![Ans::Plain(
                json!({"success":true,"result":"@@@not-encrypted@@@","t":1}),
            )],
            TuyaError::Format,
        ),
        (
            vec![Ans::Plain(
                json!({"success":true,"result":ENC_VECTOR,"t":1}),
            )],
            TuyaError::Format,
        ),
        (
            vec![Ans::Plain(json!({"success":true,"t":1}))],
            TuyaError::Format,
        ),
    ];
    for (answers, want) in cases {
        let web = web_with_account();
        web.route(Method::Get, "/v1.0/m/life/users/homes", answers);
        let mut c = client(
            &web,
            "https://apigw.tuyaus.com",
            3_600_000,
            &d.path().join("tuya.json"),
        );
        assert_eq!(c.devices(&NEVER).err(), Some(want.clone()), "{want:?}");
    }
}

// ----------------------------------------------- logs, debug and secrets

#[test]
fn failures_are_logged_redacted_per_step() {
    capture_logs();
    let d = dir();
    let long_id = "bf0000000000000001aaaa";
    // QR token request.
    let web = Web::new(RT);
    web.route(
        Method::Post,
        "/v1.0/m/life/home-assistant/qrcode/tokens?",
        vec![Ans::Plain(
            json!({"success":false,"code":"2017","msg":"boom-qrstart user ab12cd","t":1}),
        )],
    );
    let _ = login::start(&*web, "ab12cd", &NEVER);
    // QR poll with an unreadable answer shape.
    let web = login_web();
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(
            json!({"success":true,"result":"boom-qrpoll-shape","t":1}),
        )],
    );
    let qr = login::start(&*web, "ab12cd", &NEVER).unwrap();
    let _ = login::poll(&*web, &qr, "ab12cd", &NEVER);
    // Homes, devices, command, renewal.
    let web = web_with_account();
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(
            json!({"success":false,"code":"2406","msg":"boom-homes","t":1}),
        )],
    );
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("t.json"),
    );
    let _ = c.devices(&NEVER);
    let web = web_with_account();
    web.route(
        Method::Get,
        "/v1.0/m/life/ha/home/devices",
        vec![Ans::Enc(
            json!({"success":false,"code":"2407","msg":"boom-devices","t":1}),
        )],
    );
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("t.json"),
    );
    let _ = c.devices(&NEVER);
    let web = web_with_account();
    web.route(
        Method::Post,
        "/v1.1/m/thing/",
        vec![Ans::Enc(json!({"success":false,"code":"2408","msg":format!("boom-command {long_id} dummy-access-start-00000000"),"t":1}))],
    );
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        3_600_000,
        &d.path().join("t.json"),
    );
    c.devices(&NEVER).unwrap();
    let _ = c.set(long_id, Set::Power(true), &NEVER);
    let web = web_with_account();
    web.route(Method::Get, "/v1.0/m/token/", vec![Ans::Http(503)]);
    let mut c = client(
        &web,
        "https://apigw.tuyaus.com",
        10_000,
        &d.path().join("t.json"),
    );
    let _ = c.devices(&NEVER);
    let text = logged();
    for step in [
        "qr token request",
        "qr poll",
        "home list",
        "device list",
        "command",
        "token renewal",
    ] {
        assert!(text.contains(step), "step {step:?} missing in:\n{text}");
    }
    assert!(
        text.contains("boom-qrstart") && text.contains("code 2017"),
        "{text}"
    );
    assert!(
        text.contains("boom-homes") && text.contains("code 2406"),
        "{text}"
    );
    assert!(
        text.contains("boom-devices") && text.contains("code 2407"),
        "{text}"
    );
    assert!(
        text.contains("boom-command") && text.contains("code 2408"),
        "{text}"
    );
    assert!(text.contains("http 503"), "{text}");
    // Never a token, the user code, a uid or a whole device id.
    for secret in [
        "dummy-access",
        "dummy-refresh",
        RT,
        "ab12cd",
        "eu0123456789abcdefgh",
        "term0123456789abcdef",
        "someone@example",
        long_id,
        "Qr9xK2mP7vL4nB8tZ3cY",
    ] {
        assert!(!text.contains(secret), "{secret} leaked in:\n{text}");
    }
    assert!(
        text.contains("aaaa"),
        "the id may be shortened to its last four"
    );
}

#[test]
fn no_token_in_logs_snapshot_or_debug() {
    capture_logs();
    let s = session("https://apigw.tuyaeu.com", 3_600_000);
    let dbg = format!("{s:?} {:?}", s.access);
    for secret in [
        "dummy-access",
        RT,
        "eu0123456789",
        "term0123",
        "someone@",
        "ab12cd",
    ] {
        assert!(!dbg.contains(secret), "{secret} in {dbg}");
    }
    let web = web_with_account();
    let d = dir();
    let c = client(
        &web,
        "https://apigw.tuyaeu.com",
        3_600_000,
        &d.path().join("tuya.json"),
    );
    let dbg = format!("{c:?}");
    assert!(!dbg.contains("dummy-access") && !dbg.contains(RT), "{dbg}");
    let err = format!("{:?} {}", TuyaError::Api("x".into()), TuyaError::Revoked);
    assert!(!err.contains("dummy"));
    // The daemon's whole path: link, list, set, renew; then the snapshot,
    // the wire and the logs hold no token.
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    link_and_wait(&svc, "ab12cd");
    let snap = svc.info().unwrap();
    let wire = serde_json::to_string(&snap).unwrap();
    let dbg = format!("{snap:?}");
    for text in [&wire, &dbg, &logged()] {
        for secret in [
            "dummy-access",
            "dummy-refresh",
            RT,
            "eu0123456789abcdefgh",
            "term0123456789abcdef",
            "someone@example",
        ] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
    assert!(wire.contains("ab12cd"), "the user code is shown by S18d");
    let _ = web;
}

// ------------------------------------------------------ service and player

fn service_with_account(root: &Path) -> (Service, Arc<Web>) {
    let web = Web::new("dummy-refresh-eu-111111111111111");
    web.route(
        Method::Post,
        "/v1.0/m/life/home-assistant/qrcode/tokens?",
        vec![Ans::Plain(fixture("login_start.json"))],
    );
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![
            Ans::Plain(fixture("login_pending.json")),
            Ans::Plain(fixture("login_done_eu.json")),
        ],
    );
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(fixture("homes.json"))],
    );
    web.route(
        Method::Get,
        "/v1.0/m/life/ha/home/devices",
        vec![
            Ans::Enc(fixture("devices_home1.json")),
            Ans::Enc(fixture("devices_home2.json")),
        ],
    );
    web.route(
        Method::Post,
        "/v1.1/m/thing/",
        vec![Ans::Enc(fixture("command_ok.json"))],
    );
    web.route(
        Method::Post,
        "/v1.0/m/token/terminal/expire",
        vec![Ans::Enc(json!({"success":true,"result":true,"t":1}))],
    );
    let svc = Service::spawn(
        web.clone(),
        root.join("tuya.json"),
        root.join("tuya-panel.json"),
    )
    .with_clock(Arc::new(FastClock));
    (svc, web)
}

/// Polls in a few milliseconds instead of 2.8 s.
struct FastClock;
impl Clock for FastClock {
    fn now(&self) -> Duration {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        START.get_or_init(Instant::now).elapsed()
    }
    fn sleep(&self, d: Duration, cancel: &AtomicBool) {
        let end = Instant::now() + d.min(Duration::from_millis(5));
        while Instant::now() < end && !cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn wait_for(
    svc: &Service,
    what: &str,
    f: impl Fn(&archr_player_proto::TuyaInfo) -> bool,
) -> archr_player_proto::TuyaInfo {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(i) = svc.info() {
            if f(&i) {
                return i;
            }
        }
        assert!(Instant::now() < end, "waiting for {what}: {:?}", svc.info());
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn link_and_wait(svc: &Service, code: &str) {
    svc.link_start(code).unwrap();
    wait_for(svc, "ready", |i| i.state == TuyaState::Ready);
}

#[test]
fn nothing_runs_until_a_client_asks() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    std::thread::sleep(Duration::from_millis(100));
    assert!(web.calls().is_empty(), "no request at start");
    assert!(
        svc.info().is_none(),
        "no tuya in the snapshot before an ask"
    );
    // Even with a saved session: reading the file is not asking Tuya.
    session("https://apigw.tuyaeu.com", 3_600_000)
        .save(&d.path().join("tuya.json"))
        .unwrap();
    let (svc2, web2) = service_with_account(d.path());
    std::thread::sleep(Duration::from_millis(100));
    assert!(web2.calls().is_empty());
    drop((svc, svc2));
}

#[test]
fn the_link_shows_the_qr_then_lists_the_devices() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    svc.list(false).unwrap();
    let i = wait_for(&svc, "not linked", |i| i.state == TuyaState::NotLinked);
    assert!(i.rows.is_empty() && i.user_code.is_empty());
    assert!(web.calls().is_empty(), "not linked: nothing to ask");
    svc.link_start("ab12cd").unwrap();
    let i = wait_for(&svc, "qr", |i| matches!(i.state, TuyaState::Linking { .. }));
    assert_eq!(
        i.state,
        TuyaState::Linking {
            qr: "tuyaSmart--qrLogin?token=Qr9xK2mP7vL4nB8tZ3cY".into()
        }
    );
    assert_eq!(i.user_code, "ab12cd");
    let i = wait_for(&svc, "ready", |i| i.state == TuyaState::Ready);
    assert_eq!(i.rows.len(), 6);
    assert_eq!(i.rows[0].name, "Ar condicionado");
    let luz = i.rows.iter().find(|r| r.name == "Luz da sala").unwrap();
    assert_eq!(
        (luz.on, luz.bright, luz.state.as_str()),
        (Some(true), Some(800), "80%")
    );
    let ar = i.rows.iter().find(|r| r.name == "Ar condicionado").unwrap();
    assert_eq!((ar.ac_set, ar.state.as_str()), (Some(24), "26 °C"));
    assert_eq!(
        i.rows
            .iter()
            .find(|r| r.name == "Sensor da varanda")
            .unwrap()
            .state,
        "23.5 °C · 61%"
    );
    // The session is on disk (0600) with the EU endpoint.
    let s = Session::load(&d.path().join("tuya.json")).unwrap();
    assert_eq!(s.endpoint, "https://apigw.tuyaeu.com");
    for u in web.urls() {
        assert!(
            u.starts_with(LOGIN_HOST) || u.starts_with("https://apigw.tuyaeu.com/"),
            "{u}"
        );
    }
}

#[test]
fn list_uses_the_cache_for_30_s_and_refresh_asks_again() {
    assert_eq!(LIST_TTL, Duration::from_secs(30));
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    link_and_wait(&svc, "ab12cd");
    let asked = web.count("/ha/home/devices");
    svc.list(false).unwrap();
    wait_for(&svc, "ready", |i| i.state == TuyaState::Ready);
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(
        web.count("/ha/home/devices"),
        asked,
        "inside LIST_TTL: the list is not asked again"
    );
    svc.list(true).unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while web.count("/ha/home/devices") == asked && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(web.count("/ha/home/devices") > asked, "refresh asks");
}

#[test]
fn set_changes_the_row_and_forget_clears_everything() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    link_and_wait(&svc, "ab12cd");
    svc.set("bf0000000000000002bbbb", TuyaSet::Power { on: true })
        .unwrap();
    let i = wait_for(&svc, "plug on", |i| {
        i.rows
            .iter()
            .any(|r| r.id == "bf0000000000000002bbbb" && r.on == Some(true))
    });
    assert_eq!(i.state, TuyaState::Ready);
    assert_eq!(
        web.count("/v1.1/m/thing/bf0000000000000002bbbb/commands"),
        1
    );
    // A malformed id or user code never reaches the worker.
    assert!(svc.set("../x", TuyaSet::Power { on: true }).is_err());
    assert!(svc.link_start("a b").is_err());
    svc.forget().unwrap();
    wait_for(&svc, "forgotten", |i| {
        i.state == TuyaState::NotLinked && i.rows.is_empty() && i.user_code.is_empty()
    });
    assert!(!d.path().join("tuya.json").exists());
    assert_eq!(web.count("/terminal/expire"), 1);
}

#[test]
fn a_bad_user_code_and_a_cancel_are_states_not_errors() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    web.route(
        Method::Post,
        "/v1.0/m/life/home-assistant/qrcode/tokens?",
        vec![Ans::Plain(
            json!({"success":false,"code":"2017","msg":"nope","t":1}),
        )],
    );
    svc.link_start("ab12cd").unwrap();
    let i = wait_for(&svc, "bad code", |i| {
        matches!(i.state, TuyaState::Failed { .. })
    });
    assert_eq!(
        i.state,
        TuyaState::Failed {
            error: TuyaFail::BadUserCode
        }
    );
    assert_eq!(i.user_code, "ab12cd", "S18c keeps it filled in");
    // A cancel while the QR waits.
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(fixture("login_pending.json"))],
    );
    svc.link_start("ab12cd").unwrap();
    wait_for(&svc, "qr", |i| matches!(i.state, TuyaState::Linking { .. }));
    svc.link_cancel().unwrap();
    let i = wait_for(&svc, "cancelled", |i| i.state == TuyaState::NotLinked);
    assert_eq!(i.user_code, "ab12cd");
    let polls = web.count("/qrcode/tokens/Qr9");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        web.count("/qrcode/tokens/Qr9"),
        polls,
        "no poll after the cancel"
    );
    assert!(
        !d.path().join("tuya.json").exists()
            || Session::load(&d.path().join("tuya.json")).is_none()
    );
}

#[test]
fn a_foreign_gateway_is_the_region_state() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(fixture("login_done_foreign.json"))],
    );
    svc.link_start("ab12cd").unwrap();
    let i = wait_for(&svc, "region", |i| {
        matches!(i.state, TuyaState::Failed { .. })
    });
    assert_eq!(
        i.state,
        TuyaState::Failed {
            error: TuyaFail::Region
        }
    );
    assert!(Session::load(&d.path().join("tuya.json")).is_none());
}

#[test]
fn revoked_session_goes_back_to_not_linked_with_the_code() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    link_and_wait(&svc, "ab12cd");
    web.route(
        Method::Get,
        "/v1.0/m/life/users/homes",
        vec![Ans::Enc(fixture("error_1010.json"))],
    );
    web.route(
        Method::Get,
        "/v1.0/m/token/",
        vec![Ans::Enc(fixture("token_refused.json"))],
    );
    svc.list(true).unwrap();
    let i = wait_for(&svc, "revoked", |i| i.state == TuyaState::NotLinked);
    assert_eq!(i.user_code, "ab12cd");
    assert!(i.rows.is_empty());
    assert_eq!(
        login::load_user_code(&d.path().join("tuya.json")).as_deref(),
        Some("ab12cd")
    );
}

#[test]
fn hidden_ids_come_from_the_panel_file() {
    let d = dir();
    std::fs::write(
        d.path().join("tuya-panel.json"),
        r#"{"hidden":["bf0000000000000005eeee","../junk"]}"#,
    )
    .unwrap();
    let (svc, _web) = service_with_account(d.path());
    link_and_wait(&svc, "ab12cd");
    let i = svc.info().unwrap();
    let hidden: Vec<_> = i
        .rows
        .iter()
        .filter(|r| r.hidden)
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(hidden, vec!["Abajur"]);
}

struct NoPower;
impl Power for NoPower {
    fn power_off(&mut self) {}
    fn backlight(&mut self, _: u8) {}
}

#[test]
fn the_player_carries_tuya_in_its_snapshot_and_takes_the_commands() {
    let d = dir();
    let (svc, _web) = service_with_account(d.path());
    let store = ResumeStore::load(&d.path().join("resume.json"));
    let mut pl = Player::new(FakeEngine::default(), NoPower, store, Instant::now()).with_tuya(svc);
    let now = Instant::now();
    assert!(pl.snapshot().tuya.is_none(), "absent until asked");
    // A bad code and a bad id are refused at the door.
    let bad = pl.handle(
        ClientId(1),
        Command::TuyaLinkStart {
            user_code: "a b".into(),
        },
        now,
    );
    assert!(matches!(bad, Reply::Err { .. }), "{bad:?}");
    let bad = pl.handle(
        ClientId(1),
        Command::TuyaSet {
            device: "../x".into(),
            set: TuyaSet::Power { on: true },
        },
        now,
    );
    assert!(matches!(bad, Reply::Err { .. }), "{bad:?}");
    assert!(matches!(
        pl.handle(
            ClientId(1),
            Command::TuyaLinkStart {
                user_code: "ab12cd".into()
            },
            now
        ),
        Reply::Ok { .. }
    ));
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        pl.drain_tuya_wake();
        let events = pl.tick(Instant::now());
        if pl
            .snapshot()
            .tuya
            .as_ref()
            .is_some_and(|t| t.state == TuyaState::Ready)
        {
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, archr_player_proto::Event::State(s) if s.tuya.is_some())),
                "the change is an event"
            );
            break;
        }
        assert!(Instant::now() < end, "{:?}", pl.snapshot().tuya);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(pl.snapshot().tuya.as_ref().unwrap().rows.len(), 6);
    assert!(pl.tuya_fd().is_some(), "the loop polls it");
    // Without the service the commands are refused, not ignored.
    let store = ResumeStore::load(&d.path().join("resume2.json"));
    let mut bare = Player::new(FakeEngine::default(), NoPower, store, Instant::now());
    assert!(matches!(
        bare.handle(ClientId(1), Command::TuyaList { refresh: false }, now),
        Reply::Err { .. }
    ));
    assert!(bare.tuya_fd().is_none());
}

#[test]
fn qr_poll_constants() {
    assert_eq!(QR_POLL, Duration::from_millis(2800));
    assert_eq!(QR_GIVE_UP, Duration::from_secs(600));
}

#[allow(dead_code)]
fn _unused(_: PathBuf) {}

/// A clock whose sleep ignores the cancel for a while, as a poll in
/// flight does: the race of a cancel followed by a new link.
struct SlowClock;
impl Clock for SlowClock {
    fn now(&self) -> Duration {
        FastClock.now()
    }
    fn sleep(&self, d: Duration, _cancel: &AtomicBool) {
        std::thread::sleep(d.min(Duration::from_millis(300)));
    }
}

#[test]
fn cancel_then_a_new_link_polls_at_once_and_the_old_one_stays_silent() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    let svc = svc.with_clock(Arc::new(SlowClock));
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(fixture("login_pending.json"))],
    );
    svc.link_start("ab12cd").unwrap();
    wait_for(&svc, "qr", |i| matches!(i.state, TuyaState::Linking { .. }));
    assert_eq!(web.count("qrcode/tokens?"), 1);
    // The states after the cancel, watched until the new QR is up.
    let mut seen = Vec::new();
    svc.link_cancel().unwrap();
    svc.link_start("ab12cd").unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while web.count("qrcode/tokens?") < 2 && Instant::now() < end {
        if let Some(i) = svc.info() {
            seen.push(i.state);
        }
        std::thread::sleep(Duration::from_micros(200));
    }
    assert_eq!(web.count("qrcode/tokens?"), 2, "the second link started");
    assert!(
        !seen.contains(&TuyaState::NotLinked),
        "the superseded link wrote a state: {seen:?}"
    );
    assert!(matches!(
        svc.info().unwrap().state,
        TuyaState::Linking { .. }
    ));
}

#[test]
fn a_second_start_supersedes_a_running_link() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(fixture("login_pending.json"))],
    );
    svc.link_start("ab12cd").unwrap();
    wait_for(&svc, "qr", |i| matches!(i.state, TuyaState::Linking { .. }));
    svc.link_start("cd34ef").unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while web.count("qrcode/tokens?") < 2 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(web.count("qrcode/tokens?"), 2);
    assert_eq!(svc.info().unwrap().user_code, "cd34ef");
}

fn account_with_renewal(answer: Ans) -> (Arc<Web>, tempfile::TempDir, Client) {
    let web = web_with_account();
    web.route(Method::Get, "/v1.0/m/token/", vec![answer]);
    let d = dir();
    let path = d.path().join("tuya.json");
    session("https://apigw.tuyaeu.com", 30_000)
        .save(&path)
        .unwrap();
    let c = Client::new(Session::load(&path).unwrap(), web.clone(), path);
    (web, d, c)
}

#[test]
fn only_a_token_invalid_code_on_renewal_revokes() {
    for code in ["1010", "28841001", "1004"] {
        let (_w, d, mut c) = account_with_renewal(Ans::Enc(
            json!({"success":false,"code":code,"msg":"token invalid","t":1}),
        ));
        assert_eq!(c.devices(&NEVER).err(), Some(TuyaError::Revoked), "{code}");
        assert!(
            Session::load(&d.path().join("tuya.json")).is_none(),
            "{code}"
        );
    }
}

#[test]
fn another_renewal_failure_keeps_the_session_and_retries_later() {
    capture_logs();
    let cases = [
        Ans::Enc(json!({"success":false,"code":"2406","msg":"system busy","t":1})),
        Ans::Http(500),
        Ans::Net,
        Ans::Enc(json!({"success":true,"result":{"uid":"x"},"t":1})),
    ];
    for answer in cases {
        let (web, d, mut c) = account_with_renewal(answer);
        let c2 = &mut c;
        // The old token has its last seconds: the list still works.
        assert!(c2.devices(&NEVER).is_ok());
        let path = d.path().join("tuya.json");
        let kept = Session::load(&path).expect("session kept");
        assert_eq!(kept.refresh.expose(), RT);
        assert_eq!(web.count("/v1.0/m/token/"), 1);
        // Inside the backoff nothing asks again.
        assert!(c2.devices(&NEVER).is_ok());
        assert_eq!(web.count("/v1.0/m/token/"), 1, "backoff");
    }
    // After the wait it asks again (and succeeds).
    let (web, _d, c) = account_with_renewal(Ans::Http(500));
    let mut c = c.with_renew_retry(Duration::ZERO);
    c.devices(&NEVER).unwrap();
    web.route(
        Method::Get,
        "/v1.0/m/token/",
        vec![Ans::Enc(fixture("token_ok.json"))],
    );
    c.devices(&NEVER).unwrap();
    assert!(web.count("/v1.0/m/token/") >= 2);
    assert!(logged().contains("token renewal"));
}

#[test]
fn the_link_ends_when_the_client_that_started_it_leaves() {
    let d = dir();
    let (svc, web) = service_with_account(d.path());
    web.route(
        Method::Get,
        "/v1.0/m/life/home-assistant/qrcode/tokens/",
        vec![Ans::Plain(fixture("login_pending.json"))],
    );
    let store = ResumeStore::load(&d.path().join("resume.json"));
    let mut pl = Player::new(FakeEngine::default(), NoPower, store, Instant::now()).with_tuya(svc);
    let now = Instant::now();
    assert!(matches!(
        pl.handle(
            ClientId(1),
            Command::TuyaLinkStart {
                user_code: "ab12cd".into()
            },
            now
        ),
        Reply::Ok { .. }
    ));
    let end = Instant::now() + Duration::from_secs(10);
    while !matches!(
        pl.snapshot().tuya.as_ref().map(|t| &t.state),
        Some(TuyaState::Linking { .. })
    ) {
        pl.drain_tuya_wake();
        pl.tick(Instant::now());
        assert!(Instant::now() < end, "{:?}", pl.snapshot().tuya);
        std::thread::sleep(Duration::from_millis(5));
    }
    // Another client leaving changes nothing; the owner leaving ends it.
    pl.client_gone(ClientId(2));
    pl.client_gone(ClientId(1));
    let end = Instant::now() + Duration::from_secs(10);
    while !matches!(
        pl.snapshot().tuya.as_ref().map(|t| &t.state),
        Some(TuyaState::NotLinked)
    ) {
        pl.drain_tuya_wake();
        pl.tick(Instant::now());
        assert!(Instant::now() < end, "{:?}", pl.snapshot().tuya);
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(200));
    let polls = web.count("qrcode/tokens?");
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(web.count("qrcode/tokens?"), polls, "the poll kept going");
}
