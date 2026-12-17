package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/modules/finance/internal/outbox"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/platform/logger"
)

// ReviewRegisterExpense holds the expense, asks decide what the review does to
// it as it stands now, and writes that with the fact the Register entry
// follows, in one transaction. A nil review writes nothing. It returns the
// expense as it then is.
func (r *Repository) ReviewRegisterExpense(
	ctx context.Context, businessID, id int64, reviewerName string,
	decide func(domain.ReviewedExpense) (*domain.Review, error),
) (domain.Expense, error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return domain.Expense{}, err
	}
	defer func() { _ = tx.Rollback() }()
	q := r.queries.WithTx(tx)

	row, err := q.LockExpense(ctx, sqlc.LockExpenseParams{ID: id, BusinessID: businessID})
	if errors.Is(err, sql.ErrNoRows) {
		return domain.Expense{}, domain.ErrExpenseNotFound
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to lock expense for review", logger.Error(err))
		return domain.Expense{}, err
	}
	before, err := reviewedFromRow(row)
	if err != nil {
		return domain.Expense{}, err
	}
	review, err := decide(before)
	if err != nil {
		return domain.Expense{}, err
	}
	if review == nil {
		return before.Expense, nil
	}

	beforeState, err := registerExpenseState(ctx, q, before)
	if err != nil {
		return domain.Expense{}, err
	}
	afterState, err := registerExpenseState(ctx, q, review.After)
	if err != nil {
		return domain.Expense{}, err
	}
	if categoryID(review.After) != 0 && categoryID(review.After) != categoryID(before) && afterState.CategoryName == "" {
		return domain.Expense{}, domain.ErrCategoryNotFound
	}
	if err := writeReview(ctx, q, before, *review); err != nil {
		return domain.Expense{}, err
	}
	if err := outbox.Publish(ctx, tx, eventbus.Event{
		BusinessID:  businessID,
		Type:        poscontract.RegisterExpenseReviewedType,
		SubjectType: poscontract.RegisterExpenseSubjectType,
		SubjectID:   id,
		DedupeKey:   reviewFactKey(id, review.After.ReviewVersion),
		OccurredAt:  review.ReviewedAt,
		Payload: poscontract.RegisterExpenseReview{
			ExpenseID:    id,
			EntryID:      *before.SourceID,
			Version:      review.After.ReviewVersion,
			ReviewedBy:   review.ReviewerID,
			ReviewerName: reviewerName,
			ReviewedAt:   review.ReviewedAt,
			Reason:       review.After.ReviewReason,
			Before:       beforeState,
			After:        afterState,
		},
	}); err != nil {
		logger.Ctx(ctx).Error("Failed to publish expense review", logger.Error(err))
		return domain.Expense{}, err
	}
	if err := tx.Commit(); err != nil {
		return domain.Expense{}, err
	}
	return r.GetByID(ctx, businessID, id)
}

func writeReview(ctx context.Context, q *sqlc.Queries, before domain.ReviewedExpense, review domain.Review) error {
	after := review.After
	result, err := q.ReviewRegisterExpense(ctx, sqlc.ReviewRegisterExpenseParams{
		CategoryID:    nullableInt64Ptr(after.CategoryID),
		Description:   after.Description,
		Vendor:        nullableString(after.Vendor),
		Reference:     nullableString(after.Reference),
		Amount:        after.Value.String(),
		Currency:      nullableString(after.Currency),
		ExchangeRate:  nullableString(after.ExchangeRate),
		ReviewedBy:    sql.NullInt64{Int64: review.ReviewerID, Valid: true},
		ReviewedAt:    sql.NullTime{Time: review.ReviewedAt, Valid: true},
		ReviewReason:  nullableString(after.ReviewReason),
		ID:            before.ID,
		BusinessID:    before.BusinessID,
		ReviewVersion: before.ReviewVersion,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to write expense review", logger.Error(err))
		return err
	}
	rows, err := result.RowsAffected()
	if err != nil {
		return err
	}
	if rows != 1 {
		return fmt.Errorf("review of expense %d changed %d rows while it was locked", before.ID, rows)
	}
	return nil
}

// RegisterExpenseReview reads back one review of the expense from the fact it
// published. finance_outbox must keep these rows after they are delivered: an
// entry that missed a review catches up from them, however late.
func (r *Repository) RegisterExpenseReview(ctx context.Context, businessID, expenseID int64, version int32) (poscontract.RegisterExpenseReview, error) {
	var review poscontract.RegisterExpenseReview
	payload, err := outbox.Payload(ctx, r.pool, businessID, reviewFactKey(expenseID, version))
	if err != nil {
		return review, fmt.Errorf("read review %d of expense %d: %w", version, expenseID, err)
	}
	if err := eventbus.DecodePayload(payload, &review); err != nil {
		return review, fmt.Errorf("decode review %d of expense %d: %w", version, expenseID, err)
	}
	return review, nil
}

// reviewFactKey carries the version, so every review has its own fact.
func reviewFactKey(expenseID int64, version int32) string {
	return fmt.Sprintf("register_expense_reviewed:%d:v%d", expenseID, version)
}

func reviewedFromRow(row sqlc.FinanceExpense) (domain.ReviewedExpense, error) {
	reviewed := domain.ReviewedExpense{Expense: expenseFromRow(row)}
	var err error
	if reviewed.Value, err = currency.ParseAmount(row.Amount); err != nil {
		return reviewed, fmt.Errorf("expense %d amount %q: %w", row.ID, row.Amount, err)
	}
	reviewed.Paid = reviewed.Value
	if row.OriginalAmount.Valid {
		if reviewed.Paid, err = currency.ParseAmount(row.OriginalAmount.String); err != nil {
			return reviewed, fmt.Errorf("expense %d original amount %q: %w", row.ID, row.OriginalAmount.String, err)
		}
	}
	if reviewed.FromRegister() && reviewed.SourceID == nil {
		return reviewed, fmt.Errorf("expense %d names no register entry", row.ID)
	}
	return reviewed, nil
}

// registerExpenseState is the expense as the Register entry needs it. A
// category deleted since has no name.
func registerExpenseState(ctx context.Context, q *sqlc.Queries, expense domain.ReviewedExpense) (poscontract.RegisterExpenseState, error) {
	state := poscontract.RegisterExpenseState{
		ExchangeRate: expense.ExchangeRate,
		CategoryID:   categoryID(expense),
		Description:  expense.Description,
		Vendor:       expense.Vendor,
		Reference:    expense.Reference,
		ReviewStatus: expense.ReviewStatus,
	}
	// Still in the currency paid, the expense has no value to pass on.
	if expense.OriginalCurrency == "" || expense.Currency != expense.OriginalCurrency {
		state.BaseAmount, state.BaseCurrency = expense.Value.String(), expense.Currency
	}
	if state.CategoryID == 0 {
		return state, nil
	}
	category, err := q.GetExpenseCategoryByID(ctx, sqlc.GetExpenseCategoryByIDParams{ID: state.CategoryID, BusinessID: expense.BusinessID})
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		return state, err
	}
	state.CategoryName = category.Name
	return state, nil
}

func categoryID(expense domain.ReviewedExpense) int64 {
	if expense.CategoryID == nil {
		return 0
	}
	return *expense.CategoryID
}
