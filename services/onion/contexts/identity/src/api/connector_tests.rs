use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};

use super::connector;
use super::oauth;
use crate::application::IdentityService;
use crate::domain::{OAuthClient, OAuthError};
use crate::infrastructure::IdentityRepository;

/// The pool points nowhere: these paths must answer before touching the database.
fn service() -> Arc<IdentityService> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .connect_lazy("mysql://nobody@127.0.0.1:1/none")
        .unwrap();
    Arc::new(IdentityService::new(
        IdentityRepository::new(pool),
        "test-secret",
        Duration::from_secs(60),
    ))
}

async fn body(response: Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn connector_client() -> OAuthClient {
    OAuthClient {
        id: "rtylr-connector".into(),
        name: "rtylr connector".into(),
        redirect_uris: vec![
            "https://claude.ai/api/mcp/auth_callback".into(),
            "http://localhost/callback".into(),
        ],
        scopes: vec!["flow:read".into(), "crm:read".into()],
        is_public: true,
    }
}

fn form(content: &'static str) -> Request {
    Request::post("/common/oauth/v1/token")
        .header(
            header::CONTENT_TYPE,
            "application/x-www-form-urlencoded; charset=utf-8",
        )
        .body(Body::from(content))
        .unwrap()
}

#[tokio::test]
async fn metadata_points_every_endpoint_at_the_issuer() {
    let value = body(connector::metadata(State(service())).await).await;
    let issuer = value["issuer"].as_str().unwrap();
    assert!(issuer.starts_with("http") && !issuer.ends_with('/'));
    for (field, path) in [
        ("authorization_endpoint", "/oauth/authorize"),
        ("token_endpoint", "/common/oauth/v1/token"),
        ("registration_endpoint", "/oauth/register"),
    ] {
        assert_eq!(value[field], format!("{issuer}{path}"));
    }
    assert_eq!(value["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(
        value["token_endpoint_auth_methods_supported"],
        json!(["none"])
    );
}

#[test]
fn registration_hands_out_the_shared_client_for_known_callbacks() {
    let requested = vec![
        "https://claude.ai/api/mcp/auth_callback".to_string(),
        "http://localhost:53112/callback".to_string(),
    ];
    let value = connector::registration(&connector_client(), &requested).unwrap();
    assert_eq!(value["client_id"], "rtylr-connector");
    assert_eq!(value["redirect_uris"], json!(requested));
    assert_eq!(value["token_endpoint_auth_method"], "none");
    assert_eq!(value["scope"], "flow:read crm:read");
    assert!(value.get("client_secret").is_none());
}

#[test]
fn registration_refuses_callbacks_nobody_approved() {
    for bad in [
        vec![],
        vec!["https://evil.test/callback".to_string()],
        vec!["https://claude.ai.evil.test/api/mcp/auth_callback".to_string()],
        vec![
            "https://claude.ai/api/mcp/auth_callback".to_string(),
            "https://evil.test/callback".to_string(),
        ],
    ] {
        assert!(matches!(
            connector::registration(&connector_client(), &bad),
            Err(OAuthError::InvalidRedirectUri)
        ));
    }
}

#[tokio::test]
async fn form_token_requests_get_standard_oauth_errors() {
    for (content, expected) in [
        ("grant_type=password&client_id=x", "unsupported_grant_type"),
        ("grant_type=refresh_token", "invalid_request"),
        ("client_id=x", "invalid_request"),
    ] {
        let response = oauth::token(State(service()), form(content))
            .await
            .unwrap_or_else(|response| response);
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(body(response).await["error"], expected);
    }
}

#[tokio::test]
async fn a_dead_grant_tells_the_client_to_sign_in_again() {
    for error in [
        OAuthError::TokenRevoked,
        OAuthError::TokenExpired,
        OAuthError::TokenNotFound,
        OAuthError::CodeUsed,
        OAuthError::CodeVerifierFailed,
    ] {
        let response = connector::token_error(&error);
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body(response).await["error"], "invalid_grant");
    }
    let outage = connector::token_error(&OAuthError::other("connection refused"));
    assert_eq!(outage.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let value = body(outage).await;
    assert_eq!(value["error"], "server_error");
    assert!(!value.to_string().contains("connection refused"));
}
