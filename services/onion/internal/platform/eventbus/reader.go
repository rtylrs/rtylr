package eventbus

import (
	"context"
	"database/sql"
	"errors"
	"time"

	sqlc "github.com/voxire/onion/internal/platform/eventbus/internal/infrastructure/persistence/sqlc"
)

var ErrEventNotFound = errors.New("event not found")

type SQLReader struct{ queries *sqlc.Queries }

func NewSQLReader(db *sql.DB) *SQLReader {
	return &SQLReader{queries: sqlc.New(db)}
}

func (r *SQLReader) GetEvent(ctx context.Context, eventID uint64, businessID int64) (Event, error) {
	row, err := r.queries.GetEvent(ctx, sqlc.GetEventParams{ID: eventID, BusinessID: businessID})
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return Event{}, ErrEventNotFound
		}
		return Event{}, err
	}
	return Event{
		ID:          row.ID,
		BusinessID:  row.BusinessID,
		Type:        row.EventType,
		SubjectType: row.SubjectType,
		SubjectID:   row.SubjectID,
		OccurredAt:  row.OccurredAt,
		Payload:     []byte(row.Payload),
	}, nil
}

// DispatchedEvent is an event the dispatcher has marked dispatched.
type DispatchedEvent struct {
	Event
	DispatchedAt time.Time
}

// ListDispatched pages the events of one type dispatched since the given time,
// after the given event id, in id order. It reads every business, for a worker
// that catches up on facts; the caller acts on each under its own business.
func (r *SQLReader) ListDispatched(ctx context.Context, eventType string, since time.Time, afterID uint64, limit int32) ([]DispatchedEvent, error) {
	rows, err := r.queries.ListDispatchedEventsOfType(ctx, sqlc.ListDispatchedEventsOfTypeParams{
		EventType: eventType,
		Since:     sql.NullTime{Time: since.UTC(), Valid: true},
		AfterID:   afterID,
		Limit:     limit,
	})
	if err != nil {
		return nil, err
	}
	out := make([]DispatchedEvent, 0, len(rows))
	for _, row := range rows {
		out = append(out, DispatchedEvent{
			Event: Event{
				ID:          row.ID,
				BusinessID:  row.BusinessID,
				Type:        row.EventType,
				SubjectType: row.SubjectType,
				SubjectID:   row.SubjectID,
				OccurredAt:  row.OccurredAt,
				Payload:     []byte(row.Payload),
			},
			DispatchedAt: row.DispatchedAt.Time,
		})
	}
	return out, nil
}
