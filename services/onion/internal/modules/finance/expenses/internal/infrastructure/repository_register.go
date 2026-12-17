package infrastructure

import (
	"context"
	"database/sql"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
)

// CreateRegisterExpense stores the expense of a Register entry, or reports
// ErrSourceExists when the entry already has one.
func (r *Repository) CreateRegisterExpense(ctx context.Context, expense domain.RegisterExpense) error {
	_, err := r.queries.CreateRegisterExpense(ctx, sqlc.CreateRegisterExpenseParams{
		// The business owns what its till records, as it does an invoice made
		// from an order put on account.
		OwnerID:          expense.BusinessID,
		BusinessID:       expense.BusinessID,
		CategoryID:       nullableInt64Ptr(expense.CategoryID),
		Description:      expense.Description,
		Amount:           expense.Amount,
		Currency:         nullableString(expense.Currency),
		ExpenseDate:      expense.ExpenseDate,
		Vendor:           nullableString(expense.Vendor),
		ReceiptUrl:       nullableString(expense.ReceiptURL),
		Status:           nullableString(expense.Status),
		Reference:        nullableString(expense.Reference),
		SourceType:       nullableString(domain.SourceRegisterEntry),
		SourceID:         sql.NullInt64{Int64: expense.EntryID, Valid: true},
		OriginalAmount:   nullableString(expense.OriginalAmount),
		OriginalCurrency: nullableString(expense.OriginalCurrency),
		ExchangeRate:     nullableString(expense.ExchangeRate),
	})
	if isDuplicateEntry(err) {
		return domain.ErrSourceExists
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to create register expense", logger.Error(err))
	}
	return err
}

// FillRegisterExpenseReceipt gives the expense of a Register entry its receipt
// photo, unless it already has one.
func (r *Repository) FillRegisterExpenseReceipt(ctx context.Context, businessID, entryID int64, receiptURL string) error {
	_, err := r.queries.FillRegisterExpenseReceipt(ctx, sqlc.FillRegisterExpenseReceiptParams{
		ReceiptUrl: nullableString(receiptURL),
		BusinessID: businessID,
		SourceType: nullableString(domain.SourceRegisterEntry),
		SourceID:   sql.NullInt64{Int64: entryID, Valid: true},
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to fill register expense receipt", logger.Error(err))
	}
	return err
}
