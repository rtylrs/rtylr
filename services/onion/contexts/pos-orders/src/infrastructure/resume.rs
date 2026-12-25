use super::{driver, history, reads, SqlOrders};
use crate::{
    application::resume::{Actor, Change},
    domain::{
        resume::{valid_type, Edit, Failure, MissingPrices, Refusal},
        OrderError,
    },
};
use sqlx::{MySql, MySqlConnection, QueryBuilder, Row};
use std::collections::{HashMap, HashSet};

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

/// Rows per statement, well inside MySQL's 65,535 placeholder limit.
pub(super) const BATCH: usize = 500;

fn unique(ids: impl Iterator<Item = i64>) -> Vec<i64> {
    let mut seen = HashSet::new();
    ids.filter(|id| seen.insert(*id)).collect()
}

async fn modifier_prices(
    conn: &mut MySqlConnection,
    business: i64,
    ids: &[i64],
) -> sqlx::Result<HashMap<i64, String>> {
    let mut prices = HashMap::with_capacity(ids.len());
    for ids in ids.chunks(BATCH) {
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT id,CAST(price_delta AS CHAR) FROM pos_modifiers WHERE business_id=",
        );
        query.push_bind(business).push(" AND id IN (");
        let mut values = query.separated(",");
        for id in ids {
            values.push_bind(*id);
        }
        query.push(")");
        prices.extend(
            query
                .build_query_as::<(i64, String)>()
                .fetch_all(&mut *conn)
                .await?,
        );
    }
    Ok(prices)
}

fn modifiers(
    prices: &HashMap<i64, String>,
    ids: &[i64],
    bad: &mut Vec<i64>,
) -> Result<f64, Failure> {
    let mut pending = HashSet::new();
    for &id in ids {
        if !pending.insert(id) {
            missing(bad, id)
        }
    }
    let mut cents = 0i64;
    for &id in ids {
        if !pending.remove(&id) {
            continue;
        }
        let Some(amount) = prices.get(&id) else {
            missing(bad, id);
            continue;
        };
        cents = cents
            .checked_add(onion_platform::money::from_string(amount).ok_or(Failure::Internal)?)
            .ok_or(Failure::Internal)?;
    }
    Ok(cents as f64 / 100.0)
}

struct Priced {
    name: String,
    sku: String,
    price: String,
    tax: String,
}

async fn priced(
    conn: &mut MySqlConnection,
    business: i64,
    ids: &[i64],
    select: &str,
) -> sqlx::Result<HashMap<i64, Priced>> {
    let mut found = HashMap::with_capacity(ids.len());
    for ids in ids.chunks(BATCH) {
        let mut query = QueryBuilder::<MySql>::new(select);
        query.push(" AND business_id=").push_bind(business);
        query.push(" AND id IN (");
        let mut values = query.separated(",");
        for id in ids {
            values.push_bind(*id);
        }
        query.push(")");
        for (id, name, sku, price, tax) in query
            .build_query_as::<(i64, String, String, String, String)>()
            .fetch_all(&mut *conn)
            .await?
        {
            found.insert(
                id,
                Priced {
                    name,
                    sku,
                    price,
                    tax,
                },
            );
        }
    }
    Ok(found)
}

/// Whose POS settings decide a discount.
#[derive(Clone, Copy)]
pub(super) enum Discounter {
    /// The signed-in account, at the order's location (no PIN sign-in).
    Account(i64),
    /// The PIN user, at the location of the order they act on.
    Pin(Pin),
    /// A PIN token that could not be tied to a place on the roster: refused
    /// if the change needs a discount right.
    Unplaced,
}

impl Discounter {
    pub(super) fn of<T>(change: &Change<'_, T>, actor: &Actor, location: i64) -> Self {
        match Pin::of(change, actor, location) {
            Ok(Some(pin)) => Self::Pin(pin),
            Ok(None) => Self::Account(change.user.user_id),
            Err(_) => Self::Unplaced,
        }
    }
}

/// A PIN user's place on the roster: who they are and where they act.
#[derive(Clone, Copy)]
pub(super) struct Pin {
    pub roster: i64,
    pub employee: i64,
    pub location: i64,
}

impl Pin {
    /// The PIN user of a change, or None when no PIN token was sent. A token
    /// that could not be tied to a place on the roster is refused.
    pub(super) fn of<T>(
        change: &Change<'_, T>,
        actor: &Actor,
        location: i64,
    ) -> Result<Option<Self>, Failure> {
        if change.token.is_empty() {
            return Ok(None);
        }
        let roster = actor
            .roster
            .filter(|_| location > 0)
            .ok_or(Failure::Actor(Refusal::Roster))?;
        Ok(Some(Self {
            roster,
            employee: actor.employee,
            location,
        }))
    }
}

/// The PIN user's own POS settings where they act.
pub(super) struct Settings {
    pub void: bool,
    pub refund: bool,
    pub discount: bool,
    pub limit: f64,
}

pub(super) async fn settings(
    conn: &mut MySqlConnection,
    business: i64,
    pin: Pin,
) -> Result<Settings, Failure> {
    let (void, refund, discount, limit) = sqlx::query_as::<_, (i64, i64, i64, String)>(
        "SELECT CAST(COALESCE(can_void,FALSE) AS SIGNED),CAST(COALESCE(can_refund,FALSE) AS SIGNED),
            CAST(COALESCE(can_apply_discount,FALSE) AS SIGNED),CAST(COALESCE(max_discount_pct,0) AS CHAR)
         FROM pos_users WHERE business_id=? AND id=? AND user_id=? AND location_id=? AND is_active=TRUE",
    )
    .bind(business)
    .bind(pin.roster)
    .bind(pin.employee)
    .bind(pin.location)
    .fetch_optional(conn)
    .await?
    .ok_or(Failure::Actor(Refusal::Roster))?;
    Ok(Settings {
        void: void != 0,
        refund: refund != 0,
        discount: discount != 0,
        limit: limit.parse::<f64>().unwrap_or_default().min(100.0),
    })
}

/// A limit of 0 allows no discount at all.
pub(super) const ZERO_LIMIT: &str = "Your discount limit is 0";

/// The percent of a sale `who` may take off, once their POS settings allow
/// discounts at all: never 0, at most 100.
pub(super) async fn capability(
    conn: &mut MySqlConnection,
    business: i64,
    who: Discounter,
    location: i64,
) -> Result<f64, Failure> {
    let (allowed, limit) = discounts(conn, business, who, location).await?;
    if !allowed {
        return Err(Failure::Discount);
    }
    if limit <= 0.0 {
        return Err(Failure::Setting(ZERO_LIMIT));
    }
    Ok(limit)
}

async fn discounts(
    conn: &mut MySqlConnection,
    business: i64,
    who: Discounter,
    location: i64,
) -> Result<(bool, f64), Failure> {
    let staff = match who {
        Discounter::Account(staff) => staff,
        Discounter::Pin(pin) => {
            let own = settings(conn, business, pin).await?;
            return Ok((own.discount, own.limit));
        }
        Discounter::Unplaced => return Err(Failure::Actor(Refusal::Roster)),
    };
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
    who: Discounter,
    edit: &mut Edit,
) -> Result<(), Failure> {
    let location = edit.location_id;
    let mut max = 0.0;
    if edit
        .items
        .iter()
        .any(|l| l.discount_pct > 0.0 || l.discount_amount > 0.0)
    {
        max = capability(conn, business, who, location).await?;
    }
    let combo_prices = priced(
        conn,
        business,
        &unique(edit.items.iter().map(|l| l.combo_id).filter(|id| *id > 0)),
        "SELECT id,name,'' AS sku,CAST(price AS CHAR),'0' AS tax FROM pos_combos WHERE is_active=TRUE",
    )
    .await?;
    let product_prices = priced(
        conn,
        business,
        &unique(edit.items.iter().filter(|l| l.combo_id <= 0).map(|l| l.menu_item_id)),
        "SELECT id,name,COALESCE(sku,''),CAST(sale_price AS CHAR),CAST(COALESCE(tax_rate,0) AS CHAR) FROM erp_products WHERE is_active=TRUE AND is_supply=FALSE",
    )
    .await?;
    let extras = modifier_prices(
        conn,
        business,
        &unique(
            edit.items
                .iter()
                .flat_map(|l| l.modifier_ids.iter().flatten().copied()),
        ),
    )
    .await?;
    let mut bad = MissingPrices::default();
    for item in &mut edit.items {
        if !(0.0..=100.0).contains(&item.discount_pct) {
            return Err(Failure::Limit);
        }
        if item.discount_pct > max {
            return Err(Failure::Limit);
        }
        let extra = modifiers(
            &extras,
            item.modifier_ids.as_deref().unwrap_or_default(),
            &mut bad.failing_modifier_ids,
        )?;
        let (prices, id, failures) = if item.combo_id > 0 {
            (&combo_prices, item.combo_id, &mut bad.failing_combo_ids)
        } else {
            (
                &product_prices,
                item.menu_item_id,
                &mut bad.failing_menu_item_ids,
            )
        };
        let Some(found) = prices.get(&id) else {
            missing(failures, id);
            continue;
        };
        item.name = found.name.clone();
        item.sku = found.sku.clone();
        let price = found.price.parse::<f64>().map_err(|_| Failure::Internal)?;
        item.tax_rate = found.tax.parse().map_err(|_| Failure::Internal)?;
        if item.tax_rate < 0.0 || (item.combo_id <= 0 && price < 0.0) {
            return Err(Failure::Internal);
        }
        item.unit_price = price + extra;
        if item.unit_price < 0.0 {
            missing(failures, id)
        }
        // The line's whole discount, percent and amount together, at its real
        // price, stays within the limit.
        if item.discount_amount > 0.0 && item.unit_price >= 0.0 {
            let gross = item.unit_price * item.quantity;
            let off = gross * item.discount_pct / 100.0 + item.discount_amount;
            if gross <= 0.0 || off > gross * max / 100.0 + 0.005 {
                return Err(Failure::Limit);
            }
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
    for lines in edit.items.chunks(BATCH) {
        let modifiers = lines
            .iter()
            .map(|line| {
                serde_json::to_string(&line.modifier_ids.as_ref().filter(|ids| !ids.is_empty()))
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| Failure::Internal)?;
        let mut insert = QueryBuilder::<MySql>::new("INSERT INTO pos_order_items (order_id,menu_item_id,name,sku,quantity,unit_price,discount_pct,discount_amount,tax_rate,total,notes,modifiers,combo_id) ");
        insert.push_values(lines.iter().zip(modifiers), |mut row, (line, modifiers)| {
            let (discount, total) = line.amounts();
            row.push_bind(id)
                .push("NULLIF(")
                .push_bind_unseparated(line.menu_item_id)
                .push_unseparated(",0)")
                .push_bind(&line.name)
                .push("NULLIF(")
                .push_bind_unseparated(&line.sku)
                .push_unseparated(",'')")
                .push_bind(format!("{:.3}", line.quantity))
                .push_bind(format!("{:.2}", line.unit_price))
                .push_bind(format!("{:.2}", line.discount_pct))
                .push_bind(format!("{discount:.2}"))
                .push_bind(format!("{:.2}", line.tax_rate))
                .push_bind(format!("{total:.2}"))
                .push("NULLIF(")
                .push_bind_unseparated(&line.notes)
                .push_unseparated(",'')")
                .push_bind(modifiers)
                .push("NULLIF(")
                .push_bind_unseparated(line.combo_id)
                .push_unseparated(",0)");
        });
        insert.build().execute(&mut *conn).await?;
    }
    Ok(())
}

pub(super) async fn original(
    repo: &SqlOrders,
    business: i64,
    id: i64,
) -> Result<(crate::domain::Order, i64), Failure> {
    let pool = &repo.0;
    let location = sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(NULLIF(location_id,0),branch_id,0) FROM pos_orders WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(id)
    .fetch_optional(pool);
    let (before, location) = tokio::join!(reads::detail(pool, business, id), location);
    let before = before.map_err(|e| match e {
        OrderError::Missing => Failure::Missing("Order not found"),
        _ => Failure::Internal,
    })?;
    let location = location?.ok_or(Failure::Missing("Order not found"))?;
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
    let who = Discounter::of(&change, &actor, branch);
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
    reprice(&mut tx, business, who, edit).await?;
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
    // Only a delivery order has a driver.
    let dropped = if edit.r#type == "delivery" {
        None
    } else {
        driver::clear(&mut tx, business, id, branch).await?
    };
    tx.commit().await?;
    if dropped.is_some()
        && history::record(
            pool,
            &before,
            business,
            branch,
            terminal,
            actor,
            change.user.user_id,
            history::Event::Driver(dropped.as_ref(), None),
        )
        .await
        .is_err()
    {
        eprintln!("failed to record the driver taken off a resumed POS order")
    }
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
