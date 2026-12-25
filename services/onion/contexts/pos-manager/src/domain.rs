use chrono::{DateTime, Duration, NaiveDate, Utc};

pub const MIN_PIN_LENGTH: usize = 6;
pub const MAX_PIN_LENGTH: usize = 12;
pub const MAX_MANAGER_PIN_CANDIDATES: usize = 32;
pub const PIN_VERIFY_MAX_FAILURES: i32 = 5;

const DUMMY_PASSWORD_HASH: &str = "$2a$12$9mHPQjAD8j.dUXOXOABTqeClV/Y5CECeAWtmq91Wsgc0NQM.eUksK";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerError {
    /// The PIN was not looked at.
    InvalidPin,
    /// The PIN was not looked at: earlier wrong ones make everyone wait until then.
    Locked(DateTime<Utc>),
    /// The PIN was compared and is nobody's here.
    WrongPin,
    NoManagerPins,
    InvalidSetPin,
    SetPinNotAuthorized,
    SetPinStoreUnavailable,
    WeakPin(String),
    Other(String),
}

impl std::fmt::Display for ManagerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPin | Self::Locked(_) | Self::WrongPin => {
                formatter.write_str("invalid manager PIN")
            }
            Self::NoManagerPins => formatter.write_str("manager PIN store unavailable"),
            Self::InvalidSetPin => formatter.write_str("invalid manager PIN request"),
            Self::SetPinNotAuthorized => formatter.write_str("manager PIN change not authorized"),
            Self::SetPinStoreUnavailable => {
                formatter.write_str("manager PIN authorization state unavailable")
            }
            Self::WeakPin(message) => formatter.write_str(message),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ManagerError {}

/// What History says of a manager PIN that was asked for.
pub enum Override {
    /// Whose PIN it was.
    Allowed(i64),
    Refused,
    /// Tried during a wait, which ends then.
    Locked(DateTime<Utc>),
}

#[derive(Debug, Clone, Default)]
pub struct VerifyResult {
    pub valid: bool,
    pub staff_id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct ManagerPinCandidate {
    pub owner_id: i64,
    pub staff_id: i64,
    pub pin_hash: String,
}

#[derive(Debug, Clone, Default)]
pub struct SetPinInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub staff_id: i64,
    pub pin: String,
    pub current_password: String,
    pub actor_ip: String,
}

pub fn pin_lockout_duration() -> Duration {
    Duration::minutes(15)
}

/// Wait imposed after `failures` consecutive failed manager-PIN attempts.
pub fn pin_backoff(failures: i32) -> Duration {
    match failures {
        ..=1 => Duration::zero(),
        2 => Duration::seconds(2),
        3 => Duration::seconds(4),
        4 => Duration::seconds(8),
        _ => pin_lockout_duration(),
    }
}

/// Instant the next attempt becomes acceptable, or None when not backing off.
pub fn pin_retry_at(failures: i32, last_failure_at: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let wait = pin_backoff(failures);
    if wait <= Duration::zero() {
        return None;
    }
    let zero_date = NaiveDate::from_ymd_opt(1, 1, 1)?;
    if last_failure_at.date_naive() == zero_date {
        return None;
    }
    Some(last_failure_at + wait)
}

pub fn validate_pin(pin: &str) -> Result<(), ManagerError> {
    let pin = pin.trim();
    if pin.len() < MIN_PIN_LENGTH || pin.len() > MAX_PIN_LENGTH {
        return Err(ManagerError::WeakPin(format!(
            "pin does not meet the policy: PIN must be between {MIN_PIN_LENGTH} and {MAX_PIN_LENGTH} digits"
        )));
    }
    if pin.chars().any(|character| !character.is_ascii_digit()) {
        return Err(ManagerError::WeakPin(
            "pin does not meet the policy: PIN must contain only digits".to_string(),
        ));
    }
    Ok(())
}

pub fn check_pin_hash(pin: &str, hash: &str) -> bool {
    bcrypt::verify(pin, hash).unwrap_or(false)
}

pub fn check_password_hash(password: &str, hash: &str) -> bool {
    bcrypt::verify(password, hash).unwrap_or(false)
}

pub fn check_dummy_hash(password: &str) -> bool {
    bcrypt::verify(password, DUMMY_PASSWORD_HASH).unwrap_or(false)
}

pub fn hash_pin(pin: &str) -> Result<String, ManagerError> {
    bcrypt::hash_with_result(pin, 12)
        .map(|parts| parts.format_for_version(bcrypt::Version::TwoA))
        .map_err(|error| ManagerError::Other(error.to_string()))
}
