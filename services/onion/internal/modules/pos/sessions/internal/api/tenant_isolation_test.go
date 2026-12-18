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

func TestOpenSession_TwoBusinesses_RejectsForeignLocationID(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991204
		locA      int64 = 3001
	)
	suffix := time.Now().UnixNano()

	staffARes, err := db.ExecContext(ctx,
		`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Session Staff A", fmt.Sprintf("sess-staff-a-%d@example.test", suffix), businessA)
	if err != nil {
		t.Fatalf("insert staff A: %v", err)
	}
	staffA, _ := staffARes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, staffA) })
	if _, err := db.ExecContext(ctx,
		`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`,
		businessA, staffA); err != nil {
		t.Fatalf("insert membership staff A: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessA, staffA)
	})

	res, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessB, businessB, fmt.Sprintf("SessionTenantBBranch-%d", suffix))
	if err != nil {
		t.Fatalf("insert location B: %v", err)
	}
	locB, _ := res.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, locB) })
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE staff_id = ?`, staffA) })

	sessionAPI := NewSessionAPI(application.NewService(ctx, infrastructure.NewRepository(db, usdBase)).WithHistory(&memoryHistory{}))
	ctxA := auth.WithAuthUser(ctx, &auth.AuthUser{
		UserID:     staffA,
		BusinessID: businessA,
		EffectiveAccess: &authorization.EffectiveAccess{
			IsOwner: true,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:orders:create"},
				PermissionScopes: map[string][]authorization.Scope{
					"pos:orders:create": {{Type: "pos_location", ID: fmt.Sprintf("%d", locA)}},
				},
			}},
		},
	})

	_, err = sessionAPI.OpenSession(ctxA, &possessionv1.OpenSessionRequest{
		LocationId:   testutil.Int64Ptr(locB),
		OpeningFloat: testutil.Float64Ptr(50),
	})
	var apiErr *onekiterrors.Error
	if !errors.As(err, &apiErr) || int(apiErr.GetStatusCode()) != http.StatusNotFound || apiErr.Error() != "Location not found" {
		t.Fatalf("expected 404 Location not found for foreign location, got %v", err)
	}

	resp, err := sessionAPI.OpenSession(ctxA, &possessionv1.OpenSessionRequest{
		LocationId:   testutil.Int64Ptr(locA),
		OpeningFloat: testutil.Float64Ptr(50),
	})
	if err != nil {
		t.Fatalf("same-business OpenSession failed: %v", err)
	}
	if resp.GetSessionId() <= 0 {
		t.Fatalf("expected positive session id")
	}
}
