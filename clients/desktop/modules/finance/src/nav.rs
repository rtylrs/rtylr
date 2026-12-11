//! The Finance sidebar and route guards, ported from the web's
//! `navigation.ts` (`financeNavItems`, `canAccessFinancePath`,
//! `getFinanceHomePath`).

use rtylr_core::access::{self, EffectiveAccess};
use rtylr_ui::IconName;

pub struct FinanceNavItem {
    /// Key under the `financeNav` namespace.
    pub key: &'static str,
    pub path: &'static str,
    pub icon: IconName,
    pub permission: &'static str,
}

const fn item(
    key: &'static str,
    path: &'static str,
    icon: IconName,
    permission: &'static str,
) -> FinanceNavItem {
    FinanceNavItem {
        key,
        path,
        icon,
        permission,
    }
}

pub const NAV: &[FinanceNavItem] = &[
    item(
        "financeNav.dashboard",
        "/finance",
        IconName::LayoutDashboard,
        "finance:reports:view",
    ),
    item(
        "financeNav.invoices",
        "/finance/invoices",
        IconName::FileText,
        "finance:invoices:view",
    ),
    item(
        "financeNav.recurring",
        "/finance/invoices/recurring",
        IconName::Repeat,
        "finance:recurring_invoices:view",
    ),
    item(
        "financeNav.quotes",
        "/finance/quotes",
        IconName::ClipboardList,
        "finance:quotes:view",
    ),
    item(
        "financeNav.expenses",
        "/finance/expenses",
        IconName::Receipt,
        "finance:expenses:view",
    ),
    item(
        "financeNav.categories",
        "/finance/categories",
        IconName::Tag,
        "finance:expenses:view",
    ),
    item(
        "financeNav.bills",
        "/finance/bills",
        IconName::Wallet,
        "finance:bills:view",
    ),
    item(
        "financeNav.bankFeeds",
        "/finance/bank",
        IconName::Building2,
        "finance:bank_feeds:view",
    ),
    item(
        "financeNav.reconcile",
        "/finance/reconcile",
        IconName::Shuffle,
        "finance:reconciliation:manage",
    ),
    item(
        "financeNav.pl",
        "/finance/pl",
        IconName::TrendingUp,
        "finance:reports:view",
    ),
    item(
        "financeNav.balanceSheet",
        "/finance/reports/balance-sheet",
        IconName::ChartNoAxesColumn,
        "finance:reports:view",
    ),
    item(
        "financeNav.cashFlow",
        "/finance/reports/cash-flow",
        IconName::ChartLine,
        "finance:reports:view",
    ),
    item(
        "financeNav.taxSummary",
        "/finance/reports/tax",
        IconName::FileCheck,
        "finance:reports:view",
    ),
    item(
        "financeNav.journal",
        "/finance/journal",
        IconName::BookOpen,
        "finance:accounts:view",
    ),
    item(
        "financeNav.accounts",
        "/finance/accounts",
        IconName::FileText,
        "finance:accounts:view",
    ),
    item(
        "financeNav.taxConfig",
        "/finance/tax",
        IconName::Calculator,
        "finance:tax:configure",
    ),
];

pub const SETTINGS_PATH: &str = "/settings/finance";

fn bare(path: &str) -> &str {
    path.split('?').next().unwrap_or(path)
}

/// Same decision as the web's `canAccessFinancePath`.
pub fn can_access_path(access: Option<&EffectiveAccess>, path: &str) -> bool {
    let path = bare(path);
    if !access::has_app(access, "finance") {
        return false;
    }
    if access::is_privileged(access) || path == "/finance" {
        return true;
    }
    if path == SETTINGS_PATH || path == "/finance/settings" {
        return false;
    }
    let permission = match path {
        "/finance/invoices/new" => Some("finance:invoices:create"),
        "/finance/expenses/new" => Some("finance:expenses:create"),
        _ => NAV
            .iter()
            .filter(|i| {
                i.path != "/finance"
                    && (path == i.path || path.starts_with(&format!("{}/", i.path)))
            })
            .max_by_key(|i| i.path.len())
            .map(|i| i.permission),
    };
    permission.is_some_and(|p| access::can_in_app(access, p, Some("finance")))
}

/// The web's `getFinanceHomePath`: the first sidebar entry this user may
/// open; `None` where the web falls back to the portal home.
pub fn home_path(access: Option<&EffectiveAccess>) -> Option<String> {
    NAV.iter()
        .find(|i| access::can_in_app(access, i.permission, Some("finance")))
        .map(|i| i.path.to_string())
}

/// `/settings/finance` is for owners and admins with Finance.
pub fn can_open_settings(access: Option<&EffectiveAccess>) -> bool {
    access::has_app(access, "finance") && access::is_privileged(access)
}

#[cfg(test)]
mod tests {
    use super::{can_access_path, can_open_settings, home_path};
    use rtylr_api::contracts::hub::user::v1::EffectiveAppAccess;
    use rtylr_core::access::EffectiveAccess;

    fn member(perms: &[&str]) -> EffectiveAccess {
        EffectiveAccess {
            subscribed_apps: vec!["finance".into()],
            apps: vec![EffectiveAppAccess {
                app_id: "finance".into(),
                licensed: true,
                has_access: true,
                permissions: perms.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn home_is_the_first_permitted_sidebar_entry() {
        assert_eq!(
            home_path(Some(&member(&["finance:reports:view"]))).as_deref(),
            Some("/finance")
        );
        assert_eq!(
            home_path(Some(&member(&[
                "finance:expenses:view",
                "finance:quotes:view"
            ])))
            .as_deref(),
            Some("/finance/quotes")
        );
        assert_eq!(home_path(Some(&member(&[]))), None);
    }

    #[test]
    fn nested_paths_use_the_longest_matching_entry() {
        let a = member(&["finance:invoices:view"]);
        assert!(can_access_path(Some(&a), "/finance/invoices/42"));
        assert!(!can_access_path(Some(&a), "/finance/invoices/recurring"));
        assert!(!can_access_path(Some(&a), "/finance/invoices/new"));
        let b = member(&["finance:recurring_invoices:view"]);
        assert!(can_access_path(Some(&b), "/finance/invoices/recurring"));
        assert!(!can_access_path(Some(&b), "/finance/invoices"));
        let c = member(&["finance:invoices:create"]);
        assert!(can_access_path(Some(&c), "/finance/invoices/new?clone=3"));
    }

    #[test]
    fn settings_and_dashboard_rules() {
        let m = member(&["finance:reports:view"]);
        assert!(can_access_path(Some(&m), "/finance"));
        assert!(!can_access_path(Some(&m), "/settings/finance"));
        assert!(!can_open_settings(Some(&m)));
        let owner = EffectiveAccess {
            is_owner: true,
            subscribed_apps: vec!["finance".into()],
            ..Default::default()
        };
        assert!(can_access_path(Some(&owner), "/settings/finance"));
        assert!(can_open_settings(Some(&owner)));
        let no_app = EffectiveAccess {
            is_owner: true,
            ..Default::default()
        };
        assert!(!can_access_path(Some(&no_app), "/finance"));
    }
}
