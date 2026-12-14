package application

import (
	"context"
	"fmt"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/poshistory"
)

// closeCountState is one currency of a close as it reads in the History.
// Amounts are exact decimal strings in the currency's own decimals; counted
// and difference are absent for a currency that was not counted.
type closeCountState struct {
	Currency   string  `json:"currency"`
	Expected   string  `json:"expected"`
	Counted    *string `json:"counted,omitempty"`
	Difference *string `json:"difference,omitempty"`
}

func closeCountAfter(count domain.CloseCount) closeCountState {
	state := closeCountState{Currency: count.Currency, Expected: count.Expected.Format(count.MinorUnits)}
	if count.Counted != nil {
		counted := count.Counted.Format(count.MinorUnits)
		state.Counted = &counted
	}
	if count.Difference != nil {
		difference := count.Difference.Format(count.MinorUnits)
		state.Difference = &difference
	}
	return state
}

// recordCloseCounts writes one History line per currency of a close. Each is
// keyed by the session and the currency, so a retried close writes it once.
// A History line needs a location; a session opened with none (only ever
// before locations existed) is closed without lines, and that is logged.
func (s *Service) recordCloseCounts(ctx context.Context, businessID int64, input domain.CloseSessionInput, counts []domain.CloseCount) error {
	sess, err := s.repo.Get(ctx, businessID, input.ID)
	if err != nil {
		return err
	}
	if sess == nil {
		return domain.ErrSessionNotFound
	}
	if sess.LocationID == nil || *sess.LocationID <= 0 {
		logger.Ctx(ctx).Warn("Closed a session with no location: close counts not written to the History")
		return nil
	}
	actor := input.StaffID
	if actor == 0 {
		actor = input.OwnerID
	}
	sessionID := input.ID
	for _, count := range counts {
		event := poshistory.Event{
			BusinessID:       businessID,
			BranchID:         *sess.LocationID,
			SessionID:        &sessionID,
			EmployeeID:       actor,
			RecordedByUserID: actor,
			Action:           poshistory.ActionSessionCloseCounted,
			EntityType:       poshistory.EntitySession,
			EntityID:         &sessionID,
			Key:              fmt.Sprintf("%s:%d:%s", poshistory.ActionSessionCloseCounted, input.ID, count.Currency),
			After:            closeCountAfter(count),
		}
		if err := s.history.Record(ctx, event); err != nil {
			logger.Ctx(ctx).Error("Failed to record session close count", logger.Error(err))
			return err
		}
	}
	return nil
}
