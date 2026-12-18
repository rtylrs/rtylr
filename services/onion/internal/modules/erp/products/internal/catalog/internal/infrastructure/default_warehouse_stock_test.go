package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/products/internal/catalog/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/products/internal/catalog/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// A stock change made from the POS menu editor lands in the ERP Settings
// default warehouse instead of the hidden unassigned location.
func TestMenuUpdate_StockLandsInTheDefaultWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	const secondary int64 = 2
	testutil.SetDefaultWarehouse(t, db, testutil.BusinessID, secondary)

	id, err := repo.QuickCreate(ctx, testutil.BusinessID, domain.MenuItemInput{
		Name: "Menu default warehouse", SKU: fmt.Sprintf("MENU-DEFWH-%d", time.Now().UnixNano()), SalePrice: 4,
	})
	if err != nil {
		t.Fatalf("QuickCreate: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM stock_ledger WHERE business_id = ? AND product_id = ?", testutil.BusinessID, id)
		_, _ = db.ExecContext(ctx, "DELETE FROM inventory_cost_layers WHERE business_id = ? AND product_id = ?", testutil.BusinessID, id)
		_, _ = db.ExecContext(ctx, "DELETE FROM stock_levels WHERE business_id = ? AND product_id = ?", testutil.BusinessID, id)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE business_id = ? AND id = ?", testutil.BusinessID, id)
	})

	// The price changes too: Update reports a save that changes no column in
	// the same second as the last one as not found.
	if err := repo.Update(ctx, testutil.BusinessID, id, domain.MenuItemUpdateInput{
		Name: "Menu default warehouse", SalePrice: 5, Stock: 7, IsActive: true,
	}); err != nil {
		t.Fatalf("Update: %v", err)
	}

	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, secondary); got != 7 {
		t.Errorf("on hand at the default warehouse = %v, want 7", got)
	}
	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, 0); got != 0 {
		t.Errorf("on hand not assigned to a warehouse = %v, want 0", got)
	}
}
