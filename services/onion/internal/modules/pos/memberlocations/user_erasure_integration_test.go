package memberlocations_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/memberlocations"
	"github.com/voxire/onion/internal/testutil"
)

func TestEraseUserDataRemovesLocationAccessInEveryBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const erased, kept int64 = 9_998_101, 9_998_102
	purge := func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_member_locations WHERE user_id IN (?, ?)`, erased, kept)
	}
	purge()
	t.Cleanup(purge)
	for _, row := range [][3]int64{{1, erased, 11}, {2, erased, 21}, {1, kept, 11}} {
		if _, err := db.ExecContext(ctx, `INSERT INTO pos_member_locations (business_id, user_id, location_id) VALUES (?, ?, ?)`, row[0], row[1], row[2]); err != nil {
			t.Fatalf("seed: %v", err)
		}
	}

	module := memberlocations.NewModule(ctx, db)
	for run := 1; run <= 2; run++ {
		if err := module.EraseUserData(ctx, erased); err != nil {
			t.Fatalf("EraseUserData run %d: %v", run, err)
		}
	}
	count := func(userID int64) int {
		var n int
		if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM pos_member_locations WHERE user_id = ?`, userID).Scan(&n); err != nil {
			t.Fatalf("count: %v", err)
		}
		return n
	}
	if n := count(erased); n != 0 {
		t.Errorf("erased user still has %d location rows", n)
	}
	if n := count(kept); n != 1 {
		t.Errorf("other user has %d location rows, want 1", n)
	}
}
