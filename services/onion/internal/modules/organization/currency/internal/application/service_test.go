package application

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
)

type memoryStore struct {
	rows     map[int64][]domain.AcceptedCurrency
	accepted []string
	removed  []string
	rates    map[int64]map[string]domain.ExchangeRate
	set      []string
	cleared  []string
	changes  int64
}

func (m *memoryStore) List(_ context.Context, businessID int64) ([]domain.AcceptedCurrency, error) {
	return m.rows[businessID], nil
}

func (m *memoryStore) Accept(_ context.Context, businessID, _ int64, c domain.AcceptedCurrency) (domain.AcceptedCurrency, error) {
	m.accepted = append(m.accepted, c.Code)
	m.rows[businessID] = append(m.rows[businessID], c)
	return c, nil
}

func (m *memoryStore) Remove(_ context.Context, _, _ int64, code string) error {
	m.removed = append(m.removed, code)
	return nil
}

func (m *memoryStore) Rates(_ context.Context, businessID int64) (map[string]domain.ExchangeRate, error) {
	return m.rates[businessID], nil
}

func (m *memoryStore) SetManualRate(_ context.Context, _, _ int64, code, rate string) (domain.ExchangeRate, error) {
	m.set = append(m.set, code+"="+rate)
	return domain.ExchangeRate{Code: code, ManualRate: rate, ManualRateAt: time.Date(2026, 12, 14, 8, 0, 0, 0, time.UTC)}, nil
}

func (m *memoryStore) ClearManualRate(_ context.Context, _, _ int64, code string) (domain.ExchangeRate, error) {
	m.cleared = append(m.cleared, code)
	return domain.ExchangeRate{Code: code}, nil
}

func (m *memoryStore) RateChanges(_ context.Context, _ int64, _ string, beforeID int64, limit int) ([]domain.RateChange, error) {
	var out []domain.RateChange
	for id := m.changes; id >= 1 && len(out) < limit; id-- {
		if beforeID > 0 && id >= beforeID {
			continue
		}
		out = append(out, domain.RateChange{ID: id})
	}
	return out, nil
}

func bases(codes map[int64]string) BaseCurrencyReader {
	return func(_ context.Context, businessID int64) (string, error) {
		return codes[businessID], nil
	}
}

func TestListPutsTheBaseFirstAndNeverTwice(t *testing.T) {
	store := &memoryStore{rows: map[int64][]domain.AcceptedCurrency{
		1: {{Code: "LBP", MinorUnits: 2}, {Code: "USD", MinorUnits: 2}, {Code: "EUR", MinorUnits: 2}},
	}}
	svc := NewService(store, bases(map[int64]string{1: " usd "}))

	got, err := svc.List(context.Background(), 1)
	if err != nil {
		t.Fatal(err)
	}
	want := []domain.AcceptedCurrency{
		{Code: "USD", MinorUnits: 2, IsBase: true},
		{Code: "LBP", MinorUnits: 2},
		{Code: "EUR", MinorUnits: 2},
	}
	if len(got) != len(want) {
		t.Fatalf("got %+v, want %+v", got, want)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Fatalf("at %d got %+v, want %+v", i, got[i], want[i])
		}
	}
}

func TestListGivesAThreeDecimalBaseItsDecimals(t *testing.T) {
	svc := NewService(&memoryStore{rows: map[int64][]domain.AcceptedCurrency{}}, bases(map[int64]string{2: "KWD"}))
	got, err := svc.List(context.Background(), 2)
	if err != nil {
		t.Fatal(err)
	}
	if len(got) != 1 || got[0] != (domain.AcceptedCurrency{Code: "KWD", MinorUnits: 3, IsBase: true}) {
		t.Fatalf("got %+v", got)
	}
}

func TestAddStoresTheISODecimals(t *testing.T) {
	store := &memoryStore{rows: map[int64][]domain.AcceptedCurrency{}}
	svc := NewService(store, bases(map[int64]string{1: "USD"}))

	got, err := svc.Add(context.Background(), 1, 7, "bhd")
	if err != nil {
		t.Fatal(err)
	}
	if got != (domain.AcceptedCurrency{Code: "BHD", MinorUnits: 3}) {
		t.Fatalf("got %+v", got)
	}
}

func TestAddRefusesWhatIsNotACurrency(t *testing.T) {
	store := &memoryStore{rows: map[int64][]domain.AcceptedCurrency{}}
	svc := NewService(store, bases(map[int64]string{1: "USD"}))

	for _, code := range []string{"XYZ", "XAU", "us"} {
		if _, err := svc.Add(context.Background(), 1, 7, code); !errors.Is(err, domain.ErrUnknownCurrency) {
			t.Fatalf("%s: got %v, want ErrUnknownCurrency", code, err)
		}
	}
	if len(store.accepted) != 0 {
		t.Fatalf("stored %v", store.accepted)
	}
}

func TestAddingTheBaseChangesNothing(t *testing.T) {
	store := &memoryStore{rows: map[int64][]domain.AcceptedCurrency{}}
	svc := NewService(store, bases(map[int64]string{1: "USD"}))

	got, err := svc.Add(context.Background(), 1, 7, "usd")
	if err != nil {
		t.Fatal(err)
	}
	if !got.IsBase || got.Code != "USD" || len(store.accepted) != 0 {
		t.Fatalf("got %+v, stored %v", got, store.accepted)
	}
}

func TestTheBaseCannotBeRemoved(t *testing.T) {
	store := &memoryStore{rows: map[int64][]domain.AcceptedCurrency{}}
	svc := NewService(store, bases(map[int64]string{1: "LBP"}))

	if err := svc.Remove(context.Background(), 1, 7, " lbp"); !errors.Is(err, domain.ErrBaseCurrency) {
		t.Fatalf("got %v, want ErrBaseCurrency", err)
	}
	if err := svc.Remove(context.Background(), 1, 7, "usd"); err != nil {
		t.Fatal(err)
	}
	if len(store.removed) != 1 || store.removed[0] != "USD" {
		t.Fatalf("removed %v", store.removed)
	}
}

func TestABaseReadFailureStopsEveryOperation(t *testing.T) {
	failing := func(context.Context, int64) (string, error) { return "", errors.New("no business") }
	store := &memoryStore{rows: map[int64][]domain.AcceptedCurrency{}}
	svc := NewService(store, failing)

	if _, err := svc.List(context.Background(), 1); err == nil {
		t.Fatal("list: want error")
	}
	if _, err := svc.Add(context.Background(), 1, 7, "EUR"); err == nil {
		t.Fatal("add: want error")
	}
	if err := svc.Remove(context.Background(), 1, 7, "EUR"); err == nil {
		t.Fatal("remove: want error")
	}
	if len(store.accepted)+len(store.removed) != 0 {
		t.Fatal("store was written")
	}
}
