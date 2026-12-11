//! Port of `clients/app/src/modules/crm/navigation.ts`: which CRM paths a user
//! may open and where the CRM rail icon leads.

use rtylr_core::access::{can_in_app, has_app, is_privileged, EffectiveAccess};

/// Sidebar order of the non-sales CRM pages (`crmNavItems`).
pub const NAV_PATHS: &[&str] = &[
    "/crm",
    "/crm/customers",
    "/crm/campaigns",
    "/crm/segments",
    "/crm/templates",
    "/crm/loyalty",
    "/crm/feedback",
];

const ROUTES: &[(&str, &str)] = &[
    ("/crm/customers/new", "crm:customers:create"),
    ("/crm/customers/import", "crm:customers:create"),
    ("/crm/sales/leads/import", "crm:customers:create"),
    ("/crm/customers/merge", "crm:customers:delete"),
    ("/crm/campaigns/email", "crm:campaigns:create"),
    ("/crm/campaigns/sms", "crm:campaigns:create"),
    ("/crm/campaigns", "crm:campaigns:view"),
    ("/crm/segments/new", "crm:segments:manage"),
    ("/crm/automations/new", "crm:automations:manage"),
    ("/crm/customers", "crm:customers:view"),
    ("/crm/loyalty", "crm:loyalty:manage"),
    ("/crm/segments", "crm:customers:view"),
    ("/crm/automations", "crm:automations:manage"),
    ("/crm/templates", "crm:campaigns:view"),
    ("/crm/feedback", "crm:customers:view"),
    ("/crm/sales", "crm:customers:view"),
];

fn crm_can(a: Option<&EffectiveAccess>, permission: &str) -> bool {
    can_in_app(a, permission, Some("crm"))
}

pub fn can_access_crm_path(a: Option<&EffectiveAccess>, path: &str) -> bool {
    let path = path.split('?').next().unwrap_or(path);
    if !has_app(a, "crm") {
        return false;
    }
    if is_privileged(a) {
        return true;
    }
    if matches!(path, "/crm" | "/crm/settings" | "/settings/crm") {
        return true;
    }
    if matches!(path, "/crm/campaigns/email" | "/crm/campaigns/sms") {
        return ["crm:campaigns:create", "crm:campaigns:manage"]
            .iter()
            .any(|p| crm_can(a, p));
    }
    ROUTES
        .iter()
        .find(|(prefix, _)| path == *prefix || path.starts_with(&format!("{prefix}/")))
        .is_some_and(|(_, perm)| crm_can(a, perm))
}

/// Where `/crm` leads this user (`getCrmHomePath`).
pub fn crm_home(a: Option<&EffectiveAccess>) -> String {
    if crm_can(a, "crm:customers:view") {
        return "/crm".into();
    }
    if let Some(path) = NAV_PATHS[1..].iter().find(|p| can_access_crm_path(a, p)) {
        return (*path).into();
    }
    if can_access_crm_path(a, "/crm/automations") {
        "/automations".into()
    } else {
        "/settings/crm".into()
    }
}

macro_rules! path_guards {
    ($($name:ident => $path:expr),* $(,)?) => {
        $(pub fn $name(a: Option<&EffectiveAccess>) -> bool { can_access_crm_path(a, $path) })*
    };
}

// Route guards: `Guard::Custom` takes a plain fn, so each guarded path gets one.
path_guards! {
    g_home => "/crm",
    g_settings => "/settings/crm",
    g_customers => "/crm/customers",
    g_customers_new => "/crm/customers/new",
    g_customers_import => "/crm/customers/import",
    g_customers_merge => "/crm/customers/merge",
    g_campaigns => "/crm/campaigns",
    g_campaigns_editor => "/crm/campaigns/email",
    g_segments => "/crm/segments",
    g_segments_new => "/crm/segments/new",
    g_templates => "/crm/templates",
    g_loyalty => "/crm/loyalty",
    g_feedback => "/crm/feedback",
    g_sales => "/crm/sales",
    g_sales_leads => "/crm/sales/leads",
    g_sales_tasks => "/crm/sales/tasks",
    g_sales_contracts => "/crm/sales/contracts",
    g_lead_import => "/crm/sales/leads/import",
}

#[cfg(test)]
mod tests {
    use super::{can_access_crm_path, crm_home};
    use rtylr_core::access::EffectiveAccess;
    use rtylr_core::api::contracts::hub::user::v1::EffectiveAppAccess;

    fn member(perms: &[&str]) -> EffectiveAccess {
        EffectiveAccess {
            subscribed_apps: vec!["crm".into()],
            apps: vec![EffectiveAppAccess {
                app_id: "crm".into(),
                licensed: true,
                has_access: true,
                permissions: perms.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn campaigns_only_member_lands_on_campaigns() {
        let a = member(&["crm:campaigns:view"]);
        assert_eq!(crm_home(Some(&a)), "/crm/campaigns");
        assert!(!can_access_crm_path(Some(&a), "/crm/customers/1"));
        assert!(can_access_crm_path(Some(&a), "/crm/campaigns"));
        assert!(!can_access_crm_path(Some(&a), "/crm/campaigns/email"));
    }

    #[test]
    fn customer_reading_creation_and_merge_are_separate() {
        let a = member(&["crm:customers:view", "crm:customers:create"]);
        assert_eq!(crm_home(Some(&a)), "/crm");
        assert!(can_access_crm_path(Some(&a), "/crm/customers/1"));
        assert!(can_access_crm_path(Some(&a), "/crm/customers/import"));
        assert!(!can_access_crm_path(Some(&a), "/crm/customers/merge"));
        assert!(can_access_crm_path(Some(&a), "/crm/sales/leads/import"));
        let viewer = member(&["crm:customers:view"]);
        assert!(can_access_crm_path(Some(&viewer), "/crm/sales/deals/4"));
        assert!(!can_access_crm_path(
            Some(&viewer),
            "/crm/sales/leads/import"
        ));
    }

    #[test]
    fn unlicensed_or_signed_out_users_are_denied() {
        let mut a = member(&["crm:customers:view"]);
        a.apps[0].licensed = false;
        assert!(!can_access_crm_path(Some(&a), "/crm"));
        assert!(!can_access_crm_path(None, "/settings/crm"));
        assert_eq!(
            crm_home(Some(&member(&["crm:automations:manage"]))),
            "/automations"
        );
    }
}
