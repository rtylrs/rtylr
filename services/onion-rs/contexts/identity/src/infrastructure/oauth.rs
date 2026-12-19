use chrono::NaiveDateTime;
use sqlx::Row;

use crate::domain::{OAuthAuthCode, OAuthClient, OAuthError, OAuthTokenRow};
use crate::infrastructure::IdentityRepository;

impl IdentityRepository {
    pub async fn get_oauth_client(&self, client_id: &str) -> Result<OAuthClient, OAuthError> {
        let row = sqlx::query(
            "SELECT id, name, redirect_uris, scopes, CAST(is_public AS SIGNED) \
             FROM oauth_clients WHERE id = ? LIMIT 1",
        )
        .bind(client_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(OAuthError::other)?;
        let Some(row) = row else {
            return Err(OAuthError::ClientNotFound);
        };
        let redirect_json: String = row.try_get(2).map_err(OAuthError::other)?;
        let scopes_text: String = row.try_get(3).map_err(OAuthError::other)?;
        Ok(OAuthClient {
            id: row.try_get(0).map_err(OAuthError::other)?,
            name: row.try_get(1).map_err(OAuthError::other)?,
            redirect_uris: serde_json::from_str(&redirect_json).unwrap_or_default(),
            scopes: scopes_text.split_whitespace().map(str::to_string).collect(),
            is_public: row.try_get::<i64, _>(4).map_err(OAuthError::other)? != 0,
        })
    }

    pub async fn save_oauth_auth_code(
        &self,
        code: &str,
        client_id: &str,
        user_id: i64,
        redirect_uri: &str,
        scope: &str,
        code_challenge: &str,
        code_challenge_method: &str,
        expires_at: NaiveDateTime,
    ) -> Result<(), OAuthError> {
        sqlx::query(
            "INSERT INTO oauth_auth_codes \
                (code, client_id, user_id, redirect_uri, scope, code_challenge, \
                 code_challenge_method, expires_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(code)
        .bind(client_id)
        .bind(user_id)
        .bind(redirect_uri)
        .bind(scope)
        .bind(code_challenge)
        .bind(code_challenge_method)
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map_err(OAuthError::other)?;
        Ok(())
    }

    pub async fn get_oauth_auth_code(
        &self,
        code: &str,
    ) -> Result<Option<OAuthAuthCode>, OAuthError> {
        let row = sqlx::query(
            "SELECT code, client_id, user_id, redirect_uri, scope, code_challenge, \
                    code_challenge_method, CAST(expires_at AS DATETIME) AS expires_at, CAST(used AS SIGNED) \
             FROM oauth_auth_codes WHERE code = ? LIMIT 1",
        )
        .bind(code)
        .fetch_optional(&self.pool)
        .await
        .map_err(OAuthError::other)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(OAuthAuthCode {
            code: row.try_get(0).map_err(OAuthError::other)?,
            client_id: row.try_get(1).map_err(OAuthError::other)?,
            user_id: row.try_get(2).map_err(OAuthError::other)?,
            redirect_uri: row.try_get(3).map_err(OAuthError::other)?,
            scope: row.try_get(4).map_err(OAuthError::other)?,
            code_challenge: row.try_get(5).map_err(OAuthError::other)?,
            code_challenge_method: row.try_get(6).map_err(OAuthError::other)?,
            expires_at: row
                .try_get::<NaiveDateTime, _>(7)
                .map_err(OAuthError::other)?,
            used: row.try_get::<i64, _>(8).map_err(OAuthError::other)? != 0,
        }))
    }

    pub async fn consume_oauth_auth_code(&self, code: &str) -> Result<bool, OAuthError> {
        let result =
            sqlx::query("UPDATE oauth_auth_codes SET used = 1 WHERE code = ? AND used = 0")
                .bind(code)
                .execute(&self.pool)
                .await
                .map_err(OAuthError::other)?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn save_oauth_token(
        &self,
        access_token: &str,
        refresh_token: &str,
        client_id: &str,
        user_id: i64,
        scope: &str,
        expires_at: NaiveDateTime,
    ) -> Result<(), OAuthError> {
        sqlx::query(
            "INSERT INTO oauth_tokens \
                (access_token, refresh_token, client_id, user_id, scope, expires_at) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(access_token)
        .bind(refresh_token)
        .bind(client_id)
        .bind(user_id)
        .bind(scope)
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map_err(OAuthError::other)?;
        Ok(())
    }

    pub async fn get_oauth_token_by_refresh(
        &self,
        refresh_token: &str,
    ) -> Result<Option<OAuthTokenRow>, OAuthError> {
        let row = sqlx::query(
            "SELECT id, access_token, refresh_token, client_id, user_id, scope, \
                    CAST(expires_at AS DATETIME) AS expires_at, CAST(revoked AS SIGNED) \
             FROM oauth_tokens WHERE refresh_token = ? LIMIT 1",
        )
        .bind(refresh_token)
        .fetch_optional(&self.pool)
        .await
        .map_err(OAuthError::other)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(OAuthTokenRow {
            id: row.try_get(0).map_err(OAuthError::other)?,
            access_token: row.try_get(1).map_err(OAuthError::other)?,
            refresh_token: row.try_get(2).map_err(OAuthError::other)?,
            client_id: row.try_get(3).map_err(OAuthError::other)?,
            user_id: row.try_get(4).map_err(OAuthError::other)?,
            scope: row.try_get(5).map_err(OAuthError::other)?,
            expires_at: row
                .try_get::<NaiveDateTime, _>(6)
                .map_err(OAuthError::other)?,
            revoked: row.try_get::<i64, _>(7).map_err(OAuthError::other)? != 0,
        }))
    }

    pub async fn revoke_oauth_token(&self, refresh_token: &str) -> Result<(), OAuthError> {
        sqlx::query("UPDATE oauth_tokens SET revoked = 1 WHERE refresh_token = ?")
            .bind(refresh_token)
            .execute(&self.pool)
            .await
            .map_err(OAuthError::other)?;
        Ok(())
    }

    pub async fn consume_oauth_refresh_token(
        &self,
        refresh_token: &str,
    ) -> Result<bool, OAuthError> {
        let result = sqlx::query(
            "UPDATE oauth_tokens SET revoked = 1 WHERE refresh_token = ? AND revoked = 0",
        )
        .bind(refresh_token)
        .execute(&self.pool)
        .await
        .map_err(OAuthError::other)?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn get_oauth_user_token_epoch(&self, user_id: i64) -> Result<i64, OAuthError> {
        let row = sqlx::query("SELECT token_epoch FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(OAuthError::other)?;
        let Some(row) = row else {
            return Err(OAuthError::UserNotFound);
        };
        row.try_get::<i64, _>(0).map_err(OAuthError::other)
    }

    pub async fn get_oauth_user_business_id(&self, user_id: i64) -> Result<i64, OAuthError> {
        let row = sqlx::query("SELECT business_id FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(OAuthError::other)?;
        let Some(row) = row else {
            return Err(OAuthError::UserNotFound);
        };
        Ok(row
            .try_get::<Option<i64>, _>(0)
            .map_err(OAuthError::other)?
            .unwrap_or(0))
    }
}
