//! Calls the generated clients cannot make, parsed at this boundary:
//! POSTs that need an `Idempotency-Key` header (the shared transport has no
//! per-request headers yet), the CRM signed-contracts list (no Rust contract
//! is generated for `crm.sales.v1`), and the untyped bank-feed JSON.

use rtylr_api::{ApiError, Client, BUSINESS_ID_HEADER};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// A v4-shaped random key minted once per user action, so a retry of the
/// same action is recognised by the server.
pub fn idempotency_key() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut words = [0u64; 2];
    for w in &mut words {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        *w = h.finish();
    }
    let b: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    let hex: String = b
        .iter()
        .enumerate()
        .map(|(i, x)| match i {
            6 => format!("{:02x}", (x & 0x0f) | 0x40),
            8 => format!("{:02x}", (x & 0x3f) | 0x80),
            _ => format!("{x:02x}"),
        })
        .collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn error_message(body: &str) -> Option<String> {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        return ["message", "error", "detail"].iter().find_map(|k| {
            v.get(*k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
    }
    let t = body.trim();
    (!t.is_empty() && t.len() < 500).then(|| t.to_string())
}

fn status_error(status: u16, message: Option<String>) -> ApiError {
    match status {
        403 => ApiError::Forbidden(message),
        404 => ApiError::NotFound(message),
        _ => ApiError::Http { status, message },
    }
}

/// POSTs `body` with an `Idempotency-Key`. On a 401 the shared client is
/// asked to refresh the session (through an ordinary authenticated read) and
/// the request is retried once with the same key.
pub fn post_idempotent<T: DeserializeOwned>(
    c: &Client,
    path: &str,
    body: &Value,
    key: &str,
) -> Result<T, ApiError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    for attempt in 0..2 {
        let url = format!("{}{}", c.base_url(), path);
        let mut req = agent
            .post(&url)
            .header("Accept", "application/json")
            .header("Idempotency-Key", key);
        if let Some(t) = c.tokens() {
            req = req.header("Authorization", &format!("Bearer {}", t.access));
            if let Some(b) = c.pinned_business_id() {
                req = req.header(BUSINESS_ID_HEADER, &b.to_string());
            }
        }
        let mut resp = req
            .send_json(body)
            .map_err(|e| ApiError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if (200..300).contains(&status) {
            let text = if text.trim().is_empty() {
                "{}"
            } else {
                text.as_str()
            };
            return serde_json::from_str(text)
                .map_err(|e| ApiError::Decode(format!("{path}: {e}")));
        }
        if status == 401 && attempt == 0 {
            // Lets the shared transport refresh (or end) the session.
            rtylr_api::contracts::hub::user::v1::UserServiceClient(c).get_me()?;
            continue;
        }
        return Err(status_error(status, error_message(&text)));
    }
    Err(ApiError::SessionEnded)
}

pub fn send_invoice(c: &Client, id: i64, key: &str) -> Result<String, ApiError> {
    let r: Value = post_idempotent(
        c,
        &format!("/finance/invoices/v1/invoices/{id}/send"),
        &serde_json::json!({}),
        key,
    )?;
    Ok(r.get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string())
}

pub struct PaymentInput {
    pub invoice_id: i64,
    pub amount: f64,
    pub currency: String,
    pub payment_date: String,
    pub method: String,
    pub reference: String,
}

pub fn record_payment(c: &Client, p: &PaymentInput, key: &str) -> Result<(), ApiError> {
    let body = serde_json::json!({
        "invoice_id": p.invoice_id.to_string(),
        "amount": p.amount,
        "currency": p.currency,
        "payment_date": p.payment_date,
        "method": p.method,
        "reference": p.reference,
        "notes": "",
    });
    let _: Value = post_idempotent(
        c,
        &format!(
            "/finance/invoices/payments/v1/invoices/{}/payment",
            p.invoice_id
        ),
        &body,
        key,
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignedContract {
    pub id: String,
    pub plan: String,
    /// Charged per billing period.
    pub value: f64,
    pub billing: String,
    pub signed_at: String,
}

fn num(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn parse_contracts(v: &Value) -> Vec<SignedContract> {
    v.get("contracts")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|c| {
                    let value = num(c.get("value"))
                        .filter(|v| *v > 0.0)
                        .or_else(|| num(c.get("mrr")))
                        .unwrap_or(0.0);
                    let billing = match c.get("billing").and_then(Value::as_str) {
                        Some(b @ ("one_time" | "monthly" | "yearly")) => b.to_string(),
                        _ => "monthly".into(),
                    };
                    SignedContract {
                        id: text(c.get("id")),
                        plan: text(c.get("plan")),
                        value,
                        billing,
                        signed_at: text(c.get("signed_at")),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `GET /crm/sales/v1/contracts?signed=true`; `None` when CRM is absent or
/// the read fails, so the prefill hides instead of blocking invoicing.
pub fn signed_contracts(c: &Client) -> Option<Vec<SignedContract>> {
    let q = [
        ("signed", "true".to_string()),
        ("limit", "50".to_string()),
        ("offset", "0".to_string()),
    ];
    c.send_json::<Value>(
        rtylr_api::Method::Get,
        "/crm/sales/v1/contracts",
        &q,
        rtylr_api::Body::None,
    )
    .ok()
    .map(|v| parse_contracts(&v))
}

#[derive(Debug, Clone, PartialEq)]
pub struct BankTxn {
    pub id: String,
    pub matched: bool,
    pub description: String,
    pub date: String,
    pub category: String,
    pub amount: f64,
    pub currency: String,
}

/// Bank-feed rows as `/finance/bank-feeds` sends them: an array or
/// `{transactions}`, with minor units preferred over `amount`. Anything
/// else is an error, never an empty feed.
pub fn parse_bank_feed(v: &Value) -> Result<Vec<BankTxn>, ApiError> {
    let rows = v
        .as_array()
        .or_else(|| v.get("transactions").and_then(Value::as_array))
        .ok_or_else(|| ApiError::Decode("bank feed: expected a transaction list".into()))?;
    rows.iter()
        .map(|r| {
            let get = |a: &str, b: &str| r.get(a).or_else(|| r.get(b));
            let id = text(r.get("id"));
            let minor = num(get("amount_minor_units", "amountMinorUnits"));
            let amount = minor.map(|m| m / 100.0).or_else(|| num(r.get("amount")));
            let amount = amount
                .ok_or_else(|| ApiError::Decode("bank feed: a transaction has no amount".into()))?;
            let linked = |a: &str, b: &str| get(a, b).is_some_and(|v| !v.is_null());
            let matched = r
                .get("matched")
                .and_then(Value::as_bool)
                .unwrap_or_else(|| {
                    linked("matched_expense_id", "matchedExpenseId")
                        || linked("matched_invoice_id", "matchedInvoiceId")
                });
            let date = [r.get("date"), get("occurred_at", "occurredAt")]
                .into_iter()
                .map(text)
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            Ok(BankTxn {
                id,
                matched,
                description: text(r.get("description")),
                date,
                category: text(r.get("category")),
                amount,
                currency: text(r.get("currency")),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{idempotency_key, parse_bank_feed, parse_contracts};
    use serde_json::json;

    #[test]
    fn keys_are_unique_and_uuid_shaped() {
        let (a, b) = (idempotency_key(), idempotency_key());
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
    }

    #[test]
    fn bank_feed_reads_wire_rows_and_rejects_bad_shapes() {
        let v = json!({"transactions": [
            {"id": 7, "amount_minor_units": "-1250", "occurred_at": "2024-03-01", "matched_invoice_id": 3},
            {"id": "8", "amount": 4.5, "description": "Coffee", "matched_invoice_id": null}
        ]});
        let rows = parse_bank_feed(&v).unwrap();
        assert_eq!(rows[0].amount, -12.5);
        assert!(rows[0].matched);
        assert_eq!(rows[0].date, "2024-03-01");
        assert!(!rows[1].matched);
        assert!(parse_bank_feed(&json!({"rows": []})).is_err());
        assert!(parse_bank_feed(&json!([{"id": 1}])).is_err());
    }

    #[test]
    fn contracts_fall_back_to_mrr_and_monthly() {
        let v = json!({"contracts": [{"id": "5", "plan": "Pro", "mrr": "99.5", "value": "0", "billing": "weird"}]});
        let c = parse_contracts(&v);
        assert_eq!(c[0].value, 99.5);
        assert_eq!(c[0].billing, "monthly");
    }
}
