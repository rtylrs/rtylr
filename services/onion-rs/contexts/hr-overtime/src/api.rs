use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, parse_query_i64,
    validation_error_response,
};
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::hr::overtime::v1::types::{
    ApproveOvertimeBody, ApproveOvertimeResponse, CreateOvertimeRequestRequest,
    CreateOvertimeRequestResponse, ListOvertimeRequestsRequest, ListOvertimeRequestsResponse,
    OvertimeRequestPayload,
};

use crate::application::OvertimeService;
use crate::domain::{
    parse_date_strict, validate_overtime_decision, ListOvertimeRequestsParams,
    OvertimeConfigRecord, OvertimeError, OvertimeRequestRecord,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

#[derive(Debug, Default, Deserialize)]
struct UpsertOvertimeConfigRequest {
    #[serde(default, rename = "daily_threshold_minutes")]
    daily_threshold_minutes: i32,
    #[serde(default, rename = "default_multiplier")]
    default_multiplier: f64,
    #[serde(default, rename = "auto_detect_enabled")]
    auto_detect_enabled: bool,
}

#[derive(Debug, Serialize)]
struct GetOvertimeConfigResponse {
    daily_threshold_minutes: i32,
    default_multiplier: f64,
    auto_detect_enabled: bool,
}

#[derive(Debug, Serialize)]
struct UpsertOvertimeConfigResponse {
    success: bool,
}

pub fn router(service: Arc<OvertimeService>) -> Router {
    Router::new()
        .route(
            "/hr/overtime/v1/requests",
            get(list_overtime_requests).post(create_overtime_request),
        )
        .route(
            "/hr/overtime/v1/requests/{overtime_request_id}/approve",
            axum::routing::patch(approve_overtime),
        )
        .route(
            "/hr/overtime/config",
            get(get_overtime_config).put(upsert_overtime_config),
        )
        .with_state(service)
}

fn unix_or_zero(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn overtime_payload(record: OvertimeRequestRecord) -> OvertimeRequestPayload {
    OvertimeRequestPayload {
        id: Some(record.id),
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        date: record.date,
        planned_extra_minutes: record.planned_extra_minutes,
        reason: record.reason,
        status: record.status,
        current_approval_level: record.current_approval_level,
        approved_by: if record.approved_by == 0 {
            None
        } else {
            Some(record.approved_by)
        },
        multiplier_applied: if record.multiplier_applied == 0.0 {
            None
        } else {
            Some(record.multiplier_applied)
        },
        created_at: unix_or_zero(record.created_at),
        updated_at: unix_or_zero(record.updated_at),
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

fn decode_optional_body<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<Option<T>, Response> {
    if is_empty_json(bytes) {
        return Ok(None);
    }
    serde_json::from_slice::<Option<T>>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_path_i64(raw: &str, field: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid path parameter {field}: must be an integer"),
        )
    })
}

fn parse_optional_query_i64(raw_query: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    if first_query_value(raw_query, key).is_none() {
        return Ok(None);
    }
    parse_query_i64(raw_query, key).map(Some)
}

fn require_authenticated(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(())
}

async fn resolve_business(
    service: &OvertimeService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_overtime_requests(
    State(service): State<Arc<OvertimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let _ = ListOvertimeRequestsRequest::default();
    let employee_id = match parse_optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Some(employee_id) = employee_id {
        if employee_id <= 0 {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "employee_id must be greater than 0",
            );
        }
    }
    let status = first_query_value(raw_query.as_deref(), "status").and_then(|status| {
        let normalized = status.trim().to_lowercase();
        if normalized.is_empty() {
            None
        } else {
            Some(normalized)
        }
    });

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (requests, total) = match service
        .list_overtime_requests(
            business_id,
            ListOvertimeRequestsParams {
                employee_id,
                status,
                limit: 20,
                offset: 0,
            },
        )
        .await
    {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list overtime requests",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListOvertimeRequestsResponse {
            requests: requests.into_iter().map(overtime_payload).collect(),
            total,
            limit: 20,
            offset: 0,
        },
    )
}

async fn create_overtime_request(
    State(service): State<Arc<OvertimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateOvertimeRequestRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };

    let mut violations = Vec::new();
    match req.employee_id {
        None => violations.push("employee_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("employee_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.date.is_empty() {
        violations.push("date is required".to_string());
    }
    match req.planned_extra_minutes {
        None => violations.push("planned_extra_minutes is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("planned_extra_minutes must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.reason.is_empty() {
        violations.push("reason is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let employee_id = req.employee_id.unwrap_or(0);
    let date = req.date;
    let planned_extra_minutes = req.planned_extra_minutes.unwrap_or(0);
    if employee_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    if date.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date is required");
    }
    if NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date must be in YYYY-MM-DD format");
    }
    if planned_extra_minutes <= 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "planned_extra_minutes must be greater than 0",
        );
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .create_overtime_request(
            &auth_user,
            business_id,
            auth_user.user_id,
            OvertimeRequestRecord {
                employee_id,
                date,
                planned_extra_minutes,
                reason: req.reason,
                ..Default::default()
            },
        )
        .await
    {
        Ok(created) => created,
        Err(OvertimeError::AccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create overtime request",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateOvertimeRequestResponse {
            request: Some(Box::new(overtime_payload(created))),
        },
    )
}

async fn approve_overtime(
    State(service): State<Arc<OvertimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<ApproveOvertimeBody>> = match decode_optional_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let request_id = match parse_path_i64(&raw_id, "overtime_request_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if request_id <= 0 {
        return validation_error_response(vec![
            "overtime_request_id must be greater than 0".to_string()
        ]);
    }

    let approved = body.as_ref().map(|body| body.approved).unwrap_or(false);
    let multiplier = body
        .as_ref()
        .and_then(|body| body.multiplier_applied)
        .unwrap_or(0.0);
    let rejection_reason = body
        .as_ref()
        .and_then(|body| body.rejection_reason.clone())
        .unwrap_or_default();

    if request_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "request_id is required");
    }
    if validate_overtime_decision(approved, &rejection_reason).is_err() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "rejection reason is required when rejecting an overtime request",
        );
    }
    let rejection_reason = rejection_reason.trim().to_string();

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let result = if approved {
        service
            .approve_overtime(&auth_user, business_id, request_id, multiplier)
            .await
    } else {
        service
            .reject_overtime(&auth_user, business_id, request_id, &rejection_reason)
            .await
    };
    if let Err(error) = result {
        return match error {
            OvertimeError::RequestNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Overtime request not found")
            }
            OvertimeError::ApprovalChainNotConfigured => onekit_error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Approval chain not configured for overtime requests",
            ),
            OvertimeError::RequestNotPending => onekit_error_response(
                StatusCode::CONFLICT,
                "Overtime request has already been processed",
            ),
            OvertimeError::AccessDenied
            | OvertimeError::ApproverNotAllowed
            | OvertimeError::SelfApproval => {
                onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
            }
            OvertimeError::ConfigNotFound => onekit_error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Overtime configuration is required before approval",
            ),
            _ => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to process overtime approval",
            ),
        };
    }
    json_response(StatusCode::OK, &ApproveOvertimeResponse { success: true })
}

async fn get_overtime_config(
    State(service): State<Arc<OvertimeService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.get_overtime_config(business_id).await {
        Ok(cfg) => json_response(
            StatusCode::OK,
            &GetOvertimeConfigResponse {
                daily_threshold_minutes: cfg.daily_threshold_minutes,
                default_multiplier: cfg.default_multiplier,
                auto_detect_enabled: cfg.auto_detect_enabled,
            },
        ),
        Err(OvertimeError::ConfigNotFound) => json_response(
            StatusCode::OK,
            &GetOvertimeConfigResponse {
                daily_threshold_minutes: 480,
                default_multiplier: 1.5,
                auto_detect_enabled: false,
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get overtime config",
        ),
    }
}

async fn upsert_overtime_config(
    State(service): State<Arc<OvertimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpsertOvertimeConfigRequest = if is_empty_json(&bytes) {
        UpsertOvertimeConfigRequest::default()
    } else {
        match serde_json::from_slice::<UpsertOvertimeConfigRequest>(&bytes) {
            Ok(value) => value,
            Err(_) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"),
        }
    };
    if req.daily_threshold_minutes <= 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "daily_threshold_minutes must be greater than 0",
        );
    }
    if req.default_multiplier <= 0.0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "default_multiplier must be greater than 0",
        );
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .upsert_overtime_config(
            &auth_user,
            business_id,
            auth_user.user_id,
            OvertimeConfigRecord {
                daily_threshold_minutes: req.daily_threshold_minutes,
                default_multiplier: req.default_multiplier,
                auto_detect_enabled: req.auto_detect_enabled,
                ..Default::default()
            },
        )
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpsertOvertimeConfigResponse { success: true },
        ),
        Err(OvertimeError::AccessDenied) => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update overtime config",
        ),
    }
}
