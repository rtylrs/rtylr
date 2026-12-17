package infrastructure_test

import (
	"context"
	"database/sql"
	"errors"
	"sync"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/reasons/internal/application"
	"github.com/voxire/onion/internal/modules/pos/reasons/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/reasons/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// cleanLists removes both test businesses' lists before and after a test, so
// a failed run never leaves a version behind for the next one.
func cleanLists(t *testing.T, db *sql.DB, businessIDs ...int64) {
	t.Helper()
	clean := func() {
		for _, id := range businessIDs {
			_, _ = db.Exec("DELETE FROM pos_reason_list_items WHERE business_id = ?", id)
			_, _ = db.Exec("DELETE FROM pos_reason_lists WHERE business_id = ?", id)
		}
	}
	clean()
	t.Cleanup(clean)
}

func TestReasonListVersionsBelongToOneBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	a, b := testutil.BusinessID, testutil.OtherBusinessID
	cleanLists(t, db, a, b)
	repo := infrastructure.NewRepository(db)

	before, err := repo.Get(ctx, a, domain.KindVoid)
	if err != nil {
		t.Fatal(err)
	}
	if before.Version != 0 || len(before.Reasons) != len(domain.Defaults(domain.KindVoid).Reasons) {
		t.Fatalf("never saved = %+v, want version 0 with the built-in reasons", before)
	}

	first, err := repo.Save(ctx, domain.SaveInput{BusinessID: a, UserID: 7, Kind: domain.KindVoid, Reasons: []domain.Reason{
		{Label: "Spilled drink"}, {Code: "customer_left"},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if first.Version != 1 || len(first.Reasons) != 2 ||
		first.Reasons[0] != (domain.Reason{Label: "Spilled drink"}) || first.Reasons[1] != (domain.Reason{Code: "customer_left"}) {
		t.Fatalf("first save = %+v, want version 1 in the saved order", first)
	}

	emptied, err := repo.Save(ctx, domain.SaveInput{BusinessID: a, UserID: 7, Kind: domain.KindVoid, BaseVersion: 1})
	if err != nil {
		t.Fatal(err)
	}
	if emptied.Version != 2 || len(emptied.Reasons) != 0 {
		t.Fatalf("saving no reasons = %+v, want version 2 and only Other left", emptied)
	}

	if _, err := repo.Save(ctx, domain.SaveInput{BusinessID: a, UserID: 8, Kind: domain.KindVoid, BaseVersion: 1, Reasons: []domain.Reason{{Code: "kitchen_problem"}}}); !errors.Is(err, domain.ErrVersionConflict) {
		t.Fatalf("a save from version 1 after version 2 = %v, want a conflict", err)
	}

	// Business A's lists are not business B's: B still has the built-in
	// void reasons, and A's refund list is untouched by A's void saves.
	other, err := repo.Get(ctx, b, domain.KindVoid)
	if err != nil {
		t.Fatal(err)
	}
	if other.Version != 0 || len(other.Reasons) != len(domain.Defaults(domain.KindVoid).Reasons) {
		t.Fatalf("business B's void list = %+v, want the built-in reasons", other)
	}
	refund, err := repo.Get(ctx, a, domain.KindRefund)
	if err != nil {
		t.Fatal(err)
	}
	if refund.Version != 0 {
		t.Fatalf("business A's refund list = %+v, want it never saved", refund)
	}

	// B starts its own versions at 1, even though A is at 2.
	ownB, err := repo.Save(ctx, domain.SaveInput{BusinessID: b, UserID: 9, Kind: domain.KindVoid, Reasons: []domain.Reason{{Label: "Wrong table"}}})
	if err != nil {
		t.Fatal(err)
	}
	if ownB.Version != 1 || len(ownB.Reasons) != 1 {
		t.Fatalf("business B's first save = %+v, want version 1", ownB)
	}
	stillA, err := repo.Get(ctx, a, domain.KindVoid)
	if err != nil {
		t.Fatal(err)
	}
	if stillA.Version != 2 || len(stillA.Reasons) != 0 {
		t.Fatalf("business A after B's save = %+v, want its own version 2", stillA)
	}
}

// The cash list is kept like the others: each business has its own, and a
// saved list never changes an earlier version.
func TestCashReasonsBelongToOneBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	a, b := testutil.BusinessID, testutil.OtherBusinessID
	cleanLists(t, db, a, b)
	service := application.NewService(infrastructure.NewRepository(db))

	if _, err := service.Save(ctx, domain.SaveInput{BusinessID: a, UserID: 7, Kind: domain.KindCash, Reasons: []domain.Reason{{Label: "Bank run"}, {Code: "change_for_till"}}}); err != nil {
		t.Fatal(err)
	}
	ours, err := service.Get(ctx, a, domain.KindCash)
	if err != nil {
		t.Fatal(err)
	}
	if ours.Version != 1 || len(ours.Reasons) != 2 || ours.Reasons[0] != (domain.Reason{Label: "Bank run"}) {
		t.Fatalf("business A's cash list = %+v, want the two it saved", ours)
	}
	theirs, err := service.Get(ctx, b, domain.KindCash)
	if err != nil {
		t.Fatal(err)
	}
	if theirs.Version != 0 || len(theirs.Reasons) != 4 || theirs.Reasons[0].Code != "small_purchase" {
		t.Fatalf("business B's cash list = %+v, want the built-in reasons", theirs)
	}
}

func TestTwoFirstSavesOfOneListLeaveOneVersion(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	business := testutil.BusinessID
	cleanLists(t, db, business)
	repo := infrastructure.NewRepository(db)

	var wg sync.WaitGroup
	errs := make([]error, 2)
	for i := range errs {
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			_, errs[i] = repo.Save(ctx, domain.SaveInput{BusinessID: business, UserID: int64(i + 1), Kind: domain.KindRefund, Reasons: []domain.Reason{{Code: "wrong_item"}}})
		}(i)
	}
	wg.Wait()
	conflicts := 0
	for _, err := range errs {
		switch {
		case err == nil:
		case errors.Is(err, domain.ErrVersionConflict):
			conflicts++
		default:
			t.Fatalf("save failed: %v", err)
		}
	}
	var versions int
	if err := db.QueryRow("SELECT COUNT(*) FROM pos_reason_lists WHERE business_id = ? AND kind = ?", business, domain.KindRefund).Scan(&versions); err != nil {
		t.Fatal(err)
	}
	if versions+conflicts != 2 || versions < 1 {
		t.Fatalf("versions = %d, conflicts = %d: each save either wins a version or is told it lost", versions, conflicts)
	}
}
