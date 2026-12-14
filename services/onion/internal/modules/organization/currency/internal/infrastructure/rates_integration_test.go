package infrastructure_test

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
)

func TestOneBusinessNeverSeesOrChangesAnothersRates(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	at := time.Date(2026, 12, 14, 8, 0, 0, 0, time.UTC)

	if _, err := repo.SetManualRate(ctx, businessA, 7, "LBP", "89500", at); err != nil {
		t.Fatal(err)
	}
	if _, err := repo.SetManualRate(ctx, businessB, 8, "LBP", "90000", at); err != nil {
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

	if _, err := repo.ClearManualRate(ctx, businessB, 8, "LBP", at); err != nil {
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
	at := time.Date(2026, 12, 14, 8, 0, 0, 0, time.UTC)

	steps := []string{"89500", "89500.0000", "90000.25"}
	for i, rate := range steps {
		canonical, err := domain.ParseRate(rate)
		if err != nil {
			t.Fatal(err)
		}
		if _, err := repo.SetManualRate(ctx, businessA, 7, "KWD", canonical, at.Add(time.Duration(i)*time.Minute)); err != nil {
			t.Fatal(err)
		}
	}
	cleared, err := repo.ClearManualRate(ctx, businessA, 7, "KWD", at.Add(time.Hour))
	if err != nil {
		t.Fatal(err)
	}
	if cleared.ManualRate != "" {
		t.Fatalf("still overridden: %+v", cleared)
	}
	if _, err := repo.ClearManualRate(ctx, businessA, 7, "KWD", at.Add(time.Hour)); !errors.Is(err, domain.ErrNoOverride) {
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
	at := time.Date(2026, 12, 14, 8, 0, 0, 0, time.UTC)
	for _, rate := range []string{"12345678901234.0123456789", "0.0000000001"} {
		if _, err := repo.SetManualRate(ctx, businessA, 7, "VND", rate, at); err != nil {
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
