package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// TestRegisterCategoryPicksStayInTheirBusiness seeds a category in each of two
// businesses and checks each sees only its own.
func TestRegisterCategoryPicksStayInTheirBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	tag := fmt.Sprintf("Regcat%d", time.Now().UnixNano())

	create := func(ownerID, businessID int64) int64 {
		t.Helper()
		id, err := repo.CreateCategory(ctx, domain.ExpenseCategoryInput{OwnerID: ownerID, BusinessID: businessID, Name: tag, Color: "#336699"})
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _, _ = db.Exec("DELETE FROM finance_expense_categories WHERE id = ?", id) })
		return id
	}
	own := create(testutil.OwnerID, testutil.OwnerID)
	other := create(testutil.OtherOwnerID, testutil.OtherBusinessID)

	for _, tc := range []struct {
		businessID      int64
		want, forbidden int64
	}{
		{businessID: testutil.OwnerID, want: own, forbidden: other},
		{businessID: testutil.OtherBusinessID, want: other, forbidden: own},
	} {
		picks, _, err := repo.ListCategoryPicks(ctx, tc.businessID, 500, 0)
		if err != nil {
			t.Fatal(err)
		}
		ids := make([]int64, 0, len(picks))
		for _, p := range picks {
			ids = append(ids, p.ID)
			if p.ID == tc.want && (p.Name != tag || p.Color != "#336699") {
				t.Errorf("category %d came back as %+v", p.ID, p)
			}
		}
		testutil.AssertTenantIsolation(t, ids, []int64{tc.want}, []int64{tc.forbidden})
	}
}

// TestRegisterCategoryPicksPage checks a page holds at most limit rows and
// reports that more follow.
func TestRegisterCategoryPicksPage(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	tag := fmt.Sprintf("Regpage%d", time.Now().UnixNano())

	for i := range 3 {
		id, err := repo.CreateCategory(ctx, domain.ExpenseCategoryInput{OwnerID: testutil.OtherOwnerID, BusinessID: testutil.OtherBusinessID, Name: fmt.Sprintf("%s %d", tag, i)})
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _, _ = db.Exec("DELETE FROM finance_expense_categories WHERE id = ?", id) })
	}

	picks, hasMore, err := repo.ListCategoryPicks(ctx, testutil.OtherBusinessID, 2, 0)
	if err != nil {
		t.Fatal(err)
	}
	if len(picks) != 2 || !hasMore {
		t.Fatalf("got %d rows, has_more %v; want 2 and true", len(picks), hasMore)
	}
}
