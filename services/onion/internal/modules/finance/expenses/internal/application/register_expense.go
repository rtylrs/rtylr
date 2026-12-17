package application

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
)

// Widths of the finance_expenses columns the till's free text goes into.
const (
	maxDescriptionLength = 500
	maxVendorLength      = 255
	maxReferenceLength   = 100
)

// ExpenseCategoryExists reports whether the category is the business's.
func (s *Service) ExpenseCategoryExists(ctx context.Context, businessID, categoryID int64) (bool, error) {
	_, err := s.repo.GetCategoryByID(ctx, businessID, categoryID)
	if errors.Is(err, domain.ErrCategoryNotFound) {
		return false, nil
	}
	return err == nil, err
}

// RecordRegisterExpense creates the expense of a Register entry, once: the
// till and the entry's fact both deliver it. A repeat fills in a receipt photo
// the expense does not have yet.
func (s *Service) RecordRegisterExpense(ctx context.Context, businessID, entryID int64, entry poscontract.RecordedRegisterEntry) error {
	if businessID <= 0 || entryID <= 0 || entry.Type != poscontract.RegisterEntryExpense {
		return fmt.Errorf("register entry %d of business %d is not an expense", entryID, businessID)
	}
	expense, err := registerExpense(businessID, entryID, entry)
	if err != nil {
		return err
	}
	var categoryName string
	if entry.CategoryID > 0 {
		category, err := s.repo.GetCategoryByID(ctx, businessID, entry.CategoryID)
		switch {
		case err == nil:
			expense.CategoryID, categoryName = &category.ID, category.Name
		case !errors.Is(err, domain.ErrCategoryNotFound):
			return err
		}
		// A category deleted since the till used it leaves the expense with
		// none: the money left the drawer whatever the category is now.
	}
	expense.Description = clip(firstText(entry.Description, categoryName, entry.ReceiptName, entry.LocationName), maxDescriptionLength)

	defer invalidateExpensesScope(ctx, businessID)
	err = s.repo.CreateRegisterExpense(ctx, expense)
	if !errors.Is(err, domain.ErrSourceExists) {
		return err
	}
	if expense.ReceiptURL == "" {
		return nil
	}
	return s.repo.FillRegisterExpenseReceipt(ctx, businessID, entryID, expense.ReceiptURL)
}

// registerExpense values the entry in the business's own currency at the rate
// it was recorded at, and keeps what was paid beside it: every Finance total
// adds expense amounts up as one currency. Without a rate the expense keeps
// its own currency and stays pending, out of those totals, for Finance to
// value.
func registerExpense(businessID, entryID int64, entry poscontract.RecordedRegisterEntry) (domain.RegisterExpense, error) {
	day, err := time.Parse(time.DateOnly, entry.OccurredOn)
	if err != nil {
		return domain.RegisterExpense{}, fmt.Errorf("register entry %d date %q: %w", entryID, entry.OccurredOn, err)
	}
	paid, err := positiveAmount(entry.Amount)
	if err != nil {
		return domain.RegisterExpense{}, fmt.Errorf("register entry %d amount %q: %w", entryID, entry.Amount, err)
	}
	expense := domain.RegisterExpense{
		BusinessID:  businessID,
		EntryID:     entryID,
		Amount:      paid.String(),
		Currency:    entry.Currency,
		Vendor:      clip(strings.TrimSpace(entry.ReceiptName), maxVendorLength),
		Reference:   clip(strings.TrimSpace(entry.ReferenceNumber), maxReferenceLength),
		ReceiptURL:  entry.ReceiptURL,
		ExpenseDate: day,
		Status:      "approved",
	}
	if entry.BaseCurrency == entry.Currency {
		return expense, nil
	}
	expense.OriginalAmount, expense.OriginalCurrency = paid.String(), entry.Currency
	if entry.BaseAmount == "" || entry.BaseCurrency == "" {
		expense.Status = "pending"
		return expense, nil
	}
	base, err := currency.ParseAmount(entry.BaseAmount)
	if err != nil || base < 0 {
		return domain.RegisterExpense{}, fmt.Errorf("register entry %d base amount %q is not an amount", entryID, entry.BaseAmount)
	}
	expense.Amount, expense.Currency, expense.ExchangeRate = base.String(), entry.BaseCurrency, entry.ExchangeRate
	return expense, nil
}

func positiveAmount(value string) (currency.Amount, error) {
	amount, err := currency.ParseAmount(value)
	if err != nil {
		return 0, err
	}
	if amount <= 0 {
		return 0, errors.New("not positive")
	}
	return amount, nil
}

func firstText(values ...string) string {
	for _, value := range values {
		if value = strings.TrimSpace(value); value != "" {
			return value
		}
	}
	return ""
}

// clip keeps at most limit characters, so a long note never refuses an expense.
func clip(value string, limit int) string {
	if runes := []rune(value); len(runes) > limit {
		return string(runes[:limit])
	}
	return value
}
