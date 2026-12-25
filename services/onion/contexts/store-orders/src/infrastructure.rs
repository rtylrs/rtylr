use async_trait::async_trait;
use chrono::{NaiveDateTime, Utc};
use onion_erp_stock_transfers::domain::INSUFFICIENT_STOCK;
use onion_erp_stock_transfers::infrastructure::{
    apply_store_order_stock, settings_default_location_id,
};
use onion_platform::booking_outbox::format_rfc3339_nano;
use onion_platform::json::encode_go_json;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::mysql::{MySqlConnection, MySqlPool, MySqlRow};
use sqlx::{MySql, QueryBuilder, Row};
use std::collections::{BTreeSet, HashMap};

use crate::application::StoreOrderRepository;
use crate::domain::{
    StoreOrder, StoreOrderDetail, StoreOrderError, StoreOrderInput, StoreOrderItem,
    StoreOrderItemInput,
};

const CUSTOMER_CONTACT_CAPTURED: &str = "customer_contact_captured";

#[derive(Clone)]
pub struct SqlxStoreOrderRepository {
    pool: MySqlPool,
}

impl SqlxStoreOrderRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[derive(Serialize)]
struct CustomerContactCaptured<'a> {
    name: &'a str,
    email: &'a str,
    phone: &'a str,
    total_spent: f64,
    count_visit: bool,
}

fn optional(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn optional_json(value: &str) -> &str {
    if value.is_empty() {
        "{}"
    } else {
        value
    }
}

fn format_price(value: f64) -> String {
    format!("{value:.2}")
}

fn decimal_cents(value: &str) -> Result<i64, ()> {
    let amount = value.parse::<f64>().map_err(|_| ())?;
    if !amount.is_finite() {
        return Err(());
    }
    Ok((amount * 100.0).round() as i64)
}

fn cents_to_float(cents: i64) -> f64 {
    cents as f64 / 100.0
}

fn parse_monetary(value: Option<String>) -> f64 {
    value
        .filter(|text| !text.is_empty())
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn contact_payload(
    name: &str,
    email: &str,
    phone: &str,
    total_spent: f64,
    count_visit: bool,
) -> Result<String, String> {
    let payload = CustomerContactCaptured {
        name,
        email,
        phone,
        total_spent,
        count_visit,
    };
    let encoded = encode_go_json(&payload).map_err(|error| error.to_string())?;
    let mut text = String::from_utf8(encoded).map_err(|error| error.to_string())?;
    if text.ends_with('\n') {
        text.pop();
    }
    Ok(text)
}

fn contact_dedupe_key(subject_type: &str, subject_id: i64, payload: &str) -> String {
    let digest = Sha256::digest(payload.as_bytes());
    let mut hex = String::with_capacity(24);
    for byte in digest.iter().take(12) {
        hex.push_str(&format!("{byte:02x}"));
    }
    format!("customer-contact:{subject_type}:{subject_id}:{hex}")
}

async fn publish_erp_fact(
    conn: &mut MySqlConnection,
    business_id: i64,
    event_type: &str,
    subject_type: &str,
    subject_id: i64,
    payload: &str,
    dedupe_key: &str,
) -> Result<(), String> {
    if business_id <= 0 || event_type.is_empty() || subject_type.is_empty() || subject_id <= 0 {
        return Err(format!("eventbus: incomplete fact {event_type:?}"));
    }
    if serde_json::from_str::<serde_json::Value>(payload).is_err() {
        return Err(format!(
            "eventbus: encode {event_type:?}: invalid fact JSON"
        ));
    }
    if dedupe_key.len() > 191 {
        return Err("eventbus: dedupe key exceeds 191 bytes".to_string());
    }
    if dedupe_key.len() > 187 {
        return Err("erp fact dedupe key exceeds archive capacity".to_string());
    }
    sqlx::query(
        "INSERT INTO erp_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(business_id)
    .bind(event_type)
    .bind(subject_type)
    .bind(subject_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(Utc::now().naive_utc())
    .execute(&mut *conn)
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn order_from_row(row: &sqlx::mysql::MySqlRow) -> Result<StoreOrder, StoreOrderError> {
    Ok(StoreOrder {
        id: row
            .try_get::<i64, _>("id")
            .map_err(StoreOrderError::other)?,
        owner_id: row
            .try_get::<Option<i64>, _>("owner_id")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        business_id: row
            .try_get::<Option<i64>, _>("business_id")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        customer_email: row
            .try_get::<Option<String>, _>("customer_email")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        customer_name: row
            .try_get::<Option<String>, _>("customer_name")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        customer_phone: row
            .try_get::<Option<String>, _>("customer_phone")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>("status")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        subtotal: parse_monetary(
            row.try_get::<Option<String>, _>("subtotal")
                .map_err(StoreOrderError::other)?,
        ),
        tax: parse_monetary(
            row.try_get::<Option<String>, _>("tax")
                .map_err(StoreOrderError::other)?,
        ),
        shipping_cost: parse_monetary(
            row.try_get::<Option<String>, _>("shipping_cost")
                .map_err(StoreOrderError::other)?,
        ),
        total: parse_monetary(
            row.try_get::<Option<String>, _>("total")
                .map_err(StoreOrderError::other)?,
        ),
        shipping_address: row
            .try_get::<Option<String>, _>("shipping_address")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        notes: row
            .try_get::<Option<String>, _>("notes")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>("created_at")
            .map_err(StoreOrderError::other)?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>("updated_at")
            .map_err(StoreOrderError::other)?,
    })
}

fn item_from_row(row: &sqlx::mysql::MySqlRow) -> Result<StoreOrderItem, StoreOrderError> {
    Ok(StoreOrderItem {
        id: row
            .try_get::<i64, _>("id")
            .map_err(StoreOrderError::other)?,
        order_id: row
            .try_get::<i64, _>("order_id")
            .map_err(StoreOrderError::other)?,
        product_id: row
            .try_get::<Option<i64>, _>("product_id")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        name: row
            .try_get::<Option<String>, _>("name")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default(),
        quantity: row
            .try_get::<Option<i32>, _>("quantity")
            .map_err(StoreOrderError::other)?
            .map(i64::from)
            .unwrap_or_default(),
        price: parse_monetary(
            row.try_get::<Option<String>, _>("price")
                .map_err(StoreOrderError::other)?,
        ),
        total: parse_monetary(
            row.try_get::<Option<String>, _>("total")
                .map_err(StoreOrderError::other)?,
        ),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>("created_at")
            .map_err(StoreOrderError::other)?,
    })
}

const ORDER_COLUMNS: &str = "CAST(id AS SIGNED) AS id, CAST(owner_id AS SIGNED) AS owner_id, \
    CAST(business_id AS SIGNED) AS business_id, customer_email, customer_name, customer_phone, \
    status, CAST(subtotal AS CHAR) AS subtotal, CAST(tax AS CHAR) AS tax, \
    CAST(shipping_cost AS CHAR) AS shipping_cost, CAST(total AS CHAR) AS total, \
    CAST(shipping_address AS CHAR) AS shipping_address, notes, \
    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at";

fn stock_movement_for_transition(current: &str, next: &str) -> Option<&'static str> {
    if next == "confirmed"
        && !matches!(
            current,
            "confirmed" | "processing" | "shipped" | "delivered" | "completed"
        )
    {
        return Some("sale");
    }
    if (next == "cancelled" || next == "refunded")
        && !matches!(current, "pending" | "cancelled" | "refunded")
    {
        return Some("return");
    }
    None
}

fn validate_order_status_transition(current: &str, next: &str) -> Result<(), StoreOrderError> {
    if !matches!(
        next,
        "pending"
            | "confirmed"
            | "processing"
            | "shipped"
            | "delivered"
            | "cancelled"
            | "refunded"
            | "completed"
    ) {
        return Err(StoreOrderError::InvalidStatus);
    }
    if current == next || next == "cancelled" || next == "refunded" {
        return Ok(());
    }
    if current == "pending" && next != "confirmed" {
        return Err(StoreOrderError::InvalidStatus);
    }
    if (current == "cancelled" || current == "refunded") && next != "confirmed" {
        return Err(StoreOrderError::InvalidStatus);
    }
    if next == "pending" {
        return Err(StoreOrderError::InvalidStatus);
    }
    if current == "completed" && next != "cancelled" && next != "refunded" {
        return Err(StoreOrderError::InvalidStatus);
    }
    Ok(())
}

/// Whether each active product of the business tracks its stock. Others are left out.
async fn tracked_products(
    conn: &mut MySqlConnection,
    business_id: i64,
    products: impl Iterator<Item = i64>,
) -> Result<HashMap<i64, bool>, StoreOrderError> {
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT id, CAST(COALESCE(track_inventory, 1) AS SIGNED) FROM erp_products \
         WHERE business_id = ",
    );
    query
        .push_bind(business_id)
        .push(" AND is_active = TRUE AND id IN (");
    let mut ids = query.separated(",");
    for id in products {
        ids.push_bind(id);
    }
    query.push(")");
    Ok(query
        .build_query_as::<(i64, i64)>()
        .fetch_all(conn)
        .await
        .map_err(StoreOrderError::other)?
        .into_iter()
        .map(|(id, tracked)| (id, tracked != 0))
        .collect())
}

async fn catalog_products(
    conn: &mut MySqlConnection,
    business_id: i64,
    items: &[StoreOrderItemInput],
) -> Result<HashMap<i64, MySqlRow>, StoreOrderError> {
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
            "SELECT CAST(id AS SIGNED) AS id, name, CAST(sale_price AS CHAR) AS sale_price, \
                    CAST(tax_rate AS CHAR) AS tax_rate, \
                    CAST(COALESCE(is_supply, FALSE) AS SIGNED) AS is_supply \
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
            .fetch_all(&mut *conn)
            .await
            .map_err(StoreOrderError::other)?;
        for row in rows {
            let id = row
                .try_get::<i64, _>("id")
                .map_err(StoreOrderError::other)?;
            products.insert(id, row);
        }
    }
    Ok(products)
}

async fn price_order_input(
    conn: &mut MySqlConnection,
    business_id: i64,
    mut input: StoreOrderInput,
) -> Result<StoreOrderInput, StoreOrderError> {
    if input.shipping_cost < 0.0 {
        return Err(StoreOrderError::InvalidAmount);
    }
    if input.items.is_empty() {
        input.status = "pending".to_string();
        return Ok(input);
    }
    let mut subtotal_cents: i64 = 0;
    let mut tax_cents: i64 = 0;
    let mut shipping_cents: i64 = 0;
    if input.shipping_cost > 0.0 {
        let value = format_price(input.shipping_cost);
        match decimal_cents(&value) {
            Ok(cents) if cents >= 0 => shipping_cents = cents,
            _ => return Err(StoreOrderError::InvalidAmount),
        }
    }
    let products = catalog_products(conn, business_id, &input.items).await?;
    let mut priced_items = Vec::with_capacity(input.items.len());
    for requested in &input.items {
        if requested.product_id <= 0 {
            priced_items.push(requested.clone());
            continue;
        }
        if requested.quantity <= 0 {
            return Err(StoreOrderError::InvalidAmount);
        }
        let Some(row) = products.get(&requested.product_id) else {
            return Err(StoreOrderError::other(format!(
                "store order product {} is unavailable",
                requested.product_id
            )));
        };
        let is_supply = row
            .try_get::<Option<i64>, _>("is_supply")
            .map_err(StoreOrderError::other)?
            .map(|value| value != 0)
            .unwrap_or(false);
        if is_supply {
            return Err(StoreOrderError::other(format!(
                "store order product {} is unavailable",
                requested.product_id
            )));
        }
        let sale_price = row
            .try_get::<Option<String>, _>("sale_price")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default();
        let unit_cents = decimal_cents(&sale_price).map_err(|_| {
            StoreOrderError::other(format!(
                "invalid catalog price for product {}",
                requested.product_id
            ))
        })?;
        if unit_cents < 0 {
            return Err(StoreOrderError::other(format!(
                "invalid catalog price for product {}",
                requested.product_id
            )));
        }
        let tax_raw = row
            .try_get::<Option<String>, _>("tax_rate")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default();
        let tax_rate = tax_raw.parse::<f64>().map_err(|_| {
            StoreOrderError::other(format!(
                "invalid catalog tax for product {}",
                requested.product_id
            ))
        })?;
        if !tax_rate.is_finite() || tax_rate < 0.0 {
            return Err(StoreOrderError::other(format!(
                "invalid catalog tax for product {}",
                requested.product_id
            )));
        }
        let line_cents = unit_cents.wrapping_mul(requested.quantity);
        subtotal_cents = subtotal_cents.wrapping_add(line_cents);
        tax_cents = tax_cents.wrapping_add((line_cents as f64 * tax_rate / 100.0).round() as i64);
        let name = row
            .try_get::<Option<String>, _>("name")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default();
        priced_items.push(StoreOrderItemInput {
            product_id: requested.product_id,
            name,
            quantity: requested.quantity,
            price: cents_to_float(unit_cents),
            total: cents_to_float(line_cents),
        });
    }
    input.items = priced_items;
    input.subtotal = cents_to_float(subtotal_cents);
    input.tax = cents_to_float(tax_cents);
    input.shipping_cost = cents_to_float(shipping_cents);
    input.total = cents_to_float(
        subtotal_cents
            .wrapping_add(tax_cents)
            .wrapping_add(shipping_cents),
    );
    input.status = "pending".to_string();
    Ok(input)
}

#[async_trait]
impl StoreOrderRepository for SqlxStoreOrderRepository {
    async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<StoreOrder>, StoreOrderError> {
        let query = format!(
            "SELECT {ORDER_COLUMNS} FROM store_orders \
             WHERE business_id = ? ORDER BY store_orders.created_at DESC, store_orders.id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(i64::from(limit))
            .bind(i64::from(offset))
            .fetch_all(&self.pool)
            .await
            .map_err(StoreOrderError::other)?;
        let mut orders = Vec::with_capacity(rows.len());
        for row in rows {
            orders.push(order_from_row(&row)?);
        }
        Ok(orders)
    }

    async fn count(&self, business_id: i64) -> Result<i64, StoreOrderError> {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM store_orders WHERE business_id = ?")
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(StoreOrderError::other)
    }

    async fn get_detail(
        &self,
        business_id: i64,
        order_id: i64,
    ) -> Result<StoreOrderDetail, StoreOrderError> {
        let query =
            format!("SELECT {ORDER_COLUMNS} FROM store_orders WHERE business_id = ? AND id = ?");
        let order = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(order_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(StoreOrderError::other)?;
        let Some(order) = order else {
            return Err(StoreOrderError::Missing);
        };
        let item_rows = sqlx::query(
            "SELECT CAST(store_order_items.id AS SIGNED) AS id, \
                    CAST(store_order_items.order_id AS SIGNED) AS order_id, \
                    CAST(store_order_items.product_id AS SIGNED) AS product_id, \
                    store_order_items.name, store_order_items.quantity, \
                    CAST(store_order_items.price AS CHAR) AS price, \
                    CAST(store_order_items.total AS CHAR) AS total, \
                    CAST(store_order_items.created_at AS DATETIME) AS created_at \
             FROM store_order_items \
             INNER JOIN store_orders ON store_order_items.order_id = store_orders.id \
             WHERE store_orders.business_id = ? AND store_order_items.order_id = ? \
             ORDER BY store_order_items.id ASC LIMIT 500",
        )
        .bind(business_id)
        .bind(order_id)
        .fetch_all(&self.pool)
        .await
        .map_err(StoreOrderError::other)?;
        let mut items = Vec::with_capacity(item_rows.len());
        for row in item_rows {
            items.push(item_from_row(&row)?);
        }
        Ok(StoreOrderDetail {
            order: order_from_row(&order)?,
            items,
        })
    }

    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: StoreOrderInput,
    ) -> Result<i64, StoreOrderError> {
        let mut tx = self.pool.begin().await.map_err(StoreOrderError::other)?;
        let input = price_order_input(&mut tx, business_id, input).await?;
        let result = sqlx::query(
            "INSERT INTO store_orders \
               (owner_id, business_id, customer_email, customer_name, customer_phone, status, \
                subtotal, tax, shipping_cost, total, shipping_address, notes) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(optional(&input.customer_email))
        .bind(optional(&input.customer_name))
        .bind(optional(&input.customer_phone))
        .bind("pending")
        .bind(format_price(input.subtotal))
        .bind(format_price(input.tax))
        .bind(format_price(input.shipping_cost))
        .bind(format_price(input.total))
        .bind(optional_json(&input.shipping_address))
        .bind(optional(&input.notes))
        .execute(&mut *tx)
        .await
        .map_err(StoreOrderError::other)?;
        let id = result.last_insert_id() as i64;
        for batch in input.items.chunks(500) {
            QueryBuilder::<MySql>::new(
                "INSERT INTO store_order_items \
                   (order_id, product_id, name, quantity, price, total) ",
            )
            .push_values(batch, |mut row, item| {
                row.push_bind(id)
                    .push_bind((item.product_id != 0).then_some(item.product_id))
                    .push_bind(&item.name)
                    .push_bind(item.quantity as i32)
                    .push_bind(format_price(item.price))
                    .push_bind(format_price(item.total));
            })
            .build()
            .execute(&mut *tx)
            .await
            .map_err(StoreOrderError::other)?;
        }
        if business_id > 0
            && (!input.customer_email.trim().is_empty() || !input.customer_phone.trim().is_empty())
        {
            let payload = contact_payload(
                &input.customer_name,
                &input.customer_email,
                &input.customer_phone,
                0.0,
                false,
            )
            .map_err(StoreOrderError::other)?;
            let payload =
                onion_platform::booking_outbox::with_opt_in(payload, input.marketing_opt_in);
            let dedupe = contact_dedupe_key("store_order", id, &payload);
            publish_erp_fact(
                &mut tx,
                business_id,
                CUSTOMER_CONTACT_CAPTURED,
                "store_order",
                id,
                &payload,
                &dedupe,
            )
            .await
            .map_err(StoreOrderError::other)?;
        }
        tx.commit().await.map_err(StoreOrderError::other)?;
        Ok(id)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: StoreOrderInput,
    ) -> Result<(), StoreOrderError> {
        let mut tx = self.pool.begin().await.map_err(StoreOrderError::other)?;
        let current = sqlx::query(
            "SELECT status, CAST(total AS CHAR) AS total FROM store_orders \
             WHERE business_id = ? AND id = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(StoreOrderError::other)?;
        let Some(current) = current else {
            return Err(StoreOrderError::other("sql: no rows in result set"));
        };
        let current_status = current
            .try_get::<Option<String>, _>("status")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default();
        let current_total = current
            .try_get::<Option<String>, _>("total")
            .map_err(StoreOrderError::other)?
            .unwrap_or_default();
        let next_status = {
            let trimmed = input.status.trim().to_lowercase();
            if trimmed.is_empty() {
                current_status.clone()
            } else {
                trimmed
            }
        };
        validate_order_status_transition(&current_status, &next_status)?;

        if let Some(entry_kind) = stock_movement_for_transition(&current_status, &next_status) {
            let location_id = settings_default_location_id(&mut tx, business_id)
                .await
                .map_err(StoreOrderError::other)?;
            let item_rows = sqlx::query(
                "SELECT store_order_items.product_id, store_order_items.quantity \
                 FROM store_order_items \
                 INNER JOIN store_orders ON store_order_items.order_id = store_orders.id \
                 WHERE store_orders.business_id = ? AND store_order_items.order_id = ? \
                 ORDER BY store_order_items.id ASC LIMIT 500 FOR UPDATE",
            )
            .bind(business_id)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(StoreOrderError::other)?;
            let mut quantities = std::collections::BTreeMap::<i64, f64>::new();
            for row in item_rows {
                let product_id = row
                    .try_get::<Option<i64>, _>("product_id")
                    .map_err(StoreOrderError::other)?
                    .unwrap_or_default();
                let quantity = row
                    .try_get::<Option<i32>, _>("quantity")
                    .map_err(StoreOrderError::other)?
                    .unwrap_or_default();
                if product_id > 0 && quantity > 0 {
                    *quantities.entry(product_id).or_insert(0.0) += f64::from(quantity);
                }
            }
            let tracked = if quantities.is_empty() {
                HashMap::new()
            } else {
                tracked_products(&mut tx, business_id, quantities.keys().copied()).await?
            };
            // Products before a missing one still move first, so a shortage there is reported.
            let missing = quantities.keys().find(|id| !tracked.contains_key(id));
            let (entry_type, sign, note) = if entry_kind == "return" {
                ("return", 1.0, "store order cancellation/refund")
            } else {
                ("sale", -1.0, "store order confirmation")
            };
            let changes = quantities
                .iter()
                .take_while(|(id, _)| Some(*id) != missing)
                .filter(|(id, _)| tracked[id])
                .map(|(id, quantity)| (*id, sign * quantity))
                .collect::<Vec<_>>();
            apply_store_order_stock(
                &mut tx,
                business_id,
                location_id,
                id,
                entry_type,
                note,
                &changes,
            )
            .await
            .map_err(|error| {
                if error == INSUFFICIENT_STOCK {
                    StoreOrderError::InsufficientStock
                } else {
                    StoreOrderError::other(format!("apply store order stock movement: {error}"))
                }
            })?;
            if let Some(product_id) = missing {
                return Err(StoreOrderError::other(format!(
                    "store order product {product_id} not found for business {business_id}"
                )));
            }
        }

        sqlx::query(
            "UPDATE store_orders SET customer_email = ?, customer_name = ?, \
                    customer_phone = ?, status = ?, shipping_address = ?, notes = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(optional(&input.customer_email))
        .bind(optional(&input.customer_name))
        .bind(optional(&input.customer_phone))
        .bind(&next_status)
        .bind(optional_json(&input.shipping_address))
        .bind(optional(&input.notes))
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(StoreOrderError::other)?;

        let updated_at = format_rfc3339_nano(Utc::now());
        let has_contact =
            !input.customer_email.trim().is_empty() || !input.customer_phone.trim().is_empty();
        if business_id > 0 && has_contact {
            let payload = contact_payload(
                &input.customer_name,
                &input.customer_email,
                &input.customer_phone,
                0.0,
                false,
            )
            .map_err(StoreOrderError::other)?;
            let dedupe = format!("store_order_contact:{id}:{updated_at}");
            publish_erp_fact(
                &mut tx,
                business_id,
                CUSTOMER_CONTACT_CAPTURED,
                "store_order_contact",
                id,
                &payload,
                &dedupe,
            )
            .await
            .map_err(StoreOrderError::other)?;
        }
        if next_status == "confirmed"
            && current_status != "confirmed"
            && business_id > 0
            && has_contact
        {
            let total = current_total.parse::<f64>().map_err(|error| {
                StoreOrderError::other(format!(
                    "parse store order total {current_total:?}: {error}"
                ))
            })?;
            let payload = contact_payload(
                &input.customer_name,
                &input.customer_email,
                &input.customer_phone,
                total,
                true,
            )
            .map_err(StoreOrderError::other)?;
            let dedupe = format!("store_order_purchase:{id}:{updated_at}");
            publish_erp_fact(
                &mut tx,
                business_id,
                CUSTOMER_CONTACT_CAPTURED,
                "store_order_purchase",
                id,
                &payload,
                &dedupe,
            )
            .await
            .map_err(StoreOrderError::other)?;
        }
        tx.commit().await.map_err(StoreOrderError::other)?;
        Ok(())
    }
}
