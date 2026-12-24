use async_trait::async_trait;
use chrono::{NaiveDateTime, Utc};
use onion_platform::booking_outbox::{
    format_rfc3339_nano, publish_customer_contact, CustomerContact,
};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::WaitlistRepository;
use crate::domain::{
    parse_preferred_date, parse_preferred_time, WaitlistEntry, WaitlistError, WaitlistInput,
};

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

#[async_trait]
impl WaitlistRepository for SqlxWaitlistRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<WaitlistEntry>, WaitlistError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    service_id, customer_name, customer_email, customer_phone, \
                    CAST(preferred_date AS CHAR), CAST(preferred_time AS CHAR), status, CAST(created_at AS DATETIME) AS created_at \
             FROM booking_waitlist WHERE business_id = ? \
             ORDER BY booking_waitlist.created_at DESC, id DESC LIMIT 100",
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
        publish_customer_contact(
            &mut tx,
            business_id,
            "booking_waitlist",
            id,
            &CustomerContact {
                name: &input.customer_name,
                email: &input.customer_email,
                phone: &input.customer_phone,
            },
            input.marketing_opt_in,
            None,
        )
        .await
        .map_err(WaitlistError::Other)?;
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
        publish_customer_contact(
            &mut tx,
            business_id,
            "booking_waitlist",
            id,
            &CustomerContact {
                name: &input.customer_name,
                email: &input.customer_email,
                phone: &input.customer_phone,
            },
            input.marketing_opt_in,
            Some(suffix),
        )
        .await
        .map_err(WaitlistError::Other)?;
        tx.commit()
            .await
            .map_err(|error| WaitlistError::Other(error.to_string()))?;
        Ok(())
    }
}
