use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};

use super::{
    decode_legacy_json, format_timestamp, parse_legacy_path_id, read_body_bytes,
    require_authenticated, require_hr_permission, resolve_business, CoreService, PermissionRecord,
    RoleRecord,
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
        Err(error) => {
            eprintln!("Failed to list roles for business {business_id}: {error:?}");
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list roles")
        }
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

#[cfg(test)]
mod tests;
