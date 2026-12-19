use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;

use crate::application::DashboardRepository;

#[derive(Clone)]
pub struct SqlxBookingDashboardRepository {
    pool: MySqlPool,
}

impl SqlxBookingDashboardRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn parse_money_cents(raw: &str) -> i64 {
    let s = raw.trim();
    if s.is_empty() || s.contains('e') || s.contains('E') {
        return 0;
    }
    let (sign, body) = if let Some(rest) = s.strip_prefix('-') {
        (-1, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (1, rest)
    } else {
        (1, s)
    };
    if body.is_empty() {
        return 0;
    }
    let (whole, fraction) = match body.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (body, ""),
    };
    if fraction.contains('.') || fraction.len() > 2 || (body.contains('.') && fraction.is_empty()) {
        return 0;
    }
    let whole = if whole.is_empty() { "0" } else { whole };
    if !whole.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return 0;
    }
    let Ok(whole_value) = whole.parse::<i64>() else {
        return 0;
    };
    if whole_value < 0 || whole_value > i64::MAX / 100 {
        return 0;
    }
    let fraction_value = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().unwrap_or(0) * 10,
        2 => fraction.parse::<i64>().unwrap_or(0),
        _ => 0,
    };
    let cents = whole_value * 100 + fraction_value;
    if cents < 0 {
        return 0;
    }
    cents * sign
}

#[async_trait]
impl DashboardRepository for SqlxBookingDashboardRepository {
    async fn count_appointments_today(
        &self,
        business_id: i64,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<i64, String> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) AS cnt \
             FROM booking_appointments \
             WHERE business_id = ? AND start_time >= ? AND start_time < ?",
        )
        .bind(business_id)
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(count)
    }

    async fn count_upcoming_appointments(
        &self,
        business_id: i64,
        start: NaiveDateTime,
    ) -> Result<i64, String> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) AS cnt \
             FROM booking_appointments \
             WHERE business_id = ? AND start_time >= ? AND status IN ('pending', 'confirmed')",
        )
        .bind(business_id)
        .bind(start)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(count)
    }

    async fn count_month_totals(
        &self,
        business_id: i64,
        start: NaiveDateTime,
    ) -> Result<(i64, i64), String> {
        let total = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) AS cnt \
             FROM booking_appointments WHERE business_id = ? AND start_time >= ?",
        )
        .bind(business_id)
        .bind(start)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let cancelled = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) AS cnt \
             FROM booking_appointments \
             WHERE business_id = ? AND start_time >= ? AND status = 'cancelled'",
        )
        .bind(business_id)
        .bind(start)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok((total, cancelled))
    }

    async fn sum_month_revenue(
        &self,
        business_id: i64,
        start: NaiveDateTime,
    ) -> Result<f64, String> {
        let raw = sqlx::query_scalar::<_, Option<String>>(
            "SELECT CAST(COALESCE(SUM(bs.price), 0) AS CHAR) AS revenue \
             FROM booking_appointments ba \
             JOIN booking_services bs ON ba.service_id = bs.id \
             WHERE ba.business_id = ? AND ba.start_time >= ? \
               AND ba.status IN ('completed', 'confirmed')",
        )
        .bind(business_id)
        .bind(start)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let cents = parse_money_cents(raw.as_deref().unwrap_or("0"));
        Ok(cents as f64 / 100.0)
    }
}
