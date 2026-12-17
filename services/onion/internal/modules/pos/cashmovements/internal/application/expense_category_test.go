package application

import (
	"context"
	"errors"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
)

// categoryBook is Finance's category list: one category, owned by business 7.
type categoryBook struct {
	poscontract.RegisterExpenses
	err error
}

func (b categoryBook) ExpenseCategoryExists(_ context.Context, businessID, categoryID int64) (bool, error) {
	return businessID == 7 && categoryID == 31, b.err
}

func TestAnExpenseIsNeverRefusedForItsCategory(t *testing.T) {
	for name, tc := range map[string]struct {
		businessID int64
		category   int64
		kept       bool
	}{
		"its own":                          {7, 31, true},
		"deleted while it waited":          {7, 32, false},
		"another business's":               {8, 31, false},
		"an id no category has had so far": {7, -1, false},
	} {
		s := &Service{expenses: categoryBook{}}
		category := tc.category
		input := domain.CreateCashMovementInput{
			BusinessID: tc.businessID, Type: domain.TypeExpense, PostToFinance: true, CategoryID: &category,
		}
		if err := s.checkExpense(context.Background(), &input); err != nil {
			t.Errorf("%s: refused: %v", name, err)
			continue
		}
		if kept := input.CategoryID != nil; kept != tc.kept {
			t.Errorf("%s: category kept = %v, want %v", name, kept, tc.kept)
		}
	}
}

// A list that could not be read says nothing about the category, so the till
// retries instead of losing it.
func TestAnExpenseWaitsWhenItsCategoryCannotBeChecked(t *testing.T) {
	s := &Service{expenses: categoryBook{err: errors.New("finance is down")}}
	category := int64(31)
	input := domain.CreateCashMovementInput{
		BusinessID: 7, Type: domain.TypeExpense, PostToFinance: true, CategoryID: &category,
	}
	if err := s.checkExpense(context.Background(), &input); err == nil || errors.Is(err, domain.ErrExpensesUnavailable) {
		t.Fatalf("error = %v, want the lookup's own", err)
	}
	if input.CategoryID == nil {
		t.Fatal("the category was dropped")
	}
}
