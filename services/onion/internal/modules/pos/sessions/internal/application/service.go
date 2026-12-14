package application

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/poshistory"
)

const (
	posSessionsScope = "pos_sessions"
	posSessionsTTL   = 30 * time.Second
)

type repository interface {
	List(ctx context.Context, ownerID int64) ([]domain.Session, error)
	Get(ctx context.Context, ownerID, id int64) (*domain.Session, error)
	Open(ctx context.Context, input domain.OpenSessionInput) (int64, error)
	Close(ctx context.Context, input domain.CloseSessionInput) error
	CloseCounts(ctx context.Context, businessID, sessionID, staffID int64) ([]domain.CloseCount, error)
	SessionCash(ctx context.Context, businessID, sessionID int64) (domain.SessionCash, error)
}

type Service struct {
	repo    repository
	history poshistory.Recorder
}

// WithHistory records each currency of every close in the POS History.
func (s *Service) WithHistory(history poshistory.Recorder) *Service {
	s.history = history
	return s
}

func NewService(_ context.Context, repo repository) *Service {
	return &Service{repo: repo}
}

func invalidatePosSessionsScope(ctx context.Context, businessID int64) {
	cacher.InvalidateScope(ctx, cacheKeys.ScopedPrefix(posSessionsScope, businessID))
}

func (s *Service) List(ctx context.Context, businessID int64) ([]domain.Session, error) {
	return cacher.Of[[]domain.Session]().GetOrComputeSingle(ctx,
		cacheKeys.Scoped(posSessionsScope, businessID, "list|domain=v2"),
		func(ctx context.Context) ([]domain.Session, error) {
			return s.repo.List(ctx, businessID)
		},
		cacher.WithExpiry(ctx, posSessionsTTL),
	)
}

func (s *Service) Get(ctx context.Context, businessID, id int64) (*domain.Session, error) {
	key := cacheKeys.Scoped(posSessionsScope, businessID, fmt.Sprintf("id=%d", id))
	return cacher.Of[*domain.Session]().GetOrComputeSingle(ctx, key+"|domain=v2",
		func(ctx context.Context) (*domain.Session, error) {
			return s.repo.Get(ctx, businessID, id)
		},
		cacher.WithExpiry(ctx, posSessionsTTL),
	)
}

func (s *Service) Open(ctx context.Context, input domain.OpenSessionInput) (int64, error) {
	if err := domain.ValidateOpenSessionInput(input); err != nil {
		return 0, err
	}
	id, err := s.repo.Open(ctx, input)
	if err != nil {
		return 0, err
	}
	invalidatePosSessionsScope(ctx, input.BusinessID)
	return id, nil
}

// Cash returns the cash a session handled and what its drawer should hold.
// Like closing, a staff caller sees only the session they opened. It is read
// live, never from cache, because every sale changes it.
func (s *Service) Cash(ctx context.Context, businessID, staffID, sessionID int64) (domain.SessionCash, error) {
	sess, err := s.repo.Get(ctx, businessID, sessionID)
	if err != nil {
		return domain.SessionCash{}, err
	}
	if sess == nil || (staffID != 0 && (sess.StaffID == nil || *sess.StaffID != staffID)) {
		return domain.SessionCash{}, domain.ErrSessionNotFound
	}
	return s.repo.SessionCash(ctx, businessID, sessionID)
}

// Close closes a session and records the cash counted in each of its
// currencies. The session's own currency is counted as the closing float; the
// drawer's other currencies are counted in input.Counts, and one left out is
// recorded as not counted. Each currency's line goes to the POS History.
//
// Retrying a close the server already recorded returns the counts first
// stored and writes any History line still owed, so a close queued offline
// can be sent again safely.
func (s *Service) Close(ctx context.Context, input domain.CloseSessionInput) ([]domain.CloseCount, error) {
	if err := domain.ValidateCloseSessionInput(input); err != nil {
		return nil, err
	}
	if s.history == nil {
		return nil, errors.New("pos sessions: history is not configured")
	}
	// Close records the same expected figure Day Summary showed, so the stored
	// variance matches what the cashier saw.
	businessID := input.BusinessID
	if businessID == 0 {
		businessID = input.OwnerID
	}
	// Cash checks the session is the caller's before anything is counted, so
	// another staff member's drawer answers 404 whatever the counts hold.
	cash, err := s.Cash(ctx, businessID, input.StaffID, input.ID)
	if err != nil {
		return nil, err
	}
	closing, err := currency.AmountFromFloat64(input.ClosingFloat)
	if err != nil {
		return nil, fmt.Errorf("%w: %w", domain.ErrInvalidClose, err)
	}
	counts, err := domain.BuildCloseCounts(cash, closing, input.Counts)
	if err != nil {
		return nil, err
	}
	input.ExpectedCash = cash.Expected()
	input.CloseCounts = counts
	if err := s.repo.Close(ctx, input); err != nil {
		if !errors.Is(err, domain.ErrSessionNotFound) {
			return nil, err
		}
		stored, readErr := s.repo.CloseCounts(ctx, businessID, input.ID, input.StaffID)
		if readErr != nil {
			return nil, readErr
		}
		if len(stored) == 0 {
			return nil, err
		}
		counts = stored
	} else {
		invalidatePosSessionsScope(ctx, businessID)
	}
	if err := s.recordCloseCounts(ctx, businessID, input, counts); err != nil {
		return nil, err
	}
	return counts, nil
}
