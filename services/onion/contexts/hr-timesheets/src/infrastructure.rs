use async_trait::async_trait;
use chrono::{Datelike, NaiveDate, Weekday};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::TimesheetRepository;
use crate::domain::TimesheetEntry;

#[derive(Clone)]
pub struct SqlxTimesheetRepository {
    pool: MySqlPool,
}

impl SqlxTimesheetRepository {
    pub async fn project_cost(
        &self,
        business: i64,
        project: i64,
    ) -> sqlx::Result<crate::domain::ProjectCost> {
        // My day stores the signed-in user ID in employee_id for self-logged lines.
        // Never fall back to an unrelated employee with the same numeric ID.
        let (cents,costed_minutes,uncosted_minutes,uncosted_employees)=sqlx::query_as(
            "SELECT CAST(COALESCE(SUM(ROUND(emp.hourly_rate*e.duration_minutes/60*100)),0) AS SIGNED),
             CAST(COALESCE(SUM(IF(emp.hourly_rate IS NOT NULL,e.duration_minutes,0)),0) AS SIGNED),
             CAST(COALESCE(SUM(IF(emp.hourly_rate IS NULL,e.duration_minutes,0)),0) AS SIGNED),
             COUNT(DISTINCT IF(emp.hourly_rate IS NULL,emp.id,NULL))
             FROM hr_time_entries e JOIN hr_employees emp ON emp.business_id=e.business_id
             AND CASE WHEN e.source='flow' AND e.work_day_id IS NOT NULL AND e.logged_by=e.employee_id
                      THEN emp.user_id=e.employee_id ELSE emp.id=e.employee_id END
             WHERE e.business_id=? AND e.project_id=? AND e.is_billable=TRUE")
            .bind(business).bind(project).fetch_one(&self.pool).await?;
        Ok(crate::domain::ProjectCost {
            cents,
            costed_minutes,
            uncosted_minutes,
            uncosted_employees,
        })
    }
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn weekday_is_monday(day: NaiveDate) -> bool {
    day.weekday() == Weekday::Mon
}

fn parse_f64(value: Option<String>) -> f64 {
    value.and_then(|raw| raw.parse::<f64>().ok()).unwrap_or(0.0)
}

#[async_trait]
impl TimesheetRepository for SqlxTimesheetRepository {
    async fn get_timesheets(
        &self,
        business_id: i64,
        week_start: &str,
    ) -> Result<Vec<TimesheetEntry>, String> {
        let base_select =
            "SELECT s.staff_id, CONCAT(st.first_name, ' ', st.last_name) AS staff_name, \
            CAST(DATE(s.date - INTERVAL WEEKDAY(s.date) DAY) AS CHAR) AS week_start, \
            CAST(COALESCE(SUM(s.hours_worked), 0) AS CHAR), \
            CAST(COALESCE(SUM(s.hours_worked) - SUM(s.overtime_hours), 0) AS CHAR), \
            CAST(COALESCE(SUM(s.overtime_hours), 0) AS CHAR) \
            FROM hr_shifts s \
            JOIN hr_staff st ON st.id = s.staff_id AND st.business_id = s.business_id \
            WHERE s.business_id = ? AND s.status = 'completed'";
        let rows = if week_start.is_empty() {
            let query = format!(
                "{base_select} GROUP BY s.staff_id, staff_name, week_start \
                 ORDER BY week_start DESC, staff_name ASC"
            );
            sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(business_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|error| error.to_string())?
        } else {
            let parsed = NaiveDate::parse_from_str(week_start, "%Y-%m-%d")
                .map_err(|error| error.to_string())?;
            if !weekday_is_monday(parsed) {
                return Ok(Vec::new());
            }
            let next_week = parsed + chrono::Duration::days(7);
            let query = format!(
                "{base_select} AND s.date >= ? AND s.date < ? \
                 GROUP BY s.staff_id, staff_name, week_start \
                 ORDER BY week_start DESC, staff_name ASC"
            );
            sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(business_id)
                .bind(parsed)
                .bind(next_week)
                .fetch_all(&self.pool)
                .await
                .map_err(|error| error.to_string())?
        };
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            entries.push(TimesheetEntry {
                staff_id: row
                    .try_get::<Option<i64>, _>(0)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                staff_name: row.try_get::<String, _>(1).map_err(|e| e.to_string())?,
                week_start: row.try_get::<String, _>(2).map_err(|e| e.to_string())?,
                total_hours: parse_f64(
                    row.try_get::<Option<String>, _>(3)
                        .map_err(|e| e.to_string())?,
                ),
                regular_hours: parse_f64(
                    row.try_get::<Option<String>, _>(4)
                        .map_err(|e| e.to_string())?,
                ),
                overtime_hours: parse_f64(
                    row.try_get::<Option<String>, _>(5)
                        .map_err(|e| e.to_string())?,
                ),
            });
        }
        Ok(entries)
    }
}
