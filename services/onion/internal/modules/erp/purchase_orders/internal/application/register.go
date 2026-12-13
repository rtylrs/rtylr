package application

import (
	"context"
	"math"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/domain"
)

// A supplier rarely has more than a few open orders, and each brings its
// lines, so pages are small.
const registerOpenOrderPageSize = 20

type registerRepository interface {
	ListRegisterOpenPurchaseOrders(ctx context.Context, businessID, supplierID, locationID int64, limit, offset int) ([]domain.RegisterPurchaseOrder, bool, error)
}

// RegisterService serves the POS Register's reads of purchase orders, apart
// from the Operations service so the Register gets only what a step needs.
type RegisterService struct {
	repo registerRepository
}

func NewRegisterService(repo registerRepository) *RegisterService {
	return &RegisterService{repo: repo}
}

// ListOpenPurchaseOrders returns a page of a supplier's open orders for the
// till's location, soonest expected first.
func (s *RegisterService) ListOpenPurchaseOrders(ctx context.Context, businessID, supplierID, locationID, page, pageSize int64) ([]domain.RegisterPurchaseOrder, bool, error) {
	if page < 1 {
		page = 1
	}
	if pageSize < 1 || pageSize > registerOpenOrderPageSize {
		pageSize = registerOpenOrderPageSize
	}
	// Keep the offset inside int32, which is what the query takes.
	if maxPage := math.MaxInt32 / pageSize; page > maxPage {
		page = maxPage
	}
	return s.repo.ListRegisterOpenPurchaseOrders(ctx, businessID, supplierID, locationID, int(pageSize), int((page-1)*pageSize))
}
