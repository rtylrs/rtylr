package infrastructure_test

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/internal/stock"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

func newReceiveWarehouseOrder(t *testing.T, repo *infrastructure.Repository, productID int64, number string) (int64, domain.PurchaseOrderItem) {
	t.Helper()
	ctx := context.Background()
	poID, err := repo.CreatePurchaseOrder(ctx, testutil.OwnerID, domain.PurchaseOrderInput{
		SupplierID: fixtureSupplierID,
		PONumber:   number,
		Items:      []domain.PurchaseOrderItemInput{{ProductID: productID, QuantityOrdered: 5, UnitCost: 2.0}},
	}, testutil.OwnerID)
	if err != nil {
		t.Fatalf("CreatePurchaseOrder: %v", err)
	}
	items, err := repo.GetPurchaseOrderItems(ctx, poID)
	if err != nil {
		t.Fatalf("GetPurchaseOrderItems: %v", err)
	}
	return poID, domain.PurchaseOrderItem{
		ID: items[0].ID, PurchaseOrderID: poID, ProductID: productID, QuantityOrdered: 5, QuantityReceived: 5,
	}
}

// The warehouse chosen while receiving wins over the ERP Settings default.
func TestReceivePurchaseOrder_LandsInTheChosenWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	const main, secondary int64 = 1, 2
	testutil.SetDefaultWarehouse(t, db, testutil.OwnerID, secondary)

	productID := newReceiveTestProduct(t, db, "chosen-warehouse", 1.00)
	poID, line := newReceiveWarehouseOrder(t, repo, productID, "PO-CHOSEN-WAREHOUSE-001")
	if err := repo.ReceivePurchaseOrder(context.Background(), testutil.OwnerID, poID, testutil.OwnerID, main, []domain.PurchaseOrderItem{line}); err != nil {
		t.Fatalf("ReceivePurchaseOrder: %v", err)
	}

	if got := testutil.OnHandAt(t, db, testutil.OwnerID, productID, main); got != 5 {
		t.Errorf("on hand at the chosen warehouse = %v, want 5", got)
	}
	if got := testutil.OnHandAt(t, db, testutil.OwnerID, productID, secondary); got != 0 {
		t.Errorf("on hand at the default warehouse = %v, want 0", got)
	}
}

// Another business's warehouse is refused as not found, and nothing is
// received: no stock moves and the order stays open.
func TestReceivePurchaseOrder_RefusesAnotherBusinessesWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	res, err := db.ExecContext(ctx,
		`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, 'Foreign receive warehouse', TRUE)`,
		testutil.OwnerID+900000, testutil.OwnerID+900000)
	if err != nil {
		t.Fatalf("insert foreign warehouse: %v", err)
	}
	foreign, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("foreign warehouse id: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM erp_warehouses WHERE id = ?`, foreign) })

	productID := newReceiveTestProduct(t, db, "foreign-warehouse", 1.00)
	poID, line := newReceiveWarehouseOrder(t, repo, productID, "PO-FOREIGN-WAREHOUSE-001")
	err = repo.ReceivePurchaseOrder(ctx, testutil.OwnerID, poID, testutil.OwnerID, foreign, []domain.PurchaseOrderItem{line})
	if !errors.Is(err, stock.ErrWarehouseNotFound) {
		t.Fatalf("ReceivePurchaseOrder error = %v, want stock.ErrWarehouseNotFound", err)
	}

	if got := stockOnHand(t, db, productID); got != 0 {
		t.Errorf("on hand after a refused receipt = %v, want 0", got)
	}
	status, err := repo.GetPurchaseOrderStatus(ctx, testutil.OwnerID, poID)
	if err != nil {
		t.Fatalf("GetPurchaseOrderStatus: %v", err)
	}
	if status == string(domain.POStatusReceived) || status == string(domain.POStatusPartial) {
		t.Errorf("status = %q after a refused receipt, want it unchanged", status)
	}
}
