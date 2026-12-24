use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlConnection, MySqlPool};
use sqlx::Row;

use onion_erp_stock_transfers::infrastructure::pos::sale_warehouses;

use crate::application::LocationRepository;
use crate::domain::{Location, LocationError, LocationInput, LocationUpdateInput};

#[async_trait]
pub trait LocationLimitReader: Send + Sync {
    async fn location_limit(&self, business_id: i64) -> Result<(i64, bool), String>;
}

#[derive(Clone)]
pub struct SqlxLocationRepository {
    pool: MySqlPool,
    limit_reader: Option<Arc<dyn LocationLimitReader>>,
}

impl SqlxLocationRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self {
            pool,
            limit_reader: None,
        }
    }

    pub fn with_location_limit_reader(mut self, reader: Arc<dyn LocationLimitReader>) -> Self {
        self.limit_reader = Some(reader);
        self
    }

    async fn resolve_location_limit(&self, business_id: i64) -> Result<(i64, bool), LocationError> {
        if let Some(reader) = &self.limit_reader {
            return reader
                .location_limit(business_id)
                .await
                .map_err(LocationError::Other);
        }
        let value = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT CAST(p.max_locations AS SIGNED) \
             FROM businesses b \
             JOIN subscriptions s ON s.business_id = b.id \
             JOIN plans p ON p.id = s.plan_id \
             WHERE b.id = ? AND b.is_active = TRUE \
             LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| LocationError::Other(error.to_string()))?;
        match value.flatten() {
            Some(limit) => Ok((limit, true)),
            None => Ok((0, false)),
        }
    }

    pub async fn stock_branch_exists(
        &self,
        business_id: i64,
        branch_id: i64,
    ) -> Result<bool, String> {
        let row = sqlx::query(
            "SELECT CAST(COUNT(*) > 0 AS SIGNED) \
             FROM pos_locations WHERE business_id = ? AND id = ?",
        )
        .bind(business_id)
        .bind(branch_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row
            .try_get::<i64, _>(0)
            .map_err(|error| error.to_string())?
            != 0)
    }

    pub async fn stock_branch_info(
        &self,
        business_id: i64,
        branch_id: i64,
    ) -> Result<(bool, String, i64), String> {
        let row = sqlx::query(
            "SELECT name, CAST(COALESCE(warehouse_id, 0) AS SIGNED) AS warehouse_id \
             FROM pos_locations \
             WHERE business_id = ? AND id = ? \
             LIMIT 1",
        )
        .bind(business_id)
        .bind(branch_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok((false, String::new(), 0));
        };
        Ok((
            true,
            row.try_get::<String, _>(0).map_err(|e| e.to_string())?,
            row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        ))
    }
}

/// Whether the business has this warehouse and it is active, `None` when it has no such
/// warehouse. Locks the warehouse row before any location row, in the order deleting a
/// warehouse takes them, so the two cannot deadlock.
async fn warehouse_state(
    conn: &mut MySqlConnection,
    business_id: i64,
    warehouse_id: i64,
) -> Result<Option<bool>, LocationError> {
    let active = sqlx::query_scalar::<_, i64>(
        "SELECT CAST(COALESCE(is_active, 1) AS SIGNED) FROM erp_warehouses \
         WHERE business_id = ? AND id = ? FOR SHARE",
    )
    .bind(business_id)
    .bind(warehouse_id)
    .fetch_optional(conn)
    .await
    .map_err(|error| LocationError::Other(error.to_string()))?;
    Ok(active.map(|value| value != 0))
}

/// Refuses a warehouse that is not an active warehouse of the business. One of another business
/// gets the same answer as a missing one.
fn require_active(state: Option<bool>) -> Result<(), LocationError> {
    match state {
        None => Err(LocationError::WarehouseNotFound),
        Some(false) => Err(LocationError::Validation(
            "the warehouse is inactive".to_string(),
        )),
        Some(true) => Ok(()),
    }
}

#[async_trait]
impl LocationRepository for SqlxLocationRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Location>, LocationError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, address, phone, CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at, \
                    CAST(COALESCE(warehouse_id, 0) AS SIGNED) \
             FROM pos_locations WHERE business_id = ? ORDER BY name",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| LocationError::Other(error.to_string()))?;
        let mut locations = Vec::with_capacity(rows.len());
        for row in rows {
            let created_at = row
                .try_get::<Option<NaiveDateTime>, _>(7)
                .map_err(|e| LocationError::Other(e.to_string()))?;
            locations.push(Location {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| LocationError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| LocationError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| LocationError::Other(e.to_string()))?,
                name: row
                    .try_get::<String, _>(3)
                    .map_err(|e| LocationError::Other(e.to_string()))?,
                address: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| LocationError::Other(e.to_string()))?
                    .unwrap_or_default(),
                phone: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| LocationError::Other(e.to_string()))?
                    .unwrap_or_default(),
                is_active: row
                    .try_get::<Option<i64>, _>(6)
                    .map_err(|e| LocationError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                warehouse_id: row
                    .try_get::<i64, _>(8)
                    .map_err(|e| LocationError::Other(e.to_string()))?,
                stock_warehouse_id: 0,
                created_at,
                updated_at: created_at,
            });
        }
        let ids: Vec<i64> = locations.iter().map(|location| location.id).collect();
        // Tills pick their location from this list at login, so a failed stock lookup leaves
        // the stock warehouse unknown (0) instead of failing the list.
        let stock = match self.pool.acquire().await {
            Ok(mut conn) => sale_warehouses(&mut conn, business_id, &ids).await,
            Err(error) => Err(error),
        }
        .unwrap_or_else(|error| {
            eprintln!("POS location stock lookup failed for business {business_id}: {error}");
            Default::default()
        });
        for location in &mut locations {
            location.stock_warehouse_id = stock.get(&location.id).copied().flatten().unwrap_or(0);
        }
        Ok(locations)
    }

    async fn create(&self, input: &LocationInput) -> Result<i64, LocationError> {
        let (limit, limited) = self.resolve_location_limit(input.business_id).await?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| LocationError::Other(error.to_string()))?;
        sqlx::query(
            "INSERT INTO pos_location_creation_locks (business_id) VALUES (?) \
             ON DUPLICATE KEY UPDATE business_id = business_id",
        )
        .bind(input.business_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| LocationError::Other(error.to_string()))?;
        sqlx::query(
            "SELECT business_id FROM pos_location_creation_locks WHERE business_id = ? FOR UPDATE",
        )
        .bind(input.business_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| LocationError::Other(error.to_string()))?;
        if limited {
            let count = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM pos_locations WHERE business_id = ?",
            )
            .bind(input.business_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| LocationError::Other(error.to_string()))?;
            if count >= limit {
                let _ = tx.rollback().await;
                return Err(LocationError::LimitExceeded);
            }
        }
        let warehouse = input.warehouse_id.filter(|id| *id > 0);
        if let Some(warehouse) = warehouse {
            if !input.may_choose_warehouse {
                let _ = tx.rollback().await;
                return Err(LocationError::Forbidden);
            }
            require_active(warehouse_state(&mut tx, input.business_id, warehouse).await?)?;
        }
        let address = if input.address.is_empty() {
            None
        } else {
            Some(input.address.as_str())
        };
        let phone = if input.phone.is_empty() {
            None
        } else {
            Some(input.phone.as_str())
        };
        let result = sqlx::query(
            "INSERT INTO pos_locations (owner_id, business_id, name, address, phone, is_active, warehouse_id) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.name)
        .bind(address)
        .bind(phone)
        .bind(input.is_active)
        .bind(warehouse)
        .execute(&mut *tx)
        .await
        .map_err(|error| LocationError::Other(error.to_string()))?;
        let id = result.last_insert_id() as i64;
        tx.commit()
            .await
            .map_err(|error| LocationError::Other(error.to_string()))?;
        Ok(id)
    }

    async fn update(&self, input: &LocationUpdateInput) -> Result<(), LocationError> {
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        let address = if input.address.is_empty() {
            None
        } else {
            Some(input.address.as_str())
        };
        let phone = if input.phone.is_empty() {
            None
        } else {
            Some(input.phone.as_str())
        };
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| LocationError::Other(error.to_string()))?;
        let state = match input.warehouse_id.filter(|id| *id > 0) {
            Some(warehouse) => Some(warehouse_state(&mut tx, business_id, warehouse).await?),
            None => None,
        };
        let stored = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COALESCE(warehouse_id, 0) AS SIGNED) FROM pos_locations \
             WHERE id = ? AND business_id = ? FOR UPDATE",
        )
        .bind(input.id)
        .bind(business_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| LocationError::Other(error.to_string()))?
        .ok_or(LocationError::NotFound)?;
        // Resending the stored value, even one that no longer works, is not a change.
        let warehouse = input.warehouse_id.filter(|id| *id != stored);
        if warehouse.is_some() {
            if !input.may_choose_warehouse {
                return Err(LocationError::Forbidden);
            }
            if let Some(state) = state {
                require_active(state)?;
            }
        }
        sqlx::query(
            "UPDATE pos_locations SET name = ?, address = ?, phone = ?, \
                    is_active = COALESCE(?, is_active), \
                    warehouse_id = IF(?, NULLIF(?, 0), warehouse_id) \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&input.name)
        .bind(address)
        .bind(phone)
        .bind(input.is_active)
        .bind(warehouse.is_some())
        .bind(warehouse.unwrap_or(0))
        .bind(input.id)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| LocationError::Other(error.to_string()))?;
        tx.commit()
            .await
            .map_err(|error| LocationError::Other(error.to_string()))?;
        Ok(())
    }
}
