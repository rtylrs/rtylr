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
    CloseCurrencyCount, CloseSessionRequest, CloseSessionResponse, CurrencyCount, CurrentSession,
    DrawerCurrencyCash, GetSessionCashRequest, GetSessionCashResponse, ListSessionsResponse,
    OpenSessionRequest, OpenSessionResponse, Session as ContractSession,
    SessionCash as ContractSessionCash, SessionMovementTotal,
};

use crate::application::{CloseTarget, SessionsService};
use crate::domain::{
    CloseSessionInput, CurrencyAmount, OpenSessionInput, Session, SessionCash, SessionError,
};

const MAX_REQUEST_BODY_BYTES: usize = 8 << 20;
const MAX_CLOSE_COUNTS: usize = 200;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<SessionsService>) -> Router {
    Router::new()
        .route("/pos/session/v1/sessions", get(list_sessions))
        .route("/pos/session/v1/sessions/current", get(get_current_session))
        .route(
            "/pos/session/v1/sessions/open",
            axum::routing::post(open_session),
        )
        .route("/pos/session/v1/sessions/{id}/cash", get(get_session_cash))
        .route(
            "/pos/session/v1/sessions/{id}/count-currencies",
            get(get_session_count_currencies),
        )
        .route(
            "/pos/session/v1/sessions/{id}/close",
            axum::routing::post(close_session),
        )
        .route(
            "/pos/session/v1/sessions/{id}/bound-close",
            axum::routing::post(bound_close_session),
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
    #[serde(skip_serializing_if = "Option::is_none")]
    replayed: Option<bool>,
}

impl From<CloseSessionResponse> for JsonCloseSessionResponse {
    fn from(response: CloseSessionResponse) -> Self {
        Self {
            message: response.message,
            replayed: response.replayed,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    movement_totals: Vec<SessionMovementTotal>,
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
            movement_totals: cash.movement_totals,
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
        movement_totals: cash
            .movement_totals
            .into_iter()
            .map(|row| SessionMovementTotal {
                currency: row.currency,
                kind: row.kind,
                payment_method: row.payment_method,
                amount: row.amount,
            })
            .collect(),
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
    if raw_count_len > MAX_CLOSE_COUNTS {
        violations.push(format!("counts must have at most {MAX_CLOSE_COUNTS} items"));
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
        .map_err(|error| {
            eprintln!("Failed to resolve business for session permission {permission}: {error}");
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        })
}

// The generated serializer omits false. A missing flag cannot establish an empty till.
#[derive(Serialize)]
struct JsonCurrentSessionResponse {
    has_open_session: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<CurrentSession>,
}

async fn get_current_session(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id =
        match require_session_permission(&service, &auth_user, "pos:orders:create").await {
            Ok(id) => id,
            Err(response) => return response,
        };
    let session = match service.current(business_id, &auth_user).await {
        Ok(session) => session,
        Err(SessionError::PermissionDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(SessionError::MultipleOpenSessions) => {
            return onekit_error_response(StatusCode::CONFLICT, "Multiple open sessions")
        }
        Err(error) => {
            eprintln!("Failed to load current session for business {business_id}: {error}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load current session",
            );
        }
    };
    let mut response = json_response(
        StatusCode::OK,
        &JsonCurrentSessionResponse {
            has_open_session: session.is_some(),
            session: session.map(|row| CurrentSession {
                id: row.id,
                location_id: row.location_id,
                opened_at: format_optional_time(row.opened_at),
            }),
        },
    );
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("private, no-store"),
    );
    response
}

async fn list_sessions(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let Some(locations) = auth_user.pos_location_scope("pos:orders:view") else {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    };
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(error) => {
            eprintln!("Failed to resolve business for session list: {error}");
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
        }
    };
    let sessions = match service.list(business_id, locations).await {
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
            any_location: auth_user.runs_every_pos_location(),
        })
        .await
    {
        Ok(id) => id,
        Err(SessionError::PermissionDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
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

async fn drawer_request(
    service: &SessionsService,
    auth_user: &AuthUser,
    raw_id: &str,
) -> Result<(i64, i64), Response> {
    let id = parse_path_id(raw_id)?;
    let violations = validate_get_session_cash_request(&GetSessionCashRequest { id });
    if !violations.is_empty() {
        return Err(validation_error_response(violations));
    }
    let business_id = require_session_permission(service, auth_user, "pos:orders:create").await?;
    Ok((business_id, id))
}

// The generated serializers omit zero precision and empty arrays. Both matter for a blind count.
#[derive(Serialize)]
struct JsonCountCurrency {
    currency: String,
    minor_units: i32,
}

#[derive(Serialize)]
struct JsonCountCurrencies {
    base_currency: JsonCountCurrency,
    other_currencies: Vec<JsonCountCurrency>,
}

async fn get_session_count_currencies(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let (business_id, id) = match drawer_request(&service, &auth_user, &raw_id).await {
        Ok(ids) => ids,
        Err(response) => return response,
    };
    let currencies = match service.count_currencies(business_id, &auth_user, id).await {
        Ok(currencies) => currencies,
        Err(error) => return drawer_error(business_id, id, error),
    };
    let describe = |currency: String| JsonCountCurrency {
        minor_units: crate::domain::minor_units(&currency),
        currency,
    };
    json_response(
        StatusCode::OK,
        &JsonCountCurrencies {
            base_currency: describe(currencies.base_currency),
            other_currencies: currencies
                .other_currencies
                .into_iter()
                .map(describe)
                .collect(),
        },
    )
}

fn drawer_error(business_id: i64, id: i64, error: SessionError) -> Response {
    match error {
        SessionError::PermissionDenied => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        SessionError::SessionNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Session not found")
        }
        error => {
            eprintln!(
                "Failed to load session cash for business {business_id} session {id}: {error}"
            );
            onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load session cash",
            )
        }
    }
}

async fn get_session_cash(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let (business_id, id) = match drawer_request(&service, &auth_user, &raw_id).await {
        Ok(ids) => ids,
        Err(response) => return response,
    };
    let cash = match service.cash(business_id, &auth_user, id).await {
        Ok(cash) => cash,
        Err(error) => return drawer_error(business_id, id, error),
    };
    let response = GetSessionCashResponse {
        cash: Some(Box::new(session_cash_payload(cash))),
    };
    json_response(StatusCode::OK, &JsonGetSessionCashResponse::from(response))
}

// Ordinary serde structs also accept positional arrays. Require named JSON fields.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonObject<T> {
    #[serde(flatten)]
    value: T,
}

// The legacy decoder defaults absent counts to zero. A bound submission must
// distinguish omission of a currency from a deliberate zero count.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundCount {
    currency: String,
    counted: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundCloseBody {
    #[serde(default, deserialize_with = "supplied_id")]
    id: Option<String>,
    mode: String,
    expected_staff_id: String,
    locationless: bool,
    #[serde(default, deserialize_with = "supplied_id")]
    expected_location_id: Option<String>,
    #[serde(default, deserialize_with = "supplied_id")]
    terminal_id: Option<String>,
    closing_float: f64,
    #[serde(default)]
    counts: Vec<JsonObject<BoundCount>>,
}

fn supplied_id<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Option<String>, D::Error> {
    String::deserialize(decoder).map(Some)
}

fn canonical_id(raw: &str) -> Option<i64> {
    raw.parse::<i64>()
        .ok()
        .filter(|id| *id > 0 && id.to_string() == raw)
}

async fn bound_close_session(
    State(service): State<Arc<SessionsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let invalid = || onekit_error_response(StatusCode::BAD_REQUEST, "invalid bound close request");
    let Some(id) = canonical_id(&raw_id) else {
        return invalid();
    };
    let mut headers = request.headers().get_all("x-business-id").iter();
    let Some(business_id) = headers
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(canonical_id)
        .filter(|_| headers.next().is_none())
    else {
        return invalid();
    };
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let Ok(JsonObject { value: body }) =
        serde_json::from_slice::<JsonObject<BoundCloseBody>>(&bytes)
    else {
        return invalid();
    };
    if body.id.is_some_and(|value| value != raw_id) {
        return invalid();
    }
    let Some(staff_id) = canonical_id(&body.expected_staff_id) else {
        return invalid();
    };
    if staff_id != auth_user.user_id {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let location = match (body.locationless, body.expected_location_id) {
        (true, None) => None,
        (false, Some(value)) => match canonical_id(&value) {
            Some(id) => Some(id),
            None => return invalid(),
        },
        _ => return invalid(),
    };
    let terminal_id = match body.terminal_id.as_deref().map(canonical_id) {
        Some(None) => return invalid(),
        Some(id) => id,
        None => None,
    };
    let target = match body.mode.as_str() {
        "verified_current" => CloseTarget::VerifiedCurrent(location),
        "closed_only" => CloseTarget::ClosedOnly(location),
        _ => return invalid(),
    };
    let req = CloseSessionRequest {
        id,
        closing_float: Some(body.closing_float),
        counts: body
            .counts
            .into_iter()
            .map(|JsonObject { value: count }| CurrencyCount {
                currency: count.currency,
                counted: count.counted,
            })
            .collect(),
    };
    submit_close(
        service,
        auth_user,
        &req,
        req.counts.len(),
        target,
        Some(business_id),
        terminal_id,
    )
    .await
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
    submit_close(
        service,
        auth_user,
        &req,
        raw_count_len,
        CloseTarget::Legacy,
        None,
        None,
    )
    .await
}

async fn submit_close(
    service: Arc<SessionsService>,
    auth_user: AuthUser,
    req: &CloseSessionRequest,
    raw_count_len: usize,
    target: CloseTarget,
    pinned_business_id: Option<i64>,
    terminal_id: Option<i64>,
) -> Response {
    let id = req.id;
    let violations = validate_close_request(req, raw_count_len);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id =
        match require_session_permission(&service, &auth_user, "pos:orders:create").await {
            Ok(id) => id,
            Err(response) => return response,
        };
    if pinned_business_id.is_some_and(|pinned| pinned != business_id) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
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
        .close_for(
            &auth_user,
            CloseSessionInput {
                id: req.id,
                owner_id: auth_user.user_id,
                business_id,
                staff_id: auth_user.user_id,
                closing_float: req.closing_float.unwrap_or(0.0),
                counts: domain_counts,
                terminal_id,
            },
            target,
        )
        .await
    {
        Ok(outcome) => outcome,
        Err(SessionError::PermissionDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(SessionError::SessionNotFound) => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "Session not found or already closed",
            )
        }
        Err(SessionError::MultipleOpenSessions) => {
            return onekit_error_response(StatusCode::CONFLICT, "Multiple open sessions")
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
        replayed: match target {
            CloseTarget::Legacy => recorded.replayed.then_some(true),
            _ => Some(recorded.replayed),
        },
        counts: recorded
            .counts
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
