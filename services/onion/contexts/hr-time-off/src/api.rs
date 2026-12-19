use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use chrono::{NaiveDate, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};

use crate::application::TimeOffService;
use crate::domain::{type_label, TimeOffApprovalInput, TimeOffError, TimeOffInput, TimeOffRequest};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<TimeOffService>) -> Router {
    Router::new()
        .route("/hr/time-off", get(list_time_off).post(submit_time_off))
        .route("/hr/time-off/approve", post(approve_time_off))
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn can_manage_time_off(auth_user: &AuthUser) -> bool {
    auth_user.user_id > 0 && auth_user.has_app_permission(APP_HR, "hr:time_off:approve")
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large"))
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

fn decode_body<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))
}

async fn resolve_business(service: &TimeOffService, auth_user: &AuthUser) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn format_date_option(value: Option<NaiveDate>) -> String {
    value
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn format_datetime_option(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimeOffEntryDto {
    id: i64,
    staff_id: i64,
    staff_name: String,
    #[serde(rename = "type")]
    request_type: String,
    start_date: String,
    end_date: String,
    reason: String,
    status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    note: String,
    created_at: String,
}

fn to_dto(request: TimeOffRequest) -> TimeOffEntryDto {
    let status = if request.status.is_empty() {
        "pending".to_string()
    } else {
        request.status
    };
    TimeOffEntryDto {
        id: request.id,
        staff_id: request.staff_id,
        staff_name: request.staff_name,
        request_type: type_label(&request.request_type),
        start_date: format_date_option(request.start_date),
        end_date: format_date_option(request.end_date),
        reason: request.reason,
        status,
        note: request.notes,
        created_at: format_datetime_option(request.created_at),
    }
}

async fn list_time_off(
    State(service): State<Arc<TimeOffService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let items = if can_manage_time_off(&auth_user) {
        service.list_time_off_requests(business_id).await
    } else {
        service
            .list_time_off_requests_for_user(business_id, auth_user.user_id)
            .await
    };
    match items {
        Ok(items) => json_response(
            StatusCode::OK,
            &items.into_iter().map(to_dto).collect::<Vec<_>>(),
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to list time off requests",
        ),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubmitTimeOffRequest {
    #[serde(default)]
    staff_id: i64,
    #[serde(default, rename = "staff_id")]
    staff_id_snake: i64,
    #[serde(default)]
    staff_name: String,
    #[serde(rename = "type", default)]
    request_type: String,
    #[serde(default)]
    start_date: String,
    #[serde(default, rename = "start_date")]
    start_date_snake: String,
    #[serde(default)]
    end_date: String,
    #[serde(default, rename = "end_date")]
    end_date_snake: String,
    #[serde(default)]
    days_count: f64,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    note: String,
}

fn submit_staff_id(req: &SubmitTimeOffRequest) -> i64 {
    if req.staff_id != 0 {
        req.staff_id
    } else {
        req.staff_id_snake
    }
}

fn submit_start_date(req: &SubmitTimeOffRequest) -> String {
    if req.start_date.is_empty() {
        req.start_date_snake.clone()
    } else {
        req.start_date.clone()
    }
}

fn submit_end_date(req: &SubmitTimeOffRequest) -> String {
    if req.end_date.is_empty() {
        req.end_date_snake.clone()
    } else {
        req.end_date.clone()
    }
}

fn parse_request_date(raw: &str) -> Option<NaiveDate> {
    if raw.len() != 10 {
        return None;
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()
}

async fn submit_time_off(
    State(service): State<Arc<TimeOffService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: SubmitTimeOffRequest = match decode_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let staff_id = submit_staff_id(&req);
    if staff_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "staffId is required");
    }
    let start_date = submit_start_date(&req);
    let end_date = submit_end_date(&req);
    if start_date.is_empty() || end_date.is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "startDate and endDate are required",
        );
    }
    let start = match parse_request_date(&start_date) {
        Some(value) => value,
        None => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "startDate and endDate must be YYYY-MM-DD",
            )
        }
    };
    let end = match parse_request_date(&end_date) {
        Some(value) => value,
        None => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "startDate and endDate must be YYYY-MM-DD",
            )
        }
    };
    if end < start {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "endDate cannot be before startDate",
        );
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if !can_manage_time_off(&auth_user) {
        let owns = match service
            .staff_belongs_to_user(business_id, auth_user.user_id, staff_id)
            .await
        {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to submit time off request",
                )
            }
        };
        if !owns {
            return permission_denied();
        }
    }
    let notes = if req.notes.is_empty() {
        req.note.clone()
    } else {
        req.notes.clone()
    };
    let normalized_type = match req.request_type.trim().to_lowercase().as_str() {
        "vacation" => "vacation".to_string(),
        "sick" => "sick".to_string(),
        "personal" => "personal".to_string(),
        "unpaid" => "unpaid".to_string(),
        _ => "other".to_string(),
    };
    let mut days_count = req.days_count;
    if days_count <= 0.0 {
        let days = (end - start).num_days() + 1;
        days_count = days as f64;
        if days_count <= 0.0 {
            days_count = 1.0;
        }
    }
    let input = TimeOffInput {
        owner_id: auth_user.user_id,
        business_id,
        staff_id,
        request_type: normalized_type,
        start_date: start_date.clone(),
        end_date: end_date.clone(),
        days_count,
        reason: req.reason.clone(),
        notes: notes.clone(),
    };
    let id = match service.submit_time_off_request(input).await {
        Ok(id) => id,
        Err(TimeOffError::StaffNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Staff member not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to submit time off request",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &TimeOffEntryDto {
            id,
            staff_id,
            staff_name: req.staff_name,
            request_type: type_label(&req.request_type),
            start_date,
            end_date,
            reason: req.reason,
            status: "pending".to_string(),
            note: notes,
            created_at: Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        },
    )
}

#[derive(Debug, Default, Deserialize)]
struct ApproveTimeOffRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    status: String,
    #[serde(default)]
    notes: String,
}

#[derive(Serialize)]
struct ApproveTimeOffResponse {
    success: bool,
}

async fn approve_time_off(
    State(service): State<Arc<TimeOffService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: ApproveTimeOffRequest = match decode_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "id is required");
    }
    if req.status != "approved" && req.status != "rejected" {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "status must be 'approved' or 'rejected'",
        );
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let input = TimeOffApprovalInput {
        id: req.id,
        status: req.status,
        approved_by: auth_user.user_id,
        notes: req.notes,
    };
    match service.approve_time_off_request(business_id, input).await {
        Ok(()) => json_response(StatusCode::OK, &ApproveTimeOffResponse { success: true }),
        Err(TimeOffError::NotPending) => onekit_error_response(
            StatusCode::CONFLICT,
            "Time off request not found or already decided",
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update time off request",
        ),
    }
}
