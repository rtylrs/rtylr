use std::collections::{HashMap, HashSet};

pub const APP_HUB: &str = "hub";
pub const APP_POS: &str = "pos";
pub const APP_ERP: &str = "erp";
pub const APP_HR: &str = "hr";
pub const APP_CRM: &str = "crm";
pub const APP_FINANCE: &str = "finance";
pub const APP_FLOW: &str = "flow";
pub const APP_INSIGHTS: &str = "insights";
pub const APP_MENU: &str = "menu";
pub const APP_RECRUIT: &str = "recruit";

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum AssignmentSource {
    #[default]
    Explicit,
    Group,
    System,
    Other(String),
}

impl AssignmentSource {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "explicit" => Self::Explicit,
            "group" => Self::Group,
            "system" => Self::System,
            other => Self::Other(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scope {
    pub scope_type: String,
    pub id: String,
}

#[derive(Debug, Clone, Default)]
pub struct Role {
    pub id: i64,
    pub app_id: Option<String>,
    pub key: String,
    pub display_name: String,
    pub description: String,
    pub parent_role_id: Option<i64>,
    pub permissions: Vec<String>,
    pub level: i32,
    pub is_archived: bool,
    pub is_system: bool,
    pub assignment_mode: String,
}

#[derive(Debug, Clone)]
pub struct License {
    pub app_id: String,
    pub source: AssignmentSource,
    pub active: bool,
    pub group_id: Option<i64>,
    pub granted_at: String,
    pub revoked_at: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RoleAssignment {
    pub app_id: String,
    pub group_id: Option<i64>,
    pub role_ids: Vec<i64>,
    pub primary_role_id: Option<i64>,
    pub source: AssignmentSource,
    pub scopes: Vec<Scope>,
    pub active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub business_id: i64,
    pub is_owner: bool,
    pub is_admin: bool,
    pub membership_active: bool,
    pub subscribed_apps: Vec<String>,
    pub dash_permissions: Vec<String>,
    pub licenses: Vec<License>,
    pub assignments: Vec<RoleAssignment>,
    pub roles: Vec<Role>,
    pub all_permissions: Vec<String>,
    pub authorization_version: i64,
}

/// The business a request runs in, as read by its access check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestBusiness {
    pub id: i64,
    pub owner_id: i64,
    /// `None` when the column is NULL, which membership checks treat as active
    /// and the subscription check does not.
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct EffectiveAppAccess {
    pub app_id: String,
    pub licensed: bool,
    pub has_access: bool,
    pub permissions: Vec<String>,
    pub permission_scopes: HashMap<String, Vec<Scope>>,
    pub sources: Vec<AssignmentSource>,
}

#[derive(Debug, Clone, Default)]
pub struct EffectiveAccess {
    pub business_id: i64,
    pub dash_permissions: Vec<String>,
    pub subscribed_apps: Vec<String>,
    pub licenses: Vec<License>,
    pub apps: Vec<EffectiveAppAccess>,
    pub is_owner: bool,
    pub is_admin: bool,
    pub authorization_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvisioningState {
    PendingInvitation,
    PendingActivation,
    Active,
    Suspended,
    Revoked,
    Other(String),
}

impl ProvisioningState {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "pending_invitation" => Self::PendingInvitation,
            "pending_activation" => Self::PendingActivation,
            "active" => Self::Active,
            "suspended" => Self::Suspended,
            "revoked" => Self::Revoked,
            other => Self::Other(other.to_string()),
        }
    }

    pub fn is_active_state(&self) -> bool {
        matches!(self, Self::Active)
    }
}

#[derive(Debug, Clone)]
pub struct ProvisioningStatus {
    pub mode: String,
    pub state: ProvisioningState,
    pub email_verified: bool,
    pub password_change_required: bool,
    pub mfa_required: bool,
    pub mfa_enrolled: bool,
    pub mfa_verified: bool,
    pub recovery_available: bool,
}

pub fn resolve(snapshot: Snapshot) -> EffectiveAccess {
    let is_owner = snapshot.membership_active && snapshot.is_owner;
    let is_admin = snapshot.membership_active && snapshot.is_admin;
    let roles_by_id: HashMap<i64, Role> = snapshot
        .roles
        .iter()
        .cloned()
        .map(|role| (role.id, role))
        .collect();

    let mut dash_permissions = Vec::new();
    if snapshot.membership_active {
        let mut base = snapshot.dash_permissions.clone();
        base.push("hub:dashboard:view".to_string());
        dash_permissions = unique_sorted(base);
        if is_owner || is_admin {
            dash_permissions = permissions_for_app(&snapshot.all_permissions, APP_HUB);
        }
    }

    let mut apps = Vec::new();
    let mut seen_apps = HashSet::new();
    for app_id in &snapshot.subscribed_apps {
        if seen_apps.insert(app_id.clone()) {
            apps.push(app_id.clone());
        }
    }
    apps.sort();

    let mut resolved = EffectiveAccess {
        business_id: snapshot.business_id,
        dash_permissions,
        subscribed_apps: apps.clone(),
        licenses: snapshot.licenses.clone(),
        apps: Vec::with_capacity(apps.len()),
        is_owner,
        is_admin,
        authorization_version: snapshot.authorization_version,
    };

    for app_id in apps {
        resolved.apps.push(resolve_app(
            &snapshot,
            &roles_by_id,
            &app_id,
            is_owner || is_admin,
        ));
    }
    resolved
}

fn resolve_app(
    snapshot: &Snapshot,
    roles_by_id: &HashMap<i64, Role>,
    app_id: &str,
    is_privileged: bool,
) -> EffectiveAppAccess {
    let mut licensed = false;
    let mut sources = Vec::new();
    for license in &snapshot.licenses {
        if license.app_id != app_id
            || !license.active
            || !valid_source_target(&license.source, license.group_id)
        {
            continue;
        }
        licensed = true;
        append_unique_source(&mut sources, license.source.clone());
    }
    if snapshot.membership_active && is_privileged {
        licensed = true;
        append_unique_source(&mut sources, AssignmentSource::System);
    }

    let mut access = EffectiveAppAccess {
        app_id: app_id.to_string(),
        licensed,
        has_access: false,
        permissions: Vec::new(),
        permission_scopes: HashMap::new(),
        sources,
    };
    if !snapshot.membership_active {
        return access;
    }

    if is_privileged {
        access.has_access = true;
        access.permissions = permissions_for_app(&snapshot.all_permissions, app_id);
        for permission in &access.permissions {
            access
                .permission_scopes
                .insert(permission.clone(), Vec::new());
        }
        append_unique_source(&mut access.sources, AssignmentSource::System);
        return access;
    }
    if !licensed {
        return access;
    }

    for assignment in &snapshot.assignments {
        if assignment.app_id != app_id
            || !assignment.active
            || !valid_source_target(&assignment.source, assignment.group_id)
        {
            continue;
        }
        let mut assignment_permissions = Vec::new();
        let mut valid_assignment = false;
        for role_id in &assignment.role_ids {
            let Some(role) = roles_by_id.get(role_id) else {
                continue;
            };
            if role.is_archived || role.app_id.as_deref() != Some(app_id) {
                continue;
            }
            valid_assignment = true;
            for permission in inherited_permissions(role, roles_by_id, &mut HashSet::new()) {
                append_unique_string(&mut assignment_permissions, permission);
            }
        }
        if !valid_assignment {
            continue;
        }
        access.has_access = true;
        append_unique_source(&mut access.sources, assignment.source.clone());
        for permission in assignment_permissions {
            append_unique_string(&mut access.permissions, permission.clone());
            match access.permission_scopes.get_mut(&permission) {
                None => {
                    access
                        .permission_scopes
                        .insert(permission, assignment.scopes.clone());
                }
                Some(current) => {
                    if current.is_empty() || assignment.scopes.is_empty() {
                        current.clear();
                    } else {
                        for scope in &assignment.scopes {
                            if !current.contains(scope) {
                                current.push(scope.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    access.permissions = unique_sorted(access.permissions);
    access
}

fn valid_source_target(source: &AssignmentSource, group_id: Option<i64>) -> bool {
    match source {
        AssignmentSource::Explicit | AssignmentSource::System => group_id.is_none(),
        AssignmentSource::Group => group_id.map(|id| id > 0).unwrap_or(false),
        AssignmentSource::Other(_) => false,
    }
}

fn permissions_for_app(permissions: &[String], app_id: &str) -> Vec<String> {
    let prefix = if app_id == APP_HUB {
        "hub:".to_string()
    } else {
        format!("{app_id}:")
    };
    unique_sorted(
        permissions
            .iter()
            .filter(|permission| permission.starts_with(&prefix))
            .cloned()
            .collect(),
    )
}

pub fn permissions_for_role(role_id: i64, roles: &[Role]) -> Vec<String> {
    let roles_by_id: HashMap<i64, Role> =
        roles.iter().cloned().map(|role| (role.id, role)).collect();
    let Some(role) = roles_by_id.get(&role_id) else {
        return Vec::new();
    };
    if role.is_archived {
        return Vec::new();
    }
    inherited_permissions(role, &roles_by_id, &mut HashSet::new())
}

fn inherited_permissions(
    role: &Role,
    roles_by_id: &HashMap<i64, Role>,
    seen: &mut HashSet<i64>,
) -> Vec<String> {
    if !seen.insert(role.id) {
        return Vec::new();
    }
    let mut permissions = role.permissions.clone();
    if let Some(parent_id) = role.parent_role_id {
        if let Some(parent) = roles_by_id.get(&parent_id) {
            if !parent.is_archived {
                permissions.extend(inherited_permissions(parent, roles_by_id, seen));
            }
        }
    }
    unique_sorted(permissions)
}

fn append_unique_source(values: &mut Vec<AssignmentSource>, value: AssignmentSource) {
    if !values.contains(&value) {
        values.push(value);
    }
}

fn append_unique_string(values: &mut Vec<String>, value: String) {
    if !values.contains(&value) {
        values.push(value);
    }
}

fn unique_sorted(values: Vec<String>) -> Vec<String> {
    let mut result = Vec::new();
    for value in values {
        append_unique_string(&mut result, value);
    }
    result.sort();
    result
}
