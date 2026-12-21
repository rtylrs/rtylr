use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::pos::session::v1::types::{
    CloseCurrencyCount, CloseSessionRequest, CloseSessionResponse, CurrencyCount,
    DrawerCurrencyCash, GetSessionCashRequest, GetSessionCashResponse, ListSessionsResponse,
    OpenSessionRequest, OpenSessionResponse, Session as ContractSession,
    SessionCash as ContractSessionCash,
};

use crate::application::{SessionLocations, SessionsService};
use crate::domain::{
    CloseSessionInput, CurrencyAmount, OpenSessionInput, Session, SessionCash, SessionError,
};

const MAX_REQUEST_BODY_BYTES: usize = 8 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<SessionsService>) -> Router {
    Router::new()
        .route("/pos/session/v1/sessions", get(list_sessions))
        .route(
            "/pos/session/v1/sessions/open",
            axum::routing::post(open_session),
        )
        .route("/pos/session/v1/sessions/{id}/cash", get(get_session_cash))
        .route(
            "/pos/session/v1/sessions/{id}/close",
            axum::routing::post(close_session),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn format_optional_time(value: Option<chrono::NaiveDateTime>) -> Option<String> {
    value.map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

fn serialize_i64_string<S: serde::Serializer>(
    value: &i64,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_string())
}

fn serialize_option_i64_string<S: serde::Serializer>(
    value: &Option<i64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serializer.serialize_str(&value.to_string()),
        None => serializer.serialize_none(),
    }
}

#[derive(Serialize)]
struct JsonSession {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_option_i64_string"
    )]
    location_id: Option<i64>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_option_i64_string"
    )]
    staff_id: Option<i64>,
    #[serde(skip_serializing_if = "is_zero_f64")]
    opening_float: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    closing_float: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    total_sales: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    opened_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    closed_at: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
}

impl From<ContractSession> for JsonSession {
    fn from(session: ContractSession) -> Self {
        Self {
            id: session.id,
            owner_id: session.owner_id,
            location_id: session.location_id,
            staff_id: session.staff_id,
            opening_float: session.opening_float,
            closing_float: session.closing_float,
            total_sales: session.total_sales,
            status: session.status,
            opened_at: session.opened_at,
            closed_at: session.closed_at,
            created_at: session.created_at,
        }
    }
}

#[derive(Serialize)]
struct JsonListSessionsResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sessions: Vec<JsonSession>,
}

impl From<ListSessionsResponse> for JsonListSessionsResponse {
    fn from(response: ListSessionsResponse) -> Self {
        Self {
            sessions: response
                .sessions
                .into_iter()
                .map(JsonSession::from)
                .collect(),
        }
    }
}

#[derive(Serialize)]
struct JsonOpenSessionResponse {
    #[serde(serialize_with = "serialize_i64_string")]
    session_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<OpenSessionResponse> for JsonOpenSessionResponse {
    fn from(response: OpenSessionResponse) -> Self {
        Self {
            session_id: response.session_id,
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct JsonCloseCurrencyCount {
    #[serde(skip_serializing_if = "String::is_empty")]
    currency: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    expected: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    counted: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    difference: Option<f64>,
}

impl From<CloseCurrencyCount> for JsonCloseCurrencyCount {
    fn from(count: CloseCurrencyCount) -> Self {
        Self {
            currency: count.currency,
            expected: count.expected,
            counted: count.counted,
            difference: count.difference,
        }
    }
}

#[derive(Serialize)]
struct JsonCloseSessionResponse {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    counts: Vec<JsonCloseCurrencyCount>,
}

impl From<CloseSessionResponse> for JsonCloseSessionResponse {
    fn from(response: CloseSessionResponse) -> Self {
        Self {
            message: response.message,
            counts: response
                .counts
                .into_iter()
                .map(JsonCloseCurrencyCount::from)
                .collect(),
        }
    }
}

#[derive(Serialize)]
struct JsonDrawerCurrencyCash {
    #[serde(skip_serializing_if = "String::is_empty")]
    currency: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    cash_in: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    cash_out: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    expected_cash: f64,
}

impl From<DrawerCurrencyCash> for JsonDrawerCurrencyCash {
    fn from(cash: DrawerCurrencyCash) -> Self {
        Self {
            currency: cash.currency,
            cash_in: cash.cash_in,
            cash_out: cash.cash_out,
            expected_cash: cash.expected_cash,
        }
    }
}

#[derive(Serialize)]
struct JsonSessionCash {
    #[serde(skip_serializing_if = "Option::is_none")]
    currency: Option<String>,
    #[serde(skip_serializing_if = "is_zero_f64")]
    opening_float: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    cash_sales: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    cash_refunds: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    drops: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    paid_ins: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    paid_outs: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    swaps_in: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    swaps_out: Option<f64>,
    #[serde(skip_serializing_if = "is_zero_f64")]
    expected_cash: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    other_currencies: Vec<JsonDrawerCurrencyCash>,
}

impl From<ContractSessionCash> for JsonSessionCash {
    fn from(cash: ContractSessionCash) -> Self {
        Self {
            currency: cash.currency,
            opening_float: cash.opening_float,
            cash_sales: cash.cash_sales,
            cash_refunds: cash.cash_refunds,
            drops: cash.drops,
            paid_ins: cash.paid_ins,
            paid_outs: cash.paid_outs,
            swaps_in: cash.swaps_in,
            swaps_out: cash.swaps_out,
            expected_cash: cash.expected_cash,
            other_currencies: cash
                .other_currencies
                .into_iter()
                .map(JsonDrawerCurrencyCash::from)
                .collect(),
        }
    }
}

#[derive(Serialize)]
struct JsonGetSessionCashResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    cash: Option<JsonSessionCash>,
}

impl From<GetSessionCashResponse> for JsonGetSessionCashResponse {
    fn from(response: GetSessionCashResponse) -> Self {
        Self {
            cash: response.cash.map(|cash| JsonSessionCash::from(*cash)),
        }
    }
}

fn session_payload(session: Session) -> ContractSession {
    ContractSession {
        id: session.id,
        owner_id: session.owner_id,
        location_id: session.location_id,
        staff_id: session.staff_id,
        opening_float: session.opening_float,
        closing_float: session.closing_float,
        total_sales: session.total_sales,
        status: session.status,
        opened_at: format_time(session.opened_at),
        closed_at: format_optional_time(session.closed_at),
        created_at: format_time(session.created_at),
    }
}

fn session_cash_payload(cash: SessionCash) -> ContractSessionCash {
    let expected_cash = cash.expected_cents();
    let other_currencies = cash
        .other_currencies
        .into_iter()
        .map(|other| DrawerCurrencyCash {
            currency: other.currency.clone(),
            cash_in: other.cash_in.float64(),
            cash_out: other.cash_out.float64(),
            expected_cash: other.expected().float64(),
        })
        .collect();
    ContractSessionCash {
        currency: Some(cash.currency),
        opening_float: cash.opening_float as f64 / 100.0,
        cash_sales: cash.cash_sales as f64 / 100.0,
        cash_refunds: cash.cash_refunds as f64 / 100.0,
        drops: cash.drops as f64 / 100.0,
        paid_ins: cash.paid_ins as f64 / 100.0,
        paid_outs: cash.paid_outs as f64 / 100.0,
        swaps_in: Some(cash.swaps_in as f64 / 100.0),
        swaps_out: Some(cash.swaps_out as f64 / 100.0),
        expected_cash: expected_cash as f64 / 100.0,
        other_currencies,
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_empty_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => true,
        Some(start) => &bytes[start..] == b"null",
    }
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_encoded_i64(value: Option<String>, allow_empty: bool) -> Result<Option<i64>, Response> {
    let Some(raw) = value else {
        return Ok(None);
    };
    if allow_empty && raw.is_empty() {
        return Ok(None);
    }
    raw.parse::<i64>()
        .map(Some)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

#[derive(Deserialize, Default)]
struct OpenSessionBody {
    #[serde(default)]
    location_id: Option<String>,
    #[serde(default)]
    staff_id: Option<String>,
    #[serde(default)]
    opening_float: Option<f64>,
}

#[derive(Deserialize, Default)]
struct CloseCurrencyCountBody {
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    counted: Option<f64>,
}

#[derive(Deserialize, Default)]
struct CloseSessionBody {
    #[serde(default)]
    closing_float: Option<f64>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    counts: Option<Vec<Option<CloseCurrencyCountBody>>>,
}

fn validate_open_request(req: &OpenSessionRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match req.location_id {
        None => violations.push("location_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("location_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match req.staff_id {
        None => violations.push("staff_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("staff_id must be greater than 0".to_string()),
        Some(_) => {}
    }
    match req.opening_float {
        None => violations.push("opening_float is required".to_string()),
        Some(value) if value < 0.0 => {
            violations.push("opening_float must be greater than or equal to 0".to_string())
        }
        Some(_) => {}
    }
    violations
}

fn validate_close_request(req: &CloseSessionRequest, raw_count_len: usize) -> Vec<String> {
    let mut violations = Vec::new();
    match req.closing_float {
        None => violations.push("closing_float is required".to_string()),
        Some(value) if value < 0.0 => {
            violations.push("closing_float must be greater than or equal to 0".to_string())
        }
        Some(_) => {}
    }
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if raw_count_len > 20 {
        violations.push("counts must have at most 20 items".to_string());
    }
    for count in &req.counts {
        let mut item_violations = Vec::new();
        if count.currency.chars().count() > 10 {
            item_violations.push("currency must be between 0 and 10 characters".to_string());
        }
        if count.counted < 0.0 {
            item_violations.push("counted must be greater than or equal to 0".to_string());
        }
        if !item_violations.is_empty() {
            violations.push(format!("counts: {}", item_violations.join("; ")));
        }
    }
    violations
}

fn validate_get_session_cash_request(req: &GetSessionCashRequest) -> Vec<String> {
    if req.id <= 0 {
        vec!["id must be greater than 0".to_string()]
    } else {
        Vec::new()
    }
}

use onion_platform::auth::has_scoped_app_permission;

async fn require_session_permission(
    service: &SessionsService,
    auth_user: &AuthUser,
    permission: &str,
) -> Result<i64, Response> {
    if !auth_user.has_app_permission(APP_POS, permission) || !auth_user.has_any_app_scope(APP_POS) {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

const VIEW_ORDERS: &str = "pos:orders:view";

fn session_locations(user: &AuthUser) -> SessionLocations {
    if user.has_business_wide_app_permission(APP_POS, VIEW_ORDERS) {
        return SessionLocations::BusinessWide;
    }
    let ids = user
        .effective_access
        .iter()
        .flat_map(|access| &access.apps)
        .filter(|app| app.app_id == APP_POS && app.licensed && app.has_access)
        .filter_map(|app| app.permission_scopes.get(VIEW_ORDERS))
        .flatten()
        .filter(|scope| scope.scope_type == "pos_location")
        .filter_map(|scope| {
            let id = scope.id.parse::<i64>().ok()?;
            (id > 0 && id.to_string() == scope.id).then_some(id)
        })
        .collect();
    SessionLocations::Restricted(ids)
}

async fn list_sessions(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match require_session_permission(&service, &auth_user, VIEW_ORDERS).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let sessions = match service
        .list(business_id, session_locations(&auth_user))
        .await
    {
        Ok(sessions) => sessions,
        Err(error) => {
            eprintln!("Failed to list sessions for business {business_id}: {error}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list sessions",
            );
        }
    };
    let response = ListSessionsResponse {
        sessions: sessions.into_iter().map(session_payload).collect(),
    };
    json_response(StatusCode::OK, &JsonListSessionsResponse::from(response))
}

async fn open_session(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: OpenSessionBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let location_id = match parse_encoded_i64(body.location_id, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let staff_id = match parse_encoded_i64(body.staff_id, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = OpenSessionRequest {
        location_id,
        staff_id,
        opening_float: body.opening_float,
    };
    let violations = validate_open_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id =
        match require_session_permission(&service, &auth_user, "pos:orders:create").await {
            Ok(id) => id,
            Err(response) => return response,
        };
    let location_id = req.location_id.unwrap_or(0);
    if !has_scoped_app_permission(
        &auth_user,
        APP_POS,
        "pos:orders:create",
        "pos_location",
        &location_id.to_string(),
    ) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let id = match service
        .open(OpenSessionInput {
            owner_id: auth_user.user_id,
            business_id,
            location_id: Some(location_id),
            staff_id: Some(auth_user.user_id),
            opening_float: req.opening_float.unwrap_or(0.0),
        })
        .await
    {
        Ok(id) => id,
        Err(SessionError::SessionAlreadyOpen) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "A register session is already open",
            )
        }
        Err(SessionError::LocationNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Location not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to open session",
            )
        }
    };
    let response = OpenSessionResponse {
        session_id: id,
        message: "Session opened successfully".to_string(),
    };
    json_response(StatusCode::OK, &JsonOpenSessionResponse::from(response))
}

async fn get_session_cash(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = GetSessionCashRequest { id };
    let violations = validate_get_session_cash_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id =
        match require_session_permission(&service, &auth_user, "pos:orders:create").await {
            Ok(id) => id,
            Err(response) => return response,
        };
    let cash = match service.cash(business_id, auth_user.user_id, req.id).await {
        Ok(cash) => cash,
        Err(SessionError::SessionNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Session not found")
        }
        Err(error) => {
            eprintln!(
                "Failed to load session cash for business {business_id} session {id}: {error}"
            );
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load session cash",
            );
        }
    };
    let response = GetSessionCashResponse {
        cash: Some(Box::new(session_cash_payload(cash))),
    };
    json_response(StatusCode::OK, &JsonGetSessionCashResponse::from(response))
}

async fn close_session(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: CloseSessionBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = parse_encoded_i64(body.id, true) {
        return response;
    }
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let raw_counts = body.counts.unwrap_or_default();
    let raw_count_len = raw_counts.len();
    let counts: Vec<CurrencyCount> = raw_counts
        .into_iter()
        .flatten()
        .map(|count| CurrencyCount {
            currency: count.currency.unwrap_or_default(),
            counted: count.counted.unwrap_or(0.0),
        })
        .collect();
    let req = CloseSessionRequest {
        closing_float: body.closing_float,
        id,
        counts,
    };
    let violations = validate_close_request(&req, raw_count_len);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id =
        match require_session_permission(&service, &auth_user, "pos:orders:create").await {
            Ok(id) => id,
            Err(response) => return response,
        };
    let mut domain_counts = Vec::with_capacity(req.counts.len());
    for count in &req.counts {
        let counted = match CurrencyAmount::from_float64(count.counted) {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "A count has more decimals than its currency takes",
                )
            }
        };
        domain_counts.push(crate::domain::CurrencyCount {
            currency: count.currency.clone(),
            counted,
        });
    }
    let recorded = match service
        .close(CloseSessionInput {
            id: req.id,
            owner_id: auth_user.user_id,
            business_id,
            staff_id: auth_user.user_id,
            closing_float: req.closing_float.unwrap_or(0.0),
            counts: domain_counts,
            expected_cash: 0,
            close_counts: Vec::new(),
        })
        .await
    {
        Ok(counts) => counts,
        Err(SessionError::SessionNotFound) => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "Session not found or already closed",
            )
        }
        Err(SessionError::InvalidClose(message)) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, &message)
        }
        Err(error) => {
            eprintln!("Failed to close session for business {business_id} session {id}: {error}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to close session",
            );
        }
    };
    let response = CloseSessionResponse {
        message: "Session closed successfully".to_string(),
        counts: recorded
            .into_iter()
            .map(|count| CloseCurrencyCount {
                currency: count.currency,
                expected: count.expected.float64(),
                counted: count.counted.map(|value| value.float64()),
                difference: count.difference.map(|value| value.float64()),
            })
            .collect(),
    };
    json_response(StatusCode::OK, &JsonCloseSessionResponse::from(response))
}

#[cfg(test)]
mod tests;
