package infrastructure_test

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

func TestTheAutomaticRateIsLoggedOnlyWhenItChangesTheRateInUse(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "LBP")

	for _, step := range []struct {
		rate    string
		changed bool
	}{{"89500", true}, {"89500", false}, {"89700", true}} {
		changed, err := repo.SetAutoRate(ctx, businessA, "LBP", step.rate)
		if err != nil || changed != step.changed {
			t.Fatalf("%s: changed %v %v, want %v", step.rate, changed, err, step.changed)
		}
	}
	if _, err := repo.SetManualRate(ctx, businessA, 7, "LBP", "90000"); err != nil {
		t.Fatal(err)
	}
	if changed, err := repo.SetAutoRate(ctx, businessA, "LBP", "89800"); err != nil || !changed {
		t.Fatalf("auto under an override: %v %v", changed, err)
	}

	rates, err := repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	lbp := rates["LBP"]
	if rate, source, _ := lbp.InUse(); rate != "90000" || source != domain.SourceManual || lbp.AutoRate != "89800" {
		t.Fatalf("the override must stay in use beside the new automatic rate: %+v", lbp)
	}
	changes, err := repo.RateChanges(ctx, businessA, "LBP", 0, 10)
	if err != nil {
		t.Fatal(err)
	}
	if len(changes) != 3 {
		t.Fatalf("logged %d changes, want 3 (two automatic, one override; the repeat and the change under the override are not): %+v", len(changes), changes)
	}
	if c := changes[1]; c.Source != domain.SourceAuto || c.PreviousRate != "89500" || c.Rate != "89700" || c.ChangedBy != 0 {
		t.Fatalf("automatic change %+v", c)
	}

	if _, err := repo.ClearManualRate(ctx, businessA, 7, "LBP"); err != nil {
		t.Fatal(err)
	}
	rates, err = repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if rate, source, _ := rates["LBP"].InUse(); rate != "89800" || source != domain.SourceAuto {
		t.Fatalf("clearing the override must fall back to the latest automatic rate: %s %s", rate, source)
	}
}

func TestTheAutomaticRateNeverCrossesBusinessesOrRevivesARemovedCurrency(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "LBP")
	accept(t, repo, businessB, "LBP")

	if _, err := repo.SetAutoRate(ctx, businessA, "LBP", "89500"); err != nil {
		t.Fatal(err)
	}
	ratesB, err := repo.Rates(ctx, businessB)
	if err != nil {
		t.Fatal(err)
	}
	if ratesB["LBP"].AutoRate != "" {
		t.Fatalf("business B got A's rate: %+v", ratesB["LBP"])
	}

	if err := repo.Remove(ctx, businessB, 7, "LBP"); err != nil {
		t.Fatal(err)
	}
	if _, err := repo.SetAutoRate(ctx, businessB, "LBP", "89500"); !errors.Is(err, domain.ErrNotAccepted) {
		t.Fatalf("refresh after removal: got %v, want ErrNotAccepted", err)
	}
}

func TestBusinessesAcceptingCurrenciesPagesByIDAndSkipsRemoved(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "LBP", "KWD")
	accept(t, repo, businessB, "EUR")

	page, err := repo.BusinessesAcceptingCurrencies(ctx, businessA-1, 1)
	if err != nil {
		t.Fatal(err)
	}
	if len(page) != 1 || page[0] != businessA {
		t.Fatalf("first page %v", page)
	}
	page, err = repo.BusinessesAcceptingCurrencies(ctx, businessA, 1)
	if err != nil {
		t.Fatal(err)
	}
	if len(page) != 1 || page[0] != businessB {
		t.Fatalf("second page %v", page)
	}

	if err := repo.Remove(ctx, businessB, 7, "EUR"); err != nil {
		t.Fatal(err)
	}
	page, err = repo.BusinessesAcceptingCurrencies(ctx, businessA, 10)
	if err != nil {
		t.Fatal(err)
	}
	for _, id := range page {
		if id == businessB {
			t.Fatalf("a business with every currency removed is still listed: %v", page)
		}
	}
}

func TestAnUnchangedAutomaticRateStillRecordsWhenItWasFetched(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)
	accept(t, repo, businessA, "LBP")
	if _, err := repo.SetAutoRate(ctx, businessA, "LBP", "89500"); err != nil {
		t.Fatal(err)
	}
	old := time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)
	if _, err := testutil.OpenDB(t).ExecContext(ctx, "UPDATE business_exchange_rates SET auto_rate_at = ? WHERE business_id = ? AND code = 'LBP'", old, businessA); err != nil {
		t.Fatal(err)
	}

	changed, err := repo.SetAutoRate(ctx, businessA, "LBP", "89500")
	if err != nil || changed {
		t.Fatalf("same rate: changed %v %v", changed, err)
	}
	rates, err := repo.Rates(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if !rates["LBP"].AutoRateAt.After(old) {
		t.Fatalf("auto_rate_at stayed at %v after a fetch that confirmed the rate", rates["LBP"].AutoRateAt)
	}
	changes, err := repo.RateChanges(ctx, businessA, "LBP", 0, 10)
	if err != nil || len(changes) != 1 {
		t.Fatalf("a confirmed rate was logged as a change: %+v %v", changes, err)
	}
}
