package infrastructure

import (
	"context"
	"database/sql"
	"fmt"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/modules/pos/internal/outbox"
	"github.com/voxire/onion/internal/platform/eventbus"
)

// publishRegisterEntry records, in the entry's own transaction, the fact
// Finance posts the entry from. The posting date is the day the cash moved, in
// the business's reporting time zone.
func publishRegisterEntry(ctx context.Context, tx *sql.Tx, q *sqlc.Queries, params sqlc.CreateCashMovementParams, entryID int64, occurredAt *time.Time, timezone string) error {
	locationName, err := q.GetLocationNameForPosting(ctx, sqlc.GetLocationNameForPostingParams{BusinessID: params.BusinessID, ID: params.BranchID})
	if err != nil {
		return fmt.Errorf("read the location of register entry %d: %w", entryID, err)
	}
	when := time.Now()
	if occurredAt != nil {
		when = *occurredAt
	}
	return outbox.Publish(ctx, tx, eventbus.Event{
		BusinessID:  params.BusinessID,
		Type:        poscontract.RegisterEntryRecordedType,
		SubjectType: poscontract.RegisterEntrySubjectType,
		SubjectID:   entryID,
		Payload: poscontract.RecordedRegisterEntry{
			LocationID:   params.BranchID,
			LocationName: locationName,
			SessionID:    params.SessionID,
			Type:         params.Type,
			From:         params.FromPlace,
			To:           params.ToPlace,
			Amount:       params.Amount,
			Currency:     params.Currency,
			OccurredOn:   localDate(when, timezone),
			Description:  entryNote(params),
		},
	})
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

func entryNote(params sqlc.CreateCashMovementParams) string {
	if params.Description.Valid && strings.TrimSpace(params.Description.String) != "" {
		return strings.TrimSpace(params.Description.String)
	}
	if params.Reason.Valid {
		return strings.TrimSpace(params.Reason.String)
	}
	return ""
}
