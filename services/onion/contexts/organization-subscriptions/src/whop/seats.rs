use super::{endpoint, setting, split_seats, timestamp, SubscriptionService};
use super::{Error, Whop};
use crate::domain::FREE_INCLUDED_SEAT_LIMIT;
use chrono::{Duration, NaiveDateTime, Timelike, Utc};
use reqwest::{Client, Method};
use serde_json::{json, Value};
use sqlx::{MySqlPool, Row};

async fn schedule(api: &Whop, path: &str, variant: &str) -> Result<(), Error> {
    let result = api
        .request(
            Method::PATCH,
            path,
            "",
            json!({"scheduled_variant_id":variant}),
        )
        .await?;
    if result["scheduled_variant_id"] != variant {
        return Err("schedule not confirmed".into());
    }
    Ok(())
}

fn prorate(year: i64, seconds: i64) -> Result<i64, Error> {
    const YEAR: i64 = 365 * 86400;
    year.checked_mul(seconds)
        .and_then(|v| v.checked_add(YEAR / 2))
        .map(|v| v / YEAR)
        .filter(|n| *n > 0 && seconds <= YEAR)
        .ok_or_else(|| "annual proration requires review".into())
}

pub(super) async fn cover(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    business: i64,
    token: &str,
    capacity: i64,
) -> Result<(), Error> {
    // Keep existing occupants first, including when an older invitation becomes active.
    let ids=sqlx::query_scalar::<_,i64>("SELECT m.user_id FROM authorization_business_members m
        JOIN users u ON u.id=m.user_id JOIN businesses b ON b.id=m.business_id
        LEFT JOIN whop_annual_access a ON a.token=?
        WHERE m.business_id=? AND m.status='active' AND NOT COALESCE(u.is_banned,FALSE) AND m.user_id<>b.owner_id
        ORDER BY JSON_CONTAINS(a.covered,CAST(m.user_id AS JSON)) DESC,m.id LIMIT ?")
        .bind(token).bind(business).bind(capacity-1).fetch_all(&mut **tx).await?;
    sqlx::query("INSERT INTO whop_annual_access(token,covered) VALUES(?,?) ON DUPLICATE KEY UPDATE covered=VALUES(covered)")
        .bind(token).bind(json!(ids)).execute(&mut **tx).await?;
    Ok(())
}

pub(super) async fn paid(pool: &MySqlPool, p: &Value) -> sqlx::Result<()> {
    let (Some(token), Some(payment), Some(variant), Some(amount)) = (
        p["metadata"]["seat_order"].as_str(),
        p["id"].as_str(),
        p["variant_id"].as_str(),
        cents(&json!({"renewal_price":p["total"]})),
    ) else {
        return Ok(());
    };
    if p["status"] != "paid"
        || p["substatus"] != "succeeded"
        || !payment.starts_with("pay_")
        || !p["promo_code_id"].is_null()
    {
        return Ok(());
    }
    sqlx::query("UPDATE whop_seat_orders SET payment_id=? WHERE token=? AND variant_id=? AND amount_cents=? AND payment_id IS NULL AND period_end>UTC_TIMESTAMP(6)")
        .bind(payment).bind(token).bind(variant).bind(amount).execute(pool).await?;
    Ok(())
}

fn cents(m: &Value) -> Option<i64> {
    let price = &m["renewal_price"];
    if price["currency"] != "usd" {
        return None;
    }
    let amount = price["amount"].as_str()?;
    let (whole, fraction) = amount.split_once('.').unwrap_or((amount, ""));
    if fraction.len() > 2 || !amount.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    whole
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(format!("{fraction:0<2}").parse().ok()?)
}

// Preserve the value of unused service: each remaining seat receives an equal share.
fn credit_end(now: NaiveDateTime, end: NaiveDateTime, old: i64, new: i64) -> Option<NaiveDateTime> {
    if new <= 0 || old <= new || end <= now {
        return None;
    }
    let seconds = (end - now)
        .num_seconds()
        .checked_mul(old)?
        .checked_div(new)?;
    now.checked_add_signed(Duration::try_seconds(seconds)?)
}

pub async fn sync_seats(pool: &MySqlPool, service: &SubscriptionService) -> Result<(), String> {
    if std::env::var("WHOP_SYNC_SEATS").as_deref() != Ok("true") {
        return Ok(());
    }
    let config_err = |_| "Whop worker configuration missing".to_string();
    let api = Whop {
        client: Client::builder()
            .timeout(std::time::Duration::from_secs(12))
            .build()
            .map_err(|e| e.to_string())?,
        url: endpoint().map_err(config_err)?.to_string(),
        account: setting("WHOP_ACCOUNT_ID").map_err(config_err)?,
        key: setting("WHOP_API_KEY").map_err(config_err)?,
    };
    let rows = sqlx::query("SELECT s.business_id,c.token,c.membership_id,c.seats,c.monthly_cents,c.annual_cents,p.whop_product_id
        FROM subscriptions s JOIN whop_checkouts c ON c.membership_id=BINARY s.whop_membership_id
        AND c.business_id=s.business_id AND c.plan_id=s.plan_id JOIN plans p ON p.id=s.plan_id
        WHERE s.status='active' ORDER BY s.business_id")
        .fetch_all(pool).await.map_err(|e|e.to_string())?;
    let mut failed = 0;
    for row in rows {
        if let Err(err) = reconcile(pool, service, &api, &row).await {
            failed += 1;
            eprintln!(
                "Whop seat sync: {}",
                if err.is::<reqwest::Error>() {
                    "provider request failed".to_string()
                } else if err.is::<sqlx::Error>() {
                    "database failure".to_string()
                } else {
                    err.to_string()
                }
            );
        }
    }
    if failed > 0 {
        return Err(format!(
            "Whop seat sync: {failed} memberships need attention"
        ));
    }
    Ok(())
}

async fn reconcile(
    pool: &MySqlPool,
    service: &SubscriptionService,
    api: &Whop,
    row: &sqlx::mysql::MySqlRow,
) -> Result<(), Error> {
    let business = row.try_get("business_id")?;
    let seats = service
        .current_active_seat_count(business)
        .await
        .map_err(|_| "seat count unavailable")?;
    adjust(pool, api, row, seats).await
}

async fn adjust(
    pool: &MySqlPool,
    api: &Whop,
    row: &sqlx::mysql::MySqlRow,
    seats: i64,
) -> Result<(), Error> {
    let id: &str = row.try_get("membership_id")?;
    if !id.starts_with("mem_") || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return Err("invalid membership".into());
    }
    let billable = |n| split_seats(n, FREE_INCLUDED_SEAT_LIMIT).1;
    let target = billable(seats);
    let initial = billable(row.try_get::<i32, _>("seats")?.into());
    sqlx::query("INSERT INTO whop_seat_sync(membership_id,billed_seats) VALUES(?,?) ON DUPLICATE KEY UPDATE membership_id=membership_id")
        .bind(id).bind(initial).execute(pool).await?;
    let mut tx = pool.begin().await?;
    let Some(state) = sqlx::query("SELECT billed_seats,revision,pending_variant,pending_seats,paused_at,credit_seconds FROM whop_seat_sync WHERE membership_id=? FOR UPDATE SKIP LOCKED")
        .bind(id).fetch_optional(&mut *tx).await? else{return Ok(())};
    let old = i64::from(state.try_get::<i32, _>("billed_seats")?);
    let revision: i64 = state.try_get("revision")?;
    let annual = {
        let token: &str = row.try_get("token")?;
        let business: i64 = row.try_get("business_id")?;
        let annual =
            sqlx::query_scalar::<_, String>("SELECT token FROM whop_annual_access WHERE token=?")
                .bind(token)
                .fetch_optional(&mut *tx)
                .await?
                .is_some();
        if annual {
            cover(&mut tx, business, token, old + FREE_INCLUDED_SEAT_LIMIT).await?;
        }
        annual
    };
    let pending: Option<String> = state.try_get("pending_variant")?;
    let paused: Option<NaiveDateTime> = state.try_get("paused_at")?;
    let order=sqlx::query_as::<_,(i32,NaiveDateTime,Option<String>)>("SELECT target,period_end,payment_id FROM whop_seat_orders WHERE membership_id=? AND revision=? FOR UPDATE").bind(id).bind(revision).fetch_optional(&mut *tx).await?;
    if order.is_none()
        && pending.is_none()
        && ((paused.is_none() && old == target) || (paused.is_some() && target == 0))
    {
        tx.commit().await?;
        return Ok(());
    }
    let path = format!("memberships/{id}");
    let m = api.request(Method::GET, &path, "", Value::Null).await?;
    let product: &str = row.try_get("whop_product_id")?;
    if m["account"]["id"] != api.account
        || m["id"] != id
        || m["product_id"] != product
        || m["status"] != "active"
        || m["cancel_at_period_end"] != false
        || (!m["scheduled_variant_id"].is_null()
            && m["scheduled_variant_id"].as_str() != pending.as_deref())
        || !m["promo_code_id"].is_null()
        || m["collection_method"] != "charge_automatically"
    {
        return Err("membership cannot be automatically adjusted".into());
    }
    let days = m["billing_period_days"]
        .as_i64()
        .ok_or("missing interval")?;
    if annual != (days == 365) {
        return Err("membership interval changed".into());
    }
    let unit = match days {
        30 => i64::from(row.try_get::<i32, _>("monthly_cents")?),
        365 => i64::from(row.try_get::<i32, _>("annual_cents")?) * 12,
        _ => return Err("unsupported interval".into()),
    };
    let price = |count: i64| {
        unit.checked_mul(count)
            .filter(|n| *n > 0)
            .ok_or("invalid recurring price")
    };
    let current = cents(&m).ok_or("unknown renewal amount")?;
    let now = Utc::now().naive_utc();
    // MySQL DATETIME(6) preserves microseconds. Normalize before storing and comparing.
    let end = timestamp(&m["current_period_end"])
        .and_then(|t| t.with_nanosecond(t.nanosecond() / 1000 * 1000))
        .ok_or("missing period end")?;
    let key = format!("rtylr-{id}-{revision}");
    let mut applied = target;
    if let Some((count, period, payment)) = order {
        let count = i64::from(count);
        if end != period || end <= now || target != count || count <= old {
            return Err("annual seat quote needs review".into());
        }
        if payment.is_none() {
            tx.commit().await?;
            return Ok(());
        }
        if current == price(old)? {
            let updated = api
                .request(
                    Method::PATCH,
                    &path,
                    "",
                    json!({"renewal_price":price(count)? as f64/100.0}),
                )
                .await?;
            if cents(&updated) != Some(price(count)?) {
                return Err("unconfirmed annual renewal price".into());
            }
        } else if current != price(count)? {
            return Err("unexpected annual renewal amount".into());
        }
        cover(
            &mut tx,
            row.try_get("business_id")?,
            row.try_get("token")?,
            count + FREE_INCLUDED_SEAT_LIMIT,
        )
        .await?;
    } else if let Some(variant) = pending {
        let requested = i64::from(state.try_get::<i32, _>("pending_seats")?);
        if m["variant_id"] == variant && current == price(requested)? {
            applied = requested;
        } else if current == price(old)? {
            if target == requested {
                if m["scheduled_variant_id"].is_null() {
                    schedule(api, &path, &variant).await?;
                }
                return Ok(());
            }
            if m["scheduled_variant_id"] == variant {
                let cleared = api
                    .request(
                        Method::PATCH,
                        &path,
                        "",
                        json!({"scheduled_variant_id":null}),
                    )
                    .await?;
                if cleared.get("scheduled_variant_id") != Some(&Value::Null) {
                    return Err("schedule not cleared".into());
                }
            }
            applied = old;
        } else {
            return Err("pending upgrade needs review".into());
        }
    } else if let Some(at) = paused {
        if current != price(old)? {
            return Err("paused price changed".into());
        }
        let credit: i64 = state.try_get("credit_seconds")?;
        let until = now
            .checked_add_signed(Duration::try_seconds(credit).ok_or("invalid credit")?)
            .ok_or("invalid credit date")?;
        if until.date() <= now.date() {
            return Err("short pause credit requires manual review".into());
        }
        api.request(
            Method::POST,
            &format!("{path}/resume"),
            &format!("{key}-resume"),
            Value::Null,
        )
        .await?;
        if end < until && at < now {
            api.request(
                Method::PATCH,
                &path,
                "",
                json!({"current_period_end":until.and_utc().to_rfc3339()}),
            )
            .await?;
        }
        applied = old;
    } else if current != price(old)? {
        if target == 0 || target >= old || current != price(target)? {
            return Err("membership price mismatch".into());
        }
        // A successful downgrade can outlive a lost HTTP response.
    } else if target == 0 {
        api.request(
            Method::POST,
            &format!("{path}/pause"),
            &format!("{key}-pause"),
            json!({}),
        )
        .await?;
        sqlx::query("UPDATE whop_seat_sync SET paused_at=?,credit_seconds=?,revision=revision+1 WHERE membership_id=?")
            .bind(now).bind((end-now).num_seconds().max(0)).bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(());
    } else if target < old {
        let until = credit_end(now, end, old, target).ok_or("invalid credit period")?;
        if until.date() <= now.date() {
            return Err("same-day credit requires manual review".into());
        }
        api.request(
            Method::PATCH,
            &path,
            "",
            json!({"renewal_price":price(target)? as f64/100.0,
            "current_period_end":until.and_utc().to_rfc3339()}),
        )
        .await?;
    } else if annual {
        let amount = prorate(price(target - old)?, (end - now).num_seconds())?;
        use sha2::{Digest, Sha256};
        let reference = format!("{key}-annual-{target}-{amount}");
        let token = format!("{:x}", Sha256::digest(reference.as_bytes()))[..36].to_owned();
        let checkout=api.request(Method::POST,"checkout_configurations",&reference,json!({
            "account_id":api.account,"metadata":{"seat_order":token},"variant":{
            "account_id":api.account,"product_id":product,"billing_type":"one_time","currency":"usd",
            "initial_price":amount as f64/100.0,"visibility":"hidden","stock":1,"unlimited_stock":false,"force_create_new_plan":true}
        })).await?;
        let v = &checkout["variant"];
        if v["billing_type"] != "one_time"
            || v["currency"] != "usd"
            || v["initial_price"].as_f64() != Some(amount as f64 / 100.0)
        {
            return Err("invalid one-time quote".into());
        }
        sqlx::query("INSERT INTO whop_seat_orders(token,membership_id,revision,target,amount_cents,period_end,variant_id,purchase_url) VALUES(?,?,?,?,?,?,?,?)")
        .bind(token).bind(id).bind(revision).bind(target).bind(amount).bind(end).bind(v["id"].as_str().ok_or("missing variant")?).bind(checkout["purchase_url"].as_str().ok_or("missing URL")?).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(());
    } else {
        let v = api.request(Method::POST,"variants",&format!("{key}-variant-{target}"),json!({
            "account_id":api.account,"product_id":product,"billing_type":"renewal","currency":"usd",
            "billing_period":days,"initial_price":0,"renewal_price":price(target)? as f64/100.0,
            "visibility":"hidden","unlimited_stock":true
        })).await?;
        let variant = v["id"].as_str().ok_or("missing variant")?;
        sqlx::query(
            "UPDATE whop_seat_sync SET pending_variant=?,pending_seats=? WHERE membership_id=?",
        )
        .bind(variant)
        .bind(target)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        schedule(api, &path, variant).await?;
        return Ok(());
    }
    sqlx::query("UPDATE whop_seat_sync SET billed_seats=?,revision=revision+1,pending_variant=NULL,pending_seats=NULL,paused_at=NULL,credit_seconds=0 WHERE membership_id=?")
        .bind(applied).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

#[test]
fn removal_preserves_unused_seat_time() {
    let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let end = now + Duration::days(12);
    assert_eq!(credit_end(now, end, 4, 3), Some(end + Duration::days(4)));
    assert_eq!(credit_end(now, end, 4, 0), None);
    assert_eq!(credit_end(now, end, 4, 5), None);
    assert_eq!(credit_end(end, end, 4, 2), None);
}

#[tokio::test]
#[ignore = "requires an isolated MySQL fixture; Whop is simulated on loopback"]
async fn seat_lifecycle() -> Result<(), Error> {
    use axum::{body::Bytes, http::Uri, Json, Router};
    use std::sync::{Arc, Mutex};
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL")?)
        .await?;
    for sql in [
        "CREATE TEMPORARY TABLE fixture_sync LIKE whop_seat_sync",
        "ALTER TABLE fixture_sync RENAME TO whop_seat_sync",
        "CREATE TEMPORARY TABLE fixture_orders LIKE whop_seat_orders",
        "ALTER TABLE fixture_orders RENAME TO whop_seat_orders",
        "CREATE TEMPORARY TABLE fixture_access LIKE whop_annual_access",
        "ALTER TABLE fixture_access RENAME TO whop_annual_access",
        "CREATE TEMPORARY TABLE businesses(id bigint,owner_id bigint)",
        "INSERT INTO businesses VALUES(42,1)",
        "CREATE TEMPORARY TABLE users(id bigint,is_banned boolean)",
        "INSERT INTO users VALUES(2,0),(3,0),(4,0),(5,0),(6,0),(7,0),(8,0),(9,0),(10,0),(11,0),(12,0),(13,0)",
        "CREATE TEMPORARY TABLE authorization_business_members AS SELECT id,42 business_id,id user_id,'active' status FROM users",
        "INSERT INTO whop_annual_access VALUES('annual','[]')",
    ] {
        sqlx::query(sql).execute(&pool).await?;
    }
    let row=sqlx::query("SELECT CAST(42 AS SIGNED) business_id, CAST('monthly' AS CHAR) token, CAST('mem_demo' AS CHAR) membership_id, CAST('prod_demo' AS CHAR) whop_product_id, seats,monthly_cents,annual_cents FROM
        (SELECT CAST(12 AS SIGNED) seats, CAST(699 AS SIGNED) monthly_cents, CAST(499 AS SIGNED) annual_cents) fixture")
        .fetch_one(&pool).await?;
    let events = Arc::new(Mutex::new(Vec::new()));
    let log = events.clone();
    let membership = Arc::new(Mutex::new(json!({
        "id":"mem_demo","account":{"id":"biz_demo"},"product_id":"prod_demo","status":"active",
        "billing_period_days":30,"cancel_at_period_end":false,"collection_method":"charge_automatically",
        "current_period_end":(Utc::now()+Duration::days(10)).to_rfc3339(),
        "renewal_price":{"currency":"usd","amount":"13.98"}
    })));
    let remote = membership.clone();
    let app = Router::new().fallback(move |method: Method, uri: Uri, body: Bytes| {
        let log = log.clone();
        let remote = remote.clone();
        async move {
            if method != Method::GET {
                let payload = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
                if let Some(v) = payload.get("scheduled_variant_id") {
                    remote.lock().unwrap()["scheduled_variant_id"] = v.clone();
                }
                if let Some(v)=payload["renewal_price"].as_f64().filter(|_|method==Method::PATCH){
                    remote.lock().unwrap()["renewal_price"]["amount"]=json!(format!("{v:.2}"));
                }
                if uri.path()=="/checkout_configurations"{
                    let mut variant=payload["variant"].clone();
                    variant["id"]=json!("plan_extra");
                    return Json(json!({"variant":variant,"purchase_url":"https://sandbox.whop.com/checkout/ch_extra/"}));
                }
                log.lock().unwrap().push((uri.path().to_owned(), payload));
            }
            Json(if uri.path() == "/variants" {
                json!({"id":"plan_new"})
            } else {
                remote.lock().unwrap().clone()
            })
        }
    });
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let api = Whop {
        url: format!("http://{}", socket.local_addr()?),
        account: "biz_demo".into(),
        key: "test".into(),
        client: Client::builder().no_proxy().build()?,
    };
    let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
    adjust(&pool, &api, &row, 13).await?;
    membership.lock().unwrap()["scheduled_variant_id"] = json!("plan_new");
    adjust(&pool, &api, &row, 13).await?;
    {
        let mut m = membership.lock().unwrap();
        m["variant_id"] = json!("plan_new");
        m["scheduled_variant_id"] = Value::Null;
        m["renewal_price"]["amount"] = json!("20.97");
    }
    adjust(&pool, &api, &row, 13).await?;
    adjust(&pool, &api, &row, 12).await?;
    membership.lock().unwrap()["renewal_price"]["amount"] = json!("13.98");
    adjust(&pool, &api, &row, 10).await?;
    adjust(&pool, &api, &row, 9).await?;
    adjust(&pool, &api, &row, 12).await?;
    let annual=sqlx::query("SELECT CAST(42 AS SIGNED) business_id, CAST('annual' AS CHAR) token, CAST('mem_year' AS CHAR) membership_id, CAST('prod_demo' AS CHAR) whop_product_id, CAST(12 AS SIGNED) seats, CAST(699 AS SIGNED) monthly_cents, CAST(499 AS SIGNED) annual_cents").fetch_one(&pool).await?;
    {
        let mut m = membership.lock().unwrap();
        m["id"] = json!("mem_year");
        m["billing_period_days"] = json!(365);
        m["renewal_price"]["amount"] = json!("119.76");
        m["current_period_end"] = json!((Utc::now() + Duration::hours(4380))
            .with_nanosecond(123_456_789)
            .unwrap()
            .to_rfc3339());
    }
    adjust(&pool, &api, &annual, 13).await?;
    let (token, amount) =
        sqlx::query_as::<_, (String, i64)>("SELECT token,amount_cents FROM whop_seat_orders")
            .fetch_one(&pool)
            .await?;
    assert_eq!(amount, 2994);
    let mut payment = json!({"metadata":{"seat_order":token},"variant_id":"plan_extra","id":"pay_extra","status":"paid","substatus":"succeeded","total":{"currency":"usd","amount":"0.01"}});
    paid(&pool, &payment).await?;
    adjust(&pool, &api, &annual, 13).await?;
    let covered = "SELECT CAST(JSON_CONTAINS(covered,'13') AS SIGNED) FROM whop_annual_access";
    assert_eq!(
        sqlx::query_scalar::<_, i64>(covered)
            .fetch_one(&pool)
            .await?,
        0
    );
    payment["total"]["amount"] = json!("29.94");
    paid(&pool, &payment).await?;
    paid(&pool, &payment).await?;
    adjust(&pool, &api, &annual, 13).await?;
    assert_eq!(
        sqlx::query_scalar::<_, i64>(covered)
            .fetch_one(&pool)
            .await?,
        1
    );
    assert_eq!(cents(&membership.lock().unwrap()), Some(17964));
    server.abort();
    let writes = events.lock().unwrap();
    assert_eq!(writes[0].1["renewal_price"], json!(20.97));
    assert_eq!(writes[1].1, json!({"scheduled_variant_id":"plan_new"}));
    assert_eq!(writes[2].1["renewal_price"], json!(13.98));
    assert!(
        timestamp(&writes[2].1["current_period_end"]).unwrap()
            > Utc::now().naive_utc() + Duration::days(14)
    );
    assert_eq!(writes[3].0, "/memberships/mem_demo/pause");
    assert_eq!(writes[4].0, "/memberships/mem_demo/resume");
    Ok(())
}

#[test]
fn exact_usd_amounts_only() {
    for (amount, expected) in [
        ("4.99", Some(499)),
        ("4.9", Some(490)),
        ("5", Some(500)),
        ("1.999", None),
        ("-1", None),
    ] {
        assert_eq!(
            cents(&json!({"renewal_price":{"currency":"usd","amount":amount}})),
            expected
        );
    }
    assert_eq!(
        cents(&json!({"renewal_price":{"currency":"eur","amount":"4.99"}})),
        None
    );
}
