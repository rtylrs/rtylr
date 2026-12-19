use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use onion_platform::auth::JwtHelper;
use onion_platform::config;
use regex::Regex;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::domain::UserError;

const EMAIL_VERIFICATION_CODE_DIGITS: usize = 10;
const EMAIL_VERIFICATION_CODE_SPACE: u64 = 10_000_000_000;
const EMAIL_VERIFICATION_CODE_ATTEMPTS: usize = 5;
const EMAIL_VERIFICATION_USER_ATTEMPTS: usize = 5;
const EMAIL_VERIFICATION_ATTEMPT_TTL: Duration = Duration::from_secs(10 * 60);

static GENERATED_EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^@\t\n\f\r ]+@[^@\t\n\f\r ]+\.[^@\t\n\f\r ]+$").unwrap());
static STRICT_EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$").unwrap());
static URI_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z][a-zA-Z0-9+.-]*://[^\s]+$").unwrap());
static PASSWORD_UPPER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Z]").unwrap());
static PASSWORD_LOWER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-z]").unwrap());
static PASSWORD_DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]").unwrap());

const DUMMY_PASSWORD_HASH: &str = "$2a$12$9mHPQjAD8j.dUXOXOABTqeClV/Y5CECeAWtmq91Wsgc0NQM.eUksK";

pub fn valid_generated_email(value: &str) -> bool {
    GENERATED_EMAIL.is_match(value)
}

pub fn valid_uri(value: &str) -> bool {
    URI_PATTERN.is_match(value)
}

pub fn validate_registration_email(email: &str) -> Result<(), UserError> {
    if email.is_empty() {
        return Err(UserError::InvalidEmail);
    }
    let normalized = email.trim().to_lowercase();
    if normalized.len() > 254 || !STRICT_EMAIL.is_match(&normalized) {
        return Err(UserError::InvalidEmail);
    }
    Ok(())
}

pub fn validate_password_policy(password: &str) -> Result<(), UserError> {
    if password.len() < 8 || password.len() > 72 {
        return Err(UserError::InvalidPassword);
    }
    if !PASSWORD_UPPER.is_match(password)
        || !PASSWORD_LOWER.is_match(password)
        || !PASSWORD_DIGIT.is_match(password)
    {
        return Err(UserError::InvalidPassword);
    }
    Ok(())
}

pub fn validate_full_name(full_name: &str) -> Result<(), UserError> {
    if full_name.is_empty() {
        return Err(UserError::InvalidFullName);
    }
    if full_name.trim().len() < 2 || full_name.chars().count() > 255 {
        return Err(UserError::InvalidFullName);
    }
    Ok(())
}

pub fn validate_strength(password: &str) -> Result<(), UserError> {
    if password.len() < 8 || password.len() > 72 {
        return Err(UserError::WeakPassword);
    }
    let mut has_upper = false;
    let mut has_lower = false;
    let mut has_digit = false;
    for character in password.chars() {
        if character.is_uppercase() {
            has_upper = true;
        } else if character.is_lowercase() {
            has_lower = true;
        } else if character.is_numeric() {
            has_digit = true;
        }
    }
    if !has_upper || !has_lower || !has_digit {
        return Err(UserError::WeakPassword);
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String, UserError> {
    bcrypt::hash_with_result(password, 12)
        .map(|parts| parts.format_for_version(bcrypt::Version::TwoA))
        .map_err(UserError::database)
}

pub fn check_password_hash(password: &str, hash: &str) -> bool {
    bcrypt::verify(password, hash).unwrap_or(false)
}

pub fn check_dummy_hash(password: &str) -> bool {
    bcrypt::verify(password, DUMMY_PASSWORD_HASH).unwrap_or(false)
}

pub fn sha256_hex(value: &str) -> String {
    hex(Sha256::digest(value.as_bytes()).as_slice())
}

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn random_hex(bytes: usize) -> Result<String, UserError> {
    let mut raw = vec![0u8; bytes];
    getrandom::fill(&mut raw).map_err(UserError::database)?;
    Ok(hex(&raw))
}

pub fn random_base64_url(bytes: usize) -> Result<String, UserError> {
    let mut raw = vec![0u8; bytes];
    getrandom::fill(&mut raw).map_err(UserError::database)?;
    Ok(URL_SAFE_NO_PAD.encode(raw))
}

pub fn base64_url_no_pad(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut block_key = [0u8; BLOCK];
    if key.len() > BLOCK {
        block_key[..32].copy_from_slice(Sha256::digest(key).as_slice());
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut inner_pad = [0x36u8; BLOCK];
    let mut outer_pad = [0x5cu8; BLOCK];
    for index in 0..BLOCK {
        inner_pad[index] ^= block_key[index];
        outer_pad[index] ^= block_key[index];
    }
    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(message);
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner_digest);
    let digest = outer.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_slice());
    out
}

fn email_verification_secret() -> Result<Vec<u8>, UserError> {
    let mut secret = std::env::var("EMAIL_VERIFICATION_SECRET")
        .unwrap_or_default()
        .trim()
        .to_string();
    if secret.is_empty() {
        if let Some(global) = config::global() {
            secret = global.jwt_secret.trim().to_string();
        }
    }
    if secret.is_empty() {
        secret = std::env::var("JWT_SECRET")
            .unwrap_or_default()
            .trim()
            .to_string();
    }
    if secret.is_empty() {
        return Err(UserError::database(
            "no email verification secret configured",
        ));
    }
    Ok(secret.into_bytes())
}

pub fn email_verification_hash(user_id: i64, code: &str) -> Result<String, UserError> {
    let secret = email_verification_secret()?;
    let message = format!("email-verification:v2:{user_id}:{code}");
    Ok(hex(&hmac_sha256(&secret, message.as_bytes())))
}

pub fn format_email_verification_token(user_id: i64, code: &str) -> String {
    format!("{user_id}.{code}")
}

pub fn parse_email_verification_token(token: &str) -> Option<(i64, String)> {
    let trimmed = token.trim();
    let (user_part, code) = trimmed.split_once('.')?;
    if code.len() != EMAIL_VERIFICATION_CODE_DIGITS
        || !code.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let user_id = user_part.parse::<i64>().ok()?;
    if user_id <= 0 {
        return None;
    }
    Some((user_id, code.to_string()))
}

pub fn is_legacy_email_verification_code(token: &str) -> bool {
    let trimmed = token.trim();
    trimmed.len() == 6 && trimmed.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn new_email_verification_code() -> Result<String, UserError> {
    let max = u64::MAX;
    let limit = max - (max % EMAIL_VERIFICATION_CODE_SPACE);
    loop {
        let mut raw = [0u8; 8];
        getrandom::fill(&mut raw).map_err(UserError::database)?;
        let value = u64::from_be_bytes(raw);
        if value < limit {
            return Ok(format!(
                "{:0width$}",
                value % EMAIL_VERIFICATION_CODE_SPACE,
                width = EMAIL_VERIFICATION_CODE_DIGITS
            ));
        }
    }
}

struct AttemptState {
    by_code: HashMap<String, Vec<Instant>>,
    by_user: HashMap<String, Vec<Instant>>,
    last_sweep: Option<Instant>,
}

static ATTEMPTS: LazyLock<Mutex<AttemptState>> = LazyLock::new(|| {
    Mutex::new(AttemptState {
        by_code: HashMap::new(),
        by_user: HashMap::new(),
        last_sweep: None,
    })
});

fn sweep_attempts(state: &mut AttemptState, now: Instant) {
    if state
        .last_sweep
        .is_some_and(|last| now.duration_since(last) < EMAIL_VERIFICATION_ATTEMPT_TTL)
    {
        return;
    }
    state.last_sweep = Some(now);
    let cutoff = now - EMAIL_VERIFICATION_ATTEMPT_TTL;
    state.by_code.retain(|_, times| {
        times.retain(|time| *time > cutoff);
        !times.is_empty()
    });
    state.by_user.retain(|_, times| {
        times.retain(|time| *time > cutoff);
        !times.is_empty()
    });
}

pub fn verification_attempts_check(user_key: &str, code_key: &str) -> bool {
    let now = Instant::now();
    let state = ATTEMPTS.lock().unwrap_or_else(|error| error.into_inner());
    let mut state = state;
    sweep_attempts(&mut state, now);
    let by_code = state.by_code.get(code_key).map(Vec::len).unwrap_or(0);
    let by_user = state.by_user.get(user_key).map(Vec::len).unwrap_or(0);
    by_code < EMAIL_VERIFICATION_CODE_ATTEMPTS && by_user < EMAIL_VERIFICATION_USER_ATTEMPTS
}

pub fn verification_attempts_record_failure(user_key: &str, code_key: &str) {
    let now = Instant::now();
    let mut state = ATTEMPTS.lock().unwrap_or_else(|error| error.into_inner());
    state
        .by_code
        .entry(code_key.to_string())
        .or_default()
        .push(now);
    state
        .by_user
        .entry(user_key.to_string())
        .or_default()
        .push(now);
}

pub fn verification_attempts_reset_user(user_key: &str) {
    let mut state = ATTEMPTS.lock().unwrap_or_else(|error| error.into_inner());
    state.by_user.remove(user_key);
    let prefix = format!("{user_key}|");
    state.by_code.retain(|key, _| !key.starts_with(&prefix));
}

pub fn sign_jwt(helper: &JwtHelper, mut payload: Map<String, Value>) -> Result<String, UserError> {
    payload.insert(
        "iss".to_string(),
        Value::String(helper.issuer().to_string()),
    );
    if let Some(duration) = duration_or_default(helper.duration()) {
        let expires_at = Utc::now().timestamp() + duration.as_secs() as i64;
        payload.insert("exp".to_string(), Value::from(expires_at));
    }
    encode(
        &Header::new(Algorithm::HS256),
        &Value::Object(payload),
        &EncodingKey::from_secret(helper.secret().as_bytes()),
    )
    .map_err(UserError::database)
}

pub fn sign_jwt_with(
    secret: &str,
    issuer: &str,
    duration: Duration,
    mut payload: Map<String, Value>,
) -> Result<String, UserError> {
    payload.insert("iss".to_string(), Value::String(issuer.to_string()));
    if !duration.is_zero() {
        let expires_at = Utc::now().timestamp() + duration.as_secs() as i64;
        payload.insert("exp".to_string(), Value::from(expires_at));
    }
    encode(
        &Header::new(Algorithm::HS256),
        &Value::Object(payload),
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(UserError::database)
}

fn duration_or_default(duration: Duration) -> Option<Duration> {
    if duration.is_zero() {
        None
    } else {
        Some(duration)
    }
}

pub fn encode_query(pairs: &BTreeMap<String, Vec<String>>) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, values) in pairs {
        for value in values {
            serializer.append_pair(key, value);
        }
    }
    serializer.finish()
}

pub fn raw_url_query(raw: &str) -> Option<&str> {
    let before_fragment = raw.split('#').next().unwrap_or(raw);
    before_fragment.split_once('?').map(|(_, query)| query)
}

pub fn raw_url_with_query(raw: &str, pairs: &BTreeMap<String, Vec<String>>) -> String {
    let (before_fragment, fragment) = match raw.split_once('#') {
        Some((base, fragment)) => (base, Some(fragment)),
        None => (raw, None),
    };
    let base = before_fragment
        .split_once('?')
        .map(|(base, _)| base)
        .unwrap_or(before_fragment);
    let encoded = encode_query(pairs);
    let mut out = base.to_string();
    if !encoded.is_empty() {
        out.push('?');
        out.push_str(&encoded);
    }
    if let Some(fragment) = fragment.filter(|fragment| !fragment.is_empty()) {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

pub fn parse_query(raw: Option<&str>) -> BTreeMap<String, Vec<String>> {
    let mut pairs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(raw) = raw {
        for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
            pairs
                .entry(key.into_owned())
                .or_default()
                .push(value.into_owned());
        }
    }
    pairs
}

pub fn set_query_value(pairs: &mut BTreeMap<String, Vec<String>>, key: &str, value: &str) {
    pairs.insert(key.to_string(), vec![value.to_string()]);
}

pub fn query_escape(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

pub fn issued_token_epoch(access_token: &str) -> i64 {
    let Some(payload) = access_token.split('.').nth(1) else {
        return 0;
    };
    let Ok(decoded) = URL_SAFE_NO_PAD.decode(payload) else {
        return 0;
    };
    let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(&decoded) else {
        return 0;
    };
    object
        .get("token_epoch")
        .and_then(Value::as_i64)
        .unwrap_or(0)
}
