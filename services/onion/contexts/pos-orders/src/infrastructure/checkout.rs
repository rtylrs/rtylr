use crate::{application::checkout::Product, domain::PublicSale};
use serde_json::Value;
use sqlx::{mysql::MySqlRow, MySqlPool, Row};
use std::collections::HashMap;

async fn profile(pool: &MySqlPool, business: i64, location: i64) -> Option<Value> {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT CAST(published_config AS CHAR) FROM hub_menu_profiles
        WHERE business_id=? AND location_id=? AND is_published=TRUE",
    )
    .bind(business)
    .bind(location)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .map(|s| {
        s.and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    })
}

pub async fn menu_addons(pool: &MySqlPool, business: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT addon_id FROM business_addons WHERE business_id=? AND is_enabled=TRUE AND addon_id IN ('online_ordering','menu')")
        .bind(business).fetch_all(pool).await
}
pub(super) async fn allowed(
    pool: &MySqlPool,
    business: i64,
    location: i64,
    table: i64,
) -> sqlx::Result<bool> {
    if location > 0
        && sqlx::query(
            "SELECT 1 FROM hr_locations WHERE id=? AND business_id=? UNION ALL
        SELECT 1 FROM pos_locations WHERE id=? AND business_id=? LIMIT 1",
        )
        .bind(location)
        .bind(business)
        .bind(location)
        .bind(business)
        .fetch_optional(pool)
        .await?
        .is_none()
    {
        return Ok(false);
    }
    if table > 0
        && sqlx::query("SELECT 1 FROM pos_tables WHERE id=? AND business_id=?")
            .bind(table)
            .bind(business)
            .fetch_optional(pool)
            .await?
            .is_none()
    {
        return Ok(false);
    }
    if sqlx::query("SELECT 1 FROM feature_flags WHERE feature_key='app.menu.ordering' AND (enabled=FALSE OR rollout_percentage<=0)")
        .fetch_optional(pool).await?.is_some(){return Ok(false)}
    let addons = menu_addons(pool, business).await?;
    if addons.iter().any(|s| s == "online_ordering") {
        return Ok(true);
    }
    if !addons.iter().any(|s| s == "menu") {
        return Ok(false);
    }
    Ok(profile(pool, business, 0)
        .await
        .and_then(|config| config["features"]["enableOrdering"].as_bool())
        .unwrap_or(true))
}

pub(super) async fn redirect(pool: &MySqlPool, business: i64, location: i64) -> Option<String> {
    let config = match profile(pool, business, location).await {
        Some(config) => config,
        None if location > 0 => profile(pool, business, 0).await?,
        None => return None,
    };
    let payment = &config["payment"];
    if !payment["mode"]
        .as_str()?
        .trim()
        .eq_ignore_ascii_case("redirect")
    {
        return None;
    }
    let url = payment["redirectUrl"].as_str()?.trim();
    (url.starts_with("https://") || url.starts_with("http://")).then(|| url.to_owned())
}

pub(super) async fn products(
    pool: &MySqlPool,
    business: i64,
    location: i64,
    ids: &[i64],
) -> sqlx::Result<Option<HashMap<i64, Product>>> {
    let mut found = HashMap::with_capacity(ids.len());
    for ids in ids.chunks(super::resume::BATCH) {
        let list = vec!["?"; ids.len()].join(",");
        let sql = format!("SELECT p.id,p.name,CAST(p.sale_price AS CHAR) price,CAST(COALESCE(p.tax_rate,0) AS CHAR) tax,
            CAST(COALESCE(s.total_quantity,p.stock_quantity,0) AS CHAR) stock,
            CAST(COALESCE(p.track_inventory,FALSE) AND NOT p.allow_backorder AS SIGNED) limited,
            CAST(COALESCE(m.is_visible,TRUE) AS SIGNED) visible, CAST(m.price_override AS CHAR) override_price
            FROM erp_products p LEFT JOIN (SELECT owner_id,product_id,SUM(on_hand) total_quantity FROM stock_levels
                WHERE business_id=? AND product_id IN ({list}) GROUP BY owner_id,product_id) s ON s.product_id=p.id
            LEFT JOIN hub_menu_branch_items m ON m.business_id=p.business_id AND m.menu_item_id=p.id AND m.location_id IN (0,?)
            WHERE p.business_id=? AND p.id IN ({list}) AND p.is_active=TRUE AND p.is_supply=FALSE ORDER BY m.location_id DESC");
        let mut query = sqlx::query(&sql).bind(business);
        for id in ids {
            query = query.bind(*id);
        }
        query = query.bind(location.max(0)).bind(business);
        for id in ids {
            query = query.bind(*id);
        }
        // The location's own menu settings sort ahead of the shared ones.
        let mut rows = HashMap::with_capacity(ids.len());
        for row in query.fetch_all(pool).await? {
            rows.entry(row.try_get::<i64, _>("id")?).or_insert(row);
        }
        for id in ids {
            let Some(product) = rows.get(id).map(product).transpose()?.flatten() else {
                return Ok(None);
            };
            found.insert(*id, product);
        }
    }
    Ok(Some(found))
}

fn product(row: &MySqlRow) -> sqlx::Result<Option<Product>> {
    if row.try_get::<i64, _>("visible")? == 0 {
        return Ok(None);
    }
    let decimal = |field: &str| -> sqlx::Result<f64> {
        row.try_get::<String, _>(field)?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| sqlx::Error::Protocol("invalid ERP decimal".into()))
    };
    let mut price = decimal("price")?;
    let tax = decimal("tax")?;
    if price < 0.0 || tax < 0.0 {
        return Err(sqlx::Error::Protocol("negative ERP price or tax".into()));
    }
    if let Some(value) = row
        .try_get::<Option<String>, _>("override_price")?
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
    {
        price = value
    }
    let available = if row.try_get::<i64, _>("limited")? != 0 {
        Some(decimal("stock")?)
    } else {
        None
    };
    Ok(Some(Product {
        name: row.try_get("name")?,
        price,
        tax,
        available,
    }))
}

// These direct menu events are dispatched without a persisted eventbus ID.
async fn dispatch(pool: &MySqlPool, business: i64, event: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO webhook_deliveries (business_id,webhook_id,event_id)
        SELECT business_id,id,0 FROM hub_webhooks WHERE business_id=? AND is_active=TRUE AND JSON_CONTAINS(events,JSON_QUOTE(?))
        ON DUPLICATE KEY UPDATE id=webhook_deliveries.id")
        .bind(business).bind(event).execute(pool).await?;
    Ok(())
}

async fn stamps(
    pool: &MySqlPool,
    business: i64,
    location: i64,
    id: i64,
    phone: &str,
    name: &str,
    total: f64,
) -> sqlx::Result<()> {
    let cards=sqlx::query_as::<_,(i64,i64,String,i64)>("SELECT id,CAST(stamps_required AS SIGNED),CAST(qualifying_min_amount AS CHAR),CAST(is_active AS SIGNED)
        FROM hub_menu_stamp_cards WHERE business_id=? AND location_id IN (?,0) ORDER BY id LIMIT 50")
        .bind(business).bind(location).fetch_all(pool).await?;
    for (card, required, min, active) in cards {
        if active == 0 || total < min.parse().unwrap_or_default() {
            continue;
        }
        sqlx::query("INSERT INTO hub_menu_customer_stamps (business_id,stamp_card_id,customer_phone,customer_name,stamps_count,rewards_unlocked,last_order_id)
            VALUES (?,?,?,NULLIF(?,''),1,IF(1>=?,1,0),?) ON DUPLICATE KEY UPDATE
            customer_name=COALESCE(NULLIF(VALUES(customer_name),''),customer_name),stamps_count=stamps_count+1,
            rewards_unlocked=FLOOR(stamps_count/?),last_order_id=VALUES(last_order_id),updated_at=CURRENT_TIMESTAMP")
            .bind(business).bind(card).bind(phone).bind(name).bind(required).bind(id).bind(required).execute(pool).await?;
        if dispatch(pool, business, "menu.loyalty.stamp_earned")
            .await
            .is_err()
        {
            eprintln!("stamp webhook enqueue failed")
        }
    }
    Ok(())
}

async fn contact(
    pool: &MySqlPool,
    business: i64,
    name: &str,
    email: &str,
    phone: &str,
    // What the guest agreed to: their order kept on their profile, and marketing.
    order: Option<(i64, f64)>,
    marketing_opt_in: bool,
) -> sqlx::Result<()> {
    let email = email.trim().to_lowercase();
    let name = name.trim();
    let fallback = if email.is_empty() {
        phone
    } else {
        email.split('@').next().unwrap_or_default()
    };
    let mut parts = if name.is_empty() { fallback } else { name }.split_whitespace();
    let first = parts.next().unwrap_or("Customer");
    let last = parts.collect::<Vec<_>>().join(" ");
    let spent = format!("{:.2}", order.map(|(_, total)| total).unwrap_or_default());
    let visits = i64::from(order.is_some());
    let owner: i64 =
        sqlx::query_scalar("SELECT owner_id FROM businesses WHERE id=? AND owner_id>0")
            .bind(business)
            .fetch_one(pool)
            .await?;
    let number: Option<String> =
        sqlx::query_scalar("SELECT order_number FROM pos_orders WHERE business_id=? AND id=?")
            .bind(business)
            .bind(order.map(|(id, _)| id))
            .fetch_optional(pool)
            .await?;
    let mut tx = pool.begin().await?;
    let existing =
        onion_platform::customers::find_by_contact(&mut tx, business, &email, phone).await?;
    let customer = if let Some(id) = existing {
        sqlx::query("UPDATE crm_customers SET first_name=COALESCE(NULLIF(?,''),first_name),last_name=COALESCE(NULLIF(?,''),last_name),
            email=COALESCE(NULLIF(?,''),email),phone=COALESCE(NULLIF(?,''),phone),total_spent=COALESCE(total_spent,0)+CAST(? AS DECIMAL(18,2)),visit_count=COALESCE(visit_count,0)+?,
            last_visit_at=IF(?>0,UTC_TIMESTAMP(),last_visit_at),is_active=TRUE WHERE business_id=? AND id=?")
            .bind(if name.is_empty(){""}else{first}).bind(if name.is_empty(){""}else{&last}).bind(&email).bind(phone).bind(&spent).bind(visits).bind(visits).bind(business).bind(id).execute(&mut *tx).await?;
        id
    } else {
        sqlx::query("INSERT INTO crm_customers (owner_id,business_id,first_name,last_name,email,phone,total_spent,visit_count,last_visit_at,loyalty_tier,tags,is_active)
            VALUES (?,?,?,NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),?,?,IF(?>0,UTC_TIMESTAMP(),NULL),'bronze',JSON_ARRAY(),TRUE)")
            .bind(owner).bind(business).bind(first).bind(last).bind(&email).bind(phone).bind(&spent).bind(visits).bind(visits).execute(&mut *tx).await?.last_insert_id() as i64
    };
    if let Some((order, _)) = order {
        // The worker sees by this row that the order is counted, and refunds come off it.
        sqlx::query("INSERT INTO crm_customer_timeline(owner_id,business_id,customer_id,type,description,metadata)
            VALUES(?,?,?,'purchase',?,JSON_OBJECT('order_id',?,'amount',CAST(? AS DECIMAL(18,2))))")
            .bind(owner).bind(business).bind(customer).bind(number).bind(order).bind(&spent).execute(&mut *tx).await?;
    }
    if marketing_opt_in {
        onion_platform::customers::opt_in(&mut tx, business, customer).await?;
    }
    tx.commit().await
}

pub(super) async fn callbacks(pool: &MySqlPool, sale: &PublicSale<'_>, id: i64) {
    let req = sale.request;
    let business = req.owner_id;
    let marketing = req.marketing_opt_in == Some(true);
    if req.crm_opt_in == Some(true) || marketing {
        let phone = req
            .loyalty_phone
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&req.customer_phone)
            .trim();
        let (subtotal, tax) = sale.totals();
        if req.crm_opt_in == Some(true)
            && !phone.is_empty()
            && stamps(
                pool,
                business,
                req.location_id.unwrap_or_default(),
                id,
                phone,
                &req.customer_name,
                subtotal + tax,
            )
            .await
            .is_err()
        {
            eprintln!("menu stamp award failed");
        }
        if (!phone.is_empty() || !req.customer_email.trim().is_empty())
            && contact(
                pool,
                business,
                &req.customer_name,
                &req.customer_email,
                phone,
                (req.crm_opt_in == Some(true)).then_some((id, subtotal + tax)),
                marketing,
            )
            .await
            .is_err()
        {
            eprintln!("menu CRM capture failed");
        }
    }
    if dispatch(pool, business, "menu.order.created")
        .await
        .is_err()
    {
        eprintln!("menu order webhook enqueue failed")
    }
}
