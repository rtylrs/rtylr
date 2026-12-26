use onion_platform::database::begin_read_committed;
use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDateTime};
use onion_platform::authorization::{
    resolve, AssignmentSource, RoleAssignment, Scope, Snapshot, APP_HR,
};
use sqlx::mysql::MySqlPool;
use sqlx::{QueryBuilder, Row};

use crate::authorization::{
    existing_scopes, insert_scopes, is_tenant_app_id, load_snapshot, load_snapshots, push_ids,
    scope_exists,
};
use crate::team::domain::{
    AccessRequest, AppRoleAssignmentInput, BulkInviteInput, Group, GroupDetail, GroupMember,
    GroupSummary, StaffUser, TeamError,
};

#[derive(Clone)]
pub struct TeamRepository {
    pub pool: MySqlPool,
}

pub struct InviteTokenRow {
    pub user_id: i64,
    pub business_id: i64,
    pub expires_at: NaiveDateTime,
    pub used_at: Option<NaiveDateTime>,
}

pub enum InviteTokenLookup {
    Valid(InviteTokenRow),
    AlreadyUsed(InviteTokenRow),
    Expired,
    NotFound,
}

fn unique_i64(values: &[i64]) -> Vec<i64> {
    let mut result = Vec::new();
    for &value in values {
        if value > 0 && !result.contains(&value) {
            result.push(value);
        }
    }
    result
}

fn unique_apps(values: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    for value in values {
        if !result.contains(value) {
            result.push(value.clone());
        }
    }
    result
}

/// HR is self-service: someone handed the HR app with no HR profile gets the
/// built-in Employee profile. Without one the app counts as licensed but grants
/// nothing, so every HR screen, clock-in included, was refused.
async fn with_hr_self_service(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    apps: &[String],
    assignments: &[AppRoleAssignmentInput],
) -> Result<Vec<AppRoleAssignmentInput>, String> {
    let mut assignments = assignments.to_vec();
    if !apps.iter().any(|app| app == APP_HR)
        || assignments
            .iter()
            .any(|assignment| assignment.app_id == APP_HR)
    {
        return Ok(assignments);
    }
    let employee: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM authorization_roles \
         WHERE business_id = 0 AND app_id = 'hr' AND role_key = 'hr.employee' \
           AND is_system = TRUE AND lifecycle = 'active' AND is_archived = FALSE",
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| error.to_string())?;
    if let Some(role_id) = employee {
        assignments.push(AppRoleAssignmentInput {
            app_id: APP_HR.to_string(),
            role_ids: vec![role_id],
            source: "explicit".to_string(),
            status: "active".to_string(),
            ..Default::default()
        });
    }
    Ok(assignments)
}

fn apply_staff_authorization(member: &mut StaffUser, snapshot: Snapshot) {
    member.permission_profile_assignments = snapshot
        .assignments
        .iter()
        .filter(|assignment| {
            assignment.active
                && assignment.group_id.is_none()
                && matches!(assignment.source, AssignmentSource::Explicit)
        })
        .cloned()
        .collect();
    let mut licensed: Vec<String> = Vec::new();
    for license in &snapshot.licenses {
        if license.active
            && license.group_id.is_none()
            && matches!(license.source, AssignmentSource::Explicit)
            && !licensed.contains(&license.app_id)
        {
            licensed.push(license.app_id.clone());
        }
    }
    member.licensed_app_ids = licensed;
    member.effective_access = Some(resolve(snapshot));
}

/// Staff records copied from employees, completed by a filter on `e.user_id`.
const INSERT_STAFF: &str = "INSERT INTO hr_staff \
    (owner_id, business_id, user_id, employee_id, department_id, first_name, last_name, email, \
     phone, role, employment_type, status, salary, hourly_rate, overtime_rate, start_date, \
     end_date, address, emergency_contact_name, emergency_contact_phone, apps, notes, photo_url, bio) \
 SELECT e.business_id, e.business_id, e.user_id, e.id, e.department_id, e.first_name, e.last_name, e.email, \
        e.phone, ?, \
        CASE e.employment_type \
            WHEN 'part_time' THEN 'part_time' \
            WHEN 'contractor' THEN 'contractor' \
            WHEN 'intern' THEN 'intern' \
            ELSE 'full_time' \
        END, \
        'active', e.salary, e.hourly_rate, e.overtime_rate, COALESCE(e.start_date, CURDATE()), \
        e.end_date, e.address, e.emergency_contact_name, e.emergency_contact_phone, \
        JSON_ARRAY(), e.notes, NULL, NULL \
 FROM hr_employees e \
 WHERE e.business_id = ? AND";
const WITHOUT_STAFF: &str = "AND NOT EXISTS (SELECT 1 FROM hr_staff s \
     WHERE s.business_id = e.business_id AND s.user_id = e.user_id)";

/// The access an invite or an edit gives, after `check_member_access`.
pub(super) struct MemberAccess<'a> {
    apps: Vec<String>,
    member_type: &'a str,
    member_status: &'a str,
    assignments: &'a [AppRoleAssignmentInput],
    group_ids: &'a [i64],
}

pub(super) fn check_member_access<'a>(
    apps: &[String],
    member_type: &'a str,
    member_status: &'a str,
    assignments: &'a [AppRoleAssignmentInput],
    group_ids: &'a [i64],
) -> Result<MemberAccess<'a>, TeamError> {
    let member_type = if member_type.is_empty() {
        "member"
    } else {
        member_type
    };
    if member_type != "member" && member_type != "admin" {
        return Err(TeamError::Other("invalid member type".into()));
    }
    let member_status = if member_status.is_empty() {
        "active"
    } else {
        member_status
    };
    if member_status != "pending" && member_status != "active" {
        return Err(TeamError::Other("invalid membership status".into()));
    }
    let apps = unique_apps(apps);
    for app_id in &apps {
        if !is_tenant_app_id(app_id) {
            return Err(TeamError::UnknownApp(app_id.clone()));
        }
    }
    for assignment in assignments {
        if assignment.app_id.is_empty()
            || (assignment.app_id != "dash" && !is_tenant_app_id(&assignment.app_id))
            || assignment.role_ids.is_empty()
        {
            return Err(TeamError::Other(
                "permission profile assignment requires an app and at least one profile".into(),
            ));
        }
        if assignment.group_id.is_some()
            || assignment.source == "group"
            || assignment.source == "system"
        {
            return Err(TeamError::Other(
                "member assignments must be direct permission profiles".into(),
            ));
        }
    }
    Ok(MemberAccess {
        apps,
        member_type,
        member_status,
        assignments,
        group_ids,
    })
}

/// Takes away the groups, licenses and roles a member was given directly.
async fn clear_member_access(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    business_id: i64,
    actor_id: i64,
    user_id: i64,
) -> Result<(), String> {
    sqlx::query("DELETE FROM user_group_members WHERE user_id = ? AND business_id = ?")
        .bind(user_id)
        .bind(business_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    // Left to itself MySQL also reads the index of everyone outside a group, and locks other
    // people's rows.
    for (table, by_user) in [
        ("authorization_license_assignments", "idx_auth_license_user"),
        (
            "authorization_role_assignments",
            "idx_auth_role_assignment_user",
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} FORCE INDEX ({by_user}) SET status = 'revoked', revoked_by = ?, revoked_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND group_id IS NULL AND status IN ('pending', 'active')"
        )))
        .bind(actor_id)
        .bind(business_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Gives every listed person the same access. `new_users` skips clearing their
/// old access, which people created in this transaction cannot have.
async fn write_member_access(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    business_id: i64,
    actor_id: i64,
    user_ids: &[i64],
    new_users: bool,
    access: &MemberAccess<'_>,
) -> Result<(), String> {
    let MemberAccess {
        apps,
        member_type,
        member_status,
        assignments,
        group_ids,
    } = access;
    let (member_type, member_status) = (*member_type, *member_status);
    let mut query = QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO authorization_business_members \
                   (business_id, user_id, member_type, status, authorization_version) ",
    );
    query.push_values(user_ids, |mut row, user_id| {
        row.push_bind(business_id)
            .push_bind(*user_id)
            .push_bind(member_type.to_string())
            .push_bind(member_status.to_string())
            .push("1");
    });
    query.push(
        " ON DUPLICATE KEY UPDATE member_type = VALUES(member_type), status = VALUES(status), \
                   authorization_version = authorization_version + 1, updated_at = NOW()",
    );
    query
        .build()
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    if !new_users {
        for user_id in user_ids {
            clear_member_access(tx, business_id, actor_id, *user_id).await?;
        }
    }
    let group_ids = unique_i64(group_ids);
    if !group_ids.is_empty() {
        let mut query =
            QueryBuilder::<sqlx::MySql>::new("SELECT id FROM user_groups WHERE business_id = ");
        query.push_bind(business_id).push(" AND id IN ");
        push_ids(&mut query, &group_ids);
        let found: HashSet<i64> = query
            .build_query_scalar::<i64>()
            .fetch_all(&mut **tx)
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .collect();
        if let Some(group_id) = group_ids.iter().find(|id| !found.contains(id)) {
            return Err(format!("group {group_id} does not belong to this business"));
        }
        let mut query = QueryBuilder::<sqlx::MySql>::new(
            "INSERT INTO user_group_members (group_id, user_id, business_id, added_by) ",
        );
        let members = user_ids
            .iter()
            .flat_map(|user_id| group_ids.iter().map(move |group_id| (*user_id, *group_id)));
        query.push_values(members, |mut row, (user_id, group_id)| {
            row.push_bind(group_id)
                .push_bind(user_id)
                .push_bind(business_id)
                .push_bind(actor_id);
        });
        query.push(
                    " ON DUPLICATE KEY UPDATE business_id = VALUES(business_id), added_by = VALUES(added_by)",
                );
        query
            .build()
            .execute(&mut **tx)
            .await
            .map_err(|error| error.to_string())?;
    }
    if !apps.is_empty() {
        let mut query = QueryBuilder::<sqlx::MySql>::new(
            "INSERT INTO authorization_license_assignments \
                       (business_id, user_id, app_id, source, status, granted_by) ",
        );
        let licenses = user_ids
            .iter()
            .flat_map(|user_id| apps.iter().map(move |app_id| (*user_id, app_id)));
        query.push_values(licenses, |mut row, (user_id, app_id)| {
            row.push_bind(business_id)
                .push_bind(user_id)
                .push_bind(app_id.clone())
                .push("'explicit'")
                .push_bind(member_status.to_string())
                .push_bind(actor_id);
        });
        query
            .build()
            .execute(&mut **tx)
            .await
            .map_err(|error| error.to_string())?;
    }
    let assignments = with_hr_self_service(tx, apps, assignments).await?;
    insert_role_assignments(
        tx,
        business_id,
        actor_id,
        AssignmentTarget::Members {
            user_ids,
            status: member_status,
        },
        &assignments,
    )
    .await?;
    #[derive(serde::Serialize)]
    struct AuthorizationAudit<'a> {
        member_type: &'a str,
        licensed_app_ids: &'a [String],
        permission_profile_assignments: usize,
    }
    let audit_after = serde_json::to_string(&AuthorizationAudit {
        member_type,
        licensed_app_ids: apps,
        permission_profile_assignments: assignments.len(),
    })
    .map_err(|error| error.to_string())?;
    let mut query = QueryBuilder::<sqlx::MySql>::new(
                "INSERT INTO authorization_audit_events \
                   (business_id, actor_user_id, target_user_id, action, before_json, after_json, source_client) ",
            );
    query.push_values(user_ids, |mut row, user_id| {
        row.push_bind(business_id)
            .push_bind(actor_id)
            .push_bind(*user_id)
            .push("'member.authorization.updated', NULL")
            .push_bind(audit_after.clone())
            .push("'dash'");
    });
    query
        .build()
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Nothing here looks for older records: these people are created on the first line.
async fn write_new_people(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    business_id: i64,
    actor_id: i64,
    invites: &[(String, String)],
    access: &MemberAccess<'_>,
    expires_at: NaiveDateTime,
) -> Result<Vec<i64>, String> {
    let failed = |error: sqlx::Error| error.to_string();
    let mut query =
        QueryBuilder::<sqlx::MySql>::new("INSERT INTO users (email, password_hash, business_id) ");
    query.push_values(invites, |mut row, (email, _)| {
        row.push_bind(email).push("''").push_bind(business_id);
    });
    query.build().execute(&mut **tx).await.map_err(failed)?;

    let mut query =
        QueryBuilder::<sqlx::MySql>::new("SELECT email, id FROM users WHERE email IN (");
    let mut list = query.separated(", ");
    for (email, _) in invites {
        list.push_bind(email);
    }
    query.push(")");
    let ids: HashMap<String, i64> = query
        .build_query_as::<(String, i64)>()
        .fetch_all(&mut **tx)
        .await
        .map_err(failed)?
        .into_iter()
        .collect();
    let user_ids = invites
        .iter()
        .map(|(email, _)| ids.get(email).copied())
        .collect::<Option<Vec<i64>>>()
        .ok_or("invited user was not saved")?;

    write_member_access(tx, business_id, actor_id, &user_ids, true, access).await?;

    let mut query = QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO user_provisioning_states \
           (user_id, business_id, mode, state, email_verified, password_change_required) ",
    );
    query.push_values(&user_ids, |mut row, user_id| {
        row.push_bind(*user_id)
            .push_bind(business_id)
            .push("'invitation', 'pending_invitation', FALSE, FALSE");
    });
    query.build().execute(&mut **tx).await.map_err(failed)?;

    let people = || user_ids.iter().zip(invites);
    let mut query = QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) ",
    );
    query.push_values(people(), |mut row, (user_id, (email, _))| {
        row.push_bind(business_id)
            .push_bind(business_id)
            .push_bind(*user_id)
            .push_bind(employee_first_name("", "", email))
            .push("''")
            .push_bind(email)
            .push("'active'");
    });
    query.build().execute(&mut **tx).await.map_err(failed)?;

    let mut query = QueryBuilder::<sqlx::MySql>::new(
        "INSERT IGNORE INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
         SELECT e.business_id, e.business_id, e.id, r.id \
         FROM hr_employees e \
         JOIN hr_roles r ON r.business_id = e.business_id \
         WHERE r.name = 'Employee' AND r.is_system = TRUE AND e.business_id = ",
    );
    query.push_bind(business_id).push(" AND e.user_id IN ");
    push_ids(&mut query, &user_ids);
    query.push(" ORDER BY e.id, r.id");
    query.build().execute(&mut **tx).await.map_err(failed)?;

    let marks = vec!["?"; user_ids.len()].join(", ");
    // Checking for existing staff would read and lock the whole business's records.
    let staff = format!("{INSERT_STAFF} e.user_id IN ({marks}) ORDER BY e.id");
    let mut staff = sqlx::query(sqlx::AssertSqlSafe(staff.as_str()))
        .bind("member")
        .bind(business_id);
    for user_id in &user_ids {
        staff = staff.bind(user_id);
    }
    staff.execute(&mut **tx).await.map_err(failed)?;

    let mut query = QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO invite_tokens (user_id, business_id, token, expires_at) ",
    );
    query.push_values(people(), |mut row, (user_id, (_, token))| {
        row.push_bind(*user_id)
            .push_bind(business_id)
            .push_bind(token)
            .push_bind(expires_at);
    });
    query.build().execute(&mut **tx).await.map_err(failed)?;
    Ok(user_ids)
}

fn employee_first_name(first_name: &str, last_name: &str, email: &str) -> String {
    if !first_name.is_empty() || !last_name.is_empty() || email.is_empty() {
        return first_name.to_string();
    }
    match email.split_once('@') {
        Some((local, _)) if !local.trim().is_empty() => local.trim().to_string(),
        _ => email.to_string(),
    }
}

/// Validates and inserts role assignments for one group, or the same ones for
/// several members.
async fn insert_role_assignments(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    business_id: i64,
    actor_id: i64,
    target: AssignmentTarget<'_>,
    assignments: &[AppRoleAssignmentInput],
) -> Result<(), String> {
    let role_ids: Vec<i64> = assignments
        .iter()
        .flat_map(|assignment| assignment.role_ids.iter().copied())
        .collect();
    let role_ids = unique_i64(&role_ids);
    let mut role_apps: HashMap<i64, String> = HashMap::new();
    if !role_ids.is_empty() {
        let mut query = QueryBuilder::<sqlx::MySql>::new(
            "SELECT id, app_id FROM authorization_roles \
             WHERE lifecycle = 'active' AND is_archived = FALSE AND business_id IN (0, ",
        );
        query.push_bind(business_id).push(") AND id IN ");
        push_ids(&mut query, &role_ids);
        role_apps = query
            .build_query_as::<(i64, String)>()
            .fetch_all(&mut **tx)
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .collect();
    }
    let requested: Vec<(&str, &str)> = assignments
        .iter()
        .flat_map(|assignment| &assignment.scopes)
        .map(|scope| (scope.scope_type.as_str(), scope.id.as_str()))
        .collect();
    let existing = existing_scopes(tx, business_id, &requested).await?;

    let mut rows: Vec<(&AppRoleAssignmentInput, i64)> = Vec::new();
    for assignment in assignments {
        if assignment.app_id.is_empty()
            || (assignment.app_id != "dash" && !is_tenant_app_id(&assignment.app_id))
            || assignment.role_ids.is_empty()
        {
            return Err(
                "permission profile assignment requires an app and at least one profile".into(),
            );
        }
        if assignment.group_id.is_some() || assignment.source == "system" {
            return Err("group assignments cannot set their own source or target".into());
        }
        for profile_id in unique_i64(&assignment.role_ids) {
            if !role_apps
                .get(&profile_id)
                .is_some_and(|app_id| app_id.eq_ignore_ascii_case(&assignment.app_id))
            {
                return Err(format!(
                    "permission profile {profile_id} is invalid for {}: sql: no rows in result set",
                    assignment.app_id
                ));
            }
            if let Some(scope) = assignment
                .scopes
                .iter()
                .find(|scope| !scope_exists(&existing, &scope.scope_type, &scope.id))
            {
                return Err(format!(
                    "invalid scope \"{}\":\"{}\": invalid assignment scope",
                    scope.scope_type, scope.id
                ));
            }
            rows.push((assignment, profile_id));
        }
    }
    if rows.is_empty() {
        return Ok(());
    }

    let (column, targets, source, status) = match target {
        AssignmentTarget::Group(id) => ("group_id", vec![id], "group", "active"),
        AssignmentTarget::Members { user_ids, status } => {
            ("user_id", user_ids.to_vec(), "explicit", status)
        }
    };
    let mut targeted = Vec::with_capacity(targets.len() * rows.len());
    for target_id in &targets {
        for (assignment, profile_id) in &rows {
            targeted.push((*target_id, *assignment, *profile_id));
        }
    }
    let mut query = QueryBuilder::<sqlx::MySql>::new(format!(
        "INSERT INTO authorization_role_assignments \
           (business_id, {column}, app_id, role_id, source, status, is_primary, granted_by) "
    ));
    query.push_values(&targeted, |mut row, (target_id, assignment, profile_id)| {
        row.push_bind(business_id)
            .push_bind(*target_id)
            .push_bind(assignment.app_id.clone())
            .push_bind(*profile_id)
            .push_bind(source)
            .push_bind(status.to_string())
            .push("FALSE")
            .push_bind(actor_id);
    });
    query
        .build()
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    if requested.is_empty() {
        return Ok(());
    }

    let mut query = QueryBuilder::<sqlx::MySql>::new(format!(
        "SELECT id, {column}, app_id, role_id FROM authorization_role_assignments WHERE business_id = "
    ));
    query
        .push_bind(business_id)
        .push(" AND status = ")
        .push_bind(status)
        .push(format!(" AND {column} IN "));
    push_ids(&mut query, &targets);
    let ids: HashMap<(i64, String, i64), i64> = query
        .build_query_as::<(i64, i64, String, i64)>()
        .fetch_all(&mut **tx)
        .await
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|(id, target_id, app_id, role_id)| ((target_id, app_id, role_id), id))
        .collect();
    let mut scopes = Vec::new();
    for (target_id, assignment, profile_id) in &targeted {
        let id = *ids
            .get(&(*target_id, assignment.app_id.clone(), *profile_id))
            .ok_or("role assignment was not saved")?;
        scopes.extend(
            assignment
                .scopes
                .iter()
                .map(|scope| (id, scope.scope_type.as_str(), scope.id.as_str())),
        );
    }
    insert_scopes(tx, &scopes).await
}

#[derive(Clone, Copy)]
enum AssignmentTarget<'a> {
    Group(i64),
    Members {
        user_ids: &'a [i64],
        status: &'a str,
    },
}

impl TeamRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn get_user_by_email(
        &self,
        email: &str,
    ) -> Result<Option<(i64, String, String)>, String> {
        let row = sqlx::query(
            "SELECT id, email, COALESCE(full_name,'') AS full_name FROM users WHERE email = ? LIMIT 1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row.map(|row| {
            (
                row.get::<i64, _>(0),
                row.get::<String, _>(1),
                row.get::<String, _>(2),
            )
        }))
    }

    pub async fn get_user_by_id(&self, id: i64) -> Result<Option<(String, String, bool)>, String> {
        let row = sqlx::query(
            "SELECT email, COALESCE(full_name,'') AS full_name, CAST(is_console_admin AS SIGNED) FROM users WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row.map(|row| {
            (
                row.get::<String, _>(0),
                row.get::<String, _>(1),
                row.get::<i64, _>(2) != 0,
            )
        }))
    }

    pub async fn get_user_business_id(&self, id: i64) -> Result<Option<i64>, String> {
        sqlx::query_scalar::<_, Option<i64>>("SELECT business_id FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map(|value| value.flatten())
            .map_err(|error| error.to_string())
    }

    pub async fn create_user(
        &self,
        email: &str,
        username: &str,
        password_hash: &str,
        full_name: &str,
    ) -> Result<i64, String> {
        let username = (!username.is_empty()).then_some(username);
        let full_name = (!full_name.is_empty()).then_some(full_name);
        let result = sqlx::query(
            "INSERT INTO users (email, username, password_hash, full_name) VALUES (?, ?, ?, ?)",
        )
        .bind(email)
        .bind(username)
        .bind(password_hash)
        .bind(full_name)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn ensure_employee_for_user(
        &self,
        business_id: i64,
        user_id: i64,
        first_name: &str,
        last_name: &str,
        email: &str,
    ) -> Result<(), String> {
        if business_id <= 0 || user_id <= 0 {
            return Err("employee provisioning requires positive business and user IDs".into());
        }
        let first_name = first_name.trim();
        let last_name = last_name.trim();
        let email = email.trim();
        let first_name = employee_first_name(first_name, last_name, email);
        let mut tx = begin_read_committed(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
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
        .bind(last_name)
        .bind(email)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let employee_id = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM hr_employees WHERE business_id = ? AND user_id = ? \
             ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let Some(employee_id) = employee_id else {
            return tx.commit().await.map_err(|error| error.to_string());
        };
        sqlx::query(
            "INSERT IGNORE INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
             SELECT e.business_id, e.business_id, e.id, r.id \
             FROM hr_employees e \
             JOIN hr_roles r ON r.business_id = e.business_id \
             WHERE e.business_id = ? AND e.id = ? AND r.name = 'Employee' AND r.is_system = TRUE \
               AND NOT EXISTS (SELECT 1 FROM hr_employee_roles er \
                               WHERE er.business_id = e.business_id AND er.employee_id = e.id)",
        )
        .bind(business_id)
        .bind(employee_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())
    }

    pub async fn ensure_staff_for_user(
        &self,
        business_id: i64,
        user_id: i64,
        role: &str,
    ) -> Result<(), String> {
        if business_id <= 0 || user_id <= 0 {
            return Err("staff provisioning requires positive business and user IDs".into());
        }
        let role = if role.is_empty() { "member" } else { role };
        let mut tx = begin_read_committed(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        // No unique key stops a second record, so requests for one person take turns.
        sqlx::query("SELECT id FROM hr_employees WHERE business_id = ? AND user_id = ? FOR UPDATE")
            .bind(business_id)
            .bind(user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE hr_staff s \
             JOIN hr_employees e ON e.business_id = s.business_id AND e.user_id = s.user_id \
             SET s.employee_id = e.id \
             WHERE s.business_id = ? AND s.user_id = ? AND (s.employee_id IS NULL OR s.employee_id = 0)",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{INSERT_STAFF} e.user_id = ? {WITHOUT_STAFF}"
        )))
        .bind(role)
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())
    }

    pub async fn delete_provisioned_member(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), String> {
        sqlx::query("DELETE FROM hr_staff WHERE business_id = ? AND user_id = ?")
            .bind(business_id)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM hr_employees WHERE business_id = ? AND user_id = ?")
            .bind(business_id)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn delete_invited_user(&self, business_id: i64, user_id: i64) -> Result<(), String> {
        if user_id <= 0 {
            return Ok(());
        }
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let statements: [(&str, &str, bool); 10] = [
            (
                "user_group_members",
                "DELETE FROM user_group_members WHERE business_id = ? AND user_id = ?",
                false,
            ),
            (
                "role assignment scopes",
                "DELETE scopes FROM authorization_role_assignment_scopes scopes \
                 JOIN authorization_role_assignments assignments ON assignments.id = scopes.assignment_id \
                 WHERE assignments.business_id = ? AND assignments.user_id = ?",
                false,
            ),
            (
                "role assignments",
                "DELETE FROM authorization_role_assignments WHERE business_id = ? AND user_id = ?",
                false,
            ),
            (
                "license assignments",
                "DELETE FROM authorization_license_assignments WHERE business_id = ? AND user_id = ?",
                false,
            ),
            (
                "authorization audit events",
                "DELETE FROM authorization_audit_events WHERE business_id = ? AND target_user_id = ? AND action = 'member.authorization.updated'",
                false,
            ),
            (
                "authorization membership",
                "DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?",
                false,
            ),
            (
                "provisioning state",
                "DELETE FROM user_provisioning_states WHERE business_id = ? AND user_id = ?",
                false,
            ),
            (
                "invite tokens",
                "DELETE FROM invite_tokens WHERE business_id = ? AND user_id = ?",
                false,
            ),
            (
                "MFA enrollments",
                "DELETE FROM user_mfa_enrollments WHERE user_id = ?",
                true,
            ),
            ("user", "DELETE FROM users WHERE id = ?", true),
        ];
        for (name, query, single) in statements {
            let result = if single {
                sqlx::query(query).bind(user_id).execute(&mut *tx).await
            } else {
                sqlx::query(query)
                    .bind(business_id)
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await
            };
            if let Err(error) = result {
                let _ = tx.rollback().await;
                return Err(format!("delete invited user {name}: {error}"));
            }
        }
        tx.commit().await.map_err(|e| e.to_string())
    }

    pub async fn attach_user_to_business(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<bool, String> {
        let result = sqlx::query(
            "UPDATE users SET business_id = ? WHERE id = ? AND (business_id IS NULL OR business_id = 0)",
        )
        .bind((business_id != 0).then_some(business_id))
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn update_user_profile(&self, user_id: i64, full_name: &str) -> Result<(), String> {
        let full_name = full_name.trim();
        let value = (!full_name.is_empty()).then_some(full_name);
        sqlx::query("UPDATE users SET full_name = ?, updated_at = NOW() WHERE id = ?")
            .bind(value)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn get_business_by_id(
        &self,
        business_id: i64,
    ) -> Result<Option<(String, i64)>, String> {
        let row = sqlx::query("SELECT name, owner_id FROM businesses WHERE id = ?")
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(row.map(|row| (row.get::<String, _>(0), row.get::<i64, _>(1))))
    }

    pub async fn list_staff_users_by_business(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<StaffUser>, String> {
        let rows = sqlx::query(
            "SELECT u.id, u.email, COALESCE(u.full_name,'') AS full_name, CAST(u.created_at AS DATETIME) AS created_at, \
                    member.member_type, member.status AS member_status, \
                    CAST(member.status = 'pending' AND COALESCE(NOT ( \
                      provisioning.business_id = member.business_id \
                      AND provisioning.mode = 'direct_credentials' \
                      AND provisioning.state <> 'active'), TRUE) AS SIGNED) AS invitation_pending \
             FROM authorization_business_members AS member \
             JOIN users AS u ON u.id = member.user_id \
             LEFT JOIN user_provisioning_states AS provisioning ON provisioning.user_id = u.id \
             WHERE member.business_id = ? \
             ORDER BY u.created_at DESC, u.id DESC \
             LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut users = Vec::with_capacity(rows.len());
        for row in rows {
            users.push(StaffUser {
                id: row.get(0),
                email: row.get(1),
                full_name: row.get(2),
                created_at: row.get(3),
                member_type: row.get(4),
                is_active: row.get::<String, _>(5) == "active",
                invitation_pending: row.get::<i64, _>(6) != 0,
                ..Default::default()
            });
        }
        let user_ids: Vec<i64> = users.iter().map(|user| user.id).collect();
        let (mut groups, business_apps) = tokio::try_join!(
            self.groups_for_users(business_id, &user_ids),
            crate::authorization::get_business_apps(&self.pool, business_id),
        )?;
        let mut snapshots =
            load_snapshots(&self.pool, business_id, &user_ids, &business_apps).await?;
        for user in &mut users {
            user.groups = groups.remove(&user.id).unwrap_or_default();
            if let Some(snapshot) = snapshots.remove(&user.id) {
                apply_staff_authorization(user, snapshot);
            }
        }
        Ok(users)
    }

    /// The given users who have a membership in the business, whatever its status.
    pub async fn existing_member_ids(
        &self,
        business_id: i64,
        user_ids: &[i64],
    ) -> Result<HashSet<i64>, String> {
        let user_ids = unique_i64(user_ids);
        if user_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let mut query = QueryBuilder::<sqlx::MySql>::new(
            "SELECT member.user_id FROM authorization_business_members AS member \
             JOIN users AS u ON u.id = member.user_id WHERE member.business_id = ",
        );
        query.push_bind(business_id).push(" AND member.user_id IN ");
        push_ids(&mut query, &user_ids);
        Ok(query
            .build_query_scalar::<i64>()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .collect())
    }

    /// Whether the user owns the business or has an active membership in it. An
    /// owner may have no membership record.
    pub async fn is_active_member(&self, business_id: i64, user_id: i64) -> Result<bool, String> {
        sqlx::query_scalar::<_, i64>(
            "SELECT EXISTS (SELECT 1 FROM businesses WHERE id = ? AND owner_id = ?) \
                 OR EXISTS (SELECT 1 FROM authorization_business_members \
                            WHERE business_id = ? AND user_id = ? AND status = 'active')",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map(|found| found != 0)
        .map_err(|error| error.to_string())
    }

    pub async fn count_staff_users_by_business(&self, business_id: i64) -> Result<i64, String> {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM authorization_business_members WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    async fn groups_for_users(
        &self,
        business_id: i64,
        user_ids: &[i64],
    ) -> Result<HashMap<i64, Vec<GroupSummary>>, String> {
        let mut result: HashMap<i64, Vec<GroupSummary>> = HashMap::new();
        if user_ids.is_empty() {
            return Ok(result);
        }
        let mut query = QueryBuilder::<sqlx::MySql>::new(
            "SELECT m.user_id, g.id, g.name, g.color \
             FROM user_group_members m \
             JOIN user_groups g ON g.id = m.group_id AND g.business_id = m.business_id \
             WHERE m.user_id IN (",
        );
        {
            let mut separated = query.separated(", ");
            for id in user_ids {
                separated.push_bind(*id);
            }
        }
        query.push(") AND m.business_id = ");
        query.push_bind(business_id);
        query.push(" ORDER BY g.name");
        let rows = query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        for row in rows {
            result
                .entry(row.get::<i64, _>(0))
                .or_default()
                .push(GroupSummary {
                    id: row.get(1),
                    name: row.get(2),
                    color: row.get::<Option<String>, _>(3).unwrap_or_default(),
                });
        }
        Ok(result)
    }

    pub async fn get_staff_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<StaffUser, TeamError> {
        let row = sqlx::query(
            "SELECT u.id, u.email, COALESCE(u.full_name,'') AS full_name, CAST(u.created_at AS DATETIME) AS created_at, \
                    member.member_type, member.status AS member_status, \
                    CAST(member.status = 'pending' AND COALESCE(NOT ( \
                      provisioning.business_id = member.business_id \
                      AND provisioning.mode = 'direct_credentials' \
                      AND provisioning.state <> 'active'), TRUE) AS SIGNED) AS invitation_pending \
             FROM authorization_business_members AS member \
             JOIN users AS u ON u.id = member.user_id \
             LEFT JOIN user_provisioning_states AS provisioning ON provisioning.user_id = u.id \
             WHERE member.business_id = ? AND member.user_id = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| TeamError::Other(error.to_string()))?
        .ok_or(TeamError::UserNotFound)?;
        let mut member = StaffUser {
            id: row.get(0),
            email: row.get(1),
            full_name: row.get(2),
            created_at: row.get(3),
            member_type: row.get(4),
            is_active: row.get::<String, _>(5) == "active",
            invitation_pending: row.get::<i64, _>(6) != 0,
            ..Default::default()
        };
        let business_apps = crate::authorization::get_business_apps(&self.pool, business_id)
            .await
            .map_err(TeamError::Other)?;
        let snapshot = load_snapshot(&self.pool, business_id, user_id, &business_apps)
            .await
            .map_err(TeamError::Other)?
            .ok_or(TeamError::UserNotFound)?;
        apply_staff_authorization(&mut member, snapshot);
        member.groups = self
            .get_user_groups(business_id, user_id)
            .await
            .map_err(TeamError::Other)?;
        Ok(member)
    }

    pub async fn get_group(&self, business_id: i64, group_id: i64) -> Result<Group, String> {
        let row = sqlx::query(
            "SELECT id, business_id, name, COALESCE(description,'') AS description, color, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM user_groups WHERE id = ? AND business_id = ?",
        )
        .bind(group_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "sql: no rows in result set".to_string())?;
        let mut group = Group {
            id: row.get(0),
            business_id: row.get(1),
            name: row.get(2),
            description: row.get(3),
            color: row.get::<Option<String>, _>(4).unwrap_or_default(),
            created_at: row.get(5),
            updated_at: row.get(6),
            ..Default::default()
        };
        self.apply_group_authorization(business_id, std::slice::from_mut(&mut group))
            .await?;
        Ok(group)
    }

    async fn apply_group_authorization(
        &self,
        business_id: i64,
        groups: &mut [Group],
    ) -> Result<(), String> {
        let ids: Vec<i64> = groups.iter().map(|group| group.id).collect();
        if ids.is_empty() {
            return Ok(());
        }
        let mut query = QueryBuilder::<sqlx::MySql>::new(
            "SELECT group_id, app_id FROM authorization_license_assignments \
             WHERE status = 'active' AND business_id = ",
        );
        query.push_bind(business_id).push(" AND group_id IN ");
        push_ids(&mut query, &ids);
        query.push(" ORDER BY app_id");
        let mut licenses: HashMap<i64, Vec<String>> = HashMap::new();
        for (group_id, app_id) in query
            .build_query_as::<(i64, String)>()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?
        {
            licenses.entry(group_id).or_default().push(app_id);
        }

        let mut query = QueryBuilder::<sqlx::MySql>::new(
            "SELECT a.group_id, a.app_id, a.role_id, CAST(a.is_primary AS SIGNED), s.scope_type, s.scope_id \
             FROM authorization_role_assignments a \
             LEFT JOIN authorization_role_assignment_scopes s ON s.assignment_id = a.id \
             WHERE a.status = 'active' AND a.business_id = ",
        );
        query.push_bind(business_id).push(" AND a.group_id IN ");
        push_ids(&mut query, &ids);
        query.push(" ORDER BY a.id, s.scope_type, s.scope_id");
        let mut assignments: HashMap<i64, Vec<RoleAssignment>> = HashMap::new();
        for (group_id, app_id, role_id, is_primary, scope_type, scope_id) in query
            .build_query_as::<(i64, String, i64, i64, Option<String>, Option<String>)>()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?
        {
            let scopes = match (scope_type, scope_id) {
                (Some(scope_type), Some(id)) => vec![Scope { scope_type, id }],
                _ => Vec::new(),
            };
            assignments
                .entry(group_id)
                .or_default()
                .push(RoleAssignment {
                    app_id,
                    group_id: None,
                    role_ids: vec![role_id],
                    primary_role_id: (is_primary != 0).then_some(role_id),
                    source: AssignmentSource::Group,
                    scopes,
                    active: true,
                });
        }
        for group in groups {
            group.licensed_app_ids = licenses.remove(&group.id).unwrap_or_default();
            group.permission_profile_assignments =
                assignments.remove(&group.id).unwrap_or_default();
        }
        Ok(())
    }

    pub async fn list_groups(&self, business_id: i64) -> Result<Vec<Group>, String> {
        let rows = sqlx::query(
            "SELECT g.id, g.business_id, g.name, COALESCE(g.description,'') AS description, g.color, \
                    CAST(g.created_at AS DATETIME) AS created_at, CAST(g.updated_at AS DATETIME) AS updated_at, COUNT(m.user_id) \
             FROM user_groups g \
             LEFT JOIN user_group_members m ON m.group_id = g.id AND m.business_id = g.business_id \
             WHERE g.business_id = ? \
             GROUP BY g.id \
             ORDER BY g.created_at DESC LIMIT 500",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut groups = Vec::with_capacity(rows.len());
        for row in rows {
            groups.push(Group {
                id: row.get(0),
                business_id: row.get(1),
                name: row.get(2),
                description: row.get(3),
                color: row.get::<Option<String>, _>(4).unwrap_or_default(),
                member_count: row.get::<i64, _>(7) as i32,
                created_at: row.get(5),
                updated_at: row.get(6),
                ..Default::default()
            });
        }
        self.apply_group_authorization(business_id, &mut groups)
            .await?;
        Ok(groups)
    }

    async fn replace_group_authorization(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
        business_id: i64,
        actor_id: i64,
        group_id: i64,
        apps: &[String],
        assignments: &[AppRoleAssignmentInput],
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE authorization_license_assignments SET status = 'revoked', revoked_by = ?, revoked_at = NOW() \
             WHERE business_id = ? AND group_id = ? AND status = 'active'",
        )
        .bind(actor_id)
        .bind(business_id)
        .bind(group_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| e.to_string())?;
        sqlx::query(
            "UPDATE authorization_role_assignments SET status = 'revoked', revoked_by = ?, revoked_at = NOW() \
             WHERE business_id = ? AND group_id = ? AND status = 'active'",
        )
        .bind(actor_id)
        .bind(business_id)
        .bind(group_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| e.to_string())?;
        let apps = unique_apps(apps);
        if let Some(app_id) = apps.iter().find(|app_id| !is_tenant_app_id(app_id)) {
            return Err(format!("invalid app id: {app_id}"));
        }
        if !apps.is_empty() {
            let mut query = QueryBuilder::<sqlx::MySql>::new(
                "INSERT INTO authorization_license_assignments \
                   (business_id, group_id, app_id, source, status, granted_by) ",
            );
            query.push_values(&apps, |mut row, app_id| {
                row.push_bind(business_id)
                    .push_bind(group_id)
                    .push_bind(app_id.clone())
                    .push("'group', 'active'")
                    .push_bind(actor_id);
            });
            query
                .build()
                .execute(&mut **tx)
                .await
                .map_err(|e| e.to_string())?;
        }
        let assignments = with_hr_self_service(tx, &apps, assignments).await?;
        insert_role_assignments(
            tx,
            business_id,
            actor_id,
            AssignmentTarget::Group(group_id),
            &assignments,
        )
        .await?;
        sqlx::query(
            "INSERT INTO authorization_audit_events \
               (business_id, actor_user_id, target_group_id, action, source_client) \
             VALUES (?, ?, ?, 'group.authorization.updated', 'dash')",
        )
        .bind(business_id)
        .bind(actor_id)
        .bind(group_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn create_group(
        &self,
        actor_id: i64,
        business_id: i64,
        name: &str,
        description: &str,
        color: &str,
        apps: &[String],
        assignments: &[AppRoleAssignmentInput],
    ) -> Result<i64, String> {
        if actor_id <= 0 || business_id <= 0 {
            return Err("actor and business are required".into());
        }
        let mut tx = begin_read_committed(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        let result = sqlx::query(
            "INSERT INTO user_groups (business_id, name, description, color) VALUES (?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(name)
        .bind((!description.is_empty()).then_some(description))
        .bind((!color.is_empty()).then_some(color))
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        let group_id = result.last_insert_id() as i64;
        if let Err(error) = self
            .replace_group_authorization(
                &mut tx,
                business_id,
                actor_id,
                group_id,
                apps,
                assignments,
            )
            .await
        {
            let _ = tx.rollback().await;
            return Err(error);
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(group_id)
    }

    pub async fn update_group(
        &self,
        actor_id: i64,
        business_id: i64,
        group_id: i64,
        name: &str,
        description: &str,
        color: &str,
        apps: &[String],
        assignments: &[AppRoleAssignmentInput],
    ) -> Result<(), TeamError> {
        let mut tx = begin_read_committed(&self.pool)
            .await
            .map_err(|e| TeamError::Other(e.to_string()))?;
        let result = sqlx::query(
            "UPDATE user_groups SET name = ?, description = ?, color = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(name)
        .bind((!description.is_empty()).then_some(description))
        .bind((!color.is_empty()).then_some(color))
        .bind(group_id)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| TeamError::Other(e.to_string()))?;
        if result.rows_affected() == 0 {
            let exists = sqlx::query_scalar::<_, i64>(
                "SELECT 1 FROM user_groups WHERE id = ? AND business_id = ? LIMIT 1",
            )
            .bind(group_id)
            .bind(business_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| TeamError::Other(e.to_string()))?;
            if exists.is_none() {
                let _ = tx.rollback().await;
                return Err(TeamError::GroupNotFound);
            }
        }
        if let Err(error) = self
            .replace_group_authorization(
                &mut tx,
                business_id,
                actor_id,
                group_id,
                apps,
                assignments,
            )
            .await
        {
            let _ = tx.rollback().await;
            return Err(TeamError::Other(error));
        }
        tx.commit()
            .await
            .map_err(|e| TeamError::Other(e.to_string()))
    }

    pub async fn delete_group(&self, business_id: i64, group_id: i64) -> Result<(), TeamError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| TeamError::Other(e.to_string()))?;
        let statements = [
            "DELETE scope FROM authorization_role_assignment_scopes scope \
             JOIN authorization_role_assignments assignment ON assignment.id = scope.assignment_id \
             WHERE assignment.business_id = ? AND assignment.group_id = ?",
            "DELETE FROM authorization_role_assignments WHERE business_id = ? AND group_id = ?",
            "DELETE FROM authorization_license_assignments WHERE business_id = ? AND group_id = ?",
            "DELETE FROM user_group_members WHERE business_id = ? AND group_id = ?",
        ];
        for query in statements {
            sqlx::query(query)
                .bind(business_id)
                .bind(group_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| TeamError::Other(e.to_string()))?;
        }
        let result = sqlx::query("DELETE FROM user_groups WHERE id = ? AND business_id = ?")
            .bind(group_id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| TeamError::Other(e.to_string()))?;
        if result.rows_affected() == 0 {
            let _ = tx.rollback().await;
            return Err(TeamError::GroupNotFound);
        }
        tx.commit()
            .await
            .map_err(|e| TeamError::Other(e.to_string()))
    }

    pub async fn add_group_members(
        &self,
        group_id: i64,
        business_id: i64,
        added_by: i64,
        user_ids: &[i64],
    ) -> Result<(), String> {
        let user_ids = unique_i64(user_ids);
        if user_ids.is_empty() {
            return Ok(());
        }
        let mut query = QueryBuilder::<sqlx::MySql>::new(
            "INSERT INTO user_group_members (group_id, user_id, business_id, added_by) \
             SELECT g.id, m.user_id, g.business_id, ",
        );
        query.push_bind((added_by > 0).then_some(added_by)).push(
            " FROM user_groups g \
                 JOIN authorization_business_members m \
                   ON m.business_id = g.business_id AND m.status = 'active' AND m.user_id IN ",
        );
        push_ids(&mut query, &user_ids);
        query
            .push(" WHERE g.id = ")
            .push_bind(group_id)
            .push(" AND g.business_id = ")
            .push_bind(business_id)
            .push(
                " ON DUPLICATE KEY UPDATE business_id = VALUES(business_id), added_by = VALUES(added_by)",
            );
        query
            .build()
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn remove_group_member(
        &self,
        business_id: i64,
        group_id: i64,
        user_id: i64,
    ) -> Result<(), String> {
        sqlx::query(
            "DELETE FROM user_group_members WHERE group_id = ? AND user_id = ? AND business_id = ?",
        )
        .bind(group_id)
        .bind(user_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn get_group_detail(
        &self,
        business_id: i64,
        group_id: i64,
    ) -> Result<GroupDetail, String> {
        let group = self.get_group(business_id, group_id).await?;
        let rows = sqlx::query(
            "SELECT m.user_id, u.email, COALESCE(u.full_name,'') AS full_name, CAST(m.added_at AS DATETIME) AS added_at \
             FROM user_group_members m \
             JOIN users u ON u.id = m.user_id \
             WHERE m.group_id = ? AND m.business_id = ? \
             ORDER BY m.added_at DESC LIMIT 500",
        )
        .bind(group_id)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let members = rows
            .into_iter()
            .map(|row| GroupMember {
                user_id: row.get(0),
                email: row.get(1),
                full_name: row.get(2),
                added_at: row.get(3),
            })
            .collect();
        Ok(GroupDetail { group, members })
    }

    pub async fn group_member_ids(
        &self,
        business_id: i64,
        group_id: i64,
    ) -> Result<Vec<i64>, String> {
        sqlx::query_scalar::<_, i64>(
            "SELECT user_id FROM user_group_members WHERE group_id = ? AND business_id = ?",
        )
        .bind(group_id)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    pub async fn get_user_groups(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<GroupSummary>, String> {
        let rows = sqlx::query(
            "SELECT g.id, g.name, g.color FROM user_group_members m \
             JOIN user_groups g ON g.id = m.group_id AND g.business_id = m.business_id \
             WHERE m.user_id = ? AND m.business_id = ? ORDER BY g.name LIMIT 500",
        )
        .bind(user_id)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| GroupSummary {
                id: row.get(0),
                name: row.get(1),
                color: row.get::<Option<String>, _>(2).unwrap_or_default(),
            })
            .collect())
    }

    pub async fn create_invite_token(
        &self,
        user_id: i64,
        business_id: i64,
        token: &str,
        expires_at: NaiveDateTime,
    ) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO invite_tokens (user_id, business_id, token, expires_at) VALUES (?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(business_id)
        .bind(token)
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// Replaces the person's unused links with a new one. Any link that still works
    /// can set the account's password, so the earlier ones must not outlive it. Returns
    /// false, changing nothing, when the membership is no longer pending.
    pub async fn replace_invite_token(
        &self,
        user_id: i64,
        business_id: i64,
        token: &str,
        expires_at: NaiveDateTime,
    ) -> Result<bool, String> {
        let failed = |error: sqlx::Error| error.to_string();
        let mut tx = self.pool.begin().await.map_err(failed)?;
        let status: Option<String> = sqlx::query_scalar(
            "SELECT status FROM authorization_business_members \
             WHERE business_id = ? AND user_id = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(failed)?;
        if status.as_deref() != Some("pending") {
            return Ok(false);
        }
        sqlx::query(
            "UPDATE invite_tokens SET expires_at = LEAST(expires_at, NOW() - INTERVAL 1 SECOND) \
             WHERE user_id = ? AND business_id = ? AND used_at IS NULL",
        )
        .bind(user_id)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
        sqlx::query(
            "INSERT INTO invite_tokens (user_id, business_id, token, expires_at) VALUES (?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(business_id)
        .bind(token)
        .bind(expires_at)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        Ok(true)
    }

    pub async fn lookup_invite_token(&self, token: &str) -> Result<InviteTokenLookup, String> {
        let row = sqlx::query(
            "SELECT user_id, business_id, CAST(expires_at AS DATETIME) AS expires_at, CAST(used_at AS DATETIME) AS used_at FROM invite_tokens WHERE token = ?",
        )
        .bind(token)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(InviteTokenLookup::NotFound);
        };
        let invite = InviteTokenRow {
            user_id: row.get(0),
            business_id: row.get(1),
            expires_at: row.get(2),
            used_at: row.get(3),
        };
        if invite.used_at.is_some() {
            return Ok(InviteTokenLookup::AlreadyUsed(invite));
        }
        if chrono::Utc::now().naive_utc() > invite.expires_at {
            return Ok(InviteTokenLookup::Expired);
        }
        Ok(InviteTokenLookup::Valid(invite))
    }

    pub async fn get_inviting_business_name(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<String, TeamError> {
        if business_id <= 0 {
            return Err(TeamError::InviteNotFound);
        }
        let name = sqlx::query_scalar::<_, String>(
            "SELECT business.name FROM businesses AS business \
             JOIN authorization_business_members AS member \
               ON member.business_id = business.id AND member.user_id = ? AND member.status <> 'revoked' \
             WHERE business.id = ?",
        )
        .bind(user_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| TeamError::Other(e.to_string()))?;
        name.ok_or(TeamError::InviteNotFound)
    }

    pub async fn consume_invite_token(&self, token: &str) -> Result<(), TeamError> {
        let result = sqlx::query(
            "UPDATE invite_tokens SET used_at = NOW() \
             WHERE token = ? AND used_at IS NULL AND expires_at > NOW()",
        )
        .bind(token)
        .execute(&self.pool)
        .await
        .map_err(|e| TeamError::Other(e.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(TeamError::TokenAlreadyUsed);
        }
        Ok(())
    }

    pub async fn release_invite_token(&self, token: &str) -> Result<(), String> {
        sqlx::query("UPDATE invite_tokens SET used_at = NULL WHERE token = ?")
            .bind(token)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn set_password(&self, user_id: i64, password_hash: &str) -> Result<(), String> {
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
            .bind(password_hash)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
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
    ) -> Result<(), String> {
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
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// Marks an invited account as waiting, unless it is already active: the state is
    /// shared by all of a person's businesses, so changing it would lock them out of
    /// the others. The membership itself stays pending until they accept.
    pub async fn start_provisioning(
        &self,
        user_id: i64,
        business_id: i64,
        mode: &str,
        state: &str,
        password_change_required: bool,
    ) -> Result<(), String> {
        // MySQL assigns from left to right, so `state` has to change last.
        sqlx::query(
            "INSERT INTO user_provisioning_states \
               (user_id, business_id, mode, state, email_verified, password_change_required) \
             VALUES (?, ?, ?, ?, FALSE, ?) \
             ON DUPLICATE KEY UPDATE \
               business_id = IF(state = 'active', business_id, VALUES(business_id)), \
               mode = IF(state = 'active', mode, VALUES(mode)), \
               email_verified = IF(state = 'active', email_verified, VALUES(email_verified)), \
               password_change_required = \
                 IF(state = 'active', password_change_required, VALUES(password_change_required)), \
               updated_at = IF(state = 'active', updated_at, NOW()), \
               state = IF(state = 'active', state, VALUES(state))",
        )
        .bind(user_id)
        .bind(business_id)
        .bind(mode)
        .bind(state)
        .bind(password_change_required)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn activate_normalized_authorization(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        for query in [
            "UPDATE authorization_business_members SET status = 'active', \
                  authorization_version = authorization_version + 1, updated_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
            "UPDATE authorization_license_assignments SET status = 'active' \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
            "UPDATE authorization_role_assignments SET status = 'active' \
             WHERE business_id = ? AND user_id = ? AND status = 'pending'",
        ] {
            sqlx::query(query)
                .bind(business_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
        sqlx::query(
            "UPDATE invite_tokens SET used_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND used_at IS NULL AND expires_at > NOW()",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())
    }

    pub async fn upsert_normalized_authorization(
        &self,
        business_id: i64,
        actor_id: i64,
        user_id: i64,
        apps: &[String],
        member_type: &str,
        member_status: &str,
        assignments: &[AppRoleAssignmentInput],
        group_ids: &[i64],
    ) -> Result<(), TeamError> {
        if business_id <= 0 || actor_id <= 0 || user_id <= 0 {
            return Err(TeamError::Other(
                "business, actor, and user are required".into(),
            ));
        }
        let access = check_member_access(apps, member_type, member_status, assignments, group_ids)?;
        let mut tx = begin_read_committed(&self.pool)
            .await
            .map_err(|e| TeamError::Other(e.to_string()))?;
        if let Err(error) =
            write_member_access(&mut tx, business_id, actor_id, &[user_id], false, &access).await
        {
            let _ = tx.rollback().await;
            return Err(TeamError::Other(error));
        }
        tx.commit()
            .await
            .map_err(|e| TeamError::Other(e.to_string()))
    }

    /// Which of these addresses already have an account.
    pub async fn known_emails(&self, emails: &[String]) -> Result<Vec<String>, String> {
        let mut query =
            QueryBuilder::<sqlx::MySql>::new("SELECT email FROM users WHERE email IN (");
        let mut list = query.separated(", ");
        for email in emails {
            list.push_bind(email);
        }
        query.push(")");
        query
            .build_query_scalar()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())
    }

    /// Creates accounts, access, HR records and invite tokens for people who have
    /// no account yet, all with the same access. Either everyone is saved or nobody
    /// is. Returns the new user ids in the order of `invites`, pairs of an email
    /// address and a token.
    pub async fn invite_new_people(
        &self,
        business_id: i64,
        actor_id: i64,
        invites: &[(String, String)],
        input: &BulkInviteInput,
        member_type: &str,
        expires_at: NaiveDateTime,
    ) -> Result<Vec<i64>, TeamError> {
        if business_id <= 0 || actor_id <= 0 || invites.is_empty() {
            return Err(TeamError::Other(
                "business, actor, and people are required".into(),
            ));
        }
        let access = check_member_access(
            &input.licensed_app_ids,
            member_type,
            "pending",
            &input.permission_profile_assignments,
            &input.group_ids,
        )?;
        let mut tx = begin_read_committed(&self.pool)
            .await
            .map_err(|error| TeamError::Other(error.to_string()))?;
        let user_ids =
            match write_new_people(&mut tx, business_id, actor_id, invites, &access, expires_at)
                .await
            {
                Ok(user_ids) => user_ids,
                Err(error) => {
                    let _ = tx.rollback().await;
                    return Err(TeamError::Other(error));
                }
            };
        tx.commit()
            .await
            .map_err(|error| TeamError::Other(error.to_string()))?;
        Ok(user_ids)
    }

    pub async fn list_access_requests(
        &self,
        business_id: i64,
    ) -> Result<Vec<AccessRequest>, String> {
        let rows = sqlx::query(
            "SELECT ar.id, ar.user_id, ar.app, ar.status, CAST(ar.created_at AS DATETIME) AS created_at, \
                    COALESCE(u.full_name,'') AS requester_name, COALESCE(u.email,'') AS requester_email \
             FROM access_requests ar JOIN users u ON u.id = ar.user_id \
             WHERE ar.business_id = ? AND ar.status = 'pending' \
             ORDER BY ar.created_at DESC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| AccessRequest {
                id: row.get(0),
                user_id: row.get(1),
                app: row.get(2),
                requester_name: row.get(5),
                requester_email: row.get(6),
                created_at: row.get(4),
            })
            .collect())
    }

    pub async fn create_access_request(
        &self,
        business_id: i64,
        user_id: i64,
        app: &str,
    ) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO access_requests (business_id, user_id, app) VALUES (?, ?, ?) \
             ON DUPLICATE KEY UPDATE status = 'pending', created_at = NOW()",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(app)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// Gives `access`, if any, and closes the request. Someone who is not an active
    /// member gets nothing: the membership stays locked until both are saved, so a
    /// removal at the same moment is not undone.
    pub(super) async fn grant_access_request(
        &self,
        business_id: i64,
        actor_id: i64,
        user_id: i64,
        request_id: i64,
        access: Option<&MemberAccess<'_>>,
    ) -> Result<(), TeamError> {
        let failed = |error: sqlx::Error| TeamError::Other(error.to_string());
        let mut tx = begin_read_committed(&self.pool).await.map_err(failed)?;
        let membership: Option<String> = sqlx::query_scalar(
            "SELECT status FROM authorization_business_members \
             WHERE business_id = ? AND user_id = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(failed)?;
        let active = membership.as_deref() == Some("active");
        if let Some(access) = access.filter(|_| active) {
            write_member_access(&mut tx, business_id, actor_id, &[user_id], false, access)
                .await
                .map_err(TeamError::Other)?;
        }
        sqlx::query(
            "UPDATE access_requests SET status = ? WHERE id = ? AND business_id = ? AND user_id = ?",
        )
        .bind(if active { "approved" } else { "rejected" })
        .bind(request_id)
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        if active {
            Ok(())
        } else {
            Err(TeamError::InactiveMember)
        }
    }

    pub async fn get_admins_and_owner_user_ids(
        &self,
        business_id: i64,
    ) -> Result<Vec<i64>, String> {
        sqlx::query_scalar::<_, i64>(
            "SELECT b.owner_id AS user_id FROM businesses b WHERE b.id = ? \
             UNION \
             SELECT member.user_id FROM authorization_business_members member \
             WHERE member.business_id = ? AND member.member_type = 'admin' AND member.status = 'active'",
        )
        .bind(business_id)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    pub async fn deactivate_user(
        &self,
        business_id: i64,
        actor_id: i64,
        user_id: i64,
    ) -> Result<(), TeamError> {
        if business_id <= 0 || actor_id <= 0 || user_id <= 0 {
            return Err(TeamError::UserNotFound);
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| TeamError::Other(e.to_string()))?;
        let result = sqlx::query(
            "UPDATE authorization_business_members \
             SET status = 'revoked', authorization_version = authorization_version + 1, updated_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND status <> 'revoked'",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| TeamError::Other(e.to_string()))?;
        if result.rows_affected() == 0 {
            let _ = tx.rollback().await;
            return Err(TeamError::UserNotFound);
        }
        sqlx::query(
            "UPDATE authorization_license_assignments SET status = 'revoked', revoked_at = NOW(), revoked_by = ? \
             WHERE business_id = ? AND user_id = ? AND status IN ('pending', 'active')",
        )
        .bind(actor_id)
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| TeamError::Other(e.to_string()))?;
        sqlx::query(
            "UPDATE authorization_role_assignments SET status = 'revoked', revoked_at = NOW(), revoked_by = ? \
             WHERE business_id = ? AND user_id = ? AND status IN ('pending', 'active')",
        )
        .bind(actor_id)
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| TeamError::Other(e.to_string()))?;
        sqlx::query("DELETE FROM user_group_members WHERE business_id = ? AND user_id = ?")
            .bind(business_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| TeamError::Other(e.to_string()))?;
        sqlx::query(
            "UPDATE invite_tokens SET expires_at = NOW() - INTERVAL 1 DAY \
             WHERE business_id = ? AND user_id = ? AND used_at IS NULL AND expires_at > NOW()",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| TeamError::Other(e.to_string()))?;
        sqlx::query(
            "INSERT INTO authorization_audit_events \
               (business_id, actor_user_id, target_user_id, action, source_client) \
             VALUES (?, ?, ?, 'member.deactivated', 'dash')",
        )
        .bind(business_id)
        .bind(actor_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| TeamError::Other(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| TeamError::Other(e.to_string()))
    }

    /// Terminated employees who still have access or an open invitation to revoke.
    pub async fn list_terminated_employees(&self) -> Result<Vec<(i64, i64)>, String> {
        let rows = sqlx::query_as::<_, (i64, i64)>(
            "SELECT DISTINCT e.business_id, e.user_id FROM hr_employees e \
             WHERE e.status = 'terminated' AND e.user_id IS NOT NULL AND ( \
                 EXISTS (SELECT 1 FROM authorization_business_members m \
                         WHERE m.business_id = e.business_id AND m.user_id = e.user_id AND m.status <> 'revoked') \
                 OR EXISTS (SELECT 1 FROM authorization_license_assignments l \
                         WHERE l.business_id = e.business_id AND l.user_id = e.user_id AND l.status = 'active') \
                 OR EXISTS (SELECT 1 FROM authorization_role_assignments a \
                         WHERE a.business_id = e.business_id AND a.user_id = e.user_id AND a.status = 'active') \
                 OR EXISTS (SELECT 1 FROM invite_tokens t \
                         WHERE t.business_id = e.business_id AND t.user_id = e.user_id \
                           AND t.used_at IS NULL AND t.expires_at > NOW())) \
             ORDER BY e.business_id, e.user_id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows)
    }

    pub async fn revoke_business_user_permissions(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let outcome: Result<i64, String> = async {
            let mut changed = 0i64;
            for query in [
                "UPDATE authorization_business_members \
                 SET status = 'revoked', authorization_version = authorization_version + 1, updated_at = NOW() \
                 WHERE business_id = ? AND user_id = ? AND status <> 'revoked'",
                "UPDATE authorization_license_assignments \
                 SET status = 'revoked', revoked_at = NOW() \
                 WHERE business_id = ? AND user_id = ? AND status IN ('pending', 'active')",
                "UPDATE authorization_role_assignments \
                 SET status = 'revoked', revoked_at = NOW() \
                 WHERE business_id = ? AND user_id = ? AND status IN ('pending', 'active')",
            ] {
                let result = sqlx::query(query)
                    .bind(business_id)
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| error.to_string())?;
                changed += result.rows_affected() as i64;
            }
            sqlx::query(
                "UPDATE invite_tokens SET expires_at = NOW() - INTERVAL 1 DAY \
                 WHERE business_id = ? AND user_id = ? AND used_at IS NULL AND expires_at > NOW()",
            )
            .bind(business_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
            if changed > 0 {
                sqlx::query(
                    "INSERT INTO authorization_audit_events \
                       (business_id, target_user_id, action, reason, source_client) \
                     VALUES (?, ?, 'member.authorization.revoked.termination', \
                             'HR employee terminated', 'app')",
                )
                .bind(business_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
            }
            Ok(changed)
        }
        .await;
        match outcome {
            Ok(changed) => {
                tx.commit().await.map_err(|error| error.to_string())?;
                Ok(changed)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn count_active_members(&self, business_id: i64) -> Result<i64, String> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM ( \
                SELECT b.owner_id AS user_id FROM businesses b \
                JOIN users u ON u.id = b.owner_id \
                WHERE b.id = ? AND COALESCE(b.is_active, TRUE) = TRUE AND COALESCE(u.is_banned, FALSE) = FALSE \
                UNION \
                SELECT member.user_id FROM authorization_business_members member \
                JOIN businesses b ON b.id = member.business_id \
                JOIN users u ON u.id = member.user_id \
                WHERE member.business_id = ? AND COALESCE(b.is_active, TRUE) = TRUE \
                  AND member.status = 'active' AND COALESCE(u.is_banned, FALSE) = FALSE \
             ) active_users",
        )
        .bind(business_id)
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(count)
    }

    pub async fn record_seat_change(&self, business_id: i64, new_count: i64) -> Result<(), String> {
        let now = chrono::Utc::now().naive_utc();
        let yesterday = now - chrono::Duration::days(1);
        let billing_month = now.date().with_day(1).unwrap_or(now.date());
        let billing_month = billing_month.and_hms_opt(0, 0, 0).unwrap_or(now);
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let sub = sqlx::query(
            "SELECT s.id, p.price_per_seat_cents, p.max_seats FROM subscriptions s \
             JOIN plans p ON p.id = s.plan_id WHERE s.business_id = ? FOR UPDATE",
        )
        .bind(business_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "sql: no rows in result set".to_string())?;
        let subscription_id: i64 = sub.get(0);
        let price_per_seat_cents: i64 = sub.get(1);
        sqlx::query("UPDATE seat_periods SET period_end = ? WHERE subscription_id = ? AND period_end IS NULL")
            .bind(yesterday)
            .bind(subscription_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query(
            "INSERT INTO seat_periods \
               (subscription_id, business_id, seat_count, price_per_seat_cents, period_start, billing_month) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(subscription_id)
        .bind(business_id)
        .bind(new_count as i32)
        .bind(price_per_seat_cents)
        .bind(now)
        .bind(billing_month)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        sqlx::query(
            "UPDATE subscriptions SET seat_count = ?, updated_at = CURRENT_TIMESTAMP WHERE business_id = ?",
        )
        .bind(new_count as i32)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())
    }

    pub async fn role_grants(
        &self,
        business_id: i64,
        role_ids: &[i64],
    ) -> Result<HashMap<i64, (String, Vec<String>)>, String> {
        crate::authorization::get_role_grants(&self.pool, business_id, role_ids).await
    }
}
