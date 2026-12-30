use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlPool, MySqlRow, MySqlTransaction};
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::VariantRepository;
use crate::domain::{Variant, VariantChange, VariantError, VariantInput};

const VARIANT_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(product_id AS SIGNED), name, sku, barcode, \
    CAST(cost_price AS CHAR), CAST(sale_price AS CHAR), CAST(stock_quantity AS CHAR), \
    CAST(COALESCE(attributes, '[]') AS CHAR), CAST(is_active AS SIGNED), \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxVariantRepository {
    pool: MySqlPool,
}

impl SqlxVariantRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn list_variants(
        &self,
        business_id: i64,
        product_id: i64,
    ) -> Result<Vec<Variant>, VariantError> {
        let (items, _, _) =
            SqlxVariantRepository::list_variants_page(self, business_id, product_id, 100, 0)
                .await?;
        Ok(items)
    }

    pub async fn list_variants_page(
        &self,
        business_id: i64,
        product_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Variant>, bool, i64), VariantError> {
        if product_id > 0 {
            ensure_product_reference_pool(&self.pool, business_id, product_id).await?;
        }
        let query = if product_id > 0 {
            format!(
                "SELECT {VARIANT_COLUMNS} FROM erp_product_variants \
                 WHERE business_id = ? AND product_id = ? \
                 ORDER BY name ASC, id ASC LIMIT ? OFFSET ?"
            )
        } else {
            format!(
                "SELECT {VARIANT_COLUMNS} FROM erp_product_variants \
                 WHERE business_id = ? \
                 ORDER BY name ASC, id ASC LIMIT ? OFFSET ?"
            )
        };
        let mut query_builder = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
        if product_id > 0 {
            query_builder = query_builder.bind(product_id);
        }
        let rows = async {
            query_builder
                .bind(limit + 1)
                .bind(offset)
                .fetch_all(&self.pool)
                .await
                .map_err(|error| VariantError::Other(error.to_string()))
        };
        let (rows, total) = tokio::try_join!(rows, self.count_variants(business_id, product_id))?;

        let has_more = rows.len() as i64 > limit;
        let row_count = limit.clamp(0, rows.len() as i64) as usize;
        let mut variants = Vec::with_capacity(row_count);
        for row in rows.iter().take(row_count) {
            variants.push(variant_from_row(row)?);
        }
        Ok((variants, has_more, total))
    }

    pub async fn count_variants(
        &self,
        business_id: i64,
        product_id: i64,
    ) -> Result<i64, VariantError> {
        let row = if product_id > 0 {
            sqlx::query(
                "SELECT COUNT(*) FROM erp_product_variants WHERE business_id = ? AND product_id = ?",
            )
            .bind(business_id)
            .bind(product_id)
            .fetch_one(&self.pool)
            .await
        } else {
            sqlx::query("SELECT COUNT(*) FROM erp_product_variants WHERE business_id = ?")
                .bind(business_id)
                .fetch_one(&self.pool)
                .await
        }
        .map_err(|error| VariantError::Other(error.to_string()))?;
        row.try_get::<i64, _>(0)
            .map_err(|error| VariantError::Other(error.to_string()))
    }

    pub async fn create_variant(
        &self,
        business_id: i64,
        input: &VariantInput,
    ) -> Result<i64, VariantError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| VariantError::Other(error.to_string()))?;
        let result = create_variant_tx(&mut tx, business_id, input).await;
        match result {
            Ok(id) => {
                tx.commit()
                    .await
                    .map_err(|error| VariantError::Other(error.to_string()))?;
                Ok(id)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn update_variant(
        &self,
        business_id: i64,
        id: i64,
        change: &VariantChange,
    ) -> Result<(), VariantError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| VariantError::Other(error.to_string()))?;
        let result = update_variant_tx(&mut tx, business_id, id, change).await;
        match result {
            Ok(()) => {
                tx.commit()
                    .await
                    .map_err(|error| VariantError::Other(error.to_string()))?;
                Ok(())
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn delete_variant(&self, business_id: i64, id: i64) -> Result<(), VariantError> {
        let result =
            sqlx::query("DELETE FROM erp_product_variants WHERE business_id = ? AND id = ?")
                .bind(business_id)
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(|error| VariantError::Other(error.to_string()))?;
        if result.rows_affected() != 1 {
            return Err(VariantError::NotFound);
        }
        Ok(())
    }
}

#[async_trait]
impl VariantRepository for SqlxVariantRepository {
    async fn list_variants_page(
        &self,
        business_id: i64,
        product_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Variant>, bool, i64), VariantError> {
        SqlxVariantRepository::list_variants_page(self, business_id, product_id, limit, offset)
            .await
    }

    async fn create_variant(
        &self,
        business_id: i64,
        input: &VariantInput,
    ) -> Result<i64, VariantError> {
        SqlxVariantRepository::create_variant(self, business_id, input).await
    }

    async fn update_variant(
        &self,
        business_id: i64,
        id: i64,
        change: &VariantChange,
    ) -> Result<(), VariantError> {
        SqlxVariantRepository::update_variant(self, business_id, id, change).await
    }

    async fn delete_variant(&self, business_id: i64, id: i64) -> Result<(), VariantError> {
        SqlxVariantRepository::delete_variant(self, business_id, id).await
    }
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn optional_json(value: &str) -> Option<&str> {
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

fn format_go_qty(value: f64) -> String {
    format!("{value}")
}

async fn ensure_product_reference_pool(
    pool: &MySqlPool,
    business_id: i64,
    product_id: i64,
) -> Result<(), VariantError> {
    if product_id <= 0 {
        return Err(VariantError::ProductNotFound);
    }
    let row =
        sqlx::query("SELECT CAST(id AS SIGNED) FROM erp_products WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(product_id)
            .fetch_optional(pool)
            .await
            .map_err(|error| VariantError::Other(error.to_string()))?;
    if row.is_none() {
        return Err(VariantError::ProductNotFound);
    }
    Ok(())
}

async fn ensure_product_reference_tx(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    product_id: i64,
) -> Result<(), VariantError> {
    if product_id <= 0 {
        return Err(VariantError::ProductNotFound);
    }
    let row =
        sqlx::query("SELECT CAST(id AS SIGNED) FROM erp_products WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(product_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(|error| VariantError::Other(error.to_string()))?;
    if row.is_none() {
        return Err(VariantError::ProductNotFound);
    }
    Ok(())
}

fn variant_from_row(row: &MySqlRow) -> Result<Variant, VariantError> {
    Ok(Variant {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|error| VariantError::Other(error.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|error| VariantError::Other(error.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|error| VariantError::Other(error.to_string()))?,
        product_id: row
            .try_get::<i64, _>(3)
            .map_err(|error| VariantError::Other(error.to_string()))?,
        name: row
            .try_get::<String, _>(4)
            .map_err(|error| VariantError::Other(error.to_string()))?,
        sku: row
            .try_get::<Option<String>, _>(5)
            .map_err(|error| VariantError::Other(error.to_string()))?
            .unwrap_or_default(),
        barcode: row
            .try_get::<Option<String>, _>(6)
            .map_err(|error| VariantError::Other(error.to_string()))?
            .unwrap_or_default(),
        cost_price: parse_decimal(
            &row.try_get::<String, _>(7)
                .map_err(|error| VariantError::Other(error.to_string()))?,
        ),
        sale_price: parse_decimal(
            &row.try_get::<String, _>(8)
                .map_err(|error| VariantError::Other(error.to_string()))?,
        ),
        stock_quantity: parse_decimal(
            &row.try_get::<String, _>(9)
                .map_err(|error| VariantError::Other(error.to_string()))?,
        ),
        attributes: row
            .try_get::<Option<String>, _>(10)
            .map_err(|error| VariantError::Other(error.to_string()))?
            .unwrap_or_default(),
        is_active: row
            .try_get::<Option<i64>, _>(11)
            .map_err(|error| VariantError::Other(error.to_string()))?
            .map(|value| value != 0)
            .unwrap_or(false),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(|error| VariantError::Other(error.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(|error| VariantError::Other(error.to_string()))?,
    })
}

async fn create_variant_tx(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    input: &VariantInput,
) -> Result<i64, VariantError> {
    ensure_product_reference_tx(tx, business_id, input.product_id).await?;
    let result = sqlx::query(
        "INSERT INTO erp_product_variants \
           (owner_id, business_id, product_id, name, sku, barcode, cost_price, sale_price, \
            stock_quantity, attributes, is_active) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(input.product_id)
    .bind(&input.name)
    .bind(optional_text(&input.sku))
    .bind(optional_text(&input.barcode))
    .bind(format_go_qty(input.cost_price))
    .bind(format_go_qty(input.sale_price))
    .bind(format_go_qty(input.stock_quantity))
    .bind(optional_json(&input.attributes))
    .bind(input.is_active)
    .execute(&mut **tx)
    .await
    .map_err(|error| VariantError::Other(error.to_string()))?;
    Ok(result.last_insert_id() as i64)
}

async fn update_variant_tx(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    id: i64,
    change: &VariantChange,
) -> Result<(), VariantError> {
    if let Some(product_id) = change.product_id {
        ensure_product_reference_tx(tx, business_id, product_id).await?;
    }
    // Only the fields that were sent are written, so an old copy of the others
    // cannot undo a newer change.
    let mut query = QueryBuilder::<MySql>::new(
        "UPDATE erp_product_variants SET updated_at = CURRENT_TIMESTAMP",
    );
    if let Some(product_id) = change.product_id {
        query.push(", product_id = ").push_bind(product_id);
    }
    if let Some(name) = &change.name {
        query.push(", name = ").push_bind(name);
    }
    if let Some(sku) = &change.sku {
        query.push(", sku = ").push_bind(optional_text(sku));
    }
    if let Some(barcode) = &change.barcode {
        query.push(", barcode = ").push_bind(optional_text(barcode));
    }
    for (column, value) in [
        (", cost_price = ", change.cost_price),
        (", sale_price = ", change.sale_price),
        (", stock_quantity = ", change.stock_quantity),
    ] {
        if let Some(value) = value {
            query.push(column).push_bind(format_go_qty(value));
        }
    }
    if let Some(attributes) = &change.attributes {
        query
            .push(", attributes = ")
            .push_bind(optional_json(attributes));
    }
    if let Some(is_active) = change.is_active {
        query.push(", is_active = ").push_bind(is_active);
    }
    let result = query
        .push(" WHERE business_id = ")
        .push_bind(business_id)
        .push(" AND id = ")
        .push_bind(id)
        .build()
        .execute(&mut **tx)
        .await
        .map_err(|error| VariantError::Other(error.to_string()))?;
    if result.rows_affected() != 1 {
        return Err(VariantError::NotFound);
    }
    Ok(())
}
