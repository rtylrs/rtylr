use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::FeedbackRepository;
use crate::domain::{Feedback, FeedbackInput, ListFilters};

#[derive(Clone)]
pub struct SqlxFeedbackRepository {
    pool: MySqlPool,
}

impl SqlxFeedbackRepository {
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

fn push_filters<'args>(
    query: &mut QueryBuilder<'args, MySql>,
    prefix: &str,
    business_id: i64,
    filters: &ListFilters,
) {
    query.push(format!("{prefix}business_id = "));
    query.push_bind(business_id);
    if !filters.feedback_type.is_empty() {
        query.push(format!(" AND {prefix}type = "));
        query.push_bind(filters.feedback_type.clone());
    }
    if !filters.source.is_empty() {
        query.push(format!(" AND {prefix}source = "));
        query.push_bind(filters.source.clone());
    }
    if filters.min_score_set {
        query.push(format!(" AND {prefix}score >= "));
        query.push_bind(filters.min_score);
    }
    if filters.max_score_set {
        query.push(format!(" AND {prefix}score <= "));
        query.push_bind(filters.max_score);
    }
}

#[async_trait]
impl FeedbackRepository for SqlxFeedbackRepository {
    async fn list(
        &self,
        business_id: i64,
        filters: &ListFilters,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Feedback>, i64), String> {
        let page = page.max(1);
        let page_size = if !(1..=100).contains(&page_size) {
            20
        } else {
            page_size
        };
        let offset = (page - 1) * page_size;

        let mut count_query =
            QueryBuilder::<MySql>::new("SELECT COUNT(*) FROM crm_feedback WHERE ");
        push_filters(&mut count_query, "", business_id, filters);
        let count_row = count_query
            .build()
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let total = count_row
            .try_get::<i64, _>(0)
            .map_err(|error| error.to_string())?;

        let mut list_query = QueryBuilder::<MySql>::new(
            "SELECT f.id, f.owner_id, f.business_id, f.customer_id, \
                    COALESCE(TRIM(CONCAT_WS(' ', c.first_name, c.last_name)), ''), \
                    f.type, f.score, f.comment, f.source, CAST(f.created_at AS DATETIME) AS created_at \
             FROM crm_feedback f \
             LEFT JOIN crm_customers c ON c.id = f.customer_id \
             WHERE ",
        );
        push_filters(&mut list_query, "f.", business_id, filters);
        list_query.push(" ORDER BY f.created_at DESC LIMIT ");
        list_query.push_bind(page_size);
        list_query.push(" OFFSET ");
        list_query.push_bind(offset);
        let rows = list_query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;

        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Feedback {
                id: row.try_get(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get(1).map_err(|e| e.to_string())?,
                business_id: row.try_get(2).map_err(|e| e.to_string())?,
                customer_id: row.try_get(3).map_err(|e| e.to_string())?,
                customer_name: row.try_get(4).map_err(|e| e.to_string())?,
                feedback_type: row.try_get(5).map_err(|e| e.to_string())?,
                score: row
                    .try_get::<Option<i32>, _>(6)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                comment: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                source: row
                    .try_get::<Option<String>, _>(8)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(9)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok((items, total))
    }

    async fn create(&self, input: &FeedbackInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO crm_feedback (owner_id, business_id, customer_id, type, score, comment, source) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(input.customer_id)
        .bind(&input.feedback_type)
        .bind(input.score)
        .bind(optional(&input.comment))
        .bind(optional(&input.source))
        .execute(&self.pool)
        .await
        .map_err(|error| {
            eprintln!("Failed to create feedback: {error}");
            error.to_string()
        })?;
        Ok(result.last_insert_id() as i64)
    }

    async fn customer_exists_in_business(&self, business_id: i64, customer_id: i64) -> bool {
        let result = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(EXISTS(SELECT 1 FROM crm_customers WHERE id = ? AND business_id = ?) AS SIGNED)",
        )
        .bind(customer_id)
        .bind(business_id)
        .fetch_one(&self.pool)
        .await;
        match result {
            Ok(value) => value != 0,
            Err(error) => {
                eprintln!("feedback customer ownership lookup failed: {error}");
                false
            }
        }
    }
}
