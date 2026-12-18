package main

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

func TestMenuTenancyValidators_RejectForeignOwnerIDCollision(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991201
	)
	suffix := time.Now().UnixNano()

	// Seed Business B rows whose owner_id happens to equal businessA (simulating
	// a user whose user_id equals another tenant's business_id).
	posLocRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessA, businessB, fmt.Sprintf("Foreign POS Loc %d", suffix))
	if err != nil {
		t.Fatalf("insert pos_locations: %v", err)
	}
	posLocID, err := posLocRes.LastInsertId()
	if err != nil {
		t.Fatalf("pos_locations id: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, posLocID) })

	hrLocRes, err := db.ExecContext(ctx,
		`INSERT INTO hr_locations (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		businessA, businessB, fmt.Sprintf("Foreign HR Loc %d", suffix))
	if err != nil {
		t.Fatalf("insert hr_locations: %v", err)
	}
	hrLocID, err := hrLocRes.LastInsertId()
	if err != nil {
		t.Fatalf("hr_locations id: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM hr_locations WHERE id = ?`, hrLocID) })

	tableRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_tables (owner_id, business_id, location_id, name, capacity, status) VALUES (?, ?, ?, ?, 4, 'available')`,
		businessA, businessB, posLocID, fmt.Sprintf("Foreign T %d", suffix))
	if err != nil {
		t.Fatalf("insert pos_tables: %v", err)
	}
	tableID, err := tableRes.LastInsertId()
	if err != nil {
		t.Fatalf("pos_tables id: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_tables WHERE id = ?`, tableID) })

	itemRes, err := db.ExecContext(ctx,
		`INSERT INTO erp_products (owner_id, business_id, sku, name, sale_price, is_active) VALUES (?, ?, ?, ?, 9.50, TRUE)`,
		businessA, businessB, fmt.Sprintf("SKU-TENANT-%d", suffix), "Foreign Item")
	if err != nil {
		t.Fatalf("insert erp_products: %v", err)
	}
	itemID, err := itemRes.LastInsertId()
	if err != nil {
		t.Fatalf("erp_products id: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM erp_products WHERE id = ?`, itemID) })

	validateLoc := newMenuLocationValidator(db)
	validateTable := newMenuTableValidator(db)
	validateItem := newMenuItemValidator(db)

	if err := validateLoc(ctx, businessA, posLocID); err == nil {
		t.Fatalf("expected validateMenuLocation to reject business B pos_location with owner_id=%d", businessA)
	}
	if err := validateLoc(ctx, businessA, hrLocID); err == nil {
		t.Fatalf("expected validateMenuLocation to reject business B hr_location with owner_id=%d", businessA)
	}
	if err := validateTable(ctx, businessA, tableID); err == nil {
		t.Fatalf("expected validateMenuTable to reject business B table with owner_id=%d", businessA)
	}
	if err := validateItem(ctx, businessA, itemID); err == nil {
		t.Fatalf("expected validateMenuItem to reject business B product with owner_id=%d", businessA)
	}

	// Same-business checks and zero optional IDs still pass.
	if err := validateLoc(ctx, businessB, posLocID); err != nil {
		t.Fatalf("expected business B pos_location to pass: %v", err)
	}
	if err := validateLoc(ctx, businessB, hrLocID); err != nil {
		t.Fatalf("expected business B hr_location to pass: %v", err)
	}
	if err := validateTable(ctx, businessB, tableID); err != nil {
		t.Fatalf("expected business B table to pass: %v", err)
	}
	if err := validateItem(ctx, businessB, itemID); err != nil {
		t.Fatalf("expected business B product to pass: %v", err)
	}
	if err := validateLoc(ctx, businessA, 0); err != nil {
		t.Fatalf("expected zero location to pass: %v", err)
	}
	if err := validateTable(ctx, businessA, 0); err != nil {
		t.Fatalf("expected zero table to pass: %v", err)
	}
	if err := validateItem(ctx, businessA, 0); err != nil {
		t.Fatalf("expected zero item to pass: %v", err)
	}
}
