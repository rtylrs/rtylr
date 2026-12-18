package application

import (
	"context"
	"fmt"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
)

// Store is the persistence the service needs, always scoped to one business.
type Store interface {
	List(ctx context.Context, businessID int64) ([]domain.AcceptedCurrency, error)
	Accept(ctx context.Context, businessID, userID int64, currency domain.AcceptedCurrency) (domain.AcceptedCurrency, error)
	Remove(ctx context.Context, businessID, userID int64, code string) error

	Rates(ctx context.Context, businessID int64) (map[string]domain.ExchangeRate, error)
	SetManualRate(ctx context.Context, businessID, userID int64, code, rate string) (domain.ExchangeRate, error)
	ClearManualRate(ctx context.Context, businessID, userID int64, code string) (domain.ExchangeRate, error)
	RateChanges(ctx context.Context, businessID int64, code string, beforeID int64, limit int) ([]domain.RateChange, error)
}

// BaseCurrencyReader returns the business's base currency code from the
// business record, its one source.
type BaseCurrencyReader func(ctx context.Context, businessID int64) (string, error)

type Service struct {
	store    Store
	base     BaseCurrencyReader
	settings SettingsStore
}

func NewService(store Store, base BaseCurrencyReader) *Service {
	return &Service{store: store, base: base}
}

// WithSettings lets Quote read the business's own rate gap threshold. Without
// it every business uses the default.
func (s *Service) WithSettings(settings SettingsStore) *Service {
	s.settings = settings
	return s
}

// List returns the base currency first, then every other accepted currency in
// the order it was added.
func (s *Service) List(ctx context.Context, businessID int64) ([]domain.AcceptedCurrency, error) {
	base, err := s.baseCurrency(ctx, businessID)
	if err != nil {
		return nil, err
	}
	others, err := s.store.List(ctx, businessID)
	if err != nil {
		return nil, err
	}
	out := make([]domain.AcceptedCurrency, 0, len(others)+1)
	out = append(out, base)
	for _, c := range others {
		if c.Code == base.Code {
			continue
		}
		out = append(out, c)
	}
	return out, nil
}

// Add accepts one more currency. The base currency is already accepted, so
// adding it returns it unchanged.
func (s *Service) Add(ctx context.Context, businessID, userID int64, code string) (domain.AcceptedCurrency, error) {
	known, ok := currency.Lookup(code)
	if !ok {
		return domain.AcceptedCurrency{}, domain.ErrUnknownCurrency
	}
	base, err := s.baseCurrency(ctx, businessID)
	if err != nil {
		return domain.AcceptedCurrency{}, err
	}
	if known.Code == base.Code {
		return base, nil
	}
	return s.store.Accept(ctx, businessID, userID, domain.AcceptedCurrency{Code: known.Code, MinorUnits: known.MinorUnits})
}

// Remove stops accepting a currency and forgets its rates. The base currency
// cannot be removed.
func (s *Service) Remove(ctx context.Context, businessID, userID int64, code string) error {
	normalized := currency.Normalize(code)
	base, err := s.baseCurrency(ctx, businessID)
	if err != nil {
		return err
	}
	if normalized == base.Code {
		return domain.ErrBaseCurrency
	}
	return s.store.Remove(ctx, businessID, userID, normalized)
}

func (s *Service) baseCurrency(ctx context.Context, businessID int64) (domain.AcceptedCurrency, error) {
	if s.base == nil {
		return domain.AcceptedCurrency{}, fmt.Errorf("base currency reader is not configured")
	}
	code, err := s.base(ctx, businessID)
	if err != nil {
		return domain.AcceptedCurrency{}, err
	}
	code = currency.Normalize(code)
	// A business whose stored base is not a known code keeps it as is, with
	// the usual two decimals, rather than losing its base.
	minorUnits := 2
	if known, ok := currency.Lookup(code); ok {
		minorUnits = known.MinorUnits
	}
	return domain.AcceptedCurrency{Code: code, MinorUnits: minorUnits, IsBase: true}, nil
}
