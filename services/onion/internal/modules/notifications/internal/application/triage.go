package application

import (
	"context"
	"fmt"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/platform/wsbus"
)

// maxBulk bounds how many notifications one bulk action touches.
const maxBulk = 200

// maxPause is the longest pause a person can set.
const maxPause = 30 * 24 * time.Hour

type bulkRepository interface {
	Bulk(ctx context.Context, businessID, userID int64, action string, ids []int64, until *time.Time) (int64, error)
}

type pauseStore interface {
	SetPausedUntil(ctx context.Context, businessID, userID int64, until *time.Time, releaseAt time.Time) error
}

// Bulk marks several of the person's notifications read, unread or done, or
// snoozes them until a time in the next 30 days. Ids that are not theirs are
// left alone. It reports how many it changed.
func (s *Service) Bulk(ctx context.Context, businessID, userID int64, action string, ids []int64, until *time.Time) (int64, error) {
	repo, ok := s.repo.(bulkRepository)
	if !ok {
		return 0, ErrNotConfigured
	}
	switch action {
	case domain.BulkRead, domain.BulkUnread, domain.BulkDone:
		until = nil
	case domain.BulkSnooze:
		now := s.clock()
		if until == nil || !until.After(now) || until.Sub(now) > maxSnooze {
			return 0, fmt.Errorf("%w: snooze must end within 30 days", ErrInvalidPreference)
		}
	default:
		return 0, fmt.Errorf("%w: unknown action", ErrInvalidPreference)
	}
	clean, err := bulkIDs(ids)
	if err != nil {
		return 0, err
	}
	changed, err := repo.Bulk(ctx, businessID, userID, action, clean, until)
	if err != nil {
		return 0, err
	}
	invalidateNotificationsScope(ctx, businessID, userID)
	wsbus.Publish(wsbus.Event{
		Topic:    fmt.Sprintf("user:%d", userID),
		Type:     "notification.updated",
		EntityID: userID,
	})
	return changed, nil
}

// bulkIDs drops duplicates and refuses an empty, oversized or invalid list.
func bulkIDs(ids []int64) ([]int64, error) {
	if len(ids) == 0 || len(ids) > maxBulk {
		return nil, fmt.Errorf("%w: choose between 1 and %d notifications", ErrInvalidPreference, maxBulk)
	}
	seen := make(map[int64]struct{}, len(ids))
	out := make([]int64, 0, len(ids))
	for _, id := range ids {
		if id <= 0 {
			return nil, fmt.Errorf("%w: invalid notification id", ErrInvalidPreference)
		}
		if _, dup := seen[id]; dup {
			continue
		}
		seen[id] = struct{}{}
		out = append(out, id)
	}
	return out, nil
}

// Pause holds the person's email and push in this workspace until a time in
// the next 30 days; the bell still fills. A nil time resumes them now, and
// anything held goes out on the next run if it is still unread.
func (s *Service) Pause(ctx context.Context, businessID, userID int64, until *time.Time) error {
	store, ok := s.repo.(pauseStore)
	if !ok {
		return ErrNotConfigured
	}
	now := s.clock().UTC()
	releaseAt := now
	if until != nil {
		if !until.After(now) || until.Sub(now) > maxPause {
			return fmt.Errorf("%w: a pause must end within 30 days", ErrInvalidPreference)
		}
		utc := until.UTC()
		until = &utc
		releaseAt = utc
	}
	return store.SetPausedUntil(ctx, businessID, userID, until, releaseAt)
}
