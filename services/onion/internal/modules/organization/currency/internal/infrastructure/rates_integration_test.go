package infrastructure_test

import (
	"context"
	"errors"
	"sync"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/infrastructure"
)

func accept(t *testing.T, repo *infrastructure.Repository, businessID int64, codes ...string) {
	t.Helper()
	for _, code := range codes {
		if _, err := repo.Accept(context.Background(), businessID, 7, domain.AcceptedCurrency{Code: code, MinorUnits: 2}); err != nil {
			t.Fatal(err)
		}
	}
}

func TestOneBusinessNeverSeesOrChangesAnothersRates(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "LBP")
	accept(t, repo, businessB, "LBP")

	if _, err := repo.SetManualRate(ctx, businessA, 7, "LBP", "89500"); err != nil {
		t.Fatal(err)
	}
	if _, err := repo.SetManualRate(ctx, businessB, 8, "LBP", "90000"); err != nil {
		t.Fatal(err)
	}

	ratesA, err := repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	ratesB, err := repo.Rates(ctx, businessB)
	if err != nil {
		t.Fatal(err)
	}
	if ratesA["LBP"].ManualRate != "89500" || ratesB["LBP"].ManualRate != "90000" || len(ratesA) != 1 || len(ratesB) != 1 {
		t.Fatalf("A %+v, B %+v", ratesA, ratesB)
	}

	if _, err := repo.ClearManualRate(ctx, businessB, 8, "LBP"); err != nil {
		t.Fatal(err)
	}
	ratesA, err = repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if ratesA["LBP"].ManualRate != "89500" {
		t.Fatalf("B clearing its own override cleared A's: %+v", ratesA["LBP"])
	}

	changesA, err := repo.RateChanges(ctx, businessA, "LBP", 0, 10)
	if err != nil {
		t.Fatal(err)
	}
	changesB, err := repo.RateChanges(ctx, businessB, "LBP", 0, 10)
	if err != nil {
		t.Fatal(err)
	}
	if len(changesA) != 1 || len(changesB) != 2 {
		t.Fatalf("A logged %d changes, B %d", len(changesA), len(changesB))
	}
}

func TestEveryRateChangeIsLoggedNewestFirstAndRepeatsAreNot(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "KWD")

	steps := []string{"89500", "89500.0000", "90000.25"}
	for _, rate := range steps {
		canonical, err := domain.ParseRate(rate)
		if err != nil {
			t.Fatal(err)
		}
		if _, err := repo.SetManualRate(ctx, businessA, 7, "KWD", canonical); err != nil {
			t.Fatal(err)
		}
	}
	cleared, err := repo.ClearManualRate(ctx, businessA, 7, "KWD")
	if err != nil {
		t.Fatal(err)
	}
	if cleared.ManualRate != "" {
		t.Fatalf("still overridden: %+v", cleared)
	}
	if _, err := repo.ClearManualRate(ctx, businessA, 7, "KWD"); !errors.Is(err, domain.ErrNoOverride) {
		t.Fatalf("clearing twice: got %v, want ErrNoOverride", err)
	}

	changes, err := repo.RateChanges(ctx, businessA, "KWD", 0, 10)
	if err != nil {
		t.Fatal(err)
	}
	if len(changes) != 3 {
		t.Fatalf("logged %d changes, want 3 (the repeat of 89500 is not a change): %+v", len(changes), changes)
	}
	newest, middle, oldest := changes[0], changes[1], changes[2]
	if newest.Source != domain.SourceManualCleared || newest.PreviousRate != "90000.25" || newest.Rate != "" {
		t.Fatalf("newest %+v", newest)
	}
	if middle.Source != domain.SourceManual || middle.PreviousRate != "89500" || middle.Rate != "90000.25" || middle.ChangedBy != 7 {
		t.Fatalf("middle %+v", middle)
	}
	if oldest.PreviousRate != "" || oldest.Rate != "89500" {
		t.Fatalf("oldest %+v", oldest)
	}

	page, err := repo.RateChanges(ctx, businessA, "KWD", middle.ID, 10)
	if err != nil {
		t.Fatal(err)
	}
	if len(page) != 1 || page[0].ID != oldest.ID {
		t.Fatalf("before %d: %+v", middle.ID, page)
	}
}

func TestAWeakCurrencyRateKeepsEveryDigit(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "VND")
	for _, rate := range []string{"12345678901234.0123456789", "0.0000000001"} {
		if _, err := repo.SetManualRate(ctx, businessA, 7, "VND", rate); err != nil {
			t.Fatal(err)
		}
		got, err := repo.Rates(ctx, businessA)
		if err != nil {
			t.Fatal(err)
		}
		if got["VND"].ManualRate != rate {
			t.Fatalf("stored %q, read %q", rate, got["VND"].ManualRate)
		}
	}
}

func TestRemovingACurrencyForgetsItsRatesSoAddingItBackStartsClean(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)

	accept(t, repo, businessA, "LBP")
	if _, err := repo.SetManualRate(ctx, businessA, 7, "LBP", "89500"); err != nil {
		t.Fatal(err)
	}
	if err := repo.Remove(ctx, businessA, 9, "LBP"); err != nil {
		t.Fatal(err)
	}
	if _, err := repo.Accept(ctx, businessA, 7, domain.AcceptedCurrency{Code: "LBP", MinorUnits: 2}); err != nil {
		t.Fatal(err)
	}
	rates, err := repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if rate, source, _ := rates["LBP"].InUse(); rate != "" || source != domain.SourceNone {
		t.Fatalf("adding LBP back revived %q from %s", rate, source)
	}
	changes, err := repo.RateChanges(ctx, businessA, "LBP", 0, 10)
	if err != nil {
		t.Fatal(err)
	}
	if len(changes) != 2 || changes[0].Source != domain.SourceManualCleared || changes[0].PreviousRate != "89500" || changes[0].ChangedBy != 9 {
		t.Fatalf("the cleared override is not logged: %+v", changes)
	}
}

func TestFirstOverridesAtTheSameTimeNeitherDeadlockNorLoseALogRow(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "LBP", "KWD", "EUR", "JOD")

	jobs := []struct{ code, rate string }{
		{"LBP", "89500"},
		{"LBP", "89600"},
		{"KWD", "0.3075"},
		{"KWD", "0.308"},
		{"EUR", "0.92"},
		{"EUR", "0.93"},
		{"JOD", "0.709"},
		{"JOD", "0.71"},
	}
	errs := make(chan error, len(jobs))
	start := make(chan struct{})
	var wg sync.WaitGroup
	for _, j := range jobs {
		wg.Add(1)
		go func(code, rate string) {
			defer wg.Done()
			<-start
			_, err := repo.SetManualRate(ctx, businessA, 7, code, rate)
			errs <- err
		}(j.code, j.rate)
	}
	close(start)
	wg.Wait()
	close(errs)
	for err := range errs {
		if err != nil {
			t.Fatalf("a first override failed: %v", err)
		}
	}

	rates, err := repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	for _, code := range []string{"LBP", "KWD", "EUR", "JOD"} {
		changes, err := repo.RateChanges(ctx, businessA, code, 0, 10)
		if err != nil {
			t.Fatal(err)
		}
		if len(changes) != 2 {
			t.Fatalf("%s logged %d changes, want 2", code, len(changes))
		}
		newest, oldest := changes[0], changes[1]
		if oldest.PreviousRate != "" || newest.PreviousRate != oldest.Rate || newest.Rate != rates[code].ManualRate {
			t.Fatalf("%s log does not chain to the rate in use %q: %+v", code, rates[code].ManualRate, changes)
		}
	}
}

func TestARateChangeAfterTheCurrencyIsRemovedIsRefused(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "LBP")
	if err := repo.Remove(ctx, businessA, 7, "LBP"); err != nil {
		t.Fatal(err)
	}

	// The service checked acceptance before the removal committed; the write
	// itself must still refuse.
	if _, err := repo.SetManualRate(ctx, businessA, 7, "LBP", "89500"); !errors.Is(err, domain.ErrNotAccepted) {
		t.Fatalf("set after removal: got %v, want ErrNotAccepted", err)
	}
	if _, err := repo.SetManualRate(ctx, businessB, 7, "LBP", "89500"); !errors.Is(err, domain.ErrNotAccepted) {
		t.Fatalf("set for a business that never accepted it: got %v, want ErrNotAccepted", err)
	}
	accept(t, repo, businessA, "LBP")
	rates, err := repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if rate, source, _ := rates["LBP"].InUse(); rate != "" || source != domain.SourceNone {
		t.Fatalf("a refused write left %q from %s", rate, source)
	}
}

func TestRemovingACurrencyNeverAcceptedLeavesNoRateRow(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	if err := repo.Remove(ctx, businessA, 7, "THB"); !errors.Is(err, domain.ErrNotAccepted) {
		t.Fatalf("got %v, want ErrNotAccepted", err)
	}
	rates, err := repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if _, ok := rates["THB"]; ok {
		t.Fatalf("a rate row was created: %+v", rates)
	}
}
