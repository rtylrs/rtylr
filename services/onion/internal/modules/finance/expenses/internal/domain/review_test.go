package domain

import (
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/platform/currency"
)

func usdQuote(code string) currency.Quote {
	base, _ := currency.Lookup("USD")
	paid, _ := currency.Lookup(code)
	return currency.Quote{Base: base, Currency: paid, Accepted: true}
}

func paidInLira(t *testing.T) ReviewedExpense {
	t.Helper()
	paid, err := currency.ParseAmount("1000000")
	if err != nil {
		t.Fatal(err)
	}
	return ReviewedExpense{
		Expense: Expense{SourceType: SourceRegisterEntry, Status: "pending", ReviewStatus: ReviewPending, Description: "Taxi", Amount: 1000000, Currency: "LBP", OriginalCurrency: "LBP"},
		Value:   paid, Paid: paid,
	}
}

// What was paid is the same before and after, however often the rate is
// corrected, and each rate values the paid amount and not the last value.
func TestARateValuesWhatWasPaid(t *testing.T) {
	expense := paidInLira(t)
	for _, c := range []struct{ rate, value string }{{"89500", "11.170"}, {"90000", "11.110"}} {
		review, err := DecideReview(expense, ReviewInput{Action: ReviewActionCorrect, Version: expense.ReviewVersion, Description: "Taxi", ExchangeRate: c.rate, Reason: "Rate"}, usdQuote("LBP"), time.Now())
		if err != nil || review == nil {
			t.Fatalf("rate %s: %v, %v", c.rate, review, err)
		}
		if got := review.After; got.Value.String() != c.value || got.Currency != "USD" || got.Paid != expense.Paid || got.OriginalCurrency != "LBP" || got.Status != "approved" || got.ReviewVersion != expense.ReviewVersion+1 {
			t.Fatalf("rate %s gives %+v", c.rate, got)
		}
		expense = review.After
	}
}

// The states of the next slice are not this action's to undo.
func TestAStateThisActionDoesNotKnowIsLeftAlone(t *testing.T) {
	for _, state := range []string{"rejected", "returned", "written_off", "none", ""} {
		expense := paidInLira(t)
		expense.ReviewStatus = state
		if review, err := DecideReview(expense, ReviewInput{Action: ReviewActionConfirm}, usdQuote("LBP"), time.Now()); !errors.Is(err, ErrReviewStale) || review != nil {
			t.Errorf("state %q: %v, %v", state, review, err)
		}
	}
}

// A rate so far off that the amount has no value is the manager's to fix.
func TestARateTooFarOffIsRefused(t *testing.T) {
	if _, err := DecideReview(paidInLira(t), ReviewInput{Action: ReviewActionCorrect, Description: "Taxi", ExchangeRate: "0.00000001", Reason: "Rate"}, usdQuote("LBP"), time.Now()); !errors.Is(err, ErrInvalidRate) {
		t.Fatalf("got %v, want ErrInvalidRate", err)
	}
}
