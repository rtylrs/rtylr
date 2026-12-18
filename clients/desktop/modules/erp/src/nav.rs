//! The ERP sidebar and route guards, ported from the web's `navigation.ts`
//! (`erpNavItems`, `canAccessErpPath`, `getErpHomePath`).

use rtylr_core::access::{self, EffectiveAccess};
use rtylr_ui::IconName;

pub struct ErpNavItem {
    /// Translation key of the label.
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
) -> ErpNavItem {
    ErpNavItem {
        key,
        path,
        icon,
        permission,
    }
}

pub const NAV: &[ErpNavItem] = &[
    item(
        "erpNav.dashboard",
        "/erp",
        IconName::LayoutDashboard,
        "erp:inventory:view",
    ),
    item(
        "erpNav.inventory",
        "/erp/inventory",
        IconName::Package,
        "erp:inventory:view",
    ),
    item(
        "erpNav.categories",
        "/erp/categories",
        IconName::Folder,
        "erp:products:view",
    ),
    item(
        "erpNav.brands",
        "/erp/brands",
        IconName::Tag,
        "erp:products:view",
    ),
    item(
        "erpNav.variants",
        "/erp/variants",
        IconName::Layers,
        "erp:products:view",
    ),
    item(
        "erpNav.priceLists",
        "/erp/price-lists",
        IconName::Tags,
        "erp:products:view",
    ),
    item(
        "erpNav.barcodes",
        "/erp/barcodes",
        IconName::Barcode,
        "erp:products:view",
    ),
    item(
        "erpNav.warehouses",
        "/erp/warehouses",
        IconName::Warehouse,
        "erp:warehouses:manage",
    ),
    item(
        "erpNav.stockTransfers",
        "/erp/transfers",
        IconName::Truck,
        "erp:inventory:view",
    ),
    item(
        "erpNav.stockTakes",
        "/erp/stock-takes",
        IconName::ClipboardList,
        "erp:inventory:view",
    ),
    item(
        "erpNav.receiving",
        "/erp/receiving",
        IconName::PackageCheck,
        "erp:purchasing:view",
    ),
    item(
        "erpNav.expiry",
        "/erp/expiry",
        IconName::CalendarX,
        "erp:inventory:view",
    ),
    item(
        "erpNav.lowStockAlerts",
        "/erp/alerts",
        IconName::TriangleAlert,
        "erp:inventory:view",
    ),
    item(
        "erpNav.reorder",
        "/erp/reorder",
        IconName::Sparkles,
        "erp:inventory:view",
    ),
    item(
        "erpNav.valuation",
        "/erp/valuation",
        IconName::DollarSign,
        "erp:inventory:view",
    ),
    item(
        "erpNav.purchaseOrders",
        "/erp/purchasing",
        IconName::ShoppingCart,
        "erp:purchasing:view",
    ),
    item(
        "erpNav.suppliers",
        "/erp/suppliers",
        IconName::Users,
        "erp:suppliers:view",
    ),
];

pub const SETTINGS_PATH: &str = "/settings/erp";

fn bare(path: &str) -> &str {
    path.split('?').next().unwrap_or(path)
}

/// Same decision as the web's `canAccessErpPath`.
pub fn can_access_path(access: Option<&EffectiveAccess>, path: &str) -> bool {
    let path = bare(path);
    if !access::has_app(access, "erp") {
        return false;
    }
    if access::is_privileged(access) || path == "/erp" {
        return true;
    }
    if path == "/erp/settings" || path == SETTINGS_PATH {
        return access::can(access, "erp:settings:view");
    }
    let permission = if path == "/erp/products" || path.starts_with("/erp/products/") {
        Some("erp:products:view")
    } else {
        NAV.iter()
            .find(|i| {
                path == i.path || (i.path != "/erp" && path.starts_with(&format!("{}/", i.path)))
            })
            .map(|i| i.permission)
    };
    permission.is_some_and(|p| access::can(access, p))
}

/// Where the ERP rail icon leads, as the web's `getErpHomePath`; `None`
/// where the web would fall back to the portal home.
pub fn home_path(access: Option<&EffectiveAccess>) -> Option<String> {
    if access::can(access, "erp:inventory:view") {
        return Some("/erp".into());
    }
    if access::can(access, "erp:products:view") {
        return Some("/erp/products".into());
    }
    NAV.iter()
        .skip(1)
        .find(|i| can_access_path(access, i.path))
        .map(|i| i.path.to_string())
        .or_else(|| can_access_path(access, SETTINGS_PATH).then(|| SETTINGS_PATH.to_string()))
}

#[cfg(test)]
mod tests {
    use super::{can_access_path, home_path};
    use rtylr_core::access::EffectiveAccess;
    use rtylr_core::api::contracts::hub::user::v1::EffectiveAppAccess;

    fn member(perms: &[&str]) -> EffectiveAccess {
        EffectiveAccess {
            subscribed_apps: vec!["erp".into()],
            apps: vec![EffectiveAppAccess {
                app_id: "erp".into(),
                licensed: true,
                has_access: true,
                permissions: perms.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn members_reach_only_their_permitted_screens() {
        let a = member(&["erp:products:view"]);
        assert!(can_access_path(Some(&a), "/erp/products/42"));
        assert!(can_access_path(Some(&a), "/erp/brands"));
        assert!(can_access_path(Some(&a), "/erp"));
        assert!(!can_access_path(Some(&a), "/erp/inventory"));
        assert!(!can_access_path(Some(&a), "/erp/warehouses"));
        assert!(!can_access_path(Some(&a), "/settings/erp"));
        assert!(!can_access_path(None, "/erp"));
    }

    #[test]
    fn owners_need_the_subscription() {
        let mut a = EffectiveAccess {
            is_owner: true,
            ..Default::default()
        };
        assert!(!can_access_path(Some(&a), "/erp/suppliers"));
        a.subscribed_apps = vec!["erp".into()];
        assert!(can_access_path(Some(&a), "/erp/suppliers"));
        assert_eq!(home_path(Some(&a)).as_deref(), Some("/erp"));
    }

    #[test]
    fn home_falls_back_through_the_sidebar_then_settings() {
        assert_eq!(
            home_path(Some(&member(&["erp:products:view"]))).as_deref(),
            Some("/erp/products")
        );
        assert_eq!(
            home_path(Some(&member(&["erp:purchasing:view"]))).as_deref(),
            Some("/erp/receiving")
        );
        assert_eq!(
            home_path(Some(&member(&["erp:settings:view"]))).as_deref(),
            Some("/settings/erp")
        );
        assert_eq!(home_path(Some(&member(&[]))), None);
    }
}
