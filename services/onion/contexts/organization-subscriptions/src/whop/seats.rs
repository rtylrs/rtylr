use super::{endpoint, setting, split_seats, timestamp, SubscriptionService};
use crate::domain::FREE_INCLUDED_SEAT_LIMIT;
use chrono::{Duration, NaiveDateTime, Utc};
use reqwest::{Client, Method};
use serde_json::{json, Value};
use sqlx::{MySqlPool, Row};

struct Whop {
    client: Client,
    url: String,
    account: String,
    key: String,
}

type Error = Box<dyn std::error::Error + Send + Sync>;

impl Whop {
    async fn request(
        &self,
        method: Method,
        path: &str,
        key: &str,
        body: Value,
    ) -> Result<Value, Error> {
        let mut req = self
            .client
            .request(method, format!("{}/{path}", self.url))
            .bearer_auth(&self.key)
            .header("Api-Version-Date", "2026-12-23");
        if !key.is_empty() {
            req = req.header("Idempotency-Key", key);
        }
        if !body.is_null() {
            req = req.json(&body);
        }
        let response = req.send().await?.error_for_status()?;
        if response.status() == reqwest::StatusCode::ACCEPTED {
            return Ok(Value::Null);
        }
        Ok(response.json().await?)
    }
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
    let rows = sqlx::query("SELECT s.business_id,c.membership_id,c.seats,c.monthly_cents,c.annual_cents,p.whop_product_id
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
    let pending: Option<String> = state.try_get("pending_variant")?;
    let paused: Option<NaiveDateTime> = state.try_get("paused_at")?;
    if pending.is_none()
        && ((paused.is_none() && old == target) || (paused.is_some() && target == 0))
    {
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
        || !m["scheduled_variant_id"].is_null()
        || !m["promo_code_id"].is_null()
        || m["collection_method"] != "charge_automatically"
    {
        return Err("membership cannot be automatically adjusted".into());
    }
    let days = m["billing_period_days"]
        .as_i64()
        .ok_or("missing interval")?;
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
    let end = timestamp(&m["current_period_end"]).ok_or("missing period end")?;
    let key = format!("rtylr-{id}-{revision}");
    let mut applied = target;
    if let Some(variant) = pending {
        let requested = i64::from(state.try_get::<i32, _>("pending_seats")?);
        let latest = &m["latest_variant_change"];
        if m["variant_id"] == variant && current == price(requested)? {
            applied = requested;
        } else if latest["variant_id"] == variant {
            if latest["status"] == "pending" {
                return Ok(());
            }
            return Err("proration not applied; review membership before retrying".into());
        } else if current == price(old)? && target == requested {
            api.request(
                Method::POST,
                &format!("{path}/change_variant"),
                &format!("{key}-change"),
                json!({
                    "variant_id":variant,"proration_behavior":"charge_now"
                }),
            )
            .await?;
            return Ok(());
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
        api.request(
            Method::POST,
            &format!("{path}/change_variant"),
            &format!("{key}-change"),
            json!({
                "variant_id":variant,"proration_behavior":"charge_now"
            }),
        )
        .await?;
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
    ] {
        sqlx::query(sql).execute(&pool).await?;
    }
    let row=sqlx::query("SELECT CAST('mem_demo' AS CHAR) membership_id, CAST('prod_demo' AS CHAR) whop_product_id, seats,monthly_cents,annual_cents FROM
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
    membership.lock().unwrap()["latest_variant_change"] =
        json!({"variant_id":"plan_new","status":"pending"});
    adjust(&pool, &api, &row, 13).await?;
    {
        let mut m = membership.lock().unwrap();
        m["variant_id"] = json!("plan_new");
        m["latest_variant_change"]["status"] = json!("applied");
        m["renewal_price"]["amount"] = json!("20.97");
    }
    adjust(&pool, &api, &row, 13).await?;
    adjust(&pool, &api, &row, 12).await?;
    membership.lock().unwrap()["renewal_price"]["amount"] = json!("13.98");
    adjust(&pool, &api, &row, 10).await?;
    adjust(&pool, &api, &row, 9).await?;
    adjust(&pool, &api, &row, 12).await?;
    server.abort();
    let writes = events.lock().unwrap();
    assert_eq!(writes[0].1["renewal_price"], json!(20.97));
    assert_eq!(writes[1].1["proration_behavior"], "charge_now");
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
