package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

// Stock received at the POS with no branch (branch 0) lands in the ERP
// Settings default warehouse instead of the hidden unassigned location.
func TestStockMovements_NoBranchLandsInTheDefaultWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := configuredStockRepository(db)
	ctx := context.Background()
	const secondary int64 = 2
	testutil.SetDefaultWarehouse(t, db, fixtureBusinessID, secondary)

	res, err := db.ExecContext(ctx, `
		INSERT INTO erp_products (owner_id, business_id, name, sku, cost_price, sale_price, is_active, track_inventory)
		VALUES (?, ?, 'POS no branch default warehouse', ?, 1, 2, TRUE, TRUE)`,
		fixtureOwnerID, fixtureBusinessID, fmt.Sprintf("POS-DEFWH-%d", time.Now().UnixNano()))
	if err != nil {
		t.Fatalf("insert product: %v", err)
	}
	productID, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("product id: %v", err)
	}
	t.Cleanup(func() {
		for _, table := range []string{"stock_ledger", "inventory_cost_layers", "stock_levels", "pos_stock_movements"} {
			_, _ = db.ExecContext(ctx, "DELETE FROM "+table+" WHERE business_id = ? AND product_id = ?", fixtureBusinessID, productID)
		}
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE business_id = ? AND id = ?", fixtureBusinessID, productID)
	})

	if _, err := repo.CreateMovement(ctx, fixtureBusinessID, 0, productID, "receive", 10, nil, nil, nil, nil); err != nil {
		t.Fatalf("CreateMovement: %v", err)
	}

	if got := testutil.OnHandAt(t, db, fixtureBusinessID, productID, secondary); got != 10 {
		t.Errorf("on hand at the default warehouse = %v, want 10", got)
	}
	if got := testutil.OnHandAt(t, db, fixtureBusinessID, productID, 0); got != 0 {
		t.Errorf("on hand not assigned to a warehouse = %v, want 0", got)
	}
}
