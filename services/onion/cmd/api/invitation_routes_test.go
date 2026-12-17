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

const invitationPassword = "Made-up-Pass-1"

// invite sends an invitation from the business that is signed in, and returns
// the invited person with the token of their link.
func (c *caretRoutes) invite(email string, apps ...string) (userID int64, token string) {
	c.t.Helper()
	rec := c.post("/hub/team/invitations/v1/invitations", map[string]any{
		"email": email, "full_name": "Basma Example", "member_type": "member", "licensed_app_ids": apps,
	})
	if rec.Code != stdhttp.StatusOK {
		c.t.Fatalf("invite %s = %d %s", email, rec.Code, rec.Body)
	}
	if err := c.db.QueryRow(`SELECT user_id, token FROM invite_tokens WHERE business_id = ? ORDER BY id DESC LIMIT 1`, c.businessID).Scan(&userID, &token); err != nil {
		c.t.Fatalf("read invitation: %v", err)
	}
	return userID, token
}

// forget removes an invited person and everything an invitation writes.
func (c *caretRoutes) forget(email string) {
	c.t.Cleanup(func() {
		const who = "(SELECT id FROM users WHERE email = ?)"
		for _, query := range []string{
			"DELETE s FROM authorization_role_assignment_scopes s JOIN authorization_role_assignments a ON a.id = s.assignment_id WHERE a.user_id IN " + who,
			"DELETE FROM authorization_role_assignments WHERE user_id IN " + who,
			"DELETE FROM authorization_license_assignments WHERE user_id IN " + who,
			"DELETE FROM authorization_business_members WHERE user_id IN " + who,
			"DELETE FROM authorization_audit_events WHERE target_user_id IN " + who,
			"DELETE FROM user_provisioning_states WHERE user_id IN " + who,
			"DELETE FROM invite_tokens WHERE user_id IN " + who,
			"DELETE FROM hr_employees WHERE user_id IN " + who,
			"DELETE FROM email_jobs WHERE to_email = ?",
			"DELETE FROM users WHERE email = ?",
		} {
			if _, err := c.db.Exec(query, email); err != nil {
				c.t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
}

// accept sets the password from a link, the way the invitation page does:
// without being signed in.
func (c *caretRoutes) accept(token string) *httptest.ResponseRecorder {
	return c.postSignedOut("/common/auth/v1/invite/accept", map[string]any{"token": token, "password": invitationPassword})
}

type invitationCheck struct {
	Valid    bool `json:"valid"`
	Accepted bool `json:"accepted"`
}

func (c *caretRoutes) checkInvitation(token string) (check invitationCheck) {
	c.t.Helper()
	rec := c.postSignedOut("/hub/team/invitations/v1/invitations/verify", map[string]any{"token": token})
	if err := json.Unmarshal(rec.Body.Bytes(), &check); err != nil || rec.Code != stdhttp.StatusOK {
		c.t.Fatalf("check invitation = %d %s", rec.Code, rec.Body)
	}
	return check
}

func (c *caretRoutes) postSignedOut(path string, body any) *httptest.ResponseRecorder {
	c.t.Helper()
	raw, err := json.Marshal(body)
	if err != nil {
		c.t.Fatal(err)
	}
	req := httptest.NewRequest(stdhttp.MethodPost, path, strings.NewReader(string(raw)))
	req.Header.Set("Content-Type", "application/json")
	// Each request from its own address: the limit on these routes is tested elsewhere.
	req.RemoteAddr = fmt.Sprintf("198.51.100.%d:4000", time.Now().UnixNano()%250+1)
	rec := httptest.NewRecorder()
	c.handler.ServeHTTP(rec, req)
	return rec
}

func (c *caretRoutes) removeMember(userID int64) {
	c.t.Helper()
	if rec := c.send(stdhttp.MethodDelete, "/hub/team/members/v1/members/"+strconv.FormatInt(userID, 10), nil); rec.Code != stdhttp.StatusOK {
		c.t.Fatalf("remove member = %d %s", rec.Code, rec.Body)
	}
}

func (c *caretRoutes) membership(businessID, userID int64) (status string) {
	c.t.Helper()
	if err := c.db.QueryRow(`SELECT status FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessID, userID).Scan(&status); err != nil {
		c.t.Fatalf("read membership: %v", err)
	}
	return status
}

func invitedEmail() string {
	return fmt.Sprintf("invited-%d@example.test", time.Now().UnixNano())
}

// A person is removed and invited again: only the new link counts.
func TestANewInvitationReplacesTheOneBeforeTheRemoval(t *testing.T) {
	c := newCaretRoutes(t)
	email := invitedEmail()
	c.forget(email)

	userID, first := c.invite(email)
	c.removeMember(userID)
	_, second := c.invite(email)

	if got := c.checkInvitation(first); got.Valid || got.Accepted {
		t.Errorf("the first link = %+v, want not valid", got)
	}
	if rec := c.accept(first); rec.Code != stdhttp.StatusBadRequest {
		t.Errorf("accepting the first link = %d %s, want 400", rec.Code, rec.Body)
	}
	if status := c.membership(caretTaskBusiness, userID); status != "pending" {
		t.Errorf("membership = %q before the new link is used, want pending", status)
	}
	if rec := c.accept(second); rec.Code != stdhttp.StatusOK {
		t.Fatalf("accepting the new link = %d %s", rec.Code, rec.Body)
	}
	if status := c.membership(caretTaskBusiness, userID); status != "active" {
		t.Errorf("membership = %q after the new link is used, want active", status)
	}
}

// Invited twice, a person accepts once. An invitation from another business
// stays open.
func TestAcceptingUsesUpEveryLinkOfTheBusiness(t *testing.T) {
	c := newCaretRoutes(t)
	owner := c.userID
	c.joinOtherBusiness()
	email := invitedEmail()
	c.forget(email)

	_, first := c.invite(email)
	_, second := c.invite(email)
	c.signIn(owner, "", caretOtherBusiness)
	_, elsewhere := c.invite(email)

	if rec := c.accept(second); rec.Code != stdhttp.StatusOK {
		t.Fatalf("accept = %d %s", rec.Code, rec.Body)
	}
	if got := c.checkInvitation(first); got.Valid || !got.Accepted {
		t.Errorf("the other link of the business = %+v, want accepted", got)
	}
	if rec := c.accept(first); rec.Code != stdhttp.StatusBadRequest {
		t.Errorf("accepting the other link = %d %s, want 400", rec.Code, rec.Body)
	}
	if got := c.checkInvitation(elsewhere); !got.Valid {
		t.Errorf("the link of another business = %+v, want valid", got)
	}
}

// Somebody who accepted and was removed later has no account waiting here.
func TestAUsedLinkEndsWithTheMembership(t *testing.T) {
	c := newCaretRoutes(t)
	email := invitedEmail()
	c.forget(email)

	userID, token := c.invite(email)
	if rec := c.accept(token); rec.Code != stdhttp.StatusOK {
		t.Fatalf("accept = %d %s", rec.Code, rec.Body)
	}
	if got := c.checkInvitation(token); !got.Accepted {
		t.Fatalf("a used link = %+v, want accepted", got)
	}
	c.removeMember(userID)
	if got := c.checkInvitation(token); got.Valid || got.Accepted {
		t.Errorf("a used link after the removal = %+v, want not valid", got)
	}
}
