package api

import (
	"context"
	"database/sql"
	"net/http"
	"strconv"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/inventory/internal/application"
	"github.com/voxire/onion/internal/modules/erp/inventory/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/inventory/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
	erpinventoryv1 "github.com/voxire/voxie/gen/go/erp/inventory/v1"
)

func insertInventoryWarehouse(t *testing.T, db *sql.DB, businessID int64, name string) int64 {
	t.Helper()
	result, err := db.ExecContext(context.Background(),
		`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, ?, 1)`,
		businessID, businessID, name)
	if err != nil {
		t.Fatalf("insert warehouse: %v", err)
	}
	id, err := result.LastInsertId()
	if err != nil {
		t.Fatalf("read warehouse id: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(), "DELETE FROM erp_warehouses WHERE id = ?", id)
	})
	return id
}

type warehouseFixture struct {
	db        *sql.DB
	api       *InventoryAPI
	ctx       context.Context
	productID int64
}

func newWarehouseFixture(t *testing.T, businessID int64, suffix string) warehouseFixture {
	t.Helper()
	db := testutil.OpenDB(t)
	productID := insertInventoryRegressionProduct(t, db, businessID, businessID, suffix)
	ctx := inventoryRegressionContext(t, db, businessID, 7)
	registerInventoryProductCleanup(t, db, businessID, productID)
	return warehouseFixture{
		db:        db,
		api:       NewInventoryAPI(application.NewService(ctx, infrastructure.NewRepository(db))),
		ctx:       ctx,
		productID: productID,
	}
}

func (f warehouseFixture) adjust(change float64, txType domain.InventoryTransactionType, warehouseID int64) error {
	req := &erpinventoryv1.AdjustInventoryRequest{
		ProductId: testutil.Int64Ptr(f.productID),
		Change:    testutil.Float64Ptr(change),
		Type:      string(txType),
	}
	if warehouseID != 0 {
		req.WarehouseId = testutil.Int64Ptr(warehouseID)
	}
	_, err := f.api.AdjustInventory(f.ctx, req)
	return err
}

func (f warehouseFixture) levels(t *testing.T) []*erpinventoryv1.StockLevel {
	t.Helper()
	resp, err := f.api.ListStockLevels(f.ctx, &erpinventoryv1.ListStockLevelsRequest{ProductIds: strconv.FormatInt(f.productID, 10)})
	if err != nil {
		t.Fatalf("ListStockLevels: %v", err)
	}
	return resp.Items
}

func TestAdjustWithoutWarehouseUsesTheOnlyWarehouse(t *testing.T) {
	f := newWarehouseFixture(t, 995911, "one-warehouse")
	warehouseID := insertInventoryWarehouse(t, f.db, 995911, "Hamra Cafe")

	if err := f.adjust(8, domain.InventoryTypePurchase, 0); err != nil {
		t.Fatalf("adjust: %v", err)
	}

	levels := f.levels(t)
	if len(levels) != 1 || levels[0].LocationKind != domain.LocationKindWarehouse ||
		levels[0].WarehouseId != warehouseID || levels[0].OnHand != 8 {
		t.Fatalf("levels = %+v, want 8 in warehouse %d", levels, warehouseID)
	}
}

func TestAdjustRequiresAWarehouseWhenThereAreSeveral(t *testing.T) {
	f := newWarehouseFixture(t, 995912, "two-warehouses")
	insertInventoryWarehouse(t, f.db, 995912, "Hamra Cafe")
	marMikhael := insertInventoryWarehouse(t, f.db, 995912, "Mar Mikhael Cafe")

	if status := inventoryRegressionErrorStatus(f.adjust(5, domain.InventoryTypePurchase, 0)); status != http.StatusBadRequest {
		t.Fatalf("adjust without warehouse: status %d, want 400", status)
	}
	if err := f.adjust(5, domain.InventoryTypePurchase, marMikhael); err != nil {
		t.Fatalf("adjust Mar Mikhael: %v", err)
	}
	levels := f.levels(t)
	if len(levels) != 1 || levels[0].WarehouseId != marMikhael || levels[0].LocationName != "Mar Mikhael Cafe" {
		t.Fatalf("levels = %+v, want stock only in Mar Mikhael Cafe", levels)
	}
}

func TestAdjustRefusesAnotherBusinessWarehouse(t *testing.T) {
	f := newWarehouseFixture(t, 995913, "foreign-warehouse")
	insertInventoryWarehouse(t, f.db, 995913, "Own")
	foreign := insertInventoryWarehouse(t, f.db, 995914, "Someone else's")

	if status := inventoryRegressionErrorStatus(f.adjust(5, domain.InventoryTypePurchase, foreign)); status != http.StatusNotFound {
		t.Fatalf("status %d, want 404", status)
	}
	if levels := f.levels(t); len(levels) != 0 {
		t.Fatalf("levels = %+v, want nothing written", levels)
	}
}

func TestAdjustmentCanLowerStockWithoutBeingWaste(t *testing.T) {
	f := newWarehouseFixture(t, 995915, "negative-adjustment")
	warehouseID := insertInventoryWarehouse(t, f.db, 995915, "Hamra Cafe")
	if err := f.adjust(10, domain.InventoryTypePurchase, warehouseID); err != nil {
		t.Fatalf("seed: %v", err)
	}

	if err := f.adjust(-4, domain.InventoryTypeAdjustment, warehouseID); err != nil {
		t.Fatalf("negative adjustment: %v", err)
	}
	if got := inventoryRegressionDecimal(t, f.db, "SELECT stock_quantity FROM erp_products WHERE id = ?", f.productID); got != 6 {
		t.Fatalf("stock = %v, want 6", got)
	}
	var entryType string
	if err := f.db.QueryRow("SELECT entry_type FROM stock_ledger WHERE product_id = ? ORDER BY id DESC LIMIT 1", f.productID).Scan(&entryType); err != nil {
		t.Fatal(err)
	}
	if entryType != string(domain.InventoryTypeAdjustment) {
		t.Fatalf("ledger entry = %q, want adjustment", entryType)
	}

	if status := inventoryRegressionErrorStatus(f.adjust(-1, domain.InventoryTypeWaste, warehouseID)); status != http.StatusBadRequest {
		t.Fatalf("negative waste: status %d, want 400", status)
	}
	if status := inventoryRegressionErrorStatus(f.adjust(-7, domain.InventoryTypeAdjustment, warehouseID)); status != http.StatusConflict {
		t.Fatalf("below zero: status %d, want 409", status)
	}
}

func TestStockWithNoWarehouseIsReportedAsUnassigned(t *testing.T) {
	f := newWarehouseFixture(t, 995916, "no-warehouse")

	if err := f.adjust(3, domain.InventoryTypePurchase, 0); err != nil {
		t.Fatalf("adjust: %v", err)
	}
	levels := f.levels(t)
	if len(levels) != 1 || levels[0].LocationKind != domain.LocationKindUnassigned || levels[0].WarehouseId != 0 {
		t.Fatalf("levels = %+v, want one unassigned row", levels)
	}
}

func TestStockLevelsOnlyReturnTheCallersProducts(t *testing.T) {
	f := newWarehouseFixture(t, 995917, "levels-scope")
	other := newWarehouseFixture(t, 995918, "levels-scope-other")
	if err := other.adjust(9, domain.InventoryTypePurchase, 0); err != nil {
		t.Fatalf("seed other business: %v", err)
	}

	resp, err := f.api.ListStockLevels(f.ctx, &erpinventoryv1.ListStockLevelsRequest{ProductIds: strconv.FormatInt(other.productID, 10)})
	if err != nil {
		t.Fatalf("ListStockLevels: %v", err)
	}
	if len(resp.Items) != 0 {
		t.Fatalf("returned another business's stock: %+v", resp.Items)
	}
}
