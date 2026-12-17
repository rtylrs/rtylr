package api

import (
	"context"
	"errors"
	"fmt"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/poshistory"
)

// reviewState is how a reviewed till expense reads in the History. What was
// paid comes from the entry, and everything a review can change from Finance.
type reviewState struct {
	Type            string `json:"type"`
	Amount          string `json:"amount"`
	Currency        string `json:"currency"`
	BaseAmount      string `json:"base_amount,omitempty"`
	BaseCurrency    string `json:"base_currency,omitempty"`
	ExchangeRate    string `json:"exchange_rate,omitempty"`
	CategoryID      int64  `json:"category_id,omitempty"`
	Category        string `json:"category,omitempty"`
	ReferenceNumber string `json:"reference_number,omitempty"`
	ReceiptName     string `json:"receipt_name,omitempty"`
	Description     string `json:"description,omitempty"`
	ReviewStatus    string `json:"review_status"`
	// ReviewedBy is the manager's name: they may not be on the location's
	// staff list, which is where the History finds names.
	ReviewedBy string `json:"reviewed_by,omitempty"`
}

// ApplyExpenseReview records Finance's review of a till expense in the History
// and then brings the entry up to it. The line comes first: an entry that has
// a version always has that version's line, so catching up from the entry's
// version never skips one. Both writes land once however often they are tried.
func ApplyExpenseReview(ctx context.Context, service *application.Service, history poshistory.Recorder, businessID int64, review poscontract.RegisterExpenseReview) error {
	if history == nil {
		return errors.New("the POS History is not configured")
	}
	entry, err := service.Entry(ctx, businessID, review.EntryID)
	if errors.Is(err, domain.ErrEntryNotFound) || (err == nil && entry.Type != domain.TypeExpense) {
		logger.Ctx(ctx).Warn("register entry of an expense review not found",
			logger.Any("business_id", businessID), logger.Any("entry_id", review.EntryID))
		return nil
	}
	if err != nil {
		return err
	}
	if err := history.Record(ctx, reviewedEvent(entry, review)); err != nil {
		return fmt.Errorf("record review %d of register entry %d: %w", review.Version, entry.ID, err)
	}
	return service.ApplyExpenseReview(ctx, businessID, review)
}

// reviewedEvent is the History line for one review. Its key carries the
// version, so a second correction has its own line. Like every other line it
// is dated when it is written: a review that reached the POS late shows on the
// day it arrived, and Finance keeps the time it was made.
func reviewedEvent(entry domain.CashMovement, review poscontract.RegisterExpenseReview) poshistory.Event {
	event := historyEvent(entry, poshistory.ActionRegisterEntryReviewed)
	// It corrects the review before it, or the entry as it was recorded.
	event.CorrectsKey = historyEvent(entry, poshistory.ActionRegisterEntryRecorded).Key
	if review.Version > 1 {
		event.CorrectsKey = reviewKey(event.Key, review.Version-1)
	}
	event.Key = reviewKey(event.Key, review.Version)
	// A manager reviews in Finance, not at the till's session or terminal.
	event.SessionID, event.TerminalID = nil, nil
	event.EmployeeID, event.RecordedByUserID = review.ReviewedBy, review.ReviewedBy
	event.Reason = review.Reason
	event.Before = reviewedState(entry, review.Before)
	after := reviewedState(entry, review.After)
	after.ReviewedBy = review.ReviewerName
	event.After = after
	return event
}

func reviewKey(entryKey string, version int32) string {
	return fmt.Sprintf("%s:v%d", entryKey, version)
}

func reviewedState(entry domain.CashMovement, state poscontract.RegisterExpenseState) reviewState {
	return reviewState{
		Type:            entry.Type,
		Amount:          entry.Amount.Format(entry.MinorUnits),
		Currency:        entry.Currency,
		BaseAmount:      displayAmount(state.BaseAmount, state.BaseCurrency),
		BaseCurrency:    state.BaseCurrency,
		ExchangeRate:    state.ExchangeRate,
		CategoryID:      state.CategoryID,
		Category:        state.CategoryName,
		ReferenceNumber: state.Reference,
		ReceiptName:     state.Vendor,
		Description:     state.Description,
		ReviewStatus:    state.ReviewStatus,
	}
}

// displayAmount writes an exact amount with its currency's own decimals, as
// every other line of the History does.
func displayAmount(value, code string) string {
	amount, err := currency.ParseAmount(value)
	if err != nil {
		return value
	}
	minorUnits := 2
	if known, ok := currency.Lookup(code); ok {
		minorUnits = known.MinorUnits
	}
	return amount.Format(minorUnits)
}
