package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	stdhttp "net/http"
	"net/http/httptest"
	"strconv"
	"testing"
	"time"
)

const workMemberOtherBusiness int64 = 991361

// seedPerson adds an account with a membership of one business.
func (c *caretRoutes) seedPerson(businessID int64, memberStatus, provisioning string) (userID int64, email string) {
	c.t.Helper()
	email = fmt.Sprintf("work-person-%d@example.test", time.Now().UnixNano())
	res, err := c.db.Exec(`INSERT INTO users (full_name, email, password_hash, business_id) VALUES ('Work Person', ?, 'hash', ?)`, email, businessID)
	if err != nil {
		c.t.Fatalf("seed user: %v", err)
	}
	userID, err = res.LastInsertId()
	if err != nil {
		c.t.Fatal(err)
	}
	c.t.Cleanup(func() {
		for _, query := range []string{
			"DELETE FROM flow_project_members WHERE user_id = ?",
			"DELETE FROM user_provisioning_states WHERE user_id = ?",
			"DELETE FROM authorization_business_members WHERE user_id = ?",
			"DELETE FROM users WHERE id = ?",
		} {
			if _, err := c.db.Exec(query, userID); err != nil {
				c.t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
	for _, stmt := range []struct {
		query string
		args  []any
	}{
		{`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', ?)`, []any{businessID, userID, memberStatus}},
		{`INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified, password_change_required, mfa_required, mfa_enrolled) VALUES (?, ?, 'invitation', ?, TRUE, FALSE, FALSE, FALSE)`, []any{userID, businessID, provisioning}},
	} {
		if _, err := c.db.Exec(stmt.query, stmt.args...); err != nil {
			c.t.Fatalf("seed %q: %v", stmt.query, err)
		}
	}
	return userID, email
}

func (c *caretRoutes) seedOtherBusiness() {
	c.t.Helper()
	label := fmt.Sprintf("other-cafe-%d", workMemberOtherBusiness)
	if _, err := c.db.Exec(`INSERT INTO businesses (id, name, slug, owner_id) VALUES (?, ?, ?, ?)`, workMemberOtherBusiness, label, label, workMemberOtherBusiness); err != nil {
		c.t.Fatalf("seed business: %v", err)
	}
	c.t.Cleanup(func() {
		if _, err := c.db.Exec("DELETE FROM businesses WHERE id = ?", workMemberOtherBusiness); err != nil {
			c.t.Errorf("cleanup business: %v", err)
		}
	})
}

func (c *caretRoutes) send(method, path string, body any) *httptest.ResponseRecorder {
	c.t.Helper()
	raw, err := json.Marshal(body)
	if err != nil {
		c.t.Fatal(err)
	}
	req := httptest.NewRequest(method, path, bytes.NewReader(raw))
	req.AddCookie(&stdhttp.Cookie{Name: "token", Value: c.token})
	req.Header.Set("Authorization", "Bearer "+c.token)
	req.Header.Set("X-Business-Id", strconv.FormatInt(caretTaskBusiness, 10))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	c.handler.ServeHTTP(rec, req)
	return rec
}

// With the real profile lookup behind the routes, a person who is not in the
// business gets the answer someone without an account gets.
func TestWorkAnswersTheSameForAnyoneOutsideTheBusiness(t *testing.T) {
	c := newCaretRoutes(t)
	projectID := strconv.FormatInt(c.createProject("Member targets"), 10)
	c.seedOtherBusiness()
	elsewhere, elsewhereEmail := c.seedPerson(workMemberOtherBusiness, "active", "active")
	invited, invitedEmail := c.seedPerson(caretTaskBusiness, "pending", "pending_invitation")
	colleague, colleagueEmail := c.seedPerson(caretTaskBusiness, "active", "active")

	type person struct {
		userID int64
		email  string
	}
	operations := map[string]func(person) *httptest.ResponseRecorder{
		"invite by email": func(p person) *httptest.ResponseRecorder {
			return c.post("/flow/project/v2/projects/members/invite", map[string]any{"project_id": projectID, "email": p.email, "role": "viewer"})
		},
		"add by id": func(p person) *httptest.ResponseRecorder {
			return c.post("/flow/project/v2/projects/members", map[string]any{"project_id": projectID, "user_id": strconv.FormatInt(p.userID, 10), "role": "viewer"})
		},
		"transfer": func(p person) *httptest.ResponseRecorder {
			return c.send(stdhttp.MethodPut, "/flow/project/v2/projects/transfer", map[string]any{"project_id": projectID, "new_owner_id": strconv.FormatInt(p.userID, 10)})
		},
		"profile": func(p person) *httptest.ResponseRecorder {
			return c.send(stdhttp.MethodGet, "/flow/profile/v1/profile/"+strconv.FormatInt(p.userID, 10), nil)
		},
	}
	for _, name := range []string{"invite by email", "add by id", "profile", "transfer"} {
		run := operations[name]
		unknown := run(person{999999999, "nobody@example.test"})
		if unknown.Code != stdhttp.StatusNotFound {
			t.Errorf("%s, no account: %d %s, want 404", name, unknown.Code, unknown.Body)
		}
		for who, p := range map[string]person{"another business": {elsewhere, elsewhereEmail}, "not accepted yet": {invited, invitedEmail}} {
			if got := run(p); got.Code != unknown.Code || got.Body.String() != unknown.Body.String() {
				t.Errorf("%s, %s: %d %s, someone without an account gets %d %s", name, who, got.Code, got.Body, unknown.Code, unknown.Body)
			}
		}
		if got := run(person{colleague, colleagueEmail}); got.Code != stdhttp.StatusOK {
			t.Errorf("%s, colleague: %d %s", name, got.Code, got.Body)
		}
	}
}
