//! Route guards mirroring the web Portal's `canAccessPortalPath`,
//! `canManageDash` and `canAccessCrmPath('/crm/automations')`. They decide
//! what the UI offers; the server authorizes every request.

use rtylr_core::access::{self, EffectiveAccess};

const MANAGEMENT_PERMISSIONS: &[&str] = &[
    "hub:team:view",
    "hub:team:edit",
    "hub:roles:view",
    "hub:roles:create",
    "hub:roles:edit",
    "hub:licenses:manage",
    "hub:groups:manage",
];

/// The web's `requireDashManagement`: owners, admins and anyone holding a
/// team/role/group management permission.
pub fn can_manage_dash(a: Option<&EffectiveAccess>) -> bool {
    a.is_some_and(|a| {
        a.is_owner
            || a.is_admin
            || a.dash_permissions
                .iter()
                .any(|p| MANAGEMENT_PERMISSIONS.contains(&p.as_str()))
    })
}

/// `/automations` and `/automations/new` follow the CRM automations route.
pub fn can_automations(a: Option<&EffectiveAccess>) -> bool {
    access::has_app(a, "crm")
        && (access::is_privileged(a)
            || access::can_in_app(a, "crm:automations:manage", Some("crm")))
}

pub fn can_roles(a: Option<&EffectiveAccess>) -> bool {
    can_manage_dash(a) && access::can(a, "hub:roles:view")
}

pub fn can_audit(a: Option<&EffectiveAccess>) -> bool {
    can_manage_dash(a) && access::can(a, "hub:audit:view")
}

pub fn can_api_keys(a: Option<&EffectiveAccess>) -> bool {
    can_manage_dash(a) && access::can(a, "hub:api_keys:manage")
}

/// The automations rail icon shows when either automations or webhooks open.
pub fn can_automations_area(a: Option<&EffectiveAccess>) -> bool {
    can_automations(a) || can_api_keys(a)
}

pub fn automations_home(a: Option<&EffectiveAccess>) -> Option<String> {
    if can_automations(a) {
        Some("/automations".into())
    } else if can_api_keys(a) {
        Some("/automations/webhooks".into())
    } else {
        None
    }
}

pub fn can_business_settings(a: Option<&EffectiveAccess>) -> bool {
    access::can(a, "hub:business:settings:view")
}

/// `/settings/flow` and `/settings/insights` as the web gates them.
pub fn can_flow_settings(a: Option<&EffectiveAccess>) -> bool {
    access::has_app(a, "flow")
}

pub fn can_insights_settings(a: Option<&EffectiveAccess>) -> bool {
    access::has_app(a, "insights")
        && (access::is_privileged(a)
            || access::can_any(a, &["insights:dashboard:view", "insights:settings:edit"]))
}

#[cfg(test)]
mod tests {
    use super::{can_api_keys, can_automations, can_manage_dash, can_roles};
    use rtylr_api::contracts::hub::user::v1::{EffectiveAccess, EffectiveAppAccess};

    fn member(dash: &[&str]) -> EffectiveAccess {
        EffectiveAccess {
            dash_permissions: dash.iter().map(|p| p.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn management_needs_a_management_permission_not_any_hub_permission() {
        assert!(!can_manage_dash(None));
        assert!(!can_manage_dash(Some(&member(&["hub:audit:view"]))));
        assert!(can_manage_dash(Some(&member(&["hub:groups:manage"]))));
        let owner = EffectiveAccess {
            is_owner: true,
            ..Default::default()
        };
        assert!(can_manage_dash(Some(&owner)));
    }

    #[test]
    fn roles_and_api_keys_need_management_and_their_own_permission() {
        assert!(can_roles(Some(&member(&["hub:roles:view"]))));
        assert!(!can_roles(Some(&member(&["hub:team:view"]))));
        assert!(!can_api_keys(Some(&member(&["hub:api_keys:manage"]))));
        assert!(can_api_keys(Some(&member(&[
            "hub:api_keys:manage",
            "hub:team:view"
        ]))));
    }

    #[test]
    fn automations_follow_the_crm_licence() {
        let admin_without_crm = EffectiveAccess {
            is_admin: true,
            subscribed_apps: vec!["erp".into()],
            ..Default::default()
        };
        assert!(!can_automations(Some(&admin_without_crm)));
        let admin = EffectiveAccess {
            is_admin: true,
            subscribed_apps: vec!["crm".into()],
            ..Default::default()
        };
        assert!(can_automations(Some(&admin)));
        let crm_member = EffectiveAccess {
            apps: vec![EffectiveAppAccess {
                app_id: "crm".into(),
                licensed: true,
                has_access: true,
                permissions: vec!["crm:customers:view".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(!can_automations(Some(&crm_member)));
    }
}
