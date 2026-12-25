use async_trait::async_trait;
use chrono::{NaiveDate, Utc};
use serde_json::{Map, Number, Value};
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::Row;

use crate::application::ReportRepository;
use crate::domain::{ReportError, ReportParams, ReportRow};

#[derive(Clone)]
pub struct SqlxReportRepository {
    pool: MySqlPool,
}

impl SqlxReportRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn generation_failed() -> ReportError {
    ReportError::GenerationFailed
}

fn column_string(row: &MySqlRow, index: usize) -> Result<String, ReportError> {
    row.try_get::<Option<String>, _>(index)
        .map_err(|_| generation_failed())
        .map(|value| value.unwrap_or_default())
}

fn column_i64(row: &MySqlRow, index: usize) -> Result<i64, ReportError> {
    row.try_get::<Option<i64>, _>(index)
        .map_err(|_| generation_failed())
        .map(|value| value.unwrap_or(0))
}

fn date_text(value: Option<NaiveDate>) -> String {
    value
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| Utc::now().date_naive().format("%Y-%m-%d").to_string())
}

fn date_cutoff_after(value: Option<NaiveDate>) -> String {
    let base = value.unwrap_or_else(|| Utc::now().date_naive());
    base.succ_opt()
        .unwrap_or(base)
        .format("%Y-%m-%d 00:00:00")
        .to_string()
}

fn insert_string(row: &mut ReportRow, key: &str, value: String) {
    row.insert(key.to_string(), Value::String(value));
}

fn insert_number(row: &mut ReportRow, key: &str, value: i64) {
    row.insert(key.to_string(), Value::Number(Number::from(value)));
}

const FILTERS: &str = " AND (? IS NULL OR e.location_id = ?) \
    AND (? IS NULL OR e.department_id = ?) \
    AND (? IS NULL OR e.id = ?)";

#[async_trait]
impl ReportRepository for SqlxReportRepository {
    async fn generate_headcount_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError> {
        let sql = format!(
            "SELECT COALESCE(d.name, 'Unassigned') AS department, \
                    COALESCE(l.name, 'Unassigned') AS location, \
                    e.employment_type AS employment_type, e.status AS status, \
                    CAST(COUNT(*) AS SIGNED) AS employee_count \
             FROM hr_employees e \
             LEFT JOIN hr_departments d ON d.id = e.department_id AND d.business_id = e.business_id \
             LEFT JOIN hr_locations l ON l.id = e.location_id AND l.business_id = e.business_id \
             WHERE e.business_id = ? AND e.status = 'active' AND e.created_at < ? \
               {FILTERS} \
             GROUP BY d.name, l.name, e.employment_type, e.status \
             ORDER BY department, location LIMIT 5001"
        );
        let statement = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(business_id)
            .bind(date_cutoff_after(params.date_to));
        let rows = statement
            .bind(params.location_id)
            .bind(params.location_id)
            .bind(params.department_id)
            .bind(params.department_id)
            .bind(params.employee_id)
            .bind(params.employee_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| generation_failed())?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let mut map = Map::new();
            insert_string(&mut map, "department", column_string(&row, 0)?);
            insert_string(&mut map, "location", column_string(&row, 1)?);
            insert_string(&mut map, "employment_type", column_string(&row, 2)?);
            insert_string(&mut map, "status", column_string(&row, 3)?);
            insert_number(&mut map, "employee_count", column_i64(&row, 4)?);
            result.push(map);
        }
        Ok(result)
    }

    async fn generate_attendance_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError> {
        let sql = format!(
            "SELECT CAST(e.id AS SIGNED) AS employee_id, \
                    CONCAT(e.first_name, ' ', e.last_name) AS employee_name, \
                    COALESCE(d.name, 'Unassigned') AS department, \
                    CAST(COUNT(a.id) AS SIGNED) AS total_records, \
                    CAST(COALESCE(SUM(CASE WHEN a.status = 'present' THEN 1 ELSE 0 END), 0) AS SIGNED) AS days_present, \
                    CAST(COALESCE(SUM(CASE WHEN a.is_late = TRUE THEN 1 ELSE 0 END), 0) AS SIGNED) AS days_late, \
                    CAST(COALESCE(SUM(a.late_minutes), 0) AS SIGNED) AS total_late_minutes, \
                    CAST(COALESCE(SUM(a.duration_minutes), 0) AS SIGNED) AS total_duration_minutes \
             FROM hr_employees e \
             LEFT JOIN hr_departments d ON d.id = e.department_id AND d.business_id = e.business_id \
             LEFT JOIN hr_attendance_records a ON a.employee_id = e.id \
               AND a.business_id = e.business_id AND a.date BETWEEN ? AND ? \
             WHERE e.business_id = ? AND e.status = 'active' \
               {FILTERS} \
             GROUP BY e.id, e.first_name, e.last_name, d.name \
             ORDER BY employee_name LIMIT 5001"
        );
        let statement = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(date_text(params.date_from))
            .bind(date_text(params.date_to))
            .bind(business_id);
        let rows = statement
            .bind(params.location_id)
            .bind(params.location_id)
            .bind(params.department_id)
            .bind(params.department_id)
            .bind(params.employee_id)
            .bind(params.employee_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| generation_failed())?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let mut map = Map::new();
            insert_number(&mut map, "employee_id", column_i64(&row, 0)?);
            insert_string(&mut map, "employee_name", column_string(&row, 1)?);
            insert_string(&mut map, "department", column_string(&row, 2)?);
            insert_number(&mut map, "total_records", column_i64(&row, 3)?);
            insert_number(&mut map, "days_present", column_i64(&row, 4)?);
            insert_number(&mut map, "days_late", column_i64(&row, 5)?);
            insert_number(&mut map, "total_late_minutes", column_i64(&row, 6)?);
            insert_number(&mut map, "total_duration_minutes", column_i64(&row, 7)?);
            result.push(map);
        }
        Ok(result)
    }

    async fn generate_leave_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError> {
        let sql = format!(
            "SELECT CAST(e.id AS SIGNED) AS employee_id, \
                    CONCAT(e.first_name, ' ', e.last_name) AS employee_name, \
                    COALESCE(d.name, 'Unassigned') AS department, \
                    lt.name AS leave_type, \
                    CAST(COALESCE(lb.entitled_days, 0) AS CHAR) AS entitled_days, \
                    CAST(COALESCE(lb.used_days, 0) AS CHAR) AS used_days, \
                    CAST(COALESCE(lb.pending_days, 0) AS CHAR) AS pending_days, \
                    CAST(COALESCE(lb.entitled_days - lb.used_days - lb.pending_days, 0) AS CHAR) AS remaining_days, \
                    CAST(COALESCE(lr.requests_in_period, 0) AS SIGNED) AS requests_in_period, \
                    CAST(COALESCE(lr.approved_days_in_period, 0) AS CHAR) AS approved_days_in_period \
             FROM hr_employees e \
             LEFT JOIN hr_departments d ON d.id = e.department_id AND d.business_id = e.business_id \
             CROSS JOIN hr_leave_types lt ON lt.business_id = e.business_id AND lt.is_active = TRUE \
             LEFT JOIN hr_leave_balances lb ON lb.employee_id = e.id \
               AND lb.business_id = e.business_id AND lb.leave_type_id = lt.id \
               AND lb.year = YEAR(?) \
             LEFT JOIN ( \
                 SELECT req.employee_id, req.business_id, req.leave_type_id, \
                        COUNT(*) AS requests_in_period, \
                        COALESCE(SUM(CASE WHEN req.status = 'approved' THEN req.total_days ELSE 0 END), 0) AS approved_days_in_period \
                 FROM hr_leave_requests req \
                 WHERE req.business_id = ? AND req.start_date <= ? AND req.end_date >= ? \
                 GROUP BY req.employee_id, req.business_id, req.leave_type_id \
             ) lr ON lr.employee_id = e.id AND lr.business_id = e.business_id AND lr.leave_type_id = lt.id \
             WHERE e.business_id = ? AND e.status = 'active' \
               {FILTERS} \
             GROUP BY e.id, e.first_name, e.last_name, d.name, lt.id, lt.name, \
                      lb.entitled_days, lb.used_days, lb.pending_days, \
                      lr.requests_in_period, lr.approved_days_in_period \
             ORDER BY employee_name, leave_type LIMIT 5001"
        );
        let statement = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(date_text(params.date_to))
            .bind(business_id)
            .bind(date_text(params.date_to))
            .bind(date_text(params.date_from))
            .bind(business_id);
        let rows = statement
            .bind(params.location_id)
            .bind(params.location_id)
            .bind(params.department_id)
            .bind(params.department_id)
            .bind(params.employee_id)
            .bind(params.employee_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| generation_failed())?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let mut map = Map::new();
            insert_number(&mut map, "employee_id", column_i64(&row, 0)?);
            insert_string(&mut map, "employee_name", column_string(&row, 1)?);
            insert_string(&mut map, "department", column_string(&row, 2)?);
            insert_string(&mut map, "leave_type", column_string(&row, 3)?);
            insert_string(&mut map, "entitled_days", column_string(&row, 4)?);
            insert_string(&mut map, "used_days", column_string(&row, 5)?);
            insert_string(&mut map, "pending_days", column_string(&row, 6)?);
            insert_string(&mut map, "remaining_days", column_string(&row, 7)?);
            insert_number(&mut map, "requests_in_period", column_i64(&row, 8)?);
            insert_string(&mut map, "approved_days_in_period", column_string(&row, 9)?);
            result.push(map);
        }
        Ok(result)
    }

    async fn generate_payroll_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError> {
        let sql = format!(
            "SELECT CAST(e.id AS SIGNED) AS employee_id, \
                    CONCAT(e.first_name, ' ', e.last_name) AS employee_name, \
                    COALESCE(d.name, 'Unassigned') AS department, \
                    CAST(COALESCE(SUM(pe.base_pay), 0) AS CHAR) AS total_base_pay, \
                    CAST(COALESCE(SUM(pe.overtime_pay), 0) AS CHAR) AS total_overtime_pay, \
                    CAST(COALESCE(SUM(pe.bonuses), 0) AS CHAR) AS total_bonuses, \
                    CAST(COALESCE(SUM(pe.deductions), 0) AS CHAR) AS total_deductions, \
                    CAST(COALESCE(SUM(pe.base_pay + pe.overtime_pay + pe.bonuses), 0) AS CHAR) AS total_gross_pay, \
                    CAST(COALESCE(SUM(pe.net_pay), 0) AS CHAR) AS total_net_pay, \
                    CAST(COALESCE(SUM(pe.hours_worked), 0) AS CHAR) AS total_hours_worked, \
                    CAST(COALESCE(SUM(pe.overtime_hours), 0) AS CHAR) AS total_overtime_hours \
             FROM hr_employees e \
             LEFT JOIN hr_departments d ON d.id = e.department_id AND d.business_id = e.business_id \
             LEFT JOIN ( \
                 SELECT pe.employee_id, pe.business_id, \
                        pe.base_pay, pe.overtime_pay, pe.bonuses, pe.deductions, \
                        pe.net_pay, pe.hours_worked, pe.overtime_hours \
                 FROM hr_payroll_entries pe \
                 INNER JOIN hr_payroll_runs pr ON pr.id = pe.payroll_run_id AND pr.business_id = pe.business_id \
                 WHERE pe.business_id = ? AND pr.period_start <= ? AND pr.period_end >= ? \
             ) pe ON pe.employee_id = e.id AND pe.business_id = e.business_id \
             WHERE e.business_id = ? AND e.status = 'active' \
               {FILTERS} \
             GROUP BY e.id, e.first_name, e.last_name, d.name \
             ORDER BY employee_name LIMIT 5001"
        );
        let statement = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(business_id)
            .bind(date_text(params.date_to))
            .bind(date_text(params.date_from))
            .bind(business_id);
        let rows = statement
            .bind(params.location_id)
            .bind(params.location_id)
            .bind(params.department_id)
            .bind(params.department_id)
            .bind(params.employee_id)
            .bind(params.employee_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| generation_failed())?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let mut map = Map::new();
            insert_number(&mut map, "employee_id", column_i64(&row, 0)?);
            insert_string(&mut map, "employee_name", column_string(&row, 1)?);
            insert_string(&mut map, "department", column_string(&row, 2)?);
            insert_string(&mut map, "total_base_pay", column_string(&row, 3)?);
            insert_string(&mut map, "total_overtime_pay", column_string(&row, 4)?);
            insert_string(&mut map, "total_bonuses", column_string(&row, 5)?);
            insert_string(&mut map, "total_deductions", column_string(&row, 6)?);
            insert_string(&mut map, "total_gross_pay", column_string(&row, 7)?);
            insert_string(&mut map, "total_net_pay", column_string(&row, 8)?);
            insert_string(&mut map, "total_hours_worked", column_string(&row, 9)?);
            insert_string(&mut map, "total_overtime_hours", column_string(&row, 10)?);
            result.push(map);
        }
        Ok(result)
    }

    async fn generate_overtime_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError> {
        let sql = format!(
            "SELECT CAST(e.id AS SIGNED) AS employee_id, \
                    CONCAT(e.first_name, ' ', e.last_name) AS employee_name, \
                    COALESCE(d.name, 'Unassigned') AS department, \
                    CAST(COUNT(o.id) AS SIGNED) AS total_requests, \
                    CAST(COALESCE(SUM(CASE WHEN o.status = 'approved' THEN 1 ELSE 0 END), 0) AS SIGNED) AS approved_requests, \
                    CAST(COALESCE(SUM(CASE WHEN o.status = 'pending' THEN 1 ELSE 0 END), 0) AS SIGNED) AS pending_requests, \
                    CAST(COALESCE(SUM(CASE WHEN o.status = 'rejected' THEN 1 ELSE 0 END), 0) AS SIGNED) AS rejected_requests, \
                    CAST(COALESCE(SUM(CASE WHEN o.status = 'approved' THEN o.planned_extra_minutes ELSE 0 END), 0) AS SIGNED) AS approved_overtime_minutes, \
                    CAST(COALESCE(AVG(CASE WHEN o.status = 'approved' THEN o.multiplier_applied ELSE NULL END), 0) AS CHAR) AS avg_multiplier \
             FROM hr_employees e \
             LEFT JOIN hr_departments d ON d.id = e.department_id AND d.business_id = e.business_id \
             LEFT JOIN hr_overtime_requests o ON o.employee_id = e.id AND o.business_id = e.business_id \
               AND o.date BETWEEN ? AND ? \
             WHERE e.business_id = ? AND e.status = 'active' \
               {FILTERS} \
             GROUP BY e.id, e.first_name, e.last_name, d.name \
             ORDER BY employee_name LIMIT 5001"
        );
        let statement = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(date_text(params.date_from))
            .bind(date_text(params.date_to))
            .bind(business_id);
        let rows = statement
            .bind(params.location_id)
            .bind(params.location_id)
            .bind(params.department_id)
            .bind(params.department_id)
            .bind(params.employee_id)
            .bind(params.employee_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| generation_failed())?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let mut map = Map::new();
            insert_number(&mut map, "employee_id", column_i64(&row, 0)?);
            insert_string(&mut map, "employee_name", column_string(&row, 1)?);
            insert_string(&mut map, "department", column_string(&row, 2)?);
            insert_number(&mut map, "total_requests", column_i64(&row, 3)?);
            insert_number(&mut map, "approved_requests", column_i64(&row, 4)?);
            insert_number(&mut map, "pending_requests", column_i64(&row, 5)?);
            insert_number(&mut map, "rejected_requests", column_i64(&row, 6)?);
            insert_number(&mut map, "approved_overtime_minutes", column_i64(&row, 7)?);
            insert_string(&mut map, "avg_multiplier", column_string(&row, 8)?);
            result.push(map);
        }
        Ok(result)
    }

    async fn generate_timesheet_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError> {
        let sql = format!(
            "SELECT CAST(e.id AS SIGNED) AS employee_id, \
                    CONCAT(e.first_name, ' ', e.last_name) AS employee_name, \
                    COALESCE(d.name, 'Unassigned') AS department, \
                    CAST(COUNT(DISTINCT ts.id) AS SIGNED) AS total_timesheets, \
                    CAST(COALESCE(SUM(ts.total_minutes), 0) AS SIGNED) AS total_logged_minutes, \
                    CAST(COALESCE(SUM(CASE WHEN ts.status = 'approved' THEN ts.total_minutes ELSE 0 END), 0) AS SIGNED) AS approved_minutes, \
                    CAST(COALESCE(SUM(CASE WHEN ts.status = 'draft' THEN ts.total_minutes ELSE 0 END), 0) AS SIGNED) AS draft_minutes, \
                    CAST(COALESCE(SUM(CASE WHEN ts.status = 'submitted' THEN ts.total_minutes ELSE 0 END), 0) AS SIGNED) AS submitted_minutes \
             FROM hr_employees e \
             LEFT JOIN hr_departments d ON d.id = e.department_id AND d.business_id = e.business_id \
             LEFT JOIN hr_timesheets ts ON ts.employee_id = e.id AND ts.business_id = e.business_id \
               AND ts.period_start >= ? AND ts.period_end <= ? \
             WHERE e.business_id = ? AND e.status = 'active' \
               {FILTERS} \
             GROUP BY e.id, e.first_name, e.last_name, d.name \
             ORDER BY employee_name LIMIT 5001"
        );
        let statement = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(date_text(params.date_from))
            .bind(date_text(params.date_to))
            .bind(business_id);
        let rows = statement
            .bind(params.location_id)
            .bind(params.location_id)
            .bind(params.department_id)
            .bind(params.department_id)
            .bind(params.employee_id)
            .bind(params.employee_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| generation_failed())?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let mut map = Map::new();
            insert_number(&mut map, "employee_id", column_i64(&row, 0)?);
            insert_string(&mut map, "employee_name", column_string(&row, 1)?);
            insert_string(&mut map, "department", column_string(&row, 2)?);
            insert_number(&mut map, "total_timesheets", column_i64(&row, 3)?);
            insert_number(&mut map, "total_logged_minutes", column_i64(&row, 4)?);
            insert_number(&mut map, "approved_minutes", column_i64(&row, 5)?);
            insert_number(&mut map, "draft_minutes", column_i64(&row, 6)?);
            insert_number(&mut map, "submitted_minutes", column_i64(&row, 7)?);
            result.push(map);
        }
        Ok(result)
    }
}
