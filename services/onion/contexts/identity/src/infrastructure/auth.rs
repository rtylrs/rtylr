use chrono::{NaiveDateTime, Utc};
use sqlx::Row;

use onion_platform::email::same_address;

use crate::domain::{InviteTokenRow, SessionRecord, UserError, UserRecord};
use crate::infrastructure::IdentityRepository;

fn user_from_row(row: &sqlx::mysql::MySqlRow) -> Result<UserRecord, UserError> {
    Ok(UserRecord {
        id: row.try_get::<i64, _>(0).map_err(UserError::database)?,
        business_id: row.try_get::<i64, _>(1).map_err(UserError::database)?,
        email: row.try_get::<String, _>(2).map_err(UserError::database)?,
        password_hash: row.try_get::<String, _>(3).map_err(UserError::database)?,
        full_name: row.try_get::<String, _>(4).map_err(UserError::database)?,
        is_console_admin: row.try_get::<i64, _>(5).map_err(UserError::database)? != 0,
        is_banned: row.try_get::<i64, _>(6).map_err(UserError::database)? != 0,
        token_epoch: row.try_get::<i64, _>(7).map_err(UserError::database)?,
    })
}

impl IdentityRepository {
    /// The account with this address.
    pub async fn find_account_by_email(
        &self,
        email: &str,
    ) -> Result<Option<UserRecord>, UserError> {
        let found = self.get_user_by_email_record(email).await?;
        Ok(found.filter(|user| same_address(&user.email, email)))
    }

    /// Used to check whether an address is taken. Act on `find_account_by_email` instead.
    pub async fn get_user_by_email_record(
        &self,
        email: &str,
    ) -> Result<Option<UserRecord>, UserError> {
        let row = sqlx::query(
            "SELECT id, CAST(COALESCE(business_id, 0) AS SIGNED), email, password_hash, \
                    COALESCE(full_name, ''), CAST(is_console_admin AS SIGNED), \
                    CAST(is_banned AS SIGNED), CAST(token_epoch AS SIGNED) \
             FROM users WHERE email = ? LIMIT 1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await
        .map_err(UserError::database)?;
        row.as_ref().map(user_from_row).transpose()
    }

    pub async fn get_user_by_id_record(
        &self,
        user_id: i64,
    ) -> Result<Option<UserRecord>, UserError> {
        let row = sqlx::query(
            "SELECT id, CAST(COALESCE(business_id, 0) AS SIGNED), email, password_hash, \
                    COALESCE(full_name, ''), CAST(is_console_admin AS SIGNED), \
                    CAST(is_banned AS SIGNED), CAST(token_epoch AS SIGNED) \
             FROM users WHERE id = ? LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(UserError::database)?;
        row.as_ref().map(user_from_row).transpose()
    }

    pub async fn get_user_by_identifier_record(
        &self,
        identifier: &str,
    ) -> Result<Option<UserRecord>, UserError> {
        let rows = sqlx::query(
            "SELECT id, CAST(0 AS SIGNED), email, password_hash, COALESCE(full_name, ''), \
                    CAST(is_console_admin AS SIGNED), CAST(is_banned AS SIGNED), \
                    CAST(token_epoch AS SIGNED), COALESCE(username, '') \
             FROM users WHERE email = ? OR LOWER(username) = LOWER(?) \
             ORDER BY id ASC",
        )
        .bind(identifier)
        .bind(identifier)
        .fetch_all(&self.pool)
        .await
        .map_err(UserError::database)?;
        for row in &rows {
            let user = user_from_row(row)?;
            let username: String = row.try_get(8).map_err(UserError::database)?;
            if same_address(&user.email, identifier) || same_address(&username, identifier) {
                return Ok(Some(user));
            }
        }
        Ok(None)
    }

    pub async fn create_user_record(
        &self,
        email: &str,
        password_hash: &str,
        full_name: &str,
        signup_ip: &str,
        device_info: &str,
    ) -> Result<i64, UserError> {
        let full_name = (!full_name.is_empty()).then_some(full_name);
        let signup_ip = (!signup_ip.is_empty()).then_some(signup_ip);
        let device_info = (!device_info.is_empty()).then_some(device_info);
        let result = sqlx::query(
            "INSERT INTO users (email, password_hash, full_name, signup_ip_address, signup_device_info) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(email)
        .bind(password_hash)
        .bind(full_name)
        .bind(signup_ip)
        .bind(device_info)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn email_exists_strict(&self, email: &str) -> Result<bool, UserError> {
        let value =
            sqlx::query_scalar::<_, i64>("SELECT EXISTS(SELECT 1 FROM users WHERE email = ?)")
                .bind(email)
                .fetch_one(&self.pool)
                .await
                .map_err(UserError::database)?;
        Ok(value != 0)
    }

    pub async fn business_name_exists(&self, name: &str) -> Result<bool, UserError> {
        let value = sqlx::query_scalar::<_, i64>(
            "SELECT EXISTS(SELECT 1 FROM businesses WHERE name = ? LIMIT 1)",
        )
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(value != 0)
    }

    pub async fn create_business_record(
        &self,
        name: &str,
        owner_id: i64,
    ) -> Result<i64, UserError> {
        let result = sqlx::query("INSERT INTO businesses (name, owner_id) VALUES (?, ?)")
            .bind(name)
            .bind(owner_id)
            .execute(&self.pool)
            .await
            .map_err(UserError::database)?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn set_user_business_id_record(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<(), UserError> {
        sqlx::query("UPDATE users SET business_id = ? WHERE id = ?")
            .bind(Some(business_id))
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn get_user_business_id_record(&self, user_id: i64) -> Result<i64, UserError> {
        let row = sqlx::query("SELECT business_id FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(UserError::database)?;
        let Some(row) = row else {
            return Err(UserError::database("sql: no rows in result set"));
        };
        Ok(row
            .try_get::<Option<i64>, _>(0)
            .map_err(UserError::database)?
            .unwrap_or(0))
    }

    pub async fn create_signup_provisioning(
        &self,
        user_id: i64,
        business_id: i64,
        email_verified: bool,
    ) -> Result<(), UserError> {
        sqlx::query(
            "INSERT INTO user_provisioning_states \
                (user_id, business_id, mode, state, email_verified, password_change_required) \
             VALUES (?, ?, 'self_signup', 'active', ?, FALSE)",
        )
        .bind(user_id)
        .bind(business_id)
        .bind(email_verified)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn get_active_plan_for_signup(
        &self,
        slug: &str,
    ) -> Result<Option<(i64, i64)>, UserError> {
        let row = sqlx::query(
            "SELECT id, CAST(trial_days AS SIGNED) FROM plans WHERE slug = ? AND is_active = TRUE LIMIT 1",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await
        .map_err(UserError::database)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some((
            row.try_get::<i64, _>(0).map_err(UserError::database)?,
            row.try_get::<i64, _>(1).map_err(UserError::database)?,
        )))
    }

    pub async fn get_owned_default_business_id(
        &self,
        user_id: i64,
    ) -> Result<Option<i64>, UserError> {
        sqlx::query_scalar::<_, i64>(
            "SELECT b.id FROM users u \
             JOIN businesses b ON b.id = u.business_id AND b.owner_id = u.id \
             WHERE u.id = ? LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(UserError::database)
    }

    pub async fn upsert_signup_subscription(
        &self,
        business_id: i64,
        plan_id: i64,
        status: &str,
        trial_ends_at: Option<NaiveDateTime>,
    ) -> Result<(), UserError> {
        sqlx::query(
            "INSERT INTO subscriptions (business_id, plan_id, status, trial_ends_at) \
             VALUES (?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE plan_id = VALUES(plan_id), status = VALUES(status), \
               trial_ends_at = VALUES(trial_ends_at), updated_at = CURRENT_TIMESTAMP",
        )
        .bind(business_id)
        .bind(plan_id)
        .bind(status)
        .bind(trial_ends_at)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn create_session_record(
        &self,
        user_id: i64,
        active_business_id: i64,
        token_hash: &str,
        ip_address: &str,
        user_agent: &str,
        method: &str,
        expires_at: NaiveDateTime,
    ) -> Result<i64, UserError> {
        let active_business = (active_business_id > 0).then_some(active_business_id);
        let result = sqlx::query(
            "INSERT INTO user_sessions \
                (user_id, active_business_id, token_hash, ip_address, user_agent, method, expires_at) \
             VALUES (?, ?, ?, NULLIF(?, ''), NULLIF(?, ''), ?, ?)",
        )
        .bind(user_id)
        .bind(active_business)
        .bind(token_hash)
        .bind(ip_address)
        .bind(user_agent)
        .bind(method)
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn get_session_record(
        &self,
        token_hash: &str,
    ) -> Result<Option<SessionRecord>, UserError> {
        let row = sqlx::query(
            "SELECT id, user_id, active_business_id FROM user_sessions \
             WHERE token_hash = ? AND revoked_at IS NULL AND expires_at > CURRENT_TIMESTAMP \
             ORDER BY id DESC LIMIT 1",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(UserError::database)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(SessionRecord {
            id: row.try_get::<i64, _>(0).map_err(UserError::database)?,
            user_id: row.try_get::<i64, _>(1).map_err(UserError::database)?,
            active_business_id: row
                .try_get::<Option<i64>, _>(2)
                .map_err(UserError::database)?
                .unwrap_or(0),
        }))
    }

    pub async fn revoke_session_record(&self, token_hash: &str) -> Result<(), UserError> {
        sqlx::query(
            "UPDATE user_sessions SET revoked_at = CURRENT_TIMESTAMP \
             WHERE token_hash = ? AND revoked_at IS NULL",
        )
        .bind(token_hash)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn check_business_access_record(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<bool, UserError> {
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
        .map_err(UserError::database)?;
        Ok(count > 0)
    }

    pub async fn record_login_history(
        &self,
        user_id: i64,
        email: &str,
        method: &str,
        ip_address: &str,
        user_agent: &str,
    ) -> Result<(), UserError> {
        sqlx::query(
            "INSERT INTO login_history (user_id, email, method, ip_address, user_agent, success) \
             VALUES (?, ?, ?, NULLIF(?, ''), NULLIF(?, ''), TRUE)",
        )
        .bind(user_id)
        .bind(email)
        .bind(method)
        .bind(ip_address)
        .bind(user_agent)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn update_user_password_and_revoke_sessions(
        &self,
        user_id: i64,
        password_hash: &str,
    ) -> Result<(), UserError> {
        let mut tx = self.pool.begin().await.map_err(UserError::database)?;
        sqlx::query(
            "UPDATE users SET password_hash = ?, token_epoch = token_epoch + 1, \
             updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(password_hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(UserError::database)?;
        sqlx::query(
            "UPDATE user_sessions SET revoked_at = CURRENT_TIMESTAMP \
             WHERE user_id = ? AND revoked_at IS NULL",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(UserError::database)?;
        tx.commit().await.map_err(UserError::database)?;
        Ok(())
    }

    pub async fn create_email_verification_token(
        &self,
        user_id: i64,
        token_hash: &str,
    ) -> Result<(), UserError> {
        sqlx::query(
            "INSERT INTO user_email_verification_tokens (user_id, token_hash, expires_at) \
             VALUES (?, ?, DATE_ADD(NOW(), INTERVAL 10 MINUTE))",
        )
        .bind(user_id)
        .bind(token_hash)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn consume_email_verification_token(
        &self,
        user_id: i64,
        token_hash: &str,
    ) -> Result<bool, UserError> {
        let mut tx = self.pool.begin().await.map_err(UserError::database)?;
        let row = sqlx::query(
            "SELECT id FROM user_email_verification_tokens \
             WHERE user_id = ? AND token_hash = ? AND consumed_at IS NULL AND expires_at > NOW() \
             ORDER BY id DESC LIMIT 1 FOR UPDATE",
        )
        .bind(user_id)
        .bind(token_hash)
        .fetch_optional(&mut *tx)
        .await
        .map_err(UserError::database)?;
        let Some(row) = row else {
            let _ = tx.rollback().await;
            return Ok(false);
        };
        let token_id = row.try_get::<i64, _>(0).map_err(UserError::database)?;
        if let Err(error) = sqlx::query(
            "UPDATE user_email_verification_tokens SET consumed_at = NOW() WHERE id = ?",
        )
        .bind(token_id)
        .execute(&mut *tx)
        .await
        {
            let _ = tx.rollback().await;
            return Err(UserError::database(error));
        }
        if let Err(error) = sqlx::query(
            "UPDATE user_provisioning_states \
             SET email_verified = TRUE, \
                 state = CASE WHEN password_change_required THEN 'pending_activation' ELSE 'active' END, \
                 updated_at = NOW() \
             WHERE user_id = ?",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await
        {
            let _ = tx.rollback().await;
            return Err(UserError::database(error));
        }
        if let Err(error) = sqlx::query(
            "UPDATE authorization_business_members \
             SET status = 'active', authorization_version = authorization_version + 1, updated_at = NOW() \
             WHERE user_id = ? AND status IN ('pending', 'suspended')",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await
        {
            let _ = tx.rollback().await;
            return Err(UserError::database(error));
        }
        tx.commit().await.map_err(UserError::database)?;
        Ok(true)
    }

    pub async fn get_invite_token_row(
        &self,
        token: &str,
    ) -> Result<Option<InviteTokenRow>, UserError> {
        let row = sqlx::query(
            "SELECT user_id, business_id, CAST(expires_at AS DATETIME) AS expires_at, CAST(used_at AS DATETIME) AS used_at FROM invite_tokens WHERE token = ?",
        )
        .bind(token)
        .fetch_optional(&self.pool)
        .await
        .map_err(UserError::database)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(InviteTokenRow {
            user_id: row.try_get::<i64, _>(0).map_err(UserError::database)?,
            business_id: row.try_get::<i64, _>(1).map_err(UserError::database)?,
            expires_at: row
                .try_get::<NaiveDateTime, _>(2)
                .map_err(UserError::database)?,
            used_at: row
                .try_get::<Option<NaiveDateTime>, _>(3)
                .map_err(UserError::database)?,
        }))
    }

    pub async fn get_inviting_business_name(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<String>, UserError> {
        if business_id <= 0 {
            return Ok(None);
        }
        sqlx::query_scalar::<_, String>(
            "SELECT business.name FROM businesses AS business \
             JOIN authorization_business_members AS member \
               ON member.business_id = business.id AND member.user_id = ? AND member.status <> 'revoked' \
             WHERE business.id = ? LIMIT 1",
        )
        .bind(user_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(UserError::database)
    }

    pub async fn is_active_member(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<bool, UserError> {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM authorization_business_members \
             WHERE business_id = ? AND user_id = ? AND status = 'active'",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map(|count| count > 0)
        .map_err(UserError::database)
    }

    pub async fn consume_invite_token(&self, token: &str) -> Result<bool, UserError> {
        let result = sqlx::query(
            "UPDATE invite_tokens SET used_at = NOW() \
             WHERE token = ? AND used_at IS NULL AND expires_at > NOW()",
        )
        .bind(token)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn release_invite_token(&self, token: &str) -> Result<(), UserError> {
        sqlx::query("UPDATE invite_tokens SET used_at = NULL WHERE token = ?")
            .bind(token)
            .execute(&self.pool)
            .await
            .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn set_password_only(
        &self,
        user_id: i64,
        password_hash: &str,
    ) -> Result<(), UserError> {
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
            .bind(password_hash)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn upsert_provisioning_state(
        &self,
        user_id: i64,
        business_id: i64,
        mode: &str,
        state: &str,
        email_verified: bool,
        password_change_required: bool,
    ) -> Result<(), UserError> {
        sqlx::query(
            "INSERT INTO user_provisioning_states \
                (user_id, business_id, mode, state, email_verified, password_change_required) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE business_id = VALUES(business_id), mode = VALUES(mode), \
               state = VALUES(state), email_verified = VALUES(email_verified), \
               password_change_required = VALUES(password_change_required), updated_at = NOW()",
        )
        .bind(user_id)
        .bind(business_id)
        .bind(mode)
        .bind(state)
        .bind(email_verified)
        .bind(password_change_required)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn activate_normalized_authorization(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), UserError> {
        let mut tx = self.pool.begin().await.map_err(UserError::database)?;
        for statement in [
            "UPDATE authorization_business_members \
             SET status = 'active', authorization_version = authorization_version + 1, updated_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
            "UPDATE authorization_license_assignments SET status = 'active' \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
            "UPDATE authorization_role_assignments SET status = 'active' \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
        ] {
            if let Err(error) = sqlx::query(statement)
                .bind(business_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
            {
                let _ = tx.rollback().await;
                return Err(UserError::database(error));
            }
        }
        if let Err(error) = sqlx::query(
            "UPDATE invite_tokens SET used_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND used_at IS NULL AND expires_at > NOW()",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        {
            let _ = tx.rollback().await;
            return Err(UserError::database(error));
        }
        tx.commit().await.map_err(UserError::database)?;
        Ok(())
    }

    pub async fn record_team_joined_audit(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), UserError> {
        if business_id <= 0 || user_id <= 0 {
            return Ok(());
        }
        let payload = serde_json::json!({
            "app": "hub",
            "actor_id": user_id,
            "action": "member.joined",
            "description": "Accepted their invitation",
            "old_values": null,
            "new_values": null,
            "ip_address": "",
        });
        let dedupe_key = format!("mutation:{}", uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO team_outbox \
                (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
             VALUES (?, 'entity_mutated', 'member', ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE id = id",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(payload.to_string())
        .bind(dedupe_key)
        .bind(Utc::now().naive_utc())
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn seed_hr_default_roles(&self, business_id: i64) -> Result<(), UserError> {
        let roles = [
            (
                "Employee",
                "Standard employee with basic access",
                r#"{"request_time_off":true,"view_directory":true,"view_own_profile":true,"view_own_schedule":true}"#,
            ),
            (
                "Manager",
                "Team manager with approval rights",
                r#"{"approve_overtime":true,"approve_time_off":true,"manage_schedules":true,"request_time_off":true,"view_directory":true,"view_own_profile":true,"view_own_schedule":true,"view_team":true}"#,
            ),
            (
                "HR Admin",
                "Full HR administration access",
                r#"{"approve_overtime":true,"approve_time_off":true,"manage_departments":true,"manage_employees":true,"manage_hr_config":true,"manage_locations":true,"manage_roles":true,"manage_schedules":true,"request_time_off":true,"view_directory":true,"view_own_profile":true,"view_own_schedule":true,"view_reports":true,"view_team":true}"#,
            ),
            (
                "Finance/Payroll Manager",
                "Payroll and finance operations",
                r#"{"manage_benefits":true,"manage_payroll":true,"view_directory":true,"view_own_profile":true,"view_reports":true,"view_team":true}"#,
            ),
            (
                "Executive",
                "Executive-level oversight",
                r#"{"approve_overtime":true,"approve_time_off":true,"manage_approval_chains":true,"manage_benefits":true,"manage_departments":true,"manage_employees":true,"manage_hr_config":true,"manage_locations":true,"manage_payroll":true,"manage_roles":true,"view_directory":true,"view_own_profile":true,"view_reports":true,"view_team":true}"#,
            ),
        ];
        for (name, description, permissions) in roles {
            sqlx::query(
                "INSERT IGNORE INTO hr_roles \
                    (owner_id, business_id, name, description, permissions, is_system) \
                 VALUES (?, ?, ?, ?, ?, TRUE)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(name)
            .bind(description)
            .bind(permissions)
            .execute(&self.pool)
            .await
            .map_err(UserError::database)?;
        }
        Ok(())
    }

    pub async fn upsert_hr_default_config(&self, business_id: i64) -> Result<(), UserError> {
        sqlx::query(
            "INSERT INTO hr_company_config \
                (owner_id, business_id, fiscal_year_start_month, default_currency, \
                 default_timezone, default_work_schedule_id, overtime_enabled, overtime_multiplier, \
                 directory_enabled) \
             VALUES (?, ?, 1, 'USD', 'UTC', NULL, FALSE, '1.50', FALSE) \
             ON DUPLICATE KEY UPDATE fiscal_year_start_month = VALUES(fiscal_year_start_month), \
               default_currency = VALUES(default_currency), default_timezone = VALUES(default_timezone), \
               default_work_schedule_id = VALUES(default_work_schedule_id), \
               overtime_enabled = VALUES(overtime_enabled), \
               overtime_multiplier = VALUES(overtime_multiplier), \
               directory_enabled = VALUES(directory_enabled), updated_at = NOW()",
        )
        .bind(business_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn ensure_hr_employee_for_user(
        &self,
        business_id: i64,
        user_id: i64,
        first_name: &str,
        last_name: &str,
        email: &str,
    ) -> Result<(), UserError> {
        if business_id <= 0 || user_id <= 0 {
            return Err(UserError::message_error(
                "employee provisioning requires positive business and user IDs",
            ));
        }
        let mut first_name = first_name.trim().to_string();
        let last_name = last_name.trim().to_string();
        let email = email.trim().to_string();
        if first_name.is_empty() && last_name.is_empty() && !email.is_empty() {
            first_name = email
                .split_once('@')
                .map(|(local, _)| local.trim().to_string())
                .filter(|local| !local.is_empty())
                .unwrap_or_else(|| email.clone());
        }
        let mut tx = onion_platform::database::begin_read_committed(&self.pool)
            .await
            .map_err(UserError::database)?;
        sqlx::query(
            "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) \
             SELECT ?, ?, ?, ?, ?, ?, 'active' \
             WHERE NOT EXISTS (SELECT 1 FROM hr_employees e WHERE e.user_id = ?) \
             ON DUPLICATE KEY UPDATE id = hr_employees.id",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(user_id)
        .bind(&first_name)
        .bind(&last_name)
        .bind(&email)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(UserError::database)?;
        let employee_id = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM hr_employees WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(UserError::database)?;
        let Some(employee_id) = employee_id else {
            return tx.commit().await.map_err(UserError::database);
        };
        sqlx::query(
            "INSERT IGNORE INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
             SELECT e.business_id, e.business_id, e.id, r.id \
             FROM hr_employees e JOIN hr_roles r ON r.business_id = e.business_id \
             WHERE e.business_id = ? AND e.id = ? AND r.name = 'Employee' AND r.is_system = TRUE \
               AND NOT EXISTS (SELECT 1 FROM hr_employee_roles er \
                 WHERE er.business_id = e.business_id AND er.employee_id = e.id)",
        )
        .bind(business_id)
        .bind(employee_id)
        .execute(&mut *tx)
        .await
        .map_err(UserError::database)?;
        tx.commit().await.map_err(UserError::database)
    }

    pub async fn assign_hr_default_owner_role(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), UserError> {
        sqlx::query(
            "INSERT IGNORE INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
             SELECT e.owner_id, e.business_id, e.id, r.id \
             FROM hr_employees e JOIN hr_roles r ON r.business_id = e.business_id \
             WHERE e.business_id = ? AND e.user_id = ? AND r.name = 'HR Admin' AND r.is_system = TRUE",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(())
    }

    pub async fn create_personal_workspace(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<i64, UserError> {
        if let Some(existing) = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM flow_workspaces \
             WHERE owner_id = ? AND business_id = ? AND (is_personal = TRUE OR is_default = TRUE) \
             ORDER BY is_personal DESC, is_default DESC, id ASC LIMIT 1",
        )
        .bind(user_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(UserError::database)?
        {
            return Ok(existing);
        }
        let id = sqlx::query(
            "INSERT INTO flow_workspaces \
                (owner_id, business_id, name, icon, color, is_default, is_personal, created_by) \
             VALUES (?, ?, 'Personal', '🏠', '#64C5B9', TRUE, TRUE, ?)",
        )
        .bind(user_id)
        .bind(business_id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?
        .last_insert_id() as i64;
        sqlx::query(
            "INSERT INTO flow_workspace_members (workspace_id, user_id, role) VALUES (?, ?, 'admin') \
             ON DUPLICATE KEY UPDATE role = VALUES(role)",
        )
        .bind(id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(UserError::database)?;
        Ok(id)
    }
}
