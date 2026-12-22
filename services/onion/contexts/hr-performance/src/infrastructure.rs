use async_trait::async_trait;
use chrono::NaiveDate;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::PerformanceRepository;
use crate::domain::{
    normalize_list_page, CreateGoalParams, CreateReviewCycleParams, PerformanceConfigRecord,
    PerformanceError, PerformanceReviewRecord, ReviewCycleRecord, ReviewGoalRecord,
    UpdateGoalParams, UpsertConfigParams,
};

const CONFIG_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), rating_scale_type, CAST(rating_min AS SIGNED), \
    CAST(rating_max AS SIGNED), COALESCE(CAST(rating_labels AS CHAR), '[]'), \
    CAST(peer_feedback_enabled AS SIGNED), CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

const CYCLE_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, cycle_type, CAST(period_start AS CHAR), \
    CAST(period_end AS CHAR), status, CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

const REVIEW_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), \
    CAST(review_cycle_id AS SIGNED), CAST(reviewer_employee_id AS SIGNED), \
    review_type, overall_rating, narrative, status, \
    CAST(shared_with_employee_at AS DATETIME), CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

const GOAL_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), \
    CAST(review_cycle_id AS SIGNED), title, description, CAST(weight AS CHAR), \
    success_criteria, status, CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxPerformanceRepository {
    pool: MySqlPool,
}

impl SqlxPerformanceRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> PerformanceError {
    PerformanceError::Other(error.to_string())
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn nullable_weight(value: f64) -> Option<String> {
    if value == 0.0 {
        None
    } else {
        Some(format!("{value:.2}"))
    }
}

fn parse_float(value: Option<String>) -> f64 {
    value
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn config_from_row(
    row: &sqlx::mysql::MySqlRow,
) -> Result<PerformanceConfigRecord, PerformanceError> {
    Ok(PerformanceConfigRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        rating_scale_type: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        rating_min: row.try_get::<i64, _>(4).map_err(other)? as i32,
        rating_max: row.try_get::<i64, _>(5).map_err(other)? as i32,
        rating_labels: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        peer_feedback_enabled: row
            .try_get::<Option<i64>, _>(7)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        created_at: row.try_get(8).map_err(other)?,
        updated_at: row.try_get(9).map_err(other)?,
    })
}

fn cycle_from_row(row: &sqlx::mysql::MySqlRow) -> Result<ReviewCycleRecord, PerformanceError> {
    Ok(ReviewCycleRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        name: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        cycle_type: row
            .try_get::<Option<String>, _>(4)
            .map_err(other)?
            .unwrap_or_default(),
        period_start: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        period_end: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(7)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get(8).map_err(other)?,
        updated_at: row.try_get(9).map_err(other)?,
    })
}

fn review_from_row(
    row: &sqlx::mysql::MySqlRow,
) -> Result<PerformanceReviewRecord, PerformanceError> {
    Ok(PerformanceReviewRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        employee_id: row.try_get(3).map_err(other)?,
        review_cycle_id: row.try_get(4).map_err(other)?,
        reviewer_employee_id: row.try_get(5).map_err(other)?,
        review_type: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        overall_rating: row
            .try_get::<Option<String>, _>(7)
            .map_err(other)?
            .unwrap_or_default(),
        narrative: row
            .try_get::<Option<String>, _>(8)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(9)
            .map_err(other)?
            .unwrap_or_default(),
        shared_with_employee_at: row.try_get(10).map_err(other)?,
        created_at: row.try_get(11).map_err(other)?,
        updated_at: row.try_get(12).map_err(other)?,
    })
}

fn goal_from_row(row: &sqlx::mysql::MySqlRow) -> Result<ReviewGoalRecord, PerformanceError> {
    Ok(ReviewGoalRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        employee_id: row.try_get(3).map_err(other)?,
        review_cycle_id: row.try_get(4).map_err(other)?,
        title: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        weight: parse_float(row.try_get::<Option<String>, _>(7).map_err(other)?),
        success_criteria: row
            .try_get::<Option<String>, _>(8)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(9)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get(10).map_err(other)?,
        updated_at: row.try_get(11).map_err(other)?,
    })
}

/// The total when this page is the last one, so the count query can be skipped.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let is_last = rows < i64::from(limit) && (rows > 0 || offset == 0);
    is_last.then(|| i64::from(offset) + rows)
}

#[async_trait]
impl PerformanceRepository for SqlxPerformanceRepository {
    async fn get_config(
        &self,
        owner_id: i64,
    ) -> Result<Option<PerformanceConfigRecord>, PerformanceError> {
        let row = sqlx::query(&format!(
            "SELECT {CONFIG_COLUMNS} FROM hr_performance_config WHERE business_id = ?"
        ))
        .bind(owner_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        row.as_ref().map(config_from_row).transpose()
    }

    async fn upsert_config(
        &self,
        owner_id: i64,
        params: &UpsertConfigParams,
    ) -> Result<PerformanceConfigRecord, PerformanceError> {
        let labels = &params.rating_labels;
        sqlx::query(
            "INSERT INTO hr_performance_config \
               (owner_id, business_id, rating_scale_type, rating_min, rating_max, \
                rating_labels, peer_feedback_enabled) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               rating_scale_type = VALUES(rating_scale_type), \
               rating_min = VALUES(rating_min), \
               rating_max = VALUES(rating_max), \
               rating_labels = VALUES(rating_labels), \
               peer_feedback_enabled = VALUES(peer_feedback_enabled)",
        )
        .bind(owner_id)
        .bind(owner_id)
        .bind(&params.rating_scale_type)
        .bind(params.rating_min)
        .bind(params.rating_max)
        .bind(labels)
        .bind(params.peer_feedback_enabled)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let row = sqlx::query(&format!(
            "SELECT {CONFIG_COLUMNS} FROM hr_performance_config WHERE business_id = ?"
        ))
        .bind(owner_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(PerformanceError::Other(
                "performance config not found".to_string(),
            ));
        };
        config_from_row(&row)
    }

    async fn create_review_cycle(
        &self,
        owner_id: i64,
        params: &CreateReviewCycleParams,
    ) -> Result<ReviewCycleRecord, PerformanceError> {
        let start = NaiveDate::parse_from_str(&params.period_start, "%Y-%m-%d")
            .map_err(|_| PerformanceError::Other("invalid period_start".to_string()))?;
        let end = NaiveDate::parse_from_str(&params.period_end, "%Y-%m-%d")
            .map_err(|_| PerformanceError::Other("invalid period_end".to_string()))?;
        let result = sqlx::query(
            "INSERT INTO hr_performance_review_cycles \
               (owner_id, business_id, name, cycle_type, period_start, period_end, status) \
             VALUES (?, ?, ?, ?, ?, ?, 'draft')",
        )
        .bind(owner_id)
        .bind(owner_id)
        .bind(&params.name)
        .bind(&params.cycle_type)
        .bind(start)
        .bind(end)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let id = result.last_insert_id() as i64;
        self.get_review_cycle(owner_id, id).await
    }

    async fn get_review_cycle(
        &self,
        owner_id: i64,
        id: i64,
    ) -> Result<ReviewCycleRecord, PerformanceError> {
        let row = sqlx::query(&format!(
            "SELECT {CYCLE_COLUMNS} FROM hr_performance_review_cycles \
             WHERE business_id = ? AND id = ?"
        ))
        .bind(owner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(PerformanceError::ReviewCycleNotFound);
        };
        cycle_from_row(&row)
    }

    async fn list_review_cycles(
        &self,
        owner_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<ReviewCycleRecord>, i64), PerformanceError> {
        let (limit, offset) = normalize_list_page(limit, offset);
        let rows = sqlx::query(&format!(
            "SELECT {CYCLE_COLUMNS} FROM hr_performance_review_cycles \
             WHERE business_id = ? ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        ))
        .bind(owner_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(cycle_from_row(&row)?);
        }
        if let Some(total) = total_from_page(items.len(), limit, offset) {
            return Ok((items, total));
        }
        let total_row =
            sqlx::query("SELECT COUNT(*) FROM hr_performance_review_cycles WHERE business_id = ?")
                .bind(owner_id)
                .fetch_one(&self.pool)
                .await
                .map_err(other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(other)?;
        Ok((items, total))
    }

    async fn open_review_cycle(&self, owner_id: i64, id: i64) -> Result<(), PerformanceError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<(), PerformanceError> = async {
            sqlx::query(
                "UPDATE hr_performance_review_cycles SET status = 'open' \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(owner_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            let rows = sqlx::query(
                "SELECT CAST(id AS SIGNED) FROM hr_employees \
                 WHERE business_id = ? AND status = 'active' ORDER BY id LIMIT 500",
            )
            .bind(owner_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(other)?;
            if rows.is_empty() {
                return Ok(());
            }
            let mut employee_ids = Vec::with_capacity(rows.len());
            for row in rows {
                employee_ids.push(row.try_get::<i64, _>(0).map_err(other)?);
            }
            let mut insert = QueryBuilder::<MySql>::new(
                "INSERT INTO hr_performance_reviews \
                   (owner_id, business_id, employee_id, review_cycle_id, \
                    reviewer_employee_id, review_type, status) ",
            );
            insert.push_values(&employee_ids, |mut review, employee_id| {
                review
                    .push_bind(owner_id)
                    .push_bind(owner_id)
                    .push_bind(employee_id)
                    .push_bind(id)
                    .push_bind(employee_id)
                    .push("'self'")
                    .push("'draft'");
            });
            insert.build().execute(&mut *tx).await.map_err(other)?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(other),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn get_review(
        &self,
        owner_id: i64,
        id: i64,
    ) -> Result<PerformanceReviewRecord, PerformanceError> {
        let row = sqlx::query(&format!(
            "SELECT {REVIEW_COLUMNS} FROM hr_performance_reviews \
             WHERE business_id = ? AND id = ?"
        ))
        .bind(owner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(PerformanceError::ReviewNotFound);
        };
        review_from_row(&row)
    }

    async fn list_reviews(
        &self,
        owner_id: i64,
        cycle_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<PerformanceReviewRecord>, i64), PerformanceError> {
        let rows = sqlx::query(&format!(
            "SELECT {REVIEW_COLUMNS} FROM hr_performance_reviews \
             WHERE business_id = ? AND review_cycle_id = ? \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        ))
        .bind(owner_id)
        .bind(cycle_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(review_from_row(&row)?);
        }
        if let Some(total) = total_from_page(items.len(), limit, offset) {
            return Ok((items, total));
        }
        let total_row = sqlx::query(
            "SELECT COUNT(*) FROM hr_performance_reviews \
             WHERE business_id = ? AND review_cycle_id = ?",
        )
        .bind(owner_id)
        .bind(cycle_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(other)?;
        Ok((items, total))
    }

    async fn list_reviews_by_employee(
        &self,
        owner_id: i64,
        cycle_id: i64,
        employee_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<PerformanceReviewRecord>, i64), PerformanceError> {
        let rows = sqlx::query(&format!(
            "SELECT {REVIEW_COLUMNS} FROM hr_performance_reviews \
             WHERE business_id = ? AND review_cycle_id = ? AND employee_id = ? \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        ))
        .bind(owner_id)
        .bind(cycle_id)
        .bind(employee_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(review_from_row(&row)?);
        }
        if let Some(total) = total_from_page(items.len(), limit, offset) {
            return Ok((items, total));
        }
        let total_row = sqlx::query(
            "SELECT COUNT(*) FROM hr_performance_reviews \
             WHERE business_id = ? AND review_cycle_id = ? AND employee_id = ?",
        )
        .bind(owner_id)
        .bind(cycle_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(other)?;
        Ok((items, total))
    }

    async fn update_review_submission(
        &self,
        owner_id: i64,
        id: i64,
        rating: &str,
        narrative: &str,
    ) -> Result<(), PerformanceError> {
        sqlx::query(
            "UPDATE hr_performance_reviews \
             SET overall_rating = ?, narrative = ?, status = 'submitted' \
             WHERE business_id = ? AND id = ?",
        )
        .bind(optional_text(rating))
        .bind(optional_text(narrative))
        .bind(owner_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn share_review(&self, owner_id: i64, id: i64) -> Result<(), PerformanceError> {
        sqlx::query(
            "UPDATE hr_performance_reviews \
             SET status = 'shared', shared_with_employee_at = NOW() \
             WHERE business_id = ? AND id = ?",
        )
        .bind(owner_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn create_goal(
        &self,
        owner_id: i64,
        params: &CreateGoalParams,
    ) -> Result<ReviewGoalRecord, PerformanceError> {
        if !self
            .employee_belongs_to_business(owner_id, params.employee_id)
            .await?
        {
            return Err(PerformanceError::EmployeeNotFound);
        }
        let cycle = sqlx::query(
            "SELECT 1 FROM hr_performance_review_cycles \
             WHERE id = ? AND business_id = ? LIMIT 1",
        )
        .bind(params.review_cycle_id)
        .bind(owner_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        if cycle.is_none() {
            return Err(PerformanceError::ReviewCycleNotFound);
        }
        let result = sqlx::query(
            "INSERT INTO hr_performance_review_goals \
               (owner_id, business_id, employee_id, review_cycle_id, title, \
                description, weight, success_criteria, status) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'active')",
        )
        .bind(owner_id)
        .bind(owner_id)
        .bind(params.employee_id)
        .bind(params.review_cycle_id)
        .bind(&params.title)
        .bind(optional_text(&params.description))
        .bind(nullable_weight(params.weight))
        .bind(optional_text(&params.success_criteria))
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let id = result.last_insert_id() as i64;
        self.get_goal(owner_id, id).await
    }

    async fn get_goal(&self, owner_id: i64, id: i64) -> Result<ReviewGoalRecord, PerformanceError> {
        let row = sqlx::query(&format!(
            "SELECT {GOAL_COLUMNS} FROM hr_performance_review_goals \
             WHERE business_id = ? AND id = ?"
        ))
        .bind(owner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(PerformanceError::GoalNotFound);
        };
        goal_from_row(&row)
    }

    async fn update_goal(
        &self,
        owner_id: i64,
        id: i64,
        params: &UpdateGoalParams,
    ) -> Result<(), PerformanceError> {
        sqlx::query(
            "UPDATE hr_performance_review_goals \
             SET title = ?, description = ?, weight = ?, success_criteria = ?, status = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&params.title)
        .bind(optional_text(&params.description))
        .bind(nullable_weight(params.weight))
        .bind(optional_text(&params.success_criteria))
        .bind(&params.status)
        .bind(owner_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn list_goals(
        &self,
        owner_id: i64,
        employee_id: i64,
        cycle_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<ReviewGoalRecord>, i64), PerformanceError> {
        let (limit, offset) = normalize_list_page(limit, offset);
        let employee_id = if employee_id < 0 { 0 } else { employee_id };
        let cycle_id = if cycle_id < 0 { 0 } else { cycle_id };
        let rows = sqlx::query(&format!(
            "SELECT {GOAL_COLUMNS} FROM hr_performance_review_goals \
             WHERE business_id = ? \
               AND (? = 0 OR employee_id = ?) \
               AND (? = 0 OR review_cycle_id = ?) \
             ORDER BY created_at ASC, id ASC LIMIT ? OFFSET ?"
        ))
        .bind(owner_id)
        .bind(employee_id)
        .bind(employee_id)
        .bind(cycle_id)
        .bind(cycle_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(goal_from_row(&row)?);
        }
        if let Some(total) = total_from_page(items.len(), limit, offset) {
            return Ok((items, total));
        }
        let total_row = sqlx::query(
            "SELECT COUNT(*) FROM hr_performance_review_goals \
             WHERE business_id = ? \
               AND (? = 0 OR employee_id = ?) \
               AND (? = 0 OR review_cycle_id = ?)",
        )
        .bind(owner_id)
        .bind(employee_id)
        .bind(employee_id)
        .bind(cycle_id)
        .bind(cycle_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(other)?;
        Ok((items, total))
    }

    async fn employee_belongs_to_business(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<bool, PerformanceError> {
        if business_id <= 0 || employee_id <= 0 {
            return Ok(false);
        }
        let row = sqlx::query(
            "SELECT 1 FROM hr_employees \
             WHERE id = ? AND business_id = ? AND status <> 'terminated' LIMIT 1",
        )
        .bind(employee_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        Ok(row.is_some())
    }

    async fn employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, PerformanceError> {
        if business_id <= 0 || user_id <= 0 {
            return Err(PerformanceError::EmployeeNotFound);
        }
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? AND status <> 'terminated' \
             ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(PerformanceError::EmployeeNotFound);
        };
        row.try_get::<i64, _>(0).map_err(other)
    }
}

#[cfg(test)]
mod cycle_tests;
