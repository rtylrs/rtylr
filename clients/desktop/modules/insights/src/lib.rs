//! Insights: the business overview, project dashboards and the revenue,
//! customer, product, workforce, financial and report pages, plus the
//! Insights settings at `/settings/insights`.

mod charts;
mod data;
mod pages;
mod ui;

use rtylr_core::access::{self, EffectiveAccess};
use rtylr_ui::module::first_allowed;
use rtylr_ui::prelude::*;

/// `canAccessPortalPath` for `/insights/*`: owners and admins pass, others
/// need the Insights app and the page's permission.
fn insights_perm(a: Option<&EffectiveAccess>, perms: &[&str]) -> bool {
    access::is_privileged(a) || (access::has_app(a, "insights") && access::can_any(a, perms))
}

const OVERVIEW: Guard = Guard::Custom(|a| insights_perm(a, &["insights:dashboard:view"]));
const CUSTOMERS: Guard = Guard::Custom(|a| insights_perm(a, &["insights:customers:view"]));
const FINANCIAL: Guard = Guard::Custom(|a| insights_perm(a, &["insights:financial:view"]));
const REPORTS: Guard = Guard::Custom(|a| {
    insights_perm(
        a,
        &[
            "insights:reports:create",
            "insights:reports:export",
            "insights:reports:share",
        ],
    )
});
const SETTINGS: Guard = Guard::Custom(|a| {
    access::is_privileged(a)
        || (access::has_app(a, "insights")
            && access::can_any(a, &["insights:dashboard:view", "insights:settings:edit"]))
});

fn nav() -> Vec<NavItem> {
    vec![
        NavItem::new(
            "insightsNav.overview",
            "/insights",
            IconName::LayoutDashboard,
            OVERVIEW,
        ),
        NavItem::new(
            "insightsNav.projects",
            "/insights/projects",
            IconName::FolderKanban,
            OVERVIEW,
        ),
        NavItem::new(
            "insightsNav.revenue",
            "/insights/revenue",
            IconName::DollarSign,
            OVERVIEW,
        ),
        NavItem::new(
            "insightsNav.customers",
            "/insights/customers",
            IconName::Users,
            CUSTOMERS,
        ),
        NavItem::new(
            "insightsNav.products",
            "/insights/products",
            IconName::Package,
            OVERVIEW,
        ),
        NavItem::new(
            "insightsNav.operations",
            "/insights/operations",
            IconName::Activity,
            OVERVIEW,
        ),
        NavItem::new(
            "insightsNav.financial",
            "/insights/financial",
            IconName::Wallet,
            FINANCIAL,
        ),
        NavItem::new(
            "insightsNav.reports",
            "/insights/reports",
            IconName::FileText,
            REPORTS,
        ),
    ]
}

pub fn module() -> ModuleSpec {
    use pages::*;
    ModuleSpec {
        id: "insights",
        prefixes: &["/insights", "/settings/insights"],
        rail: Some(RailEntry {
            label: "appNames.short.insights",
            icon: IconName::ChartColumn,
            order: 10,
            bottom: false,
            guard: Guard::App("insights"),
            // The web rail opens the first Insights page this person may see.
            home: |a| first_allowed(&nav(), a),
        }),
        sidebar: vec![
            NavSection {
                title: None,
                items: nav(),
            },
            NavSection {
                title: None,
                items: vec![NavItem::new(
                    "insightsNav.settings",
                    "/settings/insights",
                    IconName::Settings,
                    SETTINGS,
                )],
            },
        ],
        routes: vec![
            RouteSpec::new("/insights", OVERVIEW, |m, w, cx| {
                cx.new(|cx| dashboard::Dashboard::new(m, w, cx)).into()
            }),
            RouteSpec::new("/insights/projects", OVERVIEW, |m, w, cx| {
                cx.new(|cx| projects::ProjectsPage::new(m, w, cx)).into()
            }),
            RouteSpec::new("/insights/projects/:projectId", OVERVIEW, |m, w, cx| {
                cx.new(|cx| projects::ProjectsPage::new(m, w, cx)).into()
            }),
            RouteSpec::new("/insights/revenue", OVERVIEW, |m, w, cx| {
                cx.new(|cx| revenue::RevenuePage::new(m, w, cx)).into()
            }),
            RouteSpec::new("/insights/customers", CUSTOMERS, |m, w, cx| {
                cx.new(|cx| customers::CustomersPage::new(m, w, cx)).into()
            }),
            RouteSpec::new("/insights/products", OVERVIEW, |m, w, cx| {
                cx.new(|cx| products::ProductsPage::new(m, w, cx)).into()
            }),
            RouteSpec::new("/insights/operations", OVERVIEW, |m, w, cx| {
                cx.new(|cx| operations::OperationsPage::new(m, w, cx))
                    .into()
            }),
            RouteSpec::new("/insights/financial", FINANCIAL, |m, w, cx| {
                cx.new(|cx| financial::FinancialPage::new(m, w, cx)).into()
            }),
            RouteSpec::new("/insights/reports", REPORTS, |m, w, cx| {
                cx.new(|cx| reports::ReportsPage::new(m, w, cx)).into()
            }),
            // The web redirects the old path to the settings centre.
            RouteSpec::new("/insights/settings", SETTINGS, |m, w, cx| {
                cx.new(|cx| settings::SettingsPage::new(m, w, cx)).into()
            }),
            RouteSpec::new("/settings/insights", SETTINGS, |m, w, cx| {
                cx.new(|cx| settings::SettingsPage::new(m, w, cx)).into()
            }),
        ],
        immersive: false,
    }
}

#[cfg(test)]
mod tests {
    use super::{nav, OVERVIEW, REPORTS};
    use rtylr_api::contracts::hub::user::v1::{EffectiveAccess, EffectiveAppAccess};
    use rtylr_ui::module::first_allowed;

    fn member(perms: &[&str]) -> EffectiveAccess {
        EffectiveAccess {
            subscribed_apps: vec!["insights".into()],
            apps: vec![EffectiveAppAccess {
                app_id: "insights".into(),
                licensed: true,
                has_access: true,
                permissions: perms.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn rail_opens_the_first_page_the_member_may_see() {
        let reports_only = member(&["insights:reports:export"]);
        assert_eq!(
            first_allowed(&nav(), Some(&reports_only)).as_deref(),
            Some("/insights/reports")
        );
        assert!(!OVERVIEW.allows(Some(&reports_only)));
        assert!(REPORTS.allows(Some(&reports_only)));
        let financial = member(&["insights:financial:view"]);
        assert_eq!(
            first_allowed(&nav(), Some(&financial)).as_deref(),
            Some("/insights/financial")
        );
        assert_eq!(first_allowed(&nav(), Some(&member(&[]))), None);
        let owner = EffectiveAccess {
            is_owner: true,
            ..Default::default()
        };
        assert_eq!(
            first_allowed(&nav(), Some(&owner)).as_deref(),
            Some("/insights")
        );
    }
}
