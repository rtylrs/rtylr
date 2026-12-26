use crate::application::{split_seats, SubscriptionService};
use axum::{
    body::Bytes,
    extract::{Request, State},
    http::{HeaderMap, StatusCode as Code},
    response::Response,
    routing::post,
    Extension, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use onion_platform::{
    auth::AuthUser,
    http::{contract_body, json_response, onekit_error_response},
};
use serde_json::{json, Value};
use sha2::Sha256;
use sqlx::{MySqlPool, Row};
use std::sync::Arc;
use voxie_contracts::contracts::hub::subscription::v1::types as wire;

mod seats;
pub use seats::sync_seats;

fn endpoint() -> Result<&'static str, Code> {
    match setting("WHOP_ENVIRONMENT")?.as_str() {
        "sandbox" => Ok("https://sandbox-api.whop.com/api/v1"),
        "production" => Ok("https://api.whop.com/api/v1"),
        _ => Err(Code::SERVICE_UNAVAILABLE),
    }
}

type Billing = (Arc<SubscriptionService>, MySqlPool);
pub fn router(service: Arc<SubscriptionService>, pool: MySqlPool) -> Router {
    Router::new()
        .route("/hub/subscription/v1/checkout", post(checkout))
        .route("/hub/subscription/v1/whop/webhook", post(webhook))
        .with_state((service, pool))
}

fn setting(key: &str) -> Result<String, Code> {
    std::env::var(key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .ok_or(Code::SERVICE_UNAVAILABLE)
}

async fn checkout(
    State(state): State<Billing>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Response {
    if user.business_id <= 0
        || user.user_id <= 0
        || !(user.is_business_admin() || user.has_dashboard_permission("hub:billing:manage"))
    {
        return onekit_error_response(Code::FORBIDDEN, "Billing management required");
    }
    let input = match contract_body(request).await {
        Ok(i) => i,
        Err(r) => return r,
    };
    match create(state, user.business_id, input).await {
        Ok(url) => json_response(Code::OK, &wire::CreateCheckoutResponse { url }),
        Err(code) => onekit_error_response(code, "Checkout unavailable"),
    }
}

async fn create(
    (service, pool): Billing,
    business: i64,
    input: wire::CreateCheckoutRequest,
) -> Result<String, Code> {
    let api = endpoint()?;
    let account = setting("WHOP_ACCOUNT_ID")?;
    let key = setting("WHOP_API_KEY")?;
    setting("WHOP_WEBHOOK_SECRET")?;
    let sub = service
        .get_my_subscription(business)
        .await
        .map_err(|_| Code::INTERNAL_SERVER_ERROR)?;
    if sub.status == "trial" || sub.is_granted || !sub.whop_membership_id.is_empty() {
        return Err(Code::CONFLICT);
    }
    let plan = service
        .list_plans()
        .await
        .map_err(|_| Code::INTERNAL_SERVER_ERROR)?
        .into_iter()
        .find(|p| {
            p.slug == input.plan_slug && p.is_active && p.whop_product_id.starts_with("prod_")
        })
        .ok_or(Code::BAD_REQUEST)?;
    let seats = service
        .current_active_seat_count(business)
        .await
        .map_err(|_| Code::INTERNAL_SERVER_ERROR)?;
    if plan.max_seats.is_some_and(|n| seats > n) {
        return Err(Code::CONFLICT);
    }
    let billable = split_seats(seats, sub.included_seat_limit).1;
    let unit = if input.yearly {
        plan.annual_price_per_seat_cents
            .checked_mul(12)
            .ok_or(Code::BAD_REQUEST)?
    } else {
        plan.price_per_seat_cents
    };
    let total = unit
        .checked_mul(billable)
        .filter(|v| *v > 0)
        .ok_or(Code::BAD_REQUEST)?;
    let token = uuid::Uuid::new_v4().to_string();
    let price = total as f64 / 100.0;
    let payload = json!({
        "account_id": account,
        "metadata": {"checkout_token":token},
        "variant": {
            "account_id":account, "product_id":plan.whop_product_id, "currency":"usd",
            "billing_type":"renewal", "billing_period":if input.yearly {365} else {30},
            "initial_price":price, "renewal_price":price, "force_create_new_plan":true,
            "visibility":"hidden", "stock":1, "unlimited_stock":false
        }
    });
    let result = reqwest::Client::new()
        .post(format!("{api}/checkout_configurations"))
        .timeout(std::time::Duration::from_secs(15))
        .bearer_auth(key)
        .header("Api-Version-Date", "2026-12-23")
        .json(&payload)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| Code::BAD_GATEWAY)?;
    let body: Value = result.json().await.map_err(|_| Code::BAD_GATEWAY)?;
    let url = body["purchase_url"].as_str().ok_or(Code::BAD_GATEWAY)?;
    let variant = body["variant"]["id"].as_str().ok_or(Code::BAD_GATEWAY)?;
    sqlx::query("INSERT INTO whop_checkouts(token,business_id,plan_id,seats,monthly_cents,annual_cents,variant_id) VALUES(?,?,?,?,?,?,?)")
        .bind(token)
        .bind(business)
        .bind(plan.id)
        .bind(seats)
        .bind(plan.price_per_seat_cents)
        .bind(plan.annual_price_per_seat_cents)
        .bind(variant)
        .execute(&pool).await.map_err(|_|Code::INTERNAL_SERVER_ERROR)?;
    Ok(url.into())
}

fn verified(secret: &str, h: &HeaderMap, body: &[u8], now: i64) -> bool {
    let header = |name: &str| h.get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
    let stamp = header("webhook-timestamp");
    let id = header("webhook-id");
    if id.is_empty() || !stamp.parse::<i64>().is_ok_and(|t| t.abs_diff(now) <= 300) {
        return false;
    }
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(format!("{id}.{stamp}.").as_bytes());
    mac.update(body);
    header("webhook-signature")
        .split_whitespace()
        .filter_map(|s| STANDARD.decode(s.strip_prefix("v1,")?).ok())
        .any(|signature| mac.clone().verify_slice(&signature).is_ok())
}

async fn webhook(
    State((_, pool)): State<Billing>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Code, Code> {
    if !verified(
        &setting("WHOP_WEBHOOK_SECRET")?,
        &headers,
        &body,
        Utc::now().timestamp(),
    ) {
        return Err(Code::UNAUTHORIZED);
    }
    let event: Value = serde_json::from_slice(&body).map_err(|_| Code::BAD_REQUEST)?;
    if event["account_id"] != setting("WHOP_ACCOUNT_ID")? {
        return Err(Code::FORBIDDEN);
    }
    if event["type"] == "membership.updated" {
        apply(&pool, &event["data"])
            .await
            .map_err(|_| Code::INTERNAL_SERVER_ERROR)?;
    }
    Ok(Code::NO_CONTENT)
}

fn timestamp(value: &Value) -> Option<chrono::NaiveDateTime> {
    Some(
        DateTime::parse_from_rfc3339(value.as_str()?)
            .ok()?
            .naive_utc(),
    )
}

async fn apply(pool: &MySqlPool, m: &Value) -> sqlx::Result<()> {
    let Some(token) = m["metadata"]["checkout_token"].as_str() else {
        return Ok(());
    };
    let (Some(id), Some(variant), Some(updated)) = (
        m["id"].as_str(),
        m["variant_id"].as_str(),
        timestamp(&m["updated_at"]),
    ) else {
        return Err(sqlx::Error::RowNotFound);
    };
    let status = match m["status"].as_str() {
        Some("active") => "active",
        Some("past_due" | "unresolved") => "past_due",
        Some("canceled") => "cancelled",
        Some("expired") => "expired",
        _ => return Ok(()),
    };
    let mut tx = pool.begin().await?;
    let Some(row) = sqlx::query("SELECT business_id,plan_id,seats,monthly_cents,annual_cents FROM whop_checkouts WHERE token=? AND ((membership_id IS NULL AND variant_id=?) OR membership_id=?) AND (last_update IS NULL OR last_update<?) FOR UPDATE")
        .bind(token)
        .bind(variant)
        .bind(id)
        .bind(updated)
        .fetch_optional(&mut *tx).await? else { return Ok(()); };
    let business: i64 = row.try_get("business_id")?;
    let terminal = matches!(status, "cancelled" | "expired");
    let bound = sqlx::query_scalar::<_, Option<String>>(
        "SELECT whop_membership_id FROM subscriptions WHERE business_id=? FOR UPDATE",
    )
    .bind(business)
    .fetch_optional(&mut *tx)
    .await?
    .flatten()
    .filter(|s| !s.is_empty());
    if bound.as_deref().is_some_and(|s| s != id) {
        return Err(sqlx::Error::Protocol("membership conflict".into()));
    }
    if bound.is_some() || status == "active" {
        let end = timestamp(&m["current_period_end"]);
        sqlx::query("INSERT INTO subscriptions(business_id,plan_id,seat_count,price_per_seat_cents,annual_price_per_seat_cents,status,current_period_ends_at,next_billing_date,whop_membership_id,whop_user_id)
            VALUES(?,?,?,?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE
            plan_id=VALUES(plan_id), price_per_seat_cents=VALUES(price_per_seat_cents),
            annual_price_per_seat_cents=VALUES(annual_price_per_seat_cents),
            status=VALUES(status), trial_ends_at=NULL, current_period_ends_at=VALUES(current_period_ends_at),
            next_billing_date=VALUES(next_billing_date), whop_membership_id=VALUES(whop_membership_id),
            whop_user_id=VALUES(whop_user_id)")
        .bind(business)
        .bind(row.try_get::<i64,_>("plan_id")?)
        .bind(row.try_get::<i32,_>("seats")?)
        .bind(row.try_get::<i32,_>("monthly_cents")?)
        .bind(row.try_get::<i32,_>("annual_cents")?)
        .bind(status)
        .bind(end)
        .bind(end.filter(|_|!terminal && m["cancel_at_period_end"]!=true).map(|d|d.date()))
        .bind((!terminal).then_some(id))
        .bind(m["user_id"].as_str())
        .execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE whop_checkouts SET membership_id=?,last_update=? WHERE token=?")
        .bind(id)
        .bind(updated)
        .bind(token)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

#[test]
fn whop_reference_signature() {
    let mut h = HeaderMap::new();
    h.insert(
        "webhook-id",
        "msg_bQPHmO2eBnHYtWWuxAN9K3Xd".parse().unwrap(),
    );
    h.insert("webhook-timestamp", "1786381404".parse().unwrap());
    h.insert(
        "webhook-signature",
        "v1,046B11XXOpx7zrQSTM+XYW8FwYZ+NqHCuvMDAF5Wr/A="
            .parse()
            .unwrap(),
    );
    let secret = "ws_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let body =
        br#"{"id":"msg_bQPHmO2eBnHYtWWuxAN9K3Xd","type":"payment.succeeded","api_version":"v1"}"#;
    assert!(verified(secret, &h, body, 1786381404));
    assert!(!verified(secret, &h, b"{}", 1786381404));
    assert!(!verified(secret, &h, body, 1786381705));
}

#[tokio::test]
#[ignore = "requires a local fixture database with the subscriptions schema"]
async fn membership_lifecycle() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").expect("fixture URL"))
        .await?;
    for table in ["subscriptions", "whop_checkouts"] {
        let sql = format!("CREATE TEMPORARY TABLE fixture_{table} LIKE {table}");
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .execute(&pool)
            .await?;
        let sql = format!("ALTER TABLE fixture_{table} RENAME TO {table}");
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .execute(&pool)
            .await?;
    }
    sqlx::query("INSERT INTO whop_checkouts(token,business_id,plan_id,seats,monthly_cents,annual_cents,variant_id)
        VALUES ('test',42,2,13,699,499,'plan_test')")
        .execute(&pool).await?;
    let mut data = json!({
        "id":"mem_test", "variant_id":"plan_wrong", "metadata":{"checkout_token":"test"},
        "updated_at":"2026-12-01T00:00:00Z", "status":"active",
        "current_period_end":"2026-12-31T00:00:00Z"
    });
    apply(&pool, &data).await?;
    let query =
        "SELECT CAST(status AS CHAR),whop_membership_id FROM subscriptions WHERE business_id=42";
    assert!(sqlx::query(query).fetch_optional(&pool).await?.is_none());
    data["variant_id"] = json!("plan_test");
    apply(&pool, &data).await?;
    let active = data.clone();
    for (day, status, expected) in [
        (1, "active", "active"),
        (2, "past_due", "past_due"),
        (3, "canceled", "cancelled"),
    ] {
        data["updated_at"] = json!(format!("2026-12-0{day}T00:00:00Z"));
        data["status"] = json!(status);
        apply(&pool, &data).await?;
        apply(&pool, &active).await?;
        let row: (String, Option<String>) = sqlx::query_as(query).fetch_one(&pool).await?;
        assert_eq!(row.0, expected);
        assert_eq!(row.1.as_deref(), (day != 3).then_some("mem_test"));
    }
    Ok(())
}
