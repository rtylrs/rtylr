use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::Row;

use crate::application::WarehouseRepository;
use crate::domain::{Warehouse, WarehouseInput, WAREHOUSE_NOT_FOUND};

#[derive(Clone)]
pub struct SqlxWarehouseRepository {
    pool: MySqlPool,
}

impl SqlxWarehouseRepository {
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

fn optional_i64(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

const WAREHOUSE_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
     CAST(business_id AS SIGNED), name, address, city, country, manager_name, \
     CAST(capacity AS SIGNED), CAST(is_default AS SIGNED), CAST(is_active AS SIGNED), \
     CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

fn warehouse_from_row(row: &MySqlRow) -> Result<Warehouse, String> {
    Ok(Warehouse {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
        name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
        address: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        city: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        country: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        manager_name: row
            .try_get::<Option<String>, _>(7)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        capacity: row
            .try_get::<Option<i64>, _>(8)
            .map_err(|e| e.to_string())?
            .unwrap_or(0),
        is_default: row
            .try_get::<Option<i64>, _>(9)
            .map_err(|e| e.to_string())?
            .map(|value| value != 0)
            .unwrap_or(false),
        is_active: row
            .try_get::<Option<i64>, _>(10)
            .map_err(|e| e.to_string())?
            .map(|value| value != 0)
            .unwrap_or(false),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(11)
            .map_err(|e| e.to_string())?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(|e| e.to_string())?,
    })
}

#[async_trait]
impl WarehouseRepository for SqlxWarehouseRepository {
    async fn list_warehouses(&self, business_id: i64) -> Result<Vec<Warehouse>, String> {
        let query = format!(
            "SELECT {WAREHOUSE_COLUMNS} FROM erp_warehouses \
             WHERE business_id = ? ORDER BY name ASC, id ASC"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let mut warehouses = Vec::with_capacity(rows.len());
        for row in rows {
            warehouses.push(warehouse_from_row(&row)?);
        }
        Ok(warehouses)
    }

    async fn get_warehouse_by_id(&self, business_id: i64, id: i64) -> Result<Warehouse, String> {
        let query = format!(
            "SELECT {WAREHOUSE_COLUMNS} FROM erp_warehouses \
             WHERE business_id = ? AND id = ? LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        match row {
            Some(row) => warehouse_from_row(&row),
            None => Err(WAREHOUSE_NOT_FOUND.to_string()),
        }
    }

    async fn count_warehouses(&self, business_id: i64, active_only: bool) -> Result<i64, String> {
        let query = if active_only {
            "SELECT COUNT(*) FROM erp_warehouses WHERE business_id = ? AND is_active = 1"
        } else {
            "SELECT COUNT(*) FROM erp_warehouses WHERE business_id = ?"
        };
        let row = sqlx::query(query)
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        row.try_get::<i64, _>(0).map_err(|error| error.to_string())
    }

    async fn create_warehouse(
        &self,
        business_id: i64,
        input: &WarehouseInput,
    ) -> Result<i64, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let result = sqlx::query(
            "INSERT INTO erp_warehouses \
               (owner_id, business_id, name, address, city, country, manager_name, capacity, \
                is_default, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.address))
        .bind(optional(&input.city))
        .bind(optional(&input.country))
        .bind(optional(&input.manager_name))
        .bind(optional_i64(input.capacity))
        .bind(input.is_default)
        .bind(input.is_active)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let id = result.last_insert_id() as i64;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(id)
    }

    async fn update_warehouse(
        &self,
        business_id: i64,
        id: i64,
        input: &WarehouseInput,
    ) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let lock_query = format!(
            "SELECT {WAREHOUSE_COLUMNS} FROM erp_warehouses \
             WHERE business_id = ? AND id = ? LIMIT 1 FOR UPDATE"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(lock_query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Err(WAREHOUSE_NOT_FOUND.to_string());
        };
        let _old = warehouse_from_row(&row)?;
        sqlx::query(
            "UPDATE erp_warehouses \
             SET name = ?, address = ?, city = ?, country = ?, manager_name = ?, \
                 capacity = ?, is_default = ?, is_active = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.address))
        .bind(optional(&input.city))
        .bind(optional(&input.country))
        .bind(optional(&input.manager_name))
        .bind(optional_i64(input.capacity))
        .bind(input.is_default)
        .bind(input.is_active)
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete_warehouse(&self, business_id: i64, id: i64) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let lock_query = format!(
            "SELECT {WAREHOUSE_COLUMNS} FROM erp_warehouses \
             WHERE business_id = ? AND id = ? LIMIT 1 FOR UPDATE"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(lock_query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Err(WAREHOUSE_NOT_FOUND.to_string());
        };
        let _old = warehouse_from_row(&row)?;
        // POS locations that took their stock from here go back to the automatic rules.
        sqlx::query("UPDATE pos_locations SET warehouse_id = NULL WHERE business_id = ? AND warehouse_id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM erp_warehouses WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }
}
