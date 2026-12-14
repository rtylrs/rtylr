package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
)

const (
	defaultChangesPage = 20
	maxChangesPage     = 100
)

// Rates returns the base currency and the rate of every other accepted
// currency, in the order the currencies were added. A currency with no rate
// yet comes back with source "none".
func (s *Service) Rates(ctx context.Context, businessID int64) (string, []domain.ExchangeRate, error) {
	accepted, err := s.List(ctx, businessID)
	if err != nil {
		return "", nil, err
	}
	stored, err := s.store.Rates(ctx, businessID)
	if err != nil {
		return "", nil, err
	}
	base := accepted[0].Code
	out := make([]domain.ExchangeRate, 0, len(accepted)-1)
	for _, c := range accepted[1:] {
		rate := stored[c.Code]
		rate.Code, rate.MinorUnits = c.Code, c.MinorUnits
		out = append(out, rate)
	}
	return base, out, nil
}

// SetRate overrides the rate for an accepted currency.
func (s *Service) SetRate(ctx context.Context, businessID, userID int64, code, rate string) (domain.ExchangeRate, error) {
	accepted, err := s.acceptedOther(ctx, businessID, code)
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	canonical, err := domain.ParseRate(rate)
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	out, err := s.store.SetManualRate(ctx, businessID, userID, accepted.Code, canonical, s.now())
	out.MinorUnits = accepted.MinorUnits
	return out, err
}

// ClearRate removes the override on an accepted currency, so its automatic
// rate is used again.
func (s *Service) ClearRate(ctx context.Context, businessID, userID int64, code string) (domain.ExchangeRate, error) {
	accepted, err := s.acceptedOther(ctx, businessID, code)
	if err != nil {
		return domain.ExchangeRate{}, err
	}
	out, err := s.store.ClearManualRate(ctx, businessID, userID, accepted.Code, s.now())
	out.MinorUnits = accepted.MinorUnits
	return out, err
}

// RateChanges returns one page of a currency's change log, newest first, and
// the id to pass for the next page (0 on the last page).
func (s *Service) RateChanges(ctx context.Context, businessID int64, code string, beforeID int64, pageSize int) ([]domain.RateChange, int64, error) {
	if pageSize <= 0 {
		pageSize = defaultChangesPage
	}
	if pageSize > maxChangesPage {
		pageSize = maxChangesPage
	}
	changes, err := s.store.RateChanges(ctx, businessID, currency.Normalize(code), beforeID, pageSize+1)
	if err != nil {
		return nil, 0, err
	}
	if len(changes) <= pageSize {
		return changes, 0, nil
	}
	changes = changes[:pageSize]
	return changes, changes[pageSize-1].ID, nil
}

// acceptedOther returns the accepted currency for code, refusing the base and
// any currency the business does not accept.
func (s *Service) acceptedOther(ctx context.Context, businessID int64, code string) (domain.AcceptedCurrency, error) {
	normalized := currency.Normalize(code)
	accepted, err := s.List(ctx, businessID)
	if err != nil {
		return domain.AcceptedCurrency{}, err
	}
	for _, c := range accepted {
		if c.Code != normalized {
			continue
		}
		if c.IsBase {
			return domain.AcceptedCurrency{}, domain.ErrBaseRate
		}
		return c, nil
	}
	return domain.AcceptedCurrency{}, domain.ErrNotAccepted
}
