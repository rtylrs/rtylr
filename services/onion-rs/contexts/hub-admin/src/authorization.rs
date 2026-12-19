use std::collections::HashMap;

use chrono::NaiveDateTime;
use onion_platform::authorization::{
    permissions_for_role, resolve, AssignmentSource, EffectiveAccess, License, Role,
    RoleAssignment, Scope, Snapshot,
};
use sqlx::mysql::MySqlPool;
use sqlx::Row;
use voxie_contracts::contracts::hub::user::v1::types as hub_user;

use crate::util::fmt_ts;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RoleGrant {
    pub app_id: String,
    pub role_id: i64,
    pub scopes: String,
}

impl RoleGrant {
    pub fn new(app_id: String, role_id: i64, scopes: String) -> Self {
        Self {
            app_id,
            role_id,
            scopes,
        }
    }
}

pub fn scope_signature(scopes: &[Scope]) -> String {
    let mut parts: Vec<String> = scopes
        .iter()
        .map(|scope| {
            format!(
                "{scope_type}={id}",
                scope_type = scope.scope_type,
                id = scope.id
            )
        })
        .collect();
    parts.sort();
    parts.join(",")
}

pub enum ScopeError {
    Invalid,
    Database(String),
}

pub fn is_tenant_app_id(app_id: &str) -> bool {
    matches!(
        app_id,
        "pos" | "erp" | "hr" | "crm" | "finance" | "flow" | "insights" | "menu" | "recruit"
    )
}

pub fn valid_app_id(app_id: &str) -> bool {
    app_id == "dash" || is_tenant_app_id(app_id)
}

pub async fn get_business_apps(pool: &MySqlPool, business_id: i64) -> Result<Vec<String>, String> {
    let subscribed = sqlx::query_scalar::<_, Option<String>>(
        "SELECT p.apps FROM subscriptions s JOIN plans p ON p.id = s.plan_id WHERE s.business_id = ?",
    )
    .bind(business_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?
    .flatten();
    let apps_json = match subscribed {
        Some(value) => Some(value),
        None => {
            sqlx::query_scalar::<_, Option<String>>("SELECT apps FROM plans WHERE slug = 'free'")
                .fetch_optional(pool)
                .await
                .map_err(|error| error.to_string())?
                .flatten()
        }
    };
    let Some(apps_json) = apps_json else {
        return Err("sql: no rows in result set".to_string());
    };
    Ok(serde_json::from_str::<Vec<String>>(&apps_json).unwrap_or_default())
}

pub async fn load_snapshot(
    pool: &MySqlPool,
    business_id: i64,
    user_id: i64,
    business_apps: &[String],
) -> Result<Option<Snapshot>, String> {
    if business_id <= 0 || user_id <= 0 {
        return Ok(None);
    }
    let row = sqlx::query(
        "SELECT CASE WHEN business.owner_id = ? THEN 'active' ELSE COALESCE(member.status, 'active') END, \
         COALESCE(member.member_type, 'member'), \
         CAST(COALESCE(member.authorization_version, 1) AS SIGNED), \
         CAST(business.owner_id = ? AS SIGNED) \
         FROM businesses AS business \
         LEFT JOIN authorization_business_members AS member \
           ON member.business_id = business.id AND member.user_id = ? \
         WHERE business.id = ? AND (business.owner_id = ? OR member.user_id = ?) \
         LIMIT 1",
    )
    .bind(user_id)
    .bind(user_id)
    .bind(user_id)
    .bind(business_id)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?;
    let Some(row) = row else {
        return Ok(None);
    };
    let status: String = row.try_get(0).map_err(|e| e.to_string())?;
    let member_type: String = row.try_get(1).map_err(|e| e.to_string())?;
    let authorization_version: i64 = row.try_get(2).map_err(|e| e.to_string())?;
    let is_owner = row.try_get::<i64, _>(3).map_err(|e| e.to_string())? != 0;

    let roles = load_roles(pool, business_id).await?;
    let roles = load_role_permissions(pool, business_id, roles).await?;
    let is_admin = member_type == "admin";
    let all_permissions = load_permission_catalog(pool).await?;
    let licenses = load_licenses(pool, business_id, user_id).await?;
    let assignments = load_assignments(pool, business_id, user_id).await?;

    let mut dash_permissions: Vec<String> = Vec::new();
    for assignment in &assignments {
        if assignment.app_id != "dash" || !assignment.active {
            continue;
        }
        for role_id in &assignment.role_ids {
            for permission in permissions_for_role(*role_id, &roles) {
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

async fn load_roles(pool: &MySqlPool, business_id: i64) -> Result<Vec<Role>, String> {
    let rows = sqlx::query(
        "SELECT id, app_id, role_key, display_name, description, CAST(level AS SIGNED), \
                parent_role_id, CAST(is_archived AS SIGNED), CAST(is_system AS SIGNED), assignment_mode \
         FROM authorization_roles \
         WHERE business_id IN (0, ?) AND lifecycle = 'active' \
         ORDER BY business_id, app_id, level, id",
    )
    .bind(business_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    let mut roles = Vec::with_capacity(rows.len());
    for row in rows {
        let app_id: String = row.try_get(1).map_err(|e| e.to_string())?;
        roles.push(Role {
            id: row.try_get(0).map_err(|e| e.to_string())?,
            app_id: if app_id.is_empty() || app_id == "dash" {
                None
            } else {
                Some(app_id)
            },
            key: row.try_get(2).map_err(|e| e.to_string())?,
            display_name: row.try_get(3).map_err(|e| e.to_string())?,
            description: row
                .try_get::<Option<String>, _>(4)
                .map_err(|e| e.to_string())?
                .unwrap_or_default(),
            level: row.try_get::<i64, _>(5).map_err(|e| e.to_string())? as i32,
            parent_role_id: row.try_get(6).map_err(|e| e.to_string())?,
            is_archived: row.try_get::<i64, _>(7).map_err(|e| e.to_string())? != 0,
            is_system: row.try_get::<i64, _>(8).map_err(|e| e.to_string())? != 0,
            assignment_mode: row.try_get(9).map_err(|e| e.to_string())?,
            permissions: Vec::new(),
        });
    }
    Ok(roles)
}

async fn load_role_permissions(
    pool: &MySqlPool,
    business_id: i64,
    mut roles: Vec<Role>,
) -> Result<Vec<Role>, String> {
    let rows = sqlx::query_as::<_, (i64, String)>(
        "SELECT rp.role_id, rp.permission_key \
         FROM authorization_role_permissions rp \
         JOIN authorization_roles r ON r.id = rp.role_id \
         WHERE r.business_id IN (0, ?) AND r.lifecycle = 'active'",
    )
    .bind(business_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    let mut by_role: HashMap<i64, Vec<String>> = HashMap::new();
    for (role_id, permission) in rows {
        by_role.entry(role_id).or_default().push(permission);
    }
    for role in &mut roles {
        role.permissions = by_role.remove(&role.id).unwrap_or_default();
    }
    Ok(roles)
}

async fn load_permission_catalog(pool: &MySqlPool) -> Result<Vec<String>, String> {
    sqlx::query_scalar::<_, String>(
        "SELECT permission_key FROM authorization_permission_catalog ORDER BY permission_key",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())
}

async fn load_licenses(
    pool: &MySqlPool,
    business_id: i64,
    user_id: i64,
) -> Result<Vec<License>, String> {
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
             SELECT group_id FROM user_group_members WHERE business_id = ? AND user_id = ? \
           ))",
    )
    .bind(business_id)
    .bind(user_id)
    .bind(business_id)
    .bind(user_id)
    .fetch_all(pool)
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
                .map(fmt_ts)
                .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string()),
            revoked_at: row.5.map(fmt_ts),
        })
        .collect())
}

async fn load_assignments(
    pool: &MySqlPool,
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
             SELECT group_id FROM user_group_members WHERE business_id = ? AND user_id = ? \
           )) \
         ORDER BY a.id",
    )
    .bind(business_id)
    .bind(user_id)
    .bind(business_id)
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;

    let mut by_id: HashMap<i64, RoleAssignment> = HashMap::new();
    let mut order: Vec<i64> = Vec::new();
    for (assignment_id, app_id, group_id, role_id, source, is_primary, scope_type, scope_id) in rows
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

pub async fn get_effective_access_for_profile(
    pool: &MySqlPool,
    business_id: i64,
    user_id: i64,
) -> Result<EffectiveAccess, String> {
    let user_exists = sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?;
    if user_exists.is_none() {
        return Err("user not found".to_string());
    }
    let business = sqlx::query_scalar::<_, i64>("SELECT id FROM businesses WHERE id = ?")
        .bind(business_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?;
    if business.is_none() {
        return Err("business not found".to_string());
    }
    let business_apps = get_business_apps(pool, business_id).await?;
    let _ =
        sqlx::query_scalar::<_, i64>("SELECT s.id FROM subscriptions s WHERE s.business_id = ?")
            .bind(business_id)
            .fetch_optional(pool)
            .await
            .map_err(|error| error.to_string())?;
    let snapshot = load_snapshot(pool, business_id, user_id, &business_apps)
        .await?
        .ok_or_else(|| "forbidden".to_string())?;
    let provisioning = sqlx::query_scalar::<_, String>(
        "SELECT state FROM user_provisioning_states WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?;
    if provisioning.as_deref() != Some("active") {
        return Err("forbidden".to_string());
    }
    Ok(resolve(snapshot))
}

pub async fn get_role_grant(
    pool: &MySqlPool,
    business_id: i64,
    role_id: i64,
) -> Result<(String, Vec<String>), String> {
    let app_id = sqlx::query_scalar::<_, String>(
        "SELECT app_id FROM authorization_roles \
         WHERE id = ? AND business_id IN (0, ?) \
           AND lifecycle = 'active' AND is_archived = FALSE LIMIT 1",
    )
    .bind(role_id)
    .bind(business_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?;
    let Some(app_id) = app_id else {
        return Err("sql: no rows in result set".to_string());
    };
    let permissions = sqlx::query_scalar::<_, String>(
        "SELECT permission_key FROM authorization_role_permissions WHERE role_id = ? ORDER BY permission_key",
    )
    .bind(role_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok((app_id, permissions))
}

pub fn can_delegate_permissions(
    access: Option<&EffectiveAccess>,
    app_id: &str,
    permissions: &[String],
) -> bool {
    let Some(access) = access else {
        return false;
    };
    if access.is_owner || access.is_admin {
        return true;
    }
    let granted: &[String] = if !app_id.is_empty() && app_id != "dash" {
        let Some(app) = access
            .apps
            .iter()
            .find(|app| app.app_id == app_id && app.has_access)
        else {
            return false;
        };
        &app.permissions
    } else {
        &access.dash_permissions
    };
    permissions
        .iter()
        .all(|permission| granted.iter().any(|existing| existing == permission))
}

pub async fn validate_assignment_scope(
    pool: &MySqlPool,
    business_id: i64,
    scope_type: &str,
    scope_id: &str,
) -> Result<(), ScopeError> {
    let id = scope_id
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0 && business_id > 0)
        .ok_or(ScopeError::Invalid)?;
    let query = match scope_type {
        "pos_location" => {
            "SELECT EXISTS(SELECT 1 FROM pos_locations WHERE business_id = ? AND id = ?)"
        }
        "flow_project" => {
            "SELECT EXISTS(SELECT 1 FROM flow_projects WHERE business_id = ? AND id = ?)"
        }
        _ => return Err(ScopeError::Invalid),
    };
    let exists = sqlx::query_scalar::<_, i64>(query)
        .bind(business_id)
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(|error| ScopeError::Database(error.to_string()))?;
    if exists == 0 {
        return Err(ScopeError::Invalid);
    }
    Ok(())
}

fn source_string(source: &AssignmentSource) -> String {
    match source {
        AssignmentSource::Explicit => "explicit".to_string(),
        AssignmentSource::Group => "group".to_string(),
        AssignmentSource::System => "system".to_string(),
        AssignmentSource::Other(other) => other.clone(),
    }
}

pub fn effective_access_to_proto(access: &EffectiveAccess) -> hub_user::EffectiveAccess {
    let licenses = access
        .licenses
        .iter()
        .map(|license| hub_user::LicenseAssignment {
            app_id: license.app_id.clone(),
            status: if license.active {
                "active".into()
            } else {
                "revoked".into()
            },
            assignment_source: source_string(&license.source),
            group_id: license.group_id.map(|id| id.to_string()),
            granted_at: license.granted_at.clone(),
            revoked_at: license.revoked_at.clone(),
        })
        .collect();
    let apps = access
        .apps
        .iter()
        .map(|app| {
            let mut keys: Vec<String> = app.permission_scopes.keys().cloned().collect();
            keys.sort();
            let permission_scopes = keys
                .into_iter()
                .map(|permission| hub_user::PermissionScopeGrant {
                    permission_key: permission.clone(),
                    scopes: app
                        .permission_scopes
                        .get(&permission)
                        .map(|scopes| {
                            scopes
                                .iter()
                                .map(|scope| hub_user::PermissionScope {
                                    scope_type: scope.scope_type.clone(),
                                    scope_id: scope.id.clone(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect();
            hub_user::EffectiveAppAccess {
                app_id: app.app_id.clone(),
                licensed: app.licensed,
                has_access: app.has_access,
                permissions: app.permissions.clone(),
                permission_scopes,
                sources: app.sources.iter().map(source_string).collect(),
            }
        })
        .collect();
    hub_user::EffectiveAccess {
        business_id: access.business_id.to_string(),
        dash_permissions: access.dash_permissions.clone(),
        subscribed_apps: access.subscribed_apps.clone(),
        licenses,
        apps,
        is_owner: access.is_owner,
        is_admin: access.is_admin,
        authorization_version: access.authorization_version,
    }
}

pub fn assignments_to_proto(
    assignments: &[RoleAssignment],
) -> Vec<hub_user::PermissionProfileAssignment> {
    assignments
        .iter()
        .map(|assignment| hub_user::PermissionProfileAssignment {
            app_id: assignment.app_id.clone(),
            permission_profile_ids: assignment
                .role_ids
                .iter()
                .map(ToString::to_string)
                .collect(),
            assignment_source: source_string(&assignment.source),
            status: if assignment.active {
                "active".into()
            } else {
                "revoked".into()
            },
            scopes: assignment
                .scopes
                .iter()
                .map(|scope| hub_user::PermissionScope {
                    scope_type: scope.scope_type.clone(),
                    scope_id: scope.id.clone(),
                })
                .collect(),
            group_id: assignment.group_id.map(|id| id.to_string()),
        })
        .collect()
}
