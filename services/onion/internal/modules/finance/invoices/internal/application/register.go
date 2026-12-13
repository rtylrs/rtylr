package application

import (
	"context"
	"math"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
)

const registerOpenInvoicePageSize = 100

type registerRepository interface {
	ListRegisterOpenInvoices(ctx context.Context, businessID, customerID int64, limit, offset int) ([]domain.RegisterOpenInvoice, bool, error)
}

// RegisterService serves the POS Register's reads of invoices, apart from the
// Finance service so the Register gets only what a step needs.
type RegisterService struct {
	repo registerRepository
}

func NewRegisterService(repo registerRepository) *RegisterService {
	return &RegisterService{repo: repo}
}

// ListOpenInvoices returns a page of a customer's invoices that still have an
// amount due, oldest due first.
func (s *RegisterService) ListOpenInvoices(ctx context.Context, businessID, customerID, page, pageSize int64) ([]domain.RegisterOpenInvoice, bool, error) {
	if page < 1 {
		page = 1
	}
	if pageSize < 1 || pageSize > registerOpenInvoicePageSize {
		pageSize = registerOpenInvoicePageSize
	}
	// Keep the offset inside int32, which is what the query takes.
	if maxPage := math.MaxInt32 / pageSize; page > maxPage {
		page = maxPage
	}
	return s.repo.ListRegisterOpenInvoices(ctx, businessID, customerID, int(pageSize), int((page-1)*pageSize))
}
