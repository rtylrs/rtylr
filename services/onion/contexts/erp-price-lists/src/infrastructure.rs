use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::PriceListRepository;
use crate::domain::{PriceList, PriceListInput};

#[derive(Clone)]
pub struct SqlxPriceListRepository {
    pool: MySqlPool,
}

impl SqlxPriceListRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PriceListRepository for SqlxPriceListRepository {
    async fn list_price_lists(&self, business_id: i64) -> Result<Vec<PriceList>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, currency, CAST(is_default AS SIGNED), CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM erp_price_lists WHERE business_id = ? ORDER BY name ASC, id ASC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            result.push(PriceList {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                currency: row.try_get::<String, _>(4).map_err(|e| e.to_string())?,
                is_default: row.try_get::<i64, _>(5).map_err(|e| e.to_string())? != 0,
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| e.to_string())?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(result)
    }

    async fn create_price_list(
        &self,
        business_id: i64,
        input: &PriceListInput,
    ) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO erp_price_lists (owner_id, business_id, name, currency, is_default) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(&input.currency)
        .bind(input.is_default)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }
}
