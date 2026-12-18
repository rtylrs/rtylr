//! ERP (Operations): catalog, stock, warehouses and purchasing. A port of
//! the web Portal's `clients/app/src/modules/erp`.

mod common;
mod nav;
mod pages;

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
        id: "erp",
        prefixes: &["/erp", "/settings/erp"],
        rail: Some(RailEntry {
            label: "appNames.short.erp",
            icon: IconName::Package,
            order: 40,
            bottom: false,
            guard: Guard::App("erp"),
            home: nav::home_path,
        }),
        sidebar: vec![
            NavSection { title: None, items },
            NavSection {
                title: None,
                items: vec![NavItem::new(
                    "erpNav.settings",
                    nav::SETTINGS_PATH,
                    IconName::Settings,
                    Guard::Perm("erp:settings:view"),
                )],
            },
        ],
        routes: vec![
            RouteSpec::new("/erp", Guard::App("erp"), |m, window, cx| {
                let home = nav::home_path(effective_access(cx));
                match home.as_deref() {
                    Some("/erp") => dashboard::build(m, window, cx),
                    Some(other) => common::redirect(other.to_string(), cx),
                    None => common::redirect("/".into(), cx),
                }
            }),
            route("/erp/inventory", "erp:inventory:view", inventory::build),
            route("/erp/products", "erp:products:view", products::build),
            route(
                "/erp/products/new",
                "erp:products:create",
                product_form::build_new,
            ),
            route(
                "/erp/products/:id",
                "erp:products:view",
                product_detail::build,
            ),
            route(
                "/erp/products/:id/edit",
                "erp:products:edit",
                product_form::build_edit,
            ),
            route("/erp/categories", "erp:products:view", categories::build),
            route("/erp/brands", "erp:products:view", brands::build),
            route("/erp/variants", "erp:products:view", variants::build),
            route("/erp/price-lists", "erp:products:view", price_lists::build),
            route("/erp/barcodes", "erp:products:view", barcodes::build),
            route(
                "/erp/warehouses",
                "erp:warehouses:manage",
                warehouses::build,
            ),
            route("/erp/transfers", "erp:inventory:view", transfers::build),
            route("/erp/stock-takes", "erp:inventory:view", stock_takes::build),
            route("/erp/receiving", "erp:purchasing:view", receiving::build),
            route("/erp/expiry", "erp:inventory:view", expiry::build),
            route("/erp/alerts", "erp:inventory:view", alerts::build),
            route("/erp/reorder", "erp:inventory:view", reorder::build),
            route("/erp/valuation", "erp:inventory:view", valuation::build),
            route("/erp/purchasing", "erp:purchasing:view", purchasing::build),
            route("/erp/suppliers", "erp:suppliers:view", suppliers::build),
            route("/settings/erp", "erp:settings:view", settings::build),
            RouteSpec::new("/erp/settings", Guard::App("erp"), |_, _, cx| {
                common::redirect(nav::SETTINGS_PATH.into(), cx)
            }),
            RouteSpec::new("/erp/*", Guard::App("erp"), |_, _, cx| {
                common::redirect("/erp".into(), cx)
            }),
        ],
        immersive: false,
    }
}
