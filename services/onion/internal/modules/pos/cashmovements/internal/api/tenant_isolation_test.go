package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

func TestCashMovements_TwoBusinesses_RejectsForeignBranchTerminalAndSession(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991208
		staffB    int64 = 994298
		branchA   int64 = 3001
	)

	staffARes, err := db.ExecContext(ctx,
		`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Cash Staff A", fmt.Sprintf("cash-staff-a-%d@example.test", suffix), businessA)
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

	locBRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessB, businessB, fmt.Sprintf("CashTenantBBranch-%d", suffix))
	if err != nil {
		t.Fatalf("insert branch B: %v", err)
	}
	branchB, _ := locBRes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, branchB) })

	termARes, err := db.ExecContext(ctx,
		`INSERT INTO pos_terminals (business_id, branch_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessA, branchA, fmt.Sprintf("CashTermA-%d", suffix))
	if err != nil {
		t.Fatalf("insert terminal A: %v", err)
	}
	termA, _ := termARes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_terminals WHERE id = ?`, termA) })

	termBRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_terminals (business_id, branch_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessB, branchB, fmt.Sprintf("CashTermB-%d", suffix))
	if err != nil {
		t.Fatalf("insert terminal B: %v", err)
	}
	termB, _ := termBRes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_terminals WHERE id = ?`, termB) })

	sessARes, err := db.ExecContext(ctx,
		`INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, opening_cash, status, opened_at)
		 VALUES (?, ?, ?, ?, 100.00, 'open', NOW())`,
		staffA, businessA, branchA, staffA)
	if err != nil {
		t.Fatalf("insert session A: %v", err)
	}
	sessA, _ := sessARes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, sessA) })

	sessBRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, opening_cash, status, opened_at)
		 VALUES (?, ?, ?, ?, 100.00, 'open', NOW())`,
		staffB, businessB, branchB, staffB)
	if err != nil {
		t.Fatalf("insert session B: %v", err)
	}
	sessB, _ := sessBRes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, sessB) })
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_cash_movements WHERE session_id IN (?, ?)`, sessA, sessB)
	})

	cashAPI := NewCashAPI(application.NewService(ctx, infrastructure.NewRepository(db, usdBase)))
	cashAPI.History = &memoryHistory{}
	ctxA := auth.WithAuthUser(ctx, &auth.AuthUser{
		UserID:     staffA,
		BusinessID: businessA,
		EffectiveAccess: &authorization.EffectiveAccess{
			IsOwner: true,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:cash:drop", "pos:cash:pickup", "pos:cash:approve"},
				PermissionScopes: map[string][]authorization.Scope{
					"pos:cash:drop":    {{Type: "pos_location", ID: fmt.Sprintf("%d", branchA)}},
					"pos:cash:pickup":  {{Type: "pos_location", ID: fmt.Sprintf("%d", branchA)}},
					"pos:cash:approve": {{Type: "pos_location", ID: fmt.Sprintf("%d", branchA)}},
				},
			}},
		},
	})

	assertStatus := func(t *testing.T, err error, wantCode int, wantMsg string) {
		t.Helper()
		var apiErr *onekiterrors.Error
		if !errors.As(err, &apiErr) || int(apiErr.GetStatusCode()) != wantCode || apiErr.Error() != wantMsg {
			t.Fatalf("got %v, want %d %q", err, wantCode, wantMsg)
		}
	}

	amt := 25.0
	branchACopy := branchA
	branchBCopy := branchB
	termACopy := termA
	termBCopy := termB
	sessACopy := sessA
	sessBCopy := sessB

	// CashDrop rejects foreign branch, terminal, and session with 404.
	_, err = cashAPI.CashDrop(ctxA, &poscashv1.CashDropRequest{
		BranchId: &branchBCopy, TerminalId: &termACopy, SessionId: &sessACopy, Amount: &amt, Reason: "drop",
	})
	assertStatus(t, err, http.StatusNotFound, "Location not found")

	_, err = cashAPI.CashDrop(ctxA, &poscashv1.CashDropRequest{
		BranchId: &branchACopy, TerminalId: &termBCopy, SessionId: &sessACopy, Amount: &amt, Reason: "drop",
	})
	assertStatus(t, err, http.StatusNotFound, "Terminal not found")

	_, err = cashAPI.CashDrop(ctxA, &poscashv1.CashDropRequest{
		BranchId: &branchACopy, TerminalId: &termACopy, SessionId: &sessBCopy, Amount: &amt, Reason: "drop",
	})
	assertStatus(t, err, http.StatusNotFound, "Session not found")

	// CashPickup rejects foreign branch and terminal.
	_, err = cashAPI.CashPickup(ctxA, &poscashv1.CashPickupRequest{
		BranchId: &branchBCopy, TerminalId: &termACopy, SessionId: &sessACopy, Amount: &amt, Reason: "pickup",
	})
	assertStatus(t, err, http.StatusNotFound, "Location not found")

	_, err = cashAPI.CashPickup(ctxA, &poscashv1.CashPickupRequest{
		BranchId: &branchACopy, TerminalId: &termBCopy, SessionId: &sessACopy, Amount: &amt, Reason: "pickup",
	})
	assertStatus(t, err, http.StatusNotFound, "Terminal not found")

	// CashAdjust rejects foreign branch and terminal.
	_, err = cashAPI.CashAdjust(ctxA, &poscashv1.CashAdjustRequest{
		BranchId: &branchBCopy, TerminalId: &termACopy, SessionId: &sessACopy, Amount: &amt, Reason: "adjust",
	})
	assertStatus(t, err, http.StatusNotFound, "Location not found")

	_, err = cashAPI.CashAdjust(ctxA, &poscashv1.CashAdjustRequest{
		BranchId: &branchACopy, TerminalId: &termBCopy, SessionId: &sessACopy, Amount: &amt, Reason: "adjust",
	})
	assertStatus(t, err, http.StatusNotFound, "Terminal not found")

	// Valid same-business CashDrop succeeds.
	resp, err := cashAPI.CashDrop(ctxA, &poscashv1.CashDropRequest{
		BranchId: &branchACopy, TerminalId: &termACopy, SessionId: &sessACopy, Amount: &amt, Reason: "safe drop",
	})
	if err != nil {
		t.Fatalf("same-business CashDrop failed: %v", err)
	}
	if resp.GetMovementId() <= 0 {
		t.Fatalf("expected positive movement id")
	}
}
