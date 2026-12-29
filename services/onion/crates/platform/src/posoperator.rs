use axum::extract::Request;
use axum::http::Extensions;
use axum::middleware::Next;
use axum::response::Response;

use crate::pos_history::Who;

/// Header carrying the PIN employee token on Register requests.
pub const HEADER: &str = "X-POS-Operator-Token";

/// Request extension carrying the trimmed, non-empty operator token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PosOperatorToken(pub String);

/// A PIN sign-in the server itself signed, read back from its token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignIn {
    pub location: i64,
    pub terminal: Option<i64>,
    pub user: i64,
    pub roster: i64,
    pub session_id: Option<u64>,
    pub issued_at: i64,
    pub expires_at: i64,
}

impl SignIn {
    pub fn history_key(&self, action: &str, device: i64) -> String {
        // Tokens issued before session IDs used only whole seconds.
        let mut key = format!(
            "{action}:{}:{}:{device}:{}",
            self.location, self.user, self.issued_at
        );
        if let Some(id) = self.session_id {
            key.push_str(&format!(":{id}"));
        }
        key
    }

    pub async fn signed_out(
        &self,
        pool: &sqlx::MySqlPool,
        business: i64,
        device: i64,
    ) -> sqlx::Result<bool> {
        sqlx::query_scalar::<_, i64>(
            "SELECT id FROM pos_audit_log WHERE business_id=? AND history_key=? LIMIT 1",
        )
        .bind(business)
        .bind(self.history_key("people.signed_out", device))
        .fetch_optional(pool)
        .await
        .map(|row| row.is_some())
    }
}

/// Names the person whose PIN sign-in a request carries. It grants nothing.
#[async_trait::async_trait]
pub trait SignIns: Send + Sync {
    /// The sign-in when it is still valid for this business and device account.
    async fn current(
        &self,
        token: &str,
        business: i64,
        device: i64,
    ) -> sqlx::Result<Option<SignIn>>;

    /// Who a request is by: the PIN employee when it carries their sign-in, else
    /// the signed-in account.
    async fn who(
        &self,
        token: &str,
        business: i64,
        device: i64,
    ) -> sqlx::Result<(Who, Option<SignIn>)> {
        let account = Who::account(device);
        let sign_in = if token.is_empty() {
            None
        } else {
            self.current(token, business, device).await?
        };
        let who = sign_in.map_or(account, |s| Who {
            employee: s.user,
            roster: Some(s.roster),
            ..account
        });
        Ok((who, sign_in))
    }
}

/// Copies the operator token header into a request extension. It authorizes
/// nothing by itself; consumers pass the token to the POS gate.
pub async fn header_middleware(mut request: Request, next: Next) -> Response {
    let token = request
        .headers()
        .get(HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string);
    if let Some(token) = token {
        request.extensions_mut().insert(PosOperatorToken(token));
    }
    next.run(request).await
}

/// Returns the operator token carried in request extensions, or "".
pub fn token_from(extensions: &Extensions) -> String {
    extensions
        .get::<PosOperatorToken>()
        .map(|token| token.0.clone())
        .unwrap_or_default()
}

/// Mirrors legacy posoperator.BodyOrHeader: a non-empty trimmed body token wins,
/// otherwise the header token from the request context is used.
pub fn body_or_header(token: Option<&PosOperatorToken>, body_token: &str) -> String {
    let body_token = body_token.trim();
    if !body_token.is_empty() {
        return body_token.to_string();
    }
    token.map(|token| token.0.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request as HttpRequest, StatusCode};
    use axum::routing::get;
    use axum::Router;
    use tower::ServiceExt;

    #[tokio::test]
    async fn middleware_trims_and_carries_the_token() {
        for (header, want) in [
            (Some("  abc.def.ghi "), "abc.def.ghi"),
            (Some("   "), ""),
            (None, ""),
        ] {
            let app = Router::new()
                .route(
                    "/x",
                    get(|request: Request| async move { token_from(request.extensions()) }),
                )
                .layer(axum::middleware::from_fn(header_middleware));
            let mut builder = HttpRequest::builder().uri("/x");
            if let Some(header) = header {
                builder = builder.header(HEADER, header);
            }
            let response = app
                .oneshot(builder.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            assert_eq!(String::from_utf8(body.to_vec()).unwrap(), want);
        }
    }

    #[test]
    fn body_or_header_prefers_body() {
        let header = PosOperatorToken("header-token".into());
        assert_eq!(body_or_header(Some(&header), "body-token"), "body-token");
        assert_eq!(body_or_header(Some(&header), ""), "header-token");
        assert_eq!(body_or_header(Some(&header), "   "), "header-token");
        assert_eq!(body_or_header(None, " body-token "), "body-token");
        assert_eq!(body_or_header(None, ""), "");
    }
}
