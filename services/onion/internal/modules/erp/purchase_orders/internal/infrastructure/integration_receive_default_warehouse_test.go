package infrastructure_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// A received purchase order lands in the default warehouse chosen in ERP
// Settings. Before, it always went to the hidden native location, so the stock
// showed as "Not assigned to a warehouse" and no warehouse stock take saw it.
func TestReceivePurchaseOrder_LandsInTheDefaultWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	const secondary int64 = 2
	testutil.SetDefaultWarehouse(t, db, testutil.OwnerID, secondary)

	productID := newReceiveTestProduct(t, db, "default-warehouse", 1.00)
	poID, err := repo.CreatePurchaseOrder(ctx, testutil.OwnerID, domain.PurchaseOrderInput{
		SupplierID: fixtureSupplierID,
		PONumber:   "PO-DEFAULT-WAREHOUSE-001",
		Items:      []domain.PurchaseOrderItemInput{{ProductID: productID, QuantityOrdered: 6, UnitCost: 2.0}},
	}, testutil.OwnerID)
	if err != nil {
		t.Fatalf("CreatePurchaseOrder: %v", err)
	}
	items, err := repo.GetPurchaseOrderItems(ctx, poID)
	if err != nil {
		t.Fatalf("GetPurchaseOrderItems: %v", err)
	}
	if err := repo.ReceivePurchaseOrder(ctx, testutil.OwnerID, poID, testutil.OwnerID, 0, []domain.PurchaseOrderItem{{
		ID: items[0].ID, PurchaseOrderID: poID, ProductID: productID, QuantityOrdered: 6, QuantityReceived: 6,
	}}); err != nil {
		t.Fatalf("ReceivePurchaseOrder: %v", err)
	}

	if got := testutil.OnHandAt(t, db, testutil.OwnerID, productID, secondary); got != 6 {
		t.Errorf("on hand at the default warehouse = %v, want 6", got)
	}
	if got := testutil.OnHandAt(t, db, testutil.OwnerID, productID, 0); got != 0 {
		t.Errorf("on hand not assigned to a warehouse = %v, want 0", got)
	}
}
