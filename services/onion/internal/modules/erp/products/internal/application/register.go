package application

import (
	"context"
	"math"
	"strings"

	"github.com/voxire/onion/internal/modules/erp/products/internal/domain"
)

const registerProductPageSize = 100

// ListForRegister returns a page of active products for the POS Register,
// supplies first, matching query against the name or SKU.
func (s *Service) ListForRegister(ctx context.Context, businessID int64, query string, page, pageSize int64) ([]domain.RegisterProductPick, bool, error) {
	if page < 1 {
		page = 1
	}
	if pageSize < 1 || pageSize > registerProductPageSize {
		pageSize = registerProductPageSize
	}
	// Keep the offset inside int32, which is what the query takes.
	if maxPage := math.MaxInt32 / pageSize; page > maxPage {
		page = maxPage
	}
	return s.repo.ListRegisterProducts(ctx, businessID, strings.TrimSpace(query), int(pageSize), int((page-1)*pageSize))
}
