package http

import (
	"net/http"
	"strings"

	"github.com/voxire/onion/internal/platform/authorization"
)

// featurePermissionForRequest maps the HTTP surface to the canonical feature
// permission that protects it. App access remains a separate check in the
// authentication middleware. A route is left unmapped when the matrix does
// not define a feature permission for that surface, rather than guessing a
// broader permission. The AI namespaces are the one exception: they claim
// every sub-path so an unmapped one cannot skip the check, see
// aiFeaturePermission.
func featurePermissionForRequest(method, path string) (authorization.AppID, string, bool) {
	path = strings.ToLower(strings.TrimRight(path, "/"))
	method = strings.ToUpper(method)

	if permission, ok := aiFeaturePermission(path); ok {
		return authorization.AppHub, permission, true
	}
	if permission, ok := hubFeaturePermission(method, path); ok {
		return authorization.AppHub, permission, true
	}
	if permission, ok := financeFeaturePermission(method, path); ok {
		return authorization.AppFinance, permission, true
	}
	if permission, ok := crmFeaturePermission(method, path); ok {
		return authorization.AppCRM, permission, true
	}
	if permission, ok := erpFeaturePermission(method, path); ok {
		return authorization.AppERP, permission, true
	}
	if permission, ok := hrFeaturePermission(method, path); ok {
		return authorization.AppHR, permission, true
	}
	if permission, ok := insightsFeaturePermission(method, path); ok {
		return authorization.AppInsights, permission, true
	}
	if permission, ok := posFeaturePermission(method, path); ok {
		return authorization.AppPOS, permission, true
	}
	if permission, ok := flowFeaturePermission(method, path); ok {
		return authorization.AppFlow, permission, true
	}
	if permission, ok := menuFeaturePermission(method, path); ok {
		return authorization.AppMenu, permission, true
	}
	if permission, ok := recruitFeaturePermission(method, path); ok {
		return authorization.AppRecruit, permission, true
	}
	return "", "", false
}

// alternateFeaturePermissions lists the permissions that open a route as well
// as the one featurePermissionForRequest names. The handler still decides what
// each of them may do there.
func alternateFeaturePermissions(method, path string) []string {
	path = strings.ToLower(strings.TrimRight(path, "/"))
	method = strings.ToUpper(method)
	switch {
	case strings.HasPrefix(path, "/erp/warehouse") && method == http.MethodGet:
		// Stock transfers, receiving and stock takes pick from this list.
		return []string{"erp:inventory:view", "erp:inventory:transfer"}
	case path == "/recruit/careers" && (method == http.MethodPost || method == http.MethodPut):
		// People who draft postings; archiving one is a DELETE here.
		return []string{"recruit:jobs:create"}
	}
	return nil
}

// The AI subsystem (the echo module: /caret, /ai, and the hub.caret.v1 and
// hub.ai.v1 contract routes) is mounted outside every application prefix, so
// appForPath and the per-app matchers below used to claim none of it and a
// request reached a handler carrying nothing but a valid token. Caret is a Hub
// surface, so it takes the same minimum Hub permission that /hub/dashboard
// already requires.
//
// No per-tool permission belongs here. POST /caret/tools/decision fans out to a
// registry whose tools each own the permission of the app they touch, and a
// permission outside the catalog could not be granted to anyone, which would
// deny the whole product.
func aiFeaturePermission(path string) (string, bool) {
	if isAISurfacePath(path) {
		return "hub:dashboard:view", true
	}
	return "", false
}

// isAISurfacePath claims the whole AI namespace rather than only the routes
// that exist today, so a sub-path with no matrix entry is still gated by the
// middleware instead of falling through to the unmapped catch-all. Comparing a
// whole segment keeps a neighbouring route such as /aircraft from being
// classified as AI.
func isAISurfacePath(path string) bool {
	for _, namespace := range []string{"/caret", "/ai", "/hub/caret", "/hub/ai"} {
		if path == namespace || strings.HasPrefix(path, namespace+"/") {
			return true
		}
	}
	return false
}

func hubFeaturePermission(method, path string) (string, bool) {
	switch {
	case strings.HasPrefix(path, "/hub/dashboard"):
		return "hub:dashboard:view", true
	case strings.HasPrefix(path, "/hub/team"):
		if strings.Contains(path, "/invite") {
			return "hub:team:invite", true
		}
		if strings.Contains(path, "/deactivate") {
			return "hub:team:deactivate", true
		}
		if method == http.MethodGet {
			return "hub:team:view", true
		}
		return "hub:team:edit", true
	case strings.HasPrefix(path, "/hub/roles"), strings.HasPrefix(path, "/hub/permission"):
		if method == http.MethodGet {
			return "hub:roles:view", true
		}
		if method == http.MethodPost {
			return "hub:roles:create", true
		}
		if method == http.MethodDelete {
			return "hub:roles:archive", true
		}
		return "hub:roles:edit", true
	case strings.HasPrefix(path, "/hub/licenses"):
		return "hub:licenses:manage", true
	case strings.HasPrefix(path, "/hub/groups"):
		return "hub:groups:manage", true
	case strings.HasPrefix(path, "/hub/hierarchy"):
		return "hub:hierarchy:manage", true
	case strings.HasPrefix(path, "/hub/audit"):
		return "hub:audit:view", true
	case path == "/hub/security/v1/organization/mfa":
		return "hub:security:manage", true
	case strings.HasPrefix(path, "/hub/api-keys"), strings.HasPrefix(path, "/hub/api_keys"):
		return "hub:api_keys:manage", true
	}
	return "", false
}

func financeFeaturePermission(method, path string) (string, bool) {
	switch {
	case strings.HasPrefix(path, "/finance/bill"):
		if method == http.MethodGet {
			return "finance:bills:view", true
		}
		return "finance:bills:manage", true
	case path == "/finance/statement/v1/cash-flow/daily":
		return "finance:reports:view", true
	case strings.HasPrefix(path, "/finance/account"), strings.HasPrefix(path, "/finance/journal"), strings.HasPrefix(path, "/finance/statement"):
		if method == http.MethodGet {
			return "finance:accounts:view", true
		}
		return "finance:accounts:manage", true
	case strings.HasPrefix(path, "/finance/expense-categor"):
		if method == http.MethodGet {
			return "finance:expenses:view", true
		}
		return "finance:expenses:create", true
	case strings.HasPrefix(path, "/finance/invoices"):
		if strings.HasSuffix(path, "/send") {
			return "finance:invoices:send", true
		}
		if method == http.MethodGet {
			return "finance:invoices:view", true
		}
		if method == http.MethodPost {
			return "finance:invoices:create", true
		}
		return "finance:invoices:create", true
	case strings.HasPrefix(path, "/finance/quote"), strings.HasPrefix(path, "/finance/quotes"):
		if method == http.MethodGet {
			return "finance:quotes:view", true
		}
		return "finance:quotes:manage", true
	case strings.HasPrefix(path, "/finance/recurring-invoice"), strings.HasPrefix(path, "/finance/recurring-invoices"), strings.HasPrefix(path, "/finance/recurring_invoice"):
		if method == http.MethodGet {
			return "finance:recurring_invoices:view", true
		}
		return "finance:recurring_invoices:manage", true
	case strings.HasPrefix(path, "/finance/expenses"):
		if strings.Contains(path, "/approve") {
			return "finance:expenses:approve", true
		}
		if method == http.MethodGet {
			return "finance:expenses:view", true
		}
		if method == http.MethodPost {
			return "finance:expenses:create", true
		}
	case strings.HasPrefix(path, "/finance/bank"):
		if strings.Contains(path, "/sensitive") {
			return "finance:bank_feeds:sensitive_view", true
		}
		if method == http.MethodGet {
			return "finance:bank_feeds:view", true
		}
		return "finance:bank_feeds:manage", true
	case strings.HasPrefix(path, "/finance/reconciliation"):
		if method == http.MethodGet {
			return "finance:reconciliation:view", true
		}
		return "finance:reconciliation:manage", true
	case strings.HasPrefix(path, "/finance/report"), strings.HasPrefix(path, "/finance/dashboard"):
		if strings.HasSuffix(path, "/export") {
			return "finance:reports:export", true
		}
		if method == http.MethodGet {
			return "finance:reports:view", true
		}
	case strings.HasPrefix(path, "/finance/tax"):
		return "finance:tax:configure", true
	}
	return "", false
}

func crmFeaturePermission(method, path string) (string, bool) {
	switch {
	case strings.Contains(path, "/crm/segment"):
		return "crm:segments:manage", true
	case strings.Contains(path, "/crm/template"):
		return "crm:templates:manage", true
	case strings.Contains(path, "/crm/campaign"):
		if strings.HasSuffix(path, "/send") {
			return "crm:campaigns:send", true
		}
		if method == http.MethodGet {
			return "crm:campaigns:view", true
		}
		if method == http.MethodPost {
			return "crm:campaigns:create", true
		}
		return "crm:campaigns:manage", true
	case strings.Contains(path, "/crm/loyalty"):
		return "crm:loyalty:manage", true
	case strings.Contains(path, "/crm/automation"):
		return "crm:automations:manage", true
	case strings.Contains(path, "/crm/feedback"):
		return "crm:customers:view", true
	case strings.Contains(path, "/crm/settings"):
		return "crm:customers:edit", true
	case strings.Contains(path, "/crm/dashboard"):
		return "crm:customers:view", true
	case strings.HasSuffix(path, "/crm/customers/export"):
		return "crm:customers:export", true
	case strings.Contains(path, "/crm/customer"), strings.Contains(path, "/crm/sales"):
		if method == http.MethodGet {
			return "crm:customers:view", true
		}
		if method == http.MethodPost {
			return "crm:customers:create", true
		}
		if method == http.MethodPut || method == http.MethodPatch {
			return "crm:customers:edit", true
		}
		if method == http.MethodDelete {
			return "crm:customers:delete", true
		}
	}
	return "", false
}

func erpFeaturePermission(method, path string) (string, bool) {
	switch {
	case strings.Contains(path, "/erp/product"), strings.Contains(path, "/erp/variant"), strings.Contains(path, "/erp/recipe"), strings.Contains(path, "/erp/category"), strings.Contains(path, "/erp/brand"):
		if method == http.MethodGet {
			return "erp:products:view", true
		}
		if method == http.MethodPost {
			return "erp:products:create", true
		}
		if method == http.MethodPut || method == http.MethodPatch {
			return "erp:products:edit", true
		}
		if method == http.MethodDelete {
			return "erp:products:delete", true
		}
	case strings.Contains(path, "/erp/inventory"):
		if strings.Contains(path, "/transfer") {
			return "erp:inventory:transfer", true
		}
		if strings.Contains(path, "/approve") {
			return "erp:inventory:approve", true
		}
		if method != http.MethodGet {
			return "erp:inventory:adjust", true
		}
		return "erp:inventory:view", true
	case strings.Contains(path, "/erp/stock-take"):
		if method == http.MethodGet {
			return "erp:inventory:view", true
		}
		if method == http.MethodPost {
			return "erp:inventory:adjust", true
		}
		return "erp:inventory:approve", true
	case strings.Contains(path, "/erp/stock-transfer"):
		if method == http.MethodGet {
			return "erp:inventory:view", true
		}
		return "erp:inventory:transfer", true
	case strings.Contains(path, "/erp/warehouse"):
		return "erp:warehouses:manage", true
	case strings.Contains(path, "/erp/supplier"):
		if method == http.MethodGet {
			return "erp:suppliers:view", true
		}
		if method == http.MethodPost {
			return "erp:suppliers:create", true
		}
		return "erp:suppliers:edit", true
	case strings.Contains(path, "/erp/settings"):
		if method == http.MethodGet {
			return "erp:settings:view", true
		}
		return "erp:settings:manage", true
	case strings.Contains(path, "/erp/purchas"):
		if strings.Contains(path, "/approve") {
			return "erp:purchasing:approve", true
		}
		if method == http.MethodGet {
			return "erp:purchasing:view", true
		}
		return "erp:purchasing:create", true
	}
	return "", false
}

func isHRPolicyExemptPath(method, path string) bool {
	// Attendance history, clock-in/clock-out, self profile lookup, and
	// availability are self-scoped by their handlers. Keep these exact routes
	// unmapped here so every HR app user can use them while app access remains
	// enforced by auth middleware.
	if method == http.MethodGet &&
		(path == "/hr/attendance" || path == "/hr/attendance/v1/attendance") {
		return true
	}
	if method == http.MethodPost && strings.HasPrefix(path, "/hr/attendance/") &&
		(strings.HasSuffix(path, "/clock-in") || strings.HasSuffix(path, "/clock-out")) {
		return true
	}
	if method == http.MethodGet && path == "/hr/employees/me" {
		return true
	}
	if (method == http.MethodGet || method == http.MethodPut) && path == "/hr/staff/v1/staff/me/contact" {
		return true
	}
	// Setting a clock-in PIN resolves the employee from the caller's session
	// and ignores any employee id in the body.
	if method == http.MethodPut && path == "/hr/employees/me/pin" {
		return true
	}
	if path == "/hr/shifts/availability" || strings.HasPrefix(path, "/hr/shifts/availability/") ||
		path == "/hr/shift/v1/availability" || strings.HasPrefix(path, "/hr/shift/v1/availability/") {
		return true
	}
	if path == "/hr/shifts/breaks" || strings.HasPrefix(path, "/hr/shifts/breaks/") {
		return true
	}
	if method == http.MethodGet &&
		(path == "/hr/payroll/my-runs" || strings.HasPrefix(path, "/hr/payroll/my-runs/")) {
		return true
	}
	// The handler takes the employee from the session and accepts only a week.
	if method == http.MethodGet && path == "/hr/shifts/my-schedule" {
		return true
	}
	// Invite acceptance and verification are self-scoped: both handlers take the
	// account from the auth context, refuse an anonymous caller, and acceptance
	// additionally requires the caller's account email to equal the address the
	// invite was sent to, so nothing in the request selects another tenant or
	// another employee. Gating them on hr:employees:manage refused the invitee
	// before those checks could run.
	//
	// Exact paths on the registered method only, so issuing an invite
	// (POST /hr/employees/invite) stays behind hr:employees:manage.
	if method == http.MethodPost && path == "/hr/employees/invite/accept" {
		return true
	}

	return method == http.MethodGet && path == "/hr/employees/invite/verify"
}

func isPayrollExecutePath(path string) bool {
	return strings.HasSuffix(path, "/run") ||
		strings.HasSuffix(path, "/execute") ||
		strings.HasSuffix(path, "/runs/trigger")
}

func hrFeaturePermission(method, path string) (string, bool) {
	switch {
	case isHRPolicyExemptPath(method, path):
		return "", false
	case strings.Contains(path, "/hr/payroll"):
		if isPayrollExecutePath(path) {
			return "hr:payroll:execute", true
		}
		if method == http.MethodGet {
			return "hr:payroll:view", true
		}
		return "hr:payroll:manage", true
	case strings.Contains(path, "/hr/time-off"), strings.Contains(path, "/hr/time_off"), strings.Contains(path, "/hr/leave"):
		if strings.Contains(path, "/approve") {
			return "hr:time_off:approve", true
		}
		return "hr:time_off:request", true
	case strings.Contains(path, "/hr/schedule"), strings.Contains(path, "/hr/shift"):
		return "hr:schedules:manage", true
	case strings.Contains(path, "/hr/role"):
		return "hr:roles:manage", true
	case strings.Contains(path, "/hr/review/"):
		if method == http.MethodGet {
			return "hr:employees:sensitive_view", true
		}
		return "hr:employees:manage", true
	case strings.Contains(path, "/hr/one_on_one/"), strings.Contains(path, "/hr/one-on-ones"):
		return "hr:employees:manage", true
	case strings.Contains(path, "/hr/training/"):
		if method == http.MethodGet {
			return "hr:employees:view", true
		}
		return "hr:employees:manage", true
	case strings.Contains(path, "/hr/benefit/"):
		// Enrolling and listing one's own enrollments resolve the employee from
		// the auth context, so they stay open to every employee.
		if strings.Contains(path, "/benefits/enrollments") {
			return "", false
		}
		if method == http.MethodGet {
			return "hr:employees:view", true
		}
		return "hr:employees:manage", true
	case strings.Contains(path, "/hr/dashboard/") && method != http.MethodGet:
		return "hr:employees:manage", true
	case strings.Contains(path, "/hr/employee"), strings.Contains(path, "/hr/staff"), strings.Contains(path, "/hr/attendance"):
		if strings.Contains(path, "/sensitive") {
			return "hr:employees:sensitive_view", true
		}
		if method == http.MethodGet {
			return "hr:employees:view", true
		}
		return "hr:employees:manage", true
	}
	return "", false
}

func insightsFeaturePermission(method, path string) (string, bool) {
	switch {
	case strings.Contains(path, "/insights/setting"):
		if method == http.MethodGet {
			return "insights:dashboard:view", true
		}
		return "insights:settings:edit", true
	case strings.Contains(path, "/insights/report"):
		if strings.HasSuffix(path, "/export") {
			return "insights:reports:export", true
		}
		if strings.HasSuffix(path, "/share") {
			return "insights:reports:share", true
		}
		if method == http.MethodGet {
			return "insights:dashboard:view", true
		}
		return "insights:reports:create", true
	case strings.Contains(path, "/insights/financial"):
		return "insights:financial:view", true
	case strings.Contains(path, "/insights/register"):
		return "insights:financial:view", true
	case strings.Contains(path, "/insights/customers"):
		return "insights:customers:view", true
	case strings.Contains(path, "/insights/dashboard"):
		return "insights:dashboard:view", true
	}
	return "", false
}

func posFeaturePermission(method, path string) (string, bool) {
	// The POS matcher is intentionally anchored to the POS namespace. Broad
	// substrings such as "/employees" and "/reports" otherwise classify
	// unmapped HR/Finance routes as POS features and deny legitimate users.
	if path != "/pos" && !strings.HasPrefix(path, "/pos/") {
		return "", false
	}

	// The reason lists are named for the actions they serve, so their paths
	// contain /void, /refund and /discount. Without this they would need the
	// permission to void, refund or discount just to read the list. Every
	// member of the business may read a list and the handler checks who may
	// save one, so they stay unmapped here.
	if path == "/pos/reason/v1" || strings.HasPrefix(path, "/pos/reason/v1/") {
		return "", false
	}

	switch {
	case method == http.MethodGet && path == "/pos/menu-item/v1/catalog":
		return "pos:orders:create", true
	case strings.Contains(path, "/void"):
		if strings.Contains(path, "/approve") {
			return "pos:orders:void:approve", true
		}
		if strings.Contains(path, "/override") {
			return "pos:orders:void:override", true
		}
		return "pos:orders:void", true
	case strings.Contains(path, "/refund"):
		if strings.Contains(path, "/approve") {
			return "pos:orders:refund:approve", true
		}
		if strings.Contains(path, "/override") {
			return "pos:orders:refund:override", true
		}
		return "pos:orders:refund", true
	case strings.Contains(path, "/discount"):
		return "pos:orders:discount", true
	case path == "/pos/supplier/v1/suppliers",
		method == http.MethodGet && path == "/pos/expense-category/v1/categories",
		method == http.MethodGet && path == "/pos/user/v1/register-staff",
		method == http.MethodGet && path == "/pos/product/v1/products",
		method == http.MethodGet && path == "/pos/bill/v1/open-bills",
		method == http.MethodGet && path == "/pos/purchase-order/v1/open-orders",
		method == http.MethodGet && path == "/pos/invoice/v1/open-invoices",
		method == http.MethodGet && path == "/pos/customer-statement/v1/statement":
		// The lists a Register step reads. Like an entry, the device only has
		// to be a till of this business here; the handler checks Use the
		// Register at the till's location against the PIN employee.
		return "pos:orders:view", true
	case method == http.MethodGet && path == "/pos/audit/v1/audit":
		// The POS History. Any till of the business may ask; the handler
		// decides what the PIN employee sees: their own recent lines, their
		// location with pos:history:view there, or every location.
		return "pos:orders:view", true
	case path == "/pos/customer/v1/customers":
		// Looking a customer up from the till needs the same permission as
		// seeing orders, and adding one the same as taking an order. These
		// routes used to need only the POS app.
		if method == http.MethodPost {
			return "pos:orders:create", true
		}
		return "pos:orders:view", true
	case method == http.MethodPost && (path == "/pos/cash/v1/entries" || path == "/pos/cash/v1/entries/receipt" || path == "/pos/cash/v1/swaps"):
		// The device only has to be a till of this business here: orders
		// view is what PIN sign-in itself requires. The entry handler checks
		// Use the Register against the employee who signed in with their
		// PIN, or against the device account when no PIN token is sent.
		return "pos:orders:view", true
	case strings.Contains(path, "/orders"):
		if method == http.MethodGet {
			return "pos:orders:view", true
		}
		return "pos:orders:create", true
	case strings.Contains(path, "/cash"):
		if strings.Contains(path, "/drop") {
			return "pos:cash:drop", true
		}
		if strings.Contains(path, "/pickup") {
			return "pos:cash:pickup", true
		}
		if strings.Contains(path, "/approve") {
			return "pos:cash:approve", true
		}
		return "pos:cash:view", true
	case strings.Contains(path, "/employees"):
		return "pos:employees:manage", true
	case strings.Contains(path, "/terminals"):
		if method == http.MethodGet {
			return "pos:orders:view", true
		}
		return "pos:terminals:manage", true
	case strings.Contains(path, "/reports"), strings.Contains(path, "/audit"):
		return "pos:reports:view", true
	}
	return "", false
}

// Flow's only /settings routes are GET and PUT /flow/setting/v1/settings, which
// read and write one row keyed on the caller's own user id: notification
// preferences and the sidebar layout. Nothing there is business-wide, so they
// are deliberately absent from this table. Gating them on
// flow:settings:manage stopped an ordinary member from turning off their own
// email notifications, and the handlers' own GetAuthUser scoping is what keeps
// a caller to their own row. Business-wide Flow settings, if any are ever
// added, need their own path rather than this substring.
func flowFeaturePermission(method, path string) (string, bool) {
	switch {
	case strings.Contains(path, "/managers"):
		return "flow:managers:manage", true
	case strings.Contains(path, "/team"):
		return "flow:team:manage", true
	case strings.Contains(path, "/tasks"):
		if strings.Contains(path, "/assign") {
			return "flow:tasks:assign", true
		}
		if method == http.MethodGet {
			return "flow:tasks:view", true
		}
		if method == http.MethodPost {
			if strings.Contains(path, "/attachments") {
				return "flow:tasks:edit", true
			}
			return "flow:tasks:create", true
		}
		return "flow:tasks:edit", true
	case strings.Contains(path, "/projects"):
		if method == http.MethodGet {
			return "flow:projects:view", true
		}
		if strings.Contains(path, "/assign") || strings.Contains(path, "/members") {
			return "flow:projects:assign", true
		}
		if method == http.MethodPost {
			return "flow:projects:create", true
		}
		return "flow:projects:edit", true
	}
	return "", false
}

func menuFeaturePermission(method, path string) (string, bool) {
	if path == "/pos/menu-item/v1/menu-items/public" || strings.HasPrefix(path, "/hub/menu/v1/public/") {
		return "", false
	}
	if path == "/pos/menu-item/v1/menu-items" || strings.HasPrefix(path, "/pos/menu-item/v1/menu-items/") {
		if method == http.MethodGet {
			return "menu:menus:view", true
		}
		return "menu:menus:edit", true
	}
	if !strings.HasPrefix(path, "/menu/") && !strings.HasPrefix(path, "/hub/menu/") {
		return "", false
	}
	if !strings.HasPrefix(path, "/hub/menu/") &&
		!strings.Contains(path, "/menus") &&
		!strings.Contains(path, "/branding") &&
		!strings.Contains(path, "/orders") &&
		!strings.Contains(path, "/analytics") {
		return "", false
	}
	switch {
	case strings.Contains(path, "/branding"):
		return "menu:branding:edit", true
	case strings.Contains(path, "/orders"):
		return "menu:orders:view", true
	case strings.Contains(path, "/analytics"):
		return "menu:analytics:view", true
	case method == http.MethodGet:
		return "menu:menus:view", true
	default:
		return "menu:menus:edit", true
	}
}

func recruitFeaturePermission(method, path string) (string, bool) {
	switch {
	case strings.Contains(path, "/submissions/resume-url") || strings.Contains(path, "/candidates/sensitive"):
		return "recruit:candidates:sensitive_view", true
	case strings.Contains(path, "/submissions") || strings.Contains(path, "/candidates"):
		if strings.Contains(path, "/export") {
			return "recruit:candidates:export", true
		}
		if method == http.MethodGet {
			return "recruit:candidates:view", true
		}
		return "recruit:candidates:edit", true
	case strings.Contains(path, "/careers") || strings.Contains(path, "/jobs"):
		if strings.Contains(path, "/publish") {
			return "recruit:jobs:publish", true
		}
		if method == http.MethodGet {
			return "recruit:jobs:view", true
		}
		return "recruit:jobs:manage", true
	}
	return "", false
}
