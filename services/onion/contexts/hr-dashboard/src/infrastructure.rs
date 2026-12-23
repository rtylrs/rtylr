use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::DashboardRepository;
use crate::domain::{DashboardStats, DashboardWidget, DashboardWidgetInput};

const INSERT_CHUNK_ROWS: usize = 500;

#[derive(Clone)]
pub struct SqlxHrDashboardRepository {
    pool: MySqlPool,
}

impl SqlxHrDashboardRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DashboardRepository for SqlxHrDashboardRepository {
    async fn load_stats(&self, business_id: i64) -> Result<DashboardStats, String> {
        let (total_staff, on_shift_today, pending_time_off, payroll_draft) = sqlx::query_as(
            "SELECT \
               (SELECT COUNT(*) FROM hr_staff WHERE business_id = ? AND status = 'active'), \
               (SELECT COUNT(*) FROM hr_shifts \
                 WHERE business_id = ? AND date = CURDATE() \
                   AND status IN ('scheduled','in_progress')), \
               (SELECT COUNT(*) FROM hr_leave_requests \
                 WHERE business_id = ? AND status = 'pending'), \
               (SELECT COUNT(*) FROM hr_payroll_records \
                 WHERE business_id = ? AND status = 'draft')",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(business_id)
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(DashboardStats {
            total_staff,
            on_shift_today,
            pending_time_off,
            payroll_draft,
        })
    }

    async fn get_widgets(&self, business_id: i64) -> Result<Vec<DashboardWidget>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(role_id AS SIGNED), widget_type, position_x, position_y, width, height, \
                    CAST(config AS CHAR), CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hr_dashboard_widgets WHERE business_id = ? \
             ORDER BY position_y ASC, position_x ASC LIMIT 500",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut widgets = Vec::with_capacity(rows.len());
        for row in rows {
            let config = row
                .try_get::<Option<String>, _>(9)
                .map_err(|e| e.to_string())?
                .filter(|value| !value.is_empty())
                .map(|value| value.into_bytes())
                .unwrap_or_else(|| b"{}".to_vec());
            widgets.push(DashboardWidget {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                role_id: row.try_get::<i64, _>(3).map_err(|e| e.to_string())?,
                widget_type: row.try_get::<String, _>(4).map_err(|e| e.to_string())?,
                position_x: row
                    .try_get::<Option<i32>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                position_y: row
                    .try_get::<Option<i32>, _>(6)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                width: row
                    .try_get::<Option<i32>, _>(7)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                height: row
                    .try_get::<Option<i32>, _>(8)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                config,
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(10)
                    .map_err(|e| e.to_string())?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(11)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(widgets)
    }

    async fn upsert_widgets(
        &self,
        business_id: i64,
        widgets: &[DashboardWidgetInput],
    ) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM hr_dashboard_widgets WHERE business_id = ?")
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        let mut configs = Vec::with_capacity(widgets.len());
        for widget in widgets {
            let config = if widget.config.is_empty() {
                "null".to_string()
            } else {
                String::from_utf8(widget.config.clone()).map_err(|error| error.to_string())?
            };
            serde_json::from_str::<serde_json::Value>(&config)
                .map_err(|error| error.to_string())?;
            configs.push((widget, config));
        }
        for chunk in configs.chunks(INSERT_CHUNK_ROWS) {
            let mut insert = QueryBuilder::<MySql>::new(
                "INSERT INTO hr_dashboard_widgets \
                   (owner_id, business_id, role_id, widget_type, position_x, position_y, \
                    width, height, config) ",
            );
            insert.push_values(chunk, |mut row, (widget, config)| {
                row.push_bind(widget.owner_id)
                    .push_bind(business_id)
                    .push_bind(widget.role_id)
                    .push_bind(&widget.widget_type)
                    .push_bind(widget.position_x)
                    .push_bind(widget.position_y)
                    .push_bind(widget.width)
                    .push_bind(widget.height)
                    .push_bind(config);
            });
            insert
                .build()
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
        }
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod stats_tests;
#[cfg(test)]
mod widget_tests;
