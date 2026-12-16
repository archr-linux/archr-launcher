//! The device-sharing protocol's crypto (what Home Assistant's
//! tuya-device-sharing-sdk does): every request gets a fresh id; its secret
//! is HMAC-SHA256 keyed by that id over `hash_key` (md5 of the id and the
//! refresh token); the query and the body travel as AES-128-GCM under the
//! secret's 16 ASCII characters; the headers are signed with HMAC-SHA256
//! keyed by `hash_key`. Nothing here panics on bad input.

use super::TuyaError;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hmac::{Hmac, Mac};
use md5::{Digest, Md5};
use rand::Rng;
use sha2::Sha256;

const NONCE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTWXYZabcdefhijkmnprstwxyz2345678";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hmac_hex(key: &str, msg: &str) -> String {
    // HMAC accepts a key of any length.
    let Ok(mut mac) = <Hmac<Sha256> as Mac>::new_from_slice(key.as_bytes()) else {
        return String::new();
    };
    mac.update(msg.as_bytes());
    hex(&mac.finalize().into_bytes())
}

/// md5 hex of `rid` followed by the refresh token.
pub fn hash_key(rid: &str, refresh_token: &str) -> String {
    let mut h = Md5::new();
    h.update(rid.as_bytes());
    h.update(refresh_token.as_bytes());
    hex(&h.finalize())
}

/// The request's 16-character secret; `sid` is empty in this protocol's
/// use, but the SDK's "ecode" of a sid is kept (a character the sid is too
/// short to hold is left out).
pub fn secret(rid: &str, sid: &str, hash_key: &str) -> String {
    let mut message = hash_key.to_owned();
    if !sid.is_empty() {
        let chars: Vec<char> = sid.chars().collect();
        let ecode: String = chars
            .iter()
            .take(16)
            .filter_map(|c| chars.get(*c as usize % 16))
            .collect();
        message.push('_');
        message.push_str(&ecode);
    }
    hmac_hex(rid, &message).chars().take(16).collect()
}

/// `b64(nonce) + b64(ciphertext + tag)`; empty when `secret` is not 16
/// bytes (never so for a [`secret`]).
pub fn encrypt(json: &str, secret: &str, nonce12: &[u8; 12]) -> String {
    let Ok(cipher) = Aes128Gcm::new_from_slice(secret.as_bytes()) else {
        return String::new();
    };
    let Ok(sealed) = cipher.encrypt(Nonce::from_slice(nonce12), json.as_bytes()) else {
        return String::new();
    };
    format!("{}{}", B64.encode(nonce12), B64.encode(sealed))
}

/// The reverse of [`encrypt`]; any trouble is `Format`.
pub fn decrypt(data: &str, secret: &str) -> Result<String, TuyaError> {
    let raw = B64.decode(data.trim()).map_err(|_| TuyaError::Format)?;
    if raw.len() < 12 + 16 {
        return Err(TuyaError::Format);
    }
    let cipher = Aes128Gcm::new_from_slice(secret.as_bytes()).map_err(|_| TuyaError::Format)?;
    let plain = cipher
        .decrypt(Nonce::from_slice(&raw[..12]), &raw[12..])
        .map_err(|_| TuyaError::Format)?;
    String::from_utf8(plain).map_err(|_| TuyaError::Format)
}

/// The signature of a request: the present, non-empty ones of
/// `X-appKey`, `X-requestId`, `X-sid`, `X-time`, `X-token` as
/// `name=value` joined by `||`, then the encrypted query and body.
pub fn sign(hash_key: &str, headers: &[(&str, &str)], query_enc: &str, body_enc: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for name in ["X-appKey", "X-requestId", "X-sid", "X-time", "X-token"] {
        if let Some((_, v)) = headers.iter().find(|(n, v)| *n == name && !v.is_empty()) {
            parts.push(format!("{name}={v}"));
        }
    }
    let mut text = parts.join("||");
    text.push_str(query_enc);
    text.push_str(body_enc);
    hmac_hex(hash_key, &text)
}

/// Twelve characters of Tuya's nonce alphabet.
pub fn nonce() -> [u8; 12] {
    let mut rng = rand::rng();
    let mut n = [0u8; 12];
    for b in n.iter_mut() {
        *b = NONCE_ALPHABET[rng.random_range(0..NONCE_ALPHABET.len())];
    }
    n
}

/// A version-4 UUID's text, from the system's random numbers.
pub fn request_id() -> String {
    let mut b: [u8; 16] = rand::rng().random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex(&b);
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}
