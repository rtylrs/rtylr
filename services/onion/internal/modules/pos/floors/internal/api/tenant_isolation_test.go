package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/floors/internal/application"
	"github.com/voxire/onion/internal/modules/pos/floors/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	posfloorv1 "github.com/voxire/voxie/gen/go/pos/floor/v1"
)

func TestFloors_TwoBusinesses_RejectsForeignBranchID(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991207
		branchA   int64 = 3001
	)

	res, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessB, businessB, fmt.Sprintf("FloorTenantBBranch-%d", time.Now().UnixNano()))
	if err != nil {
		t.Fatalf("insert branch B: %v", err)
	}
	branchB, _ := res.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, branchB) })

	floorAPI := NewFloorAPI(application.NewService(ctx, infrastructure.NewRepository(db)))
	ctxA := auth.WithAuthUser(ctx, &auth.AuthUser{
		UserID:     testutil.OwnerID,
		BusinessID: businessA,
	})

	sortOrder := int32(1)
	_, err = floorAPI.CreateFloor(ctxA, &posfloorv1.CreateFloorRequest{
		BranchId:  testutil.Int64Ptr(branchB),
		Name:      "Foreign Floor",
		SortOrder: &sortOrder,
	})
	var apiErr *onekiterrors.Error
	if !errors.As(err, &apiErr) || int(apiErr.GetStatusCode()) != http.StatusNotFound || apiErr.Error() != "Location not found" {
		t.Fatalf("CreateFloor expected 404 Location not found, got %v", err)
	}

	created, err := floorAPI.CreateFloor(ctxA, &posfloorv1.CreateFloorRequest{
		BranchId:  testutil.Int64Ptr(branchA),
		Name:      "Own Floor",
		SortOrder: &sortOrder,
	})
	if err != nil {
		t.Fatalf("same-business CreateFloor failed: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_floors WHERE id = ?`, created.GetFloorId()) })
}
