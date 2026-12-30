use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::Scope;
use onion_platform::http::{
    first_query_value, json_response, parse_query_i32, parse_query_i64, read_limited_body,
    validation_error_response,
};
use voxie_contracts::contracts::hub::permission::v1::types as permission;

use crate::authorization::{can_delegate_permissions, scope_signature};
use crate::permission::domain::{
    AssignRoleInput, AssignmentFilter, AuditFilter, CreateRoleInput, PermissionError, Role,
    RoleAssignment, RoleFilter, UpdateRoleInput,
};
use crate::permission::repo::next_page;
use crate::permission::service::PermissionService;
use crate::util::{error, fmt_ts_zero, parse_path_i64, permission_denied};

pub fn router(service: Arc<PermissionService>) -> Router {
    Router::new()
        .route(
            "/hub/permission/v1/permissions",
            get(list_permission_catalog),
        )
        .route(
            "/hub/permission/v1/roles",
            get(list_roles).post(create_role),
        )
        .route("/hub/permission/v1/roles/audit", get(list_role_audit))
        .route(
            "/hub/permission/v1/roles/{id}",
            get(get_role).put(update_role).delete(delete_role),
        )
        .route("/hub/permission/v1/roles/{id}/clone", post(clone_role))
        .route("/hub/permission/v1/roles/{id}/archive", post(archive_role))
        .route(
            "/hub/permission/v1/roles/{id}/preview",
            post(preview_permission_impact),
        )
        .route(
            "/hub/permission/v1/role-assignments",
            get(list_role_assignments).post(assign_role),
        )
        .route(
            "/hub/permission/v1/role-assignments/{id}",
            delete(remove_role_assignment),
        )
        .with_state(service)
}

fn can_view_roles(user: Option<&AuthUser>) -> bool {
    user.is_some_and(|user| user.has_dashboard_permission("hub:roles:view"))
}

fn can_edit_roles(user: Option<&AuthUser>) -> bool {
    user.is_some_and(|user| {
        user.has_dashboard_permission("hub:roles:create")
            || user.has_dashboard_permission("hub:roles:edit")
    })
}

fn can_archive_roles(user: Option<&AuthUser>) -> bool {
    user.is_some_and(|user| user.has_dashboard_permission("hub:roles:archive"))
}

/// Refuses unless the person may pass on these rights, together with those of the
/// parent role, for `scopes`. A role itself holds for the whole business: no scopes.
async fn require_rights(
    service: &PermissionService,
    user: &AuthUser,
    business_id: i64,
    app_id: &str,
    own: &[String],
    parent_role_id: Option<i64>,
    scopes: &[String],
) -> Result<(), Response> {
    let rights = service
        .full_rights(business_id, own, parent_role_id)
        .await
        .map_err(|error_value| role_api_error(error_value, "Failed to get role"))?;
    let scopes: Vec<Scope> = scopes
        .iter()
        .filter_map(|scope| scope.split_once(':'))
        .map(|(scope_type, id)| Scope {
            scope_type: scope_type.to_string(),
            id: id.to_string(),
        })
        .collect();
    let access = user.effective_access.as_ref();
    if can_delegate_permissions(access, app_id, &rights, &scope_signature(&scopes)) {
        Ok(())
    } else {
        Err(permission_denied())
    }
}

fn role_api_error(error_value: PermissionError, fallback: &str) -> Response {
    match error_value {
        PermissionError::RoleNotFound => error(StatusCode::NOT_FOUND, "Role not found"),
        PermissionError::SystemRoleMutation | PermissionError::RoleArchived => {
            error(StatusCode::CONFLICT, "Role cannot be changed")
        }
        PermissionError::InvalidPermission
        | PermissionError::InvalidAssignmentTarget
        | PermissionError::InvalidScope
        | PermissionError::ParentCircle => {
            error(StatusCode::BAD_REQUEST, "Invalid role authorization input")
        }
        PermissionError::DelegationCeiling => permission_denied(),
        PermissionError::SchemaUnavailable => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Role authorization is not available",
        ),
        PermissionError::Other(_) => error(StatusCode::INTERNAL_SERVER_ERROR, fallback),
    }
}

fn role_payload(role: Role) -> permission::CustomRole {
    permission::CustomRole {
        id: role.id,
        name: role.name,
        description: role.description,
        permissions: role.permissions.unwrap_or_default(),
        app_id: role.app_id,
        role_key: role.role_key,
        level: role.level,
        parent_role_id: role.parent_role_id,
        scope_rules: role.scope_rules,
        is_system: role.is_system,
        is_archived: role.is_archived,
        lifecycle: role.lifecycle,
        version: role.version,
        member_count: role.member_count,
        created_at: fmt_ts_zero(role.created_at),
    }
}

fn assignment_payload(assignment: RoleAssignment) -> permission::RoleAssignment {
    permission::RoleAssignment {
        id: assignment.id,
        role_id: assignment.role_id,
        app_id: assignment.app_id,
        user_id: assignment.user_id,
        group_id: assignment.group_id,
        status: assignment.status,
        source: assignment.source,
        is_primary: assignment.is_primary,
        scopes: assignment.scopes,
        granted_at: fmt_ts_zero(assignment.granted_at),
    }
}

fn audit_payload(event: crate::permission::domain::AuditEvent) -> permission::RoleAuditEvent {
    permission::RoleAuditEvent {
        id: event.id,
        action: event.action,
        app_id: event.app_id,
        role_id: event.role_id,
        actor_user_id: event.actor_user_id,
        target_user_id: event.target_user_id,
        target_group_id: event.target_group_id,
        before_json: event.before_json,
        after_json: event.after_json,
        reason: event.reason,
        created_at: fmt_ts_zero(event.created_at),
    }
}

async fn resolve_business(service: &PermissionService, user: &AuthUser) -> Result<i64, Response> {
    service
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn require_role_ceiling(
    service: &Arc<PermissionService>,
    user: &AuthUser,
    business_id: i64,
    role_id: i64,
    scopes: &[String],
) -> Result<Role, Response> {
    let role = service
        .get_managed_role(business_id, role_id)
        .await
        .map_err(|error_value| role_api_error(error_value, "Failed to get role"))?;
    require_rights(
        service,
        user,
        business_id,
        &role.app_id,
        role.permissions.as_deref().unwrap_or_default(),
        role.parent_role_id,
        scopes,
    )
    .await?;
    Ok(role)
}

async fn decode_optional_body<T: serde::de::DeserializeOwned + Default>(
    request: Request,
) -> Result<Option<T>, Response> {
    let bytes = read_limited_body(request.into_body(), 8 << 20)
        .await
        .map_err(|_| error(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    let trimmed = if let Some(start) = bytes.iter().position(|byte| !byte.is_ascii_whitespace()) {
        let end = bytes[start..]
            .iter()
            .rposition(|byte| !byte.is_ascii_whitespace())
            .map(|offset| start + offset + 1)
            .unwrap_or(start);
        &bytes[start..end]
    } else {
        &[][..]
    };
    if trimmed == &b"null"[..] {
        return Ok(None);
    }
    serde_json::from_slice::<T>(&bytes)
        .map(Some)
        .map_err(|_| error(StatusCode::BAD_REQUEST, "invalid request body"))
}

async fn list_permission_catalog(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user = auth_user.map(|Extension(user)| user);
    if !can_view_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    if resolve_business(&service, &user).await.is_err() {
        return permission_denied();
    }
    let entries = match service.list_permission_catalog().await {
        Ok(entries) => entries,
        Err(error_value) => {
            return role_api_error(error_value, "Failed to list permission catalog")
        }
    };
    json_response(
        StatusCode::OK,
        &permission::ListPermissionCatalogResponse {
            permissions: entries
                .into_iter()
                .map(|entry| permission::PermissionDefinition {
                    key: entry.key,
                    app_id: entry.app_id,
                    resource: entry.resource,
                    action: entry.action,
                    is_sensitive: entry.is_sensitive,
                    is_high_risk: entry.is_high_risk,
                })
                .collect(),
        },
    )
}

async fn list_roles(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let app_id = first_query_value(raw_query.as_deref(), "app_id").unwrap_or_default();
    let page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let user = auth_user.map(|Extension(user)| user);
    if !can_view_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = match service
        .list_managed_roles(
            business_id,
            RoleFilter {
                app_id,
                page,
                page_size,
            },
        )
        .await
    {
        Ok(page) => page,
        Err(error_value) => return role_api_error(error_value, "Failed to list roles"),
    };
    let next = next_page(page.page, page.page_size, page.total);
    json_response(
        StatusCode::OK,
        &permission::ListRolesResponse {
            roles: page.roles.into_iter().map(role_payload).collect(),
            page: page.page as i32,
            page_size: page.page_size as i32,
            total: page.total,
            next_page: next,
        },
    )
}

async fn create_role(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: permission::CreateRoleRequest =
        match onion_platform::http::contract_body(request).await {
            Ok(value) => value,
            Err(response) => return response,
        };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_edit_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Name is required");
    }
    let app_id = req.app_id.clone().unwrap_or_default();
    if let Err(response) = require_rights(
        &service,
        &user,
        business_id,
        &app_id,
        &req.permissions,
        req.parent_role_id,
        &[],
    )
    .await
    {
        return response;
    }
    let role = match service
        .create_managed_role(
            business_id,
            user.user_id,
            CreateRoleInput {
                name: req.name.clone(),
                description: req.description.clone(),
                app_id: req.app_id.clone().unwrap_or_default(),
                role_key: req.role_key.clone().unwrap_or_default(),
                level: req.level.unwrap_or(0),
                parent_role_id: req.parent_role_id,
                scope_rules: req.scope_rules.clone(),
                permissions: req.permissions.clone(),
            },
        )
        .await
    {
        Ok(role) => role,
        Err(error_value) => return role_api_error(error_value, "Failed to create role"),
    };
    json_response(
        StatusCode::OK,
        &permission::CreateRoleResponse {
            role: Some(Box::new(role_payload(role))),
        },
    )
}

async fn update_role(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let body: Option<permission::UpdateRoleBody> = match decode_optional_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &body {
        if body.name.is_empty() {
            violations.push("body: name is required".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_edit_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    if id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Role id is required");
    }
    let Some(body) = body else {
        return error(StatusCode::BAD_REQUEST, "Request body is required");
    };
    if body.name.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Name is required");
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let role = match require_role_ceiling(&service, &user, business_id, id, &[]).await {
        Ok(role) => role,
        Err(response) => return response,
    };
    let permissions = body.permissions.clone();
    if let Err(response) = require_rights(
        &service,
        &user,
        business_id,
        &role.app_id,
        &permissions,
        body.parent_role_id,
        &[],
    )
    .await
    {
        return response;
    }
    let updated = match service
        .update_managed_role(
            business_id,
            user.user_id,
            UpdateRoleInput {
                id,
                name: body.name.clone(),
                description: body.description.clone(),
                app_id: body.app_id.clone().unwrap_or_default(),
                level: body.level.unwrap_or(0),
                parent_role_id: body.parent_role_id,
                scope_rules: body.scope_rules.clone(),
                permissions,
            },
        )
        .await
    {
        Ok(role) => role,
        Err(error_value) => return role_api_error(error_value, "Failed to update role"),
    };
    json_response(
        StatusCode::OK,
        &permission::UpdateRoleResponse {
            message: "Role updated".into(),
            role: Some(Box::new(role_payload(updated))),
        },
    )
}

async fn delete_role(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_archive_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    if id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Role id is required");
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = require_role_ceiling(&service, &user, business_id, id, &[]).await {
        return response;
    }
    if let Err(error_value) = service
        .archive_managed_role(business_id, user.user_id, id, String::new())
        .await
    {
        return role_api_error(error_value, "Failed to archive role");
    }
    json_response(
        StatusCode::OK,
        &permission::DeleteRoleResponse {
            message: "Role archived".into(),
        },
    )
}

async fn get_role(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_view_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let role = match service.get_managed_role(business_id, id).await {
        Ok(role) => role,
        Err(error_value) => return role_api_error(error_value, "Failed to get role"),
    };
    json_response(
        StatusCode::OK,
        &permission::GetRoleResponse {
            role: Some(Box::new(role_payload(role))),
        },
    )
}

async fn clone_role(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: permission::CloneRoleRequest =
        match onion_platform::http::contract_body(request).await {
            Ok(value) => value,
            Err(response) => return response,
        };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_edit_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = require_role_ceiling(&service, &user, business_id, req.id, &[]).await {
        return response;
    }
    let role = match service
        .clone_managed_role(
            business_id,
            user.user_id,
            req.id,
            req.name.clone(),
            req.description.clone(),
        )
        .await
    {
        Ok(role) => role,
        Err(error_value) => return role_api_error(error_value, "Failed to clone role"),
    };
    json_response(
        StatusCode::OK,
        &permission::CloneRoleResponse {
            role: Some(Box::new(role_payload(role))),
        },
    )
}

async fn archive_role(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: permission::ArchiveRoleRequest =
        match onion_platform::http::contract_body(request).await {
            Ok(value) => value,
            Err(response) => return response,
        };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_archive_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = require_role_ceiling(&service, &user, business_id, req.id, &[]).await {
        return response;
    }
    let role = match service
        .archive_managed_role(business_id, user.user_id, req.id, req.reason.clone())
        .await
    {
        Ok(role) => role,
        Err(error_value) => return role_api_error(error_value, "Failed to archive role"),
    };
    json_response(
        StatusCode::OK,
        &permission::ArchiveRoleResponse {
            role: Some(Box::new(role_payload(role))),
        },
    )
}

async fn list_role_assignments(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let role_id = if first_query_value(raw_query.as_deref(), "role_id").is_some() {
        match parse_query_i64(raw_query.as_deref(), "role_id") {
            Ok(value) => Some(value),
            Err(response) => return response,
        }
    } else {
        None
    };
    let app_id = first_query_value(raw_query.as_deref(), "app_id").unwrap_or_default();
    let page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let user = auth_user.map(|Extension(user)| user);
    if !can_view_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = match service
        .list_managed_assignments(
            business_id,
            AssignmentFilter {
                role_id,
                app_id,
                page,
                page_size,
            },
        )
        .await
    {
        Ok(page) => page,
        Err(error_value) => return role_api_error(error_value, "Failed to list role assignments"),
    };
    let next = next_page(page.page, page.page_size, page.total);
    json_response(
        StatusCode::OK,
        &permission::ListRoleAssignmentsResponse {
            assignments: page
                .assignments
                .into_iter()
                .map(assignment_payload)
                .collect(),
            page: page.page as i32,
            page_size: page.page_size as i32,
            total: page.total,
            next_page: next,
        },
    )
}

async fn assign_role(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: permission::AssignRoleRequest =
        match onion_platform::http::contract_body(request).await {
            Ok(value) => value,
            Err(response) => return response,
        };
    let mut violations = Vec::new();
    match req.role_id {
        None => violations.push("role_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("role_id must be greater than 0".to_string()),
        _ => {}
    }
    if req.app_id.is_empty() {
        violations.push("app_id is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_edit_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let role_id = req.role_id.unwrap_or(0);
    if let Err(response) =
        require_role_ceiling(&service, &user, business_id, role_id, &req.scopes).await
    {
        return response;
    }
    let assignment = match service
        .assign_managed_role(
            business_id,
            user.user_id,
            AssignRoleInput {
                role_id,
                app_id: req.app_id.clone(),
                user_id: req.user_id,
                group_id: req.group_id,
                is_primary: req.is_primary,
                scopes: req.scopes.clone(),
            },
        )
        .await
    {
        Ok(assignment) => assignment,
        Err(error_value) => return role_api_error(error_value, "Failed to assign role"),
    };
    json_response(
        StatusCode::OK,
        &permission::AssignRoleResponse {
            assignment: Some(Box::new(assignment_payload(assignment))),
        },
    )
}

async fn remove_role_assignment(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_edit_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let assignment = match service.get_managed_assignment(business_id, id).await {
        Ok(assignment) => assignment,
        Err(error_value) => return role_api_error(error_value, "Failed to get role assignment"),
    };
    if let Err(response) = require_role_ceiling(
        &service,
        &user,
        business_id,
        assignment.role_id,
        &assignment.scopes,
    )
    .await
    {
        return response;
    }
    if let Err(error_value) = service
        .remove_managed_assignment(business_id, user.user_id, id)
        .await
    {
        return role_api_error(error_value, "Failed to revoke role assignment");
    }
    json_response(
        StatusCode::OK,
        &permission::RemoveRoleAssignmentResponse {
            message: "Role assignment revoked".into(),
        },
    )
}

async fn preview_permission_impact(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: permission::PreviewPermissionImpactRequest =
        match onion_platform::http::contract_body(request).await {
            Ok(value) => value,
            Err(response) => return response,
        };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if !can_edit_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let impact = match service
        .preview_managed_permission_impact(business_id, req.id, req.permissions.clone())
        .await
    {
        Ok(impact) => impact,
        Err(error_value) => {
            return role_api_error(error_value, "Failed to preview permission impact")
        }
    };
    json_response(
        StatusCode::OK,
        &permission::PreviewPermissionImpactResponse {
            added_permissions: impact.added_permissions,
            removed_permissions: impact.removed_permissions,
            affected_member_count: impact.affected_member_count,
        },
    )
}

async fn list_role_audit(
    State(service): State<Arc<PermissionService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let role_id = if first_query_value(raw_query.as_deref(), "role_id").is_some() {
        match parse_query_i64(raw_query.as_deref(), "role_id") {
            Ok(value) => Some(value),
            Err(response) => return response,
        }
    } else {
        None
    };
    let page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let user = auth_user.map(|Extension(user)| user);
    if !can_view_roles(user.as_ref()) {
        return permission_denied();
    }
    let user = user.unwrap();
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = match service
        .list_managed_audit(
            business_id,
            AuditFilter {
                role_id,
                page,
                page_size,
            },
        )
        .await
    {
        Ok(page) => page,
        Err(error_value) => {
            return role_api_error(error_value, "Failed to list role audit history")
        }
    };
    let next = next_page(page.page, page.page_size, page.total);
    json_response(
        StatusCode::OK,
        &permission::ListRoleAuditResponse {
            events: page.events.into_iter().map(audit_payload).collect(),
            page: page.page as i32,
            page_size: page.page_size as i32,
            total: page.total,
            next_page: next,
        },
    )
}
