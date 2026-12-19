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
pub async fn receiving_location(
    conn: &mut sqlx::MySqlConnection,
    b: i64,
    warehouse: i64,
) -> Result<i64, Error> {
    if warehouse == 0 {
        return Ok(super::pos::location(conn, b, 0).await?);
    }
    warehouse_location_id(conn, b, warehouse)
        .await
        .map_err(|e| {
            if e.starts_with("warehouse not found:") {
                Error::Warehouse
            } else {
                Error::Storage
            }
        })
}
pub struct ReceiptLine {
    pub product: i64,
    pub quantity: f64,
    pub cost: f64,
}
pub async fn receive(
    conn: &mut sqlx::MySqlConnection,
    b: i64,
    location_id: i64,
    po: i64,
    items: impl IntoIterator<Item = ReceiptLine>,
) -> Result<(), Error> {
    let mut items = items.into_iter().peekable();
    if items.peek().is_none() {
        return Ok(());
    }
    let id=sqlx::query("INSERT INTO erp_purchase_order_receipts(owner_id,business_id,purchase_order_id,received_by) VALUES(?,?,?,?)").bind(b).bind(b).bind(po).bind(b).execute(&mut *conn).await?.last_insert_id();
    let reference_id = Some(i64::try_from(id).map_err(|_| Error::Storage)?);
    let note = format!("received from purchase order {po}");
    for line in items {
        let m = Movement {
            created_by: Some(b),
            employee: None,
            business_id: b,
            location_id,
            product_id: line.product,
            entry_type: "purchase",
            change: line.quantity,
            reference_id,
            reference_type: "purchase_order_receipt",
            transfer_group: None,
            channel: "erp",
            note: &note,
            allow_negative: false,
        };
        let (before, after, _, applied) =
            super::apply_movement_level_tx(conn, &m)
                .await
                .map_err(|e| {
                    if e == INSUFFICIENT_STOCK {
                        Error::Insufficient
                    } else {
                        Error::Storage
                    }
                })?;
        if applied {
            let quantity = super::inbound_layer_quantity(before, after);
            if quantity > 0. {
                super::insert_cost_layer(conn, &m, m.reference_type, quantity, line.cost)
                    .await
                    .map_err(|_| Error::Storage)?;
            }
        }
        sqlx::query("INSERT INTO erp_inventory_transactions(owner_id,business_id,product_id,type,quantity_change,quantity_before,quantity_after,reference_id,reference_type,created_by,notes) VALUES(?,?,?,'purchase',?,?,?,?,'purchase_order',?,?)")
        .bind(b).bind(b).bind(line.product).bind(line.quantity.to_string()).bind(before.to_string()).bind(after.to_string()).bind(po).bind(b).bind(&note).execute(&mut *conn).await?;
    }
    Ok(())
}
pub async fn product_stock(
    conn: &mut sqlx::MySqlConnection,
    b: i64,
    product: i64,
    opening: Option<i64>,
    quantity: f64,
) -> Result<(), Error> {
    let Some(warehouse) = opening else {
        return Ok(super::pos::set_total(conn, b, product, quantity, false).await?);
    };
    if quantity == 0. {
        return Ok(());
    }
    let location_id = receiving_location(conn, b, warehouse).await?;
    let m = Movement {
        created_by: None,
        employee: None,
        business_id: b,
        location_id,
        product_id: product,
        entry_type: "opening",
        change: quantity,
        reference_id: Some(product),
        reference_type: "product",
        transfer_group: None,
        channel: "erp",
        note: "product opening stock",
        allow_negative: false,
    };
    single_movement(conn, &m)
        .await
        .map_err(|_| Error::Storage)?;
    Ok(())
}
