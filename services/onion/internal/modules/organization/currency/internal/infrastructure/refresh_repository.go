package infrastructure

import (
	"context"
	"database/sql"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/infrastructure/persistence/sqlc"
)

// BusinessesAcceptingCurrencies returns the next page of businesses, by id
// after afterID, that accept at least one currency besides their base. The
// daily rate refresh walks every business this way.
func (r *Repository) BusinessesAcceptingCurrencies(ctx context.Context, afterID int64, limit int) ([]int64, error) {
	return r.queries.ListBusinessesAcceptingCurrencies(ctx, sqlc.ListBusinessesAcceptingCurrenciesParams{
		BusinessID: afterID,
		Limit:      int32(limit),
	})
}

// SetAutoRate stores the latest automatic rate for an accepted currency, under
// the same lock as overrides. It reports whether the stored rate changed. The
// change log records it only while no override is set, because only then does
// it change the rate in use. A currency the business stopped accepting is
// refused with domain.ErrNotAccepted.
func (r *Repository) SetAutoRate(ctx context.Context, businessID int64, code, rate string) (bool, error) {
	changed := false
	err := r.lockedWrite(ctx, businessID, code, func(q *sqlc.Queries, before domain.ExchangeRate, at time.Time) error {
		if before.AutoRate == rate {
			return nil
		}
		if err := q.SetAutoExchangeRate(ctx, sqlc.SetAutoExchangeRateParams{
			AutoRate:   sql.NullString{String: rate, Valid: true},
			AutoRateAt: sql.NullTime{Time: at, Valid: true},
			BusinessID: businessID,
			Code:       code,
		}); err != nil {
			return err
		}
		changed = true
		if before.ManualRate != "" {
			return nil
		}
		return logChange(ctx, q, businessID, code, before.AutoRate, rate, sqlc.BusinessExchangeRateChangesSourceAuto, sql.NullInt64{}, at)
	})
	if err != nil {
		return false, err
	}
	return changed, nil
}
