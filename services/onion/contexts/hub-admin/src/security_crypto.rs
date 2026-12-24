use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use base64::Engine as _;
use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::hmac;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use onion_platform::config;

const MFA_SECRET_PREFIX: &str = "enc:v1:";

pub fn random_bytes(length: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; length];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes
}

pub fn random_hex(length: usize) -> String {
    hex::encode(random_bytes(length))
}

pub fn secret_hash(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.trim().as_bytes()))
}

pub fn validate_password_strength(password: &str) -> Result<(), String> {
    let bytes = password.as_bytes();
    if bytes.len() < 8 || bytes.len() > 72 {
        return Err("password does not meet the strength policy".into());
    }
    let mut upper = false;
    let mut lower = false;
    let mut digit = false;
    for character in password.chars() {
        if character.is_uppercase() {
            upper = true;
        } else if character.is_lowercase() {
            lower = true;
        } else if character.is_numeric() {
            digit = true;
        }
    }
    if !upper || !lower || !digit {
        return Err("password does not meet the strength policy".into());
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String, String> {
    bcrypt::hash_with_result(password, 12)
        .map(|parts| parts.format_for_version(bcrypt::Version::TwoA))
        .map_err(|error| error.to_string())
}

pub fn check_password_hash(password: &str, hash: &str) -> bool {
    bcrypt::verify(password, hash).unwrap_or(false)
}

pub fn random_recovery_code() -> String {
    let bytes = random_bytes(8);
    let high = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let low = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    format!("{high:08X}-{low:08X}")
}

fn mfa_encryption_key() -> Result<[u8; 32], String> {
    let mut secret = config::env_trimmed("MFA_ENCRYPTION_KEY");
    if secret.is_empty() {
        secret = config::global()
            .map(|cfg| cfg.jwt_secret.trim().to_string())
            .unwrap_or_default();
    }
    if secret.is_empty() {
        return Err("MFA encryption key is not configured".into());
    }
    Ok(Sha256::digest(secret.as_bytes()).into())
}

pub fn seal_mfa_secret(secret: &str) -> Result<String, String> {
    let key = mfa_encryption_key()?;
    let unbound = UnboundKey::new(&AES_256_GCM, &key).map_err(|error| error.to_string())?;
    let key = LessSafeKey::new(unbound);
    let mut nonce_bytes = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut in_out = secret.as_bytes().to_vec();
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
        .map_err(|error| error.to_string())?;
    let mut payload = nonce_bytes.to_vec();
    payload.extend_from_slice(&in_out);
    Ok(format!(
        "{MFA_SECRET_PREFIX}{}",
        base64::engine::general_purpose::STANDARD.encode(payload)
    ))
}

pub fn open_mfa_secret(stored: &str) -> Result<String, String> {
    let encoded = stored
        .strip_prefix(MFA_SECRET_PREFIX)
        .ok_or_else(|| "invalid MFA secret".to_string())?;
    let key = mfa_encryption_key()?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| error.to_string())?;
    if raw.len() < 12 {
        return Err("invalid MFA secret".into());
    }
    let unbound = UnboundKey::new(&AES_256_GCM, &key).map_err(|error| error.to_string())?;
    let key = LessSafeKey::new(unbound);
    let mut nonce_bytes = [0u8; 12];
    nonce_bytes.copy_from_slice(&raw[..12]);
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut ciphertext = raw[12..].to_vec();
    let plaintext = key
        .open_in_place(nonce, Aad::empty(), &mut ciphertext)
        .map_err(|error| error.to_string())?;
    String::from_utf8(plaintext.to_vec()).map_err(|error| error.to_string())
}

pub fn base32_encode_no_padding(data: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for &byte in data {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buffer >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buffer << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn base32_decode_no_padding(value: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    let mut data_chars = 0usize;
    for character in value.chars() {
        let digit = match character {
            'A'..='Z' => character as u32 - 'A' as u32,
            '2'..='7' => character as u32 - '2' as u32 + 26,
            '=' => break,
            _ => return None,
        };
        data_chars += 1;
        buffer = (buffer << 5) | digit;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    // The legacy base32 decoder with no padding accepts valid leftover bits.
    let remainder = data_chars % 8;
    if matches!(remainder, 1 | 3 | 6) {
        return None;
    }
    if bits > 0 && (buffer & ((1 << bits) - 1)) != 0 {
        return None;
    }
    Some(out)
}

pub fn match_totp(secret: &str, code: &str, timestamp: u64) -> Option<i64> {
    let code = code.trim();
    if code.len() != 6 || code.parse::<i32>().is_err() {
        return None;
    }
    let decoded = base32_decode_no_padding(&secret.trim().to_ascii_uppercase())?;
    let current = (timestamp / 30) as i64;
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &decoded);
    for offset in [-1i64, 0, 1] {
        let counter = current + offset;
        let message = (counter as u64).to_be_bytes();
        let tag = hmac::sign(&key, &message);
        let digest = tag.as_ref();
        let index = (digest[digest.len() - 1] & 0x0f) as usize;
        let value = ((u32::from(digest[index]) & 0x7f) << 24)
            | (u32::from(digest[index + 1]) << 16)
            | (u32::from(digest[index + 2]) << 8)
            | u32::from(digest[index + 3]);
        let candidate = format!("{:06}", value % 1_000_000);
        if bool::from(candidate.as_bytes().ct_eq(code.as_bytes())) {
            return Some(counter);
        }
    }
    None
}

static MFA_ATTEMPTS: LazyLock<Mutex<HashMap<i64, Vec<DateTime<Utc>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

const MFA_ATTEMPT_LIMIT: usize = 5;
const MFA_ATTEMPT_WINDOW_SECONDS: i64 = 60;
const MAX_TRACKED_MFA_USERS: usize = 10_000;

pub fn mfa_attempt_check(user_id: i64, now: DateTime<Utc>) -> Result<(), &'static str> {
    let mut failures = MFA_ATTEMPTS.lock().unwrap_or_else(|e| e.into_inner());
    let cutoff = now - Duration::seconds(MFA_ATTEMPT_WINDOW_SECONDS);
    let (empty, count) = {
        let entries = failures.entry(user_id).or_default();
        entries.retain(|at| *at > cutoff);
        (entries.is_empty(), entries.len())
    };
    if empty {
        failures.remove(&user_id);
        return Ok(());
    }
    if count >= MFA_ATTEMPT_LIMIT {
        return Err("too many MFA code attempts");
    }
    Ok(())
}

pub fn mfa_attempt_record_failure(user_id: i64, now: DateTime<Utc>) {
    let mut failures = MFA_ATTEMPTS.lock().unwrap_or_else(|e| e.into_inner());
    let cutoff = now - Duration::seconds(MFA_ATTEMPT_WINDOW_SECONDS);
    let entries = failures.entry(user_id).or_default();
    entries.retain(|at| *at > cutoff);
    entries.push(now);
    if entries.len() > MFA_ATTEMPT_LIMIT {
        let excess = entries.len() - MFA_ATTEMPT_LIMIT;
        entries.drain(..excess);
    }
    if failures.len() > MAX_TRACKED_MFA_USERS {
        failures.retain(|_, times| {
            times.retain(|at| *at > cutoff);
            !times.is_empty()
        });
    }
}

pub fn mfa_attempt_reset(user_id: i64) {
    let mut failures = MFA_ATTEMPTS.lock().unwrap_or_else(|e| e.into_inner());
    failures.remove(&user_id);
}

pub fn otpauth_uri(user_id: i64, secret: &str) -> String {
    let label = format!("rtylr:user-{user_id}");
    let escape = |value: &str| -> String {
        let mut out = String::new();
        for byte in value.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(byte as char)
                }
                _ => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    };
    format!(
        "otpauth://totp/{}?secret={}&issuer=rtylr",
        escape(&label),
        escape(secret)
    )
}
