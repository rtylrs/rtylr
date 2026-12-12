package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/products/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/products/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

const defaultWarehouseForStock int64 = 2

func newDefaultWarehouseProduct(t *testing.T, repo *infrastructure.Repository, opening float64) int64 {
	t.Helper()
	ctx := context.Background()
	id, err := repo.CreateProduct(ctx, testutil.BusinessID, domain.ProductInput{
		Name: "Default warehouse stock", SKU: fmt.Sprintf("DEFWH-%d", time.Now().UnixNano()),
		StockQuantity: opening, IsActive: true, TrackInventory: true,
	})
	if err != nil {
		t.Fatalf("CreateProduct: %v", err)
	}
	t.Cleanup(func() { _ = repo.DeleteProduct(ctx, testutil.BusinessID, id) })
	return id
}

// Opening stock on a new product goes to the ERP Settings default warehouse.
func TestCreateProduct_OpeningStockLandsInTheDefaultWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	testutil.SetDefaultWarehouse(t, db, testutil.BusinessID, defaultWarehouseForStock)

	id := newDefaultWarehouseProduct(t, repo, 12)

	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, defaultWarehouseForStock); got != 12 {
		t.Errorf("on hand at the default warehouse = %v, want 12", got)
	}
	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, 0); got != 0 {
		t.Errorf("on hand not assigned to a warehouse = %v, want 0", got)
	}
}

// Editing a product's stock total settles the difference in the default
// warehouse.
func TestUpdateProduct_StockEditLandsInTheDefaultWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	testutil.SetDefaultWarehouse(t, db, testutil.BusinessID, defaultWarehouseForStock)
	id := newDefaultWarehouseProduct(t, repo, 0)

	if err := repo.UpdateProduct(context.Background(), testutil.BusinessID, id, domain.ProductInput{
		Name: "Default warehouse stock", IsActive: true, TrackInventory: true,
		StockQuantity: 9, StockQuantitySet: true,
	}); err != nil {
		t.Fatalf("UpdateProduct: %v", err)
	}

	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, defaultWarehouseForStock); got != 9 {
		t.Errorf("on hand at the default warehouse = %v, want 9", got)
	}
	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, 0); got != 0 {
		t.Errorf("on hand not assigned to a warehouse = %v, want 0", got)
	}
}
