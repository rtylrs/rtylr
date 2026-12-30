use axum::http::Method;

use crate::authorization::{
    APP_CRM, APP_ERP, APP_FINANCE, APP_FLOW, APP_HR, APP_HUB, APP_INSIGHTS, APP_MENU, APP_POS,
    APP_RECRUIT,
};

fn normalized(method: &Method, path: &str) -> (bool, String) {
    let method_name = method.as_str().to_ascii_uppercase();
    let path = path.to_lowercase();
    let path = path.trim_end_matches('/').to_string();
    (method_name == "GET", path)
}

pub fn feature_permission_for_request(
    method: &Method,
    path: &str,
) -> Option<(&'static str, &'static str)> {
    // This device gate is followed by a mandatory manager PIN and branch checks.
    if method == Method::POST
        && matches!(
            path,
            "/pos/cash/v1/legacy-links"
                | "/pos/cash/v1/legacy-links/review"
                | "/pos/cash/v1/legacy-links/confirm"
        )
    {
        return Some((APP_POS, "pos:orders:view"));
    }
    let (is_get, path) = normalized(method, path);
    let method_name = method.as_str().to_ascii_uppercase();
    // Any member may ask for an app; the handler checks the membership. Decided
    // here because the Flow rules below also match "/team".
    if method_name == "POST" && path == "/hub/team/access/v1/requests" {
        return None;
    }
    if is_ai_surface_path(&path) {
        return Some((APP_HUB, "hub:dashboard:view"));
    }
    if let Some(permission) = hub_feature_permission(&method_name, &path) {
        return Some((APP_HUB, permission));
    }
    if let Some(permission) = finance_feature_permission(&method_name, &path) {
        return Some((APP_FINANCE, permission));
    }
    if let Some(permission) = crm_feature_permission(&method_name, &path) {
        return Some((APP_CRM, permission));
    }
    if let Some(permission) = erp_feature_permission(&method_name, &path) {
        return Some((APP_ERP, permission));
    }
    if let Some(permission) = hr_feature_permission(&method_name, &path) {
        return Some((APP_HR, permission));
    }
    if let Some(permission) = insights_feature_permission(&method_name, &path) {
        return Some((APP_INSIGHTS, permission));
    }
    if let Some(permission) = pos_feature_permission(&method_name, is_get, &path) {
        return Some((APP_POS, permission));
    }
    if let Some(permission) = flow_feature_permission(&method_name, &path) {
        return Some((APP_FLOW, permission));
    }
    if let Some(permission) = menu_feature_permission(is_get, &path) {
        return Some((APP_MENU, permission));
    }
    if let Some(permission) = recruit_feature_permission(&method_name, &path) {
        return Some((APP_RECRUIT, permission));
    }
    None
}

pub fn alternate_feature_permissions(method: &Method, path: &str) -> Vec<&'static str> {
    let (is_get, path) = normalized(method, path);
    if (*method == Method::POST && path == "/pos/menu-item/v1/menu-items")
        || (*method == Method::PUT
            && (path.starts_with("/pos/menu-item/v1/menu-items/")
                || path == "/hub/menu/v1/menu/branch-items"))
    {
        return vec!["menu:items:edit"];
    }
    if path == "/hub/menu/v1/menu/banners" || path.starts_with("/hub/menu/v1/menu/banners/") {
        return vec!["menu:media:edit"];
    }
    if path.starts_with("/erp/warehouse") && is_get {
        return vec!["erp:inventory:view", "erp:inventory:transfer"];
    }
    // The till's gate, or the History permission alone. The handler decides whose lines they see.
    if is_get && path == "/pos/audit/v1/audit" {
        return vec!["pos:history:view"];
    }
    let method_name = method.as_str().to_ascii_uppercase();
    if path == "/recruit/careers" && (method_name == "POST" || method_name == "PUT") {
        return vec!["recruit:jobs:create"];
    }
    Vec::new()
}

fn is_ai_surface_path(path: &str) -> bool {
    ["/caret", "/ai", "/hub/caret", "/hub/ai"]
        .iter()
        .any(|namespace| path == *namespace || path.starts_with(&format!("{namespace}/")))
}

fn hub_feature_permission(method: &str, path: &str) -> Option<&'static str> {
    if path.starts_with("/hub/dashboard") {
        return Some("hub:dashboard:view");
    }
    if path.starts_with("/hub/team") {
        if path.contains("/invite") {
            return Some("hub:team:invite");
        }
        if path.contains("/deactivate") {
            return Some("hub:team:deactivate");
        }
        return Some(if method == "GET" {
            "hub:team:view"
        } else {
            "hub:team:edit"
        });
    }
    if path.starts_with("/hub/roles") || path.starts_with("/hub/permission") {
        return Some(match method {
            "GET" => "hub:roles:view",
            "POST" => "hub:roles:create",
            "DELETE" => "hub:roles:archive",
            _ => "hub:roles:edit",
        });
    }
    if path.starts_with("/hub/licenses") {
        return Some("hub:licenses:manage");
    }
    if path.starts_with("/hub/groups") {
        return Some("hub:groups:manage");
    }
    if path.starts_with("/hub/hierarchy") {
        return Some("hub:hierarchy:manage");
    }
    if path.starts_with("/hub/audit") {
        return Some("hub:audit:view");
    }
    if path == "/hub/security/v1/organization/mfa" {
        return Some("hub:security:manage");
    }
    if path.starts_with("/hub/api-keys") || path.starts_with("/hub/api_keys") {
        return Some("hub:api_keys:manage");
    }
    None
}

fn finance_feature_permission(method: &str, path: &str) -> Option<&'static str> {
    if path.starts_with("/finance/bill") {
        return Some(if method == "GET" {
            "finance:bills:view"
        } else {
            "finance:bills:manage"
        });
    }
    if path == "/finance/statement/v1/cash-flow/daily" {
        return Some("finance:reports:view");
    }
    if path.starts_with("/finance/account")
        || path.starts_with("/finance/journal")
        || path.starts_with("/finance/statement")
    {
        return Some(if method == "GET" {
            "finance:accounts:view"
        } else {
            "finance:accounts:manage"
        });
    }
    if path.starts_with("/finance/expense-categor") {
        return Some(if method == "GET" {
            "finance:expenses:view"
        } else {
            "finance:expenses:create"
        });
    }
    if path.starts_with("/finance/invoices") {
        if path.ends_with("/send") {
            return Some("finance:invoices:send");
        }
        return Some(match method {
            "GET" => "finance:invoices:view",
            "POST" => "finance:invoices:create",
            _ => "finance:invoices:create",
        });
    }
    if path.starts_with("/finance/quote") || path.starts_with("/finance/quotes") {
        return Some(if method == "GET" {
            "finance:quotes:view"
        } else {
            "finance:quotes:manage"
        });
    }
    if path.starts_with("/finance/recurring-invoice")
        || path.starts_with("/finance/recurring-invoices")
        || path.starts_with("/finance/recurring_invoice")
    {
        return Some(if method == "GET" {
            "finance:recurring_invoices:view"
        } else {
            "finance:recurring_invoices:manage"
        });
    }
    if path.starts_with("/finance/expenses") {
        if path.contains("/approve") {
            return Some("finance:expenses:approve");
        }
        if method == "GET" {
            return Some("finance:expenses:view");
        }
        if method == "POST" {
            return Some("finance:expenses:create");
        }
    }
    if path.starts_with("/finance/bank") {
        if path.contains("/sensitive") {
            return Some("finance:bank_feeds:sensitive_view");
        }
        return Some(if method == "GET" {
            "finance:bank_feeds:view"
        } else {
            "finance:bank_feeds:manage"
        });
    }
    if path.starts_with("/finance/reconciliation") {
        return Some(if method == "GET" {
            "finance:reconciliation:view"
        } else {
            "finance:reconciliation:manage"
        });
    }
    if path.starts_with("/finance/report") || path.starts_with("/finance/dashboard") {
        if path.ends_with("/export") {
            return Some("finance:reports:export");
        }
        if method == "GET" {
            return Some("finance:reports:view");
        }
    }
    if path.starts_with("/finance/tax") {
        return Some("finance:tax:configure");
    }
    // Every Finance member reads the settings: the pages show amounts in their
    // currency. Saving them is a separate grant.
    if path.starts_with("/finance/settings") && method != "GET" {
        return Some("finance:settings:manage");
    }
    None
}

fn crm_feature_permission(method: &str, path: &str) -> Option<&'static str> {
    if path.contains("/crm/segment") {
        return Some("crm:segments:manage");
    }
    if path.contains("/crm/template") {
        return Some("crm:templates:manage");
    }
    if path.contains("/crm/campaign") {
        if path.ends_with("/send") {
            return Some("crm:campaigns:send");
        }
        return Some(match method {
            "GET" => "crm:campaigns:view",
            "POST" => "crm:campaigns:create",
            _ => "crm:campaigns:manage",
        });
    }
    if path.contains("/crm/loyalty") {
        return Some("crm:loyalty:manage");
    }
    if path.contains("/crm/automation") {
        return Some("crm:automations:manage");
    }
    if path.contains("/crm/feedback") {
        return Some("crm:customers:view");
    }
    if path.contains("/crm/settings") {
        return Some("crm:customers:edit");
    }
    if path.contains("/crm/dashboard") {
        return Some("crm:customers:view");
    }
    if path.ends_with("/crm/customers/export") {
        return Some("crm:customers:export");
    }
    if path.contains("/crm/customer") || path.contains("/crm/sales") {
        return Some(match method {
            "GET" => "crm:customers:view",
            "POST" => "crm:customers:create",
            "PUT" | "PATCH" => "crm:customers:edit",
            "DELETE" => "crm:customers:delete",
            _ => return None,
        });
    }
    None
}

fn erp_feature_permission(method: &str, path: &str) -> Option<&'static str> {
    if path.contains("/erp/product")
        || path.contains("/erp/variant")
        || path.contains("/erp/recipe")
        || path.contains("/erp/category")
        || path.contains("/erp/brand")
    {
        return match method {
            "GET" => Some("erp:products:view"),
            "POST" => Some("erp:products:create"),
            "PUT" | "PATCH" => Some("erp:products:edit"),
            "DELETE" => Some("erp:products:delete"),
            _ => None,
        };
    }
    if path.contains("/erp/inventory") {
        if path.contains("/transfer") {
            return Some("erp:inventory:transfer");
        }
        if path.contains("/approve") {
            return Some("erp:inventory:approve");
        }
        return Some(if method != "GET" {
            "erp:inventory:adjust"
        } else {
            "erp:inventory:view"
        });
    }
    if path.contains("/erp/stock-take") {
        return match method {
            "GET" => Some("erp:inventory:view"),
            "POST" => Some("erp:inventory:adjust"),
            _ => Some("erp:inventory:approve"),
        };
    }
    if path.contains("/erp/stock-transfer") {
        return Some(if method == "GET" {
            "erp:inventory:view"
        } else {
            "erp:inventory:transfer"
        });
    }
    if path.contains("/erp/warehouse") {
        return Some("erp:warehouses:manage");
    }
    if path.contains("/erp/supplier") {
        return Some(match method {
            "GET" => "erp:suppliers:view",
            "POST" => "erp:suppliers:create",
            _ => "erp:suppliers:edit",
        });
    }
    if path.contains("/erp/settings") {
        return Some(if method == "GET" {
            "erp:settings:view"
        } else {
            "erp:settings:manage"
        });
    }
    if path.contains("/erp/purchas") {
        if path.contains("/approve") {
            return Some("erp:purchasing:approve");
        }
        return Some(if method == "GET" {
            "erp:purchasing:view"
        } else {
            "erp:purchasing:create"
        });
    }
    None
}

fn is_hr_policy_exempt_path(is_get: bool, method: &str, path: &str) -> bool {
    if is_get && (path == "/hr/attendance" || path == "/hr/attendance/v1/attendance") {
        return true;
    }
    if method == "POST"
        && path.starts_with("/hr/attendance/")
        && (path.ends_with("/clock-in") || path.ends_with("/clock-out"))
    {
        return true;
    }
    if is_get && path == "/hr/employees/me" {
        return true;
    }
    if (is_get || method == "PUT") && path == "/hr/staff/v1/staff/me/contact" {
        return true;
    }
    if method == "PUT" && path == "/hr/employees/me/pin" {
        return true;
    }
    if path == "/hr/shifts/availability"
        || path.starts_with("/hr/shifts/availability/")
        || path == "/hr/shift/v1/availability"
        || path.starts_with("/hr/shift/v1/availability/")
    {
        return true;
    }
    if path == "/hr/shifts/breaks" || path.starts_with("/hr/shifts/breaks/") {
        return true;
    }
    if is_get && (path == "/hr/payroll/my-runs" || path.starts_with("/hr/payroll/my-runs/")) {
        return true;
    }
    if is_get && path == "/hr/shifts/my-schedule" {
        return true;
    }
    if method == "POST" && path == "/hr/employees/invite/accept" {
        return true;
    }
    is_get && path == "/hr/employees/invite/verify"
}

fn is_payroll_execute_path(path: &str) -> bool {
    path.ends_with("/run") || path.ends_with("/execute") || path.ends_with("/runs/trigger")
}

fn hr_feature_permission(method: &str, path: &str) -> Option<&'static str> {
    let is_get = method == "GET";
    if is_hr_policy_exempt_path(is_get, method, path) {
        return None;
    }
    if path.contains("/hr/payroll") {
        if is_payroll_execute_path(path) {
            return Some("hr:payroll:execute");
        }
        return Some(if is_get {
            "hr:payroll:view"
        } else {
            "hr:payroll:manage"
        });
    }
    if path.contains("/hr/time-off") || path.contains("/hr/time_off") || path.contains("/hr/leave")
    {
        if path.contains("/approve") {
            return Some("hr:time_off:approve");
        }
        return Some("hr:time_off:request");
    }
    if path.contains("/hr/schedule") || path.contains("/hr/shift") {
        return Some("hr:schedules:manage");
    }
    if path.contains("/hr/role") {
        return Some("hr:roles:manage");
    }
    if path.contains("/hr/review/") {
        return Some(if is_get {
            "hr:employees:sensitive_view"
        } else {
            "hr:employees:manage"
        });
    }
    if path.contains("/hr/one-on-one/")
        || path.contains("/hr/one_on_one/")
        || path.contains("/hr/one-on-ones")
    {
        return Some("hr:employees:manage");
    }
    if path.contains("/hr/training/") {
        return Some(if is_get {
            "hr:employees:view"
        } else {
            "hr:employees:manage"
        });
    }
    if path.contains("/hr/benefit/") {
        if path.contains("/benefits/enrollments") {
            return None;
        }
        return Some(if is_get {
            "hr:employees:view"
        } else {
            "hr:employees:manage"
        });
    }
    if path.contains("/hr/dashboard/") && !is_get {
        return Some("hr:employees:manage");
    }
    if path.contains("/hr/employee")
        || path.contains("/hr/staff")
        || path.contains("/hr/attendance")
    {
        if path.contains("/sensitive") {
            return Some("hr:employees:sensitive_view");
        }
        return Some(if is_get {
            "hr:employees:view"
        } else {
            "hr:employees:manage"
        });
    }
    None
}

fn insights_feature_permission(method: &str, path: &str) -> Option<&'static str> {
    if path.contains("/insights/setting") {
        return Some(if method == "GET" {
            "insights:dashboard:view"
        } else {
            "insights:settings:edit"
        });
    }
    if path.contains("/insights/report") {
        if path.ends_with("/export") {
            return Some("insights:reports:export");
        }
        if path.ends_with("/share") {
            return Some("insights:reports:share");
        }
        return Some(if method == "GET" {
            "insights:dashboard:view"
        } else {
            "insights:reports:create"
        });
    }
    if path.contains("/insights/financial") || path.contains("/insights/register") {
        return Some("insights:financial:view");
    }
    if path.contains("/insights/customers") {
        return Some("insights:customers:view");
    }
    if path.contains("/insights/dashboard") {
        return Some("insights:dashboard:view");
    }
    None
}

fn pos_feature_permission(method: &str, is_get: bool, path: &str) -> Option<&'static str> {
    if path != "/pos" && !path.starts_with("/pos/") {
        return None;
    }
    if path == "/pos/reason/v1" || path.starts_with("/pos/reason/v1/") {
        return None;
    }
    if is_get && path == "/pos/menu-item/v1/catalog" {
        return Some("pos:orders:create");
    }
    for list in ["/pos/table/v1/tables", "/pos/floor/v1/floors"] {
        if path == list || path.starts_with(&format!("{list}/")) {
            return Some(if is_get {
                "pos:orders:view"
            } else {
                "pos:terminals:manage"
            });
        }
    }
    if path.starts_with("/pos/receipt/v1/") || path.starts_with("/pos/kds/v1/") {
        return Some("pos:orders:view");
    }
    if method == "POST"
        && (path == "/pos/cash/v1/entries"
            || path == "/pos/cash/v1/entries/receipt"
            || path == "/pos/cash/v1/entries/void"
            || path == "/pos/register-slip/v1/prints"
            || path == "/pos/cash/v1/swaps")
    {
        return Some("pos:orders:view");
    }
    if path.contains("/void") {
        if path.contains("/approve") {
            return Some("pos:orders:void:approve");
        }
        if path.contains("/override") {
            return Some("pos:orders:void:override");
        }
        return Some("pos:orders:void");
    }
    if path.contains("/refund") {
        if path.contains("/approve") {
            return Some("pos:orders:refund:approve");
        }
        if path.contains("/override") {
            return Some("pos:orders:refund:override");
        }
        return Some("pos:orders:refund");
    }
    if path.contains("/discount") {
        return Some("pos:orders:discount");
    }
    // Who may review is decided by the manager's PIN, not by the till's account.
    if (is_get && path == "/pos/register-review/v1/entries")
        || (method == "POST" && path == "/pos/register-review/v1/decisions")
    {
        return Some("pos:orders:view");
    }
    if path == "/pos/supplier/v1/suppliers"
        || (is_get && path == "/pos/expense-category/v1/categories")
        || (is_get && path == "/pos/user/v1/register-staff")
        || (is_get && path == "/pos/product/v1/products")
        || (is_get && path == "/pos/bill/v1/open-bills")
        || (is_get && path == "/pos/purchase-order/v1/open-orders")
        || (is_get && path == "/pos/invoice/v1/open-invoices")
        || (is_get && path == "/pos/customer-statement/v1/statement")
    {
        return Some("pos:orders:view");
    }
    if is_get && path == "/pos/audit/v1/audit" {
        return Some("pos:orders:view");
    }
    if path == "/pos/customer/v1/customers" {
        return Some(if method == "POST" {
            "pos:orders:create"
        } else {
            "pos:orders:view"
        });
    }
    if path.contains("/orders") {
        return Some(if is_get {
            "pos:orders:view"
        } else {
            "pos:orders:create"
        });
    }
    if path.contains("/cash") {
        if path.contains("/drop") {
            return Some("pos:cash:drop");
        }
        if path.contains("/pickup") {
            return Some("pos:cash:pickup");
        }
        if path.contains("/approve") {
            return Some("pos:cash:approve");
        }
        return Some("pos:cash:view");
    }
    if path.contains("/employees") {
        return Some("pos:employees:manage");
    }
    if path.contains("/terminals") {
        return Some(if is_get {
            "pos:orders:view"
        } else {
            "pos:terminals:manage"
        });
    }
    if path.contains("/reports") || path.contains("/audit") {
        return Some("pos:reports:view");
    }
    None
}

fn flow_feature_permission(method: &str, path: &str) -> Option<&'static str> {
    if path.contains("/managers") {
        return Some("flow:managers:manage");
    }
    if path.contains("/team") {
        return Some("flow:team:manage");
    }
    if path.contains("/tasks") {
        if path.contains("/assign") {
            return Some("flow:tasks:assign");
        }
        if method == "GET" {
            return Some("flow:tasks:view");
        }
        if method == "POST" {
            return Some(if path.contains("/attachments") {
                "flow:tasks:edit"
            } else {
                "flow:tasks:create"
            });
        }
        return Some("flow:tasks:edit");
    }
    if path.contains("/projects") {
        if method == "GET" {
            return Some("flow:projects:view");
        }
        if path.contains("/assign") || path.contains("/members") {
            return Some("flow:projects:assign");
        }
        if method == "POST" {
            return Some("flow:projects:create");
        }
        return Some("flow:projects:edit");
    }
    None
}

fn menu_feature_permission(is_get: bool, path: &str) -> Option<&'static str> {
    if path == "/pos/menu-item/v1/menu-items/public" || path.starts_with("/hub/menu/v1/public/") {
        return None;
    }
    if path == "/pos/menu-item/v1/menu-items" || path.starts_with("/pos/menu-item/v1/menu-items/") {
        return Some(if is_get {
            "menu:menus:view"
        } else {
            "menu:menus:edit"
        });
    }
    if !path.starts_with("/menu/") && !path.starts_with("/hub/menu/") {
        return None;
    }
    if !path.starts_with("/hub/menu/")
        && !path.contains("/menus")
        && !path.contains("/branding")
        && !path.contains("/orders")
        && !path.contains("/analytics")
    {
        return None;
    }
    if path.contains("/branding") {
        return Some("menu:branding:edit");
    }
    if path.contains("/orders") {
        return Some("menu:orders:view");
    }
    if path.contains("/analytics") {
        return Some("menu:analytics:view");
    }
    Some(if is_get {
        "menu:menus:view"
    } else {
        "menu:menus:edit"
    })
}

fn recruit_feature_permission(method: &str, path: &str) -> Option<&'static str> {
    if path.contains("/submissions/resume-url") || path.contains("/candidates/sensitive") {
        return Some("recruit:candidates:sensitive_view");
    }
    if path.contains("/submissions") || path.contains("/candidates") {
        if path.contains("/export") {
            return Some("recruit:candidates:export");
        }
        return Some(if method == "GET" {
            "recruit:candidates:view"
        } else {
            "recruit:candidates:edit"
        });
    }
    if path.contains("/careers") || path.contains("/jobs") {
        if path.contains("/publish") {
            return Some("recruit:jobs:publish");
        }
        return Some(if method == "GET" {
            "recruit:jobs:view"
        } else {
            "recruit:jobs:manage"
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_register_slip_print_passes_the_till_gate_like_a_register_entry() {
        for path in [
            "/pos/cash/v1/entries",
            "/pos/cash/v1/entries/void",
            "/pos/register-slip/v1/prints",
        ] {
            assert_eq!(
                feature_permission_for_request(&Method::POST, path),
                Some((APP_POS, "pos:orders:view")),
                "{path}"
            );
        }
    }

    #[test]
    fn a_register_review_passes_the_till_gate_and_leaves_the_rest_to_the_pin() {
        for (method, path) in [
            (Method::GET, "/pos/register-review/v1/entries"),
            (Method::POST, "/pos/register-review/v1/decisions"),
        ] {
            assert_eq!(
                feature_permission_for_request(&method, path),
                Some((APP_POS, "pos:orders:view")),
                "{path}"
            );
        }
    }

    #[test]
    fn receipts_tables_floors_and_the_kitchen_have_their_pos_right() {
        let view = "pos:orders:view";
        let manage = "pos:terminals:manage";
        for (method, path, permission) in [
            (Method::GET, "/pos/receipt/v1/receipts", view),
            (Method::POST, "/pos/receipt/v1/receipts/7/email", view),
            (Method::GET, "/pos/table/v1/tables", view),
            (Method::POST, "/pos/table/v1/tables", manage),
            (Method::PUT, "/pos/table/v1/tables/7", manage),
            (Method::DELETE, "/pos/table/v1/tables/7", manage),
            (Method::GET, "/pos/floor/v1/floors", view),
            (Method::POST, "/pos/floor/v1/floors", manage),
            (Method::PUT, "/pos/floor/v1/floors/7", manage),
            (Method::DELETE, "/pos/floor/v1/floors/7", manage),
            (Method::GET, "/pos/kds/v1/orders", view),
            (Method::PUT, "/pos/kds/v1/7/items/8", view),
        ] {
            assert_eq!(
                feature_permission_for_request(&method, path),
                Some((APP_POS, permission)),
                "{method} {path}"
            );
        }
    }

    #[test]
    fn asking_for_an_app_is_the_only_team_change_open_to_every_member() {
        let requests = "/hub/team/access/v1/requests";
        assert_eq!(
            feature_permission_for_request(&Method::POST, requests),
            None
        );
        for (method, path, permission) in [
            (Method::GET, requests, "hub:team:view"),
            (Method::PUT, requests, "hub:team:edit"),
            (Method::PATCH, requests, "hub:team:edit"),
            (Method::DELETE, requests, "hub:team:edit"),
            (
                Method::POST,
                "/hub/team/access/v1/requests/7/approve",
                "hub:team:edit",
            ),
            (
                Method::POST,
                "/hub/team/access/v1/requests/7/reject",
                "hub:team:edit",
            ),
            (
                Method::POST,
                "/hub/team/access/v1/requestsx",
                "hub:team:edit",
            ),
            (Method::POST, "/hub/team/access/v1", "hub:team:edit"),
            (Method::POST, "/hub/team/groups/v1/groups", "hub:team:edit"),
        ] {
            assert_eq!(
                feature_permission_for_request(&method, path),
                Some((APP_HUB, permission)),
                "{method} {path}"
            );
        }
    }

    #[test]
    fn one_on_ones_routes_use_hr_manage() {
        for method in [Method::GET, Method::POST] {
            for path in [
                "/hr/one-on-one/v1/one-on-ones",
                "/hr/one-on-ones",
                "/hr/one_on_one/v1/one-on-ones",
            ] {
                assert_eq!(
                    feature_permission_for_request(&method, path),
                    Some((APP_HR, "hr:employees:manage")),
                    "{method} {path}"
                );
            }
        }
    }

    #[test]
    fn finance_settings_need_finance_access_to_read_and_a_grant_to_save() {
        let path = "/finance/settings/v1/settings";
        assert_eq!(feature_permission_for_request(&Method::GET, path), None);
        for method in [Method::PUT, Method::POST, Method::PATCH, Method::DELETE] {
            assert_eq!(
                feature_permission_for_request(&method, path),
                Some((APP_FINANCE, "finance:settings:manage"))
            );
        }
        assert_eq!(
            feature_permission_for_request(&Method::GET, "/finance/tax/v1/tax"),
            Some((APP_FINANCE, "finance:tax:configure"))
        );
    }

    #[test]
    fn a_stock_entry_and_its_discard_pass_the_same_till_gate() {
        let gate = |path| feature_permission_for_request(&Method::POST, path);
        assert_eq!(gate("/pos/stock/v1/discards"), gate("/pos/stock/v1/waste"));
    }
}
