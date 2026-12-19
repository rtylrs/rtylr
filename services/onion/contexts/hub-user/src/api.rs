use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::{
    AssignmentSource, EffectiveAccess as PlatformEffectiveAccess, ProvisioningState,
    ProvisioningStatus as PlatformProvisioningStatus,
};
use onion_platform::http::{
    contract_body, json_response, onekit_error_response, valid_email, validation_error_response,
};
use voxie_contracts::contracts::hub::user::v1::types as dto;

use crate::application::UserService;
use crate::domain::{Avatar, Profile, SwitchBusinessError, UserError};

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<UserService>) -> Router {
    Router::new()
        .route("/hub/user/v1/users/me", get(get_me).patch(update_profile))
        .route("/hub/user/v1/users/me/avatar", put(update_avatar))
        .route("/hub/user/v1/users/avatars", get(list_business_avatars))
        .route("/hub/user/v1/users/password", post(change_password))
        .route("/hub/user/v1/users/switch-business", post(switch_business))
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn source_string(source: &AssignmentSource) -> String {
    match source {
        AssignmentSource::Explicit => "explicit".to_string(),
        AssignmentSource::Group => "group".to_string(),
        AssignmentSource::System => "system".to_string(),
        AssignmentSource::Other(value) => value.clone(),
    }
}

fn state_string(state: &ProvisioningState) -> String {
    match state {
        ProvisioningState::PendingInvitation => "pending_invitation".to_string(),
        ProvisioningState::PendingActivation => "pending_activation".to_string(),
        ProvisioningState::Active => "active".to_string(),
        ProvisioningState::Suspended => "suspended".to_string(),
        ProvisioningState::Revoked => "revoked".to_string(),
        ProvisioningState::Other(value) => value.clone(),
    }
}

fn map_effective_access(access: &PlatformEffectiveAccess) -> dto::EffectiveAccess {
    let licenses = access
        .licenses
        .iter()
        .map(|license| dto::LicenseAssignment {
            app_id: license.app_id.clone(),
            status: if license.active {
                "active".to_string()
            } else {
                "revoked".to_string()
            },
            assignment_source: source_string(&license.source),
            group_id: license.group_id.map(|id| id.to_string()),
            granted_at: license.granted_at.clone(),
            revoked_at: license.revoked_at.clone(),
        })
        .collect();
    let apps = access
        .apps
        .iter()
        .map(|app| {
            let mut keys: Vec<&String> = app.permission_scopes.keys().collect();
            keys.sort();
            let permission_scopes = keys
                .into_iter()
                .map(|key| dto::PermissionScopeGrant {
                    permission_key: key.clone(),
                    scopes: app.permission_scopes[key]
                        .iter()
                        .map(|scope| dto::PermissionScope {
                            scope_type: scope.scope_type.clone(),
                            scope_id: scope.id.clone(),
                        })
                        .collect(),
                })
                .collect();
            dto::EffectiveAppAccess {
                app_id: app.app_id.clone(),
                licensed: app.licensed,
                has_access: app.has_access,
                permissions: app.permissions.clone(),
                permission_scopes,
                sources: app.sources.iter().map(source_string).collect(),
            }
        })
        .collect();
    dto::EffectiveAccess {
        business_id: access.business_id.to_string(),
        dash_permissions: access.dash_permissions.clone(),
        subscribed_apps: access.subscribed_apps.clone(),
        licenses,
        apps,
        is_owner: access.is_owner,
        is_admin: access.is_admin,
        authorization_version: access.authorization_version,
    }
}

fn map_provisioning_status(status: &PlatformProvisioningStatus) -> dto::ProvisioningStatus {
    dto::ProvisioningStatus {
        mode: Some(status.mode.clone()),
        state: Some(state_string(&status.state)),
        email_verified: Some(status.email_verified),
        password_change_required: Some(status.password_change_required),
        mfa_required: Some(status.mfa_required),
        mfa_enrolled: Some(status.mfa_enrolled),
        mfa_verified: Some(status.mfa_verified),
        recovery_available: Some(status.recovery_available),
    }
}

fn map_avatar(avatar: &Avatar) -> dto::UserAvatar {
    dto::UserAvatar {
        kind: avatar.kind.clone(),
        url: if avatar.url.is_empty() {
            None
        } else {
            Some(avatar.url.clone())
        },
        style: if avatar.style.is_empty() {
            None
        } else {
            Some(avatar.style.clone())
        },
        seed: if avatar.seed.is_empty() {
            None
        } else {
            Some(avatar.seed.clone())
        },
        color: avatar.color,
        emoji: if avatar.emoji.is_empty() {
            None
        } else {
            Some(avatar.emoji.clone())
        },
    }
}

fn map_profile(profile: Profile) -> dto::GetMeResponse {
    dto::GetMeResponse {
        id: profile.id,
        email: profile.email,
        full_name: profile.full_name,
        business_id: profile.business_id,
        business_name: profile.business_name,
        is_console_admin: profile.is_console_admin,
        onboarded: profile.onboarded,
        effective_access: profile
            .effective_access
            .as_ref()
            .map(|access| Box::new(map_effective_access(access))),
        provisioning_status: profile
            .provisioning_status
            .as_ref()
            .map(|status| Box::new(map_provisioning_status(status))),
        avatar: profile
            .avatar
            .as_ref()
            .map(|avatar| Box::new(map_avatar(avatar))),
    }
}

fn daisy_profile(profile: Result<Profile, UserError>) -> Result<dto::GetMeResponse, Response> {
    match profile {
        Ok(profile) => Ok(map_profile(profile)),
        Err(UserError::UserNotFound) => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "User not found",
        )),
        Err(_) => Err(onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get user info",
        )),
    }
}

async fn get_me(
    State(service): State<Arc<UserService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    match daisy_profile(
        service
            .get_profile(auth_user.user_id, auth_user.business_id)
            .await,
    ) {
        Ok(response) => json_response(StatusCode::OK, &response),
        Err(response) => response,
    }
}

async fn update_profile(
    State(service): State<Arc<UserService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let req: dto::UpdateProfileRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if let Some(email) = &req.email {
        if !email.is_empty() && !valid_email(email) {
            violations.push("email must be a valid email".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    let user = match service.update_profile(auth_user.user_id, &req.name).await {
        Ok(user) => user,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update profile",
            )
        }
    };
    let response = match service
        .get_profile(auth_user.user_id, auth_user.business_id)
        .await
    {
        Ok(mut profile) => {
            profile.full_name = user.full_name.clone();
            map_profile(profile)
        }
        Err(_) => dto::GetMeResponse {
            id: user.id,
            email: user.email,
            full_name: user.full_name,
            is_console_admin: user.is_console_admin,
            ..Default::default()
        },
    };
    json_response(
        StatusCode::OK,
        &dto::UpdateProfileResponse {
            user: Some(Box::new(response)),
        },
    )
}

fn validate_change_password(req: &dto::ChangePasswordRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.current_password.is_empty() {
        violations.push("current_password is required".to_string());
    }
    if req.new_password.is_empty() {
        violations.push("new_password is required".to_string());
    }
    violations
}

async fn change_password(
    State(service): State<Arc<UserService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let req: dto::ChangePasswordRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_change_password(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    match service
        .change_password(auth_user.user_id, &req.current_password, &req.new_password)
        .await
    {
        Ok(()) => {}
        Err(UserError::InvalidCredentials) => {
            return onekit_error_response(StatusCode::UNAUTHORIZED, "Current password is incorrect")
        }
        Err(_) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "Failed to change password")
        }
    }
    if service
        .mark_password_changed(auth_user.user_id)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update account activation",
        );
    }
    json_response(StatusCode::OK, &dto::ChangePasswordResponse {})
}

async fn switch_business(
    State(service): State<Arc<UserService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let req: dto::SwitchBusinessRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.business_id {
        None => violations.push("business_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("business_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    let business_id = req.business_id.unwrap_or(0);
    if business_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "business_id is required");
    }
    match service
        .switch_business(
            auth_user.user_id,
            business_id,
            auth_user.session_id,
            req.refresh_token.as_deref().unwrap_or(""),
            &auth_user.platform,
            auth_user.platform_user_id,
            auth_user.plan_id,
        )
        .await
    {
        Ok(token) => json_response(StatusCode::OK, &dto::SwitchBusinessResponse { token }),
        Err(SwitchBusinessError::AccessDenied) => permission_denied(),
        Err(SwitchBusinessError::InvalidCredentials) => {
            onekit_error_response(StatusCode::UNAUTHORIZED, "Unauthorized")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to switch business",
        ),
    }
}

fn validate_avatar(avatar: &dto::UserAvatar) -> Vec<String> {
    let mut violations = Vec::new();
    if avatar.kind.is_empty() {
        violations.push("kind is required".to_string());
    }
    let kind_len = avatar.kind.chars().count();
    if !(1..=16).contains(&kind_len) {
        violations.push("kind must be between 1 and 16 characters".to_string());
    }
    if let Some(value) = &avatar.url {
        let len = value.chars().count();
        if len > 1024 {
            violations.push("url must be between 0 and 1024 characters".to_string());
        }
    }
    if let Some(value) = &avatar.style {
        let len = value.chars().count();
        if len > 32 {
            violations.push("style must be between 0 and 32 characters".to_string());
        }
    }
    if let Some(value) = &avatar.seed {
        let len = value.chars().count();
        if len > 64 {
            violations.push("seed must be between 0 and 64 characters".to_string());
        }
    }
    if let Some(value) = &avatar.emoji {
        let len = value.chars().count();
        if len > 32 {
            violations.push("emoji must be between 0 and 32 characters".to_string());
        }
    }
    violations
}

fn avatar_from_dto(input: &dto::UserAvatar) -> Avatar {
    Avatar {
        kind: input.kind.clone(),
        url: input.url.clone().unwrap_or_default(),
        style: input.style.clone().unwrap_or_default(),
        seed: input.seed.clone().unwrap_or_default(),
        color: input.color,
        emoji: input.emoji.clone().unwrap_or_default(),
    }
}

async fn update_avatar(
    State(service): State<Arc<UserService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let req: dto::UpdateAvatarRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Some(avatar) = &req.avatar {
        let inner = validate_avatar(avatar);
        if !inner.is_empty() {
            return validation_error_response(vec![format!("avatar: {}", inner.join("; "))]);
        }
    }
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    let avatar = req.avatar.as_deref().map(avatar_from_dto);
    match service.update_avatar(auth_user.user_id, avatar).await {
        Ok(()) => {}
        Err(UserError::AvatarInvalid) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "That avatar can't be used")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update avatar",
            )
        }
    }
    match daisy_profile(
        service
            .get_profile(auth_user.user_id, auth_user.business_id)
            .await,
    ) {
        Ok(user) => json_response(
            StatusCode::OK,
            &dto::UpdateAvatarResponse {
                user: Some(Box::new(user)),
            },
        ),
        Err(response) => response,
    }
}

async fn list_business_avatars(
    State(service): State<Arc<UserService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    if auth_user.business_id <= 0 {
        return json_response(
            StatusCode::OK,
            &dto::ListBusinessAvatarsResponse {
                avatars: Vec::new(),
            },
        );
    }
    let entries = match service.list_business_avatars(auth_user.business_id).await {
        Ok(entries) => entries,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list avatars",
            )
        }
    };
    let avatars = entries
        .into_iter()
        .map(|(user_id, avatar)| dto::BusinessUserAvatar {
            user_id,
            avatar: Some(Box::new(map_avatar(&avatar))),
        })
        .collect();
    json_response(
        StatusCode::OK,
        &dto::ListBusinessAvatarsResponse { avatars },
    )
}
