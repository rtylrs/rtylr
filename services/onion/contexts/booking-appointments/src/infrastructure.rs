use async_trait::async_trait;
use chrono::{DateTime, NaiveDateTime, Utc};
use onion_platform::booking_outbox::{
    format_rfc3339_nano, publish_customer_contact, CustomerContact,
};
use onion_platform::database::begin_read_committed;
use sqlx::mysql::{MySqlPool, MySqlRow, MySqlTransaction};
use sqlx::Row;

use crate::application::AppointmentRepository;
use crate::domain::{
    normalize_status, valid_status, valid_transition, Appointment, AppointmentError,
    AppointmentInput,
};

const SUBJECT_TYPE: &str = "booking_appointment";

const APPOINTMENT_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), service_id, resource_id, staff_id, customer_name, \
    customer_email, customer_phone, start_time, end_time, status, notes, \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxAppointmentRepository {
    pool: MySqlPool,
}

impl SqlxAppointmentRepository {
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

fn parse_rfc3339(raw: &str) -> Result<NaiveDateTime, AppointmentError> {
    DateTime::parse_from_rfc3339(raw)
        .map(|timestamp| timestamp.with_timezone(&Utc).naive_utc())
        .map_err(|error| AppointmentError::Other(error.to_string()))
}

fn row_to_appointment(row: &MySqlRow) -> Result<Appointment, AppointmentError> {
    Ok(Appointment {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| AppointmentError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| AppointmentError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| AppointmentError::Other(e.to_string()))?,
        service_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or(0),
        resource_id: row
            .try_get::<Option<i64>, _>(4)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or(0),
        staff_id: row
            .try_get::<Option<i64>, _>(5)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or(0),
        customer_name: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        customer_email: row
            .try_get::<Option<String>, _>(7)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        customer_phone: row
            .try_get::<Option<String>, _>(8)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        start_time: Some(
            row.try_get::<NaiveDateTime, _>(9)
                .map_err(|e| AppointmentError::Other(e.to_string()))?,
        ),
        end_time: Some(
            row.try_get::<NaiveDateTime, _>(10)
                .map_err(|e| AppointmentError::Other(e.to_string()))?,
        ),
        status: row
            .try_get::<Option<String>, _>(11)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        notes: row
            .try_get::<Option<String>, _>(12)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(|e| AppointmentError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(14)
            .map_err(|e| AppointmentError::Other(e.to_string()))?,
    })
}

async fn ensure_schedule_lock(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
) -> Result<(), AppointmentError> {
    sqlx::query(
        "INSERT INTO booking_schedule_locks (business_id) VALUES (?) \
         ON DUPLICATE KEY UPDATE business_id = business_id",
    )
    .bind(business_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| AppointmentError::Other(error.to_string()))?;
    Ok(())
}

async fn lock_business_for_booking(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
) -> Result<(), AppointmentError> {
    let row = sqlx::query(
        "SELECT business_id FROM booking_schedule_locks WHERE business_id = ? FOR UPDATE",
    )
    .bind(business_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| AppointmentError::Other(error.to_string()))?;
    if row.is_none() {
        return Err(AppointmentError::Other(
            "sql: no rows in result set".to_string(),
        ));
    }
    Ok(())
}

async fn ensure_appointment_references(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    service_id: i64,
    resource_id: i64,
) -> Result<(), AppointmentError> {
    if service_id > 0 {
        let row = sqlx::query(
            "SELECT id FROM booking_services WHERE id = ? AND business_id = ? AND is_active = TRUE",
        )
        .bind(service_id)
        .bind(business_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| AppointmentError::Other(error.to_string()))?;
        if row.is_none() {
            return Err(AppointmentError::InvalidReference);
        }
    }
    if resource_id > 0 {
        let row = sqlx::query(
            "SELECT id FROM booking_resources WHERE id = ? AND business_id = ? AND is_active = TRUE",
        )
        .bind(resource_id)
        .bind(business_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| AppointmentError::Other(error.to_string()))?;
        if row.is_none() {
            return Err(AppointmentError::InvalidReference);
        }
    }
    Ok(())
}

async fn ensure_no_appointment_overlap(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    start_time: NaiveDateTime,
    end_time: NaiveDateTime,
    exclude_id: i64,
    resource_id: i64,
    staff_id: i64,
) -> Result<(), AppointmentError> {
    if resource_id <= 0 && staff_id <= 0 {
        return Ok(());
    }
    let nullable_resource = if resource_id > 0 {
        Some(resource_id)
    } else {
        None
    };
    let nullable_staff = if staff_id > 0 { Some(staff_id) } else { None };
    let row = sqlx::query(
        "SELECT id FROM booking_appointments \
         WHERE business_id = ? \
           AND status NOT IN ('cancelled', 'no_show') \
           AND start_time < ? \
           AND end_time > ? \
           AND (? = 0 OR id <> ?) \
           AND ((? > 0 AND resource_id = ?) OR (? > 0 AND staff_id = ?)) \
         LIMIT 1 FOR UPDATE",
    )
    .bind(business_id)
    .bind(end_time)
    .bind(start_time)
    .bind(exclude_id)
    .bind(exclude_id)
    .bind(resource_id)
    .bind(nullable_resource)
    .bind(staff_id)
    .bind(nullable_staff)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| AppointmentError::Other(format!("check appointment availability: {error}")))?;
    if row.is_some() {
        return Err(AppointmentError::TimeSlotUnavailable);
    }
    Ok(())
}

async fn publish_outbox(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    id: i64,
    input: &AppointmentInput,
    dedupe_suffix: Option<String>,
) -> Result<(), AppointmentError> {
    publish_customer_contact(
        tx,
        business_id,
        SUBJECT_TYPE,
        id,
        &CustomerContact {
            name: &input.customer_name,
            email: &input.customer_email,
            phone: &input.customer_phone,
        },
        input.marketing_opt_in,
        dedupe_suffix,
    )
    .await
    .map_err(AppointmentError::Other)
}

#[async_trait]
impl AppointmentRepository for SqlxAppointmentRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Appointment>, AppointmentError> {
        let query = format!(
            "SELECT {APPOINTMENT_COLUMNS} FROM booking_appointments \
             WHERE business_id = ? ORDER BY start_time DESC, id DESC LIMIT 500"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| AppointmentError::Other(error.to_string()))?;
        rows.iter().map(row_to_appointment).collect()
    }

    async fn list_today(&self, business_id: i64) -> Result<Vec<Appointment>, AppointmentError> {
        let start_of_day = Utc::now()
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .expect("midnight is a valid time");
        let end_of_day = start_of_day + chrono::Duration::days(1);
        let query = format!(
            "SELECT {APPOINTMENT_COLUMNS} FROM booking_appointments \
             WHERE business_id = ? AND start_time >= ? AND start_time < ? \
             ORDER BY start_time ASC, id ASC LIMIT 500"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(start_of_day)
            .bind(end_of_day)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| AppointmentError::Other(error.to_string()))?;
        rows.iter().map(row_to_appointment).collect()
    }

    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Appointment, AppointmentError> {
        let query = format!(
            "SELECT {APPOINTMENT_COLUMNS} FROM booking_appointments \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| AppointmentError::Other(error.to_string()))?;
        match row {
            Some(row) => row_to_appointment(&row),
            None => Err(AppointmentError::NotFound),
        }
    }

    async fn create(
        &self,
        business_id: i64,
        input: &AppointmentInput,
    ) -> Result<i64, AppointmentError> {
        let start_time = parse_rfc3339(&input.start_time)?;
        let end_time = parse_rfc3339(&input.end_time)?;
        let mut tx = begin_read_committed(&self.pool)
            .await
            .map_err(|error| AppointmentError::Other(error.to_string()))?;
        let mut status = normalize_status(&input.status);
        if status.is_empty() {
            status = "pending".to_string();
        }
        if !valid_status(&status) {
            return Err(AppointmentError::InvalidStatus);
        }
        ensure_schedule_lock(&mut tx, business_id).await?;
        lock_business_for_booking(&mut tx, business_id).await?;
        ensure_appointment_references(&mut tx, business_id, input.service_id, input.resource_id)
            .await?;
        if status != "cancelled" && status != "no_show" {
            ensure_no_appointment_overlap(
                &mut tx,
                business_id,
                start_time,
                end_time,
                0,
                input.resource_id,
                input.staff_id,
            )
            .await?;
        }
        let result = sqlx::query(
            "INSERT INTO booking_appointments \
               (owner_id, business_id, service_id, resource_id, staff_id, customer_name, \
                customer_email, customer_phone, start_time, end_time, status, notes) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(optional_id(input.service_id))
        .bind(optional_id(input.resource_id))
        .bind(optional_id(input.staff_id))
        .bind(optional_text(&input.customer_name))
        .bind(optional_text(&input.customer_email))
        .bind(optional_text(&input.customer_phone))
        .bind(start_time)
        .bind(end_time)
        .bind(Some(status))
        .bind(optional_text(&input.notes))
        .execute(&mut *tx)
        .await
        .map_err(|error| AppointmentError::Other(error.to_string()))?;
        let id = result.last_insert_id() as i64;
        publish_outbox(&mut tx, business_id, id, input, None).await?;
        tx.commit()
            .await
            .map_err(|error| AppointmentError::Other(error.to_string()))?;
        Ok(id)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &AppointmentInput,
    ) -> Result<(), AppointmentError> {
        let start_time = parse_rfc3339(&input.start_time)?;
        let end_time = parse_rfc3339(&input.end_time)?;
        let mut tx = begin_read_committed(&self.pool)
            .await
            .map_err(|error| AppointmentError::Other(error.to_string()))?;
        ensure_schedule_lock(&mut tx, business_id).await?;
        lock_business_for_booking(&mut tx, business_id).await?;
        let current_row = sqlx::query(
            "SELECT status FROM booking_appointments WHERE business_id = ? AND id = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| AppointmentError::Other(error.to_string()))?;
        let Some(current_row) = current_row else {
            return Err(AppointmentError::NotFound);
        };
        let current_status_value = current_row
            .try_get::<Option<String>, _>(0)
            .map_err(|e| AppointmentError::Other(e.to_string()))?
            .unwrap_or_default();
        let mut current_status = normalize_status(&current_status_value);
        if current_status.is_empty() {
            current_status = "pending".to_string();
        }
        let mut status = normalize_status(&input.status);
        if status.is_empty() {
            status = current_status.clone();
        }
        if !valid_status(&status) || !valid_transition(&current_status, &status) {
            return Err(AppointmentError::InvalidStatus);
        }
        ensure_appointment_references(&mut tx, business_id, input.service_id, input.resource_id)
            .await?;
        if status != "cancelled" && status != "no_show" {
            ensure_no_appointment_overlap(
                &mut tx,
                business_id,
                start_time,
                end_time,
                id,
                input.resource_id,
                input.staff_id,
            )
            .await?;
        }
        sqlx::query(
            "UPDATE booking_appointments SET service_id = ?, resource_id = ?, staff_id = ?, \
                    customer_name = ?, customer_email = ?, customer_phone = ?, start_time = ?, \
                    end_time = ?, status = ?, notes = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(optional_id(input.service_id))
        .bind(optional_id(input.resource_id))
        .bind(optional_id(input.staff_id))
        .bind(optional_text(&input.customer_name))
        .bind(optional_text(&input.customer_email))
        .bind(optional_text(&input.customer_phone))
        .bind(start_time)
        .bind(end_time)
        .bind(Some(status))
        .bind(optional_text(&input.notes))
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| AppointmentError::Other(error.to_string()))?;
        let suffix = format_rfc3339_nano(Utc::now());
        publish_outbox(&mut tx, business_id, id, input, Some(suffix)).await?;
        tx.commit()
            .await
            .map_err(|error| AppointmentError::Other(error.to_string()))?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), AppointmentError> {
        let result =
            sqlx::query("DELETE FROM booking_appointments WHERE business_id = ? AND id = ?")
                .bind(business_id)
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(|error| AppointmentError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(AppointmentError::NotFound);
        }
        Ok(())
    }
}

#[cfg(test)]
mod appointment_tests;
