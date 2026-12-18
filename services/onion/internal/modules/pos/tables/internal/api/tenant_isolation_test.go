package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/tables/internal/application"
	"github.com/voxire/onion/internal/modules/pos/tables/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	postablev1 "github.com/voxire/voxie/gen/go/pos/table/v1"
)

func TestTables_TwoBusinesses_RejectsForeignLocationID(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991205
		locA      int64 = 3001
	)

	res, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessB, businessB, fmt.Sprintf("TableTenantBBranch-%d", time.Now().UnixNano()))
	if err != nil {
		t.Fatalf("insert location B: %v", err)
	}
	locB, _ := res.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, locB) })

	tableAPI := NewTableAPI(application.NewService(ctx, infrastructure.NewRepository(db)))
	ctxA := auth.WithAuthUser(ctx, &auth.AuthUser{
		UserID:     testutil.OwnerID,
		BusinessID: businessA,
	})

	seats := int32(4)
	_, err = tableAPI.CreateTable(ctxA, &postablev1.CreateTableRequest{
		LocationId: &locB,
		Label:      "Foreign Loc Table",
		Seats:      &seats,
	})
	var apiErr *onekiterrors.Error
	if !errors.As(err, &apiErr) || int(apiErr.GetStatusCode()) != http.StatusNotFound || apiErr.Error() != "Location not found" {
		t.Fatalf("CreateTable expected 404 Location not found, got %v", err)
	}

	locACopy := locA
	created, err := tableAPI.CreateTable(ctxA, &postablev1.CreateTableRequest{
		LocationId: &locACopy,
		Label:      "Own Loc Table",
		Seats:      &seats,
	})
	if err != nil {
		t.Fatalf("same-business CreateTable failed: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_tables WHERE id = ?`, created.GetTableId()) })

	_, err = tableAPI.UpdateTable(ctxA, &postablev1.UpdateTableRequest{
		Id: created.GetTableId(),
		Body: &postablev1.UpdateTableBody{
			LocationId: &locB,
			Label:      "Moved To Foreign Loc",
			Seats:      &seats,
			Status:     "available",
		},
	})
	if !errors.As(err, &apiErr) || int(apiErr.GetStatusCode()) != http.StatusNotFound || apiErr.Error() != "Location not found" {
		t.Fatalf("UpdateTable expected 404 Location not found, got %v", err)
	}

	var storedLoc int64
	if err := db.QueryRowContext(ctx, `SELECT location_id FROM pos_tables WHERE id = ?`, created.GetTableId()).Scan(&storedLoc); err != nil {
		t.Fatalf("query stored location: %v", err)
	}
	if storedLoc != locA {
		t.Fatalf("stored location_id = %d, want %d", storedLoc, locA)
	}
}
