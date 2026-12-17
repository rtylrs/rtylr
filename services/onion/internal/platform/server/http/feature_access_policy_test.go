package http

import (
	"net/http"
	"slices"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

func TestCustomerExportUsesCanonicalPermission(t *testing.T) {
	appID, permission, ok := featurePermissionForRequest(http.MethodGet, "/crm/customers/export")
	if !ok || appID != "crm" || permission != "crm:customers:export" {
		t.Fatalf("customer export mapping = %s:%s,%t", appID, permission, ok)
	}
}

func TestFinanceAndCRMFeatureRoutesUseCanonicalPermissions(t *testing.T) {
	for _, request := range []struct {
		method, path string
		app          authorization.AppID
		permission   string
	}{
		{http.MethodGet, "/finance/account/v1/accounts", authorization.AppFinance, "finance:accounts:view"},
		{http.MethodPut, "/finance/account/v1/accounts/9", authorization.AppFinance, "finance:accounts:manage"},
		{http.MethodGet, "/finance/bill/v1/bills", authorization.AppFinance, "finance:bills:view"},
		{http.MethodPost, "/finance/bill/v1/bills", authorization.AppFinance, "finance:bills:manage"},
		{http.MethodGet, "/finance/journal/v1/journal-entries", authorization.AppFinance, "finance:accounts:view"},
		{http.MethodPost, "/finance/journal/v1/journal-entries", authorization.AppFinance, "finance:accounts:manage"},
		{http.MethodGet, "/finance/statement/v1/balance-sheet", authorization.AppFinance, "finance:accounts:view"},
		{http.MethodGet, "/finance/statement/v1/cash-flow/daily", authorization.AppFinance, "finance:reports:view"},
		{http.MethodPut, "/finance/bank_account/v1/bank-accounts/9", authorization.AppFinance, "finance:bank_feeds:manage"},
		{http.MethodGet, "/finance/expense-categories", authorization.AppFinance, "finance:expenses:view"},
		{http.MethodPut, "/finance/expense-categories", authorization.AppFinance, "finance:expenses:create"},
		{http.MethodPut, "/finance/invoices/9", authorization.AppFinance, "finance:invoices:create"},
		{http.MethodGet, "/finance/reconciliation/v1/reconciliation", authorization.AppFinance, "finance:reconciliation:view"},
		{http.MethodPost, "/finance/reconciliation/v1/reconciliation/match", authorization.AppFinance, "finance:reconciliation:manage"},
		{http.MethodGet, "/crm/dashboard", authorization.AppCRM, "crm:customers:view"},
		{http.MethodDelete, "/crm/campaign/v1/campaigns/9", authorization.AppCRM, "crm:campaigns:manage"},
		{http.MethodPut, "/crm/campaigns/9/status", authorization.AppCRM, "crm:campaigns:manage"},
		{http.MethodGet, "/crm/segment/v1/segments", authorization.AppCRM, "crm:segments:manage"},
		{http.MethodPost, "/crm/template/v1/templates", authorization.AppCRM, "crm:templates:manage"},
		{http.MethodGet, "/crm/feedback", authorization.AppCRM, "crm:customers:view"},
		{http.MethodPut, "/crm/settings", authorization.AppCRM, "crm:customers:edit"},
	} {
		t.Run(request.method+" "+request.path, func(t *testing.T) {
			app, permission, ok := featurePermissionForRequest(request.method, request.path)
			if !ok || app != request.app || permission != request.permission {
				t.Fatalf("mapping = %s:%s,%t, want %s:%s,true", app, permission, ok, request.app, request.permission)
			}
		})
	}
}

func TestPOSCatalogAndMenuAdministrationUseSeparatePermissions(t *testing.T) {
	for _, request := range []struct {
		method, path string
		app          authorization.AppID
		permission   string
	}{
		{http.MethodGet, "/pos/menu-item/v1/catalog", authorization.AppPOS, "pos:orders:create"},
		{http.MethodGet, "/pos/menu-item/v1/menu-items", authorization.AppMenu, "menu:menus:view"},
		{http.MethodGet, "/pos/menu-item/v1/menu-items/7", authorization.AppMenu, "menu:menus:view"},
		{http.MethodPost, "/pos/menu-item/v1/menu-items", authorization.AppMenu, "menu:menus:edit"},
		{http.MethodPut, "/pos/menu-item/v1/menu-items/7", authorization.AppMenu, "menu:menus:edit"},
		{http.MethodDelete, "/pos/menu-item/v1/menu-items/7", authorization.AppMenu, "menu:menus:edit"},
	} {
		t.Run(request.method+" "+request.path, func(t *testing.T) {
			app, permission, ok := featurePermissionForRequest(request.method, request.path)
			if !ok || app != request.app || permission != request.permission {
				t.Fatalf("mapping = %s:%s,%t, want %s:%s,true", app, permission, ok, request.app, request.permission)
			}
		})
	}
}

func TestPOSTerminalsSeparateReadAndManagePermissions(t *testing.T) {
	for _, request := range []struct {
		method, path string
		app          authorization.AppID
		permission   string
	}{
		{http.MethodGet, "/pos/terminal/v1/terminals", authorization.AppPOS, "pos:orders:view"},
		{http.MethodPost, "/pos/terminal/v1/terminals", authorization.AppPOS, "pos:terminals:manage"},
		{http.MethodPut, "/pos/terminal/v1/terminals/7", authorization.AppPOS, "pos:terminals:manage"},
		{http.MethodPost, "/pos/terminal/v1/terminals/heartbeat", authorization.AppPOS, "pos:terminals:manage"},
	} {
		t.Run(request.method+" "+request.path, func(t *testing.T) {
			app, permission, ok := featurePermissionForRequest(request.method, request.path)
			if !ok || app != request.app || permission != request.permission {
				t.Fatalf("mapping = %s:%s,%t, want %s:%s,true", app, permission, ok, request.app, request.permission)
			}
		})
	}
}

// Recording a Register entry only needs a POS device at this boundary: the
// handler checks Use the Register against the PIN employee. Reading entries
// and the legacy cash routes keep their own permissions (the legacy paid in,
// /adjust, is checked for pos:cash:approve in its handler).
func TestPOSRegisterEntriesLeaveUseTheRegisterToTheHandler(t *testing.T) {
	for _, request := range []struct {
		method, path, permission string
	}{
		{http.MethodPost, "/pos/cash/v1/entries", "pos:orders:view"},
		{http.MethodPost, "/pos/cash/v1/entries/receipt", "pos:orders:view"},
		{http.MethodPost, "/pos/cash/v1/swaps", "pos:orders:view"},
		{http.MethodGet, "/pos/cash/v1/entries", "pos:cash:view"},
		{http.MethodGet, "/pos/supplier/v1/suppliers", "pos:orders:view"},
		{http.MethodPost, "/pos/supplier/v1/suppliers", "pos:orders:view"},
		{http.MethodGet, "/pos/expense-category/v1/categories", "pos:orders:view"},
		{http.MethodGet, "/pos/user/v1/register-staff", "pos:orders:view"},
		{http.MethodGet, "/pos/product/v1/products", "pos:orders:view"},
		{http.MethodGet, "/pos/bill/v1/open-bills", "pos:orders:view"},
		{http.MethodGet, "/pos/purchase-order/v1/open-orders", "pos:orders:view"},
		{http.MethodGet, "/pos/invoice/v1/open-invoices", "pos:orders:view"},
		{http.MethodGet, "/pos/customer-statement/v1/statement", "pos:orders:view"},
		{http.MethodGet, "/pos/customer/v1/customers", "pos:orders:view"},
		{http.MethodPost, "/pos/customer/v1/customers", "pos:orders:create"},
		{http.MethodPost, "/pos/cash/v1/drop", "pos:cash:drop"},
		{http.MethodPost, "/pos/cash/v1/pickup", "pos:cash:pickup"},
		{http.MethodPost, "/pos/cash/v1/adjust", "pos:cash:view"},
	} {
		t.Run(request.method+" "+request.path, func(t *testing.T) {
			app, permission, ok := featurePermissionForRequest(request.method, request.path)
			if !ok || app != authorization.AppPOS || permission != request.permission {
				t.Fatalf("mapping = %s:%s,%t, want pos:%s,true", app, permission, ok, request.permission)
			}
		})
	}
}

// Reading the POS History only needs a POS device at this boundary, so a
// cashier can read their own lines; the handler decides what the PIN employee
// may see. Any other audit path keeps needing reports view.
func TestPOSHistoryLeavesVisibilityToTheHandler(t *testing.T) {
	for _, request := range []struct {
		method, path, permission string
	}{
		{http.MethodGet, "/pos/audit/v1/audit", "pos:orders:view"},
		{http.MethodPost, "/pos/audit/v1/audit", "pos:reports:view"},
		{http.MethodGet, "/pos/audit/v1/other", "pos:reports:view"},
	} {
		t.Run(request.method+" "+request.path, func(t *testing.T) {
			app, permission, ok := featurePermissionForRequest(request.method, request.path)
			if !ok || app != authorization.AppPOS || permission != request.permission {
				t.Fatalf("mapping = %s:%s,%t, want pos:%s,true", app, permission, ok, request.permission)
			}
		})
	}
}

// The reason lists carry the action they serve in their path. They must not
// pick up the permission to void, refund or discount: a cashier without the
// right to refund still reads the refund reasons, and the handler checks who
// may save a list. The order actions themselves keep their permissions.
func TestPOSReasonListsLeaveAccessToTheHandler(t *testing.T) {
	for _, method := range []string{http.MethodGet, http.MethodPut} {
		for _, kind := range []string{"void", "refund", "discount", "waste"} {
			path := "/pos/reason/v1/lists/" + kind
			if app, permission, ok := featurePermissionForRequest(method, path); ok {
				t.Fatalf("%s %s maps to %s:%s, want unmapped", method, path, app, permission)
			}
		}
	}
	for _, request := range []struct{ path, permission string }{
		{"/pos/orders/v1/orders/7/void", "pos:orders:void"},
		{"/pos/orders/refunds/v1/orders/7/refund", "pos:orders:refund"},
		{"/pos/orders/discounts/v1/orders/7/discount", "pos:orders:discount"},
		{"/pos/reasons/void", "pos:orders:void"},
	} {
		app, permission, ok := featurePermissionForRequest(http.MethodPost, request.path)
		if !ok || app != authorization.AppPOS || permission != request.permission {
			t.Fatalf("%s maps to %s:%s,%t, want pos:%s", request.path, app, permission, ok, request.permission)
		}
	}
}

// A session's expected cash is drawer data: reading it needs cash view, which
// every cashier holds, on top of the session handler's own check.
func TestPOSSessionCashNeedsCashView(t *testing.T) {
	app, permission, ok := featurePermissionForRequest(http.MethodGet, "/pos/session/v1/sessions/7/cash")
	if !ok || app != authorization.AppPOS || permission != "pos:cash:view" {
		t.Fatalf("mapping = %s:%s,%t, want pos:pos:cash:view,true", app, permission, ok)
	}
}

func TestInsightsSettingsSeparateReadAndWritePermissions(t *testing.T) {
	for _, request := range []struct {
		method     string
		permission string
	}{
		{http.MethodGet, "insights:dashboard:view"},
		{http.MethodPut, "insights:settings:edit"},
	} {
		t.Run(request.method, func(t *testing.T) {
			appID, permission, ok := featurePermissionForRequest(request.method, "/insights/setting/v1/settings")
			if !ok || appID != authorization.AppInsights || permission != request.permission {
				t.Fatalf("settings mapping = %s:%s,%t, want insights:%s,true", appID, permission, ok, request.permission)
			}
		})
	}
}

func TestInsightsRegisterRoutesRequireFinancialView(t *testing.T) {
	for _, path := range []string{
		"/insights/register/v1/locations",
		"/insights/register/v1/cash-out",
		"/insights/register/v1/drawer-differences",
		"/insights/register/v1/waste-cost",
	} {
		appID, permission, ok := featurePermissionForRequest(http.MethodGet, path)
		if !ok || appID != authorization.AppInsights || permission != "insights:financial:view" {
			t.Fatalf("register mapping for %s = %s:%s,%t, want insights:insights:financial:view,true", path, appID, permission, ok)
		}
	}
}

func TestERPFeatureRoutesUseCanonicalPermissions(t *testing.T) {
	tests := []struct {
		name       string
		method     string
		path       string
		permission string
	}{
		{name: "settings view", method: http.MethodGet, path: "/erp/settings/v1/settings", permission: "erp:settings:view"},
		{name: "settings manage", method: http.MethodPut, path: "/erp/settings/v1/settings", permission: "erp:settings:manage"},
		{name: "supplier view", method: http.MethodGet, path: "/erp/supplier/v1/suppliers", permission: "erp:suppliers:view"},
		{name: "supplier create", method: http.MethodPost, path: "/erp/supplier/v1/suppliers", permission: "erp:suppliers:create"},
		{name: "supplier edit", method: http.MethodPut, path: "/erp/supplier/v1/suppliers/7", permission: "erp:suppliers:edit"},
		{name: "supplier delete", method: http.MethodDelete, path: "/erp/supplier/v1/suppliers/7", permission: "erp:suppliers:edit"},
		{name: "variant view", method: http.MethodGet, path: "/erp/variant/v1/variants", permission: "erp:products:view"},
		{name: "variant create", method: http.MethodPost, path: "/erp/variant/v1/variants", permission: "erp:products:create"},
		{name: "recipe view", method: http.MethodGet, path: "/erp/recipe/v1/recipes/12", permission: "erp:products:view"},
		{name: "recipe save", method: http.MethodPut, path: "/erp/recipe/v1/recipes/12", permission: "erp:products:edit"},
		{name: "category view", method: http.MethodGet, path: "/erp/category/v1/categories", permission: "erp:products:view"},
		{name: "category create", method: http.MethodPost, path: "/erp/category/v1/categories", permission: "erp:products:create"},
		{name: "category edit", method: http.MethodPut, path: "/erp/category/v1/categories/7", permission: "erp:products:edit"},
		{name: "category delete", method: http.MethodDelete, path: "/erp/category/v1/categories/7", permission: "erp:products:delete"},
		{name: "brand view", method: http.MethodGet, path: "/erp/brand/v1/brands", permission: "erp:products:view"},
		{name: "brand create", method: http.MethodPost, path: "/erp/brand/v1/brands", permission: "erp:products:create"},
		{name: "brand edit", method: http.MethodPut, path: "/erp/brand/v1/brands/7", permission: "erp:products:edit"},
		{name: "brand delete", method: http.MethodDelete, path: "/erp/brand/v1/brands/7", permission: "erp:products:delete"},
		{name: "stock take create", method: http.MethodPost, path: "/erp/stock-take/v1/stock-takes", permission: "erp:inventory:adjust"},
		{name: "stock take complete", method: http.MethodPut, path: "/erp/stock-take/v1/stock-takes/7", permission: "erp:inventory:approve"},
		{name: "stock transfer receive", method: http.MethodPatch, path: "/erp/stock-transfer/v1/stock-transfers/7/status", permission: "erp:inventory:transfer"},
	}

	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			appID, permission, ok := featurePermissionForRequest(tt.method, tt.path)
			if !ok || appID != "erp" || permission != tt.permission {
				t.Fatalf("mapping = %s:%s,%t, want erp:%s,true", appID, permission, ok, tt.permission)
			}
		})
	}
}

func TestOwnClockInPINRouteIsSelfServiceExempt(t *testing.T) {
	if appID, permission, ok := featurePermissionForRequest(http.MethodPut, "/hr/employees/me/pin"); ok {
		t.Fatalf("own clock-in PIN route mapped to %q:%q", appID, permission)
	}
	// Only the caller's own PIN is exempt; other employee writes stay gated.
	for _, path := range []string{"/hr/employees/7/pin", "/hr/employees/me"} {
		if _, permission, ok := featurePermissionForRequest(http.MethodPut, path); !ok || permission != "hr:employees:manage" {
			t.Fatalf("PUT %s mapped to %q,%t, want hr:employees:manage", path, permission, ok)
		}
	}
}

func TestHRBreakRoutesAreSelfServiceExempt(t *testing.T) {
	cases := []struct {
		method string
		path   string
	}{
		{http.MethodGet, "/hr/shifts/breaks"},
		{http.MethodPost, "/hr/shifts/breaks"},
		{http.MethodPost, "/hr/shifts/breaks/12/end"},
	}
	for _, tc := range cases {
		if appID, permission, ok := featurePermissionForRequest(tc.method, tc.path); ok {
			t.Fatalf("%s %s mapped to %q:%q, want self-service exemption", tc.method, tc.path, appID, permission)
		}
	}
}

func TestAttendanceClockInRoutesAreSelfServiceExempt(t *testing.T) {
	for _, path := range []string{
		"/hr/attendance/clock-in",
		"/hr/attendance/v1/attendance/clock-in",
	} {
		t.Run(path, func(t *testing.T) {
			if appID, permission, ok := featurePermissionForRequest(http.MethodPost, path); ok {
				t.Fatalf("self-service attendance route %q mapped to %q:%q", path, appID, permission)
			}
		})
	}
}

func TestAttendanceClockOutRoutesAreSelfServiceExempt(t *testing.T) {
	for _, path := range []string{
		"/hr/attendance/clock-out",
		"/hr/attendance/v1/attendance/clock-out",
	} {
		t.Run(path, func(t *testing.T) {
			if appID, permission, ok := featurePermissionForRequest(http.MethodPost, path); ok {
				t.Fatalf("self-service attendance route %q mapped to %q:%q", path, appID, permission)
			}
		})
	}
}

func TestAISurfaceRoutesUseTheHubDashboardPermission(t *testing.T) {
	for _, route := range []struct{ method, path string }{
		{http.MethodGet, "/caret/tools"},
		{http.MethodPost, "/caret/tools/decision"},
		{http.MethodGet, "/ai/status"},
		{http.MethodPost, "/ai/generate-text-stream"},
		{http.MethodPost, "/hub/caret/v1/tools"},
		{http.MethodGet, "/hub/ai/v1/usage"},
		{http.MethodPut, "/hub/ai/v1/quota-settings"},
	} {
		t.Run(route.method+" "+route.path, func(t *testing.T) {
			appID, permission, ok := featurePermissionForRequest(route.method, route.path)
			if !ok || appID != authorization.AppHub || permission != "hub:dashboard:view" {
				t.Fatalf("mapping = %s:%s,%t, want hub:hub:dashboard:view,true", appID, permission, ok)
			}
		})
	}
}

// An AI sub-path with no matrix row must still reach the middleware's
// permission check. Falling through to the unmapped catch-all is what let any
// authenticated tenant member invoke the tool-decision write path.
func TestUnmappedAISurfaceSubPathsStillRequireAuthorization(t *testing.T) {

	member := &authPkg.AuthUser{
		UserID:     7,
		BusinessID: 9,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: 9,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:     authorization.AppPOS,
				Licensed:  true,
				HasAccess: true,
			}},
		},
	}

	for _, route := range []struct{ method, path string }{
		{http.MethodGet, "/caret"},
		{http.MethodPost, "/caret/tools/decision"},
		{http.MethodPost, "/caret/tools/decision/approve-all"},
		{http.MethodDelete, "/caret/internal/exec"},
		{http.MethodGet, "/ai"},
		{http.MethodPost, "/ai/anything"},
		{http.MethodPost, "/hub/caret/v1/unknown"},
		{http.MethodGet, "/hub/ai/v1/unknown"},
	} {
		t.Run(route.method+" "+route.path, func(t *testing.T) {
			appID, permission, ok := featurePermissionForRequest(route.method, route.path)
			if !ok {
				t.Fatalf("%q reached the unmapped catch-all, so the middleware skips authorization", route.path)
			}
			if hasFeaturePermission(member, appID, permission) {
				t.Fatalf("%q authorized a tenant member holding no hub permission", route.path)
			}
		})
	}
}

func TestAISurfaceRoutesAllowAMemberWithTheHubDashboardPermission(t *testing.T) {

	member := &authPkg.AuthUser{
		UserID:     7,
		BusinessID: 9,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID:      9,
			DashPermissions: []string{"hub:dashboard:view"},
		},
	}

	for _, path := range []string{"/caret/tools/decision", "/ai/generate-text-stream", "/hub/ai/v1/usage"} {
		t.Run(path, func(t *testing.T) {
			appID, permission, ok := featurePermissionForRequest(http.MethodPost, path)
			if !ok || !hasFeaturePermission(member, appID, permission) {
				t.Fatalf("%q denied a member holding hub:dashboard:view", path)
			}
		})
	}
}

func TestAISurfaceMatcherDoesNotClaimNeighbouringPrefixes(t *testing.T) {
	for _, path := range []string{"/aircraft/v1/parts", "/cares/v1/intake", "/hub/air/v1/usage", "/a"} {
		if appID, permission, ok := featurePermissionForRequest(http.MethodGet, path); ok {
			t.Fatalf("%q was claimed by the AI namespace as %s:%s", path, appID, permission)
		}
	}
}

func TestHRPeopleRoutesRequireManagementPermissions(t *testing.T) {
	tests := []struct {
		name       string
		method     string
		path       string
		permission string
	}{
		{name: "reviews list", method: http.MethodGet, path: "/hr/review/v1/reviews", permission: "hr:employees:sensitive_view"},
		{name: "reviews create", method: http.MethodPost, path: "/hr/review/v1/reviews", permission: "hr:employees:manage"},
		{name: "one-on-ones list", method: http.MethodGet, path: "/hr/one_on_one/v1/one-on-ones", permission: "hr:employees:manage"},
		{name: "one-on-ones create", method: http.MethodPost, path: "/hr/one_on_one/v1/one-on-ones", permission: "hr:employees:manage"},
		{name: "courses list", method: http.MethodGet, path: "/hr/training/v1/courses", permission: "hr:employees:view"},
		{name: "courses create", method: http.MethodPost, path: "/hr/training/v1/courses", permission: "hr:employees:manage"},
		{name: "benefit plans list", method: http.MethodGet, path: "/hr/benefit/v1/benefits", permission: "hr:employees:view"},
		{name: "benefit plan create", method: http.MethodPost, path: "/hr/benefit/v1/benefits", permission: "hr:employees:manage"},
		{name: "dashboard layout update", method: http.MethodPut, path: "/hr/dashboard/v1/dashboard/widgets", permission: "hr:employees:manage"},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			appID, permission, ok := featurePermissionForRequest(tt.method, tt.path)
			if !ok || appID != "hr" || permission != tt.permission {
				t.Fatalf("mapping = %s:%s,%t, want hr:%s,true", appID, permission, ok, tt.permission)
			}
		})
	}
}

func TestHRSelfServiceRoutesStayUnmapped(t *testing.T) {
	for _, tt := range []struct{ method, path string }{
		{http.MethodGet, "/hr/benefit/v1/benefits/enrollments/mine"},
		{http.MethodPost, "/hr/benefit/v1/benefits/enrollments"},
		{http.MethodGet, "/hr/dashboard/v1/dashboard"},
	} {
		t.Run(tt.method+" "+tt.path, func(t *testing.T) {
			if appID, permission, ok := featurePermissionForRequest(tt.method, tt.path); ok {
				t.Fatalf("self-service route mapped to %s:%s", appID, permission)
			}
		})
	}
}

func TestCrossAppFinanceCustomerReadAccess(t *testing.T) {
	financeUser := &authPkg.AuthUser{
		UserID:     35,
		BusinessID: 10,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppFinance,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"finance:invoices:view"},
			}},
		},
	}

	if !hasCrossAppReadAccess(http.MethodGet, "/crm/customer/v1/customers", financeUser) {
		t.Fatal("expected finance invoice viewer to have read-only access to CRM customer list")
	}
	for _, denied := range []struct{ method, path string }{
		{http.MethodPost, "/crm/customer/v1/customers"},
		{http.MethodDelete, "/crm/customer/v1/customers/1"},
		{http.MethodGet, "/crm/customers/export"},
	} {
		if hasCrossAppReadAccess(denied.method, denied.path, financeUser) {
			t.Fatalf("unexpected cross-app access for %s %s", denied.method, denied.path)
		}
	}
}

func TestCrossAppMenuTablesReadAccess(t *testing.T) {
	menuViewer := &authPkg.AuthUser{
		UserID:     36,
		BusinessID: 10,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppMenu,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"menu:menus:view"},
			}},
		},
	}

	if !hasCrossAppReadAccess(http.MethodGet, "/pos/table/v1/tables", menuViewer) {
		t.Fatal("expected menu viewer to have read-only access to POS table list for QR codes")
	}
	for _, denied := range []struct{ method, path string }{
		{http.MethodPost, "/pos/table/v1/tables"},
		{http.MethodPut, "/pos/table/v1/tables/1"},
		{http.MethodPatch, "/pos/table/v1/tables/1/status"},
		{http.MethodDelete, "/pos/table/v1/tables/1"},
		{http.MethodGet, "/pos/orders/v1/orders"},
	} {
		if hasCrossAppReadAccess(denied.method, denied.path, menuViewer) {
			t.Fatalf("unexpected cross-app access for %s %s", denied.method, denied.path)
		}
	}

	menuWithoutView := &authPkg.AuthUser{
		UserID:     37,
		BusinessID: 10,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppMenu,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"menu:analytics:view"},
			}},
		},
	}
	if hasCrossAppReadAccess(http.MethodGet, "/pos/table/v1/tables", menuWithoutView) {
		t.Fatal("expected menu user without menu:menus:view to be denied POS table list")
	}

	unrelatedUser := &authPkg.AuthUser{
		UserID:     38,
		BusinessID: 10,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppFinance,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"finance:invoices:view"},
			}},
		},
	}
	if hasCrossAppReadAccess(http.MethodGet, "/pos/table/v1/tables", unrelatedUser) {
		t.Fatal("expected non-Menu user without POS access to be denied POS table list")
	}
}

func TestFlowFeaturePermission_AttachmentsRequireTaskEdit(t *testing.T) {
	perm, ok := flowFeaturePermission(http.MethodPost, "/flow/task/v2/tasks/attachments")
	if !ok || perm != "flow:tasks:edit" {
		t.Fatalf("POST /flow/task/v2/tasks/attachments permission = %q (%t), want flow:tasks:edit", perm, ok)
	}
	createPerm, createOK := flowFeaturePermission(http.MethodPost, "/flow/task/v2/tasks")
	if !createOK || createPerm != "flow:tasks:create" {
		t.Fatalf("POST /flow/task/v2/tasks permission = %q (%t), want flow:tasks:create", createPerm, createOK)
	}
}

// Some routes open for more than one permission. The extra ones reach only the
// methods they are meant for.
func TestAlternateFeaturePermissions(t *testing.T) {
	stock := []string{"erp:inventory:view", "erp:inventory:transfer"}
	drafts := []string{"recruit:jobs:create"}
	for _, tc := range []struct {
		method, path string
		want         []string
	}{
		{"GET", "/erp/warehouse/v1/warehouses", stock},
		{"POST", "/erp/warehouse/v1/warehouses", nil},
		{"PUT", "/erp/warehouse/v1/warehouses/3", nil},
		{"DELETE", "/erp/warehouse/v1/warehouses/3", nil},
		{"POST", "/recruit/careers", drafts},
		{"PUT", "/recruit/careers/", drafts},
		{"DELETE", "/recruit/careers", nil},
		{"PUT", "/recruit/customization", nil},
		{"GET", "/finance/tax/v1/tax", nil},
	} {
		if got := alternateFeaturePermissions(tc.method, tc.path); !slices.Equal(got, tc.want) {
			t.Errorf("%s %s = %v, want %v", tc.method, tc.path, got, tc.want)
		}
	}
}
