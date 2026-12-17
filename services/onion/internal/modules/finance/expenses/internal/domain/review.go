package domain

import (
	"errors"
	"fmt"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/voxire/onion/internal/platform/currency"
)

// What a manager does with an expense paid at the till. Either one ends its
// review, and a later correction is still taken.
const (
	ReviewActionConfirm = "confirm"
	ReviewActionCorrect = "correct"
)

// ReviewApproved is an expense a manager confirmed or corrected.
const ReviewApproved = "approved"

// Widths of the finance_expenses columns a review writes, in characters.
const (
	MaxDescriptionLength  = 500
	MaxVendorLength       = 255
	MaxReferenceLength    = 100
	MaxReviewReasonLength = 255
)

var (
	// ErrInvalidReview wraps every review that could never be taken, so
	// callers answer 400.
	ErrInvalidReview = errors.New("invalid review")
	// ErrNotRegisterExpense is a review of an expense entered in Finance.
	ErrNotRegisterExpense = errors.New("only an expense from the register is reviewed this way")
	// ErrReviewStale is a review of a version that is no longer the last one.
	ErrReviewStale = errors.New("the expense was reviewed in the meantime")
	// ErrExpenseNotValued is a review that would end with no value in the
	// business's own currency.
	ErrExpenseNotValued = errors.New("expense has no value in the business currency yet")
	// ErrRateNotNeeded is a rate for an expense paid in the business's own
	// currency.
	ErrRateNotNeeded = errors.New("the expense was paid in the business currency")
	// ErrInvalidRate is a rate that is not a positive number, or too far off
	// to give a value.
	ErrInvalidRate = errors.New("invalid exchange rate")
	// ErrNothingToCorrect is a correction that changes nothing.
	ErrNothingToCorrect = errors.New("the correction changes nothing")
)

// ReviewInput is what a manager sends. Version is the one they saw. The fields
// after it are read on a correction only, and replace the expense's own.
type ReviewInput struct {
	BusinessID   int64
	ExpenseID    int64
	ReviewerID   int64
	Action       string
	Version      int32
	CategoryID   *int64
	Description  string
	Vendor       string
	Reference    string
	ExchangeRate string
	Reason       string
}

// Normalize trims the text and refuses a review that could never be taken.
func (in ReviewInput) Normalize() (ReviewInput, error) {
	if in.Version < 0 {
		return in, fmt.Errorf("%w: version %d", ErrInvalidReview, in.Version)
	}
	switch in.Action {
	case ReviewActionConfirm:
		return ReviewInput{BusinessID: in.BusinessID, ExpenseID: in.ExpenseID, ReviewerID: in.ReviewerID, Action: in.Action, Version: in.Version}, nil
	case ReviewActionCorrect:
	default:
		return in, fmt.Errorf("%w: unknown action %q", ErrInvalidReview, in.Action)
	}
	for _, field := range []struct {
		name     string
		value    *string
		limit    int
		required bool
	}{
		{"description", &in.Description, MaxDescriptionLength, true},
		{"vendor", &in.Vendor, MaxVendorLength, false},
		{"reference", &in.Reference, MaxReferenceLength, false},
		{"reason", &in.Reason, MaxReviewReasonLength, true},
	} {
		*field.value = strings.TrimSpace(*field.value)
		if field.required && *field.value == "" {
			return in, fmt.Errorf("%w: %s is required", ErrInvalidReview, field.name)
		}
		if utf8.RuneCountInString(*field.value) > field.limit {
			return in, fmt.Errorf("%w: %s is longer than %d characters", ErrInvalidReview, field.name, field.limit)
		}
	}
	if in.CategoryID != nil && *in.CategoryID <= 0 {
		in.CategoryID = nil
	}
	rate, err := currency.ParseTillRate(strings.TrimSpace(in.ExchangeRate))
	if err != nil {
		return in, ErrInvalidRate
	}
	in.ExchangeRate = rate
	return in, nil
}

// ReviewedExpense is an expense with its amounts exact, as a review reads it.
type ReviewedExpense struct {
	Expense
	// Value is Amount, and Paid is OriginalAmount or Amount when the expense
	// was paid in the business's own currency.
	Value currency.Amount
	Paid  currency.Amount
}

// Review is a review to write: the expense as it will be.
type Review struct {
	After      ReviewedExpense
	ReviewerID int64
	ReviewedAt time.Time
}

// DecideReview works out what a review does to the expense as it stands. It
// returns nil when this very review was already taken, so a repeated request
// succeeds and writes nothing. in must come from Normalize, and quote is the
// business's for the currency that was paid.
func DecideReview(current ReviewedExpense, in ReviewInput, quote currency.Quote, now time.Time) (*Review, error) {
	if !current.FromRegister() {
		return nil, ErrNotRegisterExpense
	}
	// Any other state was set by an action this one does not know, and is not
	// its to undo.
	if current.ReviewStatus != ReviewPending && current.ReviewStatus != ReviewApproved {
		return nil, ErrReviewStale
	}
	after := current
	if in.Action == ReviewActionCorrect {
		after.CategoryID, after.Description, after.Vendor, after.Reference = in.CategoryID, in.Description, in.Vendor, in.Reference
		if err := revalue(&after, in.ExchangeRate, quote); err != nil {
			return nil, err
		}
	}
	changed := !sameRecord(current, after)
	after.ReviewReason = in.Reason
	// The reply to a review can be lost, so its sender may still hold the
	// version before it. Two managers confirming at once are the same case.
	if current.ReviewStatus == ReviewApproved && !changed && current.ReviewReason == in.Reason &&
		(current.ReviewVersion == in.Version || current.ReviewVersion == in.Version+1) {
		return nil, nil
	}
	switch {
	case current.ReviewVersion != in.Version:
		return nil, ErrReviewStale
	case after.NeedsRate(quote.Base.Code):
		return nil, ErrExpenseNotValued
	case in.Action == ReviewActionConfirm && current.ReviewStatus == ReviewApproved:
		// Already reviewed, by a correction: confirming adds nothing to it.
		return nil, nil
	case in.Action == ReviewActionCorrect && !changed:
		return nil, ErrNothingToCorrect
	}
	after.Status, after.ReviewStatus, after.ReviewVersion = "approved", ReviewApproved, current.ReviewVersion+1
	return &Review{After: after, ReviewerID: in.ReviewerID, ReviewedAt: now.UTC().Truncate(time.Second)}, nil
}

// revalue gives the expense its value in the business's own currency at rate.
// Without one the value stays as it is.
func revalue(expense *ReviewedExpense, rate string, quote currency.Quote) error {
	if rate == "" {
		return nil
	}
	if expense.OriginalCurrency == "" {
		return ErrRateNotNeeded
	}
	decision, err := currency.DecideRate(expense.Paid, quote, rate)
	if err != nil || decision.BaseAmount == nil {
		return ErrInvalidRate
	}
	expense.Value, expense.Amount = *decision.BaseAmount, decision.BaseAmount.Float64()
	expense.Currency, expense.ExchangeRate = quote.Base.Code, decision.Rate
	return nil
}

func sameRecord(a, b ReviewedExpense) bool {
	return categoryOf(a.CategoryID) == categoryOf(b.CategoryID) && a.Description == b.Description &&
		a.Vendor == b.Vendor && a.Reference == b.Reference &&
		a.Value == b.Value && strings.EqualFold(a.Currency, b.Currency) && a.ExchangeRate == b.ExchangeRate
}

func categoryOf(id *int64) int64 {
	if id == nil {
		return 0
	}
	return *id
}
