use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OneOnOneError {
    StaffNotFound,
    Other(String),
}

impl From<String> for OneOnOneError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct OneOnOne {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub manager_id: i64,
    pub staff_id: i64,
    pub scheduled_at: Option<NaiveDateTime>,
    pub notes: String,
    pub action_items: String,
    pub status: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct OneOnOneInput {
    pub manager_id: i64,
    pub staff_id: i64,
    pub scheduled_at: String,
    pub notes: String,
    pub action_items: String,
    pub status: String,
}

pub fn normalize_status(status: &str) -> Result<String, OneOnOneError> {
    let normalized = status.trim().to_lowercase();
    match normalized.as_str() {
        "" => Ok("scheduled".to_string()),
        "scheduled" | "completed" | "cancelled" => Ok(normalized),
        _ => Err(OneOnOneError::Other(format!(
            "invalid one-on-one: unknown status {status:?}"
        ))),
    }
}

pub fn normalize_action_items(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "[]".to_string();
    }
    if serde_json::from_str::<Option<Vec<serde_json::Value>>>(trimmed).is_ok() {
        return trimmed.to_string();
    }
    let mut items = Vec::new();
    for line in trimmed.split('\n') {
        let line = line.trim();
        if !line.is_empty() {
            items.push(line.to_string());
        }
    }
    match onion_platform::json::encode_go_json(&items) {
        Ok(mut encoded) => {
            if encoded.ends_with(b"\n") {
                encoded.pop();
            }
            String::from_utf8(encoded).unwrap_or_else(|_| "[]".to_string())
        }
        Err(_) => "[]".to_string(),
    }
}

pub fn is_valid_scheduled_at(value: &str) -> bool {
    if chrono::DateTime::parse_from_rfc3339(value).is_ok() {
        return true;
    }
    if chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f").is_ok() {
        return true;
    }
    if chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f").is_ok() {
        return true;
    }
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

pub fn parse_scheduled_at(value: &str) -> Option<NaiveDateTime> {
    if let Ok(timestamp) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(timestamp.with_timezone(&chrono::Utc).naive_utc());
    }
    if let Ok(parsed) = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f") {
        return Some(parsed);
    }
    if let Ok(parsed) = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f") {
        return Some(parsed);
    }
    if let Ok(day) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return day.and_hms_opt(0, 0, 0);
    }
    None
}
