use std::collections::{HashMap, HashSet};

use sqlx::mysql::MySqlPool;
use sqlx::{MySql, MySqlConnection, QueryBuilder, Row, Transaction};

use crate::authorization::{existing_scopes, insert_scopes, push_ids, scope_exists};
use crate::permission::domain::{
    AssignRoleInput, AssignmentFilter, AuditEvent, AuditFilter, AuditPage, CreateRoleInput,
    PermissionEntry, PermissionError, PermissionImpact, Role, RoleAssignment, RoleAssignmentPage,
    RoleFilter, RolePage, UpdateRoleInput,
};

const ROLE_WITH_PEOPLE_SQL: &str = "SELECT r.id, r.business_id, r.app_id, r.role_key, r.display_name, \
    r.description, CAST(r.scope_rules AS CHAR), CAST(r.level AS SIGNED), r.parent_role_id, \
    CAST(r.is_system AS SIGNED), CAST(r.is_archived AS SIGNED), r.lifecycle, CAST(r.version AS SIGNED), \
    CAST(r.created_at AS DATETIME) AS created_at, CAST(r.updated_at AS DATETIME) AS updated_at, \
    COUNT(DISTINCT COALESCE(a.user_id, gm.user_id)) \
    FROM authorization_roles r \
    LEFT JOIN authorization_role_assignments a \
      ON a.role_id = r.id AND a.business_id = ? AND a.status = 'active' \
    LEFT JOIN user_group_members gm \
      ON gm.group_id = a.group_id AND gm.business_id = a.business_id";

fn role_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Role, PermissionError> {
    let scope_rules: Option<String> = row.get(6);
    let scope_rules_vec = match scope_rules {
        Some(raw) if !raw.is_empty() => {
            if raw.trim() == "null" {
                Vec::new()
            } else {
                serde_json::from_str::<Vec<String>>(&raw)
                    .map_err(|_| PermissionError::Other("invalid scope rules json".into()))?
            }
        }
        _ => Vec::new(),
    };
    Ok(Role {
        id: row.get(0),
        business_id: row.get(1),
        app_id: row.get(2),
        role_key: row.get(3),
        name: row.get(4),
        description: row.get::<Option<String>, _>(5).unwrap_or_default(),
        scope_rules: scope_rules_vec,
        level: row.get::<i64, _>(7) as i32,
        parent_role_id: row.get(8),
        is_system: row.get::<i64, _>(9) != 0,
        is_archived: row.get::<i64, _>(10) != 0,
        lifecycle: row.get(11),
        version: row.get::<i64, _>(12),
        created_at: row.get(13),
        updated_at: row.get(14),
        member_count: row.get::<i64, _>(15) as i32,
        permissions: None,
        owner_id: 0,
    })
}

fn normalized_page(page: i64, page_size: i64) -> (i64, i64) {
    let mut page = page;
    let mut page_size = page_size;
    if page < 1 {
        page = 1;
    }
    if page_size < 1 {
        page_size = 50;
    }
    if page_size > 100 {
        page_size = 100;
    }
    (page, page_size)
}

fn nullable_string(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

async fn validate_permissions(
    connection: &mut MySqlConnection,
    app_id: &str,
    permissions: &[String],
) -> Result<(), PermissionError> {
    if permissions.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT permission_key, app_id FROM authorization_permission_catalog WHERE permission_key IN (",
    );
    let mut separated = query.separated(", ");
    for permission in permissions {
        separated.push_bind(permission);
    }
    query.push(")");
    let catalog: HashMap<String, String> = query
        .build_query_as::<(String, String)>()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?
        .into_iter()
        .collect();
    for permission in permissions {
        let catalog_app = match catalog.get(permission) {
            Some(app) => Some(app.clone()),
            // The column's collation can match a key that is spelled differently.
            None => sqlx::query_scalar::<_, String>(
                "SELECT app_id FROM authorization_permission_catalog WHERE permission_key = ? LIMIT 1",
            )
            .bind(permission)
            .fetch_optional(&mut *connection)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?,
        };
        if catalog_app.as_deref() != Some(app_id) {
            return Err(PermissionError::InvalidPermission);
        }
    }
    Ok(())
}

async fn validate_parent_role(
    tx: &mut Transaction<'_, MySql>,
    business_id: i64,
    app_id: &str,
    role_id: Option<i64>,
    parent_role_id: Option<i64>,
) -> Result<(), PermissionError> {
    let Some(parent_role_id) = parent_role_id else {
        return Ok(());
    };
    let found = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM authorization_roles WHERE id = ? AND business_id IN (0, ?) \
         AND app_id = ? AND lifecycle = 'active' AND is_archived = FALSE LIMIT 1",
    )
    .bind(parent_role_id)
    .bind(business_id)
    .bind(app_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| PermissionError::from(error.to_string()))?;
    if found.is_none() {
        return Err(PermissionError::RoleNotFound);
    }
    let Some(role_id) = role_id else {
        return Ok(());
    };
    let mut seen = HashSet::new();
    let mut above = Some(parent_role_id);
    while let Some(id) = above.filter(|id| seen.insert(*id)) {
        if id == role_id {
            return Err(PermissionError::ParentCircle);
        }
        above = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT parent_role_id FROM authorization_roles WHERE id = ? AND business_id IN (0, ?)",
        )
        .bind(id)
        .bind(business_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?
        .flatten();
    }
    Ok(())
}

async fn next_role_key(
    tx: &mut Transaction<'_, MySql>,
    business_id: i64,
    app_id: &str,
    requested: &str,
    name: &str,
) -> Result<String, PermissionError> {
    static PATTERN: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"[^a-z0-9]+").unwrap());
    let mut base = requested.to_string();
    if base.is_empty() {
        base = format!(
            "custom.{}",
            PATTERN.replace_all(&name.trim().to_lowercase(), "-")
        );
    }
    if !base.starts_with("custom.") {
        base = format!("custom.{base}");
    }
    base = PATTERN.replace_all(&base.to_lowercase(), "-").into_owned();
    base = base.trim_matches('-').to_string();
    if base == "custom" || base.len() > 96 {
        return Err(PermissionError::Other("invalid role key".into()));
    }
    for suffix in 1..=1000 {
        let candidate = if suffix > 1 {
            format!("{base}-{suffix}")
        } else {
            base.clone()
        };
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM authorization_roles WHERE business_id = ? AND app_id = ? AND role_key = ?",
        )
        .bind(business_id)
        .bind(app_id)
        .bind(&candidate)
        .fetch_one(&mut **tx)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?;
        if count == 0 {
            return Ok(candidate);
        }
    }
    Err(PermissionError::Other("could not allocate role key".into()))
}

async fn replace_role_permissions(
    tx: &mut Transaction<'_, MySql>,
    role_id: i64,
    permissions: &[String],
) -> Result<(), PermissionError> {
    sqlx::query("DELETE FROM authorization_role_permissions WHERE role_id = ?")
        .bind(role_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?;
    insert_role_permissions(tx, role_id, permissions).await
}

async fn insert_role_permissions(
    tx: &mut Transaction<'_, MySql>,
    role_id: i64,
    permissions: &[String],
) -> Result<(), PermissionError> {
    if permissions.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO authorization_role_permissions (role_id, permission_key) ",
    );
    query.push_values(permissions, |mut row, permission| {
        row.push_bind(role_id).push_bind(permission.clone());
    });
    query
        .build()
        .execute(&mut **tx)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?;
    Ok(())
}

async fn insert_audit_event(
    tx: &mut Transaction<'_, MySql>,
    business_id: i64,
    actor_id: i64,
    action: &str,
    app_id: &str,
    role_id: Option<i64>,
    target_user_id: Option<i64>,
    target_group_id: Option<i64>,
    before_json: &str,
    after_json: &str,
    reason: &str,
) -> Result<(), PermissionError> {
    let actor = (actor_id > 0).then_some(actor_id);
    sqlx::query(
        "INSERT INTO authorization_audit_events \
           (business_id, actor_user_id, target_user_id, target_group_id, action, app_id, role_id, \
            before_json, after_json, reason, source_client) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'dash')",
    )
    .bind(business_id)
    .bind(actor)
    .bind(target_user_id)
    .bind(target_group_id)
    .bind(action)
    .bind(app_id)
    .bind(role_id)
    .bind(nullable_string(before_json))
    .bind(nullable_string(after_json))
    .bind(nullable_string(reason))
    .execute(&mut **tx)
    .await
    .map_err(|error| PermissionError::from(error.to_string()))?;
    Ok(())
}

#[derive(serde::Serialize)]
struct RoleAuditRecord<'a> {
    id: i64,
    owner_id: i64,
    business_id: i64,
    name: &'a str,
    description: &'a str,
    app_id: &'a str,
    role_key: &'a str,
    level: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_role_id: Option<i64>,
    scope_rules: &'a [String],
    permissions: Option<&'a Vec<String>>,
    is_system: bool,
    is_archived: bool,
    lifecycle: &'a str,
    version: i64,
    member_count: i32,
    created_at: String,
    updated_at: String,
}

fn role_audit_json(role: &Role) -> String {
    serde_json::to_string(&RoleAuditRecord {
        id: role.id,
        owner_id: role.owner_id,
        business_id: role.business_id,
        name: &role.name,
        description: &role.description,
        app_id: &role.app_id,
        role_key: &role.role_key,
        level: role.level,
        parent_role_id: role.parent_role_id,
        scope_rules: &role.scope_rules,
        permissions: role.permissions.as_ref(),
        is_system: role.is_system,
        is_archived: role.is_archived,
        lifecycle: &role.lifecycle,
        version: role.version,
        member_count: role.member_count,
        created_at: crate::util::fmt_ts_zero(role.created_at),
        updated_at: crate::util::fmt_ts_zero(role.updated_at),
    })
    .unwrap_or_else(|_| "null".into())
}

#[derive(serde::Serialize)]
struct CreateRoleAudit<'a> {
    name: &'a str,
    description: &'a str,
    app_id: &'a str,
    role_key: &'a str,
    level: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_role_id: Option<i64>,
    scope_rules: &'a [String],
    permissions: &'a [String],
}

fn create_role_input_audit_json(input: &CreateRoleInput) -> String {
    serde_json::to_string(&CreateRoleAudit {
        name: &input.name,
        description: &input.description,
        app_id: &input.app_id,
        role_key: &input.role_key,
        level: input.level,
        parent_role_id: input.parent_role_id,
        scope_rules: &input.scope_rules,
        permissions: &input.permissions,
    })
    .unwrap_or_else(|_| "null".into())
}

#[derive(serde::Serialize)]
struct UpdateRoleAudit<'a> {
    id: i64,
    name: &'a str,
    description: &'a str,
    app_id: &'a str,
    level: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_role_id: Option<i64>,
    scope_rules: &'a [String],
    permissions: &'a [String],
}

fn update_role_input_audit_json(input: &UpdateRoleInput) -> String {
    serde_json::to_string(&UpdateRoleAudit {
        id: input.id,
        name: &input.name,
        description: &input.description,
        app_id: &input.app_id,
        level: input.level,
        parent_role_id: input.parent_role_id,
        scope_rules: &input.scope_rules,
        permissions: &input.permissions,
    })
    .unwrap_or_else(|_| "null".into())
}

#[derive(serde::Serialize)]
struct AssignRoleAudit<'a> {
    #[serde(rename = "RoleID")]
    role_id: i64,
    #[serde(rename = "AppID")]
    app_id: &'a str,
    #[serde(rename = "UserID")]
    user_id: Option<i64>,
    #[serde(rename = "GroupID")]
    group_id: Option<i64>,
    #[serde(rename = "IsPrimary")]
    is_primary: bool,
    #[serde(rename = "Scopes")]
    scopes: &'a [String],
}

async fn load_role_permissions(
    pool: &MySqlPool,
    role_ids: &[i64],
) -> Result<HashMap<i64, Vec<String>>, PermissionError> {
    if role_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT role_id, permission_key FROM authorization_role_permissions WHERE role_id IN ",
    );
    push_ids(&mut query, role_ids);
    query.push(" ORDER BY role_id, permission_key");
    let mut permissions: HashMap<i64, Vec<String>> = HashMap::new();
    for (role_id, permission) in query
        .build_query_as::<(i64, String)>()
        .fetch_all(pool)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?
    {
        permissions.entry(role_id).or_default().push(permission);
    }
    Ok(permissions)
}

async fn load_assignment_scopes(
    pool: &MySqlPool,
    assignment_ids: &[i64],
) -> Result<HashMap<i64, Vec<String>>, PermissionError> {
    if assignment_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT assignment_id, scope_type, scope_id FROM authorization_role_assignment_scopes \
         WHERE assignment_id IN ",
    );
    push_ids(&mut query, assignment_ids);
    query.push(" ORDER BY assignment_id, scope_type, scope_id");
    let mut scopes: HashMap<i64, Vec<String>> = HashMap::new();
    for (assignment_id, scope_type, scope_id) in query
        .build_query_as::<(i64, String, String)>()
        .fetch_all(pool)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?
    {
        scopes
            .entry(assignment_id)
            .or_default()
            .push(format!("{scope_type}:{scope_id}"));
    }
    Ok(scopes)
}

async fn insert_assignment_scopes(
    tx: &mut Transaction<'_, MySql>,
    business_id: i64,
    assignment_id: i64,
    scopes: &[String],
) -> Result<(), PermissionError> {
    let requested: Vec<(&str, &str)> = scopes
        .iter()
        .filter_map(|scope| scope.split_once(':'))
        .collect();
    let existing = existing_scopes(tx, business_id, &requested)
        .await
        .map_err(PermissionError::from)?;
    let mut rows = Vec::with_capacity(scopes.len());
    for scope in scopes {
        let Some((scope_type, scope_id)) = scope
            .split_once(':')
            .filter(|(scope_type, scope_id)| !scope_type.is_empty() && !scope_id.is_empty())
        else {
            return Err(PermissionError::Other(
                "scope must be formatted as type:id".into(),
            ));
        };
        if !scope_exists(&existing, scope_type, scope_id) {
            return Err(PermissionError::InvalidScope);
        }
        rows.push((assignment_id, scope_type, scope_id));
    }
    insert_scopes(tx, &rows)
        .await
        .map_err(PermissionError::from)
}

#[derive(Clone)]
pub struct PermissionRepository {
    pub pool: MySqlPool,
}

impl PermissionRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn list_permission_catalog(&self) -> Result<Vec<PermissionEntry>, PermissionError> {
        let rows = sqlx::query(
            "SELECT permission_key, app_id, action, CAST(is_sensitive AS SIGNED), CAST(is_high_risk AS SIGNED) \
             FROM authorization_permission_catalog ORDER BY app_id, permission_key",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let key: String = row.get(0);
                let parts: Vec<&str> = key.split(':').collect();
                let resource = if parts.len() > 2 {
                    parts[1..parts.len() - 1].join(":")
                } else {
                    String::new()
                };
                PermissionEntry {
                    key,
                    app_id: row.get(1),
                    resource,
                    action: row.get(2),
                    is_sensitive: row.get::<i64, _>(3) != 0,
                    is_high_risk: row.get::<i64, _>(4) != 0,
                }
            })
            .collect())
    }

    pub async fn list_normalized(
        &self,
        business_id: i64,
        filter: RoleFilter,
    ) -> Result<RolePage, PermissionError> {
        if business_id <= 0 {
            return Err(PermissionError::RoleNotFound);
        }
        let (page, page_size) = normalized_page(filter.page, filter.page_size);
        let offset = (page - 1) * page_size;
        let total = if filter.app_id.is_empty() {
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM authorization_roles \
                 WHERE business_id IN (0, ?) AND lifecycle = 'active' AND is_archived = FALSE",
            )
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?
        } else {
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM authorization_roles \
                 WHERE business_id IN (0, ?) AND app_id = ? \
                   AND lifecycle = 'active' AND is_archived = FALSE",
            )
            .bind(business_id)
            .bind(&filter.app_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?
        };
        let mut query = format!(
            "{ROLE_WITH_PEOPLE_SQL} \
             WHERE r.business_id IN (0, ?) \
               AND r.lifecycle = 'active' AND r.is_archived = FALSE"
        );
        if !filter.app_id.is_empty() {
            query.push_str(" AND r.app_id = ?");
        }
        query.push_str(" GROUP BY r.id ORDER BY r.updated_at DESC, r.id DESC LIMIT ? OFFSET ?");
        let mut builder = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(business_id);
        if !filter.app_id.is_empty() {
            builder = builder.bind(&filter.app_id);
        }
        builder = builder.bind(page_size).bind(offset);
        let rows = builder
            .fetch_all(&self.pool)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let mut roles = Vec::with_capacity(rows.len());
        for row in rows {
            roles.push(role_from_row(&row)?);
        }
        let role_ids: Vec<i64> = roles.iter().map(|role| role.id).collect();
        let mut permissions = load_role_permissions(&self.pool, &role_ids).await?;
        for role in &mut roles {
            role.permissions = Some(permissions.remove(&role.id).unwrap_or_default());
        }
        Ok(RolePage {
            roles,
            page,
            page_size,
            total,
        })
    }

    pub async fn get_normalized(
        &self,
        business_id: i64,
        role_id: i64,
    ) -> Result<Role, PermissionError> {
        let query = format!(
            "{ROLE_WITH_PEOPLE_SQL} WHERE r.id = ? AND r.business_id IN (0, ?) GROUP BY r.id"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(role_id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?
            .ok_or(PermissionError::RoleNotFound)?;
        let mut role = role_from_row(&row)?;
        role.permissions = Some(
            load_role_permissions(&self.pool, &[role.id])
                .await?
                .remove(&role.id)
                .unwrap_or_default(),
        );
        Ok(role)
    }

    pub async fn create_normalized(
        &self,
        business_id: i64,
        actor_id: i64,
        input: CreateRoleInput,
    ) -> Result<Role, PermissionError> {
        if business_id <= 0 {
            return Err(PermissionError::RoleNotFound);
        }
        let app_id = if input.app_id.is_empty() {
            "dash".to_string()
        } else {
            input.app_id.clone()
        };
        if !crate::authorization::valid_app_id(&app_id) {
            return Err(PermissionError::Other("invalid app id".into()));
        }
        let mut connection = self
            .pool
            .acquire()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        validate_permissions(&mut connection, &app_id, &input.permissions).await?;
        drop(connection);
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let outcome: Result<i64, PermissionError> = async {
            validate_parent_role(&mut tx, business_id, &app_id, None, input.parent_role_id).await?;
            let role_key =
                next_role_key(&mut tx, business_id, &app_id, &input.role_key, &input.name).await?;
            let scope_json = serde_json::to_string(&input.scope_rules)
                .map_err(|error| PermissionError::Other(error.to_string()))?;
            let result = sqlx::query(
                "INSERT INTO authorization_roles \
                   (business_id, app_id, role_key, display_name, description, scope_rules, \
                    level, parent_role_id, assignment_mode, is_system, is_archived, \
                    lifecycle, version, created_by) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'many', FALSE, FALSE, 'active', 1, ?)",
            )
            .bind(business_id)
            .bind(&app_id)
            .bind(&role_key)
            .bind(&input.name)
            .bind(&input.description)
            .bind(&scope_json)
            .bind(input.level)
            .bind(input.parent_role_id)
            .bind(actor_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
            let role_id = result.last_insert_id() as i64;
            insert_role_permissions(&mut tx, role_id, &input.permissions).await?;
            let after_json = create_role_input_audit_json(&CreateRoleInput {
                app_id: app_id.clone(),
                ..input.clone()
            });
            insert_audit_event(
                &mut tx,
                business_id,
                actor_id,
                "role.created",
                &app_id,
                Some(role_id),
                None,
                None,
                "",
                &after_json,
                "",
            )
            .await?;
            Ok(role_id)
        }
        .await;
        let role_id = match outcome {
            Ok(id) => id,
            Err(error) => {
                let _ = tx.rollback().await;
                return Err(error);
            }
        };
        tx.commit()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        self.get_normalized(business_id, role_id).await
    }

    pub async fn update_normalized(
        &self,
        business_id: i64,
        actor_id: i64,
        input: UpdateRoleInput,
    ) -> Result<Role, PermissionError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let query = format!(
            "{ROLE_WITH_PEOPLE_SQL} \
             WHERE r.id = ? AND r.business_id = ? \
             GROUP BY r.id FOR UPDATE OF r, a"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(input.id)
            .bind(business_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let Some(row) = row else {
            let _ = tx.rollback().await;
            return Err(PermissionError::RoleNotFound);
        };
        let role = role_from_row(&row)?;
        if role.is_system {
            let _ = tx.rollback().await;
            return Err(PermissionError::SystemRoleMutation);
        }
        if role.is_archived || role.lifecycle != "active" {
            let _ = tx.rollback().await;
            return Err(PermissionError::RoleArchived);
        }
        if !input.app_id.is_empty() && input.app_id != role.app_id {
            let _ = tx.rollback().await;
            return Err(PermissionError::Other("role app cannot be changed".into()));
        }
        let outcome: Result<(), PermissionError> = async {
            validate_permissions(&mut tx, &role.app_id, &input.permissions).await?;
            validate_parent_role(
                &mut tx,
                business_id,
                &role.app_id,
                Some(role.id),
                input.parent_role_id,
            )
            .await?;
            let scope_json = serde_json::to_string(&input.scope_rules)
                .map_err(|error| PermissionError::Other(error.to_string()))?;
            sqlx::query(
                "UPDATE authorization_roles \
                 SET display_name = ?, description = ?, scope_rules = ?, level = ?, \
                     parent_role_id = ?, version = version + 1, updated_at = NOW() \
                 WHERE id = ? AND business_id = ? AND is_system = FALSE AND lifecycle = 'active'",
            )
            .bind(&input.name)
            .bind(&input.description)
            .bind(&scope_json)
            .bind(input.level)
            .bind(input.parent_role_id)
            .bind(input.id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
            replace_role_permissions(&mut tx, input.id, &input.permissions).await?;
            let before_json = role_audit_json(&role);
            let after_json = update_role_input_audit_json(&input);
            insert_audit_event(
                &mut tx,
                business_id,
                actor_id,
                "role.updated",
                &role.app_id,
                Some(input.id),
                None,
                None,
                &before_json,
                &after_json,
                "",
            )
            .await?;
            Ok(())
        }
        .await;
        if let Err(error) = outcome {
            let _ = tx.rollback().await;
            return Err(error);
        }
        tx.commit()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        self.get_normalized(business_id, input.id).await
    }

    pub async fn archive_normalized(
        &self,
        business_id: i64,
        actor_id: i64,
        role_id: i64,
        reason: &str,
    ) -> Result<Role, PermissionError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let query = format!(
            "{ROLE_WITH_PEOPLE_SQL} \
             WHERE r.id = ? AND r.business_id = ? \
             GROUP BY r.id FOR UPDATE OF r, a"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(role_id)
            .bind(business_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let Some(row) = row else {
            let _ = tx.rollback().await;
            return Err(PermissionError::RoleNotFound);
        };
        let role = role_from_row(&row)?;
        if role.is_system {
            let _ = tx.rollback().await;
            return Err(PermissionError::SystemRoleMutation);
        }
        if role.is_archived || role.lifecycle != "active" {
            let _ = tx.rollback().await;
            return Err(PermissionError::RoleArchived);
        }
        let outcome: Result<(), PermissionError> = async {
            sqlx::query(
                "UPDATE authorization_roles \
                 SET is_archived = TRUE, lifecycle = 'archived', version = version + 1, updated_at = NOW() \
                 WHERE id = ? AND business_id = ?",
            )
            .bind(role_id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
            sqlx::query(
                "UPDATE authorization_role_assignments \
                 SET status = 'revoked', revoked_by = ?, revoked_at = NOW() \
                 WHERE business_id = ? AND role_id = ? AND status IN ('pending', 'active')",
            )
            .bind(actor_id)
            .bind(business_id)
            .bind(role_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
            let before_json = role_audit_json(&role);
            insert_audit_event(
                &mut tx,
                business_id,
                actor_id,
                "role.archived",
                &role.app_id,
                Some(role_id),
                None,
                None,
                &before_json,
                "",
                reason,
            )
            .await?;
            Ok(())
        }
        .await;
        if let Err(error) = outcome {
            let _ = tx.rollback().await;
            return Err(error);
        }
        tx.commit()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        self.get_normalized(business_id, role_id).await
    }

    pub async fn clone_normalized(
        &self,
        business_id: i64,
        actor_id: i64,
        role_id: i64,
        name: &str,
        description: &str,
    ) -> Result<Role, PermissionError> {
        let source = self.get_normalized(business_id, role_id).await?;
        self.create_normalized(
            business_id,
            actor_id,
            CreateRoleInput {
                name: name.to_string(),
                description: description.to_string(),
                app_id: source.app_id,
                role_key: String::new(),
                level: source.level,
                parent_role_id: source.parent_role_id,
                scope_rules: source.scope_rules,
                permissions: source.permissions.unwrap_or_default(),
            },
        )
        .await
    }

    pub async fn list_assignments(
        &self,
        business_id: i64,
        filter: AssignmentFilter,
    ) -> Result<RoleAssignmentPage, PermissionError> {
        let (page, page_size) = normalized_page(filter.page, filter.page_size);
        let offset = (page - 1) * page_size;
        let total = match (&filter.role_id, filter.app_id.is_empty()) {
            (None, true) => sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM authorization_role_assignments WHERE business_id = ? AND status = 'active'",
            )
            .bind(business_id)
            .fetch_one(&self.pool)
            .await,
            (Some(role_id), true) => sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM authorization_role_assignments WHERE business_id = ? AND role_id = ? AND status = 'active'",
            )
            .bind(business_id)
            .bind(role_id)
            .fetch_one(&self.pool)
            .await,
            (None, false) => sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM authorization_role_assignments WHERE business_id = ? AND app_id = ? AND status = 'active'",
            )
            .bind(business_id)
            .bind(&filter.app_id)
            .fetch_one(&self.pool)
            .await,
            (Some(role_id), false) => sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM authorization_role_assignments WHERE business_id = ? AND role_id = ? AND app_id = ? AND status = 'active'",
            )
            .bind(business_id)
            .bind(role_id)
            .bind(&filter.app_id)
            .fetch_one(&self.pool)
            .await,
        }
        .map_err(|error| PermissionError::from(error.to_string()))?;
        let mut query = String::from(
            "SELECT id, role_id, app_id, user_id, group_id, status, source, CAST(is_primary AS SIGNED), CAST(granted_at AS DATETIME) AS granted_at \
             FROM authorization_role_assignments WHERE business_id = ? AND status = 'active'",
        );
        if filter.role_id.is_some() {
            query.push_str(" AND role_id = ?");
        }
        if !filter.app_id.is_empty() {
            query.push_str(" AND app_id = ?");
        }
        query.push_str(" ORDER BY id DESC LIMIT ? OFFSET ?");
        let mut builder = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
        if let Some(role_id) = filter.role_id {
            builder = builder.bind(role_id);
        }
        if !filter.app_id.is_empty() {
            builder = builder.bind(&filter.app_id);
        }
        builder = builder.bind(page_size).bind(offset);
        let rows = builder
            .fetch_all(&self.pool)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let ids: Vec<i64> = rows.iter().map(|row| row.get(0)).collect();
        let mut scopes = load_assignment_scopes(&self.pool, &ids).await?;
        let mut assignments = Vec::with_capacity(rows.len());
        for row in rows {
            let id: i64 = row.get(0);
            assignments.push(RoleAssignment {
                id,
                role_id: row.get(1),
                app_id: row.get(2),
                user_id: row.get(3),
                group_id: row.get(4),
                status: row.get(5),
                source: row.get(6),
                is_primary: row.get::<i64, _>(7) != 0,
                granted_at: row.get(8),
                scopes: scopes.remove(&id).unwrap_or_default(),
            });
        }
        Ok(RoleAssignmentPage {
            assignments,
            page,
            page_size,
            total,
        })
    }

    pub async fn assign_role(
        &self,
        business_id: i64,
        actor_id: i64,
        input: AssignRoleInput,
    ) -> Result<RoleAssignment, PermissionError> {
        if input.user_id.is_none() == input.group_id.is_none() {
            return Err(PermissionError::InvalidAssignmentTarget);
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let outcome: Result<i64, PermissionError> = async {
            let role_id = sqlx::query_scalar::<_, i64>(
                "SELECT id FROM authorization_roles \
                 WHERE id = ? AND business_id IN (0, ?) AND app_id = ? \
                   AND lifecycle = 'active' AND is_archived = FALSE",
            )
            .bind(input.role_id)
            .bind(business_id)
            .bind(&input.app_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
            let Some(role_id) = role_id else {
                return Err(PermissionError::RoleNotFound);
            };
            if let Some(user_id) = input.user_id {
                let found = sqlx::query_scalar::<_, i64>(
                    "SELECT id FROM authorization_business_members \
                     WHERE business_id = ? AND user_id = ? AND status = 'active'",
                )
                .bind(business_id)
                .bind(user_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|error| PermissionError::from(error.to_string()))?;
                if found.is_none() {
                    return Err(PermissionError::InvalidAssignmentTarget);
                }
            }
            if let Some(group_id) = input.group_id {
                let found = sqlx::query_scalar::<_, i64>(
                    "SELECT id FROM user_groups WHERE id = ? AND business_id = ?",
                )
                .bind(group_id)
                .bind(business_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|error| PermissionError::from(error.to_string()))?;
                if found.is_none() {
                    return Err(PermissionError::InvalidAssignmentTarget);
                }
            }
            if input.is_primary {
                if let Some(user_id) = input.user_id {
                    sqlx::query(
                        "UPDATE authorization_role_assignments SET is_primary = FALSE \
                         WHERE business_id = ? AND user_id = ? AND app_id = ? AND status = 'active'",
                    )
                    .bind(business_id)
                    .bind(user_id)
                    .bind(&input.app_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| PermissionError::from(error.to_string()))?;
                }
                if let Some(group_id) = input.group_id {
                    sqlx::query(
                        "UPDATE authorization_role_assignments SET is_primary = FALSE \
                         WHERE business_id = ? AND group_id = ? AND app_id = ? AND status = 'active'",
                    )
                    .bind(business_id)
                    .bind(group_id)
                    .bind(&input.app_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| PermissionError::from(error.to_string()))?;
                }
            }
            let result = sqlx::query(
                "INSERT INTO authorization_role_assignments \
                   (business_id, user_id, group_id, app_id, role_id, source, status, is_primary, granted_by) \
                 VALUES (?, ?, ?, ?, ?, 'explicit', 'active', ?, ?)",
            )
            .bind(business_id)
            .bind(input.user_id)
            .bind(input.group_id)
            .bind(&input.app_id)
            .bind(role_id)
            .bind(input.is_primary)
            .bind(actor_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
            let assignment_id = result.last_insert_id() as i64;
            insert_assignment_scopes(&mut tx, business_id, assignment_id, &input.scopes).await?;
            let after_json = serde_json::to_string(&AssignRoleAudit {
                role_id: input.role_id,
                app_id: &input.app_id,
                user_id: input.user_id,
                group_id: input.group_id,
                is_primary: input.is_primary,
                scopes: &input.scopes,
            })
            .unwrap_or_else(|_| "null".into());
            insert_audit_event(
                &mut tx,
                business_id,
                actor_id,
                "role.assignment.created",
                &input.app_id,
                Some(role_id),
                input.user_id,
                input.group_id,
                "",
                &after_json,
                "",
            )
            .await?;
            Ok(assignment_id)
        }
        .await;
        let assignment_id = match outcome {
            Ok(id) => id,
            Err(error) => {
                let _ = tx.rollback().await;
                return Err(error);
            }
        };
        tx.commit()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        self.get_assignment(business_id, assignment_id).await
    }

    pub async fn get_assignment(
        &self,
        business_id: i64,
        assignment_id: i64,
    ) -> Result<RoleAssignment, PermissionError> {
        let row = sqlx::query(
            "SELECT id, role_id, app_id, user_id, group_id, status, source, CAST(is_primary AS SIGNED), CAST(granted_at AS DATETIME) AS granted_at \
             FROM authorization_role_assignments WHERE id = ? AND business_id = ?",
        )
        .bind(assignment_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?
        .ok_or(PermissionError::RoleNotFound)?;
        Ok(RoleAssignment {
            id: row.get(0),
            role_id: row.get(1),
            app_id: row.get(2),
            user_id: row.get(3),
            group_id: row.get(4),
            status: row.get(5),
            source: row.get(6),
            is_primary: row.get::<i64, _>(7) != 0,
            granted_at: row.get(8),
            scopes: load_assignment_scopes(&self.pool, &[assignment_id])
                .await?
                .remove(&assignment_id)
                .unwrap_or_default(),
        })
    }

    pub async fn remove_assignment(
        &self,
        business_id: i64,
        actor_id: i64,
        assignment_id: i64,
    ) -> Result<(), PermissionError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let row = sqlx::query(
            "SELECT role_id, app_id, user_id, group_id FROM authorization_role_assignments \
             WHERE id = ? AND business_id = ? AND status = 'active' FOR UPDATE",
        )
        .bind(assignment_id)
        .bind(business_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| PermissionError::from(error.to_string()))?;
        let Some(row) = row else {
            let _ = tx.rollback().await;
            return Err(PermissionError::RoleNotFound);
        };
        let role_id: i64 = row.get(0);
        let app_id: String = row.get(1);
        let user_id: Option<i64> = row.get(2);
        let group_id: Option<i64> = row.get(3);
        let outcome: Result<(), PermissionError> = async {
            sqlx::query(
                "UPDATE authorization_role_assignments \
                 SET status = 'revoked', revoked_by = ?, revoked_at = NOW() \
                 WHERE id = ? AND business_id = ?",
            )
            .bind(actor_id)
            .bind(assignment_id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
            insert_audit_event(
                &mut tx,
                business_id,
                actor_id,
                "role.assignment.revoked",
                &app_id,
                Some(role_id),
                user_id,
                group_id,
                "",
                "",
                "",
            )
            .await?;
            Ok(())
        }
        .await;
        if let Err(error) = outcome {
            let _ = tx.rollback().await;
            return Err(error);
        }
        tx.commit()
            .await
            .map_err(|error| PermissionError::from(error.to_string()))
    }

    pub async fn preview_permission_impact(
        &self,
        business_id: i64,
        role_id: i64,
        permissions: &[String],
    ) -> Result<PermissionImpact, PermissionError> {
        let role = self.get_normalized(business_id, role_id).await?;
        let old_permissions = role.permissions.unwrap_or_default();
        let old_set: std::collections::HashSet<&String> = old_permissions.iter().collect();
        let new_set: std::collections::HashSet<&String> = permissions.iter().collect();
        let mut added: Vec<String> = new_set
            .iter()
            .filter(|permission| !old_set.contains(**permission))
            .map(|permission| (*permission).clone())
            .collect();
        let mut removed: Vec<String> = old_set
            .iter()
            .filter(|permission| !new_set.contains(**permission))
            .map(|permission| (*permission).clone())
            .collect();
        added.sort();
        removed.sort();
        Ok(PermissionImpact {
            added_permissions: added,
            removed_permissions: removed,
            affected_member_count: role.member_count,
        })
    }

    pub async fn list_audit(
        &self,
        business_id: i64,
        filter: AuditFilter,
    ) -> Result<AuditPage, PermissionError> {
        let (page, page_size) = normalized_page(filter.page, filter.page_size);
        let offset = (page - 1) * page_size;
        let total = match filter.role_id {
            None => sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM authorization_audit_events WHERE business_id = ?",
            )
            .bind(business_id)
            .fetch_one(&self.pool)
            .await,
            Some(role_id) => sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM authorization_audit_events WHERE business_id = ? AND role_id = ?",
            )
            .bind(business_id)
            .bind(role_id)
            .fetch_one(&self.pool)
            .await,
        }
        .map_err(|error| PermissionError::from(error.to_string()))?;
        let mut query = String::from(
            "SELECT id, action, app_id, role_id, actor_user_id, target_user_id, \
                    target_group_id, CAST(before_json AS CHAR), CAST(after_json AS CHAR), reason, CAST(created_at AS DATETIME) AS created_at \
             FROM authorization_audit_events WHERE business_id = ?",
        );
        if filter.role_id.is_some() {
            query.push_str(" AND role_id = ?");
        }
        query.push_str(" ORDER BY id DESC LIMIT ? OFFSET ?");
        let mut builder = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
        if let Some(role_id) = filter.role_id {
            builder = builder.bind(role_id);
        }
        builder = builder.bind(page_size).bind(offset);
        let rows = builder
            .fetch_all(&self.pool)
            .await
            .map_err(|error| PermissionError::from(error.to_string()))?;
        let events = rows
            .into_iter()
            .map(|row| AuditEvent {
                id: row.get(0),
                action: row.get(1),
                app_id: row.get::<Option<String>, _>(2).unwrap_or_default(),
                role_id: row.get(3),
                actor_user_id: row.get(4),
                target_user_id: row.get(5),
                target_group_id: row.get(6),
                before_json: row.get::<Option<String>, _>(7).unwrap_or_default(),
                after_json: row.get::<Option<String>, _>(8).unwrap_or_default(),
                reason: row.get::<Option<String>, _>(9).unwrap_or_default(),
                created_at: row.get(10),
            })
            .collect();
        Ok(AuditPage {
            events,
            page,
            page_size,
            total,
        })
    }
}

pub fn next_page(page: i64, page_size: i64, total: i64) -> Option<i32> {
    if page <= 0 || page_size <= 0 || page * page_size >= total {
        return None;
    }
    Some((page + 1) as i32)
}
