use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::NaiveDate;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
    validation_error_response,
};
use serde::Serialize;
use voxie_contracts::contracts::hr::leave::v1::types::{
    ApproveLeaveBody, ApproveLeaveRequest, ApproveLeaveResponse, CancelLeaveRequestRequest,
    CancelLeaveResponse, CreateLeaveRequestRequest, CreateLeaveRequestResponse,
    CreateLeaveTypeRequest, CreateLeaveTypeResponse, LeaveBalancePayload, LeaveRequestPayload,
    LeaveTypePayload, ListLeaveBalancesResponse, ListLeaveRequestsResponse, ListLeaveTypesResponse,
    UpdateLeaveTypeBody, UpdateLeaveTypeRequest, UpdateLeaveTypeResponse,
};

use crate::application::{leave_balance_refusal, LeaveService};
use crate::domain::{
    is_valid_accrual_rule, validate_leave_type, LeaveBalanceRecord, LeaveCalendarParams,
    LeaveError, LeaveRequestRecord, LeaveTypePatch, LeaveTypeRecord,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const LEAVE_BALANCES_PAGE_LIMIT: i32 = 500;

pub fn router(service: Arc<LeaveService>) -> Router {
    Router::new()
        .route(
            "/hr/leave/v1/requests",
            get(list_leave_requests).post(create_leave_request),
        )
        .route(
            "/hr/leave/v1/requests/{request_id}/approve",
            axum::routing::patch(approve_leave),
        )
        .route(
            "/hr/leave/v1/requests/{request_id}/cancel",
            axum::routing::patch(cancel_leave_request),
        )
        .route(
            "/hr/leave/v1/types",
            get(list_leave_types).post(create_leave_type),
        )
        .route(
            "/hr/leave/v1/types/{id}",
            axum::routing::put(update_leave_type),
        )
        .route("/hr/leave/v1/balances", get(list_leave_balances))
        .route("/hr/leave/calendar", get(get_leave_calendar))
        .with_state(service)
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn unix_time(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn nonzero_i32(value: i32) -> Option<i32> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn nonzero_i64(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn nonzero_f64(value: f64) -> Option<f64> {
    if value == 0.0 {
        None
    } else {
        Some(value)
    }
}

fn optional_text(value: String) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

#[derive(Serialize)]
struct JsonLeaveType {
    id: String,
    owner_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "is_false")]
    is_paid: bool,
    #[serde(skip_serializing_if = "is_false")]
    requires_approval: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    accrual_rule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accrual_amount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_carryover_days: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min_notice_days: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    requires_documentation_after_days: Option<i32>,
    #[serde(skip_serializing_if = "is_false")]
    is_active: bool,
    created_at: String,
    updated_at: String,
}

impl From<&LeaveTypePayload> for JsonLeaveType {
    fn from(payload: &LeaveTypePayload) -> Self {
        Self {
            id: payload.id.to_string(),
            owner_id: payload.owner_id.to_string(),
            name: payload.name.clone(),
            is_paid: payload.is_paid,
            requires_approval: payload.requires_approval,
            accrual_rule: payload.accrual_rule.clone(),
            accrual_amount: payload.accrual_amount,
            max_carryover_days: nonzero_i32(payload.max_carryover_days),
            min_notice_days: nonzero_i32(payload.min_notice_days),
            requires_documentation_after_days: payload.requires_documentation_after_days,
            is_active: payload.is_active,
            created_at: payload.created_at.to_string(),
            updated_at: payload.updated_at.to_string(),
        }
    }
}

#[derive(Serialize)]
struct JsonLeaveRequest {
    id: String,
    owner_id: String,
    employee_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    employee_name: Option<String>,
    leave_type_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    start_date: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    end_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_days: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_approval_level: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rejection_reason: Option<String>,
    created_at: String,
    updated_at: String,
}

impl From<&LeaveRequestPayload> for JsonLeaveRequest {
    fn from(payload: &LeaveRequestPayload) -> Self {
        Self {
            id: payload.id.to_string(),
            owner_id: payload.owner_id.to_string(),
            employee_id: payload.employee_id.to_string(),
            employee_name: payload.employee_name.clone(),
            leave_type_id: payload.leave_type_id.to_string(),
            start_date: payload.start_date.clone(),
            end_date: payload.end_date.clone(),
            total_days: nonzero_f64(payload.total_days),
            notes: payload.notes.clone(),
            status: payload.status.clone(),
            current_approval_level: nonzero_i32(payload.current_approval_level),
            rejection_reason: payload.rejection_reason.clone(),
            created_at: payload.created_at.to_string(),
            updated_at: payload.updated_at.to_string(),
        }
    }
}

#[derive(Serialize)]
struct JsonLeaveBalance {
    id: String,
    owner_id: String,
    employee_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    employee_name: Option<String>,
    leave_type_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    year: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entitled_days: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    used_days: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pending_days: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remaining_days: Option<f64>,
    created_at: String,
    updated_at: String,
}

impl From<&LeaveBalancePayload> for JsonLeaveBalance {
    fn from(payload: &LeaveBalancePayload) -> Self {
        Self {
            id: payload.id.to_string(),
            owner_id: payload.owner_id.to_string(),
            employee_id: payload.employee_id.to_string(),
            employee_name: payload.employee_name.clone(),
            leave_type_id: payload.leave_type_id.to_string(),
            year: nonzero_i32(payload.year),
            entitled_days: nonzero_f64(payload.entitled_days),
            used_days: nonzero_f64(payload.used_days),
            pending_days: nonzero_f64(payload.pending_days),
            remaining_days: nonzero_f64(payload.remaining_days),
            created_at: payload.created_at.to_string(),
            updated_at: payload.updated_at.to_string(),
        }
    }
}

#[derive(Serialize)]
struct JsonListLeaveRequestsResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    requests: Vec<JsonLeaveRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<i32>,
}

#[derive(Serialize)]
struct JsonListLeaveTypesResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    leave_types: Vec<JsonLeaveType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<i32>,
}

#[derive(Serialize)]
struct JsonListLeaveBalancesResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    balances: Vec<JsonLeaveBalance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<i32>,
}

#[derive(Serialize)]
struct JsonCreateLeaveRequestResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    request: Option<JsonLeaveRequest>,
}

#[derive(Serialize)]
struct JsonCreateLeaveTypeResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    leave_type: Option<JsonLeaveType>,
}

#[derive(Serialize)]
struct JsonUpdateLeaveTypeResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    leave_type: Option<JsonLeaveType>,
}

#[derive(Serialize)]
struct JsonApproveLeaveResponse {
    #[serde(skip_serializing_if = "is_false")]
    success: bool,
}

#[derive(Serialize)]
struct JsonCancelLeaveResponse {
    #[serde(skip_serializing_if = "is_false")]
    success: bool,
}

fn leave_type_payload(record: LeaveTypeRecord) -> LeaveTypePayload {
    LeaveTypePayload {
        id: record.id,
        owner_id: record.owner_id,
        name: record.name,
        is_paid: record.is_paid,
        requires_approval: record.requires_approval,
        accrual_rule: if record.accrual_rule.is_empty() {
            None
        } else {
            Some(record.accrual_rule)
        },
        accrual_amount: if record.accrual_amount > 0.0 {
            Some(record.accrual_amount)
        } else {
            None
        },
        max_carryover_days: record.max_carryover_days,
        min_notice_days: record.min_notice_days,
        requires_documentation_after_days: if record.requires_documentation_after_days != 0 {
            Some(record.requires_documentation_after_days)
        } else {
            None
        },
        is_active: record.is_active,
        created_at: unix_time(record.created_at),
        updated_at: unix_time(record.updated_at),
    }
}

fn leave_request_payload(record: LeaveRequestRecord) -> LeaveRequestPayload {
    LeaveRequestPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        employee_name: optional_text(record.employee_name),
        leave_type_id: record.leave_type_id,
        start_date: record.start_date,
        end_date: record.end_date,
        total_days: record.total_days,
        notes: optional_text(record.notes),
        status: record.status,
        current_approval_level: record.current_approval_level,
        rejection_reason: optional_text(record.rejection_reason),
        created_at: unix_time(record.created_at),
        updated_at: unix_time(record.updated_at),
    }
}

fn leave_balance_payload(record: LeaveBalanceRecord) -> LeaveBalancePayload {
    let remaining = record.entitled_days - record.used_days - record.pending_days;
    LeaveBalancePayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        employee_name: optional_text(record.employee_name),
        leave_type_id: record.leave_type_id,
        year: record.year,
        entitled_days: record.entitled_days,
        used_days: record.used_days,
        pending_days: record.pending_days,
        remaining_days: remaining,
        created_at: unix_time(record.created_at),
        updated_at: unix_time(record.updated_at),
    }
}

fn go_list_leave_requests_response(
    response: &ListLeaveRequestsResponse,
) -> JsonListLeaveRequestsResponse {
    JsonListLeaveRequestsResponse {
        requests: response
            .requests
            .iter()
            .map(JsonLeaveRequest::from)
            .collect(),
        total: nonzero_i64(response.total),
        limit: nonzero_i32(response.limit),
        offset: nonzero_i32(response.offset),
    }
}

fn go_list_leave_types_response(response: &ListLeaveTypesResponse) -> JsonListLeaveTypesResponse {
    JsonListLeaveTypesResponse {
        leave_types: response
            .leave_types
            .iter()
            .map(JsonLeaveType::from)
            .collect(),
        total: nonzero_i64(response.total),
        limit: nonzero_i32(response.limit),
        offset: nonzero_i32(response.offset),
    }
}

fn go_list_leave_balances_response(
    response: &ListLeaveBalancesResponse,
) -> JsonListLeaveBalancesResponse {
    JsonListLeaveBalancesResponse {
        balances: response
            .balances
            .iter()
            .map(JsonLeaveBalance::from)
            .collect(),
        total: nonzero_i64(response.total),
        limit: nonzero_i32(response.limit),
        offset: nonzero_i32(response.offset),
    }
}

fn go_create_leave_request_response(
    response: &CreateLeaveRequestResponse,
) -> JsonCreateLeaveRequestResponse {
    JsonCreateLeaveRequestResponse {
        request: response.request.as_deref().map(JsonLeaveRequest::from),
    }
}

fn go_create_leave_type_response(
    response: &CreateLeaveTypeResponse,
) -> JsonCreateLeaveTypeResponse {
    JsonCreateLeaveTypeResponse {
        leave_type: response.leave_type.as_deref().map(JsonLeaveType::from),
    }
}

fn go_update_leave_type_response(
    response: &UpdateLeaveTypeResponse,
) -> JsonUpdateLeaveTypeResponse {
    JsonUpdateLeaveTypeResponse {
        leave_type: response.leave_type.as_deref().map(JsonLeaveType::from),
    }
}

fn go_approve_leave_response(response: &ApproveLeaveResponse) -> JsonApproveLeaveResponse {
    JsonApproveLeaveResponse {
        success: response.success,
    }
}

fn go_cancel_leave_response(response: &CancelLeaveResponse) -> JsonCancelLeaveResponse {
    JsonCancelLeaveResponse {
        success: response.success,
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
    serde_json::from_slice::<T>(bytes)
        .map(Some)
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

fn parse_optional_query_i32(raw_query: Option<&str>, key: &str) -> Result<Option<i32>, Response> {
    if first_query_value(raw_query, key).is_none() {
        return Ok(None);
    }
    parse_query_i32(raw_query, key).map(Some)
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

fn require_leave_permission(auth_user: &AuthUser, permission: &str) -> Result<(), Response> {
    if auth_user.has_app_permission(APP_HR, permission) && auth_user.has_any_app_scope(APP_HR) {
        Ok(())
    } else {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ))
    }
}

fn can_manage_leave_policy(auth_user: &AuthUser) -> bool {
    if auth_user.is_business_admin() {
        return true;
    }
    if !auth_user.has_any_app_scope(APP_HR) {
        return false;
    }
    auth_user.has_app_permission(APP_HR, "hr:time_off:approve")
        || auth_user.has_app_permission(APP_HR, "hr:employees:manage")
}

async fn resolve_business(service: &LeaveService, auth_user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn validate_create_leave_request(req: &CreateLeaveRequestRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match req.employee_id {
        None => violations.push("employee_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("employee_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match req.leave_type_id {
        None => violations.push("leave_type_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("leave_type_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.start_date.is_empty() {
        violations.push("start_date is required".to_string());
    }
    if req.end_date.is_empty() {
        violations.push("end_date is required".to_string());
    }
    match req.total_days {
        None => violations.push("total_days is required".to_string()),
        Some(value) if value <= 0.0 => {
            violations.push("total_days must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    violations
}

fn validate_create_leave_type(req: &CreateLeaveTypeRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if let Some(value) = req.accrual_amount {
        if value < 0.0 {
            violations.push("accrual_amount must be greater than or equal to 0".to_string());
        }
    }
    match req.max_carryover_days {
        None => violations.push("max_carryover_days is required".to_string()),
        Some(value) if value < 0 => {
            violations.push("max_carryover_days must be greater than or equal to 0".to_string())
        }
        Some(_) => {}
    }
    match req.min_notice_days {
        None => violations.push("min_notice_days is required".to_string()),
        Some(value) if value < 0 => {
            violations.push("min_notice_days must be greater than or equal to 0".to_string())
        }
        Some(_) => {}
    }
    if let Some(value) = req.requires_documentation_after_days {
        if value < 0 {
            violations.push(
                "requires_documentation_after_days must be greater than or equal to 0".to_string(),
            );
        }
    }
    violations
}

fn validate_update_leave_type(id: i64, body: Option<&UpdateLeaveTypeBody>) -> Vec<String> {
    let mut violations = Vec::new();
    if id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = body {
        let mut body_violations = Vec::new();
        if let Some(value) = body.accrual_amount {
            if value < 0.0 {
                body_violations
                    .push("accrual_amount must be greater than or equal to 0".to_string());
            }
        }
        if let Some(value) = body.max_carryover_days {
            if value < 0 {
                body_violations
                    .push("max_carryover_days must be greater than or equal to 0".to_string());
            }
        }
        if let Some(value) = body.min_notice_days {
            if value < 0 {
                body_violations
                    .push("min_notice_days must be greater than or equal to 0".to_string());
            }
        }
        if let Some(value) = body.requires_documentation_after_days {
            if value < 0 {
                body_violations.push(
                    "requires_documentation_after_days must be greater than or equal to 0"
                        .to_string(),
                );
            }
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    violations
}

async fn list_leave_requests(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match parse_optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let status = first_query_value(raw_query.as_deref(), "status");
    let from_date = first_query_value(raw_query.as_deref(), "from_date");
    let to_date = first_query_value(raw_query.as_deref(), "to_date");
    let limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }

    let parsed_from = if let Some(value) = from_date.as_deref() {
        if !value.is_empty() {
            match NaiveDate::parse_from_str(value, "%Y-%m-%d") {
                Ok(date) => Some(date),
                Err(_) => {
                    return onekit_error_response(
                        StatusCode::BAD_REQUEST,
                        "from_date must be in YYYY-MM-DD format",
                    )
                }
            }
        } else {
            None
        }
    } else {
        None
    };
    let parsed_to = if let Some(value) = to_date.as_deref() {
        if !value.is_empty() {
            match NaiveDate::parse_from_str(value, "%Y-%m-%d") {
                Ok(date) => Some(date),
                Err(_) => {
                    return onekit_error_response(
                        StatusCode::BAD_REQUEST,
                        "to_date must be in YYYY-MM-DD format",
                    )
                }
            }
        } else {
            None
        }
    } else {
        None
    };
    if let (Some(from), Some(to)) = (parsed_from, parsed_to) {
        if from > to {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "from_date must not be after to_date",
            );
        }
    }
    let mut effective_limit = limit;
    if effective_limit <= 0 {
        effective_limit = 20;
    }
    if effective_limit > 100 {
        effective_limit = 100;
    }

    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (requests, total) = match service
        .list_leave_requests(
            &auth_user,
            business_id,
            auth_user.user_id,
            crate::domain::ListLeaveRequestsParams {
                employee_id: employee_id.unwrap_or(0),
                status: status.unwrap_or_default(),
                from_date,
                to_date,
                limit: effective_limit,
                offset,
            },
        )
        .await
    {
        Ok(result) => result,
        Err(LeaveError::LeaveAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(error) => {
            eprintln!("Failed to list leave requests for business {business_id}: {error:?}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list leave requests",
            );
        }
    };
    let response = ListLeaveRequestsResponse {
        requests: requests.into_iter().map(leave_request_payload).collect(),
        total,
        limit: effective_limit,
        offset,
    };
    json_response(StatusCode::OK, &go_list_leave_requests_response(&response))
}

async fn create_leave_request(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateLeaveRequestRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_create_leave_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let employee_id = req.employee_id.unwrap_or(0);
    let leave_type_id = req.leave_type_id.unwrap_or(0);
    let start_date = req.start_date.trim().to_string();
    let end_date = req.end_date.trim().to_string();
    if employee_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    if leave_type_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "leave_type_id is required");
    }
    if start_date.is_empty() || end_date.is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "start_date and end_date are required",
        );
    }
    if NaiveDate::parse_from_str(&start_date, "%Y-%m-%d").is_err() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "start_date must be in YYYY-MM-DD format",
        );
    }
    if NaiveDate::parse_from_str(&end_date, "%Y-%m-%d").is_err() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "end_date must be in YYYY-MM-DD format",
        );
    }
    let total_days = req.total_days.unwrap_or(0.0);
    if total_days <= 0.0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "total_days must be greater than 0");
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_leave_permission(&auth_user, "hr:time_off:request") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .create_leave_request(
            &auth_user,
            business_id,
            auth_user.user_id,
            LeaveRequestRecord {
                employee_id,
                leave_type_id,
                start_date,
                end_date,
                total_days,
                notes: req.notes.unwrap_or_default(),
                ..Default::default()
            },
        )
        .await
    {
        Ok(created) => created,
        Err(LeaveError::LeaveAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(LeaveError::LeaveNotConfigured) => {
            return onekit_error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Leave types are not configured. Please configure leave types first.",
            )
        }
        Err(LeaveError::LeaveTypeNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Leave type not found")
        }
        Err(LeaveError::Balance(error)) => {
            return onekit_error_response(StatusCode::CONFLICT, &leave_balance_refusal(&error))
        }
        Err(LeaveError::InsufficientLeaveBalance) => {
            return onekit_error_response(StatusCode::CONFLICT, "Insufficient leave balance")
        }
        Err(LeaveError::LeaveBalanceNotFound) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "Leave balance is not configured for this employee",
            )
        }
        Err(LeaveError::LeaveConflict) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "Leave request overlaps with existing leave",
            )
        }
        Err(LeaveError::InvalidDateRange) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid date range")
        }
        Err(LeaveError::InsufficientNotice) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Insufficient notice period for this leave type",
            )
        }
        Err(error) => {
            eprintln!("Failed to create leave request for business {business_id}: {error:?}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create leave request",
            );
        }
    };
    let response = CreateLeaveRequestResponse {
        request: Some(Box::new(leave_request_payload(created))),
    };
    json_response(StatusCode::OK, &go_create_leave_request_response(&response))
}

async fn approve_leave(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_request_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<ApproveLeaveBody> = match decode_optional_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let request_id = match parse_path_i64(&raw_request_id, "request_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if request_id <= 0 {
        return validation_error_response(vec!["request_id must be greater than 0".to_string()]);
    }
    let _ = ApproveLeaveRequest {
        request_id,
        body: body.clone().map(Box::new),
    };

    let approved = body.as_ref().map(|body| body.approved).unwrap_or(false);
    let rejection_reason = body
        .as_ref()
        .and_then(|body| body.rejection_reason.clone())
        .unwrap_or_default();
    if request_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "request_id is required");
    }
    if !approved && rejection_reason.trim().is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "rejection_reason is required when rejecting a leave request",
        );
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_leave_permission(&auth_user, "hr:time_off:approve") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let result = if approved {
        service
            .approve_leave(&auth_user, business_id, request_id, auth_user.user_id)
            .await
    } else {
        service
            .reject_leave(
                &auth_user,
                business_id,
                request_id,
                auth_user.user_id,
                &rejection_reason,
            )
            .await
    };
    if let Err(error) = result {
        return match error {
            LeaveError::LeaveRequestNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Leave request not found")
            }
            LeaveError::LeaveRequestNotPending => onekit_error_response(
                StatusCode::CONFLICT,
                "Leave request has already been processed",
            ),
            LeaveError::ApprovalChainNotConfigured => onekit_error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Approval chain not configured for leave requests",
            ),
            LeaveError::LeaveAccessDenied
            | LeaveError::LeaveApproverNotAllowed
            | LeaveError::LeaveSelfApproval => {
                onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
            }
            _ => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to process leave approval",
            ),
        };
    }
    let response = ApproveLeaveResponse { success: true };
    json_response(StatusCode::OK, &go_approve_leave_response(&response))
}

async fn cancel_leave_request(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_request_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let _decoded: CancelLeaveRequestRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let request_id = match parse_path_i64(&raw_request_id, "request_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if request_id <= 0 {
        return validation_error_response(vec!["request_id must be greater than 0".to_string()]);
    }
    if request_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "request_id is required");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .cancel_leave_request(business_id, auth_user.user_id, request_id)
        .await
    {
        Ok(()) => {
            let response = CancelLeaveResponse { success: true };
            json_response(StatusCode::OK, &go_cancel_leave_response(&response))
        }
        Err(LeaveError::LeaveRequestNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Leave request not found")
        }
        Err(LeaveError::LeaveRequestNotPending) => onekit_error_response(
            StatusCode::CONFLICT,
            "Leave request has already been processed",
        ),
        Err(LeaveError::LeaveAccessDenied) => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to cancel leave request",
        ),
    }
}

async fn list_leave_types(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let limit = 20;
    let offset = 0;
    let (types, total) = match service
        .list_leave_types(
            business_id,
            crate::domain::ListLeaveTypesParams { limit, offset },
        )
        .await
    {
        Ok(result) => result,
        Err(LeaveError::LeaveNotConfigured) => {
            let response = ListLeaveTypesResponse {
                leave_types: Vec::new(),
                total: 0,
                limit,
                offset,
            };
            return json_response(StatusCode::OK, &go_list_leave_types_response(&response));
        }
        Err(error) => {
            eprintln!("Failed to list leave types for business {business_id}: {error:?}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list leave types",
            );
        }
    };
    let response = ListLeaveTypesResponse {
        leave_types: types.into_iter().map(leave_type_payload).collect(),
        total,
        limit,
        offset,
    };
    json_response(StatusCode::OK, &go_list_leave_types_response(&response))
}

async fn create_leave_type(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: CreateLeaveTypeRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_create_leave_type(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    req.name = req.name.trim().to_string();
    req.accrual_rule = req.accrual_rule.map(|value| value.trim().to_lowercase());
    let record = LeaveTypeRecord {
        name: req.name.clone(),
        accrual_rule: req.accrual_rule.clone().unwrap_or_default(),
        accrual_amount: req.accrual_amount.unwrap_or(0.0),
        max_carryover_days: req.max_carryover_days.unwrap_or(0),
        min_notice_days: req.min_notice_days.unwrap_or(0),
        requires_documentation_after_days: req.requires_documentation_after_days.unwrap_or(0),
        ..Default::default()
    };
    match validate_leave_type(&record) {
        Ok(()) => {}
        Err(LeaveError::InvalidAccrualRule) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "accrual_rule must be none, monthly, or annual",
            )
        }
        Err(LeaveError::NegativeAccrual) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "accrual_amount must be non-negative",
            )
        }
        Err(_) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
        }
    }
    if req.max_carryover_days.unwrap_or(0) < 0
        || req.min_notice_days.unwrap_or(0) < 0
        || req.requires_documentation_after_days.unwrap_or(0) < 0
    {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "leave policy day limits must be non-negative",
        );
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if !can_manage_leave_policy(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .create_leave_type(
            business_id,
            LeaveTypeRecord {
                name: record.name,
                is_paid: req.is_paid,
                requires_approval: req.requires_approval,
                accrual_rule: record.accrual_rule,
                accrual_amount: record.accrual_amount,
                max_carryover_days: record.max_carryover_days,
                min_notice_days: record.min_notice_days,
                requires_documentation_after_days: record.requires_documentation_after_days,
                ..Default::default()
            },
        )
        .await
    {
        Ok(created) => created,
        Err(LeaveError::InvalidAccrualRule)
        | Err(LeaveError::NegativeAccrual)
        | Err(LeaveError::NegativeLeavePolicyLimit)
        | Err(LeaveError::EmptyLeaveTypeName) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "invalid leave policy")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create leave type",
            )
        }
    };
    let response = CreateLeaveTypeResponse {
        leave_type: Some(Box::new(leave_type_payload(created))),
    };
    json_response(StatusCode::OK, &go_create_leave_type_response(&response))
}

async fn update_leave_type(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<UpdateLeaveTypeBody> = match decode_optional_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_update_leave_type(id, body.as_ref());
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let _ = UpdateLeaveTypeRequest {
        id,
        body: body.clone().map(Box::new),
    };

    if id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "id must be greater than zero");
    }
    let mut patch = LeaveTypePatch::default();
    if let Some(body) = &body {
        patch = LeaveTypePatch {
            name: body.name.clone(),
            is_paid: body.is_paid,
            requires_approval: body.requires_approval,
            accrual_rule: body.accrual_rule.clone(),
            accrual_amount: body.accrual_amount,
            max_carryover_days: body.max_carryover_days,
            min_notice_days: body.min_notice_days,
            requires_documentation_after_days: body.requires_documentation_after_days,
            is_active: body.is_active,
        };
    }
    if patch.empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "at least one leave type field is required",
        );
    }
    if let Some(name) = &patch.name {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return onekit_error_response(StatusCode::BAD_REQUEST, "name cannot be empty");
        }
        patch.name = Some(trimmed);
    }
    if let Some(rule) = &patch.accrual_rule {
        let normalized = rule.trim().to_lowercase();
        if !normalized.is_empty() && !is_valid_accrual_rule(&normalized) {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "accrual_rule must be none, monthly, or annual",
            );
        }
        patch.accrual_rule = Some(normalized);
    }
    if let Some(value) = patch.accrual_amount {
        if value < 0.0 {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "accrual_amount must be non-negative",
            );
        }
    }
    if patch.max_carryover_days.unwrap_or(0) < 0
        || patch.min_notice_days.unwrap_or(0) < 0
        || patch.requires_documentation_after_days.unwrap_or(0) < 0
    {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "leave policy day limits must be non-negative",
        );
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if !can_manage_leave_policy(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let updated = match service
        .update_leave_type_patch(business_id, id, patch)
        .await
    {
        Ok(updated) => updated,
        Err(LeaveError::LeaveTypeNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Leave type not found")
        }
        Err(LeaveError::EmptyLeaveTypeUpdate)
        | Err(LeaveError::EmptyLeaveTypeName)
        | Err(LeaveError::NegativeLeavePolicyLimit)
        | Err(LeaveError::InvalidAccrualRule)
        | Err(LeaveError::NegativeAccrual) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "invalid leave policy")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update leave type",
            )
        }
    };
    let response = UpdateLeaveTypeResponse {
        leave_type: Some(Box::new(leave_type_payload(updated))),
    };
    json_response(StatusCode::OK, &go_update_leave_type_response(&response))
}

async fn list_leave_balances(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match parse_optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let year = match parse_optional_query_i32(raw_query.as_deref(), "year") {
        Ok(value) => value,
        Err(response) => return response,
    };

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (balances, total) = match service
        .get_leave_balances_with_total(
            &auth_user,
            business_id,
            auth_user.user_id,
            employee_id.unwrap_or(0),
            year.unwrap_or(0),
        )
        .await
    {
        Ok(result) => result,
        Err(LeaveError::LeaveAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(error) => {
            eprintln!("Failed to list leave balances for business {business_id}: {error:?}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get leave balances",
            );
        }
    };
    let response = ListLeaveBalancesResponse {
        balances: balances.into_iter().map(leave_balance_payload).collect(),
        total,
        limit: LEAVE_BALANCES_PAGE_LIMIT,
        offset: 0,
    };
    json_response(StatusCode::OK, &go_list_leave_balances_response(&response))
}

#[derive(Serialize)]
struct JsonLegacyLeaveCalendarResponse {
    requests: Vec<JsonLeaveRequest>,
}

async fn get_leave_calendar(
    State(service): State<Arc<LeaveService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let location_id = match first_query_value(raw_query.as_deref(), "location_id") {
        None => 0_i64,
        Some(value) => match value.parse::<i64>() {
            Ok(parsed) => parsed,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    &format!(
                        "invalid query parameter \"location_id\": strconv.ParseInt: parsing \"{value}\": invalid syntax"
                    ),
                )
            }
        },
    };
    let date_from = first_query_value(raw_query.as_deref(), "date_from").unwrap_or_default();
    let date_to = first_query_value(raw_query.as_deref(), "date_to").unwrap_or_default();

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if location_id < 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "location_id must be non-negative");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let requests = match service
        .get_leave_calendar_for_caller(
            &auth_user,
            business_id,
            auth_user.user_id,
            LeaveCalendarParams {
                location_id,
                date_from,
                date_to,
            },
        )
        .await
    {
        Ok(requests) => requests,
        Err(LeaveError::InvalidDateRange) | Err(LeaveError::InvalidCalendarLocation) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "invalid calendar date range or location",
            )
        }
        Err(error) => {
            eprintln!("Failed to get leave calendar for business {business_id}: {error:?}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get leave calendar",
            );
        }
    };
    let payload = JsonLegacyLeaveCalendarResponse {
        requests: requests
            .into_iter()
            .map(|record| JsonLeaveRequest::from(&leave_request_payload(record)))
            .collect(),
    };
    json_response(StatusCode::OK, &payload)
}

#[cfg(test)]
mod list_tests;
