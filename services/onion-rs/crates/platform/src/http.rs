use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use crate::json::{encode_go_json, encode_go_json_preserving_numbers};
use crate::origins;

/// Builds a JSON response with Go-compatible encoding and trailing newline.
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
/// not include a trailing newline in the Go implementation.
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
    let headers = response.headers_mut();
    for (name, value) in SECURITY_HEADERS {
        headers
            .entry(HeaderName::from_static(name))
            .or_insert(HeaderValue::from_static(value));
    }
    headers.remove("server");
    headers.remove("x-powered-by");
    response
}

const CORS_ALLOWED_HEADERS: &str = "Authorization, Content-Type, Idempotency-Key, X-POS-Operator-Token, X-Business-Id, Accept, Origin, User-Agent, Referer, X-Requested-With, Access-Control-Allow-Origin, Access-Control-Allow-Credentials, Access-Control-Allow-Headers, Access-Control-Allow-Methods, Access-Control-Expose-Headers, x-request-id, profile_token, client_platform, X-Product-Platform, Product-Platform, client_version, language, client_ip";

pub async fn cors_middleware(request: Request, next: Next) -> Response {
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let allowed = origins::is_allowed(&origin);
    let preflight = request.method() == Method::OPTIONS;

    let mut response = if preflight {
        StatusCode::OK.into_response()
    } else {
        next.run(request).await
    };

    let headers = response.headers_mut();
    headers.append(header::VARY, HeaderValue::from_static("Origin"));
    if allowed && !origin.is_empty() {
        if let Ok(value) = HeaderValue::from_str(&origin) {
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
    response
}

pub async fn recover_middleware(request: Request, next: Next) -> Response {
    match tokio::spawn({
        let future = next.run(request);
        async move { future.await }
    })
    .await
    {
        Ok(response) => response,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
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

/// Go initializes an empty request for both EOF and JSON null.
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

/// Returns the first query value for `key`, matching Go's url.Values.Get.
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

/// Decodes an optional integer query parameter using OneKit's Go error text.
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

/// Decodes an optional 64-bit integer query parameter using OneKit's Go error text.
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
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(validation_error_response(self.0))
        }
    }
}
