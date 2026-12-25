use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::mysql::MySqlPool;
use sqlx::{QueryBuilder, Row};

use crate::application::OvertimeRepository;
use crate::domain::{
    parse_date_strict, ApprovalChainInfo, ApprovalLevelInfo, ListOvertimeRequestsParams,
    OvertimeConfigRecord, OvertimeDetectionCandidate, OvertimeError, OvertimeRequestRecord,
};

const OVERTIME_REQUEST_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), CAST(date AS CHAR), \
    CAST(planned_extra_minutes AS SIGNED), reason, status, \
    CAST(current_approval_level AS SIGNED), rejection_reason, CAST(approved_by AS SIGNED), \
    CAST(multiplier_applied AS CHAR), CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxOvertimeRepository {
    pool: MySqlPool,
}

impl SqlxOvertimeRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn optional(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn parse_date(value: &str) -> Result<NaiveDate, OvertimeError> {
    parse_date_strict(value).ok_or_else(|| OvertimeError::Other("invalid date".to_string()))
}

fn parse_float(value: Option<String>) -> f64 {
    let Some(value) = value else {
        return 0.0;
    };
    if value.is_empty() {
        return 0.0;
    }
    value.parse::<f64>().unwrap_or(0.0)
}

fn null_string_from_float(value: f64) -> Option<String> {
    if value == 0.0 {
        None
    } else {
        Some(format!("{value:.2}"))
    }
}

fn overtime_request_from_row(
    row: &sqlx::mysql::MySqlRow,
) -> Result<OvertimeRequestRecord, OvertimeError> {
    Ok(OvertimeRequestRecord {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        employee_id: row
            .try_get::<i64, _>(3)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        date: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| OvertimeError::Other(e.to_string()))?
            .unwrap_or_default(),
        planned_extra_minutes: row
            .try_get::<i64, _>(5)
            .map_err(|e| OvertimeError::Other(e.to_string()))?
            as i32,
        reason: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| OvertimeError::Other(e.to_string()))?
            .unwrap_or_default(),
        status: row
            .try_get::<String, _>(7)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        current_approval_level: row
            .try_get::<i64, _>(8)
            .map_err(|e| OvertimeError::Other(e.to_string()))?
            as i32,
        rejection_reason: row
            .try_get::<Option<String>, _>(9)
            .map_err(|e| OvertimeError::Other(e.to_string()))?
            .unwrap_or_default(),
        approved_by: row
            .try_get::<Option<i64>, _>(10)
            .map_err(|e| OvertimeError::Other(e.to_string()))?
            .unwrap_or(0),
        multiplier_applied: parse_float(
            row.try_get::<Option<String>, _>(11)
                .map_err(|e| OvertimeError::Other(e.to_string()))?,
        ),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
    })
}

fn overtime_config_from_row(
    row: &sqlx::mysql::MySqlRow,
) -> Result<OvertimeConfigRecord, OvertimeError> {
    Ok(OvertimeConfigRecord {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        daily_threshold_minutes: row
            .try_get::<i64, _>(3)
            .map_err(|e| OvertimeError::Other(e.to_string()))?
            as i32,
        default_multiplier: parse_float(
            row.try_get::<Option<String>, _>(4)
                .map_err(|e| OvertimeError::Other(e.to_string()))?,
        ),
        auto_detect_enabled: row
            .try_get::<Option<i64>, _>(5)
            .map_err(|e| OvertimeError::Other(e.to_string()))?
            .map(|value| value != 0)
            .unwrap_or(false),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(6)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(|e| OvertimeError::Other(e.to_string()))?,
    })
}

fn write_result(result: sqlx::mysql::MySqlQueryResult) -> Result<(), OvertimeError> {
    if result.rows_affected() == 0 {
        return Err(OvertimeError::RequestNotPending);
    }
    Ok(())
}

#[async_trait]
impl OvertimeRepository for SqlxOvertimeRepository {
    async fn list_overtime_requests(
        &self,
        business_id: i64,
        params: &ListOvertimeRequestsParams,
    ) -> Result<(Vec<OvertimeRequestRecord>, i64), OvertimeError> {
        let employee_id = params.employee_id;
        let status = params.status.as_deref();

        let query = format!(
            "SELECT {OVERTIME_REQUEST_COLUMNS} FROM hr_overtime_requests \
             WHERE business_id = ? \
               AND (? IS NULL OR employee_id = ?) \
               AND (? IS NULL OR status = ?) \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_id)
            .bind(employee_id)
            .bind(status)
            .bind(status)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let mut requests = Vec::with_capacity(rows.len());
        for row in &rows {
            requests.push(overtime_request_from_row(row)?);
        }
        let (limit, offset) = (i64::from(params.limit), i64::from(params.offset));
        let listed = requests.len() as i64;
        if listed < limit && (listed > 0 || offset == 0) {
            return Ok((requests, offset + listed));
        }
        let count_row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_overtime_requests \
             WHERE business_id = ? \
               AND (? IS NULL OR employee_id = ?) \
               AND (? IS NULL OR status = ?)",
        )
        .bind(business_id)
        .bind(employee_id)
        .bind(employee_id)
        .bind(status)
        .bind(status)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let total = count_row
            .try_get::<i64, _>(0)
            .map_err(|e| OvertimeError::Other(e.to_string()))?;
        Ok((requests, total))
    }

    async fn get_overtime_request(
        &self,
        business_id: i64,
        request_id: i64,
    ) -> Result<OvertimeRequestRecord, OvertimeError> {
        let query = format!(
            "SELECT {OVERTIME_REQUEST_COLUMNS} FROM hr_overtime_requests \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(request_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(OvertimeError::RequestNotFound);
        };
        overtime_request_from_row(&row)
    }

    async fn create_overtime_request(
        &self,
        business_id: i64,
        req: &OvertimeRequestRecord,
    ) -> Result<OvertimeRequestRecord, OvertimeError> {
        let req_date = parse_date(&req.date)?;
        let result = sqlx::query(
            "INSERT INTO hr_overtime_requests \
               (owner_id, business_id, employee_id, date, planned_extra_minutes, reason, status, \
                current_approval_level) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(req.employee_id)
        .bind(req_date)
        .bind(req.planned_extra_minutes)
        .bind(optional(&req.reason))
        .bind(&req.status)
        .bind(req.current_approval_level)
        .execute(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let id = result.last_insert_id() as i64;
        self.get_overtime_request(business_id, id).await
    }

    async fn approve_overtime_request(
        &self,
        business_id: i64,
        request_id: i64,
        approver_id: i64,
        multiplier: f64,
    ) -> Result<(), OvertimeError> {
        let result = sqlx::query(
            "UPDATE hr_overtime_requests \
             SET status = 'approved', approved_by = ?, multiplier_applied = ?, \
                 rejection_reason = NULL, updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending'",
        )
        .bind(if approver_id == 0 {
            None
        } else {
            Some(approver_id)
        })
        .bind(null_string_from_float(multiplier))
        .bind(request_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        write_result(result)
    }

    async fn advance_overtime_approval_level(
        &self,
        business_id: i64,
        request_id: i64,
        current_level: i32,
    ) -> Result<(), OvertimeError> {
        let result = sqlx::query(
            "UPDATE hr_overtime_requests \
             SET current_approval_level = current_approval_level + 1, updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending' \
               AND current_approval_level = ?",
        )
        .bind(request_id)
        .bind(business_id)
        .bind(current_level)
        .execute(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        write_result(result)
    }

    async fn reject_overtime_request(
        &self,
        business_id: i64,
        request_id: i64,
        rejection_reason: &str,
    ) -> Result<(), OvertimeError> {
        let result = sqlx::query(
            "UPDATE hr_overtime_requests \
             SET status = 'rejected', rejection_reason = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending'",
        )
        .bind(optional(rejection_reason))
        .bind(request_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        write_result(result)
    }

    async fn create_flagged_overtime_requests(
        &self,
        business_id: i64,
        date: &str,
        candidates: &[OvertimeDetectionCandidate],
    ) -> Result<(), OvertimeError> {
        if candidates.is_empty() {
            return Ok(());
        }
        let req_date = parse_date(date)?;
        let mut query = QueryBuilder::new(
            "INSERT INTO hr_overtime_requests \
               (owner_id, business_id, employee_id, date, planned_extra_minutes, reason, status, \
                current_approval_level) SELECT ",
        );
        query
            .push_bind(business_id)
            .push(", ")
            .push_bind(business_id)
            .push(", candidate.employee_id, ")
            .push_bind(req_date)
            .push(", candidate.extra_minutes, 'auto-detected overtime', 'flagged', 0 FROM (");
        for (index, candidate) in candidates.iter().enumerate() {
            if index > 0 {
                query.push(" UNION ALL ");
            }
            query
                .push("SELECT CAST(")
                .push_bind(candidate.employee_id)
                .push(" AS SIGNED) AS employee_id, CAST(")
                .push_bind(candidate.extra_minutes)
                .push(" AS SIGNED) AS extra_minutes");
        }
        query
            .push(
                ") AS candidate WHERE NOT EXISTS ( \
                   SELECT 1 FROM hr_overtime_requests AS existing \
                   WHERE existing.business_id = ",
            )
            .push_bind(business_id)
            .push(" AND existing.employee_id = candidate.employee_id AND existing.date = ")
            .push_bind(req_date)
            .push(" AND existing.status IN ('flagged', 'pending', 'approved'))");
        query
            .build()
            .execute(&self.pool)
            .await
            .map_err(|error| OvertimeError::Other(error.to_string()))?;
        Ok(())
    }

    async fn list_flagged_for_date(
        &self,
        business_id: i64,
        date: &str,
    ) -> Result<Vec<OvertimeRequestRecord>, OvertimeError> {
        let req_date = parse_date(date)?;
        let query = format!(
            "SELECT {OVERTIME_REQUEST_COLUMNS} FROM hr_overtime_requests \
             WHERE business_id = ? AND date = ? \
               AND status IN ('flagged', 'pending', 'approved')"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(req_date)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let mut requests = Vec::with_capacity(rows.len());
        for row in &rows {
            requests.push(overtime_request_from_row(row)?);
        }
        Ok(requests)
    }

    async fn list_overtime_candidates(
        &self,
        business_id: i64,
        date: &str,
        threshold_minutes: i32,
    ) -> Result<Vec<OvertimeDetectionCandidate>, OvertimeError> {
        let req_date = parse_date(date)?;
        let rows = sqlx::query(
            "SELECT CAST(employee_id AS SIGNED), CAST(date AS CHAR), \
                    CAST(SUM(duration_minutes) - ? AS SIGNED) \
             FROM hr_time_entries \
             WHERE business_id = ? AND date = ? AND status IN ('submitted', 'approved') \
             GROUP BY employee_id, date \
             HAVING SUM(duration_minutes) > ? \
             ORDER BY employee_id ASC",
        )
        .bind(threshold_minutes)
        .bind(business_id)
        .bind(req_date)
        .bind(threshold_minutes)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let mut candidates = Vec::with_capacity(rows.len());
        for row in rows {
            candidates.push(OvertimeDetectionCandidate {
                employee_id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| OvertimeError::Other(e.to_string()))?,
                date: row
                    .try_get::<Option<String>, _>(1)
                    .map_err(|e| OvertimeError::Other(e.to_string()))?
                    .unwrap_or_default(),
                extra_minutes: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| OvertimeError::Other(e.to_string()))?
                    as i32,
            });
        }
        Ok(candidates)
    }

    async fn get_overtime_config(
        &self,
        business_id: i64,
    ) -> Result<OvertimeConfigRecord, OvertimeError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(daily_threshold_minutes AS SIGNED), CAST(default_multiplier AS CHAR), \
                    CAST(auto_detect_enabled AS SIGNED), CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hr_overtime_config WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(OvertimeError::ConfigNotFound);
        };
        overtime_config_from_row(&row)
    }

    async fn upsert_overtime_config(
        &self,
        business_id: i64,
        cfg: &OvertimeConfigRecord,
    ) -> Result<(), OvertimeError> {
        sqlx::query(
            "INSERT INTO hr_overtime_config \
               (owner_id, business_id, daily_threshold_minutes, default_multiplier, \
                auto_detect_enabled) \
             VALUES (?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               daily_threshold_minutes = VALUES(daily_threshold_minutes), \
               default_multiplier = VALUES(default_multiplier), \
               auto_detect_enabled = VALUES(auto_detect_enabled), \
               updated_at = NOW()",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(cfg.daily_threshold_minutes)
        .bind(format!("{:.2}", cfg.default_multiplier))
        .bind(cfg.auto_detect_enabled)
        .execute(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        Ok(())
    }

    async fn list_all_configured_owner_ids(
        &self,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<i64>, OvertimeError> {
        let rows = sqlx::query(
            "SELECT DISTINCT business_id FROM hr_overtime_config \
             WHERE auto_detect_enabled = TRUE \
             ORDER BY business_id ASC LIMIT ? OFFSET ?",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            ids.push(
                row.try_get::<i64, _>(0)
                    .map_err(|e| OvertimeError::Other(e.to_string()))?,
            );
        }
        Ok(ids)
    }

    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, OvertimeError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(OvertimeError::EmployeeNotFound);
        };
        row.try_get::<i64, _>(0)
            .map_err(|e| OvertimeError::Other(e.to_string()))
    }

    async fn get_employee_business_id(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<i64, OvertimeError> {
        let row = sqlx::query(
            "SELECT CAST(business_id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND id = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(OvertimeError::EmployeeNotFound);
        };
        row.try_get::<i64, _>(0)
            .map_err(|e| OvertimeError::Other(e.to_string()))
    }

    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, OvertimeError> {
        let rows = sqlx::query(
            "SELECT CAST(r.permissions AS CHAR) \
             FROM hr_roles r \
             JOIN hr_employee_roles er ON er.role_id = r.id AND er.business_id = r.business_id \
             WHERE er.business_id = ? AND er.employee_id = ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        for row in rows {
            let raw = row
                .try_get::<Option<String>, _>(0)
                .map_err(|e| OvertimeError::Other(e.to_string()))?
                .unwrap_or_default();
            if let Ok(permissions) = serde_json::from_str::<HashMap<String, bool>>(&raw) {
                if permissions.get(permission_key).copied().unwrap_or(false) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    async fn has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, OvertimeError> {
        let row = sqlx::query(
            "SELECT COUNT(*) FROM hr_employee_roles \
             WHERE business_id = ? AND employee_id = ? AND role_id = ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .bind(role_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let count = row
            .try_get::<i64, _>(0)
            .map_err(|e| OvertimeError::Other(e.to_string()))?;
        Ok(count > 0)
    }

    async fn get_approval_chain(
        &self,
        business_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainInfo>, OvertimeError> {
        let chain_row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_approval_chains \
             WHERE business_id = ? AND request_type = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(request_type)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let Some(chain_row) = chain_row else {
            return Ok(None);
        };
        let chain_id = chain_row
            .try_get::<i64, _>(0)
            .map_err(|e| OvertimeError::Other(e.to_string()))?;
        let rows = sqlx::query(
            "SELECT CAST(level_order AS SIGNED), approver_type, \
                    CAST(approver_role_id AS SIGNED), CAST(approver_employee_id AS SIGNED) \
             FROM hr_approval_chain_levels \
             WHERE business_id = ? AND approval_chain_id = ? \
             ORDER BY level_order ASC",
        )
        .bind(business_id)
        .bind(chain_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| OvertimeError::Other(error.to_string()))?;
        let mut levels = Vec::with_capacity(rows.len());
        for row in rows {
            levels.push(ApprovalLevelInfo {
                level_order: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| OvertimeError::Other(e.to_string()))?
                    as i32,
                approver_type: row
                    .try_get::<Option<String>, _>(1)
                    .map_err(|e| OvertimeError::Other(e.to_string()))?
                    .unwrap_or_default(),
                approver_role_id: row
                    .try_get::<Option<i64>, _>(2)
                    .map_err(|e| OvertimeError::Other(e.to_string()))?
                    .unwrap_or(0),
                approver_employee_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(|e| OvertimeError::Other(e.to_string()))?
                    .unwrap_or(0),
            });
        }
        Ok(Some(ApprovalChainInfo {
            total_levels: levels.len() as i32,
            levels,
        }))
    }
}
