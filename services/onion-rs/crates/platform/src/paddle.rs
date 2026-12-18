//! Minimal Paddle Billing client for POS payments and webhook verification.

use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use ring::constant_time;
use serde::Deserialize;
use serde_json::Value;

const PADDLE_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_PADDLE_RESPONSE_BODY_BYTES: usize = 1 << 20;
const WEBHOOK_SIGNATURE_TOLERANCE: Duration = Duration::from_secs(5 * 60);

pub struct PosPaymentRequest<'a> {
    pub owner_id: i64,
    pub order_id: i64,
    pub amount_minor: i64,
    pub currency: &'a str,
    pub customer_email: &'a str,
    pub description: &'a str,
    pub idempotency_key: &'a str,
}

#[derive(Debug, Clone, Default)]
pub struct PosPaymentResult {
    pub transaction_id: String,
    pub checkout_url: String,
}

pub struct WebhookEvent {
    pub event_id: String,
    pub event_type: String,
    pub occurred_at: DateTime<Utc>,
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct SubscriptionData {
    pub id: String,
    pub status: String,
    pub customer_id: String,
    pub custom_data: std::collections::BTreeMap<String, String>,
}

fn api_key() -> String {
    std::env::var("PADDLE_API_KEY").unwrap_or_default()
}

fn webhook_secret() -> String {
    std::env::var("PADDLE_WEBHOOK_SECRET").unwrap_or_default()
}

fn is_paddle_sandbox() -> bool {
    std::env::var("PADDLE_SANDBOX")
        .map(|value| value == "true")
        .unwrap_or(false)
}

pub fn is_paddle_configured() -> bool {
    !api_key().is_empty()
}

fn paddle_base_url() -> &'static str {
    if is_paddle_sandbox() {
        "https://sandbox-api.paddle.com"
    } else {
        "https://api.paddle.com"
    }
}

#[derive(Deserialize)]
struct TransactionResponse {
    #[serde(default)]
    data: Option<TransactionData>,
    #[serde(default)]
    error: Option<TransactionError>,
}

#[derive(Deserialize, Default)]
struct TransactionData {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    checkout: Option<Checkout>,
}

#[derive(Deserialize, Default)]
struct Checkout {
    #[serde(default)]
    url: Option<String>,
}

#[derive(Deserialize, Default)]
struct TransactionError {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    detail: Option<String>,
}

async fn read_response_body(mut response: reqwest::Response) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        if body.len() + chunk.len() > MAX_PADDLE_RESPONSE_BODY_BYTES {
            return Err("paddle response body too large".to_string());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub async fn create_pos_transaction(
    request: &PosPaymentRequest<'_>,
) -> Result<PosPaymentResult, String> {
    if !is_paddle_configured() {
        return Err("paddle not configured".to_string());
    }
    if request.idempotency_key.is_empty() {
        return Err("paddle idempotency key is required".to_string());
    }

    let body = serde_json::json!({
        "collection_mode": "automatic",
        "customer_email": request.customer_email,
        "custom_data": {
            "owner_id": request.owner_id.to_string(),
            "order_id": request.order_id.to_string(),
        },
        "items": [{
            "quantity": 1,
            "price": {
                "description": request.description,
                "unit_price": {
                    "amount": request.amount_minor.to_string(),
                    "currency_code": request.currency.to_uppercase(),
                },
            },
        }],
    });
    let raw = serde_json::to_vec(&body).map_err(|error| error.to_string())?;

    let client = reqwest::Client::builder()
        .timeout(PADDLE_REQUEST_TIMEOUT)
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .post(format!("{}/transactions", paddle_base_url()))
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", api_key()))
        .header("Paddle-Idempotency-Key", request.idempotency_key)
        .body(raw)
        .send()
        .await
        .map_err(|error| error.to_string())?;

    let status = response.status();
    let response_body = read_response_body(response).await?;
    if status.as_u16() != 201 && status.as_u16() != 200 {
        return Err(format!("paddle API returned {status}"));
    }
    let parsed: TransactionResponse =
        serde_json::from_slice(&response_body).map_err(|error| error.to_string())?;
    if let Some(error) = parsed.error {
        return Err(format!(
            "paddle error {}: {}",
            error.code.unwrap_or_default(),
            error.detail.unwrap_or_default()
        ));
    }
    let data = parsed.data.unwrap_or_default();
    Ok(PosPaymentResult {
        transaction_id: data.id.unwrap_or_default(),
        checkout_url: data
            .checkout
            .and_then(|checkout| checkout.url)
            .unwrap_or_default(),
    })
}

pub fn verify_webhook_signature(raw_body: &[u8], signature_header: &str) -> Result<(), String> {
    let secret = webhook_secret();
    if secret.is_empty() {
        let insecure = std::env::var("PADDLE_ALLOW_INSECURE_WEBHOOKS")
            .map(|value| value == "1")
            .unwrap_or(false);
        if insecure && !crate::config::is_production() {
            return Ok(());
        }
        return Err("PADDLE_WEBHOOK_SECRET is required to verify webhook signatures".to_string());
    }

    let mut timestamp = "";
    let mut digest = "";
    for part in signature_header.split(';') {
        if let Some(value) = part.strip_prefix("ts=") {
            timestamp = value;
        }
        if let Some(value) = part.strip_prefix("h1=") {
            digest = value;
        }
    }
    if timestamp.is_empty() || digest.is_empty() {
        return Err("invalid Paddle-Signature header format".to_string());
    }
    let signed_at: i64 = timestamp
        .parse()
        .map_err(|_| "invalid Paddle-Signature timestamp".to_string())?;

    let now_ms = Utc::now().timestamp_millis();
    let delta_ms = i128::from(now_ms) - i128::from(signed_at) * 1000;
    let tolerance_ms = WEBHOOK_SIGNATURE_TOLERANCE.as_millis() as i128;
    if delta_ms > tolerance_ms || delta_ms < -tolerance_ms {
        return Err("Paddle-Signature timestamp outside tolerance".to_string());
    }

    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes());
    let mut context = ring::hmac::Context::with_key(&key);
    context.update(timestamp.as_bytes());
    context.update(b":");
    context.update(raw_body);
    let tag = context.sign();
    let expected = hex::encode(tag.as_ref());
    if constant_time::verify_slices_are_equal(expected.as_bytes(), digest.as_bytes()).is_err() {
        return Err("webhook signature mismatch".to_string());
    }
    Ok(())
}

fn zero_time() -> DateTime<Utc> {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .expect("valid zero timestamp")
        .and_utc()
}

fn parse_timestamp(value: &Value) -> Result<DateTime<Utc>, String> {
    match value {
        Value::Null => Ok(zero_time()),
        Value::String(raw) => DateTime::parse_from_rfc3339(raw)
            .map(|time| time.with_timezone(&Utc))
            .map_err(|error| error.to_string()),
        _ => Err("invalid timestamp".to_string()),
    }
}

fn optional_string_field(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<String, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(format!("invalid string field {key}")),
    }
}

pub fn parse_webhook_event(raw_body: &[u8]) -> Result<WebhookEvent, String> {
    let value: Value = serde_json::from_slice(raw_body).map_err(|error| error.to_string())?;
    match value {
        Value::Null => Ok(WebhookEvent {
            event_id: String::new(),
            event_type: String::new(),
            occurred_at: zero_time(),
            data: None,
        }),
        Value::Object(object) => {
            let occurred_at = match object.get("occurred_at") {
                None => zero_time(),
                Some(value) => parse_timestamp(value)?,
            };
            Ok(WebhookEvent {
                event_id: optional_string_field(&object, "event_id")?,
                event_type: optional_string_field(&object, "event_type")?,
                occurred_at,
                data: object.get("data").cloned(),
            })
        }
        _ => Err("invalid webhook event".to_string()),
    }
}

pub fn parse_transaction_id(data: Option<&Value>) -> Result<String, String> {
    match data {
        None => Err("unexpected end of JSON input".to_string()),
        Some(Value::Null) => Ok(String::new()),
        Some(Value::Object(object)) => optional_string_field(object, "id"),
        Some(_) => Err("invalid transaction data".to_string()),
    }
}

fn parse_int_field(object: &serde_json::Map<String, Value>, key: &str) -> Result<(), String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(()),
        Some(Value::Number(number)) if number.is_i64() || number.is_u64() => Ok(()),
        Some(_) => Err(format!("invalid integer field {key}")),
    }
}

pub fn parse_subscription_data(data: Option<&Value>) -> Result<SubscriptionData, String> {
    let Some(data) = data else {
        return Err("unexpected end of JSON input".to_string());
    };
    let object = match data {
        Value::Null => return Ok(SubscriptionData::default()),
        Value::Object(object) => object,
        _ => return Err("invalid subscription data".to_string()),
    };
    let id = optional_string_field(object, "id")?;
    let status = optional_string_field(object, "status")?;
    let customer_id = optional_string_field(object, "customer_id")?;

    let mut custom_data = std::collections::BTreeMap::new();
    match object.get("custom_data") {
        None | Some(Value::Null) => {}
        Some(Value::Object(values)) => {
            for (key, value) in values {
                match value {
                    Value::Null => {
                        custom_data.insert(key.clone(), String::new());
                    }
                    Value::String(text) => {
                        custom_data.insert(key.clone(), text.clone());
                    }
                    _ => return Err("invalid custom_data value".to_string()),
                }
            }
        }
        Some(_) => return Err("invalid custom_data".to_string()),
    }

    match object.get("items") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            for item in items {
                let item = match item {
                    Value::Null => continue,
                    Value::Object(item) => item,
                    _ => return Err("invalid subscription item".to_string()),
                };
                match item.get("price") {
                    None | Some(Value::Null) => {}
                    Some(Value::Object(price)) => {
                        optional_string_field(price, "id")?;
                        optional_string_field(price, "product_id")?;
                    }
                    Some(_) => return Err("invalid subscription price".to_string()),
                }
                optional_string_field(item, "status")?;
                parse_int_field(item, "quantity")?;
            }
        }
        Some(_) => return Err("invalid subscription items".to_string()),
    }

    match object.get("current_billing_period") {
        None | Some(Value::Null) => {}
        Some(Value::Object(period)) => {
            if let Some(ends_at) = period.get("ends_at") {
                parse_timestamp(ends_at)?;
            }
        }
        Some(_) => return Err("invalid current_billing_period".to_string()),
    }

    Ok(SubscriptionData {
        id,
        status,
        customer_id,
        custom_data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_webhook_event_keeps_null_and_missing_data_distinct() {
        let missing = parse_webhook_event(br#"{"event_type":"x"}"#).unwrap();
        assert!(missing.data.is_none());
        let null = parse_webhook_event(br#"{"event_type":"x","data":null}"#).unwrap();
        assert_eq!(null.data, Some(Value::Null));
        assert!(parse_transaction_id(missing.data.as_ref()).is_err());
        assert_eq!(parse_transaction_id(null.data.as_ref()).unwrap(), "");
    }
}
