package api

import (
	"context"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/application"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	pospurchaseorderv1 "github.com/voxire/voxie/gen/go/pos/purchase_order/v1"
)

// POSPurchaseOrderAPI serves a supplier's open purchase orders to the POS
// Register under Use the Register, so a cashier with only the POS can confirm
// what arrived. It returns products and quantities, never costs.
type POSPurchaseOrderAPI struct {
	Service *application.RegisterService
	Gate    *posoperator.Gate
}

func (a *POSPurchaseOrderAPI) ListRegisterOpenPurchaseOrders(ctx context.Context, req *pospurchaseorderv1.ListRegisterOpenPurchaseOrdersRequest) (*pospurchaseorderv1.ListRegisterOpenPurchaseOrdersResponse, error) {
	businessID, _, err := a.Gate.AuthorizeRead(ctx, req.GetLocationId())
	if err != nil {
		return nil, err
	}
	orders, hasMore, err := a.Service.ListOpenPurchaseOrders(ctx, businessID, req.GetSupplierId(), req.GetLocationId(), int64(req.GetPage()), int64(req.GetPageSize()))
	if err != nil {
		logger.Ctx(ctx).Error("pos register could not list open purchase orders", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list open purchase orders")
	}
	out := make([]*pospurchaseorderv1.RegisterPurchaseOrder, 0, len(orders))
	for _, o := range orders {
		order := &pospurchaseorderv1.RegisterPurchaseOrder{Id: o.ID, PoNumber: o.PONumber, Items: make([]*pospurchaseorderv1.RegisterPurchaseOrderItem, 0, len(o.Items))}
		if o.ExpectedDelivery != nil {
			order.ExpectedDelivery = o.ExpectedDelivery.Format(time.DateOnly)
		}
		for _, item := range o.Items {
			expected, err := item.QuantityExpected()
			if err != nil {
				logger.Ctx(ctx).Error("pos register read a bad purchase order quantity", logger.Any("business_id", businessID), logger.Error(err))
				return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list open purchase orders")
			}
			order.Items = append(order.Items, &pospurchaseorderv1.RegisterPurchaseOrderItem{
				Id:               item.ID,
				ProductId:        item.ProductID,
				ProductName:      item.ProductName,
				Unit:             item.Unit,
				QuantityOrdered:  item.QuantityOrdered,
				QuantityReceived: item.QuantityReceived,
				QuantityExpected: expected,
			})
		}
		out = append(out, order)
	}
	return &pospurchaseorderv1.ListRegisterOpenPurchaseOrdersResponse{PurchaseOrders: out, HasMore: hasMore}, nil
}
