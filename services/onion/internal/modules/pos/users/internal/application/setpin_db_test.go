package application_test

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/users/internal/application"
	"github.com/voxire/onion/internal/modules/pos/users/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/users/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/utils/passwordutils"
	"github.com/voxire/onion/internal/testutil"
)

// Fixture context (internal/testutil/fixtures/20_pos.sql): owner 1001, location 3001,
// members 1002 (Cashier A) and 1003 (Server B) — both assigned via
// pos_member_locations with can_manage_pos_users = FALSE and both already
// holding a PIN.
const (
	fixtureOwnerID    int64 = 1001
	fixtureLocationID int64 = 3001
	cashierAUserID    int64 = 1002
	serverBUserID     int64 = 1003
)

func newDBService(t *testing.T) *application.Service {
	t.Helper()
	db := testutil.OpenDB(t)
	return application.NewService(infrastructure.NewRepository(db), infrastructure.NewPINAttemptStore(db))
}

// A non-manager session must not set another operator's PIN — guards against
// privilege escalation (e.g. claiming a manager's identity).
func TestSetPIN_CrossUser_NonManager_Forbidden(t *testing.T) {
	s := newDBService(t)
	err := s.SetPIN(context.Background(), fixtureOwnerID,
		application.SetPINActor{UserID: serverBUserID, IsOwner: false},
		domain.SetPINInput{UserID: cashierAUserID, LocationID: fixtureLocationID, Name: "Cashier A", PIN: "432165"},
	)
	if !errors.Is(err, application.ErrForbidden) {
		t.Fatalf("expected ErrForbidden setting another operator's PIN, got %v", err)
	}
}

// set-pin is onboarding only: it must never silently overwrite an existing PIN
// (guards against rotation hijack).
func TestSetPIN_SelfRotation_Rejected(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	seededHash, err := passwordutils.HashPIN("135791")
	if err != nil {
		t.Fatalf("hash seed pin: %v", err)
	}
	if _, err := db.ExecContext(ctx, `
		UPDATE pos_users SET pin_hash = ? WHERE business_id = ? AND user_id = ? AND location_id = ?
	`, seededHash, fixtureOwnerID, cashierAUserID, fixtureLocationID); err != nil {
		t.Fatalf("seed cashier A pin_hash: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `
			UPDATE pos_users SET pin_hash = NULL WHERE business_id = ? AND user_id = ? AND location_id = ?
		`, fixtureOwnerID, cashierAUserID, fixtureLocationID)
	})

	s := application.NewService(infrastructure.NewRepository(db), infrastructure.NewPINAttemptStore(db))
	err = s.SetPIN(ctx, fixtureOwnerID,
		application.SetPINActor{UserID: cashierAUserID, IsOwner: false},
		domain.SetPINInput{UserID: cashierAUserID, LocationID: fixtureLocationID, Name: "Cashier A", PIN: "000042"},
	)
	if !errors.Is(err, application.ErrPINAlreadySet) {
		t.Fatalf("expected ErrPINAlreadySet overwriting an existing PIN, got %v", err)
	}
}

// An operator not assigned to the location cannot hold a PIN there.
func TestSetPIN_Unassigned_Rejected(t *testing.T) {
	s := newDBService(t)
	err := s.SetPIN(context.Background(), fixtureOwnerID,
		application.SetPINActor{UserID: 777001, IsOwner: false},
		domain.SetPINInput{UserID: 777001, LocationID: fixtureLocationID, Name: "Ghost", PIN: "121242"},
	)
	if !errors.Is(err, application.ErrInvalidInput) {
		t.Fatalf("expected ErrInvalidInput for unassigned operator, got %v", err)
	}
}

func TestResetPIN_POSAdminAndLocationManagerUnblockCashier(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db).WithAuthorizationVersionReader(func(context.Context, int64, int64) (int64, error) {
		return 1, nil
	})
	attempts := infrastructure.NewPINAttemptStore(db)
	s := application.NewService(repo, attempts)
	ctx := context.Background()

	// Seed an initial PIN hash for Cashier A so we test clearing a real PIN.
	initialHash, err := passwordutils.HashPIN("135791")
	if err != nil {
		t.Fatalf("hash initial pin: %v", err)
	}
	if _, err := db.ExecContext(ctx, `
		UPDATE pos_users SET pin_hash = ? WHERE business_id = ? AND user_id = ? AND location_id = ?
	`, initialHash, fixtureOwnerID, cashierAUserID, fixtureLocationID); err != nil {
		t.Fatalf("seed cashier A pin_hash: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `
			UPDATE pos_users SET pin_hash = NULL WHERE business_id = ? AND user_id = ? AND location_id = ?
		`, fixtureOwnerID, cashierAUserID, fixtureLocationID)
		_, _ = db.ExecContext(ctx, `
			UPDATE pos_member_locations SET can_manage_pos_users = FALSE
			WHERE business_id = ? AND user_id = ? AND location_id = ?
		`, fixtureOwnerID, serverBUserID, fixtureLocationID)
		_ = attempts.ResetPINFailures(ctx, fixtureOwnerID, fixtureLocationID, cashierAUserID)
	})

	// 1. Lock out Cashier A with repeated bad PIN attempts.
	for i := 0; i < 6; i++ {
		_, _ = s.VerifyPIN(ctx, fixtureOwnerID, fixtureLocationID, cashierAUserID, "999999")
	}

	// 2. Non-manager Server B cannot reset Cashier A's PIN.
	if err := s.ResetPIN(ctx, fixtureOwnerID,
		application.SetPINActor{UserID: serverBUserID},
		cashierAUserID, fixtureLocationID,
	); !errors.Is(err, application.ErrForbidden) {
		t.Fatalf("expected ErrForbidden for non-manager reset, got %v", err)
	}

	// 3. Cashier A cannot self-reset their own PIN.
	if err := s.ResetPIN(ctx, fixtureOwnerID,
		application.SetPINActor{UserID: cashierAUserID},
		cashierAUserID, fixtureLocationID,
	); !errors.Is(err, application.ErrForbidden) {
		t.Fatalf("expected ErrForbidden for self-reset, got %v", err)
	}

	// 4. POS Admin (pos:employees:manage) resets Cashier A's PIN.
	posAdmin := application.SetPINActor{
		UserID: 99999,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:employees:manage"},
			}},
		},
	}
	if err := s.ResetPIN(ctx, fixtureOwnerID, posAdmin, cashierAUserID, fixtureLocationID); err != nil {
		t.Fatalf("POS Admin ResetPIN: %v", err)
	}

	// Verify has_pin query reports false now that pin_hash is NULL.
	var hasPin bool
	if err := db.QueryRowContext(ctx, `
		SELECT (pu.id IS NOT NULL AND pu.pin_hash IS NOT NULL AND pu.pin_hash != '')
		FROM pos_member_locations ml
		LEFT JOIN pos_users pu
			ON pu.user_id = ml.user_id AND pu.location_id = ml.location_id AND pu.business_id = ml.business_id AND pu.is_active = TRUE
		WHERE ml.business_id = ? AND ml.location_id = ? AND ml.user_id = ?
	`, fixtureOwnerID, fixtureLocationID, cashierAUserID).Scan(&hasPin); err != nil {
		t.Fatalf("query has_pin: %v", err)
	}
	if hasPin {
		t.Fatal("expected has_pin=false after ResetPIN")
	}

	// 5. Cashier A can now choose a new PIN via SetPIN and sign in immediately.
	if err := s.SetPIN(ctx, fixtureOwnerID,
		application.SetPINActor{UserID: cashierAUserID},
		domain.SetPINInput{UserID: cashierAUserID, LocationID: fixtureLocationID, Name: "Cashier A", PIN: "246813"},
	); err != nil {
		t.Fatalf("Cashier A SetPIN after reset: %v", err)
	}
	if _, err := s.VerifyPIN(ctx, fixtureOwnerID, fixtureLocationID, cashierAUserID, "246813"); err != nil {
		t.Fatalf("VerifyPIN with new PIN after reset: %v", err)
	}

	// 6. Location manager (can_manage_pos_users=TRUE, no pos:employees:manage) can also reset Cashier A's PIN.
	if _, err := db.ExecContext(ctx, `
		UPDATE pos_member_locations SET can_manage_pos_users = TRUE
		WHERE business_id = ? AND user_id = ? AND location_id = ?
	`, fixtureOwnerID, serverBUserID, fixtureLocationID); err != nil {
		t.Fatalf("promote server B to location manager: %v", err)
	}
	if err := s.ResetPIN(ctx, fixtureOwnerID,
		application.SetPINActor{UserID: serverBUserID},
		cashierAUserID, fixtureLocationID,
	); err != nil {
		t.Fatalf("Location manager ResetPIN: %v", err)
	}

	// 7. Reject resetting a user not assigned to the location (cross-business / unknown).
	if err := s.ResetPIN(ctx, fixtureOwnerID, posAdmin, 777001, fixtureLocationID); !errors.Is(err, application.ErrInvalidInput) {
		t.Fatalf("expected ErrInvalidInput for unassigned user, got %v", err)
	}
}
