//! What remote MCP clients such as Claude need in order to sign in by themselves:
//! server metadata (RFC 8414), registration (RFC 7591) and form-encoded token
//! requests with standard error codes (RFC 6749).

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use onion_platform::http::json_response;
use serde::Deserialize;
use serde_json::{json, Value};
use voxie_contracts::contracts::common::oauth::v1::types::TokenRequest;

use crate::api::validation::read_body;
use crate::application::{redirects_allowed, IdentityService, CONNECTOR_CLIENT_ID};
use crate::domain::{OAuthClient, OAuthError};

pub async fn metadata(State(service): State<Arc<IdentityService>>) -> Response {
    let issuer = service.issuer();
    json_response(
        StatusCode::OK,
        &json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/oauth/authorize"),
            "token_endpoint": format!("{issuer}/common/oauth/v1/token"),
            "registration_endpoint": format!("{issuer}/oauth/register"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none"],
            "authorization_response_iss_parameter_supported": true,
        }),
    )
}

#[derive(Default, Deserialize)]
struct RegisterRequest {
    #[serde(default)]
    redirect_uris: Vec<String>,
}

/// Registers nothing: every approved callback shares one seeded client, so an
/// anonymous caller can neither add rows nor introduce a callback of its own.
pub async fn register(
    State(service): State<Arc<IdentityService>>,
    request: Request,
) -> Result<Response, Response> {
    let request: RegisterRequest = read_body(request.into_body()).await?;
    let client = service
        .oauth_client(CONNECTOR_CLIENT_ID)
        .await
        .map_err(|error| {
            eprintln!("connector registration failed: {error}");
            oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error")
        })?;
    let value = registration(&client, &request.redirect_uris)
        .map_err(|_| oauth_error(StatusCode::BAD_REQUEST, "invalid_redirect_uri"))?;
    Ok(no_store(json_response(StatusCode::CREATED, &value)))
}

pub(super) fn registration(
    client: &OAuthClient,
    redirect_uris: &[String],
) -> Result<Value, OAuthError> {
    if !redirects_allowed(client, redirect_uris) {
        return Err(OAuthError::InvalidRedirectUri);
    }
    Ok(json!({
        "client_id": client.id,
        "client_name": client.name,
        "redirect_uris": redirect_uris,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
        "scope": client.scopes.join(" "),
    }))
}

pub(super) fn is_form(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| {
            value
                .trim()
                .eq_ignore_ascii_case("application/x-www-form-urlencoded")
        })
}

pub(super) fn token_request(form: &[u8]) -> TokenRequest {
    let mut request = TokenRequest::default();
    for (key, value) in url::form_urlencoded::parse(form) {
        let field = match key.as_ref() {
            "grant_type" => &mut request.grant_type,
            "client_id" => &mut request.client_id,
            "code" => &mut request.code,
            "code_verifier" => &mut request.code_verifier,
            "redirect_uri" => &mut request.redirect_uri,
            "refresh_token" => &mut request.refresh_token,
            _ => continue,
        };
        *field = value.into_owned();
    }
    request
}

pub(super) fn token_error(error: &OAuthError) -> Response {
    let code = match error {
        OAuthError::ClientNotFound | OAuthError::ClientAuthenticationRequired => "invalid_client",
        OAuthError::InvalidScope => "invalid_scope",
        OAuthError::Other(detail) => {
            eprintln!("oauth token request failed: {detail}");
            return oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error");
        }
        _ => "invalid_grant",
    };
    oauth_error(StatusCode::BAD_REQUEST, code)
}

pub(super) fn oauth_error(status: StatusCode, code: &str) -> Response {
    no_store(json_response(status, &json!({ "error": code })))
}

pub(super) fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}
