package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/application"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	erppurchaseorderv1 "github.com/voxire/voxie/gen/go/erp/purchase_order/v1"
	pospurchaseorderv1 "github.com/voxire/voxie/gen/go/pos/purchase_order/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	cases := []testutil.DirectAuthorizationCase{
		{Name: "pos register lists open purchase orders", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			api := &POSPurchaseOrderAPI{Service: application.NewRegisterService(infrastructure.NewRepository(testutil.DirectAuthorizationDB(ctx)))}
			return api.ListRegisterOpenPurchaseOrders(ctx, &pospurchaseorderv1.ListRegisterOpenPurchaseOrdersRequest{LocationId: 3001, SupplierId: 5101})
		}},
		{Name: "erp purchasing view", App: authorization.AppERP, Permission: "erp:purchasing:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewPurchaseOrderAPI(newPurchaseOrderTestService(testutil.DirectAuthorizationDB(ctx))).ListPurchaseOrders(ctx, nil)
			return response, err
		}},
		{Name: "erp purchasing create", App: authorization.AppERP, Permission: "erp:purchasing:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewPurchaseOrderAPI(newPurchaseOrderTestService(testutil.DirectAuthorizationDB(ctx))).CreatePurchaseOrder(ctx, &erppurchaseorderv1.CreatePurchaseOrderRequest{SupplierId: testutil.Int64Ptr(5101), PoNumber: "AUTH-PROBE", Items: []*erppurchaseorderv1.CreatePurchaseOrderItemRequest{{ProductId: testutil.Int64Ptr(5201), QuantityOrdered: 1, UnitCost: 5}}})
			return response, err
		}},
		{Name: "erp purchasing approve", App: authorization.AppERP, Permission: "erp:purchasing:approve", Call: func(ctx context.Context) (any, error) {
			response, err := NewPurchaseOrderAPI(newPurchaseOrderTestService(testutil.DirectAuthorizationDB(ctx))).ApprovePurchaseOrder(ctx, &erppurchaseorderv1.ApprovePurchaseOrderRequest{Id: 7301})
			return response, err
		}},
	}
	testutil.RunDirectAuthorizationCases(t, cases)
}
