use async_trait::async_trait;
use chrono::NaiveDateTime;
use serde::Deserialize;
use sqlx::mysql::{MySqlConnection, MySqlPool};
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::StoreProductRepository;
use crate::domain::{StoreProduct, StoreProductError, StoreProductInput};

#[derive(Clone)]
pub struct SqlxStoreProductRepository {
    pool: MySqlPool,
}

impl SqlxStoreProductRepository {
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

fn format_price(value: f64) -> String {
    format!("{value:.2}")
}

fn parse_monetary(value: Option<String>) -> f64 {
    value
        .filter(|text| !text.is_empty())
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(0.0)
}

#[derive(Deserialize, Default)]
struct ProductImageInput {
    #[serde(default)]
    url: String,
    #[serde(default)]
    alt: String,
}

fn parse_image_inputs(images_json: &str) -> Vec<ProductImageInput> {
    let raw = images_json.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    if let Ok(objects) = serde_json::from_str::<Vec<ProductImageInput>>(raw) {
        return objects;
    }
    if let Ok(urls) = serde_json::from_str::<Vec<String>>(raw) {
        return urls
            .into_iter()
            .map(|url| ProductImageInput {
                url,
                alt: String::new(),
            })
            .collect();
    }
    Vec::new()
}

async fn sync_catalog_images(
    conn: &mut MySqlConnection,
    owner_id: i64,
    business_id: i64,
    product_id: i64,
    images_json: &str,
) -> Result<(), StoreProductError> {
    sqlx::query("DELETE FROM erp_product_images WHERE business_id = ? AND product_id = ?")
        .bind(business_id)
        .bind(product_id)
        .execute(&mut *conn)
        .await
        .map_err(StoreProductError::other)?;

    let images = parse_image_inputs(images_json)
        .into_iter()
        .enumerate()
        .filter(|(_, image)| !image.url.trim().is_empty())
        .collect::<Vec<_>>();
    for batch in images.chunks(500) {
        QueryBuilder::<MySql>::new(
            "INSERT INTO erp_product_images \
               (owner_id, business_id, product_id, url, alt, position, is_primary) ",
        )
        .push_values(batch, |mut row, (position, image)| {
            row.push_bind(owner_id)
                .push_bind(business_id)
                .push_bind(product_id)
                .push_bind(image.url.trim())
                .push_bind(optional(image.alt.trim()))
                .push_bind(*position as i32)
                .push_bind(*position == 0);
        })
        .build()
        .execute(&mut *conn)
        .await
        .map_err(StoreProductError::other)?;
    }
    Ok(())
}

async fn sync_catalog_product(
    conn: &mut MySqlConnection,
    owner_id: i64,
    business_id: i64,
    product_id: i64,
    input: &StoreProductInput,
) -> Result<i64, StoreProductError> {
    if product_id != 0 {
        let existing = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(id AS SIGNED) FROM erp_products \
             WHERE business_id = ? AND id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(product_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(StoreProductError::other)?;
        if existing.is_none() {
            return Err(StoreProductError::other("sql: no rows in result set"));
        }
        sqlx::query(
            "UPDATE erp_products SET name = ?, description = ?, sale_price = ?, \
                    compare_at_price = ?, is_active = TRUE \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.title)
        .bind(optional(&input.description))
        .bind(format_price(input.price))
        .bind(format_price(input.compare_at_price))
        .bind(business_id)
        .bind(product_id)
        .execute(&mut *conn)
        .await
        .map_err(StoreProductError::other)?;
        sync_catalog_images(conn, owner_id, business_id, product_id, &input.images).await?;
        return Ok(product_id);
    }

    let result = sqlx::query(
        "INSERT INTO erp_products \
           (owner_id, business_id, name, description, sale_price, compare_at_price, is_active, track_inventory) \
         VALUES (?, ?, ?, ?, ?, ?, TRUE, TRUE)",
    )
    .bind(owner_id)
    .bind(business_id)
    .bind(&input.title)
    .bind(optional(&input.description))
    .bind(format_price(input.price))
    .bind(format_price(input.compare_at_price))
    .execute(&mut *conn)
    .await
    .map_err(StoreProductError::other)?;
    let product_id = result.last_insert_id() as i64;
    sync_catalog_images(conn, owner_id, business_id, product_id, &input.images).await?;
    Ok(product_id)
}

fn product_from_catalog_row(
    row: &sqlx::mysql::MySqlRow,
) -> Result<StoreProduct, StoreProductError> {
    Ok(StoreProduct {
        id: row
            .try_get::<i64, _>("id")
            .map_err(StoreProductError::other)?,
        owner_id: row
            .try_get::<i64, _>("owner_id")
            .map_err(StoreProductError::other)?,
        business_id: row
            .try_get::<i64, _>("business_id")
            .map_err(StoreProductError::other)?,
        product_id: row
            .try_get::<Option<i64>, _>("product_id")
            .map_err(StoreProductError::other)?
            .unwrap_or_default(),
        title: row
            .try_get::<String, _>("title")
            .map_err(StoreProductError::other)?,
        slug: row
            .try_get::<Option<String>, _>("slug")
            .map_err(StoreProductError::other)?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>("description")
            .map_err(StoreProductError::other)?
            .unwrap_or_default(),
        images: row
            .try_get::<Option<String>, _>("images")
            .map_err(StoreProductError::other)?
            .unwrap_or_default(),
        price: parse_monetary(
            row.try_get::<Option<String>, _>("price")
                .map_err(StoreProductError::other)?,
        ),
        compare_at_price: parse_monetary(
            row.try_get::<Option<String>, _>("compare_at_price")
                .map_err(StoreProductError::other)?,
        ),
        is_published: row
            .try_get::<Option<i64>, _>("is_published")
            .map_err(StoreProductError::other)?
            .map(|value| value != 0)
            .unwrap_or(false),
        sort_order: row
            .try_get::<Option<i64>, _>("sort_order")
            .map_err(StoreProductError::other)?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>("created_at")
            .map_err(StoreProductError::other)?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>("updated_at")
            .map_err(StoreProductError::other)?,
    })
}

#[async_trait]
impl StoreProductRepository for SqlxStoreProductRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<StoreProduct>, StoreProductError> {
        let rows = sqlx::query(
            "WITH store_product_page AS ( \
                SELECT id, owner_id, business_id, product_id, title, slug, description, \
                       images, price, compare_at_price, is_published, sort_order, \
                       CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
                FROM store_products store_product \
                WHERE store_product.business_id = ? \
                  AND NOT EXISTS ( \
                      SELECT 1 FROM erp_products supply \
                      WHERE supply.business_id = store_product.business_id \
                        AND supply.id = store_product.product_id \
                        AND supply.is_supply = TRUE \
                  ) \
                ORDER BY store_product.sort_order ASC, store_product.id ASC \
                LIMIT 200 \
             ), \
             catalog_product_page AS ( \
                SELECT DISTINCT page.business_id, page.product_id \
                FROM store_product_page page \
                WHERE page.product_id IS NOT NULL \
             ), \
             catalog_images AS ( \
                SELECT images.business_id, images.product_id, JSON_ARRAYAGG(images.url) AS images \
                FROM erp_product_images images \
                INNER JOIN catalog_product_page page \
                  ON page.business_id = images.business_id AND page.product_id = images.product_id \
                GROUP BY images.business_id, images.product_id \
             ) \
             SELECT CAST(sp.id AS SIGNED) AS id, CAST(sp.owner_id AS SIGNED) AS owner_id, \
                    CAST(sp.business_id AS SIGNED) AS business_id, \
                    CAST(sp.product_id AS SIGNED) AS product_id, \
                    COALESCE(ep.name, sp.title) AS title, sp.slug, \
                    COALESCE(ep.description, sp.description) AS description, \
                    CAST(COALESCE(epi.images, sp.images, JSON_ARRAY()) AS CHAR) AS images, \
                    CAST(COALESCE(ep.sale_price, sp.price) AS CHAR) AS price, \
                    CAST(COALESCE(ep.compare_at_price, sp.compare_at_price) AS CHAR) AS compare_at_price, \
                    CAST(sp.is_published AS SIGNED) AS is_published, \
                    CAST(sp.sort_order AS SIGNED) AS sort_order, \
                    CAST(sp.created_at AS DATETIME) AS created_at, CAST(sp.updated_at AS DATETIME) AS updated_at \
             FROM store_product_page sp \
             LEFT JOIN erp_products ep \
               ON ep.business_id = sp.business_id AND ep.id = sp.product_id \
             LEFT JOIN catalog_images epi \
               ON epi.business_id = sp.business_id AND epi.product_id = sp.product_id \
             ORDER BY sp.sort_order ASC, sp.id ASC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(StoreProductError::other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(product_from_catalog_row(&row)?);
        }
        Ok(items)
    }

    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &StoreProductInput,
    ) -> Result<i64, StoreProductError> {
        let mut tx = self.pool.begin().await.map_err(StoreProductError::other)?;
        let product_id =
            sync_catalog_product(&mut *tx, owner_id, business_id, input.product_id, input).await?;
        let result = sqlx::query(
            "INSERT INTO store_products \
               (owner_id, business_id, product_id, title, slug, description, images, price, \
                compare_at_price, is_published, sort_order) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(if product_id != 0 {
            Some(product_id)
        } else {
            None
        })
        .bind(&input.title)
        .bind(optional(&input.slug))
        .bind(optional(&input.description))
        .bind(optional(&input.images))
        .bind(format_price(input.price))
        .bind(format_price(input.compare_at_price))
        .bind(input.is_published)
        .bind(input.sort_order as i32)
        .execute(&mut *tx)
        .await
        .map_err(StoreProductError::other)?;
        let id = result.last_insert_id() as i64;
        tx.commit().await.map_err(StoreProductError::other)?;
        Ok(id)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StoreProductInput,
    ) -> Result<(), StoreProductError> {
        let mut tx = self.pool.begin().await.map_err(StoreProductError::other)?;
        let linked = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT CAST(product_id AS SIGNED) FROM store_products \
             WHERE business_id = ? AND id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(StoreProductError::other)?;
        let linked_product_id = match linked {
            Some(value) => value,
            None => return Err(StoreProductError::NotFound),
        };
        let mut product_id = input.product_id;
        if product_id == 0 {
            if let Some(linked_product_id) = linked_product_id {
                product_id = linked_product_id;
            }
        }
        let product_id =
            sync_catalog_product(&mut *tx, business_id, business_id, product_id, input).await?;
        let result = sqlx::query(
            "UPDATE store_products SET product_id = ?, title = ?, slug = ?, description = ?, \
                    images = ?, price = ?, compare_at_price = ?, is_published = ?, sort_order = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(if product_id != 0 {
            Some(product_id)
        } else {
            None
        })
        .bind(&input.title)
        .bind(optional(&input.slug))
        .bind(optional(&input.description))
        .bind(optional(&input.images))
        .bind(format_price(input.price))
        .bind(format_price(input.compare_at_price))
        .bind(input.is_published)
        .bind(input.sort_order as i32)
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(StoreProductError::other)?;
        if result.rows_affected() == 0 {
            return Err(StoreProductError::NotFound);
        }
        tx.commit().await.map_err(StoreProductError::other)?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), StoreProductError> {
        sqlx::query("DELETE FROM store_products WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(StoreProductError::other)?;
        Ok(())
    }
}
