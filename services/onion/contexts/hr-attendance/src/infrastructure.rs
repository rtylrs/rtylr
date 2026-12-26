use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::Row;

use crate::application::AttendanceRepository;
use crate::domain::{
    AttendanceConfig, AttendanceError, AttendanceRecord, ListAttendanceParams, LocationCoordinates,
};

#[derive(Clone)]
pub struct SqlxAttendanceRepository {
    pool: MySqlPool,
}

impl SqlxAttendanceRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> AttendanceError {
    AttendanceError::Other(error.to_string())
}

const RECORD_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), CAST(location_id AS SIGNED), \
    CAST(date AS CHAR), CAST(clock_in_at AS DATETIME), CAST(clock_out_at AS DATETIME), \
    CAST(duration_minutes AS SIGNED), \
    clock_in_method, CAST(clock_in_lat AS DOUBLE), CAST(clock_in_lng AS DOUBLE), \
    CAST(is_late AS SIGNED), CAST(late_minutes AS SIGNED), status, \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

fn attendance_from_row(row: &MySqlRow) -> Result<AttendanceRecord, AttendanceError> {
    let clock_in_lat = row
        .try_get::<Option<f64>, _>(10)
        .map_err(other)?
        .unwrap_or(0.0);
    let clock_in_lng = row
        .try_get::<Option<f64>, _>(11)
        .map_err(other)?
        .unwrap_or(0.0);
    Ok(AttendanceRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        employee_id: row.try_get::<i64, _>(3).map_err(other)?,
        location_id: row
            .try_get::<Option<i64>, _>(4)
            .map_err(other)?
            .unwrap_or(0),
        date: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        clock_in_at: row.try_get::<Option<NaiveDateTime>, _>(6).map_err(other)?,
        clock_out_at: row.try_get::<Option<NaiveDateTime>, _>(7).map_err(other)?,
        duration_minutes: row
            .try_get::<Option<i64>, _>(8)
            .map_err(other)?
            .unwrap_or(0) as i32,
        clock_in_method: row
            .try_get::<Option<String>, _>(9)
            .map_err(other)?
            .unwrap_or_default(),
        clock_in_lat,
        clock_in_lng,
        is_late: row
            .try_get::<Option<i64>, _>(12)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        late_minutes: row
            .try_get::<Option<i64>, _>(13)
            .map_err(other)?
            .unwrap_or(0) as i32,
        status: row
            .try_get::<Option<String>, _>(14)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(15).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(16).map_err(other)?,
    })
}

fn nullable_coordinate(value: f64) -> Option<f64> {
    if value.abs() > 0.000001 {
        Some(value)
    } else {
        None
    }
}

#[async_trait]
impl AttendanceRepository for SqlxAttendanceRepository {
    async fn create_attendance_record(
        &self,
        business_id: i64,
        record: AttendanceRecord,
    ) -> Result<AttendanceRecord, AttendanceError> {
        let date = NaiveDate::parse_from_str(&record.date, "%Y-%m-%d").map_err(other)?;
        let clock_in_at = record
            .clock_in_at
            .unwrap_or_else(|| chrono::Utc::now().naive_utc());
        let owner_id = if record.owner_id == 0 {
            business_id
        } else {
            record.owner_id
        };
        let lock_name = format!(
            "hr_attendance_clockin:{}:{}",
            business_id, record.employee_id
        );
        let mut connection = self.pool.acquire().await.map_err(other)?;
        let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, 5)")
            .bind(&lock_name)
            .fetch_one(&mut *connection)
            .await
            .map_err(other)?;
        if acquired != Some(1) {
            return Err(AttendanceError::Other(format!(
                "attendance clock-in for employee {} is already being processed",
                record.employee_id
            )));
        }
        // The check, the insert and the read back share one transaction: a
        // failed read back used to leave an open record behind while the person
        // was told the clock in failed, and the next clock out closed it a day
        // or more later (T-1322).
        let work: Result<AttendanceRecord, AttendanceError> = async {
            let mut tx = sqlx::Connection::begin(&mut *connection)
                .await
                .map_err(other)?;
            let active: i64 = sqlx::query_scalar(
                "SELECT CAST(EXISTS(SELECT 1 FROM hr_attendance_records \
                 WHERE business_id = ? AND employee_id = ? AND clock_out_at IS NULL) AS SIGNED)",
            )
            .bind(business_id)
            .bind(record.employee_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(other)?;
            if active == 1 {
                return Err(AttendanceError::AlreadyClockedIn);
            }
            let inserted = sqlx::query(
                "INSERT INTO hr_attendance_records \
                 (owner_id, business_id, employee_id, location_id, date, clock_in_at, \
                  clock_in_method, clock_in_lat, clock_in_lng, is_late, late_minutes, status) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(owner_id)
            .bind(business_id)
            .bind(record.employee_id)
            .bind(record.location_id)
            .bind(date)
            .bind(clock_in_at)
            .bind(&record.clock_in_method)
            .bind(nullable_coordinate(record.clock_in_lat))
            .bind(nullable_coordinate(record.clock_in_lng))
            .bind(record.is_late)
            .bind(record.late_minutes)
            .bind(&record.status)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            let query = format!(
                "SELECT {RECORD_COLUMNS} FROM hr_attendance_records \
                 WHERE id = ? AND business_id = ?"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(inserted.last_insert_id())
                .bind(business_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(other)?;
            let created = attendance_from_row(&row)?;
            tx.commit().await.map_err(other)?;
            Ok(created)
        }
        .await;
        let _ = sqlx::query_scalar::<_, Option<i64>>("SELECT RELEASE_LOCK(?)")
            .bind(&lock_name)
            .fetch_one(&mut *connection)
            .await;
        work
    }

    async fn get_active_clock_in(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<Option<AttendanceRecord>, AttendanceError> {
        let query = format!(
            "SELECT {RECORD_COLUMNS} FROM hr_attendance_records \
             WHERE business_id = ? AND employee_id = ? AND clock_out_at IS NULL \
             ORDER BY clock_in_at DESC, id DESC LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => attendance_from_row(&row).map(Some),
            None => Ok(None),
        }
    }

    async fn get_attendance_config(
        &self,
        business_id: i64,
    ) -> Result<Option<AttendanceConfig>, AttendanceError> {
        let row = sqlx::query(
            "SELECT CAST(app_enabled AS SIGNED), CAST(qr_enabled AS SIGNED), \
                    CAST(gps_enabled AS SIGNED), CAST(pin_enabled AS SIGNED), \
                    CAST(facial_enabled AS SIGNED), CAST(geofence_radius_m AS SIGNED), \
                    CAST(default_location_lat AS DOUBLE), CAST(default_location_lng AS DOUBLE) \
             FROM hr_attendance_config WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(AttendanceConfig {
            app_enabled: row
                .try_get::<Option<i64>, _>(0)
                .map_err(other)?
                .unwrap_or(0)
                != 0,
            qr_enabled: row
                .try_get::<Option<i64>, _>(1)
                .map_err(other)?
                .unwrap_or(0)
                != 0,
            gps_enabled: row
                .try_get::<Option<i64>, _>(2)
                .map_err(other)?
                .unwrap_or(0)
                != 0,
            pin_enabled: row
                .try_get::<Option<i64>, _>(3)
                .map_err(other)?
                .unwrap_or(0)
                != 0,
            facial_enabled: row
                .try_get::<Option<i64>, _>(4)
                .map_err(other)?
                .unwrap_or(0)
                != 0,
            geofence_radius_m: row
                .try_get::<Option<i64>, _>(5)
                .map_err(other)?
                .unwrap_or(0) as i32,
            default_location_lat: row
                .try_get::<Option<f64>, _>(6)
                .map_err(other)?
                .unwrap_or(0.0),
            default_location_lng: row
                .try_get::<Option<f64>, _>(7)
                .map_err(other)?
                .unwrap_or(0.0),
        }))
    }

    async fn get_employee_pin_hash(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<String, AttendanceError> {
        let row = sqlx::query(
            "SELECT clock_in_pin_hash FROM hr_employees WHERE id = ? AND business_id = ?",
        )
        .bind(employee_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(AttendanceError::AttendanceNotFound);
        };
        let hash = row
            .try_get::<Option<String>, _>(0)
            .map_err(other)?
            .unwrap_or_default();
        if hash.is_empty() {
            return Err(AttendanceError::PinNotSet);
        }
        Ok(hash)
    }

    async fn set_employee_pin_hash(
        &self,
        business_id: i64,
        employee_id: i64,
        hash: &str,
    ) -> Result<(), AttendanceError> {
        let result = sqlx::query(
            "UPDATE hr_employees SET clock_in_pin_hash = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(hash)
        .bind(employee_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(AttendanceError::AttendanceNotFound);
        }
        Ok(())
    }

    async fn get_location_coordinates(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Option<LocationCoordinates>, AttendanceError> {
        let row = sqlx::query(
            "SELECT CAST(latitude AS DOUBLE), CAST(longitude AS DOUBLE) \
             FROM hr_locations WHERE id = ? AND business_id = ?",
        )
        .bind(location_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let latitude = row.try_get::<Option<f64>, _>(0).map_err(other)?;
        let longitude = row.try_get::<Option<f64>, _>(1).map_err(other)?;
        let (lat, lng) = (latitude.unwrap_or(0.0), longitude.unwrap_or(0.0));
        let has_coords = latitude.is_some() && longitude.is_some() && (lat != 0.0 || lng != 0.0);
        Ok(Some(LocationCoordinates {
            latitude: lat,
            longitude: lng,
            has_coords,
        }))
    }

    async fn list_attendance(
        &self,
        business_id: i64,
        params: &ListAttendanceParams,
    ) -> Result<(Vec<AttendanceRecord>, i64), AttendanceError> {
        let from = params.date_from.format("%Y-%m-%d").to_string();
        let to = params.date_to.format("%Y-%m-%d").to_string();
        let (count_sql, list_sql) = if params.employee_id == 0 {
            (
                "SELECT COUNT(*) FROM hr_attendance_records WHERE business_id = ? AND date >= ? AND date <= ?",
                format!(
                    "SELECT {RECORD_COLUMNS} FROM hr_attendance_records \
                     WHERE business_id = ? AND date >= ? AND date <= ? \
                     ORDER BY date DESC, clock_in_at DESC LIMIT ? OFFSET ?"
                ),
            )
        } else {
            (
                "SELECT COUNT(*) FROM hr_attendance_records \
                 WHERE business_id = ? AND employee_id = ? AND date >= ? AND date <= ?",
                format!(
                    "SELECT {RECORD_COLUMNS} FROM hr_attendance_records \
                     WHERE business_id = ? AND employee_id = ? AND date >= ? AND date <= ? \
                     ORDER BY (clock_out_at IS NULL) DESC, \
                              CASE WHEN clock_out_at IS NOT NULL THEN date END DESC, \
                              clock_in_at DESC, id DESC LIMIT ? OFFSET ?"
                ),
            )
        };
        let total: i64 = if params.employee_id == 0 {
            sqlx::query_scalar(count_sql)
                .bind(business_id)
                .bind(&from)
                .bind(&to)
                .fetch_one(&self.pool)
                .await
                .map_err(other)?
        } else {
            sqlx::query_scalar(count_sql)
                .bind(business_id)
                .bind(params.employee_id)
                .bind(&from)
                .bind(&to)
                .fetch_one(&self.pool)
                .await
                .map_err(other)?
        };
        let rows = if params.employee_id == 0 {
            sqlx::query(sqlx::AssertSqlSafe(list_sql.as_str()))
                .bind(business_id)
                .bind(&from)
                .bind(&to)
                .bind(params.limit as i64)
                .bind(params.offset as i64)
                .fetch_all(&self.pool)
                .await
                .map_err(other)?
        } else {
            sqlx::query(sqlx::AssertSqlSafe(list_sql.as_str()))
                .bind(business_id)
                .bind(params.employee_id)
                .bind(&from)
                .bind(&to)
                .bind(params.limit as i64)
                .bind(params.offset as i64)
                .fetch_all(&self.pool)
                .await
                .map_err(other)?
        };
        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            records.push(attendance_from_row(&row)?);
        }
        Ok((records, total))
    }

    async fn update_attendance_record(
        &self,
        business_id: i64,
        record: AttendanceRecord,
    ) -> Result<AttendanceRecord, AttendanceError> {
        let closed = record.clock_out_at.is_some();
        let mut tx = self.pool.begin().await.map_err(other)?;
        let result = sqlx::query(
            "UPDATE hr_attendance_records \
             SET clock_out_at = ?, duration_minutes = ?, status = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND employee_id = ? AND clock_out_at IS NULL",
        )
        .bind(record.clock_out_at)
        .bind(if closed {
            Some(record.duration_minutes)
        } else {
            None
        })
        .bind(&record.status)
        .bind(record.id)
        .bind(business_id)
        .bind(record.employee_id)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        if closed && result.rows_affected() == 1 {
            // Clocking out ends the breaks taken during this session, at the
            // clock out time: an open break used to run on for days (T-1238).
            // Breaks that started before this clock in belong to an older
            // session and are left alone. The second of margin covers the clock
            // in time being rounded up to whole seconds while a break started
            // with NOW() is cut down. Keep in step with end_break in hr-shifts,
            // which owns hr_breaks.
            sqlx::query(
                "UPDATE hr_breaks \
                 SET ended_at = GREATEST(started_at, ?), \
                     duration_minutes = GREATEST(0, TIMESTAMPDIFF(MINUTE, started_at, ?)), \
                     updated_at = NOW() \
                 WHERE business_id = ? AND employee_id = ? AND ended_at IS NULL \
                   AND started_at >= (SELECT clock_in_at - INTERVAL 1 SECOND \
                                      FROM hr_attendance_records \
                                      WHERE id = ? AND business_id = ?)",
            )
            .bind(record.clock_out_at)
            .bind(record.clock_out_at)
            .bind(business_id)
            .bind(record.employee_id)
            .bind(record.id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
        }
        tx.commit().await.map_err(other)?;
        if result.rows_affected() == 0 {
            let still_open: i64 = sqlx::query_scalar(
                "SELECT CAST(EXISTS(SELECT 1 FROM hr_attendance_records \
                 WHERE id = ? AND business_id = ? AND employee_id = ? AND clock_out_at IS NULL) AS SIGNED)",
            )
            .bind(record.id)
            .bind(business_id)
            .bind(record.employee_id)
            .fetch_one(&self.pool)
            .await
            .map_err(other)?;
            if still_open == 0 {
                return Err(AttendanceError::NotClockedIn);
            }
        }
        let query = format!(
            "SELECT {RECORD_COLUMNS} FROM hr_attendance_records \
             WHERE id = ? AND business_id = ? AND employee_id = ? LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(record.id)
            .bind(business_id)
            .bind(record.employee_id)
            .fetch_one(&self.pool)
            .await
            .map_err(other)?;
        attendance_from_row(&row)
    }
}
