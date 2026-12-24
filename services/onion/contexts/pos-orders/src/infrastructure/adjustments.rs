use super::{create, history, resume, SqlOrders};
use crate::{
    application::resume::Change,
    domain::{
        adjustments::{partition, Adjustment},
        resume::Failure,
    },
};
use sqlx::{MySql, MySqlConnection, QueryBuilder, Row};

async fn totals(conn: &mut MySqlConnection, id: i64) -> sqlx::Result<(String, String)> {
    sqlx::query_as("SELECT CAST(COALESCE(SUM(unit_price*quantity-COALESCE(discount_amount,0)),0) AS CHAR),
        CAST(COALESCE(SUM((unit_price*quantity-COALESCE(discount_amount,0))*COALESCE(tax_rate,0)/100),0) AS CHAR)
        FROM pos_order_items WHERE order_id=? AND status!='cancelled'")
        .bind(id).fetch_one(conn).await
}

pub(super) async fn split(
    conn: &mut MySqlConnection,
    business: i64,
    id: i64,
    groups: &[Vec<i64>],
) -> Result<Vec<i64>, Failure> {
    let mut children = Vec::with_capacity(groups.len());
    for group in groups {
        let number = create::allocate(conn, business).await?;
        let result=sqlx::query("INSERT INTO pos_orders
            (owner_id,business_id,session_id,table_id,location_id,order_number,type,status,customer_id,customer_name,customer_phone,staff_id,
             subtotal,tax_amount,total,payment_method,notes,kitchen_notes)
            SELECT business_id,business_id,NULLIF(session_id,0),NULLIF(table_id,0),NULLIF(location_id,0),?,type,'pending',
            NULLIF(customer_id,0),NULLIF(customer_name,''),NULLIF(customer_phone,''),NULLIF(staff_id,0),0,0,0,NULLIF(payment_method,''),NULLIF(notes,''),NULLIF(kitchen_notes,'')
            FROM pos_orders WHERE business_id=? AND id=?")
            .bind(number).bind(business).bind(id).execute(&mut *conn).await?;
        let child = i64::try_from(result.last_insert_id()).map_err(|_| Failure::Internal)?;
        if child <= 0 {
            return Err(Failure::Internal);
        }
        sqlx::query(
            "INSERT INTO pos_order_drivers(business_id,order_id,driver_user_id)
            SELECT business_id,?,driver_user_id FROM pos_order_drivers WHERE business_id=? AND order_id=?",
        )
        .bind(child)
        .bind(business)
        .bind(id)
        .execute(&mut *conn)
        .await?;
        let mut moved = 0;
        for items in group.chunks(resume::BATCH) {
            let mut update = QueryBuilder::<MySql>::new("UPDATE pos_order_items SET order_id=");
            update.push_bind(child);
            update.push(" WHERE order_id=").push_bind(id);
            update.push(" AND id IN (");
            let mut ids = update.separated(",");
            for item in items {
                ids.push_bind(*item);
            }
            update.push(")");
            moved += update.build().execute(&mut *conn).await?.rows_affected();
        }
        if moved != group.len() as u64 {
            return Err(Failure::Internal);
        }
        let (subtotal, tax) = totals(conn, child).await?;
        sqlx::query("UPDATE pos_orders SET subtotal=?,tax_amount=?,total=GREATEST(?+?-discount_amount,0) WHERE id=? AND business_id=?")
            .bind(&subtotal).bind(&tax).bind(&subtotal).bind(&tax).bind(child).bind(business).execute(&mut *conn).await?;
        children.push(child);
    }
    sqlx::query("UPDATE pos_orders SET status='cancelled' WHERE id=? AND business_id=?")
        .bind(id)
        .bind(business)
        .execute(conn)
        .await?;
    Ok(children)
}

pub(super) async fn apply(
    repo: &SqlOrders,
    change: Change<'_, Adjustment>,
) -> Result<Vec<i64>, Failure> {
    let (business, id, staff) = (change.business, change.id, change.user.user_id);
    let (mut before, branch) = resume::original(repo, business, id).await?;
    if let Adjustment::Split(groups) = &change.edit {
        partition(
            before
                .items
                .iter()
                .filter(|line| line.status != "cancelled")
                .map(|line| line.id),
            groups,
        )?;
    }
    let actor = change
        .identify(repo, branch)
        .await
        .map_err(Failure::Actor)?;
    let mut tx = onion_platform::database::begin_read_committed(&repo.0).await?;
    let row=sqlx::query("SELECT status,payment_status,COALESCE(location_id,0) location_id,COALESCE(NULLIF(location_id,0),branch_id,0) branch,
        terminal_id,CAST(COALESCE(discount_amount,0) AS CHAR) discount,CAST(COALESCE(total,0) AS CHAR) total
        FROM pos_orders WHERE business_id=? AND id=? FOR UPDATE")
        .bind(business).bind(id).fetch_optional(&mut *tx).await?.ok_or(Failure::Missing("Order not found"))?;
    if row.try_get::<i64, _>("branch")? != branch {
        return Err(Failure::Actor(crate::domain::resume::Refusal::Location));
    }
    let terminal = row
        .try_get::<Option<i64>, _>("terminal_id")?
        .filter(|v| *v > 0);
    before.status = row
        .try_get::<Option<String>, _>("status")?
        .unwrap_or_default();
    before.total = row
        .try_get::<String, _>("total")?
        .parse()
        .map_err(|_| Failure::Internal)?;
    before.discount_amount = row
        .try_get::<String, _>("discount")?
        .parse()
        .map_err(|_| Failure::Internal)?;
    let paid = matches!(
        row.try_get::<Option<String>, _>("payment_status")?
            .as_deref(),
        Some("paid" | "refunded")
    );
    let children = match &change.edit {
        Adjustment::Discount(d) => {
            if paid {
                return Err(Failure::Conflict(
                    "Paid or refunded orders cannot be discounted",
                ));
            }
            let who = resume::Discounter::of(&change, &actor, branch);
            let (allowed, limit) =
                resume::capability(&mut tx, business, who, row.try_get("location_id")?).await?;
            if !allowed {
                return Err(Failure::Discount);
            }
            let (subtotal, tax) = totals(&mut tx, id).await?;
            let (discount, total) = d.apply(
                subtotal.parse().map_err(|_| Failure::Internal)?,
                tax.parse().map_err(|_| Failure::Internal)?,
                before.discount_amount,
                limit,
            )?;
            sqlx::query("UPDATE pos_orders SET discount_amount=?,total=?,notes=CONCAT(COALESCE(notes,''),?) WHERE id=? AND business_id=?")
                .bind(format!("{discount:.2}")).bind(format!("{total:.2}")).bind(format!(" [Discount: {}]",d.reason))
                .bind(id).bind(business).execute(&mut *tx).await?;
            Vec::new()
        }
        Adjustment::Split(groups) => {
            if paid || matches!(before.status.as_str(), "paid" | "voided" | "cancelled") {
                return Err(Failure::Conflict(
                    "Order cannot be split in its current status",
                ));
            }
            let active=sqlx::query_scalar::<_,i64>("SELECT id FROM pos_order_items WHERE order_id=? AND (status IS NULL OR status!='cancelled') FOR UPDATE")
                .bind(id).fetch_all(&mut *tx).await?;
            partition(active, groups)?;
            split(&mut tx, business, id, groups).await?
        }
    };
    tx.commit().await?;
    let event = match &change.edit {
        Adjustment::Discount(d) => history::Event::Discount(d),
        Adjustment::Split(_) => history::Event::Split(&children),
    };
    if branch > 0
        && history::record(
            &repo.0, &before, business, branch, terminal, actor, staff, event,
        )
        .await
        .is_err()
    {
        eprintln!("failed to record POS adjustment history")
    }
    Ok(children)
}
