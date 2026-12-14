package application

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
)

func lebanon() *memoryStore {
	return &memoryStore{
		rows: map[int64][]domain.AcceptedCurrency{1: {{Code: "LBP", MinorUnits: 2}, {Code: "KWD", MinorUnits: 3}}},
		rates: map[int64]map[string]domain.ExchangeRate{1: {
			"LBP": {Code: "LBP", AutoRate: "89500"},
			"EUR": {Code: "EUR", AutoRate: "0.92"},
		}},
	}
}

func TestRatesFollowTheAcceptedCurrenciesAndLeaveOutTheBase(t *testing.T) {
	svc := NewService(lebanon(), bases(map[int64]string{1: "USD"}))
	base, rates, err := svc.Rates(context.Background(), 1)
	if err != nil {
		t.Fatal(err)
	}
	if base != "USD" || len(rates) != 2 {
		t.Fatalf("base %s rates %+v", base, rates)
	}
	if rates[0].Code != "LBP" || rates[0].AutoRate != "89500" || rates[0].MinorUnits != 2 {
		t.Fatalf("LBP: %+v", rates[0])
	}
	if rates[1].Code != "KWD" || rates[1].MinorUnits != 3 {
		t.Fatalf("KWD: %+v", rates[1])
	}
	if _, source, _ := rates[1].InUse(); source != domain.SourceNone {
		t.Fatalf("KWD has no rate yet, got source %s", source)
	}
}

func TestSetRateStoresTheCanonicalRateForAnAcceptedCurrency(t *testing.T) {
	store := lebanon()
	svc := NewService(store, bases(map[int64]string{1: "USD"}))
	got, err := svc.SetRate(context.Background(), 1, 7, " lbp", "089500.50")
	if err != nil {
		t.Fatal(err)
	}
	if got.ManualRate != "89500.5" || got.MinorUnits != 2 || len(store.set) != 1 || store.set[0] != "LBP=89500.5" {
		t.Fatalf("got %+v, stored %v", got, store.set)
	}
}

func TestSetRateRefusesTheBaseOthersAndBadRates(t *testing.T) {
	store := lebanon()
	svc := NewService(store, bases(map[int64]string{1: "USD"}))
	ctx := context.Background()
	if _, err := svc.SetRate(ctx, 1, 7, "usd", "1"); !errors.Is(err, domain.ErrBaseRate) {
		t.Fatalf("base: %v", err)
	}
	if _, err := svc.SetRate(ctx, 1, 7, "EUR", "0.9"); !errors.Is(err, domain.ErrNotAccepted) {
		t.Fatalf("EUR is not accepted: %v", err)
	}
	if _, err := svc.SetRate(ctx, 1, 7, "LBP", "0"); !errors.Is(err, domain.ErrInvalidRate) {
		t.Fatalf("zero: %v", err)
	}
	if _, err := svc.ClearRate(ctx, 1, 7, "USD"); !errors.Is(err, domain.ErrBaseRate) {
		t.Fatalf("clear base: %v", err)
	}
	if len(store.set)+len(store.cleared) != 0 {
		t.Fatalf("stored %v %v", store.set, store.cleared)
	}
}

func TestRateChangesPageThroughTheLog(t *testing.T) {
	store := lebanon()
	store.changes = 5
	svc := NewService(store, bases(map[int64]string{1: "USD"}))
	ctx := context.Background()

	first, next, err := svc.RateChanges(ctx, 1, "LBP", 0, 2)
	if err != nil || len(first) != 2 || first[0].ID != 5 || next != 4 {
		t.Fatalf("first page %+v next %d %v", first, next, err)
	}
	second, next, err := svc.RateChanges(ctx, 1, "LBP", next, 2)
	if err != nil || len(second) != 2 || second[0].ID != 3 || next != 2 {
		t.Fatalf("second page %+v next %d %v", second, next, err)
	}
	last, next, err := svc.RateChanges(ctx, 1, "LBP", next, 2)
	if err != nil || len(last) != 1 || last[0].ID != 1 || next != 0 {
		t.Fatalf("last page %+v next %d %v", last, next, err)
	}
}
