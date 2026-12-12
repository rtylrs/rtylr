package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	onekithttp "github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	erppurchaseorderv1 "github.com/voxire/voxie/gen/go/erp/purchase_order/v1"
)

func receivingOwnerContext() context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID: testutil.BusinessID, BusinessID: testutil.BusinessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: testutil.BusinessID, IsOwner: true, AuthorizationVersion: 1,
			Apps: []authorization.EffectiveAppAccess{{
				AppID: authorization.AppERP, Licensed: true, HasAccess: true,
				Permissions: []string{"erp:purchasing:create"},
			}},
		},
	})
}

// receiveThroughAPI creates a one-line order and receives all of it through
// the status endpoint, sending warehouseID when it is not nil.
func receiveThroughAPI(t *testing.T, warehouseID *int64) (productID int64, err error) {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	res, insertErr := db.ExecContext(ctx, `
		INSERT INTO erp_products (owner_id, business_id, name, sku, cost_price, sale_price, is_active, track_inventory)
		VALUES (?, ?, 'API receive warehouse', ?, 1, 2, TRUE, TRUE)`,
		testutil.BusinessID, testutil.BusinessID, fmt.Sprintf("API-RCV-WH-%d", time.Now().UnixNano()))
	if insertErr != nil {
		t.Fatalf("insert product: %v", insertErr)
	}
	productID, _ = res.LastInsertId()
	t.Cleanup(func() {
		for _, table := range []string{"stock_ledger", "inventory_cost_layers", "stock_levels"} {
			_, _ = db.ExecContext(ctx, "DELETE FROM "+table+" WHERE business_id = ? AND product_id = ?", testutil.BusinessID, productID)
		}
		_, _ = db.ExecContext(ctx, `DELETE o FROM erp_purchase_orders o JOIN erp_purchase_order_items i ON i.purchase_order_id = o.id
			WHERE o.owner_id = ? AND i.product_id = ?`, testutil.BusinessID, productID)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_purchase_order_items WHERE product_id = ?", productID)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE business_id = ? AND id = ?", testutil.BusinessID, productID)
	})

	repo := infrastructure.NewRepository(db)
	poID, createErr := repo.CreatePurchaseOrder(ctx, testutil.BusinessID, domain.PurchaseOrderInput{
		SupplierID: 5101, PONumber: fmt.Sprintf("PO-API-WH-%d", time.Now().UnixNano()),
		Items: []domain.PurchaseOrderItemInput{{ProductID: productID, QuantityOrdered: 3, UnitCost: 1}},
	}, testutil.BusinessID)
	if createErr != nil {
		t.Fatalf("CreatePurchaseOrder: %v", createErr)
	}
	items, itemsErr := repo.GetPurchaseOrderItems(ctx, poID)
	if itemsErr != nil {
		t.Fatalf("GetPurchaseOrderItems: %v", itemsErr)
	}

	_, err = NewPurchaseOrderAPI(newPurchaseOrderTestService(db)).UpdatePurchaseOrderStatus(receivingOwnerContext(),
		&erppurchaseorderv1.UpdatePurchaseOrderStatusRequest{Id: poID, Body: &erppurchaseorderv1.UpdatePurchaseOrderStatusBody{
			Status:      string(domain.POStatusReceived),
			WarehouseId: warehouseID,
			Items: []*erppurchaseorderv1.PurchaseOrderItem{{
				Id: items[0].ID, PurchaseOrderId: poID, ProductId: productID, QuantityOrdered: 3, QuantityReceived: 3,
			}},
		}})
	return productID, err
}

// The warehouse picked on the receiving screen reaches the stock write.
func TestUpdatePurchaseOrderStatus_ReceivesIntoTheRequestedWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	const main, secondary int64 = 1, 2
	testutil.SetDefaultWarehouse(t, db, testutil.BusinessID, secondary)

	productID, err := receiveThroughAPI(t, testutil.Int64Ptr(main))
	if err != nil {
		t.Fatalf("UpdatePurchaseOrderStatus: %v", err)
	}
	if got := testutil.OnHandAt(t, db, testutil.BusinessID, productID, main); got != 3 {
		t.Errorf("on hand at the requested warehouse = %v, want 3", got)
	}
}

// A warehouse id the business does not own answers 404, as an unknown one.
func TestUpdatePurchaseOrderStatus_UnknownWarehouseIsNotFound(t *testing.T) {
	_, err := receiveThroughAPI(t, testutil.Int64Ptr(999999999))
	var oneKitErr *onekithttp.Error
	if !errors.As(err, &oneKitErr) || int(oneKitErr.GetStatusCode()) != http.StatusNotFound {
		t.Fatalf("error = %v, want a 404", err)
	}
}
