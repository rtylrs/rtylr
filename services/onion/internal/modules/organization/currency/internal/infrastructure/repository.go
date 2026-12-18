package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/infrastructure/persistence/sqlc"
)

// Repository reads and writes one business's accepted currencies. Every query
// takes the business id.
type Repository struct {
	db      *sql.DB
	queries *sqlc.Queries
	now     func() time.Time
}

func NewRepository(db *sql.DB) *Repository {
	return &Repository{db: db, queries: sqlc.New(db), now: func() time.Time { return time.Now().UTC().Truncate(time.Second) }}
}

// List returns the currencies the business accepts besides its base, in the
// order they were added.
func (r *Repository) List(ctx context.Context, businessID int64) ([]domain.AcceptedCurrency, error) {
	rows, err := r.queries.ListAcceptedCurrencies(ctx, businessID)
	if err != nil {
		return nil, err
	}
	out := make([]domain.AcceptedCurrency, 0, len(rows))
	for _, row := range rows {
		out = append(out, domain.AcceptedCurrency{Code: row.Code, MinorUnits: int(row.MinorUnits)})
	}
	return out, nil
}

// Accept adds a currency for the business, or brings a removed one back.
// Adding one already accepted changes nothing. The position, the write and the
// read back share one transaction, so a reply never reports a failure for a
// write that was kept.
func (r *Repository) Accept(ctx context.Context, businessID, userID int64, currency domain.AcceptedCurrency) (domain.AcceptedCurrency, error) {
	tx, err := r.db.BeginTx(ctx, nil)
	if err != nil {
		return domain.AcceptedCurrency{}, err
	}
	defer func() { _ = tx.Rollback() }()
	q := r.queries.WithTx(tx)
	position, err := q.NextCurrencyPosition(ctx, businessID)
	if err != nil {
		return domain.AcceptedCurrency{}, err
	}
	err = q.AcceptCurrency(ctx, sqlc.AcceptCurrencyParams{
		BusinessID: businessID,
		Code:       currency.Code,
		MinorUnits: uint8(currency.MinorUnits),
		Position:   int32(position),
		CreatedBy:  sql.NullInt64{Int64: userID, Valid: userID > 0},
	})
	if err != nil {
		return domain.AcceptedCurrency{}, err
	}
	row, err := q.GetAcceptedCurrency(ctx, sqlc.GetAcceptedCurrencyParams{BusinessID: businessID, Code: currency.Code})
	if err != nil {
		return domain.AcceptedCurrency{}, err
	}
	if err := tx.Commit(); err != nil {
		return domain.AcceptedCurrency{}, err
	}
	return domain.AcceptedCurrency{Code: row.Code, MinorUnits: int(row.MinorUnits)}, nil
}

// Remove stops the business accepting a currency and forgets its rates, in one
// transaction, so adding it back later never revives an old override. A
// cleared override is logged. The row stays, marked
// removed.
func (r *Repository) Remove(ctx context.Context, businessID, userID int64, code string) error {
	// Refuse a currency that was never accepted before creating a rate row for it.
	if _, err := r.queries.GetAcceptedCurrency(ctx, sqlc.GetAcceptedCurrencyParams{BusinessID: businessID, Code: code}); err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return domain.ErrNotAccepted
		}
		return err
	}
	return r.lockedWrite(ctx, businessID, code, func(q *sqlc.Queries, before domain.ExchangeRate, at time.Time) error {
		affected, err := q.RemoveAcceptedCurrency(ctx, sqlc.RemoveAcceptedCurrencyParams{BusinessID: businessID, Code: code})
		if err != nil {
			return err
		}
		if affected == 0 {
			return domain.ErrNotAccepted
		}
		if before.ManualRate != "" {
			by := sql.NullInt64{Int64: userID, Valid: userID > 0}
			if err := logChange(ctx, q, businessID, code, before.ManualRate, "", sqlc.BusinessExchangeRateChangesSourceManualCleared, by, at); err != nil {
				return err
			}
		}
		return q.ResetExchangeRate(ctx, sqlc.ResetExchangeRateParams{BusinessID: businessID, Code: code})
	})
}

// IsNotFound reports a lookup that found no row.
func IsNotFound(err error) bool {
	return errors.Is(err, sql.ErrNoRows)
}
