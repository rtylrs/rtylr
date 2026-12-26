use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    contract_body, json_response, parse_query_i32, validation_error_response,
};
use voxie_contracts::contracts::hub::team::access::v1::types as access;
use voxie_contracts::contracts::hub::team::groups::v1::types as groups;
use voxie_contracts::contracts::hub::team::invitations::v1::types as invitations;
use voxie_contracts::contracts::hub::team::members::v1::types as members;
use voxie_contracts::contracts::hub::team::permissions::v1::types as permissions;
use voxie_contracts::contracts::hub::user::v1::types as hub_user;

use crate::authorization::{assignments_to_proto, effective_access_to_proto, is_tenant_app_id};
use crate::team::domain::{
    AppRoleAssignmentInput, BulkInviteInput, Group, GroupDetail, GroupSummary, InviteUserInput,
    StaffUser, TeamError, UpdatePermissionsInput,
};
use crate::team::service::TeamService;
use crate::util::{error, fmt_ts_zero, parse_path_i64, permission_denied};

pub fn router(service: Arc<TeamService>) -> Router {
    Router::new()
        .route(
            "/hub/team/access/v1/requests",
            post(request_access).get(list_access_requests),
        )
        .route(
            "/hub/team/access/v1/requests/{id}/approve",
            post(approve_access_request),
        )
        .route(
            "/hub/team/groups/v1/groups",
            get(list_groups).post(create_group),
        )
        .route(
            "/hub/team/groups/v1/groups/{id}",
            get(get_group_detail).put(update_group).delete(delete_group),
        )
        .route(
            "/hub/team/groups/v1/groups/{id}/members",
            post(add_group_members),
        )
        .route(
            "/hub/team/groups/v1/groups/{id}/members/{user_id}",
            delete(remove_group_member),
        )
        .route(
            "/hub/team/groups/v1/users/{user_id}/groups",
            get(get_user_groups),
        )
        .route("/hub/team/members/v1/members", get(list_team))
        .route(
            "/hub/team/members/v1/members/{user_id}",
            get(get_member).delete(remove_member),
        )
        .route("/hub/team/invitations/v1/invitations", post(invite_user))
        .route(
            "/hub/team/invitations/v1/invitations/bulk",
            post(bulk_invite),
        )
        .route(
            "/hub/team/invitations/v1/invitations/{user_id}/resend",
            post(resend_invitation),
        )
        .route(
            "/hub/team/invitations/v1/invitations/verify",
            post(verify_invite),
        )
        .route(
            "/hub/team/invitations/v1/invitations/accept",
            post(accept_invite),
        )
        .route(
            "/hub/team/permissions/v1/permissions/{user_id}",
            put(update_permissions),
        )
        .with_state(service)
}

fn require_hub_permission(user: &AuthUser, permission: &str) -> Result<(), Response> {
    if !user.has_dashboard_permission(permission) && !user.is_business_admin() {
        return Err(permission_denied());
    }
    Ok(())
}

async fn resolve_business(service: &TeamService, user: &AuthUser) -> Result<i64, Response> {
    service
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn team_manager(service: &TeamService, user: &AuthUser) -> Result<(i64, i64), Response> {
    let business_id = resolve_business(service, user).await?;
    service
        .require_team_manager(user.user_id, business_id)
        .await
        .map_err(|_| permission_denied())?;
    Ok((business_id, user.user_id))
}

fn parse_assignments(
    values: &[hub_user::PermissionProfileAssignment],
) -> Result<Vec<AppRoleAssignmentInput>, String> {
    let mut assignments = Vec::with_capacity(values.len());
    for value in values {
        if value.app_id.is_empty() {
            return Err("permission profile assignment requires an app id".into());
        }
        let mut role_ids = Vec::with_capacity(value.permission_profile_ids.len());
        for raw in &value.permission_profile_ids {
            let role_id = raw
                .parse::<i64>()
                .ok()
                .filter(|id| *id > 0)
                .ok_or_else(|| format!("invalid permission profile id: {raw}"))?;
            role_ids.push(role_id);
        }
        let mut scopes = Vec::with_capacity(value.scopes.len());
        for scope in &value.scopes {
            if scope.scope_type.is_empty() || scope.scope_id.is_empty() {
                return Err("permission scope requires a type and id".into());
            }
            scopes.push(onion_platform::authorization::Scope {
                scope_type: scope.scope_type.clone(),
                id: scope.scope_id.clone(),
            });
        }
        assignments.push(AppRoleAssignmentInput {
            app_id: value.app_id.clone(),
            role_ids,
            primary_role_id: None,
            source: "explicit".into(),
            status: "active".into(),
            scopes,
            group_id: None,
        });
    }
    Ok(assignments)
}

fn staff_payload(user: StaffUser) -> members::StaffUserPayload {
    let created_at = fmt_ts_zero(user.created_at);
    let licensed_app_ids = user.licensed_app_ids.clone();
    let permission_profile_assignments = assignments_to_proto(&user.permission_profile_assignments);
    let effective_access = user
        .effective_access
        .as_ref()
        .map(|access| Box::new(effective_access_to_proto(access)));
    members::StaffUserPayload {
        id: user.id,
        email: user.email,
        full_name: user.full_name,
        created_at,
        is_active: user.is_active,
        invitation_pending: user.invitation_pending,
        member_type: user.member_type,
        licensed_app_ids,
        permission_profile_assignments,
        effective_access,
    }
}

fn group_payload(group: Group) -> groups::Group {
    groups::Group {
        id: group.id,
        business_id: group.business_id,
        name: group.name,
        description: group.description,
        color: group.color,
        licensed_app_ids: group.licensed_app_ids,
        permission_profile_assignments: assignments_to_proto(&group.permission_profile_assignments),
        member_count: group.member_count,
        created_at: fmt_ts_zero(group.created_at),
        updated_at: fmt_ts_zero(group.updated_at),
    }
}

fn group_detail_payload(detail: GroupDetail) -> groups::GroupDetail {
    let members: Vec<groups::GroupMember> = detail
        .members
        .into_iter()
        .map(|member| groups::GroupMember {
            user_id: member.user_id,
            email: member.email,
            full_name: member.full_name,
            added_at: fmt_ts_zero(member.added_at),
        })
        .collect();
    let member_count = members.len() as i32;
    let group = group_payload(detail.group);
    groups::GroupDetail {
        id: group.id,
        business_id: group.business_id,
        name: group.name,
        description: group.description,
        color: group.color,
        licensed_app_ids: group.licensed_app_ids,
        permission_profile_assignments: group.permission_profile_assignments,
        member_count,
        created_at: group.created_at,
        updated_at: group.updated_at,
        members,
    }
}

fn group_summary_payload(summary: GroupSummary) -> groups::GroupSummary {
    groups::GroupSummary {
        id: summary.id,
        name: summary.name,
        color: summary.color,
    }
}

async fn request_access(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: access::RequestAccessRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.app.is_empty() {
        return validation_error_response(vec!["app is required".into()]);
    }
    if !is_tenant_app_id(&req.app) {
        return validation_error_response(vec!["app is not a known app".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    // Someone removed from this business stays signed in while they belong to another.
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service
        .request_access(business_id, user.user_id, &req.app)
        .await
        .is_err()
    {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to request access",
        );
    }
    let (requester_email, requester_name) = service.get_user_info(user.user_id).await;
    let requester_name = if requester_name.is_empty() {
        requester_email.clone()
    } else {
        requester_name
    };
    service
        .notify_admins_of_access_request(business_id, &requester_name, &req.app)
        .await;
    let _ = service
        .enqueue_access_request_email(business_id, &requester_name, &requester_email, &req.app)
        .await;
    json_response(
        StatusCode::OK,
        &access::RequestAccessResponse {
            message: "Access requested".into(),
        },
    )
}

async fn list_access_requests(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:view") {
        return response;
    }
    let requests = match service
        .list_access_requests(user.user_id, user.business_id)
        .await
    {
        Ok(requests) => requests,
        Err(TeamError::Forbidden) => return permission_denied(),
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list access requests",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &access::ListAccessRequestsResponse {
            requests: requests
                .into_iter()
                .map(|item| access::AccessRequest {
                    id: item.id,
                    user_id: item.user_id,
                    app: item.app,
                    requester_name: item.requester_name,
                    requester_email: item.requester_email,
                    created_at: fmt_ts_zero(item.created_at),
                    ..Default::default()
                })
                .collect(),
        },
    )
}

async fn approve_access_request(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: access::ApproveAccessRequestRequest = match contract_body(request).await {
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
    match req.user_id {
        None => violations.push("user_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("user_id must be greater than 0".to_string()),
        _ => {}
    }
    if req.app.is_empty() {
        violations.push("app is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:edit") {
        return response;
    }
    if req.id <= 0 {
        return error(StatusCode::BAD_REQUEST, "invalid request id");
    }
    let user_id = req.user_id.unwrap_or(0);
    if user_id <= 0 || req.app.is_empty() {
        return error(StatusCode::BAD_REQUEST, "user_id and app are required");
    }
    if let Err(error_value) = service
        .approve_access_request(user.user_id, user.business_id, req.id, user_id, &req.app)
        .await
    {
        return match error_value {
            TeamError::Forbidden => permission_denied(),
            TeamError::InactiveMember => json_response(
                StatusCode::CONFLICT,
                &serde_json::json!({
                    "code": "member_inactive",
                    "message": "This person is not an active member of the team. Their request was closed.",
                }),
            ),
            _ => error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to approve access request",
            ),
        };
    }
    json_response(
        StatusCode::OK,
        &access::ApproveAccessRequestResponse {
            message: "Access granted".into(),
        },
    )
}

async fn list_groups(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:groups:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let groups = match service.list_groups(business_id).await {
        Ok(groups) => groups,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list groups"),
    };
    json_response(
        StatusCode::OK,
        &groups::ListGroupsResponse {
            groups: groups.into_iter().map(group_payload).collect(),
        },
    )
}

async fn create_group(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: groups::CreateGroupRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:groups:manage") {
        return response;
    }
    let (business_id, actor_id) = match team_manager(&service, &user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return error(StatusCode::BAD_REQUEST, "name is required");
    }
    let assignments = match parse_assignments(&req.permission_profile_assignments) {
        Ok(value) => value,
        Err(message) => return error(StatusCode::BAD_REQUEST, &message),
    };
    let color = if req.color.is_empty() {
        "#6366f1"
    } else {
        req.color.as_str()
    };
    let group_id = match service
        .create_group(
            actor_id,
            business_id,
            &req.name,
            &req.description,
            color,
            &req.licensed_app_ids,
            &assignments,
        )
        .await
    {
        Ok(id) => id,
        Err(TeamError::DelegationCeiling) => return permission_denied(),
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create group"),
    };
    let group = match service.get_group(business_id, group_id).await {
        Ok(group) => group,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to fetch group"),
    };
    json_response(
        StatusCode::OK,
        &groups::CreateGroupResponse {
            group: Some(Box::new(group_payload(group))),
        },
    )
}

async fn get_group_detail(
    State(service): State<Arc<TeamService>>,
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
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:groups:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Invalid group id");
    }
    let detail = match service.get_group_detail(business_id, id).await {
        Ok(detail) => detail,
        Err(message) => {
            let lower = message.to_lowercase();
            if lower.contains("no rows") || lower.contains("group not found") {
                return error(StatusCode::NOT_FOUND, "Group not found");
            }
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get group detail",
            );
        }
    };
    json_response(
        StatusCode::OK,
        &groups::GetGroupDetailResponse {
            group: Some(Box::new(group_detail_payload(detail))),
        },
    )
}

async fn update_group(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: groups::UpdateGroupRequest = match contract_body(request).await {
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
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:groups:manage") {
        return response;
    }
    let (business_id, actor_id) = match team_manager(&service, &user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Invalid group id");
    }
    if req.name.is_empty() {
        return error(StatusCode::BAD_REQUEST, "name is required");
    }
    let assignments = match parse_assignments(&req.permission_profile_assignments) {
        Ok(value) => value,
        Err(message) => return error(StatusCode::BAD_REQUEST, &message),
    };
    if let Err(error_value) = service
        .update_group(
            actor_id,
            business_id,
            id,
            &req.name,
            &req.description,
            &req.color,
            &req.licensed_app_ids,
            &assignments,
        )
        .await
    {
        match error_value {
            TeamError::DelegationCeiling => return permission_denied(),
            TeamError::GroupNotFound => return error(StatusCode::NOT_FOUND, "Group not found"),
            _ => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update group"),
        }
    }
    let group = match service.get_group(business_id, id).await {
        Ok(group) => group,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to fetch group"),
    };
    json_response(
        StatusCode::OK,
        &groups::UpdateGroupResponse {
            group: Some(Box::new(group_payload(group))),
        },
    )
}

async fn delete_group(
    State(service): State<Arc<TeamService>>,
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
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:groups:manage") {
        return response;
    }
    let (business_id, actor_id) = match team_manager(&service, &user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Invalid group id");
    }
    if let Err(error_value) = service.delete_group(actor_id, business_id, id).await {
        match error_value {
            TeamError::DelegationCeiling => return permission_denied(),
            TeamError::GroupNotFound => return error(StatusCode::NOT_FOUND, "Group not found"),
            _ => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete group"),
        }
    }
    json_response(
        StatusCode::OK,
        &groups::DeleteGroupResponse {
            message: "Group deleted".into(),
        },
    )
}

async fn add_group_members(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: groups::AddGroupMembersRequest = match contract_body(request).await {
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
    if req.user_ids.is_empty() {
        violations.push("user_ids must have at least 1 items".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:groups:manage") {
        return response;
    }
    let (business_id, actor_id) = match team_manager(&service, &user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Invalid group id");
    }
    if req.user_ids.is_empty() {
        return error(StatusCode::BAD_REQUEST, "user_ids is required");
    }
    let Ok(known) = service
        .existing_member_ids(business_id, &req.user_ids)
        .await
    else {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to validate members",
        );
    };
    for user_id in &req.user_ids {
        if *user_id <= 0 {
            return error(
                StatusCode::BAD_REQUEST,
                "user_ids must contain positive ids",
            );
        }
        if !known.contains(user_id) {
            return error(
                StatusCode::BAD_REQUEST,
                "user_ids must belong to the current business",
            );
        }
    }
    if let Err(error_value) = service
        .add_group_members(req.id, business_id, actor_id, &req.user_ids)
        .await
    {
        if matches!(error_value, TeamError::DelegationCeiling) {
            return permission_denied();
        }
        return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to add members");
    }
    json_response(
        StatusCode::OK,
        &groups::AddGroupMembersResponse {
            added: req.user_ids.len() as i32,
            message: "Members added".into(),
        },
    )
}

async fn remove_group_member(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path((raw_id, raw_user_id)): Path<(String, String)>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let user_id = match parse_path_i64(&raw_user_id, "user_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if user_id <= 0 {
        violations.push("user_id must be greater than 0".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:groups:manage") {
        return response;
    }
    let (business_id, actor_id) = match team_manager(&service, &user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id <= 0 || user_id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Invalid group or user id");
    }
    if let Err(error_value) = service
        .remove_group_member(actor_id, business_id, id, user_id)
        .await
    {
        match error_value {
            TeamError::DelegationCeiling => return permission_denied(),
            TeamError::PermissionNotFound | TeamError::GroupNotFound => {
                return error(StatusCode::NOT_FOUND, "Group not found")
            }
            _ => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to remove member"),
        }
    }
    json_response(
        StatusCode::OK,
        &groups::RemoveGroupMemberResponse {
            message: "Member removed".into(),
        },
    )
}

async fn get_user_groups(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_user_id): Path<String>,
) -> Response {
    let user_id = match parse_path_i64(&raw_user_id, "user_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if user_id <= 0 {
        return validation_error_response(vec!["user_id must be greater than 0".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:groups:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if user_id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Invalid user id");
    }
    let groups = match service.get_user_groups(business_id, user_id).await {
        Ok(groups) => groups,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get user groups",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &groups::GetUserGroupsResponse {
            groups: groups.into_iter().map(group_summary_payload).collect(),
        },
    )
}

async fn list_team(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let mut page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let mut page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if page < 1 {
        page = 1;
    }
    if page_size < 1 {
        page_size = 50;
    }
    if page_size > 500 {
        page_size = 500;
    }
    let (users, _) = match service
        .list_staff_users_by_business(business_id, page, page_size)
        .await
    {
        Ok(result) => result,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list users"),
    };
    let total = match service.count_staff_users_by_business(business_id).await {
        Ok(total) => total,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to count users"),
    };
    let total = total.min(i32::MAX as i64) as i32;
    json_response(
        StatusCode::OK,
        &members::ListTeamResponse {
            users: users.into_iter().map(staff_payload).collect(),
            total,
        },
    )
}

async fn get_member(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_user_id): Path<String>,
) -> Response {
    let member_id = match parse_path_i64(&raw_user_id, "user_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if member_id <= 0 {
        return validation_error_response(vec!["user_id must be greater than 0".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:view") {
        return response;
    }
    if member_id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Invalid member id");
    }
    let member = match service.get_staff_user(user.business_id, member_id).await {
        Ok(member) => member,
        Err(TeamError::UserNotFound) => return error(StatusCode::NOT_FOUND, "Member not found"),
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get member"),
    };
    let groups = member
        .groups
        .iter()
        .map(|group| groups::GroupSummary {
            id: group.id,
            name: group.name.clone(),
            color: group.color.clone(),
        })
        .collect();
    let staff = staff_payload(member);
    json_response(
        StatusCode::OK,
        &members::GetMemberResponse {
            user: Some(Box::new(members::StaffUserWithGroups {
                id: staff.id,
                email: staff.email,
                full_name: staff.full_name,
                created_at: staff.created_at,
                is_active: staff.is_active,
                invitation_pending: staff.invitation_pending,
                member_type: staff.member_type,
                licensed_app_ids: staff.licensed_app_ids,
                permission_profile_assignments: staff.permission_profile_assignments,
                effective_access: staff.effective_access,
                groups,
            })),
        },
    )
}

async fn remove_member(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_user_id): Path<String>,
) -> Response {
    let member_id = match parse_path_i64(&raw_user_id, "user_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if member_id <= 0 {
        return validation_error_response(vec!["user_id must be greater than 0".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:deactivate") {
        return response;
    }
    if member_id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Invalid member id");
    }
    if let Err(error_value) = service
        .deactivate_user(user.user_id, user.business_id, member_id)
        .await
    {
        match error_value {
            TeamError::Forbidden => return permission_denied(),
            TeamError::UserNotFound => return error(StatusCode::NOT_FOUND, "Member not found"),
            _ => {
                return error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to deactivate member",
                )
            }
        }
    }
    let _ = service.record_seat_change(user.business_id).await;
    json_response(
        StatusCode::OK,
        &members::RemoveMemberResponse {
            message: "Member deactivated".into(),
        },
    )
}

async fn invite_user(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: invitations::InviteUserRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.email.is_empty() {
        violations.push("email is required".to_string());
    }
    if !req.email.is_empty() && !onion_platform::http::valid_email(&req.email) {
        violations.push("email must be a valid email".to_string());
    }
    if req.full_name.is_empty() {
        violations.push("full_name is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:invite") {
        return response;
    }
    let assignments = match parse_assignments(&req.permission_profile_assignments) {
        Ok(value) => value,
        Err(message) => return error(StatusCode::BAD_REQUEST, &message),
    };
    let group_ids = req.group_ids.clone();
    let mut password = req.password.clone().unwrap_or_default();
    let provisioning_mode = req.provisioning_mode.clone().unwrap_or_default();
    if provisioning_mode == "direct_credentials" && password.is_empty() {
        password = req.temporary_password.clone().unwrap_or_default();
    }
    let input = InviteUserInput {
        email: req.email.clone(),
        username: req.username.clone().unwrap_or_default(),
        full_name: req.full_name.clone(),
        password: password.clone(),
        member_type: req.member_type.clone(),
        licensed_app_ids: req.licensed_app_ids.clone(),
        provisioning_mode: provisioning_mode.clone(),
        permission_profile_assignments: assignments,
        group_ids,
    };
    let (user_id, token) = match service
        .invite_user(user.user_id, user.business_id, input)
        .await
    {
        Ok(result) => result,
        Err(error_value) => {
            return match error_value {
                TeamError::UnknownApp(app) => {
                    error(StatusCode::BAD_REQUEST, &format!("Unknown app: {app}"))
                }
                TeamError::SeatLimitExceeded => error(
                    StatusCode::PAYMENT_REQUIRED,
                    "Your plan's seat limit has been reached",
                ),
                TeamError::Forbidden => permission_denied(),
                TeamError::UserNotFound => error(StatusCode::NOT_FOUND, "User not found"),
                TeamError::AlreadyMember => json_response(
                    StatusCode::CONFLICT,
                    &serde_json::json!({
                        "code": "already_member",
                        "message": "This person is already a member of this business",
                    }),
                ),
                TeamError::AddressRefused => json_response(
                    StatusCode::BAD_REQUEST,
                    &serde_json::json!({
                        "code": "address_not_accepted",
                        "message": "This address cannot be invited. Check it for typing mistakes",
                    }),
                ),
                TeamError::Other(message) => {
                    let lower = message.to_lowercase();
                    if lower.contains("permission profile")
                        || lower.contains("username")
                        || lower.contains("direct credentials")
                    {
                        error(StatusCode::BAD_REQUEST, &message)
                    } else {
                        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to invite user")
                    }
                }
                _ => error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to invite user"),
            };
        }
    };
    let _ = service.record_seat_change(user.business_id).await;
    if password.is_empty() && !token.is_empty() {
        let invite_link = format!("{}/invite/{token}", service.auth_app_url);
        let sender = service.invite_sender(user.user_id, user.business_id).await;
        let _ = service
            .enqueue_invite_email(&sender, user_id, &invite_link)
            .await;
        return json_response(
            StatusCode::OK,
            &invitations::InviteUserResponse {
                user_id,
                message: "Invitation sent".into(),
            },
        );
    }
    json_response(
        StatusCode::OK,
        &invitations::InviteUserResponse {
            user_id,
            message: "Member created".into(),
        },
    )
}

async fn bulk_invite(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: invitations::BulkInviteRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.emails.is_empty() {
        return validation_error_response(vec!["emails must have at least 1 items".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:invite") {
        return response;
    }
    if team_manager(&service, &user).await.is_err() {
        return permission_denied();
    }
    if req.emails.is_empty() {
        return error(StatusCode::BAD_REQUEST, "emails is required");
    }
    let assignments = match parse_assignments(&req.permission_profile_assignments) {
        Ok(value) => value,
        Err(message) => return error(StatusCode::BAD_REQUEST, &message),
    };
    let results = match service
        .bulk_invite(
            user.user_id,
            user.business_id,
            BulkInviteInput {
                emails: req.emails.clone(),
                member_type: req.member_type.clone(),
                licensed_app_ids: req.licensed_app_ids.clone(),
                permission_profile_assignments: assignments,
                group_ids: req.group_ids.clone(),
            },
        )
        .await
    {
        Ok(results) => results,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Bulk invite failed"),
    };
    let sender = service.invite_sender(user.user_id, user.business_id).await;
    let mut payloads = Vec::with_capacity(results.len());
    for result in results {
        let mut message = result.message;
        if result.status == "invited" && !result.token.is_empty() {
            let invite_link = format!("{}/invite/{}", service.auth_app_url, result.token);
            if service
                .enqueue_invite_email(&sender, result.user_id, &invite_link)
                .await
                .is_err()
            {
                message = "invitation created but the invitation email could not be sent".into();
            }
        }
        payloads.push(invitations::BulkInviteResult {
            email: result.email,
            user_id: result.user_id,
            status: result.status,
            message,
        });
    }
    json_response(
        StatusCode::OK,
        &invitations::BulkInviteResponse {
            results: payloads,
            message: "Bulk invite complete".into(),
        },
    )
}

async fn resend_invitation(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_user_id): Path<String>,
) -> Response {
    let user_id = match parse_path_i64(&raw_user_id, "user_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if user_id <= 0 {
        return validation_error_response(vec!["user_id must be greater than 0".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:invite") {
        return response;
    }
    let (_, token) = match service
        .resend_invitation(user.user_id, user.business_id, user_id)
        .await
    {
        Ok(result) => result,
        Err(TeamError::Forbidden) => return permission_denied(),
        Err(TeamError::UserNotFound) => return error(StatusCode::NOT_FOUND, "Member not found"),
        Err(TeamError::NoPendingInvitation) => {
            return json_response(
                StatusCode::CONFLICT,
                &serde_json::json!({
                    "code": "no_pending_invitation",
                    "message": "This person has no pending invitation",
                }),
            )
        }
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to send the invitation",
            )
        }
    };
    let sender = service.invite_sender(user.user_id, user.business_id).await;
    let invite_link = format!("{}/invite/{token}", service.auth_app_url);
    if service
        .enqueue_invite_email(&sender, user_id, &invite_link)
        .await
        .is_err()
    {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to send the invitation",
        );
    }
    json_response(
        StatusCode::OK,
        &invitations::ResendInvitationResponse {
            message: "Invitation sent".into(),
        },
    )
}

async fn verify_invite(State(service): State<Arc<TeamService>>, request: Request) -> Response {
    let req: invitations::VerifyInviteRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.token.is_empty() {
        return validation_error_response(vec!["token is required".into()]);
    }
    match service.verify_invite_token(&req.token).await {
        Ok(details) => json_response(
            StatusCode::OK,
            &invitations::VerifyInviteResponse {
                email: details.email,
                full_name: details.full_name,
                business_name: details.business_name,
                valid: true,
                ..Default::default()
            },
        ),
        Err(TeamError::TokenAlreadyUsed) => json_response(
            StatusCode::OK,
            &invitations::VerifyInviteResponse {
                accepted: true,
                ..Default::default()
            },
        ),
        Err(error_value) if error_value.is_refusal() => json_response(
            StatusCode::OK,
            &invitations::VerifyInviteResponse::default(),
        ),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not check the invitation",
        ),
    }
}

async fn accept_invite(State(service): State<Arc<TeamService>>, request: Request) -> Response {
    let req: invitations::AcceptInviteRequest = match contract_body(request).await {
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
        return validation_error_response(violations);
    }
    match service.accept_invite(&req.token, &req.password).await {
        Ok(_) => json_response(
            StatusCode::OK,
            &invitations::AcceptInviteResponse {
                message: "Password set successfully. You can now sign in.".into(),
            },
        ),
        Err(TeamError::TokenAlreadyUsed) => error(
            StatusCode::BAD_REQUEST,
            "This invitation has already been accepted",
        ),
        Err(TeamError::TokenExpired) => {
            error(StatusCode::BAD_REQUEST, "This invitation has expired")
        }
        Err(_) => error(StatusCode::BAD_REQUEST, "Invalid or expired invitation"),
    }
}

async fn update_permissions(
    State(service): State<Arc<TeamService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_user_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: permissions::UpdatePermissionsRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user_id = match parse_path_i64(&raw_user_id, "user_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.user_id = user_id;
    if req.user_id <= 0 {
        return validation_error_response(vec!["user_id must be greater than 0".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if let Err(response) = require_hub_permission(&user, "hub:team:edit") {
        return response;
    }
    if req.replace_licensed_app_ids && !user.has_dashboard_permission("hub:licenses:manage") {
        return permission_denied();
    }
    let permission_profile_assignments = if req.replace_permission_profile_assignments {
        match parse_assignments(&req.permission_profile_assignments) {
            Ok(value) => Some(value),
            Err(message) => return error(StatusCode::BAD_REQUEST, &message),
        }
    } else {
        None
    };
    let licensed_app_ids = req
        .replace_licensed_app_ids
        .then(|| req.licensed_app_ids.clone());
    let group_ids = req.replace_group_ids.then(|| req.group_ids.clone());
    let input = UpdatePermissionsInput {
        user_id: req.user_id,
        member_type: req.member_type.clone(),
        licensed_app_ids,
        permission_profile_assignments,
        full_name: req.full_name.clone(),
        group_ids,
    };
    if let Err(error_value) = service
        .update_permissions(user.user_id, user.business_id, input)
        .await
    {
        return match error_value {
            TeamError::Forbidden | TeamError::DelegationCeiling => permission_denied(),
            TeamError::UserNotFound | TeamError::PermissionNotFound => {
                error(StatusCode::NOT_FOUND, "Permission not found")
            }
            _ => error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update permissions",
            ),
        };
    }
    let access = match service
        .get_effective_access(user.business_id, req.user_id)
        .await
    {
        Ok(access) => access,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to resolve updated access",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &permissions::UpdatePermissionsResponse {
            effective_access: Some(Box::new(effective_access_to_proto(&access))),
        },
    )
}
