//! Booking outbox facts shared by scheduling contexts.

use chrono::Utc;
use sha2::{Digest, Sha256};
use sqlx::mysql::MySqlTransaction;

const OUTBOX_EVENT_TYPE: &str = "customer_contact_captured";

pub struct CustomerContact<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub phone: &'a str,
}

pub fn go_json_string(value: &str) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "\"\"".to_string())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub fn contact_payload(contact: &CustomerContact<'_>) -> String {
    format!(
        "{{\"name\":{},\"email\":{},\"phone\":{},\"total_spent\":0,\"count_visit\":false}}",
        go_json_string(contact.name),
        go_json_string(contact.email),
        go_json_string(contact.phone),
    )
}

/// Adds to a contact payload that the person ticked the marketing box on the form.
pub fn with_opt_in(payload: String, ticked: bool) -> String {
    match payload.strip_suffix('}') {
        Some(fields) if ticked => format!("{fields},\"marketing_opt_in\":true}}"),
        _ => payload,
    }
}

pub fn contact_dedupe_key(subject_type: &str, subject_id: i64, payload: &str) -> String {
    let digest = Sha256::digest(payload.as_bytes());
    let mut hex = String::with_capacity(24);
    for byte in digest.iter().take(12) {
        hex.push_str(&format!("{byte:02x}"));
    }
    format!("customer-contact:{subject_type}:{subject_id}:{hex}")
}

pub fn format_rfc3339_nano(now: chrono::DateTime<Utc>) -> String {
    let nanos = now.timestamp_subsec_nanos();
    let base = now.format("%Y-%m-%dT%H:%M:%S").to_string();
    if nanos == 0 {
        return format!("{base}Z");
    }
    let fraction = format!("{nanos:09}");
    format!("{base}.{}Z", fraction.trim_end_matches('0'))
}

pub async fn publish_customer_contact(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    subject_type: &str,
    subject_id: i64,
    contact: &CustomerContact<'_>,
    marketing_opt_in: bool,
    dedupe_suffix: Option<String>,
) -> Result<(), String> {
    if business_id <= 0 || subject_type.is_empty() || subject_id <= 0 {
        return Err(format!("eventbus: incomplete fact \"{OUTBOX_EVENT_TYPE}\""));
    }
    let payload = with_opt_in(contact_payload(contact), marketing_opt_in);
    let mut dedupe_key = contact_dedupe_key(subject_type, subject_id, &payload);
    if let Some(suffix) = dedupe_suffix {
        dedupe_key.push(':');
        dedupe_key.push_str(&suffix);
    }
    if dedupe_key.len() > 191 {
        return Err("eventbus: dedupe key exceeds 191 bytes".to_string());
    }
    if dedupe_key.len() > 183 {
        return Err("booking fact dedupe key exceeds archive capacity".to_string());
    }
    let occurred_at = Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO booking_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(business_id)
    .bind(OUTBOX_EVENT_TYPE)
    .bind(subject_type)
    .bind(subject_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(occurred_at)
    .execute(&mut **tx)
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}
