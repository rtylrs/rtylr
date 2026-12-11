//! Finance: invoicing, quotes, spend, banking, ledger and reports. A port of
//! the web Portal's `clients/app/src/modules/finance`.

// API adapters and models land ahead of the screens that use them while this
// module is being ported; drop this once every screen is wired to a route.
#![allow(dead_code)]
mod api;
mod calc;
mod common;
mod nav;
mod pages;
mod settings;

use pages::*;
use rtylr_ui::prelude::*;

fn route(
    pattern: &'static str,
    permission: &'static str,
    build: rtylr_ui::module::BuildPage,
) -> RouteSpec {
    RouteSpec::new(pattern, Guard::Perm(permission), build)
}

pub fn module() -> ModuleSpec {
    let items = nav::NAV
        .iter()
        .map(|i| NavItem::new(i.key, i.path, i.icon, Guard::Perm(i.permission)))
        .collect();
    ModuleSpec {
        id: "finance",
        prefixes: &["/finance", "/settings/finance"],
        rail: Some(RailEntry {
            label: "appNames.short.finance",
            icon: IconName::Landmark,
            order: 50,
            bottom: false,
            guard: Guard::App("finance"),
            home: nav::home_path,
        }),
        sidebar: vec![
            NavSection { title: None, items },
            NavSection {
                title: None,
                items: vec![NavItem::new(
                    "financeNav.settings",
                    nav::SETTINGS_PATH,
                    IconName::Settings,
                    Guard::Custom(nav::can_open_settings),
                )],
            },
        ],
        routes: vec![
            RouteSpec::new(
                "/finance",
                Guard::App("finance"),
                |m, window, cx| match nav::home_path(effective_access(cx)).as_deref() {
                    Some("/finance") => dashboard::build(m, window, cx),
                    Some(other) => common::redirect(other.to_string(), cx),
                    None => common::redirect("/".into(), cx),
                },
            ),
            route(
                "/finance/invoices",
                "finance:invoices:view",
                invoices::build,
            ),
            route(
                "/finance/invoices/new",
                "finance:invoices:create",
                invoice_new::build,
            ),
            route(
                "/finance/invoices/recurring",
                "finance:recurring_invoices:view",
                recurring::build,
            ),
            route(
                "/finance/invoices/:id",
                "finance:invoices:view",
                invoice_detail::build,
            ),
            route("/finance/quotes", "finance:quotes:view", quotes::build),
            route(
                "/finance/expenses",
                "finance:expenses:view",
                expenses::build,
            ),
            route(
                "/finance/expenses/new",
                "finance:expenses:create",
                expense_new::build,
            ),
            route(
                "/finance/expenses/:id",
                "finance:expenses:view",
                expense_detail::build,
            ),
            route(
                "/finance/categories",
                "finance:expenses:view",
                categories::build,
            ),
            route("/finance/bills", "finance:bills:view", bills::build),
            route("/finance/bank", "finance:bank_feeds:view", bank::build),
            route(
                "/finance/reconcile",
                "finance:reconciliation:manage",
                reconcile::build,
            ),
            route("/finance/pl", "finance:reports:view", profit_loss::build),
            route(
                "/finance/reports/balance-sheet",
                "finance:reports:view",
                balance_sheet::build,
            ),
            route(
                "/finance/reports/cash-flow",
                "finance:reports:view",
                cash_flow::build,
            ),
            route(
                "/finance/reports/tax",
                "finance:reports:view",
                tax_report::build,
            ),
            route("/finance/journal", "finance:accounts:view", journal::build),
            route(
                "/finance/accounts",
                "finance:accounts:view",
                accounts::build,
            ),
            route("/finance/tax", "finance:tax:configure", tax_rates::build),
            RouteSpec::new(
                nav::SETTINGS_PATH,
                Guard::Custom(nav::can_open_settings),
                settings_page::build,
            ),
            RouteSpec::new("/finance/settings", Guard::App("finance"), |_, _, cx| {
                common::redirect(nav::SETTINGS_PATH.into(), cx)
            }),
            RouteSpec::new("/finance/*", Guard::App("finance"), |_, _, cx| {
                common::redirect("/finance".into(), cx)
            }),
        ],
        immersive: false,
    }
}
