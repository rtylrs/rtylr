use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::security::domain::{
    LoginEntry, MFAFactorState, RecoveryCodeRow, SecurityError, SecuritySettings, SignedInDevice,
};

fn authorization_schema_unavailable(error: &sqlx::Error) -> bool {
    let message = error.to_string().to_ascii_lowercase();
    message.contains("user_provisioning_states") || message.contains("user_mfa_enrollments")
}

fn map_error(error: sqlx::Error) -> SecurityError {
    SecurityError::Other(error.to_string())
}

#[derive(Clone)]
pub struct SecurityRepository {
    pub pool: MySqlPool,
}

impl SecurityRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn get_security_settings(
        &self,
        user_id: i64,
    ) -> Result<SecuritySettings, SecurityError> {
        let two_factor: Option<i64> = sqlx::query_scalar(
            "SELECT CAST(COALESCE(two_factor_enabled, FALSE) AS SIGNED) FROM users WHERE id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_error)?;
        let Some(two_factor) = two_factor else {
            return Ok(SecuritySettings::default());
        };
        let mut settings = SecuritySettings {
            two_factor_enabled: two_factor != 0,
            mfa_required: false,
            mfa_enrolled: false,
        };
        let state = sqlx::query(
            "SELECT CAST(mfa_required AS SIGNED), CAST(mfa_enrolled AS SIGNED) \
             FROM user_provisioning_states WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await;
        match state {
            Ok(Some(row)) => {
                settings.mfa_required = row.get::<Option<i64>, _>(0).unwrap_or(0) != 0;
                settings.mfa_enrolled = row.get::<Option<i64>, _>(1).unwrap_or(0) != 0;
            }
            Ok(None) => {}
            Err(error) if authorization_schema_unavailable(&error) => {}
            Err(error) => return Err(map_error(error)),
        }
        Ok(settings)
    }

    pub async fn set_two_factor(&self, user_id: i64, enabled: bool) -> Result<(), SecurityError> {
        let mut tx = self.pool.begin().await.map_err(map_error)?;
        let outcome: Result<(), SecurityError> = async {
            if !enabled {
                let enforced = sqlx::query_scalar::<_, i64>(
                    "SELECT CAST(COALESCE(b.mfa_enforced, FALSE) AS SIGNED) \
                     FROM user_provisioning_states AS provisioning \
                     JOIN businesses AS b ON b.id = provisioning.business_id \
                     WHERE provisioning.user_id = ? FOR UPDATE",
                )
                .bind(user_id)
                .fetch_optional(&mut *tx)
                .await;
                match enforced {
                    Ok(Some(value)) if value != 0 => {
                        return Err(SecurityError::MFAEnforcedByOrganization);
                    }
                    Ok(_) => {}
                    Err(error) if authorization_schema_unavailable(&error) => {}
                    Err(error) => return Err(map_error(error)),
                }
            }
            sqlx::query("UPDATE users SET two_factor_enabled = ? WHERE id = ?")
                .bind(enabled)
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(map_error)?;
            if !enabled {
                sqlx::query(
                    "UPDATE user_mfa_enrollments SET is_active = FALSE, revoked_at = NOW() \
                     WHERE user_id = ? AND is_active = TRUE",
                )
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(map_error)?;
            }
            let state_result = sqlx::query(
                "UPDATE user_provisioning_states \
                 SET mfa_required = ?, \
                     mfa_enrolled = CASE WHEN ? THEN mfa_enrolled ELSE FALSE END, \
                     recovery_available = CASE WHEN ? THEN recovery_available ELSE FALSE END, \
                     updated_at = NOW() \
                 WHERE user_id = ?",
            )
            .bind(enabled)
            .bind(enabled)
            .bind(enabled)
            .bind(user_id)
            .execute(&mut *tx)
            .await;
            if let Err(error) = state_result {
                if !authorization_schema_unavailable(&error) {
                    return Err(map_error(error));
                }
            }
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(map_error),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn get_mfa_factor_state(
        &self,
        user_id: i64,
    ) -> Result<MFAFactorState, SecurityError> {
        let factor_enrolled: i64 = sqlx::query_scalar(
            "SELECT CAST(EXISTS(SELECT 1 FROM user_mfa_enrollments \
             WHERE user_id = ? AND method = 'totp' AND is_active = TRUE) AS SIGNED)",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_error)?;
        let mut state = MFAFactorState {
            factor_enrolled: factor_enrolled != 0,
            last_verified_at: None,
        };
        let last_verified = sqlx::query_scalar::<_, Option<chrono::NaiveDateTime>>(
            "SELECT CAST(last_mfa_verified_at AS DATETIME) AS last_mfa_verified_at FROM user_provisioning_states WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await;
        match last_verified {
            Ok(Some(value)) => state.last_verified_at = value,
            Ok(None) => {}
            Err(error) => return Err(map_error(error)),
        }
        Ok(state)
    }

    pub async fn get_organization_mfa_enforced(
        &self,
        business_id: i64,
    ) -> Result<bool, SecurityError> {
        let value: i64 =
            sqlx::query_scalar("SELECT CAST(mfa_enforced AS SIGNED) FROM businesses WHERE id = ?")
                .bind(business_id)
                .fetch_one(&self.pool)
                .await
                .map_err(map_error)?;
        Ok(value != 0)
    }

    pub async fn set_organization_mfa_enforced(
        &self,
        business_id: i64,
        enforced: bool,
    ) -> Result<(), SecurityError> {
        let result =
            sqlx::query("UPDATE businesses SET mfa_enforced = ?, updated_at = NOW() WHERE id = ?")
                .bind(enforced)
                .bind(business_id)
                .execute(&self.pool)
                .await
                .map_err(map_error)?;
        if result.rows_affected() == 0 {
            return Err(SecurityError::Other("sql: no rows in result set".into()));
        }
        Ok(())
    }

    pub async fn get_login_history(
        &self,
        user_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<LoginEntry>, i64), SecurityError> {
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM login_history WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&self.pool)
            .await
            .map_err(map_error)?;
        let rows = sqlx::query(
            "SELECT id, email, method, COALESCE(ip_address, ''), COALESCE(user_agent, ''), \
                    CAST(COALESCE(success, FALSE) AS SIGNED), CAST(created_at AS DATETIME) AS created_at \
             FROM login_history WHERE user_id = ? \
             ORDER BY login_history.created_at DESC, login_history.id DESC LIMIT ? OFFSET ?",
        )
        .bind(user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_error)?;
        let entries = rows
            .into_iter()
            .map(|row| LoginEntry {
                id: row.get(0),
                email: row.get(1),
                method: row.get(2),
                ip: row.get(3),
                user_agent: row.get(4),
                success: row.get::<Option<i64>, _>(5).unwrap_or(0) != 0,
                created_at: row.get(6),
            })
            .collect();
        Ok((entries, total))
    }

    /// The person's sign-ins that can still be renewed, in every business:
    /// `session_id` first, then the newest.
    pub async fn signed_in_devices(
        &self,
        user_id: i64,
        session_id: i64,
    ) -> Result<Vec<SignedInDevice>, SecurityError> {
        let rows = sqlx::query(
            "SELECT id, COALESCE(ip_address, ''), COALESCE(user_agent, ''), \
                    CAST(created_at AS DATETIME) AS signed_in_at \
             FROM user_sessions \
             WHERE user_id = ? AND revoked_at IS NULL AND expires_at > CURRENT_TIMESTAMP \
             ORDER BY id = ? DESC, user_sessions.created_at DESC, id DESC LIMIT 100",
        )
        .bind(user_id)
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_error)?;
        rows.into_iter()
            .map(|row| {
                Ok(SignedInDevice {
                    id: row.try_get(0)?,
                    ip: row.try_get(1)?,
                    user_agent: row.try_get(2)?,
                    signed_in_at: row.try_get(3)?,
                })
            })
            .collect::<Result<_, _>>()
            .map_err(map_error)
    }

    pub async fn invalidate_all_sessions(&self, user_id: i64) -> Result<(), SecurityError> {
        let mut tx = self.pool.begin().await.map_err(map_error)?;
        let outcome: Result<(), SecurityError> = async {
            sqlx::query(
                "UPDATE user_sessions SET revoked_at = NOW() \
                 WHERE user_id = ? AND revoked_at IS NULL",
            )
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            sqlx::query("UPDATE users SET token_epoch = token_epoch + 1 WHERE id = ?")
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(map_error)?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(map_error),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn begin_mfa_enrollment(
        &self,
        user_id: i64,
        encrypted_secret: &str,
    ) -> Result<(), SecurityError> {
        let mut tx = self.pool.begin().await.map_err(map_error)?;
        let outcome: Result<(), SecurityError> = async {
            sqlx::query(
                "DELETE FROM user_mfa_enrollments \
                 WHERE user_id = ? AND method = 'totp' AND is_active = FALSE",
            )
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            sqlx::query(
                "INSERT INTO user_mfa_enrollments (user_id, method, secret_ciphertext, is_active) \
                 VALUES (?, 'totp', ?, FALSE)",
            )
            .bind(user_id)
            .bind(encrypted_secret.as_bytes())
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(map_error),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn get_mfa_secret(
        &self,
        user_id: i64,
        active: bool,
    ) -> Result<Option<Vec<u8>>, SecurityError> {
        let secret = sqlx::query_scalar::<_, Option<Vec<u8>>>(
            "SELECT secret_ciphertext FROM user_mfa_enrollments \
             WHERE user_id = ? AND method = 'totp' AND is_active = ? \
             ORDER BY id DESC LIMIT 1",
        )
        .bind(user_id)
        .bind(active)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_error)?;
        Ok(secret.flatten())
    }

    pub async fn complete_mfa_enrollment(
        &self,
        user_id: i64,
        recovery_hashes: &[String],
    ) -> Result<(), SecurityError> {
        let mut tx = self.pool.begin().await.map_err(map_error)?;
        let outcome: Result<(), SecurityError> = async {
            let pending_id = sqlx::query_scalar::<_, i64>(
                "SELECT id FROM user_mfa_enrollments \
                 WHERE user_id = ? AND method = 'totp' AND is_active = FALSE AND revoked_at IS NULL \
                 ORDER BY id DESC LIMIT 1 FOR UPDATE",
            )
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_error)?
            .ok_or_else(|| SecurityError::Other("sql: no rows in result set".into()))?;
            sqlx::query(
                "UPDATE user_mfa_enrollments SET is_active = FALSE, revoked_at = NOW() \
                 WHERE user_id = ? AND method = 'totp' AND is_active = TRUE",
            )
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            let result = sqlx::query(
                "UPDATE user_mfa_enrollments SET is_active = TRUE, enrolled_at = NOW() \
                 WHERE id = ? AND user_id = ? AND method = 'totp' \
                   AND is_active = FALSE AND revoked_at IS NULL",
            )
            .bind(pending_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            if result.rows_affected() != 1 {
                return Err(SecurityError::Other("sql: no rows in result set".into()));
            }
            sqlx::query(
                "UPDATE user_mfa_enrollments SET is_active = FALSE, revoked_at = NOW() \
                 WHERE user_id = ? AND method = 'recovery_code' AND is_active = TRUE",
            )
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            for hash in recovery_hashes {
                sqlx::query(
                    "INSERT INTO user_mfa_enrollments \
                       (user_id, method, recovery_code_hash, is_active) \
                     VALUES (?, 'recovery_code', ?, TRUE)",
                )
                .bind(user_id)
                .bind(hash)
                .execute(&mut *tx)
                .await
                .map_err(map_error)?;
            }
            sqlx::query(
                "UPDATE user_provisioning_states \
                 SET mfa_required = TRUE, mfa_enrolled = TRUE, \
                     last_mfa_verified_at = NOW(), updated_at = NOW() \
                 WHERE user_id = ?",
            )
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            sqlx::query("UPDATE users SET two_factor_enabled = TRUE WHERE id = ?")
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(map_error)?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(map_error),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn consume_totp_counter(
        &self,
        user_id: i64,
        counter: i64,
    ) -> Result<bool, SecurityError> {
        let result = sqlx::query(
            "UPDATE user_mfa_enrollments SET last_totp_counter = ? \
             WHERE user_id = ? AND method = 'totp' AND is_active = TRUE \
               AND (last_totp_counter IS NULL OR last_totp_counter < ?)",
        )
        .bind(counter)
        .bind(user_id)
        .bind(counter)
        .execute(&self.pool)
        .await
        .map_err(map_error)?;
        Ok(result.rows_affected() == 1)
    }

    pub async fn mark_mfa_verified(&self, user_id: i64) -> Result<(), SecurityError> {
        let result = sqlx::query(
            "UPDATE user_provisioning_states \
             SET last_mfa_verified_at = NOW(), updated_at = NOW() \
             WHERE user_id = ? AND mfa_enrolled = TRUE",
        )
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(map_error)?;
        if result.rows_affected() != 1 {
            return Err(SecurityError::Other("sql: no rows in result set".into()));
        }
        Ok(())
    }

    pub async fn list_recovery_codes(
        &self,
        user_id: i64,
    ) -> Result<Vec<RecoveryCodeRow>, SecurityError> {
        let rows = sqlx::query(
            "SELECT id, COALESCE(recovery_code_hash, '') FROM user_mfa_enrollments \
             WHERE user_id = ? AND method = 'recovery_code' AND is_active = TRUE \
             ORDER BY id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_error)?;
        Ok(rows
            .into_iter()
            .map(|row| RecoveryCodeRow {
                id: row.get(0),
                hash: row.get(1),
            })
            .collect())
    }

    pub async fn consume_recovery_code(&self, user_id: i64, id: i64) -> Result<(), SecurityError> {
        let mut tx = self.pool.begin().await.map_err(map_error)?;
        let outcome: Result<(), SecurityError> = async {
            let result = sqlx::query(
                "UPDATE user_mfa_enrollments SET is_active = FALSE, revoked_at = NOW() \
                 WHERE id = ? AND user_id = ? AND method = 'recovery_code' AND is_active = TRUE",
            )
            .bind(id)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            if result.rows_affected() != 1 {
                return Err(SecurityError::Other("sql: no rows in result set".into()));
            }
            sqlx::query(
                "UPDATE user_provisioning_states \
                 SET last_mfa_verified_at = NOW(), updated_at = NOW() WHERE user_id = ?",
            )
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_error)?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(map_error),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }
}
