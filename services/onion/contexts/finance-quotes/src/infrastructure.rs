use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{Datelike, NaiveDate, NaiveDateTime, Utc};
use onion_platform::booking_outbox::{contact_dedupe_key, contact_payload, CustomerContact};
use serde_json::Value;
use sqlx::mysql::{MySqlPool, MySqlRow, MySqlTransaction};
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::QuoteRepository;
pub mod pos;
use crate::domain::{normalize_quote_status, parse_date_strict, Quote, QuoteError, QuoteInput};

const QUOTE_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), customer_name, customer_email, status, CAST(items AS CHAR), \
    CAST(subtotal AS CHAR), CAST(tax AS CHAR), CAST(discount AS CHAR), CAST(total AS CHAR), \
    CAST(valid_until AS CHAR), notes, \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxQuoteRepository {
    pool: MySqlPool,
}

impl SqlxQuoteRepository {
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

fn fmt_float(value: f64) -> String {
    format!("{value:.2}")
}

fn nullable_date(value: &str) -> Option<NaiveDate> {
    if value.is_empty() {
        return None;
    }
    parse_date_strict(value)
}

fn raw_json(value: &str) -> String {
    if value.is_empty() {
        "[]".to_string()
    } else {
        value.to_string()
    }
}

fn parse_float_null(raw: Option<String>) -> f64 {
    match raw {
        Some(value) if !value.is_empty() => value.parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn date_from_opt(raw: Option<String>) -> Option<NaiveDate> {
    match raw {
        Some(value) if !value.is_empty() => parse_date_strict(&value),
        _ => None,
    }
}

fn quote_from_row(row: &MySqlRow) -> Result<Quote, QuoteError> {
    Ok(Quote {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| QuoteError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| QuoteError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| QuoteError::Other(e.to_string()))?,
        customer_name: row
            .try_get::<Option<String>, _>(3)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default(),
        customer_email: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default(),
        items: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default(),
        subtotal: parse_float_null(
            row.try_get::<Option<String>, _>(7)
                .map_err(|e| QuoteError::Other(e.to_string()))?,
        ),
        tax: parse_float_null(
            row.try_get::<Option<String>, _>(8)
                .map_err(|e| QuoteError::Other(e.to_string()))?,
        ),
        discount: parse_float_null(
            row.try_get::<Option<String>, _>(9)
                .map_err(|e| QuoteError::Other(e.to_string()))?,
        ),
        total: parse_float_null(
            row.try_get::<Option<String>, _>(10)
                .map_err(|e| QuoteError::Other(e.to_string()))?,
        ),
        valid_until: date_from_opt(
            row.try_get::<Option<String>, _>(11)
                .map_err(|e| QuoteError::Other(e.to_string()))?,
        ),
        notes: row
            .try_get::<Option<String>, _>(12)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(|e| QuoteError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(14)
            .map_err(|e| QuoteError::Other(e.to_string()))?,
    })
}

async fn insert_finance_outbox(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    event_type: &str,
    subject_type: &str,
    subject_id: i64,
    payload: &str,
    dedupe_key: &str,
) -> Result<(), QuoteError> {
    if business_id <= 0 || event_type.is_empty() || subject_type.is_empty() || subject_id <= 0 {
        return Err(QuoteError::Other(format!(
            "eventbus: incomplete fact \"{event_type}\""
        )));
    }
    if serde_json::from_str::<Value>(payload).is_err() {
        return Err(QuoteError::Other(
            "eventbus: encode \"customer_contact_captured\": invalid fact JSON".to_string(),
        ));
    }
    if dedupe_key.len() > 191 {
        return Err(QuoteError::Other(
            "eventbus: dedupe key exceeds 191 bytes".to_string(),
        ));
    }
    if dedupe_key.len() > 183 {
        return Err(QuoteError::Other(
            "finance fact dedupe key exceeds archive capacity".to_string(),
        ));
    }
    let occurred_at = Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO finance_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(business_id)
    .bind(event_type)
    .bind(subject_type)
    .bind(subject_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(occurred_at)
    .execute(&mut **tx)
    .await
    .map_err(|error| QuoteError::Other(error.to_string()))?;
    Ok(())
}

async fn publish_contact(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    subject_type: &str,
    subject_id: i64,
    name: &str,
    email: &str,
) -> Result<(), QuoteError> {
    let contact = CustomerContact {
        name,
        email,
        phone: "",
    };
    let payload = contact_payload(&contact);
    let dedupe_key = contact_dedupe_key(subject_type, subject_id, &payload);
    insert_finance_outbox(
        tx,
        business_id,
        "customer_contact_captured",
        subject_type,
        subject_id,
        &payload,
        &dedupe_key,
    )
    .await
}

/// Where new invoice numbers start when a business saved no prefix of its own.
pub const DEFAULT_INVOICE_PREFIX: &str = "INV";

/// The saved prefix when it is one Finance settings would accept, else INV.
fn invoice_prefix(saved: Option<&str>) -> &str {
    let Some(prefix) = saved.map(str::trim) else {
        return DEFAULT_INVOICE_PREFIX;
    };
    let mut chars = prefix.chars();
    let valid = prefix.len() <= 16
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-'));
    if valid {
        prefix
    } else {
        DEFAULT_INVOICE_PREFIX
    }
}

/// Escapes LIKE's wildcards with `!` so a prefix only ever matches itself.
fn like_literal(value: &str) -> String {
    value
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_")
}

/// Numbers a new invoice `{prefix}-{year}-{n:04}` inside the caller's transaction.
///
/// The prefix is the one saved in Finance settings, INV when there is none.
/// Each prefix and year keeps its own count, so a business that changes its
/// prefix starts again at 0001 and continues the old count if it changes
/// back. The count is keyed without letter case, as invoice numbers are
/// unique without it, and the counter row stays locked until the caller
/// commits, so concurrent invoices never share or skip a number.
pub async fn allocate_invoice_number(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    year: i32,
) -> Result<String, QuoteError> {
    let saved: Option<String> =
        sqlx::query_scalar("SELECT invoice_prefix FROM finance_settings WHERE business_id = ?")
            .bind(business_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
    let prefix = format!("{}-{year}-", invoice_prefix(saved.as_deref()));
    let counter = prefix.to_ascii_uppercase();
    sqlx::query(
        "INSERT INTO finance_invoice_sequences (business_id, prefix, last_sequence) \
         VALUES (?, ?, 0) \
         ON DUPLICATE KEY UPDATE last_sequence = last_sequence",
    )
    .bind(business_id)
    .bind(&counter)
    .execute(&mut **tx)
    .await
    .map_err(|e| QuoteError::Other(e.to_string()))?;

    let row = sqlx::query(
        "SELECT CAST(last_sequence AS SIGNED) FROM finance_invoice_sequences \
         WHERE business_id = ? AND prefix = ? FOR UPDATE",
    )
    .bind(business_id)
    .bind(&counter)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| QuoteError::Other(e.to_string()))?;
    let mut sequence = row
        .try_get::<i64, _>(0)
        .map_err(|e| QuoteError::Other(e.to_string()))?;

    // Numbers saved before the counter existed, or by hand, still move it on.
    let row = sqlx::query(
        "SELECT CAST(COALESCE(MAX(CAST(SUBSTRING(invoice_number, CHAR_LENGTH(?) + 1) AS UNSIGNED)), 0) \
                       AS SIGNED) AS sequence \
         FROM finance_invoices \
         WHERE business_id = ? AND invoice_number LIKE CONCAT(?, '%') ESCAPE '!' \
           AND SUBSTRING(invoice_number, CHAR_LENGTH(?) + 1) REGEXP '^[0-9]+$'",
    )
    .bind(&prefix)
    .bind(business_id)
    .bind(like_literal(&prefix))
    .bind(&prefix)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| QuoteError::Other(e.to_string()))?;
    let existing = row
        .try_get::<i64, _>(0)
        .map_err(|e| QuoteError::Other(e.to_string()))?;
    if existing > sequence {
        sequence = existing;
    }

    sqlx::query(
        "UPDATE finance_invoice_sequences SET last_sequence = ? \
         WHERE business_id = ? AND prefix = ?",
    )
    .bind(sequence + 1)
    .bind(business_id)
    .bind(&counter)
    .execute(&mut **tx)
    .await
    .map_err(|e| QuoteError::Other(e.to_string()))?;

    Ok(format!("{prefix}{:04}", sequence + 1))
}

#[cfg(test)]
mod invoice_prefix_tests {
    use super::{invoice_prefix, like_literal};

    #[test]
    fn falls_back_to_inv_unless_the_saved_prefix_is_valid() {
        assert_eq!(invoice_prefix(None), "INV");
        assert_eq!(invoice_prefix(Some("TS")), "TS");
        assert_eq!(invoice_prefix(Some(" BK/ ")), "BK/");
        assert_eq!(invoice_prefix(Some("")), "INV");
        assert_eq!(invoice_prefix(Some("INV 2026")), "INV");
        assert_eq!(invoice_prefix(Some("-TS")), "INV");
        assert_eq!(invoice_prefix(Some("ABCDEFGHIJKLMNOPQ")), "INV");
    }

    #[test]
    fn escapes_like_wildcards() {
        assert_eq!(like_literal("A_B-2026-"), "A!_B-2026-");
        assert_eq!(like_literal("5%!"), "5!%!!");
    }
}

fn string_from_any(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(value)) => value.clone(),
        _ => String::new(),
    }
}

fn float_from_any(value: Option<&Value>) -> f64 {
    match value {
        None | Some(Value::Null) => 0.0,
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(value)) => value.parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn parse_invoice_items(raw: &str) -> Result<Vec<serde_json::Map<String, Value>>, QuoteError> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|error| QuoteError::Other(format!("invalid JSON in quote items: {error}")))?;
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Value::Null => out.push(serde_json::Map::new()),
                    Value::Object(map) => out.push(map),
                    _ => return Err(QuoteError::Other("invalid JSON in quote items".to_string())),
                }
            }
            Ok(out)
        }
        _ => Err(QuoteError::Other("invalid JSON in quote items".to_string())),
    }
}

#[async_trait]
impl QuoteRepository for SqlxQuoteRepository {
    async fn list(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Quote>, QuoteError> {
        let query = format!(
            "SELECT {QUOTE_COLUMNS} FROM finance_quotes WHERE business_id = ? \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(i64::from(limit))
            .bind(i64::from(offset))
            .fetch_all(&self.pool)
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(quote_from_row(row)?);
        }
        Ok(items)
    }

    async fn get(&self, business_id: i64, id: i64) -> Result<Quote, QuoteError> {
        let query =
            format!("SELECT {QUOTE_COLUMNS} FROM finance_quotes WHERE id = ? AND business_id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        match row {
            Some(row) => quote_from_row(&row),
            None => Err(QuoteError::NotFound),
        }
    }

    async fn create(&self, business_id: i64, input: &QuoteInput) -> Result<i64, QuoteError> {
        let mut status = normalize_quote_status(&input.status);
        if status.is_empty() {
            status = "draft".to_string();
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let items = raw_json(&input.items);
        let subtotal = fmt_float(input.subtotal);
        let tax = fmt_float(input.tax);
        let discount = fmt_float(input.discount);
        let total = fmt_float(input.total);
        let valid_until = nullable_date(&input.valid_until);
        let result = sqlx::query(
            "INSERT INTO finance_quotes \
               (owner_id, business_id, customer_name, customer_email, status, items, \
                subtotal, tax, discount, total, valid_until, notes) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.customer_name)
        .bind(optional(&input.customer_email))
        .bind(optional(&status))
        .bind(&items)
        .bind(optional(&subtotal))
        .bind(optional(&tax))
        .bind(optional(&discount))
        .bind(optional(&total))
        .bind(valid_until)
        .bind(optional(&input.notes))
        .execute(&mut *tx)
        .await
        .map_err(|e| QuoteError::Other(e.to_string()))?;
        let id = result.last_insert_id() as i64;
        publish_contact(
            &mut tx,
            business_id,
            "finance_quote",
            id,
            &input.customer_name,
            &input.customer_email,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        Ok(id)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &QuoteInput,
    ) -> Result<(), QuoteError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let query =
            format!("SELECT {QUOTE_COLUMNS} FROM finance_quotes WHERE id = ? AND business_id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(id)
            .bind(business_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let Some(row) = row else {
            return Err(QuoteError::NotFound);
        };
        let quote = quote_from_row(&row)?;
        if quote.status != "draft" && quote.status != "sent" {
            return Err(QuoteError::NotEditable);
        }

        let next_status = normalize_quote_status(&input.status);
        let items = raw_json(&input.items);
        let subtotal = fmt_float(input.subtotal);
        let tax = fmt_float(input.tax);
        let discount = fmt_float(input.discount);
        let total = fmt_float(input.total);
        let valid_until = nullable_date(&input.valid_until);
        let status_value = if next_status.is_empty() {
            None
        } else {
            Some(next_status.as_str())
        };
        let result = sqlx::query(
            "UPDATE finance_quotes \
             SET customer_name = ?, customer_email = ?, status = ?, items = ?, \
                 subtotal = ?, tax = ?, discount = ?, total = ?, valid_until = ?, notes = ? \
             WHERE id = ? AND business_id = ? AND status IN ('draft', 'sent')",
        )
        .bind(&input.customer_name)
        .bind(optional(&input.customer_email))
        .bind(status_value)
        .bind(&items)
        .bind(optional(&subtotal))
        .bind(optional(&tax))
        .bind(optional(&discount))
        .bind(optional(&total))
        .bind(valid_until)
        .bind(optional(&input.notes))
        .bind(id)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| QuoteError::Other(e.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(QuoteError::NotEditable);
        }
        publish_contact(
            &mut tx,
            business_id,
            "finance_quote",
            id,
            &input.customer_name,
            &input.customer_email,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        Ok(())
    }

    async fn update_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), QuoteError> {
        let normalized = normalize_quote_status(status);
        let status_value = if normalized.is_empty() {
            None
        } else {
            Some(normalized.as_str())
        };
        let result =
            sqlx::query("UPDATE finance_quotes SET status = ? WHERE id = ? AND business_id = ?")
                .bind(status_value)
                .bind(id)
                .bind(business_id)
                .execute(&self.pool)
                .await
                .map_err(|e| QuoteError::Other(e.to_string()))?;
        if result.rows_affected() != 0 {
            return Ok(());
        }
        self.get(business_id, id).await?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), QuoteError> {
        let result = sqlx::query(
            "DELETE FROM finance_quotes \
             WHERE id = ? AND business_id = ? AND status IN ('draft', 'sent')",
        )
        .bind(id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|e| QuoteError::Other(e.to_string()))?;
        if result.rows_affected() != 0 {
            return Ok(());
        }
        let quote = match self.get(business_id, id).await {
            Ok(quote) => quote,
            Err(QuoteError::NotFound) => return Err(QuoteError::NotFound),
            Err(error) => return Err(error),
        };
        if !quote.is_editable() {
            return Err(QuoteError::NotEditable);
        }
        Ok(())
    }

    async fn convert_to_invoice(&self, business_id: i64, quote_id: i64) -> Result<i64, QuoteError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let now = Utc::now();
        let issue_date = now.date_naive();
        let invoice_number = allocate_invoice_number(&mut tx, business_id, now.year()).await?;

        let query =
            format!("SELECT {QUOTE_COLUMNS} FROM finance_quotes WHERE id = ? AND business_id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(quote_id)
            .bind(business_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let Some(row) = row else {
            return Err(QuoteError::NotFound);
        };
        let status = row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default();
        if status == "converted" {
            return Err(QuoteError::AlreadyConverted);
        }
        let customer_name = row
            .try_get::<Option<String>, _>(3)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default();
        let customer_email = row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default();
        let items_raw = row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default();
        let subtotal_raw = row
            .try_get::<Option<String>, _>(7)
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let tax_raw = row
            .try_get::<Option<String>, _>(8)
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let discount_raw = row
            .try_get::<Option<String>, _>(9)
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let total_raw = row
            .try_get::<Option<String>, _>(10)
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        let valid_until = date_from_opt(
            row.try_get::<Option<String>, _>(11)
                .map_err(|e| QuoteError::Other(e.to_string()))?,
        );
        let notes = row
            .try_get::<Option<String>, _>(12)
            .map_err(|e| QuoteError::Other(e.to_string()))?
            .unwrap_or_default();

        let mut due_date = issue_date + chrono::Duration::days(30);
        if let Some(valid_until) = valid_until {
            due_date = valid_until;
        }
        if due_date < issue_date {
            due_date = issue_date;
        }

        let subtotal = parse_float_null(subtotal_raw.clone());
        let tax = parse_float_null(tax_raw.clone());
        let discount = parse_float_null(discount_raw.clone());
        let total = parse_float_null(total_raw.clone());
        if (total - (subtotal - discount + tax)).abs() > 0.005 {
            return Err(QuoteError::TotalMismatch);
        }

        let invoice_result = sqlx::query(
            "INSERT INTO finance_invoices \
               (owner_id, business_id, invoice_number, client_name, client_email, status, \
                issue_date, due_date, subtotal, tax_amount, discount_amount, total, \
                amount_due, notes, currency) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
                COALESCE((SELECT NULLIF(UPPER(TRIM(currency)), '') FROM businesses WHERE id = ?), 'USD'))",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&invoice_number)
        .bind(&customer_name)
        .bind(optional(&customer_email))
        .bind(Some("draft"))
        .bind(issue_date)
        .bind(due_date)
        .bind(&subtotal_raw)
        .bind(&tax_raw)
        .bind(&discount_raw)
        .bind(&total_raw)
        .bind(&total_raw)
        .bind(optional(&notes))
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| QuoteError::Other(e.to_string()))?;
        let invoice_id = invoice_result.last_insert_id() as i64;

        publish_contact(
            &mut tx,
            business_id,
            "finance_invoice_from_quote",
            invoice_id,
            &customer_name,
            &customer_email,
        )
        .await?;

        if !items_raw.is_empty() {
            let items = parse_invoice_items(&items_raw)?;
            let mut lines = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let mut desc = string_from_any(item.get("description"));
                if desc.is_empty() {
                    desc = string_from_any(item.get("name"));
                }
                let mut quantity = float_from_any(item.get("quantity"));
                if quantity == 0.0 {
                    quantity = 1.0;
                }
                let mut unit_price = float_from_any(item.get("unit_price"));
                if unit_price == 0.0 {
                    unit_price = float_from_any(item.get("price"));
                }
                let mut tax_rate = float_from_any(item.get("tax_rate"));
                if tax_rate == 0.0 {
                    tax_rate = float_from_any(item.get("tax"));
                }
                let mut discount_pct = float_from_any(item.get("discount_pct"));
                if discount_pct == 0.0 {
                    discount_pct = float_from_any(item.get("discount"));
                }
                let mut item_total = float_from_any(item.get("total"));
                if item_total == 0.0 {
                    item_total = quantity * unit_price;
                }
                lines.push((
                    index as i64,
                    desc,
                    fmt_float(quantity),
                    fmt_float(unit_price),
                    fmt_float(tax_rate),
                    fmt_float(discount_pct),
                    fmt_float(item_total),
                ));
            }
            for batch in lines.chunks(500) {
                QueryBuilder::<MySql>::new(
                    "INSERT INTO finance_invoice_items \
                       (invoice_id, description, quantity, unit, unit_price, tax_rate, \
                        discount_pct, total, sort_order) ",
                )
                .push_values(
                    batch,
                    |mut row, (index, desc, quantity, unit_price, tax_rate, discount, total)| {
                        row.push_bind(invoice_id)
                            .push_bind(desc)
                            .push_bind(quantity)
                            .push_bind("unit")
                            .push_bind(unit_price)
                            .push_bind(tax_rate)
                            .push_bind(discount)
                            .push_bind(total)
                            .push_bind(index);
                    },
                )
                .build()
                .execute(&mut *tx)
                .await
                .map_err(|e| QuoteError::Other(e.to_string()))?;
            }
        }

        let status_result = sqlx::query(
            "UPDATE finance_quotes SET status = 'converted' \
             WHERE id = ? AND business_id = ? AND status <> 'converted'",
        )
        .bind(quote_id)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| QuoteError::Other(e.to_string()))?;
        if status_result.rows_affected() == 0 {
            return Err(QuoteError::AlreadyConverted);
        }

        tx.commit()
            .await
            .map_err(|e| QuoteError::Other(e.to_string()))?;
        Ok(invoice_id)
    }

    async fn count_by_status(&self, business_id: i64) -> Result<HashMap<String, i64>, QuoteError> {
        let rows = sqlx::query(
            "SELECT status, COUNT(*) AS cnt FROM finance_quotes \
             WHERE business_id = ? \
               AND created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH) \
             GROUP BY status",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| QuoteError::Other(e.to_string()))?;
        let mut counts = HashMap::new();
        for row in rows {
            let status = row
                .try_get::<Option<String>, _>(0)
                .map_err(|e| QuoteError::Other(e.to_string()))?
                .unwrap_or_default();
            let count = row
                .try_get::<i64, _>(1)
                .map_err(|e| QuoteError::Other(e.to_string()))?;
            counts.insert(status, count);
        }
        Ok(counts)
    }
}
