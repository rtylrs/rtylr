package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/scopes"
	"github.com/voxire/onion/internal/modules/pos/users/internal/application"
	"github.com/voxire/onion/internal/modules/pos/users/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	posuserv1 "github.com/voxire/voxie/gen/go/pos/user/v1"
)

func TestCreatePOSUser_TwoBusinesses_RejectsForeignUserAndLocation(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991202
		locA      int64 = 3001
	)

	// Create a synthetic user A (member of business A) and user B (owner/member of business B only).
	userARes, err := db.ExecContext(ctx,
		`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Tenant A Cashier", fmt.Sprintf("pos-user-a-%d@example.test", suffix), businessA)
	if err != nil {
		t.Fatalf("insert user A: %v", err)
	}
	userA, _ := userARes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, userA) })

	if _, err := db.ExecContext(ctx,
		`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`,
		businessA, userA); err != nil {
		t.Fatalf("insert membership A: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessA, userA)
	})

	userBRes, err := db.ExecContext(ctx,
		`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Tenant B Cashier", fmt.Sprintf("pos-user-b-%d@example.test", suffix), businessB)
	if err != nil {
		t.Fatalf("insert user B: %v", err)
	}
	userB, _ := userBRes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, userB) })

	if _, err := db.ExecContext(ctx,
		`INSERT INTO businesses (id, name, slug, owner_id) VALUES (?, ?, ?, ?)
		 ON DUPLICATE KEY UPDATE owner_id = VALUES(owner_id)`,
		businessB, "Tenant B Cafe", fmt.Sprintf("tenant-b-pos-users-%d", suffix), userB); err != nil {
		t.Fatalf("insert business B: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM businesses WHERE id = ?`, businessB) })

	if _, err := db.ExecContext(ctx,
		`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`,
		businessB, userB); err != nil {
		t.Fatalf("insert membership B: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessB, userB)
	})

	locBRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		userB, businessB, fmt.Sprintf("Tenant B Branch %d", suffix))
	if err != nil {
		t.Fatalf("insert location B: %v", err)
	}
	locB, _ := locBRes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, locB) })
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_users WHERE user_id IN (?, ?)`, userA, userB)
	})

	scopeReader := scopes.NewReader(db)
	repo := infrastructure.NewRepository(db).
		WithAuthorizationVersionReader(scopeReader.AuthorizationVersion).
		WithBusinessMemberReader(scopeReader.IsBusinessUser)
	svc := application.NewService(repo, infrastructure.NewPINAttemptStore(db))
	userAPI := NewUserAPI(svc)

	ctxA := auth.WithAuthUser(ctx, &auth.AuthUser{
		UserID:     testutil.OwnerID,
		BusinessID: businessA,
		EffectiveAccess: &authorization.EffectiveAccess{
			IsOwner: true,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:employees:manage"},
			}},
		},
	})
	ctxB := auth.WithAuthUser(ctx, &auth.AuthUser{
		UserID:     userB,
		BusinessID: businessB,
		EffectiveAccess: &authorization.EffectiveAccess{
			IsOwner: true,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:employees:manage"},
			}},
		},
	})

	assertStatus := func(t *testing.T, err error, wantCode int, wantMsg string) {
		t.Helper()
		if err == nil {
			t.Fatalf("expected error %d %q, got nil", wantCode, wantMsg)
		}
		var apiErr *onekiterrors.Error
		if !errors.As(err, &apiErr) {
			t.Fatalf("expected *onekiterrors.Error, got %T (%v)", err, err)
		}
		if int(apiErr.GetStatusCode()) != wantCode || apiErr.Error() != wantMsg {
			t.Fatalf("got (%d, %q), want (%d, %q)", apiErr.GetStatusCode(), apiErr.Error(), wantCode, wantMsg)
		}
	}

	// 1. Business A with Business B's user + Business B's location must be rejected (404),
	//    leaving Business B's (userB, locB) slot untouched.
	_, err = userAPI.CreatePOSUser(ctxA, &posuserv1.CreatePOSUserRequest{
		UserId:     testutil.Int64Ptr(userB),
		LocationId: testutil.Int64Ptr(locB),
		Name:       "Cross Tenant Occupier",
		Pin:        "482913",
	})
	assertStatus(t, err, http.StatusNotFound, "User not found")

	// 2. Business A with Business B's user + Business A's location must be rejected with identical 404.
	_, err = userAPI.CreatePOSUser(ctxA, &posuserv1.CreatePOSUserRequest{
		UserId:     testutil.Int64Ptr(userB),
		LocationId: testutil.Int64Ptr(locA),
		Name:       "Foreign User Own Loc",
		Pin:        "482913",
	})
	assertStatus(t, err, http.StatusNotFound, "User not found")

	// 3. Business A with Business A's user + Business B's location must be rejected (404).
	_, err = userAPI.CreatePOSUser(ctxA, &posuserv1.CreatePOSUserRequest{
		UserId:     testutil.Int64Ptr(userA),
		LocationId: testutil.Int64Ptr(locB),
		Name:       "Own User Foreign Loc",
		Pin:        "482913",
	})
	assertStatus(t, err, http.StatusNotFound, "Location not found")

	// 4. Business B can still create its own POS user on (userB, locB) because A could not occupy it.
	respB, err := userAPI.CreatePOSUser(ctxB, &posuserv1.CreatePOSUserRequest{
		UserId:     testutil.Int64Ptr(userB),
		LocationId: testutil.Int64Ptr(locB),
		Name:       "Legit B Operator",
		Pin:        "593827",
	})
	if err != nil {
		t.Fatalf("Business B CreatePOSUser should succeed: %v", err)
	}
	if respB.GetId() <= 0 {
		t.Fatalf("expected positive pos_user id for Business B")
	}

	// 5. Business A with its own user + own location succeeds.
	respA, err := userAPI.CreatePOSUser(ctxA, &posuserv1.CreatePOSUserRequest{
		UserId:     testutil.Int64Ptr(userA),
		LocationId: testutil.Int64Ptr(locA),
		Name:       "Legit A Operator",
		Pin:        "614928",
	})
	if err != nil {
		t.Fatalf("Business A CreatePOSUser should succeed: %v", err)
	}
	if respA.GetId() <= 0 {
		t.Fatalf("expected positive pos_user id for Business A")
	}
}
