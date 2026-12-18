package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/application"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	possessionv1 "github.com/voxire/voxie/gen/go/pos/session/v1"
)

// A cashier assigned to one branch opens a drawer only there. A cashier with
// no branch on their assignment is business wide, and owner and admin hold
// every branch, so they open anywhere.
func TestOpenSession_FollowsTheCashiersBranches(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	businessID := testutil.OwnerID
	suffix := time.Now().UnixNano()

	branch := func(name string) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx,
			`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
			businessID, businessID, fmt.Sprintf("%s-%d", name, suffix))
		if err != nil {
			t.Fatalf("insert branch %s: %v", name, err)
		}
		id, _ := res.LastInsertId()
		t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, id) })
		return id
	}
	member := func(kind string) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx,
			`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
			"Branch "+kind, fmt.Sprintf("branch-%s-%d@example.test", kind, suffix), businessID)
		if err != nil {
			t.Fatalf("insert %s: %v", kind, err)
		}
		id, _ := res.LastInsertId()
		memberType := "member"
		if kind == "admin" {
			memberType = "admin"
		}
		if _, err := db.ExecContext(ctx,
			`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, ?, 'active')`,
			businessID, id, memberType); err != nil {
			t.Fatalf("insert membership %s: %v", kind, err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE staff_id = ?`, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessID, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, id)
		})
		return id
	}
	caller := func(userID int64, owner, admin bool, scopes []authorization.Scope) context.Context {
		return auth.WithAuthUser(ctx, &auth.AuthUser{
			UserID:     userID,
			BusinessID: businessID,
			EffectiveAccess: &authorization.EffectiveAccess{
				IsOwner: owner,
				IsAdmin: admin,
				Apps: []authorization.EffectiveAppAccess{{
					AppID: authorization.AppPOS, Licensed: true, HasAccess: true,
					Permissions:      []string{"pos:orders:create"},
					PermissionScopes: map[string][]authorization.Scope{"pos:orders:create": scopes},
				}},
			},
		})
	}

	branchA := branch("BranchA")
	branchB := branch("BranchB")
	onlyA := []authorization.Scope{{Type: "pos_location", ID: fmt.Sprintf("%d", branchA)}}
	sessionAPI := NewSessionAPI(application.NewService(ctx, infrastructure.NewRepository(db, usdBase)).WithHistory(&memoryHistory{}))

	open := func(callCtx context.Context, location int64) int {
		res, err := sessionAPI.OpenSession(callCtx, &possessionv1.OpenSessionRequest{
			LocationId: testutil.Int64Ptr(location), OpeningFloat: testutil.Float64Ptr(20),
		})
		if err == nil {
			if res.GetSessionId() <= 0 {
				t.Fatal("opened without a session id")
			}
			return http.StatusOK
		}
		var apiErr *onekiterrors.Error
		if !errors.As(err, &apiErr) {
			t.Fatalf("OpenSession: unexpected error %v", err)
		}
		return int(apiErr.GetStatusCode())
	}

	for _, tc := range []struct {
		name     string
		ctx      context.Context
		location int64
		want     int
	}{
		{"cashier assigned to branch A cannot open at branch B", caller(member("cashier-b"), false, false, onlyA), branchB, http.StatusForbidden},
		{"cashier assigned to branch A opens at branch A", caller(member("cashier-a"), false, false, onlyA), branchA, http.StatusOK},
		{"business-wide cashier opens at branch B", caller(member("cashier-all"), false, false, []authorization.Scope{}), branchB, http.StatusOK},
		{"owner opens at any branch", caller(member("owner"), true, false, onlyA), branchB, http.StatusOK},
		{"admin opens at any branch", caller(member("admin"), false, true, onlyA), branchB, http.StatusOK},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if got := open(tc.ctx, tc.location); got != tc.want {
				t.Fatalf("status = %d, want %d", got, tc.want)
			}
		})
	}
}
