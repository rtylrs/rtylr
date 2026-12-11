//! Port of `@voxire/permissions`. These checks only decide what the UI offers;
//! the server still authorizes every request.

pub use rtylr_api::contracts::hub::user::v1::{EffectiveAccess, GetMeResponse as CurrentUser};

pub const APP_IDS: &[&str] = &[
    "pos", "erp", "hr", "crm", "finance", "flow", "insights", "menu", "recruit",
];

fn app_for_permission(permission: &str) -> Option<&str> {
    let mut parts = permission.split(':');
    let prefix = parts.next()?;
    let app = if prefix == "app" {
        parts.next()?
    } else {
        prefix
    };
    APP_IDS.iter().copied().find(|a| *a == app)
}

pub fn can(access: Option<&EffectiveAccess>, permission: &str) -> bool {
    can_in_app(access, permission, None)
}

pub fn can_in_app(
    access: Option<&EffectiveAccess>,
    permission: &str,
    app_id: Option<&str>,
) -> bool {
    let Some(access) = access else { return false };
    if access.is_owner || access.is_admin {
        if permission.starts_with("hub:") {
            return true;
        }
        return app_id
            .or_else(|| app_for_permission(permission))
            .is_some_and(|app| access.subscribed_apps.iter().any(|a| a == app));
    }
    if permission.starts_with("hub:") {
        return access.dash_permissions.iter().any(|p| p == permission);
    }
    let Some(app) = app_id.or_else(|| app_for_permission(permission)) else {
        return false;
    };
    access.apps.iter().any(|a| {
        a.app_id == app
            && a.licensed
            && a.has_access
            && a.permissions.iter().any(|p| p == permission)
    })
}

/// A permission limited to one resource (a location, a department, …). An
/// empty scope list on the grant means the permission is unscoped.
pub fn can_in_scope(
    access: Option<&EffectiveAccess>,
    permission: &str,
    scope_type: &str,
    scope_id: &str,
) -> bool {
    if !can(access, permission) {
        return false;
    }
    let Some(access) = access else { return false };
    if access.is_owner || access.is_admin {
        return true;
    }
    let Some(app) = app_for_permission(permission) else {
        return false;
    };
    let Some(app_access) = access.apps.iter().find(|a| a.app_id == app) else {
        return false;
    };
    let Some(grant) = app_access
        .permission_scopes
        .iter()
        .find(|g| g.permission_key == permission)
    else {
        return false;
    };
    grant.scopes.is_empty()
        || grant
            .scopes
            .iter()
            .any(|s| s.scope_type == scope_type && s.scope_id == scope_id)
}

pub fn can_any(access: Option<&EffectiveAccess>, permissions: &[&str]) -> bool {
    permissions.iter().any(|p| can(access, p))
}

/// The user holds a licensed, active role in `app_id`.
pub fn has_app(access: Option<&EffectiveAccess>, app_id: &str) -> bool {
    access.is_some_and(|access| {
        if access.is_owner || access.is_admin {
            return access.subscribed_apps.iter().any(|a| a == app_id);
        }
        access
            .apps
            .iter()
            .any(|a| a.app_id == app_id && a.licensed && a.has_access)
    })
}

pub fn is_privileged(access: Option<&EffectiveAccess>) -> bool {
    access.is_some_and(|a| a.is_owner || a.is_admin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtylr_api::contracts::hub::user::v1::{
        EffectiveAppAccess, PermissionScope, PermissionScopeGrant,
    };

    fn member(perms: &[&str], scopes: Vec<PermissionScope>) -> EffectiveAccess {
        EffectiveAccess {
            subscribed_apps: vec!["erp".into()],
            apps: vec![EffectiveAppAccess {
                app_id: "erp".into(),
                licensed: true,
                has_access: true,
                permissions: perms.iter().map(|p| p.to_string()).collect(),
                permission_scopes: vec![PermissionScopeGrant {
                    permission_key: "erp:inventory:view".into(),
                    scopes,
                }],
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn member_needs_the_exact_permission() {
        let a = member(&["erp:inventory:view"], vec![]);
        assert!(can(Some(&a), "erp:inventory:view"));
        assert!(!can(Some(&a), "erp:products:view"));
        assert!(!can(Some(&a), "hub:team:view"));
        assert!(!can(None, "erp:inventory:view"));
    }

    #[test]
    fn owner_is_limited_to_subscribed_apps() {
        let a = EffectiveAccess {
            is_owner: true,
            subscribed_apps: vec!["erp".into()],
            ..Default::default()
        };
        assert!(can(Some(&a), "erp:anything"));
        assert!(!can(Some(&a), "hr:employees:view"));
        assert!(can(Some(&a), "hub:team:view"));
    }

    #[test]
    fn scoped_grants_match_only_their_resource() {
        let scope = PermissionScope {
            scope_type: "warehouse".into(),
            scope_id: "7".into(),
        };
        let a = member(&["erp:inventory:view"], vec![scope]);
        assert!(can_in_scope(
            Some(&a),
            "erp:inventory:view",
            "warehouse",
            "7"
        ));
        assert!(!can_in_scope(
            Some(&a),
            "erp:inventory:view",
            "warehouse",
            "8"
        ));
        let unscoped = member(&["erp:inventory:view"], vec![]);
        assert!(can_in_scope(
            Some(&unscoped),
            "erp:inventory:view",
            "warehouse",
            "8"
        ));
    }
}
