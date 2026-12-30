use async_trait::async_trait;
use chrono::{Duration, NaiveDate, NaiveDateTime, Utc};
use onion_platform::money;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::Row;

use crate::application::compute_line_item;
use crate::domain::{
    self, AddonBillingPeriod, BillingHistoryMonth, Plan, RegionPrice, SeatPeriod, Subscription,
    SubscriptionError, SubscriptionRepository,
};

const PLAN_SELECT: &str =
    "SELECT id, name, slug, CAST(apps AS CHAR) AS apps, price_per_seat_cents, \
    COALESCE(annual_price_per_seat_cents, 0) AS annual_price_per_seat_cents, trial_days, \
    COALESCE(whop_product_id, '') AS whop_product_id, COALESCE(tagline, '') AS tagline, \
    max_seats, max_locations, COALESCE(ai_credits_per_month, 0) AS ai_credits_per_month, \
    CAST(COALESCE(features, JSON_ARRAY()) AS CHAR) AS features, \
    COALESCE(tier_order, 100) AS tier_order, \
    CAST(COALESCE(is_solo, FALSE) AS SIGNED) AS is_solo, \
    CAST(COALESCE(is_featured, FALSE) AS SIGNED) AS is_featured, \
    CAST(is_active AS SIGNED) AS is_active, CAST(created_at AS DATETIME) AS created_at \
    FROM plans";

#[derive(Clone)]
pub struct SqlxSubscriptionRepository {
    pool: MySqlPool,
}

impl SqlxSubscriptionRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn db_error(error: sqlx::Error) -> SubscriptionError {
    SubscriptionError::Other(error.to_string())
}

fn parse_string_list(raw: Option<String>) -> Vec<String> {
    raw.and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .unwrap_or_default()
}

fn plan_from_row(row: &MySqlRow) -> Result<Plan, SubscriptionError> {
    let apps: Option<String> = row.try_get(3).map_err(db_error)?;
    let max_seats: Option<i64> = row.try_get(9).map_err(db_error)?;
    let max_locations: Option<i64> = row.try_get(10).map_err(db_error)?;
    let features: Option<String> = row.try_get(12).map_err(db_error)?;
    let is_solo: i64 = row.try_get(14).map_err(db_error)?;
    let is_featured: i64 = row.try_get(15).map_err(db_error)?;
    let is_active: Option<i64> = row.try_get(16).map_err(db_error)?;
    let created_at: Option<NaiveDateTime> = row.try_get(17).map_err(db_error)?;
    Ok(Plan {
        id: row.try_get(0).map_err(db_error)?,
        name: row.try_get(1).map_err(db_error)?,
        slug: row.try_get(2).map_err(db_error)?,
        apps: parse_string_list(apps),
        price_per_seat_cents: row.try_get(4).map_err(db_error)?,
        annual_price_per_seat_cents: row.try_get(5).map_err(db_error)?,
        trial_days: row.try_get(6).map_err(db_error)?,
        whop_product_id: row.try_get(7).map_err(db_error)?,
        tagline: row.try_get(8).map_err(db_error)?,
        max_seats,
        max_locations,
        ai_credits_per_month: row.try_get(11).map_err(db_error)?,
        features: parse_string_list(features),
        tier_order: row.try_get(13).map_err(db_error)?,
        is_solo: is_solo != 0,
        is_featured: is_featured != 0,
        is_active: is_active.map(|value| value != 0).unwrap_or(false),
        created_at,
        currency: domain::DEFAULT_CURRENCY.to_string(),
        region: String::new(),
    })
}

fn region_price_from_row(row: &MySqlRow) -> Result<RegionPrice, SubscriptionError> {
    Ok(RegionPrice {
        plan_id: row.try_get(0).map_err(db_error)?,
        region: row.try_get(1).map_err(db_error)?,
        currency: row.try_get(2).map_err(db_error)?,
        price_per_seat_cents: row.try_get(3).map_err(db_error)?,
        annual_price_per_seat_cents: row.try_get(4).map_err(db_error)?,
        whop_product_id: row.try_get(5).map_err(db_error)?,
    })
}

#[async_trait]
impl SubscriptionRepository for SqlxSubscriptionRepository {
    async fn list_plans(&self) -> Result<Vec<Plan>, SubscriptionError> {
        let sql = format!(
            "{PLAN_SELECT} WHERE is_active = TRUE \
             ORDER BY is_solo ASC, tier_order ASC, id ASC LIMIT 200"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        rows.iter().map(plan_from_row).collect()
    }

    async fn list_region_prices(
        &self,
        region: &str,
    ) -> Result<Vec<RegionPrice>, SubscriptionError> {
        let rows = sqlx::query(
            "SELECT plan_id, CAST(region AS CHAR), CAST(currency AS CHAR), price_per_seat_cents, annual_price_per_seat_cents, \
             COALESCE(whop_product_id, '') AS whop_product_id \
             FROM plan_region_prices \
             WHERE region = ? AND is_active = TRUE AND COALESCE(whop_product_id, '') <> '' \
             LIMIT 200",
        )
        .bind(region)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.iter().map(region_price_from_row).collect()
    }

    async fn get_region_price(
        &self,
        plan_id: i64,
        region: &str,
    ) -> Result<RegionPrice, SubscriptionError> {
        let row = sqlx::query(
            "SELECT plan_id, CAST(region AS CHAR), CAST(currency AS CHAR), price_per_seat_cents, annual_price_per_seat_cents, \
             COALESCE(whop_product_id, '') AS whop_product_id \
             FROM plan_region_prices \
             WHERE plan_id = ? AND region = ? AND is_active = TRUE \
               AND COALESCE(whop_product_id, '') <> ''",
        )
        .bind(plan_id)
        .bind(region)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?;
        match row {
            Some(row) => region_price_from_row(&row),
            None => Err(SubscriptionError::RegionPriceNotFound),
        }
    }

    async fn get_plan_by_slug(&self, slug: &str) -> Result<Plan, SubscriptionError> {
        let sql = format!("{PLAN_SELECT} WHERE slug = ? AND is_active = TRUE");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(slug)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        match row {
            Some(row) => plan_from_row(&row),
            None => Err(SubscriptionError::PlanNotFound),
        }
    }

    async fn get_plan_by_id(&self, id: i64) -> Result<Plan, SubscriptionError> {
        let sql = format!("{PLAN_SELECT} WHERE id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        match row {
            Some(row) => plan_from_row(&row),
            None => Err(SubscriptionError::PlanNotFound),
        }
    }

    async fn get_subscription(&self, business_id: i64) -> Result<Subscription, SubscriptionError> {
        let row = sqlx::query(
            "SELECT s.id, s.business_id, s.plan_id, p.name, p.slug, \
             COALESCE(p.ai_credits_per_month, 0), CAST(p.apps AS CHAR), p.price_per_seat_cents, \
             CAST(s.status AS CHAR), s.seat_count, CAST(s.trial_ends_at AS DATETIME), \
             s.next_billing_date, CAST(s.current_period_ends_at AS DATETIME), \
             s.whop_membership_id, s.whop_user_id, CAST(s.created_at AS DATETIME) \
             FROM subscriptions s JOIN plans p ON p.id = s.plan_id \
             WHERE s.business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?;
        let Some(row) = row else {
            return Err(SubscriptionError::SubscriptionNotFound);
        };
        let apps: Option<String> = row.try_get(6).map_err(db_error)?;
        let status: Option<String> = row.try_get(8).map_err(db_error)?;
        let trial_ends_at: Option<NaiveDateTime> = row.try_get(10).map_err(db_error)?;
        let next_billing_date: Option<NaiveDate> = row.try_get(11).map_err(db_error)?;
        let current_period_ends_at: Option<NaiveDateTime> = row.try_get(12).map_err(db_error)?;
        let whop_membership_id: Option<String> = row.try_get(13).map_err(db_error)?;
        let whop_user_id: Option<String> = row.try_get(14).map_err(db_error)?;
        let created_at: Option<NaiveDateTime> = row.try_get(15).map_err(db_error)?;
        let mut sub = Subscription {
            id: row.try_get(0).map_err(db_error)?,
            business_id: row.try_get(1).map_err(db_error)?,
            plan_id: row.try_get(2).map_err(db_error)?,
            plan_name: row.try_get(3).map_err(db_error)?,
            plan_slug: row.try_get(4).map_err(db_error)?,
            ai_credits_per_month: row.try_get(5).map_err(db_error)?,
            apps: parse_string_list(apps),
            price_per_seat_cents: row.try_get(7).map_err(db_error)?,
            status: status.unwrap_or_default(),
            is_granted: false,
            seat_count: row.try_get(9).map_err(db_error)?,
            grant_expires_at: None,
            trial_ends_at,
            next_billing_date,
            current_period_ends_at,
            whop_membership_id: whop_membership_id.unwrap_or_default(),
            whop_user_id: whop_user_id.unwrap_or_default(),
            created_at,
            ..Default::default()
        };
        let grant = sqlx::query(
            "SELECT CAST(expires_at AS DATETIME) FROM manual_access_grants \
             WHERE business_id = ? AND plan_id = ? AND revoked_at IS NULL \
               AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP) \
             ORDER BY created_at DESC LIMIT 1",
        )
        .bind(sub.business_id)
        .bind(sub.plan_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?;
        if let Some(grant_row) = grant {
            sub.is_granted = true;
            sub.grant_expires_at = grant_row
                .try_get::<Option<NaiveDateTime>, _>(0)
                .map_err(db_error)?;
        }
        Ok(sub)
    }

    async fn upsert_subscription(
        &self,
        business_id: i64,
        plan_id: i64,
        trial_days: i64,
        seat_count: i64,
    ) -> Result<(), SubscriptionError> {
        let status = if trial_days > 0 { "trial" } else { "active" };
        let now = Utc::now();
        let trial_end = if trial_days > 0 {
            Some((now + Duration::days(trial_days)).naive_utc())
        } else {
            None
        };
        let seat_count = if seat_count < 1 { 1 } else { seat_count };
        let next_billing = domain::first_of_next_utc_month(domain::utc_day(now));
        sqlx::query(
            "INSERT INTO subscriptions \
             (business_id, plan_id, status, seat_count, trial_ends_at, next_billing_date) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                 plan_id = VALUES(plan_id), status = VALUES(status), seat_count = VALUES(seat_count), \
                 trial_ends_at = VALUES(trial_ends_at), updated_at = CURRENT_TIMESTAMP",
        )
        .bind(business_id)
        .bind(plan_id)
        .bind(status)
        .bind(seat_count)
        .bind(trial_end)
        .bind(next_billing)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn get_business_apps(&self, business_id: i64) -> Result<Vec<String>, SubscriptionError> {
        let apps = sqlx::query_scalar::<_, String>(
            "SELECT CAST(p.apps AS CHAR) FROM subscriptions s \
             JOIN plans p ON p.id = s.plan_id WHERE s.business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?;
        let Some(apps) = apps else {
            return Err(SubscriptionError::SubscriptionNotFound);
        };
        Ok(parse_string_list(Some(apps)))
    }

    async fn expire_trial_subscriptions(&self) -> Result<(), SubscriptionError> {
        sqlx::query(
            "UPDATE subscriptions \
             SET status = 'expired', updated_at = CURRENT_TIMESTAMP \
             WHERE status = 'trial' \
               AND trial_ends_at IS NOT NULL \
               AND trial_ends_at <= CURRENT_TIMESTAMP",
        )
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn count_active_seats(&self, business_id: i64) -> Result<i64, SubscriptionError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(DISTINCT user_id) \
             FROM ( \
                 SELECT b.owner_id AS user_id \
                 FROM businesses b JOIN users u ON u.id = b.owner_id \
                 WHERE b.id = ? AND COALESCE(b.is_active, TRUE) = TRUE \
                   AND COALESCE(u.is_banned, FALSE) = FALSE \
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
        .map_err(db_error)?;
        Ok(if count < 1 { 1 } else { count })
    }

    async fn get_periods_for_month(
        &self,
        business_id: i64,
        month: NaiveDate,
    ) -> Result<Vec<SeatPeriod>, SubscriptionError> {
        let billing_month = domain::first_of_utc_month(month);
        let rows = sqlx::query(
            "SELECT id, subscription_id, business_id, seat_count, price_per_seat_cents, \
             period_start, period_end, billing_month \
             FROM seat_periods \
             WHERE business_id = ? AND billing_month = ? \
             ORDER BY period_start ASC",
        )
        .bind(business_id)
        .bind(billing_month)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut periods = Vec::with_capacity(rows.len());
        for row in &rows {
            periods.push(SeatPeriod {
                id: row.try_get(0).map_err(db_error)?,
                subscription_id: row.try_get(1).map_err(db_error)?,
                business_id: row.try_get(2).map_err(db_error)?,
                seat_count: row.try_get(3).map_err(db_error)?,
                price_per_seat_cents: row.try_get(4).map_err(db_error)?,
                period_start: row.try_get(5).map_err(db_error)?,
                period_end: row.try_get(6).map_err(db_error)?,
                billing_month: row.try_get(7).map_err(db_error)?,
            });
        }
        Ok(periods)
    }

    async fn get_addon_periods(
        &self,
        business_id: i64,
        months: &[NaiveDate],
    ) -> Result<Vec<AddonBillingPeriod>, SubscriptionError> {
        if business_id <= 0 || months.is_empty() {
            return Ok(Vec::new());
        }
        let month_rows = vec![
                "SELECT CAST(? AS DATETIME) AS starts_at, CAST(? AS DATETIME) AS ends_at";
                months.len()
            ]
        .join(" UNION ALL ");
        let grant_predicate = "mag.business_id = ba.business_id \
            AND mag.addon_id = ba.addon_id \
            AND mag.revoked_at IS NULL \
            AND mag.created_at < month.ends_at \
            AND (mag.expires_at IS NULL OR mag.expires_at >= month.starts_at)";
        let sql = format!(
            "SELECT ba.addon_id, a.name, CAST(a.price AS CHAR), CAST(ba.enabled_at AS DATETIME), \
             CAST(ba.disabled_at AS DATETIME), \
             CASE WHEN EXISTS (SELECT 1 FROM manual_addon_grants mag WHERE {grant_predicate}) THEN 1 ELSE 0 END AS is_granted, \
             (SELECT CAST(mag.expires_at AS DATETIME) FROM manual_addon_grants mag WHERE {grant_predicate} \
              ORDER BY mag.created_at DESC LIMIT 1) AS grant_expires_at, \
             month.starts_at, month.ends_at \
             FROM ({month_rows}) month \
             JOIN business_addons ba ON ba.enabled_at < month.ends_at \
               AND (ba.disabled_at IS NULL OR ba.disabled_at >= month.starts_at) \
             JOIN addons a ON a.id = ba.addon_id \
             WHERE ba.business_id = ? AND a.is_free = false \
               AND a.price > 0 \
             ORDER BY month.starts_at ASC, ba.enabled_at ASC, ba.addon_id ASC"
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()));
        for month in months {
            for day in [*month, domain::first_of_next_utc_month(*month)] {
                query = query.bind(day.and_hms_opt(0, 0, 0).unwrap_or_default());
            }
        }
        let rows = query
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        let mut periods = Vec::with_capacity(rows.len());
        for row in &rows {
            let addon_id: String = row.try_get(0).map_err(db_error)?;
            let name: String = row.try_get(1).map_err(db_error)?;
            let price: String = row.try_get(2).map_err(db_error)?;
            let enabled_at: NaiveDateTime = row.try_get(3).map_err(db_error)?;
            let disabled_at: Option<NaiveDateTime> = row.try_get(4).map_err(db_error)?;
            let is_granted: i64 = row.try_get(5).map_err(db_error)?;
            let grant_expires_at: Option<NaiveDateTime> = row.try_get(6).map_err(db_error)?;
            let starts_at: NaiveDateTime = row.try_get(7).map_err(db_error)?;
            let ends_at: NaiveDateTime = row.try_get(8).map_err(db_error)?;
            let start = if enabled_at < starts_at {
                starts_at
            } else {
                enabled_at
            };
            let end = disabled_at.filter(|disabled| *disabled < ends_at);
            periods.push(AddonBillingPeriod {
                addon_id,
                name,
                price_cents: money::from_string(&price).unwrap_or(0),
                period_start: start,
                period_end: end,
                billing_month: starts_at.date(),
                is_granted: is_granted != 0,
                grant_expires_at,
            });
        }
        Ok(periods)
    }

    async fn reconcile_seat_billing(
        &self,
        business_id: i64,
        default_plan_id: i64,
        default_trial_days: i64,
        seat_count: i64,
        as_of: NaiveDateTime,
    ) -> Result<(), SubscriptionError> {
        let seat_count = if seat_count < 1 { 1 } else { seat_count };
        let today = as_of.date();
        let next_billing = domain::first_of_next_utc_month(today);
        let status = if default_trial_days > 0 {
            "trial"
        } else {
            "active"
        };
        let trial_end = if default_trial_days > 0 {
            Some(as_of + Duration::days(default_trial_days))
        } else {
            None
        };
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query(
            "INSERT INTO subscriptions \
             (business_id, plan_id, status, seat_count, trial_ends_at, next_billing_date) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE business_id = business_id",
        )
        .bind(business_id)
        .bind(default_plan_id)
        .bind(status)
        .bind(seat_count)
        .bind(trial_end)
        .bind(next_billing)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let row = sqlx::query(
            "SELECT s.id, p.price_per_seat_cents \
             FROM subscriptions s JOIN plans p ON p.id = s.plan_id \
             WHERE s.business_id = ? FOR UPDATE",
        )
        .bind(business_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        let subscription_id: i64 = row.try_get(0).map_err(db_error)?;
        let price_per_seat_cents: i64 = row.try_get(1).map_err(db_error)?;
        let open_rows = sqlx::query(
            "SELECT id, seat_count, price_per_seat_cents, period_start, billing_month \
             FROM seat_periods \
             WHERE subscription_id = ? AND period_end IS NULL \
             ORDER BY period_start ASC, id ASC",
        )
        .bind(subscription_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        let mut open = Vec::with_capacity(open_rows.len());
        for open_row in &open_rows {
            open.push(SeatPeriod {
                id: open_row.try_get(0).map_err(db_error)?,
                subscription_id,
                business_id,
                seat_count: open_row.try_get(1).map_err(db_error)?,
                price_per_seat_cents: open_row.try_get(2).map_err(db_error)?,
                period_start: open_row.try_get(3).map_err(db_error)?,
                period_end: None,
                billing_month: open_row.try_get(4).map_err(db_error)?,
            });
        }
        let plan = domain::plan_seat_ledger(&open, today, seat_count, price_per_seat_cents);
        for close in &plan.close_no_day {
            sqlx::query("UPDATE seat_periods SET period_end = ? WHERE id = ?")
                .bind(close.end)
                .bind(close.id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        }
        if plan.close_active {
            sqlx::query("UPDATE seat_periods SET period_end = ? WHERE id = ?")
                .bind(plan.close_running)
                .bind(plan.running_id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        }
        if plan.open_new {
            sqlx::query(
                "INSERT INTO seat_periods \
                 (subscription_id, business_id, seat_count, price_per_seat_cents, period_start, billing_month) \
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(subscription_id)
            .bind(business_id)
            .bind(seat_count)
            .bind(price_per_seat_cents)
            .bind(plan.new_start)
            .bind(plan.new_billing_month)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        sqlx::query(
            "UPDATE subscriptions SET seat_count = ?, \
            next_billing_date = IF(COALESCE(whop_membership_id, '') = '', ?, next_billing_date) \
            WHERE id = ?",
        )
        .bind(seat_count)
        .bind(next_billing)
        .bind(subscription_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    async fn list_business_ids_for_reconciliation(
        &self,
        after_business_id: i64,
        limit: i64,
    ) -> Result<Vec<i64>, SubscriptionError> {
        let limit = if limit < 1 { 1 } else { limit };
        let rows = sqlx::query_scalar::<_, i64>(
            "SELECT business_id FROM ( \
                 SELECT b.id AS business_id \
                 FROM businesses b \
                 WHERE COALESCE(b.is_active, TRUE) = TRUE \
                 UNION \
                 SELECT s.business_id \
                 FROM subscriptions s \
                 WHERE s.business_id IS NOT NULL \
             ) candidates \
             WHERE business_id > ? \
             ORDER BY business_id ASC \
             LIMIT ?",
        )
        .bind(after_business_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(rows)
    }

    async fn get_billing_history(
        &self,
        business_id: i64,
        limit: i64,
    ) -> Result<Vec<BillingHistoryMonth>, SubscriptionError> {
        let current_month = domain::first_of_utc_month(domain::utc_day(Utc::now()));
        let rows = sqlx::query(
            "SELECT billing_month, seat_count, price_per_seat_cents, period_start, period_end \
             FROM seat_periods \
             WHERE business_id = ? AND billing_month < ? \
             ORDER BY billing_month DESC, period_start ASC \
             LIMIT ?",
        )
        .bind(business_id)
        .bind(current_month)
        .bind(limit.saturating_mul(20))
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut result: Vec<BillingHistoryMonth> = Vec::new();
        for row in &rows {
            let billing_month: NaiveDate = row.try_get(0).map_err(db_error)?;
            let seat_count: i64 = row.try_get(1).map_err(db_error)?;
            let price_per_seat_cents: i64 = row.try_get(2).map_err(db_error)?;
            let period_start: NaiveDate = row.try_get(3).map_err(db_error)?;
            let period_end: Option<NaiveDate> = row.try_get(4).map_err(db_error)?;
            if result
                .last()
                .map(|month| month.month != billing_month)
                .unwrap_or(true)
            {
                result.push(BillingHistoryMonth {
                    month: billing_month,
                    total_cents: 0,
                    line_items: Vec::new(),
                    status: "estimate".to_string(),
                });
            }
            let start = period_start.and_hms_opt(0, 0, 0).unwrap_or_default();
            let end = period_end.map(|date| date.and_hms_opt(0, 0, 0).unwrap_or_default());
            let item =
                compute_line_item(seat_count, price_per_seat_cents, start, end, billing_month);
            let month = result.last_mut().expect("billing history month was pushed");
            month.total_cents += item.amount_cents;
            month.line_items.push(item);
        }
        match usize::try_from(limit) {
            Ok(limit) if result.len() > limit => result.truncate(limit),
            Err(_) => result.clear(),
            _ => {}
        }
        Ok(result)
    }
}
