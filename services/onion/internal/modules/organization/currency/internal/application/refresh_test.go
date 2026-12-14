package application

import (
	"context"
	"errors"
	"fmt"
	"sort"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
)

type fakeSource struct {
	rates  map[string]map[string]string
	fail   map[string]bool
	refuse map[string]bool
	calls  map[string]int
}

func (f *fakeSource) Latest(_ context.Context, base string) (map[string]string, error) {
	if f.calls == nil {
		f.calls = map[string]int{}
	}
	f.calls[base]++
	if f.fail[base] {
		return nil, errors.New("source down")
	}
	if f.refuse[base] {
		return nil, fmt.Errorf("%w: %s", domain.ErrBaseRefused, base)
	}
	return f.rates[base], nil
}

type fakeRefreshStore struct {
	ids     []int64
	pages   int
	stored  map[string]string
	refuse  map[string]bool
	current map[string]string
}

func (f *fakeRefreshStore) BusinessesAcceptingCurrencies(_ context.Context, afterID int64, limit int) ([]int64, error) {
	f.pages++
	var out []int64
	for _, id := range f.ids {
		if id > afterID && len(out) < limit {
			out = append(out, id)
		}
	}
	return out, nil
}

func (f *fakeRefreshStore) SetAutoRate(_ context.Context, businessID int64, code, rate string) (bool, error) {
	key := fmt.Sprintf("%d/%s", businessID, code)
	if f.refuse[key] {
		return false, domain.ErrNotAccepted
	}
	if f.stored == nil {
		f.stored = map[string]string{}
	}
	f.stored[key] = rate
	if f.current[key] == rate {
		return false, nil
	}
	return true, nil
}

func refresher(rows map[int64][]domain.AcceptedCurrency, baseOf map[int64]string, source *fakeSource, store *fakeRefreshStore) *Refresher {
	for id := range rows {
		store.ids = append(store.ids, id)
	}
	sort.Slice(store.ids, func(i, j int) bool { return store.ids[i] < store.ids[j] })
	return NewRefresher(NewService(&memoryStore{rows: rows}, bases(baseOf)), store, source)
}

func TestTheRefreshStoresEachBusinessRatesFetchingEachBaseOnce(t *testing.T) {
	source := &fakeSource{rates: map[string]map[string]string{
		"USD": {"USD": "1", "LBP": "89500", "KWD": "0.307531", "EUR": "9.2e-1"},
		"EUR": {"EUR": "1", "USD": "1.087"},
	}}
	store := &fakeRefreshStore{current: map[string]string{"2/LBP": "89500"}}
	r := refresher(map[int64][]domain.AcceptedCurrency{
		1: {{Code: "LBP"}, {Code: "KWD", MinorUnits: 3}},
		2: {{Code: "LBP"}, {Code: "EUR"}},
		3: {{Code: "USD"}, {Code: "THB"}},
	}, map[int64]string{1: "USD", 2: "USD", 3: "EUR"}, source, store)

	result, err := r.refresh(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	want := map[string]string{"1/LBP": "89500", "1/KWD": "0.307531", "2/LBP": "89500", "2/EUR": "0.92", "3/USD": "1.087"}
	if len(store.stored) != len(want) {
		t.Fatalf("stored %v, want %v", store.stored, want)
	}
	for k, v := range want {
		if store.stored[k] != v {
			t.Fatalf("%s: stored %q, want %q", k, store.stored[k], v)
		}
	}
	if source.calls["USD"] != 1 || source.calls["EUR"] != 1 {
		t.Fatalf("source calls %v, want one per base", source.calls)
	}
	if result.Businesses != 3 || result.Stored != 5 || result.Updated != 4 || result.Skipped != 1 || result.Failures != 0 {
		t.Fatalf("result %+v", result)
	}
}

func TestTheRefreshWalksEveryPageOfBusinesses(t *testing.T) {
	rows := map[int64][]domain.AcceptedCurrency{}
	baseOf := map[int64]string{}
	for id := int64(1); id <= 2*refreshPage+50; id++ {
		rows[id] = []domain.AcceptedCurrency{{Code: "LBP"}}
		baseOf[id] = "USD"
	}
	source := &fakeSource{rates: map[string]map[string]string{"USD": {"LBP": "89500"}}}
	store := &fakeRefreshStore{}
	result, err := refresher(rows, baseOf, source, store).refresh(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	if result.Businesses != 2*refreshPage+50 || len(store.stored) != 2*refreshPage+50 || store.pages != 3 {
		t.Fatalf("result %+v, stored %d, pages %d", result, len(store.stored), store.pages)
	}
}

func TestAFailingBaseIsTriedOnceAndTheRestStillRefresh(t *testing.T) {
	source := &fakeSource{
		rates: map[string]map[string]string{"USD": {"LBP": "89500"}},
		fail:  map[string]bool{"EUR": true},
	}
	store := &fakeRefreshStore{refuse: map[string]bool{"4/LBP": true}}
	r := refresher(map[int64][]domain.AcceptedCurrency{
		1: {{Code: "USD"}},
		2: {{Code: "USD"}},
		3: {{Code: "LBP"}},
		4: {{Code: "LBP"}},
	}, map[int64]string{1: "EUR", 2: "EUR", 3: "USD", 4: "USD"}, source, store)

	err := r.Run(context.Background())
	if err == nil {
		t.Fatal("a run with failures reported success")
	}
	if source.calls["EUR"] != 1 {
		t.Fatalf("the failing base was fetched %d times", source.calls["EUR"])
	}
	if store.stored["3/LBP"] != "89500" {
		t.Fatalf("business 3 was not refreshed: %v", store.stored)
	}
	result, _ := r.refresh(context.Background())
	if result.Failures != 1 {
		t.Fatalf("failures %d, want 1 (the EUR base, once, however many businesses use it; a removed currency is not a failure)", result.Failures)
	}
}

func TestABaseTheSourceRefusesIsSkippedWithoutFailingTheRun(t *testing.T) {
	source := &fakeSource{
		rates:  map[string]map[string]string{"USD": {"LBP": "89500"}},
		refuse: map[string]bool{"XYZ": true},
	}
	store := &fakeRefreshStore{}
	r := refresher(map[int64][]domain.AcceptedCurrency{
		1: {{Code: "USD"}},
		2: {{Code: "USD"}},
		3: {{Code: "LBP"}},
	}, map[int64]string{1: "XYZ", 2: "XYZ", 3: "USD"}, source, store)

	if err := r.Run(context.Background()); err != nil {
		t.Fatalf("a refused base failed the run: %v", err)
	}
	result, _ := r.refresh(context.Background())
	if result.RefusedBases != 1 || result.SkippedBusinesses != 2 || result.Failures != 0 || source.calls["XYZ"] != 2 {
		t.Fatalf("result %+v, XYZ fetched %d times over two runs (want once per run)", result, source.calls["XYZ"])
	}
	if store.stored["3/LBP"] != "89500" {
		t.Fatalf("the other business was not refreshed: %v", store.stored)
	}
}

func TestMissingOrUnusableRatesAreCountedNotFailed(t *testing.T) {
	source := &fakeSource{rates: map[string]map[string]string{"USD": {"LBP": "1e-999999999", "KWD": "0.3075"}}}
	store := &fakeRefreshStore{}
	rows := map[int64][]domain.AcceptedCurrency{}
	baseOf := map[int64]string{}
	for id := int64(1); id <= 5; id++ {
		rows[id] = []domain.AcceptedCurrency{{Code: "LBP"}, {Code: "THB"}, {Code: "KWD"}}
		baseOf[id] = "USD"
	}
	result, err := refresher(rows, baseOf, source, store).refresh(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	if result.Skipped != 10 || result.Stored != 5 || result.Failures != 0 {
		t.Fatalf("result %+v", result)
	}
}
