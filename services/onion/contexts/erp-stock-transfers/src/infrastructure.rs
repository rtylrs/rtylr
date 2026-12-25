use std::collections::{BTreeSet, HashMap};

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlConnection, MySqlPool, MySqlRow};
use sqlx::{Connection, MySql, QueryBuilder, Row, Transaction};

use crate::application::StockTransferRepository;
use crate::domain::{
    invalid_stock_transfer_error, validate_stock_transfer_input,
    validate_stock_transfer_status_transition, StockTransfer, StockTransferInput,
    StockTransferItem, INSUFFICIENT_STOCK, STOCK_TRANSFER_INVALID, STOCK_TRANSFER_NOT_FOUND,
    STOCK_TRANSFER_REFERENCE_NOT_FOUND, STOCK_TRANSFER_STATUS_RECEIVED,
};

const TRANSFER_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
     CAST(business_id AS SIGNED), CAST(from_warehouse_id AS SIGNED), \
     CAST(to_warehouse_id AS SIGNED), status, notes, \
     CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at";

const ENTRY_TRANSFER_OUT: &str = "transfer_out";
const ENTRY_TRANSFER_IN: &str = "transfer_in";

const STOCK_TRANSFER_REFERENCE_TYPE: &str = "stock_transfer";
const STOCK_TRANSFER_CHANNEL: &str = "erp";
const STOCK_TRANSFER_NOTE: &str = "stock transfer";

#[derive(Clone)]
pub struct SqlxStockTransferRepository {
    pool: MySqlPool,
}

impl SqlxStockTransferRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    async fn receive_transfer(&self, business_id: i64, id: i64) -> Result<(), String> {
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|error| error.to_string())?;
        let mut tx = begin_move(&mut conn)
            .await
            .map_err(|error| error.to_string())?;
        let row = sqlx::query(
            "SELECT CAST(from_warehouse_id AS SIGNED), CAST(to_warehouse_id AS SIGNED), status \
             FROM erp_stock_transfers \
             WHERE business_id = ? AND id = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Err(STOCK_TRANSFER_NOT_FOUND.to_string());
        };
        let from_warehouse_id = row.try_get::<i64, _>(0).map_err(|e| e.to_string())?;
        let to_warehouse_id = row.try_get::<i64, _>(1).map_err(|e| e.to_string())?;
        let current_status = row
            .try_get::<Option<String>, _>(2)
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        if current_status == STOCK_TRANSFER_STATUS_RECEIVED {
            tx.commit().await.map_err(|error| error.to_string())?;
            return Ok(());
        }
        validate_stock_transfer_status_transition(&current_status, STOCK_TRANSFER_STATUS_RECEIVED)?;

        for warehouse_id in [from_warehouse_id, to_warehouse_id] {
            require_warehouse_reference(&mut *tx, business_id, warehouse_id).await?;
        }

        let item_rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(transfer_id AS SIGNED), \
                    CAST(product_id AS SIGNED), CAST(quantity AS CHAR), CAST(created_at AS DATETIME) AS created_at \
             FROM erp_stock_transfer_items \
             WHERE transfer_id = ? ORDER BY id ASC",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(item_rows.len());
        for item_row in &item_rows {
            let product_id = item_row.try_get::<i64, _>(2).map_err(|e| e.to_string())?;
            let quantity = item_row
                .try_get::<Option<String>, _>(3)
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            items.push((product_id, quantity));
        }

        let from_location_id =
            warehouse_location_id(&mut *tx, business_id, from_warehouse_id).await?;
        let to_location_id = warehouse_location_id(&mut *tx, business_id, to_warehouse_id).await?;

        let mut quantities: HashMap<i64, f64> = HashMap::with_capacity(items.len());
        let mut product_ids: Vec<i64> = Vec::with_capacity(items.len());
        for (product_id, quantity) in items {
            if product_id <= 0 {
                return Err(STOCK_TRANSFER_INVALID.to_string());
            }
            let parsed: f64 = quantity
                .parse()
                .map_err(|error: std::num::ParseFloatError| error.to_string())?;
            if parsed <= 0.0 || !parsed.is_finite() {
                return Err(STOCK_TRANSFER_INVALID.to_string());
            }
            if !quantities.contains_key(&product_id) {
                product_ids.push(product_id);
            }
            *quantities.entry(product_id).or_insert(0.0) += parsed;
        }
        product_ids.sort();

        let products = lock_products(&mut tx, business_id, product_ids.iter().copied())
            .await
            .map_err(|error| error.to_string())?;
        let mut legs = Vec::with_capacity(product_ids.len() * 2);
        for product_id in product_ids {
            let quantity = quantities[&product_id];
            let out = Movement {
                created_by: None,
                business_id,
                location_id: from_location_id,
                product_id,
                entry_type: ENTRY_TRANSFER_OUT,
                employee: None,
                change: -quantity,
                reference_id: Some(id),
                reference_type: STOCK_TRANSFER_REFERENCE_TYPE,
                transfer_group: Some(id),
                channel: STOCK_TRANSFER_CHANNEL,
                note: STOCK_TRANSFER_NOTE,
                allow_negative: false,
            };
            let inbound = Movement {
                created_by: None,
                business_id,
                location_id: to_location_id,
                product_id,
                entry_type: ENTRY_TRANSFER_IN,
                employee: None,
                change: quantity,
                reference_id: Some(id),
                reference_type: STOCK_TRANSFER_REFERENCE_TYPE,
                transfer_group: Some(id),
                channel: STOCK_TRANSFER_CHANNEL,
                note: STOCK_TRANSFER_NOTE,
                allow_negative: true,
            };
            legs.extend(transfer_legs(out, inbound)?);
        }
        post(&mut tx, &products, &legs, References::Guarded).await?;

        sqlx::query(
            "UPDATE erp_stock_transfers SET status = ? \
             WHERE business_id = ? AND id = ? \
               AND (status IS NULL OR status <> 'received')",
        )
        .bind(STOCK_TRANSFER_STATUS_RECEIVED)
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }
}

fn format_qty(value: f64) -> String {
    format!("{value}")
}

fn parse_qty(raw: &str) -> Result<f64, String> {
    if raw.is_empty() {
        return Ok(0.0);
    }
    raw.parse::<f64>()
        .map_err(|error| format!("stock_core: failed to parse decimal: {error}"))
}

fn parse_decimal_fallback(raw: &str) -> f64 {
    if raw.is_empty() {
        return 0.0;
    }
    raw.parse::<f64>().unwrap_or(0.0)
}

fn null_str(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn stock_transfer_from_row(row: &MySqlRow) -> Result<StockTransfer, String> {
    Ok(StockTransfer {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
        from_warehouse_id: row.try_get::<i64, _>(3).map_err(|e| e.to_string())?,
        to_warehouse_id: row.try_get::<i64, _>(4).map_err(|e| e.to_string())?,
        status: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        notes: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        items: Vec::new(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(|e| e.to_string())?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(|e| e.to_string())?,
    })
}

fn stock_transfer_item_from_row(row: &MySqlRow) -> Result<StockTransferItem, String> {
    let quantity = row
        .try_get::<Option<String>, _>(3)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    Ok(StockTransferItem {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        transfer_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        product_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
        quantity: parse_decimal_fallback(&quantity),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(4)
            .map_err(|e| e.to_string())?,
    })
}

async fn get_transfer_items_batch(
    conn: &mut MySqlConnection,
    transfer_ids: &[i64],
) -> Result<HashMap<i64, Vec<StockTransferItem>>, String> {
    if transfer_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let placeholders = vec!["?"; transfer_ids.len()].join(",");
    let query = format!(
        "SELECT CAST(id AS SIGNED), CAST(transfer_id AS SIGNED), \
                CAST(product_id AS SIGNED), CAST(quantity AS CHAR), CAST(created_at AS DATETIME) AS created_at \
         FROM erp_stock_transfer_items \
         WHERE transfer_id IN ({placeholders}) ORDER BY id ASC"
    );
    let mut statement = sqlx::query(sqlx::AssertSqlSafe(query.as_str()));
    for transfer_id in transfer_ids {
        statement = statement.bind(*transfer_id);
    }
    let rows = statement
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| error.to_string())?;
    let mut result: HashMap<i64, Vec<StockTransferItem>> = HashMap::new();
    for row in rows {
        let item = stock_transfer_item_from_row(&row)?;
        result.entry(item.transfer_id).or_default().push(item);
    }
    Ok(result)
}

#[async_trait]
impl StockTransferRepository for SqlxStockTransferRepository {
    async fn list_stock_transfers(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<StockTransfer>, bool), String> {
        let query = format!(
            "SELECT {TRANSFER_COLUMNS} FROM erp_stock_transfers \
             WHERE business_id = ? ORDER BY erp_stock_transfers.created_at DESC, erp_stock_transfers.id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(i64::from(limit) + 1)
            .bind(i64::from(offset))
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let mut transfers = Vec::with_capacity(rows.len());
        for row in rows {
            transfers.push(stock_transfer_from_row(&row)?);
        }
        let limit = usize::try_from(limit).unwrap_or(0);
        let has_more = transfers.len() > limit;
        if has_more {
            transfers.truncate(limit);
        }
        if !transfers.is_empty() {
            let ids = transfers
                .iter()
                .map(|transfer| transfer.id)
                .collect::<Vec<_>>();
            let mut conn = self
                .pool
                .acquire()
                .await
                .map_err(|error| error.to_string())?;
            let mut items_by_transfer = get_transfer_items_batch(&mut conn, &ids).await?;
            for transfer in &mut transfers {
                transfer.items = items_by_transfer.remove(&transfer.id).unwrap_or_default();
            }
        }
        Ok((transfers, has_more))
    }

    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<StockTransfer, String> {
        let query = format!(
            "SELECT {TRANSFER_COLUMNS} FROM erp_stock_transfers \
             WHERE business_id = ? AND id = ? ORDER BY id ASC LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Err(STOCK_TRANSFER_NOT_FOUND.to_string());
        };
        let mut transfer = stock_transfer_from_row(&row)?;
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|error| error.to_string())?;
        let mut items_by_transfer = get_transfer_items_batch(&mut conn, &[transfer.id]).await?;
        transfer.items = items_by_transfer.remove(&transfer.id).unwrap_or_default();
        Ok(transfer)
    }

    async fn create_stock_transfer(
        &self,
        business_id: i64,
        input: &StockTransferInput,
    ) -> Result<i64, String> {
        if let Err(detail) = validate_stock_transfer_input(input) {
            return Err(invalid_stock_transfer_error(&detail));
        }
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        validate_transfer_references(&mut *tx, business_id, input).await?;
        let result = sqlx::query(
            "INSERT INTO erp_stock_transfers \
               (owner_id, business_id, from_warehouse_id, to_warehouse_id, status, notes) \
             VALUES (?, ?, ?, ?, 'draft', ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(input.from_warehouse_id)
        .bind(input.to_warehouse_id)
        .bind(null_str(&input.notes))
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let transfer_id = result.last_insert_id() as i64;
        for batch in input.items.chunks(500) {
            QueryBuilder::<MySql>::new(
                "INSERT INTO erp_stock_transfer_items (transfer_id, product_id, quantity) ",
            )
            .push_values(batch, |mut row, item| {
                row.push_bind(transfer_id)
                    .push_bind(item.product_id)
                    .push_bind(format_qty(item.quantity));
            })
            .build()
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        }
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(transfer_id)
    }

    async fn update_stock_transfer_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), String> {
        if status == STOCK_TRANSFER_STATUS_RECEIVED {
            return self.receive_transfer(business_id, id).await;
        }
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let row = sqlx::query(
            "SELECT CAST(from_warehouse_id AS SIGNED), CAST(to_warehouse_id AS SIGNED), status \
             FROM erp_stock_transfers \
             WHERE business_id = ? AND id = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Err(STOCK_TRANSFER_NOT_FOUND.to_string());
        };
        let current_status = row
            .try_get::<Option<String>, _>(2)
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        validate_stock_transfer_status_transition(&current_status, status)?;
        if current_status == status {
            tx.commit().await.map_err(|error| error.to_string())?;
            return Ok(());
        }
        sqlx::query(
            "UPDATE erp_stock_transfers SET status = ? \
             WHERE business_id = ? AND id = ? \
               AND (status IS NULL OR status <> 'received')",
        )
        .bind(status)
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }
}

async fn validate_transfer_references(
    conn: &mut MySqlConnection,
    business_id: i64,
    input: &StockTransferInput,
) -> Result<(), String> {
    for warehouse_id in [input.from_warehouse_id, input.to_warehouse_id] {
        require_warehouse_reference(conn, business_id, warehouse_id).await?;
    }
    let ids = input
        .items
        .iter()
        .map(|item| item.product_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    for batch in ids.chunks(500) {
        let mut query =
            QueryBuilder::<MySql>::new("SELECT COUNT(*) FROM erp_products WHERE business_id = ");
        query.push_bind(business_id).push(" AND id IN (");
        let mut list = query.separated(",");
        for id in batch {
            list.push_bind(*id);
        }
        let found: i64 = query
            .push(")")
            .build_query_scalar()
            .fetch_one(&mut *conn)
            .await
            .map_err(|error| error.to_string())?;
        if found != batch.len() as i64 {
            return Err(STOCK_TRANSFER_REFERENCE_NOT_FOUND.to_string());
        }
    }
    Ok(())
}

/// Starts a transaction that moves stock between two places.
///
/// It uses up cost layers in one place and adds them in the other. By default MySQL also locks the
/// gaps around the layers it reads, so two moves could each wait to add layers in the other's gap.
/// The product locks already keep other movements of the same products out.
async fn begin_move(conn: &mut MySqlConnection) -> sqlx::Result<Transaction<'_, MySql>> {
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *conn)
        .await?;
    conn.begin().await
}

async fn require_warehouse_reference(
    conn: &mut MySqlConnection,
    business_id: i64,
    warehouse_id: i64,
) -> Result<(), String> {
    let row = sqlx::query(
        "SELECT CAST(id AS SIGNED) FROM erp_warehouses WHERE business_id = ? AND id = ?",
    )
    .bind(business_id)
    .bind(warehouse_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| error.to_string())?;
    if row.is_none() {
        return Err(STOCK_TRANSFER_REFERENCE_NOT_FOUND.to_string());
    }
    Ok(())
}

async fn warehouse_location_id(
    conn: &mut MySqlConnection,
    business_id: i64,
    warehouse_id: i64,
) -> Result<i64, String> {
    if warehouse_id <= 0 {
        return Err(format!("warehouse not found: {warehouse_id}"));
    }
    let row = sqlx::query("SELECT CAST(business_id AS SIGNED) FROM erp_warehouses WHERE id = ?")
        .bind(warehouse_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| format!("stock_core: read warehouse business: {error}"))?;
    let Some(row) = row else {
        return Err(format!("warehouse not found: {warehouse_id}"));
    };
    let warehouse_business_id = row.try_get::<i64, _>(0).map_err(|e| e.to_string())?;
    if warehouse_business_id != business_id {
        return Err(format!("warehouse not found: {warehouse_id}"));
    }
    let lookup = sqlx::query(
        "SELECT CAST(id AS SIGNED) FROM stock_locations \
         WHERE owner_id = ? AND business_id = ? \
           AND source_table = 'erp_warehouses' AND source_id = ? LIMIT 1",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(warehouse_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: lookup warehouse location: {error}"))?;
    if let Some(row) = lookup {
        return row.try_get::<i64, _>(0).map_err(|e| e.to_string());
    }
    sqlx::query(
        "INSERT INTO stock_locations \
           (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active) \
         SELECT ?, ?, 'warehouse', 'erp_warehouses', w.id, w.name, FALSE, w.is_active \
         FROM erp_warehouses w WHERE w.id = ? \
         ON DUPLICATE KEY UPDATE source_id = VALUES(source_id)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(warehouse_id)
    .execute(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: create warehouse location: {error}"))?;
    let row = sqlx::query(
        "SELECT CAST(id AS SIGNED) FROM stock_locations \
         WHERE owner_id = ? AND business_id = ? \
           AND source_table = 'erp_warehouses' AND source_id = ? LIMIT 1",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(warehouse_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: re-read warehouse location: {error}"))?;
    row.try_get::<i64, _>(0).map_err(|e| e.to_string())
}

#[derive(Clone, Copy)]
struct Movement<'a> {
    created_by: Option<i64>,
    employee: Option<i64>,
    business_id: i64,
    location_id: i64,
    product_id: i64,
    entry_type: &'a str,
    change: f64,
    reference_id: Option<i64>,
    reference_type: &'a str,
    transfer_group: Option<i64>,
    channel: &'a str,
    note: &'a str,
    allow_negative: bool,
}
pub mod pos;
use pos::native_location;
pub mod adjustment;
mod batch;
use batch::{lock_products, post, Cost, Entry, Posted, Products, References};

pub async fn settings_default_location_id(
    conn: &mut MySqlConnection,
    business_id: i64,
) -> Result<i64, String> {
    let warehouse_id = sqlx::query_scalar::<_, i64>(
        "SELECT w.id FROM erp_business_settings s \
         JOIN erp_warehouses w ON w.id = s.default_warehouse_id AND w.business_id = s.business_id \
         WHERE s.business_id = ? AND COALESCE(w.is_active, 1) = 1 LIMIT 1",
    )
    .bind(business_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: read settings default warehouse: {error}"))?;
    if let Some(warehouse_id) = warehouse_id {
        return warehouse_location_id(conn, business_id, warehouse_id).await;
    }
    native_location(conn, business_id, 0)
        .await
        .map_err(|error| format!("stock_core: create default location: {error}"))
}

/// Moves the products of a store order together. The caller holds the order's row lock.
pub async fn apply_store_order_stock(
    conn: &mut MySqlConnection,
    business_id: i64,
    location_id: i64,
    order_id: i64,
    entry_type: &str,
    note: &str,
    changes: &[(i64, f64)],
) -> Result<(), String> {
    let products = lock_products(conn, business_id, changes.iter().map(|(id, _)| *id))
        .await
        .map_err(|error| format!("stock_core: lock products: {error}"))?;
    let entries = changes
        .iter()
        .map(|&(product_id, change)| {
            Entry::from(Movement {
                created_by: None,
                employee: None,
                business_id,
                location_id,
                product_id,
                entry_type,
                change,
                reference_id: Some(order_id),
                reference_type: "store_order",
                transfer_group: None,
                channel: "erp",
                note,
                allow_negative: false,
            })
        })
        .collect::<Vec<_>>();
    post(conn, &products, &entries, References::Guarded)
        .await
        .map(|_| ())
}

async fn single_movement(conn: &mut MySqlConnection, m: &Movement<'_>) -> Result<Posted, String> {
    let products = lock_products(conn, m.business_id, [m.product_id])
        .await
        .map_err(|error| format!("stock_core: lock product: {error}"))?;
    post_one(conn, &products, m).await
}

async fn post_one(
    conn: &mut MySqlConnection,
    products: &Products,
    m: &Movement<'_>,
) -> Result<Posted, String> {
    post(conn, products, &[Entry::from(*m)], References::Guarded)
        .await?
        .pop()
        .ok_or_else(|| "stock_core: movement was not applied".to_string())
}

#[derive(Clone, Copy)]
struct CostSlice {
    quantity: f64,
    unit_cost: f64,
}

async fn ensure_stock_level_row(
    conn: &mut MySqlConnection,
    business_id: i64,
    location_id: i64,
    product_id: i64,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO stock_levels (owner_id, business_id, location_id, product_id, on_hand) \
         VALUES (?, ?, ?, ?, 0) ON DUPLICATE KEY UPDATE on_hand = on_hand",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(location_id)
    .bind(product_id)
    .execute(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: ensure level row: {error}"))?;
    Ok(())
}

/// The two legs of a transfer, checked and ready to post together.
fn transfer_legs<'a>(out: Movement<'a>, inbound: Movement<'a>) -> Result<[Entry<'a>; 2], String> {
    if out.product_id != inbound.product_id || out.business_id != inbound.business_id {
        return Err(
            "stock_core: transfer legs must move the same product for the same business"
                .to_string(),
        );
    }
    if out.location_id == inbound.location_id {
        return Err("stock_core: transfer source and destination must differ".to_string());
    }
    if out.change >= 0.0 || inbound.change != -out.change {
        return Err("stock_core: transfer legs must move the same positive quantity".to_string());
    }
    Ok([
        out.into(),
        Entry {
            cost: Cost::Carried,
            ..inbound.into()
        },
    ])
}

fn inbound_layer_quantity(before: f64, after: f64) -> f64 {
    after.max(0.0) - before.max(0.0)
}

fn fifo_layer_consumption(available: &[f64], quantity: f64) -> Vec<f64> {
    let mut consumption = vec![0.0; available.len()];
    if quantity <= 0.0 {
        return consumption;
    }
    let mut remaining = quantity;
    for (index, layer_quantity) in available.iter().enumerate() {
        if remaining <= 0.0 {
            break;
        }
        if *layer_quantity <= 0.0 {
            continue;
        }
        let consumed = layer_quantity.min(remaining);
        consumption[index] = consumed;
        remaining -= consumed;
    }
    consumption
}
