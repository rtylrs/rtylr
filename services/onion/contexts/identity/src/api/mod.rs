use std::sync::Arc;
use std::time::Duration;

use axum::middleware::from_fn_with_state;
use axum::routing::{get, post};
use axum::Router;
use onion_platform::rate_limit::{enforce, RouteLimit};

use crate::application::IdentityService;

pub mod auth;
pub mod connector;
#[cfg(test)]
mod connector_tests;
pub mod oauth;
mod validation;

const MINUTE: Duration = Duration::from_secs(60);

fn route_limit(limit: usize) -> RouteLimit {
    RouteLimit::new(limit, MINUTE)
}

pub fn router(service: Arc<IdentityService>) -> Router {
    let limit_five = Router::new()
        .route("/common/auth/v1/login", post(auth::login))
        .route(
            "/common/auth/v1/password-reset/request",
            post(auth::reset_password),
        )
        .route(
            "/common/auth/v1/password-reset/confirm",
            post(auth::reset_password_confirm),
        )
        .route("/common/auth/v1/invite/accept", post(auth::invite_accept))
        .route_layer(from_fn_with_state(Arc::new(route_limit(5)), enforce));

    let limit_three = Router::new()
        .route("/common/auth/v1/register", post(auth::register))
        .route("/common/auth/v1/register/google", post(auth::google_auth))
        .route("/common/auth/v1/verify-email", post(auth::verify_email))
        .route_layer(from_fn_with_state(Arc::new(route_limit(3)), enforce));

    let limit_twenty = Router::new()
        .route(
            "/common/auth/v1/email-exists",
            get(auth::check_email_exists),
        )
        .route_layer(from_fn_with_state(Arc::new(route_limit(20)), enforce));

    let limit_thirty = Router::new()
        .route("/common/auth/v1/refresh", post(auth::refresh))
        .route("/common/auth/v1/revoke", post(auth::revoke))
        .route("/common/oauth/v1/token", post(oauth::token))
        .route("/common/oauth/v1/revoke", post(oauth::revoke))
        .route(
            "/oauth/authorize",
            get(oauth::authorize).fallback(oauth::authorize),
        )
        .route("/oauth/register", post(connector::register))
        .route_layer(from_fn_with_state(Arc::new(route_limit(30)), enforce));

    let unlimited = Router::new()
        .route(
            "/common/auth/v1/google/authorize",
            get(auth::google_authorize),
        )
        .route(
            "/common/auth/v1/resend-verification",
            post(auth::resend_verification),
        )
        .route("/common/oauth/v1/issue", post(oauth::issue))
        .route("/common/oauth/v1/me", get(oauth::me))
        .route(
            "/.well-known/oauth-authorization-server",
            get(connector::metadata),
        );

    limit_five
        .merge(limit_three)
        .merge(limit_twenty)
        .merge(limit_thirty)
        .merge(unlimited)
        .with_state(service)
}
