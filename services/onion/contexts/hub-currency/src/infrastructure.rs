use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{NaiveDateTime, Timelike};
use sqlx::mysql::MySqlPool;

use crate::application::Store;
use crate::domain::{
    canonical, AcceptedCurrency, CurrencyError, ExchangeRate, RateChange, SOURCE_MANUAL,
    SOURCE_MANUAL_CLEARED,
};

const DEADLOCK_ATTEMPTS: u32 = 5;
const MYSQL_DEADLOCK: u16 = 1213;

#[derive(Clone)]
pub struct SqlxCurrencyRepository {
    pool: MySqlPool,
}

impl SqlxCurrencyRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn base_currency_on(
        &self,
        connection: &mut sqlx::MySqlConnection,
        business_id: i64,
    ) -> Result<String, CurrencyError> {
        sqlx::query_scalar::<_, String>(
            "SELECT COALESCE(NULLIF(UPPER(TRIM(currency)), ''), 'USD') \
             FROM businesses WHERE id = ? AND is_active = TRUE LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(connection)
        .await?
        .ok_or_else(|| CurrencyError::Other("sql: no rows in result set".to_string()))
    }
}

impl From<sqlx::Error> for CurrencyError {
    fn from(error: sqlx::Error) -> Self {
        Self::Other(error.to_string())
    }
}

enum LockedError {
    Sql(sqlx::Error),
    Currency(CurrencyError),
}

impl From<sqlx::Error> for LockedError {
    fn from(error: sqlx::Error) -> Self {
        Self::Sql(error)
    }
}

#[derive(Clone, Copy)]
enum LockedOp<'a> {
    SetManual { rate: &'a str },
    ClearManual,
    Remove,
}

fn is_deadlock(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error
            .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
            .is_some_and(|mysql_error| mysql_error.number() == MYSQL_DEADLOCK),
        _ => false,
    }
}

fn now_truncated() -> NaiveDateTime {
    let now = chrono::Utc::now().naive_utc();
    now.with_nanosecond(0).unwrap_or(now)
}

fn canonical_optional(value: Option<String>) -> String {
    value.map(|value| canonical(&value)).unwrap_or_default()
}

async fn log_change(
    connection: &mut sqlx::MySqlConnection,
    business_id: i64,
    code: &str,
    previous: &str,
    rate: &str,
    source: &str,
    user_id: i64,
    at: NaiveDateTime,
) -> Result<(), sqlx::Error> {
    let previous = if previous.is_empty() {
        None
    } else {
        Some(previous)
    };
    let rate = if rate.is_empty() { None } else { Some(rate) };
    let changed_by = if user_id > 0 { Some(user_id) } else { None };
    sqlx::query(
        "INSERT INTO business_exchange_rate_changes \
         (business_id, code, previous_rate, rate, source, changed_by, changed_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(business_id)
    .bind(code)
    .bind(previous)
    .bind(rate)
    .bind(source)
    .bind(changed_by)
    .bind(at)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

#[async_trait]
impl Store for SqlxCurrencyRepository {
    async fn rate_gap_percent(&self, business_id: i64) -> Result<Option<String>, CurrencyError> {
        Ok(sqlx::query_scalar(
            "SELECT CAST(register_rate_gap_percent AS CHAR) FROM business_currency_settings \
             WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn save_rate_gap_percent(
        &self,
        business_id: i64,
        user_id: i64,
        percent: &str,
    ) -> Result<(), CurrencyError> {
        sqlx::query(
            "INSERT INTO business_currency_settings (business_id, register_rate_gap_percent, updated_by) \
             VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE register_rate_gap_percent = ?, updated_by = ?",
        )
        .bind(business_id)
        .bind(percent)
        .bind(user_id)
        .bind(percent)
        .bind(user_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn base_currency(&self, business_id: i64) -> Result<String, CurrencyError> {
        self.base_currency_on(&mut *self.pool.acquire().await?, business_id)
            .await
    }

    async fn list(&self, business_id: i64) -> Result<Vec<AcceptedCurrency>, CurrencyError> {
        let rows = sqlx::query_as::<_, (String, i64)>(
            "SELECT CAST(code AS CHAR), CAST(minor_units AS SIGNED) \
             FROM business_currencies \
             WHERE business_id = ? AND removed_at IS NULL \
             ORDER BY position, id LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(code, minor_units)| AcceptedCurrency {
                code,
                minor_units: minor_units as i32,
                is_base: false,
            })
            .collect())
    }

    async fn accept(
        &self,
        business_id: i64,
        user_id: i64,
        currency: AcceptedCurrency,
    ) -> Result<AcceptedCurrency, CurrencyError> {
        let mut tx = self.pool.begin().await?;
        let next_position = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COALESCE(MAX(position), 0) + 1 AS SIGNED) \
             FROM business_currencies WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_one(&mut *tx)
        .await?;
        let created_by = if user_id > 0 { Some(user_id) } else { None };
        sqlx::query(
            "INSERT INTO business_currencies (business_id, code, minor_units, position, created_by) \
             VALUES (?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               position = IF(removed_at IS NULL, position, VALUES(position)), \
               minor_units = IF(removed_at IS NULL, minor_units, VALUES(minor_units)), \
               removed_at = NULL",
        )
        .bind(business_id)
        .bind(&currency.code)
        .bind(currency.minor_units)
        .bind(next_position)
        .bind(created_by)
        .execute(&mut *tx)
        .await?;
        let row = sqlx::query_as::<_, (String, i64)>(
            "SELECT CAST(code AS CHAR), CAST(minor_units AS SIGNED) \
             FROM business_currencies \
             WHERE business_id = ? AND code = ? AND removed_at IS NULL",
        )
        .bind(business_id)
        .bind(&currency.code)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(AcceptedCurrency {
            code: row.0,
            minor_units: row.1 as i32,
            is_base: false,
        })
    }

    async fn remove(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
    ) -> Result<(), CurrencyError> {
        let existing = sqlx::query_as::<_, (String, i64)>(
            "SELECT CAST(code AS CHAR), CAST(minor_units AS SIGNED) \
             FROM business_currencies \
             WHERE business_id = ? AND code = ? AND removed_at IS NULL",
        )
        .bind(business_id)
        .bind(code)
        .fetch_optional(&self.pool)
        .await?;
        if existing.is_none() {
            return Err(CurrencyError::NotAccepted);
        }
        self.locked_write(business_id, user_id, code, LockedOp::Remove)
            .await?;
        Ok(())
    }

    async fn rates(
        &self,
        business_id: i64,
    ) -> Result<HashMap<String, ExchangeRate>, CurrencyError> {
        let rows = sqlx::query_as::<
            _,
            (
                String,
                Option<String>,
                Option<NaiveDateTime>,
                Option<String>,
                Option<NaiveDateTime>,
            ),
        >(
            "SELECT CAST(code AS CHAR), CAST(auto_rate AS CHAR), auto_rate_at, \
                    CAST(manual_rate AS CHAR), manual_rate_at \
             FROM business_exchange_rates WHERE business_id = ? LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = HashMap::with_capacity(rows.len());
        for (code, auto_rate, auto_rate_at, manual_rate, manual_rate_at) in rows {
            out.insert(
                code.clone(),
                ExchangeRate {
                    code,
                    minor_units: 0,
                    auto_rate: canonical_optional(auto_rate),
                    auto_rate_at,
                    manual_rate: canonical_optional(manual_rate),
                    manual_rate_at,
                },
            );
        }
        Ok(out)
    }

    async fn set_manual_rate(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
        rate: &str,
    ) -> Result<ExchangeRate, CurrencyError> {
        self.locked_write(business_id, user_id, code, LockedOp::SetManual { rate })
            .await
    }

    async fn clear_manual_rate(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
    ) -> Result<ExchangeRate, CurrencyError> {
        self.locked_write(business_id, user_id, code, LockedOp::ClearManual)
            .await
    }

    async fn rate_changes(
        &self,
        business_id: i64,
        code: &str,
        before_id: i64,
        limit: i64,
    ) -> Result<Vec<RateChange>, CurrencyError> {
        let before_id = if before_id <= 0 { i64::MAX } else { before_id };
        let rows = sqlx::query_as::<
            _,
            (
                i64,
                Option<String>,
                Option<String>,
                String,
                Option<i64>,
                NaiveDateTime,
            ),
        >(
            "SELECT CAST(id AS SIGNED), CAST(previous_rate AS CHAR), CAST(rate AS CHAR), \
                    CAST(source AS CHAR), changed_by, changed_at \
             FROM business_exchange_rate_changes \
             WHERE business_id = ? AND code = ? AND id < ? \
             ORDER BY id DESC LIMIT ?",
        )
        .bind(business_id)
        .bind(code)
        .bind(before_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, previous_rate, rate, source, changed_by, changed_at)| RateChange {
                    id,
                    previous_rate: canonical_optional(previous_rate),
                    rate: canonical_optional(rate),
                    source,
                    changed_by: changed_by.unwrap_or(0),
                    changed_at,
                },
            )
            .collect())
    }
}

impl SqlxCurrencyRepository {
    async fn ensure_exchange_rate(
        &self,
        business_id: i64,
        code: &str,
    ) -> Result<(), CurrencyError> {
        let mut last_error: Option<sqlx::Error> = None;
        for attempt in 0..DEADLOCK_ATTEMPTS {
            match sqlx::query(
                "INSERT INTO business_exchange_rates (business_id, code) \
                 VALUES (?, ?) ON DUPLICATE KEY UPDATE id = id",
            )
            .bind(business_id)
            .bind(code)
            .execute(&self.pool)
            .await
            {
                Ok(_) => return Ok(()),
                Err(error) if is_deadlock(&error) => {
                    tokio::time::sleep(Duration::from_millis(u64::from(attempt + 1) * 5)).await;
                    last_error = Some(error);
                }
                Err(error) => return Err(CurrencyError::from(error)),
            }
        }
        Err(last_error
            .map(CurrencyError::from)
            .unwrap_or_else(|| CurrencyError::Other("deadlock retry exhausted".to_string())))
    }

    async fn locked_write(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
        op: LockedOp<'_>,
    ) -> Result<ExchangeRate, CurrencyError> {
        self.ensure_exchange_rate(business_id, code).await?;
        let mut last_error: Option<sqlx::Error> = None;
        for attempt in 0..DEADLOCK_ATTEMPTS {
            match self.locked_write_once(business_id, user_id, code, op).await {
                Ok(rate) => return Ok(rate),
                Err(LockedError::Currency(error)) => return Err(error),
                Err(LockedError::Sql(error)) if is_deadlock(&error) => {
                    tokio::time::sleep(Duration::from_millis(u64::from(attempt + 1) * 5)).await;
                    last_error = Some(error);
                }
                Err(LockedError::Sql(error)) => return Err(CurrencyError::from(error)),
            }
        }
        Err(last_error
            .map(CurrencyError::from)
            .unwrap_or_else(|| CurrencyError::Other("deadlock retry exhausted".to_string())))
    }

    async fn locked_write_once(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
        op: LockedOp<'_>,
    ) -> Result<ExchangeRate, LockedError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as::<
            _,
            (
                String,
                Option<String>,
                Option<NaiveDateTime>,
                Option<String>,
                Option<NaiveDateTime>,
            ),
        >(
            "SELECT CAST(code AS CHAR), CAST(auto_rate AS CHAR), auto_rate_at, \
                    CAST(manual_rate AS CHAR), manual_rate_at \
             FROM business_exchange_rates \
             WHERE business_id = ? AND code = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(code)
        .fetch_one(&mut *tx)
        .await?;
        let before = ExchangeRate {
            code: row.0,
            minor_units: 0,
            auto_rate: canonical_optional(row.1),
            auto_rate_at: row.2,
            manual_rate: canonical_optional(row.3),
            manual_rate_at: row.4,
        };
        let accepted = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(removed_at IS NULL AS SIGNED) AS accepted \
             FROM business_currencies \
             WHERE business_id = ? AND code = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(code)
        .fetch_optional(&mut *tx)
        .await?;
        if accepted != Some(1) {
            return Err(LockedError::Currency(CurrencyError::NotAccepted));
        }
        let at = now_truncated();
        let out = match op {
            LockedOp::SetManual { rate } => {
                let (previous, source, _) = before.in_use();
                if source == SOURCE_MANUAL && previous == rate {
                    before
                } else {
                    let previous = previous.to_string();
                    let manual_rate_by = if user_id > 0 { Some(user_id) } else { None };
                    sqlx::query(
                        "UPDATE business_exchange_rates \
                         SET manual_rate = ?, manual_rate_by = ?, manual_rate_at = ? \
                         WHERE business_id = ? AND code = ?",
                    )
                    .bind(rate)
                    .bind(manual_rate_by)
                    .bind(at)
                    .bind(business_id)
                    .bind(code)
                    .execute(&mut *tx)
                    .await?;
                    log_change(
                        &mut *tx,
                        business_id,
                        code,
                        &previous,
                        rate,
                        SOURCE_MANUAL,
                        user_id,
                        at,
                    )
                    .await?;
                    let mut out = before;
                    out.manual_rate = rate.to_string();
                    out.manual_rate_at = Some(at);
                    out
                }
            }
            LockedOp::ClearManual => {
                if before.manual_rate.is_empty() {
                    return Err(LockedError::Currency(CurrencyError::NoOverride));
                }
                sqlx::query(
                    "UPDATE business_exchange_rates \
                     SET manual_rate = NULL, manual_rate_by = NULL, manual_rate_at = NULL \
                     WHERE business_id = ? AND code = ? AND manual_rate IS NOT NULL",
                )
                .bind(business_id)
                .bind(code)
                .execute(&mut *tx)
                .await?;
                log_change(
                    &mut *tx,
                    business_id,
                    code,
                    &before.manual_rate,
                    &before.auto_rate,
                    SOURCE_MANUAL_CLEARED,
                    user_id,
                    at,
                )
                .await?;
                let mut out = before;
                out.manual_rate.clear();
                out.manual_rate_at = None;
                out
            }
            LockedOp::Remove => {
                let result = sqlx::query(
                    "UPDATE business_currencies \
                     SET removed_at = CURRENT_TIMESTAMP \
                     WHERE business_id = ? AND code = ? AND removed_at IS NULL",
                )
                .bind(business_id)
                .bind(code)
                .execute(&mut *tx)
                .await?;
                if result.rows_affected() == 0 {
                    return Err(LockedError::Currency(CurrencyError::NotAccepted));
                }
                if !before.manual_rate.is_empty() {
                    log_change(
                        &mut *tx,
                        business_id,
                        code,
                        &before.manual_rate,
                        "",
                        SOURCE_MANUAL_CLEARED,
                        user_id,
                        at,
                    )
                    .await?;
                }
                sqlx::query(
                    "UPDATE business_exchange_rates \
                     SET auto_rate = NULL, auto_rate_at = NULL, \
                         manual_rate = NULL, manual_rate_by = NULL, manual_rate_at = NULL \
                     WHERE business_id = ? AND code = ?",
                )
                .bind(business_id)
                .bind(code)
                .execute(&mut *tx)
                .await?;
                ExchangeRate::default()
            }
        };
        tx.commit().await?;
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod settings_tests {
    use super::*;
    pub async fn fixture() -> MySqlPool {
        sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::Executor::execute(
                        conn,
                        "CREATE TEMPORARY TABLE fixture LIKE business_currency_settings;
                         ALTER TABLE fixture RENAME TO business_currency_settings",
                    )
                    .await?;
                    Ok(())
                })
            })
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap()
    }

    pub async fn saved_settings(pool: &MySqlPool, business_id: i64) -> (String, i64) {
        sqlx::query_as(
            "SELECT CAST(register_rate_gap_percent AS CHAR), updated_by \
             FROM business_currency_settings WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }
}
