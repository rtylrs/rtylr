package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"math"
	"time"

	"github.com/go-sql-driver/mysql"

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
// nothing. The time is taken once the row is locked, so the log's times follow
// its order.
func (r *Repository) SetManualRate(ctx context.Context, businessID, userID int64, code, rate string) (domain.ExchangeRate, error) {
	var out domain.ExchangeRate
	err := r.lockedWrite(ctx, businessID, code, func(q *sqlc.Queries, before domain.ExchangeRate, at time.Time) error {
		out = before
		previous, source, _ := before.InUse()
		if source == domain.SourceManual && previous == rate {
			return nil
		}
		by := sql.NullInt64{Int64: userID, Valid: userID > 0}
		if err := q.SetManualExchangeRate(ctx, sqlc.SetManualExchangeRateParams{
			BusinessID:   businessID,
			Code:         code,
			ManualRate:   sql.NullString{String: rate, Valid: true},
			ManualRateBy: by,
			ManualRateAt: sql.NullTime{Time: at, Valid: true},
		}); err != nil {
			return err
		}
		if err := logChange(ctx, q, businessID, code, previous, rate, sqlc.BusinessExchangeRateChangesSourceManual, by, at); err != nil {
			return err
		}
		out.ManualRate, out.ManualRateAt = rate, at
		return nil
	})
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	return out, nil
}

// ClearManualRate removes an override so the automatic rate is used again,
// and logs the change in the same transaction.
func (r *Repository) ClearManualRate(ctx context.Context, businessID, userID int64, code string) (domain.ExchangeRate, error) {
	var out domain.ExchangeRate
	err := r.lockedWrite(ctx, businessID, code, func(q *sqlc.Queries, before domain.ExchangeRate, at time.Time) error {
		if before.ManualRate == "" {
			return domain.ErrNoOverride
		}
		if _, err := q.ClearManualExchangeRate(ctx, sqlc.ClearManualExchangeRateParams{BusinessID: businessID, Code: code}); err != nil {
			return err
		}
		by := sql.NullInt64{Int64: userID, Valid: userID > 0}
		if err := logChange(ctx, q, businessID, code, before.ManualRate, before.AutoRate, sqlc.BusinessExchangeRateChangesSourceManualCleared, by, at); err != nil {
			return err
		}
		out = before
		out.ManualRate, out.ManualRateAt = "", time.Time{}
		return nil
	})
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	return out, nil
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

// lockedWrite runs write in a transaction that holds the lock on the
// business's rate row for code, passing the row as it stood once locked and
// the time taken then, so the log's times follow its order. It then locks the
// accepted currency and returns domain.ErrNotAccepted when the business no
// longer accepts it, so a removal that commits first always wins.
//
// The row is created first, if missing, in its own statement: a locking read
// on a missing row takes a gap lock, and first overrides would deadlock on
// their inserts. Two of those statements, or a statement and a transaction,
// can still deadlock with each other; MySQL rolls the loser back whole, so
// each is retried a few times.
func (r *Repository) lockedWrite(ctx context.Context, businessID int64, code string, write func(q *sqlc.Queries, before domain.ExchangeRate, at time.Time) error) error {
	if err := retryDeadlock(ctx, func() error {
		return r.queries.EnsureExchangeRate(ctx, sqlc.EnsureExchangeRateParams{BusinessID: businessID, Code: code})
	}); err != nil {
		return err
	}
	return retryDeadlock(ctx, func() error {
		tx, err := r.db.BeginTx(ctx, nil)
		if err != nil {
			return err
		}
		defer func() { _ = tx.Rollback() }()
		q := r.queries.WithTx(tx)
		before, err := lockedRate(ctx, q, businessID, code)
		if err != nil {
			return err
		}
		if err := lockAccepted(ctx, q, businessID, code); err != nil {
			return err
		}
		if err := write(q, before, r.now()); err != nil {
			return err
		}
		return tx.Commit()
	})
}

// lockAccepted locks the business's accepted currency row, after the rate row
// as every writer does, and refuses a currency that is not accepted.
func lockAccepted(ctx context.Context, q *sqlc.Queries, businessID int64, code string) error {
	accepted, err := q.LockAcceptedCurrency(ctx, sqlc.LockAcceptedCurrencyParams{BusinessID: businessID, Code: code})
	if errors.Is(err, sql.ErrNoRows) || (err == nil && accepted != 1) {
		return domain.ErrNotAccepted
	}
	return err
}

func retryDeadlock(ctx context.Context, run func() error) error {
	var err error
	for attempt := 0; attempt < deadlockAttempts; attempt++ {
		err = run()
		var mysqlErr *mysql.MySQLError
		if err == nil || !errors.As(err, &mysqlErr) || mysqlErr.Number != mysqlDeadlock {
			return err
		}
		select {
		case <-ctx.Done():
			return ctx.Err()
		case <-time.After(time.Duration(attempt+1) * 5 * time.Millisecond):
		}
	}
	return err
}

const (
	deadlockAttempts = 5
	mysqlDeadlock    = 1213
)

// lockedRate reads the rate row and locks it until the transaction ends. The
// row must exist; lockedWrite creates it.
func lockedRate(ctx context.Context, q *sqlc.Queries, businessID int64, code string) (domain.ExchangeRate, error) {
	row, err := q.GetExchangeRateForUpdate(ctx, sqlc.GetExchangeRateForUpdateParams{BusinessID: businessID, Code: code})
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
