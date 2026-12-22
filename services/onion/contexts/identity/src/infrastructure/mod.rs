use std::collections::HashMap;

use chrono::{NaiveDateTime, Utc};
use onion_platform::authorization::{
    AssignmentSource, License, ProvisioningState, ProvisioningStatus, Role, RoleAssignment, Scope,
    Snapshot,
};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

#[derive(Debug, Clone)]
pub struct UserAuthRow {
    pub id: i64,
    pub email: String,
    pub full_name: String,
    pub business_id: i64,
    pub is_console_admin: bool,
    pub is_banned: bool,
    pub token_epoch: i64,
}

pub use crate::domain::UserAccessState;

mod auth;
mod oauth;

#[derive(Clone)]
pub struct IdentityRepository {
    pub(crate) pool: MySqlPool,
}

impl IdentityRepository {
    pub async fn account_by_email(&self, email: &str) -> sqlx::Result<Option<i64>> {
        sqlx::query_scalar("SELECT id FROM users WHERE email=? LIMIT 1")
            .bind(email)
            .fetch_optional(&self.pool)
            .await
    }
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn get_user_auth(&self, user_id: i64) -> Result<Option<UserAuthRow>, String> {
        let row = sqlx::query(
            "SELECT email, COALESCE(full_name, ''), \
                    CAST(COALESCE(business_id, 0) AS SIGNED), \
                    CAST(is_console_admin AS SIGNED), \
                    CAST(is_banned AS SIGNED), \
                    CAST(token_epoch AS SIGNED) \
             FROM users WHERE id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(UserAuthRow {
            id: user_id,
            email: row.try_get::<String, _>(0).map_err(|e| e.to_string())?,
            full_name: row.try_get::<String, _>(1).map_err(|e| e.to_string())?,
            business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
            is_console_admin: row.try_get::<i64, _>(3).map_err(|e| e.to_string())? != 0,
            is_banned: row.try_get::<i64, _>(4).map_err(|e| e.to_string())? != 0,
            token_epoch: row.try_get::<i64, _>(5).map_err(|e| e.to_string())?,
        }))
    }

    /// The account row and its access state from one statement, so validating a
    /// token costs a single round trip.
    pub async fn get_user_session_state(
        &self,
        user_id: i64,
    ) -> Result<Option<(UserAuthRow, UserAccessState)>, String> {
        let row = sqlx::query(
            "SELECT u.email, COALESCE(u.full_name, ''), \
                    CAST(COALESCE(u.business_id, 0) AS SIGNED), \
                    CAST(u.is_console_admin AS SIGNED), \
                    CAST(u.is_banned AS SIGNED), \
                    CAST(u.token_epoch AS SIGNED), \
                    CAST(COALESCE((SELECT MAX(member.status = 'active') FROM authorization_business_members member \
                        WHERE member.user_id = u.id), -1) AS SIGNED), \
                    CAST(EXISTS(SELECT 1 FROM businesses b WHERE b.owner_id = u.id AND COALESCE(b.is_active, TRUE) = TRUE) AS SIGNED) \
             FROM users u WHERE u.id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        let flag = |index: usize| {
            row.try_get::<i64, _>(index)
                .map(|value| value != 0)
                .map_err(|e| e.to_string())
        };
        // -1: no memberships, 0: none active, 1: at least one active.
        let membership: i64 = row.try_get(6).map_err(|e| e.to_string())?;
        Ok(Some((
            UserAuthRow {
                id: user_id,
                email: row.try_get(0).map_err(|e| e.to_string())?,
                full_name: row.try_get(1).map_err(|e| e.to_string())?,
                business_id: row.try_get(2).map_err(|e| e.to_string())?,
                is_console_admin: flag(3)?,
                is_banned: flag(4)?,
                token_epoch: row.try_get(5).map_err(|e| e.to_string())?,
            },
            UserAccessState {
                has_permissions: membership >= 0,
                has_active_access: membership > 0 || flag(7)?,
            },
        )))
    }

    pub async fn get_user_business_id(&self, user_id: i64) -> Result<i64, String> {
        let value = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT CAST(business_id AS SIGNED) FROM users WHERE id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(value.flatten().unwrap_or(0))
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        if user_id <= 0 {
            return Err("no business scope".to_string());
        }
        let mut resolved = business_id;
        if resolved <= 0 {
            resolved = self.get_user_business_id(user_id).await?;
            if resolved <= 0 {
                return Err("no business scope".to_string());
            }
        }
        let found = sqlx::query_scalar::<_, i64>(
            "SELECT b.id FROM businesses b \
             WHERE b.id = ? AND COALESCE(b.is_active, TRUE) = TRUE \
               AND (b.owner_id = ? OR EXISTS ( \
                 SELECT 1 FROM authorization_business_members abm \
                 WHERE abm.user_id = ? AND abm.business_id = b.id AND abm.status = 'active' \
               )) LIMIT 1",
        )
        .bind(resolved)
        .bind(user_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        found.ok_or_else(|| "no business scope".to_string())
    }

    pub async fn get_business_apps(&self, business_id: i64) -> Result<Vec<String>, String> {
        let subscribed = sqlx::query_scalar::<_, Option<String>>(
            "SELECT CAST(p.apps AS CHAR) FROM subscriptions s JOIN plans p ON p.id = s.plan_id WHERE s.business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .flatten();
        let apps_json = match subscribed {
            Some(value) => Some(value),
            None => sqlx::query_scalar::<_, Option<String>>(
                "SELECT CAST(apps AS CHAR) FROM plans WHERE slug = 'free'",
            )
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?
            .flatten(),
        };
        let Some(apps_json) = apps_json else {
            return Ok(Vec::new());
        };
        Ok(serde_json::from_str::<Vec<String>>(&apps_json).unwrap_or_default())
    }

    pub async fn get_provisioning_status(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<ProvisioningStatus>, String> {
        let row = sqlx::query(
            "SELECT provisioning.mode, provisioning.state, \
                    CAST(provisioning.email_verified AS SIGNED), \
                    CAST(provisioning.password_change_required AS SIGNED), \
                    CAST((provisioning.mfa_required OR COALESCE(business.mfa_enforced, FALSE)) AS SIGNED), \
                    CAST(provisioning.mfa_enrolled AS SIGNED), \
                    CAST(provisioning.recovery_available AS SIGNED), \
                    CAST(provisioning.last_mfa_verified_at AS DATETIME) AS last_mfa_verified_at \
             FROM user_provisioning_states AS provisioning \
             LEFT JOIN businesses AS business ON business.id = CASE WHEN ? > 0 THEN ? ELSE provisioning.business_id END \
             WHERE provisioning.user_id = ?",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mode: String = row.try_get(0).map_err(|e| e.to_string())?;
        let state: String = row.try_get(1).map_err(|e| e.to_string())?;
        let email_verified = row.try_get::<i64, _>(2).map_err(|e| e.to_string())? != 0;
        let password_change_required = row.try_get::<i64, _>(3).map_err(|e| e.to_string())? != 0;
        let mfa_required = row.try_get::<i64, _>(4).map_err(|e| e.to_string())? != 0;
        let mfa_enrolled = row.try_get::<i64, _>(5).map_err(|e| e.to_string())? != 0;
        let recovery_available = row.try_get::<i64, _>(6).map_err(|e| e.to_string())? != 0;
        let last_mfa_verified: Option<NaiveDateTime> = row.try_get(7).map_err(|e| e.to_string())?;
        let mfa_verified = if !mfa_required {
            true
        } else {
            mfa_enrolled
                && last_mfa_verified
                    .map(|verified| {
                        let now = Utc::now().naive_utc();
                        now.signed_duration_since(verified) <= chrono::Duration::minutes(5)
                    })
                    .unwrap_or(false)
        };
        Ok(Some(ProvisioningStatus {
            mode,
            state: ProvisioningState::parse(&state),
            email_verified,
            password_change_required,
            mfa_required,
            mfa_enrolled,
            mfa_verified,
            recovery_available,
        }))
    }

    pub async fn is_mfa_verified(&self, business_id: i64, user_id: i64) -> Result<bool, String> {
        let row = sqlx::query(
            "SELECT \
                CAST((provisioning.mfa_required OR COALESCE(business.mfa_enforced, FALSE)) AS SIGNED), \
                CAST(provisioning.mfa_enrolled AS SIGNED), \
                CAST(provisioning.last_mfa_verified_at AS DATETIME) AS last_mfa_verified_at \
             FROM user_provisioning_states AS provisioning \
             LEFT JOIN businesses AS business ON business.id = CASE WHEN ? > 0 THEN ? ELSE provisioning.business_id END \
             WHERE provisioning.user_id = ?",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(false);
        };
        let required = row.try_get::<i64, _>(0).map_err(|e| e.to_string())? != 0;
        let enrolled = row.try_get::<i64, _>(1).map_err(|e| e.to_string())? != 0;
        let last_verified: Option<NaiveDateTime> = row.try_get(2).map_err(|e| e.to_string())?;
        if !required {
            return Ok(true);
        }
        Ok(enrolled
            && last_verified
                .map(|verified| {
                    let now = Utc::now().naive_utc();
                    now.signed_duration_since(verified) <= chrono::Duration::minutes(5)
                })
                .unwrap_or(false))
    }

    pub async fn get_authorization_snapshot(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<Snapshot>, String> {
        if business_id <= 0 || user_id <= 0 {
            return Ok(None);
        }

        let header = async {
            sqlx::query(
            "SELECT \
                CASE WHEN business.owner_id = ? THEN 'active' ELSE COALESCE(member.status, 'active') END, \
                COALESCE(member.member_type, 'member'), \
                CAST(COALESCE(member.authorization_version, 1) AS SIGNED), \
                CAST(business.owner_id = ? AS SIGNED) \
             FROM businesses AS business \
             JOIN users AS account ON account.id = ? \
             LEFT JOIN authorization_business_members AS member \
               ON member.business_id = business.id AND member.user_id = ? \
             WHERE business.id = ? AND (business.owner_id = ? OR member.user_id = ?) \
             LIMIT 1",
        )
        .bind(user_id)
        .bind(user_id)
        .bind(user_id)
        .bind(user_id)
        .bind(business_id)
        .bind(user_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())
        };
        // Independent reads: together they cost one round trip instead of seven.
        let (row, business_apps, roles, role_permissions, all_permissions, licenses, assignments) =
            tokio::try_join!(
                header,
                self.get_business_apps(business_id),
                self.load_roles(business_id),
                self.load_role_permissions(business_id),
                self.load_permission_catalog(),
                self.load_licenses(business_id, user_id),
                self.load_assignments(business_id, user_id),
            )?;
        let Some(row) = row else {
            return Ok(None);
        };
        let status: String = row.try_get(0).map_err(|e| e.to_string())?;
        let member_type: String = row.try_get(1).map_err(|e| e.to_string())?;
        let authorization_version: i64 = row.try_get(2).map_err(|e| e.to_string())?;
        let is_owner = row.try_get::<i64, _>(3).map_err(|e| e.to_string())? != 0;

        let roles = with_permissions(roles, role_permissions);
        let is_admin = member_type == "admin";

        let mut dash_permissions: Vec<String> = Vec::new();
        for assignment in &assignments {
            if assignment.app_id != "dash" || !assignment.active {
                continue;
            }
            for role_id in &assignment.role_ids {
                for permission in
                    onion_platform::authorization::permissions_for_role(*role_id, &roles)
                {
                    if !dash_permissions.contains(&permission) {
                        dash_permissions.push(permission);
                    }
                }
            }
        }

        let inherits_plan = is_owner || is_admin;
        let mut source: Vec<String> = Vec::new();
        if inherits_plan {
            source.extend(business_apps.iter().cloned());
        } else {
            for assignment in &assignments {
                if assignment.active {
                    source.push(assignment.app_id.clone());
                }
            }
        }
        let mut apps: Vec<String> = Vec::new();
        for raw_app in source {
            if raw_app.is_empty() || raw_app == "dash" {
                continue;
            }
            if !apps.contains(&raw_app) {
                apps.push(raw_app);
            }
        }

        Ok(Some(Snapshot {
            business_id,
            is_owner,
            is_admin,
            membership_active: status == "active",
            subscribed_apps: apps,
            dash_permissions,
            licenses,
            assignments,
            roles,
            all_permissions,
            authorization_version,
        }))
    }

    pub async fn business_user_name(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<String, String> {
        let value = sqlx::query_scalar::<_, Option<String>>(
            "SELECT u.full_name FROM users u \
             WHERE u.id = ? AND EXISTS ( \
               SELECT 1 FROM businesses b WHERE b.id = ? \
                 AND (b.owner_id = u.id OR EXISTS ( \
                   SELECT 1 FROM authorization_business_members m \
                   WHERE m.business_id = b.id AND m.user_id = u.id \
                 )) \
             )",
        )
        .bind(user_id)
        .bind(business_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .flatten();
        Ok(value.unwrap_or_default())
    }

    async fn load_roles(&self, business_id: i64) -> Result<Vec<Role>, String> {
        let rows = sqlx::query_as::<
            _,
            (
                i64,
                String,
                String,
                String,
                Option<String>,
                i64,
                Option<i64>,
                i64,
                i64,
                String,
            ),
        >(
            "SELECT id, app_id, role_key, display_name, description, CAST(level AS SIGNED), \
                    parent_role_id, CAST(is_archived AS SIGNED), CAST(is_system AS SIGNED), assignment_mode \
             FROM authorization_roles \
             WHERE business_id IN (0, ?) AND lifecycle = 'active' \
             ORDER BY business_id, app_id, level, id",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| Role {
                id: row.0,
                app_id: if row.1.is_empty() || row.1 == "dash" {
                    None
                } else {
                    Some(row.1)
                },
                key: row.2,
                display_name: row.3,
                description: row.4.unwrap_or_default(),
                level: row.5 as i32,
                parent_role_id: row.6,
                is_archived: row.7 != 0,
                is_system: row.8 != 0,
                assignment_mode: row.9,
                permissions: Vec::new(),
            })
            .collect())
    }

    async fn load_role_permissions(&self, business_id: i64) -> Result<Vec<(i64, String)>, String> {
        sqlx::query_as::<_, (i64, String)>(
            "SELECT rp.role_id, rp.permission_key \
             FROM authorization_role_permissions rp \
             JOIN authorization_roles r ON r.id = rp.role_id \
             WHERE r.business_id IN (0, ?) AND r.lifecycle = 'active'",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    async fn load_permission_catalog(&self) -> Result<Vec<String>, String> {
        let rows = sqlx::query_scalar::<_, String>(
            "SELECT permission_key FROM authorization_permission_catalog ORDER BY permission_key",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows)
    }

    async fn load_licenses(&self, business_id: i64, user_id: i64) -> Result<Vec<License>, String> {
        let rows = sqlx::query_as::<
            _,
            (
                String,
                String,
                String,
                Option<i64>,
                Option<NaiveDateTime>,
                Option<NaiveDateTime>,
            ),
        >(
            "SELECT app_id, source, status, group_id, CAST(granted_at AS DATETIME) AS granted_at, CAST(revoked_at AS DATETIME) AS revoked_at \
             FROM authorization_license_assignments \
             WHERE business_id = ? AND status = 'active' \
               AND (user_id = ? OR group_id IN ( \
                 SELECT group_id FROM user_group_members \
                 WHERE business_id = ? AND user_id = ? \
               ))",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| License {
                app_id: row.0,
                source: AssignmentSource::parse(&row.1),
                active: row.2 == "active",
                group_id: row.3,
                granted_at: row
                    .4
                    .map(format_rfc3339)
                    .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string()),
                revoked_at: row.5.map(format_rfc3339),
            })
            .collect())
    }

    async fn load_assignments(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<RoleAssignment>, String> {
        let rows = sqlx::query_as::<
            _,
            (
                i64,
                String,
                Option<i64>,
                i64,
                String,
                i64,
                Option<String>,
                Option<String>,
            ),
        >(
            "SELECT a.id, a.app_id, a.group_id, a.role_id, a.source, CAST(a.is_primary AS SIGNED), \
                    s.scope_type, s.scope_id \
             FROM authorization_role_assignments a \
             LEFT JOIN authorization_role_assignment_scopes s ON s.assignment_id = a.id \
             WHERE a.business_id = ? AND a.status = 'active' \
               AND (a.user_id = ? OR a.group_id IN ( \
                 SELECT group_id FROM user_group_members \
                 WHERE business_id = ? AND user_id = ? \
               )) \
             ORDER BY a.id",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;

        let mut by_id: HashMap<i64, RoleAssignment> = HashMap::new();
        let mut order: Vec<i64> = Vec::new();
        for (assignment_id, app_id, group_id, role_id, source, is_primary, scope_type, scope_id) in
            rows
        {
            if !by_id.contains_key(&assignment_id) {
                order.push(assignment_id);
                by_id.insert(
                    assignment_id,
                    RoleAssignment {
                        app_id,
                        group_id,
                        role_ids: Vec::new(),
                        primary_role_id: None,
                        source: AssignmentSource::parse(&source),
                        scopes: Vec::new(),
                        active: true,
                    },
                );
            }
            let entry = by_id.get_mut(&assignment_id).expect("assignment inserted");
            if !entry.role_ids.contains(&role_id) {
                entry.role_ids.push(role_id);
            }
            if is_primary != 0 {
                entry.primary_role_id = Some(role_id);
            }
            if let (Some(scope_type), Some(scope_id)) = (scope_type, scope_id) {
                let scope = Scope {
                    scope_type,
                    id: scope_id,
                };
                if !entry.scopes.contains(&scope) {
                    entry.scopes.push(scope);
                }
            }
        }
        Ok(order
            .into_iter()
            .filter_map(|id| by_id.remove(&id))
            .collect())
    }
}

fn with_permissions(mut roles: Vec<Role>, rows: Vec<(i64, String)>) -> Vec<Role> {
    let mut by_role: HashMap<i64, Vec<String>> = HashMap::new();
    for (role_id, permission) in rows {
        by_role.entry(role_id).or_default().push(permission);
    }
    for role in &mut roles {
        role.permissions = by_role.remove(&role.id).unwrap_or_default();
    }
    roles
}

fn format_rfc3339(value: NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}
