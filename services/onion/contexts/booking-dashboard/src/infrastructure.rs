use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;

use crate::application::DashboardRepository;
use crate::domain::DashboardTotals;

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
    async fn totals(
        &self,
        business_id: i64,
        start_of_month: NaiveDateTime,
        start_of_day: NaiveDateTime,
        end_of_day: NaiveDateTime,
    ) -> Result<DashboardTotals, String> {
        // Today and everything after it fall inside "since the start of the month".
        let (today, upcoming, month, month_cancelled, revenue) =
            sqlx::query_as::<_, (i64, i64, i64, i64, String)>(
                "SELECT CAST(COUNT(CASE WHEN ba.start_time >= ? AND ba.start_time < ? THEN 1 END) AS SIGNED), \
                        CAST(COUNT(CASE WHEN ba.start_time >= ? \
                              AND ba.status IN ('pending', 'confirmed') THEN 1 END) AS SIGNED), \
                        CAST(COUNT(*) AS SIGNED), \
                        CAST(COUNT(CASE WHEN ba.status = 'cancelled' THEN 1 END) AS SIGNED), \
                        CAST(COALESCE(SUM(bs.price), 0) AS CHAR) \
                 FROM booking_appointments ba \
                 LEFT JOIN booking_services bs ON bs.id = ba.service_id \
                       AND ba.status IN ('completed', 'confirmed') \
                 WHERE ba.business_id = ? AND ba.start_time >= ?",
            )
            .bind(start_of_day)
            .bind(end_of_day)
            .bind(end_of_day)
            .bind(business_id)
            .bind(start_of_month)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(DashboardTotals {
            today,
            upcoming,
            month,
            month_cancelled,
            month_revenue: parse_money_cents(&revenue) as f64 / 100.0,
        })
    }
}

#[cfg(test)]
mod totals_tests;
