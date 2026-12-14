package infrastructure

import (
	"context"
	"database/sql"
	"errors"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
)

// RegisterRateGapPercent returns the business's own rate gap threshold for
// Register entries, or an empty string when it has not set one.
func (r *Repository) RegisterRateGapPercent(ctx context.Context, businessID int64) (string, error) {
	value, err := r.queries.GetRegisterRateGapPercent(ctx, businessID)
	if errors.Is(err, sql.ErrNoRows) {
		return "", nil
	}
	if err != nil {
		return "", err
	}
	return domain.Canonical(value), nil
}
