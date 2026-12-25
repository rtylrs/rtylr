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
/// Goods that arrived. Without a cost the product's cost price is used.
pub struct Arrival {
    pub product: i64,
    pub quantity: f64,
    pub cost: Option<f64>,
}
/// What the stock movements of a receipt point back to.
pub struct Receipt<'a> {
    pub reference_type: &'a str,
    pub reference_id: i64,
    pub channel: &'a str,
    pub note: &'a str,
    /// The employee who took the goods in; their id is also recorded as the creator.
    pub employee: Option<i64>,
}
pub struct Received {
    pub product: i64,
    pub quantity: f64,
    pub before: f64,
    pub after: f64,
}
/// The stock location of a POS location: where its sales take stock from.
pub async fn till_location(
    conn: &mut sqlx::MySqlConnection,
    b: i64,
    branch: i64,
) -> Result<i64, Error> {
    Ok(super::pos::location(conn, b, branch).await?)
}
/// Adds goods at `location_id` inside the caller's transaction, one movement per product in
/// product order. The caller holds a lock that every writer of the reference takes first, so a
/// retried receipt never adds the goods twice.
pub async fn receive_for(
    conn: &mut sqlx::MySqlConnection,
    b: i64,
    location_id: i64,
    receipt: &Receipt<'_>,
    items: impl IntoIterator<Item = Arrival>,
) -> Result<Vec<Received>, Error> {
    let mut lines = std::collections::BTreeMap::<i64, Vec<Arrival>>::new();
    for line in items {
        lines.entry(line.product).or_default().push(line);
    }
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    let products = lock_products(conn, b, lines.keys().copied()).await?;
    let mut totals = Vec::with_capacity(lines.len());
    for (product, arrived) in lines {
        let fallback = products.cost(product).map_err(|_| Error::Storage)?;
        let total = match arrived.as_slice() {
            [line] => (line.quantity, line.cost.unwrap_or(fallback)),
            _ => {
                // Stock keeps three decimals; summing them as floats can leave a trace below.
                let sum = arrived.iter().map(|line| line.quantity).sum::<f64>();
                let quantity = (sum * 1000.0).round() / 1000.0;
                let value = arrived
                    .iter()
                    .map(|line| line.quantity * line.cost.unwrap_or(fallback))
                    .sum::<f64>();
                (
                    quantity,
                    if quantity > 0.0 {
                        value / quantity
                    } else {
                        fallback
                    },
                )
            }
        };
        totals.push((product, total.0, total.1));
    }
    let entries = totals
        .iter()
        .map(|&(product, quantity, cost)| Entry {
            movement: Movement {
                created_by: Some(receipt.employee.unwrap_or(b)),
                employee: receipt.employee,
                business_id: b,
                location_id,
                product_id: product,
                entry_type: "purchase",
                change: quantity,
                reference_id: Some(receipt.reference_id),
                reference_type: receipt.reference_type,
                transfer_group: None,
                channel: receipt.channel,
                note: receipt.note,
                allow_negative: false,
            },
            cost: Cost::Unit(cost),
            counted: None,
        })
        .collect::<Vec<_>>();
    let posted = post(conn, &products, &entries, References::Guarded)
        .await
        .map_err(movement_error)?;
    Ok(totals
        .into_iter()
        .zip(posted)
        .map(|((product, quantity, _), line)| Received {
            product,
            quantity,
            before: line.before,
            after: line.after,
        })
        .collect())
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
    let note = format!("received from purchase order {po}");
    let receipt = Receipt {
        reference_type: "purchase_order_receipt",
        reference_id: i64::try_from(id).map_err(|_| Error::Storage)?,
        channel: "erp",
        note: &note,
        employee: None,
    };
    let arrivals = items.iter().map(|line| Arrival {
        product: line.product,
        quantity: line.quantity,
        cost: Some(line.cost),
    });
    let lines = receive_for(conn, b, location_id, &receipt, arrivals).await?;
    for batch in lines.chunks(BATCH) {
        QueryBuilder::<MySql>::new("INSERT INTO erp_inventory_transactions(owner_id,business_id,product_id,type,quantity_change,quantity_before,quantity_after,reference_id,reference_type,created_by,notes) ")
            .push_values(batch, |mut row, line| {
                row.push_bind(b)
                    .push_bind(b)
                    .push_bind(line.product)
                    .push("'purchase'")
                    .push_bind(line.quantity.to_string())
                    .push_bind(line.before.to_string())
                    .push_bind(line.after.to_string())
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
