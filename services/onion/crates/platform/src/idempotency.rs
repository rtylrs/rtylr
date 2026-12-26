use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use flate2::read::{GzDecoder, ZlibDecoder};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::auth::AuthUser;
use crate::backplane::Backplane;

pub const IDEMPOTENCY_HEADER: &str = "Idempotency-Key";
pub const IDEMPOTENCY_TTL: Duration = Duration::from_secs(30 * 60);
/// Mirrors legacy idempotencyClaimTTL = 2 * RequestTimeout. Required by parity tests:
/// the lease must exceed the request deadline so only crashed holders expire.
pub const IDEMPOTENCY_CLAIM_TTL: Duration = Duration::from_secs(60);
pub const IDEMPOTENCY_RETRY_AFTER_SECONDS: u32 = 2;
pub const IDEMPOTENCY_MAX_LEN: usize = 128;
pub const IDEMPOTENCY_MAX_STORED_BODY_BYTES: usize = 256 << 10;
pub const IDEMPOTENCY_MAX_FINGERPRINT_BODY: usize = 4 << 20;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct IdempotencyRecord {
    #[serde(default)]
    status: u16,
    #[serde(default)]
    headers: Option<BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    claim: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    fingerprint: String,
}

impl IdempotencyRecord {
    fn body_bytes(&self) -> Vec<u8> {
        let Some(body) = &self.body else {
            return Vec::new();
        };
        BASE64.decode(body).unwrap_or_default()
    }
}

struct LocalStore {
    entries: Mutex<HashMap<String, (Instant, Vec<u8>)>>,
}

impl Default for LocalStore {
    fn default() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }
}

impl LocalStore {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let (expires, value) = entries.get(key)?;
        if *expires <= Instant::now() {
            entries.remove(key);
            return None;
        }
        Some(value.clone())
    }

    fn put(&self, key: &str, value: Vec<u8>, ttl: Duration) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() >= 100_000 {
            let now = Instant::now();
            entries.retain(|_, (expires, _)| *expires > now);
            if entries.len() >= 100_000 {
                entries.clear();
            }
        }
        entries.insert(key.to_string(), (Instant::now() + ttl, value));
    }
}

pub struct IdempotencyState {
    redis: Option<Arc<Backplane>>,
    local: LocalStore,
    reservations: Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>,
}

impl IdempotencyState {
    pub fn new(redis: Option<Arc<Backplane>>) -> Self {
        Self {
            redis,
            local: LocalStore::default(),
            reservations: Mutex::new(HashMap::new()),
        }
    }

    fn reservation(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut reservations = self.reservations.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = reservations.get(key).and_then(Weak::upgrade) {
            return existing;
        }
        if reservations.len() >= 10_000 {
            reservations.retain(|_, weak| weak.strong_count() > 0);
        }
        let reservation = Arc::new(tokio::sync::Mutex::new(()));
        reservations.insert(key.to_string(), Arc::downgrade(&reservation));
        reservation
    }
}

pub fn required_idempotency_key(path: &str) -> bool {
    let path = path.strip_suffix('/').unwrap_or(path);
    match path {
        "/pos/orders/payment"
        | "/pos/stock/v1/transfer"
        | "/finance/invoices/payment"
        | "/erp/stock-transfer/v1/stock-transfers" => true,
        _ => {
            (path.starts_with("/pos/orders/") && path.ends_with("/payment"))
                || (path.starts_with("/finance/invoices/payments/v1/invoices/")
                    && path.ends_with("/payment"))
                || (path.starts_with("/finance/invoices/v1/invoices/") && path.ends_with("/send"))
                || (path.starts_with("/erp/stock-transfer/v1/stock-transfers/")
                    && path.ends_with("/status"))
        }
    }
}

fn request_peer(request: &Request) -> Option<SocketAddr> {
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| *address)
}

fn anonymous_principal(request: &Request) -> String {
    match request_peer(request) {
        Some(address) => address.ip().to_string(),
        None => "anonymous".to_string(),
    }
}

fn build_idempotency_key(request: &Request, key: &str) -> String {
    let principal = if let Some(user) = request.extensions().get::<AuthUser>() {
        format!("b{}:u{}", user.business_id, user.user_id)
    } else {
        format!("anon:{}", anonymous_principal(request))
    };
    format!("idem:{principal}:{key}")
}

fn fingerprint_conflict(stored: &str, incoming: &str) -> bool {
    !stored.is_empty() && !incoming.is_empty() && stored != incoming
}

fn fingerprint_request(
    method: &Method,
    path: &str,
    query: &str,
    content_encoding: &str,
    raw: &[u8],
) -> String {
    if raw.len() > IDEMPOTENCY_MAX_FINGERPRINT_BODY {
        return String::new();
    }
    let mut digest = Sha256::new();
    for part in [method.as_str(), path, query] {
        digest.update(format!("{}:{}\0", part.len(), part).as_bytes());
    }
    let decoded = decode_request_body(content_encoding, raw).unwrap_or_else(|| raw.to_vec());
    digest.update(&decoded);
    hex::encode(digest.finalize())
}

fn decode_request_body(content_encoding: &str, raw: &[u8]) -> Option<Vec<u8>> {
    if raw.is_empty() {
        return Some(Vec::new());
    }
    let encoding = content_encoding.trim().to_ascii_lowercase();
    let mut output = Vec::new();
    match encoding.as_str() {
        "gzip" | "x-gzip" => {
            let mut decoder = GzDecoder::new(raw).take(IDEMPOTENCY_MAX_FINGERPRINT_BODY as u64);
            decoder.read_to_end(&mut output).ok()?;
        }
        "deflate" => {
            let mut decoder = ZlibDecoder::new(raw).take(IDEMPOTENCY_MAX_FINGERPRINT_BODY as u64);
            decoder.read_to_end(&mut output).ok()?;
        }
        _ => return None,
    }
    Some(output)
}

async fn collect_body(body: Body) -> Vec<u8> {
    let mut stream = body.into_data_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else {
            break;
        };
        bytes.extend_from_slice(&chunk);
    }
    bytes
}

async fn prepare_request(request: Request) -> (Request, String) {
    let (parts, body) = request.into_parts();
    let raw = collect_body(body).await;
    let content_encoding = parts
        .headers
        .get(header::CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let fingerprint = fingerprint_request(
        &parts.method,
        parts.uri.path(),
        parts.uri.query().unwrap_or(""),
        content_encoding,
        &raw,
    );
    let request = Request::from_parts(parts, Body::from(raw));
    (request, fingerprint)
}

fn new_claim(fingerprint: &str) -> Result<(Vec<u8>, String), String> {
    let mut token = [0u8; 16];
    getrandom::fill(&mut token).map_err(|error| error.to_string())?;
    let claim = hex::encode(token);
    let record = IdempotencyRecord {
        status: 0,
        headers: None,
        body: None,
        claim: claim.clone(),
        fingerprint: fingerprint.to_string(),
    };
    let payload = serde_json::to_vec(&record).map_err(|error| error.to_string())?;
    Ok((payload, claim))
}

fn record_from_response(
    status: u16,
    headers: &axum::http::HeaderMap,
    body: &[u8],
    fingerprint: &str,
) -> IdempotencyRecord {
    let mut stored_headers = BTreeMap::new();
    let content_types: Vec<String> = headers
        .get_all(header::CONTENT_TYPE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .map(str::to_string)
        .collect();
    if !content_types.is_empty() {
        stored_headers.insert("Content-Type".to_string(), content_types);
    }
    let body = if body.len() > IDEMPOTENCY_MAX_STORED_BODY_BYTES {
        None
    } else if body.is_empty() {
        None
    } else {
        Some(BASE64.encode(body))
    };
    IdempotencyRecord {
        status,
        headers: Some(stored_headers),
        body,
        claim: String::new(),
        fingerprint: fingerprint.to_string(),
    }
}

fn replay_response(record: IdempotencyRecord) -> Response {
    let status = StatusCode::from_u16(record.status).unwrap_or(StatusCode::OK);
    let mut headers = axum::http::HeaderMap::new();
    if let Some(stored) = &record.headers {
        for (name, values) in stored {
            let Ok(name) = HeaderName::from_bytes(name.as_bytes()) else {
                continue;
            };
            for value in values {
                if let Ok(value) = HeaderValue::from_str(value) {
                    headers.insert(name.clone(), value);
                }
            }
        }
    }
    headers.insert(
        HeaderName::from_static("idempotent-replayed"),
        HeaderValue::from_static("true"),
    );
    let mut response = Response::new(Body::from(record.body_bytes()));
    *response.status_mut() = status;
    *response.headers_mut() = headers;
    response
}

fn raw_json_error(status: StatusCode, body: &'static str, retry_after: Option<u32>) -> Response {
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    if let Some(seconds) = retry_after {
        if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
            response.headers_mut().insert("retry-after", value);
        }
    }
    response
}

fn missing_required_key() -> Response {
    raw_json_error(
        StatusCode::PRECONDITION_REQUIRED,
        r#"{"error":"Idempotency-Key is required for this operation"}"#,
        None,
    )
}

fn key_too_long() -> Response {
    raw_json_error(
        StatusCode::BAD_REQUEST,
        r#"{"error":"Idempotency-Key too long (max 128 chars)"}"#,
        None,
    )
}

fn in_flight_response() -> Response {
    raw_json_error(
        StatusCode::CONFLICT,
        r#"{"error":"a request with this Idempotency-Key is still being processed"}"#,
        Some(IDEMPOTENCY_RETRY_AFTER_SECONDS),
    )
}

fn key_reuse_response() -> Response {
    raw_json_error(
        StatusCode::CONFLICT,
        r#"{"error":"this Idempotency-Key was already used with a different request"}"#,
        None,
    )
}

fn unavailable_response() -> Response {
    raw_json_error(
        StatusCode::SERVICE_UNAVAILABLE,
        r#"{"error":"idempotency is temporarily unavailable, retry shortly"}"#,
        Some(IDEMPOTENCY_RETRY_AFTER_SECONDS),
    )
}

pub async fn idempotency_middleware(
    State(state): State<Arc<IdempotencyState>>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().clone();
    if method != Method::POST && method != Method::PUT && method != Method::PATCH {
        return next.run(request).await;
    }

    let key = request
        .headers()
        .get(IDEMPOTENCY_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if key.is_empty() {
        if required_idempotency_key(request.uri().path()) {
            return missing_required_key();
        }
        return next.run(request).await;
    }
    if key.len() > IDEMPOTENCY_MAX_LEN {
        return key_too_long();
    }

    // These routes recheck current grants. Mutations handle retries with
    // their own transaction records; a refund's key is stored with the refund,
    // a website form's with its lead, so a form never depends on Redis.
    if method == Method::POST
        && request
            .extensions()
            .get::<axum::extract::MatchedPath>()
            .is_some_and(|path| {
                matches!(
                    path.as_str(),
                    "/quote"
                        | "/contact"
                        | "/pos/session/v1/sessions/{id}/close"
                        | "/pos/session/v1/sessions/{id}/bound-close"
                        | "/pos/orders/payments/v2/orders/{order_id}/payment"
                        | "/pos/orders/refunds/v1/orders/{order_id}/refund"
                        | "/pos/orders/{id}/refund/approve"
                        | "/pos/orders/{id}/refund/override"
                        | "/pos/cash/v1/legacy-links"
                        | "/pos/cash/v1/legacy-links/review"
                        | "/pos/cash/v1/legacy-links/confirm"
                        | "/pos/register-review/v1/decisions"
                )
            })
    {
        return next.run(request).await;
    }

    let cache_key = build_idempotency_key(&request, &key);
    if let Some(redis) = state.redis.clone() {
        return serve_redis(state, redis, cache_key, request, next).await;
    }
    serve_local(state, cache_key, request, next).await
}

fn cached_record_response(cached: &[u8], fingerprint: &str) -> Option<Response> {
    let record: IdempotencyRecord = serde_json::from_slice(cached).ok()?;
    if record.status >= 200 {
        if fingerprint_conflict(&record.fingerprint, fingerprint) {
            return Some(key_reuse_response());
        }
        return Some(replay_response(record));
    }
    None
}

async fn serve_local(
    state: Arc<IdempotencyState>,
    cache_key: String,
    request: Request,
    next: Next,
) -> Response {
    let reservation = state.reservation(&cache_key);
    let _guard = reservation.lock_owned().await;
    let (request, fingerprint) = prepare_request(request).await;

    if let Some(cached) = state.local.get(&cache_key) {
        if let Ok(record) = serde_json::from_slice::<IdempotencyRecord>(&cached) {
            if fingerprint_conflict(&record.fingerprint, &fingerprint) {
                return key_reuse_response();
            }
            return replay_response(record);
        }
    }

    let response = next.run(request).await;
    let status = response.status();
    if !(status.as_u16() >= 200 && status.as_u16() < 300) {
        return response;
    }
    let (parts, body) = response.into_parts();
    let bytes = collect_body(body).await;
    let record = record_from_response(parts.status.as_u16(), &parts.headers, &bytes, &fingerprint);
    if let Ok(payload) = serde_json::to_vec(&record) {
        state.local.put(&cache_key, payload, IDEMPOTENCY_TTL);
    }
    Response::from_parts(parts, Body::from(bytes))
}

async fn reserve_redis_key(
    redis: &Backplane,
    cache_key: &str,
    pending: &[u8],
) -> (bool, Option<Vec<u8>>) {
    for _ in 0..2 {
        match redis
            .set_nx_raw(cache_key, pending, IDEMPOTENCY_CLAIM_TTL)
            .await
        {
            Ok(true) => return (true, None),
            Ok(false) => {
                if let Ok(Some(cached)) = redis.get_raw(cache_key).await {
                    return (false, Some(cached));
                }
            }
            Err(_) => {}
        }
    }
    (false, None)
}

async fn release_redis_claim(redis: &Backplane, cache_key: &str, claim: &str) {
    match redis.get_raw(cache_key).await {
        Ok(Some(current)) => {
            let Ok(record) = serde_json::from_slice::<IdempotencyRecord>(&current) else {
                return;
            };
            if record.claim != claim {
                return;
            }
        }
        Ok(None) => {}
        Err(_) => {}
    }
    let _ = redis.delete_raw(cache_key).await;
}

async fn serve_redis(
    state: Arc<IdempotencyState>,
    redis: Arc<Backplane>,
    cache_key: String,
    request: Request,
    next: Next,
) -> Response {
    let (request, fingerprint) = prepare_request(request).await;
    let (pending, claim) = match new_claim(&fingerprint) {
        Ok(value) => value,
        Err(_) => return unavailable_response(),
    };
    let (reserved, cached) = reserve_redis_key(&redis, &cache_key, &pending).await;
    if !reserved {
        if let Some(cached) = cached {
            if let Some(response) = cached_record_response(&cached, &fingerprint) {
                return response;
            }
        }
        return in_flight_response();
    }

    let response = next.run(request).await;
    let status = response.status();
    if !(status.as_u16() >= 200 && status.as_u16() < 300) {
        release_redis_claim(&redis, &cache_key, &claim).await;
        return response;
    }
    let (parts, body) = response.into_parts();
    let bytes = collect_body(body).await;
    let record = record_from_response(parts.status.as_u16(), &parts.headers, &bytes, &fingerprint);
    let mut stored = false;
    if let Ok(payload) = serde_json::to_vec(&record) {
        stored = redis
            .put_raw(&cache_key, &payload, IDEMPOTENCY_TTL)
            .await
            .unwrap_or(false);
    }
    if !stored {
        release_redis_claim(&redis, &cache_key, &claim).await;
    }
    // Keep `state` alive for parity with the local path's lifetime; Redis
    // storage itself lives in the backplane.
    let _ = state;
    Response::from_parts(parts, Body::from(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn post_request(path: &str, key: Option<&str>, body: &'static str) -> Request {
        let mut builder = Request::builder().method(Method::POST).uri(path);
        if let Some(key) = key {
            builder = builder.header(IDEMPOTENCY_HEADER, key);
        }
        builder.body(Body::from(body)).unwrap()
    }

    #[test]
    fn required_routes_match_go_table() {
        for path in [
            "/pos/orders/payment",
            "/pos/orders/42/payment/",
            "/pos/stock/v1/transfer",
            "/finance/invoices/payment",
            "/finance/invoices/payments/v1/invoices/7/payment",
            "/finance/invoices/v1/invoices/7/send",
            "/erp/stock-transfer/v1/stock-transfers",
            "/erp/stock-transfer/v1/stock-transfers/5/status",
        ] {
            assert!(required_idempotency_key(path), "{path}");
        }
        for path in [
            "/pos/orders/42",
            "/finance/invoices/v1/invoices/7",
            "/erp/stock-transfer/v1/stock-transfers/5",
        ] {
            assert!(!required_idempotency_key(path), "{path}");
        }
    }

    #[test]
    fn fingerprints_include_request_and_decode_content_encoding() {
        let plain = fingerprint_request(&Method::POST, "/x", "a=1", "", b"hello");
        let same = fingerprint_request(&Method::POST, "/x", "a=1", "", b"hello");
        assert_eq!(plain, same);
        assert_ne!(
            plain,
            fingerprint_request(&Method::POST, "/y", "a=1", "", b"hello")
        );
        assert_ne!(
            plain,
            fingerprint_request(&Method::POST, "/x", "a=2", "", b"hello")
        );
        assert_ne!(
            plain,
            fingerprint_request(&Method::POST, "/x", "a=1", "", b"world")
        );
        assert_ne!(
            plain,
            fingerprint_request(&Method::GET, "/x", "a=1", "", b"hello")
        );

        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(b"hello").unwrap();
        let compressed = encoder.finish().unwrap();
        let decoded = fingerprint_request(&Method::POST, "/x", "a=1", "gzip", &compressed);
        assert_eq!(plain, decoded);
    }

    async fn run(
        state: Arc<IdempotencyState>,
        request: Request,
        count: Arc<AtomicUsize>,
    ) -> Response {
        let app = axum::Router::new()
            .fallback(move |request: Request| {
                let count = count.clone();
                async move {
                    let bytes = collect_body(request.into_body()).await;
                    count.fetch_add(1, Ordering::SeqCst);
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(bytes))
                        .unwrap()
                }
            })
            .layer(axum::middleware::from_fn_with_state(
                state,
                idempotency_middleware,
            ));
        use tower::ServiceExt;
        app.oneshot(request).await.unwrap()
    }

    #[tokio::test]
    async fn refunds_reach_their_stored_key_even_when_redis_is_down() {
        use tower::ServiceExt;
        for (pattern, path) in [
            (
                "/pos/orders/refunds/v1/orders/{order_id}/refund",
                "/pos/orders/refunds/v1/orders/7/refund",
            ),
            (
                "/pos/orders/{id}/refund/approve",
                "/pos/orders/7/refund/approve",
            ),
            (
                "/pos/orders/{id}/refund/override",
                "/pos/orders/7/refund/override",
            ),
        ] {
            for redis in [None, Some(Arc::new(Backplane::unreachable_for_tests()))] {
                let count = Arc::new(AtomicUsize::new(0));
                let seen = count.clone();
                let app = axum::Router::new()
                    .route(
                        pattern,
                        axum::routing::post(move || {
                            let seen = seen.clone();
                            async move {
                                seen.fetch_add(1, Ordering::SeqCst);
                                "refunded"
                            }
                        }),
                    )
                    .layer(axum::middleware::from_fn_with_state(
                        Arc::new(IdempotencyState::new(redis.clone())),
                        idempotency_middleware,
                    ));
                for _ in 0..2 {
                    let request = post_request(path, Some("refund-1"), "same");
                    let response = app.clone().oneshot(request).await.unwrap();
                    assert_eq!(response.status(), StatusCode::OK, "{path}");
                    assert!(!response.headers().contains_key("idempotent-replayed"));
                }
                // Both attempts reach the handler, which answers from the database.
                assert_eq!(count.load(Ordering::SeqCst), 2, "{path}");
            }
        }
    }

    #[tokio::test]
    async fn register_reviews_are_answered_from_the_database_every_time() {
        use tower::ServiceExt;
        let path = "/pos/register-review/v1/decisions";
        let app = axum::Router::new()
            .route(path, axum::routing::post(|| async { "decided" }))
            .layer(axum::middleware::from_fn_with_state(
                Arc::new(IdempotencyState::new(None)),
                idempotency_middleware,
            ));
        for _ in 0..2 {
            let request = post_request(path, Some("review-1"), "same");
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert!(!response.headers().contains_key("idempotent-replayed"));
        }
    }

    #[tokio::test]
    async fn cache_exceptions_are_specific_to_matched_post_routes() {
        use tower::ServiceExt;

        for (method, pattern, path) in [
            (
                Method::PUT,
                "/pos/session/v1/sessions/{id}/close",
                "/pos/session/v1/sessions/10/close",
            ),
            (
                Method::PATCH,
                "/pos/session/v1/sessions/{id}/bound-close",
                "/pos/session/v1/sessions/10/bound-close",
            ),
            (
                Method::POST,
                "/pos/session/v1/sessions/{id}/{action}",
                "/pos/session/v1/sessions/10/close",
            ),
            (
                Method::POST,
                "/pos/session/v1/sessions/open",
                "/pos/session/v1/sessions/open",
            ),
            (
                Method::PUT,
                "/pos/cash/v1/legacy-links",
                "/pos/cash/v1/legacy-links",
            ),
            (
                Method::PATCH,
                "/pos/cash/v1/legacy-links/review",
                "/pos/cash/v1/legacy-links/review",
            ),
            (
                Method::POST,
                "/pos/cash/v1/legacy-links/{action}",
                "/pos/cash/v1/legacy-links/review",
            ),
            (
                Method::POST,
                "/pos/cash/v1/legacy-links/other",
                "/pos/cash/v1/legacy-links/other",
            ),
            (
                Method::PUT,
                "/pos/cash/v1/legacy-links/confirm",
                "/pos/cash/v1/legacy-links/confirm",
            ),
            (
                Method::POST,
                "/pos/cash/v1/legacy-links/{action}",
                "/pos/cash/v1/legacy-links/confirm",
            ),
            (
                Method::POST,
                "/pos/cash/v1/legacy-links/confirm/other",
                "/pos/cash/v1/legacy-links/confirm/other",
            ),
        ] {
            let app = axum::Router::new()
                .route(pattern, axum::routing::any(|| async { "saved" }))
                .layer(axum::middleware::from_fn_with_state(
                    Arc::new(IdempotencyState::new(None)),
                    idempotency_middleware,
                ));
            for replay in [false, true] {
                let mut request = post_request(path, Some("key-1"), "same");
                *request.method_mut() = method.clone();
                let response = app.clone().oneshot(request).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                assert_eq!(
                    response.headers().contains_key("idempotent-replayed"),
                    replay
                );
            }
        }
    }

    #[tokio::test]
    async fn local_replays_success_and_rejects_different_body() {
        let state = Arc::new(IdempotencyState::new(None));
        let count = Arc::new(AtomicUsize::new(0));
        let response = run(
            state.clone(),
            post_request("/x", Some(" key-1 "), "first"),
            count.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = collect_body(response.into_body()).await;
        assert_eq!(body, b"first");

        let response = run(
            state.clone(),
            post_request("/x", Some("key-1"), "first"),
            count.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get("idempotent-replayed")
                .and_then(|v| v.to_str().ok()),
            Some("true")
        );
        assert_eq!(collect_body(response.into_body()).await, b"first");
        assert_eq!(count.load(Ordering::SeqCst), 1);

        let response = run(
            state.clone(),
            post_request("/x", Some("key-1"), "second"),
            count.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body = collect_body(response.into_body()).await;
        assert_eq!(
            body,
            br#"{"error":"this Idempotency-Key was already used with a different request"}"#
        );
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn missing_key_and_length_validation_match_go_errors() {
        let state = Arc::new(IdempotencyState::new(None));
        let count = Arc::new(AtomicUsize::new(0));
        let response = run(
            state.clone(),
            post_request("/pos/orders/payment", None, "{}"),
            count.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::PRECONDITION_REQUIRED);
        assert_eq!(
            collect_body(response.into_body()).await,
            br#"{"error":"Idempotency-Key is required for this operation"}"#
        );

        let long_key = "a".repeat(129);
        let response = run(
            state,
            post_request("/x", Some(&long_key), "{}"),
            count.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            collect_body(response.into_body()).await,
            br#"{"error":"Idempotency-Key too long (max 128 chars)"}"#
        );
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn non_success_responses_are_not_cached() {
        let state = Arc::new(IdempotencyState::new(None));
        let count = Arc::new(AtomicUsize::new(0));
        let app = {
            let count = count.clone();
            axum::Router::new()
                .fallback(move || {
                    let count = count.clone();
                    async move {
                        count.fetch_add(1, Ordering::SeqCst);
                        (StatusCode::BAD_REQUEST, "bad")
                    }
                })
                .layer(axum::middleware::from_fn_with_state(
                    state.clone(),
                    idempotency_middleware,
                ))
        };
        use tower::ServiceExt;
        for _ in 0..2 {
            let response = app
                .clone()
                .oneshot(post_request("/x", Some("key"), "{}"))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        }
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn preserves_request_body_for_downstream_handlers() {
        let state = Arc::new(IdempotencyState::new(None));
        let count = Arc::new(AtomicUsize::new(0));
        let response = run(
            state,
            post_request("/x", Some("body-key"), "payload"),
            count,
        )
        .await;
        assert_eq!(collect_body(response.into_body()).await, b"payload");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn local_concurrent_requests_wait_and_replay_once() {
        let state = Arc::new(IdempotencyState::new(None));
        let count = Arc::new(AtomicUsize::new(0));
        let count_for_handler = count.clone();
        let app = axum::Router::new()
            .fallback(move || {
                let count = count_for_handler.clone();
                async move {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    count.fetch_add(1, Ordering::SeqCst);
                    (StatusCode::OK, "done")
                }
            })
            .layer(axum::middleware::from_fn_with_state(
                state,
                idempotency_middleware,
            ));
        use tower::ServiceExt;
        let (one, two) = tokio::join!(
            app.clone().oneshot(post_request("/x", Some("same"), "{}")),
            app.clone().oneshot(post_request("/x", Some("same"), "{}"))
        );
        assert_eq!(one.unwrap().status(), StatusCode::OK);
        assert_eq!(two.unwrap().status(), StatusCode::OK);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }
}
