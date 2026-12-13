package users_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/users"
	"github.com/voxire/onion/internal/testutil"
)

func TestEraseUserDataDeactivatesRosterRowsInEveryBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const erased, kept int64 = 9_998_111, 9_998_112
	purge := func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_users WHERE user_id IN (?, ?)`, erased, kept)
	}
	purge()
	t.Cleanup(purge)
	for _, row := range [][3]int64{{1, erased, 11}, {2, erased, 21}, {1, kept, 11}} {
		if _, err := db.ExecContext(ctx,
			`INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name, is_active) VALUES (?, ?, ?, ?, 'Erasure test', TRUE)`,
			row[0], row[0], row[1], row[2]); err != nil {
			t.Fatalf("seed: %v", err)
		}
	}

	module := users.NewModule(ctx, db)
	for run := 1; run <= 2; run++ {
		if err := module.EraseUserData(ctx, erased); err != nil {
			t.Fatalf("EraseUserData run %d: %v", run, err)
		}
	}
	count := func(userID int64, active bool) int {
		var n int
		if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM pos_users WHERE user_id = ? AND is_active = ?`, userID, active).Scan(&n); err != nil {
			t.Fatalf("count: %v", err)
		}
		return n
	}
	if n := count(erased, false); n != 2 {
		t.Errorf("erased user has %d inactive roster rows, want both kept and inactive", n)
	}
	if n := count(erased, true); n != 0 {
		t.Errorf("erased user still has %d active roster rows", n)
	}
	if n := count(kept, true); n != 1 {
		t.Errorf("other user has %d active roster rows, want 1", n)
	}
}
