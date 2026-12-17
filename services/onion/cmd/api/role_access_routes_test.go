package main

import (
	"encoding/json"
	"fmt"
	stdhttp "net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"testing"
	"time"
)

// rolePeople signs people in with the roles the database gives them, so a
// request passes the same path policy and handler checks as in production.
type rolePeople struct {
	*caretRoutes
	owner rolePerson
}

type rolePerson struct {
	userID     int64
	email      string
	businessID int64
}

func newRolePeople(t *testing.T) *rolePeople {
	t.Helper()
	c := newCaretRoutes(t)
	var email string
	if err := c.db.QueryRow(`SELECT email FROM users WHERE id = ?`, c.userID).Scan(&email); err != nil {
		t.Fatalf("read owner: %v", err)
	}
	return &rolePeople{caretRoutes: c, owner: rolePerson{c.userID, email, caretTaskBusiness}}
}

// person adds a member of a business. memberType is admin or member, and
// roleKeys are built-in roles, each of which also gives its app.
func (p *rolePeople) person(businessID int64, memberType string, roleKeys ...string) rolePerson {
	p.t.Helper()
	exec := func(query string, args ...any) int64 {
		p.t.Helper()
		res, err := p.db.Exec(query, args...)
		if err != nil {
			p.t.Fatalf("seed %q: %v", query, err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	email := fmt.Sprintf("role-person-%d@example.test", time.Now().UnixNano())
	userID := exec(`INSERT INTO users (full_name, email, password_hash, business_id) VALUES ('Role Person', ?, 'hash', ?)`, email, businessID)
	p.t.Cleanup(func() {
		for _, query := range []string{
			"DELETE FROM authorization_role_assignments WHERE user_id = ?",
			"DELETE FROM authorization_license_assignments WHERE user_id = ?",
			"DELETE FROM authorization_business_members WHERE user_id = ?",
			"DELETE FROM user_provisioning_states WHERE user_id = ?",
			"DELETE FROM users WHERE id = ?",
		} {
			if _, err := p.db.Exec(query, userID); err != nil {
				p.t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
	exec(`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, ?, 'active')`, businessID, userID, memberType)
	exec(`INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified, password_change_required, mfa_required, mfa_enrolled) VALUES (?, ?, 'invitation', 'active', TRUE, FALSE, FALSE, FALSE)`, userID, businessID)
	for _, roleKey := range roleKeys {
		app, _, _ := strings.Cut(roleKey, ".")
		exec(`INSERT INTO authorization_license_assignments (business_id, user_id, app_id, source, status) VALUES (?, ?, ?, 'explicit', 'active')`, businessID, userID, app)
		exec(`INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id, source, status, is_primary)
			SELECT ?, ?, app_id, id, 'explicit', 'active', TRUE FROM authorization_roles WHERE business_id = 0 AND role_key = ?`, businessID, userID, roleKey)
	}
	return rolePerson{userID, email, businessID}
}

// as sends one request as that person.
func (p *rolePeople) as(who rolePerson, method, path string, body any) *httptest.ResponseRecorder {
	p.t.Helper()
	p.signIn(who.userID, who.email, who.businessID)
	raw := ""
	if body != nil {
		encoded, err := json.Marshal(body)
		if err != nil {
			p.t.Fatal(err)
		}
		raw = string(encoded)
	}
	req := httptest.NewRequest(method, path, strings.NewReader(raw))
	req.AddCookie(&stdhttp.Cookie{Name: "token", Value: p.token})
	req.Header.Set("Authorization", "Bearer "+p.token)
	req.Header.Set("X-Business-Id", strconv.FormatInt(who.businessID, 10))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	p.handler.ServeHTTP(rec, req)
	return rec
}

// expect sends a request and checks whether the person is let in.
func (p *rolePeople) expect(name string, who rolePerson, method, path string, body any, allowed bool) *httptest.ResponseRecorder {
	p.t.Helper()
	rec := p.as(who, method, path, body)
	if allowed && rec.Code != stdhttp.StatusOK {
		p.t.Errorf("%s: %s %s = %d %s, want it allowed", name, method, path, rec.Code, rec.Body)
	}
	if !allowed && rec.Code != stdhttp.StatusForbidden {
		p.t.Errorf("%s: %s %s = %d %s, want 403", name, method, path, rec.Code, rec.Body)
	}
	return rec
}

func (p *rolePeople) exec(query string, args ...any) int64 {
	p.t.Helper()
	res, err := p.db.Exec(query, args...)
	if err != nil {
		p.t.Fatalf("seed %q: %v", query, err)
	}
	id, _ := res.LastInsertId()
	return id
}

// The stock transfer form needs the warehouse names, so anyone who sees stock
// or moves it reads the list. Changing a warehouse stays with managing them.
func TestWarehouseListOpensToPeopleWhoSeeStock(t *testing.T) {
	p := newRolePeople(t)
	warehouse := p.exec(`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, 'Roastery store', TRUE)`, caretTaskBusiness, caretTaskBusiness)
	p.exec(`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, 'Other cafe store', TRUE)`, caretOtherBusiness, caretOtherBusiness)
	t.Cleanup(func() {
		_, _ = p.db.Exec(`DELETE FROM erp_warehouses WHERE business_id IN (?, ?)`, caretTaskBusiness, caretOtherBusiness)
	})

	const list = "/erp/warehouse/v1/warehouses"
	input := map[string]any{"name": "New store", "is_active": true}
	one := fmt.Sprintf("%s/%d", list, warehouse)
	for _, tc := range []struct {
		name          string
		who           rolePerson
		reads, writes bool
	}{
		{"owner", p.owner, true, true},
		{"admin", p.person(caretTaskBusiness, "admin"), true, true},
		{"ERP Admin", p.person(caretTaskBusiness, "member", "erp.admin"), true, true},
		{"ERP Manager", p.person(caretTaskBusiness, "member", "erp.manager"), true, false},
		{"ERP Viewer", p.person(caretTaskBusiness, "member", "erp.viewer"), true, false},
		{"member without ERP", p.person(caretTaskBusiness, "member", "finance.viewer"), false, false},
	} {
		rec := p.expect(tc.name, tc.who, stdhttp.MethodGet, list, nil, tc.reads)
		if tc.reads && (!strings.Contains(rec.Body.String(), "Roastery store") || strings.Contains(rec.Body.String(), "Other cafe store")) {
			t.Errorf("%s: list = %s, want this business's warehouse only", tc.name, rec.Body)
		}
		p.expect(tc.name, tc.who, stdhttp.MethodPost, list, input, tc.writes)
		p.expect(tc.name, tc.who, stdhttp.MethodPut, one, map[string]any{"body": map[string]any{"name": "Roastery store", "is_active": true}}, tc.writes)
		if !tc.writes {
			p.expect(tc.name, tc.who, stdhttp.MethodDelete, one, nil, false)
		}
	}
	p.expect("owner", p.owner, stdhttp.MethodDelete, one, nil, true)
}
