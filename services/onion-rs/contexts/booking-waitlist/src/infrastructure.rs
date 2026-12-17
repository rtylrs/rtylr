use async_trait::async_trait;
use chrono::{NaiveDateTime, Utc};
use sha2::{Digest, Sha256};
use sqlx::mysql::{MySqlPool, MySqlTransaction};
use sqlx::Row;

use crate::application::WaitlistRepository;
use crate::domain::{
    parse_preferred_date, parse_preferred_time, WaitlistEntry, WaitlistError, WaitlistInput,
};

const OUTBOX_EVENT_TYPE: &str = "customer_contact_captured";
const OUTBOX_SUBJECT_TYPE: &str = "booking_waitlist";

#[derive(Clone)]
pub struct SqlxWaitlistRepository {
    pool: MySqlPool,
}

impl SqlxWaitlistRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn optional_id(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn go_json_string(value: &str) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "\"\"".to_string())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

fn contact_payload(input: &WaitlistInput) -> String {
    format!(
        "{{\"name\":{},\"email\":{},\"phone\":{},\"total_spent\":0,\"count_visit\":false}}",
        go_json_string(&input.customer_name),
        go_json_string(&input.customer_email),
        go_json_string(&input.customer_phone),
    )
}

fn contact_dedupe_key(subject_id: i64, payload: &str) -> String {
    let digest = Sha256::digest(payload.as_bytes());
    let mut hex = String::with_capacity(24);
    for byte in digest.iter().take(12) {
        hex.push_str(&format!("{byte:02x}"));
    }
    format!("customer-contact:{OUTBOX_SUBJECT_TYPE}:{subject_id}:{hex}")
}

fn format_rfc3339_nano(now: chrono::DateTime<Utc>) -> String {
    let nanos = now.timestamp_subsec_nanos();
    let base = now.format("%Y-%m-%dT%H:%M:%S").to_string();
    if nanos == 0 {
        return format!("{base}Z");
    }
    let fraction = format!("{nanos:09}");
    format!("{base}.{}Z", fraction.trim_end_matches('0'))
}

async fn publish_contact_outbox(
    tx: &mut MySqlTransaction<'_, sqlx::MySql>,
    business_id: i64,
    subject_id: i64,
    input: &WaitlistInput,
    dedupe_suffix: Option<String>,
) -> Result<(), WaitlistError> {
    let payload = contact_payload(input);
    let mut dedupe_key = contact_dedupe_key(subject_id, &payload);
    if let Some(suffix) = dedupe_suffix {
        dedupe_key.push(':');
        dedupe_key.push_str(&suffix);
    }
    if dedupe_key.len() > 183 {
        return Err(WaitlistError::Other(
            "booking fact dedupe key exceeds archive capacity".to_string(),
        ));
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
    .bind(OUTBOX_SUBJECT_TYPE)
    .bind(subject_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(occurred_at)
    .execute(&mut **tx)
    .await
    .map_err(|error| WaitlistError::Other(error.to_string()))?;
    Ok(())
}

#[async_trait]
impl WaitlistRepository for SqlxWaitlistRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<WaitlistEntry>, WaitlistError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    service_id, customer_name, customer_email, customer_phone, \
                    CAST(preferred_date AS CHAR), CAST(preferred_time AS CHAR), status, created_at \
             FROM booking_waitlist WHERE business_id = ? ORDER BY created_at DESC LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| WaitlistError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(WaitlistEntry {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?,
                service_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?
                    .unwrap_or(0),
                customer_name: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?
                    .unwrap_or_default(),
                customer_email: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?
                    .unwrap_or_default(),
                customer_phone: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?
                    .unwrap_or_default(),
                preferred_date: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?
                    .unwrap_or_default(),
                preferred_time: row
                    .try_get::<Option<String>, _>(8)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?
                    .unwrap_or_default(),
                status: row
                    .try_get::<Option<String>, _>(9)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?
                    .unwrap_or_default(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(10)
                    .map_err(|e| WaitlistError::Other(e.to_string()))?,
            });
        }
        Ok(items)
    }

    async fn service_belongs_to_owner(
        &self,
        business_id: i64,
        service_id: i64,
    ) -> Result<(), WaitlistError> {
        let row = sqlx::query("SELECT id FROM booking_services WHERE id = ? AND business_id = ?")
            .bind(service_id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| WaitlistError::Other(error.to_string()))?;
        if row.is_none() {
            return Err(WaitlistError::ServiceNotFound);
        }
        Ok(())
    }

    async fn create(&self, business_id: i64, input: &WaitlistInput) -> Result<i64, WaitlistError> {
        let preferred_date = parse_preferred_date(&input.preferred_date)?;
        let preferred_time = parse_preferred_time(&input.preferred_time)?;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| WaitlistError::Other(error.to_string()))?;
        let result = sqlx::query(
            "INSERT INTO booking_waitlist \
               (owner_id, business_id, service_id, customer_name, customer_email, \
                customer_phone, preferred_date, preferred_time, status) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(optional_id(input.service_id))
        .bind(optional_text(&input.customer_name))
        .bind(optional_text(&input.customer_email))
        .bind(optional_text(&input.customer_phone))
        .bind(preferred_date)
        .bind(preferred_time.as_deref())
        .bind(optional_text(&input.status))
        .execute(&mut *tx)
        .await
        .map_err(|error| WaitlistError::Other(error.to_string()))?;
        let id = result.last_insert_id() as i64;
        publish_contact_outbox(&mut tx, business_id, id, input, None).await?;
        tx.commit()
            .await
            .map_err(|error| WaitlistError::Other(error.to_string()))?;
        Ok(id)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &WaitlistInput,
    ) -> Result<(), WaitlistError> {
        let preferred_date = parse_preferred_date(&input.preferred_date)?;
        let preferred_time = parse_preferred_time(&input.preferred_time)?;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| WaitlistError::Other(error.to_string()))?;
        let result = sqlx::query(
            "UPDATE booking_waitlist SET service_id = ?, customer_name = ?, customer_email = ?, \
                    customer_phone = ?, preferred_date = ?, preferred_time = ?, status = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(optional_id(input.service_id))
        .bind(optional_text(&input.customer_name))
        .bind(optional_text(&input.customer_email))
        .bind(optional_text(&input.customer_phone))
        .bind(preferred_date)
        .bind(preferred_time.as_deref())
        .bind(optional_text(&input.status))
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| WaitlistError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            let existing =
                sqlx::query("SELECT id FROM booking_waitlist WHERE id = ? AND business_id = ?")
                    .bind(id)
                    .bind(business_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|error| WaitlistError::Other(error.to_string()))?;
            if existing.is_none() {
                return Err(WaitlistError::WaitlistEntryNotFound);
            }
        }
        let suffix = format_rfc3339_nano(Utc::now());
        publish_contact_outbox(&mut tx, business_id, id, input, Some(suffix)).await?;
        tx.commit()
            .await
            .map_err(|error| WaitlistError::Other(error.to_string()))?;
        Ok(())
    }
}
