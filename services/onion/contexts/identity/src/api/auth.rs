use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use onion_platform::http::first_query_value;
use voxie_contracts::contracts::common::auth::v1::types::{
    CheckEmailExistsResponse, GoogleAuthRequest, GoogleAuthResponse, GoogleAuthorizeResponse,
    InviteAcceptRequest, InviteAcceptResponse, LoginRequest, LoginResponse, RefreshRequest,
    RefreshResponse, RegisterRequest, RegisterResponse, ResendVerificationRequest,
    ResendVerificationResponse, ResetPasswordConfirmRequest, ResetPasswordConfirmResponse,
    ResetPasswordRequest, ResetPasswordResponse, RevokeSessionRequest, RevokeSessionResponse,
    VerifyEmailRequest, VerifyEmailResponse,
};

use crate::api::validation::{
    auth_error_response, bad, device_context, error, internal, json_ok, read_body,
    validate_email_field, validation_error,
};
use crate::application::IdentityService;
use crate::domain::UserError;

fn spawn_personal_workspace(service: Arc<IdentityService>, user_id: i64) {
    tokio::spawn(async move {
        let _ = tokio::time::timeout(
            Duration::from_secs(10),
            service.personal_workspace_for_user(user_id),
        )
        .await;
    });
}

fn spawn_login_tasks(
    service: Arc<IdentityService>,
    user_id: i64,
    email: String,
    ip: String,
    user_agent: String,
) {
    tokio::spawn(async move {
        let _ = tokio::time::timeout(Duration::from_secs(10), async {
            if let Err(error) = service
                .record_login(user_id, &email, "email", &ip, &user_agent)
                .await
            {
                eprintln!("failed to record login user_id={user_id}: {error}");
            }
            service.personal_workspace_for_user(user_id).await;
        })
        .await;
    });
}

pub async fn register(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (parts, body) = request.into_parts();
    let req: RegisterRequest = read_body(body).await?;
    let mut violations = Vec::new();
    validate_email_field(&req.email, &mut violations);
    if req.password.is_empty() {
        violations.push("password is required".to_string());
    }
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }

    let device = device_context(&parts);
    let register_email = req.email.trim().to_string();
    let register_password = req.password.clone();
    let register_name = req.name.trim().to_string();
    let business_name = req
        .business_name
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();

    let user_id = service
        .register(
            &register_email,
            &register_password,
            &register_name,
            &business_name,
        )
        .await
        .map_err(|error| auth_error_response(error, "Registration failed"))?;

    let plan_slug = req
        .plan_slug
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("free")
        .to_string();
    if let Err(error) = service.assign_subscription(user_id, &plan_slug).await {
        eprintln!("failed to assign subscription on registration plan_slug={plan_slug}: {error}");
    }

    spawn_personal_workspace(service.clone(), user_id);

    let (session_id, refresh_token) = service
        .create_session(user_id, "email", &device.ip, &device.user_agent)
        .await
        .map_err(|_| internal("Failed to create authentication session"))?;
    let token = service
        .generate_token_with_session_and_platform(user_id, session_id, 0)
        .await
        .map_err(|_| internal("Failed to generate authentication token"))?;

    Ok(json_ok(&RegisterResponse {
        token,
        message: "Registration successful".to_string(),
        user_id,
        email: register_email,
        name: register_name,
        refresh_token,
    }))
}

pub async fn login(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (parts, body) = request.into_parts();
    let req: LoginRequest = read_body(body).await?;
    let mut violations = Vec::new();
    validate_email_field(&req.email, &mut violations);
    if req.password.is_empty() {
        violations.push("password is required".to_string());
    }
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    if req.email.trim().is_empty() || req.password.is_empty() {
        return Err(bad("Email and password are required"));
    }

    let device = device_context(&parts);
    let user_id = match service.authenticate(&req.email, &req.password).await {
        Ok(user_id) => user_id,
        Err(UserError::InvalidCredentials) => {
            return Err(error(StatusCode::UNAUTHORIZED, "Invalid email or password"))
        }
        Err(error) => {
            eprintln!("login: Authenticate failed: {error}");
            return Err(internal("Authentication failed"));
        }
    };
    let (session_id, refresh_token) = service
        .create_session(user_id, "email", &device.ip, &device.user_agent)
        .await
        .map_err(|_| internal("Failed to create authentication session"))?;
    let token = service
        .generate_token_with_session_and_platform(user_id, session_id, 0)
        .await
        .map_err(|error| {
            eprintln!("login: GenerateTokenWithPlatform failed: {error}");
            internal("Failed to generate authentication token")
        })?;
    let user = service
        .get_user_record(user_id)
        .await
        .map_err(|_| internal("Failed to retrieve user information"))?
        .ok_or_else(|| internal("Failed to retrieve user information"))?;

    spawn_login_tasks(
        service.clone(),
        user_id,
        req.email.clone(),
        device.ip.clone(),
        device.user_agent.clone(),
    );

    Ok(json_ok(&LoginResponse {
        token,
        message: "Login successful".to_string(),
        user_id,
        email: user.email,
        name: user.full_name,
        is_console_admin: user.is_console_admin,
        refresh_token,
    }))
}

pub async fn google_auth(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (parts, body) = request.into_parts();
    let req: GoogleAuthRequest = read_body(body).await?;
    let mut violations = Vec::new();
    if req.code.is_empty() {
        violations.push("code is required".to_string());
    }
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    if req.code.trim().is_empty() {
        return Err(bad("code is required"));
    }
    let device = device_context(&parts);
    let signup_ip = device.ip.parse().ok();
    let business_name = req
        .business_name
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();

    let result = match service
        .google_auth(&req.code, &business_name, signup_ip, &device.device_info)
        .await
    {
        Ok(result) => result,
        Err(UserError::GoogleOAuthNotConfigured) => {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Google login is not configured on this server",
            ))
        }
        Err(UserError::GoogleOAuthUnavailable) => {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Google login is temporarily unavailable",
            ))
        }
        Err(UserError::UserAlreadyExists) => {
            return Err(error(
                StatusCode::CONFLICT,
                "This Google account cannot be used to sign in",
            ))
        }
        Err(UserError::GoogleEmailUnverified) => {
            return Err(error(
                StatusCode::FORBIDDEN,
                "Your Google email is not verified",
            ))
        }
        Err(UserError::GoogleTokenInvalid) => {
            return Err(error(
                StatusCode::UNAUTHORIZED,
                "Google code is invalid or expired",
            ))
        }
        Err(error) => {
            eprintln!("google authentication failed: {error}");
            return Err(internal("Google authentication failed"));
        }
    };

    spawn_personal_workspace(service.clone(), result.user_id);

    let (session_id, refresh_token) = service
        .create_session(result.user_id, "google", &device.ip, &device.user_agent)
        .await
        .map_err(|_| internal("Failed to create authentication session"))?;
    let token = service
        .generate_token_with_session_and_platform(result.user_id, session_id, 0)
        .await
        .map_err(|_| internal("Failed to generate authentication token"))?;

    Ok(json_ok(&GoogleAuthResponse {
        token,
        is_new: result.is_new,
        refresh_token,
    }))
}

pub async fn refresh(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (_parts, body) = request.into_parts();
    let req: RefreshRequest = read_body(body).await?;
    if req.refresh_token.is_empty() {
        return Err(validation_error(vec![
            "refresh_token is required".to_string()
        ]));
    }
    let token = match service.refresh_session(&req.refresh_token).await {
        Ok(token) => token,
        Err(UserError::InvalidCredentials) => {
            return Err(error(StatusCode::UNAUTHORIZED, "Unauthorized"))
        }
        Err(error) => {
            eprintln!("session refresh failed: {error}");
            return Err(internal("Failed to refresh session"));
        }
    };
    Ok(json_ok(&RefreshResponse { token }))
}

pub async fn revoke(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (_parts, body) = request.into_parts();
    let req: RevokeSessionRequest = read_body(body).await?;
    if req.refresh_token.is_empty() {
        return Err(validation_error(vec![
            "refresh_token is required".to_string()
        ]));
    }
    service
        .revoke_session(&req.refresh_token)
        .await
        .map_err(|_| internal("Failed to revoke session"))?;
    Ok(json_ok(&RevokeSessionResponse { revoked: true }))
}

pub async fn reset_password(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (_parts, body) = request.into_parts();
    let req: ResetPasswordRequest = read_body(body).await?;
    let mut violations = Vec::new();
    validate_email_field(&req.email, &mut violations);
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    if let Err(error) = service.request_password_reset(&req.email).await {
        eprintln!("password reset request failed: {error}");
    }
    Ok(json_ok(&ResetPasswordResponse {
        message: "If that email is registered, a reset link has been sent.".to_string(),
    }))
}

pub async fn reset_password_confirm(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (_parts, body) = request.into_parts();
    let req: ResetPasswordConfirmRequest = read_body(body).await?;
    let mut violations = Vec::new();
    if req.token.is_empty() {
        violations.push("token is required".to_string());
    }
    if req.password.is_empty() {
        violations.push("password is required".to_string());
    }
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    match service.reset_password(&req.token, &req.password).await {
        Ok(()) => Ok(json_ok(&ResetPasswordConfirmResponse {
            message: "Password reset successfully.".to_string(),
        })),
        Err(UserError::ResetTokenNotFound) => Err(bad(
            "Reset link is invalid or has expired. Please request a new one.",
        )),
        Err(UserError::WeakPassword) => {
            Err(bad("Password is too weak. Use at least 8 characters."))
        }
        Err(error) => {
            eprintln!("password reset failed: {error}");
            Err(internal("Failed to reset password."))
        }
    }
}

pub async fn verify_email(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (_parts, body) = request.into_parts();
    let req: VerifyEmailRequest = read_body(body).await?;
    if req.token.is_empty() {
        return Err(validation_error(vec!["token is required".to_string()]));
    }
    if req.token.trim().is_empty() {
        return Err(bad("token is required"));
    }
    match service.verify_email_code(&req.token).await {
        Ok(()) => Ok(json_ok(&VerifyEmailResponse {
            verified: true,
            message: "Email verified".to_string(),
        })),
        Err(UserError::SupersededEmailVerificationCode) => Err(bad(
            "This verification code is too old. Please request a new one.",
        )),
        Err(UserError::TooManyEmailVerificationAttempts) => Err(error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many attempts. Please request a new verification code.",
        )),
        Err(_) => Err(bad("Invalid or expired email verification code")),
    }
}

pub async fn resend_verification(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (_parts, body) = request.into_parts();
    let req: ResendVerificationRequest = read_body(body).await?;
    let mut violations = Vec::new();
    validate_email_field(&req.email, &mut violations);
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    if req.email.trim().is_empty() {
        return Err(bad("email is required"));
    }
    if let Err(error) = service.issue_email_verification_code(&req.email).await {
        eprintln!("email verification code could not be issued: {error}");
    }
    Ok(json_ok(&ResendVerificationResponse {
        ok: true,
        message: "If that email is registered, a verification email has been sent.".to_string(),
    }))
}

pub async fn invite_accept(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (_parts, body) = request.into_parts();
    let req: InviteAcceptRequest = read_body(body).await?;
    let mut violations = Vec::new();
    if req.token.is_empty() {
        violations.push("token is required".to_string());
    }
    if req.password.is_empty() {
        violations.push("password is required".to_string());
    }
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    if req.token.trim().is_empty() {
        return Err(bad("Token is required"));
    }
    if req.password.len() < 6 {
        return Err(bad("Password must be at least 6 characters"));
    }
    if service
        .accept_invite(&req.token, &req.password)
        .await
        .is_err()
    {
        return Err(bad("Invalid or expired invitation"));
    }
    Ok(json_ok(&InviteAcceptResponse {
        message: "Password set successfully. You can now sign in.".to_string(),
    }))
}

pub async fn check_email_exists(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let raw_query = request.uri().query().map(str::to_string);
    let email = first_query_value(raw_query.as_deref(), "email").unwrap_or_default();
    let mut violations = Vec::new();
    validate_email_field(&email, &mut violations);
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    let exists = service.email_exists(&email).await.map_err(|error| {
        eprintln!("email exists check failed: {error}");
        internal("Failed to check email")
    })?;
    Ok(json_ok(&CheckEmailExistsResponse { exists }))
}

pub async fn google_authorize(
    State(service): State<Arc<IdentityService>>,
    _request: Request,
) -> Result<Response, Response> {
    let url = match service.google_authorization_url().await {
        Ok(url) => url,
        Err(UserError::GoogleOAuthNotConfigured) => {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Google login is not configured on this server",
            ))
        }
        Err(error) => {
            eprintln!("failed to create Google authorization URL: {error}");
            return Err(internal("Failed to start Google sign-in"));
        }
    };
    Ok(json_ok(&GoogleAuthorizeResponse { url }))
}
