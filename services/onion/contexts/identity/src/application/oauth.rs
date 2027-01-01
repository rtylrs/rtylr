use std::time::Duration;

use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::application::IdentityService;
use crate::domain::{OAuthClient, OAuthError, TokenGrant};
use crate::security::{base64_url_no_pad, constant_time_eq, issued_token_epoch, random_hex};

const AUTH_CODE_TTL_SECONDS: i64 = 10 * 60;
const ACCESS_TOKEN_TTL_SECONDS: i64 = 24 * 60 * 60;
const CONNECTOR_REFRESH_TTL_SECONDS: i64 = 30 * 24 * 60 * 60;
const OAUTH_ACCESS_TOKEN_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// The seeded, read-only client every hosted MCP connection signs in through.
pub const CONNECTOR_CLIENT_ID: &str = "rtylr-connector";

impl IdentityService {
    pub async fn oauth_client(&self, client_id: &str) -> Result<OAuthClient, OAuthError> {
        self.repository.get_oauth_client(client_id).await
    }

    pub async fn validate_auth_request(
        &self,
        client_id: &str,
        redirect_uri: &str,
        scope: &str,
    ) -> Result<OAuthClient, OAuthError> {
        let client = self.repository.get_oauth_client(client_id).await?;
        if !is_allowed_redirect_uri(&client.redirect_uris, redirect_uri) {
            return Err(OAuthError::InvalidRedirectUri);
        }
        let fields: Vec<&str> = scope.split_whitespace().collect();
        if fields.is_empty() || !is_scope_allowed(&client.scopes, &fields) {
            return Err(OAuthError::InvalidScope);
        }
        Ok(client)
    }

    pub async fn issue_auth_code(
        &self,
        client_id: &str,
        user_id: i64,
        redirect_uri: &str,
        scope: &str,
        code_challenge: &str,
        code_challenge_method: &str,
    ) -> Result<String, OAuthError> {
        if code_challenge.is_empty() || code_challenge_method != "S256" {
            return Err(OAuthError::PkceRequired);
        }
        let code = random_hex(32).map_err(|error| OAuthError::other(error.message()))?;
        let expires_at =
            (Utc::now() + chrono::Duration::seconds(AUTH_CODE_TTL_SECONDS)).naive_utc();
        self.repository
            .save_oauth_auth_code(
                &code,
                client_id,
                user_id,
                redirect_uri,
                scope,
                code_challenge,
                code_challenge_method,
                expires_at,
            )
            .await?;
        Ok(code)
    }

    pub async fn exchange_code(
        &self,
        client_id: &str,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
    ) -> Result<TokenGrant, OAuthError> {
        self.validate_token_client(client_id).await?;
        let auth_code = match self.repository.get_oauth_auth_code(code).await {
            Ok(Some(auth_code)) => auth_code,
            Ok(None) | Err(_) => return Err(OAuthError::CodeNotFound),
        };
        if auth_code.client_id != client_id {
            return Err(OAuthError::CodeNotFound);
        }
        if auth_code.used {
            return Err(OAuthError::CodeUsed);
        }
        if Utc::now().naive_utc() > auth_code.expires_at {
            return Err(OAuthError::CodeExpired);
        }
        if auth_code.redirect_uri != redirect_uri {
            return Err(OAuthError::InvalidRedirectUri);
        }
        if !verify_pkce(
            code_verifier,
            &auth_code.code_challenge,
            &auth_code.code_challenge_method,
        ) {
            return Err(OAuthError::CodeVerifierFailed);
        }
        if !self.repository.consume_oauth_auth_code(code).await? {
            return Err(OAuthError::CodeUsed);
        }
        let token_epoch = self
            .repository
            .get_oauth_user_token_epoch(auth_code.user_id)
            .await?;
        self.mint_tokens(client_id, auth_code.user_id, &auth_code.scope, token_epoch)
            .await
    }

    pub async fn refresh_tokens(
        &self,
        client_id: &str,
        refresh_token: &str,
    ) -> Result<TokenGrant, OAuthError> {
        let client = self.validate_token_client(client_id).await?;
        let token = match self
            .repository
            .get_oauth_token_by_refresh(refresh_token)
            .await
        {
            Ok(Some(token)) => token,
            Ok(None) | Err(_) => return Err(OAuthError::TokenNotFound),
        };
        if token.revoked {
            return Err(OAuthError::TokenRevoked);
        }
        if Utc::now().naive_utc() > token.expires_at {
            return Err(OAuthError::TokenExpired);
        }
        if token.client_id != client_id {
            return Err(OAuthError::TokenNotFound);
        }
        let current_epoch = self
            .repository
            .get_oauth_user_token_epoch(token.user_id)
            .await?;
        if issued_token_epoch(&token.access_token) != current_epoch {
            let _ = self.repository.revoke_oauth_token(refresh_token).await;
            return Err(OAuthError::TokenRevoked);
        }
        let scope = narrow_scope(&token.scope, &client.scopes);
        if scope.is_empty() {
            return Err(OAuthError::InvalidScope);
        }
        if !self
            .repository
            .consume_oauth_refresh_token(refresh_token)
            .await?
        {
            return Err(OAuthError::TokenRevoked);
        }
        self.mint_tokens(client_id, token.user_id, &scope, current_epoch)
            .await
    }

    pub async fn revoke_oauth_token(&self, refresh_token: &str) -> Result<(), OAuthError> {
        self.repository.revoke_oauth_token(refresh_token).await
    }

    async fn validate_token_client(&self, client_id: &str) -> Result<OAuthClient, OAuthError> {
        let client = self.repository.get_oauth_client(client_id).await?;
        if !client.is_public {
            return Err(OAuthError::ClientAuthenticationRequired);
        }
        Ok(client)
    }

    async fn mint_tokens(
        &self,
        client_id: &str,
        user_id: i64,
        scope: &str,
        token_epoch: i64,
    ) -> Result<TokenGrant, OAuthError> {
        let business_id = self.repository.get_oauth_user_business_id(user_id).await?;
        let mut claims = serde_json::Map::new();
        claims.insert("user_id".to_string(), serde_json::Value::from(user_id));
        if business_id > 0 {
            claims.insert(
                "business_id".to_string(),
                serde_json::Value::from(business_id),
            );
        }
        if !scope.is_empty() {
            claims.insert(
                "scope".to_string(),
                serde_json::Value::String(scope.to_string()),
            );
        }
        if !client_id.is_empty() {
            claims.insert(
                "cid".to_string(),
                serde_json::Value::String(client_id.to_string()),
            );
        }
        if token_epoch != 0 {
            claims.insert(
                "token_epoch".to_string(),
                serde_json::Value::from(token_epoch),
            );
        }
        let access_token = crate::security::sign_jwt_with(
            self.session_jwt.secret(),
            "rtylr",
            OAUTH_ACCESS_TOKEN_TTL,
            claims,
        )
        .map_err(|error| OAuthError::other(error.message()))?;
        let refresh_token = random_hex(32).map_err(|error| OAuthError::other(error.message()))?;
        let expires_at =
            (Utc::now() + chrono::Duration::seconds(refresh_ttl_seconds(client_id))).naive_utc();
        self.repository
            .save_oauth_token(
                &access_token,
                &refresh_token,
                client_id,
                user_id,
                scope,
                expires_at,
            )
            .await?;
        Ok(TokenGrant {
            access_token,
            refresh_token,
            expires_in: ACCESS_TOKEN_TTL_SECONDS,
            scope: scope.to_string(),
        })
    }
}

/// A refresh token that dies with its access token would make people reconnect
/// Claude every day.
fn refresh_ttl_seconds(client_id: &str) -> i64 {
    if client_id == CONNECTOR_CLIENT_ID {
        CONNECTOR_REFRESH_TTL_SECONDS
    } else {
        ACCESS_TOKEN_TTL_SECONDS
    }
}

pub fn redirects_allowed(client: &OAuthClient, requested: &[String]) -> bool {
    !requested.is_empty()
        && requested
            .iter()
            .all(|uri| is_allowed_redirect_uri(&client.redirect_uris, uri))
}

fn verify_pkce(verifier: &str, challenge: &str, method: &str) -> bool {
    if verifier.is_empty() || challenge.is_empty() || method != "S256" {
        return false;
    }
    let digest = Sha256::digest(verifier.as_bytes());
    let computed = base64_url_no_pad(digest.as_slice());
    constant_time_eq(computed.as_bytes(), challenge.as_bytes())
}

fn is_allowed_redirect_uri(allowed: &[String], requested: &str) -> bool {
    for uri in allowed {
        if uri == requested || redirect_uris_equal(uri, requested) {
            return true;
        }
    }
    false
}

fn is_loopback_host(host: &str) -> bool {
    matches!(
        host.to_lowercase().as_str(),
        "127.0.0.1" | "::1" | "localhost"
    )
}

fn normalized_host(parsed: &url::Url) -> String {
    parsed
        .host_str()
        .unwrap_or("")
        .trim_matches(|character| character == '[' || character == ']')
        .to_string()
}

fn authority_of(raw: &str) -> Option<&str> {
    let (_, rest) = raw.split_once("://")?;
    Some(rest.split(['/', '?', '#']).next().unwrap_or(rest))
}

fn authority_has_userinfo(raw: &str) -> bool {
    authority_of(raw).is_some_and(|authority| authority.contains('@'))
}

fn explicit_port(raw: &str) -> Option<u16> {
    let authority = authority_of(raw)?;
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    if let Some(rest) = host_port.strip_prefix('[') {
        let end = rest.find(']')?;
        return rest[end + 1..].strip_prefix(':')?.parse().ok();
    }
    host_port.rsplit_once(':')?.1.parse().ok()
}

fn redirect_uris_equal(a: &str, b: &str) -> bool {
    let (Ok(pa), Ok(pb)) = (url::Url::parse(a), url::Url::parse(b)) else {
        return false;
    };
    if pa.scheme() != pb.scheme()
        || pa.path() != pb.path()
        || pa.query().unwrap_or("") != pb.query().unwrap_or("")
    {
        return false;
    }
    let host_a = normalized_host(&pa);
    let host_b = normalized_host(&pb);
    if pa.scheme() == "http" && is_loopback_host(&host_a) && explicit_port(a).is_none() {
        return host_a.eq_ignore_ascii_case(&host_b) && !authority_has_userinfo(b);
    }
    host_a.eq_ignore_ascii_case(&host_b) && explicit_port(a) == explicit_port(b)
}

fn is_scope_allowed(client_scopes: &[String], requested: &[&str]) -> bool {
    requested
        .iter()
        .all(|scope| client_scopes.iter().any(|allowed| allowed == scope))
}

fn narrow_scope(granted: &str, client_scopes: &[String]) -> String {
    granted
        .split_whitespace()
        .filter(|scope| client_scopes.iter().any(|allowed| allowed == scope))
        .collect::<Vec<_>>()
        .join(" ")
}
