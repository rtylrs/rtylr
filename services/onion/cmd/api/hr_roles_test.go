package main

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	stdhttp "net/http"
	"net/http/httptest"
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

const (
	hrRolesBusiness      int64 = 991460
	hrRolesOtherBusiness int64 = 991461
	hrRolesSecret              = "hr-roles-test-secret-key-32-bytes"
)

// hrPerson is somebody signed in to one business.
type hrPerson struct {
	userID, businessID int64
	token              string
}

// hrRoutes is the whole API behind its real middleware, with people who hold
// the system roles as the database grants them.
type hrRoutes struct {
	t       *testing.T
	db      *sql.DB
	handler stdhttp.Handler
}

func newHRRoutes(t *testing.T) *hrRoutes {
	t.Helper()
	db := testutil.OpenDB(t)
	dbclient.UseForTesting(db)
	previous := platformConfig.GlobalConfig
	platformConfig.GlobalConfig = &platformConfig.AppConfig{JWTSecret: hrRolesSecret, JWTDuration: time.Hour}
	t.Cleanup(func() { platformConfig.GlobalConfig = previous })
	ctx, err := jwtutils.InitializeJWT(context.Background())
	if err != nil {
		t.Fatalf("InitializeJWT: %v", err)
	}
	mux := stdhttp.NewServeMux()
	middlewares := setupRoutes(ctx, mux)
	h := &hrRoutes{t: t, db: db, handler: mux}
	for i := len(middlewares) - 1; i >= 0; i-- {
		h.handler = middlewares[i](h.handler)
	}
	return h
}

func (h *hrRoutes) exec(query string, args ...any) int64 {
	h.t.Helper()
	res, err := h.db.Exec(query, args...)
	if err != nil {
		h.t.Fatalf("seed %q: %v", query, err)
	}
	id, _ := res.LastInsertId()
	return id
}

// business opens a new business on a plan with HR, and returns its owner.
func (h *hrRoutes) business(businessID int64) hrPerson {
	t := h.t
	t.Helper()
	t.Cleanup(func() {
		for _, query := range []string{
			"DELETE FROM hr_shifts WHERE business_id = ?",
			"DELETE FROM hr_employee_roles WHERE business_id = ?",
			"DELETE FROM hr_leave_balances WHERE business_id = ?",
			"DELETE FROM hr_staff WHERE business_id = ?",
			"DELETE FROM hr_employees WHERE business_id = ?",
			"DELETE FROM hr_departments WHERE business_id = ?",
			"DELETE FROM hr_locations WHERE business_id = ?",
			"DELETE FROM hr_company_config WHERE business_id = ?",
			"DELETE FROM authorization_role_assignments WHERE business_id = ?",
			"DELETE FROM authorization_license_assignments WHERE business_id = ?",
			"DELETE FROM authorization_business_members WHERE business_id = ?",
			"DELETE FROM user_provisioning_states WHERE business_id = ?",
			"DELETE FROM subscriptions WHERE business_id = ?",
			"DELETE FROM businesses WHERE id = ?",
			"DELETE FROM users WHERE business_id = ?",
		} {
			if _, err := h.db.Exec(query, businessID); err != nil {
				t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
	owner := h.user(businessID, "owner")
	label := fmt.Sprintf("hr-roles-%d", businessID)
	h.exec(`INSERT INTO businesses (id, name, slug, owner_id) VALUES (?, ?, ?, ?)`, businessID, label, label, owner.userID)
	h.exec(`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'admin', 'active')`, businessID, owner.userID)
	h.exec(`INSERT INTO subscriptions (business_id, plan_id, status) SELECT ?, id, 'active' FROM plans WHERE slug = 'scale' LIMIT 1`, businessID)
	return owner
}

func (h *hrRoutes) user(businessID int64, label string) hrPerson {
	h.t.Helper()
	email := fmt.Sprintf("hr-roles-%s-%d@example.test", strings.ReplaceAll(label, ".", "-"), time.Now().UnixNano())
	userID := h.exec(`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`, "HR "+label, email, businessID)
	h.exec(`INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified, password_change_required, mfa_required, mfa_enrolled)
		VALUES (?, ?, 'invitation', 'active', TRUE, FALSE, FALSE, FALSE)`, userID, businessID)
	token, err := jwt.NewWithClaims(jwt.SigningMethodHS256, jwt.MapClaims{
		"user_id": userID, "business_id": businessID, "email": email, "iss": "onion-platform",
		"exp": time.Now().Add(time.Hour).Unix(), "iat": time.Now().Unix(),
	}).SignedString([]byte(hrRolesSecret))
	if err != nil {
		h.t.Fatalf("sign token: %v", err)
	}
	return hrPerson{userID: userID, businessID: businessID, token: token}
}

// member adds a member who holds one app role, such as hr.manager. An empty
// role is a member without any app.
func (h *hrRoutes) member(businessID int64, roleKey string) hrPerson {
	h.t.Helper()
	person := h.user(businessID, "member-"+roleKey)
	h.exec(`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`, businessID, person.userID)
	if roleKey == "" {
		return person
	}
	app, _, _ := strings.Cut(roleKey, ".")
	h.exec(`INSERT INTO authorization_license_assignments (business_id, user_id, app_id, source, status) VALUES (?, ?, ?, 'explicit', 'active')`, businessID, person.userID, app)
	if h.exec(`INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id, source, status, is_primary)
		SELECT ?, ?, app_id, id, 'explicit', 'active', TRUE FROM authorization_roles WHERE business_id = 0 AND role_key = ?`, businessID, person.userID, roleKey) == 0 {
		h.t.Fatalf("no system role %s", roleKey)
	}
	return person
}

// call sends a request as the person and returns the status and the body.
func (h *hrRoutes) call(as hrPerson, method, path string, body any) (int, map[string]any) {
	h.t.Helper()
	raw := ""
	if body != nil {
		encoded, err := json.Marshal(body)
		if err != nil {
			h.t.Fatal(err)
		}
		raw = string(encoded)
	}
	req := httptest.NewRequest(method, path, strings.NewReader(raw))
	req.Header.Set("Authorization", "Bearer "+as.token)
	req.Header.Set("X-Business-Id", strconv.FormatInt(as.businessID, 10))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	h.handler.ServeHTTP(rec, req)
	out := map[string]any{}
	_ = json.Unmarshal(rec.Body.Bytes(), &out)
	return rec.Code, out
}

// rows counts what a query finds, to check what was stored.
func (h *hrRoutes) rows(query string, args ...any) int {
	h.t.Helper()
	var n int
	if err := h.db.QueryRow(query, args...).Scan(&n); err != nil {
		h.t.Fatalf("count %q: %v", query, err)
	}
	return n
}
