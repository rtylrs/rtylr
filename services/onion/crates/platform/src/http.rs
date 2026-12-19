use std::io::Write;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use flate2::write::GzEncoder;
use flate2::Compression;
use futures_util::StreamExt;
use serde::Serialize;

use crate::json::{encode_go_json, encode_go_json_preserving_numbers};
use crate::metrics;
use crate::origins;

/// Builds a JSON response with legacy wire-compatible encoding and trailing newline.
pub fn json_response<T: Serialize>(status: StatusCode, value: &T) -> Response {
    match encode_go_json(value) {
        Ok(body) => Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(_) => Response::builder()
            .status(StatusCode::INTERNAL_SERVER_ERROR)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{\"message\":\"internal server error\"}\n"))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    }
}

/// Like `json_response`, preserving numeric literal formatting for values whose
/// custom serializer emits raw JSON numbers.
pub fn json_response_preserving_numbers<T: Serialize>(status: StatusCode, value: &T) -> Response {
    match encode_go_json_preserving_numbers(value) {
        Ok(body) => Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(_) => Response::builder()
            .status(StatusCode::INTERNAL_SERVER_ERROR)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{\"message\":\"internal server error\"}\n"))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    }
}

/// Builds a raw JSON response for hand-written platform routes whose body does
/// not include a trailing newline in the legacy implementation.
pub fn raw_json_response(status: StatusCode, body: &'static str) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// OneKit error response writer.
pub fn onekit_error_response(status: StatusCode, message: &str) -> Response {
    json_response(status, &serde_json::json!({ "message": message }))
}

/// Generated onekit validation failure response with the joined message and
/// the violations list alongside it.
pub fn validation_error_response(violations: Vec<String>) -> Response {
    let message = violations.join("; ");
    json_response(
        StatusCode::BAD_REQUEST,
        &serde_json::json!({
            "message": message,
            "violations": violations,
        }),
    )
}

const SECURITY_HEADERS: &[(&str, &str)] = &[
    ("x-content-type-options", "nosniff"),
    ("x-frame-options", "DENY"),
    ("x-xss-protection", "0"),
    (
        "strict-transport-security",
        "max-age=31536000; includeSubDomains; preload",
    ),
    ("referrer-policy", "strict-origin-when-cross-origin"),
    (
        "permissions-policy",
        "accelerometer=(), autoplay=(), browsing-topics=(), camera=(), display-capture=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()",
    ),
    ("x-permitted-cross-domain-policies", "none"),
    ("cross-origin-opener-policy", "same-origin-allow-popups"),
    ("cross-origin-resource-policy", "cross-origin"),
    (
        "content-security-policy",
        "default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; font-src 'self' data:; connect-src 'self' https:; frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'",
    ),
];

pub async fn security_headers_middleware(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    apply_security_headers(response.headers_mut());
    response
}

pub fn apply_security_headers(headers: &mut HeaderMap) {
    for (name, value) in SECURITY_HEADERS {
        headers
            .entry(HeaderName::from_static(name))
            .or_insert(HeaderValue::from_static(value));
    }
    headers.remove("server");
    headers.remove("x-powered-by");
}

const CORS_ALLOWED_HEADERS: &str = "Authorization, Content-Type, Idempotency-Key, X-POS-Operator-Token, X-Business-Id, Accept, Origin, User-Agent, Referer, X-Requested-With, Access-Control-Allow-Origin, Access-Control-Allow-Credentials, Access-Control-Allow-Headers, Access-Control-Allow-Methods, Access-Control-Expose-Headers, x-request-id, profile_token, client_platform, X-Product-Platform, Product-Platform, client_version, language, client_ip";

pub fn apply_cors_headers(headers: &mut HeaderMap, origin: &str) {
    let allowed = origins::is_allowed(origin);
    headers.append(header::VARY, HeaderValue::from_static("Origin"));
    if allowed && !origin.is_empty() {
        if let Ok(value) = HeaderValue::from_str(origin) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
        }
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
            HeaderValue::from_static("true"),
        );
    }
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, PATCH, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(CORS_ALLOWED_HEADERS),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("Content-Length"),
    );
    headers.insert(
        header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("86400"),
    );
}

pub async fn cors_middleware(request: Request, next: Next) -> Response {
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let preflight = request.method() == Method::OPTIONS;

    let mut response = if preflight {
        StatusCode::OK.into_response()
    } else {
        next.run(request).await
    };

    apply_cors_headers(response.headers_mut(), &origin);
    response
}

#[derive(Debug, Clone, Serialize)]
pub struct SecureErrorResponse {
    pub error: &'static str,
    pub message: &'static str,
    pub status: &'static str,
}

pub fn secure_error_response() -> Response {
    json_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        &SecureErrorResponse {
            error: "Internal Server Error",
            message: "An unexpected error occurred. Please try again later.",
            status: "error",
        },
    )
}

pub async fn recover_middleware(request: Request, next: Next) -> Response {
    let started = Instant::now();
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    match tokio::spawn({
        let future = next.run(request);
        async move { future.await }
    })
    .await
    {
        Ok(response) => response,
        Err(_) => {
            metrics::record_recovered_panic(started);
            let mut response = secure_error_response();
            apply_security_headers(response.headers_mut());
            apply_cors_headers(response.headers_mut(), &origin);
            response
        }
    }
}

pub const DEFAULT_MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

#[derive(Clone, Copy)]
pub struct RequestBodyLimit(pub usize);

pub fn request_body_limit_exempt(path: &str) -> bool {
    matches!(
        path,
        "/careers/apply"
            | "/voxhire/applications"
            | "/voxhire/careers/apply"
            | "/upload"
            | "/purge"
            | "/sign"
    )
}

pub async fn request_body_limit_middleware(request: Request, next: Next) -> Response {
    enforce_request_body_limit(request, next, DEFAULT_MAX_REQUEST_BODY_BYTES).await
}

pub async fn request_body_limit_middleware_with_limit(
    State(limit): State<RequestBodyLimit>,
    request: Request,
    next: Next,
) -> Response {
    enforce_request_body_limit(request, next, limit.0).await
}

async fn enforce_request_body_limit(request: Request, next: Next, max_bytes: usize) -> Response {
    let max_bytes = if max_bytes == 0 {
        DEFAULT_MAX_REQUEST_BODY_BYTES
    } else {
        max_bytes
    };
    match *request.method() {
        Method::POST | Method::PUT | Method::PATCH => {}
        _ => return next.run(request).await,
    }
    if request_body_limit_exempt(request.uri().path()) {
        return next.run(request).await;
    }
    let (parts, body) = request.into_parts();
    match axum::body::to_bytes(body, max_bytes).await {
        Ok(bytes) => {
            let request = Request::from_parts(parts, Body::from(bytes));
            next.run(request).await
        }
        Err(_) => onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large"),
    }
}

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub const SLOW_QUERY_THRESHOLD: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
pub struct RequestTimeoutDuration(pub Duration);

pub fn is_long_lived_request(request: &Request) -> bool {
    let headers = request.headers();
    if headers
        .get(header::UPGRADE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("websocket"))
    {
        return true;
    }
    if headers
        .get(header::CONNECTION)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_lowercase().contains("upgrade"))
    {
        return true;
    }
    if headers
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("text/event-stream"))
    {
        return true;
    }
    request.uri().path().ends_with("/generate-text-stream")
}

pub async fn request_timeout_middleware(request: Request, next: Next) -> Response {
    request_timeout_impl(request, next, REQUEST_TIMEOUT).await
}

pub async fn request_timeout_middleware_with_duration(
    State(duration): State<RequestTimeoutDuration>,
    request: Request,
    next: Next,
) -> Response {
    request_timeout_impl(request, next, duration.0).await
}

async fn request_timeout_impl(request: Request, next: Next, duration: Duration) -> Response {
    if is_long_lived_request(&request) {
        return next.run(request).await;
    }
    match tokio::time::timeout(duration, next.run(request)).await {
        Ok(response) => response,
        Err(_) => json_response(
            StatusCode::GATEWAY_TIMEOUT,
            &serde_json::json!({ "message": "Request timeout" }),
        ),
    }
}

const COMPRESSIBLE_CONTENT_TYPES: &[&str] = &[
    "text/html",
    "text/css",
    "text/plain",
    "text/javascript",
    "application/javascript",
    "application/x-javascript",
    "application/json",
    "application/atom+xml",
    "application/rss+xml",
    "image/svg+xml",
];

const MIN_COMPRESS_SIZE: usize = 1024;

fn parse_encoding_q_value(header: &str, encoding: &str) -> f64 {
    for part in header.split(',') {
        let mut segments = part.split(';');
        let Some(coding) = segments.next() else {
            continue;
        };
        if !coding.trim().eq_ignore_ascii_case(encoding) {
            continue;
        }
        let mut qvalue = 1.0_f64;
        for parameter in segments {
            let parameter = parameter.trim();
            if let Some(raw) = parameter.strip_prefix("q=") {
                if let Ok(parsed) = raw.parse::<f64>() {
                    qvalue = parsed.clamp(0.0, 1.0);
                }
            }
        }
        return qvalue;
    }
    0.0
}

pub fn response_content_type_compressible(content_type: &str) -> bool {
    let media_type = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    COMPRESSIBLE_CONTENT_TYPES.contains(&media_type.as_str())
}

fn detect_content_type(bytes: &[u8]) -> &'static str {
    let trimmed = bytes
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .map(|start| &bytes[start..])
        .unwrap_or(&[]);
    let lower_prefix: Vec<u8> = trimmed
        .iter()
        .take(32)
        .map(u8::to_ascii_lowercase)
        .collect();
    if lower_prefix.starts_with(b"<html")
        || lower_prefix.starts_with(b"<!doctype html")
        || lower_prefix.starts_with(b"<head")
        || lower_prefix.starts_with(b"<body")
    {
        return "text/html; charset=utf-8";
    }
    if trimmed.is_empty()
        || trimmed.starts_with(b"{")
        || trimmed.starts_with(b"[")
        || trimmed.iter().all(|byte| byte.is_ascii())
    {
        return "text/plain; charset=utf-8";
    }
    "application/octet-stream"
}

async fn collect_response_body(body: Body) -> Vec<u8> {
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

pub async fn compression_middleware(request: Request, next: Next) -> Response {
    if is_long_lived_request(&request) || request.uri().path() == "/metrics" {
        return next.run(request).await;
    }

    let accepts_gzip = request.method() != Method::HEAD
        && request
            .headers()
            .get(header::ACCEPT_ENCODING)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|header| parse_encoding_q_value(header, "gzip") > 0.0);

    let mut response = next.run(request).await;
    response
        .headers_mut()
        .append(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    if response.headers().contains_key("no-gzip-compression") {
        response.headers_mut().remove("no-gzip-compression");
        return response;
    }
    if !accepts_gzip
        || response.status().is_informational()
        || response.status() == StatusCode::NO_CONTENT
        || response.status() == StatusCode::NOT_MODIFIED
        || response.headers().contains_key(header::CONTENT_ENCODING)
        || response.headers().contains_key(header::CONTENT_RANGE)
    {
        return response;
    }

    let (mut parts, body) = response.into_parts();
    let bytes = collect_response_body(body).await;
    if bytes.len() < MIN_COMPRESS_SIZE {
        return Response::from_parts(parts, Body::from(bytes));
    }

    let existing_content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let content_type = match existing_content_type {
        Some(content_type) => content_type,
        None => {
            let detected = detect_content_type(&bytes);
            if let Ok(value) = HeaderValue::from_str(detected) {
                parts.headers.insert(header::CONTENT_TYPE, value);
            }
            detected.to_string()
        }
    };
    if !response_content_type_compressible(&content_type) {
        return Response::from_parts(parts, Body::from(bytes));
    }

    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    if encoder.write_all(&bytes).is_err() {
        return Response::from_parts(parts, Body::from(bytes));
    }
    let Ok(compressed) = encoder.finish() else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    parts
        .headers
        .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::ACCEPT_RANGES);
    Response::from_parts(parts, Body::from(compressed))
}

pub fn internal_token_valid(headers: &HeaderMap, expected: &str) -> bool {
    let expected = expected.trim();
    if expected.is_empty() {
        return false;
    }
    let Some(actual) = headers.get("internal-token") else {
        return false;
    };
    let Ok(actual) = actual.to_str() else {
        return false;
    };
    use subtle::ConstantTimeEq;
    actual.as_bytes().ct_eq(expected.as_bytes()).into()
}

/// The legacy server initializes an empty request for both EOF and JSON null.
pub async fn contract_body<T: serde::de::DeserializeOwned + Default>(
    request: Request,
) -> Result<T, Response> {
    let bytes = read_limited_body(request.into_body(), 4 << 20)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        })?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice::<Option<T>>(&bytes)
        .map(Option::unwrap_or_default)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

/// Decodes a generated request body object, distinguishing absent or null
/// payloads so handlers can preserve explicit body-required errors.
pub async fn contract_optional_body<T: serde::de::DeserializeOwned>(
    request: Request,
) -> Result<Option<T>, Response> {
    let bytes = read_limited_body(request.into_body(), 4 << 20)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        })?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    serde_json::from_slice::<Option<T>>(&bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

pub async fn read_limited_body(body: Body, limit: usize) -> Result<Vec<u8>, BodyReadError> {
    match axum::body::to_bytes(body, limit).await {
        Ok(bytes) => Ok(bytes.to_vec()),
        Err(_) => Err(BodyReadError::TooLargeOrInvalid),
    }
}

#[derive(Debug, Clone, Copy)]
pub enum BodyReadError {
    TooLargeOrInvalid,
}

/// Returns the first query value for `key`, matching the legacy url.Values.Get behavior.
pub fn first_query_value(raw: Option<&str>, key: &str) -> Option<String> {
    let raw = raw?;
    url::form_urlencoded::parse(raw.as_bytes()).find_map(|(name, value)| {
        if name == key {
            Some(value.into_owned())
        } else {
            None
        }
    })
}

/// Decodes an optional integer query parameter using OneKit's legacy error text.
pub fn parse_query_i32(raw: Option<&str>, key: &str) -> Result<i32, Response> {
    match first_query_value(raw, key) {
        None => Ok(0),
        Some(value) => value.parse::<i32>().map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be a 32-bit integer"),
            )
        }),
    }
}

/// Decodes an optional 64-bit integer query parameter using OneKit's legacy error text.
pub fn parse_query_i64(raw: Option<&str>, key: &str) -> Result<i64, Response> {
    match first_query_value(raw, key) {
        None => Ok(0),
        Some(value) => value.parse::<i64>().map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be an integer"),
            )
        }),
    }
}
pub fn valid_email(value: &str) -> bool {
    static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$").expect("valid email regex")
    });
    PATTERN.is_match(value)
}
#[derive(Default)]
pub struct ContractChecks(Vec<String>);

impl ContractChecks {
    pub fn min_items(&mut self, key: &str, count: usize, min: usize) {
        if count < min {
            self.0.push(format!("{key} must have at least {min} items"))
        }
    }
    pub fn max_items(&mut self, key: &str, count: usize, max: usize) {
        if count > max {
            self.0.push(format!("{key} must have at most {max} items"))
        }
    }
    pub fn nested(&mut self, key: &str, fields: Self) {
        if !fields.0.is_empty() {
            self.0.push(format!("{key}: {}", fields.0.join("; ")))
        }
    }
    pub fn required_positive_amount(&mut self, key: &str, value: Option<f64>) {
        match value {
            None => self.0.push(format!("{key} is required")),
            Some(n) if n <= 0.0 => self.0.push(format!("{key} must be greater than 0")),
            _ => {}
        }
    }
    pub fn required_nonnegative(&mut self, key: &str, value: Option<f64>) {
        match value {
            None => self.0.push(format!("{key} is required")),
            Some(n) if n < 0.0 => self
                .0
                .push(format!("{key} must be greater than or equal to 0")),
            _ => {}
        }
    }
    pub fn nonempty_list(&mut self, key: &str, empty: bool) {
        if empty {
            self.0.push(format!("{key} must have at least 1 items"))
        }
    }
    pub fn required_positive(&mut self, key: &str, value: Option<i64>) {
        match value {
            None => self.0.push(format!("{key} is required")),
            Some(n) if n <= 0 => self.0.push(format!("{key} must be greater than 0")),
            _ => {}
        }
    }
    pub fn positive_path_id(&mut self, key: &str, raw: &str) -> Result<i64, Response> {
        let id = raw.parse::<i64>().map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid path parameter {key}: must be an integer"),
            )
        })?;
        self.required_positive(key, Some(id));
        Ok(id)
    }
    pub fn length(&mut self, field: &str, value: Option<&str>, min: usize, max: usize) {
        if let Some(value) = value {
            if !(min..=max).contains(&value.chars().count()) {
                self.0.push(format!(
                    "{field} must be between {min} and {max} characters"
                ));
            }
        }
    }
    pub fn required(&mut self, field: &str, value: &str) {
        if value.is_empty() {
            self.0.push(format!("{field} is required"))
        }
    }
    pub fn required_date(&mut self, field: &str, value: &str) {
        self.required(field, value);
        if !value.is_empty() && !crate::dates::date_pattern(value) {
            self.0.push(format!("{field} has an invalid format"))
        }
    }
    pub fn email(&mut self, field: &str, value: &str) {
        if !value.is_empty() && !valid_email(value) {
            self.0.push(format!("{field} must be a valid email"))
        }
    }
    pub fn range(&mut self, field: &str, value: Option<i32>, min: i32, max: i32) {
        if let Some(value) = value {
            if value < min {
                self.0
                    .push(format!("{field} must be greater than or equal to {min}"))
            }
            if value > max {
                self.0
                    .push(format!("{field} must be less than or equal to {max}"))
            }
        }
    }
    pub fn finish(self) -> Result<(), Response> {
        self.finish_with(validation_error_response)
    }
    pub fn finish_with(
        self,
        make_error: impl FnOnce(Vec<String>) -> Response,
    ) -> Result<(), Response> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(make_error(self.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    use axum::body::{Body, Bytes};
    use axum::http::Request as HttpRequest;
    use axum::routing::{get, post};
    use axum::Router;
    use flate2::read::GzDecoder;
    use tower::ServiceExt;

    async fn response_body(response: Response) -> Vec<u8> {
        axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap()
            .to_vec()
    }

    #[test]
    fn internal_token_validation_is_trimmed_and_fails_closed() {
        let mut headers = HeaderMap::new();
        assert!(!internal_token_valid(&headers, ""));
        assert!(!internal_token_valid(&headers, "   "));
        headers.insert("internal-token", HeaderValue::from_static("secret"));
        assert!(internal_token_valid(&headers, " secret "));
        assert!(!internal_token_valid(&headers, "other"));
    }

    #[tokio::test]
    async fn compression_threshold_type_and_stream_skips_match_go() {
        let app = Router::new()
            .route(
                "/large",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json")],
                        "x".repeat(2048),
                    )
                }),
            )
            .route(
                "/small",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json")],
                        "x".repeat(100),
                    )
                }),
            )
            .route(
                "/binary",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/octet-stream")],
                        vec![b'x'; 2048],
                    )
                }),
            )
            .route(
                "/metrics",
                get(|| async { ([(header::CONTENT_TYPE, "text/plain")], "x".repeat(2048)) }),
            )
            .layer(axum::middleware::from_fn(compression_middleware));

        let get = |path: &str, headers: Vec<(&str, &str)>| {
            let mut builder = HttpRequest::builder()
                .uri(path)
                .header(header::ACCEPT_ENCODING, "gzip");
            for (name, value) in headers {
                builder = builder.header(name, value);
            }
            app.clone().oneshot(builder.body(Body::empty()).unwrap())
        };

        let response = get("/large", vec![]).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CONTENT_ENCODING).unwrap(),
            "gzip"
        );
        assert_eq!(
            response.headers().get(header::VARY).unwrap(),
            "Accept-Encoding"
        );
        let compressed = response_body(response).await;
        let mut decoder = GzDecoder::new(compressed.as_slice());
        let mut decoded = String::new();
        decoder.read_to_string(&mut decoded).unwrap();
        assert_eq!(decoded, "x".repeat(2048));

        let response = get("/small", vec![]).await.unwrap();
        assert!(response.headers().get(header::CONTENT_ENCODING).is_none());
        assert_eq!(response_body(response).await, b"x".repeat(100));

        let response = get("/binary", vec![]).await.unwrap();
        assert!(response.headers().get(header::CONTENT_ENCODING).is_none());

        let response = get("/large", vec![("accept", "text/event-stream")])
            .await
            .unwrap();
        assert!(response.headers().get(header::CONTENT_ENCODING).is_none());
        assert!(response.headers().get(header::VARY).is_none());

        let response = get("/metrics", vec![]).await.unwrap();
        assert!(response.headers().get(header::CONTENT_ENCODING).is_none());
        assert!(response.headers().get(header::VARY).is_none());

        let response = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/large")
                    .header(header::ACCEPT_ENCODING, "gzip;q=0")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(response.headers().get(header::CONTENT_ENCODING).is_none());
        assert_eq!(
            response.headers().get(header::VARY).unwrap(),
            "Accept-Encoding"
        );
    }

    async fn panic_handler() -> Response {
        panic!("boom")
    }

    #[tokio::test]
    async fn recover_returns_secure_error_with_security_and_cors_headers() {
        let app = Router::new()
            .route("/panic", get(panic_handler))
            .layer(axum::middleware::from_fn(security_headers_middleware))
            .layer(axum::middleware::from_fn(cors_middleware))
            .layer(axum::middleware::from_fn(recover_middleware));
        let response = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/panic")
                    .header(header::ORIGIN, "https://app.voxire.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/json"
        );
        assert_eq!(
            response
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .unwrap(),
            "https://app.voxire.com"
        );
        assert!(response
            .headers()
            .get("strict-transport-security")
            .is_some());
        assert_eq!(
            response_body(response).await,
            b"{\"error\":\"Internal Server Error\",\"message\":\"An unexpected error occurred. Please try again later.\",\"status\":\"error\"}\n"
        );
    }

    #[tokio::test]
    async fn body_limit_rejects_oversized_and_skips_exempt_paths() {
        let app = Router::new()
            .route(
                "/x",
                post(|body: Bytes| async move { body.len().to_string() }),
            )
            .route(
                "/careers/apply",
                post(|body: Bytes| async move { body.len().to_string() }),
            )
            .layer(axum::middleware::from_fn_with_state(
                RequestBodyLimit(32),
                request_body_limit_middleware_with_limit,
            ));

        let response = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .method(Method::POST)
                    .uri("/x")
                    .body(Body::from(vec![b'x'; 32]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response_body(response).await, b"32");

        let response = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .method(Method::POST)
                    .uri("/x")
                    .body(Body::from(vec![b'x'; 33]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(
            response_body(response).await,
            b"{\"message\":\"Request body too large\"}\n"
        );

        let response = app
            .oneshot(
                HttpRequest::builder()
                    .method(Method::POST)
                    .uri("/careers/apply")
                    .body(Body::from(vec![b'x'; 256]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response_body(response).await, b"256");
    }

    #[tokio::test]
    async fn timeout_aborts_normal_requests_but_skips_long_lived_ones() {
        let app = Router::new()
            .route(
                "/slow",
                get(|| async {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    "ok"
                }),
            )
            .route(
                "/ai/generate-text-stream",
                get(|| async {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    "stream"
                }),
            )
            .layer(axum::middleware::from_fn_with_state(
                RequestTimeoutDuration(Duration::from_millis(20)),
                request_timeout_middleware_with_duration,
            ));

        let response = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/slow")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);

        let response = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/slow")
                    .header(header::ACCEPT, "text/event-stream")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let response = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/ai/generate-text-stream")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
