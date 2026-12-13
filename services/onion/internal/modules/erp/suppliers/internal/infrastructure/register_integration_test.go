package infrastructure_test

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// TestRegisterSupplierSearchStaysInItsBusiness seeds the same name in two
// businesses plus an inactive supplier, and checks the Register sees only its
// own business's active rows.
func TestRegisterSupplierSearchStaysInItsBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	tag := fmt.Sprintf("Regsup%d", time.Now().UnixNano())

	create := func(businessID int64, name string, active bool) int64 {
		t.Helper()
		id, err := repo.CreateSupplier(ctx, businessID, domain.SupplierInput{Name: name, Phone: "01 000", IsActive: active})
		if err != nil {
			t.Fatalf("seed %q: %v", name, err)
		}
		t.Cleanup(func() { _, _ = db.Exec("DELETE FROM erp_suppliers WHERE id = ?", id) })
		return id
	}
	own := create(testutil.OwnerID, tag+" Dairy", true)
	inactive := create(testutil.OwnerID, tag+" Old Dairy", false)
	other := create(testutil.OtherBusinessID, tag+" Dairy", true)

	picks, _, err := repo.SearchActiveByName(ctx, testutil.OwnerID, tag, 50, 0)
	if err != nil {
		t.Fatal(err)
	}
	ids := make([]int64, 0, len(picks))
	for _, p := range picks {
		ids = append(ids, p.ID)
	}
	testutil.AssertTenantIsolation(t, ids, []int64{own}, []int64{other, inactive})

	found, err := repo.FindActiveByName(ctx, testutil.OtherBusinessID, tag+" dairy")
	if err != nil || found.ID != other {
		t.Fatalf("other business found %+v, %v; want its own supplier %d", found, err, other)
	}
	if _, err := repo.FindActiveByName(ctx, testutil.OwnerID, tag+" Old Dairy"); !errors.Is(err, domain.ErrSupplierNotFound) {
		t.Fatalf("an inactive supplier was found by name: %v", err)
	}
}

// TestRegisterSupplierSearchTreatsWildcardsLiterally checks a typed % or _
// matches itself and not any character.
func TestRegisterSupplierSearchTreatsWildcardsLiterally(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	tag := fmt.Sprintf("Regwild%d", time.Now().UnixNano())

	ids := map[string]int64{}
	for _, name := range []string{" 1_2", " 1x2", " 100% Juice", " 1000 Juice"} {
		id, err := repo.CreateSupplier(ctx, testutil.OwnerID, domain.SupplierInput{Name: tag + name, IsActive: true})
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _, _ = db.Exec("DELETE FROM erp_suppliers WHERE id = ?", id) })
		ids[name] = id
	}

	for query, want := range map[string]string{tag + " 1_2": " 1_2", tag + " 100%": " 100% Juice"} {
		picks, _, err := repo.SearchActiveByName(ctx, testutil.OwnerID, query, 50, 0)
		if err != nil {
			t.Fatal(err)
		}
		if len(picks) != 1 || picks[0].ID != ids[want] {
			t.Errorf("query %q returned %+v, want only %q", query, picks, tag+want)
		}
	}
}
