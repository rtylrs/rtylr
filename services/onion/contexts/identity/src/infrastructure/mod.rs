use std::collections::HashMap;

use chrono::{NaiveDateTime, Utc};
use onion_platform::authorization::{
    AssignmentSource, License, ProvisioningState, ProvisioningStatus, RequestBusiness, Role,
    RoleAssignment, Scope, Snapshot,
};
use onion_platform::email::same_address;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::types::Json;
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
mod batch;
mod oauth;

#[derive(Clone)]
pub struct IdentityRepository {
    pub(crate) pool: MySqlPool,
}

impl IdentityRepository {
    pub async fn account_by_email(&self, email: &str) -> sqlx::Result<Option<i64>> {
        let found: Option<(i64, String)> =
            sqlx::query_as("SELECT id, email FROM users WHERE email=? LIMIT 1")
                .bind(email)
                .fetch_optional(&self.pool)
                .await?;
        Ok(found
            .filter(|(_, stored)| same_address(stored, email))
            .map(|(id, _)| id))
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

    pub async fn get_provisioning_status(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<ProvisioningStatus>, String> {
        let row = sqlx::query(
            "SELECT provisioning.mode, provisioning.state, \
                    CAST(provisioning.email_verified AS SIGNED) AS email_verified, \
                    CAST(provisioning.password_change_required AS SIGNED) AS password_change_required, \
                    CAST((provisioning.mfa_required OR COALESCE(business.mfa_enforced, FALSE)) AS SIGNED) AS mfa_required, \
                    CAST(provisioning.mfa_enrolled AS SIGNED) AS mfa_enrolled, \
                    CAST(provisioning.recovery_available AS SIGNED) AS recovery_available, \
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
        provisioning_status(&row).map(Some)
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
    ) -> Result<Option<MemberSnapshot>, String> {
        if business_id <= 0 || user_id <= 0 {
            return Ok(None);
        }

        // One row holds the membership, business, plan and provisioning state; the
        // lists are read alongside it.
        let header = async {
            sqlx::query(
                "SELECT CAST(business.owner_id AS SIGNED) AS owner_id, \
                        CAST(business.is_active AS SIGNED) AS business_active, \
                        member.status AS member_status, \
                        COALESCE(member.member_type, 'member') AS member_type, \
                        CAST(COALESCE(member.authorization_version, 1) AS SIGNED) AS authorization_version, \
                        CAST(COALESCE(plan.apps, (SELECT apps FROM plans WHERE slug = 'free')) AS CHAR) AS plan_apps, \
                        provisioning.mode, provisioning.state, \
                        CAST(provisioning.email_verified AS SIGNED) AS email_verified, \
                        CAST(provisioning.password_change_required AS SIGNED) AS password_change_required, \
                        CAST((provisioning.mfa_required OR COALESCE(business.mfa_enforced, FALSE)) AS SIGNED) AS mfa_required, \
                        CAST(provisioning.mfa_enrolled AS SIGNED) AS mfa_enrolled, \
                        CAST(provisioning.recovery_available AS SIGNED) AS recovery_available, \
                        CAST(provisioning.last_mfa_verified_at AS DATETIME) AS last_mfa_verified_at \
                 FROM businesses AS business \
                 JOIN users AS account ON account.id = ? \
                 JOIN user_provisioning_states AS provisioning ON provisioning.user_id = account.id \
                 LEFT JOIN authorization_business_members AS member \
                   ON member.business_id = business.id AND member.user_id = account.id \
                 LEFT JOIN subscriptions AS subscription ON subscription.business_id = business.id \
                 LEFT JOIN plans AS plan ON plan.id = subscription.plan_id \
                 WHERE business.id = ? AND (business.owner_id = account.id OR member.id IS NOT NULL)",
            )
            .bind(user_id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())
        };
        let (row, roles, all_permissions, licenses, assignments) = tokio::try_join!(
            header,
            self.load_roles(business_id),
            self.load_permission_catalog(),
            self.load_licenses(business_id, user_id),
            self.load_assignments(business_id, user_id),
        )?;
        let Some(row) = row else {
            return Ok(None);
        };
        let provisioning = provisioning_status(&row)?;
        let business = RequestBusiness {
            id: business_id,
            owner_id: row.try_get("owner_id").map_err(|e| e.to_string())?,
            is_active: row
                .try_get::<Option<i64>, _>("business_active")
                .map_err(|e| e.to_string())?
                .map(|value| value != 0),
        };
        let is_owner = business.owner_id == user_id;
        let status: Option<String> = row.try_get("member_status").map_err(|e| e.to_string())?;
        let membership_active = is_owner || status.is_none_or(|status| status == "active");
        let member_type: String = row.try_get("member_type").map_err(|e| e.to_string())?;
        let authorization_version: i64 = row
            .try_get("authorization_version")
            .map_err(|e| e.to_string())?;
        let business_apps = row
            .try_get::<Option<String>, _>("plan_apps")
            .map_err(|e| e.to_string())?
            .and_then(|apps| serde_json::from_str::<Vec<String>>(&apps).ok())
            .unwrap_or_default();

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

        let snapshot = Snapshot {
            business_id,
            is_owner,
            is_admin,
            membership_active,
            subscribed_apps: apps,
            dash_permissions,
            licenses,
            assignments,
            roles,
            all_permissions,
            authorization_version,
        };
        Ok(Some(MemberSnapshot {
            snapshot,
            provisioning,
            business,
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
                Option<Json<Vec<String>>>,
            ),
        >(
            "SELECT id, app_id, role_key, display_name, description, CAST(level AS SIGNED), \
                    parent_role_id, CAST(is_archived AS SIGNED), CAST(is_system AS SIGNED), assignment_mode, \
                    (SELECT JSON_ARRAYAGG(granted.permission_key) FROM authorization_role_permissions granted \
                     WHERE granted.role_id = authorization_roles.id) \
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
                permissions: row.10.map(|granted| granted.0).unwrap_or_default(),
            })
            .collect())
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

    // The hints below keep MySQL from reading the whole business's rows. It misjudges
    // the group indexes because most rows have no group. Unlike FORCE INDEX, a hint
    // for an index that does not exist is ignored.
    async fn load_licenses(&self, business_id: i64, user_id: i64) -> Result<Vec<License>, String> {
        let mut rows = sqlx::query_as::<
            _,
            (
                i64,
                String,
                String,
                Option<i64>,
                Option<NaiveDateTime>,
                Option<NaiveDateTime>,
            ),
        >(
            "SELECT l.id, l.app_id, l.source, l.group_id, \
                    CAST(l.granted_at AS DATETIME), CAST(l.revoked_at AS DATETIME) \
             FROM authorization_license_assignments l \
             WHERE l.business_id = ? AND l.user_id = ? AND l.status = 'active' \
             UNION ALL \
             SELECT /*+ JOIN_ORDER(m, l) INDEX(l idx_auth_license_group) */ \
                    l.id, l.app_id, l.source, l.group_id, \
                    CAST(l.granted_at AS DATETIME), CAST(l.revoked_at AS DATETIME) \
             FROM user_group_members m \
             JOIN authorization_license_assignments l \
               ON l.business_id = m.business_id AND l.group_id = m.group_id AND l.status = 'active' \
             WHERE m.business_id = ? AND m.user_id = ?",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        // Group licences first, then the person's own, each by app.
        rows.sort_by(|left, right| {
            (left.3.is_none(), &left.1, left.0).cmp(&(right.3.is_none(), &right.1, right.0))
        });
        Ok(rows
            .into_iter()
            .map(
                |(_, app_id, source, group_id, granted_at, revoked_at)| License {
                    app_id,
                    source: AssignmentSource::parse(&source),
                    active: true,
                    group_id,
                    granted_at: granted_at
                        .map(format_rfc3339)
                        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string()),
                    revoked_at: revoked_at.map(format_rfc3339),
                },
            )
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
             FROM ( \
                 SELECT id FROM authorization_role_assignments \
                 WHERE business_id = ? AND user_id = ? AND status = 'active' \
                 UNION ALL \
                 SELECT /*+ JOIN_ORDER(m, g) INDEX(g idx_auth_role_assignment_group) */ g.id \
                 FROM user_group_members m \
                 JOIN authorization_role_assignments g \
                   ON g.business_id = m.business_id AND g.group_id = m.group_id AND g.status = 'active' \
                 WHERE m.business_id = ? AND m.user_id = ? \
             ) held \
             STRAIGHT_JOIN authorization_role_assignments a ON a.id = held.id \
             LEFT JOIN authorization_role_assignment_scopes s ON s.assignment_id = a.id \
             ORDER BY a.id, s.scope_type, s.scope_id",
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

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod invite_access_tests;
#[cfg(test)]
mod rate_grant_tests;
#[cfg(test)]
mod refund_grant_tests;

/// A user's access to one business with the state it was read alongside.
pub struct MemberSnapshot {
    pub snapshot: Snapshot,
    pub provisioning: ProvisioningStatus,
    pub business: RequestBusiness,
}

fn provisioning_status(row: &MySqlRow) -> Result<ProvisioningStatus, String> {
    let text = |name: &str| row.try_get::<String, _>(name).map_err(|e| e.to_string());
    let flag = |name: &str| {
        row.try_get::<i64, _>(name)
            .map(|value| value != 0)
            .map_err(|e| e.to_string())
    };
    let last_mfa_verified: Option<NaiveDateTime> = row
        .try_get("last_mfa_verified_at")
        .map_err(|e| e.to_string())?;
    let mfa_required = flag("mfa_required")?;
    let mfa_enrolled = flag("mfa_enrolled")?;
    let mfa_verified = !mfa_required
        || (mfa_enrolled
            && last_mfa_verified.is_some_and(|verified| {
                Utc::now().naive_utc().signed_duration_since(verified)
                    <= chrono::Duration::minutes(5)
            }));
    Ok(ProvisioningStatus {
        mode: text("mode")?,
        state: ProvisioningState::parse(&text("state")?),
        email_verified: flag("email_verified")?,
        password_change_required: flag("password_change_required")?,
        mfa_required,
        mfa_enrolled,
        mfa_verified,
        recovery_available: flag("recovery_available")?,
    })
}

fn format_rfc3339(value: NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[cfg(test)]
mod name_tests;
