use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::request::Parts;
use axum::http::{header, StatusCode};
use axum::response::Response;
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use onion_platform::rate_limit::resolve_client_ip;
use serde::de::DeserializeOwned;

use crate::domain::UserError;
use crate::security::{valid_generated_email, valid_uri};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

pub struct RequestDevice {
    pub ip: String,
    pub user_agent: String,
    pub device_info: String,
}

pub fn validation_error(violations: Vec<String>) -> Response {
    validation_error_response(violations)
}

pub fn error(status: StatusCode, message: impl Into<String>) -> Response {
    onekit_error_response(status, &message.into())
}

pub fn bad(message: impl Into<String>) -> Response {
    error(StatusCode::BAD_REQUEST, message)
}

pub fn internal(message: impl Into<String>) -> Response {
    error(StatusCode::INTERNAL_SERVER_ERROR, message)
}

pub fn permission_denied() -> Response {
    error(
        StatusCode::FORBIDDEN,
        "You don't have permission to access this resource",
    )
}

pub fn plain_error(status: StatusCode, message: &str) -> Response {
    let mut response = Response::new(Body::from(format!("{message}\n")));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response.headers_mut().insert(
        "x-content-type-options",
        header::HeaderValue::from_static("nosniff"),
    );
    response
}

pub fn json_ok<T: serde::Serialize>(value: &T) -> Response {
    json_response(StatusCode::OK, value)
}

pub async fn read_body<T: DeserializeOwned + Default>(body: Body) -> Result<T, Response> {
    let bytes = axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map_err(|_| error(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))?;
    if bytes
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
    {
        return Ok(T::default());
    }
    serde_json::from_slice::<Option<T>>(&bytes)
        .map(Option::unwrap_or_default)
        .map_err(|_| bad("invalid request body"))
}

pub fn validate_email_field(email: &str, violations: &mut Vec<String>) {
    if email.is_empty() {
        violations.push("email is required".to_string());
    } else if !valid_generated_email(email) {
        violations.push("email must be a valid email".to_string());
    }
}

pub fn validate_uri_field(field: &str, value: &str, violations: &mut Vec<String>) {
    if value.is_empty() {
        violations.push(format!("{field} is required"));
    } else if !valid_uri(value) {
        violations.push(format!("{field} must be a valid uri"));
    }
}

pub fn device_context(parts: &Parts) -> RequestDevice {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|connect| connect.0.ip());
    let ip = resolve_client_ip(peer, &parts.headers)
        .map(|address| address.to_string())
        .unwrap_or_default();
    let user_agent = parts
        .headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let device_info = device_info_for(&user_agent);
    RequestDevice {
        ip,
        user_agent,
        device_info,
    }
}

fn device_info_for(user_agent: &str) -> String {
    if user_agent.is_empty() {
        return "unknown".to_string();
    }
    let lower = user_agent.to_lowercase();
    if lower.contains("mobile") || lower.contains("android") || lower.contains("iphone") {
        "mobile".to_string()
    } else if lower.contains("tablet") || lower.contains("ipad") {
        "tablet".to_string()
    } else if lower.contains("bot") || lower.contains("crawler") {
        "bot".to_string()
    } else {
        "desktop".to_string()
    }
}

pub fn auth_user_from(parts: &Parts) -> Option<AuthUser> {
    parts.extensions.get::<AuthUser>().cloned()
}

pub fn auth_error_response(error: UserError, fallback: &str) -> Response {
    let message = error.to_string();
    let lower = message.to_lowercase();
    let status = if matches!(error, UserError::BusinessNameTaken) {
        StatusCode::CONFLICT
    } else if message == "sql: no rows in result set" || lower.contains("not found") {
        StatusCode::NOT_FOUND
    } else if lower.contains("duplicate") || lower.contains("already exists") {
        StatusCode::CONFLICT
    } else if lower.contains("invalid")
        || lower.contains("weak")
        || lower.contains("required")
        || lower.contains("validation")
    {
        StatusCode::BAD_REQUEST
    } else if lower.contains("denied") || lower.contains("unauthorized") {
        StatusCode::FORBIDDEN
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    if status == StatusCode::INTERNAL_SERVER_ERROR {
        if fallback.is_empty() {
            onekit_error_response(status, &message)
        } else {
            onekit_error_response(status, fallback)
        }
    } else {
        onekit_error_response(status, &message)
    }
}
