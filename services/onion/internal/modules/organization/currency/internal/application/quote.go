package application

import (
	"context"

	"github.com/voxire/onion/internal/platform/currency"
)

// SettingsStore reads a business's currency settings. An empty value means
// the business has not set it.
type SettingsStore interface {
	RegisterRateGapPercent(ctx context.Context, businessID int64) (string, error)
}

// Quote returns what a Register entry needs about one currency of the
// business: its decimals, whether the business accepts it, the rate in use
// and the rate gap threshold. Every read is scoped to businessID.
func (s *Service) Quote(ctx context.Context, businessID int64, code string) (currency.Quote, error) {
	normalized := currency.Normalize(code)
	accepted, err := s.List(ctx, businessID)
	if err != nil {
		return currency.Quote{}, err
	}
	base := accepted[0]
	out := currency.Quote{
		Base:                 currency.Currency{Code: base.Code, MinorUnits: base.MinorUnits},
		Currency:             currency.Currency{Code: normalized, MinorUnits: 2},
		RateGapReviewPercent: currency.DefaultRateGapReviewPercent,
	}
	if known, ok := currency.Lookup(normalized); ok {
		out.Currency.MinorUnits = known.MinorUnits
	}
	if s.settings != nil {
		threshold, err := s.settings.RegisterRateGapPercent(ctx, businessID)
		if err != nil {
			return currency.Quote{}, err
		}
		if threshold != "" {
			out.RateGapReviewPercent = threshold
		}
	}
	if normalized == base.Code {
		out.Currency, out.Accepted, out.Rate = out.Base, true, "1"
		return out, nil
	}
	for _, c := range accepted[1:] {
		if c.Code != normalized {
			continue
		}
		out.Currency.MinorUnits, out.Accepted = c.MinorUnits, true
		stored, err := s.store.Rates(ctx, businessID)
		if err != nil {
			return currency.Quote{}, err
		}
		out.Rate, _, _ = stored[c.Code].InUse()
		return out, nil
	}
	return out, nil
}
