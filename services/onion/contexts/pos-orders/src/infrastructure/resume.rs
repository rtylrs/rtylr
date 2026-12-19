use super::{history, reads, SqlOrders};
use crate::{
    application::resume::Change,
    domain::{
        resume::{valid_type, Edit, Failure, MissingPrices},
        OrderError,
    },
};
use sqlx::{MySql, MySqlConnection, QueryBuilder, Row};
use std::collections::HashSet;

impl From<sqlx::Error> for Failure {
    fn from(error: sqlx::Error) -> Self {
        if error
            .as_database_error()
            .is_some_and(|e| e.is_unique_violation())
        {
            Self::Duplicate
        } else {
            Self::Internal
        }
    }
}

fn missing(ids: &mut Vec<i64>, id: i64) {
    if !ids.contains(&id) {
        ids.push(id)
    }
}

async fn modifiers(
    conn: &mut MySqlConnection,
    business: i64,
    ids: &[i64],
    bad: &mut Vec<i64>,
) -> Result<f64, Failure> {
    if ids.is_empty() {
        return Ok(0.0);
    }
    let mut seen = HashSet::new();
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT id,CAST(price_delta AS CHAR) FROM pos_modifiers WHERE business_id=",
    );
    query.push_bind(business).push(" AND id IN (");
    let mut values = query.separated(",");
    for &id in ids {
        if !seen.insert(id) {
            missing(bad, id)
        } else {
            values.push_bind(id);
        }
    }
    query.push(") ORDER BY id");
    let mut cents = 0i64;
    for (id, amount) in query
        .build_query_as::<(i64, String)>()
        .fetch_all(conn)
        .await?
    {
        seen.remove(&id);
        cents = cents
            .checked_add(onion_platform::money::from_string(&amount).ok_or(Failure::Internal)?)
            .ok_or(Failure::Internal)?;
    }
    for &id in ids {
        if seen.contains(&id) {
            missing(bad, id)
        }
    }
    Ok(cents as f64 / 100.0)
}

pub(super) async fn capability(
    conn: &mut MySqlConnection,
    business: i64,
    staff: i64,
    location: i64,
) -> Result<(bool, f64), Failure> {
    let (can,limit)=sqlx::query_as::<_,(i64,String)>("SELECT CAST(COALESCE(can_apply_discount,FALSE) AS SIGNED),CAST(COALESCE(max_discount_pct,0) AS CHAR)
        FROM pos_users WHERE business_id=? AND user_id=? AND is_active=TRUE AND (location_id=? OR ?=0)
        ORDER BY CASE WHEN location_id=? THEN 0 ELSE 1 END,id LIMIT 1")
        .bind(business).bind(staff).bind(location).bind(location).bind(location).fetch_optional(conn).await?.ok_or(Failure::Discount)?;
    Ok((
        can != 0,
        limit.parse::<f64>().unwrap_or_default().min(100.0),
    ))
}
pub(super) async fn reprice(
    conn: &mut MySqlConnection,
    business: i64,
    staff: i64,
    edit: &mut Edit,
) -> Result<(), Failure> {
    let location = edit.location_id;
    let mut max = 0.0;
    let mut allowed = false;
    if edit
        .items
        .iter()
        .any(|l| l.discount_pct > 0.0 || l.discount_amount > 0.0)
    {
        (allowed, max) = capability(conn, business, staff, location).await?;
    }
    let mut bad = MissingPrices::default();
    for item in &mut edit.items {
        if !(0.0..=100.0).contains(&item.discount_pct) {
            return Err(Failure::Limit);
        }
        if item.discount_pct > 0.0 || item.discount_amount > 0.0 {
            if !allowed {
                return Err(Failure::Discount);
            }
            if item.discount_pct > max
                || (item.discount_amount > 0.0
                    && max > 0.0
                    && item.unit_price > 0.0
                    && item.discount_amount / (item.unit_price * item.quantity) * 100.0 > max)
            {
                return Err(Failure::Limit);
            }
        }
        let extra = modifiers(
            conn,
            business,
            item.modifier_ids.as_deref().unwrap_or_default(),
            &mut bad.failing_modifier_ids,
        )
        .await?;
        let (query, id, failures) = if item.combo_id > 0 {
            ("SELECT name,'' AS sku,CAST(price AS CHAR),'0' AS tax FROM pos_combos WHERE business_id=? AND id=? AND is_active=TRUE",item.combo_id,&mut bad.failing_combo_ids)
        } else {
            ("SELECT name,COALESCE(sku,''),CAST(sale_price AS CHAR),CAST(COALESCE(tax_rate,0) AS CHAR) FROM erp_products WHERE business_id=? AND id=? AND is_active=TRUE AND is_supply=FALSE",item.menu_item_id,&mut bad.failing_menu_item_ids)
        };
        let Some((name, sku, price, tax)) =
            sqlx::query_as::<_, (String, String, String, String)>(query)
                .bind(business)
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
        else {
            missing(failures, id);
            continue;
        };
        item.name = name;
        item.sku = sku;
        let price = price.parse::<f64>().map_err(|_| Failure::Internal)?;
        item.tax_rate = tax.parse().map_err(|_| Failure::Internal)?;
        if item.tax_rate < 0.0 || (item.combo_id <= 0 && price < 0.0) {
            return Err(Failure::Internal);
        }
        item.unit_price = price + extra;
        if item.unit_price < 0.0 {
            missing(failures, id)
        }
    }
    if !bad.failing_menu_item_ids.is_empty()
        || !bad.failing_combo_ids.is_empty()
        || !bad.failing_modifier_ids.is_empty()
    {
        return Err(Failure::Prices(bad));
    }
    Ok(())
}

pub(super) async fn insert_lines(
    conn: &mut MySqlConnection,
    id: i64,
    edit: &Edit,
) -> Result<(), Failure> {
    for line in &edit.items {
        let (discount, total) = line.amounts();
        let modifiers =
            serde_json::to_string(&line.modifier_ids.as_ref().filter(|ids| !ids.is_empty()))
                .map_err(|_| Failure::Internal)?;
        sqlx::query("INSERT INTO pos_order_items (order_id,menu_item_id,name,sku,quantity,unit_price,discount_pct,discount_amount,tax_rate,total,notes,modifiers,combo_id)
            VALUES (?,NULLIF(?,0),?,NULLIF(?,''),?,?,?,?,?,?,NULLIF(?,''),?,NULLIF(?,0))")
            .bind(id).bind(line.menu_item_id).bind(&line.name).bind(&line.sku).bind(format!("{:.3}",line.quantity))
            .bind(format!("{:.2}",line.unit_price)).bind(format!("{:.2}",line.discount_pct)).bind(format!("{discount:.2}"))
            .bind(format!("{:.2}",line.tax_rate)).bind(format!("{total:.2}")).bind(&line.notes).bind(modifiers).bind(line.combo_id)
            .execute(&mut *conn).await?;
    }
    Ok(())
}

pub(super) async fn original(
    repo: &SqlOrders,
    business: i64,
    id: i64,
) -> Result<(crate::domain::Order, i64), Failure> {
    let pool = &repo.0;
    let before = reads::detail(pool, business, id)
        .await
        .map_err(|e| match e {
            OrderError::Missing => Failure::Missing("Order not found"),
            _ => Failure::Internal,
        })?;
    let location=sqlx::query_scalar::<_,i64>("SELECT COALESCE(NULLIF(location_id,0),branch_id,0) FROM pos_orders WHERE business_id=? AND id=?")
        .bind(business).bind(id).fetch_optional(pool).await?.ok_or(Failure::Missing("Order not found"))?;
    Ok((before, location))
}
pub(super) async fn save(repo: &SqlOrders, mut change: Change<'_>) -> Result<(), Failure> {
    let business = change.business;
    let id = change.id;
    let pool = &repo.0;
    let (before, location) = original(repo, business, id).await?;
    let actor = change
        .identify(repo, location)
        .await
        .map_err(Failure::Actor)?;
    let mut tx = pool.begin().await?;
    let row=sqlx::query("SELECT status,type,payment_status,CAST(discount_amount AS CHAR) discount,location_id,branch_id,terminal_id
        FROM pos_orders WHERE business_id=? AND id=? FOR UPDATE").bind(business).bind(id).fetch_optional(&mut *tx).await?.ok_or(Failure::Missing("Order not found"))?;
    let original = row
        .try_get::<Option<i64>, _>("location_id")?
        .unwrap_or_default();
    let branch = if original > 0 {
        original
    } else {
        row.try_get::<Option<i64>, _>("branch_id")?
            .unwrap_or_default()
    };
    if location != branch
        || !matches!(
            row.try_get::<String, _>("status")?.as_str(),
            "held" | "pending" | "confirmed"
        )
        || row
            .try_get::<Option<String>, _>("payment_status")?
            .is_some_and(|s| s != "unpaid")
    {
        return Err(Failure::Locked);
    }
    let edit = &mut change.edit;
    verify_references(&mut tx, business, edit).await?;
    if edit.location_id <= 0 {
        edit.location_id = original
    }
    if edit.r#type.is_empty() {
        edit.r#type = row.try_get("type")?
    }
    if !valid_type(&edit.r#type) {
        return Err(Failure::Locked);
    }
    let terminal = row
        .try_get::<Option<i64>, _>("terminal_id")?
        .filter(|n| *n > 0);
    let discount = row
        .try_get::<Option<String>, _>("discount")?
        .and_then(|s| s.parse().ok())
        .unwrap_or_default();
    reprice(&mut tx, business, change.user.user_id, edit).await?;
    let (subtotal, tax, total) = edit.totals(discount);
    sqlx::query("DELETE FROM pos_order_items WHERE order_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_lines(&mut tx, id, edit).await?;
    sqlx::query("UPDATE pos_orders SET status='pending',type=?,customer_id=NULLIF(?,0),customer_name=NULLIF(?,''),subtotal=?,tax_amount=?,total=?,
        notes=NULLIF(?,''),kitchen_notes=NULLIF(?,''),updated_at=CURRENT_TIMESTAMP WHERE business_id=? AND id=?")
        .bind(&edit.r#type).bind(edit.customer_id).bind(&edit.customer_name).bind(format!("{subtotal:.2}")).bind(format!("{tax:.2}")).bind(format!("{total:.2}"))
        .bind(&edit.notes).bind(&edit.kitchen_notes).bind(business).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    if branch > 0
        && history::record(
            pool,
            &before,
            business,
            branch,
            terminal,
            actor,
            change.user.user_id,
            history::Event::Changed,
        )
        .await
        .is_err()
    {
        eprintln!("failed to record resumed POS order history")
    }
    Ok(())
}

pub(super) async fn verify_references(
    conn: &mut MySqlConnection,
    business: i64,
    edit: &Edit,
) -> Result<(), Failure> {
    for (id, sql, message) in [
        (
            edit.location_id,
            "SELECT id FROM pos_locations WHERE business_id=? AND id=?",
            "Location not found",
        ),
        (
            edit.customer_id,
            "SELECT id FROM crm_customers WHERE business_id=? AND id=?",
            "Customer not found",
        ),
    ] {
        if id > 0
            && sqlx::query(sql)
                .bind(business)
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
                .is_none()
        {
            return Err(Failure::Missing(message));
        }
    }
    Ok(())
}
