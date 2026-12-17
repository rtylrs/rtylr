package infrastructure

import (
	"context"
	"database/sql"
	"fmt"
	"slices"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/modules/pos/internal/outbox"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/platform/poshistory"
)

// publishRegisterEntry records, in the entry's own transaction, the fact
// Finance posts the entry from.
func publishRegisterEntry(ctx context.Context, tx *sql.Tx, q *sqlc.Queries, businessID, entryID int64, timezone string) error {
	entry, err := readRecordedEntry(ctx, q, businessID, entryID, timezone)
	if err != nil {
		return err
	}
	return outbox.Publish(ctx, tx, eventbus.Event{
		BusinessID:  businessID,
		Type:        poscontract.RegisterEntryRecordedType,
		SubjectType: poscontract.RegisterEntrySubjectType,
		SubjectID:   entryID,
		Payload:     entry,
	})
}

// RecordedEntry reads a stored entry as its fact describes it, with the
// receipt photo it has now.
func (r *Repository) RecordedEntry(ctx context.Context, businessID, entryID int64, timezone string) (poscontract.RecordedRegisterEntry, error) {
	return readRecordedEntry(ctx, r.queries, businessID, entryID, timezone)
}

// readRecordedEntry describes a stored entry to Finance. The posting date is
// the day the cash moved, in the business's reporting time zone.
func readRecordedEntry(ctx context.Context, q *sqlc.Queries, businessID, entryID int64, timezone string) (poscontract.RecordedRegisterEntry, error) {
	row, err := q.GetCashMovement(ctx, sqlc.GetCashMovementParams{BusinessID: businessID, ID: entryID})
	if err != nil {
		return poscontract.RecordedRegisterEntry{}, fmt.Errorf("read register entry %d: %w", entryID, err)
	}
	entry, err := toDomain(row)
	if err != nil {
		return poscontract.RecordedRegisterEntry{}, err
	}
	locationName, err := q.GetLocationNameForPosting(ctx, sqlc.GetLocationNameForPostingParams{BusinessID: businessID, ID: entry.BranchID})
	if err != nil {
		return poscontract.RecordedRegisterEntry{}, fmt.Errorf("read the location of register entry %d: %w", entryID, err)
	}
	when := entry.CreatedAt
	if entry.OccurredAt != nil {
		when = *entry.OccurredAt
	}
	recorded := poscontract.RecordedRegisterEntry{
		LocationID:      entry.BranchID,
		LocationName:    locationName,
		SessionID:       entry.SessionID,
		Type:            entry.Type,
		From:            entry.From.Kind,
		To:              entry.To.Kind,
		Amount:          entry.Amount.String(),
		Currency:        entry.Currency,
		OccurredOn:      localDate(when, timezone),
		Description:     entryNote(entry),
		ReferenceNumber: text(entry.ReferenceNumber),
		ReceiptName:     text(entry.ReceiptName),
		ReceiptURL:      text(entry.AttachmentURL),
	}
	if entry.CategoryID != nil {
		recorded.CategoryID = *entry.CategoryID
	}
	if entry.BaseAmount != nil {
		recorded.BaseAmount = entry.BaseAmount.String()
		recorded.BaseCurrency = entry.BaseCurrency
		recorded.ExchangeRate = entry.ExchangeRate
	}
	return recorded, nil
}

// localDate is the calendar day of t in the given time zone. An unknown or
// empty time zone falls back to UTC rather than refusing the entry.
func localDate(t time.Time, timezone string) string {
	zone, err := time.LoadLocation(strings.TrimSpace(timezone))
	if err != nil || strings.TrimSpace(timezone) == "" {
		zone = time.UTC
	}
	return t.In(zone).Format(time.DateOnly)
}

// entryNote is what Finance reads about why the cash moved: the reason in
// words, what it was for, and the cashier's note.
func entryNote(entry domain.CashMovement) string {
	var said []string
	for _, part := range []string{reasonWords(text(entry.Reason)), text(entry.Description), text(entry.Note)} {
		if part != "" && !slices.Contains(said, part) {
			said = append(said, part)
		}
	}
	return strings.Join(said, " · ")
}

// builtInReasons are the built-in cash reasons in words, in English like the
// rest of the journal text. The codes are those of the cash list in the
// reasons module.
var builtInReasons = map[string]string{
	"small_purchase":   "Small purchase",
	"delivery_cost":    "Delivery cost",
	"change_for_till":  "Change for till",
	"count_correction": "Count correction",
}

// reasonWords reads a built-in reason as words. Other says nothing by itself,
// and any other reason is the owner's or the cashier's own, kept as written.
func reasonWords(reason string) string {
	if reason == poshistory.ReasonOther {
		return ""
	}
	if words, ok := builtInReasons[reason]; ok {
		return words
	}
	return reason
}

func text(value *string) string {
	if value == nil {
		return ""
	}
	return strings.TrimSpace(*value)
}
