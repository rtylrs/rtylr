package infrastructure_test

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

const (
	businessA int64 = 970000001
	businessB int64 = 970000002
)

func openRepo(t *testing.T) *infrastructure.Repository {
	t.Helper()
	db := testutil.OpenDB(t)
	clean := func() {
		_, _ = db.ExecContext(context.Background(), "DELETE FROM business_currencies WHERE business_id IN (?, ?)", businessA, businessB)
		_, _ = db.ExecContext(context.Background(), "DELETE FROM business_exchange_rates WHERE business_id IN (?, ?)", businessA, businessB)
		_, _ = db.ExecContext(context.Background(), "DELETE FROM business_exchange_rate_changes WHERE business_id IN (?, ?)", businessA, businessB)
	}
	clean()
	t.Cleanup(clean)
	return infrastructure.NewRepository(db)
}

func codes(list []domain.AcceptedCurrency) []string {
	out := make([]string, 0, len(list))
	for _, c := range list {
		out = append(out, c.Code)
	}
	return out
}

func equal(a, b []string) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}

func TestOneBusinessNeverSeesOrRemovesAnothersCurrencies(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)

	for _, c := range []domain.AcceptedCurrency{{Code: "LBP", MinorUnits: 2}, {Code: "KWD", MinorUnits: 3}} {
		if _, err := repo.Accept(ctx, businessA, 7, c); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := repo.Accept(ctx, businessB, 8, domain.AcceptedCurrency{Code: "EUR", MinorUnits: 2}); err != nil {
		t.Fatal(err)
	}

	gotA, err := repo.List(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	gotB, err := repo.List(ctx, businessB)
	if err != nil {
		t.Fatal(err)
	}
	if !equal(codes(gotA), []string{"LBP", "KWD"}) || !equal(codes(gotB), []string{"EUR"}) {
		t.Fatalf("A %v, B %v", codes(gotA), codes(gotB))
	}
	if gotA[1].MinorUnits != 3 {
		t.Fatalf("KWD kept %d decimals", gotA[1].MinorUnits)
	}

	if err := repo.Remove(ctx, businessB, 7, "LBP"); !errors.Is(err, domain.ErrNotAccepted) {
		t.Fatalf("B removing A's LBP: got %v, want ErrNotAccepted", err)
	}
	gotA, err = repo.List(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if !equal(codes(gotA), []string{"LBP", "KWD"}) {
		t.Fatalf("A's list changed: %v", codes(gotA))
	}
}

func TestAddingTwiceKeepsThePlaceAndRemovingKeepsTheRow(t *testing.T) {
	ctx := context.Background()
	repo := openRepo(t)

	for _, code := range []string{"LBP", "EUR", "LBP"} {
		if _, err := repo.Accept(ctx, businessA, 7, domain.AcceptedCurrency{Code: code, MinorUnits: 2}); err != nil {
			t.Fatal(err)
		}
	}
	got, err := repo.List(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if !equal(codes(got), []string{"LBP", "EUR"}) {
		t.Fatalf("after adding LBP twice: %v", codes(got))
	}

	if err := repo.Remove(ctx, businessA, 7, "LBP"); err != nil {
		t.Fatal(err)
	}
	if err := repo.Remove(ctx, businessA, 7, "LBP"); !errors.Is(err, domain.ErrNotAccepted) {
		t.Fatalf("second remove: got %v, want ErrNotAccepted", err)
	}
	if _, err := repo.Accept(ctx, businessA, 7, domain.AcceptedCurrency{Code: "LBP", MinorUnits: 2}); err != nil {
		t.Fatal(err)
	}
	got, err = repo.List(ctx, businessA)
	if err != nil {
		t.Fatal(err)
	}
	if !equal(codes(got), []string{"EUR", "LBP"}) {
		t.Fatalf("LBP should come back at the end: %v", codes(got))
	}
}
