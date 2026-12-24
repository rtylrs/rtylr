use axum::http::StatusCode;
use axum::response::Response;
use chrono::NaiveDateTime;
use onion_platform::http::onekit_error_response;

pub const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

pub fn error(status: StatusCode, message: &str) -> Response {
    onekit_error_response(status, message)
}

pub fn parse_path_i64(raw: &str, field: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid path parameter {field}: must be an integer"),
        )
    })
}

pub fn fmt_ts(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn fmt_ts_zero(dt: Option<NaiveDateTime>) -> String {
    match dt {
        Some(dt) => fmt_ts(dt),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

pub fn fmt_ts_opt(dt: Option<NaiveDateTime>) -> String {
    dt.map(fmt_ts).unwrap_or_default()
}

pub fn now_utc_naive() -> NaiveDateTime {
    chrono::Utc::now().naive_utc()
}
