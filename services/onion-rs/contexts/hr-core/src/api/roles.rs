use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::hr::role::v1::types::{
    AssignRoleRequest, AssignRoleResponse, CreateRoleRequest, CreateRoleResponse,
    PermissionPayload, RolePayload, UpdateRoleBody, UpdateRoleRequest, UpdateRoleResponse,
};

use super::{
    decode_contract_json, decode_legacy_json, format_timestamp, parse_contract_path_id,
    parse_legacy_path_id, read_body_bytes, require_authenticated, require_hr_permission,
    resolve_business, unix_time, validation_failed, CoreService, PermissionRecord, RoleRecord,
};

#[derive(Serialize)]
struct LegacyRolePayload {
    id: i64,
    owner_id: i64,
    name: String,
    description: String,
    permissions: String,
    is_system: bool,
    created_at: String,
    updated_at: String,
}

fn legacy_role_payload(role: &RoleRecord) -> LegacyRolePayload {
    LegacyRolePayload {
        id: role.id,
        owner_id: role.owner_id,
        name: role.name.clone(),
        description: role.description.clone(),
        permissions: role.permissions.clone(),
        is_system: role.is_system,
        created_at: format_timestamp(role.created_at),
        updated_at: format_timestamp(role.updated_at),
    }
}

#[derive(Serialize)]
struct LegacyListRolesResponse {
    roles: Vec<LegacyRolePayload>,
}

#[derive(Serialize)]
struct LegacyRoleResponse {
    role: LegacyRolePayload,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyRoleRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    permissions: String,
}

#[derive(Serialize)]
struct PermissionCatalogPayload {
    key: String,
    label: String,
    description: String,
    category: String,
}

#[derive(Serialize)]
struct ListPermissionCatalogResponse {
    permissions: Vec<PermissionCatalogPayload>,
}

pub(super) async fn list_roles(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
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
    match service.list_roles(business_id).await {
        Ok(roles) => json_response(
            StatusCode::OK,
            &LegacyListRolesResponse {
                roles: roles.iter().map(legacy_role_payload).collect(),
            },
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list roles"),
    }
}

pub(super) async fn create_role(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyRoleRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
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
    let role = RoleRecord {
        name: req.name,
        description: req.description,
        permissions: req.permissions,
        ..Default::default()
    };
    match service
        .create_role_for_writer(&auth_user, business_id, role)
        .await
    {
        Ok(created) => json_response(
            StatusCode::OK,
            &LegacyRoleResponse {
                role: legacy_role_payload(&created),
            },
        ),
        Err(crate::domain::CoreError::PermissionDenied) => super::permission_denied(),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create role"),
    }
}

pub(super) async fn update_role(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyRoleRequest = match decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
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
    let id = match parse_legacy_path_id(&raw_id, "Invalid role id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let role = RoleRecord {
        id,
        name: req.name,
        description: req.description,
        permissions: req.permissions,
        ..Default::default()
    };
    match service
        .update_role_for_writer(&auth_user, business_id, role)
        .await
    {
        Ok(updated) => json_response(
            StatusCode::OK,
            &LegacyRoleResponse {
                role: legacy_role_payload(&updated),
            },
        ),
        Err(crate::domain::CoreError::PermissionDenied) => super::permission_denied(),
        Err(crate::domain::CoreError::RoleNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Role not found")
        }
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update role"),
    }
}

pub(super) async fn list_permissions(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:roles:manage") {
        return response;
    }
    let catalog: Vec<PermissionRecord> = service.list_permission_catalog();
    json_response(
        StatusCode::OK,
        &ListPermissionCatalogResponse {
            permissions: catalog
                .into_iter()
                .map(|permission| PermissionCatalogPayload {
                    key: permission.key.to_string(),
                    label: permission.label.to_string(),
                    description: permission.description.to_string(),
                    category: permission.category.to_string(),
                })
                .collect(),
        },
    )
}

fn role_payload(role: &RoleRecord) -> RolePayload {
    let parsed: HashMap<String, bool> =
        serde_json::from_str::<HashMap<String, bool>>(&role.permissions).unwrap_or_default();
    let mut permissions = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in super::roles_catalog() {
        if let Some(granted) = parsed.get(entry.key) {
            seen.insert(entry.key.to_string());
            permissions.push(PermissionPayload {
                key: entry.key.to_string(),
                label: entry.label.to_string(),
                is_granted: *granted,
            });
        }
    }
    let mut unknown: BTreeMap<String, bool> = BTreeMap::new();
    for (key, granted) in parsed {
        if !seen.contains(&key) {
            unknown.insert(key, granted);
        }
    }
    for (key, granted) in unknown {
        permissions.push(PermissionPayload {
            label: key.clone(),
            key,
            is_granted: granted,
        });
    }
    RolePayload {
        id: role.id,
        owner_id: role.owner_id,
        name: role.name.clone(),
        is_default: role.is_system && role.name == "Employee",
        permissions,
        created_at: unix_time(role.created_at),
        updated_at: unix_time(role.updated_at),
    }
}

fn permissions_to_json(permissions: &[PermissionPayload]) -> String {
    let mut map = serde_json::Map::new();
    for permission in permissions {
        if !permission.key.is_empty() {
            map.insert(
                permission.key.clone(),
                serde_json::Value::Bool(permission.is_granted),
            );
        }
    }
    serde_json::Value::Object(map).to_string()
}

pub(super) async fn create_role_v1(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateRoleRequest = match decode_contract_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.permissions.is_empty() {
        violations.push("permissions must have at least 1 items".to_string());
    }
    if !violations.is_empty() {
        return validation_failed(violations);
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
    let role = RoleRecord {
        name: req.name,
        description: String::new(),
        permissions: permissions_to_json(&req.permissions),
        is_system: false,
        ..Default::default()
    };
    let created = match service
        .create_role_for_writer(&auth_user, business_id, role)
        .await
    {
        Ok(value) => value,
        Err(crate::domain::CoreError::PermissionDenied) => return super::permission_denied(),
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create role",
            )
        }
    };
    let stored = service
        .get_role(business_id, created.id)
        .await
        .unwrap_or(created);
    json_response(
        StatusCode::OK,
        &CreateRoleResponse {
            role: Some(Box::new(role_payload(&stored))),
        },
    )
}

pub(super) async fn update_role_v1(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<UpdateRoleBody> = match super::decode_optional_contract_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_contract_path_id(&raw_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = UpdateRoleRequest {
        id,
        body: body.map(Box::new),
    };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.permissions.is_empty() {
            body_violations.push("permissions must have at least 1 items".to_string());
        }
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
    if let Err(response) = require_hr_permission(&auth_user, "hr:roles:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "body is required");
    };
    let existing = match service.get_role(business_id, id).await {
        Ok(value) => value,
        Err(crate::domain::CoreError::RoleNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Role not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update role",
            )
        }
    };
    let updated_role = RoleRecord {
        id,
        name: body.name.unwrap_or(existing.name),
        description: existing.description,
        permissions: permissions_to_json(&body.permissions),
        is_system: existing.is_system,
        ..Default::default()
    };
    match service
        .update_role_for_writer(&auth_user, business_id, updated_role)
        .await
    {
        Ok(_) => {
            let stored = service.get_role(business_id, id).await.ok();
            let payload = stored.map(|role| role_payload(&role));
            json_response(
                StatusCode::OK,
                &UpdateRoleResponse {
                    role: payload.map(Box::new),
                },
            )
        }
        Err(crate::domain::CoreError::PermissionDenied) => super::permission_denied(),
        Err(crate::domain::CoreError::RoleNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Role not found")
        }
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update role"),
    }
}

pub(super) async fn assign_role_v1(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: AssignRoleRequest = match decode_contract_json(&bytes) {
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
    match req.role_id {
        None => violations.push("role_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("role_id must be greater than 0".to_string()),
        _ => {}
    }
    if !violations.is_empty() {
        return validation_failed(violations);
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
    match service
        .assign_role_for_writer(
            &auth_user,
            business_id,
            req.employee_id.unwrap_or(0),
            req.role_id.unwrap_or(0),
        )
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &AssignRoleResponse { success: true }),
        Err(crate::domain::CoreError::PermissionDenied) => super::permission_denied(),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to assign role"),
    }
}
