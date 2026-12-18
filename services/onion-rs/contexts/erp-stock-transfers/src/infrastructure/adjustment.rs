use super::{
    native_location, single_movement, warehouse_location_id, Movement, INSUFFICIENT_STOCK,
};
#[derive(Debug)]
pub enum Error {
    Product,
    Warehouse,
    Required,
    Insufficient,
    Storage,
}
impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub async fn adjust(
    pool: &sqlx::MySqlPool,
    b: i64,
    product: i64,
    mut warehouse: i64,
    kind: &str,
    change: f64,
    note: &str,
) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT id FROM erp_products WHERE business_id=? AND owner_id=? AND id=?")
        .bind(b)
        .bind(b)
        .bind(product)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::Product)?;
    if warehouse == 0 {
        let ids = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM erp_warehouses WHERE business_id=? AND is_active=1 ORDER BY id LIMIT 2",
        )
        .bind(b)
        .fetch_all(&mut *tx)
        .await?;
        warehouse = match ids.as_slice() {
            [] => 0,
            [id] => *id,
            _ => return Err(Error::Required),
        };
    }
    let location_id = if warehouse == 0 {
        native_location(&mut tx, b, 0).await?
    } else {
        warehouse_location_id(&mut tx, b, warehouse)
            .await
            .map_err(|e| {
                if e.starts_with("warehouse not found:") {
                    Error::Warehouse
                } else {
                    Error::Storage
                }
            })?
    };
    let m = Movement {
        created_by: Some(b),
        employee: None,
        business_id: b,
        location_id,
        product_id: product,
        entry_type: kind,
        change,
        reference_id: None,
        reference_type: "",
        transfer_group: None,
        channel: "erp",
        note,
        allow_negative: false,
    };
    let (before, after, _) = single_movement(&mut tx, &m).await.map_err(|e| {
        if e == INSUFFICIENT_STOCK {
            Error::Insufficient
        } else {
            Error::Storage
        }
    })?;
    sqlx::query("INSERT INTO erp_inventory_transactions(owner_id,business_id,product_id,type,quantity_change,quantity_before,quantity_after,notes) VALUES(?,?,?,?,?,?,?,NULLIF(?,''))").bind(b).bind(b).bind(product).bind(kind).bind(change.to_string()).bind(before.to_string()).bind(after.to_string()).bind(note).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
