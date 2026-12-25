use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{Datelike, Duration as ChronoDuration, NaiveDate, NaiveDateTime, Utc};
use serde_json::Value;
use sqlx::mysql::{MySqlConnection, MySqlPool};
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::ConsoleRepository;
use crate::domain::{
    is_allowed_resource_table, is_sensitive_resource_column, is_writable_column, AddonCatalogRow,
    AddonGrantRow, AddonGrantScopeRow, AiCacheEventRow, BusinessRef, BusinessRow, ConsoleError,
    CreateBusinessOwnerParams, CreateBusinessOwnerRow, DeletedUser, GrantRow, PlanRegionPriceRow,
    PlanRow, ResourceColumnRow, ResourceRowsResult, ResourceTableRow, StatsRow, SubscriptionRow,
    SubscriptionWriteParams, UserRow,
};

const USER_ERASURE_STATEMENTS: &[&str] = &[
    "UPDATE businesses SET is_active = FALSE WHERE owner_id = ? AND COALESCE(is_active, TRUE) = TRUE",
    "UPDATE subscriptions SET status = 'cancelled' WHERE business_id IN (SELECT id FROM businesses WHERE owner_id = ?) AND status IN ('active', 'trial', 'past_due')",
    "UPDATE manual_access_grants SET revoked_at = NOW() WHERE business_id IN (SELECT id FROM businesses WHERE owner_id = ?) AND revoked_at IS NULL",
    "UPDATE manual_addon_grants SET revoked_at = NOW() WHERE business_id IN (SELECT id FROM businesses WHERE owner_id = ?) AND revoked_at IS NULL",
    "DELETE scope FROM authorization_role_assignment_scopes scope JOIN authorization_role_assignments assignment ON assignment.id = scope.assignment_id WHERE assignment.user_id = ?",
    "DELETE FROM authorization_role_assignments WHERE user_id = ?",
    "DELETE FROM authorization_license_assignments WHERE user_id = ?",
    "DELETE FROM authorization_business_members WHERE user_id = ?",
    "DELETE FROM user_group_members WHERE user_id = ?",
    "DELETE FROM vox_user_permission_groups WHERE user_id = ?",
    "DELETE FROM user_sessions WHERE user_id = ?",
    "DELETE FROM oauth_tokens WHERE user_id = ?",
    "DELETE FROM oauth_auth_codes WHERE user_id = ?",
    "DELETE FROM user_mfa_enrollments WHERE user_id = ?",
    "DELETE FROM user_email_verification_tokens WHERE user_id = ?",
    "DELETE FROM user_provisioning_states WHERE user_id = ?",
    "DELETE FROM access_requests WHERE user_id = ?",
    "DELETE FROM invite_tokens WHERE user_id = ?",
    "DELETE FROM login_history WHERE user_id = ?",
    "DELETE FROM users WHERE id = ?",
];

fn db_error(error: impl std::fmt::Display) -> ConsoleError {
    ConsoleError::Other(error.to_string())
}

fn quote_identifier(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn go_json_string(value: &Value) -> Result<String, ConsoleError> {
    let raw = serde_json::to_string(value).map_err(db_error)?;
    let mut escaped = String::with_capacity(raw.len());
    for character in raw.chars() {
        match character {
            '<' => escaped.push_str("\\u003c"),
            '>' => escaped.push_str("\\u003e"),
            '&' => escaped.push_str("\\u0026"),
            '\u{2028}' => escaped.push_str("\\u2028"),
            '\u{2029}' => escaped.push_str("\\u2029"),
            other => escaped.push(other),
        }
    }
    Ok(escaped)
}

fn format_go_number(value: f64) -> String {
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }
    let abs = value.abs();
    if !(1e-6..1e21).contains(&abs) {
        let formatted = format!("{value:e}");
        let (mantissa, exponent) = formatted
            .split_once('e')
            .unwrap_or((formatted.as_str(), "0"));
        let exponent_value: i32 = exponent.parse().unwrap_or(0);
        return format!("{mantissa}e{exponent_value:+}");
    }
    format!("{value}")
}

fn value_to_db(value: &Value) -> Result<Option<String>, ConsoleError> {
    match value {
        Value::Null => Ok(None),
        Value::Bool(value) => Ok(Some(if *value { "1" } else { "0" }.to_string())),
        Value::String(value) => Ok(Some(value.clone())),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                Ok(Some(value.to_string()))
            } else if let Some(value) = number.as_u64() {
                Ok(Some(value.to_string()))
            } else if let Some(value) = number.as_f64() {
                Ok(Some(format_go_number(value)))
            } else {
                Ok(Some(number.to_string()))
            }
        }
        Value::Array(_) | Value::Object(_) => Ok(Some(go_json_string(value)?)),
    }
}

fn map_user_row(row: &sqlx::mysql::MySqlRow) -> Result<UserRow, ConsoleError> {
    Ok(UserRow {
        id: row.try_get::<i64, _>(0).map_err(db_error)?,
        email: row.try_get::<String, _>(1).map_err(db_error)?,
        full_name: row.try_get::<Option<String>, _>(2).map_err(db_error)?,
        business_id: row.try_get::<Option<i64>, _>(3).map_err(db_error)?,
        is_console_admin: row.try_get::<i64, _>(4).map_err(db_error)? != 0,
        is_banned: row.try_get::<i64, _>(5).map_err(db_error)? != 0,
        ban_reason: row.try_get::<Option<String>, _>(6).map_err(db_error)?,
        banned_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(db_error)?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(db_error)?,
    })
}

fn map_business_row(row: &sqlx::mysql::MySqlRow) -> Result<BusinessRow, ConsoleError> {
    Ok(BusinessRow {
        id: row.try_get::<i64, _>(0).map_err(db_error)?,
        name: row.try_get::<String, _>(1).map_err(db_error)?,
        owner_id: row.try_get::<i64, _>(2).map_err(db_error)?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(3)
            .map_err(db_error)?,
    })
}

fn map_subscription_row(row: &sqlx::mysql::MySqlRow) -> Result<SubscriptionRow, ConsoleError> {
    Ok(SubscriptionRow {
        id: row.try_get::<i64, _>(0).map_err(db_error)?,
        business_id: row.try_get::<i64, _>(1).map_err(db_error)?,
        business_name: row.try_get::<Option<String>, _>(2).map_err(db_error)?,
        owner_id: row.try_get::<i64, _>(3).map_err(db_error)?,
        owner_name: row.try_get::<Option<String>, _>(4).map_err(db_error)?,
        owner_email: row.try_get::<Option<String>, _>(5).map_err(db_error)?,
        plan_id: row.try_get::<i64, _>(6).map_err(db_error)?,
        plan_name: row.try_get::<String, _>(7).map_err(db_error)?,
        status: row.try_get::<String, _>(8).map_err(db_error)?,
        seat_count: row.try_get::<i64, _>(9).map_err(db_error)?,
        trial_ends_at: row
            .try_get::<Option<NaiveDateTime>, _>(10)
            .map_err(db_error)?,
        next_billing_date: row
            .try_get::<Option<NaiveDateTime>, _>(11)
            .map_err(db_error)?,
        current_period_ends_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(db_error)?,
        paddle_subscription_id: row.try_get::<Option<String>, _>(13).map_err(db_error)?,
        paddle_customer_id: row.try_get::<Option<String>, _>(14).map_err(db_error)?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(15)
            .map_err(db_error)?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(16)
            .map_err(db_error)?,
        active_seat_count: 0,
        included_seat_count: 0,
        billable_seat_count: 0,
    })
}

fn map_plan_row(row: &sqlx::mysql::MySqlRow) -> Result<PlanRow, ConsoleError> {
    Ok(PlanRow {
        id: row.try_get::<i64, _>(0).map_err(db_error)?,
        name: row.try_get::<String, _>(1).map_err(db_error)?,
        slug: row.try_get::<String, _>(2).map_err(db_error)?,
        price_per_seat_cents: row.try_get::<i64, _>(3).map_err(db_error)?,
        annual_price_per_seat_cents: row.try_get::<i64, _>(4).map_err(db_error)?,
        trial_days: row.try_get::<i64, _>(5).map_err(db_error)?,
        max_seats: row.try_get::<Option<i64>, _>(6).map_err(db_error)?,
        max_locations: row.try_get::<Option<i64>, _>(7).map_err(db_error)?,
        is_active: row.try_get::<i64, _>(8).map_err(db_error)? != 0,
        is_solo: row.try_get::<i64, _>(9).map_err(db_error)? != 0,
        is_featured: row.try_get::<i64, _>(10).map_err(db_error)? != 0,
        tier_order: row.try_get::<i64, _>(11).map_err(db_error)?,
        tagline: row.try_get::<String, _>(12).map_err(db_error)?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(db_error)?,
    })
}

fn map_grant_row(row: &sqlx::mysql::MySqlRow) -> Result<GrantRow, ConsoleError> {
    Ok(GrantRow {
        id: row.try_get::<i64, _>(0).map_err(db_error)?,
        business_id: row.try_get::<Option<i64>, _>(1).map_err(db_error)?,
        business_name: row.try_get::<Option<String>, _>(2).map_err(db_error)?,
        owner_id: row.try_get::<Option<i64>, _>(3).map_err(db_error)?,
        owner_name: row.try_get::<Option<String>, _>(4).map_err(db_error)?,
        owner_email: row.try_get::<Option<String>, _>(5).map_err(db_error)?,
        plan_id: row.try_get::<i64, _>(6).map_err(db_error)?,
        plan_name: row.try_get::<String, _>(7).map_err(db_error)?,
        granted_by: row.try_get::<i64, _>(8).map_err(db_error)?,
        granter_name: row.try_get::<Option<String>, _>(9).map_err(db_error)?,
        note: row.try_get::<Option<String>, _>(10).map_err(db_error)?,
        expires_at: row
            .try_get::<Option<NaiveDateTime>, _>(11)
            .map_err(db_error)?,
        revoked_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(db_error)?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(db_error)?,
        active_seat_count: 0,
        included_seat_limit: crate::domain::FREE_INCLUDED_SEAT_LIMIT,
    })
}

fn map_addon_grant_row(row: &sqlx::mysql::MySqlRow) -> Result<AddonGrantRow, ConsoleError> {
    Ok(AddonGrantRow {
        id: row.try_get::<i64, _>(0).map_err(db_error)?,
        business_id: row.try_get::<i64, _>(1).map_err(db_error)?,
        business_name: row.try_get::<Option<String>, _>(2).map_err(db_error)?,
        owner_id: row.try_get::<Option<i64>, _>(3).map_err(db_error)?,
        owner_name: row.try_get::<Option<String>, _>(4).map_err(db_error)?,
        owner_email: row.try_get::<Option<String>, _>(5).map_err(db_error)?,
        addon_id: row.try_get::<String, _>(6).map_err(db_error)?,
        addon_name: row.try_get::<String, _>(7).map_err(db_error)?,
        addon_price: row.try_get::<Option<String>, _>(8).map_err(db_error)?,
        granted_by: row.try_get::<i64, _>(9).map_err(db_error)?,
        granter_name: row.try_get::<Option<String>, _>(10).map_err(db_error)?,
        note: row.try_get::<Option<String>, _>(11).map_err(db_error)?,
        expires_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(db_error)?,
        revoked_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(db_error)?,
        enabled_by_grant: row.try_get::<i64, _>(14).map_err(db_error)? != 0,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(15)
            .map_err(db_error)?,
    })
}

#[derive(Clone)]
pub struct SqlxConsoleRepository {
    pool: MySqlPool,
}

impl SqlxConsoleRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    async fn describe_resource_table_inner(
        &self,
        table: &str,
    ) -> Result<(Vec<ResourceColumnRow>, String), ConsoleError> {
        if !is_allowed_resource_table(table) {
            return Err(ConsoleError::ResourceNotAllowed(table.to_string()));
        }
        let rows = sqlx::query(
            // MySQL 8 returns some of these columns as binary, which does not read as text.
            "SELECT CAST(column_name AS CHAR), CAST(data_type AS CHAR), CAST(is_nullable AS CHAR), \
                    CAST(column_key AS CHAR), CAST(column_default AS CHAR), CAST(extra AS CHAR), \
                    CAST(column_comment AS CHAR) \
             FROM information_schema.columns \
             WHERE table_schema = DATABASE() AND table_name = ? \
             ORDER BY ordinal_position ASC",
        )
        .bind(table)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut columns = Vec::new();
        for row in &rows {
            let nullable: String = row.try_get(2).map_err(db_error)?;
            let key: String = row.try_get(3).map_err(db_error)?;
            let extra: Option<String> = row.try_get(5).map_err(db_error)?;
            let comment: Option<String> = row.try_get(6).map_err(db_error)?;
            columns.push(ResourceColumnRow {
                name: row.try_get::<String, _>(0).map_err(db_error)?,
                data_type: row.try_get::<String, _>(1).map_err(db_error)?,
                is_nullable: nullable == "YES",
                is_primary: key == "PRI",
                default: row.try_get::<Option<String>, _>(4).map_err(db_error)?,
                extra: extra.unwrap_or_default(),
                comment,
            });
        }
        columns.retain(|column| !is_sensitive_resource_column(&column.name));
        if columns.is_empty() {
            return Err(ConsoleError::NoRows);
        }
        let primary_key = columns
            .iter()
            .find(|column| column.is_primary)
            .map(|column| column.name.clone())
            .unwrap_or_default();
        Ok((columns, primary_key))
    }

    async fn count_active_seats_inner(&self, business_id: i64) -> Result<i64, ConsoleError> {
        let row = sqlx::query(
            "SELECT COUNT(DISTINCT user_id) FROM ( \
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
        .map_err(db_error)?;
        let count: i64 = row.try_get(0).map_err(db_error)?;
        Ok(count.max(1))
    }

    async fn decorate_subscription(
        &self,
        mut subscription: SubscriptionRow,
    ) -> Result<SubscriptionRow, ConsoleError> {
        let active = self
            .count_active_seats_inner(subscription.business_id)
            .await?;
        subscription.active_seat_count = active;
        subscription.included_seat_count = active.min(10);
        subscription.billable_seat_count = active - subscription.included_seat_count;
        Ok(subscription)
    }

    async fn check_user_deletable_on(
        conn: &mut MySqlConnection,
        id: i64,
        owned_query: &'static str,
    ) -> Result<Vec<BusinessRef>, ConsoleError> {
        let billed_row = sqlx::query(
            "SELECT COUNT(*) FROM subscriptions \
             WHERE business_id IN (SELECT id FROM businesses WHERE owner_id = ?) \
               AND status IN ('active', 'trial', 'past_due') \
               AND COALESCE(paddle_subscription_id, '') <> ''",
        )
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db_error)?;
        let billed: i64 = billed_row.try_get(0).map_err(db_error)?;
        if billed > 0 {
            return Err(ConsoleError::UserHasBilledPlan);
        }
        let owned_rows = sqlx::query(owned_query)
            .bind(id)
            .fetch_all(&mut *conn)
            .await
            .map_err(db_error)?;
        let mut owned = Vec::with_capacity(owned_rows.len());
        for row in &owned_rows {
            owned.push(BusinessRef {
                id: row.try_get::<i64, _>(0).map_err(db_error)?,
                name: row.try_get::<String, _>(1).map_err(db_error)?,
            });
        }
        let in_use_rows = sqlx::query(
            "SELECT b.id, b.name FROM businesses b \
             WHERE b.owner_id = ? AND COALESCE(b.is_active, TRUE) = TRUE \
               AND EXISTS ( \
                 SELECT 1 FROM authorization_business_members m \
                 WHERE m.business_id = b.id AND m.user_id <> b.owner_id \
                   AND m.status IN ('active', 'suspended') \
               ) \
             ORDER BY b.id",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db_error)?;
        if !in_use_rows.is_empty() {
            let mut in_use = Vec::with_capacity(in_use_rows.len());
            for row in &in_use_rows {
                in_use.push(BusinessRef {
                    id: row.try_get::<i64, _>(0).map_err(db_error)?,
                    name: row.try_get::<String, _>(1).map_err(db_error)?,
                });
            }
            return Err(ConsoleError::OwnedBusinessesInUse(in_use));
        }
        Ok(owned)
    }

    async fn upsert_subscription_on<'e, E>(
        executor: E,
        params: &SubscriptionWriteParams,
    ) -> Result<(), ConsoleError>
    where
        E: sqlx::Executor<'e, Database = MySql>,
    {
        let next_billing_date = params.next_billing_date.map(|value| value.date());
        sqlx::query(
            "INSERT INTO subscriptions ( \
                business_id, plan_id, status, seat_count, trial_ends_at, next_billing_date, \
                current_period_ends_at, paddle_subscription_id, paddle_customer_id \
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                plan_id = VALUES(plan_id), \
                status = VALUES(status), \
                seat_count = VALUES(seat_count), \
                trial_ends_at = VALUES(trial_ends_at), \
                next_billing_date = VALUES(next_billing_date), \
                current_period_ends_at = VALUES(current_period_ends_at), \
                paddle_subscription_id = VALUES(paddle_subscription_id), \
                paddle_customer_id = VALUES(paddle_customer_id), \
                updated_at = NOW()",
        )
        .bind(params.business_id)
        .bind(params.plan_id)
        .bind(&params.status)
        .bind(params.seat_count)
        .bind(params.trial_ends_at)
        .bind(next_billing_date)
        .bind(params.current_period_ends_at)
        .bind(params.paddle_subscription_id.as_deref())
        .bind(params.paddle_customer_id.as_deref())
        .execute(executor)
        .await
        .map_err(db_error)?;
        Ok(())
    }
}

fn push_condition(q: &mut QueryBuilder<MySql>, first: &mut bool) {
    if *first {
        q.push(" WHERE ");
        *first = false;
    } else {
        q.push(" AND ");
    }
}

#[async_trait]
impl ConsoleRepository for SqlxConsoleRepository {
    async fn list_resource_tables(&self) -> Result<Vec<ResourceTableRow>, ConsoleError> {
        let rows = sqlx::query(
            "SELECT CAST(table_name AS CHAR), CAST(table_comment AS CHAR) \
             FROM information_schema.tables \
             WHERE table_schema = DATABASE() AND table_type = 'BASE TABLE' \
             ORDER BY table_name ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut tables = Vec::new();
        for row in &rows {
            let name: String = row.try_get(0).map_err(db_error)?;
            if !is_allowed_resource_table(&name) {
                continue;
            }
            let comment: Option<String> = row.try_get(1).map_err(db_error)?;
            tables.push(ResourceTableRow { name, comment });
        }
        Ok(tables)
    }

    async fn describe_resource_table(
        &self,
        table: &str,
    ) -> Result<(Vec<ResourceColumnRow>, String), ConsoleError> {
        self.describe_resource_table_inner(table).await
    }

    async fn list_resource_rows(
        &self,
        table: &str,
        limit: i64,
        offset: i64,
    ) -> Result<ResourceRowsResult, ConsoleError> {
        let (columns, primary_key) = self.describe_resource_table_inner(table).await?;
        let limit = if limit <= 0 || limit > 200 { 50 } else { limit };
        let offset = if offset < 0 { 0 } else { offset };
        let quoted_table = quote_identifier(table);
        let count_sql = format!("SELECT COUNT(*) FROM {quoted_table}");
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql.as_str()))
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?;
        let selected = columns
            .iter()
            .map(|column| format!("CAST({} AS CHAR)", quote_identifier(&column.name)))
            .collect::<Vec<_>>()
            .join(", ");
        let order_column = if primary_key.is_empty() {
            columns
                .first()
                .map(|column| column.name.clone())
                .unwrap_or_default()
        } else {
            primary_key.clone()
        };
        let query = format!(
            "SELECT {selected} FROM {quoted_table} ORDER BY {} DESC LIMIT ? OFFSET ?",
            quote_identifier(&order_column)
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        let mut result_rows = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut values = BTreeMap::new();
            for (index, column) in columns.iter().enumerate() {
                let value: Option<String> = row.try_get(index).map_err(db_error)?;
                values.insert(column.name.clone(), value);
            }
            result_rows.push(values);
        }
        Ok(ResourceRowsResult {
            columns,
            primary_key,
            rows: result_rows,
            total,
        })
    }

    async fn get_resource_row(
        &self,
        table: &str,
        id: &str,
    ) -> Result<
        (
            BTreeMap<String, Option<String>>,
            Vec<ResourceColumnRow>,
            String,
        ),
        ConsoleError,
    > {
        let (columns, primary_key) = self.describe_resource_table_inner(table).await?;
        if primary_key.is_empty() {
            return Err(ConsoleError::Other(format!(
                "table {table} has no primary key"
            )));
        }
        let quoted_table = quote_identifier(table);
        let selected = columns
            .iter()
            .map(|column| format!("CAST({} AS CHAR)", quote_identifier(&column.name)))
            .collect::<Vec<_>>()
            .join(", ");
        let query = format!(
            "SELECT {selected} FROM {quoted_table} WHERE {} = ? LIMIT 1",
            quote_identifier(&primary_key)
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .ok_or(ConsoleError::NoRows)?;
        let mut values = BTreeMap::new();
        for (index, column) in columns.iter().enumerate() {
            let value: Option<String> = row.try_get(index).map_err(db_error)?;
            values.insert(column.name.clone(), value);
        }
        Ok((values, columns, primary_key))
    }

    async fn create_resource_row(
        &self,
        table: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<i64, ConsoleError> {
        let (columns, _) = self.describe_resource_table_inner(table).await?;
        let writable: std::collections::HashMap<&str, &ResourceColumnRow> = columns
            .iter()
            .filter(|column| is_writable_column(column))
            .map(|column| (column.name.as_str(), column))
            .collect();
        let mut insert_columns = Vec::new();
        let mut args = Vec::new();
        for (name, value) in values {
            if !writable.contains_key(name.as_str()) {
                continue;
            }
            let normalized = value_to_db(value)?;
            insert_columns.push(quote_identifier(name));
            args.push(normalized);
        }
        if insert_columns.is_empty() {
            return Err(ConsoleError::Other("no writable columns provided".into()));
        }
        let placeholders = vec!["?"; insert_columns.len()].join(", ");
        let query = format!(
            "INSERT INTO {} ({}) VALUES ({placeholders})",
            quote_identifier(table),
            insert_columns.join(", ")
        );
        let mut request = sqlx::query(sqlx::AssertSqlSafe(query.as_str()));
        for argument in args {
            request = request.bind(argument);
        }
        let result = request.execute(&self.pool).await.map_err(db_error)?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update_resource_row(
        &self,
        table: &str,
        id: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<(), ConsoleError> {
        let (columns, primary_key) = self.describe_resource_table_inner(table).await?;
        if primary_key.is_empty() {
            return Err(ConsoleError::Other(format!(
                "table {table} has no primary key"
            )));
        }
        let writable: std::collections::HashMap<&str, &ResourceColumnRow> = columns
            .iter()
            .filter(|column| is_writable_column(column))
            .map(|column| (column.name.as_str(), column))
            .collect();
        let mut sets = Vec::new();
        let mut args = Vec::new();
        for (name, value) in values {
            if !writable.contains_key(name.as_str()) {
                continue;
            }
            let normalized = value_to_db(value)?;
            sets.push(format!("{} = ?", quote_identifier(name)));
            args.push(normalized);
        }
        if sets.is_empty() {
            return Err(ConsoleError::Other("no writable columns provided".into()));
        }
        let query = format!(
            "UPDATE {} SET {} WHERE {} = ?",
            quote_identifier(table),
            sets.join(", "),
            quote_identifier(&primary_key)
        );
        let mut request = sqlx::query(sqlx::AssertSqlSafe(query.as_str()));
        for argument in args {
            request = request.bind(argument);
        }
        request
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn delete_resource_row(&self, table: &str, id: &str) -> Result<(), ConsoleError> {
        let (_, primary_key) = self.describe_resource_table_inner(table).await?;
        if primary_key.is_empty() {
            return Err(ConsoleError::Other(format!(
                "table {table} has no primary key"
            )));
        }
        let query = format!(
            "DELETE FROM {} WHERE {} = ?",
            quote_identifier(table),
            quote_identifier(&primary_key)
        );
        sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn list_users(
        &self,
        limit: i64,
        offset: i64,
        id: i64,
        email: &str,
        full_name: &str,
    ) -> Result<(Vec<UserRow>, i64), ConsoleError> {
        let mut count_query = QueryBuilder::<MySql>::new("SELECT COUNT(*) FROM users");
        let mut list_query = QueryBuilder::<MySql>::new(
            "SELECT CAST(id AS SIGNED), email, full_name, CAST(business_id AS SIGNED), \
                    CAST(is_console_admin AS SIGNED), CAST(is_banned AS SIGNED), \
                    ban_reason, CAST(banned_at AS DATETIME) AS banned_at, CAST(created_at AS DATETIME) AS created_at FROM users",
        );
        let mut count_first = true;
        let mut list_first = true;
        for (query, is_count) in [
            (&mut count_query as &mut QueryBuilder<MySql>, true),
            (&mut list_query as &mut QueryBuilder<MySql>, false),
        ] {
            let mut first = if is_count { count_first } else { list_first };
            if id > 0 {
                push_condition(query, &mut first);
                query.push("id = ").push_bind(id);
            }
            if !email.is_empty() {
                push_condition(query, &mut first);
                query.push("email = ").push_bind(email);
            }
            if !full_name.is_empty() {
                push_condition(query, &mut first);
                query.push("full_name = ").push_bind(full_name);
            }
            if is_count {
                count_first = first;
            } else {
                list_first = first;
            }
        }
        let total: i64 = count_query
            .build()
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?
            .try_get(0)
            .map_err(db_error)?;
        list_query
            .push(" ORDER BY created_at DESC LIMIT ")
            .push_bind(limit)
            .push(" OFFSET ")
            .push_bind(offset);
        let rows = list_query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        let mut users = Vec::with_capacity(rows.len());
        for row in &rows {
            users.push(map_user_row(row)?);
        }
        Ok((users, total))
    }

    async fn get_user_by_id(&self, id: i64) -> Result<UserRow, ConsoleError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), email, full_name, CAST(business_id AS SIGNED), \
                    CAST(is_console_admin AS SIGNED), CAST(is_banned AS SIGNED), \
                    ban_reason, CAST(banned_at AS DATETIME) AS banned_at, CAST(created_at AS DATETIME) AS created_at \
             FROM users WHERE id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(ConsoleError::NoRows)?;
        map_user_row(&row)
    }

    async fn get_user_by_email(&self, email: &str) -> Result<UserRow, ConsoleError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), email, full_name, CAST(business_id AS SIGNED), \
                    CAST(is_console_admin AS SIGNED), CAST(is_banned AS SIGNED), \
                    ban_reason, CAST(banned_at AS DATETIME) AS banned_at, CAST(created_at AS DATETIME) AS created_at \
             FROM users WHERE email = ? ORDER BY email ASC LIMIT 1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(ConsoleError::NoRows)?;
        map_user_row(&row)
    }

    async fn create_user(
        &self,
        email: &str,
        password_hash: &str,
        full_name: &str,
        is_console_admin: bool,
    ) -> Result<i64, ConsoleError> {
        let result = sqlx::query(
            "INSERT INTO users (email, password_hash, full_name, is_console_admin) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(email)
        .bind(password_hash)
        .bind(full_name)
        .bind(is_console_admin)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update_user(&self, id: i64, full_name: &str, email: &str) -> Result<(), ConsoleError> {
        sqlx::query("UPDATE users SET full_name = ?, email = ?, updated_at = NOW() WHERE id = ?")
            .bind(full_name)
            .bind(email)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn ban_user(&self, id: i64, reason: &str) -> Result<(), ConsoleError> {
        sqlx::query(
            "UPDATE users SET is_banned = TRUE, ban_reason = ?, banned_at = NOW() WHERE id = ?",
        )
        .bind(reason)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn unban_user(&self, id: i64) -> Result<(), ConsoleError> {
        sqlx::query(
            "UPDATE users SET is_banned = FALSE, ban_reason = NULL, banned_at = NULL WHERE id = ?",
        )
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn set_console_admin(&self, id: i64, is_admin: bool) -> Result<(), ConsoleError> {
        sqlx::query("UPDATE users SET is_console_admin = ? WHERE id = ?")
            .bind(is_admin)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn check_user_deletable(&self, id: i64) -> Result<(), ConsoleError> {
        let mut conn = self.pool.acquire().await.map_err(db_error)?;
        let exists = sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db_error)?;
        if exists.is_none() {
            return Err(ConsoleError::NoRows);
        }
        Self::check_user_deletable_on(
            &mut *conn,
            id,
            "SELECT id, name FROM businesses \
             WHERE owner_id = ? AND COALESCE(is_active, TRUE) = TRUE ORDER BY id",
        )
        .await?;
        Ok(())
    }

    async fn erase_user_data(&self, module: &str, user_id: i64) -> Result<(), ConsoleError> {
        match module {
            "pos member locations" => {
                sqlx::query("DELETE FROM pos_member_locations WHERE user_id = ?")
                    .bind(user_id)
                    .execute(&self.pool)
                    .await
                    .map_err(db_error)?;
            }
            "pos users" => {
                sqlx::query("UPDATE pos_users SET is_active = FALSE WHERE user_id = ?")
                    .bind(user_id)
                    .execute(&self.pool)
                    .await
                    .map_err(db_error)?;
            }
            "flow" => {
                for statement in [
                    "DELETE FROM flow_workspace_members WHERE user_id = ?",
                    "DELETE FROM flow_project_members WHERE user_id = ?",
                    "DELETE FROM flow_notifications WHERE user_id = ?",
                    "DELETE FROM flow_user_settings WHERE user_id = ?",
                    "DELETE FROM flow_project_view_settings WHERE user_id = ?",
                    "DELETE FROM flow_task_focus_pins WHERE user_id = ?",
                ] {
                    sqlx::query(statement)
                        .bind(user_id)
                        .execute(&self.pool)
                        .await
                        .map_err(db_error)?;
                }
            }
            "hr employees" => {
                sqlx::query("UPDATE hr_employees SET user_id = NULL WHERE user_id = ?")
                    .bind(user_id)
                    .execute(&self.pool)
                    .await
                    .map_err(db_error)?;
            }
            "hr staff" => {
                sqlx::query("UPDATE hr_staff SET user_id = NULL WHERE user_id = ?")
                    .bind(user_id)
                    .execute(&self.pool)
                    .await
                    .map_err(db_error)?;
            }
            "notifications" => {
                sqlx::query("DELETE FROM hub_notifications WHERE user_id = ?")
                    .bind(user_id)
                    .execute(&self.pool)
                    .await
                    .map_err(db_error)?;
            }
            "caret" => {
                let Ok(id) = i32::try_from(user_id) else {
                    return Ok(());
                };
                for statement in [
                    "DELETE FROM caret_reply_feedback WHERE user_id = ?",
                    "DELETE FROM conversation_messages WHERE user_id = ?",
                    "DELETE FROM conversation_summaries WHERE user_id = ?",
                    "DELETE FROM chat_sessions WHERE user_id = ?",
                    "DELETE FROM user_memory WHERE user_id = ?",
                ] {
                    sqlx::query(statement)
                        .bind(id)
                        .execute(&self.pool)
                        .await
                        .map_err(db_error)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn delete_user(&self, id: i64) -> Result<DeletedUser, ConsoleError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let locked = sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE id = ? FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?;
        if locked.is_none() {
            return Err(ConsoleError::NoRows);
        }
        let owned = Self::check_user_deletable_on(
            &mut *tx,
            id,
            "SELECT id, name FROM businesses \
             WHERE owner_id = ? AND COALESCE(is_active, TRUE) = TRUE ORDER BY id FOR UPDATE",
        )
        .await?;
        let deleted = DeletedUser {
            deactivated_business_ids: owned.into_iter().map(|business| business.id).collect(),
            ..Default::default()
        };
        let member_rows = sqlx::query(
            "SELECT DISTINCT m.business_id FROM authorization_business_members m \
             JOIN businesses b ON b.id = m.business_id \
             WHERE m.user_id = ? AND b.owner_id <> m.user_id ORDER BY m.business_id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        let member_business_ids = member_rows
            .iter()
            .map(|row| row.try_get::<i64, _>(0).map_err(db_error))
            .collect::<Result<Vec<_>, _>>()?;
        let seat_rows = sqlx::query(
            "SELECT DISTINCT m.business_id FROM authorization_business_members m \
             JOIN businesses b ON b.id = m.business_id \
             WHERE m.user_id = ? AND m.status = 'active' AND b.owner_id <> m.user_id \
               AND COALESCE(b.is_active, TRUE) = TRUE ORDER BY m.business_id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        let seat_business_ids = seat_rows
            .iter()
            .map(|row| row.try_get::<i64, _>(0).map_err(db_error))
            .collect::<Result<Vec<_>, _>>()?;
        for &statement in USER_ERASURE_STATEMENTS {
            sqlx::query(statement)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        }
        tx.commit().await.map_err(db_error)?;
        Ok(DeletedUser {
            member_business_ids,
            seat_business_ids,
            ..deleted
        })
    }

    async fn record_seat_change(&self, business_id: i64) -> Result<(), ConsoleError> {
        let new_count = self.count_active_seats_inner(business_id).await?;
        let now = Utc::now();
        let yesterday = (now - ChronoDuration::days(1)).date_naive();
        let today = now.date_naive();
        let billing_month = NaiveDate::from_ymd_opt(now.year(), now.month(), 1)
            .ok_or_else(|| ConsoleError::Other("invalid billing month".into()))?;
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let row = sqlx::query(
            "SELECT CAST(s.id AS SIGNED), CAST(p.price_per_seat_cents AS SIGNED) \
             FROM subscriptions s JOIN plans p ON p.id = s.plan_id \
             WHERE s.business_id = ? FOR UPDATE",
        )
        .bind(business_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        .ok_or(ConsoleError::NoRows)?;
        let subscription_id: i64 = row.try_get(0).map_err(db_error)?;
        let price_per_seat_cents: i64 = row.try_get(1).map_err(db_error)?;
        sqlx::query(
            "UPDATE seat_periods SET period_end = ? \
             WHERE subscription_id = ? AND period_end IS NULL",
        )
        .bind(yesterday)
        .bind(subscription_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query(
            "INSERT INTO seat_periods \
                (subscription_id, business_id, seat_count, price_per_seat_cents, period_start, billing_month) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(subscription_id)
        .bind(business_id)
        .bind(new_count)
        .bind(price_per_seat_cents)
        .bind(today)
        .bind(billing_month)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query(
            "UPDATE subscriptions SET seat_count = ?, updated_at = CURRENT_TIMESTAMP WHERE business_id = ?",
        )
        .bind(new_count)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    async fn ensure_employee_for_user(
        &self,
        business_id: i64,
        user_id: i64,
        first_name: &str,
        last_name: &str,
        email: &str,
    ) -> Result<(), ConsoleError> {
        if business_id <= 0 || user_id <= 0 {
            return Err(ConsoleError::Other(
                "employee provisioning requires positive business and user IDs".into(),
            ));
        }
        let first_name = first_name.trim();
        let last_name = last_name.trim();
        let email = email.trim();
        sqlx::query(
            "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) \
             SELECT ?, ?, ?, ?, ?, ?, 'active' \
             WHERE NOT EXISTS (SELECT 1 FROM hr_employees e WHERE e.user_id = ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(user_id)
        .bind(first_name)
        .bind(last_name)
        .bind(email)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        let employee_id = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM hr_employees WHERE business_id = ? AND user_id = ? \
             ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?;
        if let Some(employee_id) = employee_id {
            sqlx::query(
                "INSERT IGNORE INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
                 SELECT e.business_id, e.business_id, e.id, r.id \
                 FROM hr_employees e \
                 JOIN hr_roles r ON r.business_id = e.business_id \
                 WHERE e.business_id = ? AND e.id = ? AND r.name = 'Employee' AND r.is_system = TRUE \
                   AND NOT EXISTS ( \
                     SELECT 1 FROM hr_employee_roles er \
                     WHERE er.business_id = e.business_id AND er.employee_id = e.id \
                   )",
            )
            .bind(business_id)
            .bind(employee_id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        }
        Ok(())
    }

    async fn delete_employee_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), ConsoleError> {
        if business_id <= 0 || user_id <= 0 {
            return Ok(());
        }
        sqlx::query("DELETE FROM hr_employees WHERE business_id = ? AND user_id = ?")
            .bind(business_id)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn list_businesses(
        &self,
        limit: i64,
        offset: i64,
        id: i64,
        name: &str,
        owner_id: i64,
    ) -> Result<(Vec<BusinessRow>, i64), ConsoleError> {
        let mut count_query = QueryBuilder::<MySql>::new("SELECT COUNT(*) FROM businesses");
        let mut list_query = QueryBuilder::<MySql>::new(
            "SELECT CAST(id AS SIGNED), name, CAST(owner_id AS SIGNED), CAST(created_at AS DATETIME) AS created_at FROM businesses",
        );
        let mut count_first = true;
        let mut list_first = true;
        for (query, is_count) in [
            (&mut count_query as &mut QueryBuilder<MySql>, true),
            (&mut list_query as &mut QueryBuilder<MySql>, false),
        ] {
            let mut first = if is_count { count_first } else { list_first };
            if id > 0 {
                push_condition(query, &mut first);
                query.push("id = ").push_bind(id);
            }
            if !name.is_empty() {
                push_condition(query, &mut first);
                query.push("name = ").push_bind(name);
            }
            if owner_id > 0 {
                push_condition(query, &mut first);
                query.push("owner_id = ").push_bind(owner_id);
            }
            if is_count {
                count_first = first;
            } else {
                list_first = first;
            }
        }
        let total: i64 = count_query
            .build()
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?
            .try_get(0)
            .map_err(db_error)?;
        list_query
            .push(" ORDER BY created_at DESC LIMIT ")
            .push_bind(limit)
            .push(" OFFSET ")
            .push_bind(offset);
        let rows = list_query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        let mut businesses = Vec::with_capacity(rows.len());
        for row in &rows {
            businesses.push(map_business_row(row)?);
        }
        Ok((businesses, total))
    }

    async fn get_business_by_id(&self, id: i64) -> Result<BusinessRow, ConsoleError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), name, CAST(owner_id AS SIGNED), CAST(created_at AS DATETIME) AS created_at \
             FROM businesses WHERE id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(ConsoleError::NoRows)?;
        map_business_row(&row)
    }

    async fn list_active_businesses_by_owner(
        &self,
        owner_id: i64,
    ) -> Result<Vec<BusinessRow>, ConsoleError> {
        let rows = sqlx::query(
            "SELECT CAST(b.id AS SIGNED), b.name, CAST(b.owner_id AS SIGNED), CAST(b.created_at AS DATETIME) AS created_at \
             FROM businesses b LEFT JOIN users u ON u.id = b.owner_id \
             WHERE b.owner_id = ? AND COALESCE(b.is_active, TRUE) = TRUE \
             ORDER BY (b.id = u.business_id) DESC, b.id ASC LIMIT 100",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut businesses = Vec::with_capacity(rows.len());
        for row in &rows {
            businesses.push(map_business_row(row)?);
        }
        Ok(businesses)
    }

    async fn update_business(&self, id: i64, name: &str) -> Result<(), ConsoleError> {
        sqlx::query("UPDATE businesses SET name = ? WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn delete_business(&self, id: i64) -> Result<(), ConsoleError> {
        sqlx::query("DELETE FROM businesses WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn create_business_owner(
        &self,
        params: &CreateBusinessOwnerParams,
    ) -> Result<CreateBusinessOwnerRow, ConsoleError> {
        let nullable_full_name = if params.full_name.trim().is_empty() {
            None
        } else {
            Some(params.full_name.as_str())
        };
        let nullable_industry = if params.industry.trim().is_empty() {
            None
        } else {
            Some(params.industry.as_str())
        };
        let nullable_country = if params.country.trim().is_empty() {
            None
        } else {
            Some(params.country.as_str())
        };
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let user_result = sqlx::query(
            "INSERT INTO users (email, password_hash, full_name, onboarded, auth_provider) \
             VALUES (?, ?, ?, TRUE, 'password')",
        )
        .bind(&params.email)
        .bind(&params.password_hash)
        .bind(nullable_full_name)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let owner_id = user_result.last_insert_id() as i64;
        let business_result = sqlx::query(
            "INSERT INTO businesses (name, owner_id, industry, country, timezone, currency, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, TRUE)",
        )
        .bind(&params.business_name)
        .bind(owner_id)
        .bind(nullable_industry)
        .bind(nullable_country)
        .bind(&params.timezone)
        .bind(&params.currency)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let business_id = business_result.last_insert_id() as i64;
        sqlx::query(
            "UPDATE users SET business_id = ?, onboarded = TRUE, updated_at = NOW() WHERE id = ?",
        )
        .bind(business_id)
        .bind(owner_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query(
            "INSERT INTO user_provisioning_states \
                (user_id, business_id, mode, state, email_verified, password_change_required) \
             VALUES (?, ?, 'direct_credentials', 'active', TRUE, FALSE)",
        )
        .bind(owner_id)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let mut subscription_id = None;
        if params.grant_plan {
            let (trial_ends_at, period_ends_at) = if params.grant_days > 0 {
                let ends_at = Utc::now().naive_utc() + ChronoDuration::days(params.grant_days);
                (Some(ends_at), Some(ends_at))
            } else {
                (None, None)
            };
            let result = sqlx::query(
                "INSERT INTO subscriptions \
                    (business_id, plan_id, status, seat_count, trial_ends_at, current_period_ends_at) \
                 VALUES (?, ?, ?, 1, ?, ?) \
                 ON DUPLICATE KEY UPDATE \
                    plan_id = VALUES(plan_id), \
                    status = VALUES(status), \
                    seat_count = VALUES(seat_count), \
                    trial_ends_at = VALUES(trial_ends_at), \
                    current_period_ends_at = VALUES(current_period_ends_at), \
                    updated_at = NOW()",
            )
            .bind(business_id)
            .bind(params.plan_id)
            .bind(&params.subscription_status)
            .bind(trial_ends_at)
            .bind(period_ends_at)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            let inserted_id = result.last_insert_id() as i64;
            if inserted_id > 0 {
                subscription_id = Some(inserted_id);
            } else {
                let existing = sqlx::query_scalar::<_, i64>(
                    "SELECT id FROM subscriptions WHERE business_id = ? LIMIT 1",
                )
                .bind(business_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db_error)?
                .ok_or(ConsoleError::NoRows)?;
                subscription_id = Some(existing);
            }
        }
        tx.commit().await.map_err(db_error)?;
        Ok(CreateBusinessOwnerRow {
            owner_id,
            business_id,
            subscription_id,
        })
    }

    async fn delete_created_business_owner(
        &self,
        owner_id: i64,
        business_id: i64,
    ) -> Result<(), ConsoleError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        for (statement, first, second) in [
            (
                "DELETE FROM subscriptions WHERE business_id = ?",
                business_id,
                0,
            ),
            (
                "DELETE FROM user_provisioning_states WHERE user_id = ?",
                owner_id,
                0,
            ),
            (
                "DELETE FROM businesses WHERE id = ? AND owner_id = ?",
                business_id,
                owner_id,
            ),
            ("DELETE FROM users WHERE id = ?", owner_id, 0),
        ] {
            let mut query = sqlx::query(statement).bind(first);
            if second != 0 {
                query = query.bind(second);
            }
            query.execute(&mut *tx).await.map_err(db_error)?;
        }
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    async fn count_active_seats_for_business(&self, business_id: i64) -> Result<i64, ConsoleError> {
        self.count_active_seats_inner(business_id).await
    }

    async fn list_subscriptions(
        &self,
        limit: i64,
        offset: i64,
        status: &str,
    ) -> Result<(Vec<SubscriptionRow>, i64), ConsoleError> {
        let mut count_query = QueryBuilder::<MySql>::new(
            "SELECT COUNT(*) FROM subscriptions s WHERE s.business_id IS NOT NULL",
        );
        let mut list_query = QueryBuilder::<MySql>::new(
            "SELECT CAST(s.id AS SIGNED), CAST(s.business_id AS SIGNED), b.name, \
                    CAST(COALESCE(b.owner_id, 0) AS SIGNED), COALESCE(u.full_name, ''), u.email, \
                    CAST(s.plan_id AS SIGNED), p.name, COALESCE(CAST(s.status AS CHAR), ''), \
                    CAST(s.seat_count AS SIGNED), CAST(s.trial_ends_at AS DATETIME) AS trial_ends_at, \
                    CAST(s.next_billing_date AS DATETIME), CAST(s.current_period_ends_at AS DATETIME) AS current_period_ends_at, \
                    s.paddle_subscription_id, s.paddle_customer_id, CAST(s.created_at AS DATETIME) AS created_at, CAST(s.updated_at AS DATETIME) AS updated_at \
             FROM subscriptions s \
             JOIN plans p ON p.id = s.plan_id \
             LEFT JOIN businesses b ON b.id = s.business_id \
             LEFT JOIN users u ON u.id = b.owner_id \
             WHERE s.business_id IS NOT NULL",
        );
        if !status.is_empty() {
            count_query.push(" AND s.status = ").push_bind(status);
            list_query.push(" AND s.status = ").push_bind(status);
        }
        let total: i64 = count_query
            .build()
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?
            .try_get(0)
            .map_err(db_error)?;
        list_query
            .push(" ORDER BY s.created_at DESC LIMIT ")
            .push_bind(limit)
            .push(" OFFSET ")
            .push_bind(offset);
        let rows = list_query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        let mut subscriptions = Vec::with_capacity(rows.len());
        for row in &rows {
            let subscription = map_subscription_row(row)?;
            subscriptions.push(self.decorate_subscription(subscription).await?);
        }
        Ok((subscriptions, total))
    }

    async fn get_subscription_by_business(
        &self,
        business_id: i64,
    ) -> Result<SubscriptionRow, ConsoleError> {
        let row = sqlx::query(
            "SELECT CAST(s.id AS SIGNED), CAST(s.business_id AS SIGNED), b.name, \
                    CAST(b.owner_id AS SIGNED), COALESCE(u.full_name, ''), u.email, \
                    CAST(s.plan_id AS SIGNED), p.name, COALESCE(CAST(s.status AS CHAR), ''), \
                    CAST(s.seat_count AS SIGNED), CAST(s.trial_ends_at AS DATETIME) AS trial_ends_at, \
                    CAST(s.next_billing_date AS DATETIME), CAST(s.current_period_ends_at AS DATETIME) AS current_period_ends_at, \
                    s.paddle_subscription_id, s.paddle_customer_id, CAST(s.created_at AS DATETIME) AS created_at, CAST(s.updated_at AS DATETIME) AS updated_at \
             FROM subscriptions s \
             JOIN plans p ON p.id = s.plan_id \
             JOIN businesses b ON b.id = s.business_id \
             LEFT JOIN users u ON u.id = b.owner_id \
             WHERE s.business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(ConsoleError::NoRows)?;
        let subscription = map_subscription_row(&row)?;
        self.decorate_subscription(subscription).await
    }

    async fn upsert_subscription(
        &self,
        params: &SubscriptionWriteParams,
    ) -> Result<(), ConsoleError> {
        Self::upsert_subscription_on(&self.pool, params).await
    }

    async fn delete_subscription(&self, id: i64) -> Result<(), ConsoleError> {
        sqlx::query("DELETE FROM subscriptions WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn list_plans(&self) -> Result<Vec<PlanRow>, ConsoleError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), name, slug, \
                    CAST(price_per_seat_cents AS SIGNED), \
                    CAST(annual_price_per_seat_cents AS SIGNED), \
                    CAST(trial_days AS SIGNED), \
                    CAST(max_seats AS SIGNED), CAST(max_locations AS SIGNED), \
                    CAST(COALESCE(is_active, FALSE) AS SIGNED), \
                    CAST(is_solo AS SIGNED), CAST(is_featured AS SIGNED), \
                    CAST(tier_order AS SIGNED), tagline, CAST(created_at AS DATETIME) AS created_at \
             FROM plans ORDER BY tier_order ASC LIMIT 100",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut plans = Vec::with_capacity(rows.len());
        for row in &rows {
            plans.push(map_plan_row(row)?);
        }
        Ok(plans)
    }

    async fn update_plan(
        &self,
        id: i64,
        name: &str,
        price_per_seat_cents: i64,
        annual_price_per_seat_cents: i64,
        is_active: bool,
    ) -> Result<(), ConsoleError> {
        sqlx::query(
            "UPDATE plans SET name = ?, price_per_seat_cents = ?, \
             annual_price_per_seat_cents = ?, is_active = ? WHERE id = ?",
        )
        .bind(name)
        .bind(price_per_seat_cents)
        .bind(annual_price_per_seat_cents)
        .bind(is_active)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn list_plan_region_prices(&self) -> Result<Vec<PlanRegionPriceRow>, ConsoleError> {
        let rows = sqlx::query(
            "SELECT CAST(plan_id AS SIGNED), CAST(region AS CHAR), CAST(currency AS CHAR), \
                    CAST(price_per_seat_cents AS SIGNED), \
                    CAST(annual_price_per_seat_cents AS SIGNED), \
                    COALESCE(paddle_price_id, ''), CAST(is_active AS SIGNED) \
             FROM plan_region_prices ORDER BY region ASC, plan_id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut prices = Vec::with_capacity(rows.len());
        for row in &rows {
            prices.push(PlanRegionPriceRow {
                plan_id: row.try_get(0).map_err(db_error)?,
                region: row.try_get(1).map_err(db_error)?,
                currency: row.try_get(2).map_err(db_error)?,
                price_per_seat_cents: row.try_get(3).map_err(db_error)?,
                annual_price_per_seat_cents: row.try_get(4).map_err(db_error)?,
                paddle_price_id: row.try_get(5).map_err(db_error)?,
                is_active: row.try_get::<i64, _>(6).map_err(db_error)? != 0,
            });
        }
        Ok(prices)
    }

    async fn upsert_plan_region_price(&self, row: &PlanRegionPriceRow) -> Result<(), ConsoleError> {
        let paddle_price_id = if row.paddle_price_id.is_empty() {
            None
        } else {
            Some(row.paddle_price_id.as_str())
        };
        sqlx::query(
            "INSERT INTO plan_region_prices \
                (plan_id, region, currency, price_per_seat_cents, \
                 annual_price_per_seat_cents, paddle_price_id, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                currency = VALUES(currency), \
                price_per_seat_cents = VALUES(price_per_seat_cents), \
                annual_price_per_seat_cents = VALUES(annual_price_per_seat_cents), \
                paddle_price_id = VALUES(paddle_price_id), \
                is_active = VALUES(is_active)",
        )
        .bind(row.plan_id)
        .bind(&row.region)
        .bind(&row.currency)
        .bind(row.price_per_seat_cents)
        .bind(row.annual_price_per_seat_cents)
        .bind(paddle_price_id)
        .bind(row.is_active)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn delete_plan_region_price(
        &self,
        plan_id: i64,
        region: &str,
    ) -> Result<bool, ConsoleError> {
        let result = sqlx::query("DELETE FROM plan_region_prices WHERE plan_id = ? AND region = ?")
            .bind(plan_id)
            .bind(region)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_grants(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<GrantRow>, i64), ConsoleError> {
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM manual_access_grants")
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?;
        let rows = sqlx::query(
            "SELECT CAST(g.id AS SIGNED), CAST(g.business_id AS SIGNED), b.name, \
                    CAST(b.owner_id AS SIGNED), COALESCE(u.full_name, ''), u.email, \
                    CAST(g.plan_id AS SIGNED), p.name, CAST(g.granted_by AS SIGNED), \
                    adm.full_name, g.note, CAST(g.expires_at AS DATETIME) AS expires_at, CAST(g.revoked_at AS DATETIME) AS revoked_at, CAST(g.created_at AS DATETIME) AS created_at \
             FROM manual_access_grants g \
             JOIN plans p ON p.id = g.plan_id \
             LEFT JOIN businesses b ON b.id = g.business_id \
             LEFT JOIN users u ON u.id = b.owner_id \
             LEFT JOIN users adm ON adm.id = g.granted_by \
             ORDER BY g.created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut grants = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut grant = map_grant_row(row)?;
            if let Some(business_id) = grant.business_id {
                grant.active_seat_count = self.count_active_seats_inner(business_id).await?;
            }
            grants.push(grant);
        }
        Ok((grants, total))
    }

    async fn create_grant_and_activate_subscription(
        &self,
        business_id: i64,
        plan_id: i64,
        granted_by: i64,
        note: &str,
        expires_at: Option<NaiveDateTime>,
        subscription: &SubscriptionWriteParams,
    ) -> Result<i64, ConsoleError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let result = sqlx::query(
            "INSERT INTO manual_access_grants (business_id, plan_id, granted_by, note, expires_at) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(plan_id)
        .bind(granted_by)
        .bind(note)
        .bind(expires_at)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let id = result.last_insert_id() as i64;
        Self::upsert_subscription_on(&mut *tx, subscription).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(id)
    }

    async fn get_grant(&self, id: i64) -> Result<GrantRow, ConsoleError> {
        let row = sqlx::query(
            "SELECT CAST(g.id AS SIGNED), CAST(g.business_id AS SIGNED), b.name, \
                    CAST(b.owner_id AS SIGNED), COALESCE(u.full_name, ''), u.email, \
                    CAST(g.plan_id AS SIGNED), p.name, CAST(g.granted_by AS SIGNED), \
                    adm.full_name, g.note, CAST(g.expires_at AS DATETIME) AS expires_at, CAST(g.revoked_at AS DATETIME) AS revoked_at, CAST(g.created_at AS DATETIME) AS created_at \
             FROM manual_access_grants g \
             JOIN plans p ON p.id = g.plan_id \
             LEFT JOIN businesses b ON b.id = g.business_id \
             LEFT JOIN users u ON u.id = b.owner_id \
             LEFT JOIN users adm ON adm.id = g.granted_by \
             WHERE g.id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(ConsoleError::NoRows)?;
        let mut grant = map_grant_row(&row)?;
        if let Some(business_id) = grant.business_id {
            grant.active_seat_count = self.count_active_seats_inner(business_id).await?;
        }
        Ok(grant)
    }

    async fn get_grant_business_id(&self, id: i64) -> Result<i64, ConsoleError> {
        let row = sqlx::query("SELECT business_id FROM manual_access_grants WHERE id = ? LIMIT 1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .ok_or(ConsoleError::NoRows)?;
        Ok(row
            .try_get::<Option<i64>, _>(0)
            .map_err(db_error)?
            .unwrap_or(0))
    }

    async fn revoke_grant(&self, id: i64) -> Result<(), ConsoleError> {
        sqlx::query("UPDATE manual_access_grants SET revoked_at = NOW() WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn delete_grant(&self, id: i64) -> Result<(), ConsoleError> {
        sqlx::query("DELETE FROM manual_access_grants WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn get_stats(&self) -> Result<StatsRow, ConsoleError> {
        let row = sqlx::query(
            "SELECT \
                (SELECT COUNT(*) FROM users), \
                (SELECT COUNT(*) FROM users WHERE is_banned = TRUE), \
                (SELECT COUNT(*) FROM businesses), \
                (SELECT COUNT(*) FROM subscriptions WHERE status = 'active'), \
                (SELECT COUNT(*) FROM subscriptions WHERE status = 'trial'), \
                (SELECT COUNT(*) FROM manual_access_grants WHERE revoked_at IS NULL), \
                (SELECT COUNT(*) FROM manual_addon_grants WHERE revoked_at IS NULL), \
                (SELECT COUNT(*) FROM users WHERE is_console_admin = TRUE)",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(StatsRow {
            total_users: row.try_get(0).map_err(db_error)?,
            banned_users: row.try_get(1).map_err(db_error)?,
            total_businesses: row.try_get(2).map_err(db_error)?,
            active_subs: row.try_get(3).map_err(db_error)?,
            trial_subs: row.try_get(4).map_err(db_error)?,
            manual_grants: row.try_get(5).map_err(db_error)?,
            manual_addon_grants: row.try_get(6).map_err(db_error)?,
            console_admins: row.try_get(7).map_err(db_error)?,
        })
    }

    async fn list_addons(&self) -> Result<Vec<AddonCatalogRow>, ConsoleError> {
        let rows = sqlx::query(
            "SELECT id, name, description, icon, CAST(price AS CHAR), \
                    CAST(is_free AS SIGNED), CAST(sort_order AS SIGNED) \
             FROM addons ORDER BY sort_order ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut addons = Vec::with_capacity(rows.len());
        for row in &rows {
            addons.push(AddonCatalogRow {
                id: row.try_get(0).map_err(db_error)?,
                name: row.try_get(1).map_err(db_error)?,
                description: row.try_get(2).map_err(db_error)?,
                icon: row.try_get(3).map_err(db_error)?,
                price: row.try_get(4).map_err(db_error)?,
                is_free: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(db_error)?
                    .map(|value| value != 0),
                sort_order: row.try_get(6).map_err(db_error)?,
            });
        }
        Ok(addons)
    }

    async fn addon_exists(&self, addon_id: &str) -> Result<bool, ConsoleError> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM addons WHERE id = ?")
            .bind(addon_id)
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(count > 0)
    }

    async fn list_addon_grants(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<AddonGrantRow>, i64), ConsoleError> {
        let offset = if offset < 0 { 0 } else { offset };
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM manual_addon_grants")
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?;
        let rows = sqlx::query(
            "SELECT CAST(g.id AS SIGNED), CAST(g.business_id AS SIGNED), \
                    COALESCE(b.name, ''), b.owner_id, COALESCE(u.full_name, ''), u.email, \
                    g.addon_id, a.name, CAST(a.price AS CHAR), CAST(g.granted_by AS SIGNED), \
                    adm.full_name, g.note, CAST(g.expires_at AS DATETIME) AS expires_at, CAST(g.revoked_at AS DATETIME) AS revoked_at, \
                    CAST(g.enabled_by_grant AS SIGNED), CAST(g.created_at AS DATETIME) AS created_at \
             FROM manual_addon_grants g \
             JOIN addons a ON a.id = g.addon_id \
             LEFT JOIN businesses b ON b.id = g.business_id \
             LEFT JOIN users u ON u.id = b.owner_id \
             LEFT JOIN users adm ON adm.id = g.granted_by \
             ORDER BY g.created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut grants = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut grant = map_addon_grant_row(row)?;
            grant.business_name = Some(
                row.try_get::<Option<String>, _>(2)
                    .map_err(db_error)?
                    .unwrap_or_default(),
            );
            grant.owner_name = Some(
                row.try_get::<Option<String>, _>(4)
                    .map_err(db_error)?
                    .unwrap_or_default(),
            );
            grants.push(grant);
        }
        Ok((grants, total))
    }

    async fn create_addon_grant(
        &self,
        business_id: i64,
        addon_id: &str,
        granted_by: i64,
        note: &str,
        expires_at: Option<NaiveDateTime>,
        enabled_by_grant: bool,
    ) -> Result<i64, ConsoleError> {
        let result = sqlx::query(
            "INSERT INTO manual_addon_grants \
                (business_id, addon_id, granted_by, note, expires_at, enabled_by_grant) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(addon_id)
        .bind(granted_by)
        .bind(note)
        .bind(expires_at)
        .bind(enabled_by_grant)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(result.last_insert_id() as i64)
    }

    async fn get_addon_grant(&self, id: i64) -> Result<AddonGrantRow, ConsoleError> {
        let row = sqlx::query(
            "SELECT CAST(g.id AS SIGNED), CAST(g.business_id AS SIGNED), \
                    COALESCE(b.name, ''), b.owner_id, COALESCE(u.full_name, ''), u.email, \
                    g.addon_id, a.name, CAST(a.price AS CHAR), CAST(g.granted_by AS SIGNED), \
                    adm.full_name, g.note, CAST(g.expires_at AS DATETIME) AS expires_at, CAST(g.revoked_at AS DATETIME) AS revoked_at, \
                    CAST(g.enabled_by_grant AS SIGNED), CAST(g.created_at AS DATETIME) AS created_at \
             FROM manual_addon_grants g \
             JOIN addons a ON a.id = g.addon_id \
             LEFT JOIN businesses b ON b.id = g.business_id \
             LEFT JOIN users u ON u.id = b.owner_id \
             LEFT JOIN users adm ON adm.id = g.granted_by \
             WHERE g.id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(ConsoleError::NoRows)?;
        let mut grant = map_addon_grant_row(&row)?;
        grant.business_name = Some(
            row.try_get::<Option<String>, _>(2)
                .map_err(db_error)?
                .unwrap_or_default(),
        );
        grant.owner_name = Some(
            row.try_get::<Option<String>, _>(4)
                .map_err(db_error)?
                .unwrap_or_default(),
        );
        Ok(grant)
    }

    async fn get_addon_grant_scope(&self, id: i64) -> Result<AddonGrantScopeRow, ConsoleError> {
        let row = sqlx::query(
            "SELECT CAST(business_id AS SIGNED), addon_id, CAST(enabled_by_grant AS SIGNED) \
             FROM manual_addon_grants WHERE id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(ConsoleError::NoRows)?;
        Ok(AddonGrantScopeRow {
            business_id: row.try_get(0).map_err(db_error)?,
            addon_id: row.try_get(1).map_err(db_error)?,
            enabled_by_grant: row.try_get::<i64, _>(2).map_err(db_error)? != 0,
        })
    }

    async fn revoke_addon_grant(&self, id: i64) -> Result<(), ConsoleError> {
        sqlx::query("UPDATE manual_addon_grants SET revoked_at = NOW() WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn delete_addon_grant(&self, id: i64) -> Result<(), ConsoleError> {
        sqlx::query("DELETE FROM manual_addon_grants WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn is_business_addon_enabled(
        &self,
        business_id: i64,
        addon_id: &str,
    ) -> Result<bool, ConsoleError> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM business_addons \
             WHERE business_id = ? AND addon_id = ? AND is_enabled = TRUE",
        )
        .bind(business_id)
        .bind(addon_id)
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(count > 0)
    }

    async fn enable_business_addon(
        &self,
        business_id: i64,
        addon_id: &str,
    ) -> Result<(), ConsoleError> {
        sqlx::query(
            "INSERT INTO business_addons (business_id, addon_id, is_enabled, enabled_at) \
             VALUES (?, ?, TRUE, NOW()) \
             ON DUPLICATE KEY UPDATE is_enabled = TRUE, enabled_at = NOW(), disabled_at = NULL",
        )
        .bind(business_id)
        .bind(addon_id)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn disable_business_addon(
        &self,
        business_id: i64,
        addon_id: &str,
    ) -> Result<(), ConsoleError> {
        sqlx::query(
            "UPDATE business_addons SET is_enabled = FALSE, disabled_at = NOW() \
             WHERE business_id = ? AND addon_id = ?",
        )
        .bind(business_id)
        .bind(addon_id)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn has_active_addon_grant(
        &self,
        business_id: i64,
        addon_id: &str,
    ) -> Result<bool, ConsoleError> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM manual_addon_grants \
             WHERE business_id = ? AND addon_id = ? AND revoked_at IS NULL \
               AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP)",
        )
        .bind(business_id)
        .bind(addon_id)
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(count > 0)
    }

    async fn adopt_addon_grant_enablement(
        &self,
        business_id: i64,
        addon_id: &str,
        removed_id: i64,
    ) -> Result<(), ConsoleError> {
        sqlx::query(
            "UPDATE manual_addon_grants SET enabled_by_grant = TRUE \
             WHERE business_id = ? AND addon_id = ? AND id <> ? \
               AND revoked_at IS NULL \
               AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP) \
               AND enabled_by_grant = FALSE \
             ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(addon_id)
        .bind(removed_id)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn list_recent_ai_cache_events(
        &self,
        cutoff: NaiveDateTime,
        limit: i64,
    ) -> Result<Vec<AiCacheEventRow>, ConsoleError> {
        let rows = sqlx::query(
            "SELECT CAST(occurred_at AS DATETIME) AS occurred_at, outcome, mode, provider, reason, cache_key_preview, \
                    business_id, user_id, prompt_chars, response_chars, provider_tokens, \
                    estimated_savings_tokens, latency_ms \
             FROM ai_cache_events WHERE occurred_at >= ? \
             ORDER BY ai_cache_events.occurred_at DESC LIMIT ?",
        )
        .bind(cutoff)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut events = Vec::with_capacity(rows.len());
        for row in &rows {
            events.push(AiCacheEventRow {
                occurred_at: row.try_get(0).map_err(db_error)?,
                outcome: row.try_get(1).map_err(db_error)?,
                mode: row.try_get(2).map_err(db_error)?,
                provider: row.try_get(3).map_err(db_error)?,
                reason: row.try_get(4).map_err(db_error)?,
                cache_key_preview: row.try_get(5).map_err(db_error)?,
                business_id: row.try_get(6).map_err(db_error)?,
                user_id: row.try_get(7).map_err(db_error)?,
                prompt_chars: row.try_get(8).map_err(db_error)?,
                response_chars: row.try_get(9).map_err(db_error)?,
                provider_tokens: row.try_get(10).map_err(db_error)?,
                estimated_savings_tokens: row.try_get(11).map_err(db_error)?,
                latency_ms: row.try_get(12).map_err(db_error)?,
            });
        }
        Ok(events)
    }
}
