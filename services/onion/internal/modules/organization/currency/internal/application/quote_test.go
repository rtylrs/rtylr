package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
)

type fixedSettings map[int64]string

func (f fixedSettings) RegisterRateGapPercent(_ context.Context, businessID int64) (string, error) {
	return f[businessID], nil
}

func TestQuoteGivesTheRateInUseAndDecimalsOfAnAcceptedCurrency(t *testing.T) {
	store := lebanon()
	store.rates[1]["KWD"] = domain.ExchangeRate{Code: "KWD", AutoRate: "0.31", ManualRate: "0.307"}
	svc := NewService(store, bases(map[int64]string{1: "USD"}))

	lbp, err := svc.Quote(context.Background(), 1, "lbp")
	if err != nil {
		t.Fatal(err)
	}
	if !lbp.Accepted || lbp.Rate != "89500" || lbp.Currency != (currency.Currency{Code: "LBP", MinorUnits: 2}) || lbp.Base.Code != "USD" {
		t.Fatalf("LBP quote %+v", lbp)
	}
	kwd, err := svc.Quote(context.Background(), 1, "KWD")
	if err != nil {
		t.Fatal(err)
	}
	// The override is the rate in use, and KWD keeps its three decimals.
	if !kwd.Accepted || kwd.Rate != "0.307" || kwd.Currency.MinorUnits != 3 {
		t.Fatalf("KWD quote %+v", kwd)
	}
}

func TestQuoteOfTheBaseIsAlwaysAcceptedAtRateOne(t *testing.T) {
	svc := NewService(lebanon(), bases(map[int64]string{1: "KWD"}))
	q, err := svc.Quote(context.Background(), 1, "KWD")
	if err != nil {
		t.Fatal(err)
	}
	if !q.Accepted || q.Rate != "1" || q.Currency.MinorUnits != 3 || q.Base.MinorUnits != 3 {
		t.Fatalf("base quote %+v", q)
	}
}

func TestQuoteOfACurrencyNotAcceptedSaysSoWithItsISODecimals(t *testing.T) {
	svc := NewService(lebanon(), bases(map[int64]string{1: "USD"}))
	// EUR has a stale stored rate but is not accepted: it must not be offered.
	q, err := svc.Quote(context.Background(), 1, "EUR")
	if err != nil {
		t.Fatal(err)
	}
	if q.Accepted || q.Rate != "" || q.Currency.MinorUnits != 2 {
		t.Fatalf("EUR quote %+v", q)
	}
	// Another business accepting LBP does not make it accepted here.
	other, err := svc.Quote(context.Background(), 2, "LBP")
	if err == nil && other.Accepted {
		t.Fatalf("business 2 does not accept LBP: %+v", other)
	}
}

func TestQuoteReadsTheBusinessThresholdOrTheDefault(t *testing.T) {
	store := lebanon()
	store.rows[2] = nil
	svc := NewService(store, bases(map[int64]string{1: "USD", 2: "USD"})).WithSettings(fixedSettings{1: "2.5"})
	own, _ := svc.Quote(context.Background(), 1, "LBP")
	if own.RateGapReviewPercent != "2.5" {
		t.Fatalf("business 1 threshold %q", own.RateGapReviewPercent)
	}
	unset, _ := svc.Quote(context.Background(), 2, "USD")
	if unset.RateGapReviewPercent != currency.DefaultRateGapReviewPercent {
		t.Fatalf("business 2 threshold %q", unset.RateGapReviewPercent)
	}
}
