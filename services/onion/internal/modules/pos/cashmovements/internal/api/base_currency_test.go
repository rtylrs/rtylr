package api

import (
	"context"

	"github.com/voxire/onion/internal/platform/currency"
)

// fakeQuotes stands in for Organization's currency quotes. base is the
// business base currency; accepted holds every other accepted currency with
// its decimals; rates holds the rate in use per currency.
type fakeQuotes struct {
	base      string
	accepted  map[string]int
	rates     map[string]string
	threshold string
	askedFor  []int64
}

func (f *fakeQuotes) Quote(_ context.Context, businessID int64, code string) (currency.Quote, error) {
	f.askedFor = append(f.askedFor, businessID)
	base, _ := currency.Lookup(f.base)
	q := currency.Quote{
		Base:                 base,
		Currency:             currency.Currency{Code: code, MinorUnits: 2},
		RateGapReviewPercent: currency.DefaultRateGapReviewPercent,
	}
	if f.threshold != "" {
		q.RateGapReviewPercent = f.threshold
	}
	if known, ok := currency.Lookup(code); ok {
		q.Currency = known
	}
	if code == f.base {
		q.Currency, q.Accepted, q.Rate = base, true, "1"
		return q, nil
	}
	if units, ok := f.accepted[code]; ok {
		q.Currency.MinorUnits, q.Accepted, q.Rate = units, true, f.rates[code]
	}
	return q, nil
}

// usdBase is a business with a USD base that accepts nothing else; every
// test business is created with USD.
var usdBase = &fakeQuotes{base: "USD"}
