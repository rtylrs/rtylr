package api

import (
	"context"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

// tillAccess is a request from tenant's own business by someone with role.
func tillAccess(tenant registerTenant, role func(*authorization.EffectiveAccess), permissions ...string) context.Context {
	user, _ := auth.GetAuthUser(registerCtx(tenant, permissions...))
	if role != nil {
		role(user.EffectiveAccess)
	}
	return auth.WithAuthUser(context.Background(), user)
}

func asOwner(access *authorization.EffectiveAccess) { access.IsOwner = true }
func asAdmin(access *authorization.EffectiveAccess) { access.IsAdmin = true }

func TestWhoMayRecordAnExpense(t *testing.T) {
	f := newTillExpenses(t)
	for _, tc := range []struct {
		name    string
		ctx     context.Context
		allowed bool
	}{
		{"the owner", tillAccess(f.a, asOwner), true},
		{"an admin", tillAccess(f.a, asAdmin), true},
		{"a member with Use the Register", tillAccess(f.a, nil, "pos:register:use"), true},
		{"a member without it", tillAccess(f.a, nil, "pos:cash:view", "pos:orders:create"), false},
		{"a member with nothing", tillAccess(f.a, nil), false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			before := len(f.rows(t, f.a.businessID))
			req := expenseRequest(f.a, "USD", 5, 0)
			_, err := f.api.CreateRegisterEntry(tc.ctx, req)
			made := len(f.rows(t, f.a.businessID)) - before
			entries := countEntries(t, f.db, f.a.businessID, req.GetClientEntryId())
			if tc.allowed {
				if err != nil || made != 1 || entries != 1 {
					t.Fatalf("error %v, %d expenses and %d entries made, want one of each", err, made, entries)
				}
				return
			}
			if cashStatus(err) != http.StatusForbidden || made != 0 || entries != 0 {
				t.Fatalf("error %v, %d expenses and %d entries made, want 403 and none", err, made, entries)
			}
		})
	}
}

// Owning one business opens nothing at another one's till.
func TestAnOwnerCannotRecordAnExpenseAtAnotherBusinesssTill(t *testing.T) {
	f := newTillExpenses(t)
	if _, err := f.api.CreateRegisterEntry(tillAccess(f.b, asOwner), expenseRequest(f.a, "USD", 5, 0)); err == nil {
		t.Fatal("the expense was recorded")
	}
	for _, business := range []int64{f.a.businessID, f.b.businessID} {
		if rows := f.rows(t, business); len(rows) != 0 {
			t.Errorf("business %d got %v", business, rows)
		}
	}
}
