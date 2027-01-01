use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::response::Response;
use onion_platform::authorization::{AssignmentSource, EffectiveAccess};
use onion_platform::http::first_query_value;
use voxie_contracts::contracts::common::oauth::v1::types::{
    IssueRequest, IssueResponse, MeResponse, RevokeRequest, RevokeResponse, TokenRequest,
    TokenResponse,
};
use voxie_contracts::contracts::hub::user::v1::types::{
    EffectiveAccess as ProtoEffectiveAccess, EffectiveAppAccess, LicenseAssignment,
    PermissionScope, PermissionScopeGrant,
};

use crate::api::connector;
use crate::api::validation::{
    auth_user_from, bad, error, internal, json_ok, permission_denied, plain_error, read_body,
    validate_uri_field, validation_error,
};
use crate::application::IdentityService;
use crate::domain::{OAuthError, TokenGrant};
use crate::security::{
    encode_query, parse_query, raw_url_query, raw_url_with_query, set_query_value,
};

const MAX_TOKEN_FORM_BYTES: usize = 64 << 10;

pub async fn issue(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (parts, body) = request.into_parts();
    let req: IssueRequest = read_body(body).await?;
    let mut violations = Vec::new();
    if req.client_id.is_empty() {
        violations.push("client_id is required".to_string());
    }
    validate_uri_field("redirect_uri", &req.redirect_uri, &mut violations);
    if req.scope.is_empty() {
        violations.push("scope is required".to_string());
    }
    if req.state.is_empty() {
        violations.push("state is required".to_string());
    }
    if req.code_challenge.is_empty() {
        violations.push("code_challenge is required".to_string());
    }
    if req.code_challenge_method.is_empty() {
        violations.push("code_challenge_method is required".to_string());
    }
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    let Some(auth_user) = auth_user_from(&parts) else {
        return Err(permission_denied());
    };
    if let Err(error) = service
        .validate_auth_request(&req.client_id, &req.redirect_uri, &req.scope)
        .await
    {
        return Err(bad(format!("invalid request: {error}")));
    }
    let method = if req.code_challenge_method.is_empty() {
        "S256".to_string()
    } else {
        req.code_challenge_method.clone()
    };
    let code = match service
        .issue_auth_code(
            &req.client_id,
            auth_user.user_id,
            &req.redirect_uri,
            &req.scope,
            &req.code_challenge,
            &method,
        )
        .await
    {
        Ok(code) => code,
        Err(OAuthError::PkceRequired) => return Err(bad(OAuthError::PkceRequired.to_string())),
        Err(error) => {
            eprintln!("failed to issue auth code: {error}");
            return Err(internal("failed to issue authorization code"));
        }
    };
    if url::Url::parse(&req.redirect_uri).is_err() {
        return Err(bad("invalid redirect_uri"));
    }
    let mut pairs = parse_query(raw_url_query(&req.redirect_uri));
    set_query_value(&mut pairs, "code", &code);
    if !req.state.is_empty() {
        set_query_value(&mut pairs, "state", &req.state);
    }
    set_query_value(&mut pairs, "iss", service.issuer());
    Ok(json_ok(&IssueResponse {
        redirect_url: raw_url_with_query(&req.redirect_uri, &pairs),
    }))
}

pub async fn token(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (parts, body) = request.into_parts();
    if connector::is_form(&parts.headers) {
        return form_token(&service, body).await;
    }
    let req: TokenRequest = read_body(body).await?;
    let mut violations = Vec::new();
    if req.grant_type.is_empty() {
        violations.push("grant_type is required".to_string());
    }
    if req.client_id.is_empty() {
        violations.push("client_id is required".to_string());
    }
    if !violations.is_empty() {
        return Err(validation_error(violations));
    }
    if req.grant_type != "authorization_code" && req.grant_type != "refresh_token" {
        return Err(bad("unsupported grant_type"));
    }
    if req.client_id.is_empty() {
        return Err(bad("client_id is required"));
    }
    let grant = match req.grant_type.as_str() {
        "authorization_code" => service
            .exchange_code(
                &req.client_id,
                &req.code,
                &req.code_verifier,
                &req.redirect_uri,
            )
            .await
            .map_err(oauth_token_error)?,
        "refresh_token" => service
            .refresh_tokens(&req.client_id, &req.refresh_token)
            .await
            .map_err(oauth_token_error)?,
        _ => return Err(bad("unsupported grant_type")),
    };
    Ok(json_ok(&token_response(&grant)))
}

async fn form_token(service: &IdentityService, body: Body) -> Result<Response, Response> {
    let bytes = axum::body::to_bytes(body, MAX_TOKEN_FORM_BYTES)
        .await
        .map_err(|_| connector::oauth_error(StatusCode::BAD_REQUEST, "invalid_request"))?;
    let req = connector::token_request(&bytes);
    let refused = |code| Err(connector::oauth_error(StatusCode::BAD_REQUEST, code));
    if req.grant_type.is_empty() || req.client_id.is_empty() {
        return refused("invalid_request");
    }
    let grant = match req.grant_type.as_str() {
        "authorization_code" => {
            service
                .exchange_code(
                    &req.client_id,
                    &req.code,
                    &req.code_verifier,
                    &req.redirect_uri,
                )
                .await
        }
        "refresh_token" => {
            service
                .refresh_tokens(&req.client_id, &req.refresh_token)
                .await
        }
        _ => return refused("unsupported_grant_type"),
    }
    .map_err(|error| connector::token_error(&error))?;
    Ok(connector::no_store(json_ok(&token_response(&grant))))
}

fn token_response(grant: &TokenGrant) -> TokenResponse {
    TokenResponse {
        access_token: grant.access_token.clone(),
        refresh_token: grant.refresh_token.clone(),
        token_type: "Bearer".to_string(),
        expires_in: grant.expires_in as i32,
        scope: grant.scope.clone(),
    }
}

fn oauth_token_error(error: OAuthError) -> Response {
    let status = match error {
        OAuthError::CodeNotFound
        | OAuthError::TokenNotFound
        | OAuthError::CodeVerifierFailed
        | OAuthError::ClientAuthenticationRequired
        | OAuthError::ClientNotFound
        | OAuthError::UserNotFound => StatusCode::UNAUTHORIZED,
        _ => StatusCode::BAD_REQUEST,
    };
    error_response(status, error.to_string())
}

fn error_response(status: StatusCode, message: String) -> Response {
    error(status, message)
}

pub async fn revoke(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (_parts, body) = request.into_parts();
    let req: RevokeRequest = read_body(body).await?;
    if req.token.is_empty() {
        return Err(validation_error(vec!["token is required".to_string()]));
    }
    if req.token.is_empty() {
        return Err(bad("token is required"));
    }
    if let Err(error) = service.revoke_oauth_token(&req.token).await {
        eprintln!("oauth token revocation failed: {error}");
        return Err(internal("failed to revoke token"));
    }
    Ok(json_ok(&RevokeResponse { ok: true }))
}

pub async fn me(
    State(_service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let (parts, _body) = request.into_parts();
    let Some(auth_user) = auth_user_from(&parts) else {
        return Err(permission_denied());
    };
    Ok(json_ok(&MeResponse {
        user_id: auth_user.user_id,
        business_id: auth_user.business_id,
        effective_access: auth_user
            .effective_access
            .as_ref()
            .map(|access| Box::new(effective_access_to_proto(access))),
    }))
}

fn effective_access_to_proto(access: &EffectiveAccess) -> ProtoEffectiveAccess {
    let mut result = ProtoEffectiveAccess {
        business_id: access.business_id.to_string(),
        dash_permissions: access.dash_permissions.clone(),
        subscribed_apps: access.subscribed_apps.clone(),
        licenses: access
            .licenses
            .iter()
            .map(|license| LicenseAssignment {
                app_id: license.app_id.clone(),
                status: if license.active {
                    "active".to_string()
                } else {
                    "revoked".to_string()
                },
                assignment_source: assignment_source(&license.source),
                group_id: license.group_id.map(|id| id.to_string()),
                granted_at: license.granted_at.clone(),
                revoked_at: license.revoked_at.clone(),
            })
            .collect(),
        apps: access
            .apps
            .iter()
            .map(|app| {
                let mut permission_keys: Vec<&String> = app.permission_scopes.keys().collect();
                permission_keys.sort();
                EffectiveAppAccess {
                    app_id: app.app_id.clone(),
                    licensed: app.licensed,
                    has_access: app.has_access,
                    permissions: app.permissions.clone(),
                    permission_scopes: permission_keys
                        .into_iter()
                        .map(|permission| PermissionScopeGrant {
                            permission_key: permission.clone(),
                            scopes: app
                                .permission_scopes
                                .get(permission)
                                .map(|scopes| {
                                    scopes
                                        .iter()
                                        .map(|scope| PermissionScope {
                                            scope_type: scope.scope_type.clone(),
                                            scope_id: scope.id.clone(),
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        })
                        .collect(),
                    sources: app.sources.iter().map(assignment_source).collect(),
                }
            })
            .collect(),
        is_owner: access.is_owner,
        is_admin: access.is_admin,
        authorization_version: access.authorization_version,
    };
    result.business_id = access.business_id.to_string();
    result
}

fn assignment_source(source: &AssignmentSource) -> String {
    match source {
        AssignmentSource::Explicit => "explicit".to_string(),
        AssignmentSource::Group => "group".to_string(),
        AssignmentSource::System => "system".to_string(),
        AssignmentSource::Other(value) => value.clone(),
    }
}

pub async fn authorize(State(service): State<Arc<IdentityService>>, request: Request) -> Response {
    if request.method() != Method::GET {
        return plain_error(StatusCode::METHOD_NOT_ALLOWED, "method not allowed");
    }
    let raw_query = request.uri().query().map(str::to_string);
    let client_id = first_query_value(raw_query.as_deref(), "client_id").unwrap_or_default();
    let redirect_uri = first_query_value(raw_query.as_deref(), "redirect_uri").unwrap_or_default();
    let scope = first_query_value(raw_query.as_deref(), "scope").unwrap_or_default();
    if let Err(error) = service
        .validate_auth_request(&client_id, &redirect_uri, &scope)
        .await
    {
        return plain_error(
            StatusCode::BAD_REQUEST,
            &format!("Invalid authorization request: {error}"),
        );
    }
    let auth_frontend = if service.auth_app_url().is_empty() {
        "https://sso.rtylr.com"
    } else {
        service.auth_app_url()
    };
    let mut target = match url::Url::parse(&format!("{auth_frontend}/oauth")) {
        Ok(target) => target,
        Err(url::ParseError::RelativeUrlWithoutBase) => {
            return plain_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid auth frontend configuration",
            )
        }
        Err(_) => return plain_error(StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
    };
    let scheme_ok = matches!(target.scheme(), "http" | "https");
    if !scheme_ok
        || target.host_str().is_none()
        || !target.username().is_empty()
        || target.password().is_some()
    {
        return plain_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid auth frontend configuration",
        );
    }
    let pairs: BTreeMap<String, Vec<String>> = parse_query(raw_query.as_deref());
    let encoded = encode_query(&pairs);
    if encoded.is_empty() {
        target.set_query(None);
    } else {
        target.set_query(Some(&encoded));
    }
    let location = target.to_string();
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::FOUND;
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}
