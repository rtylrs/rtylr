use crate::domain::PublicSale;
use sqlx::{MySqlConnection, MySqlPool};

async fn allocate(conn: &mut MySqlConnection, business: i64) -> sqlx::Result<String> {
    let prefix = chrono::Utc::now().format("ORD-%Y%m%d-").to_string();
    sqlx::query(
        "INSERT INTO pos_order_sequences (business_id,prefix,last_sequence) VALUES (?,?,0)
        ON DUPLICATE KEY UPDATE last_sequence=last_sequence",
    )
    .bind(business)
    .bind(&prefix)
    .execute(&mut *conn)
    .await?;
    let current: i64 = sqlx::query_scalar(
        "SELECT last_sequence FROM pos_order_sequences WHERE business_id=? AND prefix=? FOR UPDATE",
    )
    .bind(business)
    .bind(&prefix)
    .fetch_one(&mut *conn)
    .await?;
    // Imports may have inserted numbers beyond the sequence row.
    let existing:u64=sqlx::query_scalar("SELECT CAST(COALESCE(MAX(CAST(SUBSTRING_INDEX(order_number,'-',-1) AS UNSIGNED)),0) AS UNSIGNED)
        FROM pos_orders WHERE business_id=? AND order_number LIKE CONCAT(?,'%') AND order_number REGEXP '^ORD-[0-9]{8}-[0-9]+$'")
        .bind(business).bind(&prefix).fetch_one(&mut *conn).await?;
    let next = current
        .max(
            i64::try_from(existing)
                .map_err(|_| sqlx::Error::Protocol("order number overflow".into()))?,
        )
        .checked_add(1)
        .ok_or_else(|| sqlx::Error::Protocol("order sequence exhausted".into()))?;
    sqlx::query("UPDATE pos_order_sequences SET last_sequence=? WHERE business_id=? AND prefix=?")
        .bind(next)
        .bind(business)
        .bind(&prefix)
        .execute(conn)
        .await?;
    Ok(format!("{prefix}{next:04}"))
}

fn optional(value: &str) -> Option<&str> {
    (!value.is_empty()).then_some(value)
}

pub(super) async fn insert_public(
    pool: &MySqlPool,
    sale: &PublicSale<'_>,
) -> sqlx::Result<(i64, String)> {
    let req = sale.request;
    let business = req.owner_id;
    let mut tx = pool.begin().await?;
    let number = allocate(&mut tx, business).await?;
    let (subtotal, tax) = sale.totals();
    let notes = sale.notes();
    let result=sqlx::query("INSERT INTO pos_orders
        (owner_id,business_id,location_id,table_id,order_number,type,status,customer_id,customer_name,customer_phone,
        subtotal,tax_amount,total,payment_status,notes,created_at,updated_at)
        VALUES (?,?,?,?,?,?,'pending',NULL,?,?,?,?,?,'unpaid',?,NOW(),NOW())")
        .bind(business).bind(business).bind(req.location_id.filter(|n|*n>0)).bind(req.table_id.filter(|n|*n>0))
        .bind(&number).bind(sale.order_type()).bind(optional(&req.customer_name)).bind(optional(&req.customer_phone))
        .bind(format!("{subtotal:.2}")).bind(format!("{tax:.2}")).bind(format!("{:.2}",subtotal+tax))
        .bind(optional(&notes)).execute(&mut *tx).await?;
    let id = i64::try_from(result.last_insert_id())
        .map_err(|_| sqlx::Error::Protocol("order id overflow".into()))?;
    for line in &sale.lines {
        sqlx::query("INSERT INTO pos_order_items (order_id,menu_item_id,name,quantity,unit_price,total,notes,status,created_at)
            VALUES (?,?,?,?,?,?,?,'pending',NOW())")
            .bind(id).bind(line.menu_item_id).bind(&line.name).bind(format!("{:.3}",line.quantity))
            .bind(format!("{:.2}",line.price)).bind(format!("{:.2}",line.price*line.quantity)).bind(optional(&line.notes))
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok((id, number))
}
