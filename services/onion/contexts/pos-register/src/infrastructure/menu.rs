use super::Catalog;
use onion_erp_stock_transfers::infrastructure::pos::set_menu_total;
use sqlx::Row;
use std::collections::HashMap;
use voxie_contracts::contracts::pos::menu_item::v1::types::{
    CreateMenuItemRequest, MenuItem, UpdateMenuItemBody,
};

async fn insert_image(
    conn: &mut sqlx::MySqlConnection,
    b: i64,
    id: i64,
    name: &str,
    url: &str,
) -> sqlx::Result<()> {
    if !url.is_empty() {
        sqlx::query("INSERT INTO erp_product_images(owner_id,business_id,product_id,url,alt,position,is_primary) VALUES(?,?,?,?,NULLIF(?,''),0,TRUE)")
            .bind(b).bind(b).bind(id).bind(url).bind(name).execute(conn).await?;
    }
    Ok(())
}
impl Catalog {
    pub async fn create_menu(&self, b: i64, r: CreateMenuItemRequest) -> sqlx::Result<i64> {
        let mut tx = self.0.begin().await?;
        let result=sqlx::query("INSERT INTO erp_products(owner_id,business_id,name,sku,sale_price,description,is_active) VALUES(?,?,?,NULLIF(?,''),?,NULLIF(?,''),TRUE)")
            .bind(b).bind(b).bind(&r.name).bind(r.sku).bind(format!("{:.2}",r.sale_price)).bind(r.description).execute(&mut *tx).await?;
        let id =
            i64::try_from(result.last_insert_id()).map_err(|e| sqlx::Error::Decode(e.into()))?;
        insert_image(
            &mut tx,
            b,
            id,
            &r.name,
            r.image_url.as_deref().unwrap_or_default(),
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }
    pub async fn update_menu(&self, b: i64, id: i64, r: UpdateMenuItemBody) -> sqlx::Result<()> {
        let mut tx = self.0.begin().await?;
        set_menu_total(&mut tx, b, id, r.stock).await?;
        sqlx::query("UPDATE erp_products SET name=COALESCE(NULLIF(?,''),name),sale_price=?,description=IF(?,NULLIF(?,''),description),is_active=?,updated_at=CURRENT_TIMESTAMP WHERE business_id=? AND id=?")
            .bind(&r.name).bind(format!("{:.2}",r.sale_price)).bind(r.description.is_some()).bind(r.description).bind(r.is_active).bind(b).bind(id).execute(&mut *tx).await?;
        if let Some(url) = r.image_url {
            sqlx::query("DELETE FROM erp_product_images WHERE business_id=? AND product_id=? AND is_primary=TRUE").bind(b).bind(id).execute(&mut *tx).await?;
            insert_image(&mut tx, b, id, &r.name, &url).await?;
        }
        tx.commit().await
    }
    pub async fn menu(&self, b: i64) -> sqlx::Result<Vec<MenuItem>> {
        // Categories in the business's own order, then by name; uncategorised items last.
        // Stock is totalled on its own so the products do not wait for it. The stock view cannot take
        // the business filter, so it would total every tenant's stock.
        let products=sqlx::query("SELECT p.id,p.owner_id,p.category_id,COALESCE(c.name,'Other') category,p.name,p.sku,p.barcode,p.description,
            CAST(COALESCE(p.sale_price,0) AS DOUBLE) price,CAST(COALESCE(p.cost_price,0) AS DOUBLE) cost,CAST(COALESCE(p.tax_rate,0) AS DOUBLE) tax,
            CAST(COALESCE(p.stock_quantity,0) AS DOUBLE) stock,p.track_inventory,p.allow_backorder,p.is_active,
            DATE_FORMAT(p.created_at,'%Y-%m-%dT%H:%i:%sZ') created,DATE_FORMAT(p.updated_at,'%Y-%m-%dT%H:%i:%sZ') updated
            FROM erp_products p LEFT JOIN erp_categories c ON c.business_id=p.business_id AND c.id=p.category_id
            WHERE p.business_id=? AND p.is_active=TRUE AND p.is_supply=FALSE ORDER BY c.id IS NULL,c.position,c.name,c.id,p.name,p.id").bind(b).fetch_all(&self.0);
        let stock=sqlx::query_as::<_,(i64,f64)>("SELECT product_id,CAST(SUM(on_hand) AS DOUBLE) FROM stock_levels WHERE business_id=? GROUP BY owner_id,product_id ORDER BY owner_id")
            .bind(b).fetch_all(&self.0);
        let images=sqlx::query_as::<_,(i64,String)>("SELECT product_id,url FROM erp_product_images WHERE business_id=? ORDER BY product_id,is_primary DESC,position,id")
            .bind(b).fetch_all(&self.0);
        let (rows, stock, images) = tokio::try_join!(products, stock, images)?;
        let mut covers = HashMap::with_capacity(images.len());
        for (product, url) in images {
            covers.entry(product).or_insert(url);
        }
        let mut totals = HashMap::<i64, Vec<f64>>::with_capacity(stock.len());
        for (product, total) in stock {
            totals.entry(product).or_default().push(total);
        }
        let mut items = Vec::with_capacity(rows.len());
        for r in rows {
            let text = |key: &str| {
                r.try_get::<Option<String>, _>(key)
                    .map(Option::unwrap_or_default)
            };
            let id: i64 = r.try_get("id")?;
            let item = MenuItem {
                id,
                product_id: Some(id),
                owner_id: r.try_get("owner_id")?,
                category_id: r
                    .try_get::<Option<i64>, _>("category_id")?
                    .unwrap_or_default(),
                name: text("name")?,
                category: text("category")?,
                sku: text("sku")?,
                barcode: text("barcode")?,
                description: text("description")?,
                image_url: covers.get(&id).cloned().unwrap_or_default(),
                created_at: text("created")?,
                updated_at: text("updated")?,
                sale_price: r.try_get("price")?,
                unit_cost: Some(r.try_get("cost")?),
                tax_rate: r.try_get("tax")?,
                stock: r.try_get("stock")?,
                track_inventory: Some(
                    r.try_get::<Option<bool>, _>("track_inventory")?
                        .unwrap_or_default(),
                ),
                allow_backorder: Some(r.try_get("allow_backorder")?),
                is_active: r.try_get("is_active")?,
            };
            // A product stocked under several owners is listed once for each.
            match totals.get(&id) {
                Some(totals) => items.extend(totals.iter().map(|&stock| MenuItem {
                    stock,
                    ..item.clone()
                })),
                None => items.push(item),
            }
        }
        Ok(items)
    }
}
