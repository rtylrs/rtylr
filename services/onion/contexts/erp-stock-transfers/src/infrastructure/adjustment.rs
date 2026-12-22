use super::batch::BATCH;
use super::{
    format_qty, lock_products, native_location, post, single_movement, warehouse_location_id, Cost,
    Entry, Movement, References, INSUFFICIENT_STOCK,
};
use sqlx::{MySql, QueryBuilder};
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
fn movement_error(error: String) -> Error {
    if error == INSUFFICIENT_STOCK {
        Error::Insufficient
    } else {
        Error::Storage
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
    let line = single_movement(&mut tx, &m).await.map_err(movement_error)?;
    sqlx::query("INSERT INTO erp_inventory_transactions(owner_id,business_id,product_id,type,quantity_change,quantity_before,quantity_after,notes) VALUES(?,?,?,?,?,?,?,NULLIF(?,''))").bind(b).bind(b).bind(product).bind(kind).bind(change.to_string()).bind(line.before.to_string()).bind(line.after.to_string()).bind(note).execute(&mut *tx).await?;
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
    let items = items.into_iter().collect::<Vec<_>>();
    if items.is_empty() {
        return Ok(());
    }
    let id=sqlx::query("INSERT INTO erp_purchase_order_receipts(owner_id,business_id,purchase_order_id,received_by) VALUES(?,?,?,?)").bind(b).bind(b).bind(po).bind(b).execute(&mut *conn).await?.last_insert_id();
    let reference_id = Some(i64::try_from(id).map_err(|_| Error::Storage)?);
    let note = format!("received from purchase order {po}");
    let products = lock_products(conn, b, items.iter().map(|line| line.product)).await?;
    let entries = items
        .iter()
        .map(|line| Entry {
            movement: Movement {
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
            },
            cost: Cost::Unit(line.cost),
            counted: None,
        })
        .collect::<Vec<_>>();
    let posted = post(conn, &products, &entries, References::Guarded)
        .await
        .map_err(movement_error)?;
    let lines = items.iter().zip(posted).collect::<Vec<_>>();
    for batch in lines.chunks(BATCH) {
        QueryBuilder::<MySql>::new("INSERT INTO erp_inventory_transactions(owner_id,business_id,product_id,type,quantity_change,quantity_before,quantity_after,reference_id,reference_type,created_by,notes) ")
            .push_values(batch, |mut row, (line, posted)| {
                row.push_bind(b)
                    .push_bind(b)
                    .push_bind(line.product)
                    .push("'purchase'")
                    .push_bind(line.quantity.to_string())
                    .push_bind(posted.before.to_string())
                    .push_bind(posted.after.to_string())
                    .push_bind(po)
                    .push("'purchase_order'")
                    .push_bind(b)
                    .push_bind(&note);
            })
            .build()
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}
/// Sets each product's level to its counted quantity and records the differences.
/// The caller holds the stock take's row lock.
pub async fn reconcile(
    conn: &mut sqlx::MySqlConnection,
    b: i64,
    location_id: i64,
    stock_take: i64,
    counts: &[(i64, f64)],
) -> Result<(), String> {
    let note = format!("stock take {stock_take} reconciliation");
    let products = lock_products(conn, b, counts.iter().map(|(product, _)| *product))
        .await
        .map_err(|error| format!("stock_core: lock products: {error}"))?;
    let entries = counts
        .iter()
        .map(|(product, counted)| Entry {
            movement: Movement {
                created_by: Some(b),
                employee: None,
                business_id: b,
                location_id,
                product_id: *product,
                entry_type: "count",
                change: 0.0,
                reference_id: Some(stock_take),
                reference_type: "stock_take",
                transfer_group: None,
                channel: "erp",
                note: &note,
                allow_negative: false,
            },
            cost: Cost::Product,
            counted: Some(*counted),
        })
        .collect::<Vec<_>>();
    let posted = post(conn, &products, &entries, References::Guarded).await?;
    let changed = counts
        .iter()
        .zip(posted)
        .filter(|(_, line)| line.change != 0.0)
        .collect::<Vec<_>>();
    for batch in changed.chunks(BATCH) {
        QueryBuilder::<MySql>::new("INSERT INTO erp_inventory_transactions(owner_id,business_id,product_id,type,quantity_change,quantity_before,quantity_after,reference_id,reference_type,created_by,notes) ")
            .push_values(batch, |mut row, ((product, _), line)| {
                row.push_bind(b)
                    .push_bind(b)
                    .push_bind(*product)
                    .push("'adjustment'")
                    .push_bind(format_qty(line.change))
                    .push_bind(format_qty(line.before))
                    .push_bind(format_qty(line.after))
                    .push_bind(stock_take)
                    .push("'stock_take'")
                    .push_bind(b)
                    .push_bind(&note);
            })
            .build()
            .execute(&mut *conn)
            .await
            .map_err(|error| error.to_string())?;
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
