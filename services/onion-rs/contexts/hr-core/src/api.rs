use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use voxie_contracts::contracts::hr::staff::v1::types::Staff;

use crate::application::CoreService;
use crate::domain::{
    DepartmentRecord, EmployeeRecord, HrConfigRecord, LocationRecord, PermissionRecord, RoleRecord,
};

mod approvals;
mod config;
mod employees;
mod organizations;
mod roles;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const ZERO_TIMESTAMP: i64 = -62_135_596_800;

pub fn router(service: Arc<CoreService>) -> Router {
    Router::new()
        .route(
            "/hr/employees",
            get(employees::list_employees).post(employees::create_employee),
        )
        .route("/hr/employees/me", get(employees::get_my_employee))
        .route(
            "/hr/employees/{id}",
            get(employees::get_employee)
                .put(employees::update_employee)
                .delete(employees::delete_employee),
        )
        .route(
            "/hr/employees/invite",
            axum::routing::post(employees::invite_employee),
        )
        .route("/hr/employees/invite/verify", get(employees::verify_invite))
        .route(
            "/hr/employees/invite/accept",
            axum::routing::post(employees::accept_invite),
        )
        .route(
            "/hr/employees/{id}/role",
            axum::routing::post(employees::assign_role),
        )
        .route(
            "/hr/employee/v1/employees",
            get(employees::list_employees_v1).post(employees::create_employee_v1),
        )
        .route(
            "/hr/employee/v1/employees/{id}",
            axum::routing::put(employees::update_employee_v1),
        )
        .route(
            "/hr/employee/v1/employees/invite",
            axum::routing::post(employees::invite_employee_v1),
        )
        .route(
            "/hr/employee/v1/employees/invite/accept",
            axum::routing::post(employees::accept_invite_v1),
        )
        .route(
            "/hr/company-config",
            get(config::get_company_config).put(config::upsert_company_config),
        )
        .route(
            "/hr/core/departments",
            get(organizations::list_core_departments).post(organizations::create_core_department),
        )
        .route(
            "/hr/core/departments/{id}",
            axum::routing::put(organizations::update_core_department),
        )
        .route(
            "/hr/locations",
            get(organizations::list_locations).post(organizations::create_location),
        )
        .route(
            "/hr/locations/{id}",
            axum::routing::put(organizations::update_location),
        )
        .route(
            "/hr/location/v1/locations",
            axum::routing::post(organizations::create_location_v1),
        )
        .route(
            "/hr/location/v1/locations/{id}",
            axum::routing::put(organizations::update_location_v1),
        )
        .route("/hr/roles", get(roles::list_roles).post(roles::create_role))
        .route("/hr/roles/{id}", axum::routing::put(roles::update_role))
        .route("/hr/permissions", get(roles::list_permissions))
        .route(
            "/hr/role/v1/roles",
            axum::routing::post(roles::create_role_v1),
        )
        .route(
            "/hr/role/v1/roles/{id}",
            axum::routing::put(roles::update_role_v1),
        )
        .route(
            "/hr/role/v1/roles/assign",
            axum::routing::post(roles::assign_role_v1),
        )
        .route(
            "/hr/approval-chain/v1/approval-chains",
            axum::routing::put(approvals::upsert_approval_chain),
        )
        .with_state(service)
}

pub(super) fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

pub(super) fn require_authenticated(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    Ok(())
}

pub(super) fn require_hr_permission(
    auth_user: &AuthUser,
    permission: &str,
) -> Result<(), Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    if !auth_user.has_app_permission(APP_HR, permission) || !auth_user.has_any_app_scope(APP_HR) {
        return Err(permission_denied());
    }
    Ok(())
}

pub(super) async fn resolve_business(
    service: &CoreService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

pub(super) async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

pub(super) fn is_empty_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => true,
        Some(start) => &bytes[start..] == b"null",
    }
}

pub(super) fn decode_legacy_json<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))
}

pub(super) fn decode_contract_json<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

pub(super) fn decode_optional_contract_json<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<Option<T>, Response> {
    if is_empty_json(bytes) {
        return Ok(None);
    }
    serde_json::from_slice::<Option<T>>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

pub(super) fn parse_legacy_path_id(raw: &str, message: &str) -> Result<i64, Response> {
    raw.parse::<i64>()
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, message))
}

pub(super) fn parse_contract_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

fn legacy_query_int_error(key: &str, value: &str, error: &impl std::fmt::Display) -> Response {
    let text = error.to_string();
    let reason = if text.contains("too large")
        || text.contains("too small")
        || text.contains("out of range")
    {
        "value out of range"
    } else {
        "invalid syntax"
    };
    onekit_error_response(
        StatusCode::BAD_REQUEST,
        &format!(
            "invalid query parameter \"{key}\": strconv.ParseInt: parsing \"{value}\": {reason}"
        ),
    )
}

pub(super) fn query_i64_or_zero(raw_query: Option<&str>, key: &str) -> Result<i64, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(0),
        Some(value) => value
            .parse::<i64>()
            .map_err(|error| legacy_query_int_error(key, &value, &error)),
    }
}

pub(super) fn query_i32_or_zero(raw_query: Option<&str>, key: &str) -> Result<i32, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(0),
        Some(value) => value
            .parse::<i32>()
            .map_err(|error| legacy_query_int_error(key, &value, &error)),
    }
}

pub(super) fn format_timestamp(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

pub(super) fn format_date(value: Option<chrono::NaiveDate>) -> String {
    value
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

pub(super) fn unix_time(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(ZERO_TIMESTAMP)
}

pub(super) fn nonzero_i64(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

pub(super) fn dollars_to_cents(dollars: f64) -> i64 {
    (dollars * 100.0).round() as i64
}

pub(super) fn cents_to_dollars(cents: i64) -> f64 {
    cents as f64 / 100.0
}

pub(super) fn staff_payload(employee: &EmployeeRecord, include_sensitive: bool) -> Staff {
    Staff {
        id: employee.id,
        owner_id: employee.owner_id,
        user_id: employee.user_id,
        department_id: employee.department_id,
        manager_staff_id: 0,
        first_name: employee.first_name.clone(),
        last_name: employee.last_name.clone(),
        email: employee.email.clone(),
        phone: employee.phone.clone(),
        role: String::new(),
        employment_type: employee.employment_type.clone(),
        status: employee.status.clone(),
        salary: if include_sensitive {
            cents_to_dollars(employee.salary_cents)
        } else {
            0.0
        },
        hourly_rate: if include_sensitive {
            cents_to_dollars(employee.hourly_rate_cents)
        } else {
            0.0
        },
        overtime_rate: if include_sensitive {
            cents_to_dollars(employee.overtime_rate_cents)
        } else {
            0.0
        },
        start_date: format_date(employee.start_date),
        end_date: format_date(employee.end_date),
        address: employee.address.clone(),
        emergency_contact_name: employee.emergency_contact_name.clone(),
        emergency_contact_phone: employee.emergency_contact_phone.clone(),
        apps: String::new(),
        notes: employee.notes.clone(),
        photo_url: String::new(),
        bio: String::new(),
        created_at: format_timestamp(employee.created_at),
        updated_at: format_timestamp(employee.updated_at),
    }
}

pub(super) fn validation_failed(violations: Vec<String>) -> Response {
    validation_error_response(violations)
}

#[allow(dead_code)]
pub(super) fn roles_catalog() -> Vec<crate::domain::PermissionRecord> {
    crate::domain::all_permissions()
}

#[allow(dead_code)]
pub(super) fn json_ok<T: serde::Serialize>(value: &T) -> Response {
    json_response(StatusCode::OK, value)
}

#[allow(dead_code)]
pub(super) fn state_service(state: &State<Arc<CoreService>>) -> Arc<CoreService> {
    state.0.clone()
}
