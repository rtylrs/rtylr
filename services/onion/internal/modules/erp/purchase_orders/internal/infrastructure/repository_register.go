package infrastructure

import (
	"context"
	"database/sql"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
)

// ListRegisterOpenPurchaseOrders returns a page of the supplier's open orders
// in the business for the till's location, each with its lines. The page is
// at most 20 orders, so each order's lines are read on their own.
func (r *Repository) ListRegisterOpenPurchaseOrders(ctx context.Context, businessID, supplierID, locationID int64, limit, offset int) ([]domain.RegisterPurchaseOrder, bool, error) {
	rows, err := r.queries.ListRegisterOpenPurchaseOrders(ctx, sqlc.ListRegisterOpenPurchaseOrdersParams{
		BusinessID: businessID,
		SupplierID: supplierID,
		LocationID: sql.NullInt64{Int64: locationID, Valid: true},
		Limit:      int32(limit + 1), // #nosec G115 -- the application caps the page size.
		Offset:     int32(offset),    // #nosec G115 -- the application caps the page so the offset fits int32.
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list register open purchase orders", logger.Error(err))
		return nil, false, err
	}
	hasMore := len(rows) > limit
	if hasMore {
		rows = rows[:limit]
	}
	orders := make([]domain.RegisterPurchaseOrder, 0, len(rows))
	for _, row := range rows {
		items, err := r.queries.ListRegisterPurchaseOrderItems(ctx, sqlc.ListRegisterPurchaseOrderItemsParams{BusinessID: businessID, PurchaseOrderID: row.ID})
		if err != nil {
			logger.Ctx(ctx).Error("Failed to list register purchase order items", logger.Error(err))
			return nil, false, err
		}
		order := domain.RegisterPurchaseOrder{ID: row.ID, PONumber: row.PoNumber, Items: make([]domain.RegisterPurchaseOrderItem, 0, len(items))}
		if row.ExpectedDelivery.Valid {
			expected := row.ExpectedDelivery.Time
			order.ExpectedDelivery = &expected
		}
		for _, item := range items {
			order.Items = append(order.Items, domain.RegisterPurchaseOrderItem{
				ID:               item.ID,
				ProductID:        item.ProductID,
				ProductName:      item.ProductName,
				Unit:             item.Unit,
				QuantityOrdered:  item.QuantityOrdered,
				QuantityReceived: item.QuantityReceived,
			})
		}
		orders = append(orders, order)
	}
	return orders, hasMore, nil
}
