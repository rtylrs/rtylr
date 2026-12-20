use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::hr::department::v1::types::DepartmentPayload;

use super::{
    decode_legacy_json, format_timestamp, parse_legacy_path_id, query_i64_or_zero, read_body_bytes,
    require_authenticated, require_hr_permission, resolve_business, unix_time, CoreService,
    DepartmentRecord, LocationRecord,
};

#[derive(Debug, Default, Deserialize)]
struct LegacyListDepartmentsRequest {
    #[serde(default)]
    location_id: i64,
}

#[derive(Serialize)]
struct LegacyDepartmentResponse {
    department: DepartmentPayload,
}

#[derive(Serialize)]
struct LegacyListDepartmentsResponse {
    departments: Vec<DepartmentPayload>,
}

fn department_payload(department: &DepartmentRecord) -> DepartmentPayload {
    DepartmentPayload {
        id: department.id,
        owner_id: department.owner_id,
        business_id: 0,
        name: department.name.clone(),
        description: String::new(),
        manager_staff_id: 0,
        created_at: unix_time(department.created_at),
        updated_at: unix_time(department.updated_at),
    }
}

#[derive(Debug, Default, Deserialize)]
struct LegacyCreateDepartmentRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    location_id: i64,
    #[serde(default)]
    parent_department_id: i64,
    #[serde(default)]
    default_work_schedule_id: i64,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyUpdateDepartmentRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    location_id: i64,
    #[serde(default)]
    parent_department_id: i64,
    #[serde(default)]
    default_work_schedule_id: i64,
}

pub(super) async fn list_core_departments(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let req = match query_i64_or_zero(raw_query.as_deref(), "location_id") {
        Ok(location_id) => LegacyListDepartmentsRequest { location_id },
        Err(response) => return response,
    };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.list_departments(business_id, req.location_id).await {
        Ok(departments) => json_response(
            StatusCode::OK,
            &LegacyListDepartmentsResponse {
                departments: departments.iter().map(department_payload).collect(),
            },
        ),
        Err(error) => {
            eprintln!("Failed to list departments for business {business_id}: {error:?}");
            onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list departments",
            )
        }
    }
}

pub(super) async fn create_core_department(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyCreateDepartmentRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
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
    let department = DepartmentRecord {
        location_id: req.location_id,
        parent_department_id: req.parent_department_id,
        name: req.name,
        default_work_schedule_id: req.default_work_schedule_id,
        ..Default::default()
    };
    match service.create_department(business_id, department).await {
        Ok(created) => json_response(
            StatusCode::OK,
            &LegacyDepartmentResponse {
                department: department_payload(&created),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create department",
        ),
    }
}

pub(super) async fn update_core_department(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyUpdateDepartmentRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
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
    let id = match parse_legacy_path_id(&raw_id, "Invalid department id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let department = DepartmentRecord {
        id,
        location_id: req.location_id,
        parent_department_id: req.parent_department_id,
        name: req.name,
        default_work_schedule_id: req.default_work_schedule_id,
        ..Default::default()
    };
    match service.update_department(business_id, department).await {
        Ok(updated) => json_response(
            StatusCode::OK,
            &LegacyDepartmentResponse {
                department: department_payload(&updated),
            },
        ),
        Err(crate::domain::CoreError::DepartmentNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Department not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update department",
        ),
    }
}

#[derive(Serialize)]
struct LegacyLocationPayload {
    id: i64,
    owner_id: i64,
    name: String,
    address: String,
    city: String,
    country: String,
    timezone: String,
    is_default: bool,
    created_at: String,
    updated_at: String,
}

fn legacy_location_payload(location: &LocationRecord) -> LegacyLocationPayload {
    LegacyLocationPayload {
        id: location.id,
        owner_id: location.owner_id,
        name: location.name.clone(),
        address: location.address.clone(),
        city: location.city.clone(),
        country: location.country.clone(),
        timezone: location.timezone.clone(),
        is_default: location.is_default,
        created_at: format_timestamp(location.created_at),
        updated_at: format_timestamp(location.updated_at),
    }
}

#[derive(Serialize)]
struct LegacyListLocationsResponse {
    locations: Vec<LegacyLocationPayload>,
}

#[derive(Serialize)]
struct LegacyLocationResponse {
    location: LegacyLocationPayload,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyLocationRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    city: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    timezone: String,
    #[serde(default)]
    is_default: bool,
}

pub(super) async fn list_locations(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.list_locations(business_id).await {
        Ok(locations) => json_response(
            StatusCode::OK,
            &LegacyListLocationsResponse {
                locations: locations.iter().map(legacy_location_payload).collect(),
            },
        ),
        Err(error) => {
            eprintln!("Failed to list locations for business {business_id}: {error:?}");
            onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list locations",
            )
        }
    }
}

pub(super) async fn create_location(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: LegacyLocationRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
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
    let location = LocationRecord {
        name: req.name,
        address: req.address,
        city: req.city,
        country: req.country,
        timezone: req.timezone,
        is_default: req.is_default,
        is_active: true,
        ..Default::default()
    };
    match service.create_location(business_id, location).await {
        Ok(created) => json_response(
            StatusCode::OK,
            &LegacyLocationResponse {
                location: legacy_location_payload(&created),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create location",
        ),
    }
}

pub(super) async fn update_location(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: LegacyLocationRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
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
    let id = match parse_legacy_path_id(&raw_id, "Invalid location id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let location = LocationRecord {
        id,
        name: req.name,
        address: req.address,
        city: req.city,
        country: req.country,
        timezone: req.timezone,
        is_default: req.is_default,
        is_active: true,
        ..Default::default()
    };
    match service.update_location(business_id, location).await {
        Ok(updated) => json_response(
            StatusCode::OK,
            &LegacyLocationResponse {
                location: legacy_location_payload(&updated),
            },
        ),
        Err(crate::domain::CoreError::LocationNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Location not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update location",
        ),
    }
}
