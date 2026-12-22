use async_trait::async_trait;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::UserRepository;
use crate::domain::UserRecord;

#[derive(Clone)]
pub struct SqlxUserRepository {
    pool: MySqlPool,
}

impl SqlxUserRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl UserRepository for SqlxUserRepository {
    async fn get_user(&self, user_id: i64) -> Result<Option<UserRecord>, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), email, COALESCE(full_name, ''), password_hash, \
                    CAST(COALESCE(is_console_admin, FALSE) AS SIGNED), \
                    CAST(COALESCE(is_banned, FALSE) AS SIGNED), \
                    CAST(COALESCE(token_epoch, 0) AS SIGNED), \
                    CAST(COALESCE(business_id, 0) AS SIGNED), \
                    CAST(COALESCE(onboarded, FALSE) AS SIGNED), avatar \
             FROM users WHERE id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(UserRecord {
            id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
            email: row.try_get::<String, _>(1).map_err(|e| e.to_string())?,
            full_name: row.try_get::<String, _>(2).map_err(|e| e.to_string())?,
            password_hash: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
            is_console_admin: row.try_get::<i64, _>(4).map_err(|e| e.to_string())? != 0,
            is_banned: row.try_get::<i64, _>(5).map_err(|e| e.to_string())? != 0,
            token_epoch: row.try_get::<i64, _>(6).map_err(|e| e.to_string())?,
            business_id: row.try_get::<i64, _>(7).map_err(|e| e.to_string())?,
            onboarded: row.try_get::<i64, _>(8).map_err(|e| e.to_string())? != 0,
            avatar: row.try_get(9).map_err(|e| e.to_string())?,
        }))
    }

    async fn get_user_business_id(&self, user_id: i64) -> Result<i64, String> {
        let value = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COALESCE(business_id, 0) AS SIGNED) FROM users WHERE id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        value.ok_or_else(|| "sql: no rows in result set".to_string())
    }

    async fn get_business_name(&self, business_id: i64) -> Result<Option<(String, i64)>, String> {
        let row = sqlx::query_as::<_, (String, i64)>(
            "SELECT name, CAST(COALESCE(owner_id, 0) AS SIGNED) FROM businesses WHERE id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row)
    }

    async fn get_business_apps(&self, business_id: i64) -> Result<Vec<String>, String> {
        let apps = sqlx::query_scalar::<_, String>(
            "SELECT CAST(p.apps AS CHAR) FROM subscriptions s \
             JOIN plans p ON p.id = s.plan_id WHERE s.business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let apps = match apps {
            Some(apps) => apps,
            None => sqlx::query_scalar::<_, String>(
                "SELECT CAST(apps AS CHAR) FROM plans WHERE slug = 'free' LIMIT 1",
            )
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?,
        };
        Ok(serde_json::from_str::<Vec<String>>(&apps).unwrap_or_default())
    }

    async fn get_subscription_info(&self, business_id: i64) -> Result<(String, String), String> {
        let row = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT p.slug, s.status FROM subscriptions s \
             JOIN plans p ON p.id = s.plan_id WHERE s.business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some((slug, status)) = row else {
            return Ok(("free".to_string(), "active".to_string()));
        };
        Ok((slug, status.unwrap_or_default()))
    }

    async fn is_onboarded(&self, user_id: i64) -> bool {
        sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COALESCE(onboarded, FALSE) AS SIGNED) FROM users WHERE id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .ok()
        .flatten()
        .is_some_and(|value| value != 0)
    }

    async fn update_profile(&self, user_id: i64, full_name: &str) -> Result<(), String> {
        let full_name = if full_name.is_empty() {
            None
        } else {
            Some(full_name)
        };
        sqlx::query("UPDATE users SET full_name = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(full_name)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn update_password(&self, user_id: i64, password_hash: &str) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE users SET password_hash = ?, token_epoch = token_epoch + 1, \
                    updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(password_hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE user_sessions SET revoked_at = CURRENT_TIMESTAMP \
             WHERE user_id = ? AND revoked_at IS NULL",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())
    }

    async fn mark_password_changed(&self, user_id: i64) -> Result<(), String> {
        let business_id = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COALESCE(business_id, 0) AS SIGNED) \
             FROM user_provisioning_states WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(business_id) = business_id else {
            return Ok(());
        };
        sqlx::query(
            "UPDATE user_provisioning_states \
             SET password_change_required = FALSE, \
                 state = CASE WHEN email_verified THEN 'active' ELSE 'pending_activation' END, \
                 password_changed_at = NOW(), updated_at = NOW() \
             WHERE user_id = ?",
        )
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;

        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE authorization_business_members \
             SET status = 'active', authorization_version = authorization_version + 1, \
                 updated_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE authorization_license_assignments SET status = 'active' \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE authorization_role_assignments SET status = 'active' \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE invite_tokens SET used_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND used_at IS NULL AND expires_at > NOW()",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())
    }

    async fn get_avatar_raw(&self, user_id: i64) -> Result<Option<String>, String> {
        let stored =
            sqlx::query_scalar::<_, Option<String>>("SELECT avatar FROM users WHERE id = ?")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| error.to_string())?;
        Ok(stored.flatten())
    }

    async fn set_avatar_raw(&self, user_id: i64, stored: Option<String>) -> Result<(), String> {
        let stored = stored.filter(|value| !value.is_empty());
        sqlx::query("UPDATE users SET avatar = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(stored)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn list_business_avatar_rows(
        &self,
        business_id: i64,
    ) -> Result<Vec<(i64, String)>, String> {
        let rows = sqlx::query_as::<_, (i64, Option<String>)>(
            "SELECT CAST(u.id AS SIGNED), u.avatar \
             FROM ( \
                 SELECT business.owner_id AS user_id FROM businesses AS business WHERE business.id = ? \
                 UNION \
                 SELECT member.user_id FROM authorization_business_members AS member \
                 WHERE member.business_id = ? AND member.status = 'active' \
             ) AS people \
             JOIN users AS u ON u.id = people.user_id \
             WHERE u.avatar IS NOT NULL",
        )
        .bind(business_id)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .filter_map(|(user_id, avatar)| {
                let avatar = avatar.filter(|value| !value.is_empty())?;
                Some((user_id, avatar))
            })
            .collect())
    }

    async fn check_business_access(&self, user_id: i64, business_id: i64) -> Result<bool, String> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM ( \
                SELECT 1 FROM businesses b \
                WHERE b.id = ? AND b.owner_id = ? AND b.is_active = TRUE \
                UNION ALL \
                SELECT 1 FROM authorization_business_members member \
                JOIN businesses b ON b.id = member.business_id AND b.is_active = TRUE \
                WHERE member.user_id = ? AND member.business_id = ? AND member.status = 'active' \
             ) x",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(user_id)
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(count > 0)
    }

    async fn update_session_active_business(
        &self,
        session_id: i64,
        user_id: i64,
        business_id: i64,
    ) -> Result<bool, String> {
        let existing = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(id AS SIGNED) FROM user_sessions \
             WHERE id = ? AND user_id = ? AND revoked_at IS NULL \
               AND expires_at > CURRENT_TIMESTAMP LIMIT 1",
        )
        .bind(session_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        if existing.is_none() {
            return Ok(false);
        }
        sqlx::query(
            "UPDATE user_sessions SET active_business_id = ? \
             WHERE id = ? AND user_id = ? AND revoked_at IS NULL",
        )
        .bind(business_id)
        .bind(session_id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(true)
    }

    async fn update_session_active_business_by_token_hash(
        &self,
        token_hash: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<i64, String> {
        let session_id = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(id AS SIGNED) FROM user_sessions \
             WHERE token_hash = ? AND user_id = ? AND revoked_at IS NULL \
               AND expires_at > CURRENT_TIMESTAMP ORDER BY id DESC LIMIT 1",
        )
        .bind(token_hash)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(session_id) = session_id else {
            return Ok(0);
        };
        sqlx::query(
            "UPDATE user_sessions SET active_business_id = ? \
             WHERE id = ? AND user_id = ? AND revoked_at IS NULL",
        )
        .bind(business_id)
        .bind(session_id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(session_id)
    }

    async fn business_name_exists(&self, name: &str) -> Result<bool, String> {
        let exists = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(EXISTS(SELECT 1 FROM businesses WHERE name = ?) AS SIGNED)",
        )
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(exists != 0)
    }

    async fn create_business(&self, name: &str, owner_id: i64) -> Result<i64, String> {
        let result = sqlx::query("INSERT INTO businesses (name, owner_id) VALUES (?, ?)")
            .bind(name)
            .bind(owner_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn set_user_business_id(&self, user_id: i64, business_id: i64) -> Result<(), String> {
        sqlx::query("UPDATE users SET business_id = ? WHERE id = ?")
            .bind(business_id)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
