package api

import (
	"context"
	"encoding/json"
	"net/http"
	"strconv"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/platform/posoperator"
)

// entryState is how a Register entry reads in the History, before or after
// a change. Amounts are exact decimal strings.
type entryState struct {
	Type            string  `json:"type"`
	CustomerID      int64   `json:"customer_id,omitempty"`
	Amount          string  `json:"amount"`
	Currency        string  `json:"currency"`
	ExchangeRate    string  `json:"exchange_rate,omitempty"`
	ServerRate      string  `json:"server_exchange_rate,omitempty"`
	RateFlag        string  `json:"rate_flag,omitempty"`
	BaseAmount      *string `json:"base_amount,omitempty"`
	BaseCurrency    string  `json:"base_currency,omitempty"`
	PaymentMethod   string  `json:"payment_method,omitempty"`
	CategoryID      *int64  `json:"category_id,omitempty"`
	From            string  `json:"from,omitempty"`
	FromID          *int64  `json:"from_id,omitempty"`
	To              string  `json:"to,omitempty"`
	ToID            *int64  `json:"to_id,omitempty"`
	ReferenceNumber *string `json:"reference_number,omitempty"`
	ReceiptName     *string `json:"receipt_name,omitempty"`
	AttachmentURL   *string `json:"attachment_url,omitempty"`
	Description     *string `json:"description,omitempty"`
	Reason          *string `json:"reason,omitempty"`
	ReviewStatus    string  `json:"review_status,omitempty"`
	ClientEntryID   *string `json:"client_entry_id,omitempty"`
	SwapKey         *string `json:"swap_key,omitempty"`
	OccurredAt      string  `json:"occurred_at,omitempty"`
}

func historyState(entry domain.CashMovement) entryState {
	state := entryState{
		Type:            entry.Type,
		CustomerID:      entry.CustomerID,
		Amount:          entry.Amount.Format(entry.MinorUnits),
		Currency:        entry.Currency,
		ExchangeRate:    entry.ExchangeRate,
		ServerRate:      entry.ServerExchangeRate,
		RateFlag:        entry.RateFlag,
		BaseCurrency:    entry.BaseCurrency,
		PaymentMethod:   entry.PaymentMethod,
		CategoryID:      entry.CategoryID,
		From:            entry.From.Kind,
		FromID:          entry.From.ID,
		To:              entry.To.Kind,
		ToID:            entry.To.ID,
		ReferenceNumber: entry.ReferenceNumber,
		ReceiptName:     entry.ReceiptName,
		AttachmentURL:   entry.AttachmentURL,
		Description:     entry.Description,
		Reason:          entry.Reason,
		ReviewStatus:    entry.ReviewStatus,
		ClientEntryID:   entry.ClientEntryID,
		SwapKey:         entry.SwapKey,
	}
	if entry.BaseAmount != nil {
		base := entry.BaseAmount.Format(entry.BaseMinorUnits)
		state.BaseAmount = &base
	}
	if entry.OccurredAt != nil {
		state.OccurredAt = entry.OccurredAt.UTC().Format(time.RFC3339)
	}
	return state
}

// historyEvent fills in where the event happened from the entry.
func historyEvent(entry domain.CashMovement, action string) poshistory.Event {
	id := entry.ID
	event := poshistory.Event{
		BusinessID: entry.BusinessID,
		BranchID:   entry.BranchID,
		TerminalID: entry.TerminalID,
		Action:     action,
		EntityType: poshistory.EntityRegisterEntry,
		EntityID:   &id,
		Key:        action + ":" + strconv.FormatInt(entry.ID, 10),
	}
	if entry.SessionID > 0 {
		session := entry.SessionID
		event.SessionID = &session
	}
	return event
}

// maxHistoryReason is the longest reason a History line keeps, in characters.
const maxHistoryReason = 255

// historyReason is an entry's reason as its History line keeps it. An entry
// may hold a longer one than a line can, and a line that failed to write
// would fail an entry whose cash has already moved, so the end is cut off.
// The entry keeps the whole reason.
func historyReason(reason *string) string {
	if reason == nil {
		return ""
	}
	if runes := []rune(*reason); len(runes) > maxHistoryReason {
		return string(runes[:maxHistoryReason-1]) + "…"
	}
	return *reason
}

// recordedEvent is the History line for a new Register entry. It names the
// people stored on the entry, so a retried create records the first attempt.
func recordedEvent(entry domain.CashMovement) poshistory.Event {
	event := historyEvent(entry, poshistory.ActionRegisterEntryRecorded)
	event.EmployeeID = entry.EmployeeID
	event.PosUserID = entry.PosUserID
	if entry.RecordedByUserID != nil {
		event.RecordedByUserID = *entry.RecordedByUserID
	}
	event.Reason = historyReason(entry.Reason)
	if entry.Note != nil {
		event.Note = *entry.Note
	}
	event.After = historyState(entry)
	return event
}

// rateFlagState is how a flagged rate reads in the History.
type rateFlagState struct {
	Flag         string `json:"flag"`
	Currency     string `json:"currency"`
	ExchangeRate string `json:"exchange_rate,omitempty"`
	ServerRate   string `json:"server_exchange_rate,omitempty"`
	// GapPercent is how far the entry's rate is from the server's, in
	// percent of the server's, to two decimals.
	GapPercent string `json:"gap_percent,omitempty"`
}

// rateFlaggedEvent is the History line marking an entry's rate for review.
// Like the entry's own line, it names the people stored on the entry, so a
// retried create records it once.
func rateFlaggedEvent(entry domain.CashMovement) poshistory.Event {
	event := historyEvent(entry, poshistory.ActionRegisterRateFlagged)
	event.EmployeeID = entry.EmployeeID
	event.PosUserID = entry.PosUserID
	if entry.RecordedByUserID != nil {
		event.RecordedByUserID = *entry.RecordedByUserID
	}
	event.Reason = entry.RateFlag
	state := rateFlagState{
		Flag:         entry.RateFlag,
		Currency:     entry.Currency,
		ExchangeRate: entry.ExchangeRate,
		ServerRate:   entry.ServerExchangeRate,
	}
	if entry.ExchangeRate != "" && entry.ServerExchangeRate != "" {
		if gap, err := currency.RateGapPercent(entry.ExchangeRate, entry.ServerExchangeRate); err == nil {
			state.GapPercent = gap.FloatString(2)
		}
	}
	event.After = state
	return event
}

// swapLegState is one side of a swap as it reads in the History.
type swapLegState struct {
	Amount       string `json:"amount"`
	Currency     string `json:"currency"`
	ExchangeRate string `json:"exchange_rate,omitempty"`
	RateFlag     string `json:"rate_flag,omitempty"`
	EntryID      int64  `json:"entry_id"`
}

type swapState struct {
	SwapKey string       `json:"swap_key"`
	Out     swapLegState `json:"out"`
	In      swapLegState `json:"in"`
}

func swapLeg(entry domain.CashMovement) swapLegState {
	return swapLegState{
		Amount:       entry.Amount.Format(entry.MinorUnits),
		Currency:     entry.Currency,
		ExchangeRate: entry.ExchangeRate,
		RateFlag:     entry.RateFlag,
		EntryID:      entry.ID,
	}
}

// swappedEvent is the History line for a currency swap. It points at the leg
// that left the drawer and names the people stored on it, so a retried swap
// records it once.
func swappedEvent(swap domain.CurrencySwap) poshistory.Event {
	event := historyEvent(swap.Out, poshistory.ActionRegisterCurrencySwapped)
	event.EmployeeID = swap.Out.EmployeeID
	event.PosUserID = swap.Out.PosUserID
	if swap.Out.RecordedByUserID != nil {
		event.RecordedByUserID = *swap.Out.RecordedByUserID
	}
	event.Reason = historyReason(swap.Out.Reason)
	event.After = swapState{SwapKey: swap.Key, Out: swapLeg(swap.Out), In: swapLeg(swap.In)}
	return event
}

// receiptEvent is the History line for a photo added to an entry that had
// none, by the person acting now.
func receiptEvent(entry domain.CashMovement, actor posoperator.Actor) poshistory.Event {
	event := historyEvent(entry, poshistory.ActionRegisterReceiptAdded)
	event.EmployeeID = actor.EmployeeID
	event.PosUserID = actor.PosUserID
	event.RecordedByUserID = actor.RecorderID
	before := entry
	before.AttachmentURL = nil
	event.Before = historyState(before)
	event.After = historyState(entry)
	return event
}

// photoLineOwed reports whether an entry holding a photo still owes the line
// for adding it: the entry's own line shows it stored without one, and no
// photo line exists yet. A photo that came with the entry owes nothing.
func (a *CashAPI) photoLineOwed(ctx context.Context, entry domain.CashMovement) (bool, error) {
	photoKey := historyEvent(entry, poshistory.ActionRegisterReceiptAdded).Key
	if _, found, err := a.History.After(ctx, entry.BusinessID, photoKey); err != nil || found {
		return false, historyReadError(ctx, err)
	}
	after, found, err := a.History.After(ctx, entry.BusinessID, historyEvent(entry, poshistory.ActionRegisterEntryRecorded).Key)
	if err != nil || !found {
		return false, historyReadError(ctx, err)
	}
	var stored entryState
	if err := json.Unmarshal(after, &stored); err != nil {
		return false, historyReadError(ctx, err)
	}
	return stored.AttachmentURL == nil, nil
}

func historyReadError(ctx context.Context, err error) error {
	if err == nil {
		return nil
	}
	logger.Ctx(ctx).Error("Failed to read POS History", logger.Error(err))
	return onekiterrors.New(http.StatusInternalServerError, "Failed to record the entry in History")
}

// requireHistory refuses a Register write when the server cannot record it
// in the History. The till keeps the entry and retries.
func (a *CashAPI) requireHistory() error {
	if a.History == nil {
		return onekiterrors.New(http.StatusServiceUnavailable, "The Register cannot record entries right now")
	}
	return nil
}

// record writes a History line after the entry is stored. On failure the
// request fails so the till retries; the retry finds the stored entry and
// writes the line again, which lands once.
func (a *CashAPI) record(ctx context.Context, event poshistory.Event) error {
	if err := a.History.Record(ctx, event); err != nil {
		logger.Ctx(ctx).Error("Failed to record POS History", logger.Error(err), logger.String("action", event.Action))
		return onekiterrors.New(http.StatusInternalServerError, "Failed to record the entry in History")
	}
	return nil
}
