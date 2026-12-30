use super::settlement::{fact, inventory, lock_cash_session, Drawer};
use crate::domain::{
    cash::{Cash, Quotes},
    resume::Failure,
    settlement::{tender, PaymentRequest, Settlement},
};
use onion_pos_gift_cards::{
    domain::GiftCardError,
    infrastructure::{has_redemption, redeem_tenders},
};
use serde_json::json;
use sqlx::{MySqlConnection, MySqlPool, Row};

async fn quotes(conn: &mut MySqlConnection, business: i64, id: i64) -> Result<Quotes, Failure> {
    let (base,location,threshold)=sqlx::query_as::<_,(String,String,String)>("SELECT UPPER(TRIM(b.currency)),UPPER(TRIM(COALESCE(l.currency,''))),CAST(COALESCE(s.register_rate_gap_percent,5) AS CHAR)
        FROM pos_orders o JOIN businesses b ON b.id=o.business_id
        LEFT JOIN pos_locations l ON l.business_id=b.id AND l.id=o.location_id
        LEFT JOIN business_currency_settings s ON s.business_id=b.id WHERE b.id=? AND o.id=?")
        .bind(business).bind(id).fetch_one(&mut *conn).await?;
    Ok(load_quotes(conn, business, base, location, threshold).await?)
}
pub async fn load_quotes(
    conn: &mut MySqlConnection,
    business: i64,
    base: String,
    location: String,
    threshold: String,
) -> sqlx::Result<Quotes> {
    let accepted = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT CAST(c.code AS CHAR), CAST(COALESCE(r.manual_rate,r.auto_rate) AS CHAR)
         FROM business_currencies c
         LEFT JOIN business_exchange_rates r ON r.business_id=c.business_id AND r.code=c.code
         WHERE c.business_id=? AND c.removed_at IS NULL ORDER BY c.position,c.id LIMIT 200",
    )
    .bind(business)
    .fetch_all(conn)
    .await
    .inspect_err(|error| {
        eprintln!("Failed to load POS currency quotes for business {business}: {error}")
    })?
    .into_iter()
    .collect();
    Ok(Quotes {
        base,
        location,
        threshold,
        accepted,
    })
}

async fn save_cash(
    conn: &mut MySqlConnection,
    business: i64,
    id: i64,
    session: Option<i64>,
    cash: &Cash,
) -> Result<(), Failure> {
    for l in &cash.lines {
        sqlx::query("INSERT INTO pos_order_cash_lines
            (business_id,order_id,session_id,direction,currency,amount,exchange_rate,server_exchange_rate,rate_flag,base_amount,
             order_currency,order_exchange_rate,order_server_exchange_rate,order_rate_flag) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(business).bind(id).bind(session).bind(l.direction).bind(&l.code).bind(l.amount.format(3))
            .bind(&l.rate.value).bind(&l.rate.server).bind(l.rate.flag).bind(l.base.format(3))
            .bind(&cash.code).bind(&cash.rate.value).bind(&cash.rate.server).bind(cash.rate.flag).execute(&mut *conn).await?;
    }
    Ok(())
}

async fn charge(conn: &mut MySqlConnection, business: i64, id: i64) -> Result<(), Failure> {
    let row=sqlx::query("SELECT o.customer_id,o.location_id,o.order_number,COALESCE(NULLIF(UPPER(TRIM(l.currency)),''),b.currency) currency,
        DATE_FORMAT(o.paid_at,'%Y-%m-%d') charged_on,CAST(o.subtotal AS CHAR) subtotal,CAST(o.discount_amount AS CHAR) discount_amount,
        CAST(o.tax_amount AS CHAR) tax_amount,CAST(o.total AS CHAR) total
        FROM pos_orders o JOIN businesses b ON b.id=o.business_id LEFT JOIN pos_locations l ON l.business_id=b.id AND l.id=o.location_id
        WHERE o.business_id=? AND o.id=?").bind(business).bind(id).fetch_one(&mut *conn).await?;
    let customer = row
        .try_get::<Option<i64>, _>("customer_id")?
        .filter(|v| *v > 0)
        .ok_or(Failure::Invalid(
            "Add a customer to put this order on account",
        ))?;
    let rows=sqlx::query_as::<_,(String,String,String,String,String)>("SELECT name,TRIM(COALESCE(variant_name,'')),CAST(quantity AS CHAR),CAST(unit_price AS CHAR),CAST(total AS CHAR)
        FROM pos_order_items WHERE order_id=? AND (status IS NULL OR status!='cancelled') ORDER BY id")
        .bind(id).fetch_all(&mut *conn).await?;
    let mut lines = Vec::new();
    for (mut description, variant, quantity, unit_price, total) in rows {
        if !variant.is_empty() {
            description.push_str(&format!(" ({variant})"))
        }
        lines.push(json!({"description":description,"quantity":quantity,"unit_price":unit_price,"total":total}));
    }
    let location = row
        .try_get::<Option<i64>, _>("location_id")?
        .unwrap_or_default();
    // Read the latest committed terms even if an earlier sale query opened a snapshot.
    let term_days = sqlx::query_scalar::<_, Option<u16>>(
        "SELECT tab_term_days FROM pos_business_settings WHERE business_id=? LIMIT 1 FOR SHARE",
    )
    .bind(business)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| {
        eprintln!("Failed to read tab terms for business {business}, order {id}: {error}");
        Failure::Internal
    })?
    .flatten()
    .unwrap_or(30);
    if term_days > 365 {
        eprintln!("Invalid tab terms for business {business}, order {id}");
        return Err(Failure::Internal);
    }
    let mut payload =
        json!({"customer_id":customer,"location_id":location,"lines":lines,"term_days":term_days});
    for key in [
        "order_number",
        "currency",
        "charged_on",
        "subtotal",
        "discount_amount",
        "tax_amount",
        "total",
    ] {
        payload[key] = row
            .try_get::<Option<String>, _>(key)?
            .unwrap_or_default()
            .into();
    }
    fact(conn, business, id, "pos_order_charged_to_account", payload).await
}

fn gift_failure(error: GiftCardError) -> Failure {
    match error {
        GiftCardError::InsufficientBalance => Failure::Conflict("Insufficient gift card balance"),
        GiftCardError::Other(error) => {
            eprintln!("could not settle gift card: {error}");
            Failure::Internal
        }
        _ => Failure::Invalid("Invalid gift card tender"),
    }
}

fn settlement_failure(error: sqlx::Error) -> Failure {
    eprintln!("could not record gift card payment: {error}");
    Failure::Internal
}

/// The drawer a person has open at a location. Location 0 is a drawer without one.
async fn open_drawer(
    conn: &mut MySqlConnection,
    business: i64,
    staff: i64,
    location: i64,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM pos_sessions WHERE business_id=? AND staff_id=? AND status='open'
         AND closed_at IS NULL AND COALESCE(location_id,0)=? ORDER BY id DESC LIMIT 1",
    )
    .bind(business)
    .bind(staff)
    .bind(location)
    .fetch_optional(conn)
    .await
}

pub(super) async fn settle(
    pool: &MySqlPool,
    business: i64,
    recorder: i64,
    request: PaymentRequest<'_>,
) -> Result<Settlement, Failure> {
    let p = request.payment();
    let id = p.order_id;
    let mut tx = pool.begin().await?;
    let row=sqlx::query("SELECT status,payment_status,CAST(total AS CHAR) total,session_id,table_id,type,staff_id,location_id,
        IF(paid_at IS NULL AND amount_paid=0 AND change_due=0 AND COALESCE(cash_amount,0)=0,1,0) untouched,
        COALESCE(NULLIF(location_id,0),branch_id,0) branch FROM pos_orders WHERE business_id=? AND id=? FOR UPDATE")
        .bind(business).bind(id).fetch_optional(&mut *tx).await?.ok_or(Failure::Missing("Order not found"))?;
    let location = row.try_get("branch")?;
    request.authorize(location)?;
    let cash = if p.cash_tendered.is_empty() && p.change_given.is_empty() {
        None
    } else {
        Some(quotes(&mut tx, business, id).await?.reconcile(p)?)
    };
    let session = row.try_get::<Option<i64>, _>("session_id")?;
    let raw_total = row
        .try_get::<Option<String>, _>("total")?
        .unwrap_or_default();
    let total = raw_total.parse().unwrap_or_default();
    let payment = row
        .try_get::<Option<String>, _>("payment_status")?
        .unwrap_or_default();
    if let PaymentRequest::WithGift(gift) = request {
        if payment == "paid" {
            // Use current reads until the session is locked so the aggregate sees competing sales.
            let prior = sqlx::query_scalar::<_,i64>("SELECT 1 FROM pos_audit_log WHERE business_id=? AND history_key=?
                AND entity_type='order' AND entity_id=? AND action='gift_card.settled' AND recorded_by_user_id=?
                AND branch_id=? AND session_id <=> ?
                AND BINARY JSON_UNQUOTE(JSON_EXTRACT(details,'$.fingerprint'))=? LIMIT 1 FOR SHARE")
                .bind(business).bind(&gift.history_key).bind(id).bind(recorder)
                .bind(location).bind(session).bind(&gift.fingerprint)
                .fetch_optional(&mut *tx).await.map_err(settlement_failure)?;
            if prior.is_none() {
                return Err(Failure::Conflict("Order is not unpaid"));
            }
            if let Some(session) = session.filter(|s| *s > 0) {
                if !refresh_in_transaction(&mut tx, business, session, Some(location)).await? {
                    return Err(Failure::Conflict("Original register session unavailable"));
                }
            }
            tx.commit().await.map_err(settlement_failure)?;
            return Ok(Settlement::Replay);
        }
        if payment != "unpaid" {
            return Err(Failure::Conflict("Order is not unpaid"));
        }
        if onion_platform::money::from_string(&raw_total) != Some(gift.total_cents) {
            return Err(Failure::Invalid(
                "Tenders must exactly cover the order total",
            ));
        }
    }
    let amounts = tender(
        row.try_get("status")?,
        &payment,
        total,
        &p.payment_method,
        p.amount_paid.unwrap_or_default(),
        p.cash_amount,
    )?;
    if let Some(c) = &cash {
        c.covers(amounts.drawer)?
    }
    let needs_drawer = amounts.drawer > 0.0 || matches!(request, PaymentRequest::WithGift(_));
    let none = |id: Option<i64>| id.unwrap_or_default() == 0;
    // No staff member made an online order, so its cash goes to the drawer of whoever
    // takes it. One that a gift card has begun to pay keeps no drawer, as before.
    let guest = none(session) && none(row.try_get("staff_id")?);
    let unplaced = guest
        && amounts.drawer > 0.0
        && matches!(request, PaymentRequest::Standard(..))
        && !has_redemption(&mut tx, business, id)
            .await
            .map_err(gift_failure)?;
    let taker = if unplaced {
        open_drawer(&mut tx, business, recorder, location).await?
    } else {
        None
    };
    let till = taker.or(session);
    let drawer = if let Some(target) = till.filter(|id| *id != 0 && needs_drawer) {
        Some(lock_cash_session(&mut tx, business, target, Some(location)).await?)
    } else {
        None
    };
    if matches!(drawer, Some(Drawer::Closed)) && matches!(request, PaymentRequest::Standard(..)) {
        return Err(Failure::ClosedSession);
    }
    if (matches!(request, PaymentRequest::WithGift(_)) || session.is_some_and(|s| s > 0))
        && has_redemption(&mut tx, business, id)
            .await
            .map_err(gift_failure)?
    {
        return Err(Failure::Conflict(
            "Existing gift card payment requires reconciliation",
        ));
    }
    if let PaymentRequest::WithGift(gift) = request {
        if sqlx::query_scalar::<_, i64>(
            "SELECT 1 FROM pos_orders o WHERE o.business_id=? AND o.id=? AND (
             EXISTS (SELECT 1 FROM pos_order_payments p WHERE p.order_id=o.id)
             OR EXISTS (SELECT 1 FROM pos_audit_log a WHERE a.business_id=o.business_id AND a.history_key=?)
             OR EXISTS (SELECT 1 FROM pos_audit_log a WHERE a.business_id=o.business_id
                 AND a.entity_type='order' AND a.entity_id=o.id AND a.action='gift_card.settled')) LIMIT 1",
        )
        .bind(business)
        .bind(id)
        .bind(&gift.history_key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(settlement_failure)?
        .is_some()
        {
            return Err(Failure::Conflict(
                "Existing payment requires reconciliation",
            ));
        }
        if matches!(drawer, Some(Drawer::Closed)) {
            // Only this refusal lets a till release an uncertain gift attempt.
            if row.try_get::<bool, _>("untouched")? {
                return Err(Failure::Conflict("gift_payment_drawer_closed"));
            }
            return Err(Failure::ClosedSession);
        }
        if gift.replay_only {
            return Err(Failure::Conflict("No matching gift card settlement"));
        }
        for (method, cents) in &gift.subtotals {
            sqlx::query(
                "INSERT INTO pos_order_payments (order_id,method,amount)
                SELECT id,?,? FROM pos_orders WHERE business_id=? AND id=?",
            )
            .bind(method)
            .bind(onion_platform::money::format_cents(*cents))
            .bind(business)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(settlement_failure)?;
        }
        redeem_tenders(&mut tx, business, recorder, id, &gift.gifts)
            .await
            .map_err(gift_failure)?;
        sqlx::query("INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,recorded_by_user_id,
            action,entity_type,entity_id,details,reason,note,after_state,history_key)
            SELECT business_id,COALESCE(NULLIF(location_id,0),branch_id,0),session_id,COALESCE(NULLIF(staff_id,0),?),?,
            'gift_card.settled','order',id,?,'','',?,? FROM pos_orders WHERE business_id=? AND id=?")
            .bind(recorder).bind(recorder).bind(json!({"fingerprint":gift.fingerprint}).to_string())
            .bind(json!({"amount_cents":gift.gifts.iter().map(|g|g.1).sum::<i64>()}).to_string())
            .bind(&gift.history_key).bind(business).bind(id).execute(&mut *tx).await.map_err(|error|{
                if error.as_database_error().is_some_and(|e|e.is_unique_violation()) {
                    Failure::Conflict("Payment key already used")
                } else { settlement_failure(error) }
            })?;
    }
    let updated=sqlx::query("UPDATE pos_orders SET status='paid',payment_status='paid',payment_method=?,amount_paid=?,change_due=?,cash_amount=?,paid_at=?,
        session_id=COALESCE(?,session_id) WHERE business_id=? AND id=? AND payment_status<>'paid'")
        .bind(&p.payment_method).bind(format!("{:.2}",amounts.paid)).bind(format!("{:.2}",amounts.change))
        .bind(format!("{:.2}",amounts.drawer)).bind(chrono::Utc::now().naive_utc()).bind(taker).bind(business).bind(id).execute(&mut *tx).await?;
    if updated.rows_affected() == 0 {
        return Err(Failure::Conflict("Order is already paid"));
    }
    let branch = row
        .try_get::<Option<i64>, _>("location_id")?
        .unwrap_or_default();
    let employee = row
        .try_get::<Option<i64>, _>("staff_id")?
        .filter(|n| *n > 0)
        .unwrap_or(recorder);
    if let Some(c) = &cash {
        save_cash(&mut tx, business, id, till, c).await?
    }
    if let Some(table) = row
        .try_get::<Option<i64>, _>("table_id")?
        .filter(|n| *n > 0)
    {
        if row.try_get::<Option<String>, _>("type")?.as_deref() == Some("dine_in") {
            sqlx::query("UPDATE pos_tables SET status='available',current_session_order_id=NULL WHERE id=? AND business_id=?")
                .bind(table).bind(business).execute(&mut *tx).await?;
        }
    }
    inventory(&mut tx, business, id, "pos_order_paid").await?;
    if p.payment_method == "on_account" {
        charge(&mut tx, business, id).await?
    }
    tx.commit().await?;
    if unplaced && taker.is_none() {
        eprintln!("cash for online POS order {id} of business {business} is in no drawer");
    }
    if let Some(cash) = cash {
        let order = (!cash.lines.iter().any(|l| l.code == cash.code))
            .then_some(("order", &cash.code, &cash.rate, None));
        let lines = cash.lines.iter().map(|l| {
            (
                l.direction,
                &l.code,
                &l.rate,
                Some(
                    l.amount
                        .format(onion_pos_sessions::domain::minor_units(&l.code)),
                ),
            )
        });
        for (direction, code, rate, amount) in lines.chain(order) {
            let Some(flag) = rate.flag else { continue };
            let mut state = json!({"direction":direction,"currency":code,"exchange_rate":rate.value,"flag":flag});
            if let Some(amount) = amount {
                state["amount"] = json!(amount)
            }
            if let Some(server) = &rate.server {
                state["server_exchange_rate"] = json!(server)
            }
            if let Some(gap) = &rate.gap {
                state["gap_percent"] = json!(gap)
            }
            if sqlx::query("INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,recorded_by_user_id,action,
                entity_type,entity_id,details,reason,note,before_state,after_state,history_key)
                VALUES (?,?,?,?,?,'sale.cash.rate_flagged','order',?,'{}',?,'','{}',?,?) ON DUPLICATE KEY UPDATE id=id")
                .bind(business).bind(branch).bind(till).bind(employee).bind(recorder).bind(id).bind(flag)
                .bind(state.to_string()).bind(format!("sale.cash.rate_flagged:{id}:{direction}:{code}")).execute(pool).await.is_err(){
                eprintln!("payment recorded but cash rate history failed")
            }
        }
    }
    Ok(Settlement::Recorded(till.filter(|n| *n > 0)))
}

pub(super) async fn refresh(pool: &MySqlPool, business: i64, session: i64) -> Result<(), Failure> {
    let mut tx = pool.begin().await?;
    refresh_in_transaction(&mut tx, business, session, None).await?;
    tx.commit().await?;
    Ok(())
}

// Lock the session before the first consistent read. Summing in the UPDATE
// would lock other orders too and deadlock with concurrent refunds.
async fn refresh_in_transaction(
    conn: &mut MySqlConnection,
    business: i64,
    session: i64,
    sale_location: Option<i64>,
) -> Result<bool, Failure> {
    let location = sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(location_id,0) FROM pos_sessions WHERE business_id=? AND id=? FOR UPDATE",
    )
    .bind(business)
    .bind(session)
    .fetch_optional(&mut *conn)
    .await
    .map_err(refresh_failure)?;
    if location.is_none() || sale_location.is_some_and(|expected| location != Some(expected)) {
        return Ok(false);
    }
    let (sales, cash, card, online, orders): (String, String, String, String, i64) =
        sqlx::query_as(
            "SELECT CAST(COALESCE(SUM(total),0) AS CHAR),
            CAST(COALESCE(SUM(COALESCE(cash_amount,IF(payment_method='cash',total,0))),0) AS CHAR),
            CAST(COALESCE(SUM(COALESCE(
                (SELECT SUM(IF(p.method='card',p.amount,0)) FROM pos_order_payments p
                 WHERE p.order_id=o.id AND EXISTS (
                     SELECT 1 FROM pos_audit_log a WHERE a.business_id=o.business_id
                       AND a.entity_id=o.id AND a.entity_type='order' AND a.action='gift_card.settled'
                 )), IF(payment_method='card',total,0))),0) AS CHAR),
            CAST(COALESCE(SUM(IF(payment_method='online',total,0)),0) AS CHAR),COUNT(*)
         FROM pos_orders o WHERE business_id=? AND session_id=? AND payment_status='paid'",
        )
        .bind(business)
        .bind(session)
        .fetch_one(&mut *conn)
        .await.map_err(refresh_failure)?;
    sqlx::query("UPDATE pos_sessions SET total_sales=?,total_cash_sales=?,total_card_sales=?,total_online_sales=?,total_orders=? WHERE business_id=? AND id=?")
        .bind(sales).bind(cash).bind(card).bind(online).bind(orders)
        .bind(business).bind(session).execute(&mut *conn).await.map_err(refresh_failure)?;
    Ok(true)
}

fn refresh_failure(error: sqlx::Error) -> Failure {
    eprintln!("could not refresh POS session sales: {error}");
    Failure::Internal
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn register_totals_do_not_wait_for_a_refund_in_progress() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clean = "DELETE FROM pos_orders WHERE business_id=8103; DELETE FROM pos_sessions WHERE business_id=8103;";
    sqlx::raw_sql(clean).execute(&pool).await?;
    // Highest id first: it moves the auto increment past every id used here, so
    // an order inserted by a test running at the same time cannot take one.
    sqlx::raw_sql(
        "INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,status) VALUES (810301,8103,8103,1,'open');
         INSERT INTO pos_orders(id,owner_id,business_id,session_id,order_number,status,payment_status,payment_method,total,cash_amount) VALUES
            (810305,8103,8103,810301,'E','pending','unpaid',NULL,50,NULL),
            (810304,8103,8103,810301,'D','paid','paid','online',3.25,NULL),(810303,8103,8103,810301,'C','paid','paid','split',9,4),
            (810302,8103,8103,810301,'B','paid','paid','card',7.5,NULL),(810301,8103,8103,810301,'A','paid','paid','cash',10,NULL);",
    )
    .execute(&pool)
    .await?;
    let totals = || async {
        sqlx::query_as::<_, (String, String, String, String, i64)>(
            "SELECT CAST(total_sales AS CHAR),CAST(total_cash_sales AS CHAR),CAST(total_card_sales AS CHAR),
                CAST(total_online_sales AS CHAR),CAST(total_orders AS SIGNED) FROM pos_sessions WHERE id=810301",
        )
        .fetch_one(&pool)
        .await
    };
    let text = |s: &str| s.to_owned();

    let mut refund = pool.begin().await?;
    sqlx::query("SELECT id FROM pos_orders WHERE business_id=8103 AND id=810301 FOR UPDATE")
        .fetch_one(&mut *refund)
        .await?;
    let first = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        refresh(&pool, 8103, 810301),
    )
    .await;
    assert!(
        matches!(first, Ok(Ok(()))),
        "the refresh waited for the refund"
    );
    let (sales, cash, card, online, orders) = totals().await?;
    assert_eq!(
        [sales, cash, card, online].map(|v| v.trim_end_matches('0').to_owned()),
        ["29.75", "14.", "7.5", "3.25"].map(text)
    );
    assert_eq!(orders, 4);

    sqlx::query("UPDATE pos_orders SET status='refunded',payment_status='refunded' WHERE business_id=8103 AND id=810301")
        .execute(&mut *refund)
        .await?;
    refund.commit().await?;
    assert!(refresh(&pool, 8103, 810301).await.is_ok());
    let (sales, cash, _, _, orders) = totals().await?;
    assert_eq!(
        [sales, cash].map(|v| v.trim_end_matches('0').to_owned()),
        ["19.75", "4."].map(text)
    );
    assert_eq!(orders, 3);
    assert!(
        refresh(&pool, 8103, 1).await.is_ok(),
        "a missing session is ignored"
    );
    sqlx::raw_sql(clean).execute(&pool).await?;
    Ok(())
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn register_quotes_are_scoped_to_active_business_currencies() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO business_currencies (business_id,code,minor_units,removed_at) VALUES
         (8101,'EUR',2,NULL),(8101,'KWD',3,NULL),(8101,'GBP',2,NOW()),
         (8102,'EUR',2,NULL),(8102,'JPY',0,NULL)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO business_exchange_rates (business_id,code,auto_rate,manual_rate) VALUES
         (8101,'EUR',3,2),(8102,'EUR',4,NULL)",
    )
    .execute(&mut *tx)
    .await?;

    let quotes = load_quotes(&mut tx, 8101, "USD".into(), String::new(), "5".into()).await?;
    assert_eq!(quotes.accepted.len(), 2);
    assert_eq!(quotes.accepted["KWD"], None);
    let payment = serde_json::from_str(
        r#"{"cash_tendered":[{"currency":"EUR","amount":20.01}],"change_given":[{"currency":"USD","amount":1}]}"#,
    )
    .unwrap();
    let cash = quotes.reconcile(&payment).ok().unwrap();
    assert_eq!(cash.lines[0].base.format(2), "10.01");
    assert!(cash.covers(9.01).is_ok());
    assert!(cash.covers(9.02).is_err());

    let other = load_quotes(&mut tx, 8102, "USD".into(), String::new(), "5".into()).await?;
    assert_eq!(other.accepted["EUR"].as_deref(), Some("4.0000000000"));
    assert!(!other.accepted.contains_key("KWD"));
    tx.rollback().await
}

#[cfg(test)]
mod tab_terms;
