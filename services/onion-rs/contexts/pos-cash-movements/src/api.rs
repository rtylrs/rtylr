use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i64, validation_error_response,
};
use voxie_contracts::contracts::pos::cash::v1::types::{
    CashAdjustRequest, CashAdjustResponse, CashDropRequest, CashDropResponse, CashMovement,
    CashPickupRequest, CashPickupResponse, ListCashMovementsRequest, ListCashMovementsResponse,
};

use crate::application::CashMovementsService;
use crate::domain::CreateCashMovementInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<CashMovementsService>) -> Router {
    Router::new()
        .route("/pos/cash/v1/movements", get(list_cash_movements))
        .route("/pos/cash/v1/drop", axum::routing::post(cash_drop))
        .route("/pos/cash/v1/pickup", axum::routing::post(cash_pickup))
        .route("/pos/cash/v1/adjust", axum::routing::post(cash_adjust))
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

fn require_cash_permission(auth_user: &AuthUser, permission: &str) -> Result<(), Response> {
    if auth_user.has_app_permission(APP_POS, permission) && auth_user.has_any_app_scope(APP_POS) {
        Ok(())
    } else {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ))
    }
}

async fn resolve_business(
    service: &CashMovementsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn validate_movement_fields(
    branch_id: Option<i64>,
    terminal_id: Option<i64>,
    session_id: Option<i64>,
    employee_id: Option<i64>,
    amount: Option<f64>,
    reason: &str,
) -> Vec<String> {
    let mut violations = Vec::new();
    match branch_id {
        None => violations.push("branch_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("branch_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match terminal_id {
        None => violations.push("terminal_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("terminal_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match session_id {
        None => violations.push("session_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("session_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match employee_id {
        None => violations.push("employee_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("employee_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match amount {
        None => violations.push("amount is required".to_string()),
        Some(value) if value <= 0.0 => violations.push("amount must be greater than 0".to_string()),
        Some(_) => {}
    }
    if reason.is_empty() {
        violations.push("reason is required".to_string());
    }
    violations
}

fn build_input(
    business_id: i64,
    auth_user: &AuthUser,
    branch_id: Option<i64>,
    terminal_id: Option<i64>,
    session_id: Option<i64>,
    amount: Option<f64>,
    reason: &str,
    approved: bool,
) -> CreateCashMovementInput {
    CreateCashMovementInput {
        business_id,
        branch_id: branch_id.unwrap_or(0),
        terminal_id: terminal_id.filter(|value| *value != 0),
        session_id: session_id.unwrap_or(0),
        employee_id: auth_user.user_id,
        movement_type: String::new(),
        amount: amount.unwrap_or(0.0),
        reason: if reason.is_empty() {
            None
        } else {
            Some(reason.to_string())
        },
        approved_by: if approved {
            Some(auth_user.user_id)
        } else {
            None
        },
    }
}

async fn list_cash_movements(
    State(service): State<Arc<CashMovementsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let session_id = match parse_query_i64(raw_query.as_deref(), "session_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = if raw_query
        .as_deref()
        .and_then(|raw| {
            url::form_urlencoded::parse(raw.as_bytes()).find(|(key, _)| key == "session_id")
        })
        .is_some()
    {
        ListCashMovementsRequest {
            session_id: Some(session_id),
        }
    } else {
        ListCashMovementsRequest { session_id: None }
    };
    if req.session_id.is_none() {
        return validation_error_response(vec!["session_id is required".to_string()]);
    }
    if req.session_id.unwrap_or(0) <= 0 {
        return validation_error_response(vec!["session_id must be greater than 0".to_string()]);
    }
    if let Err(response) = require_cash_permission(&auth_user, "pos:cash:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let movements = match service
        .list_by_session(business_id, req.session_id.unwrap_or(0))
        .await
    {
        Ok(movements) => movements,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list cash movements",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListCashMovementsResponse {
            movements: movements
                .into_iter()
                .map(|movement| CashMovement {
                    id: movement.id,
                    business_id: movement.business_id,
                    branch_id: movement.branch_id,
                    terminal_id: movement.terminal_id,
                    session_id: movement.session_id,
                    employee_id: movement.employee_id,
                    r#type: movement.movement_type,
                    amount: movement.amount_cents as f64 / 100.0,
                    reason: movement.reason,
                    approved_by: movement.approved_by,
                    created_at: format_time(movement.created_at),
                    ..Default::default()
                })
                .collect(),
        },
    )
}

async fn cash_drop(
    State(service): State<Arc<CashMovementsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CashDropRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_movement_fields(
        req.branch_id,
        req.terminal_id,
        req.session_id,
        req.employee_id,
        req.amount,
        &req.reason,
    );
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_cash_permission(&auth_user, "pos:cash:drop") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = build_input(
        business_id,
        &auth_user,
        req.branch_id,
        req.terminal_id,
        req.session_id,
        req.amount,
        &req.reason,
        false,
    );
    let id = match service.cash_drop(input).await {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create cash drop",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CashDropResponse {
            movement_id: id,
            message: "Cash drop recorded successfully".to_string(),
        },
    )
}

async fn cash_pickup(
    State(service): State<Arc<CashMovementsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CashPickupRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_movement_fields(
        req.branch_id,
        req.terminal_id,
        req.session_id,
        req.employee_id,
        req.amount,
        &req.reason,
    );
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_cash_permission(&auth_user, "pos:cash:pickup") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = build_input(
        business_id,
        &auth_user,
        req.branch_id,
        req.terminal_id,
        req.session_id,
        req.amount,
        &req.reason,
        false,
    );
    let id = match service.cash_pickup(input).await {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create cash pickup",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CashPickupResponse {
            movement_id: id,
            message: "Cash pickup recorded successfully".to_string(),
        },
    )
}

async fn cash_adjust(
    State(service): State<Arc<CashMovementsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CashAdjustRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_movement_fields(
        req.branch_id,
        req.terminal_id,
        req.session_id,
        req.employee_id,
        req.amount,
        &req.reason,
    );
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_cash_permission(&auth_user, "pos:cash:approve") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.reason.trim().is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "reason is required for adjustments",
        );
    }
    let input = build_input(
        business_id,
        &auth_user,
        req.branch_id,
        req.terminal_id,
        req.session_id,
        req.amount,
        &req.reason,
        true,
    );
    let id = match service.cash_adjust(input).await {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create cash adjustment",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CashAdjustResponse {
            movement_id: id,
            message: "Cash adjustment recorded successfully".to_string(),
        },
    )
}
