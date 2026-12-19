//! Drains the webhook delivery queue with signed, SSRF-checked HTTP requests.

use hmac::{Hmac, Mac};
use onion_platform::eventbus::{self, Event, ReadEventError};
use reqwest::redirect::Policy;
use sha2::Sha256;
use sqlx::{MySqlPool, Row};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use url::Url;

const DEFAULT_BATCH: i64 = 25;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const BASE_RETRY_SECONDS: i64 = 60;
const MAX_RETRY_SECONDS: i64 = 3600;
const ABANDONED_AFTER_SECONDS: i64 = 15 * 60;
const ERROR_SNIPPET_LIMIT: usize = 512;

pub const SIGNATURE_HEADER: &str = "X-Rtylr-Signature";
pub const EVENT_TYPE_HEADER: &str = "X-Rtylr-Event";
pub const EVENT_ID_HEADER: &str = "X-Rtylr-Event-Id";
pub const DELIVERY_ID_HEADER: &str = "X-Rtylr-Delivery-Id";

#[derive(Debug, Clone)]
struct Delivery {
    id: u64,
    business_id: i64,
    webhook_id: i64,
    event_id: u64,
    attempts: i32,
    _max_attempts: i32,
}

#[derive(Debug)]
struct AttemptFailure {
    status: i32,
    message: String,
    permanent: bool,
}

impl AttemptFailure {
    fn retryable(status: i32, message: String) -> Self {
        Self {
            status,
            message,
            permanent: false,
        }
    }

    fn permanent(status: i32, message: String) -> Self {
        Self {
            status,
            message,
            permanent: true,
        }
    }

    fn undeliverable(message: String) -> Self {
        Self::permanent(0, message)
    }
}

pub fn sign(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(body);
    format!(
        "t={timestamp},v1={}",
        hex::encode(mac.finalize().into_bytes())
    )
}

/// JSON envelope delivered to subscribers. Ids are strings so values at the
/// top of the int64 range do not lose precision on the wire.
pub fn encode_envelope(event: &Event) -> String {
    let data = if event.payload.is_empty() {
        "{}"
    } else {
        event.payload.as_str()
    };
    let occurred_at = event.occurred_at.and_utc().format("%Y-%m-%dT%H:%M:%SZ");
    format!(
        "{{\"id\":{},\"type\":{},\"subject\":{{\"type\":{},\"id\":{}}},\"occurred_at\":{},\"data\":{}}}",
        go_json_string(&event.id.to_string()),
        go_json_string(&event.event_type),
        go_json_string(&event.subject_type),
        go_json_string(&event.subject_id.to_string()),
        go_json_string(&occurred_at.to_string()),
        data,
    )
}

fn go_json_string(value: &str) -> String {
    onion_platform::booking_outbox::go_json_string(value)
}

pub fn retry_delay_seconds(attempts: i32) -> i64 {
    let mut delay = BASE_RETRY_SECONDS;
    let mut index = 1;
    while index < attempts && delay < MAX_RETRY_SECONDS {
        delay *= 2;
        index += 1;
    }
    delay.min(MAX_RETRY_SECONDS)
}

pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(address) => {
            let octets = address.octets();
            !address.is_loopback()
                && !address.is_private()
                && !address.is_unspecified()
                && !address.is_multicast()
                && !address.is_link_local()
                && !address.is_broadcast()
                && octets[0] != 0
                && octets[0] < 240
                && !(octets[0] == 100 && (64..128).contains(&octets[1]))
                && !(octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
                && !(octets[0] == 198 && (octets[1] == 18 || octets[1] == 19))
        }
        IpAddr::V6(address) => {
            if address.to_ipv4_mapped().is_some() {
                return false;
            }
            let segments = address.segments();
            (segments[0] & 0xe000) == 0x2000
                && segments[0] != 0x2002
                && !(segments[0] == 0x2001 && segments[1] == 0x0db8)
        }
    }
}

fn truncate_cause(cause: &str) -> String {
    const LIMIT: usize = 500;
    if cause.len() <= LIMIT {
        return cause.to_string();
    }
    let mut cut = LIMIT;
    while cut > 0 && !cause.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}...", &cause[..cut])
}

fn validate_destination(raw: &str) -> Result<Url, AttemptFailure> {
    let parsed = Url::parse(raw).map_err(|error| {
        AttemptFailure::undeliverable(format!("registration url is not a url: {error}"))
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AttemptFailure::undeliverable(format!(
            "registration url scheme {:?} is not http or https",
            parsed.scheme()
        )));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| AttemptFailure::undeliverable("registration url has no host".to_string()))?;
    if host.is_empty() {
        return Err(AttemptFailure::undeliverable(
            "registration url has no host".to_string(),
        ));
    }
    Ok(parsed)
}

async fn public_address(host: &str, port: u16) -> Result<SocketAddr, AttemptFailure> {
    let addresses: Vec<SocketAddr> = match tokio::net::lookup_host((host, port)).await {
        Ok(iter) => iter.collect(),
        Err(error) => return Err(AttemptFailure::retryable(0, format!("sending: {error}"))),
    };
    if addresses.is_empty() {
        return Err(AttemptFailure::retryable(
            0,
            format!("sending: unresolved address {host:?}"),
        ));
    }
    match addresses
        .into_iter()
        .find(|address| is_public_ip(address.ip()))
    {
        Some(address) => Ok(address),
        None => Err(AttemptFailure::undeliverable(format!(
            "destination is not reachable from this platform: refusing to connect to internal address {host}"
        ))),
    }
}

async fn attempt(pool: &MySqlPool, delivery: &Delivery) -> Result<i32, AttemptFailure> {
    let registration = sqlx::query(
        "SELECT id, url, secret, is_active FROM hub_webhooks \
         WHERE id = ? AND business_id = ?",
    )
    .bind(delivery.webhook_id)
    .bind(delivery.business_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| AttemptFailure::retryable(0, format!("loading registration: {error}")))?;
    let Some(registration) = registration else {
        return Err(AttemptFailure::undeliverable(format!(
            "registration {} is not in business {}",
            delivery.webhook_id, delivery.business_id
        )));
    };
    let url: String = registration
        .try_get("url")
        .map_err(|error| AttemptFailure::retryable(0, format!("loading registration: {error}")))?;
    let secret: String = registration
        .try_get("secret")
        .map_err(|error| AttemptFailure::retryable(0, format!("loading registration: {error}")))?;
    let active: bool = registration
        .try_get::<Option<bool>, _>("is_active")
        .map_err(|error| AttemptFailure::retryable(0, format!("loading registration: {error}")))?
        .unwrap_or(false);
    if !active {
        return Err(AttemptFailure::undeliverable(format!(
            "registration {} is not active",
            delivery.webhook_id
        )));
    }
    if secret.is_empty() {
        return Err(AttemptFailure::undeliverable(format!(
            "registration {} has no signing secret",
            delivery.webhook_id
        )));
    }
    let parsed = validate_destination(&url)?;

    let fact = match eventbus::get_event(pool, delivery.event_id, delivery.business_id).await {
        Ok(event) => event,
        Err(ReadEventError::NotFound) => {
            return Err(AttemptFailure::undeliverable(format!(
                "event {} is not in business {}",
                delivery.event_id, delivery.business_id
            )))
        }
        Err(ReadEventError::Storage(error)) => {
            return Err(AttemptFailure::retryable(
                0,
                format!("loading event: {error}"),
            ))
        }
    };
    let body = encode_envelope(&fact);
    let host = parsed
        .host_str()
        .unwrap_or_default()
        .trim_matches(['[', ']'])
        .to_string();
    let port = parsed
        .port_or_known_default()
        .ok_or_else(|| AttemptFailure::undeliverable("registration url has no port".to_string()))?;
    let address = public_address(&host, port).await?;

    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .resolve(&host, address)
        .connect_timeout(Duration::from_secs(5))
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|error| {
            AttemptFailure::retryable(0, format!("building webhook client: {error}"))
        })?;
    let timestamp = chrono::Utc::now().timestamp();
    let request = client
        .post(parsed)
        .header("Content-Type", "application/json")
        .header("User-Agent", "rtylr-webhooks/1")
        .header(EVENT_TYPE_HEADER, &fact.event_type)
        .header(EVENT_ID_HEADER, fact.id.to_string())
        .header(DELIVERY_ID_HEADER, delivery.id.to_string())
        .header(SIGNATURE_HEADER, sign(&secret, timestamp, body.as_bytes()))
        .body(body);
    let mut response = request.send().await.map_err(|error| {
        let message = error.to_string();
        if message.contains("refusing to connect to internal address")
            || message.contains("refusing unresolved address")
            || message.contains("refusing unparseable address")
            || message.contains("redirects are not followed")
        {
            AttemptFailure::undeliverable(format!(
                "destination is not reachable from this platform: {message}"
            ))
        } else {
            AttemptFailure::retryable(0, format!("sending: {message}"))
        }
    })?;
    let status = response.status();
    let mut snippet = Vec::new();
    while snippet.len() < ERROR_SNIPPET_LIMIT {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                let take = (ERROR_SNIPPET_LIMIT - snippet.len()).min(chunk.len());
                snippet.extend_from_slice(&chunk[..take]);
                if snippet.len() >= ERROR_SNIPPET_LIMIT {
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }
    let snippet = String::from_utf8_lossy(&snippet).to_string();
    if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
        return Err(AttemptFailure::undeliverable(
            "destination is not reachable from this platform: redirects are not followed"
                .to_string(),
        ));
    }
    if !status.is_success() {
        return Err(AttemptFailure::retryable(
            i32::from(status.as_u16()),
            format!("endpoint answered {}: {snippet}", status.as_u16()),
        ));
    }
    Ok(i32::from(status.as_u16()))
}

async fn mark_delivered(pool: &MySqlPool, id: u64, status: i32) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE webhook_deliveries \
         SET status = 'delivered', delivered_at = NOW(), response_status = ?, \
             last_error = NULL, updated_at = NOW() \
         WHERE id = ?",
    )
    .bind((status > 0).then_some(status as i16))
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn record_triggered(pool: &MySqlPool, webhook_id: i64, business_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE hub_webhooks SET last_triggered_at = NOW() \
         WHERE id = ? AND business_id = ?",
    )
    .bind(webhook_id)
    .bind(business_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_failed(
    pool: &MySqlPool,
    id: u64,
    retry_after_seconds: i64,
    status: i32,
    cause: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE webhook_deliveries \
         SET status = IF(attempts >= max_attempts, 'dead', 'failed'), \
             next_attempt_at = DATE_ADD(NOW(), INTERVAL ? SECOND), \
             response_status = ?, last_error = ?, updated_at = NOW() \
         WHERE id = ?",
    )
    .bind(retry_after_seconds)
    .bind((status > 0).then_some(status as i16))
    .bind((!cause.is_empty()).then(|| truncate_cause(cause)))
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_dead(pool: &MySqlPool, id: u64, cause: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE webhook_deliveries \
         SET status = 'dead', last_error = ?, updated_at = NOW() \
         WHERE id = ?",
    )
    .bind((!cause.is_empty()).then(|| truncate_cause(cause)))
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn recover_abandoned(pool: &MySqlPool) -> sqlx::Result<u64> {
    let rows = sqlx::query(
        "UPDATE webhook_deliveries \
         SET status = IF(attempts >= max_attempts, 'dead', 'failed'), \
             next_attempt_at = NOW(), \
             last_error = 'delivery was abandoned in flight and has been requeued', \
             updated_at = NOW() \
         WHERE status = 'delivering' \
           AND updated_at < DATE_SUB(NOW(), INTERVAL ? SECOND)",
    )
    .bind(ABANDONED_AFTER_SECONDS)
    .execute(pool)
    .await?;
    Ok(rows.rows_affected())
}

async fn list_due(pool: &MySqlPool, limit: i64) -> sqlx::Result<Vec<Delivery>> {
    let rows = sqlx::query(
        "SELECT id, business_id, webhook_id, event_id, attempts, max_attempts \
         FROM webhook_deliveries \
         WHERE status IN ('pending', 'failed') AND next_attempt_at <= NOW() \
         ORDER BY next_attempt_at ASC, id ASC LIMIT ?",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut deliveries = Vec::with_capacity(rows.len());
    for row in rows {
        deliveries.push(Delivery {
            id: row.try_get::<u64, _>(0)?,
            business_id: row.try_get::<i64, _>(1)?,
            webhook_id: row.try_get::<i64, _>(2)?,
            event_id: row.try_get::<u64, _>(3)?,
            attempts: i32::from(row.try_get::<u8, _>(4)?),
            _max_attempts: i32::from(row.try_get::<u8, _>(5)?),
        });
    }
    Ok(deliveries)
}

async fn claim(pool: &MySqlPool, id: u64) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE webhook_deliveries \
         SET status = 'delivering', attempts = attempts + 1, updated_at = NOW() \
         WHERE id = ? AND status IN ('pending', 'failed')",
    )
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected()
        == 1)
}

async fn deliver(pool: &MySqlPool, delivery: &Delivery) {
    match attempt(pool, delivery).await {
        Ok(status) => {
            if let Err(error) = mark_delivered(pool, delivery.id, status).await {
                eprintln!(
                    "webhooks: delivered but could not be marked delivery_id={}: {error}",
                    delivery.id
                );
            }
            if let Err(error) =
                record_triggered(pool, delivery.webhook_id, delivery.business_id).await
            {
                eprintln!(
                    "webhooks: could not record last_triggered_at webhook_id={}: {error}",
                    delivery.webhook_id
                );
            }
        }
        Err(failure) => {
            eprintln!(
                "webhooks: delivery failed delivery_id={} webhook_id={}: {}",
                delivery.id, delivery.webhook_id, failure.message
            );
            if failure.permanent {
                if let Err(error) = mark_dead(pool, delivery.id, &failure.message).await {
                    eprintln!(
                        "webhooks: could not dead-letter delivery delivery_id={}: {error}",
                        delivery.id
                    );
                }
                return;
            }
            if let Err(error) = mark_failed(
                pool,
                delivery.id,
                retry_delay_seconds(delivery.attempts),
                failure.status,
                &failure.message,
            )
            .await
            {
                eprintln!(
                    "webhooks: could not reschedule delivery delivery_id={}: {error}",
                    delivery.id
                );
            }
        }
    }
}

/// Sends one batch of due deliveries. Each delivery is claimed and sent on its
/// own, and a failure is recorded against that row rather than aborting the pass.
pub async fn process_due(pool: &MySqlPool) -> Result<(), String> {
    match recover_abandoned(pool).await {
        Ok(recovered) => {
            if recovered > 0 {
                eprintln!("webhooks: requeued {recovered} abandoned deliveries");
            }
        }
        Err(error) => eprintln!("webhooks: could not recover abandoned deliveries: {error}"),
    }
    let deliveries = list_due(pool, DEFAULT_BATCH)
        .await
        .map_err(|error| format!("listing due webhook deliveries: {error}"))?;
    for delivery in deliveries {
        match claim(pool, delivery.id).await {
            Ok(true) => {}
            Ok(false) => continue,
            Err(error) => {
                eprintln!(
                    "webhooks: failed to claim delivery delivery_id={}: {error}",
                    delivery.id
                );
                continue;
            }
        }
        deliver(pool, &delivery).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn retry_delay_doubles_from_a_minute_and_caps_at_an_hour() {
        assert_eq!(retry_delay_seconds(0), 60);
        assert_eq!(retry_delay_seconds(1), 60);
        assert_eq!(retry_delay_seconds(2), 120);
        assert_eq!(retry_delay_seconds(3), 240);
        assert_eq!(retry_delay_seconds(10), 3600);
    }

    #[test]
    fn internal_destinations_are_rejected() {
        for raw in [
            "127.0.0.1",
            "169.254.169.254",
            "10.1.2.3",
            "172.16.2.2",
            "192.168.2.3",
            "100.64.1.1",
            "192.0.0.8",
            "198.18.0.1",
            "240.0.0.1",
            "::1",
            "::",
            "2001:db8::1",
        ] {
            assert!(
                !is_public_ip(raw.parse().unwrap()),
                "{raw} should be internal"
            );
        }
        assert!(is_public_ip("8.8.8.8".parse().unwrap()));
        assert!(is_public_ip("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn envelope_carries_string_ids_and_the_raw_payload() {
        let event = Event {
            id: 883020,
            business_id: 883001,
            event_type: "order_created".into(),
            subject_type: "order".into(),
            subject_id: 501,
            occurred_at: NaiveDate::from_ymd_opt(2026, 10, 4)
                .unwrap()
                .and_hms_opt(8, 0, 0)
                .unwrap(),
            payload: r#"{"order_id":501}"#.into(),
            dedupe_key: String::new(),
        };
        let body = encode_envelope(&event);
        let received: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(received["id"], "883020");
        assert_eq!(received["type"], "order_created");
        assert_eq!(received["subject"]["type"], "order");
        assert_eq!(received["subject"]["id"], "501");
        assert_eq!(received["data"]["order_id"], 501);
        assert_eq!(received["occurred_at"], "2026-10-04T08:00:00Z");
    }

    #[test]
    fn signature_is_shaped_t_timestamp_v1_hmac() {
        let header = sign("whsec_test", 1_700_000_000, b"{}");
        assert!(header.starts_with("t=1700000000,v1="));
        assert_eq!(header.len(), "t=1700000000,v1=".len() + 64);
    }

    #[test]
    fn causes_are_truncated_on_a_character_boundary() {
        let short = "a".repeat(500);
        assert_eq!(truncate_cause(&short), short);
        let long = format!("{}é", "a".repeat(499));
        let cut = truncate_cause(&long);
        assert_eq!(cut.len(), 499 + 3);
        assert!(cut.ends_with("..."));
    }
}
