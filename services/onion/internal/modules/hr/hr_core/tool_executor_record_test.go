package hr_core

import (
	"context"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
	"github.com/voxire/onion/internal/testutil"
)

type recordToolScope struct{ tenant.ScopeResolver }

func (recordToolScope) UserBusiness(context.Context, int64, int64) (int64, error) {
	return testutil.BusinessID, nil
}

// TestGetEmployeeToolMatchesTheEmployeeRecord proves the assistant answers with
// the same fields a person gets on screen.
func TestGetEmployeeToolMatchesTheEmployeeRecord(t *testing.T) {
	db := testutil.OpenDB(t)
	t.Cleanup(tenant.SetScopeResolver(recordToolScope{}))
	module := NewModule(context.Background(), db)

	const ownUserID, managerUserID int64 = 900861, 900862
	seed := func(userID any, email string) int64 {
		t.Helper()
		res, err := db.Exec(`INSERT INTO hr_employees
			(owner_id, business_id, user_id, first_name, last_name, email, employment_type, status, address, emergency_contact_name, emergency_contact_phone, notes)
			VALUES (?, ?, ?, 'Tool', 'Record', ?, 'full_time', 'active', '12 Cedar St', 'Sam', '+96170000001', 'Written by HR')`,
			testutil.OwnerID, testutil.BusinessID, userID, email)
		if err != nil {
			t.Fatalf("seed employee: %v", err)
		}
		id, _ := res.LastInsertId()
		t.Cleanup(func() {
			if _, err := db.Exec("DELETE FROM hr_employees WHERE id = ?", id); err != nil {
				t.Errorf("cleanup: %v", err)
			}
		})
		return id
	}
	colleague := seed(nil, "tool.colleague@example.test")
	own := seed(ownUserID, "tool.own@example.test")

	for _, tc := range []struct {
		name           string
		userID, record int64
		permissions    []string
		contact, notes bool
	}{
		{"manages employees", managerUserID, colleague, []string{"hr:employees:view", "hr:employees:manage"}, true, true},
		{"views sensitive details", managerUserID, colleague, []string{"hr:employees:view", "hr:employees:sensitive_view"}, true, true},
		{"views employees", ownUserID, colleague, []string{"hr:employees:view"}, false, false},
		{"own record", ownUserID, own, []string{"hr:employees:view"}, true, false},
		{"own record of a manager", ownUserID, own, []string{"hr:employees:view", "hr:employees:manage"}, true, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
				UserID: tc.userID, BusinessID: testutil.BusinessID,
				EffectiveAccess: &authorization.EffectiveAccess{BusinessID: testutil.BusinessID, Apps: []authorization.EffectiveAppAccess{{
					AppID: authorization.AppHR, Licensed: true, HasAccess: true, Permissions: tc.permissions,
				}}},
			})
			output, _, err := module.ExecuteCaretTool(ctx, getEmployeeToolName, map[string]any{"employee_id": tc.record})
			if err != nil {
				t.Fatalf("get employee: %v", err)
			}
			record, _ := output["employee"].(map[string]any)
			for _, key := range []string{"address", "emergency_contact_name", "emergency_contact_phone"} {
				if got := record[key] != ""; got != tc.contact {
					t.Errorf("%s present = %v, want %v", key, got, tc.contact)
				}
			}
			if got := record["notes"] != ""; got != tc.notes {
				t.Errorf("notes present = %v, want %v", got, tc.notes)
			}
		})
	}
}
