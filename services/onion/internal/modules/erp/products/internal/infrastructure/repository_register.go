package infrastructure

import (
	"context"
	"database/sql"

	"github.com/voxire/onion/internal/modules/erp/products/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/products/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/searchutil"
)

// ListRegisterProducts returns a page of the business's active products whose
// name or SKU contains query, supplies first, for the POS Register.
func (r *Repository) ListRegisterProducts(ctx context.Context, businessID int64, query string, limit, offset int) ([]domain.RegisterProductPick, bool, error) {
	pattern := "%" + searchutil.EscapeLike(query) + "%"
	rows, err := r.queries.ListRegisterProducts(ctx, sqlc.ListRegisterProductsParams{
		BusinessID:  businessID,
		NamePattern: pattern,
		SkuPattern:  sql.NullString{String: pattern, Valid: true},
		Limit:       int32(limit + 1), // #nosec G115 -- the application caps the page size.
		Offset:      int32(offset),    // #nosec G115 -- the application caps the page so the offset fits int32.
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list register products", logger.Error(err))
		return nil, false, err
	}
	picks := make([]domain.RegisterProductPick, 0, len(rows))
	for _, row := range rows {
		picks = append(picks, domain.RegisterProductPick{ID: row.ID, Name: row.Name, SKU: row.Sku, Unit: row.Unit, IsSupply: row.IsSupply})
	}
	hasMore := len(picks) > limit
	if hasMore {
		picks = picks[:limit]
	}
	return picks, hasMore, nil
}
