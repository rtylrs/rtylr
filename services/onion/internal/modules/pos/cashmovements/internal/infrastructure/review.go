package infrastructure

import (
	"context"
	"database/sql"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/sqlutil"
)

// ReviewedEntry reads what Finance shows of an entry. It returns sql.ErrNoRows
// for one the business does not have.
func (r *Repository) ReviewedEntry(ctx context.Context, businessID, entryID int64) (poscontract.ReviewedRegisterEntry, error) {
	row, err := r.queries.GetReviewedRegisterEntry(ctx, sqlc.GetReviewedRegisterEntryParams{BusinessID: businessID, ID: entryID})
	if err != nil {
		return poscontract.ReviewedRegisterEntry{}, err
	}
	return poscontract.ReviewedRegisterEntry{
		ReviewVersion: row.ReviewVersion,
		LocationName:  row.LocationName,
		CashierID:     row.EmployeeID,
		CashierName:   row.CashierName,
	}, nil
}

// ApplyExpenseReview writes Finance's review on the entry, only over an older
// one.
func (r *Repository) ApplyExpenseReview(ctx context.Context, businessID int64, review poscontract.RegisterExpenseReview) error {
	_, err := r.queries.ApplyRegisterExpenseReview(ctx, sqlc.ApplyRegisterExpenseReviewParams{
		BaseAmount:    nullText(review.After.BaseAmount),
		BaseCurrency:  nullText(review.After.BaseCurrency),
		ExchangeRate:  nullText(review.After.ExchangeRate),
		CategoryID:    sqlutil.NullInt64(review.After.CategoryID),
		ReviewStatus:  review.After.ReviewStatus,
		ReviewedBy:    sqlutil.NullInt64(review.ReviewedBy),
		ReviewedAt:    sql.NullTime{Time: review.ReviewedAt.UTC(), Valid: true},
		ReviewVersion: review.Version,
		BusinessID:    businessID,
		ID:            review.EntryID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to apply expense review to register entry", logger.Error(err))
	}
	return err
}

func nullText(value string) sql.NullString {
	return sql.NullString{String: value, Valid: value != ""}
}
