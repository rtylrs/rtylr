package application

import (
	"context"
	"math"

	"github.com/voxire/onion/internal/modules/finance/bills/internal/domain"
)

const registerOpenBillPageSize = 100

type registerRepository interface {
	ListRegisterOpenBills(ctx context.Context, businessID, supplierID int64, limit, offset int) ([]domain.RegisterOpenBill, bool, error)
}

// RegisterService serves the POS Register's reads of bills, apart from the
// Finance service so the Register gets only what a step needs.
type RegisterService struct {
	repo registerRepository
}

func NewRegisterService(repo registerRepository) *RegisterService {
	return &RegisterService{repo: repo}
}

// ListOpenBills returns a page of a supplier's unpaid bills, oldest due first.
func (s *RegisterService) ListOpenBills(ctx context.Context, businessID, supplierID, page, pageSize int64) ([]domain.RegisterOpenBill, bool, error) {
	if page < 1 {
		page = 1
	}
	if pageSize < 1 || pageSize > registerOpenBillPageSize {
		pageSize = registerOpenBillPageSize
	}
	// Keep the offset inside int32, which is what the query takes.
	if maxPage := math.MaxInt32 / pageSize; page > maxPage {
		page = maxPage
	}
	return s.repo.ListRegisterOpenBills(ctx, businessID, supplierID, int(pageSize), int((page-1)*pageSize))
}
