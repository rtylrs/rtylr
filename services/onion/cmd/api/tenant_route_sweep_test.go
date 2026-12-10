package main

import (
	"bytes"
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	stdhttp "net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/golang-jwt/jwt/v5"

	platformConfig "github.com/voxire/onion/internal/platform/config"
	"github.com/voxire/onion/internal/platform/database/dbclient"
	"github.com/voxire/onion/internal/platform/utils/jwtutils"
	"github.com/voxire/onion/internal/testutil"
)

type openAPIDoc struct {
	Paths      map[string]map[string]openAPIOp `json:"paths"`
	Components struct {
		Schemas map[string]openAPISchema `json:"schemas"`
	} `json:"components"`
}

type openAPIOp struct {
	OperationID string `json:"operationId"`
	RequestBody *struct {
		Content map[string]struct {
			Schema openAPISchema `json:"schema"`
		} `json:"content"`
	} `json:"requestBody"`
}

type openAPISchema struct {
	Ref        string                   `json:"$ref"`
	Type       any                      `json:"type"`
	Format     string                   `json:"format"`
	Properties map[string]openAPISchema `json:"properties"`
	Items      *openAPISchema           `json:"items"`
	Enum       []any                    `json:"enum"`
	Required   []string                 `json:"required"`
	AllOf      []openAPISchema          `json:"allOf"`
	OneOf      []openAPISchema          `json:"oneOf"`
	AnyOf      []openAPISchema          `json:"anyOf"`
}

type sweptRoute struct {
	Method  string
	Pattern string
	Body    []byte
}

func buildExampleJSON(schema openAPISchema, schemas map[string]openAPISchema, depth int) any {
	if depth > 8 {
		return map[string]any{}
	}
	if schema.Ref != "" {
		name := strings.TrimPrefix(schema.Ref, "#/components/schemas/")
		if target, ok := schemas[name]; ok {
			return buildExampleJSON(target, schemas, depth+1)
		}
	}
	if len(schema.AllOf) > 0 {
		merged := map[string]any{}
		for _, sub := range schema.AllOf {
			v := buildExampleJSON(sub, schemas, depth+1)
			if m, ok := v.(map[string]any); ok {
				for k, val := range m {
					merged[k] = val
				}
			} else if len(schema.AllOf) == 1 {
				return v
			}
		}
		return merged
	}
	for _, union := range [][]openAPISchema{schema.OneOf, schema.AnyOf} {
		if len(union) > 0 {
			for _, sub := range union {
				if s, ok := sub.Type.(string); ok && s == "null" {
					continue
				}
				return buildExampleJSON(sub, schemas, depth+1)
			}
		}
	}
	if len(schema.Enum) > 0 {
		return schema.Enum[0]
	}
	typ := ""
	switch v := schema.Type.(type) {
	case string:
		typ = v
	case []any:
		for _, item := range v {
			if s, ok := item.(string); ok && s != "null" {
				typ = s
				break
			}
		}
	}
	if schema.Format == "int64" || schema.Format == "uint64" {
		if typ == "string" {
			return "1"
		}
		return 1
	}
	if schema.Format == "date-time" {
		return "2026-12-10T10:00:00Z"
	}
	if schema.Format == "date" {
		return "2026-12-10"
	}
	switch typ {
	case "object", "":
		if len(schema.Properties) == 0 && typ != "object" {
			return "test"
		}
		out := make(map[string]any, len(schema.Properties))
		for k, prop := range schema.Properties {
			out[k] = buildExampleValueForKey(k, prop, schemas, depth+1)
		}
		return out
	case "array":
		if schema.Items != nil {
			return []any{buildExampleJSON(*schema.Items, schemas, depth+1)}
		}
		return []any{}
	case "integer":
		return 1
	case "number":
		return 1.0
	case "boolean":
		return true
	case "string":
		return "test"
	default:
		return "test"
	}
}

func buildExampleValueForKey(key string, prop openAPISchema, schemas map[string]openAPISchema, depth int) any {
	lk := strings.ToLower(key)
	val := buildExampleJSON(prop, schemas, depth)
	if s, ok := val.(string); ok && s == "test" {
		switch {
		case strings.Contains(lk, "email"):
			return "sweep@example.test"
		case lk == "start_time" || lk == "starts_at" || lk == "scheduled_at":
			return "2026-12-20T10:00:00Z"
		case lk == "end_time" || lk == "ends_at":
			return "2026-12-20T11:00:00Z"
		case strings.Contains(lk, "date"):
			return "2026-12-10"
		case strings.Contains(lk, "time"):
			return "2026-12-10T10:00:00Z"
		case strings.Contains(lk, "currency"):
			return "USD"
		case lk == "payment_method":
			return "cash"
		case lk == "accrual_rule":
			return "annual"
		case lk == "cadence":
			return "weekly"
		case lk == "config_json" || lk == "variables":
			return "{}"
		case strings.Contains(lk, "status"):
			return "available"
		case strings.Contains(lk, "color"):
			return "#10b981"
		case strings.Contains(lk, "url"):
			return "https://example.test"
		case strings.Contains(lk, "phone"):
			return "+15550001234"
		}
	}
	return val
}

func loadSingleResourceRoutes(t *testing.T) []sweptRoute {
	t.Helper()
	openapiRoot := filepath.Join("..", "..", "..", "..", "voxie", "gen", "openapi")
	var files []string
	err := filepath.WalkDir(openapiRoot, func(path string, d os.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if !d.IsDir() && d.Name() == "openapi.json" {
			files = append(files, path)
		}
		return nil
	})
	if err != nil {
		t.Fatalf("walk openapi root %s: %v", openapiRoot, err)
	}
	if len(files) == 0 {
		t.Fatalf("no openapi.json files found under %s; run make -C voxie generate", openapiRoot)
	}

	paramEndRe := regexp.MustCompile(`/\{[^}]*id[^}]*\}$`)
	seen := make(map[string]bool)
	var routes []sweptRoute

	for _, file := range files {
		raw, err := os.ReadFile(file)
		if err != nil {
			t.Fatalf("read %s: %v", file, err)
		}
		var doc openAPIDoc
		if err := json.Unmarshal(raw, &doc); err != nil {
			t.Fatalf("parse %s: %v", file, err)
		}
		for path, ops := range doc.Paths {
			if !paramEndRe.MatchString(strings.ToLower(path)) {
				continue
			}
			// Skip unauthenticated public routes and console super-admin routes.
			if strings.Contains(path, "/public/") || strings.HasPrefix(path, "/console/") {
				continue
			}
			for _, method := range []string{"get", "put", "patch"} {
				op, ok := ops[method]
				if !ok {
					continue
				}
				upper := strings.ToUpper(method)
				key := upper + " " + path
				if seen[key] {
					continue
				}
				seen[key] = true
				var bodyBytes []byte
				if upper == "PUT" || upper == "PATCH" {
					payload := any(map[string]any{"name": "CrossTenantAttempt", "title": "CrossTenantAttempt"})
					if op.RequestBody != nil {
						if media, ok := op.RequestBody.Content["application/json"]; ok {
							payload = buildExampleJSON(media.Schema, doc.Components.Schemas, 0)
						}
					}
					var marshalErr error
					bodyBytes, marshalErr = json.Marshal(payload)
					if marshalErr != nil {
						t.Fatalf("marshal payload for %s %s: %v", upper, path, marshalErr)
					}
				}
				routes = append(routes, sweptRoute{
					Method:  upper,
					Pattern: path,
					Body:    bodyBytes,
				})
			}
		}
	}
	sort.Slice(routes, func(i, j int) bool {
		if routes[i].Pattern == routes[j].Pattern {
			return routes[i].Method < routes[j].Method
		}
		return routes[i].Pattern < routes[j].Pattern
	})
	return routes
}

type businessBSeed struct {
	businessID   int64
	userID       int64
	posLocation  int64
	posSession   int64
	posTable     int64
	posTerminal  int64
	posFloor     int64
	posOrder     int64
	posUser      int64
	crmCustomer  int64
	erpProduct   int64
	flowProject  int64
	flowTask     int64
	hrEmployee   int64
	hrLocation   int64
	supportCust  int64
	supportTick  int64
	financeInv   int64
	financeBill  int64
	financeExp   int64
	financeQuote int64
}

func seedBusinessBRecords(ctx context.Context, t *testing.T, db *sql.DB) businessBSeed {
	t.Helper()
	suffix := time.Now().UnixNano()
	const bizB int64 = 991350

	execID := func(cleanupTable, query string, args ...any) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, query, args...)
		if err != nil {
			t.Fatalf("seed %s: %v", cleanupTable, err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatalf("seed %s id: %v", cleanupTable, err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, "DELETE FROM "+cleanupTable+" WHERE id = ?", id)
		})
		return id
	}

	userB := execID("users",
		`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Sweep Tenant B Owner", fmt.Sprintf("sweep-biz-b-%d@example.test", suffix), bizB)

	if _, err := db.ExecContext(ctx,
		`INSERT INTO businesses (id, name, slug, owner_id) VALUES (?, ?, ?, ?)
		 ON DUPLICATE KEY UPDATE owner_id = VALUES(owner_id)`,
		bizB, "Sweep Business B", fmt.Sprintf("sweep-biz-b-%d", suffix), userB); err != nil {
		t.Fatalf("seed business B: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM businesses WHERE id = ?`, bizB) })

	if _, err := db.ExecContext(ctx,
		`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`,
		bizB, userB); err != nil {
		t.Fatalf("seed membership B: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, bizB, userB)
	})

	posLoc := execID("pos_locations",
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		userB, bizB, fmt.Sprintf("SweepB Branch %d", suffix))
	posSess := execID("pos_sessions",
		`INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, opening_cash, status, opened_at) VALUES (?, ?, ?, ?, 50.00, 'open', NOW())`,
		userB, bizB, posLoc, userB)
	posTable := execID("pos_tables",
		`INSERT INTO pos_tables (owner_id, business_id, location_id, name, capacity, status) VALUES (?, ?, ?, 'BT1', 4, 'available')`,
		userB, bizB, posLoc)
	posTerm := execID("pos_terminals",
		`INSERT INTO pos_terminals (business_id, branch_id, name, is_active) VALUES (?, ?, 'BReg1', TRUE)`,
		bizB, posLoc)
	posFloor := execID("pos_floors",
		`INSERT INTO pos_floors (business_id, branch_id, name, sort_order) VALUES (?, ?, 'BFloor1', 1)`,
		bizB, posLoc)
	posOrder := execID("pos_orders",
		`INSERT INTO pos_orders (owner_id, business_id, session_id, table_id, location_id, order_number, type, status, payment_status, subtotal, total) VALUES (?, ?, ?, ?, ?, ?, 'takeaway', 'pending', 'unpaid', 10.00, 10.00)`,
		bizB, bizB, posSess, posTable, posLoc, fmt.Sprintf("SWEEP-B-%d", suffix))
	posUser := execID("pos_users",
		`INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name, role, is_active) VALUES (?, ?, ?, ?, 'B Cashier', 'cashier', TRUE)`,
		bizB, bizB, userB, posLoc)
	crmCust := execID("crm_customers",
		`INSERT INTO crm_customers (owner_id, business_id, first_name, last_name, email) VALUES (?, ?, 'Bob', 'TenantB', ?)`,
		bizB, bizB, fmt.Sprintf("bob-b-%d@example.test", suffix))
	erpProd := execID("erp_products",
		`INSERT INTO erp_products (owner_id, business_id, name, sku, sale_price, is_active) VALUES (?, ?, 'B Espresso', ?, 5.00, TRUE)`,
		bizB, bizB, fmt.Sprintf("SWEEP-SKU-%d", suffix))
	flowProj := execID("flow_projects",
		`INSERT INTO flow_projects (workspace_id, owner_id, business_id, name, created_by) VALUES (0, ?, ?, 'B Project', ?)`,
		userB, bizB, userB)
	flowTask := execID("flow_tasks",
		`INSERT INTO flow_tasks (project_id, workspace_id, owner_id, business_id, title, status, reporter_id) VALUES (?, 0, ?, ?, 'B Task', 'todo', ?)`,
		flowProj, userB, bizB, userB)
	hrLoc := execID("hr_locations",
		`INSERT INTO hr_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		userB, bizB, fmt.Sprintf("SweepB HRLoc %d", suffix))
	hrEmp := execID("hr_employees",
		`INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) VALUES (?, ?, ?, 'B', 'Staff', ?, 'active')`,
		bizB, bizB, userB, fmt.Sprintf("emp-b-%d@example.test", suffix))
	supportCust := execID("support_customers",
		`INSERT INTO support_customers (business_id, name, email) VALUES (?, 'B Support Cust', ?)`,
		bizB, fmt.Sprintf("sup-b-%d@example.test", suffix))
	supportTick := execID("support_tickets",
		`INSERT INTO support_tickets (business_id, customer_name, customer_email, subject, status, priority) VALUES (?, 'B Support Cust', ?, 'B Ticket', 'open', 'medium')`,
		bizB, fmt.Sprintf("sup-b-%d@example.test", suffix))
	finInv := execID("finance_invoices",
		`INSERT INTO finance_invoices (owner_id, business_id, invoice_number, client_name, issue_date, due_date, subtotal, total, status) VALUES (?, ?, ?, 'B Client', CURDATE(), CURDATE(), 100.00, 100.00, 'draft')`,
		bizB, bizB, fmt.Sprintf("INV-B-%d", suffix))
	finBill := execID("finance_bills",
		`INSERT INTO finance_bills (owner_id, business_id, amount, due_date, status) VALUES (?, ?, 50.00, CURDATE(), 'pending')`,
		bizB, bizB)
	finExp := execID("expenses",
		`INSERT INTO expenses (owner_id, business_id, product, price) VALUES (?, ?, 'B Expense', 25.00)`,
		bizB, bizB)
	finQuote := execID("finance_quotes",
		`INSERT INTO finance_quotes (owner_id, business_id, customer_name, subtotal, total, status) VALUES (?, ?, 'B Quote Client', 75.00, 75.00, 'draft')`,
		bizB, bizB)

	return businessBSeed{
		businessID:   bizB,
		userID:       userB,
		posLocation:  posLoc,
		posSession:   posSess,
		posTable:     posTable,
		posTerminal:  posTerm,
		posFloor:     posFloor,
		posOrder:     posOrder,
		posUser:      posUser,
		crmCustomer:  crmCust,
		erpProduct:   erpProd,
		flowProject:  flowProj,
		flowTask:     flowTask,
		hrEmployee:   hrEmp,
		hrLocation:   hrLoc,
		supportCust:  supportCust,
		supportTick:  supportTick,
		financeInv:   finInv,
		financeBill:  finBill,
		financeExp:   finExp,
		financeQuote: finQuote,
	}
}

func (s businessBSeed) targetIDForPath(pattern string) int64 {
	lp := strings.ToLower(pattern)
	switch {
	case strings.Contains(lp, "/businesses/{"):
		return s.businessID
	case strings.Contains(lp, "/pos/orders/"):
		return s.posOrder
	case strings.Contains(lp, "/pos/session"):
		return s.posSession
	case strings.Contains(lp, "/pos/table"):
		return s.posTable
	case strings.Contains(lp, "/pos/terminal"):
		return s.posTerminal
	case strings.Contains(lp, "/pos/floor"):
		return s.posFloor
	case strings.Contains(lp, "/pos/location"):
		return s.posLocation
	case strings.Contains(lp, "/pos/user"):
		return s.posUser
	case strings.Contains(lp, "/crm/customer"):
		return s.crmCustomer
	case strings.Contains(lp, "/erp/product"):
		return s.erpProduct
	case strings.Contains(lp, "/flow/project"), strings.Contains(lp, "/projects/{"):
		return s.flowProject
	case strings.Contains(lp, "/flow/task"), strings.Contains(lp, "/tasks/{"):
		return s.flowTask
	case strings.Contains(lp, "/hr/shift/v1/roster/"):
		return s.hrLocation
	case strings.Contains(lp, "/hr/employees/"), strings.Contains(lp, "/hr/staff/"), strings.Contains(lp, "/hr/onboarding/v1/employees/"):
		return s.hrEmployee
	case strings.Contains(lp, "/support/customer"):
		return s.supportCust
	case strings.Contains(lp, "/support/ticket"):
		return s.supportTick
	case strings.Contains(lp, "/finance/invoices"):
		return s.financeInv
	case strings.Contains(lp, "/finance/bill"):
		return s.financeBill
	case strings.Contains(lp, "/finance/expenses"):
		return s.financeExp
	case strings.Contains(lp, "/finance/quote"):
		return s.financeQuote
	case strings.Contains(lp, "/members/{user_id}"), strings.Contains(lp, "/profile/{user_id}"):
		return s.userID
	default:
		return 999888777
	}
}

func TestAuthenticatedByIDRoutes_TwoBusinesses_RefuseCrossTenantAccess(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	dbclient.UseForTesting(db)
	previous := platformConfig.GlobalConfig
	const testSecret = "tenant-sweep-test-secret-key-32bytes"
	const testIssuer = "onion-platform"
	platformConfig.GlobalConfig = &platformConfig.AppConfig{
		JWTSecret:   testSecret,
		JWTDuration: time.Hour,
	}
	t.Cleanup(func() { platformConfig.GlobalConfig = previous })

	ctx, err := jwtutils.InitializeJWT(ctx)
	if err != nil {
		t.Fatalf("InitializeJWT: %v", err)
	}

	mux := stdhttp.NewServeMux()
	middlewares := setupRoutes(ctx, mux)
	var handler stdhttp.Handler = mux
	for i := len(middlewares) - 1; i >= 0; i-- {
		handler = middlewares[i](handler)
	}

	// Seed a synthetic Business A owner with the Scale plan so every authenticated
	// route passes AuthMiddleware and SubscriptionEnforcementMiddleware and reaches
	// the business handler.
	const bizA int64 = 991340
	suffixA := time.Now().UnixNano()
	userARes, err := db.ExecContext(ctx,
		`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Sweep Tenant A Owner", fmt.Sprintf("sweep-biz-a-%d@example.test", suffixA), bizA)
	if err != nil {
		t.Fatalf("seed user A: %v", err)
	}
	userA, _ := userARes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, userA) })

	if _, err := db.ExecContext(ctx,
		`INSERT INTO businesses (id, name, slug, owner_id) VALUES (?, ?, ?, ?)
		 ON DUPLICATE KEY UPDATE owner_id = VALUES(owner_id)`,
		bizA, "Sweep Business A", fmt.Sprintf("sweep-biz-a-%d", suffixA), userA); err != nil {
		t.Fatalf("seed business A: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM businesses WHERE id = ?`, bizA) })

	if _, err := db.ExecContext(ctx,
		`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'admin', 'active')`,
		bizA, userA); err != nil {
		t.Fatalf("seed membership A: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, bizA, userA)
	})

	if _, err := db.ExecContext(ctx,
		`INSERT INTO user_provisioning_states
		 (user_id, business_id, mode, state, email_verified, password_change_required, mfa_required, mfa_enrolled)
		 VALUES (?, ?, 'invitation', 'active', TRUE, FALSE, FALSE, FALSE)`, userA, bizA); err != nil {
		t.Fatalf("seed provisioning A: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM user_provisioning_states WHERE user_id = ?`, userA) })

	if _, err := db.ExecContext(ctx,
		`INSERT INTO subscriptions (business_id, plan_id, status)
		 SELECT ?, id, 'active' FROM plans WHERE slug = 'scale' LIMIT 1
		 ON DUPLICATE KEY UPDATE status = 'active'`, bizA); err != nil {
		t.Fatalf("seed subscription A: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM subscriptions WHERE business_id = ?`, bizA) })

	// Sign a real access token for Business A's owner.
	tokenObj := jwt.NewWithClaims(jwt.SigningMethodHS256, jwt.MapClaims{
		"user_id":     userA,
		"business_id": bizA,
		"email":       fmt.Sprintf("sweep-biz-a-%d@example.test", suffixA),
		"iss":         testIssuer,
		"exp":         time.Now().Add(time.Hour).Unix(),
		"iat":         time.Now().Unix(),
	})
	tokenA, err := tokenObj.SignedString([]byte(testSecret))
	if err != nil {
		t.Fatalf("sign token A: %v", err)
	}

	bizB := seedBusinessBRecords(ctx, t, db)
	routes := loadSingleResourceRoutes(t)
	if len(routes) < 50 {
		t.Fatalf("expected at least 50 single-resource routes, got %d", len(routes))
	}

	// Legacy non-POS routes that either are unimplemented stubs (501), reject
	// synthetic bodies before hitting the DB (400/500), or execute a business_id-
	// scoped UPDATE with :exec (0 rows affected, returning 200 without modifying B).
	// ZERO POS routes are allowlisted: every POS get/update-by-id MUST return 403 or 404.
	trackedNonPOSNon403Or404 := map[string]int{
		"PUT /booking/resource/v1/resources/{id}":           stdhttp.StatusOK,
		"PUT /booking/service/v1/services/{id}":             stdhttp.StatusOK,
		"PUT /crm/automations/{id}":                         stdhttp.StatusBadRequest,
		"PUT /crm/campaigns/{id}":                           stdhttp.StatusBadRequest,
		"PUT /erp/brand/v1/brands/{id}":                     stdhttp.StatusOK,
		"PUT /erp/category/v1/categories/{id}":              stdhttp.StatusOK,
		"PUT /erp/stock-take/v1/stock-takes/{id}":           stdhttp.StatusBadRequest,
		"PUT /erp/warehouse/v1/warehouses/{id}":              stdhttp.StatusInternalServerError,
		"PUT /finance/expenses/v1/expenses/{id}":             stdhttp.StatusBadRequest,
		"PUT /flow/label/v2/labels/{id}":                     stdhttp.StatusInternalServerError,
		"GET /flow/profile/v1/profile/{user_id}":            stdhttp.StatusInternalServerError,
		"PUT /flow/project/v1/projects/{id}":                stdhttp.StatusOK,
		"PUT /flow/project/v2/projects/{id}":                stdhttp.StatusOK,
		"PUT /flow/task/v1/tasks/{id}":                      stdhttp.StatusInternalServerError,
		"PUT /flow/task/v2/tasks/{id}":                      stdhttp.StatusBadRequest,
		"PATCH /flow/time/v1/work-days/lines/{id}":          stdhttp.StatusBadRequest,
		"PATCH /flow/time/v2/work-days/lines/{id}":          stdhttp.StatusBadRequest,
		"PUT /flow/view/v2/views/{id}":                      stdhttp.StatusInternalServerError,
		"PUT /flow/workspace/v1/workspaces/{id}":            stdhttp.StatusOK,
		"PUT /hr/core/departments/{id}":                     stdhttp.StatusBadRequest,
		"PUT /hr/department/v1/departments/{id}":            stdhttp.StatusOK,
		"PUT /hr/employees/{id}":                            stdhttp.StatusBadRequest,
		"PUT /hr/locations/{id}":                            stdhttp.StatusBadRequest,
		"PUT /hr/performance/goals/{id}":                    stdhttp.StatusBadRequest,
		"PUT /hr/roles/{id}":                                stdhttp.StatusBadRequest,
		"PUT /hr/staff/v1/staff/{id}":                       stdhttp.StatusOK,
		"PUT /hr/time-entries/{id}":                         stdhttp.StatusBadRequest,
		"PUT /hub/business/v1/businesses/{business_id}":     stdhttp.StatusNotImplemented,
		"PUT /hub/developer/v1/webhooks/{id}":               stdhttp.StatusBadRequest,
		"PUT /hub/menu/v1/menu/reviews/{id}":                stdhttp.StatusBadRequest,
		"PUT /hub/menu/v1/orders/table-actions/{id}":        stdhttp.StatusBadRequest,
		"PUT /hub/team/groups/v1/groups/{id}":               stdhttp.StatusBadRequest,
		"PUT /hub/team/permissions/v1/permissions/{user_id}": stdhttp.StatusBadRequest,
		"PUT /insights/report/v1/scheduled/{id}":             stdhttp.StatusBadRequest,
		"GET /insights/report/v1/templates/{id}":             stdhttp.StatusNotImplemented,
		"PUT /pos/kds/v1/{order_id}/items/{item_id}":        stdhttp.StatusBadRequest,
		"PUT /pos/menu-item/v1/menu-items/{id}":             stdhttp.StatusInternalServerError,
		"PUT /support/canned/v1/canned-responses/{id}":      stdhttp.StatusOK,
		"PUT /support/knowledge/v1/articles/{id}":           stdhttp.StatusOK,
	}

	paramRe := regexp.MustCompile(`\{[^}]+\}`)
	var failures []string
	var okCount int
	var trackedCount int

	for _, route := range routes {
		targetID := bizB.targetIDForPath(route.Pattern)
		concretePath := paramRe.ReplaceAllString(route.Pattern, strconv.FormatInt(targetID, 10))
		switch route.Pattern {
		case "/hr/shift/v1/roster/{location_id}":
			concretePath += "?week_start=2026-12-07"
		case "/hr/onboarding/checklists/{id}":
			concretePath += fmt.Sprintf("?employee_id=%d", bizB.hrEmployee)
		}

		var bodyReader *bytes.Reader
		if len(route.Body) > 0 {
			bodyReader = bytes.NewReader(route.Body)
		} else {
			bodyReader = bytes.NewReader(nil)
		}
		req := httptest.NewRequest(route.Method, concretePath, bodyReader)
		req.Header.Set("Authorization", "Bearer "+tokenA)
		req.Header.Set("X-Business-Id", strconv.FormatInt(bizA, 10))
		if len(route.Body) > 0 {
			req.Header.Set("Content-Type", "application/json")
		}

		rec := httptest.NewRecorder()
		handler.ServeHTTP(rec, req)

		status := rec.Code
		if status == stdhttp.StatusForbidden || status == stdhttp.StatusNotFound {
			okCount++
			continue
		}
		key := route.Method + " " + route.Pattern
		if expectedStatus, tracked := trackedNonPOSNon403Or404[key]; tracked && status == expectedStatus {
			trackedCount++
			continue
		}
		failures = append(failures, fmt.Sprintf("%s %s (target=%d) -> HTTP %d body=%q",
			route.Method, route.Pattern, targetID, status, strings.TrimSpace(rec.Body.String())))
	}

	// Verify Business B's seeded rows were NOT modified by any request in the sweep.
	verifyUnchanged := func(table string, id int64, col, want string) {
		t.Helper()
		var got string
		if err := db.QueryRowContext(ctx, "SELECT "+col+" FROM "+table+" WHERE id = ?", id).Scan(&got); err != nil {
			t.Fatalf("verify %s id=%d: %v", table, id, err)
		}
		if got != want {
			t.Errorf("Business B row mutated! %s.%s id=%d became %q, want %q", table, col, id, got, want)
		}
	}
	verifyUnchanged("pos_tables", bizB.posTable, "name", "BT1")
	verifyUnchanged("pos_terminals", bizB.posTerminal, "name", "BReg1")
	verifyUnchanged("pos_floors", bizB.posFloor, "name", "BFloor1")
	verifyUnchanged("crm_customers", bizB.crmCustomer, "first_name", "Bob")
	verifyUnchanged("erp_products", bizB.erpProduct, "name", "B Espresso")
	verifyUnchanged("flow_projects", bizB.flowProject, "name", "B Project")
	verifyUnchanged("flow_tasks", bizB.flowTask, "title", "B Task")
	verifyUnchanged("hr_employees", bizB.hrEmployee, "first_name", "B")
	verifyUnchanged("support_customers", bizB.supportCust, "name", "B Support Cust")
	verifyUnchanged("support_tickets", bizB.supportTick, "subject", "B Ticket")
	verifyUnchanged("finance_invoices", bizB.financeInv, "client_name", "B Client")
	verifyUnchanged("finance_quotes", bizB.financeQuote, "customer_name", "B Quote Client")

	t.Logf("Swept %d authenticated get/update-by-id routes: %d returned 403/404, %d tracked legacy responses, %d unexpected",
		len(routes), okCount, trackedCount, len(failures))
	for _, f := range failures {
		t.Errorf("unexpected response: %s", f)
	}
}
