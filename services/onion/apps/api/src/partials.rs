use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Router;
use onion_platform::auth::AuthUser;
use onion_platform::config;
use subtle::ConstantTimeEq;
use tower::ServiceExt;

/// The request header Partials sends to identify itself.
pub const PARTIALS_API_KEY_HEADER: &str = "x-api-key";

/// Holds the shared internal key (from Secrets Manager in production).
pub const PARTIALS_API_KEY_ENV: &str = "PARTIALS_API_KEY";

/// The user id the bypass acts as; audit and license writes record it.
pub const PARTIALS_ACTOR_USER_ID_ENV: &str = "PARTIALS_ACTOR_USER_ID";

const PARTIALS_ACTOR_TOKEN: &str = "partials-api-key";

/// Sends requests that present the Partials key straight to the bare router
/// with a console admin identity attached, so console endpoints can authorize.
/// It sits just outside auth: a key request skips auth and the layers inside
/// it (device, subscription, idempotency, POS operator), which all assume a
/// signed-in user, and keeps the layers outside it (rate limits, timeout, body
/// limit, metrics). Any other request goes through the normal chain.
pub struct PartialsBypass {
    key: String,
    actor_user_id: i64,
    bare: Router,
}

impl PartialsBypass {
    /// Returns `None` for an empty key, so the bypass cannot be triggered by
    /// accident when no key is configured.
    pub fn new(key: &str, actor_user_id: i64, bare: Router) -> Option<Self> {
        let key = key.trim();
        if key.is_empty() {
            return None;
        }
        Some(Self {
            key: key.to_string(),
            actor_user_id,
            bare,
        })
    }

    pub fn from_env(bare: Router) -> Option<Self> {
        let actor_user_id = config::env_trimmed(PARTIALS_ACTOR_USER_ID_ENV)
            .parse::<i64>()
            .unwrap_or(0);
        Self::new(
            &config::env_trimmed(PARTIALS_API_KEY_ENV),
            actor_user_id,
            bare,
        )
    }

    fn accepts(&self, headers: &HeaderMap) -> bool {
        let Some(presented) = headers.get(PARTIALS_API_KEY_HEADER) else {
            return false;
        };
        bool::from(presented.as_bytes().ct_eq(self.key.as_bytes()))
    }

    fn actor(&self) -> AuthUser {
        AuthUser {
            user_id: self.actor_user_id,
            is_console_admin: true,
            token: PARTIALS_ACTOR_TOKEN.to_string(),
            ..Default::default()
        }
    }
}

pub async fn bypass_middleware(
    State(bypass): State<Arc<PartialsBypass>>,
    mut request: Request,
    next: Next,
) -> Response {
    if !bypass.accepts(request.headers()) {
        return next.run(request).await;
    }
    request.extensions_mut().insert(bypass.actor());
    match bypass.bare.clone().oneshot(request).await {
        Ok(response) => response,
        Err(never) => never.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::{to_bytes, Body};
    use axum::http::StatusCode;
    use axum::middleware::{from_fn, from_fn_with_state};
    use axum::routing::get;
    use axum::Extension;

    use super::*;

    const KEY: &str = "pka_test_key";
    const PATH: &str = "/console/admin/v1/console/plans";

    async fn actor_handler(auth: Option<Extension<AuthUser>>) -> Response {
        match auth {
            Some(Extension(user)) => {
                format!("{}:{}", user.user_id, user.is_console_admin).into_response()
            }
            None => StatusCode::IM_A_TEAPOT.into_response(),
        }
    }

    async fn reject_everything(_request: Request, _next: Next) -> Response {
        StatusCode::UNAUTHORIZED.into_response()
    }

    fn bare() -> Router {
        Router::new().route(PATH, get(actor_handler))
    }

    fn app(key: &str, actor_user_id: i64) -> Router {
        let protected = bare().layer(from_fn(reject_everything));
        match PartialsBypass::new(key, actor_user_id, bare()) {
            Some(bypass) => {
                protected.layer(from_fn_with_state(Arc::new(bypass), bypass_middleware))
            }
            None => protected,
        }
    }

    async fn send(app: Router, presented: Option<&str>) -> (StatusCode, String) {
        let mut request = axum::http::Request::builder().uri(PATH);
        if let Some(value) = presented {
            request = request.header(PARTIALS_API_KEY_HEADER, value);
        }
        let response = app
            .oneshot(request.body(Body::empty()).expect("request"))
            .await
            .expect("response");
        let status = response.status();
        let body = to_bytes(response.into_body(), 1024).await.expect("body");
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn a_valid_key_skips_the_chain_and_acts_as_a_console_admin() {
        let (status, body) = send(app(KEY, 42), Some(KEY)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "42:true");
    }

    #[tokio::test]
    async fn a_missing_or_wrong_key_goes_through_the_protected_chain() {
        for presented in [
            None,
            Some("pka_not_the_key"),
            Some("pka_test_ke"),
            Some("pka_test_key_and_more"),
            Some(""),
        ] {
            let (status, _) = send(app(KEY, 42), presented).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "presented {presented:?}");
        }
    }

    #[tokio::test]
    async fn no_configured_key_disables_the_bypass() {
        for configured in ["", "   "] {
            assert!(PartialsBypass::new(configured, 0, bare()).is_none());
            let (status, _) = send(app(configured, 0), Some(configured)).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
        }
    }

    #[tokio::test]
    async fn the_configured_key_is_trimmed() {
        let (status, _) = send(app(" pka_test_key\n", 0), Some(KEY)).await;
        assert_eq!(status, StatusCode::OK);
    }
}
