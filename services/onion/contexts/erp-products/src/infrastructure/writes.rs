use super::*;
use onion_erp_stock_transfers::infrastructure::adjustment;
use onion_platform::{auth::AuthUser, erp_outbox::Mutation};
use serde_json::Value;
use sqlx::MySqlConnection;
#[derive(Debug)]
pub enum Error {
    Missing,
    Reference,
    Warehouse,
    Duplicate,
    Storage,
}
impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
impl From<adjustment::Error> for Error {
    fn from(e: adjustment::Error) -> Self {
        match e {
            adjustment::Error::Warehouse => Self::Warehouse,
            _ => Self::Storage,
        }
    }
}
async fn write(
    conn: &mut MySqlConnection,
    b: i64,
    id: Option<i64>,
    p: &CreateProductRequest,
) -> Result<i64, Error> {
    for (table, key) in [
        ("erp_categories", p.category_id),
        ("erp_suppliers", p.supplier_id),
        ("erp_brands", Some(p.brand_id)),
    ] {
        if let Some(key) = key.filter(|v| *v > 0) {
            // A shared lock holds the category until this write commits, so a
            // category delete (which locks it, then uncategorises its products)
            // cannot finish in between and leave this product pointing at it.
            let lock = if table == "erp_categories" {
                " FOR SHARE"
            } else {
                ""
            };
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT id FROM {table} WHERE business_id=? AND id=?{lock}"
            )))
            .bind(b)
            .bind(key)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or(Error::Reference)?;
        }
    }
    let mut q = if id.is_some() {
        QueryBuilder::<MySql>::new("UPDATE erp_products SET ")
    } else {
        let mut q = QueryBuilder::new("INSERT INTO erp_products SET owner_id=");
        q.push_bind(b).push(",business_id=").push_bind(b).push(",");
        q
    };
    q.push("category_id=NULLIF(")
        .push_bind(p.category_id)
        .push(",0),supplier_id=NULLIF(")
        .push_bind(p.supplier_id)
        .push(",0),brand_id=NULLIF(")
        .push_bind(p.brand_id)
        .push(",0),name=")
        .push_bind(&p.name);
    for (field, text) in [
        ("sku", &p.sku),
        ("barcode", &p.barcode),
        ("description", &p.description),
        ("unit", &p.unit),
        ("country_of_origin", &p.country_of_origin),
        ("hs_code", &p.hs_code),
    ] {
        q.push(",")
            .push(field)
            .push("=")
            .push_bind((!text.is_empty()).then_some(text));
    }
    for (field, value) in [
        ("cost_price", p.cost_price),
        ("sale_price", p.sale_price),
        ("compare_at_price", p.compare_at_price),
        ("tax_rate", p.tax_rate),
        ("low_stock_threshold", p.low_stock_threshold),
        ("reorder_quantity", p.reorder_quantity),
        ("weight", p.weight),
        ("length", p.length),
        ("width", p.width),
        ("height", p.height),
    ] {
        q.push(",")
            .push(field)
            .push("=")
            .push_bind(value.to_string());
    }
    for (field, value, default) in [
        ("currency", &p.currency, "USD"),
        ("weight_unit", &p.weight_unit, "kg"),
        ("dimension_unit", &p.dimension_unit, "cm"),
    ] {
        q.push(",")
            .push(field)
            .push("=")
            .push_bind(if value.is_empty() {
                default
            } else {
                value.as_str()
            });
    }
    q.push(",allow_backorder=")
        .push_bind(p.allow_backorder)
        .push(",lead_time_days=")
        .push_bind(p.lead_time_days)
        .push(",is_supply=")
        .push_bind(p.is_supply.unwrap_or_default())
        .push(",is_active=")
        .push_bind(p.is_active)
        .push(",track_inventory=")
        .push_bind(p.track_inventory);
    if let Some(id) = id {
        q.push(" WHERE business_id=")
            .push_bind(b)
            .push(" AND id=")
            .push_bind(id);
    }
    let result = q.build().execute(conn).await.map_err(|e| {
        if id.is_none()
            && e.as_database_error()
                .is_some_and(|db| db.is_unique_violation())
        {
            Error::Duplicate
        } else {
            Error::Storage
        }
    })?;
    match id {
        Some(id) => Ok(id),
        None => result
            .last_insert_id()
            .try_into()
            .map_err(|_| Error::Storage),
    }
}
/// The categories a product write must hold before it locks the product row:
/// the product's current category (an edit moving it out, or deleting it, also
/// changes that category's index entries) and the one an edit sets. Read before
/// the transaction, so its snapshot is not taken before the lock waits.
async fn categories_to_share(
    pool: &MySqlPool,
    b: i64,
    id: i64,
    edit: Option<&domain::Edit>,
) -> Result<Vec<i64>, Error> {
    let current = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT CAST(category_id AS SIGNED) FROM erp_products WHERE business_id=? AND id=?",
    )
    .bind(b)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .flatten();
    let target = edit
        .filter(|e| e.present.get("category_id").is_some())
        .and_then(|e| e.body.category_id);
    let mut ids: Vec<i64> = [current, target]
        .into_iter()
        .flatten()
        .filter(|v| *v > 0)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// Takes the categories in shared mode, in id order, before the product row:
/// a category delete locks the category and then its products, so taking them
/// the other way round could deadlock with it. A category that is gone by then
/// is left to `write`, which checks it again against the product as locked.
async fn share_categories(conn: &mut MySqlConnection, b: i64, ids: &[i64]) -> Result<(), Error> {
    for category in ids {
        sqlx::query("SELECT id FROM erp_categories WHERE business_id=? AND id=? FOR SHARE")
            .bind(b)
            .bind(category)
            .fetch_optional(&mut *conn)
            .await?;
    }
    Ok(())
}
async fn image(
    conn: &mut MySqlConnection,
    b: i64,
    id: i64,
    p: &CreateProductRequest,
) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM erp_product_images WHERE business_id=? AND product_id=? AND is_primary=TRUE",
    )
    .bind(b)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    let url = p.image_url.trim();
    if !url.is_empty() {
        sqlx::query("INSERT INTO erp_product_images(owner_id,business_id,product_id,url,alt,position,is_primary) VALUES(?,?,?,?,NULLIF(?,''),0,TRUE)").bind(b).bind(b).bind(id).bind(url).bind(&p.name).execute(conn).await?;
    }
    Ok(())
}
impl Store {
    pub async fn create(
        &self,
        b: i64,
        u: &AuthUser,
        p: CreateProductRequest,
    ) -> Result<i64, Error> {
        let mut tx = self.0.begin().await?;
        let id = write(&mut tx, b, None, &p).await?;
        adjustment::product_stock(
            &mut tx,
            b,
            id,
            Some(p.opening_warehouse_id.unwrap_or_default()),
            p.stock_quantity,
        )
        .await?;
        image(&mut tx, b, id, &p).await?;
        Mutation {
            business_id: b,
            entity: "product",
            entity_id: id,
            actor_id: u.user_id,
            ip: &u.ip,
            action: "created",
            old: Value::Null,
            new: domain::input_snapshot(&p),
        }
        .append(&mut tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }
    pub async fn modify(
        &self,
        b: i64,
        u: &AuthUser,
        id: i64,
        edit: Option<domain::Edit>,
    ) -> Result<(), Error> {
        let stock = edit
            .as_ref()
            .is_some_and(|e| e.present.get("stock_quantity").is_some());
        let mut attempt = 0;
        let (mut tx, current) = loop {
            let categories = categories_to_share(&self.0, b, id, edit.as_ref()).await?;
            let mut tx = self.0.begin().await?;
            share_categories(&mut tx, b, &categories).await?;
            let row = sqlx::query(sqlx::AssertSqlSafe(format!(
                "{BASE}{DETAIL} AND p.id=? FOR UPDATE"
            )))
            .bind(b)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::Missing)?;
            let current = product(row, false)?;
            attempt += 1;
            // Another edit moved the product after the categories were read:
            // start again, so its category is locked before the product too.
            let moved = current.category_id > 0 && !categories.contains(&current.category_id);
            if !moved || attempt == 3 {
                break (tx, current);
            }
        };
        let old = domain::snapshot(&current);
        let (action, new) = if let Some(edit) = edit {
            let replace = edit.present.get("image_url").is_some();
            let p = edit.merge(current);
            if stock {
                adjustment::product_stock(&mut tx, b, id, None, p.stock_quantity).await?;
            }
            write(&mut tx, b, Some(id), &p).await?;
            if replace {
                image(&mut tx, b, id, &p).await?;
            }
            ("updated", domain::input_snapshot(&p))
        } else {
            sqlx::query("DELETE FROM erp_products WHERE business_id=? AND id=?")
                .bind(b)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            ("deleted", Value::Null)
        };
        Mutation {
            business_id: b,
            entity: "product",
            entity_id: id,
            actor_id: u.user_id,
            ip: &u.ip,
            action,
            old,
            new,
        }
        .append(&mut tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
