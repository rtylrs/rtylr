use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitlistError {
    ServiceNotFound,
    WaitlistEntryNotFound,
    PreferredDateInvalid,
    PreferredTimeInvalid,
    Other(String),
}

impl std::fmt::Display for WaitlistError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ServiceNotFound => write!(formatter, "booking service not found"),
            Self::WaitlistEntryNotFound => write!(formatter, "waitlist entry not found"),
            Self::PreferredDateInvalid => {
                write!(formatter, "preferred_date must be in YYYY-MM-DD format")
            }
            Self::PreferredTimeInvalid => {
                write!(
                    formatter,
                    "preferred_time must be in HH:MM or HH:MM:SS format"
                )
            }
            Self::Other(error) => write!(formatter, "{error}"),
        }
    }
}

impl From<String> for WaitlistError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct WaitlistEntry {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub service_id: i64,
    pub customer_name: String,
    pub customer_email: String,
    pub customer_phone: String,
    pub preferred_date: String,
    pub preferred_time: String,
    pub status: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct WaitlistInput {
    pub service_id: i64,
    pub customer_name: String,
    pub customer_email: String,
    pub customer_phone: String,
    pub preferred_date: String,
    pub preferred_time: String,
    pub status: String,
    pub marketing_opt_in: bool,
}

/// Parses an optional YYYY-MM-DD date, matching the legacy strict time.Parse layout.
pub fn parse_preferred_date(raw: &str) -> Result<Option<NaiveDate>, WaitlistError> {
    if raw.is_empty() {
        return Ok(None);
    }
    let bytes = raw.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return Err(WaitlistError::PreferredDateInvalid);
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| WaitlistError::PreferredDateInvalid)
}

/// Parses an optional HH:MM or HH:MM:SS time, normalizing to HH:MM:SS.
pub fn parse_preferred_time(raw: &str) -> Result<Option<String>, WaitlistError> {
    if raw.is_empty() {
        return Ok(None);
    }
    let (hour, minute, second) = match raw.len() {
        5 => {
            if raw.as_bytes()[2] != b':' {
                return Err(WaitlistError::PreferredTimeInvalid);
            }
            (&raw[0..2], &raw[3..5], "00")
        }
        8 => {
            if raw.as_bytes()[2] != b':' || raw.as_bytes()[5] != b':' {
                return Err(WaitlistError::PreferredTimeInvalid);
            }
            (&raw[0..2], &raw[3..5], &raw[6..8])
        }
        _ => return Err(WaitlistError::PreferredTimeInvalid),
    };
    if !hour.bytes().all(|b| b.is_ascii_digit())
        || !minute.bytes().all(|b| b.is_ascii_digit())
        || !second.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(WaitlistError::PreferredTimeInvalid);
    }
    let hour_value: u32 = hour
        .parse()
        .map_err(|_| WaitlistError::PreferredTimeInvalid)?;
    let minute_value: u32 = minute
        .parse()
        .map_err(|_| WaitlistError::PreferredTimeInvalid)?;
    let second_value: u32 = second
        .parse()
        .map_err(|_| WaitlistError::PreferredTimeInvalid)?;
    if hour_value > 23 || minute_value > 59 || second_value > 59 {
        return Err(WaitlistError::PreferredTimeInvalid);
    }
    Ok(Some(format!(
        "{hour_value:02}:{minute_value:02}:{second_value:02}"
    )))
}
