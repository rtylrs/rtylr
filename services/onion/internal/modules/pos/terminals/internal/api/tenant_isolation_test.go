package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/terminals/internal/application"
	"github.com/voxire/onion/internal/modules/pos/terminals/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	posterminalv1 "github.com/voxire/voxie/gen/go/pos/terminal/v1"
)

func TestTerminals_TwoBusinesses_RejectsForeignBranchID(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991206
		branchA   int64 = 3001
	)

	res, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessB, businessB, fmt.Sprintf("TerminalTenantBBranch-%d", time.Now().UnixNano()))
	if err != nil {
		t.Fatalf("insert branch B: %v", err)
	}
	branchB, _ := res.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, branchB) })

	termAPI := NewTerminalAPI(application.NewService(ctx, infrastructure.NewRepository(db)))
	ctxA := auth.WithAuthUser(ctx, &auth.AuthUser{
		UserID:     testutil.OwnerID,
		BusinessID: businessA,
		EffectiveAccess: &authorization.EffectiveAccess{
			IsOwner: true,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:terminals:manage"},
			}},
		},
	})

	_, err = termAPI.CreateTerminal(ctxA, &posterminalv1.CreateTerminalRequest{
		BranchId: testutil.Int64Ptr(branchB),
		Name:     "Foreign Branch Register",
	})
	var apiErr *onekiterrors.Error
	if !errors.As(err, &apiErr) || int(apiErr.GetStatusCode()) != http.StatusNotFound || apiErr.Error() != "Location not found" {
		t.Fatalf("CreateTerminal expected 404 Location not found, got %v", err)
	}

	created, err := termAPI.CreateTerminal(ctxA, &posterminalv1.CreateTerminalRequest{
		BranchId: testutil.Int64Ptr(branchA),
		Name:     "Own Branch Register",
	})
	if err != nil {
		t.Fatalf("same-business CreateTerminal failed: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_terminals WHERE id = ?`, created.GetTerminalId()) })

	_, err = termAPI.UpdateTerminal(ctxA, &posterminalv1.UpdateTerminalRequest{
		Id: created.GetTerminalId(),
		Body: &posterminalv1.UpdateTerminalBody{
			BranchId: testutil.Int64Ptr(branchB),
			Name:     "Moved To Foreign Branch",
			IsActive: true,
		},
	})
	if !errors.As(err, &apiErr) || int(apiErr.GetStatusCode()) != http.StatusNotFound || apiErr.Error() != "Location not found" {
		t.Fatalf("UpdateTerminal expected 404 Location not found, got %v", err)
	}

	var storedBranch int64
	if err := db.QueryRowContext(ctx, `SELECT branch_id FROM pos_terminals WHERE id = ?`, created.GetTerminalId()).Scan(&storedBranch); err != nil {
		t.Fatalf("query stored branch: %v", err)
	}
	if storedBranch != branchA {
		t.Fatalf("stored branch_id = %d, want %d", storedBranch, branchA)
	}
}
