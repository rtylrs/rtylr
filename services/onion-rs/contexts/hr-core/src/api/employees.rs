use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use chrono::NaiveDate;
use onion_platform::auth::AuthUser;
use onion_platform::http::{first_query_value, json_response, onekit_error_response};
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::hr::employee::v1::types::{
    AcceptInviteRequest as V1AcceptInviteRequest, AcceptInviteResponse as V1AcceptInviteResponse,
    CreateEmployeeRequest as V1CreateEmployeeRequest,
    CreateEmployeeResponse as V1CreateEmployeeResponse, EmployeePayload,
    InviteEmployeeRequest as V1InviteEmployeeRequest,
    InviteEmployeeResponse as V1InviteEmployeeResponse,
    ListEmployeesResponse as V1ListEmployeesResponse, UpdateEmployeeBody as V1UpdateEmployeeBody,
    UpdateEmployeeResponse as V1UpdateEmployeeResponse,
};

use super::{
    cents_to_dollars, decode_contract_json, decode_legacy_json, decode_optional_contract_json,
    dollars_to_cents, format_date, parse_contract_path_id, parse_legacy_path_id, permission_denied,
    query_i32_or_zero, read_body_bytes, require_authenticated, require_hr_permission,
    resolve_business, staff_payload, unix_time, validation_failed, CoreService, EmployeeRecord,
};

#[derive(Debug, Default, Deserialize)]
struct LegacyListEmployeesRequest {
    #[serde(default)]
    limit: i32,
    #[serde(default)]
    offset: i32,
}

#[derive(Serialize)]
struct LegacyListEmployeesResponse {
    employees: Vec<voxie_contracts::contracts::hr::staff::v1::types::Staff>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct LegacyEmployeeResponse {
    employee: voxie_contracts::contracts::hr::staff::v1::types::Staff,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyCreateEmployeeRequest {
    #[serde(default)]
    user_id: i64,
    #[serde(default)]
    department_id: i64,
    #[serde(default)]
    location_id: i64,
    #[serde(default)]
    work_schedule_id: i64,
    #[serde(default)]
    first_name: String,
    #[serde(default)]
    last_name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    employment_type: String,
    #[serde(default)]
    salary: f64,
    #[serde(default)]
    hourly_rate: f64,
    #[serde(default)]
    overtime_rate: f64,
    #[serde(default)]
    start_date: String,
    #[serde(default)]
    address: String,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyUpdateEmployeeRequest {
    #[serde(default)]
    user_id: i64,
    #[serde(default)]
    department_id: i64,
    #[serde(default)]
    location_id: i64,
    #[serde(default)]
    work_schedule_id: i64,
    #[serde(default)]
    first_name: String,
    #[serde(default)]
    last_name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    employment_type: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    salary: f64,
    #[serde(default)]
    hourly_rate: f64,
    #[serde(default)]
    overtime_rate: f64,
    #[serde(default)]
    start_date: String,
    #[serde(default)]
    end_date: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    emergency_contact_name: String,
    #[serde(default)]
    emergency_contact_phone: String,
    #[serde(default)]
    notes: String,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyInviteEmployeeRequest {
    #[serde(default)]
    first_name: String,
    #[serde(default)]
    last_name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    employment_type: String,
    #[serde(default)]
    department_id: i64,
    #[serde(default)]
    location_id: i64,
}

#[derive(Serialize)]
struct LegacyInviteResponse {
    token: String,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyVerifyInviteRequest {
    #[serde(default)]
    token: String,
}

#[derive(Serialize)]
struct LegacyVerifyInviteResponse {
    valid: bool,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyAcceptInviteRequest {
    #[serde(default)]
    token: String,
}

#[derive(Serialize)]
struct SuccessResponse {
    success: bool,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyAssignRoleRequest {
    #[serde(default)]
    role_id: i64,
}

fn parse_date_field(value: &str) -> Option<NaiveDate> {
    if value.is_empty() {
        return None;
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

fn validate_start_date(value: &str) -> Result<(), Response> {
    if !value.is_empty() && NaiveDate::parse_from_str(value, "%Y-%m-%d").is_err() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "start_date must be in YYYY-MM-DD format",
        ));
    }
    Ok(())
}

fn validate_end_date(value: &str) -> Result<(), Response> {
    if !value.is_empty() && NaiveDate::parse_from_str(value, "%Y-%m-%d").is_err() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "end_date must be in YYYY-MM-DD format",
        ));
    }
    Ok(())
}

pub(super) async fn list_employees(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let req: LegacyListEmployeesRequest = match (|| -> Result<_, Response> {
        Ok(LegacyListEmployeesRequest {
            limit: query_i32_or_zero(raw_query.as_deref(), "limit")?,
            offset: query_i32_or_zero(raw_query.as_deref(), "offset")?,
        })
    })() {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let limit = if req.limit <= 0 {
        20
    } else if req.limit > 100 {
        100
    } else {
        req.limit
    };
    let offset = if req.offset < 0 { 0 } else { req.offset };
    let params = crate::domain::ListEmployeesParams {
        limit,
        offset,
        ..Default::default()
    };
    let (employees, total) = match service
        .list_employees_for_viewer(&auth_user, business_id, params)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list employees",
            )
        }
    };
    let include_sensitive = auth_user.has_app_permission(
        onion_platform::authorization::APP_HR,
        "hr:employees:sensitive_view",
    );
    json_response(
        StatusCode::OK,
        &LegacyListEmployeesResponse {
            employees: employees
                .iter()
                .map(|employee| staff_payload(employee, include_sensitive))
                .collect(),
            total,
            limit,
            offset,
        },
    )
}

pub(super) async fn get_my_employee(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "No employee record is linked to this account",
            )
        }
    };
    let employee_id = match service
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    {
        Ok(value) if value > 0 => value,
        _ => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "No employee record is linked to this account",
            )
        }
    };
    let employee = match service
        .get_employee_for_viewer(&auth_user, business_id, employee_id)
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::EmployeeNotFound) => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "No employee record is linked to this account",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get employee record",
            )
        }
    };
    let include_sensitive = auth_user.has_app_permission(
        onion_platform::authorization::APP_HR,
        "hr:employees:sensitive_view",
    );
    json_response(
        StatusCode::OK,
        &LegacyEmployeeResponse {
            employee: staff_payload(&employee, include_sensitive),
        },
    )
}

pub(super) async fn get_employee(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:view") {
        return response;
    }
    let id = match parse_legacy_path_id(&raw_id, "Invalid employee id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee = match service
        .get_employee_for_viewer(&auth_user, business_id, id)
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::EmployeeNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Employee not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get employee",
            )
        }
    };
    let include_sensitive = auth_user.has_app_permission(
        onion_platform::authorization::APP_HR,
        "hr:employees:sensitive_view",
    );
    json_response(
        StatusCode::OK,
        &LegacyEmployeeResponse {
            employee: staff_payload(&employee, include_sensitive),
        },
    )
}

fn validate_legacy_create(req: &LegacyCreateEmployeeRequest) -> Result<(), Response> {
    if req.first_name.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "first_name is required",
        ));
    }
    if req.last_name.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "last_name is required",
        ));
    }
    if req.email.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "email is required",
        ));
    }
    validate_start_date(&req.start_date)?;
    Ok(())
}

pub(super) async fn create_employee(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyCreateEmployeeRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = validate_legacy_create(&req) {
        return response;
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee = EmployeeRecord {
        user_id: req.user_id,
        department_id: req.department_id,
        location_id: req.location_id,
        work_schedule_id: req.work_schedule_id,
        first_name: req.first_name,
        last_name: req.last_name,
        email: req.email,
        phone: req.phone,
        employment_type: req.employment_type,
        salary_cents: dollars_to_cents(req.salary),
        hourly_rate_cents: dollars_to_cents(req.hourly_rate),
        overtime_rate_cents: dollars_to_cents(req.overtime_rate),
        start_date: parse_date_field(&req.start_date),
        address: req.address,
        ..Default::default()
    };
    let created = match service
        .create_employee_for_writer(&auth_user, business_id, employee)
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::PermissionDenied) => return permission_denied(),
        Err(crate::domain::CoreError::UserAlreadyLinked) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "This user is already linked to another employee record",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create employee",
            )
        }
    };
    let include_sensitive = auth_user.has_app_permission(
        onion_platform::authorization::APP_HR,
        "hr:employees:sensitive_view",
    );
    json_response(
        StatusCode::OK,
        &LegacyEmployeeResponse {
            employee: staff_payload(&created, include_sensitive),
        },
    )
}

fn validate_legacy_update(req: &LegacyUpdateEmployeeRequest) -> Result<(), Response> {
    if req.first_name.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "first_name is required",
        ));
    }
    if req.last_name.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "last_name is required",
        ));
    }
    validate_start_date(&req.start_date)?;
    validate_end_date(&req.end_date)?;
    Ok(())
}

fn legacy_update_record(id: i64, req: LegacyUpdateEmployeeRequest) -> EmployeeRecord {
    EmployeeRecord {
        id,
        user_id: req.user_id,
        department_id: req.department_id,
        location_id: req.location_id,
        work_schedule_id: req.work_schedule_id,
        first_name: req.first_name,
        last_name: req.last_name,
        email: req.email,
        phone: req.phone,
        employment_type: req.employment_type,
        status: req.status,
        salary_cents: dollars_to_cents(req.salary),
        hourly_rate_cents: dollars_to_cents(req.hourly_rate),
        overtime_rate_cents: dollars_to_cents(req.overtime_rate),
        start_date: parse_date_field(&req.start_date),
        end_date: parse_date_field(&req.end_date),
        address: req.address,
        emergency_contact_name: req.emergency_contact_name,
        emergency_contact_phone: req.emergency_contact_phone,
        notes: req.notes,
        ..Default::default()
    }
}

pub(super) async fn update_employee(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyUpdateEmployeeRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = validate_legacy_update(&req) {
        return response;
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_legacy_path_id(&raw_id, "Invalid employee id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee = legacy_update_record(id, req);
    let updated = match service
        .update_employee_for_writer(&auth_user, business_id, employee)
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::PermissionDenied) => return permission_denied(),
        Err(crate::domain::CoreError::EmployeeNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Employee not found")
        }
        Err(crate::domain::CoreError::UserAlreadyLinked) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "This user is already linked to another employee record",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update employee",
            )
        }
    };
    let include_sensitive = auth_user.has_app_permission(
        onion_platform::authorization::APP_HR,
        "hr:employees:sensitive_view",
    );
    json_response(
        StatusCode::OK,
        &LegacyEmployeeResponse {
            employee: staff_payload(&updated, include_sensitive),
        },
    )
}

pub(super) async fn delete_employee(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    if !bytes.is_empty() && !super::is_empty_json(&bytes) {
        if serde_json::from_slice::<serde_json::Value>(&bytes).is_err() {
            return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request");
        }
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_legacy_path_id(&raw_id, "Invalid employee id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .deactivate_employee_for_writer(&auth_user, business_id, id)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &SuccessResponse { success: true }),
        Err(crate::domain::CoreError::PermissionDenied) => permission_denied(),
        Err(crate::domain::CoreError::EmployeeNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Employee not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete employee",
        ),
    }
}

pub(super) async fn invite_employee(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: LegacyInviteEmployeeRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    req.email = req.email.trim().to_string();
    req.first_name = req.first_name.trim().to_string();
    req.last_name = req.last_name.trim().to_string();
    if req.email.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "email is required");
    }
    if req.first_name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "first_name is required");
    }
    if req.last_name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "last_name is required");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee = EmployeeRecord {
        first_name: req.first_name,
        last_name: req.last_name,
        email: req.email,
        phone: req.phone,
        employment_type: req.employment_type,
        department_id: req.department_id,
        location_id: req.location_id,
        ..Default::default()
    };
    let token = match service
        .invite_employee_for_writer(&auth_user, business_id, employee)
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::PermissionDenied) => return permission_denied(),
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to invite employee",
            )
        }
    };
    json_response(StatusCode::OK, &LegacyInviteResponse { token })
}

pub(super) async fn verify_invite(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let req = LegacyVerifyInviteRequest {
        token: first_query_value(raw_query.as_deref(), "token").unwrap_or_default(),
    };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    match service.verify_invite_token(&req.token).await {
        Ok(_) => json_response(StatusCode::OK, &LegacyVerifyInviteResponse { valid: true }),
        Err(crate::domain::CoreError::InviteTokenInvalid)
        | Err(crate::domain::CoreError::InviteTokenExpired) => {
            json_response(StatusCode::OK, &LegacyVerifyInviteResponse { valid: false })
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to verify invite")
        }
    }
}

pub(super) async fn accept_invite(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyAcceptInviteRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.token.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "token is required");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    match service
        .accept_invite_for_caller(&req.token, auth_user.user_id)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &SuccessResponse { success: true }),
        Err(crate::domain::CoreError::InviteTokenInvalid) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid invite token")
        }
        Err(crate::domain::CoreError::InviteTokenExpired) => {
            onekit_error_response(StatusCode::GONE, "Invite token has expired")
        }
        Err(crate::domain::CoreError::InviteRecipientMismatch) => permission_denied(),
        Err(crate::domain::CoreError::UserAlreadyLinked)
        | Err(crate::domain::CoreError::EmployeeNotFound) => {
            onekit_error_response(StatusCode::CONFLICT, "Invite cannot be accepted")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to accept invite")
        }
    }
}

pub(super) async fn assign_role(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyAssignRoleRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.role_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "role_id is required");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:roles:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = match parse_legacy_path_id(&raw_id, "Invalid employee id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .assign_role_for_writer(&auth_user, business_id, employee_id, req.role_id)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &SuccessResponse { success: true }),
        Err(crate::domain::CoreError::PermissionDenied) => permission_denied(),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to assign role"),
    }
}

// --- Contract employee v1 routes ---

fn employee_payload(employee: &EmployeeRecord, currency: &str) -> EmployeePayload {
    EmployeePayload {
        id: employee.id,
        owner_id: employee.owner_id,
        user_id: employee.user_id,
        department_id: employee.department_id,
        location_id: employee.location_id,
        manager_id: None,
        contract_type: employee.employment_type.clone(),
        status: employee.status.clone(),
        hire_date: format_date(employee.start_date),
        probation_end_date: None,
        termination_date: employee
            .end_date
            .map(|date| date.format("%Y-%m-%d").to_string()),
        hourly_rate: if employee.hourly_rate_cents > 0 {
            Some(cents_to_dollars(employee.hourly_rate_cents))
        } else {
            None
        },
        monthly_salary: if employee.salary_cents > 0 {
            Some(cents_to_dollars(employee.salary_cents))
        } else {
            None
        },
        currency: currency.to_string(),
        work_schedule_id: if employee.work_schedule_id > 0 {
            Some(employee.work_schedule_id)
        } else {
            None
        },
        account_creation_mode: if employee.status == "invited" {
            "invite_link".to_string()
        } else {
            "hr_created".to_string()
        },
        job_title: String::new(),
        created_at: unix_time(employee.created_at),
        updated_at: unix_time(employee.updated_at),
    }
}

fn parse_query_i64_optional(raw_query: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(None),
        Some(value) if value.is_empty() => Ok(None),
        Some(value) => value
            .parse::<i64>()
            .map(Some)
            .map_err(|_| {
                onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    &format!("{key} must be a positive integer"),
                )
            })
            .and_then(|parsed| match parsed {
                Some(value) if value > 0 => Ok(Some(value)),
                _ => Err(onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    &format!("{key} must be a positive integer"),
                )),
            }),
    }
}

fn parse_query_i32_custom(raw_query: Option<&str>, key: &str) -> Result<i32, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(0),
        Some(value) if value.is_empty() => Ok(0),
        Some(value) => value.parse::<i32>().map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("{key} must be an integer"),
            )
        }),
    }
}

pub(super) async fn list_employees_v1(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let department_id = match parse_query_i64_optional(raw_query.as_deref(), "department_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let location_id = match parse_query_i64_optional(raw_query.as_deref(), "location_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let status =
        first_query_value(raw_query.as_deref(), "status").filter(|value| !value.is_empty());
    let limit = match parse_query_i32_custom(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i32_custom(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let currency = match service.get_hr_config(business_id).await {
        Ok(config) => config.default_currency.trim().to_string(),
        Err(crate::domain::CoreError::SetupNotComplete) => String::new(),
        Err(_) => String::new(),
    };
    let limit = if limit <= 0 {
        20
    } else if limit > 100 {
        100
    } else {
        limit
    };
    let offset = if offset < 0 { 0 } else { offset };
    let params = crate::domain::ListEmployeesParams {
        limit,
        offset,
        department_id,
        location_id,
        status,
    };
    let (employees, total) = match service
        .list_employees_for_viewer(&auth_user, business_id, params)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list employees",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &V1ListEmployeesResponse {
            employees: employees
                .iter()
                .map(|employee| employee_payload(employee, &currency))
                .collect(),
            total,
            limit,
            offset,
        },
    )
}

fn validate_v1_create(req: &V1CreateEmployeeRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.first_name.is_empty() {
        violations.push("first_name is required".to_string());
    }
    if req.last_name.is_empty() {
        violations.push("last_name is required".to_string());
    }
    if req.email.is_empty() {
        violations.push("email is required".to_string());
    } else if !onion_platform::http::valid_email(&req.email) {
        violations.push("email must be a valid email".to_string());
    }
    if req.employment_type.is_empty() {
        violations.push("employment_type is required".to_string());
    }
    if req.salary < 0.0 {
        violations.push("salary must be greater than or equal to 0".to_string());
    }
    if req.hourly_rate < 0.0 {
        violations.push("hourly_rate must be greater than or equal to 0".to_string());
    }
    if req.overtime_rate < 0.0 {
        violations.push("overtime_rate must be greater than or equal to 0".to_string());
    }
    if req.start_date.is_empty() {
        violations.push("start_date is required".to_string());
    }
    violations
}

pub(super) async fn create_employee_v1(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: V1CreateEmployeeRequest = match decode_contract_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_v1_create(&req);
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    if let Err(response) = validate_start_date(&req.start_date) {
        return response;
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee = EmployeeRecord {
        user_id: req.user_id,
        department_id: req.department_id,
        location_id: req.location_id,
        work_schedule_id: req.work_schedule_id,
        first_name: req.first_name,
        last_name: req.last_name,
        email: req.email,
        phone: req.phone,
        employment_type: req.employment_type,
        salary_cents: dollars_to_cents(req.salary),
        hourly_rate_cents: dollars_to_cents(req.hourly_rate),
        overtime_rate_cents: dollars_to_cents(req.overtime_rate),
        start_date: parse_date_field(&req.start_date),
        address: req.address,
        ..Default::default()
    };
    let created = match service
        .create_employee_for_writer(&auth_user, business_id, employee)
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::PermissionDenied) => return permission_denied(),
        Err(crate::domain::CoreError::UserAlreadyLinked) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "This user is already linked to another employee record",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create employee",
            )
        }
    };
    let include_sensitive = auth_user.has_app_permission(
        onion_platform::authorization::APP_HR,
        "hr:employees:sensitive_view",
    );
    json_response(
        StatusCode::OK,
        &V1CreateEmployeeResponse {
            employee: Some(Box::new(staff_payload(&created, include_sensitive))),
        },
    )
}

fn validate_v1_update_body(body: &V1UpdateEmployeeBody) -> Vec<String> {
    let mut violations = Vec::new();
    if body.first_name.is_empty() {
        violations.push("first_name is required".to_string());
    }
    if body.last_name.is_empty() {
        violations.push("last_name is required".to_string());
    }
    if body.email.is_empty() {
        violations.push("email is required".to_string());
    }
    if body.employment_type.is_empty() {
        violations.push("employment_type is required".to_string());
    }
    if body.status.is_empty() {
        violations.push("status is required".to_string());
    }
    if body.salary < 0.0 {
        violations.push("salary must be greater than or equal to 0".to_string());
    }
    if body.hourly_rate < 0.0 {
        violations.push("hourly_rate must be greater than or equal to 0".to_string());
    }
    if body.overtime_rate < 0.0 {
        violations.push("overtime_rate must be greater than or equal to 0".to_string());
    }
    if body.start_date.is_empty() {
        violations.push("start_date is required".to_string());
    }
    if body.end_date.is_empty() {
        violations.push("end_date is required".to_string());
    }
    if body.emergency_contact_name.is_empty() {
        violations.push("emergency_contact_name is required".to_string());
    }
    if body.emergency_contact_phone.is_empty() {
        violations.push("emergency_contact_phone is required".to_string());
    }
    violations
}

pub(super) async fn update_employee_v1(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<V1UpdateEmployeeBody> = match decode_optional_contract_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_contract_path_id(&raw_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &body {
        let body_violations = validate_v1_update_body(body);
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(body) = body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "body is required");
    };
    if let Err(response) = validate_start_date(&body.start_date) {
        return response;
    }
    if let Err(response) = validate_end_date(&body.end_date) {
        return response;
    }
    let employee = EmployeeRecord {
        id,
        user_id: body.user_id,
        department_id: body.department_id,
        location_id: body.location_id,
        work_schedule_id: body.work_schedule_id,
        first_name: body.first_name,
        last_name: body.last_name,
        email: body.email,
        phone: body.phone,
        employment_type: body.employment_type,
        status: body.status,
        salary_cents: dollars_to_cents(body.salary),
        hourly_rate_cents: dollars_to_cents(body.hourly_rate),
        overtime_rate_cents: dollars_to_cents(body.overtime_rate),
        start_date: parse_date_field(&body.start_date),
        end_date: parse_date_field(&body.end_date),
        address: body.address,
        emergency_contact_name: body.emergency_contact_name,
        emergency_contact_phone: body.emergency_contact_phone,
        notes: body.notes,
        ..Default::default()
    };
    let updated = match service
        .update_employee_for_writer(&auth_user, business_id, employee)
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::PermissionDenied) => return permission_denied(),
        Err(crate::domain::CoreError::EmployeeNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Employee not found")
        }
        Err(crate::domain::CoreError::UserAlreadyLinked) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "This user is already linked to another employee record",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update employee",
            )
        }
    };
    let include_sensitive = auth_user.has_app_permission(
        onion_platform::authorization::APP_HR,
        "hr:employees:sensitive_view",
    );
    json_response(
        StatusCode::OK,
        &V1UpdateEmployeeResponse {
            employee: Some(Box::new(staff_payload(&updated, include_sensitive))),
        },
    )
}

pub(super) async fn invite_employee_v1(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: V1InviteEmployeeRequest = match decode_contract_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.employee_id {
        None => violations.push("employee_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("employee_id must be greater than 0".to_string())
        }
        _ => {}
    }
    if req.send_via.is_empty() {
        violations.push("send_via is required".to_string());
    }
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let (token, expires_at) = match service
        .create_invite_for_employee(&auth_user, business_id, req.employee_id.unwrap_or(0))
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::PermissionDenied) => return permission_denied(),
        Err(crate::domain::CoreError::EmployeeNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Employee not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to invite employee",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &V1InviteEmployeeResponse {
            invite_token: token,
            expires_at,
        },
    )
}

pub(super) async fn accept_invite_v1(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: V1AcceptInviteRequest = match decode_contract_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.token.is_empty() {
        violations.push("token is required".to_string());
    }
    if req.password.is_empty() {
        violations.push("password is required".to_string());
    }
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    match service
        .accept_invite_for_caller(&req.token, auth_user.user_id)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &V1AcceptInviteResponse { success: true }),
        Err(crate::domain::CoreError::InviteTokenInvalid) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid invite token")
        }
        Err(crate::domain::CoreError::InviteTokenExpired) => {
            onekit_error_response(StatusCode::GONE, "Invite token has expired")
        }
        Err(crate::domain::CoreError::InviteRecipientMismatch) => permission_denied(),
        Err(crate::domain::CoreError::UserAlreadyLinked)
        | Err(crate::domain::CoreError::EmployeeNotFound) => {
            onekit_error_response(StatusCode::CONFLICT, "Invite cannot be accepted")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to accept invite")
        }
    }
}
