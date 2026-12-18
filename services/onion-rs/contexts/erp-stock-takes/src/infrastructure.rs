use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use chrono::{NaiveDateTime, Utc};
use serde::Serialize;
use sqlx::mysql::{MySqlPool, MySqlRow, MySqlTransaction};
use sqlx::Row;

use crate::application::StockTakeRepository;
use crate::domain::{
    StockTake, StockTakeError, StockTakeInput, StockTakeItem, StockTakeItemInput,
    StockTakeUpdateInput, STOCK_TAKE_STATUS_COMPLETED, STOCK_TAKE_STATUS_IN_PROGRESS,
};

const STOCK_TAKE_ITEM_COLUMNS: &str = "CAST(id AS SIGNED), CAST(stock_take_id AS SIGNED), \
    CAST(product_id AS SIGNED), CAST(expected_qty AS CHAR), CAST(counted_qty AS CHAR), \
    CAST(variance AS CHAR), created_at";

#[derive(Clone)]
pub struct SqlxStockTakeRepository {
    pool: MySqlPool,
}

impl SqlxStockTakeRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn list_stock_takes(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<StockTake>, bool), StockTakeError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(warehouse_id AS SIGNED), CAST(status AS CHAR), notes, started_at, \
                    completed_at, created_at \
             FROM erp_stock_takes \
             WHERE business_id = ? \
             ORDER BY created_at DESC, id DESC \
             LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(limit + 1)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;

        let has_more = rows.len() as i64 > limit;
        let row_count = limit.clamp(0, rows.len() as i64) as usize;
        let mut stock_takes = Vec::with_capacity(row_count);
        for row in rows.iter().take(row_count) {
            stock_takes.push(stock_take_from_row(row)?);
        }

        if !stock_takes.is_empty() {
            let ids: Vec<i64> = stock_takes.iter().map(|stock_take| stock_take.id).collect();
            let mut items_by_stock_take = load_stock_take_items_batch(&self.pool, &ids).await?;
            for stock_take in &mut stock_takes {
                stock_take.items = items_by_stock_take
                    .remove(&stock_take.id)
                    .unwrap_or_default();
            }
        }
        Ok((stock_takes, has_more))
    }

    pub async fn create_stock_take(
        &self,
        business_id: i64,
        input: &StockTakeInput,
    ) -> Result<i64, StockTakeError> {
        self.create_stock_take_with_actor(business_id, input, 0, "")
            .await
    }

    pub async fn create_stock_take_with_actor(
        &self,
        business_id: i64,
        input: &StockTakeInput,
        actor_id: i64,
        actor_ip: &str,
    ) -> Result<i64, StockTakeError> {
        let mut tx = self.pool.begin().await.map_err(db_err)?;
        let result = create_stock_take_tx(&mut tx, business_id, input, actor_id, actor_ip).await;
        match result {
            Ok(id) => {
                tx.commit().await.map_err(db_err)?;
                Ok(id)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn update_stock_take(
        &self,
        business_id: i64,
        input: &StockTakeUpdateInput,
    ) -> Result<(), StockTakeError> {
        self.update_stock_take_with_actor(business_id, input, 0, "")
            .await
    }

    pub async fn update_stock_take_with_actor(
        &self,
        business_id: i64,
        input: &StockTakeUpdateInput,
        actor_id: i64,
        actor_ip: &str,
    ) -> Result<(), StockTakeError> {
        let mut tx = self.pool.begin().await.map_err(db_err)?;
        let result = update_stock_take_tx(&mut tx, business_id, input, actor_id, actor_ip).await;
        match result {
            Ok(()) => {
                tx.commit().await.map_err(db_err)?;
                Ok(())
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }
}

#[async_trait]
impl StockTakeRepository for SqlxStockTakeRepository {
    async fn list_stock_takes(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<StockTake>, bool), StockTakeError> {
        SqlxStockTakeRepository::list_stock_takes(self, business_id, limit, offset).await
    }

    async fn create_stock_take(
        &self,
        business_id: i64,
        input: &StockTakeInput,
    ) -> Result<i64, StockTakeError> {
        SqlxStockTakeRepository::create_stock_take(self, business_id, input).await
    }

    async fn create_stock_take_with_actor(
        &self,
        business_id: i64,
        input: &StockTakeInput,
        actor_id: i64,
        actor_ip: &str,
    ) -> Result<i64, StockTakeError> {
        SqlxStockTakeRepository::create_stock_take_with_actor(
            self,
            business_id,
            input,
            actor_id,
            actor_ip,
        )
        .await
    }

    async fn update_stock_take(
        &self,
        business_id: i64,
        input: &StockTakeUpdateInput,
    ) -> Result<(), StockTakeError> {
        SqlxStockTakeRepository::update_stock_take(self, business_id, input).await
    }

    async fn update_stock_take_with_actor(
        &self,
        business_id: i64,
        input: &StockTakeUpdateInput,
        actor_id: i64,
        actor_ip: &str,
    ) -> Result<(), StockTakeError> {
        SqlxStockTakeRepository::update_stock_take_with_actor(
            self,
            business_id,
            input,
            actor_id,
            actor_ip,
        )
        .await
    }
}

fn db_err(error: sqlx::Error) -> StockTakeError {
    StockTakeError::Other(error.to_string())
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn parse_decimal(value: &str) -> f64 {
    if value.is_empty() {
        return 0.0;
    }
    value.parse::<f64>().unwrap_or(0.0)
}

fn parse_qty(value: &str) -> Result<f64, StockTakeError> {
    if value.is_empty() {
        return Ok(0.0);
    }
    value
        .parse::<f64>()
        .map_err(|error| StockTakeError::Other(error.to_string()))
}

fn format_go_qty(value: f64) -> String {
    format!("{value}")
}

fn stock_take_from_row(row: &MySqlRow) -> Result<StockTake, StockTakeError> {
    let warehouse_id: Option<i64> = row.try_get(3).map_err(db_err)?;
    let status: Option<String> = row.try_get(4).map_err(db_err)?;
    let notes: Option<String> = row.try_get(5).map_err(db_err)?;
    Ok(StockTake {
        id: row.try_get(0).map_err(db_err)?,
        owner_id: row.try_get(1).map_err(db_err)?,
        business_id: row.try_get(2).map_err(db_err)?,
        warehouse_id: warehouse_id.unwrap_or(0),
        status: status.unwrap_or_default(),
        notes: notes.unwrap_or_default(),
        items: Vec::new(),
        started_at: row.try_get(6).map_err(db_err)?,
        completed_at: row.try_get(7).map_err(db_err)?,
        created_at: row.try_get(8).map_err(db_err)?,
    })
}

async fn load_stock_take_items_batch(
    pool: &MySqlPool,
    ids: &[i64],
) -> Result<HashMap<i64, Vec<StockTakeItem>>, StockTakeError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let placeholders = vec!["?"; ids.len()].join(",");
    let query = format!(
        "SELECT {STOCK_TAKE_ITEM_COLUMNS} FROM erp_stock_take_items \
         WHERE stock_take_id IN ({placeholders}) ORDER BY id ASC"
    );
    let mut query_builder = sqlx::query(&query);
    for id in ids {
        query_builder = query_builder.bind(*id);
    }
    let rows = query_builder.fetch_all(pool).await.map_err(db_err)?;
    let mut result: HashMap<i64, Vec<StockTakeItem>> = HashMap::with_capacity(ids.len());
    for row in rows {
        let item = stock_take_item_from_row(&row)?;
        result.entry(item.stock_take_id).or_default().push(item);
    }
    Ok(result)
}

fn stock_take_item_from_row(row: &MySqlRow) -> Result<StockTakeItem, StockTakeError> {
    let expected_qty: String = row.try_get(3).map_err(db_err)?;
    let counted_qty: Option<String> = row.try_get(4).map_err(db_err)?;
    let variance: Option<String> = row.try_get(5).map_err(db_err)?;
    Ok(StockTakeItem {
        id: row.try_get(0).map_err(db_err)?,
        stock_take_id: row.try_get(1).map_err(db_err)?,
        product_id: row.try_get(2).map_err(db_err)?,
        expected_qty: parse_decimal(&expected_qty),
        counted_qty: counted_qty.as_deref().map(parse_decimal).unwrap_or(0.0),
        variance: variance.as_deref().map(parse_decimal).unwrap_or(0.0),
        created_at: row.try_get(6).map_err(db_err)?,
    })
}

struct RawStockTakeItem {
    product_id: i64,
    expected_qty: String,
    counted_qty: Option<String>,
}

async fn fetch_raw_stock_take_items(
    tx: &mut MySqlTransaction<'_>,
    stock_take_id: i64,
) -> Result<Vec<RawStockTakeItem>, StockTakeError> {
    let rows = sqlx::query(&format!(
        "SELECT {STOCK_TAKE_ITEM_COLUMNS} FROM erp_stock_take_items \
         WHERE stock_take_id = ? ORDER BY id ASC"
    ))
    .bind(stock_take_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db_err)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(RawStockTakeItem {
            product_id: row.try_get(2).map_err(db_err)?,
            expected_qty: row.try_get(3).map_err(db_err)?,
            counted_qty: row.try_get(4).map_err(db_err)?,
        });
    }
    Ok(items)
}

async fn validate_stock_take_references(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    input: &StockTakeInput,
) -> Result<(), StockTakeError> {
    if input.warehouse_id > 0 {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM erp_warehouses WHERE business_id = ? AND id = ?",
        )
        .bind(business_id)
        .bind(input.warehouse_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_err)?;
        if row.is_none() {
            return Err(StockTakeError::ReferenceNotFound);
        }
    }
    for item in &input.items {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM erp_products WHERE business_id = ? AND id = ?",
        )
        .bind(business_id)
        .bind(item.product_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_err)?;
        if row.is_none() {
            return Err(StockTakeError::ReferenceNotFound);
        }
    }
    Ok(())
}

async fn snapshot_stock_take_items(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    warehouse_id: i64,
    requested: &[StockTakeItemInput],
) -> Result<Vec<StockTakeItemInput>, StockTakeError> {
    let location_id = if warehouse_id > 0 {
        warehouse_location_id(tx, business_id, warehouse_id).await?
    } else {
        default_location_id(tx, business_id).await?
    };
    let rows = sqlx::query(
        "SELECT CAST(product_id AS SIGNED), CAST(on_hand AS CHAR) \
         FROM stock_levels WHERE owner_id = ? AND location_id = ?",
    )
    .bind(business_id)
    .bind(location_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db_err)?;
    let mut on_hand: HashMap<i64, f64> = HashMap::with_capacity(requested.len());
    for row in rows {
        let product_id: i64 = row.try_get(0).map_err(db_err)?;
        let quantity: String = row.try_get(1).map_err(db_err)?;
        on_hand.insert(product_id, parse_decimal(&quantity));
    }
    let mut items = Vec::with_capacity(requested.len());
    for item in requested {
        let available = on_hand.get(&item.product_id).copied().unwrap_or(0.0);
        let expected_qty = if available > 0.0 { available } else { 0.0 };
        items.push(StockTakeItemInput {
            product_id: item.product_id,
            expected_qty,
            counted_qty: 0.0,
        });
    }
    Ok(items)
}

async fn create_stock_take_tx(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    input: &StockTakeInput,
    actor_id: i64,
    actor_ip: &str,
) -> Result<i64, StockTakeError> {
    validate_stock_take_references(tx, business_id, input).await?;
    let items =
        snapshot_stock_take_items(tx, business_id, input.warehouse_id, &input.items).await?;

    let warehouse_id = if input.warehouse_id != 0 {
        Some(input.warehouse_id)
    } else {
        None
    };
    let result = sqlx::query(
        "INSERT INTO erp_stock_takes (owner_id, business_id, warehouse_id, status, notes) \
         VALUES (?, ?, ?, 'draft', ?)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(warehouse_id)
    .bind(optional_text(&input.notes))
    .execute(&mut **tx)
    .await
    .map_err(db_err)?;
    let stock_take_id = result.last_insert_id() as i64;

    for item in &items {
        sqlx::query(
            "INSERT INTO erp_stock_take_items \
               (stock_take_id, product_id, expected_qty, counted_qty, variance) \
             VALUES (?, ?, ?, NULL, NULL)",
        )
        .bind(stock_take_id)
        .bind(item.product_id)
        .bind(format_go_qty(item.expected_qty))
        .execute(&mut **tx)
        .await
        .map_err(db_err)?;
    }

    let new_values = serde_json::to_value(stock_take_input_snapshot(input)).map_err(|error| {
        StockTakeError::Other(format!("eventbus: encode \"entity_mutated\": {error}"))
    })?;
    append_stock_take_audit_tx(
        tx,
        business_id,
        stock_take_id,
        "created",
        actor_id,
        actor_ip,
        new_values,
    )
    .await?;
    Ok(stock_take_id)
}

async fn update_stock_take_tx(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    input: &StockTakeUpdateInput,
    actor_id: i64,
    actor_ip: &str,
) -> Result<(), StockTakeError> {
    let prior = sqlx::query(
        "SELECT CAST(warehouse_id AS SIGNED), CAST(status AS CHAR) \
         FROM erp_stock_takes \
         WHERE business_id = ? AND id = ? \
         FOR UPDATE",
    )
    .bind(business_id)
    .bind(input.id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_err)?;
    let Some(prior) = prior else {
        return Err(StockTakeError::NotFound);
    };
    let warehouse_id: Option<i64> = prior.try_get(0).map_err(db_err)?;
    let status: Option<String> = prior.try_get(1).map_err(db_err)?;
    let already_completed = status.as_deref() == Some(STOCK_TAKE_STATUS_COMPLETED);
    if already_completed {
        if input.status == STOCK_TAKE_STATUS_COMPLETED {
            return Ok(());
        }
        return Err(StockTakeError::AlreadyCompleted);
    }

    update_stock_take_counts(
        tx,
        input.id,
        &input.items,
        input.status == STOCK_TAKE_STATUS_COMPLETED,
    )
    .await?;

    let sql = match input.status.as_str() {
        STOCK_TAKE_STATUS_IN_PROGRESS => {
            "UPDATE erp_stock_takes SET status = ?, notes = ?, started_at = NOW() \
             WHERE business_id = ? AND id = ?"
        }
        STOCK_TAKE_STATUS_COMPLETED => {
            "UPDATE erp_stock_takes SET status = ?, notes = ?, completed_at = NOW() \
             WHERE business_id = ? AND id = ?"
        }
        _ => {
            "UPDATE erp_stock_takes SET status = ?, notes = ? \
             WHERE business_id = ? AND id = ?"
        }
    };
    sqlx::query(sql)
        .bind(&input.status)
        .bind(optional_text(&input.notes))
        .bind(business_id)
        .bind(input.id)
        .execute(&mut **tx)
        .await
        .map_err(db_err)?;

    if input.status == STOCK_TAKE_STATUS_COMPLETED {
        reconcile_stock_take(tx, business_id, input.id, warehouse_id).await?;
    }

    let new_values =
        serde_json::to_value(stock_take_update_input_snapshot(input)).map_err(|error| {
            StockTakeError::Other(format!("eventbus: encode \"entity_mutated\": {error}"))
        })?;
    append_stock_take_audit_tx(
        tx,
        business_id,
        input.id,
        "updated",
        actor_id,
        actor_ip,
        new_values,
    )
    .await?;
    Ok(())
}

async fn update_stock_take_counts(
    tx: &mut MySqlTransaction<'_>,
    stock_take_id: i64,
    submitted: &[StockTakeItemInput],
    require_all: bool,
) -> Result<(), StockTakeError> {
    let existing = fetch_raw_stock_take_items(tx, stock_take_id).await?;
    if require_all && submitted.len() != existing.len() {
        return Err(StockTakeError::Incomplete);
    }
    if submitted.is_empty() {
        return Ok(());
    }

    let mut by_product: HashMap<i64, String> = HashMap::with_capacity(existing.len());
    for item in &existing {
        by_product.insert(item.product_id, item.expected_qty.clone());
    }
    let mut matched: HashSet<i64> = HashSet::with_capacity(submitted.len());
    for item in submitted {
        if item.counted_qty < 0.0 || !item.counted_qty.is_finite() {
            return Err(StockTakeError::Incomplete);
        }
        if matched.contains(&item.product_id) {
            return Err(StockTakeError::Incomplete);
        }
        let Some(expected_raw) = by_product.get(&item.product_id) else {
            return Err(StockTakeError::ReferenceNotFound);
        };
        let expected = parse_decimal(expected_raw);
        let counted = format_go_qty(item.counted_qty);
        let variance = format_go_qty(item.counted_qty - expected);
        let result = sqlx::query(
            "UPDATE erp_stock_take_items SET counted_qty = ?, variance = ? \
             WHERE stock_take_id = ? AND product_id = ?",
        )
        .bind(&counted)
        .bind(&variance)
        .bind(stock_take_id)
        .bind(item.product_id)
        .execute(&mut **tx)
        .await
        .map_err(db_err)?;
        if result.rows_affected() != 1 {
            return Err(StockTakeError::ReferenceNotFound);
        }
        matched.insert(item.product_id);
    }
    if require_all && matched.len() != existing.len() {
        return Err(StockTakeError::Incomplete);
    }
    Ok(())
}

struct StockMovement {
    business_id: i64,
    location_id: i64,
    product_id: i64,
    entry_type: String,
    reference_id: Option<i64>,
    reference_type: String,
    channel: String,
    note: String,
    created_by: Option<i64>,
    unit_cost: Option<f64>,
}

async fn reconcile_stock_take(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    stock_take_id: i64,
    warehouse_id: Option<i64>,
) -> Result<(), StockTakeError> {
    let mut items = fetch_raw_stock_take_items(tx, stock_take_id).await?;
    items.sort_by_key(|item| item.product_id);

    let location_id = match warehouse_id.filter(|value| *value > 0) {
        Some(warehouse_id) => warehouse_location_id(tx, business_id, warehouse_id).await?,
        None => default_location_id(tx, business_id).await?,
    };

    for item in &items {
        let Some(counted_raw) = item.counted_qty.as_deref() else {
            continue;
        };
        let counted = counted_raw
            .parse::<f64>()
            .map_err(|error| StockTakeError::Other(error.to_string()))?;
        if counted < 0.0 {
            continue;
        }
        let note = format!("stock take {stock_take_id} reconciliation");
        let movement = StockMovement {
            business_id,
            location_id,
            product_id: item.product_id,
            entry_type: "count".to_string(),
            reference_id: Some(stock_take_id),
            reference_type: "stock_take".to_string(),
            channel: "erp".to_string(),
            note: note.clone(),
            created_by: Some(business_id),
            unit_cost: None,
        };
        let (before, delta) = set_level_tx(tx, &movement, counted).await?;
        if delta == 0.0 {
            continue;
        }
        sqlx::query(
            "INSERT INTO erp_inventory_transactions \
               (owner_id, business_id, product_id, type, quantity_change, quantity_before, \
                quantity_after, reference_id, reference_type, created_by, notes) \
             VALUES (?, ?, ?, 'adjustment', ?, ?, ?, ?, 'stock_take', ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(item.product_id)
        .bind(format_go_qty(delta))
        .bind(format_go_qty(before))
        .bind(format_go_qty(counted))
        .bind(stock_take_id)
        .bind(business_id)
        .bind(Some(note.as_str()))
        .execute(&mut **tx)
        .await
        .map_err(db_err)?;
    }
    Ok(())
}

async fn default_location_id(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
) -> Result<i64, StockTakeError> {
    let existing = sqlx::query(
        "SELECT CAST(id AS SIGNED) FROM stock_locations \
         WHERE owner_id = ? AND business_id = ? AND kind = 'warehouse' \
           AND source_table = 'native' AND source_id = 0 LIMIT 1",
    )
    .bind(business_id)
    .bind(business_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| {
        StockTakeError::Other(format!("stock_core: lookup default location: {error}"))
    })?;
    if let Some(row) = existing {
        return row.try_get(0).map_err(db_err);
    }

    sqlx::query(
        "INSERT INTO stock_locations \
           (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active) \
         VALUES (?, ?, 'warehouse', 'native', 0, 'Default Warehouse', TRUE, TRUE) \
         ON DUPLICATE KEY UPDATE business_id = VALUES(business_id)",
    )
    .bind(business_id)
    .bind(business_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| {
        StockTakeError::Other(format!("stock_core: create default location: {error}"))
    })?;
    let row = sqlx::query(
        "SELECT CAST(id AS SIGNED) FROM stock_locations \
         WHERE owner_id = ? AND business_id = ? AND kind = 'warehouse' \
           AND source_table = 'native' AND source_id = 0 LIMIT 1",
    )
    .bind(business_id)
    .bind(business_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(|error| {
        StockTakeError::Other(format!("stock_core: re-read default location: {error}"))
    })?;
    row.try_get(0).map_err(db_err)
}

async fn warehouse_location_id(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    warehouse_id: i64,
) -> Result<i64, StockTakeError> {
    if warehouse_id <= 0 {
        return Err(StockTakeError::Other(format!(
            "warehouse not found: {warehouse_id}"
        )));
    }
    let warehouse =
        sqlx::query("SELECT CAST(business_id AS SIGNED) FROM erp_warehouses WHERE id = ?")
            .bind(warehouse_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(|error| {
                StockTakeError::Other(format!("stock_core: read warehouse business: {error}"))
            })?;
    let Some(warehouse) = warehouse else {
        return Err(StockTakeError::Other(format!(
            "warehouse not found: {warehouse_id}"
        )));
    };
    let warehouse_business_id: i64 = warehouse.try_get(0).map_err(db_err)?;
    if warehouse_business_id != business_id {
        return Err(StockTakeError::Other(format!(
            "warehouse not found: {warehouse_id} belongs to another business"
        )));
    }

    let existing = sqlx::query(
        "SELECT CAST(id AS SIGNED) FROM stock_locations \
         WHERE owner_id = ? AND business_id = ? \
           AND source_table = 'erp_warehouses' AND source_id = ? LIMIT 1",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(warehouse_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| {
        StockTakeError::Other(format!("stock_core: lookup warehouse location: {error}"))
    })?;
    if let Some(row) = existing {
        return row.try_get(0).map_err(db_err);
    }

    sqlx::query(
        "INSERT INTO stock_locations \
           (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active) \
         SELECT ?, ?, 'warehouse', 'erp_warehouses', w.id, w.name, FALSE, COALESCE(w.is_active, 1) \
         FROM erp_warehouses w WHERE w.id = ? \
         ON DUPLICATE KEY UPDATE business_id = VALUES(business_id), name = VALUES(name), \
           is_active = VALUES(is_active)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(warehouse_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| {
        StockTakeError::Other(format!("stock_core: create warehouse location: {error}"))
    })?;
    let row = sqlx::query(
        "SELECT CAST(id AS SIGNED) FROM stock_locations \
         WHERE owner_id = ? AND business_id = ? \
           AND source_table = 'erp_warehouses' AND source_id = ? LIMIT 1",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(warehouse_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(|error| {
        StockTakeError::Other(format!("stock_core: re-read warehouse location: {error}"))
    })?;
    row.try_get(0).map_err(db_err)
}

async fn set_level_tx(
    tx: &mut MySqlTransaction<'_>,
    movement: &StockMovement,
    target: f64,
) -> Result<(f64, f64), StockTakeError> {
    if target < 0.0 {
        return Err(StockTakeError::InsufficientStock);
    }
    sqlx::query(
        "INSERT INTO stock_levels (owner_id, business_id, location_id, product_id, on_hand) \
         VALUES (?, ?, ?, ?, 0) \
         ON DUPLICATE KEY UPDATE business_id = VALUES(business_id), on_hand = on_hand",
    )
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.location_id)
    .bind(movement.product_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| StockTakeError::Other(format!("stock_core: ensure level row: {error}")))?;

    let row = sqlx::query(
        "SELECT CAST(on_hand AS CHAR) FROM stock_levels \
         WHERE owner_id = ? AND business_id = ? AND location_id = ? AND product_id = ? \
         FOR UPDATE",
    )
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.location_id)
    .bind(movement.product_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(|error| StockTakeError::Other(format!("stock_core: lock level row: {error}")))?;
    let on_hand: String = row.try_get(0).map_err(db_err)?;
    let before = parse_qty(&on_hand)?;
    let delta = target - before;

    apply_known_tx(tx, movement, before, target, delta).await?;
    settle_level_cost_tx(tx, movement, before, target).await?;
    Ok((before, delta))
}

async fn apply_known_tx(
    tx: &mut MySqlTransaction<'_>,
    movement: &StockMovement,
    before: f64,
    after: f64,
    change: f64,
) -> Result<(), StockTakeError> {
    sqlx::query(
        "UPDATE stock_levels SET on_hand = ? \
         WHERE owner_id = ? AND business_id = ? AND location_id = ? AND product_id = ?",
    )
    .bind(format_go_qty(after))
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.location_id)
    .bind(movement.product_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| StockTakeError::Other(format!("stock_core: update level: {error}")))?;

    let channel = if movement.channel.is_empty() {
        "erp"
    } else {
        movement.channel.as_str()
    };
    sqlx::query(
        "INSERT INTO stock_ledger \
           (owner_id, business_id, location_id, product_id, entry_type, quantity_change, \
            quantity_before, quantity_after, reference_id, reference_type, transfer_group, \
            channel, note, employee_id, created_by) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.location_id)
    .bind(movement.product_id)
    .bind(&movement.entry_type)
    .bind(format_go_qty(change))
    .bind(format_go_qty(before))
    .bind(format_go_qty(after))
    .bind(movement.reference_id)
    .bind(optional_text(&movement.reference_type))
    .bind(None::<i64>)
    .bind(channel)
    .bind(optional_text(&movement.note))
    .bind(None::<i64>)
    .bind(movement.created_by)
    .execute(&mut **tx)
    .await
    .map_err(|error| StockTakeError::Other(format!("stock_core: insert ledger: {error}")))?;

    sqlx::query(
        "UPDATE erp_products SET stock_quantity = stock_quantity + ? \
         WHERE business_id = ? AND id = ?",
    )
    .bind(format_go_qty(after - before))
    .bind(movement.business_id)
    .bind(movement.product_id)
    .execute(&mut **tx)
    .await
    .map_err(|error| StockTakeError::Other(format!("stock_core: sync scalar cache: {error}")))?;
    Ok(())
}

async fn settle_level_cost_tx(
    tx: &mut MySqlTransaction<'_>,
    movement: &StockMovement,
    before: f64,
    after: f64,
) -> Result<(), StockTakeError> {
    if after < before {
        consume_cost_layers_tx(tx, movement, before - after).await?;
        return Ok(());
    }
    let inbound = inbound_layer_quantity(before, after);
    open_cost_layers_tx(tx, movement, inbound).await?;
    Ok(())
}

fn inbound_layer_quantity(before: f64, after: f64) -> f64 {
    after.max(0.0) - before.max(0.0)
}

async fn consume_cost_layers_tx(
    tx: &mut MySqlTransaction<'_>,
    movement: &StockMovement,
    quantity: f64,
) -> Result<(), StockTakeError> {
    if quantity <= 0.0 {
        return Ok(());
    }
    let rows = sqlx::query(
        "SELECT CAST(id AS SIGNED), CAST(quantity_remaining AS CHAR), CAST(unit_cost AS CHAR) \
         FROM inventory_cost_layers \
         WHERE owner_id = ? AND business_id = ? AND product_id = ? AND location_id = ? \
           AND quantity_remaining > 0 \
         ORDER BY received_at ASC, id ASC \
         FOR UPDATE",
    )
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.product_id)
    .bind(movement.location_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(|error| StockTakeError::Other(format!("stock_core: lock cost layers: {error}")))?;

    let mut layers = Vec::with_capacity(rows.len());
    for row in rows {
        let id: i64 = row.try_get(0).map_err(db_err)?;
        let available_raw: String = row.try_get(1).map_err(db_err)?;
        let available = parse_qty(&available_raw)?;
        let _unit_cost_raw: String = row.try_get(2).map_err(db_err)?;
        let _unit_cost = parse_qty(&_unit_cost_raw)?;
        layers.push((id, available));
    }
    let mut remaining = quantity;
    for (id, available) in layers {
        if remaining <= 0.0 {
            break;
        }
        if available <= 0.0 {
            continue;
        }
        let consumed = if available > remaining {
            remaining
        } else {
            available
        };
        remaining -= consumed;
        if consumed <= 0.0 {
            continue;
        }
        sqlx::query(
            "UPDATE inventory_cost_layers \
             SET quantity_remaining = quantity_remaining - ? WHERE id = ?",
        )
        .bind(format_go_qty(consumed))
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(|error| {
            StockTakeError::Other(format!("stock_core: deplete cost layer {id}: {error}"))
        })?;
    }
    Ok(())
}

async fn open_cost_layers_tx(
    tx: &mut MySqlTransaction<'_>,
    movement: &StockMovement,
    quantity: f64,
) -> Result<(), StockTakeError> {
    if quantity <= 0.0 {
        return Ok(());
    }
    let reference_type = if movement.reference_type.is_empty() {
        movement.entry_type.as_str()
    } else {
        movement.reference_type.as_str()
    };
    let mut unit_cost = if let Some(unit_cost) = movement.unit_cost {
        unit_cost
    } else {
        let row = sqlx::query(
            "SELECT CAST(cost_price AS CHAR) FROM erp_products \
             WHERE business_id = ? AND id = ?",
        )
        .bind(movement.business_id)
        .bind(movement.product_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| {
            StockTakeError::Other(format!("stock_core: read product cost: {error}"))
        })?;
        match row {
            Some(row) => {
                let cost: Option<String> = row.try_get(0).map_err(db_err)?;
                match cost {
                    Some(cost) => parse_qty(&cost)?,
                    None => 0.0,
                }
            }
            None => 0.0,
        }
    };
    if unit_cost < 0.0 {
        unit_cost = 0.0;
    }
    sqlx::query(
        "INSERT INTO inventory_cost_layers \
           (owner_id, business_id, product_id, location_id, quantity_remaining, unit_cost, \
            reference_id, reference_type) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(movement.business_id)
    .bind(movement.business_id)
    .bind(movement.product_id)
    .bind(movement.location_id)
    .bind(format_go_qty(quantity))
    .bind(format_go_qty(unit_cost))
    .bind(movement.reference_id)
    .bind(reference_type)
    .execute(&mut **tx)
    .await
    .map_err(|error| StockTakeError::Other(format!("stock_core: open cost layer: {error}")))?;
    Ok(())
}

#[derive(Serialize)]
struct StockTakeItemInputSnapshot {
    product_id: i64,
    expected_qty: f64,
    counted_qty: f64,
}

#[derive(Serialize)]
struct StockTakeInputSnapshot {
    warehouse_id: i64,
    notes: String,
    items: Vec<StockTakeItemInputSnapshot>,
}

#[derive(Serialize)]
struct StockTakeUpdateInputSnapshot {
    id: i64,
    status: String,
    notes: String,
    items: Vec<StockTakeItemInputSnapshot>,
}

fn stock_take_item_input_snapshots(
    items: &[StockTakeItemInput],
) -> Vec<StockTakeItemInputSnapshot> {
    items
        .iter()
        .map(|item| StockTakeItemInputSnapshot {
            product_id: item.product_id,
            expected_qty: item.expected_qty,
            counted_qty: item.counted_qty,
        })
        .collect()
}

fn stock_take_input_snapshot(input: &StockTakeInput) -> StockTakeInputSnapshot {
    StockTakeInputSnapshot {
        warehouse_id: input.warehouse_id,
        notes: input.notes.clone(),
        items: stock_take_item_input_snapshots(&input.items),
    }
}

fn stock_take_update_input_snapshot(input: &StockTakeUpdateInput) -> StockTakeUpdateInputSnapshot {
    StockTakeUpdateInputSnapshot {
        id: input.id,
        status: input.status.clone(),
        notes: input.notes.clone(),
        items: stock_take_item_input_snapshots(&input.items),
    }
}

fn new_audit_dedupe_key() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let count = u128::from(COUNTER.fetch_add(1, Ordering::Relaxed));
    let pid = u128::from(std::process::id());
    let seed = nanos ^ (count << 64) ^ (pid << 96);
    let high = (seed >> 64) as u64;
    let low = seed as u64;
    let a = high as u32;
    let b = (high >> 32) as u16;
    let c = 0x4000u16 | ((low as u16) & 0x0fff);
    let d = 0x8000u16 | (((low >> 16) as u16) & 0x3fff);
    let e = (low >> 32) & 0xffff_ffff;
    format!("mutation:{a:08x}-{b:04x}-{c:04x}-{d:04x}-{e:012x}")
}

async fn append_stock_take_audit_tx(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    entity_id: i64,
    action: &str,
    actor_id: i64,
    actor_ip: &str,
    new_values: serde_json::Value,
) -> Result<(), StockTakeError> {
    if business_id <= 0 || entity_id <= 0 {
        return Err(StockTakeError::Other(
            "eventbus: incomplete fact \"entity_mutated\"".to_string(),
        ));
    }
    let dedupe_key = new_audit_dedupe_key();
    if dedupe_key.len() > 191 {
        return Err(StockTakeError::Other(
            "eventbus: dedupe key exceeds 191 bytes".to_string(),
        ));
    }
    if dedupe_key.len() > 187 {
        return Err(StockTakeError::Other(
            "erp fact dedupe key exceeds archive capacity".to_string(),
        ));
    }
    let payload = serde_json::json!({
        "app": "erp",
        "actor_id": actor_id,
        "action": action,
        "description": "",
        "old_values": serde_json::Value::Null,
        "new_values": new_values,
        "ip_address": actor_ip,
    });
    let encoded = onion_platform::json::encode_go_json(&payload).map_err(|error| {
        StockTakeError::Other(format!("eventbus: encode \"entity_mutated\": {error}"))
    })?;
    let mut payload =
        String::from_utf8(encoded).map_err(|error| StockTakeError::Other(error.to_string()))?;
    if payload.ends_with('\n') {
        payload.pop();
    }
    let occurred_at = Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO erp_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, 'entity_mutated', 'stock_take', ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(business_id)
    .bind(entity_id)
    .bind(&payload)
    .bind(&dedupe_key)
    .bind(occurred_at)
    .execute(&mut **tx)
    .await
    .map_err(db_err)?;
    Ok(())
}
