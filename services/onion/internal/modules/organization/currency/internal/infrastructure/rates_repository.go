package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"math"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/infrastructure/persistence/sqlc"
)

// Rates returns the business's stored rates by currency code.
func (r *Repository) Rates(ctx context.Context, businessID int64) (map[string]domain.ExchangeRate, error) {
	rows, err := r.queries.ListExchangeRates(ctx, businessID)
	if err != nil {
		return nil, err
	}
	out := make(map[string]domain.ExchangeRate, len(rows))
	for _, row := range rows {
		out[row.Code] = toRate(row.Code, row.AutoRate, row.AutoRateAt, row.ManualRate, row.ManualRateAt)
	}
	return out, nil
}

// SetManualRate overrides the business's rate for a currency and logs the
// change in the same transaction. Setting the override already in use logs
// nothing.
func (r *Repository) SetManualRate(ctx context.Context, businessID, userID int64, code, rate string, at time.Time) (domain.ExchangeRate, error) {
	tx, err := r.db.BeginTx(ctx, nil)
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	defer func() { _ = tx.Rollback() }()
	q := r.queries.WithTx(tx)

	before, err := lockedRate(ctx, q, businessID, code)
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	previous, source, _ := before.InUse()
	if source == domain.SourceManual && previous == rate {
		return before, tx.Commit()
	}
	by := sql.NullInt64{Int64: userID, Valid: userID > 0}
	if err := q.SetManualExchangeRate(ctx, sqlc.SetManualExchangeRateParams{
		BusinessID:   businessID,
		Code:         code,
		ManualRate:   sql.NullString{String: rate, Valid: true},
		ManualRateBy: by,
		ManualRateAt: sql.NullTime{Time: at, Valid: true},
	}); err != nil {
		return domain.ExchangeRate{}, err
	}
	if err := logChange(ctx, q, businessID, code, previous, rate, sqlc.BusinessExchangeRateChangesSourceManual, by, at); err != nil {
		return domain.ExchangeRate{}, err
	}
	if err := tx.Commit(); err != nil {
		return domain.ExchangeRate{}, err
	}
	before.ManualRate, before.ManualRateAt = rate, at
	return before, nil
}

// ClearManualRate removes an override so the automatic rate is used again,
// and logs the change in the same transaction.
func (r *Repository) ClearManualRate(ctx context.Context, businessID, userID int64, code string, at time.Time) (domain.ExchangeRate, error) {
	tx, err := r.db.BeginTx(ctx, nil)
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	defer func() { _ = tx.Rollback() }()
	q := r.queries.WithTx(tx)

	before, err := lockedRate(ctx, q, businessID, code)
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	if before.ManualRate == "" {
		return domain.ExchangeRate{}, domain.ErrNoOverride
	}
	if _, err := q.ClearManualExchangeRate(ctx, sqlc.ClearManualExchangeRateParams{BusinessID: businessID, Code: code}); err != nil {
		return domain.ExchangeRate{}, err
	}
	by := sql.NullInt64{Int64: userID, Valid: userID > 0}
	if err := logChange(ctx, q, businessID, code, before.ManualRate, before.AutoRate, sqlc.BusinessExchangeRateChangesSourceManualCleared, by, at); err != nil {
		return domain.ExchangeRate{}, err
	}
	if err := tx.Commit(); err != nil {
		return domain.ExchangeRate{}, err
	}
	before.ManualRate, before.ManualRateAt = "", time.Time{}
	return before, nil
}

// RateChanges returns up to limit changes older than beforeID, newest first.
// A beforeID of 0 starts from the newest.
func (r *Repository) RateChanges(ctx context.Context, businessID int64, code string, beforeID int64, limit int) ([]domain.RateChange, error) {
	if beforeID <= 0 {
		beforeID = math.MaxInt64
	}
	rows, err := r.queries.ListExchangeRateChanges(ctx, sqlc.ListExchangeRateChangesParams{
		BusinessID: businessID,
		Code:       code,
		ID:         beforeID,
		Limit:      int32(limit),
	})
	if err != nil {
		return nil, err
	}
	out := make([]domain.RateChange, 0, len(rows))
	for _, row := range rows {
		out = append(out, domain.RateChange{
			ID:           row.ID,
			PreviousRate: canonical(row.PreviousRate),
			Rate:         canonical(row.Rate),
			Source:       string(row.Source),
			ChangedBy:    row.ChangedBy.Int64,
			ChangedAt:    row.ChangedAt,
		})
	}
	return out, nil
}

func lockedRate(ctx context.Context, q *sqlc.Queries, businessID int64, code string) (domain.ExchangeRate, error) {
	row, err := q.GetExchangeRateForUpdate(ctx, sqlc.GetExchangeRateForUpdateParams{BusinessID: businessID, Code: code})
	if errors.Is(err, sql.ErrNoRows) {
		return domain.ExchangeRate{Code: code}, nil
	}
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	return toRate(row.Code, row.AutoRate, row.AutoRateAt, row.ManualRate, row.ManualRateAt), nil
}

func logChange(ctx context.Context, q *sqlc.Queries, businessID int64, code, previous, rate string, source sqlc.BusinessExchangeRateChangesSource, by sql.NullInt64, at time.Time) error {
	return q.InsertExchangeRateChange(ctx, sqlc.InsertExchangeRateChangeParams{
		BusinessID:   businessID,
		Code:         code,
		PreviousRate: sql.NullString{String: previous, Valid: previous != ""},
		Rate:         sql.NullString{String: rate, Valid: rate != ""},
		Source:       source,
		ChangedBy:    by,
		ChangedAt:    at,
	})
}

func toRate(code string, auto sql.NullString, autoAt sql.NullTime, manual sql.NullString, manualAt sql.NullTime) domain.ExchangeRate {
	return domain.ExchangeRate{
		Code:         code,
		AutoRate:     canonical(auto),
		AutoRateAt:   autoAt.Time,
		ManualRate:   canonical(manual),
		ManualRateAt: manualAt.Time,
	}
}

func canonical(value sql.NullString) string {
	if !value.Valid {
		return ""
	}
	return domain.Canonical(value.String)
}
