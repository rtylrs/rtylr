use std::collections::{HashMap, HashSet};

use chrono::NaiveDateTime;
use onion_platform::authorization::{
    permissions_for_role, resolve, AssignmentSource, EffectiveAccess, License, Role,
    RoleAssignment, Scope, Snapshot,
};
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row, Transaction};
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
        "SELECT CAST(p.apps AS CHAR) FROM subscriptions s JOIN plans p ON p.id = s.plan_id WHERE s.business_id = ?",
    )
    .bind(business_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?
    .flatten();
    let apps_json = match subscribed {
        Some(value) => Some(value),
        None => sqlx::query_scalar::<_, Option<String>>(
            "SELECT CAST(apps AS CHAR) FROM plans WHERE slug = 'free'",
        )
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?
        .flatten(),
    };
    let Some(apps_json) = apps_json else {
        return Err("sql: no rows in result set".to_string());
    };
    Ok(serde_json::from_str::<Vec<String>>(&apps_json).unwrap_or_default())
}

pub fn push_ids(query: &mut QueryBuilder<MySql>, ids: &[i64]) {
    query.push("(");
    let mut separated = query.separated(", ");
    for id in ids {
        separated.push_bind(*id);
    }
    query.push(")");
}

pub async fn load_snapshot(
    pool: &MySqlPool,
    business_id: i64,
    user_id: i64,
    business_apps: &[String],
) -> Result<Option<Snapshot>, String> {
    Ok(load_snapshots(pool, business_id, &[user_id], business_apps)
        .await?
        .remove(&user_id))
}

struct Membership {
    active: bool,
    is_owner: bool,
    is_admin: bool,
    authorization_version: i64,
}

/// Loads several people at once. Someone who is neither the owner nor a member
/// of the business is left out of the result.
pub async fn load_snapshots(
    pool: &MySqlPool,
    business_id: i64,
    user_ids: &[i64],
    business_apps: &[String],
) -> Result<HashMap<i64, Snapshot>, String> {
    let user_ids: Vec<i64> = user_ids.iter().copied().filter(|id| *id > 0).collect();
    if business_id <= 0 || user_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let memberships = load_memberships(pool, business_id, &user_ids).await?;
    if memberships.is_empty() {
        return Ok(HashMap::new());
    }
    let (roles, (all_permissions, mut licenses), mut assignments) = tokio::try_join!(
        async {
            let roles = load_roles(pool, business_id).await?;
            load_role_permissions(pool, business_id, roles).await
        },
        async {
            let catalog = load_permission_catalog(pool).await?;
            let licenses = load_licenses(pool, business_id, &user_ids).await?;
            Ok((catalog, licenses))
        },
        load_assignments(pool, business_id, &user_ids),
    )?;
    let roles_by_id: HashMap<i64, &Role> = roles.iter().map(|role| (role.id, role)).collect();

    Ok(memberships
        .into_iter()
        .map(|(user_id, membership)| {
            let snapshot = build_snapshot(
                business_id,
                membership,
                business_apps,
                licenses.remove(&user_id).unwrap_or_default(),
                assignments.remove(&user_id).unwrap_or_default(),
                &roles_by_id,
                &all_permissions,
            );
            (user_id, snapshot)
        })
        .collect())
}

fn build_snapshot(
    business_id: i64,
    membership: Membership,
    business_apps: &[String],
    licenses: Vec<License>,
    assignments: Vec<RoleAssignment>,
    roles_by_id: &HashMap<i64, &Role>,
    all_permissions: &[String],
) -> Snapshot {
    let assigned = assignments
        .iter()
        .flat_map(|assignment| assignment.role_ids.iter().copied())
        .collect();
    let roles = with_parents(assigned, roles_by_id);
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

    let inherits_plan = membership.is_owner || membership.is_admin;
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

    Snapshot {
        business_id,
        is_owner: membership.is_owner,
        is_admin: membership.is_admin,
        membership_active: membership.active,
        subscribed_apps: apps,
        dash_permissions,
        licenses,
        assignments,
        roles,
        all_permissions: all_permissions.to_vec(),
        authorization_version: membership.authorization_version,
    }
}

/// These roles and every role they inherit from, so a page of people does not copy
/// the whole role list for each person.
fn with_parents(mut pending: Vec<i64>, roles_by_id: &HashMap<i64, &Role>) -> Vec<Role> {
    let mut seen = HashSet::new();
    let mut roles = Vec::new();
    while let Some(role_id) = pending.pop() {
        if !seen.insert(role_id) {
            continue;
        }
        if let Some(role) = roles_by_id.get(&role_id) {
            pending.extend(role.parent_role_id);
            roles.push((*role).clone());
        }
    }
    roles
}

async fn load_memberships(
    pool: &MySqlPool,
    business_id: i64,
    user_ids: &[i64],
) -> Result<HashMap<i64, Membership>, String> {
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT business.owner_id, member.user_id, member.status, member.member_type, \
                CAST(member.authorization_version AS SIGNED) \
         FROM businesses AS business \
         LEFT JOIN authorization_business_members AS member \
           ON member.business_id = business.id AND member.user_id IN ",
    );
    push_ids(&mut query, user_ids);
    query.push(" WHERE business.id = ").push_bind(business_id);
    let rows = query
        .build_query_as::<(
            i64,
            Option<i64>,
            Option<String>,
            Option<String>,
            Option<i64>,
        )>()
        .fetch_all(pool)
        .await
        .map_err(|error| error.to_string())?;
    let mut memberships = HashMap::new();
    for (owner_id, user_id, status, member_type, authorization_version) in rows {
        if user_ids.contains(&owner_id) {
            memberships.entry(owner_id).or_insert(Membership {
                active: true,
                is_owner: true,
                is_admin: false,
                authorization_version: 1,
            });
        }
        if let Some(user_id) = user_id {
            let is_owner = user_id == owner_id;
            memberships.insert(
                user_id,
                Membership {
                    active: is_owner || status.as_deref() == Some("active"),
                    is_owner,
                    is_admin: member_type.as_deref() == Some("admin"),
                    authorization_version: authorization_version.unwrap_or(1),
                },
            );
        }
    }
    Ok(memberships)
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

/// The hints here and in `load_assignments` keep MySQL from reading the whole
/// business's rows. It misjudges the group indexes because most rows have no group.
async fn load_licenses(
    pool: &MySqlPool,
    business_id: i64,
    user_ids: &[i64],
) -> Result<HashMap<i64, Vec<License>>, String> {
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT l.id, l.user_id, l.app_id, l.source, l.status, l.group_id, \
                CAST(l.granted_at AS DATETIME) AS granted_at, CAST(l.revoked_at AS DATETIME) AS revoked_at \
         FROM authorization_license_assignments l \
         WHERE l.status = 'active' AND l.business_id = ",
    );
    query.push_bind(business_id).push(" AND l.user_id IN ");
    push_ids(&mut query, user_ids);
    query
        .push(
            " UNION ALL \
             SELECT /*+ JOIN_ORDER(gm, l) INDEX(l idx_auth_license_group) */ \
                    l.id, gm.user_id, l.app_id, l.source, l.status, l.group_id, \
                    CAST(l.granted_at AS DATETIME), CAST(l.revoked_at AS DATETIME) \
             FROM user_group_members gm \
             JOIN authorization_license_assignments l \
               ON l.business_id = gm.business_id AND l.group_id = gm.group_id AND l.status = 'active' \
             WHERE gm.business_id = ",
        )
        .push_bind(business_id)
        .push(" AND gm.user_id IN ");
    push_ids(&mut query, user_ids);
    let mut rows = query
        .build_query_as::<(
            i64,
            i64,
            String,
            String,
            String,
            Option<i64>,
            Option<NaiveDateTime>,
            Option<NaiveDateTime>,
        )>()
        .fetch_all(pool)
        .await
        .map_err(|error| error.to_string())?;
    // Group licences first, then the person's own, each by app.
    rows.sort_by(|left, right| {
        (left.5.is_none(), &left.2, left.0).cmp(&(right.5.is_none(), &right.2, right.0))
    });
    let mut licenses: HashMap<i64, Vec<License>> = HashMap::new();
    for (_, user_id, app_id, source, status, group_id, granted_at, revoked_at) in rows {
        licenses.entry(user_id).or_default().push(License {
            app_id,
            source: AssignmentSource::parse(&source),
            active: status == "active",
            group_id,
            granted_at: granted_at
                .map(fmt_ts)
                .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string()),
            revoked_at: revoked_at.map(fmt_ts),
        });
    }
    Ok(licenses)
}

async fn load_assignments(
    pool: &MySqlPool,
    business_id: i64,
    user_ids: &[i64],
) -> Result<HashMap<i64, Vec<RoleAssignment>>, String> {
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT a.id AS assignment_id, a.user_id AS member_id, a.app_id, a.group_id, a.role_id, a.source, \
                CAST(a.is_primary AS SIGNED), s.scope_type AS scope_type, s.scope_id AS scope_id \
         FROM authorization_role_assignments a \
         LEFT JOIN authorization_role_assignment_scopes s ON s.assignment_id = a.id \
         WHERE a.status = 'active' AND a.business_id = ",
    );
    query.push_bind(business_id).push(" AND a.user_id IN ");
    push_ids(&mut query, user_ids);
    query
        .push(
            " UNION ALL \
             SELECT /*+ JOIN_ORDER(gm, a) INDEX(a idx_auth_role_assignment_group) */ \
                    a.id, gm.user_id, a.app_id, a.group_id, a.role_id, a.source, \
                    CAST(a.is_primary AS SIGNED), s.scope_type, s.scope_id \
             FROM user_group_members gm \
             JOIN authorization_role_assignments a \
               ON a.business_id = gm.business_id AND a.group_id = gm.group_id AND a.status = 'active' \
             LEFT JOIN authorization_role_assignment_scopes s ON s.assignment_id = a.id \
             WHERE gm.business_id = ",
        )
        .push_bind(business_id)
        .push(" AND gm.user_id IN ");
    push_ids(&mut query, user_ids);
    query.push(" ORDER BY assignment_id, scope_type, scope_id");
    let rows = query
        .build_query_as::<(
            i64,
            i64,
            String,
            Option<i64>,
            i64,
            String,
            i64,
            Option<String>,
            Option<String>,
        )>()
        .fetch_all(pool)
        .await
        .map_err(|error| error.to_string())?;

    let mut assignments: HashMap<i64, Vec<(i64, RoleAssignment)>> = HashMap::new();
    for (id, user_id, app_id, group_id, role_id, source, is_primary, scope_type, scope_id) in rows {
        let held = assignments.entry(user_id).or_default();
        if held.last().map(|(last, _)| *last) != Some(id) {
            held.push((
                id,
                RoleAssignment {
                    app_id,
                    group_id,
                    role_ids: vec![role_id],
                    primary_role_id: (is_primary != 0).then_some(role_id),
                    source: AssignmentSource::parse(&source),
                    scopes: Vec::new(),
                    active: true,
                },
            ));
        }
        if let (Some(scope_type), Some(scope_id), Some((_, assignment))) =
            (scope_type, scope_id, held.last_mut())
        {
            assignment.scopes.push(Scope {
                scope_type,
                id: scope_id,
            });
        }
    }
    Ok(assignments
        .into_iter()
        .map(|(user_id, held)| {
            let held = held.into_iter().map(|(_, assignment)| assignment).collect();
            (user_id, held)
        })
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

/// App and rights of each usable role, with the rights of its parents. Unknown,
/// archived and other businesses' roles are left out.
pub async fn get_role_grants(
    pool: &MySqlPool,
    business_id: i64,
    role_ids: &[i64],
) -> Result<HashMap<i64, (String, Vec<String>)>, String> {
    if role_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let roles = load_roles(pool, business_id).await?;
    let roles = load_role_permissions(pool, business_id, roles).await?;
    let roles_by_id: HashMap<i64, &Role> = roles.iter().map(|role| (role.id, role)).collect();
    Ok(role_ids
        .iter()
        .filter_map(|role_id| {
            let role = roles_by_id.get(role_id).filter(|role| !role.is_archived)?;
            let app_id = role.app_id.clone().unwrap_or_else(|| "dash".to_string());
            let line = with_parents(vec![*role_id], &roles_by_id);
            Some((*role_id, (app_id, permissions_for_role(*role_id, &line))))
        })
        .collect())
}

/// Whether someone holds these rights and may pass them on for `scopes`, written as
/// [`scope_signature`] does and empty for the whole business. A right they hold for
/// some places only can be passed on for those places only.
pub fn can_delegate_permissions(
    access: Option<&EffectiveAccess>,
    app_id: &str,
    permissions: &[String],
    scopes: &str,
) -> bool {
    let Some(access) = access else {
        return false;
    };
    if access.is_owner || access.is_admin {
        return true;
    }
    if app_id.is_empty() || app_id == "dash" {
        return permissions
            .iter()
            .all(|permission| access.dash_permissions.contains(permission));
    }
    let Some(app) = access
        .apps
        .iter()
        .find(|app| app.app_id == app_id && app.has_access)
    else {
        return false;
    };
    permissions.iter().all(|permission| {
        app.permissions.contains(permission)
            && app
                .permission_scopes
                .get(permission)
                .is_none_or(|held| scopes_within(held, scopes))
    })
}

fn scopes_within(held: &[Scope], scopes: &str) -> bool {
    held.is_empty()
        || scopes.split(',').all(|scope| {
            held.iter()
                .any(|held| scope_signature(std::slice::from_ref(held)) == scope)
        })
}

/// The given scopes that point at a record of this business.
pub async fn existing_scopes(
    tx: &mut Transaction<'_, MySql>,
    business_id: i64,
    scopes: &[(&str, &str)],
) -> Result<HashSet<(String, i64)>, String> {
    let mut existing = HashSet::new();
    for (scope_type, table) in [
        ("pos_location", "pos_locations"),
        ("flow_project", "flow_projects"),
    ] {
        let ids: Vec<i64> = scopes
            .iter()
            .filter(|(kind, _)| *kind == scope_type)
            .filter_map(|(_, id)| id.parse::<i64>().ok())
            .filter(|id| *id > 0)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if ids.is_empty() || business_id <= 0 {
            continue;
        }
        let mut query =
            QueryBuilder::<MySql>::new(format!("SELECT id FROM {table} WHERE business_id = "));
        query.push_bind(business_id).push(" AND id IN ");
        push_ids(&mut query, &ids);
        let found = query
            .build_query_scalar::<i64>()
            .fetch_all(&mut **tx)
            .await
            .map_err(|error| error.to_string())?;
        existing.extend(found.into_iter().map(|id| (scope_type.to_string(), id)));
    }
    Ok(existing)
}

pub fn scope_exists(existing: &HashSet<(String, i64)>, scope_type: &str, scope_id: &str) -> bool {
    scope_id
        .parse::<i64>()
        .is_ok_and(|id| existing.contains(&(scope_type.to_string(), id)))
}

pub async fn insert_scopes(
    tx: &mut Transaction<'_, MySql>,
    scopes: &[(i64, &str, &str)],
) -> Result<(), String> {
    if scopes.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO authorization_role_assignment_scopes (assignment_id, scope_type, scope_id) ",
    );
    query.push_values(scopes, |mut row, (assignment_id, scope_type, scope_id)| {
        row.push_bind(*assignment_id)
            .push_bind(scope_type.to_string())
            .push_bind(scope_id.to_string());
    });
    query
        .build()
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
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
