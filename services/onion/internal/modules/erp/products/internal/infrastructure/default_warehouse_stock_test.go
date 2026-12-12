package infrastructure_test

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/internal/stock"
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

// Opening stock goes into the warehouse chosen on the create form, over the
// ERP Settings default.
func TestCreateProduct_OpeningStockLandsInTheChosenWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	const main int64 = 1
	testutil.SetDefaultWarehouse(t, db, testutil.BusinessID, defaultWarehouseForStock)

	id, err := repo.CreateProduct(context.Background(), testutil.BusinessID, domain.ProductInput{
		Name: "Chosen warehouse stock", SKU: fmt.Sprintf("CHOSENWH-%d", time.Now().UnixNano()),
		StockQuantity: 4, IsActive: true, TrackInventory: true, OpeningWarehouseID: main,
	})
	if err != nil {
		t.Fatalf("CreateProduct: %v", err)
	}
	t.Cleanup(func() { _ = repo.DeleteProduct(context.Background(), testutil.BusinessID, id) })

	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, main); got != 4 {
		t.Errorf("on hand at the chosen warehouse = %v, want 4", got)
	}
	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, defaultWarehouseForStock); got != 0 {
		t.Errorf("on hand at the default warehouse = %v, want 0", got)
	}
}

// A warehouse the business does not own is refused as not found, and the
// product is not created.
func TestCreateProduct_RefusesAWarehouseOfAnotherBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	res, err := db.ExecContext(ctx,
		`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, 'Foreign opening warehouse', TRUE)`,
		testutil.BusinessID+900000, testutil.BusinessID+900000)
	if err != nil {
		t.Fatalf("insert warehouse: %v", err)
	}
	foreign, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("warehouse id: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM erp_warehouses WHERE id = ?`, foreign) })

	sku := fmt.Sprintf("FOREIGNWH-%d", time.Now().UnixNano())
	_, err = repo.CreateProduct(ctx, testutil.BusinessID, domain.ProductInput{
		Name: "Foreign warehouse stock", SKU: sku,
		StockQuantity: 4, IsActive: true, TrackInventory: true, OpeningWarehouseID: foreign,
	})
	if !errors.Is(err, stock.ErrWarehouseNotFound) {
		t.Fatalf("CreateProduct error = %v, want stock.ErrWarehouseNotFound", err)
	}
	var count int
	if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM erp_products WHERE business_id = ? AND sku = ?`, testutil.BusinessID, sku).Scan(&count); err != nil {
		t.Fatalf("count products: %v", err)
	}
	if count != 0 {
		t.Errorf("products created = %d, want 0", count)
	}
}
