use async_trait::async_trait;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::WorkScheduleRepository;
use crate::domain::{defaulted_schedule_data, WorkScheduleRecord};

#[derive(Clone)]
pub struct SqlxWorkScheduleRepository {
    pool: MySqlPool,
}

impl SqlxWorkScheduleRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: sqlx::Error) -> String {
    error.to_string()
}

fn record_from_row(row: &sqlx::mysql::MySqlRow) -> Result<WorkScheduleRecord, String> {
    Ok(WorkScheduleRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        name: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        schedule_data: row
            .try_get::<Option<String>, _>(4)
            .map_err(other)?
            .unwrap_or_default(),
        is_default: row
            .try_get::<Option<i64>, _>(5)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        created_at: row.try_get(6).map_err(other)?,
        updated_at: row.try_get(7).map_err(other)?,
    })
}

#[async_trait]
impl WorkScheduleRepository for SqlxWorkScheduleRepository {
    async fn list(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<WorkScheduleRecord>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, CAST(schedule_data AS CHAR), CAST(is_default AS SIGNED), \
                    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM hr_work_schedules WHERE business_id = ? \
             ORDER BY name ASC LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(record_from_row(&row)?);
        }
        Ok(items)
    }

    async fn count(&self, business_id: i64) -> Result<i64, String> {
        let row = sqlx::query("SELECT COUNT(*) FROM hr_work_schedules WHERE business_id = ?")
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(other)?;
        row.try_get(0).map_err(other)
    }

    async fn create(
        &self,
        business_id: i64,
        record: &WorkScheduleRecord,
    ) -> Result<WorkScheduleRecord, String> {
        let schedule_data = defaulted_schedule_data(&record.schedule_data);
        let result = sqlx::query(
            "INSERT INTO hr_work_schedules \
               (owner_id, business_id, name, schedule_data, is_default) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&record.name)
        .bind(&schedule_data)
        .bind(record.is_default)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let mut created = record.clone();
        created.id = result.last_insert_id() as i64;
        created.owner_id = business_id;
        created.business_id = business_id;
        created.schedule_data = schedule_data;
        created.created_at = None;
        created.updated_at = None;
        Ok(created)
    }

    async fn update(
        &self,
        business_id: i64,
        record: &WorkScheduleRecord,
    ) -> Result<WorkScheduleRecord, String> {
        let schedule_data = defaulted_schedule_data(&record.schedule_data);
        let result = sqlx::query(
            "UPDATE hr_work_schedules \
             SET name = ?, schedule_data = ?, is_default = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&record.name)
        .bind(&schedule_data)
        .bind(record.is_default)
        .bind(record.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            let exists = sqlx::query(
                "SELECT CAST(id AS SIGNED) FROM hr_work_schedules \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(business_id)
            .bind(record.id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
            if exists.is_none() {
                return Err("work schedule not found".to_string());
            }
        }
        let mut updated = record.clone();
        updated.owner_id = business_id;
        updated.business_id = business_id;
        updated.schedule_data = schedule_data;
        updated.created_at = None;
        updated.updated_at = None;
        Ok(updated)
    }
}
