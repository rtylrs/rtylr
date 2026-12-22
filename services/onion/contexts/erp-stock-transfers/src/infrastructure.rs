use std::collections::{BTreeSet, HashMap};

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlConnection, MySqlPool, MySqlRow};
use sqlx::{MySql, QueryBuilder, Row};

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
            transfer_tx(&mut *tx, &out, &inbound).await?;
        }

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
    let mut statement = sqlx::query(&query);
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
        let rows = sqlx::query(&query)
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
        let row = sqlx::query(&query)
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

pub async fn apply_store_order_stock_movement(
    conn: &mut MySqlConnection,
    business_id: i64,
    location_id: i64,
    product_id: i64,
    entry_type: &str,
    change: f64,
    order_id: i64,
    note: &str,
) -> Result<(), String> {
    let movement = Movement {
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
    };
    single_movement(conn, &movement).await.map(|_| ())
}
async fn single_movement(
    conn: &mut MySqlConnection,
    m: &Movement<'_>,
) -> Result<(f64, f64, i64), String> {
    let (before, after, id, applied) = apply_movement_level_tx(conn, m).await?;
    if applied {
        if m.change < 0.0 {
            consume_cost_layers_tx(conn, m, -m.change).await?;
        } else {
            open_cost_layers_tx(conn, m, inbound_layer_quantity(before, after), &[]).await?
        }
    }
    Ok((before, after, id))
}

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

async fn lock_stock_level_on_hand(
    conn: &mut MySqlConnection,
    business_id: i64,
    location_id: i64,
    product_id: i64,
) -> Result<f64, String> {
    let row = sqlx::query(
        "SELECT CAST(on_hand AS CHAR) FROM stock_levels \
         WHERE owner_id = ? AND business_id = ? AND location_id = ? AND product_id = ? \
         FOR UPDATE",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(location_id)
    .bind(product_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: lock level row: {error}"))?;
    let raw = row
        .try_get::<Option<String>, _>(0)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    parse_qty(&raw)
}

async fn apply_movement_level_tx(
    conn: &mut MySqlConnection,
    movement: &Movement<'_>,
) -> Result<(f64, f64, i64, bool), String> {
    ensure_stock_level_row(
        conn,
        movement.business_id,
        movement.location_id,
        movement.product_id,
    )
    .await?;
    let before = lock_stock_level_on_hand(
        conn,
        movement.business_id,
        movement.location_id,
        movement.product_id,
    )
    .await?;
    if let Some(reference_id) = movement.reference_id {
        if !movement.reference_type.is_empty() {
            let existing = sqlx::query(
                "SELECT CAST(id AS SIGNED) FROM stock_ledger \
                 WHERE owner_id = ? AND business_id = ? AND reference_type = ? \
                   AND reference_id = ? AND entry_type = ? AND product_id = ? \
                   AND location_id = ? FOR UPDATE",
            )
            .bind(movement.business_id)
            .bind(movement.business_id)
            .bind(movement.reference_type)
            .bind(reference_id)
            .bind(movement.entry_type)
            .bind(movement.product_id)
            .bind(movement.location_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| format!("stock_core: check movement reference: {error}"))?;
            if let Some(row) = existing {
                let existing_id = row.try_get::<i64, _>(0).map_err(|e| e.to_string())?;
                return Ok((before, before, existing_id, false));
            }
        }
    }
    let after = before + movement.change;
    if after < 0.0 && !movement.allow_negative {
        return Err(INSUFFICIENT_STOCK.to_string());
    }
    let ledger_id = apply_known(conn, movement, before, after).await?;
    Ok((before, after, ledger_id, true))
}

async fn apply_known(
    conn: &mut MySqlConnection,
    movement: &Movement<'_>,
    before: f64,
    after: f64,
) -> Result<i64, String> {
    sqlx::query(
        "UPDATE stock_levels SET on_hand = ? \
         WHERE owner_id = ? AND business_id = ? AND location_id = ? AND product_id = ?",
    )
    .bind(format_qty(after))
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.location_id)
    .bind(movement.product_id)
    .execute(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: update level: {error}"))?;

    let channel = if movement.channel.is_empty() {
        "erp"
    } else {
        movement.channel
    };
    let result = sqlx::query(
        "INSERT INTO stock_ledger \
           (owner_id, business_id, location_id, product_id, entry_type, \
            quantity_change, quantity_before, quantity_after, reference_id, \
            reference_type, transfer_group, channel, note, employee_id, created_by) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.location_id)
    .bind(movement.product_id)
    .bind(movement.entry_type)
    .bind(format_qty(movement.change))
    .bind(format_qty(before))
    .bind(format_qty(after))
    .bind(movement.reference_id)
    .bind(null_str(movement.reference_type))
    .bind(movement.transfer_group)
    .bind(channel)
    .bind(null_str(movement.note))
    .bind(movement.employee)
    .bind(movement.created_by)
    .execute(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: insert ledger: {error}"))?;
    let ledger_id = result.last_insert_id() as i64;

    sqlx::query(
        "UPDATE erp_products SET stock_quantity = stock_quantity + ? \
         WHERE business_id = ? AND id = ?",
    )
    .bind(format_qty(after - before))
    .bind(movement.business_id)
    .bind(movement.product_id)
    .execute(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: sync scalar cache: {error}"))?;
    Ok(ledger_id)
}

async fn transfer_tx(
    conn: &mut MySqlConnection,
    out: &Movement<'_>,
    inbound: &Movement<'_>,
) -> Result<(i64, i64), String> {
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
    let legs: [&Movement<'_>; 2] = if inbound.location_id < out.location_id {
        [inbound, out]
    } else {
        [out, inbound]
    };
    for leg in legs {
        ensure_stock_level_row(conn, leg.business_id, leg.location_id, leg.product_id).await?;
        lock_stock_level_on_hand(conn, leg.business_id, leg.location_id, leg.product_id).await?;
    }

    let (_, _, out_id, out_applied) = apply_movement_level_tx(conn, out).await?;
    let mut carried = Vec::new();
    if out_applied {
        carried = consume_cost_layers_tx(conn, out, -out.change).await?;
    }
    let (in_before, in_after, in_id, in_applied) = apply_movement_level_tx(conn, inbound).await?;
    if in_applied {
        let quantity = inbound_layer_quantity(in_before, in_after);
        open_cost_layers_tx(conn, inbound, quantity, &carried).await?;
    }
    Ok((out_id, in_id))
}

async fn consume_cost_layers_tx(
    conn: &mut MySqlConnection,
    movement: &Movement<'_>,
    quantity: f64,
) -> Result<Vec<CostSlice>, String> {
    if quantity <= 0.0 {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(
        "SELECT CAST(id AS SIGNED), CAST(quantity_remaining AS CHAR), \
                CAST(unit_cost AS CHAR) \
         FROM inventory_cost_layers \
         WHERE owner_id = ? AND business_id = ? AND product_id = ? \
           AND location_id = ? AND quantity_remaining > 0 \
         ORDER BY received_at ASC, id ASC FOR UPDATE",
    )
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.product_id)
    .bind(movement.location_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: lock cost layers: {error}"))?;
    let mut layers = Vec::with_capacity(rows.len());
    for row in rows {
        let id = row.try_get::<i64, _>(0).map_err(|e| e.to_string())?;
        let available_raw = row
            .try_get::<Option<String>, _>(1)
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        let cost_raw = row
            .try_get::<Option<String>, _>(2)
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        let available = parse_qty(&available_raw)?;
        let unit_cost = parse_qty(&cost_raw)?;
        layers.push((id, available, unit_cost));
    }
    let available = layers
        .iter()
        .map(|(_, available, _)| *available)
        .collect::<Vec<_>>();
    let consumption = fifo_layer_consumption(&available, quantity);
    let mut slices = Vec::new();
    for (index, consumed) in consumption.into_iter().enumerate() {
        if consumed <= 0.0 {
            continue;
        }
        let layer_id = layers[index].0;
        sqlx::query(
            "UPDATE inventory_cost_layers \
             SET quantity_remaining = quantity_remaining - ? WHERE id = ?",
        )
        .bind(format_qty(consumed))
        .bind(layer_id)
        .execute(&mut *conn)
        .await
        .map_err(|error| format!("stock_core: deplete cost layer {layer_id}: {error}"))?;
        slices.push(CostSlice {
            quantity: consumed,
            unit_cost: layers[index].2,
        });
    }
    Ok(slices)
}

fn inbound_layer_quantity(before: f64, after: f64) -> f64 {
    after.max(0.0) - before.max(0.0)
}

async fn insert_cost_layer(
    conn: &mut MySqlConnection,
    movement: &Movement<'_>,
    reference_type: &str,
    quantity: f64,
    unit_cost: f64,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO inventory_cost_layers \
           (owner_id, business_id, product_id, location_id, quantity_remaining, \
            unit_cost, reference_id, reference_type) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.product_id)
    .bind(movement.location_id)
    .bind(format_qty(quantity))
    .bind(format_qty(unit_cost))
    .bind(movement.reference_id)
    .bind(reference_type)
    .execute(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: open cost layer: {error}"))?;
    Ok(())
}

async fn open_cost_layers_tx(
    conn: &mut MySqlConnection,
    movement: &Movement<'_>,
    quantity: f64,
    carried: &[CostSlice],
) -> Result<(), String> {
    if quantity <= 0.0 {
        return Ok(());
    }
    let reference_type = if movement.reference_type.is_empty() {
        movement.entry_type
    } else {
        movement.reference_type
    };
    let mut remaining = quantity;
    for slice in carried {
        if remaining <= 0.0 {
            return Ok(());
        }
        let qty = slice.quantity.min(remaining);
        if qty <= 0.0 {
            continue;
        }
        insert_cost_layer(conn, movement, reference_type, qty, slice.unit_cost).await?;
        remaining -= qty;
    }
    if remaining <= 0.0 {
        return Ok(());
    }
    let mut unit_cost = 0.0;
    let row = sqlx::query(
        "SELECT CAST(cost_price AS CHAR) FROM erp_products \
         WHERE business_id = ? AND id = ?",
    )
    .bind(movement.business_id)
    .bind(movement.product_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| format!("stock_core: read product cost: {error}"))?;
    if let Some(row) = row {
        if let Some(cost) = row
            .try_get::<Option<String>, _>(0)
            .map_err(|e| e.to_string())?
        {
            unit_cost = parse_qty(&cost)?;
        }
    }
    if unit_cost < 0.0 {
        unit_cost = 0.0;
    }
    insert_cost_layer(conn, movement, reference_type, remaining, unit_cost).await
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
