use std::collections::{HashMap, HashSet};

use onion_platform::authorization::{
    permissions_for_role, AssignmentSource, License, ProvisioningState, Role, RoleAssignment,
    Scope, Snapshot,
};
use sqlx::{MySql, QueryBuilder};

use super::{format_rfc3339, IdentityRepository, NaiveDateTime};

struct Member {
    is_owner: bool,
    is_admin: bool,
    membership_active: bool,
    authorization_version: i64,
}

fn push_ids(query: &mut QueryBuilder<'_, MySql>, ids: &[i64]) {
    let mut list = query.separated(",");
    for id in ids {
        list.push_bind(*id);
    }
}

fn text(error: sqlx::Error) -> String {
    error.to_string()
}

/// Who a licence or role reaches: the person it names, or everyone in its group.
fn reached<'a>(
    user: Option<i64>,
    group: Option<i64>,
    groups: &'a HashMap<i64, Vec<i64>>,
) -> impl Iterator<Item = i64> + 'a {
    let members = group.and_then(|id| groups.get(&id));
    user.into_iter()
        .chain(members.into_iter().flatten().copied())
}

impl IdentityRepository {
    /// The snapshots `get_authorization_snapshot` builds, for many people of one
    /// business in a fixed number of statements. People without an active account
    /// or any tie to the business are left out.
    pub async fn get_authorization_snapshots(
        &self,
        business_id: i64,
        user_ids: &[i64],
    ) -> Result<HashMap<i64, Snapshot>, String> {
        let wanted: HashSet<i64> = user_ids.iter().copied().filter(|id| *id > 0).collect();
        if business_id <= 0 || wanted.is_empty() {
            return Ok(HashMap::new());
        }
        let business = sqlx::query_as::<_, (i64, Option<String>)>(
            "SELECT CAST(b.owner_id AS SIGNED), \
                    CAST(COALESCE( \
                        (SELECT p.apps FROM subscriptions s JOIN plans p ON p.id = s.plan_id WHERE s.business_id = b.id LIMIT 1), \
                        (SELECT apps FROM plans WHERE slug = 'free' LIMIT 1) \
                    ) AS CHAR) \
             FROM businesses b WHERE b.id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(text)?;
        let Some((owner_id, plan_apps)) = business else {
            return Ok(HashMap::new());
        };
        let plan_apps: Vec<String> = plan_apps
            .and_then(|apps| serde_json::from_str(&apps).ok())
            .unwrap_or_default();

        let wanted: Vec<i64> = wanted.into_iter().collect();
        let members = self.load_members(business_id, owner_id, &wanted).await?;
        if members.is_empty() {
            return Ok(HashMap::new());
        }
        let ids: Vec<i64> = members.keys().copied().collect();
        let groups = self.load_group_members(business_id, &ids).await?;
        let mut licenses = self
            .load_people_licenses(business_id, &ids, &groups)
            .await?;
        let mut assignments = self
            .load_people_assignments(business_id, &ids, &groups)
            .await?;
        let roles = self.load_roles_with_permissions(business_id).await?;
        let all_permissions = self.load_permission_catalog().await?;

        let mut role_permissions: HashMap<i64, Vec<String>> = HashMap::new();
        Ok(members
            .into_iter()
            .map(|(user_id, member)| {
                let assignments = assignments.remove(&user_id).unwrap_or_default();
                let mut dash_permissions: Vec<String> = Vec::new();
                for assignment in assignments.iter().filter(|a| a.app_id == "dash") {
                    for role_id in &assignment.role_ids {
                        let granted = role_permissions
                            .entry(*role_id)
                            .or_insert_with(|| permissions_for_role(*role_id, &roles));
                        for permission in granted {
                            if !dash_permissions.contains(permission) {
                                dash_permissions.push(permission.clone());
                            }
                        }
                    }
                }
                let source: Vec<&String> = if member.is_owner || member.is_admin {
                    plan_apps.iter().collect()
                } else {
                    assignments.iter().map(|a| &a.app_id).collect()
                };
                let mut subscribed_apps: Vec<String> = Vec::new();
                for app in source {
                    if !app.is_empty() && app != "dash" && !subscribed_apps.contains(app) {
                        subscribed_apps.push(app.clone());
                    }
                }
                let snapshot = Snapshot {
                    business_id,
                    is_owner: member.is_owner,
                    is_admin: member.is_admin,
                    membership_active: member.membership_active,
                    subscribed_apps,
                    dash_permissions,
                    licenses: licenses.remove(&user_id).unwrap_or_default(),
                    assignments,
                    roles: roles.clone(),
                    all_permissions: all_permissions.clone(),
                    authorization_version: member.authorization_version,
                };
                (user_id, snapshot)
            })
            .collect())
    }

    async fn load_members(
        &self,
        business_id: i64,
        owner_id: i64,
        user_ids: &[i64],
    ) -> Result<HashMap<i64, Member>, String> {
        let mut query = QueryBuilder::new(
            "SELECT u.id, provisioning.state, member.status, member.member_type, \
                    CAST(COALESCE(member.authorization_version, 1) AS SIGNED) \
             FROM users u \
             JOIN user_provisioning_states provisioning ON provisioning.user_id = u.id \
             LEFT JOIN authorization_business_members member \
               ON member.user_id = u.id AND member.business_id = ",
        );
        query.push_bind(business_id).push(" WHERE u.id IN (");
        push_ids(&mut query, user_ids);
        query.push(")");
        let rows = query
            .build_query_as::<(i64, String, Option<String>, Option<String>, i64)>()
            .persistent(false)
            .fetch_all(&self.pool)
            .await
            .map_err(text)?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, state, status, member_type, authorization_version)| {
                let is_owner = id == owner_id;
                if ProvisioningState::parse(&state) != ProvisioningState::Active
                    || !(is_owner || status.is_some())
                {
                    return None;
                }
                Some((
                    id,
                    Member {
                        is_owner,
                        is_admin: member_type.as_deref() == Some("admin"),
                        membership_active: is_owner || status.as_deref() == Some("active"),
                        authorization_version,
                    },
                ))
            })
            .collect())
    }

    async fn load_group_members(
        &self,
        business_id: i64,
        user_ids: &[i64],
    ) -> Result<HashMap<i64, Vec<i64>>, String> {
        let mut query = QueryBuilder::new(
            "SELECT group_id, user_id FROM user_group_members WHERE business_id = ",
        );
        query.push_bind(business_id).push(" AND user_id IN (");
        push_ids(&mut query, user_ids);
        query.push(")");
        let rows = query
            .build_query_as::<(i64, i64)>()
            .persistent(false)
            .fetch_all(&self.pool)
            .await
            .map_err(text)?;
        let mut groups: HashMap<i64, Vec<i64>> = HashMap::new();
        for (group_id, user_id) in rows {
            groups.entry(group_id).or_default().push(user_id);
        }
        Ok(groups)
    }

    async fn load_people_licenses(
        &self,
        business_id: i64,
        user_ids: &[i64],
        groups: &HashMap<i64, Vec<i64>>,
    ) -> Result<HashMap<i64, Vec<License>>, String> {
        let mut query = QueryBuilder::new(
            "SELECT user_id, group_id, app_id, source, \
                    CAST(granted_at AS DATETIME), CAST(revoked_at AS DATETIME) \
             FROM authorization_license_assignments \
             WHERE status = 'active' AND business_id = ",
        );
        query.push_bind(business_id);
        push_reach(&mut query, "", user_ids, groups);
        type Row = (
            Option<i64>,
            Option<i64>,
            String,
            String,
            Option<NaiveDateTime>,
            Option<NaiveDateTime>,
        );
        let rows = query
            .build_query_as::<Row>()
            .persistent(false)
            .fetch_all(&self.pool)
            .await
            .map_err(text)?;
        let mut people: HashMap<i64, Vec<License>> = HashMap::new();
        for (user, group_id, app_id, source, granted_at, revoked_at) in rows {
            let license = License {
                app_id,
                source: AssignmentSource::parse(&source),
                active: true,
                group_id,
                granted_at: granted_at
                    .map(format_rfc3339)
                    .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string()),
                revoked_at: revoked_at.map(format_rfc3339),
            };
            for id in reached(user, group_id, groups) {
                people.entry(id).or_default().push(license.clone());
            }
        }
        Ok(people)
    }

    async fn load_people_assignments(
        &self,
        business_id: i64,
        user_ids: &[i64],
        groups: &HashMap<i64, Vec<i64>>,
    ) -> Result<HashMap<i64, Vec<RoleAssignment>>, String> {
        let mut query = QueryBuilder::new(
            "SELECT a.id, a.user_id, a.group_id, a.app_id, a.role_id, a.source, \
                    CAST(a.is_primary AS SIGNED), s.scope_type, s.scope_id \
             FROM authorization_role_assignments a \
             LEFT JOIN authorization_role_assignment_scopes s ON s.assignment_id = a.id \
             WHERE a.status = 'active' AND a.business_id = ",
        );
        query.push_bind(business_id);
        push_reach(&mut query, "a.", user_ids, groups);
        query.push(" ORDER BY a.id");
        type Row = (
            i64,
            Option<i64>,
            Option<i64>,
            String,
            i64,
            String,
            i64,
            Option<String>,
            Option<String>,
        );
        let rows = query
            .build_query_as::<Row>()
            .persistent(false)
            .fetch_all(&self.pool)
            .await
            .map_err(text)?;
        // One row per scope, so rows of the same assignment follow each other.
        let mut found: Vec<(i64, Option<i64>, RoleAssignment)> = Vec::new();
        for (id, user, group_id, app_id, role_id, source, is_primary, scope_type, scope_id) in rows
        {
            if found.last().is_none_or(|(last, _, _)| *last != id) {
                let assignment = RoleAssignment {
                    app_id,
                    group_id,
                    role_ids: vec![role_id],
                    primary_role_id: (is_primary != 0).then_some(role_id),
                    source: AssignmentSource::parse(&source),
                    scopes: Vec::new(),
                    active: true,
                };
                found.push((id, user, assignment));
            }
            if let (Some(scope_type), Some(id), Some((_, _, assignment))) =
                (scope_type, scope_id, found.last_mut())
            {
                assignment.scopes.push(Scope { scope_type, id });
            }
        }
        let mut people: HashMap<i64, Vec<RoleAssignment>> = HashMap::new();
        for (_, user, assignment) in found {
            for id in reached(user, assignment.group_id, groups) {
                people.entry(id).or_default().push(assignment.clone());
            }
        }
        Ok(people)
    }

    async fn load_roles_with_permissions(&self, business_id: i64) -> Result<Vec<Role>, String> {
        let mut roles = self.load_roles(business_id).await?;
        let rows = sqlx::query_as::<_, (i64, String)>(
            "SELECT rp.role_id, rp.permission_key \
             FROM authorization_role_permissions rp \
             JOIN authorization_roles r ON r.id = rp.role_id \
             WHERE r.business_id IN (0, ?) AND r.lifecycle = 'active'",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(text)?;
        let mut by_role: HashMap<i64, Vec<String>> = HashMap::new();
        for (role_id, permission) in rows {
            by_role.entry(role_id).or_default().push(permission);
        }
        for role in &mut roles {
            role.permissions = by_role.remove(&role.id).unwrap_or_default();
        }
        Ok(roles)
    }
}

/// Limits a licence or role query to rows that reach one of the people.
fn push_reach(
    query: &mut QueryBuilder<'_, MySql>,
    table: &str,
    user_ids: &[i64],
    groups: &HashMap<i64, Vec<i64>>,
) {
    query.push(format!(" AND ({table}user_id IN ("));
    push_ids(query, user_ids);
    query.push(")");
    if !groups.is_empty() {
        let group_ids: Vec<i64> = groups.keys().copied().collect();
        query.push(format!(" OR {table}group_id IN ("));
        push_ids(query, &group_ids);
        query.push(")");
    }
    query.push(")");
}
