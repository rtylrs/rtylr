use crate::domain::resume::{Failure, RegisterSale};
use crate::domain::{settlement::stored_method, PublicSale};
use sqlx::{MySql, MySqlConnection, MySqlPool, QueryBuilder};

pub(super) async fn register(
    pool: &MySqlPool,
    business: i64,
    staff: i64,
    sale: &RegisterSale,
    compat: bool,
) -> Result<(i64, String), Failure> {
    let mut edit = sale.edit.clone();
    let mut tx = pool.begin().await?;
    if compat {
        let open=sqlx::query_scalar::<_,i64>("SELECT id FROM pos_sessions WHERE business_id=? AND staff_id=? AND status='open' LIMIT 1 FOR UPDATE")
            .bind(business).bind(staff).fetch_optional(&mut *tx).await.map_err(|_|Failure::SessionCheck)?;
        if open != Some(sale.session_id) {
            return Err(Failure::ClosedSession);
        }
    } else if sale.session_id > 0
        && sqlx::query("SELECT id FROM pos_sessions WHERE business_id=? AND id=?")
            .bind(business)
            .bind(sale.session_id)
            .fetch_optional(&mut *tx)
            .await?
            .is_none()
    {
        return Err(Failure::Missing("Session not found"));
    }
    super::resume::verify_references(&mut tx, business, &edit).await?;
    if edit.r#type.is_empty() {
        let profile = sqlx::query_scalar::<_, String>(
            "SELECT business_profile FROM pos_business_settings WHERE business_id=? LIMIT 1",
        )
        .bind(business)
        .fetch_optional(&mut *tx)
        .await
        .unwrap_or_default()
        .unwrap_or_default();
        edit.r#type = if profile.trim() == "restaurant" {
            "dine_in"
        } else {
            "takeaway"
        }
        .into();
    }
    let number = allocate(&mut tx, business).await?;
    // Order creates never read the PIN token: a queued sale reaches the server
    // under whoever is signed in when it is sent, not who made it.
    let who = super::resume::Discounter::Account(staff);
    super::resume::reprice(&mut tx, business, who, &mut edit).await?;
    let (subtotal, tax, total) = edit.totals(0.0);
    let result=sqlx::query("INSERT INTO pos_orders (owner_id,business_id,session_id,table_id,location_id,order_number,type,status,
        customer_id,customer_name,staff_id,subtotal,tax_amount,total,payment_method,notes,kitchen_notes)
        VALUES (?,?,NULLIF(?,0),NULLIF(?,0),NULLIF(?,0),?,?,'pending',NULLIF(?,0),NULLIF(?,''),?,?,?,?,?,NULLIF(?,''),NULLIF(?,''))")
        .bind(business).bind(business).bind(sale.session_id).bind(edit.table_id).bind(edit.location_id).bind(&number).bind(&edit.r#type)
        .bind(edit.customer_id).bind(&edit.customer_name).bind(staff).bind(format!("{subtotal:.2}")).bind(format!("{tax:.2}")).bind(format!("{total:.2}"))
        .bind(stored_method(optional(&sale.payment_method).unwrap_or("cash"))?).bind(&edit.notes).bind(&edit.kitchen_notes).execute(&mut *tx).await?;
    let id = i64::try_from(result.last_insert_id()).map_err(|_| Failure::Internal)?;
    super::resume::insert_lines(&mut tx, id, &edit).await?;
    if edit.table_id>0&&sqlx::query("UPDATE pos_tables SET status='occupied',current_session_order_id=? WHERE business_id=? AND id=?")
        .bind(id).bind(business).bind(edit.table_id).execute(&mut *tx).await?.rows_affected()==0{return Err(Failure::Missing("Table not found"))}
    let mut payload = serde_json::json!({"order_id":id,"order_number":&number,"order_type":edit.r#type,"item_count":edit.items.len()});
    if edit.customer_id > 0 {
        payload["customer_id"] = edit.customer_id.into()
    }
    sqlx::query("INSERT INTO pos_outbox (business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
        VALUES (?,'order_created','order',?,?,?,?) ON DUPLICATE KEY UPDATE id=id")
        .bind(business).bind(id).bind(payload.to_string()).bind(format!("order_created:order:{id}")).bind(chrono::Utc::now().naive_utc())
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok((id, number))
}

pub(super) async fn allocate(conn: &mut MySqlConnection, business: i64) -> sqlx::Result<String> {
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
    for lines in sale.lines.chunks(super::resume::BATCH) {
        let mut insert = QueryBuilder::<MySql>::new("INSERT INTO pos_order_items (order_id,menu_item_id,name,quantity,unit_price,total,notes,status,created_at) ");
        insert.push_values(lines, |mut row, line| {
            row.push_bind(id)
                .push_bind(line.menu_item_id)
                .push_bind(&line.name)
                .push_bind(format!("{:.3}", line.quantity))
                .push_bind(format!("{:.2}", line.price))
                .push_bind(format!("{:.2}", line.price * line.quantity))
                .push_bind(optional(&line.notes))
                .push("'pending'")
                .push("NOW()");
        });
        insert.build().execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok((id, number))
}
