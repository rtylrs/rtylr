use async_trait::async_trait;
use chrono::NaiveDate;
use sqlx::mysql::MySqlPool;

use crate::application::{EntitlementProvider, QuotaRepository};
use crate::domain::{Entitlement, Mode};

#[derive(Clone)]
pub struct SqlxQuotaRepository {
    pool: MySqlPool,
}

impl SqlxQuotaRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn normalize_mode(raw: &str) -> Mode {
    Mode::parse(raw)
}

#[async_trait]
impl QuotaRepository for SqlxQuotaRepository {
    async fn active_business_id(&self, business_id: i64) -> Result<i64, String> {
        if business_id <= 0 {
            return Err("no business scope for request".to_string());
        }
        let owner_id = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(owner_id AS SIGNED) FROM businesses WHERE id = ? AND is_active = TRUE LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        match owner_id {
            Some(owner_id) if owner_id > 0 => Ok(business_id),
            _ => Err("no business scope for request".to_string()),
        }
    }

    async fn get_mode(&self, business_id: i64) -> Result<Mode, String> {
        let mode = sqlx::query_scalar::<_, String>(
            "SELECT mode FROM ai_quota_settings WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(mode
            .map(|value| normalize_mode(&value))
            .unwrap_or(Mode::Pool))
    }

    async fn set_mode(&self, business_id: i64, mode: Mode) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO ai_quota_settings (business_id, mode) VALUES (?, ?) \
             ON DUPLICATE KEY UPDATE mode = VALUES(mode)",
        )
        .bind(business_id)
        .bind(mode.as_str())
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn get_used_tokens(
        &self,
        business_id: i64,
        bucket_user_id: i64,
        month: NaiveDate,
    ) -> Result<i64, String> {
        let used = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(tokens_used AS SIGNED) FROM ai_usage_monthly \
             WHERE business_id = ? AND user_id = ? AND billing_month = ?",
        )
        .bind(business_id)
        .bind(bucket_user_id)
        .bind(month)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(used.unwrap_or(0))
    }

    async fn reserve(
        &self,
        business_id: i64,
        bucket_user_id: i64,
        month: NaiveDate,
        estimate: i64,
        allowance: i64,
        allow_overage: bool,
    ) -> Result<bool, String> {
        sqlx::query(
            "INSERT IGNORE INTO ai_usage_monthly (business_id, user_id, billing_month, tokens_used, requests) \
             VALUES (?, ?, ?, 0, 0)",
        )
        .bind(business_id)
        .bind(bucket_user_id)
        .bind(month)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let result = sqlx::query(
            "UPDATE ai_usage_monthly \
             SET tokens_used = tokens_used + ?, requests = requests + 1 \
             WHERE business_id = ? AND user_id = ? AND billing_month = ? \
               AND (? = TRUE OR tokens_used + ? <= ?)",
        )
        .bind(estimate)
        .bind(business_id)
        .bind(bucket_user_id)
        .bind(month)
        .bind(allow_overage)
        .bind(estimate)
        .bind(allowance)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.rows_affected() == 1)
    }

    async fn adjust(
        &self,
        business_id: i64,
        bucket_user_id: i64,
        month: NaiveDate,
        delta: i64,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE ai_usage_monthly \
             SET tokens_used = GREATEST(0, CAST(tokens_used AS SIGNED) + ?) \
             WHERE business_id = ? AND user_id = ? AND billing_month = ?",
        )
        .bind(delta)
        .bind(business_id)
        .bind(bucket_user_id)
        .bind(month)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[async_trait]
impl EntitlementProvider for SqlxQuotaRepository {
    async fn get_entitlement(&self, business_id: i64) -> Result<Entitlement, String> {
        let row = sqlx::query_as::<_, (String, i64, i64, String)>(
            "SELECT p.slug, CAST(COALESCE(p.ai_credits_per_month, 0) AS SIGNED), \
                    CAST(s.seat_count AS SIGNED), CAST(s.status AS CHAR) \
             FROM subscriptions s JOIN plans p ON p.id = s.plan_id \
             WHERE s.business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        if let Some((plan_slug, credits, seat_count, status)) = row {
            return Ok(Entitlement {
                plan_slug,
                ai_credits_per_month: credits,
                seat_count,
                status,
            });
        }

        let plan = sqlx::query_as::<_, (String, i64)>(
            "SELECT slug, CAST(COALESCE(ai_credits_per_month, 0) AS SIGNED) \
             FROM plans WHERE slug = 'free' AND is_active = TRUE",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some((plan_slug, credits)) = plan else {
            return Err("plan not found".to_string());
        };
        let active_seats = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(DISTINCT user_id) AS SIGNED) FROM ( \
                SELECT b.owner_id AS user_id \
                FROM businesses b JOIN users u ON u.id = b.owner_id \
                WHERE b.id = ? AND COALESCE(b.is_active, TRUE) = TRUE AND COALESCE(u.is_banned, FALSE) = FALSE \
                UNION \
                SELECT member.user_id AS user_id \
                FROM authorization_business_members member \
                JOIN businesses b ON b.id = member.business_id \
                JOIN users u ON u.id = member.user_id \
                WHERE member.business_id = ? AND COALESCE(b.is_active, TRUE) = TRUE \
                  AND member.status = 'active' AND COALESCE(u.is_banned, FALSE) = FALSE \
             ) active_users",
        )
        .bind(business_id)
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(Entitlement {
            plan_slug,
            ai_credits_per_month: credits,
            seat_count: active_seats.max(1),
            status: "active".to_string(),
        })
    }

    async fn get_free_plan_ai_credits(&self) -> Result<i64, String> {
        let credits = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COALESCE(ai_credits_per_month, 0) AS SIGNED) \
             FROM plans WHERE slug = 'free' AND is_active = TRUE",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        credits.ok_or_else(|| "plan not found".to_string())
    }
}
