use async_trait::async_trait;
use chrono::{DateTime, Utc};
use onion_platform::booking_outbox::go_json_string;
use onion_platform::pos_history::{self, Line};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::{ManagerPinRepository, OwnerCredentialVerifier, PinAttemptStore};
use crate::domain::{
    check_dummy_hash, check_password_hash, pin_retry_at, ManagerError, ManagerPinCandidate,
    SetPinInput,
};

#[derive(Clone)]
pub struct SqlxManagerRepository {
    pool: MySqlPool,
}

impl SqlxManagerRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn new_uuid_v4() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|error| error.to_string())?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut hex = String::with_capacity(32);
    for byte in bytes {
        hex.push_str(&format!("{byte:02x}"));
    }
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
}

fn audit_payload(actor_id: i64, ip_address: &str) -> String {
    let ip = go_json_string(ip_address);
    format!(
        "{{\"action\":\"set_pin\",\"actor_id\":{actor_id},\"app\":\"pos\",\"description\":\"Manager override PIN set\",\"ip_address\":{ip},\"new_values\":null,\"old_values\":null}}"
    )
}

#[async_trait]
impl ManagerPinRepository for SqlxManagerRepository {
    async fn list_manager_pin_hashes(
        &self,
        business_id: i64,
    ) -> Result<Vec<ManagerPinCandidate>, String> {
        let rows = sqlx::query(
            "SELECT CAST(owner_id AS SIGNED), CAST(staff_id AS SIGNED), pin_hash \
             FROM pos_manager_pins \
             WHERE business_id = ? AND pin_hash IS NOT NULL AND pin_hash <> '' \
             ORDER BY id",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut candidates = Vec::with_capacity(rows.len());
        for row in rows {
            candidates.push(ManagerPinCandidate {
                owner_id: row.try_get(0).map_err(|error| error.to_string())?,
                staff_id: row.try_get(1).map_err(|error| error.to_string())?,
                pin_hash: row.try_get(2).map_err(|error| error.to_string())?,
            });
        }
        Ok(candidates)
    }

    async fn belongs(&self, business_id: i64, user_id: i64) -> Result<bool, String> {
        sqlx::query_scalar::<_, i64>(
            "SELECT CAST(EXISTS(SELECT 1 FROM businesses WHERE id = ? AND owner_id = ?)
                 OR EXISTS(SELECT 1 FROM authorization_business_members
                     WHERE business_id = ? AND user_id = ?) AS SIGNED)",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map(|found| found != 0)
        .map_err(|error| error.to_string())
    }

    async fn record(&self, line: &Line) {
        pos_history::write_quietly(&self.pool, line).await
    }

    async fn set_manager_pin(
        &self,
        input: &SetPinInput,
        pin_hash: &str,
    ) -> Result<(), ManagerError> {
        if input.business_id <= 0 || input.staff_id <= 0 || input.owner_id <= 0 {
            return Err(ManagerError::InvalidSetPin);
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| ManagerError::Other(error.to_string()))?;

        let updated = sqlx::query(
            "UPDATE pos_manager_pins SET pin_hash = ? WHERE business_id = ? AND staff_id = ?",
        )
        .bind(pin_hash)
        .bind(input.business_id)
        .bind(input.staff_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| ManagerError::Other(error.to_string()))?;

        if updated.rows_affected() == 0 {
            sqlx::query(
                "INSERT INTO pos_manager_pins (owner_id, business_id, staff_id, pin_hash) \
                 VALUES (?, ?, ?, ?)",
            )
            .bind(input.owner_id)
            .bind(input.business_id)
            .bind(input.staff_id)
            .bind(pin_hash)
            .execute(&mut *tx)
            .await
            .map_err(|error| ManagerError::Other(error.to_string()))?;
        }

        let payload = audit_payload(input.owner_id, &input.actor_ip);
        let dedupe_key = format!("mutation:{}", new_uuid_v4().map_err(ManagerError::Other)?);
        if dedupe_key.len() > 187 {
            return Err(ManagerError::Other(
                "pos fact dedupe key exceeds archive capacity".to_string(),
            ));
        }
        let occurred_at = Utc::now().naive_utc();
        sqlx::query(
            "INSERT INTO pos_outbox \
               (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE id = id",
        )
        .bind(input.business_id)
        .bind("entity_mutated")
        .bind("pos_manager_pin")
        .bind(input.staff_id)
        .bind(payload)
        .bind(dedupe_key)
        .bind(occurred_at)
        .execute(&mut *tx)
        .await
        .map_err(|error| ManagerError::Other(error.to_string()))?;

        tx.commit()
            .await
            .map_err(|error| ManagerError::Other(error.to_string()))?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqlxPinAttemptStore {
    pool: MySqlPool,
}

impl SqlxPinAttemptStore {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PinAttemptStore for SqlxPinAttemptStore {
    async fn pin_retry_at(&self, business_id: i64) -> Result<Option<DateTime<Utc>>, String> {
        let row = sqlx::query(
            "SELECT CAST(failures AS SIGNED), CAST(last_failure_at AS SIGNED) \
             FROM pos_manager_pin_attempts WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        let failures: i64 = row.try_get(0).map_err(|error| error.to_string())?;
        let last_failure_unix: i64 = row.try_get(1).map_err(|error| error.to_string())?;
        let Some(last_failure_at) = DateTime::<Utc>::from_timestamp(last_failure_unix, 0) else {
            return Ok(None);
        };
        Ok(pin_retry_at(failures as i32, last_failure_at))
    }

    async fn record_pin_failure(&self, business_id: i64) -> Result<Option<DateTime<Utc>>, String> {
        let now = Utc::now().timestamp();
        sqlx::query(
            "INSERT INTO pos_manager_pin_attempts (business_id, failures, last_failure_at) \
             VALUES (?, 1, ?) \
             ON DUPLICATE KEY UPDATE failures = failures + 1, last_failure_at = ?",
        )
        .bind(business_id)
        .bind(now)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        self.pin_retry_at(business_id).await
    }

    async fn reset_pin_failures(&self, business_id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM pos_manager_pin_attempts WHERE business_id = ?")
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqlxOwnerCredentialVerifier {
    pool: MySqlPool,
}

impl SqlxOwnerCredentialVerifier {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl OwnerCredentialVerifier for SqlxOwnerCredentialVerifier {
    async fn verify_account_password(&self, user_id: i64, password: &str) -> Result<bool, String> {
        let row = sqlx::query("SELECT password_hash FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            check_dummy_hash(password);
            return Ok(false);
        };
        let hash: String = row.try_get(0).map_err(|error| error.to_string())?;
        if !hash.starts_with("$2") {
            check_dummy_hash(password);
            return Ok(false);
        }
        Ok(check_password_hash(password, &hash))
    }
}
