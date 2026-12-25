use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::KdsRepository;
use crate::domain::{
    derive_order_status_from_item_statuses, normalize_item_status, KdsError, KdsItem, KdsOrder,
    UpdateItemStatusInput,
};

#[derive(Clone)]
pub struct SqlxKdsRepository {
    pool: MySqlPool,
}

impl SqlxKdsRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

async fn fetch_items(
    pool: &MySqlPool,
    order_ids: &[i64],
) -> Result<std::collections::HashMap<i64, Vec<KdsItem>>, KdsError> {
    let mut grouped = std::collections::HashMap::new();
    if order_ids.is_empty() {
        return Ok(grouped);
    }
    let placeholders = vec!["?"; order_ids.len()].join(",");
    let query = format!(
        "SELECT CAST(id AS SIGNED), CAST(order_id AS SIGNED), name, CAST(quantity AS CHAR), notes, status \
         FROM pos_order_items WHERE order_id IN ({placeholders}) ORDER BY id"
    );
    let mut request = sqlx::query(sqlx::AssertSqlSafe(query.as_str()));
    for id in order_ids {
        request = request.bind(*id);
    }
    let rows = request
        .fetch_all(pool)
        .await
        .map_err(|error| KdsError::Other(error.to_string()))?;
    for row in rows {
        let order_id: i64 = row.try_get(1).map_err(|e| KdsError::Other(e.to_string()))?;
        let quantity = row
            .try_get::<Option<String>, _>(3)
            .map_err(|e| KdsError::Other(e.to_string()))?
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        grouped
            .entry(order_id)
            .or_insert_with(Vec::new)
            .push(KdsItem {
                id: row.try_get(0).map_err(|e| KdsError::Other(e.to_string()))?,
                order_id,
                name: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
                quantity,
                notes: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
                status: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
            });
    }
    Ok(grouped)
}

#[async_trait]
impl KdsRepository for SqlxKdsRepository {
    async fn list_active_orders(&self, business_id: i64) -> Result<Vec<KdsOrder>, KdsError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), order_number, type, status, table_id, customer_name, \
                    kitchen_notes, notes, CAST(created_at AS DATETIME) AS created_at, CAST(owner_id AS SIGNED), \
                    CAST(business_id AS SIGNED) \
             FROM pos_orders \
             WHERE business_id = ? AND status IN ('confirmed','preparing','ready') \
             ORDER BY created_at ASC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| KdsError::Other(error.to_string()))?;
        let order_ids: Vec<i64> = rows
            .iter()
            .map(|row| row.try_get::<i64, _>(0))
            .collect::<Result<_, _>>()
            .map_err(|e| KdsError::Other(e.to_string()))?;
        let mut items_by_order = fetch_items(&self.pool, &order_ids).await?;
        let mut orders = Vec::with_capacity(rows.len());
        for row in rows {
            let id: i64 = row.try_get(0).map_err(|e| KdsError::Other(e.to_string()))?;
            orders.push(KdsOrder {
                id,
                order_number: row
                    .try_get::<Option<String>, _>(1)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
                order_type: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
                status: row
                    .try_get::<Option<String>, _>(3)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
                table_id: row
                    .try_get::<Option<i64>, _>(4)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or(0),
                customer_name: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
                kitchen_notes: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
                notes: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or_default(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(8)
                    .map_err(|e| KdsError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<Option<i64>, _>(9)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or(0),
                business_id: row
                    .try_get::<Option<i64>, _>(10)
                    .map_err(|e| KdsError::Other(e.to_string()))?
                    .unwrap_or(0),
                items: items_by_order.remove(&id).unwrap_or_default(),
            });
        }
        Ok(orders)
    }

    async fn update_item_status(&self, input: &UpdateItemStatusInput) -> Result<i64, KdsError> {
        let norm_status = normalize_item_status(&input.status)?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| KdsError::Other(error.to_string()))?;
        let row = sqlx::query(
            "SELECT oi.order_id FROM pos_order_items oi \
             JOIN pos_orders o ON o.id = oi.order_id \
             WHERE oi.id = ? AND o.business_id = ? FOR UPDATE",
        )
        .bind(input.item_id)
        .bind(input.business_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| KdsError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(KdsError::ItemNotFound);
        };
        let order_id: i64 = row.try_get(0).map_err(|e| KdsError::Other(e.to_string()))?;
        sqlx::query("UPDATE pos_order_items SET status = ? WHERE id = ? AND order_id = ?")
            .bind(&norm_status)
            .bind(input.item_id)
            .bind(order_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| KdsError::Other(error.to_string()))?;
        let rows = sqlx::query("SELECT status FROM pos_order_items WHERE order_id = ?")
            .bind(order_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|error| KdsError::Other(error.to_string()))?;
        let mut statuses = Vec::with_capacity(rows.len());
        for row in rows {
            if let Some(status) = row
                .try_get::<Option<String>, _>(0)
                .map_err(|e| KdsError::Other(e.to_string()))?
            {
                statuses.push(status);
            }
        }
        let derived = derive_order_status_from_item_statuses(&statuses);
        sqlx::query(
            "UPDATE pos_orders SET status = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ? \
               AND status NOT IN ('paid', 'refunded', 'voided', 'cancelled', 'held')",
        )
        .bind(derived)
        .bind(order_id)
        .bind(input.business_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| KdsError::Other(error.to_string()))?;
        tx.commit()
            .await
            .map_err(|error| KdsError::Other(error.to_string()))?;
        Ok(order_id)
    }
}
