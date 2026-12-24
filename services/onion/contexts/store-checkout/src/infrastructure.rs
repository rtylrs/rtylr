use async_trait::async_trait;
use chrono::Utc;
use onion_platform::booking_outbox::{contact_dedupe_key, go_json_string, with_opt_in};
use serde::{Deserialize, Serialize};
use sqlx::mysql::{MySqlPool, MySqlRow, MySqlTransaction};
use sqlx::{MySql, QueryBuilder, Row};
use std::collections::{BTreeSet, HashMap};

use crate::application::CheckoutRepository;
use crate::domain::CheckoutCreateInput;

const OUTBOX_EVENT_TYPE: &str = "customer_contact_captured";

#[derive(Clone)]
pub struct SqlxCheckoutRepository {
    pool: MySqlPool,
}

impl SqlxCheckoutRepository {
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

#[derive(Deserialize, Default)]
struct CheckoutItem {
    #[serde(default)]
    product_id: i64,
    #[serde(default)]
    quantity: i64,
    #[serde(default)]
    qty: i64,
}

#[derive(Serialize)]
struct PricedCheckoutItem {
    product_id: i64,
    quantity: i64,
    name: String,
    price: String,
    total: String,
}

fn decimal_cents(value: &str) -> Result<i64, String> {
    let amount = value.parse::<f64>().map_err(|error| error.to_string())?;
    if !amount.is_finite() {
        return Err("invalid decimal amount".to_string());
    }
    Ok((amount * 100.0).round() as i64)
}

fn cents_string(cents: i64) -> String {
    format!("{:.2}", cents as f64 / 100.0)
}

fn format_price(value: f64) -> String {
    format!("{value:.2}")
}

fn go_float_string(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

async fn sales_products(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    items: &[CheckoutItem],
) -> Result<HashMap<i64, MySqlRow>, String> {
    let ids = items
        .iter()
        .map(|item| item.product_id)
        .filter(|id| *id > 0)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let mut products = HashMap::with_capacity(ids.len());
    for batch in ids.chunks(500) {
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT name, CAST(sale_price AS CHAR), CAST(COALESCE(tax_rate, 0) AS CHAR), \
                    CAST(id AS SIGNED) \
             FROM erp_products WHERE is_active = TRUE AND business_id = ",
        );
        query.push_bind(business_id).push(" AND id IN (");
        let mut list = query.separated(",");
        for id in batch {
            list.push_bind(*id);
        }
        let rows = query
            .push(")")
            .build()
            .fetch_all(&mut **tx)
            .await
            .map_err(|error| error.to_string())?;
        for row in rows {
            products.insert(row.try_get::<i64, _>(3).map_err(|e| e.to_string())?, row);
        }
    }
    Ok(products)
}

fn sales_product(
    products: &HashMap<i64, MySqlRow>,
    product_id: i64,
) -> Result<(String, String, String), String> {
    let Some(row) = products.get(&product_id) else {
        return Err(format!(
            "load checkout product {product_id}: sql: no rows in result set"
        ));
    };
    Ok((
        row.try_get::<String, _>(0).map_err(|e| e.to_string())?,
        row.try_get::<Option<String>, _>(1)
            .map_err(|e| e.to_string())?
            .unwrap_or_else(|| "0.00".to_string()),
        row.try_get::<Option<String>, _>(2)
            .map_err(|e| e.to_string())?
            .unwrap_or_else(|| "0".to_string()),
    ))
}

async fn price_checkout_input(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    mut input: CheckoutCreateInput,
) -> Result<CheckoutCreateInput, String> {
    if input.items.is_empty() || input.items == "null" || input.items == "[]" {
        return Ok(input);
    }
    let requested: Vec<CheckoutItem> = serde_json::from_str(&input.items)
        .map_err(|error| format!("invalid checkout items: {error}"))?;
    let mut subtotal_cents: i64 = 0;
    let mut tax_cents: i64 = 0;
    let products = sales_products(tx, business_id, &requested).await?;
    let mut priced = Vec::with_capacity(requested.len());
    for item in requested {
        let quantity = if item.quantity == 0 {
            item.qty
        } else {
            item.quantity
        };
        if item.product_id <= 0 || quantity <= 0 {
            return Err(
                "checkout items must reference positive catalog products and quantities"
                    .to_string(),
            );
        }
        let (name, price, tax) = sales_product(&products, item.product_id)?;
        let unit_cents = decimal_cents(&price)?;
        if unit_cents < 0 {
            return Err(format!(
                "invalid catalog price for product {}",
                item.product_id
            ));
        }
        let tax_rate = tax
            .parse::<f64>()
            .map_err(|_| format!("invalid catalog tax for product {}", item.product_id))?;
        if !tax_rate.is_finite() || tax_rate < 0.0 {
            return Err(format!(
                "invalid catalog tax for product {}",
                item.product_id
            ));
        }
        let line_cents = unit_cents * quantity;
        subtotal_cents += line_cents;
        tax_cents += (line_cents as f64 * tax_rate / 100.0).round() as i64;
        priced.push(PricedCheckoutItem {
            product_id: item.product_id,
            quantity,
            name,
            price: cents_string(unit_cents),
            total: cents_string(line_cents),
        });
    }
    let encoded =
        onion_platform::json::encode_go_json(&priced).map_err(|error| error.to_string())?;
    let mut encoded = String::from_utf8(encoded).map_err(|error| error.to_string())?;
    if encoded.ends_with('\n') {
        encoded.pop();
    }
    input.items = encoded;
    input.subtotal = subtotal_cents as f64 / 100.0;
    input.tax = tax_cents as f64 / 100.0;
    input.total = (subtotal_cents + tax_cents) as f64 / 100.0;
    Ok(input)
}

async fn insert_store_outbox(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    subject_type: &str,
    subject_id: i64,
    payload: &str,
    dedupe_key: String,
) -> Result<(), String> {
    if dedupe_key.len() > 191 {
        return Err("eventbus: dedupe key exceeds 191 bytes".to_string());
    }
    if dedupe_key.len() > 185 {
        return Err("store fact dedupe key exceeds archive capacity".to_string());
    }
    let occurred_at = Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO store_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(business_id)
    .bind(OUTBOX_EVENT_TYPE)
    .bind(subject_type)
    .bind(subject_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(occurred_at)
    .execute(&mut **tx)
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn contact_payload(email: &str, total_spent: f64, count_visit: bool) -> String {
    format!(
        "{{\"name\":\"\",\"email\":{},\"phone\":\"\",\"total_spent\":{},\"count_visit\":{}}}",
        go_json_string(email),
        go_float_string(total_spent),
        if count_visit { "true" } else { "false" },
    )
}

#[async_trait]
impl CheckoutRepository for SqlxCheckoutRepository {
    async fn create(
        &self,
        business_id: i64,
        owner_id: i64,
        input: &CheckoutCreateInput,
    ) -> Result<i64, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let input = price_checkout_input(&mut tx, business_id, input.clone()).await?;
        let result = sqlx::query(
            "INSERT INTO store_checkouts \
               (owner_id, business_id, session_id, customer_email, items, subtotal, tax, total) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(optional(&input.session_id))
        .bind(optional(&input.customer_email))
        .bind(optional(&input.items))
        .bind(format_price(input.subtotal))
        .bind(format_price(input.tax))
        .bind(format_price(input.total))
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let id = result.last_insert_id() as i64;
        if business_id > 0 && !input.customer_email.trim().is_empty() {
            let payload = with_opt_in(
                contact_payload(&input.customer_email, 0.0, false),
                input.marketing_opt_in,
            );
            let dedupe_key = contact_dedupe_key("store_checkout", id, &payload);
            insert_store_outbox(
                &mut tx,
                business_id,
                "store_checkout",
                id,
                &payload,
                dedupe_key,
            )
            .await?;
        }
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(id)
    }

    async fn complete(&self, business_id: i64, id: i64, _owner_id: i64) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let row = sqlx::query(
            "SELECT customer_email, CAST(total AS CHAR), status \
             FROM store_checkouts WHERE business_id = ? AND id = ? \
             ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(());
        };
        let customer_email: Option<String> = row
            .try_get::<Option<String>, _>(0)
            .map_err(|e| e.to_string())?;
        let total_string: String = row
            .try_get::<Option<String>, _>(1)
            .map_err(|e| e.to_string())?
            .unwrap_or_else(|| "0.00".to_string());
        let status: Option<String> = row
            .try_get::<Option<String>, _>(2)
            .map_err(|e| e.to_string())?;
        if status.as_deref() == Some("completed") {
            return Ok(());
        }
        let result = sqlx::query(
            "UPDATE store_checkouts SET status = 'completed' \
             WHERE business_id = ? AND id = ? AND status <> 'completed'",
        )
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        if result.rows_affected() == 0 {
            return Ok(());
        }
        let total = total_string
            .parse::<f64>()
            .map_err(|error| format!("parse completed checkout total {total_string:?}: {error}"))?;
        let email = customer_email.unwrap_or_default();
        if business_id > 0 && !email.trim().is_empty() {
            let payload = contact_payload(&email, total, true);
            let dedupe_key = contact_dedupe_key("store_checkout_completed", id, &payload);
            insert_store_outbox(
                &mut tx,
                business_id,
                "store_checkout_completed",
                id,
                &payload,
                dedupe_key,
            )
            .await?;
        }
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }
}
