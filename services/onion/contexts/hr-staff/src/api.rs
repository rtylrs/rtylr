use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{first_query_value, json_response, valid_email};
use serde::de::DeserializeOwned;
use serde_json::Value;
use voxie_contracts::contracts::hr::staff::v1::types::{
    ClockInRequest, ClockInResponse, ClockOutRequest, ClockOutResponse, CreateStaffRequest,
    CreateStaffResponse, DeleteStaffResponse, DirectoryStaffEntry, GetMyContactResponse,
    GetStaffResponse, ListStaffDirectoryResponse, ListStaffResponse, Staff as StaffPayload,
    StaffAssignments, UpdateMyContactRequest, UpdateMyContactResponse, UpdateStaffBody,
    UpdateStaffResponse,
};

use crate::application::StaffService;
use crate::domain::{SelfContact, Staff, StaffInput, StaffUpdateInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const DIRECTORY_DISABLED_CODE: &str = "directory_disabled";
const DIRECTORY_PERMISSION_MISSING_CODE: &str = "directory_permission_missing";

pub fn router(service: Arc<StaffService>) -> Router {
    Router::new()
        .route("/hr/staff/v1/staff", get(list_staff).post(create_staff))
        .route(
            "/hr/staff/v1/staff/{id}",
            get(get_staff).put(update_staff).delete(delete_staff),
        )
        .route("/hr/staff/v1/staff/clock-in", post(clock_in))
        .route("/hr/staff/v1/staff/clock-out", post(clock_out))
        .route("/hr/staff/v1/staff/directory", get(list_staff_directory))
        .route(
            "/hr/staff/v1/staff/me/contact",
            get(get_my_contact).put(update_my_contact),
        )
        .with_state(service)
}

fn status_code_name(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "bad_request",
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not_found",
        405 => "method_not_allowed",
        409 => "conflict",
        422 => "unprocessable_entity",
        429 => "too_many_requests",
        500 => "internal",
        503 => "service_unavailable",
        _ => "error",
    }
}

fn staff_error(
    status: StatusCode,
    code: &str,
    message: &str,
    violations: Option<Vec<String>>,
) -> Response {
    let mut body = serde_json::Map::new();
    body.insert("message".to_string(), Value::String(message.to_string()));
    body.insert("code".to_string(), Value::String(code.to_string()));
    if let Some(violations) = violations {
        if !violations.is_empty() {
            body.insert("violations".to_string(), serde_json::json!(violations));
        }
    }
    json_response(status, &Value::Object(body))
}

fn onekit_staff_error(status: StatusCode, message: &str) -> Response {
    staff_error(status, status_code_name(status), message, None)
}

fn permission_denied() -> Response {
    onekit_staff_error(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn validation_failed(violations: Vec<String>) -> Response {
    let message = violations.join("; ");
    staff_error(
        StatusCode::BAD_REQUEST,
        "validation_failed",
        &message,
        Some(violations),
    )
}

fn directory_disabled() -> Response {
    staff_error(
        StatusCode::FORBIDDEN,
        DIRECTORY_DISABLED_CODE,
        "The company directory is turned off for this business",
        None,
    )
}

fn directory_permission_missing() -> Response {
    staff_error(
        StatusCode::FORBIDDEN,
        DIRECTORY_PERMISSION_MISSING_CODE,
        PERMISSION_DENIED,
        None,
    )
}

async fn resolve_business(service: &StaffService, auth_user: &AuthUser) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| {
            staff_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "request_body_too_large",
                "request body too large",
                None,
            )
        })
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

fn decode_json<T: DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes).map_err(|_| {
        staff_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_body",
            "invalid request body",
            None,
        )
    })
}

fn decode_optional_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<Option<T>, Response> {
    if is_empty_json(bytes) {
        return Ok(None);
    }
    serde_json::from_slice::<Option<T>>(bytes).map_err(|_| {
        staff_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_body",
            "invalid request body",
            None,
        )
    })
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        staff_error(
            StatusCode::BAD_REQUEST,
            "invalid_path_parameter",
            "invalid path parameter id: must be an integer",
            None,
        )
    })
}

fn query_i64(raw_query: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(None),
        Some(value) => value.parse::<i64>().map(Some).map_err(|_| {
            staff_error(
                StatusCode::BAD_REQUEST,
                "invalid_query_parameter",
                &format!("invalid query parameter {key}: must be an integer"),
                None,
            )
        }),
    }
}

fn format_staff_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn format_staff_date(value: Option<chrono::NaiveDate>) -> String {
    value
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn payload_staff(staff: &Staff, has_sensitive: bool, caller_user_id: i64) -> StaffPayload {
    let own_record = caller_user_id > 0 && staff.user_id == caller_user_id;
    let show_sensitive = has_sensitive || own_record;
    StaffPayload {
        id: staff.id,
        owner_id: staff.owner_id,
        user_id: staff.user_id,
        department_id: staff.department_id,
        manager_staff_id: staff.manager_staff_id,
        first_name: staff.first_name.clone(),
        last_name: staff.last_name.clone(),
        email: staff.email.clone(),
        phone: staff.phone.clone(),
        role: staff.role.clone(),
        employment_type: staff.employment_type.clone(),
        status: staff.status.clone(),
        salary: if show_sensitive { staff.salary } else { 0.0 },
        hourly_rate: if show_sensitive {
            staff.hourly_rate
        } else {
            0.0
        },
        overtime_rate: if show_sensitive {
            staff.overtime_rate
        } else {
            0.0
        },
        start_date: format_staff_date(staff.start_date),
        end_date: format_staff_date(staff.end_date),
        address: if show_sensitive {
            staff.address.clone()
        } else {
            String::new()
        },
        emergency_contact_name: if show_sensitive {
            staff.emergency_contact_name.clone()
        } else {
            String::new()
        },
        emergency_contact_phone: if show_sensitive {
            staff.emergency_contact_phone.clone()
        } else {
            String::new()
        },
        apps: staff.apps.clone(),
        notes: if has_sensitive {
            staff.notes.clone()
        } else {
            String::new()
        },
        photo_url: staff.photo_url.clone(),
        bio: staff.bio.clone(),
        created_at: format_staff_time(staff.created_at),
        updated_at: format_staff_time(staff.updated_at),
    }
}

fn has_sensitive_app_grant(auth_user: &AuthUser, business_id: i64) -> bool {
    auth_user.user_id > 0
        && auth_user
            .effective_access
            .as_ref()
            .is_some_and(|access| access.business_id == business_id)
        && auth_user.has_any_app_scope(APP_HR)
        && (auth_user.has_app_permission(APP_HR, "hr:employees:sensitive_view")
            || auth_user.has_app_permission(APP_HR, "hr:payroll:manage"))
}

async fn can_view_sensitive_details(
    service: &StaffService,
    auth_user: &AuthUser,
    business_id: i64,
) -> bool {
    if has_sensitive_app_grant(auth_user, business_id) {
        return true;
    }
    if auth_user.user_id <= 0 || auth_user.business_id != business_id {
        return false;
    }
    let Some(core) = service.core() else {
        return false;
    };
    let employee_id = match core
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    {
        Ok(id) if id > 0 => id,
        _ => return false,
    };
    core.has_permission(business_id, employee_id, "manage_payroll")
        .await
        .unwrap_or(false)
}

async fn can_manage_staff(service: &StaffService, auth_user: &AuthUser, business_id: i64) -> bool {
    if auth_user.user_id <= 0 {
        return false;
    }
    if auth_user.has_any_app_scope(APP_HR)
        && auth_user.has_app_permission(APP_HR, "hr:employees:manage")
    {
        return true;
    }
    let Some(core) = service.core() else {
        return false;
    };
    let employee_id = match core
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    {
        Ok(id) if id > 0 => id,
        _ => return false,
    };
    core.has_permission(business_id, employee_id, "manage_employees")
        .await
        .unwrap_or(false)
}

/// Who reads the staff list while the company directory is off: whoever views
/// and manages employees in the HR app of this business, because HR plans
/// shifts with its own people. Both rights are needed, so that turning the
/// directory on never takes the list away from someone who had it. The switch
/// keeps contact details inside HR, and they stay there. The directory itself,
/// legacy HR role grants and everybody else keep the plain rule.
fn manages_employees_of(auth_user: &AuthUser, business_id: i64) -> bool {
    auth_user
        .effective_access
        .as_ref()
        .is_some_and(|access| access.business_id == business_id)
        && auth_user.has_any_app_scope(APP_HR)
        && auth_user.has_app_permission(APP_HR, "hr:employees:view")
        && auth_user.has_app_permission(APP_HR, "hr:employees:manage")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectoryOff {
    RefuseEveryone,
    LetEmployeeManagersIn,
}

async fn check_directory_access(
    service: &StaffService,
    auth_user: &AuthUser,
    business_id: i64,
    when_off: DirectoryOff,
) -> Result<(), Response> {
    if auth_user.user_id <= 0 {
        return Err(directory_permission_missing());
    }
    let Some(core) = service.core() else {
        return Err(directory_permission_missing());
    };
    let enabled = match core.is_directory_enabled(business_id).await {
        Ok(enabled) => enabled,
        Err(_) => {
            return Err(onekit_staff_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to check directory access",
            ))
        }
    };
    if !enabled {
        if when_off == DirectoryOff::LetEmployeeManagersIn
            && manages_employees_of(auth_user, business_id)
        {
            return Ok(());
        }
        return Err(directory_disabled());
    }
    if auth_user.has_any_app_scope(APP_HR)
        && auth_user.has_app_permission(APP_HR, "hr:employees:view")
    {
        return Ok(());
    }
    let employee_id = match core
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    {
        Ok(id) if id > 0 => id,
        _ => return Err(directory_permission_missing()),
    };
    match core
        .has_permission(business_id, employee_id, "view_directory")
        .await
    {
        Ok(true) => Ok(()),
        Ok(false) => Err(directory_permission_missing()),
        Err(_) => Err(onekit_staff_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to check directory access",
        )),
    }
}

pub(super) async fn list_staff(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let _ = raw_query;
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = check_directory_access(
        &service,
        &auth_user,
        business_id,
        DirectoryOff::LetEmployeeManagersIn,
    )
    .await
    {
        return response;
    }
    let search = first_query_value(raw_query.as_deref(), "search").unwrap_or_default();
    let department_id =
        first_query_value(raw_query.as_deref(), "department_id").unwrap_or_default();
    let status = first_query_value(raw_query.as_deref(), "status").unwrap_or_default();
    let staff = match service
        .list_staff(business_id, &search, &department_id, &status)
        .await
    {
        Ok(staff) => staff,
        Err(_) => {
            return onekit_staff_error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list staff")
        }
    };
    let has_sensitive = can_view_sensitive_details(&service, &auth_user, business_id).await;
    json_response(
        StatusCode::OK,
        &ListStaffResponse {
            staff: staff
                .iter()
                .map(|entry| payload_staff(entry, has_sensitive, auth_user.user_id))
                .collect(),
        },
    )
}

pub(super) async fn create_staff(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateStaffRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_create(&req);
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    let input = StaffInput {
        owner_id: auth_user.user_id,
        business_id,
        user_id: req.user_id.unwrap_or(0),
        department_id: req.department_id.unwrap_or(0),
        manager_staff_id: req.manager_staff_id,
        first_name: req.first_name,
        last_name: req.last_name,
        email: req.email,
        phone: req.phone,
        role: req.role,
        employment_type: req.employment_type,
        status: req.status,
        salary: req.salary,
        hourly_rate: req.hourly_rate,
        overtime_rate: req.overtime_rate,
        start_date: req.start_date,
        end_date: req.end_date,
        address: req.address,
        emergency_contact_name: req.emergency_contact_name,
        emergency_contact_phone: req.emergency_contact_phone,
        apps: req.apps,
        notes: req.notes,
        photo_url: req.photo_url,
        bio: req.bio,
    };
    match service.create_staff(&input).await {
        Ok(id) => json_response(StatusCode::OK, &CreateStaffResponse { id }),
        Err(_) => onekit_staff_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create staff member",
        ),
    }
}

fn validate_create(req: &CreateStaffRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match req.user_id {
        None => violations.push("user_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("user_id must be greater than 0".to_string()),
        _ => {}
    }
    match req.department_id {
        None => violations.push("department_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("department_id must be greater than 0".to_string())
        }
        _ => {}
    }
    if req.first_name.is_empty() {
        violations.push("first_name is required".to_string());
    }
    if req.last_name.is_empty() {
        violations.push("last_name is required".to_string());
    }
    if req.email.is_empty() {
        violations.push("email is required".to_string());
    } else if !valid_email(&req.email) {
        violations.push("email must be a valid email".to_string());
    }
    if req.role.is_empty() {
        violations.push("role is required".to_string());
    }
    if req.employment_type.is_empty() {
        violations.push("employment_type is required".to_string());
    }
    if req.status.is_empty() {
        violations.push("status is required".to_string());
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

pub(super) async fn get_staff(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let staff = match service.get_staff_by_id(business_id, id).await {
        Ok(staff) => staff,
        Err(crate::domain::StaffError::NotFound) => {
            return onekit_staff_error(StatusCode::NOT_FOUND, "Staff member not found")
        }
        Err(_) => {
            return onekit_staff_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get staff member",
            )
        }
    };
    let has_sensitive = can_view_sensitive_details(&service, &auth_user, business_id).await;
    let own_record = auth_user.user_id > 0 && staff.user_id == auth_user.user_id;
    let assignments = if has_sensitive || own_record {
        match service.staff_assignments(business_id, id).await {
            Ok((course_names, benefit_names)) => Some(Box::new(StaffAssignments {
                course_names,
                benefit_names,
            })),
            Err(_) => {
                return onekit_staff_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to load staff assignments",
                )
            }
        }
    } else {
        None
    };
    json_response(
        StatusCode::OK,
        &GetStaffResponse {
            assignments,
            staff: Some(Box::new(payload_staff(
                &staff,
                has_sensitive,
                auth_user.user_id,
            ))),
        },
    )
}

fn validate_update_body(body: &UpdateStaffBody) -> Vec<String> {
    let mut violations = Vec::new();
    match body.department_id {
        None => violations.push("department_id is required".to_string()),
        Some(value) if value < 0 => {
            violations.push("department_id must be greater than or equal to 0".to_string())
        }
        _ => {}
    }
    if body.first_name.is_empty() {
        violations.push("first_name is required".to_string());
    }
    if body.last_name.is_empty() {
        violations.push("last_name is required".to_string());
    }
    if body.email.is_empty() {
        violations.push("email is required".to_string());
    } else if !valid_email(&body.email) {
        violations.push("email must be a valid email".to_string());
    }
    if body.role.is_empty() {
        violations.push("role is required".to_string());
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
    violations
}

pub(super) async fn update_staff(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<UpdateStaffBody> = match decode_optional_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &body {
        let body_violations = validate_update_body(body);
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if !can_manage_staff(&service, &auth_user, business_id).await {
        return permission_denied();
    }
    let Some(body) = body else {
        return onekit_staff_error(StatusCode::BAD_REQUEST, "body is required");
    };
    let existing = match service.get_staff_by_id(business_id, id).await {
        Ok(staff) => staff,
        Err(crate::domain::StaffError::NotFound) => {
            return onekit_staff_error(StatusCode::NOT_FOUND, "Staff member not found")
        }
        Err(_) => {
            return onekit_staff_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load staff member",
            )
        }
    };
    // The edit form goes by app grants alone: it hides these fields from legacy
    // payroll roles and sends them empty, so those saves keep what is stored.
    let can_edit_sensitive = has_sensitive_app_grant(&auth_user, business_id);
    let mut input = StaffUpdateInput {
        id,
        department_id: body.department_id.unwrap_or(0),
        manager_staff_id: body.manager_staff_id,
        first_name: body.first_name,
        last_name: body.last_name,
        email: body.email,
        phone: body.phone,
        role: body.role,
        employment_type: body.employment_type,
        status: body.status,
        salary: body.salary,
        hourly_rate: body.hourly_rate,
        overtime_rate: body.overtime_rate,
        end_date: body.end_date,
        address: body.address,
        emergency_contact_name: body.emergency_contact_name,
        emergency_contact_phone: body.emergency_contact_phone,
        apps: body.apps,
        notes: body.notes,
        photo_url: body.photo_url,
        bio: body.bio,
    };
    if !can_edit_sensitive {
        input.salary = existing.salary;
        input.hourly_rate = existing.hourly_rate;
        input.overtime_rate = existing.overtime_rate;
        input.address = existing.address;
        input.emergency_contact_name = existing.emergency_contact_name;
        input.emergency_contact_phone = existing.emergency_contact_phone;
        input.notes = existing.notes;
    }
    if input.apps.is_empty() {
        input.apps = existing.apps;
    }
    match service.update_staff(business_id, &input).await {
        Ok(()) => json_response(StatusCode::OK, &UpdateStaffResponse { success: true }),
        Err(_) => onekit_staff_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update staff member",
        ),
    }
}

pub(super) async fn delete_staff(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_failed(vec!["id must be greater than 0".to_string()]);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete_staff(business_id, id).await {
        Ok(()) => json_response(StatusCode::OK, &DeleteStaffResponse { success: true }),
        Err(_) => onekit_staff_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to terminate staff member",
        ),
    }
}

fn validate_staff_id(staff_id: Option<i64>) -> Vec<String> {
    match staff_id {
        None => vec!["staff_id is required".to_string()],
        Some(value) if value <= 0 => vec!["staff_id must be greater than 0".to_string()],
        _ => Vec::new(),
    }
}

pub(super) async fn clock_in(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: ClockInRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_staff_id(req.staff_id);
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .clock_in(business_id, req.staff_id.unwrap_or(0))
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &ClockInResponse { success: true }),
        Err(_) => onekit_staff_error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to clock in"),
    }
}

pub(super) async fn clock_out(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: ClockOutRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_staff_id(req.staff_id);
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .clock_out(business_id, req.staff_id.unwrap_or(0))
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &ClockOutResponse { success: true }),
        Err(_) => onekit_staff_error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to clock out"),
    }
}

pub(super) async fn list_staff_directory(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let page = match query_i64(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let page_size = match query_i64(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match page {
        None => violations.push("page is required".to_string()),
        Some(value) if value <= 0 => violations.push("page must be greater than 0".to_string()),
        _ => {}
    }
    match page_size {
        None => violations.push("page_size is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("page_size must be greater than 0".to_string())
        }
        _ => {}
    }
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    let page = page.unwrap_or(0);
    let mut page_size = page_size.unwrap_or(0);
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = check_directory_access(
        &service,
        &auth_user,
        business_id,
        DirectoryOff::RefuseEveryone,
    )
    .await
    {
        return response;
    }
    if page_size > 100 {
        page_size = 100;
    }
    let offset = (page - 1) * page_size;
    let (staff, total) = match service
        .list_staff_directory(business_id, page_size, offset)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_staff_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list staff directory",
            )
        }
    };
    let entries = staff
        .iter()
        .map(|entry| DirectoryStaffEntry {
            id: entry.id,
            first_name: entry.first_name.clone(),
            last_name: entry.last_name.clone(),
            department_id: entry.department_id,
            role: entry.role.clone(),
            employment_type: entry.employment_type.clone(),
            status: entry.status.clone(),
            email: entry.email.clone(),
            phone: entry.phone.clone(),
        })
        .collect();
    json_response(
        StatusCode::OK,
        &ListStaffDirectoryResponse {
            staff: entries,
            total,
            page,
            page_size,
        },
    )
}

pub(super) async fn get_my_contact(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.get_my_contact(business_id, auth_user.user_id).await {
        Ok(contact) => json_response(
            StatusCode::OK,
            &GetMyContactResponse {
                has_record: contact.has_record,
                phone: contact.phone,
                address: contact.address,
                emergency_contact_name: contact.emergency_contact_name,
                emergency_contact_phone: contact.emergency_contact_phone,
            },
        ),
        Err(_) => onekit_staff_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to load contact details",
        ),
    }
}

pub(super) async fn update_my_contact(
    State(service): State<Arc<StaffService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateMyContactRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.phone.chars().count() > 50 {
        violations.push("phone must be between 0 and 50 characters".to_string());
    }
    if req.address.chars().count() > 1000 {
        violations.push("address must be between 0 and 1000 characters".to_string());
    }
    if req.emergency_contact_name.chars().count() > 200 {
        violations.push("emergency_contact_name must be between 0 and 200 characters".to_string());
    }
    if req.emergency_contact_phone.chars().count() > 50 {
        violations.push("emergency_contact_phone must be between 0 and 50 characters".to_string());
    }
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = SelfContact {
        has_record: true,
        phone: req.phone.trim().to_string(),
        address: req.address.trim().to_string(),
        emergency_contact_name: req.emergency_contact_name.trim().to_string(),
        emergency_contact_phone: req.emergency_contact_phone.trim().to_string(),
    };
    match service
        .update_my_contact(business_id, auth_user.user_id, &input)
        .await
    {
        Ok(updated) => json_response(
            StatusCode::OK,
            &UpdateMyContactResponse {
                phone: updated.phone,
                address: updated.address,
                emergency_contact_name: updated.emergency_contact_name,
                emergency_contact_phone: updated.emergency_contact_phone,
            },
        ),
        Err(crate::domain::StaffError::NotFound) => onekit_staff_error(
            StatusCode::NOT_FOUND,
            "No employee record is linked to your account in this business",
        ),
        Err(_) => onekit_staff_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update contact details",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{has_sensitive_app_grant, manages_employees_of};
    use onion_platform::auth::AuthUser;
    use onion_platform::authorization::{
        EffectiveAccess, EffectiveAppAccess, ProvisioningState, ProvisioningStatus, APP_FINANCE,
        APP_HR,
    };

    fn person(business_id: i64, is_owner: bool, app: &str, permissions: &[&str]) -> AuthUser {
        AuthUser {
            user_id: 10,
            business_id: 1,
            effective_access: Some(EffectiveAccess {
                business_id,
                is_owner,
                apps: vec![EffectiveAppAccess {
                    app_id: app.into(),
                    licensed: true,
                    has_access: true,
                    permissions: permissions.iter().map(|key| key.to_string()).collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn not_active(state: ProvisioningState) -> AuthUser {
        AuthUser {
            provisioning_status: Some(ProvisioningStatus {
                mode: "direct_credentials".into(),
                state,
                email_verified: true,
                password_change_required: false,
                mfa_required: false,
                mfa_enrolled: false,
                mfa_verified: false,
                recovery_available: false,
            }),
            ..person(
                1,
                false,
                APP_HR,
                &["hr:employees:view", "hr:employees:manage"],
            )
        }
    }

    #[test]
    fn managing_staff_does_not_grant_confidential_access() {
        let manager = person(
            1,
            false,
            APP_HR,
            &["hr:employees:view", "hr:employees:manage", "hr:payroll:view"],
        );
        assert!(!has_sensitive_app_grant(&manager, 1));
        assert!(has_sensitive_app_grant(&person(1, true, APP_HR, &[]), 1));
        for permission in ["hr:employees:sensitive_view", "hr:payroll:manage"] {
            let authorized = person(1, false, APP_HR, &[permission]);
            assert!(has_sensitive_app_grant(&authorized, 1));
            assert!(!has_sensitive_app_grant(&authorized, 2));
        }
    }

    #[test]
    fn only_employee_managers_of_this_business_pass_the_switch() {
        for (name, user, want) in [
            (
                "manages employees",
                person(
                    1,
                    false,
                    APP_HR,
                    &["hr:employees:view", "hr:employees:manage"],
                ),
                true,
            ),
            ("owner with HR", person(1, true, APP_HR, &[]), true),
            (
                "manages employees without viewing them",
                person(1, false, APP_HR, &["hr:employees:manage"]),
                false,
            ),
            (
                "only views employees",
                person(1, false, APP_HR, &["hr:employees:view"]),
                false,
            ),
            (
                "only plans shifts",
                person(1, false, APP_HR, &["hr:schedules:manage"]),
                false,
            ),
            (
                "manages another business",
                person(
                    2,
                    false,
                    APP_HR,
                    &["hr:employees:view", "hr:employees:manage"],
                ),
                false,
            ),
            ("owner without HR", person(1, true, APP_FINANCE, &[]), false),
            (
                "the permission in Finance",
                person(1, false, APP_FINANCE, &["hr:employees:manage"]),
                false,
            ),
            ("nobody signed in", AuthUser::default(), false),
            (
                "invited, not active yet",
                not_active(ProvisioningState::PendingInvitation),
                false,
            ),
            ("suspended", not_active(ProvisioningState::Suspended), false),
        ] {
            assert_eq!(manages_employees_of(&user, 1), want, "{name}");
        }
    }
}
